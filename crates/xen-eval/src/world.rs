//! One frame of a document: first every transform, pose and driven value, then the meshes, level by level.
use crate::{nodes, cache::{self, Hash, Key}, EvalOptions};
use rayon::prelude::*;
use std::{cell::RefCell, collections::{HashMap, HashSet}, sync::Arc};
use xen_anim::{Evaluator, Geometry, Pose, Report, SurfaceHit};
use xen_bool::{boolean, BoolOp, BoolOptions};
use xen_core::{glam::DVec3, *};
use xen_mesh::curve::{curve_to_mesh_with, text_to_mesh_with, Refs};
use xen_mesh::query::{Bvh, Hit, KdTree};

#[derive(Clone)]
pub struct Made { pub mesh: Arc<Mesh>, pub key: Key }
pub struct Frame {
    /// With animated and driven values written in.
    pub doc: Arc<Document>,
    pub world: HashMap<Id<Object>, Mat4>,
    poses: HashMap<Id<Object>, Pose>,
    /// Shape-key values that differ from the stored ones.
    shapes: HashMap<Id<Arc<Mesh>>, (Vec<f32>, f32)>,
    pub render: bool,
    pub lenient: bool,
    pub report: Report,
}

/// Where an object pointer only gives a place, not a surface.
const PLACES: [&str; 8] = ["mirror_object", "offset_object", "origin", "object_from", "object_to", "texture_coords_object", "start_position_object", "mask_tex_map_object"];
const PLACE_KINDS: [&str; 6] = ["ARMATURE", "CAST", "HOOK", "LATTICE", "SCREW", "NORMAL_EDIT"];

impl Frame {
    /// Every transform of the document at `opt.frame`.
    pub fn new(doc: &Document, opt: &EvalOptions, lenient: bool) -> Result<Self> {
        let host = Surfaces::default(); let mut ev = Evaluator::new(doc, opt.frame).lenient(lenient).with_geometry(&host); ev.settle_all()?;
        let mut world = HashMap::with_capacity(doc.objects.len()); let mut poses = HashMap::new();
        for (id, o) in doc.objects.iter() {
            world.insert(id, ev.world(id)?.as_mat4()); if matches!(o.data, ObjectData::Armature(_)) { poses.insert(id, ev.pose(id)?); }
        }
        let shapes = doc.meshes.iter().filter_map(|(i, _)| ev.shapes(i).map(|s| (i, (s.values.clone(), s.eval_time)))).collect();
        if !lenient && !ev.report.cycles.is_empty() { return Err(XenError::invalid(format!("dependency cycle: {}", ev.report.cycles.join("; ")))); }
        let report = std::mem::take(&mut ev.report); Ok(Self { doc: Arc::new(ev.document()), world, poses, shapes, render: opt.render, lenient, report })
    }
    pub fn object(&self, id: Id<Object>) -> Result<&Object> { self.doc.objects.get(id).ok_or_else(|| XenError::not_found(format!("object {id:?} (it was deleted)"))) }
    pub fn matrix(&self, id: Id<Object>) -> Mat4 { self.world.get(&id).copied().unwrap_or(Mat4::IDENTITY) }
    pub fn pose(&self, id: Id<Object>) -> Option<&Pose> { self.poses.get(&id) }
    fn active<'a>(&self, o: &'a Object) -> impl Iterator<Item = &'a Modifier> + use<'a> { let r = self.render; o.modifiers.iter().filter(move |m| if r { m.show_render } else { m.show_viewport }) }

    /// Objects of a collection and its children.
    pub fn members(&self, c: Id<Collection>) -> Vec<Id<Object>> {
        let (mut out, mut seen, mut left) = (vec![], HashSet::new(), vec![c]);
        while let Some(c) = left.pop() { if !seen.insert(c) { continue; } if let Some(c) = self.doc.collections.get(c) { out.extend(c.objects.iter().filter(|o| self.doc.objects.contains(**o))); left.extend(c.children.iter().rev()); } }
        let mut once = HashSet::new(); out.retain(|o| once.insert(*o)); out
    }
    /// Objects whose finished mesh this one's modifiers read.
    pub fn needs(&self, id: Id<Object>) -> Vec<Id<Object>> {
        let Some(o) = self.doc.objects.get(id) else { return vec![] }; let mut out = vec![];
        for m in self.active(o) {
            if PLACE_KINDS.contains(&m.kind.as_str()) { continue; }
            if m.kind == "BOOLEAN" { out.extend(self.operands(id, m)); continue; }
            // Objects set inside a node group count as well.
            if let Some(g) = m.node_group.and_then(|g| self.doc.node_groups.get(g)) { for s in g.tree.nodes.values().flat_map(|n| &n.inputs).chain(&g.inputs) { if let PropValue::Ref(DataRef::Object(t)) = &s.default { if self.has_mesh(*t) { out.push(*t); } } } }
            for (k, v) in &m.props.values { if let PropValue::Ref(DataRef::Object(t)) = v { if !PLACES.contains(&k.as_str()) && self.has_mesh(*t) { out.push(*t); } } }
        }
        out.sort_unstable(); out.dedup(); out
    }
    fn operands(&self, own: Id<Object>, m: &Modifier) -> Vec<Id<Object>> {
        if m.props.str("operand_type") == "COLLECTION" { match m.props.get("collection").and_then(|v| v.as_ref()) { Some(DataRef::Collection(c)) => self.members(c).into_iter().filter(|o| *o != own && self.has_mesh(*o)).collect(), _ => vec![] } }
        else { m.props.object("object").filter(|o| *o != own && self.has_mesh(*o)).into_iter().collect() }
    }
    pub fn is_hair(&self, id: Id<Object>) -> bool { matches!(self.doc.objects.get(id).map(|o| o.data), Some(ObjectData::Curve(c)) if self.doc.curves.get(c).is_some_and(|c| c.kind == "HAIR")) }
    /// Hair after its modifiers.
    pub fn strands(&self, id: Id<Object>, c: &Curve, done: &HashMap<Id<Object>, Made>) -> Result<Arc<Strands>> {
        let o = self.object(id)?; let own = self.matrix(id).as_dmat4().inverse(); let mods: Vec<&Modifier> = self.active(o).collect(); let mut h = Hash::new("strands"); h.curve(c).add(&self.render);
        for m in &mods { h.add(&m.kind).props(&m.props.values).add(&m.node_group.and_then(|g| self.doc.node_groups.get(g))); } if !mods.is_empty() { h.mat(&self.matrix(id)); for n in self.needs(id) { h.mat(&self.matrix(n)); if let Some(d) = done.get(&n) { h.key(d.key); } } }
        let key = h.end(); if let Some(s) = cache::strands(key) { return Ok(s); } let mut hair = nodes::Hair::new(c);
        for m in mods {
            let r = match (m.kind.as_str(), m.node_group.and_then(|g| self.doc.node_groups.get(g))) {
                ("NODES", None) => continue,
                ("NODES", Some(g)) => {
                    let place = |o: Id<Object>, near: bool| if near { (own * self.matrix(o).as_dmat4()).as_mat4() } else { self.matrix(o) };
                    let shape = |o: Id<Object>, near: bool| Ok(done.get(&o).map(|d| nodes::Shape { mesh: d.mesh.clone(), to: if near { place(o, true) } else { Mat4::IDENTITY } }));
                    nodes::run(g, &m.props, hair, &nodes::Host { shape: &shape, place: &place, render: self.render }).map_err(|e| wrap(e, &format!("object '{}', modifier '{}'", o.name, m.name)))?
                }
                (k, _) => return Err(XenError::unsupported(format!("object '{}', modifier '{}': {k} on hair curves", o.name, m.name))),
            }; hair = r;
        }
        let s = Arc::new(Strands { offsets: hair.offsets, points: hair.pos, radii: hair.radius, material: None, root_uv: vec![] }); cache::put_strands(key, &s); Ok(s)
    }
    fn has_mesh(&self, id: Id<Object>) -> bool { match self.doc.objects.get(id).map(|o| o.data) { Some(ObjectData::Mesh(_)) => true, Some(ObjectData::Curve(c)) => self.doc.curves.get(c).is_some_and(|c| c.kind != "HAIR"), _ => false } }

    /// Finished meshes of these objects (those that have one) and of all they depend on.
    pub fn meshes(&mut self, wanted: &[Id<Object>]) -> Result<HashMap<Id<Object>, Made>> {
        let mut needs: HashMap<Id<Object>, Vec<Id<Object>>> = HashMap::new(); let mut left: Vec<Id<Object>> = wanted.iter().copied().filter(|o| self.has_mesh(*o)).collect(); let mut order = vec![];
        while let Some(o) = left.pop() { if needs.contains_key(&o) { continue; } let n = self.needs(o); left.extend(&n); needs.insert(o, n); order.push(o); }
        order.sort_unstable(); let mut done: HashMap<Id<Object>, Made> = HashMap::with_capacity(order.len());
        while !order.is_empty() {
            let (mut now, mut later): (Vec<_>, Vec<_>) = order.into_iter().partition(|o| needs[o].iter().all(|n| done.contains_key(n)));
            if now.is_empty() {
                // Walk along what is missing until an object repeats: that stretch is the cycle.
                let mut path = vec![later[0]]; let ring = loop { let last = path[path.len() - 1]; let Some(&n) = needs[&last].iter().find(|n| !done.contains_key(n)) else { break path.clone() }; if let Some(p) = path.iter().position(|x| *x == n) { break path[p..].to_vec(); } path.push(n); };
                let names: Vec<&str> = ring.iter().chain(ring.first()).filter_map(|o| self.doc.objects.get(*o)).map(|o| o.name.as_str()).collect(); let text = format!("modifiers: {}", names.join(" -> "));
                if !self.lenient { return Err(XenError::invalid(format!("dependency cycle: {text}"))); }
                self.report.cycles.push(text); let first = ring.iter().min().copied().unwrap_or(later[0]); later.retain(|o| *o != first); now = vec![first];
            }
            let made: Vec<(Id<Object>, Result<(Made, Vec<String>)>)> = now.par_iter().map(|o| (*o, self.make(*o, &done))).collect();
            for (o, r) in made { let (m, p) = r?; self.report.problems.extend(p); done.insert(o, m); }
            order = later;
        }
        Ok(done)
    }

    /// The object's own shape, before modifiers.
    fn base(&self, id: Id<Object>) -> Result<Made> {
        match self.object(id)?.data {
            ObjectData::Mesh(i) => {
                let m = self.doc.meshes.get(i).ok_or_else(|| XenError::not_found("its mesh (it was deleted)"))?; let name = cache::name(m); let Some(k) = &m.shape_keys else { return Ok(Made { mesh: m.clone(), key: name }) };
                let (values, time) = self.shapes.get(&i).cloned().unwrap_or_else(|| (k.keys.iter().map(|k| k.value).collect(), k.eval_time));
                let key = Hash::new("shapes").key(name).add(&values.iter().map(|v| v.to_bits()).collect::<Vec<_>>()).add(&time.to_bits()).end();
                cached(key, || {
                    let mut o = Mesh { shape_keys: None, ..(**m).clone() }; let p = xen_anim::mix_shape_keys_with(m, &values, time);
                    if p != o.positions { let before = Mesh { shape_keys: None, ..(**m).clone() }; o.positions = p; xen_anim::retarget_custom_normals(&before, &mut o); } Ok(o)
                })
            }
            ObjectData::Curve(i) => {
                let c = self.doc.curves.get(i).ok_or_else(|| XenError::not_found("its curve (it was deleted)"))?;
                let other = |o: Option<Id<Object>>| match self.doc.objects.get(o?)?.data { ObjectData::Curve(b) => self.doc.curves.get(b), _ => None };
                let refs = Refs { bevel: other(c.bevel_object.or_else(|| c.props.object("bevel_object"))), taper: other(c.props.object("taper_object")), follow: other(c.props.object("follow_curve")), font: None };
                cached(Hash::new("curve").add(c).add(&(refs.bevel, refs.taper, refs.follow)).end(), || { let mut m = if c.kind == "FONT" { text_to_mesh_with(c, &refs)? } else { curve_to_mesh_with(c, &refs)? }; if m.materials.is_empty() { m.materials = c.materials.clone(); } Ok(m) })
            }
            _ => Err(XenError::invalid("has no mesh")),
        }
    }
    /// The finished mesh, and in lenient mode the modifiers left out and why.
    fn make(&self, id: Id<Object>, done: &HashMap<Id<Object>, Made>) -> Result<(Made, Vec<String>)> {
        let o = self.object(id)?; let mut out = vec![]; let named = |e: XenError, m: &str| wrap(e, &format!("object '{}'{m}", o.name));
        let mut now = match self.base(id) { Ok(m) => m, Err(e) if self.lenient => { let e = named(e, ""); return Ok((Made { mesh: Arc::new(Mesh { name: o.name.clone(), ..Default::default() }), key: Hash::new("none").add(&e.to_string()).end() }, vec![e.to_string()])) } Err(e) => return Err(named(e, "")) };
        for m in self.active(o) {
            match self.step(id, m, &now, done) { Ok(Some(n)) => now = n, Ok(None) => {} Err(e) => { let e = named(e, &format!(", modifier '{}'", m.name)); if !self.lenient { return Err(e); } out.push(format!("{e}; the modifier was left out")); } }
        }
        Ok((now, out))
    }
    /// One modifier; None: it changes nothing.
    pub fn step(&self, id: Id<Object>, m: &Modifier, now: &Made, done: &HashMap<Id<Object>, Made>) -> Result<Option<Made>> {
        let own = self.matrix(id); let to_own = |o: Id<Object>| own.as_dmat4().inverse() * self.matrix(o).as_dmat4(); let p = &m.props; let mut h = Hash::new(&m.kind); h.key(now.key).add(&self.render);
        match m.kind.as_str() {
            "ARMATURE" => {
                let Some(a) = p.object("object") else { return Ok(None) }; let rig = self.object(a)?; let ObjectData::Armature(ai) = rig.data else { return Err(XenError::invalid(format!("'{}' is not an armature", rig.name))) };
                if p.bool("use_multi_modifier") { return Err(XenError::unsupported("use_multi_modifier of the Armature modifier")); }
                let arm = self.doc.armatures.get(ai).ok_or_else(|| XenError::not_found("the armature's data"))?; let pose = self.pose(a).ok_or_else(|| XenError::not_found("the armature's pose"))?; let to = to_own(a).as_mat4();
                let opt = xen_anim::SkinOptions { preserve_volume: p.bool("use_deform_preserve_volume"), vertex_groups: p.bool("use_vertex_groups"), envelopes: p.bool("use_bone_envelopes"), mask: p.str("vertex_group").into(), invert_mask: p.bool("invert_vertex_group") };
                h.mat(&to).add(&opt).add(&arm.bones); for b in pose.bones.values() { h.mat(b); }
                cached(h.end(), || xen_anim::skin_with(&now.mesh, arm, pose, to, &opt)).map(Some)
            }
            "BOOLEAN" => {
                let ops = self.operands(id, m); if ops.is_empty() { return Ok(None); } let mut others: Vec<(&Mesh, Mat4)> = Vec::with_capacity(ops.len());
                for o in &ops { let Some(k) = done.get(o) else { return Err(XenError::invalid(format!("its operand '{}' depends on this object", self.object(*o)?.name))) }; let to = to_own(*o).as_mat4(); h.key(k.key).mat(&to); others.push((&k.mesh, to)); }
                let op = match p.str("operation") { "UNION" => BoolOp::Union, "INTERSECT" => BoolOp::Intersect, "DIFFERENCE" => BoolOp::Difference, x => return Err(XenError::invalid(format!("operation '{x}'"))) };
                let opt = BoolOptions { self_intersect: p.bool("use_self"), hole_tolerant: p.bool("use_hole_tolerant"), material_transfer: p.str("material_mode") == "TRANSFER", ..Default::default() };
                h.add(&p.str("operation")).add(&(opt.self_intersect, opt.hole_tolerant, opt.material_transfer)); cached(h.end(), || boolean(&now.mesh, &others, op, &opt)).map(Some)
            }
            "NODES" => Err(XenError::unsupported("geometry nodes on a mesh (they work on hair curves)")),
            _ => {
                let mut sure = true; h.props(&p.values);
                for v in p.values.values() {
                    match v {
                        PropValue::Ref(DataRef::Object(o)) => { h.mat(&to_own(*o).as_mat4()); if let Some(d) = done.get(o) { h.key(d.key); } if let Some(ObjectData::Curve(c)) = self.doc.objects.get(*o).map(|o| o.data) { h.add(&self.doc.curves.get(c)); } if let Some(p) = self.pose(*o) { for b in p.bones.values() { h.mat(b); } } }
                        // What else it may read is not in the key: such results are not kept.
                        PropValue::Ref(_) => sure = false, _ => {}
                    }
                }
                // Few modifiers look at where the object is; those that do are kept under a key with its place.
                let key = h.end(); let here = h.mat(&own).end(); if sure { if let Some(mesh) = cache::get(key) { return Ok(Some(Made { mesh, key })); } if let Some(mesh) = cache::get(here) { return Ok(Some(Made { mesh, key: here })); } }
                let ctx = Ctx { frame: self, own, done, placed: Default::default() }; let mesh = Arc::new(xen_modify::apply(&now.mesh, m, &ctx)?); if !sure { return Ok(Some(Made { key: cache::name(&mesh), mesh })); }
                let key = if ctx.placed.into_inner() { here } else { key }; cache::put(key, &mesh); Ok(Some(Made { mesh, key }))
            }
        }
    }
}
fn cached(key: Key, make: impl FnOnce() -> Result<Mesh>) -> Result<Made> { if let Some(mesh) = cache::get(key) { return Ok(Made { mesh, key }); } let mesh = Arc::new(make()?); cache::put(key, &mesh); Ok(Made { mesh, key }) }
/// The same error with the place it happened in front.
pub(crate) fn wrap(e: XenError, at: &str) -> XenError { match e { XenError::Invalid(m) => XenError::Invalid(format!("{at}: {m}")), XenError::NotFound(m) => XenError::NotFound(format!("{at}: {m}")), XenError::Unsupported(m) => XenError::Unsupported(format!("{at}: {m}")), e => e } }

struct Ctx<'a> { frame: &'a Frame, own: Mat4, done: &'a HashMap<Id<Object>, Made>, /// Whether world matrices were asked for.
    placed: std::sync::atomic::AtomicBool }
impl Ctx<'_> { fn place(&self) { self.placed.store(true, std::sync::atomic::Ordering::Relaxed); } }
impl xen_modify::ModCtx for Ctx<'_> {
    fn object_mesh(&self, id: Id<Object>) -> Result<(Arc<Mesh>, Mat4)> { let o = self.frame.object(id)?; let m = self.done.get(&id).ok_or_else(|| XenError::invalid(format!("'{}' has no mesh, or depends on this object", o.name)))?; Ok((m.mesh.clone(), (self.own.as_dmat4().inverse() * self.frame.matrix(id).as_dmat4()).as_mat4())) }
    fn render(&self) -> bool { self.frame.render }
    fn object_matrix(&self, id: Id<Object>) -> Mat4 { self.place(); self.frame.matrix(id) }
    fn document(&self) -> Option<&Document> { Some(&self.frame.doc) }
    fn own_matrix(&self) -> Mat4 { self.place(); self.own }
}

/// Surfaces for the Shrinkwrap constraint. The targets are evaluated on their own, each once.
#[derive(Default)]
pub struct Surfaces { made: RefCell<HashMap<Id<Object>, std::rc::Rc<Surface>>> }
/// `smooth`: normals of all corners, when some face is smooth. `flat`: which faces are not.
struct Surface { mesh: Arc<Mesh>, tree: Bvh, verts: KdTree, tris: Vec<LoopTri>, smooth: Vec<Vec3>, flat: Vec<bool> }
impl Surface {
    fn hit(&self, h: Hit) -> SurfaceHit {
        let f = h.face as usize; let normal = if self.smooth.is_empty() || self.flat.get(f) == Some(&true) { self.mesh.face_normal(f) } else { let c = self.tris[h.tri as usize].corners; (0..3).map(|k| self.smooth[c[k] as usize] * h.bary[k]).sum::<Vec3>().normalize_or(h.normal) };
        SurfaceHit { position: h.position.as_dvec3(), normal: normal.as_dvec3(), flat: h.normal.as_dvec3() }
    }
}
impl Surfaces {
    fn of(&self, ev: &Evaluator, o: Id<Object>) -> Result<std::rc::Rc<Surface>> {
        if let Some(s) = self.made.borrow().get(&o) { return Ok(s.clone()); }
        let doc = ev.base(); let mut own = Evaluator::new(doc, ev.frame()); own.settle_all()?; let mut world = HashMap::new(); let mut poses = HashMap::new();
        // Only what the target's modifiers may read; a target that itself depends on Shrinkwrap is an error there.
        let mut f = Frame { doc: Arc::new(own.document()), world: HashMap::new(), poses: HashMap::new(), shapes: doc.meshes.iter().filter_map(|(i, _)| own.shapes(i).map(|s| (i, (s.values.clone(), s.eval_time)))).collect(), render: false, lenient: false, report: Report::default() };
        let (mut left, mut seen) = (vec![o], HashSet::new());
        while let Some(x) = left.pop() {
            if !seen.insert(x) { continue; } world.insert(x, own.world(x)?.as_mat4()); let ob = f.object(x)?; if matches!(ob.data, ObjectData::Armature(_)) { poses.insert(x, own.pose(x)?); }
            for m in &ob.modifiers { for v in m.props.values.values() { match v { PropValue::Ref(DataRef::Object(t)) if doc.objects.contains(*t) => left.push(*t), PropValue::Ref(DataRef::Collection(c)) => left.extend(f.members(*c)), _ => {} } } }
        }
        f.world = world; f.poses = poses; let mesh = f.meshes(&[o])?.remove(&o).ok_or_else(|| XenError::invalid(format!("Shrinkwrap target '{}' has no mesh", ev.object(o).map(|o| o.name.as_str()).unwrap_or(""))))?.mesh;
        let flat = mesh.bools("sharp_face", Domain::Face).map(<[bool]>::to_vec).unwrap_or_default(); let all_flat = flat.len() == mesh.faces_len() && flat.iter().all(|f| *f);
        let s = std::rc::Rc::new(Surface { tree: Bvh::new(&mesh), verts: KdTree::new(&mesh.positions), tris: mesh.loop_tris(), smooth: if all_flat { vec![] } else { mesh.corner_normals() }, flat, mesh }); self.made.borrow_mut().insert(o, s.clone()); Ok(s)
    }
}
impl Geometry for Surfaces {
    fn nearest(&self, ev: &mut Evaluator, o: Id<Object>, p: DVec3, vertices_only: bool) -> Result<Option<SurfaceHit>> {
        let s = self.of(ev, o)?; let p = p.as_vec3();
        if vertices_only { return Ok(s.verts.nearest(p).map(|(i, _)| SurfaceHit { position: s.mesh.positions[i as usize].as_dvec3(), normal: DVec3::Z, flat: DVec3::Z })); }
        Ok(s.tree.nearest(p, f32::INFINITY).map(|h| s.hit(h)))
    }
    fn ray(&self, ev: &mut Evaluator, o: Id<Object>, origin: DVec3, dir: DVec3) -> Result<Vec<SurfaceHit>> { let s = self.of(ev, o)?; let mut h = s.tree.ray_all(origin.as_vec3(), dir.as_vec3(), f32::INFINITY); h.sort_by(|a, b| a.distance.total_cmp(&b.distance).then(a.tri.cmp(&b.tri))); Ok(h.into_iter().map(|h| s.hit(h)).collect()) }
}

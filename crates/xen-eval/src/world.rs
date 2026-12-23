//! One frame of a document: first every transform, pose and driven value, then the meshes, level by level.
use crate::{nodes, cache::{self, Hash, Key, Notes}, kept, EvalOptions};
use rayon::prelude::*;
use std::{collections::{HashMap, HashSet}, sync::{Arc, Mutex, PoisonError}};
use xen_anim::{Evaluator, Geometry, PointValue, Pose, Report, SurfaceHit};
use xen_bool::{boolean_report, BoolOp, BoolOptions, BoolReport};
use xen_core::{glam::DVec3, *};
use xen_mesh::curve::{curve_to_mesh_with, text_to_mesh_with, Refs};
use xen_mesh::query::{Bvh, Hit, KdTree};

#[derive(Clone)]
pub struct Made { pub mesh: Arc<Mesh>, pub key: Key, /// Grids of a volume object.
    pub volumes: Option<Arc<Vec<VolumeGrid>>> }
#[derive(Clone)]
pub struct Frame {
    /// With animated and driven values written in.
    pub doc: Arc<Document>,
    pub world: HashMap<Id<Object>, Mat4>,
    poses: HashMap<Id<Object>, Arc<Pose>>,
    pub render: bool,
    pub lenient: bool,
    /// Set while simulations go on to this frame; otherwise they only show what they have.
    pub step: Option<i32>,
    frame: f32,
    pub report: Report,
}

/// Where an object pointer only gives a place, not a surface.
const PLACES: [&str; 8] = ["mirror_object", "offset_object", "origin", "object_from", "object_to", "texture_coords_object", "start_position_object", "mask_tex_map_object"];
const PLACE_KINDS: [&str; 5] = ["ARMATURE", "CAST", "HOOK", "SCREW", "NORMAL_EDIT"];

impl Frame {
    /// Every transform of the document at `opt.frame`.
    pub fn new(doc: &Document, opt: &EvalOptions, lenient: bool) -> Result<Self> {
        if let Some(f) = kept::frame(doc, opt, lenient) { return Ok(f); }
        let host = Surfaces::default(); let mut ev = Evaluator::new(doc, opt.frame).lenient(lenient).with_geometry(&host).fresh(opt.render); let poses = ev.solve_all()?;
        let mut world = HashMap::with_capacity(doc.objects.len()); for (id, _) in doc.objects.iter() { world.insert(id, ev.world(id)?.as_mat4()); }
        if !lenient && !ev.report.cycles.is_empty() { return Err(XenError::invalid(format!("dependency cycle: {}", ev.report.cycles.join("; ")))); }
        let report = std::mem::take(&mut ev.report); let f = Self { doc: Arc::new(ev.into_document()), world, poses, render: opt.render, lenient, step: None, frame: opt.frame, report }; kept::put_frame(doc, opt, lenient, &f); Ok(f)
    }
    pub fn object(&self, id: Id<Object>) -> Result<&Object> { self.doc.objects.get(id).ok_or_else(|| XenError::not_found(format!("object {id:?} (it was deleted)"))) }
    pub fn frame(&self) -> f32 { self.frame }
    pub fn matrix(&self, id: Id<Object>) -> Mat4 { self.world.get(&id).copied().unwrap_or(Mat4::IDENTITY) }
    pub fn pose(&self, id: Id<Object>) -> Option<&Pose> { self.poses.get(&id).map(|p| &**p) }
    /// An object parented to a lattice or an armature "with deform" is deformed by it before its own modifiers.
    fn from_parent(&self, o: &Object) -> Option<Modifier> {
        let p = o.parent.filter(|_| o.parent_bone.is_none())?; let kind = match (o.props.str("parent_type"), self.doc.objects.get(p)?.data) { ("LATTICE", ObjectData::Block(b)) if self.doc.blocks.get(b)?.kind == "Lattice" => "LATTICE", ("ARMATURE", ObjectData::Armature(_)) => "ARMATURE", _ => return None };
        let mut m = Modifier::new("parent", kind).ok()?; m.props.set_raw("object", PropValue::Ref(DataRef::Object(p))); Some(m)
    }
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
        let first = self.from_parent(o); for m in first.iter().chain(self.active(o)) {
            if crate::sim::is_sim(m) { out.extend(crate::sim::needs(self, id, m)); }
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
    pub(crate) fn has_mesh(&self, id: Id<Object>) -> bool { match self.doc.objects.get(id).map(|o| o.data) { Some(ObjectData::Mesh(_)) => true, Some(ObjectData::Curve(c)) => self.doc.curves.get(c).is_some_and(|c| c.kind != "HAIR"), Some(ObjectData::Block(b)) => self.doc.blocks.contains(b), _ => false } }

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
                let m = self.doc.meshes.get(i).ok_or_else(|| XenError::not_found("its mesh (it was deleted)"))?; let name = cache::name(m); if m.shape_keys.is_none() { return Ok(Made { mesh: m.clone(), key: name, volumes: None }); }
                let ShapeValues { values, eval_time: time } = self.doc.shape_values(i).unwrap_or_default();
                let key = Hash::new("shapes").key(name).add(&values.iter().map(|v| v.to_bits()).collect::<Vec<_>>()).add(&time.to_bits()).end();
                cached(key, || {
                    let mut o = Mesh { shape_keys: None, ..(**m).clone() }; let p = xen_anim::mix_shape_keys_with(m, &values, time);
                    if p != o.positions { let before = Mesh { shape_keys: None, ..(**m).clone() }; o.positions = p; xen_anim::retarget_custom_normals(&before, &mut o); } Ok((o, vec![]))
                }).map(|r| r.0)
            }
            ObjectData::Curve(i) => {
                let c = self.doc.curves.get(i).ok_or_else(|| XenError::not_found("its curve (it was deleted)"))?;
                let other = |o: Option<Id<Object>>| match self.doc.objects.get(o?)?.data { ObjectData::Curve(b) => self.doc.curves.get(b), _ => None };
                let refs = Refs { bevel: other(c.bevel_object.or_else(|| c.props.object("bevel_object"))), taper: other(c.props.object("taper_object")), follow: other(c.props.object("follow_curve")), font: None };
                cached(Hash::new("curve").add(c).add(&(refs.bevel, refs.taper, refs.follow)).end(), || { let mut m = if c.kind == "FONT" { text_to_mesh_with(c, &refs)? } else { curve_to_mesh_with(c, &refs)? }; if m.materials.is_empty() { m.materials = c.materials.clone(); } Ok((m, vec![])) }).map(|r| r.0)
            }
            ObjectData::Block(b) => crate::blocks::base(self, id, b),
            _ => Err(XenError::invalid("has no mesh")),
        }
    }
    /// The finished mesh, with remarks, and in lenient mode the modifiers left out and why.
    fn make(&self, id: Id<Object>, done: &HashMap<Id<Object>, Made>) -> Result<(Made, Vec<String>)> {
        let o = self.object(id)?; let mut out = vec![]; let named = |e: XenError, m: &str| wrap(e, &format!("object '{}'{m}", o.name));
        let mut now = match self.base(id) { Ok(m) => m, Err(e) if self.lenient => { let e = named(e, ""); return Ok((Made { mesh: Arc::new(Mesh { name: o.name.clone(), ..Default::default() }), key: Hash::new("none").add(&e.to_string()).end(), volumes: None }, vec![e.to_string()])) } Err(e) => return Err(named(e, "")) };
        let first = self.from_parent(o); let mods: Vec<&Modifier> = first.iter().chain(self.active(o)).collect(); let mut i = 0;
        while i < mods.len() {
            // Cutters of one kind in a row are cut in one go; if that cannot be done, each says for itself what is wrong.
            let mut n = 1; if batches(mods[i]) { while i + n < mods.len() && same_cut(mods[i], mods[i + n]) { n += 1; } }
            let r = if n > 1 { self.cuts(id, &mods[i..i + n], &now, done).or_else(|_| { n = 1; self.step(id, mods[i], &now, done) }) } else { self.step(id, mods[i], &now, done) };
            match r {
                Ok(Some((m, notes))) => { now = m; out.extend(notes.iter().map(|(k, t)| format!("object '{}', modifier '{}': {t}", o.name, mods[i + k].name))); } Ok(None) => {}
                Err(e) => { let e = named(e, &format!(", modifier '{}'", mods[i].name)); if !self.lenient { return Err(e); } out.push(format!("{e}; the modifier was left out")); }
            } i += n;
        }
        Ok((now, out))
    }
    /// Booleans with the same operation and options, in one go when that surely gives what one after another gives.
    fn cuts(&self, id: Id<Object>, mods: &[&Modifier], now: &Made, done: &HashMap<Id<Object>, Made>) -> Result<Option<(Made, Notes)>> {
        let from = self.matrix(id).as_dmat4().inverse(); let p = &mods[0].props; let mut h = Hash::new("BOOLEAN"); h.key(now.key).add(&self.render); let mut others: Vec<(&Mesh, Mat4)> = vec![]; let mut ends = Vec::with_capacity(mods.len());
        for m in mods {
            for o in self.operands(id, m) { let Some(k) = done.get(&o) else { return Err(XenError::invalid(format!("its operand '{}' depends on this object", self.object(o)?.name))) }; let to = (from * self.matrix(o).as_dmat4()).as_mat4(); h.key(k.key).mat(&to); others.push((&k.mesh, to)); }
            ends.push(others.len()); h.add(&others.len());
        }
        if others.is_empty() { return Ok(None); }
        let op = match p.str("operation") { "UNION" => BoolOp::Union, "INTERSECT" => BoolOp::Intersect, "DIFFERENCE" => BoolOp::Difference, x => return Err(XenError::invalid(format!("operation '{x}'"))) };
        let opt = BoolOptions { self_intersect: p.bool("use_self"), hole_tolerant: p.bool("use_hole_tolerant"), material_transfer: p.str("material_mode") == "TRANSFER", ..Default::default() };
        h.add(&p.str("operation")).add(&(opt.self_intersect, opt.hole_tolerant, opt.material_transfer));
        cached(h.end(), || {
            let note = |k: usize, r: &BoolReport| remarks(r).into_iter().map(move |t| (k, t)).collect::<Vec<_>>();
            // Open or crossing surfaces have no plain inside; for those the order may count.
            if let Ok((m, r)) = boolean_report(&now.mesh, &others, op, &opt) && (mods.len() == 1 || !r.uncertain && !r.self_crossing && r.open_operands.is_empty() && r.backward_tris == 0) { return Ok((m, note(0, &r))); }
            let mut mesh = (*now.mesh).clone(); let mut notes = vec![]; let mut start = 0;
            for (k, &end) in ends.iter().enumerate() { if end > start { let (m, r) = boolean_report(&mesh, &others[start..end], op, &opt)?; notes.extend(note(k, &r)); mesh = m; } start = end; } Ok((mesh, notes))
        }).map(Some)
    }
    /// One modifier; None: it changes nothing.
    pub fn step(&self, id: Id<Object>, m: &Modifier, now: &Made, done: &HashMap<Id<Object>, Made>) -> Result<Option<(Made, Notes)>> {
        let own = self.matrix(id); let to_own = |o: Id<Object>| own.as_dmat4().inverse() * self.matrix(o).as_dmat4(); let p = &m.props; let mut h = Hash::new(&m.kind); h.key(now.key).add(&self.render);
        match m.kind.as_str() {
            "ARMATURE" => {
                let Some(a) = p.object("object") else { return Ok(None) }; let rig = self.object(a)?; let ObjectData::Armature(ai) = rig.data else { return Err(XenError::invalid(format!("'{}' is not an armature", rig.name))) };
                if p.bool("use_multi_modifier") { return Err(XenError::unsupported("use_multi_modifier of the Armature modifier")); }
                let arm = self.doc.armatures.get(ai).ok_or_else(|| XenError::not_found("the armature's data"))?; let pose = self.pose(a).ok_or_else(|| XenError::not_found("the armature's pose"))?; let to = to_own(a).as_mat4();
                let opt = xen_anim::SkinOptions { preserve_volume: p.bool("use_deform_preserve_volume"), vertex_groups: p.bool("use_vertex_groups"), envelopes: p.bool("use_bone_envelopes"), mask: p.str("vertex_group").into(), invert_mask: p.bool("invert_vertex_group") };
                h.mat(&to).add(&opt).add(&arm.bones); for b in pose.bones.values() { h.mat(b); }
                cached(h.end(), || Ok((xen_anim::skin_with(&now.mesh, arm, pose, to, &opt)?, vec![]))).map(Some)
            }
            "COLLISION" | "SURFACE" => Ok(None),
            "PARTICLE_INSTANCE" => Ok(crate::psys::copies(self, id, m, &now.mesh)?.map(|m| { let m = Arc::new(m); (Made { key: cache::name(&m), mesh: m, volumes: None }, Notes::default()) })),
            "EXPLODE" => Ok(crate::psys::explode(self, id, m, &now.mesh)?.map(|m| { let m = Arc::new(m); (Made { key: cache::name(&m), mesh: m, volumes: None }, Notes::default()) })),
            _ if crate::sim::is_sim(m) => Ok(crate::sim::modifier(self, id, m, now, done)?.map(|m| (m, Notes::default()))),
            "BOOLEAN" => self.cuts(id, &[m], now, done),
            "MESH_TO_VOLUME" | "VOLUME_DISPLACE" => crate::volumes::step(self, id, m, now, done),
            "NODES" if let Some((angle, over)) = crate::files::by_angle(&self.doc, m) => cached(h.add(&angle.to_bits()).add(&over).end(), || { let mut n = (*now.mesh).clone(); crate::files::shade(&mut n, angle, over)?; Ok((n, vec![])) }).map(Some),
            "NODES" => Err(XenError::unsupported("geometry nodes on a mesh (they work on hair curves)")),
            _ => {
                let mut sure = true; h.props(&p.values); if matches!(m.kind.as_str(), "WAVE" | "BUILD" | "OCEAN" | "MESH_CACHE") { h.add(&self.doc.scene.frame); }
                for v in p.values.values() {
                    match v {
                        PropValue::Ref(DataRef::Object(o)) => { h.mat(&to_own(*o).as_mat4()); if let Some(d) = done.get(o) { h.key(d.key); } if let Some(ObjectData::Curve(c)) = self.doc.objects.get(*o).map(|o| o.data) { h.add(&self.doc.curves.get(c)); } if let Some(p) = self.pose(*o) { for b in p.bones.values() { h.mat(b); } } }
                        PropValue::Ref(DataRef::Block(b)) => { h.add(&self.doc.blocks.item_stamp(*b)); if let Some(DataRef::Image(i)) = self.doc.blocks.get(*b).and_then(|b| b.props.get("image")).and_then(|v| v.as_ref()) { h.add(&self.doc.images.item_stamp(i)); } }
                        // What else it may read is not in the key: such results are not kept.
                        PropValue::Ref(_) => sure = false, _ => {}
                    }
                }
                // Few modifiers look at where the object is; those that do are kept under a key with its place.
                let key = h.end(); let here = h.mat(&own).end(); if sure { if let Some((mesh, notes)) = cache::get(key) { return Ok(Some((Made { mesh, key, volumes: None }, notes))); } if let Some((mesh, notes)) = cache::get(here) { return Ok(Some((Made { mesh, key: here, volumes: None }, notes))); } }
                let ctx = Ctx { frame: self, own, done, placed: Default::default() }; let (mesh, notes) = xen_modify::apply_report(&now.mesh, m, &ctx)?; let mesh = Arc::new(mesh); let notes: Notes = Arc::new(notes.into_iter().map(|t| (0, t)).collect()); if !sure { return Ok(Some((Made { key: cache::name(&mesh), mesh, volumes: None }, notes))); }
                let key = if ctx.placed.into_inner() { here } else { key }; cache::put(key, &mesh, &notes); Ok(Some((Made { mesh, key, volumes: None }, notes)))
            }
        }
    }
}
pub(crate) fn cached(key: Key, make: impl FnOnce() -> Result<(Mesh, Vec<(usize, String)>)>) -> Result<(Made, Notes)> { if let Some((mesh, notes)) = cache::get(key) { return Ok((Made { mesh, key, volumes: None }, notes)); } let (mesh, notes) = make()?; let (mesh, notes) = (Arc::new(mesh), Arc::new(notes)); cache::put(key, &mesh, &notes); Ok((Made { mesh, key, volumes: None }, notes)) }
/// Taking away or adding several solids one after another gives what doing it at once gives; intersecting does not go by the same rule.
fn batches(m: &Modifier) -> bool { m.kind == "BOOLEAN" && matches!(m.props.str("operation"), "DIFFERENCE" | "UNION") }
fn same_cut(a: &Modifier, b: &Modifier) -> bool { batches(b) && a.props.str("operation") == b.props.str("operation") && a.props.str("material_mode") == b.props.str("material_mode") && ["use_self", "use_hole_tolerant"].iter().all(|k| a.props.bool(k) == b.props.bool(k)) }
fn remarks(r: &BoolReport) -> Vec<String> {
    let mut out = vec![]; if r.uncertain { out.push(format!("inside and outside contradict each other where these surfaces meet, so parts were kept or dropped by winding number alone; check the result ({} open edges, {} edges with more than two faces)", r.open_edges, r.non_manifold_edges)); }
    if r.backward_tris > 0 { out.push(format!("{} triangles along the cut face against their polygon", r.backward_tris)); } out
}
/// The same error with the place it happened in front.
pub(crate) fn wrap(e: XenError, at: &str) -> XenError { match e { XenError::Invalid(m) => XenError::Invalid(format!("{at}: {m}")), XenError::NotFound(m) => XenError::NotFound(format!("{at}: {m}")), XenError::Unsupported(m) => XenError::Unsupported(format!("{at}: {m}")), e => e } }

pub(crate) struct Ctx<'a> { pub frame: &'a Frame, pub own: Mat4, pub done: &'a HashMap<Id<Object>, Made>, /// Whether world matrices were asked for.
    pub placed: std::sync::atomic::AtomicBool }
impl Ctx<'_> { fn place(&self) { self.placed.store(true, std::sync::atomic::Ordering::Relaxed); } }
impl xen_modify::ModCtx for Ctx<'_> {
    fn object_mesh(&self, id: Id<Object>) -> Result<(Arc<Mesh>, Mat4)> { let o = self.frame.object(id)?; let m = self.done.get(&id).ok_or_else(|| XenError::invalid(format!("'{}' has no mesh, or depends on this object", o.name)))?; Ok((m.mesh.clone(), (self.own.as_dmat4().inverse() * self.frame.matrix(id).as_dmat4()).as_mat4())) }
    fn object_volumes(&self, id: Id<Object>) -> Result<Arc<Vec<VolumeGrid>>> { let o = self.frame.object(id)?; self.done.get(&id).and_then(|m| m.volumes.clone()).ok_or_else(|| XenError::invalid(format!("'{}' is not a volume, or depends on this object", o.name))) }
    fn bone_matrix(&self, id: Id<Object>, bone: &str) -> Option<Mat4> { self.frame.pose(id)?.get(bone).copied() }
    fn render(&self) -> bool { self.frame.render }
    fn object_matrix(&self, id: Id<Object>) -> Mat4 { self.place(); self.frame.matrix(id) }
    fn document(&self) -> Option<&Document> { Some(&self.frame.doc) }
    fn own_matrix(&self) -> Mat4 { self.place(); self.own }
}

/// Surfaces for the Shrinkwrap constraint. The targets are evaluated on their own, each once.
#[derive(Default)]
pub struct Surfaces { made: Mutex<HashMap<Id<Object>, Arc<Surface>>> }
/// `smooth`: normals of all corners, when some face is smooth. `flat`: which faces are not.
struct Surface { mesh: Arc<Mesh>, tree: Bvh, verts: KdTree, tris: Vec<LoopTri>, smooth: Vec<Vec3>, flat: Vec<bool> }
impl Surface {
    fn hit(&self, h: Hit) -> SurfaceHit {
        let f = h.face as usize; let normal = if self.smooth.is_empty() || self.flat.get(f) == Some(&true) { self.mesh.face_normal(f) } else { let c = self.tris[h.tri as usize].corners; (0..3).map(|k| self.smooth[c[k] as usize] * h.bary[k]).sum::<Vec3>().normalize_or(h.normal) };
        SurfaceHit { position: h.position.as_dvec3(), normal: normal.as_dvec3(), flat: h.normal.as_dvec3() }
    }
}
impl Surfaces {
    fn of(&self, ev: &Evaluator, o: Id<Object>) -> Result<Arc<Surface>> {
        if let Some(s) = self.made.lock().unwrap_or_else(PoisonError::into_inner).get(&o) { return Ok(s.clone()); }
        let doc = ev.base(); let mut own = Evaluator::new(doc, ev.frame()); own.settle_all()?; let mut world = HashMap::new(); let mut poses = HashMap::new();
        // Only what the target's modifiers may read; a target that itself depends on Shrinkwrap is an error there.
        let mut f = Frame { doc: Arc::new(own.document()), world: HashMap::new(), poses: HashMap::new(), render: false, lenient: false, step: None, frame: ev.frame(), report: Report::default() };
        let (mut left, mut seen) = (vec![o], HashSet::new());
        while let Some(x) = left.pop() {
            if !seen.insert(x) { continue; } world.insert(x, own.world(x)?.as_mat4()); let ob = f.object(x)?; if matches!(ob.data, ObjectData::Armature(_)) { poses.insert(x, Arc::new(own.pose(x)?)); }
            for m in &ob.modifiers { for v in m.props.values.values() { match v { PropValue::Ref(DataRef::Object(t)) if doc.objects.contains(*t) => left.push(*t), PropValue::Ref(DataRef::Collection(c)) => left.extend(f.members(*c)), _ => {} } } }
        }
        f.world = world; f.poses = poses; let mesh = f.meshes(&[o])?.remove(&o).ok_or_else(|| XenError::invalid(format!("Shrinkwrap target '{}' has no mesh", ev.object(o).map(|o| o.name.as_str()).unwrap_or(""))))?.mesh;
        let flat = mesh.bools("sharp_face", Domain::Face).map(<[bool]>::to_vec).unwrap_or_default(); let all_flat = flat.len() == mesh.faces_len() && flat.iter().all(|f| *f);
        let s = Arc::new(Surface { tree: Bvh::new(&mesh), verts: KdTree::new(&mesh.positions), tris: mesh.loop_tris(), smooth: if all_flat { vec![] } else { mesh.corner_normals() }, flat, mesh }); self.made.lock().unwrap_or_else(PoisonError::into_inner).insert(o, s.clone()); Ok(s)
    }
}
impl Geometry for Surfaces {
    fn group(&self, ev: &mut Evaluator, o: Id<Object>, name: &str) -> Result<Option<(DVec3, DVec3)>> {
        let s = self.of(ev, o)?; let Some(g) = s.mesh.vertex_groups.iter().position(|x| x == name) else { return Ok(None) }; let (mut p, mut n, mut sum) = (DVec3::ZERO, DVec3::ZERO, 0.0); let normals = s.mesh.vertex_normals();
        for (i, l) in s.mesh.weights.iter().enumerate() { for &(k, w) in l { if k as usize == g { let w = w as f64; sum += w; p += s.mesh.positions[i].as_dvec3() * w; n += normals[i].as_dvec3() * w; } } } Ok((sum > 0.0).then(|| (p / sum, n / sum)))
    }
    fn attribute(&self, ev: &mut Evaluator, o: Id<Object>, name: &str, domain: &str, index: usize) -> Result<Option<PointValue>> {
        let s = self.of(ev, o)?; let last = |n: usize| (n > 0).then(|| index.min(n - 1)); let v = |v: Vec3| PointValue::Vector(v.as_dvec3()); if name == "position" { return Ok(if domain == "POINT" { last(s.mesh.positions.len()).map(|i| v(s.mesh.positions[i])) } else { None }); }
        let d = match domain { "POINT" => Domain::Point, "EDGE" => Domain::Edge, "FACE" => Domain::Face, "CORNER" => Domain::Corner, _ => return Ok(None) };
        Ok(s.mesh.attributes.get(name).filter(|a| a.domain == d).and_then(|a| match &a.data { AttrData::Float3(x) => last(x.len()).map(|i| v(x[i])), AttrData::Quat(x) => last(x.len()).map(|i| PointValue::Quat(x[i].map(|x| x as f64))), _ => None }))
    }
    fn vertex(&self, ev: &mut Evaluator, o: Id<Object>, i: u32) -> Result<Option<DVec3>> { Ok(self.of(ev, o)?.mesh.positions.get(i as usize).map(|p| p.as_dvec3())) }
    fn nearest(&self, ev: &mut Evaluator, o: Id<Object>, p: DVec3, vertices_only: bool) -> Result<Option<SurfaceHit>> {
        let s = self.of(ev, o)?; let p = p.as_vec3();
        if vertices_only { return Ok(s.verts.nearest(p).map(|(i, _)| SurfaceHit { position: s.mesh.positions[i as usize].as_dvec3(), normal: DVec3::Z, flat: DVec3::Z })); }
        Ok(s.tree.nearest(p, f32::INFINITY).map(|h| s.hit(h)))
    }
    fn ray(&self, ev: &mut Evaluator, o: Id<Object>, origin: DVec3, dir: DVec3) -> Result<Vec<SurfaceHit>> { let s = self.of(ev, o)?; let mut h = s.tree.ray_all(origin.as_vec3(), dir.as_vec3(), f32::INFINITY); h.sort_by(|a, b| a.distance.total_cmp(&b.distance).then(a.tri.cmp(&b.tri))); Ok(h.into_iter().map(|h| s.hit(h)).collect()) }
}

//! Geometry nodes in the evaluation: the modifier, what it may read, and its curves, points, volumes and copies as things to draw.
use crate::{Report, cache::{self, Hash, Key, Notes}, world::{wrap, Frame, Made}};
use std::{collections::{BTreeMap, HashMap, HashSet}, sync::{Arc, Mutex}};
use xen_core::*;
use xen_geo::{curves::Fine, geo::*, nodes::attrs, run::{self, Host, Run}, value::*};

/// Of each object, what its nodes made beside the mesh (or instead of it).
#[derive(Clone, Default)]
pub struct Rests(Arc<Mutex<HashMap<Id<Object>, Arc<Geo>>>>);
impl Rests {
    pub fn get(&self, o: Id<Object>) -> Option<Arc<Geo>> { self.0.lock().unwrap_or_else(|e| e.into_inner()).get(&o).cloned() }
    fn put(&self, o: Id<Object>, g: Arc<Geo>) { self.0.lock().unwrap_or_else(|e| e.into_inner()).insert(o, g); }
}
type Kept = (Key, Arc<Geo>, Notes);
/// Finished geometries, the latest ones.
static KEPT: Mutex<Vec<Kept>> = Mutex::new(vec![]);
fn kept(k: Key) -> Option<(Arc<Geo>, Notes)> { let mut s = KEPT.lock().unwrap_or_else(|e| e.into_inner()); let i = s.iter().position(|e| e.0 == k)?; let e = s.remove(i); let r = (e.1.clone(), e.2.clone()); s.push(e); Some(r) }
fn keep(k: Key, g: &Arc<Geo>, n: &Notes) { let mut s = KEPT.lock().unwrap_or_else(|e| e.into_inner()); s.push((k, g.clone(), n.clone())); if s.len() > 64 { s.remove(0); } }
pub fn clear() { sims(|s| s.by.clear()); KEPT.lock().unwrap_or_else(|e| e.into_inner()).clear(); }

/// Hair without a mesh of its own.
pub fn hair(c: &Curve) -> Made { let mut h = Hash::new("hair"); h.curve(c); Made { mesh: Arc::new(Mesh { name: c.name.clone(), materials: c.materials.clone(), ..Default::default() }), key: h.end(), volumes: None } }

/// Every datablock a modifier's nodes may look at, those inside groups included.
struct Reads { objects: Vec<Id<Object>>, collections: Vec<Id<Collection>>, images: Vec<Id<Image>>, groups: Vec<Id<NodeGroup>>, /// Looks at where things are.
    place: bool, time: bool, camera: bool, sim: bool }
fn reads(f: &Frame, m: &Modifier) -> Reads {
    let mut r = Reads { objects: vec![], collections: vec![], images: vec![], groups: vec![], place: false, time: false, camera: false, sim: false }; let mut left: Vec<Id<NodeGroup>> = m.node_group.into_iter().collect(); let mut seen = HashSet::new();
    let see = |r: &mut Reads, v: &PropValue| match v { PropValue::Ref(DataRef::Object(o)) => r.objects.push(*o), PropValue::Ref(DataRef::Collection(c)) => r.collections.push(*c), PropValue::Ref(DataRef::Image(i)) => r.images.push(*i), _ => {} };
    for v in m.props.values.values() { see(&mut r, v); }
    while let Some(g) = left.pop() { if !seen.insert(g) { continue; } r.groups.push(g); let Some(g) = f.doc.node_groups.get(g) else { continue }; for s in &g.inputs { see(&mut r, &s.default); }
        for n in g.tree.nodes.values() { left.extend(n.group); for s in &n.inputs { see(&mut r, &s.default); } for v in n.props.values.values() { see(&mut r, v); } match n.idname.as_str() { "GeometryNodeObjectInfo" | "GeometryNodeCollectionInfo" | "GeometryNodeBoneInfo" | "GeometryNodeSelfObject" => r.place = true, "GeometryNodeInputSceneTime" => r.time = true, "GeometryNodeSimulationInput" => { r.time = true; r.sim = true; }, "GeometryNodeInputActiveCamera" | "GeometryNodeCameraInfo" => r.camera = true, _ => {} } } }
    r.objects.sort_unstable(); r.objects.dedup(); r.collections.sort_unstable(); r.collections.dedup(); r
}
/// Objects that have to be finished before this one.
pub fn needs(f: &Frame, own: Id<Object>, m: &Modifier) -> Vec<Id<Object>> { let r = reads(f, m); let mut o = r.objects; for c in r.collections { o.extend(f.members(c)); } o.retain(|o| *o != own && f.has_shape(*o)); o.sort_unstable(); o.dedup(); o }

/// What simulation zones held, by object, modifier and place in the tree, with a number that grows at every change.
#[derive(Default)]
struct Sims { by: HashMap<(Id<Object>, String, String), BTreeMap<i32, Vec<Val>>>, turn: u64 }
static SIMS: Mutex<Option<Sims>> = Mutex::new(None);
fn sims<T>(f: impl FnOnce(&mut Sims) -> T) -> T { f(SIMS.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(Default::default)) }

struct Here<'a> { f: &'a Frame, own: Id<Object>, modifier: &'a str, done: &'a HashMap<Id<Object>, Made> }
impl Host for Here<'_> {
    fn doc(&self) -> &Document { &self.f.doc }
    fn render(&self) -> bool { self.f.render }
    fn frame(&self) -> f32 { self.f.doc.scene.frame }
    fn sim_state(&self, path: &str) -> run::Sim { let now = self.frame().floor() as i32; sims(|s| { let k = (self.own, self.modifier.to_string(), path.to_string()); let Some(h) = s.by.get_mut(&k) else { return run::Sim::First };
        // Coming back to where it began starts it again, so that edits show.
        if h.first_key_value().is_none_or(|x| *x.0 >= now) { s.by.remove(&k); return run::Sim::First; } match h.range(..=now).next_back() { Some((f, v)) if *f == now => run::Sim::Done(v.clone()), Some((_, v)) => run::Sim::Before(v.clone()), None => run::Sim::First } }) }
    fn keep_sim(&self, path: &str, v: Vec<Val>) { let now = self.frame().floor() as i32; sims(|s| { s.turn += 1; s.by.entry((self.own, self.modifier.to_string(), path.to_string())).or_default().insert(now, v); }) }
    fn own(&self) -> Option<Id<Object>> { Some(self.own) }
    fn matrix(&self, o: Id<Object>) -> Mat4 { self.f.matrix(o) }
    fn geometry(&self, o: Id<Object>) -> Result<Geo> { if !self.f.has_shape(o) { return Ok(Geo::default()); } let Some(d) = self.done.get(&o) else { return Err(XenError::invalid(format!("'{}' depends on this object", self.f.object(o)?.name))) }; Ok(whole(self.f, o, d)) }
    fn bone(&self, o: Id<Object>, name: &str) -> Option<(Mat4, Mat4, f32)> { let ob = self.f.doc.objects.get(o)?; let ObjectData::Armature(a) = ob.data else { return None }; let b = self.f.doc.armatures.get(a)?.bone(name)?; Some((*self.f.pose(o)?.get(name)?, xen_anim::bone_rest_matrix(b), b.head.distance(b.tail))) }
}
/// An object's finished geometry with all its parts.
pub fn whole(f: &Frame, o: Id<Object>, d: &Made) -> Geo {
    match f.rests.get(o) { Some(r) => { let mut g = (*r).clone(); if g.mesh.is_some() { g.mesh = Some(d.mesh.clone()); } if g.volumes.is_some() { g.volumes = grids(d); } g } None => plain(f, o, d) }
}
/// Grids as nodes have them.
fn grids(d: &Made) -> Option<Arc<Vec<(String, Arc<xen_geo::grid::Grid>)>>> { d.volumes.as_ref().map(|v| Arc::new(v.iter().map(|v| (v.name.clone(), Arc::new(xen_geo::grid::Grid::from_core(v)))).collect())) }
/// What an object's data gives without nodes.
fn plain(f: &Frame, o: Id<Object>, d: &Made) -> Geo {
    match f.doc.objects.get(o).map(|o| o.data) {
        Some(ObjectData::Curve(c)) if f.is_hair(o) => f.doc.curves.get(c).map(|c| Geo::of_curves(Curves::from_core(c))).unwrap_or_default(),
        // A curve without thickness, filling or modifiers stays a curve.
        Some(ObjectData::Curve(c)) if d.mesh.faces_len() == 0 && f.doc.curves.get(c).is_some_and(|c| c.splines.iter().all(|s| s.across.is_none())) && f.doc.objects.get(o).is_some_and(|o| f.active(o).all(|m| m.kind == "NODES")) => f.doc.curves.get(c).map(|c| Geo::of_curves(Curves::from_core(c))).unwrap_or_default(),
        Some(ObjectData::Block(b)) => match f.doc.blocks.get(b).map(|b| b.kind.as_str()) { Some("PointCloud") if d.mesh.faces_len() == 0 => Geo { points: Some(d.mesh.clone()), ..Default::default() }, Some("Volume") => Geo { volumes: grids(d), ..Default::default() }, _ => Geo { mesh: Some(d.mesh.clone()), ..Default::default() } },
        _ => Geo { mesh: Some(d.mesh.clone()), ..Default::default() }
    }
}

pub fn step(f: &Frame, id: Id<Object>, m: &Modifier, now: &Made, done: &HashMap<Id<Object>, Made>) -> Result<Option<(Made, Notes)>> {
    let Some(g) = m.node_group.and_then(|g| f.doc.node_groups.get(g)) else { return Ok(None) }; let o = f.object(id)?; let first = f.active(o).next().is_some_and(|x| std::ptr::eq(x, m) || x.name == m.name);
    let start = || match o.data { // Surfaces come as the mesh they make.
        ObjectData::Curve(c) if first && !f.is_hair(id) && f.doc.curves.get(c).is_none_or(|c| c.splines.iter().all(|s| s.across.is_none())) => f.doc.curves.get(c).map(|c| Geo::of_curves(Curves::from_core(c))).unwrap_or_default(), _ => if first { plain(f, id, now) } else { whole(f, id, now) } };
    let r = reads(f, m); let mut h = Hash::new("NODES"); h.key(now.key).add(&first).props(&m.props.values).add(&f.render);
    for g in &r.groups { if let Some(g) = f.doc.node_groups.get(*g) { h.add(&(&g.tree, &g.inputs, &g.outputs, &g.interface)); } } if r.place { h.mat(&f.matrix(id)); } if r.time { h.add(&f.doc.scene.frame); } if r.time || r.camera { h.add(&f.doc.scene.settings).add(&f.doc.scene.camera); }
    let object = |h: &mut Hash, o: Id<Object>| { h.mat(&f.matrix(o)); if let Some(d) = done.get(&o) { h.key(d.key); } if let Some(p) = f.pose(o) { for b in p.bones.values() { h.mat(b); } } if let Some(ObjectData::Camera(c)) = f.doc.objects.get(o).map(|o| o.data) { h.add(&f.doc.cameras.get(c)); } };
    for o in &r.objects { object(&mut h, *o); } for c in &r.collections { h.add(&f.doc.collections.get(*c)); for o in f.members(*c) { object(&mut h, o); } } if r.camera && let Some(c) = f.doc.scene.camera { object(&mut h, c); }
    for i in &r.images { if let Some(i) = f.doc.images.get(*i) { h.add(&(&i.name, &i.filepath, i.width, i.height, &i.colorspace)).add(&match &i.pixels { Some(Pixels::U8(p)) => Arc::as_ptr(p) as usize, Some(Pixels::F32(p)) => Arc::as_ptr(p) as usize, None => 0 }); } }
    let key = h.end(); let (out, notes) = match kept(key).filter(|_| !r.sim) { Some(k) => k, None => { let host = Here { f, own: id, modifier: &m.name, done }; let (g, n) = modifier(g, &m.props, start(), &host)?; let g = g.strip(); let n: Notes = Arc::new(n.into_iter().map(|t| (0, t)).collect()); if !r.sim { keep(key, &g, &n); } (g, n) } };
    // What comes of a simulation depends on the frames before as well.
    let key = if r.sim { let mut h = Hash::new("sim"); h.key(key).add(&sims(|s| s.turn)); h.end() } else { key };
    let mesh = out.mesh.clone().unwrap_or_else(|| Arc::new(Mesh { name: now.mesh.name.clone(), materials: now.mesh.materials.clone(), ..Default::default() })); let volumes = out.volumes.as_ref().filter(|v| !v.is_empty()).map(|v| Arc::new(v.iter().map(|(n, g)| g.to_core(n)).collect())); f.rests.put(id, out); Ok(Some((Made { mesh, key, volumes }, notes)))
}

/// The number or name of a menu's item as the name that nodes pass on.
fn menu(doc: &Document, g: &NodeGroup, input: &str, v: &PropValue) -> PropValue {
    let PropValue::Int(i) = v else { return v.clone() }; let mut left = vec![(g, input.to_string(), 0)];
    while let Some((g, input, depth)) = left.pop() { if depth > 32 { continue; } for l in &g.tree.links { let (Some(a), Some(b)) = (g.tree.nodes.get(&l.from_node), g.tree.nodes.get(&l.to_node)) else { continue }; if a.idname != "NodeGroupInput" || a.outputs.get(l.from_socket).is_none_or(|s| s.identifier != input) { continue; }
        if b.idname == "GeometryNodeMenuSwitch" { if let Some(x) = geonodes::items(b, geonodes::lists(&b.idname)[0]).iter().find(|x| x.id == *i) { return PropValue::Str(x.name.clone()); } } else if let Some(k) = b.group.and_then(|k| doc.node_groups.get(k)) { if let Some(s) = b.inputs.get(l.to_socket) { left.push((k, s.identifier.clone(), depth + 1)); } } else if let Some(s) = b.inputs.get(l.to_socket) && let Some(n) = geonodes::menu_items(&b.idname, &s.identifier).get(*i as usize) { return PropValue::Str(n.to_string()); } } }
    PropValue::Str(String::new())
}
/// Runs a group as a modifier does: geometry in at the first geometry input, values by identifier, fields for the outputs that are given a name.
pub fn modifier(g: &NodeGroup, props: &PropBag, start: Geo, host: &dyn Host) -> Result<(Arc<Geo>, Vec<String>)> {
    // A group that lists no outputs has those of its output node.
    let listed: Vec<nodes::Socket>; let outputs = if g.outputs.is_empty() { listed = g.tree.nodes.values().find(|n| n.idname == "NodeGroupOutput").map_or(vec![], |n| n.inputs.clone()); &listed } else { &g.outputs };
    if outputs.first().is_none_or(|s| s.kind != "GEOMETRY") { return Err(XenError::invalid(format!("the first output of node group '{}' has to be a geometry", g.name))); }
    let mut start = Some(start); let mut given = vec![]; let text = |k: String| props.get(&k).and_then(|v| v.as_str()).filter(|s| !s.is_empty()).map(str::to_string);
    for s in &g.inputs {
        if s.kind == "GEOMETRY" { given.push(Val::Geo(Arc::new(start.take().unwrap_or_default()))); continue; }
        let by_attr = matches!(props.get(&format!("{}_use_attribute", s.identifier)), Some(v) if v.as_bool() == Some(true) || v.as_i64().is_some_and(|x| x != 0)); if by_attr && let Some(t) = ty_of(&s.kind) { given.push(match text(format!("{}_attribute_name", s.identifier)) { Some(n) => Val::Fld(xen_geo::field::attr(&n, t)), None => Val::Fld(xen_geo::field::konst(Col::zeros(t, 1))) }); continue; }
        // A set value counts, also one that is empty; otherwise the group's.
        let v = props.get(&s.identifier).filter(|v| !matches!(v, PropValue::None) || !matches!(s.default, PropValue::Ref(_))).unwrap_or(&s.default); let v = if s.kind == "MENU" { menu(host.doc(), g, &s.identifier, v) } else { v.clone() };
        if !props.values.contains_key(&s.identifier) && ty_of(&s.kind).is_some() && let Some(f) = by_default(g, s) { given.push(Val::Fld(f)); continue; } given.push(run::value_of(&v, &s.kind));
    }
    let mut r = Run::new(host); let f = r.enter(&g.tree, Some(g), None, given, g.name.clone()); let plan = r.frames[f].plan.clone(); let Some(o) = run::group_output(&plan) else { return Err(XenError::invalid(format!("node group '{}' has no Group Output", g.name))) };
    let place = |s: &nodes::Socket| plan.nodes[o as usize].1.inputs.iter().position(|x| x.identifier == s.identifier); let mut fields = vec![];
    for s in &outputs[1..] { let name = text(format!("{}_attribute_name", s.identifier)).or_else(|| g.interface.get(&format!("{}.default_attribute_name", s.identifier)).and_then(|v| v.as_str()).filter(|v| !v.is_empty() && !props.values.contains_key(&format!("{}_attribute_name", s.identifier))).map(str::to_string)); let (Some(name), Some(k), Some(_)) = (name, place(s), ty_of(&s.kind)) else { continue };
        if let Val::Fld(v) = r.input(f, o as usize, k)? { let d = g.interface.get(&format!("{}.attribute_domain", s.identifier)).and_then(|v| v.as_str()).unwrap_or("POINT"); fields.push((name, Dom::parse(d)?, s.kind.clone(), v)); } }
    let out = match place(&outputs[0]) { Some(k) => r.input(f, o as usize, k)?, None => Val::None }; let mut out = match out { Val::Geo(g) => g, _ => Default::default() }; let all = xen_geo::field::k(true);
    for (name, dom, kind, v) in fields { let kind = match kind.as_str() { "VALUE" => "FLOAT", "VECTOR" => "FLOAT_VECTOR", "RGBA" => "FLOAT_COLOR", k => k }; let mut g = Arc::unwrap_or_clone(out); for c in attrs::COMPS { attrs::write(&mut g, c, dom, &name, kind, &all, &v, None)?; } out = Arc::new(g); }
    let mut notes = std::mem::take(&mut r.notes); notes.dedup(); Ok((out, notes))
}
/// A field that an input stands for when nothing was set, such as Position.
fn by_default(g: &NodeGroup, s: &nodes::Socket) -> Option<xen_geo::field::Fld> { use xen_geo::{field, nodes::inputs}; Some(match g.interface.get(&format!("{}.default_input", s.identifier))?.as_str()? { "POSITION" => field::position(), "INDEX" => field::index(), "ID" | "ID_OR_INDEX" => inputs::id(), "NORMAL" => inputs::normal(true), "INSTANCE_TRANSFORM" => field::attr("instance_transform", Ty::M), "HANDLE_LEFT" => inputs::handle(true, false), "HANDLE_RIGHT" => inputs::handle(false, false), _ => return None }) }

/// Hair as the renderers take it, by material.
fn strands(c: &Curves, materials: &[Option<Id<Material>>]) -> Vec<Strands> {
    let ty = c.types(); let (offsets, points, radii) = if ty.iter().all(|t| *t < 2) { (c.offsets.clone(), c.positions.clone(), c.radius()) } else { let f = Fine::new(c); let r = f.attr(&Col::F(c.radius())); (f.offsets.clone(), f.positions.clone(), f32::get(&r).to_vec()) };
    let ix = c.ints("material_index", CURVE, 0); if ix.iter().all(|i| *i == ix.first().copied().unwrap_or(0)) { return vec![Strands { offsets, points, radii, material: materials.get(ix.first().copied().unwrap_or(0).max(0) as usize).copied().flatten(), root_uv: vec![] }]; }
    let mut by: BTreeMap<i32, Strands> = BTreeMap::new(); for (i, m) in ix.iter().enumerate() { let s = by.entry(*m).or_insert_with(|| Strands { offsets: vec![0], points: vec![], radii: vec![], material: materials.get((*m).max(0) as usize).copied().flatten(), root_uv: vec![] }); let r = offsets[i] as usize..offsets[i + 1] as usize; s.points.extend_from_slice(&points[r.clone()]); s.radii.extend_from_slice(&radii[r]); s.offsets.push(s.points.len() as u32); } by.into_values().collect()
}
/// Attributes of copies, one map each.
fn instancer(a: &Attrs, i: usize) -> Option<Arc<BTreeMap<String, [f32; 4]>>> { if a.is_empty() { return None; } let mut o = BTreeMap::new(); for (k, a) in a { if k.contains('\0') { continue; } let c = cast(&col_of(&a.data).at(i), Ty::C); if let Col::C(v) = c { o.insert(k.clone(), v[0].to_array()); } } (!o.is_empty()).then(|| Arc::new(o)) }

struct Draw<'a> { f: &'a Frame, made: &'a HashMap<Id<Object>, Made>, owner: &'a Object, id: Id<Object>, hidden: bool, out: &'a mut Vec<EvalInstance>, lights: &'a mut Vec<EvalLight>, cache: HashMap<usize, Arc<Vec<EvalInstance>>>, depth: u32 }
impl Draw<'_> {
    fn base(&self, id: Id<Object>, o: &Object, mesh: Arc<Mesh>, matrix: Mat4, random: f32, materials: Vec<Option<Id<Material>>>) -> EvalInstance { EvalInstance { object: id, mesh, strands: None, matrix, materials, visibility: crate::visibility(o), hide_render: self.hidden || o.props.bool("hide_render"), random, more: Default::default() } }
    /// Curves, points and volumes, each as a thing of its own.
    fn parts(&self, id: Id<Object>, o: &Object, g: &Geo, matrix: Mat4, random: f32) -> Vec<EvalInstance> {
        let mut out = vec![]; let mats = |m: &[Option<Id<Material>>]| -> Vec<Option<Id<Material>>> { let shell = Mesh { materials: m.to_vec(), ..Default::default() }; (0..m.len().max(o.material_overrides.keys().next_back().map_or(0, |k| *k as usize + 1))).map(|s| self.f.doc.slot_material(o, &shell, s)).collect() };
        if let Some(c) = &g.curves && !c.is_empty() { let m = mats(&c.materials); for s in strands(c, &m) { let mut i = self.base(id, o, Arc::new(Mesh { materials: vec![s.material], ..Default::default() }), matrix, random, vec![s.material]); i.strands = Some(Arc::new(s)); out.push(i); } }
        if let Some(p) = &g.points && p.verts_len() > 0 { let mut i = self.base(id, o, Arc::new(Mesh { materials: p.materials.clone(), ..Default::default() }), matrix, random, mats(&p.materials)); i.more.points = Some(p.clone()); out.push(i); }
        if let Some(v) = &g.volumes && !v.is_empty() { out.push(self.volume(id, o, Arc::new(v.iter().map(|(n, g)| g.to_core(n)).collect()), matrix, random)); } out
    }
    fn volume(&self, id: Id<Object>, o: &Object, v: Arc<Vec<VolumeGrid>>, matrix: Mat4, random: f32) -> EvalInstance {
        // The materials are those of the object's own data, a volume's too.
        let own = match o.data { ObjectData::Block(b) => self.f.doc.blocks.get(b).map(|b| b.materials.clone()).unwrap_or_default(), _ => vec![] }; let mesh = Arc::new(Mesh { materials: own, ..Default::default() }); let n = mesh.materials.len().max(o.material_overrides.keys().next_back().map_or(0, |k| *k as usize + 1)); let m = (0..n).map(|s| self.f.doc.slot_material(o, &mesh, s)).collect(); let mut i = self.base(id, o, mesh, matrix, random, m); i.more.volumes = Some(v); i
    }
    fn copies(&mut self, id: Id<Object>, g: &Geo, matrix: Mat4, random: u32) -> Result<()> {
        let Some(n) = &g.inst else { return Ok(()) }; if self.depth > 64 { return Err(XenError::invalid("instances are nested too deeply")); } self.depth += 1; self.out.reserve(n.len());
        for i in 0..n.len() { let m = matrix * n.mats[i]; let r = crate::hash2(random, i as u32); let from = self.out.len();
            match &n.refs[n.of[i] as usize] { Ref::Object(o) => self.object(*o, m, r)?, Ref::Collection(c) => { let m = m * Mat4::from_translation(-self.f.doc.collections.get(*c).map_or(Vec3::ZERO, |c| c.instance_offset)); for (k, o) in self.f.members(*c).into_iter().enumerate() { self.object(o, m * self.f.matrix(o), crate::hash2(r, k as u32))?; } } Ref::Geo(x) => self.geometry(id, x, m, r)? }
            if let Some(a) = instancer(&n.attributes, i) { for e in &mut self.out[from..] { if e.more.instancer.is_none() { e.more.instancer = Some(a.clone()); } } } }
        self.depth -= 1; Ok(())
    }
    /// One geometry inside instances. Its parts are made once and then only moved.
    fn geometry(&mut self, id: Id<Object>, g: &Arc<Geo>, matrix: Mat4, random: u32) -> Result<()> {
        let key = Arc::as_ptr(g) as usize; let rnd = random as f32 / u32::MAX as f32; let l = match self.cache.get(&key) { Some(l) => l.clone(), None => { let mut l = vec![]; if let Some(m) = &g.mesh && m.verts_len() > 0 { l.push(self.base(id, self.owner, m.clone(), Mat4::IDENTITY, 0.0, m.materials.clone())); } l.extend(self.parts(id, self.owner, g, Mat4::IDENTITY, 0.0)); let l = Arc::new(l); self.cache.insert(key, l.clone()); l } };
        for e in l.iter() { let mut e = e.clone(); e.matrix = matrix; e.random = rnd; self.out.push(e); } if g.inst.is_some() { self.copies(id, g, matrix, random)?; } Ok(())
    }
    fn object(&mut self, id: Id<Object>, matrix: Mat4, random: u32) -> Result<()> {
        let f = self.f; let o = f.object(id)?; if let ObjectData::Light(l) = o.data { if let Some(light) = f.doc.lights.get(l) { self.lights.push(EvalLight { object: id, light: light.clone(), matrix, visibility: crate::visibility(o), hide_render: self.hidden || o.props.bool("hide_render"), more: Default::default() }); } return Ok(()); }
        if let Some(mut i) = crate::instance(f, id, self.made, matrix, self.hidden, random as f32 / u32::MAX as f32)? { i.hide_render = self.hidden; self.out.push(i); } if let Some(g) = f.rests.get(id) { let p = self.parts(id, o, &g, matrix, random as f32 / u32::MAX as f32); self.out.extend(p); self.copies(id, &g, matrix, random)?; } Ok(())
    }
}
/// Adds what an object's nodes made beside its mesh: strands, points, volumes and copies.
pub(crate) fn expand(f: &Frame, id: Id<Object>, made: &HashMap<Id<Object>, Made>, matrix: Mat4, hidden: bool, random: f32, out: &mut Vec<EvalInstance>, lights: &mut Vec<EvalLight>) -> Result<()> {
    let o = f.object(id)?; if f.is_hair(id) && f.rests.get(id).is_none() { return Ok(()); } let Some(mut g) = f.rests.get(id) else { return Ok(()) };
    // A modifier after the nodes may have changed the grids.
    let grids = if g.volumes.is_some() { let mut own = (*g).clone(); own.volumes = None; g = Arc::new(own); made.get(&id).and_then(|m| m.volumes.clone()) } else { None };
    let mut d = Draw { f, made, owner: o, id, hidden: hidden || o.props.bool("hide_render"), out, lights, cache: HashMap::new(), depth: 0 }; let parts = if f.is_hair(id) { let mut p = d.parts(id, o, &g, matrix, random); p.retain(|e| e.strands.is_none()); p } else { d.parts(id, o, &g, matrix, random) }; d.out.extend(parts); if let Some(v) = grids { let i = d.volume(id, o, v, matrix, random); d.out.push(i); } d.copies(d.id, &g, matrix, crate::hash2(crate::hash(&o.name), 0)).map_err(|e| wrap(e, &format!("object '{}'", o.name)))
}
/// The strands of a hair object, kept so that an unchanged object gives the very same ones.
pub(crate) fn hair_strands(f: &Frame, id: Id<Object>, made: &Made) -> Arc<Strands> { if let Some(s) = cache::strands(made.key) { return s; } let g = whole(f, id, made); let mut l = g.curves.as_ref().map(|c| strands(c, &[])).unwrap_or_default(); let s = Arc::new(if l.len() == 1 { l.swap_remove(0) } else { let mut o = Strands { offsets: vec![0], ..Default::default() }; for s in l { let b = o.points.len() as u32; o.points.extend(s.points); o.radii.extend(s.radii); o.offsets.extend(s.offsets[1..].iter().map(|x| x + b)); } o }); cache::put_strands(made.key, &s); s }

/// The whole geometry of an object after its modifiers, copies kept as references.
pub fn evaluate_geometry(doc: &Document, id: Id<Object>, opt: &crate::EvalOptions) -> Result<(Geo, Report)> {
    let mut f = Frame::new(doc, opt, false)?; let name = f.object(id)?.name.clone(); let made = f.meshes(&[id])?.remove(&id).ok_or_else(|| XenError::invalid(format!("object '{name}' has no geometry")))?; let mut g = whole(&f, id, &made); if g.name.is_empty() { g.name = name; } Ok((g, std::mem::take(&mut f.report)))
}

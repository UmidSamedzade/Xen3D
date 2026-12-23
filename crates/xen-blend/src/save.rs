//! Writes a Document as a .blend file that Blender 5.2 opens as its own: every datablock becomes a list of blocks (see arena.rs), all of them at once,
//! then the file is put together in one go and moved into place.
use crate::{arena::*, blocks, map::{self, Ctx}};
use rayon::prelude::*;
use std::{borrow::Cow, collections::{BTreeMap, HashMap, HashSet}, io::Write, path::Path, sync::Mutex};
use xen_core::{block::*, *};

/// `overwrite`: an existing .blend is replaced only when this is set.
#[derive(Clone, Debug, Default)]
pub struct SaveOptions { pub overwrite: bool, pub compress: bool }

#[derive(Clone)]
enum Job { Ref(DataRef), Keys(DataRef), Font(String), Text(usize), Scene(usize) }
/// A slot of an action: its identifier here and in the file; `tree`: it holds the curves of the node tree inside that slot's owner.
pub(crate) struct SlotOut { pub from: String, pub name: String, pub tree: bool }

pub(crate) struct Writer<'a> {
    pub d: &'a Document, texts: Vec<(String, String, bool)>, /// Selection and the like, as python/bpy/_state.py keeps it.
    state: serde_json::Value, /// Reading a file hides the collections its view layer excludes.
    excluded: HashSet<String>, fake: HashSet<DataRef>, ids: HashMap<DataRef, usize>, keys: HashMap<DataRef, usize>, fonts: HashMap<String, usize>, scene: usize, pub slots: HashMap<Id<Action>, Vec<SlotOut>>,
    names: Vec<String>, notes: Mutex<Vec<String>>,
}
/// The node tree inside a material, world or light always is the second block.
const TREE: u64 = 32;
/// The ID flag of a datablock that lives inside another.
const EMBEDDED: i64 = 1024;
pub(crate) fn code(d: &Document, r: DataRef) -> &'static str {
    match r {
        DataRef::Object(_) => "OB", DataRef::Mesh(_) => "ME", DataRef::Material(_) => "MA", DataRef::Image(_) => "IM", DataRef::Light(_) => "LA", DataRef::Camera(_) => "CA", DataRef::World(_) => "WO", DataRef::Armature(_) => "AR", DataRef::Action(_) => "AC",
        DataRef::Curve(i) => if d.curves.get(i).is_some_and(|c| c.kind == "HAIR") { "CV" } else { "CU" }, DataRef::Collection(_) => "GR", DataRef::NodeGroup(_) => "NT", DataRef::Scene => "SC",
        DataRef::Block(i) => match d.blocks.get(i).map_or("", |b| b.kind.as_str()) { "Lattice" => "LT", "MetaBall" => "MB", "Volume" => "VO", "PointCloud" => "PT", "ParticleSettings" => "PA", _ => "TE" },
    }
}

impl<'a> Writer<'a> {
    pub fn note(&self, m: impl Into<String>) { self.notes.lock().unwrap_or_else(|e| e.into_inner()).push(m.into()); }
    /// The current scene, then the others: these are the first jobs.
    fn scenes(&self) -> impl Iterator<Item = &'a Scene> { let d = self.d; std::iter::once(&d.scene).chain(&d.other_scenes) }
    pub fn address(&self, r: DataRef) -> u64 {
        // The scene's root collection lives inside the scene.
        if let DataRef::Collection(c) = r && let Some(k) = self.scenes().position(|s| s.root == c) { return base_of(k) + TREE; }
        self.ids.get(&r).map_or(0, |&i| base_of(i) + 16)
    }
    pub fn tree_address(&self, r: DataRef) -> u64 { match self.address(r) { 0 => 0, a => a + 16 } }
    pub fn key_address(&self, r: DataRef) -> u64 { self.keys.get(&r).map_or(0, |&i| base_of(i) + 16) }
    pub fn value_address(&self, v: &PropValue) -> u64 { match v { PropValue::Ref(DataRef::Scene) => base_of(self.scene) + 16, PropValue::Ref(r) => self.address(*r), PropValue::Str(s) => self.fonts.get(s).map_or(0, |&i| base_of(i) + 16), _ => 0 } }
    pub fn opt<T: Copy>(&self, i: Option<T>, f: impl Fn(T) -> DataRef) -> u64 { i.map_or(0, |i| self.address(f(i))) }

    /// Writes the changed properties of a bag. Names without a place in the file are told, but for those in `known`.
    pub fn bag(&self, w: &mut Arena, a: At, key: &str, bag: &PropBag, groups: &[String], known: &[&str], what: &str) {
        let imperial = key == "types/UnitSettings" && bag.str("system") == "IMPERIAL"; let table = map::props(key);
        if let Some(g) = bag.values.get("lightgroup").and_then(|g| g.as_str()).filter(|g| !g.is_empty() && w.has(a, "lightgroup")) { let x = w.zero("LightgroupMembership"); w.str(x, "name", g); w.link(a, "lightgroup", x); }
        let one = |w: &mut Arena, k: &str, v: &PropValue| {
            if known.contains(&k) || k.contains('.') { return; }
            let r = match table.iter().find(|p| p.name == *k) { Some(p) => p.write(w, a, v, &Ctx { address: &|v| self.value_address(v), groups, imperial }), None if schema::prop(&bag.schema, k).is_some_and(|p| !p.readonly && p.default != *v && !matches!(p.kind.as_str(), "COLLECTION")) => Err(format!("{k} is not written")), None => Ok(()) };
            if let Err(e) = r { self.note(format!("{what}: {e}")); }
        };
        // A property the bag does not name has the public default, which need not be what the template holds.
        for p in table.iter().filter(|p| !bag.values.contains_key(&p.name) && !known.contains(&p.name.as_str())) {
            if let Some(v) = schema::default_of(&bag.schema, &p.name).filter(|v| **v != PropValue::None && v.as_str() != Some("")) { let _ = p.write(w, a, v, &Ctx { address: &|_| 0, groups: &[], imperial }); }
        }
        // What an enum chooses may decide what the other fields mean, so it goes first.
        let first = |v: &PropValue| matches!(v, PropValue::Str(_)); for (k, v) in bag.values.iter().filter(|x| first(x.1)).chain(bag.values.iter().filter(|x| !first(x.1))) { one(w, k, v); }
    }
    pub fn plain(&self, w: &mut Arena, a: At, bag: &PropBag, what: &str) { self.bag(w, a, &bag.schema, bag, &[], &[], what); }

    /// The datablock itself, from its template.
    fn start(&self, id: usize, template: &str) -> (Arena<'a>, At) { let mut w = Arena::new(id); let a = w.template(template); self.head(&mut w, a, id, template); (w, a) }
    fn head(&self, w: &mut Arena, a: At, id: usize, template: &str) { let n = format!("{}{}", &template[..2], self.names[id]); w.str(a, "id.name", &n); w.int(a, "id.us", 1); }

    // --- custom properties
    pub fn custom(&self, w: &mut Arena<'a>, a: At, path: &str, c: &CustomProps, what: &str) {
        // What Xen3D notes for itself is no property of the user's.
        let mut items = vec![];
        for (k, v) in c.iter().filter(|(k, _)| !k.starts_with("_xen")) {
            let p = w.zero("IDProperty"); w.str(p, "name", k); if !self.idvalue(w, p, v, false, what) { self.note(format!("{what}: custom property '{k}' has values that Blender cannot keep")); continue; }
            if let Some(u) = c.get(&format!("_xen:ui:{k}")).and_then(|u| serde_json::from_str(u.as_str()?).ok()) { self.ui_data(w, p, v, &u); } items.push(p);
        }
        if items.is_empty() { return; } let g = w.zero("IDProperty"); w.str(g, "name", "user_properties"); w.int(g, "type", 6); w.int(g, "len", items.len() as i64); w.list(g, "data.group", &items); w.link(a, path, g);
    }
    /// Limits and description of a custom property, as `id_properties_ui` keeps them.
    fn ui_data(&self, w: &mut Arena<'a>, p: At, v: &PropValue, u: &serde_json::Value) {
        let whole = match v { PropValue::Int(_) => true, PropValue::Float(_) | PropValue::Floats(_) => false, PropValue::Str(s) if s.starts_with("\u{1}json:[") => true, _ => return }; let d = if whole { w.zero("IDPropertyUIDataInt") } else { w.zero("IDPropertyUIDataFloat") };
        for (k, def) in [("min", if whole { i32::MIN as f64 } else { -f32::MAX as f64 }), ("max", if whole { i32::MAX as f64 } else { f32::MAX as f64 }), ("step", 1.0), ("default_value", 0.0)] { let n = if k == "default_value" { "default" } else { k }; w.num(d, k, 0, u[n].as_f64().unwrap_or(def)); if k == "min" || k == "max" { w.num(d, &format!("soft_{k}"), 0, u[format!("soft_{k}")].as_f64().or(u[k].as_f64()).unwrap_or(def)); } }
        if !whole { w.num(d, "precision", 0, u["precision"].as_f64().unwrap_or(3.0)); } if let Some(t) = u["description"].as_str() { w.str(d, "base.description", t); } let x = w.to(d); w.ptr(p, "ui_data", x);
    }
    fn fill_group(&self, w: &mut Arena<'a>, a: At, name: &str, t: &serde_json::Map<String, serde_json::Value>, what: &str) {
        w.str(a, "name", name); w.int(a, "type", 6); let mut items = vec![];
        for (k, v) in t { let p = w.zero("IDProperty"); w.str(p, "name", k); if self.idjson(w, p, v, what) { items.push(p); } else { self.note(format!("{what}: custom property '{k}' has values that Blender cannot keep")); } }
        w.int(a, "len", items.len() as i64); w.list(a, "data.group", &items);
    }
    fn idjson(&self, w: &mut Arena<'a>, p: At, v: &serde_json::Value, what: &str) -> bool {
        use serde_json::Value as J;
        match v {
            J::Object(o) => { let n = w.get_text(p, "name"); self.fill_group(w, p, &n, o, what); }
            J::Bool(b) => return self.idvalue(w, p, &PropValue::Bool(*b), false, what), J::String(s) => return self.idvalue(w, p, &PropValue::Str(s.clone()), false, what),
            J::Number(n) => return self.idvalue(w, p, &n.as_i64().map(PropValue::Int).unwrap_or(PropValue::Float(n.as_f64().unwrap_or(0.0))), false, what),
            J::Array(l) if !l.is_empty() && l.iter().all(|x| x.is_object()) => {
                let b = w.many("IDProperty", l.len()); for (i, x) in l.iter().enumerate() { let at = w.nth(b, i); self.fill_group(w, at, "", x.as_object().expect("checked"), what); }
                w.int(p, "type", 9); w.int(p, "len", l.len() as i64); w.int(p, "totallen", l.len() as i64); w.link(p, "data.pointer", b);
            }
            J::Array(l) if l.iter().all(|x| x.is_boolean()) && !l.is_empty() => { let b: Vec<u8> = l.iter().map(|x| (x == &J::Bool(true)) as u8).collect(); idarray(w, p, 10, l.len(), b); }
            J::Array(l) if l.iter().all(|x| x.is_i64()) => { let b: Vec<u8> = l.iter().flat_map(|x| (x.as_i64().unwrap_or(0) as i32).to_le_bytes()).collect(); idarray(w, p, 1, l.len(), b); }
            J::Array(l) if l.iter().all(|x| x.is_number()) => { let b: Vec<u8> = l.iter().flat_map(|x| x.as_f64().unwrap_or(0.0).to_le_bytes()).collect(); idarray(w, p, 8, l.len(), b); }
            _ => return false,
        }
        true
    }
    /// `single`: numbers as 32 bits, the way settings are kept; else as Python makes them.
    pub fn idvalue(&self, w: &mut Arena<'a>, p: At, v: &PropValue, single: bool, what: &str) -> bool {
        match v {
            PropValue::Int(i) => { w.int(p, "type", 1); w.int(p, "data.val", *i); } PropValue::Bool(b) => { w.int(p, "type", 10); w.int(p, "data.val", *b as i64); }
            PropValue::Float(f) if single => { w.int(p, "type", 2); w.int(p, "data.val", (*f as f32).to_bits() as i32 as i64); }
            PropValue::Float(f) => { let b = f.to_bits(); w.int(p, "type", 8); w.int(p, "data.val", b as u32 as i32 as i64); w.int(p, "data.val2", (b >> 32) as u32 as i32 as i64); }
            PropValue::Str(s) if s.starts_with("\u{1}json:") => return serde_json::from_str(&s[6..]).is_ok_and(|j| self.idjson(w, p, &j, what)),
            PropValue::Str(s) => { let t = w.text(s); w.int(p, "type", 0i64); w.int(p, "len", s.len() as i64 + 1); w.int(p, "totallen", s.len() as i64 + 1); w.ptr(p, "data.pointer", t); }
            PropValue::Floats(f) if single => { let b: Vec<u8> = f.iter().flat_map(|x| (*x as f32).to_le_bytes()).collect(); idarray(w, p, 2, f.len(), b); }
            PropValue::Floats(f) => { let b: Vec<u8> = f.iter().flat_map(|x| x.to_le_bytes()).collect(); idarray(w, p, 8, f.len(), b); }
            PropValue::Ref(_) => { w.int(p, "type", 7); let x = self.value_address(v); w.ptr(p, "data.pointer", x); } PropValue::None => w.int(p, "type", 7),
            _ => return false,
        }
        true
    }
    pub fn idlist(&self, w: &mut Arena<'a>, a: At, items: &[(String, PropValue)], what: &str) { let mut o = vec![]; for (k, v) in items { let p = w.zero("IDProperty"); w.str(p, "name", k); if self.idvalue(w, p, v, true, what) { w.int(p, "flag", 16); o.push(p); } } w.int(a, "type", 6); w.int(a, "len", o.len() as i64); w.list(a, "data.group", &o); }
    /// Settings that Cycles keeps on a datablock: "cycles.name" in the bag.
    fn cycles(&self, w: &mut Arena<'a>, a: At, bag: &PropBag, what: &str) {
        let v: Vec<(String, PropValue)> = bag.values.iter().filter_map(|(k, v)| Some((k.strip_prefix("cycles.")?.to_string(), int_bool(v)))).collect(); if !v.is_empty() { self.cycles_group(w, a, "id.system_properties", &v, what); }
    }
    fn cycles_group(&self, w: &mut Arena<'a>, a: At, path: &str, v: &[(String, PropValue)], what: &str) {
        let (root, c) = (w.zero("IDProperty"), w.zero("IDProperty")); w.str(root, "name", "system_properties"); w.str(c, "name", "cycles"); w.int(c, "flag", 16); self.idlist(w, c, v, what); w.int(root, "type", 6); w.int(root, "len", 1); w.list(root, "data.group", &[c]); w.link(a, path, root);
    }

    pub fn materials(&self, w: &mut Arena<'a>, a: At, m: &[Option<Id<Material>>]) { let p: Vec<u64> = m.iter().map(|m| self.opt(*m, DataRef::Material)).collect(); let b = w.pointers(&p); w.ptr(a, "mat", b); w.int(a, "totcol", m.len() as i64); }
    fn groups(&self, w: &mut Arena<'a>, a: At, path: &str, names: &[String]) { let g: Vec<At> = names.iter().map(|n| { let g = w.zero("bDeformGroup"); w.str(g, "name", n); g }).collect(); w.list(a, path, &g); }

    // --- objects
    fn trs(&self, w: &mut Arena, a: At, f: [&str; 6], t: &Trs) {
        let [loc, rot, quat, axis, angle, scale] = f; let q = t.quat; w.f32s(a, loc, &t.location.to_array()); w.f32s(a, rot, &t.euler.to_array()); w.f32s(a, quat, &[q.w, q.x, q.y, q.z]); w.f32s(a, axis, &t.axis_angle[1..]); w.f32s(a, angle, &t.axis_angle[..1]); w.f32s(a, scale, &t.scale.to_array());
    }
    fn matrix(&self, w: &mut Arena, a: At, path: &str, m: &Mat4) { w.f32s(a, path, &m.to_cols_array()); }
    /// Settings groups under pointers. Those the template already has are filled, others come from `make`.
    fn nested(&self, w: &mut Arena<'a>, a: At, list: &[blocks::Group], n: &BTreeMap<String, PropBag>, groups: &[String], what: &str) {
        for (key, path, schema) in list { let Some(b) = n.get(*key) else { continue }; let w2 = format!("{what}, {key}");
            if w.follow(a, path).is_none() && !path.contains('>') { let t = match *schema { "types/RigidBodyObject" => "RigidBodyOb", "types/RigidBodyConstraint" => "RigidBodyCon", "types/RigidBodyWorld" => "RigidBodyWorld", "types/SoftBodySettings" => "SoftBody", "types/FieldSettings" | "types/CollisionSettings" => "PartDeflect", _ => { self.note(format!("{w2} is not written")); continue; } }; let x = w.template(t); w.link(a, path, x); }
            let Some(at) = w.follow(a, path) else { self.note(format!("{w2} is not written")); continue }; self.bag(w, at, schema, b, groups, if *schema == "types/SoftBodySettings" { &["use_goal", "use_edges", "use_stiff_quads", "use_edge_collision", "use_face_collision", "use_self_collision", "aerodynamics_type"] } else { &["color_ramp", "point_cache"] }, &w2);
            if let (Some(PropValue::Ramp(r)), true) = (b.values.get("color_ramp"), w.has(at, "coba")) { let c = w.zero("ColorBand"); self.ramp(w, c, r); w.link(at, "coba", c); }
        }
    }
    fn object(&self, id: usize, i: Id<Object>) -> Arena<'a> {
        let o = &self.d.objects.get(i).expect("listed"); let what = format!("object '{}'", o.name); let (mut w, a) = self.start(id, "OB"); let w = &mut w;
        let (kind, data) = match o.data {
            ObjectData::Empty => ("EMPTY", 0), ObjectData::Mesh(i) => ("MESH", self.address(DataRef::Mesh(i))), ObjectData::Light(i) => ("LIGHT", self.address(DataRef::Light(i))), ObjectData::Camera(i) => ("CAMERA", self.address(DataRef::Camera(i))), ObjectData::Armature(i) => ("ARMATURE", self.address(DataRef::Armature(i))),
            ObjectData::Curve(i) => (match self.d.curves.get(i).map(|c| c.kind.as_str()) { Some("FONT") => "FONT", Some("HAIR") => "CURVES", Some("SURFACE") => "SURFACE", _ => "CURVE" }, self.address(DataRef::Curve(i))),
            ObjectData::Block(i) => (match self.d.blocks.get(i).map(|c| c.kind.as_str()) { Some("Lattice") => "LATTICE", Some("MetaBall") => "META", Some("Volume") => "VOLUME", Some("PointCloud") => "POINTCLOUD", _ => "EMPTY" }, self.address(DataRef::Block(i))),
        };
        w.int(a, "type", if data == 0 { 0 } else { LAYOUT.object_type(kind) }); w.ptr(a, "data", data);
        let groups: &[String] = match o.data { ObjectData::Mesh(i) => self.d.meshes.get(i).map_or(&[], |m| &m.vertex_groups), _ => &[] };
        w.ptr(a, "parent", self.opt(o.parent, DataRef::Object)); self.matrix(w, a, "parentinv", &o.parent_inverse); self.trs(w, a, ["loc", "rot", "quat", "rotAxis", "rotAngle", "size"], &o.trs); self.trs(w, a, ["dloc", "drot", "dquat", "drotAxis", "drotAngle", "dscale"], &o.delta); w.int(a, "rotmode", rotmode(o.trs.mode));
        self.bag(w, a, "types/Object", &o.props, groups, &["active_shape_key_index", "active_material_index"], &what); self.cycles(w, a, &o.props, &what);
        if o.parent.is_some() { w.int(a, "partype", o.parent_bone.is_some() as i64 * 7); if let Some(b) = &o.parent_bone { w.str(a, "parsubstr", b); } }
        // Material slots
        let own: &[Option<Id<Material>>] = match o.data { ObjectData::Mesh(i) => self.d.meshes.get(i).map_or(&[], |m| &m.materials), ObjectData::Curve(i) => self.d.curves.get(i).map_or(&[], |m| &m.materials), ObjectData::Block(i) => self.d.blocks.get(i).map_or(&[], |m| &m.materials), _ => &[] };
        if !own.is_empty() { let (mut m, mut bits) = (vec![0; own.len()], vec![0u8; own.len()]); for (s, x) in &o.material_overrides { if let Some(p) = m.get_mut(*s as usize) { *p = self.opt(*x, DataRef::Material); bits[*s as usize] = 1; } } let (m, b) = (w.pointers(&m), w.raw(bits)); w.ptr(a, "mat", m); w.ptr(a, "matbits", b); w.int(a, "totcol", own.len() as i64); w.int(a, "actcol", 1); }
        // Settings groups, particle systems, then modifiers, which point at them
        self.nested(w, a, blocks::OBJECT, &o.nested, groups, &what);
        if let Some(b) = o.nested.get("soft_body") { let mut b = b.clone(); b.values.retain(|k, _| map::props("types/SoftBodySettings#Object").iter().any(|p| p.name == *k)); self.bag(w, a, "types/SoftBodySettings#Object", &b, groups, &[], &what); }
        if o.nested.contains_key("collision") { w.int(a, "pd>deflect", 1); }
        if let Some(b) = o.nested.get("light_linking") { let l = w.zero("LightLinking"); for k in ["receiver_collection", "blocker_collection"] { if let Some(v) = b.values.get(k) { w.ptr(l, k, self.value_address(v)); } } w.link(a, "light_linking", l); }
        let mut psys = HashMap::new(); let mut list = vec![];
        for p in &o.particles { let s = w.template("ParticleSystem"); w.str(s, "name", &p.name); self.bag(w, s, "types/ParticleSystem", &p.props, groups, &[], &what); w.ptr(s, "part", self.opt(p.settings, DataRef::Block)); psys.insert(p.name.as_str(), w.to(s)); list.push(s); }
        w.list(a, "particlesystem", &list);
        let mut mods: Vec<At> = vec![]; let mut parts = o.particles.iter(); for m in &o.modifiers { if let Some(x) = self.modifier(w, m, groups, &psys, &mut parts, &what) { let uid = mods.len() as i64 + 1; w.int(x, "modifier.persistent_uid", uid); mods.push(x); } } w.list(a, "modifiers", &mods);
        self.constraints(w, a, "constraints", &o.constraints, &what);
        if let ObjectData::Armature(i) = o.data && let Some(arm) = self.d.armatures.get(i) { self.pose(w, a, o, arm, &what); }
        self.custom(w, a, "id.properties", &o.custom, &what); self.anim(w, a, &o.anim, Some(DataRef::Object(i)), false, &what); std::mem::replace(w, Arena::new(id))
    }
    fn pose(&self, w: &mut Arena<'a>, a: At, o: &Object, arm: &Armature, what: &str) {
        let p = w.template("Pose"); w.link(a, "pose", p); let mut chans: Vec<At> = vec![]; let mut by: HashMap<&str, At> = HashMap::new(); let default = PoseBone::default();
        for b in depth_first(arm) {
            let pb = o.pose.get(&b.name).unwrap_or(&default); let what = format!("bone '{}' of {what}", b.name); let c = w.template("PoseChannel"); w.str(c, "name", &b.name); w.int(c, "rotmode", rotmode(pb.trs.mode));
            self.trs(w, c, ["loc", "eul", "quat", "rotAxis", "rotAngle", "size"], &pb.trs); self.bag(w, c, "types/PoseBone", &pb.props, &[], &["custom_shape_transform"], &what); self.constraints(w, c, "constraints", &pb.constraints, &what); self.custom(w, c, "prop", &pb.custom, &what);
            if let Some(&q) = b.parent.as_deref().and_then(|p| by.get(p)) { w.link(c, "parent", q); } by.insert(&b.name, c); chans.push(c);
        }
        for b in &arm.bones { if let Some(t) = o.pose.get(&b.name).and_then(|p| p.props.values.get("custom_shape_transform")).and_then(|v| v.as_str()).and_then(|t| by.get(t)) { w.link(by[b.name.as_str()], "custom_tx", *t); } }
        w.list(p, "chanbase", &chans); for n in o.pose.keys().filter(|n| !by.contains_key(n.as_str())) { self.note(format!("the pose of '{n}' of {what} has no bone and is not written")); }
    }
    fn constraints(&self, w: &mut Arena<'a>, a: At, path: &str, list: &[Constraint], what: &str) {
        let mut o = vec![];
        for c in list {
            let what = format!("constraint '{}' of {what}", c.name); let key = format!("constraints/{}", c.kind); if !LAYOUT.has(&key) { self.note(format!("{what} has the kind {}, which is not written", c.kind)); continue; }
            let x = w.template(&key); w.str(x, "name", &c.name); let mut b = c.props.clone(); b.set_raw("mute", c.mute); b.set_raw("influence", c.influence); self.bag(w, x, &key, &b, &[], &["inverse_matrix", "action_slot", "name"], &what);
            if c.kind == "CHILD_OF" && let Some(m) = c.props.get("inverse_matrix").and_then(row_major) { self.matrix(w, x, "data>invmat", &m); }
            if c.kind == "ACTION" && let Some(DataRef::Action(i)) = c.props.get("action").and_then(|v| v.as_ref()) { let s = c.props.str("action_slot"); if let Some(h) = self.slot(i, s, false) { w.int(x, "data>action_slot_handle", h); w.str(x, "data>last_slot_identifier", s); } }
            if c.kind == "ARMATURE" { let t: Vec<At> = c.targets.iter().map(|t| { let x = w.zero("bConstraintTarget"); w.ptr(x, "tar", self.opt(t.object, DataRef::Object)); w.str(x, "subtarget", &t.bone); w.f32s(x, "weight", &[t.weight]); x }).collect(); w.list(x, "data>targets", &t); }
            o.push(x);
        }
        w.list(a, path, &o);
    }
    fn modifier(&self, w: &mut Arena<'a>, m: &Modifier, groups: &[String], psys: &HashMap<&str, u64>, parts: &mut std::slice::Iter<'a, ParticleSystem>, what: &str) -> Option<At> {
        let what = format!("modifier '{}' of {what}", m.name); let key = format!("modifiers/{}", m.kind); if !LAYOUT.has(&key) { self.note(format!("{what} has the kind {}, which is not written", m.kind)); return None; }
        let fluid = m.props.str("fluid_type"); let x = w.template(&if m.kind == "FLUID" && LAYOUT.has(&format!("Fluid/{fluid}")) { format!("Fluid/{fluid}") } else if m.kind == "DYNAMIC_PAINT" && !m.nested.is_empty() { "DynamicPaint".into() } else { key.clone() });
        w.str(x, "modifier.name", &m.name); let mut b = m.props.clone(); b.set_raw("show_viewport", m.show_viewport); b.set_raw("show_render", m.show_render);
        if m.kind == "NODES" { b.values.retain(|k, _| schema::prop(&key, k).is_some()); }
        self.bag(w, x, &key, &b, groups, &["matrix_inverse", "vertex_indices", "falloff_curve", "map_curve", "custom_profile", "particle_system", "node_group", "name"], &what); self.nested(w, x, blocks::of_modifier(&m.kind), &m.nested, groups, &what);
        match m.kind.as_str() {
            "NODES" => { w.ptr(x, "node_group", self.opt(m.node_group, DataRef::NodeGroup)); if let Some(g) = m.node_group.and_then(|g| self.d.node_groups.get(g)) { self.nodes_inputs(w, x, m, g, &what); } }
            "HOOK" => {
                if let Some(m) = m.props.values.get("matrix_inverse").and_then(row_major) { self.matrix(w, x, "parentinv", &m); }
                if let Some(PropValue::Floats(v)) = m.props.values.get("vertex_indices") { let p = w.raw(v.iter().flat_map(|x| (*x as i32).to_le_bytes()).collect::<Vec<u8>>()); w.ptr(x, "indexar", p); w.int(x, "totindex", v.len() as i64); }
            }
            "PARTICLE_SYSTEM" => { let n = parts.next().map(|p| p.name.as_str()); let p = m.props.values.get("particle_system").and_then(|v| v.as_str()).or(n).and_then(|n| psys.get(n)); match p { Some(p) => { w.ptr(x, "psys", *p); } None => { self.note(format!("{what} has no particle system and is not written")); return None; } } }
            "DYNAMIC_PAINT" => {
                let s: Vec<&PropBag> = (0..).map_while(|i| m.nested.get(&format!("canvas_settings.canvas_surfaces.{i}"))).collect(); if s.is_empty() { if !m.nested.contains_key("canvas_settings") { w.ptr(x, "canvas", 0); } } else if let Some(c) = w.follow(x, "canvas") {
                    let mut l = w.items(c, "surfaces"); l.truncate(1); while l.len() < s.len() { let t = w.template("DynamicPaint"); if let Some(&f) = w.follow(t, "canvas").map(|c| w.items(c, "surfaces")).unwrap_or_default().first() { w.link(f, "canvas", c); l.push(f); } else { break; } }
                    for (at, b) in l.iter().zip(&s) { self.bag(w, *at, "types/DynamicPaintSurface", b, groups, &["name"], &what); w.str(*at, "name", b.str("name")); } w.list(c, "surfaces", &l);
                }
                if !m.nested.contains_key("brush_settings") && !m.nested.is_empty() { w.ptr(x, "brush", 0); }
            }
            _ => {}
        }
        for (field, key) in [("curfalloff", "falloff_curve"), ("cmap_curve", "map_curve")] { if let (Some(PropValue::Curves(c)), true) = (m.props.values.get(key), w.has(x, field)) { let at = match w.follow(x, field) { Some(a) => a, None => { let a = w.zero("CurveMapping"); w.link(x, field, a); a } }; self.curves(w, at, c); } }
        if let Some(PropValue::Curves(c)) = m.props.values.get("custom_profile") { for f in ["custom_profile", "curve_profile"] { if let Some(p) = w.follow(x, f) { self.profile(w, p, c); } } }
        Some(x)
    }
    pub fn profile(&self, w: &mut Arena<'a>, p: At, c: &CurveMap) {
        let pts = c.curves.first().map_or(&[][..], |v| v); if pts.is_empty() { return; } let b = w.many("CurveProfilePoint", pts.len());
        for (i, q) in pts.iter().enumerate() { let a = w.nth(b, i); let h = match q.handle.as_str() { "VECTOR" => 2, "FREE" => 0, "ALIGNED" => 3, _ => 1 }; w.f32s(a, "x", &[q.x]); w.f32s(a, "y", &[q.y]); w.int(a, "h1", h); w.int(a, "h2", h); w.link(a, "profile", p); }
        w.link(p, "path", b); w.int(p, "path_len", pts.len() as i64); w.ptr(p, "table", 0); w.ptr(p, "segments", 0);
    }

    // --- meshes and the like
    fn attributes(&self, w: &mut Arena<'a>, a: At, path: &str, list: Vec<(&'a str, i64, &'static str, usize, Cow<'a, [u8]>)>) {
        let list: Vec<_> = list.into_iter().filter(|x| x.3 > 0).collect(); if list.is_empty() { return; } let b = w.many("Attribute", list.len());
        w.link(a, &format!("{path}.dna_attributes"), b); w.int(a, &format!("{path}.dna_attributes_num"), list.len() as i64);
        for (i, (name, domain, ty, n, data)) in list.into_iter().enumerate() {
            let at = w.nth(b, i); w.str(at, "name", name); w.int(at, "domain", domain); w.int(at, "data_type", map::value_of("parts/Attribute", "data_type", ty).unwrap_or(0));
            // One value all over is kept once.
            let one = data.len() / n; let same = n > 1 && data.len() == one * n && data[one..one * n.min(16)].chunks(one).all(|c| c == &data[..one]) && data[..data.len() - one] == data[one..]; let data = if same { data[..one].to_vec().into() } else { data };
            let d = w.raw(data); let s = w.zero(if same { "AttributeSingle" } else { "AttributeArray" }); w.ptr(s, "data", d); if same { w.int(at, "storage_type", 1); } else { w.int(s, "size", n as i64); } w.link(at, "data", s);
        }
    }
    fn attribute<'b>(&self, d: &'b AttrData) -> (&'static str, Cow<'b, [u8]>) {
        use bytemuck::cast_slice as c;
        match d {
            AttrData::Bool(v) => ("BOOLEAN", Cow::Borrowed(c(v))), AttrData::Int(v) => ("INT", Cow::Borrowed(c(v))), AttrData::Float(v) => ("FLOAT", Cow::Borrowed(c(v))), AttrData::Float2(v) => ("FLOAT2", Cow::Borrowed(c(v))), AttrData::Float3(v) => ("FLOAT_VECTOR", Cow::Borrowed(c(v))),
            AttrData::Color(v) => ("FLOAT_COLOR", Cow::Borrowed(c(v))), AttrData::ByteColor(v) => ("BYTE_COLOR", Cow::Borrowed(c(v))), AttrData::Quat(v) => ("QUATERNION", Cow::Borrowed(c(v))),
            AttrData::Str(v) => ("STRING", v.iter().flat_map(|s| { let mut b = [0u8; 256]; let mut n = s.len().min(255); while !s.is_char_boundary(n) { n -= 1; } b[..n].copy_from_slice(&s.as_bytes()[..n]); b[255] = n as u8; b }).collect::<Vec<u8>>().into()),
        }
    }
    fn mesh(&self, id: usize, i: Id<std::sync::Arc<Mesh>>) -> Arena<'a> {
        let m: &'a Mesh = self.d.meshes.get(i).expect("listed"); let what = format!("mesh '{}'", m.name); let (mut w, a) = self.start(id, "ME"); let (nv, ne, nf, nc) = (m.verts_len(), m.edges_len(), m.faces_len(), m.corners_len());
        for (k, n) in [("totvert", nv), ("totedge", ne), ("totpoly", nf), ("totloop", nc)] { w.int(a, k, n as i64); } use bytemuck::cast_slice as c;
        let mut l: Vec<(&'a str, i64, &'static str, usize, Cow<'a, [u8]>)> = vec![("position", 0, "FLOAT_VECTOR", nv, c(&m.positions).into()), (".edge_verts", 1, "INT32_2D", ne, c(&m.edges).into()), (".corner_vert", 3, "INT", nc, c(&m.corner_vert).into()), (".corner_edge", 3, "INT", nc, c(&m.corner_edge).into())];
        for (k, x) in &m.attributes {
            let (domain, n) = (match x.domain { Domain::Point => 0, Domain::Edge => 1, Domain::Face => 2, Domain::Corner => 3 }, m.domain_len(x.domain)); if x.data.len() != n { self.note(format!("{what}: attribute '{k}' has the wrong length and is not written")); continue; }
            if let ("custom_normal", Domain::Corner, AttrData::Float3(v)) = (k.as_str(), x.domain, &x.data) { let e = crate::normals::encode(m, v); if e.iter().any(|p| *p != [0, 0]) { l.push((k, 3, "INT16_2D", n, c::<[i16; 2], u8>(&e).to_vec().into())); } continue; }
            let (ty, data) = self.attribute(&x.data); l.push((k, domain, ty, n, data));
        }
        self.attributes(&mut w, a, "attribute_storage", l); let f = if nf > 0 { w.slice(&m.face_offsets) } else { 0 }; w.ptr(a, "poly_offset_indices", f);
        for (k, n) in [("active_uv_map_attribute", m.uv_maps.get(m.active_uv)), ("default_uv_map_attribute", m.uv_maps.get(m.active_render_uv)), ("active_color_attribute", m.active_color.as_ref()), ("default_color_attribute", m.active_color.as_ref())] { if let Some(n) = n { w.str(a, k, n); } }
        self.materials(&mut w, a, &m.materials); self.groups(&mut w, a, "vertex_group_names", &m.vertex_groups);
        if m.weights.len() == nv && m.weights.iter().any(|w| !w.is_empty()) {
            let d = w.many("MDeformVert", nv); let (size, op, on) = (LAYOUT.size("MDeformVert"), LAYOUT.offset("MDeformVert", "dw"), LAYOUT.offset("MDeformVert", "totweight")); let st = { let t = w.many("MDeformWeight", 0); let s = w.blocks[t.block].st; w.blocks.pop(); s }; let base = w.blocks.len(); let first = w.address(base);
            let mut b = std::mem::take(w.blocks[d.block].data.to_mut()); let mut k = 0u64; w.blocks.reserve(nv);
            for (v, x) in m.weights.iter().zip(b.chunks_exact_mut(size)) { if x.is_empty() || v.is_empty() { continue; } x[op..op + 8].copy_from_slice(&(first + 16 * k).to_le_bytes()); x[on..on + 4].copy_from_slice(&(v.len() as i32).to_le_bytes()); k += 1; w.blocks.push(Out { st, count: v.len(), data: v.iter().flat_map(|(g, x)| { let (a, b) = ((*g as i32).to_le_bytes(), x.to_le_bytes()); [a[0], a[1], a[2], a[3], b[0], b[1], b[2], b[3]] }).collect::<Vec<u8>>().into() }); }
            w.blocks[d.block].data = b.into(); let l = w.zero("CustomDataLayer"); w.int(l, "type", 2); w.link(l, "data", d); w.link(a, "vdata.layers", l); w.int(a, "vdata.totlayer", 1); w.int(a, "vdata.maxlayer", 1);
        }
        w.ptr(a, "key", self.key_address(DataRef::Mesh(i))); self.custom(&mut w, a, "id.properties", &m.custom, &what); w
    }
    fn shape_keys(&self, id: usize, r: DataRef) -> Arena<'a> {
        let (k, kind): (&'a ShapeKeys, i64) = match r { DataRef::Mesh(i) => (self.d.meshes.get(i).and_then(|m| m.shape_keys.as_ref()).expect("listed"), 0), DataRef::Block(i) => match self.d.blocks.get(i).map(|b| &b.data) { Some(BlockData::Lattice(l)) => (l.shape_keys.as_ref().expect("listed"), 1), _ => unreachable!("only meshes and lattices have keys") }, _ => unreachable!("only meshes and lattices have keys") };
        let _ = kind; let (mut w, a) = self.start(id, "KE"); w.ptr(a, "from", self.address(r)); map::write_one(&mut w, a, "parts/Key", "use_relative", k.relative); w.f32s(a, "ctime", &[k.eval_time]); w.int(a, "totkey", k.keys.len() as i64); w.int(a, "uidgen", k.keys.len() as i64 + 1);
        let b: Vec<At> = k.keys.iter().enumerate().map(|(i, k)| { let b = w.template("KeyBlock"); w.str(b, "name", &k.name); w.str(b, "vgroup", &k.vertex_group); w.int(b, "uid", i as i64 + 1); w.int(b, "relative", k.relative_to as i64); w.f32s(b, "pos", &[i as f32 * 0.1]); for (n, v) in [("curval", k.value), ("slidermin", k.slider_min), ("slidermax", k.slider_max)] { w.f32s(b, n, &[v]); } map::write_one(&mut w, b, "parts/ShapeKey", "mute", k.mute); let d = w.slice(&k.positions); w.ptr(b, "data", d); w.int(b, "totelem", k.positions.len() as i64); b }).collect();
        w.list(a, "block", &b); if let Some(&f) = b.first() { w.link(a, "refkey", f); } if kind == 1 { w.int(a, "elemsize", 12); } self.anim(&mut w, a, &k.anim, None, false, "shape keys"); w
    }
    fn curve(&self, id: usize, i: Id<Curve>) -> Arena<'a> {
        let c: &'a Curve = self.d.curves.get(i).expect("listed"); let what = format!("curve '{}'", c.name); let font = c.kind == "FONT"; if c.kind == "HAIR" { return self.hair(id, i, c, &what); }
        let (mut w, a) = self.start(id, if font { "CUF" } else { "CU" }); self.head(&mut w, a, id, "CU");
        w.int(a, "type", LAYOUT.object_type(match c.kind.as_str() { "FONT" => "FONT", "SURFACE" => "SURFACE", _ => "CURVE" }));
        self.bag(&mut w, a, &c.props.schema, &c.props, &[], &["fill_mode", "text_boxes", "bevel_object", "body", "font", "font_bold", "font_italic", "font_bold_italic", "bevel_profile"], &what); w.ptr(a, "bevobj", self.opt(c.bevel_object, DataRef::Object)); let flat = c.props.str("dimensions") != "3D"; let fill = if flat { "parts/Fill2D" } else { "parts/Fill3D" };
        let f = c.props.str("fill_mode"); if map::value_of(fill, "fill_mode", f).is_some() { map::write_one(&mut w, a, fill, "fill_mode", f); }
        self.materials(&mut w, a, &c.materials); if c.props.str("bevel_mode") == "PROFILE" { let b = w.template("CurveProfile"); w.link(a, "bevel_profile", b); if let Some(PropValue::Curves(p)) = c.props.values.get("bevel_profile") { self.profile(&mut w, b, p); } }
        if font {
            let body = c.props.str("body"); w.str(a, "str", body); let n = body.chars().count(); w.int(a, "len", body.len() as i64); w.int(a, "len_wchar", n as i64); w.int(a, "pos", n as i64); let s = w.many("CharInfo", n + 4); w.link(a, "strinfo", s); if body.is_empty() { let p = w.text(""); w.ptr(a, "str", p); }
            for (f, k) in [("vfont", "font"), ("vfontb", "font_bold"), ("vfonti", "font_italic"), ("vfontbi", "font_bold_italic")] { let v = c.props.values.get(k).and_then(|v| v.as_str()).unwrap_or("<builtin>"); w.ptr(a, f, self.value_address(&PropValue::Str(v.into()))); }
            if let Some(PropValue::Floats(b)) = c.props.values.get("text_boxes") && b.len() >= 4 { let n = b.len() / 4; let t = w.many("TextBox", n.max(256)); for i in 0..n { let x = w.nth(t, i); for (k, f) in ["x", "y", "w", "h"].iter().enumerate() { w.f32s(x, f, &[b[i * 4 + k] as f32]); } } w.link(a, "tb", t); w.int(a, "totbox", n as i64); w.int(a, "actbox", 1); }
        }
        let mut list = vec![];
        for s in &c.splines {
            let n = w.template("Nurb"); map::write_one(&mut w, n, "parts/Spline", "type", s.kind.as_str()); let v = s.across.clone().unwrap_or_default(); let rows = v.count.max(1) as i64; w.int(n, "pntsu", s.points.len() as i64 / rows); w.int(n, "pntsv", rows); w.int(n, "flagv", 0i64); if s.across.is_some() { w.int(n, "orderv", v.order as i64); w.int(n, "resolv", v.resolution as i64); for (k, x) in [("use_cyclic_v", v.cyclic), ("use_endpoint_v", v.use_endpoint), ("use_bezier_v", v.use_bezier)] { map::write_one(&mut w, n, "parts/Spline", k, x); } }
            if s.kind == "NURBS" { let (n_u, u) = (s.points.len() / rows as usize, s.order as usize); for (f, k) in [("knotsu", crate::curve::knots(n_u, u, s.cyclic, s.use_endpoint, s.use_bezier)), ("knotsv", if s.across.is_some() { crate::curve::knots(rows as usize, v.order as usize, v.cyclic, v.use_endpoint, v.use_bezier) } else { None })] { if let Some(k) = k { let r = w.raw(k.iter().flat_map(|x| x.to_le_bytes()).collect::<Vec<u8>>()); w.ptr(n, f, r); } } } w.int(n, "orderu", s.order as i64); w.int(n, "resolu", s.resolution as i64); w.int(n, "mat_nr", s.material_index as i64); w.int(n, "flagu", 0i64);
            for (k, v) in [("use_cyclic_u", s.cyclic), ("use_endpoint_u", s.use_endpoint), ("use_bezier_u", s.use_bezier), ("use_smooth", s.smooth)] { map::write_one(&mut w, n, "parts/Spline", k, v); } if flat { map::write_one(&mut w, n, "parts/Spline", "use_smooth", s.smooth); }
            if s.kind == "BEZIER" {
                let b = w.many("BezTriple", s.points.len()); w.link(n, "bezt", b); let h = |t: &str| map::value_of("parts/BezierSplinePoint", "handle_left_type", t).unwrap_or(0);
                for (i, p) in s.points.iter().enumerate() { let x = w.nth(b, i); let v = [p.handle_left, p.co, p.handle_right]; w.f32s(x, "vec", &v.iter().flat_map(|v| v.to_array()).collect::<Vec<f32>>()); w.f32s(x, "radius", &[p.radius]); w.f32s(x, "alfa", &[p.tilt]); w.int(x, "h1", h(&p.handle_left_type)); w.int(x, "h2", h(&p.handle_right_type)); for (i, f) in ["f1", "f2", "f3"].iter().enumerate() { w.int(x, f, (p.flags >> i & 1) as i64); } w.int(x, "hide", (p.flags >> 3 & 1) as i64); }
            } else { let b = w.many("BPoint", s.points.len()); w.link(n, "bp", b); for (i, p) in s.points.iter().enumerate() { let x = w.nth(b, i); w.f32s(x, "vec", &[p.co.x, p.co.y, p.co.z, p.w]); w.f32s(x, "radius", &[p.radius]); w.f32s(x, "alfa", &[p.tilt]); w.int(x, "f1", (p.flags >> 1 & 1) as i64); w.int(x, "hide", (p.flags >> 3 & 1) as i64); } }
            list.push(n);
        }
        w.list(a, "nurb", &list); self.custom(&mut w, a, "id.properties", &c.custom, &what); self.anim(&mut w, a, &c.anim, Some(DataRef::Curve(i)), false, &what); w
    }
    fn hair(&self, id: usize, i: Id<Curve>, c: &'a Curve, what: &str) -> Arena<'a> {
        let (mut w, a) = self.start(id, "CV"); let (np, nc) = (c.points_len(), c.splines.len()); w.int(a, "geometry.point_size", np as i64); w.int(a, "geometry.curve_size", nc as i64);
        let mut offsets = vec![0u8; 4]; let mut n = 0u32; for s in &c.splines { n += s.points.len() as u32; offsets.extend(n.to_le_bytes()); } let o = if nc > 0 { w.raw(offsets) } else { 0 }; w.ptr(a, "geometry.curve_offsets", o);
        let pts = || c.splines.iter().flat_map(|s| &s.points); let mut l: Vec<(&'a str, i64, &'static str, usize, Cow<'a, [u8]>)> = vec![("position", 0, "FLOAT_VECTOR", np, pts().flat_map(|p| p.co.to_array()).flat_map(|x| x.to_le_bytes()).collect::<Vec<u8>>().into()), ("radius", 0, "FLOAT", np, pts().flat_map(|p| p.radius.to_le_bytes()).collect::<Vec<u8>>().into())];
        if let Some(PropValue::Floats(k)) = c.props.values.get("curve_type") && k.len() == nc { l.push(("curve_type", 4, "INT8", nc, k.iter().map(|x| *x as i8 as u8).collect::<Vec<u8>>().into())); }
        if c.splines.iter().any(|s| s.cyclic) { l.push(("cyclic", 4, "BOOLEAN", nc, c.splines.iter().map(|s| s.cyclic as u8).collect::<Vec<u8>>().into())); }
        for k in c.attribute_names() { if let Some((d, v)) = c.attribute(k) { let n = v.len(); let k = c.props.values.get_key_value(k).map_or("", |x| x.0.as_str()); let (ty, b) = self.attribute(&v); let b = b.into_owned(); l.push((k, if d == CurveDomain::Curve { 4 } else { 0 }, ty, n, b.into())); } }
        self.attributes(&mut w, a, "geometry.attribute_storage", l); self.materials(&mut w, a, &c.materials);
        if let Some(v) = c.props.values.get("surface") { w.ptr(a, "surface", self.value_address(v)); } if let Some(v) = c.props.values.get("surface_uv_map").and_then(|v| v.as_str()) { w.str(a, "surface_uv_map", v); }
        self.custom(&mut w, a, "id.properties", &c.custom, what); self.anim(&mut w, a, &c.anim, Some(DataRef::Curve(i)), false, what); w
    }
    fn armature(&self, id: usize, i: Id<Armature>) -> Arena<'a> {
        let m: &'a Armature = self.d.armatures.get(i).expect("listed"); let what = format!("armature '{}'", m.name); let (mut w, a) = self.start(id, "AR"); self.bag(&mut w, a, "types/Armature", &m.props, &[], &["pose_position"], &what); map::write_one(&mut w, a, "types/Armature", "pose_position", if m.rest_position { "REST" } else { "POSE" });
        let mut at: HashMap<&str, At> = HashMap::new(); let mut kids: BTreeMap<&str, Vec<At>> = BTreeMap::new(); let mut rest: HashMap<&str, (glam::Mat3, Vec3)> = HashMap::new(); let mut cols: indexmap::IndexMap<&str, Vec<At>> = Default::default();
        for b in &m.bones {
            let x = w.template("Bone"); w.str(x, "name", &b.name); self.bag(&mut w, x, "types/Bone", &b.props, &[], &["name", "inherit_scale", "use_deform", "use_inherit_rotation", "use_local_location", "bbone_custom_handle_start", "bbone_custom_handle_end"], &format!("bone '{}' of {what}", b.name));
            for (k, v) in [("inherit_scale", PropValue::from(b.inherit_scale.as_str())), ("use_deform", b.use_deform.into()), ("use_inherit_rotation", b.use_inherit_rotation.into()), ("use_local_location", b.use_local_location.into())] { map::write_one(&mut w, x, "types/Bone", k, v); }
            // `parent` keeps the rest matrices, so that head, tail and roll relative to the parent follow.
            let r = bone_matrix(b.tail - b.head, b.roll); let (pr, pt) = b.parent.as_deref().and_then(|p| rest.get(p)).copied().unwrap_or((glam::Mat3::IDENTITY, Vec3::ZERO)); rest.insert(&b.name, (r, b.tail)); let back = pr.transpose(); let (h, t) = if b.parent.is_some() { (back * (b.head - pt), back * (b.tail - pt)) } else { (b.head, b.tail) };
            w.f32s(x, "head", &h.to_array()); w.f32s(x, "tail", &t.to_array()); w.f32s(x, "roll", &[xen_anim::bone::roll_from_matrix(&(back * r))]); w.f32s(x, "bone_mat", &(back * r).to_cols_array()); w.f32s(x, "arm_head", &b.head.to_array()); w.f32s(x, "arm_tail", &b.tail.to_array()); w.f32s(x, "arm_roll", &[b.roll]);
            w.f32s(x, "arm_mat", &Mat4::from_mat3_translation(r, b.head).to_cols_array()); w.f32s(x, "length", &[(b.tail - b.head).length()]); w.f32s(x, "rad_head", &[b.head_radius]); w.f32s(x, "rad_tail", &[b.tail_radius]); w.f32s(x, "dist", &[b.envelope_distance]); w.bits(x, "flag", 0, 16, if b.use_connect { 16 } else { 0 });
            self.custom(&mut w, x, "prop", &b.custom, &what); if let Some(p) = b.parent.as_deref() && let Some(p) = at.get(p) { w.link(x, "parent", *p); } kids.entry(b.parent.as_deref().unwrap_or("")).or_default().push(x); at.insert(&b.name, x);
            for c in &b.collections { cols.entry(c).or_default().push(x); }
        }
        for b in &m.bones { for (k, f) in [("bbone_custom_handle_start", "bbone_prev"), ("bbone_custom_handle_end", "bbone_next")] { let n = b.props.values.get(k).and_then(|v| v.as_str()).unwrap_or(""); if n.is_empty() { continue; } match at.get(n) { Some(t) => w.link(at[b.name.as_str()], f, *t), None => self.note(format!("bone '{}' of {what}: its handle bone '{n}' is missing", b.name)) } } }
        for (k, v) in &kids { match at.get(k) { Some(p) if !k.is_empty() => w.list(*p, "childbase", v), _ => w.list(a, "bonebase", v) } }
        // The tree lies level by level: roots first, then the children of each in turn.
        let mut flat: Vec<serde_json::Value> = m.custom.get("_xen:collections").and_then(|v| serde_json::from_str(v.as_str()?).ok()).unwrap_or_default(); for n in cols.keys() { fn has(l: &[serde_json::Value], n: &str) -> bool { l.iter().any(|c| c["n"] == n || c == n || c["k"].as_array().is_some_and(|k| has(k, n))) } if !has(&flat, n) { flat.push((*n).into()); } }
        let roots = flat.len(); let mut under = vec![]; let mut at_ = 0; while at_ < flat.len() { let k: Vec<serde_json::Value> = flat[at_].as_object_mut().and_then(|o| o.remove("k")).and_then(|k| k.as_array().cloned()).unwrap_or_default(); under.push((flat.len(), k.len())); flat.extend(k); at_ += 1; }
        let c: Vec<At> = flat.iter().zip(&under).map(|(j, u)| { let n = j.as_str().or(j["n"].as_str()).unwrap_or("Collection"); let none = vec![]; let b = cols.get(n).unwrap_or(&none); let c = w.template("BoneCollection"); w.str(c, "name", n); w.int(c, "child_index", if u.1 > 0 { u.0 as i64 } else { 0 }); w.int(c, "child_count", u.1 as i64); w.bits(c, "flags", 0, 1 | 16 | 32, (j["v"] != false) as i64 | (j["s"] == true) as i64 * 16 | (j["e"] != false) as i64 * 32); let l: Vec<At> = b.iter().map(|b| { let m = w.zero("BoneCollectionMember"); w.link(m, "bone", *b); m }).collect(); w.list(c, "bones", &l); c }).collect();
        w.list(a, "collections", &c); w.int(a, "collection_array_num", c.len() as i64); w.int(a, "collection_root_count", roots as i64); let p: Vec<u64> = c.iter().map(|c| w.to(*c)).collect(); let p = w.pointers(&p); w.ptr(a, "collection_array", p);
        if let Some(n) = cols.keys().next() { w.str(a, "active_collection_name", n); }
        self.custom(&mut w, a, "id.properties", &m.custom, &what); self.anim(&mut w, a, &m.anim, Some(DataRef::Armature(i)), false, &what); w
    }

    // --- small datablocks
    /// A template whose second block becomes the node tree.
    fn with_tree(&self, id: usize, template: &str, tree: &'a NodeTree, on: bool, what: &str) -> (Arena<'a>, At, Option<At>) {
        let mut w = Arena::new(id); let a = w.template(template);
        // Its own parts were made behind it: the tree takes the second place, so they move behind the tree.
        let parts = w.blocks.split_off(1); let t = w.template("NT/embedded"); let shift = (w.blocks.len() - 1) as u64 * 16; let (lo, hi) = (base_of(id) + 32, base_of(id) + 32 + 16 * parts.len() as u64);
        let count = parts.len(); let first = w.blocks.len(); w.blocks.extend(parts); for b in std::iter::once(0).chain(first..first + count) { for x in w.blocks[b].data.to_mut().as_chunks_mut::<8>().0 { let v = u64::from_le_bytes(*x); if v >= lo && v < hi { *x = (v + shift).to_le_bytes(); } } }
        self.head(&mut w, a, id, &template[..2]); w.link(a, "nodetree", t); w.ptr(t, "owner_id", w.address(0)); w.str(t, "id.name", "NTShader Nodetree"); w.int(t, "id.flag", EMBEDDED); if on || !tree.nodes.is_empty() { self.tree(&mut w, t, tree, what); } (w, a, Some(t))
    }
    fn tree_anim(&self, w: &mut Arena<'a>, a: At, t: Option<At>, anim: &'a AnimData, r: DataRef, what: &str) { self.anim(w, a, anim, Some(r), false, what); if let Some(t) = t { self.anim(w, t, anim, Some(r), true, what); } }
    fn material(&self, id: usize, i: Id<Material>) -> Arena<'a> {
        let m: &'a Material = self.d.materials.get(i).expect("listed"); let what = format!("material '{}'", m.name); let (mut w, a, t) = self.with_tree(id, "MA", &m.tree, m.use_nodes, &what); self.bag(&mut w, a, "types/Material", &m.props, &[], &["use_nodes"], &what); self.cycles(&mut w, a, &m.props, &what);
        if !m.use_nodes { self.note(format!("{what} does not use its nodes; in Blender 5 every material does")); } self.custom(&mut w, a, "id.properties", &m.custom, &what); self.tree_anim(&mut w, a, t, &m.anim, DataRef::Material(i), &what); w
    }
    fn world(&self, id: usize, i: Id<World>) -> Arena<'a> {
        let m: &'a World = self.d.worlds.get(i).expect("listed"); let what = format!("world '{}'", m.name); let (mut w, a, t) = self.with_tree(id, "WO", &m.tree, m.use_nodes, &what); self.bag(&mut w, a, "types/World", &m.props, &[], &["use_nodes"], &what); self.cycles(&mut w, a, &m.props, &what);
        self.custom(&mut w, a, "id.properties", &m.custom, &what); self.tree_anim(&mut w, a, t, &m.anim, DataRef::World(i), &what); w
    }
    fn light(&self, id: usize, i: Id<Light>) -> Arena<'a> {
        let m: &'a Light = self.d.lights.get(i).expect("listed"); let what = format!("light '{}'", m.name); let (mut w, a, t) = if m.use_nodes { self.with_tree(id, &format!("LA/{}", m.kind), &m.tree, true, &what) } else { let mut w = Arena::new(id); let a = w.template(&format!("LA/{}", m.kind)); self.head(&mut w, a, id, "LA"); (w, a, None) };
        self.bag(&mut w, a, &m.props.schema, &m.props, &[], &["use_nodes", "type"], &what); w.int(a, "use_nodes", m.use_nodes as i64); self.cycles(&mut w, a, &m.props, &what); self.custom(&mut w, a, "id.properties", &m.custom, &what); self.tree_anim(&mut w, a, t, &m.anim, DataRef::Light(i), &what); w
    }
    fn camera(&self, id: usize, i: Id<Camera>) -> Arena<'a> {
        let m: &'a Camera = self.d.cameras.get(i).expect("listed"); let what = format!("camera '{}'", m.name); let (mut w, a) = self.start(id, "CA"); self.plain(&mut w, a, &m.props, &what); self.plain(&mut w, a, &m.dof, &what); self.cycles(&mut w, a, &m.props, &what);
        self.custom(&mut w, a, "id.properties", &m.custom, &what); self.anim(&mut w, a, &m.anim, Some(DataRef::Camera(i)), false, &what); w
    }
    fn collection_parts(&self, w: &mut Arena<'a>, a: At, c: &Collection, what: &str) {
        let o: Vec<At> = c.objects.iter().filter(|o| self.d.objects.contains(**o)).map(|o| { let x = w.zero("CollectionObject"); w.ptr(x, "ob", self.address(DataRef::Object(*o))); x }).collect(); w.list(a, "gobject", &o);
        let k: Vec<At> = c.children.iter().filter(|o| self.d.collections.contains(**o)).map(|o| { let x = w.zero("CollectionChild"); w.ptr(x, "collection", self.address(DataRef::Collection(*o))); x }).collect(); w.list(a, "children", &k);
        let out = self.excluded.contains(&c.name); for (k, v) in [("hide_render", c.hide_render && !out), ("hide_viewport", c.hide_viewport && !out)] { map::write_one(w, a, "parts/Collection", k, v); } w.f32s(a, "dupli_ofs", &c.instance_offset.to_array()); self.custom(w, a, "id.properties", &c.custom, what);
    }
    fn collection(&self, id: usize, i: Id<Collection>) -> Arena<'a> { let c = self.d.collections.get(i).expect("listed"); let (mut w, a) = self.start(id, "GR"); self.collection_parts(&mut w, a, c, &format!("collection '{}'", c.name)); w }
    fn image(&self, id: usize, i: Id<Image>) -> Arena<'a> {
        let m: &'a Image = self.d.images.get(i).expect("listed"); let what = format!("image '{}'", m.name); let plain = m.source == "GENERATED" && m.packed.is_none() && {
            // Untouched pixels need not be kept: Blender makes them again.
            let c = m.props.floats::<4>("generated_color"); match &m.pixels { None => true, Some(Pixels::U8(p)) => { let c = c.map(|c| (c.clamp(0.0, 1.0) * 255.0).round() as u8); p.as_chunks::<4>().0.iter().all(|x| *x == c) } Some(Pixels::F32(p)) => p.as_chunks::<4>().0.iter().all(|x| *x == c) } };
        let on_disk = !m.filepath.is_empty() && self.d.abspath(&m.filepath.replace('\\', "/")).exists(); let mut packed: Option<Cow<'a, [u8]>> = m.packed.as_ref().map(|p| Cow::Borrowed(&p[..]));
        if packed.is_none() && !plain && m.pixels.is_some() && (m.source == "GENERATED" || !on_disk) {
            let float = matches!(m.pixels, Some(Pixels::F32(_))); let mut o = xen_io::image::SaveOptions::from_settings(&PropBag::new("types/ImageFormatSettings")); o.color_mode = "RGBA".into(); if float { o.color_depth = 32; }
            match xen_io::image::encode(m, if float { "OPEN_EXR" } else { "PNG" }, &o) { Ok(b) => packed = Some(b.into()), Err(e) => self.note(format!("{what}: its pixels are not written: {e}")) }
        }
        let file = packed.is_some() || m.source != "GENERATED"; let (mut w, a) = self.start(id, if file { "IMFile" } else { "IM" }); self.head(&mut w, a, id, "IM"); self.bag(&mut w, a, "types/Image", &m.props, &[], &["source", "filepath", "filepath_raw", "alpha_mode", "generated_width", "generated_height", "generated_color", "generated_type", "use_generated_float", "colorspace", "is_dirty", "file_format"], &what);
        w.str(a, if w.has(a, "filepath") { "filepath" } else { "name" }, &m.filepath); w.str(a, "colorspace_settings.name", &m.colorspace); map::write_one(&mut w, a, "types/Image", "alpha_mode", m.alpha_mode.as_str()); if file && m.source != "GENERATED" && map::value_of("types/Image", "source", &m.source).is_some() { map::write_one(&mut w, a, "types/Image", "source", m.source.as_str()); }
        if !file { 
            let f = m.props.bool("use_generated_float") || matches!(m.pixels, Some(Pixels::F32(_))); let kind = match m.props.str("generated_type") { "UV_GRID" => 1, "COLOR_GRID" => 2, _ => 0 };
            for t in std::iter::once(a).chain(w.items(a, "tiles")).filter(|t| t.block == a.block || w.has(*t, "gen_x")).collect::<Vec<_>>() { w.int(t, "gen_x", m.width as i64); w.int(t, "gen_y", m.height as i64); w.f32s(t, "gen_color", &m.props.floats::<4>("generated_color")); w.int(t, "gen_type", kind); w.int(t, "gen_flag", f as i64); w.int(t, "gen_depth", if f { 128 } else { 32 }); }
        }
        if let Some(p) = packed { let n = p.len(); let d = w.raw(p); let f = w.zero("PackedFile"); w.int(f, "size", n as i64); w.ptr(f, "data", d); let x = w.zero("ImagePackedFile"); w.link(x, "packedfile", f); w.str(x, "filepath", &m.filepath); w.int(x, "tile_number", 1001); w.list(a, "packedfiles", &[x]); }
        self.custom(&mut w, a, "id.properties", &m.custom, &what); w
    }
    fn node_group(&self, id: usize, i: Id<NodeGroup>) -> Arena<'a> {
        let g: &'a NodeGroup = self.d.node_groups.get(i).expect("listed"); let what = format!("node group '{}'", g.name); let t = format!("NT/{}", if LAYOUT.has(&format!("NT/{}", g.kind)) { &g.kind } else { "ShaderNodeTree" }); let (mut w, a) = self.start(id, &t); self.tree(&mut w, a, &g.tree, &what); self.interface(&mut w, a, g, &what);
        self.custom(&mut w, a, "id.properties", &g.custom, &what); self.anim(&mut w, a, &g.anim, Some(DataRef::NodeGroup(i)), false, &what); w
    }
    fn block(&self, id: usize, i: Id<Block>) -> Arena<'a> {
        let b: &'a Block = self.d.blocks.get(i).expect("listed"); let what = format!("{} '{}'", b.kind, b.name); let r = DataRef::Block(i); let c = code(self.d, r); let kind = b.props.schema.strip_prefix("types/Texture_").unwrap_or("NONE"); let t = if c == "TE" { format!("TE/{kind}") } else { c.into() }; let (mut w, a) = self.start(id, &t);
        self.bag(&mut w, a, &b.props.schema, &b.props, &[], &["color_ramp", "clump_curve", "roughness_curve", "twist_curve", "points_u", "points_v", "points_w"], &what); if w.has(a, "totcol") { self.materials(&mut w, a, &b.materials); }
        let inner = |prefix: &str, schema: &str| -> Option<PropBag> { let mut o = PropBag::new(schema); for (k, v) in &b.props.values { if let Some(k) = k.strip_prefix(prefix).and_then(|k| k.strip_prefix('.')) { o.set_raw(k, v.clone()); } } (!o.values.is_empty()).then_some(o) };
        match &b.data {
            BlockData::Lattice(l) => {
                for (k, n) in ["pntsu", "pntsv", "pntsw", "opntsu", "opntsv", "opntsw"].iter().zip(l.dims.iter().cycle()) { w.int(a, k, *n as i64); } let mut step = 1; for (x, (k, o)) in [("fu", "du"), ("fv", "dv"), ("fw", "dw")].into_iter().enumerate() {
                    let first = l.rest.first().map_or(0.0, |p| p[x]); w.f32s(a, k, &[first]); w.f32s(a, o, &[if l.dims[x] < 2 { 1.0 } else { l.rest.get(step).map_or(1.0, |p| p[x] - first) }]); step *= l.dims[x].max(1) as usize;
                }
                let p = w.many("BPoint", l.points.len()); for (i, c) in l.points.iter().enumerate() { let x = w.nth(p, i); w.f32s(x, "vec", &[c.x, c.y, c.z, 1.0]); w.f32s(x, "weight", &[0.0]); } w.link(a, "def", p); w.ptr(a, "key", self.key_address(r));
                let names: Vec<String> = l.weights.keys().cloned().collect(); self.groups(&mut w, a, "vertex_group_names", &names);
                if !names.is_empty() { let d = w.many("MDeformVert", l.points.len()); for i in 0..l.points.len() { let v: Vec<(usize, f32)> = l.weights.values().enumerate().filter_map(|(g, v)| v.get(i).filter(|x| **x != 0.0).map(|x| (g, *x))).collect(); if v.is_empty() { continue; } let m = w.many("MDeformWeight", v.len()); for (k, (g, x)) in v.iter().enumerate() { let y = w.nth(m, k); w.int(y, "def_nr", *g as i64); w.f32s(y, "weight", &[*x]); } let x = w.nth(d, i); w.link(x, "dw", m); w.int(x, "totweight", v.len() as i64); } w.link(a, "dvert", d); }
            }
            BlockData::Meta(l) => {
                let e: Vec<At> = l.iter().map(|e| { let x = w.zero("MetaElem"); map::write_one(&mut w, x, "types/MetaElement", "type", e.kind.as_str()); let (q, c) = (e.rotation, e.co); for (k, v) in [("x", c.x), ("y", c.y), ("z", c.z), ("rad", e.radius), ("expx", e.size.x), ("expy", e.size.y), ("expz", e.size.z), ("s", e.stiffness)] { w.f32s(x, k, &[v]); } w.f32s(x, "quat", &[q.w, q.x, q.y, q.z]); w.int(x, "flag", e.negative as i64 * 2 + e.hide as i64 * 8); x }).collect(); w.list(a, "elems", &e);
            }
            BlockData::Volume(g) => { for (k, s) in [("render", "types/VolumeRender"), ("display", "types/VolumeDisplay")] { if let (Some(o), Some(x)) = (inner(k, s), w.sub(a, k)) { self.plain(&mut w, x, &o, &what); } } if !g.is_empty() && b.props.str("filepath").is_empty() { self.note(format!("{what}: a .blend file keeps only the path of a volume's grids, and this one has none: save the grids as .vdb first")); } }
            BlockData::Points(m) => {
                let n = m.verts_len(); w.int(a, "totpoint", n as i64); let mut l: Vec<(&'a str, i64, &'static str, usize, Cow<'a, [u8]>)> = vec![("position", 0, "FLOAT_VECTOR", n, bytemuck::cast_slice(&m.positions).into())]; for (k, x) in &m.attributes { if x.data.len() == n { let (t, d) = self.attribute(&x.data); l.push((k, 0, t, n, d)); } } self.attributes(&mut w, a, "attribute_storage", l);
            }
            BlockData::Tree(t) => {
                if let Some(PropValue::Ramp(r)) = b.props.values.get("color_ramp") { let c = match w.follow(a, "coba") { Some(c) => c, None => { let c = w.zero("ColorBand"); w.link(a, "coba", c); c } }; self.ramp(&mut w, c, r); }
                if let (Some(o), Some(x)) = (inner("image_user", ""), w.sub(a, "iuser")) { self.bag(&mut w, x, "parts/ImageUser", &o, &[], &[], &what); } if !t.nodes.is_empty() { self.note(format!("{what}: texture nodes are not written")); }
            }
            BlockData::None => {
                w.int(a, "trail_count", b.props.values.get("trail_count").and_then(|v| v.as_i64()).unwrap_or(1).max(1)); let ph = b.props.str("physics_type"); if ph == "FLUID" || ph == "BOIDS" { let x = w.template(&format!("Particles/{ph}")); w.link(a, if ph == "FLUID" { "fluid" } else { "boids" }, x); }
                for (k, path, s) in blocks::PARTICLES { let Some(o) = inner(k, s) else { continue }; if w.follow(a, path).is_none() { if *s != "types/FieldSettings" { continue; } let x = w.template("PartDeflect"); w.link(a, path, x); } if let Some(x) = w.follow(a, path) { self.plain(&mut w, x, &o, &what); } }
                for (f, k) in [("clumpcurve", "clump_curve"), ("roughcurve", "roughness_curve"), ("twistcurve", "twist_curve")] { if let Some(PropValue::Curves(c)) = b.props.values.get(k) { let x = match w.follow(a, f) { Some(x) => x, None => { let x = w.zero("CurveMapping"); w.link(a, f, x); x } }; self.curves(&mut w, x, c); } }
            }
        }
        self.custom(&mut w, a, "id.properties", &b.custom, &what); self.anim(&mut w, a, &b.anim, Some(r), false, &what); w
    }
    fn font(&self, id: usize, path: &str) -> Arena<'a> { let (mut w, a) = self.start(id, "VF"); w.str(a, if w.has(a, "filepath") { "filepath" } else { "name" }, path); w }
    fn text(&self, id: usize, i: usize) -> Arena<'a> {
        let (mut w, a) = self.start(id, "TX"); w.ptr(a, "name", 0); w.int(a, "flags", if self.texts[i].2 { 19 } else { 3 }); let l: Vec<At> = self.texts[i].1.split('\n').map(|s| { let x = w.zero("TextLine"); let t = w.text(s.trim_end_matches('\r')); w.ptr(x, "line", t); w.int(x, "len", s.trim_end_matches('\r').len() as i64); x }).collect(); w.list(a, "lines", &l); w.link(a, "curl", l[0]); w.link(a, "sell", l[0]); w
    }

    // --- scene
    fn scene(&self, id: usize, which: usize) -> Arena<'a> {
        let (d, s) = (self.d, self.scenes().nth(which).expect("listed")); let what = "the scene"; let mut w = Arena::new(id);
        // The root collection must be the second block, as `address` says.
        let a = w.template("SC"); let root = w.get_ptr(a, "master_collection"); let r = ((root - w.base) / 16 - 1) as usize; if r != 1 { swap(&mut w, 1, r); } self.head(&mut w, a, id, "SC"); w.str(a, "id.name", &format!("SC{}", self.names[id]));
        let m = w.follow(a, "master_collection").expect("in the template"); w.str(m, "id.name", "GRScene Collection"); w.int(m, "id.flag", EMBEDDED); w.ptr(m, "owner_id", w.address(0)); if let Some(c) = d.collections.get(s.root) { self.collection_parts(&mut w, m, c, "the scene's collection"); }
        w.ptr(a, "camera", self.opt(s.camera, DataRef::Object)); w.ptr(a, "world", self.opt(s.world, DataRef::World)); w.ptr(a, "compositing_node_group", self.opt(s.compositor, DataRef::NodeGroup));
        // Time remapping works by the quotient, which Blender keeps beside its parts.
        let r = s.get("RenderSettings"); w.f32s(a, "r.framelen", &[r.f32("frame_map_old").max(1.0) / r.f32("frame_map_new").max(1.0)]);
        w.int(a, "r.cfra", s.frame.floor() as i64); w.f32s(a, "r.subframe", &[s.frame - s.frame.floor()]);
        for (k, b) in s.settings.iter().filter(|x| !matches!(x.0.as_str(), "ViewLayer" | "CyclesRenderLayerSettings" | "ViewLayerEEVEE")) {
            if k == "CyclesRenderSettings" {
                let v: Vec<(String, PropValue)> = b.values.iter().map(|(n, v)| (n.clone(), match (schema::prop("types/CyclesRenderSettings", n).map(|p| p.kind.as_str()), v) { (Some("ENUM"), PropValue::Str(t)) => map::value_of("types/CyclesRenderSettings", n, t).map_or(PropValue::Str(t.clone()), PropValue::Int), _ => int_bool(v) })).filter(|x| !matches!(x.1, PropValue::Str(_)) || schema::prop("types/CyclesRenderSettings", &x.0).is_some_and(|p| p.kind == "STRING")).collect();
                if !v.is_empty() { self.cycles_group(&mut w, a, "id.system_properties", &v, what); } continue;
            }
            self.bag(&mut w, a, &format!("types/{k}"), b, &[], &["studio_light", "curve_mapping", "camera", "world", "frame_current"], what);
        }
        if let Some(b) = s.settings.get("View3DShading") && let Some(l) = b.values.get("studio_light").and_then(|v| v.as_str()) { let f = if matches!(b.str("type"), "MATERIAL" | "RENDERED") { "lookdev_light" } else if b.str("light") == "MATCAP" { "matcap" } else { "studio_light" }; w.str(a, &format!("display.shading.{f}"), l); }
        if let Some(PropValue::Curves(c)) = s.settings.get("ColorManagedViewSettings").and_then(|b| b.values.get("curve_mapping")) { let x = match w.follow(a, "view_settings.curve_mapping") { Some(x) => x, None => { let x = w.zero("CurveMapping"); w.link(a, "view_settings.curve_mapping", x); x } }; self.curves(&mut w, x, c); w.bits(a, "view_settings.flag", 0, 1, 1); }
        let l: Vec<At> = s.markers.iter().map(|m| { let k = w.zero("TimeMarker"); w.str(k, "name", &m.name); w.int(k, "frame", m.frame as i64); w.int(k, "flag", m.select as i64); w.ptr(k, "camera", self.opt(m.camera, DataRef::Object)); k }).collect(); w.list(a, "markers", &l);
        self.view_layers(&mut w, a, s, which == 0);
        let layered = |k: &str| k.contains('@'); let nested: BTreeMap<String, PropBag> = s.nested.iter().filter(|x| !layered(x.0)).map(|(k, v)| (k.clone(), v.clone())).collect(); self.nested(&mut w, a, blocks::SCENE, &nested, &[], what); self.custom(&mut w, a, "id.properties", &s.custom, what); self.anim(&mut w, a, &s.anim, None, false, what); w
    }

    /// The layers of "_xen:layers" (or the one there is), with each object's selection.
    fn view_layers(&self, w: &mut Arena<'a>, scene: At, s: &'a Scene, main: bool) {
        let j: serde_json::Value = s.custom.get("_xen:layers").and_then(|v| serde_json::from_str(v.as_str()?).ok()).unwrap_or_default(); let mut layers = w.items(scene, "view_layers"); layers.truncate(1);
        let list = j["layers"].as_array().cloned().unwrap_or_else(|| vec![serde_json::Value::Null]); while layers.len() < list.len() { layers.push(w.template("ViewLayer")); }
        let names = |k: &str| -> HashSet<&str> { self.state[k].as_array().into_iter().flatten().filter_map(|x| x.as_str()).collect() }; let (picked, hidden) = (names("selected"), names("hidden")); let mut objects = vec![]; let mut seen = HashSet::new(); let mut todo = vec![s.root];
        let mut visited = HashSet::new(); while let Some(i) = todo.pop() { if !visited.insert(i) { continue; } if let Some(c) = self.d.collections.get(i) { objects.extend(c.objects.iter().filter(|o| seen.insert(**o) && self.d.objects.contains(**o)).copied()); todo.extend(c.children.iter().rev()); } }
        let now = list.iter().position(|l| l["name"] == j["active"] && !l.is_null()).unwrap_or(0);
        for (k, (at, l)) in layers.iter().zip(&list).enumerate() {
            let part = |k_: &str| if k == now { s.settings.get(k_) } else { s.nested.get(&format!("{k_}@{}", l["name"].as_str().unwrap_or(""))) }; let what = format!("view layer '{}'", l["name"].as_str().unwrap_or("ViewLayer"));
            if let Some(b) = part("ViewLayer") {
                self.bag(w, *at, "types/ViewLayer", b, &[], &["use", "material_override", "world_override", "name"], &what); let rows = |k: &str| -> Vec<Vec<String>> { b.values.get(k).and_then(|v| serde_json::from_str(v.as_str()?).ok()).unwrap_or_default() };
                let a: Vec<At> = rows("_xen:aovs").iter().map(|r| { let x = w.zero("ViewLayerAOV"); w.str(x, "name", r.first().map_or("", |s| s)); w.int(x, "type", (r.get(1).map(String::as_str) != Some("VALUE")) as i64); x }).collect(); w.list(*at, "aovs", &a); let a: Vec<At> = rows("_xen:lightgroups").iter().map(|r| { let x = w.zero("ViewLayerLightgroup"); w.str(x, "name", r.first().map_or("", |s| s)); x }).collect(); w.list(*at, "lightgroups", &a);
            }
            if let Some(b) = part("CyclesRenderLayerSettings") { let v: Vec<(String, PropValue)> = b.values.iter().map(|(k, v)| (k.clone(), int_bool(v))).collect(); if !v.is_empty() { self.cycles_group(w, *at, "system_properties", &v, &what); } } if part("ViewLayerEEVEE").is_some_and(|b| !b.values.is_empty()) { self.note(format!("{what}: its EEVEE passes are not written")); }
            if let Some(n) = l["name"].as_str() { w.str(*at, "name", n); } if !l.is_null() { w.bits(*at, "flag", 0, 1, (l["use"] != false) as i64); }
            if let Some((i, _)) = l["override"].as_str().filter(|n| !n.is_empty()).and_then(|n| self.d.materials.iter().find(|m| m.1.name == n)) { w.ptr(*at, "mat_override", self.address(DataRef::Material(i))); }
            let bases: Vec<At> = objects.iter().map(|&o| { let n = self.d.objects.get(o).map_or("", |o| &o.name); let b = w.zero("Base"); w.ptr(b, "object", self.address(DataRef::Object(o))); w.int(b, "flag", 214 | (main && picked.contains(n)) as i64 | ((k == now && main && hidden.contains(n)) as i64) << 8); if main && k == now && self.state["active"] == n { w.link(*at, "basact", b); } b }).collect(); w.list(*at, "object_bases", &bases);
            let root = self.layer_collection(w, s.root, l, 0); if let Some(r) = root { w.list(*at, "layer_collections", &[r]); w.link(*at, "active_collection", r); }
        }
        w.list(scene, "view_layers", &layers);
    }
    fn layer_collection(&self, w: &mut Arena<'a>, i: Id<Collection>, l: &serde_json::Value, depth: u32) -> Option<At> {
        let c = self.d.collections.get(i).filter(|_| depth < 100)?; let a = w.template("LayerCollection"); w.ptr(a, "collection", self.address(DataRef::Collection(i)));
        if depth > 0 { for (k, n) in [("exclude", "exclude"), ("holdout", "holdout"), ("indirect", "indirect_only")] { map::write_one(w, a, "parts/LayerCollection", n, l[k].as_array().is_some_and(|x| x.iter().any(|x| *x == c.name.as_str()))); } }
        let kids: Vec<At> = c.children.iter().filter_map(|k| self.layer_collection(w, *k, l, depth + 1)).collect(); w.list(a, "layer_collections", &kids); Some(a)
    }

    fn build(&self, id: usize, j: &Job) -> Arena<'a> {
        let mut w = match j { Job::Scene(k) => self.scene(id, *k), Job::Keys(r) => self.shape_keys(id, *r), Job::Font(p) => self.font(id, p), Job::Text(i) => self.text(id, *i), Job::Ref(r) => match *r {
            DataRef::Object(i) => self.object(id, i), DataRef::Mesh(i) => self.mesh(id, i), DataRef::Material(i) => self.material(id, i), DataRef::Image(i) => self.image(id, i), DataRef::Light(i) => self.light(id, i), DataRef::Camera(i) => self.camera(id, i), DataRef::World(i) => self.world(id, i), DataRef::Armature(i) => self.armature(id, i),
            DataRef::Action(i) => { let a = self.d.actions.get(i).expect("listed"); let (mut w, at) = self.start(id, "AC"); self.action(&mut w, at, i, a); w } DataRef::Curve(i) => self.curve(id, i), DataRef::Collection(i) => self.collection(id, i), DataRef::NodeGroup(i) => self.node_group(id, i), DataRef::Block(i) => self.block(id, i), DataRef::Scene => self.scene(id, 0),
        } };
        if let Job::Ref(r) = j && self.fake.contains(r) { let a = w.first(); w.bits(a, "id.flag", 0, 512, 512); } w
    }
}
fn swap(w: &mut Arena, i: usize, j: usize) { let (a, b) = (w.address(i), w.address(j)); w.blocks.swap(i, j); for x in &mut w.blocks { for c in x.data.to_mut().as_chunks_mut::<8>().0 { let v = u64::from_le_bytes(*c); if v == a { *c = b.to_le_bytes(); } else if v == b { *c = a.to_le_bytes(); } } } }
fn idarray(w: &mut Arena, p: At, sub: i64, n: usize, b: Vec<u8>) { let d = w.raw(b); w.int(p, "type", 5); w.int(p, "subtype", sub); w.int(p, "len", n as i64); w.int(p, "totallen", n as i64); w.ptr(p, "data.pointer", d); }
fn int_bool(v: &PropValue) -> PropValue { match v { PropValue::Bool(b) => PropValue::Int(*b as i64), v => v.clone() } }
fn row_major(v: &PropValue) -> Option<Mat4> { let f = v.as_floats().filter(|f| f.len() == 16)?; Some(Mat4::from_cols_array(&std::array::from_fn(|i| f[i] as f32)).transpose()) }
fn rotmode(m: RotationMode) -> i64 { match m { RotationMode::Quaternion => 0, RotationMode::AxisAngle => -1, RotationMode::Xyz => 1, RotationMode::Xzy => 2, RotationMode::Yxz => 3, RotationMode::Yzx => 4, RotationMode::Zxy => 5, RotationMode::Zyx => 6 } }
fn bone_matrix(dir: Vec3, roll: f32) -> glam::Mat3 { xen_anim::bone::axes_from_roll(dir.as_dvec3(), roll as f64).as_mat3() }

/// Writes the file next to its place and moves it there. The strings name what a .blend file cannot hold.
pub fn save(doc: &Document, path: impl AsRef<Path>, opt: &SaveOptions) -> Result<Vec<String>> {
    let p = path.as_ref(); if p.exists() && !opt.overwrite { return Err(XenError::invalid(format!("{} exists; a .blend file is only replaced when asked: pass overwrite=True (or --force)", p.display()))); }
    // "//" means the folder of the file, and that may be another one now.
    let folder = |p: &Path| std::path::absolute(p).ok().and_then(|p| p.parent().map(Path::to_path_buf)); let moved = match (doc.filepath.as_deref().and_then(folder), folder(p)) { (Some(a), Some(b)) if a != b => Some(rebased(doc, &a, &b)), _ => None };
    if let Some(d) = p.parent().filter(|d| !d.as_os_str().is_empty()) { std::fs::create_dir_all(d).map_err(|e| XenError::file(d, e))?; }
    let (n, notes) = with_file(moved.as_ref().unwrap_or(doc), |parts| {
        let tmp = p.with_extension(format!("blend.{}.tmp", std::process::id())); let put = || -> std::io::Result<()> { let mut f = std::io::BufWriter::with_capacity(1 << 20, std::fs::File::create(&tmp)?); if opt.compress { for c in packed(parts)? { f.write_all(&c)?; } } else { for x in parts { f.write_all(x)?; } } f.into_inner().map_err(|e| e.into_error()).map(|_| ()) };
        put().and_then(|_| std::fs::rename(&tmp, p)).inspect_err(|_| { let _ = std::fs::remove_file(&tmp); }).map_err(|e| XenError::file(p, e))
    })?; n?; Ok(notes)
}
fn rebased(doc: &Document, from: &Path, to: &Path) -> Document {
    let (a, b): (Vec<_>, Vec<_>) = (from.components().collect(), to.components().collect()); let n = a.iter().zip(&b).take_while(|(a, b)| a == b).count();
    let turn = |s: &str| -> Option<String> { let r = s.strip_prefix("//")?; Some(if n == 0 { from.join(r).to_string_lossy().into_owned() } else { format!("//{}{}{r}", "../".repeat(b.len() - n), a[n..].iter().map(|c| format!("{}/", c.as_os_str().to_string_lossy())).collect::<String>()) }) };
    let bag = |b: &mut PropBag| for v in b.values.values_mut() { if let PropValue::Str(s) = v && let Some(t) = turn(s) { *v = t.into(); } };
    let mut d = doc.clone();
    macro_rules! each { ($($pool:ident $x:ident $body:block)*) => { $(for i in d.$pool.iter().map(|x| x.0).collect::<Vec<_>>() { if let Some($x) = d.$pool.get_mut(i) $body })* } }
    each!(images m { if let Some(t) = turn(&m.filepath) { m.filepath = t; } } blocks b { bag(&mut b.props); } objects o { for m in &mut o.modifiers { bag(&mut m.props); m.nested.values_mut().for_each(bag); } }
        curves c { if c.kind == "FONT" { let body = c.props.values.get("body").cloned(); bag(&mut c.props); if let Some(t) = body { c.props.values.insert("body".into(), t); } } });
    for s in std::iter::once(&mut d.scene).chain(&mut d.other_scenes) { s.settings.values_mut().for_each(bag); } d
}
pub fn save_bytes(doc: &Document, opt: &SaveOptions) -> Result<(Vec<u8>, Vec<String>)> { with_file(doc, |p| if opt.compress { packed(p).map(|v| v.concat()).unwrap_or_default() } else { p.concat() }) }

/// Independent zstd frames with a table of their sizes at the end, as Blender writes them.
fn packed(parts: &[Cow<[u8]>]) -> std::io::Result<Vec<Vec<u8>>> {
    const FRAME: usize = 1 << 20; let mut chunks: Vec<Vec<&[u8]>> = vec![vec![]]; let mut room = FRAME;
    for p in parts { let mut p = &p[..]; while !p.is_empty() { let n = p.len().min(room); chunks.last_mut().expect("never empty").push(&p[..n]); p = &p[n..]; room -= n; if room == 0 { chunks.push(vec![]); room = FRAME; } } }
    chunks.retain(|c| !c.is_empty()); let mut o: Vec<Vec<u8>> = chunks.par_iter().map(|c| zstd::encode_all(&c.concat()[..], 3)).collect::<std::io::Result<_>>()?;
    let mut t = vec![0x5E, 0x2A, 0x4D, 0x18]; t.extend((o.len() as u32 * 8 + 9).to_le_bytes()); for (c, z) in chunks.iter().zip(&o) { t.extend((z.len() as u32).to_le_bytes()); t.extend((c.iter().map(|x| x.len()).sum::<usize>() as u32).to_le_bytes()); } t.extend((o.len() as u32).to_le_bytes()); t.push(0); t.extend(0x8F92_EAB1u32.to_le_bytes()); o.push(t); Ok(o)
}

/// The datablocks that are kept without a user, listed by kind (the order of python handles) and name.
fn fakes(d: &Document, state: &serde_json::Value) -> HashSet<DataRef> {
    let mut want: HashMap<i64, HashSet<&str>> = HashMap::new(); for x in state["fake"].as_array().into_iter().flatten() { if let (Some(k), Some(n)) = (x[0].as_i64(), x[1].as_str()) { want.entry(k).or_default().insert(n); } }
    let mut o = HashSet::new(); macro_rules! all { ($($n:literal $pool:ident $k:ident),*) => { $(if let Some(w) = want.get(&$n) { o.extend(d.$pool.iter().filter(|x| w.contains(x.1.name.as_str())).map(|x| DataRef::$k(x.0))); })* } }
    all!(0 objects Object, 1 meshes Mesh, 2 materials Material, 3 images Image, 4 lights Light, 5 cameras Camera, 6 worlds World, 7 armatures Armature, 8 actions Action, 9 curves Curve, 10 collections Collection, 11 node_groups NodeGroup, 13 blocks Block); o
}
fn with_file<T>(doc: &Document, f: impl FnOnce(&[Cow<[u8]>]) -> T) -> Result<(T, Vec<String>)> {
    let state: serde_json::Value = doc.scene.custom.get("_xen:state").and_then(|s| serde_json::from_str(s.as_str()?).ok()).unwrap_or_default(); let texts: Vec<(String, String, bool)> = state["texts"].as_object().into_iter().flatten().map(|(k, v)| (k.clone(), v["text"].as_str().or(v.as_str()).unwrap_or("").to_string(), v["module"] == true)).collect();
    let mut jobs: Vec<(Job, &'static str, String)> = std::iter::once(&doc.scene).chain(&doc.other_scenes).enumerate().map(|(i, s)| (Job::Scene(i), "SC", s.name.clone())).collect(); let mut fonts: Vec<String> = vec![];
    macro_rules! all { ($($pool:ident $k:ident),*) => { $(for (i, x) in doc.$pool.iter() { let r = DataRef::$k(i); if std::iter::once(&doc.scene).chain(&doc.other_scenes).any(|s| r == DataRef::Collection(s.root)) { continue; } jobs.push((Job::Ref(r), code(doc, r), x.name.clone())); })* } }
    all!(collections Collection, objects Object, meshes Mesh, curves Curve, blocks Block, armatures Armature, lights Light, cameras Camera, materials Material, node_groups NodeGroup, worlds World, actions Action);
    for (i, x) in doc.images.iter() { if x.source != "VIEWER" { jobs.push((Job::Ref(DataRef::Image(i)), "IM", x.name.clone())); } }
    for (i, m) in doc.meshes.iter() { if m.shape_keys.as_ref().is_some_and(|k| !k.keys.is_empty()) { jobs.push((Job::Keys(DataRef::Mesh(i)), "KE", "Key".into())); } }
    for (i, b) in doc.blocks.iter() { if let BlockData::Lattice(l) = &b.data && l.shape_keys.as_ref().is_some_and(|k| !k.keys.is_empty()) { jobs.push((Job::Keys(DataRef::Block(i)), "KE", "Key".into())); } }
    for (_, c) in doc.curves.iter().filter(|c| c.1.kind == "FONT") { for k in ["font", "font_bold", "font_italic", "font_bold_italic"] { let n = c.props.values.get(k).and_then(|v| v.as_str()).unwrap_or("<builtin>"); if !fonts.iter().any(|f| f == n) { fonts.push(n.into()); } } }
    for (_, g) in doc.node_groups.iter() { for n in g.tree.nodes.values() { if let Some(PropValue::Str(s)) = n.props.values.get("font") && !fonts.contains(s) { fonts.push(s.clone()); } } }
    for p in &fonts { jobs.push((Job::Font(p.clone()), "VF", if p == "<builtin>" { "Bfont Regular".into() } else { Path::new(p).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or(p.clone()) })); }
    for (i, t) in texts.iter().enumerate() { jobs.push((Job::Text(i), "TX", t.0.clone())); }
    // Names are unique within a kind and at most 255 bytes long.
    let mut taken: HashMap<&str, HashSet<String>> = HashMap::new(); let mut names = vec![]; let mut notes = vec![];
    for (_, c, n) in &jobs { let t = taken.entry(c).or_default(); let mut s: &str = n; while s.len() > 250 { s = &s[..s.floor_char_boundary(s.len() - 1)]; } let u = unique_name(if s.is_empty() { "Unnamed" } else { s }, |x| t.contains(x)); if u != *n && *c != "KE" { notes.push(format!("'{n}' is called '{u}' in the file: names there are unique and short")); } t.insert(u.clone()); names.push(u); }
    let (mut ids, mut keys, mut font) = (HashMap::new(), HashMap::new(), HashMap::new()); for (i, j) in jobs.iter().enumerate() { match &j.0 { Job::Ref(r) => { ids.insert(*r, i); } Job::Keys(r) => { keys.insert(*r, i); } Job::Font(p) => { font.insert(p.clone(), i); } _ => {} } }
    let mut w = Writer { d: doc, texts, fake: fakes(doc, &state), state, excluded: doc.scene.custom.get("_xen:layers").and_then(|v| serde_json::from_str::<serde_json::Value>(v.as_str()?).ok()).and_then(|j| Some(j["layers"].as_array()?.iter().find(|l| l["name"] == j["active"])?["exclude"].as_array()?.iter().filter_map(|x| x.as_str().map(String::from)).collect())).unwrap_or_default(), ids, keys, fonts: font, scene: 0, slots: HashMap::new(), names, notes: Mutex::new(notes) }; w.slots = w.find_slots();
    let built: Vec<Arena> = jobs.par_iter().enumerate().map(|(i, j)| w.build(i, &j.0)).collect();
    let l = &*LAYOUT; let mut parts: Vec<Cow<[u8]>> = Vec::with_capacity(built.iter().map(|b| b.blocks.len()).sum::<usize>() * 2 + 8); parts.push(l.header.clone().into());
    let head = |code: &[u8; 4], st: u32, old: u64, len: usize, n: usize| -> Vec<u8> { let mut h = Vec::with_capacity(32); h.extend(code); h.extend(st.to_le_bytes()); h.extend(old.to_le_bytes()); h.extend((len as u64).to_le_bytes()); h.extend((n as u64).to_le_bytes()); h };
    let mut g = Arena::new(jobs.len()); let at = g.template("GLOB"); g.ptr(at, "curscene", base_of(0) + 16); let layers: serde_json::Value = doc.scene.custom.get("_xen:layers").and_then(|v| serde_json::from_str(v.as_str()?).ok()).unwrap_or_default(); let now = layers["layers"].as_array().and_then(|l| l.iter().position(|l| l["name"] == layers["active"])).unwrap_or(0); let v = built[0].items(built[0].first(), "view_layers").get(now).map_or(0, |v| built[0].to(*v)); g.ptr(at, "cur_view_layer", v); g.ptr(at, "curscreen", 0);
    let glob = g.blocks.swap_remove(0); parts.push(head(b"GLOB", glob.st, g.base, glob.data.len(), 1).into()); parts.push(glob.data);
    for (b, j) in built.into_iter().zip(&jobs) { let (c, base) = (j.1.as_bytes(), b.base); for (i, x) in b.blocks.into_iter().enumerate() { parts.push(head(&if i == 0 { [c[0], c[1], 0, 0] } else { *b"DATA" }, x.st, base + 16 * (i as u64 + 1), x.data.len(), x.count).into()); parts.push(x.data); } }
    parts.push(head(b"DNA1", 0, 8, l.dna.len(), 1).into()); parts.push((&l.dna[..]).into()); parts.push(head(b"ENDB", 0, 0, 0, 0).into());
    let t = f(&parts); let mut n = w.notes.into_inner().unwrap_or_else(|e| e.into_inner()); let mut seen = HashSet::new(); n.retain(|x| seen.insert(x.clone())); n.sort(); Ok((t, n))
}
/// The order Blender keeps pose bones in: each bone followed by what hangs on it.
fn depth_first(a: &Armature) -> Vec<&Bone> {
    let mut kids: HashMap<&str, Vec<&Bone>> = HashMap::new(); let mut o = Vec::with_capacity(a.bones.len()); for b in a.bones.iter().rev() { kids.entry(b.parent.as_deref().unwrap_or("")).or_default().push(b); }
    let mut stack = kids.remove("").unwrap_or_default(); while let Some(b) = stack.pop() { o.push(b); if let Some(k) = kids.remove(b.name.as_str()) { stack.extend(k); } } o
}

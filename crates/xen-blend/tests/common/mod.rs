//! The facts tools/facts.py writes from Blender, taken from a Document instead. Keys that Blender's side does not have are ignored by the comparison.
use serde_json::{Value as J, json};
use std::collections::BTreeMap;
use xen_core::*;

#[derive(Default)]
pub struct Facts { pub facts: BTreeMap<String, J>, pub arrays: BTreeMap<String, Vec<u8>> }

struct Ctx<'a> { d: &'a Document, o: Facts }
fn floats(v: impl IntoIterator<Item = f32>) -> J { J::Array(v.into_iter().map(|x| json!(x as f64)).collect()) }
impl Ctx<'_> {
    fn name(&self, r: DataRef) -> J {
        let d = self.d; let s = match r { DataRef::Object(i) => d.objects.get(i).map(|x| &x.name), DataRef::Mesh(i) => d.meshes.get(i).map(|x| &x.name), DataRef::Material(i) => d.materials.get(i).map(|x| &x.name), DataRef::Image(i) => d.images.get(i).map(|x| &x.name), DataRef::Light(i) => d.lights.get(i).map(|x| &x.name), DataRef::Camera(i) => d.cameras.get(i).map(|x| &x.name),
            DataRef::World(i) => d.worlds.get(i).map(|x| &x.name), DataRef::Armature(i) => d.armatures.get(i).map(|x| &x.name), DataRef::Action(i) => d.actions.get(i).map(|x| &x.name), DataRef::Curve(i) => d.curves.get(i).map(|x| &x.name), DataRef::Collection(i) => d.collections.get(i).map(|x| &x.name), DataRef::NodeGroup(i) => d.node_groups.get(i).map(|x| &x.name), DataRef::Block(i) => d.blocks.get(i).map(|x| &x.name), DataRef::Scene => Some(&d.scene.name) };
        json!(s.expect("a reference to nothing"))
    }
    fn mat(&self, m: Option<Id<Material>>) -> J { m.map_or(J::Null, |m| self.name(DataRef::Material(m))) }
    fn val(&self, v: &PropValue) -> J {
        match v { PropValue::None => J::Null, PropValue::Bool(b) => json!(b), PropValue::Int(i) => json!(i), PropValue::Float(f) => json!(f), PropValue::Str(s) => json!(s), PropValue::Floats(f) => json!(f), PropValue::Strs(s) => { let mut s = s.clone(); s.sort(); json!(s) } PropValue::Ref(r) => self.name(*r),
            PropValue::Ramp(r) => { let mut o = vec![json!(r.interpolation), json!(r.color_mode), json!(r.hue_interpolation)]; for s in &r.stops { o.push(json!(s.position as f64)); o.extend(s.color.iter().map(|x| json!(*x as f64))); } J::Array(o) }
            PropValue::Curves(c) => { let mut o = vec![json!(c.use_clip), json!(c.extend), json!(c.clip_min[0]), json!(c.clip_min[1]), json!(c.clip_max[0]), json!(c.clip_max[1])]; for p in c.curves.iter().flatten() { o.extend([json!(p.x as f64), json!(p.y as f64), json!(p.handle)]); } J::Array(o) } }
    }
    fn put(&mut self, k: impl Into<String>, v: J) { self.o.facts.insert(k.into(), v); }
    /// Blender's side writes lists in lists as one.
    fn flat(&mut self, k: impl Into<String>, v: J) { fn go(v: J, o: &mut Vec<J>) { match v { J::Array(l) => l.into_iter().for_each(|x| go(x, o)), v => o.push(v) } } let mut o = vec![]; go(v, &mut o); self.put(k, J::Array(o)); }
    fn raw<T: bytemuck::NoUninit>(&mut self, k: String, v: &[T]) { self.o.arrays.insert(k, bytemuck::cast_slice(v).to_vec()); }
    fn props(&mut self, k: &str, b: &PropBag) {
        if let Some(t) = schema::type_def(&b.schema) { for n in t.props.keys().filter(|n| *n != "name") { let v = b.get(n).map_or(J::Null, |v| self.val(v)); self.put(format!("{k}.{n}"), v); } }
        for (n, v) in b.values.iter().filter(|x| x.0 != "name") { let v = self.val(v); self.put(format!("{k}.{n}"), v); }
    }
    fn custom(&mut self, k: &str, c: &CustomProps) {
        fn flat(o: &mut Facts, k: &str, v: &J) { if let J::Object(m) = v { for (n, v) in m { flat(o, &format!("{k}.{n}"), v); } } else { let l = v.as_array().is_some_and(|a| a.first().is_some_and(|x| x.is_object())); o.facts.insert(k.into(), if l { json!(v.to_string().replace(':', ": ").replace(',', ", ")) } else { v.clone() }); } }
        for (n, v) in c.iter().filter(|x| !x.0.starts_with("_xen")) { let k = format!("{k}.custom.{n}"); match v.as_str().and_then(|s| s.strip_prefix("\u{1}json:")) { Some(j) => flat(&mut self.o, &k, &serde_json::from_str(j).unwrap()), None => { let v = self.val(v); self.put(k, v); } } }
    }
    fn keys(&mut self, k: &str, v: &[Keyframe]) {
        let a: Vec<f32> = v.iter().flat_map(|k| [k.frame, k.value, k.handle_left[0], k.handle_left[1], k.handle_right[0], k.handle_right[1]]).collect(); self.raw(format!("{k}.keys"), &a);
        self.put(format!("{k}.kinds"), J::Array(v.iter().flat_map(|k| [&k.interpolation, &k.easing, &k.handle_left_type, &k.handle_right_type]).map(|s| json!(s)).collect()));
    }
    fn fmods(&mut self, k: &str, f: &FCurve) {
        let mut l = f.modifiers.clone(); if f.cycles { l.insert(0, FModifier { kind: "CYCLES".into(), props: PropBag::new("types/FModifier_CYCLES"), ..Default::default() }); }
        self.put(format!("{k}.mods"), J::Array(l.iter().flat_map(|m| [json!(m.kind), json!(m.mute)]).collect()));
        for (i, m) in l.iter().enumerate() { let mut b = m.props.clone(); b.set_raw("mute", m.mute); self.props(&format!("{k}.mod{i}"), &b); if m.kind == "ENVELOPE" { self.put(format!("{k}.mod{i}.points"), floats(m.points.iter().flatten().copied())); } }
    }
    fn nested(&mut self, k: &str, m: &BTreeMap<String, PropBag>) { for (n, b) in m { self.props(&format!("{k}.nested.{n}"), b); } }
    fn anim(&mut self, k: &str, a: &AnimData) {
        self.put(format!("{k}.nla"), J::Array(a.nla.iter().flat_map(|t| [json!(t.name), json!(t.mute), json!(t.solo), json!(t.strips.len())]).collect())); self.put(format!("{k}.blend"), json!([a.blend, a.hold, a.influence as f64, a.use_nla]));
        for (i, t) in a.nla.iter().enumerate() { for (j, s) in t.strips.iter().enumerate() {
            let k = format!("{k}.nla{i}.{j}"); let n = s.action.map_or(J::Null, |a| self.name(DataRef::Action(a))); self.put(&k, json!([s.name, s.kind, n, s.slot, s.frame_start as f64, s.frame_end as f64, s.action_start as f64, s.action_end as f64, s.mute])); self.props(&k, &s.props);
        } }
        let n = a.action.map_or(J::Null, |a| self.name(DataRef::Action(a))); self.put(format!("{k}.action"), n); self.put(format!("{k}.slot"), json!(a.action_slot));
        for (i, d) in a.drivers.iter().enumerate() {
            let k = format!("{k}.driver{i}"); self.put(format!("{k}.extrapolation"), json!(d.extrapolation)); for (n, v) in [("path", json!(d.data_path)), ("index", json!(d.array_index)), ("type", json!(d.kind)), ("expression", json!(d.expression)), ("mute", json!(d.mute)), ("polynomial", floats(d.polynomial.iter().copied()))] { self.put(format!("{k}.{n}"), v); } self.keys(&k, &d.keys);
            for (j, v) in d.vars.iter().enumerate() { self.put(format!("{k}.var{j}"), json!([v.name, v.kind])); for (t, x) in v.targets.iter().enumerate() { let id = x.id.map_or(J::Null, |r| self.name(r)); self.put(format!("{k}.var{j}.{t}"), json!([id, x.data_path, x.bone, x.transform_type, x.transform_space, x.rotation_mode])); } }
        }
    }
    fn cons(&mut self, k: &str, c: &[Constraint]) {
        self.put(format!("{k}.constraints"), J::Array(c.iter().flat_map(|c| [json!(c.name), json!(c.kind)]).collect()));
        for (i, c) in c.iter().enumerate() { let q = format!("{k}.constraint{i}"); self.props(&q, &c.props); let t = c.targets.iter().flat_map(|t| [t.object.map_or(J::Null, |o| self.name(DataRef::Object(o))), json!(t.bone), json!(t.weight as f64)]).collect(); self.put(format!("{q}.targets"), J::Array(t)); }
    }
    fn tree(&mut self, k: &str, t: &NodeTree) {
        self.put(format!("{k}.nodes"), json!(t.nodes.keys().collect::<Vec<_>>())); self.put(format!("{k}.active"), json!(t.active));
        let mut l: Vec<String> = t.links.iter().map(|l| format!("{}|{}|{}|{}", l.from_node, l.from_socket, l.to_node, l.to_socket)).collect(); l.sort(); self.put(format!("{k}.links"), json!(l));
        for (n, x) in &t.nodes {
            let k = format!("{k}[{n}]"); self.put(&k, json!([x.idname, x.label, x.mute])); self.put(format!("{k}.location"), floats(x.location)); self.props(&k, &x.props); let g = x.group.map_or(J::Null, |g| self.name(DataRef::NodeGroup(g))); self.put(format!("{k}.group"), g);
            for (a, b) in [("color_ramp", "ramp"), ("mapping", "curves")] { if let Some(v @ (PropValue::Ramp(_) | PropValue::Curves(_))) = x.props.values.get(a) { let v = self.val(v); self.put(format!("{k}.{b}"), v); } }
            for (side, s) in [("in", &x.inputs), ("out", &x.outputs)] { self.put(format!("{k}.{side}"), J::Array(s.iter().flat_map(|s| [json!(s.identifier), json!(s.name), json!(s.kind), json!(s.hide_value)]).collect())); for (i, s) in s.iter().enumerate() { let v = self.val(&s.default); self.put(format!("{k}.{side}{i}"), v); } }
        }
    }
    fn trs(t: &Trs, scale: Vec3) -> J { floats([t.location.to_array().to_vec(), t.euler.to_array().to_vec(), vec![t.quat.w, t.quat.x, t.quat.y, t.quat.z], t.axis_angle.to_vec(), scale.to_array().to_vec()].concat()) }
    fn mode(m: RotationMode) -> J { json!(match m { RotationMode::Quaternion => "QUATERNION", RotationMode::AxisAngle => "AXIS_ANGLE", RotationMode::Xyz => "XYZ", RotationMode::Xzy => "XZY", RotationMode::Yxz => "YXZ", RotationMode::Yzx => "YZX", RotationMode::Zxy => "ZXY", RotationMode::Zyx => "ZYX" }) }
    fn mesh(&mut self, m: &Mesh) {
        let k = format!("mesh/{}", m.name); self.put(&k, json!([m.verts_len(), m.edges_len(), m.faces_len(), m.corners_len()])); let ms = m.materials.iter().map(|x| self.mat(*x)).collect(); self.put(format!("{k}.materials"), J::Array(ms));
        self.raw(format!("{k}.position"), &m.positions); self.raw(format!("{k}.edges"), &m.edges); self.raw(format!("{k}.corner_vert"), &m.corner_vert); self.raw(format!("{k}.corner_edge"), &m.corner_edge); self.raw(format!("{k}.offsets"), &m.face_offsets[..m.faces_len()]); self.raw(format!("{k}.corner_normals"), &m.corner_normals());
        self.put(format!("{k}.has_custom"), json!(m.attributes.contains_key("custom_normal"))); self.put(format!("{k}.uv"), json!(m.uv_maps)); self.put(format!("{k}.uv_active"), json!([m.active_uv, m.active_render_uv])); let mut names = vec![];
        for (n, a) in &m.attributes {
            if n == "custom_normal" { continue; } names.push(format!("{n}|{}", match a.domain { Domain::Point => "POINT", Domain::Edge => "EDGE", Domain::Face => "FACE", Domain::Corner => "CORNER" })); let q = format!("{k}.attr.{n}");
            match &a.data { AttrData::Bool(v) => self.raw(q, &v.iter().map(|b| *b as u8).collect::<Vec<_>>()), AttrData::Int(v) => self.raw(q, v), AttrData::Float(v) => self.raw(q, v), AttrData::Float2(v) => self.raw(q, v), AttrData::Float3(v) => self.raw(q, v), AttrData::Color(v) | AttrData::Quat(v) => self.raw(q, v), AttrData::ByteColor(v) => self.raw(q, &v.iter().flatten().map(|x| *x as f32 / 255.0).collect::<Vec<_>>()), AttrData::Str(v) => self.put(q, json!(v)) }
        }
        names.sort(); self.put(format!("{k}.attributes"), json!(names)); self.put(format!("{k}.active_color"), json!(m.active_color)); self.put(format!("{k}.groups"), json!(m.vertex_groups));
        let (mut i, mut w) = (vec![], vec![]); for (v, g) in m.weights.iter().enumerate() { for (g, x) in g { i.extend([v as i32, *g as i32]); w.push(*x); } } self.raw(format!("{k}.weight_index"), &i); self.raw(format!("{k}.weight"), &w); self.custom(&k, &m.custom);
        let s = m.shape_keys.as_ref(); self.put(format!("{k}.keys"), s.map_or(J::Null, |s| J::Array(s.keys.iter().flat_map(|b| [json!(b.name), json!(b.value), json!(b.slider_min), json!(b.slider_max), json!(b.mute), json!(b.vertex_group), json!(b.relative_to)]).collect())));
        if let Some(s) = s { self.put(format!("{k}.keys.relative"), json!([s.relative, s.eval_time])); self.anim(&format!("{k}.keys"), &s.anim); for (i, b) in s.keys.iter().enumerate() { self.raw(format!("{k}.key{i}"), &b.positions); } }
    }
}

pub fn facts(d: &Document) -> Facts {
    let mut c = Ctx { d, o: Facts::default() };
    for (_, o) in d.objects.iter() {
        let k = format!("object/{}", o.name); let r = |x: Option<DataRef>| x.map_or(J::Null, |r| c.name(r)); let parent = r(o.parent.map(DataRef::Object));
        let (ty, data) = match o.data { ObjectData::Empty => ("EMPTY", None), ObjectData::Mesh(i) => ("MESH", Some(DataRef::Mesh(i))), ObjectData::Curve(i) => (match d.curves.get(i).map(|c| c.kind.as_str()) { Some("FONT") => "FONT", Some("HAIR") => "CURVES", Some("SURFACE") => "SURFACE", _ => "CURVE" }, Some(DataRef::Curve(i))), ObjectData::Light(i) => ("LIGHT", Some(DataRef::Light(i))), ObjectData::Camera(i) => ("CAMERA", Some(DataRef::Camera(i))), ObjectData::Armature(i) => ("ARMATURE", Some(DataRef::Armature(i))), ObjectData::Block(i) => (match d.blocks.get(i).map(|b| b.kind.as_str()) { Some("Lattice") => "LATTICE", Some("MetaBall") => "META", Some("Volume") => "VOLUME", _ => "POINTCLOUD" }, Some(DataRef::Block(i))) };
        let kind = o.parent.map(|_| if o.parent_bone.is_some() { "BONE" } else if o.modifiers.first().is_some_and(|m| m.name == "Armature (parent)") { "ARMATURE" } else { "OBJECT" }); let data = r(data);
        c.put(&k, json!([ty, data, parent, kind, o.parent_bone.clone().unwrap_or_default()])); c.put(format!("{k}.inverse"), floats(o.parent_inverse.transpose().to_cols_array())); c.put(format!("{k}.trs"), Ctx::trs(&o.trs, o.trs.scale)); c.put(format!("{k}.rotmode"), Ctx::mode(o.trs.mode));
        let q = &o.delta; c.put(format!("{k}.delta"), floats([q.location.to_array().to_vec(), q.euler.to_array().to_vec(), vec![q.quat.w, q.quat.x, q.quat.y, q.quat.z], q.scale.to_array().to_vec()].concat()));
        c.props(&k, &o.props); let ms: Vec<_> = o.modifiers.iter().filter(|m| m.name != "Armature (parent)").collect(); c.put(format!("{k}.modifiers"), J::Array(ms.iter().flat_map(|m| [json!(m.name), json!(m.kind)]).collect()));
        for (i, m) in ms.iter().enumerate() {
            let q = format!("{k}.modifier{i}"); c.props(&q, &m.props); c.nested(&q, &m.nested); let g = m.node_group; c.put(format!("{q}.node_group"), g.map_or(J::Null, |g| c.name(DataRef::NodeGroup(g))));
            if let Some(g) = g.and_then(|g| d.node_groups.get(g)) { for s in &g.inputs { let v = c.val(m.props.values.get(&s.identifier).unwrap_or(&s.default)); c.put(format!("{q}.input.{}", s.identifier), v); } }
        }
        c.cons(&k, &o.constraints); c.custom(&k, &o.custom); c.anim(&k, &o.anim); c.nested(&k, &o.nested);
        let l = o.nested.get("light_linking"); let l = ["receiver_collection", "blocker_collection"].map(|n| l.and_then(|b| b.values.get(n)).map_or(J::Null, |v| c.val(v))); c.put(format!("{k}.light_linking"), json!(l));
        let l = o.particles.iter().flat_map(|p| [json!(p.name), p.settings.map_or(J::Null, |b| json!(d.blocks.get(b).unwrap().name))]).collect(); c.put(format!("{k}.particles"), J::Array(l)); for (i, p) in o.particles.iter().enumerate() { c.props(&format!("{k}.ps{i}"), &p.props); }
        let slots: Vec<Option<Id<Material>>> = match o.data { ObjectData::Mesh(i) => d.meshes.get(i).map(|m| m.materials.clone()), ObjectData::Curve(i) => d.curves.get(i).map(|m| m.materials.clone()), ObjectData::Block(i) => d.blocks.get(i).map(|m| m.materials.clone()), _ => None }.unwrap_or_default();
        let s = slots.iter().enumerate().flat_map(|(i, m)| match o.material_overrides.get(&(i as u32)) { Some(x) => [json!("OBJECT"), c.mat(*x)], None => [json!("DATA"), c.mat(*m)] }).collect(); c.put(format!("{k}.slots"), J::Array(s));
        for (n, b) in &o.pose { let q = format!("{k}/bone/{n}"); c.put(format!("{q}.trs"), Ctx::trs(&b.trs, b.trs.scale)); c.put(format!("{q}.rotmode"), Ctx::mode(b.trs.mode)); c.props(&q, &b.props); c.cons(&q, &b.constraints); c.custom(&q, &b.custom); }
    }
    for (_, m) in d.meshes.iter() { c.mesh(m); }
    macro_rules! shaded { ($p:ident, $n:literal) => { for (_, m) in d.$p.iter() { let k = format!("{}/{}", $n, m.name); c.props(&k, &m.props); c.tree(&k, &m.tree); c.custom(&k, &m.custom); c.anim(&k, &m.anim); } } }
    shaded!(materials, "material"); shaded!(worlds, "world"); shaded!(lights, "light");
    for (_, l) in d.lights.iter() { c.put(format!("light/{}", l.name), json!(l.kind)); }
    for (_, m) in d.cameras.iter() { let k = format!("camera/{}", m.name); c.props(&k, &m.props); c.props(&format!("{k}.dof"), &m.dof); c.custom(&k, &m.custom); c.anim(&k, &m.anim); }
    for (_, g) in d.node_groups.iter() {
        let k = format!("group/{}", g.name); c.put(&k, json!(g.kind)); c.tree(&k, &g.tree); c.custom(&k, &g.custom); c.anim(&k, &g.anim);
        for (side, s) in [("INPUT", &g.inputs), ("OUTPUT", &g.outputs)] { c.put(format!("{k}.{side}"), J::Array(s.iter().flat_map(|s| [json!(s.identifier), json!(s.name)]).collect())); for (i, s) in s.iter().enumerate() { let v = c.val(&s.default); c.put(format!("{k}.{side}{i}"), v); } }
    }
    for (_, i) in d.images.iter() { let k = format!("image/{}", i.name); c.put(&k, json!([i.source, i.filepath, i.colorspace, i.alpha_mode, i.packed.as_ref().map_or(0, |p| p.len())])); c.put(format!("{k}.size"), json!([i.width, i.height])); c.custom(&k, &i.custom); }
    for (_, a) in d.armatures.iter() {
        let k = format!("armature/{}", a.name); c.props(&k, &a.props); c.custom(&k, &a.custom); c.anim(&k, &a.anim);
        for b in &a.bones { let q = format!("{k}/{}", b.name); c.put(&q, json!([b.parent, b.use_connect])); c.put(format!("{q}.rest"), floats([b.head.to_array().to_vec(), b.tail.to_array().to_vec(), vec![b.roll]].concat())); c.props(&q, &b.props); c.custom(&q, &b.custom); c.put(format!("{q}.handles"), json!(["start", "end"].map(|k| b.props.values.get(&format!("bbone_custom_handle_{k}")).and_then(|v| v.as_str()).filter(|n| !n.is_empty())))); let mut l = b.collections.clone(); l.sort(); c.put(format!("{q}.collections"), json!(l)); }
    }
    for (_, a) in d.actions.iter() { let k = format!("action/{}", a.name); c.put(format!("{k}.range"), a.frame_range.map_or(J::Null, floats)); c.put(format!("{k}.count"), json!(a.curves.len())); c.custom(&k, &a.custom); for (i, f) in a.curves.iter().enumerate() { let q = format!("{k}.{i}"); c.put(&q, json!([f.slot, f.data_path, f.array_index, f.group, f.extrapolation, f.mute, f.auto_smoothing])); c.keys(&q, &f.keys); c.fmods(&q, f); } }
    for (_, v) in d.curves.iter() {
        if v.kind == "HAIR" {
            let k = format!("hair/{}", v.name); let p: Vec<&SplinePoint> = v.splines.iter().flat_map(|s| &s.points).collect(); let mut l = vec![json!(v.splines.len()), json!(p.len()), v.props.get("surface").map_or(J::Null, |x| c.val(x)), json!(v.props.str("surface_uv_map"))]; l.extend(v.materials.iter().map(|m| c.mat(*m))); c.put(&k, J::Array(l));
            c.raw(format!("{k}.position"), &p.iter().map(|p| p.co).collect::<Vec<_>>()); c.raw(format!("{k}.radius"), &p.iter().map(|p| p.radius).collect::<Vec<_>>()); c.raw(format!("{k}.lengths"), &v.splines.iter().map(|s| s.points.len() as i32).collect::<Vec<_>>()); continue;
        }
        let k = format!("curve/{}", v.name); let mut l = vec![json!(v.kind), v.bevel_object.map_or(J::Null, |o| c.name(DataRef::Object(o)))]; l.extend(v.materials.iter().map(|m| c.mat(*m))); c.props(&k, &v.props); c.put(&k, J::Array(l)); c.custom(&k, &v.custom); c.anim(&k, &v.anim);
        for (i, s) in v.splines.iter().enumerate() {
            c.put(format!("{k}.{i}"), json!([s.kind, s.cyclic, s.order, s.use_endpoint, s.use_bezier, s.resolution, s.smooth, s.material_index]));
            c.put(format!("{k}.{i}.points"), J::Array(s.points.iter().flat_map(|p| if s.kind == "BEZIER" { let mut o: Vec<J> = [p.co, p.handle_left, p.handle_right].iter().flat_map(|v| v.to_array()).map(|x| json!(x as f64)).collect(); o.extend([json!(p.handle_left_type), json!(p.handle_right_type), json!(p.radius as f64), json!(p.tilt as f64)]); o } else { [p.co.x, p.co.y, p.co.z, p.w, p.radius, p.tilt].iter().map(|x| json!(*x as f64)).collect() }).collect()));
        }
    }
    for (_, x) in d.collections.iter().filter(|x| !d.other_scenes.iter().any(|s| s.root == x.0)) { let k = format!("collection/{}", x.name); let mut l: Vec<J> = x.objects.iter().map(|o| c.name(DataRef::Object(*o))).collect(); l.push(json!("|")); l.extend(x.children.iter().map(|o| c.name(DataRef::Collection(*o)))); l.extend([json!("|"), json!(x.hide_render), json!(x.hide_viewport)]); c.put(&k, J::Array(l)); c.custom(&k, &x.custom); }
    for (_, b) in d.blocks.iter() {
        let (n, t) = match b.kind.as_str() { "Lattice" => ("lattice", "Lattice"), "MetaBall" => ("metaball", "MetaBall"), "Volume" => ("volume", "Volume"), "PointCloud" => ("points", "PointCloud"), "ParticleSettings" => ("particles", "ParticleSettings"), _ => ("texture", "") };
        let k = format!("{n}/{}", b.name); if !t.is_empty() { assert_eq!(b.props.schema, format!("types/{t}")); } c.props(&k, &b.props); c.custom(&k, &b.custom); c.anim(&k, &b.anim);
        for (n, t) in [("render", "types/VolumeRender"), ("display", "types/VolumeDisplay"), ("effector_weights", "types/EffectorWeights"), ("force_field_1", "types/FieldSettings"), ("force_field_2", "types/FieldSettings")] {
            if !matches!(b.kind.as_str(), "Volume" | "ParticleSettings") { continue; } let mut q = PropBag::new(t); for (x, v) in &b.props.values { if let Some(x) = x.strip_prefix(n).and_then(|x| x.strip_prefix('.')) { q.set_raw(x, v.clone()); } } c.props(&format!("{k}.{n}"), &q);
        }
        match &b.data {
            BlockData::Lattice(l) => {
                c.raw(format!("{k}.points"), &l.points); c.raw(format!("{k}.rest"), &l.rest); let mut w = vec![]; for i in 0..l.points.len() { for (g, v) in l.weights.values().enumerate() { if v[i] != 0.0 { w.extend([json!(i), json!(g), json!(v[i] as f64)]); } } } c.put(format!("{k}.weights"), J::Array(w));
                for (i, x) in l.shape_keys.iter().flat_map(|s| &s.keys).enumerate() { c.put(format!("{k}.key{i}"), json!([x.name, x.value as f64])); c.raw(format!("{k}.key{i}.co"), &x.positions); }
            }
            BlockData::Meta(l) => { let m = b.materials.iter().map(|m| c.mat(*m)).collect(); c.put(format!("{k}.materials"), J::Array(m)); c.put(format!("{k}.elements"), J::Array(l.iter().flat_map(|e| { let mut o = vec![json!(e.kind)]; o.extend([e.co.x, e.co.y, e.co.z, e.rotation.w, e.rotation.x, e.rotation.y, e.rotation.z, e.radius, e.size.x, e.size.y, e.size.z, e.stiffness].map(|x| json!(x as f64))); o.extend([json!(e.negative), json!(e.hide)]); o }).collect())); }
            BlockData::Points(m) => { c.raw(format!("{k}.position"), &m.positions); if let Some(AttrData::Float(r)) = m.attributes.get("radius").map(|a| &a.data) { c.raw(format!("{k}.radius"), r); } }
            BlockData::Tree(_) => if let Some(v) = b.props.values.get("color_ramp") { let v = c.val(v); c.put(format!("{k}.color_ramp"), v); }, _ => {}
        }
    }
    if let Some(s) = d.scene.custom.get("_xen:state").and_then(|s| s.as_str()) { let j: J = serde_json::from_str(s).unwrap(); for (n, t) in j["texts"].as_object().unwrap() { c.put(format!("text/{n}"), json!([t["text"], t["module"]])); } }
    for (_, x) in d.curves.iter().filter(|x| x.1.kind == "SURFACE") { for (i, s) in x.splines.iter().enumerate() {
        let v = s.across.as_ref().unwrap(); c.put(format!("surface/{}.{i}", x.name), json!([s.kind, s.points.len() / v.count as usize, v.count, s.cyclic, v.cyclic, s.order, v.order, s.use_endpoint, v.use_endpoint, s.use_bezier, v.use_bezier, s.resolution, v.resolution, s.smooth, s.material_index]));
        c.put(format!("surface/{}.{i}.points", x.name), J::Array(s.points.iter().flat_map(|p| [json!(p.co.x as f64), json!(p.co.y as f64), json!(p.co.z as f64), json!(p.w as f64), json!(p.radius as f64), json!(p.tilt as f64), json!(p.flags)]).collect()));
    } }
    let text = |c: &CustomProps, k: &str| c.get(k).and_then(|v| v.as_str()).unwrap_or("").to_string();
    for (_, a) in d.actions.iter() {
        let mut slots: Vec<String> = text(&a.custom, "_xen:slots").split('\n').chain(a.curves.iter().map(|c| c.slot.as_str())).filter(|s| !s.is_empty()).map(String::from).collect(); slots.sort(); slots.dedup(); let marks: Vec<J> = serde_json::from_str(&text(&a.custom, "_xen:markers")).unwrap_or_default(); let mut l = vec![json!(a.custom.contains_key("_xen:cyclic")), json!(slots), json!((!a.curves.is_empty() || a.custom.contains_key("_xen:layer")) as i32)]; l.extend(marks.iter().flat_map(|m| [m[0].clone(), m[1].clone(), m[2].clone()])); c.put(format!("more/{}", a.name), J::Array(l));
        for (i, f) in a.curves.iter().enumerate() {
            let on = |k: &str| json!(f.ui.get(k).is_some_and(|v| v.as_bool() == Some(true))); let mut l = vec![on("select"), on("lock"), on("hide"), json!(f.ui.get("color_mode").and_then(|v| v.as_str()).unwrap_or("AUTO_RAINBOW"))]; if l[3] == "CUSTOM" { l.extend(f.ui["color"].as_floats().unwrap().iter().map(|x| json!(x))); } c.put(format!("more/{}.{i}", a.name), J::Array(l));
            c.put(format!("more/{}.{i}.keys", a.name), J::Array(f.keys.iter().flat_map(|k| [json!(["KEYFRAME", "BREAKDOWN", "MOVING_HOLD", "EXTREME", "JITTER", "GENERATED"][k.more.kind as usize]), json!(k.more.back as f64), json!(k.more.amplitude as f64), json!(k.more.period as f64), json!(k.more.select)]).collect()));
        }
    }
    for (_, o) in d.objects.iter() {
        let mut l = vec![]; for x in &o.anim.drivers { l.push(json!(x.use_self)); if !x.polynomial.is_empty() { l.push(json!("GENERATOR")); } l.extend(x.modifiers.iter().map(|m| json!(m.kind))); } c.put(format!("more/object {}.drivers", o.name), J::Array(l));
        c.put(format!("more/object {}.tracks", o.name), J::Array(o.anim.nla.iter().flat_map(|t| ["select", "lock"].map(|k| json!(t.ui.contains_key(k)))).collect()));
    }
    for (_, a) in d.armatures.iter() {
        fn walk(l: &[J], up: &str, o: &mut Vec<(String, String, bool, bool)>) { for c in l { let n = c["n"].as_str().unwrap(); o.push((n.into(), up.into(), c["v"] == true, c["s"] == true)); walk(c["k"].as_array().unwrap(), n, o); } }
        let mut o = vec![]; match serde_json::from_str::<Vec<J>>(&text(&a.custom, "_xen:collections")) { Ok(t) => walk(&t, "", &mut o), Err(_) => { o = a.bones.iter().flat_map(|b| &b.collections).map(|n| (n.clone(), String::new(), true, false)).collect(); } } o.sort(); o.dedup(); c.flat(format!("more/armature {}", a.name), json!(o));
    }
    for s in std::iter::once(&d.scene).chain(&d.other_scenes) {
        let k = format!("scenes/{}", s.name); let mut seen: Vec<String> = vec![]; let mut todo = vec![s.root]; while let Some(i) = todo.pop() { let x = d.collections.get(i).unwrap(); seen.extend(x.objects.iter().map(|o| d.objects.get(*o).unwrap().name.clone())); todo.extend(&x.children); } seen.sort(); seen.dedup();
        let l = json!([s.frame.floor(), s.camera.map_or(J::Null, |o| c.name(DataRef::Object(o))), s.world.map_or(J::Null, |o| c.name(DataRef::World(o))), s.get("RenderSettings").i32("resolution_x"), s.get("CyclesRenderSettings").i32("samples"), seen, s.anim.action.map_or(0, |a| d.actions.get(a).unwrap().curves.len())]); c.flat(&k, l);
        let mut m: Vec<J> = s.markers.iter().map(|m| json!([m.frame, m.name, m.select, m.camera.map_or("".into(), |o| c.name(DataRef::Object(o)))])).collect(); m.sort_by_key(|m| m[0].as_i64()); c.flat(format!("{k}.markers"), J::Array(m));
        let j: J = serde_json::from_str(&text(&s.custom, "_xen:layers")).unwrap_or_else(|_| json!({ "active": "ViewLayer", "layers": [{ "name": "ViewLayer", "use": true }] }));
        for l in j["layers"].as_array().unwrap() {
            let n = l["name"].as_str().unwrap(); let q = format!("{k}/{n}"); let none = PropBag::new("types/ViewLayer"); let part = |p: &str| if j["active"] == n { s.settings.get(p) } else { s.nested.get(&format!("{p}@{n}")) }; let v = part("ViewLayer").unwrap_or(&none); let y = part("CyclesRenderLayerSettings").unwrap_or(&none);
            let list = |k: &str| v.values.get(k).and_then(|v| v.as_str()).map_or(json!([]), |s| serde_json::from_str(s).unwrap()); let on = |k: &str, d: bool| y.values.get(k).and_then(|v| v.as_bool()).unwrap_or(d); let mut g = list("_xen:lightgroups"); for x in g.as_array_mut().unwrap() { *x = x[0].clone(); }
            let f = json!([l["use"], on("use_denoising", true), on("pass_debug_sample_count", false), list("_xen:aovs"), g]); c.flat(&q, f); c.props(&q, v);
        }
    }
    for (_, x) in d.collections.iter().filter(|x| !d.other_scenes.iter().any(|s| s.root == x.0)) { c.put(format!("collection/{}.offset", x.name), floats(x.instance_offset.to_array())); }
    let g = d.scene.compositor.map_or(J::Null, |g| c.name(DataRef::NodeGroup(g))); c.put("scene.compositor", g); c.anim("scene", &d.scene.anim); c.nested("scene", &d.scene.nested);
    let s = &d.scene; let l = json!([s.name, s.frame, s.camera.map_or(J::Null, |o| c.name(DataRef::Object(o))), s.world.map_or(J::Null, |o| c.name(DataRef::World(o)))]); c.put("scene", l); c.custom("scene", &s.custom); for (k, b) in &s.settings { c.props(&format!("scene.{k}"), b); }
    c.o
}

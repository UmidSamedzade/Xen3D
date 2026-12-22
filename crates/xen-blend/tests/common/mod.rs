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
            DataRef::World(i) => d.worlds.get(i).map(|x| &x.name), DataRef::Armature(i) => d.armatures.get(i).map(|x| &x.name), DataRef::Action(i) => d.actions.get(i).map(|x| &x.name), DataRef::Curve(i) => d.curves.get(i).map(|x| &x.name), DataRef::Collection(i) => d.collections.get(i).map(|x| &x.name), DataRef::NodeGroup(i) => d.node_groups.get(i).map(|x| &x.name) };
        json!(s.expect("a reference to nothing"))
    }
    fn mat(&self, m: Option<Id<Material>>) -> J { m.map_or(J::Null, |m| self.name(DataRef::Material(m))) }
    fn val(&self, v: &PropValue) -> J {
        match v { PropValue::None => J::Null, PropValue::Bool(b) => json!(b), PropValue::Int(i) => json!(i), PropValue::Float(f) => json!(f), PropValue::Str(s) => json!(s), PropValue::Floats(f) => json!(f), PropValue::Strs(s) => { let mut s = s.clone(); s.sort(); json!(s) } PropValue::Ref(r) => self.name(*r),
            PropValue::Ramp(r) => { let mut o = vec![json!(r.interpolation), json!(r.color_mode), json!(r.hue_interpolation)]; for s in &r.stops { o.push(json!(s.position as f64)); o.extend(s.color.iter().map(|x| json!(*x as f64))); } J::Array(o) }
            PropValue::Curves(c) => { let mut o = vec![json!(c.use_clip), json!(c.extend), json!(c.clip_min[0]), json!(c.clip_min[1]), json!(c.clip_max[0]), json!(c.clip_max[1])]; for p in c.curves.iter().flatten() { o.extend([json!(p.x as f64), json!(p.y as f64), json!(p.handle)]); } J::Array(o) } }
    }
    fn put(&mut self, k: impl Into<String>, v: J) { self.o.facts.insert(k.into(), v); }
    fn raw<T: bytemuck::NoUninit>(&mut self, k: String, v: &[T]) { self.o.arrays.insert(k, bytemuck::cast_slice(v).to_vec()); }
    fn props(&mut self, k: &str, b: &PropBag) {
        if let Some(t) = schema::type_def(&b.schema) { for n in t.props.keys().filter(|n| *n != "name") { let v = b.get(n).map_or(J::Null, |v| self.val(v)); self.put(format!("{k}.{n}"), v); } }
        for (n, v) in b.values.iter().filter(|x| x.0 != "name") { let v = self.val(v); self.put(format!("{k}.{n}"), v); }
    }
    fn custom(&mut self, k: &str, c: &CustomProps) { for (n, v) in c { let v = self.val(v); self.put(format!("{k}.custom.{n}"), v); } }
    fn keys(&mut self, k: &str, v: &[Keyframe]) {
        let a: Vec<f32> = v.iter().flat_map(|k| [k.frame, k.value, k.handle_left[0], k.handle_left[1], k.handle_right[0], k.handle_right[1]]).collect(); self.raw(format!("{k}.keys"), &a);
        self.put(format!("{k}.kinds"), J::Array(v.iter().flat_map(|k| [&k.interpolation, &k.easing, &k.handle_left_type, &k.handle_right_type]).map(|s| json!(s)).collect()));
    }
    fn anim(&mut self, k: &str, a: &AnimData) {
        let n = a.action.map_or(J::Null, |a| self.name(DataRef::Action(a))); self.put(format!("{k}.action"), n); self.put(format!("{k}.slot"), json!(a.action_slot));
        for (i, d) in a.drivers.iter().enumerate() {
            let k = format!("{k}.driver{i}"); for (n, v) in [("path", json!(d.data_path)), ("index", json!(d.array_index)), ("type", json!(d.kind)), ("expression", json!(d.expression)), ("mute", json!(d.mute)), ("polynomial", floats(d.polynomial.iter().copied()))] { self.put(format!("{k}.{n}"), v); } self.keys(&k, &d.keys);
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
        self.raw(format!("{k}.position"), &m.positions); self.raw(format!("{k}.edges"), &m.edges); self.raw(format!("{k}.corner_vert"), &m.corner_vert); self.raw(format!("{k}.corner_edge"), &m.corner_edge); self.raw(format!("{k}.offsets"), &m.face_offsets[..m.faces_len()]); let mut n = xen_blend::normals::automatic(m); if let Some(c) = m.vec3s("custom_normal", Domain::Corner) { for (a, b) in n.iter_mut().zip(c) { if *b != Vec3::ZERO { *a = *b; } } } self.raw(format!("{k}.corner_normals"), &n);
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
        let (ty, data) = match o.data { ObjectData::Empty => ("EMPTY", None), ObjectData::Mesh(i) => ("MESH", Some(DataRef::Mesh(i))), ObjectData::Curve(i) => (match d.curves.get(i).map(|c| c.kind.as_str()) { Some("FONT") => "FONT", Some("HAIR") => "CURVES", _ => "CURVE" }, Some(DataRef::Curve(i))), ObjectData::Light(i) => ("LIGHT", Some(DataRef::Light(i))), ObjectData::Camera(i) => ("CAMERA", Some(DataRef::Camera(i))), ObjectData::Armature(i) => ("ARMATURE", Some(DataRef::Armature(i))) };
        let kind = o.parent.map(|_| if o.parent_bone.is_some() { "BONE" } else if o.modifiers.first().is_some_and(|m| m.name == "Armature (parent)") { "ARMATURE" } else { "OBJECT" }); let data = r(data);
        c.put(&k, json!([ty, data, parent, kind, o.parent_bone.clone().unwrap_or_default()])); c.put(format!("{k}.inverse"), floats(o.parent_inverse.transpose().to_cols_array())); c.put(format!("{k}.trs"), Ctx::trs(&o.trs, o.trs.scale)); c.put(format!("{k}.rotmode"), Ctx::mode(o.trs.mode));
        let q = &o.delta; c.put(format!("{k}.delta"), floats([q.location.to_array().to_vec(), q.euler.to_array().to_vec(), vec![q.quat.w, q.quat.x, q.quat.y, q.quat.z], q.scale.to_array().to_vec()].concat()));
        c.props(&k, &o.props); let ms: Vec<_> = o.modifiers.iter().filter(|m| m.name != "Armature (parent)").collect(); c.put(format!("{k}.modifiers"), J::Array(ms.iter().flat_map(|m| [json!(m.name), json!(m.kind)]).collect()));
        for (i, m) in ms.iter().enumerate() {
            let q = format!("{k}.modifier{i}"); c.props(&q, &m.props); let g = m.node_group; c.put(format!("{q}.node_group"), g.map_or(J::Null, |g| c.name(DataRef::NodeGroup(g))));
            if let Some(g) = g.and_then(|g| d.node_groups.get(g)) { for s in &g.inputs { let v = c.val(m.props.values.get(&s.identifier).unwrap_or(&s.default)); c.put(format!("{q}.input.{}", s.identifier), v); } }
        }
        c.cons(&k, &o.constraints); c.custom(&k, &o.custom); c.anim(&k, &o.anim);
        let slots: Vec<Option<Id<Material>>> = match o.data { ObjectData::Mesh(i) => d.meshes.get(i).map(|m| m.materials.clone()), ObjectData::Curve(i) => d.curves.get(i).map(|m| m.materials.clone()), _ => None }.unwrap_or_default();
        let s = slots.iter().enumerate().flat_map(|(i, m)| match o.material_overrides.get(&(i as u32)) { Some(x) => [json!("OBJECT"), c.mat(*x)], None => [json!("DATA"), c.mat(*m)] }).collect(); c.put(format!("{k}.slots"), J::Array(s));
        for (n, b) in &o.pose { let q = format!("{k}/bone/{n}"); c.put(format!("{q}.trs"), Ctx::trs(&b.trs, b.trs.scale)); c.put(format!("{q}.rotmode"), Ctx::mode(b.trs.mode)); c.props(&q, &b.props); c.cons(&q, &b.constraints); c.custom(&q, &b.custom); }
    }
    for (_, m) in d.meshes.iter() { c.mesh(m); }
    macro_rules! shaded { ($p:ident, $n:literal) => { for (_, m) in d.$p.iter() { let k = format!("{}/{}", $n, m.name); c.props(&k, &m.props); c.tree(&k, &m.tree); c.custom(&k, &m.custom); c.anim(&k, &m.anim); } } }
    shaded!(materials, "material"); shaded!(worlds, "world"); shaded!(lights, "light");
    for (_, l) in d.lights.iter() { c.put(format!("light/{}", l.name), json!(l.kind)); }
    for (_, m) in d.cameras.iter() { let k = format!("camera/{}", m.name); c.props(&k, &m.props); c.props(&format!("{k}.dof"), &m.dof); c.custom(&k, &m.custom); c.anim(&k, &m.anim); }
    for (_, g) in d.node_groups.iter() {
        let k = format!("group/{}", g.name); c.put(&k, json!(g.kind)); c.tree(&k, &g.tree); c.custom(&k, &g.custom);
        for (side, s) in [("INPUT", &g.inputs), ("OUTPUT", &g.outputs)] { c.put(format!("{k}.{side}"), J::Array(s.iter().flat_map(|s| [json!(s.identifier), json!(s.name)]).collect())); for (i, s) in s.iter().enumerate() { let v = c.val(&s.default); c.put(format!("{k}.{side}{i}"), v); } }
    }
    for (_, i) in d.images.iter() { let k = format!("image/{}", i.name); c.put(&k, json!([i.source, i.filepath, i.colorspace, i.alpha_mode, i.packed.as_ref().map_or(0, |p| p.len())])); c.put(format!("{k}.size"), json!([i.width, i.height])); c.custom(&k, &i.custom); }
    for (_, a) in d.armatures.iter() {
        let k = format!("armature/{}", a.name); c.props(&k, &a.props); c.custom(&k, &a.custom); c.anim(&k, &a.anim);
        for b in &a.bones { let q = format!("{k}/{}", b.name); c.put(&q, json!([b.parent, b.use_connect])); c.put(format!("{q}.rest"), floats([b.head.to_array().to_vec(), b.tail.to_array().to_vec(), vec![b.roll]].concat())); c.props(&q, &b.props); c.custom(&q, &b.custom); let mut l = b.collections.clone(); l.sort(); c.put(format!("{q}.collections"), json!(l)); }
    }
    for (_, a) in d.actions.iter() { let k = format!("action/{}", a.name); c.put(format!("{k}.range"), a.frame_range.map_or(J::Null, floats)); c.put(format!("{k}.count"), json!(a.curves.len())); c.custom(&k, &a.custom); for (i, f) in a.curves.iter().enumerate() { let q = format!("{k}.{i}"); c.put(&q, json!([f.slot, f.data_path, f.array_index, f.group, f.extrapolation, f.mute])); c.keys(&q, &f.keys); } }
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
    for (_, x) in d.collections.iter() { let k = format!("collection/{}", x.name); let mut l: Vec<J> = x.objects.iter().map(|o| c.name(DataRef::Object(*o))).collect(); l.push(json!("|")); l.extend(x.children.iter().map(|o| c.name(DataRef::Collection(*o)))); l.extend([json!("|"), json!(x.hide_render), json!(x.hide_viewport)]); c.put(&k, J::Array(l)); c.custom(&k, &x.custom); }
    let s = &d.scene; let l = json!([s.name, s.frame, s.camera.map_or(J::Null, |o| c.name(DataRef::Object(o))), s.world.map_or(J::Null, |o| c.name(DataRef::World(o)))]); c.put("scene", l); c.custom("scene", &s.custom); for (k, b) in &s.settings { c.props(&format!("scene.{k}"), b); }
    c.o
}

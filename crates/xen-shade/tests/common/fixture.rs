//! Reads the fixtures the scripts in tests/fixtures made with Blender and builds the same node trees.
#![allow(clippy::chunks_exact_to_as_chunks)]
#![allow(dead_code)]
use serde_json::Value as J;
use xen_core::{glam::{Vec2, Vec3, Vec4}, nodes::NodeTree, value::*, Document};
use xen_shade::*;

pub struct Fixture { pub meta: J, pub data: Vec<f32>, pub points: usize, pub params: Vec<String> }
pub fn load(name: &str) -> Fixture {
    let base = format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR")); let meta: J = serde_json::from_str(&std::fs::read_to_string(format!("{base}.json")).unwrap()).unwrap();
    let data = std::fs::read(format!("{base}.bin")).unwrap().chunks_exact(4).map(|c| f32::from_le_bytes(c.try_into().unwrap())).collect(); let points = meta["points"].as_u64().unwrap() as usize;
    let params = meta["params"].as_array().unwrap().iter().map(|s| s.as_str().unwrap().to_string()).collect(); Fixture { meta, data, points, params }
}
impl Fixture { pub fn param(&self, k: usize, i: usize) -> Vec3 { let at = (k * self.points + i) * 3; Vec3::from_slice(&self.data[at..at + 3]) } pub fn after_params(&self) -> usize { self.params.len() * self.points * 3 } }

/// Answers Attribute nodes named after a parameter; `Hit::seed` is the point.
pub struct Params<'a> { pub f: &'a Fixture, pub program: &'a Program }
impl Host for Params<'_> {
    fn attribute(&self, h: &Hit, i: u32, _: Vec2) -> Vec4 { match &self.program.attributes[i as usize] { AttributeRef::Geometry(n) => match self.f.params.iter().position(|p| p == n) { Some(k) => self.f.param(k, h.seed as usize).extend(1.0), None => Vec4::ZERO }, _ => Vec4::ZERO } }
    fn texture(&self, _: u32, _: Vec2) -> Vec4 { Vec4::ZERO }
    fn object(&self, _: &Hit) -> ObjectInfo { ObjectInfo::default() }
    fn ao(&self, _: &Hit, _: Vec3, _: f32, _: u32, _: bool, _: bool) -> f32 { 1.0 }
    fn bevel(&self, h: &Hit, _: f32, _: u32) -> Vec3 { h.normal }
    fn wireframe(&self, _: &Hit, _: f32, _: bool, _: Vec2) -> bool { false }
}

fn f32s(v: &J) -> Vec<f32> { v.as_array().unwrap().iter().map(|x| x.as_f64().unwrap() as f32).collect() }
/// Sets a node up as the script did: `props`, `ramp`, `curves`, `inputs` (numbers, vectors, or parameter names such as "V" and "W.x").
pub fn node(t: &mut NodeTree, c: &J) -> String {
    let n = t.add(c["node"].as_str().unwrap(), None).unwrap();
    for (k, v) in c["props"].as_object().unwrap() { let p = PropValue::from_json(v); t.nodes[&n].props.set(k, p).unwrap(); }
    if let Some(r) = c.get("ramp") {
        let s = |k: &str, d: &str| r.get(k).and_then(|v| v.as_str()).unwrap_or(d).to_string(); let stops = r["stops"].as_array().unwrap().iter().map(|s| ColorStop { position: s[0].as_f64().unwrap() as f32, color: f32s(&s[1]).try_into().unwrap() }).collect();
        t.nodes[&n].props.set_raw("color_ramp", PropValue::Ramp(ColorRamp { stops, interpolation: s("interpolation", "LINEAR"), color_mode: s("color_mode", "RGB"), hue_interpolation: s("hue_interpolation", "NEAR") }));
    }
    if let Some(r) = c.get("curves") {
        let curves = r["curves"].as_array().unwrap().iter().map(|c| c.as_array().unwrap().iter().map(|p| CurvePoint { x: p[0].as_f64().unwrap() as f32, y: p[1].as_f64().unwrap() as f32, handle: p[2].as_str().unwrap().into() }).collect()).collect();
        t.nodes[&n].props.set_raw("mapping", PropValue::Curves(CurveMap { curves, use_clip: false, clip_min: [0.0; 2], clip_max: [1.0; 2], extend: r["extend"].as_str().unwrap().into() }));
    }
    if let Some(v) = c.get("out_vector") { t.nodes[&n].outputs[0].default = PropValue::from_json(v); }
    for (k, v) in c["inputs"].as_object().unwrap() {
        let i = t.nodes[&n].inputs.iter().position(|s| s.identifier == *k).unwrap_or_else(|| panic!("{n} has no input {k}"));
        match v { J::String(s) => { let (from, out) = param(t, s); t.link(&from, out, &n, i).unwrap(); } _ => { let mut p = PropValue::from_json(v); if let PropValue::Floats(f) = &mut p && t.nodes[&n].inputs[i].kind == "RGBA" { f.resize(4, 1.0); } t.nodes[&n].inputs[i].default = p; } }
    }
    n
}
/// The output that gives a parameter ("V") or one part of it ("V.x").
pub fn param(t: &mut NodeTree, r: &str) -> (String, usize) {
    let (name, part) = r.split_once('.').unwrap_or((r, "")); let a = format!("param {name}"); if !t.nodes.contains_key(&a) { t.add("ShaderNodeAttribute", Some(&a)).unwrap(); t.nodes[&a].props.set("attribute_name", name).unwrap(); }
    if part.is_empty() { return (a, 0); } let s = format!("parts {name}"); if !t.nodes.contains_key(&s) { t.add("ShaderNodeSeparateXYZ", Some(&s)).unwrap(); t.link(&a, 1, &s, 0).unwrap(); } (s, match part { "x" => 0, "y" => 1, _ => 2 })
}
/// A material that shines with one output of one node, or whose surface is `shader`.
pub fn emit(doc: &mut Document, mut t: NodeTree, from: &str, out: usize) -> Program {
    let e = t.add("ShaderNodeEmission", None).unwrap(); let o = t.add("ShaderNodeOutputMaterial", None).unwrap(); t.link(from, out, &e, 0).unwrap(); t.link(&e, 0, &o, 0).unwrap(); surface(doc, t)
}
pub fn surface(doc: &mut Document, t: NodeTree) -> Program { let m = doc.new_material("test"); let x = doc.materials.get_mut(m).unwrap(); x.tree = t; x.use_nodes = true; compile_surface(doc, m).unwrap_or_else(|e| panic!("{e}")) }
pub fn hit(i: usize) -> Hit { Hit { normal: Vec3::Z, ng: Vec3::Z, incoming: Vec3::Z, dpdu: Vec3::X, dpdv: Vec3::Y, flags: flag::CAMERA, seed: i as u32, ..Default::default() } }
/// `node` for descriptions whose inputs may be nodes themselves, with images by name and muting.
pub fn chain(t: &mut NodeTree, c: &J, images: &std::collections::HashMap<String, xen_core::Id<xen_core::doc::Image>>) -> String {
    let mut plain = c.clone(); plain["inputs"].as_object_mut().unwrap().retain(|_, v| !v.is_object()); let n = node(t, &plain);
    if let Some(i) = c.get("image") { t.nodes[&n].props.set_raw("image", PropValue::Ref(DataRef::Image(images[i.as_str().unwrap()]))); }
    if c.get("mute").is_some_and(|m| m == true) { t.nodes[&n].mute = true; }
    for (k, v) in c["inputs"].as_object().unwrap() { if !v.is_object() { continue; } let from = chain(t, v, images); let o = t.nodes[&from].outputs.iter().position(|s| s.identifier == v["out"].as_str().unwrap()).unwrap(); let i = t.nodes[&n].inputs.iter().position(|s| s.identifier == *k).unwrap(); t.link(&from, o, &n, i).unwrap(); }
    n
}

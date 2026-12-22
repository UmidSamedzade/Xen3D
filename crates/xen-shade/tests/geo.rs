//! Nodes that read the shading point, images, bump, muted nodes and worlds, against Blender 5.2.1 (tests/fixtures/make_geo.py).
#![allow(clippy::chunks_exact_to_as_chunks)]
#[path = "common/fixture.rs"]
mod fixture;
use fixture::*;
use serde_json::Value as J;
use std::{collections::HashMap, sync::Arc};
use xen_core::{doc::{Image, Pixels}, glam::{Mat3, Mat4, Vec2, Vec3, Vec4}, nodes::NodeTree, Document};
use xen_shade::*;

fn mat(j: &J) -> Mat4 { Mat4::from_cols_array_2d(&std::array::from_fn(|c| std::array::from_fn(|r| j[r][c].as_f64().unwrap() as f32))) }
fn list<const N: usize>(j: &J) -> [[f32; N]; 3] { std::array::from_fn(|i| std::array::from_fn(|k| j[i][k].as_f64().unwrap() as f32)) }
struct Scene { co: [Vec3; 3], no: [Vec3; 3], uv: [Vec2; 3], col: [Vec4; 3], heat: [f32; 3], object: ObjectInfo, camera: CameraInfo }
struct Triangle<'a> { s: &'a Scene, p: &'a Program, textures: Vec<Texture> }
impl Scene { fn weights(&self, h: &Hit, o: Vec2) -> [f32; 3] { let (a, b) = (h.dpdu, h.dpdv); let d = h.dpdx * o.x + h.dpdy * o.y; let (aa, ab, bb) = (a.dot(a), a.dot(b), b.dot(b)); let k = aa * bb - ab * ab; let (x, y) = (d.dot(a), d.dot(b)); let (u, v) = (h.u + (x * bb - y * ab) / k, h.v + (y * aa - x * ab) / k); [1.0 - u - v, u, v] } }
fn mix<T: Copy + std::ops::Mul<f32, Output = T> + std::ops::Add<Output = T>>(w: [f32; 3], v: &[T; 3]) -> T { v[0] * w[0] + v[1] * w[1] + v[2] * w[2] }
impl Host for Triangle<'_> {
    fn attribute(&self, h: &Hit, i: u32, o: Vec2) -> Vec4 {
        let s = self.s; let w = s.weights(h, o);
        match &self.p.attributes[i as usize] {
            AttributeRef::Generated => { let (lo, hi) = (s.co[0].min(s.co[1]).min(s.co[2]), s.co[0].max(s.co[1]).max(s.co[2])); ((mix(w, &s.co) - lo) / (hi - lo)).extend(1.0) }
            AttributeRef::Uv(n) if n.is_empty() || n == "UVMap" => mix(w, &s.uv).extend(0.0).extend(1.0),
            AttributeRef::UvTangent(n) if n.is_empty() || n == "UVMap" => {
                let (e, f) = (s.co[1] - s.co[0], s.co[2] - s.co[0]); let (a, b) = (s.uv[1] - s.uv[0], s.uv[2] - s.uv[0]); let sign = a.perp_dot(b).signum(); let t = (e * b.y - f * a.y) * sign; let t: [Vec3; 3] = std::array::from_fn(|k| { let n = s.no[k].normalize(); (t - n * n.dot(t)).normalize() }); mix(w, &t).extend(sign)
            }
            AttributeRef::Color(n) if n.is_empty() || n == "Col" => mix(w, &s.col), AttributeRef::Geometry(n) => match n.as_str() { "Col" => mix(w, &s.col), "warmth" => Vec3::splat(mix(w, &s.heat)).extend(1.0), OBJECT_NORMAL => mix(w, &s.no).extend(1.0), _ => Vec4::ZERO },
            AttributeRef::Object(n) if n == "shine" => Vec3::splat(0.35).extend(1.0), AttributeRef::Object(n) if n == "tint" => Vec4::new(0.2, 0.4, 0.8, 1.0), _ => Vec4::ZERO,
        }
    }
    fn texture(&self, i: u32, uv: Vec2) -> Vec4 { self.textures[i as usize].sample(uv) }
    fn object(&self, _: &Hit) -> ObjectInfo { self.s.object }
    fn camera(&self) -> CameraInfo { self.s.camera }
    fn ao(&self, _: &Hit, _: Vec3, _: f32, _: u32, _: bool, _: bool) -> f32 { 1.0 }
    fn bevel(&self, h: &Hit, _: f32, _: u32) -> Vec3 { h.normal }
    fn wireframe(&self, h: &Hit, size: f32, pixels: bool, _: Vec2) -> bool { assert!(!pixels); let w = self.s.weights(h, Vec2::ZERO); let e = [h.dpdv - h.dpdu, h.dpdv, h.dpdu]; let area = h.dpdu.cross(h.dpdv).length(); (0..3).any(|i| w[i] * area / e[i].length() < size * 0.5) }
}
fn compare(label: &str, tol: f32, got: &[Vec3], want: &[f32], w: usize, bad: &mut Vec<String>) {
    let (mut e, mut at, mut n) = (0.0f32, 0, 0); for i in 0..got.len() * w { let (a, b) = (got[i / w][i % w], want[i]); let d = if a.is_finite() { (a - b).abs() / b.abs().max(1.0) } else { 9.0 }; if d > tol { n += 1; }
    if d > e { e = d; at = i; } }
    if e > tol { let i = at / w; bad.push(format!("{label}: off by {e:.1e} at {i}, {n} of {} wrong: got {:?}, Blender {:?}", got.len() * w, &got[i].to_array()[..w], &want[i * w..i * w + w])); }
}
#[test]
fn shading_points_and_worlds_match_blender() {
    let f = load("geo"); let m = &f.meta; let n = f.points; let mut at = 0; let mut take = |k: usize| { at += k; &f.data[at - k..at] }; let mut bad = vec![]; let only = std::env::var("ONLY").ok(); let mut count = 0;
    let (co, no, uv, col) = (list::<3>(&m["tri"]["co"]).map(Vec3::from), list::<3>(&m["tri"]["no"]).map(Vec3::from), list::<2>(&m["tri"]["uv"]).map(Vec2::from), list::<4>(&m["tri"]["col"]).map(Vec4::from)); let to_world = mat(&m["to_world"]);
    let object = ObjectInfo { to_world, to_object: to_world.inverse(), color: Vec4::new(0.3, 0.6, 0.9, 0.4), index: 7.0, ..Default::default() }; let mut doc = Document::new(); let mut images = HashMap::new(); let mut results = vec![];
    for s in m["sides"].as_array().unwrap() { let p = take(n * 3); results.push((p, s["cases"].as_array().unwrap().iter().flat_map(|c| c["outputs"].as_array().unwrap()).map(|o| take(o[1].as_u64().unwrap() as usize * n)).collect::<Vec<_>>())); }
    for i in m["images"].as_array().unwrap() { let (w, h) = (i["width"].as_u64().unwrap() as u32, i["height"].as_u64().unwrap() as u32); let float = i["float"] == true; let mut im = Image::generated(i["name"].as_str().unwrap(), w, h, [0.0; 4], float); let px = take((w * h * 4) as usize); im.colorspace = i["space"].as_str().unwrap().into(); im.pixels = Some(if float { Pixels::F32(Arc::new(px.to_vec())) } else { Pixels::U8(Arc::new(px.iter().map(|x| (x * 255.0).round() as u8).collect())) }); images.insert(im.name.clone(), doc.images.insert(im)); }
    let inside = Mat3::from_mat4(object.to_object).transpose(); let mut all = vec![];
    for (s, (p, want)) in m["sides"].as_array().unwrap().iter().zip(&results) {
        let cam = mat(&s["camera"]); let window = Mat4::from_translation(Vec3::new(0.5, 0.5, 0.0)) * Mat4::from_scale(Vec3::new(0.5, 0.5, 1.0)) * mat(&s["projection"]); let camera = CameraInfo { to_camera: cam.inverse(), to_world: cam, to_window: window * cam.inverse() }; let scene = Scene { co, no, uv, col, heat: list::<1>(&J::from(m["tri"]["heat"].as_array().unwrap().iter().map(|x| J::from(vec![x.clone()])).collect::<Vec<_>>())).map(|x| x[0]), object, camera };
        // Cycles moves the vertices of a mesh with one user to world space and normalises their normals there, before interpolating.
        let v = co.map(|c| to_world.transform_point3(c)); let (dpdu, dpdv) = (v[1] - v[0], v[2] - v[0]); let eye = cam.w_axis.truncate(); let p: Vec<Vec3> = p.chunks_exact(3).map(Vec3::from_slice).collect();
        let hits: Vec<Hit> = p.iter().enumerate().map(|(i, &p)| {
            let mut h = Hit { position: p, ray_length: p.distance(eye) - 0.1 / (p - eye).normalize().dot(-cam.z_axis.truncate()), incoming: (eye - p).normalize(), dpdu, dpdv, flags: flag::CAMERA, seed: i as u32, ..Default::default() }; h.dpdx = p - v[0]; let w = scene.weights(&h, Vec2::X); (h.u, h.v) = (w[1], w[2]); let ng = dpdu.cross(dpdv).normalize(); let back = ng.dot(h.incoming) < 0.0; if back { h.flags |= flag::BACKFACING; }
            let turn = if back { -1.0 } else { 1.0 }; h.ng = ng * turn; h.normal = mix([w[0], w[1], w[2]], &no.map(|n| (inside * n).normalize())).normalize() * turn; 
            // The pixel's footprint as Cycles keeps it: a radius, laid out on a frame made from the normal.
            let to = |x: f32, y: f32| { let q = scene.camera.to_camera.transform_point3(p); let e = &s["projection"]; let (kx, ky) = (e[0][0].as_f64().unwrap() as f32 * 0.5, e[1][1].as_f64().unwrap() as f32 * 0.5); let d = Vec3::new(q.x / -q.z + x / (8.0 * kx), q.y / -q.z + y / (8.0 * ky), -1.0); d.normalize() };
            let dp = 0.5 * (to(1.0, 0.0).distance(to(0.0, 0.0)) + to(0.0, 1.0).distance(to(0.0, 0.0))) * h.ray_length; let n = h.ng; let a = if n.x != n.y || n.x != n.z { Vec3::new(n.z - n.y, n.x - n.z, n.y - n.x) } else { Vec3::new(n.z - n.y, n.x + n.z, -n.y - n.x) }.normalize(); h.dpdx = a * dp; h.dpdy = n.cross(a) * dp; h.flags |= flag::BUMP_CORRECTION; h
        }).collect();
        let mut o = want.iter();
        for c in s["cases"].as_array().unwrap() { for q in c["outputs"].as_array().unwrap() {
            let (name, w) = (q[0].as_str().unwrap(), q[1].as_u64().unwrap() as usize); let want = o.next().unwrap(); let label = format!("{} {} {} {} {name}", s["side"], c["node"], c["props"], c.get("image").unwrap_or(&J::Null)); if only.as_ref().is_some_and(|x| !label.contains(x.as_str())) { continue; } count += 1;
            let mut t = NodeTree::default(); let k = chain(&mut t, c, &images); let i = t.nodes[&k].outputs.iter().position(|x| x.identifier == name).unwrap(); 
            // Colour is divided by alpha only when something uses alpha, so both are linked, alpha as a second emission that is taken off again.
            let alpha = t.nodes[&k].outputs.iter().position(|x| x.identifier == "Alpha" && c["node"] == "ShaderNodeTexImage" && name == "Color" && c["outputs"].as_array().unwrap().len() == 2);
            let p = match alpha { None => emit(&mut doc, t, &k, i), Some(a) => { let add = t.add("ShaderNodeAddShader", None).unwrap(); for (j, x) in [i, a].into_iter().enumerate() { let e = t.add("ShaderNodeEmission", None).unwrap(); t.link(&k, x, &e, 0).unwrap(); t.link(&e, 0, &add, j).unwrap(); } let o = t.add("ShaderNodeOutputMaterial", None).unwrap(); t.link(&add, 0, &o, 0).unwrap(); surface(&mut doc, t) } }; let host = Triangle { s: &scene, p: &p, textures: textures(&doc, &p).unwrap() }; let mut out = vec![Closures::default(); n]; eval_batch(&p, &hits, &host, &mut out);
            if name == "Material Index" || name == "Alpha" && c["props"]["attribute_name"] == "nothing" { continue; }
            if alpha.is_some() { for (o, a) in out.iter_mut().zip(o.clone().next().unwrap().iter()) { o.emission -= *a; } } let tol = c.get("tol").and_then(|t| t.as_f64()).unwrap_or(if name == "Tangent" || c["props"]["projection"] == "MIRROR_BALL" { 1e-3 } else { 1e-4 }) as f32; // Both divide by a distance that nears 0 here.
             compare(&format!("{label} {}", c["inputs"]), tol, &out.iter().map(|o| o.emission).collect::<Vec<_>>(), want, w, &mut bad); all.push(p);
        } }
    }
    let size = [m["world_size"][0].as_u64().unwrap() as usize, m["world_size"][1].as_u64().unwrap() as usize]; let scene = Scene { co, no, uv, col, heat: [0.0; 3], object, camera: CameraInfo { to_camera: Mat4::from_rotation_x(-std::f32::consts::FRAC_PI_2), to_world: Mat4::from_rotation_x(std::f32::consts::FRAC_PI_2), ..Default::default() } };
    let hits: Vec<Hit> = (0..size[0] * size[1]).map(|i| { let (x, y) = (((i % size[0]) as f32 + 0.5) / size[0] as f32, ((i / size[0]) as f32 + 0.5) / size[1] as f32); let (a, b) = ((0.5 - x) * std::f32::consts::TAU, (y - 0.5) * std::f32::consts::PI); let d = Vec3::new(-a.sin() * b.cos(), a.cos() * b.cos(), b.sin()); Hit { position: d, normal: -d, ng: -d, incoming: -d, flags: flag::CAMERA, ..Default::default() } }).collect();
    for c in m["worlds"].as_array().unwrap() {
        let want = take(hits.len() * 3); let label = format!("world {} {} {}", c["node"], c["props"], c["out"]); if only.as_ref().is_some_and(|x| !label.contains(x.as_str())) { continue; } count += 1;
        let mut t = NodeTree::default(); let k = chain(&mut t, c, &images); let i = t.nodes[&k].outputs.iter().position(|x| x.identifier == c["out"].as_str().unwrap()).unwrap(); let b = t.add("ShaderNodeBackground", None).unwrap(); let o = t.add("ShaderNodeOutputWorld", None).unwrap(); t.link(&k, i, &b, 0).unwrap(); t.link(&b, 0, &o, 0).unwrap();
        let w = xen_core::World { name: "w".into(), use_nodes: true, tree: t, props: xen_core::PropBag::new("types/World"), anim: Default::default(), custom: Default::default() }; let id = doc.worlds.insert(w); let p = compile_world(&doc, id).unwrap(); let host = Triangle { s: &scene, p: &p, textures: textures(&doc, &p).unwrap() }; let mut out = vec![Closures::default(); hits.len()]; eval_batch(&p, &hits, &host, &mut out); compare(&label, 4e-3, &out.iter().map(|o| o.emission).collect::<Vec<_>>(), want, 3, &mut bad); all.push(p);
    }
    assert!(bad.is_empty(), "{} of {count} differ:\n{}", bad.len(), bad.join("\n"));
}

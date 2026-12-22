//! Shapes and scenes made in code, and picture output for looking at.
#![allow(dead_code)]
use std::sync::Arc;
use xen_core::*;

pub fn sphere(seg: u32, rings: u32, r: f32) -> Mesh {
    let mut p = vec![Vec3::Z * r]; let mut f: Vec<Vec<u32>> = vec![]; let mut uv = vec![]; let t = std::f32::consts::TAU;
    for i in 1..rings { let a = i as f32 / rings as f32 * t / 2.0; for j in 0..seg { let b = j as f32 / seg as f32 * t; p.push(Vec3::new(a.sin() * b.cos(), a.sin() * b.sin(), a.cos()) * r); } }
    p.push(-Vec3::Z * r); let last = p.len() as u32 - 1; let at = |i: u32, j: u32| 1 + (i - 1) * seg + j % seg; let q = |i: u32, j: f32| Vec2::new(j / seg as f32, 1.0 - i as f32 / rings as f32);
    for j in 0..seg { let x = j as f32;
        f.push(vec![0, at(1, j), at(1, j + 1)]); uv.extend([q(0, x + 0.5), q(1, x), q(1, x + 1.0)]);
        for i in 1..rings - 1 { f.push(vec![at(i, j), at(i + 1, j), at(i + 1, j + 1), at(i, j + 1)]); uv.extend([q(i, x), q(i + 1, x), q(i + 1, x + 1.0), q(i, x + 1.0)]); }
        f.push(vec![at(rings - 1, j), last, at(rings - 1, j + 1)]); uv.extend([q(rings - 1, x), q(rings, x + 0.5), q(rings - 1, x + 1.0)]);
    }
    let mut m = Mesh::from_polygons("Sphere", p, &[], f).unwrap(); m.set_uv("UVMap", uv).unwrap(); m
}
pub fn cube(s: Vec3) -> Mesh {
    let h = s * 0.5; let p = (0..8).map(|i| Vec3::new(if i & 1 == 0 { -h.x } else { h.x }, if i & 2 == 0 { -h.y } else { h.y }, if i & 4 == 0 { -h.z } else { h.z })).collect();
    let f = [[0u32, 2, 3, 1], [4, 5, 7, 6], [0, 1, 5, 4], [2, 6, 7, 3], [0, 4, 6, 2], [1, 3, 7, 5]];
    let mut m = Mesh::from_polygons("Cube", p, &[], f).unwrap();
    m.set_uv("UVMap", (0..6).flat_map(|_| [Vec2::ZERO, Vec2::X, Vec2::ONE, Vec2::Y]).collect()).unwrap();
    m.set_attr("sharp_face", Domain::Face, AttrData::Bool(vec![true; 6])).unwrap(); m
}
/// A square in XY facing +Z, `n` quads a side.
pub fn grid(size: f32, n: u32) -> Mesh {
    let p = (0..=n).flat_map(|j| (0..=n).map(move |i| Vec3::new(i as f32 / n as f32 - 0.5, j as f32 / n as f32 - 0.5, 0.0) * size)).collect();
    let k = n + 1; let f: Vec<[u32; 4]> = (0..n).flat_map(|j| (0..n).map(move |i| [j * k + i, j * k + i + 1, (j + 1) * k + i + 1, (j + 1) * k + i])).collect();
    let uv = f.iter().flat_map(|q| q.map(|v| Vec2::new((v % k) as f32, (v / k) as f32) / n as f32)).collect();
    let mut m = Mesh::from_polygons("Grid", p, &[], f).unwrap(); m.set_uv("UVMap", uv).unwrap(); m
}
pub fn torus(big: f32, small: f32, a: u32, b: u32) -> Mesh {
    let t = std::f32::consts::TAU; let mut p = vec![];
    for i in 0..a { let u = i as f32 / a as f32 * t; for j in 0..b { let v = j as f32 / b as f32 * t; let r = big + small * v.cos(); p.push(Vec3::new(r * u.cos(), r * u.sin(), small * v.sin())); } }
    let at = |i: u32, j: u32| (i % a) * b + j % b; let f: Vec<[u32; 4]> = (0..a).flat_map(|i| (0..b).map(move |j| (i, j))).map(|(i, j)| [at(i, j), at(i + 1, j), at(i + 1, j + 1), at(i, j + 1)]).collect();
    Mesh::from_polygons("Torus", p, &[], f).unwrap()
}

pub struct Builder { pub doc: Document, pub inst: Vec<(Id<Object>, Mat4)>, pub strands: Vec<(Id<Object>, Strands)> }
impl Builder {
    pub fn new() -> Self { Self { doc: Document::new(), inst: vec![], strands: vec![] } }
    pub fn material(&mut self, name: &str, inputs: &[(&str, PropValue)]) -> Id<Material> { let id = self.doc.new_material(name); for (k, v) in inputs { self.doc.materials.get_mut(id).unwrap().tree.nodes["Principled BSDF"].set_input(k, v.clone()).unwrap(); } id }
    pub fn add(&mut self, mut m: Mesh, mat: Option<Id<Material>>, x: Mat4) -> Id<Object> { m.materials = vec![mat]; let n = m.name.clone(); let id = self.doc.add_mesh(m); let o = self.doc.add_object(&n, ObjectData::Mesh(id)); self.inst.push((o, x)); o }
    pub fn camera(&mut self, from: Vec3, to: Vec3, lens: f32) -> Mat4 {
        let c = self.doc.new_camera("Camera"); self.doc.cameras.get_mut(c).unwrap().props.set("lens", lens).unwrap(); let o = self.doc.add_object("Camera", ObjectData::Camera(c)); self.doc.scene.camera = Some(o);
        let z = (from - to).normalize(); let x = Vec3::Z.cross(z).try_normalize().unwrap_or(Vec3::X); let m = Mat4::from_cols(x.extend(0.0), z.cross(x).extend(0.0), z.extend(0.0), from.extend(1.0)); self.doc.objects.get_mut(o).unwrap().trs.set_matrix(&m); m
    }
    pub fn light(&mut self, kind: &str, m: Mat4, props: &[(&str, PropValue)]) -> Id<Object> { let l = self.doc.new_light(kind, kind).unwrap(); for (k, v) in props { self.doc.lights.get_mut(l).unwrap().props.set(k, v.clone()).unwrap(); } let o = self.doc.add_object(kind, ObjectData::Light(l)); self.doc.objects.get_mut(o).unwrap().trs.set_matrix(&m); o }
    pub fn build(self) -> EvalScene {
        let d = Arc::new(self.doc);
        let instances = self.inst.iter().map(|(o, x)| { let ob = d.objects.get(*o).unwrap(); let ObjectData::Mesh(m) = ob.data else { panic!() }; let mesh = d.mesh(m).unwrap().clone(); EvalInstance { more: Default::default(), object: *o, materials: mesh.materials.clone(), mesh, strands: self.strands.iter().find(|s| s.0 == *o).map(|s| Arc::new(s.1.clone())), matrix: *x, visibility: Visibility::default(), hide_render: false, random: 0.3 } }).collect();
        let lights = d.objects.iter().filter_map(|(i, o)| match o.data { ObjectData::Light(l) => Some(EvalLight { more: Default::default(), object: i, light: d.lights.get(l).unwrap().clone(), matrix: o.trs.matrix(), visibility: Visibility::default(), hide_render: false }), _ => None }).collect();
        let camera = d.scene.camera.map(|c| { let o = d.objects.get(c).unwrap(); let ObjectData::Camera(k) = o.data else { panic!() }; EvalCamera { motion: None, object: c, camera: d.cameras.get(k).unwrap().clone(), matrix: o.trs.matrix(), focus: None } });
        EvalScene { frame: 1.0, instances, lights, camera, doc: d }
    }
}

/// XEN_TEST_OUT, else Cargo's folder for test files.
pub fn save(name: &str, px: &[[u8; 4]], w: u32, h: u32) {
    let dir = std::env::var("XEN_TEST_OUT").unwrap_or_else(|_| option_env!("CARGO_TARGET_TMPDIR").unwrap_or(".").into()); std::fs::create_dir_all(&dir).unwrap();
    let mut o = Vec::with_capacity(px.len() * 4); for r in px.chunks(w as usize).rev() { o.extend_from_slice(r.as_flattened()); }
    image::save_buffer(std::path::Path::new(&dir).join(name), &o, w, h, image::ColorType::Rgba8).unwrap();
}
/// Pictures side by side in rows.
pub fn sheet(px: &[Vec<[u8; 4]>], w: u32, h: u32, cols: usize) -> (Vec<[u8; 4]>, u32, u32) {
    let rows = px.len().div_ceil(cols); let (w, h) = (w as usize, h as usize); let mut o = vec![[0, 0, 0, 255]; w * h * cols * rows];
    for (i, p) in px.iter().enumerate() { let (cx, cy) = (i % cols, rows - 1 - i / cols); for y in 0..h { o[(cy * h + y) * w * cols + cx * w..][..w].copy_from_slice(&p[y * w..][..w]); } }
    (o, (w * cols) as u32, (h * rows) as u32)
}
/// No GPU on the test machine is fine as long as the library says so.
pub fn gpu() -> bool { match xen_gpu::available() { Ok(i) => { println!("{i:?}"); true } Err(e) => { assert!(e.to_string().contains("CPU renderer")); println!("no GPU: {e}"); false } } }

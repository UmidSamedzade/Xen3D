//! The shapes USD knows by name, as meshes of as many faces as Blender's importer gives them.
use super::*;
use xen_core::{glam::*, *};

pub(super) fn known(k: &str) -> bool { matches!(k, "Cube" | "Sphere" | "Cylinder" | "Cylinder_1" | "Cone" | "Capsule" | "Capsule_1" | "Plane") }
pub(super) fn make(p: &Prim, t: f64) -> Result<Mesh> {
    const N: u32 = 10; let n = |k: &str, d: f64| p.num(k, t).unwrap_or(d) as f32; let ring = |r: f32, z: f32| (0..N).map(move |i| { let (s, c) = (i as f32 / N as f32 * std::f32::consts::TAU).sin_cos(); vec3(c * r, s * r, z) }); let mut co: Vec<Vec3> = vec![]; let mut f: Vec<Vec<u32>> = vec![];
    let fan = |f: &mut Vec<Vec<u32>>, tip: u32, first: u32, up: bool| for i in 0..N { let (a, b) = (first + i, first + (i + 1) % N); f.push(if up { vec![a, b, tip] } else { vec![b, a, tip] }); }; let band = |f: &mut Vec<Vec<u32>>, low: u32, high: u32| for i in 0..N { let j = (i + 1) % N; f.push(vec![low + i, low + j, high + j, high + i]); };
    let flat = match p.ty.as_str() {
        "Cube" => { let h = n("size", 2.0) / 2.0; co = [(1, 1, 1), (-1, 1, 1), (-1, -1, 1), (1, -1, 1), (-1, -1, -1), (-1, 1, -1), (1, 1, -1), (1, -1, -1)].map(|c| vec3(c.0 as f32, c.1 as f32, c.2 as f32) * h).to_vec(); f = [[0, 1, 2, 3], [4, 5, 6, 7], [0, 6, 5, 1], [4, 7, 3, 2], [0, 3, 7, 6], [4, 2, 1, 5]].map(|q| q.to_vec()).to_vec(); true }
        "Plane" => { let (w, l) = (n("width", 2.0) / 2.0, n("length", 2.0) / 2.0); co = vec![vec3(-w, -l, 0.0), vec3(w, -l, 0.0), vec3(w, l, 0.0), vec3(-w, l, 0.0)]; f = vec![vec![0, 1, 2, 3]]; false }
        "Cylinder" | "Cylinder_1" => { let (a, b) = (n("radiusBottom", n("radius", 1.0) as f64), n("radiusTop", n("radius", 1.0) as f64)); let h = n("height", 2.0) / 2.0; co.push(vec3(0.0, 0.0, -h)); for (r, z) in [(a, -h), (a, -h), (b, h), (b, h)] { co.extend(ring(r, z)); } co.push(vec3(0.0, 0.0, h)); fan(&mut f, 0, 1, false); band(&mut f, 11, 21); fan(&mut f, 41, 31, true); false }
        "Cone" => { let (r, h) = (n("radius", 1.0), n("height", 2.0) / 2.0); co.push(vec3(0.0, 0.0, -h)); for (r, z) in [(r, -h), (r, -h), (0.0, h)] { co.extend(ring(r, z)); } fan(&mut f, 0, 1, false); band(&mut f, 11, 21); false }
        k => { let (r, h, half) = if k == "Sphere" { (n("radius", 1.0), 0.0, 5) } else { (n("radius", 0.5), n("height", 1.0) / 2.0, 4) }; let mut rows: Vec<(f32, f32)> = (1..=half).map(|i| { let a = i as f32 / half as f32 * std::f32::consts::FRAC_PI_2; (a.sin() * r, -a.cos() * r - h) }).collect(); let top: Vec<_> = rows.iter().rev().map(|x| (x.0, -x.1)).collect(); rows.extend(top.into_iter().skip(if k == "Sphere" { 1 } else { 0 })); co.push(vec3(0.0, 0.0, -r - h)); for (r, z) in &rows { co.extend(ring(*r, *z)); } let tip = co.len() as u32; co.push(vec3(0.0, 0.0, r + h)); fan(&mut f, 0, 1, false); for i in 1..rows.len() as u32 { band(&mut f, 1 + (i - 1) * N, 1 + i * N); } fan(&mut f, tip, tip - N, true); false }
    };
    match p.str("axis").unwrap_or("Z") { _ if p.ty == "Cube" || p.ty == "Sphere" => {} "X" => for c in &mut co { *c = vec3(c.z, c.x, c.y); }, "Y" => for c in &mut co { *c = vec3(c.y, c.z, c.x); }, _ => {} }
    let mut m = Mesh::from_polygons(&p.name, co, &[], f)?; if flat { let n = m.faces_len(); m.set_attr("sharp_face", Domain::Face, AttrData::Bool(vec![true; n]))?; } Ok(m)
}

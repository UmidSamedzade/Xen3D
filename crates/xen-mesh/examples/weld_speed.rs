//! cargo run --release -p xen-mesh --example weld_speed: best of twenty on a sphere of 131k faces, in milliseconds.
use std::time::Instant;
use xen_core::*;
use xen_mesh::ops;
fn sphere(seg: usize, rings: usize) -> Mesh {
    let mut p = vec![]; for i in 1..rings { let v = i as f32 * std::f32::consts::PI / rings as f32; for j in 0..seg { let u = j as f32 * std::f32::consts::TAU / seg as f32; p.push(Vec3::new(v.sin() * u.cos(), v.sin() * u.sin(), v.cos())); } } let n = p.len() as u32; p.push(Vec3::Z); p.push(-Vec3::Z);
    let s = seg as u32; let mut f: Vec<Vec<u32>> = vec![]; for i in 0..rings as u32 - 2 { for j in 0..s { let k = (j + 1) % s; f.push(vec![i * s + j, (i + 1) * s + j, (i + 1) * s + k, i * s + k]); } } let l = (rings as u32 - 2) * s; for j in 0..s { let k = (j + 1) % s; f.push(vec![n, j, k]); f.push(vec![n + 1, l + k, l + j]); }
    Mesh::from_polygons("ball", p, &[], &f).unwrap()
}
fn best<T>(name: &str, mut f: impl FnMut() -> T) { let mut b = f64::MAX; for _ in 0..20 { let t = Instant::now(); std::hint::black_box(f()); b = b.min(t.elapsed().as_secs_f64() * 1e3); } println!("{name:44} {b:8.2} ms"); }
fn main() {
    let m = sphere(512, 256); let all: Vec<u32> = (0..m.verts_len() as u32).collect(); println!("{} vertices, {} faces", m.verts_len(), m.faces_len());
    best("find doubles, none there", || ops::find_doubles(&m, None, 1e-5)); best("find doubles, none there, by list", || ops::find_doubles(&m, Some(&all), 1e-5));
    // Every face with corners of its own.
    let mut s = Mesh::from_polygons("split", m.corner_vert.iter().map(|&v| m.positions[v as usize]).collect(), &[], &(0..m.faces_len()).map(|f| m.face(f).map(|c| c as u32).collect::<Vec<u32>>()).collect::<Vec<_>>()).unwrap();
    best("find doubles, four in one place", || ops::find_doubles(&s, None, 1e-5)); best("weld them", || { let mut x = s.clone(); ops::remove_doubles(&mut x, None, 1e-5).unwrap() });
    best("copy", || m.clone()); best("recalculate normals, all right", || { let mut x = m.clone(); ops::recalc_face_normals(&mut x, None).unwrap() }); let some: Vec<bool> = (0..m.faces_len()).map(|f| f * 7919 % 3 == 0).collect(); let mut x = m.clone(); x.flip_faces(Some(&some)); best("recalculate normals, a third turned", || { let mut x = x.clone(); ops::recalc_face_normals(&mut x, None).unwrap() });
    s.name.clear();
}

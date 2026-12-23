//! cargo run --release -p xen-uv --example smart_speed: best of twenty on a sphere of 8k faces, in milliseconds.
use std::time::Instant;
use xen_core::*;
fn main() {
    let (seg, rings) = (128u32, 64u32); let mut p = vec![]; for i in 1..rings { let v = i as f32 * std::f32::consts::PI / rings as f32; for j in 0..seg { let u = j as f32 * std::f32::consts::TAU / seg as f32; p.push(Vec3::new(v.sin() * u.cos(), v.sin() * u.sin(), v.cos())); } } let n = p.len() as u32; p.push(Vec3::Z); p.push(-Vec3::Z);
    let mut f: Vec<Vec<u32>> = vec![]; for i in 0..rings - 2 { for j in 0..seg { let k = (j + 1) % seg; f.push(vec![i * seg + j, (i + 1) * seg + j, (i + 1) * seg + k, i * seg + k]); } } let l = (rings - 2) * seg; for j in 0..seg { let k = (j + 1) % seg; f.push(vec![n, j, k]); f.push(vec![n + 1, l + k, l + j]); }
    let m = Mesh::from_polygons("ball", p, &[], &f).unwrap(); let opt = xen_uv::SmartProjectOptions { island_margin: 0.003, ..Default::default() }; let mut b = f64::MAX;
    for _ in 0..20 { let mut x = m.clone(); let t = Instant::now(); xen_uv::smart_project(&mut x, None, &opt).unwrap(); b = b.min(t.elapsed().as_secs_f64() * 1e3); } println!("smart project, {} faces: {b:.2} ms", m.faces_len());
}

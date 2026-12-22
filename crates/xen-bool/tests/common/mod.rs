#![allow(dead_code)]
use std::f64::consts::TAU;
use xen_bool::*;
use xen_core::{Mat4, Mesh, Quat, Vec3};

pub struct Rng(pub u64);
impl Rng {
    pub fn next(&mut self) -> u64 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; self.0 }
    pub fn f(&mut self) -> f32 { (self.next() >> 40) as f32 / (1u64 << 24) as f32 }
    pub fn r(&mut self, a: f32, b: f32) -> f32 { a + (b - a) * self.f() }
    pub fn n(&mut self, n: u64) -> u64 { (self.next() >> 20) % n }
    pub fn rot(&mut self) -> Quat { Quat::from_xyzw(self.r(-1., 1.), self.r(-1., 1.), self.r(-1., 1.), self.r(-1., 1.)).normalize() }
}
/// A box, outward faces.
pub fn cuboid(lo: [f32; 3], hi: [f32; 3]) -> Mesh {
    let p = (0..8).map(|i| Vec3::new(if i & 1 == 0 { lo[0] } else { hi[0] }, if i & 2 == 0 { lo[1] } else { hi[1] }, if i & 4 == 0 { lo[2] } else { hi[2] })).collect();
    Mesh::from_polygons("box", p, &[], [[0u32, 2, 3, 1], [4, 5, 7, 6], [0, 1, 5, 4], [2, 6, 7, 3], [0, 4, 6, 2], [1, 3, 7, 5]]).unwrap()
}
pub fn cube(at: [f32; 3], s: f32) -> Mesh { cuboid(at.map(|c| c - s / 2.0), at.map(|c| c + s / 2.0)) }
/// Rings of equal count joined by quads and capped with n-gons; counter-clockwise rings going up face outward.
pub fn solid(rings: &[Vec<Vec3>]) -> Mesh {
    let n = rings[0].len() as u32; let mut f: Vec<Vec<u32>> = vec![(0..n).rev().collect()];
    for k in 0..rings.len() as u32 - 1 { for i in 0..n { let j = (i + 1) % n; f.push(vec![k * n + i, k * n + j, k * n + n + j, k * n + n + i]); } }
    f.push((0..n).map(|i| (rings.len() as u32 - 1) * n + i).collect()); Mesh::from_polygons("solid", rings.concat(), &[], f).unwrap()
}
pub fn prism(p: &[[f32; 2]], z0: f32, z1: f32) -> Mesh { solid(&[z0, z1].map(|z| p.iter().map(|q| Vec3::new(q[0], q[1], z)).collect())) }
pub fn cylinder(r: f32, z0: f32, z1: f32, n: usize) -> Mesh { prism(&(0..n).map(|i| { let a = TAU * i as f64 / n as f64; [(r as f64 * a.cos()) as f32, (r as f64 * a.sin()) as f32] }).collect::<Vec<_>>(), z0, z1) }
pub fn sphere(c: [f32; 3], r: f32, seg: u32, rings: u32) -> Mesh {
    let mut p = vec![Vec3::new(c[0], c[1], c[2] - r)];
    for i in 1..rings { let t = std::f64::consts::PI * i as f64 / rings as f64; for j in 0..seg { let a = TAU * j as f64 / seg as f64; p.push(Vec3::new((c[0] as f64 + r as f64 * t.sin() * a.cos()) as f32, (c[1] as f64 + r as f64 * t.sin() * a.sin()) as f32, (c[2] as f64 - r as f64 * t.cos()) as f32)); } }
    p.push(Vec3::new(c[0], c[1], c[2] + r)); let last = p.len() as u32 - 1; let v = |i: u32, j: u32| 1 + (i - 1) * seg + j % seg; let mut f: Vec<Vec<u32>> = vec![];
    for j in 0..seg { f.push(vec![0, v(1, j + 1), v(1, j)]); for i in 1..rings - 1 { f.push(vec![v(i, j), v(i, j + 1), v(i + 1, j + 1), v(i + 1, j)]); } f.push(vec![last, v(rings - 1, j), v(rings - 1, j + 1)]); }
    Mesh::from_polygons("sphere", p, &[], f).unwrap()
}
pub fn moved(m: &Mesh, x: Mat4) -> Mesh { let mut m = m.clone(); m.transform(&x); m }
pub fn joined(l: &[Mesh]) -> Mesh { let mut m = l[0].clone(); for x in &l[1..] { m.append(x); } m }
pub fn run(a: &Mesh, b: &Mesh, op: BoolOp) -> Mesh { run_opt(a, &[b], op, &BoolOptions::default()).0 }
/// Runs, validates, and checks that closed operands gave a closed, consistently wound result without slivers.
pub fn run_opt(a: &Mesh, b: &[&Mesh], op: BoolOp, opt: &BoolOptions) -> (Mesh, BoolReport) {
    let l: Vec<(&Mesh, Mat4)> = b.iter().map(|m| (*m, Mat4::IDENTITY)).collect(); let (m, r) = boolean_report(a, &l, op, opt).unwrap(); m.validate().unwrap();
    assert!(!r.uncertain, "inside and outside contradict each other");
    if r.open_operands.is_empty() { assert_closed(&m); assert_eq!(r.open_edges, 0); }
    (m, r)
}
/// Each edge is walked as often one way as the other.
pub fn assert_closed(m: &Mesh) {
    let mut s = vec![0i32; m.edges_len()]; for f in 0..m.faces_len() { for c in m.face(f) { let e = m.corner_edge[c] as usize; s[e] += if m.edges[e][0] == m.corner_vert[c] { 1 } else { -1 }; } }
    let bad = s.iter().filter(|x| **x != 0).count(); assert_eq!(bad, 0, "{bad} open edges of {}", s.len());
}
pub fn close(a: f64, b: f64, tol: f64, what: &str) { assert!((a - b).abs() <= tol, "{what}: {a} against {b}, off by {:e}", (a - b).abs()); }

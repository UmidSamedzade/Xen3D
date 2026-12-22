//! Checks and shapes shared by the tests.
#![allow(dead_code)]
use std::collections::HashMap;
use xen_core::{DVec3, Mesh, Vec3};

/// Closed, consistently wound, every edge in two faces and every vertex with one fan.
pub fn assert_manifold(m: &Mesh, what: &str) {
    m.validate().unwrap_or_else(|e| panic!("{what}: {e}"));
    let mut directed: HashMap<(u32, u32), u32> = HashMap::new();
    let mut around: Vec<Vec<(u32, u32)>> = vec![vec![]; m.verts_len()];
    for f in m.iter_faces() {
        for i in 0..f.len() {
            let (a, b, c) = (f[i], f[(i + 1) % f.len()], f[(i + f.len() - 1) % f.len()]);
            *directed.entry((a, b)).or_insert(0) += 1;
            around[a as usize].push((b, c));
        }
    }
    for (&(a, b), &n) in &directed { assert!(n == 1 && directed.get(&(b, a)) == Some(&1), "{what}: edge {a}-{b} used {n} times, reverse {:?}", directed.get(&(b, a))); }
    for (v, fan) in around.iter().enumerate() {
        assert!(!fan.is_empty(), "{what}: vertex {v} is in no face");
        let next: HashMap<u32, u32> = fan.iter().copied().collect();
        let (start, mut at, mut steps) = (fan[0].0, next[&fan[0].0], 1);
        while at != start { at = next[&at]; steps += 1; assert!(steps <= fan.len(), "{what}: vertex {v} fan is broken"); }
        assert_eq!(steps, fan.len(), "{what}: vertex {v} joins separate fans");
    }
}

type Tri = [DVec3; 3];
fn crosses(p: DVec3, q: DVec3, t: &Tri) -> bool {
    let vol = |a: DVec3, b: DVec3, c: DVec3, d: DVec3| (b - a).cross(c - a).dot(d - a);
    let (s0, s1) = (vol(t[0], t[1], t[2], p), vol(t[0], t[1], t[2], q));
    // Coplanar pairs (flat faces) only touch: the ends must lie clearly on both sides.
    let eps = 1e-6 * (q - p).length() * (t[1] - t[0]).cross(t[2] - t[0]).length();
    if s0 * s1 >= 0.0 || s0.abs() <= eps || s1.abs() <= eps { return false; }
    let e: [f64; 3] = std::array::from_fn(|i| vol(p, q, t[i], t[(i + 1) % 3]));
    e.iter().all(|&x| x > 0.0) || e.iter().all(|&x| x < 0.0)
}

/// Pairs of triangles that pass through each other (an edge of one crossing the inside of the other).
pub fn self_intersections(m: &Mesh, cell: f64) -> usize {
    let tris: Vec<([u32; 3], Tri)> = m.loop_tris().iter().map(|t| { let v = t.corners.map(|c| m.corner_vert[c as usize]); (v, v.map(|i| m.positions[i as usize].as_dvec3())) }).collect();
    let mut grid: HashMap<[i64; 3], Vec<usize>> = HashMap::new();
    for (i, (_, t)) in tris.iter().enumerate() {
        let lo = (t[0].min(t[1]).min(t[2]) / cell).floor(); let hi = (t[0].max(t[1]).max(t[2]) / cell).floor();
        for x in lo.x as i64..=hi.x as i64 { for y in lo.y as i64..=hi.y as i64 { for z in lo.z as i64..=hi.z as i64 { grid.entry([x, y, z]).or_default().push(i); } } }
    }
    let mut found = std::collections::HashSet::new();
    for list in grid.values() {
        for (k, &i) in list.iter().enumerate() {
            for &j in &list[k + 1..] {
                let (a, b) = (&tris[i], &tris[j]);
                // Edges through a shared vertex only touch there; test the others.
                let hit = |x: &([u32; 3], Tri), y: &([u32; 3], Tri)| (0..3).any(|e| !y.0.contains(&x.0[e]) && !y.0.contains(&x.0[(e + 1) % 3]) && crosses(x.1[e], x.1[(e + 1) % 3], &y.1));
                if hit(a, b) || hit(b, a) { found.insert((i.min(j), i.max(j))); }
            }
        }
    }
    found.len()
}

pub struct Rng(pub u64);
impl Rng {
    pub fn next(&mut self) -> f32 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; (self.0 >> 40) as f32 / (1u64 << 24) as f32 }
}

/// A torus as a mesh of quads, `hole` leaving out that many faces.
pub fn torus(major: f32, minor: f32, nu: usize, nv: usize, hole: usize) -> Mesh {
    let tau = std::f32::consts::TAU;
    let mut p = Vec::new(); let mut f: Vec<[u32; 4]> = Vec::new();
    for i in 0..nu { for j in 0..nv {
        let (u, v) = (tau * i as f32 / nu as f32, tau * j as f32 / nv as f32);
        let r = major + minor * v.cos();
        p.push(Vec3::new(r * u.cos(), r * u.sin(), minor * v.sin()));
        let at = |i: usize, j: usize| ((i % nu) * nv + j % nv) as u32;
        f.push([at(i, j), at(i + 1, j), at(i + 1, j + 1), at(i, j + 1)]);
    } }
    f.drain(..hole);
    Mesh::from_polygons("torus", p, &[], f).unwrap()
}

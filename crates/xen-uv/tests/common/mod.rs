//! Mesh builders and an overlap / gap check that shares no code with the crate.
#![allow(dead_code)]
use xen_core::{AttrData, DVec2, Domain, Mesh, Vec2, Vec3};

pub struct Rng(pub u64);
impl Rng {
    pub fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 40) as f32 / (1u64 << 24) as f32
    }
}

pub fn mesh(pos: Vec<Vec3>, faces: Vec<Vec<u32>>) -> Mesh { Mesh::from_polygons("t", pos, &[], faces).unwrap() }

pub fn cube() -> Mesh {
    let p = (0..8).map(|i| Vec3::new(if i & 4 != 0 { 1.0 } else { -1.0 }, if i & 2 != 0 { 1.0 } else { -1.0 }, if i & 1 != 0 { 1.0 } else { -1.0 })).collect();
    mesh(p, vec![vec![0, 1, 3, 2], vec![2, 3, 7, 6], vec![6, 7, 5, 4], vec![4, 5, 1, 0], vec![2, 6, 4, 0], vec![7, 3, 1, 5]])
}

pub fn grid(nx: usize, ny: usize, f: impl Fn(f32, f32) -> Vec3) -> Mesh {
    let mut p = vec![];
    for y in 0..=ny { for x in 0..=nx { p.push(f(x as f32 / nx as f32, y as f32 / ny as f32)); } }
    let at = |x: usize, y: usize| (y * (nx + 1) + x) as u32;
    let mut faces = vec![];
    for y in 0..ny { for x in 0..nx { faces.push(vec![at(x, y), at(x + 1, y), at(x + 1, y + 1), at(x, y + 1)]); } }
    mesh(p, faces)
}

pub fn uv_sphere(seg: usize, rings: usize) -> Mesh {
    let mut p = vec![Vec3::new(0.0, 0.0, -1.0)];
    for r in 1..rings {
        let t = std::f32::consts::PI * (1.0 - r as f32 / rings as f32);
        for s in 0..seg {
            let a = std::f32::consts::TAU * s as f32 / seg as f32;
            p.push(Vec3::new(t.sin() * a.cos(), t.sin() * a.sin(), t.cos()));
        }
    }
    p.push(Vec3::new(0.0, 0.0, 1.0));
    let top = p.len() as u32 - 1;
    let at = |r: usize, s: usize| (1 + (r - 1) * seg + s % seg) as u32;
    let mut faces = vec![];
    for s in 0..seg {
        faces.push(vec![0, at(1, s + 1), at(1, s)]);
        for r in 1..rings - 1 { faces.push(vec![at(r, s), at(r, s + 1), at(r + 1, s + 1), at(r + 1, s)]); }
        faces.push(vec![at(rings - 1, s), at(rings - 1, s + 1), top]);
    }
    mesh(p, faces)
}

pub fn seam_edges(m: &mut Mesh, cut: impl Fn(Vec3, Vec3) -> bool) {
    let v: Vec<bool> = m.edges.iter().map(|e| cut(m.positions[e[0] as usize], m.positions[e[1] as usize])).collect();
    m.set_attr("uv_seam", Domain::Edge, AttrData::Bool(v)).unwrap();
}

/// Flat polygons scattered in space, each with its UVs equal to its own outline: random convex and star shapes, rectangles and slivers.
pub fn random_islands(count: usize, seed: u64) -> Mesh {
    let mut r = Rng(seed | 1);
    let mut pos = vec![];
    let mut faces = vec![];
    let mut uv = vec![];
    for i in 0..count {
        let size = 0.05 + r.next().powi(3);
        let kind = i % 4;
        let outline: Vec<Vec2> = match kind {
            0 => { let (w, h) = (size, size * (0.05 + r.next())); vec![Vec2::ZERO, Vec2::new(w, 0.0), Vec2::new(w, h), Vec2::new(0.0, h)] }
            1 => vec![Vec2::ZERO, Vec2::new(size * (0.5 + r.next()), 0.0), Vec2::new(size * r.next(), size * (0.1 + r.next()))],
            _ => {
                let n = 5 + (r.next() * 9.0) as usize;
                (0..n).map(|k| {
                    let a = std::f32::consts::TAU * k as f32 / n as f32;
                    let rad = if kind == 3 && k % 2 == 0 { 0.2 + 0.2 * r.next() } else { 0.6 + 0.4 * r.next() };
                    Vec2::new(a.cos(), a.sin()) * rad * size * 0.5
                }).collect()
            }
        };
        let (s, c) = (r.next() * std::f32::consts::TAU).sin_cos();
        let start = pos.len() as u32;
        for p in &outline {
            pos.push(Vec3::new(p.x, p.y, i as f32));
            uv.push(Vec2::new(c * p.x - s * p.y, s * p.x + c * p.y) + Vec2::new((i % 32) as f32, (i / 32) as f32) * 1.5);
        }
        faces.push((start..pos.len() as u32).collect::<Vec<_>>());
    }
    let mut m = mesh(pos, faces);
    m.set_uv("UVMap", uv).unwrap();
    m
}

fn point_segment(p: DVec2, a: DVec2, b: DVec2) -> f64 {
    let d = b - a;
    let t = ((p - a).dot(d) / d.length_squared().max(1e-300)).clamp(0.0, 1.0);
    p.distance(a + d * t)
}

fn cross(a: DVec2, b: DVec2, c: DVec2, d: DVec2) -> bool {
    let o = |a: DVec2, b: DVec2, c: DVec2| (b - a).perp_dot(c - a);
    o(a, b, c) * o(a, b, d) < -1e-20 && o(c, d, a) * o(c, d, b) < -1e-20
}

fn inside(p: DVec2, t: &[DVec2; 3]) -> bool {
    let s: Vec<f64> = (0..3).map(|i| (t[(i + 1) % 3] - t[i]).perp_dot(p - t[i])).collect();
    s.iter().all(|&v| v > 1e-12) || s.iter().all(|&v| v < -1e-12)
}

/// Distance between two triangles; 0 when their interiors meet.
fn distance(a: &[DVec2; 3], b: &[DVec2; 3]) -> f64 {
    for i in 0..3 { for j in 0..3 { if cross(a[i], a[(i + 1) % 3], b[j], b[(j + 1) % 3]) { return 0.0; } } }
    let centre = |t: &[DVec2; 3]| (t[0] + t[1] + t[2]) / 3.0;
    if a.iter().chain(&[centre(a)]).any(|&p| inside(p, b)) || b.iter().chain(&[centre(b)]).any(|&p| inside(p, a)) { return 0.0; }
    let mut d = f64::MAX;
    for i in 0..3 { for j in 0..3 { d = d.min(point_segment(a[i], b[j], b[(j + 1) % 3])).min(point_segment(b[i], a[j], a[(j + 1) % 3])); } }
    d
}

/// Smallest distance between triangles of different islands (0: they overlap). `islands` lists faces.
pub fn min_gap(m: &Mesh, islands: &[Vec<u32>]) -> f64 {
    let uv = m.active_uv_map().unwrap();
    let mut owner = vec![usize::MAX; m.faces_len()];
    for (k, i) in islands.iter().enumerate() { for &f in i { owner[f as usize] = k; } }
    let mut tris: Vec<(usize, [DVec2; 3], DVec2, DVec2)> = m.loop_tris().iter().filter(|t| owner[t.face as usize] != usize::MAX).map(|t| {
        let p = t.corners.map(|c| uv[c as usize].as_dvec2());
        (owner[t.face as usize], p, p[0].min(p[1]).min(p[2]), p[0].max(p[1]).max(p[2]))
    }).collect();
    tris.sort_by(|a, b| a.2.x.total_cmp(&b.2.x));
    let mut best = 0.05f64;
    for i in 0..tris.len() {
        for j in i + 1..tris.len() {
            let (a, b) = (&tris[i], &tris[j]);
            if b.2.x - a.3.x > best { break; }
            if a.0 == b.0 || b.2.y - a.3.y > best || a.2.y - b.3.y > best { continue; }
            best = best.min(distance(&a.1, &b.1));
        }
    }
    best
}

pub fn assert_in_unit(m: &Mesh) {
    for p in m.active_uv_map().unwrap() { assert!(p.x >= -1e-6 && p.y >= -1e-6 && p.x <= 1.0 + 1e-6 && p.y <= 1.0 + 1e-6, "outside: {p}"); }
}

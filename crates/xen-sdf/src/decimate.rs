//! Adaptivity: quadric-error edge collapse (Garland and Heckbert 1997) that keeps the mesh closed and manifold, in rounds of
//! independent collapses so the work runs in parallel and the result does not depend on the thread count.
use crate::contour::build_edges;
use rayon::prelude::*;
use xen_core::{DVec3, Mesh, Vec3};

/// Sum of squared distances to planes: the upper triangle of the 4x4 form.
#[derive(Clone, Copy, Default)]
struct Quadric([f64; 10]);
impl Quadric {
    fn plane(n: DVec3, p: DVec3) -> Self { let d = -n.dot(p); Self([n.x * n.x, n.x * n.y, n.x * n.z, n.x * d, n.y * n.y, n.y * n.z, n.y * d, n.z * n.z, n.z * d, d * d]) }
    fn add(mut self, o: Self) -> Self { for (a, b) in self.0.iter_mut().zip(o.0) { *a += b; } self }
    fn at(&self, p: DVec3) -> f64 { let q = &self.0; (q[0] * p.x + 2.0 * (q[1] * p.y + q[2] * p.z + q[3])) * p.x + (q[4] * p.y + 2.0 * (q[5] * p.z + q[6])) * p.y + (q[7] * p.z + 2.0 * q[8]) * p.z + q[9] }
    /// The minimiser, pulled towards `near` where the planes leave it free.
    fn best(&self, near: DVec3) -> DVec3 {
        let q = &self.0; let w = 1e-6 * (q[0] + q[4] + q[7]).max(1e-12);
        let m = xen_core::glam::DMat3::from_cols(DVec3::new(q[0] + w, q[1], q[2]), DVec3::new(q[1], q[4] + w, q[5]), DVec3::new(q[2], q[5], q[7] + w));
        m.inverse() * (near * w - DVec3::new(q[3], q[6], q[8]))
    }
}

struct Tris { pos: Vec<DVec3>, tris: Vec<[u32; 3]>, quad: Vec<Quadric>, start: Vec<u32>, list: Vec<u32> }

#[derive(Clone, Copy)]
struct Collapse { key: (u32, u64), keep: u32, gone: u32, at: DVec3 }

impl Tris {
    fn around(&self, v: u32) -> &[u32] { &self.list[self.start[v as usize] as usize..self.start[v as usize + 1] as usize] }
    fn link(&mut self) {
        let mut start = vec![0u32; self.pos.len() + 1];
        for t in &self.tris { for &v in t { start[v as usize + 1] += 1; } }
        for i in 1..start.len() { start[i] += start[i - 1]; }
        let mut at = start.clone(); let mut list = vec![0u32; self.tris.len() * 3];
        for (i, t) in self.tris.iter().enumerate() { for &v in t { list[at[v as usize] as usize] = i as u32; at[v as usize] += 1; } }
        self.start = start; self.list = list;
    }
    fn neighbours(&self, v: u32, out: &mut Vec<u32>) {
        out.clear();
        for &t in self.around(v) { for &u in &self.tris[t as usize] { if u != v && !out.contains(&u) { out.push(u); } } }
    }

    /// The collapse of edge (a, b), if it keeps the surface within tolerance, manifold and unfolded.
    fn check(&self, a: u32, b: u32, tol2: f64, cos: f64, na: &[u32], nb: &mut Vec<u32>) -> Option<Collapse> {
        let q = self.quad[a as usize].add(self.quad[b as usize]);
        let (pa, pb) = (self.pos[a as usize], self.pos[b as usize]);
        let mid = (pa + pb) * 0.5;
        let mut at = q.best(mid);
        if !at.is_finite() || at.distance(mid) > pa.distance(pb) { at = mid; }
        let cost = q.at(at).max(0.0);
        if cost > tol2 { return None; }
        // Link condition: the only shared neighbours are the two opposite corners, and they keep at least three.
        self.neighbours(b, nb);
        let mut shared = 0;
        for &u in na { if nb.contains(&u) { shared += 1; if self.around(u).len() < 4 { return None; } } }
        if shared != 2 { return None; }
        for (v, other) in [(a, b), (b, a)] {
            for &t in self.around(v) {
                let t = self.tris[t as usize];
                if t.contains(&other) { continue; }
                let old = t.map(|i| self.pos[i as usize]); let new = t.map(|i| if i == v { at } else { self.pos[i as usize] });
                let normal = |p: [DVec3; 3]| (p[1] - p[0]).cross(p[2] - p[0]);
                let shape = |p: [DVec3; 3]| normal(p).length() / (p[0].distance_squared(p[1]) + p[1].distance_squared(p[2]) + p[2].distance_squared(p[0])).max(1e-300);
                if normal(old).normalize_or_zero().dot(normal(new).normalize_or_zero()) < cos { return None; }
                if shape(new) < shape(old).min(0.08) { return None; }
            }
        }
        // Cheapest first; among equals a hash spreads the winners so a round collapses many edges.
        let bucket = if cost <= tol2 * 1e-4 { 0 } else { 1 + (cost / tol2 * 64.0) as u32 };
        let mut h = ((a.min(b) as u64) << 32 | a.max(b) as u64).wrapping_mul(0x9e3779b97f4a7c15); h ^= h >> 29; h = h.wrapping_mul(0xbf58476d1ce4e5b9);
        Some(Collapse { key: (bucket, h), keep: a, gone: b, at })
    }
}

/// Replaces the mesh by triangles that stay within about `tol` of it.
pub(crate) fn decimate(m: &Mesh, tol: f64, max_angle: f64) -> Mesh {
    let mut s = Tris {
        pos: m.positions.par_iter().map(|p| p.as_dvec3()).collect(),
        tris: m.loop_tris().par_iter().map(|t| t.corners.map(|c| m.corner_vert[c as usize])).collect(),
        quad: vec![], start: vec![], list: vec![],
    };
    s.link();
    s.quad = (0..s.pos.len() as u32).into_par_iter().map(|v| s.around(v).iter().fold(Quadric::default(), |q, &t| {
        let [a, b, c] = s.tris[t as usize].map(|i| s.pos[i as usize]);
        q.add(Quadric::plane((b - a).cross(c - a).normalize_or_zero(), a))
    })).collect();
    let (tol2, cos) = (tol * tol, max_angle.cos());
    // Best collapse owned by each vertex (edges seen from their lower end), kept until something near it changes.
    let mut best: Vec<Option<Collapse>> = vec![None; s.pos.len()];
    let mut dirty = vec![true; s.pos.len()];
    loop {
        best.par_iter_mut().zip(&dirty).enumerate().filter(|x| *x.1.1).for_each_init(|| (Vec::new(), Vec::new()), |(na, nb), (a, (slot, _))| {
            let a = a as u32;
            s.neighbours(a, na);
            *slot = None;
            for &b in na.iter().filter(|&&b| b > a) {
                if let Some(c) = s.check(a, b, tol2, cos, na, nb) && slot.is_none_or(|x| c.key < x.key) { *slot = Some(c); }
            }
        });
        // Cheapest first, each locking the ring around it: the collapses of one round cannot disturb each other.
        let mut order: Vec<Collapse> = best.iter().copied().flatten().collect();
        order.par_sort_unstable_by_key(|c| c.key);
        let mut locked = vec![false; s.pos.len()];
        let mut chosen: Vec<Collapse> = Vec::new();
        for c in order {
            if locked[c.keep as usize] || locked[c.gone as usize] { continue; }
            for v in [c.keep, c.gone] { for &t in s.around(v) { for &u in &s.tris[t as usize] { locked[u as usize] = true; } } }
            chosen.push(c);
        }
        if chosen.is_empty() { break; }
        let mut to: Vec<u32> = (0..s.pos.len() as u32).collect();
        for c in &chosen { to[c.gone as usize] = c.keep; s.pos[c.keep as usize] = c.at; s.quad[c.keep as usize] = s.quad[c.keep as usize].add(s.quad[c.gone as usize]); }
        s.tris.iter_mut().for_each(|t| *t = t.map(|v| to[v as usize]));
        s.tris.retain(|t| t[0] != t[1] && t[1] != t[2] && t[2] != t[0]);
        s.link();
        // Whatever touches two rings around a merged vertex must be looked at again.
        dirty.fill(false);
        for c in &chosen { dirty[c.gone as usize] = true; dirty[c.keep as usize] = true; }
        for _ in 0..2 {
            let ring: Vec<bool> = (0..s.pos.len() as u32).into_par_iter().map(|v| dirty[v as usize] || s.around(v).iter().any(|&t| s.tris[t as usize].iter().any(|&u| dirty[u as usize]))).collect();
            dirty = ring;
        }
        // Stop once a round barely helps: the tail costs more than it saves.
        if chosen.len() * 500 < s.tris.len() { break; }
    }
    let mut index = vec![u32::MAX; s.pos.len()]; let mut positions: Vec<Vec3> = Vec::new();
    let mut out = Mesh { face_offsets: vec![0], ..Default::default() };
    for (i, t) in s.tris.iter().enumerate() {
        for &v in t {
            if index[v as usize] == u32::MAX { index[v as usize] = positions.len() as u32; positions.push(s.pos[v as usize].as_vec3()); }
            out.corner_vert.push(index[v as usize]);
        }
        out.face_offsets.push(3 * (i as u32 + 1));
    }
    out.positions = positions;
    build_edges(&mut out);
    out
}

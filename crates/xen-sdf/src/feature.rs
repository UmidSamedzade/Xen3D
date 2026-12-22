//! Creases that dual contouring cuts across (where one passes through a cell face without touching a sample) are restored by
//! flipping and splitting the triangles whose middles leave the surface. Every change keeps the mesh closed and manifold and
//! is refused if a new triangle would pass through its neighbourhood.
use crate::contour::solve_qef;
use crate::node::Field;
use rayon::prelude::*;
use std::collections::{HashMap, HashSet};
use xen_core::{newell, DVec3, Mesh, SmallVec, Vec3};

const NONE: u32 = u32::MAX;
/// Middles this far from the surface, in voxels, are worth a change.
const TOL: f64 = 0.04;
type Tri = [u32; 3];

struct Surface<'a> { f: &'a Field, voxel: f64, pos: Vec<Vec3>, faces: Vec<[u32; 4]>, at: Vec<SmallVec<[u32; 8]>>, changed: HashSet<u32>, /// Vertices that keep their places (safe cells).
    locked: HashSet<u32> }

fn corners(f: &[u32; 4]) -> &[u32] { &f[..if f[3] == NONE { 3 } else { 4 }] }

fn crosses(p: DVec3, q: DVec3, t: &[DVec3; 3]) -> bool {
    let vol = |a: DVec3, b: DVec3, c: DVec3, d: DVec3| (b - a).cross(c - a).dot(d - a);
    // Coplanar pairs (flat faces) only touch: the ends must lie clearly on both sides.
    let eps = 1e-6 * (q - p).length() * (t[1] - t[0]).cross(t[2] - t[0]).length();
    let (s0, s1) = (vol(t[0], t[1], t[2], p), vol(t[0], t[1], t[2], q));
    if s0 * s1 >= 0.0 || s0.abs() <= eps || s1.abs() <= eps { return false; }
    let e: [f64; 3] = std::array::from_fn(|i| vol(p, q, t[i], t[(i + 1) % 3]));
    e.iter().all(|&x| x > 0.0) || e.iter().all(|&x| x < 0.0)
}

type Corners = [(u32, DVec3); 3];
/// Does an edge of x pass through y? Edges through a shared vertex only touch there.
fn hit(x: &Corners, y: &Corners) -> bool { (0..3).any(|e| { let (a, b) = (x[e], x[(e + 1) % 3]); !y.iter().any(|c| c.0 == a.0 || c.0 == b.0) && crosses(a.1, b.1, &y.map(|c| c.1)) }) }

impl Surface<'_> {
    fn p(&self, v: u32) -> DVec3 { self.pos[v as usize].as_dvec3() }
    fn off(&self, p: DVec3) -> f64 { self.f.eval(p).abs() }
    /// Does the triangle face the way the field grows?
    fn faces_out(&self, t: [DVec3; 3]) -> bool {
        let n = (t[1] - t[0]).cross(t[2] - t[0]);
        n.normalize_or_zero().dot(self.f.gradient((t[0] + t[1] + t[2]) / 3.0, self.voxel * 1e-3).normalize_or_zero()) > 0.2
    }

    /// The two triangles on edge (u, v) as (face running u to v, face running v to u, their third corners).
    fn pair(&self, u: u32, v: u32) -> Option<(u32, u32, u32, u32)> {
        let (mut one, mut two) = (None, None);
        for &i in &self.at[u as usize] {
            let c = corners(&self.faces[i as usize]); let n = c.len();
            let Some(k) = c.iter().position(|&x| x == u) else { continue };
            if c[(k + 1) % n] == v { if n != 3 { return None; } one = Some((i, c[(k + 2) % 3])); }
            if c[(k + n - 1) % n] == v { if n != 3 { return None; } two = Some((i, c[(k + 1) % 3])); }
        }
        let ((a, c), (b, d)) = (one?, two?);
        Some((a, b, c, d))
    }

    /// Would any of `new` pass through a triangle near `near`, other than the faces being replaced?
    fn crossing(&self, new: &[[(u32, DVec3); 3]], near: &[u32], replaced: &[u32]) -> bool {
        let mut seen: SmallVec<[u32; 64]> = SmallVec::new();
        for &v in near { for &i in &self.at[v as usize] { for &w in corners(&self.faces[i as usize]) { for &j in &self.at[w as usize] { if !replaced.contains(&j) && !seen.contains(&j) { seen.push(j); } } } } }
        seen.iter().any(|&j| {
            self.face_tris(corners(&self.faces[j as usize])).iter().any(|old| new.iter().any(|t| hit(t, old) || hit(old, t)))
        })
    }

    fn set(&mut self, face: u32, t: Tri) {
        for &v in corners(&self.faces[face as usize]).to_vec().iter() { self.at[v as usize].retain(|i| *i != face); }
        self.faces[face as usize] = [t[0], t[1], t[2], NONE];
        for v in t { self.at[v as usize].push(face); }
    }

    /// Cuts the (flat) quads on edge (u, v) into triangles, so that the edge can change.
    fn open(&mut self, u: u32, v: u32) {
        for i in self.at[u as usize].clone() {
            let q = self.faces[i as usize];
            if q[3] == NONE { continue; }
            let k = q.iter().position(|&x| x == u).unwrap_or(0);
            if q[(k + 1) % 4] != v && q[(k + 3) % 4] != v { continue; }
            let [a, b, c, d] = std::array::from_fn(|j| q[(k + j) % 4]);
            let n = self.faces.len() as u32;
            self.faces.push([d, d, d, NONE]);
            self.set(i, [a, b, c]); self.set(n, [a, c, d]);
        }
    }

    /// Puts a vertex left off the surface (held inside its cell) onto it; its edges are added to `again`.
    fn settle(&mut self, v: u32, again: &mut Vec<(u32, u32)>) {
        let h = self.voxel;
        let p = self.p(v);
        if self.locked.contains(&v) || self.at[v as usize].is_empty() || self.off(p) <= TOL * h { return; }
        let old = p;
        // The nearest point of the surface, and the point the tangent planes of the ring agree on (a crease or corner).
        let mut near = p;
        for _ in 0..3 { let Some(n) = self.f.gradient(near, h * 1e-3).try_normalize() else { break }; near -= n * self.f.eval(near); }
        let planes: SmallVec<[(DVec3, DVec3); 12]> = self.at[v as usize].iter().take(12).filter_map(|&i| {
            let c = corners(&self.faces[i as usize]);
            let s = c.iter().map(|&w| self.p(w)).sum::<DVec3>() / c.len() as f64;
            let n = self.f.gradient(s, h * 1e-3).try_normalize()?;
            Some((s - n * self.f.eval(s) - old, n))
        }).collect();
        let agreed = if planes.is_empty() { near } else { old + solve_qef(&planes, DVec3::splat(-h), DVec3::splat(h)) };
        for i in self.at[v as usize].clone() {
            let q = self.faces[i as usize];
            if q[3] != NONE { let k = q.iter().position(|&x| x == v).unwrap_or(0); self.open(v, q[(k + 1) % 4]); }
        }
        let faces = self.at[v as usize].clone();
        let tris = |s: &Self, p: DVec3| -> SmallVec<[[(u32, DVec3); 3]; 8]> { faces.iter().map(|&i| { let t = s.faces[i as usize]; [0, 1, 2].map(|k| (t[k], if t[k] == v { p } else { s.p(t[k]) })) }).collect() };
        let worst = |s: &Self, t: &[[(u32, DVec3); 3]]| t.iter().fold(0.0f64, |m, t| (0..3).fold(m.max(s.off((t[0].1 + t[1].1 + t[2].1) / 3.0)), |m, k| m.max(s.off((t[k].1 + t[(k + 1) % 3].1) * 0.5))));
        let ring: SmallVec<[u32; 16]> = tris(self, old).iter().flatten().map(|x| x.0).collect();
        let area = |t: &[(u32, DVec3); 3]| (t[1].1 - t[0].1).cross(t[2].1 - t[0].1).length();
        let mut best = (f64::INFINITY, old);
        for c in [agreed, near] {
            let c = c.as_vec3().as_dvec3();
            if self.off(c) > TOL * h || c.distance(old) > h { continue; }
            let new = tris(self, c);
            let err = worst(self, &new);
            if err >= best.0 || new.iter().any(|t| area(t) < 1e-3 * h * h || !self.faces_out(t.map(|x| x.1))) || self.crossing(&new, &ring, &faces) { continue; }
            best = (err, c);
        }
        if best.0.is_finite() {
            self.pos[v as usize] = best.1.as_vec3();
            self.changed.insert(v);
            for t in tris(self, best.1) { for k in 0..3 { again.push((t[k].0, t[(k + 1) % 3].0)); } }
        } else {
            self.collapse(v, &ring, again);
        }
    }

    /// Removes a vertex that cannot be moved, by merging it into the neighbour that leaves the ring closest to the surface.
    fn collapse(&mut self, v: u32, ring: &[u32], again: &mut Vec<(u32, u32)>) {
        let h = self.voxel;
        let faces = self.at[v as usize].clone();
        let neighbours = |s: &Self, w: u32| { let mut out: SmallVec<[u32; 16]> = SmallVec::new(); for &i in &s.at[w as usize] { for &x in corners(&s.faces[i as usize]) { if x != w && !out.contains(&x) { out.push(x); } } } out };
        let mine = neighbours(self, v);
        let mut best: Option<(f64, u32)> = None;
        for &w in &mine {
            let theirs = neighbours(self, w);
            let shared: SmallVec<[u32; 4]> = mine.iter().copied().filter(|x| theirs.contains(x)).collect();
            let gone = faces.iter().filter(|&&i| corners(&self.faces[i as usize]).contains(&w)).count();
            if gone != 2 || shared.len() != 2 || shared.iter().any(|&x| self.at[x as usize].len() < 4) { continue; }
            let new: SmallVec<[[(u32, DVec3); 3]; 8]> = faces.iter().filter(|&&i| !corners(&self.faces[i as usize]).contains(&w)).map(|&i| { let t = self.faces[i as usize]; [0, 1, 2].map(|k| { let x = if t[k] == v { w } else { t[k] }; (x, self.p(x)) }) }).collect();
            let err = new.iter().fold(0.0f64, |m, t| (0..3).fold(m.max(self.off((t[0].1 + t[1].1 + t[2].1) / 3.0)), |m, k| m.max(self.off((t[k].1 + t[(k + 1) % 3].1) * 0.5))));
            let area = |t: &[(u32, DVec3); 3]| (t[1].1 - t[0].1).cross(t[2].1 - t[0].1).length();
            if err > 0.15 * h || best.is_some_and(|b| err >= b.0) || new.iter().any(|t| area(t) < 1e-3 * h * h || !self.faces_out(t.map(|x| x.1))) || self.crossing(&new, ring, &faces) { continue; }
            best = Some((err, w));
        }
        let Some((_, w)) = best else { return };
        if self.merge(v, w) { self.changed.insert(w); for &i in &self.at[w as usize] { let t = self.faces[i as usize]; let c = corners(&t); for k in 0..c.len() { again.push((c[k], c[(k + 1) % c.len()])); } } }
    }

    /// The triangles of a face, a quad cut as `Mesh::loop_tris` cuts it.
    fn face_tris(&self, c: &[u32]) -> SmallVec<[Corners; 2]> {
        let t = |a: usize, b: usize, d: usize| [c[a], c[b], c[d]].map(|v| (v, self.p(v)));
        if c.len() == 3 { return SmallVec::from_slice(&[t(0, 1, 2)]); }
        let p = |i: usize| self.pos[c[i] as usize];
        let n = newell((0..4).map(p)).as_vec3(); let ok = |a: usize, b: usize, d: usize| (p(b) - p(a)).cross(p(d) - p(a)).dot(n) > 0.0;
        let (d02, d13) = (ok(0, 1, 2) && ok(0, 2, 3), ok(0, 1, 3) && ok(1, 2, 3));
        if d13 && (!d02 || p(1).distance_squared(p(3)) < p(0).distance_squared(p(2)) * 0.99999) { SmallVec::from_slice(&[t(0, 1, 3), t(1, 2, 3)]) } else { SmallVec::from_slice(&[t(0, 1, 2), t(0, 2, 3)]) }
    }
    fn face_keys(&self, i: u32) -> impl Iterator<Item = [i32; 3]> {
        let c = corners(&self.faces[i as usize]);
        let (lo, hi) = c.iter().fold((DVec3::INFINITY, DVec3::NEG_INFINITY), |a, &v| (a.0.min(self.p(v)), a.1.max(self.p(v))));
        let (lo, hi) = ((lo / self.voxel).floor(), (hi / self.voxel).floor());
        (lo.x as i32..=hi.x as i32).flat_map(move |x| (lo.y as i32..=hi.y as i32).flat_map(move |y| (lo.z as i32..=hi.z as i32).map(move |z| [x, y, z])))
    }
    fn collide(&self, a: u32, b: u32) -> bool {
        let (x, y) = (self.face_tris(corners(&self.faces[a as usize])), self.face_tris(corners(&self.faces[b as usize])));
        x.iter().any(|s| y.iter().any(|t| hit(s, t) || hit(t, s)))
    }

    /// Crossing pairs among the faces at `verts` and anything near them, as the grid `near` knows it.
    fn tangles(&self, verts: &[u32], near: &HashMap<[i32; 3], Vec<u32>>) -> usize {
        let mut mine: SmallVec<[u32; 32]> = SmallVec::new();
        for &v in verts { for &i in &self.at[v as usize] { if !mine.contains(&i) { mine.push(i); } } }
        let mut n = 0;
        for (k, &i) in mine.iter().enumerate() {
            let mut seen: SmallVec<[u32; 64]> = SmallVec::new();
            for key in self.face_keys(i) { for &j in near.get(&key).into_iter().flatten() { if j != i && !mine[..k].contains(&j) && !seen.contains(&j) && self.faces[j as usize][0] != NONE { seen.push(j); } } }
            n += seen.iter().filter(|&&j| self.collide(i, j)).count();
        }
        n
    }

    /// Removes crossings left around `suspects` (vertices of cells holding several sheets, and of changed triangles): each vertex of a
    /// crossing pair is moved within its ring or merged into a neighbour while that lowers the count.
    fn untangle(&mut self, suspects: &[u32]) -> Vec<Vec3> {
        let mut mine: Vec<u32> = suspects.iter().flat_map(|&v| self.at[v as usize].iter().copied()).collect();
        mine.par_sort_unstable(); mine.dedup();
        if mine.is_empty() { return vec![]; }
        let mut wanted: HashSet<[i32; 3]> = HashSet::new();
        for &i in &mine { wanted.extend(self.face_keys(i)); }
        let mut near: HashMap<[i32; 3], Vec<u32>> = HashMap::with_capacity(wanted.len());
        // Most faces are nowhere near: find the others in parallel, in face order.
        let found: Vec<([i32; 3], u32)> = (0..self.faces.len() as u32).into_par_iter().flat_map_iter(|i| {
            let mut out: SmallVec<[([i32; 3], u32); 8]> = SmallVec::new();
            if self.faces[i as usize][0] != NONE { out.extend(self.face_keys(i).filter(|k| wanted.contains(k)).map(|k| (k, i))); }
            out
        }).collect();
        for (key, i) in found { near.entry(key).or_default().push(i); }
        for round in 0.. {
            let mut bad: Vec<u32> = mine.par_iter().flat_map_iter(|&i| {
                let mut out: SmallVec<[u32; 8]> = SmallVec::new();
                if self.faces[i as usize][0] != NONE {
                    for key in self.face_keys(i) { for &j in near.get(&key).into_iter().flatten() { if j != i && self.faces[j as usize][0] != NONE && self.collide(i, j) { out.extend_from_slice(corners(&self.faces[i as usize])); out.extend_from_slice(corners(&self.faces[j as usize])); } } }
                }
                out
            }).collect();
            bad.par_sort_unstable(); bad.dedup();
            if bad.is_empty() { break; }
            let mut changed = false;
            if round < 6 { for &v in &bad { changed |= self.relax(v, &mut near); } }
            // What is left is reported: the caller falls back to safe vertices there.
            if !changed { return bad.iter().map(|&v| self.pos[v as usize]).collect(); }
        }
        vec![]
    }

    fn relax(&mut self, v: u32, near: &mut HashMap<[i32; 3], Vec<u32>>) -> bool {
        if self.locked.contains(&v) || self.at[v as usize].is_empty() { return false; }
        for i in self.at[v as usize].clone() {
            let q = self.faces[i as usize];
            if q[3] != NONE {
                let k = q.iter().position(|&x| x == v).unwrap_or(0);
                let n = self.faces.len() as u32;
                self.open(v, q[(k + 1) % 4]);
                for f in n..self.faces.len() as u32 { for key in self.face_keys(f) { near.entry(key).or_default().push(f); } }
            }
        }
        let mut ring: SmallVec<[u32; 16]> = SmallVec::new();
        for &i in &self.at[v as usize] { for &w in corners(&self.faces[i as usize]) { if !ring.contains(&w) { ring.push(w); } } }
        let now = self.tangles(&ring, near);
        if now == 0 { return false; }
        let old = self.pos[v as usize];
        let mean = ring.iter().filter(|&&w| w != v).map(|&w| self.p(w)).sum::<DVec3>() / (ring.len() - 1) as f64;
        let mut onto = mean;
        for _ in 0..3 { let Some(n) = self.f.gradient(onto, self.voxel * 1e-3).try_normalize() else { break }; onto -= n * self.f.eval(onto); }
        let mut best: Option<(usize, f64, Vec3)> = None;
        for c in [onto, self.p(v).lerp(mean, 0.5), mean, self.p(v).lerp(onto, 0.5)] {
            let err = self.off(c);
            if c.distance(old.as_dvec3()) > 1.5 * self.voxel || err > 0.5 * self.voxel { continue; }
            self.pos[v as usize] = c.as_vec3();
            for &i in &self.at[v as usize] { for key in self.face_keys(i) { let l = near.entry(key).or_default(); if !l.contains(&i) { l.push(i); } } }
            let t = self.tangles(&ring, near);
            if t < now && best.is_none_or(|b| (t, err) < (b.0, b.1)) { best = Some((t, err, c.as_vec3())); }
        }
        self.pos[v as usize] = best.map_or(old, |b| b.2);
        if best.is_some() { return true; }
        // Merge into a neighbour.
        for &w in ring.iter().filter(|&&w| w != v) {
            let faces = self.at[v as usize].clone();
            let saved: SmallVec<[(u32, [u32; 4]); 8]> = faces.iter().map(|&i| (i, self.faces[i as usize])).collect();
            if !self.merge(v, w) { continue; }
            if self.tangles(&ring[..], near) < now {
                for &i in &self.at[w as usize] { for key in self.face_keys(i) { let l = near.entry(key).or_default(); if !l.contains(&i) { l.push(i); } } }
                return true;
            }
            for &(i, t) in &saved { for x in corners(&self.faces[i as usize]).to_vec() { if x != NONE { self.at[x as usize].retain(|j| *j != i); } } self.faces[i as usize] = t; }
            for &(i, t) in &saved { for &x in corners(&t) { self.at[x as usize].push(i); } }
        }
        // Flip an edge of the vertex.
        for &w in ring.iter().filter(|&&w| w != v) {
            self.open(v, w);
            let Some((a, b, c, d)) = self.pair(v, w) else { continue };
            if c == d || self.at[c as usize].iter().any(|&i| corners(&self.faces[i as usize]).contains(&d)) { continue; }
            let (ta, tb) = (self.faces[a as usize], self.faces[b as usize]);
            self.set(a, [c, v, d]); self.set(b, [d, w, c]);
            for i in [a, b] { for key in self.face_keys(i) { let l = near.entry(key).or_default(); if !l.contains(&i) { l.push(i); } } }
            if self.tangles(&ring, near) < now { return true; }
            self.set(a, [ta[0], ta[1], ta[2]]); self.set(b, [tb[0], tb[1], tb[2]]);
        }
        // A vertex of three triangles can simply go, leaving one.
        let faces = self.at[v as usize].clone();
        if faces.len() == 3 && ring.len() == 4 && ring.iter().all(|&w| w == v || self.at[w as usize].len() > 3) {
            let t = corners(&self.faces[faces[0] as usize]);
            let k = t.iter().position(|&x| x == v).unwrap_or(0);
            let (x, y) = (t[(k + 1) % 3], t[(k + 2) % 3]);
            let z = ring.iter().copied().find(|&w| w != v && w != x && w != y).unwrap_or(x);
            let saved: SmallVec<[(u32, [u32; 4]); 8]> = faces.iter().map(|&i| (i, self.faces[i as usize])).collect();
            for &(i, f) in &saved { for &w in corners(&f) { self.at[w as usize].retain(|j| *j != i); } self.faces[i as usize] = [NONE; 4]; }
            let i = faces[0];
            self.faces[i as usize] = [x, y, z, NONE];
            for w in [x, y, z] { self.at[w as usize].push(i); }
            for key in self.face_keys(i) { near.entry(key).or_default().push(i); }
            if self.tangles(&ring[..], near) < now { return true; }
            for w in [x, y, z] { self.at[w as usize].retain(|j| *j != i); }
            for &(i, f) in &saved { self.faces[i as usize] = f; for &w in corners(&f) { self.at[w as usize].push(i); } }
        }
        false
    }

    /// Collapses v into w if the surface stays manifold. The faces at v must be triangles.
    fn merge(&mut self, v: u32, w: u32) -> bool {
        if self.locked.contains(&v) { return false; }
        let neighbours = |s: &Self, w: u32| { let mut out: SmallVec<[u32; 16]> = SmallVec::new(); for &i in &s.at[w as usize] { for &x in corners(&s.faces[i as usize]) { if x != w && !out.contains(&x) { out.push(x); } } } out };
        let faces = self.at[v as usize].clone();
        let (mine, theirs) = (neighbours(self, v), neighbours(self, w));
        let shared: SmallVec<[u32; 4]> = mine.iter().copied().filter(|x| theirs.contains(x)).collect();
        let gone = faces.iter().filter(|&&i| corners(&self.faces[i as usize]).contains(&w)).count();
        if gone != 2 || shared.len() != 2 || shared.iter().any(|&x| self.at[x as usize].len() < 4) { return false; }
        for &i in &faces {
            let t = self.faces[i as usize];
            for &x in corners(&t) { self.at[x as usize].retain(|j| *j != i); }
            if corners(&t).contains(&w) { self.faces[i as usize] = [NONE; 4]; continue; }
            let t = [0, 1, 2].map(|k| if t[k] == v { w } else { t[k] });
            self.faces[i as usize] = [t[0], t[1], t[2], NONE];
            for x in t { self.at[x as usize].push(i); }
        }
        true
    }

    /// Flips or splits edge (u, v) if it brings the surface closer; the edges around a change are added to `again`.
    fn improve(&mut self, u: u32, v: u32, again: &mut Vec<(u32, u32)>) {
        let tol = TOL * self.voxel;
        if self.locked.contains(&u) || self.locked.contains(&v) || self.at[u as usize].is_empty() || self.at[v as usize].is_empty() { return; }
        if self.off((self.p(u) + self.p(v)) * 0.5) > tol { self.open(u, v); }
        let Some((a, b, c, d)) = self.pair(u, v) else { return };
        let (pu, pv, pc, pd) = (self.p(u), self.p(v), self.p(c), self.p(d));
        let mid = (pu + pv) * 0.5;
        let now = self.off(mid).max(self.off((pu + pv + pc) / 3.0)).max(self.off((pu + pv + pd) / 3.0));
        if now <= tol || c == d { return; }
        // Flip to (c, d).
        let flipped = self.off((pc + pd) * 0.5).max(self.off((pc + pu + pd) / 3.0)).max(self.off((pd + pv + pc) / 3.0));
        let joined = self.at[c as usize].iter().any(|&i| corners(&self.faces[i as usize]).contains(&d));
        if flipped < 0.7 * now && !joined && self.faces_out([pc, pu, pd]) && self.faces_out([pd, pv, pc]) && !self.crossing(&[[(c, pc), (u, pu), (d, pd)], [(d, pd), (v, pv), (c, pc)]], &[u, v, c, d], &[a, b]) {
            self.set(a, [c, u, d]); self.set(b, [d, v, c]);
            self.changed.extend([u, v, c, d]);
            again.extend([(c, d), (c, u), (u, d), (d, v), (v, c)]);
            return;
        }
        // Split at the point the tangent planes around the edge agree on.
        if self.off(mid) <= tol { return; }
        let h = self.voxel;
        let planes: SmallVec<[(DVec3, DVec3); 6]> = [(pu + pv + pc) / 3.0, (pu + pv + pd) / 3.0, (pu + pc) * 0.5, (pc + pv) * 0.5, (pu + pd) * 0.5, (pd + pv) * 0.5].iter().filter_map(|&s| {
            let n = self.f.gradient(s, h * 1e-3).try_normalize()?;
            Some((s - n * self.f.eval(s) - mid, n))
        }).collect();
        if planes.is_empty() { return; }
        let w = (mid + solve_qef(&planes, DVec3::splat(-h), DVec3::splat(h))).as_vec3().as_dvec3();
        if self.off(w) > 0.7 * self.off(mid) { return; }
        let id = self.pos.len() as u32;
        let new = [[(u, pu), (id, w), (c, pc)], [(id, w), (v, pv), (c, pc)], [(v, pv), (id, w), (d, pd)], [(id, w), (u, pu), (d, pd)]];
        let area = |t: &[(u32, DVec3); 3]| (t[1].1 - t[0].1).cross(t[2].1 - t[0].1).length();
        if new.iter().any(|t| area(t) < 1e-3 * h * h || !self.faces_out(t.map(|x| x.1))) || self.crossing(&new, &[u, v, c, d], &[a, b]) { return; }
        self.pos.push(w.as_vec3()); self.at.push(SmallVec::new());
        let (e, f) = (self.faces.len() as u32, self.faces.len() as u32 + 1);
        self.faces.extend([[NONE - 1; 4]; 2]);
        for i in [e, f] { self.faces[i as usize] = [id, id, id, NONE]; }
        self.set(a, [u, id, c]); self.set(e, [id, v, c]); self.set(b, [v, id, d]); self.set(f, [id, u, d]);
        self.changed.extend([u, v, c, d, id]);
        again.extend([(u, id), (id, v), (id, c), (id, d), (u, c), (c, v), (v, d), (d, u)]);
        self.settle(id, again);
    }
}

/// `suspects`: vertices where surfaces could cross before any change here.
/// Returns the places where triangles still cross.
pub(crate) fn refine(m: &mut Mesh, f: &Field, voxel: f64, mut suspects: Vec<u32>, locked: HashSet<u32>) -> Vec<Vec3> {
    let key = |a: u32, b: u32| (a.min(b), a.max(b));
    let p = |v: u32| m.positions[v as usize].as_dvec3();
    // Edges of triangles that stray from the field; quads are flat and on it.
    let mut work: Vec<(u32, u32)> = (0..m.faces_len()).into_par_iter().flat_map_iter(|i| {
        let c = m.face_verts(i);
        let mut out: SmallVec<[(u32, u32); 3]> = SmallVec::new();
        if c.len() == 3 {
            let far = |q: DVec3| f.eval(q).abs() > TOL * voxel;
            let all = far((p(c[0]) + p(c[1]) + p(c[2])) / 3.0);
            for k in 0..3 { let (a, b) = (c[k], c[(k + 1) % 3]); if all || far((p(a) + p(b)) * 0.5) { out.push(key(a, b)); } }
        }
        out
    }).collect();
    let loose: Vec<u32> = (0..m.positions.len() as u32).into_par_iter().filter(|&v| f.eval(p(v)).abs() > TOL * voxel).collect();
    if work.is_empty() && loose.is_empty() && suspects.is_empty() { return vec![]; }
    let faces: Vec<[u32; 4]> = m.iter_faces().map(|c| [c[0], c[1], c[2], c.get(3).copied().unwrap_or(NONE)]).collect();
    let mut at: Vec<SmallVec<[u32; 8]>> = vec![SmallVec::new(); m.positions.len()];
    for (i, t) in faces.iter().enumerate() { for &v in corners(t) { at[v as usize].push(i as u32); } }
    let mut s = Surface { f, voxel, pos: std::mem::take(&mut m.positions), faces, at, changed: HashSet::new(), locked };
    let mut moved = Vec::new();
    for v in loose { s.settle(v, &mut moved); }
    work.extend(moved.into_iter().map(|(a, b)| key(a, b)));
    for _ in 0..8 {
        work.par_sort_unstable(); work.dedup();
        let mut again = Vec::new();
        for &(u, v) in &work { s.improve(u, v, &mut again); }
        // Changed edges may now let a held vertex move.
        let mut ends: Vec<u32> = work.iter().flat_map(|&(u, v)| [u, v]).collect();
        ends.par_sort_unstable(); ends.dedup();
        for v in ends { s.settle(v, &mut again); }
        if again.is_empty() { break; }
        work = again.into_iter().map(|(a, b)| key(a, b)).collect();
    }
    suspects.extend((0..s.pos.len() as u32).filter(|&v| s.changed.contains(&v)));
    let left = s.untangle(&suspects);
    m.face_offsets.clear(); m.face_offsets.push(0); m.corner_vert.clear();
    // Collapses leave unused vertices and deleted faces behind.
    let mut index = vec![NONE; s.pos.len()]; let mut positions = Vec::with_capacity(s.pos.len());
    for (v, p) in s.pos.iter().enumerate() { if !s.at[v].is_empty() { index[v] = positions.len() as u32; positions.push(*p); } }
    for t in s.faces.iter().filter(|t| t[0] != NONE) { m.corner_vert.extend(corners(t).iter().map(|&v| index[v as usize])); m.face_offsets.push(m.corner_vert.len() as u32); }
    m.positions = positions;
    left
}

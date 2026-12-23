//! Things that move while the shutter is open. Matrices are taken apart and blended as Cycles does (util/transform.h, Apache-2.0).
use crate::{bvh::*, geom::*, scene::Body};
use glam::{Affine3A, Mat3, Mat4, Quat, Vec3, Vec4};
use rayon::prelude::*;
use xen_core::{Mesh, block::Motion};

/// Turn, place and what is left of a matrix.
#[derive(Clone, Copy, Debug)]
pub struct Parts { turn: Quat, at: Vec3, rest: Mat3 }
impl Parts {
    fn new(m: &Mat4) -> Self {
        let a = Affine3A::from_mat4(*m); let full = Mat3::from(a.matrix3); let mut r = full;
        for _ in 0..100 { if r.determinant().abs() < 1e-30 { r = Mat3::IDENTITY; break; } let n = (r + r.inverse().transpose()) * 0.5; let off = (0..3).map(|k| (n.col(k) - r.col(k)).abs().max_element()).fold(0.0, f32::max); r = n; if off < 1e-6 { break; } }
        if r.determinant() < 0.0 { r = r * -1.0; } let turn = Quat::from_mat3(&r).normalize(); Self { turn, at: a.translation.into(), rest: Mat3::from_quat(turn).transpose() * full }
    }
    fn blend(&self, o: &Self, t: f32) -> Affine3A {
        let c = self.turn.dot(o.turn); let q = if c > 0.9995 { (self.turn * (1.0 - t) + o.turn * t).normalize() } else { let th = c.clamp(-1.0, 1.0).acos(); let p = (o.turn + self.turn * -c).normalize(); self.turn * (th * t).cos() + p * (th * t).sin() };
        let mut m = Affine3A::from_mat3(Mat3::from_quat(q) * (self.rest * (1.0 - t) + o.rest * t)); m.translation = self.at.lerp(o.at, t).into(); m
    }
}
/// The way of something over the times (frames from the scene's).
#[derive(Clone, Debug)]
pub struct Track { pub times: Vec<f32>, parts: Vec<Parts> }
fn at(times: &[f32], t: f32) -> (usize, f32) { let n = times.len(); let i = times.partition_point(|x| *x <= t).clamp(1, n - 1) - 1; let (a, b) = (times[i], times[i + 1]); (i, if b > a { ((t - a) / (b - a)).clamp(0.0, 1.0) } else { 0.0 }) }
impl Track {
    pub fn new(times: &[f32], m: &[Mat4]) -> Option<Self> {
        if times.len() < 2 || times.len() != m.len() || m.iter().any(|m| !m.is_finite()) { return None; } let mut parts: Vec<Parts> = m.iter().map(Parts::new).collect(); for i in 1..parts.len() { if parts[i].turn.dot(parts[i - 1].turn) < 0.0 { parts[i].turn = -parts[i].turn; } } Some(Self { times: times.to_vec(), parts })
    }
    /// Each key as numbers: turn (x, y, z, w), place, and the rest of the matrix by columns.
    pub fn numbers(&self) -> Vec<[f32; 16]> { self.parts.iter().map(|p| { let mut o = [0.0; 16]; o[..4].copy_from_slice(&p.turn.to_array()); o[4..7].copy_from_slice(&p.at.to_array()); o[7..].copy_from_slice(&p.rest.to_cols_array()); o }) .collect() }
    /// Moments close enough together that nothing turns by more than a tenth between two; with the largest turn.
    pub fn moments(&self) -> (Vec<f32>, f32) {
        let mut v = vec![]; let mut most = 0.0f32; for (w, t) in self.parts.windows(2).zip(self.times.windows(2)) { let turn = 2.0 * w[0].turn.dot(w[1].turn).abs().min(1.0).acos(); let n = (turn / 0.1).ceil().clamp(1.0, 64.0); most = most.max(turn / n); v.extend((0..n as usize).map(|k| t[0] + (t[1] - t[0]) * k as f32 / n)); } v.extend(self.times.last()); (v, most)
    }
    pub fn matrix(&self, t: f32) -> Affine3A { let (i, k) = at(&self.times, t); self.parts[i].blend(&self.parts[i + 1], k) }
    /// Everywhere a box gets to.
    pub fn sweep(&self, b: &Aabb) -> Aabb {
        let mut o = Aabb::EMPTY; for w in self.parts.windows(2) { let turn = 2.0 * w[0].turn.dot(w[1].turn).abs().min(1.0).acos(); let n = (turn / 0.1).ceil().clamp(1.0, 64.0) as usize; for k in 0..=n { let mut q = b.transform(&w[0].blend(&w[1], k as f32 / n as f32));
            // Between two of these, corners bulge out by the arc's height at most.
            let far = q.lo.abs().max(q.hi.abs()); let c = q.center(); let r = (q.hi - c).length() + (c - w[0].at.lerp(w[1].at, k as f32 / n as f32)).length(); let pad = Vec3::splat(r * (turn / n as f32).powi(2) * 0.125) + far * 1e-6; q.lo -= pad; q.hi += pad; o = o.join(q); } } o
    }
}
/// A shape that changes: its keys, and a tree for each stretch between two.
pub struct Bend { pub times: Vec<f32>, pub shapes: Shapes, trees: Vec<Bvh>, round: bool, pub bounds: Aabb }
pub enum Shapes { Mesh(Vec<Moved>), Hair(Vec<Vec<Segment>>) }
/// Triangles and corner normals at one time.
pub struct Moved { pub tris: Vec<[Vec3; 3]>, pub normals: Vec<Vec3> }
impl Bend {
    pub fn new(m: &Motion, body: &Body, mesh: &Mesh, strands: Option<&xen_core::Strands>) -> Option<Self> {
        let n = m.times.len(); if n < 2 || m.positions.len() != n { return None; }
        let (shapes, boxes): (_, Vec<Vec<Aabb>>) = match body {
            Body::Mesh(g) => {
                if m.positions.iter().any(|p| p.len() != mesh.positions.len()) { return None; }
                let keys: Vec<Moved> = m.positions.par_iter().map(|p| { let tris = g.corners.iter().map(|c| c.map(|c| p[mesh.corner_vert[c as usize] as usize])).collect(); let mut q = mesh.clone(); q.positions = p.to_vec(); Moved { tris, normals: q.corner_normals() } }).collect();
                let b = keys.windows(2).map(|w| w[0].tris.par_iter().zip(&w[1].tris).map(|(a, b)| { let mut x = Aabb::EMPTY; for p in a.iter().chain(b) { x.grow(*p); } x }).collect()).collect(); (Shapes::Mesh(keys), b)
            }
            Body::Balls(_) => return None,
            Body::Hair(h) => {
                let s = strands?; if m.positions.iter().any(|p| p.len() != s.points.len()) { return None; } let keys: Vec<Vec<Segment>> = m.positions.iter().map(|p| { let mut q = s.clone(); q.points = p.to_vec(); Hair::of(&q, h.round).segs }).collect(); if keys.iter().any(|k| k.len() != h.segs.len()) { return None; }
                let b = keys.windows(2).map(|w| w[0].par_iter().zip(&w[1]).map(|(a, b)| a.bounds().join(b.bounds())).collect()).collect(); (Shapes::Hair(keys), b)
            }
        };
        let trees: Vec<Bvh> = boxes.par_iter().map(|b| Bvh::boxes(b)).collect(); let bounds = trees.iter().fold(Aabb::EMPTY, |a, t| a.join(t.bounds)); Some(Self { times: m.times.clone(), shapes, trees, bounds, round: matches!(body, Body::Hair(h) if h.round) })
    }
    pub fn tri(&self, i: u32, t: f32) -> [Vec3; 3] { let Shapes::Mesh(k) = &self.shapes else { return [Vec3::ZERO; 3] }; let (s, f) = at(&self.times, t); let (a, b) = (&k[s].tris[i as usize], &k[s + 1].tris[i as usize]); [0, 1, 2].map(|j| a[j].lerp(b[j], f)) }
    pub fn normal(&self, corner: u32, t: f32) -> Vec3 { let Shapes::Mesh(k) = &self.shapes else { return Vec3::ZERO }; let (s, f) = at(&self.times, t); k[s].normals[corner as usize].lerp(k[s + 1].normals[corner as usize], f) }
    pub fn segment(&self, i: u32, t: f32) -> Segment { let Shapes::Hair(k) = &self.shapes else { return Segment([Vec4::ZERO; 4]) }; let (s, f) = at(&self.times, t); let (a, b) = (&k[s][i as usize].0, &k[s + 1][i as usize].0); Segment([0, 1, 2, 3].map(|j| a[j].lerp(b[j], f))) }
    pub fn tree(&self, t: f32) -> &Bvh { &self.trees[at(&self.times, t).0] }
    #[inline] pub fn test(&self, i: u32, r: &Ray, tmax: f32) -> Option<RawHit> { let (t, u, v) = match &self.shapes { Shapes::Mesh(_) => { let [a, b, c] = self.tri(i, r.time); tri(r, tmax, a, b, c)? } Shapes::Hair(_) if self.round => crate::round::thick(r, tmax, &self.segment(i, r.time))?, Shapes::Hair(_) => ribbon(r, tmax, &self.segment(i, r.time))? }; Some(RawHit { t, u, v, prim: i }) }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn matrices_come_back_and_half_turns_stay_rigid() {
        let a = Mat4::from_scale_rotation_translation(Vec3::new(1.0, -2.0, 0.5), Quat::from_rotation_x(0.4), Vec3::new(1.0, 2.0, 3.0)); let b = Mat4::from_scale_rotation_translation(Vec3::new(1.0, -2.0, 0.5), Quat::from_rotation_z(1.0) * Quat::from_rotation_x(0.4), Vec3::new(3.0, 2.0, 3.0));
        let t = Track::new(&[-0.5, 0.5], &[a, b]).unwrap(); for (x, m) in [(-0.5, a), (0.5, b)] { assert!((Mat4::from(t.matrix(x)).to_cols_array().iter().zip(m.to_cols_array()).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max)) < 1e-4); }
        let mid = t.matrix(0.0); assert!((mid.matrix3.determinant() + 1.0).abs() < 1e-3 && (mid.translation.x - 2.0).abs() < 1e-5); let b = t.sweep(&Aabb { lo: Vec3::splat(-1.0), hi: Vec3::splat(1.0) }); for k in 0..50 { let m = t.matrix(k as f32 / 49.0 - 0.5); for c in 0..8 { let p = m.transform_point3(Vec3::new((c & 1) as f32 * 2.0 - 1.0, (c >> 1 & 1) as f32 * 2.0 - 1.0, (c >> 2) as f32 * 2.0 - 1.0)); assert!(p.cmpge(b.lo).all() && p.cmple(b.hi).all()); } }
    }
}

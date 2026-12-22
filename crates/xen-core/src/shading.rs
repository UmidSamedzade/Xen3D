//! Shading normals as Blender 5.2 computes them (checked against its output).
//!
//! Face normals are summed in f32 and angles come from a quick arc cosine: with exact ones, slivers and custom normals stored relative to Blender's
//! would come out different.
use crate::{topology::NONE, *};
use rayon::prelude::*;

/// The quick arc cosine of OpenImageIO's fmath.h (Copyright Contributors to the OpenImageIO project, BSD-3-Clause), good to about 1e-4.
pub fn acos(x: f32) -> f32 { let m = x.abs().min(1.0); let a = (1.0 - m).sqrt() * (std::f32::consts::FRAC_PI_2 + m * (-0.213_300_99 + m * (0.077_980_48 + m * -0.021_640_95))); if x < 0.0 { std::f32::consts::PI - a } else { a } }
/// Divides by the length (glam multiplies by its reciprocal). The last bit matters where two edges are opposite: the arc cosine is steep there.
pub fn unit(v: Vec3) -> Vec3 { let l = v.length_squared(); if l > 1e-35 { v / l.sqrt() } else { Vec3::ZERO } }
/// Newell's sum in f32 throughout; +Z for a face without area.
pub fn face_normal(m: &Mesh, f: usize) -> Vec3 {
    let v = m.face_verts(f); let p = |i: usize| m.positions[v[i] as usize]; let Some(last) = v.len().checked_sub(1) else { return Vec3::Z }; let mut n = Vec3::ZERO; let mut a = p(last);
    for i in 0..v.len() { let b = p(i); n += Vec3::new((a.y - b.y) * (a.z + b.z), (a.z - b.z) * (a.x + b.x), (a.x - b.x) * (a.y + b.y)); a = b; }
    let u = unit(n); if u == Vec3::ZERO { Vec3::Z } else { u }
}

struct Around<'a> { m: &'a Mesh, face: Vec<u32>, fnorm: Vec<Vec3>, start: Vec<u32>, items: Vec<u32> }
impl<'a> Around<'a> {
    fn new(m: &'a Mesh) -> Self {
        let fnorm = (0..m.faces_len()).into_par_iter().with_min_len(1024).map(|f| face_normal(m, f)).collect(); let mut start = vec![0u32; m.verts_len() + 1]; for &v in &m.corner_vert { start[v as usize + 1] += 1; } for i in 1..start.len() { start[i] += start[i - 1]; }
        let mut at = start.clone(); let mut items = vec![0u32; m.corners_len()]; for (c, &v) in m.corner_vert.iter().enumerate() { items[at[v as usize] as usize] = c as u32; at[v as usize] += 1; } Self { m, face: m.corner_faces(), fnorm, start, items }
    }
    /// The vertex's corners, ascending.
    fn row(&self, v: usize) -> &[u32] { &self.items[self.start[v] as usize..self.start[v + 1] as usize] }
    fn next(&self, c: u32) -> u32 { let f = self.face[c as usize] as usize; if c + 1 == self.m.face_offsets[f + 1] { self.m.face_offsets[f] } else { c + 1 } }
    fn prev(&self, c: u32) -> u32 { let f = self.face[c as usize] as usize; if c == self.m.face_offsets[f] { self.m.face_offsets[f + 1] - 1 } else { c - 1 } }
    /// The face normal weighted by the corner's angle.
    fn part(&self, c: u32) -> Vec3 { let p = |c: u32| self.m.positions[self.m.corner_vert[c as usize] as usize]; let o = p(c); self.fnorm[self.face[c as usize] as usize] * acos(unit(p(self.next(c)) - o).dot(unit(p(self.prev(c)) - o))) }
    fn vertex(&self, v: usize) -> Vec3 { unit(self.row(v).iter().map(|&c| self.part(c)).sum()) }
}
/// See [`Mesh::vertex_normals`].
pub fn vertex_normals(m: &Mesh) -> Vec<Vec3> {
    let a = Around::new(m); (0..m.verts_len()).into_par_iter().with_min_len(1024).map(|v| { let n = a.vertex(v); if n != Vec3::ZERO { return n; } let p = unit(m.positions[v]); if p == Vec3::ZERO { Vec3::Z } else { p } }).collect()
}
/// See [`Mesh::corner_normals`]; this leaves "custom_normal" out.
pub fn automatic(m: &Mesh) -> Vec<Vec3> {
    let (sf, se) = (m.bools("sharp_face", Domain::Face).filter(|s| s.contains(&true)), m.bools("sharp_edge", Domain::Edge).filter(|s| s.contains(&true))); let a = Around::new(m); let own = |c: u32| a.fnorm[a.face[c as usize] as usize]; let or_own = |n: Vec3, c: u32| if n == Vec3::ZERO { own(c) } else { n };
    if sf.is_none() && se.is_none() { let v: Vec<Vec3> = (0..m.verts_len()).into_par_iter().with_min_len(1024).map(|v| a.vertex(v)).collect(); return m.corner_vert.par_iter().with_min_len(4096).enumerate().map(|(c, &x)| or_own(v[x as usize], c as u32)).collect(); }
    let flat = |c: u32| sf.is_some_and(|s| s[a.face[c as usize] as usize]); if sf.is_some_and(|s| !s.contains(&false)) { return (0..m.corners_len() as u32).into_par_iter().with_min_len(4096).map(own).collect(); }
    let ec = m.edge_corners();
    // The corner across the edge that starts at corner c, or NONE where shading breaks: sharp, open, non-manifold or badly wound edges.
    let twin = |c: u32| { let e = m.corner_edge[c as usize] as usize; let ([x, y], n) = ec[e]; if n != 2 || se.is_some_and(|s| s[e]) || m.corner_vert[x as usize] == m.corner_vert[y as usize] || flat(x) || flat(y) { NONE } else if x == c { y } else { x } };
    let left = |c: u32| { let t = twin(c); if t == NONE { NONE } else { a.next(t) } }; let right = |c: u32| twin(a.prev(c));
    // Vertex by vertex, each fan of corners once.
    let fans: Vec<Vec3> = (0..m.verts_len()).into_par_iter().with_min_len(512).flat_map_iter(|v| {
        let row = a.row(v); let mut out: SmallVec<[Vec3; 8]> = SmallVec::from_elem(Vec3::ZERO, row.len()); let mut done: SmallVec<[bool; 16]> = SmallVec::from_elem(false, row.len()); let mut fan: SmallVec<[u32; 16]> = SmallVec::new();
        for i in 0..row.len() {
            if done[i] { continue; } let c = row[i]; if flat(c) { out[i] = own(c); done[i] = true; continue; }
            let mut s = c; let mut closed = false; loop { let l = left(s); if l == NONE { break; } if l == c { closed = true; break; } s = l; }
            fan.clear(); let mut k = s; loop { fan.push(k); let r = right(k); if r == NONE || r == s { break; } k = r; }
            // Round a whole vertex Blender adds in face order; where faces fold back on each other the order shows.
            if closed { fan.sort_unstable(); } let n = unit(fan.iter().map(|&c| a.part(c)).sum()); for &c in &fan { if let Ok(j) = row.binary_search(&c) { out[j] = or_own(n, c); done[j] = true; } }
        }
        out
    }).collect();
    let mut o = vec![Vec3::ZERO; m.corners_len()]; for (&c, n) in a.items.iter().zip(fans) { o[c as usize] = n; } o
}

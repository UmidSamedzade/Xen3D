//! Blender keeps custom corner normals as two 16-bit numbers relative to the smooth fan the corner belongs to. This turns them into vectors.
//!
//! A fan is a run of corners around a vertex joined by smooth edges. Its frame: `n`, the fan's automatic normal; `r`, the direction of the edge where the
//! run starts, made perpendicular to `n`; and `n x r`. The first number scales the angle from `n` by the fan's mean edge angle (or the rest of the
//! turn, when negative), the second scales the turn about `n` by the angle between the fan's first and last edge. Checked against Blender's output.
use rayon::prelude::*;
use xen_core::{Domain, Mesh, Vec3};
use std::f32::consts::TAU;

/// The quick arc cosine of OpenImageIO's fmath.h (BSD-3-Clause), good to about 1e-4. Blender's results show the same error, so exact ones would not match.
fn acos(x: f32) -> f32 { let m = x.abs().min(1.0); let a = (1.0 - m).sqrt() * (std::f32::consts::FRAC_PI_2 + m * (-0.213_300_99 + m * (0.077_980_48 + m * -0.021_640_95))); if x < 0.0 { std::f32::consts::PI - a } else { a } }

/// Face normals by Newell's sum in f32 throughout, as Blender 5.2 has them: on slivers the rounding shows, and the stored numbers are relative to Blender's own rounded normals.
fn face_normal(m: &Mesh, f: usize) -> Vec3 {
    let p = |i: usize| m.positions[m.corner_vert[m.face_offsets[f] as usize + i] as usize]; let k = m.face(f).len();
    let mut n = Vec3::ZERO; let mut a = p(k - 1);
    for i in 0..k { let b = p(i); n += Vec3::new((a.y - b.y) * (a.z + b.z), (a.z - b.z) * (a.x + b.x), (a.x - b.x) * (a.y + b.y)); a = b; }
    let l = n.length_squared(); if l > 1e-35 { n / l.sqrt() } else { Vec3::Z }
}

/// Divides by the length (glam multiplies by its reciprocal). The last bit matters where two edges are opposite: the arc cosine is steep there.
fn unit(v: Vec3) -> Vec3 { let l = v.length_squared(); if l > 1e-35 { v / l.sqrt() } else { Vec3::ZERO } }

const NONE: u32 = u32::MAX;

/// Object-space normals; zero where the stored pair is (0, 0), which means "automatic".
pub fn decode(m: &Mesh, data: &[[i16; 2]]) -> Vec<Vec3> {
    let nc = m.corners_len(); if data.len() != nc || data.iter().all(|d| *d == [0, 0]) { return vec![Vec3::ZERO; nc]; }
    fans(m, Some(data))
}
/// The automatic normal of every corner, computed as Blender does. (`Mesh::corner_normals` uses exact angles and differs by up to 1e-4.)
///
/// Without any sharp edge or face Blender shows plain vertex normals, which also blend across badly wound and non-manifold edges.
pub fn automatic(m: &Mesh) -> Vec<Vec3> {
    if m.bools("sharp_face", Domain::Face).is_some_and(|s| s.contains(&true)) || m.bools("sharp_edge", Domain::Edge).is_some_and(|s| s.contains(&true)) { return fans(m, None); }
    let mut sum = vec![Vec3::ZERO; m.verts_len()]; let p = |c: usize| m.positions[m.corner_vert[c] as usize];
    for f in 0..m.faces_len() { let r = m.face(f); let n = face_normal(m, f); for c in r.clone() { let (a, b) = (if c == r.start { r.end - 1 } else { c - 1 }, if c + 1 == r.end { r.start } else { c + 1 }); sum[m.corner_vert[c] as usize] += n * acos(unit(p(a) - p(c)).dot(unit(p(b) - p(c)))); } }
    m.corner_vert.iter().map(|&v| { let n = unit(sum[v as usize]); if n == Vec3::ZERO { unit(m.positions[v as usize]) } else { n } }).collect()
}

fn fans(m: &Mesh, data: Option<&[[i16; 2]]>) -> Vec<Vec3> {
    let nc = m.corners_len();
    let faces = m.corner_faces(); let fnorm: Vec<Vec3> = (0..m.faces_len()).into_par_iter().with_min_len(1024).map(|f| face_normal(m, f)).collect();
    let (sf, se) = (m.bools("sharp_face", Domain::Face), m.bools("sharp_edge", Domain::Edge));
    let flat = |c: u32| sf.is_some_and(|s| s[faces[c as usize] as usize]);
    let next = |c: u32| { let r = m.face(faces[c as usize] as usize); if c as usize + 1 == r.end { r.start as u32 } else { c + 1 } };
    let prev = |c: u32| { let r = m.face(faces[c as usize] as usize); if c as usize == r.start { r.end as u32 - 1 } else { c - 1 } };
    let vert = |c: u32| m.corner_vert[c as usize]; let pos = |v: u32| m.positions[v as usize];
    let ec = m.edge_corners();
    // The corner across the edge that starts at corner `e`, or NONE when the edge is not smooth.
    let twin = |e: u32| -> u32 {
        let k = m.corner_edge[e as usize] as usize; let ([a, b], n) = ec[k];
        if n != 2 || se.is_some_and(|s| s[k]) || vert(a) == vert(b) || flat(a) || flat(b) { return NONE; }
        if a == e { b } else { a }
    };
    // Around the vertex: over this corner's outgoing edge, and over its incoming one.
    let left = |c: u32| { let t = twin(c); if t == NONE { NONE } else { next(t) } };
    let right = |c: u32| twin(prev(c));
    let out_edge = |c: u32| unit(pos(vert(next(c))) - pos(vert(c))); let in_edge = |c: u32| unit(pos(vert(prev(c))) - pos(vert(c)));
    let angle = |a: Vec3, b: Vec3| acos(a.dot(b));
    let one = |c: u32| -> Vec3 {
        let d = data.map_or([0, 0], |d| d[c as usize]); if data.is_some() && d == [0, 0] { return Vec3::ZERO; }
        if data.is_none() && flat(c) { return fnorm[faces[c as usize] as usize]; }
        // Walk to the start of the fan; a closed fan starts at its lowest corner.
        let (mut start, mut low, mut closed) = (c, c, false); let mut steps = 0;
        loop { let l = left(start); if l == NONE { break; }
            if l == c { closed = true; break; } start = l; low = low.min(l); steps += 1;
            if steps > nc { return Vec3::ZERO; } }
        if closed { start = low; }
        let r0 = out_edge(start); let (mut sum, mut turn, mut n) = (Vec3::ZERO, 0.0f32, 0u32); let last; let mut edges: smallvec::SmallVec<[Vec3; 8]> = smallvec::smallvec![];
        if !closed { edges.push(r0); }
        let mut parts: smallvec::SmallVec<[(u32, Vec3); 8]> = smallvec::smallvec![];
        let mut k = start;
        loop {
            let (a, b) = (out_edge(k), in_edge(k)); let part = fnorm[faces[k as usize] as usize] * angle(a, b); sum += part; if closed { parts.push((k, part)); } edges.push(b); n += 1;
            let r = right(k); if r == NONE || r == start || n as usize > nc { last = b; break; } k = r;
        }
        // Round a whole vertex Blender adds in face order; where faces fold back on each other the order shows.
        if closed { parts.sort_unstable_by_key(|p| p.0); sum = parts.iter().map(|p| p.1).sum(); }
        let nor = { let u = unit(sum); if u == Vec3::ZERO { fnorm[faces[c as usize] as usize] } else { u } };
        if data.is_none() { return nor; }
        let (dr, dl) = (nor.dot(r0), nor.dot(last)); if dr.abs() >= 1.0 - 1e-4 || dl.abs() >= 1.0 - 1e-4 { return Vec3::ZERO; }
        // A fan that goes all the way round and ends at the edge it started from counts that edge once.
        if !closed && m.corner_edge[prev(k) as usize] == m.corner_edge[start as usize] { edges.pop(); }
        for e in &edges { turn += angle(*e, nor); }
        let alpha = turn / edges.len() as f32; let r = unit(r0 - nor * dr); let o = unit(nor.cross(r));
        let beta = if closed { TAU } else { let l = unit(last - nor * dl); let x = r.dot(l); if x < 1.0 - 1e-4 { let b = acos(x); if o.dot(l) < 0.0 { TAU - b } else { b } } else { TAU } };
        let part = |v: i16, full: f32| { let f = v as f32 / i16::MAX as f32; (if f > 0.0 { full } else { TAU - full }) * f };
        let (a, b) = (part(d[0], alpha), part(d[1], beta)); (nor * a.cos() + (r * b.cos() + o * b.sin()) * a.sin()).normalize_or_zero()
    };
    (0..nc as u32).into_par_iter().with_min_len(512).map(one).collect()
}

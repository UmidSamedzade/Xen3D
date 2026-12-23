//! Blender keeps custom corner normals as two 16-bit numbers relative to the smooth fan the corner belongs to. This turns them into vectors.
//!
//! A fan is a run of corners around a vertex joined by smooth edges. Its frame: `n`, the fan's automatic normal; `r`, the direction of the edge where the
//! run starts, made perpendicular to `n`; and `n x r`. The first number scales the angle from `n` by the fan's mean edge angle (or the rest of the
//! turn, when negative), the second scales the turn about `n` by the angle between the fan's first and last edge. Checked against Blender's output.
use rayon::prelude::*;
use xen_core::{Domain, Mesh, Vec3, shading::{acos, face_normal, unit}};
use std::f32::consts::TAU;

const NONE: u32 = u32::MAX;

/// The frame of a corner's fan and the two angles that the numbers scale.
struct Fan { n: Vec3, r: Vec3, o: Vec3, alpha: f32, beta: f32 }

/// Object-space normals; zero where the stored pair is (0, 0), which means "automatic".
pub fn decode(m: &Mesh, data: &[[i16; 2]]) -> Vec<Vec3> {
    let nc = m.corners_len(); if data.len() != nc || data.iter().all(|d| *d == [0, 0]) { return vec![Vec3::ZERO; nc]; }
    fans(m, |c| data[c as usize] != [0, 0], |c, f| {
        let d = data[c as usize]; let Some(f) = f else { return Vec3::ZERO }; let part = |v: i16, full: f32| { let f = v as f32 / i16::MAX as f32; (if f > 0.0 { full } else { TAU - full }) * f };
        let (a, b) = (part(d[0], f.alpha), part(d[1], f.beta)); (f.n * a.cos() + (f.r * b.cos() + f.o * b.sin()) * a.sin()).normalize_or_zero()
    })
}
/// The stored pairs of these normals; (0, 0) for a zero vector and for one along the automatic normal.
pub fn encode(m: &Mesh, normals: &[Vec3]) -> Vec<[i16; 2]> {
    let nc = m.corners_len(); if normals.len() != nc || normals.iter().all(|n| *n == Vec3::ZERO) { return vec![[0, 0]; nc]; }
    fans(m, |c| normals[c as usize] != Vec3::ZERO, |c, f| {
        let Some(f) = f else { return [0, 0] }; let v = normals[c as usize].normalize_or_zero(); let part = |a: f32, full: f32| { let f = if a <= full { a / full } else { (a - TAU) / (TAU - full) }; (f * i16::MAX as f32).round() as i16 };
        let (s, k) = (v - f.n * v.dot(f.n), v.dot(f.n)); if s.length_squared() < 1e-12 && k > 0.0 { return [0, 0]; }
        let b = s.dot(f.o).atan2(s.dot(f.r)); [part(s.length().atan2(k), f.alpha), part(if b < 0.0 { b + TAU } else { b }, f.beta)]
    })
}
/// Calls `each` for every corner that `wanted` picks with its fan; None where the fan has no frame.
fn fans<T: Send + Default + Clone>(m: &Mesh, wanted: impl Fn(u32) -> bool + Sync, each: impl Fn(u32, Option<Fan>) -> T + Sync) -> Vec<T> {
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
    let one = |c: u32| -> Option<Fan> {
        // Walk to the start of the fan; a closed fan starts at its lowest corner.
        let (mut start, mut low, mut closed) = (c, c, false); let mut steps = 0;
        loop { let l = left(start); if l == NONE { break; }
            if l == c { closed = true; break; } start = l; low = low.min(l); steps += 1;
            if steps > nc { return None; } }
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
        let (dr, dl) = (nor.dot(r0), nor.dot(last)); if dr.abs() >= 1.0 - 1e-4 || dl.abs() >= 1.0 - 1e-4 { return None; }
        // A fan that goes all the way round and ends at the edge it started from counts that edge once.
        if !closed && m.corner_edge[prev(k) as usize] == m.corner_edge[start as usize] { edges.pop(); }
        for e in &edges { turn += angle(*e, nor); }
        let alpha = turn / edges.len() as f32; let r = unit(r0 - nor * dr); let o = unit(nor.cross(r));
        let beta = if closed { TAU } else { let l = unit(last - nor * dl); let x = r.dot(l); if x < 1.0 - 1e-4 { let b = acos(x); if o.dot(l) < 0.0 { TAU - b } else { b } } else { TAU } };
        Some(Fan { n: nor, r, o, alpha, beta })
    };
    (0..nc as u32).into_par_iter().with_min_len(512).map(|c| if wanted(c) { each(c, one(c)) } else { T::default() }).collect()
}

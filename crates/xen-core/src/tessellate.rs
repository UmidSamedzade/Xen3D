//! Polygon triangulation: [`ear_clip`] for the single loop of a face, [`Cdt`] (constrained Delaunay) for outlines with holes, overlaps and crossings.
use crate::{topology::{EdgeMap, NONE}, *};
use rayon::prelude::*;
use std::collections::HashMap;

pub fn orient(a: DVec2, b: DVec2, c: DVec2) -> f64 { let k = |p: DVec2| robust::Coord { x: p.x, y: p.y }; robust::orient2d(k(a), k(b), k(c)) }
/// Over 0 when d lies inside the circle through a, b, c (counter-clockwise).
fn in_circle(a: DVec2, b: DVec2, c: DVec2, d: DVec2) -> f64 { let k = |p: DVec2| robust::Coord { x: p.x, y: p.y }; robust::incircle(k(a), k(b), k(c), k(d)) }

/// A face's corners in its own plane; counter-clockwise seen along the normal.
pub fn project(pts: &[Vec3]) -> Vec<DVec2> {
    let n = newell(pts.iter().copied()).normalize_or(DVec3::Z); let (u, v) = n.any_orthonormal_pair(); let o = pts.first().map(|p| p.as_dvec3()).unwrap_or_default();
    pts.iter().map(|p| { let p = p.as_dvec3() - o; DVec2::new(p.dot(u), p.dot(v)) }).collect()
}

/// A face's corners in f32 in its own plane, rounded as Blender rounds them: that decides which corners of a straight run count as straight.
fn flat(p: &[Vec3]) -> Vec<Vec2> {
    let mut n = Vec3::ZERO; let mut a = p.last().copied().unwrap_or_default(); for &b in p { n += Vec3::new((a.y - b.y) * (a.z + b.z), (a.z - b.z) * (a.x + b.x), (a.x - b.x) * (a.y + b.y)); a = b; }
    let l = n.x * n.x + n.y * n.y + n.z * n.z; let n = if l > 1e-35 { n * (1.0 / l.sqrt()) } else { Vec3::Z }; let d = n.x * n.x + n.y * n.y;
    let (u, w) = if d > f32::EPSILON { let d = 1.0 / d.sqrt(); let u = Vec2::new(n.y * d, -n.x * d); (u.extend(0.0), Vec3::new(-n.z * u.y, n.z * u.x, n.x * u.y - n.y * u.x)) } else { (Vec3::X * if n.z >= 0.0 { 1.0 } else { -1.0 }, Vec3::Y) };
    let on = |e: Vec3, x: Vec3| (e.x * x.x + e.y * x.y) + e.z * x.z; p.iter().map(|x| Vec2::new(on(u, *x), on(w, *x))).collect()
}

/// A set of numbers below n that finds the next member in either direction in a few steps.
struct Set { levels: Vec<Vec<u64>> }
impl Set {
    fn new(n: usize) -> Self { let mut levels = vec![vec![0u64; n.div_ceil(64).max(1)]]; while levels[levels.len() - 1].len() > 1 { let k = levels[levels.len() - 1].len().div_ceil(64); levels.push(vec![0; k]); } Self { levels } }
    fn put(&mut self, i: u32, on: bool) { let mut i = i as usize; for l in &mut self.levels { let w = &mut l[i / 64]; let bit = 1u64 << (i % 64); if on { *w |= bit; } else { *w &= !bit; if *w != 0 { return; } } i /= 64; } }
    /// The first member from i on, going round.
    fn after(&self, i: u32) -> Option<u32> { self.up(i as usize).or_else(|| self.up(0)) }
    /// The first member from i back, going round.
    fn before(&self, i: u32) -> Option<u32> { self.down(i as usize).or_else(|| self.down(self.levels[0].len() * 64 - 1)) }
    fn up(&self, mut i: usize) -> Option<u32> {
        for h in 0..self.levels.len() {
            let l = &self.levels[h]; if i / 64 >= l.len() { return None; } let w = l[i / 64] & (!0u64 << (i % 64));
            if w != 0 { i = i / 64 * 64 + w.trailing_zeros() as usize; for l in self.levels[..h].iter().rev() { i = i * 64 + l[i].trailing_zeros() as usize; } return Some(i as u32); } i = i / 64 + 1;
        } None
    }
    fn down(&self, mut i: usize) -> Option<u32> {
        for h in 0..self.levels.len() {
            let l = &self.levels[h]; let w = l[i / 64] & (!0u64 >> (63 - i % 64));
            if w != 0 { i = i / 64 * 64 + 63 - w.leading_zeros() as usize; for l in self.levels[..h].iter().rev() { i = i * 64 + 63 - l[i].leading_zeros() as usize; } return Some(i as u32); } if i / 64 == 0 { return None; } i = i / 64 - 1;
        } None
    }
}

/// Triangulates one counter-clockwise loop as Blender does. Always n - 2 triangles, even for degenerate input. About n log n.
pub fn ear_clip(q: &[DVec2]) -> Vec<[u32; 3]> { clip(q, |a, b, c| orient(q[a as usize], q[b as usize], q[c as usize])) }
/// [`ear_clip`] for a face in 3D.
fn clip_face(p: &[Vec3]) -> Vec<[u32; 3]> { let q = flat(p); let d: Vec<DVec2> = q.iter().map(|p| p.as_dvec2()).collect(); clip(&d, |a, b, c| { let [a, b, c] = [a, b, c].map(|i| q[i as usize]); ((a.x - c.x) * (b.y - c.y) - (a.y - c.y) * (b.x - c.x)) as f64 }) }
/// The order of the cuts was measured on Blender 5.2.1 (tests/make_ngons.py). After a cut the search goes on one corner further along, so that every
/// second corner goes. Where that one is reflex or straight and the one behind it is no ear, the search turns round; and whenever that one was reflex
/// or straight the next cut is looked for on the other side of this one, going the other way.
fn clip(q: &[DVec2], area: impl Fn(u32, u32, u32) -> f64) -> Vec<[u32; 3]> {
    let n = q.len(); if n < 3 { return vec![]; } if n == 3 { return vec![[0, 1, 2]]; }
    let mut next: Vec<u32> = (0..n as u32).map(|i| (i + 1) % n as u32).collect(); let mut prev: Vec<u32> = (0..n as u32).map(|i| (i + n as u32 - 1) % n as u32).collect();
    let sign = |a: u32, b: u32, c: u32| { let v = area(a, b, c); (v > 0.0) as i8 - (v < 0.0) as i8 }; let mut turn: Vec<i8> = (0..n as u32).map(|i| sign(prev[i as usize], i, next[i as usize])).collect(); let mut alive = vec![true; n];
    // Only reflex and straight corners can block an ear: keep those in a grid. From 32 corners on they must also lie in the ear's bounding box, which
    // tells apart degenerate ears (measured).
    let small = n < 32;
    let (lo, hi) = q.iter().fold((q[0], q[0]), |(a, b), p| (a.min(*p), b.max(*p))); let side = ((turn.iter().filter(|t| **t <= 0).count() as f64).sqrt() as usize).clamp(1, if small { 1 } else { 1024 }); let size = (hi - lo).max(DVec2::splat(f64::MIN_POSITIVE));
    let cell = |p: DVec2| { let c = ((p - lo) / size * side as f64).as_uvec2(); (c.x.min(side as u32 - 1) as usize, c.y.min(side as u32 - 1) as usize) };
    let mut grid: Vec<Vec<u32>> = vec![vec![]; side * side]; for i in 0..n { if turn[i] <= 0 { let (x, y) = cell(q[i]); grid[y * side + x].push(i as u32); } }
    let (mut ears, mut straight, mut convex) = (Set::new(n), Set::new(n), Set::new(n)); for (i, t) in turn.iter().enumerate() { if *t == 0 { straight.put(i as u32, true); } if *t > 0 { convex.put(i as u32, true); } }
    // What blocks corner i: Ok for an ear, Err(NONE) when it is not convex. Blockers only ever go away, so a blocked corner waits for its blocker.
    let test = |i: u32, prev: &[u32], next: &[u32], turn: &[i8], alive: &[bool], grid: &mut [Vec<u32>], held: u32| -> std::result::Result<(), u32> {
        if turn[i as usize] <= 0 { return Err(NONE); } let (a, c) = (prev[i as usize], next[i as usize]); let (pa, pb, pc) = (q[a as usize], q[i as usize], q[c as usize]);
        let (b0, b1) = (pa.min(pb).min(pc), pa.max(pb).max(pc)); let inside = |v: u32| v != a && v != i && v != c && (small || (q[v as usize].cmpge(b0).all() && q[v as usize].cmple(b1).all())) && area(a, i, v) >= 0.0 && area(i, c, v) >= 0.0 && area(c, a, v) >= 0.0; if held != NONE && alive[held as usize] && turn[held as usize] <= 0 && inside(held) { return Err(held); }
        let ((x0, y0), (x1, y1)) = (cell(b0), cell(b1)); let step = size.y / side as f64;
        for y in y0..=y1 {
            // Of a long thin triangle only the cells it passes through.
            let (x0, x1) = if (x1 - x0) * (y1 - y0) < 8 { (x0, x1) } else {
                let (l, h) = (lo.y + step * (y as f64 - 0.01), lo.y + step * (y as f64 + 1.01)); let (mut u, mut w) = (f64::INFINITY, f64::NEG_INFINITY);
                for (p, r) in [(pa, pb), (pb, pc), (pc, pa)] { let (p, r) = if p.y <= r.y { (p, r) } else { (r, p) }; if r.y < l || p.y > h { continue; } let at = |t: f64| if r.y > p.y { p.x + (r.x - p.x) * ((t - p.y) / (r.y - p.y)).clamp(0.0, 1.0) } else { p.x }; for x in [at(l), at(h), if r.y <= h { r.x } else { at(h) }, if p.y >= l { p.x } else { at(l) }] { u = u.min(x); w = w.max(x); } }
                if u > w { continue; } (cell(DVec2::new(u, lo.y)).0.saturating_sub(1).max(x0), (cell(DVec2::new(w, lo.y)).0 + 1).min(x1)) };
            for x in x0..=x1 { let g = &mut grid[y * side + x]; let mut k = 0; while k < g.len() {
            let v = g[k]; if !alive[v as usize] || turn[v as usize] > 0 { g.swap_remove(k); continue; } k += 1;
            if inside(v) { return Err(v); }
        } } } Ok(())
    };
    let mut waiting: Vec<Vec<u32>> = vec![vec![]; n]; let mut held = vec![NONE; n]; let mut todo: Vec<u32> = (0..n as u32).collect(); let mut out = Vec::with_capacity(n - 2); let mut ahead = true; let mut last: Option<(u32, u32)> = None;
    while out.len() < n - 3 {
        while let Some(i) = todo.pop() { if !alive[i as usize] { continue; } let r = test(i, &prev, &next, &turn, &alive, &mut grid, held[i as usize]); ears.put(i, r.is_ok()); if let Err(b) = r && b != NONE && b != held[i as usize] { waiting[b as usize].push(i); held[i as usize] = b; } }
        let (mut s, mut up, mut far, mut back) = (0, true, 0, false);
        if let Some((a, c)) = last {
            let go = |i: u32| if ahead { next[i as usize] } else { prev[i as usize] }; s = go(if ahead { c } else { a }); far = s; up = ahead; back = !ahead; let t = go(s);
            if turn[s as usize] <= 0 { if ears.up(t as usize) != Some(t) { far = t; up = !up; back = false; } ahead = !ahead; }
        }
        // With no ear left (a loop that crosses or touches itself) a straight corner goes, else a convex one, else whatever is there.
        let i = (if up { ears.after(s) } else { ears.before(s) }).or_else(|| if back { straight.before(far) } else { straight.after(far) }).or_else(|| if back { convex.before(far) } else { convex.after(far) }).unwrap_or(far);
        let (a, c) = (prev[i as usize], next[i as usize]); out.push([a, i, c]); alive[i as usize] = false; next[a as usize] = c; prev[c as usize] = a; last = Some((a, c)); for s in [&mut ears, &mut straight, &mut convex] { s.put(i, false); } todo.append(&mut waiting[i as usize]);
        // Once convex, a corner stays so.
        for v in [a, c] { let k = v as usize; if turn[k] <= 0 { turn[k] = sign(prev[k], v, next[k]); straight.put(v, turn[k] == 0); if turn[k] > 0 { convex.put(v, true); todo.append(&mut waiting[k]); } } todo.push(v); }
    }
    if let Some(i) = alive.iter().position(|a| *a) { let i = i as u32; let j = next[i as usize]; out.push([i, j, next[j as usize]]); } out
}

/// Flips inner edges until the triangles are (constrained) Delaunay: border edges stay.
pub fn beautify(p: &[DVec2], tris: &mut [[u32; 3]]) {
    if tris.len() < 2 { return; }
    let mut uses = vec![0u32; p.len()]; for t in tris.iter() { for &v in t { uses[v as usize] += 2; } }
    let mut map = EdgeMap::with_uses(uses, tris.len() * 2); let mut sides: Vec<[u32; 2]> = vec![];
    for (i, t) in tris.iter().enumerate() { for k in 0..3 { let (e, new) = map.get_or_add(t[k], t[(k + 1) % 3]); if new { sides.push([i as u32, NONE]); } else if sides[e as usize][1] == NONE { sides[e as usize][1] = i as u32; } } }
    // From here on edges are found by triangle side, so the map need not change.
    let mut te: Vec<[u32; 3]> = tris.iter().map(|t| [0, 1, 2].map(|k| map.get(t[k], t[(k + 1) % 3]).unwrap_or(NONE))).collect();
    let mut stack: Vec<u32> = (0..sides.len() as u32).filter(|&e| sides[e as usize][1] != NONE).collect(); let mut on = vec![true; sides.len()]; let mut budget = tris.len() * 64 + 1024;
    while let Some(e) = stack.pop() {
        on[e as usize] = false; let [s, t] = sides[e as usize]; if t == NONE || s == t { continue; } if budget == 0 { break; } budget -= 1;
        let (Some(i), Some(j)) = (te[s as usize].iter().position(|x| *x == e), te[t as usize].iter().position(|x| *x == e)) else { continue };
        let (ts, tt) = (tris[s as usize], tris[t as usize]); let (a, b, c, d) = (ts[i], ts[(i + 1) % 3], ts[(i + 2) % 3], tt[(j + 2) % 3]); if tt[j] != b || tt[(j + 1) % 3] != a || c == d { continue; }
        let [pa, pb, pc, pd] = [a, b, c, d].map(|v| p[v as usize]);
        // Convex, and worth it.
        if orient(pc, pd, pb) <= 0.0 || orient(pd, pc, pa) <= 0.0 { continue; }
        let flat = |x: DVec2, y: DVec2, z: DVec2| orient(x, y, z) <= 0.0; if !(flat(pa, pb, pc) || flat(pb, pa, pd) || in_circle(pa, pb, pc, pd) > 1e-12 * (pa - pd).length_squared() * (pb - pc).length_squared()) { continue; }
        let (bc, ca, ad, db) = (te[s as usize][(i + 1) % 3], te[s as usize][(i + 2) % 3], te[t as usize][(j + 1) % 3], te[t as usize][(j + 2) % 3]);
        tris[s as usize] = [d, b, c]; te[s as usize] = [db, bc, e]; tris[t as usize] = [c, a, d]; te[t as usize] = [ca, ad, e];
        for x in &mut sides[db as usize] { if *x == t { *x = s; break; } } for x in &mut sides[ca as usize] { if *x == s { *x = t; break; } }
        for x in [bc, ca, ad, db] { if !on[x as usize] && sides[x as usize][1] != NONE { on[x as usize] = true; stack.push(x); } }
    }
}

/// Triangles of a face in 3D: indices into `pts`.
pub fn triangulate_face(pts: &[Vec3], beauty: bool) -> Vec<[u32; 3]> { let mut t = clip_face(pts); if beauty { beautify(&project(pts), &mut t); } t }

/// Whether three points are as good as on one line: by their own size, or by a few steps of f32 at the place where they lie, which decide at random to which side such a triangle faces.
fn in_line(a: Vec3, b: Vec3, c: Vec3) -> bool { let step = 4.0 * f32::EPSILON as f64 * a.abs().max(b.abs()).max(c.abs()).max_element() as f64; let (a, b, c) = (a.as_dvec3(), b.as_dvec3(), c.as_dvec3()); let l = (b - a).length_squared().max((c - b).length_squared()).max((a - c).length_squared()); (b - a).cross(c - a).length_squared() <= l * (l * 1e-10).max(step * step) }
/// Whether a triangle is a needle: an angle under a degree and a half.
fn needle(a: Vec3, b: Vec3, c: Vec3) -> bool { let (a, b, c) = (a.as_dvec3(), b.as_dvec3(), c.as_dvec3()); let mut l = [(b - a).length_squared(), (c - b).length_squared(), (a - c).length_squared()]; l.sort_by(f64::total_cmp); (b - a).cross(c - a).length_squared() < l[1] * l[2] * 6.85e-4 }
/// Blender's triangles, but where one of them would have no area, as with a point in the middle of a straight side, or be a needle, the Delaunay ones if these are better.
fn clip_sound(p: &[Vec3]) -> Vec<[u32; 3]> {
    let t = clip_face(p); let flat = |t: &[[u32; 3]]| t.iter().filter(|t| { let [a, b, c] = t.map(|i| p[i as usize]); in_line(a, b, c) }).count(); let had = flat(&t); let thin = |t: &[[u32; 3]]| t.iter().filter(|t| { let [a, b, c] = t.map(|i| p[i as usize]); needle(a, b, c) }).count(); let many = thin(&t); if had == 0 && many == 0 { return t; }
    let area = |t: &[[u32; 3]]| t.iter().map(|t| { let [a, b, c] = t.map(|i| p[i as usize].as_dvec3()); (b - a).cross(c - a).length() }).sum::<f64>();
    let mut u = t.clone(); beautify(&project(p), &mut u); if (flat(&u), thin(&u)) < (had, many) && area(&u) <= area(&t) * if flat(&u) < had { 1.0001 } else { 1.000001 } { u } else { t }
}
fn quad_split_sound(p: [Vec3; 4]) -> bool { let s = quad_split(p); let bad = |s: bool| if s { in_line(p[0], p[1], p[3]) || in_line(p[1], p[2], p[3]) } else { in_line(p[0], p[1], p[2]) || in_line(p[0], p[2], p[3]) }; if bad(s) != bad(!s) { return s != bad(s); }
    // Of a flat quad the split with fewer needles.
    let thin = |s: bool| if s { needle(p[0], p[1], p[3]) as u8 + needle(p[1], p[2], p[3]) as u8 } else { needle(p[0], p[1], p[2]) as u8 + needle(p[0], p[2], p[3]) as u8 }; let had = thin(s); if had == 0 || thin(!s) >= had { return s; }
    let q = p.map(|p| p.as_dvec3()); let (m, n) = if s { ((q[1] - q[0]).cross(q[2] - q[0]), (q[2] - q[0]).cross(q[3] - q[0])) } else { ((q[1] - q[0]).cross(q[3] - q[0]), (q[2] - q[1]).cross(q[3] - q[1])) };
    if m.dot(n) > 0.0 && m.cross(n).length() <= 1e-3 * m.dot(n) { !s } else { s }
}

/// See [`Mesh::loop_tris`].
pub fn loop_tris(m: &Mesh) -> Vec<LoopTri> {
    let n = m.faces_len(); let mut at = Vec::with_capacity(n + 1); let mut k = 0usize; at.push(0); for f in 0..n { k += m.face(f).len().saturating_sub(2); at.push(k); }
    let zero = LoopTri { corners: [0; 3], face: 0 }; let mut out = vec![zero; k]; let chunk = 4096;
    let mut parts: Vec<(usize, &mut [LoopTri])> = vec![]; let mut rest = &mut out[..];
    for s in (0..n).step_by(chunk) { let (a, b) = rest.split_at_mut(at[(s + chunk).min(n)] - at[s]); parts.push((s, a)); rest = b; }
    parts.into_par_iter().for_each(|(s, o)| { let mut o = o.iter_mut(); let mut put = |x: LoopTri| { if let Some(y) = o.next() { *y = x; } };
        for f in s..(s + chunk).min(n) {
            let r = m.face(f); let c0 = r.start as u32; let t = |a: u32, b: u32, c: u32| LoopTri { corners: [c0 + a, c0 + b, c0 + c], face: f as u32 };
            match r.len() {
                0..=2 => {} 3 => put(t(0, 1, 2)),
                4 => if quad_split_sound(std::array::from_fn(|i| m.positions[m.corner_vert[r.start + i] as usize])) { put(t(0, 1, 3)); put(t(1, 2, 3)); } else { put(t(0, 1, 2)); put(t(0, 2, 3)); },
                _ => { let p: Vec<Vec3> = m.face_verts(f).iter().map(|&v| m.positions[v as usize]).collect(); for [a, b, c] in clip_sound(&p) { put(t(a, b, c)); } }
            }
        } });
    out
}
/// Whether a quad is drawn split from corner 1 to 3, as Blender: 0 to 2 unless that folds it.
pub fn quad_split(p: [Vec3; 4]) -> bool { let d = p[2] - p[0]; (p[1] - p[0]).cross(d).dot(d.cross(p[3] - p[0])) < 0.0 }
/// Signed volume by fans about the first vertex; exact for closed meshes of flat faces and linear in the corners.
pub fn volume(m: &Mesh) -> f64 {
    let Some(o) = m.positions.first().map(|p| p.as_dvec3()) else { return 0.0 };
    m.iter_faces().map(|f| { let p = |i: usize| m.positions[f[i] as usize].as_dvec3() - o; let a = p(0); (1..f.len() - 1).map(|i| a.dot(p(i).cross(p(i + 1)))).sum::<f64>() }).sum::<f64>() / 6.0
}
/// The same about the origin, as `bmesh` measures: another number only where the mesh is open.
pub fn volume_from_origin(m: &Mesh) -> f64 { m.iter_faces().map(|f| { let p = |i: usize| m.positions[f[i] as usize].as_dvec3(); let a = p(0); (1..f.len() - 1).map(|i| a.dot(p(i).cross(p(i + 1)))).sum::<f64>() }).sum::<f64>() / 6.0 }
pub fn signed_area(p: &[DVec2]) -> f64 { let Some(&o) = p.first() else { return 0.0 }; p.windows(2).map(|w| (w[0] - o).perp_dot(w[1] - o)).sum::<f64>() * 0.5 }

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FillRule { EvenOdd, #[default] NonZero }
/// Triangulates the area inside closed loops, which may nest, overlap and cross. Returns the points (the given ones, then any crossings)
/// and counter-clockwise triangles.
pub fn fill(loops: &[Vec<DVec2>], rule: FillRule) -> Result<(Vec<DVec2>, Vec<[u32; 3]>)> {
    let pts: Vec<DVec2> = loops.iter().flatten().copied().collect(); if pts.iter().any(|p| !p.is_finite()) { return Err(XenError::invalid("an outline point is not finite")); }
    let mut c = Cdt::new(&pts)?; let mut s = 0u32;
    for l in loops { let n = l.len() as u32; if n >= 3 { for i in 0..n { c.constrain(s + i, s + (i + 1) % n, 1)?; } } s += n; }
    Ok((c.points(), c.inside(rule)))
}

#[derive(Clone, Copy, Debug)]
struct Tri { v: [u32; 3], /// Neighbour across the edge from v[i + 1] to v[i + 2].
    n: [u32; 3], /// Constraint windings over that edge, signed along it; `fixed` even when they cancel.
    w: [i32; 3], fixed: [bool; 3] }
/// Constrained Delaunay triangulation with exact predicates. Crossing constraints split each other.
pub struct Cdt { p: Vec<DVec2>, t: Vec<Tri>, at: Vec<u32>, /// Given point -> the vertex it became (duplicates share one).
    id: Vec<u32>, given: usize, last: u32 }
const STUCK: &str = "the outline is too degenerate to triangulate; remove overlapping or needle-thin parts";
impl Cdt {
    pub fn new(pts: &[DVec2]) -> Result<Self> {
        let first = pts.first().copied().unwrap_or_default(); let (lo, hi) = pts.iter().fold((first, first), |(a, b), p| (a.min(*p), b.max(*p)));
        let c = (lo + hi) * 0.5; let s = (hi - lo).max_element().max(1e-30) * 64.0;
        // Vertices 0..3 are the outer triangle; given point i is vertex i + 3 unless it repeats another.
        let mut d = Self { p: vec![c + DVec2::new(-s, -s), c + DVec2::new(s, -s), c + DVec2::new(0.0, s)], t: vec![Tri { v: [0, 1, 2], n: [NONE; 3], w: [0; 3], fixed: [false; 3] }], at: vec![0; 3], id: vec![0; pts.len()], given: pts.len(), last: 0 };
        d.p.extend_from_slice(pts); d.at.resize(pts.len() + 3, NONE);
        // Random rounds, each twice the last, along a Hilbert curve: searches start beside the last point and no fan grows large.
        let size = (hi - lo).max(DVec2::splat(1e-300)); let round = |i: u32| { let h = (i as u64 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15); ((h ^ (h >> 31)).wrapping_mul(0xD6E8_FEB8_6659_FD93) >> 32 | 1 << 20).trailing_zeros() };
        let hilbert = |p: DVec2| { let g = ((p - lo) / size * 65535.0).as_uvec2(); let (mut x, mut y, mut d) = (g.x.min(65535), g.y.min(65535), 0u64); let mut s = 32768u32; while s > 0 { let (rx, ry) = ((x & s > 0) as u32, (y & s > 0) as u32); d += (s as u64 * s as u64) * ((3 * rx) ^ ry) as u64; if ry == 0 { if rx == 1 { x = 65535 - x; y = 65535 - y; } std::mem::swap(&mut x, &mut y); } s >>= 1; } d };
        let mut order: Vec<(u32, u64, u32)> = pts.iter().zip(0u32..).map(|(p, i)| (20 - round(i).min(20), hilbert(*p), i)).collect(); order.par_sort_unstable();
        for (_, _, i) in order { d.id[i as usize] = d.insert(i + 3)?; }
        Ok(d)
    }
    /// The given points, then crossings made on the way. Repeated points stay listed, unused.
    pub fn points(&self) -> Vec<DVec2> { self.p[3..].to_vec() }
    fn o(&self, a: u32, b: u32, c: u32) -> f64 { orient(self.p[a as usize], self.p[b as usize], self.p[c as usize]) }
    fn locate(&self, p: DVec2) -> Result<u32> {
        let mut t = self.last;
        for k in 0..self.t.len() * 4 + 16 {
            let tr = &self.t[t as usize]; let mut go = None;
            for j in 0..3 { let i = (j + k) % 3; if tr.n[i] != NONE && orient(self.p[tr.v[(i + 1) % 3] as usize], self.p[tr.v[(i + 2) % 3] as usize], p) < 0.0 { go = Some(tr.n[i]); break; } }
            match go { Some(n) => t = n, None => return Ok(t) } // Turning the start by k avoids cycles.
        }
        Err(XenError::invalid(STUCK))
    }
    fn insert(&mut self, v: u32) -> Result<u32> {
        let p = self.p[v as usize]; let t = self.locate(p)?; let tr = self.t[t as usize]; self.last = t;
        if let Some(&u) = tr.v.iter().find(|&&u| self.p[u as usize] == p) { return Ok(u); }
        match (0..3).find(|&i| self.o(tr.v[(i + 1) % 3], tr.v[(i + 2) % 3], v) == 0.0) { Some(i) if tr.n[i] != NONE => self.split_edge(t, i, v), _ => self.split_tri(t, v) }
        Ok(v)
    }
    fn relink(&mut self, t: u32, old: u32, new: u32) { if t != NONE { for x in &mut self.t[t as usize].n { if *x == old { *x = new; return; } } } }
    fn split_tri(&mut self, t: u32, v: u32) {
        let Tri { v: [a, b, c], n, w, fixed: f } = self.t[t as usize]; let (t1, t2) = (self.t.len() as u32, self.t.len() as u32 + 1);
        self.t[t as usize] = Tri { v: [v, b, c], n: [n[0], t1, t2], w: [w[0], 0, 0], fixed: [f[0], false, false] };
        self.t.push(Tri { v: [v, c, a], n: [n[1], t2, t], w: [w[1], 0, 0], fixed: [f[1], false, false] }); self.t.push(Tri { v: [v, a, b], n: [n[2], t, t1], w: [w[2], 0, 0], fixed: [f[2], false, false] });
        self.relink(n[1], t, t1); self.relink(n[2], t, t2); for (x, k) in [(v, t), (a, t1), (b, t), (c, t)] { self.at[x as usize] = k; }
        self.legalize(vec![(t, v), (t1, v), (t2, v)]);
    }
    /// Puts v on the edge opposite corner i of t.
    fn split_edge(&mut self, t: u32, i: usize, v: u32) {
        let s = self.t[t as usize].n[i]; let (a, b, c) = (i, (i + 1) % 3, (i + 2) % 3); let x = self.t[t as usize]; let y = self.t[s as usize]; let Some(j) = y.n.iter().position(|n| *n == t) else { return }; let (d, e, f) = (j, (j + 1) % 3, (j + 2) % 3);
        // x = (A, B, C), y = (D, C, B); new triangles (A, B, v) (A, v, C) (D, C, v) (D, v, B).
        let (t1, s1) = (self.t.len() as u32, self.t.len() as u32 + 1); let (va, vb, vc, vd) = (x.v[a], x.v[b], x.v[c], y.v[d]);
        self.t[t as usize] = Tri { v: [va, vb, v], n: [s1, t1, x.n[c]], w: [x.w[a], 0, x.w[c]], fixed: [x.fixed[a], false, x.fixed[c]] };
        self.t.push(Tri { v: [va, v, vc], n: [s, x.n[b], t], w: [x.w[a], x.w[b], 0], fixed: [x.fixed[a], x.fixed[b], false] });
        self.t[s as usize] = Tri { v: [vd, vc, v], n: [t1, s1, y.n[f]], w: [y.w[d], 0, y.w[f]], fixed: [y.fixed[d], false, y.fixed[f]] };
        self.t.push(Tri { v: [vd, v, vb], n: [t, y.n[e], s], w: [y.w[d], y.w[e], 0], fixed: [y.fixed[d], y.fixed[e], false] });
        self.relink(x.n[b], t, t1); self.relink(y.n[e], s, s1); for (q, k) in [(v, t), (va, t), (vb, t), (vc, t1), (vd, s)] { self.at[q as usize] = k; }
        self.legalize(vec![(t, v), (t1, v), (s, v), (s1, v)]);
    }
    /// Swaps the edge opposite corner i of t for the other diagonal. t becomes (A, B, D), its neighbour (A, D, C).
    fn flip(&mut self, t: u32, i: usize) {
        let s = self.t[t as usize].n[i]; let x = self.t[t as usize]; let y = self.t[s as usize]; let Some(j) = y.n.iter().position(|n| *n == t) else { return };
        let (b, c, e, f) = ((i + 1) % 3, (i + 2) % 3, (j + 1) % 3, (j + 2) % 3); let (va, vb, vc, vd) = (x.v[i], x.v[b], x.v[c], y.v[j]);
        self.t[t as usize] = Tri { v: [va, vb, vd], n: [y.n[e], s, x.n[c]], w: [y.w[e], 0, x.w[c]], fixed: [y.fixed[e], false, x.fixed[c]] };
        self.t[s as usize] = Tri { v: [va, vd, vc], n: [y.n[f], x.n[b], t], w: [y.w[f], x.w[b], 0], fixed: [y.fixed[f], x.fixed[b], false] };
        self.relink(y.n[e], s, t); self.relink(x.n[b], t, s); for (q, k) in [(va, t), (vb, t), (vd, t), (vc, s)] { self.at[q as usize] = k; }
    }
    fn legalize(&mut self, mut stack: Vec<(u32, u32)>) {
        while let Some((t, v)) = stack.pop() {
            let tr = self.t[t as usize]; let Some(i) = tr.v.iter().position(|x| *x == v) else { continue }; let s = tr.n[i]; if s == NONE || tr.fixed[i] { continue; }
            let y = self.t[s as usize]; let Some(j) = y.n.iter().position(|n| *n == t) else { continue }; let d = y.v[j]; let q = |k: u32| self.p[k as usize];
            if in_circle(q(tr.v[0]), q(tr.v[1]), q(tr.v[2]), q(d)) > 0.0 && self.convex(t, i) { self.flip(t, i); stack.push((t, v)); stack.push((s, v)); }
        }
    }
    fn convex(&self, t: u32, i: usize) -> bool {
        let x = &self.t[t as usize]; let y = &self.t[x.n[i] as usize]; let Some(j) = y.n.iter().position(|n| *n == t) else { return false }; let (a, b, c, d) = (x.v[i], x.v[(i + 1) % 3], x.v[(i + 2) % 3], y.v[j]);
        self.o(a, b, d) > 0.0 && self.o(a, d, c) > 0.0
    }
    /// Turns round `v`: (triangle, corner of v), one after the other counter-clockwise; at the border it goes on from the start the other way.
    fn around(&self, v: u32) -> Vec<(u32, usize)> {
        let start = self.at[v as usize]; let mut t = start; let mut o = vec![];
        loop { let Some(i) = self.t[t as usize].v.iter().position(|x| *x == v) else { return o }; o.push((t, i)); let n = self.t[t as usize].n[(i + 1) % 3]; if n == start || o.len() > self.t.len() { return o; } if n == NONE { break; } t = n; }
        t = start; loop { let Some(i) = self.t[t as usize].v.iter().position(|x| *x == v) else { return o }; let n = self.t[t as usize].n[(i + 2) % 3]; if n == NONE || n == start || o.len() > self.t.len() { return o; } t = n; if let Some(i) = self.t[t as usize].v.iter().position(|x| *x == v) { o.push((t, i)); } }
    }
    fn mark(&mut self, a: u32, b: u32, w: i32) -> bool {
        for (t, i) in self.around(a) { for (k, u) in [((i + 2) % 3, self.t[t as usize].v[(i + 1) % 3]), ((i + 1) % 3, self.t[t as usize].v[(i + 2) % 3])] { if u == b {
            let s = self.t[t as usize].n[k]; let along = self.t[t as usize].v[(k + 1) % 3] == a; let sg = if along { w } else { -w };
            let x = &mut self.t[t as usize]; x.w[k] += sg; x.fixed[k] = true; if s != NONE { let y = &mut self.t[s as usize]; if let Some(j) = y.n.iter().position(|n| *n == t) { y.w[j] -= sg; y.fixed[j] = true; } } return true;
        } } }
        false
    }
    /// Forces the edge between given points a and b; `w` counts it for the fill rule, positive with the inside on its left.
    pub fn constrain(&mut self, a: u32, b: u32, w: i32) -> Result<()> {
        let mut todo = vec![(self.id[a as usize], self.id[b as usize])]; let mut budget = self.p.len() * 64 + 4096;
        'seg: while let Some((a, b)) = todo.pop() {
            if budget == 0 { return Err(XenError::invalid(STUCK)); } budget -= 1;
            if a == b || self.mark(a, b, w) { continue; }
            // The edge opposite a that the segment leaves through.
            let mut hit = None; let (pa, pb) = (self.p[a as usize], self.p[b as usize]);
            for (t, i) in self.around(a) {
                let (u, v) = (self.t[t as usize].v[(i + 1) % 3], self.t[t as usize].v[(i + 2) % 3]); let (ou, ov) = (self.o(a, b, u), self.o(a, b, v));
                for (x, ox) in [(u, ou), (v, ov)] { if ox == 0.0 && (self.p[x as usize] - pa).dot(pb - pa) > 0.0 { todo.push((x, b)); todo.push((a, x)); continue 'seg; } }
                if ou < 0.0 && ov > 0.0 { hit = Some((t, i)); break; }
            }
            let Some((mut t, mut i)) = hit else { return Err(XenError::invalid(STUCK)) }; let mut cross = vec![];
            loop {
                let x = self.t[t as usize]; let (u, v) = (x.v[(i + 1) % 3], x.v[(i + 2) % 3]);
                if x.fixed[i] {
                    let (pu, pv) = (self.p[u as usize], self.p[v as usize]); let k = orient(pa, pb, pu) / (orient(pa, pb, pu) - orient(pa, pb, pv)); let m = pu + (pv - pu) * k.clamp(0.0, 1.0);
                    let n = if m == pu { u } else if m == pv { v } else { let n = self.p.len() as u32; self.p.push(m); self.at.push(NONE); self.split_edge(t, i, n); n };
                    if n == a || n == b { return Err(XenError::invalid(STUCK)); }
                    todo.push((n, b)); todo.push((a, n)); continue 'seg;
                }
                cross.push((u, v)); let s = x.n[i]; if s == NONE { return Err(XenError::invalid(STUCK)); }
                let y = self.t[s as usize]; let Some(j) = y.n.iter().position(|n| *n == t) else { return Err(XenError::invalid(STUCK)) }; let d = y.v[j]; if d == b { break; }
                let od = self.o(a, b, d); if od == 0.0 { todo.push((d, b)); todo.push((a, d)); continue 'seg; }
                t = s; i = if od > 0.0 { (j + 1) % 3 } else { (j + 2) % 3 }; if cross.len() > self.t.len() { return Err(XenError::invalid(STUCK)); }
            }
            // Flip the crossed edges away (Sloan).
            let mut q: std::collections::VecDeque<_> = cross.into(); let mut tries = q.len() * q.len() * 4 + 64; let mut fresh = vec![];
            while let Some((u, v)) = q.pop_front() {
                if tries == 0 { return Err(XenError::invalid(STUCK)); } tries -= 1;
                let Some((t, i)) = self.around(u).into_iter().find_map(|(t, k)| { let x = &self.t[t as usize]; if x.v[(k + 1) % 3] == v { Some((t, (k + 2) % 3)) } else if x.v[(k + 2) % 3] == v { Some((t, (k + 1) % 3)) } else { None } }) else { continue };
                if !self.convex(t, i) { q.push_back((u, v)); continue; }
                let c = self.t[t as usize].v[i]; self.flip(t, i); let d = self.t[t as usize].v[2];
                let (oc, od) = (self.o(a, b, c), self.o(a, b, d)); if c != a && c != b && d != a && d != b && ((oc > 0.0 && od < 0.0) || (oc < 0.0 && od > 0.0)) { q.push_back((c, d)); } else { fresh.push((c, d)); }
            }
            if !self.mark(a, b, w) { return Err(XenError::invalid(STUCK)); }
            // Make the disturbed part Delaunay again.
            let mut rounds = fresh.len() * 32 + 64;
            while let Some((u, v)) = fresh.pop() {
                if rounds == 0 { break; } rounds -= 1;
                let Some((t, i)) = self.around(u).into_iter().find_map(|(t, k)| if self.t[t as usize].v[(k + 1) % 3] == v { Some((t, (k + 2) % 3)) } else { None }) else { continue };
                let x = self.t[t as usize]; let s = x.n[i]; if s == NONE || x.fixed[i] { continue; } let Some(j) = self.t[s as usize].n.iter().position(|n| *n == t) else { continue }; let d = self.t[s as usize].v[j]; let g = |k: u32| self.p[k as usize];
                if in_circle(g(x.v[0]), g(x.v[1]), g(x.v[2]), g(d)) > 0.0 && self.convex(t, i) { let c = x.v[i]; self.flip(t, i); fresh.extend([(c, u), (u, c), (u, d), (d, u), (d, v), (v, d), (v, c), (c, v)]); }
            }
        }
        Ok(())
    }
    /// Triangles inside by the winding of the constraints, indices as in `points`.
    pub fn inside(&self, rule: FillRule) -> Vec<[u32; 3]> {
        const UNSEEN: i32 = i32::MIN; let mut wind = vec![UNSEEN; self.t.len()]; let start = self.at[0]; wind[start as usize] = 0; let mut stack = vec![start];
        while let Some(t) = stack.pop() { let x = &self.t[t as usize]; for i in 0..3 { let n = x.n[i]; if n != NONE && wind[n as usize] == UNSEEN { wind[n as usize] = wind[t as usize] - x.w[i]; stack.push(n); } } }
        self.t.iter().zip(&wind).filter(|(t, w)| t.v.iter().all(|v| *v > 2) && match rule { FillRule::EvenOdd => **w & 1 != 0, FillRule::NonZero => **w != 0 }).map(|(t, _)| t.v.map(|v| v - 3)).collect()
    }
    pub fn given(&self) -> usize { self.given }
}
/// Merges points at the same place, for callers that build their own loops.
pub fn unique_points(p: &[DVec2]) -> Vec<u32> { let mut m = HashMap::new(); p.iter().enumerate().map(|(i, p)| *m.entry(((p.x + 0.0).to_bits(), (p.y + 0.0).to_bits())).or_insert(i as u32)).collect() }

#[cfg(test)]
mod tests {
    use super::*;
    fn area(p: &[DVec2], t: &[[u32; 3]]) -> f64 { t.iter().map(|t| { let a = orient(p[t[0] as usize], p[t[1] as usize], p[t[2] as usize]) * 0.5; assert!(a >= 0.0, "flipped {t:?}"); a }).sum() }
    fn star(n: usize, c: DVec2, r0: f64, r1: f64) -> Vec<DVec2> { (0..n).map(|i| c + DVec2::from_angle(std::f64::consts::TAU * i as f64 / n as f64) * if i % 2 == 0 { r0 } else { r1 }).collect() }
    #[test]
    fn ears_cover_a_big_star() {
        for n in [5, 8, 101, 20_000] { let p = star(n, DVec2::new(3.0, -2.0), 1.0, 0.6); let mut t = ear_clip(&p); assert_eq!(t.len(), n - 2); let want = signed_area(&p); assert!((area(&p, &t) - want).abs() < 1e-9 * want.max(1.0)); beautify(&p, &mut t); assert!((area(&p, &t) - want).abs() < 1e-9); }
    }
    #[test]
    fn degenerate_loops_keep_the_count() { for p in [vec![DVec2::ZERO; 7], (0..9).map(|i| DVec2::new(i as f64, 0.0)).collect::<Vec<_>>()] { assert_eq!(ear_clip(&p).len(), p.len() - 2); } }
    #[test]
    fn holes_and_crossings() {
        let sq = |c: f64, h: f64| vec![DVec2::new(c - h, -h), DVec2::new(c + h, -h), DVec2::new(c + h, h), DVec2::new(c - h, h)]; let rev = |mut v: Vec<DVec2>| { v.reverse(); v };
        let run = |l: &[Vec<DVec2>], r| { let (p, t) = fill(l, r).unwrap(); area(&p, &t) };
        assert!((run(&[sq(0.0, 2.0), rev(sq(0.0, 1.0))], FillRule::NonZero) - 12.0).abs() < 1e-12); assert!((run(&[sq(0.0, 2.0), sq(0.0, 1.0)], FillRule::EvenOdd) - 12.0).abs() < 1e-12);
        assert!((run(&[sq(0.0, 2.0), sq(0.0, 1.0)], FillRule::NonZero) - 16.0).abs() < 1e-12); assert!((run(&[sq(0.0, 1.0), sq(1.0, 1.0)], FillRule::NonZero) - 6.0).abs() < 1e-12); assert!((run(&[sq(0.0, 1.0), sq(1.0, 1.0)], FillRule::EvenOdd) - 4.0).abs() < 1e-12);
        let mut l = vec![star(4001, DVec2::ZERO, 10.0, 9.0)]; let mut want = signed_area(&l[0]); for i in 0..40 { for j in 0..10 { let h = rev(star(24, DVec2::new(i as f64 * 0.3 - 6.0, j as f64 * 0.5 - 2.5), 0.12, 0.1)); want += signed_area(&h); l.push(h); } }
        assert!((run(&l, FillRule::NonZero) - want).abs() < 1e-8);
    }
}

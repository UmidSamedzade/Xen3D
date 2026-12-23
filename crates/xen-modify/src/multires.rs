//! Multires: detail kept as steps from the smooth surface of the base mesh, one for each vertex of the highest level, in a frame that follows the base.
use crate::{ModCtx, subsurf::{SubsurfParams, subsurf, surface}, util::*};
use rayon::prelude::*;
use xen_core::*;

const STEPS: &str = "displacements";
fn params(p: &PropBag, levels: u32) -> SubsurfParams { SubsurfParams { levels, simple: false, limit: true, ..SubsurfParams::from_props(p, false) } }
pub fn total(p: &PropBag) -> u32 { p.i32("total_levels").max(0) as u32 }
fn verts_at(m: &Mesh, l: u32) -> usize { if l == 0 { return m.verts_len(); } let r = 1usize << l; let h = r / 2; m.verts_len() + m.edges_len() * (r - 1) + (0..m.faces_len()).map(|f| { let n = m.face(f).len(); if n == 4 { (r - 1) * (r - 1) } else { 1 + n * (h - 1) * h } }).sum::<usize>() }
/// Where the vertices of a level are among those of a higher one.
fn within(m: &Mesh, low: u32, high: u32) -> Vec<u32> {
    let nv = m.verts_len(); let mut o: Vec<u32> = (0..nv as u32).collect(); if low == 0 { return o; } let (r, q) = (1usize << low, 1usize << high); let s = q / r; for e in 0..m.edges_len() { for i in 1..r { o.push((nv + e * (q - 1) + i * s - 1) as u32); } }
    let mut base = nv + m.edges_len() * (q - 1); let (h, k) = (r / 2, q / 2); for f in 0..m.faces_len() { let n = m.face(f).len(); if n == 4 { for y in 1..r { for x in 1..r { o.push((base + (y * s - 1) * (q - 1) + x * s - 1) as u32); } } base += (q - 1) * (q - 1); } else { o.push(base as u32); for c in 0..n { for y in 1..h { for x in 1..=h { o.push((base + 1 + c * (k - 1) * k + (y * s - 1) * k + x * s - 1) as u32); } } } base += 1 + n * (k - 1) * k; } } o
}
/// None: no detail yet. An error when the base has changed underneath.
fn steps(m: &Mesh, p: &PropBag) -> Result<Option<Vec<Vec3>>> { let Some(PropValue::Floats(v)) = p.get(STEPS) else { return Ok(None) }; let want = verts_at(m, total(p)); if v.len() != want * 3 { return Err(XenError::invalid(format!("MULTIRES: its detail is for a mesh of another shape ({} points, {want} needed)", v.len() / 3))); } Ok(Some(v.par_chunks_exact(3).with_min_len(4096).map(|c| Vec3::new(c[0] as f32, c[1] as f32, c[2] as f32)).collect())) }
fn store(p: &mut PropBag, v: &[Vec3]) { p.set_raw(STEPS, PropValue::Floats(v.iter().flat_map(|v| v.to_array()).map(|x| x as f64).collect())); }
/// The mesh at a level, detail and all.
pub fn at_level(m: &Mesh, p: &PropBag, level: u32) -> Result<Mesh> {
    let l = level.min(total(p)); if l == 0 { return Ok(m.clone()); } let o = params(p, l); let Some(d) = steps(m, p)? else { return subsurf(m, &o) }; let (mut out, f) = surface(m, &o)?; let pick = (l < total(p)).then(|| within(m, l, total(p))); let d = |i: usize| d[pick.as_ref().map_or(i, |k| k[i] as usize)]; out.positions.par_iter_mut().zip(&f).enumerate().with_min_len(4096).for_each(|(i, (v, f))| *v += *f * d(i)); Ok(out)
}
pub fn multires(m: &Mesh, p: &PropBag, ctx: &dyn ModCtx) -> Result<Mesh> { let l = p.i32(if ctx.render() { "render_levels" } else { "levels" }).max(0) as u32; at_level(m, p, l) }
/// Keeps `to`, the wanted points of the highest level, as steps from the base's surface.
fn keep(m: &Mesh, p: &mut PropBag, to: &[Vec3]) -> Result<()> {
    if total(p) == 0 { return Err(XenError::invalid("MULTIRES has no levels; subdivide first")); } let (s, f) = surface(m, &params(p, total(p)))?; if to.len() != s.verts_len() { return Err(XenError::invalid(format!("MULTIRES: {} vertices given, level {} has {}", to.len(), total(p), s.verts_len()))); }
    let d: Vec<Vec3> = to.par_iter().zip(&s.positions).zip(&f).with_min_len(4096).map(|((t, s), f)| { let d = *t - *s; if d.length_squared() < 1e-14 { Vec3::ZERO } else { f.inverse() * d } }).collect(); if d.iter().all(|d| *d == Vec3::ZERO) { p.values.remove(STEPS); } else { store(p, &d); } Ok(())
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode { CatmullClark, Simple, Linear }
/// One more level: smoothed over the detail there is, or flat between its points.
pub fn subdivide(m: &Mesh, p: &mut PropBag, mode: Mode) -> Result<()> {
    let t = total(p); if m.faces_len() == 0 { return Err(XenError::invalid("MULTIRES needs a mesh with faces")); } let now = at_level(m, p, t)?;
    let to = match mode {
        Mode::CatmullClark => match p.get(STEPS) { None => None, Some(_) => {
            // The steps themselves are smoothed and go on top of the base's next level. Near borders Blender's differ from these by up to a quarter of a step.
            let flat = subsurf(m, &params(p, t))?; let d = Mesh { positions: now.positions.iter().zip(&flat.positions).map(|(a, b)| *a - *b).collect(), ..now.clone() }; let fine = subsurf(&d, &params(p, 1))?; let base = subsurf(m, &params(p, t + 1))?; Some(reorder(m, t, &now, &fine)?.into_iter().zip(&base.positions).map(|(a, b)| a + *b).collect()) } },
        Mode::Linear => Some(reorder(m, t, &now, &subsurf(&now, &SubsurfParams { levels: 1, simple: true, ..Default::default() })?)?),
        Mode::Simple => { let o = SubsurfParams { creases: true, ..params(p, 1) }; if t == 0 { Some(subsurf(&now, &SubsurfParams { simple: true, ..o })?.positions) } else {
            // The base's own edges and vertices stay sharp.
            let mut s = now.clone(); let (e, r) = (m.edges_len(), 1usize << t); s.set_attr("crease_edge", Domain::Edge, AttrData::Float((0..s.edges_len()).map(|i| if i < e * r { 1.0 } else { 0.0 }).collect()))?; s.set_attr("crease_vert", Domain::Point, AttrData::Float((0..s.verts_len()).map(|i| if i < m.verts_len() { 1.0 } else { 0.0 }).collect()))?; Some(reorder(m, t, &now, &subsurf(&s, &o)?)?) } }
    };
    p.set_raw("total_levels", t as i64 + 1); for k in ["levels", "sculpt_levels", "render_levels"] { p.set_raw(k, t as i64 + 1); } match to { Some(to) => keep(m, p, &to), None => Ok(()) }
}
/// The points of a level subdivided once more as a mesh, in the order the base's own next level has them.
fn reorder(m: &Mesh, t: u32, now: &Mesh, fine: &Mesh) -> Result<Vec<Vec3>> {
    if t == 0 { return Ok(fine.positions.clone()); } let want = subsurf(m, &SubsurfParams { levels: t + 1, simple: true, ..Default::default() })?; let low = within(m, t, t + 1); let nv = now.verts_len(); let mut o = vec![Vec3::ZERO; want.verts_len()]; for (i, j) in low.iter().enumerate() { o[*j as usize] = fine.positions[i]; } let mut old = vec![NONE; want.verts_len()]; for (i, j) in low.iter().enumerate() { old[*j as usize] = i as u32; }
    // Middles of edges are known by their two ends, middles of faces by their first and third corner.
    let mut ends: std::collections::HashMap<[u32; 2], u32> = std::collections::HashMap::with_capacity(now.edges_len()); for (i, e) in now.edges.iter().enumerate() { ends.insert([e[0].min(e[1]), e[0].max(e[1])], (nv + i) as u32); } let mut across = std::collections::HashMap::with_capacity(now.faces_len() * 2); for f in 0..now.faces_len() { let v = now.face_verts(f); for (a, b) in [(0, 2), (1, 3)] { across.insert([v[a].min(v[b]), v[a].max(v[b])], (nv + now.edges_len() + f) as u32); } }
    let bad = || XenError::Invalid("multires levels do not fit together".into()); let mut next: Vec<SmallVec<[u32; 4]>> = vec![SmallVec::new(); want.verts_len()]; let mut middle: Vec<SmallVec<[u32; 4]>> = vec![SmallVec::new(); want.verts_len()]; for e in &want.edges { for (a, b) in [(e[0], e[1]), (e[1], e[0])] { if old[a as usize] == NONE && old[b as usize] != NONE { next[a as usize].push(old[b as usize]); } } } for q in want.corner_vert.chunks_exact(4) { for i in 0..4 { let v = q[i] as usize; if old[v] == NONE && next[v].is_empty() { middle[v].push(old[q[(i + 2) % 4] as usize]); } } }
    for v in 0..want.verts_len() { if old[v] != NONE { continue; } let l = &next[v]; if l.len() == 2 { let k = [l[0].min(l[1]), l[0].max(l[1])]; o[v] = fine.positions[*ends.get(&k).ok_or_else(bad)? as usize]; } else { let l = &middle[v]; let mut hit = None; for i in 0..l.len() { for j in i + 1..l.len() { if let Some(f) = across.get(&[l[i].min(l[j]), l[i].max(l[j])]) { hit = Some(*f); } } } o[v] = fine.positions[hit.ok_or_else(bad)? as usize]; } } Ok(o)
}
/// Takes the shape of points that match the highest level's vertices.
pub fn reshape(m: &Mesh, p: &mut PropBag, to: &[Vec3]) -> Result<()> { keep(m, p, to) }
/// Drops the levels above one.
pub fn delete_higher(m: &Mesh, p: &mut PropBag, level: u32) -> Result<()> {
    let t = total(p); let l = level.min(t); if l == t { return Ok(()); } let d = steps(m, p)?; p.set_raw("total_levels", l as i64); for k in ["levels", "sculpt_levels", "render_levels"] { let v = p.i32(k).min(l as i32); p.set_raw(k, v as i64); }
    match d { Some(d) if l > 0 => { let w: Vec<Vec3> = within(m, l, t).into_iter().map(|i| d[i as usize]).collect(); store(p, &w); } _ => { p.values.remove(STEPS); } } Ok(())
}
/// The base moved to where the detail puts its vertices; the detail stays where it is. `heuristic` moves them on so that the smooth surface comes near.
pub fn base_apply(m: &Mesh, p: &mut PropBag, heuristic: bool) -> Result<Mesh> {
    let now = at_level(m, p, total(p))?; let mut o = m.clone(); o.positions.copy_from_slice(&now.positions[..m.verts_len()]); if heuristic {
        // Each vertex steps away from the middle of its faces' other corners by its distance to them, along the normal they give.
        let q = o.positions.clone(); let mut mid = vec![(Vec3::ZERO, 0u32); q.len()]; for f in 0..m.faces_len() { let v = m.face_verts(f); let s: Vec3 = v.iter().map(|v| q[*v as usize]).sum(); for i in v { let e = &mut mid[*i as usize]; e.0 += s - q[*i as usize]; e.1 += v.len() as u32 - 1; } } let c: Vec<Vec3> = mid.iter().zip(&q).map(|(m, q)| if m.1 > 0 { m.0 / m.1 as f32 } else { *q }).collect(); let mut n = vec![Vec3::ZERO; q.len()];
        for f in 0..m.faces_len() { let v = m.face_verts(f); for i in v { let at = |j: usize| { let k = v[j % v.len()]; if k == *i { c[k as usize] } else { q[k as usize] } }; let mut s = Vec3::ZERO; for j in 0..v.len() { s += (at(j) - c[*i as usize]).cross(at(j + 1) - c[*i as usize]); } n[*i as usize] += s.normalize_or_zero(); } } for (i, v) in o.positions.iter_mut().enumerate() { let n = n[i].normalize_or_zero(); *v += n * n.dot(q[i] - c[i]); }
    } if let Some(b) = o.shape_keys.as_mut().and_then(|k| k.keys.first_mut()) { b.positions.clone_from(&o.positions); } if total(p) > 0 { keep(&o, p, &now.positions)?; } Ok(o)
}
/// The mesh this one was subdivided from: None unless every face is a quad about a point that a coarser face had in its middle.
fn coarser(m: &Mesh) -> Option<(Mesh, Vec<u32>)> {
    let nv = m.verts_len(); let nf = m.faces_len(); if nf == 0 || (0..nf).any(|f| m.face(f).len() != 4) { return None; } let mut start = vec![0u32; nv + 1]; for v in &m.corner_vert { start[*v as usize + 1] += 1; } for i in 0..nv { start[i + 1] += start[i]; } let mut at = start.clone(); let mut of = vec![0u32; m.corners_len()]; for (c, v) in m.corner_vert.iter().enumerate() { of[at[*v as usize] as usize] = c as u32; at[*v as usize] += 1; } let around = |v: usize| &of[start[v] as usize..start[v + 1] as usize]; let mut open = vec![false; nv]; { let mut n = vec![0u32; m.edges_len()]; for e in &m.corner_edge { n[*e as usize] += 1; } for (e, n) in m.edges.iter().zip(&n) { if *n > 2 { return None; } if *n < 2 { open[e[0] as usize] = true; open[e[1] as usize] = true; } } }
    // 0: a coarse vertex, 1: the middle of an edge, 2: the middle of a face.
    let mut kind = vec![NONE; nv]; for first in 0..nv { if kind[first] != NONE || around(first).is_empty() { if around(first).is_empty() { return None; } continue; }
        let mut done = false; for guess in [0u32, 2, 1] { for turn in 0..if guess == 1 { 2 } else { 1 } { let mut mine = vec![first as u32]; kind[first] = guess; let mut left = vec![first as u32]; let mut good = true; let mut fresh = true;
            'walk: while let Some(v) = left.pop() { let k = kind[v as usize]; let faces = around(v as usize); if k == 1 && faces.len() != if open[v as usize] { 2 } else { 4 } || k == 2 && open[v as usize] { good = false; break; }
                for c in faces { let f = *c as usize / 4 * 4; let w = |i: usize| m.corner_vert[f + (*c as usize - f + i) % 4]; let (a, b, d) = (w(1), w(2), w(3)); let mut set = |x: u32, k: u32, kind: &mut Vec<u32>| -> bool { if kind[x as usize] == NONE { kind[x as usize] = k; mine.push(x); left.push(x); } kind[x as usize] == k };
                    let ok = if k != 1 { set(a, 1, &mut kind) && set(d, 1, &mut kind) && set(b, 2 - k, &mut kind) } else { let q = if kind[a as usize] != NONE { kind[a as usize] } else if kind[d as usize] != NONE { 2 - kind[d as usize].min(2) } else if fresh { fresh = false; turn * 2 } else { continue }; q != 1 && set(a, q, &mut kind) && set(d, 2 - q, &mut kind) && set(b, 1, &mut kind) }; if !ok { good = false; break 'walk; } } }
            if good && mine.iter().all(|v| kind[*v as usize] != NONE) { done = true; break; } for v in mine { kind[v as usize] = NONE; } } if done { break; } } if !done { return None; } }
    let keep: Vec<u32> = (0..nv as u32).filter(|v| kind[*v as usize] == 0).collect(); let mut new = vec![NONE; nv]; for (i, v) in keep.iter().enumerate() { new[*v as usize] = i as u32; }
    // A face round each middle point, in the order of the first fine face it had.
    let mut seen = vec![false; nv]; let (mut offsets, mut cv, mut corners, mut src) = (vec![0u32], vec![], vec![], vec![]); for f in 0..nf { let r = f * 4..f * 4 + 4; let Some(mid) = m.corner_vert[r.clone()].iter().find(|v| kind[**v as usize] == 2) else { return None }; if std::mem::replace(&mut seen[*mid as usize], true) { continue; } let fan = around(*mid as usize); let mut c = r.clone().find(|c| kind[m.corner_vert[*c] as usize] == 0)?;
        for _ in 0..fan.len() { cv.push(new[m.corner_vert[c] as usize]); corners.push(c as u32); let f = c / 4 * 4; let e = m.corner_vert[f + (c - f + 1) % 4]; let Some(n) = fan.iter().map(|k| *k as usize / 4 * 4).find(|g| *g != f && m.corner_vert[*g..*g + 4].contains(&e)) else { return None }; c = (n..n + 4).find(|c| kind[m.corner_vert[*c] as usize] == 0)?; } offsets.push(cv.len() as u32); src.push(f as u32); }
    let mut edge: std::collections::HashMap<[u32; 2], u32> = Default::default(); let (mut edges, mut edge_src) = (vec![], vec![]); let mut mids: Vec<SmallVec<[(u32, u32); 2]>> = vec![SmallVec::new(); nv]; for (i, e) in m.edges.iter().enumerate() { for (a, b) in [(e[0], e[1]), (e[1], e[0])] { if kind[a as usize] == 1 && kind[b as usize] == 0 { mids[a as usize].push((new[b as usize], i as u32)); } } } for l in &mids { if l.len() == 2 { let k = [l[0].0.min(l[1].0), l[0].0.max(l[1].0)]; edge.entry(k).or_insert_with(|| { edges.push(k); edge_src.push(l[0].1); edges.len() as u32 - 1 }); } }
    let o = assemble(m, Parts { positions: keep.iter().map(|v| m.positions[*v as usize]).collect(), verts: Src::One(keep.clone()), edges, edge_src, offsets, corner_vert: cv, corners: Src::One(corners), faces: src, corner_edge: None }); Some((o, keep))
}
/// Takes levels out of the mesh itself: one, or as many as there are. Returns the coarse mesh and how many.
pub fn unsubdivide(m: &Mesh, p: &mut PropBag, all: bool) -> Result<(Mesh, u32)> {
    let mut chain = vec![m.clone()]; while let Some((c, _)) = coarser(&chain[chain.len() - 1]) { chain.push(c); if !all { break; } } let n = chain.len() as u32 - 1; if n == 0 { return Err(XenError::invalid("this mesh is not one that was subdivided")); } let t = total(p); let top = at_level(m, p, t)?; let mut now = top; let mut out = m.clone();
    // From the finest: the points of each level under the names the coarser base gives them.
    for (i, c) in chain.iter().enumerate().skip(1) { let want = subsurf(c, &SubsurfParams { levels: t + i as u32, simple: true, ..Default::default() })?; let have = subsurf(&out, &SubsurfParams { levels: t + i as u32 - 1, simple: true, ..Default::default() })?; let map = matching(c, &want, &out, &have)?; now.positions = map.iter().map(|k| now.positions[*k as usize]).collect(); out = c.clone(); }
    p.set_raw("total_levels", (t + n) as i64); for (k, v) in [("levels", if all { t + n } else { 0 }), ("sculpt_levels", if all { t + n } else { 0 }), ("render_levels", t + n)] { p.set_raw(k, v as i64); } keep(&out, p, &now.positions)?; Ok((out, n))
}
/// For each vertex of `want` (levels above the coarse mesh) the one of `have` (one level fewer above the mesh it came from). Walks both side by side from the coarse corners.
fn matching(coarse: &Mesh, want: &Mesh, fine: &Mesh, have: &Mesh) -> Result<Vec<u32>> {
    let bad = || XenError::Invalid("multires levels do not fit together".into()); if want.verts_len() != have.verts_len() || want.faces_len() != have.faces_len() { return Err(bad()); } let (_, keep) = coarser(fine).ok_or_else(bad)?; let key = |a: u32, b: u32| (a as u64) << 32 | b as u64; let turn = |m: &Mesh| -> std::collections::HashMap<u64, u32> { let mut o = std::collections::HashMap::with_capacity(m.corners_len()); for q in 0..m.faces_len() { for i in 0..4 { o.insert(key(m.corner_vert[q * 4 + i], m.corner_vert[q * 4 + (i + 1) % 4]), (q * 4 + i) as u32); } } o }; let (a, b) = (turn(want), turn(have));
    // The first step along a coarse edge, in both: straight on through the middles.
    let step = |m: &Mesh, h: &std::collections::HashMap<u64, u32>, c: u32| -> Option<u32> { let q = c / 4 * 4; let n = q + (c - q + 1) % 4; let (x, y) = (m.corner_vert[n as usize], m.corner_vert[(q + (c - q + 2) % 4) as usize]); let o = *h.get(&key(y, x))?; let q = o / 4 * 4; Some(q + (o - q + 1) % 4) }; let mut first: Vec<Vec<u32>> = vec![vec![]; fine.verts_len()]; for (c, v) in have.corner_vert.iter().enumerate() { if (*v as usize) < fine.verts_len() { first[*v as usize].push(c as u32); } } let mut starts: Vec<Vec<u32>> = vec![vec![]; coarse.verts_len()]; for (c, v) in want.corner_vert.iter().enumerate() { if (*v as usize) < coarse.verts_len() { starts[*v as usize].push(c as u32); } }
    let res = { let mut c = starts[coarse.edges[0][0] as usize].first().copied().ok_or_else(bad)?; let mut n = 1; loop { let q = c / 4 * 4; let e = want.corner_vert[(q + (c - q + 1) % 4) as usize]; if (e as usize) < coarse.verts_len() { break n; } c = step(want, &a, c).ok_or_else(bad)?; n += 1; if n > 1 << 12 { return Err(bad()); } } }; let end = |m: &Mesh, h: &std::collections::HashMap<u64, u32>, mut c: u32| -> Option<u32> { for _ in 1..res { c = step(m, h, c)?; } let q = c / 4 * 4; Some(m.corner_vert[(q + (c - q + 1) % 4) as usize]) };
    let mut map = vec![NONE; want.verts_len()]; let mut seen = vec![false; want.faces_len()];
    // One start in each connected part is enough.
    for v in 0..coarse.verts_len() { if map[v] != NONE { continue; } let mut left = vec![]; for c in &starts[v] { let Some(to) = end(want, &a, *c) else { continue }; if let Some(d) = first[keep[v] as usize].iter().find(|d| end(have, &b, **d) == Some(keep[to as usize])) { left.push((*c, *d)); break; } }
        while let Some((c, d)) = left.pop() { let (p, q) = (c / 4 * 4, d / 4 * 4); if std::mem::replace(&mut seen[p as usize / 4], true) { continue; } for i in 0..4 { let (x, y) = (p + (c - p + i) % 4, q + (d - q + i) % 4); map[want.corner_vert[x as usize] as usize] = have.corner_vert[y as usize]; let (x2, y2) = (p + (c - p + i + 1) % 4, q + (d - q + i + 1) % 4); if let (Some(x), Some(y)) = (a.get(&key(want.corner_vert[x2 as usize], want.corner_vert[x as usize])), b.get(&key(have.corner_vert[y2 as usize], have.corner_vert[y as usize]))) { left.push((*x, *y)); } } } }
    if map.contains(&NONE) { return Err(bad()); } Ok(map)
}
#[cfg(test)]
mod tests {
    use super::*;
    /// The frame at a vertex belongs to the limit surface: it may not depend on how deep the mesh was divided.
    #[test] fn frames_hold_over_levels() {
        let n = 5u32; let ring = |r: f32, o: f32, z: f32| (0..n).map(move |i| { let a = std::f32::consts::TAU * i as f32 / n as f32 + o; Vec3::new(r * a.cos(), r * a.sin(), z * (3.0 * a).sin()) }); let mut p = vec![Vec3::new(0.0, 0.0, 0.4)]; p.extend(ring(1.0, 0.0, 0.2)); p.extend(ring(1.9, 0.5, 0.3));
        let mut f: Vec<Vec<u32>> = vec![vec![0, 1, 2], vec![0, 2, 3], vec![0, 3, 4], vec![0, 4, 5, 1]]; for i in 0..n { let j = (i + 1) % n; f.push(vec![1 + i, 6 + i, 1 + j]); f.push(vec![6 + i, 6 + j, 1 + j]); } let m = Mesh::from_polygons("m", p, &[], &f).unwrap(); let o = |l| SubsurfParams { levels: l, quality: 4, ..Default::default() };
        let (a, b, c) = (surface(&m, &o(1)).unwrap(), surface(&m, &o(2)).unwrap(), surface(&m, &o(5)).unwrap()); let mut bad = vec![]; for (x, l) in [(&a, 1), (&b, 2)] { for (i, j) in within(&m, l, 5).into_iter().enumerate() { let (p, q) = (x.1[i], c.1[j as usize]); let d = (p.x_axis - q.x_axis).length().max((p.y_axis - q.y_axis).length()); if d > 2e-3 { bad.push(format!("level {l} vertex {i}: {p} for {q}")); } } } assert!(bad.is_empty(), "{} {}", bad.len(), bad[..bad.len().min(12)].join("\n"));
    }
}

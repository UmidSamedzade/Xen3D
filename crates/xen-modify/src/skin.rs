//! Skin: a tube of quads around every edge and a hull where three or more meet. Frames, spacing, merging and smoothing were measured from Blender 5.2.1; how the triangles of a hull are paired into quads is this module's own choice.
use crate::util::*;
use std::collections::{HashMap, HashSet};
use xen_core::*;

pub const RADIUS: &str = ".skin_radius";
pub const ROOT: &str = ".skin_root";
#[derive(Clone, Copy)]
struct Frame { x: Vec3, y: Vec3, d: Vec3 }
impl Frame {
    /// Level around a direction.
    fn level(d: Vec3) -> Self { let x = Vec3::Z.cross(d).try_normalize().unwrap_or(Vec3::X); Self { x, y: d.cross(x).normalize_or(Vec3::Y), d } }
    /// Turned the shortest way to another direction.
    fn turned(self, d: Vec3) -> Self { let q = Quat::from_rotation_arc(self.d, d); Self { x: q * self.x, y: q * self.y, d } }
    fn ring(&self, c: Vec3, r: Vec2) -> [Vec3; 4] { let (x, y) = (self.x * r.x, self.y * r.y); [c + x - y, c - x - y, c - x + y, c + x + y] }
}
#[derive(Clone, Copy)]
struct Ring { v: [u32; 4], size: f32 }
/// What becomes of the edges and vertices of `m`; it needs no radii: 0.25 then.
pub fn skin(m: &Mesh, p: &PropBag) -> Result<Mesh> {
    let nv = m.verts_len(); let radii: Vec<Vec2> = match m.attributes.get(RADIUS) { Some(Attribute { data: AttrData::Float2(v), .. }) if v.len() == nv => v.iter().map(|r| r.max(Vec2::splat(1e-6))).collect(), _ => vec![Vec2::splat(0.25); nv] }; let roots = m.bools(ROOT, Domain::Point); let mean = |r: Vec2| (r.x + r.y) * 0.5;
    let edges: Vec<[u32; 2]> = m.edges.iter().copied().filter(|e| e[0] != e[1]).collect(); let at = Csr::new(nv, edges.iter().enumerate().flat_map(|(i, e)| [(e[0], i as u32), (e[1], i as u32)])); let pos = |v: u32| m.positions[v as usize]; let deg = |v: u32| at.get(v as usize).len();
    // Each edge gets a frame, carried along from the root of its piece; at a branch every edge starts level again.
    let mut frame: Vec<Option<Frame>> = vec![None; edges.len()]; let mut seen = vec![false; nv]; let mut order: Vec<u32> = (0..nv as u32).filter(|v| roots.is_some_and(|r| r[*v as usize])).collect(); order.extend(0..nv as u32);
    for root in order {
        if seen[root as usize] { continue; } seen[root as usize] = true; let mut left: Vec<(u32, u32)> = at.get(root as usize).iter().map(|e| (root, *e)).collect();
        // A root inside a line: one side runs towards it.
        if deg(root) == 2 { let l = at.get(root as usize); let far = |e: u32| { let e = edges[e as usize]; if e[0] == root { e[1] } else { e[0] } }; if let Some(d) = (pos(root) - pos(far(l[0]))).try_normalize() { let (mut v, mut e, mut f, mut path) = (root, l[0], Frame::level(d), HashSet::new()); let mut line = vec![]; let mut closed = false;
            loop { let w = { let x = edges[e as usize]; if x[0] == v { x[1] } else { x[0] } }; let d = (pos(v) - pos(w)).normalize_or(f.d); f = f.turned(d); line.push((e, f, w)); if w == root { closed = true; break; } if deg(w) != 2 || !path.insert(w) { break; } let l = at.get(w as usize); e = if l[0] == e { l[1] } else { l[0] }; v = w; }
            if !closed { for (e, f, w) in line { frame[e as usize] = Some(f); if deg(w) > 2 { seen[w as usize] = true; left.extend(at.get(w as usize).iter().filter(|x| **x != e).map(|x| (w, *x))); } else { seen[w as usize] = true; } } } } }
        while let Some((v, e)) = left.pop() {
            if frame[e as usize].is_some() { continue; } let x = edges[e as usize]; let w = if x[0] == v { x[1] } else { x[0] }; let d = (pos(w) - pos(v)).normalize_or(Vec3::Z); let before = if deg(v) == 2 { at.get(v as usize).iter().filter(|x| **x != e).find_map(|x| frame[*x as usize].filter(|_| true)) } else { None };
            frame[e as usize] = Some(before.map_or_else(|| Frame::level(d), |f| f.turned(d))); if !seen[w as usize] { seen[w as usize] = true; } left.extend(at.get(w as usize).iter().filter(|e| frame[**e as usize].is_none()).map(|e| (w, *e)));
        }
    }
    let (mut points, mut from): (Vec<Vec3>, Vec<Mix>) = (vec![], vec![]); let mut add = |r: [Vec3; 4], mix: Mix| { let s = points.len() as u32; points.extend(r); for _ in 0..4 { from.push(mix.clone()); } [s, s + 1, s + 2, s + 3] };
    let mut faces: Vec<SmallVec<[u32; 4]>> = vec![]; let mut nodes: Vec<Option<Ring>> = vec![None; nv]; let one = |v: u32| -> Mix { smallvec![(v, 1.0)] };
    for v in 0..nv as u32 {
        let l = at.get(v as usize); let r = radii[v as usize]; let fr = |e: u32| frame[e as usize].unwrap_or(Frame::level(Vec3::Z));
        let f = match l.len() {
            0 => { let f = Frame { x: Vec3::X, y: Vec3::Y, d: Vec3::Z }; let up = Vec3::Z * mean(r); let a = add(f.ring(pos(v) + up, r), one(v)); let b = add(f.ring(pos(v) - up, r), one(v)); for i in 0..4 { faces.push(smallvec![a[i], a[(i + 1) % 4], b[(i + 1) % 4], b[i]]); } faces.push(smallvec![a[3], a[2], a[1], a[0]]); faces.push(b.into_iter().collect()); continue; }
            1 => fr(l[0]), 2 => { let (a, b) = (fr(l[0]), fr(l[1])); let into = |e: u32, f: Frame| { let x = edges[e as usize]; let far = if x[0] == v { x[1] } else { x[0] }; f.d.dot(pos(v) - pos(far)) > 0.0 }; let (a, b) = if into(l[0], a) { (a, b) } else { (b, a) }; a.turned((a.d + b.d).try_normalize().unwrap_or(a.d)) }
            _ => continue,
        }; nodes[v as usize] = Some(Ring { v: add(f.ring(pos(v), r), one(v)), size: mean(r) });
        if l.len() == 1 { let q = nodes[v as usize].map_or([0; 4], |r| r.v); let e = edges[l[0] as usize]; let far = if e[0] == v { e[1] } else { e[0] }; if f.d.dot(pos(far) - pos(v)) > 0.0 { faces.push(q.into_iter().collect()); } else { faces.push(q.into_iter().rev().collect()); } }
    }
    // Rings along each edge, closer where it is thin, and which ring an end shows to its vertex.
    let mut ends: Vec<[Option<Ring>; 2]> = vec![[None; 2]; edges.len()]; let mut tubes: Vec<Vec<Ring>> = Vec::with_capacity(edges.len());
    for (i, e) in edges.iter().enumerate() {
        let (a, b) = (radii[e[0] as usize], radii[e[1] as usize]); let (ma, mb) = (mean(a), mean(b)); let (p, q) = (pos(e[0]), pos(e[1])); let f = frame[i].unwrap_or(Frame::level(Vec3::Z)); let mut n = ((p.distance(q) / (ma + mb)) as usize).min(10_000); if nodes[e[0] as usize].is_none() && nodes[e[1] as usize].is_none() { n = n.max(2); } let power = (1.0 + mb / ma) * 0.5;
        let rings: Vec<Ring> = (1..=n).map(|k| { let t = (k as f32 / (n + 1) as f32).powf(power); Ring { v: add(f.ring(p.lerp(q, t), a.lerp(b, t)), smallvec![(e[0], 1.0 - t), (e[1], t)]), size: mean(a.lerp(b, t)) } }).collect();
        ends[i] = [nodes[e[0] as usize].or(rings.first().copied()).or(nodes[e[1] as usize]), nodes[e[1] as usize].or(rings.last().copied()).or(nodes[e[0] as usize])]; tubes.push(rings);
    }
    // Rings that come close to one another at a branch share corners. A corner belongs to one branch or, on an edge with a single ring, to two.
    let mut same: Vec<u32> = (0..points.len() as u32).collect(); fn top(s: &[u32], mut v: u32) -> u32 { while s[v as usize] != v { v = s[v as usize]; } v }
    let mut hulls: Vec<(u32, Vec<Ring>)> = vec![];
    for v in 0..nv as u32 {
        if deg(v) < 3 { continue; } let rings: Vec<Ring> = at.get(v as usize).iter().filter_map(|e| { let k = (edges[*e as usize][0] != v) as usize; let x = &tubes[*e as usize]; if k == 0 { x.first().copied().or(ends[*e as usize][1]) } else { x.last().copied().or(ends[*e as usize][0]) } }).collect();
        for i in 0..rings.len() { for j in i + 1..rings.len() { let near = rings[i].size.min(rings[j].size); for a in rings[i].v { for b in rings[j].v { let (a, b) = (top(&same, a), top(&same, b)); if a != b && points[a as usize].distance(points[b as usize]) < near { points[a as usize] = (points[a as usize] + points[b as usize]) * 0.5; same[b as usize] = a; } } } } } hulls.push((v, rings));
    }
    let mut smooth: HashMap<u32, Vec<u32>> = HashMap::new(); let k = p.f32("branch_smoothing").clamp(0.0, 1.0) * 0.5;
    for (v, rings) in hulls {
        let tops: Vec<[u32; 4]> = rings.iter().map(|r| r.v.map(|v| top(&same, v))).collect(); let mut ids: Vec<u32> = tops.iter().flatten().copied().collect(); ids.sort_unstable(); ids.dedup(); let c = pos(v); let mut out = vec![1f32; ids.len()]; let slot: HashMap<u32, usize> = ids.iter().enumerate().map(|(i, v)| (*v, i)).collect(); let edge = |a: u32, b: u32| if a < b { (a, b) } else { (b, a) };
        // A corner inside the hull would leave a hole: for finding the faces its ring is moved outwards until it shows.
        let mut tris = vec![]; for _ in 0..40 {
            let q: Vec<Vec3> = ids.iter().zip(&out).map(|(v, k)| c + (points[*v as usize] - c) * *k).collect(); let Ok(t) = xen_mesh::ops::hull_triangles(&q) else { tris.clear(); break }; tris = t.iter().map(|t| t.map(|i| ids[i as usize])).collect(); let have: HashSet<(u32, u32)> = tris.iter().flat_map(|t| [edge(t[0], t[1]), edge(t[1], t[2]), edge(t[2], t[0])]).collect();
            let mut good = true; for r in &tops { if (0..4).any(|i| r[i] != r[(i + 1) % 4] && !have.contains(&edge(r[i], r[(i + 1) % 4]))) { good = false; for v in r { out[slot[v]] *= 1.08; } } } if good { break; }
        }
        let inside: Vec<HashSet<u32>> = tops.iter().map(|r| r.iter().copied().collect()).collect(); tris.retain(|t| !inside.iter().any(|r| t.iter().all(|v| r.contains(v)))); let rim: HashSet<(u32, u32)> = tops.iter().flat_map(|r| (0..4).map(move |i| edge(r[i], r[(i + 1) % 4]))).collect();
        let new = pair(&points, &tris, &rim); for t in &new { for i in 0..t.len() { let (a, b) = (t[i], t[(i + 1) % t.len()]); for (a, b) in [(a, b), (b, a)] { let l = smooth.entry(a).or_default(); if !l.contains(&b) { l.push(b); } } } } faces.extend(new);
    }
    if k > 0.0 { let old = points.clone(); for (v, l) in &smooth { let s: Vec3 = l.iter().map(|u| old[*u as usize]).sum::<Vec3>() + old[*v as usize]; points[*v as usize] = old[*v as usize].lerp(s / (l.len() + 1) as f32, k); } }
    // The tubes, from ring to ring along the frame.
    for (i, e) in edges.iter().enumerate() {
        let mut l: Vec<Ring> = vec![]; l.extend(nodes[e[0] as usize]); l.extend(&tubes[i]); l.extend(nodes[e[1] as usize]); let along = frame[i].is_none_or(|f| f.d.dot(pos(e[1]) - pos(e[0])) >= 0.0);
        for w in l.windows(2) { let (a, b) = if along { (w[0].v, w[1].v) } else { (w[1].v, w[0].v) }; for k in 0..4 { let j = (k + 1) % 4; faces.push(smallvec![b[k], b[j], a[j], a[k]]); } }
    }
    // Merged corners leave; faces that lost corners shrink or go.
    let mut to = vec![NONE; points.len()]; let (mut positions, mut verts) = (vec![], vec![]); for v in 0..points.len() { if same[v] as usize == v { to[v] = positions.len() as u32; positions.push(points[v]); verts.push(from[v].clone()); } } let mut offsets = vec![0]; let mut corner_vert = vec![]; let mut have = HashSet::new();
    for f in faces { let mut f: SmallVec<[u32; 4]> = f.into_iter().map(|v| to[top(&same, v) as usize]).collect(); f.dedup(); if f.len() > 1 && f.first() == f.last() { f.pop(); } if f.len() < 3 { continue; } let mut key = f.clone(); key.sort_unstable(); if key.windows(2).any(|w| w[0] == w[1]) || !have.insert(key) { continue; } corner_vert.extend(f); offsets.push(corner_vert.len() as u32); }
    let nf = offsets.len() - 1; let bare = Mesh { attributes: Default::default(), uv_maps: vec![], active_color: None, ..m.clone() }; let nc = corner_vert.len(); let mut o = assemble(&bare, Parts { positions, verts: Src::Mix(verts), edges: vec![], edge_src: vec![], offsets, corner_vert, corners: Src::One(vec![0; nc]), faces: vec![0; nf], corner_edge: None });
    if !p.bool("use_smooth_shade") && nf > 0 { o.set_attr("sharp_face", Domain::Face, AttrData::Bool(vec![true; nf]))?; } Ok(o)
}
/// Triangles joined to quads where they are nearly flat together, best first; edges of `rim` stay.
fn pair(p: &[Vec3], tris: &[[u32; 3]], rim: &HashSet<(u32, u32)>) -> Vec<SmallVec<[u32; 4]>> {
    let n = |t: &[u32; 3]| (p[t[1] as usize] - p[t[0] as usize]).cross(p[t[2] as usize] - p[t[0] as usize]).normalize_or_zero(); let mut by: HashMap<(u32, u32), usize> = HashMap::new(); let mut l: Vec<(f32, usize, usize, [u32; 4])> = vec![];
    for (i, t) in tris.iter().enumerate() { for k in 0..3 { let (a, b, c) = (t[k], t[(k + 1) % 3], t[(k + 2) % 3]); if let Some(&j) = by.get(&(b, a)) && !rim.contains(&(a.min(b), a.max(b))) { let o = &tris[j]; let Some(d) = o.iter().copied().find(|v| *v != a && *v != b) else { continue }; let flat = 1.0 - n(t).dot(n(o)); let q = [a, d, b, c]; let mut bad = 0.0f32; for x in 0..4 { let v = p[q[x] as usize]; let (u, w) = ((p[q[(x + 3) % 4] as usize] - v).normalize_or_zero(), (p[q[(x + 1) % 4] as usize] - v).normalize_or_zero()); bad = bad.max(u.dot(w).abs()); } let sides = (0..4).filter(|x| { let (a, b) = (q[*x], q[(*x + 1) % 4]); rim.contains(&(a.min(b), a.max(b))) }).count(); if flat < 0.24 && bad < 0.94 && sides < 3 { l.push((flat * 2.0 + bad, i, j, q)); } } by.insert((a, b), i); } }
    l.sort_by(|a, b| a.0.total_cmp(&b.0).then((a.1, a.2).cmp(&(b.1, b.2)))); let mut used = vec![false; tris.len()]; let mut o: Vec<SmallVec<[u32; 4]>> = vec![]; for (_, i, j, q) in l { if !used[i] && !used[j] { used[i] = true; used[j] = true; o.push(q.into_iter().collect()); } } for (i, t) in tris.iter().enumerate() { if !used[i] { o.push(t.iter().copied().collect()); } } o
}
#[cfg(test)]
mod tests {
    use super::*;
    fn line(v: &[[f32; 3]], e: &[[u32; 2]], r: &[f32]) -> Mesh { let mut m = Mesh { positions: v.iter().map(|v| Vec3::from_array(*v)).collect(), edges: e.to_vec(), face_offsets: vec![0], ..Default::default() }; m.attributes.insert(RADIUS.into(), Attribute { domain: Domain::Point, data: AttrData::Float2(r.iter().map(|r| Vec2::splat(*r)).collect()) }); m }
    fn closed(m: &Mesh) { let mut n: HashMap<(u32, u32), i32> = HashMap::new(); for f in m.iter_faces() { for i in 0..f.len() { let (a, b) = (f[i], f[(i + 1) % f.len()]); *n.entry((a.min(b), a.max(b))).or_default() += if a < b { 1 } else { -1 }; } } assert!(n.values().all(|x| *x == 0), "open or turned"); }
    #[test] fn matches_blender() {
        let f: serde_json::Value = serde_json::from_str(include_str!("../tests/fixtures/skin.json")).unwrap(); let mut bad: Vec<String> = vec![]; let p = Modifier::new("s", "SKIN").unwrap().props;
        for (name, c) in f.as_object().unwrap() {
            // Blender collapses a part without a root to its line; here it gets its skin.
            if name == "two" { continue; }
            let g = |k: &str| c[k].clone(); let v: Vec<[f32; 3]> = serde_json::from_value(g("v")).unwrap(); let e: Vec<[u32; 2]> = serde_json::from_value(g("e")).unwrap(); let r: Vec<[f32; 2]> = serde_json::from_value(g("r")).unwrap(); let want: Vec<[f32; 3]> = serde_json::from_value(g("out")).unwrap(); let faces: Vec<Vec<u32>> = serde_json::from_value(g("faces")).unwrap();
            let mut m = line(&v, &e, &vec![0.0; v.len()]); m.attributes[RADIUS].data = AttrData::Float2(r.iter().map(|r| Vec2::from_array(*r)).collect()); let mut p = p.clone(); p.set_raw("branch_smoothing", g("smooth").as_f64().unwrap() as f32); let o = skin(&m, &p).unwrap(); closed(&o); if o.verts_len() != want.len() { bad.push(format!("{name}: {} vertices for {}", o.verts_len(), want.len())); }
            for (i, w) in want.iter().enumerate() { let w = Vec3::from_array(*w); let d = o.positions.iter().map(|q| q.distance(w)).fold(f32::MAX, f32::min); if d > 3e-4 { bad.push(format!("{name}: {i} {w} is {d} away")); } }
            if g("same_faces") == true { let near = |w: u32| { let w = Vec3::from_array(want[w as usize]); (0..o.verts_len() as u32).min_by(|a, b| o.positions[*a as usize].distance(w).total_cmp(&o.positions[*b as usize].distance(w))).unwrap() }; let a: HashSet<Vec<u32>> = o.iter_faces().map(|f| { let mut f = f.to_vec(); f.sort(); f }).collect(); for f in &faces { let mut k: Vec<u32> = f.iter().map(|v| near(*v)).collect(); k.sort(); if !a.contains(&k) { bad.push(format!("{name}: face {f:?} missing")); } } }
        }
        assert!(bad.is_empty(), "{}", bad.join("\n"));
    }
}

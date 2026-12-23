//! Clean surroundings for the seam of a boolean.
use super::*;
use crate::edit::*;
use std::collections::{HashMap, HashSet};

const MARK: &str = "xen_cut_edge";
#[inline] fn key(a: u32, b: u32) -> (u32, u32) { (a.min(b), a.max(b)) }
/// Sine of the smallest angle of a triangle; 0 where it has no area.
fn sharp(p: [DVec3; 3]) -> f64 {
    let mut l = [p[0].distance(p[1]), p[1].distance(p[2]), p[2].distance(p[0])]; l.sort_by(f64::total_cmp); let a = (p[1] - p[0]).cross(p[2] - p[0]).length(); if l[1] * l[2] > 0.0 && a > l[2] * l[2] * 1e-9 { a / (l[1] * l[2]) } else { 0.0 }
}
fn from_triangle(q: DVec3, [a, b, c]: [DVec3; 3]) -> f64 {
    let line = |x: DVec3, y: DVec3| { let d = y - x; q.distance(x + d * ((q - x).dot(d) / d.length_squared().max(1e-300)).clamp(0.0, 1.0)) }; let n = (b - a).cross(c - a); let rim = line(a, b).min(line(b, c)).min(line(c, a)); let l = n.length(); if l < 1e-300 { return rim; }
    if [(a, b), (b, c), (c, a)].iter().all(|(x, y)| (*y - *x).cross(q - *x).dot(n) >= 0.0) { ((q - a).dot(n) / l).abs() } else { rim }
}
struct Around<'a> { m: &'a Mesh, edge_corner: Csr, corner_face: Vec<u32>, feature: HashSet<(u32, u32)> }
/// The sharpest corner of a patch of faces, as a sine, and the cosine of the widest angle between neighbours that no feature parts, faces round the patch included.
#[derive(Clone, Copy)] struct Rate { sharp: f64, bend: f64 }
impl Around<'_> {
    fn p(&self, v: u32) -> DVec3 { self.m.positions[v as usize].as_dvec3() }
    fn tris(&self, f: &[u32]) -> Vec<[u32; 3]> {
        if f.len() == 3 { return vec![[f[0], f[1], f[2]]]; }
        let q: Vec<Vec3> = f.iter().map(|v| self.m.positions[*v as usize]).collect(); xen_core::tessellate::triangulate_face(&q, false).into_iter().map(|t| t.map(|i| f[i as usize])).collect()
    }
    fn normal(&self, t: [u32; 3]) -> Option<DVec3> { let p = t.map(|v| self.p(v)); if sharp(p) == 0.0 { return None; } Some((p[1] - p[0]).cross(p[2] - p[0]).normalize_or_zero()) }
    /// The normal beyond each side of these faces.
    fn beyond(&self, ring: &[u32]) -> HashMap<(u32, u32), DVec3> {
        let mut out = HashMap::new();
        for &f in ring { for c in self.m.face(f as usize) { for &d in self.edge_corner.row(self.m.corner_edge[c]) { let g = self.corner_face[d as usize]; if ring.contains(&g) { continue; }
            for t in self.tris(self.m.face_verts(g as usize)) { if let Some(n) = self.normal(t) { for i in 0..3 { out.insert((t[i], t[(i + 1) % 3]), n); } } } } } }
        out
    }
    fn rate(&self, tris: &[[u32; 3]], beyond: &HashMap<(u32, u32), DVec3>, moved: Option<(u32, u32)>) -> Rate {
        let mut side: HashMap<(u32, u32), DVec3> = HashMap::new(); let mut r = Rate { sharp: 1.0, bend: 1.0 };
        for t in tris { r.sharp = r.sharp.min(sharp(t.map(|v| self.p(v)))); if let Some(n) = self.normal(*t) { for i in 0..3 { side.insert((t[i], t[(i + 1) % 3]), n); } } }
        let feature = |a: u32, b: u32| self.feature.contains(&key(a, b)) || moved.is_some_and(|(u, v)| a == v && self.feature.contains(&key(u, b)) || b == v && self.feature.contains(&key(u, a)));
        for ((a, b), n) in &side { if let Some(o) = side.get(&(*b, *a)).or_else(|| beyond.get(&(*b, *a))) && !feature(*a, *b) { r.bend = r.bend.min(n.dot(*o)); } } r
    }
}
/// Takes needles and empty faces beside the marked seam of a boolean away: a vertex that makes one moves onto a neighbour, or the diagonal of two triangles turns. The surface
/// moves by `off` at most, the seam and other edges of over 30 degrees keep their course, and no neighbours come to lie at a wider angle than before, or 30 degrees.
/// Returns how many steps it took.
pub fn tidy_seam(m: &mut Mesh, off: f32) -> Result<usize> {
    let mut done = 0; if off.is_nan() || off <= 0.0 { return Ok(0); } let off = off as f64;
    for round in 0..24 { let n = if round % 2 == 0 { merge(m, off)? } else { turn(m, off) }; done += n; if n == 0 && round > 0 { break; } }
    Ok(done)
}
/// What both steps look at: the faces beside the seam and one ring more, and their sharp triangles, the sharpest first.
fn look(m: &Mesh) -> Option<(Around<'_>, Csr, Vec<(f64, u32, [u32; 3])>)> {
    let marked = m.bools(MARK, Domain::Edge)?; if !marked.iter().any(|x| *x) { return None; }
    let edge_corner = edge_corners(m); let corner_face = m.corner_faces(); let normal = m.face_normals(); let mut feature = HashSet::new(); let mut near = vec![false; m.verts_len()];
    for (e, v) in m.edges.iter().enumerate() { let c = edge_corner.row(e as u32); let mark = marked[e]; if mark { for v in v { near[*v as usize] = true; } } if mark || c.len() != 2 || normal[corner_face[c[0] as usize] as usize].dot(normal[corner_face[c[1] as usize] as usize]) < 0.866 { feature.insert(key(v[0], v[1])); } }
    let vert_corner = vert_corners(m); let mut ring = near.clone(); for (f, r) in m.iter_faces().enumerate() { if r.iter().any(|v| near[*v as usize]) { for v in m.face_verts(f) { ring[*v as usize] = true; } } }
    let a = Around { m, edge_corner, corner_face, feature }; let mut bad = vec![];
    for f in 0..m.faces_len() { let v = m.face_verts(f); if !v.iter().any(|v| ring[*v as usize]) { continue; } for t in a.tris(v) { let s = sharp(t.map(|v| a.p(v))); if s < 0.052 { bad.push((s, f as u32, t)); } } }
    bad.sort_by(|x, y| x.0.total_cmp(&y.0).then(x.1.cmp(&y.1))); Some((a, vert_corner, bad))
}
fn merge(m: &mut Mesh, off: f64) -> Result<usize> {
    let mut to: Vec<u32> = (0..m.verts_len() as u32).collect(); let mut count = 0; let mut mark = vec![];
    {
        let Some((a, vert_corner, bad)) = look(m) else { return Ok(0) }; let mut busy = vec![false; m.faces_len()]; let mut index: HashMap<(u32, u32), u32> = HashMap::new(); let vert_edge = vert_edges(m);
        for (_, _, t) in bad {
            let mut best: Option<(f64, u32, u32, Vec<u32>)> = None;
            for (u, v) in [(t[0], t[1]), (t[1], t[0]), (t[1], t[2]), (t[2], t[1]), (t[2], t[0]), (t[0], t[2])] {
                let link = |x: u32| -> Vec<u32> { vert_edge.row(x).iter().map(|e| { let e = m.edges[*e as usize]; if e[0] == x { e[1] } else { e[0] } }).collect() }; let lu = link(u); if !lu.contains(&v) { continue; }
                let along: Vec<u32> = lu.iter().copied().filter(|x| a.feature.contains(&key(u, *x))).collect();
                match along.len() { 0 => {} 2 if along.contains(&v) => { let w = if along[0] == v { along[1] } else { along[0] }; if from_triangle(a.p(u), [a.p(w), a.p(v), a.p(v)]) > off { continue; } } _ => continue }
                let mut ring: Vec<u32> = vert_corner.row(u).iter().map(|c| a.corner_face[*c as usize]).collect(); ring.sort_unstable(); ring.dedup(); if ring.iter().any(|f| busy[*f as usize]) { continue; }
                let mut ok = true; let mut new: Vec<[u32; 3]> = vec![]; let mut old = vec![]; let mut closed = vec![];
                for &f in &ring {
                    let w = m.face_verts(f as usize); old.extend(a.tris(w)); let n = w.len(); let i = w.iter().position(|x| *x == u).unwrap_or(0);
                    if let Some(j) = w.iter().position(|x| *x == v) { if (i + 1) % n != j && (j + 1) % n != i { ok = false; break; } if n == 3 { closed.extend(w.iter().filter(|x| **x != u && **x != v)); continue; } }
                    let mut w: Vec<u32> = w.iter().map(|x| if *x == u { v } else { *x }).collect(); w.dedup(); if w.len() > 1 && w[0] == w[w.len() - 1] { w.pop(); } if w.len() < 3 { ok = false; break; } new.extend(a.tris(&w));
                }
                if !ok || new.is_empty() { continue; } let lv = link(v); if lu.iter().any(|x| lv.contains(x) && !closed.contains(x)) { continue; }
                let beyond = a.beyond(&ring); let (r, s) = (a.rate(&old, &beyond, None), a.rate(&new, &beyond, Some((u, v)))); if s.sharp <= r.sharp * 1.5 || s.sharp < 1e-4 || s.bend < r.bend.min(0.866) - 1e-9 { continue; }
                if new.iter().map(|t| from_triangle(a.p(u), t.map(|v| a.p(v)))).fold(f64::MAX, f64::min) > off { continue; }
                // Middles of the sides that go: what lies between two vertices must stay near as well.
                if lu.iter().any(|x| new.iter().map(|t| from_triangle((a.p(u) + a.p(*x)) * 0.5, t.map(|v| a.p(v)))).fold(f64::MAX, f64::min) > off) { continue; }
                if best.as_ref().is_none_or(|b| s.sharp > b.0) { best = Some((s.sharp, u, v, ring)); if !closed.is_empty() && index.is_empty() { index = m.edges.iter().enumerate().map(|(i, e)| (key(e[0], e[1]), i as u32)).collect(); } }
            }
            if let Some((_, u, v, ring)) = best {
                to[u as usize] = v; count += 1; for f in &ring { let w = m.face_verts(*f as usize); if w.len() == 3 && w.contains(&v) { let x = w.iter().copied().find(|x| *x != u && *x != v).unwrap_or(v); if let (Some(p), Some(q)) = (index.get(&key(u, x)), index.get(&key(v, x))) { mark.push([*p, *q]); } } }
                let mut ring = ring; ring.extend(vert_corner.row(v).iter().map(|c| a.corner_face[*c as usize])); for f in ring { busy[f as usize] = true; for x in m.face_verts(f as usize) { for c in vert_corner.row(*x) { busy[a.corner_face[*c as usize] as usize] = true; } } }
            }
        }
    }
    if count == 0 { return Ok(0); }
    if let Some(Attribute { data: AttrData::Bool(b), .. }) = m.attributes.get_mut(MARK) { for [p, q] in &mark { let on = b[*p as usize] || b[*q as usize]; b[*p as usize] = on; b[*q as usize] = on; } }
    if let Some(Attribute { data: AttrData::Int(b), .. }) = m.attributes.get_mut("xen_cut_id") { for [p, q] in &mark { let id = b[*p as usize].max(b[*q as usize]); b[*p as usize] = id; b[*q as usize] = id; } }
    weld(m, &to)?; Ok(count)
}
fn turn(m: &mut Mesh, off: f64) -> usize {
    let mut new: HashMap<u32, [(u32, u32); 3]> = HashMap::new();
    {
        let Some((a, _, bad)) = look(m) else { return 0 }; let mut busy = vec![false; m.faces_len()]; let edges: HashSet<(u32, u32)> = m.edges.iter().map(|e| key(e[0], e[1])).collect(); let mut made = HashSet::new();
        for (_, f, _) in bad {
            let r = m.face(f as usize); if r.len() != 3 || busy[f as usize] { continue; } let mut best: Option<(f64, u32, [(u32, u32); 4])> = None;
            for c in r.clone() {
                let l = a.edge_corner.row(m.corner_edge[c]); if l.len() != 2 { continue; } let d = if l[0] == c as u32 { l[1] } else { l[0] }; let g = a.corner_face[d as usize]; if g == f || busy[g as usize] || m.face(g as usize).len() != 3 { continue; }
                let c = c as u32; let v = |c: u32| m.corner_vert[c as usize]; let (c1, c2) = (next_corner(m, f, c), prev_corner(m, f, c)); let d2 = prev_corner(m, g, d); let (x, y, p, q) = (v(c), v(c1), v(c2), v(d2));
                if v(d) != y || p == q || a.feature.contains(&key(x, y)) || edges.contains(&key(p, q)) || made.contains(&key(p, q)) { continue; }
                let (old, turned) = ([[x, y, p], [y, x, q]], [[p, x, q], [q, y, p]]); let beyond = a.beyond(&[f, g]); let (r, s) = (a.rate(&old, &beyond, None), a.rate(&turned, &beyond, None)); if s.sharp <= r.sharp * 1.5 || s.bend < r.bend.min(0.866) - 1e-9 { continue; }
                // How far the two diagonals pass each other by.
                let (e1, e2) = (a.p(y) - a.p(x), a.p(q) - a.p(p)); let n = e1.cross(e2); if n.length() < 1e-300 || (n.dot(a.p(p) - a.p(x)) / n.length()).abs() > off { continue; }
                if best.as_ref().is_none_or(|b| s.sharp > b.0) { best = Some((s.sharp, g, [(x, c), (y, c1), (p, c2), (q, d2)])); }
            }
            if let Some((_, g, [x, y, p, q])) = best { new.insert(f, [p, x, q]); new.insert(g, [q, y, p]); made.insert(key(p.0, q.0)); for f in [f, g] { busy[f as usize] = true; for c in m.face(f as usize) { for d in a.edge_corner.row(m.corner_edge[c]) { busy[a.corner_face[*d as usize] as usize] = true; } } } }
        }
    }
    if new.is_empty() { return 0; }
    let src = std::mem::take(m); let mut b = Builder::with_edges(&src); 
    for f in 0..src.faces_len() { match new.get(&(f as u32)) { Some(t) => { b.face(f as u32, *t); } None => { b.keep_face(f); } } }
    let mut o = b.finish(); let used: HashSet<u32> = o.corner_edge.iter().copied().collect(); let had: HashSet<u32> = src.corner_edge.iter().copied().collect(); let loose: Vec<u32> = (0..o.edges_len() as u32).filter(|e| !used.contains(e) && (*e as usize) < src.edges_len() && had.contains(e)).collect();
    if !loose.is_empty() { let _ = delete(&mut o, &Geom::edges(loose), DeleteContext::Edges); } *m = o; new.len() / 2
}

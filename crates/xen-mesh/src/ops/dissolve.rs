//! Joining faces and dropping vertices in place on linked loops, so joining costs as little as the smaller face.
use super::*;
use super::weld::root;
use crate::edit::*;
use std::{cmp::Reverse, collections::BinaryHeap};

struct Joiner { next: Vec<u32>, prev: Vec<u32>, vert: Vec<u32>, edge: Vec<u32>, live: Vec<bool>, face: Vec<u32>, parent: Vec<u32>, first: Vec<u32>, size: Vec<u32>, /// Face giving the attributes.
    rep: Vec<u32>, area: Vec<DVec3>, sides: Vec<[u32; 2]>, uses: Vec<u32>, ends: Vec<[u32; 2]>, edge_live: Vec<bool>, degree: Vec<u32>, at: Csr }
impl Joiner {
    fn new(m: &Mesh) -> Self {
        let nc = m.corners_len(); let mut next = vec![0; nc]; let mut prev = vec![0; nc]; let mut face = vec![0; nc];
        for f in 0..m.faces_len() as u32 { for c in m.face(f as usize) { let c = c as u32; let n = next_corner(m, f, c); next[c as usize] = n; prev[n as usize] = c; face[c as usize] = f; } }
        let mut sides = vec![[NONE; 2]; m.edges_len()]; let mut uses = vec![0; m.edges_len()]; for (c, &e) in m.corner_edge.iter().enumerate() { let e = e as usize; if uses[e] < 2 { sides[e][uses[e] as usize] = c as u32; } uses[e] += 1; }
        let mut degree = vec![0; m.verts_len()]; for e in &m.edges { degree[e[0] as usize] += 1; degree[e[1] as usize] += 1; }
        Self { next, prev, vert: m.corner_vert.clone(), edge: m.corner_edge.clone(), live: vec![true; nc], face, parent: (0..m.faces_len() as u32).collect(), first: m.face_offsets.iter().copied().take(m.faces_len()).collect(), size: m.face_offsets.windows(2).map(|w| w[1] - w[0]).collect(), rep: (0..m.faces_len() as u32).collect(),
            area: m.iter_faces().map(|f| newell(f.iter().map(|&v| m.positions[v as usize]))).collect(), sides, uses, ends: m.edges.clone(), edge_live: vec![true; m.edges_len()], degree, at: vert_corners(m) }
    }
    fn face_of(&mut self, c: u32) -> u32 { root(&mut self.parent, self.face[c as usize]) }
    fn other(&self, e: u32, c: u32) -> u32 { let s = self.sides[e as usize]; if self.uses[e as usize] != 2 { NONE } else if s[0] == c { s[1] } else { s[0] } }
    fn corners(&self, f: u32) -> Vec<u32> { let s = self.first[f as usize]; let mut o = Vec::with_capacity(self.size[f as usize] as usize); let mut c = s; loop { o.push(c); c = self.next[c as usize]; if c == s { return o; } } }
    /// The two faces of a manifold edge.
    fn pair(&mut self, e: u32) -> Option<(u32, u32, u32, u32)> { if !self.edge_live[e as usize] || self.uses[e as usize] != 2 { return None; } let [a, b] = self.sides[e as usize]; let (f, g) = (self.face_of(a), self.face_of(b)); (f != g).then_some((a, b, f, g)) }
    fn reverse(&mut self, f: u32) {
        let l = self.corners(f); let old: Vec<u32> = l.iter().map(|&c| self.edge[self.prev[c as usize] as usize]).collect();
        // Corner c now leads along what was the edge before it.
        for (i, &c) in l.iter().enumerate() { let e = self.edge[c as usize] as usize; let n = l[(i + 1) % l.len()]; let s = &mut self.sides[e]; if self.uses[e] <= 2 { for x in s { if *x == c { *x = n | COPY; break; } } } }
        for &e in &old { for x in &mut self.sides[e as usize] { if *x != NONE { *x &= !COPY; } } }
        for (&c, e) in l.iter().zip(old) { self.edge[c as usize] = e; let c = c as usize; std::mem::swap(&mut self.next[c], &mut self.prev[c]); } self.area[f as usize] *= -1.0;
    }
    fn kill_edge(&mut self, e: u32) { if std::mem::replace(&mut self.edge_live[e as usize], false) { for v in self.ends[e as usize] { self.degree[v as usize] -= 1; } } }
    /// Joins the two faces across e, dropping every edge of the one chain they share. False if that would leave a hole, a pinch or nothing.
    fn join(&mut self, e: u32, keep_first: bool, flip: bool) -> bool {
        let Some((mut ca, mut cb, mut fa, mut fb)) = self.pair(e) else { return false };
        if self.vert[ca as usize] == self.vert[cb as usize] { if !flip { return false; } if self.size[fa as usize] < self.size[fb as usize] { self.reverse(fa) } else { self.reverse(fb) } let Some(p) = self.pair(e) else { return false }; (ca, cb, fa, fb) = p; }
        if self.size[fa as usize] > self.size[fb as usize] { std::mem::swap(&mut ca, &mut cb); std::mem::swap(&mut fa, &mut fb); } // a: the smaller
        // The chain through e, as seen from a: corners from `lo` to `hi`.
        let (mut lo, mut hi, mut n) = (ca, ca, 1u32); let (mut bl, mut bh) = (cb, cb); let total = self.size[fa as usize];
        while n < total { let (p, q) = (self.prev[lo as usize], self.next[bl as usize]); if self.edge[p as usize] == self.edge[q as usize] && self.uses[self.edge[p as usize] as usize] == 2 { lo = p; bl = q; n += 1; } else { break; } }
        while n < total { let (p, q) = (self.next[hi as usize], self.prev[bh as usize]); if self.edge[p as usize] == self.edge[q as usize] && self.uses[self.edge[p as usize] as usize] == 2 { hi = p; bh = q; n += 1; } else { break; } }
        let left = self.size[fa as usize] + self.size[fb as usize] - 2 * n; if n == total || left < 3 { return false; }
        let mut c = self.next[hi as usize]; let mut start = true;
        while c != lo { let o = self.other(self.edge[c as usize], c); if o != NONE && self.face_of(o) == fb { return false; }
            if !start { let v = self.vert[c as usize]; for k in self.at.start[v as usize]..self.at.start[v as usize + 1] { let x = self.at.items[k as usize]; if self.live[x as usize] && self.face_of(x) == fb { return false; } } } start = false; c = self.next[c as usize]; }
        let (before_a, after_a, before_b, after_b) = (self.prev[lo as usize], self.next[hi as usize], self.prev[bh as usize], self.next[bl as usize]);
        let mut c = lo; loop { self.live[c as usize] = false; let e = self.edge[c as usize]; self.kill_edge(e); if c == hi { break; } c = self.next[c as usize]; }
        let mut c = bh; loop { self.live[c as usize] = false; if c == bl { break; } c = self.next[c as usize]; }
        self.next[before_a as usize] = after_b; self.prev[after_b as usize] = before_a; self.next[before_b as usize] = after_a; self.prev[after_a as usize] = before_b;
        let (ra, rb) = (self.rep[fa as usize], self.rep[fb as usize]);
        self.rep[fb as usize] = if keep_first { ra.min(rb) } else { let (x, y) = (self.area[fa as usize].length_squared(), self.area[fb as usize].length_squared()); if x > y || (x == y && ra > rb) { ra } else { rb } };
        self.parent[fa as usize] = fb; self.first[fb as usize] = after_b; self.size[fb as usize] = left; let s = self.area[fa as usize]; self.area[fb as usize] += s; true
    }
    /// The two live edges at a vertex that has just two.
    fn two(&self, m: &Csr, v: u32) -> Option<[u32; 2]> { if self.degree[v as usize] != 2 { return None; } let mut o = [NONE; 2]; let mut k = 0; for &e in m.row(v) { if self.edge_live[e as usize] && self.ends[e as usize].contains(&v) { if k == 2 { return None; } o[k] = e; k += 1; } } (k == 2).then_some(o) }
    fn far(&self, e: u32, v: u32) -> u32 { let [a, b] = self.ends[e as usize]; if a == v { b } else { a } }
}

fn emit(m: &mut Mesh, mut j: Joiner, gone: &[bool]) {
    let src = std::mem::take(m); let mut b = Builder::with_verts(&src); let mut keep: Vec<bool> = vec![true; src.verts_len()];
    let had = { let mut d = vec![false; src.verts_len()]; for e in &src.edges { d[e[0] as usize] = true; d[e[1] as usize] = true; } d };
    for e in 0..src.edges_len() { if j.edge_live[e] { b.edge(j.ends[e][0], j.ends[e][1], e as u32); } }
    for f in 0..src.faces_len() as u32 { let r = root(&mut j.parent, f); if std::mem::replace(&mut j.size[r as usize], 0) < 3 { continue; } let l = j.corners(r); let rep = j.rep[r as usize]; b.face(rep, l.into_iter().map(|c| (j.vert[c as usize], c))); }
    for v in 0..keep.len() { keep[v] = !gone[v] && (j.degree[v] > 0 || !had[v]); } b.drop_verts(&keep); *m = b.finish();
}
impl Joiner {
    /// Replaces the two edges at v by one. Faces left with two corners go. The new edge keeps the first one's number.
    fn drop_vert(&mut self, v: u32, [e, d]: [u32; 2], kill: bool) -> Option<u32> {
        let (u, w) = (self.far(e, v), self.far(d, v)); if u == w { return None; }
        let here: SmallVec<[u32; 4]> = self.at.row(v).iter().copied().filter(|&c| self.live[c as usize]).collect(); if self.uses[e as usize] > 2 || self.uses[d as usize] > 2 { return None; }
        let faces: SmallVec<[u32; 4]> = here.iter().map(|&c| self.face_of(c)).collect(); if !kill && faces.iter().any(|&f| self.size[f as usize] < 4) { return None; }
        for (&c, &f) in here.iter().zip(&faces) {
            let (p, n) = (self.prev[c as usize], self.next[c as usize]); self.live[c as usize] = false; self.next[p as usize] = n; self.prev[n as usize] = p; if self.first[f as usize] == c { self.first[f as usize] = n; } self.size[f as usize] -= 1;
            if self.edge[p as usize] == d { self.edge[p as usize] = e; for x in &mut self.sides[e as usize] { if *x == c { *x = p; } } }
            if self.size[f as usize] < 3 { for c in self.corners(f) { self.live[c as usize] = false; let k = self.edge[c as usize] as usize; let s = &mut self.sides[k]; if s[0] == c { s[0] = s[1]; s[1] = NONE; } else if s[1] == c { s[1] = NONE; } self.uses[k] = self.uses[k].saturating_sub(1); } }
        }
        self.edge_live[d as usize] = false; self.ends[e as usize] = [u, w]; self.degree[v as usize] = 0; Some(e)
    }
}
fn angle(a: DVec3, b: DVec3) -> f64 { a.cross(b).length().atan2(a.dot(b)) }
#[derive(PartialEq)] struct Cost(f64);
impl Eq for Cost {} impl PartialOrd for Cost { fn partial_cmp(&self, o: &Self) -> Option<std::cmp::Ordering> { Some(self.cmp(o)) } } impl Ord for Cost { fn cmp(&self, o: &Self) -> std::cmp::Ordering { self.0.total_cmp(&o.0) } }

/// Merges faces that meet flatter than `angle` (radians), then drops vertices on straight edges.
pub fn dissolve_limit(m: &mut Mesh, angle: f32, delimit: Delimit, verts: Option<&[u32]>, edges: Option<&[u32]>) -> Result<()> { dissolve_limit_ex(m, &LimitOptions { angle, delimit, boundaries: false }, verts, edges) }
pub fn dissolve_limit_ex(m: &mut Mesh, opt: &LimitOptions, verts: Option<&[u32]>, edges: Option<&[u32]>) -> Result<()> {
    let limit = opt.angle as f64; if limit.is_nan() || limit < 0.0 { return Err(XenError::invalid(format!("angle limit is {limit}; it must be 0 or more, in radians"))); }
    let (on_v, on_e) = (flags_or_all(m.verts_len(), verts, "vertex")?, flags_or_all(m.edges_len(), edges, "edge")?); let mut j = Joiner::new(m); let d = opt.delimit;
    let (seam, sharp, mat) = (m.bools("uv_seam", Domain::Edge), m.bools("sharp_edge", Domain::Edge), m.ints("material_index", Domain::Face)); let uvs: Vec<&[Vec2]> = m.uv_maps.iter().filter_map(|u| m.uv(u)).collect();
    let near = |a: Vec2, b: Vec2| a.distance_squared(b) < 1e-10;
    // Edges that may never go.
    let mut free: Vec<bool> = (0..m.edges_len()).map(|e| {
        if !on_e[e] || j.uses[e] != 2 { return false; } let [a, b] = j.sides[e]; let (fa, fb) = (j.face[a as usize], j.face[b as usize]);
        if m.corner_vert[a as usize] == m.corner_vert[b as usize] || fa == fb { return false; }
        !(d.seam && seam.is_some_and(|s| s[e]) || d.sharp && sharp.is_some_and(|s| s[e]) || d.material && mat.is_some_and(|x| x[fa as usize] != x[fb as usize])
            || d.uv && uvs.iter().any(|u| !near(u[a as usize], u[next_corner(m, fb, b) as usize]) || !near(u[b as usize], u[next_corner(m, fa, a) as usize])))
    }).collect();
    let mut seen: Vec<DVec3> = j.area.clone(); let mut heap = BinaryHeap::new();
    // An edge's lowest entry is enough: once reached it is weighed afresh. The others would only fill the queue.
    let mut lowest = vec![f64::INFINITY; m.edges_len()];
    let cost = |j: &mut Joiner, e: u32| j.pair(e).map(|(_, _, f, g)| angle(j.area[f as usize], j.area[g as usize]));
    // Blender compares angles strictly; a hair of tolerance keeps truly flat faces in at limit 0.
    let limit_e = limit.max(1e-7);
    for e in 0..m.edges_len() as u32 { if free[e as usize] && let Some(c) = cost(&mut j, e) && c < limit_e { lowest[e as usize] = c; heap.push(Reverse((Cost(c), e))); } }
    while let Some(Reverse((c, e))) = heap.pop() {
        if !free[e as usize] || c.0 != lowest[e as usize] { continue; } lowest[e as usize] = f64::INFINITY; let Some(now) = cost(&mut j, e) else { continue }; if now > c.0 + 1e-9 + limit * 1e-6 { if now < limit_e { lowest[e as usize] = now; heap.push(Reverse((Cost(now), e))); } continue; }
        let Some((_, _, f, g)) = j.pair(e) else { continue }; let (small, big) = if j.size[f as usize] <= j.size[g as usize] { (f, g) } else { (g, f) };
        let old_small = seen[small as usize]; let drift = (limit * 1e-3).max(1e-9); let list = if j.size[small as usize] < 1 { vec![] } else { j.corners(small) }; let (ns, nb) = (j.area[small as usize], j.area[big as usize]); let sum = ns + nb;
        if !j.join(e, false, false) { free[e as usize] = false; continue; }
        // Look again at the border edges whose angle has changed.
        let mut look = |j: &mut Joiner, cs: Vec<u32>| for c in cs { if !j.live[c as usize] { continue; } let e = j.edge[c as usize]; if free[e as usize] && let Some(x) = cost(j, e) && x < limit_e.min(lowest[e as usize]) { lowest[e as usize] = x; heap.push(Reverse((Cost(x), e))); } };
        let r = j.face_of(j.first[big as usize]); if angle(sum, seen[big as usize]) > drift { seen[r as usize] = sum; let cs = j.corners(r); look(&mut j, cs); } else if angle(sum, old_small) > drift { look(&mut j, list); }
    }
    // Vertices between two edges.
    let ve = vert_edges(m); let mut lists: Vec<Option<[u32; 2]>> = vec![None; m.verts_len()]; let mut gone = vec![false; m.verts_len()];
    for v in 0..m.verts_len() as u32 { if on_v[v as usize] { lists[v as usize] = j.two(&ve, v); } }
    let bend = |j: &Joiner, l: &[Option<[u32; 2]>], v: u32| { let [e, d] = l[v as usize]?; let p = |v: u32| m.positions[v as usize].as_dvec3(); let (u, w) = (j.far(e, v), j.far(d, v)); (u != w).then(|| angle(p(v) - p(u), p(w) - p(v))) };
    let same = |s: Option<&[bool]>, l: [u32; 2]| s.is_none_or(|s| s[l[0] as usize] == s[l[1] as usize]);
    // Pairs already joined by an edge: only those next to a candidate matter.
    let mut by = vec![false; m.verts_len()]; for v in 0..m.verts_len() as u32 { if let Some(l) = lists[v as usize] { for e in l { by[j.far(e, v) as usize] = true; } } }
    let mut exists = std::collections::HashSet::new(); for e in 0..m.edges_len() { let [a, b] = j.ends[e]; if j.edge_live[e] && by[a as usize] && by[b as usize] { exists.insert((a.min(b), a.max(b))); } }
    let mut heap = BinaryHeap::new(); let limit_v = limit.max(1e-7);
    let put = |heap: &mut BinaryHeap<_>, j: &Joiner, l: &[Option<[u32; 2]>], v: u32| if let (Some(c), Some(x)) = (bend(j, l, v), l[v as usize]) { let c = if opt.boundaries && j.at.row(v).iter().any(|&c| j.live[c as usize]) { 0.0 } else { c }; if (c < limit_v) && (!d.seam || same(seam, x)) && (!d.sharp || same(sharp, x)) { heap.push(Reverse((Cost(c), v))); } };
    for v in 0..m.verts_len() as u32 { if lists[v as usize].is_some() { put(&mut heap, &j, &lists, v); } }
    while let Some(Reverse((c, v))) = heap.pop() {
        let Some(l) = lists[v as usize] else { continue }; let Some(now) = bend(&j, &lists, v) else { continue }; if !opt.boundaries && now > c.0 + 1e-9 + limit * 1e-6 { if now < limit_v { heap.push(Reverse((Cost(now), v))); } continue; }
        let (u, w) = (j.far(l[0], v), j.far(l[1], v)); if exists.contains(&(u.min(w), u.max(w))) { continue; }
        let Some(e) = j.drop_vert(v, l, false) else { continue }; gone[v as usize] = true; lists[v as usize] = None; exists.insert((u.min(w), u.max(w)));
        for x in [u, w] { if let Some(k) = &mut lists[x as usize] { for k in k { if *k == l[1] { *k = e; } } put(&mut heap, &j, &lists, x); } }
    }
    emit(m, j, &gone); Ok(())
}
/// Drops the vertices that lost an edge and now join just two.
fn drop_between(m: &Mesh, j: &mut Joiner, which: &[bool], gone: &mut [bool]) {
    let ve = vert_edges(m); let mut moved: std::collections::HashMap<u32, u32> = Default::default(); // an edge folded into another
    for v in 0..m.verts_len() as u32 { if !which[v as usize] || j.degree[v as usize] != 2 { continue; }
        let mut l: SmallVec<[u32; 2]> = SmallVec::new(); for &e in ve.row(v) { let mut e = e; while let Some(&x) = moved.get(&e) { e = x; } if j.edge_live[e as usize] && j.ends[e as usize].contains(&v) && !l.contains(&e) { l.push(e); } }
        if l.len() == 2 && let Some(e) = j.drop_vert(v, [l[0], l[1]], true) { moved.insert(l[1], e); gone[v as usize] = true; } }
}
pub fn dissolve_verts(m: &mut Mesh, verts: &[u32]) -> Result<()> {
    let on = flags(m.verts_len(), verts, "vertex")?; let mut j = Joiner::new(m); let mut gone = vec![false; m.verts_len()];
    // A vertex between two edges only goes by itself and the faces beside it stay two; the count is taken before any joining changes it.
    let through: Vec<bool> = on.iter().zip(&j.degree).map(|(&o, &d)| o && d != 2).collect();
    for e in 0..m.edges_len() as u32 { if m.edges[e as usize].iter().any(|&v| through[v as usize]) { j.join(e, false, true); } }
    drop_between(m, &mut j, &on, &mut gone); for v in 0..on.len() { if on[v] && j.degree[v] == 0 { gone[v] = true; } } emit(m, j, &gone); Ok(())
}
/// `use_verts`: also dissolve vertices left between two edges.
pub fn dissolve_edges(m: &mut Mesh, edges: &[u32], use_verts: bool) -> Result<()> {
    let on = flags(m.edges_len(), edges, "edge")?; let mut j = Joiner::new(m); let mut gone = vec![false; m.verts_len()]; let mut touched = vec![false; m.verts_len()];
    for e in 0..on.len() as u32 { if on[e as usize] { j.join(e, false, true); } }
    if use_verts { for e in 0..on.len() { if on[e] && !j.edge_live[e] { for v in m.edges[e] { touched[v as usize] = true; } } } drop_between(m, &mut j, &touched, &mut gone); }
    emit(m, j, &gone); Ok(())
}
/// Each connected group of faces becomes one face. Groups with a hole, or that touch themselves at a point, stay as they are.
pub fn dissolve_faces(m: &mut Mesh, faces: &[u32], use_verts: bool) -> Result<()> {
    let on = flags(m.faces_len(), faces, "face")?; let mut j = Joiner::new(m); let mut touched = vec![false; m.verts_len()]; let mut gone = vec![false; m.verts_len()];
    let mut group: Vec<u32> = (0..m.faces_len() as u32).collect(); let inner = |j: &Joiner, e: usize| j.uses[e] == 2 && j.sides[e].iter().all(|&c| on[j.face[c as usize] as usize]) && m.corner_vert[j.sides[e][0] as usize] != m.corner_vert[j.sides[e][1] as usize];
    let inner: Vec<bool> = (0..m.edges_len()).map(|e| inner(&j, e)).collect(); for (e, i) in inner.iter().enumerate() { if *i { super::weld::union(&mut group, j.face[j.sides[e][0] as usize], j.face[j.sides[e][1] as usize]); } }
    let mut border = vec![0u32; m.faces_len()]; let mut start = vec![NONE; m.faces_len()]; let mut members = vec![0u32; m.faces_len()];
    for f in 0..m.faces_len() as u32 { if on[f as usize] { members[root(&mut group, f) as usize] += 1; } }
    for c in 0..m.corners_len() as u32 { let f = j.face[c as usize]; if on[f as usize] && !inner[m.corner_edge[c as usize] as usize] { let g = root(&mut group, f) as usize; border[g] += 1; if start[g] == NONE { start[g] = c; } } }
    let mut done = vec![false; m.faces_len()];
    for g in 0..m.faces_len() { if members[g] < 2 || start[g] == NONE { continue; }
        let mut l = vec![]; let mut c = start[g]; loop { l.push(c); if l.len() > border[g] as usize { break; } c = j.next[c as usize]; while inner[j.edge[c as usize] as usize] { let o = j.other(j.edge[c as usize], c); c = j.next[o as usize]; } if c == start[g] { break; } }
        let mut vs: Vec<u32> = l.iter().map(|&c| j.vert[c as usize]).collect(); vs.sort_unstable(); vs.dedup(); if l.len() != border[g] as usize || vs.len() != l.len() || l.len() < 3 { continue; }
        for (i, &c) in l.iter().enumerate() { let n = l[(i + 1) % l.len()]; j.next[c as usize] = n; } for (i, &c) in l.iter().enumerate() { j.prev[l[(i + 1) % l.len()] as usize] = c; } done[g] = true; j.first[g] = l[0]; j.size[g] = l.len() as u32;
    }
    for f in 0..m.faces_len() as u32 { let g = root(&mut group, f); if done[g as usize] { j.parent[f as usize] = g; } }
    for c in 0..m.corners_len() { let g = root(&mut group, j.face[c]); if done[g as usize] && inner[m.corner_edge[c] as usize] { j.live[c] = false; } }
    for e in 0..m.edges_len() { if inner[e] && done[root(&mut group, j.face[j.sides[e][0] as usize]) as usize] { j.kill_edge(e as u32); for v in m.edges[e] { touched[v as usize] = true; } } }
    if use_verts { drop_between(m, &mut j, &touched, &mut gone); }
    emit(m, j, &gone); Ok(())
}

//! The surface under a brush: positions, normals, neighbours and a tree over the vertices that is refitted only where something moved.
use rayon::prelude::*;
use xen_core::{shading::{acos, unit}, *};

pub const NONE: u32 = u32::MAX;
pub type Ring = SmallVec<[u32; 12]>;

/// Who is next to whom.
#[derive(Clone, Debug)]
pub enum Topo {
    Fixed { corner_vert: Vec<u32>, offsets: Vec<u32>, faces_at: Vec<u32>, faces: Vec<u32>, ring_at: Vec<u32>, ring: Vec<u32>, open: Vec<bool> },
    /// Triangles that change under the brush. Dead ones have NONE as their first corner; a dead vertex has no faces.
    Tris { tri: Vec<[u32; 3]>, faces: Vec<SmallVec<[u32; 8]>> },
}
/// Row starts and members, by counting.
fn rows(n: usize, items: impl Iterator<Item = (u32, u32)> + Clone) -> (Vec<u32>, Vec<u32>) {
    let mut at = vec![0u32; n + 1]; let mut total = 0; for (k, _) in items.clone() { at[k as usize + 1] += 1; total += 1; } for i in 0..n { at[i + 1] += at[i]; }
    let mut next = at.clone(); let mut out = vec![0; total]; for (k, v) in items { let i = &mut next[k as usize]; out[*i as usize] = v; *i += 1; } (at, out)
}
impl Topo {
    pub fn fixed(m: &Mesh) -> Self {
        let n = m.verts_len(); let (a, b) = rayon::join(
            || rows(n, (0..m.faces_len()).flat_map(|f| m.face_verts(f).iter().map(move |v| (*v, f as u32)))),
            || rows(n, m.edges.iter().flat_map(|e| [(e[0], e[1]), (e[1], e[0])])));
        let mut uses = vec![0u8; m.edges_len()]; for e in &m.corner_edge { let u = &mut uses[*e as usize]; *u = u.saturating_add(1); }
        let mut open = vec![false; n]; for (e, u) in m.edges.iter().zip(&uses) { if *u != 2 { open[e[0] as usize] = true; open[e[1] as usize] = true; } }
        Self::Fixed { corner_vert: m.corner_vert.clone(), offsets: if m.face_offsets.is_empty() { vec![0] } else { m.face_offsets.clone() }, faces_at: a.0, faces: a.1, ring_at: b.0, ring: b.1, open }
    }
    pub fn tris(n: usize, tri: Vec<[u32; 3]>) -> Self { let mut faces: Vec<SmallVec<[u32; 8]>> = vec![SmallVec::new(); n]; for (f, t) in tri.iter().enumerate() { if t[0] != NONE { for v in t { faces[*v as usize].push(f as u32); } } } Self::Tris { tri, faces } }
    #[inline] pub fn faces_len(&self) -> usize { match self { Self::Fixed { offsets, .. } => offsets.len() - 1, Self::Tris { tri, .. } => tri.len() } }
    #[inline] pub fn face(&self, f: u32) -> &[u32] { match self { Self::Fixed { corner_vert, offsets, .. } => &corner_vert[offsets[f as usize] as usize..offsets[f as usize + 1] as usize], Self::Tris { tri, .. } => &tri[f as usize] } }
    #[inline] pub fn faces(&self, v: u32) -> &[u32] { match self { Self::Fixed { faces_at, faces, .. } => &faces[faces_at[v as usize] as usize..faces_at[v as usize + 1] as usize], Self::Tris { faces, .. } => &faces[v as usize] } }
    /// Vertices joined by an edge.
    pub fn ring(&self, v: u32) -> Ring {
        match self {
            Self::Fixed { ring_at, ring, .. } => Ring::from_slice(&ring[ring_at[v as usize] as usize..ring_at[v as usize + 1] as usize]),
            Self::Tris { tri, faces } => { let mut o = Ring::new(); for f in &faces[v as usize] { for w in tri[*f as usize] { if w != v && !o.contains(&w) { o.push(w); } } } o }
        }
    }
    /// On an edge that has not exactly two faces.
    pub fn open(&self, v: u32) -> bool {
        match self { Self::Fixed { open, .. } => open[v as usize], Self::Tris { tri, faces } => { let mut o = Ring::new(); for f in &faces[v as usize] { for w in tri[*f as usize] { if w != v { if let Some(i) = o.iter().position(|x| *x == w) { o.swap_remove(i); } else { o.push(w); } } } } !o.is_empty() } }
    }
}

#[derive(Clone, Debug)]
struct Node { lo: Vec3, hi: Vec3, up: u32, /// Two nodes, or NONE and a leaf.
    kids: [u32; 2] }
#[derive(Clone, Debug)]
struct Leaf { verts: Vec<u32>, node: u32 }
/// Boxes over the vertices; each leaf's box holds all faces at its vertices.
#[derive(Clone, Debug, Default)]
pub struct Tree { nodes: Vec<Node>, leaves: Vec<Leaf>, owner: Vec<u32> }
const LEAF: usize = 256;

#[derive(Clone, Debug)]
pub struct Surf {
    pub pos: Vec<Vec3>, pub nor: Vec<Vec3>,
    /// As they were when the stroke began.
    pub orig: Vec<Vec3>, pub orig_nor: Vec<Vec3>,
    pub topo: Topo, tree: Tree,
    /// Leaves where `pos` and `orig` differ.
    dirty: Vec<u32>, is_dirty: Vec<bool>,
    mark: Vec<u32>, epoch: u32,
}
fn split(pos: &[Vec3], v: &mut [u32]) -> (Vec3, Vec3, usize) {
    let f = |a: (Vec3, Vec3), i: &u32| { let p = pos[*i as usize]; (a.0.min(p), a.1.max(p)) }; let id = (Vec3::INFINITY, Vec3::NEG_INFINITY);
    let (lo, hi) = if v.len() > 1 << 16 { v.par_iter().fold(|| id, f).reduce(|| id, |a, b| (a.0.min(b.0), a.1.max(b.1))) } else { v.iter().fold(id, f) };
    let s = hi - lo; let k = if s.x >= s.y && s.x >= s.z { 0 } else if s.y >= s.z { 1 } else { 2 }; let mid = v.len() / 2;
    if v.len() > LEAF { v.select_nth_unstable_by(mid, |a, b| pos[*a as usize][k].total_cmp(&pos[*b as usize][k])); } (lo, hi, mid)
}
fn part(pos: &[Vec3], v: &mut [u32], out: &mut Vec<Vec<u32>>) {
    if v.len() <= LEAF { if !v.is_empty() { out.push(v.to_vec()); } return; } let (_, _, mid) = split(pos, v); let (a, b) = v.split_at_mut(mid);
    if v_len_big(a) { let (mut x, mut y) = (vec![], vec![]); rayon::join(|| part(pos, a, &mut x), || part(pos, b, &mut y)); out.append(&mut x); out.append(&mut y); } else { part(pos, a, out); part(pos, b, out); }
}
fn v_len_big(v: &[u32]) -> bool { v.len() > 1 << 13 }
impl Tree {
    fn build(pos: &[Vec3], live: Vec<u32>) -> Self {
        let mut v = live; let mut l = vec![]; part(pos, &mut v, &mut l); let mut t = Tree { nodes: vec![], leaves: l.into_iter().map(|verts| Leaf { verts, node: 0 }).collect(), owner: vec![NONE; pos.len()] };
        for (i, l) in t.leaves.iter().enumerate() { for v in &l.verts { t.owner[*v as usize] = i as u32; } } if !t.leaves.is_empty() { let n = t.leaves.len(); t.over(0, n, NONE); } t
    }
    /// The leaves lie in the order of the splits, so halving that row gives compact nodes.
    fn over(&mut self, a: usize, b: usize, up: u32) -> u32 {
        let i = self.nodes.len() as u32; self.nodes.push(Node { lo: Vec3::ZERO, hi: Vec3::ZERO, up, kids: [NONE, a as u32] });
        if b - a == 1 { self.leaves[a].node = i; } else { let m = (a + b) / 2; let l = self.over(a, m, i); let r = self.over(m, b, i); self.nodes[i as usize].kids = [l, r]; } i
    }
}
#[inline] fn gap(lo: Vec3, hi: Vec3, p: Vec3) -> f32 { (lo - p).max(p - hi).max(Vec3::ZERO).length_squared() }
/// The point of a triangle nearest to `p`, with the three weights. After Ericson, Real-Time Collision Detection, 5.1.5.
pub fn on_triangle(p: Vec3, a: Vec3, b: Vec3, c: Vec3) -> (Vec3, [f32; 3]) {
    let (ab, ac, ap) = (b - a, c - a, p - a); let (d1, d2) = (ab.dot(ap), ac.dot(ap)); if d1 <= 0.0 && d2 <= 0.0 { return (a, [1.0, 0.0, 0.0]); }
    let bp = p - b; let (d3, d4) = (ab.dot(bp), ac.dot(bp)); if d3 >= 0.0 && d4 <= d3 { return (b, [0.0, 1.0, 0.0]); }
    let vc = d1 * d4 - d3 * d2; if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 { let v = d1 / (d1 - d3); return (a + ab * v, [1.0 - v, v, 0.0]); }
    let cp = p - c; let (d5, d6) = (ab.dot(cp), ac.dot(cp)); if d6 >= 0.0 && d5 <= d6 { return (c, [0.0, 0.0, 1.0]); }
    let vb = d5 * d2 - d1 * d6; if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 { let w = d2 / (d2 - d6); return (a + ac * w, [1.0 - w, 0.0, w]); }
    let va = d3 * d6 - d5 * d4; if va <= 0.0 && d4 - d3 >= 0.0 && d5 - d6 >= 0.0 { let w = (d4 - d3) / (d4 - d3 + (d5 - d6)); return (b + (c - b) * w, [0.0, 1.0 - w, w]); }
    let s = va + vb + vc; if s == 0.0 { return (a, [1.0, 0.0, 0.0]); } let (v, w) = (vb / s, vc / s); (a + ab * v + ac * w, [1.0 - v - w, v, w])
}
/// Where on a surface: the face, its three corners used and their weights.
#[derive(Clone, Copy, Debug)]
pub struct Hit { pub co: Vec3, pub face: u32, pub verts: [u32; 3], pub weights: [f32; 3], pub dist: f32 }

impl Surf {
    pub fn new(m: &Mesh) -> Self { let t = Topo::fixed(m); Self::with(m.positions.clone(), t) }
    pub fn with(pos: Vec<Vec3>, topo: Topo) -> Self {
        let n = pos.len(); let live = match &topo { Topo::Fixed { .. } => (0..n as u32).collect(), Topo::Tris { faces, .. } => (0..n as u32).filter(|v| !faces[*v as usize].is_empty()).collect() };
        let tree = Tree::build(&pos, live); let nl = tree.leaves.len();
        let mut s = Self { orig: pos.clone(), nor: vec![], orig_nor: vec![], pos, topo, tree, dirty: vec![], is_dirty: vec![false; nl], mark: vec![0; n], epoch: 0 };
        s.nor = (0..n as u32).into_par_iter().with_min_len(1024).map(|v| s.normal(v)).collect(); s.orig_nor = s.nor.clone(); let all: Vec<u32> = (0..nl as u32).collect(); s.refit(&all, true); s
    }
    /// Whether this was made for these very points and faces.
    pub fn fits(&self, m: &Mesh) -> bool {
        let Topo::Fixed { corner_vert, offsets, ring, .. } = &self.topo else { return false }; let same = |a: &[u32], b: &[u32]| a.len() == b.len() && a.par_chunks(1 << 16).zip(b.par_chunks(1 << 16)).all(|(a, b)| a == b);
        self.orig.len() == m.verts_len() && ring.len() == 2 * m.edges_len() && self.orig.par_chunks(1 << 15).zip(m.positions.par_chunks(1 << 15)).all(|(a, b)| a == b) && same(corner_vert, &m.corner_vert) && (offsets == &m.face_offsets || m.face_offsets.is_empty() && offsets.len() == 1)
    }
    pub fn len(&self) -> usize { self.pos.len() }
    pub fn is_empty(&self) -> bool { self.pos.is_empty() }
    pub fn face_normal(&self, f: u32) -> Vec3 {
        let v = self.topo.face(f); let mut a = self.pos[v[v.len() - 1] as usize]; let mut n = Vec3::ZERO; for i in v { let b = self.pos[*i as usize]; n += Vec3::new((a.y - b.y) * (a.z + b.z), (a.z - b.z) * (a.x + b.x), (a.x - b.x) * (a.y + b.y)); a = b; } unit(n)
    }
    /// The faces' normals weighted by their angles, as shading has it.
    pub fn normal(&self, v: u32) -> Vec3 {
        let o = self.pos[v as usize]; let mut n = Vec3::ZERO; for f in self.topo.faces(v) {
            let c = self.topo.face(*f); let k = c.len(); let Some(i) = c.iter().position(|x| *x == v) else { continue }; let p = |i: usize| unit(self.pos[c[i % k] as usize] - o); n += self.face_normal(*f) * acos(p(i + 1).dot(p(i + k - 1)));
        } let u = unit(n); if u != Vec3::ZERO { return u; } let u = unit(o); if u == Vec3::ZERO { Vec3::Z } else { u }
    }
    fn leaf_box(&self, l: u32, orig: bool) -> (Vec3, Vec3) {
        let (mut lo, mut hi) = (Vec3::INFINITY, Vec3::NEG_INFINITY); let mut add = |v: u32| { let p = self.pos[v as usize]; lo = lo.min(p); hi = hi.max(p); if orig { let p = self.orig[v as usize]; lo = lo.min(p); hi = hi.max(p); } };
        for v in &self.tree.leaves[l as usize].verts { add(*v); match &self.topo { Topo::Fixed { faces_at, faces, corner_vert, offsets, .. } => for f in &faces[faces_at[*v as usize] as usize..faces_at[*v as usize + 1] as usize] { for w in &corner_vert[offsets[*f as usize] as usize..offsets[*f as usize + 1] as usize] { add(*w); } }, Topo::Tris { tri, faces } => for f in &faces[*v as usize] { for w in tri[*f as usize] { add(w); } } } } (lo, hi)
    }
    /// New boxes for these leaves and what holds them. While a stroke runs they hold the first shape as well.
    fn refit(&mut self, leaves: &[u32], all: bool) {
        let b: Vec<(Vec3, Vec3)> = leaves.par_iter().map(|l| self.leaf_box(*l, !all)).collect(); let mut ups = vec![];
        for (l, (lo, hi)) in leaves.iter().zip(b) { let n = self.tree.leaves[*l as usize].node; let x = &mut self.tree.nodes[n as usize]; x.lo = lo; x.hi = hi; if x.up != NONE { ups.push(x.up); } }
        if all { for i in (0..self.tree.nodes.len()).rev() { self.join(i as u32); } return; }
        // Parents come before their children, so the highest number first.
        let mut heap: std::collections::BinaryHeap<u32> = ups.into(); let mut last = NONE; while let Some(i) = heap.pop() { if i == last { continue; } last = i; self.join(i); let u = self.tree.nodes[i as usize].up; if u != NONE { heap.push(u); } }
    }
    fn join(&mut self, i: u32) { let k = self.tree.nodes[i as usize].kids; if k[0] == NONE { return; } let (a, b) = (&self.tree.nodes[k[0] as usize], &self.tree.nodes[k[1] as usize]); let (lo, hi) = (a.lo.min(b.lo), a.hi.max(b.hi)); let n = &mut self.tree.nodes[i as usize]; n.lo = lo; n.hi = hi; }
    /// Leaves whose box passes `keep`.
    pub fn leaves(&self, keep: impl Fn(Vec3, Vec3) -> bool) -> Vec<u32> {
        let mut o = vec![]; if self.tree.nodes.is_empty() { return o; } let mut st = vec![0u32]; while let Some(i) = st.pop() { let n = &self.tree.nodes[i as usize]; if !keep(n.lo, n.hi) { continue; } if n.kids[0] == NONE { o.push(n.kids[1]); } else { st.extend(n.kids); } } o
    }
    pub fn leaf(&self, l: u32) -> &[u32] { &self.tree.leaves[l as usize].verts }
    pub fn leaves_len(&self) -> usize { self.tree.leaves.len() }
    /// Every vertex that `f` gives something for, among the leaves within `r` of `p`.
    pub fn near<T: Send>(&self, p: Vec3, r: f32, f: impl Fn(u32) -> Option<T> + Sync) -> Vec<(u32, T)> { let l = self.leaves(|lo, hi| gap(lo, hi, p) <= r * r); self.over(&l, f) }
    pub fn over<T: Send>(&self, l: &[u32], f: impl Fn(u32) -> Option<T> + Sync) -> Vec<(u32, T)> {
        if l.len() < 4 { return l.iter().flat_map(|l| self.leaf(*l).iter().filter_map(|v| f(*v).map(|x| (*v, x)))).collect(); }
        let parts: Vec<Vec<(u32, T)>> = l.par_iter().map(|l| self.leaf(*l).iter().filter_map(|v| f(*v).map(|x| (*v, x))).collect()).collect(); let mut o = Vec::with_capacity(parts.iter().map(|p| p.len()).sum()); for p in parts { o.extend(p); } o
    }
    /// Leaves a line passes within `r` of.
    pub fn along(&self, p: Vec3, d: Vec3, r: f32) -> Vec<u32> { self.leaves(|lo, hi| { let (c, h) = ((lo + hi) * 0.5, (hi - lo).length() * 0.5); let v = c - p; (v - d * v.dot(d)).length() <= r + h }) }
    /// The nearest place on the surface (or on its first shape). None for a mesh without faces.
    pub fn nearest(&self, p: Vec3, orig: bool) -> Option<Hit> {
        if self.tree.nodes.is_empty() { return None; } let q = if orig { &self.orig } else { &self.pos }; let mut best: Option<Hit> = None; let mut b2 = f32::INFINITY;
        let mut st = vec![(0.0f32, 0u32)]; while let Some((d, i)) = st.pop() {
            if d >= b2 { continue; } let n = &self.tree.nodes[i as usize];
            if n.kids[0] == NONE { for v in self.leaf(n.kids[1]) { for f in self.topo.faces(*v) { let c = self.topo.face(*f); if c.iter().min() != Some(v) && self.tree.owner[*c.iter().min().unwrap_or(v) as usize] == n.kids[1] { continue; }
                for k in 1..c.len() - 1 { let t = [c[0], c[k], c[k + 1]]; let (h, w) = on_triangle(p, q[t[0] as usize], q[t[1] as usize], q[t[2] as usize]); let e = h.distance_squared(p); if e < b2 { b2 = e; best = Some(Hit { co: h, face: *f, verts: t, weights: w, dist: e.sqrt() }); } } } } }
            else { let g = |k: u32| { let n = &self.tree.nodes[k as usize]; (gap(n.lo, n.hi, p), k) }; let (a, b) = (g(n.kids[0]), g(n.kids[1])); if a.0 < b.0 { st.push(b); st.push(a); } else { st.push(a); st.push(b); } }
        } best
    }
    /// The first place a ray meets.
    pub fn ray(&self, p: Vec3, d: Vec3, orig: bool) -> Option<Hit> {
        if self.tree.nodes.is_empty() { return None; } let q = if orig { &self.orig } else { &self.pos }; let inv = d.recip(); let mut best: Option<Hit> = None; let mut far = f32::INFINITY;
        let enter = |k: u32| { let n = &self.tree.nodes[k as usize]; let (a, b) = ((n.lo - p) * inv, (n.hi - p) * inv); let (t0, t1) = (a.min(b).max_element(), a.max(b).min_element()); if t0.max(0.0) <= t1 { t0.max(0.0) } else { f32::INFINITY } };
        let mut st = vec![(enter(0), 0u32)]; while let Some((t, i)) = st.pop() {
            if t >= far { continue; } let n = &self.tree.nodes[i as usize];
            if n.kids[0] == NONE { for v in self.leaf(n.kids[1]) { for f in self.topo.faces(*v) { let c = self.topo.face(*f); for k in 1..c.len() - 1 {
                let t = [c[0], c[k], c[k + 1]]; let [a, b, c] = t.map(|i| q[i as usize]); let (e1, e2) = (b - a, c - a); let h = d.cross(e2); let det = e1.dot(h); if det.abs() < 1e-20 { continue; } let s = (p - a) / det; let u = s.dot(h); let w = s.cross(e1); let v = d.dot(w); if u < -1e-6 || v < -1e-6 || u + v > 1.0 + 1e-6 { continue; }
                let x = e2.dot(w); if x > 0.0 && x < far { far = x; best = Some(Hit { co: p + d * x, face: *f, verts: t, weights: [1.0 - u - v, u, v], dist: x }); } } } } }
            else { let (a, b) = ((enter(n.kids[0]), n.kids[0]), (enter(n.kids[1]), n.kids[1])); if a.0 < b.0 { st.push(b); st.push(a); } else { st.push(a); st.push(b); } }
        } best
    }
    fn stamp(&mut self) -> u32 { self.epoch = self.epoch.wrapping_add(1); if self.epoch == 0 { self.mark.fill(0); self.epoch = 1; } self.epoch }
    /// Moves vertices, then mends normals and boxes about them.
    pub fn put(&mut self, new: &[(u32, Vec3)]) {
        if new.is_empty() { return; } for (v, p) in new { if p.is_finite() { self.pos[*v as usize] = *p; } } self.mend(new.iter().map(|x| x.0));
    }
    pub fn mend(&mut self, moved: impl Iterator<Item = u32>) {
        let e = self.stamp(); let mut hit = vec![]; for v in moved { for f in self.topo.faces(v) { for w in self.topo.face(*f) { let m = &mut self.mark[*w as usize]; if *m != e { *m = e; hit.push(*w); } } } if self.mark[v as usize] != e { self.mark[v as usize] = e; hit.push(v); } }
        let n: Vec<Vec3> = hit.par_iter().with_min_len(256).map(|v| self.normal(*v)).collect(); let mut leaves = vec![]; for (v, n) in hit.iter().zip(n) { self.nor[*v as usize] = n; let l = self.tree.owner[*v as usize]; if l != NONE { leaves.push(l); } }
        leaves.sort_unstable(); leaves.dedup(); for l in &leaves { if !std::mem::replace(&mut self.is_dirty[*l as usize], true) { self.dirty.push(*l); } } self.refit(&leaves, false);
    }
    /// The present shape becomes the first shape of what comes next.
    pub fn settle(&mut self) {
        let d = std::mem::take(&mut self.dirty); for l in &d { self.is_dirty[*l as usize] = false; for v in &self.tree.leaves[*l as usize].verts { self.orig[*v as usize] = self.pos[*v as usize]; self.orig_nor[*v as usize] = self.nor[*v as usize]; } } self.refit(&d, false);
    }
    /// How many vertices changed place since the last [`Self::settle`], and which.
    pub fn changed(&self) -> Vec<u32> { self.dirty.iter().flat_map(|l| self.tree.leaves[*l as usize].verts.iter().copied()).filter(|v| self.pos[*v as usize] != self.orig[*v as usize]).collect() }

    // ---- for surfaces whose triangles change ----
    /// A new vertex beside another one.
    pub fn grow(&mut self, p: Vec3, o: Vec3, n: Vec3, on: Vec3, beside: u32) -> u32 {
        let v = self.pos.len() as u32; self.pos.push(p); self.orig.push(o); self.nor.push(n); self.orig_nor.push(on); self.mark.push(0); if let Topo::Tris { faces, .. } = &mut self.topo { faces.push(SmallVec::new()); }
        let l = self.tree.owner[beside as usize]; self.tree.owner.push(l); if l != NONE { self.tree.leaves[l as usize].verts.push(v); } v
    }
    /// Splits leaves that grew and drops dead vertices from those of `verts`.
    pub fn balance(&mut self, verts: &[u32]) {
        let mut l: Vec<u32> = verts.iter().map(|v| self.tree.owner[*v as usize]).filter(|l| *l != NONE).collect(); l.sort_unstable(); l.dedup(); let mut fit = vec![];
        for i in l {
            let mut v = std::mem::take(&mut self.tree.leaves[i as usize].verts); if let Topo::Tris { faces, .. } = &self.topo { v.retain(|v| { let live = !faces[*v as usize].is_empty(); if !live { self.tree.owner[*v as usize] = NONE; } live }); }
            if v.len() <= 2 * LEAF { self.tree.leaves[i as usize].verts = v; fit.push(i); continue; }
            let mut parts = vec![]; part(&self.pos, &mut v, &mut parts); let node = self.tree.leaves[i as usize].node; let first = self.tree.leaves.len(); let k = parts.len(); for p in parts { for x in &p { self.tree.owner[*x as usize] = self.tree.leaves.len() as u32; } self.tree.leaves.push(Leaf { verts: p, node: NONE }); self.is_dirty.push(true); self.dirty.push(self.tree.leaves.len() as u32 - 1); }
            // The old node becomes the parent of a small tree over the new leaves.
            let up = node; let m = (first + first + k) / 2; let a = self.tree.over(first, m, up); let b = self.tree.over(m, first + k, up); self.tree.nodes[node as usize].kids = [a, b]; fit.extend(first as u32..(first + k) as u32);
        } self.refit(&fit, false);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn grid(n: usize) -> Mesh { let p = (0..=n).flat_map(|y| (0..=n).map(move |x| Vec3::new(x as f32 / n as f32 - 0.5, y as f32 / n as f32 - 0.5, 0.0))).collect(); let w = n as u32 + 1; let f: Vec<[u32; 4]> = (0..n as u32).flat_map(|y| (0..n as u32).map(move |x| { let i = y * w + x; [i, i + 1, i + 1 + w, i + w] })).collect(); Mesh::from_polygons("g", p, &[], f).unwrap() }
    #[test] fn finds_and_follows() {
        let m = grid(80); let mut s = Surf::new(&m); let c = Vec3::new(0.1, 0.07, 0.0); let want = m.positions.iter().filter(|p| p.distance(c) < 0.2).count(); let got = s.near(c, 0.2, |v| (s.pos[v as usize].distance(c) < 0.2).then_some(())); assert_eq!(got.len(), want);
        let up: Vec<(u32, Vec3)> = got.iter().map(|(v, _)| (*v, s.pos[*v as usize] + Vec3::Z)).collect(); s.put(&up); let t = c + Vec3::Z; assert_eq!(s.near(t, 0.2, |v| (s.pos[v as usize].distance(t) < 0.2).then_some(())).len(), want);
        let h = s.nearest(Vec3::new(0.1, 0.07, 3.0), false).unwrap(); assert!((h.co - Vec3::new(0.1, 0.07, 1.0)).length() < 1e-5, "{h:?}"); let h = s.nearest(Vec3::new(0.1, 0.07, 3.0), true).unwrap(); assert!(h.co.z.abs() < 1e-6);
        let r = s.ray(Vec3::new(0.1, 0.07, 3.0), -Vec3::Z, false).unwrap(); assert!((r.dist - 2.0).abs() < 1e-5); assert!(!s.fits(&m)); let full = { let mut m = m.clone(); m.positions = s.pos.clone(); m }; let n = full.vertex_normals(); assert!(n.iter().zip(&s.nor).all(|(a, b)| a.distance(*b) < 1e-5));
        s.settle(); assert!(s.fits(&full) && s.changed().is_empty());
    }
}

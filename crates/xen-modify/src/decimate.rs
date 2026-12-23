//! Decimate: edge collapse by quadric error (Garland & Heckbert 1997, with their boundary planes; attributes follow the collapse), un-subdivide and planar.
use crate::util::*; use rayon::prelude::*; use xen_core::{AttrData, DVec3, Domain, Mesh, PropBag, Result, SmallVec, Vec2, Vec3, VertWeights, XenError}; use xen_mesh::{ops, query::KdTree};

pub fn decimate(m: &Mesh, p: &PropBag) -> Result<Mesh> {
    match p.str("decimate_type") {
        "UNSUBDIV" => Ok(unsubdivide(m, p.i32("iterations").max(0) as usize)),
        "DISSOLVE" => { let mut o = m.clone(); let opt = ops::LimitOptions { angle: p.f32("angle_limit"), delimit: ops::Delimit::from_flags(p.flags("delimit").iter().copied())?, boundaries: p.bool("use_dissolve_boundaries") }; ops::dissolve_limit_ex(&mut o, &opt, None, None)?; Ok(o) }
        _ => {
            let w = group_of(m, p).map(|w| { let f = p.f32("vertex_group_factor"); w.into_iter().map(|w| w * f).collect() });
            collapse(m, &Collapse { ratio: p.f32("ratio"), share: w, triangles: p.bool("use_collapse_triangulate"), symmetry: p.bool("use_symmetry").then(|| match p.str("symmetry_axis") { "Y" => 1, "Z" => 2, _ => 0 }) })
        }
    }
}
#[derive(Clone, Debug, Default)]
pub struct Collapse { /// Share of the triangles to keep.
    pub ratio: f32, /// How readily each vertex goes; 0: never.
    pub share: Option<Vec<f32>>, /// Leave triangles; otherwise what is left of a polygon is joined again.
    pub triangles: bool, /// Collapse alike on both sides of this axis.
    pub symmetry: Option<usize> }

/// A sum of squared distances to planes, by the square root of the area (it leaves fewer thin triangles than the area itself): the symmetric matrix, the linear part, the constant, the total weight.
#[derive(Clone, Copy, Default)]
struct Quadric { a: [f64; 6], b: DVec3, c: f64, w: f64 }
impl Quadric {
    fn plane(n: DVec3, p: DVec3, w: f64) -> Self { let d = -n.dot(p); Self { a: [n.x * n.x * w, n.x * n.y * w, n.x * n.z * w, n.y * n.y * w, n.y * n.z * w, n.z * n.z * w], b: n * (d * w), c: d * d * w, w } }
    fn add(&mut self, o: &Self) { for i in 0..6 { self.a[i] += o.a[i]; } self.b += o.b; self.c += o.c; self.w += o.w; }
    fn times(&self, v: DVec3) -> DVec3 { let a = &self.a; DVec3::new(a[0] * v.x + a[1] * v.y + a[2] * v.z, a[1] * v.x + a[3] * v.y + a[4] * v.z, a[2] * v.x + a[4] * v.y + a[5] * v.z) }
    fn at(&self, v: DVec3) -> f64 { v.dot(self.times(v)) + 2.0 * self.b.dot(v) + self.c }
    /// The best place, drawn to `mid` by a trace of the weight so that flat and straight parts have one too.
    fn best(&self, mid: DVec3) -> DVec3 {
        let k = self.w * 1e-5; if k <= 0.0 { return mid; } let a = &self.a; let (a0, a3, a5) = (a[0] + k, a[3] + k, a[5] + k); let r = -(self.times(mid) + self.b);
        let (c0, c1, c2) = (a3 * a5 - a[4] * a[4], a[2] * a[4] - a[1] * a5, a[1] * a[4] - a[2] * a3); let det = a0 * c0 + a[1] * c1 + a[2] * c2; if det.abs() < 1e-300 { return mid; }
        mid + DVec3::new(c0 * r.x + c1 * r.y + c2 * r.z, c1 * r.x + (a0 * a5 - a[2] * a[2]) * r.y + (a[1] * a[2] - a0 * a[4]) * r.z, c2 * r.x + (a[1] * a[2] - a0 * a[4]) * r.y + (a0 * a3 - a[1] * a[1]) * r.z) / det
    }
}
/// The cheapest edge first; ties by number. Four children a node.
struct Heap { list: Vec<u32>, place: Vec<u32>, cost: Vec<f32> }
impl Heap {
    fn new(cost: Vec<f32>) -> Self { let list: Vec<u32> = (0..cost.len() as u32).filter(|e| cost[*e as usize].is_finite()).collect(); let mut place = vec![NONE; cost.len()]; for (i, &e) in list.iter().enumerate() { place[e as usize] = i as u32; } let mut h = Self { list, place, cost }; for i in (0..h.list.len().div_ceil(4)).rev() { h.down(i); } h }
    fn less(&self, a: u32, b: u32) -> bool { let (x, y) = (self.cost[a as usize], self.cost[b as usize]); x < y || (x == y && a < b) }
    fn put(&mut self, i: usize, e: u32) { self.list[i] = e; self.place[e as usize] = i as u32; }
    fn up(&mut self, mut i: usize) { let e = self.list[i]; while i > 0 { let p = (i - 1) / 4; if !self.less(e, self.list[p]) { break; } let q = self.list[p]; self.put(i, q); i = p; } self.put(i, e); }
    fn down(&mut self, mut i: usize) { let e = self.list[i]; let n = self.list.len(); loop { let c = 4 * i + 1; if c >= n { break; } let mut b = c; for k in c + 1..(c + 4).min(n) { if self.less(self.list[k], self.list[b]) { b = k; } } if !self.less(self.list[b], e) { break; } let q = self.list[b]; self.put(i, q); i = b; } self.put(i, e); }
    fn remove(&mut self, e: u32) { let i = self.place[e as usize]; if i == NONE { return; } self.place[e as usize] = NONE; let l = self.list.pop().unwrap_or(e); if l != e { let i = i as usize; self.put(i, l); self.up(i); let j = self.place[l as usize] as usize; self.down(j); } }
    fn set(&mut self, e: u32, cost: f32) { if !cost.is_finite() { self.remove(e); return; } let i = self.place[e as usize]; let old = self.cost[e as usize]; self.cost[e as usize] = cost; if i == NONE { self.list.push(e); let i = self.list.len() - 1; self.put(i, e); self.up(i); } else if cost < old { self.up(i as usize); } else { self.down(i as usize); } }
}
fn floats(a: &AttrData) -> Option<(usize, Vec<f32>)> { Some(match a { AttrData::Float(v) => (1, v.clone()), AttrData::Float2(v) => (2, v.iter().flat_map(|x| x.to_array()).collect()), AttrData::Float3(v) => (3, v.iter().flat_map(|x| x.to_array()).collect()), AttrData::Color(v) | AttrData::Quat(v) => (4, v.iter().flatten().copied().collect()), AttrData::ByteColor(v) => (4, v.iter().flatten().map(|x| *x as f32).collect()), _ => return None }) }
fn unfloat(like: &AttrData, v: Vec<f32>) -> AttrData { let q = |v: &[f32]| v.chunks_exact(4).map(|c| [c[0], c[1], c[2], c[3]]).collect(); match like { AttrData::Float(_) => AttrData::Float(v), AttrData::Float2(_) => AttrData::Float2(v.chunks_exact(2).map(Vec2::from_slice).collect()), AttrData::Float3(_) => AttrData::Float3(v.chunks_exact(3).map(Vec3::from_slice).collect()), AttrData::Color(_) => AttrData::Color(q(&v)), AttrData::Quat(_) => AttrData::Quat(q(&v)), _ => AttrData::ByteColor(v.chunks_exact(4).map(|c| [0, 1, 2, 3].map(|i| (c[i] + 0.5).clamp(0.0, 255.0) as u8)).collect()) } }
/// Rows of numbers for the attributes of one domain that can be blended.
struct Rows { names: Vec<(String, usize)>, wide: usize, v: Vec<f32> }
impl Rows {
    fn new(m: &Mesh, d: Domain, n: usize) -> Self {
        let parts: Vec<(String, usize, Vec<f32>)> = m.attributes.iter().filter(|(_, a)| a.domain == d).filter_map(|(k, a)| floats(&a.data).map(|(w, v)| (k.clone(), w, v))).collect(); let wide = parts.iter().map(|p| p.1).sum(); let mut v = vec![0.0; wide * n]; let mut at = 0;
        for (_, w, x) in &parts { for i in 0..n { v[i * wide + at..i * wide + at + w].copy_from_slice(&x[i * w..(i + 1) * w]); } at += w; } Self { names: parts.into_iter().map(|p| (p.0, p.1)).collect(), wide, v }
    }
    fn row(&self, i: usize) -> &[f32] { &self.v[i * self.wide..(i + 1) * self.wide] }
    fn blend(&mut self, to: usize, a: usize, b: usize, t: f32) { let w = self.wide; for k in 0..w { let (x, y) = (self.v[a * w + k], self.v[b * w + k]); self.v[to * w + k] = x + (y - x) * t; } }
    fn write(&self, o: &mut Mesh, d: Domain, pick: &[u32]) -> Result<()> { let mut at = 0; for (n, w) in &self.names { let v = pick.iter().flat_map(|&i| self.row(i as usize)[at..at + w].iter().copied()).collect(); at += w; let Some(a) = o.attr(n) else { continue }; let data = unfloat(&a.data, v); o.set_attr(n, d, data)?; } Ok(()) }
}

/// Triangles by corners: the vertex and edge of each, the next corner at the same vertex, and what vertices and edges carry.
struct Work { cv: Vec<u32>, ce: Vec<u32>, link: Vec<u32>, head: Vec<u32>, ev: Vec<[u32; 2]>, p: Vec<DVec3>, q: Vec<Quadric>, share: Option<Vec<f32>>, wedge: Vec<u32>, border: Vec<bool> }
fn nxt(c: u32) -> u32 { if c % 3 == 2 { c - 2 } else { c + 1 } }
fn prv(c: u32) -> u32 { if c.is_multiple_of(3) { c + 2 } else { c - 1 } }
impl Work {
    fn corners(&self, v: u32) -> impl Iterator<Item = u32> + '_ { let mut c = self.head[v as usize]; std::iter::from_fn(move || { while c != NONE && self.cv[c as usize] == NONE { c = self.link[c as usize]; } let r = c; if r != NONE { c = self.link[r as usize]; } (r != NONE).then_some(r) }) }
    fn place(&self, e: u32) -> (DVec3, f64) {
        let [u, v] = self.ev[e as usize].map(|v| v as usize); let mut q = self.q[u]; q.add(&self.q[v]); let mid = (self.p[u] + self.p[v]) * 0.5; let l = self.p[u].distance_squared(self.p[v]); let mut x = q.best(mid);
        // Never far outside the edge: a nearly flat fit may point anywhere.
        if x.distance_squared(mid) > l { x = mid; } (x, q.at(x).max(0.0) + q.w * l * 1e-6)
    }
    fn cost(&self, e: u32) -> f32 { let c = self.place(e).1; match &self.share { None => c as f32, Some(s) => { let [u, v] = self.ev[e as usize]; let k = s[u as usize].min(s[v as usize]); if k <= 0.0 { f32::INFINITY } else { (c / k as f64) as f32 } } } }
    /// Whether the edge can go without a hole, a fin or a face turned over.
    fn allowed(&self, e: u32, x: DVec3) -> bool {
        let [u, v] = self.ev[e as usize]; let mut ring: SmallVec<[u32; 16]> = SmallVec::new(); let mut opp: SmallVec<[u32; 4]> = SmallVec::new(); let mut faces = 0;
        for c in self.corners(u) { let (a, b) = (self.cv[nxt(c) as usize], self.cv[prv(c) as usize]); if a == v { faces += 1; opp.push(b); } else if b == v { faces += 1; opp.push(a); } for w in [a, b] { if !ring.contains(&w) { ring.push(w); } } }
        if faces == 0 || faces > 2 || (faces == 2 && self.border[u as usize] && self.border[v as usize]) { return false; }
        let mut common: SmallVec<[u32; 4]> = SmallVec::new(); let mut wide = ring.len(); for c in self.corners(v) { for w in [self.cv[nxt(c) as usize], self.cv[prv(c) as usize]] { if w == u { continue; } if ring.contains(&w) { if !common.contains(&w) { common.push(w); } } else { wide += 1; } } }
        if common.len() != faces || common.iter().any(|w| !opp.contains(w)) || wide <= 3 && faces == 2 { return false; }
        for (s, o) in [(u, v), (v, u)] { for c in self.corners(s) {
            let (a, b) = (self.cv[nxt(c) as usize], self.cv[prv(c) as usize]); if a == o || b == o { continue; } let (p, a, b) = (self.p[s as usize], self.p[a as usize], self.p[b as usize]);
            let (old, new) = ((a - p).cross(b - p), (a - x).cross(b - x)); let (lo, ln) = (old.length(), new.length()); if ln < 1e-12 * (a - b).length_squared() || (lo > 0.0 && old.dot(new) < 0.2 * lo * ln) { return false; }
        } }
        true
    }
}

pub fn collapse(m: &Mesh, o: &Collapse) -> Result<Mesh> {
    if !o.ratio.is_finite() { return Err(XenError::invalid("the decimate ratio is not a number")); } let ratio = o.ratio.clamp(0.0, 1.0); if ratio >= 1.0 || m.faces_len() == 0 { return Ok(m.clone()); }
    // Triangles that remember their polygon; edges past the old ones are its diagonals.
    const OF: &str = "_xen:of"; let mut t = m.clone(); t.set_attr(OF, Domain::Face, AttrData::Int((0..m.faces_len() as i32).collect()))?; ops::triangulate(&mut t, None, ops::QuadMethod::ShortEdge, ops::NgonMethod::Beauty)?; let old_edges = m.edges_len();
    let of: Vec<i32> = t.ints(OF, Domain::Face).unwrap_or(&[]).to_vec(); t.attributes.shift_remove(OF); let (nv, ne, nf, nc) = (t.verts_len(), t.edges_len(), t.faces_len(), t.corners_len()); let target = (nf as f64 * ratio as f64 + 1e-6) as usize;
    if t.face_offsets.windows(2).any(|w| w[1] - w[0] != 3) { return Err(XenError::invalid(format!("'{}' has faces with under three corners", m.name))); }

    // Corners with one set of values at a vertex share a wedge.
    let mut side = Rows::new(&t, Domain::Corner, nc); let mut wedge: Vec<u32> = vec![]; if side.wide > 0 { wedge = (0..nc as u32).collect(); let vc = vert_corners(&t); for v in 0..nv { let l = vc.get(v); for (i, &c) in l.iter().enumerate() { if let Some(&d) = l[..i].iter().find(|&&d| wedge[d as usize] == d && side.row(c as usize).iter().zip(side.row(d as usize)).all(|(a, b)| (a - b).abs() < 1e-6)) { wedge[c as usize] = d; } } } }
    let mut point = Rows::new(&t, Domain::Point, nv); let mut weights: Vec<VertWeights> = t.weights.clone(); let mut from: Vec<u32> = (0..nv as u32).collect();
    let p: Vec<DVec3> = t.positions.iter().map(|p| p.as_dvec3()).collect(); let ec = t.edge_corners(); let mat = t.ints("material_index", Domain::Face); let seam = t.bools("uv_seam", Domain::Edge);
    let tri: Vec<(DVec3, f64)> = (0..nf).into_par_iter().with_min_len(4096).map(|f| { let [a, b, c] = [0, 1, 2].map(|k| p[t.corner_vert[3 * f + k] as usize]); let n = (b - a).cross(c - a); let l = n.length(); (if l > 0.0 { n / l } else { DVec3::ZERO }, l * 0.5) }).collect();
    let mut q = vec![Quadric::default(); nv]; for (f, (n, a)) in tri.iter().enumerate() { let k = Quadric::plane(*n, p[t.corner_vert[3 * f] as usize], a.sqrt()); for c in 3 * f..3 * f + 3 { q[t.corner_vert[c] as usize].add(&k); } }
    let mut border = vec![false; nv];
    for (e, (cs, k)) in ec.iter().enumerate() {
        if *k == 0 { continue; } let [a, b] = t.edges[e]; let two = *k == 2; let differs = two && (seam.is_some_and(|s| s[e]) || mat.is_some_and(|m| m[cs[0] as usize / 3] != m[cs[1] as usize / 3]) || (!wedge.is_empty() && { let w = |c: u32, v: u32| wedge[if t.corner_vert[c as usize] == v { c } else { nxt(c) } as usize]; w(cs[0], a) != w(cs[1], a) || w(cs[0], b) != w(cs[1], b) }));
        if two && !differs { continue; } if !two { border[a as usize] = true; border[b as usize] = true; } let d = p[b as usize] - p[a as usize]; let l = d.length_squared(); if l == 0.0 { continue; }
        for &c in cs.iter().take(*k as usize) { let n = d.cross(tri[c as usize / 3].0).normalize_or_zero(); let k = Quadric::plane(n, p[a as usize], l.sqrt() * if two { 1.0 } else { 10.0 }); q[a as usize].add(&k); q[b as usize].add(&k); }
    }
    let mut link = vec![NONE; nc]; let mut head = vec![NONE; nv]; for c in (0..nc).rev() { let v = t.corner_vert[c] as usize; link[c] = head[v]; head[v] = c as u32; }
    let mut w = Work { cv: t.corner_vert.clone(), ce: t.corner_edge.clone(), link, head, ev: t.edges.clone(), p, q, share: o.share.clone(), wedge, border };
    let large = o.symmetry.is_none() && nf >= 40_000;
    let cost: Vec<f32> = (0..ne as u32).into_par_iter().with_min_len(2048).map(|e| if large || ec[e as usize].1 == 0 || ec[e as usize].1 > 2 { f32::INFINITY } else { w.cost(e) }).collect(); let mut heap = Heap::new(cost); let mut gone = vec![false; ne]; let mut into: Vec<u32> = (0..nv as u32).collect(); let mut left = nf;
    // The vertex across the plane of symmetry: itself on the plane, NONE without one.
    let mut twin: Vec<u32> = match o.symmetry { None => vec![], Some(a) => { let kd = KdTree::new(&t.positions); let (lo, hi) = t.bounds().unwrap_or_default(); let d = (hi - lo).max_element() * 1e-4; t.positions.iter().map(|p| { let mut q = *p; q[a] = -q[a]; kd.nearest(q).filter(|h| h.1 <= d).map_or(NONE, |h| h.0) }).collect() } };
    let mut touched: Vec<u32> = vec![];
    if large {
        for stage in 0..40 {
            let goal = (left * 2 / 3).max(target + target / 10); if left < 40_000 || goal >= left { break; } let was = left;
            in_patches(&mut w, goal, stage, &mut gone, &mut into, &mut left, &mut side, &mut point, &mut weights, &mut from); if left * 20 > was * 19 { break; }
        }
        let cost: Vec<f32> = (0..ne as u32).into_par_iter().with_min_len(2048).map(|e| if gone[e as usize] || ec[e as usize].1 == 0 || ec[e as usize].1 > 2 { f32::INFINITY } else { w.cost(e) }).collect(); heap = Heap::new(cost);
    }
    while left > target {
        let Some(&e) = heap.list.first() else { break }; let (mut x, _) = w.place(e); let [u, v] = w.ev[e as usize]; let mut mirror = None;
        if let Some(a) = o.symmetry {
            let (tu, tv) = (twin[u as usize], twin[v as usize]);
            if tu != NONE && tv != NONE { if (tu == u) || (tv == v) || (tu == v) { x[a] = 0.0; } if !(tu == u && tv == v || tu == v) { let mut y = x; y[a] = -y[a]; mirror = Some((tu, tv, y)); } }
        }
        if !w.allowed(e, x) { heap.remove(e); continue; }
        let k = run(&mut w, e, x, &mut heap, &mut gone, &mut into, &mut left, &mut side, &mut point, &mut weights, &mut from, &mut touched);
        if let Some((tu, tv, y)) = mirror {
            let (tu, tv) = (if tu == u || tu == v { k } else { tu }, if tv == u || tv == v { k } else { tv }); let there = w.corners(tu).find_map(|c| if w.cv[nxt(c) as usize] == tv { Some(w.ce[c as usize]) } else if w.cv[prv(c) as usize] == tv { Some(w.ce[prv(c) as usize]) } else { None });
            match there { Some(e) if w.allowed(e, y) => { let j = run(&mut w, e, y, &mut heap, &mut gone, &mut into, &mut left, &mut side, &mut point, &mut weights, &mut from, &mut touched); if tu == k || tv == k { twin[j as usize] = j; } else { twin[k as usize] = j; twin[j as usize] = k; } } _ => { twin[k as usize] = NONE; if tu != k { twin[tu as usize] = NONE; } if tv != k { twin[tv as usize] = NONE; } } }
        } else if o.symmetry.is_some() { twin[k as usize] = if x[o.symmetry.unwrap_or(0)] == 0.0 { k } else { NONE }; }
    }

    // What is left of each polygon is joined again across its diagonals.
    let alive: Vec<u32> = (0..nf as u32).filter(|f| w.cv[3 * *f as usize] != NONE).collect(); let (mut offsets, mut cs, mut fs) = (vec![0u32], Vec::with_capacity(alive.len() * 3), vec![]); let mut i = 0;
    while i < alive.len() {
        let mut j = i + 1; while j < alive.len() && of[alive[j] as usize] == of[alive[i] as usize] { j += 1; } let ring = if j - i > 1 && !o.triangles { outline(&w, &alive[i..j], old_edges) } else { None };
        match ring { Some((r, inner)) => { cs.extend(r); offsets.push(cs.len() as u32); fs.push(alive[i]); for e in inner { gone[e as usize] = true; } } None => for &f in &alive[i..j] { cs.extend([3 * f, 3 * f + 1, 3 * f + 2]); offsets.push(cs.len() as u32); fs.push(f); } } i = j;
    }
    let root = |mut v: u32| { while into[v as usize] != v { v = into[v as usize]; } v }; let mut index = vec![NONE; nv]; let mut vs = vec![]; for v in 0..nv { if into[v] == v as u32 { index[v] = vs.len() as u32; vs.push(v as u32); } }
    let (mut edges, mut es) = (vec![], vec![]); let mut at = vec![NONE; ne]; for e in 0..ne { if gone[e] { continue; } let [a, b] = w.ev[e].map(root); if a == b { continue; } at[e] = edges.len() as u32; edges.push([index[a as usize], index[b as usize]]); es.push(e as u32); }
    let src: Vec<u32> = vs.iter().map(|&v| from[v as usize]).collect(); t.weights.clear();
    // After joining, the edge that follows a corner is its own as long as its triangle's next corner follows it.
    let mut ce = Vec::with_capacity(cs.len()); for r in offsets.windows(2) { let r = &cs[r[0] as usize..r[1] as usize]; for &c in r { ce.push(at[w.ce[c as usize] as usize]); } }
    let mut out = assemble(&t, Parts { positions: vs.iter().map(|&v| w.p[v as usize].as_vec3()).collect(), verts: Src::One(src), edges, edge_src: es, offsets, corner_vert: cs.iter().map(|&c| index[w.cv[c as usize] as usize]).collect(), corner_edge: Some(ce), corners: Src::One(cs.clone()), faces: fs });
    if side.wide > 0 { let pick: Vec<u32> = cs.iter().map(|&c| w.wedge[c as usize]).collect(); side.write(&mut out, Domain::Corner, &pick)?; if let Some(n) = out.vec3s("custom_normal", Domain::Corner) { let n = n.iter().map(|n| n.normalize_or_zero()).collect(); out.set_attr("custom_normal", Domain::Corner, AttrData::Float3(n))?; } }
    if point.wide > 0 { point.write(&mut out, Domain::Point, &vs)?; } if !weights.is_empty() { out.weights = vs.iter().map(|&v| std::mem::take(&mut weights[v as usize])).collect(); }
    Ok(out)
}

/// One stage of collapsing a large mesh on all processors: patches of triangles, their common vertices fixed, go on side by side up to the same cost, so
/// that the order is nearly that of one queue. A stage takes a third at most, and each cuts the patches elsewhere, so that no border stays behind.
/// The patches depend on the mesh and the stage alone.
fn in_patches(w: &mut Work, goal: usize, stage: usize, gone: &mut [bool], into: &mut [u32], left: &mut usize, side: &mut Rows, point: &mut Rows, weights: &mut [VertWeights], from: &mut [u32]) {
    let alive: Vec<u32> = (0..w.cv.len() as u32 / 3).filter(|f| w.cv[3 * *f as usize] != NONE).collect(); let nf = alive.len(); let mid: Vec<Vec3> = alive.par_iter().with_min_len(4096).map(|f| (0..3).map(|k| w.p[w.cv[(3 * f + k) as usize] as usize]).sum::<DVec3>().as_vec3() / 3.0).collect();
    // Each stage moves the curve that orders the triangles.
    let (lo, hi) = mid.iter().fold((mid[0], mid[0]), |(a, b), p| (a.min(*p), b.max(*p))); let size = (hi - lo).max_element().max(1e-20); let lo = lo - Vec3::new(0.137, 0.271, 0.419) * (size * (stage % 4) as f32 * 0.5); let k = 1023.0 / (size * 1.7);
    let spread = |x: u32| { let mut x = x & 1023; x = (x | x << 16) & 0x030000ff; x = (x | x << 8) & 0x0300f00f; x = (x | x << 4) & 0x030c30c3; (x | x << 2) & 0x09249249 };
    let mut order: Vec<u64> = mid.par_iter().enumerate().map(|(i, p)| { let q = ((*p - lo) * k).as_uvec3(); ((spread(q.x) | spread(q.y) << 1 | spread(q.z) << 2) as u64) << 32 | alive[i] as u64 }).collect(); order.par_sort_unstable();
    let size = nf.div_ceil((nf / 6_000).clamp(2, 256)); let mut owner = vec![NONE; w.p.len()]; for (i, l) in order.chunks(size).enumerate() { for f in l { for c in 0..3 { let v = w.cv[(*f as u32 * 3 + c) as usize] as usize; owner[v] = if owner[v] == NONE || owner[v] == i as u32 { i as u32 } else { NONE - 1 }; } } }
    struct Patch { w: Work, heap: Heap, gone: Vec<bool>, into: Vec<u32>, from: Vec<u32>, left: usize, side: Rows, point: Rows, weights: Vec<VertWeights>, corners: Vec<u32>, verts: Vec<u32>, edges: Vec<u32>, wedges: Vec<u32>, touched: Vec<u32> }
    let all = &*w; let (side0, point0, weights0) = (&*side, &*point, &*weights);
    let widest = w.p.len().max(w.ev.len()).max(if w.wedge.is_empty() { 0 } else { w.cv.len() });
    let mut patches: Vec<Patch> = order.par_chunks(size).map_init(|| vec![0u32; widest], |table, l| {
        // The patch in numbers of its own.
        let mut local = |v: Vec<u32>| -> (Vec<u32>, Vec<u32>) { let mut u: Vec<u32> = vec![]; for &x in &v { let t = &mut table[x as usize]; if *t == 0 { *t = 1; u.push(x); } } u.sort_unstable(); for (i, &x) in u.iter().enumerate() { table[x as usize] = i as u32; } let i = v.iter().map(|&x| table[x as usize]).collect(); for &x in &u { table[x as usize] = 0; } (i, u) };
        let corners: Vec<u32> = l.iter().flat_map(|f| { let f = *f as u32 * 3; [f, f + 1, f + 2] }).collect(); let (cv, verts) = local(corners.iter().map(|&c| all.cv[c as usize]).collect()); let (ce, edges) = local(corners.iter().map(|&c| all.ce[c as usize]).collect());
        let (wedge, wedges) = if all.wedge.is_empty() { (vec![], vec![]) } else { local(corners.iter().map(|&c| all.wedge[c as usize]).collect()) }; let rows = |r: &Rows, i: &[u32]| Rows { names: vec![], wide: r.wide, v: if r.wide == 0 { vec![] } else { i.iter().flat_map(|&i| r.row(i as usize).iter().copied()).collect() } };
        let (mut link, mut head) = (vec![NONE; cv.len()], vec![NONE; verts.len()]); for c in (0..cv.len()).rev() { let v = cv[c] as usize; link[c] = head[v]; head[v] = c as u32; }
        // Fixed vertices: a share of 0 keeps their edges out of the queue.
        let share: Vec<f32> = verts.iter().map(|&v| if owner[v as usize] == NONE - 1 { 0.0 } else { all.share.as_ref().map_or(1.0, |s| s[v as usize]) }).collect();
        let ev = edges.iter().map(|&e| all.ev[e as usize].map(|v| verts.binary_search(&v).unwrap_or(0) as u32)).collect(); let v = |f: &dyn Fn(usize) -> bool| verts.iter().map(|&i| f(i as usize)).collect::<Vec<bool>>();
        let w = Work { link, head, ev, p: verts.iter().map(|&v| all.p[v as usize]).collect(), q: verts.iter().map(|&v| all.q[v as usize]).collect(), share: Some(share), wedge, border: v(&|i| all.border[i]), cv, ce }; let heap = Heap::new((0..edges.len() as u32).map(|e| w.cost(e)).collect());
        Patch { heap, gone: vec![false; edges.len()], into: (0..verts.len() as u32).collect(), from: (0..verts.len() as u32).collect(), left: l.len(), side: rows(side0, &wedges), point: rows(point0, &verts), weights: if weights0.is_empty() { vec![] } else { verts.iter().map(|&v| weights0[v as usize].clone()).collect() }, corners, verts, edges, wedges, touched: vec![], w }
    }).collect();
    // The limit begins at the cost that would do in one queue, and rises when nearly everything below it is gone.
    let mut some: Vec<f32> = patches.iter().flat_map(|p| p.heap.list.iter().map(|&e| p.heap.cost[e as usize])).collect(); if some.is_empty() { return; } let i = ((nf - goal) / 2).min(some.len() - 1); let mut limit = some.select_nth_unstable_by(i, f32::total_cmp).1.max(1e-30);
    for _ in 0..200 {
        let total: usize = patches.iter().map(|p| p.left).sum(); if total <= goal || patches.iter().all(|p| p.heap.list.is_empty()) { break; } let step = (total - goal) as f64 / total as f64;
        patches.par_iter_mut().with_max_len(1).for_each(|p| {
            // No patch gets far ahead of the rest.
            let least = p.left - ((p.left as f64 * (step * 1.5).clamp(0.02, 0.2)) as usize).min(p.left);
            while p.left > least { let Some(&e) = p.heap.list.first() else { break }; if p.heap.cost[e as usize] > limit { break; } let x = p.w.place(e).0; if !p.w.allowed(e, x) { p.heap.remove(e); continue; } run(&mut p.w, e, x, &mut p.heap, &mut p.gone, &mut p.into, &mut p.left, &mut p.side, &mut p.point, &mut p.weights, &mut p.from, &mut p.touched); }
        });
        let now: usize = patches.iter().map(|p| p.left).sum(); if (total - now) as f64 <= total as f64 * step * 0.3 { limit *= 1.3; }
    }
    *left = patches.iter().map(|p| p.left).sum();
    // Back into the whole, each list a task of its own.
    let ps = &patches; let mine = |v: u32| owner[v as usize] != NONE - 1; let Work { cv, ce, ev, p, q, share, wedge, border, .. } = &mut *w;
    fn rows(ps: &[Patch], ids: impl Fn(&Patch) -> &[u32], from: impl Fn(&Patch) -> &Rows, to: &mut Rows, mine: impl Fn(u32) -> bool) { let k = to.wide; if k == 0 { return; } for p in ps { for (i, &g) in ids(p).iter().enumerate() { if mine(g) { let g = g as usize; to.v[g * k..(g + 1) * k].copy_from_slice(from(p).row(i)); } } } }
    rayon::scope(|s| {
        s.spawn(|_| for p in ps { for (&c, &v) in p.corners.iter().zip(&p.w.cv) { cv[c as usize] = if v == NONE { NONE } else { p.verts[v as usize] }; } });
        s.spawn(|_| for p in ps { for (&c, &e) in p.corners.iter().zip(&p.w.ce) { ce[c as usize] = p.edges[e as usize]; } });
        s.spawn(|_| if !wedge.is_empty() { for p in ps { for (&c, &g) in p.corners.iter().zip(&p.w.wedge) { wedge[c as usize] = p.wedges[g as usize]; } } });
        s.spawn(|_| for p in ps { for (&e, &g) in p.edges.iter().zip(&p.gone) { gone[e as usize] |= g; } });
        s.spawn(|_| for x in ps { for (&e, v) in x.edges.iter().zip(&x.w.ev) { ev[e as usize] = v.map(|v| x.verts[v as usize]); } });
        s.spawn(|_| for x in ps { for (&v, y) in x.verts.iter().zip(&x.w.p) { if mine(v) { p[v as usize] = *y; } } });
        s.spawn(|_| for x in ps { for (&v, y) in x.verts.iter().zip(&x.w.q) { if mine(v) { q[v as usize] = *y; } } });
        s.spawn(|_| for x in ps { for (i, &v) in x.verts.iter().enumerate() { if mine(v) { let v = v as usize; border[v] = x.w.border[i]; into[v] = x.verts[x.into[i] as usize]; from[v] = x.verts[x.from[i] as usize]; if let (Some(s), Some(k)) = (share.as_mut(), &x.w.share) { s[v] = k[i]; } } } });
        s.spawn(|_| rows(ps, |p| &p.wedges, |p| &p.side, side, |_| true)); s.spawn(|_| rows(ps, |p| &p.verts, |p| &p.point, point, mine));
    });
    if !weights.is_empty() { for p in &mut patches { for (&v, l) in p.verts.iter().zip(std::mem::take(&mut p.weights)) { if owner[v as usize] != NONE - 1 { weights[v as usize] = l; } } } }
    rayon::spawn(move || drop(patches));
    w.head.fill(NONE); for c in (0..w.cv.len()).rev() { let v = w.cv[c]; if v != NONE { w.link[c] = w.head[v as usize]; w.head[v as usize] = c as u32; } }
}

/// Puts the edge's ends together at x; returns the vertex that stays.
fn run(w: &mut Work, e: u32, x: DVec3, heap: &mut Heap, gone: &mut [bool], into: &mut [u32], left: &mut usize, side: &mut Rows, point: &mut Rows, weights: &mut [VertWeights], from: &mut [u32], touched: &mut Vec<u32>) -> u32 {
    let [a, b] = w.ev[e as usize]; let (u, v) = (a.min(b), a.max(b)); let d = w.p[v as usize] - w.p[u as usize]; let l = d.length_squared(); let t = if l > 0.0 { ((x - w.p[u as usize]).dot(d) / l).clamp(0.0, 1.0) as f32 } else { 0.5 };
    let dying: SmallVec<[u32; 4]> = w.corners(u).filter(|&c| w.cv[nxt(c) as usize] == v || w.cv[prv(c) as usize] == v).collect();
    if side.wide > 0 {
        // Each face that goes says which wedge of one end meets which of the other.
        let pairs: SmallVec<[(u32, u32); 2]> = dying.iter().map(|&c| { let k = if w.cv[nxt(c) as usize] == v { nxt(c) } else { prv(c) }; (w.wedge[c as usize], w.wedge[k as usize]) }).collect(); let mut new: SmallVec<[(u32, u32, u32); 2]> = SmallVec::new();
        for (i, &(p, q)) in pairs.iter().enumerate() { if new.iter().any(|n| n.0 == p && n.1 == q) { continue; } let old: Vec<f32> = side.row(p as usize).iter().zip(side.row(q as usize)).map(|(a, b)| a + (b - a) * t).collect(); let to = if i == 0 { p } else if new.iter().all(|n| n.2 != q && n.1 != q) { q } else { p }; new.push((p, q, to)); touched.clear(); let w0 = side.wide; let base = to as usize * w0; if i == 0 && pairs.len() > 1 && pairs[1] != pairs[0] && (pairs[1].0 == p || pairs[1].1 == q) {
                // A seam ends here: the second pair still needs the old values.
                let (r, s) = pairs[1]; let two: Vec<f32> = side.row(r as usize).iter().zip(side.row(s as usize)).map(|(a, b)| a + (b - a) * t).collect(); let to2 = if s != q { s } else { r }; side.v[to2 as usize * w0..to2 as usize * w0 + w0].copy_from_slice(&two); new.push((r, s, to2)); side.v[base..base + w0].copy_from_slice(&old); break; } side.v[base..base + w0].copy_from_slice(&old); }
        let list: SmallVec<[u32; 16]> = w.corners(u).chain(w.corners(v)).collect(); for c in list { let k = w.wedge[c as usize]; if let Some(n) = new.iter().find(|n| n.0 == k || n.1 == k) { w.wedge[c as usize] = n.2; } }
    }
    if point.wide > 0 { point.blend(u as usize, u as usize, v as usize, t); }
    if !weights.is_empty() { let (a, b) = (std::mem::take(&mut weights[u as usize]), std::mem::take(&mut weights[v as usize])); let mut o = VertWeights::new(); for (l, k) in [(a, 1.0 - t), (b, t)] { for (g, y) in l { match o.iter_mut().find(|z| z.0 == g) { Some(z) => z.1 += y * k, None => o.push((g, y * k)) } } } o.sort_by_key(|z| z.0); weights[u as usize] = o; }
    if t > 0.5 { from[u as usize] = from[v as usize]; }
    for &c in &dying {
        // The sides from both ends to the third corner become one.
        let (n, r) = (nxt(c), prv(c)); let (eu, ev) = if w.cv[n as usize] == v { (w.ce[r as usize], w.ce[n as usize]) } else { (w.ce[c as usize], w.ce[n as usize]) }; for k in [c, n, r] { w.cv[k as usize] = NONE; } *left -= 1;
        let mut k = w.head[v as usize]; while k != NONE { if w.cv[k as usize] != NONE { for s in [k, prv(k)] { if w.ce[s as usize] == ev { w.ce[s as usize] = eu; } } } k = w.link[k as usize]; } heap.remove(ev); gone[ev as usize] = true;
    }
    heap.remove(e); gone[e as usize] = true; into[v as usize] = u; w.p[u as usize] = x; let q = w.q[v as usize]; w.q[u as usize].add(&q); if w.border[v as usize] { w.border[u as usize] = true; } if let Some(s) = &mut w.share { let k = s[v as usize]; s[u as usize] = s[u as usize].min(k); }
    // One list of the corners that are left.
    let list: SmallVec<[u32; 16]> = w.corners(u).chain(w.corners(v)).collect(); w.head[v as usize] = NONE; w.head[u as usize] = list.first().copied().unwrap_or(NONE); for (i, &c) in list.iter().enumerate() { w.link[c as usize] = list.get(i + 1).copied().unwrap_or(NONE); w.cv[c as usize] = u; for s in [c, prv(c)] { let e = &mut w.ev[w.ce[s as usize] as usize]; if e[0] == v { e[0] = u; } if e[1] == v { e[1] = u; } } }
    touched.clear(); for &c in &list { for s in [c, prv(c)] { let e = w.ce[s as usize]; if !touched.contains(&e) { touched.push(e); } } } for &e in touched.iter() { let k = w.cost(e); heap.set(e, k); }
    u
}

/// The rim of what is left of one polygon, as corners, with the diagonals inside; None unless it is one simple ring, fairly flat, and convex if it has four sides.
fn outline(w: &Work, tris: &[u32], old: usize) -> Option<(Vec<u32>, Vec<u32>)> {
    let mut seen: SmallVec<[(u32, u8); 8]> = SmallVec::new(); for &f in tris { for c in 3 * f..3 * f + 3 { let e = w.ce[c as usize]; if (e as usize) < old { continue; } match seen.iter_mut().find(|x| x.0 == e) { Some(x) => x.1 += 1, None => seen.push((e, 1)) } } }
    let inner: Vec<u32> = seen.iter().filter(|x| x.1 == 2).map(|x| x.0).collect(); if inner.len() + 1 != tris.len() { return None; }
    let n = |f: u32| { let [a, b, c] = [0, 1, 2].map(|k| w.p[w.cv[(3 * f + k) as usize] as usize]); (b - a).cross(c - a).normalize_or_zero() }; let first = n(tris[0]); if tris[1..].iter().any(|&f| n(f).dot(first) < 0.5) { return None; }
    let rim: Vec<u32> = tris.iter().flat_map(|&f| 3 * f..3 * f + 3).filter(|&c| !inner.contains(&w.ce[c as usize])).collect(); let mut out = vec![*rim.iter().min()?];
    while out.len() < rim.len() { let end = w.cv[nxt(out[out.len() - 1]) as usize]; let mut it = rim.iter().filter(|&&c| w.cv[c as usize] == end); let c = *it.next()?; if it.next().is_some() || out.contains(&c) { return None; } out.push(c); } if w.cv[nxt(out[out.len() - 1]) as usize] != w.cv[out[0] as usize] { return None; }
    if out.len() == 4 { let p = [0, 1, 2, 3].map(|i| w.p[w.cv[out[i] as usize] as usize]); for i in 0..4 { let (a, b, c) = (p[i], p[(i + 1) % 4], p[(i + 2) % 4]); if (b - a).cross(c - b).dot(first) <= 0.0 { return None; } } } Some((out, inner))
}

/// Takes every second vertex out, as if one step of subdivision were undone.
fn unsubdivide(m: &Mesh, steps: usize) -> Mesh {
    let mut o = m.clone();
    for _ in 0..steps {
        let ve = vert_edges(&o); let vc = vert_corners(&o); let n = o.verts_len(); let sides = o.edge_corners(); let open = |v: usize| ve.get(v).iter().filter(|&&e| sides[e as usize].1 != 2).count();
        // A vertex may go if its faces form one fan of three or four, or of two at a border.
        let fits = |v: usize| { let (e, f, b) = (ve.get(v).len(), vc.get(v).len(), open(v)); (b == 0 && e == f && (e == 3 || e == 4)) || (b == 2 && e == 3 && f == 2) };
        let mut mark = vec![0u8; n]; let mut any = false;
        for s in 0..n {
            // The first that could go is where the pattern starts: it stays, and its neighbours go.
            if mark[s] != 0 || !fits(s) { continue; } mark[s] = 2; let mut list = vec![s as u32]; let mut i = 0;
            while i < list.len() { let v = list[i] as usize; i += 1; for &e in ve.get(v) { let [a, b] = o.edges[e as usize]; let x = (a ^ b ^ v as u32) as usize; if mark[x] == 0 { mark[x] = 3 - mark[v]; list.push(x as u32); } } }
        }
        let mut out = vec![false; n]; for v in 0..n { if mark[v] == 1 && fits(v) && ve.get(v).iter().all(|&e| { let [a, b] = o.edges[e as usize]; !out[(a ^ b ^ v as u32) as usize] }) { out[v] = true; any = true; } } if !any { break; }
        let (mut offsets, mut cv, mut cs, mut fs) = (vec![0u32], vec![], vec![], vec![]);
        for f in 0..o.faces_len() { let r: SmallVec<[u32; 8]> = o.face(f).map(|c| c as u32).filter(|&c| !out[o.corner_vert[c as usize] as usize]).collect(); if r.len() < 3 { continue; } for c in r { cv.push(o.corner_vert[c as usize]); cs.push(c); } offsets.push(cv.len() as u32); fs.push(f as u32); }
        let rings = Rings::new(&o); let ec = |c: u32| { let ([a, b], n) = sides[o.corner_edge[c as usize] as usize]; if n != 2 { NONE } else if a == c { b } else { a } };
        for v in 0..n {
            if !out[v] { continue; } // The neighbours in the order of the faces around, from the border if there is one.
            let l = vc.get(v); let mut c = l[0]; for _ in 0..l.len() { let p = ec(c); if p == NONE { break; } c = rings.next(p); if c == l[0] { break; } }
            let mut ring: SmallVec<[(u32, u32); 6]> = SmallVec::new(); let s = c; loop { let x = rings.next(c); ring.push((o.corner_vert[x as usize], x)); let p = rings.prev(c); let t = ec(p); if t == NONE { ring.push((o.corner_vert[p as usize], p)); break; } if t == s || ring.len() > l.len() { break; } c = t; }
            if ring.len() < 3 { continue; } for (v, c) in ring { cv.push(v); cs.push(c); } offsets.push(cv.len() as u32); fs.push(rings.face_of[l[0] as usize]);
        }
        let mut index = vec![NONE; n]; let vs: Vec<u32> = (0..n as u32).filter(|&v| !out[v as usize]).collect(); for (i, &v) in vs.iter().enumerate() { index[v as usize] = i as u32; }
        let es: Vec<u32> = (0..o.edges_len() as u32).filter(|&e| o.edges[e as usize].iter().all(|&v| !out[v as usize])).collect(); let cv = cv.into_iter().map(|v| index[v as usize]).collect();
        o = assemble(&o, Parts { positions: vs.iter().map(|&v| o.positions[v as usize]).collect(), verts: Src::One(vs), edges: es.iter().map(|&e| o.edges[e as usize].map(|v| index[v as usize])).collect(), edge_src: es, offsets, corner_vert: cv, corner_edge: None, corners: Src::One(cs), faces: fs });
    }
    o
}

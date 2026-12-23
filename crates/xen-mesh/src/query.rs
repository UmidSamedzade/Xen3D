//! Ray, nearest-point, overlap, inside and clearance queries.
use crate::poly;
use rayon::prelude::*;
use xen_core::*;

/// `face` is the mesh polygon (the triangle's own index with `from_tris`), `tri` the triangle, `bary` the weights of its corners.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit { pub face: u32, pub tri: u32, pub distance: f32, pub position: Vec3, /// Geometric, by winding.
    pub normal: Vec3, pub bary: [f32; 3] }

/// `count` 0: children at `first` and `first + 1`; else triangles first..first + count.
#[derive(Clone, Copy, Debug, Default)]
#[repr(C)]
struct Node { lo: Vec3, first: u32, hi: Vec3, count: u32 }
/// Far-field data of a node for winding numbers.
#[derive(Clone, Copy, Debug, Default)]
struct Dipole { mid: Vec3, r2: f32, area: Vec3 }
#[derive(Clone, Copy)]
struct Item { lo: Vec3, hi: Vec3, id: u32 }
const LEAF: usize = 4;

/// Bounding volume hierarchy over triangles, split by surface area.
#[derive(Clone, Debug, Default)]
pub struct Bvh { nodes: Vec<Node>, tris: Vec<[Vec3; 3]>, id: Vec<u32>, face: Vec<u32>, verts: Vec<[u32; 3]>, dipoles: Vec<Dipole> }
fn half_area(lo: Vec3, hi: Vec3) -> f32 { let d = (hi - lo).max(Vec3::ZERO); d.x * d.y + d.y * d.z + d.z * d.x }

const BINS: usize = 16;
type Bin = (Vec3, Vec3, u32);
#[inline] fn slot(i: &Item, ax: usize, cl: Vec3, k: Vec3) -> usize { (((i.lo[ax] + i.hi[ax] - cl[ax]) * k[ax]) as usize).min(BINS - 1) }
fn extent(items: &[Item]) -> [Vec3; 4] { let e = [Vec3::INFINITY, Vec3::NEG_INFINITY, Vec3::INFINITY, Vec3::NEG_INFINITY]; let add = |a: [Vec3; 4], b: [Vec3; 4]| [a[0].min(b[0]), a[1].max(b[1]), a[2].min(b[2]), a[3].max(b[3])]; let run = |l: &[Item]| l.iter().fold(e, |a, i| { let c = i.lo + i.hi; add(a, [i.lo, i.hi, c, c]) }); if items.len() < 1 << 16 { run(items) } else { items.par_chunks(1 << 14).map(run).reduce(|| e, add) } }
fn binned(items: &[Item], cl: Vec3, k: Vec3) -> [[Bin; BINS]; 3] {
    let e = [[(Vec3::INFINITY, Vec3::NEG_INFINITY, 0u32); BINS]; 3]; let run = |l: &[Item]| { let mut b = e; for i in l { for (ax, b) in b.iter_mut().enumerate() { let b = &mut b[slot(i, ax, cl, k)]; b.0 = b.0.min(i.lo); b.1 = b.1.max(i.hi); b.2 += 1; } } b };
    if items.len() < 1 << 16 { return run(items); } items.par_chunks(1 << 14).map(run).reduce(|| e, |mut a, b| { for (a, b) in a.iter_mut().flatten().zip(b.iter().flatten()) { a.0 = a.0.min(b.0); a.1 = a.1.max(b.1); a.2 += b.2; } a })
}
/// Orders `items` and fills `node` and its descendants. `rest` is room for them, 2 a item less 2, and starts at index `at`: first the two children,
/// then what hangs below each.
fn build(items: &mut [Item], base: u32, node: &mut Node, rest: &mut [Node], at: u32, depth: u32) {
    let n = items.len(); let [lo, hi, cl, ch] = extent(items); *node = Node { lo, hi, first: base, count: n as u32 }; if n <= 1 { return; } let ext = ch - cl; let k = ext.map(|e| if e > 0.0 { BINS as f32 * 0.99999 / e } else { 0.0 });
    let mut best = (if n <= LEAF { n as f32 * half_area(lo, hi) } else { f32::INFINITY }, 3usize, 0usize);
    if depth < 48 { let bins = binned(items, cl, k); for ax in 0..3 {
        if ext[ax] <= 0.0 { continue; } let bins = &bins[ax]; let mut right = [f32::INFINITY; BINS]; let (mut l, mut h, mut c) = (Vec3::INFINITY, Vec3::NEG_INFINITY, 0); for b in (1..BINS).rev() { l = l.min(bins[b].0); h = h.max(bins[b].1); c += bins[b].2; if c > 0 { right[b] = half_area(l, h) * c as f32; } }
        let (mut l, mut h, mut c) = (Vec3::INFINITY, Vec3::NEG_INFINITY, 0); for b in 1..BINS { l = l.min(bins[b - 1].0); h = h.max(bins[b - 1].1); c += bins[b - 1].2; if c == 0 { continue; } let cost = half_area(l, h) * c as f32 + right[b] + half_area(lo, hi) * 0.5; if cost < best.0 { best = (cost, ax, b); } }
    } }
    let mid = if best.1 == 3 { if n <= LEAF { return; } let ax = if ext.x >= ext.y && ext.x >= ext.z { 0 } else if ext.y >= ext.z { 1 } else { 2 }; items.select_nth_unstable_by(n / 2, |a, b| (a.lo[ax] + a.hi[ax]).total_cmp(&(b.lo[ax] + b.hi[ax])).then(a.id.cmp(&b.id))); n / 2 } else { let (_, ax, b) = best; let mut m = 0; for i in 0..n { if slot(&items[i], ax, cl, k) < b { items.swap(m, i); m += 1; } } m };
    node.first = at; node.count = 0; let (kids, rest) = rest.split_at_mut(2); let (l, r) = kids.split_at_mut(1); let (a, b) = items.split_at_mut(mid); let (ra, rb) = rest.split_at_mut(2 * mid - 2); let (x, y) = (at + 2, at + 2 * mid as u32);
    if n > 4096 { rayon::join(|| build(a, base, &mut l[0], ra, x, depth + 1), || build(b, base + mid as u32, &mut r[0], rb, y, depth + 1)); } else { build(a, base, &mut l[0], ra, x, depth + 1); build(b, base + mid as u32, &mut r[0], rb, y, depth + 1); }
}
/// Closes the gaps that leaves of several triangles left. Children stay side by side and after their parent.
fn tight(n: Vec<Node>) -> Vec<Node> {
    let mut o = Vec::with_capacity(n.len() / 2 + 2); o.push(n[0]); let mut todo = vec![0usize];
    while let Some(k) = todo.pop() { if o[k].count > 0 { continue; } let f = o[k].first as usize; let at = o.len(); o[k] = Node { first: at as u32, ..o[k] }; o.push(n[f]); o.push(n[f + 1]); todo.push(at + 1); todo.push(at); } o
}
fn closest(p: Vec3, t: &[Vec3; 3]) -> (Vec3, [f32; 3]) {
    // Ericson, Real-Time Collision Detection 5.1.5, about p.
    let (a, b, c) = (t[0] - p, t[1] - p, t[2] - p); let (ab, ac) = (b - a, c - a); let (d1, d2) = (-ab.dot(a), -ac.dot(a)); let at = |w: [f32; 3]| (p + a * w[0] + b * w[1] + c * w[2], w); if d1 <= 0.0 && d2 <= 0.0 { return at([1.0, 0.0, 0.0]); }
    let (d3, d4) = (-ab.dot(b), -ac.dot(b)); if d3 >= 0.0 && d4 <= d3 { return at([0.0, 1.0, 0.0]); } let vc = d1 * d4 - d3 * d2; if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 { let v = d1 / (d1 - d3); return at([1.0 - v, v, 0.0]); }
    let (d5, d6) = (-ab.dot(c), -ac.dot(c)); if d6 >= 0.0 && d5 <= d6 { return at([0.0, 0.0, 1.0]); } let vb = d5 * d2 - d1 * d6; if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 { let w = d2 / (d2 - d6); return at([1.0 - w, 0.0, w]); }
    let va = d3 * d6 - d5 * d4; if va <= 0.0 && d4 - d3 >= 0.0 && d5 - d6 >= 0.0 { let w = (d4 - d3) / ((d4 - d3) + (d5 - d6)); return at([0.0, 1.0 - w, w]); }
    let s = va + vb + vc; if s <= 0.0 { return at([1.0, 0.0, 0.0]); } let (v, w) = (vb / s, vc / s); at([1.0 - v - w, v, w])
}
fn box_dist2(p: Vec3, n: &Node) -> f32 { (n.lo - p).max(p - n.hi).max(Vec3::ZERO).length_squared() }
fn box_gap2(a: &Node, b: &Node) -> f32 { (a.lo - b.hi).max(b.lo - a.hi).max(Vec3::ZERO).length_squared() }
/// Watertight ray setup (Woop, Benthin, Wald 2013).
struct Ray { o: Vec3, inv: Vec3, k: [usize; 3], s: Vec3 }
impl Ray {
    fn new(o: Vec3, d: Vec3) -> Self { let a = d.abs(); let kz = if a.x >= a.y && a.x >= a.z { 0 } else if a.y >= a.z { 1 } else { 2 }; let (mut kx, mut ky) = ((kz + 1) % 3, (kz + 2) % 3); if d[kz] < 0.0 { std::mem::swap(&mut kx, &mut ky); } Self { o, inv: d.map(|x| 1.0 / if x == 0.0 { 1e-38f32.copysign(x) } else { x }), k: [kx, ky, kz], s: Vec3::new(d[kx] / d[kz], d[ky] / d[kz], 1.0 / d[kz]) } }
    #[inline] fn enter(&self, n: &Node, max: f32) -> f32 { let (a, b) = ((n.lo - self.o) * self.inv, (n.hi - self.o) * self.inv); let (lo, hi) = (a.min(b).max_element().max(0.0), a.max(b).min_element() * 1.000_000_5); if lo <= hi && lo <= max { lo } else { f32::INFINITY } }
    #[inline] fn tri(&self, t: &[Vec3; 3]) -> Option<(f32, [f32; 3])> {
        let [kx, ky, kz] = self.k; let q = t.map(|v| { let v = v - self.o; (v[kx] - self.s.x * v[kz], v[ky] - self.s.y * v[kz], self.s.z * v[kz]) }); let (a, b, c) = (q[0], q[1], q[2]);
        let (mut u, mut v, mut w) = (c.0 * b.1 - c.1 * b.0, a.0 * c.1 - a.1 * c.0, b.0 * a.1 - b.1 * a.0);
        if u == 0.0 || v == 0.0 || w == 0.0 { let f = |p: (f32, f32, f32), q: (f32, f32, f32)| (p.0 as f64 * q.1 as f64 - p.1 as f64 * q.0 as f64) as f32; u = f(c, b); v = f(a, c); w = f(b, a); }
        if (u < 0.0 || v < 0.0 || w < 0.0) && (u > 0.0 || v > 0.0 || w > 0.0) { return None; } let det = u + v + w; if det == 0.0 { return None; } let r = 1.0 / det; let d = (u * a.2 + v * b.2 + w * c.2) * r; (d >= 0.0).then_some((d, [u * r, v * r, w * r]))
    }
}
impl Bvh {
    pub fn new(m: &Mesh) -> Self { let t = poly::loop_tris(m); let ix: Vec<[u32; 3]> = t.iter().map(|t| t.corners.map(|c| m.corner_vert[c as usize])).collect(); let mut b = Self::from_tris(&m.positions, &ix); b.face = b.id.iter().map(|&i| t[i as usize].face).collect(); b }
    pub fn from_tris(positions: &[Vec3], tris: &[[u32; 3]]) -> Self {
        let mut items: Vec<Item> = tris.par_iter().with_min_len(4096).enumerate().map(|(i, t)| { let [a, b, c] = t.map(|v| positions[v as usize]); Item { lo: a.min(b).min(c), hi: a.max(b).max(c), id: i as u32 } }).collect(); if items.is_empty() { return Self::default(); }
        let mut nodes = vec![Node::default(); 2 * items.len() - 1]; { let (root, rest) = nodes.split_at_mut(1); build(&mut items, 0, &mut root[0], rest, 1, 0); } let nodes = tight(nodes); let id: Vec<u32> = items.iter().map(|i| i.id).collect(); let verts: Vec<[u32; 3]> = id.iter().map(|&i| tris[i as usize]).collect(); let tp: Vec<[Vec3; 3]> = verts.par_iter().with_min_len(4096).map(|t| t.map(|v| positions[v as usize])).collect();
        // Children always follow their parent, so one backward pass gathers them.
        let mut dipoles = vec![Dipole::default(); nodes.len()]; let mut w = vec![0f32; nodes.len()];
        for i in (0..nodes.len()).rev() { let n = &nodes[i]; let (mut mid, mut area, mut s) = (Vec3::ZERO, Vec3::ZERO, 0.0); if n.count > 0 { for t in &tp[n.first as usize..(n.first + n.count) as usize] { let a = (t[1] - t[0]).cross(t[2] - t[0]) * 0.5; let l = a.length(); area += a; mid += (t[0] + t[1] + t[2]) / 3.0 * l; s += l; } } else { for k in [n.first as usize, n.first as usize + 1] { area += dipoles[k].area; mid += dipoles[k].mid * w[k]; s += w[k]; } }
            let c = if s > 0.0 { mid / s } else { (n.lo + n.hi) * 0.5 }; w[i] = s; dipoles[i] = Dipole { mid: c, area, r2: (c - n.lo).max(n.hi - c).length_squared() }; }
        Self { nodes, tris: tp, face: id.clone(), id, verts, dipoles }
    }
    pub fn is_empty(&self) -> bool { self.tris.is_empty() }
    pub fn len(&self) -> usize { self.tris.len() }
    pub fn bounds(&self) -> Option<(Vec3, Vec3)> { self.nodes.first().map(|n| (n.lo, n.hi)) }
    fn hit(&self, i: usize, distance: f32, position: Vec3, bary: [f32; 3]) -> Hit { let t = &self.tris[i]; Hit { face: self.face[i], tri: self.id[i], distance, position, normal: (t[1] - t[0]).cross(t[2] - t[0]).try_normalize().unwrap_or_else(|| (t[1].as_dvec3() - t[0].as_dvec3()).cross(t[2].as_dvec3() - t[0].as_dvec3()).normalize_or_zero().as_vec3()), bary } }
    /// First hit within `max` (world units; `d` need not be unit length).
    pub fn ray_cast(&self, o: Vec3, d: Vec3, max: f32) -> Option<Hit> { self.ray_cast_where(o, d, max, |_| true) }
    /// The same, past triangles (by hit) that `keep` refuses.
    pub fn ray_cast_where(&self, o: Vec3, d: Vec3, max: f32, keep: impl Fn(&Hit) -> bool) -> Option<Hit> {
        let d = d.try_normalize()?; if self.nodes.is_empty() { return None; } let r = Ray::new(o, d); let mut best: Option<Hit> = None; let mut lim = max; let mut stack: SmallVec<[(f32, u32); 64]> = SmallVec::new(); let e = r.enter(&self.nodes[0], lim); if e.is_finite() { stack.push((e, 0)); }
        while let Some((t, i)) = stack.pop() {
            if t > lim { continue; } let n = &self.nodes[i as usize];
            if n.count > 0 { for k in n.first as usize..(n.first + n.count) as usize { if let Some((t, w)) = r.tri(&self.tris[k]) && t <= lim && best.is_none_or(|b| t < b.distance || self.id[k] < b.tri) { let q = &self.tris[k]; let h = self.hit(k, t, q[0] * w[0] + q[1] * w[1] + q[2] * w[2], w); if keep(&h) { best = Some(h); lim = t; } } } continue; }
            let (a, b) = (r.enter(&self.nodes[n.first as usize], lim), r.enter(&self.nodes[n.first as usize + 1], lim)); let (x, y) = ((a, n.first), (b, n.first + 1)); let (near, far) = if a <= b { (x, y) } else { (y, x) }; if far.0.is_finite() { stack.push(far); } if near.0.is_finite() { stack.push(near); }
        }
        best
    }
    /// Whether anything lies within `max` along the ray.
    pub fn occluded(&self, o: Vec3, d: Vec3, max: f32) -> bool {
        let Some(d) = d.try_normalize() else { return false }; if self.nodes.is_empty() { return false; } let r = Ray::new(o, d); let mut stack: SmallVec<[u32; 64]> = SmallVec::from_slice(&[0]);
        while let Some(i) = stack.pop() { let n = &self.nodes[i as usize]; if !r.enter(n, max).is_finite() { continue; } if n.count == 0 { stack.push(n.first); stack.push(n.first + 1); } else if self.tris[n.first as usize..(n.first + n.count) as usize].iter().any(|t| r.tri(t).is_some_and(|h| h.0 <= max)) { return true; } } false
    }
    /// Every hit along the ray within `max`, in no order.
    pub fn ray_all(&self, o: Vec3, d: Vec3, max: f32) -> Vec<Hit> {
        let Some(d) = d.try_normalize() else { return vec![] }; if self.nodes.is_empty() { return vec![]; } let r = Ray::new(o, d); let mut stack: SmallVec<[u32; 64]> = SmallVec::from_slice(&[0]); let mut out = vec![];
        while let Some(i) = stack.pop() { let n = &self.nodes[i as usize]; if !r.enter(n, max).is_finite() { continue; } if n.count == 0 { stack.push(n.first); stack.push(n.first + 1); } else { for k in n.first as usize..(n.first + n.count) as usize { let q = &self.tris[k]; if let Some((t, w)) = r.tri(q) && t <= max { out.push(self.hit(k, t, q[0] * w[0] + q[1] * w[1] + q[2] * w[2], w)); } } } } out
    }
    pub fn nearest(&self, p: Vec3, max: f32) -> Option<Hit> {
        if self.nodes.is_empty() || !p.is_finite() { return None; } let mut lim = if max < 1e19 { max * max } else { f32::INFINITY }; let mut best: Option<(usize, Vec3, [f32; 3], f32)> = None; let mut stack: SmallVec<[(f32, u32); 64]> = SmallVec::from_slice(&[(box_dist2(p, &self.nodes[0]), 0)]);
        while let Some((d, i)) = stack.pop() {
            if d > lim { continue; } let n = &self.nodes[i as usize];
            if n.count > 0 { for k in n.first as usize..(n.first + n.count) as usize { let (q, w) = closest(p, &self.tris[k]); let d = q.distance_squared(p); if d < lim || (d == lim && best.is_none_or(|b| self.id[k] < self.id[b.0])) { lim = d; best = Some((k, q, w, d)); } } continue; }
            let (a, b) = (box_dist2(p, &self.nodes[n.first as usize]), box_dist2(p, &self.nodes[n.first as usize + 1])); if a <= b { stack.push((b, n.first + 1)); stack.push((a, n.first)); } else { stack.push((a, n.first)); stack.push((b, n.first + 1)); }
        }
        best.map(|(k, q, w, d)| self.hit(k, d.sqrt(), q, w))
    }
    /// Every triangle within `max`, nearest point on each, sorted by distance.
    pub fn nearest_range(&self, p: Vec3, max: f32) -> Vec<Hit> {
        let mut out = vec![]; if self.nodes.is_empty() { return out; } let lim = max * max; let mut stack: SmallVec<[u32; 64]> = SmallVec::from_slice(&[0]);
        while let Some(i) = stack.pop() { let n = &self.nodes[i as usize]; if box_dist2(p, n) > lim { continue; } if n.count == 0 { stack.push(n.first); stack.push(n.first + 1); continue; } for k in n.first as usize..(n.first + n.count) as usize { let (q, w) = closest(p, &self.tris[k]); let d = q.distance_squared(p); if d <= lim { out.push(self.hit(k, d.sqrt(), q, w)); } } }
        out.sort_by(|a, b| a.distance.total_cmp(&b.distance).then(a.tri.cmp(&b.tri))); out
    }
    /// Pairs of nodes of either tree whose boxes meet, down to leaves; split into work for threads.
    fn meet<T: Send>(&self, o: &Bvh, leaf: impl Fn(&Node, &Node, &mut Vec<T>) + Sync) -> Vec<T> {
        if self.nodes.is_empty() || o.nodes.is_empty() { return vec![]; } let touch = |a: &Node, b: &Node| a.lo.cmple(b.hi).all() && b.lo.cmple(a.hi).all();
        let step = |(i, j): (u32, u32), put: &mut dyn FnMut((u32, u32))| -> bool { let (a, b) = (&self.nodes[i as usize], &o.nodes[j as usize]); if !touch(a, b) { return false; } if a.count > 0 && b.count > 0 { return true; } if b.count > 0 || (a.count == 0 && half_area(a.lo, a.hi) >= half_area(b.lo, b.hi)) { put((a.first, j)); put((a.first + 1, j)); } else { put((i, b.first)); put((i, b.first + 1)); } false };
        let mut work = vec![(0u32, 0u32)]; for _ in 0..12 { let mut next = vec![]; for w in work { if step(w, &mut |x| next.push(x)) { next.push(w); } } work = next; if work.len() > 4096 { break; } }
        work.into_par_iter().map(|w| { let mut out = vec![]; let mut s = vec![w]; while let Some(w) = s.pop() { if step(w, &mut |x| s.push(x)) { leaf(&self.nodes[w.0 as usize], &o.nodes[w.1 as usize], &mut out); } } out }).flatten_iter().collect()
    }
    /// Pairs of faces (mine, theirs) that intersect or touch.
    pub fn overlap(&self, o: &Bvh) -> Vec<(u32, u32)> {
        let mut v = self.meet(o, |a, b, out| for i in a.first as usize..(a.first + a.count) as usize { for j in b.first as usize..(b.first + b.count) as usize { if tris_meet(&self.tris[i], &o.tris[j]) { out.push((self.face[i], o.face[j])); } } }); v.par_sort_unstable(); v.dedup(); v
    }
    /// Pairs of its own faces that cross (sharing an edge or merely touching does not count), lower index first.
    /// Nor does one no deeper than the rounding of the coordinates: a large face's diagonals graze its nearly straight corners, on either side by chance.
    pub fn self_crossings(&self) -> Vec<(u32, u32)> {
        let mut v = self.meet(self, |a, b, out| for i in a.first as usize..(a.first + a.count) as usize { for j in b.first as usize..(b.first + b.count) as usize {
            if self.face[i] >= self.face[j] { continue; } let (x, y) = (self.verts[i], self.verts[j]); if x.iter().filter(|v| y.contains(v)).count() > 1 { continue; } let (s, t) = (&self.tris[i], &self.tris[j]);
            let cross = |p: &[Vec3; 3], pv: &[u32; 3], q: &[Vec3; 3], qv: &[u32; 3]| (0..3).any(|e| { let f = (e + 1) % 3; !qv.contains(&pv[e]) && !qv.contains(&pv[f]) && pierce(p[e], p[f], q, true) && deep(p[e], p[f], q) }); if cross(s, &x, t, &y) || cross(t, &y, s, &x) { out.push((self.face[i], self.face[j])); }
        } }); v.par_sort_unstable(); v.dedup(); v
    }
    /// Generalized winding number about p: near 1 inside, 0 outside (Barill et al. 2018, far parts as dipoles).
    pub fn winding(&self, p: Vec3) -> f32 {
        if self.nodes.is_empty() { return 0.0; } let mut s = 0f64; let mut stack: SmallVec<[u32; 64]> = SmallVec::from_slice(&[0]);
        while let Some(i) = stack.pop() {
            let d = &self.dipoles[i as usize]; let v = d.mid - p; let l2 = v.length_squared(); if l2 > d.r2 * 5.3 { s += (d.area.dot(v) / (l2 * l2.sqrt())) as f64; continue; } let n = &self.nodes[i as usize]; if n.count == 0 { stack.push(n.first); stack.push(n.first + 1); continue; }
            for t in &self.tris[n.first as usize..(n.first + n.count) as usize] { let [a, b, c] = t.map(|x| (x - p).as_dvec3()); let (x, y, z) = (a.length(), b.length(), c.length()); s += 2.0 * a.dot(b.cross(c)).atan2(x * y * z + a.dot(b) * z + b.dot(c) * x + c.dot(a) * y); }
        }
        (s / (4.0 * std::f64::consts::PI)) as f32
    }
}
fn side(a: Vec3, b: Vec3, c: Vec3, d: Vec3) -> f64 { let k = |p: Vec3| robust::Coord3D { x: p.x as f64, y: p.y as f64, z: p.z as f64 }; robust::orient3d(k(a), k(b), k(c), k(d)) }
/// Whether segment p-q goes through triangle t, exactly. `strict`: through its inside, not touching.
fn pierce(p: Vec3, q: Vec3, t: &[Vec3; 3], strict: bool) -> bool {
    let (a, b) = (side(t[0], t[1], t[2], p), side(t[0], t[1], t[2], q)); if (a > 0.0 && b > 0.0) || (a < 0.0 && b < 0.0) || (a == 0.0 && b == 0.0) || (strict && (a == 0.0 || b == 0.0)) { return false; }
    let s = [side(p, q, t[0], t[1]), side(p, q, t[1], t[2]), side(p, q, t[2], t[0])]; if strict { s.iter().all(|x| *x > 0.0) || s.iter().all(|x| *x < 0.0) } else { s.iter().all(|x| *x >= 0.0) || s.iter().all(|x| *x <= 0.0) }
}
/// Whether segment p-q, which goes through triangle t, does so by more than rounding: both ends off its plane and the crossing off its sides.
fn deep(p: Vec3, q: Vec3, t: &[Vec3; 3]) -> bool {
    let big = [p, q, t[0], t[1], t[2]].iter().map(|p| p.abs().max_element()).fold(0.0, f32::max); let tol = big as f64 * 4.0 * f32::EPSILON as f64; let ([a, b, c], p, q) = (t.map(|p| p.as_dvec3()), p.as_dvec3(), q.as_dvec3());
    let n = (b - a).cross(c - a).normalize_or_zero(); let (d, e) = (n.dot(p - a), n.dot(q - a)); if d.abs().min(e.abs()) <= tol { return false; }
    let x = p + (q - p) * (d / (d - e)); [(a, b), (b, c), (c, a)].iter().all(|(a, b)| (*b - *a).cross(x - *a).dot(n) > tol * (*b - *a).length())
}
fn tris_meet(a: &[Vec3; 3], b: &[Vec3; 3]) -> bool {
    let s = a.map(|p| side(b[0], b[1], b[2], p)); if s.iter().all(|x| *x > 0.0) || s.iter().all(|x| *x < 0.0) { return false; }
    if s.iter().all(|x| *x == 0.0) {
        // One plane: compare in 2D, looking along its widest axis.
        let n = (b[1] - b[0]).cross(b[2] - b[0]).abs(); let k = if n.x >= n.y && n.x >= n.z { 0 } else if n.y >= n.z { 1 } else { 2 }; let f = |p: Vec3| DVec2::new(p[(k + 1) % 3] as f64, p[(k + 2) % 3] as f64); let (p, q) = (a.map(f), b.map(f)); let o = poly::orient;
        let inside = |p: DVec2, t: &[DVec2; 3]| { let s = [o(t[0], t[1], p), o(t[1], t[2], p), o(t[2], t[0], p)]; s.iter().all(|x| *x >= 0.0) || s.iter().all(|x| *x <= 0.0) }; if inside(p[0], &q) || inside(q[0], &p) { return true; }
        return (0..3).any(|i| (0..3).any(|j| { let (a, b, c, d) = (p[i], p[(i + 1) % 3], q[j], q[(j + 1) % 3]); o(a, b, c) * o(a, b, d) <= 0.0 && o(c, d, a) * o(c, d, b) <= 0.0 && a.max(b).cmpge(c.min(d)).all() && c.max(d).cmpge(a.min(b)).all() }));
    }
    (0..3).any(|i| pierce(a[i], a[(i + 1) % 3], b, false) || pierce(b[i], b[(i + 1) % 3], a, false))
}
fn segs(p: Vec3, q: Vec3, a: Vec3, b: Vec3) -> (Vec3, Vec3) {
    let (d1, d2, r) = (q - p, b - a, p - a); let (l1, l2) = (d1.length_squared(), d2.length_squared()); let f = d2.dot(r); let c = d1.dot(r); let k = d1.dot(d2); let den = l1 * l2 - k * k;
    let mut s = if den > l1 * l2 * 1e-7 { ((k * f - c * l2) / den).clamp(0.0, 1.0) } else { 0.0 }; let mut t = if l2 > 0.0 { (k * s + f) / l2 } else { 0.0 }; if t < 0.0 { t = 0.0; s = if l1 > 0.0 { (-c / l1).clamp(0.0, 1.0) } else { 0.0 }; } else if t > 1.0 { t = 1.0; s = if l1 > 0.0 { ((k - c) / l1).clamp(0.0, 1.0) } else { 0.0 }; } (p + d1 * s, a + d2 * t)
}
/// Squared distance between triangles with the points.
fn tri_gap(a: &[Vec3; 3], b: &[Vec3; 3]) -> (f32, Vec3, Vec3) {
    if tris_meet(a, b) { // Any point they share: where an edge goes through.
        for (s, t) in [(a, b), (b, a)] { for i in 0..3 { let (p, q) = (s[i], s[(i + 1) % 3]); if pierce(p, q, t, false) { let (x, y) = (side(t[0], t[1], t[2], p), side(t[0], t[1], t[2], q)); let w = p.lerp(q, (x / (x - y)) as f32); return (0.0, w, w); } } } let w = closest(a[0], b).0; return (0.0, w, w); }
    let mut best = (f32::INFINITY, Vec3::ZERO, Vec3::ZERO); let mut put = |p: Vec3, q: Vec3| { let d = p.distance_squared(q); if d < best.0 { best = (d, p, q); } }; for &p in a { put(p, closest(p, b).0); } for &q in b { put(closest(q, a).0, q); }
    for i in 0..3 { for j in 0..3 { let (p, q) = segs(a[i], a[(i + 1) % 3], b[j], b[(j + 1) % 3]); put(p, q); } } best
}

/// Balanced tree over points.
#[derive(Clone, Debug, Default)]
pub struct KdTree { p: Vec<(Vec3, u32)>, axis: Vec<u8> }
impl KdTree {
    pub fn new(points: &[Vec3]) -> Self {
        let mut p: Vec<(Vec3, u32)> = points.iter().copied().zip(0..).filter(|x| x.0.is_finite()).collect(); let mut axis = vec![0u8; p.len()];
        fn rec(p: &mut [(Vec3, u32)], ax: &mut [u8]) { let n = p.len(); if n <= 8 { return; } let (lo, hi) = p.iter().fold((p[0].0, p[0].0), |(a, b), x| (a.min(x.0), b.max(x.0))); let e = hi - lo; let k = if e.x >= e.y && e.x >= e.z { 0 } else if e.y >= e.z { 1 } else { 2 }; let m = n / 2; p.select_nth_unstable_by(m, |a, b| a.0[k].total_cmp(&b.0[k]).then(a.1.cmp(&b.1))); ax[m] = k as u8; let (a, b) = p.split_at_mut(m); let (c, d) = ax.split_at_mut(m); if n > 8192 { rayon::join(|| rec(a, c), || rec(&mut b[1..], &mut d[1..])); } else { rec(a, c); rec(&mut b[1..], &mut d[1..]); } }
        rec(&mut p, &mut axis); Self { p, axis }
    }
    pub fn len(&self) -> usize { self.p.len() }
    pub fn is_empty(&self) -> bool { self.p.is_empty() }
    /// Visits points while `see` narrows the squared radius.
    fn walk(&self, q: Vec3, mut r2: f32, see: &mut dyn FnMut(f32, u32, &mut f32)) {
        let mut stack: SmallVec<[(f32, u32, u32); 64]> = SmallVec::from_slice(&[(0.0, 0, self.p.len() as u32)]);
        while let Some((d, lo, hi)) = stack.pop() { if d > r2 { continue; } let n = hi - lo; if n <= 8 { for x in &self.p[lo as usize..hi as usize] { let d = x.0.distance_squared(q); if d <= r2 { see(d, x.1, &mut r2); } } continue; }
            let m = lo + n / 2; let x = self.p[m as usize]; let dd = x.0.distance_squared(q); if dd <= r2 { see(dd, x.1, &mut r2); } let k = self.axis[m as usize] as usize; let g = q[k] - x.0[k]; let (near, far) = if g < 0.0 { ((lo, m), (m + 1, hi)) } else { ((m + 1, hi), (lo, m)) }; stack.push((d.max(g * g), far.0, far.1)); stack.push((d, near.0, near.1)); }
    }
    /// (index, distance). The lowest index wins ties.
    pub fn nearest(&self, p: Vec3) -> Option<(u32, f32)> { let mut b: Option<(f32, u32)> = None; self.walk(p, f32::INFINITY, &mut |d, i, r| { if b.is_none_or(|x| d < x.0 || (d == x.0 && i < x.1)) { b = Some((d, i)); *r = d; } }); b.map(|(d, i)| (i, d.sqrt())) }
    /// The n nearest, sorted.
    pub fn nearest_n(&self, p: Vec3, n: usize) -> Vec<(u32, f32)> {
        #[derive(PartialEq)] struct K(f32, u32); impl Eq for K {} impl PartialOrd for K { fn partial_cmp(&self, o: &Self) -> Option<std::cmp::Ordering> { Some(self.cmp(o)) } } impl Ord for K { fn cmp(&self, o: &Self) -> std::cmp::Ordering { self.0.total_cmp(&o.0).then(self.1.cmp(&o.1)) } }
        if n == 0 { return vec![]; } let mut h = std::collections::BinaryHeap::with_capacity(n.min(self.len()) + 1); self.walk(p, f32::INFINITY, &mut |d, i, r| { h.push(K(d, i)); if h.len() > n { h.pop(); } if h.len() == n && let Some(t) = h.peek() { *r = t.0; } }); h.into_sorted_vec().into_iter().map(|k| (k.1, k.0.sqrt())).collect()
    }
    /// All within r, sorted by distance.
    pub fn range(&self, p: Vec3, r: f32) -> Vec<(u32, f32)> { let mut o = vec![]; if r.is_nan() || r < 0.0 { return o; } self.walk(p, r * r, &mut |d, i, _| o.push((i, d.sqrt()))); o.sort_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0))); o }
}
/// Inside a closed mesh, by generalized winding: small holes do not flip it.
pub fn point_inside(b: &Bvh, p: Vec3) -> bool { b.winding(p).abs() > 0.5 }
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Clearance { /// Smallest gap between the surfaces; 0 where they cross.
    pub distance: f32, pub point_a: Vec3, pub point_b: Vec3, pub face_a: u32, pub face_b: u32,
    /// How deep the deepest vertex of either lies inside the other; 0 when apart. Needs closed meshes.
    pub penetration: f32, /// That vertex, and the nearest surface point that would free it.
    pub deepest: Option<[Vec3; 2]> }
/// Smallest distance between two surfaces and where. None if either has no faces.
pub fn mesh_distance(a: &Mesh, b: &Mesh) -> Option<Clearance> { bvh_distance(&Bvh::new(a), &Bvh::new(b)) }
pub fn bvh_distance(x: &Bvh, y: &Bvh) -> Option<Clearance> {
    if x.is_empty() || y.is_empty() { return None; }
    // A first guess, then both trees together, nearest boxes first.
    let h = y.nearest(x.tris[0][0], f32::INFINITY)?; let (mut g, mut pa, mut pb) = tri_gap(&x.tris[0], &y.tris[y.id.iter().position(|i| *i == h.tri)?]); let (mut fa, mut fb) = (x.face[0], h.face); let mut stack = vec![(box_gap2(&x.nodes[0], &y.nodes[0]), 0u32, 0u32)];
    while let Some((d, i, j)) = stack.pop() {
        if d >= g { continue; } let (m, n) = (&x.nodes[i as usize], &y.nodes[j as usize]);
        if m.count > 0 && n.count > 0 { for i in m.first as usize..(m.first + m.count) as usize { for j in n.first as usize..(n.first + n.count) as usize { let r = tri_gap(&x.tris[i], &y.tris[j]); if r.0 < g { (g, pa, pb) = r; (fa, fb) = (x.face[i], y.face[j]); } } } if g == 0.0 { break; } continue; }
        let kids = if n.count > 0 || (m.count == 0 && half_area(m.lo, m.hi) >= half_area(n.lo, n.hi)) { [(m.first, j), (m.first + 1, j)] } else { [(i, n.first), (i, n.first + 1)] }; let mut k = kids.map(|(i, j)| (box_gap2(&x.nodes[i as usize], &y.nodes[j as usize]), i, j)); if k[0].0 < k[1].0 { k.swap(0, 1); } stack.extend(k.into_iter().filter(|k| k.0 < g));
    }
    Some(Clearance { distance: g.sqrt(), point_a: pa, point_b: pb, face_a: fa, face_b: fb, penetration: 0.0, deepest: None })
}
/// The same with each mesh under its own matrix (results in the shared space), plus penetration depth.
/// In how many pieces `a` lies outside the closed mesh `b`: 1 for a part that ends in it, 2 for one that comes out again.
pub fn outside_pieces(a: &Mesh, b: &Mesh) -> usize {
    let t = Bvh::new(b); let Some((lo, hi)) = b.bounds() else { return 0 };
    let out: Vec<bool> = a.positions.par_iter().with_min_len(64).map(|p| !(p.cmpge(lo).all() && p.cmple(hi).all() && point_inside(&t, *p))).collect();
    let mut p: Vec<u32> = (0..a.verts_len() as u32).collect(); // An edge holds its ends together only where it does not pass through `b`.
    let free: Vec<[u32; 2]> = a.edges.par_iter().with_min_len(64).copied().filter(|e| { let (x, y) = (a.positions[e[0] as usize], a.positions[e[1] as usize]); let d = y - x; let l = d.length(); out[e[0] as usize] && out[e[1] as usize] && (l == 0.0 || t.ray_cast(x, d / l, l).is_none()) }).collect();
    for e in free { crate::ops::union(&mut p, e[0], e[1]); }
    let mut roots: Vec<u32> = (0..p.len() as u32).filter(|v| out[*v as usize]).map(|v| crate::ops::root(&mut p, v)).collect(); roots.sort_unstable(); roots.dedup(); roots.len()
}
pub fn clearance(a: &Mesh, a_mat: &Mat4, b: &Mesh, b_mat: &Mat4) -> Option<Clearance> {
    let tree = |m: &Mesh, t: &Mat4| { let p: Vec<Vec3> = m.positions.iter().map(|p| t.transform_point3(*p)).collect(); let lt = poly::loop_tris(m); let ix: Vec<[u32; 3]> = lt.iter().map(|t| t.corners.map(|c| m.corner_vert[c as usize])).collect(); let mut b = Bvh::from_tris(&p, &ix); b.face = b.id.iter().map(|&i| lt[i as usize].face).collect(); (b, p) };
    let ((x, pa), (y, pb)) = (tree(a, a_mat), tree(b, b_mat)); let mut c = bvh_distance(&x, &y)?;
    let deep = |p: &[Vec3], t: &Bvh| { let (lo, hi) = t.bounds()?; p.par_iter().filter(|p| p.cmpge(lo).all() && p.cmple(hi).all() && point_inside(t, **p)).filter_map(|p| t.nearest(*p, f32::INFINITY).map(|h| (h.distance, *p, h.position))).reduce_with(|a, b| if b.0 > a.0 || (b.0 == a.0 && b.1.to_array() < a.1.to_array()) { b } else { a }) };
    for (d, p, q) in [deep(&pa, &y), deep(&pb, &x)].into_iter().flatten() { if d > c.penetration { c.penetration = d; c.deepest = Some([p, q]); } } Some(c)
}

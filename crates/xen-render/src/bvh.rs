//! Eight-wide bounding volume hierarchy: built in parallel with the surface area heuristic, traversed with AVX2 where the CPU has
//! it. The triangle test is the watertight one of Woop, Benthin and Wald (2013): nothing slips between neighbours, not even at a vertex.
use crate::math::mix;
use glam::{Affine3A, Vec3, Vec4};
use rayon::prelude::*;
use std::mem::MaybeUninit;

#[derive(Clone, Copy, Debug)]
pub struct Aabb { pub lo: Vec3, pub hi: Vec3 }
impl Aabb {
    pub const EMPTY: Self = Self { lo: Vec3::INFINITY, hi: Vec3::NEG_INFINITY };
    #[inline] pub fn grow(&mut self, p: Vec3) { self.lo = self.lo.min(p); self.hi = self.hi.max(p); }
    #[inline] pub fn join(self, o: Self) -> Self { Self { lo: self.lo.min(o.lo), hi: self.hi.max(o.hi) } }
    #[inline] pub fn area(&self) -> f32 { let d = self.hi - self.lo; if d.x < 0.0 { 0.0 } else { d.x * d.y + d.y * d.z + d.z * d.x } }
    pub fn is_empty(&self) -> bool { self.lo.x > self.hi.x }
    pub fn center(&self) -> Vec3 { (self.lo + self.hi) * 0.5 }
    /// Bounds of the transformed box.
    pub fn transform(&self, m: &Affine3A) -> Self {
        if self.is_empty() { return *self; }
        let c = m.transform_point3(self.center()); let e = (self.hi - self.lo) * 0.5;
        let r = Vec3::from(m.matrix3.x_axis.abs()) * e.x + Vec3::from(m.matrix3.y_axis.abs()) * e.y + Vec3::from(m.matrix3.z_axis.abs()) * e.z;
        // The centre and the half size are rounded: keep the box conservative.
        let pad = (c.abs() + r) * (4.0 * f32::EPSILON); Self { lo: c - r - pad, hi: c + r + pad }
    }
}

const LEAF: u32 = 1 << 31;
const NONE: u32 = u32::MAX;
#[repr(C, align(32))]
#[derive(Clone, Copy)]
struct Node { b: [[f32; 8]; 6], /// Inner node index, or LEAF | count << 28 | first; NONE when empty.
    child: [u32; 8] }
const EMPTY_NODE: Node = Node { b: [[f32::INFINITY; 8], [f32::INFINITY; 8], [f32::INFINITY; 8], [f32::NEG_INFINITY; 8], [f32::NEG_INFINITY; 8], [f32::NEG_INFINITY; 8]], child: [NONE; 8] };

/// Four triangles side by side; unused lanes hold NaN and never hit.
#[repr(C, align(16))]
#[derive(Clone, Copy)]
struct Tri4 { v: [[[f32; 4]; 3]; 3], id: [u32; 4] }

/// One Catmull-Rom hair segment: positions and radius of its four keys.
#[derive(Clone, Copy, Debug)]
pub struct Segment(pub [Vec4; 4]);
impl Segment {
    /// The Bezier hull of the Catmull-Rom segment holds the curve.
    pub fn bounds(&self) -> Aabb {
        let [a, b, c, d] = self.0; let h = [b, b + (c - a) / 6.0, c - (d - b) / 6.0, c]; let r = h.iter().fold(0.0f32, |m, p| m.max(p.w.abs()));
        let mut x = Aabb::EMPTY; for p in h { x.grow(p.truncate() - r); x.grow(p.truncate() + r); } if (a + b + c + d).is_finite() { x } else { Aabb { lo: Vec3::NAN, hi: Vec3::NAN } }
    }
}

enum Prims { Tris(Vec<Tri4>), Curves(Vec<(u32, Segment)>, bool), Boxes(Vec<u32>) }
pub struct Bvh { nodes: Vec<Node>, prims: Prims, pub bounds: Aabb }

#[derive(Clone, Copy)]
struct Ref { lo: Vec3, id: u32, hi: Vec3 }
enum Bin { Leaf { b: Aabb, first: u32, count: u32 }, Inner { b: Aabb, kids: Box<(Bin, Bin)> } }
impl Bin { fn b(&self) -> Aabb { match self { Self::Leaf { b, .. } | Self::Inner { b, .. } => *b } } }

const BINS: usize = 16;
type Bins = [[(Aabb, u32); BINS]; 3];
fn build(refs: &mut [Ref], first: u32, max_leaf: usize, depth: u32) -> Bin {
    let n = refs.len();
    let measure = |r: &[Ref]| r.iter().fold((Aabb::EMPTY, Aabb::EMPTY), |(mut b, mut c), r| { b.lo = b.lo.min(r.lo); b.hi = b.hi.max(r.hi); c.grow(r.lo + r.hi); (b, c) });
    let (b, c) = if n > 1 << 16 { refs.par_chunks(1 << 14).map(measure).reduce(|| (Aabb::EMPTY, Aabb::EMPTY), |a, b| (a.0.join(b.0), a.1.join(b.1))) } else { measure(refs) };
    if n <= max_leaf { return Bin::Leaf { b, first, count: n as u32 }; }
    let ext = c.hi - c.lo; let scale = Vec3::select(ext.cmpgt(Vec3::ZERO), Vec3::splat(BINS as f32 * 0.9999) / ext.max(Vec3::splat(1e-37)), Vec3::ZERO);
    let bin = |r: &Ref, a: usize| (((r.lo[a] + r.hi[a] - c.lo[a]) * scale[a]) as usize).min(BINS - 1);
    let mut mid = 0;
    if depth < 60 && ext.max_element() > 0.0 {
        let fill = |r: &[Ref]| { let mut o: Bins = [[(Aabb::EMPTY, 0); BINS]; 3]; for r in r { for a in 0..3 { let x = &mut o[a][bin(r, a)]; x.0.lo = x.0.lo.min(r.lo); x.0.hi = x.0.hi.max(r.hi); x.1 += 1; } } o };
        let bins = if n > 1 << 16 { refs.par_chunks(1 << 14).map(fill).reduce(|| [[(Aabb::EMPTY, 0); BINS]; 3], |mut a, b| { for i in 0..3 { for j in 0..BINS { a[i][j].0 = a[i][j].0.join(b[i][j].0); a[i][j].1 += b[i][j].1; } } a }) } else { fill(refs) };
        let mut best = (f32::INFINITY, 0, 0);
        for a in 0..3 {
            if scale[a] == 0.0 { continue; }
            let mut right = [0.0f32; BINS]; let mut acc = (Aabb::EMPTY, 0u32);
            for i in (1..BINS).rev() { acc = (acc.0.join(bins[a][i].0), acc.1 + bins[a][i].1); right[i] = acc.0.area() * acc.1.div_ceil(4) as f32; }
            let mut acc = (Aabb::EMPTY, 0u32);
            for i in 1..BINS { acc = (acc.0.join(bins[a][i - 1].0), acc.1 + bins[a][i - 1].1); if acc.1 == 0 || acc.1 as usize == n { continue; } let cost = acc.0.area() * acc.1.div_ceil(4) as f32 + right[i]; if cost < best.0 { best = (cost, a, i); } }
        }
        if best.0.is_finite() {
            let (mut i, mut j) = (0, n);
            while i < j { if bin(&refs[i], best.1) < best.2 { i += 1; } else { j -= 1; refs.swap(i, j); } }
            mid = i;
        }
    }
    if mid == 0 || mid == n {
        // Everything in one place, or a very unbalanced tree: halve along the longest side.
        mid = n / 2; let a = ext.max_position();
        refs.select_nth_unstable_by(mid, |x, y| (x.lo[a] + x.hi[a]).total_cmp(&(y.lo[a] + y.hi[a])).then(x.id.cmp(&y.id)));
    }
    let (l, r) = refs.split_at_mut(mid); let at = first + mid as u32;
    let kids = if n > 4096 { rayon::join(|| build(l, first, max_leaf, depth + 1), || build(r, at, max_leaf, depth + 1)) } else { (build(l, first, max_leaf, depth + 1), build(r, at, max_leaf, depth + 1)) };
    Bin::Inner { b, kids: Box::new(kids) }
}
fn flatten(root: Bin, nodes: &mut Vec<Node>, leaf: &mut dyn FnMut(u32, u32) -> u32) -> u32 {
    let mut kids: Vec<Bin> = Vec::with_capacity(9); kids.push(root);
    while kids.len() < 8 {
        let Some(i) = (0..kids.len()).filter(|&i| matches!(kids[i], Bin::Inner { .. })).max_by(|&a, &b| kids[a].b().area().total_cmp(&kids[b].b().area())) else { break };
        if let Bin::Inner { kids: k, .. } = kids.swap_remove(i) { kids.push(k.0); kids.push(k.1); }
    }
    let me = nodes.len(); nodes.push(EMPTY_NODE);
    for (i, k) in kids.into_iter().enumerate() {
        let b = k.b(); let c = match k { Bin::Leaf { first, count, .. } => leaf(first, count), k => flatten(k, nodes, leaf) };
        let n = &mut nodes[me]; for a in 0..3 { n.b[a][i] = b.lo[a]; n.b[a + 3][i] = b.hi[a]; } n.child[i] = c;
    }
    me as u32
}
fn tree(boxes: impl IndexedParallelIterator<Item = Aabb>, max_leaf: usize) -> (Vec<Ref>, Option<Bin>, Aabb) {
    let mut refs: Vec<Ref> = boxes.enumerate().map(|(i, b)| Ref { lo: b.lo, id: i as u32, hi: b.hi }).collect();
    refs.retain(|r| r.lo.is_finite() && r.hi.is_finite());
    if refs.is_empty() { return (refs, None, Aabb::EMPTY); }
    let r = build(&mut refs, 0, max_leaf, 0); let b = r.b(); (refs, Some(r), b)
}

impl Bvh {
    pub fn triangles(tris: &[[Vec3; 3]]) -> Self {
        // glam's min drops NaN; the sum keeps it, so broken triangles are left out.
        let (refs, root, bounds) = tree(tris.par_iter().map(|t| { let s = t[0] + t[1] + t[2]; if s.is_finite() { Aabb { lo: t[0].min(t[1]).min(t[2]), hi: t[0].max(t[1]).max(t[2]) } } else { Aabb { lo: Vec3::NAN, hi: Vec3::NAN } } }), 4);
        let (mut nodes, mut packs) = (vec![], Vec::with_capacity(refs.len() / 3 + 1));
        if let Some(r) = root {
            flatten(r, &mut nodes, &mut |first, count| {
                let mut p = Tri4 { v: [[[f32::NAN; 4]; 3]; 3], id: [NONE; 4] };
                for k in 0..count as usize { let id = refs[first as usize + k].id; p.id[k] = id; for (v, q) in tris[id as usize].iter().enumerate() { for a in 0..3 { p.v[v][a][k] = q[a]; } } }
                packs.push(p); LEAF | 1 << 28 | (packs.len() as u32 - 1)
            });
        }
        Self { nodes, prims: Prims::Tris(packs), bounds }
    }
    /// `round`: with a round section instead of ribbons that face the ray.
    pub fn curves(segs: &[Segment], round: bool) -> Self {
        let (refs, root, bounds) = tree(segs.par_iter().map(Segment::bounds), 2); let mut nodes = vec![];
        if let Some(r) = root { flatten(r, &mut nodes, &mut |first, count| LEAF | count << 28 | first); }
        Self { nodes, prims: Prims::Curves(refs.iter().map(|r| (r.id, segs[r.id as usize])).collect(), round), bounds }
    }
    pub fn boxes(b: &[Aabb]) -> Self {
        let (refs, root, bounds) = tree(b.par_iter().map(|b| if b.is_empty() { Aabb { lo: Vec3::NAN, hi: Vec3::NAN } } else { *b }), 1); let mut nodes = vec![];
        if let Some(r) = root { flatten(r, &mut nodes, &mut |first, count| LEAF | count << 28 | first); }
        Self { nodes, prims: Prims::Boxes(refs.iter().map(|r| r.id).collect()), bounds }
    }
    pub fn bytes(&self) -> usize { self.nodes.len() * size_of::<Node>() + match &self.prims { Prims::Tris(t) => t.len() * size_of::<Tri4>(), Prims::Curves(c, _) => c.len() * size_of::<(u32, Segment)>(), Prims::Boxes(b) => b.len() * 4 } }
}

#[derive(Clone, Copy, Debug)]
pub struct Ray { pub o: Vec3, pub d: Vec3, pub tmin: f32, pub tmax: f32, /// Frames from the scene's, for what moves.
    pub time: f32 }
#[derive(Clone, Copy, Debug)]
pub struct RawHit { pub t: f32, pub u: f32, pub v: f32, pub prim: u32 }
pub enum Reply { /// Not a hit: look on.
    Ignore, /// The nearest so far: only nearer ones matter now.
    Keep, Stop }

struct Pre { o: Vec3, inv: Vec3, near: [usize; 3], far: [usize; 3] }
impl Pre {
    #[inline]
    fn new(r: &Ray) -> Self {
        let f = |x: f32| if x.abs() < 1e-30 { 1e30f32.copysign(x) } else { 1.0 / x }; let inv = Vec3::new(f(r.d.x), f(r.d.y), f(r.d.z));
        let s = [0, 1, 2].map(|a| if inv[a] < 0.0 { 3 } else { 0 }); Self { o: r.o, inv, near: [s[0], 1 + s[1], 2 + s[2]], far: [3 - s[0], 4 - s[1], 5 - s[2]] }
    }
}
/// Widens the far distance so that rounding never loses a box (Ize 2013).
const WIDEN: f32 = 1.0 + 4.0 * f32::EPSILON;

trait Simd {
    unsafe fn node(n: &Node, p: &Pre, tmin: f32, tmax: f32, dist: &mut [f32; 8]) -> u32;
    unsafe fn tri4(q: &Tri4, r: &Ray, h: &Shear, tmax: f32, out: &mut [[f32; 4]; 3]) -> u32;
}
struct Plain;
impl Simd for Plain {
    #[inline]
    unsafe fn node(n: &Node, p: &Pre, tmin: f32, tmax: f32, dist: &mut [f32; 8]) -> u32 {
        let mut m = 0;
        for i in 0..8 {
            let (mut a, mut b) = (tmin, tmax);
            for k in 0..3 { a = a.max((n.b[p.near[k]][i] - p.o[k]) * p.inv[k]); b = b.min((n.b[p.far[k]][i] - p.o[k]) * p.inv[k] * WIDEN); }
            dist[i] = a; m |= ((a <= b) as u32) << i;
        }
        m
    }
    #[inline]
    unsafe fn tri4(q: &Tri4, r: &Ray, h: &Shear, tmax: f32, out: &mut [[f32; 4]; 3]) -> u32 {
        let mut m = 0;
        for i in 0..4 { let v = |k: usize| Vec3::new(q.v[k][0][i], q.v[k][1][i], q.v[k][2][i]); if let Some((t, u, w)) = tri_sheared(r, h, tmax, v(0), v(1), v(2)) { out[0][i] = t; out[1][i] = u; out[2][i] = w; m |= 1 << i; } }
        m
    }
}
/// The ray as a shear that sends it to +Z: `k` orders the axes so that the longest part of the direction comes last.
#[derive(Clone, Copy)]
struct Shear { k: [usize; 3], s: Vec3 }
impl Shear { #[inline] fn new(d: Vec3) -> Self { let a = d.abs(); let z = if a.x > a.y { if a.x > a.z { 0 } else { 2 } } else if a.y > a.z { 1 } else { 2 }; let (x, y) = ((z + 1) % 3, (z + 2) % 3); Self { k: [x, y, z], s: Vec3::new(d[x] / d[z], d[y] / d[z], 1.0 / d[z]) } } }
/// Distance and the weights of the second and third corner.
pub fn tri(r: &Ray, tmax: f32, a: Vec3, b: Vec3, c: Vec3) -> Option<(f32, f32, f32)> { tri_sheared(r, &Shear::new(r.d), tmax, a, b, c) }
fn tri_sheared(r: &Ray, h: &Shear, tmax: f32, a: Vec3, b: Vec3, c: Vec3) -> Option<(f32, f32, f32)> {
    let f = |p: Vec3| { let p = p - r.o; let z = p[h.k[2]]; (p[h.k[0]] - h.s.x * z, p[h.k[1]] - h.s.y * z, z) }; let (a, b, c) = (f(a), f(b), f(c));
    let (u, v, w) = (c.0 * b.1 - c.1 * b.0, a.0 * c.1 - a.1 * c.0, b.0 * a.1 - b.1 * a.0);
    if !((u >= 0.0 && v >= 0.0 && w >= 0.0) || (u <= 0.0 && v <= 0.0 && w <= 0.0)) { return None; }
    let det = u + v + w; if det == 0.0 { return None; }
    let k = 1.0 / det; let t = (u * a.2 + v * b.2 + w * c.2) * h.s.z * k; if !(t >= r.tmin && t <= tmax) { return None; }
    Some((t, v * k, w * k))
}
/// Whether the ray, starting on this triangle, clearly passes through it: then leaving the triangle out is safe.
pub fn starts_inside(o: Vec3, d: Vec3, tri: &[Vec3; 3]) -> bool {
    let [v0, v1, v2] = tri.map(|v| v - o); let (u, v, w) = ((v2 + v0).cross(v2 - v0).dot(d), (v0 + v1).cross(v0 - v1).dot(d), (v1 + v2).cross(v1 - v2).dot(d));
    let eps = f32::EPSILON * (u + v + w).abs(); u.min(v).min(w) >= eps || u.max(v).max(w) <= -eps
}

#[cfg(target_arch = "x86_64")]
struct Avx2;
#[cfg(target_arch = "x86_64")]
impl Simd for Avx2 {
    #[inline]
    #[target_feature(enable = "avx2,fma")]
    unsafe fn node(n: &Node, p: &Pre, tmin: f32, tmax: f32, dist: &mut [f32; 8]) -> u32 {
        use std::arch::x86_64::*;
        // SAFETY: Node is 32-byte aligned and near/far are below 6; the caller has checked for AVX2.
        unsafe {
            let (ox, oy, oz) = (_mm256_set1_ps(p.o.x), _mm256_set1_ps(p.o.y), _mm256_set1_ps(p.o.z)); let (ix, iy, iz) = (_mm256_set1_ps(p.inv.x), _mm256_set1_ps(p.inv.y), _mm256_set1_ps(p.inv.z));
            macro_rules! f { ($k:expr, $o:expr, $i:expr) => { _mm256_mul_ps(_mm256_sub_ps(_mm256_load_ps(n.b.get_unchecked($k).as_ptr()), $o), $i) } }
            let near = _mm256_max_ps(_mm256_max_ps(f!(p.near[0], ox, ix), f!(p.near[1], oy, iy)), _mm256_max_ps(f!(p.near[2], oz, iz), _mm256_set1_ps(tmin)));
            let far = _mm256_min_ps(_mm256_mul_ps(_mm256_min_ps(_mm256_min_ps(f!(p.far[0], ox, ix), f!(p.far[1], oy, iy)), f!(p.far[2], oz, iz)), _mm256_set1_ps(WIDEN)), _mm256_set1_ps(tmax));
            _mm256_storeu_ps(dist.as_mut_ptr(), near); _mm256_movemask_ps(_mm256_cmp_ps::<_CMP_LE_OQ>(near, far)) as u32
        }
    }
    #[inline]
    #[target_feature(enable = "avx2,fma")]
    unsafe fn tri4(q: &Tri4, r: &Ray, h: &Shear, tmax: f32, out: &mut [[f32; 4]; 3]) -> u32 {
        use std::arch::x86_64::*;
        // The edge functions must not be fused: products rounded alike are what keeps shared edges consistent.
        macro_rules! edge { ($a:expr, $b:expr, $c:expr, $d:expr) => { _mm_sub_ps(_mm_mul_ps($a, $b), _mm_mul_ps($c, $d)) } }
        // SAFETY: loads and stores stay inside the arrays (`k` is a permutation of 0..3); the caller has checked for AVX2 and FMA.
        unsafe {
            let [kx, ky, kz] = h.k; let (ox, oy, oz) = (_mm_set1_ps(r.o[kx]), _mm_set1_ps(r.o[ky]), _mm_set1_ps(r.o[kz])); let (sx, sy) = (_mm_set1_ps(h.s.x), _mm_set1_ps(h.s.y));
            macro_rules! load { ($c:expr) => {{ let v = q.v.get_unchecked($c); let z = _mm_sub_ps(_mm_load_ps(v.get_unchecked(kz).as_ptr()), oz); (_mm_fnmadd_ps(sx, z, _mm_sub_ps(_mm_load_ps(v.get_unchecked(kx).as_ptr()), ox)), _mm_fnmadd_ps(sy, z, _mm_sub_ps(_mm_load_ps(v.get_unchecked(ky).as_ptr()), oy)), z) }} }
            let (a, b, c) = (load!(0), load!(1), load!(2)); let (u, v, w) = (edge!(c.0, b.1, c.1, b.0), edge!(a.0, c.1, a.1, c.0), edge!(b.0, a.1, b.1, a.0)); let zero = _mm_setzero_ps();
            let up = _mm_and_ps(_mm_and_ps(_mm_cmpge_ps(u, zero), _mm_cmpge_ps(v, zero)), _mm_cmpge_ps(w, zero)); let down = _mm_and_ps(_mm_and_ps(_mm_cmple_ps(u, zero), _mm_cmple_ps(v, zero)), _mm_cmple_ps(w, zero));
            let m = _mm_or_ps(up, down); if _mm_movemask_ps(m) == 0 { return 0; }
            let det = _mm_add_ps(_mm_add_ps(u, v), w); let k = _mm_div_ps(_mm_set1_ps(1.0), det);
            let t = _mm_mul_ps(_mm_mul_ps(_mm_fmadd_ps(u, a.2, _mm_fmadd_ps(v, b.2, _mm_mul_ps(w, c.2))), _mm_set1_ps(h.s.z)), k);
            let m = _mm_and_ps(_mm_and_ps(m, _mm_cmpneq_ps(det, zero)), _mm_and_ps(_mm_cmpge_ps(t, _mm_set1_ps(r.tmin)), _mm_cmple_ps(t, _mm_set1_ps(tmax))));
            let bits = _mm_movemask_ps(m) as u32; if bits == 0 { return 0; }
            _mm_storeu_ps(out[0].as_mut_ptr(), t); _mm_storeu_ps(out[1].as_mut_ptr(), _mm_mul_ps(v, k)); _mm_storeu_ps(out[2].as_mut_ptr(), _mm_mul_ps(w, k)); bits
        }
    }
}
const STACK: usize = 8 * 96;

/// Visits leaves near to far. `leaf` gets the leaf word and the distance limit, and says whether to stop.
#[inline(always)]
unsafe fn walk<S: Simd>(bvh: &Bvh, r: &Ray, tmax: &mut f32, mut leaf: impl FnMut(u32, &mut f32) -> bool) -> bool {
    if bvh.nodes.is_empty() { return false; }
    let p = Pre::new(r); let mut stack = [MaybeUninit::<(u32, f32)>::uninit(); STACK]; let mut n = 0; let mut cur = 0u32; let mut dist = [0.0f32; 8];
    loop {
        if cur & LEAF == 0 {
            let node = &bvh.nodes[cur as usize];
            // SAFETY: S is only chosen when the CPU supports it.
            let mut m = unsafe { S::node(node, &p, r.tmin, *tmax, &mut dist) };
            if m != 0 {
                let first = m.trailing_zeros() as usize; m &= m - 1;
                if m == 0 { cur = node.child[first]; continue; }
                // Push the farther children, nearest on top.
                let base = n; let (mut near, mut nd) = (node.child[first], dist[first]);
                while m != 0 {
                    let i = m.trailing_zeros() as usize; m &= m - 1; let (mut c, mut d) = (node.child[i], dist[i]);
                    if d < nd { std::mem::swap(&mut c, &mut near); std::mem::swap(&mut d, &mut nd); }
                    let mut k = n; n += 1;
                    // SAFETY: slots base..n were written in this loop.
                    unsafe { while k > base && stack[k - 1].assume_init().1 < d { stack[k] = stack[k - 1]; k -= 1; } }
                    stack[k] = MaybeUninit::new((c, d));
                }
                cur = near; continue;
            }
        } else if cur != NONE && leaf(cur, tmax) { return true; }
        loop {
            if n == 0 { return false; }
            n -= 1;
            // SAFETY: every slot below n has been written.
            let (c, d) = unsafe { stack[n].assume_init() };
            if d <= *tmax { cur = c; break; }
        }
    }
}
#[inline(always)]
unsafe fn blas<S: Simd>(bvh: &Bvh, r: &Ray, tmax: &mut f32, f: &mut impl FnMut(RawHit) -> Reply) -> bool {
    let mut out = [[0.0f32; 4]; 3]; let shear = Shear::new(r.d);
    // SAFETY: as `walk`.
    unsafe { walk::<S>(bvh, r, tmax, |leaf, tmax| {
        let (first, count) = ((leaf & 0x0fff_ffff) as usize, (leaf >> 28 & 7) as usize);
        match &bvh.prims {
            Prims::Tris(t) => {
                let q = &t[first]; let mut m = S::tri4(q, r, &shear, *tmax, &mut out);
                while m != 0 { let i = m.trailing_zeros() as usize; m &= m - 1; let h = RawHit { t: out[0][i], u: out[1][i], v: out[2][i], prim: q.id[i] }; if h.t > *tmax { continue; } match f(h) { Reply::Ignore => {} Reply::Keep => *tmax = h.t, Reply::Stop => return true } }
            }
            Prims::Curves(c, round) => for (id, s) in &c[first..first + count] { if let Some((t, u, v)) = if *round { crate::round::thick(r, *tmax, s) } else { ribbon(r, *tmax, s) } { match f(RawHit { t, u, v, prim: *id }) { Reply::Ignore => {} Reply::Keep => *tmax = t, Reply::Stop => return true } } },
            Prims::Boxes(b) => for &id in &b[first..first + count] { if let Reply::Stop = f(RawHit { t: 0.0, u: 0.0, v: 0.0, prim: id }) { return true; } },
        }
        false
    }) }
}
#[cfg(target_arch = "x86_64")]
fn wide() -> bool { is_x86_feature_detected!("avx2") && is_x86_feature_detected!("fma") }

#[inline(always)]
unsafe fn one<S: Simd>(bvh: &Bvh, r: &Ray, mut f: impl FnMut(RawHit) -> Reply) -> bool { let mut t = r.tmax; unsafe { blas::<S>(bvh, r, &mut t, &mut f) } }
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2,fma")]
unsafe fn one_wide(bvh: &Bvh, r: &Ray, f: impl FnMut(RawHit) -> Reply) -> bool { unsafe { one::<Avx2>(bvh, r, f) } }
/// Hands every candidate to `f`, roughly near to far; true when `f` stopped the search.
pub fn intersect(bvh: &Bvh, r: &Ray, f: impl FnMut(RawHit) -> Reply) -> bool {
    #[cfg(target_arch = "x86_64")]
    // SAFETY: the CPU features have just been checked.
    if wide() { return unsafe { one_wide(bvh, r, f) }; }
    // SAFETY: the plain version needs no CPU feature.
    unsafe { one::<Plain>(bvh, r, f) }
}

/// An object placed in the world.
pub struct Placed<'a> { pub bvh: &'a Bvh, pub to_local: Affine3A, /// Its shape changes: `bvh` is the tree of the ray's time.
    pub bend: Option<&'a crate::motion::Bend>, /// Spheres instead of triangles.
    pub balls: Option<&'a crate::round::Balls> }
#[inline(always)]
unsafe fn two<'a, S: Simd>(top: &Bvh, inst: &impl Fn(u32) -> Option<Placed<'a>>, r: &Ray, mut f: impl FnMut(u32, RawHit) -> Reply) -> bool {
    let mut best = r.tmax;
    // SAFETY: as `walk`.
    unsafe { walk::<S>(top, r, &mut best, |leaf, tmax| {
        let Prims::Boxes(ids) = &top.prims else { return false }; let id = ids[(leaf & 0x0fff_ffff) as usize]; let Some(p) = inst(id) else { return false };
        let l = Ray { o: p.to_local.transform_point3(r.o), d: p.to_local.transform_vector3(r.d), tmin: r.tmin, tmax: *tmax, time: r.time };
        if p.bend.is_some() || p.balls.is_some() { return walk::<S>(p.bvh, &l, tmax, |leaf, tmax| {
            let Prims::Boxes(ids) = &p.bvh.prims else { return false }; let first = (leaf & 0x0fff_ffff) as usize;
            for &i in &ids[first..first + (leaf >> 28 & 7) as usize] { if let Some(h) = match (p.bend, p.balls) { (Some(b), _) => b.test(i, &l, *tmax), (_, Some(b)) => b.test(i, &l, *tmax), _ => None } { match f(id, h) { Reply::Ignore => {} Reply::Keep => *tmax = h.t, Reply::Stop => return true } } } false
        }); }
        blas::<S>(p.bvh, &l, tmax, &mut |h| f(id, h))
    }) }
}
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2,fma")]
unsafe fn two_wide<'a>(top: &Bvh, inst: &impl Fn(u32) -> Option<Placed<'a>>, r: &Ray, f: impl FnMut(u32, RawHit) -> Reply) -> bool { unsafe { two::<Avx2>(top, inst, r, f) } }
/// Two levels: `inst` gives the tree of an instance, or None to pass it by; `f` gets the instance number and the hit.
pub fn intersect_all<'a>(top: &Bvh, inst: &impl Fn(u32) -> Option<Placed<'a>>, r: &Ray, f: impl FnMut(u32, RawHit) -> Reply) -> bool {
    #[cfg(target_arch = "x86_64")]
    // SAFETY: the CPU features have just been checked.
    if wide() { return unsafe { two_wide(top, inst, r, f) }; }
    // SAFETY: the plain version needs no CPU feature.
    unsafe { two::<Plain>(top, inst, r, f) }
}

#[inline] pub fn catmull(c: &[Vec4; 4], t: f32) -> Vec4 { let s = 1.0 - t; 0.5 * (c[0] * (-t * s * s) + c[1] * (2.0 + t * t * (3.0 * t - 5.0)) + c[2] * (2.0 + s * s * (3.0 * s - 5.0)) + c[3] * (-s * t * t)) }
#[inline] pub fn catmull_d(c: &[Vec4; 4], t: f32) -> Vec4 { let s = 1.0 - t; 0.5 * (c[0] * (-s * s + 2.0 * s * t) + c[1] * (2.0 * t * (3.0 * t - 5.0) + 3.0 * t * t) + c[2] * (2.0 * s * (3.0 * t + 2.0) - 3.0 * s * s) + c[3] * (-2.0 * s * t + t * t)) }
/// Ray-facing ribbon, in four straight pieces: Blender's "Rounded Ribbons" with its default subdivisions. u runs along, v is -1..1 across.
pub fn ribbon(r: &Ray, tmax: f32, s: &Segment) -> Option<(f32, f32, f32)> {
    let il = 1.0 / r.d.length(); let d = r.d * il;
    let (dx0, dx1) = (Vec3::new(0.0, d.z, -d.y), Vec3::new(-d.z, 0.0, d.x)); let x = if dx0.length_squared() > dx1.length_squared() { dx0 } else { dx1 }.normalize(); let y = d.cross(x).normalize(); let z = d * il;
    let c = s.0.map(|p| { let q = p.truncate() - r.o; Vec4::new(x.dot(q), y.dot(q), z.dot(q), p.w) });
    let m = c.iter().fold(Vec4::ZERO, |m, p| m.max(p.abs())); let eps = 4.0 * f32::EPSILON * m.max_element();
    let side = |d: Vec4, p: Vec4, q: Vec4| { let d = if d.truncate().abs().max_element() < eps { q - p } else { d }; let n = Vec3::new(d.y, -d.x, 0.0).normalize_or_zero(); if n == Vec3::ZERO { Vec3::X } else { n } };
    const N: usize = 4; let mut p0 = catmull(&c, 0.0); let mut w0 = side(catmull_d(&c, 0.0), p0, catmull(&c, 1.0 / N as f32)) * p0.w;
    for i in 0..N {
        let u = i as f32 / N as f32; let p1 = catmull(&c, u + 1.0 / N as f32); let w1 = side(catmull_d(&c, u + 1.0 / N as f32), p0, p1) * p1.w;
        let dp = (p1 - p0).truncate().truncate(); let num = dp.x * p0.y - dp.y * p0.x; let rad = p0.w.max(p1.w);
        if num * num <= rad * rad * dp.length_squared() {
            let (a, b) = (p0.truncate(), p1.truncate());
            if let Some((t, qu, qv)) = quad(a + w0, b + w1, b - w1, a - w0, r.tmin, tmax) && t > 2.0 * mix(p0.w, p1.w, qu) * il { return Some((t, u + qu / N as f32, 2.0 * qv - 1.0)); }
        }
        p0 = p1; w0 = w1;
    }
    None
}
/// The quad a-b-c-d against the ray from the origin along +Z; u runs from a to b, v from a to d.
fn quad(a: Vec3, b: Vec3, c: Vec3, d: Vec3, tmin: f32, tmax: f32) -> Option<(f32, f32, f32)> {
    let half = d.cross(b - d).z <= 0.0; let (v0, v1, v2) = if half { (a, b, d) } else { (c, d, b) }; let (e0, e1) = (v2 - v0, v0 - v1);
    let (u, v) = (v0.cross(e0).z, v1.cross(e1).z); if u.max(v) > 0.0 { return None; }
    let ng = e1.cross(e0); if ng.z == 0.0 { return None; }
    let k = 1.0 / ng.z; let t = k * v0.dot(ng); if !(t >= tmin && t <= tmax) { return None; }
    let (u, v) = (u * k, v * k); Some(if half { (t, u, v) } else { (t, 1.0 - u, 1.0 - v) })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rng::Rng;
    fn soup(n: u32, size: f32) -> Vec<[Vec3; 3]> { (0..n).map(|i| { let r = Rng::from_seed(9, i); let c = r.get3(0) * 2.0 - 1.0; [0, 1, 2].map(|k| c + (r.get3(k + 1) - 0.5) * size) }).collect() }
    fn ray(i: u32) -> Ray { let r = Rng::from_seed(77, i); Ray { o: r.get3(0) * 4.0 - 2.0, d: crate::math::uniform_sphere(r.get2(1)), tmin: 0.0, tmax: f32::INFINITY, time: 0.0 } }
    fn closest(b: &Bvh, r: &Ray) -> Option<RawHit> { let mut h = None; intersect(b, r, |x| { h = Some(x); Reply::Keep }); h }
    #[test]
    fn finds_what_brute_force_finds() {
        for (n, size) in [(1, 1.0), (5, 0.8), (3000, 0.15)] {
            let t = soup(n, size); let b = Bvh::triangles(&t); let mut hits = 0;
            for i in 0..4000 {
                let r = ray(i); let mut best: Option<(f32, usize)> = None;
                for (k, t) in t.iter().enumerate() { if let Some(h) = tri(&r, f32::INFINITY, t[0], t[1], t[2]) && best.is_none_or(|b| h.0 < b.0) { best = Some((h.0, k)); } }
                let h = closest(&b, &r); assert_eq!(best.is_some(), h.is_some(), "ray {i}");
                if let (Some(a), Some(b)) = (best, h) { assert!((a.0 - b.t).abs() <= 2e-5 * a.0.max(1.0), "{a:?} {b:?}"); hits += 1; }
                // SAFETY: the plain path needs no CPU feature. It must agree with the wide one.
                let mut p = None; unsafe { one::<Plain>(&b, &r, |x| { p = Some(x); Reply::Keep }); } assert_eq!(p.is_some(), h.is_some());
            }
            assert!(n < 100 || hits > 100);
        }
    }
    #[test]
    fn closed_meshes_do_not_leak() {
        // Rays from inside a bumpy sphere, many of them aimed exactly at vertices and edge midpoints.
        let (nu, nv) = (64, 32); let p = |i: u32, j: u32| { let (a, b) = ((i % nu) as f32 / nu as f32 * std::f32::consts::TAU, j as f32 / nv as f32 * std::f32::consts::PI); let r = 1.0 + 0.05 * (5.0 * a).sin() * b.sin(); if j == 0 { Vec3::Z } else if j == nv { -Vec3::Z } else { Vec3::new(b.sin() * a.cos(), b.sin() * a.sin(), b.cos()) * r } };
        let mut t = vec![]; for j in 0..nv { for i in 0..nu { if j > 0 { t.push([p(i, j), p(i, j + 1), p(i + 1, j)]); } if j + 1 < nv { t.push([p(i + 1, j), p(i, j + 1), p(i + 1, j + 1)]); } } }
        for off in [Vec3::ZERO, Vec3::new(100.0, -37.0, 5.0)] {
            let t: Vec<_> = t.iter().map(|t| t.map(|v| v + off)).collect(); let b = Bvh::triangles(&t); let o = off + Vec3::new(0.1, 0.03, -0.2);
            for q in &t { for d in [q[0], q[1], q[2], (q[0] + q[1]) * 0.5, (q[1] + q[2]) * 0.5, (q[0] + q[1] + q[2]) / 3.0] { assert!(closest(&b, &Ray { o, d: (d - o).normalize(), tmin: 0.0, tmax: f32::INFINITY, time: 0.0 }).is_some()); } }
            for i in 0..100_000 { assert!(closest(&b, &Ray { o, ..ray(i) }).is_some(), "leak at {i}"); }
        }
    }
    #[test]
    fn instances_match_flattened() {
        let t = soup(300, 0.3); let b = Bvh::triangles(&t);
        let ms: Vec<Affine3A> = (0..40).map(|i| { let r = Rng::from_seed(5, i); Affine3A::from_scale_rotation_translation(Vec3::new(1.0, if i % 3 == 0 { -0.5 } else { 0.5 }, 0.7), glam::Quat::from_euler(glam::EulerRot::XYZ, r.get1(0) * 6.0, r.get1(1) * 6.0, 0.4), r.get3(2) * 6.0 - 3.0) }).collect();
        let boxes: Vec<Aabb> = ms.iter().map(|m| b.bounds.transform(m)).collect(); let top = Bvh::boxes(&boxes); let inv: Vec<Affine3A> = ms.iter().map(|m| m.inverse()).collect();
        let flat = Bvh::triangles(&ms.iter().flat_map(|m| t.iter().map(|t| t.map(|v| m.transform_point3(v)))).collect::<Vec<_>>());
        let mut n = 0;
        for i in 0..5000 { let r = ray(i); let mut h = None; intersect_all(&top, &|i| Some(Placed { bvh: &b, to_local: inv[i as usize], bend: None, balls: None }), &r, |i, x| { h = Some((i, x)); Reply::Keep }); let f = closest(&flat, &r); match (h, f) { (Some(a), Some(b)) => { n += 1; assert!((a.1.t - b.t).abs() < 1e-4, "{a:?} {b:?}"); } (None, None) => {} (a, b) => { let t = a.map(|a| a.1).or(b).unwrap(); assert!(t.u < 1e-4 || t.v < 1e-4 || t.u + t.v > 0.9999, "{a:?} {b:?}"); } } }
        assert!(n > 1000);
    }
    #[test]
    fn degenerate_input_is_fine() {
        assert!(closest(&Bvh::triangles(&[]), &ray(0)).is_none());
        let down = Ray { o: Vec3::new(0.2, 0.2, 1.0), d: -Vec3::Z, tmin: 0.0, tmax: 9.0, time: 0.0 };
        let same = vec![[Vec3::ZERO, Vec3::X, Vec3::Y]; 5000]; let b = Bvh::triangles(&same); let mut n = 0; intersect(&b, &down, |_| { n += 1; Reply::Ignore }); assert_eq!(n, 5000);
        let b = Bvh::triangles(&[[Vec3::splat(f32::NAN); 3], [Vec3::ZERO, Vec3::X, Vec3::Y]]); assert_eq!(closest(&b, &down).unwrap().prim, 1);
        // Thin far-spread slivers force a deep tree.
        let deep: Vec<_> = (0..20000).map(|i| { let x = (1.0f32 + i as f32 * 1e-3).powi(20); [Vec3::new(x, 0.0, 0.0), Vec3::new(x, 1.0, 0.0), Vec3::new(x, 0.0, 1.0)] }).collect(); let b = Bvh::triangles(&deep); assert!(closest(&b, &Ray { o: Vec3::new(0.0, 0.2, 0.2), d: Vec3::X, tmin: 0.0, tmax: f32::INFINITY, time: 0.0 }).is_some());
    }
    #[test]
    fn hair_width_is_right() {
        // Seen from the side, a straight strand of radius 0.1 covers 0.2 across.
        let k = |x: f32| Vec4::new(x, 0.0, 0.0, 0.1); let b = Bvh::curves(&[Segment([k(-1.0), k(0.0), k(1.0), k(2.0)])], false); let mut n = 0i32;
        for i in 0..1000 { let y = (i as f32 + 0.5) / 1000.0 - 0.5; if let Some(h) = closest(&b, &Ray { o: Vec3::new(0.3, y, 5.0), d: -Vec3::Z, tmin: 0.0, tmax: f32::INFINITY, time: 0.0 }) { n += 1; assert!((h.t - 5.0).abs() < 1e-4 && (h.u - 0.3).abs() < 1e-3 && (h.v.abs() - y.abs() * 10.0).abs() < 1e-3); } }
        assert!((n - 200i32).abs() <= 2, "{n}");
    }
}

//! Boxes in a tree that is cheap to build and cheaper to refit: the order is laid once along a space-filling curve, the boxes follow their contents.
use rayon::prelude::*;
use xen_core::glam::Vec3;

#[derive(Clone, Copy, Debug)]
pub struct Bounds { pub lo: Vec3, pub hi: Vec3 }
impl Bounds {
    pub const NONE: Self = Self { lo: Vec3::INFINITY, hi: Vec3::NEG_INFINITY };
    pub fn of(p: &[Vec3]) -> Self { p.iter().fold(Self::NONE, |b, p| b.with(*p)) }
    pub fn with(self, p: Vec3) -> Self { Self { lo: self.lo.min(p), hi: self.hi.max(p) } }
    pub fn join(self, o: Self) -> Self { Self { lo: self.lo.min(o.lo), hi: self.hi.max(o.hi) } }
    pub fn grow(self, d: f32) -> Self { Self { lo: self.lo - d, hi: self.hi + d } }
    pub fn meets(&self, o: &Self) -> bool { self.lo.cmple(o.hi).all() && o.lo.cmple(self.hi).all() }
}
/// A complete binary tree: node i has children 2i + 1 and 2i + 2; the last level's leaves hold LEAF items each.
#[derive(Clone, Debug, Default)]
pub struct Tree { order: Vec<u32>, nodes: Vec<Bounds>, first: usize, items: Vec<Bounds> }
const LEAF: usize = 4;
fn spread(v: u32) -> u64 { let mut x = v as u64 & 0x1f_ffff; x = (x | x << 32) & 0x1f_0000_0000_ffff; x = (x | x << 16) & 0x1f_0000_ff00_00ff; x = (x | x << 8) & 0x100f_00f0_0f00_f00f; x = (x | x << 4) & 0x10c3_0c30_c30c_30c3; (x | x << 2) & 0x1249_2492_4924_9249 }
/// The place of a point along the curve through the box.
pub fn morton(p: Vec3, b: &Bounds) -> u64 { let q = ((p - b.lo) / (b.hi - b.lo).max(Vec3::splat(1e-20)) * 2_097_151.0).clamp(Vec3::ZERO, Vec3::splat(2_097_151.0)); spread(q.x as u32) | spread(q.y as u32) << 1 | spread(q.z as u32) << 2 }
impl Tree {
    pub fn new(items: Vec<Bounds>) -> Self {
        let all = items.iter().fold(Bounds::NONE, |a, b| a.join(*b)); let mut k: Vec<(u64, u32)> = items.par_iter().enumerate().with_min_len(1024).map(|(i, b)| (morton((b.lo + b.hi) * 0.5, &all), i as u32)).collect(); k.par_sort_unstable();
        let leaves = items.len().div_ceil(LEAF).max(1).next_power_of_two(); let mut t = Self { order: k.into_iter().map(|k| k.1).collect(), nodes: vec![Bounds::NONE; leaves * 2 - 1], first: leaves - 1, items: vec![] }; t.refit(items); t
    }
    /// The same items at new places.
    pub fn refit(&mut self, items: Vec<Bounds>) {
        let (order, first) = (&self.order, self.first); self.nodes[first..].par_iter_mut().enumerate().with_min_len(256).for_each(|(i, n)| { *n = order.iter().skip(i * LEAF).take(LEAF).fold(Bounds::NONE, |a, k| a.join(items[*k as usize])); });
        for i in (0..first).rev() { self.nodes[i] = self.nodes[2 * i + 1].join(self.nodes[2 * i + 2]); } self.items = items;
    }
    pub fn is_empty(&self) -> bool { self.items.is_empty() }
    pub fn bounds(&self) -> Bounds { self.nodes.first().copied().unwrap_or(Bounds::NONE) }
    pub fn each(&self, b: &Bounds, mut f: impl FnMut(u32)) {
        if self.items.is_empty() { return; } let mut stack = [0u32; 64]; let mut n = 1;
        while n > 0 {
            n -= 1; let i = stack[n] as usize; if !self.nodes[i].meets(b) { continue; }
            if i >= self.first { let k = (i - self.first) * LEAF; for &x in self.order.iter().skip(k).take(LEAF) { if self.items[x as usize].meets(b) { f(x); } } } else { stack[n] = 2 * i as u32 + 2; stack[n + 1] = 2 * i as u32 + 1; n += 2; }
        }
    }
    /// The nearest item within `far` by `d`, which gives the squared distance to one; ties go to the lower number.
    pub fn nearest(&self, p: Vec3, far: f32, mut d: impl FnMut(u32) -> f32) -> Option<(u32, f32)> {
        if self.items.is_empty() { return None; } let gap = |b: &Bounds| (b.lo - p).max(p - b.hi).max(Vec3::ZERO).length_squared(); let mut best = (u32::MAX, far * far); let mut stack = [(0u32, 0.0f32); 64]; stack[0].1 = gap(&self.nodes[0]); let mut n = 1;
        while n > 0 {
            n -= 1; let (i, g) = stack[n]; if g > best.1 { continue; } let i = i as usize;
            if i >= self.first { let k = (i - self.first) * LEAF; for &x in self.order.iter().skip(k).take(LEAF) { if gap(&self.items[x as usize]) <= best.1 { let e = d(x); if e < best.1 || e == best.1 && x < best.0 { best = (x, e); } } } }
            else { let (a, b) = (2 * i as u32 + 1, 2 * i as u32 + 2); let (ga, gb) = (gap(&self.nodes[a as usize]), gap(&self.nodes[b as usize])); let (near, away) = if ga <= gb { ((a, ga), (b, gb)) } else { ((b, gb), (a, ga)) }; stack[n] = away; stack[n + 1] = near; n += 2; }
        }
        (best.0 != u32::MAX).then_some(best)
    }
}
/// Weights of the point of a triangle nearest to `p`.
pub fn nearest_on(p: Vec3, [a, b, c]: [Vec3; 3]) -> [f32; 3] {
    let (ab, ac, ap) = (b - a, c - a, p - a); let (d1, d2) = (ab.dot(ap), ac.dot(ap)); if d1 <= 0.0 && d2 <= 0.0 { return [1.0, 0.0, 0.0]; }
    let bp = p - b; let (d3, d4) = (ab.dot(bp), ac.dot(bp)); if d3 >= 0.0 && d4 <= d3 { return [0.0, 1.0, 0.0]; }
    let vc = d1 * d4 - d3 * d2; if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 { let v = d1 / (d1 - d3); return [1.0 - v, v, 0.0]; }
    let cp = p - c; let (d5, d6) = (ab.dot(cp), ac.dot(cp)); if d6 >= 0.0 && d5 <= d6 { return [0.0, 0.0, 1.0]; }
    let vb = d5 * d2 - d1 * d6; if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 { let w = d2 / (d2 - d6); return [1.0 - w, 0.0, w]; }
    let va = d3 * d6 - d5 * d4; if va <= 0.0 && d4 - d3 >= 0.0 && d5 - d6 >= 0.0 { let w = (d4 - d3) / ((d4 - d3) + (d5 - d6)); return [0.0, 1.0 - w, w]; }
    let s = va + vb + vc; if s == 0.0 { return [1.0, 0.0, 0.0]; } let (v, w) = (vb / s, vc / s); [1.0 - v - w, v, w]
}
/// How far along each of two segments their nearest points lie.
pub fn nearest_between(p1: Vec3, q1: Vec3, p2: Vec3, q2: Vec3) -> (f32, f32) {
    let (d1, d2, r) = (q1 - p1, q2 - p2, p1 - p2); let (a, e, f) = (d1.length_squared(), d2.length_squared(), d2.dot(r)); if a < 1e-20 && e < 1e-20 { return (0.0, 0.0); } if a < 1e-20 { return (0.0, (f / e).clamp(0.0, 1.0)); }
    let c = d1.dot(r); if e < 1e-20 { return ((-c / a).clamp(0.0, 1.0), 0.0); } let b = d1.dot(d2); let den = a * e - b * b; let s = if den > 1e-8 * a * e { ((b * f - c * e) / den).clamp(0.0, 1.0) } else { 0.5 };
    let t = (b * s + f) / e; if t < 0.0 { ((-c / a).clamp(0.0, 1.0), 0.0) } else if t > 1.0 { (((b - c) / a).clamp(0.0, 1.0), 1.0) } else { (s, t) }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_tree_finds_what_a_plain_search_finds() {
        let p = |i: u32| { let h = |k: u32| (i.wrapping_mul(2654435761).wrapping_add(k.wrapping_mul(40503)) ^ (i << 7)) as f32 / u32::MAX as f32; Vec3::new(h(1), h(977), h(7919)) * 10.0 }; let items: Vec<Bounds> = (0..3001).map(|i| Bounds::of(&[p(i)]).grow(0.05)).collect(); let t = Tree::new(items.clone());
        for k in 0..50 { let b = Bounds::of(&[p(k * 77 + 5000)]).grow(0.8); let mut got = vec![]; t.each(&b, |i| got.push(i)); got.sort_unstable(); let want: Vec<u32> = (0..3001).filter(|i| items[*i as usize].meets(&b)).collect(); assert_eq!(got, want);
            let q = p(k * 131 + 9000); let n = t.nearest(q, 100.0, |i| p(i).distance_squared(q)).unwrap(); let w = (0..3001).map(|i| p(i).distance_squared(q)).fold(f32::INFINITY, f32::min); assert_eq!(n.1, w); }
        assert!(Tree::new(vec![]).nearest(Vec3::ZERO, 9.0, |_| 0.0).is_none());
    }
    #[test]
    fn nearest_points_are_nearest() {
        let t = [Vec3::ZERO, Vec3::X * 2.0, Vec3::Y * 2.0]; for (p, want) in [(Vec3::new(0.5, 0.5, 3.0), Vec3::new(0.5, 0.5, 0.0)), (Vec3::new(-1.0, -1.0, 1.0), Vec3::ZERO), (Vec3::new(2.0, 2.0, 0.0), Vec3::new(1.0, 1.0, 0.0)), (Vec3::new(1.0, -5.0, 0.0), Vec3::X)] { let w = nearest_on(p, t); let q = t[0] * w[0] + t[1] * w[1] + t[2] * w[2]; assert!((q - want).length() < 1e-6, "{p}: {q}"); }
        let (s, t) = nearest_between(Vec3::ZERO, Vec3::X, Vec3::new(0.25, -1.0, 1.0), Vec3::new(0.25, 1.0, 1.0)); assert!((s - 0.25).abs() < 1e-6 && (t - 0.5).abs() < 1e-6);
    }
}

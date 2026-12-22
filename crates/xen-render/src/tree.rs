//! Choosing one light among many: a tree over lamps and glowing triangles whose nodes are weighed by power, distance and
//! direction (Conty Estevez and Kulla 2018). Suns and the background stand beside the tree.
use crate::{bvh::Aabb, math::*};
use glam::Vec3;
use std::f32::consts::PI;

#[derive(Clone, Copy, Debug)]
pub struct Emitter { pub bounds: Aabb, /// Main direction of the light; `spread` is the half angle the directions cover, `falloff` how far beyond them light still goes.
    pub axis: Vec3, pub spread: f32, pub falloff: f32, pub power: f32 }
/// Light from infinitely far: irradiance and the direction towards it (None: from everywhere).
#[derive(Clone, Copy, Debug)]
pub struct Distant { pub irradiance: f32, pub dir: Option<Vec3>, pub angle: f32 }
#[derive(Clone, Copy, Debug)]
pub struct Node { pub e: Emitter, /// Of `e.spread`.
    pub cos: f32, pub sin: f32, /// Left child (right is the next one), or the emitter with the top bit.
    pub kid: u32, pub parent: u32 }
pub struct LightTree { pub nodes: Vec<Node>, /// Node of each emitter.
    pub leaf_of: Vec<u32>, pub distant: Vec<Distant> }
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pick { Local(usize), Distant(usize) }

fn join(a: Emitter, b: Emitter) -> Emitter {
    let bounds = a.bounds.join(b.bounds); let power = a.power + b.power; let (a, b) = if a.spread >= b.spread { (a, b) } else { (b, a) };
    let d = angle(a.axis, b.axis); let falloff = a.falloff.max(b.falloff);
    if (d + b.spread).min(PI) <= a.spread { return Emitter { bounds, power, falloff, ..a }; }
    let spread = (a.spread + d + b.spread) * 0.5; if spread >= PI { return Emitter { bounds, power, falloff, axis: a.axis, spread: PI }; }
    let side = (b.axis - a.axis * a.axis.dot(b.axis)).normalize_or(ortho(a.axis).0); let t = spread - a.spread; Emitter { bounds, power, falloff, axis: (a.axis * t.cos() + side * t.sin()).normalize(), spread }
}
fn cone_cost(e: &Emitter) -> f32 { let (o, w) = (e.spread, (e.spread + e.falloff).min(PI)); std::f32::consts::TAU * (1.0 - o.cos()) + std::f32::consts::FRAC_PI_2 * (2.0 * w * o.sin() - (o - 2.0 * w).cos() - 2.0 * o * o.sin() + o.cos()) }

impl LightTree {
    pub fn new(emitters: &[Emitter], distant: Vec<Distant>) -> Self {
        let mut s = Self { nodes: vec![], leaf_of: vec![u32::MAX; emitters.len()], distant }; let mut ids: Vec<u32> = (0..emitters.len() as u32).filter(|&i| emitters[i as usize].power > 0.0).collect();
        if !ids.is_empty() { s.nodes.push(Self::node(emitters[0], u32::MAX)); s.build(0, &mut ids, emitters); } s
    }
    fn node(e: Emitter, parent: u32) -> Node { Node { cos: e.spread.cos(), sin: e.spread.sin(), e, kid: 0, parent } }
    fn build(&mut self, at: usize, ids: &mut [u32], em: &[Emitter]) -> Emitter {
        let parent = self.nodes[at].parent;
        if ids.len() == 1 { let e = em[ids[0] as usize]; self.nodes[at] = Node { kid: 1 << 31 | ids[0], ..Self::node(e, parent) }; self.leaf_of[ids[0] as usize] = at as u32; return e; }
        let c = |i: u32| em[i as usize].bounds.center(); let mut cb = Aabb::EMPTY; for &i in ids.iter() { cb.grow(c(i)); } let ext = cb.hi - cb.lo; let n = ids.len(); const B: usize = 12;
        let mut best = (f32::INFINITY, 0, 0); let bin = |i: u32, a: usize| (((c(i)[a] - cb.lo[a]) / ext[a] * B as f32) as usize).min(B - 1);
        for a in 0..3 {
            if ext[a] <= 0.0 { continue; } let mut b: [Option<Emitter>; B] = [None; B]; for &i in ids.iter() { let x = &mut b[bin(i, a)]; *x = Some(x.map_or(em[i as usize], |x| join(x, em[i as usize]))); }
            let cost = |e: &Emitter| e.power * (e.bounds.area() + 1e-12) * cone_cost(e); let sweep = |it: &mut dyn Iterator<Item = usize>| { let mut acc: Option<Emitter> = None; let mut o = [None; B]; for i in it { if let Some(e) = b[i] { acc = Some(acc.map_or(e, |x| join(x, e))); } o[i] = acc.as_ref().map(cost); } o };
            let (l, r) = (sweep(&mut (0..B)), sweep(&mut (0..B).rev())); let long = ext.max_element() / ext[a];
            for i in 1..B { if let (Some(x), Some(y)) = (l[i - 1], r[i]) { let k = (x + y) * long; if k < best.0 { best = (k, a, i); } } }
        }
        let mid = if best.0.is_finite() { let mut k = 0; for j in 0..n { if bin(ids[j], best.1) < best.2 { ids.swap(j, k); k += 1; } } k } else { n / 2 }; let mid = if mid == 0 || mid == n { n / 2 } else { mid };
        let kid = self.nodes.len(); self.nodes.push(Self::node(em[0], at as u32)); self.nodes.push(Self::node(em[0], at as u32)); let (l, r) = ids.split_at_mut(mid);
        let e = join(self.build(kid, l, em), self.build(kid + 1, r, em)); self.nodes[at] = Node { kid: kid as u32, ..Self::node(e, parent) }; e
    }
    /// An upper estimate of the light a node throws on the point. Zero only when none can arrive.
    fn weight(&self, i: usize, p: Vec3, n: Vec3, through: bool) -> f32 {
        let q = &self.nodes[i]; let b = &q.e.bounds; let c = b.center(); let half = (b.hi - b.lo) * 0.5; let to = c - p; let r2 = half.length_squared(); let d2 = to.length_squared();
        if !through && n.dot(to) + n.abs().dot(half) <= 0.0 { return 0.0; }
        let (w, _) = safe_normalize_len(to); let (cu, su) = if d2 <= r2 { (-1.0, 0.0) } else { let s2 = r2 / d2; (safe_sqrt(1.0 - s2), s2.sqrt()) };
        let ci = if through { n.dot(w).abs() } else { n.dot(w) }; let inc = if ci >= cu { 1.0 } else { (ci * cu + safe_sqrt(1.0 - ci * ci) * su).max(0.0) };
        let ct = q.e.axis.dot(-w).clamp(-1.0, 1.0); let a = if ct >= cu { 1.0 } else { ct * cu + safe_sqrt(1.0 - ct * ct) * su };
        let out = if ct >= cu || a >= q.cos { 1.0 } else { let k = a * q.cos + safe_sqrt(1.0 - a * a) * q.sin; if q.e.spread + q.e.falloff < PI && a <= (q.e.spread + q.e.falloff).cos() { return 0.0; } k.max(0.0) };
        // Never quite zero at grazing angles: the bound is what matters there.
        q.e.power * (inc + 1e-3) * (out + 1e-3) / d2.max(r2 * 0.25).max(1e-20)
    }
    fn far_weight(&self, d: &Distant, n: Vec3, through: bool) -> f32 { d.irradiance * match d.dir { None => 1.0, Some(v) => { let c = if through { n.dot(v).abs() } else { n.dot(v) }; let c = c.clamp(-1.0, 1.0).acos() - d.angle; if c >= std::f32::consts::FRAC_PI_2 { 0.0 } else { c.max(0.0).cos() + 1e-3 } } } }
    fn local_total(&self, p: Vec3, n: Vec3, through: bool) -> f32 { if self.nodes.is_empty() { 0.0 } else { self.weight(0, p, n, through) } }
    /// One light and the chance of getting it.
    pub fn pick(&self, p: Vec3, n: Vec3, through: bool, mut u: f32) -> Option<(Pick, f32)> {
        let local = self.local_total(p, n, through); let total = local + self.distant.iter().map(|d| self.far_weight(d, n, through)).sum::<f32>(); if !(total > 0.0 && total.is_finite()) { return None; }
        let mut pdf = 1.0; let mut x = u * total;
        if x >= local || local == 0.0 {
            x -= local; let mut last = None;
            for (i, d) in self.distant.iter().enumerate() { let w = self.far_weight(d, n, through); if w <= 0.0 { continue; } last = Some((Pick::Distant(i), w / total)); if x < w { break; } x -= w; } return last;
        }
        pdf *= local / total; u = (x / local).min(0.999_999_9); let mut i = 0;
        loop {
            let q = &self.nodes[i]; if q.kid >> 31 == 1 { return Some((Pick::Local((q.kid & 0x7fff_ffff) as usize), pdf)); }
            let k = q.kid as usize; let (a, b) = (self.weight(k, p, n, through), self.weight(k + 1, p, n, through)); if a + b <= 0.0 { return None; } let l = a / (a + b);
            if u < l { i = k; pdf *= l; u /= l; } else { i = k + 1; pdf *= 1.0 - l; u = (u - l) / (1.0 - l); } u = u.min(0.999_999_9);
        }
    }
    /// The chance that `pick` gives this light.
    pub fn chance(&self, p: Vec3, n: Vec3, through: bool, what: Pick) -> f32 {
        let local = self.local_total(p, n, through); let total = local + self.distant.iter().map(|d| self.far_weight(d, n, through)).sum::<f32>(); if !(total > 0.0 && total.is_finite()) { return 0.0; }
        match what {
            Pick::Distant(i) => self.far_weight(&self.distant[i], n, through) / total,
            Pick::Local(e) => {
                let mut i = self.leaf_of[e]; if i == u32::MAX { return 0.0; } let mut pdf = local / total;
                while i != 0 { let up = self.nodes[i as usize].parent; let k = self.nodes[up as usize].kid; let w = self.weight(i as usize, p, n, through); let o = self.weight((if i == k { k + 1 } else { k }) as usize, p, n, through); if w <= 0.0 { return 0.0; } pdf *= w / (w + o); i = up; } pdf
            }
        }
    }
    pub fn is_empty(&self) -> bool { self.nodes.is_empty() && self.distant.is_empty() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rng::Rng;
    #[test]
    fn chances_match_picks_and_add_up() {
        let em: Vec<Emitter> = (0..50).map(|i| { let r = Rng::from_seed(4, i); let c = r.get3(0) * 4.0 - 2.0; Emitter { bounds: Aabb { lo: c - 0.05, hi: c + 0.05 }, axis: uniform_sphere(r.get2(1)), spread: 0.0, falloff: std::f32::consts::FRAC_PI_2, power: r.get1(2) + if i == 7 { 0.0 } else { 0.01 } } }).collect();
        let t = LightTree::new(&em, vec![Distant { irradiance: 0.4, dir: Some(Vec3::Z), angle: 0.0 }, Distant { irradiance: 0.1, dir: None, angle: 0.0 }]);
        for i in 0..20 {
            let r = Rng::from_seed(5, i); let (p, n) = (r.get3(0) * 6.0 - 3.0, uniform_sphere(r.get2(1))); let through = i % 3 == 0; let mut sum = 0.0;
            for e in 0..50 { let c = t.chance(p, n, through, Pick::Local(e)); sum += c; let to = em[e].bounds.center() - p; if c == 0.0 { assert!((!through && n.dot(to) < 0.1) || em[e].axis.dot(-to) < 0.1 || sum == 0.0, "light {e} is wrongly out of reach"); } } sum += t.chance(p, n, through, Pick::Distant(0)) + t.chance(p, n, through, Pick::Distant(1));
            // A subtree may turn out empty on the way down: then nothing is picked, and the rest adds up to less.
            let mut none = 0; for k in 0..4000 { match t.pick(p, n, through, (k as f32 + 0.5) / 4000.0) { Some((w, c)) => { let q = t.chance(p, n, through, w); assert!((q / c - 1.0).abs() < 1e-3, "{q} {c}"); } None => none += 1 } }
            assert!((sum + none as f32 / 4000.0 - 1.0).abs() < 0.01, "{sum} {none}");
        }
    }
}

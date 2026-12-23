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

/// Upper and lower estimate.
type Span = (f32, f32);
/// Chance of `a` against `b`: the mean of what the upper and what the lower estimates say, as Cycles does (Apache-2.0).
fn share(a: Span, b: Span) -> Option<f32> {
    let (hi, lo) = (a.0 + b.0, a.1 + b.1); if !(hi > 0.0 && hi.is_finite()) { return None; }
    Some(0.5 * (a.0 / hi + if lo > 0.0 { a.1 / lo } else { 0.5 * ((a.0 > 0.0) as u8 + (b.0 == 0.0) as u8) as f32 }))
}
/// The same for one of many with a known sum.
fn portion(a: Span, sum: Span) -> f32 { if sum.0 <= 0.0 { return 0.0; } let hi = a.0 / sum.0; 0.5 * (hi + if sum.1 > 0.0 { a.1 / sum.1 } else { hi }) }
fn join(a: Emitter, b: Emitter) -> Emitter {
    let bounds = a.bounds.join(b.bounds); let power = a.power + b.power; let (a, b) = if a.spread >= b.spread { (a, b) } else { (b, a) };
    let d = angle(a.axis, b.axis); let falloff = a.falloff.max(b.falloff);
    if (d + b.spread).min(PI) <= a.spread { return Emitter { bounds, power, falloff, ..a }; }
    let spread = (a.spread + d + b.spread) * 0.5; if spread >= PI { return Emitter { bounds, power, falloff, axis: a.axis, spread: PI }; }
    let side = (b.axis - a.axis * a.axis.dot(b.axis)).normalize_or(ortho(a.axis).0); let t = spread - a.spread; Emitter { bounds, power, falloff, axis: (a.axis * t.cos() + side * t.sin()).normalize(), spread }
}
fn cone_cost(e: &Emitter) -> f32 { let (o, w) = (e.spread, (e.spread + e.falloff).min(PI)); std::f32::consts::TAU * (1.0 - o.cos()) + std::f32::consts::FRAC_PI_2 * (2.0 * w * o.sin() - (o - 2.0 * w).cos() - 2.0 * o * o.sin() + o.cos()) }

/// Mean of the cosine over the visible part of a ball whose centre is at cosine `c`, seen under a half angle of sine `s`.
fn rise(c: f32, s: f32) -> f32 { if c >= s { c } else if c <= -s { 0.0 } else { (c + s) * (c + s) / (4.0 * s) } }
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
    /// Upper and lower estimates of the light a node throws on the point. The upper one is zero only when none can arrive.
    fn weight(&self, i: usize, p: Vec3, n: Vec3, through: bool) -> Span {
        let q = &self.nodes[i]; let b = &q.e.bounds; let c = b.center(); let half = (b.hi - b.lo) * 0.5; let to = c - p; let r2 = half.length_squared(); let d2 = to.length_squared();
        if !through && n.dot(to) + n.abs().dot(half) <= 0.0 { return (0.0, 0.0); }
        let (w, _) = safe_normalize_len(to); let (cu, su) = if d2 <= r2 { (-1.0, 0.0) } else { let s2 = r2 / d2; (safe_sqrt(1.0 - s2), s2.sqrt()) };
        // The root is only weighed against the sky and suns, as Cycles does: clamped light shows that share. Between lamps closer estimates give less noise.
        let root = i == 0; let sr = if cu < 0.0 { 1.0 } else { su };
        // Without a normal (inside a volume) light counts from every side.
        let bare = n == Vec3::ZERO; let ci = if bare { 1.0 } else if through { n.dot(w).abs() } else { n.dot(w) }; let si = safe_sqrt(1.0 - ci * ci); let inc = if bare { 1.0 } else if root { if ci >= cu { 1.0 } else { (ci * cu + si * su).max(0.0) } } else { rise(ci, sr) };
        let ct = q.e.axis.dot(-w).clamp(-1.0, 1.0); let st = safe_sqrt(1.0 - ct * ct); let a = if ct >= cu { 1.0 } else { ct * cu + st * su }; let edge = q.e.spread + q.e.falloff;
        let out = if ct >= cu || a >= q.cos { 1.0 } else { let k = a * q.cos + safe_sqrt(1.0 - a * a) * q.sin; if edge < PI && a <= edge.cos() { return (0.0, 0.0); } k.max(0.0) }; let out = if root || out == 0.0 || q.e.falloff < std::f32::consts::FRAC_PI_2 - 1e-4 { out } else if ct >= q.cos { 1.0 } else { let m = rise(ct, sr).min(1.0); (m * q.cos + safe_sqrt(1.0 - m * m) * q.sin).min(out) };
        let low = ct * cu - st * su; let low = if q.e.falloff < q.e.spread || ct < 0.0 || cu < 0.0 || low < (q.e.falloff - q.e.spread).cos() { 0.0 } else { (low * q.cos - safe_sqrt(1.0 - low * low) * q.sin).max(0.0) * if bare { 1.0 } else { (ci * cu - si * su).max(0.0) } };
        // Never quite zero at grazing angles: the bound is what matters there.
        let k = q.e.power / d2.max(r2 * 0.25).max(1e-20); (k * (inc + 1e-3) * (out + 1e-3), k * low)
    }
    fn far_weight(&self, d: &Distant, n: Vec3, through: bool) -> Span {
        let Some(v) = d.dir else { return (d.irradiance, 0.0) }; if n == Vec3::ZERO { return (d.irradiance, d.irradiance); } let c = if through { n.dot(v).abs() } else { n.dot(v) }; let t = c.clamp(-1.0, 1.0).acos(); let c = t - d.angle; if c >= std::f32::consts::FRAC_PI_2 { return (0.0, 0.0); }
        (d.irradiance * (c.max(0.0).cos() + 1e-3), d.irradiance * (t + d.angle).min(PI).cos().max(0.0))
    }
    /// The near lights together, the distant ones together, and the chance of the near ones. None when no light can arrive.
    fn split(&self, p: Vec3, n: Vec3, through: bool) -> Option<(Span, f32)> {
        let near = if self.nodes.is_empty() { (0.0, 0.0) } else { self.weight(0, p, n, through) }; let far = self.distant.iter().map(|d| self.far_weight(d, n, through)).fold((0.0, 0.0), |a, b| (a.0 + b.0, a.1 + b.1)); Some((far, share(near, far)?))
    }
    /// Between two children the upper estimate alone gives less noise than the mean.
    fn left(&self, k: usize, p: Vec3, n: Vec3, through: bool) -> Option<f32> { let (a, b) = (self.weight(k, p, n, through).0, self.weight(k + 1, p, n, through).0); (a + b > 0.0).then(|| a / (a + b)) }
    /// One light and the chance of getting it.
    pub fn pick(&self, p: Vec3, n: Vec3, through: bool, u: f32) -> Option<(Pick, f32)> {
        let (far, near) = self.split(p, n, through)?;
        if u >= near {
            let mut x = (u - near) / (1.0 - near); let mut last = None;
            for (i, d) in self.distant.iter().enumerate() { let w = portion(self.far_weight(d, n, through), far); if w <= 0.0 { continue; } last = Some((Pick::Distant(i), w * (1.0 - near))); if x < w { break; } x -= w; } return last;
        }
        let mut pdf = near; let mut u = (u / near).min(0.999_999_9); let mut i = 0;
        loop {
            let q = &self.nodes[i]; if q.kid >> 31 == 1 { return Some((Pick::Local((q.kid & 0x7fff_ffff) as usize), pdf)); }
            let k = q.kid as usize; let l = self.left(k, p, n, through)?;
            if u < l { i = k; pdf *= l; u /= l; } else { i = k + 1; pdf *= 1.0 - l; u = (u - l) / (1.0 - l); } u = u.min(0.999_999_9);
        }
    }
    /// A light that matters for a stretch, and its chance, of a ray in a volume (Conty Estevez and Kulla, eq. 4): power times the angle the stretch covers, over the distance.
    pub fn pick_along(&self, o: Vec3, d: Vec3, a: f32, b: f32, mut u: f32) -> Option<(Pick, f32)> {
        let weight = |i: usize| { let q = &self.nodes[i]; let c = q.e.bounds.center(); let near = (c - o).dot(d); let h = (c - o - d * near).length(); let w = (b - near).atan2(h) - (a - near).atan2(h); let r = (q.e.bounds.hi - q.e.bounds.lo).length() * 0.25; q.e.power * w.max(1e-6) / h.max(r).max(1e-10) };
        let near = if self.nodes.is_empty() { 0.0 } else { weight(0) }; let len = if b.is_finite() { b - a } else { 1.0 }; let far: f32 = self.distant.iter().map(|d| d.irradiance * len).sum(); let all = near + far; if !(all > 0.0 && all.is_finite()) { return None; }
        let mut x = u * all; if x >= near { x -= near; for (i, d) in self.distant.iter().enumerate() { x -= d.irradiance * len; if x <= 0.0 { return Some((Pick::Distant(i), d.irradiance * len / all)); } } let l = self.distant.last()?; return Some((Pick::Distant(self.distant.len() - 1), l.irradiance * len / all)); }
        u = x / near; let mut i = 0; let mut pdf = near / all; loop { let q = &self.nodes[i]; if q.kid >> 31 == 1 { return Some((Pick::Local((q.kid & 0x7fff_ffff) as usize), pdf)); } let k = q.kid as usize; let (x, y) = (weight(k), weight(k + 1)); let l = if x + y > 0.0 { x / (x + y) } else { 0.5 }; if u < l { i = k; u /= l; pdf *= l; } else { i = k + 1; u = (u - l) / (1.0 - l).max(1e-20); pdf *= 1.0 - l; } }
    }
    /// The chance that `pick` gives this light.
    pub fn chance(&self, p: Vec3, n: Vec3, through: bool, what: Pick) -> f32 {
        let Some((far, near)) = self.split(p, n, through) else { return 0.0 };
        match what {
            Pick::Distant(i) => portion(self.far_weight(&self.distant[i], n, through), far) * (1.0 - near),
            Pick::Local(e) => {
                let mut i = self.leaf_of[e]; if i == u32::MAX { return 0.0; } let mut pdf = near;
                while i != 0 { let up = self.nodes[i as usize].parent; let k = self.nodes[up as usize].kid; let Some(l) = self.left(k as usize, p, n, through) else { return 0.0 }; pdf *= if i == k { l } else { 1.0 - l }; i = up; } pdf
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

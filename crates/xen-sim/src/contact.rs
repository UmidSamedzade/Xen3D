//! Contacts of points, edges and triangles with moving surfaces and with each other. They look ahead over one step, so nothing passes through in between.
//! Solved on speeds in rounds in which all contacts act at once (each on its share of a point's mass), so the order of threads does not matter.
use crate::tree::{nearest_between, nearest_on, Bounds, Tree};
use rayon::prelude::*;
use std::sync::Arc;
use xen_core::glam::Vec3;

const CHUNK: usize = 1024;
/// What each triangle speaks for: bit k its corner k, bit 3 + k the edge from corner k to the next.
fn owners(tris: &[[u32; 3]], n: usize) -> Vec<u8> {
    let mut seen = vec![false; n]; let mut e: Vec<(u32, u32, u32)> = tris.par_iter().enumerate().flat_map_iter(|(i, t)| (0..3).map(move |k| { let (a, b) = (t[k], t[(k + 1) % 3]); (a.min(b), a.max(b), i as u32 * 3 + k as u32) })).collect(); e.par_sort_unstable();
    let mut o = vec![0u8; tris.len()]; for (i, t) in tris.iter().enumerate() { for k in 0..3 { if !std::mem::replace(&mut seen[t[k] as usize], true) { o[i] |= 1 << k; } } } for (i, x) in e.iter().enumerate() { if i == 0 || (e[i - 1].0, e[i - 1].1) != (x.0, x.1) { o[x.2 as usize / 3] |= 8 << (x.2 % 3); } } o
}
#[derive(Debug)]
struct Shell { tris: Vec<[u32; 3]>, owns: Vec<u8>, closed: bool }
/// A surface on its way from `a` to `b` over one frame, looked at between `t0` and `t1` of it.
#[derive(Clone, Debug)]
pub struct Surface { shell: Arc<Shell>, a: Arc<Vec<Vec3>>, b: Arc<Vec<Vec3>>, normals: Arc<Vec<Vec3>>, tree: Arc<Tree>, pub t0: f32, pub t1: f32, /// Distance kept outside, and how deep inside points are still brought out.
    pub outer: f32, pub inner: f32, pub friction: f32, pub damping: f32, /// Only the side the faces look to.
    pub one_sided: bool }
fn normals(p: &[Vec3], t: &[[u32; 3]]) -> Vec<Vec3> { let mut o = vec![Vec3::ZERO; p.len()]; for t in t { let [a, b, c] = t.map(|v| p[v as usize]); let n = (b - a).cross(c - a); for v in t { o[*v as usize] += n; } } for n in &mut o { *n = n.normalize_or_zero(); } o }
fn boxes(t: &[[u32; 3]], a: &[Vec3], b: &[Vec3]) -> Vec<Bounds> { t.par_iter().with_min_len(1024).map(|t| t.iter().fold(Bounds::NONE, |x, v| x.with(a[*v as usize]).with(b[*v as usize]))).collect() }
impl Surface {
    pub fn new(tris: Vec<[u32; 3]>, at: Vec<Vec3>) -> Self {
        let mut e: Vec<(u32, u32)> = tris.iter().flat_map(|t| (0..3).map(|k| (t[k], t[(k + 1) % 3]))).collect(); let mut r: Vec<(u32, u32)> = e.iter().map(|e| (e.1, e.0)).collect(); e.par_sort_unstable(); r.par_sort_unstable();
        let volume: f64 = tris.iter().map(|t| { let [a, b, c] = t.map(|v| at[v as usize].as_dvec3()); a.dot(b.cross(c)) }).sum(); let closed = !tris.is_empty() && e == r && volume > 0.0; let owns = owners(&tris, at.len());
        let tree = Arc::new(Tree::new(boxes(&tris, &at, &at))); let normals = Arc::new(normals(&at, &tris)); let a = Arc::new(at); Self { shell: Arc::new(Shell { tris, owns, closed }), b: a.clone(), a, normals, tree, t0: 0.0, t1: 1.0, outer: 0.02, inner: 0.2, friction: 5.0, damping: 0.1, one_sided: false }
    }
    /// The next frame: from where it was to `to`. False: the points do not fit, so it has to be made anew.
    pub fn advance(&mut self, to: Vec<Vec3>) -> bool {
        if to.len() != self.a.len() { return false; } let still = *self.b == to; if still && Arc::ptr_eq(&self.a, &self.b) { return true; } self.a = self.b.clone(); if !still { self.b = Arc::new(to); }
        let mut t = (*self.tree).clone(); t.refit(boxes(&self.shell.tris, &self.a, &self.b)); self.tree = Arc::new(t); self.normals = Arc::new(normals(&self.a, &self.shell.tris)); true
    }
    pub fn over(&self, t0: f32, t1: f32) -> Self { Self { t0, t1, ..self.clone() } }
    pub fn place(&self, v: u32, t: f32) -> Vec3 { let v = v as usize; self.a[v].lerp(self.b[v], t) }
    fn corners(&self, t: u32, at: f32) -> [Vec3; 3] { self.shell.tris[t as usize].map(|v| self.place(v, at)) }
    pub fn closed(&self) -> bool { self.shell.closed }
    pub fn bounds(&self) -> Bounds { self.tree.bounds() }
    pub fn triangles(&self) -> usize { self.shell.tris.len() }
    /// The first triangle a point meets on a straight way, itself seen as moving: when (0 .. 1), its unit normal towards where the point came from, its speed over the way, and its number.
    pub fn strike(&self, from: Vec3, to: Vec3, radius: f32) -> Option<(f32, Vec3, Vec3, u32)> {
        let mut best: Option<(f32, Vec3, Vec3, u32)> = None; self.tree.each(&Bounds::of(&[from, to]).grow(radius), |t| {
            let (p, q) = (self.corners(t, self.t0), self.corners(t, self.t1)); let n0 = (p[1] - p[0]).cross(p[2] - p[0]).normalize_or_zero(); if n0 == Vec3::ZERO { return; } let n1 = (q[1] - q[0]).cross(q[2] - q[0]).normalize_or(n0); let (d0, d1) = ((from - p[0]).dot(n0), (to - q[0]).dot(n1));
            let side = if d0 >= 0.0 { 1.0 } else { -1.0 }; let (g0, g1) = (d0 * side - radius, d1 * side - radius); if g1 >= 0.0 || g0 <= g1 { return; } let s = if g0 <= 0.0 { 0.0 } else { g0 / (g0 - g1) }; let x = from.lerp(to, s); let c = [0, 1, 2].map(|k| p[k].lerp(q[k], s)); let w = nearest_on(x, c); let on = c[0] * w[0] + c[1] * w[1] + c[2] * w[2];
            if (x - on).length() > radius * 1.01 + 1e-5 { return; } if best.is_none_or(|b| s < b.0 || s == b.0 && t < b.3) { let v = (0..3).map(|k| (q[k] - p[k]) * w[k]).sum(); best = Some((s, n0.lerp(n1, s).normalize_or(n0) * side, v, t)); }
        }); best
    }
    /// The nearest place within `far`: the place, whether `p` is inside a closed surface, and the triangle.
    /// How fast a triangle's middle moves when the step takes `dt`.
    pub fn speed(&self, tri: u32, dt: f32) -> Vec3 { let (a, b) = (self.corners(tri, 0.0), self.corners(tri, 1.0)); (b[0] + b[1] + b[2] - a[0] - a[1] - a[2]) / (3.0 * dt.max(1e-9)) }
    /// The nearest point of it, at the end of the step.
    pub fn near(&self, p: Vec3) -> Option<Vec3> { self.nearest(p, self.t1, f32::INFINITY).map(|x| x.0) }
    pub fn nearest(&self, p: Vec3, t: f32, far: f32) -> Option<(Vec3, bool, u32)> {
        let on = |k: u32| { let c = self.corners(k, t); let w = nearest_on(p, c); c[0] * w[0] + c[1] * w[1] + c[2] * w[2] }; let (k, d) = self.tree.nearest(p, far, |k| on(k).distance_squared(p))?; let q = on(k); if !self.shell.closed { return Some((q, false, k)); }
        // At an edge or corner all triangles there have a say.
        let e = d.sqrt() * 1e-3 + 1e-6; let mut s = 0.0; self.tree.each(&Bounds::of(&[q]).grow(e), |k| { let c = self.corners(k, t); let w = nearest_on(p, c); let r = c[0] * w[0] + c[1] * w[1] + c[2] * w[2]; if r.distance(q) <= e { s += (c[1] - c[0]).cross(c[2] - c[0]).normalize_or_zero().dot(p - q); } }); Some((q, s < 0.0, k))
    }
}

pub struct Rules<'a> { pub own: Option<(f32, f32)>, pub own_skip: &'a [bool], pub skip: &'a [bool], pub gap: f32, pub friction: f32, pub rounds: u32, pub most: f32 }
/// Weights are against each other: what is on one side counts plus, on the other minus. `gap` is how much of the distance is left.
#[derive(Clone, Copy, Debug, Default)]
struct Pair { v: [u32; 4], w: [f32; 4], n: Vec3, gap: f32, by: Vec3, rub: f32, /// The contact of one point with a surface.
    lone: bool }
#[derive(Clone, Debug, Default)]
pub struct Contacts { owns: Vec<u8>, tree: Tree, rest: Vec<Vec3>, apart: f32 }
impl Contacts {
    pub fn new(tris: &[[u32; 3]], n: usize, rest: &[Vec3], own: Option<f32>) -> Self { Self { owns: owners(tris, n), tree: if own.is_some() { Tree::new(boxes(tris, rest, rest)) } else { Tree::default() }, rest: rest.to_vec(), apart: own.unwrap_or(0.0) } }
    /// Changes the speeds `v` so that over `h` nothing comes nearer than it may. `press`: what held points already push with. Gives the normals of the points that rest on something.
    pub fn solve(&mut self, h: f32, pos: &[Vec3], v: &mut [Vec3], inv: &[f32], tris: &[[u32; 3]], solid: &[Surface], press: &[f32], rule: Rules) -> Vec<Vec3> {
        let n = pos.len(); let end: Vec<Vec3> = pos.par_iter().zip(&*v).with_min_len(CHUNK).map(|(p, v)| *p + *v * h).collect(); let mut pairs: Vec<Pair> = vec![]; let skipped = |i: u32| rule.skip.get(i as usize).copied().unwrap_or(false);
        let sweep = |t: &[u32; 3]| t.iter().fold(Bounds::NONE, |b, i| b.with(pos[*i as usize]).with(end[*i as usize]));
        for s in solid {
            let d = rule.gap + s.outer; if s.tree.is_empty() { continue; } let all = s.bounds().grow(d.max(s.inner)); let rub = rule.friction * s.friction; let speed = |t: u32, w: [f32; 3]| { let t = s.shell.tris[t as usize]; (0..3).map(|k| (s.place(t[k], s.t1) - s.place(t[k], s.t0)) * w[k]).sum::<Vec3>() / h };
            let found: Vec<Vec<Pair>> = (0..n.div_ceil(CHUNK)).into_par_iter().map(|c| { let mut o = vec![]; let mut near: Vec<(f32, Vec3, Vec3)> = vec![]; for i in c * CHUNK..(c * CHUNK + CHUNK).min(n) {
                if inv[i] == 0.0 || skipped(i as u32) { continue; } let b = Bounds::of(&[pos[i], end[i]]); if !all.meets(&b) { continue; } let p = pos[i]; let one = |n, gap, by| Pair { v: [i as u32; 4], w: [1.0, 0.0, 0.0, 0.0], n, gap, by, rub, lone: true };
                if s.shell.closed || s.one_sided { let far = s.inner.max(d); if let Some((q, inside, t)) = s.nearest(p, s.t0, far) {
                    let under = if s.shell.closed { inside } else { let c = s.corners(t, s.t0); (c[1] - c[0]).cross(c[2] - c[0]).dot(p - q) < 0.0 };
                    if under { let l = p.distance(q); let c = s.corners(t, s.t0); let w = nearest_on(p, c); let out = (q - p).try_normalize().unwrap_or_else(|| (c[1] - c[0]).cross(c[2] - c[0]).normalize_or(Vec3::Z)); if l < s.inner { o.push(one(out, -l - d, speed(t, w))); } continue; }
                } }
                near.clear(); s.tree.each(&b.grow(d), |t| {
                    let c = s.corners(t, s.t0); let w = nearest_on(p, c); let q = c[0] * w[0] + c[1] * w[1] + c[2] * w[2]; let l = p.distance(q); let nn = if l > 1e-9 { (p - q) / l } else { (c[1] - c[0]).cross(c[2] - c[0]).normalize_or(Vec3::Z) }; let by = speed(t, w); let gap = l - d; if gap + (end[i] - p - by * h).dot(nn) > 0.25 * d { return; } near.push((gap, nn, by));
                });
                near.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.to_array().map(f32::to_bits).cmp(&b.1.to_array().map(f32::to_bits)))); let from = o.len(); for x in &near { if o.len() - from >= 4 { break; } if o[from..].iter().all(|p: &Pair| p.n.dot(x.1) < 0.95) { o.push(one(x.1, x.0, x.2)); } }
            } o }).collect(); pairs.extend(found.into_iter().flatten());
            // Corners and edges of the surface against the fabric's triangles.
            let found: Vec<Vec<Pair>> = tris.par_chunks(CHUNK).enumerate().map(|(c, ts)| { let mut o = vec![]; for (k, t) in ts.iter().enumerate() {
                let b = sweep(t); if !all.meets(&b) || t.iter().any(|v| skipped(*v)) { continue; } let own = self.owns[c * CHUNK + k]; let p = t.map(|v| pos[v as usize]); s.tree.each(&b.grow(d), |st| {
                    let sv = s.shell.tris[st as usize]; let q = s.corners(st, s.t0); let q1 = s.corners(st, s.t1); let so = s.shell.owns[st as usize]; let away = |i: usize| s.normals[sv[i] as usize];
                    for i in 0..3 { if so >> i & 1 == 1 { let w = nearest_on(q[i], p); push(&mut o, d, h, [t[0], t[1], t[2], t[0]], [w[0], w[1], w[2], 0.0], p[0] * w[0] + p[1] * w[1] + p[2] * w[2] - q[i], (q1[i] - q[i]) / h, v, (s.shell.closed || s.one_sided).then(|| away(i)), rub); } }
                    for i in 0..3 { if own >> (3 + i) & 1 == 0 { continue; } let i1 = (i + 1) % 3; for j in 0..3 { if so >> (3 + j) & 1 == 0 { continue; } let j1 = (j + 1) % 3; let (a, b) = nearest_between(p[i], p[i1], q[j], q[j1]); if !(a > 0.0 && a < 1.0 && b > 0.0 && b < 1.0) { continue; }
                        push(&mut o, d, h, [t[i], t[i1], t[i], t[i]], [1.0 - a, a, 0.0, 0.0], p[i].lerp(p[i1], a) - q[j].lerp(q[j1], b), ((q1[j] - q[j]).lerp(q1[j1] - q[j1], b)) / h, v, (s.shell.closed || s.one_sided).then(|| away(j) + away(j1)), rub); } }
                });
            } o }).collect(); pairs.extend(found.into_iter().flatten());
        }
        if let Some((d, rub)) = rule.own {
            self.tree.refit(boxes(tris, pos, &end)); let (tree, owns, rest) = (&self.tree, &self.owns, &self.rest); let no = |i: u32| rule.own_skip.get(i as usize).copied().unwrap_or(false); let limit = self.apart * 1.2;
            let found: Vec<Vec<Pair>> = tris.par_chunks(256).enumerate().map(|(c, ts)| { let mut o = vec![]; for (k, t) in ts.iter().enumerate() {
                let i = (c * 256 + k) as u32; if t.iter().any(|v| no(*v)) { continue; } let p = t.map(|v| pos[v as usize]); let r = t.map(|v| rest[v as usize]); tree.each(&sweep(t).grow(d), |j| {
                    if j == i { return; } let u = tris[j as usize]; if u.iter().any(|v| no(*v)) { return; } let q = u.map(|v| pos[v as usize]); let own = owns[j as usize];
                    for a in 0..3 { if own >> a & 1 == 0 || t.contains(&u[a]) { continue; } let w = nearest_on(q[a], p); let z = rest[u[a] as usize]; if (r[0] * w[0] + r[1] * w[1] + r[2] * w[2]).distance(z) < limit { continue; } push(&mut o, d, h, [u[a], t[0], t[1], t[2]], [1.0, -w[0], -w[1], -w[2]], q[a] - (p[0] * w[0] + p[1] * w[1] + p[2] * w[2]), Vec3::ZERO, v, None, rub); }
                    if j < i { return; } let mine = owns[i as usize]; for a in 0..3 { if mine >> (3 + a) & 1 == 0 { continue; } let a1 = (a + 1) % 3; for b in 0..3 { let b1 = (b + 1) % 3; if own >> (3 + b) & 1 == 0 || t[a] == u[b] || t[a] == u[b1] || t[a1] == u[b] || t[a1] == u[b1] { continue; }
                        let (x, y) = nearest_between(p[a], p[a1], q[b], q[b1]); if !(x > 0.0 && x < 1.0 && y > 0.0 && y < 1.0) || r[a].lerp(r[a1], x).distance(rest[u[b] as usize].lerp(rest[u[b1] as usize], y)) < limit { continue; } push(&mut o, d, h, [t[a], t[a1], u[b], u[b1]], [1.0 - x, x, y - 1.0, -y], p[a].lerp(p[a1], x) - q[b].lerp(q[b1], y), Vec3::ZERO, v, None, rub); } }
                });
            } o }).collect(); pairs.extend(found.into_iter().flatten());
        }
        let mut hold = vec![Vec3::ZERO; n]; if pairs.is_empty() { return hold; }
        let mut at = vec![0u32; n + 1]; for p in &pairs { for k in 0..4 { if p.w[k] != 0.0 { at[p.v[k] as usize + 1] += 1; } } } for i in 0..n { at[i + 1] += at[i]; } let mut next = at.clone(); let mut of = vec![(0u32, 0u8); at[n] as usize]; for (i, p) in pairs.iter().enumerate() { for k in 0..4 { if p.w[k] != 0.0 { let q = &mut next[p.v[k] as usize]; of[*q as usize] = (i as u32, k as u8); *q += 1; } } }
        let share = |i: u32| (at[i as usize + 1] - at[i as usize]) as f32 * inv[i as usize]; let mut push = vec![(0f32, Vec3::ZERO); pairs.len()]; let base = v.to_vec();
        // A point's own weight is dealt out among its contacts; each then sees a lighter point, and the sum stays right.
        let den: Vec<f32> = pairs.par_iter().with_min_len(CHUNK).map(|p| (0..4).map(|k| p.w[k] * p.w[k] * share(p.v[k])).sum()).collect(); let touched: Vec<u32> = (0..n as u32).filter(|i| at[*i as usize + 1] > at[*i as usize]).collect();
        // What would still pass or nearly touch at the end of the step.
        let tight = |p: &Pair, now: &[Vec3], room: f32| p.gap > -room * 4.0 && { let u = (0..4).map(|k| now[p.v[k] as usize] * p.w[k]).sum::<Vec3>() - p.by; p.gap + u.dot(p.n) * h < -room }; let room = rule.own.map_or(rule.gap, |o| o.0).max(1e-5) * 0.6; let most = if rule.own.is_some() { rule.rounds * 12 } else { rule.rounds };
        for round in 0..most {
            if round >= rule.rounds && round % 8 == 0 && !pairs.par_iter().with_min_len(CHUNK).any(|p| tight(p, v, room)) { break; } let now = &*v; push.par_iter_mut().zip(&pairs).zip(&den).with_min_len(CHUNK).for_each(|((q, p), d)| {
                if *d <= 0.0 { return; } let u = (0..4).map(|k| now[p.v[k] as usize] * p.w[k]).sum::<Vec3>() - p.by; let un = u.dot(p.n); // Too near: brought out over a few steps, not at once.
                let want = if p.gap >= 0.0 { -p.gap / h } else { (-p.gap * 0.3 / h).min(0.05 / h.max(0.05)) }; let l = (q.0 + (want - un) / d).clamp(0.0, if rule.most.is_finite() { rule.most / d } else { f32::MAX }); q.0 = l;
                let held = if p.lone && !press.is_empty() { press[p.v[0] as usize].max(0.0) / d.max(1e-20) } else { 0.0 }; let side = q.1 - (u - p.n * un) / d; let most = p.rub * (l + held); let s = side.length(); q.1 = if s > most { side * (most / s) } else { side };
            });
            let new: Vec<Vec3> = touched.par_iter().with_min_len(CHUNK).map(|&i| { let i = i as usize; let mut s = Vec3::ZERO; for &(p, k) in &of[at[i] as usize..at[i + 1] as usize] { let (l, t) = push[p as usize]; s += (pairs[p as usize].n * l + t) * pairs[p as usize].w[k as usize]; } base[i] + s * inv[i] }).collect(); for (i, x) in touched.iter().zip(new) { v[*i as usize] = x; }
        }
        // Where that did not settle, the points concerned go on together, which cannot cross (after Bridson's rigid impact zones).
        if rule.own.is_some() { for _ in 0..6 {
            let bad: Vec<&Pair> = pairs.iter().filter(|p| !p.lone && p.w[2] != 0.0 && tight(p, v, room)).collect(); if bad.is_empty() { break; } let mut up: std::collections::BTreeMap<u32, u32> = Default::default(); fn top(up: &mut std::collections::BTreeMap<u32, u32>, mut i: u32) -> u32 { while let Some(&j) = up.get(&i) { if j == i { break; } i = j; } up.entry(i).or_insert(i); i }
            for p in bad { for k in 1..4 { let (a, b) = (top(&mut up, p.v[0]), top(&mut up, p.v[k])); if a != b { up.insert(a.max(b), a.min(b)); } } } let all: Vec<u32> = up.keys().copied().collect(); let mut sum: std::collections::BTreeMap<u32, (Vec3, f32)> = Default::default(); let mut lead = vec![];
            for i in all { let t = top(&mut up, i); lead.push((i, t)); let m = if inv[i as usize] > 0.0 { 1.0 / inv[i as usize] } else { 1e6 }; let e = sum.entry(t).or_default(); e.0 += v[i as usize] * m; e.1 += m; } for (i, t) in lead { if inv[i as usize] > 0.0 { let (s, m) = sum[&t]; v[i as usize] = s / m; } }
        } }
        for (p, q) in pairs.iter().zip(&push) { if p.lone { let i = p.v[0] as usize; let pressed = press.get(i).copied().unwrap_or(0.0); if (q.0 > 0.0 || pressed > 0.0) && p.gap < rule.gap * 0.5 + 1e-4 && hold[i] == Vec3::ZERO { hold[i] = p.n; } } } hold
    }
}
fn push(o: &mut Vec<Pair>, d: f32, h: f32, v: [u32; 4], w: [f32; 4], apart: Vec3, by: Vec3, speed: &[Vec3], out: Option<Vec3>, rub: f32) {
    let l = apart.length(); if l < 1e-9 || l > d && apart.is_nan() { return; } let n = apart / l; if out.is_some_and(|o| o.dot(n) <= 0.0) { return; } let u = (0..4).map(|k| speed[v[k] as usize] * w[k]).sum::<Vec3>() - by; if l - d + u.dot(n) * h > 0.0 { return; } o.push(Pair { v, w, n, gap: l - d, by, rub, lone: false });
}

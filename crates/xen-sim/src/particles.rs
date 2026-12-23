//! Particles: where they are born, how they move, bounce, flock and flow. All of a particle's chance comes from its number, so any thread count gives the same result.
use crate::{boids::{self, Mind}, contact::Surface, fluidish::{self, Liquid}, force::{self, Field, Who}, noise};
use rayon::prelude::*;
use xen_core::glam::{Mat4, Quat, Vec3};

/// What they come out of, in the world, at the end of a frame.
#[derive(Clone, Debug, Default)]
pub struct Emitter { pub pos: Vec<Vec3>, pub normals: Vec<Vec3>, pub tris: Vec<[u32; 3]>, pub smooth: Vec<bool>, /// By triangle the way in which V falls; empty without UVs.
    pub down: Vec<Vec3>, pub place: Mat4 }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum From { Vert, Face, Volume }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spread { Even, Random, Grid }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Turn { Off, None, Normal, NormalTangent, Velocity, Global(usize), Object(usize) }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spin { None, Velocity, Horizontal, Vertical, Global(usize), Random }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Integrator { Euler, Verlet, Midpoint, Rk4 }
#[derive(Clone)]
pub enum Physics { No, Newton, /// Through these places, one after the other: each a cloud of points with speeds, at a share of the life.
    Keyed(Vec<(f32, Vec<(Vec3, Vec3)>)>), Boids(Box<Mind>), Fluid(Liquid) }
#[derive(Clone)]
pub struct Rules {
    pub seed: u64, pub count: usize, pub from: From, pub spread: Spread, pub even: bool, pub random_order: bool, pub jitter: f32, pub grid: usize, pub grid_random: f32, pub grid_inside: bool,
    pub start: f32, pub end: f32, pub life: f32, pub life_random: f32, pub size: f32, pub size_random: f32, pub mass: f32, pub mass_by_size: bool,
    pub normal: f32, pub tangent: f32, pub tangent_phase: f32, pub align: Vec3, pub inherit: f32, pub random: f32,
    pub turn: Turn, pub turn_random: f32, pub phase: f32, pub phase_random: f32, pub dynamic: bool, pub spin: Spin, pub spin_rate: f32,
    /// Seconds a frame lasts for them, and into how many steps it is cut.
    pub dt: f32, pub steps: u32, pub integrator: Integrator, pub charge: f32, pub drag: f32, pub brownian: f32, pub damping: f32, pub bounce_size: bool, pub die_on_hit: bool, pub physics: Physics,
}
/// What a thing they hit does to them.
#[derive(Clone, Debug, Default)]
pub struct Hit { pub damping: f32, pub damping_random: f32, pub friction: f32, pub friction_random: f32, pub pass: f32, pub stick: f32, pub kill: bool }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State { Unborn, Alive, Dead }

/// A place on the emitter that moves with it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Root { pub tri: u32, pub at: [f32; 2], /// How far below the surface, for those born inside.
    pub depth: f32 }
impl Emitter {
    pub fn point(&self, r: &Root) -> (Vec3, Vec3) {
        if self.tris.is_empty() { let i = r.tri as usize; return (self.pos.get(i).copied().unwrap_or(self.place.w_axis.truncate()), self.normals.get(i).copied().unwrap_or(Vec3::Z)); }
        let t = self.tris[(r.tri as usize).min(self.tris.len() - 1)]; let [a, b, c] = t.map(|i| self.pos[i as usize]); let w = [1.0 - r.at[0] - r.at[1], r.at[0], r.at[1]]; let flat = (b - a).cross(c - a).normalize_or(Vec3::Z);
        let n = if self.smooth.get(r.tri as usize).copied().unwrap_or(false) { (self.normals[t[0] as usize] * w[0] + self.normals[t[1] as usize] * w[1] + self.normals[t[2] as usize] * w[2]).normalize_or(flat) } else { flat }; (a * w[0] + b * w[1] + c * w[2] - flat * r.depth, n)
    }
    /// Against V, or along the first edge of the triangle where there are no UVs.
    pub fn tangent(&self, r: &Root, n: Vec3) -> Vec3 { let t = match self.tris.get(r.tri as usize) { Some(_) if !self.down.is_empty() => self.down[r.tri as usize], Some(t) => self.pos[t[1] as usize] - self.pos[t[0] as usize], None => Vec3::X }; (t - n * n.dot(t)).normalize_or(n.any_orthonormal_vector()) }
}
/// Where on the emitter each of `count` particles starts. `weight` is by vertex; empty: everywhere alike.
pub fn roots(e: &Emitter, r: &Rules, weight: &[f32]) -> Vec<Root> {
    let s = r.seed ^ 0x51; if r.from == From::Vert || e.tris.is_empty() {
        let n = e.pos.len(); if n == 0 { return vec![]; } let sum = Sums::new((0..n).map(|i| weight.get(i).copied().unwrap_or(1.0))); if sum.total() <= 0.0 { return vec![]; }
        return (0..r.count).map(|i| { let v = if r.random_order { sum.find(noise::unit(s, i as u64, 0)) as u32 } else { (i % n) as u32 }; match e.tris.iter().position(|t| t.contains(&v)).filter(|_| e.tris.len() < 4096) { Some(t) => { let k = e.tris[t].iter().position(|x| *x == v).unwrap_or(0); Root { tri: t as u32, at: [(k == 1) as u8 as f32, (k == 2) as u8 as f32], depth: 0.0 } } None => Root { tri: v, at: [2.0, 0.0], depth: 0.0 } } }).map(|r| vertex_root(e, r)).collect();
    }
    if r.spread == Spread::Grid { return grid(e, r); }
    let area = |t: &[u32; 3]| { let [a, b, c] = t.map(|i| e.pos[i as usize]); let w = if weight.is_empty() { 1.0 } else { t.iter().map(|i| weight.get(*i as usize).copied().unwrap_or(0.0)).sum::<f32>() / 3.0 }; w * if r.even { (b - a).cross(c - a).length() * 0.5 } else { 1.0 } };
    let sum = Sums::new(e.tris.iter().map(area)); if sum.total() <= 0.0 { return vec![]; } let n = r.count as f32; let order = r.random_order.then(|| shuffled(r.count, s ^ 7)); let inside = (r.from == From::Volume).then(|| Surface::new(e.tris.clone(), e.pos.clone())); let far = { let b = e.pos.iter().fold((Vec3::MAX, Vec3::MIN), |b, p| (b.0.min(*p), b.1.max(*p))); (b.1 - b.0).length() * 2.0 };
    (0..r.count).into_par_iter().map(|i| {
        let i64 = i as u64; let slot = order.as_ref().map_or(i, |o| o[i] as usize); let u = if r.spread == Spread::Even { (slot as f32 + noise::unit(s, i64, 0)) / n } else { noise::unit(s, i64, 0) }; let t = sum.find(u);
        // Within a face: a sequence that keeps its distance (R2, Martin Roberts), or chance.
        let (mut a, mut b) = if r.spread == Spread::Even { let k = slot as f32; let j = 0.35 * r.jitter; ((0.5 + k * 0.754_877_7 + j * noise::unit(s, i64, 1)).fract(), (0.5 + k * 0.569_840_3 + j * noise::unit(s, i64, 2)).fract()) } else { (noise::unit(s, i64, 1), noise::unit(s, i64, 2)) }; if a + b > 1.0 { a = 1.0 - a; b = 1.0 - b; }
        let mut root = Root { tri: t as u32, at: [a, b], depth: 0.0 }; if let Some(x) = &inside { let (p, _) = e.point(&root); let t = e.tris[t].map(|i| e.pos[i as usize]); let n = (t[1] - t[0]).cross(t[2] - t[0]).normalize_or_zero(); if let Some(d) = x.strike(p - n * 1e-4, p - n * far, 0.0).map(|h| h.0 * far) { root.depth = d * noise::unit(s, i64, 3); } } root
    }).collect()
}
fn vertex_root(e: &Emitter, r: Root) -> Root { if r.at[0] <= 1.0 { return r; } let v = r.tri; match e.tris.par_iter().position_first(|t| t.contains(&v)) { Some(t) => { let k = e.tris[t].iter().position(|x| *x == v).unwrap_or(0); Root { tri: t as u32, at: [(k == 1) as u8 as f32, (k == 2) as u8 as f32], depth: 0.0 } } None => Root { tri: 0, at: [0.0; 2], depth: 0.0 } } }
/// Centres of the cells of a grid that the surface goes through, or that lie inside.
fn grid(e: &Emitter, r: &Rules) -> Vec<Root> {
    let (lo, hi) = e.pos.iter().fold((Vec3::MAX, Vec3::MIN), |b, p| (b.0.min(*p), b.1.max(*p))); let d = hi - lo; let cell = d.max_element() / r.grid.max(1) as f32; if cell <= 0.0 { return vec![]; } let n = (d / cell).ceil().max(Vec3::ONE).min(Vec3::splat(r.grid as f32)); let n = [n.x as usize, n.y as usize, n.z as usize]; let s = Surface::new(e.tris.clone(), e.pos.clone()); let half = cell * 0.5;
    (0..n[0] * n[1] * n[2]).into_par_iter().filter_map(|i| {
        let c = [i / (n[1] * n[2]), i / n[2] % n[1], i % n[2]]; let mut p = lo + Vec3::new(c[0] as f32, c[1] as f32, c[2] as f32) * cell + Vec3::splat(half).min(d * 0.5); let (q, inside, t) = s.nearest(p, 1.0, f32::INFINITY)?; let near = (q - p).abs().max_element() <= half * 1.0001; if !(if r.from == From::Volume { inside } else { near }) { return None; }
        if r.grid_random > 0.0 { p += (noise::unit3(r.seed, i as u64, 9) - 0.5) * cell * r.grid_random; } let [a, b, c] = e.tris[t as usize].map(|i| e.pos[i as usize]); let n = (b - a).cross(c - a).normalize_or_zero(); let w = crate::tree::nearest_on(p, [a, b, c]); Some(Root { tri: t, at: [w[1], w[2]], depth: (a - p).dot(n) })
    }).collect()
}
struct Sums(Vec<f64>);
impl Sums { fn new(w: impl Iterator<Item = f32>) -> Self { let mut s = 0.0; Self(w.map(|w| { s += w.max(0.0) as f64; s }).collect()) } fn total(&self) -> f64 { self.0.last().copied().unwrap_or(0.0) } fn find(&self, u: f32) -> usize { let x = u as f64 * self.total(); self.0.partition_point(|s| *s <= x).min(self.0.len() - 1) } }
fn shuffled(n: usize, seed: u64) -> Vec<u32> { let mut k: Vec<(u64, u32)> = (0..n as u32).into_par_iter().map(|i| (noise::hash(seed ^ (i as u64) << 1), i)).collect(); k.par_sort_unstable(); k.into_iter().map(|x| x.1).collect() }

impl Rules {
    pub fn birth(&self, i: usize, n: usize) -> f32 { self.start + (self.end - self.start) * i as f32 / n.max(1) as f32 }
    pub fn lifetime(&self, i: usize) -> f32 { self.life * (1.0 - self.life_random * noise::unit(self.seed, i as u64, 20)) }
    pub fn size_of(&self, i: usize) -> f32 { self.size * (1.0 - self.size_random * noise::unit(self.seed, i as u64, 21)) }
    pub fn state(&self, i: usize, n: usize, frame: f32) -> State { let b = self.birth(i, n); if frame < b { State::Unborn } else if frame >= b + self.lifetime(i) { State::Dead } else { State::Alive } }
    /// The turn that takes the X axis to where the particle points, with its phase.
    fn aim(&self, i: usize, n: Vec3, t: Vec3, v: Vec3, place: &Mat4) -> Quat {
        let to = |d: Vec3| Quat::from_rotation_arc(Vec3::X, d.normalize_or(Vec3::X)); let axis = |k: usize| [Vec3::X, Vec3::Y, Vec3::Z][k]; let s = self.seed;
        let mut q = match self.turn { Turn::Off | Turn::None => Quat::IDENTITY, Turn::Normal => to(n), Turn::NormalTangent => { let x = n; let y = -(t - n * n.dot(t)).normalize_or(n.any_orthonormal_vector()); Quat::from_mat3(&xen_core::glam::Mat3::from_cols(x, y, x.cross(y))) } Turn::Velocity => to(v), Turn::Global(k) => to(axis(k)), Turn::Object(k) => to(place.transform_vector3(axis(k))) };
        if self.turn == Turn::Off { return q; } if self.turn_random > 0.0 { let a = noise::unit3(s, i as u64, 22); let (u, v, w) = (a.x, a.y * std::f32::consts::TAU, a.z * std::f32::consts::TAU); let any = Quat::from_xyzw((1.0 - u).sqrt() * v.sin(), (1.0 - u).sqrt() * v.cos(), u.sqrt() * w.sin(), u.sqrt() * w.cos()); q = q.slerp(any, self.turn_random.clamp(0.0, 1.0)); }
        q * Quat::from_rotation_x(std::f32::consts::PI * (self.phase + self.phase_random * noise::unit(s, i as u64, 25)))
    }
    fn whirl(&self, i: usize, v: Vec3) -> Vec3 { let r = self.spin_rate; let d = v.normalize_or_zero(); match self.spin { Spin::None => Vec3::ZERO, Spin::Velocity => d * r, Spin::Horizontal => d.cross(Vec3::Z).normalize_or_zero() * r, Spin::Vertical => { let h = d.cross(Vec3::Z).normalize_or_zero(); h.cross(d) * r } Spin::Global(k) => [Vec3::X, Vec3::Y, Vec3::Z][k] * r, Spin::Random => (noise::unit3(self.seed, i as u64, 26) * 2.0 - 1.0) * r } }
}

/// A running system. Arrays are by particle; `pos` of the unborn is where they will come out.
#[derive(Clone)]
pub struct Particles { pub roots: Vec<Root>, pub pos: Vec<Vec3>, pub vel: Vec<Vec3>, pub rot: Vec<Quat>, pub spin: Vec<Vec3>, /// Frames; a hit may bring death forward.
    pub die: Vec<f32>, stuck: Vec<bool>, before: Emitter, pub frame: f32, liquid: fluidish::Springs }
/// What acts on them in a frame.
pub struct World<'a> { pub gravity: Vec3, pub fields: &'a [Field], pub solids: &'a [(Surface, Hit)] }
impl Particles {
    pub fn new(e: Emitter, r: &Rules, weight: &[f32], frame: f32) -> Self {
        let roots = roots(&e, r, weight); let n = roots.len(); let mut s = Self { pos: vec![Vec3::ZERO; n], vel: vec![Vec3::ZERO; n], rot: vec![Quat::IDENTITY; if r.turn == Turn::Off { 0 } else { n }], spin: vec![Vec3::ZERO; if r.dynamic || r.spin != Spin::None { n } else { 0 }], die: (0..n).map(|i| r.birth(i, n) + r.lifetime(i)).collect(), stuck: vec![false; n], before: e.clone(), roots, frame: frame - 1.0, liquid: Default::default() };
        s.place(&e, r, frame - 1.0, frame - 1.0); s.frame = frame; for i in 0..n { if r.birth(i, n) <= frame { s.bear(i, &e, 1.0, r); } } s
    }
    pub fn len(&self) -> usize { self.pos.len() }
    pub fn is_empty(&self) -> bool { self.pos.is_empty() }
    fn start(&self, i: usize, e: &Emitter, t: f32, r: &Rules) -> (Vec3, Vec3, Quat) {
        let (b, a) = (self.before.point(&self.roots[i]), e.point(&self.roots[i])); let p = b.0.lerp(a.0, t); let n = b.1.lerp(a.1, t).normalize_or(a.1); let mut v = n * r.normal; let k = i as u64; let tan = if r.tangent != 0.0 || r.turn == Turn::NormalTangent { let t = e.tangent(&self.roots[i], n); Quat::from_axis_angle(n, r.tangent_phase * std::f32::consts::PI) * t } else { Vec3::ZERO };
        v += tan * r.tangent; if r.align != Vec3::ZERO { v += e.place.transform_vector3(Vec3::X).normalize_or_zero() * r.align.x + e.place.transform_vector3(Vec3::Y).normalize_or_zero() * r.align.y + e.place.transform_vector3(Vec3::Z).normalize_or_zero() * r.align.z; }
        if r.inherit != 0.0 && r.dt > 0.0 { v += (a.0 - b.0) / r.dt * r.inherit; } if r.random != 0.0 { v += (noise::unit3(r.seed, k, 30) * 2.0 - 1.0) * r.random; } (p, v, r.aim(i, n, tan, v, &e.place))
    }
    fn bear(&mut self, i: usize, e: &Emitter, t: f32, r: &Rules) { let (p, v, q) = self.start(i, e, t, r); self.pos[i] = p; self.vel[i] = v; if let Some(x) = self.rot.get_mut(i) { *x = q; } if let Some(x) = self.spin.get_mut(i) { *x = r.whirl(i, v); } }
    /// Moves those not yet born with the emitter.
    fn place(&mut self, e: &Emitter, r: &Rules, from: f32, to: f32) { let n = self.len(); let me = &*self; let new: Vec<Option<(Vec3, Vec3, Quat)>> = (0..n).into_par_iter().with_min_len(1024).map(|i| { let b = r.birth(i, n); if b <= from && !matches!(r.physics, Physics::No) { return None; } let t = if to > from { ((b - from) / (to - from)).clamp(0.0, 1.0) } else { 1.0 }; Some(me.start(i, e, if b > to { 1.0 } else { t }, r)) }).collect(); for (i, x) in new.into_iter().enumerate() { if let Some((p, v, q)) = x { self.pos[i] = p; self.vel[i] = v; if let Some(x) = self.rot.get_mut(i) { *x = q; } if let Some(x) = self.spin.get_mut(i) { *x = r.whirl(i, v); } } } }
    /// Goes on by a frame, at whose end the emitter is `e`.
    pub fn step(&mut self, e: Emitter, r: &Rules, w: &World) {
        let (f0, f1) = (self.frame, self.frame + 1.0); self.place(&e, r, f0, f1); let n = self.len(); let steps = r.steps.max(1);
        match &r.physics {
            Physics::No => {} Physics::Keyed(keys) => self.keyed(keys, r, f1),
            _ => for s in 0..steps {
                let (a, b) = (f0 + s as f32 / steps as f32, f0 + (s + 1) as f32 / steps as f32); let live: Vec<bool> = (0..n).into_par_iter().with_min_len(4096).map(|i| r.birth(i, n) < b && self.die[i] > a && !self.stuck[i]).collect(); let mut acc = vec![Vec3::ZERO; if matches!(r.physics, Physics::Newton) { 0 } else { n }];
                match &r.physics { Physics::Boids(m) => boids::think(m, r, &self.pos, &self.vel, &live, w, a, &mut acc), Physics::Fluid(l) => fluidish::press(l, r, &self.pos, &self.vel, &live, r.dt / steps as f32, &mut self.liquid, &mut acc), _ => {} } self.advance(r, w, &live, &acc, a, b);
            },
        }
        self.before = e; self.frame = f1;
    }
    fn keyed(&mut self, keys: &[(f32, Vec<(Vec3, Vec3)>)], r: &Rules, f: f32) {
        let n = self.len(); if keys.is_empty() { return; } let die = &self.die; self.pos.par_iter_mut().zip(&mut self.vel).enumerate().with_min_len(1024).for_each(|(i, (p, v))| {
            let b = r.birth(i, n); if f < b || f >= die[i] { return; } let t = (f - b) / (die[i] - b).max(1e-6); let k = keys.partition_point(|k| k.0 <= t).clamp(1, keys.len().max(2) - 1); let (Some(x), Some(y)) = (keys.get(k - 1), keys.get(k)) else { if let Some((a, _)) = keys[0].1.get(i % keys[0].1.len().max(1)) { *p = *a; } return }; if x.1.is_empty() || y.1.is_empty() { return; }
            let (a, u) = x.1[i % x.1.len()]; let (c, w) = y.1[i % y.1.len()]; let span = (y.0 - x.0).max(1e-6); let s = ((t - x.0) / span).clamp(0.0, 1.0); let sec = span * (die[i] - b) * r.dt; let (s2, s3) = (s * s, s * s * s);
            *p = a * (2.0 * s3 - 3.0 * s2 + 1.0) + u * sec * (s3 - 2.0 * s2 + s) + c * (3.0 * s2 - 2.0 * s3) + w * sec * (s3 - s2); *v = ((a - c) * (6.0 * s2 - 6.0 * s) + u * sec * (3.0 * s2 - 4.0 * s + 1.0) + w * sec * (3.0 * s2 - 2.0 * s)) / sec.max(1e-6);
        });
    }
    fn advance(&mut self, r: &Rules, w: &World, live: &[bool], extra: &[Vec3], a: f32, b: f32) {
        let n = self.len(); let turning = r.dynamic && !self.spin.is_empty() && !self.rot.is_empty(); let boid = matches!(r.physics, Physics::Boids(_)); let keep = (1.0 - r.damping).max(0.0).powf(b - a); let bounds = w.solids;
        let mut rot = std::mem::take(&mut self.rot); let mut spin = std::mem::take(&mut self.spin);
        let turn: Vec<Option<Vec3>> = self.pos.par_iter_mut().zip(&mut self.vel).zip(&mut self.die).zip(&mut self.stuck).enumerate().with_min_len(256).map(|(i, (((p, v), die), stuck))| {
            if !live[i] { return None; } let born = r.birth(i, n); let share = (b.min(*die) - a.max(born)).max(0.0); if share <= 0.0 { return None; } let dt = share * r.dt; let size = r.size_of(i); let mass = (r.mass * if r.mass_by_size { size } else { 1.0 }).max(1e-6); let who = Who { size, charge: r.charge, time: b * r.dt }; let first = *v;
            let kick = if r.brownian != 0.0 { (noise::unit3(r.seed ^ 0xb0b, i as u64, (b * 64.0) as u64 * 3 + 100) - 0.5) * r.brownian / mass } else { Vec3::ZERO }; let more = extra.get(i).copied().unwrap_or(Vec3::ZERO);
            let acc = |x: Vec3, v: Vec3| { let mut f = kick + more + w.gravity; if !w.fields.is_empty() { f += force::sum(w.fields, u32::MAX, x, v, &who) / mass; } if r.drag != 0.0 { f -= v * (v.length() * r.drag * size * size / mass); } f };
            let mut to; match r.integrator {
                Integrator::Euler => { let g = acc(*p, *v); to = *p + *v * dt; *v += g * dt; } Integrator::Verlet => { *v += acc(*p, *v) * dt; to = *p + *v * dt; }
                Integrator::Midpoint => { let g = acc(*p, *v); let m = *v + g * (dt * 0.5); let g = acc(*p + *v * (dt * 0.5), m); to = *p + m * dt; *v += g * dt; }
                Integrator::Rk4 => { let h = dt * 0.5; let (v1, a1) = (*v, acc(*p, *v)); let v2 = *v + a1 * h; let a2 = acc(*p + v1 * h, v2); let v3 = *v + a2 * h; let a3 = acc(*p + v2 * h, v3); let v4 = *v + a3 * dt; let a4 = acc(*p + v3 * dt, v4); to = *p + (v1 + v2 * 2.0 + v3 * 2.0 + v4) * (dt / 6.0); *v += (a1 + a2 * 2.0 + a3 * 2.0 + a4) * (dt / 6.0); }
            }
            if boid && let Physics::Boids(m) = &r.physics { m.rein(v, &mut to, *p, dt); } if keep != 1.0 { let c = share / (b - a).max(1e-9); *v *= 1.0 + (keep - 1.0) * c; }
            // Up to ten bounces in a step; whatever is left then waits at the wall.
            if !bounds.is_empty() { let radius = if r.bounce_size { size } else { 0.001 }; let mut from = *p; let mut t0 = 0.0; let gain = *v - first; let mut gone = first; for k in 0..10u64 {
                let Some((s, h, side, at, tri)) = bounds.iter().enumerate().filter_map(|(k, (s, h))| { let q = s.over(t0, 1.0); q.strike(from, to, radius).map(|(t, n, _, tri)| (t, h, n, k, tri)) }).min_by(|a, b| a.0.total_cmp(&b.0)) else { break };
                let chance = |j: u64| noise::unit(r.seed ^ 0xc011 ^ at as u64, i as u64, (b * 64.0) as u64 * 40 + k * 4 + j); let stop = from.lerp(to, s); if h.pass > 0.0 && chance(0) < h.pass { break; }
                if h.kill || r.die_on_hit { to = stop; *die = a + (b - a) * (t0 + (1.0 - t0) * s).min(1.0); break; }
                let wall = bounds[at].0.speed(tri, r.dt); let seen = gone + gain * ((1.0 - t0) * s); let rel = seen - wall; let vn = rel.dot(side); let vt = rel - side * vn; let damp = (h.damping + h.damping_random * (chance(1) - 0.5) * 2.0).clamp(0.0, 1.0); let rub = (h.friction + h.friction_random * (chance(2) - 0.5) * 2.0).clamp(0.0, 1.0);
                // A fall too slow to leave again is over.
                let rest = -vn * (1.0 - damp); if h.stick > 0.0 && rest < h.stick { to = stop; *v = wall; *stuck = wall == Vec3::ZERO; break; } let rest = if rest < w.gravity.length() * dt * 1.01 && damp > 0.0 { 0.0 } else { rest }; gone = wall + side * rest + vt * (1.0 - rub);
                let left = (1.0 - s) * (1.0 - t0); t0 += (1.0 - t0) * s; from = stop + side * (radius * 1e-3 + 1e-6); let still = rest == 0.0 && gain.dot(side) < 0.0; let gain = if still { gain - side * gain.dot(side) } else { gain }; *v = gone + gain * left; to = from + (gone + gain * (left * 0.5)) * (left * dt); if k == 9 { to = from; } if left < 1e-4 { break; }
            } }
            *p = to; turning.then_some(first)
        }).collect();
        if turning { let (vel, die) = (&self.vel, &self.die); rot.par_iter_mut().zip(&mut spin).enumerate().with_min_len(1024).for_each(|(i, (q, s))| { let Some(was) = turn[i] else { return }; let dt = (b.min(die[i]) - a.max(r.birth(i, n))).max(0.0) * r.dt; let v = vel[i]; if was.length_squared() > 1e-12 && v.length_squared() > 1e-12 { *q = Quat::from_rotation_arc(was.normalize(), v.normalize()) * *q; } if *s != Vec3::ZERO { *q = Quat::from_scaled_axis(*s * dt) * *q; } *q = q.normalize(); }); }
        if boid { rot.par_iter_mut().enumerate().with_min_len(1024).for_each(|(i, q)| { if live[i] { let d = self.vel[i].normalize_or(Vec3::X); let y = Vec3::Z.cross(d).normalize_or(Vec3::Y); *q = Quat::from_mat3(&xen_core::glam::Mat3::from_cols(d, y, d.cross(y))); } }); }
        self.rot = rot; self.spin = spin;
    }
}

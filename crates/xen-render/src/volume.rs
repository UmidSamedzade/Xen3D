//! What fills objects and the world: smoke, fog, fire. Null-scattering tracking with local majorants, light sampled by distance and
//! equiangularly, and transmittance by telescoping. Ported from Cycles' kernel/integrator/shade_volume.h (Apache-2.0).
use crate::{bvh::*, light::*, math::*, passes::Seen, path::*, rng::*, scene::*, tree::Pick};
use glam::{Affine3A, IVec3, Vec2, Vec3, Vec4};
use rayon::prelude::*;
use std::sync::Arc;
use xen_core::block::VolumeGrid;
use xen_shade::{AttributeRef, CameraInfo, Closures, Hit, Host, ObjectInfo, bsdf, flag};

/// How the point is chosen that a lamp lights: by the density, by closeness to the lamp, or both.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method { Distance, Equiangular, Both }
/// The volumes a point is in: numbers of `Prepared::media`, NONE where the list ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stack(pub [u32; 8]);
impl Default for Stack { fn default() -> Self { Self([NONE; 8]) } }
impl Stack {
    pub fn is_empty(&self) -> bool { self.0[0] == NONE }
    pub fn iter(&self) -> impl Iterator<Item = u32> + '_ { self.0.iter().copied().take_while(|m| *m != NONE) }
    pub fn enter(&mut self, m: u32) { for e in &mut self.0 { if *e == m { return; } if *e == NONE { *e = m; return; } } }
    pub fn exit(&mut self, m: u32) { if let Some(i) = self.0.iter().position(|e| *e == m) { self.0.copy_within(i + 1.., i); self.0[7] = NONE; } }
    pub fn cross(&mut self, m: u32, out: bool) { if m != NONE { if out { self.exit(m) } else { self.enter(m) } } }
}

/// A grid of numbers in object space.
pub struct Grid { pub dims: [i32; 3], pub channels: usize, pub to_index: Affine3A, pub values: Arc<Vec<f32>>, pub background: f32, pub cubic: bool }
impl Grid {
    pub fn new(g: &VolumeGrid, cubic: bool) -> Option<Self> {
        let m = Affine3A::from_mat4(g.matrix); let ch = g.channels.max(1) as usize; let n = g.dims.iter().map(|d| *d as usize).product::<usize>() * ch;
        (n > 0 && g.values.len() == n && m.is_finite() && m.matrix3.determinant().abs() > 1e-30).then(|| Self { dims: g.dims.map(|d| d as i32), channels: ch, to_index: m.inverse(), values: g.values.clone(), background: g.background, cubic })
    }
    #[inline] fn at(&self, x: i32, y: i32, z: i32) -> Vec3 {
        let [w, h, d] = self.dims; if x < 0 || y < 0 || z < 0 || x >= w || y >= h || z >= d { return Vec3::splat(self.background); }
        let i = ((z as usize * h as usize + y as usize) * w as usize + x as usize) * self.channels; let v = &self.values[i..i + self.channels]; if v.len() >= 3 { Vec3::new(v[0], v[1], v[2]) } else { Vec3::splat(v[0]) }
    }
    /// The value at a point of object space.
    pub fn sample(&self, p: Vec3) -> Vec3 {
        let q = self.to_index.transform_point3(p); let f = q.floor(); let (i, t) = (f.as_ivec3(), q - f); let m = IVec3::from_array(self.dims); if i.cmplt(IVec3::splat(-2)).any() || i.cmpgt(m + 1).any() { return Vec3::splat(self.background); }
        if !self.cubic { let x = |y: i32, z: i32| { let a = self.at(i.x, i.y + y, i.z + z); a + (self.at(i.x + 1, i.y + y, i.z + z) - a) * t.x }; let y = |z: i32| { let a = x(0, z); a + (x(1, z) - a) * t.y }; let a = y(0); return a + (y(1) - a) * t.z; }
        // A smooth B-spline.
        let w = |t: f32| [(1.0 - t).powi(3) / 6.0, (4.0 + t * t * (3.0 * t - 6.0)) / 6.0, (1.0 + 3.0 * t * (1.0 + t * (1.0 - t))) / 6.0, t * t * t / 6.0]; let (a, b, c) = (w(t.x), w(t.y), w(t.z)); let mut s = Vec3::ZERO;
        for z in 0..4 { for y in 0..4 { for x in 0..4 { s += self.at(i.x + x - 1, i.y + y - 1, i.z + z - 1) * (a[x as usize] * b[y as usize] * c[z as usize]); } } } s
    }
    /// Object-space box around the cells that hold numbers.
    pub fn bounds(&self) -> Aabb { let m = self.to_index.inverse(); let mut b = Aabb::EMPTY; for k in 0..8 { let c = |i: usize| if k >> i & 1 == 1 { self.dims[i] as f32 } else { -1.0 }; b.grow(m.transform_point3(Vec3::new(c(0), c(1), c(2)))); } b }
}
/// Where a volume shader's attribute comes from.
pub enum Field { Const(Vec4), /// Texture space: the box's corner and one over its size.
    Box(Vec3, Vec3), Grid(Arc<Grid>) }
/// One volume shader inside one object, or in the whole world (`inst` NONE).
pub struct Medium { pub inst: u32, pub shader: u32, pub fields: Vec<Field>, /// Not the same everywhere: needs steps.
    pub varies: bool, pub method: Method, /// Multiplies everything.
    pub scale: f32, pub to_local: Affine3A, pub cells: Cells, /// Light group.
    pub group: u8 }
/// Lowest and highest extinction in each cell of a box.
#[derive(Default)]
pub struct Cells { pub lo: Vec3, /// Cells a unit.
    pub scale: Vec3, pub dims: [i32; 3], pub range: Vec<[f32; 2]>, pub all: [f32; 2] }

/// Extinction, scattering and emission a metre.
#[derive(Clone, Copy, Debug, Default)]
pub struct Coef { pub t: Vec3, pub s: Vec3, pub e: Vec3 }
/// What became of a path that went through a volume.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event { Passed, Scattered, Ended }

struct Inside<'a> { base: Shading<'a>, m: &'a Medium }
impl Host for Inside<'_> {
    fn attribute(&self, h: &Hit, k: u32, _: Vec2) -> Vec4 {
        match self.m.fields.get(k as usize) { None => Vec4::ZERO, Some(Field::Const(c)) => *c, Some(Field::Box(lo, s)) => ((self.m.local(self.base.scene, h.time).transform_point3(h.position) - *lo) * *s).extend(1.0), Some(Field::Grid(g)) => g.sample(self.m.local(self.base.scene, h.time).transform_point3(h.position)).extend(1.0) }
    }
    fn texture(&self, k: u32, uv: Vec2) -> Vec4 { self.base.texture(k, uv) }
    fn object(&self, h: &Hit) -> ObjectInfo { self.base.object(h) }
    fn other_object(&self, i: u32) -> ObjectInfo { self.base.other_object(i) }
    fn camera(&self) -> CameraInfo { self.base.camera() }
    fn ao(&self, _: &Hit, _: Vec3, _: f32, _: u32, _: bool, _: bool) -> f32 { 1.0 }
    fn bevel(&self, h: &Hit, _: f32, _: u32) -> Vec3 { h.normal }
    fn wireframe(&self, _: &Hit, _: f32, _: bool, _: Vec2) -> bool { false }
}
fn fields(names: &[AttributeRef], grids: &[(String, Arc<Grid>)], space: &Aabb, constant: &dyn Fn(&AttributeRef) -> Vec4) -> Vec<Field> {
    names.iter().map(|a| match a {
        AttributeRef::Generated => { let half = (space.hi - space.lo) * 0.5; let half = Vec3::select(half.cmplt(Vec3::splat(1e-5)), Vec3::ONE, half); Field::Box(space.center() - half, 0.5 / half) }
        AttributeRef::Grid(n) => grids.iter().find(|g| g.0 == *n).map_or(Field::Const(Vec4::ZERO), |g| Field::Grid(g.1.clone())),
        AttributeRef::Geometry(n) | AttributeRef::Color(n) => grids.iter().find(|g| g.0 == *n).map_or(Field::Const(Vec4::W), |g| Field::Grid(g.1.clone())), a => Field::Const(constant(a)),
    }).collect()
}
impl Medium {
    fn local(&self, s: &Prepared, time: f32) -> Affine3A { match s.insts.get(self.inst as usize) { Some(i) if i.track.is_some() => i.pose(time).to_local, _ => self.to_local } }
    /// `space`: the object's box for generated coordinates. `constant`: attributes that are the same everywhere.
    pub fn new(inst: u32, shader: u32, sh: &Shader, grids: &[(String, Arc<Grid>)], space: &Aabb, to_local: Affine3A, constant: &dyn Fn(&AttributeRef) -> Vec4) -> Self {
        let fields = fields(&sh.program.attributes, grids, space, constant); let varies = sh.program.info.uses_position || fields.iter().any(|f| !matches!(f, Field::Const(_)));
        Self { inst, shader, fields, varies, method: sh.method, scale: 1.0, to_local, cells: Cells::default(), group: NO_SET }
    }
}
/// Extinction and more of one medium at a point. `out` gets the phase functions.
fn eval(s: &Prepared, m: &Medium, h: &mut Hit, out: &mut Closures) -> Coef {
    h.instance = m.inst; let host = Inside { base: Shading::new(s, &[]), m }; host.base.shader.set(m.shader); xen_shade::eval(&s.shaders[m.shader as usize].program, h, &host, out); if m.scale != 1.0 { for c in &mut out.list[..out.count as usize] { c.weight *= m.scale; c.sample_weight *= m.scale; } } coef(out, m.scale)
}
fn coef(c: &Closures, k: f32) -> Coef { let mut s = Vec3::ZERO; for l in c.lobes() { s += l.weight; } Coef { t: finite(c.transparent * k).max(Vec3::ZERO), s: finite(s), e: finite(c.emission * k) } }
pub fn hit_at(p: Vec3, d: Vec3, flags: u32, time: f32) -> Hit { let (a, b) = ortho(-d); Hit { position: p, normal: -d, ng: -d, incoming: -d, time, dpdu: a, dpdv: b, flags, instance: NONE, prim: NONE, ..Default::default() } }

impl Cells {
    fn build(s: &Prepared, m: &Medium, b: &Aabb) -> Self {
        let size = (b.hi - b.lo).max(Vec3::splat(1e-6)); let long = size.max_element(); let info = &s.shaders[m.shader as usize].program.info; let mut step = if info.uses_position || m.fields.iter().any(|f| matches!(f, Field::Box(..))) { long / 128.0 } else { long / 8.0 };
        for f in &m.fields { if let Field::Grid(g) = f { let v = g.to_index.inverse().matrix3; step = step.min(v.x_axis.length().min(v.y_axis.length()).min(v.z_axis.length())); } }
        let points = |step: f32| (size / step).ceil().max(Vec3::ONE); while points(step).element_product() > 8e6 { step *= 1.1; }
        const K: i32 = 4; let n = (points(step) / K as f32).ceil().as_ivec3().max(IVec3::ONE); let dims = n.to_array(); let cell = size / n.as_vec3(); let world = if m.inst == NONE { Affine3A::IDENTITY } else { m.to_local.inverse() };
        let flags: &[u32] = if info.uses_light_path { &[flag::CAMERA, flag::SHADOW, flag::DIFFUSE, flag::VOLUME_SCATTER] } else { &[flag::CAMERA] };
        // Every cell looks at its own points and, on its faces, at its neighbours'.
        let range: Vec<[f32; 2]> = (0..n.z).into_par_iter().flat_map_iter(|z| {
            let host = Inside { base: Shading::new(s, &[]), m }; host.base.shader.set(m.shader); let mut out = vec![Closures::default(); 128]; let mut hits = Vec::with_capacity(128); let mut o = Vec::with_capacity((n.x * n.y) as usize);
            for y in 0..n.y { for x in 0..n.x {
                let mut r = [f32::MAX, 0.0f32];
                for f in flags { hits.clear(); for k in 0..=K { for j in 0..=K { for i in 0..=K { let q = b.lo + (Vec3::new(x as f32, y as f32, z as f32) + Vec3::new(i as f32, j as f32, k as f32) / K as f32) * cell; let mut h = hit_at(world.transform_point3(q), Vec3::Z, *f, 0.0); h.instance = m.inst; hits.push(h); } } }
                    xen_shade::eval_batch(&s.shaders[m.shader as usize].program, &hits, &host, &mut out[..hits.len()]); for c in &out[..hits.len()] { let c = coef(c, m.scale); r[0] = r[0].min(c.t.min_element()); r[1] = r[1].max(max3(c.t)).max(max3(c.e)); } }
                o.push(r);
            } } o
        }).collect();
        // What changes between the points may go a little higher still.
        let range: Vec<[f32; 2]> = range.into_iter().map(|r| [(r[0] - 0.1 * (r[1] - r[0])).max(0.0), r[1] + 0.1 * (r[1] - r[0])]).collect(); let all = range.iter().fold([f32::MAX, 0.0], |a: [f32; 2], r| [a[0].min(r[0]), a[1].max(r[1])]);
        Self { lo: b.lo, scale: n.as_vec3() / size, dims, range, all }
    }
}
/// A ray's way through one medium's cells.
struct Walk { o: Vec3, d: Vec3, m: u32, end: f32, range: [f32; 2] }
impl Walk {
    fn new(m: &Medium, to: Affine3A, id: u32, r: &Ray) -> Self { let c = &m.cells; Self { o: (to.transform_point3(r.o) - c.lo) * c.scale, d: to.transform_vector3(r.d) * c.scale, m: id, end: r.tmin, range: [0.0; 2] } }
    /// Moves to the cell the ray is in just after `t`.
    fn go(&mut self, c: &Cells, t: f32) {
        let q = self.o + self.d * t; let n = IVec3::from_array(c.dims); let lim = n.as_vec3(); let (mut near, mut far) = (f32::NEG_INFINITY, f32::INFINITY);
        for a in 0..3 { if self.d[a] == 0.0 { if q[a] < 0.0 || q[a] >= lim[a] { near = f32::INFINITY; } } else { let (x, y) = ((0.0 - self.o[a]) / self.d[a], (lim[a] - self.o[a]) / self.d[a]); near = near.max(x.min(y)); far = far.min(x.max(y)); } }
        if near >= far || t >= far { self.range = c.all; self.end = f32::INFINITY; return; } if t < near { self.range = c.all; self.end = near; return; }
        let mut i = IVec3::ZERO; let mut end = f32::INFINITY;
        for a in 0..3 { let (o, d) = (self.o[a], self.d[a]); let mut k = (q[a].floor() as i32).clamp(0, n[a] - 1); if d != 0.0 { let mut x = ((k + (d > 0.0) as i32) as f32 - o) / d; if x <= t { let next = k + if d > 0.0 { 1 } else { -1 }; if (0..n[a]).contains(&next) { k = next; } x = ((k + (d > 0.0) as i32) as f32 - o) / d; } if x > t { end = end.min(x); } } i[a] = k; }
        self.range = c.range[((i.z * n.y + i.y) * n.x + i.x) as usize]; self.end = if end.is_finite() { end } else { next_t(t) };
    }
}
/// Steps over all varying media of a stack: stretches with their joint bounds.
struct March<'a> { s: &'a Prepared, walks: Vec<Walk>, t: f32, end: f32 }
impl<'a> March<'a> {
    fn new(s: &'a Prepared, st: &Stack, r: &Ray, which: &dyn Fn(&Medium) -> bool) -> Self { Self { s, walks: st.iter().filter(|m| which(&s.media[*m as usize])).map(|m| Walk::new(&s.media[m as usize], s.media[m as usize].local(s, r.time), m, r)).collect(), t: r.tmin, end: r.tmax } }
    fn next(&mut self) -> Option<(f32, f32, [f32; 2])> {
        if self.t >= self.end { return None; } let (a, mut b, mut r) = (self.t, self.end, [0.0; 2]);
        for w in &mut self.walks { if w.end <= a { w.go(&self.s.media[w.m as usize].cells, a); } b = b.min(w.end); r[0] += w.range[0]; r[1] += w.range[1]; } self.t = b; Some((a, b, r))
    }
}

/// Equiangular sampling (Kulla and Fajardo 2012): `c` is the lamp's place.
#[derive(Clone, Copy)]
struct Fan { delta: f32, dist: f32, a: f32, b: f32, lo: f32, hi: f32 }
impl Fan {
    fn new(r: &Ray, c: Vec3) -> Option<Self> { let delta = (c - r.o).dot(r.d); let dist = (c - r.o - r.d * delta).length(); if dist <= 0.0 || !dist.is_finite() { return None; } Some(Self { delta, dist, a: (r.tmin - delta).atan2(dist), b: (r.tmax - delta).atan2(dist), lo: r.tmin, hi: r.tmax }) }
    fn sample(&self, u: f32) -> (f32, f32) { let w = self.b - self.a; if w < 1e-6 { return if self.hi.is_finite() && self.hi > self.lo { (mix(self.lo, self.hi, u), 1.0 / (self.hi - self.lo)) } else { (self.lo, 0.0) }; } let t = self.dist * mix(self.a, self.b, u).tan(); ((self.delta + t).clamp(self.lo, self.hi), self.dist / (w * (self.dist * self.dist + t * t))) }
    fn pdf(&self, t: f32) -> f32 { let w = self.b - self.a; if w < 1e-6 { return if self.hi > self.lo { 1.0 / (self.hi - self.lo) } else { 0.0 }; } let t = t - self.delta; self.dist / (w * (self.dist * self.dist + t * t)) }
}
/// How the lit point of a stretch is found.
#[derive(Clone, Copy)]
enum Aim { Distance(Option<Fan>), Fan { t: f32, pdf: f32, mis: bool } }
/// The light a stretch is lit by.
#[derive(Clone, Copy)]
struct Source { what: Pick, chance: f32, lo: f32, hi: f32, fan: Option<Fan> }
/// A point to be lit: distance, what arrives there and goes to the eye, before the phase function.
struct Lit { t: f32, thr: Vec3 }

const TINY: f32 = 1e-6;
/// Exponential distribution cut off at `len`: distance and density for each colour.
fn cut_exp(u: f32, s: f32, len: f32) -> f32 { if s * len < 1e-4 { return if len.is_finite() { u * len } else { 0.0 }; } let k = -(-s * len).exp_m1(); (-(-u * k).ln_1p() / s).min(len) }
fn cut_exp_pdf(t: f32, s: Vec3, len: f32) -> Vec3 { Vec3::from_array(std::array::from_fn(|i| if s[i] * len < 1e-4 { if len.is_finite() { 1.0 / len } else { 0.0 } } else { s[i] * (-s[i] * t).exp() / -(-s[i] * len).exp_m1() })) }
fn share(w: Vec3) -> Vec3 { let w = w.abs(); let s = w.element_sum(); if s > 0.0 && s.is_finite() { w / s } else { Vec3::splat(1.0 / 3.0) } }
fn channel(w: Vec3, u: &mut f32) -> usize { for i in 0..2 { if *u < w[i] { *u /= w[i]; return i; } *u = (*u - w[i]) / (1.0 - w[i]).max(1e-20); } 2 }
/// 1 - exp(-s len), and that over s.
fn faded(s: Vec3, len: f32) -> Vec3 { Vec3::from_array(std::array::from_fn(|i| if s[i] == 0.0 { len } else if s[i] * len < 1e-4 { len * (1.0 - 0.5 * s[i] * len) } else { -(-s[i] * len).exp_m1() / s[i] })) }

/// Memory of one thread.
#[derive(Default)]
pub struct Fog { tmp: Closures, sum: Closures, direct: Closures, scatter: Closures, many: Vec<Closures>, hits: Vec<Hit> }
fn keep_phases(from: &Closures, to: &mut Closures) { let n = from.count as usize; to.count = from.count; to.list[..n].copy_from_slice(&from.list[..n]); }

impl Prepared {
    pub(crate) fn volume_of(&self, st: &Stack) -> u32 { st.iter().next().map_or(NONE, |m| self.media[m as usize].inst) }
    /// Finds the cells of all varying media. `world`: a box around everything, for the world's.
    pub(crate) fn fill_media(&mut self) {
        let mut around = Aabb::EMPTY; for i in &self.insts { let b = i.bounds(); around.grow(b.lo); around.grow(b.hi); } if let Some(c) = &self.camera { around.grow(c.info().to_world.w_axis.truncate()); } if around.is_empty() { around = Aabb { lo: Vec3::splat(-1.0), hi: Vec3::splat(1.0) }; }
        let pad = (around.hi - around.lo).max_element() * 0.05 + 0.1; let around = Aabb { lo: around.lo - pad, hi: around.hi + pad };
        let cells: Vec<Cells> = self.media.iter().map(|m| if !m.varies { Cells::default() } else if m.inst == NONE { Cells::build(self, m, &around) } else { Cells::build(self, m, &self.insts[m.inst as usize].tree().bounds) }).collect(); for (m, c) in self.media.iter_mut().zip(cells) { m.cells = c; }
    }
    /// The volumes around a point.
    pub fn stack_at(&self, p: Vec3, time: f32) -> Stack {
        let mut st = Stack::default(); if self.media.is_empty() { return st; } if self.world_medium != NONE { st.enter(self.world_medium); } let mut left = vec![];
        if !self.media.iter().any(|m| m.inst != NONE && { let b = self.insts[m.inst as usize].bounds(); let q = p; q.cmpge(b.lo).all() && q.cmple(b.hi).all() }) { return st; }
        let mut hits: Vec<Found> = vec![]; intersect_all(&self.top, &|i| self.placed(i, see::CAMERA, time), &Ray { o: p, d: Vec3::Z, tmin: 0.0, tmax: f32::INFINITY, time }, |i, h| { if self.insts[i as usize].slot(h.prim).medium != NONE { hits.push(Found { t: h.t, u: h.u, v: h.v, inst: i, prim: h.prim, time }); } Reply::Ignore });
        hits.sort_by(|a, b| a.t.total_cmp(&b.t).then((a.inst, a.prim).cmp(&(b.inst, b.prim)))); for h in hits { let m = self.insts[h.inst as usize].slot(h.prim).medium; if self.leaving(&h, Vec3::Z) { if !left.contains(&h.inst) && !st.iter().any(|k| self.media[k as usize].inst == h.inst) { st.enter(m); } } else { left.push(h.inst); } } st
    }
    /// Whether the ray comes out of the object there.
    pub fn leaving(&self, h: &Found, d: Vec3) -> bool { let [a, b, c] = self.insts[h.inst as usize].world_tri(h.prim, h.time); let n = (b - a).cross(c - a); (n.dot(d) > 0.0) != self.insts[h.inst as usize].flipped }
    /// Coefficients at a point, all media together; `sum` gets their phase functions.
    fn coefs(&self, st: &Stack, h: &mut Hit, sum: &mut Closures, tmp: &mut Closures, which: &dyn Fn(&Medium) -> bool) -> Coef {
        let mut out = Coef::default(); let mut first = true;
        for m in st.iter().map(|m| &self.media[m as usize]).filter(|m| which(m)) {
            let c = eval(self, m, h, if first { &mut *sum } else { &mut *tmp }); out.t += c.t; out.s += c.s; out.e += c.e;
            if !first { for l in tmp.lobes() { let n = sum.count as usize; if n < sum.list.len() { sum.list[n] = *l; sum.count += 1; } } } first = false;
        }
        if first { sum.clear(); } out
    }
    /// Light that gets through the stack's volumes along `r`. An estimate where they vary (biased by nothing: Kettunen and others 2021).
    pub(crate) fn fade(&self, st: &Stack, r: &Ray, base: &Hit, rng: &Rng, f: &mut Fog) -> Vec3 {
        let mut h = Hit { time: r.time, flags: flag::SHADOW, ray_depth: base.ray_depth + 1, diffuse_depth: base.diffuse_depth, glossy_depth: base.glossy_depth, transmission_depth: base.transmission_depth, transparent_depth: base.transparent_depth, ..hit_at(r.o, r.d, 0, r.time) };
        let shown = |m: &Medium| m.inst == NONE || self.insts[m.inst as usize].visible & see::SHADOW != 0; let mut t = Vec3::ONE; let len = r.tmax - r.tmin; if len <= 0.0 { return t; }
        if st.iter().any(|m| { let m = &self.media[m as usize]; !m.varies && shown(m) }) { let c = self.coefs(st, &mut h, &mut f.sum, &mut f.tmp, &|m| !m.varies && shown(m)); t = Vec3::from_array(std::array::from_fn(|i| if c.t[i] == 0.0 { 1.0 } else { (-c.t[i] * len).exp() })); if t == Vec3::ZERO { return t; } }
        let mut march = March::new(self, st, r, &|m| m.varies && shown(m)); if march.walks.is_empty() { return t; } let mut q = *rng; q.scramble(0x8647ace4);
        let (mut from, mut acc) = (r.tmin, [f32::MAX, 0.0f32]);
        loop {
            // Whole stretches of about one step each.
            let Some((_, b, [lo, hi])) = march.next() else { break }; acc = [acc[0].min(lo), acc[1].max(hi)]; let range = acc[1] - acc[0]; let last = b >= r.tmax; if !last && range * (b - from) < 1.0 { continue; }
            if acc[1] == 0.0 { from = b; acc = [f32::MAX, 0.0]; if last { break; } continue; } if b.is_infinite() { return Vec3::ZERO; }
            t *= self.stretch(st, r, from, b, range, &mut h, &q, f, &shown); if max3(t.abs()) < TINY { return Vec3::ZERO; } q.next_bounce(); from = b; acc = [f32::MAX, 0.0]; if last { break; }
        }
        t
    }
    fn stretch(&self, st: &Stack, r: &Ray, a: f32, b: f32, range: f32, h: &mut Hit, q: &Rng, f: &mut Fog, shown: &dyn Fn(&Medium) -> bool) -> Vec3 {
        let len = b - a; let k = ((range * len).round() as usize).clamp(1, 1024); let r2 = q.get2(dim::FADE); const R: f32 = 0.9;
        // How far the correction goes: 2^n estimates with chance R (1 - R)^n.
        let mut n = 0u32; let mut u = r2.x; let mut pmf = R; if range > 0.0 { while u >= R && n < 4 { u = (u - R) / (1.0 - R); n += 1; pmf *= 1.0 - R; } if n == 4 { pmf = (1.0 - R).powi(4); } } let n = 1usize << n;
        let count = n * k; let step = len / count as f32; f.hits.clear(); for i in 0..count { h.position = r.o + r.d * (a + (r2.y + i as f32) * step).min(b); f.hits.push(*h); } let mut sig = vec![Vec3::ZERO; count]; f.many.resize(64.max(f.many.len()), Closures::default());
        for m in st.iter().map(|m| &self.media[m as usize]).filter(|m| m.varies && shown(m)) {
            let host = Inside { base: Shading::new(self, &[]), m }; host.base.shader.set(m.shader); for h in &mut f.hits { h.instance = m.inst; }
            for (h, o) in f.hits.chunks(64).zip(sig.chunks_mut(64)) { xen_shade::eval_batch(&self.shaders[m.shader as usize].program, h, &host, &mut f.many[..h.len()]); for (o, c) in o.iter_mut().zip(&f.many) { *o += finite(c.transparent * m.scale); } }
        }
        let e = |v: Vec3| Vec3::new((-v.x).exp(), (-v.y).exp(), (-v.z).exp()); let sum = |s: usize, by: usize| sig.iter().skip(s).step_by(by).sum::<Vec3>() * (step * by as f32); if n == 1 { return e(sum(0, 1)); }
        let all = (0..n).map(|i| e(sum(i, n))).sum::<Vec3>() / n as f32; all + (e(sum(0, 1)) - (e(sum(0, 2)) + e(sum(1, 2))) * 0.5) / pmf
    }
}

impl Path { /// Random numbers of this stretch.
    fn leg_rng(&self) -> Rng { let mut r = self.rng; if self.leg > 0 { r.scramble(self.leg.wrapping_mul(0x9e37_79b9)); } r } }
impl Tracer<'_> {
    /// The lamp chosen for a stretch, the part of it that it can light, and its place when it is near enough to aim at.
    fn source(&self, rng: &Rng, r: &Ray, method: Method) -> Option<Source> {
        let s = self.scene; if s.lights.is_empty() { return None; } let q = rng.get3(dim::FOG_LIGHT); let (what, chance) = s.lights.pick_along(r.o, r.d, r.tmin, r.tmax, q.z)?; if chance <= 0.0 { return None; } let (mut lo, mut hi) = (r.tmin, r.tmax);
        let at = match what {
            Pick::Local(e) if e < s.local_lamps.len() => { let l = &s.lamps[s.local_lamps[e] as usize]; if l.visible & see::VOLUME == 0 { return None; } (lo, hi) = l.reach(r.o, r.d, lo, hi)?; Some(match &l.shape { Shape::Area { u, v, lu, lv, round, .. } => if *round { let d = disk(Vec2::new(q.x, q.y)) * 0.5; l.co + *u * (d.x * lu) + *v * (d.y * lv) } else { l.co + *u * ((q.x - 0.5) * lu) + *v * ((q.y - 0.5) * lv) }, _ => l.co }) }
            Pick::Local(e) => { let g = s.glows[e - s.local_lamps.len()]; let t = s.insts[g.inst as usize].world_tri(g.prim, r.time); let k = q.x.sqrt(); Some(crate::geom::blend(t[0], t[1], t[2], k * (1.0 - q.y), k * q.y)) }
            Pick::Distant(_) => None,
        };
        let fan = at.filter(|_| method != Method::Distance).and_then(|c| Fan::new(&Ray { tmin: lo, tmax: hi, ..*r }, c)); Some(Source { what, chance, lo, hi, fan })
    }
    /// Takes a path through the volumes it is in, up to `end`. `through`: it is to end soon and only loses light and picks up glow.
    pub(crate) fn fog(&self, p: &mut Path, end: f32, through: bool, t: &mut Tile, w: &mut Scratch) -> Event {
        let s = self.scene; let r = Ray { tmax: end, ..p.ray }; if r.tmax <= r.tmin { return Event::Passed; } let st = p.inside; let mut mixed = [false; 2]; let mut varies = false; for m in st.iter() { let m = &s.media[m as usize]; mixed[0] |= m.method != Method::Equiangular; mixed[1] |= m.method != Method::Distance; varies |= m.varies; }
        let method = match mixed { [true, false] => Method::Distance, [false, true] => Method::Equiangular, _ => Method::Both }; let mut h = hit_at(r.o, r.d, 0, r.time); p.mark(&mut h, self.opt); let rng = p.leg_rng(); let q = rng.get3(dim::FOG_AIM);
        let src = if through { None } else { self.source(&rng, &r, method) }; let fan = src.and_then(|s| s.fan);
        let aim = match (fan, method) { (Some(f), Method::Equiangular) => { let (t, pdf) = f.sample(q.x); Aim::Fan { t, pdf, mis: false } } (Some(f), Method::Both) if q.y < 0.5 => { let (t, pdf) = f.sample(q.x); Aim::Fan { t, pdf, mis: true } } (f, _) => Aim::Distance(f) };
        let mut f = std::mem::take(&mut w.fog); let before = *p; let (event, lit) = if varies { self.fog_uneven(p, &r, through, aim, h, &mut f, t) } else { self.fog_even(p, &r, src, through, aim, h, q, &mut f, t) };
        if let (Some(l), Some(src)) = (lit, src) { self.fog_lit(&before, &r, &l, &src, &f.direct, &h, t, w); }
        if event == Event::Scattered { self.fog_turn(p, &r, &f.scatter); } w.fog = f; event
    }
    fn glow_in(&self, p: &Path, t: &mut Tile, e: Vec3) { if e != Vec3::ZERO { let e = self.add(p, t, e, p.bounce <= 1); let g = p.inside.iter().next().map_or(NO_SET, |m| self.scene.media[m as usize].group); self.note(p, t, e, Seen::Glow, g); } }
    fn fog_even(&self, p: &mut Path, r: &Ray, src: Option<Source>, through: bool, aim: Aim, mut h: Hit, q: Vec3, f: &mut Fog, t: &mut Tile) -> (Event, Option<Lit>) {
        let s = self.scene; let len = r.tmax - r.tmin; let c = s.coefs(&p.inside, &mut h, &mut f.scatter, &mut f.tmp, &|_| true); let exp = |t: f32| Vec3::from_array(std::array::from_fn(|i| if c.t[i] == 0.0 { 1.0 } else { (-c.t[i] * t).exp() }));
        if c.e != Vec3::ZERO { let k = faded(c.t, len); let k = Vec3::select(c.e.cmpeq(Vec3::ZERO), Vec3::ZERO, k); self.glow_in(p, t, p.thr * c.e * k); }
        let tr = exp(len); if through || c.s == Vec3::ZERO { p.thr *= tr; return (if p.thr.abs().max_element() < TINY { Event::Ended } else { Event::Passed }, None); }
        let albedo = Vec3::from_array(std::array::from_fn(|i| if c.t[i] > 0.0 { (c.s[i] / c.t[i]).min(1.0) } else { 0.0 })); keep_phases(&f.scatter, &mut f.direct);
        // The lit point. Its density by distance is the same whichever way it was found.
        let start = p.thr; let by_colour = share(start * albedo); let density = |t: f32, w: Vec3| cut_exp_pdf(t, c.t, len).dot(w);
        let lit = src.and_then(|s| { let (skip, len) = (s.lo - r.tmin, s.hi - s.lo); let density = |x: f32| cut_exp_pdf(x - skip, c.t, len).dot(by_colour); let (x, k) = match aim { Aim::Fan { t, pdf, mis } => { let x = t - r.tmin; let d = if mis { 2.0 * power_heuristic(pdf, density(x)) } else { 1.0 }; (x, if pdf > 1e-8 { d / pdf } else { 0.0 }) }
            Aim::Distance(fan) => { let mut u = q.x; let i = channel(by_colour, &mut u); let x = skip + cut_exp(u, c.t[i], len); let pdf = density(x); (x, if pdf > 0.0 { fan.map_or(1.0, |f| 2.0 * power_heuristic(pdf, f.pdf(r.tmin + x))) / pdf } else { 0.0 }) } };
            // Without a lamp to aim at, both ways are the same: no weights.
            let thr = start * c.s * exp(x) * k / p.keep; (thr != Vec3::ZERO && thr.is_finite()).then_some(Lit { t: r.tmin + x, thr }) });
        let (sc, ps) = (albedo * (Vec3::ONE - tr), start.abs()); let chance = (ps * sc).element_sum() / (ps * (sc + tr)).element_sum().max(1e-30); let mut u = p.leg_rng().get3(dim::FOG_SCATTER);
        if u.x < chance {
            let w = share(ps * sc); let i = channel(w, &mut u.y); let x = cut_exp(u.y, c.t[i], len); let pdf = density(x, w) * chance; if pdf <= 0.0 { return (Event::Ended, lit); }
            self.fog_features(p, t, albedo * (Vec3::ONE - tr)); p.thr = start * c.s * exp(x) / (pdf * p.keep); p.ray.tmin = r.tmin + x; (Event::Scattered, lit)
        } else { p.thr = start * tr / (1.0 - chance); (if p.thr.abs().max_element() == 0.0 { Event::Ended } else { Event::Passed }, lit) }
    }
    /// The denoiser sees a volume as a surface of its scattering colour.
    fn fog_features(&self, p: &mut Path, t: &mut Tile, albedo: Vec3) { if p.has(f::FEATURES) && let Some(e) = t.extra.get_mut(p.px as usize) { let a = finite(p.feature * albedo); e.albedo += a; if p.half { e.albedo_half += a; } p.flags &= !f::FEATURES; } }
    fn fog_uneven(&self, p: &mut Path, r: &Ray, through: bool, aim: Aim, mut h: Hit, fo: &mut Fog, tile: &mut Tile) -> (Event, Option<Lit>) {
        let s = self.scene; let st = p.inside; let mut even = Coef::default(); if st.iter().any(|m| !s.media[m as usize].varies) { even = s.coefs(&st, &mut h, &mut fo.sum, &mut fo.tmp, &|m| !m.varies); } let even_top = max3(even.t).max(max3(even.e));
        let mut march = March::new(s, &st, r, &|m| m.varies); let mut q = p.leg_rng(); q.scramble(0x3c6ef372); let begin = max3(p.thr.abs()); let (mut thr, mut trans, mut glow, mut albedo) = (p.thr, 1.0f32, Vec3::ZERO, Vec3::ZERO); let mut lit: Option<Lit> = None; let mut fan_at: Option<(Vec3, f32, f32)> = None; let mut out: Option<(f32, Vec3)> = None;
        let (fan_t, fan_pdf, fan_mis) = match aim { Aim::Fan { t, pdf, mis } => (t, pdf, mis), _ => (f32::NAN, 0.0, false) }; let mut waiting = fan_pdf > 1e-8 && fan_mis; let mut u = q.get3(dim::FOG_AIM); let mut depth = -(1.0 - u.x).ln(); let mut steps = 0; let mut dead = false;
        'way: while let Some((a, b, [_, hi])) = march.next() {
            let m = hi + even_top; let mut at = a; if m == 0.0 { if waiting && fan_t < b { waiting = false; } if out.is_some() && !waiting { break; } continue; }
            loop {
                let next = at + depth / m; if waiting && fan_t < next.min(b) { waiting = false; fan_at = Some((thr * trans, trans * m, m)); if out.is_some() { break 'way; } }
                if next >= b { depth -= (b - at) * m; depth = depth.max(0.0); break; } at = next; steps += 1; if steps > 4096 { dead = true; break 'way; }
                // Little is left: go on with a chance only.
                let left = max3(thr.abs()) / begin.max(1e-30); if left < 0.05 { let k = left * 20.0; if u.z >= k { dead = true; break 'way; } thr /= k; }
                h.position = r.o + r.d * at; let c = s.coefs(&st, &mut h, &mut fo.sum, &mut fo.tmp, &|_| true); let null = Vec3::splat(m) - c.t; thr /= m; if out.is_none() { glow += thr * c.e; }
                if c.s == Vec3::ZERO || through { thr *= null; }
                else {
                    if out.is_none() { albedo += thr * c.s; }
                    // Which colour decides: those that scatter much and still matter.
                    let al = Vec3::from_array(std::array::from_fn(|i| if c.t[i] > 0.0 { c.s[i] / c.t[i] } else { 1.0 })); let w = share(al * thr); let ps = (safe_div(c.s, c.s + null.abs()).dot(w)).clamp(0.0, 1.0);
                    if out.is_none() && u.y < ps {
                        out = Some((at, thr * c.s / ps)); keep_phases(&fo.sum, &mut fo.scatter);
                        if let Aim::Distance(fan) = aim { keep_phases(&fo.sum, &mut fo.direct); let pdf = trans * ps * m; lit = Some(Lit { t: at, thr: thr * c.s / ps * fan.map_or(1.0, |f| 2.0 * power_heuristic(pdf, f.pdf(at))) }); }
                        if !waiting { break 'way; }
                    }
                    thr *= if ps < 1.0 { null / (1.0 - ps) } else { Vec3::ZERO }; trans *= 1.0 - ps;
                }
                if thr == Vec3::ZERO { dead = true; break 'way; } q.next_bounce(); u = q.get3(dim::FOG_AIM); depth = -(1.0 - u.x).ln();
            }
        }
        self.glow_in(p, tile, glow);
        if let Aim::Fan { t: x, pdf, mis } = aim && pdf > 1e-8 && !through {
            // What arrives there: from the way just gone, or worked out on its own.
            let got = if mis { fan_at.map(|(l, d, m)| (l, d, m)) } else { let l = s.fade(&st, &Ray { tmax: x, ..*r }, &h, &p.leg_rng(), fo); Some((p.thr * l, 0.0, 0.0)) };
            if let Some((l, d, m)) = got && l != Vec3::ZERO {
                h.position = r.o + r.d * x; let c = s.coefs(&st, &mut h, &mut fo.direct, &mut fo.tmp, &|_| true);
                if c.s != Vec3::ZERO { let k = if mis { let null = (Vec3::splat(m) - c.t).abs(); let al = Vec3::from_array(std::array::from_fn(|i| if c.t[i] > 0.0 { c.s[i] / c.t[i] } else { 1.0 })); 2.0 * power_heuristic(pdf, d * safe_div(c.s, c.s + null).dot(share(al * l))) } else { 1.0 }; lit = Some(Lit { t: x, thr: l * c.s * (k / pdf) }); }
            }
        }
        if let Some(l) = &mut lit { l.thr /= p.keep; } let lit = lit.filter(|l| l.thr != Vec3::ZERO && l.thr.is_finite());
        match out { Some((x, thr)) => { self.fog_features(p, tile, safe_div(albedo, p.thr)); p.thr = thr / p.keep; p.ray.tmin = x; if !p.thr.is_finite() { return (Event::Ended, lit); } (Event::Scattered, lit) } None if dead || !thr.is_finite() => (Event::Ended, lit), None => { p.thr = thr; (Event::Passed, lit) } }
    }
    /// One lamp's light on a point in the volume.
    fn fog_lit(&self, p: &Path, r: &Ray, l: &Lit, src: &Source, phases: &Closures, h: &Hit, t: &mut Tile, w: &mut Scratch) {
        let s = self.scene; if phases.count == 0 || l.t < src.lo || l.t > src.hi { return; } let at = r.o + r.d * l.t; let q = p.leg_rng().get3(dim::LIGHT); let Some(g) = self.light_from(p, at, Vec3::ZERO, true, (NONE, NONE), src.what, Vec2::new(q.x, q.y), w) else { return }; if g.mask & see::VOLUME == 0 || !s.lit_by(s.volume_of(&p.inside), g.from.lights) { return; }
        let ph = bsdf::phase_eval(phases, r.d.dot(g.d)); 
        // The weights only have to add up with those of bounced rays that find the lamp: both use the chance it has at this very point.
        let k = if g.meets { power_heuristic(g.pdf * s.lights.chance(at, Vec3::ZERO, true, src.what), ph) } else { 1.0 }; let v = l.thr * g.light * (ph * k / (g.pdf * src.chance)); if v == Vec3::ZERO || !v.is_finite() { return; }
        w.shades = g.from.shades; let mut h = *h; h.position = at; let v = if g.shadow { let vis = if p.has(f::CATCHER_PASS) { see::SHADOW << see::CATCHER_SHIFT } else { see::SHADOW }; v * s.transmittance(&Ray { o: at, d: g.d, tmin: 0.0, tmax: g.dist, time: r.time }, vis, (NONE, NONE), g.lit, self.opt.transparent_bounces.saturating_sub(p.transparent), &h, p.dp, &p.inside, &p.rng, w) } else { v }; w.shades = NO_SET; if v != Vec3::ZERO { let v = self.add(p, t, v, p.bounce == 0); self.fog_note(p, t, v, g.from.group); }
    }
    /// A new direction from the phase functions, at `p.ray.tmin` along the ray.
    fn fog_turn(&self, p: &mut Path, r: &Ray, phases: &Closures) {
        let q = p.rng.get3(dim::BSDF); let Some((c, pdf)) = bsdf::phase_sample(phases, q.x, q.z) else { p.thr = Vec3::ZERO; return }; let (a, b) = ortho(r.d); let (sn, cs) = (std::f32::consts::TAU * q.y).sin_cos(); let si = safe_sqrt(1.0 - c * c); let d = (a * (si * cs) + b * (si * sn) + r.d * c).normalize(); let x = p.ray.tmin; let o = self.opt;
        p.dp += x * p.dd; p.leg = 0; p.odds = 1.0; p.from = r.o + r.d * x; p.ray = Ray { o: p.from, d, tmin: 0.0, tmax: f32::INFINITY, time: r.time }; p.on = (NONE, NONE); p.lamp = NONE; p.pdf = pdf; p.min_pdf = p.min_pdf.min(pdf); p.normal = Vec3::ZERO; p.rng.next_bounce();
        if p.lobe == 0 { p.lobe = 2; } p.last = self.scene.volume_of(&p.inside);
        p.bounce += 1; p.volume += 1; p.flags = p.flags & !(f::REFLECT | f::SINGULAR | f::PASSED | f::NO_MIS | f::BACKGROUND) | f::THROUGH; p.see = see::VOLUME; if p.bounce > o.max_bounces || p.volume > o.volume_bounces { p.flags |= f::END; }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stacks_keep_order_and_ignore_doubles() {
        let mut s = Stack::default(); s.enter(3); s.enter(5); s.enter(3); assert_eq!(s.iter().collect::<Vec<_>>(), [3, 5]); s.exit(3); assert_eq!(s.iter().collect::<Vec<_>>(), [5]); s.exit(9); s.exit(5); assert!(s.is_empty());
    }
    #[test]
    fn fans_and_distances_integrate_to_one() {
        let r = Ray { o: Vec3::ZERO, d: Vec3::X, tmin: 0.5, tmax: 4.0, time: 0.0 }; let f = Fan::new(&r, Vec3::new(2.0, 0.3, 0.0)).unwrap(); let n = 200_000; let (mut a, mut b) = (0.0f64, 0.0f64);
        for i in 0..n { let u = (i as f32 + 0.5) / n as f32; let x = mix(0.5, 4.0, u); a += f.pdf(x) as f64 * 3.5 / n as f64; b += cut_exp_pdf(x - 0.5, Vec3::splat(1.3), 3.5).x as f64 * 3.5 / n as f64; }
        assert!((a - 1.0).abs() < 1e-3 && (b - 1.0).abs() < 1e-3, "{a} {b}"); let (t, p) = f.sample(0.3); assert!((f.pdf(t) / p - 1.0).abs() < 1e-3); assert!((cut_exp(0.999_999, 1.3, 3.5) - 3.5).abs() < 1e-2);
    }
    #[test]
    fn walks_cover_every_cell_once() {
        let mut m = Medium { inst: NONE, shader: 0, fields: vec![], varies: true, method: Method::Both, scale: 1.0, to_local: Affine3A::IDENTITY, cells: Cells { lo: Vec3::ZERO, scale: Vec3::ONE, dims: [4, 4, 4], range: (0..64).map(|i| [0.0, i as f32]).collect(), all: [0.0, 99.0] }, group: NO_SET }; m.cells.all = [0.0, 99.0];
        let r = Ray { o: Vec3::new(-1.0, 0.5, 0.5), d: Vec3::X, tmin: 0.0, tmax: 10.0, time: 0.0 }; let mut w = Walk::new(&m, Affine3A::IDENTITY, 0, &r); let mut got = vec![]; let mut t = 0.0; while t < 10.0 { w.go(&m.cells, t); got.push((t, w.range[1])); t = w.end; } assert_eq!(got, [(0.0, 99.0), (1.0, 0.0), (2.0, 1.0), (3.0, 2.0), (4.0, 3.0), (5.0, 99.0)]);
    }
}

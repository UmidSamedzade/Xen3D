//! Strokes: a row of dabs, each copied by symmetry, that move what lies under them. The laws of the brushes were measured on Blender 5.2.1 (see tests).
use crate::{brush::*, deform, surf::*};
use rayon::prelude::*;
use std::collections::HashMap;
use xen_core::*;

/// One place of a stroke. As a dab it is used as it is; see [`resample`] for evenly spaced dabs.
#[derive(Clone, Copy, Debug)]
pub struct Point { pub co: Vec3, pub pressure: f32, /// Times the brush's radius.
    pub scale: f32, /// Times the brush's strength.
    pub gain: f32 }
impl Point { pub fn at(co: Vec3) -> Self { Self { co, pressure: 1.0, scale: 1.0, gain: 1.0 } } }

/// What a mesh has for sculpting beside its shape. Empty where it has none.
#[derive(Clone, Debug, Default)]
pub struct Layers {
    pub mask: Vec<f32>, pub hide: Vec<bool>, /// A face.
    pub sets: Vec<i32>, pub color: Vec<[f32; 4]>, /// The shape without multires detail, for the two brushes about it.
    pub limit: Vec<Vec3>, /// Where a persistent layer brush starts from: places, normals, height so far.
    pub base: Option<(Vec<Vec3>, Vec<Vec3>, Vec<f32>)>, pub sets_changed: bool, pub mask_changed: bool, pub color_changed: bool,
}

/// State of one symmetric copy over the whole stroke.
#[derive(Default)]
pub(crate) struct Pass {
    pub start: Vec3, pub last: Vec3, pub normal: Option<Vec3>, pub center: Option<Vec3>, pub held: Vec<(u32, f32)>, pub moved: Vec3, pub angle: f32, pub turn: Option<Vec3>, pub tilt: f32, pub presses: Vec<f32>, pub trail: Option<Vec3>, pub color: Option<[f32; 4]>,
    pub pose: Option<deform::Pose>, pub rim: Option<deform::Rim>, pub cloth: Option<crate::cloth::Cloth>,
}
pub struct Stroke<'a> { pub brush: &'a Brush, pub sym: &'a Symmetry, pub auto: &'a Auto, pub texture: Option<TexFn<'a>>, pub targets: &'a [Surf], /// Put each place on the surface first.
    pub snap: bool }
/// One dab of one copy, ready to be used.
#[derive(Clone, Copy)]
pub(crate) struct Dab { pub at: Vec3, pub r: f32, pub p: f32, /// Strength with everything but falloff.
    pub a: f32, pub delta: Vec3, pub view: Vec3, pub first: bool, pub keep: f32 }

/// Evenly spaced dabs along a line of places. `spacing` is a share of the diameter; `attenuate` weakens dabs that overlap, so that the result depends less on the spacing.
pub fn resample(pts: &[Point], b: &Brush, spacing: f32, attenuate: bool) -> Vec<Point> {
    if pts.len() < 2 || spacing <= 0.0 { return pts.to_vec(); }
    let step = |p: &Point| (2.0 * b.radius * p.scale * if b.pressure_size { p.pressure } else { 1.0 } * spacing).max(b.radius * 1e-3);
    let mut out = vec![pts[0]]; let mut left = step(&pts[0]);
    for w in pts.windows(2) {
        let l = w[0].co.distance(w[1].co); let mut t = 0.0;
        while l - t >= left && out.len() < 1_000_000 {
            t += left; let k = t / l; let m = |a: f32, b: f32| a + (b - a) * k;
            let p = Point { co: w[0].co.lerp(w[1].co, k), pressure: m(w[0].pressure, w[1].pressure), scale: m(w[0].scale, w[1].scale), gain: m(w[0].gain, w[1].gain) }; left = step(&p); out.push(p);
        }
        left -= l - t;
    }
    if attenuate {
        let s = 2.0 * spacing; let g = |t: f32| b.falloff.at(harden(t, b.hardness)); let n = (1.0 / s).ceil().min(1e4) as i32 + 1;
        let sum = (0..16).map(|i| (-n..=n).map(|k| g((s * (i as f32 / 16.0 + k as f32)).abs())).sum::<f32>()).fold(1.0, f32::max); for p in &mut out { p.gain /= sum; }
    }
    out
}
/// Numbers that look random and are the same each time.
pub(crate) fn hash(i: u64) -> f32 { let mut x = i.wrapping_add(1).wrapping_mul(0x9e37_79b9_7f4a_7c15); x = (x ^ x >> 30).wrapping_mul(0xbf58_476d_1ce4_e5b9); x = (x ^ x >> 27).wrapping_mul(0x94d0_49bb_1331_11eb); ((x ^ x >> 31) >> 40) as f32 / (1u64 << 24) as f32 }

pub(crate) struct Ctx<'a, 'b> { pub s: &'b Stroke<'a>, pub l: &'b mut Layers, pub auto: Option<Vec<f32>>, pub height: HashMap<u32, f32>, pub count: u64, pub new_set: i32, pub first_normal: Vec3 }
impl Ctx<'_, '_> {
    fn hidden(&self, v: u32) -> bool { self.l.hide.get(v as usize).copied().unwrap_or(false) }
    /// The share of a dab that vertex `v` takes, without distance.
    pub fn open(&self, s: &Surf, v: u32, d: &Dab) -> f32 {
        let i = v as usize; let b = self.s.brush; if self.hidden(v) { return 0.0; } let mut f = if b.kind == Kind::Mask { 1.0 } else { 1.0 - self.l.mask.get(i).copied().unwrap_or(0.0) };
        if let Some(a) = &self.auto { f *= a[i]; } if f <= 0.0 { return 0.0; }
        if b.front_only { f *= s.nor[i].dot(d.view).max(0.0); } if let Some(l) = b.front_limit { f *= within_angle(s.nor[i], d.view, l); }
        if let Some(l) = self.s.auto.start_normal { f *= within_angle(s.orig_nor[i], self.first_normal, l); } if let Some(l) = self.s.auto.view_normal { f *= within_angle(s.orig_nor[i], d.view, l); } f
    }
    fn at_dist(&self, p: Vec3, c: Vec3, d: &Dab) -> Option<f32> {
        let b = self.s.brush; let v = p - c; let q = if b.projected { (v - d.view * v.dot(d.view)).length() } else { v.length() } / d.r;
        (q < 1.0).then(|| b.falloff.at(harden(q, if b.pressure_hardness { b.hardness * d.p } else { b.hardness })))
    }
    /// Everything under the brush at `c` with its share. `n` is the plane that a texture lies in.
    pub fn gather(&self, s: &Surf, c: Vec3, d: &Dab, orig: bool, n: Option<Vec3>) -> Vec<(u32, f32)> {
        let q = if orig { &s.orig } else { &s.pos }; let leaves = if self.s.brush.projected { s.along(c, d.view, d.r) } else { s.leaves(|lo, hi| (lo - c).max(c - hi).max(Vec3::ZERO).length_squared() <= d.r * d.r) };
        s.over(&leaves, |v| { let p = q[v as usize]; let mut f = self.at_dist(p, c, d)?; f *= self.open(s, v, d); if f != 0.0 && let Some(t) = self.s.texture { f *= self.tex(t, p, c, d, n)[3]; } (f != 0.0).then_some(f) })
    }
    pub fn tex(&self, t: TexFn, p: Vec3, c: Vec3, d: &Dab, n: Option<Vec3>) -> [f32; 4] {
        let b = self.s.brush; let v = (p - c) / d.r; let (x, y) = plane_axes(match (b.map, n) { (MapMode::AreaPlane, Some(n)) => n, _ => d.view }); let k = self.count * 3;
        let mut a = b.tex_angle; if b.tex_random > 0.0 { a += b.tex_random * (hash(k) - 0.5); } if b.tex_rake && d.delta != Vec3::ZERO { a += d.delta.dot(y).atan2(d.delta.dot(x)); }
        let turn = |v: Vec3| { let (u, w) = (v.dot(x), v.dot(y)); let (s, c) = a.sin_cos(); Vec3::new(c * u + s * w, c * w - s * u, 0.0) };
        let q = match b.map { MapMode::Solid => p, MapMode::Tiled => turn(p), MapMode::Random => turn(v) + Vec3::new(hash(k + 1), hash(k + 2), 0.0) * 2.0 - 1.0, _ => turn(v) };
        let mut o = t(q * b.tex_scale + b.tex_offset); o[3] += b.tex_bias; o
    }
    /// The normal under a dab: those of vertices within, front ones before those that look away.
    pub fn normal(&self, s: &Surf, d: &Dab, orig: bool) -> Vec3 {
        let b = self.s.brush; match b.sculpt_plane { SculptPlane::X => return Vec3::X, SculptPlane::Y => return Vec3::Y, SculptPlane::Z => return Vec3::Z, SculptPlane::View => return d.view, SculptPlane::Area => {} }
        let r = d.r * b.normal_radius.max(0.01); let (q, n) = if orig { (&s.orig, &s.orig_nor) } else { (&s.pos, &s.nor) }; let mut sum = [DVec3::ZERO; 2];
        for (_, (k, n)) in s.near(d.at, r, |v| { let t = q[v as usize].distance(d.at) / r; (t < 1.0 && !self.hidden(v)).then(|| (smooth(1.0 - t), n[v as usize])) }) { sum[(n.dot(d.view) <= 0.0) as usize] += (n * k).as_dvec3(); }
        for x in sum { let u = x.normalize_or_zero(); if u != DVec3::ZERO { return u.as_vec3(); } } s.nearest(d.at, orig).map_or(d.view, |h| s.face_normal(h.face))
    }
    /// The middle of the surface under a dab; vertices count more towards the edge, the dab's own place in the middle.
    pub fn center(&self, s: &Surf, d: &Dab, orig: bool, share: f32) -> Vec3 {
        let r = d.r * share.max(0.01); let (q, n) = if orig { (&s.orig, &s.orig_nor) } else { (&s.pos, &s.nor) }; let mut sum = [(DVec3::ZERO, 0u32); 2];
        for (_, (p, n)) in s.near(d.at, r, |v| { let p = q[v as usize]; let t = p.distance(d.at) / r; (t < 1.0 && !self.hidden(v)).then(|| (d.at.lerp(p, smooth(t)), n[v as usize])) }) { let x = &mut sum[(n.dot(d.view) <= 0.0) as usize]; x.0 += p.as_dvec3(); x.1 += 1; }
        for (p, k) in sum { if k > 0 { return (p / k as f64).as_vec3(); } } d.at
    }
}
/// How far out a place is on a tip that is a square with round corners, with half sides of 1; None outside.
fn on_tip(u: f32, w: f32, round: f32) -> Option<f32> { if u >= 1.0 || w >= 1.0 { return None; } let flat = 1.0 - round; Some(if round <= 0.0 || u <= flat && w <= flat { 0.0 } else if u > flat && w > flat { (u - flat).hypot(w - flat) / round } else { (u.max(w) - flat) / round }) }
pub(crate) fn plane_axes(n: Vec3) -> (Vec3, Vec3) { let x = if n.z.abs() < 0.999 { Vec3::Z.cross(n).normalize() } else { Vec3::X * n.z.signum() }; (x, n.cross(x)) }
pub(crate) fn unit_or(v: Vec3, o: Vec3) -> Vec3 { let u = v.normalize_or_zero(); if u == Vec3::ZERO { o } else { u } }

/// One round of smoothing: the mean of the neighbours, on an open edge only of those on it; ends of a strip and loose vertices stay.
pub fn mean(s: &Surf, v: u32) -> Vec3 {
    let r = s.topo.ring(v); let p = s.pos[v as usize]; if r.len() < 3 { return p; } let edge = s.topo.open(v); let (mut o, mut n) = (Vec3::ZERO, 0); for w in &r { if !edge || s.topo.open(*w) { o += s.pos[*w as usize]; n += 1; } } if n == 0 { p } else { o / n as f32 }
}
/// Smooths by `k` rounds, the last one in part; below 0 it sharpens.
pub(crate) fn smooth_by(s: &mut Surf, on: &[(u32, f32)], k: f32) {
    let mut left = k.abs().min(64.0); while left > 1e-6 { let w = left.min(1.0) * k.signum(); left -= 1.0; let new: Vec<(u32, Vec3)> = on.par_iter().with_min_len(512).map(|(v, f)| { let p = s.pos[*v as usize]; (*v, p + (mean(s, *v) - p) * (f * w)) }).collect(); s.put(&new); }
}
/// Vollmer, Mencl and Mueller, Improved Laplacian Smoothing of Noisy Surface Meshes (1999): pushes back towards the first shape so that volume stays.
pub(crate) fn smooth_surface(s: &mut Surf, on: &[(u32, f32)], k: f32, alpha: f32, beta: f32, rounds: u32) {
    let index: HashMap<u32, usize> = on.iter().enumerate().map(|(i, x)| (x.0, i)).collect();
    for _ in 0..rounds {
        let q: Vec<(Vec3, Vec3)> = on.par_iter().with_min_len(512).map(|(v, _)| { let i = *v as usize; let q = mean(s, *v); (q, q - (s.orig[i] * alpha + s.pos[i] * (1.0 - alpha))) }).collect();
        let new: Vec<(u32, Vec3)> = on.par_iter().with_min_len(512).enumerate().map(|(i, (v, f))| {
            let p = s.pos[*v as usize]; let edge = s.topo.open(*v); let (mut m, mut n) = (Vec3::ZERO, 0); for w in s.topo.ring(*v) { if edge && !s.topo.open(w) { continue; } if let Some(j) = index.get(&w) { m += q[*j].1; } n += 1; }
            (*v, p + (q[i].0 - (q[i].1 * beta + m / n.max(1) as f32 * (1.0 - beta)) - p) * (k * f).clamp(0.0, 1.0))
        }).collect(); s.put(&new);
    }
}

/// Told of each dab's place and radius; may change the surface's triangles there.
pub type Before<'a> = &'a mut dyn FnMut(&mut Surf, &mut Layers, Vec3, f32) -> Result<()>;
/// Runs a stroke whose points are the dabs. Returns the vertices it moved.
pub fn run(surf: &mut Surf, l: &mut Layers, st: &Stroke, dabs: &[Point]) -> Result<Vec<u32>> { run_with(surf, l, st, dabs, &mut |_, _, _, _| Ok(())) }
pub fn run_with(surf: &mut Surf, l: &mut Layers, st: &Stroke, dabs: &[Point], before: Before) -> Result<Vec<u32>> {
    let b = st.brush; b.check()?; if dabs.is_empty() || surf.is_empty() { return Ok(vec![]); }
    if let Some(p) = dabs.iter().find(|p| !p.co.is_finite() || !p.pressure.is_finite() || !p.scale.is_finite() || !p.gain.is_finite()) { return Err(XenError::invalid(format!("a stroke point is not a number: {:?}", p.co))); }
    if matches!(b.kind, Kind::Paint | Kind::Smear | Kind::Blur) && l.color.len() != surf.len() { return Err(XenError::invalid("this brush paints colours, and the mesh has no colour attribute on its vertices")); }
    if matches!(b.kind, Kind::DisplacementEraser | Kind::DisplacementSmear) && l.limit.len() != surf.len() { return Err(XenError::invalid(format!("{} works on multires detail; the object needs a Multires modifier with levels", b.kind.name()))); }
    if b.kind == Kind::SceneProject && st.targets.is_empty() { return Err(XenError::invalid("SCENE_PROJECT needs another mesh to project onto")); }
    if b.kind == Kind::Mask && l.mask.is_empty() { l.mask = vec![0.0; surf.len()]; } if b.kind == Kind::FaceSets && l.sets.is_empty() { l.sets = vec![1; surf.topo.faces_len()]; }
    if b.persistent && l.base.is_none() && b.kind == Kind::Layer { l.base = Some((surf.pos.clone(), surf.nor.clone(), vec![0.0; surf.len()])); }
    let pulls = b.kind.pulls(); let orig = !b.accumulate || pulls; let first = surf.nearest(dabs[0].co, true); let start = if st.snap { first.map_or(dabs[0].co, |h| h.co) } else { dabs[0].co };
    let blend = |s: &Surf, h: &Hit, orig: bool| (0..3).map(|i| if orig { s.orig_nor[h.verts[i] as usize] } else { s.nor[h.verts[i] as usize] } * h.weights[i]).sum::<Vec3>().normalize_or_zero();
    // A sheet's other side is told by the normal where the brush touches, unless there is a view.
    let look = |s: &Surf, p: Vec3| b.view.unwrap_or_else(|| s.nearest(p, orig).map_or(Vec3::Z, |h| blend(s, &h, orig)));
    let near = first.map(|h| h.verts[(0..3).max_by(|a, b| h.weights[*a].total_cmp(&h.weights[*b])).unwrap_or(0)]); let auto = if st.auto.any() { crate::auto::factors(surf, l, st.auto, near, start) } else { None };
    let mut set = 1 + l.sets.iter().copied().max().unwrap_or(1).max(1); if b.kind == Kind::FaceSets && b.invert && let Some(h) = &first { set = l.sets[h.face as usize]; }
    let first_normal = first.map_or(Vec3::Z, |h| blend(surf, &h, true)); let mut cx = Ctx { s: st, l, auto, height: HashMap::new(), count: 0, new_set: set, first_normal };
    let (mut lo, mut hi) = (Vec3::INFINITY, Vec3::NEG_INFINITY); if st.sym.tile != [false; 3] { for p in &surf.pos { lo = lo.min(*p); hi = hi.max(*p); } }
    let grip = b.view.or_else(|| pulls.then(|| look(surf, start))); let mut passes: Vec<Pass> = vec![]; let mut last = start;
    for (i, p) in dabs.iter().enumerate() {
        let at = if i == 0 { start } else if pulls { if st.snap { p.co + (start - dabs[0].co) } else { p.co } } else if st.snap { surf.nearest(p.co, orig).map_or(p.co, |h| h.co) } else { p.co };
        let r = b.radius * p.scale * if b.pressure_size { p.pressure.max(0.01) } else { 1.0 }; let view = grip.unwrap_or_else(|| look(surf, at)); let here = if pulls { start } else { at };
        let copies = st.sym.copies(here, r, lo, hi); let keep = st.sym.overlap(here, r) * p.gain; if passes.len() < copies.len() { passes.resize_with(copies.len(), Default::default); }
        for (m, pass) in copies.iter().zip(&mut passes) {
            let q = m.transform_point3(at); before(surf, cx.l, if pulls { m.transform_point3(last) } else { q }, r)?; if let Some(a) = &mut cx.auto { a.resize(surf.len(), 1.0); }
            let d = Dab { at: q, r, p: p.pressure, a: b.power(p.pressure) * keep, delta: m.transform_vector3(at - last), view: m.transform_vector3(view), first: i == 0, keep }; if i == 0 { pass.start = q; pass.last = q; }
            dab(surf, &mut cx, pass, &d)?; pass.last = q; cx.count += 1;
        }
        last = at;
    }
    if b.kind == Kind::Layer && b.persistent && let Some(x) = &mut cx.l.base { for (v, h) in &cx.height { if let Some(k) = x.2.get_mut(*v as usize) { *k = *h; } } }
    let c = surf.changed(); surf.settle(); Ok(c)
}

fn dab(s: &mut Surf, cx: &mut Ctx, ps: &mut Pass, d: &Dab) -> Result<()> {
    let b = cx.s.brush; let orig = !b.accumulate;
    if d.first && b.kind.waits() { ps.normal = Some(cx.normal(s, d, orig)); ps.center = Some(cx.center(s, d, orig, b.area_radius)); ps.presses.push(d.p); return Ok(()); }
    let used: Vec<(u32, f32)> = match b.kind {
        Kind::Smooth => { let on = cx.gather(s, d.at, d, false, None); if b.surface_smooth && !b.invert { smooth_surface(s, &on, d.a, b.shape_preservation, b.current_vertex, b.surface_iterations); } else { smooth_by(s, &on, if b.invert { d.a } else { 4.0 * d.a }); } on }
        Kind::Mask => { let on = cx.gather(s, d.at, d, orig, None); for (v, f) in &on { let m = &mut cx.l.mask[*v as usize]; *m = (*m + d.a * f * if d.a >= 0.0 { 1.0 - *m } else { *m }).clamp(0.0, 1.0); } cx.l.mask_changed = true; return Ok(()); }
        Kind::FaceSets => {
            let mut faces: Vec<u32> = cx.gather(s, d.at, d, orig, None).iter().flat_map(|(v, _)| s.topo.faces(*v).iter().copied()).collect(); faces.par_sort_unstable(); faces.dedup();
            for f in faces { let c = s.topo.face(f); let m = c.iter().map(|v| s.pos[*v as usize]).sum::<Vec3>() / c.len() as f32; if m.distance(d.at) < d.r && c.iter().all(|v| cx.open(s, *v, d) > 0.0) { cx.l.sets[f as usize] = cx.new_set; } } cx.l.sets_changed = true; return Ok(());
        }
        Kind::Paint | Kind::Smear | Kind::Blur => { paint(s, cx, ps, d); return Ok(()); }
        Kind::Grab | Kind::Thumb | Kind::Rotate | Kind::ElasticDeform | Kind::SnakeHook => pull(s, cx, ps, d),
        Kind::Pose => deform::pose(s, cx, ps, d), Kind::Boundary => deform::boundary(s, cx, ps, d), Kind::Cloth => crate::cloth::dab(s, cx, ps, d), Kind::Topology => deform::slide(s, cx, d), _ => press(s, cx, ps, d),
    };
    if b.auto_smooth > 0.0 { let k = 4.0 * b.auto_smooth * d.keep * if b.inverse_smooth_pressure { 1.0 - d.p.clamp(0.0, 1.0) } else { 1.0 }; if k > 0.0 { let on = if b.kind.pulls() { used.clone() } else { cx.gather(s, d.at, d, false, None) }; smooth_by(s, &on, k); } }
    if b.topology_rake > 0.0 && d.delta != Vec3::ZERO { let on: Vec<(u32, f32)> = used.iter().map(|(v, f)| (*v, f.abs().min(1.0))).collect(); deform::rake(s, &on, d.delta.normalize(), b.topology_rake); } Ok(())
}
/// Moves `on` by what `f` says of the surface, the vertex, its place and its share, but for locked axes.
pub(crate) fn shift(s: &mut Surf, b: &Brush, on: &[(u32, f32)], f: impl Fn(&Surf, u32, Vec3, f32) -> Vec3 + Sync) {
    let lock = Vec3::from_array(b.lock.map(|l| if l { 0.0 } else { 1.0 })); let new: Vec<(u32, Vec3)> = { let s = &*s; on.par_iter().with_min_len(512).map(|(v, k)| { let p = s.pos[*v as usize]; (*v, p + f(s, *v, p, *k) * lock) }).collect() }; s.put(&new);
}
/// Brushes that push or draw towards a plane.
fn press(s: &mut Surf, cx: &mut Ctx, ps: &mut Pass, d: &Dab) -> Vec<(u32, f32)> {
    let b = cx.s.brush; let orig = !b.accumulate; let r = d.r; let mut n = match ps.normal { Some(n) if b.original_normal => n, _ => cx.normal(s, d, orig) }; if ps.normal.is_none() { ps.normal = Some(n); }
    let off = b.plane_offset * r * if b.pressure_offset { d.p } else { 1.0 }; let clip = |h: f32| b.plane_trim.is_none_or(|t| h.abs() <= t * r); let across = |n: Vec3| unit_or(n.cross(d.delta), plane_axes(n).0);
    match b.kind {
        Kind::Draw if b.displace_by_color && cx.s.texture.is_some() => { let on = cx.gather(s, d.at, d, false, None); let t = cx.s.texture; let (x, y) = plane_axes(n); let c = &*cx; shift(s, b, &on, |_, _, p, f| t.map_or(Vec3::ZERO, |t| { let c = c.tex(t, p, d.at, d, Some(n)); (x * c[0] + y * c[1] + n * c[2]) * (r * d.a * f / if c[3].abs() > 1e-6 { c[3] } else { 1.0 }) })); on }
        // A sharp line is drawn on the first shape; where it was drawn already it only gets deeper.
        Kind::DrawSharp if orig => { let on = cx.gather(s, d.at, d, true, Some(n)); let e = r * d.a; shift(s, b, &on, |s, v, p, f| { let q = s.orig[v as usize] + n * (e * f); let (now, new) = ((p - s.orig[v as usize]).dot(n), e * f); if new.abs() > now.abs() || new * now < 0.0 { q - p } else { Vec3::ZERO } }); on }
        Kind::Draw | Kind::DrawSharp | Kind::Blob | Kind::Crease => {
            let on = cx.gather(s, d.at, d, false, Some(n)); let e = n * (r * d.a); let k = match b.kind { Kind::Blob => b.pinch * b.pinch, Kind::Crease => -b.pinch * b.pinch, _ => 0.0 } * d.keep * if b.pressure_strength { d.p } else { 1.0 };
            if k == 0.0 { shift(s, b, &on, |_, _, _, f| e * f); } else { shift(s, b, &on, |_, _, p, f| { let v = p - d.at; (e + (v - n * v.dot(n)) * k) * f }); } on
        }
        Kind::Inflate => { let on = cx.gather(s, d.at, d, false, Some(n)); let k = r * d.a * if d.a < 0.0 { 0.125 } else { 0.25 }; shift(s, b, &on, |s, v, _, f| s.nor[v as usize] * (k * f)); on }
        Kind::Layer => {
            let on = cx.gather(s, d.at, d, true, Some(n)); let base = if b.persistent { cx.l.base.take() } else { None }; let mut new = Vec::with_capacity(on.len());
            for (v, f) in &on { let i = *v as usize; let h = cx.height.entry(*v).or_insert_with(|| base.as_ref().map_or(0.0, |x| x.2[i])); *h = (*h + f * d.a * (1.05 - h.abs())).clamp(-1.0, 1.0); let (p, m) = base.as_ref().map_or((s.orig[i], s.orig_nor[i]), |x| (x.0[i], x.1[i])); new.push((*v, p + m * (b.height * *h))); }
            if base.is_some() { cx.l.base = base; } if b.lock == [false; 3] { s.put(&new); } else { let i: Vec<(u32, f32)> = new.iter().enumerate().map(|(i, x)| (x.0, i as f32)).collect(); shift(s, b, &i, |_, _, p, i| new[i as usize].1 - p); } on
        }
        Kind::Clay => { let sign = d.a.signum(); let c = d.at + n * (off * sign); let on = cx.gather(s, d.at, d, false, Some(n)); shift(s, b, &on, |_, _, p, f| { let h = (c - p).dot(n); if h * sign <= 0.0 || !clip(h) { Vec3::ZERO } else { n * (h * 0.25 * d.a.abs() * f) } }); on }
        Kind::ClayThumb => {
            // The thumb leans over as it goes, up to 60 degrees; its force grows over the first ten dabs.
            if d.delta == Vec3::ZERO { return vec![]; } ps.tilt = (ps.tilt + 0.8 * d.p).min(60.0); let m = Quat::from_axis_angle(across(n), -ps.tilt.to_radians()) * n; let k = d.a * ps.presses.iter().rev().take(10).sum::<f32>() / 10.0; ps.presses.push(d.p);
            let c = cx.center(s, d, orig, b.normal_radius); let on = cx.gather(s, d.at, d, false, Some(n)); shift(s, b, &on, |_, _, p, f| { let h = (c - p).dot(m); if clip(h) { m * (h * k * f) } else { Vec3::ZERO } }); on
        }
        Kind::ClayStrips => {
            if d.delta == Vec3::ZERO { return vec![]; } let y = across(n); let x = y.cross(n); let c = cx.center(s, d, orig, b.normal_radius); let sign = d.a.signum(); let rx = r * b.tip_scale_x.max(0.01); let ro = b.tip_roundness.clamp(0.0, 1.0);
            let on = s.near(c, r.max(rx) * 1.75, |v| {
                let p = s.pos[v as usize]; let q = p - c; let t = on_tip((q.dot(x) / rx).abs(), (q.dot(y) / r).abs(), ro)?; let h = off - q.dot(n) * sign; if h <= 0.0 || h >= r || !clip(h) { return None; }
                let mut f = b.falloff.at(harden(t, b.hardness)) * cx.open(s, v, d); if f == 0.0 { return None; } if let Some(t) = cx.s.texture { f *= cx.tex(t, p, c, d, Some(n))[3]; } Some(f * 0.3 * d.a * h * (1.0 - h / r))
            }); shift(s, b, &on, |_, _, _, f| n * f); on
        }
        Kind::Plane => {
            let mut c = cx.center(s, d, orig, b.area_radius * if b.pressure_area { d.p.max(0.05) } else { 1.0 }); if let Some(m) = ps.normal { n = unit_or(n.lerp(m, b.stabilize_normal), n); } if let Some(m) = ps.center { c = c.lerp(m, if b.original_plane { 1.0 } else { b.stabilize_plane }); }
            if !b.original_normal { ps.normal = Some(n); } ps.center = Some(c); c += n * off; let (up, down) = if b.invert && b.swap_depth { (b.plane_depth, b.plane_height) } else { (b.plane_height, b.plane_depth) }; let k = d.a.abs() * if b.invert && !b.swap_depth { 0.5 } else { -1.0 };
            let on = cx.gather(s, c, d, false, Some(n)); shift(s, b, &on, |_, _, p, f| { let h = (p - c).dot(n); if h > up * r || -h > down * r || !clip(h) { Vec3::ZERO } else { n * (h * k * f) } }); on
        }
        Kind::MultiplaneScrape => deform::scrape(s, cx, ps, d, n),
        Kind::Pinch => { if d.delta == Vec3::ZERO { return vec![]; } let y = across(n); let on = cx.gather(s, d.at, d, false, Some(n)); shift(s, b, &on, |_, _, p, f| { let v = p - d.at; (y * v.dot(y) + n * v.dot(n)) * (-d.a * f) }); on }
        Kind::Nudge => { let t = d.delta - n * d.delta.dot(n); let on = cx.gather(s, d.at, d, false, Some(n)); shift(s, b, &on, |_, _, _, f| t * (d.a * f)); on }
        Kind::SceneProject => {
            let on = cx.gather(s, d.at, d, false, Some(n)); let t = cx.s.targets;
            shift(s, b, &on, |_, _, p, f| { let mut best: Option<(f32, Vec3)> = None; for t in t { for (w, dir) in [(1.0, -n), (-1.0, n)] { if w < 0.0 && !b.bidirectional { continue; } if let Some(h) = t.ray(p, dir, false) && best.is_none_or(|x| h.dist < x.0) { best = Some((h.dist, h.co + n * b.minimum_distance)); } } } best.map_or(Vec3::ZERO, |(_, q)| (q - p) * (d.a.abs() * f)) }); on
        }
        Kind::DisplacementEraser | Kind::DisplacementSmear => {
            let on = cx.gather(s, d.at, d, false, None); let k = b.strength * d.keep * if b.pressure_strength { d.p } else { 1.0 }; let lim = &cx.l.limit; let along = d.delta.normalize_or_zero();
            shift(s, b, &on, |s, v, p, f| {
                let own = p - lim[v as usize]; let to = if b.kind == Kind::DisplacementEraser { Vec3::ZERO } else { upstream(s, v, smear_dir(b.smear, along, p, d.at), |w| (s.pos[w as usize] - lim[w as usize]).extend(1.0).to_array()).map_or(own, |x| Vec3::new(x[0], x[1], x[2])) }; (to - own) * (k * f).clamp(0.0, 1.0)
            }); on
        }
        _ => cx.gather(s, d.at, d, false, None),
    }
}
fn smear_dir(k: Slide, along: Vec3, p: Vec3, c: Vec3) -> Vec3 { match k { Slide::Drag => along, Slide::Pinch => (c - p).normalize_or_zero(), Slide::Expand => (p - c).normalize_or_zero() } }
/// What comes from the neighbours that lie against `dir`, by how straight; None if none does.
pub(crate) fn upstream(s: &Surf, v: u32, dir: Vec3, get: impl Fn(u32) -> [f32; 4]) -> Option<[f32; 4]> {
    if dir == Vec3::ZERO { return None; } let p = s.pos[v as usize]; let (mut o, mut t) = ([0.0; 4], 0.0);
    for w in s.topo.ring(v) { let k = (p - s.pos[w as usize]).normalize_or_zero().dot(dir); if k <= 0.0 { continue; } let c = get(w); for i in 0..4 { o[i] += c[i] * k; } t += k; } (t > 0.0).then(|| o.map(|x| x / t))
}

/// Regularised Kelvinlets: de Goes and James, Pixar, Regularized Kelvinlets: Sculpting Brushes based on Fundamental Solutions of Elasticity (2017).
fn kelvin(r2: f32, e: f32, b: f32) -> f32 { let q = (r2 + e * e).sqrt(); (1.0 - b) / q + e * e / (2.0 * q * q * q) + b * r2 / (q * q * q) }
/// Brushes that hold on to what was under them at first.
fn pull(s: &mut Surf, cx: &mut Ctx, ps: &mut Pass, d: &Dab) -> Vec<(u32, f32)> {
    let b = cx.s.brush; if d.first { let n = cx.normal(s, d, true); ps.normal = Some(n); if b.kind != Kind::ElasticDeform { ps.held = cx.gather(s, d.at, d, true, Some(n)); } return vec![]; }
    let n = ps.normal.unwrap_or(d.view); let mut m = d.delta; if b.normal_weight > 0.0 { m = m * (1.0 - b.normal_weight) + n * (n.dot(m) * b.normal_weight); }
    match b.kind {
        Kind::Grab => { shift(s, b, &ps.held, |_, _, _, f| m * (d.a * f)); ps.held.clone() }
        Kind::Thumb => { let t = m - n * m.dot(n); shift(s, b, &ps.held, |_, _, _, f| t * (d.a * f)); ps.held.clone() }
        Kind::Rotate => {
            let v = d.at - ps.start; let v = v - n * v.dot(n); if v.length() < 1e-6 { return vec![]; } let Some(z) = ps.turn else { ps.turn = Some(v); return vec![]; };
            let (was, tau) = (ps.angle, std::f32::consts::TAU); let now = n.dot(z.cross(v)).atan2(z.dot(v)); let now = now + ((was - now) / tau).round() * tau; ps.angle = now; let c = ps.start;
            shift(s, b, &ps.held, |s, v, _, f| { let q = s.orig[v as usize] - c; Quat::from_axis_angle(n, now * d.a * f) * q - Quat::from_axis_angle(n, was * d.a * f) * q }); ps.held.clone()
        }
        Kind::ElasticDeform => { let twist = matches!(b.elastic, Elastic::Scale | Elastic::Twist); let sign = if b.invert { -1.0 } else { 1.0 }; elastic(s, cx, ps.start, d, if twist { Vec3::ZERO } else { m * d.a }, if twist { m.length() * sign * d.a } else { 0.0 }, n) }
        _ => {
            let c = ps.last; if b.snake_elastic { return elastic(s, cx, c, d, m * d.a, 0.0, n); }
            let on = cx.gather(s, c, d, false, Some(n)); let u = m.normalize_or_zero(); let k = (2.0 * b.pinch - 1.0) * m.length() / d.r * d.keep;
            // A point that trails behind the brush turns what it drags.
            let t = ps.trail.unwrap_or(c); let len = 0.29 * d.r; let (a, z) = ((c - t).normalize_or_zero(), (d.at - t).normalize_or_zero()); let turn = if b.rake > 0.0 && a != Vec3::ZERO && z != Vec3::ZERO { Quat::from_rotation_arc(a, z).to_scaled_axis() * (0.5 * b.rake) } else { Vec3::ZERO }; let v = d.at - t; ps.trail = Some(if v.length() > len { d.at - v.normalize() * len } else { t });
            shift(s, b, &on, |_, _, p, f| { let v = p - c; let mut e = m * (d.a * f); if k != 0.0 { let q = v.length() / d.r; e += (v - u * v.dot(u)) * (k * f * if k < 0.0 { q * q } else { 1.0 }); } if turn != Vec3::ZERO { e += Quat::from_scaled_axis(turn * f) * v - v; } e }); on
        }
    }
}
/// `m` moves the middle; `amount` is for scaling and twisting. All of the mesh takes part, less with distance.
fn elastic(s: &mut Surf, cx: &Ctx, c: Vec3, d: &Dab, m: Vec3, amount: f32, n: Vec3) -> Vec<(u32, f32)> {
    let b = cx.s.brush; let r = d.r; let k = 1.0 / (4.0 * (1.0 - b.volume.clamp(0.0, 0.5))); let all: Vec<u32> = (0..s.leaves_len() as u32).collect(); let kind = if b.kind == Kind::SnakeHook { Elastic::GrabTriscale } else { b.elastic };
    // Measured: with one scale the pull does not follow the radius, with two or three it does.
    let one = 5.0 / (std::f32::consts::PI * std::f32::consts::PI) * (1.5 - k); let w = 2.0 * one * r;
    let on = s.over(&all, |v| {
        let f = cx.open(s, v, d); if f <= 0.0 { return None; } let r2 = s.orig[v as usize].distance_squared(c); let g = |x: f32| kelvin(r2, x * r, k);
        Some(f * match kind { Elastic::Grab => one * g(1.0), Elastic::GrabBiscale => w * (g(1.0) - g(2.0)), Elastic::GrabTriscale => w * 8.0 / 7.0 * (g(1.0) - 1.25 * g(2.0) + 0.25 * g(4.0)), Elastic::Scale | Elastic::Twist => { let e = (r2 / (r * r) + 1.0).sqrt().powi(3); (1.0 + 1.5 / (r2 / (r * r) + 1.0)) / (2.5 * e * r) } })
    });
    shift(s, b, &on, |s, v, _, g| { let q = s.orig[v as usize] - c; match kind { Elastic::Scale => q * (amount * g), Elastic::Twist => n.cross(q) * (amount * g), _ => m * g } }); on
}
/// Colours of vertices under the brush.
fn paint(s: &Surf, cx: &mut Ctx, ps: &mut Pass, d: &Dab) {
    let b = cx.s.brush; let n = cx.normal(s, d, true); let r = d.r; let ro = b.tip_roundness.clamp(0.0, 1.0); let col = &cx.l.color; let k = d.a.abs();
    let on: Vec<(u32, f32)> = if b.kind == Kind::Paint && (ro < 1.0 || b.tip_scale_x != 1.0) {
        let y = unit_or(n.cross(d.delta), plane_axes(n).0); let x = y.cross(n); let rx = r * b.tip_scale_x.max(0.01);
        s.near(d.at, r.max(rx) * 1.75, |v| { let p = s.pos[v as usize]; let q = p - d.at; if q.dot(n).abs() > r { return None; } let t = on_tip((q.dot(x) / rx).abs(), (q.dot(y) / r).abs(), ro)?; let mut f = b.falloff.at(harden(t, b.hardness)) * cx.open(s, v, d); if let Some(t) = cx.s.texture { f *= cx.tex(t, p, d.at, d, Some(n))[3]; } (f > 0.0).then_some(f) })
    } else { cx.gather(s, d.at, d, false, Some(n)) };
    let new: Vec<[f32; 4]> = match b.kind {
        Kind::Paint => {
            let mut c = if b.invert { b.secondary } else { b.color };
            if b.wet_mix > 0.0 {
                // What the brush picks up from under it.
                let (mut t, mut w) = ([0.0f32; 4], 0.0); let wr = r * b.wet_radius.max(0.01); for (v, f) in &on { if s.pos[*v as usize].distance(d.at) < wr { for i in 0..4 { t[i] += col[*v as usize][i] * f; } w += f; } }
                let mut wet = if w > 0.0 { t.map(|x| x / w) } else { [c[0], c[1], c[2], 1.0] }; if let Some(p) = ps.color { for i in 0..4 { wet[i] += (p[i] - wet[i]) * b.wet_persistence; } } ps.color = Some(wet); for i in 0..3 { c[i] += (wet[i] - c[i]) * b.wet_mix; }
            }
            let salt = cx.count << 32; on.par_iter().with_min_len(1024).map(|(v, f)| if b.density < 1.0 && hash(salt | *v as u64) >= b.density { col[*v as usize] } else { crate::color::mix(b.blend, col[*v as usize], c, (f * k * b.flow).clamp(0.0, 1.0)) }).collect()
        }
        Kind::Blur => on.par_iter().with_min_len(512).map(|(v, f)| { let c = col[*v as usize]; let r = s.topo.ring(*v); let mut t = [0.0; 4]; for w in &r { for i in 0..4 { t[i] += col[*w as usize][i] / r.len() as f32; } } if r.is_empty() { c } else { toward(c, t, f * k) } }).collect(),
        _ => { let along = d.delta.normalize_or_zero(); on.par_iter().with_min_len(512).map(|(v, f)| { let c = col[*v as usize]; upstream(s, *v, smear_dir(b.smear, along, s.pos[*v as usize], d.at), |w| col[w as usize]).map_or(c, |t| toward(c, t, f * k)) }).collect() }
    };
    for ((v, _), c) in on.iter().zip(new) { cx.l.color[*v as usize] = c; } cx.l.color_changed = true;
}
pub(crate) fn toward(a: [f32; 4], b: [f32; 4], k: f32) -> [f32; 4] { let k = k.clamp(0.0, 1.0); [0, 1, 2, 3].map(|i| a[i] + (b[i] - a[i]) * k) }

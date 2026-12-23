//! Pictures as the compositor passes them on: pixels, where they lie, and how they are read when something else lies askew.
use rayon::prelude::*;
use std::sync::Arc;
use xen_core::glam::{Affine2, Vec2};

/// One pixel or value. Numbers fill the first three channels, vectors as many as they have.
pub type P = [f32; 4];
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ty { Float, Int, Bool, Vec, IntVec, Color, Text }
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Interp { Nearest, #[default] Bilinear, Bicubic, Anisotropic }
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Ext { #[default] Clip, Extend, Repeat }
/// Size in pixels, and where its centre lies: `m` takes a place counted from the picture's centre to the shared plane.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Domain { pub w: usize, pub h: usize, pub m: Affine2 }
impl Domain {
    pub fn new(w: usize, h: usize) -> Self { Self { w, h, m: Affine2::IDENTITY } }
    pub fn len(&self) -> usize { self.w * self.h }
    pub fn is_empty(&self) -> bool { self.len() == 0 }
    /// Without turn and size: big enough for the turned and scaled picture, at the same place.
    pub fn upright(&self) -> Self {
        if self.is_upright() { return *self; } let (a, h) = (self.m.matrix2, Vec2::new(self.w as f32, self.h as f32) * 0.5);
        let e = [a.x_axis.x.abs() * h.x + a.y_axis.x.abs() * h.y, a.x_axis.y.abs() * h.x + a.y_axis.y.abs() * h.y]; let s = |e: f32| (2.0 * (e - 1e-3).ceil()).max(1.0) as usize;
        Self { w: s(e[0]), h: s(e[1]), m: Affine2::from_translation(self.m.translation) }
    }
    pub fn is_upright(&self) -> bool { let a = self.m.matrix2; a.x_axis.abs_diff_eq(Vec2::X, 1e-6) && a.y_axis.abs_diff_eq(Vec2::Y, 1e-6) }
}

/// A result: one value everywhere (`dom` None) or a picture.
#[derive(Clone, Debug)]
pub struct Value { pub ty: Ty, pub px: Arc<Vec<P>>, pub dom: Option<Domain>, pub interp: Interp, pub ext: [Ext; 2], pub text: Option<Arc<str>> }
impl Value {
    pub fn one(ty: Ty, v: P) -> Self { Self { ty, px: Arc::new(vec![v]), dom: None, interp: Interp::default(), ext: Default::default(), text: None } }
    pub fn float(v: f32) -> Self { Self::one(Ty::Float, [v, v, v, 1.0]) }
    pub fn image(ty: Ty, dom: Domain, px: Vec<P>) -> Self { Self { ty, px: Arc::new(px), dom: Some(dom), interp: Interp::default(), ext: Default::default(), text: None } }
    pub fn is_single(&self) -> bool { self.dom.is_none() }
    pub fn first(&self) -> P { self.px.first().copied().unwrap_or([0.0; 4]) }
    pub fn f(&self) -> f32 { self.first()[0] }
    pub fn i(&self) -> i32 { self.first()[0] as i32 }
    pub fn b(&self) -> bool { self.first()[0] != 0.0 }
    /// The value at pixel `i` of the operation's picture; one value counts everywhere.
    #[inline(always)] pub fn at(&self, i: usize) -> P { if self.dom.is_none() { self.px[0] } else { self.px[i] } }
    /// Blender's conversions between socket types.
    pub fn to(&self, ty: Ty) -> Self {
        use Ty::*; if self.ty == ty { return self.clone(); }
        let flat = |v: f32| [v, v, v, 1.0]; let int = |v: f32| v.trunc(); let map = |f: &(dyn Fn(P) -> P + Sync)| self.map(ty, f);
        match (self.ty, ty) {
            (Color, Float) => map(&|p| flat(luma(p))), (Color, Int) => map(&|p| flat(int(luma(p)))), (Color, Bool) => map(&|p| flat((luma(p) > 0.0) as u8 as f32)),
            (Vec | IntVec, Float) => map(&|p| flat((p[0] + p[1] + p[2]) / 3.0)), (Vec | IntVec, Int) => map(&|p| flat(int((p[0] + p[1] + p[2]) / 3.0))), (Vec | IntVec, Bool) => map(&|p| flat((p[0] != 0.0 || p[1] != 0.0 || p[2] != 0.0) as u8 as f32)),
            (_, IntVec) => map(&|p| [int(p[0]), int(p[1]), int(p[2]), 0.0]), (Color, Vec) => map(&|p| [p[0], p[1], p[2], 0.0]), (Vec | IntVec, Color) => map(&|p| [p[0], p[1], p[2], 1.0]),
            (Float, Int) => map(&|p| flat(int(p[0]))), (Float, Bool) => map(&|p| flat((p[0] > 0.0) as u8 as f32)), (Int, Bool) => map(&|p| flat((p[0] > 0.0) as u8 as f32)), _ => Self { ty, ..self.clone() },
        }
    }
    pub fn map(&self, ty: Ty, f: impl Fn(P) -> P + Sync) -> Self { let px = if self.px.len() < 4096 { self.px.iter().map(|p| f(*p)).collect() } else { self.px.par_iter().with_min_len(4096).map(|p| f(*p)).collect() }; Self { ty, px: Arc::new(px), ..self.clone() } }
    pub fn with_options(mut self, interp: Interp, ext: [Ext; 2]) -> Self { self.interp = interp; self.ext = ext; self }
    pub fn moved(mut self, m: Affine2) -> Self { if let Some(d) = &mut self.dom { d.m = m * d.m; } self }
    /// Resampled so that turn and size are in the pixels; the place stays in the domain.
    pub fn upright(&self) -> Self { match self.dom { Some(d) if !d.is_upright() => self.on(d.upright()), _ => self.clone() } }
    /// Resampled onto another domain.
    pub fn on(&self, to: Domain) -> Self {
        let Some(d) = self.dom else { return self.clone() }; if d == to { return self.clone(); }
        // Lies on the same grid: rows are copied.
        // Middles lie on each other; where one size is odd and the other even, half a pixel on.
        let mid = |a: usize, b: usize| a as f32 * 0.5 + if (a + b) % 2 == 1 { 0.5 } else { 0.0 }; let (h, g) = (Vec2::new(mid(d.w, to.w), mid(d.h, to.h)), Vec2::new(to.w as f32, to.h as f32) * 0.5);
        let t = h - g + (to.m.translation - d.m.translation); // to-pixel (0, 0) in pixels of this picture
        let mut out = vec![[0.0; 4]; to.len()];
        if d.is_upright() && to.is_upright() && (t - t.round()).abs().max_element() < 1e-3 && self.ext == [Ext::Clip; 2] {
            let (ox, oy) = (t.x.round() as i64, t.y.round() as i64); let (x0, x1) = ((-ox).clamp(0, to.w as i64) as usize, (d.w as i64 - ox).clamp(0, to.w as i64) as usize);
            if x1 > x0 { out.par_chunks_mut(to.w.max(1)).enumerate().for_each(|(y, r)| { let sy = y as i64 + oy; if (0..d.h as i64).contains(&sy) { let s = sy as usize * d.w; let a = (x0 as i64 + ox) as usize; r[x0..x1].copy_from_slice(&self.px[s + a..s + a + x1 - x0]); } }); }
            return Self { px: Arc::new(out), dom: Some(to), interp: Interp::default(), ext: Default::default(), ..self.clone() };
        }
        let m = d.m.inverse() * to.m; let s = self.sampler(); let (dx, dy) = (m.matrix2.x_axis, m.matrix2.y_axis);
        out.par_chunks_mut(to.w.max(1)).enumerate().for_each(|(y, r)| for (x, o) in r.iter_mut().enumerate() { let p = m.transform_point2(Vec2::new(x as f32 + 0.5, y as f32 + 0.5) - g) + h; *o = s.at(p, [dx, dy]); });
        Self { px: Arc::new(out), dom: Some(to), interp: Interp::default(), ext: Default::default(), ..self.clone() }
    }
    pub fn sampler(&self) -> Sampler<'_> { let d = self.dom.unwrap_or(Domain::new(1, 1)); let single = self.dom.is_none(); Sampler { px: &self.px, w: d.w as i64, h: d.h as i64, interp: if single { Interp::Nearest } else { self.interp }, ext: if single { [Ext::Extend; 2] } else { self.ext } } }
}
pub fn luma(p: P) -> f32 { p[0] * 0.2126 + p[1] * 0.7152 + p[2] * 0.0722 }

pub struct Sampler<'a> { px: &'a [P], w: i64, h: i64, pub interp: Interp, pub ext: [Ext; 2] }
fn wrap(i: i64, n: i64, e: Ext) -> Option<i64> { if (0..n).contains(&i) { return Some(i); } match e { Ext::Clip => None, Ext::Extend => Some(i.clamp(0, n - 1)), Ext::Repeat => Some(i.rem_euclid(n)) } }
#[inline(always)] pub fn add(o: &mut P, p: P, w: f32) { for k in 0..4 { o[k] += p[k] * w; } }
pub fn cubic(t: f32) -> [f32; 4] { let (t2, t3) = (t * t, t * t * t); let u = 1.0 - t; [u * u * u / 6.0, 0.5 * t3 - t2 + 2.0 / 3.0, -0.5 * t3 + 0.5 * t2 + 0.5 * t + 1.0 / 6.0, t3 / 6.0] }
impl Sampler<'_> {
    #[inline(always)] pub fn px(&self, x: i64, y: i64) -> P { match (wrap(x, self.w, self.ext[0]), wrap(y, self.h, self.ext[1])) { (Some(x), Some(y)) => self.px[(y * self.w + x) as usize], _ => [0.0; 4] } }
    /// At a place in pixels, whose centres are at halves. `d`: how far it moves for a pixel right and up in the result.
    pub fn at(&self, p: Vec2, d: [Vec2; 2]) -> P {
        if !p.is_finite() || self.w == 0 || self.h == 0 { return [0.0; 4]; }
        match self.interp {
            Interp::Nearest => self.px((p.x - 1e-5).floor() as i64, (p.y - 1e-5).floor() as i64),
            Interp::Bilinear => self.bilinear(p),
            Interp::Bicubic => { let q = p - 0.5; let (x, y) = (q.x.floor(), q.y.floor()); let (a, b) = (cubic(q.x - x), cubic(q.y - y)); let mut o = [0.0; 4]; for (j, wy) in b.iter().enumerate() { for (i, wx) in a.iter().enumerate() { add(&mut o, self.px(x as i64 + i as i64 - 1, y as i64 + j as i64 - 1), wx * wy); } } o }
            Interp::Anisotropic => self.ewa(p, d),
        }
    }
    pub fn bilinear(&self, p: Vec2) -> P { let q = p - 0.5; let (x, y) = (q.x.floor(), q.y.floor()); let (a, b) = (q.x - x, q.y - y); let (x, y) = (x as i64, y as i64); let mut o = [0.0; 4]; for (i, j, w) in [(0, 0, (1.0 - a) * (1.0 - b)), (1, 0, a * (1.0 - b)), (0, 1, (1.0 - a) * b), (1, 1, a * b)] { if w > 0.0 { add(&mut o, self.px(x + i, y + j), w); } } o }
    /// Several samples along the longer side of the pixel's footprint; where nothing shrinks, plain bilinear.
    fn ewa(&self, p: Vec2, [dx, dy]: [Vec2; 2]) -> P {
        let (a, b) = (dx.length(), dy.length()); let (long, axis) = if a >= b { (a, dx) } else { (b, dy) }; if long <= 1.0 { return self.bilinear(p); }
        let n = (long.ceil() as i32).min(16); let mut o = [0.0; 4]; for i in 0..n { add(&mut o, self.bilinear(p + axis * ((i as f32 + 0.5) / n as f32 - 0.5)), 1.0 / n as f32); } o
    }
}

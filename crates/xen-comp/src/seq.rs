//! What the sequencer does with pictures: placing, blending, transitions. Pixels are straight (alpha not multiplied in) in the
//! sequencer's colour space, the bottom row first. Pictures of 8 bits stay at 8 bits after every step, as in Blender.
use crate::{image::P, shade::{hsv_to_rgb, rgb_to_hsv}};
use rayon::prelude::*;
use xen_core::{Result, XenError};

#[derive(Clone, Debug)]
pub struct Picture { pub w: usize, pub h: usize, pub px: Vec<P>, /// Values are whole 255ths.
    pub bytes: bool }
#[derive(Clone, Copy, Debug)]
pub struct Place { pub scale: [f32; 2], pub offset: [f32; 2], pub rotation: f32, pub origin: [f32; 2], /// min x, max x, min y, max y
    pub crop: [f32; 4], pub flip: [bool; 2] }
#[derive(Clone, Copy, PartialEq, Debug)]
enum Filter { Nearest, Bilinear, Cubic(f32, f32), Box }

fn round(p: P) -> P { p.map(|v| (v.clamp(0.0, 1.0) * 255.0 + 0.5).floor() / 255.0) }
fn floor(p: P) -> P { p.map(|v| (v.clamp(0.0, 1.0) * 255.0 + 2e-3).floor() / 255.0) }
fn pre(p: P) -> P { [p[0] * p[3], p[1] * p[3], p[2] * p[3], p[3]] }
fn unpre(p: P) -> P { if p[3] > 0.0 { [p[0] / p[3], p[1] / p[3], p[2] / p[3], p[3]] } else { [0.0, 0.0, 0.0, p[3].max(0.0)] } }
impl Picture {
    pub fn empty(w: usize, h: usize) -> Self { Self { w, h, px: vec![[0.0; 4]; w * h], bytes: true } }
    pub fn full(w: usize, h: usize, c: P) -> Self { Self { w, h, px: vec![round(c); w * h], bytes: true } }
    fn at(&self, x: isize, y: isize) -> P { pre(self.px[y.clamp(0, self.h as isize - 1) as usize * self.w + x.clamp(0, self.w as isize - 1) as usize]) }
    fn map(mut self, f: impl Fn(P) -> P + Sync) -> Self { let b = self.bytes; self.px.par_iter_mut().for_each(|p| { let v = f(*p); *p = if b { round(v) } else { v }; }); self }
    /// Alpha was multiplied in: takes it out again.
    pub fn straight(self) -> Self { self.map(|p| if p[3] > 0.0 { [(p[0] / p[3]).min(1.0), (p[1] / p[3]).min(1.0), (p[2] / p[3]).min(1.0), p[3]] } else { [0.0, 0.0, 0.0, 0.0] }) }
    /// Saturation first, then brightness; alpha too when asked for.
    pub fn adjust(self, saturation: f32, multiply: f32, alpha: bool) -> Self {
        let mut s = self; if saturation != 1.0 { s = s.map(|p| { let [h, q, v] = rgb_to_hsv(p); let c = hsv_to_rgb([h, (q * saturation).clamp(0.0, 1.0), v]); [c[0], c[1], c[2], p[3]] }); }
        if multiply != 1.0 { s = s.map(|p| [p[0] * multiply, p[1] * multiply, p[2] * multiply, if alpha { p[3] * multiply } else { p[3] }]); } s
    }
    /// The picture laid into a frame, its middle on the frame's middle.
    pub fn place(self, w: usize, h: usize, p: &Place, filter: &str) -> Result<Self> {
        let mut p = *p; for i in 0..2 { if p.flip[i] { p.crop.swap(2 * i, 2 * i + 1); } } // cropped first, then turned over
        let still = p.scale == [1.0; 2] && p.rotation == 0.0 && p.offset == [0.0; 2]; let plain = p.crop == [0.0; 4] && p.flip == [false; 2]; if still && plain && (w, h) == (self.w, self.h) { return Ok(self); }
        if p.scale[0] == 0.0 || p.scale[1] == 0.0 || self.px.is_empty() { return Ok(Self { bytes: self.bytes, ..Self::empty(w, h) }); }
        let big = |s: f32| s.abs() > 2.0; let small = |s: f32| s.abs() < 0.5; let s = p.scale;
        let f = match filter { "AUTO" if still => Filter::Nearest, "AUTO" if big(s[0]) && big(s[1]) => Filter::Cubic(1.0 / 3.0, 1.0 / 3.0), "AUTO" if small(s[0]) && small(s[1]) => Filter::Box, "AUTO" | "BILINEAR" => Filter::Bilinear, "NEAREST" => Filter::Nearest, "CUBIC_MITCHELL" => Filter::Cubic(1.0 / 3.0, 1.0 / 3.0), "CUBIC_BSPLINE" => Filter::Cubic(1.0, 0.0), "BOX" => Filter::Box, x => return Err(XenError::invalid(format!("a strip filter that Blender does not have: {x}"))) };
        let (iw, ih) = (self.w as f32, self.h as f32); let (sn, cs) = p.rotation.sin_cos(); let lean = cs.abs().max(sn.abs()); let soft = f != Filter::Nearest && !still; let org = [p.origin[0] * iw, p.origin[1] * ih];
        // The box filter leaves out those of its samples that miss the picture, on top of the soft edge all filters have.
        let within = |u: f32, v: f32| u >= p.crop[0] && u < iw - p.crop[1] && v >= p.crop[2] && v < ih - p.crop[3];
        let inside = |u: f32, v: f32| { let (a, b) = ((u - p.crop[0]).min(iw - p.crop[1] - u) * s[0].abs(), (v - p.crop[2]).min(ih - p.crop[3] - v) * s[1].abs()); if f != Filter::Box && !within(u, v) { return 0.0; } if !soft { return 1.0; } let k = |d: f32| (0.5 + d / lean).clamp(0.0, 1.0); let k = k(a) * k(b); k * k };
        let n = |s: f32| ((1.0 / s.abs()).round() as usize).clamp(2, 64); let (nx, ny) = (n(s[0]), n(s[1])); let look = |x: isize, y: isize| self.at(if p.flip[0] { self.w as isize - 1 - x } else { x }, if p.flip[1] { self.h as isize - 1 - y } else { y });
        let mut out = vec![[0f32; 4]; w * h]; out.par_chunks_mut(w).enumerate().for_each(|(y, row)| for (x, o) in row.iter_mut().enumerate() {
            let back = |fx: f32, fy: f32| { let (px, py) = (fx - w as f32 * 0.5 - p.offset[0] - (org[0] - iw * 0.5), fy - h as f32 * 0.5 - p.offset[1] - (org[1] - ih * 0.5)); ((cs * px + sn * py) / s[0] + org[0], (cs * py - sn * px) / s[1] + org[1]) };
            let (cx, cy) = (x as f32 + 0.5, y as f32 + 0.5); let (u, v) = back(cx, cy); let k = inside(u, v); if k <= 0.0 { continue; } let mut c = [0f32; 4]; let mut add = |q: P, w: f32| for i in 0..4 { c[i] += q[i] * w; };
            match f {
                Filter::Nearest => add(look(u.floor() as isize, v.floor() as isize), 1.0),
                Filter::Bilinear => { let (a, b) = (u - 0.5, v - 0.5); let (i, j) = (a.floor(), b.floor()); let (a, b) = (a - i, b - j); for (dx, wx) in [(0, 1.0 - a), (1, a)] { for (dy, wy) in [(0, 1.0 - b), (1, b)] { add(look(i as isize + dx, j as isize + dy), wx * wy); } } }
                Filter::Cubic(kb, kc) => { let g = |t: f32| { let t = t.abs(); (if t < 1.0 { (12.0 - 9.0 * kb - 6.0 * kc) * t * t * t + (-18.0 + 12.0 * kb + 6.0 * kc) * t * t + 6.0 - 2.0 * kb } else if t < 2.0 { (-kb - 6.0 * kc) * t * t * t + (6.0 * kb + 30.0 * kc) * t * t + (-12.0 * kb - 48.0 * kc) * t + 8.0 * kb + 24.0 * kc } else { 0.0 }) / 6.0 }; let (a, b) = (u - 0.5, v - 0.5); let (i, j) = (a.floor(), b.floor()); for m in -1..3 { for n in -1..3 { add(look(i as isize + m, j as isize + n), g(a - i - m as f32) * g(b - j - n as f32)); } } }
                Filter::Box => { let k = 1.0 / (nx * ny) as f32; for i in 0..nx { for j in 0..ny { let (u, v) = back(cx + (i as f32 + 0.5) / nx as f32 - 0.5, cy + (j as f32 + 0.5) / ny as f32 - 0.5); if within(u, v) { add(look(u.floor() as isize, v.floor() as isize), k); } } } }
            }
            if self.bytes { c = c.map(|v| v.clamp(0.0, 1.0)); } let c = unpre(c); *o = [c[0], c[1], c[2], c[3] * k]; if self.bytes { *o = round(*o); }
        }); Ok(Self { w, h, px: out, bytes: self.bytes })
    }
    /// Gaussian blur; a size is three standard deviations.
    pub fn blur(self, sx: f32, sy: f32) -> Self {
        let kernel = |s: f32| -> Vec<f32> { let r = (s + 0.5) as isize; if r < 1 || s <= 0.0 { return vec![1.0]; } let k: Vec<f32> = (-r..=r).map(|i| (-0.5 * (3.0 * i as f32 / s).powi(2)).exp()).collect(); let t: f32 = k.iter().sum(); k.into_iter().map(|v| v / t).collect() };
        self.spread(&kernel(sx), &kernel(sy))
    }
    fn spread(self, kx: &[f32], ky: &[f32]) -> Self {
        let (w, h) = (self.w, self.h); let src = &self.px; let mut a = vec![[0f32; 4]; w * h]; let (rx, ry) = (kx.len() as isize / 2, ky.len() as isize / 2);
        a.par_chunks_mut(w).enumerate().for_each(|(y, o)| for (x, o) in o.iter_mut().enumerate() { for (i, k) in kx.iter().enumerate() { let q = src[y * w + (x as isize + i as isize - rx).clamp(0, w as isize - 1) as usize]; for c in 0..4 { o[c] += q[c] * k; } } });
        let mut b = vec![[0f32; 4]; w * h]; b.par_chunks_mut(w).enumerate().for_each(|(y, o)| { for (i, k) in ky.iter().enumerate() { let r = (y as isize + i as isize - ry).clamp(0, h as isize - 1) as usize * w; for (o, q) in o.iter_mut().zip(&a[r..r + w]) { for c in 0..4 { o[c] += q[c] * k; } } } if self.bytes { for p in o { *p = round(*p); } } }); Self { w, h, px: b, bytes: self.bytes }
    }
    /// Brightens around what is brighter than a threshold. Measured in Blender: a Gaussian of standard deviation √π · radius, cut at (quality + 1) · radius.
    pub fn glow(self, threshold: f32, clamp: f32, boost: f32, radius: f32, quality: i32, only: bool) -> Self {
        let bytes = self.bytes; let src: Vec<P> = self.px.iter().map(|p| pre(*p)).collect(); let light: Vec<P> = src.iter().map(|p| { let i = p[0] + p[1] + p[2] - 3.0 * threshold; if i > 0.0 { [0, 1, 2, 3].map(|c| (p[c] * boost * i).min(clamp)) } else { [0.0; 4] } }).collect();
        // Nothing glows in from outside the picture.
        let r = ((quality + 1) as f32 * radius).clamp(0.0, 4096.0) as usize; let mut k: Vec<f32> = (0..=2 * r).map(|i| (-(i as f32 - r as f32).powi(2) / (2.0 * std::f32::consts::PI * radius * radius).max(1e-9)).exp()).collect(); let sum: f32 = k.iter().sum(); k.iter_mut().for_each(|v| *v /= sum); let (w, h) = (self.w + 2 * r, self.h + 2 * r); let mut px = vec![[0.0; 4]; w * h]; for (y, row) in light.chunks(self.w.max(1)).enumerate() { let s = (y + r) * w + r; px[s..s + self.w].copy_from_slice(row); }
        let l = Picture { w, h, px, bytes: false }.spread(&k, &k); let l = Picture { w: self.w, h: self.h, px: (0..self.h).flat_map(|y| l.px[(y + r) * w + r..][..self.w].to_vec()).collect(), bytes: false }; Self { px: src.iter().zip(&l.px).map(|(p, l)| { let v = if only { [l[0], l[1], l[2], l[0].max(l[1]).max(l[2]).max(p[3])] } else { [p[0] + l[0], p[1] + l[1], p[2] + l[2], p[3].max(0.0)] }; let v = unpre(v); if bytes { round(v) } else { v } }).collect(), ..self }
    }
}
fn same(a: &Picture, b: &Picture) -> Result<bool> { if (a.w, a.h) != (b.w, b.h) { return Err(XenError::invalid("the pictures of a strip and what is below it differ in size")); } Ok(a.bytes && b.bytes) }
fn zip(a: &Picture, b: &Picture, bytes: bool, down: bool, f: impl Fn(P, P) -> P + Sync) -> Picture { Picture { w: a.w, h: a.h, bytes, px: a.px.par_iter().zip(&b.px).map(|(a, b)| { let v = f(*a, *b); if !bytes { v } else if down { floor(v) } else { round(v) } }).collect() } }
pub const MODES: [&str; 26] = ["REPLACE", "CROSS", "DARKEN", "MULTIPLY", "BURN", "LINEAR_BURN", "LIGHTEN", "SCREEN", "DODGE", "ADD", "OVERLAY", "SOFT_LIGHT", "HARD_LIGHT", "VIVID_LIGHT", "LINEAR_LIGHT", "PIN_LIGHT", "DIFFERENCE", "EXCLUSION", "SUBTRACT", "HUE", "SATURATION", "COLOR", "VALUE", "ALPHA_OVER", "ALPHA_UNDER", "GAMMA_CROSS"];
fn over(a: P, b: P, f: f32) -> P { let (p, s) = (pre(a), pre(b)); let k = 1.0 - s[3] * f; unpre(std::array::from_fn(|c| s[c] * f + p[c] * k)) }
/// `b` over `a` as a blend mode says, `f` of it.
pub fn blend(a: &Picture, b: &Picture, mode: &str, f: f32) -> Result<Picture> {
    let bytes = same(a, b)?; let z = |g: &(dyn Fn(P, P) -> P + Sync), down| Ok(zip(a, b, bytes, down, g)); let lerp = |a: P, b: P| -> P { std::array::from_fn(|c| a[c] + (b[c] - a[c]) * f) };
    let each = |g: fn(f32, f32) -> f32| Ok(zip(a, b, bytes, true, move |a, b| { let t = b[3] * f; [a[0] + (g(a[0], b[0]) - a[0]) * t, a[1] + (g(a[1], b[1]) - a[1]) * t, a[2] + (g(a[2], b[2]) - a[2]) * t, a[3]] }));
    let hsv = |pick: [bool; 3]| Ok(zip(a, b, bytes, true, move |a, b| { let (p, q) = (rgb_to_hsv(a), rgb_to_hsv(b)); let c = hsv_to_rgb(std::array::from_fn(|i| if pick[i] { q[i] } else { p[i] })); let t = b[3] * f; [a[0] + (c[0] - a[0]) * t, a[1] + (c[1] - a[1]) * t, a[2] + (c[2] - a[2]) * t, a[3]] }));
    fn dodge(a: f32, b: f32) -> f32 { if b >= 1.0 { 1.0 } else { (a / (1.0 - b)).min(1.0) } } fn burn(a: f32, b: f32) -> f32 { if b <= 0.0 { 0.0 } else { (1.0 - (1.0 - a) / b).max(0.0) } }
    match mode {
        "REPLACE" => z(&|_, b| [b[0] * f, b[1] * f, b[2] * f, b[3]], true), "CROSS" => z(&lerp, true), "ALPHA_OVER" => z(&|a, b| over(a, b, f), false), "ALPHA_UNDER" => z(&|a, b| if f <= 0.0 { a } else { over([b[0], b[1], b[2], b[3] * f], a, 1.0) }, false),
        "GAMMA_CROSS" => z(&|a, b| { let (p, q) = (pre(a), pre(b)); unpre(std::array::from_fn(|c| { let v = p[c].max(0.0).sqrt() * (1.0 - f) + q[c].max(0.0).sqrt() * f; v * v })) }, false),
        "MULTIPLY" => z(&|a, b| lerp(a, std::array::from_fn(|c| a[c] * b[c])), false),
        "ADD" => z(&|a, b| { let t = b[3] * f; [a[0] + b[0] * t, a[1] + b[1] * t, a[2] + b[2] * t, a[3]] }, true), "SUBTRACT" => z(&|a, b| { let t = b[3] * f; let c = [b[0] * t, b[1] * t, b[2] * t, 0.0]; let c = if bytes { floor(c) } else { c }; std::array::from_fn(|i| (a[i] - c[i]).max(0.0)) }, false),
        "DARKEN" => each(f32::min), "LIGHTEN" => each(f32::max), "SCREEN" => each(|a, b| 1.0 - (1.0 - a) * (1.0 - b)), "DODGE" => each(dodge), "BURN" => each(burn), "LINEAR_BURN" => each(|a, b| (a + b - 1.0).max(0.0)),
        "OVERLAY" => each(|a, b| if a > 0.5 { 1.0 - 2.0 * (1.0 - a) * (1.0 - b) } else { 2.0 * a * b }), "HARD_LIGHT" => each(|a, b| if b > 0.5 { 1.0 - 2.0 * (1.0 - a) * (1.0 - b) } else { 2.0 * a * b }), "SOFT_LIGHT" => each(|a, b| (1.0 - a) * a * b + a * (1.0 - (1.0 - a) * (1.0 - b))),
        "VIVID_LIGHT" => each(|a, b| if b > 0.5 { dodge(a, 2.0 * b - 1.0) } else { burn(a, 2.0 * b) }), "LINEAR_LIGHT" => each(|a, b| (a + 2.0 * b - 1.0).clamp(0.0, 1.0)), "PIN_LIGHT" => each(|a, b| if b > 0.5 { a.max(2.0 * b - 1.0) } else { a.min(2.0 * b) }),
        "DIFFERENCE" => each(|a, b| (a - b).abs()), "EXCLUSION" => each(|a, b| 0.5 - 2.0 * (a - 0.5) * (b - 0.5)), "HUE" => hsv([true, false, false]), "SATURATION" => hsv([false, true, false]), "COLOR" => hsv([true, true, false]), "VALUE" => hsv([false, false, true]),
        x => Err(XenError::invalid(format!("a strip blend mode that Blender does not have: {x}"))),
    }
}
/// From `a` to `b` behind a moving edge: `f` of `b` has come in.
pub fn wipe(a: &Picture, b: &Picture, f: f32, kind: &str, out: bool, angle: f32, soft: f32) -> Result<Picture> {
    let bytes = same(a, b)?; let (w, h) = (a.w as f32, a.h as f32); let f = if out { f } else { 1.0 - f }; let (sn, cs) = angle.sin_cos(); let wide = w * sn.abs() + h * cs.abs(); let half = w.hypot(h) * 0.5;
    if !["SINGLE", "DOUBLE", "IRIS", "CLOCK"].contains(&kind) { return Err(XenError::invalid(format!("a wipe that Blender does not have: {kind}"))); }
    // Widths of the soft edge as measured in Blender's pictures: it narrows where it would leave the picture.
    let ramp = |d: f32, wide: f32| if wide > 0.0 { (0.5 + d / wide).clamp(0.0, 1.0) } else if d > 0.0 { 1.0 } else { 0.0 }; let near = f.min(1.0 - f); let mean = (w + h) * 0.25;
    let turn = soft * 0.5; let mid = f + (f - 0.5) * turn; let (lo, hi) = ((mid - turn * 0.5).max(0.0), (mid + turn * 0.5).min(1.0));
    let px = (0..a.px.len()).into_par_iter().map(|i| {
        let (x, y) = ((i % a.w) as f32 - w * 0.5, (i / a.w) as f32 - h * 0.5); let along = y * cs + x * sn;
        let t = match kind { "SINGLE" => ramp(along - wide * (0.5 - f), (soft * mean * 2.0).min(near * h)), "DOUBLE" => ramp(f * wide * 0.5 - along.abs(), (soft * mean).min(near * h)), "IRIS" => ramp(f * half - x.hypot(y), soft * mean), _ => { let mut d = y.atan2(x) / std::f32::consts::TAU; if d < 0.0 || (x, y) == (0.0, 0.0) { d += 1.0; } ramp((lo + hi) * 0.5 - d, hi - lo) } };
        let t = if f <= 0.0 { 0.0 } else if f >= 1.0 { 1.0 } else { t }; let t = if out { t } else { 1.0 - t }; let (p, q) = (pre(a.px[i]), pre(b.px[i])); let v = unpre(std::array::from_fn(|c| p[c] * (1.0 - t) + q[c] * t)); if bytes { round(v) } else { v }
    }).collect(); Ok(Picture { w: a.w, h: a.h, px, bytes })
}

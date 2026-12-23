//! Nodes that gather over neighbours: blurs, filters, dilation, distances.
use crate::{eval::*, glare::{convolve, convolve_border}, image::*};
use rayon::prelude::*;
use std::sync::Arc;
use xen_core::Result;

pub fn zip(a: P, b: P, f: impl Fn(f32, f32) -> f32) -> P { std::array::from_fn(|i| f(a[i], b[i])) }
pub fn lerp(a: P, b: P, t: f32) -> P { zip(a, b, |a, b| a * (1.0 - t) + b * t) }
/// `f` at every pixel of a picture this size.
pub fn build(d: Domain, f: impl Fn(i64, i64) -> P + Sync) -> Vec<P> { let mut o = vec![[0.0; 4]; d.len()]; o.par_chunks_mut(d.w.max(1)).enumerate().for_each(|(y, r)| for (x, o) in r.iter_mut().enumerate() { *o = f(x as i64, y as i64); }); o }
/// Pixels with the border repeated outwards.
pub struct Grid<'a> { pub px: &'a [P], pub w: i64, pub h: i64 }
impl<'a> Grid<'a> { pub fn new(px: &'a [P], d: Domain) -> Self { Self { px, w: d.w as i64, h: d.h as i64 } } #[inline(always)] pub fn at(&self, x: i64, y: i64) -> P { self.px[(y.clamp(0, self.h - 1) * self.w + x.clamp(0, self.w - 1)) as usize] } }

/// Reconstruction filters over -1..1, as the compositor scales them.
fn profile(kind: &str, x: f32) -> f32 {
    let t = x.abs() * 1.6; let cubic = |a: f32, b: f32, c: f32, d: f32, e: f32, f: f32, g: f32| if t < 1.0 { a * t * t * t + b * t * t + c } else if t < 2.0 { d * t * t * t + e * t * t + f * t + g } else { 0.0 };
    match kind {
        "Flat" => if x.abs() <= 1.0 { 1.0 } else { 0.0 }, "Tent" => (1.0 - x.abs()).max(0.0), "Quadratic" => if t < 0.5 { 0.75 - t * t } else if t < 1.5 { 0.5 * (t - 1.5) * (t - 1.5) } else { 0.0 },
        "Cubic" => cubic(0.5, -1.0, 2.0 / 3.0, -1.0 / 6.0, 1.0, -2.0, 4.0 / 3.0), "Catrom" => cubic(1.5, -2.5, 1.0, -0.5, 2.5, -4.0, 2.0), "Mitch" => cubic(7.0 / 6.0, -2.0, 8.0 / 9.0, -7.0 / 18.0, 2.0, -10.0 / 3.0, 16.0 / 9.0), _ => (-4.5 * x * x).exp(),
    }
}
/// Half a kernel from the middle out, the whole of which adds up to 1.
pub fn half(kind: &str, r: f32) -> Vec<f32> { let n = r.ceil().max(0.0) as usize; let k = if r > 0.0 { 1.0 / r } else { 0.0 }; let mut w: Vec<f32> = (0..=n).map(|i| profile(kind, i as f32 * k)).collect(); let s = 2.0 * w.iter().sum::<f32>() - w[0]; for w in &mut w { *w /= s; } w }
/// Rows, then columns.
pub fn separable(px: &[P], d: Domain, x: &[f32], y: &[f32]) -> Vec<P> { let a = rows(px, d, x); let t = Domain::new(d.h, d.w); let b = rows(&transpose(&a, d), t, y); transpose(&b, t) }
pub fn transpose(px: &[P], d: Domain) -> Vec<P> { let mut o = vec![[0.0; 4]; px.len()]; o.par_chunks_mut(d.h.max(1)).enumerate().for_each(|(x, c)| for (y, o) in c.iter_mut().enumerate() { *o = px[y * d.w + x]; }); o }
fn rows(px: &[P], d: Domain, k: &[f32]) -> Vec<P> {
    if k.len() < 2 { return px.to_vec(); } let r = k.len() - 1; let mut o = vec![[0.0; 4]; px.len()];
    o.par_chunks_mut(d.w.max(1)).zip(px.par_chunks(d.w.max(1))).for_each_init(Vec::new, |b: &mut Vec<P>, (o, s)| {
        b.clear(); b.extend(std::iter::repeat_n(s[0], r)); b.extend_from_slice(s); b.extend(std::iter::repeat_n(s[s.len() - 1], r));
        for (x, o) in o.iter_mut().enumerate() { let c = &b[x..x + 2 * r + 1]; let mut v = c[r].map(|v| v * k[0]); for (i, w) in k.iter().enumerate().skip(1) { let (p, q) = (&c[r - i], &c[r + i]); for j in 0..4 { v[j] += (p[j] + q[j]) * w; } } *o = v; }
    }); o
}
/// A gaussian whose reach differs from pixel to pixel: its weights are read from one table made for the greatest reach.
pub fn varying(px: &[P], d: Domain, reach: &[i32], most: i32) -> Vec<P> {
    let t = half("Gaussian", most as f32); let pass = |px: &[P], d: Domain, r: &(dyn Fn(i64, i64) -> i32 + Sync)| { let g = Grid::new(px, d); build(d, |x, y| { let r = r(x, y); let mut o = g.at(x, y); let mut s = 1.0; for i in 1..=r { let c = (i as f32 + 0.5) / (r + 1) as f32 * (most + 1) as f32 - 0.5; let w = table(&t, c) / t[0]; add(&mut o, g.at(x + i as i64, y), w); add(&mut o, g.at(x - i as i64, y), w); s += 2.0 * w; } o.map(|v| v / s) }) };
    let a = pass(px, d, &|x, y| reach[y as usize * d.w + x as usize]); let t2 = Domain::new(d.h, d.w); let b = pass(&transpose(&a, d), t2, &|x, y| reach[x as usize * d.w + y as usize]); transpose(&b, t2)
}
fn table(t: &[f32], c: f32) -> f32 { let c = c.clamp(0.0, (t.len() - 1) as f32); let i = (c as usize).min(t.len() - 1); let f = c - i as f32; t[i] * (1.0 - f) + t[(i + 1).min(t.len() - 1)] * f }
/// Least (`grow` false) or greatest value of a square around every pixel, by van Herk's two running passes a direction.
pub fn extreme(px: &[f32], w: usize, r: usize, grow: bool) -> Vec<f32> {
    let f = |a: f32, b: f32| if grow { a.max(b) } else { a.min(b) }; let none = if grow { f32::MIN } else { f32::MAX }; let k = 2 * r + 1;
    let pass = |px: &[f32], w: usize| { let mut o = vec![0.0; px.len()]; o.par_chunks_mut(w).zip(px.par_chunks(w)).for_each(|(o, s)| { let n = w + 2 * r; let at = |i: usize| if i >= r && i < r + w { s[i - r] } else { none }; let mut a = vec![none; n]; let mut b = vec![none; n]; for i in 0..n { a[i] = if i % k == 0 { at(i) } else { f(a[i - 1], at(i)) }; } for i in (0..n).rev() { b[i] = if i + 1 == n || (i + 1) % k == 0 { at(i) } else { f(b[i + 1], at(i)) }; } for x in 0..w { o[x] = f(b[x], a[x + 2 * r]); } }); o };
    let flip = |px: &[f32], w: usize| { let h = px.len() / w; let mut o = vec![0.0; px.len()]; o.par_chunks_mut(h).enumerate().for_each(|(x, c)| for (y, o) in c.iter_mut().enumerate() { *o = px[y * w + x]; }); o }; let h = px.len() / w.max(1); flip(&pass(&flip(&pass(px, w), w), h), h)
}
/// Squared distance to the nearest marked pixel and which one it is (the lowest row, then column, of equals); none: infinite.
pub fn nearest(on: &[bool], w: usize, h: usize) -> Vec<(f32, u32)> {
    const FAR: i64 = i64::MAX / 4; let mut col = vec![-1i64; w * h]; // the nearest marked row in each column
    col.par_chunks_mut(h).enumerate().for_each(|(x, c)| { let mut last = -1i64; for y in 0..h { if on[y * w + x] { last = y as i64; } c[y] = last; } let mut last = -1i64; for y in (0..h).rev() { if on[y * w + x] { last = y as i64; } if last >= 0 && (c[y] < 0 || last - (y as i64) < y as i64 - c[y]) { c[y] = last; } } });
    let mut o = vec![(f32::INFINITY, u32::MAX); w * h];
    o.par_chunks_mut(w).enumerate().for_each(|(y, o)| { // lower envelope of parabolas over the row
        let g = |x: usize| { let r = col[x * h + y]; if r < 0 { FAR } else { (r - y as i64).pow(2) } }; let mut v: Vec<(usize, f64)> = vec![];
        for x in 0..w { let gx = g(x); if gx == FAR { continue; } let mut s = f64::NEG_INFINITY; while let Some(&(p, from)) = v.last() { let gp = g(p); s = ((gx + (x * x) as i64) - (gp + (p * p) as i64)) as f64 / (2 * (x - p)) as f64; if s <= from { v.pop(); s = f64::NEG_INFINITY; } else { break; } } v.push((x, s)); }
        let mut k = 0; if v.is_empty() { return; } for (x, o) in o.iter_mut().enumerate() { while k + 1 < v.len() && v[k + 1].1 < x as f64 { k += 1; } let d = |p: usize| g(p) + (x as i64 - p as i64).pow(2); let mut p = v[k].0; let mut j = k + 1; while j < v.len() && v[j].1 <= x as f64 { if d(v[j].0) < d(p) || (d(v[j].0) == d(p) && col[v[j].0 * h + y] < col[p * h + y]) { p = v[j].0; } j += 1; } *o = (d(p) as f32, (col[p * h + y] as usize * w + p) as u32); }
    }); o
}
fn falloff(kind: &str, x: f32) -> f32 { match kind { "Smooth" => x * x * (3.0 - 2.0 * x), "Sphere" => (x * (2.0 - x)).max(0.0).sqrt(), "Root" => x.max(0.0).sqrt(), "Sharp" => x * x, "Inverse Square" => x * (2.0 - x), _ => x } }
/// Grows a mask with a soft edge: a gaussian, held up by the greatest neighbour as the falloff weakens it.
pub fn feather(v: &[P], d: Domain, r: i32, kind: &str, shrink: bool) -> Vec<P> {
    let k = half("Gaussian", r as f32); let f: Vec<f32> = (0..=r).map(|i| falloff(kind, 1.0 - i as f32 / r as f32)).collect();
    let pass = |px: &[P], d: Domain| { let g = Grid::new(px, d); build(d, |x, y| { let at = |i: i64| g.at(x + i, y)[0]; let c = at(0); let (mut sum, mut best, mut w) = (c * k[0], c * f[0], if c > 0.0 { f[0] } else { 0.0 }); for i in 1..=r as usize { for s in [-(i as i64), i as i64] { let q = at(s); sum += q * k[i]; if q * f[i] > best { best = q * f[i]; w = f[i]; } } } let o = if best > 0.0 { sum * (1.0 - w) + best * w } else { 0.0 }; [o, o, o, 1.0] }) };
    let inv = |p: Vec<P>| if shrink { p.into_iter().map(|p| { let v = 1.0 - p[0]; [v, v, v, 1.0] }).collect() } else { p }; let a = pass(&inv(v.to_vec()), d); let t = Domain::new(d.h, d.w); inv(transpose(&pass(&transpose(&a, d), t), t))
}
pub fn floats(v: &Value) -> Vec<f32> { v.px.par_iter().map(|p| p[0]).collect() }
pub fn from_floats(d: Domain, v: Vec<f32>) -> Value { Value::image(Ty::Float, d, v.into_par_iter().map(|v| [v, v, v, 1.0]).collect()) }
/// Steps of growth (or shrinking) by whole pixels.
pub fn steps(v: &Value, n: i32) -> Value { match v.dom { Some(d) if n != 0 => from_floats(d, extreme(&floats(v), d.w, n.unsigned_abs() as usize, n > 0)), _ => v.clone() } }
/// Grows (or shrinks) by a round brush.
pub fn disc(px: &[P], d: Domain, n: i32) -> Vec<f32> {
    let r = n.abs() as i64; let g = Grid::new(px, d); let rows: Vec<(i64, i64)> = (-r..=r).map(|j| (j, ((r * r - j * j) as f64).sqrt() as i64)).collect(); let mut o = vec![if n > 0 { f32::MIN } else { f32::MAX }; d.len()];
    o.par_chunks_mut(d.w).enumerate().for_each(|(y, o)| for (x, o) in o.iter_mut().enumerate() { for (j, e) in &rows { let y = y as i64 + j; if y < 0 || y >= g.h { continue; } for x in (x as i64 - e).max(0)..=(x as i64 + e).min(g.w - 1) { let v = g.px[(y * g.w + x) as usize][0]; *o = if n > 0 { o.max(v) } else { o.min(v) }; } } }); o
}
pub fn box_blur(v: &Value, r: usize) -> Value { match v.dom { Some(d) if r > 0 => { let k = vec![1.0 / (2 * r + 1) as f32; r + 1]; Value { px: Arc::new(separable(&v.px, d, &k, &k)), ..v.clone() } } _ => v.clone() } }

/// The shape of an aperture with straight or rounded blades: how far the pixel lies inside its edge, for each colour, 0..1.
#[derive(Clone, Copy)]
pub struct Bokeh { pub blades: i32, pub angle: f32, pub round: f32, pub inner: f32, pub shift: f32 }
impl Bokeh {
    pub fn at(&self, x: f32, y: f32, r: f32) -> P {
        let l = x.hypot(y); let n = self.blades.max(3) as f32; let sector = std::f32::consts::TAU / n; let m = (sector / 2.0).cos(); let a = (y.atan2(x) - std::f32::consts::FRAC_PI_2 + self.angle).rem_euclid(sector) - sector / 2.0; let side = l * a.sin();
        let one = |k: f32| { let k = r * k; if k <= 0.0 { return 0.0; } let e = (m * k).hypot(side); let edge = e * (1.0 - self.round) + k * self.round; let out = (edge - l).clamp(0.0, 1.0); if self.inner > 0.0 { out.min((l - edge * self.inner).clamp(0.0, 1.0)) } else { out } };
        let s = self.shift.abs(); let (c, b) = (one(1.0), if s > 0.0 { one(1.0 - s) } else { 0.0 }); if s == 0.0 { return [c; 4]; } let g = one(1.0 - s * 0.5); if self.shift > 0.0 { [b, g, c, c.max(g).max(b)] } else { [c, g, b, c.max(g).max(b)] }
    }
}
const KERNELS: [(&str, [f32; 9]); 4] = [("Soften", [1.0 / 16.0, 2.0 / 16.0, 1.0 / 16.0, 2.0 / 16.0, 4.0 / 16.0, 2.0 / 16.0, 1.0 / 16.0, 2.0 / 16.0, 1.0 / 16.0]), ("Box Sharpen", [-1.0, -1.0, -1.0, -1.0, 9.0, -1.0, -1.0, -1.0, -1.0]), ("Diamond Sharpen", [0.0, -1.0, 0.0, -1.0, 5.0, -1.0, 0.0, -1.0, 0.0]), ("Shadow", [1.0, 2.0, 1.0, 0.0, 1.0, 0.0, -1.0, -2.0, -1.0])];

impl<'a> Ev<'a> {
    pub fn blur(&mut self, at: At<'a>) -> Result<Option<Vec<Value>>> {
        let n = at.node; let kind = n.idname.strip_prefix("CompositorNode").unwrap_or(&n.idname);
        macro_rules! get { ($($k:literal),*) => { ($(self.get(at, $k)?),*) } }
        let single = |v: Value| Ok(Some(vec![v]));
        match kind {
            "Blur" => {
                let (c, s, t, wide, sep) = get!("Image", "Size", "Type", "Extend Bounds", "Separable"); let kind = t.text.clone().unwrap_or_else(|| "Gaussian".into()); let mut c = c.upright(); let Some(mut d) = c.dom else { return single(c) };
                if !s.is_single() { // a size for every pixel
                    let s = s.on(d); let (mx, my) = s.px.par_iter().map(|p| (p[0].max(0.0), p[1].max(0.0))).reduce(|| (0.0, 0.0), |a, b| (a.0.max(b.0), a.1.max(b.1))); let (mx, my) = (mx.ceil() as i32, my.ceil() as i32);
                    let k: Vec<f32> = (0..(mx + 1) * (my + 1)).map(|i| { let (x, y) = ((i % (mx + 1)) as f32 / mx.max(1) as f32, (i / (mx + 1)) as f32 / my.max(1) as f32); profile(&kind, x.hypot(y)) }).collect();
                    let get = |x: f32, y: f32| { let (x, y) = (x.clamp(0.0, mx as f32), y.clamp(0.0, my as f32)); let (i, j) = (x as i32, y as i32); let (u, v) = (x - i as f32, y - j as f32); let a = |i: i32, j: i32| k[(j.min(my) * (mx + 1) + i.min(mx)) as usize]; (a(i, j) * (1.0 - u) + a(i + 1, j) * u) * (1.0 - v) + (a(i, j + 1) * (1.0 - u) + a(i + 1, j + 1) * u) * v };
                    let g = Grid::new(&c.px, d); let px = build(d, |x, y| {
                        let q = s.px[y as usize * d.w + x as usize]; let (rx, ry) = (q[0].max(0.0).ceil() as i32, q[1].max(0.0).ceil() as i32); let mut o = [0.0; 4]; let mut sum = 0.0; let c = |i: i32, r: i32, m: i32| if i == 0 { 0.0 } else { (i as f32 + 0.5) / (r + 1) as f32 * (m + 1) as f32 - 0.5 };
                        for j in 0..=ry { for i in 0..=rx { let w = get(c(i, rx, mx), c(j, ry, my)); let mut hit = |i: i32, j: i32| { add(&mut o, g.at(x + i as i64, y + j as i64), w); sum += w; }; hit(i, j); if i > 0 { hit(-i, j); } if j > 0 { hit(i, -j); } if i > 0 && j > 0 { hit(-i, -j); } } } if sum == 0.0 { g.at(x, y) } else { o.map(|v| v / sum) }
                    }); return single(Value { px: Arc::new(px), ..c });
                }
                let [sx, sy, ..] = s.first(); let (sx, sy) = (sx.max(0.0), sy.max(0.0)); if sx == 0.0 && sy == 0.0 { return single(c); }
                if wide.b() { let e = Domain { w: d.w + 2 * sx.ceil() as usize, h: d.h + 2 * sy.ceil() as usize, ..d }; c = c.on(e); d = e; }
                if sep.b() || &*kind == "Fast Gaussian" || &*kind == "Gaussian" { return single(Value { px: Arc::new(separable(&c.px, d, &half(&kind, sx), &half(&kind, sy))), ..c }); }
                let (rx, ry) = (sx.ceil() as i64, sy.ceil() as i64); let mut k = vec![]; for j in -ry..=ry { for i in -rx..=rx { let w = profile(&kind, (if sx > 0.0 { i as f32 / sx } else { 0.0 }).hypot(if sy > 0.0 { j as f32 / sy } else { 0.0 })); if w != 0.0 { k.push((i, j, w)); } } } let sum: f32 = k.iter().map(|k| k.2).sum(); for k in &mut k { k.2 /= sum; }
                single(Value { px: Arc::new(gather(&c.px, d, &k)), ..c })
            }
            "BokehImage" => { let (f, a, r, c, s) = get!("Flaps", "Angle", "Roundness", "Catadioptric Size", "Color Shift"); let b = Bokeh { blades: f.i(), angle: a.f(), round: r.f().clamp(0.0, 1.0), inner: c.f().clamp(0.0, 1.0), shift: s.f().clamp(-1.0, 1.0) }; let d = Domain::new(512, 512); single(Value::image(Ty::Color, d, build(d, |x, y| { let c = b.at(x as f32 + 0.5 - 256.0, y as f32 + 0.5 - 256.0, 256.0); [c[0], c[1], c[2], (c[0] + c[1] + c[2]) / 3.0] }))) }
            "BokehBlur" => self.bokeh_blur(at).map(|v| Some(vec![v])),
            "Bilateralblur" => {
                let (c, k, s, t) = get!("Image", "Determinator", "Size", "Threshold"); let c = c.upright(); let (r, t) = (s.i() as i64, t.f()); let Some(d) = c.dom else { return single(c) }; if r < 1 { return single(c); } let k = fill(&k, d); let (g, h) = (Grid::new(&c.px, d), Grid::new(&k.px, d));
                single(Value { px: Arc::new(build(d, |x, y| { let m = h.at(x, y); let mut o = [0.0; 4]; let mut n = 0.0; for j in -r..=r { for i in -r..=r { let q = h.at(x + i, y + j); if ((q[0] - m[0]).abs() + (q[1] - m[1]).abs() + (q[2] - m[2]).abs()) / 3.0 < t { add(&mut o, g.at(x + i, y + j), 1.0); n += 1.0; } } } if n == 0.0 { g.at(x, y) } else { o.map(|v| v / n) } })), ..c })
            }
            "DilateErode" => {
                let (m, s, t, f, k) = get!("Mask", "Size", "Type", "Falloff Size", "Falloff"); let (m, n) = (m.upright(), s.i()); let Some(d) = m.dom else { return single(m) }; if n == 0 { return single(m); }
                single(match t.text.as_deref() {
                    Some("Threshold") => { let on: Vec<bool> = m.px.iter().map(|p| p[0] > 0.5).collect(); let edge = signed(&on, d); let (n, f) = (n as f32, f.f()); from_floats(d, edge.into_par_iter().map(|e| { let v = n - e; if f <= 0.0 { (v > 0.0) as u8 as f32 } else { (v / f).clamp(0.0, 1.0) } }).collect()) }
                    Some("Distance") => from_floats(d, disc(&m.px, d, n)),
                    Some("Feather") => Value { px: Arc::new(feather(&m.px, d, n.abs(), k.text.as_deref().unwrap_or("Smooth"), n < 0)), ..m }, _ => steps(&m, n),
                })
            }
            "Filter" => {
                let (c, f, t) = get!("Image", "Fac", "Type"); let c = c.upright(); let Some(d) = c.dom else { return single(c) }; let f = f.on(d); let g = Grid::new(&c.px, d); let t = t.text.as_deref().unwrap_or("Soften").to_string();
                let near = |x: i64, y: i64, k: &[f32; 9]| { let mut o = [0.0; 4]; for (i, w) in k.iter().enumerate() { if *w != 0.0 { add(&mut o, g.at(x + i as i64 % 3 - 1, y + i as i64 / 3 - 1), *w); } } o };
                let edge = match t.as_str() { "Laplace" => Some([-0.125, -0.125, -0.125, -0.125, 1.0, -0.125, -0.125, -0.125, -0.125]), "Sobel" => Some([1.0, 0.0, -1.0, 2.0, 0.0, -2.0, 1.0, 0.0, -1.0]), "Prewitt" => Some([1.0, 0.0, -1.0, 1.0, 0.0, -1.0, 1.0, 0.0, -1.0]), "Kirsch" => Some([5.0, -3.0, -2.0, 5.0, -3.0, -2.0, 5.0, -3.0, -2.0]), _ => None }; let plain = KERNELS.iter().find(|k| k.0 == t).map_or(KERNELS[0].1, |k| k.1);
                single(Value { px: Arc::new(build(d, |x, y| { let c = g.at(x, y); let v = match &edge { Some(k) => { let u: [f32; 9] = std::array::from_fn(|i| k[i / 3 + i % 3 * 3]); zip(near(x, y, k), near(x, y, &u), f32::hypot) } None => near(x, y, &plain) }; let o = lerp(c, v, f.at((y * g.w + x) as usize)[0]); [o[0].max(0.0), o[1].max(0.0), o[2].max(0.0), if edge.is_some() { c[3] } else { o[3].max(0.0) }] })), ..c })
            }
            "Despeckle" => {
                let (c, f, a, b) = get!("Image", "Fac", "Color Threshold", "Neighbor Threshold"); let c = c.upright(); let Some(d) = c.dom else { return single(c) }; let f = f.on(d); let (a, b) = (a.f(), b.f()); let g = Grid::new(&c.px, d); let far = |p: P, q: P| (0..3).any(|i| (p[i] - q[i]).abs() > a);
                single(Value { px: Arc::new(build(d, |x, y| { let c = g.at(x, y); let (mut mean, mut odd, mut no) = ([0.0; 4], [0.0; 4], 0.0); for j in -1i64..=1 { for i in -1i64..=1 { let w = match i.abs() + j.abs() { 0 => continue, 1 => 1.0, _ => std::f32::consts::FRAC_1_SQRT_2 }; let q = g.at(x + i, y + j); add(&mut mean, q, w); if far(q.map(|v| v * w), c) { add(&mut odd, q, w); no += w; } } } const ALL: f32 = 4.0 + 4.0 * std::f32::consts::FRAC_1_SQRT_2; if no == 0.0 || no / ALL < b || !far(mean.map(|v| v / ALL), c) { return c; } lerp(c, odd.map(|v| v / no), f.at((y * g.w + x) as usize)[0]) })), ..c })
            }
            "AntiAliasing" => { let (c, t, k, r) = get!("Image", "Threshold", "Contrast Limit", "Corner Rounding"); single(crate::smaa::filter(&c.upright(), &crate::smaa::Options { threshold: t.f().clamp(0.0, 1.0) / 2.0, contrast: k.f().max(0.0), rounding: r.f().clamp(0.0, 1.0) })) }
            "Pixelate" => { let (c, s) = get!("Color", "Size"); let c = c.upright(); let s = s.i() as usize; let Some(d) = c.dom else { return single(c) }; if s < 2 { return single(c); } let (w, h) = (d.w.div_ceil(s), d.h.div_ceil(s)); let small: Vec<P> = (0..w * h).into_par_iter().map(|i| { let (x, y) = (i % w * s, i / w * s); let (mut o, mut n) = ([0.0; 4], 0.0); for y in y..(y + s).min(d.h) { for x in x..(x + s).min(d.w) { add(&mut o, c.px[y * d.w + x], 1.0); n += 1.0; } } o.map(|v| v / n) }).collect(); single(Value { px: Arc::new(build(d, |x, y| small[y as usize / s * w + x as usize / s])), ..c }) }
            "Kuwahara" => self.kuwahara(at).map(|v| Some(vec![v])),
            "Inpaint" => {
                let (c, s) = get!("Image", "Size"); let c = c.upright(); let s = s.i(); let Some(d) = c.dom else { return single(c) }; if s < 1 { return single(c); } let on: Vec<bool> = c.px.iter().map(|p| p[3] >= 1.0).collect(); if !on.contains(&true) { return single(c); } let near = nearest(&on, d.w, d.h);
                let first: Vec<P> = near.par_iter().map(|(_, i)| c.px[*i as usize]).collect(); let reach: Vec<i32> = near.par_iter().map(|(e, _)| ((e.sqrt() * std::f32::consts::FRAC_1_SQRT_2) as i32).min(s)).collect(); let soft = varying(&first, d, &reach, s);
                single(Value { px: Arc::new(c.px.par_iter().enumerate().map(|(i, p)| if on[i] || near[i].0 > (s * s) as f32 { *p } else { zip(*p, soft[i], |a, b| a + (1.0 - p[3]) * b) }).collect()), ..c })
            }
            "MaskToSDF" => {
                let m = self.input(at, 0)?.upright(); let Some(d) = m.dom else { return Ok(Some(vec![zero(Ty::Float), zero(Ty::IntVec)])) }; let on: Vec<bool> = m.px.iter().map(|p| p[0] > 0.0).collect(); let out: Vec<bool> = on.iter().map(|b| !b).collect(); let a = nearest(&on, d.w, d.h); let b = nearest(&out, d.w, d.h);
                // Inside, the nearest pixel of the edge: the marked one beside the nearest unmarked one.
                let edge = border(&on, d); let e = nearest(&edge, d.w, d.h); let v = (0..d.len()).into_par_iter().map(|i| if on[i] { if b[i].0.is_finite() { -e[i].0.sqrt() } else { 0.0 } } else if a[i].0.is_finite() { a[i].0.sqrt() } else { 0.0 }).collect(); let near = e.par_iter().map(|(_, i)| if *i == u32::MAX { [0.0; 4] } else { [(*i as usize % d.w) as f32, (*i as usize / d.w) as f32, 0.0, 0.0] }).collect(); Ok(Some(vec![from_floats(d, v), Value::image(Ty::IntVec, d, near)]))
            }
            "Convolve" => { let (c, t, u) = get!("Image", "Kernel Data Type", "Normalize Kernel"); let k = if t.text.as_deref() == Some("Color") { self.get(at, "Color Kernel")? } else { self.get(at, "Float Kernel")?.map(Ty::Float, |p| [p[0]; 4]) }; single(convolve(&c.upright(), &k.upright(), u.b())) }
            "VecBlur" => self.vector_blur(at).map(|v| Some(vec![v])),
            "Defocus" => self.defocus(at).map(|v| Some(vec![v])),
            "Denoise" => {
                let (c, a, m, h) = get!("Image", "Albedo", "Normal", "HDR"); let c = c.upright(); let Some(d) = c.dom else { return single(c) }; let a = a.dom.map(|_| a.on(d)); let m = m.dom.map(|_| m.on(d)); let v = (self.env.denoise)(&c, a.as_ref(), m.as_ref(), h.b())?; single(Value { px: Arc::new(v), ..c })
            }
            _ => Ok(None),
        }
    }
    fn bokeh_blur(&mut self, at: At<'a>) -> Result<Value> {
        let (c, b, s, m, wide) = (self.get(at, "Image")?.upright(), self.get(at, "Bokeh")?, self.get(at, "Size")?, self.get(at, "Mask")?, self.get(at, "Extend Bounds")?); let Some(mut d) = c.dom else { return Ok(c) }; let mut c = c;
        if s.is_single() {
            let r = s.f().max(0.0) as i64; if r == 0 { return Ok(c); } if wide.b() { let e = Domain { w: d.w + 2 * r as usize, h: d.h + 2 * r as usize, ..d }; c = c.on(e); d = e; }
            let k = kernel(&b, r); let g = Grid::new(&c.px, d); let (m, k) = (m.on(d), &k); let whole = m.is_single() && m.f() > 0.0; if m.is_single() && !whole { return Ok(c); }
            if whole && r > 12 { let n = 2 * r as usize + 1; let mut q = vec![[0.0; 4]; n * n]; for (i, j, w) in k { q[((-j + r) as usize) * n + (-i + r) as usize] = *w; } return Ok(convolve_border(&c, &Value::image(Ty::Color, Domain::new(n, n), q))); }
            return Ok(Value { px: Arc::new(build(d, |x, y| { if m.at((y * g.w + x) as usize)[0] <= 0.0 { return g.at(x, y); } let mut o = [0.0; 4]; let mut n = [0.0; 4]; for (i, j, w) in k { let q = g.at(x + i, y + j); for z in 0..4 { o[z] += q[z] * w[z]; n[z] += w[z]; } } std::array::from_fn(|z| if n[z] != 0.0 { o[z] / n[z] } else { 0.0 }) })), ..c });
        }
        // Each pixel spreads as far as its own size, and gathers from those that reach it.
        let s = s.on(d); let most = s.px.par_iter().map(|p| p[0]).reduce(|| 0.0, f32::max).ceil() as i64; let e = Domain::new(1, 1); let b = Value { dom: Some(b.dom.unwrap_or(e)), ..b }; let shape = b.with_options(Interp::Bilinear, [Ext::Extend; 2]); let q = shape.sampler(); let bd = shape.dom.unwrap_or(e); let g = Grid::new(&c.px, d); let gs = Grid::new(&s.px, d); let m = m.on(d);
        Ok(Value { px: Arc::new(build(d, |x, y| {
            if m.at((y * g.w + x) as usize)[0] <= 0.0 { return g.at(x, y); } let own = gs.at(x, y)[0].max(0.0); let mut o = g.at(x, y); let mut n = [1.0; 4];
            for j in -most..=most { for i in -most..=most { if (i, j) == (0, 0) { continue; } let k = own.min(gs.at(x + i, y + j)[0]); if (i.abs().max(j.abs())) as f32 > k || k <= 0.0 { continue; } let uv = [(0.5 - i as f32 / (k + 0.5) * 0.5) * bd.w as f32, (0.5 - j as f32 / (k + 0.5) * 0.5) * bd.h as f32]; let w = q.at(uv.into(), Default::default()); let c = g.at(x + i, y + j); for z in 0..4 { o[z] += c[z] * w[z]; n[z] += w[z]; } } } zip(o, n, |a, b| a / b)
        })), ..c })
    }
}
/// Pixels of a mask that have an unmarked neighbour beside, above or below.
fn border(on: &[bool], d: Domain) -> Vec<bool> { let (w, h) = (d.w, d.h); (0..d.len()).into_par_iter().map(|i| { let (x, y) = (i % w, i / w); on[i] && ((x > 0 && !on[i - 1]) || (x + 1 < w && !on[i + 1]) || (y > 0 && !on[i - w]) || (y + 1 < h && !on[i + w])) }).collect() }
/// Distance to the mask outside it, less than 0 inside, counted from its outermost pixels.
fn signed(on: &[bool], d: Domain) -> Vec<f32> { let out: Vec<bool> = on.iter().map(|b| !b).collect(); let a = nearest(on, d.w, d.h); let b = nearest(&out, d.w, d.h); (0..d.len()).into_par_iter().map(|i| if on[i] { -b[i].0.sqrt() } else { a[i].0.sqrt() }).collect() }
fn gather(px: &[P], d: Domain, k: &[(i64, i64, f32)]) -> Vec<P> { let g = Grid::new(px, d); build(d, |x, y| { let mut o = [0.0; 4]; for (i, j, w) in k { add(&mut o, g.at(x + i, y + j), *w); } o }) }
/// The aperture's picture at every place of a square this far around the middle.
fn kernel(b: &Value, r: i64) -> Vec<(i64, i64, P)> {
    let e = Domain::new(1, 1); let d = b.dom.unwrap_or(e); let v = Value { dom: Some(d), ..b.clone() }.with_options(Interp::Bilinear, [Ext::Extend; 2]); let q = v.sampler(); let n = (2 * r + 1) as f32; let mut o = vec![];
    for j in -r..=r { for i in -r..=r { let w = q.at([((r - i) as f32 + 0.5) / n * d.w as f32, ((r - j) as f32 + 0.5) / n * d.h as f32].into(), Default::default()); if w != [0.0; 4] { o.push((i, j, w)); } } } o
}

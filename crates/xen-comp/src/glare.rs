//! Light that spills out of bright places, convolution, and Kuwahara's painterly smoothing.
use crate::{blur::*, eval::*, image::*, shade::{hsv_to_rgb, rgb_to_hsv}};
use rayon::prelude::*;
use std::sync::Arc;
use xen_core::{glam::Vec2, Result};

type C = [f32; 2];
/// In-place FFT of a row whose length is a power of two.
fn fft(a: &mut [C], inv: bool) {
    let n = a.len(); if n < 2 { return; } let mut j = 0; for i in 1..n { let mut b = n >> 1; while j & b != 0 { j ^= b; b >>= 1; } j |= b; if i < j { a.swap(i, j); } }
    let tw: Vec<C> = (0..n / 2).map(|k| { let (s, c) = ((if inv { 2.0 } else { -2.0 }) * std::f64::consts::PI * k as f64 / n as f64).sin_cos(); [c as f32, s as f32] }).collect();
    let mut l = 2; while l <= n { let st = n / l; for c in a.chunks_exact_mut(l) { let (x, y) = c.split_at_mut(l / 2); for k in 0..l / 2 { let w = tw[k * st]; let v = [y[k][0] * w[0] - y[k][1] * w[1], y[k][0] * w[1] + y[k][1] * w[0]]; let u = x[k]; x[k] = [u[0] + v[0], u[1] + v[1]]; y[k] = [u[0] - v[0], u[1] - v[1]]; } } l *= 2; }
}
fn fft2(a: &mut Vec<C>, w: usize, h: usize, inv: bool) {
    let flip = |a: &[C], w: usize, h: usize| { let mut o = vec![[0.0; 2]; w * h]; o.par_chunks_mut(h).enumerate().for_each(|(x, c)| for (y, o) in c.iter_mut().enumerate() { *o = a[y * w + x]; }); o };
    a.par_chunks_mut(w).for_each(|r| fft(r, inv)); let mut b = flip(a, w, h); b.par_chunks_mut(h).for_each(|r| fft(r, inv)); *a = flip(&b, h, w);
}
/// Correlation with a kernel: black outside, or the border repeated. Two channels share a transform, as real and imaginary part.
fn correlate(px: &[P], d: Domain, k: &[P], kd: Domain, extend: bool) -> Vec<P> {
    let (cx, cy) = ((kd.w / 2) as i64, (kd.h / 2) as i64); let g = Grid::new(px, d); let inside = |x: i64, y: i64| x >= 0 && y >= 0 && x < g.w && y < g.h;
    if kd.len() <= 144 { return build(d, |x, y| { let mut o = [0.0; 4]; for j in 0..kd.h as i64 { for i in 0..kd.w as i64 { let (u, v) = (x + i - cx, y + j - cy); if extend || inside(u, v) { let (p, w) = (g.at(u, v), k[(j * kd.w as i64 + i) as usize]); for c in 0..4 { o[c] += p[c] * w[c]; } } } } o }); }
    let (px_, py) = if extend { (cx as usize, cy as usize) } else { (0, 0) }; let (w, h) = ((d.w + px_ * 2 + kd.w).next_power_of_two(), (d.h + py * 2 + kd.h).next_power_of_two()); let mut out = vec![[0.0; 4]; d.len()];
    for c in [0, 2] {
        let mut a = vec![[0.0f32; 2]; w * h]; for (y, r) in a.chunks_mut(w).enumerate().take(d.h + 2 * py) { for (x, o) in r.iter_mut().enumerate().take(d.w + 2 * px_) { let p = g.at(x as i64 - px_ as i64, y as i64 - py as i64); *o = [p[c], p[c + 1]]; } }
        // The kernel mirrored about its middle turns convolution into correlation.
        let mut b = vec![[0.0f32; 2]; w * h]; for j in 0..kd.h { for i in 0..kd.w { let (x, y) = ((cx - i as i64).rem_euclid(w as i64) as usize, (cy - j as i64).rem_euclid(h as i64) as usize); let p = k[j * kd.w + i]; b[y * w + x] = [p[c], p[c + 1]]; } }
        fft2(&mut a, w, h, false); fft2(&mut b, w, h, false);
        // Split each into the spectra of its two real pictures, multiply, and put them together again.
        let mut o = vec![[0.0f32; 2]; w * h]; o.par_chunks_mut(w).enumerate().for_each(|(y, r)| { let my = (h - y) % h; for (x, o) in r.iter_mut().enumerate() { let m = my * w + (w - x) % w; let i = y * w + x; let two = |a: &[C]| { let (p, q) = (a[i], a[m]); ([(p[0] + q[0]) * 0.5, (p[1] - q[1]) * 0.5], [(p[1] + q[1]) * 0.5, (q[0] - p[0]) * 0.5]) }; let mul = |a: C, b: C| [a[0] * b[0] - a[1] * b[1], a[0] * b[1] + a[1] * b[0]]; let ((a0, a1), (b0, b1)) = (two(&a), two(&b)); let (u, v) = (mul(a0, b0), mul(a1, b1)); *o = [u[0] - v[1], u[1] + v[0]]; } });
        fft2(&mut o, w, h, true); let s = 1.0 / (w * h) as f32; out.par_chunks_mut(d.w).enumerate().for_each(|(y, r)| for (x, p) in r.iter_mut().enumerate() { let v = o[(y + py) * w + x + px_]; p[c] = v[0] * s; p[c + 1] = v[1] * s; });
    }
    out
}
fn shares(k: &[P]) -> Vec<P> { let s = k.par_iter().cloned().reduce(|| [0.0; 4], |a, b| zip(a, b, |a, b| a + b)); k.iter().map(|p| zip(*p, s, |a, s| if s != 0.0 { a / s } else { 0.0 })).collect() }
pub fn convolve(c: &Value, k: &Value, normal: bool) -> Value { let Some(d) = c.dom else { return c.clone() }; let kd = k.dom.unwrap_or(Domain::new(1, 1)); if kd.is_empty() { return c.clone(); } let k = if normal { shares(&k.px) } else { k.px.to_vec() }; Value { px: Arc::new(correlate(&c.px, d, &k, kd, false)), ..c.clone() } }
pub fn convolve_border(c: &Value, k: &Value) -> Value { let (Some(d), Some(kd)) = (c.dom, k.dom) else { return c.clone() }; Value { px: Arc::new(correlate(&c.px, d, &shares(&k.px), kd, true)), ..c.clone() } }

fn smooth(g: &Grid, x: f32, y: f32) -> P { let (x, y) = (x - 0.5, y - 0.5); let (i, j) = (x.floor(), y.floor()); let (a, b) = (x - i, y - j); let (i, j) = (i as i64, j as i64); let mut o = [0.0; 4]; add(&mut o, g.at(i, j), (1.0 - a) * (1.0 - b)); add(&mut o, g.at(i + 1, j), a * (1.0 - b)); add(&mut o, g.at(i, j + 1), (1.0 - a) * b); add(&mut o, g.at(i + 1, j + 1), a * b); o }
fn resize(px: &[P], from: Domain, to: Domain) -> Vec<P> { if from == to { return px.to_vec(); } let g = Grid::new(px, from); let (u, v) = (from.w as f32 / to.w as f32, from.h as f32 / to.h as f32); build(to, |x, y| smooth(&g, (x as f32 + 0.5) * u, (y as f32 + 0.5) * v)) }
/// Weighted bilinear samples around each new pixel, the same offsets and weights across and down: rows first, then columns.
fn sep(px: &[P], from: Domain, to: Domain, taps: &[(f32, f32)]) -> Vec<P> {
    let axis = |n: usize, m: usize| -> Vec<Vec<(usize, f32)>> { let k = n as f32 / m as f32; (0..m).map(|i| { let mut o: Vec<(usize, f32)> = vec![]; for (d, w) in taps { let q = (i as f32 + 0.5) * k + d - 0.5; let a = q - q.floor(); for (j, w) in [(q.floor(), w * (1.0 - a)), (q.floor() + 1.0, w * a)] { let j = j.clamp(0.0, n as f32 - 1.0) as usize; if w == 0.0 { continue; } match o.iter_mut().find(|t| t.0 == j) { Some(t) => t.1 += w, None => o.push((j, w)) } } } o }).collect() };
    let (ax, ay) = (axis(from.w, to.w), axis(from.h, to.h)); let mut a = vec![[0.0; 4]; to.w * from.h];
    a.par_chunks_mut(to.w).zip(px.par_chunks(from.w)).for_each(|(o, r)| for (o, t) in o.iter_mut().zip(&ax) { for (j, w) in t { add(o, r[*j], *w); } });
    let mut b = vec![[0.0; 4]; to.len()]; b.par_chunks_mut(to.w).zip(&ay).for_each(|(o, t)| for (j, w) in t { for (o, p) in o.iter_mut().zip(&a[j * to.w..][..to.w]) { add(o, *p, *w); } }); b
}
/// A pyramid of halved pictures, blurred on the way up (Jimenez 2014, "Next Generation Post Processing in Call of Duty: Advanced Warfare").
fn bloom(px: Vec<P>, d: Domain, size: f32) -> Vec<P> {
    let n = (size * d.w.min(d.h) as f32).max(1.0).log2().floor() as usize; if n < 1 { return px; } let mut all = vec![(px, d)];
    for i in 1..n {
        let (px, d) = &all[i - 1]; let to = Domain::new((d.w / 2).max(1), (d.h / 2).max(1)); let g = Grid::new(px, *d); let (u, v) = (d.w as f32 / to.w as f32, d.h as f32 / to.h as f32);
        // In the first step each group of four holds back its brightest samples, which would flicker (Karis 2013).
        let o = if i > 1 { let mut o = sep(px, *d, to, &[(-1.0, 0.5), (1.0, 0.5)]); let q = sep(px, *d, to, &[(-2.0, 0.25), (0.0, 0.5), (2.0, 0.25)]); o.par_iter_mut().zip(&q).for_each(|(o, q)| *o = zip(*o, *q, |a, b| (a + b) * 0.5)); o } else { build(to, |x, y| {
            let (cx, cy) = ((x as f32 + 0.5) * u, (y as f32 + 0.5) * v); let take = |a: i32, b: i32| { let c = smooth(&g, cx + a as f32, cy + b as f32); (c, 1.0 / (1.0 + c[0].max(c[1]).max(c[2]))) }; let mut o = [0.0; 4];
            let mut four = |q: [(P, f32); 4], k: f32| { let s: f32 = q.iter().map(|q| q.1).sum(); for (c, w) in q { add(&mut o, c, w * k / s); } }; four([take(-1, -1), take(1, -1), take(-1, 1), take(1, 1)], 0.5);
            let nine: [(P, f32); 9] = std::array::from_fn(|i| take(i as i32 % 3 * 2 - 2, i as i32 / 3 * 2 - 2)); for i in [0, 1, 3, 4] { four([nine[i], nine[i + 1], nine[i + 3], nine[i + 4]], 0.125); } o
        }) }; all.push((o, to));
    }
    let (mut up, mut ud) = all.pop().unwrap_or((vec![[0.0; 4]], Domain::new(1, 1))); while let Some((px, d)) = all.pop() { let mut o = sep(&up, ud, d, &[(-0.5, 0.25), (0.0, 0.5), (0.5, 0.25)]); add_all(&mut o, &px); up = o; ud = d; }
    up.iter().map(|p| p.map(|v| v / n as f32)).collect()
}
/// The eye's own scatter for a normal observer (Spencer et al. 1995, "Physically-Based Glare Effects for Digital Images"); the size sets how many degrees the picture spans.
fn fog(px: &[P], d: Domain, size: f32) -> Vec<P> {
    let deg = 180.0 - 170.0 * size.clamp(0.0, 1.0).cbrt(); let k = deg / d.w.max(d.h) as f32; let kd = Domain::new(d.w * 2 + 1, d.h * 2 + 1); let (cx, cy) = (d.w as i64, d.h as i64);
    let kernel = build(kd, |x, y| { let t = ((x - cx) as f32).hypot((y - cy) as f32) * k; let v = 0.384 * 2.61e6 * (-(t / 0.02).powi(2)).exp() + 0.478 * 20.91 / (t + 0.02).powi(3) + 0.138 * 72.37 / (t + 0.02).powi(2); [v; 4] }); correlate(px, d, &shares(&kernel), kd, false)
}
fn add_all(o: &mut [P], p: &[P]) { o.par_iter_mut().zip(p).for_each(|(o, p)| add(o, *p, 1.0)); }
fn streaks(px: &[P], d: Domain, count: i32, angle: f32, steps: i32, fade: f32, tint: f32) -> Vec<P> {
    let mut out = vec![[0.0; 4]; d.len()];
    for s in 0..count {
        let dir = Vec2::from_angle(std::f32::consts::TAU * s as f32 / count as f32 + angle); let mut a = px.to_vec();
        for i in 0..steps { let reach = 4f32.powi(i); let m = 1.0 - tint.powi(i + 1); let q = Value::image(Ty::Color, d, a); let g = q.sampler(); let one = |j: i32| { let c = [[1.0; 3], [1.0, m, m], [m, m, 1.0], [m, 1.0, m]][j as usize]; let f = fade.powf(reach * j as f32); (dir * reach * j as f32, [c[0] * f, c[1] * f, c[2] * f, f]) }; let taps: Vec<_> = (0..4).map(one).collect();
            a = build(d, |x, y| { let p = Vec2::new(x as f32 + 0.5, y as f32 + 0.5); let mut o = [0.0; 4]; for (v, w) in &taps { let c = g.bilinear(p + *v); for k in 0..4 { o[k] += c[k] * w[k]; } } o }); }
        add_all(&mut out, &a);
    }
    let k = 1.0 / (8 * steps.max(1)) as f32; out.par_iter_mut().for_each(|p| *p = p.map(|v| v * k)); out
}
fn star(px: &[P], d: Domain, diagonal: bool, steps: i32, fade: f32) -> Vec<P> {
    let line = |v: &mut [P]| for s in 1..steps.max(1) as usize { let n = v.len(); let mut one = |i: usize| { let mut o = v[i].map(|c| c * (1.0 - fade)); if i >= s { add(&mut o, v[i - s], fade / 2.0); } if i + s < n { add(&mut o, v[i + s], fade / 2.0); } v[i] = o; }; for i in 0..n { one(i); } for i in (0..n).rev() { one(i); } };
    let (w, h) = (d.w, d.h); let run = |paths: Vec<Vec<usize>>| { let mut o = vec![[0.0; 4]; d.len()]; let lines: Vec<Vec<P>> = paths.par_iter().map(|p| { let mut v: Vec<P> = p.iter().map(|i| px[*i]).collect(); line(&mut v); v }).collect(); for (p, l) in paths.iter().zip(lines) { for (i, v) in p.iter().zip(l) { o[*i] = v; } } o };
    let mut o = if diagonal { run((0..w + h - 1).map(|k| (0..w).filter_map(|x| { let y = x as i64 + h as i64 - 1 - k as i64; (0..h as i64).contains(&y).then_some(y as usize * w + x) }).collect()).collect()) } else { run((0..h).map(|y| (0..w).map(|x| y * w + x).collect()).collect()) };
    let b = if diagonal { run((0..w + h - 1).map(|k| (0..w).filter_map(|x| { let y = k as i64 - x as i64; (0..h as i64).contains(&y).then_some(y as usize * w + x) }).collect()).collect()) } else { run((0..w).map(|x| (0..h).map(|y| y * w + x).collect()).collect()) }; add_all(&mut o, &b); o
}
/// Reflections between lenses, as mirrored and scaled copies: places, widths and strengths measured from Blender's result.
fn ghosts(px: &[P], d: Domain, steps: i32, tint: f32) -> Vec<P> {
    let set: &[(f32, f32, f32)] = match steps { ..=2 => &[(-1.6, 18.0, 0.133), (-0.8, 9.0, 0.028), (-0.35, 2.5, 0.011), (0.42, 2.5, 0.016), (0.7, 9.0, 0.0115), (0.85, 5.5, 0.06)], 3 => &[(-2.15, 16.0, 0.081), (-1.35, 10.0, 0.052), (-0.82, 9.0, 0.066), (-0.48, 3.5, 0.034), (0.42, 2.5, 0.022), (0.7, 7.5, 0.045), (1.0, 13.0, 0.048), (1.3, 8.5, 0.028), (1.9, 14.0, 0.072)], _ => &[(-2.35, 17.0, 0.206), (-1.3, 13.0, 0.084), (-0.68, 7.0, 0.092), (-0.55, 3.8, 0.055), (0.35, 2.3, 0.03), (0.6, 4.0, 0.024), (1.05, 12.0, 0.104), (1.3, 13.0, 0.17), (2.4, 18.0, 0.063)] };
    let more = 1.6f32.powi((steps - 4).max(0)); let hue = match steps { ..=2 => [0.675, 0.611, 0.92], 3 => [0.632, 0.58, 0.739], _ => [0.598, 0.566, 0.645] }; let hue = hue.map(|h: f32| 1.0 - (1.0 - h) * (tint * 2.0).min(1.6)); let m = Vec2::new(d.w as f32, d.h as f32) * 0.5; let mut o = vec![[0.0; 4]; d.len()];
    for (s, r, w) in set { let k = half("Gaussian", r / s.abs() * 3.0); let b = Value::image(Ty::Color, d, separable(px, d, &k, &k)); let q = b.sampler(); let f = w / (s * s) * more; let one = build(d, |x, y| { let p = Vec2::new(x as f32 + 0.5, y as f32 + 0.5) - m; let c = q.bilinear(p / *s + m); [c[0] * f * hue[0], c[1] * f * hue[1], c[2] * f * hue[2], c[3] * f] }); add_all(&mut o, &one); } o
}
fn beams(px: &[P], d: Domain, sun: P, size: f32, jitter: f32) -> Vec<P> {
    let q = Grid::new(px, d); let s = Vec2::new(sun[0] * d.w as f32, sun[1] * d.h as f32); let most = size.max(0.0) * (d.w as f32).hypot(d.h as f32);
    build(d, |x, y| { let p = Vec2::new(x as f32 + 0.5, y as f32 + 0.5); let v = s - p; let l = v.length(); let n = most.min(l).ceil().max(1.0) as i32; let dir = if l > 0.0 { v / l } else { v }; let mut o = [0.0; 4]; let mut sum = 0.0; let shift = if jitter > 0.0 { (p.dot(Vec2::new(12.9898, 78.233)).sin() * 43_758.547).fract().abs() * jitter } else { 0.0 };
        for i in 0..n { let t = i as f32 + shift; let w = (1.0 - i as f32 / (n - 1).max(1) as f32).powi(2); let at = p + dir * t; if at.x >= 0.0 && at.y >= 0.0 && at.x <= d.w as f32 && at.y <= d.h as f32 { add(&mut o, smooth(&q, at.x, at.y), w); } sum += w; } if sum > 0.0 { o.map(|v| v / sum) } else { q.at(x, y) } })
}

impl<'a> Ev<'a> {
    pub fn glare(&mut self, at: At<'a>) -> Result<Option<Vec<Value>>> {
        if at.node.idname != "CompositorNodeGlare" { return Ok(None); } let mut g = |k: &str| self.get(at, k);
        let (c, t, q) = (g("Image")?.upright(), g("Type")?.text.unwrap_or_else(|| "Streaks".into()), g("Quality")?.text.unwrap_or_else(|| "Medium".into())); let (lo, soft, clamp, most) = (g("Highlights Threshold")?.f().max(0.0), g("Highlights Smoothness")?.f().max(0.0), g("Clamp Highlights")?.b(), g("Maximum Highlights")?.f()); let (strength, sat, tint) = (g("Strength")?.f().max(0.0), g("Saturation")?.f().max(0.0), g("Tint")?.first());
        let Some(d) = c.dom else { return Ok(Some(vec![c, zero(Ty::Color), zero(Ty::Color)])) }; let part = match &*q { "Medium" => 2, "Low" => 4, _ => 1 }; let small = Domain::new(d.w.div_ceil(part), d.h.div_ceil(part));
        // Averages over blocks, then what stands out over the threshold, with a soft knee.
        let b = Grid::new(&c.px, d); let bright = build(small, |x, y| { let mut o = [0.0; 4]; let mut n = 0.0; for j in y * part as i64..((y + 1) * part as i64).min(b.h) { for i in x * part as i64..((x + 1) * part as i64).min(b.w) { add(&mut o, b.at(i, j), 1.0); n += 1.0; } } let o = o.map(|v| (v / n).max(0.0)); let v = o[0].max(o[1]).max(o[2]); let k = if v < lo + soft { if soft > 0.0 { (v - lo + soft).clamp(0.0, 2.0 * soft).powi(2) / (4.0 * soft) } else { 0.0 } } else { v - lo }; let k = if clamp { k.min(most) } else { k }; let k = if v > 0.0 { k / v } else { 0.0 }; [o[0] * k, o[1] * k, o[2] * k, 1.0] });
        let mut n = |k: &str| self.get(at, k); let size = n("Size")?.f().clamp(0.0, 1.0); let (steps, fade, mix) = (n("Iterations")?.i().clamp(2, 5), n("Fade")?.f().clamp(0.75, 1.0), n("Color Modulation")?.f().clamp(0.0, 1.0));
        let o = match &*t {
            "Bloom" => bloom(bright.clone(), small, size), "Fog Glow" => fog(&bright, small, size), "Simple Star" => star(&bright, small, n("Diagonal Star")?.b(), steps, fade), "Ghosts" => ghosts(&bright, small, steps, mix), "Sun Beams" => { let (s, j) = (n("Sun Position")?.first(), n("Jitter")?.f()); beams(&bright, small, s, size, j) }
            "Kernel" => { let k = if n("Kernel Data Type")?.text.as_deref() == Some("Color") { n("Color Kernel")? } else { n("Float Kernel")?.map(Ty::Float, |p| [p[0]; 4]) }.upright(); if k.is_single() { bright.clone() } else { let b = Value::image(Ty::Color, small, bright.clone()); convolve(&b, &k, true).px.to_vec() } } _ => { let (k, a) = (n("Streaks")?.i().clamp(1, 16), n("Streaks Angle")?.f()); streaks(&bright, small, k, a, steps, fade, mix) }
        };
        let o: Vec<P> = resize(&o, small, d).par_iter().map(|p| { let mut p = *p; if sat != 1.0 { let h = rgb_to_hsv(p); let v = hsv_to_rgb([h[0], (h[1] * sat).clamp(0.0, 1.0), h[2]]); p = [v[0], v[1], v[2], 1.0]; } [p[0] * strength * tint[0], p[1] * strength * tint[1], p[2] * strength * tint[2], 1.0] }).collect(); let o = Value::image(Ty::Color, d, o);
        Ok(Some(vec![Self::pix(Ty::Color, [&c, &o], |[c, g]| [c[0] + g[0], c[1] + g[1], c[2] + g[2], c[3]]), o, Value::image(Ty::Color, d, resize(&bright, small, d))]))
    }
    /// The mean of the calmest neighbouring region: of four squares, or of eight sectors along the picture's own direction (Kyprianidis et al. 2009, 2010).
    pub fn kuwahara(&mut self, at: At<'a>) -> Result<Value> {
        let mut g = |k: &str| self.get(at, k); let (c, size, t) = (g("Image")?.upright(), g("Size")?, g("Type")?); let (uni, sharp, ecc) = (g("Uniformity")?.i().max(0), g("Sharpness")?.f().clamp(0.0, 1.0), g("Eccentricity")?.f().clamp(0.0, 2.0)); let Some(d) = c.dom else { return Ok(c) }; let size = size.on(d); let q = Grid::new(&c.px, d); let r = |x: i64, y: i64| size.at((y * d.w as i64 + x) as usize)[0].max(0.0);
        if t.text.as_deref() == Some("Classic") {
            return Ok(Value { px: Arc::new(build(d, |x, y| { let r = r(x, y) as i64; if r == 0 { return q.at(x, y); } let mut best = (f64::MAX, [0.0; 4]);
                for (a, b) in [(-1, -1), (1, -1), (-1, 1), (1, 1)] { let (x0, x1) = (x + r * a.min(0), x + r * a.max(0)); let (y0, y1) = (y + r * b.min(0), y + r * b.max(0)); let (mut s, mut s2, mut n) = ([0f64; 4], [0f64; 4], 0.0); for v in y0.max(0)..=y1.min(q.h - 1) { for u in x0.max(0)..=x1.min(q.w - 1) { let p = q.at(u, v); for k in 0..4 { s[k] += p[k] as f64; s2[k] += (p[k] as f64).powi(2); } n += 1.0; } } let m = s.map(|v| v / n); let v = (0..3).map(|k| s2[k] / n - m[k] * m[k]).sum::<f64>(); if v < best.0 { best = (v, m.map(|v| v as f32)); } } best.1 })), ..c });
        }
        // How the picture changes around each pixel, smoothed, gives a direction and how marked it is.
        let tensor = build(d, |x, y| { let at = |i, j| q.at(x + i, y + j); let grad = |a: [P; 6]| -> P { std::array::from_fn(|k| (0.182 * (a[0][k] - a[1][k] + a[4][k] - a[5][k]) + 0.636 * (a[2][k] - a[3][k])) * 0.5) }; let gx = grad([at(1, 1), at(-1, 1), at(1, 0), at(-1, 0), at(1, -1), at(-1, -1)]); let gy = grad([at(1, 1), at(1, -1), at(0, 1), at(0, -1), at(-1, 1), at(-1, -1)]); let dot = |a: P, b: P| a[0] * b[0] + a[1] * b[1] + a[2] * b[2]; [dot(gx, gx), dot(gx, gy), dot(gy, gy), 0.0] });
        let k = half("Gaussian", uni as f32); let tensor = separable(&tensor, d, &k, &k); let power = 16.0 * sharp * sharp; let turn = std::f32::consts::FRAC_1_SQRT_2; const ZERO: f32 = 0.58; let (sin, cos) = ZERO.sin_cos();
        Ok(Value { px: Arc::new(build(d, |x, y| {
            let r = r(x, y); if r < 1.0 { return q.at(x, y); } let [e, f, g, _] = tensor[y as usize * d.w + x as usize]; let s = ((e - g).powi(2) * 0.25 + f * f).sqrt(); let (l1, l2) = ((e + g) * 0.5 + s, (e + g) * 0.5 - s); let v = Vec2::new(l1 - e, -f); let v = if v.length_squared() > 0.0 { v.normalize() } else { Vec2::Y }; let a = if l1 + l2 > 0.0 { (l1 - l2) / (l1 + l2) } else { 0.0 };
            let k = 1.0 + a * ecc; let (ra, rb) = (r * k, r / k); let ex = ((ra * v.x).powi(2) + (rb * v.y).powi(2)).sqrt(); let ey = ((ra * v.y).powi(2) + (rb * v.x).powi(2)).sqrt(); let (ex, ey) = ((ex - 1e-4) as i64, (ey - 1e-4) as i64); let zeta = 2.0 / r; let eta = (zeta + cos) / (sin * sin); let (mut m, mut m2, mut w) = ([[0f32; 4]; 8], [[0f32; 4]; 8], [0f32; 8]);
            for j in -ey..=ey { for i in -ex..=ex {
                let (a, b) = ((v.x * i as f32 + v.y * j as f32) / ra, (v.x * j as f32 - v.y * i as f32) / rb); let l = a * a + b * b; if l > 1.0 { continue; } let mut z = [0f32; 8]; for o in 0..2 { let (a, b) = if o == 0 { (a, b) } else { ((a - b) * turn, (a + b) * turn) }; let (p, q) = (zeta - eta * a * a, zeta - eta * b * b); let c = |v: f32| v.max(0.0).powi(2); z[o] = c(b + p); z[o + 2] = c(q - a); z[o + 4] = c(p - b); z[o + 6] = c(a + q); }
                let s: f32 = z.iter().sum(); if s <= 0.0 { continue; } let g = (-3.125 * l).exp() / s; let c = q.at(x + i, y + j); for o in 0..8 { let k = z[o] * g; if k > 0.0 { w[o] += k; for n in 0..4 { m[o][n] += c[n] * k; m2[o][n] += c[n] * c[n] * k; } } }
            } }
            let mut dev = [0f32; 8]; for o in 0..8 { if w[o] > 0.0 { let k = 1.0 / w[o]; m[o] = m[o].map(|v| v * k); dev[o] = (0..3).map(|n| (m2[o][n] * k - m[o][n] * m[o][n]).abs().sqrt()).sum::<f32>().max(0.02); } } let least = (0..8).filter(|o| w[*o] > 0.0).map(|o| dev[o]).fold(f32::MAX, f32::min);
            let (mut o, mut sum) = ([0.0; 4], 0.0); for k in 0..8 { if w[k] > 0.0 { let f = (least / dev[k]).powf(power); add(&mut o, m[k], f); sum += f; } } o.map(|v| v / sum)
        })), ..c })
    }
}

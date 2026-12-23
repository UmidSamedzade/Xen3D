//! Ocean: waves summed by FFT from a spectrum (Tessendorf, "Simulating Ocean Water", 2001; Pierson & Moskowitz 1964; Hasselmann et al. 1973 for JONSWAP; Bouws et al. 1985 for TMA).
//! Size, normalizing and the strength of foam were measured from Blender 5.2.1. The random numbers are this module's own, so the waves are alike in statistics, not in place.
use crate::ModCtx;
use rayon::prelude::*;
use xen_core::*;

const G: f64 = 9.81;
#[derive(Clone, Copy, Default)]
struct C(f64, f64);
impl C { fn mul(self, o: C) -> C { C(self.0 * o.0 - self.1 * o.1, self.0 * o.1 + self.1 * o.0) } fn add(self, o: C) -> C { C(self.0 + o.0, self.1 + o.1) } fn conj(self) -> C { C(self.0, -self.1) } fn scale(self, k: f64) -> C { C(self.0 * k, self.1 * k) } }
/// Transforms of one length, any length: radix 2, and Bluestein's detour for the others.
struct Fft { n: usize, m: usize, turn: Vec<C>, chirp: Vec<C>, filter: Vec<C> }
impl Fft {
    fn new(n: usize) -> Self {
        let m = if n.is_power_of_two() { n } else { (2 * n - 1).next_power_of_two() }; let turn = (0..m / 2).map(|i| { let (s, c) = (std::f64::consts::TAU * i as f64 / m as f64).sin_cos(); C(c, s) }).collect(); let mut f = Self { n, m, turn, chirp: vec![], filter: vec![] };
        if m != n { f.chirp = (0..n).map(|i| { let (s, c) = (std::f64::consts::PI * ((i * i) % (2 * n)) as f64 / n as f64).sin_cos(); C(c, s) }).collect(); let mut b = vec![C::default(); m]; for i in 0..n { let c = f.chirp[i].conj(); b[i] = c; b[(m - i) % m] = c; } f.radix2(&mut b); f.filter = b; } f
    }
    fn radix2(&self, a: &mut [C]) {
        let m = a.len(); let bits = m.trailing_zeros(); if bits == 0 { return; } for i in 0..m { let j = i.reverse_bits() >> (usize::BITS - bits); if i < j { a.swap(i, j); } } let mut len = 2;
        while len <= m { let step = m / len; for s in a.chunks_exact_mut(len) { let (l, r) = s.split_at_mut(len / 2); for (i, (x, y)) in l.iter_mut().zip(r).enumerate() { let t = y.mul(self.turn[i * step]); let u = *x; *x = u.add(t); *y = C(u.0 - t.0, u.1 - t.1); } } len *= 2; }
    }
    /// Sum of a[k] exp(+2 pi i k x / n).
    fn run(&self, a: &mut [C], tmp: &mut Vec<C>) {
        if self.m == self.n { return self.radix2(a); } tmp.clear(); tmp.resize(self.m, C::default()); for i in 0..self.n { tmp[i] = a[i].mul(self.chirp[i]); } self.radix2(tmp); for (t, f) in tmp.iter_mut().zip(&self.filter) { *t = t.mul(*f).conj(); } self.radix2(tmp); let k = 1.0 / self.m as f64; for i in 0..self.n { a[i] = tmp[i].conj().scale(k).mul(self.chirp[i]); }
    }
    fn plane(&self, a: &mut Vec<C>) { let n = self.n; for _ in 0..2 { a.par_chunks_mut(n).for_each_init(Vec::new, |t, r| self.run(r, t)); let old = &*a; let b: Vec<C> = (0..n * n).into_par_iter().with_min_len(4096).map(|i| old[(i % n) * n + i / n]).collect(); *a = b; } }
}
/// Two normal random numbers for a wave: the same for the two ways it may run.
fn gauss(seed: i32, a: i32, b: i32) -> C {
    let mut x = (seed as u32 as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ ((a as u32 as u64) << 32 | b as u32 as u64); let mut next = || { x = x.wrapping_add(0x9E37_79B9_7F4A_7C15); let mut z = x; z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9); z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB); ((z ^ (z >> 31)) >> 11) as f64 / (1u64 << 53) as f64 };
    let r = (-2.0 * (1.0 - next()).ln()).sqrt(); let (s, c) = (std::f64::consts::TAU * next()).sin_cos(); C(r * c, r * s)
}
pub struct Ocean { n: usize, side: f64, height: Vec<C>, move_xy: Option<Vec<C>>, foam: Option<Vec<f32>> }
impl Ocean {
    pub fn new(p: &PropBag, n: usize) -> Result<Self> {
        if n * n > 1 << 26 { return Err(XenError::invalid("an ocean of this resolution is too large")); }
        let (side, depth, wind) = (p.i32("spatial_size").max(1) as f64, p.f32("depth").max(0.01) as f64, p.f32("wind_velocity").max(0.01) as f64); let (dir, align, damp, least) = (p.f32("wave_direction") as f64, p.f32("wave_alignment") as f64, p.f32("damping") as f64, p.f32("wave_scale_min") as f64); let (time, seed) = (p.f32("time") as f64, p.i32("random_seed")); let chop = p.f32("choppiness") as f64;
        let kind = p.str("spectrum"); let (fetch, sharp) = (p.f32("fetch_jonswap").max(0.1) as f64, p.f32("sharpen_peak_jonswap") as f64); let k0 = std::f64::consts::TAU / side; let (ws, wc) = (-dir).sin_cos(); /* turned as Blender turns it, clockwise */ let omega = |k: f64| (G * k * (k * depth).min(20.0).tanh()).sqrt();
        // The peak of JONSWAP was fitted to Blender's surfaces over wind and fetch.
        let peak = match kind { "PIERSON_MOSKOWITZ" => 0.877 * G / wind, _ => 1.274 * (wind / 30.0).powf(-0.8) * (fetch / 120.0).powf(-0.322) }; let gamma = if kind == "PIERSON_MOSKOWITZ" { 1.0 } else { 1.0 + 5.5 * sharp };
        let power = |k: f64| match kind {
            "PHILLIPS" => { let l = wind * wind / G; (-1.0 / (k * l).powi(2)).exp() / k.powi(4) }
            _ => { let w = omega(k); let s = if w <= peak { 0.07 } else { 0.09 }; let mut e = (-1.25 * (peak / w).powi(4)).exp() / w.powi(5) * f64::powf(gamma, (-(w - peak).powi(2) / (2.0 * (s * peak).powi(2))).exp()); if kind == "TEXEL_MARSEN_ARSLOE" { let h = w * (depth / G).sqrt(); e *= if h <= 1.0 { 0.5 * h * h } else if h < 2.0 { 1.0 - 0.5 * (2.0 - h).powi(2) } else { 1.0 }; } e }
        };
        let half = n as i32 / 2; let at = |i: usize| { let i = i as i32; if i > half { i - n as i32 } else { i } };
        // What runs along +k, for every k; the wave that runs the other way is looked up at -k.
        let h0: Vec<C> = (0..n * n).into_par_iter().with_min_len(1024).map(|i| {
            let (a, b) = (at(i % n), at(i / n)); if a == 0 && b == 0 { return C::default(); } let (x, y) = (a as f64 * k0, b as f64 * k0); let k = x.hypot(y); let along = (x * wc + y * ws) / k; let mut e = (power(k) * (-(k * least).powi(2)).exp()).sqrt(); if align > 0.0 { e *= along.abs().powf(5.5 * align); if along < 0.0 { e *= 1.0 - damp; } }
            let (a, b) = if b < 0 || b == 0 && a < 0 { (-a, -b) } else { (a, b) }; let g = gauss(seed, a, b); if e.is_finite() { g.scale(e) } else { C::default() }
        }).collect();
        let fft = Fft::new(n); let field = |t: f64| -> Vec<C> { (0..n * n).into_par_iter().with_min_len(1024).map(|i| { let (x, y) = (i % n, i / n); let j = (n - y) % n * n + (n - x) % n; let (a, b) = (at(x) as f64 * k0, at(y) as f64 * k0); let (s, c) = (omega(a.hypot(b)) * t).sin_cos(); let e = C(c, s); h0[i].mul(e).add(h0[j].mul(e).conj()) }).collect() };
        let mut first = field(0.0); fft.plane(&mut first); let top = first.par_iter().map(|h| h.0.abs()).reduce(|| 0.0, f64::max); let scale = if top > 0.0 { p.f32("wave_scale") as f64 / top } else { 0.0 };
        let spec = field(time); let mut height: Vec<C> = spec.par_iter().map(|h| h.scale(scale)).collect(); fft.plane(&mut height); let dir = |i: usize| { let (a, b) = (at(i % n) as f64, at(i / n) as f64); let l = a.hypot(b).max(1e-300); let edge = |v: usize| n.is_multiple_of(2) && v == n / 2; (if edge(i % n) { 0.0 } else { a / l }, if edge(i / n) { 0.0 } else { b / l }) };
        // Two real fields travel as one complex: x + i y.
        let pack = |f: &(dyn Fn(usize) -> (f64, f64) + Sync)| { let mut v: Vec<C> = (0..n * n).into_par_iter().with_min_len(1024).map(|i| { let (a, b) = f(i); let h = spec[i].scale(scale * chop); let x = C(-h.1 * a, h.0 * a); let y = C(-h.1 * b, h.0 * b); C(x.0 - y.1, x.1 + y.0) }).collect(); fft.plane(&mut v); v };
        let move_xy = (chop != 0.0).then(|| pack(&dir)); let mut foam = None;
        if p.bool("use_foam") {
            let slope = |k: usize| { let m = move_xy.as_ref(); (0..n * n).into_par_iter().with_min_len(4096).map(move |i| { let Some(m) = m else { return (0.0, 0.0) }; let (x, y) = (i % n, i / n); let (a, b) = if k == 0 { (y * n + (x + n - 1) % n, y * n + (x + 1) % n) } else { ((y + n - 1) % n * n + x, (y + 1) % n * n + x) }; let d = n as f64 / (2.0 * side); ((m[b].0 - m[a].0) * d, (m[b].1 - m[a].1) * d) }).collect::<Vec<_>>() }; let (u, v) = (slope(0), slope(1)); let cover = p.f32("foam_coverage") as f64;
            // The smaller stretch of the surface: below 1 where waves crowd.
            foam = Some(u.par_iter().zip(&v).map(|(u, v)| { let (xx, yy, xy) = (1.0 + u.0, 1.0 + v.1, u.1); let j = 0.5 * (xx + yy - ((xx - yy).powi(2) + 4.0 * xy * xy).sqrt()); ((cover - 3.36 * (j - 1.0) - 0.035).clamp(0.0, 1.0)).powi(2) as f32 }).collect());
        }
        Ok(Self { n, side, height, move_xy, foam })
    }
    fn node(&self, i: usize) -> Vec3 { let m = self.move_xy.as_ref().map_or(C::default(), |m| m[i]); Vec3::new(m.0 as f32, m.1 as f32, self.height[i].0 as f32) }
    /// The displacement at a place in metres, repeating.
    fn at(&self, x: f64, y: f64) -> Vec3 { let n = self.n; let q = [x, y].map(|v| (v / self.side).rem_euclid(1.0) * n as f64); let (i, j) = (q[0] as usize % n, q[1] as usize % n); let (s, t) = (q[0].fract() as f32, q[1].fract() as f32); let g = |a: usize, b: usize| self.node((j + b) % n * n + (i + a) % n); g(0, 0).lerp(g(1, 0), s).lerp(g(0, 1).lerp(g(1, 1), s), t) }
}
pub fn ocean(m: &Mesh, p: &PropBag, ctx: &dyn ModCtx) -> Result<Mesh> {
    if p.bool("is_cached") { return Err(XenError::unsupported("OCEAN: baked data")); } if p.bool("use_foam") && p.bool("use_spray") { return Err(XenError::unsupported("OCEAN: use_spray")); }
    let r = p.i32(if ctx.render() { "resolution" } else { "viewport_resolution" }).clamp(1, 1024) as usize; let n = r * r; let o = Ocean::new(p, n)?; let size = p.f32("size"); let gray = |v: f32| { let b = (v * 255.0).round() as u8; [b, b, b, 255] }; let layer = p.str("foam_layer_name");
    if p.str("geometry_mode") == "DISPLACE" {
        let mut q = m.clone(); let k = if size.abs() > 1e-6 { 1.0 / size as f64 } else { 0.0 }; let h = o.side * 0.5; q.positions.par_iter_mut().for_each(|v| *v += o.at(v.x as f64 * k + h, v.y as f64 * k + h) * size);
        if let Some(f) = &o.foam && !layer.is_empty() { let g: Vec<[u8; 4]> = m.corner_vert.iter().map(|v| { let v = m.positions[*v as usize]; let c = [v.x, v.y].map(|x| ((x as f64 * k + h) / o.side).rem_euclid(1.0) * n as f64); gray(f[c[1] as usize % n * n + c[0] as usize % n]) }).collect(); q.set_attr(layer, Domain::Corner, AttrData::ByteColor(g))?; } return Ok(q);
    }
    let (rx, ry) = (p.i32("repeat_x").max(1) as usize, p.i32("repeat_y").max(1) as usize); let (w, h) = (n * rx, n * ry); if w as u64 * h as u64 > 1 << 28 { return Err(XenError::invalid("an ocean of this many faces is too large")); } let step = o.side as f32 / n as f32 * size; let from = -(o.side as f32) * 0.5 * size;
    let mut q = xen_mesh::prim::grid(w as u32, h as u32, 1.0)?; q.name.clone_from(&m.name); q.materials.clone_from(&m.materials); q.positions.par_iter_mut().enumerate().for_each(|(i, v)| { let (x, y) = (i % (w + 1), i / (w + 1)); let d = o.node(y % n * n + x % n) * Vec3::new(size, size, 1.0); *v = Vec3::new(from + x as f32 * step, from + y as f32 * step, 0.0) + d; });
    q.attributes.shift_remove("sharp_face"); if let Some(f) = &o.foam && !layer.is_empty() { let g: Vec<[u8; 4]> = q.corner_vert.par_iter().map(|v| { let (x, y) = (*v as usize % (w + 1), *v as usize / (w + 1)); gray(f[y % n * n + x % n]) }).collect(); q.set_attr(layer, Domain::Corner, AttrData::ByteColor(g))?; } Ok(q)
}
#[cfg(test)]
mod tests {
    use super::*;
    struct No; impl ModCtx for No { fn object_mesh(&self, _: Id<Object>) -> Result<(std::sync::Arc<Mesh>, Mat4)> { Err(XenError::invalid("none")) } fn render(&self) -> bool { false } fn object_matrix(&self, _: Id<Object>) -> Mat4 { Mat4::IDENTITY } }
    #[test] fn transforms_any_length() { for n in [1usize, 4, 9, 25, 49] { let a: Vec<C> = (0..n).map(|i| gauss(1, i as i32, 0)).collect(); let mut b = a.clone(); Fft::new(n).run(&mut b, &mut vec![]); for (x, y) in b.iter().enumerate() { let s = a.iter().enumerate().fold(C::default(), |s, (k, a)| { let (q, c) = (std::f64::consts::TAU * (k * x % n) as f64 / n as f64).sin_cos(); s.add(a.mul(C(c, q))) }); assert!((s.0 - y.0).abs() + (s.1 - y.1).abs() < 1e-9, "{n} {x}"); } } }
    /// Blender's mean deviation of the surface over six seeds at 64 x 64, and its height of 1 at time 0.
    #[test] fn statistics_like_blender() {
        for (kind, wind, want) in [("PHILLIPS", 30.0, 0.383), ("PHILLIPS", 5.0, 0.316), ("PIERSON_MOSKOWITZ", 30.0, 0.307), ("JONSWAP", 30.0, 0.292), ("JONSWAP", 10.0, 0.288)] {
            let mut s = 0.0; for seed in 0..12 { let mut p = Modifier::new("o", "OCEAN").unwrap().props; for (k, v) in [("viewport_resolution", 8i64), ("random_seed", seed)] { p.set_raw(k, v); } p.set_raw("time", 0.0f32); p.set_raw("choppiness", 0.0f32); p.set_raw("spectrum", kind); p.set_raw("wind_velocity", wind as f32); let m = ocean(&Mesh::default(), &p, &No).unwrap(); assert_eq!(m.verts_len(), 65 * 65); let top = m.positions.iter().map(|v| v.z.abs()).fold(0.0, f32::max); assert!((top - 1.0).abs() < 1e-5); s += (m.positions.iter().map(|v| v.z * v.z).sum::<f32>() / m.verts_len() as f32).sqrt() / 12.0; } assert!((s / want - 1.0).abs() < 0.12, "{kind} {wind}: {s} for {want}");
        }
    }
}

//! Legacy textures (`bpy.data.textures`), as modifiers, brushes and particles read them.
//! Formulas were found by sampling Blender 5.2.1; multifractals follow Musgrave (Texturing & Modeling, ch. 16), Magic follows Cycles (Apache-2.0).
//! Noise bases have numbers of their own, those of `mathutils.noise` here: Blender's lookup tables are under the GPL. Their ranges and spreads agree.
use xen_core::*;

/// What a texture says at a point. `rgb`: it has a colour of its own; without one only `intensity` counts.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sample { pub intensity: f32, pub color: [f32; 4], pub rgb: bool }
impl Sample {
    /// One number: the mean of the colour if there is one, as modifiers use it.
    pub fn value(&self) -> f32 { if self.rgb { (self.color[0] + self.color[1] + self.color[2]) / 3.0 } else { self.intensity } }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Basis { Blender, Perlin, Improved, F1, F2, F3, F4, F2F1, Crackle, Cell }
impl Basis {
    pub fn named(n: &str) -> Self { match n { "ORIGINAL_PERLIN" | "PERLIN_ORIGINAL" => Self::Perlin, "IMPROVED_PERLIN" | "PERLIN_NEW" => Self::Improved, "VORONOI_F1" => Self::F1, "VORONOI_F2" => Self::F2, "VORONOI_F3" => Self::F3, "VORONOI_F4" => Self::F4, "VORONOI_F2_F1" | "VORONOI_F2F1" => Self::F2F1, "VORONOI_CRACKLE" => Self::Crackle, "CELL_NOISE" | "CELLNOISE" => Self::Cell, _ => Self::Blender } }
    /// About 0 .. 1.
    pub fn at(self, p: Vec3) -> f32 {
        match self {
            Self::Blender => (xen_shade::generated::perlin3(p + 0.5) * 0.7 + 0.5).clamp(0.0, 1.0), Self::Perlin => xen_shade::generated::perlin3(p) * 0.52 + 0.5, Self::Improved => xen_shade::generated::perlin3(p) * 0.5 + 0.5,
            Self::Cell => cell(p, 0), _ => { let d = voronoi(p, &Metric::Distance).0; match self { Self::F1 => d[0], Self::F2 => d[1], Self::F3 => d[2], Self::F4 => d[3], Self::F2F1 => d[1] - d[0], _ => ((d[1] - d[0]) * 10.0).min(1.0) } }
        }
    }
    /// About -1 .. 1.
    pub fn signed(self, p: Vec3) -> f32 { self.at(p) * 2.0 - 1.0 }
}
fn hash(i: i32, j: i32, k: i32, s: u32) -> f32 {
    let mut x = (i as u32).wrapping_mul(0x8da6_b343) ^ (j as u32).wrapping_mul(0xd816_3841) ^ (k as u32).wrapping_mul(0xcb1a_b31f) ^ s.wrapping_mul(0x9e37_79b9);
    x ^= x >> 16; x = x.wrapping_mul(0x21f0_aaad); x ^= x >> 15; x = x.wrapping_mul(0xd35a_2d97); (x ^ x >> 15) as f32 / 4_294_967_296.0
}
fn cell(p: Vec3, s: u32) -> f32 { let c = p.floor().as_ivec3(); hash(c.x, c.y, c.z, s) }
pub enum Metric { Distance, Squared, Manhattan, Chebychev, Half, Four, Power(f32) }
impl Metric {
    fn named(n: &str, e: f32) -> Self { match n { "DISTANCE_SQUARED" => Self::Squared, "MANHATTAN" => Self::Manhattan, "CHEBYCHEV" => Self::Chebychev, "MINKOVSKY_HALF" => Self::Half, "MINKOVSKY_FOUR" => Self::Four, "MINKOVSKY" => Self::Power(e), _ => Self::Distance } }
    fn of(&self, d: Vec3) -> f32 { let a = d.abs(); match self { Self::Distance | Self::Squared => d.length_squared(), Self::Manhattan => a.element_sum(), Self::Chebychev => a.max_element(), Self::Half => { let s = a.x.sqrt() + a.y.sqrt() + a.z.sqrt(); s * s } Self::Four => { let q = d * d; q.dot(q).sqrt().sqrt() } Self::Power(e) => (a.x.powf(*e) + a.y.powf(*e) + a.z.powf(*e)).powf(1.0 / e) } }
}
/// The four nearest feature points: how far, and where.
pub fn voronoi(p: Vec3, m: &Metric) -> ([f32; 4], [Vec3; 4]) {
    let c = p.floor().as_ivec3(); let (mut d, mut q) = ([f32::MAX; 4], [Vec3::ZERO; 4]);
    for k in c.z - 1..=c.z + 1 { for j in c.y - 1..=c.y + 1 { for i in c.x - 1..=c.x + 1 {
        let x = Vec3::new(i as f32 + hash(i, j, k, 1), j as f32 + hash(i, j, k, 2), k as f32 + hash(i, j, k, 3)); let l = m.of(p - x);
        if l < d[3] { let mut n = 3; while n > 0 && d[n - 1] > l { d[n] = d[n - 1]; q[n] = q[n - 1]; n -= 1; } d[n] = l; q[n] = x; }
    } } }
    if matches!(m, Metric::Distance) { d = d.map(f32::sqrt); } (d, q)
}
/// Octaves of noise, each half as strong and twice as fine, brought back to 0 .. 1. `hard`: creased where the noise passes its middle.
pub fn turbulence(b: Basis, mut p: Vec3, depth: i32, hard: bool) -> f32 {
    let (mut s, mut a, mut t) = (0.0, 1.0, 0.0); for _ in 0..=depth.max(0) { let v = b.at(p); s += a * if hard { (v * 2.0 - 1.0).abs() } else { v }; t += a; a *= 0.5; p *= 2.0; } s / t
}
fn musgrave(kind: &str, b: Basis, mut p: Vec3, h: f32, lac: f32, oct: f32, off: f32, gain: f32) -> f32 {
    let step = lac.max(1e-6).powf(-h); let mut w = step; let whole = oct.max(0.0) as i32; let rest = oct - oct.floor(); let n = |p: Vec3| b.signed(p);
    match kind {
        "FBM" => { let (mut v, mut w) = (0.0, 1.0); for _ in 0..whole { v += n(p) * w; w *= step; p *= lac; } if rest != 0.0 { v += rest * n(p) * w; } v }
        "HETERO_TERRAIN" => { let mut v = off + n(p); p *= lac; for _ in 1..whole { v += (n(p) + off) * w * v; w *= step; p *= lac; } if rest != 0.0 { v += rest * (n(p) + off) * w * v; } v }
        "HYBRID_MULTIFRACTAL" => {
            let mut v = n(p) + off; let mut k = gain * v; p *= lac;
            for _ in 1..whole { if k <= 0.001 { break; } k = k.min(1.0); let s = (n(p) + off) * w; v += k * s; k *= gain * s; w *= step; p *= lac; } if rest != 0.0 { v += rest * (n(p) + off) * w; } v
        }
        "RIDGED_MULTIFRACTAL" => { let r = |p: Vec3| { let x = off - n(p).abs(); x * x }; let mut s = r(p); let mut v = s; for _ in 1..whole { p *= lac; let k = (s * gain).clamp(0.0, 1.0); s = r(p) * k; v += s * w; w *= step; } v }
        _ => { let (mut v, mut w) = (1.0, 1.0); for _ in 0..whole { v *= w * n(p) + 1.0; w *= step; p *= lac; } if rest != 0.0 { v *= rest * w * n(p) + 1.0; } v }
    }
}
/// A sine, saw or triangle wave of period 2 pi, from 0 to 1.
fn wave(kind: &str, a: f32) -> f32 { use std::f32::consts::TAU; match kind { "SAW" => { let t = a / TAU; t - t.floor() } "TRI" => { let t = a / TAU; 1.0 - 2.0 * ((t + 0.5).floor() - t).abs() } _ => 0.5 + 0.5 * a.sin() } }

/// A texture made ready to be asked many times, from any thread.
pub struct Texture<'a> { kind: &'a str, p: &'a PropBag, image: Option<Picture>, basis: Basis, basis2: Basis, metric: Metric, scale: f32, ramp: Option<Vec<f32>>, turb: f32, depth: i32, hard: bool, wave: &'a str, mode: &'a str, weights: [f32; 4], tone: [f32; 6], clamp: bool, m: [f32; 6] }
struct Picture { w: usize, h: usize, /// Premultiplied, as the file encodes it.
    px: Vec<[f32; 4]>, srgb: bool, extend: String, smooth: bool, size: f32, crop: [f32; 4], rep: [f32; 2], mirror: [bool; 2], flip: bool, alpha: bool, calc: bool, invert: bool, checker: [bool; 2], gap: f32, straight: bool }
impl<'a> Texture<'a> {
    /// `id` as a property holds it. Its image must have its pixels.
    pub fn new(doc: &'a Document, id: Id<Block>) -> Result<Self> {
        let b = doc.blocks.get(id).ok_or_else(|| XenError::not_found("the texture (it was deleted)"))?; let p = &b.props; let kind = p.schema.strip_prefix("types/Texture_").ok_or_else(|| XenError::invalid(format!("'{}' is not a texture", b.name)))?;
        if p.bool("use_nodes") { return Err(XenError::unsupported(format!("texture '{}' made of nodes", b.name))); }
        let image = match (kind, p.get("image").and_then(|v| v.as_ref())) {
            ("IMAGE", Some(DataRef::Image(i))) => { let i = doc.images.get(i).ok_or_else(|| XenError::not_found("the texture's image"))?; Some(Picture::new(i, p)?) } _ => None,
        };
        let f = |k| p.f32(k); let mode = match kind { "BLEND" => p.str("progression"), "WOOD" => p.str("wood_type"), "MARBLE" => p.str("marble_type"), "MUSGRAVE" => p.str("musgrave_type"), "VORONOI" => p.str("color_mode"), "CLOUDS" => p.str("cloud_type"), _ => "" };
        let noisy = matches!(kind, "CLOUDS" | "WOOD" | "MARBLE" | "STUCCI" | "MUSGRAVE" | "VORONOI" | "DISTORTED_NOISE"); let v = kind == "VORONOI";
        Ok(Self { kind, p, image, basis: Basis::named(p.str("noise_basis")), basis2: Basis::named(p.str("noise_distortion")), metric: if v { Metric::named(p.str("distance_metric"), f("minkovsky_exponent")) } else { Metric::Distance }, scale: if noisy { 1.0 / f("noise_scale").max(1e-4) } else { 1.0 },
            ramp: p.bool("use_color_ramp").then(|| xen_shade::ramp::ramp_table(&match p.get("color_ramp") { Some(PropValue::Ramp(r)) => r.clone(), _ => ColorRamp { stops: vec![ColorStop { position: 0.0, color: [0.0; 4] }, ColorStop { position: 1.0, color: [1.0; 4] }], ..Default::default() } })),
            turb: if matches!(kind, "MAGIC" | "WOOD" | "MARBLE" | "STUCCI") { f("turbulence") } else { 0.0 }, depth: if matches!(kind, "MAGIC" | "CLOUDS" | "MARBLE") { p.i32("noise_depth") } else { 0 }, hard: p.str("noise_type") == "HARD_NOISE", wave: p.str("noise_basis_2"), mode,
            weights: if v { [f("weight_1"), f("weight_2"), f("weight_3"), f("weight_4")] } else { [0.0; 4] }, tone: [f("contrast"), f("intensity"), f("saturation"), f("factor_red"), f("factor_green"), f("factor_blue")], clamp: p.bool("use_clamp"),
            m: if kind == "MUSGRAVE" { [f("dimension_max"), f("lacunarity"), f("octaves"), f("offset"), f("gain"), f("noise_intensity")] } else if kind == "DISTORTED_NOISE" { [f("distortion"), 0.0, 0.0, 0.0, 0.0, 0.0] } else if v { [0.0, 0.0, 0.0, 0.0, 0.0, f("noise_intensity")] } else { [0.0; 6] } })
    }
    /// `p` runs from -1 to 1 over the picture or gradient.
    pub fn eval(&self, p: Vec3) -> Sample {
        let q = p * self.scale; let sum = p.element_sum(); let mut color = None;
        let t = match self.kind {
            "BLEND" => {
                let (x, y) = if self.p.str("use_flip_axis") == "VERTICAL" { (p.y, p.x) } else { (p.x, p.y) }; let l = (1.0 + x) / 2.0;
                match self.mode { "QUADRATIC" => { let l = l.max(0.0); l * l } "EASING" => { let l = l.clamp(0.0, 1.0); l * l * (3.0 - 2.0 * l) } "DIAGONAL" => (2.0 + x + y) / 4.0, "SPHERICAL" => (1.0 - p.length()).max(0.0), "QUADRATIC_SPHERE" => { let r = (1.0 - p.length()).max(0.0); r * r } "RADIAL" => y.atan2(x) / std::f32::consts::TAU + 0.5, _ => l }
            }
            "CLOUDS" => { let at = |v| turbulence(self.basis, v, self.depth, self.hard); let t = at(q); if self.mode == "COLOR" { color = Some([t, at(Vec3::new(q.y, q.x, q.z)), at(Vec3::new(q.y, q.z, q.x)), 1.0]); } t }
            "WOOD" => {
                let n = || self.turb * { let v = self.basis.at(q); if self.hard { (v * 2.0 - 1.0).abs() } else { v } };
                wave(self.wave, match self.mode { "RINGS" => p.length() * 20.0, "BANDNOISE" => sum * 10.0 + n(), "RINGNOISE" => p.length() * 20.0 + n(), _ => sum * 10.0 })
            }
            "MARBLE" => { let n = 5.0 * sum + if self.turb != 0.0 { self.turb * turbulence(self.basis, q, self.depth, self.hard) } else { 0.0 }; let w = wave(self.wave, n); match self.mode { "SHARP" => w.max(0.0).sqrt(), "SHARPER" => w.max(0.0).sqrt().sqrt(), _ => w } }
            "STUCCI" => { let v = self.basis.at(q); if self.hard { (v * 2.0 - 1.0).abs() } else { v } }
            "MUSGRAVE" => { let [h, l, o, off, g, k] = self.m; k * musgrave(self.mode, self.basis, q, h, l, o, off, g) }
            "DISTORTED_NOISE" => { let c = q + 0.5; let d = Vec3::new(self.basis2.signed(c), self.basis2.signed(Vec3::new(c.y, c.z, c.x)), self.basis2.signed(Vec3::new(c.z, c.x, c.y))); self.basis.signed(q + d * self.m[0]) }
            "MAGIC" => { let c = magic(p, self.turb / 5.0, self.depth); color = Some([c.x, c.y, c.z, 1.0]); c.element_sum() / 3.0 }
            "NOISE" => { let b = p.to_array().map(|x| x.to_bits() as i32); (0..3).map(|s| (hash(b[0], b[1], b[2], s) * 4.0).floor() / 3.0).product() }
            "VORONOI" => {
                let (d, f) = voronoi(q, &self.metric); let s: f32 = self.weights.iter().map(|w| w.abs()).sum(); let k = if s > 0.0 { self.m[5] / s } else { self.m[5] }; let t = k * self.weights.iter().zip(d).map(|(w, d)| w * d).sum::<f32>().abs();
                if self.mode != "INTENSITY" {
                    let mut c = Vec3::ZERO; for (w, x) in self.weights.iter().zip(f) { c += Vec3::new(cell(x, 0), cell(x, 1), cell(x, 2)) * w.abs(); } c *= k;
                    if self.mode != "POSITION" { let e = ((d[1] - d[0]) * 10.0).min(1.0); c *= if self.mode == "POSITION_OUTLINE_INTENSITY" { e * t } else { e * k }; } color = Some([c.x, c.y, c.z, 1.0]);
                } t
            }
            "IMAGE" => { let Some(i) = &self.image else { return Sample { intensity: 0.0, color: [0.0; 4], rgb: true } }; let c = i.eval(p); color = Some(c); c[3] }
            _ => return Sample { intensity: 0.0, color: [0.0; 4], rgb: false },
        };
        let [con, bri, sat, ..] = self.tone; let tone = |x: f32| (x - 0.5) * con + bri - 0.5; let fit = |x: f32| if self.clamp { x.clamp(0.0, 1.0) } else { x };
        if let Some(mut c) = color {
            for (k, x) in c.iter_mut().take(3).enumerate() { *x = fit(tone(*x) * self.tone[3 + k]); }
            if sat != 1.0 { let h = xen_shade::generated::rgb_to_hsv(Vec3::new(c[0], c[1], c[2])); let r = xen_shade::generated::hsv_to_rgb(Vec3::new(h.x, h.y * sat, h.z)); c[..3].copy_from_slice(&r.to_array()); if self.clamp { for x in &mut c[..3] { *x = x.clamp(0.0, 1.0); } } }
            if let Some(r) = &self.ramp { c = ramp(r, t); } return Sample { intensity: t, color: c, rgb: true };
        }
        let t = fit(tone(t)); match &self.ramp { Some(r) => Sample { intensity: t, color: ramp(r, t), rgb: true }, None => Sample { intensity: t, color: [0.0, 0.0, 0.0, t], rgb: false } }
    }
}
fn ramp(r: &[f32], x: f32) -> [f32; 4] { let f = x.clamp(0.0, 1.0) * 256.0; let i = (f as usize).min(255); let t = f - i as f32; std::array::from_fn(|k| r[i * 4 + k] * (1.0 - t) + r[i * 4 + 4 + k] * t) }
fn magic(p: Vec3, k: f32, n: i32) -> Vec3 {
    let (mut x, mut y, mut z) = ((p.element_sum() * 5.0).sin(), ((-p.x + p.y - p.z) * 5.0).cos(), -((-p.x - p.y + p.z) * 5.0).cos());
    if n > 0 {
        x *= k; y *= k; z *= k; y = -(x - y + z).cos() * k;
        if n > 1 { x = (x - y - z).cos() * k; } if n > 2 { z = (-x - y - z).sin() * k; } if n > 3 { x = -(-x + y - z).cos() * k; } if n > 4 { y = -(-x + y + z).sin() * k; } if n > 5 { y = -(-x + y + z).cos() * k; }
        if n > 6 { x = (x + y + z).cos() * k; } if n > 7 { z = (x + y - z).sin() * k; } if n > 8 { x = -(-x - y + z).cos() * k; } if n > 9 { y = -(x - y + z).sin() * k; }
    }
    let d = k * 2.0; if d != 0.0 { x /= d; y /= d; z /= d; } Vec3::new(0.5 - x, 0.5 - y, 0.5 - z)
}
impl Picture {
    fn new(i: &Image, p: &PropBag) -> Result<Self> {
        let (w, h) = (i.width as usize, i.height as usize); if i.pixels.is_none() || w * h == 0 { return Err(XenError::invalid(format!("image '{}' of a texture has no pixels; is its file there?", i.name))); }
        let float = matches!(i.pixels, Some(Pixels::F32(_))); let straight = !float; let srgb = !float && i.colorspace == "sRGB";
        let px = (0..h as u32).flat_map(|y| (0..w as u32).map(move |x| (x, y))).map(|(x, y)| { let c = i.pixel(x, y); if straight { [c[0] * c[3], c[1] * c[3], c[2] * c[3], c[3]] } else { c } }).collect(); let b = |k| p.bool(k);
        Ok(Self { w, h, px, srgb, extend: p.str("extension").into(), smooth: b("use_interpolation"), size: p.f32("filter_size"), crop: [p.f32("crop_min_x"), p.f32("crop_min_y"), p.f32("crop_max_x"), p.f32("crop_max_y")], rep: [p.i32("repeat_x").max(1) as f32, p.i32("repeat_y").max(1) as f32], mirror: [b("use_mirror_x"), b("use_mirror_y")], flip: b("use_flip_axis"), alpha: b("use_alpha"), calc: b("use_calculate_alpha"), invert: b("invert_alpha"), checker: [b("use_checker_odd"), b("use_checker_even")], gap: p.f32("checker_distance"), straight })
    }
    fn eval(&self, p: Vec3) -> [f32; 4] {
        let none = [0.0; 4]; let (mut u, mut v) = ((p.x + 1.0) / 2.0, (p.y + 1.0) / 2.0); if self.flip { std::mem::swap(&mut u, &mut v); } let hold = self.extend == "EXTEND"; let wrap = self.extend == "REPEAT";
        if self.extend == "CHECKER" {
            let (i, j) = (u.floor(), v.floor()); let even = (i + j) as i64 & 1 == 0; if !(if even { self.checker[0] } else { self.checker[1] }) { return none; } u -= i; v -= j;
            if self.gap < 1.0 { let k = 1.0 / (1.0 - self.gap); u = (u - 0.5) * k + 0.5; v = (v - 0.5) * k + 0.5; } if !(0.0..=1.0).contains(&u) || !(0.0..=1.0).contains(&v) { return none; }
        } else if self.extend == "REPEAT" {
            let tile = |x: f32, n: f32, m: bool| { if n <= 1.0 && !m { return x; } let x = x * n; let k = x.floor(); if m && k as i64 & 1 == 1 { 1.0 - (x - k) } else { x - k } }; u = tile(u, self.rep[0], self.mirror[0]); v = tile(v, self.rep[1], self.mirror[1]);
        }
        let [x0, y0, x1, y1] = self.crop; u = x0 + u * (x1 - x0); v = y0 + v * (y1 - y0);
        if self.extend.starts_with("CLIP") && (!(0.0..=1.0).contains(&u) || !(0.0..=1.0).contains(&v) || self.extend == "CLIP_CUBE" && p.z.abs() > 1.0) { return none; }
        let (x, y) = (u * self.w as f32, v * self.h as f32); let (w, h) = (self.w as i64, self.h as i64); let clip = !hold && !wrap;
        let at = |i: i64, j: i64| { if clip && (i < 0 || j < 0 || i >= w || j >= h) { return none; } let (i, j) = if wrap { (i.rem_euclid(w), j.rem_euclid(h)) } else { (i.clamp(0, w - 1), j.clamp(0, h - 1)) }; self.px[(j * w + i) as usize] };
        let mut c = [0.0f32; 4];
        if self.smooth {
            // The mean over a box of `filter_size` pixels; at 1 that is the usual blend of four.
            let r = self.size.clamp(0.1, 50.0) * 0.5; // Held at the border, Blender keeps the place within the pixel and never reaches into the last one from the one before.
            let span = |x: f32, n: i64| { if !hold { return (x - r, x + r); } let last = (n - 1) as f32; let x = x - x.floor() + x.floor().clamp(0.0, last); let (a, b) = ((x - r).max(0.0), (x + r).min(last)); if b > a { (a, b) } else { (last, last + 1.0) } };
            let (a, b) = span(x, w); let (d, e) = span(y, h); let mut total = 0.0;
            for j in d.floor() as i64..=e.floor() as i64 { let wy = e.min(j as f32 + 1.0) - d.max(j as f32); if wy <= 0.0 { continue; } for i in a.floor() as i64..=b.floor() as i64 { let k = wy * (b.min(i as f32 + 1.0) - a.max(i as f32)); if k <= 0.0 { continue; } total += k; let q = at(i, j); for n in 0..4 { c[n] += k * q[n]; } } }
            if total > 0.0 { for x in &mut c { *x /= total; } }
        } else { c = at(x.floor() as i64, y.floor() as i64); }
        let a = c[3]; let plain = !self.alpha || self.calc; if plain { c[3] = if self.calc { c[0].max(c[1]).max(c[2]) } else { 1.0 }; } if self.invert { c[3] = 1.0 - c[3]; }
        if !plain && self.straight { let d = if self.invert { 1.0 - a } else { a }; if d != 0.0 && d != 1.0 { for x in &mut c[..3] { *x /= d; } } }
        if self.srgb { for x in &mut c[..3] { *x = if *x <= 0.04045 { *x / 12.92 } else { ((*x + 0.055) / 1.055).powf(2.4) }; } } if self.invert { c[3] = a; } c
    }
}

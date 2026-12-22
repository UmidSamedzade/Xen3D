//! Tables behind the sky textures, after the models Blender uses. Preetham: the paper's fits. Single scattering: Nishita's model over 21
//! wavelengths (Blender Authors, Apache-2.0). Multiple scattering: Fernando Garcia Linan's model over 4 wavelengths (MIT).
use xen_core::{value::PropBag, Vec3};
pub const WIDTH: usize = 512;
pub const HEIGHT: usize = 256;

pub fn preetham(sun: [f32; 3], turbidity: f32) -> Vec<f32> {
    let d = Vec3::from_array(sun).normalize_or(Vec3::Z); let (theta, phi) = (d.z.clamp(-1.0, 1.0).acos().min(std::f32::consts::FRAC_PI_2), if d.x == 0.0 && d.y == 0.0 { 0.0 } else { d.x.atan2(d.y) }); let t = turbidity;
    let mut o: Vec<f32> = [(0.1787, -1.4630), (-0.3554, 0.4275), (-0.0227, 5.3251), (0.1206, -2.5771), (-0.0670, 0.3703), (-0.0193, -0.2592), (-0.0665, 0.0008), (-0.0004, 0.2125), (-0.0641, -0.8989), (-0.0033, 0.0452), (-0.0167, -0.2608), (-0.0950, 0.0092), (-0.0079, 0.2102), (-0.0441, -1.6537), (-0.0109, 0.0529)].iter().map(|(a, b)| a * t + b).collect();
    let (h, h2, h3) = (theta, theta * theta, theta * theta * theta); let chi = (4.0 / 9.0 - t / 120.0) * (std::f32::consts::PI - 2.0 * theta); let y = 0.06 * ((4.0453 * t - 4.9710) * chi.tan() - 0.2155 * t + 2.4192);
    let zx = (0.00166 * h3 - 0.00375 * h2 + 0.00209 * h) * t * t + (-0.02903 * h3 + 0.06377 * h2 - 0.03202 * h + 0.00394) * t + (0.11693 * h3 - 0.21196 * h2 + 0.06052 * h + 0.25886);
    let zy = (0.00275 * h3 - 0.00610 * h2 + 0.00317 * h) * t * t + (-0.04214 * h3 + 0.08970 * h2 - 0.04153 * h + 0.00516) * t + (0.15346 * h3 - 0.26756 * h2 + 0.06670 * h + 0.26688);
    let perez = |c: &[f32]| (1.0 + c[0] * c[1].exp()) * (1.0 + c[2] * (c[3] * theta).exp() + c[4] * theta.cos() * theta.cos()); let r = [y / perez(&o[0..5]), zx / perez(&o[5..10]), zy / perez(&o[10..15])]; o.extend(r); o.extend([theta, phi]); o
}

const N: usize = 21;
const IRRADIANCE: [f32; N] = [1.457_568_3, 1.565_963, 1.651_484_5, 1.714_962_4, 1.757_979_8, 1.782_564_1, 1.790_951_1, 1.785_415_5, 1.768_155_5, 1.741_220_7, 1.706_471_3, 1.665_560_9, 1.619_934_4, 1.570_836, 1.519_323_4, 1.466_285, 1.412_458_5, 1.358_449_6, 1.304_749_1, 1.251_749_6, 1.199_76];
const RAYLEIGH: [f32; N] = [5.424_82e-5, 4.418_55e-5, 3.635_152e-5, 3.017_929e-5, 2.526_32e-5, 2.130_859_3e-5, 1.809_838e-5, 1.547_057_1e-5, 1.330_285e-5, 1.150_184_8e-5, 9.995_574e-6, 8.728e-6, 7.655_137e-6, 6.742_172e-6, 5.961_341e-6, 5.290_346e-6, 4.711_157e-6, 4.209_105e-6, 3.772_184e-6, 3.390_512_5e-6, 3.055_915_3e-6];
const OZONE: [f32; N] = [3.251_268_5e-9, 5.853_953_7e-9, 1.977_191_2e-8, 7.309_569e-8, 2.008_456_2e-7, 4.038_395_8e-7, 6.355_133_6e-7, 9.670_704e-7, 1.547_974e-6, 2.090_386_5e-6, 2.461_280_6e-6, 2.735_513e-6, 2.151_258_6e-6, 1.590_518_4e-6, 1.123_562e-6, 7.352_755e-7, 4.645_013e-7, 3.309_608e-7, 2.251_261_2e-7, 1.487_912_9e-7, 1.682_862_3e-7];
/// CIE 1931, 380 to 780 nm.
const CMF: [[f32; 3]; N] = [[0.001_368, 0.000_039, 0.006_450_001], [0.014_31, 0.000_396, 0.067_850_01], [0.134_38, 0.004, 0.645_6], [0.348_28, 0.023, 1.747_06], [0.290_8, 0.06, 1.669_2], [0.095_64, 0.139_02, 0.812_950_1], [0.004_9, 0.323, 0.272], [0.063_27, 0.71, 0.078_249_99], [0.290_4, 0.954, 0.020_3], [0.594_5, 0.995, 0.003_9], [0.916_3, 0.87, 0.001_650_001], [1.062_2, 0.631, 0.000_8], [0.854_449_9, 0.381, 0.000_19], [0.447_9, 0.175, 0.000_02], [0.164_9, 0.061, 0.0], [0.046_77, 0.017, 0.0], [0.011_359_16, 0.004_102, 0.0], [0.002_899_327, 0.001_047, 0.0], [0.000_690_078_6, 0.000_249_2, 0.0], [0.000_166_150_5, 0.000_06, 0.0], [0.000_041_509_94, 0.000_014_99, 0.0]];
const MIE: f32 = 2e-5;
const EARTH: f32 = 6_360_000.0;
const SKY: f32 = 6_420_000.0;
fn density(h: f32) -> Vec3 { Vec3::new((-h / 8000.0).exp(), (-h / 1200.0).exp(), if !(10_000.0..40_000.0).contains(&h) { 0.0 } else if h < 25_000.0 { h / 15_000.0 - 2.0 / 3.0 } else { 8.0 / 3.0 - h / 15_000.0 }) }
const NODES: [(f32, f32); 8] = [(0.006_811_185, 0.017_508_936), (0.036_148_07, 0.041_354_774), (0.090_043_465, 0.066_788_39), (0.170_668, 0.095_076_99), (0.281_836_22, 0.128_341_64), (0.430_340_64, 0.170_743_02), (0.629_627_14, 0.232_723_33), (0.914_525_27, 0.356_249_05)];
fn leaves(p: Vec3, d: Vec3) -> f32 { let b = 2.0 * d.dot(p); let c = p.length_squared() - SKY * SKY; (-b + (b * b - 4.0 * c).max(0.0).sqrt()) / 2.0 }
fn hits_ground(p: Vec3, d: Vec3) -> bool { if d.z >= 0.0 { return false; } let b = 2.0 * d.dot(p); b * b - 4.0 * (p.length_squared() - EARTH * EARTH) >= 0.0 }
fn depth(p: Vec3, d: Vec3) -> Vec3 { let l = leaves(p, d); NODES.iter().map(|(x, w)| density((p + d * l * *x).length() - EARTH) * *w).sum::<Vec3>() * l }
fn xyz(s: &[f32; N]) -> Vec3 { s.iter().zip(&CMF).map(|(s, c)| Vec3::from_array(*c) * *s).sum::<Vec3>() * 20.0 }
fn single(d: Vec3, sun: Vec3, eye: Vec3, scale: Vec3) -> Vec3 {
    let l = leaves(eye, d) / 32.0; let mu = d.dot(sun); let g = 0.76f32; let pi = std::f32::consts::PI; let rayleigh = 3.0 / (16.0 * pi) * (1.0 + mu * mu); let mie = 3.0 * (1.0 - g * g) * (1.0 + mu * mu) / (8.0 * pi * (2.0 + g * g) * (1.0 + g * g - 2.0 * g * mu).powf(1.5)); let (mut thick, mut s) = (Vec3::ZERO, [0.0; N]);
    for i in 0..32 {
        let p = eye + d * l * (i as f32 + 0.5); let r = density(p.length() - EARTH) * scale; thick += r * l; if hits_ground(p, sun) { continue; } let t = thick + depth(p, sun) * scale;
        for (k, s) in s.iter_mut().enumerate() { *s += (-(t.x * RAYLEIGH[k] + t.y * 1.11 * MIE + t.z * OZONE[k])).exp() * (r.x * rayleigh * RAYLEIGH[k] + r.y * mie * MIE) * IRRADIANCE[k] * l; }
    }
    xyz(&s)
}
/// Half a turn of azimuths from opposite the sun, mirrored to the other half.
fn mirrored(row: &mut [Vec3], shift: f32, f: impl Fn(f32) -> Vec3) { for x in 0..WIDTH / 2 { let c = f(std::f32::consts::TAU * (x as f32 + shift) / WIDTH as f32); row[x] = c; row[WIDTH - 1 - x] = c; } }

/// The four wavelengths (630, 560, 490, 430 nm) of the multiple scattering model; lengths in km.
mod multiple {
    use super::*;
    use xen_core::Vec4;
    pub const EARTH: f32 = 6371.0;
    const THICK: f32 = 100.0;
    const SUN: Vec4 = Vec4::new(1.679, 1.828, 1.986, 1.307);
    const W: usize = 256;
    const H: usize = 64;
    fn xyz(l: Vec4) -> Vec3 { Vec3::new(53.386_917, 22.981_337, 0.0) * l.x + Vec3::new(43.904_845, 71.347_79, 0.102_506_87) * l.y + Vec3::new(1.613_727_8, 18.422_96, 31.742_92) * l.z + Vec3::new(20.762_669, 2.361_421_3, 110.480_1) * l.w }
    pub struct Air { scale: Vec3, table: Vec<Vec4> }
    /// Distance to a sphere around the origin; negative without one.
    fn sphere(p: Vec3, d: Vec3, r: f32) -> f32 { let b = p.dot(d); let c = p.length_squared() - r * r; if c > 0.0 && b > 0.0 { return -1.0; } let q = b * b - c; if q < 0.0 { -1.0 } else if c <= 0.0 { -b + q.sqrt() } else { -b - q.sqrt() } }
    fn exp(v: Vec4) -> Vec4 { v.map(f32::exp) }
    impl Air {
        pub fn new(scale: Vec3) -> Self {
            let mut a = Self { scale, table: vec![] }; let mut t = Vec::with_capacity(W * H);
            for y in 0..H { for x in 0..W { let c = 2.0 * x as f32 / (W - 1) as f32 - 1.0; t.push(a.through(Vec3::new(0.0, 0.0, EARTH + THICK * y as f32 / (H - 1) as f32), Vec3::new(-(1.0 - c * c).max(0.0).sqrt(), 0.0, c))); } }
            a.table = t; a
        }
        /// Molecular scattering, aerosol scattering, extinction.
        fn at(&self, h: f32) -> (Vec4, Vec4, Vec4) {
            let h = h.max(0.0); let m = Vec4::new(6.605e-3, 1.067e-2, 1.842e-2, 3.156e-2) * (-0.077_719_71 * h.powf(1.163_642_4)).exp() * self.scale.x; let l = h.max(1e-4).ln(); let q = l - 3.22261;
            // Cross-sections and densities multiplied beforehand: apart they leave the range where f32 is exact.
            let ozone = Vec4::new(3.472e-5, 3.914e-5, 1.349e-5, 1.103e-6) * (334.5 * 3.785_474) * (-5.555_555_6 * q * q - l).exp() * self.scale.z; let a = 1.3681 * ((-h / 0.73).exp() + 2e6 / 1.3681e20) * self.scale.y;
            let s = Vec4::new(1.5908e-2, 1.7711e-2, 2.0942e-2, 2.4033e-2) * a; (m, s, m + ozone + s + Vec4::new(2.8722e-4, 4.6168e-4, 7.9706e-4, 1.3578e-3) * a)
        }
        pub fn through(&self, p: Vec3, d: Vec3) -> Vec4 { let l = sphere(p, d, EARTH + THICK) / 64.0; exp(-(0..64).map(|i| self.at((p + d * l * (i as f32 + 0.5)).length() - EARTH).2).sum::<Vec4>() * l) }
        fn look(&self, c: f32, h: f32) -> Vec4 { let (x, y) = ((0.5 * c + 0.5).clamp(0.0, 1.0) * (W - 1) as f32, h.clamp(0.0, 1.0) * (H - 1) as f32); let (i, j) = ((x as usize).min(W - 2), (y as usize).min(H - 2)); let (f, g) = (x - i as f32, y - j as f32); let t = |x: usize, y: usize| self.table[y * W + x]; t(i, j).lerp(t(i + 1, j), f).lerp(t(i, j + 1).lerp(t(i + 1, j + 1), f), g) }
        /// Light scattered more than once, or off the ground (albedo 0.3).
        fn again(&self, c: f32, h: f32, d: f32) -> Vec4 {
            let pi = std::f32::consts::PI; let solid = 2.0 * pi * (1.0 - (1.0 - (EARTH / d) * (EARTH / d)).max(0.0).sqrt()); let up = self.look(1.0, 0.0) / self.look(1.0, h); let ground = self.look(c, 0.0) * up * (solid / (4.0 * pi) * 0.3 / pi * c);
            ground + Vec4::new(0.217, 0.347, 0.594, 1.0) * (0.02 / (1.0 + 5.0 * (-17.92 * c).exp()))
        }
        pub fn sky(&self, d: Vec3, sun: Vec3, eye: Vec3) -> Vec3 {
            let ground = sphere(eye, d, EARTH); let l = if ground > 0.0 { ground } else { sphere(eye, d, EARTH + THICK) } / 64.0; let mu = d.dot(sun); let pi = std::f32::consts::PI; let (pm, g) = (3.0 / (16.0 * pi) * (1.0 + mu * mu), 0.8f32); let pa = (1.0 - g * g) / (4.0 * pi * (1.0 + g * g - 2.0 * g * mu).powf(1.5)); let (mut o, mut t) = (Vec4::ZERO, Vec4::ONE);
            for i in 0..64 {
                let p = eye + d * l * (i as f32 + 0.5); let r = p.length(); let h = r - EARTH; let c = p.dot(sun) / r; let (m, a, e) = self.at(h); let direct = self.look(c, h / THICK); let more = self.again(c, h / THICK, r); let s = SUN * (m * (direct * pm + more) + a * (direct * pa + more)); let step = exp(-e * l); o += t * (s - s * step) / e.max(Vec4::splat(1e-7)); t *= step;
            }
            xyz(o)
        }
        pub fn sun(&self, eye: Vec3, d: Vec3, solid: f32) -> Vec3 { xyz(SUN * self.through(eye, d) / solid) }
    }
}
/// `world`: Blender turns the sun clockwise from +Y in a world but anticlockwise in a material or light; both are matched.
pub fn nishita(p: &PropBag, multiple: bool, world: bool) -> Vec<f32> {
    use std::f32::consts::{FRAC_PI_2, PI, TAU};
    let km = if multiple { 99_999.0 } else { 59_999.0 }; let altitude = p.f32("altitude").clamp(1.0, km); let scale = Vec3::new(p.f32("air_density"), p.f32("aerosol_density"), p.f32("ozone_density")); let mut e = p.f32("sun_elevation") % TAU; if e > PI { e -= TAU; } else if e < -PI { e += TAU; }
    let mut turn = p.f32("sun_rotation"); if e > FRAC_PI_2 { e = PI - e; turn += PI; } else if e < -FRAC_PI_2 { e = -PI - e; turn += PI; }
    if world { turn = -turn; } turn = turn.rem_euclid(TAU);
    let at = |lat: f32, lon: f32| Vec3::new(-lat.cos() * lon.cos(), -lat.cos() * lon.sin(), lat.sin()); let sun = at(e, PI); let size = p.f32("sun_size"); let solid = (TAU * (1.0 - (size * 0.5).cos())).max(1e-12); let edges = [e - size * 0.5, e + size * 0.5]; let mut t = vec![Vec3::ZERO; WIDTH * HEIGHT]; let half = HEIGHT / 2;
    let (ground, discs) = if multiple {
        let eye = Vec3::new(0.0, 0.0, multiple::EARTH + altitude / 1000.0); let air = multiple::Air::new(scale);
        for (y, row) in t.chunks_mut(WIDTH).enumerate() { let v = (y as f32 + 0.5) / half as f32 - 1.0; mirrored(row, 0.5, |lon| air.sky(at(v * v.abs() * FRAC_PI_2, lon), sun, eye)); }
        (-(multiple::EARTH / eye.z).acos(), edges.map(|a| air.sun(eye, at(a, PI), solid)))
    } else {
        let eye = Vec3::new(0.0, 0.0, EARTH + altitude); let lat = |y: usize| { let v = y as f32 / half as f32 - 1.0; v * v * FRAC_PI_2 };
        for y in half..HEIGHT { mirrored(&mut t[y * WIDTH..][..WIDTH], 0.0, |lon| single(at(lat(y), lon), sun, eye, scale)); }
        let horizon = t[half * WIDTH..][..WIDTH].to_vec(); for y in 0..half { let z = lat(y).sin(); let f = if z < 0.4 { (1.0 - 2.5 * z).powi(3) } else { 0.0 }; for (o, h) in t[y * WIDTH..].iter_mut().zip(&horizon) { *o = *h * f; } }
        (0.0, edges.map(|a| if edges[1] <= 0.0 { Vec3::ZERO } else { let t = depth(eye, at(a.max(0.0), PI)) * scale; xyz(&std::array::from_fn(|k| IRRADIANCE[k] / solid * (-(t.x * RAYLEIGH[k] + t.y * 1.11 * MIE)).exp())) }))
    };
    let mut o = vec![e, turn, if p.bool("sun_disc") { size } else { -1.0 }, p.f32("sun_intensity"), ground]; for c in discs { o.extend(c.to_array()); } o.push(0.0); o.extend(t.iter().flat_map(|c| c.to_array())); o
}

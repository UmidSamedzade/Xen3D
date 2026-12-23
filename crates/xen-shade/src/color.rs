//! Colour management: transfer functions, colour spaces, and Blender's view transforms, looks, exposure and gamma.
use std::sync::OnceLock;
use xen_core::{glam::{Mat3, Vec3}, Result, XenError};

pub fn srgb_to_linear(c: f32) -> f32 { if c < 0.04045 { if c < 0.0 { 0.0 } else { c * (1.0 / 12.92) } } else { ((c + 0.055) * (1.0 / 1.055)).powf(2.4) } }
pub fn linear_to_srgb(c: f32) -> f32 { if c < 0.0031308 { if c < 0.0 { 0.0 } else { c * 12.92 } } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 } }
/// Rec.709 luminance.
pub fn luminance(c: Vec3) -> f32 { c.dot(Vec3::new(0.2126, 0.7152, 0.0722)) }

const LOOK: usize = 1025;
const CURVE: usize = 129;
/// First of the 33 peak levels at which Filmic begins to pull bright colours to grey.
const HOT: usize = 21;
/// The curves of view.bin, fitted by tests/fixtures/fit_views.py: how much Filmic pulls bright colours to grey at 12 peak levels (a base-2
/// logarithm), its contrast curves from very high to very low, and AgX's punchy curve.
struct Fits { hot: Vec<f32>, curves: Vec<Vec<f32>> }
fn fits() -> &'static Fits {
    static F: OnceLock<Fits> = OnceLock::new();
    F.get_or_init(|| { let f: Vec<f32> = include_bytes!("view.bin").chunks_exact(4).map(|v| f32::from_le_bytes([v[0], v[1], v[2], v[3]])).collect(); Fits { hot: f[..33 - HOT].to_vec(), curves: f[33 - HOT..].chunks_exact(CURVE).map(|c| c.to_vec()).collect() } })
}
fn curve(t: &[f32], x: f32) -> f32 { let p = x.clamp(0.0, 1.0) * (t.len() - 1) as f32; let i = (p as usize).min(t.len() - 2); t[i] + (t[i + 1] - t[i]) * (p - i as f32) }
fn curve3(t: &[f32], c: Vec3) -> Vec3 { Vec3::new(curve(t, c.x), curve(t, c.y), curve(t, c.z)) }

/// Blender evaluates its views as coarse lattices over logarithms with tetrahedral interpolation, which moves saturated colours visibly away
/// from the formulas behind them. So the formulas are worked out here on lattices of the same spacing; no table of Blender's is included.
#[derive(Debug)]
struct Lattice { n: usize, at: Vec<Vec3> }
impl Lattice {
    /// `f` of the colour at every point, whose channels are 2^(lo + range i / (n - 1)).
    fn new(n: usize, lo: f32, range: f32, f: impl Fn(Vec3) -> Vec3 + Sync) -> Self {
        let level: Vec<f32> = (0..n).map(|i| (lo as f64 + range as f64 * i as f64 / (n - 1) as f64).exp2() as f32).collect(); let mut at = vec![Vec3::ZERO; n * n * n]; let threads = std::thread::available_parallelism().map_or(1, |t| t.get()); let part = n.div_ceil(threads);
        std::thread::scope(|s| for (k, out) in at.chunks_mut(part * n * n).enumerate() { let (f, level) = (&f, &level); s.spawn(move || for (i, o) in out.iter_mut().enumerate() { let i = i + k * part * n * n; *o = f(Vec3::new(level[i % n], level[i / n % n], level[i / n / n])); }); }); Self { n, at }
    }
    fn get(&self, x: Vec3) -> Vec3 {
        let (n, t) = (self.n, &self.at); let p = x.clamp(Vec3::ZERO, Vec3::ONE) * (n - 1) as f32; let i = [p.x as usize, p.y as usize, p.z as usize].map(|i| i.min(n - 2)); let f = [p.x - i[0] as f32, p.y - i[1] as f32, p.z - i[2] as f32]; let step = [1, n, n * n];
        let mut o = [0, 1, 2]; if f[o[1]] > f[o[0]] { o.swap(0, 1); }
        if f[o[2]] > f[o[1]] { o.swap(1, 2); }
        if f[o[1]] > f[o[0]] { o.swap(0, 1); }
        let a = i[0] + i[1] * n + i[2] * n * n; let (b, c) = (a + step[o[0]], a + step[o[0]] + step[o[1]]); t[a] * (1.0 - f[o[0]]) + t[b] * (f[o[0]] - f[o[1]]) + t[c] * (f[o[1]] - f[o[2]]) + t[a + 1 + n + n * n] * f[o[2]]
    }
}
const LO: f32 = -12.47393;
fn log(c: Vec3) -> Vec3 { (c.max(Vec3::splat(f32::MIN_POSITIVE)).map(f32::log2) - LO) / 25.0 }
fn unlog(x: Vec3) -> Vec3 { (x * 25.0 + LO).map(f32::exp2) }

/// Rec.709 to FilmLight's E-Gamut, in which AgX's lattices are laid out; E-Gamut to Rec.2020 and back.
const TO_E: Mat3 = Mat3::from_cols_array(&[0.559_371_1, 0.076_220_735, 0.065_526_74, 0.304_783_3, 0.787_971_8, 0.164_546_79, 0.135_845_57, 0.135_807_47, 0.769_926_5]);
const E_TO_2020: Mat3 = Mat3::from_cols_array(&[1.137_580_8, -0.019_087_465, -0.097_311_15, 0.008_350_443, 1.215_335_2, -0.100_873_23, -0.145_931_2, -0.196_247_76, 1.198_184_4]);
const E_FROM_2020: Mat3 = Mat3::from_cols_array(&[0.888_404_07, 0.025_956_573, 0.074_337_43, 0.002_916_310_4, 0.834_243_36, 0.070_470_47, 0.108_679_6, 0.139_800_07, 0.855_192_1]);
/// Rec.2020 with its primaries pulled in and turned, and from the less pulled in ones the picture is formed in to Rec.709.
const INSET: Mat3 = Mat3::from_cols_array(&[0.856_595_8, 0.137_327_91, 0.111_908_57, 0.095_130_85, 0.761_214_3, 0.076_810_05, 0.048_273_32, 0.101_457_79, 0.811_281_4]);
const OUTSET: Mat3 = Mat3::from_cols_array(&[1.964_913_2, -0.299_333_1, -0.164_369_75, -0.856_027_5, 1.326_403, -0.238_210_48, -0.108_885_85, -0.027_069_883, 1.402_580_3]);
/// E-Gamut to what "AgX Log" takes the logarithm of, and from there to Rec.709.
const E_TO_LOG: Mat3 = Mat3::from_cols_array(&[0.967_971_5, 0.131_810_1, 0.046_878_584, 0.117_890_11, 0.916_078_4, 0.012_432_748, -0.085_861_64, -0.047_888_484, 0.940_688_67]);
const LOG_TO_709: Mat3 = Mat3::from_cols_array(&[2.114_473_3, -0.370_504_26, -0.165_931_4, -1.027_378_4, 1.552_926_2, -0.254_715_53, -0.087_094_925, -0.182_421_92, 1.420_646_9]);
/// Luminance in Rec.2020 and Rec.709 as AgX weighs it.
const LUMA_2020: Vec3 = Vec3::new(0.265_818_04, 0.598_469_86, 0.135_712_1);
const LUMA_709: Vec3 = Vec3::new(0.210_352_44, 0.649_791_05, 0.139_856_51);
/// Brings a colour outside the gamut in by raising all channels until none is negative, then darkens it by what that added in luminance, seen
/// halfway between the colour and its opponent. `blend` leans to the colour itself the brighter it is.
fn guard(c: Vec3, luma: Vec3, blend: bool) -> Vec3 {
    let low = c.min_element(); let o = c - low.min(0.0); let q = |c: Vec3, low: f32| { let y = c.dot(luma); let both = 2.0 * y - low; if blend { both + (y - both) * y.max(0.0).powf(0.08) } else { both } };
    let (a, b) = (q(c, low), q(o, low.max(0.0))); if b > a { o * (a / b) } else { o }
}
/// AgX's curve over 16.5 stops: a sigmoid through middle grey, for the exponent 2.4.
fn sigmoid(c: f32) -> f32 { let x = ((c.max(1e-12) / 0.18).log2() + 10.0) / 16.5; let x = x.max(0.0) - 0.606_060_6; let s = if x > 0.0 { 0.715_198_3 } else { -0.565_675_66 }; let t = (x * 2.4 / s).max(0.0); let r = (1.0 + t * t.sqrt()).cbrt(); (s * t / (r * r) + 0.489_437_1).max(0.0) }
/// Hue in sixths of a turn.
fn hue(c: Vec3) -> f32 { let (m, d) = (c.max_element(), c.max_element() - c.min_element()); if d <= 0.0 { 0.0 } else if m == c.x { ((c.y - c.z) / d).rem_euclid(6.0) } else if m == c.y { (c.z - c.x) / d + 2.0 } else { (c.x - c.y) / d + 4.0 } }
/// AgX's picture of an E-Gamut colour, encoded with the exponent 1 / 2.4. The curve works on each channel, which turns hues; 60 % of that is undone.
fn agx(c: Vec3) -> Vec3 {
    let c = INSET * guard(E_TO_2020 * c, LUMA_2020, false); let s = c.map(|x| sigmoid(x).powf(2.4)); let (a, b) = (hue(c), hue(s)); let h = b + ((a - b + 3.0).rem_euclid(6.0) - 3.0) * 0.6; let (top, d) = (s.max_element(), s.max_element() - s.min_element());
    let k = |n: f32| { let q = (n + h).rem_euclid(6.0); top - d * q.min(4.0 - q).clamp(0.0, 1.0) }; guard(OUTSET * Vec3::new(k(5.0), k(3.0), k(1.0)), LUMA_709, true).map(|x| x.clamp(0.0, 1.0).powf(1.0 / 2.4))
}
/// Khronos PBR Neutral (Apache-2.0, KhronosGroup/ToneMapping).
fn neutral(c: Vec3) -> Vec3 {
    let x = c.min_element(); let c = c - if x < 0.08 { x - 6.25 * x * x } else { 0.04 }; let peak = c.max_element(); if peak < 0.76 { return c; }
    let p = 1.0 - 0.0576 / (peak - 0.52); (c * (p / peak)).lerp(Vec3::splat(p), 1.0 - 1.0 / (0.15 * (peak - p) + 1.0))
}
fn agx_view() -> &'static Lattice { static L: OnceLock<Lattice> = OnceLock::new(); L.get_or_init(|| Lattice::new(57, LO, 25.0, agx)) }
fn agx_gamut() -> &'static Lattice { static L: OnceLock<Lattice> = OnceLock::new(); L.get_or_init(|| Lattice::new(37, LO, 25.0, |c| log(E_FROM_2020 * guard(E_TO_2020 * c, LUMA_2020, false)).clamp(Vec3::ZERO, Vec3::ONE))) }
fn neutral_view() -> &'static Lattice { static L: OnceLock<Lattice> = OnceLock::new(); L.get_or_init(|| Lattice::new(57, -9.0, 19.0, |c| neutral(c).clamp(Vec3::ZERO, Vec3::ONE))) }
/// Filmic's 16.5 stops, very bright colours fading to grey.
fn filmic_log() -> &'static Lattice {
    static L: OnceLock<Lattice> = OnceLock::new();
    L.get_or_init(|| Lattice::new(33, LO, 25.0, |c| { let peak = c.max_element(); let i = ((peak.log2() - LO) / 25.0 * 32.0).round() as usize; let w = if i < HOT { 0.0 } else { fits().hot[i - HOT].exp2() }; (((c + (Vec3::splat(peak) - c) * w).map(f32::log2) - LO) / 16.5).max(Vec3::splat(2.66e-4)) }))
}
fn filmic(c: Vec3) -> Vec3 { filmic_log().get(log(c)).clamp(Vec3::ZERO, Vec3::ONE) }

/// Linear Rec.709 to the space "AgX Log", in which AgX's looks work.
pub fn agx_log(c: Vec3) -> Vec3 { log(E_TO_LOG * unlog(agx_gamut().get(log(TO_E * c)))) }

#[derive(Clone, Copy, Debug, PartialEq)]
enum Transform { Raw, Standard, AgX, Filmic, FilmicLog, Khronos }
#[derive(Clone, Debug, PartialEq)]
enum Look { None, /// Over Filmic Log.
    Filmic(Vec<f32>), Grade { contrast: f32, saturation: f32 }, Punchy(Vec<f32>), Greyscale }

/// Scene-linear Rec.709 to display-encoded sRGB, as Blender writes it into a PNG.
#[derive(Clone, Debug, PartialEq)]
pub struct View { transform: Transform, look: Look, pub exposure: f32, pub gamma: f32 }
impl View {
    /// From "types/ColorManagedViewSettings": view_transform, look, exposure, gamma. White balance and view curves are Unsupported when switched on.
    pub fn from_settings(s: &xen_core::PropBag) -> Result<Self> {
        for (k, n) in [("use_white_balance", "white balance"), ("use_curve_mapping", "view curves")] { if s.bool(k) { return Err(XenError::unsupported(format!("colour management with {n}; switch view_settings.{k} off and grade in the material, light or compositor instead"))); } }
        Self::new(s.str("view_transform"), s.str("look"), s.f32("exposure"), s.f32("gamma"))
    }
    /// Names as in Blender: "Standard", "Raw", "AgX", "Filmic", "Filmic Log", "Khronos PBR Neutral"; look "None" or e.g. "AgX - Punchy", "High Contrast".
    pub fn new(transform: &str, look: &str, exposure: f32, gamma: f32) -> Result<Self> {
        let t = match transform { "Standard" => Transform::Standard, "Raw" => Transform::Raw, "AgX" => Transform::AgX, "Filmic" => Transform::Filmic, "Filmic Log" => Transform::FilmicLog, "Khronos PBR Neutral" => Transform::Khronos, _ => return Err(XenError::unsupported(format!("the view transform '{transform}'; use Standard, Raw, AgX, Filmic, Filmic Log or Khronos PBR Neutral"))) };
        let bad = |list: &str| Err(XenError::invalid(format!("the look '{look}' does not exist for the view transform '{transform}'; use {list}")));
        if !exposure.is_finite() || !gamma.is_finite() || gamma <= 0.0 { return Err(XenError::invalid("exposure must be finite and gamma above 0")); }
        let look = if matches!(look, "None" | "NONE" | "") { Look::None } else if t == Transform::AgX {
            let grade = |contrast, saturation| Look::Grade { contrast, saturation };
            match look.strip_prefix("AgX - ").unwrap_or(look) {
                "Punchy" => Look::Punchy((0..LOOK).map(|i| curve(&fits().curves[7], i as f32 / (LOOK - 1) as f32)).collect()), "Greyscale" => Look::Greyscale, "Very High Contrast" => grade(1.57, 0.9), "High Contrast" => grade(1.4, 0.95), "Medium High Contrast" => grade(1.2, 1.0), "Base Contrast" => grade(1.0, 1.0),
                "Medium Low Contrast" => grade(0.9, 1.05), "Low Contrast" => grade(0.8, 1.1), "Very Low Contrast" => grade(0.7, 1.15), _ => return bad("None, or AgX - Punchy, Greyscale, Very High Contrast, High Contrast, Medium High Contrast, Base Contrast, Medium Low Contrast, Low Contrast or Very Low Contrast"),
            }
        } else {
            let Some(k) = ["Very High Contrast", "High Contrast", "Medium High Contrast", "Medium Contrast", "Medium Low Contrast", "Low Contrast", "Very Low Contrast"].iter().position(|n| *n == look) else { return bad("None, Very High Contrast, High Contrast, Medium High Contrast, Medium Contrast, Medium Low Contrast, Low Contrast or Very Low Contrast") };
            // Medium Contrast changes nothing in the log space, but colours still pass through it, and nothing there stops them at white.
            if k == 3 { Look::Filmic(vec![]) } else {
                // The look's curve, then back through the medium one, which the view applies again.
                let c = &fits().curves; Look::Filmic((0..LOOK).map(|i| { let y = curve(&c[k], i as f32 / (LOOK - 1) as f32); let (mut a, mut b) = (0.0f32, 1.0f32); for _ in 0..30 { let m = (a + b) * 0.5; if curve(&c[3], m) < y { a = m } else { b = m } } (a + b) * 0.5 }).collect())
            }
        };
        Ok(Self { transform: t, look, exposure, gamma })
    }
    /// Result in 0..1, ready for 8-bit rounding. Infinite and NaN input is safe.
    pub fn apply(&self, rgb: Vec3) -> Vec3 {
        let mut c = (rgb * self.exposure.exp2()).map(|x| if x.is_nan() { 0.0 } else { x.clamp(-1e30, 1e30) }); let f = fits(); let mut transform = self.transform;
        match &self.look {
            Look::None => {}
            // Looks work on Filmic Log, where that view then stays.
            Look::Filmic(t) => { c = if t.is_empty() { filmic_log().get(log(c)) } else { curve3(t, filmic(c)) }; if self.transform == Transform::FilmicLog { transform = Transform::Raw; } else { c = (c * 16.5 + LO).map(f32::exp2); } }
            l => {
                let x = log(E_TO_LOG * unlog(agx_gamut().get(log(TO_E * c))));
                let x = match l { Look::Grade { contrast, saturation } => { let q = (x - 0.4) * *contrast + 0.4; let y = Vec3::splat(luminance(q)); y + (q - y) * *saturation } Look::Punchy(t) => curve3(t, x), _ => log(Vec3::splat(unlog(x).dot(Vec3::new(0.258_923_54, 0.610_498_5, 0.130_577_93)))) };
                c = LOG_TO_709 * unlog(x);
            }
        }
        let encode = |c: Vec3| c.map(linear_to_srgb);
        c = match transform {
            Transform::Raw => c, Transform::Standard => encode(c), Transform::Filmic => curve3(&f.curves[3], filmic(c)), Transform::FilmicLog => filmic(c),
            // The screen's own sRGB encoding, of a picture made for an exponent of 2.4.
            Transform::AgX => agx_view().get(log(TO_E * c)).map(|v| if v > 0.090_473_85 { 1.055 * v - 0.055 } else { 12.92 * v.max(0.0).powf(2.4) }),
            Transform::Khronos => encode(neutral_view().get((c.max(Vec3::splat(f32::MIN_POSITIVE)).map(f32::log2) + 9.0) / 19.0)),
        };
        c = c.clamp(Vec3::ZERO, Vec3::ONE); if self.gamma != 1.0 { c = c.map(|x| x.powf(1.0 / self.gamma)); } c
    }
    /// `fn xen_display(rgb: vec3<f32>) -> vec3<f32>`, self-contained apart from `fn xen_view_data(i: u32) -> f32`, which must read `wgsl_data`.
    /// The text is the same for every view.
    pub fn wgsl(&self) -> String { include_str!("../wgsl/view.wgsl").into() }
    /// Settings, curves and lattices, up to 709 000 numbers.
    pub fn wgsl_data(&self) -> Vec<f32> {
        let f = fits(); let (kind, contrast, saturation, table) = match &self.look { Look::None => (0, 1.0, 1.0, None), Look::Filmic(t) => (1, if t.is_empty() { 0.0 } else { 1.0 }, 1.0, Some(t)), Look::Grade { contrast, saturation } => (2, *contrast, *saturation, None), Look::Punchy(t) => (3, 1.0, 1.0, Some(t)), Look::Greyscale => (4, 1.0, 1.0, None) };
        let view = match self.transform { Transform::AgX => Some(agx_view()), Transform::Khronos => Some(neutral_view()), Transform::Filmic | Transform::FilmicLog => Some(filmic_log()), Transform::Raw | Transform::Standard => None }; let looks = match kind { 0 => None, 1 => Some(filmic_log()), _ => Some(agx_gamut()) };
        let mut o = vec![self.exposure.exp2(), 1.0 / self.gamma, kind as f32, self.transform as u32 as f32, contrast, saturation, view.map_or(2, |l| l.n) as f32, (8 + LOOK + CURVE + view.map_or(0, |l| l.at.len() * 3)) as f32];
        if let Some(t) = table { o.extend(t); } o.resize(8 + LOOK, 0.0); o.extend(&f.curves[3]); for l in [view, looks].into_iter().flatten() { o.extend(l.at.iter().flat_map(|c| c.to_array())); } o
    }
}

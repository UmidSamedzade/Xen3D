//! Colour management: transfer functions, colour spaces, and Blender's view transforms, looks, exposure and gamma.
use std::sync::OnceLock;
use xen_core::{glam::{Mat3, Vec3}, Result, XenError};

pub fn srgb_to_linear(c: f32) -> f32 { if c < 0.04045 { if c < 0.0 { 0.0 } else { c * (1.0 / 12.92) } } else { ((c + 0.055) * (1.0 / 1.055)).powf(2.4) } }
pub fn linear_to_srgb(c: f32) -> f32 { if c < 0.0031308 { if c < 0.0 { 0.0 } else { c * 12.92 } } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 } }
/// Rec.709 luminance.
pub fn luminance(c: Vec3) -> f32 { c.dot(Vec3::new(0.2126, 0.7152, 0.0722)) }

const N: usize = 25;
const LOOK: usize = 1025;
const CURVE: usize = 129;
const HOT: usize = 33;
/// The lattices and curves of view.bin, fitted by tests/fixtures/fit_views.py: AgX over `formation` of `INSET`, how much Filmic pulls
/// bright colours to grey (a logarithm, over the peak's), Filmic's contrast curves from very high to very low, and AgX's punchy curve.
struct Fits { agx: Vec<Vec3>, hot: Vec<f32>, curves: Vec<Vec<f32>> }
fn fits() -> &'static Fits {
    static F: OnceLock<Fits> = OnceLock::new();
    F.get_or_init(|| {
        let b = include_bytes!("view.bin"); let (agx, rest) = b.split_at(N * N * N * 6); let f: Vec<f32> = rest.chunks_exact(4).map(|v| f32::from_le_bytes([v[0], v[1], v[2], v[3]])).collect();
        Fits { agx: agx.chunks_exact(6).map(|c| Vec3::from_array(std::array::from_fn(|i| i16::from_le_bytes([c[i * 2], c[i * 2 + 1]]) as f32 / 16384.0))).collect(), hot: f[..HOT].to_vec(), curves: f[HOT..].chunks_exact(CURVE).map(|c| c.to_vec()).collect() }
    })
}
fn curve(t: &[f32], x: f32) -> f32 { let p = x.clamp(0.0, 1.0) * (t.len() - 1) as f32; let i = (p as usize).min(t.len() - 2); t[i] + (t[i + 1] - t[i]) * (p - i as f32) }
fn curve3(t: &[f32], c: Vec3) -> Vec3 { Vec3::new(curve(t, c.x), curve(t, c.y), curve(t, c.z)) }
/// Tetrahedral interpolation.
fn lattice(t: &[Vec3], x: Vec3) -> Vec3 {
    let p = x.clamp(Vec3::ZERO, Vec3::ONE) * (N - 1) as f32; let i = [p.x as usize, p.y as usize, p.z as usize].map(|i| i.min(N - 2)); let f = [p.x - i[0] as f32, p.y - i[1] as f32, p.z - i[2] as f32]; const S: [usize; 3] = [1, N, N * N];
    let mut o = [0, 1, 2]; if f[o[1]] > f[o[0]] { o.swap(0, 1); }
    if f[o[2]] > f[o[1]] { o.swap(1, 2); }
    if f[o[1]] > f[o[0]] { o.swap(0, 1); }
    let a = i[0] + i[1] * N + i[2] * N * N; let (b, c) = (a + S[o[0]], a + S[o[0]] + S[o[1]]); t[a] * (1.0 - f[o[0]]) + t[b] * (f[o[0]] - f[o[1]]) + t[c] * (f[o[1]] - f[o[2]]) + t[a + 1 + N + N * N] * f[o[2]]
}
const TINY: Vec3 = Vec3::splat(1e-10);
fn log(c: Vec3) -> Vec3 { (c.max(TINY).map(f32::log2) + 12.47393) / 25.0 }
fn unlog(x: Vec3) -> Vec3 { (x * 25.0 - 12.47393).map(f32::exp2) }
/// Blender's "Filmic Log": 16.5 stops, very bright colours fading to grey.
fn filmic(c: Vec3) -> Vec3 {
    let c = c.clamp(Vec3::splat(1.757_788e-4), Vec3::splat(5898.245)); let peak = c.max_element(); let x = (peak.log2() + 12.47393) / 25.0; let w = if x < 0.6 { 0.0 } else { curve(&fits().hot, (x - 0.6) * 2.5).min(0.0).exp2() };
    ((c + (Vec3::splat(peak) - c) * w).map(f32::log2) + 12.47393) / 16.5
}
/// A sigmoid over 16.5 stops, which spaces the AgX lattice's points evenly over what the eye sees.
fn formation(c: Vec3) -> Vec3 {
    c.map(|c| { let x = (((c.max(1e-10) / 0.18).log2() + 10.0) / 16.5).clamp(0.0, 1.0) - 0.6060606; let s = if x > 0.0 { 0.715_198_3 } else { -0.565_675_66 }; let t = (x * 2.4 / s).max(0.0); let r = (1.0 + t * t.sqrt()).cbrt(); s * t / (r * r) + 0.489_437_1 })
}
/// Rec.709 to the primaries of the AgX lattice.
const INSET: Mat3 = Mat3::from_cols_array(&[0.534_497_3, 0.129_647_15, 0.075_068_51, 0.399_184_07, 0.752_877_65, 0.181_423_53, 0.066_318_61, 0.117_475_2, 0.743_507_96]);
/// Rec.709 to "AgX Log" before the logarithm, and back.
const AGX_LOG: Mat3 = Mat3::from_cols_array(&[0.544_814_75, 0.140_416_95, 0.088_810_42, 0.373_787_4, 0.754_137_55, 0.178_871_76, 0.081_397_86, 0.105_445_5, 0.732_317_8]);
const AGX_LINEAR: Mat3 = Mat3::from_cols_array(&[2.114_473_4, -0.370_504_27, -0.165_931_4, -1.027_378_5, 1.552_926_2, -0.254_715_53, -0.087_094_92, -0.182_421_92, 1.420_646_9]);
const TO_E: Mat3 = Mat3::from_cols_array(&[0.559_371_1, 0.076_220_73, 0.065_526_74, 0.304_783_3, 0.787_971_8, 0.164_546_78, 0.135_845_57, 0.135_807_47, 0.769_926_5]);
const FROM_E: Mat3 = Mat3::from_cols_array(&[1.907_248_3, -0.162_497_92, -0.127_593_03, -0.692_966_5, 1.376_655_3, -0.235_238_52, -0.214_281_77, -0.214_157_41, 1.362_831_6]);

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
                "Punchy" => Look::Punchy((0..LOOK).map(|i| curve(&fits().curves[7], i as f32 / (LOOK - 1) as f32)).collect()), "Greyscale" => Look::Greyscale, "Very High Contrast" => grade(1.57, 0.9), "High Contrast" => grade(1.4, 0.95), "Medium High Contrast" => grade(1.2, 1.0), "Base Contrast" => Look::None,
                "Medium Low Contrast" => grade(0.9, 1.05), "Low Contrast" => grade(0.8, 1.1), "Very Low Contrast" => grade(0.7, 1.15), _ => return bad("None, or AgX - Punchy, Greyscale, Very High Contrast, High Contrast, Medium High Contrast, Base Contrast, Medium Low Contrast, Low Contrast or Very Low Contrast"),
            }
        } else {
            let Some(k) = ["Very High Contrast", "High Contrast", "Medium High Contrast", "Medium Contrast", "Medium Low Contrast", "Low Contrast", "Very Low Contrast"].iter().position(|n| *n == look) else { return bad("None, Very High Contrast, High Contrast, Medium High Contrast, Medium Contrast, Medium Low Contrast, Low Contrast or Very Low Contrast") };
            {
                // The look's curve, then back through the medium one, which the view applies again.
                let c = &fits().curves; Look::Filmic((0..LOOK).map(|i| { let y = curve(&c[k], i as f32 / (LOOK - 1) as f32); let (mut a, mut b) = (0.0f32, 1.0f32); for _ in 0..30 { let m = (a + b) * 0.5; if curve(&c[3], m) < y { a = m } else { b = m } } (a + b) * 0.5 }).collect())
            }
        };
        Ok(Self { transform: t, look, exposure, gamma })
    }
    /// Result in 0..1, ready for 8-bit rounding. Infinite and NaN input is safe.
    pub fn apply(&self, rgb: Vec3) -> Vec3 {
        let mut c = (rgb * self.exposure.exp2()).map(|x| if x.is_nan() { 0.0 } else { x.clamp(-1e30, 1e30) }); let f = fits();
        match &self.look {
            Look::None => {}
            Look::Filmic(t) => c = (curve3(t, filmic(c)) * 16.5 - 12.47393).map(f32::exp2),
            l => {
                let x = log(AGX_LOG * c); let x = match l { Look::Grade { contrast, saturation } => { let q = (x - 0.4) * *contrast + 0.4; Vec3::splat(luminance(q)).lerp(q, *saturation) } Look::Punchy(t) => curve3(t, x), _ => log(Vec3::splat(unlog(x).dot(Vec3::new(0.258_923_54, 0.610_498_5, 0.130_577_93)))) };
                // The view clamps to the primaries of its lattice, FilmLight's E-Gamut.
                c = FROM_E * (TO_E * (AGX_LINEAR * unlog(x))).max(TINY);
            }
        }
        let encode = |c: Vec3| c.map(linear_to_srgb);
        c = match self.transform {
            Transform::Raw => c, Transform::Standard => encode(c), Transform::AgX => lattice(&f.agx, formation(INSET * c)), Transform::Filmic => curve3(&f.curves[3], filmic(c)), Transform::FilmicLog => filmic(c),
            Transform::Khronos => {
                // Khronos PBR Neutral (Apache-2.0, KhronosGroup/ToneMapping).
                let x = c.min_element(); let c = c - if x < 0.08 { x - 6.25 * x * x } else { 0.04 }; let peak = c.max_element();
                encode(if peak < 0.76 { c } else { let p = 1.0 - 0.0576 / (peak - 0.52); (c * (p / peak)).lerp(Vec3::splat(p), 1.0 - 1.0 / (0.15 * (peak - p) + 1.0)) })
            }
        };
        c = c.clamp(Vec3::ZERO, Vec3::ONE); if self.gamma != 1.0 { c = c.map(|x| x.powf(1.0 / self.gamma)); } c
    }
    /// `fn xen_display(rgb: vec3<f32>) -> vec3<f32>`, self-contained apart from `fn xen_view_data(i: u32) -> f32`, which must read `wgsl_data`.
    /// The text is the same for every view.
    pub fn wgsl(&self) -> String { include_str!("../wgsl/view.wgsl").into() }
    pub fn wgsl_data(&self) -> Vec<f32> {
        let f = fits(); let (kind, contrast, saturation, table) = match &self.look { Look::None => (0, 1.0, 1.0, None), Look::Filmic(t) => (1, 1.0, 1.0, Some(t)), Look::Grade { contrast, saturation } => (2, *contrast, *saturation, None), Look::Punchy(t) => (3, 1.0, 1.0, Some(t)), Look::Greyscale => (4, 1.0, 1.0, None) };
        let mut o = vec![self.exposure.exp2(), 1.0 / self.gamma, kind as f32, self.transform as u32 as f32, contrast, saturation]; match table { Some(t) => o.extend(t), None => o.resize(6 + LOOK, 0.0) } o.extend(&f.curves[3]); o.extend(&f.hot);
        o.extend(f.agx.iter().flat_map(|c| c.to_array())); o
    }
}

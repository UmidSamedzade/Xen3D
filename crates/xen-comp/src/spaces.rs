//! Colour spaces by Blender's names: linear ones by a matrix from Rec.709, encoded ones by a curve over one of those.
//! The curves are the makers' published formulas; the matrices follow from published primaries (Bradford adapted).
use xen_core::{glam::{Mat3, Vec3}, Result, XenError};

/// Column major, from linear Rec.709.
fn gamut(name: &str) -> Option<Mat3> {
    let m: [f32; 9] = match name {
        "Linear Rec.709" | "scene_linear" | "Non-Color" => [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
        "ACES2065-1" => [0.43963298, 0.08977644, 0.01754117, 0.38298872, 0.81343943, 0.11154657, 0.17737833, 0.09678409, 0.87091226],
        "ACEScg" => [0.61309743, 0.07019371, 0.02061559, 0.33952317, 0.91635388, 0.10956980, 0.04737947, 0.01345236, 0.86981463],
        "Linear ARRI Wide Gamut 3" => [0.63132483, 0.03700573, 0.01749920, 0.26942587, 0.79216272, 0.15139206, 0.09924935, 0.17083147, 0.83110875],
        "Linear ARRI Wide Gamut 4" => [0.56586152, 0.08880139, 0.01787572, 0.33894845, 0.80810547, 0.11225429, 0.09519005, 0.10309305, 0.86987001],
        "Linear Adobe RGB" => [0.71512562, -0.00000000, -0.00000000, 0.28487441, 1.00000000, 0.04116197, -0.00000000, 0.00000000, 0.95883805],
        "Linear Apple Wide Gamut" => [0.60810399, 0.06231553, 0.03113261, 0.25935340, 0.80460882, 0.13375586, 0.13254261, 0.13307558, 0.83511156],
        "Linear BMD WideGamut Gen5" => [0.65491808, 0.04907226, 0.03568436, 0.26718414, 0.79108119, 0.16483535, 0.07789782, 0.15984648, 0.79948032],
        "Linear CIE-XYZ D65" => [0.41239079, 0.21263900, 0.01933082, 0.35758436, 0.71516866, 0.11919480, 0.18048080, 0.07219230, 0.95053214],
        "Linear CIE-XYZ E" => [0.43842611, 0.22281821, 0.01731805, 0.39214924, 0.70868898, 0.11046267, 0.16940464, 0.06849006, 0.87242836],
        "Linear CinemaGamut D55" => [0.55618357, 0.08258551, 0.03323768, 0.32790309, 0.75653369, 0.22792619, 0.11591336, 0.16088074, 0.73883617],
        "Linear D-Gamut" => [0.61625416, 0.05066216, 0.02934348, 0.28432843, 0.79801291, 0.16280080, 0.09941747, 0.15132489, 0.80785572],
        "Linear DCI-P3 D65" => [0.82246196, 0.03319418, 0.01708261, 0.17753807, 0.96680582, 0.07239744, 0.00000000, -0.00000000, 0.91051990],
        "Linear DaVinci WideGamut" => [0.56279152, 0.07792719, 0.06479217, 0.32223871, 0.74870790, 0.19411819, 0.11496976, 0.17336486, 0.74108964],
        "Linear FilmLight E-Gamut" => [0.55937111, 0.07622070, 0.06552671, 0.30478335, 0.78797180, 0.16454676, 0.13584555, 0.13580747, 0.76992649],
        "Linear REDWideGamutRGB" => [0.54194618, 0.07698932, 0.05887233, 0.36014816, 0.76796830, 0.27349466, 0.09790567, 0.15504232, 0.66763300],
        "Linear Rec.2020" => [0.62740391, 0.06909725, 0.01639146, 0.32928306, 0.91954035, 0.08801335, 0.04331306, 0.01136222, 0.89559525],
        "Linear S-Gamut3" => [0.56607425, 0.07713878, 0.02247549, 0.34136665, 0.79793048, 0.11139807, 0.09255912, 0.12493072, 0.86612648],
        "Linear S-Gamut3.Cine" => [0.64567900, 0.08770132, 0.03708067, 0.25772273, 0.75872398, 0.13187932, 0.09659832, 0.15357466, 0.83104003],
        "Linear V-Gamut" => [0.58519613, 0.07858856, 0.02279424, 0.32264165, 0.81962710, 0.11421704, 0.09216224, 0.10178428, 0.86298877],
        "Linear Venice S-Gamut3" => [0.54123992, 0.08000911, 0.02656791, 0.37838677, 0.78701329, 0.10797689, 0.08037336, 0.13297753, 0.86545521],
        "Linear Venice S-Gamut3.Cine" => [0.61631030, 0.08989854, 0.04043228, 0.30270988, 0.74935382, 0.12929542, 0.08097985, 0.16074756, 0.83027232],
        _ => return None,
    };
    Some(Mat3::from_cols_array(&m))
}
#[derive(Clone, Copy, Debug, PartialEq)]
enum Curve { None, Srgb, /// Exponent, and whether negative numbers stay as they are (else 0).
    Gamma(f32, bool), Pq, Hlg, LogC3, LogC4, SLog3, VLog, DaVinci, Bmd, Log3G10, Canon2, Canon3, Apple, DLog, AcesCc, AcesCct }
const REC2020: Vec3 = Vec3::new(0.2627, 0.678, 0.0593);
impl Curve {
    fn encode(self, c: Vec3) -> Vec3 {
        if self == Self::Hlg { // for a screen of 1000 nits, white at 100
            let d = c * 0.1; let y = d.dot(REC2020).abs(); let s = if y > 0.0 { d * y.powf(-1.0 / 6.0) } else { Vec3::ZERO }; return s.map(|x| { let e = x.abs(); (if e <= 1.0 / 12.0 { (3.0 * e).sqrt() } else { 0.178_832_77 * (12.0 * e - 0.284_668_92).ln() + 0.559_910_7 }).copysign(x) });
        }
        c.map(|x| self.enc(x))
    }
    fn decode(self, c: Vec3) -> Vec3 {
        if self == Self::Hlg { let s = c.map(|v| { let a = v.abs(); (if a <= 0.5 { a * a / 3.0 } else { (((a - 0.559_910_7) / 0.178_832_77).exp() + 0.284_668_92) / 12.0 }).copysign(v) }); let y = s.dot(REC2020).abs(); return if y > 0.0 { s * y.powf(0.2) * 10.0 } else { Vec3::ZERO }; }
        c.map(|x| self.dec(x))
    }
    fn enc(self, x: f32) -> f32 {
        match self {
            Self::None | Self::Hlg => x, Self::Srgb => if x <= 0.003_039_934_6 { x * 12.923_21 } else { 1.055 * x.powf(1.0 / 2.4) - 0.055 },
            Self::Gamma(g, keep) => if x > 0.0 { x.powf(1.0 / g) } else if keep { x } else { 0.0 },
            Self::Pq => { let p = (x.abs() / 100.0).powf(2610.0 / 16384.0); ((0.835_937_5 + 18.851_562 * p) / (1.0 + 18.6875 * p)).powf(78.84375).copysign(x) }
            Self::LogC3 => if x > 0.010591 { 0.247190 * (5.555556 * x + 0.052272).log10() + 0.385537 } else { 5.367655 * x + 0.092809 },
            Self::LogC4 => { let (a, b, c, s, t) = logc4(); if x >= t { ((a * x + 64.0).log2() - 6.0) / 14.0 * b + c } else { (x - t) / s } }
            Self::SLog3 => if x >= 0.01125 { (420.0 + ((x + 0.01) / 0.19).log10() * 261.5) / 1023.0 } else { (x * (171.210_3 - 95.0) / 0.01125 + 95.0) / 1023.0 },
            Self::VLog => if x < 0.01 { 5.6 * x + 0.125 } else { 0.241514 * (x + 0.00873).log10() + 0.598206 },
            Self::DaVinci => if x > 0.002_624_09 { ((x + 0.0075).log2() + 7.0) * 0.073_292_48 } else { x * 10.444_269 },
            Self::Bmd => if x < 0.005 { 8.283_606 * x + 0.092_465_75 } else { 0.086_928_76 * (x + 0.005_494_072).ln() + 0.530_013_34 },
            Self::Log3G10 => if x < -0.01 { (x + 0.01) * 15.1927 } else { 0.224282 * ((x + 0.01) * 155.975_33 + 1.0).log10() },
            Self::Canon2 => (if x < 0.0 { -0.241_360_77 * (1.0 - 87.099_375 * x).log10() } else { 0.241_360_77 * (87.099_375 * x + 1.0).log10() } + 0.092_864_12).clamp(0.0, 1.0),
            Self::Canon3 => (if x < -0.014 { -0.367_268_45 * (1.0 - 14.98325 * x).log10() + 0.127_839_01 } else if x <= 0.014 { 1.975_479_8 * x + 0.125_122_19 } else { 0.367_268_45 * (14.98325 * x + 1.0).log10() + 0.122_405_37 }).clamp(0.0, 1.0),
            Self::Apple => if x >= 0.01 { 0.085_504_79 * (x + 0.009_640_52).log2() + 0.693_369_45 } else if x >= -0.056_410_88 { 47.287_113 * (x + 0.056_410_88).powi(2) } else { 0.0 },
            Self::DLog => if x <= 0.0078 { 6.025 * x + 0.0929 } else { (x * 0.9892 + 0.0108).log10() * 0.256663 + 0.584555 },
            Self::AcesCc => { let t = 2.0f32.powi(-16); ((if x <= 0.0 { t } else if x < 2.0 * t { t + x * 0.5 } else { x }).log2() + 9.72) / 17.52 }
            Self::AcesCct => if x <= 0.0078125 { 10.540_237 * x + 0.072_905_534 } else { (x.log2() + 9.72) / 17.52 },
        }
    }
    fn dec(self, y: f32) -> f32 {
        match self {
            Self::None | Self::Hlg => y, Self::Srgb => if y <= 0.039_285_71 { y / 12.923_21 } else { ((y + 0.055) / 1.055).powf(2.4) },
            Self::Gamma(g, keep) => if y > 0.0 { y.powf(g) } else if keep { y } else { 0.0 },
            Self::Pq => { let p = y.abs().powf(1.0 / 78.84375); (100.0 * ((p - 0.835_937_5).max(0.0) / (18.851_562 - 18.6875 * p)).powf(16384.0 / 2610.0)).copysign(y) }
            Self::LogC3 => if y > 5.367655 * 0.010591 + 0.092809 { (10f32.powf((y - 0.385537) / 0.247190) - 0.052272) / 5.555556 } else { (y - 0.092809) / 5.367655 },
            Self::LogC4 => { let (a, b, c, s, t) = logc4(); if y >= 0.0 { ((14.0 * (y - c) / b + 6.0).exp2() - 64.0) / a } else { y * s + t } }
            Self::SLog3 => if y >= 171.210_3 / 1023.0 { 10f32.powf((y * 1023.0 - 420.0) / 261.5) * 0.19 - 0.01 } else { (y * 1023.0 - 95.0) * 0.01125 / (171.210_3 - 95.0) },
            Self::VLog => if y < 0.181 { (y - 0.125) / 5.6 } else { 10f32.powf((y - 0.598206) / 0.241514) - 0.00873 },
            Self::DaVinci => if y > 0.027_406_68 { (y / 0.073_292_48 - 7.0).exp2() - 0.0075 } else { y / 10.444_269 },
            Self::Bmd => if y < 8.283_606 * 0.005 + 0.092_465_75 { (y - 0.092_465_75) / 8.283_606 } else { ((y - 0.530_013_34) / 0.086_928_76).exp() - 0.005_494_072 },
            Self::Log3G10 => if y < 0.0 { y / 15.1927 - 0.01 } else { (10f32.powf(y / 0.224282) - 1.0) / 155.975_33 - 0.01 },
            Self::Canon2 => { let v = (y.clamp(0.0, 1.0) - 0.092_864_12) / 0.241_360_77; (if v < 0.0 { 1.0 - 10f32.powf(-v) } else { 10f32.powf(v) - 1.0 }) / 87.099_375 }
            Self::Canon3 => { let y = y.clamp(0.0, 1.0); if y < 0.097_465_47 { (1.0 - 10f32.powf((0.127_839_01 - y) / 0.367_268_45)) / 14.98325 } else if y <= 0.152_778_91 { (y - 0.125_122_19) / 1.975_479_8 } else { (10f32.powf((y - 0.122_405_37) / 0.367_268_45) - 1.0) / 14.98325 } }
            Self::Apple => if y >= 47.287_113 * 0.066_410_88f32.powi(2) { ((y - 0.693_369_45) / 0.085_504_79).exp2() - 0.009_640_52 } else if y >= 0.0 { (y / 47.287_113).sqrt() - 0.056_410_88 } else { -0.056_410_88 },
            Self::DLog => if y <= 0.14 { (y - 0.0929) / 6.025 } else { (10f32.powf(3.89616 * y - 2.27752) - 0.0108) / 0.9892 },
            Self::AcesCc => { let e = (y * 17.52 - 9.72).exp2(); if y <= (9.72 - 15.0) / 17.52 { (e - 2.0f32.powi(-16)) * 2.0 } else { e.min(65504.0) } }
            Self::AcesCct => if y > 0.155_251_14 { (y * 17.52 - 9.72).exp2().min(65504.0) } else { (y - 0.072_905_534) / 10.540_237 },
        }
    }
}
fn logc4() -> (f32, f32, f32, f32, f32) { let (a, b, c) = ((262_144.0f32 - 16.0) / 117.45, 928.0f32 / 1023.0, 95.0f32 / 1023.0); (a, b, c, 7.0 * std::f32::consts::LN_2 * (7.0 - 14.0 * c / b).exp2() / (a * b), ((14.0 * (-c / b) + 6.0).exp2() - 64.0) / a) }
fn space(name: &str) -> Result<(Mat3, Curve)> {
    use Curve::*; if let Some(m) = gamut(name) { return Ok((m, None)); } let g709 = "Linear Rec.709"; let p3 = "Linear DCI-P3 D65";
    let (g, c) = match name {
        "sRGB" => (g709, Srgb), "Display P3" | "sRGB Encoded P3-D65" => (p3, Srgb), "sRGB Encoded AP1" => ("ACEScg", Srgb), "Gamma 2.2 Encoded AP1" => ("ACEScg", Gamma(2.2, true)), "Gamma 1.8 Encoded Rec.709" => (g709, Gamma(1.8, true)), "Gamma 2.2 Encoded Rec.709" => (g709, Gamma(2.2, true)),
        "Gamma 2.4 Encoded Rec.709" => (g709, Gamma(2.4, true)), "Gamma 2.2 Encoded AdobeRGB" => ("Linear Adobe RGB", Gamma(563.0 / 256.0, true)), "Rec.1886" => (g709, Gamma(2.4, false)), "Rec.2020" => ("Linear Rec.2020", Gamma(2.4, false)), "Rec.2100-PQ" => ("Linear Rec.2020", Pq), "Rec.2100-HLG" => ("Linear Rec.2020", Hlg),
        "ARRI LogC3 (EI800)" => ("Linear ARRI Wide Gamut 3", LogC3), "ARRI LogC4" => ("Linear ARRI Wide Gamut 4", LogC4), "V-Log V-Gamut" => ("Linear V-Gamut", VLog), "DaVinci Intermediate WideGamut" => ("Linear DaVinci WideGamut", DaVinci), "BMDFilm WideGamut Gen5" => ("Linear BMD WideGamut Gen5", Bmd),
        "Log3G10 REDWideGamutRGB" => ("Linear REDWideGamutRGB", Log3G10), "CanonLog2 CinemaGamut D55" => ("Linear CinemaGamut D55", Canon2), "CanonLog3 CinemaGamut D55" => ("Linear CinemaGamut D55", Canon3), "D-Log D-Gamut" => ("Linear D-Gamut", DLog), "Apple Log" => ("Linear Rec.2020", Apple), "Apple Log 2" => ("Linear Apple Wide Gamut", Apple),
        "ACEScc" => ("ACEScg", AcesCc), "ACEScct" => ("ACEScg", AcesCct), "S-Log3 S-Gamut3" => ("Linear S-Gamut3", SLog3), "S-Log3 S-Gamut3.Cine" => ("Linear S-Gamut3.Cine", SLog3), "S-Log3 Venice S-Gamut3" => ("Linear Venice S-Gamut3", SLog3), "S-Log3 Venice S-Gamut3.Cine" => ("Linear Venice S-Gamut3.Cine", SLog3),
        n => return Err(XenError::unsupported(format!("the colour space '{n}'"))),
    };
    Ok((gamut(g).unwrap_or_default(), c))
}
/// A conversion between two spaces.
pub enum Convert { None, Maths { from: Mat3, decode: CurveKind, to: Mat3, encode: CurveKind }, View(Mat3, CurveKind, Box<xen_shade::color::View>), AgxLog(Mat3, CurveKind) }
pub struct CurveKind(Curve);
impl Convert {
    pub fn new(from: &str, to: &str) -> Result<Self> {
        if from == to || from == "Non-Color" || to == "Non-Color" { return Ok(Self::None); } let (m, d) = space(from)?; let m = m.inverse();
        if let Some(v) = match to { "AgX Base sRGB" => Some("AgX"), "Filmic sRGB" => Some("Filmic"), "Filmic Log" => Some("Filmic Log"), "Khronos PBR Neutral sRGB" => Some("Khronos PBR Neutral"), _ => None } { return Ok(Self::View(m, CurveKind(d), Box::new(xen_shade::color::View::new(v, "None", 0.0, 1.0)?))); }
        if to == "AgX Log" { return Ok(Self::AgxLog(m, CurveKind(d))); }
        let (t, e) = space(to)?; Ok(Self::Maths { from: m, decode: CurveKind(d), to: t, encode: CurveKind(e) })
    }
    pub fn apply(&self, c: Vec3) -> Vec3 {
        match self { Self::None => c, Self::Maths { from, decode, to, encode } => encode.0.encode(*to * (*from * decode.0.decode(c))), Self::View(m, d, v) => v.apply(*m * d.0.decode(c)), Self::AgxLog(m, d) => xen_shade::color::agx_log(*m * d.0.decode(c)) }
    }
}

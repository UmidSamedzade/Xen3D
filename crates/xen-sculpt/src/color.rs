//! Blend modes of paint, on straight (not premultiplied) colours. The formulas are those of the PDF and W3C compositing specifications.
use xen_core::*;
macro_rules! blends { ($($n:ident = $s:literal),* $(,)?) => {
    #[derive(Clone, Copy, Debug, PartialEq, Eq, Default)] pub enum Blend { #[default] $($n),* }
    impl Blend { pub fn parse(s: &str) -> Result<Self> { match s { $($s => Ok(Self::$n),)* _ => Err(XenError::invalid(format!("unknown blend mode \"{s}\""))) } } }
} }
blends! { Mix = "MIX", Darken = "DARKEN", Mul = "MUL", ColorBurn = "COLORBURN", LinearBurn = "LINEARBURN", Lighten = "LIGHTEN", Screen = "SCREEN", ColorDodge = "COLORDODGE", Add = "ADD", Overlay = "OVERLAY", SoftLight = "SOFTLIGHT", HardLight = "HARDLIGHT", VividLight = "VIVIDLIGHT",
    LinearLight = "LINEARLIGHT", PinLight = "PINLIGHT", Difference = "DIFFERENCE", Exclusion = "EXCLUSION", Sub = "SUB", Hue = "HUE", Saturation = "SATURATION", Color = "COLOR", Luminosity = "LUMINOSITY", EraseAlpha = "ERASE_ALPHA", AddAlpha = "ADD_ALPHA" }

pub fn to_hsv(c: [f32; 3]) -> [f32; 3] { let [r, g, b] = c; let (hi, lo) = (r.max(g).max(b), r.min(g).min(b)); let d = hi - lo; if d <= 0.0 { return [0.0, 0.0, hi]; } let h = if hi == r { (g - b) / d } else if hi == g { 2.0 + (b - r) / d } else { 4.0 + (r - g) / d } / 6.0; [h.rem_euclid(1.0), if hi != 0.0 { d / hi } else { 0.0 }, hi] }
pub fn to_rgb(c: [f32; 3]) -> [f32; 3] { let [h, s, v] = c; let f = |k: f32| ((h * 6.0 + k).rem_euclid(6.0) - 3.0).abs() - 1.0; [f(0.0), f(4.0), f(2.0)].map(|x| ((x.clamp(0.0, 1.0) - 1.0) * s + 1.0) * v) }
/// `f` of `src` over `dst`; alpha is kept but by the two modes that are about it.
pub fn mix(mode: Blend, dst: [f32; 4], src: [f32; 3], f: f32) -> [f32; 4] {
    if f <= 0.0 { return dst; } let [r, g, b, a] = dst; match mode { Blend::EraseAlpha => return [r, g, b, (a - f).max(0.0)], Blend::AddAlpha => return [r, g, b, (a + f).min(1.0)], Blend::Mix => { let l = |x: f32, y: f32| x + (y - x) * f; return [l(r, src[0]), l(g, src[1]), l(b, src[2]), a + (1.0 - a) * f]; } _ => {} }
    let d = [r, g, b]; let each = |g: &dyn Fn(f32, f32) -> f32| [0, 1, 2].map(|i| g(d[i], src[i])); let burn = |d: f32, s: f32| if s <= 0.0 { if d >= 1.0 { 1.0 } else { 0.0 } } else { (1.0 - (1.0 - d) / s).max(0.0) }; let dodge = |d: f32, s: f32| if s >= 1.0 { if d <= 0.0 { 0.0 } else { 1.0 } } else { (d / (1.0 - s)).min(1.0) };
    let hard = |d: f32, s: f32| if s <= 0.5 { 2.0 * d * s } else { 1.0 - 2.0 * (1.0 - d) * (1.0 - s) }; let (hd, hs) = (to_hsv(d), to_hsv(src));
    let o = match mode {
        Blend::Darken => each(&f32::min), Blend::Lighten => each(&f32::max), Blend::Mul => each(&|d, s| d * s), Blend::Screen => each(&|d, s| 1.0 - (1.0 - d) * (1.0 - s)), Blend::Add => each(&|d, s| d + s), Blend::Sub => each(&|d, s| (d - s).max(0.0)),
        Blend::ColorBurn => each(&burn), Blend::LinearBurn => each(&|d, s| (d + s - 1.0).max(0.0)), Blend::ColorDodge => each(&dodge), Blend::Overlay => each(&|d, s| hard(s, d)), Blend::HardLight => each(&hard),
        Blend::SoftLight => each(&|d, s| if s <= 0.5 { d - (1.0 - 2.0 * s) * d * (1.0 - d) } else { let g = if d <= 0.25 { ((16.0 * d - 12.0) * d + 4.0) * d } else { d.max(0.0).sqrt() }; d + (2.0 * s - 1.0) * (g - d) }),
        Blend::VividLight => each(&|d, s| if s <= 0.5 { burn(d, 2.0 * s) } else { dodge(d, 2.0 * s - 1.0) }), Blend::LinearLight => each(&|d, s| (d + 2.0 * s - 1.0).clamp(0.0, 1.0)), Blend::PinLight => each(&|d, s| if s <= 0.5 { d.min(2.0 * s) } else { d.max(2.0 * s - 1.0) }),
        Blend::Difference => each(&|d, s| (d - s).abs()), Blend::Exclusion => each(&|d, s| d + s - 2.0 * d * s),
        Blend::Hue => if hs[1] == 0.0 { d } else { to_rgb([hs[0], hd[1], hd[2]]) }, Blend::Saturation => if hd[1] == 0.0 { d } else { to_rgb([hd[0], hs[1], hd[2]]) }, Blend::Color => if hs[1] == 0.0 { d } else { to_rgb([hs[0], hs[1], hd[2]]) }, Blend::Luminosity => to_rgb([hd[0], hd[1], hs[2]]),
        Blend::Mix | Blend::EraseAlpha | Blend::AddAlpha => src,
    };
    [d[0] + (o[0] - d[0]) * f, d[1] + (o[1] - d[1]) * f, d[2] + (o[2] - d[2]) * f, a]
}
#[cfg(test)]
mod tests { use super::*; #[test] fn hsv_there_and_back() { for c in [[0.2, 0.5, 0.9], [0.9, 0.1, 0.3], [0.4, 0.8, 0.1], [0.3; 3]] { let d = to_rgb(to_hsv(c)); assert!(c.iter().zip(d).all(|(a, b)| (a - b).abs() < 1e-6), "{c:?} {d:?}"); } assert_eq!(mix(Blend::Mul, [0.5, 0.5, 0.5, 1.0], [0.5, 1.0, 0.0], 1.0), [0.25, 0.5, 0.0, 1.0]); } }

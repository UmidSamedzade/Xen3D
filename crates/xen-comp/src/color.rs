//! Nodes that work on one pixel at a time.
use crate::{eval::*, image::*, shade::*, spaces::Convert};
use rayon::prelude::*;
use xen_core::{glam::{Mat3, Vec3}, value::{CurveMap, CurvePoint}, Result};
use xen_shade::{color::View, ramp::Curve};

fn rgb(f: impl Fn(usize) -> f32, a: f32) -> P { [f(0), f(1), f(2), a] }
fn one(v: f32) -> P { [v, v, v, 1.0] }
/// Luma, and the differences scaled: matrices to it and back, offsets.
type Ycc = ([[f32; 3]; 3], [[f32; 3]; 3], [f32; 3]);
const YCC: [Ycc; 3] = [
    ([[0.257, 0.504, 0.098], [-0.148, -0.291, 0.439], [0.439, -0.368, -0.071]], [[1.164, 0.0, 1.596], [1.164, -0.392, -0.813], [1.164, 2.017, 0.0]], [16.0, 128.0, 128.0]),
    ([[0.183, 0.614, 0.062], [-0.101, -0.338, 0.439], [0.439, -0.399, -0.040]], [[1.164, 0.0, 1.793], [1.164, -0.213, -0.534], [1.164, 2.115, 0.0]], [16.0, 128.0, 128.0]),
    ([[0.299, 0.587, 0.114], [-0.16874, -0.33126, 0.5], [0.5, -0.41869, -0.08131]], [[1.0, 0.0, 1.402], [1.0, -0.34414, -0.71414], [1.0, 1.772, 0.0]], [0.0, 128.0, 128.0]),
];
fn mul(m: &[[f32; 3]; 3], c: [f32; 3]) -> [f32; 3] { m.map(|r| r[0] * c[0] + r[1] * c[1] + r[2] * c[2]) }
pub fn to_ycc(c: P, m: usize) -> [f32; 3] { let (a, _, o) = &YCC[m]; let v = mul(a, [c[0] * 255.0, c[1] * 255.0, c[2] * 255.0]); std::array::from_fn(|i| (v[i] + o[i]) / 255.0) }
pub fn from_ycc(c: [f32; 3], m: usize) -> [f32; 3] { let (_, b, o) = &YCC[m]; mul(b, std::array::from_fn(|i| c[i] * 255.0 - o[i])).map(|x| x / 255.0) }
pub fn to_yuv(c: P) -> [f32; 3] { mul(&[[0.2126, 0.7152, 0.0722], [-0.09991, -0.33609, 0.436], [0.615, -0.55861, -0.05639]], [c[0], c[1], c[2]]) }
fn from_yuv(c: [f32; 3]) -> [f32; 3] { mul(&[[1.0, 0.0, 1.28033], [1.0, -0.21482, -0.38059], [1.0, 2.12798, 0.0]], c) }
fn to_hsl(c: P) -> [f32; 3] { let (m, n) = (c[0].max(c[1]).max(c[2]), c[0].min(c[1]).min(c[2])); let l = ((m + n) * 0.5).min(1.0); let d = m - n; if d == 0.0 { return [0.0, 0.0, l]; } [rgb_to_hsv(c)[0], if l > 0.5 { d / (2.0 - m - n) } else { d / (m + n) }, l] }
fn from_hsl(h: [f32; 3]) -> [f32; 3] { let c = (1.0 - (2.0 * h[2] - 1.0).abs()) * h[1]; [5.0, 3.0, 1.0].map(|n: f32| { let q = (n + h[0] * 6.0).rem_euclid(6.0); (0.5 - q.min(4.0 - q).clamp(0.0, 1.0)) * c + h[2] }) }

/// Robertson's lines of equal correlated temperature (Wyszecki & Stiles, Color Science, table 1(3.11)): reciprocal megakelvins, u, v, slope.
const ROBERTSON: [[f32; 4]; 31] = [[0.0, 0.18006, 0.26352, -0.24341], [10.0, 0.18066, 0.26589, -0.25479], [20.0, 0.18133, 0.26846, -0.26876], [30.0, 0.18208, 0.27119, -0.28539], [40.0, 0.18293, 0.27407, -0.30470], [50.0, 0.18388, 0.27709, -0.32675], [60.0, 0.18494, 0.28021, -0.35156], [70.0, 0.18611, 0.28342, -0.37915], [80.0, 0.18740, 0.28668, -0.40955], [90.0, 0.18880, 0.28997, -0.44278], [100.0, 0.19032, 0.29326, -0.47888],
    [125.0, 0.19462, 0.30141, -0.58204], [150.0, 0.19962, 0.30921, -0.70471], [175.0, 0.20525, 0.31647, -0.84901], [200.0, 0.21142, 0.32312, -1.0182], [225.0, 0.21807, 0.32909, -1.2168], [250.0, 0.22511, 0.33439, -1.4512], [275.0, 0.23247, 0.33904, -1.7298], [300.0, 0.24010, 0.34308, -2.0637], [325.0, 0.24792, 0.34655, -2.4681], [350.0, 0.25591, 0.34951, -2.9641],
    [375.0, 0.26400, 0.35200, -3.5814], [400.0, 0.27218, 0.35407, -4.3633], [425.0, 0.28039, 0.35577, -5.3762], [450.0, 0.28863, 0.35714, -6.7262], [475.0, 0.29685, 0.35823, -8.5955], [500.0, 0.30505, 0.35907, -11.324], [525.0, 0.31320, 0.35968, -15.628], [550.0, 0.32129, 0.36011, -23.325], [575.0, 0.32931, 0.36038, -40.770], [600.0, 0.33724, 0.36051, -116.45]];
/// XYZ, Y = 1, of a white of this temperature, moved along its line by the tint (a 3000th each).
pub fn white(kelvin: f32, tint: f32) -> Vec3 {
    let r = 1e6 / kelvin.max(1.0); let i = (1..31).find(|i| r < ROBERTSON[*i][0]).unwrap_or(30); let (a, b) = (ROBERTSON[i - 1], ROBERTSON[i]); let f = (b[0] - r) / (b[0] - a[0]); let m = |k: usize| a[k] * f + b[k] * (1.0 - f);
    let d = |s: f32| { let l = 1.0f32.hypot(s); [1.0 / l, s / l] }; let (p, q) = (d(a[3]), d(b[3])); let (x, y) = (p[0] * f + q[0] * (1.0 - f), p[1] * f + q[1] * (1.0 - f)); let l = x.hypot(y); let (u, v) = (m(1) - x / l * tint / 3000.0, m(2) - y / l * tint / 3000.0);
    let k = u - 4.0 * v + 2.0; let (x, y) = (1.5 * u / k, v / k); Vec3::new(x / y, 1.0, (1.0 - x - y) / y)
}
pub const TO_XYZ: Mat3 = Mat3::from_cols_array(&[0.412_390_8, 0.212_639, 0.019_330_82, 0.357_584_33, 0.715_168_7, 0.119_194_78, 0.180_480_8, 0.072_192_32, 0.950_532_14]);
fn adapt(from: Vec3, to: Vec3) -> Mat3 { let b = Mat3::from_cols_array(&[0.8951, -0.7502, 0.0389, 0.2664, 1.7135, -0.0685, -0.1614, 0.0367, 1.0296]); TO_XYZ.inverse() * b.inverse() * Mat3::from_diagonal((b * to) / (b * from)) * b * TO_XYZ }
fn hue_curves() -> CurveMap { CurveMap { curves: vec![(0..8).map(|i| CurvePoint { x: i as f32 / 8.0, y: 0.5, handle: "AUTO".into() }).collect(); 3], ..Default::default() } }
/// One pixel over another; `kind` 0 plain, 1 disjoint, 2 conjoint coverage.
pub fn over(b: P, f: P, t: f32, kind: u8) -> P {
    let (fa, ba) = (f[3], b[3]); let k = match kind { 1 => if fa + ba <= 1.0 || ba == 0.0 { 1.0 } else { (1.0 - fa) / ba }, 2 => if fa >= ba { 0.0 } else { 1.0 - fa / ba }, _ => 1.0 - fa }; std::array::from_fn(|i| b[i] * (1.0 - t) + (f[i] + b[i] * k) * t)
}

impl<'a> Ev<'a> {
    pub fn color(&mut self, at: At<'a>) -> Result<Option<Vec<Value>>> {
        use Ty::*; let n = at.node; let kind = n.idname.strip_prefix("CompositorNode").unwrap_or(&n.idname);
        macro_rules! get { ($($k:literal),*) => { ($(self.get(at, $k)?),*) } }
        let single = |v: Value| Ok(Some(vec![v]));
        match kind {
            "AlphaOver" => { let (b, f, t, m, s) = get!("Background", "Foreground", "Fac", "Type", "Straight Alpha"); let k = match m.text.as_deref() { Some("Disjoint Over") => 1, Some("Conjoint Over") => 2, _ => 0 }; single(Self::pix(Color, [&b, &f, &t, &s], |[b, f, t, s]| over(b, if s[0] != 0.0 { rgb(|i| f[i] * f[3], f[3]) } else { f }, t[0], k))) }
            "BrightContrast" => { let (c, b, k) = get!("Image", "Bright", "Contrast"); single(Self::pix(Color, [&c, &b, &k], |[c, b, k]| { let (b, d) = (b[0] / 100.0, k[0] / 200.0); let (m, a) = if d > 0.0 { let m = 1.0 / (1.0 - 2.0 * d).max(f32::EPSILON); (m, m * (b - d)) } else { let m = (1.0 + 2.0 * d).max(0.0); (m, m * b - d) }; rgb(|i| c[i] * m + a, c[3]) })) }
            "ColorBalance" => self.balance(at).map(|v| Some(vec![v])),
            "ColorCorrection" => self.correction(at).map(|v| Some(vec![v])),
            "SeparateColor" => {
                let c = self.input(at, 0)?; let ycc = match n.props.str("ycc_mode") { "ITUBT601" => 0, "JFIF" => 2, _ => 1 }; let m = n.props.str("mode").to_string();
                let s = c.map(Color, |c| { let v = match m.as_str() { "HSV" => rgb_to_hsv(c), "HSL" => to_hsl(c), "YCC" => to_ycc(c, ycc), "YUV" => to_yuv(c), _ => [c[0], c[1], c[2]] }; [v[0], v[1], v[2], c[3]] }); Ok(Some((0..4).map(|k| if at.wants(k) { s.map(Float, |p| one(p[k])) } else { zero(Float) }).collect()))
            }
            "CombineColor" => {
                let v = [self.input(at, 0)?, self.input(at, 1)?, self.input(at, 2)?, self.input(at, 3)?]; let ycc = match n.props.str("ycc_mode") { "ITUBT601" => 0, "JFIF" => 2, _ => 1 }; let m = n.props.str("mode").to_string();
                single(Self::pix(Color, [&v[0], &v[1], &v[2], &v[3]], |[a, b, c, d]| { let v = [a[0], b[0], c[0]]; let r = match m.as_str() { "HSV" => hsv_to_rgb(v), "HSL" => from_hsl(v), "YCC" => from_ycc(v, ycc), "YUV" => from_yuv(v), _ => v }; [r[0], r[1], r[2], d[0]] }))
            }
            "ConvertColorSpace" => { let c = self.input(at, 0)?; let f = Convert::new(n.props.str("from_color_space"), n.props.str("to_color_space"))?; single(c.map(Color, |c| { let v = f.apply(Vec3::new(c[0], c[1], c[2])); [v.x, v.y, v.z, c[3]] })) }
            "ConvertToDisplay" => {
                let (c, inv) = get!("Image", "Invert"); let name = |k: &str, d: &str| { let s = n.props.str(k); if s.is_empty() { d.to_string() } else { s.to_string() } }; let view = name("view_transform", "Standard"); let look = name("look", "None");
                if view == "Standard" && look == "None" { let f = if inv.b() { Convert::new("sRGB", "Linear Rec.709")? } else { Convert::new("Linear Rec.709", "sRGB")? }; return single(c.map(Color, |c| { let v = f.apply(Vec3::new(c[0], c[1], c[2])); [v.x, v.y, v.z, c[3]] })); }
                if view == "Raw" && look == "None" { return single(c); } if inv.b() { return Err(missing(&format!("the inverse of the view transform '{view}'"))); } let f = View::new(&view, &look, 0.0, 1.0)?; single(c.map(Color, |c| { let v = f.apply(Vec3::new(c[0], c[1], c[2])); [v.x, v.y, v.z, c[3]] }))
            }
            "Exposure" => { let (c, e) = get!("Image", "Exposure"); single(Self::pix(Color, [&c, &e], |[c, e]| { let k = e[0].exp2(); rgb(|i| c[i] * k, c[3]) })) }
            "HueSat" => { let (c, h, s, v, f) = get!("Image", "Hue", "Saturation", "Value", "Fac"); single(Self::pix(Color, [&c, &h, &s, &v, &f], |[c, h, s, v, f]| { let q = rgb_to_hsv(c); let o = hsv_to_rgb([(q[0] + h[0] + 0.5).rem_euclid(1.0), q[1] * s[0], q[2] * v[0]]); rgb(|i| c[i] * (1.0 - f[0]) + o[i].max(0.0) * f[0], c[3]) })) }
            "Invert" => { let (c, f, r, a) = get!("Color", "Fac", "Invert Color", "Invert Alpha"); single(Self::pix(Color, [&c, &f, &r, &a], |[c, f, r, a]| { let g = |v: f32, on: f32| if on != 0.0 { v * (1.0 - f[0]) + (1.0 - v) * f[0] } else { v }; [g(c[0], r[0]), g(c[1], r[0]), g(c[2], r[0]), g(c[3], a[0])] })) }
            "RGBToBW" => single(self.input(at, 0)?.map(Float, |c| one(luma(c)))),
            "Posterize" => { let (c, s) = get!("Image", "Steps"); single(Self::pix(Color, [&c, &s], |[c, s]| { let s = s[0].clamp(2.0, 1024.0); rgb(|i| (c[i] * s).floor() / s, c[3]) })) }
            "PremulKey" => { let (c, t) = get!("Image", "Type"); let back = t.text.as_deref() == Some("To Straight"); single(c.map(Color, |c| if !back { rgb(|i| c[i] * c[3], c[3]) } else if c[3] == 0.0 || c[3] == 1.0 { c } else { rgb(|i| c[i] / c[3], c[3]) })) }
            "SetAlpha" => { let (c, a, t) = get!("Image", "Alpha", "Type"); let whole = t.text.as_deref() != Some("Replace Alpha"); single(Self::pix(Color, [&c, &a], |[c, a]| if whole { c.map(|x| x * a[0]) } else { [c[0], c[1], c[2], a[0]] })) }
            "Normalize" => { let v = self.input(at, 0)?; if v.is_single() { return single(v); } let (a, b) = v.px.par_iter().map(|p| if p[0].abs() < 1e4 { (p[0], p[0]) } else { (f32::MAX, f32::MIN) }).reduce(|| (f32::MAX, f32::MIN), |x, y| (x.0.min(y.0), x.1.max(y.1))); let k = if b > a { 1.0 / (b - a) } else { 0.0 }; single(v.map(Float, |p| one(((p[0] - a) * k).clamp(0.0, 1.0)))) }
            "Split" => {
                let (p, r, a, b) = (self.get(at, "Position")?.first(), self.get(at, "Rotation")?.f(), self.get(at, "Image")?, self.get(at, "Image_001")?); let Some(d) = Self::domain(&[&a, &b]).or(Some(self.region())) else { return Ok(None) }; let (s, c) = r.sin_cos(); let (px, py) = (p[0] * d.w as f32, p[1] * d.h as f32);
                single(Self::pix_on(Some(d), Color, [&a, &b], |x, y, [a, b]| if c * (y as f32 - py) - s * (x as f32 - px) >= -1e-5 * d.w as f32 { a } else { b }))
            }
            "Zcombine" => {
                let (a, za, b, zb, use_a, aa) = get!("A", "Depth A", "B", "Depth B", "Use Alpha", "Anti-Alias"); let use_a = use_a.b(); let d = Self::domain(&[&a, &za, &b, &zb]);
                let near = Self::pix_on(d, Float, [&za, &zb], |_, _, [a, b]| one((a[0] < b[0]) as u8 as f32)); let z = if at.wants(1) { Self::pix_on(d, Float, [&za, &zb], |_, _, [a, b]| one(a[0].min(b[0]))) } else { zero(Float) }; let near = if aa.b() { crate::smaa::smooth(&near) } else { near };
                let c = Self::pix_on(d, Color, [&a, &b, &near], |_, _, [a, b, k]| { let mix = |a: P, b: P, t: f32| -> P { std::array::from_fn(|i| a[i] * (1.0 - t) + b[i] * t) }; if use_a { let (mut x, mut y) = (mix(b, a, a[3]), mix(a, b, b[3])); x[3] = a[3].max(b[3]); y[3] = x[3]; mix(y, x, k[0]) } else { mix(b, a, k[0]) } }); Ok(Some(vec![c, z]))
            }
            "CurveRGB" => { let (c, f, lo, hi) = get!("Image", "Fac", "Black Level", "White Level"); let t = rgb_curves(&curves(n, "mapping", || line(4, 0.0))); single(Self::pix(Color, [&c, &f, &lo, &hi], |[c, f, lo, hi]| rgb(|i| { let v = (c[i] - lo[i]) / (hi[i] - lo[i]).max(1e-5); c[i] * (1.0 - f[0]) + t[i].at(t[3].at(v)) * f[0] }, c[3]))) }
            "HueCorrect" => {
                let (c, f) = get!("Image", "Fac"); let m = curves(n, "mapping", hue_curves); let t: std::vec::Vec<Curve> = (0..3).map(|i| wrapped(m.curves.get(i).map_or(&[], |c| c))).collect();
                single(Self::pix(Color, [&c, &f], |[c, f]| { let h = rgb_to_hsv(c); let g = |i: usize| t[i].at(h[0]); let o = hsv_to_rgb([(h[0] + g(0) - 0.5).rem_euclid(1.0), (h[1] * g(1) * 2.0).clamp(0.0, 1.0), h[2] * g(2) * 2.0]); rgb(|i| c[i] * (1.0 - f[0]) + o[i] * f[0], c[3]) }))
            }
            "Levels" => {
                let (c, k) = get!("Image", "Channel"); let w = match k.text.as_deref() { Some("Red") => [1.0, 0.0, 0.0], Some("Green") => [0.0, 1.0, 0.0], Some("Blue") => [0.0, 0.0, 1.0], _ => [0.2126, 0.7152, 0.0722] }; let len = c.px.len().max(1) as f64;
                // As Blender: of each channel first, weighted afterwards.
                let s = c.px.par_chunks(4096).map(|r| { let mut s = [[0.0f64, 0.0, f64::MAX, f64::MIN]; 3]; for p in r { for i in 0..3 { let v = p[i] as f64; s[i][0] += v; s[i][1] += v * v; s[i][2] = s[i][2].min(v); s[i][3] = s[i][3].max(v); } } s }).reduce(|| [[0.0, 0.0, f64::MAX, f64::MIN]; 3], |a, b| std::array::from_fn(|i| [a[i][0] + b[i][0], a[i][1] + b[i][1], a[i][2].min(b[i][2]), a[i][3].max(b[i][3])]));
                let sum = |f: &dyn Fn([f64; 4]) -> f64| Value::float((0..3).map(|i| if w[i] == 0.0 { 0.0 } else { w[i] * f(s[i]) }).sum::<f64>() as f32); Ok(Some(vec![sum(&|s| s[0] / len), sum(&|s| (s[1] / len - (s[0] / len).powi(2)).max(0.0).sqrt()), sum(&|s| s[2]), sum(&|s| s[3])]))
            }
            "Time" => { let (a, b) = get!("Start Frame", "End Frame"); let (a, b) = (a.f(), b.f()); let t = if a == b { 0.0 } else { ((self.env.frame - a) / (b - a)).clamp(0.0, 1.0) }; let m = curves(n, "curve", || line(1, 0.0)); single(Value::float(Curve::new(m.curves.first().map_or(&[][..], |c| c), m.extend != "HORIZONTAL").at(t).clamp(0.0, 1.0))) }
            "SceneTime" => Ok(Some(vec![Value::float(self.env.frame / self.env.fps), Value::float(self.env.frame)])),
            "Tonemap" => self.tonemap(at).map(|v| Some(vec![v])),
            "IDMask" => { let (v, i, aa) = get!("ID value", "Index", "Anti-Alias"); let i = i.i(); let m = v.map(Float, |p| one((p[0].round() as i32 == i) as u8 as f32)); single(if aa.b() { crate::smaa::smooth(&m) } else { m }) }
            _ => Ok(None),
        }
    }
    fn balance(&mut self, at: At<'a>) -> Result<Value> {
        let (c, f) = (self.get(at, "Image")?, self.get(at, "Fac")?); let t = self.menu(at, "Type")?; let mix = |c: P, o: [f32; 3], f: f32| rgb(|i| c[i] * (1.0 - f) + o[i] * f, c[3]);
        if &*t == "White Point" {
            let v = [self.get(at, "Input Temperature")?, self.get(at, "Input Tint")?, self.get(at, "Output Temperature")?, self.get(at, "Output Tint")?]; let m = |a: f32, b: f32, c: f32, d: f32| adapt(white(a, b), white(c, d)); let fixed = v.iter().all(|v| v.is_single()).then(|| m(v[0].f(), v[1].f(), v[2].f(), v[3].f()));
            return Ok(Self::pix(Ty::Color, [&c, &f, &v[0], &v[1], &v[2], &v[3]], |[c, f, a, b, d, e]| mix(c, (fixed.unwrap_or_else(|| m(a[0], b[0], d[0], e[0])) * Vec3::new(c[0], c[1], c[2])).to_array(), f[0])));
        }
        let lgg = &*t != "Offset/Power/Slope (ASC-CDL)"; let k = if lgg { ["Lift", "Gamma", "Gain"] } else { ["Offset", "Power", "Slope"] }; let mut v = vec![]; for k in k { v.push(self.get(at, &format!("Base {k}"))?); v.push(self.get(at, &format!("Color {k}"))?); }
        Ok(Self::pix(Ty::Color, [&c, &f, &v[0], &v[1], &v[2], &v[3], &v[4], &v[5]], |[c, f, b0, c0, b1, c1, b2, c2]| mix(c, std::array::from_fn(|i| {
            if lgg { let (l, g, k) = (b0[0] + c0[i] - 1.0, b1[0] * c1[i], b2[0] * c2[i]); let x = (k * (c[i] * (1.0 - l) + l)).max(0.0); if g == 0.0 { 0.0 } else { x.powf(1.0 / g) } } else { (c[i] * b2[0] * c2[i] + b0[0] + c0[i]).max(0.0).powf(b1[0] * c1[i]) }
        }), f[0])))
    }
    fn correction(&mut self, at: At<'a>) -> Result<Value> {
        let (c, m) = (self.get(at, "Image")?, self.get(at, "Mask")?); let mut v = vec![]; for g in ["Master", "Shadows", "Midtones", "Highlights"] { for k in ["Saturation", "Contrast", "Gamma", "Gain", "Offset"] { v.push(self.get(at, &format!("{g} {k}"))?); } }
        let (lo, hi) = (self.get(at, "Midtones Start")?, self.get(at, "Midtones End")?); let on = [self.get(at, "Apply On Red")?.b(), self.get(at, "Apply On Green")?.b(), self.get(at, "Apply On Blue")?.b()];
        let d = Self::domain(&[&c, &m]).or_else(|| Self::domain(&v.iter().collect::<Vec<_>>())); if let Some(d) = d { for v in &mut v { *v = v.on(d); } }
        Ok(Self::pix_on(d, Ty::Color, [&c, &m, &lo, &hi], |x, y, [c, m, lo, hi]| {
            let i = d.map_or(0, |d| y * d.w + x); let l = (c[0] + c[1] + c[2]) / 3.0; let ramp = |e: f32| ((l - e) / 0.2 + 0.5).clamp(0.0, 1.0); let (s, h) = (1.0 - ramp(lo[0]), ramp(hi[0])); let w = [s, 1.0 - s - h, h];
            let k: [f32; 5] = std::array::from_fn(|j| { let p = (0..3).map(|z| v[5 + z * 5 + j].at(i)[0] * w[z]).sum::<f32>(); let a = v[j].at(i)[0]; if j == 4 { a + p } else { a * p } }); let y = luma(c); let e = 1.0 / k[2];
            rgb(|j| { if !on[j] { return c[j]; } let q = y + k[0] * (c[j] - y); let q = ((0.5 + (q - 0.5) * k[1]) * k[3] + k[4]).max(0.0).powf(e); c[j] * (1.0 - m[0]) + q.max(0.0) * m[0] }, c[3])
        }))
    }
    fn tonemap(&mut self, at: At<'a>) -> Result<Value> {
        let c = self.get(at, "Image")?; let v = |s: &mut Self, k: &str| Ok::<_, xen_core::XenError>(s.get(at, k)?.f()); if c.is_single() { return Ok(c); } let len = c.px.len() as f64;
        let l = |p: &P| (luma(*p).max(0.0) + 1e-5).ln(); let s = c.px.par_chunks(4096).map(|r| r.iter().fold(([0.0f64; 5], f32::MAX, f32::MIN), |(mut s, a, b), p| { let g = l(p); for (s, v) in s.iter_mut().zip([p[0], p[1], p[2], luma(*p), g]) { *s += v as f64; } (s, a.min(g), b.max(g)) })).reduce(|| ([0.0; 5], f32::MAX, f32::MIN), |a, b| (std::array::from_fn(|i| a.0[i] + b.0[i]), a.1.min(b.1), a.2.max(b.2))); let av = s.0.map(|x| (x / len) as f32);
        if &*self.menu(at, "Type")? == "Rh Simple" { let (key, off, g) = (v(self, "Key")?, v(self, "Balance")?, v(self, "Gamma")?); let k = key / av[4].exp(); let g = if g != 0.0 { 1.0 / g } else { 0.0 }; return Ok(c.map(Ty::Color, |c| rgb(|i| { let x = c[i] * k; (x / (x + off)).max(0.0).powf(g) }, c[3]))); }
        // Reinhard and Devlin, Dynamic Range Reduction Inspired by Photoreceptor Physiology.
        let (f, m, a, ch) = ((-v(self, "Intensity")?).exp(), v(self, "Contrast")?, v(self, "Light Adaptation")?, v(self, "Chromatic Adaptation")?); let m = if m > 0.0 { m } else { 0.3 + 0.7 * (if s.2 > s.1 { (s.2 - av[4]) / (s.2 - s.1) } else { 1.0 }).powf(1.4) };
        Ok(c.map(Ty::Color, |c| { let y = luma(c); rgb(|i| { let own = ch * c[i] + (1.0 - ch) * y; let all = ch * av[i] + (1.0 - ch) * av[3]; let q = c[i] + (f * (a * own + (1.0 - a) * all)).powf(m); if q == 0.0 { 0.0 } else { c[i] / q } }, c[3]) }))
    }
}
/// A curve over hues, whose ends join.
fn wrapped(p: &[CurvePoint]) -> Curve { let mut q: Vec<CurvePoint> = vec![]; for k in [-1.0, 0.0, 1.0] { q.extend(p.iter().map(|c| CurvePoint { x: c.x + k, ..c.clone() })); } Curve::new(&q, true) }

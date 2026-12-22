//! Colour ramps and curves turned into the tables of 256 steps Cycles looks up.
use xen_core::value::{ColorRamp, CurveMap, CurvePoint};
pub const SIZE: usize = 257;

fn hsv(c: [f32; 3]) -> [f32; 3] { crate::generated::rgb_to_hsv(c.into()).to_array() }
fn hsl(c: [f32; 3]) -> [f32; 3] { crate::generated::rgb_to_hsl(c.into()).to_array() }
/// Hue between two hues the short way, the long way, or always up (clockwise) or down.
fn hue(t: f32, a: f32, b: f32, mode: &str) -> f32 {
    let (mut a, mut b) = (a, b); let d = b - a;
    match mode { "NEAR" => if d > 0.5 { a += 1.0 } else if d < -0.5 { b += 1.0 }, "FAR" => if (0.0..=0.5).contains(&d) { a += 1.0 } else if (-0.5..0.0).contains(&d) { b += 1.0 }, "CW" => if d < 0.0 { b += 1.0 }, _ => if d > 0.0 { a += 1.0 } }
    let h = a + (b - a) * t; h - h.floor()
}

pub fn color(r: &ColorRamp, x: f32) -> [f32; 4] {
    let mut s = r.stops.clone(); s.sort_by(|a, b| a.position.total_cmp(&b.position)); let Some(last) = s.last() else { return [0.0, 0.0, 0.0, 1.0] };
    let rgb = r.color_mode == "RGB" || r.color_mode.is_empty(); let kind = if rgb { r.interpolation.as_str() } else { "LINEAR" };
    let i = s.iter().position(|p| p.position > x).unwrap_or(s.len()); let smooth = matches!(kind, "CARDINAL" | "B_SPLINE");
    if s.len() == 1 || i == 0 && !smooth { return s[0].color; }
    if i == s.len() && !smooth { return last.color; }
    if kind == "CONSTANT" { return s[i - 1].color; }
    // Left and right neighbours; past the ends the end stop repeats at 0 or 1.
    let at = |k: isize| { let k = k.clamp(0, s.len() as isize - 1) as usize; &s[k] };
    let (lo, hi) = (i as isize - 1, i as isize); let left = if i == 0 { 0.0 } else { at(lo).position }; let right = if i == s.len() { 1.0 } else { at(hi).position };
    let mut t = if right > left { (x - left) / (right - left) } else if i == s.len() { 0.0 } else { 1.0 }; let (a, b) = (at(lo).color, at(hi).color);
    if smooth {
        let (t2, t3) = (t * t, t * t * t); let q = 0.71;
        let w = if kind == "CARDINAL" { [-q * t3 + 2.0 * q * t2 - q * t, (2.0 - q) * t3 + (q - 3.0) * t2 + 1.0, (q - 2.0) * t3 + (3.0 - 2.0 * q) * t2 + q * t, q * t3 - q * t2] }
        else { [-t3 / 6.0 + 0.5 * t2 - 0.5 * t + 1.0 / 6.0, 0.5 * t3 - t2 + 2.0 / 3.0, -0.5 * t3 + 0.5 * t2 + 0.5 * t + 1.0 / 6.0, t3 / 6.0] };
        let (p, n) = (at(lo - 1).color, at(hi + 1).color); return std::array::from_fn(|k| (w[0] * p[k] + w[1] * a[k] + w[2] * b[k] + w[3] * n[k]).clamp(0.0, 1.0));
    }
    if kind == "EASE" { t = t * t * (3.0 - 2.0 * t); }
    let mix = |a: f32, b: f32| a + (b - a) * t; let alpha = mix(a[3], b[3]); if rgb { return [mix(a[0], b[0]), mix(a[1], b[1]), mix(a[2], b[2]), alpha]; }
    let l = r.color_mode == "HSL"; let f = if l { hsl } else { hsv }; let (p, q) = (f([a[0], a[1], a[2]]), f([b[0], b[1], b[2]]));
    let h = [hue(t, p[0], q[0], &r.hue_interpolation), mix(p[1], q[1]), mix(p[2], q[2])]; let c = if l { crate::generated::hsl_to_rgb(h.into()) } else { crate::generated::hsv_to_rgb(h.into()) }; [c.x, c.y, c.z, alpha]
}
/// rgba by rgba.
pub fn ramp_table(r: &ColorRamp) -> Vec<f32> { (0..SIZE).flat_map(|i| color(r, i as f32 / (SIZE - 1) as f32)).collect() }

/// One curve, sampled finely; between samples it is straight, as Blender's own table is.
pub struct Curve { table: Vec<f32>, lo: f32, hi: f32, before: f32, after: f32, extend: bool }
const STEPS: usize = 32;
impl Curve {
    pub fn new(points: &[CurvePoint], extend: bool) -> Self {
        let mut p: Vec<CurvePoint> = points.to_vec(); p.sort_by(|a, b| a.x.total_cmp(&b.x));
        if p.is_empty() { p = vec![CurvePoint { x: 0.0, y: 0.0, handle: "VECTOR".into() }, CurvePoint { x: 1.0, y: 1.0, handle: "VECTOR".into() }]; }
        let n = p.len(); let at = |i: usize| [p[i].x, p[i].y]; let sub = |a: [f32; 2], b: [f32; 2]| [a[0] - b[0], a[1] - b[1]]; let len = |a: [f32; 2]| (a[0] * a[0] + a[1] * a[1]).sqrt();
        if n == 1 { return Self { table: vec![p[0].y; 257], lo: p[0].x, hi: p[0].x, before: 0.0, after: 0.0, extend: false }; }
        let mut h: Vec<[[f32; 2]; 2]> = (0..n).map(|i| {
            let c = at(i); let a = if i > 0 { at(i - 1) } else { let q = at(1); [2.0 * c[0] - q[0], 2.0 * c[1] - q[1]] }; let b = if i + 1 < n { at(i + 1) } else { [2.0 * c[0] - a[0], 2.0 * c[1] - a[1]] };
            let (da, db) = (sub(c, a), sub(b, c)); let (la, lb) = (len(da).max(1e-12), len(db).max(1e-12));
            if p[i].handle == "VECTOR" { return [[c[0] - da[0] / 3.0, c[1] - da[1] / 3.0], [c[0] + db[0] / 3.0, c[1] + db[1] / 3.0]]; }
            let t = [db[0] / lb + da[0] / la, db[1] / lb + da[1] / la]; let l = len(t) * 2.5614; if l == 0.0 { return [c, c]; }
            let mut o = [[c[0] - t[0] * la / l, c[1] - t[1] * la / l], [c[0] + t[0] * lb / l, c[1] + t[1] * lb / l]];
            if p[i].handle == "AUTO_CLAMPED" {
                let (u, v) = (a[1] - c[1], b[1] - c[1]);
                if u <= 0.0 && v <= 0.0 || u >= 0.0 && v >= 0.0 { o[0][1] = c[1]; o[1][1] = c[1]; }
                else {
                    // A handle may not pass its neighbour's height; the other then keeps to the same line.
                    let past = |y: f32, d: f32, e: f32| if d <= 0.0 { e > y } else { e < y }; let (l, r) = (past(o[0][1], u, a[1]), past(o[1][1], v, b[1])); if l { o[0][1] = a[1]; }
                    if r { o[1][1] = b[1]; }
                    if l && !r { o[1][1] = c[1] + (c[1] - o[0][1]) * (c[0] - o[1][0]) / (o[0][0] - c[0]); } else if r && !l { o[0][1] = c[1] + (c[1] - o[1][1]) * (c[0] - o[0][0]) / (o[1][0] - c[0]); }
                }
            }
            o
        }).collect();
        if n > 2 {
            // The end handles aim at their neighbour's handle.
            for (i, side, j) in [(0, 1, 1), (n - 1, 0, n - 2)] { if p[i].handle == "AUTO" { let c = at(i); let l = len(sub(h[i][side], c)); let d = sub(h[j][1 - side], c); let m = len(d); if m > 0.0 { h[i][side] = [c[0] + d[0] * l / m, c[1] + d[1] * l / m]; h[i][1 - side] = [c[0] - d[0] * l / m, c[1] - d[1] * l / m]; } } }
        }
        let mut line: Vec<[f32; 2]> = vec![];
        for i in 0..n - 1 {
            let (a, d) = (at(i), at(i + 1)); let (mut b, mut c) = (h[i][1], h[i + 1][0]); let (w, l1, l2) = (d[0] - a[0], (b[0] - a[0]).abs(), (c[0] - d[0]).abs());
            if l1 + l2 > w && l1 + l2 > 0.0 { let f = w / (l1 + l2); b = [a[0] - f * (a[0] - b[0]), a[1] - f * (a[1] - b[1])]; c = [d[0] - f * (d[0] - c[0]), d[1] - f * (d[1] - c[1])]; }
            for k in 0..STEPS { let t = k as f32 / (STEPS - 1) as f32; let s = 1.0 - t; line.push(std::array::from_fn(|q| s * s * s * a[q] + 3.0 * s * s * t * b[q] + 3.0 * s * t * t * c[q] + t * t * t * d[q])); }
        }
        let slope = |i: usize, side: usize| { let v = sub(h[i][side], at(i)); if v[0] != 0.0 { v[1] / v[0] } else { 0.0 } };
        let (lo, hi) = (p[0].x, p[n - 1].x); let mut k = 0;
        let table = (0..=256).map(|i| { let x = lo + (hi - lo) * i as f32 / 256.0; while k + 1 < line.len() && line[k + 1][0] < x { k += 1; } let (a, b) = (line[k], line[(k + 1).min(line.len() - 1)]); if x <= a[0] { a[1] } else if b[0] > a[0] { a[1] + (b[1] - a[1]) * ((x - a[0]) / (b[0] - a[0])).min(1.0) } else { b[1] } }).collect();
        Self { table, lo, hi, before: slope(0, 1), after: slope(n - 1, 0), extend }
    }
    pub fn at(&self, x: f32) -> f32 {
        if x <= self.lo || self.hi <= self.lo { return self.table[0] + if self.extend { (x - self.lo) * self.before } else { 0.0 }; }
        if x >= self.hi { return self.table[256] + if self.extend { (x - self.hi) * self.after } else { 0.0 }; }
        let f = (x - self.lo) / (self.hi - self.lo) * 256.0; let i = (f as usize).min(255); let t = f - i as f32; self.table[i] * (1.0 - t) + self.table[i + 1] * t
    }
}
/// Tables of `n` curves side by side over their common range, `stride` numbers a step. With `combined` the fourth curve is applied first.
pub fn curve_table(m: &CurveMap, n: usize, combined: bool, stride: usize) -> (Vec<f32>, f32, f32) {
    let extend = m.extend != "HORIZONTAL"; let c: Vec<Curve> = (0..n + combined as usize).map(|i| Curve::new(m.curves.get(i).map(|v| v.as_slice()).unwrap_or(&[]), extend)).collect();
    let (lo, hi) = c.iter().fold((f32::MAX, f32::MIN), |(a, b), k| (a.min(k.lo), b.max(k.hi))); let hi = if hi > lo { hi } else { lo + 1.0 }; let mut t = vec![0.0; SIZE * stride];
    for i in 0..SIZE { let x = lo + (hi - lo) * i as f32 / (SIZE - 1) as f32; let x = if combined { c[n].at(x) } else { x }; for (k, c) in c[..n].iter().enumerate() { t[i * stride + k] = c.at(x); } }
    (t, lo, hi)
}

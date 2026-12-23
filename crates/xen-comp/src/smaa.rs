//! Subpixel Morphological Antialiasing (Jimenez, Echevarria, Sousa, Gutierrez 2012), after the authors' MIT-licensed reference:
//! edges by contrast, lines followed to both ends, coverage from a table of areas, neighbours mixed by it. Lookups the reference makes
//! through bilinear fetches are written out here.
use crate::image::*;
use rayon::prelude::*;
use std::sync::OnceLock;

#[derive(Clone, Copy)]
pub struct Options { pub threshold: f32, pub contrast: f32, pub rounding: f32 }
impl Default for Options { fn default() -> Self { Self { threshold: 0.1, contrast: 2.0, rounding: 0.25 } } }
const REACH: i64 = 64;
const DIAG_REACH: i32 = 16;
const ORTHO: usize = 16;
const DIAG: usize = 20;

/// Areas on both sides of a line's edge for each kind of its two ends and the distances to them: `ortho` by roots of distances.
struct Tables { ortho: Vec<[f32; 2]>, diag: Vec<[f32; 2]> }
fn tables() -> &'static Tables {
    static T: OnceLock<Tables> = OnceLock::new();
    T.get_or_init(|| {
        let q = |a: [f64; 2]| [((255.0 * a[0]) as u8) as f32 / 255.0, ((255.0 * a[1]) as u8) as f32 / 255.0]; let mut ortho = vec![[0.0; 2]; 25 * ORTHO * ORTHO]; let mut diag = vec![[0.0; 2]; 16 * DIAG * DIAG];
        const EO: [(usize, usize); 16] = [(0, 0), (3, 0), (0, 3), (3, 3), (1, 0), (4, 0), (1, 3), (4, 3), (0, 1), (3, 1), (0, 4), (3, 4), (1, 1), (4, 1), (1, 4), (4, 4)]; const ED: [(usize, usize); 16] = [(0, 0), (1, 0), (0, 2), (1, 2), (2, 0), (3, 0), (2, 2), (3, 2), (0, 1), (1, 1), (0, 3), (1, 3), (2, 1), (3, 1), (2, 3), (3, 3)];
        for (p, (a, b)) in EO.into_iter().enumerate() { for y in 0..ORTHO { for x in 0..ORTHO { ortho[((b * 5 + a) * ORTHO + y) * ORTHO + x] = q(straight(p, (x * x) as f64, (y * y) as f64)); } } }
        for (p, (a, b)) in ED.into_iter().enumerate() { for y in 0..DIAG { for x in 0..DIAG { diag[((b * 4 + a) * DIAG + y) * DIAG + x] = q(slanted(p, x as f64, y as f64)); } } }
        Tables { ortho, diag }
    })
}
/// Area between the axis and a line within pixel x, below and above.
fn area(p: [f64; 2], q: [f64; 2], x: f64) -> [f64; 2] {
    let d = [q[0] - p[0], q[1] - p[1]]; let (x1, x2) = (x, x + 1.0); let (y1, y2) = (p[1] + d[1] * (x1 - p[0]) / d[0], p[1] + d[1] * (x2 - p[0]) / d[0]); if !((x1 >= p[0] && x1 < q[0]) || (x2 > p[0] && x2 <= q[0])) { return [0.0; 2]; }
    if y1.signum() == y2.signum() || y1.abs() < 1e-4 || y2.abs() < 1e-4 { let a = (y1 + y2) / 2.0; return if a < 0.0 { [a.abs(), 0.0] } else { [0.0, a.abs()] }; }
    let x = -p[1] * d[0] / d[1] + p[0]; let a1 = if x > p[0] { y1 * x.fract() / 2.0 } else { 0.0 }; let a2 = if x < q[0] { y2 * (1.0 - x.fract()) / 2.0 } else { 0.0 }; let a = if a1.abs() > a2.abs() { a1 } else { -a2 }; if a < 0.0 { [a1.abs(), a2.abs()] } else { [a2.abs(), a1.abs()] }
}
fn straight(pattern: usize, left: f64, right: f64) -> [f64; 2] {
    let d = left + right + 1.0; let (o1, o2) = (0.5, -0.5); let h = d / 2.0; let z = [0.0; 2];
    let both = |o: f64| { let s = |a: [f64; 2]| { let t = (d / 32.0).clamp(0.0, 1.0); a.map(|a| (a * 2.0).sqrt() * 0.5 * (1.0 - t) + a * t) }; let (a, b) = (s(area([0.0, o], [h, 0.0], left)), s(area([h, 0.0], [d, o], left))); [a[0] + b[0], a[1] + b[1]] };
    match pattern { 1 if left <= right => area([0.0, o2], [h, 0.0], left), 2 if left >= right => area([h, 0.0], [d, o2], left), 3 => both(o2), 4 if left <= right => area([0.0, o1], [h, 0.0], left), 6 | 7 | 14 => area([0.0, o1], [d, o2], left), 8 if left >= right => area([h, 0.0], [d, o1], left), 9 | 11 | 13 => area([0.0, o2], [d, o1], left), 12 => both(o1), _ => z }
}
fn slanted(pattern: usize, left: f64, right: f64) -> [f64; 2] {
    let d = left + right + 1.0;
    let share = |p: [f64; 2], q: [f64; 2], at: [f64; 2]| { let m = [(p[0] + q[0]) / 2.0, (p[1] + q[1]) / 2.0]; let (a, b) = (q[1] - p[1], p[0] - q[0]); let mut n = 0; for x in 0..30 { for y in 0..30 { if a * (at[0] + x as f64 / 29.0 - m[0]) + b * (at[1] + y as f64 / 29.0 - m[1]) > 0.0 { n += 1; } } } n as f64 / 900.0 };
    let f = |p: [f64; 2], q: [f64; 2]| { let q = [q[0] + d, q[1] + d]; [1.0 - share(p, q, [1.0 + left, left]), share(p, q, [1.0 + left, 1.0 + left])] };
    let (o, x, xy) = ([0.0, 0.0], [1.0, 0.0], [1.0, 1.0]);
    let two: &[([f64; 2], [f64; 2])] = &match pattern { 0 => [(xy, xy), (x, x)], 1 => [(x, o), (x, x)], 2 => [(o, x), (x, x)], 3 => [(x, x); 2], 4 => [(xy, o), (xy, x)], 5 => [(xy, o), (x, x)], 6 => [(xy, x); 2], 7 => [(xy, x), (x, x)], 8 => [(o, xy), (x, xy)], 9 => [(x, xy); 2], 10 => [(o, xy), (x, x)], 11 => [(x, xy), (x, x)], 12 => [(xy, xy); 2], 13 => [(xy, xy), (x, xy)], 14 => [(xy, xy), (xy, x)], _ => [(xy, xy), (x, x)] };
    let (a, b) = (f(two[0].0, two[0].1), f(two[1].0, two[1].1)); [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0]
}

struct Edges { w: i64, h: i64, e: Vec<[bool; 2]> }
impl Edges {
    /// Edge on the left (0) or lower-index (1) side of a pixel; the border repeats.
    #[inline(always)] fn get(&self, x: i64, y: i64, k: usize) -> bool { self.e[(y.clamp(0, self.h - 1) * self.w + x.clamp(0, self.w - 1)) as usize][k] }
    /// `flip` 0: rows and columns as they are, 1: swapped, so that vertical lines are followed by the same code.
    #[inline(always)] fn t(&self, a: i64, b: i64, k: usize, flip: usize) -> bool { if flip == 0 { self.get(a, b, k) } else { self.get(b, a, 1 - k) } }
    fn line(&self, a: i64, b: i64, flip: usize, o: &Options) -> [f32; 2] {
        let cross = |i: i64| self.t(i, b, 0, flip) || self.t(i, b - 1, 0, flip); let n = if flip == 0 { self.w } else { self.h };
        let mut l = a; while a - l < REACH && l > 0 && !cross(l) && self.t(l - 1, b, 1, flip) { l -= 1; } let mut r = a; while r - a < REACH && r + 1 < n && !cross(r + 1) && self.t(r + 1, b, 1, flip) { r += 1; }
        let end = |i: i64| usize::from(self.t(i, b, 0, flip)) * 3 + usize::from(self.t(i, b - 1, 0, flip)); let (d1, d2) = ((a - l) as f32, (r - a) as f32); let (e1, e2) = (end(l), end(r + 1)); let t = &tables().ortho;
        let at = |x: usize, y: usize| t[((e2 * 5 + e1) * ORTHO + y.min(ORTHO - 1)) * ORTHO + x.min(ORTHO - 1)]; let (p, q) = (d1.sqrt(), d2.sqrt()); let (i, j) = (p as usize, q as usize); let (u, v) = (p.fract(), q.fract());
        let w: [f32; 2] = std::array::from_fn(|k| (at(i, j)[k] * (1.0 - u) + at(i + 1, j)[k] * u) * (1.0 - v) + (at(i, j + 1)[k] * (1.0 - u) + at(i + 1, j + 1)[k] * u) * v);
        let near = [(d1 <= d2) as u8 as f32, (d2 <= d1) as u8 as f32]; let s = (1.0 - o.rounding) / (near[0] + near[1]); let c = |i: i64, j: i64| self.t(i, j, 0, flip) as u8 as f32;
        [w[0] * (1.0 - s * (near[0] * c(l, b + 1) + near[1] * c(r + 1, b + 1))).clamp(0.0, 1.0), w[1] * (1.0 - s * (near[0] * c(l, b - 2) + near[1] * c(r + 1, b - 2))).clamp(0.0, 1.0)]
    }
    fn diagonal(&self, x: i64, y: i64) -> [f32; 2] {
        let mut o = [0.0f32; 2]; let t = &tables().diag; let u = |b: bool| b as usize;
        // Steps along a diagonal while both edges are there; also whether it ran out of steps, and the last pixel's second edge.
        let walk = |dx: i64, dy: i64, shift: i64| { let (mut n, mut full, mut last) = (-1i32, true, false); while n < DIAG_REACH - 1 && full { n += 1; let (a, b) = (x + dx * (n as i64 + 1), y + dy * (n as i64 + 1)); let (r, g) = (self.get(a + shift, b, 0), self.get(a, b, 1)); full = r && g; last = g; } (n, full, last) };
        let add = |o: &mut [f32; 2], d: [i32; 2], e: [usize; 2], swap: bool| { let w = t[((e[1] * 4 + e[0]) * DIAG + (d[1] as usize).min(DIAG - 1)) * DIAG + (d[0] as usize).min(DIAG - 1)]; o[0] += w[usize::from(swap)]; o[1] += w[usize::from(!swap)]; };
        let (mut d1, f1) = if self.get(x, y, 0) { let (n, f, l) = walk(-1, 1, 0); (n + i32::from(l), f) } else { (0, false) }; let (d2, f2, _) = walk(1, -1, 0);
        if d1 + d2 > 2 { let (a, b) = (x - d1 as i64 - 1, y + d1 as i64); let e1 = if f1 { 0 } else { 2 * u(self.get(a, b, 1)) + u(self.get(a + 1, b, 0)) }; let (a, b) = (x + d2 as i64 + 1, y - d2 as i64); let e2 = if f2 { 0 } else { 2 * u(self.get(a, b, 1)) + u(self.get(a, b - 1, 0)) }; add(&mut o, [d1, d2], [e1, e2], false); }
        let (n, f, _) = walk(-1, -1, 1); d1 = n; let f1 = f; let (d2, f2) = if self.get(x + 1, y, 0) { let (n, f, l) = walk(1, 1, 1); (n + i32::from(l), f) } else { (0, false) };
        if d1 + d2 > 2 { let (a, b) = (x - d1 as i64, y - d1 as i64); let e1 = if f1 { 0 } else { 2 * u(self.get(a - 1, b, 1)) + u(self.get(a, b - 1, 0)) }; let (a, b) = (x + d2 as i64 + 1, y + d2 as i64); let e2 = if f2 { 0 } else { 2 * u(self.get(a, b, 1)) + u(self.get(a, b, 0)) }; add(&mut o, [d1, d2], [e1, e2], true); }
        o
    }
}
/// Smooths the steps of a mask.
pub fn smooth(v: &Value) -> Value { filter(v, &Options::default()) }
pub fn filter(v: &Value, o: &Options) -> Value {
    let Some(d) = v.dom else { return v.clone() }; let (w, h) = (d.w as i64, d.h as i64); if v.px.is_empty() { return v.clone(); }
    let l: Vec<f32> = v.px.par_iter().map(|p| if v.ty == Ty::Color { luma(*p) } else { p[0] }).collect(); let g = |x: i64, y: i64| l[(y.clamp(0, h - 1) * w + x.clamp(0, w - 1)) as usize];
    let e = Edges { w, h, e: (0..d.len()).into_par_iter().map(|i| { let (x, y) = (i as i64 % w, i as i64 / w); let c = g(x, y); let (a, b) = (g(x - 1, y), g(x, y - 1)); let (p, q) = ((c - a).abs(), (c - b).abs()); if p < o.threshold && q < o.threshold { return [false; 2]; }
        let m = p.max(q).max((c - g(x + 1, y)).abs()).max((c - g(x, y + 1)).abs()).max((a - g(x - 2, y)).abs()).max((b - g(x, y - 2)).abs()); [p >= o.threshold && o.contrast * p >= m, q >= o.threshold && o.contrast * q >= m] }).collect() };
    let blend: Vec<[f32; 4]> = (0..d.len()).into_par_iter().map(|i| {
        let (x, y) = (i as i64 % w, i as i64 / w); let mut b = [0.0; 4]; let [mut left, top] = e.e[i];
        if top { let k = e.diagonal(x, y); if k[0] + k[1] == 0.0 { let k = e.line(x, y, 0, o); (b[0], b[1]) = (k[0], k[1]); } else { (b[0], b[1]) = (k[0], k[1]); left = false; } } if left { let k = e.line(y, x, 1, o); (b[2], b[3]) = (k[0], k[1]); } b
    }).collect();
    let b = |x: i64, y: i64| blend[(y.clamp(0, h - 1) * w + x.clamp(0, w - 1)) as usize]; let c = |x: i64, y: i64| v.px[(y.clamp(0, h - 1) * w + x.clamp(0, w - 1)) as usize];
    let px = (0..d.len()).into_par_iter().map(|i| {
        let (x, y) = (i as i64 % w, i as i64 / w); let own = blend[i]; let (r, u, l, t) = (b(x + 1, y)[3], b(x, y + 1)[1], own[2], own[0]); if r + u + l + t < 1e-5 { return v.px[i]; }
        let (s, n) = if r.max(l) > u.max(t) { ([r, l], [c(x + 1, y), c(x - 1, y)]) } else { ([u, t], [c(x, y + 1), c(x, y - 1)]) }; let m = v.px[i]; let q = s[0] + s[1]; std::array::from_fn(|k| (s[0] * (m[k] + (n[0][k] - m[k]) * s[0]) + s[1] * (m[k] + (n[1][k] - m[k]) * s[1])) / q)
    }).collect(); Value { px: std::sync::Arc::new(px), ..v.clone() }
}

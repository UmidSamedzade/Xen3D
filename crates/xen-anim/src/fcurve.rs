//! F-curve evaluation and automatic handles.
//! The easing equations are Robert Penner's (BSD-3-Clause, (c) 2001 Robert Penner).
use std::f64::consts::PI;
use xen_core::{FCurve, Keyframe};

/// The curve's value at `frame`. A curve without keys gives 0; ask `keys.is_empty()` first when that matters.
pub fn eval_fcurve(c: &FCurve, frame: f32) -> f32 {
    let mut t = frame as f64;
    if c.cycles && c.keys.len() > 1 {
        let (a, b) = (c.keys[0].frame as f64, c.keys[c.keys.len() - 1].frame as f64);
        // The last key is the first of the next round, except at the very end of the original range.
        if b > a && !(a..=b).contains(&t) { let r = (t - a).rem_euclid(b - a); t = if r == 0.0 && t > b { b } else { a + r }; }
    }
    eval_keys(&c.keys, t, c.extrapolation == "LINEAR") as f32
}

/// `linear`: extrapolate along the end slopes instead of holding the end values.
pub fn eval_keys(k: &[Keyframe], t: f64, linear: bool) -> f64 {
    let (Some(first), Some(last)) = (k.first(), k.last()) else { return 0.0 };
    // Frames this close to a key take its value.
    let i = k.partition_point(|x| (x.frame as f64) < t - 1e-4);
    if let Some(x) = k.get(i) && (x.frame as f64 - t).abs() <= 1e-4 { return x.value as f64; }
    if i == 0 || i == k.len() {
        let (end, near, handle) = if i == 0 { (first, k.get(1), first.handle_left) } else { (last, k.len().checked_sub(2).map(|j| &k[j]), last.handle_right) };
        if !linear || end.interpolation == "CONSTANT" { return end.value as f64; }
        let other = if end.interpolation == "LINEAR" { match near { Some(n) => [n.frame, n.value], None => return end.value as f64 } } else { handle };
        let dx = other[0] as f64 - end.frame as f64;
        return if dx == 0.0 { end.value as f64 } else { end.value as f64 + (other[1] as f64 - end.value as f64) / dx * (t - end.frame as f64) };
    }
    span(&k[i - 1], &k[i], t)
}

fn span(a: &Keyframe, b: &Keyframe, t: f64) -> f64 {
    let (x0, y0, x1, y1) = (a.frame as f64, a.value as f64, b.frame as f64, b.value as f64); let (d, c) = (x1 - x0, y1 - y0);
    if d <= 0.0 { return y0; }
    let u = (t - x0) / d;
    match a.interpolation.as_str() {
        "CONSTANT" => y0,
        "LINEAR" => y0 + c * u,
        "BEZIER" => {
            let (mut h1, mut h2) = ([a.handle_right[0] as f64 - x0, a.handle_right[1] as f64 - y0], [b.handle_left[0] as f64 - x1, b.handle_left[1] as f64 - y1]);
            // A handle that reaches past the other key would make time run backwards: it is cut off there.
            for h in [&mut h1, &mut h2] { let l = h[0].abs(); if l > d { *h = h.map(|v| v * d / l); } }
            let (p1, p2) = (h1[0].max(0.0) / d, 1.0 + h2[0].min(0.0) / d); let bez = |a: f64, b: f64, c: f64, d: f64, s: f64| { let r = 1.0 - s; r * r * r * a + 3.0 * r * r * s * b + 3.0 * r * s * s * c + s * s * s * d };
            // x(s) is monotone on 0..1: bisection guarded Newton.
            let (mut lo, mut hi, mut s) = (0.0, 1.0, u);
            for _ in 0..64 {
                let e = bez(0.0, p1, p2, 1.0, s) - u; if e.abs() < 1e-14 { break; }
                if e > 0.0 { hi = s } else { lo = s }
                let r = 1.0 - s; let g = 3.0 * (r * r * p1 + 2.0 * r * s * (p2 - p1) + s * s * (1.0 - p2)); let n = s - e / g;
                s = if g > 1e-12 && n > lo && n < hi { n } else { (lo + hi) * 0.5 };
                if hi - lo < 1e-15 { break; }
            }
            bez(y0, y0 + h1[1], y1 + h2[1], y1, s)
        }
        kind => y0 + ease(kind, &a.easing, u, c, d),
    }
}

/// The change from the start value. u in 0..1, `c` the total change, `d` the duration in frames.
fn ease(kind: &str, easing: &str, u: f64, c: f64, d: f64) -> f64 {
    // Overshoot 1.70158, amplitude 0.8 and period 4.1 are the defaults of a new key.
    let out_by_default = matches!(kind, "BACK" | "BOUNCE" | "ELASTIC");
    let e = match easing { "EASE_IN" => 0, "EASE_OUT" => 1, "EASE_IN_OUT" => 2, _ => out_by_default as i32 };
    if kind == "ELASTIC" { return elastic(e, u, c, d); }
    let f = |x: f64| -> f64 { match kind {
        "SINE" => 1.0 - (x * PI / 2.0).cos(), "QUAD" => x * x, "CUBIC" => x.powi(3), "QUART" => x.powi(4), "QUINT" => x.powi(5),
        "EXPO" => { let m = 2f64.powi(-10); (2f64.powf(10.0 * (x - 1.0)) - m) / (1.0 - m) }
        "CIRC" => 1.0 - (1.0 - x * x).max(0.0).sqrt(),
        "BACK" => { let s = 1.70158; x * x * ((s + 1.0) * x - s) }
        "BOUNCE" => { let t = 1.0 - x; 1.0 - if t < 1.0 / 2.75 { 7.5625 * t * t } else if t < 2.0 / 2.75 { let t = t - 1.5 / 2.75; 7.5625 * t * t + 0.75 } else if t < 2.5 / 2.75 { let t = t - 2.25 / 2.75; 7.5625 * t * t + 0.9375 } else { let t = t - 2.625 / 2.75; 7.5625 * t * t + 0.984375 } }
        _ => x,
    } };
    let g = |x: f64| if kind == "BACK" && e == 2 { let s = 1.70158 * 1.525; x * x * ((s + 1.0) * x - s) } else { f(x) };
    c * match e { 0 => f(u), 1 => 1.0 - f(1.0 - u), _ => if u < 0.5 { g(2.0 * u) * 0.5 } else { 1.0 - g(2.0 - 2.0 * u) * 0.5 } }
}
fn elastic(e: i32, u: f64, c: f64, d: f64) -> f64 {
    if u <= 0.0 { return 0.0; } if u >= 1.0 { return c; }
    let (amp, period) = (0.8f64, 4.1f64);
    // Changes larger than the amplitude: scale the wave up and fade it in over the first quarter period, so the ends still meet.
    let small = amp < c.abs(); let s = if small { period / 4.0 } else if c == 0.0 { 0.0 } else { period / (2.0 * PI) * (c / amp).asin() }; let a = if small { c } else { amp };
    let fade = |time: f64, f: f64| { if !small { return f; } let f = f * amp / c.abs(); let x = (time * d).abs(); if x < s.abs() { let l = x / s.abs(); f * l + 1.0 - l } else { f } };
    let wave = |time: f64, k: f64| ((time * d - s) * 2.0 * PI / k).sin();
    match e {
        0 => { let t = u - 1.0; -fade(t, 1.0) * a * 2f64.powf(10.0 * t) * wave(t, period) }
        1 => fade(-u, 1.0) * a * 2f64.powf(-10.0 * u) * ((-u * d - s) * 2.0 * PI / period).sin() + c,
        _ => { let t = u * 2.0 - 1.0; if t < 0.0 { -0.5 * fade(t, 1.0) * a * 2f64.powf(10.0 * t) * wave(t, period) } else { let t = -t; 0.5 * fade(t, 1.0) * a * 2f64.powf(10.0 * t) * wave(t, period) + c } }
    }
}

/// Recomputes AUTO, AUTO_CLAMPED, VECTOR and ALIGNED handles, as Blender does after an edit (smoothing "Continuous Acceleration").
/// Keys must be in frame order. Matches Blender where the two handles of each key are of the same type; for mixed types it is only close.
pub fn recalc_handles(c: &mut FCurve) {
    let n = c.keys.len(); if n == 0 { return; }
    if !c.cycles || n < 2 { smooth(&mut c.keys, c.extrapolation == "LINEAR"); return; }
    // A repeating curve has no ends: solve several rounds of it and keep one from the middle.
    let m = n - 1; let (dx, dy) = (c.keys[m].frame - c.keys[0].frame, c.keys[m].value - c.keys[0].value); let side = 12usize.div_ceil(m); let mut long = Vec::with_capacity((2 * side + 1) * m + 1);
    for r in 0..2 * side + 1 { let f = r as f32 - side as f32; for k in &c.keys[..m] { let mut k = k.clone(); for h in [&mut k.handle_left, &mut k.handle_right] { h[0] += dx * f; h[1] += dy * f; } k.frame += dx * f; k.value += dy * f; long.push(k); } }
    // Where rounds meet, what arrives is the last key's handle and what leaves the first's.
    let (hl, tl, p) = (c.keys[m].handle_left, c.keys[m].handle_left_type.clone(), [c.keys[m].frame, c.keys[m].value]); for r in 0..=2 * side { let k = &mut long[r * m]; k.handle_left = [k.frame + hl[0] - p[0], k.value + hl[1] - p[1]]; k.handle_left_type = tl.clone(); }
    let mut end = long[0].clone(); end.frame += dx * (2 * side + 1) as f32; end.value += dy * (2 * side + 1) as f32; long.push(end); smooth(&mut long, true);
    for (i, k) in c.keys.iter_mut().enumerate() { let s = &long[side * m + i]; if computed(&k.handle_left_type) { k.handle_left = [k.frame + s.handle_left[0] - s.frame, k.value + s.handle_left[1] - s.value]; } if computed(&k.handle_right_type) { k.handle_right = [k.frame + s.handle_right[0] - s.frame, k.value + s.handle_right[1] - s.value]; } }
    // The outer handle of a VECTOR end key does not look round to the other end: it continues the inner one.
    let flip = |k: &Keyframe, h: [f32; 2]| [2.0 * k.frame - h[0], 2.0 * k.value - h[1]];
    if c.keys[0].handle_left_type == "VECTOR" { c.keys[0].handle_left = flip(&c.keys[0], c.keys[0].handle_right); }
    if c.keys[m].handle_right_type == "VECTOR" { c.keys[m].handle_right = flip(&c.keys[m], c.keys[m].handle_left); }
    align(&mut c.keys);
}
fn computed(t: &str) -> bool { t == "VECTOR" || t.starts_with("AUTO") }
fn smooth(k: &mut [Keyframe], linear: bool) {
    let n = k.len(); let auto = |s: &str| s.starts_with("AUTO"); let at = |k: &[Keyframe], i: usize| (k[i].frame as f64, k[i].value as f64);
    let known = |x: &Keyframe| !auto(&x.handle_left_type) && !auto(&x.handle_right_type);
    // Slopes of the automatic keys. `free`: to be solved for; `lim`: the range that does not overshoot.
    let mut slope = vec![0.0; n]; let mut free = vec![false; n]; let mut lim = vec![(f64::NEG_INFINITY, f64::INFINITY); n];
    for i in 0..n {
        if known(&k[i]) { continue; } let (x, y) = at(k, i); let sl = |p: (f64, f64)| if p.0 == x { 0.0 } else { (p.1 - y) / (p.0 - x) };
        let (l, r) = (i.checked_sub(1).map(|j| at(k, j)), (i + 1 < n).then(|| at(k, i + 1)));
        (slope[i], free[i]) = match (l, r) { (Some(a), Some(b)) => ((sl(a) + sl(b)) * 0.5, true), (Some(a), None) | (None, Some(a)) if linear => (sl(a), true), _ => (0.0, false) };
        if k[i].handle_left_type == "AUTO_CLAMPED" || k[i].handle_right_type == "AUTO_CLAMPED" {
            if let (Some(a), Some(b)) = (l, r) { if (a.1 - y) * (b.1 - y) >= 0.0 { slope[i] = 0.0; free[i] = false; } else { let top = 3.0 * sl(a).abs().min(sl(b).abs()); lim[i] = if sl(a) > 0.0 { (0.0, top) } else { (-top, 0.0) }; slope[i] = slope[i].clamp(lim[i].0, lim[i].1); } }
            else if let (Some(a), true) = (l.or(r), free[i]) { let top = 3.0 * sl(a); lim[i] = (top.min(0.0), top.max(0.0)); }
        }
    }
    // The handle of key o that faces key j: its reach along time and its rise. A handle too long for the span is cut as if
    // it shared the span with a handle of one third.
    let facing = |k: &[Keyframe], o: usize, left: bool, h: f64| { let (x, y) = at(k, o); let p = if left { k[o].handle_right } else { k[o].handle_left }; let (a, b) = ((p[0] as f64 - x).abs(), p[1] as f64 - y); let f = (h / (a + h / 3.0)).min(1.0); (a * f, b * f) };
    let vector = |x: &Keyframe, left: bool| if left { x.handle_right_type == "VECTOR" } else { x.handle_left_type == "VECTOR" };
    // Slopes that keep the acceleration continuous across each free key, and zero at the ends and towards VECTOR handles.
    let mut i = 0;
    while i < n {
        if !free[i] { i += 1; continue; }
        let s = i; while i < n && free[i] { i += 1; } let e = i; let m = e - s; let mut pinned: Vec<Option<f64>> = vec![None; m];
        for _ in 0..=m {
            let (mut a, mut b, mut cc, mut d) = (vec![0.0; m], vec![1.0; m], vec![0.0; m], vec![0.0; m]);
            for j in s..e {
                let q = j - s; if let Some(p) = pinned[q] { d[q] = p; continue; } let mut diag = 0.0; let (x, y) = at(k, j);
                for (o, left) in [(j.checked_sub(1), true), ((j + 1 < n).then_some(j + 1), false)] {
                    let Some(o) = o else { continue }; 
                    let (xo, yo) = at(k, o); let h = (xo - x).abs(); if h == 0.0 { continue; } let rise = if left { y - yo } else { yo - y };
                    if known(&k[o]) && vector(&k[o], left) { diag += 1.5 / h; d[q] += 1.5 * rise / (h * h); }
                    else if known(&k[o]) { let (u, v) = facing(k, o, left, h); diag += 3.0 * (h - u) / (h * h); d[q] += 3.0 * (rise + if left { -v } else { v }) / (h * h); }
                    else { diag += 2.0 / h; d[q] += 3.0 * rise / (h * h); if o < s || o >= e { d[q] -= slope[o] / h; } else if left { a[q] = 1.0 / h; } else { cc[q] = 1.0 / h; } }
                }
                if diag == 0.0 { d[q] = slope[j]; } else { b[q] = diag; }
            }
            for q in 1..m { let w = a[q] / b[q - 1]; b[q] -= w * cc[q - 1]; d[q] -= w * d[q - 1]; }
            let mut v = vec![0.0; m]; for q in (0..m).rev() { v[q] = (d[q] - if q + 1 < m { cc[q] * v[q + 1] } else { 0.0 }) / b[q]; }
            let mut again = false; for q in 0..m { let (lo, hi) = lim[s + q]; if pinned[q].is_none() && (v[q] < lo - 1e-12 || v[q] > hi + 1e-12) { pinned[q] = Some(v[q].clamp(lo, hi)); again = true; } }
            if !again { slope[s..e].copy_from_slice(&v); break; }
        }
    }
    let reach = |k: &[Keyframe], i: usize| { let x = k[i].frame as f64; let l = i.checked_sub(1).map(|j| x - k[j].frame as f64); let r = (i + 1 < n).then(|| k[i + 1].frame as f64 - x); (l.or(r).unwrap_or(3.0) / 3.0, r.or(l).unwrap_or(3.0) / 3.0) };
    let put = |a: f64, b: f64| [a as f32, b as f32];
    for i in 0..n { let (x, y) = at(k, i); let (dl, dr) = reach(k, i); if auto(&k[i].handle_left_type) { k[i].handle_left = put(x - dl, y - slope[i] * dl); } if auto(&k[i].handle_right_type) { k[i].handle_right = put(x + dr, y + slope[i] * dr); } }
    // VECTOR handles point at the neighbour's handle that faces them, or at the neighbour when that is VECTOR as well.
    for i in 0..n {
        let (x, y) = at(k, i); let (dl, dr) = reach(k, i);
        let aim = |o: usize, left: bool| { let (xo, yo) = at(k, o); let h = (xo - x).abs(); let (a, b) = if vector(&k[o], left) { (0.0, 0.0) } else { facing(k, o, left, h) }; let run = if left { xo + a - x } else { xo - a - x }; if run == 0.0 { 0.0 } else { (yo + b - y) / run } };
        let l = i.checked_sub(1).map(|o| aim(o, true)); let r = (i + 1 < n).then(|| aim(i + 1, false)); let (l, r) = (l.or(r).unwrap_or(0.0), r.or(l).unwrap_or(0.0));
        if k[i].handle_left_type == "VECTOR" { k[i].handle_left = put(x - dl, y - l * dl); } if k[i].handle_right_type == "VECTOR" { k[i].handle_right = put(x + dr, y + r * dr); }
    }
    align(k);
}
/// An ALIGNED handle beside one that was computed turns to continue it, keeping its length.
fn align(k: &mut [Keyframe]) {
    for x in k.iter_mut() {
        let p = [x.frame, x.value]; let turn = |own: [f32; 2], other: [f32; 2]| { let d = [(p[0] - other[0]) as f64, (p[1] - other[1]) as f64]; let l = d[0].hypot(d[1]); let r = ((own[0] - p[0]) as f64).hypot((own[1] - p[1]) as f64); if l == 0.0 { own } else { [(p[0] as f64 + d[0] / l * r) as f32, (p[1] as f64 + d[1] / l * r) as f32] } };
        if x.handle_left_type == "ALIGNED" && computed(&x.handle_right_type) { x.handle_left = turn(x.handle_left, x.handle_right); } else if x.handle_right_type == "ALIGNED" && computed(&x.handle_left_type) { x.handle_right = turn(x.handle_right, x.handle_left); }
    }
}

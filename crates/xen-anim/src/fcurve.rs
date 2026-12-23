//! F-curve evaluation and automatic handles.
//! The easing equations are Robert Penner's (BSD-3-Clause, (c) 2001 Robert Penner).
use std::f64::consts::PI;
use xen_core::{FCurve, KeyMore, Keyframe};

/// The curve's value at `frame`. A curve without keys gives 0; ask `keys.is_empty()` first when that matters.
pub fn eval_fcurve(c: &FCurve, frame: f32) -> f32 { eval_fcurve_at(c, frame as f64) as f32 }
pub fn eval_fcurve_at(c: &FCurve, t: f64) -> f64 {
    let linear = c.extrapolation == "LINEAR"; if !c.cycles && c.modifiers.is_empty() { return eval_keys(&c.keys, t, linear); }
    crate::fmod::curve(c, t, &|t| eval_keys(&c.keys, t, linear))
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
        kind => y0 + ease(kind, &a.easing, u, c, d, &a.more),
    }
}

/// The change from the start value. u in 0..1, `c` the total change, `d` the duration in frames.
fn ease(kind: &str, easing: &str, u: f64, c: f64, d: f64, more: &KeyMore) -> f64 {
    let out_by_default = matches!(kind, "BACK" | "BOUNCE" | "ELASTIC");
    let e = match easing { "EASE_IN" => 0, "EASE_OUT" => 1, "EASE_IN_OUT" => 2, _ => out_by_default as i32 };
    if kind == "ELASTIC" { return elastic(e, u, c, d, more); } let over = more.back as f64;
    let f = |x: f64| -> f64 { match kind {
        "SINE" => 1.0 - (x * PI / 2.0).cos(), "QUAD" => x * x, "CUBIC" => x.powi(3), "QUART" => x.powi(4), "QUINT" => x.powi(5),
        "EXPO" => { let m = 2f64.powi(-10); (2f64.powf(10.0 * (x - 1.0)) - m) / (1.0 - m) }
        "CIRC" => 1.0 - (1.0 - x * x).max(0.0).sqrt(),
        "BACK" => { let s = over; x * x * ((s + 1.0) * x - s) }
        "BOUNCE" => { let t = 1.0 - x; 1.0 - if t < 1.0 / 2.75 { 7.5625 * t * t } else if t < 2.0 / 2.75 { let t = t - 1.5 / 2.75; 7.5625 * t * t + 0.75 } else if t < 2.5 / 2.75 { let t = t - 2.25 / 2.75; 7.5625 * t * t + 0.9375 } else { let t = t - 2.625 / 2.75; 7.5625 * t * t + 0.984375 } }
        _ => x,
    } };
    let g = |x: f64| if kind == "BACK" && e == 2 { let s = over * 1.525; x * x * ((s + 1.0) * x - s) } else { f(x) };
    c * match e { 0 => f(u), 1 => 1.0 - f(1.0 - u), _ => if u < 0.5 { g(2.0 * u) * 0.5 } else { 1.0 - g(2.0 - 2.0 * u) * 0.5 } }
}
fn elastic(e: i32, u: f64, c: f64, d: f64, more: &KeyMore) -> f64 {
    if u <= 0.0 { return 0.0; } if u >= 1.0 { return c; }
    let (amp, period) = (more.amplitude as f64, if more.period == 0.0 { d * 0.3 } else { more.period as f64 });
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

/// Recomputes AUTO, AUTO_CLAMPED, VECTOR and ALIGNED handles, as Blender does after an edit, for any mix of types and both kinds of smoothing.
/// Keys must be in frame order.
pub fn recalc_handles(c: &mut FCurve) {
    let n = c.keys.len(); if n == 0 { return; }
    // A single key keeps the handles it has; only new ones, still on the key, get the usual length.
    if n == 1 { let k = &mut c.keys[0]; let p = [k.frame, k.value]; if computed(&k.handle_left_type) && k.handle_left == p { k.handle_left = [p[0] - 1.0, p[1]]; } if computed(&k.handle_right_type) && k.handle_right == p { k.handle_right = [p[0] + 1.0, p[1]]; } return; }
    let alone = c.auto_smoothing == "NONE"; let lay = |k: &mut [Keyframe], linear: bool| if alone { local(k, linear, ALONE); align(k); } else { smooth(k, linear); };
    let both = |k: &Keyframe| auto(&k.handle_left_type) && auto(&k.handle_right_type); if !crate::fmod::repeats(c) || !both(&c.keys[0]) || !both(&c.keys[n - 1]) { lay(&mut c.keys, c.extrapolation == "LINEAR"); return; }
    // A repeating curve whose end keys are automatic has no ends: solve several rounds of it and keep one from the middle.
    let m = n - 1; let (dx, dy) = (c.keys[m].frame - c.keys[0].frame, c.keys[m].value - c.keys[0].value); let side = 12usize.div_ceil(m); let mut long = Vec::with_capacity((2 * side + 1) * m + 1);
    for r in 0..2 * side + 1 { let f = r as f32 - side as f32; for k in &c.keys[..m] { let mut k = k.clone(); for h in [&mut k.handle_left, &mut k.handle_right] { h[0] += dx * f; h[1] += dy * f; } k.frame += dx * f; k.value += dy * f; long.push(k); } }
    // Where rounds meet, what arrives is the last key's handle and what leaves the first's.
    let joint = [&c.keys[0], &c.keys[m]].iter().any(|k| k.handle_left_type == "AUTO_CLAMPED" || k.handle_right_type == "AUTO_CLAMPED");
    // At a peak where rounds meet, one clamped side makes both flat. (`dy` keeps the rounds joined.)
    let (before, here, after) = (c.keys[m - 1].value - dy, c.keys[0].value, c.keys[1].value); let peak = joint && (before - here) * (after - here) >= 0.0;
    let mut end = long[0].clone(); end.frame += dx * (2 * side + 1) as f32; end.value += dy * (2 * side + 1) as f32; long.push(end); let (first, last) = (c.keys[0].clone(), c.keys[m].clone());
    let put = |k: &mut Keyframe, s: &Keyframe| { if computed(&k.handle_left_type) { k.handle_left = [k.frame + s.handle_left[0] - s.frame, k.value + s.handle_left[1] - s.value]; } if computed(&k.handle_right_type) { k.handle_right = [k.frame + s.handle_right[0] - s.frame, k.value + s.handle_right[1] - s.value]; } };
    let mut solve = |left: &Keyframe, right: &Keyframe, flat: bool| {
        for r in 0..=2 * side + 1 { let k = &mut long[r * m]; k.handle_left = [k.frame + left.handle_left[0] - left.frame, k.value + left.handle_left[1] - left.value]; k.handle_right = [k.frame + right.handle_right[0] - right.frame, k.value + right.handle_right[1] - right.value];
            (k.handle_left_type, k.handle_right_type) = if flat { ("AUTO_CLAMPED".into(), "AUTO_CLAMPED".into()) } else { (left.handle_left_type.clone(), right.handle_right_type.clone()) }; }
        let mut l = long.clone(); lay(&mut l, true); l
    };
    if alone {
        // Without smoothing over the whole curve each end key follows its own types.
        let l = solve(&first, &first, peak); for (i, k) in c.keys[..m].iter_mut().enumerate() { put(k, &l[side * m + i]); } let l = solve(&last, &last, peak); put(&mut c.keys[m], &l[side * m + m]);
    } else {
        let l = solve(&last, &first, joint); for (i, k) in c.keys.iter_mut().enumerate() { put(k, &l[side * m + i]); }
        // Beyond the ends handles are as long as on the inner side, but for flat ones.
        let (a, b) = (c.keys[1].frame - c.keys[0].frame, c.keys[m].frame - c.keys[m - 1].frame); let turn = |h: &mut [f32; 2], p: [f32; 2], f: f32| *h = [p[0] + (h[0] - p[0]) * f, p[1] + (h[1] - p[1]) * f];
        if a > 0.0 && b > 0.0 && !peak { let (l, r) = c.keys.split_at_mut(m); let (k, e) = (&mut l[0], &mut r[0]); if computed(&k.handle_left_type) { turn(&mut k.handle_left, [k.frame, k.value], a / b); } if computed(&e.handle_right_type) { turn(&mut e.handle_right, [e.frame, e.value], b / a); } }
    }
    align(&mut c.keys);
}
fn computed(t: &str) -> bool { t == "VECTOR" || t.starts_with("AUTO") }
/// Measured in Blender: how far automatic handles reach with smoothing "None", but no more than five times as far as the one opposite.
const ALONE: f64 = 1.0 / 2.5614;
fn auto(t: &str) -> bool { t.starts_with("AUTO") }
fn at(k: &[Keyframe], i: usize) -> (f64, f64) { (k[i].frame as f64, k[i].value as f64) }
fn put(a: f64, b: f64) -> [f32; 2] { [a as f32, b as f32] }
/// How far the computed handles of key i reach to each side: a third of the span, at an end that of the other side.
fn reach(k: &[Keyframe], i: usize) -> (f64, f64) { let x = k[i].frame as f64; let l = i.checked_sub(1).map(|j| x - k[j].frame as f64); let r = (i + 1 < k.len()).then(|| k[i + 1].frame as f64 - x); if let (Some(l), Some(r)) = (l, r) && (l == 0.0 || r == 0.0) { let f = |d: f64| if d == 0.0 { 1.0 } else { d } / 6.0; return (f(l), f(r)); } (l.or(r).unwrap_or(3.0) / 3.0, r.or(l).unwrap_or(3.0) / 3.0) }
/// The handles each key gets from its neighbours' positions alone. This is all there is with smoothing "None".
/// `part`: the part of the span that automatic handles reach over.
fn local(k: &mut [Keyframe], linear: bool, part: f64) {
    let n = k.len();
    for i in 0..n {
        let (x, y) = at(k, i); let sl = |p: (f64, f64)| if p.0 == x { 0.0 } else { (p.1 - y) / (p.0 - x) }; let (l, r) = (i.checked_sub(1).map(|j| at(k, j)), (i + 1 < n).then(|| at(k, i + 1))); let (dl, dr) = reach(k, i); let most = if part > 0.34 { 5.0 * dl.min(dr) } else { f64::INFINITY }; let wide = |t: &str, d: f64| if auto(t) { d.clamp(-most, most) * 3.0 * part } else { d };
        let both = auto(&k[i].handle_left_type) && auto(&k[i].handle_right_type);
        let mean = match (l, r) { (Some(a), Some(b)) => (sl(a) + sl(b)) * 0.5, (Some(a), None) | (None, Some(a)) if linear || !both => sl(a), _ => 0.0 };
        let peak = matches!((l, r), (Some(a), Some(b)) if (a.1 - y) * (b.1 - y) >= 0.0);
        // Held back by a neighbour's value, AUTO_CLAMPED turns the handle opposite along with it, whatever its type.
        let top = |t: &str, own: Option<(f64, f64)>, d: f64| match own { Some(p) if t == "AUTO_CLAMPED" && !peak && d != 0.0 => (p.1 - y).abs() / wide(t, d), _ => f64::INFINITY }; let top = top(&k[i].handle_left_type, l, dl).min(top(&k[i].handle_right_type, r, dr));
        if mean.abs() > top { let s = mean.clamp(-top, top); let turn = |p: [f32; 2], t: &str, d: f64| { let d = if computed(t) { wide(t, d) } else { p[0] as f64 - x }; put(x + d, y + s * d) }; let q = &mut k[i]; q.handle_left = turn(q.handle_left, &q.handle_left_type, -dl); q.handle_right = turn(q.handle_right, &q.handle_right_type, dr); continue; }
        let slope = |t: &str, own: Option<(f64, f64)>, other: Option<(f64, f64)>| match t { "VECTOR" => Some(own.or(other).map_or(0.0, sl)), "AUTO_CLAMPED" if peak => Some(0.0), "AUTO" | "AUTO_CLAMPED" => Some(mean), _ => None };
        let (a, b) = (slope(&k[i].handle_left_type, l, r), slope(&k[i].handle_right_type, r, l)); let (dl, dr) = (wide(&k[i].handle_left_type, dl), wide(&k[i].handle_right_type, dr)); if let Some(s) = a { k[i].handle_left = put(x - dl, y - s * dl); } if let Some(s) = b { k[i].handle_right = put(x + dr, y + s * dr); }
    }
}
fn smooth(k: &mut [Keyframe], linear: bool) {
    let n = k.len(); local(k, linear, 1.0 / 3.0); align(k);
    // Keys whose slope is solved for: automatic on both sides, or at an end on the inner one; not peaks, which AUTO_CLAMPED keeps where they are.
    let clamped = |x: &Keyframe| x.handle_left_type == "AUTO_CLAMPED" || x.handle_right_type == "AUTO_CLAMPED";
    let member: Vec<bool> = k.iter().enumerate().map(|(i, x)| (i == 0 || auto(&x.handle_left_type)) && (i + 1 == n || auto(&x.handle_right_type)) && !(clamped(x) && i > 0 && i + 1 < n && (k[i - 1].value - x.value) as f64 * (k[i + 1].value - x.value) as f64 >= 0.0)).collect();
    // `free`: to be solved for; `lim`: the range that does not overshoot.
    let mut slope = vec![0.0; n]; let mut free = vec![false; n]; let mut lim = vec![(f64::NEG_INFINITY, f64::INFINITY); n];
    for i in 0..n {
        if !member[i] { continue; } let (x, y) = at(k, i); let sl = |p: (f64, f64)| if p.0 == x { 0.0 } else { (p.1 - y) / (p.0 - x) };
        let (l, r) = (i.checked_sub(1).map(|j| at(k, j)), (i + 1 < n).then(|| at(k, i + 1))); let both = auto(&k[i].handle_left_type) && auto(&k[i].handle_right_type);
        (slope[i], free[i]) = match (l, r) { (Some(a), Some(b)) => ((sl(a) + sl(b)) * 0.5, true), (Some(a), None) | (None, Some(a)) if linear || !both => (sl(a), true), _ => (0.0, false) };
        if clamped(&k[i]) {
            if let (Some(a), Some(b)) = (l, r) { let top = 3.0 * sl(a).abs().min(sl(b).abs()); lim[i] = if sl(a) > 0.0 { (0.0, top) } else { (-top, 0.0) }; slope[i] = slope[i].clamp(lim[i].0, lim[i].1); }
            else if let (Some(a), true) = (l.or(r), free[i]) { let top = 3.0 * sl(a); lim[i] = (top.min(0.0), top.max(0.0)); }
        }
    }
    // The handle of key o that faces key j: its reach along time and its rise. A handle too long for the span is cut as if
    // it shared the span with a handle of one third, and beside an AUTO_CLAMPED one it stays between the values of the two keys.
    let within = |v: f64, rise: f64| v.clamp(rise.min(0.0), rise.max(0.0));
    let facing = |k: &[Keyframe], o: usize, left: bool, h: f64| { let (x, y) = at(k, o); let p = if left { k[o].handle_right } else { k[o].handle_left }; let (a, b) = ((p[0] as f64 - x).abs(), p[1] as f64 - y); let f = (h / (a + h / 3.0)).min(1.0); let b = if clamped(&k[o]) { within(b * f, at(k, if left { o + 1 } else { o - 1 }).1 - y) } else { b * f }; (a * f, b) };
    let vector = |x: &Keyframe, left: bool| if left { x.handle_right_type == "VECTOR" } else { x.handle_left_type == "VECTOR" };
    // Slopes that keep the acceleration continuous across each free key, and zero at the ends and towards VECTOR handles.
    let mut i = 0;
    while i < n {
        if !free[i] { i += 1; continue; }
        let s = i; while i < n && free[i] { i += 1; } let e = i; let m = e - s; let mut pinned: Vec<Option<f64>> = vec![None; m];
        let (mut a, mut b, mut cc, mut d) = (vec![0.0; m], vec![1.0; m], vec![0.0; m], vec![0.0; m]);
        for j in s..e {
            let q = j - s; let mut diag = 0.0; let (x, y) = at(k, j);
            for (o, left) in [(j.checked_sub(1), true), ((j + 1 < n).then_some(j + 1), false)] {
                let Some(o) = o else { continue };
                let (xo, yo) = at(k, o); let h = (xo - x).abs(); if h == 0.0 { continue; } let rise = if left { y - yo } else { yo - y };
                if vector(&k[o], left) { diag += 1.5 / h; d[q] += 1.5 * rise / (h * h); }
                else if !member[o] { let (u, v) = facing(k, o, left, h); diag += 3.0 * (h - u) / (h * h); d[q] += 3.0 * (rise + if left { -v } else { v }) / (h * h); }
                else { diag += 2.0 / h; d[q] += 3.0 * rise / (h * h); if o < s || o >= e { d[q] -= slope[o] / h; } else if left { a[q] = 1.0 / h; } else { cc[q] = 1.0 / h; } }
            }
            if diag == 0.0 { d[q] = slope[j]; } else { b[q] = diag; }
        }
        // Keys outside their limits are held there; once their neighbours are, they may be let go again.
        for _ in 0..4 * m + 4 {
            let (mut b1, mut d1) = (b.clone(), d.clone()); let off = |x: &[f64], q: usize| if pinned[q].is_some() { 0.0 } else { x[q] };
            for q in 0..m { if let Some(p) = pinned[q] { b1[q] = 1.0; d1[q] = p; } if q > 0 { let w = off(&a, q) / b1[q - 1]; b1[q] -= w * off(&cc, q - 1); d1[q] -= w * d1[q - 1]; } }
            let mut v = vec![0.0; m]; for q in (0..m).rev() { v[q] = (d1[q] - if q + 1 < m { off(&cc, q) * v[q + 1] } else { 0.0 }) / b1[q]; }
            let next: Vec<Option<f64>> = (0..m).map(|q| { let (lo, hi) = lim[s + q]; let x = if pinned[q].is_none() { v[q] } else { (d[q] - if q > 0 { a[q] * v[q - 1] } else { 0.0 } - if q + 1 < m { cc[q] * v[q + 1] } else { 0.0 }) / b[q] }; (x < lo - 1e-12 || x > hi + 1e-12).then(|| x.clamp(lo, hi)) }).collect();
            let done = next == pinned; slope[s..e].copy_from_slice(&v); if done { break; } pinned = next;
        }
    }
    for i in (0..n).filter(|&i| member[i]) { let (x, y) = at(k, i); let (dl, dr) = reach(k, i); if auto(&k[i].handle_left_type) { k[i].handle_left = put(x - dl, y - slope[i] * dl); } if auto(&k[i].handle_right_type) { k[i].handle_right = put(x + dr, y + slope[i] * dr); } }
    align(k);
    // VECTOR handles point at the neighbour's handle that faces them, or at the neighbour when that is VECTOR as well.
    for i in 0..n {
        let (x, y) = at(k, i); let (dl, dr) = reach(k, i);
        let aim = |o: usize, left: bool| { let (xo, yo) = at(k, o); let h = (xo - x).abs(); let (a, b) = if vector(&k[o], left) { (0.0, 0.0) } else { facing(k, o, left, h) }; let run = if left { xo + a - x } else { xo - a - x }; let s = if run == 0.0 { 0.0 } else { (yo + b - y) / run }; let d = if left { -dl } else { dr }; if clamped(&k[i]) && d != 0.0 { within(s * d, yo - y) / d } else { s } };
        let v = |t: &str| t == "VECTOR"; let (tl, tr) = (k[i].handle_left_type.clone(), k[i].handle_right_type.clone());
        let mut l = (v(&tl) && i > 0).then(|| aim(i - 1, true)); let mut r = (v(&tr) && i + 1 < n).then(|| aim(i + 1, false));
        // Outside the ends there is nothing to aim at: go on from the inner side. An automatic inner handle there aims as well.
        if i == 0 && n > 1 && v(&tl) && auto(&tr) { r = Some(aim(1, false)); } if i > 0 && i + 1 == n && v(&tr) && auto(&tl) { l = Some(aim(i - 1, true)); }
        if i == 0 && n > 1 && computed(&tl) && (v(&tr) || v(&tl) && auto(&tr)) { l = r; } if i + 1 == n && n > 1 && computed(&tr) && (v(&tl) || v(&tr) && auto(&tl)) { r = l; }
        if let Some(l) = l { k[i].handle_left = put(x - dl, y - l * dl); } if let Some(r) = r { k[i].handle_right = put(x + dr, y + r * dr); }
        align(&mut k[i..=i]); // the next key sees it turned
    }
}
/// An ALIGNED handle beside one that was computed turns to continue it, keeping its length.
fn align(k: &mut [Keyframe]) {
    for x in k.iter_mut() {
        let p = [x.frame, x.value]; let turn = |own: [f32; 2], other: [f32; 2]| { let d = [(p[0] - other[0]) as f64, (p[1] - other[1]) as f64]; let l = d[0].hypot(d[1]); let r = ((own[0] - p[0]) as f64).hypot((own[1] - p[1]) as f64); if l == 0.0 { own } else { [(p[0] as f64 + d[0] / l * r) as f32, (p[1] as f64 + d[1] / l * r) as f32] } };
        if x.handle_left_type == "ALIGNED" && computed(&x.handle_right_type) { x.handle_left = turn(x.handle_left, x.handle_right); } else if x.handle_right_type == "ALIGNED" && (computed(&x.handle_left_type) || x.handle_left_type == "ALIGNED") { x.handle_right = turn(x.handle_right, x.handle_left); }
    }
}

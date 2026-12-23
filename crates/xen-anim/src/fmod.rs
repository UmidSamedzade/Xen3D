//! F-curve modifiers. Time modifiers act from the last to the first before the keys are read, value modifiers from the first to the last after.
use xen_core::{glam::Vec4, FCurve, FModifier, PropValue};
use std::{borrow::Cow, f64::consts::PI};

/// The modifiers in effect: plain `cycles` counts as a first CYCLES modifier with its default settings.
fn list(c: &FCurve) -> Cow<'_, [FModifier]> {
    if !c.cycles || c.modifiers.first().is_some_and(|m| m.kind == "CYCLES") { return Cow::Borrowed(&c.modifiers); }
    let mut v = vec![FModifier { kind: "CYCLES".into(), props: xen_core::PropBag::new("types/FModifier_CYCLES"), ..Default::default() }]; v.extend(c.modifiers.iter().cloned()); Cow::Owned(v)
}
/// CYCLES and SMOOTH read the keys themselves, so they count only at the head of the stack.
pub fn is_valid(kind: &str, index: usize) -> bool { index == 0 || !matches!(kind, "CYCLES" | "SMOOTH") }
/// Does the curve repeat without end on both sides, so that its automatic handles join up?
pub fn repeats(c: &FCurve) -> bool {
    match c.modifiers.first() { Some(m) if m.kind == "CYCLES" => { let p = &m.props; !m.mute && !p.bool("use_restricted_range") && !p.bool("use_influence") && ["before", "after"].iter().all(|s| p.str(&format!("mode_{s}")).starts_with("REPEAT") && p.i32(&format!("cycles_{s}")) == 0) } _ => c.cycles }
}
/// What the evaluation of these modifiers has to leave out, if anything.
pub fn unsupported(m: &[FModifier]) -> Option<&'static str> { m.iter().any(|m| !m.mute && m.kind == "NOISE" && m.props.bool("use_legacy_noise")).then_some("the legacy noise of the Noise F-curve modifier (switch use_legacy_noise off)") }

/// How strongly a modifier acts at `t`: 0 outside its range, less near its ends.
fn weight(m: &FModifier, t: f64) -> f64 {
    let p = &m.props; let f = |k: &str| p.f32(k) as f64; let mut w = if p.bool("use_influence") { f("influence") } else { 1.0 };
    if p.bool("use_restricted_range") {
        let (a, b, i, o) = (f("frame_start"), f("frame_end"), f("blend_in"), f("blend_out")); if t < a || t > b { return 0.0; }
        if i > 0.0 && t < a + i { w *= (t - a) / i; } else if o > 0.0 && t > b - o { w *= (b - t) / o; }
    } w
}
/// `raw` gives the value the keys alone have at a time.
pub fn apply(m: &[FModifier], keys: Option<(f64, f64, f64, f64)>, time: f64, raw: &dyn Fn(f64) -> f64) -> f64 {
    let mut t = time; let mut lift = 0.0; let on = |i: usize, m: &FModifier| !m.mute && is_valid(&m.kind, i);
    for (i, m) in m.iter().enumerate().rev() {
        if !on(i, m) || !matches!(m.kind.as_str(), "CYCLES" | "LIMITS" | "STEPPED") { continue; } let w = weight(m, t); if w == 0.0 { continue; } let p = &m.props; let f = |k: &str| p.f32(k) as f64;
        let new = match m.kind.as_str() {
            "CYCLES" => match keys { Some(k) => { let (n, l) = cycle(m, k, t); lift = l; n } None => t },
            "LIMITS" => { let mut n = t; if p.bool("use_min_x") { n = n.max(f("min_x")); } if p.bool("use_max_x") { n = n.min(f("max_x")); } n }
            _ => { if (p.bool("use_frame_start") && t < f("frame_start")) || (p.bool("use_frame_end") && t > f("frame_end")) { continue; } let (s, o) = (f("frame_step"), f("frame_offset")); if s > 0.0 { o + ((t - o) / s).trunc() * s } else { t } }
        };
        t += (new - t) * w;
    }
    let mut v = raw(t);
    for (i, m) in m.iter().enumerate() {
        if !on(i, m) { continue; } let w = weight(m, t); if w == 0.0 { continue; }
        let new = if m.kind == "CYCLES" { v += lift * w; continue } else { value(m, t, v, raw) }; v += (new - v) * w;
    } v
}
/// The time inside the keys' range, and what is added for cycles with offset. `keys`: first frame and value, last frame and value.
fn cycle(m: &FModifier, (a, ya, b, yb): (f64, f64, f64, f64), t: f64) -> (f64, f64) {
    let d = b - a; if d <= 0.0 || (a..=b).contains(&t) { return (t, 0.0); } let after = t > b; let (mode, most) = if after { (m.props.str("mode_after"), m.props.i32("cycles_after")) } else { (m.props.str("mode_before"), m.props.i32("cycles_before")) };
    let k = if after { ((t - b) / d).ceil() } else { ((a - t) / d).ceil() }; if mode == "NONE" || (most > 0 && k > most as f64) { return (t, 0.0); }
    // The last key is the first of the next round, except where a round ends going forward.
    let r = (t - a).rem_euclid(d); let n = if r == 0.0 && after { b } else { a + r };
    match mode { "MIRROR" if k as i64 % 2 == 1 => (a + b - n, 0.0), "REPEAT_OFFSET" => (n, (yb - ya) * if after { k } else { -k }), _ => (n, 0.0) }
}
fn value(m: &FModifier, t: f64, v: f64, raw: &dyn Fn(f64) -> f64) -> f64 {
    let p = &m.props; let f = |k: &str| p.f32(k) as f64;
    match m.kind.as_str() {
        "GENERATOR" => {
            let c = p.get("coefficients").and_then(PropValue::as_floats).unwrap_or(&[]); let at = |i: usize| c.get(i).copied().unwrap_or(0.0); let n = p.i32("poly_order").max(0) as usize;
            let x = if p.str("mode") == "POLYNOMIAL_FACTORISED" { (0..n).map(|i| at(2 * i) * t + at(2 * i + 1)).product() } else { (0..=n).rev().fold(0.0, |s, i| s * t + at(i)) }; if p.bool("use_additive") { v + x } else { x }
        }
        "FNGENERATOR" => {
            let x = f("phase_multiplier") * t + f("phase_offset"); let add = p.bool("use_additive");
            let y = match p.str("function_type") { "SIN" => Some(x.sin()), "COS" => Some(x.cos()), "TAN" => (((x - PI / 2.0) / PI).fract().abs() > 1e-9).then(|| x.tan()), "SQRT" => (x > 0.0).then(|| x.sqrt()), "LN" => (x > 1.0).then(|| x.ln()), _ => Some(if x.abs() >= 1e-4 { (PI * x).sin() / (PI * x) } else { 1.0 }) };
            match y { Some(y) => { let y = f("amplitude") * y + f("value_offset"); if add { v + y } else { y } } None => if add { v } else { 0.0 } }
        }
        "ENVELOPE" => {
            let q = &m.points; let (Some(a), Some(b)) = (q.first(), q.last()) else { return v }; let i = q.partition_point(|x| x[0] as f64 <= t);
            let [lo, hi] = if i == 0 { [a[1] as f64, a[2] as f64] } else if i == q.len() { [b[1] as f64, b[2] as f64] } else { let (a, b) = (&q[i - 1], &q[i]); let u = (t - a[0] as f64) / (b[0] - a[0]) as f64; [1, 2].map(|k| a[k] as f64 * (1.0 - u) + b[k] as f64 * u) };
            let (r, n, x) = (f("reference_value"), f("default_min"), f("default_max")); if x == n { return v; } lo + (v - (r + n)) / (x - n) * (hi - lo)
        }
        "LIMITS" => { let mut v = v; if p.bool("use_min_y") { v = v.max(f("min_y")); } if p.bool("use_max_y") { v = v.min(f("max_y")); } v }
        "NOISE" => {
            if p.bool("use_legacy_noise") { return v; } let s = f("scale"); let x = (t - f("offset")) / if s == 0.0 { 0.01 } else { s } + 0.618034;
            let n = xen_shade::generated::noise_fbm(Vec4::new(x as f32, p.f32("phase"), 0.0, 0.0), 2, p.i32("depth") as f32, p.f32("roughness"), p.f32("lacunarity"), true) as f64; let k = f("strength");
            match p.str("blend_type") { "ADD" => v + n * k, "SUBTRACT" => v - n * k, "MULTIPLY" => v * n * k, _ => v + (n - 0.5) * k }
        }
        "SMOOTH" => { let w = p.i32("filter_width").max(0); let s = f("sigma") * w as f64; if s <= 0.0 { return v; } let (mut a, mut b) = (0.0, 0.0); for i in -w..=w { let g = (-0.5 * (i as f64 / s).powi(2)).exp(); a += g * raw(t + i as f64); b += g; } a / b }
        _ => v,
    }
}
pub(crate) fn curve(c: &FCurve, t: f64, raw: &dyn Fn(f64) -> f64) -> f64 { let l = list(c); let ends = c.keys.first().zip(c.keys.last()).map(|(a, b)| (a.frame as f64, a.value as f64, b.frame as f64, b.value as f64)); apply(&l, ends, t, raw) }

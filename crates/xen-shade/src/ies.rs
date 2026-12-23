//! Light distributions of lamps in IES files (LM-63). The layout of the angles was measured in Blender 5.2; the lookup is in nodes.wgsl.
use xen_core::{Result, XenError};

/// Candela to what a lamp of 1 W shows: 4 pi / 177.83 lm/W.
const SCALE: f64 = 0.0706650768394;
type Grid = Vec<Vec<f64>>;
/// Angles and rows continued the other way round: from the last row on, or before the first one.
fn after(a: &[f64], v: &Grid) -> (Vec<f64>, Grid) { let n = a.len(); let top = 2.0 * a[n - 1]; (a.iter().copied().chain(a[..n - 1].iter().rev().map(|x| top - x)).collect(), v.iter().chain(v[..n - 1].iter().rev()).cloned().collect()) }
fn before(a: &[f64], v: &Grid) -> (Vec<f64>, Grid) { let low = 2.0 * a[0]; (a[1..].iter().rev().map(|x| low - x).chain(a.iter().copied()).collect(), v[1..].iter().rev().chain(v.iter()).cloned().collect()) }
fn turned(v: &Grid) -> Grid { (0..v[0].len()).map(|j| v.iter().map(|r| r[j]).collect()).collect() }

/// Number of angles around and down, the angles in radians, and the light for each, one turn's row after the other.
pub fn table(text: &str) -> Result<Vec<f32>> {
    let bad = |m: &str| XenError::invalid(format!("IES file: {m}")); let at = text.find("TILT=").ok_or_else(|| bad("no line TILT="))?; let (tilt, rest) = text[at + 5..].split_once('\n').ok_or_else(|| bad("it ends after TILT="))?;
    let mut num = rest.split(|c: char| c.is_whitespace() || c == ',').filter(|s| !s.is_empty()).map(|s| s.parse::<f64>().ok().filter(|x| x.is_finite())); let mut next = || num.next().flatten().ok_or_else(|| bad("a number is missing or wrong"));
    match tilt.trim() { "NONE" => {} "INCLUDE" => { next()?; let n = next()?; for _ in 0..2 * n.clamp(0.0, 1e6) as usize { next()?; } } t => return Err(XenError::unsupported(format!("IES file with its tilt in another file ({t})"))) }
    next()?; next()?; let mut k = next()?; let (nv, nh, kind) = (next()?, next()?, next()?); if !(2.0..=1e5).contains(&nv) || !(1.0..=1e5).contains(&nh) || nv * nh > 1e7 { return Err(bad("wrong number of angles")); } for _ in 0..4 { next()?; } k *= next()?; k *= next()?; next()?; let (nv, nh) = (nv as usize, nh as usize);
    let mut v = (0..nv).map(|_| next()).collect::<Result<Vec<_>>>()?; let mut h = (0..nh).map(|_| next()).collect::<Result<Vec<_>>>()?; let mut c = (0..nh).map(|_| (0..nv).map(|_| next().map(|x| x * k * SCALE)).collect()).collect::<Result<Grid>>()?;
    if [&v, &h].iter().any(|a| a.windows(2).any(|w| w[1] <= w[0])) { return Err(bad("the angles do not rise")); }
    let last = |a: &[f64]| a[a.len() - 1]; let span = |a: &[f64]| (a[0], last(a));
    match kind as i32 {
        1 => {
            if h[0] == 90.0 { for x in &mut h { *x -= 90.0; } } if h[0] != 0.0 { return Err(bad("the angles around start neither at 0 nor at 90 degrees")); }
            if h.len() == 1 { h = vec![0.0, 360.0]; c = vec![c[0].clone(); 2]; } for full in [90.0, 180.0] { if last(&h) == full { (h, c) = after(&h, &c); } }
            // Some files leave out the last turn, which is the first one.
            if last(&h) < 360.0 && h.len() > 1 && (360.0 - last(&h) - (h[1] - h[0])).abs() < 1.0 { h.push(360.0); c.push(c[0].clone()); } if last(&h) != 360.0 { return Err(bad("the angles around end at none of 0, 90, 180 and 360 degrees")); }
        }
        // Both have the axis across: type B is turned so that its planes go around.
        2 => {
            c = turned(&c); std::mem::swap(&mut h, &mut v); for w in [&h, &v] { if !matches!(span(w), (0.0, 90.0) | (-90.0, 90.0)) { return Err(bad("type B needs angles up to 90 degrees from 0 or -90")); } }
            if h[0] == 0.0 { (h, c) = before(&h, &c); } if v[0] == 0.0 { let (a, b) = before(&v, &turned(&c)); v = a; c = turned(&b); } for x in h.iter_mut().chain(&mut v) { *x += 90.0; }
        }
        3 => {
            if !matches!(span(&h), (0.0, 90.0) | (-90.0, 90.0)) || span(&v).0 < -90.0 || span(&v).1 > 90.0 { return Err(bad("type A needs angles up to 90 degrees")); } if h[0] == 0.0 { (h, c) = before(&h, &c); } for x in &mut h { *x += 180.0; } for x in &mut v { *x += 90.0; }
        }
        _ => return Err(bad("unknown kind of photometry")),
    }
    if h.len() < 2 { return Err(bad("wrong number of angles")); }
    Ok([h.len() as f32, v.len() as f32].into_iter().chain(h.iter().chain(&v).map(|x| x.to_radians() as f32)).chain(c.iter().flatten().map(|x| *x as f32)).collect())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn quarter_is_mirrored_twice() {
        let t = table("IESNA\nTILT=NONE\n1 1000 2 3 2 1 2 0 0 0\n1 .5 100\n0 90 180\n0 90\n1000 700 100\n400 300 200\n").unwrap(); assert_eq!(&t[..2], &[5.0, 3.0]); assert!((t[6] - std::f32::consts::TAU).abs() < 1e-6); let row = |i: usize| t[10 + 3 * i] / 0.070665076;
        for (i, w) in [1000.0, 400.0, 1000.0, 400.0, 1000.0].into_iter().enumerate() { assert!((row(i) - w).abs() < 1e-2, "{i}: {}", row(i)); }
        for s in ["", "TILT=NONE\n1 2", "TILT=NONE\n1 1 1 3 1 1 2 0 0 0 1 1 1 0 90 80 0 1 1 1"] { assert!(table(s).is_err()); }
    }
}

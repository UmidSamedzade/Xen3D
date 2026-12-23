//! Thinning keys: the key whose loss changes the curve least goes first, and the handles beside it grow to fill in.
use std::{cmp::Reverse, collections::BinaryHeap};
type P = [f64; 2];
fn sub(a: P, b: P) -> P { [a[0] - b[0], a[1] - b[1]] }
fn add(a: P, b: P, k: f64) -> P { [a[0] + b[0] * k, a[1] + b[1] * k] }
fn dot(a: P, b: P) -> f64 { a[0] * b[0] + a[1] * b[1] }
fn unit(a: P) -> P { let l = dot(a, a).sqrt(); if l > 1e-12 { [a[0] / l, a[1] / l] } else { [0.0; 2] } }
fn bez(p: [P; 4], u: f64) -> P { let v = 1.0 - u; let w = [v * v * v, 3.0 * u * v * v, 3.0 * u * u * v, u * u * u]; [0, 1].map(|i| (0..4).map(|k| p[k][i] * w[k]).sum()) }
const STEPS: usize = 8;

/// The cubic from `a` to `b` leaving along `da` and arriving along `db` that lies nearest to `pts`, and how far off it is at most.
fn fit(a: P, b: P, da: P, db: P, pts: &[P]) -> ([P; 4], f64) {
    let far = |c: [P; 4], u: &[f64]| pts.iter().zip(u).map(|(p, u)| { let d = sub(bez(c, *u), *p); dot(d, d) }).fold(0.0, f64::max).sqrt();
    let mut u: Vec<f64> = Vec::with_capacity(pts.len()); let mut l = 0.0; let mut q = a; for p in pts { let d = sub(*p, q); l += dot(d, d).sqrt(); u.push(l); q = *p; } let d = sub(b, q); l += dot(d, d).sqrt(); if l > 0.0 { u.iter_mut().for_each(|x| *x /= l); }
    let third = dot(sub(b, a), sub(b, a)).sqrt() / 3.0; let mut best = ([a, add(a, da, third), add(b, db, third), b], f64::INFINITY);
    for _ in 0..5 {
        let (mut c, mut x) = ([[0.0; 2]; 2], [0.0; 2]);
        for (p, &u) in pts.iter().zip(&u) {
            let v = 1.0 - u; let (b0, b1, b2, b3) = (v * v * v, 3.0 * u * v * v, 3.0 * u * u * v, u * u * u); let (m, n) = ([da[0] * b1, da[1] * b1], [db[0] * b2, db[1] * b2]);
            let r = [0, 1].map(|i| p[i] - a[i] * (b0 + b1) - b[i] * (b2 + b3)); c[0][0] += dot(m, m); c[0][1] += dot(m, n); c[1][1] += dot(n, n); x[0] += dot(m, r); x[1] += dot(n, r);
        }
        let det = c[0][0] * c[1][1] - c[0][1] * c[0][1]; let (mut s, mut t) = if det.abs() > 1e-12 { ((x[0] * c[1][1] - x[1] * c[0][1]) / det, (x[1] * c[0][0] - x[0] * c[0][1]) / det) } else { (third, third) };
        if s < 1e-6 || t < 1e-6 { (s, t) = (third, third); } let now = [a, add(a, da, s), add(b, db, t), b]; let e = far(now, &u); if e < best.1 { best = (now, e); }
        // Each point's place on the curve moves to where the curve is nearest.
        for (p, u) in pts.iter().zip(&mut u) { let v = 1.0 - *u; let d = sub(bez(now, *u), *p); let d1 = [0, 1].map(|i| 3.0 * (v * v * (now[1][i] - now[0][i]) + 2.0 * v * *u * (now[2][i] - now[1][i]) + *u * *u * (now[3][i] - now[2][i]))); let d2 = [0, 1].map(|i| 6.0 * (v * (now[2][i] - 2.0 * now[1][i] + now[0][i]) + *u * (now[3][i] - 2.0 * now[2][i] + now[1][i]))); let q = dot(d1, d1) + dot(d, d2); if q.abs() > 1e-12 { *u = (*u - dot(d, d1) / q).clamp(0.0, 1.0); } }
    } best
}
#[derive(PartialEq)]
struct Cost(f64);
impl Eq for Cost {}
impl PartialOrd for Cost { fn partial_cmp(&self, o: &Self) -> Option<std::cmp::Ordering> { Some(self.cmp(o)) } }
impl Ord for Cost { fn cmp(&self, o: &Self) -> std::cmp::Ordering { self.0.total_cmp(&o.0) } }

/// `keys` are point, left handle, right handle. Gives the kept keys' numbers and handles; the first and last always stay.
pub fn decimate(keys: &[[f64; 6]], most: usize, error: f64) -> Vec<(usize, P, P)> {
    let n = keys.len(); let at = |i: usize| -> P { [keys[i][0], keys[i][1]] }; let mut left: Vec<P> = keys.iter().map(|k| [k[2], k[3]]).collect(); let mut right: Vec<P> = keys.iter().map(|k| [k[4], k[5]]).collect();
    if n < 3 { return (0..n).map(|i| (i, left[i], right[i])).collect(); }
    let dl: Vec<P> = (0..n).map(|i| unit(sub(left[i], at(i)))).collect(); let dr: Vec<P> = (0..n).map(|i| unit(sub(right[i], at(i)))).collect();
    // The curve as it was, `STEPS` points a stretch.
    let pts: Vec<P> = (0..n - 1).flat_map(|i| { let c = [at(i), right[i], left[i + 1], at(i + 1)]; (0..STEPS).map(move |k| bez(c, k as f64 / STEPS as f64)) }).collect(); let try_ = |a: usize, b: usize| fit(at(a), at(b), dr[a], dl[b], &pts[a * STEPS + 1..b * STEPS]);
    let mut prev: Vec<usize> = (0..n).map(|i| i.saturating_sub(1)).collect(); let mut next: Vec<usize> = (0..n).map(|i| i + 1).collect(); let mut gone = vec![false; n]; let mut age = vec![0u32; n];
    let mut heap: BinaryHeap<Reverse<(Cost, usize, u32)>> = (1..n - 1).map(|i| Reverse((Cost(try_(i - 1, i + 1).1), i, 0))).collect(); let mut left_to_go = most;
    while left_to_go > 0 && let Some(Reverse((Cost(e), i, a))) = heap.pop() {
        if gone[i] || age[i] != a { continue; } if e > error { break; } let (p, q) = (prev[i], next[i]); let c = try_(p, q).0; right[p] = c[1]; left[q] = c[2]; gone[i] = true; next[p] = q; prev[q] = p; left_to_go -= 1;
        for k in [p, q] { if k > 0 && k < n - 1 { age[k] += 1; heap.push(Reverse((Cost(try_(prev[k], next[k]).1), k, age[k]))); } }
    }
    (0..n).filter(|i| !gone[*i]).map(|i| (i, left[i], right[i])).collect()
}
#[cfg(test)]
mod tests {
    #[test]
    fn a_split_cubic_loses_nothing() {
        // One cubic cut into eight pieces: seven keys can go and the handles come back.
        let c = [[0.0, 0.0], [3.0, 5.0], [7.0, -4.0], [10.0, 2.0]]; let n = 8; let mut keys = vec![];
        for i in 0..=n { let u = i as f64 / n as f64; let v = 1.0 - u; let p = super::bez(c, u); let d = [0, 1].map(|k| v * v * (c[1][k] - c[0][k]) + 2.0 * u * v * (c[2][k] - c[1][k]) + u * u * (c[3][k] - c[2][k])); let h = 1.0 / n as f64; keys.push([p[0], p[1], p[0] - d[0] * h, p[1] - d[1] * h, p[0] + d[0] * h, p[1] + d[1] * h]); }
        let r = super::decimate(&keys, usize::MAX, 0.01); assert_eq!(r.len(), 2); assert!((r[0].2[0] - 3.0).abs() < 0.05 && (r[0].2[1] - 5.0).abs() < 0.05 && (r[1].1[1] + 4.0).abs() < 0.05, "{r:?}");
        assert_eq!(super::decimate(&keys, 3, f64::INFINITY).len(), 6);
    }
}

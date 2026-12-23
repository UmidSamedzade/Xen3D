//! Positions, directions and radii along a curve, for paths.
use crate::constraint::track_axes;
use xen_core::{glam::{DMat3, DQuat}, Curve, DVec3, Result, Spline, XenError};

#[derive(Clone, Copy, Debug)]
pub struct PathPoint { pub position: DVec3, pub tangent: DVec3, pub up: DVec3, pub radius: f64 }
/// The first spline of a curve, by arc length.
pub struct Path { pts: Vec<PathPoint>, len: Vec<f64>, pub cyclic: bool }

/// The box around the points of a curve, each as large as its radius.
pub fn bounds(c: &Curve) -> (DVec3, DVec3) {
    let (mut lo, mut hi) = (DVec3::INFINITY, DVec3::NEG_INFINITY); let mut take = |p: DVec3, r: f64| { lo = lo.min(p - DVec3::splat(r)); hi = hi.max(p + DVec3::splat(r)); };
    for s in &c.splines { for p in &s.points { let r = p.radius as f64; take(p.co.as_dvec3(), r); } }
    if lo.x <= hi.x { (lo, hi) } else { (DVec3::ZERO, DVec3::ZERO) }
}
/// (position, radius, tilt) at the curve's own resolution; a cyclic spline does not repeat its first point.
pub fn sample(s: &Spline) -> Vec<(DVec3, f64, f64)> {
    let p = &s.points; let n = p.len(); let own = |i: usize| (p[i].co.as_dvec3(), p[i].radius as f64, p[i].tilt as f64); let res = s.resolution.max(1) as usize; let mut o = vec![];
    if n < 2 || s.kind == "POLY" { return (0..n).map(own).collect(); }
    if s.kind == "BEZIER" {
        for i in 0..if s.cyclic { n } else { n - 1 } {
            // Paths over a closed spline start at its last point.
            let i = if s.cyclic { (i + n - 1) % n } else { i }; let (a, b) = (&p[i], &p[(i + 1) % n]); let (c0, c1, c2, c3) = (a.co.as_dvec3(), a.handle_right.as_dvec3(), b.handle_left.as_dvec3(), b.co.as_dvec3());
            let steps = if a.handle_right_type == "VECTOR" && b.handle_left_type == "VECTOR" { 1 } else { res };
            for k in 0..steps { let t = k as f64 / steps as f64; let r = 1.0 - t; o.push((c0 * (r * r * r) + c1 * (3.0 * r * r * t) + c2 * (3.0 * r * t * t) + c3 * (t * t * t), a.radius as f64 * r + b.radius as f64 * t, a.tilt as f64 * r + b.tilt as f64 * t)); }
        }
        if !s.cyclic { o.push(own(n - 1)); } return o;
    }
    let c = Nurbs::new(s); let count = if s.cyclic { res * n } else { res * (n - 1) }.max(2); let steps = (if s.cyclic { count } else { count - 1 }).max(1);
    (0..count).filter_map(|j| c.at(c.from + (c.to - c.from) * j as f64 / steps as f64)).collect()
}
/// Directions at the two ends of an open spline; None: those of the sampled line.
fn end_dirs(s: &Spline) -> Option<(DVec3, DVec3)> {
    let p = &s.points; let n = p.len(); if s.cyclic || n < 2 { return None; }
    match s.kind.as_str() {
        "BEZIER" => Some(((p[0].handle_right - p[0].co).as_dvec3(), (p[n - 1].co - p[n - 1].handle_left).as_dvec3())),
        "NURBS" => Some(((p[1].co - p[0].co).as_dvec3(), (p[n - 1].co - p[n - 2].co).as_dvec3())),
        _ => None,
    }
}
/// Cox-de Boor over a uniform knot vector, with repeated ends when the spline reaches them.
struct Nurbs<'a> { s: &'a Spline, k: usize, total: usize, knots: Vec<f64>, from: f64, to: f64 }
impl<'a> Nurbs<'a> {
    fn new(s: &'a Spline) -> Self {
        let n = s.points.len(); let k = (s.order.max(2) as usize).min(n); let ends = s.use_endpoint; // Closed and clamped: the first point once more at the end.
        let total = if !s.cyclic { n } else if ends { n + 1 } else { n + k - 1 }; let bezier = s.use_bezier && !s.cyclic; let (head, inner) = (if ends { k } else if bezier { k / 2 + 1 } else { 1 }, if bezier { k - 1 } else { 1 });
        let (mut knots, mut v, mut left) = (Vec::with_capacity(total + k), 0.0, head); for i in 0..total + k { knots.push(v); left -= 1; if left == 0 { left = inner; if !ends || i < total { v += 1.0; } } }
        let (from, to) = (knots[k - 1], knots[total]); Self { s, k, total, knots, from, to }
    }
    fn at(&self, t: f64) -> Option<(DVec3, f64, f64)> {
        let (knots, total, p) = (&self.knots, self.total, &self.s.points); let t = t.min(self.to); let mut b: Vec<f64> = (0..total + self.k - 1).map(|i| (knots[i] <= t && t < knots[i + 1]) as u8 as f64).collect();
        if t >= self.to && let Some(i) = (0..total).rev().find(|&i| knots[i] < knots[i + 1]) { b.fill(0.0); b[i] = 1.0; }
        for d in 1..self.k { for i in 0..total + self.k - 1 - d { let (a, c) = (knots[i + d] - knots[i], knots[i + d + 1] - knots[i + 1]); b[i] = if a > 0.0 { (t - knots[i]) / a * b[i] } else { 0.0 } + if c > 0.0 { (knots[i + d + 1] - t) / c * b[i + 1] } else { 0.0 }; } }
        let (mut q, mut r, mut l, mut w) = (DVec3::ZERO, 0.0, 0.0, 0.0); for (i, f) in b.iter().enumerate().take(total) { let x = &p[i % p.len()]; let f = f * x.w as f64; q += x.co.as_dvec3() * f; r += x.radius as f64 * f; l += x.tilt as f64 * f; w += f; } (w != 0.0).then(|| (q / w, r / w, l / w))
    }
}

impl Path {
    pub fn new(c: &Curve) -> Result<Self> {
        let s = c.splines.first().filter(|s| s.points.len() > 1).ok_or_else(|| XenError::invalid(format!("curve '{}' has no spline with two points to follow", c.name)))?; if s.kind == "NURBS" && s.cyclic && s.use_bezier { return Err(XenError::unsupported(format!("following curve '{}': a closed NURBS spline with Bezier knots", c.name))); } let raw = sample(s); let n = raw.len(); let cyc = s.cyclic;
        let near = |i: usize, d: isize| -> usize { let j = i as isize + d; if cyc { j.rem_euclid(n as isize) as usize } else { j.clamp(0, n as isize - 1) as usize } };
        let mut dir: Vec<DVec3> = (0..n).map(|i| { let (a, b) = ((raw[i].0 - raw[near(i, -1)].0).normalize_or_zero(), (raw[near(i, 1)].0 - raw[i].0).normalize_or_zero()); (a + b).try_normalize().unwrap_or(if b != DVec3::ZERO { b } else { a }) }).collect();
        if let Some((a, b)) = end_dirs(s) { dir[0] = a.normalize_or(dir[0]); dir[n - 1] = b.normalize_or(dir[n - 1]); }
        // Carry the up direction along with the least twist. A closed curve starts at its last point, and spreads what is left over
        // when it comes round evenly over the points, the first included.
        let start = if cyc { n - 1 } else { 0 }; let mut up = vec![DVec3::ZERO; n]; let mut u = if dir[start].cross(DVec3::Z).length() < 1e-6 { DVec3::Y } else { track_axes(dir[start], DVec3::Z, 1, 2, 1.0).z_axis }; up[start] = u;
        let carry = |u: DVec3, i: usize, j: usize| { let v = crate::math::arc(dir[i], dir[j]) * u; (v - dir[j] * v.dot(dir[j])).normalize_or(dir[j].any_orthonormal_vector()) };
        for k in 1..n { let (i, j) = ((start + k - 1) % n, (start + k) % n); u = carry(u, i, j); up[j] = u; }
        if cyc && n > 2 { let e = carry(u, (start + n - 1) % n, start); let a = e.cross(up[start]).dot(dir[start]).atan2(e.dot(up[start])); for k in 0..n { let j = (start + k) % n; up[j] = DMat3::from_axis_angle(dir[j], a * (k + 1) as f64 / n as f64) * up[j]; } }
        let mut pts: Vec<PathPoint> = raw.iter().enumerate().map(|(i, r)| PathPoint { position: r.0, tangent: dir[i], up: if r.2 != 0.0 { DMat3::from_axis_angle(dir[i], r.2) * up[i] } else { up[i] }, radius: r.1 }).collect(); if cyc { pts.push(pts[0]); }
        let mut len = vec![0.0; pts.len()]; for i in 1..pts.len() { len[i] = len[i - 1] + pts[i].position.distance(pts[i - 1].position); } Ok(Self { pts, len, cyclic: cyc })
    }
    pub fn length(&self) -> f64 { self.len.last().copied().unwrap_or(0.0) }
    /// `u`: 0 to 1 by length; a cyclic path wraps.
    pub fn at(&self, u: f64) -> PathPoint {
        let u = if self.cyclic { if (0.0..=1.0).contains(&u) { u } else { u.rem_euclid(1.0) } } else { u.clamp(0.0, 1.0) }; let d = u * self.length(); let i = self.len.partition_point(|x| *x < d).clamp(1, self.len.len() - 1); let s = self.len[i] - self.len[i - 1]; let t = if s > 0.0 { (d - self.len[i - 1]) / s } else { 0.0 };
        let (a, b) = (&self.pts[i - 1], &self.pts[i]); let turn = |p: &PathPoint| DQuat::from_mat3(&DMat3::from_cols(p.tangent.cross(p.up), p.tangent, p.up)); let q = turn(a).slerp(turn(b), t);
        PathPoint { position: a.position.lerp(b.position, t), tangent: q * DVec3::Y, up: q * DVec3::Z, radius: a.radius + (b.radius - a.radius) * t }
    }
}

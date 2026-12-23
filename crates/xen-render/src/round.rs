//! Round things without triangles: points as spheres, and hair with a round section. The curve test subdivides into cylinders and
//! polishes the hit with Newton's method (Embree's way, by way of Cycles' kernel/geom/curve_intersect.h, Apache-2.0).
use crate::bvh::*;
use glam::{Vec3, Vec4};

/// Spheres of a point cloud: centre and radius.
pub struct Balls { pub at: Vec<Vec4>, pub bvh: Bvh }
impl Balls {
    pub fn new(at: Vec<Vec4>) -> Self { let b: Vec<Aabb> = at.iter().map(|p| { let r = p.w.abs(); if p.is_finite() && r > 0.0 { Aabb { lo: p.truncate() - r, hi: p.truncate() + r } } else { Aabb::EMPTY } }).collect(); Self { bvh: Bvh::boxes(&b), at } }
    /// Only the front counts, as in Cycles.
    #[inline] pub fn test(&self, i: u32, r: &Ray, tmax: f32) -> Option<RawHit> {
        let p = self.at[i as usize]; let k = 1.0 / r.d.length_squared(); let c = p.truncate() - r.o; let m = c.dot(r.d) * k; let l2 = (c - r.d * m).length_squared(); let r2 = p.w * p.w; if l2.partial_cmp(&r2).is_none_or(|o| o.is_gt()) { return None; }
        let t = m - ((r2 - l2) * k).sqrt(); (t >= r.tmin && t <= tmax).then_some(RawHit { t, u: 0.0, v: 0.0, prim: i })
    }
}
fn second(c: &[Vec4; 4], t: f32) -> Vec4 { 0.5 * (c[0] * (4.0 - 6.0 * t) + c[1] * (18.0 * t - 10.0) + c[2] * (8.0 - 18.0 * t) + c[3] * (6.0 * t - 2.0)) }
/// Where a ray from the origin is inside the endless cylinder, and how far along the axis it enters and leaves.
fn cylinder(a: Vec3, b: Vec3, r: f32, d: Vec3) -> Option<[f32; 4]> {
    let l = 1.0 / (b - a).length(); let p = (b - a) * l; let (dd, dz, oz) = (d.length_squared(), p.dot(d), -p.dot(a)); let k = dd - dz * dz; let h = 2.0 * (-d.dot(a) - dz * oz); let c = a.length_squared() - oz * oz - r * r; let q = h * h - 4.0 * k * c; if q.is_nan() || q < 0.0 { return None; }
    if k.abs() < 16.0 * f32::EPSILON * dd.abs().max(dz * dz) { return (c <= 0.0).then_some([f32::MIN, f32::MAX, 0.0, 0.0]); } let (q, k) = (q.sqrt(), 0.5 / k); let (s, t) = ((-h - q) * k, (-h + q) * k); Some([s, t, (s * dz + oz) * l, (t * dz + oz) * l])
}
/// The range of a ray from the origin that lies in front of a plane.
fn half(p: Vec3, n: Vec3, d: Vec3) -> (f32, f32) { let k = d.dot(n); let none = k.abs() < 1e-18; let t = p.dot(n) / k; (if none || k < 0.0 { f32::MIN } else { t }, if none || k > 0.0 { f32::MAX } else { t }) }
fn from_line(p: Vec3, q: Vec3) -> f32 { let n = p.cross(q); n.length_squared() / q.length_squared().max(1e-38) }
fn polish(d: Vec3, r: &Ray, tmax: &mut f32, dt: f32, c: &[Vec4; 4], mut u: f32, mut t: f32) -> Option<(f32, f32)> {
    let ld = d.length(); let big = c.iter().fold(0.0f32, |m, p| m.max(p.abs().max_element())); let top = c.iter().fold(0.0f32, |m, p| m.max(p.w)); let e = 16.0 * f32::EPSILON; let ep = e * big;
    for _ in 0..5 {
        let q = d * t; let eq = e * ld * t; let (p4, d4, dd) = (catmull(c, u), catmull_d(c, u), second(c, u).truncate()); let (p, dp) = (p4.truncate(), d4.truncate()); let x = q - p; let lx = x.length(); let ex = eq.max(ep);
        let n2 = dp.length_squared(); let dir = dp / n2.sqrt(); let turn = (dd * n2 - dp * dp.dot(dd)) / (n2 * n2.sqrt()); let f = x.dot(dir); let ef = lx * ep + ex + ep / n2.sqrt() * (1.0 + lx); let (fu, ft) = (x.dot(turn) - dp.dot(dir), d.dot(dir));
        let k = x.length_squared() - f * f; let (ku, kt) = (-x.dot(dp) - f * fu, x.dot(d) - f * ft); let i = 1.0 / k.sqrt(); let g = k.sqrt() - p4.w; let eg = ex + ef + e * top; let (gu, gt) = (ku * i - d4.w, kt * i);
        let det = 1.0 / (fu * gt - gu * ft); u -= (gt * f - ft * g) * det; t -= (fu * g - gu * f) * det;
        if f.abs() < ef && g.abs() < eg {
            t += dt; if !(t >= r.tmin && t <= *tmax) || !(0.0..=1.0).contains(&u) { return None; } let o = x.normalize(); let ng = dp.cross(o).cross(o * d4.w + dp); if d.dot(ng) > 0.0 { return None; } *tmax = t; return Some((t, u));
        }
    } None
}
/// Ray against a segment with a round section: distance and place along it.
pub fn thick(r: &Ray, mut tmax: f32, s: &Segment) -> Option<(f32, f32, f32)> {
    let d = r.d; let mid = (s.0[0] + s.0[1] + s.0[2] + s.0[3]).truncate() * 0.25; let dt = (mid - r.o).dot(d) / d.length_squared(); let to = (r.o + d * dt).extend(0.0); let c = s.0.map(|p| p - to);
    const STEPS: usize = 2; const DEEP: usize = 4; let mut stack = [(0.0f32, 0.0f32, 0usize); DEEP]; let mut depth = 0; let mut best = None; let (mut u0, mut u1, mut i) = (0.0f32, 1.0f32, 0usize);
    loop {
        while i < STEPS {
            let step = i as f32 / STEPS as f32; i += 1; let span = u1 - u0; let (v0, v1) = (u0 + span * step, u0 + span * (step + 1.0 / STEPS as f32)); let k = span / (3 * STEPS) as f32;
            let (p0, p3) = (catmull(&c, v0), catmull(&c, v1)); let (d0, d3) = (catmull_d(&c, v0) * k, catmull_d(&c, v1) * k); let (p1, p2) = (p0 + d0, p3 - d3); let axis = (p3 - p0).truncate(); let off = from_line(d0.truncate(), axis).max(from_line(d3.truncate(), axis)).sqrt();
            let outer = (p0.w.max(p1.w).max(p2.w.max(p3.w)) + off) * (1.0 + 2.0 * f32::EPSILON); let inner = ((p0.w.min(p1.w).min(p2.w.min(p3.w)) - off) * (1.0 - 2.0 * f32::EPSILON)).max(0.0); let (a, b) = (p0.truncate(), p3.truncate());
            let Some(o) = cylinder(a, b, outer, d) else { continue }; let (h0, h1) = (half(a, d0.truncate(), d), half(b, -d3.truncate(), d)); let (lo, hi) = ((r.tmin - dt).max(o[0]).max(h0.0).max(h1.0), (tmax - dt).min(o[1]).min(h0.1).min(h1.1)); if lo.is_nan() || hi.is_nan() || lo > hi { continue; }
            let guess = |x: f32| u0 + span * (step + x.clamp(0.0, 1.0)) / (STEPS + 1) as f32; let n = cylinder(a, b, inner, d).unwrap_or([f32::MAX, f32::MIN, 0.0, 0.0]); let (near, far) = ((lo, hi.min(n[0])), (lo.max(n[1]), hi)); let ok = |x: (f32, f32)| x.0 - x.1 < 1e-3; let (ok0, ok1) = (ok(near), ok(far) && far.0 + dt >= r.tmin && far.0 + dt <= tmax);
            if !ok0 && !ok1 { continue; }
            if depth < DEEP { stack[depth] = (u0, u1, i); depth += 1; u0 = v0; u1 = v1; i = 0; continue; }
            if ok0 && let Some(h) = polish(d, r, &mut tmax, dt, &c, guess(o[2]), near.0) { best = Some(h); } if ok1 && let Some(h) = polish(d, r, &mut tmax, dt, &c, guess(o[3]), far.1) { best = Some(h); }
        }
        if depth == 0 { break; } depth -= 1; (u0, u1, i) = stack[depth];
    }
    best.map(|(t, u)| (t, u, 0.0))
}
#[cfg(test)]
mod tests {
    use super::*;
    fn ray(o: Vec3, d: Vec3) -> Ray { Ray { o, d, tmin: 0.0, tmax: 100.0, time: 0.0 } }
    #[test]
    fn a_straight_curve_is_a_cone_and_points_are_spheres() {
        let s = Segment([0, 1, 2, 3].map(|i| Vec4::new(i as f32, 0.0, 0.0, 0.1 + 0.05 * i as f32))); let mut n = 0;
        for i in 0..400 { let (x, y) = (1.02 + 0.96 * (i % 20) as f32 / 19.0, -0.4 + 0.8 * (i / 20) as f32 / 19.0); let r = 0.1 + 0.05 * x; let h = thick(&ray(Vec3::new(x, y, 5.0), -Vec3::Z), 100.0, &s); if y.abs() < 0.98 * r { let z = 5.0 - h.expect("inside").0; assert!((z.hypot(y) - r).abs() < 3e-3, "{x} {y}: {z}"); n += 1; } else if y.abs() > 1.02 * r { assert!(h.is_none(), "{x} {y}"); } } assert!(n > 60);
        let b = Balls::new(vec![Vec4::new(0.0, 0.0, 0.0, 1.0)]); assert!((b.test(0, &ray(Vec3::new(0.6, 0.0, 5.0), -Vec3::Z), 100.0).unwrap().t - 4.2).abs() < 1e-6); assert!(b.test(0, &ray(Vec3::ZERO, Vec3::X), 100.0).is_none());
    }
}

//! Lamps and the background: sampling, densities and hits. Ported from Cycles' kernel/light (Apache-2.0).
use crate::math::*;
use glam::{Affine3A, Mat3, Vec2, Vec3};
use std::f32::consts::{FRAC_PI_2, FRAC_PI_4, PI, TAU};
use xen_core::EvalLight;

pub enum Shape {
    Point { radius: f32, sphere: bool },
    Spot { radius: f32, sphere: bool, dir: Vec3, cos_half: f32, smooth: f32, spread: f32, to_local: Mat3 },
    Area { u: Vec3, v: Vec3, lu: f32, lv: f32, dir: Vec3, inv_area: f32, round: bool, tan_half: f32, norm: f32 },
    Sun { angle: f32, one_minus_cos: f32, pdf: f32 },
}
pub struct Lamp { pub shape: Shape, /// Position; for a sun the direction towards it.
    pub co: Vec3, pub strength: Vec3, pub eval: f32, pub shadow: bool, pub visible: u32, /// Index of its node program.
    pub program: Option<usize>, pub object: usize, pub origin: crate::path::Origin, pub info: xen_shade::ObjectInfo }

#[derive(Clone, Copy, Debug, Default)]
pub struct LampSample { pub p: Vec3, pub ng: Vec3, pub d: Vec3, pub t: f32, pub pdf: f32, pub eval: f32 }

fn to_solid_angle(ng: Vec3, i: Vec3, t: f32) -> f32 { let c = ng.dot(i); if c <= 0.0 { 0.0 } else { t * t / c } }

impl Lamp {
    pub fn new(l: &EvalLight, visible: u32, object: usize) -> Self {
        let p = &l.light.props; let m = Affine3A::from_mat4(l.matrix); let axis = |v: glam::Vec3A| Vec3::from(v); let (ax, ay, az) = (axis(m.matrix3.x_axis), axis(m.matrix3.y_axis), axis(m.matrix3.z_axis));
        let mut power = Vec3::from_array(p.floats::<3>("color")) * p.f32("energy") * p.f32("exposure").exp2();
        if p.bool("use_temperature") { power *= xen_shade::generated::n_blackbody_plain(p.f32("temperature")); }
        let normalize = p.get("normalize").and_then(|v| v.as_bool()).unwrap_or(true); let dir = -az.normalize_or(Vec3::Z); let mut co = Vec3::from(m.translation);
        let radius = p.f32("shadow_soft_size").max(0.0); let sphere = !p.bool("use_soft_falloff");
        // Radiance is power / (pi * area), with a sphere's area of 4 pi r^2; power / pi when not normalised (measured).
        let ball = if normalize || radius == 0.0 { 1.0 / (4.0 * PI * PI * if radius > 0.0 { radius * radius } else { 1.0 / PI }) } else { 1.0 / PI };
        let (shape, eval) = match l.light.kind.as_str() {
            "SUN" => {
                let a = p.f32("angle").max(0.0) * 0.5; co = -dir; let s = a.min(FRAC_PI_2).sin(); let area = PI * s * s; let omc = one_minus_cos(a);
                (Shape::Sun { angle: a, one_minus_cos: omc, pdf: if omc > 0.0 { 1.0 / (TAU * omc) } else { 1.0 } }, if normalize && area > 0.0 { 1.0 / area } else { 1.0 })
            }
            "AREA" => {
                let k = p.str("shape"); let round = matches!(k, "DISK" | "ELLIPSE"); let (su, sv) = (p.f32("size"), if matches!(k, "RECTANGLE" | "ELLIPSE") { p.f32("size_y") } else { p.f32("size") });
                let (lu, lv) = (ax.length() * su, ay.length() * sv); let area = lu * lv * if round { FRAC_PI_4 } else { 1.0 }; let half = p.f32("spread").clamp(0.0, PI) * 0.5;
                // Spread: a soft honeycomb, normalised so that the power stays the same.
                let (tan_half, norm) = if half < FRAC_PI_2 - 1e-4 { let t = half.tan(); (t, if t > 0.0 { if half > 0.05 { 1.0 / (t - half) } else { 3.0 / (t * t * t) } } else { f32::MAX }) } else { (f32::MAX, 0.0) };
                (Shape::Area { u: ax.normalize_or(Vec3::X), v: ay.normalize_or(Vec3::Y), lu, lv, dir, inv_area: if area > 0.0 { 1.0 / area } else { 0.0 }, round, tan_half, norm }, if normalize { if area > 0.0 { 1.0 / area } else { 0.0 } } else { 1.0 } / PI)
            }
            "SPOT" => {
                let half = p.f32("spot_size").clamp(0.0, PI) * 0.5; let cos_half = half.cos(); let blend = (1.0 - cos_half) * p.f32("spot_blend"); let smooth = if blend != 0.0 { 1.0 / blend } else { f32::MAX };
                // A squashed spot throws an ellipse: directions are judged in the lamp's own space.
                let inv = Mat3::from(m.matrix3); let to_local = if inv.determinant().abs() > 1e-20 { inv.inverse() } else { Mat3::IDENTITY };
                let (sx, sy, sz) = (ax.length(), ay.length(), az.length()); let tan = half.tan(); let spread = if half < FRAC_PI_2 && sz > 0.0 { 1.0 / (1.0 + sqr(tan * sx.max(sy) / sz)).sqrt() } else { cos_half.min(0.0) };
                (Shape::Spot { radius, sphere, dir, cos_half, smooth, spread, to_local }, ball)
            }
            _ => (Shape::Point { radius, sphere }, ball),
        };
        Self { shape, co, strength: power, eval, shadow: p.bool("use_shadow"), visible, program: None, object, origin: Default::default(), info: xen_shade::ObjectInfo { to_world: l.matrix, to_object: l.matrix.inverse(), ..Default::default() } }
    }
    /// A distant light has no place: only a direction.
    pub fn is_sun(&self) -> bool { matches!(self.shape, Shape::Sun { .. }) }
    /// Whether rays can meet it at all; lamps without a size only light directly.
    pub fn has_size(&self) -> bool { match &self.shape { Shape::Sun { angle, .. } => *angle > 0.0, Shape::Point { radius, .. } | Shape::Spot { radius, .. } => *radius > 0.0, Shape::Area { inv_area, .. } => *inv_area > 0.0 } }
    /// Pi times the intensity straight ahead, for choosing between lights (a sun's is its irradiance).
    pub fn power(&self) -> f32 {
        let s = avg(self.strength); match &self.shape { Shape::Sun { angle, .. } => s * self.eval * PI * sqr(angle.sin()).max(if *angle == 0.0 { 1.0 / PI } else { 0.0 }), Shape::Area { lu, lv, round, .. } => s * self.eval * PI * lu * lv * if *round { FRAC_PI_4 } else { 1.0 }, Shape::Point { radius, .. } | Shape::Spot { radius, .. } => s * self.eval * PI * PI * if *radius > 0.0 { radius * radius } else { 1.0 / PI } }
    }
    fn spot_fall(&self, d: Vec3) -> f32 { let Shape::Spot { cos_half, smooth, to_local, .. } = &self.shape else { return 1.0 }; let r = (*to_local * d).normalize_or_zero(); let x = -r.z - cos_half; if *smooth == f32::MAX { (x > 0.0) as u8 as f32 } else { smoothstep(x * smooth) } }

    /// A point on the lamp as seen from `p`. `through`: the surface also lets light in from behind.
    pub fn sample(&self, p: Vec3, n: Vec3, through: bool, r: Vec2) -> Option<LampSample> {
        let mut s = LampSample { eval: self.eval, ..Default::default() };
        match &self.shape {
            Shape::Sun { one_minus_cos, .. } => { let (d, _, pdf) = uniform_cone(self.co, *one_minus_cos, r); s = LampSample { p: d, ng: -d, d, t: f32::INFINITY, pdf, eval: self.eval }; }
            Shape::Point { radius, sphere } | Shape::Spot { radius, sphere, .. } => {
                let (ln, d) = safe_normalize_len(p - self.co); if d == 0.0 { return None; } let (d2, r2) = (d * d, radius * radius);
                if *sphere && *radius > 0.0 {
                    let mut cone = None;
                    if d2 > r2 {
                        let omc = sin2_to_one_minus_cos(r2 / d2);
                        match &self.shape {
                            // Close to a big spot its cone is the smaller target.
                            Shape::Spot { spread, dir, .. } if omc >= 1.0 - spread => { let (w, _, pdf) = uniform_cone(-*dir, 1.0 - spread, r); s.d = w; s.pdf = pdf; }
                            _ => { let (w, c, pdf) = uniform_cone(-ln, omc, r); s.d = w; s.pdf = pdf; cone = Some(c); }
                        }
                    } else if through { s.d = uniform_sphere(r); s.pdf = 0.25 / PI; } else { (s.d, s.pdf) = cos_hemisphere(n, r); }
                    let c = cone.unwrap_or(-s.d.dot(ln)); let disc = r2 - d2 + d2 * c * c; if disc < 0.0 && cone.is_none() { return None; }
                    s.t = d * c - safe_sqrt(disc).copysign(d2 - r2); if s.t <= 0.0 { return None; }
                    s.ng = (p + s.d * s.t - self.co).normalize_or(ln); s.p = self.co + s.ng * *radius; if d2 > r2 { s.eval *= self.spot_fall(-s.d); }
                } else {
                    s.p = self.co; if r2 > 0.0 { let q = disk(r); let (a, b) = ortho(ln); s.p += (a * q.x + b * q.y) * *radius; }
                    (s.d, s.t) = safe_normalize_len(s.p - p); s.ng = -s.d; s.eval *= self.spot_fall(-s.d); s.pdf = if r2 > 0.0 { 1.0 / (r2 * PI) } else { 1.0 } * to_solid_angle(ln, -s.d, s.t);
                }
            }
            Shape::Area { u, v, lu, lv, dir, round, .. } => {
                if (self.co - p).dot(*dir) >= 0.0 { return None; }
                let (q, mut pdf, by_area) = self.area(p, Some(r))?; let (d, t) = safe_normalize_len(q - p); if by_area { pdf *= to_solid_angle(*dir, -d, t); } s = LampSample { p: q, ng: *dir, d, t, pdf, eval: self.eval * self.spread_fall(d) };
                let off = q - self.co; let (x, y) = (off.dot(*u) / (lu * 0.500001 + 1e-6), off.dot(*v) / (lv * 0.500001 + 1e-6)); if if *round { x * x + y * y > 1.0 } else { x.abs() > 1.0 || y.abs() > 1.0 } { return None; }
            }
        }
        (s.pdf > 0.0 && s.eval > 0.0 && s.pdf.is_finite()).then_some(s)
    }
    /// Area light seen from `p`: a point on it (its centre without a random number), the density, and whether that is per area instead of per solid angle.
    fn area(&self, p: Vec3, r: Option<Vec2>) -> Option<(Vec3, f32, bool)> {
        let Shape::Area { u, v, lu, lv, dir, round, tan_half, norm, .. } = &self.shape else { return None };
        let (mut u, mut v, mut lu, mut lv, mut c, mut rect) = (*u, *v, *lu, *lv, self.co, !*round); let has_spread = *norm > 0.0;
        if has_spread {
            // Only the part of the lamp whose spread reaches the point is sampled.
            let t = dir.dot(p - c); let near = p - dir * t; let rs = t * tan_half; let (su, sv) = (u.dot(near - c), v.dot(near - c)); let circle = !rect && lu == lv; let mut spot = rs == 0.0;
            if circle && !spot {
                let dist = su.hypot(sv); let r = lu * 0.5; if dist >= r + rs { return None; }
                spot = dist <= (r - rs).abs() && rs < r;
                if dist > (r - rs).abs() {
                    let a = r + rs - dist; let b = if (r * r - rs * rs).abs() >= dist * dist { 2.0 * r.min(rs) } else { safe_sqrt(sqr(2.0 * rs) - sqr(dist + (rs * rs - r * r) / dist)) };
                    let (ca, sa) = (PI * r * r, PI * rs * rs);
                    if a * b < ca.min(sa) { u = (c - near).normalize_or(u); v = dir.cross(u); c = 0.5 * (c + near + u * (rs - r)); lu = a; lv = b; rect = true; spot = false; } else { spot = sa < ca; }
                }
            } else if !circle && !spot {
                let (a, b, e, f) = ((su - rs).max(-lu * 0.5), (su + rs).min(lu * 0.5), (sv - rs).max(-lv * 0.5), (sv + rs).min(lv * 0.5)); if a >= b || e >= f { return None; }
                let (ra, ea, sa) = ((b - a) * (f - e), if rect { f32::MAX } else { FRAC_PI_4 * lu * lv }, PI * rs * rs);
                if rect || ra < ea.min(sa) { rect = true; c += u * (0.5 * (a + b)) + v * (0.5 * (e + f)); lu = b - a; lv = f - e; } else { spot = sa < ea; }
            }
            if spot { rect = false; c += u * su + v * sv; lu = rs * 2.0; lv = lu; }
        }
        let parallel = *tan_half == 0.0; let mut q = c;
        if rect { let (x, pdf) = rect_sample(p, c, u, lu, v, lv, r); return Some((x, pdf, false)); }
        if parallel { return Some((q, 1.0, false)); }
        if let Some(r) = r { let d = disk(r); q += u * (lu * 0.5 * d.x) + v * (lv * 0.5 * d.y); }
        Some((q, 4.0 / (PI * lu * lv), true))
    }
    fn spread_fall(&self, d: Vec3) -> f32 {
        let Shape::Area { dir, tan_half, norm, .. } = &self.shape else { return 1.0 }; if *norm == 0.0 { return 1.0; }
        let c = -d.dot(*dir); let t = safe_sqrt(1.0 - c * c) / c.max(1e-20); if *tan_half == 0.0 { return if t > 1e-5 { 0.0 } else { PI }; } ((tan_half - t) * norm).max(0.0)
    }
    /// Where a ray meets the lamp.
    pub fn hit(&self, o: Vec3, d: Vec3, tmin: f32, tmax: f32) -> Option<f32> {
        match &self.shape {
            Shape::Sun { angle: a, .. } => (*a > 0.0 && tmax == f32::INFINITY && angle(self.co, d) <= *a).then_some(f32::INFINITY),
            Shape::Point { radius, sphere } | Shape::Spot { radius, sphere, .. } => {
                if *radius == 0.0 || (matches!(self.shape, Shape::Spot { .. }) && d.dot(o - self.co) >= 0.0) { return None; }
                let w = self.co - o; let (d2, r2, dc) = (w.length_squared(), radius * radius, w.dot(d));
                let t = if *sphere { if d2 > r2 && dc < 0.0 { return None; } let s2 = (w - d * dc).length_squared(); if s2 > r2 { return None; } dc - safe_sqrt(r2 - s2).copysign(d2 - r2) }
                    else { let n = (-w).normalize_or_zero(); let c = -n.dot(d); let dp = (-w).dot(n); if dp * c <= 0.0 { return None; } let t = dp / c; if (o + d * t - self.co).length_squared() >= r2 { return None; } t };
                (t > tmin && t < tmax).then_some(t)
            }
            Shape::Area { u, v, lu, lv, dir, round, inv_area, .. } => {
                let c = d.dot(*dir); if *inv_area == 0.0 || c >= 0.0 { return None; } let t = (self.co - o).dot(*dir) / c; if !(t > tmin && t < tmax) { return None; }
                let q = o + d * t - self.co; let (x, y) = (q.dot(*u) / lu, q.dot(*v) / lv); (if *round { x * x + y * y <= 0.25 } else { x.abs() <= 0.5 && y.abs() <= 0.5 }).then_some(t)
            }
        }
    }
    /// Radiance factor and light sampling density for a ray that met the lamp at `t`; `n` and `through` belong to where it started.
    pub fn eval_hit(&self, o: Vec3, d: Vec3, t: f32, n: Vec3, through: bool) -> (f32, f32) {
        match &self.shape {
            Shape::Sun { pdf, .. } => (self.eval, *pdf),
            Shape::Point { radius, sphere } | Shape::Spot { radius, sphere, .. } => {
                let (ln, dist) = safe_normalize_len(o - self.co); let (d2, r2) = (dist * dist, radius * radius);
                let pdf = if *sphere { if d2 > r2 { let mut omc = sin2_to_one_minus_cos(r2 / d2); if let Shape::Spot { spread, .. } = &self.shape { omc = omc.min(1.0 - spread); } 1.0 / (TAU * omc) } else if through { 0.25 / PI } else { n.dot(d).max(0.0) / PI } } else { 1.0 / (r2 * PI) * to_solid_angle(ln, -d, t) };
                (self.eval * if !*sphere || d2 > r2 { self.spot_fall(-d) } else { 1.0 }, pdf)
            }
            Shape::Area { dir, .. } => { let Some((_, pdf, by_area)) = self.area(o, None) else { return (0.0, 0.0) }; (self.eval * self.spread_fall(d), if by_area { pdf * to_solid_angle(*dir, -d, t) } else { pdf }) }
        }
    }
    /// The stretch of a ray that the lamp can light: what lies before an area lamp and in a spot's cone (Cycles' valid ray segment).
    pub fn reach(&self, o: Vec3, d: Vec3, lo: f32, hi: f32) -> Option<(f32, f32)> {
        let front = |n: Vec3, p: Vec3, (lo, hi): (f32, f32)| { let (a, b) = (n.dot(p), n.dot(d)); if b == 0.0 { (a > 0.0).then_some((lo, hi)) } else { let t = -a / b; let r = if b > 0.0 { (lo.max(t), hi) } else { (lo, hi.min(t)) }; (r.0 < r.1).then_some(r) } };
        let cone = |n: Vec3, p: Vec3, d: Vec3, c2: f32, (lo, hi): (f32, f32)| {
            let k = 1.0 / d.length(); let d = d * k; let (ad, ap) = (n.dot(d), n.dot(p)); let (a, b, c) = (ad * ad - c2, 2.0 * (ad * ap - c2 * d.dot(p)), ap * ap - c2 * p.length_squared()); let (mut t0, mut t1) = if a.abs() < 1e-12 { if b == 0.0 { return None; } (-c / b, -c / b) } else { let q = b * b - 4.0 * a * c; if q < 0.0 { return None; } let q = -0.5 * (b + q.sqrt().copysign(b)); let (x, y) = (q / a, if q != 0.0 { c / q } else { q / a }); (x.min(y), x.max(y)) };
            // Only the half of the double cone ahead of the lamp counts.
            let (v0, v1) = (ap + t0 * ad > 0.0, ap + t1 * ad > 0.0); if !v0 && !v1 { return None; } if !v1 { t1 = t0; t0 = f32::NEG_INFINITY; } else if !v0 { t0 = t1; t1 = f32::INFINITY; } let r = (lo.max(t0 * k), hi.min(t1 * k)); (r.0 < r.1).then_some(r)
        };
        match &self.shape {
            Shape::Spot { radius, dir, cos_half, to_local, .. } if *cos_half > 0.02 => { let apex = self.co - *dir * (radius / safe_sqrt(1.0 - cos_half * cos_half).max(1e-3)); cone(-Vec3::Z, *to_local * (o - apex), *to_local * d, cos_half * cos_half, (lo, hi)) }
            Shape::Area { lu, lv, dir, tan_half, round, .. } => { let p = o - self.co; let r = front(*dir, p, (lo, hi))?; if *tan_half > 50.0 || *tan_half < 1e-3 { return Some(r); } let big = 0.5 * if *round { lu.max(*lv) } else { lu.hypot(*lv) }; cone(*dir, p + *dir * (big / tan_half), d, 1.0 / (1.0 + tan_half * tan_half), r) }
            _ => Some((lo, hi)),
        }
    }
    pub fn uv(&self, p: Vec3) -> Vec2 { if let Shape::Area { u, v, lu, lv, .. } = &self.shape { let q = p - self.co; Vec2::new((q.dot(*u) / lu).clamp(-0.5, 0.5) + 0.5, (q.dot(*v) / lv).clamp(-0.5, 0.5) + 0.5) } else { Vec2::ZERO } }
}
/// Uniform over the solid angle of a rectangle (Urena, Fajardo and King 2013).
fn rect_sample(p: Vec3, c: Vec3, x: Vec3, lu: f32, y: Vec3, lv: f32, r: Option<Vec2>) -> (Vec3, f32) {
    let mut z = x.cross(y); let dir = c - p; let mut z0 = dir.dot(z); if z0 > 0.0 { z = -z; z0 = -z0; }
    let (xc, yc) = (dir.dot(x), dir.dot(y)); let (x0, x1, y0, y1) = (xc - 0.5 * lu, xc + 0.5 * lu, yc - 0.5 * lv, yc + 0.5 * lv);
    let n = [-y0, x1, y1, -x0].map(|v| v / (v * v + z0 * z0).sqrt()); let g = [-n[0] * n[1], -n[1] * n[2], -n[2] * n[3], -n[3] * n[0]].map(|v| v.clamp(-1.0, 1.0).asin()); let s = -(g[0] + g[1] + g[2] + g[3]); let mut q = c;
    if let Some(r) = r {
        let (b0, b1) = (n[0], n[2]); let au = r.x * s + g[2] + g[3]; let fu = if au.sin() != 0.0 { (au.cos() * b0 + b1) / au.sin() } else { 0.0 }; let cu = (1.0 / (fu * fu + b0 * b0).sqrt()).copysign(fu).clamp(-1.0, 1.0);
        let xu = (-(cu * z0) / (1.0 - cu * cu).max(0.0).sqrt().max(1e-7)).clamp(x0, x1); let d2 = xu * xu + z0 * z0; let (h0, h1) = (y0 / (d2 + y0 * y0).sqrt(), y1 / (d2 + y1 * y1).sqrt()); let hv = h0 + r.y * (h1 - h0);
        let yv = if hv * hv < 1.0 - 1e-6 { hv * (d2 / (1.0 - hv * hv)).sqrt() } else { y1 }; q = p + x * xu + y * yv + z * z0;
    }
    // Tiny or edge-on: the plain area formula is more exact.
    if s < 1e-5 || n.iter().map(|v| v * v).fold(1.0, f32::min) > 0.99999 { let t = dir.length(); let den = z0 * lu * lv; return (q, if den != 0.0 { -t * t * t / den } else { 0.0 }); }
    (q, 1.0 / s)
}

/// Importance map of the background, equirectangular.
pub struct EnvMap { pub w: usize, pub h: usize, /// Cumulative share of the rows (h + 1), and within each row of its cells (w + 1 each).
    pub rows: Vec<f32>, pub cols: Vec<f32>, /// Radiance times the row's sine, and its mean.
    pub value: Vec<f32>, pub total: f32 }
impl EnvMap {
    /// `value` is the mean radiance of each cell, bottom row first.
    pub fn new(w: usize, h: usize, mut value: Vec<f32>) -> Option<Self> {
        for (i, v) in value.iter_mut().enumerate() { let y = (i / w) as f32 + 0.5; if !v.is_finite() { *v = 0.0; } *v = v.max(0.0) * (PI * y / h as f32).sin(); }
        let mut cols = Vec::with_capacity((w + 1) * h); let mut rows = vec![0.0]; let mut acc = 0.0f64;
        for r in value.chunks(w) { let mut s = 0.0f64; cols.push(0.0); let at = cols.len(); for v in r { s += *v as f64; cols.push(s as f32); } if s > 0.0 { for c in &mut cols[at..] { *c /= s as f32; } } acc += s; rows.push(acc as f32); }
        if acc <= 0.0 { return None; } for r in &mut rows { *r /= acc as f32; } Some(Self { w, h, rows, cols, value, total: (acc / (w * h) as f64) as f32 })
    }
    fn density(&self, x: usize, y: usize, sin: f32) -> f32 { if sin <= 0.0 { 0.0 } else { self.value[y * self.w + x] / (self.total * TAU * PI * sin) } }
    pub fn sample(&self, r: Vec2) -> (Vec3, f32) {
        let find = |c: &[f32], u: f32| { let i = (c.partition_point(|x| *x <= u).max(1) - 1).min(c.len() - 2); (i, ((u - c[i]) / (c[i + 1] - c[i]).max(1e-20)).clamp(0.0, 1.0)) };
        let (y, fy) = find(&self.rows, r.y); let (x, fx) = find(&self.cols[y * (self.w + 1)..(y + 1) * (self.w + 1)], r.x);
        let (u, v) = ((x as f32 + fx) / self.w as f32, (y as f32 + fy) / self.h as f32); (equirect_to_dir(u, v), self.density(x, y, (PI * v).sin()))
    }
    pub fn pdf(&self, d: Vec3) -> f32 { let q = dir_to_equirect(d); let (x, y) = (((q.x * self.w as f32) as usize).min(self.w - 1), ((q.y * self.h as f32) as usize).min(self.h - 1)); self.density(x, y, (PI * q.y).sin()) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rng::Rng;
    use xen_core::{Document, Mat4, ObjectData, PropValue};
    fn lamp(kind: &str, m: Mat4, set: &[(&str, PropValue)]) -> Lamp {
        let mut d = Document::new(); let l = d.new_light("l", kind).unwrap(); let object = d.add_object("l", ObjectData::Light(l)); let light = d.lights.get_mut(l).unwrap(); light.props.set("energy", 100.0).unwrap(); for (k, v) in set { light.props.set(k, v.clone()).unwrap(); }
        Lamp::new(&EvalLight { more: Default::default(), object, light: light.clone(), matrix: m, visibility: Default::default(), hide_render: false }, 0, 0)
    }
    /// Irradiance at a point by sampling the lamp, and by shooting rays at it.
    fn both(l: &Lamp, p: Vec3, n: Vec3) -> (f32, f32) {
        let k = 1 << 18; let (mut a, mut b) = (0.0f64, 0.0f64);
        for i in 0..k {
            let r = Rng::from_seed(3, i); if let Some(s) = l.sample(p, n, false, r.get2(0)) { a += (s.eval * n.dot(s.d).max(0.0) / s.pdf) as f64; let (e, q) = l.eval_hit(p, s.d, s.t, n, false); if l.hit(p, s.d, 0.0, f32::INFINITY).is_some() { assert!((q / s.pdf - 1.0).abs() < 0.02 && (e / s.eval - 1.0).abs() < 0.05, "{q} {} {e} {}", s.pdf, s.eval); } }
            let (d, pdf) = cos_hemisphere(n, r.get2(1)); if let Some(t) = l.hit(p, d, 0.0, f32::INFINITY) { b += (l.eval_hit(p, d, t, n, false).0 * n.dot(d) / pdf) as f64; }
        }
        ((a / k as f64) as f32, (b / k as f64) as f32)
    }
    #[test]
    fn sampling_agrees_with_shooting_rays() {
        let up = Mat4::from_translation(Vec3::new(0.3, -0.2, 2.0)) * Mat4::from_rotation_x(0.3); let f = |x: f64| PropValue::Float(x); let s = |x: &str| PropValue::Str(x.into());
        for (k, set) in [("AREA", vec![("size", f(1.5))]), ("AREA", vec![("size", f(1.0)), ("size_y", f(2.0)), ("shape", s("RECTANGLE")), ("spread", f(1.2))]), ("AREA", vec![("size", f(1.5)), ("shape", s("DISK"))]), ("AREA", vec![("size", f(1.5)), ("shape", s("DISK")), ("spread", f(0.9))]), ("AREA", vec![("size", f(1.5)), ("size_y", f(0.7)), ("shape", s("ELLIPSE")), ("spread", f(1.9))]),
            ("POINT", vec![("shadow_soft_size", f(0.5))]), ("POINT", vec![("shadow_soft_size", f(0.5)), ("use_soft_falloff", false.into())]), ("SPOT", vec![("shadow_soft_size", f(0.4)), ("spot_size", f(1.4))]), ("SPOT", vec![("shadow_soft_size", f(0.4)), ("spot_size", f(1.4)), ("use_soft_falloff", false.into())]), ("SUN", vec![("angle", f(0.6))])] {
            let l = lamp(k, up, &set); let (a, b) = both(&l, Vec3::ZERO, Vec3::Z); assert!(a > 0.0 && (a / b - 1.0).abs() < 0.03, "{k} {set:?}: {a} {b}");
        }
    }
    #[test]
    fn units() {
        // From Blender 5.2.1: Light.temperature_color at 3200 K.
        { let t = lamp("POINT", Mat4::IDENTITY, &[("use_temperature", PropValue::Bool(true)), ("temperature", 3200.0.into())]); let c = t.strength / lamp("POINT", Mat4::IDENTITY, &[]).strength; assert!(c.distance(Vec3::new(1.679_368_5, 0.865_955_5, 0.325_886_5)) < 1e-4, "{c}"); }
        // Not normalised, the watts count for each square metre of the ball.
        { let far = Mat4::from_translation(Vec3::Z * 50.0); let e = |n: bool| { let l = lamp("POINT", far, &[("shadow_soft_size", 0.5.into()), ("normalize", PropValue::Bool(n))]); l.eval * max3(l.strength) }; assert!((e(false) / e(true) / PI - 1.0).abs() < 1e-3); }
        let at = Mat4::from_translation(Vec3::Z * 2.0); let e = |l: &Lamp| (0..4096).filter_map(|i| l.sample(Vec3::ZERO, Vec3::Z, false, Rng::from_seed(1, i).get2(0))).map(|s| s.eval * s.d.z / s.pdf).sum::<f32>() / 4096.0 * max3(l.strength);
        // 100 W from a point at 2 m: P / (4 pi d^2). A tiny area light: P / (pi d^2). A sun gives its strength.
        for r in [0.0, 0.01] { let v = e(&lamp("POINT", at, &[("shadow_soft_size", r.into())])); assert!((v / (100.0 / (4.0 * PI * 4.0)) - 1.0).abs() < 0.01, "{r} {v}"); }
        assert!((e(&lamp("AREA", at, &[("size", 0.01.into())])) / (100.0 / (PI * 4.0)) - 1.0).abs() < 0.01);
        for a in [0.0, 0.01] { assert!((e(&lamp("SUN", at, &[("angle", a.into())])) / 100.0 - 1.0).abs() < 0.01); }
    }
    #[test]
    fn env_map_density_integrates_to_one() {
        let (w, h) = (32, 16); let m = EnvMap::new(w, h, (0..w * h).map(|i| if i == 200 { 50.0 } else { 0.3 }).collect()).unwrap(); let mut s = 0.0; let n = 200_000;
        // At the poles the angle itself runs out of digits; those cells cover next to nothing.
        for i in 0..n { let r = Rng::from_seed(8, i); s += m.pdf(uniform_sphere(r.get2(0))) * 4.0 * PI; let (d, p) = m.sample(r.get2(1)); assert!((m.pdf(d) / p - 1.0).abs() < 0.02 || p > 100.0, "{} {p}", m.pdf(d)); }
        assert!((s / n as f32 - 1.0).abs() < 0.02, "{}", s / n as f32);
    }
}

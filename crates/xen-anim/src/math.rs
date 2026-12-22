//! Matrix decompositions with the conventions the constraints need. Everything here is f64: matrices are rounded once, on output.
use xen_core::{glam::{DMat3, DQuat}, DMat4, DVec3, RotationMode};

pub const EULERS: [RotationMode; 6] = [RotationMode::Xyz, RotationMode::Xzy, RotationMode::Yxz, RotationMode::Yzx, RotationMode::Zxy, RotationMode::Zyx];

/// "XYZ" ... to a rotation mode; None for anything else (AUTO).
pub fn euler_order(s: &str) -> Option<RotationMode> {
    Some(match s { "XYZ" => RotationMode::Xyz, "XZY" => RotationMode::Xzy, "YXZ" => RotationMode::Yxz, "YZX" => RotationMode::Yzx, "ZXY" => RotationMode::Zxy, "ZYX" => RotationMode::Zyx, _ => return None })
}
/// The mode itself when it is an Euler order, else XYZ.
pub fn order_of(m: RotationMode) -> RotationMode { if matches!(m, RotationMode::Quaternion | RotationMode::AxisAngle) { RotationMode::Xyz } else { m } }
/// Axes in the order applied, and the sign of that permutation.
fn axes(m: RotationMode) -> (usize, usize, usize, f64) {
    match m { RotationMode::Xzy => (0, 2, 1, -1.0), RotationMode::Yxz => (1, 0, 2, -1.0), RotationMode::Yzx => (1, 2, 0, 1.0), RotationMode::Zxy => (2, 0, 1, 1.0), RotationMode::Zyx => (2, 1, 0, -1.0), _ => (0, 1, 2, 1.0) }
}
pub fn axis_rot(axis: usize, a: f64) -> DMat3 { match axis { 0 => DMat3::from_rotation_x(a), 1 => DMat3::from_rotation_y(a), _ => DMat3::from_rotation_z(a) } }
pub fn euler_mat(e: DVec3, m: RotationMode) -> DMat3 { let (i, j, k, _) = axes(m); axis_rot(k, e[k]) * axis_rot(j, e[j]) * axis_rot(i, e[i]) }
fn both_eulers(r: &DMat3, m: RotationMode) -> (DVec3, DVec3) {
    let (i, j, k, p) = axes(m); let at = |row: usize, col: usize| r.col(col)[row];
    let c = at(i, i).hypot(at(j, i)); let (mut a, mut b) = (DVec3::ZERO, DVec3::ZERO);
    if c > 16.0 * f32::EPSILON as f64 {
        a[i] = (p * at(k, j)).atan2(at(k, k)); a[j] = (-p * at(k, i)).atan2(c); a[k] = (p * at(j, i)).atan2(at(i, i));
        b[i] = (-p * at(k, j)).atan2(-at(k, k)); b[j] = (-p * at(k, i)).atan2(-c); b[k] = (-p * at(j, i)).atan2(-at(i, i));
    } else { a[i] = (-p * at(j, k)).atan2(at(j, j)); a[j] = (-p * at(k, i)).atan2(c); b = a; }
    (a, b)
}
/// Euler angles of a rotation; of the two solutions, the one with the smaller sum of angles.
pub fn mat_euler(r: &DMat3, m: RotationMode) -> DVec3 { let (a, b) = both_eulers(r, m); if a.abs().element_sum() > b.abs().element_sum() { b } else { a } }
/// The solution nearest to `near`, turned by whole circles where that helps.
pub fn mat_euler_near(r: &DMat3, m: RotationMode, near: DVec3) -> DVec3 {
    let (a, b) = both_eulers(r, m); let (a, b) = (near_euler(a, near), near_euler(b, near));
    if (a - near).abs().element_sum() > (b - near).abs().element_sum() { b } else { a }
}
pub fn near_euler(mut e: DVec3, near: DVec3) -> DVec3 {
    use std::f64::consts::TAU;
    for i in 0..3 { e[i] -= ((e[i] - near[i]) / TAU).round() * TAU; }
    e
}

pub fn m3(m: &DMat4) -> DMat3 { DMat3::from_mat4(*m) }
pub fn compose(r: DMat3, t: DVec3) -> DMat4 { let mut m = DMat4::from_mat3(r); m.w_axis = t.extend(1.0); m }
pub fn loc(m: &DMat4) -> DVec3 { m.w_axis.truncate() }
/// Column lengths: always positive.
pub fn sizes(m: &DMat3) -> DVec3 { DVec3::new(m.x_axis.length(), m.y_axis.length(), m.z_axis.length()) }
pub fn normalized(m: &DMat3) -> DMat3 { DMat3::from_cols(m.x_axis.normalize_or_zero(), m.y_axis.normalize_or_zero(), m.z_axis.normalize_or_zero()) }
/// Rotation and scale. A mirrored matrix gives three negative scales, so the rotation stays proper.
pub fn rot_size(m: &DMat3) -> (DMat3, DVec3) { let (r, s) = (normalized(m), sizes(m)); if r.determinant() < 0.0 { (r * -1.0, -s) } else { (r, s) } }
pub fn quat(m: &DMat3) -> DQuat {
    let r = rot_size(m).0;
    if r.determinant().abs() < 1e-12 { return DQuat::IDENTITY; }
    DQuat::from_mat3(&r).normalize()
}
pub fn scale_cols(m: &DMat3, s: DVec3) -> DMat3 { DMat3::from_cols(m.x_axis * s.x, m.y_axis * s.y, m.z_axis * s.z) }

/// m = u * p, with u orthogonal and p symmetric.
pub fn polar(m: &DMat3) -> (DMat3, DMat3) {
    if m.determinant().abs() < 1e-18 { let r = orthonormal(m); return (r, r.transpose() * *m); }
    let mut u = *m;
    for _ in 0..60 {
        let it = u.inverse().transpose(); let g = (frob(&it) / frob(&u)).sqrt();
        let n = (u * g + it * (1.0 / g)) * 0.5; let d = frob(&(n - u)); u = n;
        if d < 1e-15 * frob(&u) { break; }
    }
    (u, u.transpose() * *m)
}
fn frob(m: &DMat3) -> f64 { (m.x_axis.length_squared() + m.y_axis.length_squared() + m.z_axis.length_squared()).sqrt() }
/// Some right-handed basis near a singular matrix.
fn orthonormal(m: &DMat3) -> DMat3 {
    let y = m.y_axis.try_normalize().unwrap_or(DVec3::Y); let x = (m.x_axis - y * m.x_axis.dot(y)).try_normalize().unwrap_or_else(|| y.any_orthonormal_vector());
    DMat3::from_cols(x, y, x.cross(y))
}
/// Blends two transforms: rotation by the shortest arc, stretch and position linearly.
pub fn interp(a: &DMat4, b: &DMat4, t: f64) -> DMat4 {
    let flip = |(u, p): (DMat3, DMat3)| if u.determinant() < 0.0 { (u * -1.0, p * -1.0) } else { (u, p) };
    let ((ua, pa), (ub, pb)) = (flip(polar(&m3(a))), flip(polar(&m3(b))));
    let q = DQuat::from_mat3(&ua).normalize().slerp(DQuat::from_mat3(&ub).normalize(), t);
    compose(DMat3::from_quat(q) * (pa * (1.0 - t) + pb * t), loc(a).lerp(loc(b), t))
}
/// Removes shear, keeping the direction of `axis` and treating the other two alike. The volume stays, or the columns become unit.
pub fn orthogonalize(m: &DMat3, axis: usize, unit: bool) -> DMat3 {
    let (j, k) = ((axis + 1) % 3, (axis + 2) % 3); let a = m.col(axis);
    let Some(n) = a.try_normalize() else { return *m }; let mut o = *m;
    let (b, c) = (m.col(j) - n * m.col(j).dot(n), m.col(k) - n * m.col(k).dot(n));
    let (Some(u), Some(v)) = (b.try_normalize(), c.try_normalize()) else { return *m };
    let (Some(p), Some(q)) = ((u + v).try_normalize(), (u - v).try_normalize()) else { return *m };
    let h = std::f64::consts::FRAC_1_SQRT_2; let s = u.cross(v).length().sqrt();
    *o.col_mut(axis) = if unit { n } else { a };
    *o.col_mut(j) = (p + q) * h * if unit { 1.0 } else { b.length() * s };
    *o.col_mut(k) = (p - q) * h * if unit { 1.0 } else { c.length() * s };
    o
}
/// Unit frame that keeps Y's direction and X's side of it.
pub fn frame_y(m: &DMat3) -> DMat3 { match (m.y_axis.try_normalize(), m.x_axis.cross(m.y_axis).try_normalize()) { (Some(y), Some(z)) => DMat3::from_cols(y.cross(z), y, z), _ => normalized(m) } }
/// Shortest rotation taking direction `a` to `b`.
pub fn arc(a: DVec3, b: DVec3) -> DMat3 {
    let (a, b) = (a.normalize_or_zero(), b.normalize_or_zero()); if a == DVec3::ZERO || b == DVec3::ZERO { return DMat3::IDENTITY; }
    let c = a.cross(b); let s = c.length(); let d = a.dot(b);
    if s < 1e-12 { return if d > 0.0 { DMat3::IDENTITY } else { DMat3::from_axis_angle(a.any_orthonormal_vector(), std::f64::consts::PI) }; }
    DMat3::from_axis_angle(c / s, s.atan2(d))
}
/// Matrices are stored row by row in properties, as Blender's Python shows them.
pub fn mat_from_rows(v: &[f64]) -> Option<DMat4> { (v.len() == 16).then(|| DMat4::from_cols_slice(v).transpose()) }
pub fn mat_to_rows(m: &DMat4) -> Vec<f64> { m.transpose().to_cols_array().to_vec() }
/// Angles of a rotation for drivers and the Transformation constraint: (w, x, y, z). `mode` is AUTO, an Euler order, QUATERNION or SWING_TWIST_X/Y/Z.
pub fn rot_channels(m: &DMat3, auto: RotationMode, mode: &str, angles: bool) -> [f64; 4] {
    let ang = |x: f64| 2.0 * x.clamp(-1.0, 1.0).asin();
    match mode {
        "QUATERNION" => { let mut q = quat(m); if q.w < 0.0 { q = -q; } if angles { [2.0 * q.w.clamp(-1.0, 1.0).acos(), ang(q.x), ang(q.y), ang(q.z)] } else { [q.w, q.x, q.y, q.z] } }
        "SWING_TWIST_X" | "SWING_TWIST_Y" | "SWING_TWIST_Z" => {
            let a = match mode { "SWING_TWIST_X" => 0, "SWING_TWIST_Y" => 1, _ => 2 };
            let (swing, twist) = swing_twist(quat(m), a); let mut o = [2.0 * swing.w.clamp(-1.0, 1.0).acos(), ang(swing.x), ang(swing.y), ang(swing.z)];
            o[a + 1] = twist; o
        }
        _ => { let e = mat_euler(&rot_size(m).0, euler_order(mode).unwrap_or(auto)); [0.0, e.x, e.y, e.z] }
    }
}
/// q = swing * twist, with the twist about `axis`; the twist comes back as an angle in -pi..pi.
pub fn swing_twist(q: DQuat, axis: usize) -> (DQuat, f64) {
    use std::f64::consts::{PI, TAU};
    let mut a = 2.0 * [q.x, q.y, q.z][axis].atan2(q.w);
    if a > PI { a -= TAU; } else if a < -PI { a += TAU; }
    let mut s = q * DQuat::from_axis_angle([DVec3::X, DVec3::Y, DVec3::Z][axis], a).inverse(); if s.w < 0.0 { s = -s; }
    (s, a)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn eulers_round_trip_in_every_order() {
        for o in EULERS { for i in 0..50 {
            let e = DVec3::new((i as f64 * 0.37).sin() * 3.0, (i as f64 * 0.71).cos() * 1.5, (i as f64 * 1.3).sin() * 3.0); let m = euler_mat(e, o);
            let core = o.euler_quat(e.as_vec3()); assert!((DMat3::from_quat(core.as_dquat()) - m).abs().to_cols_array().iter().all(|x| *x < 1e-5), "{o:?}");
            assert!((euler_mat(mat_euler(&m, o), o) - m).abs().to_cols_array().iter().all(|x| *x < 1e-9), "{o:?} {e}");
        } }
    }
    #[test]
    fn polar_and_shear() {
        let m = DMat3::from_cols(DVec3::new(1.0, 0.2, 0.1), DVec3::new(0.4, 2.0, -0.3), DVec3::new(0.0, 0.5, 0.7)); let (u, p) = polar(&m);
        let small = |m: DMat3| m.abs().to_cols_array().iter().all(|x| *x < 1e-12);
        assert!(small(u * u.transpose() - DMat3::IDENTITY) && small(p - p.transpose()) && small(u * p - m));
        let o = orthogonalize(&m, 1, false); assert!((o.determinant() - m.determinant()).abs() < 1e-12);
        assert!(o.x_axis.dot(o.z_axis).abs() < 1e-12 && o.y_axis.dot(o.x_axis).abs() < 1e-12 && o.y_axis == m.y_axis);
    }
}

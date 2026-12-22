//! The few pieces of Blender's maths that must agree exactly: matrix decomposition, Euler choice, bone roll.
use xen_core::glam::{DMat3, DMat4, DQuat, DVec3};
use xen_core::RotationMode;

/// Translation, rotation columns, scale (column lengths). A mirrored matrix negates all three scales, as Blender does.
pub fn decompose(m: &DMat4) -> (DVec3, DMat3, DVec3) {
    let l = DMat3::from_mat4(*m);
    let mut s = DVec3::new(l.x_axis.length(), l.y_axis.length(), l.z_axis.length());
    let mut r = DMat3::from_cols(l.x_axis.normalize_or_zero(), l.y_axis.normalize_or_zero(), l.z_axis.normalize_or_zero());
    if l.determinant() < 0.0 { s = -s; r *= -1.0; }
    (m.w_axis.truncate(), r, s)
}

/// The nearest rotation (shear dropped), with w >= 0.
pub fn quat_from(r: &DMat3) -> DQuat {
    let x = r.x_axis.try_normalize().unwrap_or(DVec3::X);
    let y = (r.y_axis - x * x.dot(r.y_axis)).try_normalize().unwrap_or_else(|| x.any_orthonormal_vector());
    let q = DQuat::from_mat3(&DMat3::from_cols(x, y, x.cross(y))).normalize();
    if q.w < 0.0 { -q } else { q }
}

fn axes(mode: RotationMode) -> ([usize; 3], bool) {
    match mode {
        RotationMode::Xzy => ([0, 2, 1], true),
        RotationMode::Yxz => ([1, 0, 2], true),
        RotationMode::Yzx => ([1, 2, 0], false),
        RotationMode::Zxy => ([2, 0, 1], false),
        RotationMode::Zyx => ([2, 1, 0], true),
        _ => ([0, 1, 2], false),
    }
}

/// Both Euler solutions of a rotation matrix.
fn euler2(r: &DMat3, mode: RotationMode) -> [[f64; 3]; 2] {
    let ([i, j, k], odd) = axes(mode);
    let m = [r.x_axis.to_array(), r.y_axis.to_array(), r.z_axis.to_array()];
    let cy = m[i][i].hypot(m[i][j]);
    let mut a = [0.0; 3];
    let mut b = [0.0; 3];
    if cy > 16.0 * f32::EPSILON as f64 {
        a[i] = m[j][k].atan2(m[k][k]);
        a[j] = (-m[i][k]).atan2(cy);
        a[k] = m[i][j].atan2(m[i][i]);
        b[i] = (-m[j][k]).atan2(-m[k][k]);
        b[j] = (-m[i][k]).atan2(-cy);
        b[k] = (-m[i][j]).atan2(-m[i][i]);
    } else {
        a[i] = (-m[k][j]).atan2(m[j][j]);
        a[j] = (-m[i][k]).atan2(cy);
        b = a;
    }
    if odd { a = a.map(|x| -x); b = b.map(|x| -x); }
    [a, b]
}

/// The solution with the smaller angles.
pub fn euler(r: &DMat3, mode: RotationMode) -> DVec3 {
    let [a, b] = euler2(r, mode);
    let sum = |v: [f64; 3]| v.iter().map(|x| x.abs()).sum::<f64>();
    DVec3::from_array(if sum(a) > sum(b) { b } else { a })
}

/// The solution closest to `prev`, unwrapped by whole turns, so that animation curves do not jump.
pub fn euler_compatible(r: &DMat3, mode: RotationMode, prev: DVec3) -> DVec3 {
    let near = |v: [f64; 3]| {
        let mut o = DVec3::from_array(v);
        for i in 0..3 {
            let d = o[i] - prev[i];
            if d.abs() > std::f64::consts::PI { o[i] -= (d / std::f64::consts::TAU).round() * std::f64::consts::TAU; }
        }
        o
    };
    let [a, b] = euler2(r, mode);
    let (a, b) = (near(a), near(b));
    if (a - prev).abs().element_sum() > (b - prev).abs().element_sum() { b } else { a }
}

/// Rest rotation of a bone pointing along `dir` with zero roll: the shortest rotation from +Y.
pub fn bone_axes(dir: DVec3) -> DMat3 {
    let n = dir.try_normalize().unwrap_or(DVec3::Y);
    let (x, y, z) = (n.x, n.y, n.z);
    let alt = x * x + z * z;
    let mut theta = 1.0 + y;
    if theta > 6.1e-3 || alt > 2.5e-4 * 2.5e-4 {
        if theta <= 6.1e-3 { theta = alt * 0.5 + alt * alt * 0.125; }
        DMat3::from_cols(DVec3::new(1.0 - x * x / theta, -x, -x * z / theta), n, DVec3::new(-x * z / theta, -z, 1.0 - z * z / theta))
    } else {
        DMat3::from_cols(DVec3::new(-1.0, 0.0, 0.0), DVec3::new(0.0, -1.0, 0.0), DVec3::Z)
    }
}

/// Roll of a bone whose axes are the columns of `m`.
pub fn bone_roll(m: &DMat3) -> f64 {
    let y = m.y_axis.try_normalize().unwrap_or(DVec3::Y);
    let r = bone_axes(y).transpose() * *m;
    r.z_axis.x.atan2(r.z_axis.z)
}

/// Armature-space matrix of a rest bone, at its head.
pub fn bone_matrix(head: DVec3, tail: DVec3, roll: f64) -> DMat4 {
    let dir = (tail - head).try_normalize().unwrap_or(DVec3::Y);
    let r = DMat3::from_axis_angle(dir, roll) * bone_axes(dir);
    DMat4::from_cols(r.x_axis.extend(0.0), r.y_axis.extend(0.0), r.z_axis.extend(0.0), head.extend(1.0))
}

/// Columns normalised (scale removed), translation kept.
pub fn normalized(m: &DMat4) -> DMat4 {
    let n = |c: xen_core::glam::DVec4| c.truncate().normalize_or_zero().extend(0.0);
    DMat4::from_cols(n(m.x_axis), n(m.y_axis), n(m.z_axis), m.w_axis)
}

/// Inverse that leaves a singular matrix (a zero scale) usable instead of producing infinities.
pub fn inverse(m: &DMat4) -> DMat4 {
    let d = m.determinant();
    if d.is_finite() && d.abs() > 1e-30 { return m.inverse(); }
    let mut k = *m;
    for (i, c) in [&mut k.x_axis, &mut k.y_axis, &mut k.z_axis].into_iter().enumerate() { if c.truncate().length() < 1e-8 { c[i] += 1e-8; } }
    let d = k.determinant();
    if d.is_finite() && d.abs() > 1e-30 { k.inverse() } else { DMat4::IDENTITY }
}

/// "X".."-Z" as a unit vector.
pub fn axis(name: &str) -> Option<DVec3> {
    Some(match name { "X" => DVec3::X, "Y" => DVec3::Y, "Z" => DVec3::Z, "-X" => DVec3::NEG_X, "-Y" => DVec3::NEG_Y, "-Z" => DVec3::NEG_Z, _ => return None })
}

/// Rotation taking the frame (forward `f`, up `u`) to Blender's (forward +Y, up +Z).
pub fn to_blender_axes(f: DVec3, u: DVec3) -> DMat4 {
    let from = DMat3::from_cols(f.cross(u), f, u);
    let to = DMat3::from_cols(DVec3::X, DVec3::Y, DVec3::Z);
    DMat4::from_mat3(to * from.transpose())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn roll_round_trips() {
        for (dir, roll) in [(DVec3::new(0.3, 0.5, -0.8), 0.7), (DVec3::new(0.0, -1.0, 0.0), -2.0), (DVec3::new(1e-5, -1.0, 0.0), 0.4), (DVec3::Z, 3.0)] {
            let m = bone_matrix(DVec3::ZERO, dir, roll);
            assert!((bone_roll(&DMat3::from_mat4(m)) - roll).abs() < 1e-4, "{dir:?} {roll}");
            assert!((DMat3::from_mat4(m).determinant() - 1.0).abs() < 1e-4);
        }
    }
    #[test]
    fn euler_matches_core_order() {
        for mode in [RotationMode::Xyz, RotationMode::Xzy, RotationMode::Yxz, RotationMode::Yzx, RotationMode::Zxy, RotationMode::Zyx] {
            let e = DVec3::new(0.3, -0.5, 0.9);
            let q = mode.euler_quat(e.as_vec3());
            let r = DMat3::from_quat(q.as_dquat().normalize());
            assert!((euler(&r, mode) - e).length() < 1e-6, "{mode:?} {:?}", euler(&r, mode));
        }
    }
    #[test]
    fn y_up_file_axes_become_a_quarter_turn_about_x() {
        let m = to_blender_axes(DVec3::NEG_Z, DVec3::Y);
        assert!(m.abs_diff_eq(DMat4::from_rotation_x(std::f64::consts::FRAC_PI_2), 1e-12));
    }
}

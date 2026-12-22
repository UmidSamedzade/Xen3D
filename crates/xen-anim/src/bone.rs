//! Rest bones: Blender's roll convention, and helpers that answer "which way does this bone bend".
use crate::math::*;
use xen_core::{glam::DMat3, Bone, DMat4, DVec3, Mat3, Mat4, Result, Vec3, XenError};

/// The bone's axes for a direction and roll: the shortest turn from +Y to the direction, then the roll about it.
/// Straight down (-Y) has no shortest turn; a half turn about Z is the convention there.
pub fn axes_from_roll(dir: DVec3, roll: f64) -> DMat3 {
    let Some(d) = dir.try_normalize() else { return DMat3::from_axis_angle(DVec3::Y, roll) };
    let (t, side) = (1.0 + d.y, d.x * d.x + d.z * d.z);
    let base = if t > 6.1e-3 || side > 6.25e-8 {
        // Near -Y, 1 + y loses its digits: use its series in x and z.
        let t = if t > 6.1e-3 { t } else { side * 0.5 + side * side * 0.125 };
        DMat3::from_cols(DVec3::new(1.0 - d.x * d.x / t, -d.x, -d.x * d.z / t), d, DVec3::new(-d.x * d.z / t, -d.z, 1.0 - d.z * d.z / t))
    } else { DMat3::from_diagonal(DVec3::new(-1.0, -1.0, 1.0)) };
    DMat3::from_axis_angle(d, roll) * base
}
/// Bone to armature space: Y along the bone, origin at the head.
pub fn bone_matrix(b: &Bone) -> DMat4 { let h = b.head.as_dvec3(); compose(axes_from_roll(b.tail.as_dvec3() - h, b.roll as f64), h) }
pub fn bone_rest_matrix(b: &Bone) -> Mat4 { bone_matrix(b).as_mat4() }
/// The roll that gives these bone axes (`EditBone.matrix` set from outside, FBX import).
pub fn roll_from_matrix(m: &Mat3) -> f32 {
    let m = normalized(&m.as_dmat3()); let r = axes_from_roll(m.y_axis, 0.0).transpose() * m; r.z_axis.x.atan2(r.z_axis.z) as f32
}
/// `EditBone.align_roll`: the roll that turns the bone's Z axis toward `axis`. A bone along `axis` gives 0.
pub fn align_roll(b: &Bone, axis: Vec3) -> f32 {
    let d = (b.tail - b.head).as_dvec3().normalize_or_zero(); let a = axis.as_dvec3().normalize_or_zero(); let p = a - d * a.dot(d);
    if p.length() < 1e-6 { return 0.0; }
    let z = axes_from_roll(d, 0.0).z_axis; z.cross(p).dot(d).atan2(z.dot(p)) as f32
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis { X, Z }
/// How to turn a bone so that its tail moves toward a direction.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bend {
    /// The local axis to rotate about (`rotation_euler[0]` or `[2]`).
    pub axis: Axis,
    /// +1: a positive angle bends the tail that way; -1: a negative one.
    pub sign: f32,
    /// Degrees between where the tail goes and the wanted direction, seen across the bone. 0: straight there; 45: worst.
    /// Set the roll with `roll_to_bend` to make it 0.
    pub off_degrees: f32,
}
/// Which local axis and sign bend this bone's tail toward `toward` (armature space).
pub fn bend_axis(b: &Bone, toward: Vec3) -> Result<Bend> {
    let (r, to) = (m3(&bone_matrix(b)), toward.as_dvec3()); let y = r.y_axis; let t = to - y * to.dot(y);
    if t.length() <= 1e-6 * to.length() { return Err(XenError::invalid(format!("bone '{}' already points along {toward}, so no bend moves its tail that way; give a direction across the bone", b.name))); }
    // A turn about X by +a moves Y toward +Z; about Z by +a, toward -X.
    let t = t.normalize(); let (x, z) = (t.dot(r.z_axis), -t.dot(r.x_axis)); let (axis, v) = if x.abs() >= z.abs() { (Axis::X, x) } else { (Axis::Z, z) };
    Ok(Bend { axis, sign: if v < 0.0 { -1.0 } else { 1.0 }, off_degrees: v.abs().min(1.0).acos().to_degrees() as f32 })
}
/// The same for every bone of a chain (a finger): `toward` is where the tip should curl.
pub fn chain_bend(bones: &[&Bone], toward: Vec3) -> Result<Vec<Bend>> { bones.iter().map(|b| bend_axis(b, toward)).collect() }
/// The roll with which a turn about `axis` by a positive (`sign` > 0) or negative angle bends the tail toward `toward`.
pub fn roll_to_bend(b: &Bone, toward: Vec3, axis: Axis, sign: f32) -> Result<f32> {
    let d = (b.tail - b.head).as_dvec3().normalize_or_zero(); let t = toward.as_dvec3() * if sign < 0.0 { -1.0 } else { 1.0 };
    if d == DVec3::ZERO { return Err(XenError::invalid(format!("bone '{}' has no length", b.name))); }
    if (t - d * t.dot(d)).length() <= 1e-6 * t.length() { return Err(XenError::invalid(format!("bone '{}' points along {toward}; give a direction across the bone", b.name))); }
    // About X the tail goes to +Z. About Z it goes to -X, and Z = X x Y.
    let z = match axis { Axis::X => t, Axis::Z => (-t).cross(d) };
    Ok(align_roll(b, z.as_vec3()))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn bone(head: Vec3, tail: Vec3, roll: f32) -> Bone { Bone { name: "b".into(), parent: None, use_connect: false, head, tail, roll, use_deform: true, head_radius: 0.1, tail_radius: 0.05, envelope_distance: 0.25, inherit_scale: "FULL".into(), use_inherit_rotation: true, use_local_location: true, collections: vec![], props: Default::default(), custom: Default::default() } }
    #[test]
    fn bend_helpers_move_the_tail_where_they_say() {
        for i in 1..200 {
            let f = |k: f32| ((i as f32 * k).sin() * 43.0).fract(); let mut b = bone(Vec3::ZERO, Vec3::new(f(1.1), f(2.3), f(3.7)), f(5.1) * 3.0); let t = Vec3::new(f(7.7), f(8.9), f(9.3));
            // Really turn the bone and measure where the tail goes.
            let moved = |b: &Bone, axis: Axis, s: f64| {
                let r = m3(&bone_matrix(b)); let q = match axis { Axis::X => DMat3::from_rotation_x(s * 1e-4), Axis::Z => DMat3::from_rotation_z(s * 1e-4) };
                let y = r.y_axis; let t = t.as_dvec3(); ((r * q).y_axis - y).angle_between(t - y * t.dot(y)).to_degrees() as f32
            };
            let h = bend_axis(&b, t).unwrap(); assert!((moved(&b, h.axis, h.sign as f64) - h.off_degrees).abs() < 0.05 && h.off_degrees <= 45.01);
            assert!((axes_from_roll((b.tail - b.head).as_dvec3(), roll_from_matrix(&Mat3::from_mat4(bone_rest_matrix(&b))) as f64).z_axis - bone_matrix(&b).z_axis.truncate()).length() < 1e-4);
            for (axis, s) in [(Axis::X, 1.0), (Axis::X, -1.0), (Axis::Z, 1.0), (Axis::Z, -1.0)] {
                b.roll = roll_to_bend(&b, t, axis, s).unwrap(); let h = bend_axis(&b, t).unwrap();
                assert!(h.axis == axis && h.sign == s && h.off_degrees < 0.1, "{h:?}"); assert!(moved(&b, axis, s as f64) < 0.2);
            }
        }
    }
}

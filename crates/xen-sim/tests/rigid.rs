//! Rigid bodies against known mechanics, and against what Blender 5.2.1 gives for the same scene (numbers in the comments were read off it).
use xen_core::glam::{Quat, Vec3};
use xen_sim::rigid::*;

const G: Vec3 = Vec3::new(0.0, 0.0, -9.81);
fn still() -> BodyDef { BodyDef { active: false, ..Default::default() } }
fn ground() -> BodyDef { BodyDef { pos: Vec3::new(0.0, 0.0, -1.0), shape: Shape::Box(Vec3::new(20.0, 20.0, 1.0)), ..still() } }
fn free() -> BodyDef { BodyDef { linear_damping: 0.0, angular_damping: 0.0, deactivate: None, ..Default::default() } }
fn frames(w: &mut Rigid, n: usize) -> Vec<Vec<Pos>> { (0..n).map(|_| { w.step(1.0 / 24.0, 10, 10, G, &[]); w.state() }).collect() }

#[test]
fn free_fall_is_blenders() {
    let mut w = Rigid::new(&[BodyDef { pos: Vec3::Z * 10.0, ..Default::default() }], &[]).unwrap(); let z: Vec<f32> = frames(&mut w, 24).iter().map(|f| f[0].pos.z).collect();
    for (f, want) in [(2, 9.99064), (3, 9.96427), (10, 9.30608), (20, 6.94253), (25, 5.14063)] { assert!((z[f - 2] - want).abs() < 2e-3, "frame {f}: {} not {want}", z[f - 2]); }
}
#[test]
fn a_bounce_gives_back_what_restitution_says() {
    for e in [1.0f32, 0.5] {
        let mut w = Rigid::new(&[BodyDef { restitution: 1.0, ..ground() }, BodyDef { pos: Vec3::Z * 5.0, shape: Shape::Sphere(1.0), restitution: e, ..free() }], &[]).unwrap(); let z: Vec<f32> = frames(&mut w, 60).iter().map(|f| f[1].pos.z).collect();
        let low = (1..59).find(|&i| z[i] < z[i - 1] && z[i] <= z[i + 1]).unwrap(); let top = z[low..].iter().take(30).fold(0.0f32, |a, b| a.max(*b)) - 1.0; let want = 4.0 * e * e; assert!((top - want).abs() < 0.08 * 4.0, "e {e}: {top} not {want}");
    }
}
#[test]
fn friction_holds_up_to_its_angle() {
    let a = 20f32.to_radians(); let turn = Quat::from_rotation_y(a);
    for (mu, holds) in [(0.5f32, false), (0.7, true)] {
        let mut w = Rigid::new(&[BodyDef { rot: turn, shape: Shape::Box(Vec3::new(20.0, 20.0, 1.0)), friction: mu, ..still() }, BodyDef { pos: turn * Vec3::Z * 2.0, rot: turn, friction: mu, ..free() }], &[]).unwrap(); let f = frames(&mut w, 49); let d = (f[48][1].pos - turn * Vec3::Z * 2.0).length();
        let t = 49.0 / 24.0; let want = if holds { 0.0 } else { 0.5 * 9.81 * (a.sin() - mu * mu * a.cos()) * t * t }; assert!((d - want).abs() < 0.03 + want * 0.05, "mu {mu}: slid {d}, not {want}");
    }
}
#[test]
fn margins_lie_where_blender_has_them() {
    let sheet = Shape::Mesh { verts: vec![Vec3::new(-9.0, -9.0, 0.0), Vec3::new(9.0, -9.0, 0.0), Vec3::new(9.0, 9.0, 0.0), Vec3::new(-9.0, 9.0, 0.0)], tris: vec![[0, 1, 2], [0, 2, 3]] };
    let floor = [ground(), BodyDef { shape: sheet, pos: Vec3::ZERO, ..still() }]; let s = [(Shape::Box(Vec3::ONE), [1.0, 1.04]), (Shape::Sphere(1.0), [1.0, 1.0]), (Shape::Cylinder { radius: 1.0, half: 1.0 }, [1.0, 1.04]), (Shape::Cone { radius: 1.0, half: 1.0 }, [1.04, 1.08]), (Shape::Capsule { radius: 1.0, half: 0.0 }, [1.0, 1.04])];
    for (shape, want) in s { for k in 0..2 { let mut w = Rigid::new(&[floor[k].clone(), BodyDef { pos: Vec3::Z * 1.5, shape: shape.clone(), ..Default::default() }], &[]).unwrap(); let z = frames(&mut w, 100)[99][1].pos.z; assert!((z - want[k]).abs() < 0.006, "{shape:?} on floor {k}: {z} not {}", want[k]); } }
}
#[test]
fn a_tower_stands_and_falls_asleep() {
    let mut b = vec![ground()]; b.extend((0..10).map(|i| BodyDef { pos: Vec3::Z * (1.0 + 2.0 * i as f32), ..Default::default() })); let mut w = Rigid::new(&b, &[]).unwrap(); let f = frames(&mut w, 150);
    for i in 0..10 { let p = f[149][i + 1].pos; assert!((p - Vec3::Z * (1.0 + 2.0 * i as f32)).length() < 0.03, "box {i} at {p}"); } assert!(w.asleep());
}
fn pair(j: JointKind, axes: [Axis; 6], rot: Quat, n: usize) -> Vec<Pos> {
    let half = Shape::Box(Vec3::splat(0.5)); let mut w = Rigid::new(&[BodyDef { shape: half.clone(), ..still() }, BodyDef { pos: Vec3::X * 1.5, shape: half, groups: 2, ..free() }], &[JointDef { kind: j, a: Some(0), b: Some(1), pos: Vec3::X * 0.75, rot, axes, enabled: true, collide: false, breaking: None }]).unwrap(); frames(&mut w, n).iter().map(|f| f[1]).collect()
}
fn lim(l: f32, u: f32) -> Axis { Axis { limit: Some([l, u]), ..Default::default() } }
#[test]
fn a_pendulum_swings_as_in_blender_and_keeps_its_energy() {
    let p = pair(JointKind::Point, Default::default(), Quat::IDENTITY, 240); for (f, x, z) in [(10, 1.321, -0.486), (20, 0.173, -0.48), (30, 0.0, -0.007), (40, 0.361, -0.642)] { let q = p[f - 2].pos; assert!((q - Vec3::new(x, 0.0, z)).length() < 0.03, "frame {f}: {q}"); }
    let e = |p: &Pos| 9.81 * p.pos.z + 0.5 * p.vel.length_squared() + 0.5 / 6.0 * p.spin.length_squared(); let drift = p.iter().map(|p| e(p).abs()).fold(0.0, f32::max); assert!(drift < 1.5, "energy off by {drift} of 14.7 J after 7 swings");
}
#[test]
fn limits_hold_on_the_side_blender_holds_them() {
    let mut a: [Axis; 6] = Default::default(); a[5] = lim(-0.3, 0.8); let p = pair(JointKind::Hinge, a, Quat::from_rotation_x(std::f32::consts::FRAC_PI_2), 60)[59]; assert!((p.pos - Vec3::new(1.272, 0.0, -0.538)).length() < 0.02, "hinge {}", p.pos);
    let down = Quat::from_rotation_y(std::f32::consts::FRAC_PI_2); let mut a: [Axis; 6] = Default::default(); a[0] = lim(-0.5, 1.2); for (r, z) in [(down, -1.2), (down.inverse(), -0.5)] { let p = pair(JointKind::Slider, a, r, 60)[59]; assert!((p.pos - Vec3::new(1.5, 0.0, z)).length() < 0.02, "slider {}", p.pos); }
    let z = lim(0.0, 0.0); let p = pair(JointKind::Generic, [z, z, z, z, lim(-0.2, 0.7), z], Quat::IDENTITY, 60)[59]; assert!((p.pos - Vec3::new(1.485, 0.0, -0.149)).length() < 0.02, "generic {}", p.pos);
}
#[test]
fn a_spring_swings_at_its_frequency() {
    let z = lim(0.0, 0.0); let s = Axis { spring: Some([20.0, 0.0]), ..Default::default() }; let p = pair(JointKind::Generic, [z, z, s, z, z, z], Quat::IDENTITY, 95);
    for (f, want) in [(8, -0.366), (16, -0.953), (32, -0.059), (52, -0.979), (68, -0.001), (96, -0.285)] { assert!((p[f - 2].pos.z - want).abs() < 0.04, "frame {f}: {} not {want}", p[f - 2].pos.z); }
}
#[test]
fn motors_push_with_their_force_and_overloads_break() {
    let half = Shape::Box(Vec3::splat(0.5)); let go = |axes: [Axis; 6], kind, breaking| { let w = Rigid::new(&[BodyDef { shape: half.clone(), ..still() }, BodyDef { pos: Vec3::X * 1.5, shape: half.clone(), groups: 2, ..free() }], &[JointDef { kind, a: Some(0), b: Some(1), pos: Vec3::X * 0.75, rot: Quat::IDENTITY, axes, enabled: true, collide: false, breaking }]).unwrap(); w };
    let mut a: [Axis; 6] = Default::default(); a[0].motor = Some([2.0, 1.0]); let mut w = go(a, JointKind::Generic, None); for _ in 0..39 { w.step(1.0 / 24.0, 10, 10, Vec3::ZERO, &[]); } let x = w.state()[1].pos.x; assert!((x - 0.176).abs() < 0.03, "{x}");
    for (t, breaks) in [(0.035, true), (0.05, false)] { let mut w = go(Default::default(), JointKind::Fixed, Some(t)); let z = frames(&mut w, 29)[28][1].pos.z; assert_eq!(z < -1.0, breaks, "threshold {t}: {z}"); }
}
#[test]
fn animated_bodies_carry_and_throw() {
    let mut w = Rigid::new(&[BodyDef { kinematic: true, shape: Shape::Box(Vec3::new(3.0, 3.0, 0.5)), ..still() }, BodyDef { pos: Vec3::Z * 1.5, ..free() }], &[]).unwrap(); for f in 1..=24 { w.step(1.0 / 24.0, 10, 10, G, &[Drive { target: Some((Vec3::Z * f as f32 / 12.0, Quat::IDENTITY)), ..Default::default() }, Default::default()]); } let p = w.state()[1]; assert!((p.pos.z - 3.5).abs() < 0.02 && (p.vel.z - 2.0).abs() < 0.1, "{p:?}");
}
#[test]
fn bad_input_is_an_error() {
    assert!(Rigid::new(&[BodyDef { shape: Shape::Mesh { verts: vec![], tris: vec![] }, ..Default::default() }], &[]).is_err()); assert!(Rigid::new(&[BodyDef { pos: Vec3::NAN, ..Default::default() }], &[]).is_err()); assert!(Rigid::new(&[BodyDef { shape: Shape::Hull(vec![]), ..Default::default() }], &[]).is_err());
}
#[test]
fn a_box_dropped_off_centre_on_another_stays_there() {
    // In Blender it ends 0.3 up and within 2 mm of where it fell, for each of these.
    let cube = |x: f32, z: f32| BodyDef { pos: Vec3::new(x, 0.0, z), shape: Shape::Box(Vec3::splat(0.1)), margin: 0.001, friction: 0.5, ..free() };
    for off in [0.02, 0.05, 0.08] { let mut w = Rigid::new(&[ground(), cube(0.0, 1.0), cube(off, 1.5)], &[]).unwrap(); let p = frames(&mut w, 120).pop().unwrap()[2].pos; assert!((p.z - 0.3).abs() < 0.01 && (p.x - off).abs() < 0.03, "off {off}: {p}"); }
}

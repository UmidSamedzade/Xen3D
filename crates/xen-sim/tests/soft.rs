//! Soft bodies against Blender 5.2.1 (numbers read off it) and plain statics.
use xen_core::{glam::{Mat4, Vec3}, Mesh, PropBag};
use xen_sim::{contact::Surface, cloth::triangles, soft::*};
const G: Vec3 = Vec3::new(0.0, 0.0, -9.81);
fn strip(n: usize, l: f32) -> Mesh { let p = (0..=n).flat_map(|j| [Vec3::new(0.0, 0.0, -(j as f32) * l), Vec3::new(l, 0.0, -(j as f32) * l)]).collect(); let f = (0..n as u32).map(|j| [2 * j, 2 * j + 1, 2 * j + 3, 2 * j + 2]); let mut m = Mesh::from_polygons("s", p, &[], f).unwrap(); m.vertex_groups = vec!["g".into()]; m.weights = (0..2 * n + 2).map(|v| [(0u16, (v < 2) as u8 as f32)].into_iter().collect()).collect(); m }
fn bag(v: &[(&str, f32)], on: &[(&str, bool)]) -> PropBag { let mut b = PropBag::new("types/SoftBodySettings"); for (k, x) in v { b.set(k, *x).unwrap(); } for (k, x) in on { b.set(k, *x).unwrap(); } b }
fn go(s: &mut Soft, b: &PropBag, at: &Mesh, n: usize, solid: &[Surface]) { for _ in 0..n { s.frame(&at.positions, b, G, &mut |_, _, _| {}, solid).unwrap(); } }
#[test]
fn it_falls_and_is_held_as_in_blender() {
    let m = strip(1, 1.0); let b = bag(&[], &[("use_goal", false), ("use_edges", false)]); let mut s = Soft::new(&m, Mat4::IDENTITY, &b).unwrap(); go(&mut s, &b, &m, 39, &[]); let z = s.fabric.pos[0].z; assert!((z + 7.0157).abs() < 0.1, "{z}");
    let b = bag(&[("goal_friction", 30.0)], &[("use_edges", false)]); let mut s = Soft::new(&m, Mat4::IDENTITY, &b).unwrap(); go(&mut s, &b, &m, 400, &[]); let z = s.fabric.pos[0].z; let want = -0.00981 / (0.5 * 0.7f32.powi(4)); assert!((z - want).abs() < 0.002, "{z} not {want}");
}
#[test]
fn edges_stretch_as_in_blender() {
    for (l, pull, want) in [(0.1, 0.5, 0.5147), (0.2, 0.5, 1.0292), (0.1, 0.9, 0.5016)] { let m = strip(5, l); let mut b = bag(&[("goal_min", 0.0), ("goal_max", 1.0), ("pull", pull), ("push", pull)], &[]); b.set("vertex_group_goal", "g").unwrap(); let mut s = Soft::new(&m, Mat4::IDENTITY, &b).unwrap(); go(&mut s, &b, &m, 250, &[]); let z = -s.fabric.pos[10].z; assert!((z - want).abs() < 0.0008, "length {l}, pull {pull}: {z} not {want}"); }
}
#[test]
fn a_ball_rests_on_the_floor_and_keeps_its_size() {
    let mut m = xen_mesh::prim::uv_sphere(32, 16, 0.5).unwrap(); for p in &mut m.positions { p.z += 1.0; } let b = bag(&[("pull", 0.9), ("push", 0.9), ("bend", 5.0)], &[("use_goal", false)]); let mut s = Soft::new(&m, Mat4::IDENTITY, &b).unwrap(); let f = xen_mesh::prim::uv_sphere(8, 8, 1.0).unwrap(); let _ = triangles(&f); let floor = Surface::new(vec![[0, 1, 2], [0, 2, 3]], vec![Vec3::new(-3.0, -3.0, 0.0), Vec3::new(3.0, -3.0, 0.0), Vec3::new(3.0, 3.0, 0.0), Vec3::new(-3.0, 3.0, 0.0)]);
    go(&mut s, &b, &m, 200, &[floor]); let p = &s.fabric.pos; let (lo, hi) = p.iter().fold((9f32, -9f32), |(l, h), p| (l.min(p.z), h.max(p.z))); assert!(lo > 0.005 && lo < 0.03 && hi - lo > 0.9 && hi - lo < 1.02, "{lo} .. {hi}");
}

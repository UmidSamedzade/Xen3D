//! Cloth against what Blender 5.2.1 gives for the same strips, sheets and balls (numbers were read off it), and against plain physics.
use xen_core::{glam::{Mat4, Vec3}, Mesh, PropBag};
use xen_sim::{cloth::*, contact::Surface};

const G: Vec3 = Vec3::new(0.0, 0.0, -9.81);
fn sheet(nx: usize, ny: usize, sx: f32, sy: f32, z: f32, hang: bool, pin: impl Fn(usize, usize) -> bool) -> Mesh {
    let mut p = vec![]; for j in 0..=ny { for i in 0..=nx { let (x, y) = ((i as f32 / nx as f32 - 0.5) * sx, j as f32 / ny as f32 * sy); p.push(if hang { Vec3::new(x, 0.0, z - y) } else { Vec3::new(x, y - sy / 2.0, z) }); } }
    let f = (0..ny).flat_map(|j| (0..nx).map(move |i| { let a = (j * (nx + 1) + i) as u32; let n = nx as u32 + 1; [a, a + 1, a + n + 1, a + n] })); let mut m = Mesh::from_polygons("c", p, &[], f).unwrap(); m.vertex_groups = vec!["pin".into()]; m.weights = (0..=ny).flat_map(|j| (0..=nx).map(move |i| (i, j))).map(|(i, j)| if pin(i, j) { [(0u16, 1f32)].into_iter().collect() } else { Default::default() }).collect(); m
}
fn bag(kind: &str, v: &[(&str, f32)]) -> PropBag { let mut b = PropBag::new(kind); for (k, x) in v { b.set(k, *x).unwrap(); } b }
struct Run { c: Cloth, s: PropBag, at: Vec<Vec3>, solids: Vec<Surface>, g: Vec3 }
impl Run {
    fn new(m: &Mesh, v: &[(&str, f32)], hit: &[(&str, f32)]) -> Self { let mut s = bag("types/ClothSettings", v); s.set("vertex_group_mass", "pin").unwrap(); let mut h = bag("types/ClothCollisionSettings", hit); if !hit.is_empty() { h.set("use_self_collision", hit.iter().any(|x| x.0 == "self_distance_min")).unwrap(); } Self { c: Cloth::new(m, None, Mat4::IDENTITY, &s, &h).unwrap(), s, at: m.positions.clone(), solids: vec![], g: G } }
    fn go(&mut self, n: usize) -> &[Vec3] { for _ in 0..n { self.c.frame(&self.at, &self.s, self.g, &mut |_, _, _| {}, &self.solids).unwrap(); } &self.c.fabric.pos }
}
fn mean(p: &[Vec3]) -> Vec3 { p.iter().sum::<Vec3>() / p.len() as f32 }

#[test]
fn it_falls_as_in_blender() {
    let m = sheet(10, 10, 2.0, 2.0, 0.0, false, |_, _| false); for (air, want) in [(1.0, [-0.0785, -0.3669, -1.4592, -5.0653]), (0.0, [-0.0824, -0.4061, -1.7893, -7.4987])] { let mut r = Run::new(&m, &[("air_damping", air)], &[]); let mut f = 1; for (to, w) in [5, 10, 20, 40].iter().zip(want) { let z = mean(r.go(to - f)).z; f = *to; assert!((z - w).abs() < 0.004 * w.abs() + 1e-3, "air {air}, frame {to}: {z} not {w}"); } }
}
#[test]
fn it_stretches_as_in_blender() {
    for (nx, ny, sx, shear, want) in [(1, 10, 0.1, 0.0, 1.016186), (1, 10, 0.1, 2.0, 1.008513), (4, 10, 0.4, 2.0, 1.006609), (1, 5, 0.2, 2.0, 1.004631), (1, 10, 0.05, 0.0, 1.013315)] {
        let mut r = Run::new(&sheet(nx, ny, sx, 1.0, 0.0, true, |_, j| j == 0), &[("tension_stiffness", 1.0), ("shear_stiffness", shear)], &[]); let z = -r.go(150)[ny * (nx + 1) + nx / 2].z; assert!((z - want).abs() < 4e-4, "{nx} x {ny}, shear {shear}: {z} not {want}");
    }
}
#[test]
fn it_bends_as_in_blender() {
    for (nx, ny, sx, sy, b, x, z) in [(5, 1, 0.5, 0.1, 10.0, 0.0566, -0.3334), (5, 1, 0.5, 0.1, 40.0, 0.2144, -0.1643), (5, 1, 1.0, 0.2, 10.0, 0.2925, -0.5226), (5, 2, 0.5, 0.2, 10.0, 0.0951, -0.3074), (10, 1, 0.5, 0.05, 40.0, -0.1017, -0.4293)] {
        let mut r = Run::new(&sheet(nx, ny, sx, sy, 0.0, false, |i, _| i <= 1), &[("bending_stiffness", b)], &[]); let p = r.go(250)[nx]; assert!((p.x - x).abs() < 0.05 * sx && (p.z - z).abs() < 0.05 * sx, "{nx} x {ny} at {b}: {p} not {x}, {z}");
    }
}
#[test]
fn part_pins_give_way() {
    for (w, want) in [(0.9, 0.0009), (0.5, 0.00942)] { let mut m = sheet(1, 1, 0.1, 0.1, 0.0, true, |_, j| j == 0); for v in 0..2 { m.weights[v][0].1 = w; } let z = -Run::new(&m, &[], &[]).go(150)[0].z; assert!((z - want).abs() < 2e-4, "weight {w}: {z} not {want}"); }
}
fn ball(n: u32) -> Mesh { let mut m = xen_mesh::prim::ico_sphere(n, 1.0).unwrap(); m.vertex_groups = vec!["pin".into()]; m }
#[test]
fn pressure_blows_it_up_as_in_blender() {
    for (p, k, want) in [(5.0, 15.0, 1.0294), (20.0, 15.0, 1.1455), (20.0, 60.0, 1.0298)] { let mut r = Run::new(&ball(3), &[("uniform_pressure_force", p), ("tension_stiffness", k)], &[]); r.s.set("use_pressure", true).unwrap(); r.g = Vec3::ZERO; let q = r.go(200); let l = q.iter().map(|p| p.length()).sum::<f32>() / q.len() as f32; assert!((l - want).abs() < 0.12 * (want - 1.0), "pressure {p}, stiffness {k}: {l} not {want}"); }
}
#[test]
fn a_sheet_lies_on_a_ball_and_on_the_floor() {
    let b = xen_mesh::prim::uv_sphere(64, 32, 0.5).unwrap(); let mut r = Run::new(&sheet(20, 20, 2.0, 2.0, 0.7, false, |_, _| false), &[], &[]); r.solids = vec![Surface::new(triangles(&b), b.positions.clone())]; let p = r.go(99); let near = p.iter().map(|p| p.length()).fold(9.0, f32::min); let (hi, lo) = p.iter().fold((-9f32, 9f32), |(h, l), p| (h.max(p.z), l.min(p.z)));
    // Blender: nearest 0.531, top 0.534, lowest -0.589, mean 0.051, mean radius 0.535.
    assert!(near > 0.52 && near < 0.54 && (hi - 0.534).abs() < 0.01, "nearest {near}, top {hi}"); let m = mean(p); let rad = p.iter().map(|p| p.truncate().length()).sum::<f32>() / p.len() as f32; assert!((lo + 0.589).abs() < 0.12 && (m.z - 0.051).abs() < 0.05 && (rad - 0.535).abs() < 0.05, "lowest {lo}, mean {}, radius {rad}", m.z);
    let f = Mesh::from_polygons("f", vec![Vec3::new(-3.0, -3.0, 0.0), Vec3::new(3.0, -3.0, 0.0), Vec3::new(3.0, 3.0, 0.0), Vec3::new(-3.0, 3.0, 0.0)], &[], [[0u32, 1, 2, 3]]).unwrap(); let mut r = Run::new(&sheet(20, 20, 2.0, 2.0, 0.1, false, |_, _| false), &[], &[]); r.solids = vec![Surface::new(triangles(&f), f.positions.clone())]; let p = r.go(60); let (hi, lo) = p.iter().fold((-9f32, 9f32), |(h, l), p| (h.max(p.z), l.min(p.z))); assert!(lo > 0.031 && hi < 0.037, "floor: {lo} .. {hi}");
}
#[test]
fn friction_holds_it_on_a_slope() {
    let a = 10f32.to_radians(); let turn = Mat4::from_rotation_y(a); let board: Vec<Vec3> = [[-20.0, -20.0], [20.0, -20.0], [20.0, 20.0], [-20.0, 20.0]].map(|[x, y]| turn.transform_point3(Vec3::new(x, y, 0.0))).to_vec();
    for (mu, want) in [(0.0, 3.0604), (5.0, 2.2111), (20.0, 0.0)] { let mut m = sheet(4, 4, 0.5, 0.5, 0.034, false, |_, _| false); m.transform(&turn); let mut r = Run::new(&m, &[("air_damping", 0.0)], &[]); let mut s = Surface::new(vec![[0, 1, 2], [0, 2, 3]], board.clone()); s.friction = mu; r.solids = vec![s]; let from = mean(&m.positions).x; let x = mean(r.go(60)).x - from; assert!((x - want).abs() < 0.03 + 0.03 * want, "friction {mu}: slid {x}, not {want}"); }
}
#[test]
fn it_does_not_pass_through_itself() {
    // Hung by one edge above a floor: it folds onto itself.
    let f = Surface::new(vec![[0, 1, 2], [0, 2, 3]], vec![Vec3::new(-3.0, -3.0, -1.0), Vec3::new(3.0, -3.0, -1.0), Vec3::new(3.0, 3.0, -1.0), Vec3::new(-3.0, 3.0, -1.0)]); let mut m = sheet(16, 40, 0.8, 2.0, 1.2, true, |_, _| false); for p in &mut m.positions { p.y += 0.02 * (p.z * 3.0).sin(); }
    let mut r = Run::new(&m, &[], &[("self_distance_min", 0.015)]); r.solids = vec![f]; let p = r.go(120).to_vec(); let q = Mesh { positions: p.clone(), ..m }; let x = xen_mesh::query::Bvh::new(&q).self_crossings().len(); assert_eq!(x, 0, "triangles cross"); assert!(p.iter().all(|p| p.z > -0.99));
}
#[test]
fn threads_do_not_change_it() {
    let go = |n| rayon::ThreadPoolBuilder::new().num_threads(n).build().unwrap().install(|| { let b = xen_mesh::prim::uv_sphere(32, 16, 0.5).unwrap(); let mut r = Run::new(&sheet(60, 60, 2.0, 2.0, 0.7, false, |_, _| false), &[], &[("self_distance_min", 0.015)]); r.solids = vec![Surface::new(triangles(&b), b.positions.clone())]; r.go(30).iter().flat_map(|p| p.to_array().map(f32::to_bits)).collect::<Vec<_>>() }); assert!(go(1) == go(7));
}

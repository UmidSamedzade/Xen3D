//! Trees and distances against brute force and geometry with known answers.
use xen_core::*;
use xen_mesh::{check::lint, ops, prim, query::*};

struct Rng(u64);
impl Rng { fn f(&mut self) -> f32 { self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); ((self.0 >> 40) as f32 / 16777216.0) * 2.0 - 1.0 } fn v(&mut self) -> Vec3 { Vec3::new(self.f(), self.f(), self.f()) } }
fn moved(mut m: Mesh, t: Vec3) -> Mesh { for p in &mut m.positions { *p += t; } m }
fn both(mut a: Mesh, b: &Mesh) -> Mesh { a.append(b); a }

#[test]
fn trees_agree_with_brute_force() {
    let mut r = Rng(3); for k in [1.0f32, 1e-5] {
        let p: Vec<Vec3> = (0..900).map(|_| r.v() * k).collect(); let t: Vec<[u32; 3]> = (0..300).map(|i| [i * 3, i * 3 + 1, i * 3 + 2]).collect(); let b = Bvh::from_tris(&p, &t); let one: Vec<Bvh> = t.iter().map(|t| Bvh::from_tris(&p, &[*t])).collect();
        for _ in 0..500 { let (o, d) = (r.v() * 2.0 * k, r.v()); let best = one.iter().filter_map(|b| b.ray_cast(o, d, f32::INFINITY)).map(|h| h.distance).fold(f32::INFINITY, f32::min); let h = b.ray_cast(o, d, f32::INFINITY); assert_eq!(h.map_or(f32::INFINITY, |h| h.distance), best); if let Some(h) = h { assert!(h.position.distance(o + d.normalize() * h.distance) < 1e-5 * k); assert!(b.occluded(o, d, h.distance * 1.001) && !b.occluded(o, d, h.distance * 0.999)); assert_eq!(b.ray_all(o, d, f32::INFINITY).len(), one.iter().filter(|b| b.ray_cast(o, d, f32::INFINITY).is_some()).count()); }
            let best = one.iter().filter_map(|b| b.nearest(o, f32::INFINITY)).map(|h| h.distance).fold(f32::INFINITY, f32::min); let h = b.nearest(o, f32::INFINITY).unwrap(); assert_eq!(h.distance, best); assert_eq!(b.nearest_range(o, best * 1.5).len(), one.iter().filter(|b| b.nearest(o, best * 1.5).is_some()).count()); assert!(b.nearest(o, best * 0.99).is_none()); }
        let kd = KdTree::new(&p); for _ in 0..300 { let q = r.v() * 1.2 * k; let mut all: Vec<(u32, f32)> = p.iter().zip(0..).map(|(p, i)| (i, p.distance_squared(q).sqrt())).collect(); all.sort_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0))); assert_eq!(kd.nearest(q), Some(all[0])); assert_eq!(kd.nearest_n(q, 7), all[..7]); let n = kd.range(q, 0.4 * k).len(); assert_eq!(n, all.iter().filter(|a| a.1 <= 0.4 * k).count()); }
        let u: Vec<Vec3> = p.iter().map(|p| *p + Vec3::splat(0.3 * k)).collect(); let c = Bvh::from_tris(&u, &t); let mut want = vec![]; for (i, x) in one.iter().enumerate() { for (j, t) in t.iter().enumerate() { if !x.overlap(&Bvh::from_tris(&u, &[*t])).is_empty() { want.push((i as u32, j as u32)); } } } assert!(want.len() > 100); assert_eq!(b.overlap(&c), want);
    }
    assert!(KdTree::new(&[]).nearest(Vec3::ZERO).is_none()); assert!(Bvh::from_tris(&[], &[]).ray_cast(Vec3::ZERO, Vec3::X, 1.0).is_none());
}
#[test]
fn rays_never_slip_through_shared_edges() {
    let m = prim::uv_sphere(64, 33, 1.0).unwrap(); let b = Bvh::new(&m); let mut r = Rng(9); for p in &m.positions { assert!(b.ray_cast(Vec3::ZERO, *p, 9.0).is_some()); } for e in &m.edges { let q = m.positions[e[0] as usize].lerp(m.positions[e[1] as usize], r.f().abs()); assert!(b.ray_cast(Vec3::ZERO, q, 9.0).is_some()); }
}
#[test]
fn inside_and_winding() {
    let m = prim::torus(48, 16, 1.0, 0.25).unwrap(); let b = Bvh::new(&m); let mut r = Rng(5); let mut n = 0; for _ in 0..4000 { let p = r.v() * Vec3::new(1.3, 1.3, 0.3); let d = (Vec2::new(Vec2::new(p.x, p.y).length() - 1.0, p.z)).length(); if (d - 0.25).abs() < 0.01 { continue; } n += 1; assert_eq!(point_inside(&b, p), d < 0.25, "{p} {d}"); } assert!(n > 3000);
    let mut open = prim::uv_sphere(32, 16, 1.0).unwrap(); ops::delete(&mut open, &ops::Geom::faces(vec![40]), ops::DeleteContext::FacesOnly).unwrap(); let b = Bvh::new(&open); assert!(point_inside(&b, Vec3::ZERO) && !point_inside(&b, Vec3::X * 1.5));
}
#[test]
fn clearances() {
    for k in [1.0f32, 1e-5] {
        let c = prim::cube(2.0 * k).unwrap(); let at = |t: Vec3| Mat4::from_translation(t * k); let id = Mat4::IDENTITY; let e = 2e-6 * k;
        let r = clearance(&c, &id, &c, &at(Vec3::new(2.5, 0.3, 0.0))).unwrap(); assert!((r.distance - 0.5 * k).abs() < e && r.penetration == 0.0 && (r.point_a.x - k).abs() < e && (r.point_b.x - 1.5 * k).abs() < e, "{r:?}");
        let r = clearance(&c, &id, &c, &at(Vec3::new(3.0, 3.0, 3.0))).unwrap(); assert!((r.distance - 3f32.sqrt() * k).abs() < e); // corner to corner
        let turn = Mat4::from_translation(Vec3::new(3.0, 0.0, 0.0) * k) * Mat4::from_rotation_z(std::f32::consts::FRAC_PI_4) * Mat4::from_rotation_x(std::f32::consts::FRAC_PI_4); let r = clearance(&c, &id, &c, &turn).unwrap(); assert!(r.distance > 0.0 && (r.point_a.distance(r.point_b) - r.distance).abs() < e);
        let r = clearance(&c, &id, &c, &at(Vec3::new(1.9, 0.2, 0.3))).unwrap(); assert!(r.distance == 0.0 && (r.penetration - 0.1 * k).abs() < e, "{r:?}");
        let s = prim::uv_sphere(64, 32, 0.5 * k).unwrap(); let r = clearance(&c, &id, &s, &id).unwrap(); assert!((r.distance - 0.5 * k).abs() < e && r.penetration > k * 0.7 && r.penetration < k * 0.7115, "{r:?}"); assert_eq!(mesh_distance(&c, &s).unwrap().distance, r.distance);
    }
    // Against brute force.
    let mut r = Rng(21); for _ in 0..20 { let soup = |r: &mut Rng, o: Vec3| { let p: Vec<Vec3> = (0..90).map(|_| r.v() + o).collect(); Bvh::from_tris(&p, &(0..30).map(|i| [i * 3, i * 3 + 1, i * 3 + 2]).collect::<Vec<_>>()) }; let (a, b) = (soup(&mut r, Vec3::ZERO), soup(&mut r, Vec3::new(1.9, 0.4, 0.2))); let d = bvh_distance(&a, &b).unwrap(); assert_eq!(d.distance == 0.0, !a.overlap(&b).is_empty()); assert!((d.point_a.distance(d.point_b) - d.distance).abs() < 1e-6); assert!(a.nearest(d.point_a, 1e-5).is_some() && b.nearest(d.point_b, 1e-5).is_some()); }
    assert!(mesh_distance(&prim::cube(1.0).unwrap(), &Mesh::default()).is_none());
}
#[test]
fn lint_names_each_fault() {
    let cube = prim::cube(2.0).unwrap(); let r = lint(&cube); assert!(r.closed && r.problems.is_empty() && r.islands == 1 && (r.volume - 8.0).abs() < 1e-6 && (r.area - 24.0).abs() < 1e-5 && (r.verts, r.edges, r.faces, r.tris) == (8, 12, 6, 12), "{r:?}");
    let mut m = cube.clone(); ops::delete(&mut m, &ops::Geom::faces(vec![0]), ops::DeleteContext::FacesOnly).unwrap(); let r = lint(&m); assert!(!r.closed && r.open_edges == 4 && r.problems.len() == 1);
    let mut m = cube.clone(); ops::reverse_faces(&mut m, Some(&[2])).unwrap(); assert_eq!(lint(&m).inconsistent_edges, 4); let mut m = cube.clone(); ops::reverse_faces(&mut m, None).unwrap(); let r = lint(&m); assert!(r.inverted_shells == 1 && r.volume < 0.0, "{:?}", r.problems);
    // A hollow: the inner shell faces in and that is right.
    let mut hole = prim::cube(1.0).unwrap(); ops::reverse_faces(&mut hole, None).unwrap(); let r = lint(&both(cube.clone(), &hole)); assert!(r.problems.is_empty() && r.islands == 2 && (r.volume - 7.0).abs() < 1e-6, "{:?}", r.problems);
    let r = lint(&both(cube.clone(), &moved(cube.clone(), Vec3::new(1.0, 1.1, 1.2)))); assert!(r.self_intersections == 6 && r.problems.len() == 1, "{r:?}"); let r = lint(&both(cube.clone(), &moved(cube.clone(), Vec3::X * 3.0))); assert!(r.problems.is_empty() && r.islands == 2);
    let r = lint(&both(cube.clone(), &cube)); assert_eq!((r.duplicate_verts, r.duplicate_faces, r.self_intersections), (8, 6, 0)); let m = Mesh::from_polygons("t", vec![Vec3::ZERO, Vec3::X, Vec3::X * 2.0, Vec3::Y, Vec3::Z], &[[1, 3]], [[0u32, 1, 2]]).unwrap(); let r = lint(&m); assert_eq!((r.zero_area_faces, r.loose_edges, r.loose_verts), (1, 1, 1));
    let fan = Mesh::from_polygons("t", vec![Vec3::ZERO, Vec3::Z, Vec3::X, Vec3::Y, -Vec3::X], &[], [[0u32, 1, 2], [0, 1, 3], [0, 1, 4]]).unwrap(); assert_eq!(lint(&fan).non_manifold_edges, 1); let e = lint(&Mesh::default()); assert!(e.problems.is_empty() && !e.closed);
    for s in [1e-5f32, 1e3] { for m in [prim::uv_sphere(32, 16, s), prim::torus(32, 12, s, s * 0.2), prim::ico_sphere(4, s), prim::cone(24, s, 0.0, s, prim::Cap::Tris)] { let r = lint(&m.unwrap()); assert!(r.closed && r.problems.is_empty(), "{:?}", r.problems); } }
}
#[test]
fn lint_finds_pieces_that_share_space() {
    let c = prim::cube(2.0).unwrap(); let long = |s: Vec3, t: Vec3| { let mut m = c.clone(); m.transform(&(Mat4::from_translation(t) * Mat4::from_scale(s))); m };
    let r = lint(&both(c.clone(), &moved(c.clone(), Vec3::X))); assert!(r.overlapping_pieces == 1 && r.self_intersections == 0 && r.problems.len() == 1, "{:?}", r.problems); // sides in one plane
    let r = lint(&both(long(Vec3::new(3.0, 1.0, 1.0), Vec3::ZERO), &long(Vec3::new(1.0, 3.0, 1.0), Vec3::ZERO))); assert!(!r.problems.is_empty(), "{r:?}"); // a cross, flush above and below: there a diagonal of a side goes through the other piece
    let r = lint(&both(c.clone(), &long(Vec3::new(1.0, 1.0, 0.5), Vec3::X * 2.0))); assert!(r.problems.is_empty() && r.warnings.is_empty(), "{:?}", r.problems); // only touching
    let r = lint(&both(c.clone(), &long(Vec3::splat(0.4), Vec3::ZERO))); assert!(r.problems.is_empty() && r.enclosed_pieces == 1 && r.warnings.len() == 1);
    let mut hole = long(Vec3::splat(0.8), Vec3::ZERO); ops::reverse_faces(&mut hole, None).unwrap(); let r = lint(&both(both(c.clone(), &hole), &long(Vec3::splat(0.4), Vec3::ZERO))); assert!(r.problems.is_empty() && r.warnings.is_empty(), "{:?}", r.warnings); // a ball in a hollow
}
#[test]
fn lint_finds_normals_and_folds() {
    let mut m = prim::uv_sphere(16, 8, 1.0).unwrap(); let n = m.corner_normals(); xen_mesh::normals::set_custom_normals(&mut m, &n).unwrap(); assert_eq!(lint(&m).inward_normals, 0); let back: Vec<Vec3> = n.iter().map(|n| -*n).collect(); xen_mesh::normals::set_custom_normals(&mut m, &back).unwrap(); let r = lint(&m); assert!(r.inward_normals == m.corners_len() && r.problems.len() == 1);
    let p = [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0), (0.5, 0.0005), (0.503, 0.003)].map(|(x, y)| Vec3::new(x, y, 0.0)).to_vec(); let m = Mesh::from_polygons("t", p, &[], [vec![0u32, 1, 2, 3, 4], vec![4, 3, 5]]).unwrap(); let r = lint(&m); assert_eq!((r.folded_faces, r.folded_faces_at), (1, vec![1]));
}
#[test]
fn assemblies() {
    let c = prim::cube(2.0).unwrap(); let part = |s: Vec3, t: Vec3| { let mut m = c.clone(); m.transform(&(Mat4::from_translation(t) * Mat4::from_scale(s))); m };
    let (x, y) = (part(Vec3::new(15.0, 1.0, 1.0), Vec3::ZERO), part(Vec3::new(1.0, 15.0, 1.0), Vec3::Z)); let r = clearance(&x, &Mat4::IDENTITY, &y, &Mat4::IDENTITY).unwrap(); assert!((r.penetration - 1.0).abs() < 0.01, "{r:?}"); // no corner of either lies in the other
    let l = [c.clone(), moved(c.clone(), Vec3::Z * 2.0), part(Vec3::new(5.0, 0.2, 0.2), Vec3::ZERO), part(Vec3::splat(0.05), Vec3::new(0.5, 0.5, 0.5)), both(moved(c.clone(), Vec3::X * 20.0), &moved(c.clone(), Vec3::new(0.0, 2.0, 0.0)))];
    let r = assembly(&l.iter().collect::<Vec<_>>(), &[true; 5], 1e-3); let j = |a, b| r.joints.iter().find(|j| (j.a, j.b) == (a, b)).unwrap(); assert!(j(0, 1).depth == 0.0 && !j(0, 1).crossing && j(0, 1).through == [false; 2]); assert!(j(0, 2).through == [false, true] && j(0, 2).depth > 0.15); assert_eq!(j(0, 3).enclosed, Some(3));
    assert_eq!(r.pieces, [1, 1, 1, 1, 2]); assert!(r.loose.len() == 1 && r.loose[0].pieces == [(4, 0)] && (r.loose[0].distance - 14.0).abs() < 1e-3, "{:?}", r.loose);
}

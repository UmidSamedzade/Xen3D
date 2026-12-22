mod common;
use common::*;
use std::sync::Arc;
use xen_core::{DVec3, Mat4, Quat, Vec2, Vec3};
use xen_sdf::{mesh_node, mesh_to_sdf, sample, to_quads, Axis, Field, MeshField, Node};

fn bx(x: f32, y: f32, z: f32) -> Node { Node::Box { half: Vec3::new(x, y, z), round: 0.0 } }
fn tilt() -> Mat4 { Mat4::from_rotation_translation(Quat::from_euler(xen_core::EulerRot::XYZ, 0.41, -0.63, 0.27), Vec3::new(0.013, -0.02, 0.007)) }
fn at(n: &Node, p: [f64; 3]) -> f64 { Field::new(n).unwrap().eval(DVec3::from_array(p)) }

#[test]
fn distances_are_exact_where_claimed() {
    let near = |a: f64, b: f64| assert!((a - b).abs() < 1e-6, "{a} is not {b}");
    near(at(&bx(1.0, 2.0, 3.0), [2.0, 3.0, 3.0]), 2f64.sqrt());
    near(at(&bx(1.0, 2.0, 3.0), [0.0, 0.0, 0.0]), -1.0);
    near(at(&Node::Capsule { a: Vec3::ZERO, b: Vec3::Z, radius: 0.5 }, [2.0, 0.0, 0.5]), 1.5);
    near(at(&Node::Cylinder { radius: 1.0, half_height: 1.0, round: 0.25 }, [2.0, 0.0, 2.0]), (1.25f64 * 1.25 * 2.0).sqrt() - 0.25);
    near(at(&Node::Torus { major: 2.0, minor: 0.5 }, [0.0, 0.0, 0.0]), 1.5);
    near(at(&Node::Cone { r1: 1.0, r2: 0.0, half_height: 0.5 }, [0.0, 0.0, 1.5]), 1.0);
    // The slant of a 45 degree cone.
    near(at(&Node::Cone { r1: 1.0, r2: 0.0, half_height: 0.5 }, [1.0, 0.0, 0.5]), 0.5f64.sqrt());
    near(at(&Node::Cone { r1: 1.0, r2: 1.0, half_height: 1.0 }, [0.0, 0.0, 0.0]), -1.0);
    let square = vec![Vec2::new(-1.0, -1.0), Vec2::new(1.0, -1.0), Vec2::new(1.0, 1.0), Vec2::new(-1.0, 1.0)];
    let hole: Vec<Vec2> = square.iter().map(|p| *p * 0.5).collect();
    let plate = Node::ExtrudedPolygon { outlines: vec![square, hole], half_height: 2.0, round: 0.0 };
    near(at(&plate, [0.0, 0.0, 0.0]), 0.5);
    near(at(&plate, [0.75, 0.0, 0.0]), -0.25);
    near(at(&plate, [2.0, 0.0, 3.0]), 2f64.sqrt());
    // A rectangle on the axis turns into a cylinder, the axis itself not being surface.
    let rev = Node::RevolvedPolygon { profile: vec![Vec2::new(0.0, -1.0), Vec2::new(2.0, -1.0), Vec2::new(2.0, 1.0), Vec2::new(0.0, 1.0)] };
    near(at(&rev, [0.0, 0.0, 0.0]), -1.0);
    near(at(&rev, [3.0, 0.0, 0.0]), 1.0);
    near(at(&bx(1.0, 1.0, 1.0).transform(Mat4::from_scale(Vec3::splat(3.0))), [4.0, 0.0, 0.0]), 1.0);
    // Ellipsoid against a dense sampling of its surface.
    let radii = DVec3::new(2.0, 1.0, 0.5);
    let e = Field::new(&Node::Ellipsoid { radii: radii.as_vec3() }).unwrap();
    for p in [DVec3::new(3.0, 1.0, 1.0), DVec3::new(0.3, 0.1, 0.05), DVec3::new(0.0, 0.0, 0.0), DVec3::new(1.9, 0.0, 0.0)] {
        let mut best = f64::INFINITY;
        for i in 0..=600 { for j in 0..1200 {
            let (t, u) = (std::f64::consts::PI * i as f64 / 600.0, std::f64::consts::TAU * j as f64 / 1200.0);
            best = best.min(p.distance(radii * DVec3::new(t.sin() * u.cos(), t.sin() * u.sin(), t.cos())));
        } }
        assert!((e.eval(p).abs() - best).abs() < 1e-4 && e.eval(p).abs() <= best + 1e-12, "{p:?}: {} against {best}", e.eval(p));
    }
}

/// Distance from points along the true creases to the mesh, and from the mesh to the true surface, in voxels.
fn crease_and_surface_error(node: &Node, creases: &[(Vec3, Vec3)], voxel: f32) -> (f64, f64, xen_core::Mesh) {
    let m = mesh_node(node, voxel, true).unwrap();
    assert_manifold(&m, "sharp");
    let mesh = MeshField::new(&m).unwrap();
    let mut crease = 0.0f64;
    for (a, b) in creases { for i in 0..=200 { crease = crease.max(mesh.distance(a.lerp(*b, i as f32 / 200.0).as_dvec3())); } }
    let field = Field::new(node).unwrap();
    let mut off = 0.0f64;
    for t in m.loop_tris() {
        let p = t.corners.map(|c| m.positions[m.corner_vert[c as usize] as usize].as_dvec3());
        for q in [p[0], p[1], p[2], (p[0] + p[1] + p[2]) / 3.0, (p[0] + p[1]) * 0.5, (p[1] + p[2]) * 0.5] { off = off.max(field.eval(q).abs()); }
    }
    (crease / voxel as f64, off / voxel as f64, m)
}

fn box_edges(h: Vec3, m: Mat4) -> Vec<(Vec3, Vec3)> {
    let mut out = Vec::new();
    for a in 0..3 { for s in 0..4 {
        let mut p = h * -1.0; p[(a + 1) % 3] *= if s & 1 == 1 { -1.0 } else { 1.0 }; p[(a + 2) % 3] *= if s & 2 == 2 { -1.0 } else { 1.0 };
        let mut q = p; q[a] = h[a];
        out.push((m.transform_point3(p), m.transform_point3(q)));
    } }
    out
}

#[test]
fn sharp_edges_and_corners_are_kept() {
    let h = Vec3::new(0.5, 0.35, 0.2);
    for (name, m) in [("aligned", Mat4::IDENTITY), ("tilted", tilt())] {
        let node = bx(h.x, h.y, h.z).transform(m);
        let (crease, off, mesh) = crease_and_surface_error(&node, &box_edges(h, m), 0.02);
        println!("{name} box: crease {crease:.3} voxels, surface {off:.3} voxels, {} faces", mesh.faces_len());
        assert!(crease < 0.12, "{name}: crease off by {crease} voxels");
        assert!(off < 0.12, "{name}: surface off by {off} voxels");
        assert!((mesh.volume() / (8.0 * h.x * h.y * h.z) as f64 - 1.0).abs() < 2e-3);
        assert_eq!(self_intersections(&mesh, 0.05), 0, "{name}");
        assert!(mesh.bools("sharp_edge", xen_core::Domain::Edge).is_some());
    }
}

#[test]
fn constructive_solids_have_clean_creases() {
    // A tilted plate with a bore: two sharp circles.
    let node = bx(0.5, 0.5, 0.15).subtract(Node::Cylinder { radius: 0.23, half_height: 0.4, round: 0.0 }).transform(tilt());
    let ring: Vec<(Vec3, Vec3)> = (0..64).flat_map(|i| {
        let p = |i: usize, z: f32| { let a = std::f32::consts::TAU * i as f32 / 64.0; tilt().transform_point3(Vec3::new(0.23 * a.cos(), 0.23 * a.sin(), z)) };
        [(p(i, 0.15), p(i, 0.15)), (p(i, -0.15), p(i, -0.15))]
    }).collect();
    let (crease, off, mesh) = crease_and_surface_error(&node, &ring, 0.015);
    println!("bored plate: crease {crease:.3}, surface {off:.3} voxels");
    assert!(crease < 0.2 && off < 0.25, "crease {crease} surface {off}");
    assert_eq!(self_intersections(&mesh, 0.05), 0);
    let exact = (1.0 * 1.0 - std::f64::consts::PI * 0.23 * 0.23) * 0.3;
    assert!((mesh.volume() / exact - 1.0).abs() < 2e-3, "volume {}", mesh.volume());
    // Two boxes through each other, and a wedge with a thin edge.
    let two = bx(0.4, 0.2, 0.2).union(bx(0.2, 0.4, 0.1).transform(tilt()));
    let (_, off, mesh) = crease_and_surface_error(&two, &[], 0.013);
    println!("two boxes: surface {off:.3} voxels");
    assert!(off < 0.5, "{off}");
    assert_eq!(self_intersections(&mesh, 0.05), 0);
    let wedge = Node::ExtrudedPolygon { outlines: vec![vec![Vec2::new(0.0, 0.0), Vec2::new(1.0, 0.0), Vec2::new(1.0, 0.2)]], half_height: 0.2, round: 0.0 };
    let (_, off, mesh) = crease_and_surface_error(&wedge, &[], 0.017);
    println!("wedge: surface {off:.3} voxels");
    assert!(off < 0.5, "{off}");
    assert_eq!(self_intersections(&mesh, 0.05), 0);
}

/// Every kind of node meshes closed, manifold and without crossings.
#[test]
fn every_node_meshes() {
    let ball = |r: f32| Node::Sphere { radius: r };
    let b = |n: Node| std::boxed::Box::new(n);
    let square = vec![Vec2::new(-0.3, -0.3), Vec2::new(0.3, -0.3), Vec2::new(0.0, 0.3)];
    let nodes = vec![
        ("sphere", ball(0.4)),
        ("round box", Node::Box { half: Vec3::splat(0.3), round: 0.08 }),
        ("capsule", Node::Capsule { a: Vec3::new(-0.2, 0.0, 0.0), b: Vec3::new(0.2, 0.1, 0.3), radius: 0.12 }),
        ("cylinder", Node::Cylinder { radius: 0.3, half_height: 0.2, round: 0.0 }),
        ("cone", Node::Cone { r1: 0.3, r2: 0.0, half_height: 0.3 }),
        ("torus", Node::Torus { major: 0.35, minor: 0.1 }),
        ("ellipsoid", Node::Ellipsoid { radii: Vec3::new(0.5, 0.3, 0.15) }),
        ("half space", ball(0.4).intersect(Node::HalfSpace { normal: Vec3::new(1.0, 1.0, 1.0), offset: 0.1 })),
        ("extruded", Node::ExtrudedPolygon { outlines: vec![square.clone()], half_height: 0.15, round: 0.03 }),
        ("revolved", Node::RevolvedPolygon { profile: vec![Vec2::new(0.1, -0.2), Vec2::new(0.35, -0.2), Vec2::new(0.2, 0.25)] }),
        ("smooth union", Node::Union { children: vec![ball(0.3), bx(0.1, 0.1, 0.45)], smooth: 0.1 }),
        ("smooth cut", Node::Subtract { base: b(bx(0.4, 0.4, 0.2)), cuts: vec![ball(0.3)], smooth: 0.05 }),
        ("offset", Node::Offset { child: b(bx(0.3, 0.2, 0.1)), distance: 0.07 }),
        ("shell", Node::Shell { child: b(ball(0.35)), thickness: 0.06 }.intersect(Node::HalfSpace { normal: Vec3::X, offset: 0.0 }).intersect(bx(1.0, 1.0, 1.0))),
        ("mirror", Node::Mirror { child: b(ball(0.2).translate(Vec3::new(0.25, 0.0, 0.0))), axis: Axis::X }),
        ("repeat", Node::Repeat { child: b(ball(0.1)), period: Vec3::splat(0.3), count: [3, 2, 1] }),
        ("twist", Node::Twist { child: b(bx(0.3, 0.1, 0.4)), rate: 3.0 }),
        ("bend", Node::Bend { child: b(bx(0.6, 0.08, 0.1)), curvature: 2.0 }),
        ("displace", Node::Displace { child: b(ball(0.35)), amplitude: 0.05, scale: 0.15, seed: 3, octaves: 3 }),
    ];
    let mut crossed = Vec::new();
    for (name, n) in nodes {
        for sharp in [false, true] {
            let m = mesh_node(&n, 0.02, sharp).unwrap_or_else(|e| panic!("{name}: {e}"));
            assert_manifold(&m, name);
            assert!(m.volume() > 0.0, "{name}");
            let x = self_intersections(&m, 0.05);
            if x > 0 { crossed.push((name, sharp, x)); }
        }
    }
    assert!(crossed.is_empty(), "self-intersections: {crossed:?}");
    let count = |n: &Node| { let m = mesh_node(n, 0.02, false).unwrap(); m.verts_len() as i64 - m.edges_len() as i64 + m.faces_len() as i64 };
    assert_eq!(count(&Node::Torus { major: 0.35, minor: 0.1 }), 0);
    assert_eq!(count(&Node::Repeat { child: b(ball(0.1)), period: Vec3::splat(0.3), count: [3, 2, 1] }), 12);
    assert!(mesh_node(&Node::HalfSpace { normal: Vec3::X, offset: 0.0 }, 0.1, false).is_err());
    assert!(mesh_node(&ball(0.001).translate(Vec3::splat(0.05)), 0.1, false).is_err());
    assert!(mesh_node(&ball(1.0), -1.0, false).is_err());
}

/// Sparse meshing finds the same surface as meshing every sample.
#[test]
fn sparse_sampling_misses_nothing() {
    let n = Node::Union { children: vec![Node::Torus { major: 0.6, minor: 0.05 }, Node::Sphere { radius: 0.2 }, bx(0.02, 0.9, 0.02)], smooth: 0.0 };
    let g = sample(&n, (Vec3::splat(-1.0), Vec3::splat(1.0)), 0.0125).unwrap();
    let f = Field::new(&n).unwrap();
    let mut full = g.clone();
    let [nx, ny, _] = g.dims;
    for (i, v) in full.values.iter_mut().enumerate() { *v = f.eval(g.origin.as_dvec3() + DVec3::new((i % nx) as f64, (i / nx % ny) as f64, (i / (nx * ny)) as f64) * g.voxel as f64) as f32; }
    for (a, b) in g.values.iter().zip(&full.values) {
        assert_eq!(*a < 0.0, *b < 0.0, "{a} {b}");
        if b.abs() < 3.0 * g.voxel { assert!((a - b).abs() < 1e-6); } else { assert!(a.abs() <= b.abs() + 1e-6 && a.abs() > 2.9 * g.voxel); }
    }
    assert_eq!(to_quads(&g, 0.0, 0.0).unwrap(), to_quads(&full, 0.0, 0.0).unwrap());
}

#[test]
fn mesh_distance_on_a_non_convex_mesh() {
    let t = torus(1.0, 0.3, 200, 100, 0);
    let g = mesh_to_sdf(&t, 0.04, 0.2).unwrap();
    let mut worst = 0.0f32;
    for z in 0..g.dims[2] { for y in 0..g.dims[1] { for x in 0..g.dims[0] {
        let p = g.position(x, y, z);
        let exact = Vec2::new(Vec2::new(p.x, p.y).length() - 1.0, p.z).length() - 0.3;
        worst = worst.max((g.at(x, y, z) - exact.clamp(-0.2, 0.2)).abs());
    } } }
    assert!(worst < 1e-3, "off by {worst}");
}

/// A hole of several voxels leaves the inside inside and the surface closed.
#[test]
fn holes_are_tolerated() {
    let holed = torus(1.0, 0.3, 120, 60, 6);
    let g = mesh_to_sdf(&holed, 0.03, 0.12).unwrap();
    let m = to_quads(&g, 0.0, 0.0).unwrap();
    assert_manifold(&m, "holed torus");
    let exact = 2.0 * std::f64::consts::PI.powi(2) * 0.09;
    assert!((m.volume() / exact - 1.0).abs() < 0.01, "volume {} of {exact}", m.volume());
    assert_eq!(m.verts_len() as i64 - m.edges_len() as i64 + m.faces_len() as i64, 0);
    let n = mesh_node(&Node::Mesh(Arc::new(holed)), 0.03, false).unwrap();
    assert_manifold(&n, "holed torus node");
    assert!((n.volume() / exact - 1.0).abs() < 0.01, "node volume {}", n.volume());
}

#[test]
fn a_mesh_is_a_solid_like_any_other() {
    let ring = Node::Mesh(Arc::new(torus(0.5, 0.15, 80, 40, 0)));
    let m = mesh_node(&ring.subtract(bx(0.2, 1.0, 1.0)), 0.015, true).unwrap();
    assert_manifold(&m, "cut ring");
    assert_eq!(self_intersections(&m, 0.05), 0);
    assert!(mesh_node(&Node::Mesh(Arc::new(xen_core::Mesh::default())), 0.1, false).is_err());
}

#[test]
fn sharp_meshing_is_the_same_on_any_thread_count() {
    let n = bx(0.4, 0.2, 0.2).union(bx(0.2, 0.4, 0.1).transform(tilt())).subtract(Node::Sphere { radius: 0.2 });
    let run = |t| rayon::ThreadPoolBuilder::new().num_threads(t).build().unwrap().install(|| mesh_node(&n, 0.011, true).unwrap());
    assert_eq!(run(1), run(9));
}

/// Random solids of boxes and balls, sharp meshed: creases, slivers and thin walls at every angle. Always closed and manifold;
/// a known limit: where sheets thinner than a voxel meet, a few triangle pairs can still cross (9 pairs in 2 of these 24).
#[test]
fn random_constructive_solids_are_manifold_and_nearly_uncrossed() {
    let mut r = Rng(12345);
    let mut crossed = Vec::new();
    for case in 0..24 {
        let mut node = bx(0.3, 0.25, 0.2);
        for _ in 0..4 {
            let mut v = || r.next() - 0.5;
            let m = Mat4::from_rotation_translation(Quat::from_euler(xen_core::EulerRot::XYZ, v() * 3.0, v() * 3.0, v() * 3.0), Vec3::new(v(), v(), v()) * 0.5);
            let part = if v() > 0.0 { bx(0.05 + v().abs() * 0.5, 0.02 + v().abs() * 0.3, 0.1).transform(m) } else { Node::Sphere { radius: 0.1 + v().abs() * 0.3 }.transform(m) };
            node = if v() > 0.0 { node.union(part) } else { node.subtract(part) };
        }
        let Ok(m) = mesh_node(&node, 0.017, true) else { continue };
        assert_manifold(&m, &format!("case {case}"));
        let x = self_intersections(&m, 0.05);
        if x > 0 { crossed.push((case, x, m.faces_len())); }
    }
    println!("crossings: {crossed:?}");
    assert!(crossed.len() <= 2 && crossed.iter().map(|c| c.1).sum::<usize>() <= 9);
}

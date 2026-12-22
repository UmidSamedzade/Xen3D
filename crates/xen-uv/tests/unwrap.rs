mod common;
use common::*;
use std::f32::consts::{PI, TAU};
use xen_core::{AttrData, Domain, Mesh, Vec2, Vec3};
use xen_uv::*;

fn unwrapped(m: &mut Mesh, method: Method) -> (UnwrapReport, UvStats) {
    let r = unwrap(m, None, method, &UnwrapOptions::default()).unwrap();
    assert_in_unit(m);
    (r, stats(m).unwrap())
}

const METHODS: [Method; 3] = [Method::Conformal, Method::AngleBased, Method::MinimumStretch];

#[test]
fn developable_surfaces_unroll_without_stretch() {
    // Half a cylinder is developable: every method must find the isometry.
    for method in METHODS {
        let mut m = grid(24, 8, |u, v| Vec3::new((u * PI).cos(), (u * PI).sin(), v * 2.0));
        let (r, s) = unwrapped(&mut m, method);
        assert_eq!((r.islands, r.auto_cut, r.flipped_faces, s.overlapping_pairs), (1, 0, 0, 0), "{method:?}");
        assert!(s.angle_stretch < 1e-3 && s.area_stretch < 5e-3, "{method:?}: {s:?}");
        // The rectangle is pi x 2: it fills the sheet's width with that aspect.
        assert!((s.uv_area - 2.0 / PI).abs() < 0.01, "{method:?}: area {}", s.uv_area);
    }
}

#[test]
fn curved_patch_is_low_stretch_and_flip_free() {
    // A cap of 140 degrees cannot be flat; conformal keeps angles, minimum stretch trades them for area.
    let cap = || grid(30, 30, |u, v| {
        let (x, y) = ((u - 0.5) * 2.4, (v - 0.5) * 2.4);
        Vec3::new(x.sin(), y.sin() * x.cos(), y.cos() * x.cos())
    });
    let mut results = vec![];
    for method in METHODS {
        let mut m = cap();
        let (r, s) = unwrapped(&mut m, method);
        assert_eq!((r.flipped_faces, s.overlapping_pairs, s.collapsed_faces), (0, 0, 0), "{method:?}: {s:?}");
        results.push(s);
    }
    let [conformal, angle, stretch] = &results[..] else { panic!() };
    assert!(conformal.angle_stretch < 0.02 && angle.angle_stretch < 0.02, "{conformal:?} {angle:?}");
    assert!(stretch.area_stretch < conformal.area_stretch && stretch.l2_stretch < conformal.l2_stretch + 1e-3, "{stretch:?} {conformal:?}");
}

#[test]
fn closed_surfaces_and_seams() {
    // No seams: cut automatically. An equator seam: two islands.
    for method in METHODS {
        let mut m = uv_sphere(24, 12);
        let (r, s) = unwrapped(&mut m, method);
        assert_eq!((r.islands, r.auto_cut), (1, 1), "{method:?}");
        assert!(s.coverage > 0.05, "{method:?}: {s:?}");
        if method == Method::MinimumStretch { assert_eq!(r.flipped_faces, 0, "{s:?}"); }
        let mut m = uv_sphere(24, 12);
        seam_edges(&mut m, |a, b| a.z.abs() < 1e-5 && b.z.abs() < 1e-5);
        let (r, s) = unwrapped(&mut m, method);
        assert_eq!((r.islands, r.auto_cut, r.flipped_faces, s.overlapping_pairs, s.islands), (2, 0, 0, 0, 2), "{method:?}: {s:?}");
        assert!(s.angle_stretch < 0.08, "{method:?}: {s:?}");
    }
}

#[test]
fn a_cube_cut_along_its_edges_is_six_squares() {
    for method in METHODS {
        let mut m = cube();
        seam_edges(&mut m, |_, _| true);
        let (r, s) = unwrapped(&mut m, method);
        assert_eq!((r.islands, s.overlapping_pairs, s.flipped_faces), (6, 0, 0));
        // Six equal squares: a 3 x 2 layout covers two thirds.
        assert!(s.coverage > 0.65 && s.angle_stretch < 1e-4 && s.area_stretch < 1e-4, "{method:?}: {s:?}");
        assert!((s.texel_density_max / s.texel_density_min - 1.0).abs() < 1e-3);
    }
}

#[test]
fn minimum_stretch_stays_flip_free_on_a_hard_case() {
    // A wavy disk with strong relief, where conformal maps shrink badly.
    let mut m = grid(40, 40, |u, v| Vec3::new(u * 4.0, v * 4.0, (u * TAU * 2.0).sin() * (v * TAU * 2.0).cos()));
    let mut o = UnwrapOptions { iterations: 30, ..Default::default() };
    o.pack = false;
    let r = unwrap(&mut m, None, Method::MinimumStretch, &o).unwrap();
    let s = stats(&m).unwrap();
    assert_eq!((r.flipped_faces, s.flipped_faces), (0, 0));
    let mut c = grid(40, 40, |u, v| Vec3::new(u * 4.0, v * 4.0, (u * TAU * 2.0).sin() * (v * TAU * 2.0).cos()));
    unwrap(&mut c, None, Method::Conformal, &o).unwrap();
    let sc = stats(&c).unwrap();
    assert!(s.area_stretch < sc.area_stretch * 0.8, "{} against conformal {}", s.area_stretch, sc.area_stretch);
    // minimize_stretch improves the conformal map in place without flipping.
    minimize_stretch(&mut c, None, 30, 0.0, false).unwrap();
    let after = stats(&c).unwrap();
    assert!(after.area_stretch < sc.area_stretch * 0.8 && after.flipped_faces == 0, "{after:?}");
    let mut half = c.clone();
    minimize_stretch(&mut half, None, 5, 1.0, false).unwrap();
    assert_eq!(half.active_uv_map(), c.active_uv_map(), "blend 1 keeps the input");
}

#[test]
fn pins_hold() {
    let mut m = grid(10, 10, |u, v| Vec3::new(u, v, (u * 2.0).sin() * 0.3));
    m.set_uv("UVMap", vec![]).unwrap();
    let mut uv = m.active_uv_map().unwrap().to_vec();
    let mut pins = vec![false; m.corners_len()];
    for c in 0..m.corners_len() {
        let v = m.corner_vert[c];
        if v == 0 { uv[c] = Vec2::new(0.1, 0.1); pins[c] = true; }
        if v == 10 { uv[c] = Vec2::new(0.9, 0.2); pins[c] = true; }
    }
    m.set_uv("UVMap", uv.clone()).unwrap();
    m.set_attr(".pn.UVMap", Domain::Corner, AttrData::Bool(pins.clone())).unwrap();
    for method in METHODS {
        unwrap(&mut m, None, method, &UnwrapOptions::default()).unwrap();
        for c in 0..m.corners_len() { if pins[c] { assert!(m.active_uv_map().unwrap()[c].distance(uv[c]) < 1e-5, "{method:?}"); } }
    }
}

#[test]
fn smart_project_of_a_cube_and_a_sphere() {
    let mut m = cube();
    let r = smart_project(&mut m, None, &SmartProjectOptions::default()).unwrap();
    let s = stats(&m).unwrap();
    assert_eq!((r.islands, s.flipped_faces, s.overlapping_pairs, s.collapsed_faces), (6, 0, 0, 0));
    assert!(s.coverage > 0.65, "{}", s.coverage);
    let mut m = uv_sphere(48, 24);
    let r = smart_project(&mut m, None, &SmartProjectOptions::default()).unwrap();
    let s = stats(&m).unwrap();
    assert!(r.islands >= 6 && r.islands < 40, "{}", r.islands);
    assert_eq!((s.flipped_faces, s.overlapping_pairs, s.collapsed_faces), (0, 0, 0), "{s:?}");
    assert_in_unit(&m);
}

#[test]
fn projections_match_blender_without_mirroring() {
    // Corner values measured in Blender 5.2.1 on these faces (+X, -X, +Y, +Z, a -Y triangle).
    let p = [[1.0, 0.2, 0.3], [1.0, 0.6, 0.3], [1.0, 0.6, 0.8], [1.0, 0.2, 0.8], [-1.0, 0.2, 0.3], [-1.0, 0.2, 0.8], [-1.0, 0.6, 0.8], [-1.0, 0.6, 0.3], [0.2, 1.0, 0.3], [0.2, 1.0, 0.8], [0.6, 1.0, 0.8], [0.6, 1.0, 0.3], [-0.5, -0.2, 1.0], [0.5, -0.2, 1.0], [0.5, 0.4, 1.0], [-0.5, 0.4, 1.0], [-0.2, -1.0, -0.5], [-0.3, -1.0, 0.5], [0.2, -1.0, 0.5]];
    let mut m = mesh(p.iter().map(|&p| Vec3::from(p)).collect(), vec![vec![0, 1, 2, 3], vec![4, 5, 6, 7], vec![8, 9, 10, 11], vec![12, 13, 14, 15], vec![16, 18, 17]]);
    let corner = |m: &Mesh, f: usize, k: usize| m.active_uv_map().unwrap()[m.face(f).start + k];
    let close = |a: Vec2, b: [f32; 2]| assert!(a.distance(Vec2::from(b)) < 2e-4, "{a} against {b:?}");
    cube_project(&mut m, None, &ProjectOptions { cube_size: 2.0, ..Default::default() }).unwrap();
    close(corner(&m, 0, 0), [0.6, 0.525]);
    close(corner(&m, 3, 0), [0.25, 0.4]);
    close(corner(&m, 4, 0), [0.4, 0.125]);
    // Blender gives the -X face u = 0.6 here, mirrored; ours is its reflection.
    close(corner(&m, 1, 0), [0.4, 0.525]);
    assert_eq!(stats(&m).unwrap().flipped_faces, 0);
    cube_project(&mut m, None, &ProjectOptions { cube_size: 2.0, blender_compatible: true, ..Default::default() }).unwrap();
    close(corner(&m, 1, 0), [0.6, 0.525]);
    cylinder_project(&mut m, None, &ProjectOptions::default()).unwrap();
    close(corner(&m, 0, 0), [0.2814, 0.525]);
    close(corner(&m, 1, 0), [0.7186, 0.525]);
    close(corner(&m, 3, 0), [0.8106, 0.875]);
    close(corner(&m, 4, 0), [0.9686, 0.125]);
    close(corner(&m, 4, 1), [1.0314, 0.625]);
    sphere_project(&mut m, None, &ProjectOptions::default()).unwrap();
    close(corner(&m, 0, 0), [0.2814, 0.5156]);
    close(corner(&m, 0, 2), [0.336, 0.6403]);
    close(corner(&m, 4, 0), [0.9686, 0.2982]);
}

#[test]
fn average_scale_seams_and_collapsed_faces() {
    let mut m = cube();
    seam_edges(&mut m, |_, _| true);
    unwrap(&mut m, None, Method::Conformal, &UnwrapOptions::default()).unwrap();
    let mut uv = m.active_uv_map().unwrap().to_vec();
    // Shrink one island and squash another.
    let c = m.face(0).start;
    for i in m.face(0) { uv[i] = uv[c] + (uv[i] - uv[c]) * 0.5; }
    let c = m.face(1).start;
    for i in m.face(1) { uv[i].y = uv[c].y + (uv[i].y - uv[c].y) * 0.25; }
    m.set_uv("UVMap", uv).unwrap();
    average_islands_scale(&mut m, None, true, false).unwrap();
    let s = stats(&m).unwrap();
    assert!(s.angle_stretch < 1e-4 && s.area_stretch < 1e-4, "{s:?}");
    assert_eq!(mark_seams_from_islands(&mut m, true, true).unwrap(), 12);
    assert_eq!(m.bools("sharp_edge", Domain::Edge).unwrap().iter().filter(|&&b| b).count(), 12);
    // Upright faces flattened by a top projection are listed by index.
    let top: Vec<Vec2> = m.corner_vert.iter().map(|&v| m.positions[v as usize].truncate() * 0.25 + Vec2::splat(0.5)).collect();
    m.set_uv("UVMap", top).unwrap();
    let s = stats(&m).unwrap();
    let upright: Vec<u32> = (0..6).filter(|&f| m.face_normal(f as usize).z.abs() < 0.5).collect();
    assert_eq!((s.collapsed_faces, s.collapsed), (4, upright));
}

#[test]
fn bad_input_is_an_error() {
    let mut m = cube();
    assert!(unwrap(&mut m, Some(&[true]), Method::Conformal, &UnwrapOptions::default()).unwrap_err().to_string().contains("6 faces"));
    assert!(stats(&m).unwrap_err().to_string().contains("no UV map"));
    assert!(pack_islands(&mut m, &PackOptions { margin: -1.0, ..Default::default() }).is_err());
    assert!(smart_project(&mut m, None, &SmartProjectOptions { angle_limit: 0.0, ..Default::default() }).is_err());
    let mut empty = Mesh::default();
    unwrap(&mut empty, None, Method::AngleBased, &UnwrapOptions::default()).unwrap();
}

fn torus(major: usize, minor: usize) -> Mesh {
    let mut p = vec![];
    for i in 0..major {
        for j in 0..minor {
            let (a, b) = (TAU * i as f32 / major as f32, TAU * j as f32 / minor as f32);
            p.push(Vec3::new((2.0 + 0.6 * b.cos()) * a.cos(), (2.0 + 0.6 * b.cos()) * a.sin(), 0.6 * b.sin()));
        }
    }
    let at = |i: usize, j: usize| ((i % major) * minor + j % minor) as u32;
    let faces = (0..major).flat_map(|i| (0..minor).map(move |j| vec![at(i, j), at(i + 1, j), at(i + 1, j + 1), at(i, j + 1)])).collect();
    mesh(p, faces)
}

#[test]
fn tubes_and_handles_without_seams_are_cut() {
    // Closed torus (genus 1), torus with a hole, open tube, closed cube.
    let tube = || {
        let mut m = torus(32, 12);
        let faces: Vec<Vec<u32>> = m.iter_faces().take(12 * 24).map(|f| f.to_vec()).collect();
        m = mesh(m.positions.clone(), faces);
        m
    };
    let holed = || {
        let m = torus(32, 12);
        let faces: Vec<Vec<u32>> = m.iter_faces().enumerate().filter(|(i, _)| *i != 40).map(|(_, f)| f.to_vec()).collect();
        mesh(m.positions.clone(), faces)
    };
    for method in METHODS {
        for (name, mut m) in [("torus", torus(32, 12)), ("holed", holed()), ("tube", tube()), ("cube", cube())] {
            let (r, s) = unwrapped(&mut m, method);
            assert_eq!((s.overlapping_pairs, s.flipped_faces, r.problem_islands.len()), (0, 0, 0), "{name} {method:?}: {r:?}");
            if name != "tube" { assert!(r.auto_cut == 1 && !r.cut_edges.is_empty(), "{name}: {r:?}"); }
        }
        // Left alone, as Blender would: the island is listed.
        let mut m = torus(32, 12);
        let r = unwrap(&mut m, None, method, &UnwrapOptions { auto_seams: false, ..Default::default() }).unwrap();
        assert_eq!((r.auto_cut, r.problem_islands.as_slice()), (0, &[0u32][..]), "{method:?}");
    }
    // A torus cut to one disk is one island.
    let mut m = torus(32, 12);
    assert_eq!(unwrap(&mut m, None, Method::MinimumStretch, &UnwrapOptions::default()).unwrap().islands, 1);
}

#[test]
fn weights_give_texels_to_the_weighted_side() {
    let mut m = grid(20, 20, |u, v| Vec3::new(u, v, 0.0));
    m.vertex_groups = vec!["uv_importance".into()];
    m.weights = m.positions.iter().map(|p| if p.x > 0.5 { [(0u16, 1.0f32)].into_iter().collect() } else { Default::default() }).collect();
    let o = UnwrapOptions { use_weights: true, weight_factor: 3.0, iterations: 40, pack: false, ..Default::default() };
    unwrap(&mut m, None, Method::MinimumStretch, &o).unwrap();
    let uv = m.active_uv_map().unwrap();
    let area = |f: usize| { let r = m.face(f); (uv[r.start + 2] - uv[r.start]).perp_dot(uv[r.start + 3] - uv[r.start + 1]).abs() * 0.5 };
    // Far left and far right columns, middle row: weight 1 asks for 4 times the area.
    let ratio = area(10 * 20 + 19) / area(10 * 20);
    assert!(ratio > 2.5 && ratio < 5.0, "{ratio}");
    assert_eq!(stats(&m).unwrap().flipped_faces, 0);
    assert!(unwrap(&mut m, None, Method::Conformal, &o).unwrap_err().to_string().contains("MinimumStretch"));
}

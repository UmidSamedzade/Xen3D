//! Known volumes and face counts.
mod common;
use common::*;
use xen_bool::{BoolOp::*, *};
use xen_core::*;

#[test]
fn two_cubes() {
    let (a, b) = (cube([0.0; 3], 2.0), cube([1.0, 0.25, 0.25], 2.0)); let v = 1.0 * 1.75 * 1.75;
    let d = run(&a, &b, Difference); close(d.volume(), 8.0 - v, 1e-6, "difference"); assert_eq!((d.verts_len(), d.edges_len(), d.faces_len()), (14, 21, 9));
    let u = run(&a, &b, Union); close(u.volume(), 16.0 - v, 1e-6, "union"); assert_eq!((u.verts_len(), u.edges_len(), u.faces_len()), (20, 30, 12));
    let i = run(&a, &b, Intersect); close(i.volume(), v, 1e-6, "intersection"); assert_eq!((i.verts_len(), i.edges_len(), i.faces_len()), (8, 12, 6));
}
#[test]
fn flush_and_touching() {
    let a = cube([0.0; 3], 2.0);
    for (b, u, i, name) in [
        (cube([0.0; 3], 2.0), 8.0, 0.0 + 8.0, "identical"), (cube([2.0, 0.0, 0.0], 2.0), 16.0, 0.0, "face to face"), (cube([0.5, 0.0, 0.0], 1.0), 8.0, 1.0, "flush from inside"),
        (cube([1.5, 0.0, 0.0], 1.0), 9.0, 0.0, "flush from outside"), (cube([2.0, 2.0, 0.0], 2.0), 16.0, 0.0, "edge to edge"), (cube([2.0, 2.0, 2.0], 2.0), 16.0, 0.0, "corner to corner"),
        (cube([2.0, 1.0, 0.5], 2.0), 16.0, 0.0, "faces half over each other"), (cube([1.0, 0.0, 0.0], 2.0), 12.0, 4.0, "slid along"), (cube([0.0; 3], 1.0), 8.0, 1.0, "inside"), (cube([5.0, 0.0, 0.0], 1.0), 9.0, 0.0, "apart"),
    ] {
        close(run(&a, &b, Union).volume(), u, 1e-6, name); close(run(&a, &b, Intersect).volume(), i, 1e-6, name); close(run(&a, &b, Difference).volume(), 8.0 - i, 1e-6, name); close(run(&b, &a, Difference).volume(), b.volume() - i, 1e-6, name);
    }
}
#[test]
fn a_hole_splits_a_face_only_where_it_must() {
    let (a, b) = (cube([0.0; 3], 2.0), cylinder(0.5, -2.0, 2.0, 32)); let d = run(&a, &b, Difference); let ring = 32.0 * 0.5 * 0.25 * (std::f64::consts::TAU / 32.0).sin();
    close(d.volume(), 8.0 - 2.0 * ring, 1e-6, "drilled"); assert_eq!(d.faces_len(), 4 + 2 * 2 + 32); assert_eq!(d.verts_len(), 8 + 64);
}
#[test]
fn curved_solids_against_formulas() {
    // Two unit spheres one apart: lens pi (4 + d) (2 - d)^2 / 12. A cylinder through a sphere: napkin ring pi h^3 / 6.
    let (a, b) = (sphere([0.0; 3], 1.0, 256, 128), sphere([1.0, 0.0, 0.0], 1.0, 256, 128)); let lens = std::f64::consts::PI * 5.0 / 12.0;
    let i = run(&a, &b, Intersect); close(i.volume(), lens, lens * 1.5e-3, "lens"); close(run(&a, &b, Union).volume(), a.volume() + b.volume() - i.volume(), 1e-6, "union");
    let c = cylinder(0.6, -2.0, 2.0, 256); let h = 2.0 * (1.0f64 - 0.36).sqrt(); close(run(&a, &c, Difference).volume(), std::f64::consts::PI * h.powi(3) / 6.0, 3e-3, "napkin ring");
}
#[test]
fn nested_shells_and_turned_operands() {
    let hollow = { let mut i = cube([0.0; 3], 1.0); i.flip_faces(None); joined(&[cube([0.0; 3], 2.0), i]) }; close(hollow.volume(), 7.0, 1e-6, "input");
    let b = cube([1.0, 0.0, 0.0], 1.0); close(run(&hollow, &b, Difference).volume(), 6.5, 1e-6, "cut into a hollow cube"); close(run(&hollow, &b, Union).volume(), 7.5, 1e-6, "union"); close(run(&hollow, &cube([0.0; 3], 0.5), Union).volume(), 7.125, 1e-6, "a cube loose in the cavity");
    close(run(&hollow, &cube([0.0; 3], 3.0), Intersect).volume(), 7.0, 1e-6, "all inside"); close(run(&cube([0.0; 3], 3.0), &hollow, Difference).volume(), 20.0, 1e-6, "leaves shell and core");
    let mut b = cube([1.0, 0.25, 0.25], 2.0); b.flip_faces(None); let a = cube([0.0; 3], 2.0); close(run(&a, &b, Difference).volume(), 8.0 - 3.0625, 1e-6, "inside-out cutter"); close(run(&b, &a, Difference).volume(), 8.0 - 3.0625, 1e-6, "inside-out body");
}
#[test]
fn joined_and_self_crossing_operands() {
    let two = joined(&[cube([0.0; 3], 2.0), cube([1.0, 1.0, 1.0], 2.0)]); close(run(&two, &cube([9.0; 3], 1.0), Difference).volume(), 15.0, 1e-6, "parts of the body fuse"); close(run(&cube([0.5; 3], 10.0), &two, Difference).volume(), 985.0, 1e-4, "overlapping cutters in one mesh");
    // One closed surface that crosses itself: a bar bent into a loop through its own side.
    let sq = |c: Vec3, u: Vec3, v: Vec3| [(-1., -1.), (1., -1.), (1., 1.), (-1., 1.)].iter().map(|&(a, b): &(f32, f32)| c + u * a * 0.5 + v * b * 0.5).collect::<Vec<_>>();
    let bar = solid(&[sq(Vec3::new(0., 0., 0.), Vec3::X, Vec3::Y), sq(Vec3::new(0., 0., 4.), Vec3::X, Vec3::Y), sq(Vec3::new(2., 0., 5.), Vec3::NEG_Z, Vec3::Y), sq(Vec3::new(4., 0., 4.), Vec3::NEG_X, Vec3::Y), sq(Vec3::new(4., 0., 2.), Vec3::NEG_X, Vec3::Y), sq(Vec3::new(3., 0., 1.), Vec3::Z, Vec3::Y), sq(Vec3::new(-2., 0., 1.), Vec3::Z, Vec3::Y)]);
    let opt = BoolOptions { self_intersect: true, ..Default::default() }; let far = cube([50.0; 3], 1.0);
    let (d, _) = run_opt(&bar, &[&far], Difference, &opt); close(d.volume(), bar.volume() - 1.0, 1e-5, "the crossing counts once"); assert!(d.volume() > 8.0);
}
#[test]
fn hundreds_of_cutters_at_once() {
    let plate = cuboid([0.0; 3], [20.0, 10.0, 1.0]); let l: Vec<Mesh> = (0..200).map(|i| moved(&cylinder(0.3, -1.0, 2.0, 32), Mat4::from_translation(Vec3::new(0.5 + (i % 20) as f32, 0.5 + (i / 20) as f32, 0.0)))).collect();
    let one = 32.0 * 0.5 * 0.09 * (std::f64::consts::TAU / 32.0).sin(); let (d, r) = run_opt(&plate, &l.iter().collect::<Vec<_>>(), Difference, &BoolOptions::default());
    close(d.volume(), 200.0 - 200.0 * one, 1e-3, "plate"); assert_eq!(d.faces_len(), 4 + 2 * 11 + 6400, "holes in a row share their bridges"); assert_eq!((r.slivers, r.backward_tris, r.non_manifold_edges), (0, 0, 0)); assert_eq!(r.cut_edges, 200 * 64);
    let id = d.ints("xen_cut_id", Domain::Edge).unwrap(); for k in 0..200 { assert_eq!(id.iter().filter(|&&x| x == k).count(), 64, "seam of cutter {k}"); }
    // Overlapping cutters in a row make one slot.
    let l: Vec<Mesh> = (0..150).map(|i| cuboid([1.0 + i as f32 * 0.1, 4.0, -1.0], [1.25 + i as f32 * 0.1, 5.0, 2.0])).collect(); let (d, _) = run_opt(&plate, &l.iter().collect::<Vec<_>>(), Difference, &BoolOptions::default()); close(d.volume(), 200.0 - 15.15, 1e-3, "slot");
    let (i, _) = run_opt(&plate, &[&cuboid([0.0; 3], [5.0; 3]), &cuboid([3.0, 0.0, -1.0], [9.0; 3])], Intersect, &BoolOptions::default()); close(i.volume(), 10.0, 1e-5, "in all three");
}
#[test]
fn millimetres_in_metres_and_far_from_the_origin() {
    let k = 1e-3; let a = cuboid([0.0; 3], [20.0 * k, 10.0 * k, 2.0 * k]); let c = moved(&cylinder(0.4 * k, -k, 3.0 * k, 24), Mat4::from_translation(Vec3::new(5.0 * k, 5.0 * k, 0.0)));
    let area = 24.0 * 0.5 * (0.4f64 * 1e-3).powi(2) * (std::f64::consts::TAU / 24.0).sin(); let d = run(&a, &c, Difference); close(d.volume(), a.volume() - area * 2e-3, 1e-14, "small"); assert_eq!(d.faces_len(), 4 + 4 + 24);
    let t = Mat4::from_translation(Vec3::new(1000.0, -500.0, 250.0)); let d = run(&moved(&cube([0.0; 3], 2.0), t), &moved(&cube([1.0, 0.25, 0.25], 2.0), t), Difference); close(d.volume(), 8.0 - 3.0625, 1e-2, "far away"); assert_eq!(d.faces_len(), 9);
}
#[test]
fn collinear_points_and_t_junctions() {
    let p = [[0.0, 0.0], [0.5, 0.0], [1.0, 0.0], [1.5, 0.0], [2.0, 0.0], [2.0, 1.0], [2.0, 2.0], [1.0, 2.0], [0.0, 2.0], [0.0, 1.0]]; let a = prism(&p, 0.0, 1.0); assert_eq!(a.verts_len(), 20);
    let d = run(&a, &cuboid([0.5, 0.0, 0.0], [1.5, 1.0, 1.0]), Difference); close(d.volume(), 3.0, 1e-6, "notch at the points"); let d = run(&a, &cuboid([0.25, 0.0, 0.5], [1.75, 1.0, 1.0]), Difference); close(d.volume(), 4.0 - 0.75, 1e-6, "notch between them");
    // Two faces of a box meet a third along a split edge, joined by a flat triangle.
    let v = [[0., 0., 0.], [2., 0., 0.], [2., 2., 0.], [0., 2., 0.], [0., 0., 2.], [2., 0., 2.], [2., 2., 2.], [0., 2., 2.], [1., 0., 2.]].map(Vec3::from).to_vec();
    let f: Vec<Vec<u32>> = vec![vec![0, 3, 2, 1], vec![4, 5, 6, 7], vec![0, 1, 5, 8, 4], vec![4, 8, 5], vec![1, 2, 6, 5], vec![2, 3, 7, 6], vec![3, 0, 4, 7]]; let a = Mesh::from_polygons("flat", v, &[], f).unwrap(); assert_closed(&a);
    close(run(&a, &cube([1.0, 0.0, 2.0], 1.0), Difference).volume(), 7.75, 1e-6, "through a flat triangle"); close(run(&a, &cube([1.5, 0.0, 2.0], 1.0), Difference).volume(), 7.75, 1e-6, "edge on its middle point");
}
#[test]
fn open_operands() {
    let grid = |s: f32, z: f32| Mesh::from_polygons("sheet", vec![Vec3::new(-s, -s, z), Vec3::new(s, -s, z), Vec3::new(s, s, z), Vec3::new(-s, s, z)], &[], [[0u32, 1, 2, 3]]).unwrap(); let a = cube([0.0; 3], 2.0);
    // A sheet cuts a solid in two and keeps the side it faces.
    let (d, r) = run_opt(&a, &[&grid(3.0, 0.5)], Difference, &BoolOptions::default()); assert_eq!(r.open_operands, [1]); assert_closed(&d); close(d.volume(), 2.0, 1e-6, "sheet as cutter"); assert!(d.positions.iter().all(|p| p.z >= 0.5));
    // A solid trims a sheet.
    let (d, _) = run_opt(&grid(3.0, 0.5), &[&a], Difference, &BoolOptions::default()); close(d.area(), 32.0, 1e-5, "sheet with a hole"); let (d, _) = run_opt(&grid(3.0, 0.5), &[&a], Intersect, &BoolOptions::default()); close(d.area(), 4.0, 1e-5, "sheet inside");
    // A cutter without its far cap still cuts.
    let mut f: Vec<Vec<u32>> = cube([1.0, 0.25, 0.25], 2.0).iter_faces().map(|f| f.to_vec()).collect(); f.pop(); let b = Mesh::from_polygons("tray", cube([1.0, 0.25, 0.25], 2.0).positions, &[], f).unwrap();
    for ht in [false, true] { let (d, _) = run_opt(&a, &[&b], Difference, &BoolOptions { hole_tolerant: ht, ..Default::default() }); assert_closed(&d); close(d.volume(), 8.0 - 3.0625, 1e-6, "open cutter"); let (i, _) = run_opt(&a, &[&b], Intersect, &BoolOptions { hole_tolerant: ht, ..Default::default() }); assert_closed(&i); close(i.volume(), 3.0625, 1e-6, "open cutter"); }
    // An open body keeps its opening and gains the notch's walls.
    let mut f: Vec<Vec<u32>> = a.iter_faces().map(|f| f.to_vec()).collect(); f.remove(1); let t = Mesh::from_polygons("cup", a.positions.clone(), &[], f).unwrap(); let (d, r) = run_opt(&t, &[&cube([1.0, 0.0, 0.0], 1.0)], Difference, &BoolOptions::default()); close(d.area(), 20.0 + 2.0, 1e-6, "cup"); assert_eq!(r.open_edges, 4);
}
#[test]
fn empty_and_bad_input() {
    let a = cube([0.0; 3], 2.0); let none = Mesh::default(); close(run(&a, &none, Difference).volume(), 8.0, 1e-6, "minus nothing"); close(run(&a, &none, Union).volume(), 8.0, 1e-6, "plus nothing"); assert_eq!(run(&a, &none, Intersect).faces_len(), 0); assert_eq!(run(&none, &a, Difference).faces_len(), 0); close(run(&none, &a, Union).volume(), 8.0, 1e-6, "nothing plus");
    assert_eq!(run(&none, &none, Union).faces_len(), 0); let d = boolean(&a, &[], Difference, &BoolOptions::default()).unwrap(); assert_eq!(d.positions, a.positions); assert_eq!(d.corner_vert, a.corner_vert);
    let mut b = a.clone(); b.positions[3].x = f32::NAN; let e = boolean(&a, &[(&b, Mat4::IDENTITY)], Union, &BoolOptions::default()).unwrap_err().to_string(); assert!(e.contains("operand 1") && e.contains("vertex 3"), "{e}");
    assert!(boolean(&a, &[(&cube([0.0; 3], 20.0), Mat4::from_scale(Vec3::splat(1e38)))], Union, &BoolOptions::default()).is_err());
}

/// Beveled operands: a sphere whose clamped bevel left 48 flat faces with doubled corners, a cut cube whose bevel crosses itself,
/// and a bevel whose faces, also ones far from the cut, pass one place twice. Volumes of the first are Blender's.
#[test]
fn flat_and_crossing_faces_from_a_bevel() {
    let all: serde_json::Value = serde_json::from_str(include_str!("fixtures/bevelled.json")).unwrap();
    let load = |n: &str| { let v = &all[n]; let p: Vec<Vec3> = v["p"].as_array().unwrap().iter().map(|p| Vec3::from_array(std::array::from_fn(|i| p[i].as_f64().unwrap() as f32))).collect(); let f: Vec<Vec<u32>> = v["f"].as_array().unwrap().iter().map(|f| f.as_array().unwrap().iter().map(|x| x.as_u64().unwrap() as u32).collect()).collect(); Mesh::from_polygons(n, p, &[], f).unwrap() };
    for (c, want) in [("A", Some([0.389949, 0.450668, 2.718393])), ("B", None), ("C", None)] {
        let (a, b) = (load(&format!("{c}1")), load(&format!("{c}2"))); let mut v = [0.0; 3];
        for (i, op) in [Intersect, Difference, Union].into_iter().enumerate() { let (m, r) = run_opt(&a, &[&b], op, &BoolOptions::default()); assert!(!r.uncertain, "{c} {op:?}: {r:?}"); v[i] = m.volume(); if let Some(w) = want { close(v[i], w[i], 1e-5, "volume"); } }
        let t = 1e-4 * (a.volume() + b.volume()); close(v[0] + v[1], a.volume(), t, "A&B + A-B"); close(v[2] + v[0], a.volume() + b.volume(), t, "A|B + A&B");
    }
}

/// Boxes that share flush sides, shifted along one axis.
#[test]
fn flush_boxes_shifted_along_an_axis() {
    let b = cuboid([-0.05, -0.05, -0.01], [0.05, 0.05, 0.01]);
    for ax in 0..3 { for d in [0.004, 0.01, 0.03, 0.049, 0.05, 0.07, 0.1] {
        let s = [0.1, 0.1, 0.02][ax]; if d > s { continue; } let mut v = [0.0f32; 3]; v[ax] = d; let c = moved(&b, Mat4::from_translation(Vec3::from_array(v))); let one = 0.1 * 0.1 * 0.02; let f = d as f64 / s as f64;
        for (op, want) in [(Union, one * (1.0 + f)), (Intersect, one * (1.0 - f)), (Difference, one * f)] { let (m, r) = run_opt(&b, &[&c], op, &BoolOptions::default()); assert!((m.volume() - want).abs() < 1e-9, "axis {ax} by {d} {op:?}: {} not {want}, {} faces, {r:?}", m.volume(), m.faces_len()); }
    } }
}

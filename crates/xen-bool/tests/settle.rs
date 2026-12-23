//! Faces of different operands in one plane but for rounding, and seams of earlier cuts.
mod common;
use common::*;
use xen_bool::{BoolOp::*, *};
use xen_core::*;

#[test]
fn turned_parts_that_share_planes() {
    let mut r = Rng(77); let ring = run(&cuboid([-5., -5., -1.], [5., 5., 1.]), &cylinder(2., -3., 3., 32), Difference);
    // Two parts and what they have in common.
    let l = [(cube([0.; 3], 2.), cube([0., 0., 2.], 2.), 0.), (cuboid([-5., -1., 0.], [5., 1., 1.]), cuboid([-1., -5., 1.], [1., 5., 2.]), 0.), (cube([0.; 3], 4.), cube([0., 0., 1.5], 1.), 1.), (ring, cylinder(2., -1., 1., 32), 0.), (cylinder(3., 0., 1., 32), cylinder(2., 1., 2., 24), 0.)];
    for (a, b, both) in &l { for _ in 0..25 {
        let x = Mat4::from_rotation_translation(r.rot(), Vec3::new(r.r(-9., 9.), r.r(-9., 9.), r.r(-9., 9.))); let (p, q) = (moved(a, x), moved(b, x)); let (va, vb) = (a.volume(), b.volume()); let tol = va * 1e-4;
        for (op, want) in [(Union, va + vb - both), (Difference, va - both), (Intersect, *both)] { let (m, rep) = run_opt(&p, &[&q], op, &BoolOptions::default()); close(m.volume(), want, tol, "volume"); assert_eq!(rep.non_manifold_edges, 0, "{op:?}"); if want == 0.0 { assert_eq!(m.faces_len(), 0, "a flake is left"); } }
    } }
}
#[test]
fn earlier_seams_stay_marked() {
    // By length: the edge that joins the first hole to the outline is crossed by the second, which cuts seam edges in two.
    let plate = cuboid([0.; 3], [6., 2., 1.]); let long = |m: &Mesh, on: &dyn Fn(usize) -> bool| (0..m.edges_len()).filter(|&e| on(e)).map(|e| m.positions[m.edges[e][0] as usize].distance(m.positions[m.edges[e][1] as usize]) as f64).sum::<f64>();
    let one = run(&plate, &cuboid([1., 0.5, -1.], [2., 1.5, 2.]), Difference); let two = run(&one, &cuboid([4., 0.5, -1.], [5., 1.5, 2.]), Difference);
    for (m, want) in [(&one, 8.0), (&two, 16.0)] { let k = m.bools("xen_cut_edge", Domain::Edge).unwrap(); close(long(m, &|e| k[e]), want, 1e-5, "marked"); }
    let id = two.ints("xen_cut_id", Domain::Edge).unwrap(); close(long(&two, &|e| id[e] == 0), 8.0, 1e-5, "only this call's seams name a cutter"); assert!(id.iter().all(|&i| i <= 0));
}

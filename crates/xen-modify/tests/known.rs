//! Answers known without Blender.
#![allow(clippy::chunks_exact_to_as_chunks, clippy::needless_range_loop, clippy::neg_cmp_op_on_partial_ord)] // negated comparisons also catch NaN
use xen_core::{AttrData, Domain, Mesh, Vec2, Vec3}; use xen_mesh::prim; use xen_modify::{decimate::{Collapse, collapse}, remesh::{Mode, Remesh, remesh}};
fn split(levels: i64) -> Mesh { let mut m = xen_core::Modifier::new("s", "SUBSURF").unwrap(); m.props.set("levels", levels).unwrap(); m.props.set("subdivision_type", "SIMPLE").unwrap(); xen_modify::apply(&prim::cube(2.0).unwrap(), &m, &NoScene).unwrap() }
struct NoScene; impl xen_modify::ModCtx for NoScene { fn object_mesh(&self, _: xen_core::Id<xen_core::Object>) -> xen_core::Result<(std::sync::Arc<Mesh>, xen_core::Mat4)> { Err(xen_core::XenError::not_found("object")) } fn render(&self) -> bool { false } fn object_matrix(&self, _: xen_core::Id<xen_core::Object>) -> xen_core::Mat4 { xen_core::Mat4::IDENTITY } }
fn open(m: &Mesh) -> usize { m.edge_corners().iter().filter(|e| e.1 != 2).count() }
#[test] fn collapse_of_flat_parts_is_exact() {
    // A cube of 8 x 8 squares a side: planes and creases only, so nothing may move off it.
    let c = split(3); let want = (c.volume(), c.area()); let o = collapse(&c, &Collapse { ratio: 0.1, ..Default::default() }).unwrap(); o.validate().unwrap(); assert_eq!(open(&o), 0); assert!((o.volume() - want.0).abs() < 1e-4, "{}", o.volume()); assert!((o.area() - want.1).abs() < 1e-4, "{}", o.area());
}
#[test] fn collapse_keeps_islands_and_repeats_itself() {
    let mut s = prim::ico_sphere(7, 1.0).unwrap(); assert!(s.faces_len() > 40_000);
    // Two islands, split at x = 0 by the face's middle: no corner may come to lie between them.
    let uv = (0..s.faces_len()).flat_map(|f| { let mid: f32 = s.face(f).map(|c| s.positions[s.corner_vert[c] as usize].x).sum(); s.face(f).map(|c| { let p = s.positions[s.corner_vert[c] as usize]; Vec2::new(if mid < 0.0 { 10.0 + p.y } else { p.y }, p.z) }).collect::<Vec<_>>() }).collect(); s.set_uv("UVMap", uv).unwrap();
    let c = Collapse { ratio: 0.1, ..Default::default() }; let a = collapse(&s, &c).unwrap(); let b = collapse(&s, &c).unwrap(); a.validate().unwrap(); assert_eq!(a.positions, b.positions); assert_eq!(a.corner_vert, b.corner_vert); assert_eq!(a.faces_len(), s.faces_len() / 10); assert_eq!(open(&a), 0);
    let uv = a.active_uv_map().unwrap(); for f in 0..a.faces_len() { let x: Vec<bool> = a.face(f).map(|c| uv[c].x > 5.0).collect(); assert!(x.iter().all(|i| *i == x[0]), "face {f} spans both islands"); for c in a.face(f) { assert!(uv[c].x.abs() < 1.1 || (uv[c].x - 10.0).abs() < 1.1); } }
    assert!((a.volume() / s.volume() - 1.0).abs() < 2e-3, "{}", a.volume() / s.volume());
}
#[test] fn collapse_to_nothing_stays_closed() { let s = prim::ico_sphere(3, 1.0).unwrap(); let o = collapse(&s, &Collapse { ratio: 0.0, ..Default::default() }).unwrap(); o.validate().unwrap(); assert_eq!(open(&o), 0); assert!(o.faces_len() >= 4 && o.faces_len() < 20, "{}", o.faces_len()); assert!(collapse(&s, &Collapse { ratio: f32::NAN, ..Default::default() }).is_err()); assert_eq!(collapse(&Mesh::default(), &Collapse::default()).unwrap().verts_len(), 0); }
#[test] fn collapse_keeps_materials_apart() {
    let mut c = split(3); let mid: Vec<i32> = (0..c.faces_len()).map(|f| (c.face(f).map(|k| c.positions[c.corner_vert[k] as usize].z).sum::<f32>() > 0.0) as i32).collect(); c.set_attr("material_index", Domain::Face, AttrData::Int(mid)).unwrap();
    let o = collapse(&c, &Collapse { ratio: 0.1, ..Default::default() }).unwrap(); let mat = o.ints("material_index", Domain::Face).unwrap(); for f in 0..o.faces_len() { for k in o.face(f) { let z = o.positions[o.corner_vert[k] as usize].z; assert!(if mat[f] == 1 { z > -1e-3 } else { z < 1e-3 }, "material {} at z {z}", mat[f]); } }
}
fn cells(mode: Mode, cell: f64) -> Remesh { Remesh { mode, cell, origin: xen_core::DVec3::ZERO, sharpness: 1.0, parts: None, smooth: false } }
#[test] fn remesh_of_a_sphere() {
    let s = prim::ico_sphere(5, 1.0).unwrap(); for mode in [Mode::Voxel, Mode::Smooth, Mode::Sharp] { let o = remesh(&s, &cells(mode, 0.05)).unwrap(); o.validate().unwrap(); assert_eq!(open(&o), 0); assert!((o.volume() / s.volume() - 1.0).abs() < 5e-3, "{mode:?} {}", o.volume() / s.volume()); for p in &o.positions { assert!((p.length() - 1.0).abs() < 2e-3, "{mode:?} {p}"); } }
    let o = remesh(&s, &cells(Mode::Blocks, 0.05)).unwrap(); let n = o.volume() / 0.05f64.powi(3); assert!((n - n.round()).abs() < 1e-2, "not whole cells: {n}");
}
#[test] fn remesh_joins_overlaps_and_keeps_touching_corners_manifold() {
    // Two unit cubes that overlap by half in x: the union's volume is 1.5.
    let mut a = prim::cube(1.0).unwrap(); let mut b = prim::cube(1.0).unwrap(); for p in &mut b.positions { p.x += 0.5; } a.append(&b); let o = remesh(&a, &cells(Mode::Voxel, 0.05)).unwrap(); assert_eq!(open(&o), 0); assert!((o.volume() - 1.5).abs() < 0.01, "{}", o.volume());
    // Two cubes that share only an edge, and two that share only a corner.
    for d in [Vec3::new(1.0, 1.0, 0.0), Vec3::ONE] { let mut a = prim::cube(1.0).unwrap(); let mut b = prim::cube(1.0).unwrap(); for p in &mut b.positions { *p += d; } a.append(&b); for m in [Mode::Voxel, Mode::Blocks] { let o = remesh(&a, &cells(m, 0.13)).unwrap(); o.validate().unwrap(); assert_eq!(open(&o), 0, "{m:?} {d}"); } }
}
#[test] fn remesh_refuses_what_it_cannot_do() { let s = prim::ico_sphere(2, 1.0).unwrap(); assert!(remesh(&s, &cells(Mode::Voxel, 0.0)).is_err()); assert!(remesh(&s, &cells(Mode::Voxel, 1e-9)).is_err()); assert!(remesh(&s, &cells(Mode::Voxel, f64::NAN)).is_err()); assert_eq!(remesh(&Mesh::default(), &cells(Mode::Voxel, 0.1)).unwrap().faces_len(), 0); }

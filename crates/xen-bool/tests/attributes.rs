//! What a cut carries over: materials, UVs, colours, names, weights, normals, sharp edges, seam marks.
mod common;
use common::*;
use xen_bool::{BoolOp::*, *};
use xen_core::*;

fn dressed(at: [f32; 3], tag: i32, mats: &[u32], mat: i32) -> Mesh {
    let mut m = cube(at, 2.0); let n = m.corners_len();
    // UV = (x + 2y, z - y) and a colour ramp: linear, so interpolation is exact anywhere on a face.
    let p: Vec<Vec3> = m.corner_vert.iter().map(|&v| m.positions[v as usize]).collect();
    m.set_uv("map", p.iter().map(|p| Vec2::new(p.x + 2.0 * p.y, p.z - p.y)).collect()).unwrap(); m.set_attr("tint", Domain::Corner, AttrData::Color(p.iter().map(|p| [p.x, p.y, p.z, 1.0]).collect())).unwrap();
    let f: Vec<Vec3> = m.face_normals(); let of = m.corner_faces(); m.set_attr("custom_normal", Domain::Corner, AttrData::Float3((0..n).map(|c| f[of[c] as usize]).collect())).unwrap();
    m.set_attr("part", Domain::Face, AttrData::Str((0..6).map(|i| format!("{tag}/{i}")).collect())).unwrap(); m.set_attr("piece", Domain::Face, AttrData::Int((0..6).map(|i| tag * 10 + i).collect())).unwrap();
    m.set_attr("sharp_edge", Domain::Edge, AttrData::Bool(vec![true; 12])).unwrap(); m.set_attr("heat", Domain::Point, AttrData::Float(m.positions.iter().map(|p| p.x - p.z).collect())).unwrap();
    m.set_attr("material_index", Domain::Face, AttrData::Int(vec![mat; 6])).unwrap(); m.materials = mats.iter().map(|&i| Some(Id::from_raw(i, 1))).collect();
    m.vertex_groups = vec!["all".into(), format!("g{tag}")]; m.weights = m.positions.iter().map(|p| SmallVec::from_slice(&[(0u16, 1.0), (1u16, (p.x + 2.0) / 4.0)])).collect(); m
}
#[test]
fn everything_is_carried_through() {
    let (a, b) = (dressed([0.0; 3], 1, &[7, 8], 1), dressed([1.0, 0.25, 0.25], 2, &[8, 9, 5], 2));
    for op in [Difference, Union, Intersect] {
        let (m, r) = run_opt(&a, &[&b], op, &BoolOptions::default()); let (tint, uv, cn) = (&m.attributes["tint"].data, m.active_uv_map().unwrap(), m.vec3s("custom_normal", Domain::Corner).unwrap()); let AttrData::Color(tint) = tint else { panic!() };
        let of = m.corner_faces(); let normals = m.face_normals(); let id = m.ints("xen_cut_face", Domain::Face).unwrap(); let piece = m.ints("piece", Domain::Face).unwrap(); let AttrData::Str(part) = &m.attributes["part"].data else { panic!() };
        for c in 0..m.corners_len() { let p = m.positions[m.corner_vert[c] as usize]; assert!(uv[c].distance(Vec2::new(p.x + 2.0 * p.y, p.z - p.y)) < 1e-5); assert!(Vec3::new(tint[c][0], tint[c][1], tint[c][2]).distance(p) < 1e-5); assert!(cn[c].distance(normals[of[c] as usize]) < 1e-5, "{op:?} normal"); }
        for f in 0..m.faces_len() { assert_eq!(piece[f] / 10, id[f] + 2); assert_eq!(part[f], format!("{}/{}", piece[f] / 10, piece[f] % 10)); assert_eq!(m.material_index(f), if id[f] < 0 { 1 } else { 0 }, "slot 2 is not there in the first mesh"); }
        assert_eq!(m.materials.iter().map(|m| m.unwrap().index).collect::<Vec<_>>(), [7, 8, 9, 5]);
        let heat = m.floats("heat", Domain::Point).unwrap(); for (p, h) in m.positions.iter().zip(heat) { assert!((p.x - p.z - h).abs() < 1e-5); }
        assert_eq!(m.vertex_groups, ["all", "g1", "g2"]); for (p, w) in m.positions.iter().zip(&m.weights) { assert!((w.iter().find(|w| w.0 == 0).unwrap().1 - 1.0).abs() < 1e-5); let k = w.iter().find(|w| w.0 > 0).unwrap().1; assert!((k - (p.x + 2.0) / 4.0).abs() < 1e-5); }
        // Old edges stay sharp, seams are marked and are not sharp.
        let (cut, sharp, ids) = (m.bools("xen_cut_edge", Domain::Edge).unwrap(), m.bools("sharp_edge", Domain::Edge).unwrap(), m.ints("xen_cut_id", Domain::Edge).unwrap()); let ec = m.edge_corners();
        for e in 0..m.edges_len() { let two = id[of[ec[e].0[0] as usize] as usize] != id[of[ec[e].0[1] as usize] as usize]; assert_eq!(cut[e], two); assert_eq!(sharp[e], !two); assert_eq!(ids[e], if two { 0 } else { -1 }); } assert_eq!(cut.iter().filter(|c| **c).count(), 6); assert_eq!(r.cut_edges, 6);
    }
    let (m, _) = run_opt(&a, &[&b], Difference, &BoolOptions { material_transfer: true, mark_cuts: false, ..Default::default() }); let id = m.ints("piece", Domain::Face).unwrap(); for f in 0..m.faces_len() { assert_eq!(m.materials[m.material_index(f)].unwrap().index, if id[f] < 20 { 8 } else { 5 }); } assert!(m.attr("xen_cut_edge").is_none());
}
#[test]
fn transforms_and_mirrors() {
    let (a, b) = (cube([0.0; 3], 2.0), cube([0.0; 3], 1.0)); for x in [Mat4::from_translation(Vec3::new(1.0, 0.0, 0.0)), Mat4::from_translation(Vec3::new(1.0, 0.0, 0.0)) * Mat4::from_scale(Vec3::new(-1.0, 1.0, 1.0))] { let m = boolean(&a, &[(&b, x)], Difference, &BoolOptions::default()).unwrap(); m.validate().unwrap(); assert_closed(&m); close(m.volume(), 7.5, 1e-6, "moved"); }
}
#[test]
fn seams_are_told_apart() {
    let plate = cuboid([0.0; 3], [6.0, 2.0, 1.0]); let c = [cube([1.0, 1.0, 1.0], 0.5), cube([3.0, 1.0, 1.0], 0.5), cube([5.0, 1.0, 1.0], 0.5)]; let (m, _) = run_opt(&plate, &c.iter().collect::<Vec<_>>(), Difference, &BoolOptions::default());
    let id = m.ints("xen_cut_id", Domain::Edge).unwrap(); for (e, &k) in m.edges.iter().zip(id) { if k >= 0 { let x = m.positions[e[0] as usize].x; assert!((x - (1.0 + 2.0 * k as f32)).abs() <= 0.25); } } for k in 0..3 { assert_eq!(id.iter().filter(|x| **x == k).count(), 4); }
}
#[test]
fn flush_faces_come_from_the_first_mesh() { let (a, b) = (dressed([0.0; 3], 1, &[1, 2], 1), dressed([1.0, 0.0, 0.0], 2, &[1, 2], 0)); let (m, _) = run_opt(&a, &[&b], Union, &BoolOptions::default()); close(m.volume(), 12.0, 1e-6, "volume"); let id = m.ints("xen_cut_face", Domain::Face).unwrap(); let mine: f64 = (0..m.faces_len()).filter(|&f| id[f] < 0).map(|f| m.face_area(f)).sum(); close(mine, 20.0, 1e-5, "area of the first"); }

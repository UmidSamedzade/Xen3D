//! Operations with answers known from geometry, kept data, and bad input.
use std::f64::consts::TAU;
use xen_core::*;
use xen_mesh::{check::lint, edit::*, ops::*, prim, query::KdTree};

struct Rng(u64);
impl Rng { fn f(&mut self) -> f32 { self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); ((self.0 >> 40) as f32 / 16777216.0) * 2.0 - 1.0 } fn v(&mut self) -> Vec3 { Vec3::new(self.f(), self.f(), self.f()) } }
/// Every kind of data, each a linear function of place, so that any right interpolation keeps it so.
fn loaded(mut m: Mesh) -> Mesh {
    let p = m.positions.clone(); let lin = |p: Vec3| p.x * 0.3 + p.y * 0.2 - p.z * 0.1 + 2.0; m.set_attr("temp", Domain::Point, AttrData::Float(p.iter().map(|p| lin(*p)).collect())).unwrap(); m.vertex_groups = vec!["a".into()]; m.weights = p.iter().map(|p| SmallVec::from_slice(&[(0u16, lin(*p) / 4.0)])).collect();
    let key = |name: &str, d: Vec3| ShapeKey { name: name.into(), value: 0.0, slider_min: 0.0, slider_max: 1.0, mute: false, relative_to: 0, vertex_group: String::new(), positions: p.iter().map(|p| *p + d).collect() }; m.shape_keys = Some(ShapeKeys { relative: true, keys: vec![key("Basis", Vec3::ZERO), key("up", Vec3::Z)], ..Default::default() });
    let c: Vec<Vec2> = m.corner_vert.iter().map(|&v| { let p = p[v as usize]; Vec2::new(p.x + p.z, p.y - p.z) }).collect(); m.set_uv("lin", c).unwrap(); m
}
fn still_loaded(m: &Mesh, what: &str) {
    m.validate().unwrap_or_else(|e| panic!("{what}: {e}")); let lin = |p: Vec3| p.x * 0.3 + p.y * 0.2 - p.z * 0.1 + 2.0; let t = m.floats("temp", Domain::Point).unwrap(); let k = m.shape_keys.as_ref().unwrap(); let uv = m.uv("lin").unwrap(); assert_eq!(m.weights.len(), m.verts_len(), "{what}");
    for (i, p) in m.positions.iter().enumerate() { assert!((t[i] - lin(*p)).abs() < 1e-4, "{what}: vertex {i} attribute {} not {}", t[i], lin(*p)); assert!((m.weights[i][0].1 - lin(*p) / 4.0).abs() < 1e-4, "{what}: weight"); assert!(k.keys[0].positions[i].distance(*p) < 1e-5 && k.keys[1].positions[i].distance(*p + Vec3::Z) < 1e-5, "{what}: shape key at {i}"); }
    for (c, &v) in m.corner_vert.iter().enumerate() { let p = m.positions[v as usize]; assert!(uv[c].distance(Vec2::new(p.x + p.z, p.y - p.z)) < 1e-4, "{what}: uv of corner {c}"); }
}
#[test]
fn data_survives_every_cut() {
    let g = || loaded(prim::uv_sphere(16, 9, 1.0).unwrap()); let some = [3u32, 20, 21, 40, 41, 60]; type Op = fn(&mut Mesh, &[u32]) -> Result<()>;
    let list: [(&str, Op); 13] = [("bisect", |m, _| bisect_plane(m, Vec3::new(0.0, 0.0, 0.1), Vec3::new(0.3, 0.2, 1.0), false, false, 1e-5).map(|_| ())), ("bisect clear", |m, _| bisect_plane(m, Vec3::new(0.0, 0.0, 0.1), Vec3::new(0.3, 0.2, 1.0), true, false, 1e-5).map(|_| ())), ("subdivide", |m, _| { let e: Vec<u32> = (0..m.edges_len() as u32).collect(); subdivide_edges(m, &e, &SubdivideOptions { cuts: 2, grid_fill: true, ..Default::default() }).map(|_| ()) }), ("triangulate", |m, _| triangulate(m, None, QuadMethod::Beauty, NgonMethod::Beauty)), ("delete", |m, f| delete(m, &Geom::faces(f), DeleteContext::Faces)), ("dissolve faces", |m, f| dissolve_faces(m, &f[1..3], false)), ("dissolve limit", |m, _| dissolve_limit(m, 0.3, Delimit::default(), None, None)), ("split", |m, f| split(m, &Geom::faces(f)).map(|_| ())), ("duplicate", |m, f| duplicate(m, &Geom::faces(f)).map(|_| ())), ("extrude", |m, f| extrude_face_region(m, f, &ExtrudeOptions::default()).map(|_| ())), ("inset flat", |m, f| inset_individual(m, f, &InsetOptions { thickness: 0.02, interpolate: true, ..Default::default() }).map(|_| ())), ("split edges", |m, f| split_edges(m, f)), ("weld", |m, _| remove_doubles(m, None, 1e-6).map(|_| ()))];
    for (name, op) in list { let mut m = g(); op(&mut m, &some).unwrap_or_else(|e| panic!("{name}: {e}")); if name == "inset flat" || name == "extrude" { m.validate().unwrap(); assert_eq!(m.weights.len(), m.verts_len()); } else { still_loaded(&m, name); } }
}
#[test]
fn hulls() {
    let mut r = Rng(2); let cube: Vec<Vec3> = (0..8).map(|i| Vec3::new((i & 1) as f32, (i >> 1 & 1) as f32, (i >> 2) as f32)).collect(); let mut p = cube.clone(); p.extend((0..500).map(|_| r.v() * 0.49 + 0.5)); p.extend(cube.iter()); let m = hull(&p).unwrap(); assert_eq!((m.verts_len(), m.faces_len()), (8, 12)); assert!((lint(&m).volume - 1.0).abs() < 1e-6);
    // Flat grids of points on every side, tiny and exact.
    for k in [1.0f32, 1e-5] { let mut p = vec![]; for x in 0..6 { for y in 0..6 { for z in 0..6 { p.push(Vec3::new(x as f32, y as f32, z as f32) * k); } } } let m = hull(&p).unwrap(); let l = lint(&m); assert!(l.closed && (l.volume - 125.0 * (k as f64).powi(3)).abs() < 1e-3 * 125.0 * (k as f64).powi(3), "{l:?}"); }
    let s: Vec<Vec3> = (0..20000).map(|_| r.v().normalize()).collect(); let m = hull(&s).unwrap(); let l = lint(&m); assert!(l.closed && l.inverted_shells == 0 && (l.volume - 4.18879).abs() < 0.01, "{}", l.volume); assert_eq!(m.faces_len(), 2 * m.verts_len() - 4);
    assert!(hull(&[Vec3::ZERO, Vec3::X, Vec3::Y, Vec3::X + Vec3::Y]).is_err() && hull(&[]).is_err() && hull(&[Vec3::ONE; 9]).is_err()); let mut m = Mesh { positions: cube, ..Default::default() }; let g = convex_hull(&mut m, None).unwrap(); assert_eq!((g.faces.len(), g.edges.len(), m.faces_len()), (12, 18, 12)); m.validate().unwrap();
}
#[test]
fn turning_and_mirroring() {
    let sq = Mesh::from_polygons("s", vec![Vec3::new(2., 0., 0.), Vec3::new(3., 0., 0.), Vec3::new(3., 0., 1.), Vec3::new(2., 0., 1.)], &[], [[0u32, 1, 2, 3]]).unwrap(); let n = 48u32; let a = n as f64 * 0.5 * (TAU / n as f64).sin();
    let mut m = sq.clone(); delete(&mut m, &Geom::faces(vec![0]), DeleteContext::FacesOnly).unwrap(); let e = Geom::edges((0..4).collect::<Vec<u32>>()); spin(&mut m, &e, &SpinOptions { axis: Vec3::Z, angle: TAU as f32, steps: n, merge: true, ..Default::default() }).unwrap(); recalc_face_normals(&mut m, None).unwrap(); let l = lint(&m); assert!(l.closed && (l.volume - a * 5.0).abs() < 1e-3, "{} {:?}", l.volume, l.problems); assert_eq!((m.verts_len(), m.faces_len()), (4 * n as usize, 4 * n as usize));
    let mut half = prim::cube(2.0).unwrap(); bisect_plane(&mut half, Vec3::ZERO, Vec3::X, true, false, 1e-6).unwrap(); let all = Geom::all(&half); let mut m = half.clone(); mirror(&mut m, &all, &Mat4::IDENTITY, 1e-5, 0).unwrap(); let l = lint(&m); assert!(l.closed && (l.volume - 8.0).abs() < 1e-5, "{l:?}"); assert_eq!(m.verts_len(), 12); let mut m = half; symmetrize(&mut m, "X", 1e-5).unwrap(); assert!((lint(&m).volume - 8.0).abs() < 1e-5);
}
#[test]
fn collapsing_and_tracking() {
    let mut m = prim::cube(2.0).unwrap(); collapse(&mut m, &[0]).unwrap(); m.validate().unwrap(); assert_eq!((m.verts_len(), m.faces_len()), (7, 6)); assert!(lint(&m).closed);
    let src = prim::uv_sphere(12, 8, 1.0).unwrap(); let mut m = src.clone(); let (_, r) = tracked(&mut m, |m| delete(m, &Geom::faces(vec![5, 6, 7]), DeleteContext::Faces)).unwrap(); assert_eq!(r.faces.iter().filter(|f| **f == NONE).count(), 3); for (o, &n) in r.faces.iter().enumerate() { if n != NONE { assert!(src.face_center(o).distance(m.face_center(n as usize)) < 1e-6); } } for (o, &n) in r.verts.iter().enumerate() { if n != NONE { assert_eq!(src.positions[o], m.positions[n as usize]); } } assert!(!m.attributes.keys().any(|k| k.starts_with(".xen")));
}
#[test]
fn tiny_things_stay() {
    // A part with 0.01 mm features beside a 1 m one: nothing gets lost, whatever the scale.
    let small = prim::uv_sphere(16, 9, 5e-6).unwrap(); let mut m = prim::cube(1.0).unwrap(); m.append(&small); let v = m.verts_len(); assert_eq!(remove_doubles(&mut m, None, 1e-8).unwrap(), 0); recalc_face_normals(&mut m, None).unwrap(); dissolve_degenerate(&mut m, None, 1e-9).unwrap(); assert_eq!(m.verts_len(), v); triangulate(&mut m, None, QuadMethod::Beauty, NgonMethod::Beauty).unwrap(); let l = lint(&m); assert!(l.closed && l.zero_area_faces == 0 && l.inconsistent_edges == 0, "{:?}", l.problems);
    let mut s = small; let c = bisect_plane(&mut s, Vec3::ZERO, Vec3::new(0.2, 0.1, 1.0), true, false, 1e-10).unwrap(); assert!(c.verts.len() >= 16); let f = edge_loop_fill(&mut s, &c.edges).unwrap(); assert_eq!(f.len(), 1); recalc_face_normals(&mut s, None).unwrap(); let l = lint(&s); assert!(l.closed && l.volume > 0.0, "{:?}", l.problems);
}
#[test]
fn doubles_match_brute_force() {
    let mut r = Rng(8); for k in [1.0f32, 1e-5] { let mut p: Vec<Vec3> = (0..1500).map(|_| r.v() * k).collect(); for i in 0..500 { let q = p[i] + r.v() * 0.0004 * k; p.push(q); } let m = Mesh { positions: p.clone(), ..Default::default() }; let d = find_doubles(&m, None, 0.001 * k); let t = KdTree::new(&p); for (i, &x) in d.iter().enumerate() { if x != i as u32 { assert!(p[i].distance(p[x as usize]) <= 0.001 * k); } else { assert!(t.range(p[i], 0.001 * k).iter().all(|n| n.0 as usize == i || d[n.0 as usize] == i as u32 || d[n.0 as usize] != n.0), "vertex {i} has a free neighbour"); } } }
}
#[test]
fn bad_input_is_an_error_not_a_crash() {
    let g = || prim::cube(1.0).unwrap(); let far = [999u32]; let o = InsetOptions { thickness: 0.1, ..Default::default() }; let mut fail = vec![]; let mut t = |n: &str, e: bool| if !e { fail.push(n.to_string()) };
    t("delete", delete(&mut g(), &Geom::faces(far), DeleteContext::Faces).is_err()); t("inset", inset_individual(&mut g(), &far, &o).is_err()); t("region", inset_region(&mut g(), &far, &o).is_err()); t("extrude", extrude_face_region(&mut g(), &far, &ExtrudeOptions::default()).is_err()); t("bridge", bridge_loops(&mut g(), &far, &BridgeOptions::default()).is_err()); t("bridge none", bridge_loops(&mut g(), &[], &BridgeOptions::default()).is_err()); t("subdivide", subdivide_edges(&mut g(), &far, &SubdivideOptions { cuts: 1, ..Default::default() }).is_err()); t("poke", poke(&mut g(), &far, 0.0, PokeCenter::Mean, false).is_err()); t("weld", weld(&mut g(), &[0; 3]).is_err()); t("dissolve", dissolve_verts(&mut g(), &far).is_err()); t("triangulate", triangulate(&mut g(), Some(&far), QuadMethod::Beauty, NgonMethod::Beauty).is_err()); t("symmetrize", symmetrize(&mut g(), "W", 0.0).is_err()); t("plane", bisect_plane(&mut g(), Vec3::ZERO, Vec3::ZERO, false, false, 0.0).is_err()); t("smooth", subdivide_edges(&mut g(), &[0], &SubdivideOptions { cuts: 1, smooth: 1.0, ..Default::default() }).is_err());
    assert!(fail.is_empty(), "no error from {fail:?}");
    // An empty mesh, and one with a flat face and coincident points, go through everything.
    let bad = Mesh::from_polygons("b", vec![Vec3::ZERO, Vec3::ZERO, Vec3::X, Vec3::X * 2.0, Vec3::Y, Vec3::Y], &[[4, 5]], [vec![0u32, 1, 2], vec![0, 2, 3], vec![1, 2, 4, 5]]).unwrap();
    for m in [Mesh::default(), bad] { let all = Geom::all(&m); let run = |f: &dyn Fn(&mut Mesh)| { let mut x = m.clone(); f(&mut x); x.validate().unwrap(); }; run(&|m| { let _ = remove_doubles(m, None, 1e-4); }); run(&|m| { let _ = recalc_face_normals(m, None); }); run(&|m| { let _ = triangulate(m, None, QuadMethod::Beauty, NgonMethod::Beauty); }); run(&|m| { let _ = dissolve_limit(m, 0.1, Delimit::default(), None, None); }); run(&|m| { let _ = dissolve_degenerate(m, None, 1e-4); }); run(&|m| { let _ = extrude_face_region(m, &all.faces, &ExtrudeOptions::default()); }); run(&|m| { let _ = inset_region(m, &all.faces, &o); }); run(&|m| { let _ = inset_individual(m, &all.faces, &o); }); run(&|m| { let _ = subdivide_edges(m, &all.edges, &SubdivideOptions { cuts: 2, ..Default::default() }); }); run(&|m| { let _ = poke(m, &all.faces, 0.1, PokeCenter::MeanWeighted, true); }); run(&|m| { let _ = bisect_plane(m, Vec3::X * 0.5, Vec3::X, false, true, 1e-5); }); run(&|m| { let _ = fill_holes(m, 0); }); run(&|m| { let _ = symmetrize(m, "X", 1e-5); }); run(&|m| { let _ = collapse(m, &all.edges); }); run(&|m| { let _ = xen_mesh::normals::shade_smooth_by_angle(m, 0.5, false); }); lint(&m); }
}
/// Two slabs in line, as a union gives them: the corners of the second lie on the long edges of the first and have only two edges.
#[test]
fn vertices_between_two_edges_go_and_the_faces_stay() {
    let base = Mesh::from_polygons("slab", [0.0f32, 1.0].iter().flat_map(|&z| [[0.0, 0.0], [1.0, 0.0], [2.0, 0.0], [2.0, 1.0], [1.0, 1.0], [0.0, 1.0]].map(|p| Vec3::new(p[0], p[1], z))).collect(), &[],
        [vec![5u32, 4, 3, 2, 1, 0], vec![6, 7, 8, 9, 10, 11], vec![0, 1, 2, 8, 7, 6], vec![2, 3, 9, 8], vec![3, 4, 5, 11, 10, 9], vec![5, 0, 6, 11]]).unwrap();
    let mut m = base.clone(); dissolve_verts(&mut m, &[1, 4, 7, 10]).unwrap(); m.validate().unwrap();
    assert_eq!((m.verts_len(), m.edges_len(), m.faces_len()), (8, 12, 6)); assert!((m.volume() - 2.0).abs() < 1e-6 && (m.area() - 10.0).abs() < 1e-6);
    // A corner with three edges still joins its faces.
    let mut m = base; dissolve_verts(&mut m, &[0]).unwrap(); m.validate().unwrap(); assert_eq!(m.faces_len(), 4);
}
/// Faces that already share vertices with others must not be cut along them. closed.json: a cylinder and a torus, bevelled, joined to an ico sphere.
#[test]
fn closed_meshes_keep_two_faces_to_an_edge() {
    #[derive(serde::Deserialize)] struct Case { v: Vec<[f32; 3]>, f: Vec<Vec<u32>> }
    let c: Case = serde_json::from_str(include_str!("fixtures/closed.json")).unwrap(); let mut list = vec![("closed".to_string(), Mesh::from_polygons("c", c.v.iter().map(|p| Vec3::from(*p)).collect(), &[], &c.f).unwrap())];
    // Two polygons back to back: whatever diagonals the one takes, the other has to do without.
    for n in [4u32, 5, 8, 30, 100, 300] { let p = (0..n).map(|i| { let a = i as f64 / n as f64 * TAU; Vec3::new(a.cos() as f32, a.sin() as f32, 0.0) }).collect(); list.push((format!("pillow {n}"), Mesh::from_polygons("p", p, &[], [(0..n).collect::<Vec<_>>(), (0..n).rev().collect()]).unwrap())); }
    let mut bad = vec![];
    for (name, m) in list { for (quad, ngon) in [(QuadMethod::Beauty, NgonMethod::Beauty), (QuadMethod::Fixed, NgonMethod::EarClip)] {
        let src = loaded(m.clone()); assert!(src.edge_corners().iter().all(|x| x.1 == 2)); let mut m = src.clone(); triangulate(&mut m, None, quad, ngon).unwrap(); m.validate().unwrap(); assert_eq!(m.positions, src.positions); assert_eq!(m.faces_len(), src.corners_len() - 2 * src.faces_len(), "{name}");
        let e = m.edge_corners(); let over = e.iter().filter(|x| x.1 != 2).count(); let wound = e.iter().filter(|(c, n)| *n == 2 && m.corner_vert[c[0] as usize] == m.corner_vert[c[1] as usize]).count(); if over + wound > 0 { bad.push(format!("{name} {quad:?}: {over} edges without two faces, {wound} wound alike")); }
        // Every triangle still lies in its face: areas and corner data as before.
        let (a, b) = (src.area(), m.area()); if (a - b).abs() > a * 1e-3 { bad.push(format!("{name}: area {a} -> {b}")); }
        for (v, uv) in m.corner_vert.iter().zip(m.uv("lin").unwrap()) { let p = m.positions[*v as usize]; assert!(uv.distance(Vec2::new(p.x + p.z, p.y - p.z)) < 1e-5); }
    } }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

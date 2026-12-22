//! Curves and primitives against meshes Blender 5.2.1 made (fixtures/make_curves.py).
#![allow(clippy::possible_missing_else, clippy::suspicious_else_formatting, clippy::needless_range_loop)]
use serde_json::Value;
use xen_core::*;
use xen_mesh::{curve, edit, prim::*};

fn data() -> Value { serde_json::from_str(include_str!("fixtures/curves.json")).unwrap() }
fn v3(v: &Value) -> Vec3 { let f = |i: usize| v[i].as_f64().unwrap() as f32; Vec3::new(f(0), f(1), f(2)) }
fn curve_of(v: &Value) -> Curve {
    let mut c = Curve { name: "c".into(), kind: "CURVE".into(), splines: serde_json::from_value(Value::Array(v["splines"].as_array().unwrap().iter().map(|s| { let mut s = s.clone(); for p in s["points"].as_array_mut().unwrap() { p.as_object_mut().unwrap(); } s }).collect())).unwrap(), materials: vec![], bevel_object: None, props: PropBag::new("types/Curve"), anim: Default::default(), custom: Default::default() };
    c.props.set_raw("dimensions", "3D"); for (k, x) in v["props"].as_object().unwrap() { c.props.set_raw(k, PropValue::from_json(x)); } c
}
/// Every place in a is in b and the other way round.
fn same_points(a: &[Vec3], b: &[Vec3], tol: f32) -> Option<f32> { let d = |a: &[Vec3], b: &[Vec3]| { let t = xen_mesh::query::KdTree::new(b); a.iter().map(|p| t.nearest(*p).map_or(f32::INFINITY, |x| x.1)).fold(0.0, f32::max) }; let e = d(a, b).max(d(b, a)); (e > tol).then_some(e) }

#[test]
fn curves_match_blender() {
    let d = data(); let mut bad = vec![]; let cases = d["curves"].as_array().unwrap(); assert!(cases.len() > 100);
    for c in cases {
        let name = c["name"].as_str().unwrap(); let bevel = (!c["bevel"].is_null()).then(|| { let mut b = c["bevel"].clone(); b["props"]["dimensions"] = "2D".into(); curve_of(&b) }); let r = &c["mesh"];
        let m = match curve::curve_to_mesh(&curve_of(&c["curve"]), bevel.as_ref()) { Ok(m) => m, Err(e) => { bad.push(format!("{name}: {e}")); continue; } }; if let Err(e) = m.validate() { bad.push(format!("{name}: {e}")); }
        let want: Vec<Vec3> = r["v"].as_array().unwrap().iter().map(v3).collect(); let n = |k: &str| r[k].as_u64().unwrap() as usize; let mut why = vec![];
        if (m.verts_len(), m.edges_len(), m.faces_len()) != (want.len(), n("e"), n("f")) { why.push(format!("v e f {:?} not {:?}", (m.verts_len(), m.edges_len(), m.faces_len()), (want.len(), n("e"), n("f")))); }
        if let Some(e) = same_points(&m.positions, &want, 2e-4) { why.push(format!("points off by {e}")); }
        let area: f64 = (0..m.faces_len()).map(|f| m.face_area(f)).sum(); let wa = r["area"].as_f64().unwrap(); if (area - wa).abs() > wa * 2e-3 + 1e-6 { why.push(format!("area {area} not {wa}")); }
        let nm = m.face_normals(); let s: Vec3 = nm.iter().enumerate().map(|(f, n)| *n * m.face_area(f) as f32).sum(); if s.distance(v3(&r["n"])) > wa as f32 * 2e-3 + 1e-5 { why.push(format!("normals {s} not {:?}", r["n"])); }
        let flat = m.bools("sharp_face", Domain::Face).map_or(0, |f| f.iter().filter(|x| **x).count()); if m.faces_len() - flat != n("smooth") { why.push(format!("smooth {} not {}", m.faces_len() - flat, n("smooth"))); }
        if let (Some(uv), Some(w)) = (m.uv("UVMap"), r["uv"][0].as_f64()) { let a: f64 = (0..m.faces_len()).map(|f| m.face(f)).filter(|f| f.len() == 4).map(|f| { let q = &uv[f]; (0..4).map(|i| q[i].perp_dot(q[(i + 1) % 4]) as f64).sum::<f64>().abs() * 0.5 }).sum(); if (a - w).abs() > 1e-3 { why.push(format!("uv area {a} not {w}")); } }
        if !why.is_empty() { bad.push(format!("{name}: {}", why.join("; "))); }
    }
    assert!(bad.is_empty(), "{} of {}\n{}", bad.len(), cases.len(), bad.join("\n"));
}
#[test]
fn primitives_match_blender() {
    let d = data(); let mut bad = vec![];
    for c in d["prims"].as_array().unwrap() {
        let a = &c["args"]; let f = |k: &str| a[k].as_f64().unwrap() as f32; let u = |k: &str| a[k].as_u64().unwrap() as u32; let cap = |k: &str| match a[k].as_str().unwrap() { "NOTHING" => Cap::None, "NGON" => Cap::Ngon, _ => Cap::Tris }; let name = format!("{} {}", c["name"], a);
        let m = match c["name"].as_str().unwrap() { "cube" => cube(f("size")), "plane" => plane(f("size")), "grid" => grid(u("x_subdivisions"), u("y_subdivisions"), f("size")), "uv_sphere" => uv_sphere(u("segments"), u("ring_count"), f("radius")), "ico_sphere" => ico_sphere(u("subdivisions"), f("radius")), "cylinder" => cylinder(u("vertices"), f("radius"), f("depth"), cap("end_fill_type")), "cone" => cone(u("vertices"), f("radius1"), f("radius2"), f("depth"), cap("end_fill_type")), "circle" => circle(u("vertices"), f("radius"), cap("fill_type")), _ => torus(u("major_segments"), u("minor_segments"), f("major_radius"), f("minor_radius")) }.unwrap();
        m.validate().unwrap(); let want: Vec<Vec3> = c["v"].as_array().unwrap().iter().map(v3).collect(); let faces: Vec<Vec<u32>> = serde_json::from_value(c["f"].clone()).unwrap();
        if m.verts_len() != want.len() || m.faces_len() != faces.len() || m.edges_len() != c["e"].as_u64().unwrap() as usize { bad.push(format!("{name}: counts {} {} {}", m.verts_len(), m.edges_len(), m.faces_len())); continue; } if let Some(e) = same_points(&m.positions, &want, 1e-5) { bad.push(format!("{name}: off by {e}")); }
        // Faces as sets of (place, uv), independent of numbering.
        let uv = c["uv"].as_array().unwrap(); let q = |p: Vec3, t: Vec2| [p.x, p.y, p.z, t.x, t.y].map(|x| (x * 2000.0).round() as i32); let start = |mut v: Vec<[i32; 5]>| { let i = (0..v.len()).min_by_key(|&i| v[i]).unwrap_or(0); v.rotate_left(i); v };
        let mut k = 0; let mut theirs: Vec<_> = faces.iter().map(|f| start(f.iter().map(|&v| { let t = uv.get(k).map(|u| Vec2::new(u[0].as_f64().unwrap() as f32, u[1].as_f64().unwrap() as f32)).unwrap_or_default(); k += 1; q(want[v as usize], t) }).collect())).collect(); let mu = m.uv("UVMap");
        let mut ours: Vec<_> = (0..m.faces_len()).map(|f| m.face(f)).map(|r| start(r.map(|c| q(m.positions[m.corner_vert[c] as usize], mu.filter(|_| !uv.is_empty()).map(|u| u[c]).unwrap_or_default())).collect())).collect(); theirs.sort(); ours.sort();
        let near = |a: &Vec<[i32; 5]>, b: &Vec<[i32; 5]>| a.len() == b.len() && (0..a.len()).any(|s| (0..a.len()).all(|i| { let (x, y) = (a[i], b[(i + s) % b.len()]); x.iter().zip(y).all(|(x, y)| (x - y).abs() <= 2) })); let miss = ours.iter().filter(|a| !theirs.iter().any(|b| near(a, b))).count(); if miss > 0 { bad.push(format!("{name}: {miss} of {} faces or their UVs differ", ours.len())); }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}
fn text(body: &str, set: &[(&str, PropValue)]) -> Curve { let mut c = Curve { name: "t".into(), kind: "FONT".into(), splines: vec![], materials: vec![], bevel_object: None, props: PropBag::new("types/TextCurve"), anim: Default::default(), custom: Default::default() }; c.props.set("body", body).unwrap(); for (k, v) in set { c.props.set(k, v.clone()).unwrap(); } c }
/// Numbers from Blender with the same Arial; elsewhere the test only checks that text is solid.
#[test]
fn text_matches_blender() {
    let arial = std::fs::read("C:/Windows/Fonts/arial.ttf").ok(); let f = PropValue::Float; let s = |x: &str| PropValue::Str(x.into());
    #[allow(clippy::type_complexity)] let cases: Vec<(&str, Vec<(&str, PropValue)>, [usize; 2], [f32; 6], f64)> = vec![
        ("H", vec![], [12, 10], [0.0587, 0.4703, 0.0, 0.5247, 0.0, 0.0], 0.08975), ("Hi", vec![("size", f(2.0)), ("align_x", s("CENTER"))], [20, 14], [-0.5748, 0.5927, 0.0, 1.0494, 0.0, 0.0], 0.47605), ("A\nB", vec![], [332, 334], [-0.0011, 0.49, -1.0, 0.5247, 0.0, 0.0], 0.19299),
        ("o", vec![("extrude", f(0.1))], [816, 612], [0.0243, 0.3805, -0.0086, 0.3887, -0.1, 0.1], 0.53154), ("o", vec![("extrude", f(0.1)), ("bevel_depth", f(0.01)), ("bevel_resolution", PropValue::Int(1))], [1632, 1428], [0.0143, 0.3905, -0.0186, 0.3987, -0.11, 0.11], 0.59385),
        ("AV", vec![("space_character", f(1.5))], [66, 64], [-0.0011, 1.2221, 0.0, 0.5247, 0.0, 0.0], 0.15078), ("A B", vec![("space_word", f(2.0))], [332, 334], [-0.0011, 1.3461, 0.0, 0.5247, 0.0, 0.0], 0.19299), ("H", vec![("align_y", s("CENTER"))], [12, 10], [0.0587, 0.4703, -0.2541, 0.2706, 0.0, 0.0], 0.08975), ("H", vec![("align_y", s("TOP"))], [12, 10], [0.0587, 0.4703, -0.6636, -0.1389, 0.0, 0.0], 0.08975), ("H", vec![("align_y", s("BOTTOM"))], [12, 10], [0.0587, 0.4703, 0.1553, 0.68, 0.0, 0.0], 0.08975),
        ("H\nH", vec![("align_y", s("CENTER")), ("space_line", f(1.5))], [24, 20], [0.0587, 0.4703, -1.0041, 1.0206, 0.0, 0.0], 0.1795), ("HH", vec![("align_x", s("RIGHT"))], [24, 20], [-1.0, -0.0591, 0.0, 0.5247, 0.0, 0.0], 0.1795), ("H", vec![("shear", f(0.2))], [12, 10], [0.0587, 0.5752, 0.0, 0.5247, 0.0, 0.0], 0.08975), ("H", vec![("offset", f(0.02))], [12, 10], [0.0387, 0.4903, -0.02, 0.5447, 0.0, 0.0], 0.14731), ("o", vec![("resolution_u", PropValue::Int(2))], [34, 34], [0.0243, 0.3805, -0.0086, 0.3887, 0.0, 0.0], 0.06108)];
    if let Some(font) = &arial { let mut bad = vec![]; for (b, set, n, bb, area) in cases { let m = curve::text_to_mesh(&text(b, &set), Some(font)).unwrap(); let (lo, hi) = m.bounds().unwrap(); let got = [lo.x, hi.x, lo.y, hi.y, lo.z, hi.z]; let a: f64 = (0..m.faces_len()).map(|f| m.face_area(f)).sum(); if [m.verts_len(), m.faces_len()] != n || got.iter().zip(bb).any(|(a, b)| (a - b).abs() > 2e-4) || (a - area).abs() > area * 1e-3 { bad.push(format!("{b:?} {set:?}: {} {} {got:?} {a}; want {n:?} {bb:?} {area}", m.verts_len(), m.faces_len())); } } assert!(bad.is_empty(), "{}", bad.join("\n")); }
    let mut m = curve::text_to_mesh(&text("Boo 8%", &[("extrude", f(0.1)), ("bevel_depth", f(0.005))]), None).unwrap(); xen_mesh::ops::remove_doubles(&mut m, None, 1e-6).unwrap(); let r = xen_mesh::check::lint(&m); assert!(r.closed && r.volume > 0.0 && r.inconsistent_edges == 0 && r.inverted_shells == 0, "{:?}", r.problems); let _ = edit::NONE;
}

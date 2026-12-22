//! Curves and primitives against meshes Blender 5.2.1 made (fixtures/make_curves.py).
#![allow(clippy::possible_missing_else, clippy::suspicious_else_formatting, clippy::needless_range_loop)]
use serde_json::Value;
use xen_core::*;
use xen_mesh::{curve, prim::*};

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
        let taper = (!c["taper"].is_null()).then(|| curve_of(&c["taper"])); let m = match curve::curve_to_mesh_with(&curve_of(&c["curve"]), &curve::Refs { bevel: bevel.as_ref(), taper: taper.as_ref(), ..Default::default() }) { Ok(m) => m, Err(e) => { bad.push(format!("{name}: {e}")); continue; } }; if let Err(e) = m.validate() { bad.push(format!("{name}: {e}")); }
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
const TINY: &[u8] = include_bytes!("fixtures/tiny.ttf");
/// Layout, boxes, alignment and text on curves, all in the test's own font (fixtures/make_text.py).
#[test]
fn text_matches_blender() {
    let d: Value = serde_json::from_str(include_str!("fixtures/text.json")).unwrap(); let cases = d.as_array().unwrap(); assert!(cases.len() > 500); let mut bad = vec![];
    for (i, c) in cases.iter().enumerate() {
        let mut t = text(c["body"].as_str().unwrap(), &[]); for (k, v) in c["set"].as_object().unwrap() { t.props.set(k, PropValue::from_json(v)).unwrap(); } let boxes: Vec<f64> = c["boxes"].as_array().unwrap().iter().map(|x| x.as_f64().unwrap()).collect(); if !boxes.is_empty() { t.props.set_raw("text_boxes", PropValue::Floats(boxes)); }
        let follow = c["follow"].as_object().map(|f| Curve { splines: vec![Spline { kind: f["kind"].as_str().unwrap().into(), cyclic: f["cyclic"].as_bool().unwrap(), resolution: 4, points: f["pts"].as_array().unwrap().iter().map(|p| SplinePoint { co: v3(p), handle_left_type: "AUTO".into(), handle_right_type: "AUTO".into(), ..Default::default() }).collect(), ..Default::default() }], ..Default::default() });
        let name = format!("{i} {} {} {} {}", c["body"], c["set"], c["boxes"], c["follow"]); let m = match curve::text_to_mesh_with(&t, &curve::Refs { font: Some(TINY), follow: follow.as_ref(), ..Default::default() }) { Ok(m) => m, Err(e) => { bad.push(format!("{name}: {e}")); continue; } }; m.validate().unwrap();
        let want: Vec<Vec3> = c["v"].as_array().unwrap().iter().map(v3).collect(); let area: f64 = (0..m.faces_len()).map(|f| m.face_area(f)).sum(); let wa = c["area"].as_f64().unwrap();
        if m.verts_len() != want.len() || m.faces_len() as u64 != c["f"].as_u64().unwrap() { bad.push(format!("{name}: {} points {} faces, not {} {}", m.verts_len(), m.faces_len(), want.len(), c["f"])); } else if let Some(e) = same_points(&m.positions, &want, 2e-4) { bad.push(format!("{name}: off by {e}")); } else if (area - wa).abs() > wa * 1e-3 + 1e-6 { bad.push(format!("{name}: area {area} not {wa}")); }
    }
    assert!(bad.is_empty(), "{} of {}\n{}", bad.len(), cases.len(), bad.join("\n"));
}
#[test]
fn what_text_cannot_do_is_said() {
    let go = |c: &Curve| curve::text_to_mesh(c, Some(TINY)); let no = |set: &[(&str, PropValue)], raw: &[(&str, PropValue)]| { let mut c = text("I", set); for (k, v) in raw { c.props.set_raw(k, v.clone()); } go(&c).unwrap_err().to_string() }; let s = |x: &str| PropValue::Str(x.into());
    assert!(no(&[], &[("body_format", PropValue::Floats(vec![1.0]))]).contains("body_format")); assert!(no(&[("overflow", s("SCALE"))], &[]).contains("SCALE")); assert!(no(&[], &[("follow_curve", s("path"))]).contains("follow_curve")); assert!(no(&[], &[("taper_object", s("t"))]).contains("taper_object")); assert!(no(&[], &[("text_boxes", PropValue::Floats(vec![1.0]))]).contains("text_boxes")); assert!(go(&text("Z", &[])).unwrap_err().to_string().contains("U+005A"));
    let mut c = Curve { splines: vec![Spline { points: vec![SplinePoint::default(), SplinePoint { co: Vec3::X, ..Default::default() }], ..Default::default() }], ..Default::default() }; c.props.set_raw("dimensions", "3D"); c.props.set_raw("bevel_depth", PropValue::Float(0.1)); c.props.set_raw("twist_mode", "TANGENT"); assert!(curve::curve_to_mesh(&c, None).unwrap_err().to_string().contains("TANGENT"));
}
#[test]
fn text_is_solid() {
    let f = PropValue::Float; let mut m = curve::text_to_mesh(&text("AoH iV", &[("extrude", f(0.1)), ("bevel_depth", f(0.005))]), Some(TINY)).unwrap(); xen_mesh::ops::remove_doubles(&mut m, None, 1e-6).unwrap(); let r = xen_mesh::check::lint(&m); assert!(r.closed && r.volume > 0.0 && r.inconsistent_edges == 0 && r.inverted_shells == 0, "{:?}", r.problems);
}

//! Every operation against Blender 5.2.1's own result (tests/fixtures/make_ops.py made ops.json).
#![allow(clippy::possible_missing_else, clippy::suspicious_else_formatting, clippy::needless_range_loop)]
use serde_json::Value;
use xen_core::*;
use xen_mesh::ops::*;

fn f(v: &Value) -> f64 { v.as_f64().unwrap_or(0.0) }
fn list(v: &Value) -> Vec<u32> { v.as_array().map(|a| a.iter().map(|x| x.as_u64().unwrap() as u32).collect()).unwrap_or_default() }
fn floats(v: &Value) -> Vec<f32> { v.as_array().unwrap().iter().map(|x| f(x) as f32).collect() }
fn vec3(v: &Value) -> Vec3 { Vec3::from_slice(&floats(v)) }
fn mesh(v: &Value) -> Mesh {
    let p = floats(&v["v"]).chunks(3).map(Vec3::from_slice).collect(); let c = list(&v["c"]); let mut at = 0; let e: Vec<[u32; 2]> = list(&v["e"]).chunks(2).map(|e| [e[0], e[1]]).collect();
    let faces: Vec<Vec<u32>> = list(&v["n"]).into_iter().map(|n| { let r = c[at..at + n as usize].to_vec(); at += n as usize; r }).collect();
    let mut m = Mesh::from_polygons("t", p, &e, faces).unwrap(); m.set_uv("UVMap", floats(&v["uv"]).chunks(2).map(Vec2::from_slice).collect()).unwrap();
    m.set_attr("material_index", Domain::Face, AttrData::Int(list(&v["m"]).into_iter().map(|x| x as i32).collect())).unwrap(); m.materials = vec![None, None]; m
}
fn run(c: &Value) -> Result<Mesh> {
    let mut m = mesh(&c["mesh"]); let m = &mut m; let a = &c["args"]; let s = |k: &str| list(&c["sel"][k]); let (v, e, fc) = (s("verts"), s("edges"), s("faces")); let num = |k: &str| f(&a[k]) as f32; let on = |k: &str| a[k].as_bool().unwrap_or(false); let text = |k: &str, d: &str| a[k].as_str().unwrap_or(d).to_string();
    let lift = |m: &mut Mesh, v: &[u32], d: Vec3| for &v in v { m.positions[v as usize] += d; };
    match c["op"].as_str().unwrap() {
        "remove_doubles" => { remove_doubles(m, Some(&v), num("dist"))?; }
        "recalc_face_normals" => recalc_face_normals(m, Some(&fc))?,
        "dissolve_limit" => dissolve_limit(m, num("angle_limit"), Delimit::from_flags(a["delimit"].as_array().into_iter().flatten().map(|x| x.as_str().unwrap()))?, Some(&v), Some(&e))?,
        "dissolve_degenerate" => dissolve_degenerate(m, Some(&e), num("dist"))?,
        "dissolve_verts" => dissolve_verts(m, &v)?, "dissolve_edges" => dissolve_edges(m, &e, on("use_verts"))?, "dissolve_faces" => dissolve_faces(m, &fc, on("use_verts"))?,
        "triangulate" => triangulate(m, Some(&fc), text("quad_method", "BEAUTY").parse()?, text("ngon_method", "BEAUTY").parse()?)?,
        "join_triangles" => join_triangles(m, Some(&fc), &JoinOptions { angle_face: num("angle_face_threshold"), angle_shape: num("angle_shape_threshold"), ..Default::default() })?,
        "delete" => delete(m, &Geom { verts: v, edges: e, faces: fc }, text("context", "").parse()?)?,
        "bisect_plane" => { bisect_plane(m, vec3(&a["plane_co"]), vec3(&a["plane_no"]), on("clear_inner"), on("clear_outer"), num("dist"))?; }
        "split_edges" => split_edges(m, &e)?,
        "extrude_face_region" => { let g = extrude_face_region(m, &fc, &Default::default())?; lift(m, &g.verts, Vec3::new(0.1, 0.2, 0.5)); }
        "extrude_discrete_faces" => for f in extrude_discrete_faces(m, &fc)? { let n = m.face_normal(f as usize); let v = m.face_verts(f as usize).to_vec(); lift(m, &v, n * 0.1); },
        "extrude_edge_only" => { let g = extrude_edge_only(m, &e)?; lift(m, &g.verts, Vec3::Z); }
        k @ ("inset_region" | "inset_individual") => { let o = InsetOptions { thickness: num("thickness"), depth: num("depth"), even_offset: on("use_even_offset"), interpolate: on("use_interpolate"), relative_offset: false, boundary: on("use_boundary"), outset: on("use_outset") }; if k == "inset_region" { inset_region(m, &fc, &o)?; } else { inset_individual(m, &fc, &o)?; } }
        "bridge_loops" => { bridge_loops(m, &e, &Default::default())?; } "holes_fill" => { fill_holes_edges(m, &e, num("sides") as u32)?; } "edgeloop_fill" => { edge_loop_fill(m, &e)?; }
        "subdivide_edges" => { subdivide_edges(m, &e, &SubdivideOptions { cuts: num("cuts") as u32, grid_fill: on("use_grid_fill"), ..Default::default() })?; }
        "poke" => { poke(m, &fc, num("offset"), text("center_mode", "").parse()?, false)?; } "connect_verts" => { connect_verts(m, &v)?; }
        "symmetrize" => symmetrize(m, &text("direction", ""), num("dist"))?, "duplicate" => { duplicate(m, &Geom::faces(fc))?; } "split" => { split(m, &Geom::faces(fc))?; }
        o => panic!("no test for {o}"),
    }
    m.validate()?; Ok(std::mem::take(m))
}
/// Blender's calc_volume, which starts at corner 1: quads split from there, larger faces are cut as if it came first.
fn solid(m: &Mesh) -> f64 {
    let v = |a: u32, b: u32, c: u32| { let [a, b, c] = [a, b, c].map(|v| m.positions[v as usize].as_dvec3()); a.dot(b.cross(c)) };
    m.iter_faces().map(|f| match *f { [a, b, c, d] => v(b, c, d) + v(b, d, a), _ => { let f: Vec<u32> = f[1..].iter().chain(&f[..1]).copied().collect(); let p: Vec<Vec3> = f.iter().map(|&v| m.positions[v as usize]).collect(); xen_mesh::poly::triangulate_face(&p, false).iter().map(|t| v(f[t[0] as usize], f[t[1] as usize], f[t[2] as usize])).sum() } }).sum::<f64>() / 6.0
}
fn check(ops: &[&str]) {
    let all: Vec<Value> = serde_json::from_str(include_str!("fixtures/ops.json")).unwrap(); let (mut bad, mut n) = (vec![], 0);
    for c in all.iter().filter(|c| ops.contains(&c["op"].as_str().unwrap())) {
        n += 1; let name = c["name"].as_str().unwrap(); let w = &c["want"]; let free = c["free"].as_bool().unwrap(); let m = match run(c) { Ok(m) => m, Err(e) => { bad.push(format!("{name}: {e}")); continue; } };
        let uses = m.edge_corners(); let mut area = [0.0; 2]; let mut nor = DVec3::ZERO; let mut uva = 0.0; let uv = m.uv("UVMap").unwrap();
        for f in 0..m.faces_len() { area[m.material_index(f)] += m.face_area(f); nor += newell(m.face_verts(f).iter().map(|&v| m.positions[v as usize])) * 0.5; let u: Vec<DVec2> = m.face(f).map(|c| uv[c].as_dvec2()).collect(); uva += xen_mesh::poly::signed_area(&u); }
        let count = |k: &str| w[k].as_u64().unwrap() as usize; let got = (m.verts_len(), m.edges_len(), m.faces_len(), uses.iter().filter(|x| x.1 == 1).count(), uses.iter().filter(|x| x.1 == 0).count()); let want = (count("verts"), count("edges"), count("faces"), count("open"), count("wire"));
        if free { let r = got.2 as f64 / want.2.max(1) as f64; if !(0.85..=1.15).contains(&r) { bad.push(format!("{name}: {got:?} faces far from {want:?}")); } } else if got != want { bad.push(format!("{name}: verts edges faces open wire {got:?}, Blender {want:?}")); }
        let tol = if free { 0.02 } else { 1e-4 } * (area[0] + area[1]).max(1e-12); let mut near = |what: &str, a: f64, b: f64, t: f64| if (a - b).abs() > t { bad.push(format!("{name}: {what} {a:.6}, Blender {b:.6}")); };
        // Which of two unlike faces gives its material and UVs to a merged one is arbitrary in Blender; volume means something for closed meshes only.
        let (wa, merged) = ([f(&w["area"][0]), f(&w["area"][1])], c["op"] == "dissolve_limit" && c["args"]["delimit"].is_null());
        if merged { near("area", area[0] + area[1], wa[0] + wa[1], tol); } else { near("area 0", area[0], wa[0], tol); near("area 1", area[1], wa[1], tol); }
        if got.3 == 0 { near("volume", solid(&m), f(&w["volume"]), tol); } if !free && !merged { near("uv area", uva, f(&w["uv_area"]), 2e-6 + 1e-3 * uva.abs()); }
        for k in 0..3 { near("normal sum", nor[k], f(&w["normal"][k]), tol); }
    }
    assert!(n > 0); assert!(bad.is_empty(), "{} problems in {n} cases:\n{}", bad.len(), bad.join("\n"));
}
#[test] fn welding() { check(&["remove_doubles"]); }
#[test] fn degenerate() { check(&["dissolve_degenerate"]); }
#[test] fn limited_dissolve() { check(&["dissolve_limit"]); }
#[test] fn dissolving() { check(&["dissolve_verts", "dissolve_edges", "dissolve_faces"]); }
#[test] fn orientation() { check(&["recalc_face_normals"]); }
#[test] fn triangles() { check(&["triangulate", "join_triangles"]); }
#[test] fn deleting() { check(&["delete"]); }
#[test] fn cutting() { check(&["bisect_plane"]); }
#[test] fn tearing() { check(&["split_edges", "duplicate", "split"]); }
#[test] fn extruding() { check(&["extrude_face_region", "extrude_discrete_faces", "extrude_edge_only"]); }
#[test] fn insetting() { check(&["inset_region", "inset_individual"]); }
#[test] fn bridging() { check(&["bridge_loops", "holes_fill", "edgeloop_fill"]); }
#[test] fn subdividing() { check(&["subdivide_edges", "poke", "connect_verts"]); }
#[test] fn mirroring() { check(&["symmetrize"]); }

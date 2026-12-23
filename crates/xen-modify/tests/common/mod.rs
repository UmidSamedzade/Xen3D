//! Reads the Blender fixtures and measures how far a result is from them.
#![allow(dead_code)]
use serde_json::Value as J;
use std::{path::PathBuf, sync::Arc};
use xen_core::*;
use xen_modify::ModCtx;

pub struct Case { pub name: String, pub modifier: Modifier, pub input: Mesh, pub expect: Mesh, pub expect_normals: Option<Vec<Vec3>>, pub ctx: Ctx, pub json: J }
pub struct Ctx { pub doc: Document, pub meshes: Vec<(Arc<Mesh>, Mat4)>, pub own: Mat4 }
impl ModCtx for Ctx {
    fn object_mesh(&self, id: Id<Object>) -> Result<(Arc<Mesh>, Mat4)> { let (m, w) = &self.meshes[id.index as usize]; Ok((m.clone(), self.own.inverse() * *w)) }
    fn render(&self) -> bool { false }
    fn object_matrix(&self, id: Id<Object>) -> Mat4 { self.meshes[id.index as usize].1 }
    fn document(&self) -> Option<&Document> { Some(&self.doc) }
    fn own_matrix(&self) -> Mat4 { self.own }
}

fn fl(j: &J) -> Vec<f32> { j.as_array().map(|a| a.iter().map(|x| x.as_f64().unwrap() as f32).collect()).unwrap_or_default() }
fn v3(j: &J) -> Vec<Vec3> { fl(j).chunks_exact(3).map(Vec3::from_slice).collect() }
pub fn matrix(j: &J) -> Mat4 { let v = fl(j); Mat4::from_cols_slice(&v).transpose() }

pub fn mesh(j: &J) -> (Mesh, Option<Vec<Vec3>>) {
    let e: Vec<u32> = j["e"].as_array().unwrap().iter().map(|x| x.as_u64().unwrap() as u32).collect(); let e: Vec<[u32; 2]> = e.chunks_exact(2).map(|c| [c[0], c[1]]).collect();
    let f: Vec<Vec<u32>> = j["f"].as_array().unwrap().iter().map(|f| f.as_array().unwrap().iter().map(|x| x.as_u64().unwrap() as u32).collect()).collect();
    let mut m = Mesh::from_polygons("case", v3(&j["v"]), &e, &f).unwrap();
    let mut n_mat = 1;
    for (n, a) in j["attrs"].as_object().unwrap() {
        let d = match a[0].as_str().unwrap() { "POINT" => Domain::Point, "EDGE" => Domain::Edge, "FACE" => Domain::Face, _ => Domain::Corner };
        let x = fl(&a[2]);
        let data = match a[1].as_str().unwrap() { "BOOLEAN" => AttrData::Bool(x.iter().map(|x| *x != 0.0).collect()), "INT" => AttrData::Int(x.iter().map(|x| *x as i32).collect()), "FLOAT" => AttrData::Float(x), "FLOAT2" => AttrData::Float2(x.chunks_exact(2).map(Vec2::from_slice).collect()), "FLOAT_VECTOR" => AttrData::Float3(x.chunks_exact(3).map(Vec3::from_slice).collect()), _ => AttrData::Color(x.chunks_exact(4).map(|c| [c[0], c[1], c[2], c[3]]).collect()) };
        if n == "material_index" && let AttrData::Int(v) = &data { n_mat = v.iter().copied().max().unwrap_or(0).max(0) as usize + 1; }
        m.set_attr(n, d, data).unwrap();
    }
    m.materials = vec![None; n_mat];
    m.uv_maps = j["uv"].as_array().unwrap().iter().map(|x| x.as_str().unwrap().into()).collect();
    if let Some(g) = j["groups"].as_array() {
        m.vertex_groups = g.iter().map(|x| x.as_str().unwrap().into()).collect(); m.weights = vec![Default::default(); m.verts_len()];
        for w in j["weights"].as_array().unwrap() { m.weights[w[0].as_u64().unwrap() as usize].push((w[1].as_u64().unwrap() as u16, w[2].as_f64().unwrap() as f32)); }
    }
    let n = j.get("cn").map(v3); if j["custom"].as_bool() == Some(true) && let Some(n) = &n { m.set_attr("custom_normal", Domain::Corner, AttrData::Float3(n.clone())).unwrap(); }
    (m, n)
}

pub fn dir() -> PathBuf { PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures") }
pub fn load(path: &std::path::Path) -> Case {
    let j: J = serde_json::from_slice(&std::fs::read(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))).unwrap();
    let mut doc = Document::new(); let mut meshes = vec![]; let mut ids = vec![];
    for (i, o) in j["others"].as_array().unwrap().iter().enumerate() {
        let (mut m, n) = mesh(o); if let Some(n) = n && !m.attributes.contains_key("custom_normal") && !n.is_empty() { m.set_attr("custom_normal", Domain::Corner, AttrData::Float3(n)).unwrap(); }
        let data = if let Some(s) = o["splines"].as_array() {
            ObjectData::Curve(doc.curves.insert(Curve { name: "c".into(), kind: "CURVE".into(), materials: vec![], bevel_object: None, props: PropBag::new("types/Curve"), anim: Default::default(), custom: Default::default(), splines: s.iter().map(|s| Spline {
                kind: s["kind"].as_str().unwrap().into(), cyclic: s["cyclic"].as_bool().unwrap(), order: s["order"].as_u64().unwrap() as u32, use_endpoint: s["endpoint"].as_bool().unwrap(), use_bezier: false, resolution: s["resolution"].as_u64().unwrap() as u32, smooth: true, material_index: 0,
                points: s["points"].as_array().unwrap().iter().map(|p| { let p = fl(p); SplinePoint { co: Vec3::from_slice(&p), handle_left: Vec3::from_slice(&p[3..]), handle_right: Vec3::from_slice(&p[6..]), handle_left_type: "FREE".into(), handle_right_type: "FREE".into(), w: p[9], radius: p[10], tilt: p[11], flags: 0 } }).collect(), across: None }).collect() }))
        } else if let Some(c) = o["camera"].as_object() {
            let mut props = PropBag::new("types/Camera"); for (k, v) in c { props.set(k, PropValue::from_json(v)).unwrap(); } ObjectData::Camera(doc.cameras.insert(Camera { name: "c".into(), props, dof: PropBag::new("types/CameraDOFSettings"), anim: Default::default(), custom: Default::default() }))
        } else { ObjectData::Empty };
        ids.push(doc.add_object(&format!("other{i}"), data)); meshes.push((Arc::new(m), matrix(&o["matrix"])));
    }
    let kind = j["kind"].as_str().unwrap(); let mut md = Modifier::new("m", kind).unwrap();
    for (k, v) in j["props"].as_object().unwrap() {
        if let Some(i) = v.as_str().and_then(|s| s.strip_prefix('@')) { md.props.set_raw(k, DataRef::Object(ids[i.parse::<usize>().unwrap()])); continue; }
        md.props.set(k, PropValue::from_json(v)).unwrap();
    }
    for (k, n) in [("v", xen_modify::BIND_REST), ("t", xen_modify::BIND_TARGET)] { if let Some(v) = j["rest"][k].as_array() { md.props.set_raw(n, PropValue::Floats(v.iter().map(|x| x.as_f64().unwrap()).collect())); if k == "v" && kind == "CORRECTIVE_SMOOTH" { md.props.set("rest_source", "BIND").unwrap(); } } }
    if kind == "UV_PROJECT" { for (i, id) in ids.iter().enumerate() { md.props.set_raw(&if i == 0 { "projectors".into() } else { format!("projectors_{i}") }, DataRef::Object(*id)); } }
    let (mut input, _) = mesh(&j["input"]); let (expect, expect_normals) = mesh(&j["out"]); let slots = input.materials.len().max(expect.materials.len()); input.materials.resize(slots, None);
    Case { name: j["name"].as_str().unwrap().into(), modifier: md, ctx: Ctx { doc, meshes, own: matrix(&j["input"]["matrix"]) }, input, expect, expect_normals, json: j }
}

/// How a result compares with Blender's; pairs are (ours, Blender's).
#[derive(Debug, Clone, Default)]
pub struct Diff { pub counts: [[usize; 3]; 2], pub open: [usize; 2], pub nonman: [usize; 2], pub volume: [f64; 2], pub area: [f64; 2], pub ordered: f32, pub nearest: f32, pub surface: f32, pub normal_deg: f32, pub uv: f32, /// Attributes and weights whose totals differ.
    pub data: String, /// Same edges in the same order, whichever way round each is stored.
    pub edges: bool }
pub fn open_edges(m: &Mesh) -> (usize, usize) { let e = m.edge_corners(); (e.iter().filter(|x| x.1 == 1).count(), e.iter().filter(|x| x.1 > 2).count()) }

/// Largest distance from a point of `from` to the nearest of `to`.
pub fn nearest_max(from: &[Vec3], to: &[Vec3]) -> f32 {
    if from.is_empty() || to.is_empty() { return if from.len() == to.len() { 0.0 } else { f32::INFINITY }; }
    let mut idx: Vec<u32> = (0..to.len() as u32).collect(); idx.sort_by(|&a, &b| to[a as usize].x.total_cmp(&to[b as usize].x));
    from.iter().map(|p| {
        let s = idx.partition_point(|&i| to[i as usize].x < p.x); let mut best = f32::INFINITY;
        for &i in &idx[s..] { if to[i as usize].x - p.x > best { break; } best = best.min(to[i as usize].distance(*p)); }
        for &i in idx[..s].iter().rev() { if p.x - to[i as usize].x > best { break; } best = best.min(to[i as usize].distance(*p)); }
        best
    }).fold(0.0, f32::max)
}
pub fn point_tri(p: Vec3, a: Vec3, b: Vec3, c: Vec3) -> f32 {
    let n = (b - a).cross(c - a); let inside = n.length_squared() > 1e-20 && [(a, b), (b, c), (c, a)].iter().all(|(u, v)| (*v - *u).cross(p - *u).dot(n) >= 0.0);
    if inside { return (p - a).dot(n.normalize()).abs(); }
    [(a, b), (b, c), (c, a)].iter().map(|(u, v)| { let d = *v - *u; let t = ((p - *u).dot(d) / d.length_squared().max(1e-20)).clamp(0.0, 1.0); p.distance(*u + d * t) }).fold(f32::INFINITY, f32::min)
}
pub fn tris(m: &Mesh) -> Vec<[Vec3; 3]> { m.loop_tris().iter().map(|t| t.corners.map(|c| m.positions[m.corner_vert[c as usize] as usize])).collect() }
/// Largest distance of `a`'s vertices and triangle middles from `b`'s surface, and where.
pub fn surface_gap(a: &Mesh, b: &Mesh) -> (f32, Vec3) {
    let mut t = tris(b); if t.is_empty() { return if a.faces_len() == 0 { (0.0, Vec3::ZERO) } else { (f32::INFINITY, Vec3::ZERO) }; }
    let lo = |t: &[Vec3; 3]| t[0].x.min(t[1].x).min(t[2].x); t.sort_by(|x, y| lo(x).total_cmp(&lo(y)));
    let widest = t.iter().map(|x| x[0].x.max(x[1].x).max(x[2].x) - lo(x)).fold(0.0, f32::max);
    let mut pts: Vec<Vec3> = if a.faces_len() > 0 { a.corner_vert.iter().map(|&v| a.positions[v as usize]).collect() } else { a.positions.clone() }; pts.extend(tris(a).iter().map(|t| (t[0] + t[1] + t[2]) / 3.0));
    pts.iter().map(|&p| {
        let mut best = f32::INFINITY; let s = t.partition_point(|x| lo(x) < p.x);
        for x in &t[s..] { if lo(x) - p.x > best { break; } best = best.min(point_tri(p, x[0], x[1], x[2])); }
        for x in t[..s].iter().rev() { if p.x - lo(x) > best + widest { break; } best = best.min(point_tri(p, x[0], x[1], x[2])); }
        (best, p)
    }).fold((0.0, Vec3::ZERO), |a, b| if b.0 > a.0 { b } else { a })
}
/// For each corner of `a` the corner of `b` at the same place in the same face, by position and face middle; None where nothing is near.
pub fn matching(a: &Mesh, b: &Mesh) -> Vec<Option<u32>> {
    let list = |m: &Mesh| -> Vec<(Vec3, Vec3)> { (0..m.faces_len()).flat_map(|f| { let r = m.face(f); let k = r.clone().map(|c| m.positions[m.corner_vert[c] as usize]).sum::<Vec3>() / r.len() as f32; r.map(|c| (m.positions[m.corner_vert[c] as usize], k)).collect::<Vec<_>>() }).collect() };
    let (x, y) = (list(a), list(b)); let mut o: Vec<u32> = (0..y.len() as u32).collect(); o.sort_by(|&i, &j| y[i as usize].0.x.total_cmp(&y[j as usize].0.x)); let tol = 2e-2 * a.bounds().map_or(1.0, |b| (b.1 - b.0).length());
    x.iter().map(|p| {
        let s = o.partition_point(|&i| y[i as usize].0.x < p.0.x); let mut best = (tol, None); let mut look = |i: u32| { let q = &y[i as usize]; let d = q.0.distance(p.0) + q.1.distance(p.1); if d < best.0 { best = (d, Some(i)); } best.0 };
        for &i in &o[s..] { if look(i) < y[i as usize].0.x - p.0.x { break; } } for &i in o[..s].iter().rev() { if look(i) < p.0.x - y[i as usize].0.x { break; } } best.1
    }).collect()
}
/// Names of attributes that are missing, extra, or whose sums differ by more than half a percent.
fn data_notes(r: &Mesh, e: &Mesh) -> String {
    let sum = |d: &AttrData| -> f64 { match d { AttrData::Bool(v) => v.iter().filter(|x| **x).count() as f64, AttrData::Int(v) => v.iter().map(|x| *x as f64).sum(), AttrData::Float(v) => v.iter().map(|x| *x as f64).sum(), AttrData::Float2(v) => v.iter().map(|x| (x.x + x.y * 1.3) as f64).sum(), AttrData::Float3(v) => v.iter().map(|x| (x.x + x.y * 1.3 + x.z * 1.7) as f64).sum(), _ => 0.0 } };
    let mut o = vec![]; let names: std::collections::BTreeSet<&String> = r.attributes.keys().chain(e.attributes.keys()).filter(|k| *k != "custom_normal").collect();
    for n in names { let (a, b) = (r.attr(n).map(|x| sum(&x.data)), e.attr(n).map(|x| sum(&x.data))); let (x, y) = (a.unwrap_or(0.0), b.unwrap_or(0.0)); if (x - y).abs() > 5e-3 * y.abs().max(1.0) { o.push(format!("{n} {x:.2}/{y:.2}")); } }
    let w = |m: &Mesh| m.weights.iter().flatten().map(|x| x.1 as f64).sum::<f64>(); if (w(r) - w(e)).abs() > 5e-3 * w(e).max(1.0) { o.push(format!("weights {:.3}/{:.3}", w(r), w(e))); } o.join(" ")
}
pub fn diff(c: &Case, r: &Mesh) -> Diff {
    let e = &c.expect; let cnt = |m: &Mesh| [m.verts_len(), m.edges_len(), m.faces_len()]; let (oa, na) = open_edges(r); let (ob, nb) = open_edges(e);
    let same = r.verts_len() == e.verts_len(); let same_faces = r.corner_vert == e.corner_vert && r.face_offsets == e.face_offsets;
    let pairs: Vec<(usize, usize)> = if c.expect_normals.is_none() && r.active_uv_map().is_none() { vec![] } else if same_faces { (0..r.corners_len()).map(|i| (i, i)).collect() } else { matching(r, e).iter().enumerate().filter_map(|(i, j)| j.map(|j| (i, j as usize))).collect() };
    let few = pairs.len() * 10 < r.corners_len() * 9;
    let normal_deg = match &c.expect_normals { Some(_) if few => f32::NAN, Some(n) => { let k = r.corner_normals(); pairs.iter().map(|&(i, j)| k[i].cross(n[j]).length().atan2(k[i].dot(n[j])).to_degrees()).fold(0.0, f32::max) } None => 0.0 };
    let uv = match (r.active_uv_map(), e.active_uv_map()) { (Some(_), Some(_)) if few => f32::NAN, (Some(a), Some(b)) => pairs.iter().map(|&(i, j)| a[i].distance(b[j])).fold(0.0, f32::max), (None, None) => 0.0, _ => f32::NAN };
    Diff { counts: [cnt(r), cnt(e)], open: [oa, ob], nonman: [na, nb], volume: [r.volume(), e.volume()], area: [r.area(), e.area()], ordered: if same { r.positions.iter().zip(&e.positions).map(|(a, b)| a.distance(*b)).fold(0.0, f32::max) } else { f32::INFINITY },
        nearest: nearest_max(&r.positions, &e.positions).max(nearest_max(&e.positions, &r.positions)), surface: surface_gap(r, e).0.max(surface_gap(e, r).0), normal_deg, uv, data: data_notes(r, e), edges: { let k = |e: &[u32; 2]| [e[0].min(e[1]), e[0].max(e[1])]; r.edges_len() == e.edges_len() && r.edges.iter().zip(&e.edges).all(|(a, b)| k(a) == k(b)) } }
}
pub fn names(dir: &std::path::Path, prefix: &str) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir).unwrap().map(|x| x.unwrap().path()).filter(|p| p.extension().is_some_and(|e| e == "json") && prefix.split(',').any(|q| p.file_stem().unwrap().to_str().unwrap().starts_with(q))).collect(); v.sort(); v
}

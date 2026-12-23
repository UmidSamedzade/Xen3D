//! Values read from the geometry: places, directions, sizes, neighbours, curves' lengths, stored attributes; and from the scene.
use crate::{field::*, geo::*, run::*, value::*};
use rayon::prelude::*;

use xen_core::{glam::Vec4, *};
use xen_mesh::edit::Csr;

/// The "id" attribute, else the element's number.
pub fn id() -> Fld { whole1(Ty::I, |e| Ok(match e.stored("id") { Some(c) => cast(&c, Ty::I), None => Col::I((0..e.n as i32).collect()) })) }
/// Values worked out on one domain of a mesh, seen from the one that asks.
pub fn on_mesh(ty: Ty, dom: Dom, f: impl Fn(&MeshV) -> Col + Send + Sync + 'static) -> Fld { whole1(ty, move |e| Ok(match e.mesh() { Some(m) => e.adapt(&f(m), dom, e.dom), None => Col::zeros(ty, 1) })) }
/// Where a copy stands; nothing on anything else.
fn placed() -> Fld { whole1(Ty::M, |e| Ok(match e.part { Part::Inst(..) => e.full(&attr("instance_transform", Ty::M))?, _ => Col::M(vec![Mat4::ZERO]) })) }
/// Frames a second.
pub fn rate(host: &dyn Host) -> f32 { host.doc().scene.settings.get("RenderSettings").map_or(24.0, |s| s.f32("fps") / s.f32("fps_base").max(1e-6)) }
/// What only means something on its own domain: nothing elsewhere.
pub fn at_home(ty: Ty, dom: Dom, f: impl Fn(&MeshV) -> Col + Send + Sync + 'static) -> Fld { whole1(ty, move |e| Ok(match e.mesh() { Some(m) if e.dom == dom => f(m), _ => Col::zeros(ty, 1) })) }
/// Smooth unless marked sharp, also where there is nothing to mark.
fn smooth(ty: Ty, dom: Dom, f: impl Fn(&MeshV) -> Col + Send + Sync + 'static) -> Fld { whole1(ty, move |e| Ok(match e.mesh() { Some(m) => e.adapt(&f(m), dom, e.dom), None => Col::B(vec![true]) })) }
pub fn on_curves(ty: Ty, dom: Dom, f: impl Fn(&Curves) -> Col + Send + Sync + 'static) -> Fld { whole1(ty, move |e| Ok(match e.curves() { Some(c) => e.adapt(&f(c), dom, e.dom), None => Col::zeros(ty, 1) })) }
fn par<T: Send>(n: usize, f: impl Fn(usize) -> T + Sync + Send) -> Vec<T> { (0..n).into_par_iter().with_min_len(1024).map(f).collect() }
pub fn row(c: &Csr, i: usize) -> &[u32] { &c.items[c.start[i] as usize..c.start[i + 1] as usize] }

/// Normals as this domain has them; `smooth`: with split corners where the mesh has sharp parts.
pub fn normal(smooth: bool) -> Fld {
    whole1(Ty::V, move |e| Ok(match e.part {
        Part::Mesh(m) => Col::V(match e.dom {
            Dom::Face => m.face_normals().to_vec(), Dom::Point => m.vert_normals().to_vec(), Dom::Corner => if smooth { m.corner_normals().to_vec() } else { m.m.corner_vert.iter().map(|v| m.vert_normals()[*v as usize]).collect() },
            Dom::Edge => { let v = m.vert_normals(); par(m.m.edges_len(), |i| { let e = m.m.edges[i]; (v[e[0] as usize] + v[e[1] as usize]).normalize_or_zero() }) } _ => vec![Vec3::ZERO; e.n],
        }),
        Part::Curves(c) => { let ev = crate::curves::Frames::new(c); let v = ev.point_normals(c); if e.dom == Dom::Point { Col::V(v) } else { c.adapt(&Col::V(v), Dom::Point, Dom::Curve) } } _ => Col::zeros(Ty::V, 1),
    }))
}
/// Handles of Bézier points, or their offsets from the point.
pub fn handle(left: bool, relative: bool) -> Fld { on_curves(Ty::V, Dom::Point, move |c| { let ty = c.types(); if !ty.contains(&2) { return Col::V(if relative { c.positions.iter().map(|p| -*p).collect() } else { vec![Vec3::ZERO; c.positions.len()] }); } let h = c.vecs(if left { "handle_left" } else { "handle_right" }, Domain::Point); let mut o = vec![Vec3::ZERO; h.len()]; for k in 0..c.len() { for p in c.span(k) { let at = if ty[k] == 2 { h[p] } else { c.positions[p] }; o[p] = if relative { at - c.positions[p] } else { at }; } } Col::V(o) }) }

/// Numbers of the connected parts, by the lowest vertex, and how many there are.
pub fn islands(m: &Mesh) -> (Vec<i32>, i32) {
    let mut up: Vec<u32> = (0..m.verts_len() as u32).collect(); fn root(u: &mut [u32], mut i: u32) -> u32 { while u[i as usize] != i { let g = u[u[i as usize] as usize]; u[i as usize] = g; i = g; } i }
    for e in &m.edges { let (a, b) = (root(&mut up, e[0]), root(&mut up, e[1])); if a != b { up[a.max(b) as usize] = a.min(b); } } let mut num = vec![-1i32; up.len()]; let mut n = 0; let mut o = Vec::with_capacity(up.len()); for i in 0..up.len() as u32 { let r = root(&mut up, i) as usize; if num[r] < 0 { num[r] = n; n += 1; } o.push(num[r]); } (o, n)
}
/// For each corner the edge angle needs: edges with exactly two faces give both corners.
fn edge_angles(m: &MeshV) -> (Vec<f32>, Vec<f32>) {
    let ec = m.edge_corners(); let nor = m.face_normals(); let cf = m.corner_face(); let r: Vec<(f32, f32)> = par(m.m.edges_len(), |i| { let c = row(ec, i); if c.len() != 2 { return (0.0, 0.0); } let (f, g) = (cf[c[0] as usize] as usize, cf[c[1] as usize] as usize); let (a, b) = (nor[f], nor[g]);
        let un = a.angle_between(b); let un = if un.is_finite() { un } else { 0.0 }; let (fc, gc) = (m.m.face_center(f), m.m.face_center(g)); let convex = a.dot(gc - fc) <= 0.0; (un, if convex { un } else { -un }) });
    (r.iter().map(|x| x.0).collect(), r.iter().map(|x| x.1).collect())
}
fn planar(m: &Mesh, f: usize, limit: f32) -> bool { let v = m.face_verts(f); if v.len() < 4 { return true; } let n = m.face_normal(f); let (mut lo, mut hi) = (f32::MAX, f32::MIN); for i in v { let d = n.dot(m.positions[*i as usize]); lo = lo.min(d); hi = hi.max(d); } hi - lo < limit * 0.5 }

pub fn run(n: &mut N, id: &str) -> Result<bool> {
    let host = n.r.host; let named = |n: &str, ty: Ty| attr(n, ty);
    let out: Fld = match id {
        "GeometryNodeInputPosition" => position(), "GeometryNodeInputIndex" => index(), "GeometryNodeInputID" => self::id(),
        "GeometryNodeInputNormal" => { let l = n.flag("legacy_corner_normals"); n.out("Normal", normal(!l))?; n.out("True Normal", whole1(Ty::V, |e| Ok(match e.part { Part::Mesh(m) => match e.dom { Dom::Face => Col::V(m.face_normals().to_vec()), Dom::Corner => Col::V(m.corner_face().iter().map(|f| m.face_normals()[*f as usize]).collect()), Dom::Point => Col::V(m.vert_normals().to_vec()), d => e.adapt(&Col::V(m.face_normals().to_vec()), Dom::Face, d) }, _ => return Ok((*e.get(&normal(true))?).clone()) })))?; return Ok(true); }
        "GeometryNodeInputRadius" => whole1(Ty::F, |e| Ok(match e.stored("radius") { Some(c) => cast(&c, Ty::F), None => Col::F(vec![match e.part { Part::Curves(_) | Part::Points(_) => 0.01, _ => 0.0 }]) })),
        "GeometryNodeInputNamedAttribute" => {
            let name = n.text("Name")?; let ty = ty_of(n.prop("data_type")).unwrap_or(Ty::F); n.out("Attribute", attr(&name, ty))?; n.out("Exists", whole1(Ty::B, move |e| Ok(Col::B(vec![e.stored_raw(&name).is_some()]))))?; return Ok(true);
        }
        "GeometryNodeInputMaterialIndex" => named("material_index", Ty::I), "GeometryNodeInputShadeSmooth" => smooth(Ty::B, Dom::Face, |m| match m.m.bools("sharp_face", Domain::Face) { Some(v) => Col::B(v.iter().map(|x| !x).collect()), None => Col::B(vec![true; m.m.faces_len()]) }),
        "GeometryNodeInputEdgeSmooth" => smooth(Ty::B, Dom::Edge, |m| match m.m.bools("sharp_edge", Domain::Edge) { Some(v) => Col::B(v.iter().map(|x| !x).collect()), None => Col::B(vec![true; m.m.edges_len()]) }),
        "GeometryNodeInputMeshFaceArea" => on_mesh(Ty::F, Dom::Face, |m| Col::F(par(m.m.faces_len(), |f| m.m.face_area(f) as f32))),
        "GeometryNodeInputMeshFaceIsPlanar" => { let t = n.fld("Threshold")?; whole1(Ty::B, move |e| { let Some(m) = e.mesh() else { return Ok(Col::B(vec![false])) }; let t = e.on(Dom::Face).floats(&t)?; Ok(e.adapt(&Col::B(par(m.m.faces_len(), |f| planar(m.m, f, t[f]))), Dom::Face, e.dom)) }) }
        "GeometryNodeInputMeshFaceNeighbors" => { n.out("Vertex Count", on_mesh(Ty::I, Dom::Face, |m| Col::I((0..m.m.faces_len()).map(|f| m.m.face(f).len() as i32).collect())))?; n.out("Face Count", on_mesh(Ty::I, Dom::Face, |m| { let ec = m.edge_corners(); Col::I(par(m.m.faces_len(), |f| m.m.face(f).map(|c| row(ec, m.m.corner_edge[c] as usize).len() as i32 - 1).sum())) }))?; return Ok(true); }
        "GeometryNodeInputMeshVertexNeighbors" => { n.out("Vertex Count", at_home(Ty::I, Dom::Point, |m| { let v = m.vert_edges(); Col::I((0..m.m.verts_len()).map(|i| row(v, i).len() as i32).collect()) }))?; n.out("Face Count", at_home(Ty::I, Dom::Point, |m| { let v = m.vert_corners(); Col::I((0..m.m.verts_len()).map(|i| row(v, i).len() as i32).collect()) }))?; return Ok(true); }
        "GeometryNodeInputMeshEdgeNeighbors" => on_mesh(Ty::I, Dom::Edge, |m| { let v = m.edge_corners(); Col::I((0..m.m.edges_len()).map(|i| row(v, i).len() as i32).collect()) }),
        "GeometryNodeInputMeshEdgeAngle" => { n.out("Unsigned Angle", on_mesh(Ty::F, Dom::Edge, |m| Col::F(edge_angles(m).0)))?; n.out("Signed Angle", on_mesh(Ty::F, Dom::Edge, |m| Col::F(edge_angles(m).1)))?; return Ok(true); }
        "GeometryNodeInputMeshEdgeVertices" => { for (i, k) in ["Vertex Index 1", "Vertex Index 2"].iter().enumerate() { n.out(k, at_home(Ty::I, Dom::Edge, move |m| Col::I(m.m.edges.iter().map(|e| e[i] as i32).collect())))?; } for (i, k) in ["Position 1", "Position 2"].iter().enumerate() { n.out(k, on_mesh(Ty::V, Dom::Edge, move |m| Col::V(m.m.edges.iter().map(|e| m.m.positions[e[i] as usize]).collect())))?; } return Ok(true); }
        "GeometryNodeInputMeshIsland" => { n.out("Island Index", on_mesh(Ty::I, Dom::Point, |m| Col::I(islands(m.m).0)))?; n.out("Island Count", whole1(Ty::I, |e| Ok(Col::I(vec![e.mesh().map_or(0, |m| islands(m.m).1)]))))?; return Ok(true); }
        "GeometryNodeInputTangent" => whole1(Ty::V, |e| Ok(match e.curves() { Some(c) => { let v = Col::V(crate::curves::Frames::new(c).point_tangents(c)); if e.dom == Dom::Point { v } else { c.adapt(&v, Dom::Point, Dom::Curve) } } None => Col::zeros(Ty::V, 1) })),
        "GeometryNodeInputCurveTilt" => named("tilt", Ty::F), "GeometryNodeInputSplineCyclic" => named("cyclic", Ty::B), "GeometryNodeInputSplineResolution" => attr("resolution", Ty::I),
        "GeometryNodeInputCurveHandlePositions" => { let rel = n.fld("Relative")?; for (k, left) in [("Left", true), ("Right", false)] { let (a, b) = (handle(left, true), handle(left, false)); n.out(k, map3(rel.clone(), a, b, |r: bool, a: Vec3, b: Vec3| if r { a } else { b }))?; } return Ok(true); }
        "GeometryNodeSplineLength" => { n.out("Length", on_curves(Ty::F, Dom::Curve, |c| { let l = crate::curves::Lengths::new(c); Col::F((0..c.len()).map(|i| l.total(i)).collect()) }))?; n.out("Point Count", on_curves(Ty::I, Dom::Curve, |c| Col::I((0..c.len()).map(|i| c.span(i).len() as i32).collect())))?; return Ok(true); }
        "GeometryNodeSplineParameter" => {
            // For whole curves: how far each starts along all of them laid end to end.
            let part = |factor: bool| whole1(Ty::F, move |e| { let Some(c) = e.curves() else { return Ok(Col::F(vec![0.0])) }; let l = crate::curves::Lengths::new(c); Ok(Col::F(if e.dom == Dom::Curve { let all: f32 = (0..c.len()).map(|i| l.total(i)).sum(); let mut s = 0.0; (0..c.len()).map(|i| { let v = s; s += l.total(i); if factor { if all > 0.0 { v / all } else { 0.0 } } else { v } }).collect() } else { l.at_points(c, factor) })) });
            n.out("Factor", part(true))?; n.out("Length", part(false))?; n.out("Index", whole1(Ty::I, |e| Ok(Col::I(match e.curves() { Some(c) => if e.dom == Dom::Curve { (0..c.len() as i32).collect() } else { (0..c.len()).flat_map(|i| 0..c.span(i).len() as i32).collect() }, None => vec![0] }))))?; return Ok(true);
        }
        "GeometryNodeCurveEndpointSelection" => { let (a, b) = (n.fld("Start Size")?, n.fld("End Size")?); whole1(Ty::B, move |e| { let Some(c) = e.curves() else { return Ok(Col::B(vec![false])) }; let ec = e.on(Dom::Curve); let (a, b) = (ec.ints(&a)?, ec.ints(&b)?); let mut o = vec![false; c.positions.len()]; for i in 0..c.len() { let r = c.span(i); let len = r.len(); for k in 0..len { o[r.start + k] = (k as i32) < a[i] || (len - k) as i32 <= b[i]; } } Ok(e.adapt(&Col::B(o), Dom::Point, e.dom)) }) }
        "GeometryNodeCurveHandleTypeSelection" => { let t = ["FREE", "AUTO", "VECTOR", "ALIGN"].iter().position(|x| *x == n.prop("handle_type")).unwrap_or(1) as i32; let (l, r) = sides(n.node); on_curves(Ty::B, Dom::Point, move |c| { let (a, b) = (c.ints("handle_type_left", Domain::Point, 0), c.ints("handle_type_right", Domain::Point, 0)); let ty = c.types(); let own = c.owner(); Col::B((0..a.len()).map(|i| ty[own[i] as usize] == 2 && (l || r) && (!l || a[i] == t) && (!r || b[i] == t)).collect()) }) }
        "GeometryNodeInputInstanceRotation" => map1(placed(), |m: Mat4| mat_quat(&m)), "GeometryNodeInputInstanceScale" => map1(placed(), |m: Mat4| if m == Mat4::ZERO { Vec3::ZERO } else { srt(&m).0 }), "GeometryNodeInstanceTransform" => placed(),
        "GeometryNodeInputInstanceReference" => whole1(Ty::I, |e| Ok(Col::I(match e.part { Part::Inst(i, _) => i.of.iter().map(|x| *x as i32).collect(), _ => vec![0] }))),
        "GeometryNodeInputInstanceBounds" => { let f = whole(&[Ty::V, Ty::V], |e| Ok(match e.part { Part::Inst(i, b) => { let of: Vec<(Vec3, Vec3)> = (0..i.refs.len()).map(|r| b(r).unwrap_or_default()).collect(); vec![Col::V(i.of.iter().map(|r| of[*r as usize].0).collect()), Col::V(i.of.iter().map(|r| of[*r as usize].1).collect())] } _ => vec![Col::V(vec![Vec3::ZERO]); 2] })); for (i, f) in f.into_iter().enumerate() { n.out_at(i, f)?; } return Ok(true); }
        "GeometryNodeMaterialSelection" => { let want = n.material("Material")?; whole1(Ty::B, move |e| { let sel = |mats: &[Option<Id<Material>>], ix: Option<Vec<i32>>, n: usize| -> Vec<bool> { match ix { Some(v) => v.iter().map(|i| mats.get((*i).max(0) as usize).copied().flatten() == want && (want.is_some() || !mats.is_empty())).collect(), None => vec![mats.first().copied().flatten() == want; n] } };
            Ok(match e.part { Part::Mesh(m) => { let v = sel(&m.m.materials, m.m.ints("material_index", Domain::Face).map(<[i32]>::to_vec), m.m.faces_len()); e.adapt(&Col::B(v), Dom::Face, e.dom) } Part::Curves(c) => { let v = sel(&c.materials, Some(c.ints("material_index", CURVE, 0)), c.len()); e.adapt(&Col::B(v), Dom::Curve, e.dom) } Part::Points(p) => Col::B(sel(&p.materials, None, e.n)), _ => Col::B(vec![false]) }) }) }
        "GeometryNodeInputVoxelIndex" => { let f = whole(&[Ty::I, Ty::I, Ty::I, Ty::B, Ty::I, Ty::I, Ty::I], |e| Ok(match e.part { Part::Voxels(v) => { let c = |k: usize| Col::I(v.at.iter().map(|p| p[k]).collect()); vec![c(0), c(1), c(2), Col::B(vec![false]), Col::I(vec![1]), Col::I(vec![1]), Col::I(vec![1])] } _ => vec![Col::I(vec![0]), Col::I(vec![0]), Col::I(vec![0]), Col::B(vec![false]), Col::I(vec![0]), Col::I(vec![0]), Col::I(vec![0])] })); for (i, f) in f.into_iter().enumerate() { n.out_at(i, f)?; } return Ok(true); }
        "GeometryNodeInputNamedLayerSelection" => k(false),
        // What the tool nodes read when nobody points at anything: a run in the background has no cursor or active element of its own.
        "GeometryNodeToolSelection" => { n.out("Boolean", whole1(Ty::B, |e| Ok(match e.mesh() { Some(m) => { let (nm, d) = match e.dom { Dom::Edge => (".select_edge", Dom::Edge), Dom::Face => (".select_poly", Dom::Face), _ => (".select_vert", Dom::Point) }; match m.m.attr(nm) { Some(a) => e.adapt(&col_of(&a.data), d, e.dom), None => Col::B(vec![true]) } } None => Col::B(vec![true]) })))?; for (i, o) in n.node.outputs.iter().enumerate() { if o.kind == "BOOLEAN" { let v = whole1(Ty::B, |e| Ok(match e.stored(".selection") { Some(c) => cast(&c, Ty::B), None => match e.mesh().and_then(|m| m.m.attr(match e.dom { Dom::Edge => ".select_edge", Dom::Face => ".select_poly", _ => ".select_vert" }).map(|a| col_of(&a.data))) { Some(c) if c.len() == e.n => c, _ => Col::B(vec![true]) } })); n.out_at(i, v)?; } else { n.out_at(i, whole1(Ty::F, |e| Ok(match e.stored(".selection") { Some(c) => cast(&c, Ty::F), None => Col::F(vec![1.0]) })))?; } } return Ok(true); }
        "GeometryNodeToolFaceSet" => { n.out_at(0, attr(".sculpt_face_set", Ty::I))?; n.out("Exists", whole1(Ty::B, |e| Ok(Col::B(vec![e.stored_raw(".sculpt_face_set").is_some()]))))?; return Ok(true); }
        "GeometryNodeTool3DCursor" => { let s = &host.doc().scene; let at = s.settings.get("Cursor").map(|c| c.floats::<3>("location")).unwrap_or_default(); n.out("Location", k(Vec3::from_array(at)))?; n.out("Rotation", k(Quat::IDENTITY))?; return Ok(true); }
        "GeometryNodeIsViewport" => k(!host.render()),
        "GeometryNodeInputSceneTime" => { let f = host.frame(); let r = rate(host); n.out("Seconds", k(f / r))?; n.out("Frame", k(f))?; return Ok(true); }
        "GeometryNodeSelfObject" => { n.out_at(0, host.own().map_or(Val::None, |o| Val::Ref(DataRef::Object(o))))?; return Ok(true); } "GeometryNodeInputActiveCamera" => { n.out_at(0, host.doc().scene.camera.map_or(Val::None, |o| Val::Ref(DataRef::Object(o))))?; return Ok(true); }
        "GeometryNodeInputObject" | "GeometryNodeInputCollection" | "GeometryNodeInputImage" | "GeometryNodeInputMaterial" | "GeometryNodeInputFont" => { let key = ["object", "collection", "image", "material", "font"].into_iter().find(|k| n.node.props.get(k).is_some()).unwrap_or(""); let v = value_of(&n.node.props.get(key).cloned().unwrap_or_default(), "OBJECT"); n.out_at(0, v)?; return Ok(true); }
        "GeometryNodeCameraInfo" => {
            let doc = host.doc(); let cam = n.object("Camera")?.and_then(|o| match doc.objects.get(o)?.data { ObjectData::Camera(c) => doc.cameras.get(c), _ => None }); let v = |x: f32| k(x);
            let Some(c) = cam else { for (i, o) in n.node.outputs.iter().enumerate() { let z = value_of(&geonodes::zero(&o.kind), &o.kind); n.out_at(i, z)?; } return Ok(true) }; let p = &c.props; let ortho = p.str("type") == "ORTHO"; let (sw, sh, lens) = (p.f32("sensor_width"), p.f32("sensor_height"), p.f32("lens")); let (near, far) = (p.f32("clip_start"), p.f32("clip_end")); let r = doc.scene.settings.get("RenderSettings"); let g = |k: &str, d: f32| r.map_or(d, |s| s.f32(k)); let (w, h) = (g("resolution_x", 1920.0) * g("pixel_aspect_x", 1.0), g("resolution_y", 1080.0) * g("pixel_aspect_y", 1.0));
            let vertical = p.str("sensor_fit") == "VERTICAL" || p.str("sensor_fit") == "AUTO" && h > w; let size = if vertical { h } else { w }; let film = if ortho { p.f32("ortho_scale") } else { (if p.str("sensor_fit") == "VERTICAL" { sh } else { sw }) * near / lens }; let px = film / size; let (sx, sy) = (p.f32("shift_x") * size, p.f32("shift_y") * size); let (l, rr, b, t) = ((-w * 0.5 + sx) * px, (w * 0.5 + sx) * px, (-h * 0.5 + sy) * px, (h * 0.5 + sy) * px);
            let (iw, ih, id) = (1.0 / (rr - l), 1.0 / (t - b), 1.0 / (far - near)); let m = if ortho { Mat4::from_cols(Vec4::new(2.0 * iw, 0.0, 0.0, 0.0), Vec4::new(0.0, 2.0 * ih, 0.0, 0.0), Vec4::new(0.0, 0.0, -2.0 * id, 0.0), Vec4::new(-(rr + l) * iw, -(t + b) * ih, -(far + near) * id, 1.0)) } else { Mat4::from_cols(Vec4::new(2.0 * near * iw, 0.0, 0.0, 0.0), Vec4::new(0.0, 2.0 * near * ih, 0.0, 0.0), Vec4::new((rr + l) * iw, (t + b) * ih, -(far + near) * id, -1.0), Vec4::new(0.0, 0.0, -2.0 * far * near * id, 0.0)) };
            n.out("Projection Matrix", k(m))?; n.out("Focal Length", v(lens))?; let film = if p.str("sensor_fit") == "VERTICAL" { sh } else { sw } / size; n.out("Sensor", k(Vec3::new(w * film, h * film, 0.0)))?; n.out("Shift", k(Vec3::new(p.f32("shift_x"), p.f32("shift_y"), 0.0)))?; n.out("Clip Start", v(near))?; n.out("Clip End", v(far))?; n.out("Focus Distance", v(c.dof.f32("focus_distance")))?; n.out("Is Orthographic", k(ortho))?; n.out("Orthographic Scale", v(p.f32("ortho_scale")))?; return Ok(true);
        }
        "GeometryNodeImageInfo" => { let doc = host.doc(); let i = match n.val("Image")? { Val::Ref(DataRef::Image(i)) => doc.images.get(i), _ => None }; let alpha = i.is_some_and(|i| match &i.pixels { Some(Pixels::U8(v)) => v.chunks_exact(4).any(|c| c[3] != 255), Some(Pixels::F32(v)) => v.chunks_exact(4).any(|c| c[3] != 1.0), None => false }); let _ = alpha; n.out("Width", k(i.map_or(0, |i| i.width as i32)))?; n.out("Height", k(i.map_or(0, |i| i.height as i32)))?; n.out("Has Alpha", k(i.is_some_and(|i| i.alpha_mode != "NONE")))?; n.out("Frame Count", k(i.is_some() as i32))?; n.out("FPS", k(0f32))?; return Ok(true); }
        "GeometryNodeBoneInfo" => {
            let o = n.object("Armature")?; let name = n.text("Bone Name")?; let b = o.and_then(|o| host.bone(o, &name).map(|b| (o, b))); let rel = n.prop("transform_space") == "RELATIVE"; let own = host.own().map_or(Mat4::IDENTITY, |o| host.matrix(o)); let id = Mat4::IDENTITY; let (pose, rest, len) = b.map_or((id, id, 0.0), |b| b.1); let to = match b { Some((o, _)) if rel => (own.as_dmat4().inverse() * host.matrix(o).as_dmat4()).as_mat4(), _ => id };
            n.out("Pose", k(to * pose))?; n.out("Local Pose", k(rest.inverse() * pose))?; n.out("Transform Pose", k(pose * rest.inverse()))?; n.out("Rest Pose", k(to * rest))?; n.out("Rest Length", k(len))?; n.out("Exists", k(b.is_some()))?; return Ok(true);
        }
        _ => return Ok(false),
    };
    n.out_at(0, out)?; Ok(true)
}
/// Which handles a node with a `mode` set means.
pub fn sides(node: &Node) -> (bool, bool) { match node.props.get("mode") { Some(PropValue::Strs(v)) => (v.iter().any(|x| x == "LEFT"), v.iter().any(|x| x == "RIGHT")), Some(PropValue::Str(s)) => (s.contains("LEFT"), s.contains("RIGHT")), _ => (true, true) } }

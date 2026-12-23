//! Solids from profiles and distance fields, booleans, lint, clearances, noise, and evaluation of ramps and curves.
use crate::{doc::*, mesh::*, mu};
use glam::DVec2;
use numpy::{IntoPyArray, PyArray3, PyArrayMethods, PyReadonlyArray3, PyUntypedArrayMethods};
use pyo3::{exceptions::*, prelude::*, types::*};
use std::sync::Arc;
use xen_core::*;
use xen_mesh::build::{Built, LoftOptions, SweepOptions, loft_ex};
use xen_sdf::{Axis, Node};

use crate::ramp as table;

fn v2(o: &Bound<'_, PyAny>) -> PyResult<Vec<Vec2>> { o.try_iter()?.map(|p| { let f = mu::floats(&p?)?; if f.len() < 2 { Err(PyValueError::new_err("expected points of 2 numbers")) } else { Ok(Vec2::new(f[0], f[1])) } }).collect() }
fn v3(o: &Bound<'_, PyAny>) -> PyResult<Vec3> { let f = mu::floats(o)?; if f.len() < 3 { return Err(PyValueError::new_err(format!("expected 3 numbers, got {}", f.len()))); } Ok(Vec3::new(f[0], f[1], f[2])) }
fn v3s(o: &Bound<'_, PyAny>) -> PyResult<Vec<Vec3>> { o.try_iter()?.map(|p| v3(&p?)).collect() }
fn built(b: Result<Built>) -> PyResult<(MeshData, Vec<String>)> { let b = b.map_err(err)?; Ok((MeshData::wrap(b.mesh), b.charts)) }
#[pyfunction] fn loft(rings: &Bound<'_, PyAny>, closed: bool, cyclic: bool, cap_start: bool, cap_end: bool, chart_angle: f32) -> PyResult<(MeshData, Vec<String>)> { let r = rings.try_iter()?.map(|r| v3s(&r?)).collect::<PyResult<Vec<_>>>()?; built(rings.py().detach(|| loft_ex(&r, &LoftOptions { closed, cyclic, cap_start, cap_end, chart_angle }))) }
#[pyfunction] fn revolve(profile: &Bound<'_, PyAny>, axis: &Bound<'_, PyAny>, angle: f32, segments: u32) -> PyResult<(MeshData, Vec<String>)> { built(xen_mesh::build::revolve(&v2(profile)?, v3(axis)?, angle, segments)) }
#[pyfunction] #[allow(clippy::too_many_arguments)] fn sweep(profile: &Bound<'_, PyAny>, path: &Bound<'_, PyAny>, closed: bool, cyclic: bool, caps: bool, up: Option<Bound<'_, PyAny>>, twist: f32, scale: Vec<f32>, chart_angle: f32) -> PyResult<(MeshData, Vec<String>)> { built(xen_mesh::build::sweep(&v2(profile)?, &v3s(path)?, &SweepOptions { closed, cyclic, caps, up: up.map(|u| v3(&u)).transpose()?, twist, scale, chart_angle })) }
#[pyfunction] fn extrude_polygon(outline: &Bound<'_, PyAny>, holes: &Bound<'_, PyAny>, height: f32) -> PyResult<(MeshData, Vec<String>)> { let h = holes.try_iter()?.map(|h| v2(&h?)).collect::<PyResult<Vec<_>>>()?; built(xen_mesh::build::extrude_polygon(&v2(outline)?, &h, height)) }
#[pyfunction] fn round_corners(points: &Bound<'_, PyAny>, radii: Vec<f32>, segments: u32) -> PyResult<Vec<[f32; 2]>> { Ok(xen_mesh::build::round_corners(&v2(points)?, &radii, segments).map_err(err)?.into_iter().map(|p| p.to_array()).collect()) }
/// Fills outlines; `ends` are where the second and later loops start. Triangles index the given points.
#[pyfunction] fn fill_polygon(points: Vec<[f64; 2]>, ends: Vec<usize>) -> PyResult<Vec<[u32; 3]>> {
    let p: Vec<DVec2> = points.into_iter().map(DVec2::from).collect(); if ends.is_empty() { return Ok(xen_mesh::poly::ear_clip(&p)); }
    let mut loops = vec![]; let mut a = 0; for e in ends.into_iter().chain([p.len()]) { if e < a || e > p.len() { return Err(PyValueError::new_err("bad loop ends")); } loops.push(p[a..e].to_vec()); a = e; }
    let (q, t) = xen_mesh::poly::fill(&loops, xen_mesh::poly::FillRule::EvenOdd).map_err(err)?; let to = q.iter().map(|x| p.iter().position(|y| y == x).map(|i| i as u32).ok_or_else(|| PyValueError::new_err("the outlines cross each other"))).collect::<PyResult<Vec<_>>>()?; Ok(t.into_iter().map(|t| t.map(|i| to[i as usize])).collect())
}
/// a combined with others [(mesh, matrix)]; op DIFFERENCE, UNION or INTERSECT. Returns the mesh and a report.
#[pyfunction] #[pyo3(signature = (a, others, op, self_intersect, hole_tolerant, material_transfer, tolerance, settle=true))] #[allow(clippy::too_many_arguments)] fn boolean<'p>(py: Python<'p>, a: &Bound<'p, PyAny>, others: Vec<(Bound<'p, PyAny>, Bound<'p, PyAny>)>, op: &str, self_intersect: bool, hole_tolerant: bool, material_transfer: bool, tolerance: Option<f32>, settle: bool) -> PyResult<(MeshData, Bound<'p, PyDict>)> {
    use xen_bool::*; let op = match op { "DIFFERENCE" => BoolOp::Difference, "UNION" => BoolOp::Union, "INTERSECT" => BoolOp::Intersect, o => return Err(PyValueError::new_err(format!("operation '{o}' is not one of DIFFERENCE, UNION, INTERSECT"))) };
    let a = get(a)?; let o = others.iter().map(|(m, x)| Ok((get(m)?, mat4(x)?))).collect::<PyResult<Vec<_>>>()?; let l: Vec<(&Mesh, Mat4)> = o.iter().map(|(m, x)| (&**m, *x)).collect();
    let (m, r) = py.detach(|| boolean_report(&a, &l, op, &BoolOptions { self_intersect, hole_tolerant, material_transfer, tolerance, mark_cuts: true, settle })).map_err(err)?; let d = PyDict::new(py);
    macro_rules! put { ($($k:ident)*) => { $(d.set_item(stringify!($k), r.$k.clone())?;)* } } put!(new_verts cut_edges merged_verts merged_slivers slivers backward_tris open_edges non_manifold_edges open_operands self_crossing uncertain); Ok((MeshData::wrap(m), d))
}
#[pyfunction] fn bevel<'p>(py: Python<'p>, mesh: &Bound<'p, PyAny>, edges: Vec<u32>, kw: &Bound<'p, PyDict>) -> PyResult<MeshData> {
    let mut p = Modifier::new("bevel", "BEVEL").map_err(err)?.props; let mut local = false; for (k, v) in kw { let k = k.extract::<String>()?; if k == "clamp_local" { local = v.extract()?; } else { p.set(&k, from_py(&v)?).map_err(err)?; } } p.set("limit_method", "WEIGHT").map_err(err)?; let mut o = xen_modify::bevel::BevelParams::from_props(&p).map_err(err)?; o.weight_edge = "_xen:tbe".into(); o.vertices = false; o.clamp_local = local;
    let mut m = (*get(mesh)?).clone(); let mut w = vec![0.0f32; m.edges_len()]; for e in edges { *w.get_mut(e as usize).ok_or_else(|| PyIndexError::new_err(format!("edge {e} does not exist")))? = 1.0; } m.set_attr("_xen:tbe", Domain::Edge, AttrData::Float(w)).map_err(err)?;
    let (mut r, report) = py.detach(|| xen_modify::bevel::bevel_report(&m, &o)).map_err(err)?; crate::bridge::warn(py, report.warning().as_slice())?; r.attributes.shift_remove("_xen:tbe"); Ok(MeshData::wrap(r))
}
/// A bevel with a share of the width for each edge. Gives the mesh, the smallest width used and the spots that narrowed it: (edge, its two vertices, share of the width that fits there).
#[pyfunction] #[allow(clippy::type_complexity)] fn bevel_report(py: Python<'_>, mesh: &Bound<'_, PyAny>, edges: Vec<u32>, shares: Vec<f32>, kw: &Bound<'_, PyDict>) -> PyResult<(MeshData, f32, Vec<(u32, [u32; 2], f32)>)> {
    let mut p = Modifier::new("bevel", "BEVEL").map_err(err)?.props; let mut local = false; for (k, v) in kw { let k = k.extract::<String>()?; if k == "clamp_local" { local = v.extract()?; } else { p.set(&k, from_py(&v)?).map_err(err)?; } } p.set("limit_method", "WEIGHT").map_err(err)?; let mut o = xen_modify::bevel::BevelParams::from_props(&p).map_err(err)?; o.weight_edge = "_xen:tbe".into(); o.vertices = false; o.clamp_local = local;
    let mut m = (*get(mesh)?).clone(); let mut w = vec![0.0f32; m.edges_len()]; for (e, s) in edges.into_iter().zip(shares) { *w.get_mut(e as usize).ok_or_else(|| PyIndexError::new_err(format!("edge {e} does not exist")))? = s; } m.set_attr("_xen:tbe", Domain::Edge, AttrData::Float(w)).map_err(err)?;
    let (mut r, q) = py.detach(|| xen_modify::bevel::bevel_report(&m, &o)).map_err(err)?; r.attributes.shift_remove("_xen:tbe"); Ok((MeshData::wrap(r), q.used, q.limits.iter().map(|l| (l.edge, l.verts, l.width / o.width)).collect()))
}
/// Pairs of faces that cross.
#[pyfunction] fn self_crossings(py: Python<'_>, mesh: &Bound<'_, PyAny>) -> PyResult<Vec<(u32, u32)>> { let m = get(mesh)?; Ok(py.detach(|| xen_mesh::query::Bvh::new(&m).self_crossings())) }
/// The lint report as JSON.
#[pyfunction] #[pyo3(signature = (mesh, split=false))] fn lint(py: Python<'_>, mesh: &Bound<'_, PyAny>, split: bool) -> PyResult<String> { let m = get(mesh)?; let r = py.detach(|| if split { xen_mesh::check::lint_split(&m) } else { xen_mesh::check::lint(&m) }); serde_json::to_string(&r).map_err(|e| PyRuntimeError::new_err(e.to_string())) }
type Gap = (f32, [f32; 3], [f32; 3], u32, u32, f32);
/// What `check::defects` counts: open, non-manifold and inconsistent edges, crossings, repeated and empty faces, loose edges and vertices, folded faces.
#[pyfunction] fn defects(py: Python<'_>, m: &Bound<'_, PyAny>) -> PyResult<[usize; 9]> { let m = get(m)?; let r = py.detach(|| xen_mesh::check::defects(&m)); Ok([r.open_edges, r.non_manifold_edges, r.inconsistent_edges, r.self_intersections, r.duplicate_faces, r.zero_area_faces, r.loose_edges, r.loose_verts, r.folded_faces]) }
#[pyfunction] fn folds(m: &Bound<'_, PyAny>) -> PyResult<Vec<u32>> { Ok(xen_mesh::check::folds(&*get(m)?)) }
/// The mesh with needles beside its marked seam taken away, no point moved further than `off` off the surface; None if there was nothing to do.
#[pyfunction] fn tidy_seam(py: Python<'_>, m: &Bound<'_, PyAny>, off: f32) -> PyResult<Option<MeshData>> { let mut m = (*get(m)?).clone(); let n = py.detach(|| xen_mesh::ops::tidy_seam(&mut m, off)).map_err(err)?; Ok((n > 0).then(|| MeshData::wrap(m))) }
#[pyfunction] fn shared_diagonals(m: &Bound<'_, PyAny>) -> PyResult<Vec<u32>> { Ok(xen_mesh::check::shared_diagonals(&*get(m)?)) }
/// How the parts of a model hold together (`query::Assembly`), as JSON.
#[pyfunction] fn assembly(py: Python<'_>, meshes: Vec<Bound<'_, PyAny>>, closed: Vec<bool>, touch: f32) -> PyResult<String> { if closed.len() != meshes.len() { return Err(PyValueError::new_err("one `closed` a mesh")); } let l = meshes.iter().map(get).collect::<PyResult<Vec<_>>>()?; let r = py.detach(|| xen_mesh::query::assembly(&l.iter().map(|m| &**m).collect::<Vec<_>>(), &closed, touch)); serde_json::to_string(&r).map_err(|e| PyRuntimeError::new_err(e.to_string())) }
/// Whether a picture in an object's materials is laid on by the UV map of `mesh`.
#[pyfunction] fn pictures_by_uv(d: &Bound<'_, Doc>, h: i64, mesh: &Bound<'_, PyAny>) -> PyResult<bool> { let m = get(mesh)?; let d = d.get().read(); let o = d.doc.objects.get(object_id(h)?).ok_or_else(|| PyValueError::new_err("the object is gone"))?; Ok(xen_mesh::check::pictures_by_uv(&d.doc, o, &m)) }
#[pyfunction] fn uv_verdict(collapsed: usize, overlap: f32, outside: usize, density: [f32; 2], asked: bool) -> (Vec<String>, Vec<String>) { xen_mesh::check::uv_verdict(collapsed, overlap, outside, density, asked) }
#[pyfunction] fn clearance(py: Python<'_>, a: &Bound<'_, PyAny>, ma: &Bound<'_, PyAny>, b: &Bound<'_, PyAny>, mb: &Bound<'_, PyAny>) -> PyResult<Option<Gap>> { let (a, b, x, y) = (get(a)?, get(b)?, mat4(ma)?, mat4(mb)?); Ok(py.detach(|| xen_mesh::query::clearance(&a, &x, &b, &y)).map(|c| (c.distance, c.point_a.to_array(), c.point_b.to_array(), c.face_a, c.face_b, c.penetration))) }

// ---- distance fields ----
#[pyclass(frozen, module = "_xen3d")] #[derive(Clone)] pub struct SdfNode { n: Node }
#[pymethods]
impl SdfNode {
    #[new] fn new(kind: &str, kw: &Bound<'_, PyDict>) -> PyResult<Self> {
        let need = |k: &str| -> PyResult<Bound<'_, PyAny>> { kw.get_item(k)?.ok_or_else(|| PyTypeError::new_err(format!("{kind} needs '{k}'"))) }; let f = |k: &str| -> PyResult<f32> { need(k)?.extract() }; let v = |k: &str| v3(&need(k)?); let kid = |k: &str| -> PyResult<Box<Node>> { Ok(Box::new(need(k)?.cast_into::<SdfNode>()?.get().n.clone())) };
        let kids = |k: &str| -> PyResult<Vec<Node>> { need(k)?.try_iter()?.map(|c| Ok(c?.cast_into::<SdfNode>()?.get().n.clone())).collect() }; let u = |k: &str| -> PyResult<u32> { need(k)?.extract() };
        Ok(Self { n: match kind {
            "sphere" => Node::Sphere { radius: f("radius")? }, "box" => Node::Box { half: v("half")?, round: f("round")? }, "capsule" => Node::Capsule { a: v("a")?, b: v("b")?, radius: f("radius")? }, "cylinder" => Node::Cylinder { radius: f("radius")?, half_height: f("half_height")?, round: f("round")? }, "cone" => Node::Cone { r1: f("r1")?, r2: f("r2")?, half_height: f("half_height")? }, "torus" => Node::Torus { major: f("major")?, minor: f("minor")? }, "ellipsoid" => Node::Ellipsoid { radii: v("radii")? }, "half_space" => Node::HalfSpace { normal: v("normal")?, offset: f("offset")? },
            "extruded" => Node::ExtrudedPolygon { outlines: need("outlines")?.try_iter()?.map(|o| v2(&o?)).collect::<PyResult<_>>()?, half_height: f("half_height")?, round: f("round")? }, "revolved" => Node::RevolvedPolygon { profile: v2(&need("profile")?)? }, "mesh" => Node::Mesh(Arc::new((*get(&need("mesh")?)?).clone())),
            "union" => Node::Union { children: kids("children")?, smooth: f("smooth")? }, "intersect" => Node::Intersect { children: kids("children")?, smooth: f("smooth")? }, "subtract" => Node::Subtract { base: kid("child")?, cuts: kids("cuts")?, smooth: f("smooth")? }, "offset" => Node::Offset { child: kid("child")?, distance: f("distance")? }, "shell" => Node::Shell { child: kid("child")?, thickness: f("thickness")? }, "transform" => Node::Transform { child: kid("child")?, matrix: mat4(&need("matrix")?)? },
            "mirror" => Node::Mirror { child: kid("child")?, axis: match need("axis")?.extract::<String>()?.as_str() { "X" => Axis::X, "Y" => Axis::Y, "Z" => Axis::Z, a => return Err(PyValueError::new_err(format!("axis '{a}' is not X, Y or Z"))) } }, "repeat" => Node::Repeat { child: kid("child")?, period: v("period")?, count: need("count")?.extract()? }, "twist" => Node::Twist { child: kid("child")?, rate: f("rate")? }, "bend" => Node::Bend { child: kid("child")?, curvature: f("curvature")? }, "displace" => Node::Displace { child: kid("child")?, amplitude: f("amplitude")?, scale: f("scale")?, seed: u("seed")?, octaves: u("octaves")? },
            k => return Err(PyValueError::new_err(format!("no distance-field node '{k}'"))),
        } })
    }
    fn mesh(&self, py: Python<'_>, voxel: f32, sharp: bool) -> PyResult<MeshData> { py.detach(|| xen_sdf::mesh_node(&self.n, voxel, sharp)).map(MeshData::wrap).map_err(err) }
    fn distance(&self, points: &Bound<'_, PyAny>) -> PyResult<Vec<f64>> { let p = v3s(points)?; let f = xen_sdf::Field::new(&self.n).map_err(err)?; Ok(p.into_iter().map(|p| f.eval(p.as_dvec3())).collect()) }
    fn bounds(&self) -> PyResult<Option<([f64; 3], [f64; 3])>> { Ok(xen_sdf::Field::new(&self.n).map_err(err)?.bounds().map(|b| (b.min.to_array(), b.max.to_array()))) }
}
/// Quads round the `iso` level of a volume indexed [x, y, z].
#[pyfunction] fn volume_to_mesh(py: Python<'_>, a: PyReadonlyArray3<'_, f32>, origin: [f32; 3], voxel: f32, iso: f32, adaptivity: f32) -> PyResult<MeshData> { let v = a.as_array(); let (x, y, z) = v.dim(); let mut o = Vec::with_capacity(x * y * z); for k in 0..z { for j in 0..y { for i in 0..x { o.push(v[[i, j, k]]); } } } py.detach(|| xen_sdf::Grid::new(origin.into(), voxel, [x, y, z], o).and_then(|g| xen_sdf::to_quads(&g, iso, adaptivity))).map(MeshData::wrap).map_err(err) }
#[pyfunction] #[allow(clippy::type_complexity)] fn mesh_to_volume<'p>(py: Python<'p>, mesh: &Bound<'p, PyAny>, voxel: f32, band: f32) -> PyResult<(Bound<'p, PyArray3<f32>>, [f32; 3])> { let m = get(mesh)?; let g = py.detach(|| xen_sdf::mesh_to_sdf(&m, voxel, band)).map_err(err)?; let [x, y, z] = g.dims; let a = g.values.into_pyarray(py).reshape([z, y, x])?; let _ = a.shape(); Ok((a.permute(Some([2, 1, 0]))?, g.origin.to_array())) }

/// Gradient noise after Cycles (Apache-2.0), about -1 to 1.
#[pyfunction] fn noise3(p: [f32; 3]) -> f32 { xen_shade::generated::perlin3(p.into()) }
#[pyfunction] fn ramp_eval(d: &Bound<'_, PyAny>, x: f32) -> PyResult<[f32; 4]> { match from_py(d)? { PropValue::Ramp(r) => Ok(table::color(&r, x)), _ => Err(PyTypeError::new_err("not a colour ramp")) } }
#[pyfunction] fn curve_map_eval(d: &Bound<'_, PyAny>, curve: usize, x: f32) -> PyResult<f32> { match from_py(d)? { PropValue::Curves(c) => Ok(table::Curve::new(c.curves.get(curve).map(|c| c.as_slice()).unwrap_or(&[]), c.extend != "HORIZONTAL").at(x)), _ => Err(PyTypeError::new_err("not a curve mapping")) } }

pub fn register(m: &Bound<'_, PyModule>) -> PyResult<()> { macro_rules! f { ($($n:ident)*) => { $(m.add_function(wrap_pyfunction!($n, m)?)?;)* } } f!(tidy_seam loft revolve sweep extrude_polygon round_corners fill_polygon boolean bevel bevel_report self_crossings lint defects folds shared_diagonals assembly pictures_by_uv uv_verdict clearance volume_to_mesh mesh_to_volume noise3 ramp_eval curve_map_eval); m.add_class::<SdfNode>() }

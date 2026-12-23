//! Editing operators run straight on a mesh: selections (`xen_mesh::select`) and everything `bmesh.ops` offers, by name.
use crate::{doc::err, mesh::*};
use numpy::IntoPyArray;
use pyo3::{exceptions::*, prelude::*, types::*};
use xen_core::*;
use xen_edit::select::*;
use xen_mesh::ops::{self, *};

/// Named arguments with defaults.
pub struct Args<'a, 'p>(pub &'a Bound<'p, PyDict>);
impl<'p> Args<'_, 'p> {
    pub fn get<T: for<'a> FromPyObject<'a, 'p, Error: Into<PyErr>>>(&self, k: &str, d: T) -> PyResult<T> { match self.0.get_item(k)? { Some(v) if !v.is_none() => v.extract().map_err(Into::into), _ => Ok(d) } }
    pub fn on(&self, k: &str) -> PyResult<bool> { self.0.get_item(k)?.map(|v| v.is_truthy()).unwrap_or(Ok(false)) }
    pub fn vec3(&self, k: &str, d: Vec3) -> PyResult<Vec3> { self.0.get_item(k)?.map(|v| crate::mu::floats(&v).and_then(|f| if f.len() == 3 { Ok(Vec3::new(f[0], f[1], f[2])) } else { Err(PyValueError::new_err(format!("{k}: expected 3 numbers, got {}", f.len()))) })).unwrap_or(Ok(d)) }
    pub fn text(&self, k: &str, d: &str) -> PyResult<String> { self.get(k, d.to_string()) }
    pub fn ids(&self, k: &str) -> PyResult<Option<Vec<u32>>> { self.0.get_item(k)?.filter(|v| !v.is_none()).map(|v| take_u32(&v)).transpose() }
    pub fn delimit(&self) -> PyResult<ops::Delimit> { let d: Vec<String> = match self.0.get_item("delimit")? { Some(v) => v.try_iter()?.map(|x| x?.extract()).collect::<PyResult<_>>()?, None => vec![] }; ops::Delimit::from_flags(d.iter().map(|s| s.as_str())).map_err(err) }
}

/// Changes the mesh's selection. `mode` is what is chosen by hand (vertices, edges, faces). False: there was nothing to work from.
#[pyfunction] fn mesh_select(py: Python<'_>, mesh: &Bound<'_, PyAny>, what: &str, mode: (bool, bool, bool), kw: &Bound<'_, PyDict>) -> PyResult<bool> {
    let m = get(mesh)?; let a = Args(kw); let mode = Mode::of(mode.0, mode.1, mode.2); let kind = || -> PyResult<Kind> { Ok(match a.text("kind", "VERT")?.as_str() { "VERT" => Kind::Vert, "EDGE" => Kind::Edge, _ => Kind::Face }) };
    type Run = Box<dyn FnOnce(&Topo, &Flags) -> Result<Option<Flags>> + Send>;
    let run: Run = match what {
        "flush" => Box::new(|t, s| Ok(Some(s.clone().flush(t.m, t.mode, &t.hide)))),
        "more" | "less" => { let less = what == "less"; let step = a.on("face_step")?; Box::new(move |t, s| Ok(Some(t.grow(s, less, step)))) }
        "linked" => { let d = a.delimit()?; Box::new(move |t, s| { let stop = (d != ops::Delimit::default()).then(|| t.delimiters(&d)); Ok(Some(t.linked(s, stop.as_deref()))) }) }
        "loops" | "rings" => { let st = Stop::of(&m, &a.get("delimit", Vec::<String>::new())?).map_err(err)?; let r = what == "rings"; Box::new(move |t, s| Ok(Some(if r { t.rings(s, &st) } else { t.loops(s, &st) }))) } "border" => Box::new(|t, s| Ok(Some(t.border_loops(s)))),
        "region_to_loop" => Box::new(|t, s| Ok(t.region_border(s))), "loop_to_region" => { let b = a.on("bigger")?; Box::new(move |t, s| Ok(Some(t.inside_loops(s, b)))) }
        "non_manifold" => { let (w, b, m, c, v) = (a.on("wire")?, a.on("boundary")?, a.on("multi")?, a.on("contiguous")?, a.on("verts")?); Box::new(move |t, s| Ok(Some(t.non_manifold(s, w, b, m, c, v)))) }
        "nth" => { let (k, from, skip, nth, offset) = (kind()?, a.get("from", 0u32)?, a.get("skip", 1u32)?, a.get("nth", 1u32)?, a.get("offset", 0i32)?); Box::new(move |t, s| Ok(Some(t.nth(s, k, from, skip, nth, offset)))) }
        "flat" => { let x = a.get("angle", 0.0f32)?; Box::new(move |t, s| Ok(Some(t.linked_flat(s, x)))) }
        x => return Err(PyValueError::new_err(format!("no selection step '{x}'"))),
    };
    let n = py.detach(|| { let t = Topo::new(&m, mode); let s = Flags::read(&m, SEL); run(&t, &s) }).map_err(err)?; drop(m); let Some(n) = n else { return Ok(false) }; edit(mesh, |m| n.write(m, SEL).map_err(err))?; Ok(true)
}
/// The cheapest way between two elements.
#[allow(clippy::too_many_arguments)]
#[pyfunction] fn mesh_path(py: Python<'_>, mesh: &Bound<'_, PyAny>, kind: &str, from: u32, to: u32, face_step: bool, topology: bool, fill: bool) -> PyResult<Vec<u32>> {
    let m = get(mesh)?; let k = match kind { "VERT" => Kind::Vert, "EDGE" => Kind::Edge, _ => Kind::Face }; let n = m.domain_len(match k { Kind::Vert => Domain::Point, Kind::Edge => Domain::Edge, Kind::Face => Domain::Face }) as u32; if from >= n || to >= n { return Err(PyIndexError::new_err("no such element")); }
    Ok(py.detach(|| { let t = Topo::new(&m, Mode::of(false, false, false)); if fill { t.path_region(k, from, to, face_step) } else { t.path(k, from, to, face_step, topology) } }))
}
pub type Run = Box<dyn FnOnce(&mut Mesh) -> Result<(Geom, usize)> + Send>;
/// An operator of `bmesh.ops` with its arguments read, ready to run. Elements are indices into `m`.
pub fn plan(name: &str, kw: &Bound<'_, PyDict>, vs: Option<Vec<u32>>, es: Option<Vec<u32>>, fs: Option<Vec<u32>>, target: Option<Vec<u32>>, m: &Mesh) -> PyResult<Run> {
        let f = |k: &str, d: f32| -> PyResult<f32> { kw.get_item(k)?.map(|v| v.extract()).unwrap_or(Ok(d)) }; let b = |k: &str, d: bool| -> PyResult<bool> { kw.get_item(k)?.map(|v| v.is_truthy()).unwrap_or(Ok(d)) }; let u = |k: &str, d: u32| -> PyResult<u32> { kw.get_item(k)?.map(|v| v.extract()).unwrap_or(Ok(d)) }; let s = |k: &str, d: &str| -> PyResult<String> { kw.get_item(k)?.map(|v| v.extract()).unwrap_or(Ok(d.into())) }; let v = |k: &str, d: Vec3| -> PyResult<Vec3> { kw.get_item(k)?.map(|v| crate::mu::floats(&v).map(|f| Vec3::new(f[0], f[1], f[2]))).unwrap_or(Ok(d)) };
        let (va, ea, fa) = (vs.clone().unwrap_or_default(), es.clone().unwrap_or_default(), fs.clone().unwrap_or_default()); let geom = Geom { verts: va.clone(), edges: ea.clone(), faces: fa.clone() }; let none = Geom::default; let whole = fs.as_ref().is_none_or(|x| x.len() == m.faces_len()); if let Some(r) = crate::edit_ops::plan(name, kw, &geom, whole)? { return Ok(r); }
        let plain = |g: Result<()>| g.map(|_| (Geom::default(), 0));
        let faces = |f: Result<Vec<u32>>| f.map(|faces| (Geom { faces, ..Default::default() }, 0));
        Ok(match name {
            "remove_doubles" => { let d = f("dist", 0.0)?; Box::new(move |m| remove_doubles(m, vs.as_deref(), d).map(|n| (none(), n))) } "recalc_face_normals" => Box::new(move |m| plain(recalc_face_normals(m, fs.as_deref()))), "reverse_faces" => Box::new(move |m| plain(reverse_faces(m, fs.as_deref()))), "dissolve_degenerate" => { let d = f("dist", 0.0)?; Box::new(move |m| plain(dissolve_degenerate(m, es.as_deref(), d))) }
            "delete" => { let x = match s("context", "VERTS")?.as_str() { "VERTS" => DeleteContext::Verts, "EDGES" => DeleteContext::Edges, "FACES_ONLY" => DeleteContext::FacesOnly, "EDGES_FACES" => DeleteContext::EdgesFaces, "FACES" => DeleteContext::Faces, "FACES_KEEP_BOUNDARY" => DeleteContext::FacesKeepBoundary, x => return Err(PyTypeError::new_err(format!("delete: context '{x}' is unknown"))) }; Box::new(move |m| plain(delete(m, &geom, x))) }
            "triangulate" => { let q = match s("quad_method", "BEAUTY")?.as_str() { "FIXED" => QuadMethod::Fixed, "ALTERNATE" | "FIXED_ALTERNATE" => QuadMethod::Alternate, "SHORT_EDGE" | "SHORTEST_DIAGONAL" => QuadMethod::ShortEdge, "LONG_EDGE" | "LONGEST_DIAGONAL" => QuadMethod::LongEdge, _ => QuadMethod::Beauty }; let n = if s("ngon_method", "BEAUTY")? == "EAR_CLIP" { NgonMethod::EarClip } else { NgonMethod::Beauty }; Box::new(move |m| plain(triangulate(m, fs.as_deref(), q, n))) }
            "join_triangles" => { let o = JoinOptions { cmp_seam: b("cmp_seam", false)?, cmp_sharp: b("cmp_sharp", false)?, cmp_uvs: b("cmp_uvs", false)?, cmp_vcols: b("cmp_vcols", false)?, cmp_materials: b("cmp_materials", false)?, angle_face: f("angle_face_threshold", 0.0)?, angle_shape: f("angle_shape_threshold", 0.0)? }; Box::new(move |m| plain(join_triangles(m, fs.as_deref(), &o))) }
            "dissolve_limit" => { let d: Vec<String> = kw.get_item("delimit")?.map(|v| v.try_iter()?.map(|x| x?.extract()).collect::<PyResult<_>>()).transpose()?.unwrap_or_default(); let o = LimitOptions { angle: f("angle_limit", 0.0)?, delimit: Delimit::from_flags(d.iter().map(|s| s.as_str())).map_err(err)?, boundaries: b("use_dissolve_boundaries", false)? }; Box::new(move |m| plain(dissolve_limit_ex(m, &o, vs.as_deref(), es.as_deref()))) }
            "dissolve_verts" => Box::new(move |m| plain(dissolve_verts(m, &va))), "dissolve_edges" => { let x = b("use_verts", false)?; Box::new(move |m| plain(dissolve_edges(m, &ea, x))) } "dissolve_faces" => { let x = b("use_verts", false)?; Box::new(move |m| plain(dissolve_faces(m, &fa, x))) }
            "bisect_plane" => { let (p, n, i, o, d) = (v("plane_co", Vec3::ZERO)?, v("plane_no", Vec3::Z)?, b("clear_inner", false)?, b("clear_outer", false)?, f("dist", 0.0)?); if fs.as_ref().is_some_and(|x| x.len() < m.faces_len()) { return Err(err(XenError::unsupported("bmesh.ops.bisect_plane on part of the mesh; pass all of its geometry"))); } Box::new(move |m| bisect_plane(m, p, n, i, o, d).map(|g| (g, 0))) }
            "duplicate" => Box::new(move |m| duplicate(m, &geom).map(|g| (g, 0))), "split" => Box::new(move |m| split(m, &geom).map(|g| (g, 0))), "split_edges" => Box::new(move |m| plain(split_edges(m, &ea))),
            "bridge_loops" => { let o = BridgeOptions { pairs: b("use_pairs", false)?, cyclic: b("use_cyclic", false)?, merge: b("use_merge", false)?, merge_factor: f("merge_factor", 0.5)?, twist_offset: kw.get_item("twist_offset")?.map(|v| v.extract()).unwrap_or(Ok(0))? }; Box::new(move |m| bridge_loops(m, &ea, &o).map(|g| (g, 0))) }
            "holes_fill" => { let n = u("sides", 0)?; Box::new(move |m| faces(fill_holes_edges(m, &ea, n))) } "edgeloop_fill" | "contextual_create" => Box::new(move |m| faces(edge_loop_fill(m, &ea))),
            "extrude_face_region" => { let o = ExtrudeOptions { keep_orig: b("use_keep_orig", false)?, flip_normals: b("use_normal_flip", false)? }; Box::new(move |m| extrude_face_region(m, &fa, &o).map(|g| (g, 0))) } "extrude_discrete_faces" => Box::new(move |m| faces(extrude_discrete_faces(m, &fa))), "extrude_edge_only" => Box::new(move |m| extrude_edge_only(m, &ea).map(|g| (g, 0))), "extrude_vert_indiv" => Box::new(move |m| extrude_vert_indiv(m, &va).map(|g| (g, 0))),
            "spin" => { let o = SpinOptions { cent: v("cent", Vec3::ZERO)?, axis: v("axis", Vec3::Z)?, dvec: v("dvec", Vec3::ZERO)?, angle: f("angle", 0.0)?, steps: u("steps", 1)?, merge: b("use_merge", false)?, duplicate: b("use_duplicate", false)?, flip_normals: b("use_normal_flip", false)? }; Box::new(move |m| spin(m, &geom, &o).map(|g| (g, 0))) }
            "inset_individual" | "inset_region" => { let o = InsetOptions { thickness: f("thickness", 0.0)?, depth: f("depth", 0.0)?, even_offset: b("use_even_offset", false)?, interpolate: b("use_interpolate", false)?, relative_offset: b("use_relative_offset", false)?, boundary: b("use_boundary", false)?, outset: b("use_outset", false)? }; let one = name == "inset_individual"; Box::new(move |m| faces(if one { inset_individual(m, &fa, &o) } else { inset_region(m, &fa, &o) })) }
            "subdivide_edges" => { let o = SubdivideOptions { cuts: u("cuts", 1)?, grid_fill: b("use_grid_fill", false)?, smooth: f("smooth", 0.0)?, falloff: Falloff::from_name(&s("smooth_falloff", "SMOOTH")?).unwrap_or_default(), fractal: f("fractal", 0.0)?, along_normal: f("along_normal", 0.0)?, seed: a.get("seed", 0)?, only_quads: b("use_only_quads", false)?, single_edge: b("use_single_edge", false)?, corner: match s("quad_corner_type", "STRAIGHT_CUT")?.as_str() { "INNERVERT" | "INNER_VERT" => QuadCorner::Inner, "PATH" => QuadCorner::Path, "FAN" => QuadCorner::Fan, _ => QuadCorner::Straight } }; Box::new(move |m| subdivide_edges(m, &ea, &o).map(|g| (g, 0))) }
            "poke" => { let (o, r) = (f("offset", 0.0)?, b("use_relative_offset", false)?); let k = match s("center_mode", "MEAN_WEIGHTED")?.as_str() { "MEAN" => PokeCenter::Mean, "BOUNDS" => PokeCenter::Bounds, _ => PokeCenter::MeanWeighted }; Box::new(move |m| poke(m, &fa, o, k, r).map(|g| (g, 0))) }
            "connect_verts" | "connect_vert_pair" => Box::new(move |m| connect_verts(m, &va).map(|edges| (Geom { edges, ..Default::default() }, 0))), "collapse" => Box::new(move |m| plain(collapse(m, &ea))), "convex_hull" => Box::new(move |m| convex_hull(m, vs.as_deref()).map(|g| (g, 0))),
            "symmetrize" => { let (d, x) = (s("direction", "-X")?, f("dist", 0.0)?); Box::new(move |m| plain(symmetrize(m, &d, x))) } "mirror" => { let x = kw.get_item("matrix")?.map(|m| mat4(&m)).transpose()?.unwrap_or(Mat4::IDENTITY); let d = f("merge_dist", 0.0)?; let a = match s("axis", "X")?.as_str() { "Y" => 1, "Z" => 2, _ => 0 }; Box::new(move |m| mirror(m, &geom, &x, d, a).map(|g| (g, 0))) }
            "weld_verts" => { let t = target.unwrap_or_default(); if t.len() != m.verts_len() { return Err(PyValueError::new_err("weld_verts: one target a vertex")); } Box::new(move |m| plain(weld(m, &t))) }
            _ => return Err(err(XenError::unsupported(format!("bmesh.ops.{name}")))),
        })
}
/// Runs an operator on a mesh; returns the new elements it names.
#[allow(clippy::type_complexity)]
#[pyfunction] fn mesh_edit(py: Python<'_>, mesh: &Bound<'_, PyAny>, name: &str, kw: &Bound<'_, PyDict>) -> PyResult<(Vec<u32>, Vec<u32>, Vec<u32>, usize)> {
    let a = Args(kw); let old = get(mesh)?; let run = plan(name, kw, a.ids("verts")?, a.ids("edges")?, a.ids("faces")?, a.ids("target")?, &old)?; let mut m = (*old).clone(); drop(old); let (g, n) = py.detach(|| run(&mut m)).map_err(err)?; edit(mesh, |x| { *x = m; Ok(()) })?; Ok((g.verts, g.edges, g.faces, n))
}
/// The ids in the order that Blender's seeded choices take them.
#[pyfunction] fn shuffle_ids<'p>(py: Python<'p>, ids: &Bound<'_, PyAny>, seed: u32) -> PyResult<Bound<'p, PyAny>> { let mut v = take_i32(ids)?; Rand48::new(seed).shuffle(&mut v); Ok(v.into_pyarray(py).into_any()) }
/// `n` numbers from 0 up to 1 from the same generator.
#[pyfunction] fn random_units<'p>(py: Python<'p>, n: usize, seed: u32) -> Bound<'p, PyAny> { let mut r = Rand48::new(seed); (0..n).map(|_| r.unit()).collect::<Vec<f32>>().into_pyarray(py).into_any() }
/// The index of the point nearest to each query within a distance; -1: none.
#[pyfunction] fn nearest_ids<'p>(py: Python<'p>, points: &Bound<'_, PyAny>, queries: &Bound<'_, PyAny>, dist: f32) -> PyResult<Bound<'p, PyAny>> { let (p, q) = (to_v3(&take_f32(points)?), to_v3(&take_f32(queries)?)); Ok(py.detach(|| nearest(&p, &q, dist)).into_iter().map(|i| i as i32).collect::<Vec<i32>>().into_pyarray(py).into_any()) }
/// How far every point lies from the chosen ones, straight or (with a mesh) over its surface; infinite beyond `max`.
#[pyfunction] #[pyo3(signature = (points, on, max, mesh=None))] fn reach<'p>(py: Python<'p>, points: &Bound<'_, PyAny>, on: &Bound<'_, PyAny>, max: f32, mesh: Option<&Bound<'_, PyAny>>) -> PyResult<Bound<'p, PyAny>> {
    let p = to_v3(&take_f32(points)?); let on = take_bool(on)?; let m = mesh.map(get).transpose()?; if on.len() != p.len() || m.as_ref().is_some_and(|m| m.verts_len() != p.len()) { return Err(PyValueError::new_err("one place and one mark a vertex")); }
    Ok(py.detach(|| match &m { Some(m) => xen_edit::reach::over_surface(m, &p, &on, max), None => xen_edit::reach::straight(&p, &on, max) }).into_pyarray(py).into_any())
}
/// Whether the mesh is still the very one a snapshot was taken of (nothing is compared: a changed mesh is another one).
#[pyfunction] fn mesh_is(mesh: &Bound<'_, PyAny>, snap: &Bound<'_, PyAny>) -> PyResult<bool> { Ok(std::sync::Arc::ptr_eq(&get(mesh)?, &get(snap)?)) }
/// Marks every element with its number, and reads where the marks went: (old -> new) for vertices, edges and faces.
#[pyfunction] fn mesh_mark(mesh: &Bound<'_, PyAny>) -> PyResult<()> { edit(mesh, |m| { for (i, d) in [Domain::Point, Domain::Edge, Domain::Face].into_iter().enumerate() { let n = m.domain_len(d); m.set_attr(MARK[i], d, AttrData::Int((0..n as i32).collect())).map_err(err)?; } Ok(()) }) }
#[pyfunction] fn mesh_marks(mesh: &Bound<'_, PyAny>, old: (usize, usize, usize)) -> PyResult<(Vec<u32>, Vec<u32>, Vec<u32>)> {
    edit(mesh, |m| { let mut o = [old.0, old.1, old.2].map(|n| vec![u32::MAX; n]); for i in 0..3 { if let Some(Attribute { data: AttrData::Int(v), .. }) = m.attributes.shift_remove(MARK[i]) { for (k, &x) in v.iter().enumerate() { if let Some(s) = o[i].get_mut(x as usize).filter(|s| **s == u32::MAX) { *s = k as u32; } } } } let [a, b, c] = o; Ok((a, b, c)) })
}
const MARK: [&str; 3] = [".xen_id_live_v", ".xen_id_live_e", ".xen_id_live_f"];
pub fn register(m: &Bound<'_, PyModule>) -> PyResult<()> { macro_rules! f { ($($n:ident)*) => { $(m.add_function(wrap_pyfunction!($n, m)?)?;)* } } use crate::edit_ops::*; f!(components near_any uv_spots corner_pairs uv_layout shell_factors mesh_reorder mesh_symmetry_snap mesh_edit mesh_select mesh_path shuffle_ids random_units nearest_ids reach mesh_is mesh_mark mesh_marks); Ok(()) }

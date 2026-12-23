//! Mesh arrays as numpy, for `bpy` (a Struct pointing at a mesh) and for the native API (`MeshData`, a mesh of its own).
use crate::{doc::*, mu::lock};
use numpy::{IntoPyArray, PyArrayDyn, PyArrayMethods, PyReadonlyArrayDyn, PyUntypedArrayMethods};
use pyo3::{IntoPyObjectExt, exceptions::*, prelude::*, types::*};
use rayon::prelude::*;
use std::{borrow::Cow, sync::{Arc, Mutex}};
use xen_core::*;

#[pyclass(frozen, subclass, weakref, module = "_xen3d")]
pub struct MeshData { pub m: Mutex<Arc<Mesh>> }
impl MeshData { pub fn wrap(m: Mesh) -> Self { Self { m: Mutex::new(Arc::new(m)) } } }

/// The mesh behind a MeshData or a bpy mesh, shared.
pub fn get(o: &Bound<'_, PyAny>) -> PyResult<Arc<Mesh>> {
    if let Ok(m) = o.cast::<MeshData>() { return Ok(lock(&m.get().m).clone()); }
    match o.cast::<Struct>() { Ok(s) => shared_mesh(s.get()), Err(_) => Err(PyTypeError::new_err(format!("expected a mesh, not {}", crate::mu::type_name(o)))) }
}
pub fn edit<T>(o: &Bound<'_, PyAny>, f: impl FnOnce(&mut Mesh) -> PyResult<T>) -> PyResult<T> {
    if let Ok(m) = o.cast::<MeshData>() { return f(Arc::make_mut(&mut lock(&m.get().m))); }
    let s = o.cast::<Struct>().map_err(|_| PyTypeError::new_err(format!("expected a mesh, not {}", crate::mu::type_name(o))))?.get();
    let mut st = s.doc.get().write(); s.check(&st)?; if let Some(DataRef::Block(i)) = s.id { return crate::blocks::edit(st.doc.blocks.get_mut(i).ok_or_else(|| PyReferenceError::new_err("this data has been removed"))?, f); } let Some(DataRef::Mesh(i)) = s.id else { return Err(PyTypeError::new_err("expected a mesh")) };
    f(st.doc.mesh_mut(i).ok_or_else(|| PyReferenceError::new_err("the mesh has been removed"))?)
}

/// A flat array of one element field.
pub enum Flat<'a> { F(Cow<'a, [f32]>), I(Cow<'a, [i32]>), B(Cow<'a, [bool]>), U(Cow<'a, [u8]>) }
fn vf(v: &[Vec3]) -> &[f32] { bytemuck::cast_slice(v) }
fn ui(v: &[u32]) -> &[i32] { bytemuck::cast_slice(v) }
fn flags<'a>(m: &'a Mesh, n: &str, d: Domain) -> Flat<'a> { Flat::B(match m.bools(n, d) { Some(v) => Cow::Borrowed(v), None => Cow::Owned(vec![false; m.domain_len(d)]) }) }
fn index(n: usize) -> Flat<'static> { Flat::I(Cow::Owned((0..n as i32).collect())) }
fn own(v: Vec<Vec3>) -> Flat<'static> { Flat::F(Cow::Owned(vf(&v).to_vec())) }
fn faces<T: Send>(m: &Mesh, f: impl Fn(usize) -> T + Sync) -> Vec<T> { (0..m.faces_len()).into_par_iter().with_min_len(2048).map(|i| f(i)).collect() }
fn tri_points(m: &Mesh, t: &LoopTri) -> [Vec3; 3] { t.corners.map(|c| m.positions[m.corner_vert[c as usize] as usize]) }
pub fn attr_flat(a: &Attribute) -> PyResult<Flat<'_>> {
    Ok(match &a.data {
        AttrData::Bool(v) => Flat::B(v.into()), AttrData::Int(v) => Flat::I(v.into()), AttrData::Float(v) => Flat::F(v.into()), AttrData::Float2(v) => Flat::F(bytemuck::cast_slice::<Vec2, f32>(v).into()), AttrData::Float3(v) => Flat::F(vf(v).into()),
        AttrData::Color(v) | AttrData::Quat(v) => Flat::F(v.as_flattened().into()), AttrData::ByteColor(v) => Flat::U(v.as_flattened().into()), AttrData::Str(_) => return Err(PyTypeError::new_err("string attributes have no numeric array")),
    })
}
/// Keys: "v.co", "e.vertices", "l.vertex_index", "p.loop_start", "t.vertices", "a.<attribute>", "k.<shape key>" ... Computed ones (normals, areas) are made on demand.
pub fn view<'a>(m: &'a Mesh, key: &str) -> PyResult<Flat<'a>> {
    let (d, n) = key.split_once('.').unwrap_or(("", key));
    let tri = |f: &dyn Fn(&LoopTri) -> [i32; 3]| Flat::I(Cow::Owned(m.loop_tris().iter().flat_map(f).collect()));
    Ok(match (d, n) {
        ("v", "co" | "undeformed_co") => Flat::F(vf(&m.positions).into()), ("v", "normal") => own(m.vertex_normals()), ("v", "index") => index(m.verts_len()), ("v", "select") => flags(m, ".select_vert", Domain::Point), ("v", "hide") => flags(m, ".hide_vert", Domain::Point),
        ("e", "vertices") => Flat::I(ui(m.edges.as_flattened()).into()), ("e", "index") => index(m.edges_len()), ("e", "select") => flags(m, ".select_edge", Domain::Edge), ("e", "hide") => flags(m, ".hide_edge", Domain::Edge), ("e", "use_seam") => flags(m, "uv_seam", Domain::Edge), ("e", "use_edge_sharp") => flags(m, "sharp_edge", Domain::Edge),
        ("e", "is_loose") => { let mut v = vec![true; m.edges_len()]; for &e in &m.corner_edge { if let Some(x) = v.get_mut(e as usize) { *x = false; } } Flat::B(v.into()) }
        ("l", "vertex_index") => Flat::I(ui(&m.corner_vert).into()), ("l", "edge_index") => Flat::I(ui(&m.corner_edge).into()), ("l", "index") => index(m.corners_len()), ("l", "normal") => own(m.corner_normals()),
        ("l", "tangent") => match m.attr("_xen:tangent") { Some(a) => attr_flat(a)?, None => own(vec![Vec3::ZERO; m.corners_len()]) },
        ("l", "bitangent_sign") => match m.attr("_xen:bitangent_sign") { Some(a) => attr_flat(a)?, None => Flat::F(vec![0.0; m.corners_len()].into()) },
        ("p", "loop_start") => Flat::I(ui(&m.face_offsets[..m.faces_len()]).into()), ("p", "loop_total") => Flat::I((0..m.faces_len()).map(|f| m.face_offsets[f + 1] as i32 - m.face_offsets[f] as i32).collect()),
        ("p", "vertices") => Flat::I(ui(&m.corner_vert).into()), ("p", "index") => index(m.faces_len()),
        ("p", "material_index") => match m.ints("material_index", Domain::Face) { Some(v) => Flat::I(v.into()), None => Flat::I(vec![0; m.faces_len()].into()) },
        ("p", "use_smooth") => Flat::B(match m.bools("sharp_face", Domain::Face) { Some(v) => v.iter().map(|x| !x).collect(), None => vec![true; m.faces_len()].into() }),
        ("p", "select") => flags(m, ".select_poly", Domain::Face), ("p", "hide") => flags(m, ".hide_poly", Domain::Face), ("p", "normal") => own(m.face_normals()), ("p", "center") => own(faces(m, |f| m.face_center(f))), ("p", "area") => Flat::F(faces(m, |f| m.face_area(f) as f32).into()),
        ("t", "loops") => tri(&|t| t.corners.map(|c| c as i32)), ("t", "vertices") => tri(&|t| t.corners.map(|c| m.corner_vert[c as usize] as i32)), ("t", "polygon_index") => Flat::I(m.loop_tris().iter().map(|t| t.face as i32).collect()), ("t", "index") => index(m.loop_tris().len()),
        ("t", "material_index") => Flat::I(m.loop_tris().iter().map(|t| m.material_index(t.face as usize) as i32).collect()),
        ("t", "use_smooth") => { let s = m.bools("sharp_face", Domain::Face); Flat::B(m.loop_tris().iter().map(|t| s.is_none_or(|s| !s[t.face as usize])).collect()) }
        ("t", "normal") => own(m.loop_tris().iter().map(|t| { let [a, b, c] = tri_points(m, t); (b - a).cross(c - a).normalize_or_zero() }).collect()),
        ("t", "area") => Flat::F(m.loop_tris().iter().map(|t| { let [a, b, c] = tri_points(m, t); (b - a).cross(c - a).length() * 0.5 }).collect()),
        ("t", "split_normals") => { let n = m.corner_normals(); own(m.loop_tris().iter().flat_map(|t| t.corners.map(|c| n[c as usize])).collect()) }
        ("a", n) => attr_flat(m.attr(n).ok_or_else(|| PyKeyError::new_err(format!("the mesh has no attribute '{n}'; it has: {}", m.attributes.keys().cloned().collect::<Vec<_>>().join(", "))))?)?,
        ("k", n) => { let k = m.shape_keys.as_ref().and_then(|k| k.keys.iter().find(|k| k.name == n)).ok_or_else(|| PyKeyError::new_err(format!("the mesh has no shape key '{n}'")))?; Flat::F(vf(&k.positions).into()) }
        _ => return Err(PyAttributeError::new_err(format!("no such element field '{key}'"))),
    })
}

fn as_array<'p>(o: &Bound<'p, PyAny>, dtype: &str) -> PyResult<Bound<'p, PyAny>> {
    let a = o.py().import("numpy")?.call_method1("asarray", (o,))?;
    if a.getattr("dtype")?.getattr("name")?.extract::<String>()? == dtype { return Ok(a); }
    a.call_method1("astype", (dtype,)).map_err(|_| PyTypeError::new_err(format!("expected numbers, not an array of {}", a.getattr("dtype").map(|d| d.to_string()).unwrap_or_default())))
}
/// Plain lists of numbers, or of rows of numbers, need no numpy. None: something else, or numbers that do not fit.
fn plain<T: Copy + for<'a, 'py> FromPyObject<'a, 'py>>(o: &Bound<'_, PyAny>) -> Option<Vec<T>> {
    let seq = |o: &Bound<'_, PyAny>| o.is_instance_of::<pyo3::types::PyList>() || o.is_instance_of::<pyo3::types::PyTuple>();
    if !seq(o) { return None; } let mut out = Vec::with_capacity(o.len().ok()?); let mut rows = None;
    for x in o.try_iter().ok()? { let x = x.ok()?; let row = seq(&x); let width = if row { x.len().ok()? } else { 0 }; if *rows.get_or_insert(width) != width { return None; } if row { for y in x.try_iter().ok()? { out.push(y.ok()?.extract().ok()?); } } else { out.push(x.extract().ok()?); } }
    Some(out)
}
/// Numbers from any array or sequence, converted once to the wanted type.
pub fn take_f32(o: &Bound<'_, PyAny>) -> PyResult<Vec<f32>> { if let Some(v) = plain(o) { return Ok(v); } let a = as_array(o, "float32")?; Ok(a.extract::<PyReadonlyArrayDyn<'_, f32>>()?.as_array().iter().copied().collect()) }
pub fn take_i32(o: &Bound<'_, PyAny>) -> PyResult<Vec<i32>> { if let Some(v) = plain(o) { return Ok(v); } let a = as_array(o, "int32")?; Ok(a.extract::<PyReadonlyArrayDyn<'_, i32>>()?.as_array().iter().copied().collect()) }
pub fn take_bool(o: &Bound<'_, PyAny>) -> PyResult<Vec<bool>> { let a = as_array(o, "bool")?; Ok(a.extract::<PyReadonlyArrayDyn<'_, bool>>()?.as_array().iter().copied().collect()) }
pub fn take_u32(o: &Bound<'_, PyAny>) -> PyResult<Vec<u32>> { take_i32(o)?.into_iter().map(|x| u32::try_from(x).map_err(|_| PyValueError::new_err(format!("index {x} is negative")))).collect() }
fn field(key: &str) -> &str { key.split_once('.').map(|k| k.1).unwrap_or(key) }
fn want(got: usize, need: usize, key: &str) -> PyResult<()> { if got == need { Ok(()) } else { Err(PyRuntimeError::new_err(format!("foreach_set(\"{}\"): the sequence has {got} items, {need} needed", field(key)))) } }
pub fn to_v3(v: &[f32]) -> Vec<Vec3> { v.as_chunks::<3>().0.iter().map(|c| Vec3::from_array(*c)).collect() }

/// Values read from Python before the mesh is locked: conversions may run Python code.
enum Taken { F(Vec<f32>), I(Vec<i32>), B(Vec<bool>), Skip }
fn put_flag(m: &mut Mesh, name: &str, d: Domain, v: Vec<bool>) -> PyResult<()> { if v.iter().any(|x| *x) || m.attributes.contains_key(name) { m.set_attr(name, d, AttrData::Bool(v)).map_err(err)?; } Ok(()) }
fn flag_name(key: &str) -> Option<(&'static str, Domain)> {
    Some(match key { "v.select" => (".select_vert", Domain::Point), "v.hide" => (".hide_vert", Domain::Point), "e.select" => (".select_edge", Domain::Edge), "e.hide" => (".hide_edge", Domain::Edge), "e.use_seam" => ("uv_seam", Domain::Edge), "e.use_edge_sharp" => ("sharp_edge", Domain::Edge), "p.select" => (".select_poly", Domain::Face), "p.hide" => (".hide_poly", Domain::Face), "p.use_smooth" => ("sharp_face", Domain::Face), _ => return None })
}
fn take(m: &Bound<'_, PyAny>, key: &str, o: &Bound<'_, PyAny>) -> PyResult<Taken> {
    if flag_name(key).is_some() { return Ok(Taken::B(take_bool(o)?)); }
    Ok(match key {
        "v.co" => Taken::F(take_f32(o)?), "p.loop_total" => Taken::Skip, "e.vertices" | "l.vertex_index" | "l.edge_index" | "p.vertices" | "p.loop_start" | "p.material_index" => Taken::I(take_i32(o)?),
        k if k.starts_with("k.") => Taken::F(take_f32(o)?),
        k if k.starts_with("a.") => { let n = field(k); let m = get(m)?; match m.attr(n).map(|a| &a.data) { None => return Err(PyKeyError::new_err(format!("the mesh has no attribute '{n}'"))), Some(AttrData::Bool(_)) => Taken::B(take_bool(o)?), Some(AttrData::Int(_) | AttrData::ByteColor(_)) => Taken::I(take_i32(o)?), Some(AttrData::Str(_)) => return Err(PyTypeError::new_err("string attributes have no numeric array")), Some(_) => Taken::F(take_f32(o)?) } }
        _ => return Err(PyAttributeError::new_err(format!("foreach_set: '{}' is read-only or does not exist", field(key)))),
    })
}
fn assign(m: &mut Mesh, key: &str, v: Taken) -> PyResult<()> {
    if let (Some((name, d)), Taken::B(mut v)) = (flag_name(key), if let Taken::B(v) = &v { Taken::B(v.clone()) } else { Taken::Skip }) {
        want(v.len(), m.domain_len(d), key)?; if key == "p.use_smooth" { v.iter_mut().for_each(|x| *x = !*x); } return put_flag(m, name, d, v);
    }
    let index = |v: Vec<i32>| -> PyResult<Vec<u32>> { if let Some(x) = v.iter().find(|x| **x < 0) { return Err(PyValueError::new_err(format!("index {x} is negative"))); } Ok(v.into_iter().map(|x| x as u32).collect()) };
    match (key, v) {
        (_, Taken::Skip) => {}
        ("v.co", Taken::F(v)) => { want(v.len(), m.positions.len() * 3, key)?; vf_mut(&mut m.positions).copy_from_slice(&v); }
        ("p.material_index", Taken::I(v)) => { want(v.len(), m.faces_len(), key)?; m.set_attr("material_index", Domain::Face, AttrData::Int(v)).map_err(err)?; }
        ("e.vertices", Taken::I(v)) => { want(v.len(), m.edges.len() * 2, key)?; m.edges = index(v)?.as_chunks::<2>().0.to_vec(); }
        ("l.vertex_index" | "p.vertices", Taken::I(v)) => { want(v.len(), m.corners_len(), key)?; m.corner_vert = index(v)?; }
        ("l.edge_index", Taken::I(v)) => { want(v.len(), m.corners_len(), key)?; m.corner_edge = index(v)?; }
        ("p.loop_start", Taken::I(v)) => { want(v.len(), m.faces_len(), key)?; let n = v.len(); m.face_offsets[..n].copy_from_slice(&index(v)?); if let Some(l) = m.face_offsets.last_mut() { *l = m.corner_vert.len() as u32; } }
        (k, Taken::F(v)) if k.starts_with("k.") => {
            let n = field(k); want(v.len(), m.verts_len() * 3, key)?; let ks = m.shape_keys.as_mut().ok_or_else(|| PyKeyError::new_err("the mesh has no shape keys"))?;
            let i = ks.keys.iter().position(|x| x.name == n).ok_or_else(|| PyKeyError::new_err(format!("the mesh has no shape key '{n}'")))?; ks.keys[i].positions = to_v3(&v); if i == 0 { m.positions = ks.keys[0].positions.clone(); }
        }
        (k, v) => {
            let n = field(k); let a = m.attributes.get(n).ok_or_else(|| PyKeyError::new_err(format!("the mesh has no attribute '{n}'")))?; let dom = a.domain; let count = m.domain_len(dom); let c = |w: usize, got: usize| want(got, count * w, key);
            let data = match (&a.data, v) {
                (AttrData::Bool(_), Taken::B(v)) => { c(1, v.len())?; AttrData::Bool(v) } (AttrData::Int(_), Taken::I(v)) => { c(1, v.len())?; AttrData::Int(v) } (AttrData::Float(_), Taken::F(v)) => { c(1, v.len())?; AttrData::Float(v) }
                (AttrData::Float2(_), Taken::F(v)) => { c(2, v.len())?; AttrData::Float2(v.as_chunks::<2>().0.iter().map(|c| Vec2::from_array(*c)).collect()) } (AttrData::Float3(_), Taken::F(v)) => { c(3, v.len())?; AttrData::Float3(to_v3(&v)) }
                (AttrData::Color(_), Taken::F(v)) => { c(4, v.len())?; AttrData::Color(v.as_chunks::<4>().0.to_vec()) } (AttrData::Quat(_), Taken::F(v)) => { c(4, v.len())?; AttrData::Quat(v.as_chunks::<4>().0.to_vec()) }
                (AttrData::ByteColor(_), Taken::I(v)) => { c(4, v.len())?; AttrData::ByteColor(v.as_chunks::<4>().0.iter().map(|c| c.map(|x| x.clamp(0, 255) as u8)).collect()) }
                _ => return Err(PyTypeError::new_err(format!("attribute '{n}' takes another type"))),
            };
            m.set_attr(n, dom, data).map_err(err)?;
        }
    }
    Ok(())
}
fn vf_mut(v: &mut [Vec3]) -> &mut [f32] { bytemuck::cast_slice_mut(v) }
/// Copies into an existing numpy array of the same type and size; false if it needs a conversion.
fn copy_into<T: numpy::Element + Copy>(v: &[T], out: &Bound<'_, PyAny>, key: &str) -> PyResult<bool> {
    let Ok(a) = out.cast::<PyArrayDyn<T>>() else { return Ok(false) };
    if a.len() != v.len() { return Err(PyRuntimeError::new_err(format!("foreach_get(\"{}\"): the sequence has {} items, {} needed", field(key), a.len(), v.len()))); }
    let mut w = a.try_readwrite().map_err(|e| PyValueError::new_err(e.to_string()))?;
    match w.as_slice_mut() { Ok(s) => { s.copy_from_slice(v); Ok(true) } Err(_) => Ok(false) }
}
pub fn array<'p>(py: Python<'p>, f: Flat<'_>) -> Bound<'p, PyAny> { match f { Flat::F(v) => v.into_owned().into_pyarray(py).into_any(), Flat::I(v) => v.into_owned().into_pyarray(py).into_any(), Flat::B(v) => v.into_owned().into_pyarray(py).into_any(), Flat::U(v) => v.into_owned().into_pyarray(py).into_any() } }

#[pyfunction] fn mesh_array<'p>(py: Python<'p>, m: &Bound<'p, PyAny>, key: &str) -> PyResult<Bound<'p, PyAny>> { Ok(array(py, view(&*get(m)?, key)?)) }
#[pyfunction] fn mesh_assign(m: &Bound<'_, PyAny>, key: &str, v: &Bound<'_, PyAny>) -> PyResult<()> {
    // A contiguous float32 array of positions, the common case, is one memcpy.
    if key == "v.co" && let Ok(a) = v.extract::<PyReadonlyArrayDyn<'_, f32>>() && let Ok(s) = a.as_slice() { return edit(m, |m| { want(s.len(), m.positions.len() * 3, key)?; vf_mut(&mut m.positions).copy_from_slice(s); Ok(()) }); }
    let t = take(m, key, v)?; edit(m, |m| assign(m, key, t))
}
#[pyfunction] fn mesh_copy_into(m: &Bound<'_, PyAny>, key: &str, out: &Bound<'_, PyAny>) -> PyResult<bool> { let m = get(m)?; match view(&m, key)? { Flat::F(v) => copy_into(&v, out, key), Flat::I(v) => copy_into(&v, out, key), Flat::B(v) => copy_into(&v, out, key), Flat::U(v) => copy_into(&v, out, key) } }
/// Vertices, edges, faces, corners.
/// How many elements hold a named attribute; None when it is not there.
#[pyfunction] fn mesh_len(m: &Bound<'_, PyAny>, name: &str) -> PyResult<Option<usize>> { let m = get(m)?; Ok(m.attr(name).map(|a| m.domain_len(a.domain))) }
#[pyfunction] fn mesh_counts(m: &Bound<'_, PyAny>) -> PyResult<(usize, usize, usize, usize)> { let m = get(m)?; Ok((m.verts_len(), m.edges_len(), m.faces_len(), m.corners_len())) }

/// One element's value: a number, a bool or a tuple.
#[pyfunction] fn mesh_elem<'p>(py: Python<'p>, m: &Bound<'p, PyAny>, key: &str, i: usize, width: usize) -> PyResult<Bound<'p, PyAny>> {
    let m = get(m)?; let oob = || PyIndexError::new_err(format!("index {i} is out of range"));
    // Fields that are cheap for one element must not be computed for the whole mesh.
    if key.starts_with("p.") { if i >= m.faces_len() { return Err(oob()); } match key {
        "p.normal" => return Ok(PyTuple::new(py, m.face_normal(i).to_array())?.into_any()), "p.center" => return Ok(PyTuple::new(py, m.face_center(i).to_array())?.into_any()), "p.area" => return (m.face_area(i) as f32).into_bound_py_any(py), "p.vertices" => return Ok(PyTuple::new(py, m.face_verts(i))?.into_any()),
        "p.loop_start" => return m.face_offsets[i].into_bound_py_any(py), "p.loop_total" => return m.face(i).len().into_bound_py_any(py), "p.use_smooth" => return m.bools("sharp_face", Domain::Face).is_none_or(|v| !v[i]).into_bound_py_any(py), _ => {} } }
    macro_rules! g { ($v:expr) => {{ let v = $v.get(i * width..(i + 1) * width).ok_or_else(oob)?; if width == 1 { v[0].into_bound_py_any(py) } else { Ok(PyTuple::new(py, v.iter().copied())?.into_any()) } }} }
    match view(&m, key)? { Flat::F(v) => g!(v), Flat::I(v) => g!(v), Flat::B(v) => g!(v), Flat::U(v) => g!(v) }
}
#[pyfunction] fn mesh_set_elem(m: &Bound<'_, PyAny>, key: &str, i: usize, v: &Bound<'_, PyAny>) -> PyResult<()> {
    let f: Vec<f64> = if let Ok(x) = v.extract::<f64>() { vec![x] } else { crate::mu::floats(v)?.iter().map(|x| *x as f64).collect() };
    let oob = || PyIndexError::new_err(format!("index {i} is out of range")); let n = |k: usize| if f.len() == k { Ok(()) } else { Err(PyValueError::new_err(format!("expected {k} numbers, got {}", f.len()))) }; let g = |k: usize| f[k] as f32;
    n(match key { "v.co" => 3, "e.vertices" => 2, k if k.starts_with("k.") => 3, k if k.starts_with("a.") => f.len(), _ => 1 })?;
    edit(m, |m| {
        if let Some((name, d)) = flag_name(key) {
            let on = (f[0] != 0.0) != (key == "p.use_smooth"); let len = m.domain_len(d); if i >= len { return Err(oob()); } if !on && !m.attributes.contains_key(name) { return Ok(()); }
            let a = m.attributes.entry(name.into()).or_insert_with(|| Attribute { domain: d, data: AttrData::Bool(vec![false; len]) }); if let AttrData::Bool(v) = &mut a.data { v[i] = on; } return Ok(());
        }
        match key {
            "v.co" => *m.positions.get_mut(i).ok_or_else(oob)? = Vec3::new(g(0), g(1), g(2)),
            "p.material_index" => { let len = m.faces_len(); if i >= len { return Err(oob()); } let a = m.attributes.entry("material_index".into()).or_insert_with(|| Attribute { domain: Domain::Face, data: AttrData::Int(vec![0; len]) }); if let AttrData::Int(v) = &mut a.data { v[i] = f[0] as i32; } }
            "e.vertices" => *m.edges.get_mut(i).ok_or_else(oob)? = [f[0] as u32, f[1] as u32], "l.vertex_index" => *m.corner_vert.get_mut(i).ok_or_else(oob)? = f[0] as u32, "l.edge_index" => *m.corner_edge.get_mut(i).ok_or_else(oob)? = f[0] as u32,
            "p.loop_start" => { if i >= m.faces_len() { return Err(oob()); } m.face_offsets[i] = f[0] as u32; } "p.loop_total" => {}
            k if k.starts_with("k.") => { let name = field(k); let p = Vec3::new(g(0), g(1), g(2)); let (j, k) = m.shape_keys.as_mut().and_then(|k| k.keys.iter_mut().enumerate().find(|k| k.1.name == name)).ok_or_else(|| PyKeyError::new_err("no such shape key"))?; *k.positions.get_mut(i).ok_or_else(oob)? = p; if j == 0 { m.positions[i] = p; } }
            k if k.starts_with("a.") => {
                let name = field(k); let a = m.attributes.get_mut(name).ok_or_else(|| PyKeyError::new_err(format!("the mesh has no attribute '{name}'")))?;
                match &mut a.data {
                    AttrData::Bool(v) => { n(1)?; *v.get_mut(i).ok_or_else(oob)? = f[0] != 0.0 } AttrData::Int(v) => { n(1)?; *v.get_mut(i).ok_or_else(oob)? = f[0] as i32 } AttrData::Float(v) => { n(1)?; *v.get_mut(i).ok_or_else(oob)? = g(0) }
                    AttrData::Float2(v) => { n(2)?; *v.get_mut(i).ok_or_else(oob)? = Vec2::new(g(0), g(1)) } AttrData::Float3(v) => { n(3)?; *v.get_mut(i).ok_or_else(oob)? = Vec3::new(g(0), g(1), g(2)) } AttrData::Color(v) | AttrData::Quat(v) => { n(4)?; *v.get_mut(i).ok_or_else(oob)? = [g(0), g(1), g(2), g(3)] }
                    AttrData::ByteColor(v) => { n(4)?; *v.get_mut(i).ok_or_else(oob)? = [0, 1, 2, 3].map(|k| g(k).clamp(0.0, 255.0) as u8) } AttrData::Str(_) => return Err(PyTypeError::new_err("string attributes are not numbers")),
                }
            }
            _ => return Err(PyAttributeError::new_err(format!("'{}' is read-only or does not exist", field(key)))),
        }
        Ok(())
    })
}

/// Blender's order: the given edges first, then each face's from its closing edge on, low vertex first.
fn order_edges(m: &mut Mesh, given: usize) {
    let mut to = vec![u32::MAX; m.edges.len()]; let mut edges = Vec::with_capacity(m.edges.len()); let mut put = |e: usize, edges: &mut Vec<[u32; 2]>| if to[e] == u32::MAX { to[e] = edges.len() as u32; let [a, b] = m.edges[e]; edges.push([a.min(b), a.max(b)]); };
    for e in 0..given.min(m.edges.len()) { put(e, &mut edges); } for w in m.face_offsets.windows(2) { let r = w[0] as usize..w[1] as usize; if let Some(&l) = m.corner_edge[r.clone()].last() { put(l as usize, &mut edges); } for &e in &m.corner_edge[r] { put(e as usize, &mut edges); } }
    for e in &mut m.corner_edge { *e = to[*e as usize]; } m.edges = edges;
}
/// Fills a mesh from vertices (n x 3), loose edges (n x 2) and polygons (lists of indices, or an n x k array).
#[pyfunction]
#[pyo3(signature = (m, verts, edges=None, faces=None))]
pub fn mesh_from_pydata(m: &Bound<'_, PyAny>, verts: &Bound<'_, PyAny>, edges: Option<&Bound<'_, PyAny>>, faces: Option<&Bound<'_, PyAny>>) -> PyResult<()> {
    let p = if verts.len()? == 0 { vec![] } else { take_f32(verts)? }; if p.len() % 3 != 0 { return Err(PyValueError::new_err(format!("from_pydata: vertices need 3 numbers each; got {} numbers in all", p.len()))); }
    let e = match edges { Some(e) if e.len()? > 0 => { let v = take_u32(e)?; if v.len() % 2 != 0 { return Err(PyValueError::new_err("from_pydata: edges need 2 indices each")); } v.as_chunks::<2>().0.to_vec() } _ => vec![] };
    let mut off = vec![0u32]; let mut cv: Vec<u32> = vec![];
    if let Some(f) = faces {
        if !f.is_instance_of::<pyo3::types::PyList>() && !f.is_instance_of::<pyo3::types::PyTuple>() && let Ok(a) = f.cast::<numpy::PyUntypedArray>() && a.ndim() == 2 { let (n, k) = (a.shape()[0], a.shape()[1]); cv = take_u32(f)?; off = (0..=n).map(|i| (i * k) as u32).collect(); }
        else { for x in f.try_iter()? { let x = x?; match x.extract::<Vec<u32>>() { Ok(v) => cv.extend(v), Err(_) => cv.extend(take_u32(&x)?) } off.push(cv.len() as u32); } }
    }
    let mut built = Mesh::from_polygons("", to_v3(&p), &e, off.windows(2).map(|w| &cv[w[0] as usize..w[1] as usize])).map_err(err)?; if !cv.is_empty() { order_edges(&mut built, e.len()); }
    edit(m, |m| {
        if m.verts_len() + m.faces_len() > 0 { let mut b = built; b.materials.clone_from(&m.materials); m.append(&b); return Ok(()); }
        m.positions = built.positions; m.edges = built.edges; m.face_offsets = built.face_offsets; m.corner_vert = built.corner_vert; m.corner_edge = built.corner_edge;
        for u in m.uv_maps.clone() { m.set_uv(&u, vec![]).map_err(err)?; } Ok(())
    })
}
/// Adds blank elements, as `vertices.add(n)`.
#[pyfunction] fn mesh_grow(m: &Bound<'_, PyAny>, domain: &str, n: usize) -> PyResult<()> {
    let d = parse_domain(domain)?;
    edit(m, |m| {
        match d {
            Domain::Point => m.positions.resize(m.positions.len() + n, Vec3::ZERO), Domain::Edge => m.edges.resize(m.edges.len() + n, [0, 0]), Domain::Corner => { let k = m.corner_vert.len() + n; m.corner_vert.resize(k, 0); m.corner_edge.resize(k, 0); }
            Domain::Face => { if m.face_offsets.is_empty() { m.face_offsets.push(0); } let end = m.corner_vert.len() as u32; let k = m.face_offsets.len() + n; m.face_offsets.resize(k, end); }
        }
        let len = m.domain_len(d); for a in m.attributes.values_mut().filter(|a| a.domain == d) { a.data.resize(len); }
        if d == Domain::Point { if !m.weights.is_empty() { m.weights.resize(len, Default::default()); } if let Some(k) = &mut m.shape_keys { for k in &mut k.keys { k.positions.resize(len, Vec3::ZERO); } } } Ok(())
    })
}
pub fn parse_domain(s: &str) -> PyResult<Domain> { Ok(match s { "POINT" => Domain::Point, "EDGE" => Domain::Edge, "FACE" => Domain::Face, "CORNER" => Domain::Corner, _ => return Err(PyValueError::new_err(format!("domain '{s}' is not one of POINT, EDGE, FACE, CORNER"))) }) }
pub fn domain_name(d: Domain) -> &'static str { match d { Domain::Point => "POINT", Domain::Edge => "EDGE", Domain::Face => "FACE", Domain::Corner => "CORNER" } }
fn type_name(d: &AttrData) -> &'static str { match d { AttrData::Bool(_) => "BOOLEAN", AttrData::Int(_) => "INT", AttrData::Float(_) => "FLOAT", AttrData::Float2(_) => "FLOAT2", AttrData::Float3(_) => "FLOAT_VECTOR", AttrData::Color(_) => "FLOAT_COLOR", AttrData::ByteColor(_) => "BYTE_COLOR", AttrData::Quat(_) => "QUATERNION", AttrData::Str(_) => "STRING" } }
/// (name, type, domain) of every stored attribute.
#[pyfunction] fn mesh_attributes(m: &Bound<'_, PyAny>) -> PyResult<Vec<(String, &'static str, &'static str)>> { Ok(get(m)?.attributes.iter().map(|(n, a)| (n.clone(), type_name(&a.data), domain_name(a.domain))).collect()) }
/// Adds an attribute (its values zero); returns the name it got, unique unless `exact`.
#[pyfunction]
#[pyo3(signature = (m, name, kind, domain, exact=false))]
fn mesh_add_attribute(m: &Bound<'_, PyAny>, name: &str, kind: &str, domain: &str, exact: bool) -> PyResult<String> {
    let d = parse_domain(domain)?;
    edit(m, |m| {
        let n = m.domain_len(d); let name = if exact { name.to_string() } else { unique_name(name, |s| m.attributes.contains_key(s)) };
        if kind == "FLOAT2" && d == Domain::Corner { m.set_uv(&name, vec![]).map_err(err)?; return Ok(name); }
        let data = match kind { "BOOLEAN" => AttrData::Bool(vec![false; n]), "INT" | "INT8" => AttrData::Int(vec![0; n]), "FLOAT" => AttrData::Float(vec![0.0; n]), "FLOAT2" => AttrData::Float2(vec![Vec2::ZERO; n]), "FLOAT_VECTOR" => AttrData::Float3(vec![Vec3::ZERO; n]), "FLOAT_COLOR" => AttrData::Color(vec![[0.0; 4]; n]), "BYTE_COLOR" => AttrData::ByteColor(vec![[0; 4]; n]), "QUATERNION" => AttrData::Quat(vec![[1.0, 0.0, 0.0, 0.0]; n]), "STRING" => AttrData::Str(vec![String::new(); n]), k => return Err(PyValueError::new_err(format!("attribute type '{k}' is not one of FLOAT, INT, FLOAT_VECTOR, FLOAT_COLOR, BYTE_COLOR, STRING, BOOLEAN, FLOAT2, QUATERNION"))) };
        m.set_attr(&name, d, data).map_err(err)?; Ok(name)
    })
}
#[pyfunction] fn mesh_remove_attribute(m: &Bound<'_, PyAny>, name: &str) -> PyResult<bool> {
    edit(m, |m| {
        let had = m.attributes.shift_remove(name).is_some();
        if let Some(i) = m.uv_maps.iter().position(|u| u == name) { m.uv_maps.remove(i); let last = m.uv_maps.len().saturating_sub(1); m.active_uv = m.active_uv.min(last); m.active_render_uv = m.active_render_uv.min(last); }
        if m.active_color.as_deref() == Some(name) { m.active_color = None; } Ok(had)
    })
}
#[pyfunction] fn mesh_rename_attribute(m: &Bound<'_, PyAny>, name: &str, to: &str) -> PyResult<String> {
    edit(m, |m| {
        let to = unique_name(to, |s| s != name && m.attributes.contains_key(s)); if to == name { return Ok(to); }
        let (i, _, a) = m.attributes.shift_remove_full(name).ok_or_else(|| PyKeyError::new_err(name.to_string()))?; m.attributes.shift_insert(i, to.clone(), a);
        for u in &mut m.uv_maps { if u == name { u.clone_from(&to); } } if m.active_color.as_deref() == Some(name) { m.active_color = Some(to.clone()); } Ok(to)
    })
}
/// UV map names, active index, index used for rendering.
#[pyfunction] fn mesh_uvs(m: &Bound<'_, PyAny>) -> PyResult<(Vec<String>, usize, usize)> { let m = get(m)?; Ok((m.uv_maps.clone(), m.active_uv, m.active_render_uv)) }
#[pyfunction]
#[pyo3(signature = (m, active=None, render=None))]
fn mesh_set_active_uv(m: &Bound<'_, PyAny>, active: Option<usize>, render: Option<usize>) -> PyResult<()> { edit(m, |m| { if let Some(a) = active { m.active_uv = a; } if let Some(r) = render { m.active_render_uv = r; } Ok(()) }) }
#[pyfunction]
#[pyo3(signature = (m, set=None))]
fn mesh_active_color(m: &Bound<'_, PyAny>, set: Option<String>) -> PyResult<Option<String>> { if set.is_some() { edit(m, |m| { m.active_color = set.filter(|s| !s.is_empty()); Ok(()) })?; } Ok(get(m)?.active_color.clone()) }
/// Material slots of a mesh or curve as handles; pass a list to replace them.
#[pyfunction]
#[pyo3(signature = (m, set=None))]
fn material_slots(m: &Bound<'_, PyAny>, set: Option<Vec<Option<i64>>>) -> PyResult<Vec<Option<i64>>> {
    let set = set.map(|s| s.into_iter().map(|h| h.map(|h| match data_ref(h)? { DataRef::Material(i) => Ok(i), _ => Err(PyTypeError::new_err("expected a material")) }).transpose()).collect::<PyResult<Vec<_>>>()).transpose()?;
    let list = |v: &[Option<Id<Material>>]| v.iter().map(|x| x.map(|i| handle(DataRef::Material(i)))).collect::<Vec<_>>();
    if let Ok(s) = m.cast::<Struct>() && let Some(DataRef::Curve(c)) = s.get().id {
        let mut st = s.get().doc.get().write(); s.get().check(&st)?; let c = st.doc.curves.get_mut(c).ok_or_else(|| PyReferenceError::new_err("the curve has been removed"))?; if let Some(v) = set { c.materials = v; }
        return Ok(list(&c.materials));
    }
    if let Ok(s) = m.cast::<Struct>() && let Some(DataRef::Block(c)) = s.get().id {
        let mut st = s.get().doc.get().write(); s.get().check(&st)?; let c = st.doc.blocks.get_mut(c).ok_or_else(|| PyReferenceError::new_err("this data has been removed"))?; if let Some(v) = set { c.materials = v; }
        return Ok(list(&c.materials));
    }
    if let Some(v) = set { edit(m, |m| { m.materials = v; Ok(()) })?; }
    Ok(list(&get(m)?.materials))
}
/// Edges as the faces need them: rebuilt when asked, or when the stored ones do not fit.
#[pyfunction] fn mesh_update(m: &Bound<'_, PyAny>, edges: bool) -> PyResult<()> {
    let s = get(m)?;
    if s.face_offsets.windows(2).any(|w| w[0] > w[1]) || s.face_offsets.last().is_some_and(|l| *l as usize > s.corner_vert.len()) { return Err(PyValueError::new_err("the polygons' loop_start values are not in order or run past the loops")); }
    if let Some(v) = s.corner_vert.iter().find(|v| **v as usize >= s.verts_len()) { return Err(PyValueError::new_err(format!("a loop uses vertex {v}, but there are {}", s.verts_len()))); }
    let broken = s.corner_edge.len() != s.corners_len() || (0..s.faces_len()).any(|f| { let r = s.face(f); r.clone().any(|c| { let (a, b) = (s.corner_vert[c], s.corner_vert[if c + 1 == r.end { r.start } else { c + 1 }]); s.edges.get(s.corner_edge[c] as usize).is_none_or(|e| *e != [a, b] && *e != [b, a]) }) });
    drop(s); if edges || broken { edit(m, |m| { m.rebuild_edges(); Ok(()) })?; } Ok(())
}
/// What is wrong with the mesh, or None.
#[pyfunction] fn mesh_validate(m: &Bound<'_, PyAny>) -> PyResult<Option<String>> { Ok(get(m)?.validate().err().map(|e| e.to_string())) }
#[pyfunction] fn mesh_clear(m: &Bound<'_, PyAny>) -> PyResult<()> { edit(m, |m| { *m = Mesh { name: std::mem::take(&mut m.name), materials: std::mem::take(&mut m.materials), custom: std::mem::take(&mut m.custom), face_offsets: vec![0], ..Default::default() }; Ok(()) }) }
/// Replaces the contents of `m` with those of `other`, keeping its name.
#[pyfunction]
#[pyo3(signature = (m, other, keep_materials=false))]
fn mesh_replace(m: &Bound<'_, PyAny>, other: &Bound<'_, PyAny>, keep_materials: bool) -> PyResult<()> { let o = get(other)?; edit(m, |m| { let name = std::mem::take(&mut m.name); let mats = std::mem::take(&mut m.materials); *m = (*o).clone(); m.name = name; if keep_materials { m.materials = mats; } Ok(()) }) }
#[pyfunction] fn mesh_transform(m: &Bound<'_, PyAny>, matrix: &Bound<'_, PyAny>) -> PyResult<()> { let f = mat4(matrix)?; edit(m, |m| { m.transform(&f); Ok(()) }) }
#[pyfunction]
#[pyo3(signature = (m, which=None))]
fn mesh_flip(m: &Bound<'_, PyAny>, which: Option<&Bound<'_, PyAny>>) -> PyResult<()> { let w = which.map(take_bool).transpose()?; edit(m, |m| { if w.as_ref().is_some_and(|w| w.len() != m.faces_len()) { return Err(PyValueError::new_err("the mask needs one value a face")); } m.flip_faces(w.as_deref()); Ok(()) }) }
/// Volume, area and bounds (None for a mesh without vertices).
#[pyfunction] #[allow(clippy::type_complexity)] fn mesh_measure(m: &Bound<'_, PyAny>) -> PyResult<(f64, f64, Option<([f32; 3], [f32; 3])>)> { let m = get(m)?; Ok((m.volume(), m.area(), m.bounds().map(|(a, b)| (a.to_array(), b.to_array())))) }
pub fn mat4(o: &Bound<'_, PyAny>) -> PyResult<Mat4> { let f = if let Ok(m) = o.cast::<crate::mu::Matrix>() { m.get().core.get(o.py())?.to_vec() } else { take_f32(o)? }; if f.len() != 16 { return Err(PyValueError::new_err("expected a 4x4 matrix")); } Ok(Mat4::from_cols_array(&std::array::from_fn(|i| f[i])).transpose()) }

// ---- vertex groups ----
#[pyfunction] fn group_names(m: &Bound<'_, PyAny>) -> PyResult<Vec<String>> { Ok(get(m)?.vertex_groups.clone()) }
#[pyfunction] fn group_rename(m: &Bound<'_, PyAny>, i: usize, to: &str) -> PyResult<String> { edit(m, |m| { let n = unique_name(to, |s| m.vertex_groups.iter().enumerate().any(|g| g.0 != i && g.1 == s)); *m.vertex_groups.get_mut(i).ok_or_else(|| PyIndexError::new_err("no such vertex group"))? = n.clone(); Ok(n) }) }
#[pyfunction] fn group_new(m: &Bound<'_, PyAny>, name: &str) -> PyResult<(usize, String)> { edit(m, |m| { let n = unique_name(name, |s| m.vertex_groups.iter().any(|g| g == s)); m.vertex_groups.push(n.clone()); Ok((m.vertex_groups.len() - 1, n)) }) }
#[pyfunction] fn group_remove(m: &Bound<'_, PyAny>, i: usize) -> PyResult<()> { edit(m, |m| { if i >= m.vertex_groups.len() { return Err(PyIndexError::new_err("no such vertex group")); } m.vertex_groups.remove(i); for w in &mut m.weights { w.retain(|x| x.0 as usize != i); for x in w.iter_mut() { if x.0 as usize > i { x.0 -= 1; } } } Ok(()) }) }
/// `mode`: REPLACE ADD SUBTRACT; REMOVE takes the vertices out. `weights` is one number or one a vertex.
#[pyfunction] fn group_assign(m: &Bound<'_, PyAny>, group: usize, verts: &Bound<'_, PyAny>, weights: &Bound<'_, PyAny>, mode: &str) -> PyResult<()> {
    if !["REPLACE", "ADD", "SUBTRACT", "REMOVE"].contains(&mode) { return Err(PyTypeError::new_err(format!("mode '{mode}' is not one of REPLACE, ADD, SUBTRACT"))); }
    let v = take_i32(verts)?; let w = if let Ok(x) = weights.extract::<f64>() { vec![x as f32] } else { take_f32(weights)? }; if w.len() != 1 && w.len() != v.len() { return Err(PyValueError::new_err(format!("{} weights for {} vertices", w.len(), v.len()))); }
    edit(m, |m| {
        if group >= m.vertex_groups.len() { return Err(PyIndexError::new_err("no such vertex group")); } if m.weights.is_empty() { m.weights.resize(m.positions.len(), Default::default()); } let g = group as u16;
        for (k, &i) in v.iter().enumerate() {
            let Some(list) = usize::try_from(i).ok().and_then(|i| m.weights.get_mut(i)) else { continue }; let x = w[if w.len() == 1 { 0 } else { k }]; let at = list.iter().position(|y| y.0 == g);
            match (mode, at) {
                ("REMOVE", Some(p)) => { list.remove(p); } ("SUBTRACT", Some(p)) => { list[p].1 -= x; if list[p].1 <= 0.0 { list.remove(p); } } ("ADD", Some(p)) => list[p].1 = (list[p].1 + x).min(1.0), ("REPLACE", Some(p)) => list[p].1 = x.clamp(0.0, 1.0),
                ("ADD" | "REPLACE", None) => list.push((g, x.clamp(0.0, 1.0))), _ => {}
            }
        }
        Ok(())
    })
}
#[pyfunction] fn vert_groups(m: &Bound<'_, PyAny>, v: usize) -> PyResult<Vec<(u16, f32)>> { let m = get(m)?; if v >= m.verts_len() { return Err(PyIndexError::new_err("vertex index out of range")); } Ok(m.weights.get(v).map(|w| w.to_vec()).unwrap_or_default()) }
/// Weights of one group (0 where absent), or vertices x groups for all; with `mark`, -1 where a vertex is not in the group.
#[pyfunction]
#[pyo3(signature = (m, group=None, mark=false))]
fn weights_array<'p>(py: Python<'p>, m: &Bound<'p, PyAny>, group: Option<usize>, mark: bool) -> PyResult<Bound<'p, PyAny>> {
    let m = get(m)?; let n = m.verts_len(); let none = if mark { -1.0f32 } else { 0.0 };
    if let Some(g) = group { let mut o = vec![none; n]; for (o, w) in o.iter_mut().zip(&m.weights) { if let Some(x) = w.iter().find(|x| x.0 as usize == g) { *o = x.1; } } return Ok(o.into_pyarray(py).into_any()); }
    let k = m.vertex_groups.len(); let mut o = vec![none; n * k]; for (i, w) in m.weights.iter().enumerate() { for x in w { o[i * k + x.0 as usize] = x.1; } } Ok(o.into_pyarray(py).reshape([n, k])?.into_any())
}
/// Sets all weights from a vertices x groups array; zeros are left out.
#[pyfunction] fn set_weights(m: &Bound<'_, PyAny>, names: Vec<String>, w: &Bound<'_, PyAny>) -> PyResult<()> {
    let f = take_f32(w)?;
    edit(m, |m| { let k = names.len(); if f.len() != k * m.verts_len() { return Err(PyValueError::new_err(format!("{} weights for {} vertices and {k} groups", f.len(), m.verts_len()))); } m.weights = if k == 0 { vec![] } else { f.chunks(k).map(|r| r.iter().enumerate().filter(|x| *x.1 > 0.0).map(|(i, x)| (i as u16, *x)).collect()).collect() }; m.vertex_groups = names; Ok(()) })
}

// ---- shape keys ----
#[pyfunction] fn key_names(m: &Bound<'_, PyAny>) -> PyResult<Option<Vec<String>>> { Ok(get(m)?.shape_keys.as_ref().map(|k| k.keys.iter().map(|k| k.name.clone()).collect())) }
#[pyfunction] fn key_add(m: &Bound<'_, PyAny>, name: &str, from_mix: bool) -> PyResult<String> {
    edit(m, |m| {
        let first = m.shape_keys.as_ref().and_then(|k| k.keys.first()).map(|k| k.positions.clone()); let pos = match first { Some(_) if from_mix => xen_anim::mix_shape_keys(m), Some(p) => p, None => m.positions.clone() };
        let k = m.shape_keys.get_or_insert_with(|| ShapeKeys { relative: true, ..Default::default() }); let base = if !name.is_empty() { name.to_string() } else if k.keys.is_empty() { "Basis".into() } else { format!("Key {}", k.keys.len()) }; let n = unique_name(&base, |s| k.keys.iter().any(|k| k.name == s));
        k.keys.push(ShapeKey { name: n.clone(), value: 1.0, slider_min: 0.0, slider_max: 1.0, mute: false, relative_to: 0, vertex_group: String::new(), positions: pos }); Ok(n)
    })
}
#[pyfunction] fn key_remove(m: &Bound<'_, PyAny>, name: &str) -> PyResult<()> {
    edit(m, |m| {
        let k = m.shape_keys.as_mut().ok_or_else(|| PyRuntimeError::new_err("the mesh has no shape keys"))?; let i = k.keys.iter().position(|k| k.name == name).ok_or_else(|| PyRuntimeError::new_err(format!("shape key '{name}' not found")))?; k.keys.remove(i);
        for x in &mut k.keys { if x.relative_to == i { x.relative_to = 0; } else if x.relative_to > i { x.relative_to -= 1; } } if k.keys.is_empty() { m.shape_keys = None; } else if i == 0 { m.positions = k.keys[0].positions.clone(); } Ok(())
    })
}
#[pyfunction] fn key_clear(m: &Bound<'_, PyAny>) -> PyResult<()> { edit(m, |m| { m.shape_keys = None; Ok(()) }) }
#[pyfunction] fn key_rename(m: &Bound<'_, PyAny>, name: &str, to: &str) -> PyResult<String> { edit(m, |m| { let k = m.shape_keys.as_mut().ok_or_else(|| PyKeyError::new_err("no shape keys"))?; let to = unique_name(to, |s| s != name && k.keys.iter().any(|k| k.name == s)); k.keys.iter_mut().find(|k| k.name == name).ok_or_else(|| PyKeyError::new_err(name.to_string()))?.name = to.clone(); Ok(to) }) }

#[pymethods]
impl MeshData {
    #[new]
    #[pyo3(signature = (verts=None, faces=None, edges=None, name=""))]
    fn new(py: Python<'_>, verts: Option<&Bound<'_, PyAny>>, faces: Option<&Bound<'_, PyAny>>, edges: Option<&Bound<'_, PyAny>>, name: &str) -> PyResult<Self> {
        let me = Self::wrap(Mesh { name: name.into(), face_offsets: vec![0], ..Default::default() }); let Some(v) = verts else { return Ok(me) };
        let b = Bound::new(py, me)?; mesh_from_pydata(b.as_any(), v, edges, faces)?; let m = lock(&b.get().m).clone(); Ok(Self { m: Mutex::new(m) })
    }
    fn _get_name(&self) -> String { lock(&self.m).name.clone() }
    fn _set_name(&self, n: &str) { Arc::make_mut(&mut lock(&self.m)).name = n.into(); }
    /// The contents of any mesh; shared until one side changes.
    #[staticmethod] fn _of(m: &Bound<'_, PyAny>) -> PyResult<Self> { Ok(Self { m: Mutex::new(get(m)?) }) }
    fn _append(&self, o: &Bound<'_, PyAny>) -> PyResult<()> { let o = get(o)?; Arc::make_mut(&mut lock(&self.m)).append(&o); Ok(()) }
    fn _same(&self, o: &Bound<'_, PyAny>) -> PyResult<bool> { let o = get(o)?; Ok(*lock(&self.m) == o) }
}

pub fn register(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<MeshData>()?;
    macro_rules! f { ($($n:ident)*) => { $(m.add_function(wrap_pyfunction!($n, m)?)?;)* } }
    f!(mesh_array mesh_assign mesh_copy_into mesh_counts mesh_len mesh_elem mesh_set_elem mesh_from_pydata mesh_grow mesh_attributes mesh_add_attribute mesh_remove_attribute mesh_rename_attribute mesh_uvs mesh_set_active_uv mesh_active_color material_slots mesh_update mesh_validate mesh_clear mesh_replace mesh_transform mesh_flip mesh_measure
        group_names group_rename group_new group_remove group_assign vert_groups weights_array set_weights key_names key_add key_remove key_clear key_rename);
    Ok(())
}

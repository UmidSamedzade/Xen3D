//! Lattices, metaballs, volumes, point clouds and textures for `bpy`. A lattice and a point cloud are edited as meshes of vertices only.
use crate::doc::*;
use numpy::{IntoPyArray, PyReadonlyArrayDyn};
use pyo3::{exceptions::*, prelude::*};
use std::sync::Arc;
use xen_core::*;

/// Where a lattice's undeformed points stand among the attributes of its mesh form.
pub const REST: &str = ".rest";
fn gone() -> PyErr { PyReferenceError::new_err("this data has been removed") }
/// The mesh form of a block. None: it has none.
pub fn as_mesh(b: &Block) -> Option<Arc<Mesh>> {
    match &b.data {
        BlockData::Points(m) => Some(m.clone()),
        BlockData::Lattice(l) => {
            let mut m = Mesh { name: b.name.clone(), positions: l.points.clone(), face_offsets: vec![0], shape_keys: l.shape_keys.clone(), vertex_groups: l.weights.keys().cloned().collect(), ..Default::default() }; m.attributes.insert(REST.into(), Attribute { domain: Domain::Point, data: AttrData::Float3(l.rest.clone()) });
            if let Some(PropValue::Floats(v)) = b.props.values.get(".select") && v.len() == m.positions.len() { m.attributes.insert(".select_vert".into(), Attribute { domain: Domain::Point, data: AttrData::Bool(v.iter().map(|x| *x != 0.0).collect()) }); }
            if let Some(PropValue::Floats(v)) = b.props.values.get(".soft") && v.len() == m.positions.len() { m.attributes.insert("weight_softbody".into(), Attribute { domain: Domain::Point, data: AttrData::Float(v.iter().map(|x| *x as f32).collect()) }); }
            if !l.weights.is_empty() { m.weights = (0..m.positions.len()).map(|i| l.weights.values().enumerate().filter_map(|(g, w)| w.get(i).filter(|w| **w != 0.0).map(|w| (g as u16, *w))).collect()).collect(); } Some(Arc::new(m))
        }
        _ => None,
    }
}
/// Changes a block through its mesh form.
pub fn edit<T>(b: &mut Block, f: impl FnOnce(&mut Mesh) -> PyResult<T>) -> PyResult<T> {
    if let BlockData::Points(m) = &mut b.data { return f(Arc::make_mut(m)); }
    let mut m = as_mesh(b).map(Arc::unwrap_or_clone).ok_or_else(|| PyTypeError::new_err(format!("a {} has no points", b.kind)))?; let r = f(&mut m)?; if let Some(v) = m.bools(".select_vert", Domain::Point) { b.props.set_raw(".select", PropValue::Floats(v.iter().map(|x| *x as u8 as f64).collect())); } if let Some(v) = m.floats("weight_softbody", Domain::Point) { b.props.set_raw(".soft", PropValue::Floats(v.iter().map(|x| *x as f64).collect())); }
    let BlockData::Lattice(l) = &mut b.data else { return Ok(r) }; if m.positions.len() != l.rest.len() { return Err(PyRuntimeError::new_err("the points of a lattice are set by points_u, points_v and points_w")); }
    if let Some(Attribute { data: AttrData::Float3(v), .. }) = m.attributes.shift_remove(REST) { l.rest = v; } let n = m.positions.len(); l.points = m.positions; l.shape_keys = m.shape_keys;
    l.weights = m.vertex_groups.iter().enumerate().map(|(g, k)| (k.clone(), (0..n).map(|i| m.weights.get(i).and_then(|w| w.iter().find(|x| x.0 as usize == g)).map_or(0.0, |x| x.1)).collect())).collect(); Ok(r)
}
fn read<T>(s: &Bound<'_, Struct>, f: impl FnOnce(&Block) -> PyResult<T>) -> PyResult<T> { let s = s.get(); let st = s.doc.get().read(); s.check(&st)?; match s.id { Some(DataRef::Block(i)) => f(st.doc.blocks.get(i).ok_or_else(gone)?), _ => Err(PyTypeError::new_err("expected a lattice, metaball, volume, point cloud or texture")) } }
fn write<T>(s: &Bound<'_, Struct>, f: impl FnOnce(&mut Block) -> PyResult<T>) -> PyResult<T> { let s = s.get(); let mut st = s.doc.get().write(); s.check(&st)?; match s.id { Some(DataRef::Block(i)) => f(st.doc.blocks.get_mut(i).ok_or_else(gone)?), _ => Err(PyTypeError::new_err("expected a lattice, metaball, volume, point cloud or texture")) } }

/// Points along each axis. New numbers lay the points out anew; `keep`, for a lattice in use: over -0.5 to 0.5, bent as the old lattice bends what lies there.
#[pyfunction]
#[pyo3(signature = (l, dims=None, keep=false))]
fn lattice_dims(l: &Bound<'_, Struct>, dims: Option<[u32; 3]>, keep: bool) -> PyResult<[u32; 3]> {
    if let Some(d) = dims { write(l, |b| {
        let mut old = b.clone(); for a in ["u", "v", "w"] { old.props.set_raw(&format!("interpolation_type_{a}"), "KEY_LINEAR"); } let BlockData::Lattice(l) = &mut b.data else { return Err(PyTypeError::new_err("expected a lattice")) }; if d == l.dims { return Ok(()); } if !keep { *l = Lattice::spread(d); return Ok(()); }
        let c = xen_modify::fields::Cage::new(&old, &l.points, None, Mat4::IDENTITY).map_err(err)?; *l = Lattice::grid(d.map(|d| d.clamp(1, 64))); for p in &mut l.points { *p = c.bend(*p, 1.0); } Ok(())
    })?; }
    read(l, |b| match &b.data { BlockData::Lattice(l) => Ok(l.dims), _ => Err(PyTypeError::new_err("expected a lattice")) })
}
fn balls(b: &mut Block) -> PyResult<&mut Vec<MetaElement>> { match &mut b.data { BlockData::Meta(v) => Ok(v), _ => Err(PyTypeError::new_err("expected a metaball")) } }
#[pyfunction] fn meta_len(m: &Bound<'_, Struct>) -> PyResult<usize> { read(m, |b| match &b.data { BlockData::Meta(v) => Ok(v.len()), _ => Err(PyTypeError::new_err("expected a metaball")) }) }
#[pyfunction] fn meta_new(m: &Bound<'_, Struct>, kind: &str) -> PyResult<usize> { write(m, |b| { let v = balls(b)?; let size = if kind == "ELLIPSOID" { Vec3::new(1.2, 0.8, 1.0) } else { Vec3::ONE }; v.push(MetaElement { kind: kind.into(), size, ..Default::default() }); Ok(v.len() - 1) }) }
/// Without an index: all of them.
#[pyfunction] fn meta_remove(m: &Bound<'_, Struct>, i: Option<usize>) -> PyResult<()> { write(m, |b| { let v = balls(b)?; match i { Some(i) if i < v.len() => { v.remove(i); } Some(_) => return Err(gone()), None => v.clear() } Ok(()) }) }
#[pyfunction] fn meta_get<'p>(m: &Bound<'p, Struct>, i: usize, name: &str) -> PyResult<Bound<'p, PyAny>> {
    use pyo3::IntoPyObjectExt; let py = m.py(); let e = read(m, |b| match &b.data { BlockData::Meta(v) => v.get(i).cloned().ok_or_else(gone), _ => Err(gone()) })?;
    match name { "type" => e.kind.into_bound_py_any(py), "co" => e.co.to_array().into_bound_py_any(py), "rotation" => [e.rotation.w, e.rotation.x, e.rotation.y, e.rotation.z].into_bound_py_any(py), "radius" => e.radius.into_bound_py_any(py), "size_x" => e.size.x.into_bound_py_any(py), "size_y" => e.size.y.into_bound_py_any(py), "size_z" => e.size.z.into_bound_py_any(py), "stiffness" => e.stiffness.into_bound_py_any(py), "use_negative" => e.negative.into_bound_py_any(py), "hide" => e.hide.into_bound_py_any(py), _ => Err(PyAttributeError::new_err(format!("'MetaElement' object has no attribute '{name}'"))) }
}
#[pyfunction] fn meta_set(m: &Bound<'_, Struct>, i: usize, name: &str, v: &Bound<'_, PyAny>) -> PyResult<()> {
    let num = || v.extract::<f32>(); let mut f = read(m, |b| match &b.data { BlockData::Meta(v) => v.get(i).cloned().ok_or_else(gone), _ => Err(gone()) })?;
    match name { "type" => f.kind = v.extract()?, "co" => f.co = Vec3::from_array(v.extract()?), "rotation" => { let [w, x, y, z]: [f32; 4] = v.extract()?; f.rotation = Quat::from_xyzw(x, y, z, w); } "radius" => f.radius = num()?.max(0.0), "size_x" => f.size.x = num()?.clamp(0.0, 20.0), "size_y" => f.size.y = num()?.clamp(0.0, 20.0), "size_z" => f.size.z = num()?.clamp(0.0, 20.0), "stiffness" => f.stiffness = num()?.clamp(0.0, 10.0), "use_negative" => f.negative = v.extract()?, "hide" => f.hide = v.extract()?, _ => return Err(PyAttributeError::new_err(format!("'MetaElement' object has no attribute '{name}'"))) }
    write(m, |b| { *balls(b)?.get_mut(i).ok_or_else(gone)? = f; Ok(()) })
}
fn grids(b: &Block) -> PyResult<&Vec<VolumeGrid>> { match &b.data { BlockData::Volume(v) => Ok(v), _ => Err(PyTypeError::new_err("expected a volume")) } }
fn seen(s: &Bound<'_, Struct>) -> PyResult<Vec<VolumeGrid>> { read(s, |b| Ok(grids(b)?.clone())) }
type GridInfo = (String, u8, [u32; 3], Vec<f32>, bool, f32);
/// (name, channels, dims, matrix by rows, level set, background) of each grid.
#[pyfunction] fn volume_grids(v: &Bound<'_, Struct>) -> PyResult<Vec<GridInfo>> { Ok(seen(v)?.iter().map(|g| (g.name.clone(), g.channels, g.dims, g.matrix.transpose().to_cols_array().to_vec(), g.level_set, g.background)).collect()) }
/// A grid's voxels, x fastest.
#[pyfunction] fn volume_values<'p>(v: &Bound<'p, Struct>, i: usize) -> PyResult<Bound<'p, PyAny>> { let g = seen(v)?.get(i).cloned().ok_or_else(|| PyIndexError::new_err("no such grid"))?; Ok(g.values.to_vec().into_pyarray(v.py()).into_any()) }
/// Adds a grid or replaces the one of that name; `values` None removes it.
#[pyfunction]
#[pyo3(signature = (v, name, values, dims=[0; 3], matrix=vec![], channels=1, background=0.0, level_set=false))]
#[allow(clippy::too_many_arguments)]
fn volume_put(v: &Bound<'_, Struct>, name: &str, values: Option<PyReadonlyArrayDyn<'_, f32>>, dims: [u32; 3], matrix: Vec<f32>, channels: u8, background: f32, level_set: bool) -> PyResult<()> {
    let g = match values { None => None, Some(x) => {
        let x: Vec<f32> = x.as_array().iter().copied().collect(); if !matches!(channels, 1 | 3) || x.len() != dims.iter().map(|d| *d as usize).product::<usize>() * channels as usize { return Err(PyValueError::new_err(format!("{} values for a grid of {dims:?} with {channels} channels", x.len()))); }
        let m: [f32; 16] = matrix.try_into().map_err(|_| PyValueError::new_err("a grid needs a 4 x 4 matrix"))?; Some(VolumeGrid { name: name.into(), dims, matrix: Mat4::from_cols_array(&m).transpose(), channels, background, level_set, values: Arc::new(x) }) } };
    write(v, |b| { let BlockData::Volume(l) = &mut b.data else { return Err(PyTypeError::new_err("expected a volume")) }; match (l.iter().position(|x| x.name == name), g) { (Some(i), Some(g)) => l[i] = g, (Some(i), None) => { l.remove(i); } (None, Some(g)) => l.push(g), (None, None) => return Err(PyKeyError::new_err(name.to_string())) } Ok(()) })
}
/// Colour and strength of a texture at many points (n x 3): n x 4 numbers, and whether it has a colour.
#[pyfunction] fn texture_eval<'p>(t: &Bound<'p, Struct>, at: PyReadonlyArrayDyn<'_, f32>) -> PyResult<(Bound<'p, PyAny>, bool)> {
    let p: Vec<Vec3> = at.as_array().iter().copied().collect::<Vec<_>>().chunks_exact(3).map(Vec3::from_slice).collect(); let s = t.get(); let st = s.doc.get().read(); s.check(&st)?; let Some(DataRef::Block(i)) = s.id else { return Err(PyTypeError::new_err("expected a texture")) };
    let x = xen_modify::texture::Texture::new(&st.doc, i).map_err(err)?; let r: Vec<_> = p.iter().map(|p| x.eval(*p)).collect(); let rgb = r.first().is_some_and(|r| r.rgb);
    Ok((r.iter().flat_map(|r| [r.color[0], r.color[1], r.color[2], r.intensity]).map(|x| if x.is_finite() { x } else { 0.0 }).collect::<Vec<f32>>().into_pyarray(t.py()).into_any(), rgb))
}
/// Makes a texture another kind; what both kinds have stays.
#[pyfunction] fn texture_type(t: &Bound<'_, Struct>, kind: &str) -> PyResult<()> { write(t, |b| { let mut p = PropBag::new(format!("types/Texture_{kind}")); for (k, v) in &b.props.values { let _ = p.set(k, v.clone()); } b.props = p; Ok(()) }) }
/// Gives an evaluated copy of the document a lattice as its modifiers leave it.
#[pyfunction] fn eval_lattice(d: &Bound<'_, Doc>, h: i64, into: &Bound<'_, Doc>) -> PyResult<()> {
    let id = object_id(h)?; let doc = d.get().read().doc.clone(); let m = d.py().detach(|| xen_eval::evaluate_shape(&doc, id, &xen_eval::EvalOptions { frame: doc.scene.frame, render: false })).map_err(err)?;
    let mut st = into.get().write(); let Some(ObjectData::Block(b)) = st.doc.objects.get(id).map(|o| o.data) else { return Err(PyTypeError::new_err("expected a lattice object")) }; let mut c = st.doc.blocks.get(b).cloned().ok_or_else(gone)?; if let BlockData::Lattice(l) = &mut c.data { l.points.clone_from(&m.positions); l.shape_keys = None; } let n = st.doc.blocks.insert(c); if let Some(o) = st.doc.objects.get_mut(id) { o.data = ObjectData::Block(n); } Ok(())
}
/// Points back where the numbers of a lattice put them, over the stretch it has.
#[pyfunction] fn lattice_regular(l: &Bound<'_, Struct>) -> PyResult<()> { write(l, |b| { let BlockData::Lattice(l) = &mut b.data else { return Err(PyTypeError::new_err("expected a lattice")) }; l.points.clone_from(&l.rest); Ok(()) }) }
/// Keeps some points of a cloud, or adds copies of them, which are then the selected ones.
#[pyfunction] fn points_keep(p: &Bound<'_, Struct>, keep: numpy::PyReadonlyArray1<'_, bool>, copies: bool) -> PyResult<()> {
    let keep: Vec<bool> = keep.as_array().to_vec(); write(p, |b| edit(b, |m| {
        let n = m.positions.len(); let at: Vec<u32> = (0..if copies { n as u32 } else { 0 }).chain((0..keep.len().min(n) as u32).filter(|i| keep[*i as usize])).collect(); m.positions = at.iter().map(|i| m.positions[*i as usize]).collect(); for a in m.attributes.values_mut() { a.data = a.data.gather(&at); } if !m.weights.is_empty() { m.weights = at.iter().map(|i| m.weights.get(*i as usize).cloned().unwrap_or_default()).collect(); }
        if copies { m.attributes.insert(".select_vert".into(), Attribute { domain: Domain::Point, data: AttrData::Bool((0..at.len()).map(|i| i >= n).collect()) }); } Ok(())
    }))
}
/// The vertices of a mesh as a point cloud: attributes of points and materials go along.
#[pyfunction] fn points_from_mesh(p: &Bound<'_, Struct>, m: &Bound<'_, PyAny>) -> PyResult<()> { let m = crate::mesh::get(m)?; write(p, |b| { b.materials.clone_from(&m.materials); edit(b, |o| { o.positions.clone_from(&m.positions); o.attributes = m.attributes.iter().filter(|a| a.1.domain == Domain::Point && !a.0.starts_with(".")).map(|(k, a)| (k.clone(), a.clone())).collect(); Ok(()) }) }) }
#[pyfunction] fn points_to_mesh(m: &Bound<'_, PyAny>, p: &Bound<'_, PyAny>) -> PyResult<()> { let p = crate::mesh::get(p)?; crate::mesh::edit(m, |o| { o.positions.clone_from(&p.positions); o.attributes = p.attributes.clone(); Ok(()) }) }
/// Everything shown: (object, matrix by rows, instancer and number of each level, outermost first).
#[pyfunction]
#[pyo3(signature = (d, render=false))]
#[allow(clippy::type_complexity)]
fn shown(d: &Bound<'_, Doc>, render: bool) -> PyResult<Vec<(i64, Vec<f32>, Vec<(i64, u32)>, f32)>> {
    let doc = d.get().read().doc.clone(); let (v, r) = d.py().detach(|| xen_eval::shown(&doc, &xen_eval::EvalOptions { frame: doc.scene.frame, render })).map_err(err)?; crate::bridge::warn(d.py(), &r.problems)?;
    Ok(v.into_iter().filter(|s| !s.hidden || !render).map(|s| (handle(DataRef::Object(s.object)), s.matrix.transpose().to_cols_array().to_vec(), s.path.iter().map(|p| (handle(DataRef::Object(p.0)), p.1)).collect(), s.random)).collect())
}
/// Grids an evaluated copy of the document gets from its modifiers.
#[pyfunction] fn eval_volume(d: &Bound<'_, Doc>, h: i64, into: &Bound<'_, Doc>) -> PyResult<()> {
    let id = object_id(h)?; let doc = d.get().read().doc.clone(); let g = d.py().detach(|| xen_eval::evaluate_object(&doc, id, &xen_eval::EvalOptions { frame: doc.scene.frame, render: false })).map_err(err)?.more.volumes.unwrap_or_default();
    let mut st = into.get().write(); let Some(ObjectData::Block(b)) = st.doc.objects.get(id).map(|o| o.data) else { return Err(PyTypeError::new_err("expected a volume object")) }; let mut c = st.doc.blocks.get(b).cloned().ok_or_else(gone)?; c.data = BlockData::Volume((*g).clone()); let n = st.doc.blocks.insert(c); if let Some(o) = st.doc.objects.get_mut(id) { o.data = ObjectData::Block(n); } Ok(())
}
#[pyfunction] fn points_resize(p: &Bound<'_, Struct>, n: usize) -> PyResult<()> { write(p, |b| edit(b, |m| { m.positions.resize(n, Vec3::ZERO); for a in m.attributes.values_mut() { a.data.resize(n); } if !m.weights.is_empty() { m.weights.resize(n, Default::default()); } Ok(()) })) }
/// The operators of a MULTIRES modifier; those that change the base mesh write it back.
#[pyfunction] fn multires(d: &Bound<'_, Doc>, h: i64, name: &str, what: &str, arg: u32, from: Option<i64>) -> PyResult<()> {
    use xen_modify::multires as mr; let id = crate::doc::object_id(h)?; let from = from.map(crate::doc::object_id).transpose()?; let doc = d.get().read().doc.clone();
    let (md, base) = d.py().detach(|| -> Result<(Modifier, Option<Mesh>)> {
        let frame = doc.scene.frame; let o = doc.objects.get(id).ok_or_else(|| XenError::not_found("object"))?; let ObjectData::Mesh(k) = o.data else { return Err(XenError::invalid("MULTIRES is for meshes")) }; let m = doc.meshes.get(k).ok_or_else(|| XenError::not_found("mesh"))?; let mut md = o.modifiers.iter().find(|m| m.name == name).ok_or_else(|| XenError::not_found(format!("modifier '{name}'")))?.clone(); let p = &mut md.props;
        let base = match what {
            "subdivide" => { mr::subdivide(m, p, [mr::Mode::CatmullClark, mr::Mode::Simple, mr::Mode::Linear][arg.min(2) as usize])?; None }
            "reshape" => { let s = from.ok_or_else(|| XenError::invalid("nothing to take the shape from"))?; let e = xen_eval::evaluate_object(&doc, s, &xen_eval::EvalOptions { frame, render: false })?; mr::reshape(m, p, &e.mesh.positions)?; None }
            "delete_higher" => { mr::delete_higher(m, p, arg)?; None } "base_apply" => Some(mr::base_apply(m, p, arg != 0)?), "unsubdivide" => Some(mr::unsubdivide(m, p, arg != 0)?.0), _ => return Err(XenError::invalid(format!("no multires operation '{what}'"))),
        }; Ok((md, base))
    }).map_err(err)?;
    let mut st = d.get().write(); let data = st.doc.objects.get_mut(id).and_then(|o| { if let Some(m) = o.modifiers.iter_mut().find(|m| m.name == name) { *m = md; } if let ObjectData::Mesh(k) = o.data { Some(k) } else { None } }); if let (Some(b), Some(m)) = (base, data.and_then(|k| st.doc.meshes.get_mut(k))) { *m = Arc::new(b); } Ok(())
}
pub fn register(m: &Bound<'_, PyModule>) -> PyResult<()> { macro_rules! f { ($($n:ident)*) => { $(m.add_function(wrap_pyfunction!($n, m)?)?;)* } } f!(lattice_dims meta_len meta_new meta_remove meta_get meta_set volume_grids volume_values volume_put texture_eval texture_type eval_volume eval_lattice shown points_resize lattice_regular points_keep points_from_mesh points_to_mesh multires); Ok(()) }

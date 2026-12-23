//! Geometry nodes for Python: items of zones, switches and bundles, details of group interfaces, and evaluated geometry.
use crate::{bridge::warn, doc::*, parts::{read, tree_m, write}};
use pyo3::{exceptions::*, prelude::*, types::*};
use std::{collections::BTreeMap, sync::Arc};
use xen_core::{geonodes::Item, *};
use xen_geo::geo::{Geo, Ref};

type Row = (i64, String, String, BTreeMap<String, String>);
fn node<'a>(d: &'a Document, id: Option<DataRef>, n: &str) -> PyResult<&'a Node> { tree_ref(d, id).and_then(|t| t.nodes.get(n)).ok_or_else(|| PyReferenceError::new_err("the node has been removed")) }
/// The items of one of a node's lists: (number, type, name, more).
#[pyfunction] fn node_items(t: &Bound<'_, Struct>, name: &str, list: &str) -> PyResult<Vec<Row>> { read(t, |d, id, _| Ok(geonodes::items(node(d, id, name)?, list).into_iter().map(|i| (i.id, i.ty, i.name, i.extra)).collect())) }
/// Writes a list; an item with a negative number gets one of its own. The sockets follow, those of the zone's other node too.
#[pyfunction] fn node_items_set(t: &Bound<'_, Struct>, name: &str, list: &str, items: Vec<Row>) -> PyResult<()> {
    write(t, |d, id_, _| { let t = tree_m(d, id_)?; let n = t.nodes.get_mut(name).ok_or_else(|| PyReferenceError::new_err("the node has been removed"))?; let mut l = vec![]; for (id, ty, name, extra) in items { let id = if id < 0 { geonodes::next_id(n) } else { id }; l.push(Item { id, ty, name, extra }); } geonodes::set_items(n, list, &l); t.refresh(name); Ok(()) })
}
/// Which list properties a node type has.
#[pyfunction] fn node_lists(idname: &str) -> Vec<&'static str> { geonodes::lists(idname).to_vec() }
#[pyfunction] fn node_refresh(t: &Bound<'_, Struct>, name: &str) -> PyResult<()> { write(t, |d, id, _| { tree_m(d, id)?.refresh(name); Ok(()) }) }
/// One character a socket, inputs and outputs: '1' where it is in use with these settings.
#[pyfunction] fn node_enabled(t: &Bound<'_, Struct>, name: &str) -> PyResult<(String, String)> { let s = t.get(); let st = s.doc.bind(t.py()).get().read(); let n = node(&st.doc, s.id, name)?; let (i, o) = geonodes::disabled(n); let f = |s: &[nodes::Socket], off: &[String]| s.iter().map(|s| if off.contains(&s.identifier) { '0' } else { '1' }).collect(); let mut outs = f(&n.outputs, o);
    // The element of a zone is there for every domain but corners, which its other end knows.
    if n.idname == "GeometryNodeForeachGeometryElementInput" && let Some(p) = n.props.values.get("paired_output").and_then(|p| p.as_str()) && let Some(p) = tree_ref(&st.doc, s.id).and_then(|t| t.nodes.get(p)) { outs = n.outputs.iter().map(|s| if s.identifier == "Element" && p.props.str("domain") == "CORNER" { '0' } else { '1' }).collect(); }
    Ok((f(&n.inputs, i), outs)) }
#[pyfunction] fn socket_multi(idname: &str, identifier: &str) -> bool { geonodes::is_multi(idname, identifier) }
/// The choices of a menu socket, also where the user's Menu Switch behind it decides.
#[pyfunction] fn socket_menu(t: &Bound<'_, Struct>, name: &str, identifier: &str) -> PyResult<Vec<String>> {
    let s = t.get(); let st = s.doc.bind(t.py()).get().read(); let d = &st.doc; let n = node(d, s.id, name)?; Ok(menu(d, n, identifier, 0))
}
fn menu(d: &Document, n: &Node, identifier: &str, depth: u32) -> Vec<String> {
    let fixed = geonodes::menu_items(&n.idname, identifier); if !fixed.is_empty() { return fixed.to_vec(); } if n.idname == "GeometryNodeMenuSwitch" && identifier == "Menu" { return geonodes::items(n, "enum_items").into_iter().map(|i| i.name).collect(); }
    n.group.and_then(|g| d.node_groups.get(g)).map(|g| group_menu(d, g, identifier, depth)).unwrap_or_default()
}
fn group_menu(d: &Document, g: &NodeGroup, identifier: &str, depth: u32) -> Vec<String> {
    if depth > 32 { return vec![]; } for l in &g.tree.links { let (Some(a), Some(b)) = (g.tree.nodes.get(&l.from_node), g.tree.nodes.get(&l.to_node)) else { continue }; if a.idname == "NodeGroupInput" && a.outputs.get(l.from_socket).is_some_and(|s| s.identifier == identifier) && let Some(s) = b.inputs.get(l.to_socket) { let m = menu(d, b, &s.identifier, depth + 1); if !m.is_empty() { return m; } } } vec![]
}
#[pyfunction] fn interface_menu(g: &Bound<'_, Struct>, identifier: &str) -> PyResult<Vec<String>> { let s = g.get(); let st = s.doc.bind(g.py()).get().read(); let Some(DataRef::NodeGroup(i)) = s.id else { return Err(PyTypeError::new_err("expected a node group")) }; Ok(st.doc.node_groups.get(i).map(|x| group_menu(&st.doc, x, identifier, 0)).unwrap_or_default()) }
/// Details of a group's sockets and panels, by "item.detail"; with `value`, writes it first, or takes it away when that is None.
#[pyfunction]
#[pyo3(signature = (g, key=None, value=None, write=false))]
fn interface_more<'p>(g: &Bound<'p, Struct>, key: Option<&str>, value: Option<&Bound<'p, PyAny>>, write: bool) -> PyResult<Bound<'p, PyAny>> {
    let py = g.py(); let s = g.get(); let doc = s.doc.bind(py); let Some(DataRef::NodeGroup(i)) = s.id else { return Err(PyTypeError::new_err("expected a node group")) }; let gone = || PyReferenceError::new_err("the node group has been removed");
    if write { let v = value.map(from_py).transpose()?; let mut st = doc.get().write(); let g = st.doc.node_groups.get_mut(i).ok_or_else(gone)?; match (key, v) { (Some(k), Some(v)) => { g.interface.insert(k.into(), v); } (Some(k), None) => { let p = format!("{k}."); g.interface.retain(|x, _| x != k && !x.starts_with(&p)); } _ => g.interface.clear() } }
    let v = doc.get().read().doc.node_groups.get(i).ok_or_else(gone)?.interface.clone(); match key { Some(k) => match v.get(k) { Some(v) => to_py(py, v), None => Ok(py.None().into_bound(py)) }, None => { let d = PyDict::new(py); for (k, v) in &v { d.set_item(k, to_py(py, v)?)?; } Ok(d.into_any()) } }
}
/// Puts the sockets of one side in the order of these identifiers.
#[pyfunction] fn interface_order(g: &Bound<'_, Struct>, order: Vec<String>) -> PyResult<()> { let s = g.get(); let Some(DataRef::NodeGroup(i)) = s.id else { return Err(PyTypeError::new_err("expected a node group")) }; let mut st = s.doc.bind(g.py()).get().write(); if let Some(g) = st.doc.node_groups.get_mut(i) { let at = |s: &nodes::Socket| order.iter().position(|o| *o == s.identifier).unwrap_or(usize::MAX); g.inputs.sort_by_key(at); g.outputs.sort_by_key(at); } Ok(()) }

/// A geometry with all its parts, as an evaluation leaves it.
#[pyclass(frozen, module = "_xen3d")]
pub struct GeoSet { g: Arc<Geo> }
fn kind_of(d: &AttrData) -> &'static str { match d { AttrData::Bool(_) => "BOOLEAN", AttrData::Int(_) => "INT", AttrData::Float(_) => "FLOAT", AttrData::Float2(_) => "FLOAT2", AttrData::Float3(_) => "FLOAT_VECTOR", AttrData::Color(_) => "FLOAT_COLOR", AttrData::ByteColor(_) => "BYTE_COLOR", AttrData::Quat(_) => "QUATERNION", AttrData::Str(_) => "STRING" } }
impl GeoSet {
    fn attrs(&self, part: &str) -> Option<&IndexMap<String, Attribute>> { let g = &self.g; match part { "mesh" => g.mesh.as_ref().map(|p| &p.attributes), "points" => g.points.as_ref().map(|p| &p.attributes), "curves" => g.curves.as_ref().map(|p| &p.attributes), _ => g.inst.as_ref().map(|p| &p.attributes) } }
    fn dom(&self, part: &str, d: Domain) -> &'static str { match (part, d) { ("curves", Domain::Face) => "CURVE", (_, Domain::Point) => "POINT", (_, Domain::Edge) => "EDGE", (_, Domain::Face) => "FACE", _ => "CORNER" } }
}
#[pymethods]
impl GeoSet {
    #[getter] fn name(&self) -> String { self.g.name.clone() }
    /// Vertices, curves, points, copies, volume grids; None where there is no such part.
    #[allow(clippy::type_complexity)]
    fn counts(&self) -> (Option<usize>, Option<usize>, Option<usize>, Option<usize>, Option<usize>) { let g = &self.g; (g.mesh.as_ref().map(|m| m.verts_len()), g.curves.as_ref().map(|c| c.len()), g.points.as_ref().map(|p| p.verts_len()), g.inst.as_ref().map(|i| i.len()), g.volumes.as_ref().map(|v| v.len())) }
    /// Puts the mesh into a document and returns its handle.
    fn put_mesh(&self, d: &Bound<'_, Doc>) -> Option<i64> { self.g.mesh.as_ref().map(|m| handle(DataRef::Mesh(d.get().write().doc.meshes.insert(m.clone())))) }
    fn curve_offsets(&self) -> Vec<u32> { self.g.curves.as_ref().map(|c| c.offsets.clone()).unwrap_or_default() }
    fn names(&self, part: &str) -> Vec<(String, String, String)> {
        let mut o = vec![if part == "instances" { ("instance_transform".to_string(), "FLOAT4X4".to_string(), "POINT".to_string()) } else { ("position".into(), "FLOAT_VECTOR".into(), "POINT".into()) }];
        for (k, v) in self.attrs(part).into_iter().flatten() { let d = self.dom(part, v.domain).to_string(); match k.split_once('\0') { None => o.push((k.clone(), if part == "curves" && matches!(k.as_str(), "curve_type" | "handle_type_left" | "handle_type_right" | "nurbs_order" | "knots_mode" | "normal_mode") { "INT8" } else { kind_of(&v.data) }.into(), d)), Some((n, "m0")) if !n.is_empty() => o.push((n.into(), "FLOAT4X4".into(), d)), _ => {} } } o
    }
    /// Values of an attribute: numbers of one kind in one buffer (4 bytes each, but one for truth values), or a list of texts.
    fn data<'p>(&self, py: Python<'p>, part: &str, name: &str) -> PyResult<Bound<'p, PyAny>> {
        let g = &self.g; let floats = |v: &[f32]| -> Bound<'p, PyAny> { PyBytes::new(py, bytes(v)).into_any() }; let vecs = |v: &[Vec3]| -> Bound<'p, PyAny> { PyBytes::new(py, bytemuck::cast_slice(v)).into_any() }; let mats = |v: &[Mat4]| -> Bound<'p, PyAny> { let t: Vec<Mat4> = v.iter().map(|m| m.transpose()).collect(); PyBytes::new(py, bytemuck::cast_slice(&t)).into_any() }; let gone = || PyKeyError::new_err(name.to_string());
        if name == "position" { return Ok(match part { "mesh" => vecs(&g.mesh.as_ref().ok_or_else(gone)?.positions), "points" => vecs(&g.points.as_ref().ok_or_else(gone)?.positions), "curves" => vecs(&g.curves.as_ref().ok_or_else(gone)?.positions), _ => vecs(&g.inst.as_ref().ok_or_else(gone)?.mats.iter().map(|m| m.w_axis.truncate()).collect::<Vec<_>>()) }); }
        if part == "instances" && let Some(i) = &g.inst { if name == "instance_transform" { return Ok(mats(&i.mats)); } if name == ".reference_index" { return Ok(PyBytes::new(py, bytemuck::cast_slice(&i.of)).into_any()); } }
        let a = self.attrs(part).ok_or_else(gone)?; if let Some((_, xen_geo::value::Col::M(v))) = if a.contains_key(name) { None } else { xen_geo::geo::get_attr(a, name) } { return Ok(mats(&v)); }
        Ok(match &a.get(name).ok_or_else(gone)?.data { AttrData::Float(v) => floats(v), AttrData::Float2(v) => floats(bytemuck::cast_slice(v)), AttrData::Float3(v) => vecs(v), AttrData::Color(v) => floats(bytemuck::cast_slice(v)), AttrData::Quat(v) => floats(bytemuck::cast_slice(v)), AttrData::ByteColor(v) => floats(&v.iter().flat_map(|c| [srgb(c[0]), srgb(c[1]), srgb(c[2]), c[3] as f32 / 255.0]).collect::<Vec<_>>()), AttrData::Int(v) => PyBytes::new(py, bytemuck::cast_slice(v)).into_any(), AttrData::Bool(v) => PyBytes::new(py, &v.iter().map(|x| *x as u8).collect::<Vec<u8>>()).into_any(), AttrData::Str(v) => PyList::new(py, v)?.into_any() })
    }
    /// What the copies are of: a handle of an object or collection, or a geometry.
    fn refs(&self, py: Python<'_>) -> PyResult<Vec<Py<PyAny>>> { self.g.inst.iter().flat_map(|i| &i.refs).map(|r| Ok(match r { Ref::Object(o) => handle(DataRef::Object(*o)).into_pyobject(py)?.into_any().unbind(), Ref::Collection(c) => handle(DataRef::Collection(*c)).into_pyobject(py)?.into_any().unbind(), Ref::Geo(g) => Py::new(py, GeoSet { g: g.clone() })?.into_any() })).collect() }
    /// Of every copy its matrix by rows, and which reference it shows.
    fn copies<'p>(&self, py: Python<'p>) -> (Bound<'p, PyBytes>, Bound<'p, PyBytes>) { let i = self.g.inst.as_deref(); let m: Vec<f32> = i.map(|i| i.mats.iter().flat_map(|m| m.transpose().to_cols_array()).collect()).unwrap_or_default(); (PyBytes::new(py, bytes(&m)), PyBytes::new(py, bytemuck::cast_slice(i.map_or(&[][..], |i| &i.of)))) }
    fn materials(&self, part: &str) -> Vec<Option<i64>> { let g = &self.g; match part { "points" => g.points.as_ref().map(|p| &p.materials), "curves" => g.curves.as_ref().map(|p| &p.materials), _ => g.mesh.as_ref().map(|p| &p.materials) }.into_iter().flatten().map(|m| m.map(|m| handle(DataRef::Material(m)))).collect() }
    /// Volume grids: name, size, channels, background, matrix by rows.
    #[allow(clippy::type_complexity)]
    fn grids(&self) -> Vec<(String, [u32; 3], u32, f32, Vec<f32>)> { self.g.volumes.iter().flat_map(|v| v.iter()).map(|(n, g)| { let g = g.to_core(n); (g.name, g.dims, g.channels as u32, g.background, g.matrix.transpose().to_cols_array().to_vec()) }).collect() }
    fn grid_values<'p>(&self, py: Python<'p>, i: usize) -> PyResult<Bound<'p, PyBytes>> { let g = self.g.volumes.as_ref().and_then(|v| v.get(i)).map(|(n, g)| g.to_core(n)).ok_or_else(|| PyIndexError::new_err("no such grid"))?; Ok(PyBytes::new(py, bytes(&g.values))) }
}
fn srgb(c: u8) -> f32 { let c = c as f32 / 255.0; if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) } }
fn bytes(v: &[f32]) -> &[u8] { bytemuck::cast_slice(v) }

/// The whole geometry of an object after its modifiers.
#[pyfunction]
#[pyo3(signature = (d, h, render=false))]
fn evaluate_geometry(d: &Bound<'_, Doc>, h: i64, render: bool) -> PyResult<GeoSet> {
    let id = object_id(h)?; let doc = d.get().read().doc.clone(); let (g, r) = d.py().detach(move || xen_eval::geo::evaluate_geometry(&doc, id, &xen_eval::EvalOptions { frame: doc.scene.frame, render })).map_err(err)?; warn(d.py(), &r.problems)?; Ok(GeoSet { g: Arc::new(g) })
}
/// What the modifiers of an object had to say.
#[pyfunction]
fn modifier_notes(d: &Bound<'_, Doc>, h: i64, render: bool) -> PyResult<Vec<String>> { let id = object_id(h)?; let doc = d.get().read().doc.clone(); let (_, r) = d.py().detach(move || xen_eval::geo::evaluate_geometry(&doc, id, &xen_eval::EvalOptions { frame: doc.scene.frame, render })).map_err(err)?; Ok(r.problems) }

pub fn register(m: &Bound<'_, PyModule>) -> PyResult<()> {
    macro_rules! f { ($($n:ident)*) => { $(m.add_function(wrap_pyfunction!($n, m)?)?;)* } }
    f!(node_items node_items_set node_lists node_refresh node_enabled socket_multi socket_menu interface_menu interface_more interface_order evaluate_geometry modifier_notes); m.add_class::<GeoSet>()
}

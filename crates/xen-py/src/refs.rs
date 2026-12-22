//! Every pointer between datablocks, to be rewritten: appending from another document, replacing one datablock by another.
use crate::{bridge::work, doc::*, mesh::*};
use pyo3::{exceptions::*, prelude::*, types::*};
use std::{collections::HashMap, sync::Arc};
use xen_core::*;

type F<'a> = &'a mut dyn FnMut(DataRef) -> Option<DataRef>;
macro_rules! id { ($o:expr, $v:ident, $f:expr) => { if let Some(i) = $o { $o = match $f(DataRef::$v(i)) { Some(DataRef::$v(n)) => Some(n), _ => None }; } } }
fn value(v: &mut PropValue, f: F) { if let PropValue::Ref(r) = v { *v = f(*r).map(PropValue::Ref).unwrap_or(PropValue::None); } }
fn bag(b: &mut PropBag, f: F) { for v in b.values.values_mut() { value(v, f); } }
fn custom(c: &mut CustomProps, f: F) { for v in c.values_mut() { value(v, f); } }
fn tree(t: &mut NodeTree, f: F) { for n in t.nodes.values_mut() { bag(&mut n.props, f); id!(n.group, NodeGroup, f); for s in n.inputs.iter_mut().chain(&mut n.outputs) { value(&mut s.default, f); } } }
fn strips(s: &mut [NlaStrip], f: F) { for s in s { id!(s.action, Action, f); strips(&mut s.strips, f); } }
fn anim(a: &mut AnimData, f: F) { id!(a.action, Action, f); for t in &mut a.nla { strips(&mut t.strips, f); } for t in a.drivers.iter_mut().flat_map(|d| &mut d.vars).flat_map(|v| &mut v.targets) { if let Some(i) = t.id { t.id = f(i); } } }
fn cons(c: &mut [Constraint], f: F) { for c in c { bag(&mut c.props, f); for t in &mut c.targets { id!(t.object, Object, f); } } }
fn data(d: ObjectData, f: F) -> ObjectData {
    let r = match d { ObjectData::Empty => return d, ObjectData::Mesh(i) => DataRef::Mesh(i), ObjectData::Curve(i) => DataRef::Curve(i), ObjectData::Light(i) => DataRef::Light(i), ObjectData::Camera(i) => DataRef::Camera(i), ObjectData::Armature(i) => DataRef::Armature(i), ObjectData::Block(i) => DataRef::Block(i) };
    match f(r) { Some(DataRef::Mesh(i)) => ObjectData::Mesh(i), Some(DataRef::Curve(i)) => ObjectData::Curve(i), Some(DataRef::Light(i)) => ObjectData::Light(i), Some(DataRef::Camera(i)) => ObjectData::Camera(i), Some(DataRef::Armature(i)) => ObjectData::Armature(i), Some(DataRef::Block(i)) => ObjectData::Block(i), _ => ObjectData::Empty }
}
/// Runs every pointer held by datablock `r` through `f`; None clears it.
fn rewrite(d: &mut Document, r: DataRef, f: F) {
    match r {
        DataRef::Object(i) => if let Some(o) = d.objects.get_mut(i) {
            o.data = data(o.data, f); id!(o.parent, Object, f); for b in o.nested.values_mut() { bag(b, f); } for p in &mut o.particles { bag(&mut p.props, f); id!(p.settings, Block, f); } for m in &mut o.modifiers { bag(&mut m.props, f); for b in m.nested.values_mut() { bag(b, f); } id!(m.node_group, NodeGroup, f); } cons(&mut o.constraints, f); for p in o.pose.values_mut() { bag(&mut p.props, f); cons(&mut p.constraints, f); }
            for m in o.material_overrides.values_mut() { id!(*m, Material, f); } bag(&mut o.props, f); anim(&mut o.anim, f); custom(&mut o.custom, f);
        },
        DataRef::Mesh(i) => {
            // Shared meshes are only copied when something in them changes.
            let Some(m) = d.meshes.get(i) else { return }; let mut mats = m.materials.clone(); for x in &mut mats { id!(*x, Material, f); } let keys = m.shape_keys.as_ref().map(|k| { let mut a = k.anim.clone(); anim(&mut a, f); a });
            if mats != m.materials || keys.as_ref() != m.shape_keys.as_ref().map(|k| &k.anim) { if let Some(m) = d.mesh_mut(i) { m.materials = mats; if let (Some(k), Some(a)) = (&mut m.shape_keys, keys) { k.anim = a; } } }
        }
        DataRef::Curve(i) => if let Some(c) = d.curves.get_mut(i) { for m in &mut c.materials { id!(*m, Material, f); } id!(c.bevel_object, Object, f); bag(&mut c.props, f); anim(&mut c.anim, f); custom(&mut c.custom, f); },
        DataRef::Material(i) => if let Some(m) = d.materials.get_mut(i) { tree(&mut m.tree, f); bag(&mut m.props, f); anim(&mut m.anim, f); custom(&mut m.custom, f); },
        DataRef::World(i) => if let Some(m) = d.worlds.get_mut(i) { tree(&mut m.tree, f); bag(&mut m.props, f); anim(&mut m.anim, f); custom(&mut m.custom, f); },
        DataRef::Light(i) => if let Some(m) = d.lights.get_mut(i) { tree(&mut m.tree, f); bag(&mut m.props, f); anim(&mut m.anim, f); custom(&mut m.custom, f); },
        DataRef::NodeGroup(i) => if let Some(m) = d.node_groups.get_mut(i) { tree(&mut m.tree, f); for s in m.inputs.iter_mut().chain(&mut m.outputs) { value(&mut s.default, f); } anim(&mut m.anim, f); custom(&mut m.custom, f); },
        DataRef::Camera(i) => if let Some(m) = d.cameras.get_mut(i) { bag(&mut m.props, f); bag(&mut m.dof, f); anim(&mut m.anim, f); custom(&mut m.custom, f); },
        DataRef::Armature(i) => if let Some(m) = d.armatures.get_mut(i) { bag(&mut m.props, f); anim(&mut m.anim, f); custom(&mut m.custom, f); },
        DataRef::Collection(i) => if let Some(c) = d.collections.get_mut(i) { c.objects = c.objects.iter().filter_map(|o| match f(DataRef::Object(*o)) { Some(DataRef::Object(n)) => Some(n), _ => None }).collect(); c.children = c.children.iter().filter_map(|o| match f(DataRef::Collection(*o)) { Some(DataRef::Collection(n)) => Some(n), _ => None }).collect(); custom(&mut c.custom, f); },
        DataRef::Block(i) => if let Some(b) = d.blocks.get_mut(i) { for m in &mut b.materials { id!(*m, Material, f); } if let BlockData::Tree(t) = &mut b.data { tree(t, f); } bag(&mut b.props, f); anim(&mut b.anim, f); custom(&mut b.custom, f); },
        DataRef::Image(_) | DataRef::Action(_) | DataRef::Scene => {}
    }
}
fn all(d: &Document) -> Vec<DataRef> { let mut o = vec![]; macro_rules! a { ($($p:ident $v:ident)*) => { $(o.extend(d.$p.ids().into_iter().map(DataRef::$v));)* } } a!(objects Object meshes Mesh curves Curve materials Material worlds World lights Light node_groups NodeGroup cameras Camera armatures Armature collections Collection blocks Block); o }

/// Copies datablocks, with everything they use, from another document. Returns the new handles in order.
#[pyfunction] fn append_from(d: &Bound<'_, Doc>, from: &Bound<'_, Doc>, handles: Vec<i64>) -> PyResult<Vec<i64>> {
    let mut src = from.get().read().doc.clone(); let base = src.filepath.clone(); let want = handles.into_iter().map(data_ref).collect::<PyResult<Vec<_>>>()?;
    let mut order = want.clone(); let mut seen: std::collections::HashSet<DataRef> = order.iter().copied().collect(); let mut i = 0;
    while i < order.len() { let r = order[i]; i += 1; let mut found = vec![]; rewrite(&mut src, r, &mut |x| { found.push(x); Some(x) }); for x in found { if alive(&src, x) && seen.insert(x) { order.push(x); } } }
    let mut st = d.get().write(); let dst = &mut st.doc; let mut map: HashMap<DataRef, DataRef> = HashMap::new();
    macro_rules! put { ($p:ident, $i:expr, $v:ident) => {{ let Some(mut x) = src.$p.get($i).cloned() else { continue }; x.name = unique_name(&x.name, |s| dst.$p.iter().any(|y| y.1.name == s)); DataRef::$v(dst.$p.insert(x)) }} }
    for &r in &order {
        let n = match r { DataRef::Scene => r,
            DataRef::Mesh(i) => { let Some(m) = src.meshes.get(i) else { continue }; let n = unique_name(&m.name, |s| dst.meshes.iter().any(|y| y.1.name == s)); if n == m.name { DataRef::Mesh(dst.meshes.insert(m.clone())) } else { let mut c = (**m).clone(); c.name = n; DataRef::Mesh(dst.meshes.insert(Arc::new(c))) } }
            DataRef::Object(i) => put!(objects, i, Object), DataRef::Curve(i) => put!(curves, i, Curve), DataRef::Material(i) => put!(materials, i, Material), DataRef::World(i) => put!(worlds, i, World), DataRef::Light(i) => put!(lights, i, Light), DataRef::NodeGroup(i) => put!(node_groups, i, NodeGroup), DataRef::Block(i) => put!(blocks, i, Block), DataRef::Camera(i) => put!(cameras, i, Camera), DataRef::Armature(i) => put!(armatures, i, Armature), DataRef::Collection(i) => put!(collections, i, Collection), DataRef::Action(i) => put!(actions, i, Action),
            DataRef::Image(i) => { let r = put!(images, i, Image); if let (DataRef::Image(n), Some(b)) = (r, &base) { if let Some(x) = dst.images.get_mut(n) { if let Some(rest) = x.filepath.strip_prefix("//") { if let Some(dir) = b.parent() { x.filepath = dir.join(rest).to_string_lossy().into_owned(); } } } } r }
        };
        map.insert(r, n);
    }
    for r in map.values().copied().collect::<Vec<_>>() { rewrite(dst, r, &mut |x| map.get(&x).copied()); }
    Ok(want.iter().map(|r| map.get(r).map(|n| handle(*n)).unwrap_or(-1)).collect())
}
/// Everything that used `old` uses `new` instead.
#[pyfunction] fn remap(d: &Bound<'_, Doc>, old: i64, new: i64) -> PyResult<()> {
    let (a, b) = (data_ref(old)?, data_ref(new)?); if std::mem::discriminant(&a) != std::mem::discriminant(&b) { return Err(PyTypeError::new_err("the datablocks are of different types")); }
    let mut st = d.get().write(); let doc = &mut st.doc; for r in all(doc) { rewrite(doc, r, &mut |x| Some(if x == a { b } else { x })); } if let (DataRef::World(a), DataRef::World(b)) = (a, b) { if doc.scene.world == Some(a) { doc.scene.world = Some(b); } } Ok(())
}
#[pyfunction] fn automatic_weights(d: &Bound<'_, Doc>, mesh: i64, armature: i64) -> PyResult<usize> {
    let (m, a) = (object_id(mesh)?, object_id(armature)?); let (mi, me, arm, x) = { let st = d.get().read(); let o = st.doc.objects.get(m); let p = st.doc.objects.get(a); match (o.map(|o| o.data), p.map(|o| o.data)) { (Some(ObjectData::Mesh(i)), Some(ObjectData::Armature(k))) => (i, st.doc.meshes.get(i).cloned(), st.doc.armatures.get(k).cloned(), st.world_of(m).inverse() * st.world_of(a)), _ => return Err(PyTypeError::new_err("automatic weights need a mesh object and an armature object")) } };
    let (Some(me), Some(arm)) = (me, arm) else { return Err(PyReferenceError::new_err("the data has been removed")) }; let w = d.py().detach(|| xen_anim::automatic_weights(&me, &arm, x)).map_err(err)?; if let Some(m) = d.get().write().doc.mesh_mut(mi) { w.apply(m); } Ok(w.unseen)
}
/// Blender's primitives with their UVs. `kind`: cube plane grid uv_sphere ico_sphere cone circle torus.
#[pyfunction] fn primitive(kind: &str, kw: &Bound<'_, PyDict>) -> PyResult<MeshData> {
    use xen_mesh::prim::{self, Cap}; let f = |k: &str, d: f32| -> PyResult<f32> { kw.get_item(k)?.map(|v| v.extract()).unwrap_or(Ok(d)) }; let n = |k: &str, d: u32| -> PyResult<u32> { kw.get_item(k)?.map(|v| v.extract()).unwrap_or(Ok(d)) };
    let cap = match kw.get_item("cap")?.map(|v| v.extract::<String>()).transpose()?.as_deref() { None | Some("NGON") => Cap::Ngon, Some("TRIFAN") => Cap::Tris, Some("NOTHING") => Cap::None, Some(c) => return Err(PyTypeError::new_err(format!("fill type '{c}' is not one of NOTHING, NGON, TRIFAN"))) };
    let m = match kind { "cube" => prim::cube(f("size", 2.0)?), "plane" => prim::plane(f("size", 2.0)?), "grid" => prim::grid(n("x", 10)?, n("y", 10)?, f("size", 2.0)?), "uv_sphere" => prim::uv_sphere(n("segments", 32)?, n("rings", 16)?, f("radius", 1.0)?), "ico_sphere" => prim::ico_sphere(n("subdivisions", 2)?, f("radius", 1.0)?), "cone" => prim::cone(n("vertices", 32)?, f("radius1", 1.0)?, f("radius2", 0.0)?, f("depth", 2.0)?, cap), "circle" => prim::circle(n("vertices", 32)?, f("radius", 1.0)?, cap), "torus" => prim::torus(n("major_segments", 48)?, n("minor_segments", 12)?, f("major_radius", 1.0)?, f("minor_radius", 0.25)?), k => return Err(PyValueError::new_err(format!("no primitive '{k}'"))) }.map_err(err)?;
    let mut m = m; let n = m.faces_len(); m.set_attr("sharp_face", Domain::Face, AttrData::Bool(vec![true; n])).map_err(err)?; Ok(MeshData::wrap(m))
}
/// Centre of mass, of the surface or of the volume inside.
#[pyfunction] fn mesh_center(m: &Bound<'_, PyAny>, volume: bool) -> PyResult<[f32; 3]> {
    let m = get(m)?; let mut s = glam::DVec3::ZERO; let mut w = 0.0; for t in m.loop_tris() { let [a, b, c] = t.corners.map(|c| m.positions[m.corner_vert[c as usize] as usize].as_dvec3()); if volume { let v = a.dot(b.cross(c)); s += (a + b + c) * v / 4.0; w += v; } else { let v = (b - a).cross(c - a).length(); s += (a + b + c) * v / 3.0; w += v; } }
    if w == 0.0 { return Err(PyRuntimeError::new_err("the mesh has no area or volume")); } Ok((s / w).as_vec3().to_array())
}
/// Takes parts out of a mesh as new ones: SELECTED faces, all but the first MATERIAL, all but the first LOOSE part.
#[pyfunction] fn separate(m: &Bound<'_, PyAny>, how: &str) -> PyResult<Vec<MeshData>> {
    let how = how.to_string();
    let parts = work(m, move |m| {
        let n = m.faces_len(); let mut group = vec![0usize; n];
        match how.as_str() {
            "SELECTED" => { if let Some(s) = m.bools(".select_poly", Domain::Face) { for f in 0..n { group[f] = s[f] as usize; } } }
            "MATERIAL" => { let mut ids: Vec<usize> = vec![]; for (f, g) in group.iter_mut().enumerate() { let k = m.material_index(f); *g = ids.iter().position(|x| *x == k).unwrap_or_else(|| { ids.push(k); ids.len() - 1 }); } }
            "LOOSE" => { let mut up: Vec<u32> = (0..m.verts_len() as u32).collect(); fn root(u: &mut [u32], mut i: u32) -> u32 { while u[i as usize] != i { u[i as usize] = u[u[i as usize] as usize]; i = u[i as usize]; } i } for e in &m.edges { let (a, b) = (root(&mut up, e[0]), root(&mut up, e[1])); up[a.max(b) as usize] = a.min(b); } let mut ids: HashMap<u32, usize> = HashMap::new(); for (f, g) in group.iter_mut().enumerate() { let r = root(&mut up, m.face_verts(f)[0]); let k = ids.len(); *g = *ids.entry(r).or_insert(k); } }
            k => return Err(XenError::invalid(format!("separate by '{k}' is not one of SELECTED, MATERIAL, LOOSE"))),
        }
        let count = group.iter().max().map_or(0, |g| g + 1); let mut out = vec![]; let all = m.clone();
        let only = |keep: &dyn Fn(usize) -> bool| -> Result<Mesh> { let mut p = all.clone(); let dead: Vec<u32> = (0..n).filter(|f| !keep(*f)).map(|f| f as u32).collect(); xen_mesh::ops::delete(&mut p, &xen_mesh::ops::Geom { faces: dead, ..Default::default() }, xen_mesh::ops::DeleteContext::Faces)?; Ok(p) };
        for g in 1..count { out.push(only(&|f| group[f] == g)?); } if count > 1 { *m = only(&|f| group[f] == 0)?; } Ok(out)
    })?;
    Ok(parts.into_iter().map(MeshData::wrap).collect())
}
pub fn register(m: &Bound<'_, PyModule>) -> PyResult<()> { macro_rules! f { ($($n:ident)*) => { $(m.add_function(wrap_pyfunction!($n, m)?)?;)* } } f!(append_from remap automatic_weights primitive mesh_center separate); Ok(()) }

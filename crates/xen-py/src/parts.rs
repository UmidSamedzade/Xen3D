//! Lists inside datablocks: modifiers, constraints, nodes and links, bones, curves of actions, drivers, splines. All take the owning Struct.
use crate::doc::*;
use pyo3::{exceptions::*, prelude::*, types::*};
use std::collections::BTreeMap;
use xen_core::*;

fn gone() -> PyErr { PyReferenceError::new_err("this data has been removed") }
pub fn read<T>(s: &Bound<'_, Struct>, f: impl FnOnce(&Document, Option<DataRef>, &Loc) -> PyResult<T>) -> PyResult<T> { let s = s.get(); let st = s.doc.get().read(); s.check(&st)?; f(&st.doc, s.id, &s.location()) }
pub fn write<T>(s: &Bound<'_, Struct>, f: impl FnOnce(&mut Document, Option<DataRef>, &Loc) -> PyResult<T>) -> PyResult<T> { let s = s.get(); let loc = s.location(); let mut st = s.doc.get().write(); s.check(&st)?; f(&mut st.doc, s.id, &loc) }
fn object(d: &Document, id: Option<DataRef>) -> PyResult<&Object> { match id { Some(DataRef::Object(i)) => d.objects.get(i).ok_or_else(gone), _ => Err(PyTypeError::new_err("expected an object")) } }
fn object_mut(d: &mut Document, id: Option<DataRef>) -> PyResult<&mut Object> { match id { Some(DataRef::Object(i)) => d.objects.get_mut(i).ok_or_else(gone), _ => Err(PyTypeError::new_err("expected an object")) } }

// ---- modifiers ----
#[pyfunction] fn modifier_names(o: &Bound<'_, Struct>) -> PyResult<Vec<(String, String)>> { read(o, |d, id, _| Ok(object(d, id)?.modifiers.iter().map(|m| (m.name.clone(), m.kind.clone())).collect())) }
#[pyfunction] fn modifier_new(o: &Bound<'_, Struct>, name: &str, kind: &str) -> PyResult<String> { write(o, |d, id, _| { let o = object_mut(d, id)?; let n = unique_name(name, |s| o.modifiers.iter().any(|m| m.name == s)); o.modifiers.push(Modifier::new(&n, kind).map_err(err)?); Ok(n) }) }
#[pyfunction] fn modifier_remove(o: &Bound<'_, Struct>, name: &str) -> PyResult<()> { write(o, |d, id, _| { let m = &mut object_mut(d, id)?.modifiers; let n = m.len(); m.retain(|m| m.name != name); if m.len() == n { return Err(PyRuntimeError::new_err(format!("modifier '{name}' not found"))); } Ok(()) }) }
#[pyfunction] fn modifier_move(o: &Bound<'_, Struct>, from: usize, to: usize) -> PyResult<()> { write(o, |d, id, _| { let m = &mut object_mut(d, id)?.modifiers; if from >= m.len() || to >= m.len() { return Err(PyRuntimeError::new_err("modifier index out of range")); } let x = m.remove(from); m.insert(to, x); Ok(()) }) }
#[pyfunction] fn modifier_rename(o: &Bound<'_, Struct>, name: &str, to: &str) -> PyResult<String> { write(o, |d, id, _| { let m = &mut object_mut(d, id)?.modifiers; let n = unique_name(to, |s| s != name && m.iter().any(|m| m.name == s)); m.iter_mut().find(|m| m.name == name).ok_or_else(gone)?.name = n.clone(); Ok(n) }) }

// ---- constraints of an object or of a pose bone ----
fn cons<'a>(d: &'a Document, id: Option<DataRef>, loc: &Loc) -> PyResult<&'a [Constraint]> { let o = object(d, id)?; Ok(match loc { Loc::PoseBone(b) => o.pose.get(b).map(|p| &p.constraints[..]).unwrap_or(&[]), _ => &o.constraints }) }
fn cons_mut<'a>(d: &'a mut Document, id: Option<DataRef>, loc: &Loc) -> PyResult<&'a mut Vec<Constraint>> { let o = object_mut(d, id)?; Ok(match loc { Loc::PoseBone(b) => &mut o.pose.entry(b.clone()).or_insert_with(xen_anim::path::new_pose_bone).constraints, _ => &mut o.constraints }) }
#[pyfunction] fn constraint_names(o: &Bound<'_, Struct>) -> PyResult<Vec<(String, String)>> { read(o, |d, id, l| Ok(cons(d, id, l)?.iter().map(|c| (c.name.clone(), c.kind.clone())).collect())) }
#[pyfunction] fn constraint_new(o: &Bound<'_, Struct>, kind: &str) -> PyResult<String> {
    let schema = format!("constraints/{kind}"); if xen_core::schema::type_def(&schema).is_none() { return Err(PyTypeError::new_err(format!("constraint type '{kind}' is not one of {}", xen_core::schema::type_names("constraints").join(", ")))); }
    let base = xen_core::schema::default_of(&schema, "name").and_then(|n| n.as_str()).unwrap_or(kind).to_string();
    write(o, |d, id, l| { let c = cons_mut(d, id, l)?; let n = unique_name(&base, |s| c.iter().any(|c| c.name == s)); let mut props = PropBag::new(schema); if kind == "CHILD_OF" && matches!(l, Loc::PoseBone(_)) { props.set("owner_space", PropValue::Str("POSE".into())).map_err(err)?; } c.push(Constraint { name: n.clone(), kind: kind.into(), mute: false, influence: 1.0, props, targets: vec![] }); Ok(n) })
}
#[pyfunction] fn constraint_remove(o: &Bound<'_, Struct>, name: &str) -> PyResult<()> { write(o, |d, id, l| { let c = cons_mut(d, id, l)?; let n = c.len(); c.retain(|c| c.name != name); if c.len() == n { return Err(PyRuntimeError::new_err(format!("constraint '{name}' not found"))); } Ok(()) }) }
#[pyfunction] fn constraint_move(o: &Bound<'_, Struct>, from: usize, to: usize) -> PyResult<()> { write(o, |d, id, l| { let c = cons_mut(d, id, l)?; if from >= c.len() || to >= c.len() { return Err(PyRuntimeError::new_err("constraint index out of range")); } let x = c.remove(from); c.insert(to, x); Ok(()) }) }
#[pyfunction] fn constraint_rename(o: &Bound<'_, Struct>, name: &str, to: &str) -> PyResult<String> { write(o, |d, id, l| { let c = cons_mut(d, id, l)?; let n = unique_name(to, |s| s != name && c.iter().any(|c| c.name == s)); c.iter_mut().find(|c| c.name == name).ok_or_else(gone)?.name = n.clone(); Ok(n) }) }
/// Targets of an ARMATURE constraint: their number after `add` new ones and the removal of `remove`.
#[pyfunction]
#[pyo3(signature = (c, add=0, remove=None))]
fn constraint_targets(c: &Bound<'_, Struct>, add: usize, remove: Option<usize>) -> PyResult<usize> { write(c, |d, id, l| { let c = constraint_mut(d, id, l).ok_or_else(gone)?; for _ in 0..add { c.targets.push(ConstraintTarget { object: None, bone: String::new(), weight: 1.0 }); } if let Some(i) = remove { if i < c.targets.len() { c.targets.remove(i); } } Ok(c.targets.len()) }) }

// ---- nodes ----
fn tree(d: &Document, id: Option<DataRef>) -> PyResult<&NodeTree> { tree_ref(d, id).ok_or_else(|| PyTypeError::new_err("this datablock has no node tree")) }
pub fn tree_m(d: &mut Document, id: Option<DataRef>) -> PyResult<&mut NodeTree> { tree_mut(d, id).ok_or_else(|| PyTypeError::new_err("this datablock has no node tree")) }
#[pyfunction] fn node_names(t: &Bound<'_, Struct>) -> PyResult<Vec<(String, String)>> { read(t, |d, id, _| Ok(tree(d, id)?.nodes.iter().map(|(n, x)| (n.clone(), x.idname.clone())).collect())) }
#[pyfunction]
#[pyo3(signature = (t, idname, name=None))]
fn node_new(t: &Bound<'_, Struct>, idname: &str, name: Option<&str>) -> PyResult<String> { write(t, |d, id, _| tree_m(d, id)?.add(idname, name).map_err(err)) }
#[pyfunction] fn node_remove(t: &Bound<'_, Struct>, name: &str) -> PyResult<()> { write(t, |d, id, _| { let t = tree_m(d, id)?; if t.active.as_deref() == Some(name) { t.active = None; } t.remove(name).map(|_| ()).ok_or_else(|| PyRuntimeError::new_err(format!("unable to locate node '{name}' in node tree"))) }) }
#[pyfunction] fn node_clear(t: &Bound<'_, Struct>) -> PyResult<()> { write(t, |d, id, _| { *tree_m(d, id)? = NodeTree::default(); Ok(()) }) }
#[pyfunction] fn node_rename(t: &Bound<'_, Struct>, name: &str, to: &str) -> PyResult<String> {
    write(t, |d, id, _| {
        let t = tree_m(d, id)?; let n = unique_name(to, |s| s != name && t.nodes.contains_key(s)); if n == name { return Ok(n); } let (i, _, x) = t.nodes.shift_remove_full(name).ok_or_else(gone)?; t.nodes.shift_insert(i, n.clone(), x);
        for l in &mut t.links { if l.from_node == name { l.from_node.clone_from(&n); } if l.to_node == name { l.to_node.clone_from(&n); } } for x in t.nodes.values_mut() { if matches!(x.props.values.get("paired_output"), Some(PropValue::Str(p)) if p == name) { x.props.set_raw("paired_output", PropValue::Str(n.clone())); } } if t.active.as_deref() == Some(name) { t.active = Some(n.clone()); } Ok(n)
    })
}
#[pyfunction]
#[pyo3(signature = (t, set=None))]
fn node_active(t: &Bound<'_, Struct>, set: Option<&str>) -> PyResult<Option<String>> { if let Some(s) = set { write(t, |d, id, _| { tree_m(d, id)?.active = (!s.is_empty()).then(|| s.to_string()); Ok(()) })?; } read(t, |d, id, _| Ok(tree(d, id)?.active.clone())) }
/// (name, identifier, kind) of a node's inputs or outputs.
#[pyfunction] fn node_sockets(t: &Bound<'_, Struct>, node: &str, output: bool) -> PyResult<Vec<(String, String, String)>> { read(t, |d, id, _| { let n = tree(d, id)?.nodes.get(node).ok_or_else(gone)?; Ok((if output { &n.outputs } else { &n.inputs }).iter().map(|s| (s.name.clone(), s.identifier.clone(), s.kind.clone())).collect()) }) }
/// Replaces a node's sockets, keeping the values of those whose identifier stays: groups follow their interface.
#[pyfunction] fn node_sync_group(t: &Bound<'_, Struct>, node: &str) -> PyResult<()> {
    write(t, |d, id, _| {
        let own = match id { Some(DataRef::NodeGroup(g)) => Some(g), _ => None }; let x = tree(d, id)?.nodes.get(node).ok_or_else(gone)?;
        let g = match x.idname.as_str() { "NodeGroupInput" | "NodeGroupOutput" => own, _ => x.group }; let Some(g) = g.and_then(|g| d.node_groups.get(g)) else { return Ok(()) };
        let extra = Socket { name: String::new(), identifier: "__extend__".into(), kind: "CUSTOM".into(), default: PropValue::None, hide_value: false };
        let (ins, outs) = match x.idname.as_str() { "NodeGroupInput" => (vec![], [g.inputs.clone(), vec![extra]].concat()), "NodeGroupOutput" => ([g.outputs.clone(), vec![extra]].concat(), vec![]), _ => (g.inputs.clone(), g.outputs.clone()) };
        let t = tree_m(d, id)?; let old = t.nodes.get(node).ok_or_else(gone)?.clone(); let keep = |new: Vec<Socket>, old: &[Socket]| new.into_iter().map(|mut s| { if let Some(o) = old.iter().find(|o| o.identifier == s.identifier && o.kind == s.kind) { s.default = o.default.clone(); } s }).collect::<Vec<_>>();
        let (ins, outs) = (keep(ins, &old.inputs), keep(outs, &old.outputs));
        t.links.retain_mut(|l| { let go = |i: &mut usize, old: &[Socket], new: &[Socket]| match old.get(*i).and_then(|o| new.iter().position(|n| n.identifier == o.identifier)) { Some(k) => { *i = k; true } None => false }; (l.to_node != node || go(&mut l.to_socket, &old.inputs, &ins)) && (l.from_node != node || go(&mut l.from_socket, &old.outputs, &outs)) });
        let n = t.nodes.get_mut(node).ok_or_else(gone)?; n.inputs = ins; n.outputs = outs; Ok(())
    })
}
#[pyfunction] fn links(t: &Bound<'_, Struct>) -> PyResult<Vec<(String, usize, String, usize)>> { read(t, |d, id, _| Ok(tree(d, id)?.links.iter().map(|l| (l.from_node.clone(), l.from_socket, l.to_node.clone(), l.to_socket)).collect())) }
#[pyfunction] fn link_new(t: &Bound<'_, Struct>, from: &str, from_socket: usize, to: &str, to_socket: usize) -> PyResult<()> { write(t, |d, id, _| tree_m(d, id)?.link(from, from_socket, to, to_socket).map_err(err)) }
#[pyfunction] fn link_remove(t: &Bound<'_, Struct>, from: &str, from_socket: usize, to: &str, to_socket: usize) -> PyResult<()> { write(t, |d, id, _| { let l = &mut tree_m(d, id)?.links; let i = l.iter().position(|l| l.from_node == from && l.from_socket == from_socket && l.to_node == to && l.to_socket == to_socket).ok_or_else(|| PyRuntimeError::new_err("Error: Unable to locate link in node tree"))?; l.remove(i); Ok(()) }) }
/// Group interface: `edit` is ("add", kind, name, socket kind, default), ("remove", identifier) or ("clear",). Returns (input?, name, identifier, kind).
#[pyfunction]
#[pyo3(signature = (g, edit=None))]
#[allow(clippy::type_complexity)]
fn interface(g: &Bound<'_, Struct>, edit: Option<&Bound<'_, PyTuple>>) -> PyResult<Vec<(bool, String, String, String)>> {
    if let Some(e) = edit {
        let op: String = e.get_item(0)?.extract()?;
        let new = if op == "add" { Some((e.get_item(1)?.extract::<bool>()?, Socket { name: e.get_item(2)?.extract()?, identifier: String::new(), kind: e.get_item(3)?.extract()?, default: from_py(&e.get_item(4)?)?, hide_value: false })) } else { None }; let ident: String = if op == "remove" { e.get_item(1)?.extract()? } else { String::new() };
        write(g, |d, id, _| {
            let Some(DataRef::NodeGroup(i)) = id else { return Err(PyTypeError::new_err("expected a node group")) }; let g = d.node_groups.get_mut(i).ok_or_else(gone)?;
            if let Some((input, mut s)) = new { let most = g.inputs.iter().chain(&g.outputs).filter_map(|s| s.identifier.strip_prefix("Socket_")?.parse::<i64>().ok()).max().map_or(0, |n| n + 1); let n = g.interface.get("next").and_then(|v| v.as_i64()).unwrap_or(0).max(most); g.interface.insert("next".into(), PropValue::Int(n + 1)); s.identifier = format!("Socket_{n}"); if input { g.inputs.push(s) } else { g.outputs.push(s) } }
            else if op == "clear" { g.inputs.clear(); g.outputs.clear(); } else { g.inputs.retain(|s| s.identifier != ident); g.outputs.retain(|s| s.identifier != ident); } Ok(())
        })?;
    }
    read(g, |d, id, _| { let Some(DataRef::NodeGroup(i)) = id else { return Err(PyTypeError::new_err("expected a node group")) }; let g = d.node_groups.get(i).ok_or_else(gone)?; Ok(g.outputs.iter().map(|s| (false, s.name.clone(), s.identifier.clone(), s.kind.clone())).chain(g.inputs.iter().map(|s| (true, s.name.clone(), s.identifier.clone(), s.kind.clone()))).collect()) })
}

// ---- armatures ----
fn arm(d: &Document, id: Option<DataRef>) -> PyResult<&Armature> { match id { Some(DataRef::Armature(i)) => d.armatures.get(i).ok_or_else(gone), _ => Err(PyTypeError::new_err("expected an armature")) } }
fn arm_mut(d: &mut Document, id: Option<DataRef>) -> PyResult<&mut Armature> { match id { Some(DataRef::Armature(i)) => d.armatures.get_mut(i).ok_or_else(gone), _ => Err(PyTypeError::new_err("expected an armature")) } }
#[pyfunction] fn bone_names(a: &Bound<'_, Struct>) -> PyResult<Vec<(String, Option<String>)>> { read(a, |d, id, _| Ok(arm(d, id)?.bones.iter().map(|b| (b.name.clone(), b.parent.clone())).collect())) }
#[pyfunction] fn bone_new(a: &Bound<'_, Struct>, name: &str) -> PyResult<String> {
    write(a, |d, id, _| { let a = arm_mut(d, id)?; let n = unique_name(if name.is_empty() { "Bone" } else { name }, |s| a.bones.iter().any(|b| b.name == s)); a.bones.push(Bone { name: n.clone(), parent: None, use_connect: false, head: Vec3::ZERO, tail: Vec3::ZERO, roll: 0.0, use_deform: true, head_radius: 0.1, tail_radius: 0.05, envelope_distance: 0.25, inherit_scale: "FULL".into(), use_inherit_rotation: true, use_local_location: true, collections: vec![], props: PropBag::new("types/Bone"), custom: Default::default() }); Ok(n) })
}
#[pyfunction] fn bone_remove(a: &Bound<'_, Struct>, name: &str) -> PyResult<()> { write(a, |d, id, _| { let a = arm_mut(d, id)?; let n = a.bones.len(); a.bones.retain(|b| b.name != name); if a.bones.len() == n { return Err(PyRuntimeError::new_err(format!("bone '{name}' not found"))); } for b in &mut a.bones { if b.parent.as_deref() == Some(name) { b.parent = None; b.use_connect = false; } } Ok(()) }) }
/// Renames a bone and everything that names it: children, vertex groups, constraints, drivers, animation, bone parents.
#[pyfunction] fn bone_rename(a: &Bound<'_, Struct>, name: &str, to: &str) -> PyResult<String> {
    write(a, |d, id, _| {
        let Some(DataRef::Armature(aid)) = id else { return Err(PyTypeError::new_err("expected an armature")) }; let a = arm_mut(d, id)?; let n = unique_name(to, |s| s != name && a.bones.iter().any(|b| b.name == s)); if n == name { return Ok(n); }
        for b in &mut a.bones { if b.name == name { b.name.clone_from(&n); } if b.parent.as_deref() == Some(name) { b.parent = Some(n.clone()); } for k in ["bbone_custom_handle_start", "bbone_custom_handle_end"] { if b.props.str(k) == name { b.props.set_raw(k, n.as_str()); } } }
        let users: Vec<Id<Object>> = d.objects.iter().filter(|o| o.1.data == ObjectData::Armature(aid)).map(|o| o.0).collect(); let mut meshes = vec![]; let (q, r) = (format!("bones[\"{name}\"]"), format!("bones[\"{n}\"]"));
        let fix = |c: &mut Constraint| { if c.props.object("target").is_some_and(|t| users.contains(&t)) && c.props.str("subtarget") == name { c.props.set_raw("subtarget", n.as_str()); } if c.props.object("pole_target").is_some_and(|t| users.contains(&t)) && c.props.str("pole_subtarget") == name { c.props.set_raw("pole_subtarget", n.as_str()); } for t in &mut c.targets { if t.object.is_some_and(|o| users.contains(&o)) && t.bone == name { t.bone.clone_from(&n); } } };
        let mut actions = vec![];
        for i in d.objects.ids() {
            let Some(o) = d.objects.get_mut(i) else { continue }; let mine = users.contains(&i);
            if mine { if let Some(p) = o.pose.remove(name) { o.pose.insert(n.clone(), p); } if let Some(a) = o.anim.action { actions.push(a); } }
            if o.parent.is_some_and(|p| users.contains(&p)) && o.parent_bone.as_deref() == Some(name) { o.parent_bone = Some(n.clone()); }
            if o.modifiers.iter().any(|m| m.kind == "ARMATURE" && m.props.object("object").is_some_and(|t| users.contains(&t))) { if let ObjectData::Mesh(m) = o.data { meshes.push(m); } }
            o.constraints.iter_mut().for_each(fix); for p in o.pose.values_mut() { p.constraints.iter_mut().for_each(fix); }
            for dr in &mut o.anim.drivers { if mine { dr.data_path = dr.data_path.replace(&q, &r); } for t in dr.vars.iter_mut().flat_map(|v| &mut v.targets) { if matches!(t.id, Some(DataRef::Object(x)) if users.contains(&x)) { t.data_path = t.data_path.replace(&q, &r); if t.bone == name { t.bone.clone_from(&n); } } } }
        }
        for m in meshes { if d.meshes.get(m).is_some_and(|m| m.vertex_groups.iter().any(|g| g == name)) { if let Some(m) = d.mesh_mut(m) { for g in &mut m.vertex_groups { if g == name { g.clone_from(&n); } } } } }
        for a in actions { if let Some(a) = d.actions.get_mut(a) { for c in &mut a.curves { c.data_path = c.data_path.replace(&q, &r); if c.group == name { c.group.clone_from(&n); } } } }
        Ok(n)
    })
}
/// Leaves edit mode: orders parents first, joins connected bones to their parents and drops bones without length, as Blender does.
#[pyfunction] fn bones_finish(a: &Bound<'_, Struct>) -> PyResult<()> {
    write(a, |d, id, _| {
        let a = arm_mut(d, id)?;
        loop { let Some(i) = a.bones.iter().position(|b| b.head.distance_squared(b.tail) <= 1e-12) else { break }; let b = a.bones.remove(i); for c in &mut a.bones { if c.parent.as_ref() == Some(&b.name) { c.parent.clone_from(&b.parent); } } }
        a.sort_bones(); let tails: BTreeMap<String, Vec3> = a.bones.iter().map(|b| (b.name.clone(), b.tail)).collect(); for b in &mut a.bones { if b.use_connect { if let Some(t) = b.parent.as_ref().and_then(|p| tails.get(p)) { b.head = *t; } } } Ok(())
    })
}
/// The roll that turns the bone's Z axis towards `axis`.
#[pyfunction] fn align_roll(a: &Bound<'_, Struct>, bone: &str, axis: [f32; 3]) -> PyResult<f32> { read(a, |d, id, _| Ok(xen_anim::align_roll(arm(d, id)?.bone(bone).ok_or_else(gone)?, axis.into()))) }
#[pyfunction] fn roll_from_matrix(m: &Bound<'_, PyAny>) -> PyResult<f32> { Ok(xen_anim::roll_from_matrix(&Mat3::from_mat4(crate::mesh::mat4(m)?))) }
/// Rest matrix of a loose bone given by head, tail and roll.
#[pyfunction] fn bone_matrix(py: Python<'_>, head: [f32; 3], tail: [f32; 3], roll: f32) -> PyResult<Py<PyAny>> { let mut a = Armature { name: String::new(), bones: vec![], rest_position: true, props: PropBag::default(), anim: Default::default(), custom: Default::default() }; a.bones.push(Bone { name: "b".into(), parent: None, use_connect: false, head: head.into(), tail: tail.into(), roll, use_deform: true, head_radius: 0.1, tail_radius: 0.1, envelope_distance: 0.0, inherit_scale: "FULL".into(), use_inherit_rotation: true, use_local_location: true, collections: vec![], props: PropBag::default(), custom: Default::default() }); Ok(to_py(py, &mat_value(&crate::rig::rest_matrix(&a.bones[0])))?.unbind()) }

// ---- actions and drivers ----
/// (data path, index, group, slot) of every curve.
#[pyfunction] fn curve_list(a: &Bound<'_, Struct>) -> PyResult<Vec<(String, u32, String, String)>> { read(a, |d, id, _| Ok(action(d, id).ok_or_else(gone)?.curves.iter().map(|c| (c.data_path.clone(), c.array_index, c.group.clone(), c.slot.clone())).collect())) }
#[pyfunction] fn curve_new(a: &Bound<'_, Struct>, path: &str, index: u32, group: &str, slot: &str) -> PyResult<usize> { write(a, |d, id, _| { let c = &mut action_mut(d, id).ok_or_else(gone)?.curves; if c.iter().any(|c| c.data_path == path && c.array_index == index && c.slot == slot) { return Err(PyRuntimeError::new_err(format!("F-Curve '{path}[{index}]' already exists"))); } c.push(FCurve { data_path: path.into(), array_index: index, group: group.into(), slot: slot.into(), extrapolation: "CONSTANT".into(), mute: false, keys: vec![], cycles: false, ..Default::default() }); Ok(c.len() - 1) }) }
#[pyfunction] fn curve_remove(a: &Bound<'_, Struct>, i: usize) -> PyResult<()> { write(a, |d, id, _| { let c = &mut action_mut(d, id).ok_or_else(gone)?.curves; if i < c.len() { c.remove(i); } Ok(()) }) }
/// Sets a key at `frame` (replacing one there) and returns its position.
#[pyfunction]
#[pyo3(signature = (c, frame, value, interpolation="BEZIER", handle="AUTO_CLAMPED"))]
fn key_insert(c: &Bound<'_, Struct>, frame: f32, value: f32, interpolation: &str, handle: &str) -> PyResult<usize> {
    write(c, |d, id, l| crate::anim::with_curve(d, id, &crate::anim::at_of(l).ok_or_else(gone)?, |c| { let at = c.keys.partition_point(|k| k.frame < frame - 0.01);
        if let Some(k) = c.keys.get_mut(at).filter(|k| (k.frame - frame).abs() <= 0.01) { let dy = value - k.value; k.value = value; k.handle_left[1] += dy; k.handle_right[1] += dy; }
        else { let interpolation = if at > 0 { c.keys[at - 1].interpolation.clone() } else { interpolation.into() }; c.keys.insert(at, Keyframe { frame, value, handle_left: [frame - 1.0, value], handle_right: [frame + 1.0, value], interpolation, easing: "AUTO".into(), handle_left_type: handle.into(), handle_right_type: handle.into(), more: KeyMore { select: 7, ..Default::default() }, ..Default::default() }); }
        xen_anim::recalc_handles(c); Ok(at)
    }))
}
/// Adds `n` blank keys at the end, as `keyframe_points.add`.
#[pyfunction] fn keys_add(c: &Bound<'_, Struct>, n: usize) -> PyResult<()> { write(c, |d, id, l| crate::anim::with_curve(d, id, &crate::anim::at_of(l).ok_or_else(gone)?, |c| { for _ in 0..n { c.keys.push(Keyframe { frame: 0.0, value: 0.0, handle_left: [0.0; 2], handle_right: [0.0; 2], interpolation: "BEZIER".into(), easing: "AUTO".into(), handle_left_type: "FREE".into(), handle_right_type: "FREE".into(), ..Default::default() }); } Ok(()) })) }
#[pyfunction] fn key_remove_at(c: &Bound<'_, Struct>, i: usize) -> PyResult<()> { write(c, |d, id, l| crate::anim::with_curve(d, id, &crate::anim::at_of(l).ok_or_else(gone)?, |c| { if i < c.keys.len() { c.keys.remove(i); } Ok(()) })) }
/// Sorts the keys and lays their handles. With `merge` the last of keys on one frame stays.
#[pyfunction]
#[pyo3(signature = (c, merge=false))]
fn curve_update(c: &Bound<'_, Struct>, merge: bool) -> PyResult<()> { write(c, |d, id, l| crate::anim::with_curve(d, id, &crate::anim::at_of(l).ok_or_else(gone)?, |c| { c.keys.sort_by(|a, b| a.frame.total_cmp(&b.frame)); if merge { c.keys.dedup_by(|b, a| { let s = b.frame - a.frame <= 0.01; if s { std::mem::swap(a, b); } s }); } xen_anim::recalc_handles(c); Ok(()) })) }
#[pyfunction] fn curve_eval(c: &Bound<'_, Struct>, frame: f32) -> PyResult<f32> { read(c, |d, id, l| match l { Loc::FCurve(i) => Ok(xen_anim::eval_fcurve(action(d, id).and_then(|a| a.curves.get(*i)).ok_or_else(gone)?, frame)), l => Ok(xen_anim::eval_fcurve(&crate::anim::at_of(l).and_then(|a| crate::anim::curve(d, id, &a)).ok_or_else(gone)?, frame)) }) }
/// All keys as a flat list of frame, value pairs; pass values to overwrite them.
#[pyfunction]
#[pyo3(signature = (c, set=None))]
fn key_values(c: &Bound<'_, Struct>, set: Option<Vec<f32>>) -> PyResult<Vec<f32>> { write(c, |d, id, l| crate::anim::with_curve(d, id, &crate::anim::at_of(l).ok_or_else(gone)?, |c| { if let Some(v) = set { if v.len() != c.keys.len() * 2 { return Err(PyTypeError::new_err(format!("{} values for {} keys", v.len(), c.keys.len()))); } for (k, x) in c.keys.iter_mut().zip(v.as_chunks::<2>().0) { [k.frame, k.value] = *x; } } Ok(c.keys.iter().flat_map(|k| [k.frame, k.value]).collect()) })) }
/// The datablock's action; pass a handle to assign one, 0 or less to clear it.
#[pyfunction]
#[pyo3(signature = (s, set=None, slot=None))]
fn anim_action(s: &Bound<'_, Struct>, set: Option<i64>, slot: Option<String>) -> PyResult<(Option<i64>, String)> {
    if set.is_some() || slot.is_some() { write(s, |d, id, _| { let a = anim_mut(d, id).ok_or_else(|| PyTypeError::new_err("this datablock cannot be animated"))?; if let Some(h) = set { a.action = if h < 0 { None } else { match data_ref(h)? { DataRef::Action(i) => Some(i), _ => return Err(PyTypeError::new_err("expected an action")) } }; } if let Some(s) = slot { a.action_slot = s; } Ok(()) })?; }
    read(s, |d, id, _| Ok(anim_ref(d, id).map(|a| (a.action.filter(|x| d.actions.contains(*x)).map(|x| handle(DataRef::Action(x))), a.action_slot.clone())).unwrap_or_default()))
}
/// (path, index) of every driver.
#[pyfunction] fn driver_list(s: &Bound<'_, Struct>) -> PyResult<Vec<(String, u32)>> { read(s, |d, id, _| Ok(anim_ref(d, id).map(|a| a.drivers.iter().map(|d| (d.data_path.clone(), d.array_index)).collect()).unwrap_or_default())) }
/// A driver for a property; the one it has, unless `again` asks for a second.
#[pyfunction]
#[pyo3(signature = (s, path, index, again=false))]
fn driver_new(s: &Bound<'_, Struct>, path: &str, index: u32, again: bool) -> PyResult<usize> { write(s, |d, id, _| { let a = anim_mut(d, id).ok_or_else(|| PyTypeError::new_err("this datablock cannot have drivers"))?; if !again && let Some(i) = a.drivers.iter().position(|d| d.data_path == path && d.array_index == index) { return Ok(i); } a.drivers.push(Driver { data_path: path.into(), array_index: index, kind: "SCRIPTED".into(), expression: String::new(), vars: vec![], keys: crate::anim::plain_line(), polynomial: vec![], mute: false, ..Default::default() }); Ok(a.drivers.len() - 1) }) }
#[pyfunction] fn driver_remove(s: &Bound<'_, Struct>, i: usize) -> PyResult<()> { write(s, |d, id, _| { let a = anim_mut(d, id).ok_or_else(gone)?; if i < a.drivers.len() { a.drivers.remove(i); } Ok(()) }) }
#[pyfunction]
#[pyo3(signature = (s, i, add=false, remove=None))]
fn driver_vars(s: &Bound<'_, Struct>, i: usize, add: bool, remove: Option<usize>) -> PyResult<usize> { write(s, |d, id, _| { let v = &mut anim_mut(d, id).and_then(|a| a.drivers.get_mut(i)).ok_or_else(gone)?.vars; if add { let n = unique_name("var", |s| v.iter().any(|x| x.name == s)).replace('.', "_"); v.push(DriverVar { name: n, kind: "SINGLE_PROP".into(), targets: vec![blank_target()] }); } if let Some(r) = remove { if r < v.len() { v.remove(r); } } Ok(v.len()) }) }

// ---- RNA paths ----
#[pyfunction] fn path_get<'p>(py: Python<'p>, s: &Bound<'p, Struct>, path: &str) -> PyResult<Bound<'p, PyAny>> { let v = read(s, |d, id, _| xen_anim::path::get(d, id, path).map_err(err))?; to_py(py, &v) }

// ---- curves ----
fn cv(d: &mut Document, id: Option<DataRef>) -> PyResult<&mut Curve> { match id { Some(DataRef::Curve(i)) => d.curves.get_mut(i).ok_or_else(gone), _ => Err(PyTypeError::new_err("expected a curve")) } }
fn point(w: f32) -> SplinePoint { SplinePoint { co: Vec3::ZERO, handle_left: Vec3::ZERO, handle_right: Vec3::ZERO, handle_left_type: "FREE".into(), handle_right_type: "FREE".into(), w, radius: 1.0, tilt: 0.0, flags: 0 } }
#[pyfunction] fn spline_new(c: &Bound<'_, Struct>, kind: &str) -> PyResult<usize> { write(c, |d, id, _| { let c = cv(d, id)?; let of = c.kind == "SURFACE"; c.splines.push(Spline { kind: kind.into(), points: vec![point(0.0)], cyclic: false, order: 4, use_endpoint: false, use_bezier: false, resolution: if of { 4 } else { 12 }, smooth: true, material_index: 0, across: of.then(Default::default) }); Ok(c.splines.len() - 1) }) }
#[pyfunction] fn spline_remove(c: &Bound<'_, Struct>, i: Option<usize>) -> PyResult<()> { write(c, |d, id, _| { let c = cv(d, id)?; match i { Some(i) if i < c.splines.len() => { c.splines.remove(i); } Some(_) => return Err(PyIndexError::new_err("no such spline")), None => c.splines.clear() } Ok(()) }) }
#[pyfunction] fn spline_kinds(c: &Bound<'_, Struct>) -> PyResult<Vec<(String, usize)>> { write(c, |d, id, _| Ok(cv(d, id)?.splines.iter().map(|s| (s.kind.clone(), s.points.len())).collect())) }
#[pyfunction] fn points_add(c: &Bound<'_, Struct>, i: usize, n: usize) -> PyResult<()> { write(c, |d, id, _| { let s = cv(d, id)?.splines.get_mut(i).ok_or_else(gone)?; let k = s.points.len() + n; s.points.resize(k, point(0.0)); Ok(()) }) }
/// Strands: replaces a hair curve's splines by `sizes` points each. Positions are flat xyz, radii one a point.
#[pyfunction] fn curves_fill(c: &Bound<'_, Struct>, sizes: Vec<usize>, co: &Bound<'_, PyAny>, radius: &Bound<'_, PyAny>, kind: &str) -> PyResult<()> { let (p, r) = (crate::mesh::to_v3(&crate::mesh::take_f32(co)?), crate::mesh::take_f32(radius)?); let n: usize = sizes.iter().sum(); if p.len() != n || r.len() != n { return Err(PyValueError::new_err(format!("{} positions and {} radii for {n} points", p.len(), r.len()))); } write(c, |d, id, _| { let c = cv(d, id)?; let mut k = 0; c.splines = sizes.iter().map(|&n| { let points = (k..k + n).map(|i| SplinePoint { co: p[i], radius: r[i], ..point(1.0) }).collect(); k += n; Spline { kind: kind.into(), points, cyclic: false, order: 4, use_endpoint: true, use_bezier: false, resolution: 12, smooth: true, material_index: 0, across: None } }).collect(); Ok(()) }) }

/// A named array of a hair curves block. `kind` is "<POINT|CURVE> <type>"; empty removes it; without values it only reads.
#[pyfunction]
#[pyo3(signature = (c, name, kind=None, values=None))]
fn curves_attr(c: &Bound<'_, Struct>, name: &str, kind: Option<&str>, values: Option<Vec<f64>>) -> PyResult<Vec<f64>> {
    write(c, |d, id, _| { let p = &mut cv(d, id)?.props; let t = format!("{name}.type"); if let Some(k) = kind { if k.is_empty() { p.values.remove(name); p.values.remove(t.as_str()); } else { p.set_raw(name, PropValue::Floats(values.unwrap_or_default())); p.set_raw(&t, PropValue::Str(k.into())); } } Ok(match p.values.get(name) { Some(PropValue::Floats(v)) => v.clone(), _ => vec![] }) })
}
#[pyfunction] fn curves_attrs(c: &Bound<'_, Struct>) -> PyResult<Vec<(String, String)>> { write(c, |d, id, _| Ok(cv(d, id)?.props.values.iter().filter_map(|(k, v)| match (k.strip_suffix(".type"), v) { (Some(n), PropValue::Str(s)) => Some((n.to_string(), s.to_string())), _ => None }).collect())) }

// ---- object material slots ----
/// The object's own material for a slot: -1 is an empty one, None means the slot shows the mesh's.
#[pyfunction]
#[pyo3(signature = (o, slot, set=None, clear=false))]
fn slot_override(o: &Bound<'_, Struct>, slot: u32, set: Option<i64>, clear: bool) -> PyResult<Option<i64>> { write(o, |d, id, _| { let o = object_mut(d, id)?; if clear { o.material_overrides.remove(&slot); } if let Some(m) = set { let m = if m < 0 { None } else { Some(m) }; let m = match m.map(data_ref).transpose()? { None => None, Some(DataRef::Material(i)) => Some(i), _ => return Err(PyTypeError::new_err("expected a material")) }; o.material_overrides.insert(slot, m); } Ok(o.material_overrides.get(&slot).map(|m| m.map(|i| handle(DataRef::Material(i))).unwrap_or(-1))) }) }

pub fn register(m: &Bound<'_, PyModule>) -> PyResult<()> {
    macro_rules! f { ($($n:ident)*) => { $(m.add_function(wrap_pyfunction!($n, m)?)?;)* } }
    f!(modifier_names modifier_new modifier_remove modifier_move modifier_rename constraint_names constraint_new constraint_remove constraint_move constraint_rename constraint_targets
        node_names node_new node_remove node_clear node_rename node_active node_sockets node_sync_group links link_new link_remove interface bone_names bone_new bone_remove bone_rename bones_finish align_roll roll_from_matrix bone_matrix
        curve_list curve_new curve_remove key_insert keys_add key_remove_at curve_update curve_eval key_values anim_action driver_list driver_new driver_remove driver_vars path_get
        spline_new spline_remove spline_kinds points_add curves_fill curves_attr curves_attrs slot_override);
    Ok(())
}

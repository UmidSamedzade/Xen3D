//! Simulations from Python: the settings groups of objects, particle systems, caches and baking.
use crate::doc::*;
use pyo3::{exceptions::*, prelude::*};
use xen_core::*;
use xen_eval::sim::{self, Which};

/// The bag that dotted names live in.
pub fn whole(d: &Document, id: Option<DataRef>, psys: Option<usize>) -> Option<&PropBag> { bag(d, id, &psys.map_or(Loc::Id, Loc::Particles)) }
/// Makes the settings group a value goes into. The three whose being there means something are made by operators alone.
pub fn ready(d: &mut Document, id: Option<DataRef>, loc: &Loc) {
    let new = |k: &str, kind: &str| (!matches!(k, "rigid_body" | "rigid_body_constraint" | "rigidbody_world")).then(|| xen_core::sim::group_type(kind, k)).flatten();
    match (loc, id) {
        (Loc::Nested(k), None | Some(DataRef::Scene)) => if let Some(t) = new(k, "") { d.scene.nested.entry(k.clone()).or_insert_with(|| PropBag::new(t)); },
        (Loc::Nested(k), Some(DataRef::Object(i))) => if let Some(t) = new(k, "") && let Some(o) = d.objects.get_mut(i) { o.nested.entry(k.clone()).or_insert_with(|| PropBag::new(t)); },
        (Loc::ModNested(m, k), Some(DataRef::Object(i))) => if let Some(m) = d.objects.get_mut(i).and_then(|o| o.modifiers.iter_mut().find(|x| x.name == *m)) && let Some(t) = new(k, &m.kind) { m.nested.entry(k.clone()).or_insert_with(|| PropBag::new(t)); },
        _ => {}
    }
}
fn read<T>(s: &Bound<'_, Struct>, f: impl FnOnce(&Document, Option<DataRef>, &Loc) -> PyResult<T>) -> PyResult<T> { let s = s.get(); let st = s.doc.get().read(); s.check(&st)?; f(&st.doc, s.id, &s.location()) }
fn write<T>(s: &Bound<'_, Struct>, f: impl FnOnce(&mut Document, Option<DataRef>, &Loc) -> PyResult<T>) -> PyResult<T> { let s = s.get(); let loc = s.location(); let mut st = s.doc.get().write(); s.check(&st)?; f(&mut st.doc, s.id, &loc) }
fn gone() -> PyErr { PyReferenceError::new_err("this data has been removed") }
type Groups = std::collections::BTreeMap<String, PropBag>;
fn groups<'a>(d: &'a Document, id: Option<DataRef>, loc: &Loc) -> PyResult<&'a Groups> { Ok(match (id, loc) { (None | Some(DataRef::Scene), _) => &d.scene.nested, (Some(DataRef::Object(i)), Loc::Modifier(m) | Loc::ModNested(m, _)) => &d.objects.get(i).and_then(|o| o.modifiers.iter().find(|x| x.name == *m)).ok_or_else(gone)?.nested, (Some(DataRef::Object(i)), _) => &d.objects.get(i).ok_or_else(gone)?.nested, _ => return Err(PyTypeError::new_err("this datablock has no settings groups")) }) }
fn groups_mut<'a>(d: &'a mut Document, id: Option<DataRef>, loc: &Loc) -> PyResult<&'a mut Groups> { Ok(match (id, loc) { (None | Some(DataRef::Scene), _) => &mut d.scene.nested, (Some(DataRef::Object(i)), Loc::Modifier(m) | Loc::ModNested(m, _)) => &mut d.objects.get_mut(i).and_then(|o| o.modifiers.iter_mut().find(|x| x.name == *m)).ok_or_else(gone)?.nested, (Some(DataRef::Object(i)), _) => &mut d.objects.get_mut(i).ok_or_else(gone)?.nested, _ => return Err(PyTypeError::new_err("this datablock has no settings groups")) }) }
/// Names of the settings groups that are there: of the scene, an object or a modifier.
#[pyfunction] fn settings_names(s: &Bound<'_, Struct>) -> PyResult<Vec<String>> { read(s, |d, id, l| Ok(groups(d, id, l)?.keys().cloned().collect())) }
#[pyfunction] fn settings_has(s: &Bound<'_, Struct>, name: &str) -> PyResult<bool> { read(s, |d, id, l| Ok(groups(d, id, l)?.contains_key(name))) }
/// Makes a settings group with Blender's defaults, or gives it another's values.
#[pyfunction] #[pyo3(signature = (s, name, like=None))]
fn settings_new(s: &Bound<'_, Struct>, name: &str, like: Option<&Bound<'_, Struct>>) -> PyResult<()> {
    let from = match like { Some(l) => read(l, |d, id, l| Ok(groups(d, id, l)?.get(name).cloned()))?, None => None };
    write(s, |d, id, l| { let kind = match (id, l) { (Some(DataRef::Object(i)), Loc::Modifier(m)) => d.objects.get(i).and_then(|o| o.modifiers.iter().find(|x| x.name == *m)).map(|m| m.kind.clone()).unwrap_or_default(), _ => String::new() }; let t = xen_core::sim::group_type(&kind, name).ok_or_else(|| PyKeyError::new_err(format!("no settings group '{name}'")))?; groups_mut(d, id, l)?.insert(name.into(), from.unwrap_or_else(|| PropBag::new(t))); Ok(()) })
}
/// Removes a settings group and those below it.
#[pyfunction] fn settings_remove(s: &Bound<'_, Struct>, name: &str) -> PyResult<()> { let below = format!("{name}."); write(s, |d, id, l| { groups_mut(d, id, l)?.retain(|k, _| k != name && !k.starts_with(&below)); Ok(()) }) }

// ---- particle systems ----
/// (name, settings) of an object's particle systems.
#[pyfunction] fn psys_list(o: &Bound<'_, Struct>) -> PyResult<Vec<(String, Option<Handle>)>> { read(o, |d, id, _| { let Some(DataRef::Object(i)) = id else { return Err(PyTypeError::new_err("expected an object")) }; Ok(d.objects.get(i).ok_or_else(gone)?.particles.iter().map(|p| (p.name.clone(), p.settings.map(|b| Handle { h: handle(DataRef::Block(b)) }))).collect()) }) }
/// Changes the list: adds a system, removes one, renames one or gives it other settings.
#[pyfunction] #[pyo3(signature = (o, add=None, remove=None, index=0, name=None, settings=None))]
fn psys_edit(o: &Bound<'_, Struct>, add: Option<String>, remove: Option<usize>, index: usize, name: Option<String>, settings: Option<i64>) -> PyResult<()> {
    let block = match settings.map(data_ref).transpose()? { Some(DataRef::Block(b)) => Some(b), None => None, _ => return Err(PyTypeError::new_err("expected particle settings")) };
    write(o, |d, id, _| { let Some(DataRef::Object(i)) = id else { return Err(PyTypeError::new_err("expected an object")) }; let p = &mut d.objects.get_mut(i).ok_or_else(gone)?.particles;
        if let Some(n) = add { p.push(ParticleSystem { name: n, settings: block, props: PropBag::new("types/ParticleSystem") }); return Ok(()); } if let Some(r) = remove { if r < p.len() { p.remove(r); } return Ok(()); }
        let s = p.get_mut(index).ok_or_else(gone)?; if let Some(n) = name { s.name = n; } if block.is_some() { s.settings = block; } Ok(()) })
}

// ---- caches ----
fn which(object: Option<i64>, name: Option<String>, bodies: bool) -> PyResult<Which> { Ok(Which { object: match object.map(data_ref).transpose()? { Some(DataRef::Object(i)) => Some(i), None => None, _ => return Err(PyTypeError::new_err("expected an object")) }, name, bodies }) }
/// (frames, baked, bytes in memory, on disk) of a simulation, None before its first frame.
#[pyfunction] #[pyo3(signature = (doc, object=None, name=None, bodies=false))]
fn sim_info(doc: &Bound<'_, Doc>, object: Option<i64>, name: Option<String>, bodies: bool) -> PyResult<Option<(usize, bool, usize, bool)>> { Ok(sim::info(&doc.get().read().doc, &which(object, name, bodies)?)) }
/// First and last frame of the caches.
#[pyfunction] #[pyo3(signature = (doc, object=None, name=None, bodies=false))]
fn sim_range(doc: &Bound<'_, Doc>, object: Option<i64>, name: Option<String>, bodies: bool) -> PyResult<Option<(i32, i32)>> { Ok(sim::range(&doc.get().read().doc, &which(object, name, bodies)?).map(|r| (r.start, r.end))) }
/// Simulates from the first frame to the last (or `to`) without touching the scene's own frame; gives what went wrong.
#[pyfunction] #[pyo3(signature = (doc, object=None, name=None, bodies=false, to=None))]
fn sim_run(py: Python<'_>, doc: &Bound<'_, Doc>, object: Option<i64>, name: Option<String>, bodies: bool, to: Option<i32>) -> PyResult<Vec<String>> { let w = which(object, name, bodies)?; let d = doc.get().read().doc.clone(); py.detach(|| sim::run(&d, &w, to)).map_err(err) }
/// Keeps what was simulated whatever changes (`on`), or forgets it. Gives the number of caches.
#[pyfunction] #[pyo3(signature = (doc, on, object=None, name=None, bodies=false))]
fn sim_keep(doc: &Bound<'_, Doc>, on: bool, object: Option<i64>, name: Option<String>, bodies: bool) -> PyResult<usize> { let w = which(object, name, bodies)?; let mut st = doc.get().write(); let n = if on { sim::keep(&mut st.doc, &w) } else { sim::free(&mut st.doc, &w) }; if on { sim::save(&st.doc).map_err(err)?; } Ok(n) }
#[pyfunction] fn sim_save(doc: &Bound<'_, Doc>) -> PyResult<()> { sim::save(&doc.get().read().doc).map_err(err) }
/// World matrices of rigid bodies at a frame as 16 floats each, columns first; None for those that animation leads.
#[pyfunction] fn sim_places(doc: &Bound<'_, Doc>, objects: Vec<i64>, frame: f32) -> PyResult<Vec<Option<[f32; 16]>>> { let st = doc.get().read(); let p = st.doc.sims.places(); objects.into_iter().map(|h| Ok(match data_ref(h)? { DataRef::Object(i) => p.at(i, frame).map(|m| m.to_cols_array()), _ => None })).collect() }
/// Kilograms per cubic metre of a material Blender knows by name.
#[pyfunction] fn density(material: &str) -> Option<f32> { xen_sim::rigid::density(material) }

pub fn register(m: &Bound<'_, PyModule>) -> PyResult<()> {
    for f in [wrap_pyfunction!(sim_apart, m)?, wrap_pyfunction!(fluid_cells, m)?, wrap_pyfunction!(fluid_grid, m)?, wrap_pyfunction!(settings_names, m)?, wrap_pyfunction!(settings_has, m)?, wrap_pyfunction!(settings_new, m)?, wrap_pyfunction!(settings_remove, m)?, wrap_pyfunction!(psys_list, m)?, wrap_pyfunction!(psys_edit, m)?, wrap_pyfunction!(sim_info, m)?, wrap_pyfunction!(sim_range, m)?, wrap_pyfunction!(sim_run, m)?, wrap_pyfunction!(sim_keep, m)?, wrap_pyfunction!(sim_save, m)?, wrap_pyfunction!(sim_places, m)?, wrap_pyfunction!(density, m)?, wrap_pyfunction!(particles, m)?, wrap_pyfunction!(hairs, m)?, wrap_pyfunction!(sown, m)?] { m.add_function(f)?; } Ok(())
}

// ---- particles ----
fn bytes<'p>(py: Python<'p>, v: &[f32]) -> Bound<'p, pyo3::types::PyBytes> { pyo3::types::PyBytes::new(py, bytemuck::cast_slice(v)) }
/// A system's particles at the scene's frame: (count, state, place, speed, turn, spin, birth, death, size) with the numbers as bytes of floats, None before the simulation's first frame. State: 0 unborn, 1 alive, 2 dead.
#[pyfunction] fn particles<'p>(py: Python<'p>, doc: &Bound<'p, Doc>, object: i64, index: usize, render: bool) -> PyResult<Option<Bound<'p, pyo3::types::PyDict>>> {
    let DataRef::Object(id) = data_ref(object)? else { return Err(PyTypeError::new_err("expected an object")) }; let d = doc.get().read().doc.clone(); let opt = xen_eval::EvalOptions { frame: d.scene.frame, render }; let Some(c) = py.detach(|| xen_eval::particles(&d, id, index, &opt)).map_err(err)? else { return Ok(None) }; let n = c.len(); let o = pyo3::types::PyDict::new(py);
    o.set_item("count", n)?; o.set_item("state", pyo3::types::PyBytes::new(py, &(0..n).map(|i| c.state(i) as u8).collect::<Vec<_>>()))?; o.set_item("location", bytes(py, bytemuck::cast_slice(&c.pos)))?; o.set_item("velocity", bytes(py, bytemuck::cast_slice(&c.vel)))?; o.set_item("rotation", bytes(py, &(0..n).flat_map(|i| { let q = c.rot(i); [q.w, q.x, q.y, q.z] }).collect::<Vec<_>>()))?; if !c.spin.is_empty() { o.set_item("angular_velocity", bytes(py, bytemuck::cast_slice(&c.spin)))?; }
    o.set_item("birth_time", bytes(py, &(0..n).map(|i| c.rules.birth(i, c.count)).collect::<Vec<_>>()))?; o.set_item("die_time", bytes(py, &(0..n).map(|i| c.die(i)).collect::<Vec<_>>()))?; o.set_item("size", bytes(py, &(0..n).map(|i| c.rules.size_of(i)).collect::<Vec<_>>()))?; Ok(Some(o))
}
/// A fluid domain's cells: how many each way and how wide in metres.
#[pyfunction] fn fluid_cells(py: Python<'_>, doc: &Bound<'_, Doc>, object: i64) -> PyResult<Option<([usize; 3], f32)>> { let DataRef::Object(id) = data_ref(object)? else { return Err(PyTypeError::new_err("expected an object")) }; let d = doc.get().read().doc.clone(); let opt = xen_eval::EvalOptions { frame: d.scene.frame, render: false }; py.detach(|| xen_eval::cells(&d, id, &opt)).map_err(err) }
/// A number field of a gas domain at the scene's frame: (cells each way, first cell, cells of the whole domain, times finer, floats as bytes), x fastest.
#[pyfunction] fn fluid_grid<'p>(py: Python<'p>, doc: &Bound<'p, Doc>, object: i64, name: &str) -> PyResult<Option<([usize; 3], [usize; 3], [usize; 3], usize, Bound<'p, pyo3::types::PyBytes>)>> {
    let DataRef::Object(id) = data_ref(object)? else { return Err(PyTypeError::new_err("expected an object")) }; let d = doc.get().read().doc.clone(); let opt = xen_eval::EvalOptions { frame: d.scene.frame, render: false }; let Some(s) = py.detach(|| xen_eval::fluid(&d, id, &opt)).map_err(err)? else { return Ok(None) }; let (g, n) = (s.u32s("grid"), s.u32s(&format!("{name}#"))); if g.len() < 6 || n.len() < 4 { return Ok(None); } let v = |a: &[u32]| [a[0] as usize, a[1] as usize, a[2] as usize]; Ok(Some((v(n), v(g), v(&g[3..]), n[3] as usize, bytes(py, s.f32s(name)))))
}
/// Gives a copy of a document simulations of its own; copies otherwise look at the same ones.
#[pyfunction] fn sim_apart(doc: &Bound<'_, Doc>) { doc.get().write().doc.sims = Default::default(); }
/// Hair of a system: (keys a guide, guide keys in the world, offsets of the strands drawn, their points in the world), numbers as bytes.
#[pyfunction] fn hairs<'p>(py: Python<'p>, doc: &Bound<'p, Doc>, object: i64, index: usize, render: bool) -> PyResult<Option<(usize, Bound<'p, pyo3::types::PyBytes>, Vec<u32>, Bound<'p, pyo3::types::PyBytes>, Bound<'p, pyo3::types::PyBytes>)>> {
    let DataRef::Object(id) = data_ref(object)? else { return Err(PyTypeError::new_err("expected an object")) }; let d = doc.get().read().doc.clone(); let opt = xen_eval::EvalOptions { frame: d.scene.frame, render }; let r = py.detach(|| xen_eval::hairs(&d, id, index, &opt)).map_err(err)?; Ok(r.map(|(k, g, s, q)| (k, bytes(py, bytemuck::cast_slice(&g)), s.offsets, bytes(py, bytemuck::cast_slice(&s.points)), bytes(py, bytemuck::cast_slice(&q)))))
}
/// What systems and instancers put into the scene: (object shown, object it belongs to, number, random, matrix as 16 floats, columns first).
#[pyfunction] fn sown(py: Python<'_>, doc: &Bound<'_, Doc>, render: bool) -> PyResult<Vec<(i64, i64, usize, u32, [f32; 16])>> {
    let d = doc.get().read().doc.clone(); let opt = xen_eval::EvalOptions { frame: d.scene.frame, render }; Ok(py.detach(|| xen_eval::sown(&d, &opt)).map_err(err)?.into_iter().map(|s| (handle(DataRef::Object(s.object)), handle(DataRef::Object(s.by)), s.number, s.random, s.matrix.to_cols_array())).collect())
}

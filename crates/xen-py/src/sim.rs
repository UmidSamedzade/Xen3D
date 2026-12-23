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
#[pyfunction] fn group_names(s: &Bound<'_, Struct>) -> PyResult<Vec<String>> { read(s, |d, id, l| Ok(groups(d, id, l)?.keys().cloned().collect())) }
#[pyfunction] fn group_has(s: &Bound<'_, Struct>, name: &str) -> PyResult<bool> { read(s, |d, id, l| Ok(groups(d, id, l)?.contains_key(name))) }
/// Makes a settings group with Blender's defaults, or gives it another's values.
#[pyfunction] #[pyo3(signature = (s, name, like=None))]
fn group_new(s: &Bound<'_, Struct>, name: &str, like: Option<&Bound<'_, Struct>>) -> PyResult<()> {
    let from = match like { Some(l) => read(l, |d, id, l| Ok(groups(d, id, l)?.get(name).cloned()))?, None => None };
    write(s, |d, id, l| { let kind = match (id, l) { (Some(DataRef::Object(i)), Loc::Modifier(m)) => d.objects.get(i).and_then(|o| o.modifiers.iter().find(|x| x.name == *m)).map(|m| m.kind.clone()).unwrap_or_default(), _ => String::new() }; let t = xen_core::sim::group_type(&kind, name).ok_or_else(|| PyKeyError::new_err(format!("no settings group '{name}'")))?; groups_mut(d, id, l)?.insert(name.into(), from.unwrap_or_else(|| PropBag::new(t))); Ok(()) })
}
/// Removes a settings group and those below it.
#[pyfunction] fn group_remove(s: &Bound<'_, Struct>, name: &str) -> PyResult<()> { let below = format!("{name}."); write(s, |d, id, l| { groups_mut(d, id, l)?.retain(|k, _| k != name && !k.starts_with(&below)); Ok(()) }) }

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
    for f in [wrap_pyfunction!(group_names, m)?, wrap_pyfunction!(group_has, m)?, wrap_pyfunction!(group_new, m)?, wrap_pyfunction!(group_remove, m)?, wrap_pyfunction!(psys_list, m)?, wrap_pyfunction!(psys_edit, m)?, wrap_pyfunction!(sim_info, m)?, wrap_pyfunction!(sim_range, m)?, wrap_pyfunction!(sim_run, m)?, wrap_pyfunction!(sim_keep, m)?, wrap_pyfunction!(sim_save, m)?, wrap_pyfunction!(sim_places, m)?, wrap_pyfunction!(density, m)?] { m.add_function(f)?; } Ok(())
}

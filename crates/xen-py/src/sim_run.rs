//! Simulations from Python: caches, baking, particles and fluids.
use crate::doc::*;
use pyo3::{exceptions::*, prelude::*};
use xen_core::*;
use xen_eval::sim::{self, Which};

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

pub fn register(m: &Bound<'_, PyModule>) -> PyResult<()> {
    for f in [wrap_pyfunction!(sim_apart, m)?, wrap_pyfunction!(fluid_cells, m)?, wrap_pyfunction!(fluid_grid, m)?, wrap_pyfunction!(sim_info, m)?, wrap_pyfunction!(sim_range, m)?, wrap_pyfunction!(sim_run, m)?, wrap_pyfunction!(sim_keep, m)?, wrap_pyfunction!(sim_save, m)?, wrap_pyfunction!(sim_places, m)?, wrap_pyfunction!(density, m)?, wrap_pyfunction!(particles, m)?, wrap_pyfunction!(hairs, m)?, wrap_pyfunction!(sown, m)?] { m.add_function(f)?; }
    Ok(())
}

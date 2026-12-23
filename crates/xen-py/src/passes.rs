//! Render passes: what the last render made besides the picture, and multilayer files.
use crate::doc::Doc;
use numpy::{IntoPyArray, PyArrayMethods};
use pyo3::{prelude::*, types::PyDict};
use std::sync::Mutex;
use xen_core::EvalScene;
use xen_render::{Frame, RenderOptions};

/// In file order: name, channels, pixels (rows bottom to top).
struct Last { layers: Vec<xen_io::image::ExrLayer>, size: [u32; 2], header: Vec<(String, String)> }
static LAST: Mutex<Option<Last>> = Mutex::new(None);
/// Keeps the passes of a finished render.
pub fn keep(f: &Frame, o: &RenderOptions, e: &EvalScene) {
    let mut done = std::collections::HashSet::new(); let layers = std::iter::once(&xen_render::Pass::Combined).chain(&o.passes).filter(|p| done.insert(**p)).filter_map(|p| { let (name, channels) = o.pass_name(*p); (!name.is_empty()).then_some(())?; Some(xen_io::image::ExrLayer { name, channels, pixels: f.passes.get(p)?.clone() }) }).collect();
    let layer = e.doc.scene.get("ViewLayer").str("name"); let layer = if layer.is_empty() { "ViewLayer" } else { layer }; *LAST.lock().unwrap_or_else(|e| e.into_inner()) = Some(Last { layers, size: [f.width, f.height], header: xen_render::passes::crypto_header(o, e, layer) });
}
/// The passes of the last render, if it had this size.
pub fn last(size: [usize; 2]) -> Vec<xen_comp::Pass> { let l = LAST.lock().unwrap_or_else(|e| e.into_inner()); l.as_ref().filter(|l| l.size == size.map(|v| v as u32)).map(|l| l.layers.iter().map(|x| xen_comp::Pass { name: x.name.clone(), channels: x.channels.clone(), px: x.pixels.clone().into() }).collect()).unwrap_or_default() }
/// The passes of the last render by Blender's names ("Diffuse Direct", "Depth", "CryptoObject00" ...): height x width x channels, linear, rows bottom to top. Which there are: the switches of the view layer.
#[pyfunction] fn render_passes(py: Python<'_>) -> PyResult<Bound<'_, PyDict>> {
    let d = PyDict::new(py); let l = LAST.lock().unwrap_or_else(|e| e.into_inner()); let Some(l) = l.as_ref() else { return Ok(d) };
    for p in &l.layers { let n = p.channels.len(); let v: Vec<f32> = p.pixels.iter().flat_map(|q| q[..n].iter().copied()).collect(); d.set_item(&p.name, v.into_pyarray(py).reshape([l.size[1] as usize, l.size[0] as usize, n])?)?; } Ok(d)
}
/// Writes the passes of the last render to a multilayer EXR as Blender does; `combined` (height x width x 4) replaces the picture. False: nothing has been rendered yet, or the sizes differ.
#[pyfunction] fn write_multilayer(d: &Bound<'_, Doc>, path: &str, depth: u8, codec: &str, interleave: bool) -> PyResult<bool> {
    let layer = d.get().read().doc.scene.get("ViewLayer").str("name").to_string(); let layer = if layer.is_empty() { "ViewLayer".to_string() } else { layer };
    d.py().detach(|| { let l = LAST.lock().unwrap_or_else(|e| e.into_inner()); let Some(l) = l.as_ref() else { return Ok(false) }; let named: Vec<_> = l.layers.iter().map(|x| xen_io::image::ExrLayer { name: format!("{layer}.{}", x.name), channels: x.channels.clone(), pixels: x.pixels.clone() }).collect(); xen_io::image::write_exr_parts(path, &named, l.size, depth, codec, &l.header, interleave).map(|_| true) }).map_err(crate::doc::err)
}
pub fn register(m: &Bound<'_, PyModule>) -> PyResult<()> { m.add_function(wrap_pyfunction!(render_passes, m)?)?; m.add_function(wrap_pyfunction!(write_multilayer, m)?) }

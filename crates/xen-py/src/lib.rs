//! `_xen3d`: the native half of the Python packages in python/.
#![allow(unsafe_op_in_unsafe_fn)] // pyo3's generated wrappers for the buffer protocol
use pyo3::prelude::*;
/// Up to a quarter faster than the Windows heap in tests/speed/jobs.py, and never slower.
#[global_allocator] static ALLOCATOR: mimalloc::MiMalloc = mimalloc::MiMalloc;
mod anim;
mod blocks; mod comp; mod mask;
mod bm;
mod bridge;
mod doc;
mod edit; mod edit_ops;
mod elem;
mod files;
mod formats;
mod geo;
mod held;
mod make;
mod mesh;
mod mu;
mod objects;
mod parts;
mod passes;
mod splines;
mod prop;
mod refs;
/// The evaluation of ramps and curves is private to xen-shade; this compiles the same file here.
use xen_shade::generated;
#[path = "../../xen-shade/src/ramp.rs"] #[allow(dead_code)] mod ramp;
mod rig;
mod json;
mod sim;
#[cfg(feature = "sim")]
mod sim_run;

#[pymodule]
fn _xen3d(m: &Bound<'_, PyModule>) -> PyResult<()> {
    mu::register(m)?;
    blocks::register(m)?;
    mesh::register(m)?;
    parts::register(m)?; splines::register(m)?;
    bridge::register(m)?;
    files::register(m)?;
    formats::register(m)?;
    passes::register(m)?;
    refs::register(m)?; comp::register(m)?;
    make::register(m)?;
    geo::register(m)?;
    sim::register(m)?;
    m.add_function(wrap_pyfunction!(json::json, m)?)?;
    #[cfg(feature = "sim")]
    sim_run::register(m)?;
    m.add("LITE", cfg!(not(feature = "sim")))?;
    anim::register(m)?;
    held::register(m)?;
    objects::register(m)?;
    edit::register(m)?;
    elem::register(m)?;
    m.add_class::<bm::BMeshCore>()?;
    m.add("Error", m.py().get_type::<doc::Error>())?;
    m.add_class::<doc::Doc>()?; m.add_class::<doc::Struct>()?; m.add_class::<doc::Handle>()?;
    m.add_class::<prop::Prop>()?; m.add_class::<prop::PropArray>()?;
    m.add_function(wrap_pyfunction!(prop::owned, m)?)?; m.add_function(wrap_pyfunction!(prop::set_hooks, m)?)?; m.add_function(wrap_pyfunction!(prop::wrap_handle, m)?)?;
    Ok(())
}

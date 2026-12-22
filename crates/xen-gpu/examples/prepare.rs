//! Compiles the path tracer's fixed kernels for this machine.
fn main() -> xen_core::Result<()> { let t = std::time::Instant::now(); let was = xen_gpu::ready(); xen_gpu::prepare()?; println!("{} in {:.2?}", if was { "checked" } else { "compiled" }, t.elapsed()); Ok(()) }

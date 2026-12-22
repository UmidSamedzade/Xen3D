//! Reads a .blend and writes it again: cargo run --release -p xen-blend --example resave -- in.blend out.blend [--compress]
fn main() -> xen_core::Result<()> {
    let a: Vec<String> = std::env::args().skip(1).collect(); let t = std::time::Instant::now(); let (d, _) = xen_blend::load(&a[0])?; let l = t.elapsed(); let t = std::time::Instant::now();
    let notes = xen_blend::save(&d, &a[1], &xen_blend::SaveOptions { overwrite: true, compress: a.iter().any(|x| x == "--compress"), ..Default::default() })?; println!("load {l:?}, save {:?}", t.elapsed()); for n in notes { println!("  {n}"); } Ok(())
}

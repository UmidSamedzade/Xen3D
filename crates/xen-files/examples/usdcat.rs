//! usdcat IN OUT: any USD file as .usda or .usdc, by the name of OUT.
fn main() -> xen_core::Result<()> {
    let a: Vec<String> = std::env::args().skip(1).collect(); let t = std::time::Instant::now(); let d = std::fs::read(&a[0])?; let l = xen_files::usd::read(&d)?; let r = t.elapsed(); let t = std::time::Instant::now();
    let o = if a[1].ends_with("usdc") { xen_files::usd::binary::write(&l) } else { xen_files::usd::text::write(&l).into_bytes() }; std::fs::write(&a[1], o)?; println!("read {r:?}, write {:?}", t.elapsed()); Ok(())
}

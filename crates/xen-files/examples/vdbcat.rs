//! What a .vdb file holds: vdbcat IN.vdb [OUT.vdb BLOSC|ZIP|NONE [half]]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let a: Vec<String> = std::env::args().skip(1).collect(); let d = std::fs::read(&a[0])?; let t = std::time::Instant::now(); let (g, notes) = xen_files::vdb::read(&d)?; eprintln!("read {:?}", t.elapsed()); for n in notes { println!("note: {n}"); }
    for g in &g {
        let mut s = [0f64; 3]; for l in &g.leaves { for i in 0..512 { for (c, s) in s.iter_mut().enumerate().take(g.channels) { let v = l.values[i * g.channels + c] as f64; if l.on[i >> 6] >> (i & 63) & 1 == 1 { *s += v; } } } }
        let tiles: f64 = g.tiles.iter().filter(|t| t.on).map(|t| t.value[0] as f64 * (t.size as f64).powi(3)).sum(); let (b, n) = g.bounds().unwrap_or(([0; 3], [0; 3])); let all: f64 = g.dense(b, n)?.iter().map(|x| *x as f64).sum(); println!("{} {} {:?} dense {all:.2} leaves {} voxels {} sum {:.4} {:.4} {:.4} tiles {} {:.3} bg {:?} m {:?} box {:?} meta {:?}", g.name, g.kind, g.class, g.leaves.len(), g.voxels(), s[0], s[1], s[2], g.tiles.iter().filter(|t| t.on).count(), tiles, &g.background[..g.channels], g.matrix.to_cols_array().map(|x| (x * 1e6).round() / 1e6), g.bounds(), g.meta);
    }
    if let Some(o) = a.get(1) { let t = std::time::Instant::now(); let b = xen_files::vdb::write(&g, &xen_files::vdb::WriteOptions { compression: a[2].clone(), half: a.get(3).is_some() })?; std::fs::write(o, &b)?; eprintln!("write {:?} {} bytes", t.elapsed(), b.len()); }
    Ok(())
}

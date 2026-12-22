//! blendfacts FILE OUT [FILE OUT ..]: the counterpart of tools/facts.py, for tools/compare.py. Prints load times and notes (with -n).
#[path = "../tests/common/mod.rs"]
mod common;
use std::io::Write;
fn main() {
    let mut a: Vec<String> = std::env::args().skip(1).collect(); let notes = a.first().is_some_and(|x| x == "-n"); if notes { a.remove(0); }
    for p in a.chunks(2) {
        let mut best = f64::MAX; let mut r = None;
        for _ in 0..3 { drop(r.take()); let t = std::time::Instant::now(); r = Some(xen_blend::load(&p[0])); best = best.min(t.elapsed().as_secs_f64()); }
        let (d, n) = match r.expect("ran") { Ok(x) => x, Err(e) => { println!("FAILED {e}"); continue } };
        for m in d.meshes.iter() { if let Err(e) = m.1.validate() { println!("INVALID {e}"); } }
        println!("LOADED {best:.3} s, {} notes: {}", n.len(), std::path::Path::new(&p[0]).file_name().unwrap().to_string_lossy()); if notes { for n in &n { println!("  {n}"); } }
        let mut f = common::facts(&d); f.facts.insert("load_seconds".into(), best.into()); let mut b = std::io::BufWriter::new(std::fs::File::create(format!("{}.bin", p[1])).unwrap()); let mut at = 0; let mut ix = serde_json::Map::new();
        for (k, v) in &f.arrays { b.write_all(v).unwrap(); ix.insert(k.clone(), serde_json::json!([at, v.len()])); at += v.len(); }
        serde_json::to_writer(std::io::BufWriter::new(std::fs::File::create(format!("{}.json", p[1])).unwrap()), &serde_json::json!({"facts": f.facts, "arrays": ix})).unwrap();
    }
}

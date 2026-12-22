//! cargo run --release -p xen-modify --example cmp -- <name prefixes> [folder, - for the fixtures] [folder for .obj files]: each fixture against Blender's result.
#![allow(clippy::chunks_exact_to_as_chunks, clippy::needless_range_loop, clippy::neg_cmp_op_on_partial_ord)] // negated comparisons also catch NaN
#[path = "../tests/common/mod.rs"]
mod common;
fn obj(m: &xen_core::Mesh) -> String {
    let mut s = String::new(); for p in &m.positions { s += &format!("v {} {} {}\n", p.x, p.y, p.z); } let uv = m.active_uv_map(); for t in uv.into_iter().flatten() { s += &format!("vt {} {}\n", t.x, t.y); }
    for f in 0..m.faces_len() { s += "f"; for c in m.face(f) { s += &format!(" {}", m.corner_vert[c] + 1); if uv.is_some() { s += &format!("/{}", c + 1); } } s += "\n"; } s
}
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect(); let pre = a.first().map_or("", |s| s); let dir = a.get(1).filter(|s| *s != "-").map(std::path::PathBuf::from).unwrap_or_else(common::dir);
    println!("{:30} {:>18} {:>18} {:>7} {:>6} {:>8} {:>8} {:>8} {:>8} {:>8} {:>7} {:>8}", "case", "ours v/e/f", "blender", "open", "nonman", "vol %", "area %", "ordered", "nearest", "surface", "normal", "uv");
    for p in common::names(&dir, pre) {
        let c = common::load(&p); let t = std::time::Instant::now();
        let r = match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| xen_modify::apply(&c.input, &c.modifier, &c.ctx))) { Ok(Ok(r)) => r, Ok(Err(e)) => { println!("{:30} ERROR {e}", c.name); continue; } Err(_) => { println!("{:30} PANIC", c.name); continue; } };
        let ms = t.elapsed().as_secs_f64() * 1e3; if let Err(e) = r.validate() { println!("{:30} INVALID {e}", c.name); }
        let d = common::diff(&c, &r); let shut = d.open == [0, 0]; let pc = |x: [f64; 2]| (x[0] - x[1]).abs() / x[1].abs().max(1e-9) * 100.0; let n = |c: [usize; 3]| format!("{}/{}/{}", c[0], c[1], c[2]);
        println!("{:30} {:>18} {:>18} {:>7} {:>6} {:8.4} {:8.4} {:8.1e} {:8.1e} {:8.1e} {:7.2} {:8.1e} {ms:.1}ms {} {}", c.name, n(d.counts[0]), n(d.counts[1]), format!("{}/{}", d.open[0], d.open[1]), format!("{}/{}", d.nonman[0], d.nonman[1]), if shut { pc(d.volume) } else { 0.0 }, pc(d.area), d.ordered, d.nearest, d.surface, d.normal_deg, d.uv, match (r.corner_vert == c.expect.corner_vert, d.edges) { (true, true) => "=ef", (true, false) => "=f", (false, true) => "=e", _ => "-" }, d.data);
        if let Some(o) = a.get(2) { for (m, t) in [(&r, "x"), (&c.expect, "b"), (&c.input, "i")] { std::fs::write(std::path::Path::new(o).join(format!("{}.{t}.obj", c.name)), obj(m)).unwrap(); } }
    }
}

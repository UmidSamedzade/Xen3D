//! blendinfo FILE            block statistics, and pointers that repeat within one datablock
//! blendinfo FILE STRUCT..   layouts and the values of the first few
use xen_blend::file::*;
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect(); let t = std::time::Instant::now();
    let f = match BlendFile::open(&a[0]) { Ok(f) => f, Err(e) => { println!("{e}"); std::process::exit(1) } };
    println!("version {} {} bytes {} blocks {} structs, {:?}", f.version, f.data.len(), f.blocks.len(), f.structs.len(), t.elapsed());
    if a.len() == 1 {
        let mut m = std::collections::BTreeMap::<String, (usize, usize)>::new(); let mut seen = std::collections::HashMap::new(); let mut dup = 0;
        for b in &f.blocks { let c = String::from_utf8_lossy(&b.code).replace('\0', ""); let e = m.entry(format!("{c} {}", f.type_name(b.sdna))).or_default(); e.0 += 1; e.1 += b.len;
            if let Some(o) = seen.insert((b.owner, b.old), b.offset) && b.owner != u32::MAX && f.data[o..o + b.len.min(64)] != f.data[b.offset..b.offset + b.len.min(64)] { dup += 1; } }
        for (k, v) in m { println!("{k}: {} x, {} bytes", v.0, v.1); } println!("repeated pointers with other content: {dup}");
    }
    for s in &a[1..] {
        let Some(i) = f.struct_named(s) else { println!("no struct {s}"); continue };
        for l in &f.structs[i as usize].fields { print!("{}{} {}{:?}@{}; ", f.types[l.ty as usize], "*".repeat(l.ptr as usize), l.name, l.dims, l.offset); } println!();
        for (k, b) in f.blocks.iter().enumerate().filter(|b| b.1.sdna == i).take(6) {
            let v = f.view(k as u32).unwrap(); print!("  {}x{}", String::from_utf8_lossy(&b.code), b.count);
            for l in &f.structs[i as usize].fields { if l.ptr > 0 { print!(" {}={:x}", l.name, v.ptr(&l.name)); } else if f.types[l.ty as usize] == "char" && l.count > 4 { print!(" {}={:?}", l.name, v.str(&l.name)); } else if l.count <= 16 { print!(" {}={:?}", l.name, (0..l.count).filter_map(|i| v.num(&l.name, i)).collect::<Vec<_>>()); } } println!();
        }
    }
}

//! OpenVDB files against OpenVDB 13's own reading of them (tests/data/grids.py).
use xen_files::vdb::{Grid, WriteOptions, read, write};

#[allow(clippy::type_complexity)]
fn facts(g: &[Grid]) -> Vec<(String, [i32; 3], [u32; 3], usize, f64)> { let mut v: Vec<_> = g.iter().map(|g| { let (a, n) = g.bounds().unwrap(); (g.name.clone(), a, n, g.leaves.len(), g.dense(a, n).unwrap().iter().map(|x| *x as f64).sum()) }).collect(); v.sort_by(|a, b| a.0.cmp(&b.0)); v }
#[test]
fn grids_hold_what_openvdb_finds() {
    let d = std::fs::read(format!("{}/tests/data/grids.vdb", env!("CARGO_MANIFEST_DIR"))).unwrap(); let (g, notes) = read(&d).unwrap(); assert!(notes.is_empty(), "{notes:?}");
    let want = [("density", [-3, 5, 2], [27, 19, 22], 4, 1511.1912), ("half", [-3, 5, 2], [27, 19, 22], 4, 1511.1921), ("mask", [0; 3], [13, 4, 4], 2, 208.0), ("sdf", [-5, -7, -7], [16, 15, 15], 12, 2610.8437), ("vel", [0; 3], [3, 4, 5], 1, -5.8796)];
    let same = |g: &[Grid], e: f64| for (a, w) in facts(g).iter().zip(want) { assert_eq!((a.0.as_str(), a.1, a.2, a.3), (w.0, w.1, w.2, w.3)); assert!((a.4 - w.4).abs() < e, "{a:?} {w:?}"); }; same(&g, 2e-4); assert_eq!(g.iter().find(|g| g.name == "sdf").unwrap().class, "level set");
    for (k, half) in [("BLOSC", false), ("ZIP", false), ("NONE", false), ("BLOSC", true), ("ZIP", true)] { let b = write(&g, &WriteOptions { compression: k.into(), half }).unwrap(); let (o, n) = read(&b).unwrap(); assert!(n.is_empty()); same(&o, if half { 1.0 } else { 2e-4 }); for (a, b) in g.iter().zip(&o) { assert_eq!(a.leaves.len(), b.leaves.len()); if !half { assert_eq!(a.leaves, b.leaves); assert_eq!(a.matrix, b.matrix); } } }
    for i in (0..d.len()).step_by(997) { assert!(read(&d[..i]).is_err()); let mut x = d.clone(); x[i] ^= 0x55; let _ = read(&x); }
}

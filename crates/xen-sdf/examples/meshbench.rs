//! Meshes a raw f32 field (x fastest) and compares it with reference surfaces; see tests/fixtures/openvdb_reference.py.
//! Usage: meshbench DIR
use std::time::Instant;
use xen_core::{Mesh, Vec3};
use xen_sdf::{to_quads, Grid, MeshField};

fn read_u32(b: &[u8], at: &mut usize) -> u32 { let v = u32::from_le_bytes([b[*at], b[*at + 1], b[*at + 2], b[*at + 3]]); *at += 4; v }

/// Counts (verts, quads, tris), then positions and indices.
fn read_mesh(path: &std::path::Path) -> Mesh {
    let b = std::fs::read(path).expect("reference mesh");
    let mut at = 0;
    let (nv, nq, nt) = (read_u32(&b, &mut at), read_u32(&b, &mut at), read_u32(&b, &mut at));
    let pos: Vec<Vec3> = (0..nv).map(|_| Vec3::from_array(std::array::from_fn(|_| f32::from_bits(read_u32(&b, &mut at))))).collect();
    let mut faces: Vec<Vec<u32>> = Vec::new();
    for (n, k) in [(nq, 4), (nt, 3)] { for _ in 0..n { let mut f: Vec<u32> = (0..k).map(|_| read_u32(&b, &mut at)).collect(); f.reverse(); faces.push(f); } }
    Mesh::from_polygons("reference", pos, &[], faces).expect("reference polygons")
}

/// Largest distance from a vertex or face centre of `a` to the surface of `b`.
fn far(a: &Mesh, b: &Mesh) -> f64 {
    use rayon::prelude::*;
    let f = MeshField::new(b).expect("surface");
    let v = a.positions.par_iter().map(|p| f.distance(p.as_dvec3())).reduce(|| 0.0, f64::max);
    let c = (0..a.faces_len()).into_par_iter().map(|i| f.distance(a.face_center(i).as_dvec3())).reduce(|| 0.0, f64::max);
    v.max(c)
}

fn main() {
    let dir = std::path::PathBuf::from(std::env::args().nth(1).expect("usage: meshbench DIR"));
    let meta: serde_json::Value = serde_json::from_slice(&std::fs::read(dir.join("meta.json")).expect("meta.json")).expect("json");
    for case in meta["cases"].as_array().expect("cases") {
        let name = case["name"].as_str().expect("name");
        let n = case["n"].as_u64().expect("n") as usize;
        let voxel = case["voxel"].as_f64().expect("voxel") as f32;
        let raw = std::fs::read(dir.join(format!("{name}.f32"))).expect("field");
        let values: Vec<f32> = raw.as_chunks::<4>().0.iter().map(|c| f32::from_le_bytes(*c)).collect();
        let grid = Grid::new(Vec3::ZERO, voxel, [n; 3], values).expect("grid");
        // XEN_ONLY=quads or adaptive runs one of them.
        let only = std::env::var("XEN_ONLY").ok();
        for (label, adaptivity) in [("quads", 0.0), ("adaptive", 0.5)] {
            if only.as_deref().is_some_and(|o| o != label) { continue; }
            let mut best = f64::INFINITY; let mut mesh = None;
            for _ in 0..7 { let t = Instant::now(); let m = to_quads(&grid, 0.0, adaptivity).expect("mesh"); best = best.min(t.elapsed().as_secs_f64()); mesh = Some(m); }
            let m = mesh.expect("mesh");
            let reference = read_mesh(&dir.join(format!("{name}.{label}.mesh")));
            let r = &case[label];
            let uniform = read_mesh(&dir.join(format!("{name}.quads.mesh")));
            println!("    from the uniform surface: ours {:.3} voxel, openvdb {:.3} voxel", far(&m, &uniform) / voxel as f64, far(&reference, &uniform) / voxel as f64);
            println!("{name} {label}: time {:.4} s (openvdb {:.4}), verts {} ({}), faces {} ({}), volume {:.6} ({:.6}), area {:.6} ({:.6}), max distance to theirs {:.3} voxel, theirs to ours {:.3} voxel",
                best, r["seconds"].as_f64().unwrap_or(0.0), m.verts_len(), reference.verts_len(), m.faces_len(), reference.faces_len(), m.volume(), reference.volume(), m.area(), reference.area(), far(&m, &reference) / voxel as f64, far(&reference, &m) / voxel as f64);
        }
    }
}

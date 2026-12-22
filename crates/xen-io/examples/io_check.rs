//! Times an import and, given a Blender dump of the same file (tests/fixtures/dump_scene.py), compares them.
//! usage: cargo run --release -p xen-io --example io_check -- <file.obj|.ply|.stl|.glb|.gltf> [dump.json]
#[path = "../tests/common/mod.rs"]
mod common;
use std::{path::Path, time::Instant};

fn main() -> xen_core::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(file) = args.first() else { return Err(xen_core::XenError::invalid("usage: io_check <file> [dump.json]")) };
    let mut best = f64::MAX;
    let mut doc = xen_core::Document::new();
    for _ in 0..5 {
        doc = xen_core::Document::new();
        let t = Instant::now();
        let ext = Path::new(file).extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
        match ext.as_str() {
            "obj" => { xen_io::obj::import(&mut doc, file, &Default::default())?; }
            "ply" => { xen_io::ply::import(&mut doc, file, &Default::default())?; }
            "glb" | "gltf" => { xen_io::gltf::import(&mut doc, file, &Default::default())?; }
            "stl" => { xen_io::stl::import(&mut doc, file, &Default::default())?; }
            _ => return Err(xen_core::XenError::unsupported(format!("io_check for .{ext}"))),
        }
        best = best.min(t.elapsed().as_secs_f64());
    }
    let (v, f) = doc.meshes.iter().fold((0, 0), |a, m| (a.0 + m.1.verts_len(), a.1 + m.1.faces_len()));
    println!("{file}: {} objects, {v} vertices, {f} faces, import {:.1} ms (best of 5)", doc.objects.len(), best * 1e3);
    if let Some(dump) = args.get(1) {
        let mut want: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(dump)?).map_err(|e| xen_core::XenError::invalid(e.to_string()))?;
        // Blender's bone display shape is not part of the file.
        if let Some(o) = want["objects"].as_object_mut() { o.retain(|k, _| !k.starts_with("Icosphere")); }
        common::check_scene(&doc, &want, &common::Tolerance { position: 5e-5, normal: 2e-2, flat_flags: !file.ends_with("glb") });
        println!("matches Blender");
    }
    Ok(())
}

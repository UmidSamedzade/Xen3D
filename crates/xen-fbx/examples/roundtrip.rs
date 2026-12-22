//! Imports each job's file and exports it again: `cargo run -p xen-fbx --example roundtrip -- jobs.json outdir`.
//! A job's `options` may switch on use_subsurf (import), use_tspace and bake_space_transform (export).
use std::sync::Arc;
use xen_core::{Document, EvalScene};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let jobs: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&args[0]).expect("job list")).expect("json");
    for j in jobs.as_array().expect("a list") {
        let name = j["name"].as_str().expect("name");
        let mut doc = Document::new();
        let on = |key: &str| j["options"][key].as_bool().unwrap_or(false);
        let load = xen_fbx::FbxImport { use_subsurf: on("use_subsurf"), ..Default::default() };
        let save = xen_fbx::FbxExport { use_tspace: on("use_tspace"), bake_space_transform: on("bake_space_transform"), ..Default::default() };
        if let Err(e) = xen_fbx::import(&mut doc, j["path"].as_str().expect("path"), &load) { println!("FAIL {name} import: {e}"); continue; }
        let scene = EvalScene { frame: 1.0, instances: vec![], lights: vec![], camera: None, doc: Arc::new(doc) };
        let t = std::time::Instant::now();
        match xen_fbx::export(&scene.doc, &scene, &[], format!("{}/{name}.fbx", args[1]), &save) {
            Ok(()) => println!("OK {name} export {:.3} s", t.elapsed().as_secs_f64()),
            Err(e) => println!("FAIL {name} export: {e}"),
        }
    }
}

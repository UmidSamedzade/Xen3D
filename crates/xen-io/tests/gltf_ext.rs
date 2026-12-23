//! glTF material extensions and instancing: `fixtures/extensions.gltf` has a material for each, wired the way Blender 5.2 wires it, and it all comes back.
use serde_json::Value;
use xen_core::*;
use xen_io::gltf::{GltfExport, GltfImport, export, import};

fn json(p: &std::path::Path) -> Value { serde_json::from_slice(&std::fs::read(p).unwrap()).unwrap() }
fn close(a: &Value, b: &Value, at: &str) { match (a, b) {
    (Value::Object(x), Value::Object(y)) => for (k, v) in x { if k == "index" { assert!(y["index"].is_u64(), "{at}"); continue; } close(v, y.get(k).unwrap_or_else(|| panic!("{at}.{k} is lost: {b}")), &format!("{at}.{k}")); },
    (Value::Array(x), Value::Array(y)) => { assert_eq!(x.len(), y.len(), "{at}"); for (x, y) in x.iter().zip(y) { close(x, y, at); } }
    _ => { let (x, y) = (a.as_f64().unwrap(), b.as_f64().unwrap()); assert!((x - y).abs() < 1e-5, "{at}: {x} {y}"); } } }
fn socket(d: &Document, m: &str, k: &str) -> Vec<f64> { let m = d.materials.iter().find(|x| x.1.name == m).unwrap().1; let n = m.tree.nodes.values().find(|n| n.idname == "ShaderNodeBsdfPrincipled").unwrap(); let v = &n.input(k).unwrap().default; v.as_floats().map(|v| v.to_vec()).unwrap_or_else(|| vec![v.as_f64().unwrap()]) }
fn near(a: &[f64], b: &[f64]) { assert!(a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-5), "{a:?} {b:?}"); }
fn soup(d: &Document) -> Vec<[i64; 3]> { let e = xen_eval_scene(d); let mut v: Vec<[i64; 3]> = e.iter().flat_map(|(m, w)| m.corner_vert.iter().map(|c| w.transform_point3(m.positions[*c as usize]).to_array().map(|x| (x * 1e3).round() as i64))).collect(); v.sort(); v }
fn xen_eval_scene(d: &Document) -> Vec<(std::sync::Arc<Mesh>, glam::Mat4)> { let mut e = xen_anim::Evaluator::new(d, 1.0); d.objects.iter().filter_map(|(id, o)| match o.data { ObjectData::Mesh(m) => Some((d.meshes.get(m).unwrap().clone(), e.world(id).unwrap().as_mat4())), _ => None }).collect() }
fn eval(d: &Document) -> EvalScene { EvalScene { doc: std::sync::Arc::new(d.clone()), frame: 1.0, instances: vec![], lights: vec![], camera: None } }

#[test]
fn extensions_are_read_and_written() {
    let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/extensions.gltf"); let mut d = Document::new(); import(&mut d, &p, &GltfImport::default()).unwrap();
    // Blender's numbers.
    near(&socket(&d, "coat", "Coat Weight"), &[0.6]); near(&socket(&d, "coat", "Coat Roughness"), &[0.3]); near(&socket(&d, "sheen", "Sheen Tint"), &[0.2, 0.4, 0.6]); near(&socket(&d, "spec", "Specular IOR Level"), &[0.2]); near(&socket(&d, "spec", "Specular Tint"), &[0.9, 0.5, 0.1]); near(&socket(&d, "aniso", "Anisotropic Rotation"), &[0.0795775]); near(&socket(&d, "sg", "IOR"), &[1000.0]); near(&socket(&d, "sg", "Roughness"), &[0.3]);
    let list: Vec<_> = d.objects.iter().map(|o| o.0).collect(); let q = std::env::temp_dir().join(format!("xen_ext_{}.gltf", std::process::id())); export(&eval(&d), &list, &q, &GltfExport { export_gpu_instances: true, ..Default::default() }).unwrap(); let (a, b) = (json(&p), json(&q));
    for m in a["materials"].as_array().unwrap() { let n = m["name"].as_str().unwrap(); if n.starts_with("sg") { continue; } let o = b["materials"].as_array().unwrap().iter().find(|x| x["name"] == n).unwrap(); close(&m["extensions"], &o["extensions"], n); }
    let made: Vec<_> = b["nodes"].as_array().unwrap().iter().filter(|n| !n["extensions"]["EXT_mesh_gpu_instancing"].is_null()).collect(); assert_eq!(made.len(), 2); assert_eq!(b["nodes"].as_array().unwrap().len(), a["nodes"].as_array().unwrap().len());
    let mut e = Document::new(); import(&mut e, &q, &GltfImport::default()).unwrap(); let (x, y) = (soup(&d), soup(&e)); assert_eq!(x.len(), 22 * 3); assert_eq!(x, y); assert!(x.contains(&[2000, -2000, 5000]) || x.contains(&[2000, 0, 5000]), "{x:?}");
    let _ = std::fs::remove_file(q.with_extension("bin")); let _ = std::fs::remove_file(q);
}

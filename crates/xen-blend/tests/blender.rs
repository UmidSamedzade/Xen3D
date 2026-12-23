//! The generated scene (tools/make_scene.py: every modifier, constraint and node with its settings changed) against what Blender 5.2.1 reads from it
//! (tools/facts.py), value by value.
mod common;
use serde_json::Value as J;
use xen_core::*;

const SCENE: &[u8] = include_bytes!("fixtures/scene.blend.bin");
fn scene() -> (Document, Vec<String>) { xen_blend::load_bytes(SCENE.to_vec()).unwrap() }
fn blank(v: &J) -> bool { matches!(v, J::Null) || v.as_str() == Some("") || v.as_array().is_some_and(|a| a.is_empty()) }
fn same(a: &J, b: &J) -> bool {
    match (a, b) {
        _ if blank(a) || blank(b) => blank(a) && blank(b),
        (J::Array(x), J::Array(y)) => x.len() == y.len() && x.iter().zip(y).all(|(x, y)| same(x, y)),
        (J::String(x), J::String(y)) => x.replace('\\', "/") == y.replace('\\', "/"),
        _ => { let n = |v: &J| v.as_f64().or(v.as_bool().map(|b| b as u8 as f64)); match (n(a), n(b)) { (Some(x), Some(y)) => (x - y).abs() <= 1e-5 * x.abs().max(1.0), _ => false } }
    }
}

/// Head, tail and roll; the roll may be stored with whole turns added.
fn same_bone(a: &J, b: &J) -> bool { let (a, b) = (a.as_array().unwrap(), b.as_array().unwrap()); let d = (a[6].as_f64().unwrap() - b[6].as_f64().unwrap()) / std::f64::consts::TAU; a[..6].iter().zip(&b[..6]).all(|(a, b)| same(a, b)) && (d - d.round()).abs() < 2e-6 }

const MORE: &[u8] = include_bytes!("fixtures/more.blend.bin");
fn facts_of(b: &[u8]) -> J { serde_json::from_slice(&zstd::decode_all(b).unwrap()).unwrap() }
#[test]
fn everything_blender_reads_is_read_the_same() { check(&facts_of(include_bytes!("fixtures/scene.facts.bin")), &scene().0, 15000); }
/// The rarer datablocks and settings groups of tools/make_more.py.
#[test]
fn so_is_the_rest() { check(&facts_of(include_bytes!("fixtures/more.facts.bin")), &xen_blend::load_bytes(MORE.to_vec()).unwrap().0, 5000); }
/// A file that this crate writes says the same again.
#[test]
fn what_is_written_is_read_back() {
    for (b, f, n) in [(SCENE, &include_bytes!("fixtures/scene.facts.bin")[..], 15000), (MORE, &include_bytes!("fixtures/more.facts.bin")[..], 5000)] {
        let (d, _) = xen_blend::load_bytes(b.to_vec()).unwrap(); let (out, _) = xen_blend::save_bytes(&d, &xen_blend::SaveOptions::default()).unwrap(); check(&facts_of(f), &xen_blend::load_bytes(out).unwrap().0, n);
    }
}
fn check(want: &J, d: &Document, least: usize) {
    let got = common::facts(d); let mut bad = vec![]; let mut n = 0;
    // Pictures that only exist while Blender runs are no part of a file.
    for (k, v) in want["facts"].as_object().unwrap() { if k == "image/Render Result" || k == "image/Viewer Node" { continue; }
        if v.as_str().is_some_and(|s| s.starts_with('!')) { continue; } n += 1; if !got.facts.get(k).is_some_and(|g| if k.ends_with(".rest") { same_bone(v, g) } else { same(v, g) }) { bad.push(format!("{k}: Blender {v}, here {:?}", got.facts.get(k))); } }
    for (k, v) in want["arrays"].as_object().unwrap() {
        n += 1; let Some(g) = got.arrays.get(k) else { bad.push(format!("{k} is missing")); continue };
        let ok = if let Some(f) = v["f"].as_array() { g.len() == f.len() * 4 && g.as_chunks::<4>().0.iter().zip(f).all(|(c, w)| { let (a, w) = (f32::from_le_bytes(*c) as f64, w.as_f64().unwrap()); (a - w).abs() <= 1e-5 * w.abs().max(1.0) }) }
            else { let b = v["b"].as_array().unwrap(); g.len() == b.len() && g.iter().zip(b).all(|(a, w)| *a as u64 == w.as_u64().unwrap()) };
        if !ok { bad.push(format!("{k} differs")); }
    }
    assert!(n > least, "only {n} facts"); assert!(bad.is_empty(), "{} of {n} differ:\n{}", bad.len(), bad[..bad.len().min(20)].join("\n"));
}

#[test]
fn what_is_skipped_is_named() {
    let (_, notes) = scene();
    for w in ["line style 'LineStyle' is not imported", "collection 'Excluded' is excluded", "changed back/amplitude/period", "muted link", "curve 'Styled': body_format", "curve 'Colour 1': body_format"] { assert!(notes.iter().any(|n| n.contains(w)), "no note about {w}: {notes:#?}"); }
    for w in ["Plain", "Colour 0"] { assert!(!notes.iter().any(|n| n.contains(&format!("'{w}': body_format"))), "{w} has no letter styles"); }
}

#[test]
fn the_document_is_whole() {
    let (d, _) = scene(); for (_, m) in d.meshes.iter() { m.validate().unwrap(); }
    let full = d.objects.get(d.object_named("Full").unwrap()).unwrap(); assert_eq!(full.parent_bone.as_deref(), Some("Bone.002")); assert_eq!(full.anim.drivers[0].expression, "a * 2 + max(b, c)");
    let all = d.materials.iter().find(|m| m.1.name == "AllNodes").unwrap().1; assert!(all.tree.nodes.len() > 90); assert!(d.actions.get(all.anim.action.unwrap()).unwrap().curves[0].data_path.starts_with("node_tree.nodes["));
    // A driver that reads a shape key goes through the mesh, which holds the keys here.
    let t = &d.objects.get(d.object_named("Target").unwrap()).unwrap().anim.drivers[0].vars[0].targets[0]; assert_eq!(t.data_path, "shape_keys.key_blocks[\"Blink\"].value"); assert!(matches!(t.id, Some(DataRef::Mesh(_))));
    assert_eq!(d.scene_objects().iter().filter(|o| o.1).count(), d.collections.iter().find(|c| c.1.name == "Inner").unwrap().1.objects.len(), "only the objects in the collection hidden from renders are hidden");
    let words = d.curves.iter().find(|c| c.1.name == "Words").unwrap().1; for (k, o) in [("taper_object", "Curve POLY 2D"), ("follow_curve", "Curve NURBS 3D")] { assert_eq!(words.props.get(k).and_then(|p| p.as_ref()), Some(DataRef::Object(d.object_named(o).unwrap())), "{k}"); }
    let x = d.objects.get(d.object_named("Empty").unwrap()).unwrap(); assert_eq!(x.custom["group"].as_str(), Some("\u{1}json:{\"x\":1,\"y\":{\"z\":2.0}}")); assert_eq!(x.custom["ints"].as_str(), Some("\u{1}json:[1,2]"));
}

/// Not a check of the reader: a public file must not carry names from the computer it was made on.
#[test]
fn the_fixtures_name_no_computer() { for d in [SCENE, MORE] { let d = zstd::decode_all(d).unwrap(); for w in [&b"Users\\"[..], b"Users/", b":\\", b"AppData"] { assert!(!d.windows(w.len()).any(|x| x == w), "{:?}", String::from_utf8_lossy(w)); } } }

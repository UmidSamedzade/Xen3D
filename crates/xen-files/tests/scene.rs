//! USD files into documents and back, against numbers from Blender 5.2.1 (tests/data/skin.py) and through other frames.
use xen_core::{glam::*, *};
use xen_files::usd::{UsdExport, UsdImport, export, import};

fn data(n: &str) -> String { format!("{}/tests/data/{n}", env!("CARGO_MANIFEST_DIR")) }
fn temp(n: &str) -> std::path::PathBuf { let d = std::env::temp_dir().join(format!("xen_files_{}", std::process::id())); std::fs::create_dir_all(&d).unwrap(); d.join(n) }
/// World positions of the first points of an object.
fn places(d: &Document, name: &str, frame: f32) -> Vec<Vec3> { let e = xen_eval::evaluate(d, &xen_eval::EvalOptions { frame, render: false }).unwrap(); let x = e.instances.iter().find(|i| d.objects.get(i.object).is_some_and(|o| o.name == name)).unwrap_or_else(|| panic!("no {name}")); x.mesh.positions.iter().map(|p| x.matrix.transform_point3(*p)).collect() }
fn near(a: &[Vec3], b: &[Vec3], e: f32) { assert_eq!(a.len(), b.len()); for (a, b) in a.iter().zip(b) { assert!(a.abs_diff_eq(*b, e), "{a} {b}"); } }

#[test]
fn a_skin_lands_where_blender_puts_it() {
    let mut d = Document::new(); import(&mut d, data("skin.usda"), &UsdImport::default()).unwrap(); let p = places(&d, "Cylinder", 1.0); near(&p[..3], &[vec3(3.1969, 1.1578, 0.2407), vec3(4.1274, 0.5603, 4.5712), vec3(4.9536, 2.0882, 0.1449)], 2e-4);
    let w = d.worlds.get(d.scene.world.unwrap()).unwrap(); let m = w.tree.nodes.values().find(|n| n.idname == "ShaderNodeMapping").unwrap(); let r = m.input("Rotation").unwrap().default.as_floats().unwrap(); assert!((r[2] - 0.5).abs() < 1e-3 && r[0].abs() < 1e-3, "{r:?}");
    for n in ["a.usda", "a.usdc", "a.usdz"] { let f = temp(n); export(&d, &d.objects.iter().map(|o| o.0).collect::<Vec<_>>(), &f, &UsdExport::default()).unwrap(); let mut e = Document::new(); import(&mut e, &f, &UsdImport::default()).unwrap(); near(&places(&e, "Cylinder", 1.0), &p, 1e-4); }
}

#[test]
fn what_moves_moves_the_same_after_a_round_trip() {
    let mut d = Document::new(); import(&mut d, data("skin.usda"), &UsdImport::default()).unwrap(); let id = d.objects.iter().find(|o| o.1.name == "Rig").unwrap().0; let key = |v: &[(f32, f32)]| v.iter().map(|k| Keyframe { frame: k.0, value: k.1, interpolation: "LINEAR".into(), ..Default::default() }).collect();
    let arm = d.objects.iter().find(|o| o.1.name == "Arm").unwrap().0; let bone = "pose.bones[\"Tip\"].rotation_quaternion"; for (o, path, i, k) in [(id, "location", 1, key(&[(1.0, 0.0), (5.0, 3.0)])), (arm, bone, 0, key(&[(1.0, 1.0), (5.0, 0.8)])), (arm, bone, 1, key(&[(1.0, 0.0), (5.0, 0.6)]))] {
        let old = d.objects.get(o).unwrap().anim.action; let a = old.unwrap_or_else(|| d.actions.insert(Action { name: "Move".into(), ..Default::default() })); d.actions.get_mut(a).unwrap().curves.push(FCurve { data_path: path.into(), array_index: i, keys: k, ..Default::default() }); d.objects.get_mut(o).unwrap().anim.action = Some(a); }
    let s = d.scene.settings.get_mut("Scene").unwrap(); s.set_raw("frame_start", 1i64); s.set_raw("frame_end", 5i64); let f = temp("m.usdc"); export(&d, &d.objects.iter().map(|o| o.0).collect::<Vec<_>>(), &f, &UsdExport { export_animation: true, ..Default::default() }).unwrap();
    let mut e = Document::new(); import(&mut e, &f, &UsdImport::default()).unwrap(); assert_eq!(e.scene.settings["Scene"].i32("frame_end"), 5); for t in 1..=5 { near(&places(&d, "Cylinder", t as f32), &places(&e, "Cylinder", t as f32), 2e-4); } assert!(places(&e, "Cylinder", 1.0)[1].distance(places(&e, "Cylinder", 5.0)[1]) > 1.0);
}

#[test]
fn shapes_have_blenders_counts() {
    let f = temp("s.usda"); let kinds = [("Cube", 8, 12, 6), ("Sphere", 92, 190, 100), ("Cylinder", 42, 70, 30), ("Cone", 31, 50, 20), ("Capsule", 82, 170, 90), ("Plane", 4, 4, 1)]; std::fs::write(&f, format!("#usda 1.0\n(\n    metersPerUnit = 1\n    upAxis = \"Z\"\n)\n{}", kinds.iter().map(|k| format!("def {0} \"{0}\"\n{{\n}}\n", k.0)).collect::<String>())).unwrap();
    let mut d = Document::new(); import(&mut d, &f, &UsdImport::default()).unwrap(); for (n, v, e, p) in kinds { let o = d.objects.iter().find(|o| o.1.name == n).unwrap().1; let ObjectData::Mesh(m) = o.data else { panic!("{n}") }; let m = d.mesh(m).unwrap(); assert_eq!((m.verts_len(), m.edges_len(), m.faces_len()), (v, e, p), "{n}"); m.validate().unwrap(); }
    std::fs::write(&f, "#usda 1.0\ndef Mesh \"M\"\n{\n    int[] faceVertexCounts = [3]\n    int[] faceVertexIndices = [0, 1, 7]\n    point3f[] points = [(0, 0, 0), (1, 0, 0), (0, 1, 0)]\n}\n").unwrap(); let n = d.objects.iter().count(); assert!(import(&mut d, &f, &UsdImport::default()).is_err()); assert_eq!(d.objects.iter().count(), n);
}

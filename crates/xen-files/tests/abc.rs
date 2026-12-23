//! Alembic archives against what Blender 5.2.1 shows of them (tests/data/scene.py), and through our own writer.
use xen_core::{glam::*, *};
use xen_files::abc::{AlembicExport, AlembicImport, export, import, ogawa};

fn file() -> String { format!("{}/tests/data/scene.abc", env!("CARGO_MANIFEST_DIR")) }
/// The last two points of an object in the world.
fn last(d: &Document, name: &str, frame: f32) -> [Vec3; 2] { let e = xen_eval::evaluate(d, &xen_eval::EvalOptions { frame, render: false }).unwrap(); let x = e.instances.iter().find(|i| d.objects.get(i.object).is_some_and(|o| o.name == name)).unwrap(); let p = &x.mesh.positions; [2, 1].map(|k| x.matrix.transform_point3(p[p.len() - k])) }
const WANT: [(f32, &str, [f32; 6]); 9] = [
    (1.0, "Cube_A", [0.1678, 4.2394, 2.0218, 0.6045, 4.1655, 3.9722]), (1.0, "Child", [-0.3318, 3.8759, 4.1709, 2.0317, 8.4596, 6.8917]), (1.0, "Skin", [-0.866, 0.5, 0.0, -0.866, 0.5, 2.0]),
    (3.0, "Cube_A", [0.6678, 4.2394, 2.0218, 1.1045, 4.1655, 3.9722]), (3.0, "Child", [0.1682, 3.8759, 4.1709, 2.5317, 8.4596, 6.8917]), (3.0, "Skin", [-1.0825, 0.7296, -0.1595, -1.0825, 0.0844, 2.3673]),
    (5.0, "Cube_A", [1.1678, 4.2394, 2.0218, 1.6045, 4.1655, 3.9722]), (5.0, "Child", [0.6682, 3.8759, 4.1709, 3.0317, 8.4596, 6.8917]), (5.0, "Skin", [-1.299, 0.9335, -0.2359, -1.299, -0.5356, 2.4532])];
fn check(d: &Document) { for (f, n, w) in WANT { let p = last(d, n, f); assert!(p[0].abs_diff_eq(Vec3::from_slice(&w), 2e-4) && p[1].abs_diff_eq(Vec3::from_slice(&w[3..]), 2e-4), "{f} {n} {p:?}"); } }

#[test]
fn an_archive_moves_as_in_blender() {
    let mut d = Document::new(); let (made, _) = import(&mut d, file(), &AlembicImport::default()).unwrap(); check(&d); assert_eq!((d.scene.settings["Scene"].i32("frame_start"), d.scene.settings["Scene"].i32("frame_end")), (1, 5));
    let p = std::env::temp_dir().join(format!("xen_{}.abc", std::process::id())); export(&d, &made, &p, &AlembicExport::default()).unwrap(); let mut e = Document::new(); import(&mut e, &p, &AlembicImport::default()).unwrap(); check(&e);
    let cam = |d: &Document| { let c = d.cameras.iter().next().unwrap().1; ["lens", "sensor_width", "sensor_height", "clip_end"].map(|k| c.props.f32(k)) }; assert_eq!(cam(&d), [35.0, 36.0, 24.0, 1000.0]); assert_eq!(cam(&d), cam(&e)); std::fs::remove_file(p).unwrap();
}
#[test]
fn damage_is_an_error_and_not_a_crash() {
    let d = std::fs::read(file()).unwrap(); let p = std::env::temp_dir().join(format!("xen_{}_bad.abc", std::process::id())); assert!(ogawa::read(d[..d.len() / 2].to_vec()).is_err());
    for i in (16..d.len()).step_by(61) { let mut x = d.clone(); x[i] ^= 0x5A; std::fs::write(&p, &x).unwrap(); let _ = import(&mut Document::new(), &p, &AlembicImport::default()); } std::fs::remove_file(p).unwrap();
}

//! 3MF and DXF: a package written by hand after the specification, and our own back again.
use xen_core::{glam::*, *};
use xen_files::{dxf, threemf, zip};

const MODEL: &str = r##"<?xml version="1.0"?><model unit="centimeter" xmlns="http://schemas.microsoft.com/3dmanufacturing/core/2015/02"><resources>
<basematerials id="5"><base name="Red &amp; hot" displaycolor="#FF0000"/><base name="Clear" displaycolor="#0000FF80"/></basematerials>
<object id="1" name="Tet" pid="5" pindex="0"><mesh><vertices><vertex x="0" y="0" z="0"/><vertex x="1" y="0" z="0"/><vertex x="0" y="1" z="0"/><vertex x="0" y="0" z="1e0"/></vertices>
<triangles><triangle v1="0" v2="2" v3="1"/><triangle v1="0" v2="1" v3="3" pid="5" p1="1"/><triangle v1="1" v2="2" v3="3"/><triangle v1="0" v2="3" v3="2"/></triangles></mesh></object>
<object id="2" name="Pair"><components><component objectid="1"/><component objectid="1" transform="0 1 0 -1 0 0 0 0 1 10 0 0"/></components></object></resources>
<build><item objectid="2" transform="2 0 0 0 2 0 0 0 2 0 0 5"/></build></model>"##;
fn package(m: &str) -> std::path::PathBuf { static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0); let p = std::env::temp_dir().join(format!("xen_{}_{}.3mf", std::process::id(), N.fetch_add(1, std::sync::atomic::Ordering::Relaxed))); std::fs::write(&p, zip::write(&[("_rels/.rels".into(), br#"<Relationships><Relationship Target="/3D/x.model" Id="a" Type="http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel"/></Relationships>"#.to_vec()), ("3D/x.model".into(), m.into())], 1).unwrap()).unwrap(); p }
/// World positions of all corners of the meshes shown.
fn soup(d: &Document) -> Vec<Vec3> { let e = xen_eval::evaluate(d, &xen_eval::EvalOptions { frame: 1.0, render: true }).unwrap(); let mut v: Vec<Vec3> = e.instances.iter().flat_map(|i| i.mesh.corner_vert.iter().map(|c| i.matrix.transform_point3(i.mesh.positions[*c as usize])).collect::<Vec<_>>()).collect(); v.sort_by(|a, b| a.to_array().map(|x| (x * 1e5).round() as i64).cmp(&b.to_array().map(|x| (x * 1e5).round() as i64))); v }

#[test]
fn packages_say_what_the_specification_says() {
    let p = package(MODEL); let mut d = Document::new(); let made = threemf::import(&mut d, &p, 1.0).unwrap(); assert_eq!(made.len(), 3); assert_eq!(d.meshes.iter().count(), 1); let v = soup(&d); assert_eq!(v.len(), 24);
    // The second copy is turned a quarter and moved by 10 cm, then both doubled and lifted by 5 cm.
    for w in [vec3(0.02, 0.0, 0.05), vec3(0.2, 0.02, 0.05), vec3(0.18, 0.0, 0.05), vec3(0.2, 0.0, 0.07)] { assert!(v.iter().any(|p| p.abs_diff_eq(w, 1e-6)), "{w} {v:?}"); }
    let m = d.meshes.iter().next().unwrap().1.clone(); assert_eq!(m.ints("material_index", Domain::Face), Some(&[0, 1, 0, 0][..])); let names: Vec<_> = m.materials.iter().map(|m| d.materials.get(m.unwrap()).unwrap().name.clone()).collect(); assert_eq!(names, ["Red & hot", "Clear"]);
    let e = xen_eval::evaluate(&d, &xen_eval::EvalOptions { frame: 1.0, render: true }).unwrap(); let q = p.with_extension("out.3mf"); threemf::export(&e, &made, &q, 1.0).unwrap(); let mut b = Document::new(); threemf::import(&mut b, &q, 1.0).unwrap(); let w = soup(&b); assert_eq!(v.len(), w.len()); for (a, b) in v.iter().zip(&w) { assert!(a.abs_diff_eq(*b, 1e-6)); }
    let c = b.materials.iter().find(|m| m.1.name == "Clear").unwrap().1.props.floats::<4>("diffuse_color"); assert!((c[2] - 1.0).abs() < 1e-3 && (c[3] - 0.5).abs() < 0.01, "{c:?}");
    let x = p.with_extension("dxf"); dxf::export(&e, &made, &x, 1.0).unwrap(); let t = std::fs::read_to_string(&x).unwrap(); assert_eq!(t.matches("3DFACE").count(), 8); assert_eq!(t.lines().count() % 2, 0); assert!(t.ends_with("0\nEOF\n")); for f in [p, q, x] { std::fs::remove_file(f).unwrap(); }
}
#[test]
fn mistakes_are_errors() { for m in [MODEL.replace("v3=\"2\"", "v3=\"9\""), MODEL.replace("<component objectid=\"1\"/>", "<component objectid=\"2\"/>"), MODEL.replace("centimeter", "league"), MODEL.replace("x=\"1\"", "x=\"\""), MODEL.replace("objectid=\"1\"", "objectid=\"77\"")] { let p = package(&m); assert!(threemf::import(&mut Document::new(), &p, 1.0).is_err()); std::fs::remove_file(p).unwrap(); } }

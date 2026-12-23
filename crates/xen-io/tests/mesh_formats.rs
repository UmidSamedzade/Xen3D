mod common;
use common::*;
use std::sync::Arc;
use xen_core::*;
use xen_io::{obj, ply, stl, Axis};

fn loaded(name: &str) -> Document {
    let mut doc = Document::new();
    let path = fixture(name);
    match path.extension().and_then(|e| e.to_str()) {
        Some("ply") => ply::import(&mut doc, &path, &Default::default()).expect("ply"),
        _ => stl::import(&mut doc, &path, &Default::default()).expect("stl"),
    };
    doc
}

#[test]
fn matches_blender() {
    for name in ["mesh/a.ply", "mesh/b.ply", "mesh/a.stl", "mesh/b.stl"] {
        check_scene(&loaded(name), &dump(&format!("{name}.json")), &Tolerance::default());
    }
    let mut doc = Document::new();
    let opt = stl::StlImport { use_facet_normal: true, global_scale: 2.0, forward_axis: Axis::NegZ, up_axis: Axis::Y, ..Default::default() };
    stl::import(&mut doc, fixture("mesh/a.stl"), &opt).expect("stl");
    check_scene(&doc, &dump("mesh/facet.stl.json"), &Tolerance::default());
    // Extra vertex properties become float attributes.
    let ply = loaded("mesh/a.ply");
    let m = ply.meshes.iter().next().expect("mesh").1;
    assert_eq!(m.floats("quality", Domain::Point).expect("quality"), [0.0, 1.5, 3.0, 4.5, 6.0, 7.5]);
}

/// What the exporters see: the document's meshes with their world matrices.
fn scene(doc: &Document) -> (EvalScene, Vec<Id<Object>>) {
    let instances: Vec<EvalInstance> = doc.objects.iter().filter_map(|(id, o)| {
        let ObjectData::Mesh(m) = o.data else { return None };
        let mesh = doc.mesh(m).expect("mesh").clone();
        let materials = mesh.materials.clone();
        Some(EvalInstance { more: Default::default(), object: id, mesh, strands: None, matrix: world(doc, id), materials, visibility: Default::default(), hide_render: false, random: 0.0 })
    }).collect();
    let ids = instances.iter().map(|i| i.object).collect();
    (EvalScene { frame: 1.0, instances, lights: vec![], camera: None, doc: Arc::new(doc.clone()) }, ids)
}

/// World-space corner positions per face, the thing every format must keep.
fn faces_in_world(doc: &Document) -> Vec<Vec<[i64; 3]>> {
    let mut out = vec![];
    for (id, o) in doc.objects.iter() {
        let ObjectData::Mesh(mid) = o.data else { continue };
        let m = doc.mesh(mid).expect("mesh");
        let w = world(doc, id);
        for f in m.iter_faces() {
            let mut p: Vec<[i64; 3]> = f.iter().map(|&v| w.transform_point3(m.positions[v as usize]).to_array().map(|x| (x * 1e4).round() as i64)).collect();
            let first = (0..p.len()).min_by_key(|&i| p[i]).expect("corner");
            p.rotate_left(first);
            out.push(p);
        }
    }
    out.sort();
    out
}

#[test]
fn exports_round_trip() {
    let mut doc = Document::new();
    obj::import(&mut doc, fixture("obj/full.obj"), &Default::default()).expect("obj");
    let (eval, ids) = scene(&doc);
    let dir = scratch("roundtrip");

    for one_object in [false, true] {
        let path = dir.join("a.obj");
        obj::export(&eval, &ids, &path, &obj::ObjExport { export_colors: true, one_object, ..Default::default() }).expect("export");
        let mut back = Document::new();
        obj::import(&mut back, &path, &Default::default()).expect("reimport");
        assert_eq!(faces_in_world(&back), faces_in_world(&doc), "obj");
        assert_eq!(back.objects.len(), if one_object { 1 } else { doc.objects.len() });
        for m in doc.materials.iter() {
            let b = back.materials.iter().find(|x| x.1.name == m.1.name).unwrap_or_else(|| panic!("material {} lost", m.1.name)).1;
            let get = |m: &Material, k: &str| m.tree.nodes["Principled BSDF"].input(k).expect("socket").default.clone();
            for k in ["Base Color", "Metallic", "Roughness", "IOR", "Alpha", "Specular IOR Level"] {
                let (a, b) = (get(m.1, k), get(b, k));
                let (a, b) = (a.as_floats().map(|v| v.to_vec()).unwrap_or_else(|| vec![a.as_f64().expect("number")]), b.as_floats().map(|v| v.to_vec()).unwrap_or_else(|| vec![b.as_f64().expect("number")]));
                for (x, y) in a.iter().zip(&b) { assert!((x - y).abs() < 1e-4, "{}.{k}: {x} {y}", m.1.name); }
            }
            assert_eq!(b.tree.links.len(), m.1.tree.links.len(), "{}: texture links", m.1.name);
        }
    }

    // Triangulated, with 3 decimals.
    let path = dir.join("t.obj");
    obj::export(&eval, &ids, &path, &obj::ObjExport { export_triangulated_mesh: true, decimals: 3, export_materials: false, ..Default::default() }).expect("export");
    let text = std::fs::read_to_string(&path).expect("read");
    assert!(text.lines().filter(|l| l.starts_with("f ")).all(|l| l.split_whitespace().count() == 4));
    assert!(text.lines().filter(|l| l.starts_with("v ")).all(|l| l.split_whitespace().skip(1).all(|n| n.split('.').nth(1).map_or(0, str::len) == 3)));

    for ascii in [false, true] {
        let path = dir.join("a.ply");
        ply::export(&eval, &ids, &path, &ply::PlyExport { ascii_format: ascii, export_normals: true, ..Default::default() }).expect("ply");
        let mut back = Document::new();
        ply::import(&mut back, &path, &ply::PlyImport { merge_verts: true, ..Default::default() }).expect("reimport");
        assert_eq!(faces_in_world(&back), faces_in_world(&doc), "ply ascii={ascii}");

        let path = dir.join("a.stl");
        stl::export(&eval, &ids, &path, &stl::StlExport { ascii_format: ascii, ..Default::default() }).expect("stl");
        let mut back = Document::new();
        stl::import(&mut back, &path, &Default::default()).expect("reimport");
        let tris: usize = doc.meshes.iter().map(|m| m.1.loop_tris().len()).sum();
        let m = back.meshes.iter().next().expect("mesh").1;
        assert_eq!(m.faces_len(), tris, "stl ascii={ascii}");
        let want: f64 = doc.meshes.iter().flat_map(|m| m.1.loop_tris().into_iter().map(move |t| { let [a, b, c] = t.corners.map(|c| m.1.positions[m.1.corner_vert[c as usize] as usize]); (b - a).cross(c - a).length() as f64 * 0.5 })).sum();
        assert!((m.area() - want).abs() < 1e-3, "{} {want}", m.area());
    }
}

/// Damaged input must give an error or a valid mesh, never a panic.
#[test]
fn survives_damaged_files() {
    let mut seed = 0x2545_F491_4F6C_DD1Du64;
    let mut rand = move |n: usize| { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; (seed % n.max(1) as u64) as usize };
    let dir = scratch("fuzz");
    for name in ["obj/full.obj", "obj/b.mtl", "mesh/a.ply", "mesh/b.ply", "mesh/a.stl", "mesh/b.stl"] {
        let good = std::fs::read(fixture(name)).expect("fixture");
        let ext = name.rsplit('.').next().expect("ext");
        for _ in 0..600 {
            let mut b = good.clone();
            for _ in 0..1 + rand(6) {
                if b.is_empty() { break; }
                let at = rand(b.len());
                match rand(6) {
                    0 => b.truncate(at),
                    1 => b[at] = rand(256) as u8,
                    2 => { b.remove(at); }
                    3 => { let piece = b[at..(at + 20).min(b.len())].to_vec(); b.splice(at..at, piece); }
                    4 => { let junk: [&[u8]; 6] = [b"-99999999999", b"nan", b"1e99", b" \\\n", b"\nf 1 1 1\n", b"4294967295"]; b.splice(at..at, junk[rand(6)].iter().copied()); }
                    _ => b[at] = b'0' + rand(10) as u8,
                }
            }
            let mut doc = Document::new();
            let result = match ext {
                "obj" => { let p = dir.join("f.obj"); std::fs::write(&p, &b).expect("write"); obj::import(&mut doc, &p, &Default::default()).map(drop) }
                "mtl" => { std::fs::write(dir.join("b.mtl"), &b).expect("write"); let p = dir.join("m.obj"); std::fs::write(&p, "mtllib b.mtl\nv 0 0 0\nv 1 0 0\nv 0 1 0\nusemtl all\nf 1 2 3\n").expect("write"); obj::import(&mut doc, &p, &Default::default()).map(drop) }
                "ply" => { ply::parse_bytes(&b, "f", &Default::default()).map(|m| m.validate().expect("valid")) }
                _ => stl::parse_bytes(&b, "f", &Default::default()).map(|m| m.validate().expect("valid")),
            };
            if result.is_ok() { for (_, m) in doc.meshes.iter() { m.validate().expect("valid mesh"); } }
        }
    }
}

#[test]
fn errors_say_where() {
    let dir = scratch("errors");
    let p = dir.join("bad.obj");
    std::fs::write(&p, "v 0 0 0\nv 1 0 0\nv 0 x 0\n").expect("write");
    let e = obj::import(&mut Document::new(), &p, &Default::default()).expect_err("bad").to_string();
    assert!(e.contains("line 3") && e.contains("bad.obj"), "{e}");
    std::fs::write(&p, "v 0 0 0\nf 1 2 3\n").expect("write");
    assert!(obj::import(&mut Document::new(), &p, &Default::default()).expect_err("bad").to_string().contains("vertex 2"));
    assert!(ply::parse_bytes(b"ply\nformat ascii 1.0\nelement vertex 1\nproperty float x\nbogus\n", "a", &Default::default()).expect_err("bad").to_string().contains("line 5"));
    assert!(stl::parse_bytes(&[0; 100], "a", &Default::default()).is_err());
}

#[test]
fn non_finite_ply_uvs_become_zero() {
    let path = scratch("ply-nan").join("nan.ply");
    std::fs::write(&path, "ply\nformat ascii 1.0\nelement vertex 3\nproperty float x\nproperty float y\nproperty float z\nproperty float s\nproperty float t\nelement face 1\nproperty list uchar int vertex_indices\nend_header\n0 0 0 nan inf\n1 0 0 0.5 0.25\n0 1 0 1 1\n3 0 1 2\n").expect("write");
    let mut doc = Document::new();
    ply::import(&mut doc, &path, &Default::default()).expect("import");
    let mesh = doc.meshes.iter().next().expect("mesh").1;
    let uv = mesh.uv("UVMap").expect("uv");
    assert_eq!(uv[0], Vec2::ZERO);
    assert_eq!(uv[1], Vec2::new(0.5, 0.25));
}

#[test]
fn a_damaged_vertex_is_an_error_not_a_zero() {
    let path = scratch("obj-nan").join("nan.obj");
    std::fs::write(&path, "o Box\nv 0 0 0\nv 1 0 0\nv nan 1 0\nf 1 2 3\n").expect("write");
    let e = xen_io::obj::import(&mut Document::new(), &path, &Default::default()).expect_err("it was read").to_string();
    assert!(e.contains("line 4") && e.contains("nan"), "{e}");
}

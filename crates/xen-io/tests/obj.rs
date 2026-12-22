mod common;
use common::*;
use xen_core::*;
use xen_io::{obj::*, Axis};

fn import_file(name: &str, opt: &ObjImport) -> Document {
    let mut doc = Document::new();
    import(&mut doc, fixture(name), opt).expect("import");
    doc
}

#[test]
fn matches_blender_geometry_and_materials() {
    let doc = import_file("obj/full.obj", &ObjImport::default());
    let want = dump("obj/full.json");
    // "Bad" holds a face with a repeated vertex; Blender's triangulator may start its remainder at another corner.
    let mut trimmed = want.clone();
    trimmed["objects"].as_object_mut().expect("objects").remove("Bad");
    let mut ours = doc.clone();
    let bad = ours.object_named("Bad").expect("Bad");
    let ObjectData::Mesh(mid) = ours.objects.get(bad).expect("obj").data else { panic!() };
    let m = ours.mesh(mid).expect("mesh").clone();
    assert_eq!(m.faces_len(), 3);
    assert_eq!(m.positions.len(), 4);
    let mut sets: Vec<Vec<u32>> = m.iter_faces().map(|f| { let mut v = f.to_vec(); v.sort(); v }).collect();
    sets.sort();
    assert_eq!(sets, [vec![0, 1, 2], vec![0, 1, 3], vec![0, 2, 3]]);
    ours.objects.remove(bad);
    check_scene(&ours, &trimmed, &Tolerance::default());
    check_materials(&doc, &want);
}

#[test]
fn matches_blender_material_nodes() {
    let doc = import_file("obj/mats.obj", &ObjImport::default());
    let mut want = dump("obj/mats.json");
    // Blender leaves two links on one socket when two maps name it; Xen3D keeps the first.
    for m in want["materials"].as_object_mut().expect("materials").values_mut() {
        let links = m["tree"]["links"].as_array_mut().expect("links");
        let mut seen = std::collections::HashSet::new();
        links.retain(|l| seen.insert((l[2].to_string(), l[3].to_string())));
    }
    check_materials(&doc, &want);
}

#[test]
fn matches_blender_groups_and_axes() {
    check_scene(&import_file("obj/groups.obj", &ObjImport::default()), &dump("obj/groups.json"), &Tolerance::default());
    let opt = ObjImport { use_split_groups: true, import_vertex_groups: true, forward_axis: Axis::X, up_axis: Axis::Z, global_scale: 2.0, ..Default::default() };
    check_scene(&import_file("obj/groups.obj", &opt), &dump("obj/groups_opts.json"), &Tolerance::default());
    let opt = ObjImport { import_vertex_groups: true, ..Default::default() };
    // Blender 5.2.1 creates the groups but leaves them empty; Xen3D assigns the faces' vertices with weight 1.
    let mut doc = import_file("obj/groups.obj", &opt);
    let id = doc.object_named("groups").expect("object");
    let ObjectData::Mesh(mid) = doc.objects.get(id).expect("object").data else { panic!() };
    let m = doc.mesh_mut(mid).expect("mesh");
    let in_group: Vec<Vec<u16>> = m.weights.iter().map(|w| w.iter().map(|x| x.0).collect()).collect();
    assert_eq!(in_group, [vec![0, 1], vec![0, 1], vec![0, 1, 2], vec![0, 2], vec![1, 2], vec![1, 2]]);
    assert!(m.weights.iter().flatten().all(|w| w.1 == 1.0));
    m.weights = vec![Default::default(); 6];
    check_scene(&doc, &dump("obj/groups_vg.json"), &Tolerance::default());
}

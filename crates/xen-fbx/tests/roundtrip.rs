//! Procedural scenes through export and import, and damaged files.
use std::sync::Arc;
use xen_core::glam::{DMat3, Vec2, Vec3};
use xen_core::*;
use xen_fbx::{FbxExport, FbxImport, export, import};

fn key(frame: f32, value: f32) -> Keyframe {
    Keyframe { frame, value, handle_left: [frame - 1.0, value], handle_right: [frame + 1.0, value], interpolation: "LINEAR".into(), easing: "AUTO".into(), handle_left_type: "AUTO".into(), handle_right_type: "AUTO".into(), ..Default::default() }
}
fn curve(path: &str, index: u32, keys: &[(f32, f32)]) -> FCurve {
    FCurve { data_path: path.into(), array_index: index, group: String::new(), slot: "OBSlot".into(), extrapolation: "CONSTANT".into(), mute: false, keys: keys.iter().map(|&(f, v)| key(f, v)).collect(), cycles: false, ..Default::default() }
}
fn bone(name: &str, parent: Option<&str>, head: Vec3, tail: Vec3, roll: f32) -> Bone {
    Bone { name: name.into(), parent: parent.map(Into::into), use_connect: false, head, tail, roll, use_deform: true, head_radius: 0.1, tail_radius: 0.05, envelope_distance: 0.25, inherit_scale: "FULL".into(), use_inherit_rotation: true, use_local_location: true, collections: vec![], props: PropBag::new("types/Bone"), custom: Default::default() }
}

/// A skinned, shape-keyed box with a material and a two-bone armature that bends over ten frames.
fn scene() -> Document {
    let mut doc = Document::new();
    let p = |x: f32, y: f32, z: f32| Vec3::new(x, y, z);
    let positions = vec![p(-1.0, -1.0, 0.0), p(1.0, -1.0, 0.0), p(1.0, 1.0, 0.0), p(-1.0, 1.0, 0.0), p(-1.0, -1.0, 2.0), p(1.0, -1.0, 2.0), p(1.0, 1.0, 2.0), p(-1.0, 1.0, 2.0)];
    let faces: [[u32; 4]; 6] = [[0, 3, 2, 1], [4, 5, 6, 7], [0, 1, 5, 4], [1, 2, 6, 5], [2, 3, 7, 6], [3, 0, 4, 7]];
    let mut m = Mesh::from_polygons("Box", positions, &[], faces).unwrap();
    m.set_uv("Main", (0..24).map(|i| Vec2::new(i as f32 / 24.0, (i % 4) as f32 / 4.0)).collect()).unwrap();
    m.set_attr("Paint", Domain::Corner, AttrData::ByteColor((0..24).map(|i| [i * 10, 128, 255 - i, 255]).collect())).unwrap();
    m.set_attr("sharp_face", Domain::Face, AttrData::Bool(vec![true; 6])).unwrap();
    let mat = doc.new_material("Paint");
    m.materials = vec![Some(mat)];
    m.vertex_groups = vec!["lower".into(), "upper".into()];
    m.weights = (0..8).map(|v| if v < 4 { std::iter::once((0u16, 1.0f32)).collect() } else { [(1u16, 0.75f32), (0, 0.25)].into_iter().collect() }).collect();
    let mut up = m.positions.clone();
    up[6].z += 0.5;
    let basis = ShapeKey { name: "Basis".into(), value: 0.0, slider_min: 0.0, slider_max: 1.0, mute: false, relative_to: 0, vertex_group: String::new(), positions: m.positions.clone() };
    m.shape_keys = Some(ShapeKeys { relative: true, eval_time: 0.0, keys: vec![basis.clone(), ShapeKey { name: "Peak".into(), value: 0.25, positions: up, ..basis }], anim: Default::default() });
    let mesh = doc.add_mesh(m);
    let arm = doc.armatures.insert(Armature { name: "Rig".into(), bones: vec![bone("lower", None, p(0.0, 0.0, 0.0), p(0.0, 0.0, 1.0), 0.3), bone("upper", Some("lower"), p(0.0, 0.0, 1.0), p(0.0, 0.5, 1.8), -0.2)], rest_position: false, props: PropBag::new("types/Armature"), anim: Default::default(), custom: Default::default() });
    let rig = doc.add_object("Rig", ObjectData::Armature(arm));
    let box_ = doc.add_object("Box", ObjectData::Mesh(mesh));
    let action = doc.actions.insert(Action { name: "Bend".into(), curves: vec![curve("pose.bones[\"upper\"].rotation_quaternion", 0, &[(1.0, 1.0), (11.0, 0.9)]), curve("pose.bones[\"upper\"].rotation_quaternion", 1, &[(1.0, 0.0), (11.0, 0.43589)])], frame_range: None, custom: Default::default() });
    let o = doc.objects.get_mut(rig).unwrap();
    o.anim.action = Some(action);
    o.anim.action_slot = "OBSlot".into();
    let mut modifier = Modifier::new("Armature", "ARMATURE").unwrap();
    modifier.props.set_raw("object", PropValue::Ref(DataRef::Object(rig)));
    let o = doc.objects.get_mut(box_).unwrap();
    o.parent = Some(rig);
    o.modifiers.push(modifier);
    doc
}

fn folder(name: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("xen-fbx-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn write(doc: &Document, path: &std::path::Path, opt: &FbxExport) {
    let eval = EvalScene { frame: 1.0, instances: vec![], lights: vec![], camera: None, doc: Arc::new(doc.clone()) };
    export(doc, &eval, &[], path, opt).unwrap();
}

fn object<'a>(d: &'a Document, name: &str) -> &'a Object { d.objects.get(d.object_named(name).expect(name)).unwrap() }

#[test]
fn export_then_import_keeps_the_scene() {
    let dir = folder("roundtrip");
    let file = dir.join("box.fbx");
    let source = scene();
    write(&source, &file, &FbxExport::default());
    let mut doc = Document::new();
    import(&mut doc, &file, &FbxImport::default()).unwrap();

    // Blender's defaults: the armature carries no scale or rotation after the round trip.
    let rig = object(&doc, "Rig");
    assert!((rig.trs.scale - Vec3::ONE).length() < 1e-5 && rig.trs.euler.length() < 1e-5, "{:?}", rig.trs);
    let ObjectData::Mesh(mid) = object(&doc, "Box").data else { panic!("not a mesh") };
    let m = doc.mesh(mid).unwrap();
    m.validate().unwrap();
    let ObjectData::Mesh(orig) = object(&source, "Box").data else { panic!() };
    let o = source.mesh(orig).unwrap();
    assert_eq!((m.verts_len(), m.edges_len(), m.faces_len()), (8, 12, 6));
    assert_eq!(m.corner_vert, o.corner_vert);
    // The same edges in the same order; the file stores each in the direction of its first face.
    let undirected = |e: &[[u32; 2]]| e.iter().map(|&[a, b]| [a.min(b), a.max(b)]).collect::<Vec<_>>();
    assert_eq!(undirected(&m.edges), undirected(&o.edges));
    for (a, b) in m.positions.iter().zip(&o.positions) { assert!((*a - *b).length() < 1e-5); }
    for (a, b) in m.uv("Main").unwrap().iter().zip(o.uv("Main").unwrap()) { assert!((*a - *b).length() < 1e-6); }
    assert_eq!(m.attr("Paint").unwrap().data, o.attr("Paint").unwrap().data);
    // The top face's custom normal points up.
    let normals = m.corner_normals();
    for c in m.face(1) { assert!((normals[c] - Vec3::Z).length() < 1e-5); }
    assert_eq!(m.vertex_groups, ["lower", "upper"]);
    for v in 0..8 {
        for &(g, w) in &o.weights[v] { assert!(m.weights[v].iter().any(|x| x.0 == g && (x.1 - w).abs() < 1e-6), "vertex {v}"); }
    }
    let keys = &m.shape_keys.as_ref().unwrap().keys;
    assert_eq!(keys.iter().map(|k| k.name.as_str()).collect::<Vec<_>>(), ["Basis", "Peak"]);
    assert!((keys[1].value - 0.25).abs() < 1e-6 && (keys[1].positions[6].z - 2.5).abs() < 1e-6, "value {} point {:?}", keys[1].value, keys[1].positions[6]);

    let ObjectData::Armature(aid) = rig.data else { panic!() };
    let a = doc.armatures.get(aid).unwrap();
    let names: Vec<&str> = a.bones.iter().map(|b| b.name.as_str()).collect();
    assert_eq!(names, ["lower", "upper", "upper_end"]);
    for (name, head, tail, roll) in [("lower", Vec3::ZERO, Vec3::Z, 0.3f32), ("upper", Vec3::Z, Vec3::new(0.0, 0.5, 1.8), -0.2)] {
        let b = a.bone(name).unwrap();
        assert!((b.head - head).length() < 1e-5, "{name} head {:?}", b.head);
        assert!((b.tail - tail).length() < 1e-5, "{name} tail {:?}", b.tail);
        assert!((b.roll - roll).abs() < 1e-5, "{name} roll {}", b.roll);
    }
    // The action comes back on the bones, one frame later as with Blender's anim_offset.
    let action = doc.actions.get(rig.anim.action.unwrap()).unwrap();
    let c = action.curves.iter().find(|c| c.data_path == "pose.bones[\"upper\"].rotation_quaternion" && c.array_index == 1).unwrap();
    assert_eq!(c.keys.len(), 11);
    assert_eq!((c.keys[0].frame, c.keys[10].frame), (1.0, 11.0));
    let expected = 0.43589 / (0.9f32 * 0.9 + 0.43589 * 0.43589).sqrt();
    assert!(c.keys[0].value.abs() < 1e-5 && (c.keys[10].value - expected).abs() < 1e-4, "{}", c.keys[10].value);

    // ufbx reads the same file: one skin with two clusters, one blend channel, Y up in centimetres.
    let scene = ufbx::load_file(file.to_str().unwrap(), Default::default()).unwrap();
    assert_eq!((scene.skin_deformers.len(), scene.skin_clusters.len(), scene.blend_channels.len(), scene.anim_stacks.len()), (1, 2, 1, 1));
    assert_eq!(scene.settings.axes.up, ufbx::CoordinateAxis::PositiveY);
    assert!((scene.settings.unit_meters - 0.01).abs() < 1e-9);
    let node = scene.nodes.iter().find(|n| &*n.element.name == "Rig").unwrap();
    assert!((node.local_transform.scale.x - 100.0).abs() < 1e-6);
    let turn = DMat3::from_rotation_x(-std::f64::consts::FRAC_PI_2);
    let q = node.local_transform.rotation;
    assert!(DMat3::from_quat(xen_core::glam::DQuat::from_xyzw(q.x, q.y, q.z, q.w)).abs_diff_eq(turn, 1e-9));
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn damaged_files_are_errors_not_panics() {
    let dir = folder("damaged");
    let file = dir.join("box.fbx");
    write(&scene(), &file, &FbxExport::default());
    let good = std::fs::read(&file).unwrap();
    let bad = dir.join("bad.fbx");
    let attempt = |bytes: &[u8]| {
        std::fs::write(&bad, bytes).unwrap();
        let mut doc = Document::new();
        let r = import(&mut doc, &bad, &FbxImport::default());
        match r {
            Ok(_) => { for (_, m) in doc.meshes.iter() { m.validate().unwrap(); } }
            Err(_) => assert!(doc.objects.is_empty(), "a failed import must leave the document alone"),
        }
    };
    for bytes in [&b""[..], b"not an fbx file at all", b"Kaydara FBX Binary  \x00\x1a\x00\xe8\x1c\x00\x00", b"; FBX 7.4.0 project file\nObjects: {"] { attempt(bytes); }
    for cut in (0..good.len()).step_by(good.len() / 200) { attempt(&good[..cut]); }
    // Deterministic pseudo-random damage.
    let mut seed = 0x2545_f491_4f6c_dd1du64;
    let mut random = move || { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; seed as usize };
    for _ in 0..600 {
        let mut bytes = good.clone();
        for _ in 0..1 + random() % 8 { let i = 27 + random() % (bytes.len() - 27); bytes[i] ^= 1 << (random() % 8); }
        attempt(&bytes);
    }
    let mut doc = Document::new();
    assert!(import(&mut doc, dir.join("missing.fbx"), &FbxImport::default()).is_err());
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn options_that_are_not_supported_say_so() {
    let dir = folder("unsupported");
    let file = dir.join("box.fbx");
    write(&scene(), &file, &FbxExport::default());
    let mut doc = Document::new();
    let err = import(&mut doc, &file, &FbxImport { use_alpha_decals: true, ..Default::default() }).unwrap_err().to_string();
    assert!(err.contains("use_alpha_decals"), "{err}");
    let eval = EvalScene { frame: 1.0, instances: vec![], lights: vec![], camera: None, doc: Arc::new(scene()) };
    let err = export(&scene(), &eval, &[], &file, &FbxExport { use_mesh_edges: true, ..Default::default() }).unwrap_err().to_string();
    assert!(err.contains("use_mesh_edges"), "{err}");
}

fn load(path: &std::path::Path) -> ufbx::SceneRoot {
    ufbx::load_file(path.to_str().unwrap(), Default::default()).map_err(|e| e.description.to_string()).unwrap()
}

/// Values of the curve on one component of a node's property, one per baked frame.
fn baked(scene: &ufbx::Scene, stack: &str, node: &str, property: &str, axis: usize) -> Vec<(f64, f64)> {
    let stack = scene.anim_stacks.iter().find(|s| s.element.name.as_ref() == stack).unwrap_or_else(|| panic!("no stack {stack}"));
    for layer in &stack.layers {
        for prop in &layer.anim_props {
            if prop.element.name.as_ref() == node && prop.prop_name.as_ref() == property && let Some(curve) = &prop.anim_value.curves[axis] {
                return curve.keyframes.iter().map(|k| (k.time, k.value)).collect();
            }
        }
    }
    panic!("no {property} curve on {node}")
}

fn flat_square() -> Mesh {
    let p = |x: f32, y: f32| Vec3::new(x, y, 0.0);
    let mut m = Mesh::from_polygons("Square", vec![p(0.0, 0.0), p(1.0, 0.0), p(1.0, 1.0), p(0.0, 1.0)], &[], [[0u32, 1, 2, 3]]).unwrap();
    m.set_uv("Main", vec![Vec2::new(0.0, 0.0), Vec2::new(1.0, 0.0), Vec2::new(1.0, 1.0), Vec2::new(0.0, 1.0)]).unwrap();
    m
}

#[test]
fn tangents_follow_the_uv_axes() {
    let dir = folder("tangent");
    let file = dir.join("t.fbx");
    let mut doc = Document::new();
    let mesh = doc.add_mesh(flat_square());
    doc.add_object("Square", ObjectData::Mesh(mesh));
    write(&doc, &file, &FbxExport { use_tspace: true, ..Default::default() });
    let scene = load(&file);
    let m = &scene.meshes[0];
    for i in 0..4 {
        let (t, b) = (m.vertex_tangent[i], m.vertex_bitangent[i]);
        assert!((t.x - 1.0).abs() < 1e-5 && t.y.abs() < 1e-5 && t.z.abs() < 1e-5, "{} {} {}", t.x, t.y, t.z);
        assert!((b.y - 1.0).abs() < 1e-5 && b.x.abs() < 1e-5, "{} {} {}", b.x, b.y, b.z);
    }
}

#[test]
fn subdivision_is_applied_or_handed_on() {
    let dir = folder("subsurf");
    let file = dir.join("s.fbx");
    let mut doc = scene();
    let id = doc.object_named("Box").unwrap();
    let mut subsurf = Modifier::new("Smooth", "SUBSURF").unwrap();
    subsurf.props.set("levels", 1i64).unwrap();
    subsurf.props.set("render_levels", 2i64).unwrap();
    let ObjectData::Mesh(mid) = object(&doc, "Box").data else { panic!() };
    Arc::make_mut(doc.meshes.get_mut(mid).unwrap()).shape_keys = None;
    doc.objects.get_mut(id).unwrap().modifiers.insert(0, subsurf);

    // Applied before the skin, at the viewport level as Blender does: a cube subdivided once has 26 vertices.
    write(&doc, &file, &FbxExport::default());
    let applied = load(&file);
    // The skinned mesh is written beside its armature, not under it.
    let parent = applied.nodes.iter().find(|n| n.element.name.as_ref() == "Box").and_then(|n| n.parent.as_ref()).unwrap();
    assert!(parent.is_root);
    assert_eq!((applied.meshes[0].num_vertices, applied.meshes[0].skin_deformers.len()), (26, 1));

    // Handed to the engine: the cage is written and the modifier comes back on import.
    write(&doc, &file, &FbxExport { use_subsurf: true, ..Default::default() });
    let mut back = Document::new();
    import(&mut back, &file, &FbxImport { use_subsurf: true, ..Default::default() }).unwrap();
    let o = object(&back, "Box");
    assert_eq!(o.modifiers.iter().map(|m| m.kind.as_str()).collect::<Vec<_>>(), ["SUBSURF", "ARMATURE"]);
    assert_eq!((o.modifiers[0].props.i32("levels"), o.modifiers[0].props.i32("render_levels")), (1, 2));
    let ObjectData::Mesh(mid) = o.data else { panic!() };
    assert_eq!(back.mesh(mid).unwrap().positions.len(), 8);
}

#[test]
fn baked_space_transform_moves_the_scale_into_the_mesh() {
    let dir = folder("bake-space");
    let file = dir.join("b.fbx");
    let mut doc = Document::new();
    let mesh = doc.add_mesh(flat_square());
    let id = doc.add_object("Square", ObjectData::Mesh(mesh));
    doc.objects.get_mut(id).unwrap().trs.location = Vec3::new(1.0, 2.0, 3.0);
    write(&doc, &file, &FbxExport { bake_space_transform: true, ..Default::default() });
    let scene = load(&file);
    let node = scene.nodes.iter().find(|n| n.element.name.as_ref() == "Square").unwrap();
    let t = node.local_transform;
    // Y up in centimetres: (1, 2, 3) is (100, 300, -200), with no scale or rotation left on the node.
    assert!((t.translation.x - 100.0).abs() < 1e-3 && (t.translation.y - 300.0).abs() < 1e-3 && (t.translation.z + 200.0).abs() < 1e-3);
    assert!((t.scale.x - 1.0).abs() < 1e-5 && t.rotation.w.abs() > 0.99999);
    let far = scene.meshes[0].vertices[2];
    assert!((far.x - 100.0).abs() < 1e-3 && far.y.abs() < 1e-3 && (far.z + 100.0).abs() < 1e-3);
}

#[test]
fn constraints_drivers_cycles_and_easing_are_baked() {
    let dir = folder("bake");
    let file = dir.join("a.fbx");
    let mut doc = Document::new();
    let a = doc.add_object("Target", ObjectData::Empty);
    let b = doc.add_object("Follower", ObjectData::Empty);
    let mut c = curve("location", 0, &[(1.0, 0.0), (11.0, 1.0)]);
    c.cycles = true;
    let mut eased = curve("location", 2, &[(1.0, 0.0), (11.0, 1.0)]);
    eased.keys[0].interpolation = "QUAD".into();
    eased.keys[0].easing = "EASE_IN".into();
    let action = doc.actions.insert(Action { name: "Slide".into(), curves: vec![c, eased], frame_range: Some([1.0, 21.0]), custom: Default::default() });
    let o = doc.objects.get_mut(a).unwrap();
    o.anim.action = Some(action);
    o.anim.action_slot = "OBSlot".into();
    let mut copy = Constraint { name: "Copy".into(), kind: "COPY_LOCATION".into(), mute: false, influence: 1.0, props: PropBag::new("constraints/COPY_LOCATION"), targets: vec![] };
    copy.props.set_raw("target", PropValue::Ref(DataRef::Object(a)));
    doc.objects.get_mut(b).unwrap().constraints.push(copy);
    let driven = doc.add_object("Driven", ObjectData::Empty);
    doc.objects.get_mut(driven).unwrap().anim.drivers.push(Driver { data_path: "location".into(), array_index: 1, kind: "SCRIPTED".into(), expression: "frame * 2".into(), vars: vec![], keys: vec![], polynomial: vec![], mute: false, ..Default::default() });
    doc.scene.settings.get_mut("Scene").unwrap().set("frame_start", 1i64).unwrap();
    doc.scene.settings.get_mut("Scene").unwrap().set("frame_end", 11i64).unwrap();
    write(&doc, &file, &FbxExport { bake_anim_simplify_factor: 0.0, axis_forward: "Y".into(), axis_up: "Z".into(), ..Default::default() });
    let scene = load(&file);
    let near = |v: f64, w: f64| assert!((v - w).abs() < 1e-3, "{v} != {w}");

    // Cycled: frame 16 repeats frame 6; eased: a quarter of the way up at the middle of the span.
    let x = baked(&scene, "Target|Slide", "Target", "Lcl Translation", 0);
    assert_eq!(x.len(), 21);
    near(x[5].1, 50.0);
    near(x[15].1, 50.0);
    near(baked(&scene, "Target|Slide", "Target", "Lcl Translation", 2)[5].1, 25.0);
    // The follower takes the target's location in the scene's own take.
    let follower = baked(&scene, "Scene", "Follower", "Lcl Translation", 0);
    assert_eq!(follower.len(), 11);
    // frame * 2 at frame 6, in centimetres.
    near(baked(&scene, "Scene", "Driven", "Lcl Translation", 1)[5].1, 1200.0);
}

#[test]
fn every_compatible_action_is_a_take_in_blender_order() {
    let dir = folder("takes");
    let file = dir.join("t.fbx");
    let mut doc = Document::new();
    let slide = |doc: &mut Document, name: &str, path: &str, to: f32| doc.actions.insert(Action { name: name.into(), curves: vec![curve(path, 0, &[(1.0, 0.0), (5.0, to)])], frame_range: None, custom: Default::default() });
    let (z, a) = (slide(&mut doc, "Zed", "location", 1.0), slide(&mut doc, "alpha", "location", 2.0));
    // No object has this bone, so no object can play it.
    slide(&mut doc, "bone", "pose.bones[\"none\"].location", 1.0);
    for (name, action) in [("b", z), ("C", a)] {
        let id = doc.add_object(name, ObjectData::Empty);
        let o = doc.objects.get_mut(id).unwrap();
        o.anim.action = Some(action);
        o.anim.action_slot = "OBSlot".into();
    }
    write(&doc, &file, &FbxExport::default());
    let scene = load(&file);
    let names: Vec<&str> = scene.anim_stacks.iter().map(|s| s.element.name.as_ref()).collect();
    // Objects by byte order, actions ignoring case.
    assert_eq!(names, ["C|alpha", "C|Zed", "b|alpha", "b|Zed"]);
    // Object "b" playing the other object's action moves to 2 units, in centimetres.
    assert!((baked(&scene, "b|alpha", "b", "Lcl Translation", 0).last().unwrap().1 - 200.0).abs() < 1e-3);
}

/// A lost picture is told, not left out in silence; an unknown way with paths is refused.
#[test]
fn missing_pictures_are_told() {
    let dir = folder("lost"); let file = dir.join("a.fbx"); let mut doc = Document::new(); let mut i = Image::generated("wood", 1, 1, [0.0; 4], false); i.source = "FILE".into(); i.filepath = "//nowhere/wood.png".into(); i.pixels = None; let i = doc.images.insert(i);
    let mut t = NodeTree::default_material(); let x = t.add("ShaderNodeTexImage", None).unwrap(); t.nodes[&x].props.set_raw("image", DataRef::Image(i)); t.link_named(&x, "Color", "Principled BSDF", "Base Color").unwrap();
    let k = doc.materials.insert(Material { name: "m".into(), tree: t, ..Default::default() }); let mut m = flat_square(); m.materials = vec![Some(k)]; let m = doc.add_mesh(m); let o = doc.add_object("box", ObjectData::Mesh(m));
    let eval = EvalScene { frame: 1.0, instances: vec![], lights: vec![], camera: None, doc: Arc::new(doc.clone()) }; let notes = export(&doc, &eval, &[o], &file, &FbxExport { path_mode: "COPY".into(), ..Default::default() }).unwrap(); assert!(notes.iter().any(|n| n.contains("wood")), "{notes:?}");
}

//! A small scene evaluated by Blender 5.2.1 (fixtures/make_scene.py), rebuilt here and compared.
use serde_json::Value as J;
use std::collections::HashMap;
use xen_core::*;
use xen_eval::*;

fn f(j: &J) -> f32 { j.as_f64().unwrap() as f32 }
fn l(j: &J) -> &[J] { j.as_array().unwrap() }
fn v3(j: &J) -> Vec3 { Vec3::new(f(&j[0]), f(&j[1]), f(&j[2])) }
fn mat(j: &J) -> Mat4 { Mat4::from_cols_slice(&l(j).iter().map(f).collect::<Vec<_>>()).transpose() }
fn points(j: &J) -> Vec<Vec3> { l(j).chunks(3).map(|c| Vec3::new(f(&c[0]), f(&c[1]), f(&c[2]))).collect() }
fn off(a: &Mat4, b: &Mat4) -> f32 { a.to_cols_array().iter().zip(b.to_cols_array()).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max) }
fn area(m: &Mesh) -> f32 { m.loop_tris().iter().map(|t| { let p = t.corners.map(|c| m.positions[m.corner_vert[c as usize] as usize]); (p[1] - p[0]).cross(p[2] - p[0]).length() * 0.5 }).sum() }
fn volume(m: &Mesh) -> f32 { m.loop_tris().iter().map(|t| { let p = t.corners.map(|c| m.positions[m.corner_vert[c as usize] as usize]); p[0].dot(p[1].cross(p[2])) / 6.0 }).sum() }
/// Largest distance when every point is paired with its own nearest partner. Subdivision numbers its points by edge, and the
/// edges of a mesh rebuilt from faces come in another order than Blender's, so order cannot be compared here.
fn apart(a: &[Vec3], b: &[Vec3]) -> f32 { let mut free: Vec<Vec3> = b.to_vec(); let mut worst = 0f32; for p in a { let (k, d) = free.iter().enumerate().map(|(i, q)| (i, p.distance(*q))).min_by(|x, y| x.1.total_cmp(&y.1)).expect("as many points as Blender"); worst = worst.max(d); free.swap_remove(k); } worst }
fn modifier(kind: &str, set: &[(&str, PropValue)]) -> Modifier { let mut m = Modifier::new(kind, kind).unwrap(); for (k, v) in set { m.props.set(k, v.clone()).unwrap(); } m }

fn build(j: &J) -> (Document, HashMap<String, Id<Object>>) {
    let mut d = Document::new(); let mut id = HashMap::new(); let root = d.scene.root;
    for name in ["body", "cut", "mover", "level", "limb", "rig", "held", "part.1", "part.2", "nest", "one", "two", "cam"] {
        let data = if let Some(b) = j["base"].get(name) { let faces: Vec<Vec<u32>> = serde_json::from_value(b["faces"].clone()).unwrap(); ObjectData::Mesh(d.add_mesh(Mesh::from_polygons(name, points(&b["verts"]), &[], &faces).unwrap())) }
            else if name == "cam" { let c = d.new_camera(name); d.cameras.get_mut(c).unwrap().dof.set("use_dof", true).unwrap(); ObjectData::Camera(c) }
            else if name == "rig" { let bones = ["up", "low"].iter().map(|n| { let b = &j["bones"][*n]; Bone { name: n.to_string(), parent: (*n == "low").then(|| "up".into()), use_connect: *n == "low", head: v3(&b[0]), tail: v3(&b[1]), roll: xen_anim::roll_from_matrix(&Mat3::from_mat4(mat(&b[2]))), use_deform: true, head_radius: 0.1, tail_radius: 0.1, envelope_distance: 0.25, inherit_scale: "FULL".into(), use_inherit_rotation: true, use_local_location: true, collections: vec![], props: PropBag::new("types/Bone"), custom: Default::default() } }).collect(); ObjectData::Armature(d.armatures.insert(Armature { name: "rig".into(), bones, rest_position: false, props: PropBag::new("types/Armature"), anim: Default::default(), custom: Default::default() })) }
            else { ObjectData::Empty };
        let o = d.add_object(name, data); id.insert(name.to_string(), o); let t = &j["objects"][name]; let ob = d.objects.get_mut(o).unwrap(); ob.trs = Trs { location: v3(&t["trs"][0]), euler: v3(&t["trs"][1]), scale: v3(&t["trs"][2]), ..Default::default() }; if let Some(i) = t.get("inverse") { ob.parent_inverse = mat(i); }
    }
    let r = |n: &str| PropValue::Ref(DataRef::Object(id[n])); let ob = |d: &mut Document, n: &str, g: &dyn Fn(&mut Object)| g(d.objects.get_mut(id[n]).unwrap());
    ob(&mut d, "cut", &|o| o.parent = Some(id["mover"])); ob(&mut d, "held", &|o| { o.parent = Some(id["rig"]); o.parent_bone = Some("low".into()); });
    ob(&mut d, "body", &|o| o.modifiers = vec![modifier("BOOLEAN", &[("object", r("cut"))])]); ob(&mut d, "level", &|o| o.modifiers = vec![modifier("SUBSURF", &[("levels", PropValue::Int(1)), ("render_levels", PropValue::Int(2))])]);
    ob(&mut d, "limb", &|o| o.modifiers = vec![modifier("ARMATURE", &[("object", r("rig"))]), modifier("SUBSURF", &[("levels", PropValue::Int(1))])]);
    let ObjectData::Mesh(limb) = d.objects.get(id["limb"]).unwrap().data else { panic!() }; let m = d.mesh_mut(limb).unwrap(); m.vertex_groups = vec!["up".into(), "low".into()]; m.weights = l(&j["weights"]).iter().map(|w| l(w).iter().map(|x| (x[0].as_u64().unwrap() as u16, f(&x[1]))).collect()).collect();
    let key = |name: &str, positions| ShapeKey { name: name.into(), value: 0.0, slider_min: 0.0, slider_max: 1.0, mute: false, relative_to: 0, vertex_group: String::new(), positions };
    let driver = Driver { data_path: "key_blocks[\"fat\"].value".into(), array_index: 0, kind: "SCRIPTED".into(), expression: "x * 3 + frame / 20".into(), mute: false, polynomial: vec![], keys: vec![], vars: vec![DriverVar { name: "x".into(), kind: "SINGLE_PROP".into(), targets: vec![DriverTarget { id: Some(DataRef::Object(id["mover"])), data_path: "location.x".into(), bone: String::new(), transform_type: "LOC_X".into(), transform_space: "WORLD_SPACE".into(), rotation_mode: "AUTO".into() }] }], ..Default::default() };
    m.shape_keys = Some(ShapeKeys { relative: true, eval_time: 0.0, keys: vec![key("Basis", m.positions.clone()), key("fat", points(&j["shape"]))], anim: AnimData { drivers: vec![driver], ..Default::default() } });
    let curves = l(&j["keys"]).iter().map(|c| FCurve { data_path: "pose.bones[\"low\"].rotation_euler".into(), array_index: c[0].as_u64().unwrap() as u32, group: String::new(), slot: String::new(), extrapolation: "CONSTANT".into(), mute: false, cycles: false, keys: l(&c[1]).iter().map(|k| Keyframe { frame: f(&k[0]), value: f(&k[1]), handle_left: [f(&k[2]), f(&k[3])], handle_right: [f(&k[4]), f(&k[5])], interpolation: "BEZIER".into(), easing: "AUTO".into(), handle_left_type: "AUTO_CLAMPED".into(), handle_right_type: "AUTO_CLAMPED".into(), ..Default::default() }).collect(), ..Default::default() }).collect();
    let act = d.actions.insert(Action { name: "a".into(), curves, frame_range: None, custom: Default::default() });
    ob(&mut d, "rig", &|o| { let mut p = xen_anim::path::new_pose_bone(); p.trs.mode = RotationMode::Xyz; o.pose.insert("low".into(), p); o.anim.action = Some(act); });
    let col = |d: &mut Document, n: &str, objects: Vec<Id<Object>>| { for o in &objects { d.collections.get_mut(root).unwrap().objects.retain(|x| x != o); } d.collections.insert(Collection { name: n.into(), objects, ..Default::default() }) };
    let c1 = col(&mut d, "Inner", vec![id["part.1"]]); let c2 = col(&mut d, "Outer", vec![id["part.2"], id["nest"]]);
    for (n, c) in [("nest", c1), ("one", c1), ("two", c2)] { ob(&mut d, n, &|o| { o.props.set("instance_type", "COLLECTION").unwrap(); o.props.set("instance_collection", PropValue::Ref(DataRef::Collection(c))).unwrap(); }); }
    d.scene.camera = Some(id["cam"]); let ObjectData::Camera(c) = d.objects.get(id["cam"]).unwrap().data else { panic!() }; d.cameras.get_mut(c).unwrap().dof.set("focus_object", r("body")).unwrap(); (d, id)
}

#[test]
fn scene_matches_blender() {
    let j: J = serde_json::from_str(include_str!("fixtures/scene.json")).unwrap(); let (d, id) = build(&j); let opt = EvalOptions { frame: f(&j["frame"]), render: false }; let s = evaluate(&d, &opt).unwrap();
    for (n, o) in &id { if let Some(w) = j["objects"][n].get("world") { let e = off(&world_matrix(&d, *o, opt.frame).unwrap(), &mat(w)); assert!(e < 1e-5, "{n}: {e:.1e}"); } }
    // Every mesh and instance, in place, with its random number where it is a copy.
    let name = |i: &EvalInstance| d.objects.get(i.object).unwrap().name.clone(); let mut left: Vec<&EvalInstance> = s.instances.iter().collect();
    for w in l(&j["instances"]) {
        if w["type"] != "MESH" { continue; } let (n, m) = (w["name"].as_str().unwrap(), mat(&w["matrix"])); let k = left.iter().position(|i| name(i) == n && off(&i.matrix, &m) < 2e-5).unwrap_or_else(|| panic!("no {n} at {m:?}")); let i = left.remove(k);
        if w["copy"] == true { let r = w["random"].as_i64().unwrap() as u32 as f32 / u32::MAX as f32; assert!((i.random - r).abs() < 1e-6, "{n}: random {} for {r}", i.random); }
    }
    assert!(left.is_empty(), "too many: {:?}", left.iter().map(|i| name(i)).collect::<Vec<_>>());
    for (n, w) in j["meshes"].as_object().unwrap() {
        let m = &s.instances.iter().find(|i| name(i) == *n).unwrap().mesh; let c: Vec<usize> = serde_json::from_value(w["counts"].clone()).unwrap(); assert_eq!([m.verts_len(), m.edges_len(), m.faces_len()], c[..], "{n}");
        let v = points(&w["verts"]); if !v.is_empty() { let e = apart(&m.positions, &v); assert!(e < 1e-4, "{n}: {e:.1e}"); } else { assert!((volume(m) - f(&w["volume"])).abs() < 1e-4 && (area(m) - f(&w["area"])).abs() < 1e-3, "{n}: volume {} for {}", volume(m), w["volume"]); }
    }
    assert!((s.camera.unwrap().focus.unwrap() - f(&j["focus"])).abs() < 1e-5);
}
#[test]
fn random_numbers_are_those_of_cycles() {
    // Measured by rendering Object Info > Random as emission.
    for (n, r) in [("Cube", 0.313_141_94), ("Body.001", 0.589_273_75), ("étoile", 0.246_856_53f32), ("x", 0.733_917_95)] { let mut d = Document::new(); let m = d.add_mesh(xen_mesh::prim::cube(1.0).unwrap()); d.add_object(n, ObjectData::Mesh(m)); let s = evaluate(&d, &EvalOptions::of(&d)).unwrap(); assert!((s.instances[0].random - r).abs() < 1e-6); }
}
#[test]
fn joints_and_rest_drift() {
    let mut d = Document::new(); let m = d.add_mesh(xen_mesh::prim::cube(1.0).unwrap()); for (n, x) in [("a", 0.0), ("b", 1.25), ("c", 0.9)] { let o = d.add_object(n, ObjectData::Mesh(m)); d.objects.get_mut(o).unwrap().trs.location = Vec3::new(x, if n == "c" { 0.1 } else { 0.0 }, if n == "c" { 0.1 } else { 0.0 }); }
    let j = check_joints(&d, &[("a", "b"), ("a", "c")], &EvalOptions::of(&d)).unwrap(); assert!((j[0].gap - 0.25).abs() < 1e-6 && j[0].penetration == 0.0 && (j[0].at.x - 0.625).abs() < 1e-6); assert!(j[1].gap == 0.0 && (j[1].penetration - 0.1).abs() < 1e-6, "{j:?}");
    assert!(check_joints(&d, &[("a", "z")], &EvalOptions::of(&d)).unwrap_err().to_string().contains("'z'"));
    let s: J = serde_json::from_str(include_str!("fixtures/scene.json")).unwrap(); let (mut d, id) = build(&s); let r = rest_drift(&d, id["rig"], 1.0).unwrap(); assert_eq!(r.len(), 1); assert!(r[0].bone == "low" && r[0].degrees > 40.0);
    d.objects.get_mut(id["rig"]).unwrap().anim = Default::default(); assert!(rest_drift(&d, id["rig"], 1.0).unwrap().is_empty());
}

fn extra() -> J { serde_json::from_str(include_str!("fixtures/extra.json")).unwrap() }
fn place(d: &mut Document, o: Id<Object>, t: &J) { d.objects.get_mut(o).unwrap().trs = Trs { location: v3(&t[0]), euler: v3(&t[1]), scale: v3(&t[2]), ..Default::default() }; }
/// Here the nearest point lies on an edge or corner, and the normal of any face around it is right; Blender's pick follows the
/// order of its search tree. Only the place is compared, and for the two that are pushed along that normal, only roughly.
const TIES: [usize; 10] = [24, 36, 48, 60, 69, 96, 108, 120, 132, 144];
const PUSHED: [usize; 2] = [69, 144];
#[test]
fn shrinkwrap_matches_blender() {
    let j = extra(); let g = &j["ground"]; let faces: Vec<Vec<u32>> = serde_json::from_value(g["faces"].clone()).unwrap(); let mut bad = vec![];
    for (i, w) in l(&j["wrap"]).iter().enumerate() {
        let mut d = Document::new(); let mut m = Mesh::from_polygons("g", points(&g["verts"]), &[], &faces).unwrap(); m.set_attr("sharp_face", Domain::Face, AttrData::Bool(l(&g["smooth"]).iter().map(|s| s == false).collect())).unwrap(); let m = d.add_mesh(m); let t = d.add_object("ground", ObjectData::Mesh(m)); place(&mut d, t, &g["trs"]); let o = d.add_object("w", ObjectData::Empty); place(&mut d, o, &w["trs"]);
        let mut props = PropBag::new("constraints/SHRINKWRAP"); props.set("target", PropValue::Ref(DataRef::Object(t))).unwrap(); let mut influence = 1.0;
        for (k, v) in w["props"].as_object().unwrap() { if k == "influence" { influence = f(v); continue; } let v = match v { J::Bool(b) => PropValue::Bool(*b), J::String(s) => s.as_str().into(), v => v.as_f64().unwrap().into() }; props.set(k, v).unwrap(); }
        d.objects.get_mut(o).unwrap().constraints.push(Constraint { name: "C".into(), kind: "SHRINKWRAP".into(), mute: false, influence, props, targets: vec![] });
        let (m, b) = (world_matrix(&d, o, 1.0).unwrap_or_else(|e| panic!("{i}: {e}")), mat(&w["world"])); let e = if TIES.contains(&i) { (m.w_axis - b.w_axis).length() } else { off(&m, &b) }; if e > if PUSHED.contains(&i) { 0.15 } else { 1e-4 } { bad.push(format!("{i}: {e:.1e} {}", w["props"])); }
    }
    assert!(bad.is_empty(), "{} off\n{}", bad.len(), bad.join("\n"));
}
#[test]
fn shared_ik_chains_match_blender() {
    let mut bad = vec![];
    for (i, w) in l(&extra()["ik"]).iter().enumerate() {
        let bones = l(&w["bones"]).iter().map(|b| Bone { name: b["name"].as_str().unwrap().into(), parent: b["parent"].as_str().map(Into::into), use_connect: b["connect"] == true, head: v3(&b["head"]), tail: v3(&b["tail"]), roll: xen_anim::roll_from_matrix(&Mat3::from_mat4(mat(&b["rest"]))), use_deform: true, head_radius: 0.1, tail_radius: 0.1, envelope_distance: 0.25, inherit_scale: "FULL".into(), use_inherit_rotation: true, use_local_location: true, collections: vec![], props: PropBag::new("types/Bone"), custom: Default::default() }).collect();
        let mut d = Document::new(); let a = d.armatures.insert(Armature { name: "r".into(), bones, rest_position: false, props: PropBag::new("types/Armature"), anim: Default::default(), custom: Default::default() }); let o = d.add_object("r", ObjectData::Armature(a));
        for (k, s) in ["L", "R"].iter().enumerate() { let mut props = PropBag::new("constraints/IK"); props.set("target", PropValue::Ref(DataRef::Object(o))).unwrap(); props.set("subtarget", format!("t{s}").as_str()).unwrap(); props.set("weight", w["weight"][k].as_f64().unwrap()).unwrap(); props.set("chain_count", PropValue::Int(w["count"][k].as_i64().unwrap() as _)).unwrap(); let mut p = xen_anim::path::new_pose_bone(); p.constraints.push(Constraint { name: "IK".into(), kind: "IK".into(), mute: false, influence: 1.0, props, targets: vec![] }); d.objects.get_mut(o).unwrap().pose.insert(format!("b{s}"), p); }
        let p = xen_anim::solve_pose_at(&d, o, 1.0).unwrap(); let e = w["pose"].as_object().unwrap().iter().map(|(n, m)| off(p.get(n).unwrap(), &mat(m))).fold(0.0, f32::max); if e > 1e-4 { bad.push(format!("{i}: {e:.1e} count {} weight {}", w["count"], w["weight"])); }
    }
    assert!(bad.is_empty(), "{} off\n{}", bad.len(), bad.join("\n"));
}

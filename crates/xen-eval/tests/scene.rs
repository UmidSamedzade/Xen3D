//! Evaluation of small documents with known answers.
use std::sync::Arc;
use xen_core::*;
use xen_eval::*;

fn cube(d: &mut Document, name: &str, size: f32, at: Vec3) -> Id<Object> { let m = d.add_mesh(xen_mesh::prim::cube(size).unwrap()); let o = d.add_object(name, ObjectData::Mesh(m)); d.objects.get_mut(o).unwrap().trs.location = at; o }
fn push(d: &mut Document, o: Id<Object>, name: &str, kind: &str, set: &[(&str, PropValue)]) { let mut m = Modifier::new(name, kind).unwrap(); for (k, v) in set { m.props.set(k, v.clone()).unwrap(); } d.objects.get_mut(o).unwrap().modifiers.push(m); }
fn obj(o: Id<Object>) -> PropValue { PropValue::Ref(DataRef::Object(o)) }
fn volume(m: &Mesh) -> f32 { (0..m.faces_len()).map(|f| { let r = m.face(f); let p = |c: usize| m.positions[m.corner_vert[c] as usize]; (r.start + 1..r.end - 1).map(|c| p(r.start).dot(p(c).cross(p(c + 1))) / 6.0).sum::<f32>() }).sum() }
fn area(m: &Mesh) -> f32 { (0..m.faces_len()).map(|f| { let r = m.face(f); let p = |c: usize| m.positions[m.corner_vert[c] as usize]; (r.start + 1..r.end - 1).map(|c| (p(c) - p(r.start)).cross(p(c + 1) - p(r.start))).sum::<Vec3>().length() * 0.5 }).sum() }
fn opt() -> EvalOptions { EvalOptions { frame: 1.0, render: true } }

#[test]
fn boolean_operand_moves_with_its_parent_and_is_evaluated_first() {
    let mut d = Document::new(); let a = cube(&mut d, "a", 2.0, Vec3::ZERO); let b = cube(&mut d, "b", 1.0, Vec3::new(1.0, 0.0, 0.0)); let p = d.add_object("p", ObjectData::Empty); let c = cube(&mut d, "c", 0.5, Vec3::new(1.5, 0.0, 0.0));
    d.objects.get_mut(b).unwrap().parent = Some(p); push(&mut d, b, "Cut", "BOOLEAN", &[("object", obj(c))]); push(&mut d, a, "Cut", "BOOLEAN", &[("object", obj(b))]);
    // b's half inside a is 0.5 x 1 x 1; c only cuts b outside a.
    assert!((volume(&evaluate_object(&d, a, &opt()).unwrap().mesh) - 7.5).abs() < 1e-5);
    d.objects.get_mut(p).unwrap().trs.location.x = -0.5; d.objects.get_mut(c).unwrap().trs.location.x = 0.25;
    // Now b lies wholly inside, less c's quarter-cube.
    assert!((volume(&evaluate_object(&d, a, &opt()).unwrap().mesh) - (8.0 - (1.0 - 0.125))).abs() < 1e-5);
    push(&mut d, c, "Back", "BOOLEAN", &[("object", obj(a))]); let e = evaluate(&d, &opt()).unwrap_err().to_string(); assert!(e.contains("cycle") && e.contains("a -> b -> c") | e.contains("b -> c -> a") | e.contains("c -> a -> b"), "{e}");
    let (s, r) = evaluate_report(&d, &opt()).unwrap(); assert_eq!((s.instances.len(), r.cycles.len()), (3, 1));
}
#[test]
fn collection_operand_levels_and_apply() {
    let mut d = Document::new(); let a = cube(&mut d, "a", 2.0, Vec3::ZERO); let k = d.collections.insert(Collection { name: "cutters".into(), ..Default::default() });
    for x in [-1.0, 1.0] { let c = cube(&mut d, "c", 1.0, Vec3::new(x, 0.0, 0.0)); d.collections.get_mut(k).unwrap().objects.push(c); }
    push(&mut d, a, "Cut", "BOOLEAN", &[("operand_type", PropValue::Str("COLLECTION".into())), ("collection", PropValue::Ref(DataRef::Collection(k)))]);
    assert!((volume(&evaluate_object(&d, a, &opt()).unwrap().mesh) - 7.0).abs() < 1e-5);
    apply_modifier(&mut d, a, "Cut").unwrap(); let o = d.objects.get(a).unwrap(); assert!(o.modifiers.is_empty()); let ObjectData::Mesh(m) = o.data else { panic!() }; assert!((volume(d.mesh(m).unwrap()) - 7.0).abs() < 1e-5);
    let b = cube(&mut d, "b", 2.0, Vec3::ZERO); push(&mut d, b, "Sub", "SUBSURF", &[("levels", PropValue::Int(1)), ("render_levels", PropValue::Int(2))]);
    let faces = |render| evaluate_object(&d, b, &EvalOptions { frame: 1.0, render }).unwrap().mesh.faces_len(); assert_eq!((faces(false), faces(true)), (24, 96));
}
#[test]
fn unchanged_meshes_are_shared_and_edits_are_seen() {
    let mut d = Document::new(); let a = cube(&mut d, "a", 2.0, Vec3::ZERO); push(&mut d, a, "Sub", "SUBSURF", &[("levels", PropValue::Int(2))]); let o = EvalOptions { frame: 1.0, render: false };
    let x = evaluate(&d, &o).unwrap(); d.objects.get_mut(a).unwrap().trs.location.x = 3.0; let y = evaluate(&d, &o).unwrap();
    assert!(Arc::ptr_eq(&x.instances[0].mesh, &y.instances[0].mesh)); assert_eq!(y.instances[0].matrix.w_axis.x, 3.0);
    drop((x, y)); let ObjectData::Mesh(m) = d.objects.get(a).unwrap().data else { panic!() }; for p in &mut d.mesh_mut(m).unwrap().positions { *p *= 2.0; }
    let z = evaluate(&d, &o).unwrap(); assert!(z.instances[0].mesh.positions.iter().map(|p| p.x).fold(0.0, f32::max) > 1.3);
}
#[test]
fn what_is_missing_is_named() {
    let mut d = Document::new(); let a = cube(&mut d, "a", 2.0, Vec3::ZERO); push(&mut d, a, "Fluff", "OCEAN", &[("is_cached", PropValue::Bool(true))]); let e = evaluate(&d, &opt()).unwrap_err().to_string(); assert!(e.contains("'a'") && e.contains("'Fluff'"), "{e}");
    let (s, r) = evaluate_report(&d, &opt()).unwrap(); assert_eq!((s.instances.len(), r.problems.len()), (1, 1)); assert_eq!(s.instances[0].mesh.faces_len(), 6);
}

#[test]
fn curves_see_their_taper_object() {
    let mut d = Document::new(); let line = |d: &mut Document, n: &str, p: [Vec3; 2]| { let points = p.map(|co| SplinePoint { co, handle_left: co, handle_right: co, handle_left_type: "VECTOR".into(), handle_right_type: "VECTOR".into(), w: 1.0, radius: 1.0, tilt: 0.0, flags: 0 }).to_vec(); let c = d.curves.insert(Curve { name: n.into(), kind: "CURVE".into(), splines: vec![Spline { kind: "POLY".into(), points, cyclic: false, order: 4, use_endpoint: false, use_bezier: false, resolution: 12, smooth: true, material_index: 0, across: None }], materials: vec![], bevel_object: None, props: PropBag::new("types/Curve"), anim: Default::default(), custom: Default::default() }); (c, d.add_object(n, ObjectData::Curve(c))) };
    let (c, tube) = line(&mut d, "tube", [Vec3::ZERO, Vec3::Z * 2.0]); let (t, taper) = line(&mut d, "taper", [Vec3::Y, Vec3::new(1.0, 0.5, 0.0)]); let p = &mut d.curves.get_mut(c).unwrap().props; p.set("bevel_depth", 0.2).unwrap(); p.set("dimensions", "3D").unwrap(); p.set("taper_object", PropValue::Ref(DataRef::Object(taper))).unwrap();
    let wide = |d: &Document| { let m = evaluate_object(d, tube, &EvalOptions::of(d)).unwrap().mesh; [0.0, 2.0].map(|z| m.positions.iter().filter(|p| (p.z - z).abs() < 1e-4).map(|p| p.truncate().length()).fold(0.0, f32::max)) };
    let w = wide(&d); assert!((w[0] - 0.2).abs() < 1e-5 && (w[1] - 0.1).abs() < 1e-5, "{w:?}");
    d.curves.get_mut(t).unwrap().splines[0].points[1].co.y = 2.0; let w = wide(&d); assert!((w[1] - 0.4).abs() < 1e-5, "{w:?}"); // the kept mesh is not used again
}

/// Blender 5.2.1's own places and values (fixtures/make_offset.py).
#[test]
fn collection_offsets_and_driver_ends_match_blender() {
    let j: serde_json::Value = serde_json::from_str(include_str!("fixtures/offset.json")).unwrap(); let nums = |v: &serde_json::Value| -> Vec<f32> { serde_json::from_value(v.clone()).unwrap() };
    let mut d = Document::new(); let tri = Mesh::from_polygons("m", vec![Vec3::ZERO, Vec3::X, Vec3::Y], &[], [[0u32, 1, 2]]).unwrap(); let tri = d.add_mesh(tri); let t = d.add_object("t", ObjectData::Mesh(tri)); let inner = d.add_object("inner", ObjectData::Empty); let (one, two) = (d.add_object("one", ObjectData::Empty), d.add_object("two", ObjectData::Empty));
    let root = d.scene.root; d.collections.get_mut(root).unwrap().objects.retain(|o| *o != t && *o != inner); let mut coll = |n: &str, o, at| d.collections.insert(Collection { name: n.into(), objects: vec![o], instance_offset: at, ..Default::default() }); let (a, b) = (coll("a", t, Vec3::new(1.0, 2.0, -0.5)), coll("b", inner, Vec3::new(-0.3, 0.4, 2.0)));
    let mut put = |o, at: [f32; 3], e: [f32; 3], s: [f32; 3], c: Option<Id<Collection>>| { let o = d.objects.get_mut(o).unwrap(); o.trs = Trs { location: at.into(), euler: e.into(), scale: s.into(), ..Default::default() }; if let Some(c) = c { o.props.set("instance_type", "COLLECTION").unwrap(); o.props.set("instance_collection", PropValue::Ref(DataRef::Collection(c))).unwrap(); } };
    put(t, [0.7, 0.1, 0.2], [0.3, 0.2, 0.1], [1.0; 3], None); put(inner, [0.5, -1.0, 1.0], [0.2, 0.5, 0.9], [1.0, 2.0, 0.5], Some(a)); put(one, [3.0, 0.0, 0.0], [0.0, 0.4, 0.0], [2.0, 1.0, 1.0], Some(a)); put(two, [0.0, 5.0, 0.0], [1.0, 0.0, 0.3], [1.0; 3], Some(b));
    let s = evaluate(&d, &opt()).unwrap(); let want = j["at"].as_array().unwrap(); assert_eq!((s.instances.len(), want.len()), (2, 2));
    for w in want { let w = Mat4::from_cols_slice(&nums(&w[1])).transpose(); let near = s.instances.iter().map(|i| i.matrix.to_cols_array().iter().zip(w.to_cols_array()).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max)).fold(f32::INFINITY, f32::min); assert!(near < 2e-6, "{near}"); }
    for c in j["drivers"].as_array().unwrap() {
        let keys = c[1].as_array().unwrap().iter().map(|k| { let k = nums(k); Keyframe { frame: k[0], value: k[1], handle_left: [k[2], k[3]], handle_right: [k[4], k[5]], interpolation: "LINEAR".into(), ..Default::default() } }).collect();
        d.objects.get_mut(two).unwrap().anim.drivers = vec![Driver { data_path: "location".into(), array_index: 0, kind: "SCRIPTED".into(), expression: "frame".into(), keys, extrapolation: c[0].as_str().unwrap().into(), ..Default::default() }];
        for v in c[2].as_array().unwrap() { let v = nums(v); let x = world_matrix(&d, two, v[0]).unwrap().w_axis.x; assert!((x - v[1]).abs() < 1e-5, "{} at {}: {x}, Blender {}", c[0], v[0], v[1]); }
    }
}
/// `n` round cutters through a plate, one modifier each.
fn plate(n: usize, op: &str, around: u32) -> (Document, Id<Object>) {
    let mut d = Document::new(); let a = cube(&mut d, "plate", 2.0, Vec3::ZERO); let side = (n as f32).sqrt().ceil() as usize;
    for i in 0..n { let step = 2.0 / side as f32; let c = d.add_mesh(xen_mesh::prim::cylinder(around, step * 0.3, 3.0, xen_mesh::prim::Cap::Ngon).unwrap()); let c = d.add_object(&format!("cut{i}"), ObjectData::Mesh(c)); d.objects.get_mut(c).unwrap().trs.location = Vec3::new(-1.0 + step * ((i % side) as f32 + 0.5), -1.0 + step * ((i / side) as f32 + 0.5), 0.1); push(&mut d, a, &format!("B{i}"), "BOOLEAN", &[("object", obj(c)), ("operation", op.into())]); }
    (d, a)
}
#[test]
fn cutters_in_a_row_give_what_one_after_another_gives() {
    for op in ["DIFFERENCE", "UNION"] {
        let (mut d, a) = plate(5, op, 12); // the last cutter is there twice, and one more overlaps the first
        let twice = d.objects.get(a).unwrap().modifiers[4].clone(); d.objects.get_mut(a).unwrap().modifiers.push(twice); let over = cube(&mut d, "over", 0.5, Vec3::new(-0.6, -0.7, 0.9)); push(&mut d, a, "Over", "BOOLEAN", &[("object", obj(over)), ("operation", op.into())]);
        let (whole, r) = evaluate_object_noted(&d, a, &opt()).unwrap(); assert_eq!(r, Report::default());
        d.objects.get_mut(a).unwrap().modifiers.iter_mut().enumerate().for_each(|(i, m)| m.name = format!("M{i}")); for i in 0..7 { apply_modifier(&mut d, a, &format!("M{i}")).unwrap(); } let steps = evaluate_object(&d, a, &opt()).unwrap().mesh;
        let m = &whole.mesh; assert!((volume(m) - volume(&steps)).abs() < 1e-5, "{op} {} {}", volume(m), volume(&steps)); assert!((area(m) - area(&steps)).abs() < 1e-5, "{op}"); assert!(m.verts_len() <= steps.verts_len() && m.faces_len() <= steps.faces_len());
        // The same surface. Stepwise cutting only leaves more behind: edges across flat faces, and points part-way along straight edges.
        for p in &m.positions { assert!(steps.positions.iter().any(|q| p.distance(*q) < 1e-5), "{op} {p}"); }
        for p in &steps.positions { assert!(m.edges.iter().any(|e| { let [a, b] = e.map(|v| m.positions[v as usize]); let t = ((*p - a).dot(b - a) / a.distance_squared(b)).clamp(0.0, 1.0); a.lerp(b, t).distance(*p) < 1e-5 }), "{op} {p}"); }
    }
    // An open cutter has no plain inside: taken one after another, as the modifiers stand.
    let (mut d, a) = plate(3, "DIFFERENCE", 12); let g = d.add_mesh(xen_mesh::prim::grid(1, 1, 4.0).unwrap()); let g = d.add_object("sheet", ObjectData::Mesh(g)); push(&mut d, a, "Sheet", "BOOLEAN", &[("object", obj(g)), ("operation", "DIFFERENCE".into())]);
    let whole = evaluate_object(&d, a, &opt()).unwrap().mesh; for i in 0..3 { apply_modifier(&mut d, a, &format!("B{i}")).unwrap(); } let steps = evaluate_object(&d, a, &opt()).unwrap().mesh; assert_eq!((whole.verts_len(), whole.faces_len()), (steps.verts_len(), steps.faces_len())); assert!((volume(&whole) - volume(&steps)).abs() < 1e-5);
    // What goes wrong is said of the modifier it goes wrong in.
    let (mut d, a) = plate(3, "DIFFERENCE", 12); let last = d.object_named("cut2").unwrap(); push(&mut d, last, "Back", "BOOLEAN", &[("object", obj(a))]); let e = evaluate(&d, &opt()).unwrap_err().to_string(); assert!(e.contains("cycle") && e.contains("cut2"), "{e}");
    let (_, r) = evaluate_report(&d, &opt()).unwrap(); assert!(r.problems.iter().any(|p| p.contains("'B2'") || p.contains("'Back'")), "{r:?}");
}
#[test]
fn a_bevel_that_its_clamp_shrank_is_reported_every_time() {
    let (mut d, a) = plate(5, "DIFFERENCE", 48); let ObjectData::Mesh(m) = d.objects.get(a).unwrap().data else { panic!() }; for p in &mut d.mesh_mut(m).unwrap().positions { p.z *= 0.02; } /* 0.04 thick: no room for two bevels */ push(&mut d, a, "Edge", "BEVEL", &[("width", PropValue::Float(0.03)), ("use_clamp_overlap", PropValue::Bool(true)), ("segments", PropValue::Int(2)), ("limit_method", "ANGLE".into())]); let small = d.objects.get(a).unwrap().trs;
    let told = |r: &Report| r.problems.iter().filter(|p| p.starts_with("object 'plate', modifier 'Edge': ")).count();
    for round in 0..3 {
        if round == 2 { d.objects.get_mut(a).unwrap().trs.location.x += 1.0; } // everything looked up again, the meshes still kept
        let (_, r) = evaluate_noted(&d, &opt()).unwrap(); assert_eq!((told(&r), r.problems.len()), (1, 1), "round {round}: {r:?}"); assert_eq!(told(&evaluate_report(&d, &opt()).unwrap().1), 1); assert_eq!(told(&evaluate_object_noted(&d, a, &opt()).unwrap().1), 1);
    } d.objects.get_mut(a).unwrap().trs = small;
    for i in 0..5 { assert_eq!(apply_modifier_noted(&mut d, a, &format!("B{i}")).unwrap(), Report::default()); } assert_eq!(told(&apply_modifier_noted(&mut d, a, "Edge").unwrap()), 1); assert_eq!(evaluate_noted(&d, &opt()).unwrap().1, Report::default());
}
/// Nothing may be answered from an older state: each kind of change shows, also in copies that went different ways.
#[test]
fn every_change_is_seen() {
    let mut d = Document::new(); let a = cube(&mut d, "a", 1.0, Vec3::ZERO); let l = d.new_light("l", "POINT").unwrap(); d.add_object("lamp", ObjectData::Light(l)); let o = opt(); let x = |d: &Document| evaluate(d, &o).unwrap().instances[0].matrix.w_axis.x;
    assert_eq!(x(&d), 0.0); let mut e = d.clone(); d.objects.get_mut(a).unwrap().trs.location.x = 1.0; e.objects.get_mut(a).unwrap().trs.location.x = 2.0; assert_eq!((x(&d), x(&e), x(&d)), (1.0, 2.0, 1.0));
    let r = evaluate(&d, &o).unwrap(); let again = evaluate(&d, &o).unwrap(); assert!(Arc::ptr_eq(&r.doc, &again.doc)); // unchanged: the same evaluated document
    d.scene.settings.entry("RenderSettings".into()).or_insert_with(|| PropBag::new("types/RenderSettings")).set("resolution_x", 77).unwrap(); assert_eq!(evaluate(&d, &o).unwrap().doc.scene.get("RenderSettings").i32("resolution_x"), 77);
    let mat = d.new_material("m"); assert!(evaluate(&d, &o).unwrap().doc.materials.contains(mat)); d.materials.remove(mat); assert!(!evaluate(&d, &o).unwrap().doc.materials.contains(mat));
    d.objects.get_mut(a).unwrap().anim.drivers.push(Driver { data_path: "location".into(), array_index: 0, kind: "SCRIPTED".into(), expression: "frame".into(), ..Default::default() }); let at = |f| evaluate(&d, &EvalOptions { frame: f, render: true }).unwrap().instances[0].matrix.w_axis.x; assert_eq!((at(3.0), at(4.0), at(3.0)), (3.0, 4.0, 3.0));
    let mut k = d.clone(); k.objects.remove(a); assert_eq!(evaluate(&k, &o).unwrap().instances.len(), 0); assert_eq!(evaluate(&d, &o).unwrap().instances.len(), 1);
}
#[test]
fn animated_shape_values_are_in_the_scene() {
    let mut d = Document::new(); let mut m = xen_mesh::prim::cube(1.0).unwrap(); let key = |n: &str, z: f32, m: &Mesh| ShapeKey { name: n.into(), positions: m.positions.iter().map(|p| *p + Vec3::Z * z).collect(), ..Default::default() };
    m.shape_keys = Some(ShapeKeys { relative: true, keys: vec![key("Basis", 0.0, &m), key("Up", 2.0, &m)], ..Default::default() }); m.shape_keys.as_mut().unwrap().anim.drivers.push(Driver { data_path: "key_blocks[\"Up\"].value".into(), array_index: 0, kind: "SCRIPTED".into(), expression: "frame / 4".into(), ..Default::default() });
    let i = d.add_mesh(m); d.add_object("o", ObjectData::Mesh(i)); let s = evaluate(&d, &EvalOptions { frame: 2.0, render: true }).unwrap(); assert_eq!(s.doc.shape_values(i).unwrap().values, [0.0, 0.5]); assert_eq!(d.shape_values(i).unwrap().values, [0.0, 0.0]);
    assert!((s.instances[0].mesh.positions.iter().map(|p| p.z).fold(f32::MIN, f32::max) - 1.5).abs() < 1e-6);
}

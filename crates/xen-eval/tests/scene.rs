//! Evaluation of small documents with known answers.
use std::sync::Arc;
use xen_core::*;
use xen_eval::*;

fn cube(d: &mut Document, name: &str, size: f32, at: Vec3) -> Id<Object> { let m = d.add_mesh(xen_mesh::prim::cube(size).unwrap()); let o = d.add_object(name, ObjectData::Mesh(m)); d.objects.get_mut(o).unwrap().trs.location = at; o }
fn push(d: &mut Document, o: Id<Object>, name: &str, kind: &str, set: &[(&str, PropValue)]) { let mut m = Modifier::new(name, kind).unwrap(); for (k, v) in set { m.props.set(k, v.clone()).unwrap(); } d.objects.get_mut(o).unwrap().modifiers.push(m); }
fn obj(o: Id<Object>) -> PropValue { PropValue::Ref(DataRef::Object(o)) }
fn volume(m: &Mesh) -> f32 { (0..m.faces_len()).map(|f| { let r = m.face(f); let p = |c: usize| m.positions[m.corner_vert[c] as usize]; (r.start + 1..r.end - 1).map(|c| p(r.start).dot(p(c).cross(p(c + 1))) / 6.0).sum::<f32>() }).sum() }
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
    let mut d = Document::new(); let a = cube(&mut d, "a", 2.0, Vec3::ZERO); push(&mut d, a, "Fluff", "CLOTH", &[]); let e = evaluate(&d, &opt()).unwrap_err().to_string(); assert!(e.contains("'a'") && e.contains("'Fluff'"), "{e}");
    let (s, r) = evaluate_report(&d, &opt()).unwrap(); assert_eq!((s.instances.len(), r.problems.len()), (1, 1)); assert_eq!(s.instances[0].mesh.faces_len(), 6);
}

#[test]
fn curves_see_their_taper_object() {
    let mut d = Document::new(); let line = |d: &mut Document, n: &str, p: [Vec3; 2]| { let points = p.map(|co| SplinePoint { co, handle_left: co, handle_right: co, handle_left_type: "VECTOR".into(), handle_right_type: "VECTOR".into(), w: 1.0, radius: 1.0, tilt: 0.0 }).to_vec(); let c = d.curves.insert(Curve { name: n.into(), kind: "CURVE".into(), splines: vec![Spline { kind: "POLY".into(), points, cyclic: false, order: 4, use_endpoint: false, use_bezier: false, resolution: 12, smooth: true, material_index: 0 }], materials: vec![], bevel_object: None, props: PropBag::new("types/Curve"), anim: Default::default(), custom: Default::default() }); (c, d.add_object(n, ObjectData::Curve(c))) };
    let (c, tube) = line(&mut d, "tube", [Vec3::ZERO, Vec3::Z * 2.0]); let (t, taper) = line(&mut d, "taper", [Vec3::Y, Vec3::new(1.0, 0.5, 0.0)]); let p = &mut d.curves.get_mut(c).unwrap().props; p.set("bevel_depth", 0.2).unwrap(); p.set("dimensions", "3D").unwrap(); p.set("taper_object", PropValue::Ref(DataRef::Object(taper))).unwrap();
    let wide = |d: &Document| { let m = evaluate_object(d, tube, &EvalOptions::of(d)).unwrap().mesh; [0.0, 2.0].map(|z| m.positions.iter().filter(|p| (p.z - z).abs() < 1e-4).map(|p| p.truncate().length()).fold(0.0, f32::max)) };
    let w = wide(&d); assert!((w[0] - 0.2).abs() < 1e-5 && (w[1] - 0.1).abs() < 1e-5, "{w:?}");
    d.curves.get_mut(t).unwrap().splines[0].points[1].co.y = 2.0; let w = wide(&d); assert!((w[1] - 0.4).abs() < 1e-5, "{w:?}"); // the kept mesh is not used again
}

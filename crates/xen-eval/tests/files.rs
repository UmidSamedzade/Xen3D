//! What goes into a file: what the scene shows.
use xen_core::*;
use xen_eval::*;

fn cube(d: &mut Document, name: &str, x: f32) -> Id<Object> { let m = d.add_mesh(xen_mesh::prim::cube(1.0).unwrap()); let o = d.add_object(name, ObjectData::Mesh(m)); d.objects.get_mut(o).unwrap().trs.location.x = x; o }
fn wanted(kind: &str, seen: bool) -> Wanted<'_> { Wanted { frame: 1.0, render: true, kind, seen, objects: None, apply: true, skins: true, others: true } }
fn names(o: &Outgoing) -> Vec<String> { let mut n: Vec<String> = o.objects.iter().map(|i| o.doc.objects.get(*i).unwrap().name.clone()).collect(); n.sort(); n }

#[test]
fn hidden_objects_stay_out_and_modifiers_are_applied() {
    let mut d = Document::new(); let (a, b) = (cube(&mut d, "a", 0.0), cube(&mut d, "b", 3.0)); d.objects.get_mut(b).unwrap().props.set("hide_render", true).unwrap(); let mut m = Modifier::new("s", "SUBSURF").unwrap(); m.props.set("levels", 1).unwrap(); m.props.set("render_levels", 1).unwrap(); d.objects.get_mut(a).unwrap().modifiers.push(m);
    let o = outgoing(&d, &wanted("gltf", true)).unwrap(); assert_eq!(names(&o), ["a"]); assert_eq!(o.eval.instances.iter().find(|i| i.object == a).unwrap().mesh.faces_len(), 24);
    assert_eq!(names(&outgoing(&d, &wanted("gltf", false)).unwrap()), ["a", "b"]);
    // Named, a hidden object goes along.
    let list = [b]; assert_eq!(names(&outgoing(&d, &Wanted { objects: Some(&list), ..wanted("gltf", true) }).unwrap()), ["b"]);
}
#[test]
fn collection_instances_become_objects() {
    let mut d = Document::new(); let t = cube(&mut d, "part", 1.0); let root = d.scene.root; d.collections.get_mut(root).unwrap().objects.retain(|o| *o != t); let c = d.collections.insert(Collection { name: "kit".into(), objects: vec![t], ..Default::default() }); let e = d.add_object("spot", ObjectData::Empty);
    let o = d.objects.get_mut(e).unwrap(); o.trs.location.x = 5.0; o.props.set("instance_type", "COLLECTION").unwrap(); o.props.set("instance_collection", PropValue::Ref(DataRef::Collection(c))).unwrap();
    let o = outgoing(&d, &wanted("gltf", true)).unwrap(); let made: Vec<_> = o.objects.iter().filter(|i| matches!(o.doc.objects.get(**i).unwrap().data, ObjectData::Mesh(_))).collect(); assert_eq!(made.len(), 1);
    let at = xen_anim::Evaluator::new(&o.doc, 1.0).world(*made[0]).unwrap().as_mat4().w_axis.x; assert!((at - 6.0).abs() < 1e-5, "{at}");
}

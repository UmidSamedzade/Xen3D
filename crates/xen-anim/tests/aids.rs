//! Helpers for agents, checked by what they promise.
use xen_anim::*;
use xen_core::*;

fn bone(name: &str, parent: Option<&str>, head: Vec3, tail: Vec3, roll: f32) -> Bone { Bone { name: name.into(), parent: parent.map(Into::into), use_connect: parent.is_some(), head, tail, roll, use_deform: true, head_radius: 0.1, tail_radius: 0.05, envelope_distance: 0.25, inherit_scale: "FULL".into(), use_inherit_rotation: true, use_local_location: true, collections: vec![], props: PropBag::new("types/Bone"), custom: Default::default() } }
fn rig(d: &mut Document, bones: Vec<Bone>) -> Id<Object> { let a = d.armatures.insert(Armature { name: "a".into(), bones, rest_position: false, props: PropBag::new("types/Armature"), anim: Default::default(), custom: Default::default() }); d.add_object("rig", ObjectData::Armature(a)) }
fn constraint(kind: &str, set: Vec<(&str, PropValue)>) -> Constraint { let mut props = PropBag::new(format!("constraints/{kind}")); for (k, v) in set { props.set(k, v).unwrap(); } Constraint { name: "C".into(), kind: kind.into(), mute: false, influence: 1.0, props, targets: vec![] } }
fn on_bone(d: &mut Document, o: Id<Object>, b: &str, c: Constraint) { let mut p = path::new_pose_bone(); p.constraints.push(c); d.objects.get_mut(o).unwrap().pose.insert(b.into(), p); }

#[test]
fn pole_angle_keeps_the_rest_pose() {
    for (k, roll) in [0.0f32, 0.7, -1.9, 3.0].into_iter().enumerate() {
        let mut d = Document::new(); let tip = Vec3::new(0.1, 0.0, 0.0);
        let o = rig(&mut d, vec![bone("thigh", None, Vec3::new(0.1, 0.0, 1.0), Vec3::new(0.12, -0.06, 0.5), roll), bone("shin", Some("thigh"), Vec3::new(0.12, -0.06, 0.5), tip, roll * 0.5), bone("hand", None, tip, tip + Vec3::Y * 0.1, 0.0), bone("pole", None, Vec3::new(0.3 - 0.2 * k as f32, -1.0, 0.5), Vec3::new(0.0, -1.2, 0.5), 0.0)]);
        let me = PropValue::Ref(DataRef::Object(o)); on_bone(&mut d, o, "shin", constraint("IK", vec![("target", me.clone()), ("subtarget", "hand".into()), ("pole_target", me), ("pole_subtarget", "pole".into()), ("chain_count", PropValue::Int(2))]));
        let r = solve_pole_angle(&d, o, "shin", "C").unwrap(); assert!(r.drift < 2e-5, "{r:?}");
        // Said and done: with that angle the solved pose is the rest pose.
        d.objects.get_mut(o).unwrap().pose.get_mut("shin").unwrap().constraints[0].props.set("pole_angle", r.angle as f64).unwrap();
        let p = solve_pose_at(&d, o, 1.0).unwrap(); for b in ["thigh", "shin"] { let (a, w) = (p.get(b).unwrap(), bone_rest_matrix(d.armatures.iter().next().unwrap().1.bone(b).unwrap())); assert!(a.abs_diff_eq(w, 1e-3), "{b} {a:?} {w:?}"); }
    }
    let mut d = Document::new(); let o = rig(&mut d, vec![bone("a", None, Vec3::ZERO, Vec3::Z, 0.0), bone("b", Some("a"), Vec3::Z, Vec3::Z * 2.0, 0.0), bone("t", None, Vec3::Z * 2.0, Vec3::Z * 3.0, 0.0), bone("p", None, Vec3::Y, Vec3::Y * 2.0, 0.0)]); let me = PropValue::Ref(DataRef::Object(o));
    on_bone(&mut d, o, "b", constraint("IK", vec![("target", me.clone()), ("subtarget", "t".into()), ("pole_target", me), ("pole_subtarget", "p".into())])); assert!(solve_pole_angle(&d, o, "b", "C").unwrap_err().to_string().contains("straight"));
}
#[test]
fn pending_settings_are_kept_once() {
    let mut d = Document::new(); let t = d.add_object("t", ObjectData::Empty); d.objects.get_mut(t).unwrap().trs.location = Vec3::new(0.0, 3.0, 0.0); let to = PropValue::Ref(DataRef::Object(t));
    let a = d.add_object("a", ObjectData::Empty); d.objects.get_mut(a).unwrap().constraints.push(constraint("STRETCH_TO", vec![("target", to.clone())]));
    let b = d.add_object("b", ObjectData::Empty); { let b = d.objects.get_mut(b).unwrap(); b.trs.location.x = 4.0; b.constraints.push(constraint("LIMIT_DISTANCE", vec![("target", to.clone())])); }
    let c = d.add_object("c", ObjectData::Empty); { let c = d.objects.get_mut(c).unwrap(); c.trs.location.x = 1.0; c.constraints.push(constraint("CHILD_OF", vec![("target", to), ("set_inverse_pending", PropValue::Bool(true))])); }
    assert_eq!(resolve_pending(&mut d).unwrap(), 3); assert_eq!(resolve_pending(&mut d).unwrap(), 0);
    d.objects.get_mut(t).unwrap().trs.location.y = 6.0; let mut e = Evaluator::new(&d, 1.0);
    assert!((e.world(a).unwrap().y_axis.truncate().length() - 2.0).abs() < 1e-6); // twice as long as when it was settled
    assert!((e.world(b).unwrap().w_axis.truncate().distance(DVec3::new(0.0, 6.0, 0.0)) - 5.0).abs() < 1e-5);
    assert!(e.world(c).unwrap().w_axis.truncate().distance(DVec3::new(1.0, 3.0, 0.0)) < 1e-6);
}
#[test]
fn linear_extrapolation_follows_the_end_handles() {
    // Blender 5.2.1: values at frames 30 and -4, handles automatic.
    for (kind, linear, want) in [("BEZIER", true, [-13.8, -3.75]), ("SINE", true, [-13.8, -3.75]), ("LINEAR", true, [-10.2, -2.5]), ("CONSTANT", true, [-3.0, 0.0]), ("BEZIER", false, [-3.0, 0.0])] {
        let key = |frame: f32, value: f32| Keyframe { frame, value, handle_left: [frame - 1.0, value], handle_right: [frame + 1.0, value], interpolation: kind.into(), easing: "AUTO".into(), handle_left_type: "AUTO_CLAMPED".into(), handle_right_type: "AUTO_CLAMPED".into(), ..Default::default() };
        let mut c = FCurve { data_path: "location".into(), array_index: 0, group: String::new(), slot: String::new(), extrapolation: if linear { "LINEAR" } else { "CONSTANT" }.into(), mute: false, cycles: false, keys: vec![key(1.0, 0.0), key(11.0, 5.0), key(21.0, -3.0)], ..Default::default() };
        recalc_handles(&mut c); for (f, w) in [30.0, -4.0].into_iter().zip(want) { let v = eval_fcurve(&c, f); assert!((v - w).abs() < 1e-4, "{kind} at {f}: {v} for {w}"); }
    }
}
fn key(frame: f32, value: f32) -> Keyframe { Keyframe { frame, value, handle_left: [frame - 1.0, value], handle_right: [frame + 1.0, value], interpolation: "BEZIER".into(), easing: "AUTO".into(), handle_left_type: "AUTO_CLAMPED".into(), handle_right_type: "AUTO_CLAMPED".into(), ..Default::default() } }
/// Eight rigs with an action, of which four follow the one before: solved side by side they stand where they do one at a time.
fn crowd() -> (Document, Vec<Id<Object>>) {
    let mut d = Document::new(); let mut ids = vec![];
    let act = d.actions.insert(Action { name: "act".into(), curves: vec![FCurve { data_path: "pose.bones[\"b\"].location".into(), array_index: 0, keys: vec![key(1.0, 0.0), key(11.0, 5.0)], extrapolation: "CONSTANT".into(), ..Default::default() }], ..Default::default() });
    for i in 0..8 {
        let o = rig(&mut d, vec![bone("a", None, Vec3::ZERO, Vec3::Z, 0.3), bone("b", None, Vec3::Z, Vec3::Z * 2.0, 0.1)]); let x = d.objects.get_mut(o).unwrap(); x.trs.location.y = i as f32; x.anim.action = Some(act);
        if i % 2 == 1 { on_bone(&mut d, o, "a", constraint("COPY_LOCATION", vec![("target", PropValue::Ref(DataRef::Object(ids[i - 1]))), ("subtarget", "b".into())])); }
        ids.push(o);
    }
    (d, ids)
}
#[test]
fn side_by_side_is_the_same_as_in_turn() {
    let (d, ids) = crowd(); let all = Evaluator::new(&d, 7.0).solve_all().unwrap(); let mut moved = 0;
    for o in ids { let mut e = Evaluator::new(&d, 7.0); let p = e.pose(o).unwrap(); assert_eq!(p.bones, all[&o].bones); moved += (p.get("b").unwrap().w_axis.truncate() != Vec3::Z) as usize; }
    assert_eq!(moved, 8);
}
#[test]
fn held_datablocks_keep_their_values() {
    let (mut d, ids) = crowd(); let at = |d: &Document, f: f32, fresh: bool| Evaluator::new(d, f).fresh(fresh).pose(ids[0]).unwrap().get("b").unwrap().w_axis; let there = at(&d, 7.0, false);
    d.held = Held { frame: 7.0, owners: [DataRef::Object(ids[0])].into() };
    assert_eq!(at(&d, 7.0, false).truncate(), Vec3::Z); assert_eq!(at(&d, 7.0, true), there); assert_ne!(at(&d, 8.0, false).truncate(), Vec3::Z);
}

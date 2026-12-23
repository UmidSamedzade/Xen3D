//! Times 100 rigs of 100 bones with constraints and an action: cargo run --release -p xen-anim --example rig_speed. Best of many frames, in milliseconds.
use std::time::Instant;
use xen_core::*;

fn main() {
    let mut d = Document::new(); let (rigs, chains, long) = (100, 10, 10); let mut bones = vec![];
    for c in 0..chains { for i in 0..long { let at = |i: usize| Vec3::new(c as f32, 0.02 * (i % 2) as f32, i as f32 * 0.5); bones.push(Bone { use_connect: i > 0, name: format!("b{c}_{i}"), parent: (i > 0).then(|| format!("b{c}_{}", i - 1)), head: at(i), tail: at(i + 1), roll: 0.0, use_deform: true, head_radius: 0.1, tail_radius: 0.05, envelope_distance: 0.25, inherit_scale: "FULL".into(), use_inherit_rotation: true, use_local_location: true, collections: vec![], props: PropBag::new("types/Bone"), custom: Default::default() }); } }
    let arm = d.armatures.insert(Armature { name: "a".into(), bones, rest_position: false, props: PropBag::new("types/Armature"), anim: Default::default(), custom: Default::default() });
    let mut act = Action { name: "act".into(), curves: vec![], frame_range: None, custom: Default::default() };
    for c in 0..chains { for i in 0..long { for k in 0..4 {
        let keys = [1.0f32, 20.0, 40.0].map(|f| { let v = if k == 0 { 1.0 } else { ((c * 31 + i * 7 + k * 3) as f32 + f).sin() * 0.3 }; Keyframe { frame: f, value: v, handle_left: [f - 1.0, v], handle_right: [f + 1.0, v], interpolation: "BEZIER".into(), easing: "AUTO".into(), handle_left_type: "AUTO_CLAMPED".into(), handle_right_type: "AUTO_CLAMPED".into(), ..Default::default() } });
        let mut f = FCurve { data_path: format!("pose.bones[\"b{c}_{i}\"].rotation_quaternion"), array_index: k as u32, keys: keys.to_vec(), extrapolation: "CONSTANT".into(), ..Default::default() }; xen_anim::recalc_handles(&mut f); act.curves.push(f);
    } } }
    let act = d.actions.insert(act);
    for r in 0..rigs {
        let o = d.add_object(&format!("r{r}"), ObjectData::Armature(arm)); let ob = d.objects.get_mut(o).unwrap(); ob.trs.location.x = r as f32; ob.anim.action = Some(act);
        for c in 0..chains { for i in 0..long {
            let mut b = xen_anim::path::new_pose_bone(); let mut add = |kind: &str, sub: String, influence: f32, more: &[(&str, PropValue)]| { let mut p = PropBag::new(format!("constraints/{kind}")); if !sub.is_empty() { p.set("target", PropValue::Ref(DataRef::Object(o))).unwrap(); p.set("subtarget", PropValue::Str(sub)).unwrap(); } for (k, v) in more { p.set(k, v.clone()).unwrap(); } let n = b.constraints.len(); b.constraints.push(Constraint { name: format!("{kind}{n}"), kind: kind.into(), mute: false, influence, props: p, targets: vec![] }); };
            let local = ("owner_space", PropValue::Str("LOCAL".into()));
            let only = std::env::args().nth(1).unwrap_or_else(|| "CLD".into()); let want = |k: &str| only.contains(k);
            if c > 0 && want("C") { add("COPY_ROTATION", format!("b{}_{i}", c - 1), 0.5, &[local.clone(), ("target_space", PropValue::Str("LOCAL".into()))]); }
            if i % 3 == 0 && want("L") { add("LIMIT_ROTATION", String::new(), 1.0, &[local, ("use_limit_x", PropValue::Bool(true)), ("min_x", PropValue::Float(-0.5)), ("max_x", PropValue::Float(0.5))]); }
            if i % 4 == 1 && want("D") { add("DAMPED_TRACK", format!("b{}_0", if c > 0 { c - 1 } else { 0 }), 0.1, &[]); }
            ob.pose.insert(format!("b{c}_{i}"), b);
        } }
    }
    let run = |name: &str, n: usize, mut f: Box<dyn FnMut(f32) + '_>| { f(1.0); let t = (0..n * 3).map(|i| { let t = Instant::now(); f(2.0 + i as f32); t.elapsed().as_secs_f64() * 1e3 }).fold(f64::INFINITY, f64::min); println!("{name:<40}{t:>9.2} ms"); };
    run("actions only", 10, Box::new(|f| { let mut e = xen_anim::Evaluator::new(&d, f); e.settle_all().unwrap(); }));
    run("actions and poses", 10, Box::new(|f| { let mut e = xen_anim::Evaluator::new(&d, f); e.settle_all().unwrap(); for i in d.objects.ids() { e.world(i).unwrap(); e.pose(i).unwrap(); } }));
    run("and the document with them", 10, Box::new(|f| { let mut e = xen_anim::Evaluator::new(&d, f); e.settle_all().unwrap(); for i in d.objects.ids() { e.world(i).unwrap(); e.pose(i).unwrap(); } std::hint::black_box(e.into_document()); }));
    run("all of it, side by side", 20, Box::new(|f| { let mut e = xen_anim::Evaluator::new(&d, f); std::hint::black_box(e.solve_all().unwrap()); std::hint::black_box(e.into_document()); }));
    run("copying the document", 10, Box::new(|_| { std::hint::black_box(d.clone()); }));
}

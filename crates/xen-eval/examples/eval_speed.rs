//! Times evaluation: cargo run --release -p xen-eval --example eval_speed. Best of three (after a warm-up), in milliseconds.
use std::time::Instant;
use xen_core::*;
use xen_eval::*;

fn best(name: &str, mut f: impl FnMut()) { f(); let t = (0..3).map(|_| { let t = Instant::now(); f(); t.elapsed().as_secs_f64() * 1e3 }).fold(f64::INFINITY, f64::min); println!("{name:<58}{t:>10.3} ms"); }
fn bone(name: String, parent: Option<String>, head: Vec3, tail: Vec3) -> Bone { Bone { use_connect: parent.is_some(), name, parent, head, tail, roll: 0.3, use_deform: true, head_radius: 0.1, tail_radius: 0.1, envelope_distance: 0.25, inherit_scale: "FULL".into(), use_inherit_rotation: true, use_local_location: true, collections: vec![], props: PropBag::new("types/Bone"), custom: Default::default() } }
fn main() {
    // A character: 100 bones in chains of ten, ten of them with IK, and a skinned tube of 100k vertices.
    let mut d = Document::new(); let mut bones = vec![]; let (chains, long) = (10, 10);
    for c in 0..chains { for i in 0..long { let at = |i: usize| Vec3::new(c as f32, (i as f32 * 0.9).sin() * 0.05, i as f32 * 0.2); bones.push(bone(format!("b{c}.{i}"), (i > 0).then(|| format!("b{c}.{}", i - 1)), at(i), at(i + 1))); } }
    let a = d.armatures.insert(Armature { name: "a".into(), bones, rest_position: false, props: PropBag::new("types/Armature"), anim: Default::default(), custom: Default::default() }); let rig = d.add_object("rig", ObjectData::Armature(a));
    for c in 0..chains { let t = d.add_object(&format!("t{c}"), ObjectData::Empty); d.objects.get_mut(t).unwrap().trs.location = Vec3::new(c as f32 + 0.3, 0.4, 1.4); let mut props = PropBag::new("constraints/IK"); props.set("target", PropValue::Ref(DataRef::Object(t))).unwrap(); let mut p = xen_anim::path::new_pose_bone(); p.constraints.push(Constraint { name: "IK".into(), kind: "IK".into(), mute: false, influence: 1.0, props, targets: vec![] }); d.objects.get_mut(rig).unwrap().pose.insert(format!("b{c}.9"), p); }
    let (n, rings) = (100u32, 1000u32); let pos: Vec<Vec3> = (0..rings * n).map(|k| { let (j, i) = (k / n, k % n); let a = i as f32 / n as f32 * std::f32::consts::TAU; Vec3::new((j / 100) as f32 + a.cos() * 0.1, a.sin() * 0.1, (j % 100) as f32 * 0.02) }).collect();
    let faces: Vec<Vec<u32>> = (0..rings - 1).filter(|j| j % 100 != 99).flat_map(|j| (0..n).map(move |i| vec![j * n + i, j * n + (i + 1) % n, (j + 1) * n + (i + 1) % n, (j + 1) * n + i])).collect();
    let mut m = Mesh::from_polygons("skin", pos, &[], &faces).unwrap(); m.vertex_groups = (0..chains * long).map(|k| format!("b{}.{}", k / long, k % long)).collect();
    m.weights = (0..rings * n).map(|k| { let j = k / n; let c = (j / 100) as usize * long; let t = (j % 100) as f32 * 0.1; let b = (t as usize).min(long - 2); [((c + b) as u16, 1.0 - t.fract()), ((c + b + 1) as u16, t.fract())].into_iter().collect() }).collect();
    let m = d.add_mesh(m); let skin = d.add_object("skin", ObjectData::Mesh(m)); let mut md = Modifier::new("A", "ARMATURE").unwrap(); md.props.set("object", PropValue::Ref(DataRef::Object(rig))).unwrap(); d.objects.get_mut(skin).unwrap().modifiers.push(md);
    // Beside it 500 still objects, each with its own subdivided mesh.
    for i in 0..500 { let mut c = xen_mesh::prim::cube(0.1 + i as f32 * 1e-4).unwrap(); c.name = format!("c{i}"); let c = d.add_mesh(c); let o = d.add_object(&format!("c{i}"), ObjectData::Mesh(c)); let o = d.objects.get_mut(o).unwrap(); o.trs.location.y = i as f32; let mut s = Modifier::new("S", "SUBSURF").unwrap(); s.props.set("levels", PropValue::Int(3)).unwrap(); o.modifiers.push(s); }
    let o = EvalOptions::of(&d); println!("{} objects, {} vertices in the skin, {} threads", d.objects.len(), n * rings, rayon::current_num_threads());
    best("everything, nothing cached", || { clear_cache(); evaluate(&d, &o).unwrap(); });
    best("again, nothing changed", || { evaluate(&d, &o).unwrap(); });
    best("  of which: copying the document", || { std::hint::black_box(d.clone()); }); best("  of which: transforms, poses, drivers", || { let mut e = xen_anim::Evaluator::new(&d, 1.0); e.settle_all().unwrap(); for i in d.objects.ids() { e.world(i).unwrap(); } });
    let c = d.object_named("c7").unwrap(); let mut x = 0.0; best("one object moved", || { x += 0.01; d.objects.get_mut(c).unwrap().trs.location.x = x; evaluate(&d, &o).unwrap(); });
    best("one bone turned (skin of 100k redone)", || { x += 0.01; let mut p = xen_anim::path::new_pose_bone(); p.trs.quat = Quat::from_rotation_x(x); d.objects.get_mut(rig).unwrap().pose.insert("b3.0".into(), p); evaluate(&d, &o).unwrap(); });
    best("one matrix", || { world_matrix(&d, skin, 1.0).unwrap(); }); best("pose of 100 bones with ten IK chains", || { xen_anim::solve_pose_at(&d, rig, 1.0).unwrap(); });
    best("automatic weights, 100k vertices, 100 bones", || { let (m, a) = (d.meshes.get(m).unwrap(), d.armatures.get(a).unwrap()); xen_anim::automatic_weights(m, a, Mat4::IDENTITY).unwrap(); });
    // One connected body: a tube of 100k vertices that winds through 100 bones.
    let at = |t: f32| Vec3::new((t * 0.7).sin() * 1.5, (t * 0.45).cos() * 1.5, t); let bones: Vec<Bone> = (0..100).map(|i| bone(format!("s{i}"), (i > 0).then(|| format!("s{}", i - 1)), at(i as f32 * 0.2), at((i + 1) as f32 * 0.2))).collect(); let arm = Armature { name: "snake".into(), bones, rest_position: false, props: PropBag::new("types/Armature"), anim: Default::default(), custom: Default::default() };
    let pos = (0..rings * n).map(|k| { let (j, i) = (k / n, k % n); let a = i as f32 / n as f32 * std::f32::consts::TAU; at(j as f32 * 0.02) + Vec3::new(a.cos(), a.sin(), 0.0) * (0.25 + 0.05 * (j as f32 * 0.05).sin()) }).collect(); let faces: Vec<Vec<u32>> = (0..rings - 1).flat_map(|j| (0..n).map(move |i| vec![j * n + i, j * n + (i + 1) % n, (j + 1) * n + (i + 1) % n, (j + 1) * n + i])).collect();
    let snake = Mesh::from_polygons("snake", pos, &[], &faces).unwrap(); best("automatic weights, one connected mesh of 100k vertices", || { xen_anim::automatic_weights(&snake, &arm, Mat4::IDENTITY).unwrap(); });
    // A plate with 200 holes, a cutter and a modifier each.
    let mut d = Document::new(); let p = d.add_mesh(xen_mesh::prim::cube(2.0).unwrap()); let p = d.add_object("plate", ObjectData::Mesh(p)); let o = EvalOptions::of(&d);
    for i in 0..200 { let c = d.add_mesh(xen_mesh::prim::cylinder(32, 0.04, 3.0, xen_mesh::prim::Cap::Ngon).unwrap()); let c = d.add_object(&format!("h{i}"), ObjectData::Mesh(c)); d.objects.get_mut(c).unwrap().trs.location = Vec3::new((i % 15) as f32 * 0.13 - 0.91, (i / 15) as f32 * 0.13 - 0.85, 0.0); let mut m = Modifier::new(&format!("H{i}"), "BOOLEAN").unwrap(); m.props.set("object", PropValue::Ref(DataRef::Object(c))).unwrap(); m.props.set("operation", "DIFFERENCE").unwrap(); d.objects.get_mut(p).unwrap().modifiers.push(m); }
    best("200 holes, 200 modifiers", || { clear_cache(); evaluate_object(&d, p, &o).unwrap(); });
}

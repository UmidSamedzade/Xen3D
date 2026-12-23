//! Animation stacks become actions: one per object, stack and layer, keyed at the file's key times.
use super::tree::Tree;
use super::{FbxImport, Made};
use crate::math;
use std::collections::{BTreeMap, HashMap};
use xen_core::glam::{DVec3, DQuat, DMat4};
use xen_core::{Action, Document, FCurve, Id, Keyframe, ObjectData, Result, RotationMode};

type Curves<'a> = [Option<&'a ufbx::AnimCurve>; 3];
/// The curves of one animated property.
#[derive(Default, Clone, Copy)]
struct Channel<'a> { curves: Curves<'a> }

/// Linear between the file's keys, constant outside them.
fn sample(c: &ufbx::AnimCurve, t: f64) -> f64 {
    let k = &c.keyframes;
    let i = k.partition_point(|x| x.time <= t);
    if i == 0 { return k.first().map(|x| x.value).unwrap_or(0.0); }
    let a = &k[i - 1];
    match k.get(i) {
        Some(b) if b.time > a.time => a.value + (b.value - a.value) * (t - a.time) / (b.time - a.time),
        _ => a.value,
    }
}

fn channels(c: &Channel, base: DVec3, t: f64) -> DVec3 {
    let f = |i: usize| match c.curves[i].filter(|k| !k.keyframes.is_empty()) {
        // Before a curve's first key Blender holds the node's own value, after the last one the key.
        Some(k) if t < k.keyframes[0].time - 1e-9 => base[i],
        Some(k) => sample(k, t),
        None => base[i],
    };
    let f = |i: usize| Some(f(i)).filter(|v| v.is_finite()).unwrap_or(base[i]);
    DVec3::new(f(0), f(1), f(2))
}

fn key(frame: f32, value: f32) -> Keyframe {
    Keyframe { frame, value, handle_left: [frame, value], handle_right: [frame, value], interpolation: "LINEAR".into(), easing: "AUTO".into(), handle_left_type: "AUTO_CLAMPED".into(), handle_right_type: "AUTO_CLAMPED".into(), ..Default::default() }
}

/// Linear keys get handles a third of the way to their neighbours.
fn curve(path: String, index: u32, group: &str, slot: &str, frames: &[f32], values: impl Iterator<Item = f32>) -> FCurve {
    let mut keys: Vec<Keyframe> = frames.iter().zip(values).map(|(&f, v)| key(f, v)).collect();
    for i in 0..keys.len() {
        let here = [keys[i].frame, keys[i].value];
        let third = |o: [f32; 2]| [here[0] + (o[0] - here[0]) / 3.0, here[1] + (o[1] - here[1]) / 3.0];
        if i > 0 { let p = [keys[i - 1].frame, keys[i - 1].value]; keys[i].handle_left = third(p); }
        if i + 1 < keys.len() { let n = [keys[i + 1].frame, keys[i + 1].value]; keys[i].handle_right = third(n); }
    }
    FCurve { data_path: path, array_index: index, group: group.into(), slot: slot.into(), extrapolation: "CONSTANT".into(), mute: false, keys, cycles: false, ..Default::default() }
}

fn escape(s: &str) -> String { s.replace('\\', "\\\\").replace('"', "\\\"") }

/// Frames per second as the file declares it, with Blender's (fps, fps_base) form.
fn frame_rate(scene: &ufbx::Scene) -> (i64, f64) {
    // Blender takes 25 when the file does not say (time mode "default").
    let p = &scene.settings.props;
    let custom = super::prop_num(p, "CustomFrameRate").filter(|f| *f > 0.0);
    let f = match super::prop_int(p, "TimeMode", 0) {
        0 => 25.0,
        14 => custom.unwrap_or(25.0),
        _ => scene.settings.frames_per_second,
    };
    let f = if f.is_finite() && f > 0.0 { f } else { 25.0 };
    let whole = f.round().max(1.0);
    if (whole - f).abs() < 1e-3 { (whole as i64, 1.0) } else { (f.ceil() as i64, f.ceil() / f) }
}

fn union_times(curves: &[&ufbx::AnimCurve]) -> Vec<f64> {
    let mut t: Vec<f64> = curves.iter().flat_map(|c| c.keyframes.iter().map(|k| k.time)).filter(|t| t.is_finite()).collect();
    t.sort_by(f64::total_cmp);
    t.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
    t
}

#[derive(Default)]
struct Animated<'a> { t: Channel<'a>, r: Channel<'a>, s: Channel<'a> }

pub(crate) fn set_frame_rate(doc: &mut Document, scene: &ufbx::Scene) {
    let (fps, fps_base) = frame_rate(scene);
    if let Some(p) = doc.scene.settings.get_mut("RenderSettings") { p.set_raw("fps", fps); p.set_raw("fps_base", fps_base); }
}

pub(crate) fn import(doc: &mut Document, scene: &ufbx::Scene, tree: &Tree, opt: &FbxImport, made: &Made) -> Result<()> {
    let (fps, fps_base) = frame_rate(scene);
    let rate = fps as f64 / fps_base;
    let frame = |t: f64| (t * rate + opt.anim_offset as f64) as f32;
    // ufbx node typed id -> tree index (the same for every node that came from the file).
    let element_node: HashMap<u32, usize> = scene.nodes.iter().map(|n| (n.element.element_id, n.element.typed_id as usize)).collect();
    #[allow(clippy::type_complexity)]
    let mut shapes: HashMap<u32, Vec<(Id<std::sync::Arc<xen_core::Mesh>>, String)>> = HashMap::new();
    for (&i, &obj) in &made.node_object {
        let Some(src) = tree.nodes[i].src else { continue };
        let Some(mesh) = &scene.nodes[src].mesh else { continue };
        let Some(ObjectData::Mesh(mid)) = doc.objects.get(obj).map(|o| o.data) else { continue };
        for d in &mesh.blend_deformers {
            for ch in &d.channels {
                if let Some(k) = ch.keyframes.last() {
                    let list = shapes.entry(ch.element.element_id).or_default();
                    if !list.iter().any(|x| x.0 == mid) { list.push((mid, k.shape.element.name.to_string())); }
                }
            }
        }
    }

    let mut assigned_objects = std::collections::HashSet::new();
    let mut assigned_keys = std::collections::HashSet::new();
    for stack in &scene.anim_stacks {
        for layer in &stack.layers {
            let mut nodes: BTreeMap<usize, Animated> = BTreeMap::new();
            let mut deform: Vec<(u32, &ufbx::AnimCurve)> = vec![];
            for p in layer.anim_props.iter() {
                let eid = p.element.element_id;
                let v = &p.anim_value;
                let curves: Curves = [v.curves[0].as_deref(), v.curves[1].as_deref(), v.curves[2].as_deref()];
                if let Some(&n) = element_node.get(&eid) {
                    let slot = match &*p.prop_name { "Lcl Translation" => 0, "Lcl Rotation" => 1, "Lcl Scaling" => 2, _ => continue };
                                        let a = nodes.entry(n).or_default();
                    let channel = Channel { curves };
                    match slot { 0 => a.t = channel, 1 => a.r = channel, _ => a.s = channel }
                } else if &*p.prop_name == "DeformPercent" && shapes.contains_key(&eid)
                    && let Some(c) = curves[0] { deform.push((eid, c)); }
            }

            let title = |id: &str| if *layer.element.name == *stack.element.name { format!("{id}|{}", &*stack.element.name) } else { format!("{id}|{}|{}", &*stack.element.name, &*layer.element.name) };

            // Bone curves are gathered into their armature's action.
            let mut actions: Vec<(Id<xen_core::Object>, Vec<FCurve>)> = vec![];
            let mut at: HashMap<Id<xen_core::Object>, usize> = HashMap::new();
            let mut slot_of = |obj: Id<xen_core::Object>, actions: &mut Vec<(Id<xen_core::Object>, Vec<FCurve>)>| *at.entry(obj).or_insert_with(|| { actions.push((obj, vec![])); actions.len() - 1 });
            for (&i, a) in &nodes {
                let node = &tree.nodes[i];
                let used: Vec<&ufbx::AnimCurve> = a.t.curves.iter().chain(&a.r.curves).chain(&a.s.curves).flatten().copied().collect();
                let times = union_times(&used);
                let frames: Vec<f32> = times.iter().map(|&t| frame(t)).collect();
                let local = |t: f64| {
                    let mut x = node.xform;
                    x.t = channels(&a.t, x.t, t);
                    x.r = channels(&a.r, x.r, t);
                    x.s = channels(&a.s, x.s, t);
                    x.matrix()
                };
                let (obj, prefix, group, rest_inverse, mode) = if let Some((arm, bone)) = made.node_bone.get(&i) {
                    let rest = math::inverse(&tree.nodes[node.parent].bind) * node.bind * node.correction;
                    (*arm, format!("pose.bones[\"{}\"].", escape(bone)), bone.clone(), Some(math::inverse(&rest)), RotationMode::Quaternion)
                } else if let Some(&obj) = made.node_object.get(&i) {
                    (obj, String::new(), doc.objects.get(obj).map(|o| o.name.clone()).unwrap_or_default(), None, RotationMode::Xyz)
                } else {
                    continue;
                };
                // Blender does not animate a skinned mesh apart from its armature.
                if node.skin_armature.is_some() { continue; }
                let mut loc = Vec::with_capacity(times.len());
                let mut scale = Vec::with_capacity(times.len());
                let mut quat: Vec<DQuat> = Vec::with_capacity(times.len());
                let mut euler: Vec<DVec3> = Vec::with_capacity(times.len());
                for &t in &times {
                    let m: DMat4 = match rest_inverse {
                        Some(inv) => inv * local(t) * node.correction,
                        None => tree.object_matrix(i, local(t)),
                    };
                    let (tr, r, s) = math::decompose(&m);
                    loc.push(tr);
                    scale.push(s);
                    if mode == RotationMode::Quaternion {
                        let mut q = math::quat_from(&r);
                        if quat.last().is_some_and(|p| p.dot(q) < 0.0) { q = -q; }
                        quat.push(q);
                    } else {
                        let e = match euler.last() { Some(&p) => math::euler_compatible(&r, mode, p), None => math::euler(&r, mode) };
                        euler.push(e);
                    }
                }
                let k = slot_of(obj, &mut actions);
                let out = &mut actions[k].1;
                for c in 0..3 { out.push(curve(format!("{prefix}location"), c as u32, &group, "OBSlot", &frames, loc.iter().map(|v| v[c] as f32))); }
                if mode == RotationMode::Quaternion {
                    for c in 0..4 { out.push(curve(format!("{prefix}rotation_quaternion"), c as u32, &group, "OBSlot", &frames, quat.iter().map(|q| [q.w, q.x, q.y, q.z][c] as f32))); }
                } else {
                    for c in 0..3 { out.push(curve(format!("{prefix}rotation_euler"), c as u32, &group, "OBSlot", &frames, euler.iter().map(|v| v[c] as f32))); }
                }
                for c in 0..3 { out.push(curve(format!("{prefix}scale"), c as u32, &group, "OBSlot", &frames, scale.iter().map(|v| v[c] as f32))); }
            }
            for (obj, curves) in actions {
                let name = doc.objects.get(obj).map(|o| o.name.clone()).unwrap_or_default();
                let id = add_action(doc, &title(&name), curves);
                if let Some(o) = doc.objects.get_mut(obj)
                    && assigned_objects.insert(obj) { o.anim.action = Some(id); o.anim.action_slot = "OBSlot".into(); }
            }

            let mut per_mesh: Vec<(Id<std::sync::Arc<xen_core::Mesh>>, Vec<FCurve>)> = vec![];
            for (eid, c) in deform {
                let times = union_times(&[c]);
                if times.is_empty() { continue; }
                let frames: Vec<f32> = times.iter().map(|&t| frame(t)).collect();
                for (mid, key_name) in &shapes[&eid] {
                    let k = per_mesh.iter().position(|x| x.0 == *mid).unwrap_or_else(|| { per_mesh.push((*mid, vec![])); per_mesh.len() - 1 });
                    let path = format!("key_blocks[\"{}\"].value", escape(key_name));
                    per_mesh[k].1.push(curve(path, 0, "", "KESlot", &frames, times.iter().map(|&t| (sample(c, t) / 100.0) as f32)));
                }
            }
            for (mid, curves) in per_mesh {
                let name = doc.mesh(mid).map(|m| m.name.clone()).unwrap_or_default();
                let id = add_action(doc, &title(&name), curves);
                if assigned_keys.insert(mid)
                    && let Some(k) = doc.mesh_mut(mid).and_then(|m| m.shape_keys.as_mut()) { k.anim.action = Some(id); k.anim.action_slot = "KESlot".into(); }
            }
        }
    }
    show_frame(doc, &made.objects);
    Ok(())
}

/// Blender evaluates the current frame after import, so the transforms show the assigned actions there.
fn show_frame(doc: &mut Document, objects: &[Id<xen_core::Object>]) {
    let frame = doc.scene.frame;
    let at = |c: &FCurve| {
        let k = &c.keys;
        let i = k.partition_point(|x| x.frame <= frame);
        match (i.checked_sub(1).and_then(|j| k.get(j)), k.get(i)) {
            (Some(a), Some(b)) if b.frame > a.frame => a.value + (b.value - a.value) * (frame - a.frame) / (b.frame - a.frame),
            (Some(a), _) => a.value,
            (None, b) => b.map(|k| k.value).unwrap_or(0.0),
        }
    };
    for &id in objects {
        let Some(action) = doc.objects.get(id).and_then(|o| o.anim.action).and_then(|a| doc.actions.get(a)) else { continue };
        let values: Vec<(String, u32, f32)> = action.curves.iter().filter(|c| !c.keys.is_empty()).map(|c| (c.data_path.clone(), c.array_index, at(c))).collect();
        let Some(o) = doc.objects.get_mut(id) else { continue };
        let mut bones: HashMap<String, &mut xen_core::PoseBone> = o.pose.iter_mut().map(|(n, p)| (format!("pose.bones[\"{}\"].", escape(n)), p)).collect();
        for (path, i, v) in values {
            let (trs, field): (&mut xen_core::Trs, &str) = match path.rfind("].") {
                Some(k) => match bones.get_mut(&path[..k + 2]) { Some(p) => (&mut p.trs, &path[k + 2..]), None => continue },
                None => (&mut o.trs, path.as_str()),
            };
            let i = i as usize;
            match field {
                "location" if i < 3 => trs.location[i] = v,
                "scale" if i < 3 => trs.scale[i] = v,
                "rotation_euler" if i < 3 => trs.euler[i] = v,
                "rotation_quaternion" if i < 4 => { let mut q = [trs.quat.w, trs.quat.x, trs.quat.y, trs.quat.z]; q[i] = v; trs.quat = xen_core::Quat::from_xyzw(q[1], q[2], q[3], q[0]); }
                _ => {}
            }
        }
    }
    let meshes: Vec<_> = doc.meshes.ids();
    for mid in meshes {
        let Some(action) = doc.mesh(mid).and_then(|m| m.shape_keys.as_ref()).and_then(|k| k.anim.action).and_then(|a| doc.actions.get(a)) else { continue };
        let values: Vec<(String, f32)> = action.curves.iter().filter(|c| !c.keys.is_empty()).map(|c| (c.data_path.clone(), at(c))).collect();
        let Some(keys) = doc.mesh_mut(mid).and_then(|m| m.shape_keys.as_mut()) else { continue };
        for k in &mut keys.keys {
            let path = format!("key_blocks[\"{}\"].value", escape(&k.name));
            if let Some(v) = values.iter().find(|x| x.0 == path) { k.value = v.1.clamp(k.slider_min, k.slider_max); }
        }
    }
}

fn add_action(doc: &mut Document, name: &str, curves: Vec<FCurve>) -> Id<Action> {
    let name = xen_core::unique_name(name, |s| doc.actions.iter().any(|a| a.1.name == s));
    doc.actions.insert(Action { name, curves, frame_range: None, custom: Default::default() })
}

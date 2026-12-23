//! Actions baked into one animation stack each.
use rayon::prelude::*;
use super::scene::{Out, Sample, Space, p, trs_of};
use super::writer::Node;
use super::FbxExport;
use std::collections::{HashMap, HashSet};
use xen_anim::path::{self, Tok};
use xen_core::glam::DVec3;
use xen_core::*;

/// FBX time units per second.
const SECOND: f64 = 46_186_158_000.0;

/// The keys Blender's simplification keeps: those that moved away from the last kept value (by more than
/// factor/10000, or factor/1000 of the two magnitudes), with the key before a jump, the first and the last.
/// Measured on Blender 5.2's output.
fn simplify(values: &[f32], factor: f32) -> Vec<usize> {
    let n = values.len();
    if factor <= 0.0 || n <= 2 { return (0..n).collect(); }
    let moved = |a: f32, b: f32| (a - b).abs() as f64 > (factor as f64 * 1e-4).max(factor as f64 * 1e-3 * (a.abs() + b.abs()) as f64);
    let mut keep = vec![false; n];
    keep[0] = true;
    keep[n - 1] = true;
    let mut last = values[0];
    for i in 1..n {
        if moved(values[i], values[i - 1]) {
            keep[i - 1] = true;
            keep[i] = true;
            last = values[i];
        } else if moved(values[i], last) {
            keep[i] = true;
            last = values[i];
        }
    }
    (0..n).filter(|&i| keep[i]).collect()
}

/// Writes one curve node on the channel's property, with a curve per component.
fn channel(out: &mut Out, layer: i64, c: Channel) {
    let mut props = Node::new("Properties70");
    // The property's value outside the animation, which is what Blender writes here and importers fall back on.
    for ((name, _, _), &value) in c.components.iter().zip(&c.defaults) { props.push(p(name, "Number", "", "A", [(value as f64).into()])); }
    let node = out.add("AnimationCurveNode", c.label, "AnimCurveNode", "", Node::new("").child(props));
    out.link(node, layer);
    out.link_prop(node, c.target, c.property);
    for (name, times, values) in c.components {
        let count = times.len() as i32;
        let body = Node::new("").leaf("Default", 0.0).leaf("KeyVer", 4008).leaf("KeyTime", times).leaf("KeyValueFloat", values)
            // 4: linear interpolation.
            .leaf("KeyAttrFlags", vec![4i32]).leaf("KeyAttrDataFloat", vec![0.0f32; 4]).leaf("KeyAttrRefCount", vec![count]);
        let id = out.add("AnimationCurve", "", "AnimCurve", "", body);
        out.link_prop(id, node, name);
    }
}

/// One stack: an object playing an action, or (with neither) the scene as it is.
struct Take {
    label: String,
    /// Objects keyed by this take.
    objects: Vec<Id<Object>>,
    assign: Option<(Id<Object>, Id<Action>)>,
    range: (f64, f64),
}

fn key_range(a: &Action) -> Option<(f64, f64)> {
    if let Some([a, b]) = a.frame_range && b >= a { return Some((a as f64, b as f64)); }
    let frames = a.curves.iter().flat_map(|c| &c.keys).map(|k| k.frame as f64).filter(|f| f.is_finite());
    let (mut first, mut last) = (f64::MAX, f64::MIN);
    for f in frames { first = first.min(f); last = last.max(f); }
    (first <= last).then_some((first, last))
}

fn driven(doc: &Document, o: &Object) -> bool {
    let data = match o.data {
        ObjectData::Armature(a) => doc.armatures.get(a).is_some_and(|a| !a.anim.drivers.is_empty()),
        ObjectData::Mesh(m) => doc.mesh(m).and_then(|m| m.shape_keys.as_ref()).is_some_and(|k| !k.anim.drivers.is_empty()),
        _ => false,
    };
    data || !o.anim.drivers.is_empty() || !o.constraints.is_empty() || o.pose.values().any(|p| !p.constraints.is_empty())
}

/// Whether every channel of the action exists on the object, which is when Blender bakes the pair.
fn plays(doc: &Document, id: Id<Object>, bones: &HashSet<&str>, action: &Action) -> bool {
    !action.curves.is_empty() && action.curves.iter().all(|c| {
        let Ok(tokens) = path::parse(&c.data_path) else { return false };
        match tokens.as_slice() {
            [Tok::Attr(a), Tok::Attr(b), Tok::Key(bone), rest @ ..] if a == "pose" && b == "bones" => {
                bones.contains(bone.as_str()) && (matches!(rest, [Tok::Attr(_)]) || path::check(doc, Some(DataRef::Object(id)), &c.data_path).is_ok())
            }
            _ => path::check(doc, Some(DataRef::Object(id)), &c.data_path).is_ok(),
        }
    })
}

/// Every action each animated object can play, ordered by object and action name as Blender writes them (the
/// first stack is the one importers make active), then one take of the scene range for what only constraints
/// and drivers move.
fn takes(doc: &Document, space: &Space, opt: &FbxExport) -> Vec<Take> {
    let mut objects: Vec<(Id<Object>, &Object)> = space.ids.iter().filter_map(|&id| Some((id, doc.objects.get(id)?))).collect();
    objects.sort_by(|a, b| a.1.name.cmp(&b.1.name));
    let mut actions: Vec<(Id<Action>, &Action)> = doc.actions.iter().collect();
    actions.sort_by_cached_key(|(_, a)| (a.name.to_lowercase(), a.name.clone()));
    let mut takes = vec![];
    let mut moved = vec![];
    for (id, o) in objects {
        let bones: HashSet<&str> = match o.data { ObjectData::Armature(a) => doc.armatures.get(a).into_iter().flat_map(|a| a.bones.iter().map(|b| b.name.as_str())).collect(), _ => HashSet::new() };
        // Blender looks at objects that have animation data; an armature whose bones an action drives counts too.
        let animated = o.anim.action.is_some() || !o.anim.drivers.is_empty() || !o.anim.nla.is_empty()
            || actions.iter().any(|(_, a)| a.curves.iter().any(|c| matches!(path::parse(&c.data_path).as_deref(), Ok([_, _, Tok::Key(b), ..]) if c.data_path.starts_with("pose.bones") && bones.contains(b.as_str()))));
        let before = takes.len();
        for &(aid, action) in &actions {
            let wanted = if opt.bake_anim_use_all_actions { animated && plays(doc, id, &bones, action) } else { o.anim.action == Some(aid) };
            if !wanted { continue; }
            let Some(range) = key_range(action) else { continue };
            takes.push(Take { label: format!("{}|{}", o.name, action.name), objects: vec![id], assign: Some((id, aid)), range });
        }
        if (takes.len() == before || o.anim.action.is_none()) && driven(doc, o) { moved.push(id); }
    }
    // Shape keys that play on their own, when no object take carries them.
    let shapes = takes.is_empty() && space.ids.iter().any(|&id| shape_mesh(doc, id).and_then(|m| doc.mesh(m)).and_then(|m| m.shape_keys.as_ref()).is_some_and(|k| k.anim.action.is_some()));
    if !moved.is_empty() || shapes {
        let s = doc.scene.get("Scene");
        let range = (s.i32("frame_start") as f64, s.i32("frame_end").max(s.i32("frame_start")) as f64);
        takes.push(Take { label: doc.scene.name.clone(), objects: moved, assign: None, range });
    }
    takes
}

/// The object's mesh datablock, when it has shape keys.
fn shape_mesh(doc: &Document, id: Id<Object>) -> Option<Id<std::sync::Arc<Mesh>>> {
    let ObjectData::Mesh(m) = doc.objects.get(id)?.data else { return None };
    doc.mesh(m)?.shape_keys.as_ref().map(|_| m)
}

/// The simplified keys of one channel group: the FBX property, and each component's times and values.
struct Channel { target: i64, label: &'static str, property: &'static str, defaults: Vec<f32>, components: Vec<(&'static str, Vec<i64>, Vec<f32>)> }

fn channel_of(target: i64, label: &'static str, property: &'static str, times: &[i64], components: Vec<(&'static str, Vec<f32>)>, defaults: Vec<f32>, factor: f32) -> Channel {
    let components = components.into_iter().map(|(name, values)| {
        let keep = simplify(&values, factor);
        (name, keep.iter().map(|&i| times[i]).collect(), keep.iter().map(|&i| values[i]).collect())
    }).collect();
    Channel { target, label, property, defaults, components }
}

/// What one take keys, sampled and simplified: nothing of the frames themselves is kept.
struct Baked { label: String, end: i64, channels: Vec<Channel> }

#[allow(clippy::too_many_arguments)]
fn sample_take(scene: &mut Document, take: &Take, now: &Sample, space: &Space, models: &HashMap<Id<Object>, i64>, bones: &HashMap<(Id<Object>, String), i64>, shapes: &[(Id<Object>, Id<std::sync::Arc<Mesh>>)], morphs: &HashMap<Id<Object>, HashMap<String, i64>>, fps: f64, opt: &FbxExport, parallel_frames: bool) -> Result<Baked> {
    let (first, last) = take.range;
    let step = opt.bake_anim_step as f64;
    let count = ((last - first) / step + 1e-6).floor() as usize + 1;
    if count > 1_000_000 { return Err(XenError::invalid(format!("take '{}' spans {count} frames; raise bake_anim_step", take.label))); }
    let times: Vec<i64> = (0..count).map(|i| (i as f64 * step / fps * SECOND).round() as i64).collect();
    // The clip alone: no tracks, and for `reset_pose` no pose left over from another clip.
    let mut restore = None;
    if let Some((id, action)) = take.assign && let Some(o) = scene.objects.get_mut(id) && (o.anim.action != Some(action) || !o.anim.nla.is_empty() || opt.reset_pose) {
        restore = Some((id, o.anim.clone(), o.pose.clone())); o.anim.nla.clear();
        if o.anim.action != Some(action) { o.anim.action_slot.clear(); o.anim.action = Some(action); }
        if opt.reset_pose { for b in o.pose.values_mut() { b.trs = xen_core::Trs { mode: b.trs.mode, ..Default::default() }; } }
    }
    let meshes: Vec<Id<std::sync::Arc<Mesh>>> = shapes.iter().map(|s| s.1).collect();
    let only = take.assign.map(|a| a.0);
    let doc: &Document = scene;
    let at = |i: usize| space.sample(doc, (first + i as f64 * step) as f32, true, only, &meshes);
    let samples: Result<Vec<Sample>> = if parallel_frames { (0..count).into_par_iter().map(at).collect() } else { (0..count).map(at).collect() };
    let samples = samples?;

    let factor = opt.bake_anim_simplify_factor;
    let mut channels = vec![];
    let transform = |channels: &mut Vec<Channel>, target: i64, current: xen_core::glam::DMat4, locals: &mut dyn Iterator<Item = xen_core::glam::DMat4>| {
        let mut values: [[Vec<f32>; 3]; 3] = Default::default();
        let mut previous: Option<DVec3> = None;
        for m in locals {
            let (t, r, s) = trs_of(&m, previous);
            previous = Some(r);
            for k in 0..3 { values[0][k].push(t[k] as f32); values[1][k].push(r[k] as f32); values[2][k].push(s[k] as f32); }
        }
        let (t, r, s) = trs_of(&current, None);
        let current = [t, r, s];
        for (kind, (short, property)) in [("T", "Lcl Translation"), ("R", "Lcl Rotation"), ("S", "Lcl Scaling")].into_iter().enumerate() {
            let [x, y, z] = std::mem::take(&mut values[kind]);
            channels.push(channel_of(target, short, property, &times, vec![("d|X", x), ("d|Y", y), ("d|Z", z)], (0..3).map(|k| current[kind][k] as f32).collect(), factor));
        }
    };
    for &id in &take.objects {
        let Some(o) = doc.objects.get(id) else { continue };
        if let Some(&target) = models.get(&id) { transform(&mut channels, target, space.local(doc, now, id), &mut samples.iter().map(|s| space.local(doc, s, id))); }
        if let ObjectData::Armature(a) = o.data && let Some(a) = doc.armatures.get(a) {
            for b in &a.bones {
                let Some(&target) = bones.get(&(id, b.name.clone())) else { continue };
                transform(&mut channels, target, space.bone_local(now, id, b), &mut samples.iter().map(|s| space.bone_local(s, id, b)));
            }
        }
    }
    // Every take carries every shape key, whatever plays on them meanwhile.
    for &(id, mid) in shapes {
        let Some(keys) = doc.mesh(mid).and_then(|m| m.shape_keys.as_ref()) else { continue };
        for (i, key) in keys.keys.iter().enumerate() {
            let Some(&target) = morphs.get(&id).and_then(|m| m.get(&key.name)) else { continue };
            let values: Vec<f32> = samples.iter().map(|s| s.shapes.get(&mid).and_then(|v| v.get(i)).copied().unwrap_or(key.value) * 100.0).collect();
            channels.push(channel_of(target, "DeformPercent", "DeformPercent", &times, vec![("d|DeformPercent", values)], vec![key.value * 100.0], factor));
        }
    }
    if let Some((id, anim, pose)) = restore && let Some(o) = scene.objects.get_mut(id) { (o.anim, o.pose) = (anim, pose); }
    Ok(Baked { label: take.label.clone(), end: times.last().copied().unwrap_or(0), channels })
}

/// Returns each stack's name and length.
#[allow(clippy::too_many_arguments)]
pub(super) fn bake(out: &mut Out, doc: &Document, now: &Sample, space: &Space, models: &HashMap<Id<Object>, i64>, bones: &HashMap<(Id<Object>, String), i64>, morphs: &HashMap<Id<Object>, HashMap<String, i64>>, fps: f64, opt: &FbxExport) -> Result<Vec<(String, i64)>> {
    let shapes: Vec<(Id<Object>, Id<std::sync::Arc<Mesh>>)> = space.ids.iter().filter(|id| morphs.contains_key(id)).filter_map(|&id| Some((id, shape_mesh(doc, id)?))).collect();
    let takes = takes(doc, space, opt);
    let threads = rayon::current_num_threads().max(1);
    // Copies of the document to assign actions in; only as many as takes run at once.
    let copies: std::sync::Mutex<Vec<Document>> = Default::default();
    let mut stacks = vec![];
    // In batches, so that what waits to be written stays small.
    for batch in takes.chunks(threads * 16) {
        let baked: Vec<Baked> = batch.par_iter().map(|take| {
            let spare = copies.lock().ok().and_then(|mut c| c.pop());
            let mut scene = spare.unwrap_or_else(|| doc.clone());
            let result = sample_take(&mut scene, take, now, space, models, bones, &shapes, morphs, fps, opt, true);
            if result.is_ok() && let Ok(mut c) = copies.lock() { c.push(scene); }
            result
        }).collect::<Result<_>>()?;
        for take in baked {
            let end = take.end;
            let props = Node::new("Properties70").child(p("LocalStop", "KTime", "Time", "", [end.into()])).child(p("ReferenceStop", "KTime", "Time", "", [end.into()]));
            let stack = out.add("AnimationStack", &take.label, "AnimStack", "", Node::new("").child(props));
            let layer = out.add("AnimationLayer", &take.label, "AnimLayer", "", Node::new(""));
            out.link(layer, stack);
            for c in take.channels { channel(out, layer, c); }
            stacks.push((take.label, end));
        }
    }
    Ok(stacks)
}

#[cfg(test)]
mod tests {
    use super::simplify;

    /// Frames Blender 5.2 kept for these curves over frames 1..40.
    #[test]
    fn simplification_keeps_the_frames_blender_keeps() {
        let curve = |f: &dyn Fn(f64) -> f64| (1..=40).map(|i| (f(i as f64) as f32) * 100.0).collect::<Vec<_>>();
        let slow = curve(&|f| 1.0 + f * 0.0004);
        assert_eq!(simplify(&slow, 1.0), [0, 6, 12, 18, 24, 30, 36, 39]);
        assert_eq!(simplify(&slow, 5.0), [0, 26, 39]);
        assert_eq!(simplify(&curve(&|f| 100.0 + f * 0.02), 1.0), [0, 11, 22, 33, 39]);
        assert_eq!(simplify(&curve(&|f| if f < 20.0 { 0.0 } else { 1.0 }), 1.0), [0, 18, 19, 39]);
        assert_eq!(simplify(&curve(&|_| 2.0), 1.0), [0, 39]);
        let tiny = curve(&|f| f * 0.000001);
        assert_eq!((simplify(&tiny, 1.0).len(), &simplify(&tiny, 1.0)[..5]), (37, &[0, 1, 2, 4, 5][..]));
        assert_eq!(simplify(&tiny, 5.0), [0, 5, 11, 17, 23, 29, 34, 39]);
        assert_eq!(simplify(&slow, 0.0).len(), 40);
    }
}

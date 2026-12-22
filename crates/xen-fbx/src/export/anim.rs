//! Actions baked into one animation stack each.
use rayon::prelude::*;
use super::scene::{Out, Sample, Space, p, trs_of};
use super::writer::Node;
use super::FbxExport;
use std::collections::HashMap;
use xen_core::glam::DVec3;
use xen_core::*;

/// FBX time units per second.
const SECOND: f64 = 46_186_158_000.0;

fn escape(s: &str) -> String { s.replace('\\', "\\\\").replace('"', "\\\"") }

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

fn curve(out: &mut Out, times: &[i64], values: &[f32], factor: f32) -> i64 {
    let keep = simplify(values, factor);
    let times: Vec<i64> = keep.iter().map(|&i| times[i]).collect();
    let values: Vec<f32> = keep.iter().map(|&i| values[i]).collect();
    let body = Node::new("").leaf("Default", 0.0).leaf("KeyVer", 4008).leaf("KeyTime", times.clone()).leaf("KeyValueFloat", values)
        // 4: linear interpolation.
        .leaf("KeyAttrFlags", vec![4i32]).leaf("KeyAttrDataFloat", vec![0.0f32; 4]).leaf("KeyAttrRefCount", vec![times.len() as i32]);
    out.add("AnimationCurve", "", "AnimCurve", "", body)
}

/// One curve node on `target`'s property, with a curve per component.
#[allow(clippy::too_many_arguments)]
fn channel(out: &mut Out, layer: i64, target: i64, label: &str, property: &str, times: &[i64], components: &[(&str, Vec<f32>)], factor: f32) {
    let mut props = Node::new("Properties70");
    for (c, v) in components { props.push(p(c, "Number", "", "A", [(v.first().copied().unwrap_or(0.0) as f64).into()])); }
    let node = out.add("AnimationCurveNode", label, "AnimCurveNode", "", Node::new("").child(props));
    out.link(node, layer);
    out.link_prop(node, target, property);
    for (c, v) in components {
        let id = curve(out, times, v, factor);
        out.link_prop(id, node, c);
    }
}

/// One stack: which action each listed object plays (none: the scene as it is), over which frames.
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

/// Every action each object can play, and one take of the scene range for what constraints and drivers move.
fn takes(doc: &Document, space: &Space, opt: &FbxExport) -> Vec<Take> {
    let mut takes = vec![];
    let mut moved = vec![];
    for &id in &space.ids {
        let Some(o) = doc.objects.get(id) else { continue };
        let armature = match o.data { ObjectData::Armature(a) => doc.armatures.get(a), _ => None };
        let key_action = match o.data { ObjectData::Mesh(m) => doc.mesh(m).and_then(|m| m.shape_keys.as_ref()).and_then(|k| k.anim.action), _ => None };
        let mut actions: Vec<Id<Action>> = o.anim.action.into_iter().collect();
        if let (Some(a), true) = (armature, opt.bake_anim_use_all_actions) {
            // Every action that drives one of this armature's bones.
            let prefixes: Vec<String> = a.bones.iter().map(|b| format!("pose.bones[\"{}\"].", escape(&b.name))).collect();
            for (aid, action) in doc.actions.iter() {
                if !actions.contains(&aid) && action.curves.iter().any(|c| prefixes.iter().any(|p| c.data_path.starts_with(p.as_str()))) { actions.push(aid); }
            }
        }
        if let Some(k) = key_action && !actions.contains(&k) { actions.push(k); }
        let before = takes.len();
        for aid in actions {
            let Some(action) = doc.actions.get(aid) else { continue };
            let Some(range) = key_range(action) else { continue };
            let assign = (Some(aid) != key_action).then_some((id, aid));
            takes.push(Take { label: format!("{}|{}", o.name, action.name), objects: vec![id], assign, range });
        }
        if takes.len() == before && driven(doc, o) { moved.push(id); }
    }
    if !moved.is_empty() {
        let s = doc.scene.get("Scene");
        let range = (s.i32("frame_start") as f64, s.i32("frame_end").max(s.i32("frame_start")) as f64);
        takes.push(Take { label: doc.scene.name.clone(), objects: moved, assign: None, range });
    }
    takes
}

/// Returns each stack's name and length.
#[allow(clippy::too_many_arguments)]
pub(super) fn bake(out: &mut Out, doc: &Document, space: &Space, models: &HashMap<Id<Object>, i64>, bones: &HashMap<(Id<Object>, String), i64>, shapes: &HashMap<Id<Object>, HashMap<String, i64>>, fps: f64, opt: &FbxExport) -> Result<Vec<(String, i64)>> {
    let mut stacks = vec![];
    // One copy of the document, whose assigned actions change from take to take.
    let mut scene = doc.clone();
    for take in takes(doc, space, opt) {
        let (first, last) = take.range;
        let step = opt.bake_anim_step as f64;
        let count = ((last - first) / step + 1e-6).floor() as usize + 1;
        if count > 1_000_000 { return Err(XenError::invalid(format!("take '{}' spans {count} frames; raise bake_anim_step", take.label))); }
        let times: Vec<i64> = (0..count).map(|i| (i as f64 * step / fps * SECOND).round() as i64).collect();
        let mut restore = None;
        if let Some((id, action)) = take.assign && let Some(o) = scene.objects.get_mut(id) && o.anim.action != Some(action) {
            restore = Some((id, o.anim.action, std::mem::take(&mut o.anim.action_slot)));
            o.anim.action = Some(action);
        }
        let samples: Vec<Sample> = (0..count).into_par_iter().map(|i| space.sample(&scene, (first + i as f64 * step) as f32, true)).collect::<Result<_>>()?;

        let end = times.last().copied().unwrap_or(0);
        let props = Node::new("Properties70").child(p("LocalStop", "KTime", "Time", "", [end.into()])).child(p("ReferenceStop", "KTime", "Time", "", [end.into()]));
        let stack = out.add("AnimationStack", &take.label, "AnimStack", "", Node::new("").child(props));
        let layer = out.add("AnimationLayer", &take.label, "AnimLayer", "", Node::new(""));
        out.link(layer, stack);

        let transform = |out: &mut Out, target: i64, locals: &mut dyn Iterator<Item = xen_core::glam::DMat4>| {
            let mut values: [[Vec<f32>; 3]; 3] = Default::default();
            let mut previous: Option<DVec3> = None;
            for m in locals {
                let (t, r, s) = trs_of(&m, previous);
                previous = Some(r);
                for k in 0..3 { values[0][k].push(t[k] as f32); values[1][k].push(r[k] as f32); values[2][k].push(s[k] as f32); }
            }
            for (kind, (short, property)) in [("T", "Lcl Translation"), ("R", "Lcl Rotation"), ("S", "Lcl Scaling")].into_iter().enumerate() {
                let [x, y, z] = std::mem::take(&mut values[kind]);
                channel(out, layer, target, short, property, &times, &[("d|X", x), ("d|Y", y), ("d|Z", z)], opt.bake_anim_simplify_factor);
            }
        };
        for &id in &take.objects {
            let Some(o) = scene.objects.get(id) else { continue };
            if let Some(&target) = models.get(&id) { transform(out, target, &mut samples.iter().map(|s| space.local(&scene, s, id))); }
            match o.data {
                ObjectData::Armature(a) => {
                    let Some(a) = scene.armatures.get(a) else { continue };
                    for b in &a.bones {
                        let Some(&target) = bones.get(&(id, b.name.clone())) else { continue };
                        transform(out, target, &mut samples.iter().map(|s| space.bone_local(s, id, b)));
                    }
                }
                ObjectData::Mesh(mid) => {
                    let Some(keys) = scene.mesh(mid).and_then(|m| m.shape_keys.as_ref()) else { continue };
                    for (i, key) in keys.keys.iter().enumerate() {
                        let Some(&target) = shapes.get(&id).and_then(|m| m.get(&key.name)) else { continue };
                        let values: Vec<f32> = samples.iter().map(|s| s.shapes.get(&mid).and_then(|v| v.get(i)).copied().unwrap_or(key.value) * 100.0).collect();
                        channel(out, layer, target, "DeformPercent", "DeformPercent", &times, &[("d|DeformPercent", values)], opt.bake_anim_simplify_factor);
                    }
                }
                _ => {}
            }
        }
        if let Some((id, action, slot)) = restore && let Some(o) = scene.objects.get_mut(id) {
            o.anim.action = action;
            o.anim.action_slot = slot;
        }
        stacks.push((take.label, end));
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

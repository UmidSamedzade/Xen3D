//! What makes evaluation fast: paths of an action resolved once, bone data shared by rigs, and objects sorted into groups that
//! do not depend on each other. The groups only decide what is solved side by side: a link they miss costs time, not correctness.
use crate::{graph::ArmInfo, path::{self, Tok}};
use std::{collections::HashMap, sync::{Arc, Mutex, PoisonError}};
use xen_core::*;

/// A channel of a pose bone's transform.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Part { Location(usize), Quat(usize), Euler(usize), AxisAngle(usize), Scale(usize) }
/// Channels (number of the curve, what it drives) of one bone.
pub(crate) struct BoneChannels { pub bone: String, pub channels: Vec<(usize, Part)> }
pub(crate) struct Other { pub curve: usize, pub path: std::result::Result<Vec<Tok>, String> }
#[derive(Default)]
pub(crate) struct Plan { pub bones: Vec<BoneChannels>, pub other: Vec<Other>, pub errors: Vec<Unsupported> }
pub(crate) struct Unsupported(String);
impl Unsupported { pub fn again(&self) -> XenError { XenError::unsupported(self.0.clone()) } }

fn part(t: &[Tok], i: usize) -> Option<(String, Part)> {
    let [Tok::Attr(p), Tok::Attr(b), Tok::Key(n), Tok::Attr(a)] = t else { return None }; if p != "pose" || b != "bones" { return None }
    let (k, most) = match a.as_str() { "location" => (Part::Location(i), 3), "rotation_quaternion" => (Part::Quat(i), 4), "rotation_euler" => (Part::Euler(i), 3), "rotation_axis_angle" => (Part::AxisAngle(i), 4), "scale" => (Part::Scale(i), 3), _ => return None };
    (i < most).then(|| (n.clone(), k))
}
impl Plan {
    fn new(a: &Action, slot: &str) -> Self {
        let mut out = Self::default(); let mut at: HashMap<String, usize> = HashMap::new();
        for (i, c) in a.curves.iter().enumerate() {
            if c.mute || (c.keys.is_empty() && c.modifiers.is_empty()) || !(slot.is_empty() || c.slot.is_empty() || c.slot == slot) { continue; }
            if let Some(m) = crate::fmod::unsupported(&c.modifiers) { out.errors.push(Unsupported(format!("{m}, on '{}' of action '{}'", c.data_path, a.name))); }
            let t = path::parse(&c.data_path).map_err(|e| e.to_string());
            if let Some((bone, p)) = t.as_ref().ok().and_then(|t| part(t, c.array_index as usize)) { let k = *at.entry(bone.clone()).or_insert_with(|| { out.bones.push(BoneChannels { bone, channels: vec![] }); out.bones.len() - 1 }); out.bones[k].channels.push((i, p)); continue; }
            out.other.push(Other { curve: i, path: t.map(|mut t| { t.push(Tok::Index(c.array_index as usize)); t }) });
        }
        out
    }
}
/// Writes the bones' channels into an object's pose. Channels of bones that it does not have go to `missing`.
pub(crate) fn apply(plan: &[BoneChannels], doc: &Document, o: &mut Object, at: &dyn Fn(usize) -> f64, missing: &mut dyn FnMut(usize, String)) {
    let pose = &mut *o.pose;
    for b in plan {
        let p = match pose.get_mut(&b.bone) {
            Some(p) => p,
            None => { let has = match o.data { ObjectData::Armature(a) => doc.armatures.get(a).is_some_and(|a| a.bone(&b.bone).is_some()), _ => false }; if !has { for c in &b.channels { missing(c.0, format!("there is no bone '{}'", b.bone)); } continue; } pose.entry(b.bone.clone()).or_insert_with(path::new_pose_bone) }
        };
        for &(c, k) in &b.channels {
            let v = at(c) as f32; let t = &mut p.trs;
            match k { Part::Location(i) => t.location[i] = v, Part::Euler(i) => t.euler[i] = v, Part::Scale(i) => t.scale[i] = v, Part::AxisAngle(i) => t.axis_angle[i] = v, Part::Quat(0) => t.quat.w = v, Part::Quat(1) => t.quat.x = v, Part::Quat(2) => t.quat.y = v, Part::Quat(_) => t.quat.z = v }
        }
    }
}

type Actions = HashMap<(usize, String), Arc<Plan>>;
/// Kept over the frames of one document, which must not change meanwhile.
#[derive(Default)]
pub struct Plans { actions: Mutex<Actions>, arms: Mutex<HashMap<Id<Armature>, Arc<ArmInfo>>> }
impl Plans {
    pub(crate) fn action(&self, a: &Action, slot: &str) -> Arc<Plan> {
        let key = (std::ptr::from_ref(a) as usize, slot.to_string()); if let Some(p) = self.actions.lock().unwrap_or_else(PoisonError::into_inner).get(&key) { return p.clone(); }
        let p = Arc::new(Plan::new(a, slot)); self.actions.lock().unwrap_or_else(PoisonError::into_inner).insert(key, p.clone()); p
    }
    pub(crate) fn arm(&self, a: Id<Armature>) -> Option<Arc<ArmInfo>> { self.arms.lock().unwrap_or_else(PoisonError::into_inner).get(&a).cloned() }
    pub(crate) fn keep_arm(&self, a: Id<Armature>, i: &Arc<ArmInfo>) { self.arms.lock().unwrap_or_else(PoisonError::into_inner).insert(a, i.clone()); }
}

/// Objects in at most 64 groups of about equal work; none when there is too little to share out.
pub(crate) fn groups(d: &Document) -> Vec<Vec<Id<Object>>> {
    let ids = d.objects.ids(); let work = |o: &Object| 1 + o.constraints.len() * 4 + match o.data { ObjectData::Armature(a) => 8 + d.armatures.get(a).map_or(0, |a| a.bones.len()) * 4, _ => 0 };
    let cost: Vec<usize> = ids.iter().map(|i| d.objects.get(*i).map_or(1, work)).collect(); let total: usize = cost.iter().sum(); if total < 1000 || ids.len() < 2 { return vec![]; }
    let at: HashMap<Id<Object>, usize> = ids.iter().enumerate().map(|(i, x)| (*x, i)).collect(); let mut up: Vec<usize> = (0..ids.len()).collect();
    fn root(up: &mut [usize], mut i: usize) -> usize { while up[i] != i { up[i] = up[up[i]]; i = up[i]; } i }
    for (i, id) in ids.iter().enumerate() {
        let Some(o) = d.objects.get(*id) else { continue }; let mut join = |x: Id<Object>| if x != *id && let Some(&j) = at.get(&x) { let (a, b) = (root(&mut up, i), root(&mut up, j)); if a != b { up[a.max(b)] = a.min(b); } };
        if let Some(p) = o.parent { join(p); }
        for c in o.constraints.iter().chain(o.pose.values().flat_map(|p| p.constraints.iter())) { for v in c.props.values.values() { if let PropValue::Ref(DataRef::Object(x)) = v { join(*x); } } for t in &c.targets { if let Some(x) = t.object { join(x); } } }
        for r in &o.anim.drivers { for t in r.vars.iter().flat_map(|v| &v.targets) { if let Some(DataRef::Object(x)) = t.id { join(x); } } }
    }
    let mut set: Vec<(usize, Vec<usize>)> = vec![(0, vec![]); ids.len()]; for (i, c) in cost.iter().enumerate() { let r = root(&mut up, i); set[r].0 += c; set[r].1.push(i); } set.retain(|s| !s.1.is_empty()); if set.len() < 2 { return vec![]; }
    let share = (total / 64).max(200); let mut out: Vec<Vec<Id<Object>>> = vec![]; let mut full = usize::MAX;
    for (c, l) in set { if full == usize::MAX || full + c > share.max(c) { out.push(vec![]); full = 0; } full += c; if let Some(o) = out.last_mut() { o.extend(l.into_iter().map(|i| ids[i])); } } out
}

//! What a file gives as values at times becomes keyframes, straight from one to the next.
use std::sync::Arc;
use xen_core::{glam::*, *};

pub(crate) fn curve(path: &str, i: u32, slot: &str, group: &str, k: impl Iterator<Item = (f64, f32)>) -> FCurve { let mut c = FCurve { data_path: path.into(), array_index: i, slot: slot.into(), group: group.into(), keys: k.map(|(t, v)| Keyframe { frame: t as f32, value: v, interpolation: "LINEAR".into(), handle_left: [t as f32 - 1.0 / 3.0, v], handle_right: [t as f32 + 1.0 / 3.0, v], ..Default::default() }).collect(), ..Default::default() }; xen_anim::recalc_handles(&mut c); c }
/// Whole turns that bring angles closest to those before.
pub(crate) fn near(e: &mut Vec3, was: Vec3) { let turn = std::f32::consts::TAU; for i in 0..3 { e[i] += ((was[i] - e[i]) / turn).round() * turn; } }
pub(crate) fn action(doc: &mut Document, name: &str, curves: Vec<FCurve>) -> Id<Action> { let name = unique_name(name, |s| doc.actions.iter().any(|a| a.1.name == s)); doc.actions.insert(Action { name, curves, ..Default::default() }) }
/// Matrices of an object at frames.
pub(crate) fn transform(doc: &mut Document, id: Id<Object>, l: &[(f64, Mat4)]) {
    let Some(o) = doc.objects.get(id) else { return }; let mut last = o.trs; let k: Vec<(f64, Trs)> = l.iter().map(|(t, m)| { let mut x = last; x.set_matrix(m); near(&mut x.euler, last.euler); last = x; (*t, x) }).collect(); let slot = format!("OB{}", o.name); let name = format!("{}Action", o.name);
    let mut c = vec![]; for i in 0..3 { c.push(curve("location", i, &slot, "", k.iter().map(|k| (k.0, k.1.location[i as usize])))); } for i in 0..3 { c.push(curve("rotation_euler", i, &slot, "", k.iter().map(|k| (k.0, k.1.euler[i as usize])))); } for i in 0..3 { c.push(curve("scale", i, &slot, "", k.iter().map(|k| (k.0, k.1.scale[i as usize])))); }
    let a = action(doc, &name, c); if let Some(o) = doc.objects.get_mut(id) { o.anim.action = Some(a); o.anim.action_slot = slot; }
}
/// Positions over time, as absolute shape keys that one curve plays.
pub(crate) fn points(doc: &mut Document, id: Id<Arc<Mesh>>, l: &[(f64, Vec<Vec3>)], name: &str) {
    let keys = l.iter().enumerate().map(|(i, (_, p))| ShapeKey { name: if i == 0 { "Basis".into() } else { format!("Key {i}") }, positions: p.clone(), ..Default::default() }).collect(); let slot = format!("KE{name}"); let act = action(doc, &format!("{name} points"), vec![curve("eval_time", 0, &slot, "", l.iter().enumerate().map(|(i, k)| (k.0, i as f32 * 10.0)))]);
    if let Some(m) = doc.mesh_mut(id) { m.shape_keys = Some(ShapeKeys { relative: false, eval_time: 0.0, keys, anim: AnimData { action: Some(act), action_slot: slot, ..Default::default() } }); }
}

//! Motion blur: where things are while the shutter is open.
use crate::{kept, scene, world::Frame, EvalOptions};
use std::{collections::HashMap, sync::Arc};
use xen_core::{block::Motion, *};

/// The first and last moment that are needed besides the frame itself; for the Vector pass the frames before and after.
fn span(doc: &Document) -> Option<([f32; 2], bool)> { Motion::shutter(doc).map(|s| (s, true)).or_else(|| doc.scene.get("ViewLayer").bool("use_pass_vector").then_some(([-1.0, 1.0], false))) }
/// Whether the object blurs, whether its shape does, and into how many stretches its way is cut (Blender: 2 to the power of "Steps").
fn wish(doc: &Document, id: Id<Object>) -> (bool, bool, usize) {
    let Some(o) = doc.objects.get(id) else { return (false, false, 2) }; let on = |k: &str| o.props.get(k).and_then(PropValue::as_bool).unwrap_or(true);
    (on("cycles.use_motion_blur"), on("cycles.use_deform_motion"), 1 << o.props.get("cycles.motion_steps").and_then(PropValue::as_f64).unwrap_or(1.0).clamp(1.0, 7.0) as usize)
}
/// Adds the motion of cameras, objects and shapes to an evaluated scene.
pub fn fill(doc: &Document, opt: &EvalOptions, lenient: bool, s: &mut EvalScene) -> Result<()> {
    let Some(([a, b], blur)) = span(doc).filter(|_| opt.render) else { return Ok(()) }; let mut most = 2; let wish = |doc: &Document, id: Id<Object>| if blur { wish(doc, id) } else { (true, true, 2) };
    for id in s.instances.iter().map(|i| i.object).chain(s.camera.iter().map(|c| c.object)) { let w = wish(&s.doc, id); if w.0 { most = most.max(w.2); } }
    let mut at: Vec<EvalScene> = Vec::with_capacity(most + 1);
    for k in 0..=most { let t = a + (b - a) * k as f32 / most as f32; if t == 0.0 { at.push(s.clone()); continue; } at.push(scene(Frame::new(doc, &EvalOptions { frame: opt.frame + t, ..*opt }, lenient)?)?.0); }
    // The same copy of the same object at each moment.
    let place = |s: &EvalScene| { let mut n: HashMap<Id<Object>, u32> = HashMap::new(); s.instances.iter().enumerate().map(|(k, i)| { let c = n.entry(i.object).or_default(); *c += 1; ((i.object, *c), k) }).collect::<HashMap<_, _>>() }; let maps: Vec<_> = at.iter().map(place).collect(); let mut n: HashMap<Id<Object>, u32> = HashMap::new();
    for i in &mut s.instances {
        let c = n.entry(i.object).or_default(); *c += 1; let (on, shape, steps) = wish(&s.doc, i.object); if !on { continue; }
        let Some(them) = (0..=steps).map(|k| { let k = k * most / steps; maps[k].get(&(i.object, *c)).map(|j| &at[k].instances[*j]) }).collect::<Option<Vec<_>>>() else { continue };
        let mut m = Motion { times: (0..=steps).map(|k| a + (b - a) * k as f32 / steps as f32).collect(), ..Default::default() };
        if them.iter().any(|x| x.matrix != i.matrix) { m.matrices = them.iter().map(|x| x.matrix).collect(); }
        let points = |x: &EvalInstance| x.strands.as_ref().map_or_else(|| x.mesh.positions.clone(), |s| s.points.clone());
        let same = |x: &EvalInstance| Arc::ptr_eq(&x.mesh, &i.mesh) && match (&x.strands, &i.strands) { (Some(a), Some(b)) => Arc::ptr_eq(a, b) || a.points == b.points, (a, b) => a.is_none() && b.is_none() } || i.strands.is_none() && x.strands.is_none() && x.mesh.positions == i.mesh.positions;
        let count = |x: &EvalInstance| x.strands.as_ref().map_or(x.mesh.positions.len(), |s| s.points.len());
        if shape && them.iter().all(|x| count(x) == count(i)) && !them.iter().all(|x| same(x)) { m.positions = them.iter().map(|x| Arc::new(points(x))).collect(); }
        if !m.matrices.is_empty() || !m.positions.is_empty() { i.more.motion = Some(Arc::new(m)); }
    }
    if let Some(c) = &mut s.camera { let (on, _, steps) = wish(&s.doc, c.object); let all: Option<Vec<Mat4>> = (0..=steps).map(|k| at[k * most / steps].camera.as_ref().map(|c| c.matrix)).collect(); if on && let Some(m) = all && m.iter().any(|x| *x != c.matrix) { c.motion = Some(Motion { times: (0..=steps).map(|k| a + (b - a) * k as f32 / steps as f32).collect(), matrices: m, ..Default::default() }); } }
    Ok(())
}
/// Keeps a scene's evaluation although those of the moments around it came after.
pub fn again(doc: &Document, opt: &EvalOptions, lenient: bool, f: &Frame) { if opt.render && span(doc).is_some() { kept::put_frame(doc, opt, lenient, f); } }

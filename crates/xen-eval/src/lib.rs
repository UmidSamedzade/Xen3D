//! Evaluates a document: animation, drivers, constraints, poses and modifiers, in dependency order.
//! `evaluate` is strict: the first thing that cannot be done is an error. `evaluate_report` does what it can and lists the rest.
// Lines hold several short statements here; loops over axes and corners index several arrays at once.
#![allow(clippy::possible_missing_else, clippy::suspicious_else_formatting, clippy::needless_range_loop, clippy::collapsible_if, clippy::type_complexity, clippy::wrong_self_convention)]
mod cache;
mod joints;
mod kept;
mod links;
mod dice;
mod motion;
mod nodes;
mod world;

pub use cache::clear as clear_cache;
use std::sync::Arc;
use world::{Frame, Made, Surfaces};
pub use joints::{check_joints, rest_drift, world_bounds, Drift, Joint};
use xen_anim::Evaluator;
pub use xen_anim::Report;
use xen_core::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EvalOptions { pub frame: f32, /// Render levels and visibility instead of the viewport's.
    pub render: bool }
impl EvalOptions {
    /// The scene's current frame, for the viewport.
    pub fn of(doc: &Document) -> Self { Self { frame: doc.scene.frame, render: false } }
}

/// The scene as renderers and exporters read it. Objects hidden from renders are included and marked;
/// without `render`, those hidden in the viewport are left out.
pub fn evaluate(doc: &Document, opt: &EvalOptions) -> Result<EvalScene> { whole(doc, opt, false).map(|r| r.0) }
/// As `evaluate`, with remarks in `Report::problems` about results that are valid but may not be what was meant, such as a bevel that its clamp made much narrower.
pub fn evaluate_noted(doc: &Document, opt: &EvalOptions) -> Result<(EvalScene, Report)> { whole(doc, opt, false) }
/// As `evaluate`, but leaves out what cannot be evaluated and says what that was.
pub fn evaluate_report(doc: &Document, opt: &EvalOptions) -> Result<(EvalScene, Report)> { whole(doc, opt, true) }
fn whole(doc: &Document, opt: &EvalOptions, lenient: bool) -> Result<(EvalScene, Report)> {
    if let Some(r) = kept::scene(doc, opt, lenient) { return Ok(r); } let own = dice::refine(doc, opt)?; let doc = own.as_ref().unwrap_or(doc); let f = Frame::new(doc, opt, lenient)?; let mut r = scene(f.clone())?; motion::fill(doc, opt, lenient, &mut r.0)?; links::fill(&mut r.0); motion::again(doc, opt, lenient, &f); kept::put_scene(doc, opt, lenient, &r); Ok(r)
}

/// One object with its modifiers, whatever its visibility.
pub fn evaluate_object(doc: &Document, id: Id<Object>, opt: &EvalOptions) -> Result<EvalInstance> { evaluate_object_noted(doc, id, opt).map(|r| r.0) }
/// As `evaluate_object`, with remarks as in `evaluate_noted`, also about the objects it depends on.
pub fn evaluate_object_noted(doc: &Document, id: Id<Object>, opt: &EvalOptions) -> Result<(EvalInstance, Report)> {
    let mut f = Frame::new(doc, opt, false)?; let o = f.object(id)?.name.clone(); let mut want = vec![id]; want.extend(f.needs(id)); let made = f.meshes(&want)?;
    let i = instance(&f, id, &made, f.matrix(id), false, hash2(hash(&o), 0) as f32 / u32::MAX as f32)?.ok_or_else(|| XenError::invalid(format!("object '{o}' has no geometry")))?; Ok((i, f.report))
}
pub fn world_matrix(doc: &Document, id: Id<Object>, frame: f32) -> Result<Mat4> { let host = Surfaces::default(); Evaluator::new(doc, frame).with_geometry(&host).world(id).map(|m| m.as_mat4()) }

/// Writes the modifier's result into the object's mesh and removes the modifier, as Blender's Apply: it acts on the
/// stored mesh, so apply the first modifier first.
pub fn apply_modifier(doc: &mut Document, id: Id<Object>, name: &str) -> Result<()> { apply_modifier_noted(doc, id, name).map(|_| ()) }
/// As `apply_modifier`, with remarks as in `evaluate_noted`.
pub fn apply_modifier_noted(doc: &mut Document, id: Id<Object>, name: &str) -> Result<Report> {
    let o = doc.objects.get(id).ok_or_else(|| XenError::not_found("the object (it was deleted)"))?; let at = format!("cannot apply modifier '{name}' of object '{}'", o.name);
    let Some(k) = o.modifiers.iter().position(|m| m.name == name) else { return Err(XenError::not_found(format!("modifier '{name}' of object '{}'; it has: {}", o.name, o.modifiers.iter().map(|m| m.name.as_str()).collect::<Vec<_>>().join(", ")))) };
    let ObjectData::Mesh(mesh) = o.data else { return Err(XenError::invalid(format!("{at}: only mesh objects can take it; convert to a mesh first"))) };
    if !o.modifiers[k].show_viewport { return Err(XenError::invalid(format!("{at}: it is switched off (show_viewport)"))); }
    let users = doc.objects.iter().filter(|x| x.1.data == ObjectData::Mesh(mesh)).count(); if users > 1 { return Err(XenError::invalid(format!("{at}: its mesh is shared by {users} objects; make it single-user first"))); }
    let stored = doc.meshes.get(mesh).ok_or_else(|| XenError::not_found("the object's mesh"))?; if stored.shape_keys.as_ref().is_some_and(|k| !k.keys.is_empty()) { return Err(XenError::invalid(format!("{at}: the mesh has shape keys; remove them first"))); }
    let (title, custom) = (stored.name.clone(), stored.custom.clone());
    let mut only = doc.clone(); if let Some(o) = only.objects.get_mut(id) { let m = o.modifiers.swap_remove(k); o.modifiers = vec![m]; }
    let mut f = Frame::new(&only, &EvalOptions { frame: doc.scene.frame, render: false }, false)?; let made = f.meshes(&[id])?.remove(&id).ok_or_else(|| XenError::invalid(at))?; let report = std::mem::take(&mut f.report); drop((f, only));
    let new = Mesh { name: title, custom, ..(*made.mesh).clone() }; if let Some(m) = doc.meshes.get_mut(mesh) { *m = Arc::new(new); } if let Some(o) = doc.objects.get_mut(id) { o.modifiers.remove(k); } Ok(report)
}

fn scene(mut f: Frame) -> Result<(EvalScene, Report)> {
    let doc = f.doc.clone(); let all: Vec<(Id<Object>, bool)> = doc.scene_objects().into_iter().filter(|(o, _)| f.render || !doc.objects.get(*o).is_some_and(|o| o.props.bool("hide_viewport"))).collect();
    // What to show: object, where, hidden, random. Instanced collections are unfolded.
    let mut shown: Vec<(Id<Object>, Mat4, bool, f32)> = vec![]; for (o, hidden) in all { unfold(&mut f, o, Mat4::IDENTITY, hidden, &mut vec![], &mut vec![], &mut shown)?; }
    let mut want: Vec<Id<Object>> = shown.iter().map(|s| s.0).collect(); for s in &shown { if f.is_hair(s.0) { want.extend(f.needs(s.0)); } } want.sort_unstable(); want.dedup(); let made = f.meshes(&want)?;
    let (mut instances, mut lights) = (Vec::with_capacity(shown.len()), vec![]);
    for (id, matrix, hidden, random) in shown {
        let o = f.object(id)?;
        if let ObjectData::Light(l) = o.data { let light = doc.lights.get(l).ok_or_else(|| XenError::not_found(format!("the light of '{}'", o.name)))?.clone(); lights.push(EvalLight { object: id, light, matrix, visibility: visibility(o), hide_render: hidden || o.props.bool("hide_render"), more: Default::default() }); continue; }
        if let Some(i) = instance(&f, id, &made, matrix, hidden, random)? { instances.push(i); }
    }
    let camera = match doc.scene.camera.and_then(|c| Some((c, doc.objects.get(c)?))) { Some((c, o)) => match o.data { ObjectData::Camera(k) => doc.cameras.get(k).map(|k| camera(&f, c, k)), _ => None }, None => None };
    Ok((EvalScene { frame: doc.scene.frame, instances, lights, camera, doc }, f.report))
}
fn unfold(f: &mut Frame, id: Id<Object>, at: Mat4, hidden: bool, inside: &mut Vec<Id<Collection>>, path: &mut Vec<(Id<Object>, u32)>, out: &mut Vec<(Id<Object>, Mat4, bool, f32)>) -> Result<()> {
    let o = f.object(id)?; let m = at * f.matrix(id); let hidden = hidden || o.props.bool("hide_render"); let random = match path.first() {
        None => hash2(hash(&o.name), 0),
        // Copies: the places in their collections, innermost first, and the outermost instancer.
        Some(top) => path.iter().rev().fold(hash(&o.name), |h, p| hash2(h, p.1)) ^ hash2(hash(&f.object(top.0)?.name), 0),
    }; out.push((id, m, hidden, random as f32 / u32::MAX as f32));
    match o.props.str("instance_type") {
        "" | "NONE" => Ok(()),
        "COLLECTION" => {
            let Some(DataRef::Collection(c)) = o.props.get("instance_collection").and_then(|v| v.as_ref()) else { return Ok(()) };
            if inside.contains(&c) { let e = format!("dependency cycle: collection '{}' instances itself through '{}'", f.doc.collections.get(c).map(|c| c.name.as_str()).unwrap_or(""), o.name); if f.lenient { f.report.cycles.push(e); return Ok(()); } return Err(XenError::invalid(e)); }
            let m = m * Mat4::from_translation(-f.doc.collections.get(c).map_or(Vec3::ZERO, |c| c.instance_offset)); inside.push(c); for (i, k) in f.members(c).into_iter().enumerate() { path.push((id, i as u32)); let r = unfold(f, k, m, hidden, inside, path, out); path.pop(); r?; } inside.pop(); Ok(())
        }
        k => { let e = XenError::unsupported(format!("object '{}': instancing on {k}", o.name)); if f.lenient { f.report.problems.push(e.to_string()); Ok(()) } else { Err(e) } }
    }
}

fn instance(f: &Frame, id: Id<Object>, made_all: &std::collections::HashMap<Id<Object>, Made>, matrix: Mat4, hidden: bool, random: f32) -> Result<Option<EvalInstance>> {
    let o = f.object(id)?; let made = made_all.get(&id).cloned(); let mut strands = None; let mut more = block::More::default();
    let mesh = match (made, o.data) {
        (Some(m), _) => m.mesh,
        (None, ObjectData::Curve(c)) => { let Some(c) = f.doc.curves.get(c) else { return Ok(None) }; if c.kind != "HAIR" { return Ok(None); } strands = Some(f.strands(id, c, made_all)?); Arc::new(Mesh { name: c.name.clone(), materials: c.materials.clone(), ..Default::default() }) }
        (None, ObjectData::Block(b)) => { let Some(b) = f.doc.blocks.get(b) else { return Ok(None) }; match &b.data { block::BlockData::Volume(g) if !g.is_empty() => more.volumes = Some(Arc::new(g.clone())), block::BlockData::Points(p) => more.points = Some(p.clone().into()), _ => return Ok(None) } Arc::new(Mesh { name: b.name.clone(), materials: b.materials.clone(), ..Default::default() }) }
        _ => return Ok(None),
    };
    let slots = mesh.materials.len().max(o.material_overrides.keys().next_back().map_or(0, |k| *k as usize + 1)); let materials: Vec<_> = (0..slots).map(|s| f.doc.slot_material(o, &mesh, s)).collect();
    if let Some(s) = &mut strands { let m = materials.first().copied().flatten(); if s.material != m { Arc::make_mut(s).material = m; } }
    Ok(Some(EvalInstance { object: id, mesh, strands, matrix, materials, visibility: visibility(o), hide_render: hidden || o.props.bool("hide_render"), random, more }))
}
fn visibility(o: &Object) -> Visibility { let on = |k: &str| o.props.bool(k); Visibility { camera: on("visible_camera"), diffuse: on("visible_diffuse"), glossy: on("visible_glossy"), transmission: on("visible_transmission"), shadow: on("visible_shadow"), volume: on("visible_volume_scatter"), holdout: on("is_holdout"), shadow_catcher: on("is_shadow_catcher") } }
fn camera(f: &Frame, id: Id<Object>, c: &Camera) -> EvalCamera {
    let matrix = f.matrix(id); let d = &c.dof;
    let focus = d.bool("use_dof").then(|| match d.object("focus_object") {
        // Distance along the view axis, not to the object itself.
        Some(o) if f.world.contains_key(&o) => { let bone = f.pose(o).and_then(|p| p.get(d.str("focus_subtarget"))).copied().unwrap_or(Mat4::IDENTITY); ((f.matrix(o) * bone).w_axis - matrix.w_axis).truncate().dot(matrix.z_axis.truncate().normalize_or_zero()).abs() }
        _ => d.f32("focus_distance"),
    });
    EvalCamera { object: id, camera: c.clone(), matrix, focus, motion: None }
}

/// Object Info's random number is made from the name, as in Cycles (measured).
fn hash(name: &str) -> u32 { name.bytes().fold(0u32, |h, c| h.wrapping_mul(37).wrapping_add(c as u32)) }
/// Bob Jenkins' lookup3 (public domain), final mix of two words.
fn hash2(x: u32, y: u32) -> u32 {
    let s = 0xdead_beefu32.wrapping_add((2 << 2) + 13); let (mut a, mut b, mut c) = (s.wrapping_add(x), s.wrapping_add(y), s);
    c ^= b; c = c.wrapping_sub(b.rotate_left(14)); a ^= c; a = a.wrapping_sub(c.rotate_left(11)); b ^= a; b = b.wrapping_sub(a.rotate_left(25)); c ^= b; c = c.wrapping_sub(b.rotate_left(16)); a ^= c; a = a.wrapping_sub(c.rotate_left(4)); b ^= a; b = b.wrapping_sub(a.rotate_left(14)); c ^= b; c.wrapping_sub(b.rotate_left(24))
}

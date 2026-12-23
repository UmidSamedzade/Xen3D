//! Evaluates a document: animation, drivers, constraints, poses and modifiers, in dependency order.
//! `evaluate` is strict: the first thing that cannot be done is an error. `evaluate_report` does what it can and lists the rest.
// Lines hold several short statements here; loops over axes and corners index several arrays at once.
#![allow(clippy::possible_missing_else, clippy::suspicious_else_formatting, clippy::needless_range_loop, clippy::collapsible_if, clippy::type_complexity, clippy::wrong_self_convention, clippy::too_many_arguments)]
mod blocks;
mod cache;
mod joints;
pub mod geo;
#[cfg(feature = "sim")]
mod paint;
mod kept;
mod links;
mod dice;
mod motion;
mod metaball;
#[cfg(feature = "sim")]
mod bodies;
#[cfg(feature = "sim")]
mod fields;
#[cfg(feature = "sim")]
mod fluid;
#[cfg(feature = "sim")]
pub use fluid::{cells, fluid};
#[cfg(feature = "sim")]
mod parts;
#[cfg(feature = "sim")]
mod psys;
#[cfg(feature = "sim")]
pub use psys::{hairs, particles, sown, Cloud, Sown};
#[cfg(feature = "sim")]
pub mod sim;
#[cfg(not(feature = "sim"))]
mod off;
#[cfg(not(feature = "sim"))]
pub(crate) use off::{fluid, psys, sim};
mod volumes;
mod world;

pub use cache::clear as clear_cache;
use std::sync::Arc;
pub use world::Surfaces;
use world::{Frame, Made};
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
/// What an object's modifiers leave of its shape, also for lattices, whose points come as a mesh of vertices.
pub fn evaluate_shape(doc: &Document, id: Id<Object>, opt: &EvalOptions) -> Result<Arc<Mesh>> { let mut f = Frame::new(doc, opt, false)?; f.meshes(&[id])?.remove(&id).map(|m| m.mesh).ok_or_else(|| XenError::invalid(format!("object '{}' has no shape", doc.objects.get(id).map_or("", |o| &o.name)))) }
pub fn world_matrix(doc: &Document, id: Id<Object>, frame: f32) -> Result<Mat4> { let host = Surfaces::default(); Evaluator::new(doc, frame).with_geometry(&host).world(id).map(|m| m.as_mat4()) }

/// Writes the modifier's result into the object's mesh and removes the modifier, as Blender's Apply: it acts on the
/// stored mesh, so apply the first modifier first.
pub fn apply_modifier(doc: &mut Document, id: Id<Object>, name: &str) -> Result<()> { apply_modifier_noted(doc, id, name).map(|_| ()) }
/// As `apply_modifier`, with remarks as in `evaluate_noted`.
pub fn apply_modifier_noted(doc: &mut Document, id: Id<Object>, name: &str) -> Result<Report> {
    let o = doc.objects.get(id).ok_or_else(|| XenError::not_found("the object (it was deleted)"))?; let at = format!("cannot apply modifier '{name}' of object '{}'", o.name);
    let Some(k) = o.modifiers.iter().position(|m| m.name == name) else { return Err(XenError::not_found(format!("modifier '{name}' of object '{}'; it has: {}", o.name, o.modifiers.iter().map(|m| m.name.as_str()).collect::<Vec<_>>().join(", ")))) };
    if o.modifiers[k].kind == "NODES" && o.modifiers[k].node_group.is_none() { return Err(XenError::invalid(format!("{at}: it has no node group"))); } let ObjectData::Mesh(mesh) = o.data else { return Err(XenError::invalid(format!("{at}: only mesh objects can take it; convert to a mesh first"))) };
    if !o.modifiers[k].show_viewport { return Err(XenError::invalid(format!("{at}: it is switched off (show_viewport)"))); }
    let users = doc.objects.iter().filter(|x| x.1.data == ObjectData::Mesh(mesh)).count(); if users > 1 { return Err(XenError::invalid(format!("{at}: its mesh is shared by {users} objects; make it single-user first"))); }
    let stored = doc.meshes.get(mesh).ok_or_else(|| XenError::not_found("the object's mesh"))?; if stored.shape_keys.as_ref().is_some_and(|k| !k.keys.is_empty()) { return Err(XenError::invalid(format!("{at}: the mesh has shape keys; remove them first"))); }
    let (title, custom) = (stored.name.clone(), stored.custom.clone());
    let mut only = doc.clone(); if let Some(o) = only.objects.get_mut(id) { let m = o.modifiers.swap_remove(k); o.modifiers = vec![m]; }
    let mut f = Frame::new(&only, &EvalOptions { frame: doc.scene.frame, render: false }, false)?; let made = f.meshes(&[id])?.remove(&id).ok_or_else(|| XenError::invalid(at))?; if f.rests.get(id).is_some_and(|g| g.mesh.is_none()) { return Err(XenError::invalid("cannot apply the modifier: its nodes give no mesh (Realize Instances may help)")); } let report = std::mem::take(&mut f.report); drop((f, only));
    let new = Mesh { name: title, custom, ..(*made.mesh).clone() }; if let Some(m) = doc.meshes.get_mut(mesh) { *m = Arc::new(new); } if let Some(o) = doc.objects.get_mut(id) { o.modifiers.remove(k); } Ok(report)
}

/// One thing shown: an object in its own place (no path) or a copy, with the instancers around it and its number in each, outermost first.
#[derive(Clone, Debug)]
pub struct Shown { pub object: Id<Object>, pub matrix: Mat4, pub hidden: bool, pub random: f32, pub path: Vec<(Id<Object>, u32)> }
/// Everything a scene shows, copies made by instancing included.
pub fn shown(doc: &Document, opt: &EvalOptions) -> Result<(Vec<Shown>, Report)> { let mut f = Frame::new(doc, opt, true)?; let v = all_shown(&mut f)?; Ok((v, f.report)) }
fn all_shown(f: &mut Frame) -> Result<Vec<Shown>> {
    let doc = f.doc.clone(); let all: Vec<(Id<Object>, bool)> = doc.scene_objects().into_iter().filter(|(o, _)| f.render || !doc.objects.get(*o).is_some_and(|o| o.props.bool("hide_viewport"))).collect();
    let mut shown = vec![]; for (o, hidden) in all { let m = f.matrix(o); unfold(f, o, Mat4::IDENTITY, m, hidden, &mut vec![], &mut vec![], &mut shown)?; } Ok(shown)
}
fn scene(mut f: Frame) -> Result<(EvalScene, Report)> {
    let doc = f.doc.clone(); let mut shown = all_shown(&mut f)?;
    let mut want: Vec<Id<Object>> = shown.iter().map(|s| s.object).collect(); want.sort_unstable(); want.dedup(); let made = f.meshes(&want)?;
    // An object whose nodes make copies shows those instead of the ones on its vertices or faces.
    shown.retain(|s| !s.path.iter().any(|p| doc.objects.get(p.0).is_some_and(|o| matches!(o.props.str("instance_type"), "VERTS" | "FACES")) && f.rests.get(p.0).is_some_and(|g| g.inst.as_ref().is_some_and(|i| !i.is_empty()))));
    let (mut instances, mut lights) = (Vec::with_capacity(shown.len()), vec![]);
    for Shown { object: id, matrix, hidden, random, .. } in shown {
        let o = f.object(id)?;
        if let ObjectData::Light(l) = o.data { let light = doc.lights.get(l).ok_or_else(|| XenError::not_found(format!("the light of '{}'", o.name)))?.clone(); lights.push(EvalLight { object: id, light, matrix, visibility: visibility(o), hide_render: hidden || o.props.bool("hide_render"), more: Default::default() }); continue; }
        let sown = !o.particles.is_empty(); if let Some(i) = instance(&f, id, &made, matrix, hidden, random)? && !(sown && !o.props.bool(if f.render { "show_instancer_for_render" } else { "show_instancer_for_viewport" })) { instances.push(i); }
        if sown { psys::show(&mut f, id, matrix, hidden, &made, &mut instances)?; }
        geo::expand(&f, id, &made, matrix, hidden, random, &mut instances, &mut lights)?;
    }
    let camera = match doc.scene.camera.and_then(|c| Some((c, doc.objects.get(c)?))) { Some((c, o)) => match o.data { ObjectData::Camera(k) => doc.cameras.get(k).map(|k| camera(&f, c, k)), _ => None }, None => None };
    Ok((EvalScene { frame: doc.scene.frame, instances, lights, camera, doc }, f.report))
}
/// `at` takes the scene to where the copies stand, `m` is where this object goes.
#[allow(clippy::too_many_arguments)]
fn unfold(f: &mut Frame, id: Id<Object>, at: Mat4, m: Mat4, hidden: bool, inside: &mut Vec<Id<Collection>>, path: &mut Vec<(Id<Object>, u32)>, out: &mut Vec<Shown>) -> Result<()> {
    let o = f.object(id)?; let hidden = hidden || o.props.bool("hide_render"); let on = |o: &Object| matches!(o.props.str("instance_type"), "VERTS" | "FACES"); let random = match path.first() {
        None => hash2(hash(&o.name), 0),
        // Copies: the places in their collections, innermost first, and the outermost instancer.
        Some(top) => path.iter().rev().fold(hash(&o.name), |h, p| hash2(h, p.1)) ^ hash2(hash(&f.object(top.0)?.name), 0),
    };
    // What stands on vertices or faces is not rendered in its own place too; an instancer shows itself only if told to.
    let stand_in = f.render && o.parent.is_some_and(|p| path.last().is_none_or(|l| l.0 != p) && f.doc.objects.get(p).is_some_and(on)); let kind = o.props.str("instance_type"); let itself = matches!(kind, "" | "NONE") || o.props.bool(if f.render { "show_instancer_for_render" } else { "show_instancer_for_viewport" });
    if f.render || itself { out.push(Shown { object: id, matrix: m, hidden: hidden || stand_in || !itself, random: random as f32 / u32::MAX as f32, path: path.clone() }); }
    match o.props.str("instance_type") {
        "" | "NONE" => Ok(()),
        "COLLECTION" => {
            let Some(DataRef::Collection(c)) = o.props.get("instance_collection").and_then(|v| v.as_ref()) else { return Ok(()) };
            if inside.contains(&c) { let e = format!("dependency cycle: collection '{}' instances itself through '{}'", f.doc.collections.get(c).map(|c| c.name.as_str()).unwrap_or(""), o.name); if f.lenient { f.report.cycles.push(e); return Ok(()); } return Err(XenError::invalid(e)); }
            let m = m * Mat4::from_translation(-f.doc.collections.get(c).map_or(Vec3::ZERO, |c| c.instance_offset)); inside.push(c); for (i, k) in f.members(c).into_iter().enumerate() { path.push((id, i as u32)); let r = { let w = m * f.matrix(k); unfold(f, k, m, w, hidden, inside, path, out) }; path.pop(); r?; } inside.pop(); Ok(())
        }
        "VERTS" | "FACES" => {
            let faces = kind == "FACES"; let turn = o.props.bool("use_instance_vertices_rotation"); let size = o.props.bool("use_instance_faces_scale").then(|| o.props.f32("instance_faces_scale")); let mut kids: Vec<Id<Object>> = f.doc.scene_objects().into_iter().map(|k| k.0).chain(inside.last().map(|c| f.members(*c)).unwrap_or_default()).filter(|k| f.doc.objects.get(*k).is_some_and(|k| k.parent == Some(id))).collect(); kids.sort_unstable(); kids.dedup(); if kids.is_empty() || !f.has_mesh(id) { return Ok(()); }
            let Some(made) = f.meshes(&[id])?.remove(&id) else { return Ok(()) }; let mesh = made.mesh; if path.len() > 7 { return Err(XenError::invalid("instances nested more than 8 deep")); }
            // A face's frame: x along its first edge, z along the normal.
            let places: Vec<(Vec3, Mat3)> = if faces { let n = mesh.face_normals(); (0..mesh.faces_len()).map(|i| { let v = mesh.face_verts(i); let p = |k: usize| mesh.positions[v[k] as usize]; let c = v.iter().map(|i| mesh.positions[*i as usize]).sum::<Vec3>() / v.len() as f32; let e = p(1) - p(0); let x = (e - n[i] * e.dot(n[i])).normalize_or(n[i].any_orthonormal_vector()); (c, Mat3::from_cols(x, n[i].cross(x), n[i]) * size.map_or(1.0, |s| s * (mesh.face_area(i) as f32).sqrt())) }).collect() } else { mesh.positions.iter().map(|p| (*p, Mat3::IDENTITY)).collect() }; let normals = if turn && !faces { mesh.vertex_normals() } else { vec![] };
            for k in kids {
                let w = at * f.matrix(k); let w3 = Mat3::from_mat4(w); let rel = m.inverse().transform_point3(w.w_axis.truncate()); let c = f.object(k)?; let (track, up) = (axis(c.props.str("track_axis")), axis(c.props.str("up_axis")) % 3); let own = f.matrix(k).inverse();
                for (i, (p, r)) in places.iter().enumerate() { let (q, r) = if faces { (m.transform_point3(*p + rel), *r) } else { (w.w_axis.truncate() + m.transform_vector3(*p), normals.get(i).map_or(*r, |n| track_to(*n, track, up))) }; let x = Mat4::from_mat3_translation(w3 * r, q); path.push((id, i as u32)); let done = unfold(f, k, x * own, x, hidden, inside, path, out); path.pop(); done?; }
            } Ok(())
        }
        k => { let e = XenError::unsupported(format!("object '{}': instancing on {k}", o.name)); if f.lenient { f.report.problems.push(e.to_string()); Ok(()) } else { Err(e) } }
    }
}

fn axis(s: &str) -> usize { ["POS_X", "POS_Y", "POS_Z", "NEG_X", "NEG_Y", "NEG_Z"].iter().position(|a| *a == s).unwrap_or(match s { "X" => 0, "Y" => 1, _ => 2 }) }
/// Turns the axis `track` (3 to 5: its negative) towards `dir` and keeps `up` as high as it can be. Straight up or down: the directions Blender settles on, measured.
fn track_to(dir: Vec3, track: usize, up: usize) -> Mat3 {
    let Some(d) = dir.try_normalize() else { return Mat3::IDENTITY }; let axis = track % 3; let sign = if track > 2 { -1.0 } else { 1.0 }; let mut local = Vec3::ZERO; local[axis] = sign; if axis == up { return Mat3::from_quat(Quat::from_rotation_arc(local, d)); }
    let mut u = Vec3::Z - d * d.z; if u.length() < 1e-7 { let plus = (sign > 0.0) != (d.z > 0.0); let s = |p: bool| if p { 1.0 } else { -1.0 }; u = match (axis, up) { (0, _) => Vec3::X * s(plus), (1, _) => Vec3::Y * s(plus), (_, 0) => if plus { Vec3::Y } else { -Vec3::X }, _ => Vec3::Y * s(plus || sign < 0.0) }; }
    let u = u.normalize_or(Vec3::Z); let t = d * sign; let mut c = [Vec3::ZERO; 3]; c[axis] = t; c[up] = u; c[3 - axis - up] = if (axis + 1) % 3 == up { t.cross(u) } else { u.cross(t) }; Mat3::from_cols_array_2d(&c.map(|c| c.to_array()))
}
fn instance(f: &Frame, id: Id<Object>, made_all: &std::collections::HashMap<Id<Object>, Made>, matrix: Mat4, hidden: bool, random: f32) -> Result<Option<EvalInstance>> {
    let o = f.object(id)?; let made = made_all.get(&id).cloned(); let mut strands = made.as_ref().filter(|_| f.is_hair(id)).map(|m| geo::hair_strands(f, id, m)); let mut more = More::default();
    let mesh = match (made, o.data) {
        (Some(_), ObjectData::Block(b)) if f.doc.blocks.get(b).is_some_and(|b| b.kind == "Lattice") => return Ok(None),
        (Some(m), ObjectData::Block(b)) if f.doc.blocks.get(b).is_some_and(|b| b.kind == "PointCloud") && m.mesh.faces_len() == 0 && f.rests.get(id).is_none() => { more.points = Some(m.mesh.clone()); Arc::new(Mesh { name: m.mesh.name.clone(), materials: f.doc.blocks.get(b).map(|b| b.materials.clone()).unwrap_or_default(), face_offsets: vec![0], ..Default::default() }) }
        // What nodes made besides a mesh is shown by itself.
        (Some(m), _) => { if f.rests.get(id).is_none() { more.volumes = m.volumes.clone(); } m.mesh }
        (None, ObjectData::Block(b)) => { let Some(b) = f.doc.blocks.get(b) else { return Ok(None) }; match &b.data { block::BlockData::Volume(g) if !g.is_empty() => more.volumes = Some(Arc::new(g.clone())), block::BlockData::Points(p) => more.points = Some(p.clone().into()), _ => return Ok(None) } Arc::new(Mesh { name: b.name.clone(), materials: b.materials.clone(), ..Default::default() }) }
        _ => return Ok(None),
    };
    let slots = mesh.materials.len().max(o.material_overrides.keys().next_back().map_or(0, |k| *k as usize + 1)); let materials: Vec<_> = (0..slots).map(|s| f.doc.slot_material(o, &mesh, s)).collect();
    if let Some(s) = &mut strands { let m = materials.first().copied().flatten(); if s.material != m { Arc::make_mut(s).material = m; } }
    if let Some(v) = fluid::volumes(f, id) { more.volumes = Some(v); }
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

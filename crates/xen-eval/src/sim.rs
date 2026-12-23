//! Simulations of a document: which there are, when they take a step, what they are given and where their results go.
//! As in Blender a simulation goes on only when frames are visited one after the other from its first; what it has been through stays, and beyond that its last state is shown.
use crate::{cache, fields::{fields, pushers, shapes}, kept, psys::{self, Cloud, System}, world::{Frame, Made}, EvalOptions};
use std::{collections::{BTreeMap, HashMap}, path::PathBuf, sync::{Arc, Mutex, MutexGuard}};
use xen_core::{sim::{group, Places}, *};
use xen_sim::{cache::{Frames, Snap}, cloth::{self, Cloth}, contact::Surface, force::{self, Field, Who}, hair::Guides, particles::{Particles, Rules, World}, soft::Soft};

pub const KINDS: [&str; 5] = ["CLOTH", "SOFT_BODY", "FLUID", "DYNAMIC_PAINT", "PARTICLE_SYSTEM"];
/// The first and last frame of a cache.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Range { pub start: i32, pub end: i32 }
impl Range { pub(crate) fn of(b: &PropBag) -> Self { Self { start: b.i32("frame_start"), end: b.i32("frame_end") } } }

pub(crate) enum Live { Cloth(Box<Cloth>), Soft(Box<Soft>), Dust(Box<Particles>), Fluid(Box<crate::fluid::Tank>), Paint(Box<crate::paint::Paint>) }
/// One simulation of an object: a modifier or particle system.
pub(crate) struct Track { pub frames: Frames, pub live: Option<Live>, /// The frame `live` is at.
    pub at: i32, pub range: Range, pub baked: bool, /// The document when it started.
    inputs: Vec<u64>, pub solids: BTreeMap<Id<Object>, Surface>, /// Its last result, for what depends on it the other way round.
    pub shape: Option<(Arc<Mesh>, Mat4)> }
#[derive(Default)]
pub(crate) struct Store { tracks: HashMap<(Id<Object>, String), Arc<Mutex<Track>>>, pub bodies: Option<crate::bodies::Bodies> }

fn stamps(d: &Document) -> Vec<u64> { vec![d.objects.stamp(), d.meshes.stamp(), d.curves.stamp(), d.collections.stamp(), d.actions.stamp(), d.armatures.stamp(), d.blocks.stamp(), d.node_groups.stamp()] }
pub(crate) fn with<T>(d: &Document, f: impl FnOnce(&mut Store) -> T) -> T { let mut g = d.sims.store(); let b = g.get_or_insert_with(|| Box::new(Store::default())); if !b.is::<Store>() { *b = Box::new(Store::default()); } match b.downcast_mut::<Store>() { Some(s) => f(s), None => f(&mut Store::default()) } }
pub(crate) fn lock(t: &Mutex<Track>) -> MutexGuard<'_, Track> { t.lock().unwrap_or_else(|e| e.into_inner()) }
pub(crate) fn is_sim(m: &Modifier) -> bool { KINDS.contains(&m.kind.as_str()) }

/// Where caches lie: beside the document, or in a folder of this process while it has no file.
pub(crate) fn folder(d: &Document) -> (PathBuf, bool) {
    match d.filepath.as_ref().and_then(|p| Some(p.parent()?.join(format!("blendcache_{}", p.file_stem()?.to_str()?)))) { Some(p) => (p, false), None => (std::env::temp_dir().join(format!("xen3d_sim_{}", std::process::id())), true) }
}
fn file_name(object: &str, what: &str) -> String { format!("{object}_{what}").chars().map(|c| if c.is_alphanumeric() || c == '-' { c } else { '_' }).collect() }
/// An object's modifiers of a kind, in order.
pub(crate) fn of_kind<'a>(o: &'a Object, kind: &'a str) -> impl Iterator<Item = &'a Modifier> + 'a { o.modifiers.iter().filter(move |m| m.kind == kind) }
/// The cache settings of a modifier.
pub(crate) fn cache_of<'a>(o: &'a Object, m: &'a Modifier) -> std::borrow::Cow<'a, PropBag> { match m.kind.as_str() {
    "PARTICLE_SYSTEM" => std::borrow::Cow::Owned(of_kind(o, "PARTICLE_SYSTEM").position(|x| x.name == m.name).and_then(|i| o.particles.get(i)).map_or_else(|| PropBag::new("types/PointCache"), |p| xen_core::sim::dotted(&p.props, "point_cache", "types/PointCache"))),
    "SOFT_BODY" => group(&o.nested, "", "soft_body.point_cache"), "FLUID" => std::borrow::Cow::Owned(crate::fluid::cache_bag(m)), "DYNAMIC_PAINT" => std::borrow::Cow::Owned(crate::paint::cache_bag(m)), _ => group(&m.nested, &m.kind, "point_cache") } }

/// Goes on to the document's frame: simulations that begin here are set back, those one frame behind take a step. Gives what went wrong. Costs nothing where nothing is simulated.
pub fn visit(doc: &Document, frame: f32) -> Result<Vec<String>> {
    if !doc.simulates() || frame.fract() != 0.0 { return Ok(vec![]); } let f = frame as i32; let now = stamps(doc); let mut said = vec![];
    if let Err(e) = crate::bodies::visit(doc, f, &now) { said.push(e.to_string()); }
    let mut due: Vec<Id<Object>> = vec![];
    for (id, o) in doc.objects.iter() { for (key, range) in sims_of(doc, o) {
        let Some(t) = with(doc, |s| s.tracks.get(&(id, key.clone())).cloned()) else { if f == range.start || stored(doc, o, &key) { due.push(id); } continue }; let mut t = lock(&t); if t.baked { continue; } t.range = range;
        if f == range.start { if t.inputs != now { t.frames.clear(); t.live = None; t.at = i32::MIN; t.solids.clear(); t.shape = None; due.push(id); } } else if f == t.at.saturating_add(1) && f <= range.end && !t.frames.has(f) { due.push(id); }
    } }
    due.dedup(); if due.is_empty() { return Ok(said); } doc.sims.touch();
    let r = Frame::new(doc, &EvalOptions { frame, render: false }, true).and_then(|mut w| { w.step = Some(f); w.meshes(&due)?; Ok(w.report) }); doc.sims.touch(); let r = r?; said.extend(r.problems); said.extend(r.cycles); Ok(said)
}
/// Whether a modifier is the one that simulates: not what only pours into a fluid or brushes a canvas.
fn runs(m: &Modifier) -> bool { match m.kind.as_str() { "FLUID" => m.props.str("fluid_type") == "DOMAIN", "DYNAMIC_PAINT" => crate::paint::is_canvas(m), _ => true } }
/// Names and frame ranges of what an object simulates.
fn sims_of(d: &Document, o: &Object) -> Vec<(String, Range)> { o.modifiers.iter().filter(|m| is_sim(m) && m.show_viewport && runs(m) && !(m.kind == "PARTICLE_SYSTEM" && psys::system(d, o, &m.name).is_none_or(|s| psys::still(&s)))).map(|m| (m.name.clone(), Range::of(&cache_of(o, m)))).collect() }
/// Whether it may have frames on disk from before.
fn stored(d: &Document, o: &Object, key: &str) -> bool { d.filepath.is_some() && o.modifiers.iter().find(|m| m.name == key).is_some_and(|m| { let c = cache_of(o, m); c.bool("is_baked") || c.bool("use_disk_cache") }) }

/// The track of a simulation, made if need be.
pub(crate) fn track(f: &Frame, id: Id<Object>, key: &str, c: &PropBag) -> Arc<Mutex<Track>> {
    let name = f.doc.objects.get(id).map(|o| o.name.clone()).unwrap_or_default(); with(&f.doc, |s| s.tracks.entry((id, key.into())).or_insert_with(|| {
        let (dir, scratch) = folder(&f.doc); let keep = c.bool("use_disk_cache") && !scratch; let mut frames = Frames::new(&file_name(&name, key), Some(dir), keep, scratch); let baked = c.bool("is_baked"); if (baked || keep) && !scratch { frames.keep = true; frames.find(); } let baked = baked && !frames.is_empty();
        Arc::new(Mutex::new(Track { at: if baked { frames.last().unwrap_or(i32::MIN) } else { i32::MIN }, frames, live: None, range: Range::of(c), baked, inputs: vec![], solids: BTreeMap::new(), shape: None }))
    }).clone())
}

/// What a simulated modifier makes of the mesh it is given. None: it leaves it as it is.
pub(crate) fn modifier(f: &Frame, id: Id<Object>, m: &Modifier, now: &Made, done: &HashMap<Id<Object>, Made>) -> Result<Option<Made>> {
    let o = f.object(id)?; if !runs(m) { return Ok(None); } let c = cache_of(o, m).into_owned(); let t = track(f, id, &m.name, &c); let mut t = lock(&t); let t = &mut *t; let own = f.matrix(id); let range = Range::of(&c); if m.kind == "PARTICLE_SYSTEM" { return dust(f, id, m, t, now, own, range, done).map(|_| None); }
    if matches!(m.kind.as_str(), "FLUID" | "DYNAMIC_PAINT") {
        let step = if m.kind == "FLUID" { crate::fluid::step } else { crate::paint::step };
        t.shape = Some((now.mesh.clone(), own)); if let Some(at) = f.step && !t.baked { if at == range.start && t.at != at { t.at = at; t.range = range; t.inputs = stamps(&f.doc); t.live = None; t.frames.clear(); step(f, id, m, t, now, own, at, done)?; } else if at == t.at.saturating_add(1) && at <= range.end && t.live.is_some() { step(f, id, m, t, now, own, at, done)?; } }
        return if m.kind == "FLUID" { crate::fluid::mesh(t, f.frame(), now) } else { crate::paint::mesh(t, m, f.frame(), now) };
    }
    if let Some(at) = f.step && !t.baked {
        if at == range.start && t.at != at { t.at = at; t.inputs = stamps(&f.doc); t.live = None; t.frames.clear(); solids(f, id, m, t, done); t.shape = Some((now.mesh.clone(), own)); t.live = Some(begin(f, o, m, now, own)?); }
        else if at == t.at.saturating_add(1) && at <= range.end && t.live.is_some() {
            let hit = solids(f, id, m, t, done); let push = fields(f, id, &weights(&f.doc, o, m), done)?; let to: Vec<Vec3> = now.mesh.positions.iter().map(|p| own.transform_point3(*p)).collect();
            if let Err(e) = go(f, o, m, t, &to, &hit, &now.mesh, &push) { t.live = None; return Err(e); } let pos: &[Vec3] = match &t.live { Some(Live::Cloth(c)) => &c.fabric.pos, Some(Live::Soft(s)) => &s.fabric.pos, _ => &[] }; t.frames.put(at, Snap::default().with_vec3("pos", pos))?; t.at = at;
        }
    }
    if !matches!(m.kind.as_str(), "CLOTH" | "SOFT_BODY") { return Ok(None); }
    let Some(pos) = points(t, f.frame())? else { return Ok(None) }; if pos.len() != now.mesh.verts_len() { return Err(XenError::invalid(format!("its cache is of {} vertices and the mesh has {}; free the cache or go back to frame {}", pos.len(), now.mesh.verts_len(), range.start))); }
    let inv = own.as_dmat4().inverse(); let mut mesh = (*now.mesh).clone(); mesh.positions = pos.iter().map(|p| inv.transform_point3(p.as_dvec3()).as_vec3()).collect(); let mesh = Arc::new(mesh); t.shape = Some((mesh.clone(), own)); Ok(Some(Made { key: cache::name(&mesh), mesh, volumes: None }))
}
/// Points at a frame, between two mixed. None: nothing is known that early.
fn points(t: &Track, frame: f32) -> Result<Option<Vec<Vec3>>> {
    let a = frame.floor() as i32; let Some(k) = t.frames.before(a) else { return Ok(None) }; if a < t.range.start { return Ok(None); } let Some(s) = t.frames.get(k)? else { return Ok(None) }; let p = s.vec3s("pos");
    if k == a && frame.fract() > 0.0 && let Some(n) = t.frames.get(a + 1)? { let q = n.vec3s("pos"); if q.len() == p.len() { return Ok(Some(p.iter().zip(q).map(|(a, b)| a.lerp(*b, frame.fract())).collect())); } } Ok(Some(p.to_vec()))
}
fn begin(f: &Frame, o: &Object, m: &Modifier, now: &Made, own: Mat4) -> Result<Live> {
    Ok(match m.kind.as_str() {
        "CLOTH" => { let s = group(&m.nested, "CLOTH", "settings"); let hit = group(&m.nested, "CLOTH", "collision_settings"); let key = s.str("rest_shape_key"); let rest = match o.data { ObjectData::Mesh(i) if !key.is_empty() => f.doc.meshes.get(i).and_then(|m| m.shape_keys.as_ref()?.keys.iter().find(|k| k.name == key).map(|k| k.positions.clone())), _ => None }; Live::Cloth(Box::new(Cloth::new(&now.mesh, rest.as_deref(), own, &s, &hit)?)) }
        "SOFT_BODY" => Live::Soft(Box::new(Soft::new(&now.mesh, own, &group(&o.nested, "", "soft_body"))?)),
        k => return Err(XenError::unsupported(format!("the {k} simulation"))),
    })
}
pub(crate) fn gravity(d: &Document, weights: &PropBag) -> Vec3 { let s = d.scene.get("Scene"); if !s.bool("use_gravity") { return Vec3::ZERO; } Vec3::from_array(s.floats("gravity")) * weights.f32("gravity") * weights.f32("all").min(1.0) }
#[allow(clippy::too_many_arguments)]
fn go(f: &Frame, o: &Object, m: &Modifier, t: &mut Track, to: &[Vec3], hit: &[Surface], mesh: &Mesh, push: &[Field]) -> Result<()> {
    use rayon::prelude::*; let w = weights(&f.doc, o, m); let r = f.doc.scene.get("RenderSettings"); let fps = (r.f32("fps") / r.f32("fps_base").max(1e-6)).max(1e-3); let g = gravity(&f.doc, &w); let who = Who { time: f.frame() / fps, ..Default::default() };
    match &mut t.live {
        Some(Live::Cloth(c)) => { let s = group(&m.nested, "CLOTH", "settings"); let tris = if push.is_empty() { vec![] } else { cloth::triangles(mesh) };
            // Fields act on surface: each vertex carries a third of the triangles around it.
            let mut feel = |p: &[Vec3], v: &[Vec3], out: &mut [Vec3]| { if push.is_empty() { return; } let mut area = vec![0f32; p.len()]; for t in &tris { let [a, b, c] = t.map(|i| p[i as usize]); let x = (b - a).cross(c - a).length() / 6.0; for i in t { area[*i as usize] += x; } } out.par_iter_mut().enumerate().with_min_len(256).for_each(|(i, o)| *o += force::sum(push, u32::MAX, p[i], v[i] * fps, &who) * (area[i] * 0.02 / fps)); };
            c.frame(to, &s, g, &mut feel, hit) }
        Some(Live::Soft(b)) => { let s = group(&o.nested, "", "soft_body");
            // Blender's soft bodies go against fields, not along.
            let mut feel = |p: &[Vec3], v: &[Vec3], out: &mut [Vec3]| { if !push.is_empty() { out.par_iter_mut().enumerate().with_min_len(256).for_each(|(i, o)| *o -= force::sum(push, u32::MAX, p[i], v[i] * fps, &who) * (0.01 / fps)); } };
            b.frame(to, &s, g, &mut feel, hit) }
        _ => Ok(()),
    }
}
/// A particle system at a frame: keeps where it sits, and takes its step.
#[allow(clippy::too_many_arguments)]
fn dust(f: &Frame, id: Id<Object>, m: &Modifier, t: &mut Track, now: &Made, own: Mat4, range: Range, done: &HashMap<Id<Object>, Made>) -> Result<()> {
    t.shape = Some((now.mesh.clone(), own)); let o = f.object(id)?; let Some(s) = psys::system(&f.doc, o, &m.name) else { return Ok(()) }; if psys::still(&s) { return Ok(()); } let Some(at) = f.step else { return Ok(()) }; if t.baked { return Ok(()); }
    let keep = |t: &mut Track, p: &Particles, at: i32| -> Result<()> { let mut s = Snap::default().with_vec3("pos", &p.pos).with_vec3("vel", &p.vel); if !t.solids.is_empty() { s = s.with("die", p.die.clone()); } if !p.rot.is_empty() { s = s.with("rot", bytemuck::cast_slice(&p.rot).to_vec()); } if !p.spin.is_empty() { s = s.with_vec3("spin", &p.spin); } if at == t.range.start { s = s.with("root", p.roots.iter().flat_map(|r| [f32::from_bits(r.tri), r.at[0], r.at[1], r.depth]).collect()); } t.frames.put(at, s) };
    if at == range.start && t.at != at { let r = psys::rules(f, &s)?; t.at = at; t.range = range; t.inputs = stamps(&f.doc); t.frames.clear(); let p = Particles::new(psys::emitter(&now.mesh, own), &r, &psys::density(&now.mesh, &s), at as f32); keep(t, &p, at)?; solids(f, id, m, t, done); t.live = Some(Live::Dust(Box::new(p))); }
    else if at == t.at.saturating_add(1) && at <= range.end && matches!(t.live, Some(Live::Dust(_))) {
        let r = psys::rules(f, &s)?; let hit: Vec<_> = { solids(f, id, m, t, done); t.solids.iter().filter_map(|(i, s)| Some((s.clone(), psys::hit(&group(&f.doc.objects.get(*i)?.nested, "", "collision"))))).collect() }; let w = weights(&f.doc, o, m); let push = fields(f, id, &w, done)?; let world = World { gravity: gravity(&f.doc, &w), fields: &push, solids: &hit };
        let Some(Live::Dust(mut p)) = t.live.take() else { return Ok(()) }; p.step(psys::emitter(&now.mesh, own), &r, &world); keep(t, &p, at)?; t.live = Some(Live::Dust(p)); t.at = at;
    } Ok(())
}
fn name_of(o: &Object, index: usize) -> Option<&str> { of_kind(o, "PARTICLE_SYSTEM").nth(index).map(|m| m.name.as_str()) }
pub(crate) fn at_track<T>(f: &Frame, id: Id<Object>, name: &str, g: impl FnOnce(&mut Track) -> Option<T>) -> Option<T> { let t = with(&f.doc, |s| s.tracks.get(&(id, name.to_string())).cloned())?; let mut t = lock(&t); g(&mut t) }
/// Where the living particles of a system are; None where it is being worked on, as when two push each other.
pub(crate) fn alive(f: &Frame, id: Id<Object>, name: &str) -> Option<Vec<Vec3>> {
    let s = psys::system(&f.doc, f.doc.objects.get(id)?, name)?; let r = psys::rules(f, &s).ok()?; let t = with(&f.doc, |s| s.tracks.get(&(id, name.to_string())).cloned())?; let t = t.try_lock().ok()?; let at = f.frame(); let k = t.frames.before(at.floor() as i32)?; let s = t.frames.get(k).ok()??; let (p, die) = (s.vec3s("pos"), s.f32s("die")); let n = p.len(); Some((0..n).filter(|i| r.birth(*i, n) <= at && die.get(*i).is_none_or(|d| *d > at)).map(|i| p[i]).collect())
}
/// The mesh a system sits on as it was last evaluated.
pub(crate) fn seat(f: &Frame, id: Id<Object>, name: &str) -> Option<(Arc<Mesh>, Mat4)> { at_track(f, id, name, |t| t.shape.clone()) }
/// The particles of a system at the frame, mixed between two where it lies between.
pub(crate) fn cloud_frames(f: &Frame, id: Id<Object>, index: usize) -> Option<Cloud> {
    let o = f.doc.objects.get(id)?; let name = name_of(o, index)?; let s = psys::system(&f.doc, o, name)?; let rules = Arc::new(psys::rules(f, &s).ok()?); let at = f.frame();
    if let Some(k) = psys::of_fluid(&s) { let (m, _) = crate::fluid::domain(o)?; let s = crate::fluid::held(f, id, &m.name)?; let own = f.matrix(id); let pos: Vec<Vec3> = s.vec3s(k).iter().map(|p| own.transform_point3(*p)).collect(); let turn = Mat3::from_cols(own.x_axis.truncate().normalize_or(Vec3::X), own.y_axis.truncate().normalize_or(Vec3::Y), own.z_axis.truncate().normalize_or(Vec3::Z)); let vel = s.vec3s(&format!("{k}_v")).iter().map(|v| turn * *v).collect(); let n = pos.len(); let mut r = (*rules).clone(); (r.start, r.end) = (f32::MIN, f32::MIN); return Some(Cloud { rules: Arc::new(r), count: n, frame: at, pos, vel, rot: vec![], spin: vec![], die: vec![f32::MAX; n] }); }
    at_track(f, id, name, |t| { let a = at.floor() as i32; let k = t.frames.before(a).or_else(|| t.frames.first())?; let s = t.frames.get(k).ok()??; let mut c = Cloud { count: s.vec3s("pos").len(), rules, frame: at.max(k as f32), pos: s.vec3s("pos").to_vec(), vel: s.vec3s("vel").to_vec(), rot: bytemuck::try_cast_slice(s.f32s("rot")).map(<[Quat]>::to_vec).unwrap_or_else(|_| s.f32s("rot").as_chunks::<4>().0.iter().map(|q| Quat::from_array(*q)).collect()), spin: s.vec3s("spin").to_vec(), die: s.f32s("die").to_vec() };
        if k < a { c.frame = (k as f32).max(at.min(k as f32)); } if k == a && at.fract() > 0.0 && let Ok(Some(n)) = t.frames.get(a + 1) { let q = n.vec3s("pos"); if q.len() == c.pos.len() { for (p, q) in c.pos.iter_mut().zip(q) { *p = p.lerp(*q, at.fract()); } } } Some(c) })
}
/// Where the particles came from: places in the world when the simulation began, the object's matrix then, and their first turns.
pub(crate) fn births(f: &Frame, id: Id<Object>, name: &str) -> Option<(Vec<Vec3>, Mat4, Vec<Quat>)> { let own = f.matrix(id); at_track(f, id, name, |t| { let s = t.frames.get(t.frames.first()?).ok()??; Some((s.vec3s("pos").to_vec(), own, s.f32s("rot").as_chunks::<4>().0.iter().map(|q| Quat::from_array(*q)).collect())) }) }
/// The guide hairs of a system: simulated where they are, otherwise as they grow.
pub(crate) fn hairs(_f: &Frame, _id: Id<Object>, _name: &str, mesh: &Mesh, own: Mat4, r: &Rules, s: &System) -> Guides { let e = psys::emitter(mesh, own); psys::guides(mesh, own, &e, r, s) }

/// The effector weights of a simulated modifier.
fn weights(d: &Document, o: &Object, m: &Modifier) -> PropBag { match m.kind.as_str() { "PARTICLE_SYSTEM" => psys::system(d, o, &m.name).map_or_else(|| PropBag::new("types/EffectorWeights"), |s| xen_core::sim::dotted(&s.settings.props, "effector_weights", "types/EffectorWeights")), "SOFT_BODY" => group(&o.nested, "", "soft_body.effector_weights").into_owned(), k => group(&m.nested, k, if k == "FLUID" { "domain_settings.effector_weights" } else { "settings.effector_weights" }).into_owned() } }
pub(crate) fn surface_of(m: &Mesh, to: Mat4) -> Surface { Surface::new(cloth::triangles(m), m.positions.iter().map(|p| to.transform_point3(*p)).collect()) }

/// Objects that others bump into, in a collection or anywhere in the scene.
fn colliders(f: &Frame, own: Id<Object>, within: Option<Id<Collection>>) -> Vec<Id<Object>> {
    let from: Vec<Id<Object>> = match within { Some(c) => f.members(c), None => f.doc.scene_objects().into_iter().map(|o| o.0).collect() };
    from.into_iter().filter(|i| *i != own && f.has_mesh(*i) && f.doc.objects.get(*i).is_some_and(|o| o.modifiers.iter().any(|m| m.kind == "COLLISION") && group(&o.nested, "", "collision").bool("use"))).collect()
}
fn within(d: &Document, o: &Object, m: &Modifier) -> (bool, Option<Id<Collection>>) {
    let c = |b: &PropBag, k: &str| match b.get(k).and_then(|v| v.as_ref()) { Some(DataRef::Collection(c)) => Some(c), _ => None };
    match m.kind.as_str() { "CLOTH" => { let b = group(&m.nested, "CLOTH", "collision_settings"); (b.bool("use_collision"), c(&b, "collection")) } "SOFT_BODY" => (true, c(&group(&o.nested, "", "soft_body"), "collision_collection")), "PARTICLE_SYSTEM" => psys::system(d, o, &m.name).filter(|s| !psys::still(s)).map_or((false, None), |s| (true, c(&s.settings.props, "collision_collection"))), _ => (false, None) }
}
/// Whose finished meshes a simulated object reads. Of two that bump into each other the later one sees the earlier one's new shape, the earlier one the later one's last.
pub(crate) fn needs(f: &Frame, id: Id<Object>, m: &Modifier) -> Vec<Id<Object>> {
    let Some(o) = f.doc.objects.get(id) else { return vec![] }; if f.step.is_none() || !runs(m) { return vec![]; } let (on, c) = within(&f.doc, o, m); let mut l = if on { colliders(f, id, c) } else { vec![] }; l.extend(shapes(f, id, &weights(&f.doc, o, m))); l.extend(pushers(f, id).into_iter().filter(|i| *i < id || pushers(f, *i).iter().all(|j| *j != id))); l.extend(crate::fluid::needs(f, id, m)); l.extend(crate::paint::needs(f, id, m)); if m.kind == "PARTICLE_SYSTEM" && let Some(s) = psys::system(&f.doc, o, &m.name) { l.extend(psys::targets(&s).into_iter().filter_map(|t| t.0).filter(|i| *i != id && f.has_mesh(*i))); } l.retain(|i| *i < id || !gives(f, *i)); l
}
fn gives(f: &Frame, i: Id<Object>) -> bool { f.doc.objects.get(i).is_some_and(|o| o.modifiers.iter().any(|m| matches!(m.kind.as_str(), "CLOTH" | "SOFT_BODY"))) }
/// Brings the surfaces of a track to this frame.
fn solids(f: &Frame, id: Id<Object>, m: &Modifier, t: &mut Track, done: &HashMap<Id<Object>, Made>) -> Vec<Surface> {
    let Some(o) = f.doc.objects.get(id) else { return vec![] }; let (on, c) = within(&f.doc, o, m); if !on { t.solids.clear(); return vec![]; } let ids = colliders(f, id, c); t.solids.retain(|i, _| ids.contains(i));
    for i in ids {
        let (mesh, to) = match done.get(&i) { Some(d) => (d.mesh.clone(), f.matrix(i)), None => match last_shape(f, i) { Some(x) => x, None => continue } };
        let p: Vec<Vec3> = mesh.positions.iter().map(|p| to.transform_point3(*p)).collect(); let fits = t.solids.get_mut(&i).is_some_and(|s| s.advance(p.clone())); if !fits { t.solids.insert(i, Surface::new(cloth::triangles(&mesh), p)); }
        if let (Some(s), Some(o)) = (t.solids.get_mut(&i), f.doc.objects.get(i)) { let b = group(&o.nested, "", "collision"); s.outer = b.f32("thickness_outer"); s.inner = b.f32("thickness_inner"); s.friction = b.f32("cloth_friction"); s.damping = b.f32("damping"); }
    }
    t.solids.values().cloned().collect()
}
/// The shape a simulated object had when it was last looked at.
fn last_shape(f: &Frame, i: Id<Object>) -> Option<(Arc<Mesh>, Mat4)> { let t: Vec<_> = with(&f.doc, |s| s.tracks.iter().filter(|(k, _)| k.0 == i).map(|x| x.1.clone()).collect()); t.iter().find_map(|t| t.try_lock().ok()?.shape.clone()) }

// ---- caches ----
/// Which caches: all, or one object's, or one simulation.
#[derive(Clone, Debug, Default)]
pub struct Which { pub object: Option<Id<Object>>, pub name: Option<String>, /// Only the rigid body world.
    pub bodies: bool }
impl Which {
    fn has(&self, id: Id<Object>, n: &str) -> bool { !self.bodies && self.object.is_none_or(|o| o == id) && self.name.as_deref().is_none_or(|x| x == n) }
    fn world(&self, d: &Document) -> bool { (self.bodies || self.object.is_none()) && d.scene.nested.contains_key("rigidbody_world") }
}
/// Marks what has been simulated as baked: it stays whatever changes. Go through the frames first, with `run`.
pub fn keep(doc: &mut Document, which: &Which) -> usize { mark(doc, which, true) }
/// Forgets what was simulated, baked or not, and deletes its files.
pub fn free(doc: &mut Document, which: &Which) -> usize {
    let n = mark(doc, which, false); if which.world(doc) { with(doc, |s| s.bodies = None); let _ = std::fs::remove_file(folder(doc).0.join("rigidbody_world.xensim")); doc.sims.set_places(Places::default()); }
    with(doc, |s| for (k, t) in &s.tracks { if which.has(k.0, &k.1) { let mut t = lock(t); t.frames.free(); t.live = None; t.at = i32::MIN; t.inputs.clear(); } }); doc.sims.touch(); kept::clear(); n
}
fn mark(doc: &mut Document, which: &Which, on: bool) -> usize {
    let mut n = 0; for id in doc.objects.ids() {
        let Some(o) = doc.objects.get(id) else { continue }; let names: Vec<(String, String)> = o.modifiers.iter().filter(|m| is_sim(m) && which.has(id, &m.name)).map(|m| (m.name.clone(), m.kind.clone())).collect(); if names.is_empty() { continue; } let Some(o) = doc.objects.get_mut(id) else { continue };
        for (m, kind) in names { if kind == "PARTICLE_SYSTEM" { let i = of_kind(o, &kind).position(|x| x.name == m); if let Some(p) = i.and_then(|i| o.particles.get_mut(i)) { p.props.set_raw("point_cache.is_baked", on); n += 1; } continue; } let b = if kind == "SOFT_BODY" { o.nested.entry("soft_body.point_cache".into()).or_insert_with(|| PropBag::new("types/PointCache")) } else { let Some(m) = o.modifiers.iter_mut().find(|x| x.name == m) else { continue }; if kind == "FLUID" { if m.props.str("fluid_type") == "DOMAIN" { m.nested.entry("domain_settings".into()).or_insert_with(|| PropBag::new("types/FluidDomainSettings")).set_raw("has_cache_baked_data", on); n += 1; } continue; } m.nested.entry("point_cache".into()).or_insert_with(|| PropBag::new("types/PointCache")) }; b.set_raw("is_baked", on); n += 1; }
    }
    if which.world(doc) { doc.scene.nested.entry("rigidbody_world.point_cache".into()).or_insert_with(|| PropBag::new("types/PointCache")).set_raw("is_baked", on); n += 1; with(doc, |s| if let Some(b) = &mut s.bodies { b.baked = on; }); }
    with(doc, |s| for (k, t) in &s.tracks { if which.has(k.0, &k.1) { lock(t).baked = on; } }); n
}
/// The frames that caches cover together. None: nothing is simulated.
pub fn range(doc: &Document, which: &Which) -> Option<Range> {
    let mut r: Option<Range> = None; let mut add = |x: Range| r = Some(match r { Some(r) => Range { start: r.start.min(x.start), end: r.end.max(x.end) }, None => x }); if which.world(doc) { add(Range::of(&group(&doc.scene.nested, "", "rigidbody_world.point_cache"))); }
    for (id, o) in doc.objects.iter() { for (k, x) in sims_of(doc, o) { if which.has(id, &k) { add(x); } } } r
}
/// Simulates from the first frame of the caches to `to`, or their end. Gives what went wrong.
pub fn run(doc: &Document, which: &Which, to: Option<i32>) -> Result<Vec<String>> {
    let Some(r) = range(doc, which) else { return Err(XenError::invalid("nothing here is simulated")) }; let mut said: Vec<String> = vec![]; for f in r.start..=to.unwrap_or(r.end) { for s in visit(doc, f as f32)? { if !said.contains(&s) { said.push(s); } } } Ok(said)
}
/// Writes baked caches beside the document's file. Call it after saving.
pub fn save(doc: &Document) -> Result<()> {
    let (dir, scratch) = folder(doc); if scratch { return Ok(()); }
    with(doc, |s| -> Result<()> { for t in s.tracks.values() { let mut t = lock(t); if t.baked && !t.frames.is_empty() { t.frames.save(&dir)?; } } if let Some(b) = &s.bodies && b.baked { b.snap().write(&dir.join("rigidbody_world.xensim"))?; } Ok(()) })
}
/// Frames a simulation has, whether it is baked, bytes in memory and whether some are on disk: what `point_cache.info` tells.
pub fn info(doc: &Document, which: &Which) -> Option<(usize, bool, usize, bool)> {
    with(doc, |s| if which.bodies { s.bodies.as_ref().map(|b| b.info()) } else { s.tracks.iter().find(|(k, _)| which.has(k.0, &k.1)).map(|(_, t)| { let t = lock(t); (t.frames.len() + (t.at > i32::MIN) as usize, t.baked, t.frames.bytes(), t.frames.on_disk()) }) })
}

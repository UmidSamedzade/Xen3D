//! Particle systems of objects: from their settings to what moves, and from that to hair and instances for whoever draws.
use crate::{hash, hash2, instance, parts::{pieces, repeat}, sim::{cloud_frames, of_kind}, world::{Frame, Made}, EvalOptions};
use rayon::prelude::*;
use std::{collections::HashMap, sync::Arc};
use xen_core::{sim::dotted, *};
use xen_sim::{boids::{Judge, Mind, Rule}, cloth, fluidish::Liquid, hair::{self, Guides, Kids, Kink, Style}, noise, particles::*};

/// The mesh a system sits on, in the world, with what is needed to find UVs.
pub(crate) fn emitter(m: &Mesh, to: Mat4) -> Emitter { let tris = m.loop_tris(); let sharp = m.vertex_normals(); let n = to.inverse().transpose(); let flat = !m.smooth_faces(); let down = m.active_uv_map().map(|u| tris.par_iter().map(|t| { let [a, b, c] = t.corners.map(|c| (m.positions[m.corner_vert[c as usize] as usize], u[c as usize])); let (e, f, p, q) = (b.0 - a.0, c.0 - a.0, b.1 - a.1, c.1 - a.1); let det = p.x * q.y - q.x * p.y; to.transform_vector3(if det.abs() < 1e-12 { e } else { (e * q.x - f * p.x) / det }) }).collect()).unwrap_or_default(); Emitter { down, pos: m.positions.iter().map(|p| to.transform_point3(*p)).collect(), normals: sharp.iter().map(|v| n.transform_vector3(*v).normalize_or(Vec3::Z)).collect(), tris: tris.iter().map(|t| t.corners.map(|c| m.corner_vert[c as usize])).collect(), smooth: if flat { vec![] } else { tris.iter().map(|_| true).collect() }, place: to } }
trait Smooth { fn smooth_faces(&self) -> bool; }
impl Smooth for Mesh { fn smooth_faces(&self) -> bool { match self.attributes.get("sharp_face").map(|a| &a.data) { Some(AttrData::Bool(b)) => !b.iter().any(|x| *x), _ => true } } }

pub(crate) struct System<'a> { pub settings: &'a Block, pub sys: &'a ParticleSystem, pub index: usize }
/// The n-th system of an object, by the modifier that stands for it.
pub(crate) fn system<'a>(d: &'a Document, o: &'a Object, modifier: &str) -> Option<System<'a>> { let index = of_kind(o, "PARTICLE_SYSTEM").position(|m| m.name == modifier)?; let sys = o.particles.get(index)?; Some(System { settings: d.blocks.get(sys.settings?)?, sys, index }) }
pub(crate) fn is_hair(s: &System) -> bool { s.settings.props.str("type") == "HAIR" }
/// Whether a system never moves by itself: hair.
pub(crate) fn still(s: &System) -> bool { is_hair(s) || of_fluid(s).is_some() }
/// What of a liquid domain a system shows, for the systems such a domain brings along.
pub(crate) fn of_fluid(s: &System) -> Option<&'static str> { Some(match s.settings.props.str("type") { "FLIP" => "water", "SPRAY" => "spray", "FOAM" => "foam", "BUBBLE" => "bubble", "TRACER" => "tracer", _ => return None }) }
pub(crate) fn density(m: &Mesh, s: &System) -> Vec<f32> { weights(m, s, "density") }
pub(crate) fn hit(b: &PropBag) -> Hit { Hit { damping: b.f32("damping_factor"), damping_random: b.f32("damping_random"), friction: b.f32("friction_factor"), friction_random: b.f32("friction_random"), pass: b.f32("permeability"), stick: b.f32("stickiness"), kill: b.bool("use_particle_kill") } }
fn seed(s: &System) -> u64 { (s.sys.props.i32("seed") as u32 as u64) << 8 | s.index as u64 }
fn axis(s: &str) -> usize { match s.as_bytes().last() { Some(b'Y') => 1, Some(b'Z') => 2, _ => 0 } }
fn weights(m: &Mesh, s: &System, what: &str) -> Vec<f32> { let n = s.sys.props.str(&format!("vertex_group_{what}")); let flip = s.sys.props.bool(&format!("invert_vertex_group_{what}")); cloth::group(m, n).map(|w| if flip { w.into_iter().map(|x| 1.0 - x).collect() } else { w }).unwrap_or_default() }

pub(crate) fn rules(f: &Frame, s: &System) -> Result<Rules> {
    let p = &s.settings.props; let hairy = is_hair(s); let size = p.f32("particle_size"); let physics = if hairy { Physics::No } else { match p.str("physics_type") { "NO" => Physics::No, "KEYED" => Physics::Keyed(keys(f, s)), "BOIDS" => Physics::Boids(Box::new(mind(f, s)?)), "FLUID" => Physics::Fluid(liquid(s)), _ => Physics::Newton } };
    let turn = if !p.bool("use_rotations") && !hairy { Turn::Off } else { match p.str("rotation_mode") { "NONE" => Turn::None, "NOR" => Turn::Normal, "NOR_TAN" => Turn::NormalTangent, "VEL" => Turn::Velocity, m if m.starts_with("GLOB") => Turn::Global(axis(m)), m if m.starts_with("OB_") => Turn::Object(axis(m)), _ => Turn::Velocity } };
    Ok(Rules {
        seed: seed(s), count: p.i32("count").max(0) as usize, from: match p.str("emit_from") { "VERT" => From::Vert, "VOLUME" => From::Volume, _ => From::Face }, spread: match p.str("distribution") { "RAND" => Spread::Random, "GRID" => Spread::Grid, _ => Spread::Even }, even: p.bool("use_even_distribution"), random_order: p.bool("use_emit_random"), jitter: p.f32("jitter_factor"), grid: p.i32("grid_resolution").clamp(1, 250) as usize, grid_random: p.f32("grid_random"), grid_inside: p.bool("invert_grid"),
        start: p.f32("frame_start"), end: p.f32("frame_end"), life: p.f32("lifetime"), life_random: p.f32("lifetime_random"), size, size_random: p.f32("size_random"), mass: p.f32("mass"), mass_by_size: p.bool("use_multiply_size_mass"), normal: p.f32("normal_factor"), tangent: p.f32("tangent_factor"), tangent_phase: p.f32("tangent_phase"), align: Vec3::from_array(p.floats("object_align_factor")), inherit: p.f32("object_factor"), random: p.f32("factor_random"),
        turn, turn_random: p.f32("rotation_factor_random"), phase: p.f32("phase_factor"), phase_random: p.f32("phase_factor_random"), dynamic: p.bool("use_dynamic_rotation"), spin: match p.str("angular_velocity_mode") { "NONE" => Spin::None, "HORIZONTAL" => Spin::Horizontal, "VERTICAL" => Spin::Vertical, "RAND" => Spin::Random, m if m.starts_with("GLOBAL") => Spin::Global(axis(m)), _ => Spin::Velocity }, spin_rate: p.f32("angular_velocity_factor"),
        dt: p.f32("timestep"), steps: p.i32("subframes").clamp(0, 1000) as u32 + 1, integrator: match p.str("integrator") { "EULER" => Integrator::Euler, "VERLET" => Integrator::Verlet, "RK4" => Integrator::Rk4, _ => Integrator::Midpoint }, charge: ["force_field_1", "force_field_2"].iter().map(|k| dotted(p, k, "types/FieldSettings")).filter(|b| b.values.contains_key("type") && b.str("type") == "CHARGE").map(|b| b.f32("strength")).sum(), drag: p.f32("drag_factor"), brownian: p.f32("brownian_factor"), damping: p.f32("damping"), bounce_size: p.bool("use_size_deflect"), die_on_hit: p.bool("use_die_on_collision"), physics,
    })
}
/// Lists inside a datablock are kept as "<name>" (how many) and "<name>.<i>.<property>".
fn list(b: &PropBag, name: &str, schema: &str) -> Vec<PropBag> { let n = b.values.get(name).and_then(|v| v.as_f64()).unwrap_or(0.0).clamp(0.0, 1e4) as usize; (0..n).map(|i| dotted(b, &format!("{name}.{i}"), schema)).collect() }
fn number(b: &PropBag, k: &str, d: f32) -> f32 { b.values.get(k).and_then(|v| v.as_f64()).map_or(d, |v| v as f32) }
fn word(b: &PropBag, k: &str) -> String { b.values.get(k).and_then(|v| v.as_str()).unwrap_or("").to_string() }
/// Other systems this one goes by: (object, system) pairs with their entries.
pub(crate) fn targets(s: &System) -> Vec<(Option<Id<Object>>, usize, PropBag)> { list(&s.sys.props, "targets", "types/ParticleTarget").into_iter().map(|b| (match b.values.get("object") { Some(PropValue::Ref(DataRef::Object(o))) => Some(*o), _ => None }, number(&b, "system", 1.0).max(1.0) as usize - 1, b)).collect() }
fn keys(f: &Frame, s: &System) -> Vec<(f32, Vec<(Vec3, Vec3)>)> {
    let t = targets(s); let timed = s.sys.props.bool("use_keyed_timing"); let n = t.len(); let life = s.settings.props.f32("lifetime").max(1e-6); let mut out: Vec<(f32, Vec<(Vec3, Vec3)>)> = vec![];
    for (k, (o, i, b)) in t.into_iter().enumerate() { let Some(o) = o else { continue }; let points = cloud_frames(f, o, i).map(|c| c.pos.iter().copied().zip(c.vel.iter().copied()).collect()).unwrap_or_default(); out.push((if timed { number(&b, "time", 0.0) / life } else { k as f32 / (n.max(2) - 1) as f32 }, points)); } out.sort_by(|a, b| a.0.total_cmp(&b.0)); let loops = s.settings.props.i32("keyed_loops").clamp(1, 100) as usize; if loops > 1 { let one = out.clone(); out = (0..loops).flat_map(|l| one.iter().map(move |(t, p)| ((t + l as f32) / loops as f32, p.clone()))).collect(); } out
}
fn liquid(s: &System) -> Liquid {
    let b = dotted(&s.settings.props, "fluid", "types/SPHFluidSettings"); let size = s.settings.props.f32("particle_size"); let radius = b.f32("fluid_radius") * if b.bool("use_factor_radius") { size * 4.0 } else { 1.0 }; let stiff = b.f32("stiffness") * 100.0;
    Liquid { radius, rest: b.f32("rest_density") * if b.bool("use_factor_density") { 1.0 } else { 0.1 }, stiffness: stiff, repulsion: b.f32("repulsion") * if b.bool("use_factor_repulsion") { stiff } else { 1.0 }, viscosity: b.f32("linear_viscosity"), thick: b.f32("stiff_viscosity") * if b.bool("use_factor_stiff_viscosity") { b.f32("linear_viscosity") } else { 1.0 }, buoyancy: b.f32("buoyancy"), spring: b.f32("spring_force"), length: b.f32("rest_length") * if b.bool("use_factor_rest_length") { 0.5 } else { 1.0 / radius.max(1e-6) }, give: b.f32("yield_ratio"), plastic: b.f32("plasticity") }
}
fn mind(f: &Frame, s: &System) -> Result<Mind> {
    let p = &s.settings.props; let b = dotted(p, "boids", "types/BoidSettings"); let set = if b.values.contains_key("rules") { list(&b, "rules", "types/BoidRule") } else { ["SEPARATE", "FLOCK"].map(|t| { let mut x = PropBag::new("types/BoidRule"); x.set_raw("type", t); x }).to_vec() }; let moving = |o: Id<Object>| { let m = f.matrix(o).w_axis.truncate(); (m, Vec3::ZERO) }; let object = |x: &PropBag| match x.values.get("object") { Some(PropValue::Ref(DataRef::Object(o))) if f.doc.objects.contains(*o) => Some(*o), _ => None };
    let mut rules = vec![]; for x in &set {
        if x.values.get("use_in_air").is_some_and(|v| v.as_bool() == Some(false)) && b.bool("use_flight") { continue; }
        rules.push(match word(x, "type").as_str() { "GOAL" | "AVOID" => { let Some(o) = object(x) else { continue }; let (at, vel) = moving(o); let fear = word(x, "type") == "AVOID"; Rule::Goal { at, vel, predict: x.values.get("use_predict").and_then(|v| v.as_bool()).unwrap_or(true), fear, factor: number(x, "fear_factor", 1.0) * number(&dotted(p, "boids", ""), "range", 1.0) } } "AVOID_COLLISION" => Rule::AvoidHit { look: number(x, "look_ahead", 1.0) }, "SEPARATE" => Rule::Separate, "FLOCK" => Rule::Flock,
            "FOLLOW_LEADER" => Rule::Follow { at: object(x).map(moving), distance: number(x, "distance", 0.0), line: x.values.get("use_line").and_then(|v| v.as_bool()).unwrap_or(false), queue: number(x, "queue_count", 0.0) as usize }, "AVERAGE_SPEED" => Rule::Speed { wander: number(x, "wander", 0.0), level: number(x, "level", 0.0), speed: number(x, "speed", 0.0) }, "FIGHT" => return Err(XenError::unsupported("the boid rule FIGHT")), k => return Err(XenError::unsupported(format!("the boid rule {k}"))) });
    }
    let land = b.bool("use_land") && !b.bool("use_flight"); let k = if land { "land" } else { "air" }; let speed = b.f32(&format!("{k}_speed_max")); let state = |n: &str| dotted(p, "boids", "").values.get(n).cloned();
    Ok(Mind { rules, judge: match state("ruleset_type").as_ref().and_then(|v| v.as_str()) { Some("RANDOM") => Judge::Random, Some("AVERAGE") => Judge::Average, _ => Judge::Fuzzy }, fuzzy: state("rule_fuzzy").and_then(|v| v.as_f64()).unwrap_or(0.5) as f32, speed, speed_min: if land { 0.0 } else { b.f32("air_speed_min") * speed }, acc: b.f32(&format!("{k}_acc_max")), turn: b.f32(&format!("{k}_ave_max")), space: b.f32(&format!("{k}_personal_space")), land, height: b.f32("height") })
}

/// What a system looks like at a frame. The unborn wait where they will come out.
#[derive(Clone)]
pub struct Cloud { pub rules: Arc<Rules>, pub count: usize, pub frame: f32, pub pos: Vec<Vec3>, pub vel: Vec<Vec3>, /// Empty: none is turned.
    pub rot: Vec<Quat>, pub spin: Vec<Vec3>, /// Empty: as the lifetimes say.
    pub die: Vec<f32> }
impl Cloud {
    pub fn len(&self) -> usize { self.pos.len() }
    pub fn is_empty(&self) -> bool { self.pos.is_empty() }
    pub fn die(&self, i: usize) -> f32 { self.die.get(i).copied().unwrap_or_else(|| self.rules.birth(i, self.count) + self.rules.lifetime(i)) }
    pub fn state(&self, i: usize) -> State { if self.frame < self.rules.birth(i, self.count) { State::Unborn } else if self.frame >= self.die(i) { State::Dead } else { State::Alive } }
    pub fn rot(&self, i: usize) -> Quat { self.rot.get(i).copied().unwrap_or(Quat::IDENTITY) }
    /// Whether drawing shows it.
    fn shown(&self, i: usize, p: &PropBag) -> bool { match self.state(i) { State::Alive => true, State::Unborn => p.bool("show_unborn"), State::Dead => p.bool("use_dead") } }
}

// ---- hair ----
/// The guide hairs of a system, in the world.
pub(crate) fn guides(m: &Mesh, own: Mat4, e: &Emitter, r: &Rules, s: &System) -> Guides {
    let p = &s.settings.props; let mut local = e.clone(); let inv = own.inverse(); for x in &mut local.pos { *x = inv.transform_point3(*x); } let up = own.transpose(); for x in &mut local.normals { *x = up.transform_vector3(*x).normalize_or(Vec3::Z); } local.place = Mat4::IDENTITY;
    let roots = roots(&local, r, &weights(m, s, "density")); let steps = p.i32("hair_step").clamp(2, 1000) as usize; let len = 4.0; let long = weights(m, s, "length"); let shake = r.brownian * len * 0.45;
    let keys = roots.par_iter().enumerate().map(|(i, root)| {
        let k = i as u64; let (a, n) = local.point(root); let mut v = n * r.normal; if r.tangent != 0.0 { v += Quat::from_axis_angle(n, r.tangent_phase * std::f32::consts::PI) * local.tangent(root, n) * r.tangent; } v += r.align; if r.random != 0.0 { v += (noise::unit3(r.seed, k, 30) * 2.0 - 1.0) * r.random; }
        let w = if long.is_empty() { 1.0 } else { let t = local.tris[root.tri as usize]; long[t[0] as usize] * (1.0 - root.at[0] - root.at[1]) + long[t[1] as usize] * root.at[0] + long[t[2] as usize] * root.at[1] }; let mut q = a; let mut out = Vec::with_capacity(steps + 1); out.push(own.transform_point3(a));
        for j in 1..=steps { q += v * (len * w / steps as f32); if shake != 0.0 { q += (noise::unit3(r.seed, k, 40 + j as u64 * 3) - 0.5) * shake; } out.push(own.transform_point3(q)); } out
    }).collect(); Guides { roots, keys }
}
fn table(p: &PropBag, on: &str, k: &str) -> Option<[f32; 33]> { let Some(PropValue::Curves(c)) = p.get(k) else { return None }; if !p.bool(on) { return None; } let c = c.curves.first()?; Some(std::array::from_fn(|i| at(c, i as f32 / 32.0))) }
/// Smoothly through the points without overshoot, straight on beyond them.
fn at(c: &[CurvePoint], x: f32) -> f32 {
    let q = |i: usize| (c[i].x, c[i].y); if c.is_empty() { return x; } if c.len() == 1 || x <= q(0).0 { return q(0).1; } let i = c.partition_point(|p| p.x <= x); if i >= c.len() { return q(c.len() - 1).1; } let (a, b) = (q(i - 1), q(i)); let w = (b.0 - a.0).max(1e-9); let d = (b.1 - a.1) / w; let side = |j: Option<usize>, k: usize| j.map_or(d, |j| { let (u, v) = (q(j), q(k)); let e = (v.1 - u.1) / (v.0 - u.0).max(1e-9); if e * d <= 0.0 { 0.0 } else { 2.0 * e * d / (e + d) } }); let (m0, m1) = (side(i.checked_sub(2), i - 1), if i + 1 < c.len() { side(Some(i), i + 1) } else { d }); let s = (x - a.0) / w; let (s2, s3) = (s * s, s * s * s); a.1 * (2.0 * s3 - 3.0 * s2 + 1.0) + m0 * w * (s3 - 2.0 * s2 + s) + b.1 * (3.0 * s2 - 2.0 * s3) + m1 * w * (s3 - s2)
}
pub(crate) fn style(s: &System, render: bool) -> Result<Style> {
    let p = &s.settings.props; let n = |k: &str| p.f32(k); let kink = match p.str("kink") { "NO" => Kink::None, "CURL" => Kink::Curl, "RADIAL" => Kink::Radial, "WAVE" => Kink::Wave, "BRAID" => Kink::Braid, k => return Err(XenError::unsupported(format!("the hair kink {k} of '{}'", s.settings.name))) }; let scale = n("radius_scale") * 0.5;
    Ok(Style { seed: seed(s) ^ (s.sys.props.i32("child_seed") as u32 as u64) << 40, step: p.i32(if render { "render_step" } else { "display_step" }).clamp(0, 10) as u32, smooth: p.bool("use_hair_bspline"), kids: match p.str("child_type") { "SIMPLE" => Kids::Simple, "INTERPOLATED" => Kids::Between, _ => Kids::None }, per_parent: p.i32(if render { "rendered_child_count" } else { "child_percent" }).max(0) as usize, show_parents: p.bool("use_parent_particles"),
        radius: n("child_radius"), roundness: n("child_roundness"), length: n("child_length"), length_threshold: n("child_length_threshold"), length_random: n("length_random"), parting: n("child_parting_factor"), parting_min: n("child_parting_min"), parting_max: n("child_parting_max"), clump: n("clump_factor"), clump_shape: n("clump_shape"), clump_curve: table(p, "use_clump_curve", "clump_curve"), rough: n("roughness_1"), rough_size: n("roughness_1_size"), rough_random: n("roughness_2"), rough_random_size: n("roughness_2_size"), rough_threshold: n("roughness_2_threshold"), rough_end: n("roughness_endpoint"), rough_end_shape: n("roughness_end_shape"), rough_curve: table(p, "use_roughness_curve", "roughness_curve"),
        kink, amplitude: n("kink_amplitude"), amplitude_clump: n("kink_amplitude_clump"), amplitude_random: n("kink_amplitude_random"), flat: n("kink_flat"), frequency: n("kink_frequency"), kink_shape: n("kink_shape"), kink_axis: axis(p.str("kink_axis")), kink_axis_random: n("kink_axis_random"), twist: n("twist"), twist_curve: table(p, "use_twist_curve", "twist_curve"), root_radius: n("root_radius") * scale, tip_radius: n("tip_radius") * scale, shape: n("shape"), close_tip: p.bool("use_close_tip") })
}
/// UVs of the active map at a place on the surface.
fn uv_at(m: &Mesh) -> impl Fn(&Root) -> Option<Vec2> + Sync + use<> { let uv: Option<Vec<[Vec2; 3]>> = m.active_uv_map().map(|u| m.loop_tris().iter().map(|t| t.corners.map(|c| u[c as usize])).collect()); move |r| { let t = uv.as_ref()?.get(r.tri as usize)?; Some(t[0] * (1.0 - r.at[0] - r.at[1]) + t[1] * r.at[0] + t[2] * r.at[1]) } }
/// The strands of a hair system in the space of `own`.
pub(crate) fn strands(m: &Mesh, own: Mat4, g: &Guides, r: &Rules, s: &System, render: bool) -> Result<Strands> {
    let e = emitter(m, own); let st = style(s, render)?; let kids = if st.kids == Kids::Between { let mut r = r.clone(); r.count = g.keys.len() * st.per_parent; r.seed ^= 0x77; r.spread = if r.spread == Spread::Grid { Spread::Even } else { r.spread }; roots(&e, &r, &weights(m, s, "density")) } else { vec![] }; let mut out = hair::strands(g, &e, &st, &kids, uv_at(m)); let inv = own.inverse(); out.points.par_iter_mut().for_each(|p| *p = inv.transform_point3(*p)); Ok(out)
}

// ---- what is drawn ----
/// Objects a system shows at its particles, each with its place relative to the particle; `Whole`: all at every particle.
enum Shown { One(Vec<Id<Object>>), Whole(Vec<Id<Object>>) }
fn models(f: &Frame, s: &System) -> Option<Shown> {
    let p = &s.settings.props; match p.str("render_type") {
        "OBJECT" => match p.get("instance_object").and_then(|v| v.as_ref()) { Some(DataRef::Object(o)) if f.doc.objects.contains(o) => Some(Shown::One(vec![o])), _ => None },
        "COLLECTION" => { let Some(DataRef::Collection(c)) = p.get("instance_collection").and_then(|v| v.as_ref()) else { return None }; let l = f.members(c); if l.is_empty() { return None; } if p.bool("use_whole_collection") { return Some(Shown::Whole(l)); }
            if p.bool("use_collection_count") { let w = list(p, "instance_weights", "types/ParticleDupliWeight"); return Some(Shown::One(l.iter().enumerate().flat_map(|(i, o)| std::iter::repeat_n(*o, w.get(i).map_or(1.0, |b| number(b, "count", 1.0)).clamp(0.0, 1e4) as usize)).collect())).filter(|s| !matches!(s, Shown::One(l) if l.is_empty())); } Some(Shown::One(l)) }
        _ => None,
    }
}
/// Adds the hair, points and instances of all systems of a shown object.
pub(crate) fn show(f: &mut Frame, id: Id<Object>, matrix: Mat4, hidden: bool, made: &HashMap<Id<Object>, Made>, out: &mut Vec<EvalInstance>) -> Result<()> {
    let doc = f.doc.clone(); let Some(o) = doc.objects.get(id) else { return Ok(()) }; if o.particles.is_empty() { return Ok(()); } let own = f.matrix(id); let to = matrix * own.inverse(); let base = hash(&o.name);
    let list: Vec<String> = of_kind(o, "PARTICLE_SYSTEM").filter(|m| if f.render { m.show_render } else { m.show_viewport }).map(|m| m.name.clone()).collect();
    for name in list {
        let Some(s) = system(&doc, o, &name) else { continue }; let p = &s.settings.props; let show = p.str("render_type"); if show == "NONE" { continue; } let Some((mesh, at)) = crate::sim::seat(f, id, &name) else { continue }; let look = |i: usize| doc.slot_material(o, &made.get(&id).map(|m| m.mesh.clone()).unwrap_or_else(|| mesh.clone()), i); let slot = p.i32("material").max(1) as usize - 1;
        let models = models(f, &s); if models.is_none() && of_fluid(&s).is_some() { continue; } let mut placed: Vec<(Mat4, Vec3, usize)> = vec![]; // where, the particle's place, its number
        if is_hair(&s) {
            let r = rules(f, &s)?; let g = crate::sim::hairs(f, id, &name, &mesh, at, &r, &s); if g.keys.is_empty() { continue; }
            if models.is_none() { if !matches!(show, "PATH" | "HALO" | "LINE") { continue; } let mut st = strands(&mesh, at, &g, &r, &s, f.render)?; st.material = look(slot); out.push(EvalInstance { object: id, mesh: Arc::new(Mesh { name: s.sys.name.clone(), ..Default::default() }), strands: Some(Arc::new(st)), matrix, materials: vec![look(slot)], visibility: crate::visibility(o), hide_render: hidden, random: hash2(base, 1) as f32 / u32::MAX as f32, more: Default::default() }); continue; }
            let st = style(&s, f.render)?; let drawn = strands(&mesh, at, &g, &r, &s, f.render)?; let guides = st.kids == Kids::None || st.show_parents; for (i, w) in drawn.offsets.windows(2).enumerate() { let pts = &drawn.points[w[0] as usize..w[1] as usize]; let (a, b) = (at.transform_point3(pts[0]), at.transform_point3(pts[pts.len() - 1])); let len = p.f32("hair_length") * (own.determinant().abs().cbrt()); let k = if guides && i < g.keys.len() { i } else { i + g.keys.len() * !guides as usize };
                let turn = match r.turn { Turn::None => Mat3::from_rotation_z(-std::f32::consts::FRAC_PI_2), Turn::Object(x) => Mat3::from_quat(Quat::from_rotation_arc(Vec3::X, own.transform_vector3([Vec3::X, Vec3::Y, Vec3::Z][x]).normalize_or(Vec3::X))) * Mat3::from_rotation_z(-std::f32::consts::FRAC_PI_2), Turn::Global(x) => Mat3::from_quat(Quat::from_rotation_arc(Vec3::X, [Vec3::X, Vec3::Y, Vec3::Z][x])) * Mat3::from_rotation_z(-std::f32::consts::FRAC_PI_2), _ => hair::lay(b - a) };
                let size = r.size_of(k) * len * kid_size(p, k, i >= g.keys.len() || !guides); placed.push((Mat4::from_translation(a) * Mat4::from_mat3(turn * size), a, k)); }
        } else {
            let Some(c) = cloud_frames(f, id, s.index) else { continue }; let kids = match p.str("child_type") { "NONE" | "" => 0, _ => p.i32(if f.render { "rendered_child_count" } else { "child_percent" }).max(0) as usize }; let n = c.len();
            if models.is_none() && kids == 0 { if !matches!(show, "HALO" | "LINE" | "PATH") { continue; } let keep: Vec<usize> = (0..n).filter(|i| c.shown(*i, p)).collect(); if keep.is_empty() { continue; } let mut m = Mesh { name: s.sys.name.clone(), positions: keep.iter().map(|i| matrix.inverse().transform_point3(to.transform_point3(c.pos[*i]))).collect(), ..Default::default() }; m.attributes.insert("radius".into(), Attribute { domain: Domain::Point, data: AttrData::Float(keep.iter().map(|i| c.rules.size_of(*i)).collect()) }); let m = Arc::new(m);
                out.push(EvalInstance { object: id, mesh: Arc::new(Mesh { name: s.sys.name.clone(), ..Default::default() }), strands: None, matrix, materials: vec![look(slot)], visibility: crate::visibility(o), hide_render: hidden, random: hash2(base, 2) as f32 / u32::MAX as f32, more: More { points: Some(m), ..Default::default() } }); continue; }
            let spin = Mat3::from_rotation_z(-std::f32::consts::FRAC_PI_2); let mut put = |at: Vec3, i: usize, size: f32, k: usize| { let q = Mat3::from_quat(c.rot(i)); let whole = matches!(models, Some(Shown::Whole(_))); placed.push((Mat4::from_translation(at) * Mat4::from_mat3(if whole { q } else { q * spin } * size), at, k)); };
            if kids == 0 || p.bool("use_parent_particles") { for i in 0..n { if c.shown(i, p) { put(c.pos[i], i, c.rules.size_of(i), i); } } }
            if kids > 0 { let radius = p.f32("child_radius"); for k in 0..kids * n { let i = k % n; if c.shown(i, p) { let r = noise::sphere(c.rules.seed ^ 0xc41d, k as u64, 0) * noise::unit(c.rules.seed ^ 0xc41d, k as u64, 3).cbrt() * radius; let r = if p.f32("child_roundness") >= 1.0 { r } else { Vec3::new(r.x, r.y, r.z * p.f32("child_roundness")) }; put(c.pos[i] + r, i, c.rules.size_of(i) * kid_size(p, k, true), n + k); } } }
        }
        let Some(models) = models else { continue }; let (all, whole) = match &models { Shown::One(l) => (l, false), Shown::Whole(l) => (l, true) }; let need: Vec<Id<Object>> = { let mut l: Vec<_> = all.iter().copied().filter(|i| *i != id && !made.contains_key(i)).collect(); l.sort_unstable(); l.dedup(); l }; let more = f.meshes(&need)?; let mut ready: HashMap<Id<Object>, EvalInstance> = HashMap::new(); for m in all { let from = if made.contains_key(m) { made } else { &more }; if let Some(mut i) = instance(f, *m, from, Mat4::IDENTITY, hidden, 0.0)? { i.hide_render = hidden; ready.insert(*m, i); } }
        let scaled = p.bool("use_scale_instance"); let turned = p.bool("use_rotation_instance"); let moved = p.bool("use_global_instance"); let pick = p.bool("use_collection_pick_random"); let seed = seed(&s); let first = out.len();
        let part = |m: Id<Object>| { let own = f.matrix(m); let (s, q, t) = own.to_scale_rotation_translation(); let mut k = Mat4::IDENTITY; if turned { k *= Mat4::from_quat(q); } if scaled { k *= Mat4::from_scale(s); } (k, if moved { t } else { Vec3::ZERO }) }; let parts: HashMap<Id<Object>, (Mat4, Vec3)> = all.iter().map(|m| (*m, part(*m))).collect();
        for (m, at, k) in placed { let random = hash2(hash2(base, seed as u32), k as u32); let mut add = |o: Id<Object>, m: Mat4| if let Some(i) = ready.get(&o) { let mut i = i.clone(); i.matrix = to * m; i.random = random as f32 / u32::MAX as f32; i.more.instancer = Some(Arc::new([("particle_index".to_string(), [k as f32, 0.0, 0.0, 1.0]), ("particle_location".to_string(), [at.x, at.y, at.z, 1.0])].into_iter().collect())); out.push(i); };
            if whole { for o in all { add(*o, m * f.matrix(*o)); } } else { let o = all[if pick { (noise::unit(seed, k as u64, 90) * all.len() as f32) as usize % all.len() } else { k % all.len() }]; let (own, off) = parts[&o]; add(o, Mat4::from_translation(off) * m * own); } }
        f.report.problems.extend((out.len() == first && !whole && ready.is_empty()).then(|| format!("particle system '{}' of '{}' shows an object without a surface", s.sys.name, o.name)));
    }
    Ok(())
}
fn kid_size(p: &PropBag, k: usize, kid: bool) -> f32 { if kid { p.f32("child_size") * (1.0 - p.f32("child_size_random") * noise::unit(0x51e, k as u64, 1)) } else { 1.0 } }

// ---- modifiers that read systems ----
/// Copies of the mesh at every particle (PARTICLE_INSTANCE).
pub(crate) fn copies(f: &Frame, id: Id<Object>, m: &Modifier, now: &Mesh) -> Result<Option<Mesh>> {
    let p = &m.props; let Some(o) = p.object("object") else { return Ok(None) }; if o == id { return Ok(None); } let Some(c) = cloud_frames(f, o, p.i32("particle_system_index").max(1) as usize - 1) else { return Ok(None) }; if p.bool("use_path") { return Err(XenError::unsupported("use_path of the particle instance modifier")); } if p.bool("use_children") { return Err(XenError::unsupported("use_children of the particle instance modifier")); }
    let k = axis(p.str("axis")); let world = p.str("space") == "WORLD"; let inv = if world { f.matrix(id).inverse() } else { Mat4::IDENTITY }; let from = if world { Mat4::IDENTITY } else { f.matrix(o).inverse() }; let n = c.len(); let (lo, many) = ((p.f32("particle_offset") * n as f32) as usize, (p.f32("particle_amount") * n as f32).round() as usize); let line = Quat::from_rotation_arc([Vec3::X, Vec3::Y, Vec3::Z][k], Vec3::X); let spin = p.f32("rotation"); let loose = p.f32("random_rotation");
    let chosen: Vec<usize> = (0..n).filter(|i| (*i + n - lo.min(n)) % n.max(1) < many && match c.state(*i) { State::Alive => p.bool("show_alive"), State::Unborn => p.bool("show_unborn"), State::Dead => p.bool("show_dead") } && p.bool("use_normal")).collect();
    let mut at: Vec<Mat4> = Vec::with_capacity(chosen.len()); let mut mark = vec![]; for i in chosen { let u = |k: u64| noise::unit(c.rules.seed ^ 0xa1, i as u64, k); let q = c.rot(i) * line * Quat::from_axis_angle([Vec3::X, Vec3::Y, Vec3::Z][k], std::f32::consts::TAU * (spin + loose * u(0))); let s = if p.bool("use_size") { c.rules.size_of(i) } else { 1.0 }; at.push(inv * from * Mat4::from_scale_rotation_translation(Vec3::splat(s), q, c.pos[i])); mark.push((i as f32, u(1))); }
    let mut out = repeat(now, &at); for (name, v) in [(p.str("index_layer_name"), 0), (p.str("value_layer_name"), 1)] { if !name.is_empty() { let corners = now.corners_len(); out.attributes.insert(name.into(), Attribute { domain: Domain::Corner, data: AttrData::Color(mark.iter().flat_map(|m| std::iter::repeat_n({ let x = if v == 0 { m.0 / n.max(1) as f32 } else { m.1 }; [x, x, x, 1.0] }, corners)).collect()) }); } } Ok(Some(out))
}
/// The mesh in pieces that fly with the particles (EXPLODE): each face goes with the particle born nearest to it.
pub(crate) fn explode(f: &Frame, id: Id<Object>, m: &Modifier, now: &Mesh) -> Result<Option<Mesh>> {
    let o = f.object(id)?; let Some(k) = o.modifiers.iter().position(|x| x.name == m.name) else { return Ok(None) }; let Some(index) = o.modifiers[..k].iter().filter(|m| m.kind == "PARTICLE_SYSTEM").count().checked_sub(1) else { return Err(XenError::invalid("it needs a particle system above it")) }; let Some(c) = cloud_frames(f, id, index) else { return Ok(None) }; if c.is_empty() { return Ok(None); } let name = of_kind(o, "PARTICLE_SYSTEM").nth(index).map(|m| m.name.clone()).unwrap_or_default(); let own = f.matrix(id); let p = &m.props; if p.bool("use_edge_cut") { return Err(XenError::unsupported("use_edge_cut of the explode modifier")); }
    let Some((start, first, turned)) = crate::sim::births(f, id, &name) else { return Ok(None) }; let held = cloth::group(now, p.str("vertex_group")); let flip = p.bool("invert_vertex_group"); let protect = p.f32("protect");
    let faces = now.faces_len(); let tree = xen_sim::tree::Tree::new(start.iter().map(|p| xen_sim::tree::Bounds::of(&[*p])).collect()); let who: Vec<Option<usize>> = (0..faces).into_par_iter().map(|i| { if let Some(w) = &held { let r = now.face_verts(i); let n = r.len().max(1) as f32; let a = r.iter().map(|v| w[*v as usize]).sum::<f32>() / n; let a = if flip { 1.0 - a } else { a }; if noise::unit(0xe, i as u64, 0) >= a * (1.0 - protect) + (a >= 1.0) as u8 as f32 * (1.0 - protect) { return None; } } let q = first.transform_point3(now.face_center(i)); tree.nearest(q, f32::INFINITY, |k| start[k as usize].distance_squared(q)).map(|x| x.0 as usize) }).collect();
    let inv = own.inverse(); let mut keep = vec![]; let mut group = vec![]; for (i, w) in who.iter().enumerate() { let on = match w { None => true, Some(k) => match c.state(*k) { State::Unborn => p.bool("show_unborn"), State::Alive => p.bool("show_alive"), State::Dead => p.bool("show_dead") } }; if on { keep.push(i); group.push(match w { Some(k) if c.state(*k) != State::Unborn => *k as u32, _ => u32::MAX }); } }
    let (mut out, from) = pieces(now, &keep, &group); let (rot, size) = (!c.rot.is_empty() && turned.len() == c.len(), p.bool("use_size")); out.positions.par_iter_mut().zip(&from).for_each(|(x, g)| if *g != u32::MAX { let k = *g as usize; let w = own.transform_point3(*x); let d = w - start[k]; let d = if rot { c.rot(k) * turned[k].inverse() * d } else { d }; *x = inv.transform_point3(c.pos[k] + d * if size { c.rules.size_of(k) } else { 1.0 }); }); Ok(Some(out))
}

// ---- for scripts ----
/// The particles of an object's system at a frame, None before its simulation began.
pub fn particles(doc: &Document, id: Id<Object>, index: usize, opt: &EvalOptions) -> Result<Option<Cloud>> { let mut f = Frame::new(doc, opt, true)?; f.meshes(&[id])?; Ok(cloud_frames(&f, id, index)) }
/// Hair of a system in the world: keys a guide, all guide keys, and the strands drawn.
pub fn hairs(doc: &Document, id: Id<Object>, index: usize, opt: &EvalOptions) -> Result<Option<(usize, Vec<Vec3>, Strands, Vec<[Vec3; 2]>)>> {
    let mut f = Frame::new(doc, opt, true)?; f.meshes(&[id])?; let o = f.object(id)?; let Some(name) = of_kind(o, "PARTICLE_SYSTEM").nth(index).map(|m| m.name.clone()) else { return Ok(None) }; let Some(s) = system(&f.doc, o, &name) else { return Ok(None) }; if !is_hair(&s) { return Ok(None); } let Some((mesh, own)) = crate::sim::seat(&f, id, &name) else { return Ok(None) };
    let r = rules(&f, &s)?; let g = crate::sim::hairs(&f, id, &name, &mesh, own, &r, &s); let mut st = strands(&mesh, own, &g, &r, &s, opt.render)?; for p in &mut st.points { *p = own.transform_point3(*p); } let e = emitter(&mesh, Mat4::IDENTITY); let seats = g.roots.iter().map(|x| { let n = e.point(x).1; [e.tangent(x, n), n] }).collect(); Ok(Some((g.keys.first().map_or(0, |k| k.len()), g.keys.concat(), st, seats)))
}
/// An instance that a particle system put into the scene.
#[derive(Clone, Debug)]
pub struct Sown { pub object: Id<Object>, pub by: Id<Object>, pub number: usize, pub random: u32, pub matrix: Mat4 }
pub fn sown(doc: &Document, opt: &EvalOptions) -> Result<Vec<Sown>> {
    if !doc.objects.iter().any(|(_, o)| !o.particles.is_empty()) { return Ok(vec![]); } let mut f = Frame::new(doc, opt, true)?; let mut out = vec![]; for (id, hidden) in doc.scene_objects() { let Some(o) = doc.objects.get(id) else { continue }; if o.particles.is_empty() || hidden { continue; } let made = f.meshes(&[id])?; let mut l = vec![]; let at = f.matrix(id); show(&mut f, id, at, false, &made, &mut l)?;
        out.extend(l.into_iter().filter(|i| i.object != id).map(|i| Sown { object: i.object, by: id, number: i.more.instancer.as_ref().and_then(|m| m.get("particle_index")).map_or(0, |v| v[0] as usize), random: (i.random as f64 * u32::MAX as f64) as u32, matrix: i.matrix })); } Ok(out)
}

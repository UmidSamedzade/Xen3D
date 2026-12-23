//! Smoke, fire and liquids of a document: a domain object holds the grid, others pour in, drain or stand in the way.
use crate::{cache, fields::fields, sim::{gravity, Live, Track}, world::{Frame, Made}, EvalOptions};
use rayon::prelude::*;
use std::{collections::HashMap, sync::Arc};
use xen_core::{sim::group, *};
use xen_sim::{cache::Snap, force::{self, Field, Who}, gas::{self, Gas}, grid::Dims, liquid::{self, Drop, Liquid, Spray, Tap}, voxel::{distance, Motion}};

/// Blender's time unit for fluids: a frame at 25 frames a second is a tenth of it.
const UNIT: f32 = 0.4;
/// How much of gravity full smoke or heat feels in a domain a metre wide; it falls with the domain's size. Measured.
const RISE: f32 = 5.0 / 3.0;
/// Newtons a kilogram that a field of strength 1 gives to smoke. Measured.
const PUSH: f32 = 4.8;
#[allow(clippy::large_enum_variant)]
pub(crate) enum What { Gas(Gas), Liquid(Liquid) }
type Shell = (cache::Key, Mat4, Arc<Vec<f32>>);
/// A domain as it runs.
pub(crate) struct Tank { what: What, n: [usize; 3], dx: f32, /// From cells to the domain's space.
    grid: Mat4, shells: HashMap<Id<Object>, Shell>, was: HashMap<Id<Object>, Mat4>, /// How far each cell is from what stands in the way.
    wall: Vec<f32> }

/// The settings of a fluid modifier by its type: DOMAIN, FLOW or EFFECTOR.
pub(crate) fn settings(m: &Modifier, kind: &str) -> Option<PropBag> { (m.kind == "FLUID" && m.props.str("fluid_type") == kind).then(|| group(&m.nested, "FLUID", match kind { "DOMAIN" => "domain_settings", "FLOW" => "flow_settings", _ => "effector_settings" }).into_owned()) }
pub(crate) fn domain(o: &Object) -> Option<(&Modifier, PropBag)> { o.modifiers.iter().find_map(|m| settings(m, "DOMAIN").map(|s| (m, s))) }
/// Its cache as other simulations describe theirs.
pub(crate) fn cache_bag(m: &Modifier) -> PropBag { let mut b = PropBag::new("types/PointCache"); if let Some(s) = settings(m, "DOMAIN") { let _ = b.set("frame_start", PropValue::Int(s.i32("cache_frame_start") as i64)); let _ = b.set("frame_end", PropValue::Int(s.i32("cache_frame_end") as i64)); let _ = b.set("is_baked", s.bool("has_cache_baked_data")); } b }
/// Objects that take part in a domain, with what they do.
fn parts(f: &Frame, own: Id<Object>, s: &PropBag) -> Vec<(Id<Object>, bool, PropBag)> {
    let of = |k: &str| match s.get(k).and_then(|v| v.as_ref()) { Some(DataRef::Collection(c)) => Some(f.members(c)), _ => None }; let (pour, stop) = (of("fluid_group"), of("effector_group")); let fits = |l: &Option<Vec<Id<Object>>>, i| l.as_ref().is_none_or(|l| l.contains(&i));
    f.doc.scene_objects().into_iter().map(|x| x.0).filter(|i| *i != own).flat_map(|i| { let Some(o) = f.doc.objects.get(i) else { return vec![] }; o.modifiers.iter().filter(|m| m.show_viewport).filter_map(|m| if let Some(b) = settings(m, "FLOW") { fits(&pour, i).then_some((i, true, b)) } else { settings(m, "EFFECTOR").and_then(|b| fits(&stop, i).then_some((i, false, b))) }).collect() }).collect()
}
pub(crate) fn needs(f: &Frame, own: Id<Object>, m: &Modifier) -> Vec<Id<Object>> { settings(m, "DOMAIN").map(|s| parts(f, own, &s).into_iter().map(|p| p.0).filter(|i| f.has_mesh(*i)).collect()).unwrap_or_default() }

impl Tank {
    fn new(s: &PropBag, mesh: &Mesh, own: Mat4) -> Result<Self> {
        let (lo, hi) = mesh.positions.iter().fold((Vec3::MAX, Vec3::MIN), |b, p| (b.0.min(*p), b.1.max(*p))); let wide = Vec3::new(own.x_axis.truncate().length(), own.y_axis.truncate().length(), own.z_axis.truncate().length()); let size = (hi - lo) * wide; if !size.is_finite() || size.min_element() <= 0.0 { return Err(XenError::invalid("a fluid domain needs a box with room in it")); }
        let res = s.i32("resolution_max").clamp(6, 10000); let dx = size.max_element() / res as f32; let n = size.to_array().map(|v| ((v / dx + 0.5) as usize).max(1)); if n.iter().product::<usize>() > 1 << 31 { return Err(XenError::invalid(format!("a fluid domain of {} x {} x {} cells is too large", n[0], n[1], n[2]))); }
        let grid = Mat4::from_translation(lo) * Mat4::from_scale((hi - lo) / Vec3::new(n[0] as f32, n[1] as f32, n[2] as f32)); let what = if s.str("domain_type") == "LIQUID" { What::Liquid(Liquid::new(n, dx)) } else { What::Gas(Gas::new(n, dx)) }; Ok(Self { what, n, dx, grid, shells: HashMap::new(), was: HashMap::new(), wall: vec![] })
    }
    /// Distances to an object's surface; kept while it stands still.
    fn shell(&mut self, i: Id<Object>, made: &Made, to: Mat4, band: f32) -> Arc<Vec<f32>> {
        if let Some((k, m, d)) = self.shells.get(&i) && *k == made.key && *m == to { return d.clone(); } let pos: Vec<Vec3> = made.mesh.positions.iter().map(|p| to.transform_point3(*p)).collect(); let d = Arc::new(distance(Dims(self.n), &xen_sim::cloth::triangles(&made.mesh), &pos, band)); self.shells.insert(i, (made.key, to, d.clone())); d
    }
}
fn no(what: &str, f: &Frame, i: Id<Object>) -> XenError { XenError::unsupported(format!("{what} of the fluid object '{}'", f.doc.objects.get(i).map_or("", |o| &o.name))) }
/// Cells around points, fading to their edge.
fn dust(n: Dims, pos: &[Vec3], reach: f32) -> Vec<f32> { let mut m = vec![0f32; n.len()]; let r = reach.max(0.5); for p in pos { let (lo, hi) = ((*p - r).floor().max(Vec3::ZERO), (*p + r).ceil()); for z in lo.z as usize..(hi.z.max(0.0) as usize).min(n.0[2]) { for y in lo.y as usize..(hi.y.max(0.0) as usize).min(n.0[1]) { for x in lo.x as usize..(hi.x.max(0.0) as usize).min(n.0[0]) { let d = (Vec3::new(x as f32, y as f32, z as f32) + 0.5).distance(*p); if d <= r { let i = n.at(x, y, z); m[i] = m[i].max(1.0 - 0.5 * d / r); } } } } } m }

/// Brings a domain to frame `at`: sets it up at the start, otherwise takes a step.
#[allow(clippy::too_many_arguments)]
pub(crate) fn step(f: &Frame, id: Id<Object>, m: &Modifier, t: &mut Track, now: &Made, own: Mat4, at: i32, done: &HashMap<Id<Object>, Made>) -> Result<()> {
    let Some(s) = settings(m, "DOMAIN") else { return Ok(()) }; let range = t.range; let begin = at == range.start; if begin { t.live = Some(Live::Fluid(Box::new(Tank::new(&s, &now.mesh, own)?))); } let Some(Live::Fluid(mut tank)) = t.live.take() else { return Ok(()) };
    let render = f.doc.scene.get("RenderSettings"); let fps = (render.f32("fps") / render.f32("fps_base").max(1e-6)).max(1e-3); let dt = s.f32("time_scale") / fps; let k = &mut *tank; let n = Dims(k.n); let world = own * k.grid; let cells = world.inverse(); let turn = Mat3::from_cols(own.x_axis.truncate().normalize_or(Vec3::X), own.y_axis.truncate().normalize_or(Vec3::Y), own.z_axis.truncate().normalize_or(Vec3::Z)); let back = turn.transpose();
    let w = group(&m.nested, "FLUID", "domain_settings.effector_weights").into_owned(); let g = { let g = gravity(&f.doc, &w); if f.doc.scene.get("Scene").bool("use_gravity") { g } else { Vec3::from_array(s.floats("gravity")) * w.f32("gravity") * w.f32("all").min(1.0) } }; let g = back * g;
    let dx = k.dx; let gas = matches!(k.what, What::Gas(_)); let mut pours: Vec<gas::Source> = vec![]; let mut taps: Vec<Tap> = vec![]; let mut wall: Vec<f32> = vec![]; let mut drift: Vec<Vec3> = vec![]; let mut lead: Vec<(Arc<Vec<f32>>, Motion, String)> = vec![];
    for (i, flow, b) in parts(f, id, &s) {
        let to = cells * f.matrix(i); let before = k.was.insert(i, to).unwrap_or(to); let motion = |rate: f32, base: Vec3, normal: f32, d: &Arc<Vec<f32>>| Motion { back: before * to.inverse(), rate: rate * dx * fps, base, normal, distance: d.clone() };
        if !b.bool(if flow { "use_inflow" } else { "use_effector" }) { continue; } let sd = b.f32("surface_distance"); let band = if flow && gas { (sd / 3f32.sqrt() + 2.0).max(3.0) } else { 3.0 + sd }; let from_dust = flow && b.str("flow_source") == "PARTICLES";
        let Some(made) = done.get(&i) else { continue }; let motion_of = |d: &Arc<Vec<f32>>| { let base = back * f.matrix(i).transform_vector3(Vec3::from_array(b.floats("velocity_coord"))); b.bool("use_initial_velocity").then(|| motion(b.f32("velocity_factor"), base, b.f32("velocity_normal"), d)) };
        if !flow { let d = k.shell(i, made, to, band); let open = b.bool("use_plane_init"); if b.str("effector_type") == "GUIDE" { if s.bool("use_guide") { lead.push((d.clone(), motion_guide(before, to, b.f32("velocity_factor") * k.dx * fps, &d), b.str("guide_mode").to_string())); } continue; }
            let away = if open { sd.max(0.5) } else { sd }; if wall.is_empty() { wall = vec![3.0; n.len()]; drift = vec![Vec3::ZERO; n.len()]; } let v = motion(b.f32("velocity_factor"), Vec3::ZERO, 0.0, &d); let moves = before != to; wall.par_iter_mut().zip(&mut drift).enumerate().for_each(|(c, (w, q))| { let x = if open { d[c].abs() } else { d[c] } - away; if x < *w { *w = x; if moves && x < 1.5 { *q = v.at(n, Vec3::new((c % n.0[0]) as f32, (c / n.0[0] % n.0[1]) as f32, (c / n.slab()) as f32) + 0.5); } } }); continue; }
        if b.bool("use_texture") && b.get("noise_texture").is_some_and(|v| v.as_ref().is_some()) { return Err(no("the texture", f, i)); } if !b.str("density_vertex_group").is_empty() { return Err(no("the vertex group", f, i)); }
        let kind = b.str("flow_type").to_string(); let how = b.str("flow_behavior").to_string(); let pos: Vec<Vec3> = if from_dust { let name = b.str("particle_system"); { let o = f.object(i)?; o.modifiers.iter() }.find(|m| m.kind == "PARTICLE_SYSTEM" && (name.is_empty() || crate::psys::system(&f.doc, f.doc.objects.get(i).unwrap_or(&Object::default()), &m.name).is_some_and(|s| s.sys.name == name))).and_then(|m| crate::sim::alive(f, i, &m.name)).unwrap_or_default().iter().map(|p| cells.transform_point3(*p)).collect() } else { vec![] };
        let size = if b.bool("use_particle_size") { b.f32("particle_size") } else { 0.5 };
        if gas { if kind == "LIQUID" { continue; }
            let (mask, d) = if from_dust { (dust(n, &pos, size), Arc::new(vec![])) } else { let d = k.shell(i, made, to, band); let (inside, open) = (b.f32("volume_density"), b.bool("use_plane_init")); let reach = sd / 3f32.sqrt() + 0.29; let long = (sd * 3f32.sqrt()).max(1e-6); (d.par_iter().map(|d| { let a = if *d < 0.0 && !open { inside } else { 0.0 }; if sd > 0.0 && d.abs() <= reach { a.max(1.0 - d.abs() / long) } else { a } }).collect(), d) };
            let drain = how == "OUTFLOW"; let mask = if drain { mask.par_iter().zip(&d[..]).map(|(m, d)| if *m > 0.0 || *d < 0.0 { 1.0 } else { 0.0 }).collect() } else { mask }; let smoke = kind != "FIRE"; let velocity = if d.is_empty() { None } else { motion_of(&d) };
            pours.push(gas::Source { mask, density: if smoke && !drain { b.f32("density") } else { 0.0 }, heat: if smoke && !drain { b.f32("temperature") } else { 0.0 }, fuel: if kind != "SMOKE" && !drain { b.f32("fuel_amount") } else { 0.0 }, color: Vec3::from_array(b.floats("smoke_color")), add: !b.bool("use_absolute"), drain, velocity, once: how == "GEOMETRY" });
        } else if kind == "LIQUID" {
            let d = if from_dust { Arc::new(dust(n, &pos, size).iter().map(|m| if *m > 0.0 { -*m } else { 1.0 }).collect()) } else { k.shell(i, made, to, band) }; let inside = if b.bool("use_plane_init") { let r = sd.max(1.0) * 0.5; Arc::new(d.par_iter().map(|d| d.abs() - r).collect()) } else if sd != 0.0 { let r = sd - 1.0; Arc::new(d.par_iter().map(|d| d - r.max(0.0)).collect()) } else { d.clone() };
            taps.push(Tap { inside, velocity: motion_of(&d), once: how == "GEOMETRY", drain: how == "OUTFLOW" });
        }
    }
    let push: Vec<Field> = if begin { vec![] } else { fields(f, id, &w, done)? }; let who = Who { time: at as f32 / fps, ..Default::default() }; let feel = |p: Vec3, v: Vec3| back * force::sum(&push, u32::MAX, world.transform_point3(p), turn * v, &who) * PUSH; let feel: Option<&(dyn Fn(Vec3, Vec3) -> Vec3 + Sync)> = if push.is_empty() { None } else { Some(&feel) };
    let side = |k: &str| s.bool(&format!("use_collision_border_{k}")); let closed = [side("left"), side("right"), side("front"), side("back"), side("bottom"), side("top")]; let steady = !s.bool("use_adaptive_timesteps"); let least = s.i32("timesteps_min").max(1) as u32; let most = if steady { least } else { s.i32("timesteps_max").max(1) as u32 };
    if s.bool("use_guide") && s.str("guide_source") == "DOMAIN" { return Err(XenError::unsupported("guiding a fluid by another domain")); }
    match &mut k.what {
        What::Gas(x) => {
            let big = k.dx * k.n.iter().copied().max().unwrap_or(1) as f32; let lift = RISE / (big * UNIT * UNIT * 9.81); let adaptive = s.bool("use_adaptive_domain"); let fine = if s.bool("use_noise") { s.i32("noise_scale").clamp(1, 10) as usize } else { 1 }; let color = Vec3::from_array(s.floats("flame_smoke_color"));
            let r = gas::Rules { rise: s.f32("alpha") * lift, warmth: s.f32("beta") * lift, gravity: g, vorticity: s.f32("vorticity"), dissolve: s.bool("use_dissolve_smoke").then(|| (s.i32("dissolve_speed") as f32, s.bool("use_dissolve_smoke_log"))), burn: s.f32("burning_rate") / UNIT, smoke: s.f32("flame_smoke"), flame_vorticity: s.f32("flame_vorticity"), ignition: s.f32("flame_ignition"), hottest: s.f32("flame_max_temp"), smoke_color: color, closed, cfl: if steady { 0.0 } else { s.f32("cfl_condition") }, least, most, adaptive: true, margin: if adaptive { s.i32("adapt_margin").max(1) as usize } else { 8 }, threshold: if adaptive { s.f32("adapt_threshold") } else { 1e-4 }, fine, detail: s.f32("noise_strength"), detail_scale: s.f32("noise_pos_scale"), detail_speed: s.f32("noise_time_anim") / UNIT, guide: lead_of(&lead, n, &s) };
            let wall = (!wall.is_empty()).then_some(gas::Wall { distance: wall, velocity: drift }); x.step(dt, &r, &pours, wall.as_ref(), feel); t.frames.put(at, keep_gas(x))?; k.wall = wall.map(|w| w.distance).unwrap_or_default();
        }
        What::Liquid(x) => {
            if !lead.is_empty() { return Err(XenError::unsupported("guides in a liquid domain")); } let on = |k: &str| s.bool(k); let foam = [on("use_spray_particles"), on("use_foam_particles"), on("use_bubble_particles")]; let p = |k: &str| s.f32(&format!("sndparticle_{k}")); let count = |k: &str| s.i32(&format!("sndparticle_{k}")) as f32;
            let spray = foam.iter().any(|x| *x).then(|| Spray { crest: [p("potential_min_wavecrest"), p("potential_max_wavecrest")], trapped: [p("potential_min_trappedair"), p("potential_max_trappedair")], energy: [p("potential_min_energy"), p("potential_max_energy")], crest_rate: count("sampling_wavecrest"), trapped_rate: count("sampling_trappedair"), life: [p("life_min"), p("life_max")], buoyancy: p("bubble_buoyancy"), drag: p("bubble_drag"), spray: foam[0], foam: foam[1], bubbles: foam[2] });
            let limit = match s.i32("sys_particle_maximum") { n if n > 0 => n as usize, _ => 200_000_000 }; let r = liquid::Rules { gravity: g, flip: s.f32("flip_ratio"), apic: s.str("simulation_method") == "APIC", per_edge: s.i32("particle_number").clamp(1, 5) as usize, scatter: s.f32("particle_randomness"), viscosity: if on("use_viscosity") { s.f32("viscosity_value") } else if on("use_diffusion") { s.f32("viscosity_base") * 10f32.powi(-s.i32("viscosity_exponent")) } else { 0.0 }, tension: if on("use_diffusion") { s.f32("surface_tension") } else { 0.0 }, closed, cfl: if steady { 1e9 } else { s.f32("cfl_condition") }, least, most, most_particles: limit, spray };
            let wall = (!wall.is_empty()).then_some(liquid::Wall { distance: wall, velocity: drift }); if begin { x.pour_all(&r, &taps, wall.as_ref()); } else { x.step(dt, &r, &taps, wall.as_ref(), feel); } t.frames.put(at, keep_liquid(x, &s, wall.as_ref(), k.grid)?)?;
        }
    }
    t.at = at; t.live = Some(Live::Fluid(tank)); Ok(())
}
fn motion_guide(before: Mat4, to: Mat4, rate: f32, d: &Arc<Vec<f32>>) -> Motion { Motion { back: before * to.inverse(), rate, base: Vec3::ZERO, normal: 0.0, distance: d.clone() } }
/// The wished speed in metres a second by cell, with how much it counts.
fn lead_of(l: &[(Arc<Vec<f32>>, Motion, String)], n: Dims, s: &PropBag) -> Option<gas::Guide> {
    if l.is_empty() { return None; } let speed = s.f32("guide_vel_factor"); let want: Vec<[f32; 4]> = (0..n.len()).into_par_iter().map(|c| { let p = Vec3::new((c % n.0[0]) as f32, (c / n.0[0] % n.0[1]) as f32, (c / n.slab()) as f32) + 0.5; let mut v = Vec3::ZERO; let mut on = 0.0; for (d, m, how) in l { if d[c] > 0.5 { continue; } let x = m.at(n, p) * speed; match how.as_str() { "MAXIMUM" => if x.length() > v.length() || on == 0.0 { v = x; }, "MINIMUM" => if x.length() < v.length() || on == 0.0 { v = x; }, "AVERAGED" => v = if on == 0.0 { x } else { (v + x) * 0.5 }, _ => v = x } on = 1.0; } [v.x, v.y, v.z, on] }).collect(); Some(gas::Guide { want, lag: s.f32("guide_alpha").max(0.0), blur: s.i32("guide_beta").max(1) as usize })
}
fn keep_gas(g: &Gas) -> Snap {
    let mut s = Snap::default().with_u32("grid", [g.from, g.whole].concat().into_iter().map(|v| v as u32).collect()); for k in ["density", "heat", "flame"] { if let Some((n, fine, v)) = g.field(k) { s = s.with_u32(&format!("{k}#"), vec![n[0] as u32, n[1] as u32, n[2] as u32, fine as u32]).with(k, v); } } let (n, v) = g.vectors(false); let dims = vec![n[0] as u32, n[1] as u32, n[2] as u32, 1]; s = s.with_u32("velocity#", dims.clone()).with("velocity", v); if g.colored { s = s.with_u32("color#", dims).with("color", g.vectors(true).1); } s
}
fn keep_liquid(x: &Liquid, s: &PropBag, wall: Option<&liquid::Wall>, grid: Mat4) -> Result<Snap> {
    let place = |p: Vec3| grid.transform_point3(p - 1.0); let speed = |v: Vec3| v * x.dx; let mut out = Snap::default().with_vec3("water", &x.pos.par_iter().map(|p| place(*p)).collect::<Vec<_>>()).with_vec3("water_v", &x.vel.par_iter().map(|v| speed(*v)).collect::<Vec<_>>());
    for (k, w) in [("spray", Drop::Spray), ("foam", Drop::Foam), ("bubble", Drop::Bubble)] { let l: Vec<_> = x.drops.iter().filter(|d| d.3 == w).collect(); if !l.is_empty() { out = out.with_vec3(k, &l.iter().map(|d| place(d.0)).collect::<Vec<_>>()).with_vec3(&format!("{k}_v"), &l.iter().map(|d| speed(d.1)).collect::<Vec<_>>()).with(&format!("{k}_life"), l.iter().map(|d| d.2).collect()); } }
    if s.bool("use_mesh") { let k = s.i32("mesh_scale").clamp(1, 10) as usize; let (n, mut a) = x.surface(k, s.f32("mesh_particle_radius"), wall); for _ in 0..(s.i32("mesh_smoothen_pos") + s.i32("mesh_smoothen_neg")).clamp(0, 8) { a = soften(n, &a); }
        let m = xen_sim::skin(n, a, 1.0)?; let fine = grid * Mat4::from_scale(Vec3::splat(1.0 / k as f32)); out = out.with_vec3("mesh", &m.positions.par_iter().map(|p| fine.transform_point3(*p)).collect::<Vec<_>>()).with_u32("corners", m.corner_vert.clone()).with_u32("faces", m.face_offsets.clone());
        if s.bool("use_speed_vectors") { let v: Vec<Vec3> = m.positions.par_iter().map(|p| speed(x.u.at(x.d, *p / k as f32 + 1.0))).collect(); out = out.with_vec3("mesh_v", &v); } }
    Ok(out)
}
/// Half of each value from its six neighbours.
fn soften(n: [usize; 3], a: &[f32]) -> Vec<f32> { let d = Dims(n); let s = d.step(); let mut o = a.to_vec(); if n.iter().all(|n| *n > 2) { xen_sim::grid::each(d, xen_sim::grid::Span::inner(d), &mut o, |i, _, _, _, o| *o = a[i] * 0.5 + s.iter().map(|s| a[i - s] + a[i + s]).sum::<f32>() / 12.0); } o }

/// The liquid's surface as the domain's mesh; None: the domain stays as it is.
pub(crate) fn mesh(t: &Track, frame: f32, now: &Made) -> Result<Option<Made>> {
    let Some(k) = at(t, frame) else { return Ok(None) }; let Some(s) = t.frames.get(k)? else { return Ok(None) }; if s.u32s("faces").is_empty() { return Ok(None); }
    let mut m = Mesh { name: now.mesh.name.clone(), materials: now.mesh.materials.clone(), positions: s.vec3s("mesh").to_vec(), corner_vert: s.u32s("corners").to_vec(), face_offsets: s.u32s("faces").to_vec(), ..Default::default() }; m.rebuild_edges(); if let Some(Attribute { data: AttrData::Bool(b), .. }) = now.mesh.attributes.get("sharp_face") && b.iter().any(|b| *b) { let n = m.faces_len(); m.attributes.insert("sharp_face".into(), Attribute { domain: Domain::Face, data: AttrData::Bool(vec![true; n]) }); } let v = s.vec3s("mesh_v"); if !v.is_empty() { m.attributes.insert("velocity".into(), Attribute { domain: Domain::Point, data: AttrData::Float3(v.to_vec()) }); } let m = Arc::new(m); Ok(Some(Made { key: cache::name(&m), mesh: m, volumes: None }))
}
fn at(t: &Track, frame: f32) -> Option<i32> { let a = frame.floor() as i32; (a >= t.range.start).then(|| t.frames.before(a)).flatten() }
/// What a domain holds at the frame.
pub(crate) fn held(f: &Frame, id: Id<Object>, name: &str) -> Option<Arc<Snap>> { crate::sim::at_track(f, id, name, |t| { let k = at(t, f.frame())?; t.frames.get(k).ok()? }) }
/// The grids of a gas domain for the renderers.
pub(crate) fn volumes(f: &Frame, id: Id<Object>) -> Option<Arc<Vec<VolumeGrid>>> {
    let o = f.doc.objects.get(id)?; let (m, set) = domain(o)?; if set.str("domain_type") != "GAS" { return None; } let s = held(f, id, &m.name)?; let mesh = crate::sim::seat(f, id, &m.name)?.0; let (lo, hi) = mesh.positions.iter().fold((Vec3::MAX, Vec3::MIN), |b, p| (b.0.min(*p), b.1.max(*p))); let g = s.u32s("grid"); if g.len() < 6 { return None; } let v = |i: usize| Vec3::new(g[i] as f32, g[i + 1] as f32, g[i + 2] as f32); let cell = (hi - lo) / v(3);
    let mut out = vec![]; for (k, names, channels) in [("density", &["density"][..], 1u8), ("heat", &["heat"], 1), ("flame", &["flame"], 1), ("color", &["color"], 3), ("velocity", &["velocity"], 3)] { let d = s.u32s(&format!("{k}#")); let a = s.f32s(k); if d.len() < 4 || a.is_empty() { continue; } let fine = cell / d[3] as f32; let matrix = Mat4::from_translation(lo + v(0) * cell + fine * 0.5) * Mat4::from_scale(fine); let values = Arc::new(a.to_vec()); if k == "flame" { let (a, b) = (set.f32("flame_ignition"), set.f32("flame_max_temp")); out.push(VolumeGrid { name: "temperature".into(), dims: [d[0], d[1], d[2]], matrix, channels, values: Arc::new(values.iter().map(|f| if *f > 0.0 { a + f * (b - a) } else { 0.0 }).collect()), ..Default::default() }); } for n in names { out.push(VolumeGrid { name: n.to_string(), dims: [d[0], d[1], d[2]], matrix, channels, values: values.clone(), ..Default::default() }); } } (!out.is_empty()).then(|| Arc::new(out))
}
/// A domain's grids or drops at the document's frame, for scripts.
pub fn fluid(doc: &Document, id: Id<Object>, opt: &EvalOptions) -> Result<Option<Arc<Snap>>> { let mut f = Frame::new(doc, opt, true)?; f.meshes(&[id])?; let o = f.object(id)?; let Some((m, _)) = domain(o) else { return Ok(None) }; let n = m.name.clone(); Ok(held(&f, id, &n)) }
/// Cells of a domain as it stands: how many each way, and its cell size in metres.
pub fn cells(doc: &Document, id: Id<Object>, opt: &EvalOptions) -> Result<Option<([usize; 3], f32)>> { let mut f = Frame::new(doc, opt, true)?; let made = f.meshes(&[id])?; let o = f.object(id)?; let Some((m, s)) = domain(o) else { return Ok(None) }; let Some(mesh) = crate::sim::seat(&f, id, &m.name).map(|x| x.0).or_else(|| made.get(&id).map(|m| m.mesh.clone())) else { return Ok(None) }; let t = Tank::new(&s, &mesh, f.matrix(id))?; Ok(Some((t.n, t.dx))) }

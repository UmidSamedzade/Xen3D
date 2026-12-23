//! Dynamic paint on vertices: brushes that touch a canvas leave colour, dents, weights or waves.
use crate::{cache, sim::{Live, Track}, world::{Frame, Made}};
use rayon::prelude::*;
use std::{collections::HashMap, sync::Arc};
use xen_core::{sim::group, *};
use xen_sim::{cache::Snap, contact::Surface};

/// How fast a logarithmic change over N frames runs: what is left after a frame is exp(-FADE / N). Measured.
const FADE: f32 = 5.74;
/// Speed of waves in canvas widths a frame, squared; pull of the spring and the share a push leaves as speed. Measured.
const SPEED2: f32 = 7.8e-5;
const SPRING: f32 = 0.056;
const SHOVE: f32 = 0.04;

/// What one surface of a canvas remembers of each vertex.
#[derive(Clone, Default)]
pub(crate) struct Coat { /// Dry colour with its strength, then the wet one.
    color: Vec<[f32; 4]>, fresh: Vec<[f32; 4]>, wet: Vec<f32>, height: Vec<f32>, speed: Vec<f32>, /// How deep brushes were in the frame before.
    deep: Vec<f32> }
#[derive(Default)]
pub(crate) struct Paint { coats: Vec<Coat>, /// Brushes as they were a frame ago.
    was: HashMap<Id<Object>, Vec<Vec3>> }
struct Brush { surface: Option<Surface>, points: Vec<(Vec3, f32)>, set: PropBag }
/// One place's share of a brush: strength 0 to 1 and depth below its surface.
#[derive(Clone, Copy, Default)]
struct Touch { share: f32, depth: f32 }

fn canvas(m: &Modifier) -> Option<&PropBag> { (m.kind == "DYNAMIC_PAINT").then(|| m.nested.get("canvas_settings")).flatten() }
fn surfaces(m: &Modifier) -> Vec<PropBag> { let n = canvas(m).and_then(|c| c.values.get("canvas_surfaces")).and_then(|v| v.as_f64()).unwrap_or(0.0).clamp(0.0, 256.0) as usize; (0..n).map(|i| group(&m.nested, "DYNAMIC_PAINT", &format!("canvas_settings.canvas_surfaces.{i}")).into_owned()).collect() }
pub(crate) fn is_canvas(m: &Modifier) -> bool { canvas(m).is_some() }
/// The frames of all surfaces together.
pub(crate) fn cache_bag(m: &Modifier) -> PropBag {
    let mut b = PropBag::new("types/PointCache"); let l = surfaces(m); if let (Some(a), Some(z)) = (l.iter().map(|s| s.i32("frame_start")).min(), l.iter().map(|s| s.i32("frame_end")).max()) { b.set_raw("frame_start", a as i64); b.set_raw("frame_end", z as i64); } b.set_raw("is_baked", m.nested.get("point_cache").is_some_and(|c| c.bool("is_baked"))); b
}
/// A brush paints only while its modifier shows the brush settings, as in Blender.
fn brushes(f: &Frame, own: Id<Object>, within: Option<Id<Collection>>) -> Vec<(Id<Object>, PropBag)> {
    let only = within.map(|c| f.members(c)); f.doc.scene_objects().into_iter().map(|x| x.0).filter(|i| *i != own && only.as_ref().is_none_or(|l| l.contains(i))).filter_map(|i| f.doc.objects.get(i)?.modifiers.iter().find(|m| m.show_viewport && m.kind == "DYNAMIC_PAINT" && m.props.str("ui_type") == "BRUSH" && m.nested.contains_key("brush_settings")).map(|m| (i, group(&m.nested, "DYNAMIC_PAINT", "brush_settings").into_owned()))).collect()
}
pub(crate) fn needs(f: &Frame, own: Id<Object>, m: &Modifier) -> Vec<Id<Object>> { if is_canvas(m) { brushes(f, own, None).into_iter().map(|b| b.0).filter(|i| f.has_mesh(*i)).collect() } else { vec![] } }
fn no(what: &str) -> XenError { XenError::unsupported(format!("dynamic paint with {what}")) }

impl Brush {
    fn touch(&self, p: Vec3, n: Vec3, reach: f32, grow: f32) -> Touch {
        let s = &self.set; let far = s.f32("paint_distance") * reach; let fall = |d: f32| if s.str("proximity_falloff") == "CONSTANT" { (d <= far) as u8 as f32 } else { (1.0 - d / far.max(1e-6)).clamp(0.0, 1.0) };
        match s.str("paint_source") {
            "PARTICLE_SYSTEM" | "POINT" => { let points = s.str("paint_source") == "POINT"; let mut t = Touch::default(); for (q, r) in &self.points { let d = q.distance(p); let k = if points { fall(d) } else { let (hard, soft) = (r * grow, s.f32("smooth_radius") * grow); if d <= hard { 1.0 } else { (1.0 - (d - hard) / soft.max(1e-6)).max(0.0) } }; t.share = t.share.max(k); if !points { t.depth = t.depth.max(r * grow - d); } } t.depth = t.depth.max(0.0); t }
            kind => { let Some(w) = &self.surface else { return Touch::default() }; let within = kind != "DISTANCE"; let near = kind != "VOLUME"; let b = w.bounds(); let room = if near { far } else { 0.0 }; if (0..3).any(|a| p[a] < b.lo[a] - room - 1e-4 || p[a] > b.hi[a] + room + 1e-4) { return Touch::default(); }
                let Some((q, inside, _)) = w.nearest(p, 1.0, f32::INFINITY) else { return Touch::default() }; let mut t = Touch::default(); if within && inside { t.share = 1.0; // Down to where the brush ends below the canvas.
                    let end = p - n * ((b.hi - b.lo).length() + 1.0); t.depth = w.strike(p, end, 1e-5).map_or(0.0, |h| h.0 * (end - p).length()); if s.bool("invert_proximity") && near { t.share = 1.0 - fall(q.distance(p)); } if s.bool("use_negative_volume") { t.share = 0.0; } }
                else if near { t.share = fall(q.distance(p)); } else if s.bool("use_negative_volume") { t.share = 1.0; } t }
        }
    }
}
/// Brings a canvas to frame `at`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn step(f: &Frame, id: Id<Object>, m: &Modifier, t: &mut Track, now: &Made, own: Mat4, at: i32, done: &HashMap<Id<Object>, Made>) -> Result<()> {
    let list = surfaces(m); if at == t.range.start { t.live = Some(Live::Paint(Box::default())); } let Some(Live::Paint(mut paint)) = t.live.take() else { return Ok(()) }; let mesh = &now.mesh; let n = mesh.verts_len(); if paint.coats.len() != list.len() || paint.coats.iter().any(|c| c.wet.len() != n) { paint.coats = list.iter().map(|s| start(s, mesh)).collect::<Result<_>>()?; }
    let pos: Vec<Vec3> = mesh.positions.iter().map(|p| own.transform_point3(*p)).collect(); let up = own.inverse().transpose(); let normals: Vec<Vec3> = mesh.vertex_normals().iter().map(|v| up.transform_vector3(*v).normalize_or(Vec3::Z)).collect(); let mut seen: HashMap<Id<Object>, Vec<Vec3>> = HashMap::new(); let mut snap = Snap::default();
    for (i, s) in list.iter().enumerate() {
        if !s.bool("is_active") || at < s.i32("frame_start") || at > s.i32("frame_end") { keep(&mut snap, i, &paint.coats[i], s); continue; } if s.str("surface_format") != "VERTEX" { return Err(no("an image sequence as surface format")); } for k in ["use_spread", "use_drip", "use_shrink"] { if s.str("surface_type") == "PAINT" && s.bool(k) { return Err(no(&k[4..])); } }
        let within = match s.get("brush_collection").and_then(|v| v.as_ref()) { Some(DataRef::Collection(c)) => Some(c), _ => None }; let brushes = brushes(f, id, within); let steps = s.i32("frame_substeps").clamp(0, 20) as usize + 1; let share = 1.0 / steps as f32; let wave = s.str("surface_type") == "WAVE"; let net = wave.then(|| Net::new(mesh, &pos));
        for k in 1..=steps {
            let to = k as f32 * share; let coat = &mut paint.coats[i]; fade(coat, s, share); let mut deepest = vec![0f32; n];
            for (b, set) in &brushes {
                for k in ["use_smudge", "use_velocity_alpha", "use_velocity_color", "use_velocity_depth"] { if set.bool(k) { return Err(no(&k[4..].replace('_', " "))); } } if set.str("proximity_falloff") == "RAMP" { return Err(no("a ramp for the falloff")); }
                let place = f.matrix(*b); let source = set.str("paint_source"); let brush = if source == "POINT" { Brush { surface: None, points: vec![(place.w_axis.truncate(), 0.0)], set: set.clone() } } else if source == "PARTICLE_SYSTEM" { let o = f.object(*b)?; let name = set.str("particle_system"); let Some(m) = o.modifiers.iter().find(|m| m.kind == "PARTICLE_SYSTEM" && (name.is_empty() || crate::psys::system(&f.doc, o, &m.name).is_some_and(|s| s.sys.name == name))) else { continue }; let r = if set.bool("use_particle_radius") { crate::psys::system(&f.doc, o, &m.name).map_or(0.05, |s| s.settings.props.f32("particle_size")) } else { set.f32("solid_radius") }; Brush { surface: None, points: crate::sim::alive(f, *b, &m.name).unwrap_or_default().into_iter().map(|p| (p, r)).collect(), set: set.clone() } }
                else { let Some(made) = done.get(b) else { continue }; let p = seen.entry(*b).or_insert_with(|| made.mesh.positions.iter().map(|p| place.transform_point3(*p)).collect()).clone(); let p = match paint.was.get(b) { Some(w) if to < 1.0 && w.len() == p.len() => w.iter().zip(&p).map(|(a, b)| a.lerp(*b, to)).collect(), _ => p }; Brush { surface: Some(Surface::new(xen_sim::cloth::triangles(&made.mesh), p)), points: vec![], set: set.clone() } };
                let (reach, grow) = (s.f32("brush_radius_scale"), s.f32("brush_radius_scale")); let force = s.f32("brush_influence_scale"); let hit: Vec<Touch> = pos.par_iter().zip(&normals).with_min_len(64).map(|(p, n)| { let mut t = brush.touch(*p, *n, reach, grow); t.share = (t.share * force).clamp(0.0, 1.0); t }).collect(); press(coat, s, set, &hit, &mut deepest);
            }
            if let Some(net) = &net { ripple(coat, s, net, share); } coat.deep = deepest;
        }
        keep(&mut snap, i, &paint.coats[i], s);
    }
    paint.was = seen; t.frames.put(at, snap)?; t.at = at; t.live = Some(Live::Paint(paint)); Ok(())
}
fn start(s: &PropBag, m: &Mesh) -> Result<Coat> {
    let n = m.verts_len(); let mut c = Coat { color: vec![[0.0; 4]; n], fresh: vec![[0.0; 4]; n], wet: vec![0.0; n], height: vec![0.0; n], speed: vec![0.0; n], deep: vec![0.0; n] }; if s.str("surface_type") == "PAINT" { match s.str("init_color_type") { "COLOR" => c.color = vec![s.floats("init_color"); n], "VERTEX_COLOR" => { let name = s.str("init_layername"); if let Some(a) = m.attributes.get(name) { let at: Vec<Option<usize>> = match a.domain { Domain::Point => (0..n).map(Some).collect(), Domain::Corner => { let mut l = vec![None; n]; for (i, v) in m.corner_vert.iter().enumerate() { l[*v as usize] = Some(i); } l } _ => vec![None; n] }; for (o, i) in c.color.iter_mut().zip(at) { if let Some(i) = i { *o = match &a.data { AttrData::Color(v) => v[i], AttrData::ByteColor(v) => v[i].map(|x| x as f32 / 255.0), _ => *o }; } } } } "TEXTURE" => return Err(no("a texture as the first colour")), _ => {} } } Ok(c)
}
/// Paint dries, then fades, over a share of a frame.
fn fade(c: &mut Coat, s: &PropBag, share: f32) {
    let run = |v: &mut f32, n: f32, log: bool| { let n = n.max(1e-3); *v = if log { *v * (-FADE * share / n).exp() } else { (*v - share / n).max(0.0) }; if *v < 1.0 / 512.0 { *v = 0.0; } }; let (dry, dry_n, dry_log) = (s.bool("use_drying"), s.i32("dry_speed") as f32, s.bool("use_dry_log")); let (gone, gone_n, gone_log) = (s.bool("use_dissolve"), s.i32("dissolve_speed") as f32, s.bool("use_dissolve_log")); let kind = s.str("surface_type");
    if kind == "PAINT" { c.wet.par_iter_mut().zip(&mut c.fresh).zip(&mut c.color).for_each(|((w, wet), dry_c)| { if *w > 0.0 && dry { let old = *w; run(w, dry_n, dry_log); if *w == 0.0 || old > 0.0 && *w <= 0.0 { *dry_c = over(*wet, *dry_c); *wet = [0.0; 4]; } } if gone { run(&mut dry_c[3], gone_n, gone_log); run(&mut wet[3], gone_n, gone_log); } }); }
    else if gone && kind != "WAVE" { c.height.par_iter_mut().for_each(|h| run(h, gone_n, gone_log)); }
}
/// One colour laid over another.
fn over(a: [f32; 4], b: [f32; 4]) -> [f32; 4] { let k = a[3] + b[3] * (1.0 - a[3]); if k <= 0.0 { return [0.0; 4]; } let m = |i: usize| (a[i] * a[3] + b[i] * b[3] * (1.0 - a[3])) / k; [m(0), m(1), m(2), k] }
fn press(c: &mut Coat, s: &PropBag, b: &PropBag, hit: &[Touch], deepest: &mut [f32]) {
    match s.str("surface_type") {
        "PAINT" => { let (alpha, wet, whole, erase) = (b.f32("paint_alpha"), b.f32("paint_wetness"), b.bool("use_absolute_alpha"), b.bool("use_paint_erase")); let ink: [f32; 3] = b.floats("paint_color"); c.fresh.par_iter_mut().zip(&mut c.color).zip(&mut c.wet).zip(hit).for_each(|(((wet_c, dry_c), w), h)| { let k = h.share * alpha; if h.share <= 0.0 { return; }
            if erase { for v in [&mut wet_c[3], &mut dry_c[3]] { *v = if whole { v.min(1.0 - k) } else { *v * (1.0 - k) }; } *w = w.min(1.0 - k); return; } let new = [ink[0], ink[1], ink[2], k]; *wet_c = if whole { let mix = if wet_c[3] > 0.0 { k / (k + wet_c[3]).max(1e-6) } else { 1.0 }; let m = |i: usize| wet_c[i] + (new[i] - wet_c[i]) * mix.max(k); [m(0), m(1), m(2), wet_c[3].max(k)] } else { over(new, *wet_c) }; *w = w.max(h.share * wet); if *w <= 0.0 { *dry_c = over(*wet_c, *dry_c); *wet_c = [0.0; 4]; } }); }
        "WEIGHT" => { let erase = b.bool("use_paint_erase"); let alpha = b.f32("paint_alpha"); c.height.par_iter_mut().zip(hit).for_each(|(h, t)| { let k = t.share * alpha; *h = if erase { h.min(1.0 - k) } else if b.bool("use_absolute_alpha") { h.max(k) } else { (*h + k).min(1.0) }; }); }
        "DISPLACE" => { let top = s.f32("depth_clamp"); let more = s.bool("use_incremental_displace"); let erase = b.bool("use_paint_erase"); c.height.par_iter_mut().zip(hit).zip(&c.deep).zip(deepest).for_each(|(((h, t), old), d)| { *d = d.max(t.depth); if t.share <= 0.0 { return; } if erase { *h = h.min(1.0 - t.share); return; } *h = if more { *h + (t.depth - old).max(0.0) } else { h.max(t.depth) }; if top > 0.0 { *h = h.min(top); } }); }
        _ => { let (kind, k, top) = (b.str("wave_type"), b.f32("wave_factor"), b.f32("wave_clamp")); c.height.par_iter_mut().zip(&mut c.speed).zip(hit).zip(&c.deep).zip(deepest).for_each(|((((h, v), t), old), d)| { let deep = if top > 0.0 { t.depth.min(top) } else { t.depth }; let deep = if b.bool("use_paint_erase") { 0.0 } else { deep }; *d = d.max(deep); if t.share <= 0.0 { return; } match kind { "REFLECT" => { *h = 0.0; *v = 0.0; } "DEPTH" => { *h = -deep * k; *v = 0.0; } "FORCE" => *v = v.min(-deep * k * SHOVE), _ => *h -= (deep - old).max(0.0) * k } }); }
    }
}
/// Who lies beside whom on the canvas, with one over the distance squared.
struct Net { at: Vec<u32>, to: Vec<(u32, f32)>, size: f32, edge: Vec<bool> , width: f32 }
impl Net {
    fn new(m: &Mesh, pos: &[Vec3]) -> Self {
        let n = pos.len(); let mut at = vec![0u32; n + 1]; for e in &m.edges { for v in e { at[*v as usize + 1] += 1; } } for i in 0..n { at[i + 1] += at[i]; } let mut next = at.clone(); let mut to = vec![(0, 0.0); m.edges.len() * 2]; let mut sum = 0f64; for e in &m.edges { let [a, b] = [e[0], e[1]]; let d = pos[a as usize].distance(pos[b as usize]).max(1e-6); sum += d as f64; for (i, j) in [(a, b), (b, a)] { let k = &mut next[i as usize]; to[*k as usize] = (j, 1.0 / (d * d)); *k += 1; } }
        let mut used = vec![0u8; m.edges.len()]; for e in &m.corner_edge { let u = &mut used[*e as usize]; *u = u.saturating_add(1); } let mut edge = vec![false; n]; for (e, u) in m.edges.iter().zip(&used) { if *u < 2 { edge[e[0] as usize] = true; edge[e[1] as usize] = true; } } let (lo, hi) = pos.iter().fold((Vec3::MAX, Vec3::MIN), |b, p| (b.0.min(*p), b.1.max(*p))); Self { at, to, size: (hi - lo).max_element().max(1e-6), edge, width: (sum / m.edges.len().max(1) as f64) as f32 }
    }
}
fn ripple(c: &mut Coat, s: &PropBag, net: &Net, share: f32) {
    let pace = s.f32("wave_speed") * s.f32("wave_timescale") * share; let c2 = SPEED2 * net.size * net.size; let steps = ((c2.sqrt() * pace / (net.width * 0.35)).ceil() as usize).clamp(2, 200); let dt = s.f32("wave_timescale") * share / steps as f32; let c2 = c2 * s.f32("wave_speed").powi(2); let pull = s.f32("wave_spring") * SPRING; let calm = (-1.2 * s.f32("wave_damping") * dt).exp(); let open = s.bool("use_wave_open_border");
    for _ in 0..steps { let h = &c.height; let old = &c.speed; let v: Vec<f32> = old.par_iter().enumerate().with_min_len(512).map(|(i, v)| { let l = &net.to[net.at[i] as usize..net.at[i + 1] as usize]; if l.is_empty() { return 0.0; } let bend: f32 = l.iter().map(|(j, w)| (h[*j as usize] - h[i]) * w).sum::<f32>() * 4.0 / l.len().max(4) as f32; let k = if open && net.edge[i] { 0.5 } else { 1.0 }; (v + (bend * c2 - h[i] * pull) * dt) * calm * k }).collect(); c.speed = v; let v = &c.speed; c.height.par_iter_mut().zip(v).for_each(|(h, v)| *h += v * dt); }
}
fn keep(o: &mut Snap, i: usize, c: &Coat, s: &PropBag) {
    let s = match s.str("surface_type") { "PAINT" => std::mem::take(o).with(&format!("{i}.color"), c.fresh.iter().zip(&c.color).flat_map(|(a, b)| over(*a, *b)).collect()).with(&format!("{i}.wet"), c.wet.clone()), _ => std::mem::take(o).with(&format!("{i}.height"), c.height.clone()) }; *o = s;
}
/// The canvas with what the brushes left on it.
pub(crate) fn mesh(t: &Track, m: &Modifier, frame: f32, now: &Made) -> Result<Option<Made>> {
    let a = frame.floor() as i32; if a < t.range.start { return Ok(None); } let Some(k) = t.frames.before(a) else { return Ok(None) }; let Some(s) = t.frames.get(k)? else { return Ok(None) }; let mut o = (*now.mesh).clone(); let n = o.verts_len();
    for (i, set) in surfaces(m).iter().enumerate() {
        if !set.bool("is_active") { continue; } let h = s.f32s(&format!("{i}.height")); let color = s.f32s(&format!("{i}.color")); if h.len() != n && color.len() != n * 4 { return Err(XenError::invalid(format!("its paint is of {} vertices and the mesh has {n}; go back to frame {}", h.len().max(color.len() / 4), t.range.start))); }
        match set.str("surface_type") {
            "PAINT" => { let at: Vec<u32> = o.corner_vert.clone(); let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8; let mut put = |name: &str, on: bool, f: &dyn Fn(usize) -> [f32; 4]| { if !on || name.is_empty() { return; } let v: Vec<[f32; 4]> = at.iter().map(|v| f(*v as usize)).collect(); let (domain, data) = match o.attributes.get(name) { Some(Attribute { domain: Domain::Point, data }) => { let v: Vec<[f32; 4]> = (0..n).map(f).collect(); (Domain::Point, if matches!(data, AttrData::Color(_)) { AttrData::Color(v) } else { AttrData::ByteColor(v.iter().map(|c| c.map(byte)).collect()) }) } Some(Attribute { data: AttrData::Color(_), .. }) => (Domain::Corner, AttrData::Color(v)), _ => (Domain::Corner, AttrData::ByteColor(v.iter().map(|c| c.map(byte)).collect())) }; o.attributes.insert(name.into(), Attribute { domain, data }); };
                put(set.str("output_name_a"), set.bool("use_output_a"), &|v| std::array::from_fn(|k| color[v * 4 + k])); let wet = s.f32s(&format!("{i}.wet")); let b = set.str("output_name_b"); let there = now.mesh.attributes.contains_key(b); put(b, set.bool("use_output_b") || there, &|v| [wet[v], wet[v], wet[v], 1.0]); }
            "WEIGHT" => { let name = set.str("output_name_a"); let name = if name.is_empty() { "dp_weight" } else { name }; let g = o.vertex_groups.iter().position(|g| g == name).unwrap_or_else(|| { o.vertex_groups.push(name.into()); o.vertex_groups.len() - 1 }) as u16; o.weights.resize(n, Default::default()); for (w, h) in o.weights.iter_mut().zip(h) { w.retain(|x| x.0 != g); if *h > 0.0 { w.push((g, *h)); } } }
            _ => { let normals = now.mesh.vertex_normals(); let wave = set.str("surface_type") == "WAVE"; let k = if wave { 1.0 } else { -set.f32("displace_factor") }; if set.str("displace_type") == "DEPTH" && !wave { let l = set.str("output_name_a"); let l = if l.is_empty() { "dp_depth" } else { l }; o.attributes.insert(l.into(), Attribute { domain: Domain::Point, data: AttrData::Float(h.to_vec()) }); continue; } o.positions.par_iter_mut().zip(&normals).zip(h).for_each(|((p, n), h)| *p += *n * (*h * k)); }
        }
    }
    let o = Arc::new(o); Ok(Some(Made { key: cache::name(&o), mesh: o, volumes: None }))
}

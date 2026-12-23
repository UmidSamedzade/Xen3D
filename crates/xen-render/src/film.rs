//! Renders a frame: samples in rounds over tiles, adaptive stopping (as Cycles, Apache-2.0), and the finished passes.
use crate::{options::*, path::*, rng::Pattern, scene::*};
use glam::{Vec3, Vec4};
use indexmap::IndexMap;
use rayon::prelude::*;
use std::time::{Duration, Instant};
use xen_core::{EvalScene, PropBag, Result, XenError};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Stats { pub samples: u64, /// Highest count a pixel got.
    pub max_samples: u32, pub triangles: u64, pub lights: usize, pub prepare: Duration, pub trace: Duration, pub denoise: Duration, /// "openimagedenoise" or "xen" when denoised.
    pub denoiser: Option<&'static str>, /// Stopped early by the caller or the time limit.
    pub stopped: bool, /// Things in the scene that were not rendered as Blender would.
    pub warnings: Vec<String> }
/// What the denoiser works from: two half images and the guides of each, scene linear.
#[derive(Clone, Debug, Default)]
pub struct Guides { pub a: Vec<Vec3>, pub b: Vec<Vec3>, pub albedo: Vec<[Vec3; 2]>, pub normal: Vec<[Vec3; 2]> }
/// Scene linear, premultiplied alpha, rows from bottom to top.
#[derive(Clone, Debug)]
pub struct Frame { pub width: u32, pub height: u32, pub passes: IndexMap<Pass, Vec<[f32; 4]>>, pub stats: Stats, pub guides: Option<Guides> }

const SIDE: u32 = 16;
const ROUND: u32 = 16;
/// Sums of every pixel of the render window, rows bottom to top.
pub struct Film { pub core: Vec<Core>, /// Empty when no pass or guide needs it.
    pub extra: Vec<Extra>, /// Empty without shadow catchers.
    pub catch: Vec<Catch>, /// Pixels that have converged.
    pub done: Vec<bool>, pub plan: crate::passes::Plan, /// World to camera.
    pub view: glam::Affine3A, /// By `Plan::rows`, and names with their weights: see `Tile`.
    pub more: Vec<Vec4>, pub ids: Vec<(f32, f32)> }

/// `progress` gets the share done and may return false to stop; it is called on this thread.
pub fn render(scene: &EvalScene, opt: &RenderOptions, progress: &dyn Fn(f32) -> bool) -> Result<Frame> {
    let start = Instant::now(); if opt.width == 0 || opt.height == 0 || opt.width as u64 * opt.height as u64 > 1 << 28 { return Err(XenError::invalid(format!("cannot render {} x {} pixels", opt.width, opt.height))); }
    let mut s = Prepared::new(scene, opt)?; s.build_trees(); render_prepared(&s, opt, start, progress)
}
pub fn render_prepared(s: &Prepared, opt: &RenderOptions, start: Instant, progress: &dyn Fn(f32) -> bool) -> Result<Frame> {
    let cam = s.camera.as_ref().ok_or_else(|| XenError::invalid("the scene has no camera"))?; let [x0, y0, x1, y1] = opt.window(); let (w, h) = ((x1 - x0) as usize, (y1 - y0) as usize); if w == 0 || h == 0 { return Err(XenError::invalid("the render region is empty")); }
    let guided = opt.denoise || opt.passes.iter().any(|p| matches!(p, Pass::Albedo | Pass::DenoisingDepth | Pass::DenoisingNormal | Pass::DenoisingSpecular | Pass::DenoisingRoughness)); let extra = guided || opt.passes.iter().any(|p| *p != Pass::Combined); let samples = opt.samples.max(1);
    let plan = crate::passes::Plan::new(opt); let (row, pairs) = (plan.rows.len(), plan.pairs()); let tracer = Tracer { scene: s, opt, extra, ao: opt.passes.contains(&Pass::Ao), only: None, plan: &plan }; let pattern = Pattern::new(opt.width, opt.height, samples, opt.seed);
    let film = Film { core: vec![Core::default(); w * h], extra: vec![Extra { depth: 1e10, ..Default::default() }; if extra { w * h } else { 0 }], catch: vec![Catch::default(); if s.catchers { w * h } else { 0 }], done: vec![false; w * h], more: vec![Vec4::ZERO; w * h * row], ids: vec![(0.0, 0.0); w * h * pairs], plan: plan.clone(), view: cam.to_camera };
    let mut film = film; let (tw, th) = (w.div_ceil(SIDE as usize), h.div_ceil(SIDE as usize)); let prepare = start.elapsed(); let begin = Instant::now(); let mut stopped = false;
    let threshold = opt.adaptive_threshold.map(|t| if t > 0.0 { t } else { (1.0 / samples as f32).max(0.001) }); let least = threshold.map_or(samples, |t| if opt.adaptive_min_samples > 0 { opt.adaptive_min_samples } else { ((16.0 / t.powf(0.3)).ceil() as u32).max(4) });
    let both = matches!(cam.kind, crate::camera::Kind::Orthographic); let (dp, dd) = if both { (cam.pixel, 0.0) } else { (0.0, cam.pixel) };
    let mut from = 0;
    while from < samples {
        let to = (from + ROUND).min(samples);
        // Tiles come back in order whatever thread did them.
        let out: Vec<Option<(Vec<u32>, Tile)>> = (0..tw * th).into_par_iter().with_max_len(1).map_init(|| (Scratch::default(), Vec::with_capacity(4096)), |(scratch, paths), t| {
            let (tx, ty) = (t % tw * SIDE as usize, t / tw * SIDE as usize); let mut px = vec![];
            for y in ty..(ty + SIDE as usize).min(h) { for x in tx..(tx + SIDE as usize).min(w) { let i = y * w + x; if !film.done[i] { px.push(i as u32); } } } if px.is_empty() { return None; }
            let mut tile = Tile { core: vec![Core::default(); px.len()], extra: vec![Extra { depth: 1e10, ..Default::default() }; if extra { px.len() } else { 0 }], catch: vec![Catch::default(); if s.catchers { px.len() } else { 0 }], more: vec![Vec4::ZERO; px.len() * row], ids: vec![(0.0, 0.0); px.len() * pairs] };
            paths.clear();
            for (k, &i) in px.iter().enumerate() {
                let (x, y) = (x0 + i % w as u32, y0 + i / w as u32);
                for n in from..to { let mut rng = pattern.rng(x, y, n); tile.core[k].n += 1;
                    // Outside a fisheye's circle: opaque black, as Cycles.
                    let time = if cam.shutter.is_some() { cam.time(y, rng.get1(dim::TIME)) } else { 0.0 }; if let Some(r) = cam.ray(x, y, rng.get2(dim::FILTER), rng.get2(dim::LENS), time) { rng.next_bounce(); let mut p = Path::camera(k as u32, n, r, rng, dp, dd, guided); if !s.media.is_empty() { p.inside = s.stack_at(r.o + r.d * r.tmin, r.time); } paths.push(p); } }
            }
            tracer.run(paths, &mut tile, scratch); Some((px, tile))
        }).collect();
        for (px, t) in out.into_iter().flatten() {
            for (k, &i) in px.iter().enumerate() {
                let i = i as usize; for (a, b) in film.more[i * row..][..row].iter_mut().zip(&t.more[k * row..]) { *a += *b; } for (a, b) in film.ids[i * pairs..][..pairs].chunks_mut(plan.ids.max(1)).zip(t.ids[k * pairs..][..pairs].chunks(plan.ids.max(1))) { for (id, w) in b.iter().filter(|x| x.1 > 0.0) { crate::passes::keep(a, *id, *w); } }
                let (c, d) = (&mut film.core[i], &t.core[k]); c.rgb += d.rgb; c.clear += d.clear; c.half += d.half; c.n += d.n;
                if let Some(d) = t.extra.get(k) { let e = &mut film.extra[i]; e.albedo += d.albedo; e.albedo_half += d.albedo_half; e.normal += d.normal; e.normal_half += d.normal_half; e.shown_normal += d.shown_normal; e.emission += d.emission; e.ao += d.ao; e.uv += d.uv; if from == 0 { e.position = d.position; e.depth = d.depth; e.object = d.object; e.material = d.material; } }
                if let Some(d) = t.catch.get(k) { let e = &mut film.catch[i]; e.matte += d.matte; e.catcher += d.catcher; e.n += d.n; e.back += d.back; }
            }
        }
        from = to; if let Some(t) = threshold && from > least && from < samples && converge(&mut film, w, h, t, opt.exposure) { break; }
        if from < samples { let late = opt.time_limit.is_some_and(|l| start.elapsed() >= l); if !progress(from as f32 / samples as f32) || late { stopped = true; break; } }
    }
    let mut stats = Stats { samples: film.core.iter().map(|c| c.n as u64).sum(), max_samples: film.core.iter().map(|c| c.n).max().unwrap_or(0), triangles: s.insts.iter().filter_map(|i| i.geom()).map(|g| g.tris.len() as u64).sum(), lights: s.lamps.len() + s.glows.len(), prepare, trace: begin.elapsed(), stopped, ..Default::default() };
    stats.warnings = warnings(s);
    let mut f = develop(&film, opt, [x0, y0], w, opt.denoise); f.stats = stats;
    if opt.denoise { crate::denoise::denoise(&mut f)?; } progress(1.0); Ok(f)
}
/// What the shaders ignored, each once.
pub fn warnings(s: &Prepared) -> Vec<String> { let mut o = vec![]; for sh in &s.shaders { for w in &sh.program.warnings { let w = format!("{}: {w}", sh.program.name); if !o.contains(&w) { o.push(w); } } } o }
/// Marks the pixels whose error estimate is small enough, sparing those next to noisy ones. True when all are done.
fn converge(film: &mut Film, w: usize, h: usize, threshold: f32, exposure: f32) -> bool {
    let core = &film.core;
    film.done.par_iter_mut().enumerate().for_each(|(i, d)| if !*d { let c = &core[i]; let k = exposure / c.n.max(1) as f32; let e = (c.rgb - c.half * 2.0).abs().element_sum() * k; let l = c.rgb.element_sum() * k; *d = e / (0.0001 + if l < 1.0 { l.max(0.0).sqrt() } else { l }) < threshold; });
    // Grow the unfinished parts by a pixel, along rows and then columns.
    let grow = |d: &[bool], f: &dyn Fn(usize) -> usize, n: usize| -> Vec<bool> { (0..n).map(|i| d[f(i)] && (i == 0 || d[f(i - 1)]) && (i + 1 == n || d[f(i + 1)])).collect() };
    for y in 0..h { let r = grow(&film.done, &|x| y * w + x, w); film.done[y * w..(y + 1) * w].copy_from_slice(&r); } for x in 0..w { let r = grow(&film.done, &|y| y * w + x, h); for (y, v) in r.into_iter().enumerate() { film.done[y * w + x] = v; } }
    film.done.iter().all(|d| *d)
}
/// Sums to finished passes. `at`: the window's lower left corner, `w`: its width; `guides`: keep what the denoiser needs.
pub fn develop(film: &Film, opt: &RenderOptions, at: [u32; 2], w: usize, guides: bool) -> Frame {
    let (fw, fh) = (opt.width as usize, opt.height as usize); let whole = w == fw && film.core.len() == fw * fh;
    // Outside a cropped region everything is empty.
    let place = |v: Vec<Vec4>, empty: [f32; 4]| -> Vec<[f32; 4]> { if whole { return v.into_iter().map(|v| v.to_array()).collect(); } let mut o = vec![empty; fw * fh]; for (i, v) in v.into_iter().enumerate() { o[(at[1] as usize + i / w) * fw + at[0] as usize + i % w] = v.to_array(); } o };
    let mut passes = IndexMap::new(); let one = |f: &(dyn Fn(usize) -> Vec4 + Sync)| -> Vec<Vec4> { (0..film.core.len()).into_par_iter().map(f).collect() }; let n = |i: usize| 1.0 / film.core[i].n.max(1) as f32; let flat = |x: f32| Vec4::new(x, x, x, 1.0);
    let ratio = |i: usize| { let (c, m, k) = (&film.core[i], &film.catch[i], n(i)); if m.n == 0.0 { return Vec3::ONE; } let a = c.rgb - m.matte.truncate(); let r = [0, 1, 2].map(|j| if m.catcher[j] != 0.0 { a[j] / m.catcher[j] } else { 1.0 }); let al = 1.0 - (c.clear * k).clamp(0.0, 1.0); Vec3::splat(1.0 - al) + Vec3::from_array(r) * al };
    let rgb = |i: usize| {
        let c = &film.core[i]; let k = n(i); let ke = k * opt.exposure; let Some(m) = film.catch.get(i) else { return (c.rgb * ke).extend((1.0 - c.clear * k).clamp(0.0, 1.0)) };
        // Shadow catcher: how much darker (or brighter) the catcher is with the objects than without.
        let ratio = ratio(i); if opt.passes.contains(&Pass::ShadowCatcher) { return (m.matte.truncate() * ke).extend((1.0 - m.matte.w * k).clamp(0.0, 1.0)); }
        let al = (1.0 - m.matte.w * k).clamp(0.0, 1.0); let shade = 1.0 - (ratio.element_sum() / 3.0).clamp(0.0, 1.0); let am = (1.0 - al) * shade + al; let col = m.matte.truncate() * ke; if opt.transparent_film { col.extend(am) } else { (col + m.back * ke * (1.0 - am)).extend(1.0) }
    };
    let turn = |v: Vec3| film.view.transform_vector3(v) * Vec3::new(1.0, 1.0, -1.0);
    for p in std::iter::once(&Pass::Combined).chain(&opt.passes) {
        if passes.contains_key(p) { continue; } let e = |i: usize| &film.extra[i];
        let v = match p { Pass::Combined => one(&rgb), Pass::Depth => one(&|i| flat(e(i).depth)), Pass::Normal => one(&|i| (e(i).shown_normal * n(i)).extend(1.0)), Pass::Position => one(&|i| e(i).position.extend(1.0)), Pass::Albedo => one(&|i| (e(i).albedo * n(i)).extend(1.0)), Pass::Emission => one(&|i| (e(i).emission * n(i) * opt.exposure).extend(1.0)),
            Pass::Ao => one(&|i| (e(i).ao * n(i)).extend(1.0)), Pass::ObjectId => one(&|i| flat(e(i).object)), Pass::MaterialId => one(&|i| flat(e(i).material)), Pass::Uv => one(&|i| (e(i).uv * n(i)).extend(1.0)),
            Pass::Noisy => one(&rgb), Pass::Samples => one(&|i| flat(film.core[i].n as f32)), Pass::DenoisingNormal => one(&|i| (turn(e(i).normal * n(i))).extend(1.0)), Pass::ShadowCatcher => one(&|i| film.catch.get(i).map_or(Vec3::ONE, |_| ratio(i)).extend(1.0)),
            p => match crate::passes::develop(film, opt, *p) { Some(v) => v, None => continue } };
        passes.insert(*p, place(v, if *p == Pass::Depth { [1e10, 1e10, 1e10, 1.0] } else { [0.0; 4] }));
    }
    let guides = (guides && !film.extra.is_empty()).then(|| {
        let two = |f: &(dyn Fn(usize) -> [Vec3; 2] + Sync)| -> Vec<[Vec3; 2]> { let v: Vec<[Vec3; 2]> = (0..film.core.len()).into_par_iter().map(f).collect(); if whole { return v; } let mut o = vec![[Vec3::ZERO; 2]; fw * fh]; for (i, v) in v.into_iter().enumerate() { o[(at[1] as usize + i / w) * fw + at[0] as usize + i % w] = v; } o };
        let halves = |sum: Vec3, half: Vec3, i: usize| { let n = film.core[i].n; let (a, b) = (n.div_ceil(2), n / 2); if b == 0 { [sum / a.max(1) as f32; 2] } else { [half / a as f32, (sum - half) / b as f32] } };
        let c = two(&|i| { let c = &film.core[i]; halves(c.rgb * opt.exposure, c.half * opt.exposure, i) }); Guides { a: c.iter().map(|x| x[0]).collect(), b: c.iter().map(|x| x[1]).collect(), albedo: two(&|i| { let e = &film.extra[i]; halves(e.albedo, e.albedo_half, i) }), normal: two(&|i| { let e = &film.extra[i]; halves(e.normal, e.normal_half, i) }) }
    });
    Frame { width: opt.width, height: opt.height, passes, stats: Stats::default(), guides }
}
/// The combined pass through Blender's view transform to 8-bit sRGB with straight alpha, rows bottom to top. `dither`: noise in 8-bit steps (Blender: 1).
pub fn to_display(f: &Frame, view: &PropBag, dither: f32) -> Result<Vec<[u8; 4]>> {
    let v = xen_shade::color::View::from_settings(view)?; let w = f.width as usize; let p = f.passes.get(&Pass::Combined).ok_or_else(|| XenError::invalid("the frame has no combined pass"))?;
    Ok(p.par_iter().enumerate().map(|(i, c)| {
        let a = c[3].clamp(0.0, 1.0); let rgb = Vec3::new(c[0], c[1], c[2]); let q = v.apply(if a > 0.0 { rgb / a } else { rgb }); let n = |k: u32| if dither > 0.0 { let r = |s: u32| crate::rng::hash2((i % w) as u32 ^ ((i / w) as u32) << 16, k * 2 + s) as f32 / u32::MAX as f32; (r(0) - r(1)) * 0.5 * dither } else { 0.0 };
        let b = |x: f32, k: u32| (x * 255.0 + n(k) + 0.5).clamp(0.0, 255.0) as u8; [b(q.x, 0), b(q.y, 1), b(q.z, 2), (a * 255.0 + 0.5) as u8]
    }).collect())
}

//! Renders a frame on the GPU: the same rounds, stopping rule and finished passes as `xen_render`.
use super::{Engine, Programs, Setup, principled};
use crate::ctx::{Ctx, ctx};
use bytemuck::{Pod, Zeroable};
use rayon::prelude::*;
use std::time::Instant;
use xen_core::{EvalScene, Result, Vec3, Vec4, XenError};
use xen_render::{Frame, Pass, RenderOptions, Stats, film::{Film, develop, warnings}, path, scene::Prepared};

/// Samples between looks at the clock, the caller and the noise.
const ROUND: u32 = 16;
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub(super) struct Core { pub rgb: Vec3, clear: f32, half: Vec3, n: u32 }
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Guide { albedo: Vec3, pad: f32, normal: Vec3, pad1: f32, albedo_half: Vec3, pad2: f32, normal_half: Vec3, pad3: f32 }
#[repr(C)]
#[derive(Clone, Copy, Default, Pod, Zeroable)]
struct Extra { shown: Vec3, depth: f32, emission: Vec3, object: f32, ao: Vec3, material: f32, uv: Vec3, pad: f32, position: Vec3, pad1: f32 }
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Catch { matte: Vec4, catcher: Vec3, n: f32, back: Vec3, pad: f32 }

/// The scene's node programs as kernels take them. The BSDF code comes in two sizes only, with and without the lobes few scenes use, so that it is almost always in the cache.
pub fn programs(s: &Prepared) -> Result<Programs> {
    use xen_shade::kind::*; const RARE: u64 = 1 << DIFFUSE_TOON | 1 << VELVET | 1 << ASHIKHMIN_SHIRLEY | 1 << GLOSSY_TOON | 1 << HAIR_REFLECTION | 1 << HAIR_TRANSMISSION | 1 << HAIR_CHIANG | 1 << HAIR_HUANG;
    let p: Vec<_> = s.shaders.iter().map(|h| &h.program).collect(); let rare = p.iter().any(|p| p.info.kinds & RARE != 0); let x = xen_shade::wgsl::shader(&p)?; let mut fog = vec![false; p.len()]; for m in &s.media { fog[m.shader as usize] = true; }
    let (nodes, fog) = if s.media.is_empty() { (x.nodes, String::new()) } else { let rest: Vec<bool> = fog.iter().map(|f| !f).collect(); (xen_shade::wgsl::part_wgsl(&p, &rest, &[])?, xen_shade::wgsl::part_wgsl(&p, &fog, &["xen_phase_eval", "xen_phase_cos"])?) };
    let mut data = xen_shade::wgsl_data(&p); let d = principled::defer(&nodes, data.len())?; data.extend(&d.table);
    Ok(Programs { nodes: d.nodes, fog: if fog.is_empty() { fog } else { use xen_render::volume::Method; let any = |f: fn(&xen_render::volume::Medium) -> bool| s.media.iter().any(f); format!("const VARIES: bool = {};\nconst EVEN: bool = {};\nconst EQUIANGULAR: bool = {};\n{}", any(|m| m.varies), any(|m| !m.varies), any(|m| m.method == Method::Equiangular), principled::phases(&fog)) }, bsdf: xen_shade::wgsl::bsdf_wgsl(if rare { u64::MAX } else { !RARE }), principled: if d.record > 0 { principled::body()? } else { String::new() }, pending: d.record, entries: x.programs, data })
}

/// Tells how long set-up took so far, when XEN_GPU_PROFILE is set.
pub(super) fn note(what: &str, since: Instant) { say(|| format!("{what} ready after {:.1?}", since.elapsed())); }
pub(super) fn say(what: impl FnOnce() -> String) { if std::env::var_os("XEN_GPU_PROFILE").is_some() { eprintln!("{}", what()); } }

/// Like `xen_render::render`, on the GPU. `progress` gets the share done and may return false to stop; it is called on this thread.
pub fn render(scene: &EvalScene, opt: &RenderOptions, progress: &dyn Fn(f32) -> bool) -> Result<Frame> {
    let start = Instant::now(); if opt.width == 0 || opt.height == 0 || opt.width as u64 * opt.height as u64 > 1 << 28 { return Err(XenError::invalid(format!("cannot render {} x {} pixels", opt.width, opt.height))); }
    // Opening the device and preparing the scene need nothing of each other.
    let (c, s) = rayon::join(|| { let c = ctx(); note("device", start); c }, || { let s = Prepared::new(scene, opt); note("scene", start); s }); let (c, s) = (c?, s?); let p = programs(&s)?; note("programs", start); let f = trace(&c, &s, &p, opt, start, progress)?;
    Ok(f)
}

pub fn trace(c: &Ctx, s: &Prepared, p: &Programs, opt: &RenderOptions, start: Instant, progress: &dyn Fn(f32) -> bool) -> Result<Frame> {
    if s.camera.is_none() { return Err(XenError::invalid("the scene has no camera")); } let [x0, y0, x1, y1] = opt.window(); let (w, h) = (x1.saturating_sub(x0), y1.saturating_sub(y0)); if w == 0 || h == 0 { return Err(XenError::invalid("the render region is empty")); } let area = w * h;
    let guided = opt.denoise || opt.passes.iter().any(super::guides); let extra = guided || opt.passes.iter().any(|p| *p != Pass::Combined); let samples = opt.samples.max(1);
    let threshold = opt.adaptive_threshold.map(|t| if t > 0.0 { t } else { (1.0 / samples as f32).max(0.001) }); let least = threshold.map_or(samples, |t| if opt.adaptive_min_samples > 0 { opt.adaptive_min_samples } else { ((16.0 / t.powf(0.3)).ceil() as u32).max(4) });
    // A plain denoised picture is finished on the GPU; anything else comes back as sums, for xen-render to develop.
    let whole = [w, h] == [opt.width, opt.height]; let direct = opt.denoise && whole && !s.catchers && !xen_render::oidn::has_library() && opt.passes.iter().all(|p| *p == Pass::Combined); let data = opt.passes.iter().any(|p| p.is_data()); let plan = xen_render::passes::Plan::new(opt);
    let (film, picture, mut stats) = c.job(|| {
        let mut e = Engine::new(c, s, opt, p, Setup { area: area as u64, want: area as u64 * samples.min(ROUND) as u64, record: extra, only: 0, bake: None })?; if let Some(t) = threshold { e.scene.params.threshold = t; c.queue.write_buffer(&e.scene.params_buffer, 0, bytemuck::bytes_of(&e.scene.params)); }
        c.queue.write_buffer(&e.pixels, 0, bytemuck::cast_slice(&(0..area).collect::<Vec<u32>>())); let mut live = area; let prepare = start.elapsed(); let begin = Instant::now(); let mut stopped = false; let mut from = 0; let mut total = 0u64;
        while from < samples {
            let to = (from + ROUND).min(samples); let mut at = from;
            // All samples of a round at once for as many pixels as there is room for: the film is touched less and rays stay alike.
            while at < to { let k = (to - at).min(e.slots); e.sample(live, e.slots / k, at, k)?; at += k; }
            total += live as u64 * (to - from) as u64; from = to; if threshold.is_some() && from > least && from < samples { live = e.converge(area)?; if live == 0 { break; } }
            if from < samples { let late = opt.time_limit.is_some_and(|l| start.elapsed() >= l); if !progress(from as f32 / samples as f32) || late { stopped = true; break; } }
        }
        e.tell();
        let stats = Stats { samples: total, max_samples: from, triangles: e.scene.triangles, lights: s.lamps.len() + s.glows.len(), prepare, trace: begin.elapsed(), stopped, ..Default::default() };
        if direct { let (core, guides) = (e.film[0].clone(), e.film[3].clone()); drop(e); let t = Instant::now(); let v = crate::denoise::of_film(c, &core, &guides, w as usize, h as usize, opt.exposure)?; return Ok((None, v, Stats { denoiser: Some("xen"), denoise: t.elapsed(), ..stats })); }
        let n = area as usize; let core: Vec<Core> = e.fetch(&e.film[0], n)?; let xs: Vec<Extra> = if data { e.fetch(&e.film[1], n)? } else { vec![] }; let gs: Vec<Guide> = if extra { e.fetch(&e.film[3], n)? } else { vec![] }; let cs: Vec<Catch> = if s.catchers { e.fetch(&e.film[2], n)? } else { vec![] };
        // Pass by pass on the GPU, pixel by pixel here.
        let (rows, pairs) = (plan.rows.len(), plan.pairs()); let all: Vec<Vec4> = if plan.any() { e.fetch(&e.film[5], n * (rows + pairs / 2))? } else { vec![] }; let mut more = vec![Vec4::ZERO; n * rows]; more.par_chunks_mut(rows.max(1)).enumerate().for_each(|(i, r)| for (k, r) in r.iter_mut().enumerate() { *r = all[i + k * n]; });
        if let Some(k) = plan.rows.iter().position(|p| *p == Pass::DenoisingDepth) { for r in more.chunks_mut(rows) { if r[k].x >= 1e29 { r[k].x = f32::INFINITY; } } } let mut ids = vec![(0.0, 0.0); n * pairs]; ids.par_chunks_mut(pairs.max(1)).enumerate().for_each(|(i, r)| for (k, r) in r.chunks_mut(2).enumerate() { let v = all[i + (rows + k) * n]; r[0] = (v.x, v.y); r[1] = (v.z, v.w); });
        let film = Film { plan: plan.clone(), view: s.camera.as_ref().map_or_else(Default::default, |c| c.to_camera), more, ids,
            core: core.iter().map(|c| path::Core { rgb: c.rgb, clear: c.clear, half: c.half, n: c.n }).collect(),
            extra: gs.iter().enumerate().map(|(i, g)| { let e = xs.get(i).copied().unwrap_or_default(); path::Extra { albedo: g.albedo, albedo_half: g.albedo_half, normal: g.normal, normal_half: g.normal_half, shown_normal: e.shown, emission: e.emission, ao: e.ao, uv: e.uv, position: e.position, depth: e.depth, object: e.object, material: e.material } }).collect(),
            catch: cs.iter().map(|c| path::Catch { matte: c.matte, catcher: c.catcher, n: c.n, back: c.back }).collect(), done: vec![],
        };
        Ok((Some(film), vec![], stats))
    })?;
    stats.warnings = warnings(s); let mut f = match film { Some(film) => develop(&film, opt, [x0, y0], w as usize, opt.denoise), None => Frame { width: opt.width, height: opt.height, passes: [(Pass::Combined, picture)].into_iter().collect(), stats: Stats::default(), guides: None } }; f.stats = stats;
    if opt.denoise && !direct { crate::denoise(&mut f)?; } progress(1.0); Ok(f)
}

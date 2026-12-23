//! Hardware ray-query path tracer.
//!
//! Many paths go step by step together ("wavefront"): each step is a small kernel run over a compacted queue. The kernels that hold
//! the light transport never change, so their compiled form stays in the disk cache; only the kernel that runs the materials'
//! node programs is made for a scene. Every path writes to a slot of its own, so results do not depend on the order of execution.
mod bake;
mod film;
mod principled;
mod scene;
mod soa;
mod warm;
#[cfg(test)]
mod probe;
#[cfg(test)]
mod tests;
use crate::ctx::Ctx;
use rayon::prelude::*;
use scene::SceneGpu;
use wgpu::{BufferUsages as U, ComputePass, ComputePipeline};
use xen_core::{Result, XenError};
use xen_render::{Pass, RenderOptions, passes::Plan, path::NO_SET, scene::{NONE, Prepared}};
use xen_shade::{has, wgsl::Entry};
pub use bake::bake;
pub use film::render;
pub use warm::{prepare, ready};

/// What a scene has; code for the rest is left out of its kernels.
#[derive(Clone, Copy, Debug)]
struct Traits { hair: bool, catchers: bool, /// Lamps that light, or are shaded by, only some objects.
    links: bool, /// Light by its way, AOVs, Cryptomatte and others, see passes.wgsl.
    passes: bool, /// Hair with a round section.
    round: bool, /// Things move while the shutter is open.
    motion: bool, /// Volumes, see inside.wgsl and fog.wgsl.
    media: bool }
impl Traits { const PLAIN: Self = Self { hair: true, catchers: true, links: false, passes: false, round: false, motion: false, media: false }; }
/// WGSL that every kernel starts with.
fn prelude(t: Traits) -> String {
    let orders: Vec<String> = (0..256u32).filter(|i| { let d = [i & 3, i >> 2 & 3, i >> 4 & 3, i >> 6 & 3]; (0..4).all(|a| (0..a).all(|b| d[a] != d[b])) }).map(|i| format!("{i}u")).collect();
    format!("enable wgpu_ray_query;\nenable wgpu_binding_array;\n{}\nconst HAIR: bool = {};\nconst CATCHERS: bool = {};\nconst LINKS: bool = {};\nconst PASSES: bool = {};\nconst ROUND: bool = {};\nconst MOTION: bool = {};\nconst MEDIA: bool = {};\n{}\n{}\n{}\n{}\n{}\n", xen_shade::WGSL_TYPES, t.hair, t.catchers, t.links, t.passes, t.round, t.motion, t.media, include_str!("common.wgsl").replace("ORDER_TABLE", &orders.join(", ")), include_str!("camera.wgsl"), include_str!("lights.wgsl"), include_str!("trace.wgsl"), include_str!("motion.wgsl"))
}

/// Node programs as WGSL, from `xen_shade`.
/// `pending`: numbers to keep for the Principled BSDFs of one point, see principled.rs.
pub struct Programs { pub nodes: String, /// Volume programs and phase functions, and what kinds of volumes there are.
    pub fog: String, pub bsdf: String, pub principled: String, pub pending: u32, pub entries: Vec<Entry>, pub data: Vec<f32> }

macro_rules! kernels { ($($n:ident)*) => { #[allow(non_camel_case_types)] #[derive(Clone, Copy, Debug, PartialEq, Eq)] pub enum K { $($n),* } impl K { const ALL: &[K] = &[$(K::$n),*]; fn name(self) -> &'static str { match self { $(K::$n => stringify!($n)),* } } } } }
kernels! { close wave start trace behind lamp sky surface ao light lobe eval shadow scatter gather converge shade principled bounce bake value aov fog fade fogged }

/// What the scene asks of the kernels.
#[derive(Clone, Copy, Debug)]
struct Needs { aovs: u32, ao: bool, deep: bool, layers: u32, sky: bool, lamps: bool, lights: bool, behind: bool, whole: bool, media: bool }

pub struct Engine<'a> { c: &'a Ctx, pub scene: SceneGpu, pipes: Vec<Option<ComputePipeline>>, needs: Needs, suns: Vec<u32>, state: wgpu::BindGroup, sizes_group: wgpu::BindGroup, sizes: wgpu::Buffer, counts: wgpu::Buffer, counts_back: wgpu::Buffer, pub pixels: wgpu::Buffer, /// Core, data passes, catchers, guides, which pixels are done (in bakes: how many points each texel got), and the other passes.
    pub film: [wgpu::Buffer; 6], pub slots: u32, steps: u32, ms: f32, points: Option<&'a Points>,
    /// Goes back to the device in the end.
    scratch: Vec<wgpu::Buffer>,
    /// GPU time a kernel, summed, when XEN_GPU_PROFILE is set.
    pub profile: Option<std::cell::RefCell<Profile>> }
/// Time stamps of the current submission and what they added up to.
pub struct Profile { set: wgpu::QuerySet, resolve: wgpu::Buffer, back: wgpu::Buffer, names: Vec<&'static str>, pub total: std::collections::BTreeMap<&'static str, (f64, u32)> }

#[repr(C)]
#[derive(Clone, Copy, Default, bytemuck::Pod, bytemuck::Zeroable)]
struct Go { mode: u32, from: u32, to: u32, arg: u32, first: u32, count: u32, samples: u32, sample0: u32 }

const TRACE: [u32; 2] = [0, 1]; const SKY: u32 = 2; const SHADE: u32 = 3; const LIGHT: u32 = 4; const SHADOW: u32 = 5; const SCATTER: u32 = 6; const LAMP: u32 = 7; const TINT: u32 = 8; const LAYER: [u32; 2] = [9, 10];
const FOG: u32 = 13; const PASSED: u32 = 14;
const QUEUES: u64 = 11;
const START: u32 = 11; const GATHER: u32 = 12; const DONE: usize = 36;
const COUNTS: u64 = 48 * 4;
/// Longest a submission should keep the GPU from other programs.
const SLICE_MS: f32 = 60.0;

/// Kernels that make closures have them in a storage buffer: drivers take long to compile big local arrays.
fn local_lists(s: String) -> String { s.replace("  list: array<Closure, XEN_MAX_CLOSURES>,\n", "") }
/// What is made from the denoiser's guides.
fn guides(p: &Pass) -> bool { matches!(p, Pass::Albedo | Pass::DenoisingDepth | Pass::DenoisingNormal | Pass::DenoisingSpecular | Pass::DenoisingRoughness) }
const NO_RECORD: &str = "fn record(p: ptr<function, Path>, slot: u32, h: ptr<function, Hit>, c: ptr<function, Head>, count: u32) {}\nfn tell(p: ptr<function, Path>, slot: u32, h: ptr<function, Hit>, c: ptr<function, Head>, count: u32) {}\n";
/// One kernel's source: what it shares, its own part, and the libraries it uses.
fn source(k: K, pre: &str, record: bool, p: &Programs) -> String {
    let all = include_str!("kernels.wgsl"); let part = |n: &str| all.split("//#").find(|s| s.lines().next() == Some(n)).unwrap_or("").strip_prefix(n).unwrap_or(""); let bsdf = |s: &mut String| { s.push_str("@group(0) @binding(11) var<storage, read> constants: array<f32>;\nfn xen_data(i: u32) -> f32 { return constants[i]; }\n"); s.push_str(&p.bsdf); s.push('\n'); };
    let mut s = format!("{pre}{}\n{}\n{}\n", include_str!("passes.wgsl"), include_str!("state.wgsl"), include_str!("inside.wgsl"));
    match k {
        K::shade => {
            s = local_lists(s); s.push_str(include_str!("host.wgsl")); if ["xen_ao(", "xen_bevel("].iter().any(|n| p.nodes.contains(n)) { s.push_str(include_str!("host_rays.wgsl")); }
            s.push_str(&p.nodes); s.push_str("\nconst DEFERRED: bool = false;\n"); s.push_str(part("closures")); s.push_str(include_str!("shade.wgsl"));
        }
        K::fog | K::fade => {
            let fog = include_str!("fog.wgsl"); s = local_lists(s); s.push_str(include_str!("host.wgsl")); if p.fog.contains("xen_ao(") { s.push_str("fn xen_ao(h: ptr<function, Hit>, n: vec3<f32>, distance: f32, samples: u32, inside: bool, only_local: bool) -> f32 { return 1.0; }\n"); }
            if p.fog.contains("xen_bevel(") { s.push_str("fn xen_bevel(h: ptr<function, Hit>, radius: f32, samples: u32) -> vec3<f32> { return (*h).normal; }\n"); }
            s.push_str(&p.fog); s.push_str(fog.split("//#").next().unwrap_or("")); s.push_str(fog.split("//#").find(|s| s.lines().next() == Some(k.name())).and_then(|s| s.strip_prefix(k.name())).unwrap_or(""));
        }
        K::principled => { s = local_lists(s); s.push_str("@group(0) @binding(11) var<storage, read> constants: array<u32>;\nfn xen_data(i: u32) -> f32 { return bitcast<f32>(constants[i]); }\n"); s.push_str(&p.principled); s.push_str("\nconst DEFERRED: bool = true;  // the hit is there already\n"); s.push_str(part("closures")); s.push_str(part("principled")); }
        K::surface => { s.push_str(&format!("const RECORD: bool = {record};\n")); if record { bsdf(&mut s); s.push_str(part("record")); } else { s.push_str(NO_RECORD); } s.push_str(part("surface")); }
        K::bounce => {
            // The four kernels as functions that keep their common records in private variables instead of buffers.
            s.push_str(&format!("const RECORD: bool = {record};\nvar<private> now_path: Path;\nvar<private> now_hit: Hit;\nvar<private> now_head: Head;\nvar<private> now_direct: Direct;\nvar<private> lives: bool;\nvar<private> queued: bool;\nvar<private> shines: bool;\n")); bsdf(&mut s); s.push_str(if record { part("record") } else { NO_RECORD });
            for (n, q) in [("surface", "Q_SHADE"), ("light", "Q_LIGHT"), ("lobe", "Q_LIGHT"), ("eval", "Q_LIGHT")] {
                let mut t = part(n).replace(&format!("@compute @workgroup_size(64) fn main(@builtin(global_invocation_id) g: vec3<u32>) {{\n  let slot = take({q}, g.x); if (slot == NONE) {{ return; }}"), &format!("fn do_{n}(slot: u32) {{"));
                for (a, b) in [("paths[slot]", "now_path"), ("hits[slot]", "now_hit"), ("heads[slot]", "now_head"), ("directs[slot]", "now_direct"), ("put(Q_LIGHT, slot);", "lives = true;"), ("put(go.to, slot);", "queued = true; put(go.to, slot);"), ("put(Q_SHADOW, slot);", "shines = true; put(Q_SHADOW, slot);")] { t = t.replace(a, b); } s.push_str(&t);
            }
            s.push_str(part("bounce"));
        }
        K::lobe | K::eval | K::value => { bsdf(&mut s); s.push_str(part(k.name())); }
        K::scatter => { s.push_str(include_str!("host.wgsl")); s.push_str(include_str!("subsurface.wgsl")); s.push_str(part("scatter")); }
        _ => s.push_str(part(k.name())),
    } soa::apart(&s)
}

fn storage(binding: u32, read_only: bool) -> wgpu::BindGroupLayoutEntry { wgpu::BindGroupLayoutEntry { binding, visibility: wgpu::ShaderStages::COMPUTE, ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Storage { read_only }, has_dynamic_offset: false, min_binding_size: None }, count: None } }

/// How to set up an engine. `area`: pixels to sum up; `want`: paths that could be of use at the same time; `record`: also gather data passes and guides; `only`: see `ONLY_*` in state.wgsl.
#[derive(Clone, Copy)]
pub struct Setup<'a> { pub area: u64, pub want: u64, pub record: bool, pub only: u32, pub bake: Option<&'a Points> }
/// Points of a surface to start from instead of the camera. `table`: where `bake` finds what it needs in the constants; `own`: the object they lie on;
/// `marked`: those to look for; `value`: what to store instead of light, see `value` in kernels.wgsl; `alone`: rays meet no other objects.
pub struct Points { pub table: u32, pub own: u32, pub marked: Vec<bool>, pub value: Option<u32>, pub alone: bool }

impl Drop for Engine<'_> { fn drop(&mut self) { self.c.keep(std::mem::take(&mut self.scratch)); } }
impl<'a> Engine<'a> {
    pub fn new(c: &'a Ctx, s: &Prepared, o: &RenderOptions, p: &Programs, set: Setup<'a>) -> Result<Self> {
        if !c.info.ray_query { return Err(XenError::unsupported(format!("path tracing on {}: it has no hardware ray queries under {}; use the CPU renderer (xen_render)", c.info.name, c.info.backend))); }
                let media = !s.media.is_empty(); let motion = o.shutter.is_some() && (s.insts.iter().any(|i| i.track.is_some() || i.bend.is_some()) || s.camera.as_ref().is_some_and(|c| c.moves()));
        let plan = Plan::new(o); let (rows, pairs, passes) = (plan.rows.len() as u64, plan.pairs() as u64 / 2, plan.any()); let many = rows + pairs;
        let Setup { area, want, record, only, bake } = set; let begin = std::time::Instant::now(); let mut scene = scene::upload(c, s, o, &p.entries, &p.data, bake)?; film::note("upload", begin);
        let lobes = s.shaders.iter().map(|h| h.program.info.max_closures).max().unwrap_or(1).clamp(1, xen_shade::MAX_CLOSURES as u32); let queues = if media { 15 } else { QUEUES };
        // Room for the phase functions of all volumes that a point may be in.
        let lobes = lobes.max({ let mut v: Vec<u32> = s.media.iter().map(|m| s.shaders[m.shader as usize].program.info.max_closures).collect(); v.sort_unstable(); v.iter().rev().take(8).sum::<u32>().min(xen_shade::MAX_CLOSURES as u32) }); let any = |b: u32| s.shaders.iter().any(|h| h.may(b)); let split = if s.catchers { 2 } else { 1 };
        let moving = |k: u32| s.shaders[k as usize].glow.is_none(); let rays = s.shaders.iter().any(|h| h.program.info.uses_ao || h.program.info.uses_bevel); let deep = any(has::BSSRDF);
        let needs = Needs { aovs: if plan.rows.iter().any(|r| matches!(r, xen_render::Pass::Aov(_))) { o.aovs.len() as u32 } else { 0 }, ao: o.passes.contains(&xen_render::Pass::Ao) || o.fast_gi.is_some_and(|g| g.add), deep, layers: if s.see_through { o.transparent_bounces } else { 0 } + media as u32, sky: s.sky.shader.is_some() && s.sky.constant.is_none(), lamps: s.solid_lamps.iter().any(|l| s.lamps[*l as usize].program.is_some()), lights: s.lamps.iter().any(|l| l.program.is_some()) || s.sky_pick.is_some() || s.glows.iter().any(|g| moving(s.insts[g.inst as usize].slot(g.prim).shader)), behind: s.catchers && !o.transparent_film, whole: false, media }; let needs = Needs { whole: !needs.lights && !needs.ao && needs.aovs == 0, ..needs };
        let data = record && o.passes.iter().any(|p| p.is_data()); let trail = if passes { many + 4 } else { 0 };
        // As many paths at once as memory allows, up to a million: more gives no more speed. Rays inside programs or skin make a step long, so then fewer.
        let plain = bake.is_some_and(|b| b.value.is_some()); let bare = plain && bake.is_some_and(|b| matches!(b.value, Some(0 | 1 | 5 | 10)));
        // Values that need no material, where nothing else does either, take little memory.
        let light = bare && needs.layers == 0 && !needs.sky; let (pending, per_hit, per_head, per_lobes, per_tint) = if light { (0, 160, 0, 0, 0) } else { (4 * p.pending as u64, 320, 128, 128 * lobes as u64, 16) };
        let each = 160 + 80 + per_hit + per_head + pending + per_lobes + 128 + 16 + per_tint + if s.catchers { 48 } else { 0 } + if record { 32 } else { 0 } + if data { 80 } else { 0 } + 4 * queues + 16 * trail + if media { 128 } else { 0 }; let film_bytes = area * (16 * many + 32 + 4 + 8 + if record { 64 } else { 0 } + if data { 80 } else { 0 } + if s.catchers { 48 } else { 0 });
        let cap = if rays || media { 1 << 18 } else if deep { 1 << 19 } else { 1 << 20 }; let (total, free) = c.room(); let room = if total == 0 { 1 << 30 } else { free.saturating_sub(film_bytes + (256 << 20)) * 3 / 4 };
        let limit = c.limits.max_storage_buffer_binding_size.min(c.limits.max_buffer_size); // Small pictures do with fewer, since setting up the memory takes longer than they do.
        let want = want.div_ceil(4).max(want.min(1 << 17)); let slots = (want.min(cap) * split).min(room / each).min(limit / per_lobes.max(320).max(16 * trail)); let slots = if slots >= 256 { slots / 128 * 128 } else { slots / 2 * 2 };
        if slots < 8192.min(want * split / 2 * 2) { c.need(film_bytes + (256 << 20) + 8192 * each, "rendering")?; return Err(XenError::invalid("not enough video memory is free for the paths; close other GPU programs or use the CPU renderer")); } let slots = slots.max(2);
        c.need(film_bytes + slots * each, "rendering")?; let q = &mut scene.params; if bake.is_some() { (q.cam_dp, q.cam_dd) = (0.0, 0.0); q.moving = 0; } (q.slots, q.lobes, q.extra, q.only, q.pending) = (slots as u32, lobes, record as u32 + data as u32, only, p.pending); q.features = (record && (o.denoise || o.passes.iter().any(guides))) as u32; c.queue.write_buffer(&scene.params_buffer, 0, bytemuck::bytes_of(&scene.params));
        let extra = if record { slots } else { 0 };
        let sizes = [("paths", slots * 160), ("found", slots * 80), ("hits", slots * per_hit), ("heads", slots * per_head), ("closures", slots * per_lobes), ("lights", slots * 128), ("sums", slots * 16), ("extras", if data { slots * 80 } else { 80 }), ("tints", slots * per_tint), ("queues", slots * 4 * queues), ("counts", COUNTS), ("pixels", area * 4), ("film", area * 32), ("film extras", if data { area * 80 } else { 80 }), ("film catchers", if s.catchers { area * 48 } else { 48 }), ("done", area * 8), ("principled", slots * pending), ("asides", if s.catchers { slots * 48 } else { 48 }), ("guides", (extra * 32).max(32)), ("film guides", if record { area * 64 } else { 64 }), ("passes", (slots * 16 * trail).max(16)), ("film passes", (area * 16 * many).max(16)), ("volumes", if media { slots * 128 } else { 128 })]; if area * 16 * many > limit { return Err(XenError::invalid(format!("{many} passes of this size do not fit the GPU at once; ask for fewer or use the CPU renderer"))); } let bufs = c.scratch(&sizes)?; { let mut e = c.device.create_command_encoder(&Default::default()); for k in [12, 13, 14, 15, 19, 21] { e.clear_buffer(&bufs[k], 0, None); } c.queue.submit([e.finish()]); }
        let layout = c.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some("paths"), entries: &(0..bufs.len() as u32).map(|k| storage(k, false)).collect::<Vec<_>>() });
        let state = c.device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("paths"), layout: &layout, entries: &bufs.iter().enumerate().map(|(k, b)| wgpu::BindGroupEntry { binding: k as u32, resource: b.as_entire_binding() }).collect::<Vec<_>>() });
        let sizes = c.empty("sizes", 192, U::STORAGE | U::INDIRECT)?; let size_layout = c.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some("sizes"), entries: &[storage(0, false)] }); let sizes_group = c.device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("sizes"), layout: &size_layout, entries: &[wgpu::BindGroupEntry { binding: 0, resource: sizes.as_entire_binding() }] });
        let groups = [Some(&scene.layout), Some(&layout), Some(&scene.texture_layout), Some(&size_layout)]; let pipeline_layout = |n: usize| c.device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("kernel"), bind_group_layouts: &groups[..n], immediate_size: 32 }); let (main, close) = (pipeline_layout(3), pipeline_layout(4));
        // Only what the scene needs is compiled, side by side.
        let run = needs.sky || needs.lights || needs.lamps || !s.insts.is_empty();
        let wanted = |k: K| match k { K::value => plain, K::bake => bake.is_some(), K::start => bake.is_none(), K::shade | K::principled if bare && needs.layers == 0 && !needs.sky => false, K::behind => needs.behind, K::lamp => needs.lamps, K::fog | K::fade | K::fogged => media && !plain || media && needs.layers > 0 && k == K::fade, K::ao => needs.ao, K::aov => needs.aovs > 0, K::scatter => needs.deep, K::shade => run, K::principled => p.pending > 0, K::bounce => needs.whole && !plain, K::surface | K::light | K::lobe | K::eval => !needs.whole && !plain, K::trace | K::sky if plain => false, _ => true };
        film::note("buffers", begin); // Kernels that meet no geometry have one form for all scenes, so that it is in the cache.
        let sets = |o: &xen_render::path::Origin| o.lights != NO_SET || o.shades != NO_SET; let traits = Traits { hair: scene.hair, catchers: s.catchers, links: s.insts.iter().any(|i| sets(&i.origin)) || s.lamps.iter().any(|l| sets(&l.origin)), passes, round: s.insts.iter().any(|i| matches!(&i.shape, xen_render::scene::Body::Hair(h) if h.round)), motion, media };
        let pre = [prelude(Traits { links: traits.links, passes, motion, media, ..Traits::PLAIN }), prelude(traits)]; let pipes: Vec<Option<ComputePipeline>> = K::ALL.par_iter().map(|&k| wanted(k).then(|| c.kernel(k.name(), &source(k, &pre[matches!(k, K::trace | K::behind | K::ao | K::shadow | K::scatter | K::shade | K::bake | K::value | K::fog | K::fade | K::start | K::eval | K::bounce | K::fogged) as usize], record, p), if matches!(k, K::close | K::wave) { &close } else { &main }))).collect(); c.check()?; film::note("kernels", begin);
        let counts_back = c.empty("counts back", COUNTS, U::MAP_READ | U::COPY_DST)?; let suns = s.suns.iter().copied().filter(|l| s.lamps[*l as usize].program.is_some()).collect(); let [counts, pixels, film, fx, fc, done, fg, fp] = [10, 11, 12, 13, 14, 15, 19, 21].map(|k: usize| bufs[k].clone());
        Ok(Self { c, scene, pipes, needs, suns, state, sizes_group, sizes, counts, counts_back, pixels, film: [film, fx, fc, fg, done, fp], slots: (slots / split) as u32, steps: 0, ms: 0.0, points: bake, scratch: bufs, profile: if std::env::var_os("XEN_GPU_PROFILE").is_some() && c.features.contains(wgpu::Features::TIMESTAMP_QUERY_INSIDE_PASSES) { Some(std::cell::RefCell::new(Profile { set: c.device.create_query_set(&wgpu::QuerySetDescriptor { label: None, ty: wgpu::QueryType::Timestamp, count: 4096 }), resolve: c.empty("stamps", 32768, U::QUERY_RESOLVE | U::COPY_SRC)?, back: c.empty("stamps back", 32768, U::MAP_READ | U::COPY_DST)?, names: vec![], total: Default::default() })) } else { None } })
    }
    fn set(&self, q: &mut ComputePass, k: K, go: Go) -> bool { let Some(p) = &self.pipes[k as usize] else { return false }; if let Some(f) = &self.profile { let mut f = f.borrow_mut(); if f.names.len() < 4095 { q.write_timestamp(&f.set, f.names.len() as u32); f.names.push(k.name()); } } q.set_pipeline(p); q.set_immediates(0, bytemuck::bytes_of(&go)); true }
    fn on(&self, q: &mut ComputePass, k: K, from: u32, go: Go) { if self.set(q, k, Go { from, ..go }) { q.dispatch_workgroups_indirect(&self.sizes, from as u64 * 12); } }
    /// Runs the scene's node programs over a queue, then the Principled BSDFs they met.
    fn shade(&self, q: &mut ComputePass, from: u32, mode: u32, arg: u32) { let go = Go { mode, arg, ..Default::default() }; self.on(q, K::shade, from, go); self.on(q, K::principled, from, go); }
    /// Ends the filling of some queues; all start again from nothing.
    fn close(&self, q: &mut ComputePass, which: &[u32]) { let m = which.iter().fold(0, |m, k| m | 1 << k); if self.set(q, K::close, Go { mode: m, arg: m, ..Default::default() }) { q.set_bind_group(3, &self.sizes_group, &[]); q.dispatch_workgroups(1, 1, 1); } }
    fn plain(&self, q: &mut ComputePass, k: K, n: u32, go: Go) { if self.set(q, k, go) { let g = n.div_ceil(64); q.dispatch_workgroups(g.min(65535), g.div_ceil(65535), 1); } }
    fn pass(&self, f: impl FnOnce(&mut ComputePass)) -> Option<wgpu::SubmissionIndex> { let mut e = self.c.device.create_command_encoder(&Default::default()); { let mut q = e.begin_compute_pass(&Default::default()); q.set_bind_group(0, &self.scene.group, &[]); q.set_bind_group(1, &self.state, &[]); q.set_bind_group(2, &self.scene.textures, &[]); f(&mut q); if let Some(f) = &self.profile { let f = f.borrow(); q.write_timestamp(&f.set, f.names.len() as u32); } } e.copy_buffer_to_buffer(&self.counts, 0, &self.counts_back, 0, COUNTS);
        let Some(f) = &self.profile else { return self.c.queue.submit([e.finish()]) }; let mut f = f.borrow_mut(); let n = f.names.len() as u32 + 1; e.resolve_query_set(&f.set, 0..n, &f.resolve, 0); e.copy_buffer_to_buffer(&f.resolve, 0, &f.back, 0, n as u64 * 8); let done = self.c.queue.submit([e.finish()]);
        if let Ok(t) = self.c.read(&f.back, |b| bytemuck::cast_slice::<u8, u64>(b)[..n as usize].to_vec()) { let k = self.c.queue.get_timestamp_period() as f64 * 1e-6; let names = std::mem::take(&mut f.names); for (i, n) in names.into_iter().enumerate() { let e = f.total.entry(n).or_default(); e.0 += t[i + 1].saturating_sub(t[i]) as f64 * k; e.1 += 1; } } done }
    /// Follows the queued shadow rays through see-through surfaces, layer by layer.
    fn shadows(&self, q: &mut ComputePass, ao: u32) {
        self.on(q, K::shadow, SHADOW, Go { to: LAYER[0], arg: ao, ..Default::default() });
        for k in 0..self.needs.layers { let (a, b) = (LAYER[k as usize % 2], LAYER[(k as usize + 1) % 2]); self.close(q, &[a]); if self.needs.media { self.on(q, K::fade, a, Go { arg: ao, ..Default::default() }); } self.shade(q, a, 3, 0); self.on(q, K::shadow, a, Go { mode: 1, to: b, arg: ao, ..Default::default() }); }
        if self.needs.layers > 0 { self.close(q, &LAYER); }
    }
    /// One step of all paths in queue `a`: to the next surface, its light, and off again into `b`.
    fn step(&self, q: &mut ComputePass, k: u32) {
        if let Some(v) = self.points.and_then(|p| p.value) { self.close(q, &[SHADE]); if !matches!(v, 0 | 1 | 5 | 10) { self.shade(q, SHADE, 0, 0); } self.on(q, K::value, SHADE, Go { mode: v, ..Default::default() }); if v == 5 { self.close(q, &[SHADOW]); self.shadows(q, 2); }
            if v == 10 && self.needs.sky { self.close(q, &[SKY]); self.shade(q, SKY, 1, 0); self.on(q, K::value, SKY, Go { mode: 11, ..Default::default() }); } return; }
        let (a, b) = (TRACE[k as usize % 2], TRACE[(k as usize + 1) % 2]); let n = &self.needs; let go = Go::default();
        if n.deep { self.on(q, K::scatter, SCATTER, go); } self.on(q, K::trace, a, Go { to: b, ..go });
        // Through the volumes and on to what is behind them.
        if n.media { self.close(q, &[FOG]); self.on(q, K::fog, FOG, go); if n.lights { self.shade(q, FOG, 2, 0); } self.on(q, K::fogged, FOG, Go { to: b, ..go }); self.close(q, &[SHADOW, PASSED]); self.shadows(q, 0); self.on(q, K::trace, PASSED, Go { mode: 1, to: b, ..go }); }
        self.close(q, &[SKY, SHADE, LAMP, TINT]);
        if n.lamps { self.shade(q, LAMP, 4, 0); self.on(q, K::lamp, LAMP, Go { to: b, ..go }); }
        if n.behind { if n.sky { self.shade(q, TINT, 1, 0); } self.on(q, K::behind, TINT, go); }
        for &l in &self.suns { self.shade(q, SKY, 5, l); self.on(q, K::sky, SKY, Go { arg: l, ..go }); }
        if n.sky { self.shade(q, SKY, 1, 0); } self.on(q, K::sky, SKY, Go { arg: NONE, ..go });
        self.shade(q, SHADE, 0, 0); 
        if n.whole { self.on(q, K::bounce, SHADE, Go { to: b, ..go }); self.close(q, &[SHADOW, SCATTER, b]); self.shadows(q, 0); return; }
        self.on(q, K::surface, SHADE, go); self.close(q, &[LIGHT]);
        for k in 0..n.aovs { self.shade(q, LIGHT, 6, k); self.on(q, K::aov, LIGHT, Go { arg: k, ..go }); }
        if n.ao { self.on(q, K::ao, LIGHT, go); self.close(q, &[SHADOW]); self.shadows(q, 1); }
        self.on(q, K::light, LIGHT, go); if n.lights { self.close(q, &[TINT]); self.shade(q, TINT, 2, 0); }
        self.on(q, K::lobe, LIGHT, go); self.on(q, K::eval, LIGHT, Go { to: b, ..go }); self.close(q, &[SHADOW, SCATTER, b]); self.shadows(q, 0);
    }
    fn wave(&self, q: &mut ComputePass, mode: u32, go: Go) { if self.set(q, K::wave, Go { mode, ..go }) { q.set_bind_group(3, &self.sizes_group, &[]); q.dispatch_workgroups(1, 1, 1); } }
    /// Traces `samples` samples of the first `live` listed pixels and adds them to the film, `room` pixels at a time.
    pub fn sample(&mut self, live: u32, room: u32, sample0: u32, samples: u32) -> Result<()> {
        let go = Go { arg: live, count: room, samples, sample0, ..Default::default() }; debug_assert!(room * samples <= self.slots); let waves = live.div_ceil(room); let full = (live.min(room) * samples) as f32 / self.slots as f32;
        self.c.queue.write_buffer(&self.counts, 0, &[0; COUNTS as usize]); let mut done = 0; let mut rounds = 0; let mut queued = std::collections::VecDeque::new(); let mut last = std::time::Instant::now();
        while done < waves {
            // A tick starts a wave, takes `steps` steps and adds the wave up. Waves with longer paths go on in the next tick. The first ever finds out how long paths get.
            if self.points.is_some_and(|p| p.value.is_some()) { self.steps = 1; } let probing = self.steps == 0; let steps = if probing { 4 } else { self.steps };
            for _ in 0..if probing { 1 } else { waves - done } {
                let mut k = 0;
                while k < steps {
                    // In slices, so that other programs get the GPU in between and the driver never thinks it hangs.
                    let per = if self.ms > 0.0 { ((SLICE_MS / self.ms) as u32).clamp(1, 64) } else { 1 }.min(steps - k);
                    let i = self.pass(|q| { if k == 0 { self.wave(q, 0, go); match self.points { Some(p) => self.on(q, K::bake, START, Go { mode: p.own, to: p.table, ..go }), None => self.on(q, K::start, START, go) } self.wave(q, 1, go); } for i in k..k + per { self.step(q, i); } if k + per == steps { self.wave(q, 2, go); self.on(q, K::gather, GATHER, go); } }); k += per; queued.push_back((i, per));
                    // A few submissions wait in line at any time.
                    while queued.len() > if probing { 0 } else { 2 } { let Some((i, per)) = queued.pop_front() else { break }; self.c.wait_for(i)?; let ms = last.elapsed().as_secs_f32() * 1000.0 / per as f32 / full.clamp(0.25, 1.0); last = std::time::Instant::now(); self.ms = if probing { self.ms.max(ms) } else { self.ms * 0.8 + ms * 0.2 }; }
                }
            }
            queued.clear(); let c: Vec<u32> = self.c.read(&self.counts_back, |b| bytemuck::cast_slice(b).to_vec())?; last = std::time::Instant::now(); done = c[DONE]; rounds += 1;
            if probing { if done > 0 { self.steps = 4 * rounds; } } else if done < waves { self.steps += 2; }
            if rounds > 100_000 { return Err(XenError::invalid("paths do not end")); }
        }
        self.c.check()
    }
    /// The GPU time each kernel took, when XEN_GPU_PROFILE is set.
    pub fn tell(&self) {
        if let Some(p) = &self.profile { let p = p.borrow(); let mut v: Vec<_> = p.total.iter().collect(); v.sort_by(|a, b| b.1.0.total_cmp(&a.1.0)); eprintln!("{} slots; GPU ms a kernel: {}", self.slots, v.iter().map(|(n, (t, k))| format!("{n} {t:.1} ({k})")).collect::<Vec<_>>().join(", ")); }
    }
    /// Marks finished pixels and lists the others; gives their number.
    pub fn converge(&self, area: u32) -> Result<u32> {
        self.c.queue.write_buffer(&self.counts, 60, &[0; 4]); let _ = self.pass(|q| for mode in 0..4 { self.plain(q, K::converge, area, Go { mode, ..Default::default() }); }); self.c.read(&self.counts_back, |b| bytemuck::cast_slice::<u8, u32>(b)[15])
    }
    /// A buffer's contents.
    pub fn fetch<T: bytemuck::AnyBitPattern + bytemuck::NoUninit>(&self, b: &wgpu::Buffer, n: usize) -> Result<Vec<T>> {
        let bytes = (n * size_of::<T>()) as u64; let back = self.c.empty("back", bytes.max(4), U::MAP_READ | U::COPY_DST)?; let mut e = self.c.device.create_command_encoder(&Default::default()); e.copy_buffer_to_buffer(b, 0, &back, 0, bytes); self.c.queue.submit([e.finish()]); self.c.read(&back, |b| bytemuck::cast_slice(&b[..bytes as usize]).to_vec())
    }
}

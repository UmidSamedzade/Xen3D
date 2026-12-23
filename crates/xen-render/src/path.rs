//! The path tracing integrator: many paths go step by step together so that shaders run in batches. The order of events and the
//! bounce rules follow Cycles' integrator kernels (Apache-2.0).
use crate::{bvh::*, light::*, math::*, options::RenderOptions, passes::{Plan, Seen}, rng::*, scene::*, subsurface, tree::Pick, volume::{Event, Fog, Stack}};
use glam::{Vec2, Vec3, Vec4};
use xen_shade::{Closure, Closures, Hit, bsdf, bsdf::label, flag, has, kind};

/// Random number sets within a bounce.
pub mod dim { pub const FILTER: u32 = 0; pub const LENS: u32 = 1; pub const TERMINATE: u32 = 2; pub const LIGHT: u32 = 3; pub const BSDF: u32 = 4; pub const AO: u32 = 5; pub const BEVEL: u32 = 6;
    pub const SSS_BSDF: u32 = 7; pub const SSS_CHANNEL: u32 = 8; pub const SSS_DISTANCE: u32 = 9; pub const SSS_GUIDE: u32 = 10; pub const SSS_SIDE: u32 = 11; pub const SSS_DISK: u32 = 12; pub const SSS_PICK: u32 = 13; pub const AO_PASS: u32 = 14;
    pub const FOG_LIGHT: u32 = 15; pub const FOG_AIM: u32 = 16; pub const FOG_SCATTER: u32 = 17; pub const FADE: u32 = 18; pub const TIME: u32 = 19; }
/// Path flags beyond `see`.
pub mod f { pub const REFLECT: u32 = 1; pub const SINGULAR: u32 = 2; pub const NO_MIS: u32 = 4; pub const BACKGROUND: u32 = 8; pub const THROUGH: u32 = 16; pub const PASSED: u32 = 32; pub const END: u32 = 64; pub const END_NEXT: u32 = 128;
    pub const FEATURES: u32 = 256; pub const DATA_DONE: u32 = 512; pub const CATCHER_HIT: u32 = 1024; pub const CATCHER_PASS: u32 = 2048; pub const DIFFUSE_BEFORE: u32 = 4096;
    /// Light given off by the first surface itself is being added.
    pub const AT_START: u32 = 8192; }

#[derive(Clone, Copy)]
pub struct Path {
    pub px: u32, pub first: bool, /// The sample counts for the half buffer.
    pub half: bool, pub ray: Ray, pub dp: f32, pub dd: f32, pub thr: Vec3, pub rng: Rng, pub see: u32, pub flags: u32,
    pub bounce: u32, pub diffuse: u32, pub glossy: u32, pub transmission: u32, pub transparent: u32, pub volume: u32,
    /// Density of the last bounce, where it started, and the normal there: for weighing lights that are hit.
    pub pdf: f32, pub from: Vec3, pub normal: Vec3, pub min_pdf: f32, pub on: (u32, u32), pub lamp: u32, pub keep: f32, pub feature: Vec3,
    /// The volumes the ray is in, the stretches it has come through since the last bounce, and the least chance to live on among them.
    pub inside: Stack, pub leg: u32, pub odds: f32,
    /// How it left the first surface: 0 not yet, 1 by its lobes (with their shares, colour by colour), 2 from within a volume.
    pub lobe: u8, pub diffuse_share: Vec3, pub glossy_share: Vec3, /// The object it last bounced off, for lamps that light only some.
    pub last: u32,
}
/// A point on a light: `at` for its place (a direction when far), `lit` the glowing triangle, `mask` the rays it is visible to, `meets` whether bounced rays can find it too.
#[derive(Clone, Copy)]
pub(crate) struct Chosen { pub d: Vec3, pub dist: f32, pub pdf: f32, pub light: Vec3, pub at: Vec3, pub lit: (u32, u32), pub mask: u32, pub shadow: bool, pub meets: bool, pub from: Origin }
/// What a light belongs to: its light group, and the sets of objects it lights and is shaded by (NO_SET: all).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Origin { pub group: u8, pub lights: u8, pub shades: u8, /// Not there when only shadow catchers are looked at.
    pub hidden: bool }
pub const NO_SET: u8 = u8::MAX;
impl Default for Origin { fn default() -> Self { Self { group: NO_SET, lights: NO_SET, shades: NO_SET, hidden: false } } }
/// Sums a pixel; `n` samples.
#[derive(Clone, Copy, Debug, Default)]
pub struct Core { pub rgb: Vec3, /// Light passing through to the background.
    pub clear: f32, pub half: Vec3, pub n: u32 }
#[derive(Clone, Copy, Debug, Default)]
pub struct Extra { pub albedo: Vec3, pub albedo_half: Vec3, pub normal: Vec3, pub normal_half: Vec3, pub shown_normal: Vec3, pub emission: Vec3, pub ao: Vec3, pub uv: Vec3, pub position: Vec3, pub depth: f32, pub object: f32, pub material: f32 }
#[derive(Clone, Copy, Debug, Default)]
pub struct Catch { pub matte: Vec4, pub catcher: Vec3, pub n: f32, pub back: Vec3 }
/// Pixels being worked on. `extra` and `catch` are empty when not wanted.
pub struct Tile { pub core: Vec<Core>, pub extra: Vec<Extra>, pub catch: Vec<Catch>, /// `Plan::rows` values a pixel, and Cryptomatte's names with their weights.
    pub more: Vec<Vec4>, pub ids: Vec<(f32, f32)> }
impl Path {
    pub fn camera(px: u32, sample: u32, ray: Ray, rng: Rng, dp: f32, dd: f32, features: bool) -> Self {
        Self { px, first: sample == 0, half: sample.is_multiple_of(2), from: ray.o, ray, dp, dd, thr: Vec3::ONE, rng, see: see::CAMERA, flags: f::NO_MIS | f::BACKGROUND | if features { f::FEATURES } else { 0 }, bounce: 0, diffuse: 0, glossy: 0, transmission: 0, transparent: 0, volume: 0, pdf: 0.0, normal: Vec3::ZERO, min_pdf: f32::MAX, on: (NONE, NONE), lamp: NONE, keep: 1.0, feature: Vec3::ONE, inside: Stack::default(), leg: 0, odds: 1.0, lobe: 0, diffuse_share: Vec3::ZERO, glossy_share: Vec3::ZERO, last: NONE }
    }
    pub fn has(&self, b: u32) -> bool { self.flags & b != 0 }
    fn sight(&self) -> u32 { let v = if self.see & see::TRANSMIT != 0 { self.see & !(see::DIFFUSE | see::GLOSSY) } else { self.see }; if self.has(f::CATCHER_PASS) { v << see::CATCHER_SHIFT } else { v } }
    /// Fills in the parts of a hit that tell where the path has been.
    pub(crate) fn mark(&self, h: &mut Hit, o: &RenderOptions) {
        for (a, b) in [(see::CAMERA, flag::CAMERA), (see::DIFFUSE, flag::DIFFUSE), (see::GLOSSY, flag::GLOSSY), (see::TRANSMIT, flag::TRANSMIT), (see::VOLUME, flag::VOLUME_SCATTER)] { if self.see & a != 0 { h.flags |= b; } }
        if self.has(f::REFLECT) { h.flags |= flag::REFLECT; } if self.has(f::SINGULAR) { h.flags |= flag::SINGULAR; }
        if self.see & see::DIFFUSE != 0 { if !o.caustics_reflective { h.flags |= flag::NO_REFLECTIVE_CAUSTICS; } if !o.caustics_refractive { h.flags |= flag::NO_REFRACTIVE_CAUSTICS; } }
        h.ray_depth = self.bounce; h.diffuse_depth = self.diffuse; h.glossy_depth = self.glossy; h.transmission_depth = self.transmission; h.transparent_depth = self.transparent;
    }
    /// Whether a lamp or the sky that is hidden from `mask`'s complement shows on this path.
    fn sees(&self, mask: u32) -> bool {
        if mask & see::ALL == see::ALL { return true; } let hidden = !mask;
        !(hidden & see::DIFFUSE & self.see != 0 || (hidden & see::GLOSSY & self.see != 0 && self.has(f::REFLECT)) || hidden & see::TRANSMIT & self.see != 0 || hidden & (see::CAMERA | see::VOLUME) & self.see != 0)
    }
}

pub struct Tracer<'a> { pub scene: &'a Prepared, pub opt: &'a RenderOptions, /// Also gather what the denoiser needs, or passes.
    pub extra: bool, pub ao: bool, /// Bakes: keep only this part of the light.
    pub only: Option<Only>, pub plan: &'a Plan }
/// Which light a bake wants: lobes at the baked surface, and whether light that comes straight from a lamp or after more bounces counts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Only { pub emit: bool, pub direct: bool, pub indirect: bool, pub diffuse: bool, pub glossy: bool, pub transmission: bool }
/// Reused memory of one thread.
pub struct Scratch { closures: Vec<Closures>, pub(crate) one: Closures, hits: Vec<Hit>, rngs: Vec<ShadeRng>, pub(crate) fog: Fog, /// The set of objects that the lamp in hand is shaded by.
    pub(crate) shades: u8 }
impl Default for Scratch { fn default() -> Self { Self { closures: vec![Closures::default(); BATCH], one: Closures::default(), hits: Vec::with_capacity(BATCH), rngs: Vec::with_capacity(BATCH), fog: Fog::default(), shades: NO_SET } } }
const BATCH: usize = 64;

/// Multiplier for shading that is stretched away from the shadow edge ("Shading Offset").
fn shift(cos: f32, k: f32) -> f32 { let c = cos.min(1.0); if c == 0.0 { return 0.0; } (c.clamp(-1.0, 1.0).acos() * k).cos().max(0.0) / c }
pub(crate) fn is_diffuse(k: u32) -> bool { (kind::DIFFUSE..=kind::DIFFUSE_TOON).contains(&k) }
pub(crate) fn is_subsurface(k: u32) -> bool { (kind::BSSRDF_BURLEY..=kind::BSSRDF_RANDOM_WALK_LEGACY).contains(&k) }
pub(crate) fn is_microfacet(k: u32) -> bool { (kind::GGX..=kind::ASHIKHMIN_SHIRLEY).contains(&k) }
pub(crate) fn is_transmission(k: u32) -> bool { matches!(k, kind::GGX_REFRACTION | kind::BECKMANN_REFRACTION | kind::THIN_GLASS_TRANSMISSION | kind::HAIR_TRANSMISSION) }
pub(crate) fn is_glass(k: u32) -> bool { matches!(k, kind::GGX_GLASS | kind::BECKMANN_GLASS | kind::HAIR_CHIANG | kind::HAIR_HUANG) }
fn is_lobe(k: u32) -> bool { k != 0 && !is_subsurface(k) && k != kind::RAY_PORTAL }

impl Tracer<'_> {
    pub(crate) fn add(&self, p: &Path, t: &mut Tile, light: Vec3, direct: bool) -> Vec3 {
        if let Some(o) = &self.only && !o.direct && direct && p.bounce <= 1 && !p.has(f::AT_START) { return Vec3::ZERO; }
        let l = self.clamp(light, direct); let i = p.px as usize;
        if let Some(c) = t.catch.get_mut(i) { if !p.has(f::CATCHER_HIT) { c.matte += l.extend(0.0); } if p.has(f::CATCHER_PASS) { c.catcher += l; return l; } }
        let c = &mut t.core[i]; c.rgb += l; if p.half { c.half += l; } l
    }
    fn clamp(&self, l: Vec3, direct: bool) -> Vec3 { let l = finite(l); let limit = if direct { self.opt.clamp_direct } else { self.opt.clamp_indirect } * 3.0; let s = l.abs().element_sum(); if limit > 0.0 && s > limit { l * (limit / s) } else { l } }
    fn clear(&self, p: &Path, t: &mut Tile, amount: f32) { let i = p.px as usize; if let Some(c) = t.catch.get_mut(i) { if !p.has(f::CATCHER_HIT) { c.matte.w += amount; } if p.has(f::CATCHER_PASS) { return; } } t.core[i].clear += amount; }

    /// Follows all paths to their ends.
    pub fn run(&self, paths: &mut Vec<Path>, t: &mut Tile, w: &mut Scratch) { self.run_from(paths, &[], t, w) }
    /// The same, for paths whose first hits are known already (none: all are to be found).
    pub fn run_from(&self, paths: &mut Vec<Path>, first: &[Found], t: &mut Tile, w: &mut Scratch) {
        let mut found: Vec<(u32, u32, Found)> = first.iter().enumerate().map(|(i, h)| (self.shader_at(h), i as u32, *h)).collect(); self.shade_all(&mut found, paths, t, w); let mut split: Vec<(Path, Found)> = vec![];
        while !paths.is_empty() {
            found.clear(); let mut kept = 0;
            for i in 0..paths.len() {
                let mut p = paths[i]; let Some((h, catcher)) = self.step(&mut p, t, w) else { continue };
                if catcher { split.push((Path { flags: p.flags | f::CATCHER_PASS, ..p }, h)); }
                found.push((self.shader_at(&h), kept as u32, h)); paths[kept] = p; kept += 1;
            }
            paths.truncate(kept); for (p, h) in split.drain(..) { found.push((self.shader_at(&h), paths.len() as u32, h)); paths.push(p); }
            self.shade_all(&mut found, paths, t, w);
        }
    }
    fn shade_all(&self, found: &mut [(u32, u32, Found)], paths: &mut Vec<Path>, t: &mut Tile, w: &mut Scratch) {
        // The same shader for as many neighbours as possible; the order within one shader stays.
        found.sort_unstable_by_key(|x| (x.0, x.1)); for group in found.chunk_by(|a, b| a.0 == b.0) { for c in group.chunks(BATCH) { self.batch(c, paths, t, w); } } paths.retain(|p| p.thr != Vec3::ZERO);
    }
    fn shader_at(&self, h: &Found) -> u32 { self.scene.insts[h.inst as usize].slot(h.prim).shader }
    /// Moves a path to the next surface; None when it ended. True: it met a shadow catcher and must be copied.
    fn step(&self, p: &mut Path, t: &mut Tile, w: &mut Scratch) -> Option<(Found, bool)> {
        let (s, o) = (self.scene, self.opt);
        loop {
            if self.short(p) && let Some(g) = o.fast_gi { p.ray.tmax = p.ray.tmax.min(g.distance); }
            let hit = s.nearest(&p.ray, p.sight(), p.on); let mut end = hit.map_or(p.ray.tmax, |h| h.t); let mut lamp = None;
            let mut met = |l: u32| { let lp = &s.lamps[l as usize]; if l != p.lamp && p.sees(lp.visible) && let Some(x) = lp.hit(p.ray.o, p.ray.d, p.ray.tmin, end) { lamp = Some(l); end = x; } };
            if s.solid_lamps.len() < 8 { for &l in &s.solid_lamps { met(l); } } else { let far = Ray { tmax: hit.map_or(p.ray.tmax, |h| h.t), ..p.ray }; intersect(&s.lamp_tree, &far, |h| { met(s.solid_lamps[h.prim as usize]); Reply::Ignore }); }
            let skin = lamp.is_none() && hit.is_some_and(|h| s.shaders[self.shader_at(&h) as usize].hollow);
            if !p.inside.is_empty() {
                // Russian roulette as below, before the volume. What goes straight on is only cut short where nothing can shine through.
                self.odds(p); let stop = p.keep < 1.0 && p.rng.get1(dim::TERMINATE) >= p.keep;
                match self.fog(p, end, stop || p.has(f::END | f::END_NEXT), t, w) { Event::Ended => return None, Event::Scattered => continue, Event::Passed => {} }
                if stop && !skin && lamp.is_none() && hit.is_some_and(|h| !s.shaders[self.shader_at(&h) as usize].may(has::EMISSION)) { return None; }
            }
            if skin && let Some(h) = hit { p.inside.cross(s.insts[h.inst as usize].slot(h.prim).medium, s.leaving(&h, p.ray.d)); p.ray.tmin = next_t(h.t); p.leg += 1; if p.leg > 1024 { return None; } continue; }
            if let Some(l) = lamp {
                // Lamps are seen but not in the way: the ray goes on behind.
                self.lamp_seen(p, l, end, t, w); p.transparent += 1; if p.transparent >= o.transparent_bounces { return None; } p.lamp = l; p.ray.tmin = next_t(end); p.leg += 1; continue;
            }
            let Some(h) = hit else { self.sky_seen(p, t, w); return None }; let inst = &s.insts[h.inst as usize];
            // Russian roulette, before the shader runs. Glowing surfaces still get to add their light.
            self.odds(p);
            if p.keep < 1.0 && p.rng.get1(dim::TERMINATE) >= p.keep || self.short(p) && !s.shaders[inst.slot(h.prim).shader as usize].see_through { if !s.shaders[inst.slot(h.prim).shader as usize].may(has::EMISSION) { return None; } p.flags |= f::END_NEXT; }
            let catcher = s.catchers && p.has(f::BACKGROUND) && !p.has(f::CATCHER_HIT) && inst.catcher && !inst.holdout;
            if catcher {
                let back = if o.transparent_film { Vec3::ZERO } else { self.clamp(p.thr * self.sky_light(p, w), true) };
                let c = &mut t.catch[p.px as usize]; c.n += 1.0; c.matte.w += avg(p.thr); c.back += back; p.flags |= f::CATCHER_HIT;
            }
            return Some((h, catcher));
        }
    }
    /// The chance that the path lives on; along one ray it only falls, as the same number decides each time.
    fn odds(&self, p: &mut Path) {
        let sure = if p.has(f::PASSED) { p.transparent <= self.opt.min_transparent_bounces + 1 } else { p.bounce <= self.opt.min_light_bounces + 1 };
        p.odds = p.odds.min(if sure { 1.0 } else { max3(p.thr.abs()).sqrt().min(1.0) }); p.keep = p.odds;
    }
    /// What the sky's shader gives along the path's ray.
    fn sky_light(&self, p: &Path, w: &mut Scratch) -> Vec3 {
        let sky = &self.scene.sky; let Some(k) = sky.shader else { return Vec3::ZERO }; if !p.sees(sky.visible) { return Vec3::ZERO; } let much = if self.short(p) { self.opt.fast_gi.map_or(1.0, |g| g.factor) } else { 1.0 }; if let Some(c) = sky.constant { return c * much; }
        let mut h = sky_hit(p.ray.d, 0, p.dd); p.mark(&mut h, self.opt); h.ray_depth += 1; self.glow(k, &h, w) * much
    }
    /// Fast GI: the path's next stretch only asks whether something is near.
    fn short(&self, p: &Path) -> bool { self.opt.fast_gi.is_some_and(|g| !g.add && (p.bounce + 1).saturating_sub(p.transmission + (p.glossy > 0) as u32) > g.bounces) }
    pub(crate) fn glow(&self, k: u32, h: &Hit, w: &mut Scratch) -> Vec3 { let sh = &self.scene.shaders[k as usize]; if let Some(g) = sh.glow { return g; } let host = Shading::new(self.scene, &[]); host.shader.set(k); xen_shade::eval(&sh.program, h, &host, &mut w.one); finite(w.one.emission) }
    /// Weight of light found by a bounce when the light could also have been chosen directly with `pdf`.
    fn weigh(&self, p: &Path, pdf: f32, what: Pick) -> f32 { if p.has(f::NO_MIS) { return 1.0; } let c = self.scene.lights.chance(p.from, p.normal, p.has(f::THROUGH), what); power_heuristic(p.pdf, pdf * c) }
    fn shine(&self, p: &Path, t: &mut Tile, l: Vec3, o: Origin) {
        // Light that the last surface is not to get, and light that is only ever sent straight as other shadows apply to it.
        if !p.has(f::NO_MIS) && o.shades != NO_SET || o.hidden && p.has(f::CATCHER_PASS) || !self.scene.lit_by(p.last, o.lights) { return; }
        let l = self.add(p, t, p.thr * l, p.bounce <= 1); self.note(p, t, l, Seen::Glow, o.group); if p.bounce == 0 && let Some(e) = t.extra.get_mut(p.px as usize) { e.emission += l; if p.has(f::FEATURES) { let a = p.feature * if p.bounce > 0 { l.clamp(Vec3::ZERO, Vec3::ONE) } else { l }; e.albedo += a; if p.half { e.albedo_half += a; } } } }
    fn lamp_light(&self, p: &Path, l: u32, at: Vec3, ng: Vec3, d: Vec3, dist: f32, w: &mut Scratch) -> Vec3 {
        let lp = &self.scene.lamps[l as usize]; let Some(k) = lp.program else { return lp.strength }; let uv = lp.uv(at); let (a, b) = ortho(ng);
        let mut h = Hit { position: at, ray_length: dist.min(f32::MAX), normal: ng, ng, incoming: -d, u: uv.x, v: uv.y, dpdu: a, dpdv: b, instance: NONE, prim: l, ..Default::default() }; p.mark(&mut h, self.opt); h.ray_depth += 1; lp.strength * self.glow(k as u32, &h, w)
    }
    fn lamp_seen(&self, p: &Path, l: u32, dist: f32, t: &mut Tile, w: &mut Scratch) {
        // A lamp that shines through things is left to direct light: a bounced ray would lose what is in between.
        let lp = &self.scene.lamps[l as usize]; if !lp.shadow && !p.has(f::NO_MIS) { return; } let (e, pdf) = lp.eval_hit(p.from, p.ray.d, dist, p.normal, p.has(f::THROUGH)); if e == 0.0 { return; }
        let at = p.ray.o + p.ray.d * dist; let ng = match &lp.shape { Shape::Area { dir, .. } => *dir, _ => (at - lp.co).normalize_or(-p.ray.d) }; let c = self.lamp_light(p, l, at, ng, p.ray.d, dist, w); self.shine(p, t, c * (e * self.weigh(p, pdf, Pick::Local(self.scene.lamp_emitter[l as usize] as usize))), lp.origin);
    }
    fn sky_seen(&self, p: &Path, t: &mut Tile, w: &mut Scratch) {
        let s = self.scene; self.far(p, t);
        for (i, &l) in s.suns.iter().enumerate() { let lp = &s.lamps[l as usize]; if !p.sees(lp.visible) || (!lp.shadow && !p.has(f::NO_MIS)) || lp.hit(p.ray.o, p.ray.d, 0.0, p.ray.tmax).is_none() { continue; } let (e, pdf) = lp.eval_hit(p.from, p.ray.d, f32::INFINITY, p.normal, false); let c = self.lamp_light(p, l, p.ray.d, -p.ray.d, p.ray.d, f32::MAX, w); self.shine(p, t, c * (e * self.weigh(p, pdf, Pick::Distant(i))), lp.origin); }
        if self.opt.transparent_film && p.has(f::BACKGROUND) { self.clear(p, t, avg(p.thr)); return; }
        let mut l = self.sky_light(p, w); if let (Some(m), Some(k)) = (&s.sky.map, s.sky_pick) { l *= self.weigh(p, m.pdf(p.ray.d), Pick::Distant(k)); }
        let l = self.add(p, t, p.thr * l, p.bounce <= 1); self.note(p, t, l, Seen::Sky, s.sky.group); if p.has(f::FEATURES) && let Some(e) = t.extra.get_mut(p.px as usize) { let a = p.feature * if p.bounce > 0 { l.clamp(Vec3::ZERO, Vec3::ONE) } else { l }; e.albedo += a; if p.half { e.albedo_half += a; } }
    }

    fn batch(&self, group: &[(u32, u32, Found)], paths: &mut [Path], t: &mut Tile, w: &mut Scratch) {
        let k = group[0].0; let sh = &self.scene.shaders[k as usize]; let mut hits = std::mem::take(&mut w.hits); let mut rngs = std::mem::take(&mut w.rngs); let mut cls = std::mem::take(&mut w.closures); hits.clear(); rngs.clear();
        for (i, (_, n, fo)) in group.iter().enumerate() {
            let p = &paths[*n as usize]; let mut h = self.scene.hit(fo, p.ray.o, p.ray.d, p.dp + fo.t * p.dd); p.mark(&mut h, self.opt); h.seed = i as u32; if sh.bump_correction { h.flags |= flag::BUMP_CORRECTION; } hits.push(h); rngs.push(ShadeRng { rng: p.rng, sharp: p.min_pdf });
        }
        let host = Shading::new(self.scene, &rngs); host.shader.set(k); if sh.flat_hair() { let h: Vec<Hit> = hits.iter().map(|h| self.scene.turned(h)).collect(); xen_shade::eval_batch(&sh.program, &h, &host, &mut cls[..group.len()]); } else { xen_shade::eval_batch(&sh.program, &hits, &host, &mut cls[..group.len()]); }
        for (i, (_, n, _)) in group.iter().enumerate() { self.shade(&mut paths[*n as usize], hits[i], &mut cls[i], t, w); }
        w.hits = hits; w.rngs = rngs; w.closures = cls;
    }
    /// Light, then the next direction. A path that ends gets a throughput of zero.
    fn shade(&self, p: &mut Path, mut h: Hit, cl: &mut Closures, t: &mut Tile, w: &mut Scratch) {
        let (s, o) = (self.scene, self.opt); let inst = &s.insts[h.instance as usize]; let end = |p: &mut Path| p.thr = Vec3::ZERO;
        cl.emission = finite(cl.emission); let keep = |cl: &mut Closures, f: &dyn Fn(&Closure) -> bool| { let mut n = 0; for i in 0..cl.lobes().len() { if f(&cl.list[i]) { cl.list[n] = cl.list[i]; n += 1; } } cl.count = n as u32; };
        if p.has(f::END) { keep(cl, &|c| c.kind == kind::TRANSPARENT); cl.flags &= !(has::EVAL | has::BSSRDF); }
        if let Some(q) = self.only.filter(|_| p.bounce == 0 && p.see & see::CAMERA != 0) {
            if !q.emit { cl.emission = Vec3::ZERO; } let want = |k: u32| if is_diffuse(k) || is_subsurface(k) { q.diffuse } else if is_transmission(k) { q.transmission } else if is_glass(k) { q.glossy || q.transmission } else if k == kind::TRANSPARENT { true } else { q.glossy }; keep(cl, &|c| want(c.kind));
        }
        let blur = if o.blur_glossy > 0.0 { p.min_pdf / o.blur_glossy } else { f32::INFINITY }; let blur = if blur < 1.0 { (1.0 - blur).sqrt() * 0.5 } else { 0.0 }; let n = cl.lobes().len();
        for c in &mut cl.list[..n] { if c.kind == kind::BSSRDF_BURLEY && p.has(f::DIFFUSE_BEFORE) { *c = Closure { weight: c.weight, kind: kind::DIFFUSE, normal: c.normal, sample_weight: avg(c.weight).abs(), ..Default::default() }; cl.flags |= has::BSDF | has::EVAL; } if blur > 0.0 && is_microfacet(c.kind) { c.alpha_x = c.alpha_x.max(blur); c.alpha_y = c.alpha_y.max(blur); if blur * blur > 5e-7 { cl.flags |= has::EVAL; } } }
        if (inst.holdout || cl.has(has::HOLDOUT)) && p.has(f::BACKGROUND) {
            let q = if inst.holdout { let q = Vec3::ONE - cl.transparent; keep(cl, &|c| c.kind == kind::TRANSPARENT); cl.emission = Vec3::ZERO; cl.flags &= has::TRANSPARENT; q } else { cl.holdout };
            self.clear(p, t, avg(q * p.thr)); if q.min_element() >= 1.0 { return end(p); }
        }
        if cl.emission != Vec3::ZERO && p.sees(inst.visible) {
            let k = if inst.glow_base == NONE { NONE } else { s.glow_of[(inst.glow_base + h.prim) as usize] };
            let m = if k == NONE || p.has(f::NO_MIS) { 1.0 } else { self.weigh(p, tri_pdf(&inst.world_tri(h.prim, p.ray.time), p.from, p.ray.d, h.ray_length), Pick::Local(k as usize)) }; p.flags |= if p.bounce == 0 { f::AT_START } else { 0 }; self.shine(p, t, cl.emission * m, inst.origin); p.flags &= !f::AT_START;
        }
        if p.has(f::END_NEXT) || p.keep == 0.0 { return end(p); } p.thr /= p.keep;
        if self.extra { self.tell(p, &h, cl, t, w); self.record(p, &h, cl, t); }
        let add = o.fast_gi.filter(|g| g.add); let first = self.ao && p.see & see::CAMERA != 0;
        if (first || add.is_some()) && !p.has(f::CATCHER_PASS) {
            let mut n = Vec3::ZERO; for c in cl.lobes() { if is_diffuse(c.kind) { n += c.normal * avg(c.weight).abs(); } } let weight: Vec3 = cl.lobes().iter().filter(|c| is_diffuse(c.kind)).map(|c| c.weight).sum(); let n = n.normalize_or(h.normal); let (d, _) = cos_hemisphere(n, p.rng.get2(dim::AO_PASS)); let (at, me) = self.start(&h, d);
            let r = Ray { o: at, d, tmin: 0.0, tmax: if o.ao_distance > 0.0 { o.ao_distance } else { f32::INFINITY }, time: p.ray.time }; let v = s.transmittance(&r, see::SHADOW, me, me, o.transparent_bounces.saturating_sub(p.transparent), &h, p.dp, &self.beyond(p, &h, d), &p.rng, w); let v = finite(p.thr * (Vec3::ONE - cl.transparent).clamp(Vec3::ZERO, Vec3::ONE) * v); if first { t.extra[p.px as usize].ao += v; } if let Some(g) = add { self.add(p, t, v * weight * g.factor, p.bounce == 0); }
        }
        loop {
            let (mut all, mut deep) = (0.0, 0.0); for c in cl.lobes() { if is_subsurface(c.kind) { deep += c.sample_weight; } if c.kind != 0 { all += c.sample_weight; } }
            self.direct(p, &h, cl, t, w); if all.partial_cmp(&0.0) != Some(std::cmp::Ordering::Greater) { return end(p); }
            let mut r = p.rng.get3(dim::BSDF); let x = r.z * all;
            if x >= deep || deep == 0.0 { r.z = ((x - deep) / (all - deep)).clamp(0.0, 0.999_999_94); return self.bounce(p, &h, cl, r); }
            // Under the skin and out again, where the light scatters evenly.
            let mut x = x; let mut c = Closure::default(); for q in cl.lobes() { if is_subsurface(q.kind) { c = *q; if x < q.sample_weight { break; } x -= q.sample_weight; } }
            p.rng.next_bounce(); p.thr *= c.weight * (all / c.sample_weight); let Some((fo, d, thr)) = subsurface::scatter(s, &h, &c, cl.normal, p.thr, &p.rng) else { return end(p) }; p.rng.next_bounce(); p.thr = thr; p.see &= !see::CAMERA; if p.lobe == 0 { p.lobe = 1; p.diffuse_share = Vec3::ONE; p.glossy_share = Vec3::ZERO; } if p.thr == Vec3::ZERO || !p.thr.is_finite() { return end(p); }
            let mut q = s.hit(&fo, h.position, d, p.dp); let at = s.surface(fo.inst, fo.prim, fo.u, fo.v, p.ray.time).position; q.position = at; q.ray_length = 0.0; p.mark(&mut q, o); let k = self.shader_at(&fo); let sh = &s.shaders[k as usize]; let mut n = q.normal;
            if sh.program.info.uses_bump && sh.may(has::BSSRDF) { let rngs = [ShadeRng { rng: p.rng, sharp: p.min_pdf }]; q.seed = 0; let host = Shading::new(s, &rngs); host.shader.set(k); xen_shade::eval(&sh.program, &q, &host, cl); let m: Vec3 = cl.lobes().iter().filter(|c| is_subsurface(c.kind)).map(|c| c.normal * avg(c.weight).abs()).sum(); n = m.normalize_or(n); }
            cl.clear(); cl.normal = q.normal; cl.count = 1; cl.flags = has::BSDF | has::EVAL; cl.list[0] = Closure { weight: Vec3::ONE, kind: kind::DIFFUSE, normal: n, sample_weight: 1.0, ..Default::default() }; h = q; p.on = (fo.inst, fo.prim);
        }
    }
    /// Where a shadow ray starts, and the triangle it must not meet.
    pub(crate) fn start(&self, h: &Hit, d: Vec3) -> (Vec3, (u32, u32)) { let (at, me) = self.scene.smooth_offset(h, d); if me { (self.scene.leave(h, at, d), (h.instance, h.prim)) } else { (at, (NONE, NONE)) } }
    /// All lobes towards `d`, without those the light does not shine on (`mask`: kinds of rays it is visible to).
    fn lobes(&self, cl: &Closures, h: &Hit, d: Vec3, mask: u32) -> (Vec3, f32) {
        let k = self.scene.insts[h.instance as usize].shading_offset; if mask & see::ALL == see::ALL && k == 1.0 { let e = bsdf::eval_all(cl, h, d, u32::MAX); return (e.value, e.pdf); }
        let hidden = !mask; let (mut v, mut pdf, mut sum) = (Vec3::ZERO, 0.0, 0.0);
        for c in cl.lobes() {
            // Subsurface lobes give nothing here but take their share of the picks.
            sum += c.sample_weight; if !is_lobe(c.kind) { continue; } let e = bsdf::eval(c, h, cl.normal, d); if e.pdf == 0.0 { continue; } pdf += e.pdf * c.sample_weight; let g = is_glass(c.kind); let tr = is_transmission(c.kind); let df = is_diffuse(c.kind);
            let off = (df && hidden & see::DIFFUSE != 0) || (tr && hidden & see::TRANSMIT != 0) || (!df && !tr && !g && hidden & see::GLOSSY != 0) || (g && hidden & (see::GLOSSY | see::TRANSMIT) == see::GLOSSY | see::TRANSMIT);
            if !off { v += e.value * c.weight * if k > 1.0 { shift(d.dot(c.normal), k) } else { 1.0 }; }
        }
        (v, if sum > 0.0 { pdf / sum } else { 0.0 })
    }
    /// One light chosen by the tree and one point on it. `n` is zero inside a volume; `me`: a glowing triangle that cannot light itself.
    pub(crate) fn choose(&self, p: &Path, at: Vec3, n: Vec3, through: bool, me: (u32, u32), r: Vec3, w: &mut Scratch) -> Option<Chosen> {
        let (what, chance) = self.scene.lights.pick(at, n, through, r.z)?; let mut c = self.light_from(p, at, n, through, me, what, Vec2::new(r.x, r.y), w)?; c.pdf *= chance; Some(c)
    }
    /// A point on one light. `pdf` is that of the direction alone.
    pub(crate) fn light_from(&self, p: &Path, at: Vec3, n: Vec3, through: bool, me: (u32, u32), what: Pick, r2: Vec2, w: &mut Scratch) -> Option<Chosen> {
        let (s, o) = (self.scene, self.opt);
        let lamp = |l: u32, w: &mut Scratch| { let lp = &s.lamps[l as usize]; let q = lp.sample(at, n, through, r2)?; Some(Chosen { d: q.d, dist: q.t, pdf: q.pdf, light: self.lamp_light(p, l, q.p, q.ng, q.d, q.t, w) * q.eval, at: q.p, lit: (NONE, NONE), mask: lp.visible, shadow: lp.shadow, meets: lp.has_size() && lp.shadow && lp.origin.shades == NO_SET, from: lp.origin }) };
        let got = match what {
            Pick::Local(e) if e < s.local_lamps.len() => lamp(s.local_lamps[e], w)?, Pick::Distant(i) if i < s.suns.len() => lamp(s.suns[i], w)?,
            Pick::Distant(_) => { let (m, k) = (s.sky.map.as_ref()?, s.sky.shader?); let (d, pdf) = m.sample(r2); if pdf <= 0.0 { return None; } let mut q = sky_hit(d, 0, 0.0); p.mark(&mut q, o); q.ray_depth += 1; Chosen { d, dist: f32::INFINITY, pdf, light: self.glow(k, &q, w), at: d, lit: (NONE, NONE), mask: s.sky.visible, shadow: true, meets: true, from: Origin { group: s.sky.group, ..Default::default() } } }
            Pick::Local(e) => {
                let g = s.glows[e - s.local_lamps.len()]; if (g.inst, g.prim) == me { return None; } let i = &s.insts[g.inst as usize]; let tri = i.world_tri(g.prim, p.ray.time); let (q, d, dist, pdf, u, v) = tri_sample(&tri, at, r2)?;
                let k = i.slot(g.prim).shader; let light = if let Some(c) = s.shaders[k as usize].glow { c } else { let mut q = s.hit(&Found { t: dist, u, v, inst: g.inst, prim: g.prim, time: p.ray.time }, at, d, 0.0); p.mark(&mut q, o); q.ray_depth += 1; self.glow(k, &q, w) }; Chosen { d, dist, pdf, light, at: q, lit: (g.inst, g.prim), mask: i.visible, shadow: true, meets: i.origin.shades == NO_SET, from: i.origin }
            }
        };
        (got.light != Vec3::ZERO && got.pdf > 0.0 && !(got.from.hidden && p.has(f::CATCHER_PASS))).then_some(got)
    }
    /// Light straight from a lamp or glowing surface, with one shadow ray.
    fn direct(&self, p: &Path, h: &Hit, cl: &Closures, t: &mut Tile, w: &mut Scratch) {
        let (s, o) = (self.scene, self.opt); if !cl.has(has::EVAL) || s.lights.is_empty() { return; }
        let Some(g) = self.choose(p, h.position, cl.normal, cl.has(has::TRANSMISSION), (h.instance, h.prim), p.rng.get3(dim::LIGHT), w) else { return };
        let (v, pb) = self.lobes(cl, h, g.d, g.mask); let l = p.thr * v * g.light * (if g.meets { power_heuristic(g.pdf, pb) } else { 1.0 } / g.pdf); if l == Vec3::ZERO || !l.is_finite() { return; }
        if !s.lit_by(h.instance, g.from.lights) { return; } w.shades = g.from.shades;
        let l = if g.shadow {
            let (mut from, me) = s.smooth_offset(h, g.d); let (d, dist) = if g.dist.is_infinite() { (g.d, g.dist) } else { safe_normalize_len(g.at - from) }; let me = if me { from = s.leave(h, from, d); (h.instance, h.prim) } else { (NONE, NONE) };
            let vis = if p.has(f::CATCHER_PASS) { see::SHADOW << see::CATCHER_SHIFT } else { see::SHADOW }; l * s.transmittance(&Ray { o: from, d, tmin: 0.0, tmax: dist, time: p.ray.time }, vis, me, g.lit, o.transparent_bounces.saturating_sub(p.transparent), h, p.dp, &self.beyond(p, h, d), &p.rng, w)
        } else { l };
        w.shades = NO_SET; if l != Vec3::ZERO { let l = self.add(p, t, l, p.bounce == 0); let seen = self.lamp_shares(p, h, cl, g.d); self.note(p, t, l, seen, g.from.group); }
    }
    /// The volumes on the side of the surface that `d` leads to.
    fn beyond(&self, p: &Path, h: &Hit, d: Vec3) -> Stack { let mut st = p.inside; if !self.scene.media.is_empty() && d.dot(h.ng) < 0.0 { st.cross(self.scene.insts[h.instance as usize].slot(h.prim).medium, h.flags & flag::BACKFACING != 0); } st }
    fn bounce(&self, p: &mut Path, h: &Hit, cl: &Closures, r: Vec3) {
        let o = self.opt; let b = bsdf::sample_all(cl, h, r); if b.label == 0 || b.pdf <= 0.0 { p.thr = Vec3::ZERO; return; } let mut v = b.value; let k = self.scene.insts[h.instance as usize].shading_offset;
        if k > 1.0 && b.label & (label::TRANSPARENT | label::PORTAL | label::SINGULAR) == 0 { v *= shift(b.wo.dot(cl.list[b.lobe as usize].normal), k); }
        p.thr *= v / b.pdf; if !p.thr.is_finite() { p.thr = Vec3::ZERO; return; } p.on = (h.instance, h.prim); p.rng.next_bounce(); p.leg = 0; p.odds = 1.0; if !self.scene.media.is_empty() { p.inside = if b.label & label::PORTAL != 0 { self.scene.stack_at(cl.list[b.lobe as usize].c0, p.ray.time) } else { self.beyond(p, h, b.wo) }; }
        if b.label & (label::TRANSPARENT | label::PORTAL) != 0 {
            p.transparent += 1; p.flags |= f::PASSED; if p.transparent >= o.transparent_bounces { p.flags |= f::END_NEXT; }
            if b.label & label::PORTAL != 0 { let c = &cl.list[b.lobe as usize]; if c.c0.distance_squared(h.position) > 1e-9 { p.on = (NONE, NONE); p.ray.o = c.c0; } else { p.ray.o = self.scene.leave(h, c.c0, b.wo); } p.ray.d = b.wo; p.ray.tmin = 0.0; p.ray.tmax = f32::INFINITY; p.lamp = NONE; p.flags |= f::NO_MIS; p.dp += h.ray_length * p.dd; } else { p.ray.tmin = next_t(h.ray_length); }
            return;
        }
        let d = b.wo.normalize(); p.dp += h.ray_length * p.dd; p.ray = Ray { o: self.scene.leave(h, h.position, d), d, tmin: 0.0, tmax: f32::INFINITY, time: p.ray.time }; p.lamp = NONE; p.pdf = b.pdf; p.min_pdf = p.min_pdf.min(p.pdf); p.from = h.position; p.normal = cl.normal;
        self.leave_by(p, h, cl, d, b.lobe as usize, b.label & label::SINGULAR != 0); p.last = h.instance;
        p.bounce += 1; p.flags &= !(f::REFLECT | f::SINGULAR | f::PASSED | f::NO_MIS | f::THROUGH); p.see = 0; let mut last = p.bounce > o.max_bounces;
        if b.label & label::REFLECT != 0 { p.flags = (p.flags | f::REFLECT) & !f::BACKGROUND; if b.label & label::DIFFUSE != 0 { p.diffuse += 1; last |= p.diffuse > o.diffuse_bounces; } else { p.glossy += 1; last |= p.glossy > o.glossy_bounces; } }
        else {
            p.see |= see::TRANSMIT; let c = &cl.list[b.lobe as usize]; let clear = |r: f32| b.label & label::DIFFUSE == 0 && if is_microfacet(c.kind) { c.alpha_x * c.alpha_y } else if b.label & label::SINGULAR != 0 { 0.0 } else { 1.0 } <= r.powi(4); if !o.transparent_glass.is_some_and(clear) { p.flags &= !f::BACKGROUND; } p.transmission += 1; last |= p.transmission > o.transmission_bounces; }
        if last { p.flags |= f::END; }
        if b.label & label::DIFFUSE != 0 { p.see |= see::DIFFUSE; p.flags |= f::DIFFUSE_BEFORE; } else { p.see |= see::GLOSSY; if b.label & label::SINGULAR != 0 { p.flags |= f::SINGULAR | f::NO_MIS; } } if cl.has(has::TRANSMISSION) { p.flags |= f::THROUGH; }
    }
    /// Data passes and what guides the denoiser: the colour and normal of the first surface that is not a mirror.
    fn record(&self, p: &mut Path, h: &Hit, cl: &Closures, t: &mut Tile) {
        if p.has(f::CATCHER_PASS) { return; } let s = self.scene; let e = &mut t.extra[p.px as usize]; let inst = &s.insts[h.instance as usize];
        if p.has(f::BACKGROUND) && !p.has(f::DATA_DONE) {
            if p.first { if let Some(c) = &s.camera { e.depth = c.depth(h.position); } e.position = h.position; e.object = inst.info.index; e.material = s.shaders[inst.slot(h.prim).shader as usize].pass_index; }
            if !cl.has(has::TRANSPARENT | has::PORTAL) || avg(Vec3::ONE - cl.transparent) >= 0.5 { let n: Vec3 = cl.lobes().iter().filter(|c| c.kind != kind::TRANSPARENT && c.kind != kind::RAY_PORTAL).map(|c| c.normal * avg(c.weight).abs()).sum(); e.shown_normal += n.normalize_or(h.normal); e.uv += s.uv(h); p.flags |= f::DATA_DONE; }
        }
        if !p.has(f::FEATURES) { return; } let (mut n, mut soft, mut mirror, mut clear, mut sum, mut rough) = (Vec3::ZERO, Vec3::ZERO, Vec3::ZERO, Vec3::ZERO, 0.0, 0.0); let mut edge = 0.0;
        for c in cl.lobes() {
            if c.kind == kind::TRANSPARENT { clear += c.weight; continue; } if c.kind == kind::RAY_PORTAL { continue; }
            let a = if is_subsurface(c.kind) { c.weight } else { bsdf::albedo(c, h, true, true) }; let k = avg(a); n += c.normal * k; let r = if is_microfacet(c.kind) { safe_sqrt(c.alpha_x * c.alpha_y) } else { 1.0 }; let d = smoothstep(r / 0.15); soft += a * d; mirror += a * (1.0 - d); sum += k; rough += k * d; edge += k * r.sqrt();
        }
        if p.bounce == 0 { let row = self.plan.rows.len(); let [_, a, b] = self.plan.guide; let mut put = |i: u16, v: Vec3| if i != crate::passes::NO { t.more[p.px as usize * row + i as usize] += finite(v * p.feature).extend(0.0); }; put(a, mirror); if sum > 0.0 { put(b, Vec3::splat(edge / sum)); } }
        let part = if sum > 0.0 { n /= sum; smoothstep(rough / sum * 2.0) } else { 0.0 }; let all = sum + avg(clear);
        if part > 0.0 { let n = finite(n * (if all > 0.0 { sum / all } else { 1.0 } * part * avg(p.feature))); let a = finite(soft * part * p.feature); e.normal += n; e.albedo += a; if p.half { e.normal_half += n; e.albedo_half += a; } }
        let rest = mirror * (1.0 - part) + clear; if max3(rest.abs()) > 1e-4 { p.feature *= rest; } else { p.flags &= !f::FEATURES; }
    }
}
/// Solid angle of a triangle.
fn solid(a: Vec3, b: Vec3, c: Vec3) -> f32 { 2.0 * a.dot(b.cross(c)).abs().atan2(1.0 + b.dot(c) + a.dot(c) + a.dot(b)) }
/// Big or near triangles are sampled by solid angle, small far ones by area (Cycles' rule).
fn near(t: &[Vec3; 3], n: Vec3, p: Vec3) -> bool { let long = (t[1] - t[0]).length_squared().max((t[2] - t[0]).length_squared()).max((t[2] - t[1]).length_squared()); let h = n.dot(t[0] - p) / n.length().max(1e-30); long > h * h }
pub fn tri_pdf(t: &[Vec3; 3], p: Vec3, d: Vec3, dist: f32) -> f32 {
    let n = (t[1] - t[0]).cross(t[2] - t[0]); let l = n.length(); if l == 0.0 { return 0.0; }
    if near(t, n, p) { let s = t.map(|v| (v - p).normalize_or_zero()); let w = solid(s[0], s[1], s[2]); if w > 0.0 { 1.0 / w } else { 0.0 } } else { let c = n.dot(d).abs() / l; if c == 0.0 { 0.0 } else { dist * dist / (c * 0.5 * l) } }
}
/// Point, direction, distance, density per solid angle, barycentrics.
pub fn tri_sample(t: &[Vec3; 3], p: Vec3, r: Vec2) -> Option<(Vec3, Vec3, f32, f32, f32, f32)> {
    let n = (t[1] - t[0]).cross(t[2] - t[0]); if n == Vec3::ZERO { return None; }
    if near(t, n, p) {
        let [a, b, c] = t.map(|v| (v - p).normalize_or_zero()); let w = solid(a, b, c); if w <= 0.0 { return None; } let (cb, cc) = (a.dot(c), a.dot(b)); let ca = a.cross(b).normalize_or_zero().dot(a.cross(c).normalize_or_zero()).clamp(-1.0, 1.0); let sa = safe_sqrt(1.0 - ca * ca); let al = ca.acos();
        let (sp, cp) = (r.x * w - al).sin_cos(); let (u, v) = (cp - ca, sp + sa * cc); let num = (v * cp - u * sp) * ca - v; let den = (v * sp + u * cp) * sa; let q = if den == 0.0 { 1.0 } else { (num / den).clamp(-1.0, 1.0) };
        let e = (a * q + (c - a * cb).normalize_or_zero() * safe_sqrt(1.0 - q * q)).normalize_or_zero(); let z = 1.0 - r.y * (1.0 - e.dot(b)); let d = (b * z + (e - b * e.dot(b)).normalize_or_zero() * safe_sqrt(1.0 - z * z)).normalize_or_zero();
        // Rounding can aim just beside the triangle: take the plane's point and pull it onto the triangle, or light gets lost.
        let k = n.dot(d); if k == 0.0 { return None; } let q = p + d * (n.dot(t[0] - p) / k) - t[0]; let (e, f, nn) = (t[1] - t[0], t[2] - t[0], n.length_squared()); let (u, v) = ((q.cross(f).dot(n) / nn).max(0.0), (e.cross(q).dot(n) / nn).max(0.0)); let s = (u + v).max(1.0);
        let (u, v) = (u / s, v / s); let at = t[0] + e * u + f * v; let (d, dist) = safe_normalize_len(at - p); return (dist > 0.0).then_some((at, d, dist, 1.0 / w, u, v));
    }
    let (mut u, mut v) = (r.x, r.y); if v > u { u *= 0.5; v -= u; } else { v *= 0.5; u -= v; } let at = crate::geom::blend(t[0], t[1], t[2], u, v); let (d, dist) = safe_normalize_len(at - p); let pdf = tri_pdf(t, p, d, dist); (pdf > 0.0).then_some((at, d, dist, pdf, u, v))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn triangle_light_sampling_is_fair() {
        // Mean of cos/pdf over the triangle, against shooting rays over the sphere.
        for (scale, z) in [(1.0, 1.0), (0.2, 3.0), (0.03, 0.05)] {
            let t = [Vec3::new(-1.0, -0.5, z), Vec3::new(1.2, -0.3, z + 0.3), Vec3::new(0.1, 1.0, z)].map(|v| Vec3::new(v.x * scale, v.y * scale, v.z)); let (mut a, mut b) = (0.0f64, 0.0f64); let n = 1 << 18;
            for i in 0..n { let r = Rng::from_seed(1, i); let got = tri_sample(&t, Vec3::ZERO, r.get2(0)); assert!(got.is_some()); if let Some((at, d, dist, pdf, u, v)) = got { a += (d.z / pdf) as f64; assert!((tri_pdf(&t, Vec3::ZERO, d, dist) / pdf - 1.0).abs() < 1e-3); assert!(at.distance(crate::geom::blend(t[0], t[1], t[2], u, v)) < 1e-4); }
                let (d, _, pdf) = uniform_cone(Vec3::Z, 1.0, r.get2(1)); if tri(&Ray { o: Vec3::ZERO, d, tmin: 0.0, tmax: 1e9, time: 0.0 }, 1e9, t[0], t[1], t[2]).is_some() { b += (d.z / pdf) as f64; } }
            assert!((a / b - 1.0).abs() < 0.02, "{} {}", a / n as f64, b / n as f64);
        }
    }
}

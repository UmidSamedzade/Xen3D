//! Passes beyond the picture itself: light by the way it took, colours, mist, motion, light groups, AOVs and Cryptomatte. What
//! goes where follows Cycles' film kernels (Apache-2.0).
use crate::{film::Film, math::*, options::{Pass, RenderOptions}, path::*, scene::*};
use glam::{Mat4, Vec3, Vec4};
use rayon::prelude::*;
use xen_shade::{Closures, Hit, bsdf, has, kind};

pub(crate) const NO: u16 = u16::MAX;
/// Where in a pixel's row of `Tile::more` each pass is summed up.
#[derive(Clone, Debug)]
pub struct Plan { pub rows: Vec<Pass>, light: [u16; 12], mist: u16, vector: u16, pub guide: [u16; 3], groups: Vec<u16>, aovs: Vec<u16>, pub crypto: [bool; 3], /// Pairs of name and weight kept a pixel.
    pub ids: usize, any: bool }
pub const LIGHT: [Pass; 12] = [Pass::DiffuseDirect, Pass::DiffuseIndirect, Pass::DiffuseColor, Pass::GlossyDirect, Pass::GlossyIndirect, Pass::GlossyColor, Pass::TransmissionDirect, Pass::TransmissionIndirect, Pass::TransmissionColor, Pass::VolumeDirect, Pass::VolumeIndirect, Pass::Environment];
/// How light reached the path's current end.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Seen { /// The path met something that shines.
    Glow, Sky, /// A lamp lit the last point, by these shares of the diffuse and glossy lobes (counted at the first surface only).
    Lamp(Vec3, Vec3) }
impl Plan {
    pub fn new(o: &RenderOptions) -> Self {
        let mut rows = vec![]; let mut put = |p: Pass| -> u16 { if let Some(i) = rows.iter().position(|x| *x == p) { return i as u16; } rows.push(p); rows.len() as u16 - 1 }; let want = |p: Pass| o.passes.contains(&p); let mut get = |p: Pass| if want(p) { put(p) } else { NO };
        let mut light = LIGHT.map(&mut get); let (mist, vector) = (get(Pass::Mist), get(Pass::Vector)); let guide = [Pass::DenoisingDepth, Pass::DenoisingSpecular, Pass::DenoisingRoughness].map(&mut get); let groups: Vec<u16> = (0..o.light_groups.len()).map(|i| get(Pass::LightGroup(i as u8))).collect(); let aovs: Vec<u16> = (0..o.aovs.len()).map(|i| get(Pass::Aov(i as u8))).collect();
        // Light by lobe is shown over the lobe's colour.
        for k in 0..3 { if light[k * 3] != NO || light[k * 3 + 1] != NO { light[k * 3 + 2] = put(LIGHT[k * 3 + 2]); } }
        let crypto = [0, 1, 2].map(|k| o.passes.iter().any(|p| matches!(p, Pass::Crypto(q, _) if *q == k))); let ids = 2 * (o.crypto_levels.clamp(1, 16).div_ceil(2) as usize);
        let any = !rows.is_empty() || crypto.contains(&true); Self { rows, light, mist, vector, guide, groups, aovs, crypto, ids, any }
    }
    pub fn pairs(&self) -> usize { self.crypto.iter().filter(|c| **c).count() * self.ids }
    /// For other renderers: where everything goes, u32::MAX for nowhere. 12 kinds of light, mist, vector, three guides, the first pair of each Cryptomatte
    /// (counted from 0), then pairs of each, light groups, AOVs and rows; then the rows of the groups and of the AOVs.
    pub fn table(&self) -> Vec<u32> {
        let at = |i: &u16| if *i == NO { u32::MAX } else { *i as u32 }; let mut n = 0; let first = self.crypto.map(|c| if c { n += self.ids as u32; n - self.ids as u32 } else { u32::MAX });
        self.light.iter().chain([&self.mist, &self.vector]).chain(&self.guide).map(at).chain(first).chain([self.ids, self.groups.len(), self.aovs.len(), self.rows.len()].map(|x| x as u32)).chain(self.groups.iter().chain(&self.aovs).map(at)).collect()
    }
    /// Whether anything is to be gathered.
    pub fn any(&self) -> bool { self.any }
    fn by_lobe(&self) -> bool { self.light[..11].iter().any(|x| *x != NO) }
}
/// The share of the light towards `d` that the diffuse and the glossy lobes send on.
fn shares(cl: &Closures, h: &Hit, d: Vec3) -> (Vec3, Vec3) {
    let (mut a, mut b, mut all) = (Vec3::ZERO, Vec3::ZERO, Vec3::ZERO);
    for c in cl.lobes() { if c.kind == 0 || is_subsurface(c.kind) || c.kind == kind::TRANSPARENT || c.kind == kind::RAY_PORTAL { continue; } let v = bsdf::eval(c, h, cl.normal, d).value * c.weight; all += v; if is_diffuse(c.kind) { a += v; } else if is_glossy(c.kind, c.normal, d) { b += v; } }
    (safe_div(a, all), safe_div(b, all))
}
fn is_glossy(k: u32, n: Vec3, d: Vec3) -> bool { if is_glass(k) { n.dot(d) > 0.0 } else { !is_transmission(k) } }
/// Cryptomatte's number for a name: MurmurHash3, with an exponent that is neither zero nor infinite.
pub fn crypto_id(name: &str) -> f32 { f32::from_bits({ let h = murmur3(name.as_bytes()); let e = (h >> 23 & 255).clamp(1, 254); h & 0x807f_ffff | e << 23 }) }
/// MurmurHash3 x86 32 with seed 0 (Austin Appleby, public domain).
pub fn murmur3(b: &[u8]) -> u32 {
    let mix = |k: u32| k.wrapping_mul(0xcc9e_2d51).rotate_left(15).wrapping_mul(0x1b87_3593); let mut h = 0u32; let (c, r) = b.as_chunks::<4>(); for k in c { h = (h ^ mix(u32::from_le_bytes(*k))).rotate_left(13).wrapping_mul(5).wrapping_add(0xe654_6b64); }
    if !r.is_empty() { let mut t = [0; 4]; t[..r.len()].copy_from_slice(r); h ^= mix(u32::from_le_bytes(t)); } h ^= b.len() as u32; h ^= h >> 16; h = h.wrapping_mul(0x85eb_ca6b); h ^= h >> 13; h = h.wrapping_mul(0xc2b2_ae35); h ^ h >> 16
}
impl Tracer<'_> {
    /// Books light that has just been added to the picture.
    pub(crate) fn note(&self, p: &Path, t: &mut Tile, l: Vec3, seen: Seen, group: u8) {
        let pl = self.plan; if !pl.any || l == Vec3::ZERO || p.has(f::CATCHER_HIT | f::CATCHER_PASS) { return; } let row = pl.rows.len(); let more = &mut t.more[p.px as usize * row..][..row]; let mut put = |i: u16, v: Vec3| if i != NO { more[i as usize] += v.extend(0.0); };
        if let Some(g) = pl.groups.get(group as usize) { put(*g, l); }
        let (kind, dw, gw, direct) = match seen { Seen::Lamp(a, b) if p.lobe == 0 => (1, a, b, true), Seen::Lamp(..) => (p.lobe, p.diffuse_share, p.glossy_share, p.bounce == 0), _ => (p.lobe, p.diffuse_share, p.glossy_share, p.bounce == 1) }; let k = !direct as usize;
        match kind { 0 => if seen == Seen::Sky { put(pl.light[11], l); }, 1 => { put(pl.light[k], l * dw); put(pl.light[3 + k], l * gw); put(pl.light[6 + k], l * (Vec3::ONE - dw - gw)); } _ => put(pl.light[9 + k], l) }
    }
    /// The sky behind everything, for the denoiser's depth.
    pub(crate) fn far(&self, p: &Path, t: &mut Tile) { if self.plan.guide[0] != NO && p.has(f::FEATURES) { let row = self.plan.rows.len(); t.more[p.px as usize * row + self.plan.guide[0] as usize].x += f32::INFINITY; } }
    pub(crate) fn fog_note(&self, p: &Path, t: &mut Tile, l: Vec3, group: u8) { let q = Path { lobe: if p.lobe == 0 { 2 } else { p.lobe }, ..*p }; self.note(&q, t, l, Seen::Lamp(Vec3::ZERO, Vec3::ZERO), group); }
    pub(crate) fn lamp_shares(&self, p: &Path, h: &Hit, cl: &Closures, d: Vec3) -> Seen { if p.lobe == 0 && self.plan.by_lobe() { let (a, b) = shares(cl, h, d); Seen::Lamp(a, b) } else { Seen::Lamp(Vec3::ZERO, Vec3::ZERO) } }
    /// Remembers through which lobes the path leaves the first surface.
    pub(crate) fn leave_by(&self, p: &mut Path, h: &Hit, cl: &Closures, d: Vec3, lobe: usize, sharp: bool) {
        if p.lobe != 0 { return; } p.lobe = 1; if !self.plan.by_lobe() { return; } let c = &cl.list[lobe];
        (p.diffuse_share, p.glossy_share) = if sharp { let one = |b: bool| if b { Vec3::ONE } else { Vec3::ZERO }; (one(is_diffuse(c.kind)), one(!is_diffuse(c.kind) && is_glossy(c.kind, c.normal, d))) } else { shares(cl, h, d) };
    }
    /// What the first surface tells about itself. Before `record`, which marks it as done.
    pub(crate) fn tell(&self, p: &Path, h: &Hit, cl: &Closures, t: &mut Tile, w: &mut Scratch) {
        let pl = self.plan; if !pl.any || p.has(f::CATCHER_PASS) { return; } let s = self.scene; let row = pl.rows.len(); let px = p.px as usize; let inst = &s.insts[h.instance as usize];
        if pl.guide[0] != NO && p.has(f::FEATURES) { t.more[px * row + pl.guide[0] as usize].x += finite(p.feature * h.ray_length).element_sum() / 3.0; }
        if !p.has(f::BACKGROUND) { return; } let more = &mut t.more[px * row..][..row];
        if !p.has(f::DATA_DONE) {
            if pl.vector != NO && (!cl.has(has::TRANSPARENT | has::PORTAL) || avg(Vec3::ONE - cl.transparent) >= 0.5) { more[pl.vector as usize] += s.flow(h); }
            if !pl.aovs.is_empty() { for (k, a) in &s.shaders[inst.slot(h.prim).shader as usize].aovs { let v = self.glow(*a, h, w); if let Some(i) = pl.aovs.get(*k as usize).filter(|i| **i != NO) { more[*i as usize] += v.extend(1.0); } } }
        }
        if pl.crypto.contains(&true) {
            let k = avg(p.thr) * (1.0 - avg(cl.transparent)); let mut at = px * pl.pairs();
            if k > 0.0 { let names = [inst.names[0], s.shaders[inst.slot(h.prim).shader as usize].name, inst.names[1]]; for (id, _) in names.iter().zip(pl.crypto).filter(|x| x.1) { keep(&mut t.ids[at..at + pl.ids], *id, k); at += pl.ids; } }
        }
        for (k, want) in [(0usize, 0usize), (1, 1), (2, 2)] {
            let i = pl.light[k * 3 + 2]; if i == NO { continue; } let mut v = Vec3::ZERO;
            for c in cl.lobes() { if c.kind == 0 || c.kind == kind::TRANSPARENT || c.kind == kind::RAY_PORTAL { continue; } let sss = is_subsurface(c.kind); v += match want { 0 if sss => c.weight, 0 if is_diffuse(c.kind) => bsdf::albedo(c, h, true, true), 1 if !sss && !is_diffuse(c.kind) && !is_transmission(c.kind) => bsdf::albedo(c, h, true, false), 2 if is_transmission(c.kind) || is_glass(c.kind) => bsdf::albedo(c, h, false, true), _ => Vec3::ZERO }; }
            more[i as usize] += finite(v * p.thr).extend(0.0);
        }
        if pl.mist != NO && let Some(c) = &s.camera { let m = &self.opt.mist; let x = ((c.position().distance(h.position) - m[0]) / m[1].max(1e-20)).clamp(0.0, 1.0).powf(m[2]); more[pl.mist as usize].x += (1.0 - x) * avg(p.thr * (Vec3::ONE - cl.transparent)); }
    }
}
/// Adds to the pair with this name, or takes a free one; the last also takes what no longer fits.
pub(crate) fn keep(ids: &mut [(f32, f32)], id: f32, w: f32) { let n = ids.len(); for (i, x) in ids.iter_mut().enumerate() { if x.1 == 0.0 { *x = (id, w); return; } if x.0 == id || i == n - 1 { x.1 += w; return; } } }
impl Prepared {
    /// Where the point came from and goes to in one frame, in pixels.
    fn flow(&self, h: &Hit) -> Vec4 {
        let Some(c) = &self.camera else { return Vec4::ZERO }; let i = &self.insts[h.instance as usize]; let l = i.to_local.transform_point3(h.position); let c0 = |m: Option<&Mat4>, p: Vec3| c.project(m, p);
        let at = |k: usize| { let m = i.flow.as_deref(); let q = match m.filter(|m| m.positions.len() == 3).zip(i.geom()) { Some((m, g)) => { let v = g.corners[h.prim as usize].map(|c| m.positions[k][i.mesh.corner_vert[c as usize] as usize]); crate::geom::blend(v[0], v[1], v[2], h.u, h.v) } None => l };
            c0(c.flow.as_ref().map(|m| &m[k / 2]), match m.filter(|m| m.matrices.len() == 3) { Some(m) => m.matrices[k].transform_point3(q), None => i.to_world.transform_point3(q) }) };
        let now = c0(None, h.position); let (a, b) = (at(0) - now, now - at(2)); Vec4::new(a.x, a.y, b.x, b.y)
    }
}
/// One of these passes from the sums.
pub(crate) fn develop(f: &Film, o: &RenderOptions, p: Pass) -> Option<Vec<Vec4>> {
    let pl = &f.plan; let row = pl.rows.len(); let n = |i: usize| 1.0 / f.core[i].n.max(1) as f32; let every = |g: &(dyn Fn(usize) -> Vec4 + Sync)| (0..f.core.len()).into_par_iter().map(g).collect::<Vec<_>>();
    if let Pass::Crypto(k, level) = p {
        let first = pl.crypto[..k as usize].iter().filter(|c| **c).count() * pl.ids; let two = level as usize * 2; if two + 2 > pl.ids { return None; }
        return Some(every(&|i| { let mut v = f.ids[i * pl.pairs() + first..][..pl.ids].to_vec(); v.sort_by(|a, b| b.1.total_cmp(&a.1)); let (a, b) = (v[two], v[two + 1]); Vec4::new(a.0, a.1 * n(i), b.0, b.1 * n(i)) }));
    }
    let at = pl.rows.iter().position(|x| *x == p)?; let get = |i: usize, k: usize| f.more[i * row + k];
    Some(match p {
        Pass::Mist => every(&|i| { let v = 1.0 - get(i, at).x * n(i); Vec4::new(v, v, v, 1.0) }), Pass::DenoisingDepth => every(&|i| { let v = get(i, at).x; let v = if v.is_finite() { v } else { f32::MAX } * n(i); Vec4::new(v, v, v, 1.0) }), Pass::Vector => every(&|i| get(i, at) * n(i)), Pass::Aov(_) | Pass::DenoisingSpecular | Pass::DenoisingRoughness => every(&|i| get(i, at) * n(i)),
        Pass::DiffuseColor | Pass::GlossyColor | Pass::TransmissionColor => every(&|i| (get(i, at).truncate() * n(i)).extend(1.0)),
        _ => { let over = LIGHT[..9].iter().position(|x| *x == p).map(|k| pl.light[k / 3 * 3 + 2] as usize); every(&|i| match over { None => (get(i, at).truncate() * n(i) * o.exposure).extend(1.0), Some(c) => (even_div(get(i, at).truncate(), get(i, c).truncate()) * o.exposure).extend(1.0) }) }
    })
}
/// Division where a channel without colour takes what the others say.
fn even_div(a: Vec3, b: Vec3) -> Vec3 {
    let mut v = safe_div(a, b); let (x, y, z) = (b.x == 0.0, b.y == 0.0, b.z == 0.0);
    match (x, y, z) { (true, true, _) if !z => { v.x = v.z; v.y = v.z; } (true, _, true) if !y => { v.x = v.y; v.z = v.y; } (_, true, true) if !x => { v.y = v.x; v.z = v.x; } (true, false, false) => v.x = 0.5 * (v.y + v.z), (false, true, false) => v.y = 0.5 * (v.x + v.z), (false, false, true) => v.z = 0.5 * (v.x + v.y), _ => {} } v
}
/// The view layer's switches, their passes in Blender's order, with the names and channels it gives them in files.
const SWITCHES: [(&str, Pass, &str, &str); 25] = [("use_pass_z", Pass::Depth, "Depth", "Z"), ("use_pass_mist", Pass::Mist, "Mist", "Z"), ("use_pass_position", Pass::Position, "Position", "XYZ"), ("use_pass_normal", Pass::Normal, "Normal", "XYZ"), ("use_pass_vector", Pass::Vector, "Vector", "XYZW"), ("use_pass_uv", Pass::Uv, "UV", "UVA"),
    ("use_pass_object_index", Pass::ObjectId, "Object Index", "X"), ("use_pass_material_index", Pass::MaterialId, "Material Index", "X"), ("use_pass_diffuse_direct", Pass::DiffuseDirect, "Diffuse Direct", "RGB"), ("use_pass_diffuse_indirect", Pass::DiffuseIndirect, "Diffuse Indirect", "RGB"), ("use_pass_diffuse_color", Pass::DiffuseColor, "Diffuse Color", "RGB"),
    ("use_pass_glossy_direct", Pass::GlossyDirect, "Glossy Direct", "RGB"), ("use_pass_glossy_indirect", Pass::GlossyIndirect, "Glossy Indirect", "RGB"), ("use_pass_glossy_color", Pass::GlossyColor, "Glossy Color", "RGB"), ("use_pass_transmission_direct", Pass::TransmissionDirect, "Transmission Direct", "RGB"), ("use_pass_transmission_indirect", Pass::TransmissionIndirect, "Transmission Indirect", "RGB"), ("use_pass_transmission_color", Pass::TransmissionColor, "Transmission Color", "RGB"),
    ("use_pass_volume_direct", Pass::VolumeDirect, "Volume Direct", "RGB"), ("use_pass_volume_indirect", Pass::VolumeIndirect, "Volume Indirect", "RGB"), ("use_pass_emit", Pass::Emission, "Emission", "RGB"), ("use_pass_environment", Pass::Environment, "Environment", "RGB"), ("use_pass_ambient_occlusion", Pass::Ao, "Ambient Occlusion", "RGB"), ("use_pass_shadow_catcher", Pass::ShadowCatcher, "Shadow Catcher", "RGB"), ("pass_debug_sample_count", Pass::Samples, "Debug Sample Count", "X"), ("", Pass::Combined, "Combined", "RGBA")];
const DENOISING: [(Pass, &str, &str); 6] = [(Pass::Noisy, "Noisy Image", "RGBA"), (Pass::Albedo, "Denoising Albedo", "RGB"), (Pass::DenoisingNormal, "Denoising Normal", "XYZ"), (Pass::DenoisingDepth, "Denoising Depth", "Z"), (Pass::DenoisingSpecular, "Denoising Specular Albedo", "RGB"), (Pass::DenoisingRoughness, "Denoising Roughness", "X")];
const CRYPTO: [(&str, &str); 3] = [("use_pass_cryptomatte_object", "CryptoObject"), ("use_pass_cryptomatte_material", "CryptoMaterial"), ("use_pass_cryptomatte_asset", "CryptoAsset")];
impl RenderOptions {
    /// Adds the passes that the scene's view layer asks for. The second value: those it asks for that do not exist here.
    pub fn with_passes(mut self, doc: &xen_core::Document) -> (Self, Vec<String>) {
        let (v, c) = (doc.scene.get("ViewLayer"), doc.scene.get("CyclesRenderLayerSettings")); let on = |k: &str| v.bool(k) || c.bool(k); let list = |k: &str| -> Vec<Vec<String>> { v.get(k).and_then(|v| v.as_str()).and_then(|v| serde_json::from_str(v).ok()).unwrap_or_default() };
        self.aovs = list("_xen:aovs").into_iter().filter_map(|r| <[String; 2]>::try_from(r).ok()).map(|[n, k]| (n, k == "COLOR")).collect(); self.light_groups = list("_xen:lightgroups").into_iter().flatten().collect();
        for (k, p, ..) in SWITCHES { if !k.is_empty() && on(k) { self.passes.push(p); } } let clean = c.get("use_denoising").and_then(|v| v.as_bool()).unwrap_or(true) && doc.scene.get("CyclesRenderSettings").bool("use_denoising"); if c.bool("denoising_store_passes") { self.passes.extend(DENOISING.iter().map(|d| d.0).filter(|p| *p != Pass::Noisy || clean)); }
        self.passes.extend((0..self.aovs.len()).map(|i| Pass::Aov(i as u8))); self.passes.extend((0..self.light_groups.len()).map(|i| Pass::LightGroup(i as u8))); self.crypto_levels = v.get("pass_cryptomatte_depth").and_then(|v| v.as_i64()).unwrap_or(6).clamp(2, 16) as u32;
        for (k, (s, _)) in CRYPTO.iter().enumerate() { if v.bool(s) { self.passes.extend((0..self.crypto_levels.div_ceil(2)).map(|l| Pass::Crypto(k as u8, l as u8))); } }
        if let Some(w) = doc.scene.world.and_then(|w| doc.worlds.get(w)) { let m = |k: &str, d: f32| w.props.get(&format!("mist_settings.{k}")).and_then(|v| v.as_f64()).map_or(d, |v| v as f32); self.mist = [m("start", 5.0), m("depth", 25.0), match w.props.get("mist_settings.falloff").and_then(|v| v.as_str()) { Some("LINEAR") => 1.0, Some("INVERSE_QUADRATIC") => 0.5, _ => 2.0 }]; }
        let missing = [("use_pass_volume_scatter", "Volume Scatter"), ("use_pass_volume_transmit", "Volume Transmit"), ("use_pass_volume_majorant", "Volume Majorant"), ("pass_render_time", "Render Time")].into_iter().filter(|x| on(x.0)).map(|x| x.1.to_string()).collect(); (self, missing)
    }
    /// Name and channels of a pass in Blender's files.
    pub fn pass_name(&self, p: Pass) -> (String, String) {
        match p {
            Pass::LightGroup(i) => (format!("Combined_{}", self.light_groups[i as usize]), "RGB".into()), Pass::Aov(i) => { let a = &self.aovs[i as usize]; (a.0.clone(), if a.1 { "RGBA" } else { "X" }.into()) } Pass::Crypto(k, l) => (format!("{}{l:02}", CRYPTO[k as usize].1), "rgba".into()),
            p => { let x = SWITCHES.iter().find(|x| x.1 == p).map(|x| (x.2, x.3)).or_else(|| DENOISING.iter().find(|x| x.0 == p).map(|x| (x.1, x.2))).unwrap_or(("", "")); (x.0.into(), x.1.into()) }
        }
    }
}
/// What Cryptomatte asks a file's header to tell: keys and values, for a view layer's name.
pub fn crypto_header(o: &RenderOptions, s: &xen_core::EvalScene, layer: &str) -> Vec<(String, String)> {
    let mut out = vec![]; let doc = &s.doc;
    for (k, (_, name)) in CRYPTO.iter().enumerate() {
        if !o.passes.iter().any(|p| matches!(p, Pass::Crypto(q, _) if *q as usize == k)) { continue; } let full = format!("{layer}.{name}"); let key = format!("{:08x}", murmur3(full.as_bytes()))[..7].to_string();
        let mut names: Vec<String> = match k { 1 => ["default_surface".to_string()].into_iter().chain(doc.materials.iter().map(|m| m.1.name.clone())).collect(), _ => s.instances.iter().map(|i| i.object).chain(s.lights.iter().map(|l| l.object)).filter_map(|o| doc.objects.get(o)).map(|o| if k == 0 { o.name.clone() } else { top_name(doc, o) }).collect() }; names.sort(); names.dedup();
        let quote = |s: &str| s.chars().fold(String::new(), |mut a, c| { if c == '"' || c == '\\' { a.push('\\'); } a.push(c); a }); let list = names.iter().map(|n| format!("\"{}\":\"{:08x}\"", quote(n), crypto_id(n).to_bits())).collect::<Vec<_>>().join(",");
        for (a, b) in [("name", full.as_str()), ("hash", "MurmurHash3_32"), ("conversion", "uint32_to_float32"), ("manifest", &format!("{{{list}}}"))] { out.push((format!("cryptomatte/{key}/{a}"), b.to_string())); }
    } out
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names_hash_as_blender_writes_them() { for (n, h) in [("b", 0x95de7e03u32), ("light", 0xa43a4adf), ("w", 0xff439d1f), ("default_surface", 0x78d05529)] { assert_eq!(crypto_id(n).to_bits(), h, "{n}"); } }
    #[test]
    fn missing_colours_follow_the_others() { assert_eq!(even_div(Vec3::new(1.0, 1.0, 0.0), Vec3::new(2.0, 1.0, 0.0)), Vec3::new(0.5, 1.0, 0.75)); assert_eq!(even_div(Vec3::X, Vec3::X * 4.0), Vec3::splat(0.25)); }
    #[test]
    fn the_last_pair_takes_the_rest() { let mut v = [(0.0, 0.0); 2]; for i in 1..5 { keep(&mut v, i as f32, 1.0); } keep(&mut v, 1.0, 0.5); assert_eq!(v, [(1.0, 1.5), (2.0, 3.0)]); }
}

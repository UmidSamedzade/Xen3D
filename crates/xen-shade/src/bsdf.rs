//! Sampling and evaluating closures. Directions are unit, world space and point away from the surface; `n` is `Closures::normal`.
//! Values include |cos| and exclude `Closure::weight`, except in the `_all` functions. A lobe with zero roughness cannot be evaluated:
//! `eval` gives 0 and `sample` returns a huge pdf (1e6) with a value to match, as Cycles does.
use crate::{generated, types::*};
use bytemuck::{Pod, Zeroable};
use xen_core::{Vec2, Vec3};

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct BsdfEval { pub value: Vec3, pub pdf: f32 }

/// Bits of `BsdfSample::label`.
pub mod label { pub const TRANSMIT: u32 = 1; pub const REFLECT: u32 = 2; pub const DIFFUSE: u32 = 4; pub const GLOSSY: u32 = 8; pub const SINGULAR: u32 = 16; pub const TRANSPARENT: u32 = 32; pub const PORTAL: u32 = 64; }

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct BsdfSample {
    pub wo: Vec3,
    /// 0: nothing sampled, end the path.
    pub label: u32,
    pub value: Vec3, pub pdf: f32,
    pub roughness: Vec2,
    /// Relative index of refraction crossed (1 for reflection).
    pub eta: f32,
    /// Which of `Closures::list` was picked (0 for a single-lobe call).
    pub lobe: u32,
}

/// One lobe: value and pdf of scattering `hit.incoming` into `wo`.
pub fn eval(c: &Closure, hit: &Hit, n: Vec3, wo: Vec3) -> BsdfEval { generated::xen_bsdf_eval(c, hit, n, wo) }
/// One lobe: picks a direction from three uniform numbers in 0..1.
pub fn sample(c: &Closure, hit: &Hit, n: Vec3, rand: Vec3) -> BsdfSample { generated::xen_bsdf_sample(c, hit, n, rand) }
pub fn pdf(c: &Closure, hit: &Hit, n: Vec3, wo: Vec3) -> f32 { eval(c, hit, n, wo).pdf }
/// Directional albedo times the closure's weight: Cycles' colour passes and denoising albedo.
pub fn albedo(c: &Closure, hit: &Hit, reflection: bool, transmission: bool) -> Vec3 { generated::xen_bsdf_albedo(c, hit, reflection, transmission) }
/// All lobes together, weighted, with the mixture's pdf. `skip` leaves one lobe out (u32::MAX: none).
pub fn eval_all(cl: &Closures, hit: &Hit, wo: Vec3, skip: u32) -> BsdfEval { generated::xen_bsdf_eval_all(cl, hit, wo, skip) }
/// Picks a lobe by `sample_weight`, samples it, and returns the whole mixture's value and pdf there. BSSRDFs are never picked but
/// count in the pdf, as in `eval_all`: with them present call this only after `pick` has chosen another lobe.
pub fn sample_all(cl: &Closures, hit: &Hit, rand: Vec3) -> BsdfSample { generated::xen_bsdf_sample_all(cl, hit, rand) }
/// Picks any lobe, BSSRDFs too: (index, chance of it, `u` rescaled to 0..1 for reuse). None when there is no lobe.
pub fn pick(cl: &Closures, u: f32) -> Option<(usize, f32, f32)> {
    let l = cl.lobes(); let total: f32 = l.iter().map(|c| c.sample_weight).sum(); if total.is_nan() || total <= 0.0 { return None; }
    let r = u.clamp(0.0, 1.0) * total; let mut before = 0.0; let mut last = None;
    for (i, c) in l.iter().enumerate() {
        if c.sample_weight <= 0.0 { continue; } let after = before + c.sample_weight; last = Some((i, c.sample_weight / total, 1.0 - f32::EPSILON)); if r < after { return Some((i, c.sample_weight / total, ((r - before) / c.sample_weight).clamp(0.0, 1.0 - f32::EPSILON))); } before = after;
    }
    last
}

/// How a volume scatters: the density per solid angle of turning by an angle whose cosine is `cos` (1: straight on), all lobes together
/// by their sample weights, as Cycles mixes them.
pub fn phase_eval(cl: &Closures, cos: f32) -> f32 { let (mut v, mut w) = (0.0, 0.0); for c in cl.lobes() { v += c.sample_weight * generated::xen_phase_eval(c, cos); w += c.sample_weight; } if w > 0.0 { v / w } else { 0.0 } }
/// Picks a turn: the cosine of its angle and the density per solid angle. None without a scattering lobe.
pub fn phase_sample(cl: &Closures, u: f32, pick_u: f32) -> Option<(f32, f32)> { let (i, _, _) = pick(cl, pick_u)?; let cos = generated::xen_phase_cos(&cl.list[i], u); Some((cos, phase_eval(cl, cos))) }

/// Which light pass a lobe counts in, as Cycles sorts them. Glass is both glossy (its reflection) and transmission.
pub fn is_diffuse(k: u32) -> bool { matches!(k, kind::DIFFUSE | kind::OREN_NAYAR | kind::TRANSLUCENT | kind::ROUGH_TRANSLUCENT | kind::SHEEN | kind::DIFFUSE_TOON) }
pub fn is_glossy(k: u32) -> bool { matches!(k, kind::VELVET | kind::GGX | kind::BECKMANN | kind::ASHIKHMIN_SHIRLEY | kind::GLOSSY_TOON | kind::HAIR_REFLECTION | kind::HAIR_CHIANG | kind::HAIR_HUANG | kind::GGX_GLASS | kind::BECKMANN_GLASS) }
pub fn is_transmission(k: u32) -> bool { matches!(k, kind::GGX_REFRACTION | kind::BECKMANN_REFRACTION | kind::THIN_GLASS_TRANSMISSION | kind::HAIR_TRANSMISSION | kind::GGX_GLASS | kind::BECKMANN_GLASS) }

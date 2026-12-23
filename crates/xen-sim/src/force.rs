//! Force fields. Sizes and directions of each kind were measured in Blender 5.2 with one particle of mass 1 at rest and in movement; `push` gives newtons as particles feel them.
use crate::{contact::Surface, noise};
use std::sync::Arc;
use xen_core::glam::{Mat3, Mat4, Vec3};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind { Force, Wind, Vortex, Magnet, Harmonic, Charge, LennardJones, Texture, Boid, Turbulence, Drag, Flow }
impl Kind {
    pub fn of(s: &str) -> Option<Self> { Some(match s { "FORCE" => Self::Force, "WIND" => Self::Wind, "VORTEX" => Self::Vortex, "MAGNET" => Self::Magnet, "HARMONIC" => Self::Harmonic, "CHARGE" => Self::Charge, "LENNARDJ" => Self::LennardJones, "TEXTURE" => Self::Texture, "BOID" => Self::Boid, "TURBULENCE" => Self::Turbulence, "DRAG" => Self::Drag, "FLUID_FLOW" => Self::Flow, _ => return None }) }
    /// The name of its weight among a simulation's effector weights.
    pub fn weight(self) -> &'static str { match self { Self::Force => "force", Self::Wind => "wind", Self::Vortex => "vortex", Self::Magnet => "magnetic", Self::Harmonic => "harmonic", Self::Charge => "charge", Self::LennardJones => "lennardjones", Self::Texture => "texture", Self::Boid => "boid", Self::Turbulence => "turbulence", Self::Drag => "drag", Self::Flow => "smokeflow" } }
}
/// Where a field comes from: `Points` counts every point as a field of its own.
#[derive(Clone)]
pub enum Source { Point, Line, Plane, Surface(Arc<Surface>), Points(Arc<Vec<Vec3>>) }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fall { Sphere, Tube, Cone }
/// The strength falls with (1 + distance - min) ^ -power, and is nothing beyond max.
#[derive(Clone, Copy, Debug, Default)]
pub struct Reach { pub power: f32, pub min: Option<f32>, pub max: Option<f32> }
impl Reach { fn at(&self, d: f32) -> f32 { if self.max.is_some_and(|m| d > m) { return 0.0; } let d = (d - self.min.unwrap_or(0.0)).max(0.0); if self.power == 0.0 { 1.0 } else { (1.0 + d).powf(-self.power) } } }
pub type Sample = Arc<dyn Fn(Vec3) -> Vec3 + Send + Sync>;
#[derive(Clone)]
pub struct Field {
    pub kind: Kind, pub source: Source, pub fall: Fall, pub reach: Reach, pub radial: Reach, /// 0 both sides, 1 only in front, -1 only behind.
    pub side: i8, pub place: Mat4, pub strength: f32, pub damping: f32, /// Slows what moves through it.
    pub flow: f32, pub size: f32, pub noise: f32, pub seed: u32, pub inverse_square: bool, pub planar: bool, pub global: bool, /// Its share by the effector weights.
    pub weight: f32, /// For textures the push at a point in the field's own space, for the flow of a fluid its velocity at a point of the world.
    pub sample: Option<Sample>, /// The object it belongs to, by the caller's count.
    pub owner: u32,
}
impl Default for Field { fn default() -> Self { Self { kind: Kind::Force, source: Source::Point, fall: Fall::Sphere, reach: Reach::default(), radial: Reach::default(), side: 0, place: Mat4::IDENTITY, strength: 1.0, damping: 0.0, flow: 0.0, size: 0.0, noise: 0.0, seed: 0, inverse_square: false, planar: false, global: false, weight: 1.0, sample: None, owner: u32::MAX } } }
/// What a field looks at in the thing it pushes.
#[derive(Clone, Copy, Debug)]
pub struct Who { pub size: f32, pub charge: f32, pub time: f32 }
impl Default for Who { fn default() -> Self { Self { size: 0.05, charge: 0.0, time: 0.0 } } }
impl Field {
    /// The force on something at `p` moving with `v`.
    pub fn push(&self, p: Vec3, v: Vec3, who: &Who) -> Vec3 {
        if self.weight == 0.0 { return Vec3::ZERO; } match &self.source { Source::Points(l) => l.iter().map(|c| self.from(*c, p, v, who)).sum(), Source::Surface(s) => match s.near(p) { Some(c) => self.from(c, p, v, who), None => Vec3::ZERO }, _ => self.from(self.place.w_axis.truncate(), p, v, who) }
    }
    fn from(&self, at: Vec3, p: Vec3, v: Vec3, who: &Who) -> Vec3 {
        let axis = self.place.z_axis.truncate().normalize_or(Vec3::Z); let to = p - at; let along = to.dot(axis); let side = to - axis * along; let plane = matches!(self.source, Source::Plane);
        if self.side as f32 * along < 0.0 { return Vec3::ZERO; }
        let way = match self.source { Source::Plane => axis * along, Source::Line => side, _ => to }; let far = way.length(); let mut dir = way.normalize_or_zero(); if plane && self.kind != Kind::Vortex { dir = axis * if along < 0.0 { -1.0 } else { 1.0 }; } if self.planar { dir = (dir - axis * dir.dot(axis)).normalize_or_zero(); }
        let dist = if plane && self.kind == Kind::Vortex { side.length() } else { far };
        let share = match self.fall { Fall::Sphere => self.reach.at(dist), Fall::Tube => self.reach.at(along.abs()) * self.radial.at(side.length()), Fall::Cone => self.reach.at(along.abs()) * self.radial.at(along.abs().atan2(side.length()).to_degrees().mul_add(-1.0, 90.0)) }; if share == 0.0 { return Vec3::ZERO; }
        let share = if self.inverse_square && far > 0.0 { share / (far * far) } else { share }; let mut s = self.strength;
        if self.noise > 0.0 { s += self.noise * (noise::unit(self.seed as u64, (who.time * 1000.0) as i64 as u64 ^ (p.x.to_bits() as u64) << 20, 0) * 1.25 - 0.46); }
        let f = match self.kind {
            Kind::Force => dir * s, Kind::Wind => axis * s,
            // About a point it only turns; about an axis it also holds what turns, and what moves is dragged along.
            Kind::Vortex => { let turn = axis.cross(to); if plane { let w = s * share; return (turn * w - side * w * w - v * (1.0 + self.flow) * share) * self.weight; } turn.normalize_or_zero() * far * s }
            Kind::Magnet => { let b = if plane { axis } else { axis.cross(dir).normalize_or_zero() } * s; v.cross(b) }
            Kind::Harmonic => return (-(way - dir * self.size) * s - v * (2.0 * self.damping * s.max(0.0).sqrt()) - v * self.flow) * share * self.weight,
            Kind::Charge => dir * s * who.charge * far,
            Kind::LennardJones => { let x = (who.size / far.max(1e-6)).min(4.0); let x6 = x.powi(6); dir * (s * (x6 * x6 - x6)).clamp(-who.size.max(0.01), who.size.max(0.01)) }
            Kind::Texture => match &self.sample { Some(f) => { let m = Mat3::from_mat4(self.place); m * f(if self.global { p } else { self.place.inverse().transform_point3(p) }) * s } None => Vec3::ZERO },
            Kind::Turbulence => { let q = if self.global { p } else { p - at } / self.size.max(1e-3) + Vec3::splat(0.37); noise::perlin3(q, self.seed) * s * TURBULENCE }
            Kind::Drag => return -v * (v.length() * s.min(2.0) + self.damping.min(2.0)) * share * self.weight,
            Kind::Flow => match &self.sample { Some(f) => (f(p) - v) * self.flow * s, None => Vec3::ZERO }, Kind::Boid => Vec3::ZERO,
        };
        let f = if self.flow != 0.0 && self.kind != Kind::Flow { f - v * self.flow } else { f }; f * share * self.weight
    }
}
/// Gives the noise the spread Blender's has: 0.18 along each axis at strength 1.
const TURBULENCE: f32 = 0.68;
/// The sum of all fields but those of `own`.
pub fn sum(fields: &[Field], own: u32, p: Vec3, v: Vec3, who: &Who) -> Vec3 { fields.iter().filter(|f| f.owner != own || own == u32::MAX).map(|f| f.push(p, v, who)).sum() }

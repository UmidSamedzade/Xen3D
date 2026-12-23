//! What a brush is: its shape, falloff and the settings of each type, named as Blender names them.
use std::f32::consts::PI;
use xen_core::*;

macro_rules! kinds { ($($n:ident = $s:literal),* $(,)?) => {
    #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)] pub enum Kind { $($n),* }
    impl Kind { pub const ALL: &[(&str, Kind)] = &[$(($s, Kind::$n)),*]; pub fn name(self) -> &'static str { match self { $(Kind::$n => $s),* } } }
} }
kinds! { Draw = "DRAW", DrawSharp = "DRAW_SHARP", Clay = "CLAY", ClayStrips = "CLAY_STRIPS", ClayThumb = "CLAY_THUMB", Layer = "LAYER", Inflate = "INFLATE", Blob = "BLOB", Crease = "CREASE", Smooth = "SMOOTH", Plane = "PLANE",
    MultiplaneScrape = "MULTIPLANE_SCRAPE", Pinch = "PINCH", Grab = "GRAB", ElasticDeform = "ELASTIC_DEFORM", SnakeHook = "SNAKE_HOOK", Thumb = "THUMB", Pose = "POSE", Nudge = "NUDGE", Rotate = "ROTATE", Topology = "TOPOLOGY", Boundary = "BOUNDARY",
    SceneProject = "SCENE_PROJECT", Cloth = "CLOTH", Simplify = "SIMPLIFY", Mask = "MASK", FaceSets = "DRAW_FACE_SETS", DisplacementEraser = "DISPLACEMENT_ERASER", DisplacementSmear = "DISPLACEMENT_SMEAR", Paint = "PAINT", Smear = "SMEAR", Blur = "BLUR" }
impl Kind {
    pub fn parse(s: &str) -> Result<Self> { Self::ALL.iter().find(|k| k.0 == s).map(|k| k.1).ok_or_else(|| XenError::invalid(format!("unknown sculpt brush type \"{s}\"; the types are {}", Self::ALL.iter().map(|k| k.0).collect::<Vec<_>>().join(", ")))) }
    /// Those that pull one place along instead of adding dabs.
    pub fn pulls(self) -> bool { matches!(self, Kind::Grab | Kind::ElasticDeform | Kind::SnakeHook | Kind::Thumb | Kind::Pose | Kind::Boundary | Kind::Rotate) }
    /// Do nothing until the stroke has a direction.
    pub(crate) fn waits(self) -> bool { matches!(self, Kind::Plane | Kind::ClayStrips | Kind::ClayThumb | Kind::MultiplaneScrape | Kind::Pinch | Kind::Nudge | Kind::Topology | Kind::SnakeHook) }
}

/// Strength from the middle of a brush (1) to its edge (0), by Blender's preset names or a curve sampled from the middle outward.
#[derive(Clone, Debug, PartialEq, Default)]
pub enum Falloff { #[default] Smooth, Smoother, Sphere, Root, Sharp, Lin, Pow4, InvSquare, Constant, Curve(Vec<f32>) }
impl Falloff {
    pub fn parse(s: &str) -> Result<Self> { Ok(match s { "SMOOTH" => Self::Smooth, "SMOOTHER" => Self::Smoother, "SPHERE" => Self::Sphere, "ROOT" => Self::Root, "SHARP" => Self::Sharp, "LIN" => Self::Lin, "POW4" => Self::Pow4, "INVSQUARE" => Self::InvSquare, "CONSTANT" => Self::Constant, _ => return Err(XenError::invalid(format!("unknown falloff \"{s}\"; the presets are SMOOTH, SMOOTHER, SPHERE, ROOT, SHARP, LIN, POW4, INVSQUARE and CONSTANT"))) }) }
    /// `t` runs from 0 in the middle to 1 at the edge.
    #[inline] pub fn at(&self, t: f32) -> f32 {
        if t >= 1.0 { return 0.0; } let p = 1.0 - t.max(0.0);
        match self { Self::Smooth => smooth(p), Self::Smoother => p * p * p * (p * (p * 6.0 - 15.0) + 10.0), Self::Sphere => (2.0 * p - p * p).sqrt(), Self::Root => p.sqrt(), Self::Sharp => p * p, Self::Lin => p, Self::Pow4 => p * p * p * p, Self::InvSquare => p * (2.0 - p), Self::Constant => 1.0,
            Self::Curve(c) => { if c.is_empty() { return 0.0; } let x = (1.0 - p) * (c.len() - 1) as f32; let i = (x as usize).min(c.len() - 1); let j = (i + 1).min(c.len() - 1); let k = x - i as f32; c[i] * (1.0 - k) + c[j] * k } }
    }
}
#[inline] pub fn smooth(p: f32) -> f32 { p * p * (3.0 - 2.0 * p) }
/// Hardness moves the start of the falloff outward.
#[inline] pub fn harden(t: f32, h: f32) -> f32 { if h <= 0.0 { t } else if t < h { 0.0 } else if h >= 1.0 { 1.0 } else { (t - h) / (1.0 - h) } }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)] pub enum SculptPlane { #[default] Area, View, X, Y, Z }
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)] pub enum Elastic { #[default] Grab, GrabBiscale, GrabTriscale, Scale, Twist }
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)] pub enum Slide { #[default] Drag, Pinch, Expand }
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)] pub enum PoseDeform { #[default] RotateTwist, ScaleTranslate, SquashStretch }
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)] pub enum PoseOrigin { #[default] Topology, FaceSets, FaceSetsFk }
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)] pub enum BoundaryDeform { #[default] Bend, Expand, Inflate, Grab, Twist, Smooth }
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)] pub enum BoundaryFalloff { #[default] Constant, Radius, Loop, LoopInvert }
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)] pub enum ClothDeform { #[default] Drag, Push, PinchPoint, PinchPerpendicular, Inflate, Grab, Expand, SnakeHook }
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)] pub enum ClothArea { #[default] Local, Global, Dynamic }
/// Where a brush texture is read. Its coordinates run from -1 to 1 over the brush, or are object space.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)] pub enum MapMode { #[default] AreaPlane, ViewPlane, Tiled, Random, Anchored, Solid }

/// A place for a texture to be read at; gives red, green, blue and intensity.
pub type TexFn<'a> = &'a (dyn Fn(Vec3) -> [f32; 4] + Sync);

#[derive(Clone, Debug)]
pub struct Brush {
    pub kind: Kind, /// In object space.
    pub radius: f32, pub strength: f32, pub invert: bool, pub falloff: Falloff, pub hardness: f32, pub projected: bool,
    pub accumulate: bool, pub front_only: bool, pub front_limit: Option<[f32; 2]>, pub view: Option<Vec3>, pub sculpt_plane: SculptPlane, pub original_normal: bool, pub original_plane: bool,
    pub normal_radius: f32, pub area_radius: f32, pub plane_offset: f32, pub plane_trim: Option<f32>, pub plane_height: f32, pub plane_depth: f32, pub swap_depth: bool, pub stabilize_normal: f32, pub stabilize_plane: f32,
    pub height: f32, pub pinch: f32, pub normal_weight: f32, pub rake: f32, pub auto_smooth: f32, pub inverse_smooth_pressure: bool, pub topology_rake: f32, pub tip_roundness: f32, pub tip_scale_x: f32,
    pub pressure_strength: bool, pub pressure_size: bool, pub pressure_hardness: bool, pub pressure_offset: bool, pub pressure_area: bool,
    pub persistent: bool, pub bidirectional: bool, pub minimum_distance: f32,
    pub elastic: Elastic, pub volume: f32, pub snake_elastic: bool, pub slide: Slide, pub smear: Slide, pub surface_smooth: bool, pub shape_preservation: f32, pub current_vertex: f32, pub surface_iterations: u32,
    pub scrape_angle: f32, pub scrape_dynamic: bool,
    pub pose: PoseDeform, pub pose_origin: PoseOrigin, pub pose_offset: f32, pub pose_smooth: u32, pub pose_segments: u32, pub pose_anchored: bool, pub pose_lock: bool, pub connected_only: bool, pub disconnected_distance: f32,
    pub boundary: BoundaryDeform, pub boundary_falloff: BoundaryFalloff, pub boundary_offset: f32,
    pub cloth: ClothDeform, pub cloth_area: ClothArea, pub cloth_plane_falloff: bool, pub cloth_mass: f32, pub cloth_damping: f32, pub cloth_limit: f32, pub cloth_falloff: f32, pub cloth_soft: f32, pub cloth_pin: bool, pub cloth_target: bool,
    pub lock: [bool; 3], pub gravity: f32, pub down: Vec3, /// Texture placement.
    pub map: MapMode, pub tex_scale: Vec3, pub tex_offset: Vec3, pub tex_angle: f32, pub tex_rake: bool, pub tex_random: f32, pub tex_bias: f32, pub displace_by_color: bool,
    pub color: [f32; 3], pub secondary: [f32; 3], pub blend: crate::color::Blend, pub flow: f32, pub density: f32, pub wet_mix: f32, pub wet_persistence: f32, pub wet_radius: f32,
}
impl Brush {
    pub fn new(kind: Kind, radius: f32) -> Self {
        Self { kind, radius, strength: 0.5, invert: false, falloff: Falloff::Smooth, hardness: 0.0, projected: false, accumulate: false, front_only: false, front_limit: None, view: None, sculpt_plane: SculptPlane::Area, original_normal: false, original_plane: false,
            normal_radius: 0.5, area_radius: 0.5, plane_offset: 0.0, plane_trim: None, plane_height: 1.0, plane_depth: 0.0, swap_depth: false, stabilize_normal: 0.0, stabilize_plane: 0.0, height: 0.5, pinch: 0.5, normal_weight: 0.0, rake: 0.0,
            auto_smooth: 0.0, inverse_smooth_pressure: false, topology_rake: 0.0, tip_roundness: 1.0, tip_scale_x: 1.0, pressure_strength: false, pressure_size: false, pressure_hardness: false, pressure_offset: false, pressure_area: false, persistent: false,
            bidirectional: false, minimum_distance: 0.0, elastic: Elastic::Grab, volume: 0.0, snake_elastic: false, slide: Slide::Drag, smear: Slide::Drag, surface_smooth: false, shape_preservation: 0.5, current_vertex: 0.5, surface_iterations: 4,
            scrape_angle: 60f32.to_radians(), scrape_dynamic: false, pose: PoseDeform::RotateTwist, pose_origin: PoseOrigin::Topology, pose_offset: 0.0, pose_smooth: 4, pose_segments: 1, pose_anchored: true, pose_lock: false, connected_only: true, disconnected_distance: 0.1,
            boundary: BoundaryDeform::Bend, boundary_falloff: BoundaryFalloff::Constant, boundary_offset: 0.0, cloth: ClothDeform::Drag, cloth_area: ClothArea::Local, cloth_plane_falloff: false, cloth_mass: 1.0, cloth_damping: 0.01, cloth_limit: 2.5, cloth_falloff: 0.75, cloth_soft: 0.0, cloth_pin: false, cloth_target: false,
            lock: [false; 3], gravity: 0.0, down: -Vec3::Z, map: MapMode::AreaPlane, tex_scale: Vec3::ONE, tex_offset: Vec3::ZERO, tex_angle: 0.0, tex_rake: false, tex_random: 0.0, tex_bias: 0.0, displace_by_color: false,
            color: [1.0; 3], secondary: [0.0; 3], blend: crate::color::Blend::Mix, flow: 1.0, density: 1.0, wet_mix: 0.0, wet_persistence: 0.0, wet_radius: 0.5 }
    }
    pub fn check(&self) -> Result<()> {
        if !(self.radius > 0.0 && self.radius.is_finite()) { return Err(XenError::invalid(format!("a brush needs a radius above 0, not {}", self.radius))); }
        if !self.strength.is_finite() { return Err(XenError::invalid("the brush strength is not a number")); } Ok(())
    }
    /// How strong a dab is, before falloff. The strength counts squared for brushes that add up and plainly for those that pull.
    pub(crate) fn power(&self, p: f32) -> f32 {
        let q = if self.pressure_strength { p.max(0.0) } else { 1.0 }; let s = self.strength; let dir = if self.invert { -1.0 } else { 1.0 };
        match self.kind {
            Kind::Grab | Kind::ElasticDeform | Kind::SnakeHook | Kind::Pose | Kind::Boundary => s, Kind::Rotate => s * dir, Kind::ClayStrips => s * s * q * q.sqrt() * dir, Kind::ClayThumb => s * s * q * 1.3,
            Kind::Smooth => if self.invert { -s * s * q } else { s * s * q }, Kind::Layer | Kind::Mask | Kind::Draw | Kind::DrawSharp | Kind::Clay | Kind::Blob | Kind::Crease | Kind::Pinch | Kind::Inflate => s * s * q * dir,
            Kind::Paint | Kind::Smear | Kind::Blur => s * q, Kind::Cloth => s * s * q * 10.0, _ => s * s * q,
        }
    }
}
/// Which vertices a stroke leaves alone by itself.
#[derive(Clone, Debug, Default)]
pub struct Auto { pub topology: bool, pub face_sets: bool, pub boundary_edges: bool, pub boundary_face_sets: bool, pub steps: u32, /// Some(true): only cavities, Some(false): all but them.
    pub cavity: Option<bool>, pub cavity_factor: f32, pub cavity_blur: u32, pub cavity_curve: Option<Vec<f32>>, /// Half angle and falloff.
    pub start_normal: Option<[f32; 2]>, pub view_normal: Option<[f32; 2]>, pub view_occlusion: bool }
impl Auto { pub fn any(&self) -> bool { self.topology || self.face_sets || self.boundary_edges || self.boundary_face_sets || self.cavity.is_some() || self.start_normal.is_some() || self.view_normal.is_some() || self.view_occlusion } }
/// 1 within the limit, falling to 0 over `fall` of what is left to a right angle and more.
pub(crate) fn within_angle(n: Vec3, d: Vec3, l: [f32; 2]) -> f32 { let a = n.dot(d).clamp(-1.0, 1.0).acos(); let hi = l[0]; let lo = hi * (1.0 - l[1]); if a <= lo { 1.0 } else if a >= hi || hi >= PI && lo >= PI { if hi >= PI { 1.0 } else { 0.0 } } else { 1.0 - (a - lo) / (hi - lo) } }

/// Copies of each dab on the other sides.
#[derive(Clone, Debug)]
pub struct Symmetry { pub mirror: [bool; 3], pub radial: [u32; 3], pub tile: [bool; 3], pub tile_offset: Vec3, /// Weaker where copies overlap.
    pub feather: bool }
impl Default for Symmetry { fn default() -> Self { Self { mirror: [false; 3], radial: [1; 3], tile: [false; 3], tile_offset: Vec3::ONE, feather: true } } }
impl Symmetry {
    pub fn any(&self) -> bool { self.mirror != [false; 3] || self.radial.iter().any(|r| *r > 1) || self.tile != [false; 3] }
    /// The transforms of all copies of a dab at `p`, the dab itself first. Tiles only where they reach the box (lo, hi).
    pub fn copies(&self, p: Vec3, r: f32, lo: Vec3, hi: Vec3) -> Vec<Mat4> {
        let mut o = vec![]; for m in 0..8u32 { if (0..3).any(|a| m >> a & 1 == 1 && !self.mirror[a]) { continue; } let s = Vec3::from_array([0, 1, 2].map(|a| if m >> a & 1 == 1 { -1.0 } else { 1.0 })); let flip = Mat4::from_scale(s);
            o.push(flip); for a in 0..3 { for i in 1..self.radial[a].max(1) { let t = 2.0 * PI * i as f32 / self.radial[a] as f32; o.push(Mat4::from_axis_angle([Vec3::X, Vec3::Y, Vec3::Z][a], t) * flip); } } }
        if self.tile != [false; 3] {
            let base = o.clone(); for t in &base { let q = t.transform_point3(p); let n = |a: usize| -> std::ops::RangeInclusive<i32> { let s = self.tile_offset[a].abs(); if !self.tile[a] || s < 1e-6 { return 0..=0; } let c = |x: f32| x.clamp(-256.0, 256.0) as i32; c(((lo[a] - r - q[a]) / s).ceil())..=c(((hi[a] + r - q[a]) / s).floor()) };
                for x in n(0) { for y in n(1) { for z in n(2) { if (x, y, z) != (0, 0, 0) { o.push(Mat4::from_translation(Vec3::new(x as f32, y as f32, z as f32) * self.tile_offset.abs()) * *t); } } } } }
        } o
    }
    /// 1, or less where copies of a dab lie closer than their two radii.
    pub fn overlap(&self, p: Vec3, r: f32) -> f32 {
        if !self.feather { return 1.0; } let mut s = 1.0; let mut add = |q: Vec3| { let d = q.distance(p); if d < 2.0 * r { s += (2.0 * r - d) / (2.0 * r); } };
        for m in 1..8u32 { if (0..3).all(|a| m >> a & 1 == 0 || self.mirror[a]) { add(p * Vec3::from_array([0, 1, 2].map(|a| if m >> a & 1 == 1 { -1.0 } else { 1.0 }))); } }
        for m in 0..8u32 { if (0..3).all(|a| m >> a & 1 == 0 || self.mirror[a]) { let q = p * Vec3::from_array([0, 1, 2].map(|a| if m >> a & 1 == 1 { -1.0 } else { 1.0 })); for a in 0..3 { for i in 1..self.radial[a].max(1) { add(Quat::from_axis_angle([Vec3::X, Vec3::Y, Vec3::Z][a], 2.0 * PI * i as f32 / self.radial[a] as f32) * q); } } } }
        1.0 / s
    }
}

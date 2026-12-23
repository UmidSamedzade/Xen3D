//! Data shared by the interpreter, the BSDFs, the renderers and (with the same names and layout) the generated WGSL.
use bytemuck::{Pod, Zeroable};
use serde::{Deserialize, Serialize};
use xen_core::{Id, Image, Mat4, Object, Vec2, Vec3, Vec4};

/// Most BSDF closures one shading point can hold; further ones are dropped.
pub const MAX_CLOSURES: usize = 16;

/// Bits of `Hit::flags`: the ray that arrived, and facts about the surface.
pub mod flag {
    pub const CAMERA: u32 = 1; pub const SHADOW: u32 = 2; pub const DIFFUSE: u32 = 4; pub const GLOSSY: u32 = 8; pub const SINGULAR: u32 = 16;
    pub const REFLECT: u32 = 32; pub const TRANSMIT: u32 = 64; pub const VOLUME_SCATTER: u32 = 128;
    /// The ray met the back of the face; `normal` and `ng` are already flipped towards the viewer.
    pub const BACKFACING: u32 = 256;
    /// A hair strand: `dpdu` runs along it, `v` is the offset across it in -1..1.
    pub const CURVE: u32 = 512;
    /// Cycles' "Bump Map Correction" (material setting, on by default). The renderer sets it on every hit from `Info::bump_correction`; the `bsdf` functions read it.
    pub const BUMP_CORRECTION: u32 = 1024;
    /// Caustics off, set by the renderer on rays after a diffuse bounce when the scene disables them.
    pub const NO_REFLECTIVE_CAUSTICS: u32 = 2048; pub const NO_REFRACTIVE_CAUSTICS: u32 = 4096;
}

/// A shading point, in world space. For the world shader: position = ray direction, normal = ng = incoming = -direction.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable, Serialize, Deserialize)]
pub struct Hit {
    pub position: Vec3, pub ray_length: f32,
    /// Unit shading normal, facing the viewer's side.
    pub normal: Vec3, pub flags: u32,
    /// Unit geometric normal, facing the viewer.
    pub ng: Vec3,
    /// Barycentric weight of the triangle's second corner; `dpdu` leads from the first corner to it. Curves: 0..1 along the segment.
    pub u: f32,
    /// Unit, from the surface towards the viewer.
    pub incoming: Vec3,
    /// Barycentric weight of the third corner.
    pub v: f32,
    pub dpdu: Vec3, pub instance: u32,
    pub dpdv: Vec3, pub prim: u32,
    /// How far the position moves for one pixel right / up. Bump mapping reads it; zero turns bump off.
    pub dpdx: Vec3, pub ray_depth: u32,
    pub dpdy: Vec3, pub diffuse_depth: u32,
    pub glossy_depth: u32, pub transparent_depth: u32, pub transmission_depth: u32,
    /// Free for the host, e.g. a random seed for AO and bevel.
    pub seed: u32,
    /// Of the ray, in frames from the scene's: where moving things are.
    pub time: f32, pub pad: [f32; 3],
}

/// Per-object data, fetched only by programs that need it.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable, Serialize, Deserialize)]
pub struct ObjectInfo { pub to_world: Mat4, pub to_object: Mat4, /// Object colour and alpha.
    pub color: Vec4, /// pass_index
    pub index: f32, /// 0..1
    pub random: f32, pub pad: Vec2 }
impl Default for ObjectInfo { fn default() -> Self { Self { to_world: Mat4::IDENTITY, to_object: Mat4::IDENTITY, color: Vec4::ONE, index: 0.0, random: 0.0, pad: Vec2::ZERO } } }

/// The render camera. `to_window` takes world space to Blender's Window coordinates (0..1 from bottom left, after dividing by w).
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable, Serialize, Deserialize)]
pub struct CameraInfo { /// World to camera, Blender's axes: looks down -Z.
    pub to_camera: Mat4, pub to_world: Mat4, pub to_window: Mat4 }
impl Default for CameraInfo { fn default() -> Self { Self { to_camera: Mat4::IDENTITY, to_world: Mat4::IDENTITY, to_window: Mat4::IDENTITY } } }

/// Closure kinds, in `Closure::kind`.
pub mod kind {
    pub const DIFFUSE: u32 = 1; pub const OREN_NAYAR: u32 = 2; pub const TRANSLUCENT: u32 = 3; pub const ROUGH_TRANSLUCENT: u32 = 4;
    pub const SHEEN: u32 = 5; pub const VELVET: u32 = 6; pub const DIFFUSE_TOON: u32 = 7;
    pub const GGX: u32 = 10; pub const GGX_REFRACTION: u32 = 11; pub const GGX_GLASS: u32 = 12;
    pub const BECKMANN: u32 = 13; pub const BECKMANN_REFRACTION: u32 = 14; pub const BECKMANN_GLASS: u32 = 15;
    pub const THIN_GLASS_TRANSMISSION: u32 = 16; pub const ASHIKHMIN_SHIRLEY: u32 = 17; pub const GLOSSY_TOON: u32 = 18;
    pub const HAIR_REFLECTION: u32 = 20; pub const HAIR_TRANSMISSION: u32 = 21; pub const HAIR_CHIANG: u32 = 22; pub const HAIR_HUANG: u32 = 23;
    /// Straight through, weight = colour. Also summed in `Closures::transparent`.
    pub const TRANSPARENT: u32 = 30;
    /// The ray goes on from `c0` along `c1` (zero: unchanged direction).
    pub const RAY_PORTAL: u32 = 31;
    /// Subsurface: `c0` radius (metres), `c1` albedo, `ior`, `alpha_x` entry roughness, `param` anisotropy. The renderer does the
    /// scattering; `bsdf::eval` and `sample` give nothing for these.
    pub const BSSRDF_BURLEY: u32 = 40; pub const BSSRDF_RANDOM_WALK: u32 = 41; pub const BSSRDF_RANDOM_WALK_SKIN: u32 = 42; pub const BSSRDF_RANDOM_WALK_LEGACY: u32 = 43;
    /// Phase functions of volumes: `param` anisotropy, `extra` alpha of Draine, `c0` what Fournier-Forand needs. See `bsdf::phase_eval`.
    pub const VOLUME_HG: u32 = 50; pub const VOLUME_RAYLEIGH: u32 = 51; pub const VOLUME_DRAINE: u32 = 52; pub const VOLUME_FOURNIER: u32 = 53;
}

/// Fresnel models of the microfacet kinds, in `Closure::fresnel`.
pub mod fresnel { pub const NONE: u32 = 0; pub const DIELECTRIC: u32 = 1; pub const CONDUCTOR: u32 = 2; pub const SCHLICK: u32 = 3; pub const F82: u32 = 4; }

/// One scattering lobe. What `c0`..`c3` and `param` hold depends on `kind`; 128 bytes, same layout in WGSL.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable, Serialize, Deserialize)]
pub struct Closure {
    /// Multiply `bsdf::eval`'s value by this. Never negative.
    pub weight: Vec3, pub kind: u32,
    pub normal: Vec3,
    /// Chance of picking this lobe, relative to the others.
    pub sample_weight: f32,
    pub tangent: Vec3, pub alpha_x: f32,
    pub c0: Vec3, pub alpha_y: f32,
    pub c1: Vec3, pub ior: f32,
    pub c2: Vec3, pub energy_scale: f32,
    pub c3: Vec3, pub param: f32,
    pub film_thickness: f32, pub film_ior: f32, pub fresnel: u32, pub extra: f32,
}

/// Bits of `Closures::flags`.
pub mod has { pub const BSDF: u32 = 1; /// Some lobe is not a mirror, so light sampling is worth doing.
    pub const EVAL: u32 = 2; pub const TRANSMISSION: u32 = 4; pub const BSSRDF: u32 = 8; pub const TRANSPARENT: u32 = 16; pub const EMISSION: u32 = 32; pub const HOLDOUT: u32 = 64; pub const PORTAL: u32 = 128; }

/// What a shader gives at a point.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct Closures {
    /// Radiance emitted towards the viewer (world shader: the background).
    pub emission: Vec3, pub count: u32,
    /// Share of light passing straight through; shadow rays need only this.
    pub transparent: Vec3, pub flags: u32,
    pub holdout: Vec3, pub pad: f32,
    /// `Hit::normal` after displacement-as-bump: hand it to the `bsdf` functions.
    pub normal: Vec3, pub pad2: f32,
    /// Only the first `count` are meaningful.
    pub list: [Closure; MAX_CLOSURES],
}
impl Default for Closures { fn default() -> Self { Self::zeroed() } }
impl Closures {
    pub fn lobes(&self) -> &[Closure] { &self.list[..(self.count as usize).min(MAX_CLOSURES)] }
    pub fn has(&self, bits: u32) -> bool { self.flags & bits != 0 }
    /// Empties it without touching the unused lobes.
    pub fn clear(&mut self) { self.emission = Vec3::ZERO; self.transparent = Vec3::ZERO; self.holdout = Vec3::ZERO; self.count = 0; self.flags = 0; self.pad = 0.0; self.pad2 = 0.0; }
}

/// Where an attribute's value comes from. The host returns (x, y, z, w) with missing parts 0 and w = 1 unless said otherwise.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AttributeRef {
    /// Texture space: the undeformed position mapped to 0..1 in the mesh's bounds. Hosts without it give object space.
    Generated,
    /// A UV map by name; empty: the one marked active for render. (u, v, 0, 1)
    Uv(String),
    /// Object-space tangent of a UV map by name (empty: render-active), and the bitangent sign in w; all zero when there is no UV map.
    UvTangent(String),
    /// A colour attribute by name; empty: the active render one. Byte colours are converted to linear.
    Color(String),
    /// Any mesh attribute, by name. Numbers fill all three of xyz with w = 1; colours and vectors are given as they are (byte colours made linear).
    /// Missing: (0, 0, 0, 1), as in Cycles, except `OBJECT_NORMAL` with w = 0. Only a missing `Color` has w = 0.
    Geometry(String),
    /// A volume grid, by name: numbers fill all of xyz, w = 1; missing: all zero.
    Grid(String),
    /// A property of the object, its data, or the instancer ("Object" and "Instancer" attribute types), as Geometry.
    Object(String),
    Instancer(String),
    ViewLayer(String),
    /// Vertex curvature 0..1 (x); 0.5 on flat ground.
    Pointiness,
    /// A number 0..1 for each loose part (x).
    RandomPerIsland,
    /// x: 0..1 along the strand, y: strand length, z: 0..1 random for the strand, w: thickness (diameter).
    Hair,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Interpolation { Linear, Closest, Cubic, Smart }
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Extension { Repeat, Extend, Clip, Mirror }

/// An image a program samples. The host filters the stored pixels exactly as `Texture::sample` does and returns premultiplied RGBA;
/// the program itself turns sRGB into linear after filtering, as Cycles does for 8-bit images.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct TextureRef { pub image: Id<Image>, pub interpolation: Interpolation, pub extension: Extension }

/// What the renderer answers while a program runs. `i` indexes `Program::attributes` or `Program::textures`.
pub trait Host {
    /// Value at the hit moved by `offset.x * dpdx + offset.y * dpdy` across the triangle's plane (zero except under bump).
    fn attribute(&self, hit: &Hit, i: u32, offset: Vec2) -> Vec4;
    /// Filtered, premultiplied texel, still in the image's own encoding; `Textures::sample` does it.
    fn texture(&self, i: u32, uv: Vec2) -> Vec4;
    fn object(&self, hit: &Hit) -> ObjectInfo;
    /// Another object's transforms, for Texture Coordinate nodes that name one; `i` indexes `Program::objects`.
    fn other_object(&self, i: u32) -> ObjectInfo { let _ = i; ObjectInfo::default() }
    fn camera(&self) -> CameraInfo { CameraInfo::default() }
    /// Unoccluded share 0..1 of the hemisphere about `normal`. `distance` 0: unlimited. `inside`: look into the object.
    fn ao(&self, hit: &Hit, normal: Vec3, distance: f32, samples: u32, inside: bool, only_local: bool) -> f32;
    /// World-space normal rounded over `radius`.
    fn bevel(&self, hit: &Hit, radius: f32, samples: u32) -> Vec3;
    /// The first surface that a ray from `from` meets before `far`: distance, whether it is the same object, normal turned to the ray. `bump`: `from` was moved a little.
    fn raycast(&self, hit: &Hit, from: Vec3, dir: Vec3, far: f32, only_local: bool, bump: bool) -> Option<(f32, bool, Vec3)> { let _ = (hit, from, dir, far, only_local, bump); None }
    /// Whether the hit is within `size` of a triangle edge: metres, or pixels when `pixels`.
    fn wireframe(&self, hit: &Hit, size: f32, pixels: bool, offset: Vec2) -> bool;
}

/// The name in `AttributeRef::Geometry` that asks for the interpolated object-space normal: not normalised, not turned to the viewer, w = 1.
/// Normal maps use it. A host that knows it not gives w = 0, and the hit's normal is used instead.
pub const OBJECT_NORMAL: &str = ".object_normal";
/// Where the point was before true displacement, and its normal there, both in object space: bump on a displaced surface starts from them.
pub const UNDISPLACED: &str = ".undisplaced";
pub const UNDISPLACED_NORMAL: &str = ".undisplaced_normal";
/// Names in `AttributeRef::Geometry` for the point of a point cloud: its place and size in world space, and a random number. Zero elsewhere.
pub const POINT: &str = ".point";
pub const POINT_RANDOM: &str = ".point_random";
/// Objects referenced by Texture Coordinate nodes.
pub type ObjectRef = Id<Object>;

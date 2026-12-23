//! UV tools: smart project, unwrap (angle based, conformal, minimum stretch), island packing, projections and statistics.
//!
//! Every operation writes the mesh's active UV map (creating "UVMap" when there is none). Islands are numbered by their
//! lowest face index; `islands` returns them in that order, and `Weights::Island` uses the same numbering.
//! Pinned UVs are the corner Bool attribute ".pn.<uv map name>", as Blender stores them.
//! Nothing here ever mirrors an island: the packer only translates, scales and rotates.
// Style lints that do not suit index-parallel numeric code; negated comparisons deliberately catch NaN.
#![allow(clippy::needless_range_loop, clippy::neg_cmp_op_on_partial_ord, clippy::type_complexity, clippy::collapsible_if)]
mod common;
mod flatten;
mod geom;
pub mod layout;
mod pack;
mod project;
mod raster;
mod rects;
mod sparse;
mod stats;
mod unwrap;

use serde::{Deserialize, Serialize};
use xen_core::{Mat4, Mesh, Vec2};

pub use common::islands;
pub use pack::{pack_islands, pack_islands_multi};
pub use project::{cube_project, cylinder_project, smart_project, sphere_project};
pub use stats::{stats, stats_with};
pub use unwrap::{average_islands_scale, mark_seams_from_islands, minimize_stretch, unwrap};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum MarginMethod {
    /// `margin` is multiplied by the size of the laid out islands (Blender "SCALED").
    #[default]
    Scaled,
    /// `margin` is added in the islands' own units before the final fit (Blender "ADD").
    Add,
    /// `margin` is a fraction of the finished sheet (Blender "FRACTION").
    Fraction,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum RotateMethod { #[default] Any, Cardinal, AxisAligned, AxisAlignedX, AxisAlignedY }
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ShapeMethod { #[default] Concave, Convex, Aabb }
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum PinMethod { Scale, Rotation, RotationScale, #[default] Locked }
/// Which square the islands are packed into. `Unit` is 0..1.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Target {
    #[default]
    Unit,
    /// The UDIM tile nearest the islands (tile 0 when they already touch 0..1).
    ClosestUdim,
    /// The bounding box the islands have now.
    OriginalAabb,
    Region { min: Vec2, max: Vec2 },
}

/// A named group of faces with its own texel density.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Chart {
    pub name: String,
    /// Index into the meshes given to the packer (0 for a single mesh).
    pub mesh: usize,
    pub faces: Vec<u32>,
    pub weight: f32,
}

/// How much time packing may spend.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Quality {
    /// Bounding boxes on a skyline (a coarse bitmap when a few curved islands would waste their boxes): milliseconds.
    Fast,
    /// Concave bitmap packing.
    #[default]
    Balanced,
    /// Balanced with a finer bitmap, more rotations and more placement orders.
    Best,
}

/// Texel density multipliers: 2.0 gives an island twice the pixels per metre (four times the area).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Weights {
    #[default]
    Uniform,
    /// By material slot of the island's first face; slots past the end weigh 1.
    Material(Vec<f32>),
    /// Mean of a face Float attribute over the island.
    FaceAttribute(String),
    /// By island number (see `islands`; with several meshes, numbering runs through them in order).
    Island(Vec<f32>),
    /// By named charts. Faces in no chart weigh 1. One island cannot take two different weights (cut a seam between them).
    Charts(Vec<Chart>),
    /// By the chart name each face has in a face Str attribute; names not listed weigh 1.
    Named { attribute: String, weights: Vec<(String, f32)> },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PackOptions {
    pub margin: f32,
    pub margin_method: MarginMethod,
    /// Minimum distance between islands in texels of `texture_size`; overrides `margin`. Islands keep half of it from the border.
    pub margin_pixels: Option<f32>,
    pub texture_size: u32,
    pub quality: Quality,
    pub rotate: bool,
    pub rotate_method: RotateMethod,
    /// false: islands keep their size; packing fails with the needed factor when they do not fit.
    pub scale: bool,
    pub shape: ShapeMethod,
    /// Islands whose UVs overlap move together, staying stacked.
    pub merge_overlap: bool,
    /// Honour pinned UVs, by `pin_method`.
    pub pin: bool,
    pub pin_method: PinMethod,
    pub target: Target,
    pub weights: Weights,
    /// First give every island the same texel density (by 3D area), then apply `weights`.
    pub average_scale: bool,
    /// Only islands of these faces move (all when None). With several meshes, use `PackMesh::faces`.
    pub faces: Option<Vec<bool>>,
}
impl Default for PackOptions {
    fn default() -> Self {
        Self { margin: 0.001, margin_method: MarginMethod::Scaled, margin_pixels: None, texture_size: 1024, quality: Quality::Balanced, rotate: true, rotate_method: RotateMethod::Any, scale: true, shape: ShapeMethod::Concave, merge_overlap: false, pin: false, pin_method: PinMethod::Locked, target: Target::Unit, weights: Weights::Uniform, average_scale: false, faces: None }
    }
}

/// One object of a shared sheet.
pub struct PackMesh<'a> {
    pub mesh: &'a mut Mesh,
    /// Object to world: used for texel density (`average_scale`, the report), not for the UVs themselves.
    pub matrix: Mat4,
    pub faces: Option<&'a [bool]>,
}
/// Result for one chart of `Weights::Charts` or `Weights::Named` (plus "" for faces in none).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ChartReport {
    pub name: String,
    pub weight: f32,
    pub islands: usize,
    pub faces: usize,
    /// Texels of `texture_size` per millimetre of surface (scene unit = 1 m).
    pub texels_per_mm: f32,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PackReport {
    pub islands: usize,
    /// Fraction of the target square covered by the islands' area.
    pub coverage: f32,
    /// Factor applied to island sizes (after weights).
    pub scale: f32,
    /// Smallest gap enforced between islands, in UV units.
    pub margin_uv: f32,
    pub charts: Vec<ChartReport>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Method { AngleBased, Conformal, MinimumStretch }

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct UnwrapOptions {
    pub margin: f32,
    pub margin_method: MarginMethod,
    /// Conformal: close holes virtually so their borders do not fold over (angle based and minimum stretch always do).
    pub fill_holes: bool,
    /// Minimum stretch iterations.
    pub iterations: u32,
    /// Width / height of the image the map is for.
    pub aspect: f32,
    /// Forbid flipped faces in angle based and conformal results (they are then relaxed from a flip-free start).
    pub no_flip: bool,
    /// Keep the bounding box the selected UVs had.
    pub use_original_bounds: bool,
    /// Pack the islands into 0..1 afterwards; false leaves them scaled to their 3D size.
    pub pack: bool,
    pub quality: Quality,
    /// Cut islands that cannot lie flat (closed, tubes, handles) along short loops, so the result has no overlaps or
    /// flips. false leaves them as the seams say (Blender's behaviour) and lists them in the report.
    pub auto_seams: bool,
    /// Minimum stretch: give vertices of `weight_group` more texels, up to 1 + `weight_factor` times the area at weight 1.
    pub use_weights: bool,
    pub weight_group: String,
    pub weight_factor: f32,
}
impl Default for UnwrapOptions {
    fn default() -> Self { Self { margin: 0.001, margin_method: MarginMethod::Scaled, fill_holes: true, iterations: 10, aspect: 1.0, no_flip: false, use_original_bounds: false, pack: true, quality: Quality::Fast, auto_seams: true, use_weights: false, weight_group: "uv_importance".into(), weight_factor: 1.0 } }
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct UnwrapReport {
    pub islands: usize,
    /// Islands that were cut automatically because they could not lie flat.
    pub auto_cut: usize,
    /// Mesh edges cut automatically (not written to "uv_seam").
    pub cut_edges: Vec<u32>,
    /// Islands (numbered as `islands` numbers them) that overlap themselves or have flipped faces.
    pub problem_islands: Vec<u32>,
    /// Faces whose UVs ended up mirrored.
    pub flipped_faces: usize,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SmartProjectOptions {
    /// Radians.
    pub angle_limit: f32,
    pub island_margin: f32,
    pub margin_method: MarginMethod,
    /// 0: every face counts the same in a group's direction; 1: by area.
    pub area_weight: f32,
    pub aspect: f32,
    pub scale_to_bounds: bool,
    pub rotate_method: RotateMethod,
    pub quality: Quality,
}
impl Default for SmartProjectOptions {
    fn default() -> Self { Self { angle_limit: 66f32.to_radians(), island_margin: 0.0, margin_method: MarginMethod::Scaled, area_weight: 0.0, aspect: 1.0, scale_to_bounds: false, rotate_method: RotateMethod::AxisAlignedY, quality: Quality::Fast } }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Pole { #[default] Pinch, Fan }
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ProjectOptions {
    /// Cube projection: size of the cube that maps to one UV unit.
    pub cube_size: f32,
    /// Cylinder projection radius.
    pub radius: f32,
    /// Cylinder and sphere: maps object space to projection space (the pole is its Z).
    pub matrix: Mat4,
    pub pole: Pole,
    /// Do not wrap faces across the seam; let them run past the edge of the square.
    pub preserve_seam: bool,
    pub clip_to_bounds: bool,
    pub scale_to_bounds: bool,
    pub aspect: f32,
    /// Cube projection: mirror the faces looking along -X, +Y and -Z as Blender does.
    pub blender_compatible: bool,
}
impl Default for ProjectOptions {
    fn default() -> Self { Self { cube_size: 1.0, radius: 1.0, matrix: Mat4::IDENTITY, pole: Pole::Pinch, preserve_seam: false, clip_to_bounds: false, scale_to_bounds: false, aspect: 1.0, blender_compatible: false } }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct StatsOptions { pub texture_size: u32, pub matrix: Mat4 }
impl Default for StatsOptions { fn default() -> Self { Self { texture_size: 1024, matrix: Mat4::IDENTITY } } }

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct UvStats {
    pub islands: usize,
    pub faces: usize,
    /// Fraction of the 0..1 square covered by at least one face (sampled at up to 2048 x 2048).
    pub coverage: f32,
    /// Sum of face UV areas; above `coverage` when faces overlap or leave the square.
    pub uv_area: f32,
    /// Fraction of covered samples covered more than once.
    pub overlap: f32,
    /// Pairs of triangles whose interiors intersect (exact test), counted up to 100000.
    pub overlapping_pairs: usize,
    /// Faces mirrored in UV space.
    pub flipped_faces: usize,
    /// Faces with real 3D area but no usable UV area: squashed to nearly nothing against the mesh's density,
    /// or stretched more than 100:1 one way against the other. Their indices are in `collapsed`.
    pub collapsed_faces: usize,
    pub collapsed: Vec<u32>,
    /// Corners outside 0..1.
    pub out_of_bounds: usize,
    /// Area-weighted mean of |ln(local UV area / 3D area / global ratio)|; 0: no area distortion.
    pub area_stretch: f32,
    /// Area-weighted mean of (s1/s2 + s2/s1) / 2 - 1 over the singular values; 0: conformal.
    pub angle_stretch: f32,
    /// Sander's L2 stretch, normalised so 1 is distortion free.
    pub l2_stretch: f32,
    /// Texels per metre at `texture_size`: area weighted mean, lowest island, highest island.
    pub texel_density: f32,
    pub texel_density_min: f32,
    pub texel_density_max: f32,
}

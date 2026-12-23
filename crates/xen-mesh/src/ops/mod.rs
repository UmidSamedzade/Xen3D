//! Operations named as in `bmesh.ops`. They rebuild the mesh in place and keep attributes, UVs, weights, materials and shape keys.
//! Indices they return refer to the mesh after the call. To follow old elements through an operation wrap it in [`crate::edit::tracked`].
use xen_core::*;

/// Chosen elements, by index.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Geom { pub verts: Vec<u32>, pub edges: Vec<u32>, pub faces: Vec<u32> }
impl Geom {
    pub fn all(m: &Mesh) -> Self { Self { verts: (0..m.verts_len() as u32).collect(), edges: (0..m.edges_len() as u32).collect(), faces: (0..m.faces_len() as u32).collect() } }
    pub fn verts(v: impl Into<Vec<u32>>) -> Self { Self { verts: v.into(), ..Default::default() } }
    pub fn edges(v: impl Into<Vec<u32>>) -> Self { Self { edges: v.into(), ..Default::default() } }
    pub fn faces(v: impl Into<Vec<u32>>) -> Self { Self { faces: v.into(), ..Default::default() } }
}
/// Edges that `dissolve_limit` must keep.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Delimit { pub normal: bool, pub material: bool, pub seam: bool, pub sharp: bool, pub uv: bool }
impl Delimit {
    /// From Blender's flag names: NORMAL MATERIAL SEAM SHARP UV.
    pub fn from_flags<'a>(f: impl IntoIterator<Item = &'a str>) -> Result<Self> {
        let mut d = Self::default();
        for s in f { match s { "NORMAL" => d.normal = true, "MATERIAL" => d.material = true, "SEAM" => d.seam = true, "SHARP" => d.sharp = true, "UV" => d.uv = true, _ => return Err(XenError::invalid(format!("delimit '{s}' is not one of NORMAL, MATERIAL, SEAM, SHARP, UV"))) } }
        Ok(d)
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeleteContext { Verts, Edges, FacesOnly, EdgesFaces, Faces, FacesKeepBoundary }
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum QuadMethod { #[default] Beauty, Fixed, Alternate, ShortEdge, LongEdge }
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NgonMethod { #[default] Beauty, EarClip }
macro_rules! names { ($t:ident, $($s:literal => $v:ident),+) => { impl std::str::FromStr for $t { type Err = XenError; fn from_str(s: &str) -> Result<Self> { match s { $($s => Ok(Self::$v),)+ _ => Err(XenError::invalid(format!("'{s}' is not one of {}", [$($s),+].join(", ")))) } } } } }
names!(DeleteContext, "VERTS" => Verts, "EDGES" => Edges, "FACES_ONLY" => FacesOnly, "EDGES_FACES" => EdgesFaces, "FACES" => Faces, "FACES_KEEP_BOUNDARY" => FacesKeepBoundary);
names!(QuadMethod, "BEAUTY" => Beauty, "FIXED" => Fixed, "ALTERNATE" => Alternate, "SHORT_EDGE" => ShortEdge, "LONG_EDGE" => LongEdge);
names!(NgonMethod, "BEAUTY" => Beauty, "EAR_CLIP" => EarClip);
names!(PokeCenter, "MEAN_WEIGHTED" => MeanWeighted, "MEAN" => Mean, "BOUNDS" => Bounds);

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct JoinOptions { pub cmp_seam: bool, pub cmp_sharp: bool, pub cmp_uvs: bool, pub cmp_vcols: bool, pub cmp_materials: bool, /// Radians: the largest angle between the two triangles.
    pub angle_face: f32, /// Radians: the largest deviation of a quad corner from 90 degrees.
    pub angle_shape: f32 }
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct InsetOptions { pub thickness: f32, pub depth: f32, pub even_offset: bool, pub interpolate: bool, pub relative_offset: bool, /// Region only: also inset at the mesh's open border.
    pub boundary: bool, /// Region only: move outward instead.
    pub outset: bool }
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BridgeOptions { /// Pair loops 0-1, 2-3 ... instead of a chain 0-1-2.
    pub pairs: bool, /// Also join the last loop to the first.
    pub cyclic: bool, pub merge: bool, pub merge_factor: f32, pub twist_offset: i32 }
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SubdivideOptions { pub cuts: u32, /// Fill fully selected quads and triangles with a grid (Blender's use_grid_fill).
    pub grid_fill: bool, /// Bends the new vertices out over arcs that leave the ends square to their normals: 1 is the full arc.
    pub smooth: f32, pub falloff: Falloff, /// Random shifts, as a part of each edge's length; `along_normal`: 1 moves along the normal only.
    pub fractal: f32, pub along_normal: f32, pub seed: i32, /// Only divide quads and triangles; the rest keep their shape and get the new vertices.
    pub only_quads: bool, /// Cut faces that have one selected edge as well.
    pub single_edge: bool, /// How a quad with two divided sides that meet is cut.
    pub corner: QuadCorner }
/// How much further out the middle goes than the ends; `Linear` adds nothing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Falloff { #[default] Smooth, Sphere, Root, Sharp, Linear, InverseSquare }
impl Falloff {
    pub fn from_name(s: &str) -> Option<Self> { Some(match s { "SMOOTH" => Self::Smooth, "SPHERE" => Self::Sphere, "ROOT" => Self::Root, "SHARP" => Self::Sharp, "LINEAR" => Self::Linear, "INVERSE_SQUARE" => Self::InverseSquare, _ => return None }) }
    pub fn at(self, x: f64) -> f64 { match self { Self::Smooth => x * x * (3.0 - 2.0 * x), Self::Sphere => (x * (2.0 - x)).max(0.0).sqrt(), Self::Root => x.max(0.0).sqrt(), Self::Sharp => x * x, Self::Linear => x, Self::InverseSquare => x * (2.0 - x) } }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum QuadCorner { #[default] Straight, Inner, Path, Fan }
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PokeCenter { #[default] MeanWeighted, Mean, Bounds }
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SpinOptions { pub cent: Vec3, pub axis: Vec3, /// Extra shift a step.
    pub dvec: Vec3, pub angle: f32, pub steps: u32, /// Weld the last step to the first (full turns).
    pub merge: bool, pub duplicate: bool, pub flip_normals: bool }
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ExtrudeOptions { pub keep_orig: bool, pub flip_normals: bool }
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LimitOptions { /// Radians.
    pub angle: f32, pub delimit: Delimit, /// Also dissolve vertices between two edges of the open border and beside unlike faces.
    pub boundaries: bool }

mod bisect;
mod bridge;
mod dissolve;
mod extrude;
mod inset;
mod orient;
mod remove;
mod solid;
mod subdiv;
mod tri;
mod weld;
pub use bisect::bisect_plane;
pub use bridge::{bridge_loops, edge_loop_fill, fill_holes, fill_holes_edges};
pub use dissolve::{dissolve_edges, dissolve_faces, dissolve_limit, dissolve_limit_ex, dissolve_verts};
pub use extrude::{extrude_discrete_faces, extrude_edge_only, extrude_face_region, extrude_vert_indiv, spin};
pub use inset::{inset_individual, inset_region};
pub use orient::{recalc_face_normals, reverse_faces};
pub use remove::{delete, duplicate, split, split_edges};
pub use solid::{convex_hull, hull, hull_triangles, mirror, symmetrize};
pub use subdiv::{connect_verts, poke, subdivide_edges};
pub use tri::{join_triangles, triangulate};
pub use weld::{root, union};
pub use weld::{collapse, dissolve_degenerate, find_doubles, remove_doubles, weld, weld_mean};

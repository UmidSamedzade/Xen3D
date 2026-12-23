//! Signed distance modelling and meshing. Distances are negative inside; meshes face outwards.
//!
//! - [`Node`] describes a solid; [`Field`] evaluates it (see the module docs of [`node`] for where distances are exact).
//! - [`sample`] and [`mesh_to_sdf`] fill a dense [`Grid`].
//! - [`to_quads`] turns a grid into a smooth, closed, manifold quad mesh (as OpenVDB's `volumeToMesh` does).
//! - [`mesh_node`] meshes a [`Node`] directly, sparsely, keeping sharp edges.
#![allow(clippy::needless_range_loop)] // loops over the three axes index several arrays at once
mod contour;
mod cluster;
mod dense;
mod feature;
mod lattice;
mod meshfield;
pub mod node;

pub use meshfield::MeshField;
pub use node::{Aabb, Axis, Field, Node};

use lattice::{Lattice, B};
use rayon::prelude::*;
use xen_core::{AttrData, DVec3, Domain, Mesh, Result, Vec3, XenError};

/// A dense field of samples at `origin + voxel * (x, y, z)`, x fastest.
#[derive(Clone, Debug, PartialEq)]
pub struct Grid { pub origin: Vec3, pub voxel: f32, pub dims: [usize; 3], pub values: Vec<f32> }

/// Largest dense grid made here (1.6 GB of samples).
const MAX_DENSE: usize = 400_000_000;

fn check_voxel(v: f32) -> Result<()> { if v > 0.0 && v.is_finite() { Ok(()) } else { Err(XenError::invalid(format!("voxel size must be positive, not {v}"))) } }

fn dense_dims(min: DVec3, max: DVec3, voxel: f64) -> Result<[usize; 3]> {
    let n = ((max - min) / voxel).ceil();
    let total = (n.x + 1.0) * (n.y + 1.0) * (n.z + 1.0);
    if total.is_nan() || total > MAX_DENSE as f64 { return Err(XenError::invalid(format!("a dense grid of {total:.3e} samples is too large; use a larger voxel, or mesh_node, which is sparse"))); }
    Ok([n.x as usize + 1, n.y as usize + 1, n.z as usize + 1])
}

impl Grid {
    pub fn new(origin: Vec3, voxel: f32, dims: [usize; 3], values: Vec<f32>) -> Result<Self> {
        let g = Grid { origin, voxel, dims, values }; g.check()?; Ok(g)
    }
    /// A grid from a function of the sample position.
    pub fn from_fn(origin: Vec3, voxel: f32, dims: [usize; 3], f: impl Fn(Vec3) -> f32 + Sync) -> Self {
        let mut values = vec![0.0; dims[0] * dims[1] * dims[2]];
        values.par_chunks_mut((dims[0] * dims[1]).max(1)).enumerate().for_each(|(z, s)| for (i, v) in s.iter_mut().enumerate() {
            *v = f(origin + Vec3::new((i % dims[0]) as f32, (i / dims[0]) as f32, z as f32) * voxel);
        });
        Grid { origin, voxel, dims, values }
    }
    pub fn at(&self, x: usize, y: usize, z: usize) -> f32 { self.values[(z * self.dims[1] + y) * self.dims[0] + x] }
    pub fn position(&self, x: usize, y: usize, z: usize) -> Vec3 { self.origin + Vec3::new(x as f32, y as f32, z as f32) * self.voxel }
    fn check(&self) -> Result<()> {
        check_voxel(self.voxel)?;
        let n = self.dims.iter().try_fold(1usize, |a, &d| a.checked_mul(d));
        if n != Some(self.values.len()) { return Err(XenError::invalid(format!("grid dims {:?} need {n:?} values, got {}", self.dims, self.values.len()))); }
        if !self.origin.is_finite() { return Err(XenError::invalid("grid origin is not finite")); }
        if let Some(i) = self.values.par_iter().position_any(|v| !v.is_finite()) { return Err(XenError::invalid(format!("grid value {i} is not finite; clip the field to a band first"))); }
        Ok(())
    }
}

/// Samples a node over `bounds` in parallel. Within 3 voxels of the surface the values are the field's own; further away a block
/// may hold a lower bound of the magnitude (never less than 3 voxels) with the right sign.
pub fn sample(node: &Node, bounds: (Vec3, Vec3), voxel: f32) -> Result<Grid> {
    check_voxel(voxel)?;
    let (min, max) = (bounds.0.as_dvec3(), bounds.1.as_dvec3());
    if !(min.is_finite() && max.is_finite() && min.cmplt(max).all()) { return Err(XenError::invalid("sample bounds must be finite with min below max")); }
    let field = Field::new(node)?;
    let dims = dense_dims(min, max, voxel as f64)?;
    let l = Lattice::sample(&field, min, voxel as f64, dims, false);
    let mut values = vec![0.0; dims[0] * dims[1] * dims[2]];
    values.par_chunks_mut(dims[0]).enumerate().for_each(|(i, row)| l.row(0, i % dims[1], i / dims[1], row));
    Ok(Grid { origin: bounds.0, voxel, dims, values })
}

/// Signed distance of a mesh on a grid that covers it, exact within `band` (world units) and clamped to it beyond. The sign is the
/// generalised winding number's, so small holes are tolerated.
pub fn mesh_to_sdf(m: &Mesh, voxel: f32, band: f32) -> Result<Grid> { mesh_to_sdf_at(m, voxel, band, false) }
/// [`mesh_to_sdf`]; `whole` puts the samples at whole multiples of the voxel size, as OpenVDB does.
pub fn mesh_to_sdf_at(m: &Mesh, voxel: f32, band: f32, whole: bool) -> Result<Grid> {
    check_voxel(voxel)?;
    if !(band >= voxel && band.is_finite()) { return Err(XenError::invalid(format!("band must be at least one voxel ({voxel}), got {band}"))); }
    let field = MeshField::new(m)?;
    let (v, band64) = (voxel as f64, band as f64);
    let b = field.bounds().grow(band64 + 2.0 * v);
    let origin = if whole { ((b.min / v).floor() * v).as_vec3() } else { b.min.as_vec3() };
    let dims = dense_dims(origin.as_dvec3(), b.max, v)?;
    let watertight = field.watertight();
    let at = |p: [usize; 3]| origin.as_dvec3() + DVec3::new(p[0] as f64, p[1] as f64, p[2] as f64) * v;
    let nb = dims.map(|d| d.div_ceil(B));
    let blocks: Vec<Vec<f32>> = (0..nb[0] * nb[1] * nb[2]).into_par_iter().map(|i| {
        let lo = [i % nb[0] * B, i / nb[0] % nb[1] * B, i / (nb[0] * nb[1]) * B];
        let len: [usize; 3] = std::array::from_fn(|a| (dims[a] - lo[a]).min(B));
        let half = DVec3::new((len[0] - 1) as f64, (len[1] - 1) as f64, (len[2] - 1) as f64) * (v * 0.5);
        let centre = at(lo) + half;
        let reach = half.length() + band64;
        if field.distance_within(centre, reach * 1.0001) >= reach {
            let inside = field.inside(centre);
            // Near a hole the sign can change away from the surface: check the corners before filling.
            if watertight || (0..8).all(|c| field.inside(centre + half * DVec3::new(if c & 1 == 0 { -1.0 } else { 1.0 }, if c & 2 == 0 { -1.0 } else { 1.0 }, if c & 4 == 0 { -1.0 } else { 1.0 })) == inside) {
                return vec![if inside { -band } else { band }; len[0] * len[1] * len[2]];
            }
        }
        let mut out = Vec::with_capacity(len[0] * len[1] * len[2]);
        for z in 0..len[2] { for y in 0..len[1] {
            let mut last: Option<(f64, bool)> = None;
            for x in 0..len[0] {
                let p = at([lo[0] + x, lo[1] + y, lo[2] + z]);
                let d = field.distance_within(p, band64);
                // On a closed mesh the sign cannot change over a step shorter than the previous distance.
                let inside = match last { Some((pd, s)) if watertight && pd > v * 1.0001 => s, _ => field.inside(p) };
                last = Some((d, inside));
                out.push(if inside { -d as f32 } else { d as f32 });
            }
        } }
        out
    }).collect();
    let mut values = vec![0.0; dims[0] * dims[1] * dims[2]];
    values.par_chunks_mut(dims[0]).enumerate().for_each(|(row, out)| {
        let (y, z) = (row % dims[1], row / dims[1]);
        for (bx, chunk) in out.chunks_mut(B).enumerate() {
            let block = &blocks[((z / B) * nb[1] + y / B) * nb[0] + bx];
            let at = ((z % B) * (dims[1] - (y / B) * B).min(B) + y % B) * chunk.len();
            chunk.copy_from_slice(&block[at..at + chunk.len()]);
        }
    });
    Ok(Grid { origin, voxel, dims, values })
}

/// The `iso` surface of a grid as a closed manifold quad mesh facing increasing values; samples beyond the grid count as outside.
/// `adaptivity` 0 keeps one vertex a surface cell; up to 1 merges flat regions into triangles, moving the surface by about
/// `adaptivity` voxels at most.
pub fn to_quads(grid: &Grid, iso: f32, adaptivity: f32) -> Result<Mesh> {
    // Values are checked for finiteness by the meshing pass itself.
    check_voxel(grid.voxel)?;
    if grid.dims.iter().try_fold(1usize, |a, &d| a.checked_mul(d)) != Some(grid.values.len()) || !grid.origin.is_finite() { grid.check()?; }
    if !iso.is_finite() { return Err(XenError::invalid("iso value is not finite")); }
    if !(0.0..=1.0).contains(&adaptivity) { return Err(XenError::invalid(format!("adaptivity must be between 0 and 1, got {adaptivity}"))); }
    if grid.values.is_empty() { return Ok(Mesh { face_offsets: vec![0], ..Default::default() }); }
    let m = dense::mesh(&grid.values, grid.dims, grid.origin.as_dvec3(), grid.voxel as f64, iso)?;
    Ok(if adaptivity > 0.0 { cluster::cluster(&m, grid.origin.as_dvec3(), grid.voxel as f64, adaptivity as f64 * grid.voxel as f64) } else { m })
}

/// Dihedral angle beyond which `mesh_node` marks an edge sharp.
const SHARP_ANGLE: f32 = 35.0;

/// Meshes a node sparsely at `voxel`. With `sharp`, vertices follow creases and corners (dual contouring of exact crossings and
/// normals), flat quads stay quads, the rest become triangle fans about the surface, and creases are marked "sharp_edge".
/// Without it the result is that of [`to_quads`] on the sampled field. Details thinner than a voxel can be lost, and where sheets
/// thinner than a voxel meet at a sharp angle a few triangles may still cross.
pub fn mesh_node(node: &Node, voxel: f32, sharp: bool) -> Result<Mesh> {
    check_voxel(voxel)?;
    let field = Field::new(node)?;
    let b = field.bounds().ok_or_else(|| XenError::invalid("the node is unbounded; intersect it with a bounded solid"))?;
    let empty = || XenError::invalid(format!("the node has no surface at voxel size {voxel}; it is empty or thinner than a voxel"));
    if !b.min.cmplt(b.max).all() { return Err(empty()); }
    let v = voxel as f64;
    // Lattice planes are set off from round coordinates, where flat faces tend to lie.
    let origin = ((b.min / v).floor() - 3.0 + DVec3::new(0.0131, 0.0173, 0.0197)) * v;
    let n = ((b.max - origin) / v).ceil() + 4.0;
    if n.is_nan() || n.max_element() > 8192.0 || n.x * n.y * n.z / 512.0 > 3e7 { return Err(XenError::invalid(format!("{} x {} x {} voxels is too large; use a larger voxel", n.x, n.y, n.z))); }
    let l = Lattice::sample(&field, origin, v, [n.x as usize, n.y as usize, n.z as usize], true);
    let mut m = contour::contour(&l, sharp.then_some(&field));
    if m.faces_len() == 0 { return Err(empty()); }
    if sharp {
        let normals = m.face_normals(); let faces = m.corner_faces(); let cos = SHARP_ANGLE.to_radians().cos();
        let flags: Vec<bool> = m.edge_corners().par_iter().map(|&(c, n)| n == 2 && normals[faces[c[0] as usize] as usize].dot(normals[faces[c[1] as usize] as usize]) < cos).collect();
        if flags.iter().any(|&s| s) { m.set_attr("sharp_edge", Domain::Edge, AttrData::Bool(flags))?; }
    }
    Ok(m)
}

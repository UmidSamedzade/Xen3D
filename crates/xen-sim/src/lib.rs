//! Simulation: rigid bodies, cloth, soft bodies, particles, smoke and liquid, with caches.
//! The solvers know nothing of documents: xen-eval's `sim` module feeds them. All give the same result whatever the number of threads.
#![allow(clippy::possible_missing_else, clippy::suspicious_else_formatting, clippy::needless_range_loop, clippy::too_many_arguments, clippy::type_complexity)]
pub mod rigid;
pub mod contact;
pub mod fabric;
pub mod tree;
pub mod cloth;
pub mod soft;
pub mod cache;
pub mod noise;
pub mod force;
pub mod near;
pub mod particles;
pub mod boids;
pub mod fluidish;
pub mod hair;
pub mod grid;
pub mod voxel;
pub mod gas;
pub mod liquid;
/// The surface at nought of a field with values at whole places, facing outwards (from below nought to above).
pub fn skin(n: [usize; 3], a: Vec<f32>, voxel: f32) -> xen_core::Result<xen_core::Mesh> { xen_sdf::to_quads(&xen_sdf::Grid { origin: xen_core::glam::Vec3::ZERO, voxel, dims: n, values: a }, 0.0, 0.0) }

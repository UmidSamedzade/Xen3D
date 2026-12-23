//! Animation, drivers, armatures, constraints, skinning and shape keys, with Blender's conventions.
// Lines hold several short statements here; loops over axes and corners index several arrays at once.
#![allow(clippy::possible_missing_else, clippy::suspicious_else_formatting, clippy::needless_range_loop, clippy::collapsible_if, clippy::type_complexity, clippy::wrong_self_convention)]
pub mod bone;
mod constraint;
pub mod bbone;
pub mod expr;
pub mod fcurve;
pub mod decimate;
pub mod fmod;
pub mod graph;
pub mod heat;
pub mod sparse;
mod ik;
pub mod islands;
pub mod math;
pub mod nla;
pub mod path;
pub mod shape;
pub mod skin;
pub mod spline;
mod splineik;
mod constraint_more;

pub use bone::{align_roll, bend_axis, bone_rest_matrix, chain_bend, roll_from_matrix, roll_to_bend, Axis, Bend};
pub use constraint_more::PointValue;
pub use fcurve::{eval_fcurve, recalc_handles};
pub use graph::{basis_from_pose, eval_driver, pose_from_basis, resolve_pending, solve_pole_angle, solve_pose, solve_pose_at, Evaluator, Geometry, PoleAngle, Pose, Report, SurfaceHit};
pub use heat::{automatic_weights, AutoWeights};
pub use shape::{mix_shape_keys, mix_shape_keys_with};
pub use skin::{falloff as envelope_falloff, retarget_custom_normals, skin, skin_with, SkinOptions};

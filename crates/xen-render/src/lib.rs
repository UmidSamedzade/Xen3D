//! The reference CPU path tracer, denoiser and texture baker.
// Lines are dense by house style, loops over axes index several arrays, and the fitted constants keep their published digits.
#![allow(clippy::possible_missing_else, clippy::suspicious_else_formatting, clippy::needless_range_loop, clippy::too_many_arguments, clippy::excessive_precision)]
pub mod bake;
pub mod bvh;
pub mod camera;
pub mod denoise;
pub mod displace;
pub mod film;
pub mod geom;
pub mod light;
pub mod math;
pub mod motion;
pub mod oidn;
pub mod options;
pub mod passes;
pub mod path;
pub mod rng;
pub mod round;
pub mod scene;
pub mod subsurface;
pub mod tree;
pub mod volume;
pub use denoise::denoise;
pub use film::{Frame, Guides, Stats, render, to_display};
pub use options::{Filter, Pass, RenderOptions};

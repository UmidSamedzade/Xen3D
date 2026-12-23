//! GPU side of Xen3D on wgpu: raster preview, hardware ray-query path tracer, denoiser and baker. See docs/CONTRACTS.md.
//!
//! Everything is headless. One device is opened on first use and shared; GPU jobs of a process run one at a time.
//! Pictures are rows bottom to top, like `xen_render::Frame` and `Image::pixels`.
pub mod camera;
mod ctx;
pub mod preview;
mod text;
mod textures;
mod denoise;
mod path;
pub use denoise::denoise;
pub use path::{bake, prepare, ready, render};

pub use ctx::{GpuInfo, available, traces};
#[cfg(test)]
extern crate self as xen_gpu;
#[cfg(test)]
#[path = "../tests/common/mod.rs"]
mod common;

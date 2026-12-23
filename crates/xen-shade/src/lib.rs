//! Shader nodes compiled to one typed program that runs on the CPU (`eval`) and as WGSL (`wgsl`) with the same meaning, with the
//! BSDFs (`bsdf`) and colour management (`color`) for both. Formulas follow Cycles (Apache-2.0).
//!
//! Everything both sides compute is written once, in `wgsl/*.wgsl`; `src/generated.rs` is its Rust translation (see `tests/translate.rs`).
// Numbers copied from papers and Cycles keep their digits; fixed chunk sizes read better in place.
#![allow(clippy::excessive_precision, clippy::chunks_exact_to_as_chunks)]
pub mod types;
pub use types::*;
pub mod bsdf;
pub mod color;
pub mod compile;
pub mod program;
pub mod texture;
pub mod wgsl;
#[doc(hidden)]
pub mod generated;
#[doc(hidden)]
pub mod ir;
mod ies;
mod perlin;
pub mod ramp;
#[cfg(target_arch = "x86_64")]
mod simd;
#[doc(hidden)]
pub mod rt;
mod sky;
mod tables;
pub use compile::{compile_light, compile_surface, compile_aov, compile_displacement, compile_volume, compile_world, compile_world_volume};
pub use program::{eval, eval_batch, Info, Program};
pub use texture::{textures, Texture};
pub use wgsl::{bsdf_wgsl, library_wgsl, shader, wgsl, wgsl_bases, wgsl_data, Bases, Entry, Shader};

/// WGSL source of the structs above; put it before the output of `wgsl`.
pub const WGSL_TYPES: &str = include_str!("../wgsl/types.wgsl");
/// Library functions with a hand-written Rust version in perlin.rs, checked by the noise fixtures.
#[doc(hidden)]
pub const OVERRIDES: &[&str] = &["perlin2", "perlin3", "perlin4"];

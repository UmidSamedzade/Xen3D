//! Reads real .blend files into a Document. Proven on files written by Blender 5.2 only. **Blender 3.x and 4.x files are unproven**: the code reads their
//! older layouts, but it has only seen a hand-written 3.06-style file, never a real one. Files older than 3.0 are refused.
//!
//! The files describe their own structs; which field is which public property was
//! measured from outside with tools/probe.py. See docs/CONTRACTS.md.
#![allow(clippy::possible_missing_else, clippy::too_many_arguments, clippy::type_complexity)] // several short statements share a line here
mod anim;
mod arena;
mod blocks;
mod curve;
pub mod file;
mod load;
pub mod map;
mod mesh;
mod nodes;
mod normals;
mod old;
mod save;
mod save_anim;
mod save_nodes;
mod size;
pub use load::{document, load, load_bytes};
pub use save::{SaveOptions, save, save_bytes};

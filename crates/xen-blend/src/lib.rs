//! Reads real .blend files (Blender 3.0 to 5.2) into a Document. The files describe their own structs; which field is which public property was
//! measured from outside with tools/probe.py. See docs/CONTRACTS.md.
mod anim;
mod curve;
pub mod file;
mod load;
pub mod map;
mod mesh;
mod nodes;
pub mod normals;
mod size;
pub use load::{document, load, load_bytes};

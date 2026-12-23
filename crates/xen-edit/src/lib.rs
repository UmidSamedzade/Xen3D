//! Editing operators beyond `xen_mesh::ops`: selections, and the tools that change a mesh piece by piece through [`live::Live`].
#![allow(clippy::possible_missing_else, clippy::suspicious_else_formatting)] // several statements share a line, which these lints take for a slip
#![allow(clippy::needless_range_loop)] // faces, corners and flags are parallel arrays read by one index
pub mod live;
pub mod loft;
pub mod reach;
pub mod select;
pub mod topo;
pub mod shape;
pub mod region;
pub mod misc;
pub mod fill;
pub mod ring;

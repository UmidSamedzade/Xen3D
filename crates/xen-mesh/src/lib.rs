//! Mesh kernel: primitives, bmesh-style operations, builders, normals, spatial queries, lint, tangents and curves. See docs/CONTRACTS.md.
// Several statements share a line in this crate, which these lints take for a slip.
#![allow(clippy::possible_missing_else, clippy::suspicious_else_formatting)]
// Faces, corners and flags are parallel arrays read by one index.
#![allow(clippy::needless_range_loop)]
pub mod build;
pub mod check;
pub mod curve;
pub mod edit;
pub mod metaball;
pub mod normals;
pub mod ops;
pub mod poly;
pub mod prim;
pub mod surface;
pub mod query;
pub mod tangent;

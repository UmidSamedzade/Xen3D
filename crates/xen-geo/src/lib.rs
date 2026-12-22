//! Geometry nodes: a node tree run on demand over meshes, curves, points, instances and volumes.
#![allow(clippy::needless_range_loop, clippy::type_complexity, clippy::too_many_arguments)]
#[macro_use]
pub mod value;
pub mod build;
pub mod curves;
pub mod field;
pub mod geo;
pub mod grid;
pub mod join;
pub mod nodes;
pub mod run;

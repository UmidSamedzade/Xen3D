//! Exchange formats beyond xen-io's: USD, Alembic, OpenVDB, SVG, 3MF, DXF and CSV. All readers and writers are native; imports and exports do what
//! Blender 5.2.1's do.
#![allow(clippy::possible_missing_else, clippy::type_complexity, clippy::too_many_arguments)] // several short statements share a line here
pub mod lz4;
pub mod usd;
pub mod zip;

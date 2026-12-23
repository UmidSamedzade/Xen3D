//! Xen3D's data model. Semantics follow Blender: Z up, metres, right-handed, corner-domain UVs, named attributes and sockets.
#![allow(clippy::possible_missing_else)] // several short statements share a line here
pub mod block;
pub mod doc;
pub mod error;
pub mod eval;
pub mod geonodes;
pub mod mesh;
pub mod nodes;
pub mod pool;
pub mod schema;
pub mod shading;
pub mod sim;
pub mod shared;
pub mod tessellate;
pub mod topology;
pub mod value;

pub use block::*;
pub use doc::*;
pub use error::{Result, XenError};
pub use eval::*;
pub use glam;
pub use glam::{DMat4, DVec2, DVec3, EulerRot, Mat3, Mat4, Quat, Vec2, Vec3, Vec4};
pub use indexmap::IndexMap;
pub use mesh::*;
pub use nodes::*;
pub use pool::{Id, Pool};
pub use shared::Shared;
pub use smallvec::{SmallVec, smallvec};
pub use value::{ColorRamp, ColorStop, CurveMap, CurvePoint, DataRef, PropBag, PropValue};

//! FBX in and out. Import behaves as Blender 5.2.1's `import_scene.fbx` does (measured against it);
//! export writes binary FBX 7.4.
mod export;
mod import;
pub mod math;

pub use export::{FbxExport, export};
pub use import::{FbxImport, import};

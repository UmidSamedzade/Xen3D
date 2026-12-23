//! Exchange formats beyond xen-io's: USD, Alembic, OpenVDB, SVG, 3MF, DXF and CSV. All readers and writers are native; imports and exports do what
//! Blender 5.2.1's do.
#![allow(clippy::possible_missing_else, clippy::type_complexity, clippy::too_many_arguments)] // several short statements share a line here
pub mod abc;
mod bake;
pub mod dxf;
pub mod look;
pub mod lz4;
pub mod svg;
pub mod threemf;
pub mod usd;
pub mod vdb;
pub mod walk;
mod xml;
pub mod zip;

use std::{path::Path, sync::atomic::{AtomicU32, Ordering}};
use xen_core::{Result, XenError};

/// Writes beside the file and renames over it, so that it is never half written.
pub(crate) fn save(path: &Path, d: &[u8]) -> Result<()> {
    static N: AtomicU32 = AtomicU32::new(0); let name = path.file_name().ok_or_else(|| XenError::file(path, "not a file name"))?.to_string_lossy(); let tmp = path.with_file_name(format!(".{name}.{}.{}.tmp", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
    std::fs::write(&tmp, d).and_then(|()| std::fs::rename(&tmp, path)).map_err(|e| { let _ = std::fs::remove_file(&tmp); XenError::file(path, e) })
}

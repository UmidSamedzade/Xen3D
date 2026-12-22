//! Helpers shared by the formats.
use std::{fs, path::Path, str::FromStr};
use xen_core::{glam::Mat3, Result, Vec3, XenError};

/// A signed axis, named as Blender's operators name them ("X", "NEGATIVE_Z" ...).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis { X, Y, Z, NegX, NegY, NegZ }

impl Axis {
    pub fn vector(self) -> Vec3 { match self { Self::X => Vec3::X, Self::Y => Vec3::Y, Self::Z => Vec3::Z, Self::NegX => Vec3::NEG_X, Self::NegY => Vec3::NEG_Y, Self::NegZ => Vec3::NEG_Z } }
}
impl FromStr for Axis {
    type Err = XenError;
    fn from_str(s: &str) -> Result<Self> {
        Ok(match s { "X" => Self::X, "Y" => Self::Y, "Z" => Self::Z, "NEGATIVE_X" | "-X" => Self::NegX, "NEGATIVE_Y" | "-Y" => Self::NegY, "NEGATIVE_Z" | "-Z" => Self::NegZ, _ => return Err(XenError::invalid(format!("'{s}' is not an axis: use X, Y, Z, NEGATIVE_X, NEGATIVE_Y or NEGATIVE_Z"))) })
    }
}

/// Takes file coordinates (with this forward and up) to Blender's (forward +Y, up +Z). The transpose goes back.
pub(crate) fn axis_matrix(forward: Axis, up: Axis) -> Result<Mat3> {
    let (f, u) = (forward.vector(), up.vector());
    if f.dot(u).abs() > 0.5 { return Err(XenError::invalid("forward_axis and up_axis must not be along the same line")); }
    Ok(Mat3::from_cols(f.cross(u), f, u).transpose())
}

pub(crate) fn read(path: &Path) -> Result<Vec<u8>> { fs::read(path).map_err(|e| XenError::file(path, e)) }

/// Writes through a temporary file in the same folder and renames it over the target.
pub(crate) fn write_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    use std::sync::atomic::{AtomicU32, Ordering};
    static N: AtomicU32 = AtomicU32::new(0);
    let name = path.file_name().ok_or_else(|| XenError::file(path, "not a file name"))?.to_string_lossy();
    let tmp = path.with_file_name(format!(".{name}.{}.{}.tmp", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
    let done = fs::File::create(&tmp).and_then(|mut f| { use std::io::Write; f.write_all(bytes)?; f.sync_all() }).and_then(|()| fs::rename(&tmp, path));
    done.map_err(|e| { let _ = fs::remove_file(&tmp); XenError::file(path, e) })
}

pub(crate) fn stem(path: &Path) -> String { path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "Object".into()) }

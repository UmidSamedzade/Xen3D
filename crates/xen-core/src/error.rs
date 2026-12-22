use thiserror::Error;

pub type Result<T, E = XenError> = std::result::Result<T, E>;

/// Every message says what was wrong and, where there is one, the fix: agents act on this text.
#[derive(Debug, Error)]
pub enum XenError {
    #[error("{0}")]
    Invalid(String),
    #[error("not found: {0}")]
    NotFound(String),
    /// A known feature that Xen3D does not implement. Never fall back silently.
    #[error("not supported by Xen3D: {0}")]
    Unsupported(String),
    #[error("{path}: {msg}")]
    File { path: String, msg: String },
    #[error(transparent)]
    Io(#[from] std::io::Error),
}

impl XenError {
    pub fn invalid(m: impl Into<String>) -> Self { Self::Invalid(m.into()) }
    pub fn unsupported(m: impl Into<String>) -> Self { Self::Unsupported(m.into()) }
    pub fn not_found(m: impl Into<String>) -> Self { Self::NotFound(m.into()) }
    pub fn file(path: impl AsRef<std::path::Path>, msg: impl ToString) -> Self { Self::File { path: path.as_ref().display().to_string(), msg: msg.to_string() } }
}

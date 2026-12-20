//! Permission authorizer seam for the FFI runtime.
//!
//! Engines install an implementation backed by their permission
//! gate whenever the runtime is not on the sealed unrestricted fast
//! path. [`crate::runtime::FfiRuntime`] consults it at every effect
//! boundary *after* the embedder `allow` switch
//! ([`crate::runtime::FfiRuntime::check_access`]), so a permission
//! grant can never re-enable FFI that the embedder disabled.

use std::path::PathBuf;

/// Identity of the image an FFI effect targets.
///
/// Path-based libraries carry the exact canonical [`PathBuf`] captured
/// once at `open` (never re-resolved by later `symbol`/`call` checks),
/// while bare sonames (no path separator, e.g. `"libc.so.6"`) carry
/// the soname itself: `dlopen` resolves those through the loader
/// search path, so authorizing a cwd-joined spelling of a soname
/// would check one file and load a different one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FfiImageKind {
    /// A library at a concrete canonical path, captured at `open`.
    Path(PathBuf),
    /// A bare soname with no path separator, resolved by the OS
    /// loader's search path at `dlopen`.
    Soname(String),
    /// The current process image.
    SelfImage,
    /// An unscoped raw pointer/memory/callback capability.
    Raw,
}

impl FfiImageKind {
    /// The path spelling for policy matching: the canonical path for
    /// path-based libraries, the bare soname for soname libraries,
    /// and `None` for the self/raw images.
    #[must_use]
    pub fn path_str(&self) -> Option<String> {
        match self {
            FfiImageKind::Path(path) => Some(path.to_string_lossy().into_owned()),
            FfiImageKind::Soname(soname) => Some(soname.clone()),
            FfiImageKind::SelfImage | FfiImageKind::Raw => None,
        }
    }
}

/// One FFI effect awaiting authorization.
#[derive(Clone, Debug)]
pub struct FfiPermissionRequest {
    /// Canonical verb: `"open"`, `"symbol"`, `"call"`, `"callback"`,
    /// or `"memory"`.
    pub verb: &'static str,
    /// Image identity (with symbol provenance tracked by the runtime).
    pub image: FfiImageKind,
    /// Library path as supplied to `open`, when applicable. For
    /// path-based libraries this is the canonical path captured at
    /// `open`; for bare sonames it is the soname itself.
    pub path: Option<String>,
    /// Symbol name, when applicable.
    pub symbol: Option<String>,
}

/// Synchronous permission hook for FFI effects.
///
/// Implementations return the canonical denied `domain:verb` name
/// (for example `"ffi:open"`); target values are never echoed into
/// errors by this crate.
pub trait FfiPermissionAuthorizer: Send + Sync {
    /// Authorizes one FFI effect.
    ///
    /// # Errors
    ///
    /// Returns the denied `domain:verb` name when the effect must
    /// not proceed.
    fn authorize(&self, request: &FfiPermissionRequest) -> Result<(), String>;
}

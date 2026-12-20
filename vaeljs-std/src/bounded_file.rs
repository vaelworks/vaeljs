//! Open-once bounded regular-file helper shared by `--env-file` and TLS
//! root loading.
//!
//! The file is opened exactly once and every check that matters (symlink /
//! reparse point when rejected, regular-file type) runs on the opened
//! handle's metadata, eliminating the TOCTOU window between a path-based
//! `symlink_metadata` check and a later `File::open`. On Unix the open uses
//! `O_NONBLOCK` always (so a FIFO/device can never block the open) plus
//! `O_NOFOLLOW` when symlinks are rejected; on Windows a rejected-symlink
//! open uses `FILE_FLAG_OPEN_REPARSE_POINT` and the resulting handle's
//! `FILE_ATTRIBUTE_REPARSE_POINT` attribute is checked. `libc` is referenced
//! only under `cfg(unix)`, so `wasm32` builds stay clean.

use std::fs::{File, OpenOptions};
use std::path::Path;

/// Why opening a bounded regular file failed.
pub(crate) enum BoundedOpenError {
    /// The path does not exist.
    NotFound(std::io::Error),
    /// The path is a symbolic link / reparse point and symlinks are rejected.
    Symlink,
    /// The opened handle is not a regular file (directory, FIFO, device, …).
    NotFile,
    /// Any other I/O failure.
    Io(std::io::Error),
}

fn is_reparse_point(metadata: &std::fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt as _;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;
        if (metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT) != 0 {
            return true;
        }
    }
    #[allow(unused_variables)]
    let _ = metadata;
    false
}

/// Opens `path` read-only exactly once and verifies, on the opened handle,
/// that it is a regular file (and, when `reject_symlinks` is set, not a
/// symlink / reparse point). Returns the handle plus its metadata; callers
/// must check the metadata length and then read with `take(max + 1)`.
pub(crate) fn open_regular_file(
    path: &Path,
    reject_symlinks: bool,
) -> Result<(File, std::fs::Metadata), BoundedOpenError> {
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        let mut flags = libc::O_NONBLOCK;
        if reject_symlinks {
            flags |= libc::O_NOFOLLOW;
        }
        options.custom_flags(flags);
    }
    #[cfg(windows)]
    if reject_symlinks {
        use std::os::windows::fs::OpenOptionsExt as _;
        const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
        options.custom_flags(FILE_FLAG_OPEN_REPARSE_POINT);
    }
    let file = match options.open(path) {
        Ok(file) => file,
        Err(error) => {
            if error.kind() == std::io::ErrorKind::NotFound {
                return Err(BoundedOpenError::NotFound(error));
            }
            #[cfg(unix)]
            if reject_symlinks && error.raw_os_error() == Some(libc::ELOOP) {
                return Err(BoundedOpenError::Symlink);
            }
            #[cfg(unix)]
            if error.raw_os_error() == Some(libc::ELOOP) {
                // A symlink loop while following: not a usable regular file.
                return Err(BoundedOpenError::NotFile);
            }
            return Err(BoundedOpenError::Io(error));
        }
    };
    let metadata = file.metadata().map_err(BoundedOpenError::Io)?;
    if reject_symlinks && (metadata.file_type().is_symlink() || is_reparse_point(&metadata)) {
        return Err(BoundedOpenError::Symlink);
    }
    if !metadata.is_file() {
        return Err(BoundedOpenError::NotFile);
    }
    Ok((file, metadata))
}

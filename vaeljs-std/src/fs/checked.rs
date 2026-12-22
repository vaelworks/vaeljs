//! Handle-relative no-follow file opening for permission-checked mode.
//!
//! [`open_checked_nofollow`] anchors every open at the filesystem root and
//! walks each ancestor component with a kernel-enforced no-follow
//! directory open (`openat(2)` with `O_NOFOLLOW` on Unix), holding the
//! parent directory descriptor across the walk before opening the leaf
//! with `O_NOFOLLOW` as well. A symlink swapped in at any component —
//! ancestor or leaf — therefore fails the open itself instead of racing
//! a prior path-based check (no check-then-open TOCTOU window). The
//! implementation is entirely safe Rust: it uses only `rustix` safe
//! wrappers on Unix. On Windows every checked operation opens via
//! `CreateFileW` with `FILE_FLAG_OPEN_REPARSE_POINT |
//! FILE_FLAG_BACKUP_SEMANTICS` (share modes deny delete/rename while a
//! handle is held), rejects any handle whose
//! `BY_HANDLE_FILE_INFORMATION` attributes carry
//! `FILE_ATTRIBUTE_REPARSE_POINT`, and verifies the handle's
//! `GetFinalPathNameByHandleW` DOS-volume final path against the
//! canonical expected path — at the leaf and at every ancestor (Phase
//! 6, spec §5.1). The unrestricted (unchecked) Windows fast path is
//! unaffected.
//!
//! [`stat_checked_nofollow`] exposes the same anchored-walk discipline
//! for metadata reads via `statat` relative to the pinned parent
//! directory descriptor.
//!
//! [`strip_windows_verbatim_prefix`] normalizes the `\\?\` verbatim
//! prefix that Windows `canonicalize` produces so downstream lexical
//! path resolution sees ordinary absolute paths.

use std::ffi::OsString;
use std::fs::File;
use std::io;
use std::path::{Component, Path, PathBuf};

use super::error::{FsError, map_io_error};
use super::metadata::FsFileInfo;
use super::ops::validate_path;
use super::types::{DirEntry, FileInfo, RecursiveDirEntry, RemoveOptions};

/// Filesystem verb passed to a checked-traversal authorize callback.
///
/// `vaeljs-std` stays engine/policy-free: the callback supplied by the
/// runtime binding maps each verb onto its `FsVerb` policy check.
/// `is_directory` is passed alongside so bindings can distinguish
/// directory (`List`) from file (`Read`) expectations.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CheckedFsVerb {
    /// Read bytes or metadata.
    Read,
    /// Enumerate a directory.
    List,
    /// Create or modify content.
    Write,
    /// Remove a directory entry.
    Remove,
    /// Change metadata attributes.
    Metadata,
    /// Create a link.
    Link,
    /// Watch for changes.
    Watch,
}

impl CheckedFsVerb {
    /// Canonical denied-verb name (`fs:read`, …) for `PolicyDenied`.
    #[must_use]
    pub const fn verb_name(self) -> &'static str {
        match self {
            Self::Read => "fs:read",
            Self::List => "fs:list",
            Self::Write => "fs:write",
            Self::Remove => "fs:remove",
            Self::Metadata => "fs:metadata",
            Self::Link => "fs:link",
            Self::Watch => "fs:watch",
        }
    }
}

/// Permission predicate threaded through a checked recursive traversal.
///
/// Invoked during the pinned `dirfd` walk itself, once per entry
/// opened, copied, created, or removed, before that entry is acted
/// on. Returning an error aborts the operation at that entry.
pub type CheckedAuthorize<'a> =
    &'a mut (dyn FnMut(&Path, CheckedFsVerb, bool) -> Result<(), FsError> + 'a);

/// No-op authorize callback backing the legacy non-authorized wrappers.
fn noop_authorize(_path: &Path, _verb: CheckedFsVerb, _is_directory: bool) -> Result<(), FsError> {
    Ok(())
}

/// Options for [`open_checked_nofollow`], mirroring the host open surface.
#[derive(Clone, Copy, Debug, Default)]
pub struct CheckedOpenOptions {
    /// Open for reading.
    pub read: bool,
    /// Open for writing.
    pub write: bool,
    /// Position writes at the end of the file.
    pub append: bool,
    /// Truncate an existing regular file on open.
    pub truncate: bool,
    /// Create the file when missing.
    pub create: bool,
    /// Fail when the file already exists (with `create`).
    pub create_new: bool,
    /// Require the leaf to be a directory.
    pub directory: bool,
    /// Open non-blocking (FIFO/device gates inspect the opened handle).
    pub nonblock: bool,
    /// Creation mode (Unix), masked to `0o7777`; default `0o666`.
    pub mode: Option<u32>,
    /// Extra platform `O_*` bits forwarded on Unix (synchronization and
    /// similar flags; access/creation bits are derived from the fields
    /// above and `O_NOFOLLOW` is always added by the helper itself).
    pub extra_flags: u32,
}

/// Windows fail-closed denial for the checked operations that have no
/// safe Windows enforcement primitive (currently `chown`: NT has no
/// uid/gid change). `verb` must be the
/// canonical denied verb (for example `fs:read`) documented on
/// [`FsError::PolicyDenied`]; the fail-closed explanation above belongs
/// in this doc comment, never inside `.verb`.
#[cfg(windows)]
fn windows_checked_denied(verb: &'static str) -> FsError {
    FsError::PolicyDenied { verb }
}

/// Windows checked-open primitives (Phase 6).
///
/// Every checked open goes through `CreateFileW` (via `OpenOptionsExt`)
/// with `FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS` and
/// share modes `FILE_SHARE_READ | FILE_SHARE_WRITE` (never share-delete,
/// so a held handle pins its name against rename/delete swaps). The
/// opened handle — never the pathname alone — is then verified:
/// `GetFileInformationByHandle` attributes must not carry
/// `FILE_ATTRIBUTE_REPARSE_POINT` (rejecting symlinks, junctions, and
/// mount points at the leaf and at every ancestor), and
/// `GetFinalPathNameByHandleW(VOLUME_NAME_DOS | FILE_NAME_NORMALIZED)`
/// must equal the canonical expected path. A leaf that exists as a
/// reparse point is probed (attribute-only pin) *before* any
/// write-mode open, so create/truncate can never follow it.
#[cfg(windows)]
const WIN_SHARE: u32 = 0x0000_0001 | 0x0000_0002; // FILE_SHARE_READ | FILE_SHARE_WRITE

/// `GetFinalPathNameByHandleW` DOS-volume flag (`VOLUME_NAME_DOS`).
#[cfg(windows)]
const WIN_VOLUME_NAME_DOS: u32 = 0; // VOLUME_NAME_DOS

/// Opens `path` with the reparse-point-safe checked flags.
#[cfg(windows)]
fn win_open_with(
    path: &Path,
    configure: impl FnOnce(&mut std::fs::OpenOptions) -> &mut std::fs::OpenOptions,
) -> Result<File, FsError> {
    use std::os::windows::fs::OpenOptionsExt as _;
    use windows_sys::Win32::Storage::FileSystem::{
        FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT,
    };
    let mut cmd = std::fs::OpenOptions::new();
    cmd.share_mode(WIN_SHARE)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT);
    configure(&mut cmd).open(path).map_err(map_io_error)
}

/// Attribute-only pin of `path` (opens the reparse point itself when the
/// leaf is a link; callers inspect its attributes).
#[cfg(windows)]
fn win_pin(path: &Path) -> Result<File, FsError> {
    use std::os::windows::fs::OpenOptionsExt as _;
    use windows_sys::Win32::Storage::FileSystem::FILE_READ_ATTRIBUTES;
    win_open_with(path, |cmd| cmd.access_mode(FILE_READ_ATTRIBUTES))
}

/// Directory pin of `path` (`FILE_READ_DATA | FILE_READ_ATTRIBUTES`,
/// share-mode `FILE_SHARE_READ | FILE_SHARE_WRITE`, never
/// `FILE_SHARE_DELETE`). Requesting `FILE_READ_DATA` (equal to
/// `FILE_LIST_DIRECTORY`) causes the Windows kernel to enforce the
/// omitted `FILE_SHARE_DELETE` against concurrent rename/delete swaps of
/// any held ancestor directory.
#[cfg(windows)]
fn win_pin_dir(path: &Path) -> Result<File, FsError> {
    use std::os::windows::fs::OpenOptionsExt as _;
    use windows_sys::Win32::Storage::FileSystem::{FILE_READ_ATTRIBUTES, FILE_READ_DATA};
    win_open_with(path, |cmd| {
        cmd.access_mode(FILE_READ_DATA | FILE_READ_ATTRIBUTES)
    })
}

/// DOS-volume final path of an open handle (`\\?\C:\...` spelling).
#[cfg(windows)]
#[allow(unsafe_code)]
fn win_final_path_dos(file: &File) -> Result<String, FsError> {
    use std::os::windows::io::AsRawHandle as _;
    use windows_sys::Win32::Storage::FileSystem::{
        FILE_NAME_NORMALIZED, GetFinalPathNameByHandleW,
    };
    let flags = FILE_NAME_NORMALIZED | WIN_VOLUME_NAME_DOS;
    let mut cap = 512u32;
    loop {
        if cap == 0 || cap > 32 * 1024 {
            return Err(FsError::TooLarge {
                limit: 32 * 1024,
                actual: None,
            });
        }
        let mut buf = vec![0u16; cap as usize];
        // SAFETY: `file` is a live handle; `buf` is writable for `cap`
        // code units; the call does not retain the pointer.
        let n = unsafe {
            GetFinalPathNameByHandleW(file.as_raw_handle().cast(), buf.as_mut_ptr(), cap, flags)
        };
        if n == 0 {
            return Err(map_io_error(io::Error::last_os_error()));
        }
        if n >= cap {
            cap = n;
            continue;
        }
        return String::from_utf16(&buf[..n as usize]).map_err(|_| FsError::InvalidUtf8 {
            reason: "final path is not Unicode",
        });
    }
}

/// Verifies an opened handle is not a reparse point and its final DOS
/// path matches `expected` on the same drive: `actual_path` must equal
/// the canonical spelling of `expected` (case-insensitively), and
/// `expected` must match `actual_path` component-by-component on the
/// same drive (allowing divergence only on `Normal` components in
/// `expected` that carry an OS 8.3 short-name form such as `RUNNER~1`,
/// so `subst` drive aliases and ancestor junctions still fail closed).
#[cfg(windows)]
pub(crate) fn win_verify_opened(
    file: &File,
    expected: &Path,
    verb: &'static str,
) -> Result<(), FsError> {
    let meta = file.metadata().map_err(map_io_error)?;
    if super::ops::is_symlink_or_reparse(&meta) {
        return Err(FsError::PolicyDenied { verb });
    }
    let Ok(canonical) = std::fs::canonicalize(expected) else {
        return Err(FsError::PolicyDenied { verb });
    };
    let actual = strip_windows_verbatim_prefix_str(&win_final_path_dos(file)?);
    let actual_path = Path::new(&actual);
    if win_path_eq_ci(actual_path, &canonical) && win_path_matches_expected(actual_path, expected) {
        Ok(())
    } else {
        Err(FsError::PolicyDenied { verb })
    }
}

/// Verifies an opened reparse-point handle sits directly at `expected`
/// under its canonical non-reparse parent (never following the leaf
/// reparse point itself, and failing closed if an ancestor was swapped
/// or a `subst`/non-8.3 alias diverges; same-drive OS 8.3 short-name
/// components such as `RUNNER~1` are allowed when the canonical parent
/// matches).
#[cfg(windows)]
fn win_verify_reparse_leaf(
    file: &File,
    expected: &Path,
    verb: &'static str,
) -> Result<(), FsError> {
    let meta = file.metadata().map_err(map_io_error)?;
    if !super::ops::is_symlink_or_reparse(&meta) {
        return Err(FsError::PolicyDenied { verb });
    }
    let Some(expected_parent) = expected.parent() else {
        return Err(FsError::PolicyDenied { verb });
    };
    let Some(expected_name) = expected.file_name() else {
        return Err(FsError::PolicyDenied { verb });
    };
    let Ok(canonical_parent) = std::fs::canonicalize(expected_parent) else {
        return Err(FsError::PolicyDenied { verb });
    };
    let canonical_leaf = canonical_parent.join(expected_name);
    let actual = strip_windows_verbatim_prefix_str(&win_final_path_dos(file)?);
    let actual_path = Path::new(&actual);
    if win_path_eq_ci(actual_path, &canonical_leaf)
        && win_path_matches_expected(actual_path, expected)
    {
        Ok(())
    } else {
        Err(FsError::PolicyDenied { verb })
    }
}

/// Verifies every existing ancestor of `absolute` (root through parent)
/// with a held directory pin (`FILE_READ_DATA | FILE_READ_ATTRIBUTES`,
/// no `FILE_SHARE_DELETE`), rejecting reparse points; stops at the
/// first missing ancestor (deeper components cannot exist). The pins
/// stay alive in the returned vec for the caller's operation.
#[cfg(windows)]
fn win_verify_ancestors(absolute: &Path, verb: &'static str) -> Result<Vec<File>, FsError> {
    let mut ancestors: Vec<&Path> = absolute.ancestors().skip(1).collect();
    ancestors.reverse();
    let mut pins = Vec::with_capacity(ancestors.len());
    for ancestor in ancestors {
        match win_pin_dir(ancestor) {
            Ok(file) => {
                win_verify_opened(&file, ancestor, verb)?;
                let meta = file.metadata().map_err(map_io_error)?;
                if !meta.is_dir() {
                    // Ancestor is a regular file: the checked open below
                    // surfaces the precise OS error; the pin only proved
                    // the spelling is not a reparse escape.
                    break;
                }
                pins.push(file);
            }
            Err(error) if error.code() == crate::fs::FsErrorCode::NotFound => break,
            Err(error) => return Err(error),
        }
    }
    Ok(pins)
}

/// Verifies `path` itself (when it exists) is not a reparse point using
/// an attribute-only pin; a missing leaf is `Ok(None)`.
#[cfg(windows)]
fn win_probe_leaf(path: &Path, verb: &'static str) -> Result<Option<std::fs::Metadata>, FsError> {
    match win_pin(path) {
        Ok(file) => {
            let meta = file.metadata().map_err(map_io_error)?;
            if super::ops::is_symlink_or_reparse(&meta) {
                return Err(FsError::PolicyDenied { verb });
            }
            win_verify_opened(&file, path, verb)?;
            Ok(Some(meta))
        }
        Err(error) if error.code() == crate::fs::FsErrorCode::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

/// `nNumberOfLinks` of an open handle (`GetFileInformationByHandle`).
#[cfg(windows)]
#[allow(unsafe_code)]
fn win_nlink(file: &File) -> Result<u32, FsError> {
    use std::os::windows::io::AsRawHandle as _;
    use windows_sys::Win32::Storage::FileSystem::{
        BY_HANDLE_FILE_INFORMATION, GetFileInformationByHandle,
    };
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: `file` is a live handle; `info` is writable and outlives the call.
    let ok = unsafe { GetFileInformationByHandle(file.as_raw_handle().cast(), &raw mut info) };
    if ok == 0 {
        return Err(map_io_error(io::Error::last_os_error()));
    }
    Ok(info.nNumberOfLinks)
}

/// Rejects a checked write/remove on a multi-link regular file
/// (spec §5.1 #4): hardlinks are indistinguishable by path identity.
#[cfg(windows)]
fn win_reject_multi_link(file: &File, verb: &'static str) -> Result<(), FsError> {
    let meta = file.metadata().map_err(map_io_error)?;
    if meta.is_file() && win_nlink(file)? > 1 {
        return Err(FsError::PolicyDenied { verb });
    }
    Ok(())
}

/// Sets or clears the readonly attribute on an already-verified open
/// handle via `SetFileInformationByHandle(FileBasicInfo)` — never a
/// path-based `set_permissions` on a possibly swapped leaf.
#[cfg(windows)]
#[allow(unsafe_code)]
fn win_set_readonly(file: &File, readonly: bool) -> Result<(), FsError> {
    use std::os::windows::io::AsRawHandle as _;
    use windows_sys::Win32::Storage::FileSystem::{
        FILE_ATTRIBUTE_NORMAL, FILE_ATTRIBUTE_READONLY, FILE_BASIC_INFO, FileBasicInfo,
        GetFileInformationByHandleEx, SetFileInformationByHandle,
    };
    let handle = file.as_raw_handle().cast();
    let mut info = FILE_BASIC_INFO::default();
    // SAFETY: live handle; `info` writable for the struct size.
    if unsafe {
        GetFileInformationByHandleEx(
            handle,
            FileBasicInfo,
            (&raw mut info).cast(),
            std::mem::size_of::<FILE_BASIC_INFO>() as u32,
        )
    } == 0
    {
        return Err(map_io_error(io::Error::last_os_error()));
    }
    if readonly {
        info.FileAttributes |= FILE_ATTRIBUTE_READONLY;
    } else {
        info.FileAttributes &= !FILE_ATTRIBUTE_READONLY;
    }
    if info.FileAttributes == 0 {
        info.FileAttributes = FILE_ATTRIBUTE_NORMAL;
    }
    // SAFETY: same live handle; `info` remains valid for the call.
    if unsafe {
        SetFileInformationByHandle(
            handle,
            FileBasicInfo,
            (&raw const info).cast(),
            std::mem::size_of::<FILE_BASIC_INFO>() as u32,
        )
    } == 0
    {
        return Err(map_io_error(io::Error::last_os_error()));
    }
    Ok(())
}

/// Marks the object behind a verified held handle for deletion on
/// last-handle-close (`FileDispositionInfo`). The deletion acts on
/// the handle itself, so no pathname re-resolution can redirect it.
#[cfg(windows)]
#[allow(unsafe_code)]
fn win_delete_handle(file: &File) -> Result<(), FsError> {
    use std::os::windows::io::AsRawHandle as _;
    use windows_sys::Win32::Storage::FileSystem::{
        FILE_DISPOSITION_INFO, FileDispositionInfo, SetFileInformationByHandle,
    };
    let info = FILE_DISPOSITION_INFO { DeleteFile: true };
    // SAFETY: live handle; `info` remains valid for the call.
    if unsafe {
        SetFileInformationByHandle(
            file.as_raw_handle().cast(),
            FileDispositionInfo,
            (&raw const info).cast(),
            std::mem::size_of::<FILE_DISPOSITION_INFO>() as u32,
        )
    } == 0
    {
        return Err(map_io_error(io::Error::last_os_error()));
    }
    Ok(())
}

/// True when two paths resolve (through verified attribute pins) to
/// the same file identity (`FILE_ID_INFO` volume + 128-bit file id).
#[cfg(windows)]
#[allow(unsafe_code)]
fn win_same_file(a: &Path, b: &Path) -> bool {
    use std::os::windows::io::AsRawHandle as _;
    use windows_sys::Win32::Storage::FileSystem::{
        FILE_ID_INFO, FileIdInfo, GetFileInformationByHandleEx,
    };
    fn file_id(path: &Path) -> Option<(u64, [u8; 16])> {
        let file = win_pin(path).ok()?;
        let mut info = FILE_ID_INFO::default();
        // SAFETY: live handle; `info` writable for the struct size.
        let ok = unsafe {
            GetFileInformationByHandleEx(
                file.as_raw_handle().cast(),
                FileIdInfo,
                (&raw mut info).cast(),
                std::mem::size_of::<FILE_ID_INFO>() as u32,
            )
        };
        (ok != 0).then_some((info.VolumeSerialNumber, info.FileId.Identifier))
    }
    matches!((file_id(a), file_id(b)), (Some(x), Some(y)) if x == y)
}

/// Returns `true` when `component` contains a DOS 8.3 short-name marker
/// (`~<ascii_digit>`, e.g. `RUNNER~1`).
#[cfg(any(windows, test))]
fn is_win_83_short_component(component: &str) -> bool {
    component.match_indices('~').any(|(index, _)| {
        component[index + 1..]
            .chars()
            .next()
            .is_some_and(|ch| ch.is_ascii_digit())
    })
}

#[cfg(windows)]
fn win_norm_components(path: &Path) -> Option<Vec<(bool, String)>> {
    // Normalize `\\?\`/`//?/` verbatim prefixes first so a plain
    // `C:\foo` compares equal to (and a descendant of) `\\?\C:\foo`.
    let stripped = strip_windows_verbatim_prefix(path);
    let mut out = Vec::new();
    for c in stripped.components() {
        match c {
            Component::Normal(part) => {
                out.push((true, part.to_string_lossy().to_ascii_lowercase()));
            }
            Component::Prefix(_) | Component::RootDir => {
                out.push((false, c.as_os_str().to_string_lossy().to_ascii_lowercase()));
            }
            Component::CurDir => {}
            Component::ParentDir => return None,
        }
    }
    Some(out)
}

/// Case-insensitive component-wise path equality (Windows semantics
/// for the common case; case-sensitive volumes remain a documented
/// residual in spec §5.1 #3 mitigation via final-path verification).
#[cfg(windows)]
fn win_path_eq_ci(a: &Path, b: &Path) -> bool {
    matches!(
        (win_norm_components(a), win_norm_components(b)),
        (Some(x), Some(y)) if x == y
    )
}

/// Component-wise match between an opened handle's canonical `actual`
/// path and `expected`, keeping drive letters, root, component count,
/// and non-8.3 components identical while allowing OS 8.3 short-name
/// components (`~<digit>`, e.g. `RUNNER~1`) in `expected` to expand to
/// their canonical long names when `win_path_eq_ci(actual, canonical)`
/// already holds.
#[cfg(windows)]
fn win_path_matches_expected(actual: &Path, expected: &Path) -> bool {
    let (Some(actual_parts), Some(expected_parts)) =
        (win_norm_components(actual), win_norm_components(expected))
    else {
        return false;
    };
    if actual_parts.len() != expected_parts.len() {
        return false;
    }
    actual_parts
        .iter()
        .zip(expected_parts.iter())
        .all(|((a_normal, a_str), (e_normal, e_str))| {
            *a_normal == *e_normal
                && (a_str == e_str || (*e_normal && is_win_83_short_component(e_str)))
        })
}

/// Case-insensitive `path == prefix || path` starts with `prefix`.
#[cfg(windows)]
fn win_path_starts_with_ci(path: &Path, prefix: &Path) -> bool {
    let norm = |p: &Path| -> Vec<String> {
        // Normalize `\\?\`/`//?/` verbatim prefixes first so mixed
        // plain/verbatim spellings still match (copy-into-descendant
        // and ancestor guards).
        let stripped = strip_windows_verbatim_prefix(p);
        stripped
            .components()
            .filter_map(|c| match c {
                Component::Normal(part) => Some(part.to_string_lossy().to_ascii_lowercase()),
                Component::Prefix(_) | Component::RootDir => {
                    Some(c.as_os_str().to_string_lossy().to_ascii_lowercase())
                }
                _ => None,
            })
            .collect()
    };
    let (path_parts, prefix_parts) = (norm(path), norm(prefix));
    path_parts.len() >= prefix_parts.len() && path_parts[..prefix_parts.len()] == prefix_parts[..]
}

/// Policy denial for a symlink swapped in at a checked leaf (Unix).
#[cfg(unix)]
fn policy_denied_unix() -> FsError {
    FsError::PolicyDenied { verb: "fs:read" }
}

/// Builds a `rustix` mode from raw permission bits. `RawMode` is
/// `u32` on Linux but `u16` on macOS, so the cast is target-dependent.
#[cfg(unix)]
#[allow(clippy::unnecessary_cast)]
fn mode_from_bits(bits: u32) -> rustix::fs::Mode {
    rustix::fs::Mode::from_raw_mode(bits as rustix::fs::RawMode)
}

/// Strips a Windows verbatim (`\\?\`) prefix from a path string.
///
/// `\\?\UNC\server\share\rest` becomes `\\server\share\rest`; a plain
/// `\\?\C:\rest` becomes `C:\rest`. The `/`-separated spellings
/// (`//?/`) are normalized the same way. Any other input is returned
/// unchanged. This is a pure lexical transform and is platform
/// independent so it can be unit-tested everywhere.
#[must_use]
pub fn strip_windows_verbatim_prefix_str(text: &str) -> String {
    for (verbatim, unc) in [
        (r"\\?\UNC\", r"\\"),
        ("//?/UNC/", "//"),
        (r"\\?\", ""),
        ("//?/", ""),
    ] {
        if let Some(rest) = text.strip_prefix(verbatim) {
            return format!("{unc}{rest}");
        }
    }
    text.to_owned()
}

/// Strips a Windows verbatim (`\\?\`) prefix from `path`; see
/// [`strip_windows_verbatim_prefix_str`].
#[must_use]
pub fn strip_windows_verbatim_prefix(path: &Path) -> PathBuf {
    PathBuf::from(strip_windows_verbatim_prefix_str(&path.to_string_lossy()))
}

/// Strict Windows checked-path pre-validator (spec §5.1 #3, P6-04b):
/// rejects drive-relative paths (`C:foo`, bare `C:`), root-relative
/// paths without a drive (`\foo`), device/UNC (and verbatim
/// non-drive) prefixes — standard verbatim drive paths
/// (`\\?\C:\...`) are stripped and validated as drive paths,
/// ADS (`:` anywhere outside the `X:\` drive prefix), reserved DOS
/// device stems (`CON`, `PRN`, `AUX`, `NUL`, `COM1`..`COM9`,
/// `LPT1`..`LPT9`, `CONIN$`, `CONOUT$`), and trailing dots/spaces in
/// any component. Runs before any `CreateFileW` so device names are
/// never opened.
#[cfg(windows)]
fn validate_checked_windows_path(path: &Path) -> Result<(), FsError> {
    let owned = path.to_string_lossy().into_owned();
    let invalid = |reason: &'static str| FsError::InvalidPath {
        reason,
        source: None,
    };
    // Standard verbatim drive paths (`\\?\C:\...`, as produced by
    // `std::fs::canonicalize` on Windows) are allowed (Rev #8):
    // strip the `\\?\` prefix and validate the remaining drive path
    // exactly like an ordinary absolute drive path. Verbatim UNC
    // (`\\?\UNC\...`), device (`\\.\...`), and plain UNC prefixes
    // stay rejected.
    let text: &str = match owned
        .strip_prefix(r"\\?\")
        .or_else(|| owned.strip_prefix("//?/"))
    {
        Some(rest) => {
            let rest_bytes = rest.as_bytes();
            let is_drive = rest_bytes.len() >= 3
                && rest_bytes[0].is_ascii_alphabetic()
                && rest_bytes[1] == b':'
                && (rest_bytes[2] == b'\\' || rest_bytes[2] == b'/');
            if !is_drive {
                return Err(invalid(
                    "windows device and UNC prefixes are not allowed in checked paths",
                ));
            }
            rest
        }
        None => {
            for prefix in [r"\\.\", "//./", r"\\", "//"] {
                if owned.starts_with(prefix) {
                    return Err(invalid(
                        "windows device and UNC prefixes are not allowed in checked paths",
                    ));
                }
            }
            owned.as_str()
        }
    };
    let bytes = text.as_bytes();
    // Root-relative without a drive (`\foo`, `/foo` as whole path is
    // handled by anchoring before this runs for relative inputs;
    // a leading separator here means no drive prefix was present).
    let has_drive = bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':';
    if has_drive {
        // Drive-relative: `C:foo` or bare `C:` (hidden current-dir state).
        if bytes.len() == 2 || !(bytes[2] == b'\\' || bytes[2] == b'/') {
            return Err(invalid(
                "drive-relative windows paths are not allowed in checked paths",
            ));
        }
        // ADS: any colon past the drive prefix (`C:\dir\file.txt:stream`).
        if text[3..].contains(':') {
            return Err(invalid(
                "alternate data streams are not allowed in checked paths",
            ));
        }
    } else if text.starts_with(['\\', '/']) {
        return Err(invalid(
            "root-relative windows paths without a drive are not allowed in checked paths",
        ));
    } else if text.contains(':') {
        return Err(invalid(
            "alternate data streams are not allowed in checked paths",
        ));
    }
    for component in text.split(['\\', '/']) {
        if component.is_empty() || component == "." || component == ".." {
            continue;
        }
        if component.ends_with([' ', '.']) {
            return Err(invalid(
                "windows path components must not end with a dot or space in checked paths",
            ));
        }
        let stem = component
            .split('.')
            .next()
            .unwrap_or(component)
            .trim_end_matches([' ', '.']);
        let upper = stem.to_ascii_uppercase();
        let reserved = matches!(
            upper.as_str(),
            "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
        ) || (upper.len() == 4
            && (upper.starts_with("COM") || upper.starts_with("LPT"))
            && matches!(upper.as_bytes()[3], b'1'..=b'9'));
        if reserved {
            return Err(invalid(
                "reserved DOS device names are not allowed in checked paths",
            ));
        }
    }
    Ok(())
}

/// Absolute spelling of `path` anchored at the current directory.
fn absolute_path(path: &Path) -> Result<PathBuf, FsError> {
    #[cfg(windows)]
    validate_checked_windows_path(path)?;
    if path.is_absolute() {
        Ok(path.to_path_buf())
    } else {
        Ok(std::env::current_dir().map_err(map_io_error)?.join(path))
    }
}

/// Splits an anchored absolute path into its normal components (root
/// excluded) for the handle-relative walk. Relative paths are anchored
/// against the current directory; `..` components are rejected because
/// a handle-relative walk cannot resolve them without following links.
/// The filesystem root itself (`/` on Unix, a drive root such as `C:\`
/// on Windows) yields an empty component list; callers treat an empty
/// leaf as "the pinned root descriptor itself" instead of rejecting it.
fn anchored_components(path: &Path) -> Result<Vec<OsString>, FsError> {
    validate_path(path)?;
    #[cfg(windows)]
    validate_checked_windows_path(path)?;
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir().map_err(map_io_error)?
    };
    let absolute = if path.is_absolute() {
        absolute
    } else {
        absolute.join(path)
    };
    let mut components = Vec::new();
    for component in absolute.components() {
        match component {
            Component::RootDir | Component::CurDir | Component::Prefix(_) => {}
            Component::ParentDir => {
                return Err(FsError::InvalidPath {
                    reason: "path must not contain a parent directory component",
                    source: None,
                });
            }
            Component::Normal(part) => components.push(part.to_os_string()),
        }
    }
    // Empty means the filesystem root itself; handled explicitly by
    // every caller (stat/open of `/`, `readdir("/")`, ...).
    Ok(components)
}

/// True when `leaf` is the empty root leaf returned for `/`.
fn is_root_leaf(leaf: &std::ffi::OsStr) -> bool {
    leaf.is_empty()
}

/// Joins a display parent and a child name with the platform separator
/// without doubling it at a root parent (`/` or `C:\`).
#[cfg(any(unix, windows))]
fn join_display(parent: &str, name: &str) -> String {
    if parent.is_empty() {
        return name.to_owned();
    }
    let needs_sep = !parent.ends_with('/') && !parent.ends_with('\\');
    let mut out = String::with_capacity(parent.len() + usize::from(needs_sep) + name.len());
    out.push_str(parent);
    if needs_sep {
        out.push(std::path::MAIN_SEPARATOR);
    }
    out.push_str(name);
    out
}

/// Opens the parent directory of `path` handle-relatively: every
/// ancestor component is opened with `O_NOFOLLOW` (Unix) from the root,
/// so the returned directory descriptor is pinned against symlink
/// swaps. Returns the parent descriptor and the leaf name for use with
/// `*at` operations.
pub fn open_parent_dir_nofollow(path: &Path) -> Result<(File, OsString), FsError> {
    let components = anchored_components(path)?;
    if components.is_empty() {
        // Filesystem root: the pinned root descriptor is its own parent
        // and the leaf is the empty root leaf.
        #[cfg(unix)]
        {
            return Ok((open_dir_chain(&[])?, OsString::new()));
        }
        #[cfg(windows)]
        {
            // Filesystem (drive) root: pin it directly.
            let absolute = absolute_path(path)?;
            let root = absolute
                .ancestors()
                .last()
                .unwrap_or(Path::new("\\"))
                .to_path_buf();
            let file = win_pin(&root)?;
            win_verify_opened(&file, &root, "fs:read")?;
            return Ok((file, OsString::new()));
        }
        #[cfg(not(any(unix, windows)))]
        {
            return Err(FsError::Unsupported {
                reason: "handle-relative parent opening is not supported on this platform",
            });
        }
    }
    let (parents, leaf) = components.split_at(components.len() - 1);
    let leaf = leaf[0].clone();
    #[cfg(unix)]
    {
        let dir = open_dir_chain(parents)?;
        Ok((dir, leaf))
    }
    #[cfg(windows)]
    {
        let _ = parents;
        let absolute = absolute_path(path)?;
        let parent = absolute
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from("\\"));
        // Verify the full ancestor chain, then return a readable
        // directory pin for the parent (held by callers for the
        // operation's duration; share mode denies delete/rename).
        let _pins = win_verify_ancestors(&absolute, "fs:read")?;
        let file = win_open_with(&parent, |cmd| cmd.read(true))?;
        win_verify_opened(&file, &parent, "fs:read")?;
        Ok((file, leaf))
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = parents;
        Err(FsError::Unsupported {
            reason: "handle-relative parent opening is not supported on this platform",
        })
    }
}

/// Walks `parents` from the root, opening each directory no-follow.
#[cfg(unix)]
fn open_dir_chain(parents: &[OsString]) -> Result<File, FsError> {
    use rustix::fd::AsFd as _;
    use rustix::fs::{Mode, OFlags, openat};
    let mut dir = File::open("/").map_err(map_io_error)?;
    for part in parents {
        let next = openat(
            dir.as_fd(),
            part,
            OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
            Mode::empty(),
        )
        .map_err(|e| map_io_error(io::Error::from(e)))?;
        dir = File::from(next);
    }
    Ok(dir)
}

/// Maps the checked-open option bits that are forwarded verbatim on
/// Unix (`O_SYNC`/`O_DSYNC`/`O_NONBLOCK`/`O_NOCTTY`/`O_DIRECTORY` and,
/// on Linux, `O_DIRECT`/`O_NOATIME`) onto `rustix` flags.
#[cfg(unix)]
fn extra_oflags(extra_flags: u32) -> rustix::fs::OFlags {
    use rustix::fs::OFlags;
    let mut flags = OFlags::empty();
    if extra_flags & super::O_SYNC != 0 {
        flags |= OFlags::SYNC;
    }
    if extra_flags & super::O_DSYNC != 0 {
        flags |= OFlags::DSYNC;
    }
    if extra_flags & super::O_NONBLOCK != 0 {
        flags |= OFlags::NONBLOCK;
    }
    if extra_flags & super::O_NOCTTY != 0 {
        // rustix exposes NOCTTY under the same name on supported targets.
        flags |= OFlags::NOCTTY;
    }
    #[cfg(target_os = "linux")]
    if extra_flags & super::O_DIRECT != 0 {
        flags |= OFlags::DIRECT;
    }
    #[cfg(target_os = "linux")]
    if extra_flags & super::O_NOATIME != 0 {
        flags |= OFlags::NOATIME;
    }
    flags
}

/// Opens `path` handle-relatively without following a symlink at any
/// component, including the leaf.
///
/// Unix: opens `/`, then each parent directory with
/// `RDONLY | DIRECTORY | NOFOLLOW | CLOEXEC`, then the leaf relative to
/// the pinned parent descriptor with the caller's access/creation
/// flags plus `NOFOLLOW | CLOEXEC`. Windows: `CreateFileW` with
/// `FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS`, a
/// pre-open reparse probe for write modes, and handle attribute +
/// final-path verification (see the module docs).
pub fn open_checked_nofollow(path: &Path, options: &CheckedOpenOptions) -> Result<File, FsError> {
    let components = anchored_components(path)?;
    if components.is_empty() {
        // Filesystem root (`/`, drive root): the pinned root directory
        // descriptor is the opened entry. Write/creation modes on the
        // root are refused as a directory error instead of acting on it.
        if options.write
            || options.append
            || options.truncate
            || options.create
            || options.create_new
        {
            return Err(FsError::IsADirectory {
                source: io::Error::from(io::ErrorKind::IsADirectory),
            });
        }
        #[cfg(unix)]
        {
            return open_dir_chain(&[]);
        }
        #[cfg(windows)]
        {
            let absolute = absolute_path(path)?;
            let root = absolute
                .ancestors()
                .last()
                .unwrap_or(Path::new("\\"))
                .to_path_buf();
            let file = win_open_with(&root, |cmd| cmd.read(true))?;
            win_verify_opened(&file, &root, "fs:read")?;
            return Ok(file);
        }
        #[cfg(not(any(unix, windows)))]
        {
            return Err(FsError::Unsupported {
                reason: "checked no-follow open is not supported on this platform",
            });
        }
    }
    let (parents, leaf_parts) = components.split_at(components.len() - 1);
    let leaf = &leaf_parts[0];

    #[cfg(unix)]
    {
        use rustix::fd::AsFd as _;
        use rustix::fs::{OFlags, openat};
        let parent = open_dir_chain(parents)?;
        let mut flags = OFlags::NOFOLLOW | OFlags::CLOEXEC | extra_oflags(options.extra_flags);
        flags |= if options.read && (options.write || options.append) {
            OFlags::RDWR
        } else if options.write || options.append {
            OFlags::WRONLY
        } else {
            OFlags::RDONLY
        };
        if options.append {
            flags |= OFlags::APPEND;
        }
        if options.create {
            flags |= OFlags::CREATE;
        }
        if options.create_new {
            flags |= OFlags::EXCL;
        }
        if options.truncate {
            flags |= OFlags::TRUNC;
        }
        if options.directory {
            flags |= OFlags::DIRECTORY;
        }
        if options.nonblock {
            flags |= OFlags::NONBLOCK;
        }
        let mode = mode_from_bits(options.mode.unwrap_or(0o666) & 0o7777);
        let file = openat(parent.as_fd(), leaf, flags, mode)
            .map_err(|e| map_io_error(io::Error::from(e)))?;
        Ok(File::from(file))
    }

    #[cfg(windows)]
    {
        let verb = if options.write
            || options.append
            || options.truncate
            || options.create
            || options.create_new
        {
            "fs:write"
        } else {
            "fs:read"
        };
        let _ = parents;
        let _ = leaf;
        let absolute = absolute_path(path)?;
        // Ancestor pins are held across the leaf open (share modes deny
        // delete/rename of each pinned directory name meanwhile).
        let _pins = win_verify_ancestors(&absolute, verb)?;
        // An existing reparse leaf is rejected by probe *before* any
        // write-mode open, so create/truncate can never follow it.
        let existing = win_probe_leaf(&absolute, verb)?;
        if options.create_new && existing.is_some() {
            return Err(FsError::AlreadyExists {
                source: io::Error::from(io::ErrorKind::AlreadyExists),
            });
        }
        let read = options.read;
        let write = options.write || options.append;
        let append = options.append;
        let create = options.create || options.create_new;
        let create_new = options.create_new;
        let truncate = options.truncate;
        let sync_flag = options.extra_flags & super::O_SYNC != 0;
        let file = win_open_with(&absolute, |cmd| {
            // Never truncate at open: a hardlink/reparse leaf swapped
            // in after the probe must be rejected on the *opened*
            // handle before any modification (P6-04a/Rev #1). The
            // truncate below runs via `set_len` only after
            // `win_verify_opened` + `win_reject_multi_link` pass.
            cmd.read(read)
                .write(write)
                .append(append)
                .create_new(create_new)
                .create(create && !create_new);
            if sync_flag {
                use std::os::windows::fs::OpenOptionsExt as _;
                use windows_sys::Win32::Storage::FileSystem::FILE_FLAG_WRITE_THROUGH;
                cmd.custom_flags(
                    windows_sys::Win32::Storage::FileSystem::FILE_FLAG_OPEN_REPARSE_POINT
                        | windows_sys::Win32::Storage::FileSystem::FILE_FLAG_BACKUP_SEMANTICS
                        | FILE_FLAG_WRITE_THROUGH,
                );
            }
            cmd
        })?;
        win_verify_opened(&file, &absolute, verb)?;
        if options.write || options.append || options.truncate {
            win_reject_multi_link(&file, verb)?;
        }
        if truncate && write {
            file.set_len(0).map_err(map_io_error)?;
        }
        let meta = file.metadata().map_err(map_io_error)?;
        if options.directory && !meta.is_dir() {
            return Err(FsError::NotADirectory {
                source: io::Error::from(io::ErrorKind::NotADirectory),
            });
        }
        Ok(file)
    }

    #[cfg(not(any(unix, windows)))]
    {
        let _ = (parents, leaf, options);
        Err(FsError::Unsupported {
            reason: "checked no-follow open is not supported on this platform",
        })
    }
}

/// Converts a `rustix` `Stat` into [`FileInfo`].
///
/// `rustix::fs::Stat` aliases the C `struct stat` on every supported
/// Unix target except 32-bit Linux / NetBSD (which declare equivalent
/// structs): Linux uses `st_atime`/`st_atime_nsec` (and friends), and
/// macOS/FreeBSD `libc::stat` exposes the same `st_atime`/`st_atime_nsec`
/// field names — there is no `st_atimespec` field on the `rustix` type.
/// The `as i64` casts cover the per-target integer widths
/// (`time_t`, `c_long`, `u32`) uniformly.
#[cfg(unix)]
// The `as i64`/`as u64` casts are same-type on 64-bit Linux/macOS but
// required on 32-bit targets where `time_t`/`c_long`/`dev_t`/`ino_t`
// are narrower.
#[allow(clippy::unnecessary_cast)]
fn file_info_from_stat(st: &rustix::fs::Stat) -> FileInfo {
    use rustix::fs::FileType;
    let kind = FileType::from_raw_mode(st.st_mode);
    let (atime, mtime, ctime): ((i64, i64), (i64, i64), (i64, i64)) = (
        (st.st_atime as i64, st.st_atime_nsec as i64),
        (st.st_mtime as i64, st.st_mtime_nsec as i64),
        (st.st_ctime as i64, st.st_ctime_nsec as i64),
    );
    let to_ms = |ts: &(i64, i64)| -> Option<f64> {
        let ms = (ts.0 as f64) * 1000.0 + (ts.1 as f64) / 1_000_000.0;
        ms.is_finite().then_some(ms)
    };
    let to_ns =
        |ts: &(i64, i64)| -> Option<i128> { Some((ts.0 as i128) * 1_000_000_000 + (ts.1 as i128)) };
    let mtime_ms = to_ms(&mtime).and_then(|ms| {
        if ms >= i64::MIN as f64 && ms <= i64::MAX as f64 {
            Some(ms as i64)
        } else {
            None
        }
    });
    FileInfo {
        is_file: kind == FileType::RegularFile,
        is_directory: kind == FileType::Directory,
        is_symlink: kind == FileType::Symlink,
        size: st.st_size as u64,
        modified_ms: mtime_ms,
        readonly: st.st_mode & 0o222 == 0,
        mode: st.st_mode as u32,
        atime_ms: to_ms(&atime),
        ctime_ms: to_ms(&ctime),
        birthtime_ms: None,
        atime_ns: to_ns(&atime),
        mtime_ns: to_ns(&mtime),
        ctime_ns: to_ns(&ctime),
        birthtime_ns: None,
        is_fifo: st.st_mode & 0o170_000 == 0o010_000,
        is_socket: st.st_mode & 0o170_000 == 0o140_000,
        is_block_device: st.st_mode & 0o170_000 == 0o060_000,
        is_char_device: st.st_mode & 0o170_000 == 0o020_000,
        uid: st.st_uid,
        gid: st.st_gid,
        dev: st.st_dev as u64,
        ino: st.st_ino as u64,
        nlink: st.st_nlink as u64,
        rdev: st.st_rdev as u64,
        blksize: st.st_blksize as u64,
        blocks: st.st_blocks as u64,
    }
}

/// Reads metadata for `path` handle-relatively through the pinned
/// parent directory descriptor.
///
/// Checked mode never follows the leaf, whatever `follow` requests:
/// the caller's policy check already decided whether a symlink leaf is
/// admissible at all, and a leaf swapped to a symlink after that check
/// must be reported as itself (`statat` + `SYMLINK_NOFOLLOW`, or
/// `fstat` of the pinned root descriptor for `/`) instead of silently
/// redirecting the stat to its target. `follow` is retained for API
/// symmetry with the unchecked stat surface and ignored here.
pub fn stat_checked_nofollow(path: &Path, follow: bool) -> Result<FileInfo, FsError> {
    let (parent, leaf) = open_parent_dir_nofollow(path)?;
    #[cfg(unix)]
    {
        let _ = follow;
        use rustix::fd::AsFd as _;
        use rustix::fs::{AtFlags, fstat, statat};
        let st = if is_root_leaf(&leaf) {
            fstat(parent.as_fd()).map_err(|e| map_io_error(io::Error::from(e)))?
        } else {
            statat(parent.as_fd(), &leaf, AtFlags::SYMLINK_NOFOLLOW)
                .map_err(|e| map_io_error(io::Error::from(e)))?
        };
        Ok(file_info_from_stat(&st))
    }
    #[cfg(not(unix))]
    {
        #[cfg(windows)]
        {
            let _ = follow;
            // The parent pin already verified every ancestor. The leaf
            // is pinned with OPEN_REPARSE_POINT and reported as itself
            // (a reparse leaf stats as a link, never its target).
            if is_root_leaf(&leaf) {
                let meta = parent.metadata().map_err(map_io_error)?;
                return Ok(super::ops::file_info_from_metadata(&meta));
            }
            let absolute = absolute_path(path)?;
            let file = win_pin(&absolute)?;
            let meta = file.metadata().map_err(map_io_error)?;
            // Verify every opened non-link handle against its final
            // path; a reparse leaf is reported as itself from this
            // OPEN_REPARSE_POINT pin, never followed.
            if !super::ops::is_symlink_or_reparse(&meta) {
                win_verify_opened(&file, &absolute, "fs:read")?;
            }
            return Ok(super::ops::file_info_from_metadata(&meta));
        }
        #[cfg(not(windows))]
        {
            let _ = (parent, leaf);
        }
        #[cfg(not(windows))]
        {
            let meta = if follow {
                std::fs::metadata(path).map_err(map_io_error)?
            } else {
                std::fs::symlink_metadata(path).map_err(map_io_error)?
            };
            return Ok(super::ops::file_info_from_metadata(&meta));
        }
    }
}

/// Checked-mode rich metadata snapshot; see [`stat_checked_nofollow`].
pub fn stat_checked_nofollow_rich(path: &Path, follow: bool) -> Result<FsFileInfo, FsError> {
    let info = stat_checked_nofollow(path, follow)?;
    let to_ms_i64 = |value: Option<f64>| -> Option<i64> {
        let value = value?;
        if value.is_finite() && value >= i64::MIN as f64 && value <= i64::MAX as f64 {
            Some(value as i64)
        } else {
            None
        }
    };
    #[cfg(windows)]
    let (mode, uid, gid, nlink, rdev, blksize, blocks, ino) =
        (None, None, None, None, None, None, None, None);
    #[cfg(not(windows))]
    let (mode, uid, gid, nlink, rdev, blksize, blocks, ino) = (
        Some(info.mode),
        Some(info.uid),
        Some(info.gid),
        Some(info.nlink),
        Some(info.rdev),
        Some(info.blksize),
        Some(info.blocks),
        Some(info.ino),
    );
    Ok(FsFileInfo {
        is_file: info.is_file,
        is_directory: info.is_directory,
        is_symlink: info.is_symlink,
        size: info.size,
        mtime_ms: info.modified_ms,
        modified_ms: info.modified_ms,
        atime_ms: to_ms_i64(info.atime_ms),
        birthtime_ms: None,
        readonly: info.readonly,
        dev: info.dev,
        ino,
        mode,
        nlink,
        uid,
        gid,
        rdev,
        blksize,
        blocks,
        is_block_device: Some(info.is_block_device),
        is_char_device: Some(info.is_char_device),
        is_fifo: Some(info.is_fifo),
        is_socket: Some(info.is_socket),
    })
}

/// Unlinks `path` relative to its pinned no-follow parent directory
/// (`unlinkat` on Unix), so a symlink swapped into any ancestor after
/// the caller's check cannot redirect the removal. The leaf itself is
/// removed as a link when it is one (standard unlink semantics).
pub fn unlink_checked_nofollow(path: &Path) -> Result<(), FsError> {
    let (parent, leaf) = open_parent_dir_nofollow(path)?;
    if is_root_leaf(&leaf) {
        return Err(FsError::InvalidPath {
            reason: "the filesystem root cannot be removed",
            source: None,
        });
    }
    #[cfg(unix)]
    {
        use rustix::fd::AsFd as _;
        use rustix::fs::{AtFlags, unlinkat};
        unlinkat(parent.as_fd(), &leaf, AtFlags::empty())
            .map_err(|e| map_io_error(io::Error::from(e)))
    }
    #[cfg(windows)]
    {
        let _ = parent;
        let _ = leaf;
        // The parent pin verified every ancestor. The leaf pin is
        // inspected, then dropped (releasing share locks) before the
        // removal syscall: a reparse leaf is removed as itself
        // (`RemoveDirectoryW` on a junction removes the junction, not
        // its target), never followed.
        let absolute = absolute_path(path)?;
        // Ancestor pins are held across the removal, and the leaf is
        // deleted through its own verified DELETE-access handle
        // (`FileDispositionInfo`), never a pathname re-open.
        let _pins = win_verify_ancestors(&absolute, "fs:remove")?;
        use std::os::windows::fs::OpenOptionsExt as _;
        let file = win_open_with(&absolute, |cmd| {
            cmd.access_mode(0x0001_0000 | 0x0000_0080) // DELETE | FILE_READ_ATTRIBUTES
        })?;
        let meta = file.metadata().map_err(map_io_error)?;
        let is_reparse = super::ops::is_symlink_or_reparse(&meta);
        if meta.is_dir() && !is_reparse {
            Err(FsError::IsADirectory {
                source: io::Error::from(io::ErrorKind::IsADirectory),
            })
        } else {
            if !is_reparse {
                win_verify_opened(&file, &absolute, "fs:remove")?;
            }
            win_reject_multi_link(&file, "fs:remove")?;
            win_delete_handle(&file)
        }
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = (parent, leaf);
        Err(FsError::Unsupported {
            reason: "checked unlink is not supported on this platform",
        })
    }
}

/// Renames `old_path` to `new_path` with both parents pinned no-follow
/// (`renameat` on Unix between the two pinned parent descriptors).
#[allow(unsafe_code)]
pub fn rename_checked_nofollow(old_path: &Path, new_path: &Path) -> Result<(), FsError> {
    let mut authorize = noop_authorize;
    rename_checked_nofollow_authorized(old_path, new_path, &mut authorize)
}

/// [`rename_checked_nofollow`] with the caller's permission predicate
/// invoked with the live directory/non-directory identity of the
/// opened source entry before performing the rename.
#[allow(unsafe_code)]
pub fn rename_checked_nofollow_authorized(
    old_path: &Path,
    new_path: &Path,
    authorize: CheckedAuthorize<'_>,
) -> Result<(), FsError> {
    let (old_parent, old_leaf) = open_parent_dir_nofollow(old_path)?;
    let (new_parent, new_leaf) = open_parent_dir_nofollow(new_path)?;
    if is_root_leaf(&old_leaf) || is_root_leaf(&new_leaf) {
        return Err(FsError::InvalidPath {
            reason: "the filesystem root cannot be renamed",
            source: None,
        });
    }
    #[cfg(unix)]
    {
        use rustix::fd::AsFd as _;
        use rustix::fs::{AtFlags, FileType, statat};
        let expected = statat(old_parent.as_fd(), &old_leaf, AtFlags::SYMLINK_NOFOLLOW)
            .map_err(|e| map_io_error(io::Error::from(e)))?;
        let is_directory = FileType::from_raw_mode(expected.st_mode) == FileType::Directory;
        authorize(old_path, CheckedFsVerb::Remove, is_directory)?;
        rustix::fs::renameat(old_parent.as_fd(), &old_leaf, new_parent.as_fd(), &new_leaf)
            .map_err(|e| map_io_error(io::Error::from(e)))
    }
    #[cfg(windows)]
    {
        let _ = &old_parent;
        let _ = &old_leaf;
        let _ = &new_parent;
        // Handle-based rename (P6-04a/Rev #1): the verified source
        // handle stays OPEN across the move and `FileRenameInfo`
        // acts on that handle — no leaf handle is dropped before a
        // pathname-based `MoveFileExW` could be redirected by a
        // swapped leaf. The destination parent is likewise held
        // (pin-verified ancestors plus an explicit write-attributes
        // parent handle) and passed as `RootDirectory`, so the new
        // leaf name resolves relative to the pinned directory, not
        // a re-resolvable path. A reparse source moves as a link,
        // never followed.
        let old_abs = absolute_path(old_path)?;
        let new_abs = absolute_path(new_path)?;
        let _old_pins = win_verify_ancestors(&old_abs, "fs:write")?;
        use std::os::windows::fs::OpenOptionsExt as _;
        use windows_sys::Win32::Storage::FileSystem::{
            FILE_READ_ATTRIBUTES, FILE_WRITE_ATTRIBUTES,
        };
        let src_file = win_open_with(&old_abs, |cmd| {
            cmd.access_mode(0x0001_0000 | FILE_WRITE_ATTRIBUTES | FILE_READ_ATTRIBUTES)
            // DELETE | FILE_WRITE_ATTRIBUTES | FILE_READ_ATTRIBUTES
        })?;
        let src_meta = src_file.metadata().map_err(map_io_error)?;
        let src_is_reparse = super::ops::is_symlink_or_reparse(&src_meta);
        if !src_is_reparse {
            win_verify_opened(&src_file, &old_abs, "fs:write")?;
            // A multi-link source is indistinguishable by path
            // identity from its other names: refuse to move it
            // (P6-04a).
            win_reject_multi_link(&src_file, "fs:write")?;
        } else {
            win_verify_reparse_leaf(&src_file, &old_abs, "fs:write")?;
        }
        let is_directory = src_meta.is_dir() && !src_is_reparse;
        authorize(old_path, CheckedFsVerb::Remove, is_directory)?;
        if win_path_eq_ci(&old_abs, &new_abs) {
            // Self-rename is a no-op only when the source actually
            // exists (the held handle above already proved it does);
            // a missing source must not silently succeed.
            return Ok(());
        }
        if is_directory && win_path_starts_with_ci(&new_abs, &old_abs) {
            return Err(FsError::SubdirectoryMove);
        }
        let _new_pins = win_verify_ancestors(&new_abs, "fs:write")?;
        // Destination parent handle (write-attributes access for the
        // rename-info call), verified and held across the move.
        let dest_parent_abs = new_abs
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from("\\"));
        let dest_parent_file = win_open_with(&dest_parent_abs, |cmd| {
            cmd.access_mode(FILE_WRITE_ATTRIBUTES | FILE_READ_ATTRIBUTES)
        })?;
        win_verify_opened(&dest_parent_file, &dest_parent_abs, "fs:write")?;
        use std::os::windows::ffi::OsStrExt as _;
        use std::os::windows::io::AsRawHandle as _;
        use windows_sys::Win32::Storage::FileSystem::{
            FILE_RENAME_INFO, FileRenameInfo, SetFileInformationByHandle,
        };
        let wide_name: Vec<u16> = new_leaf.encode_wide().collect();
        if wide_name.is_empty() || wide_name.contains(&0) {
            return Err(FsError::InvalidArgument {
                reason: "path contains NUL",
            });
        }
        let header = core::mem::offset_of!(FILE_RENAME_INFO, FileName);
        let name_bytes = wide_name.len().saturating_mul(2);
        if name_bytes > u32::MAX as usize {
            return Err(FsError::TooLarge {
                limit: u64::from(u32::MAX),
                actual: Some(name_bytes as u64),
            });
        }
        let total = header.saturating_add(name_bytes);
        // `BufferSize` must cover the whole `FILE_RENAME_INFO`:
        // for a 1-char name on 64-bit Windows `header + name_bytes`
        // is smaller than `size_of::<FILE_RENAME_INFO>()`.
        let buffer_size = total.max(std::mem::size_of::<FILE_RENAME_INFO>());
        let buffer_size_u32 = u32::try_from(buffer_size).map_err(|_| FsError::TooLarge {
            limit: u64::from(u32::MAX),
            actual: Some(buffer_size as u64),
        })?;
        // 8-byte-aligned zeroed buffer sized for header + leaf name.
        let mut buf = vec![0u64; buffer_size.div_ceil(8).max(1)];
        // SAFETY: `buf` outlives the call, is writable for
        // `buffer_size` bytes, and both handles are live;
        // `RootDirectory` is the held verified destination-parent
        // handle and `FileName` (length-prefixed, not
        // NUL-terminated) is the leaf name.
        let rename_ok = unsafe {
            let info = buf.as_mut_ptr().cast::<FILE_RENAME_INFO>();
            (*info).Anonymous.ReplaceIfExists = true;
            (*info).RootDirectory = dest_parent_file.as_raw_handle().cast();
            (*info).FileNameLength = name_bytes as u32;
            let name_ptr = (info as *mut u8).add(header).cast::<u16>();
            std::ptr::copy_nonoverlapping(wide_name.as_ptr(), name_ptr, wide_name.len());
            SetFileInformationByHandle(
                src_file.as_raw_handle().cast(),
                FileRenameInfo,
                info.cast(),
                buffer_size_u32,
            ) != 0
        };
        if rename_ok {
            Ok(())
        } else {
            Err(map_io_error(io::Error::last_os_error()))
        }
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = (old_parent, old_leaf, new_parent, new_leaf);
        Err(FsError::Unsupported {
            reason: "checked rename is not supported on this platform",
        })
    }
}

/// Applies `mode` to the leaf pinned under its parent descriptor.
///
/// Checked mode never follows the leaf (`follow` is ignored): the leaf
/// is opened with `O_NOFOLLOW` and `fchmod` operates on that pinned
/// descriptor, so a leaf swapped to a symlink after authorization
/// fails with `PolicyDenied` instead of chmodding the link target.
/// When the leaf cannot be opened (for example a mode-`000` file the
/// caller owns but cannot read), it falls back to `chmodat` with
/// `AT_SYMLINK_NOFOLLOW` — still never following the leaf.
pub fn chmod_checked_nofollow(path: &Path, mode: u32, follow: bool) -> Result<(), FsError> {
    let (parent, leaf) = open_parent_dir_nofollow(path)?;
    #[cfg(unix)]
    {
        let _ = follow;
        use rustix::fd::AsFd as _;
        use rustix::fs::{AtFlags, Mode, OFlags, chmodat, fchmod, openat};
        use rustix::io::Errno;
        let mode = mode_from_bits(mode & 0o7777);
        if is_root_leaf(&leaf) {
            return fchmod(parent.as_fd(), mode).map_err(|e| map_io_error(io::Error::from(e)));
        }
        match openat(
            parent.as_fd(),
            &leaf,
            OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC,
            Mode::empty(),
        ) {
            Ok(file) => fchmod(file.as_fd(), mode).map_err(|e| map_io_error(io::Error::from(e))),
            Err(Errno::LOOP) => Err(policy_denied_unix()),
            Err(_) => {
                chmodat(parent.as_fd(), &leaf, mode, AtFlags::SYMLINK_NOFOLLOW).map_err(|e| {
                    if e == Errno::LOOP {
                        policy_denied_unix()
                    } else {
                        map_io_error(io::Error::from(e))
                    }
                })
            }
        }
    }
    #[cfg(windows)]
    {
        let _ = (parent, leaf, follow);
        // Windows has no mode bits: only the readonly attribute maps.
        // A reparse leaf is denied (never chmod its target through the
        // link); the attribute change goes through the pinned handle's
        // verified path while the parent pin denies rename sharing.
        let absolute = absolute_path(path)?;
        let _pins = win_verify_ancestors(&absolute, "fs:metadata")?;
        // Open the leaf once with write-attributes access, verify the
        // handle, and mutate through it (`FileBasicInfo`) while the
        // ancestor pins are held — never a path-based set_permissions
        // after dropping a probe pin.
        use std::os::windows::fs::OpenOptionsExt as _;
        use windows_sys::Win32::Storage::FileSystem::FILE_WRITE_ATTRIBUTES;
        let file = win_open_with(&absolute, |cmd| cmd.access_mode(FILE_WRITE_ATTRIBUTES))?;
        win_verify_opened(&file, &absolute, "fs:metadata")?;
        win_set_readonly(&file, mode & 0o222 == 0)
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = (parent, leaf, follow, mode);
        Err(FsError::Unsupported {
            reason: "checked chmod is not supported on this platform",
        })
    }
}

/// Changes ownership relative to the pinned parent (`chownat` on Unix;
/// `AT_SYMLINK_NOFOLLOW` when `follow` is false).
pub fn chown_checked_nofollow(
    path: &Path,
    uid: Option<u32>,
    gid: Option<u32>,
    follow: bool,
) -> Result<(), FsError> {
    if uid == Some(u32::MAX) || gid == Some(u32::MAX) {
        return Err(FsError::InvalidArgument {
            reason: "ownership ID out of range",
        });
    }
    let (parent, leaf) = open_parent_dir_nofollow(path)?;
    #[cfg(unix)]
    {
        // Checked mode never follows the leaf: `chownat` always carries
        // `AT_SYMLINK_NOFOLLOW` (the empty root leaf uses `fchown` on
        // the pinned root descriptor), so a swapped-in link is acted on
        // as a link — never as its target.
        let _ = follow;
        use rustix::fd::AsFd as _;
        use rustix::fs::{AtFlags, Gid, Uid, chownat, fchown};
        if is_root_leaf(&leaf) {
            return fchown(
                parent.as_fd(),
                uid.map(Uid::from_raw),
                gid.map(Gid::from_raw),
            )
            .map_err(|e| map_io_error(io::Error::from(e)));
        }
        chownat(
            parent.as_fd(),
            &leaf,
            uid.map(Uid::from_raw),
            gid.map(Gid::from_raw),
            AtFlags::SYMLINK_NOFOLLOW,
        )
        .map_err(|e| map_io_error(io::Error::from(e)))
    }
    #[cfg(windows)]
    {
        let _ = (parent, leaf, follow, uid, gid);
        Err(windows_checked_denied("fs:metadata"))
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = (parent, leaf, follow, uid, gid);
        Err(FsError::Unsupported {
            reason: "checked chown is not supported on this platform",
        })
    }
}

/// Sets access/modification times relative to the pinned parent
/// (`utimensat` on Unix; `AT_SYMLINK_NOFOLLOW` when `follow` is false).
#[allow(unsafe_code)]
pub fn utimes_checked_nofollow(
    path: &Path,
    atime_secs: f64,
    mtime_secs: f64,
    follow: bool,
) -> Result<(), FsError> {
    let atime = super::ops::system_time_from_unix_secs(atime_secs)?;
    let mtime = super::ops::system_time_from_unix_secs(mtime_secs)?;
    let (parent, leaf) = open_parent_dir_nofollow(path)?;
    #[cfg(unix)]
    {
        use rustix::fd::AsFd as _;
        use rustix::fs::{AtFlags, Timespec, Timestamps, utimensat};
        fn to_timespec(t: std::time::SystemTime) -> Timespec {
            match t.duration_since(std::time::UNIX_EPOCH) {
                Ok(d) => Timespec {
                    tv_sec: d.as_secs() as i64,
                    tv_nsec: d.subsec_nanos() as _,
                },
                Err(e) => {
                    let nanos = i128::try_from(e.duration().as_nanos()).unwrap_or(i128::MAX);
                    let total = -nanos;
                    Timespec {
                        tv_sec: total.div_euclid(1_000_000_000) as i64,
                        tv_nsec: total.rem_euclid(1_000_000_000) as _,
                    }
                }
            }
        }
        // Checked mode never follows the leaf: `utimensat` always
        // carries `AT_SYMLINK_NOFOLLOW` (the empty root leaf uses
        // `futimens` on the pinned root descriptor).
        let _ = follow;
        use rustix::fs::futimens;
        let timestamps = Timestamps {
            last_access: to_timespec(atime),
            last_modification: to_timespec(mtime),
        };
        if is_root_leaf(&leaf) {
            return futimens(parent.as_fd(), &timestamps)
                .map_err(|e| map_io_error(io::Error::from(e)));
        }
        utimensat(
            parent.as_fd(),
            &leaf,
            &timestamps,
            AtFlags::SYMLINK_NOFOLLOW,
        )
        .map_err(|e| map_io_error(io::Error::from(e)))
    }
    #[cfg(windows)]
    {
        let _ = (parent, leaf, atime_secs, mtime_secs, follow);
        // `SetFileTime` on the pinned leaf handle: a reparse leaf is
        // denied by probe before the call, so times never land on a
        // link target.
        #[allow(unsafe_code)]
        fn to_filetime(t: std::time::SystemTime) -> windows_sys::Win32::Foundation::FILETIME {
            use windows_sys::Win32::Foundation::FILETIME;
            const EPOCH_OFFSET_SECS: i128 = 11_644_473_600;
            let ticks: i128 = match t.duration_since(std::time::UNIX_EPOCH) {
                Ok(d) => {
                    (i128::try_from(d.as_secs()).unwrap_or(i128::MAX) + EPOCH_OFFSET_SECS)
                        * 10_000_000
                        + i128::from(d.subsec_nanos()) / 100
                }
                Err(e) => {
                    let nanos = i128::try_from(e.duration().as_nanos()).unwrap_or(i128::MAX);
                    EPOCH_OFFSET_SECS * 10_000_000 - (nanos / 100)
                }
            };
            let ticks = ticks.max(0) as u64;
            FILETIME {
                dwLowDateTime: ticks as u32,
                dwHighDateTime: (ticks >> 32) as u32,
            }
        }
        let absolute = absolute_path(path)?;
        let _pins = win_verify_ancestors(&absolute, "fs:metadata")?;
        let _ = win_probe_leaf(&absolute, "fs:metadata")?;
        use std::os::windows::fs::OpenOptionsExt as _;
        use std::os::windows::io::AsRawHandle as _;
        use windows_sys::Win32::Storage::FileSystem::{FILE_WRITE_ATTRIBUTES, SetFileTime};
        let file = win_open_with(&absolute, |cmd| cmd.access_mode(FILE_WRITE_ATTRIBUTES))?;
        win_verify_opened(&file, &absolute, "fs:metadata")?;
        let atime_ft = to_filetime(atime);
        let mtime_ft = to_filetime(mtime);
        // SAFETY: `file` is a live handle opened with write-attributes
        // rights; both FILETIME values outlive the call.
        let ok = unsafe {
            SetFileTime(
                file.as_raw_handle().cast(),
                std::ptr::null(),
                &raw const atime_ft,
                &raw const mtime_ft,
            )
        };
        if ok != 0 {
            Ok(())
        } else {
            Err(map_io_error(io::Error::last_os_error()))
        }
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = (parent, leaf, follow);
        Err(FsError::Unsupported {
            reason: "checked utimes is not supported on this platform",
        })
    }
}

/// Opens `path` as a directory through the pinned no-follow walk
/// (the anchored root directory for `readdir("/")`).
pub fn open_dir_checked_nofollow(path: &Path) -> Result<File, FsError> {
    open_checked_nofollow(
        path,
        &CheckedOpenOptions {
            read: true,
            directory: true,
            ..CheckedOpenOptions::default()
        },
    )
}

/// Lists one directory from its pinned descriptor (`Dir::read_from`
/// on Unix; the verified no-follow handle listing on Windows), sorted
/// by name. No path-based
/// re-open of the directory or its children happens after the pinned
/// open.
pub fn read_dir_checked_nofollow(path: &Path) -> Result<Vec<DirEntry>, FsError> {
    #[cfg(unix)]
    {
        let dir = open_dir_checked_nofollow(path)?;
        read_dir_pinned_entries(&dir)
    }
    #[cfg(windows)]
    {
        // Ancestor pins verified first; `readdir_nofollow_handle` then
        // opens the directory itself with
        // OPEN_REPARSE_POINT|BACKUP_SEMANTICS, rejects reparse/non-dir
        // handles, and classifies children from the handle's own
        // `FILE_FULL_DIR_INFO` attributes (no per-child path re-open).
        let absolute = absolute_path(path)?;
        let _pins = win_verify_ancestors(&absolute, "fs:list")?;
        match win_probe_leaf(&absolute, "fs:list")? {
            Some(meta) if meta.is_dir() => {}
            Some(_) => {
                return Err(FsError::InvalidPath {
                    reason: "refusing to enumerate a non-directory or reparse point",
                    source: None,
                });
            }
            None => {
                return Err(FsError::NotFound {
                    source: io::Error::from(io::ErrorKind::NotFound),
                });
            }
        }
        // Hold a verified directory leaf pin across the listing so the
        // directory name cannot be swapped mid-enumeration; the
        // listing handle itself opens with WIN_SHARE (see ops).
        let _leaf_pin = win_pin_dir(&absolute)?;
        win_verify_opened(&_leaf_pin, &absolute, "fs:list")?;
        let listing = super::ops::readdir_nofollow_handle(
            &absolute,
            None,
            None,
            super::MAX_READDIR_ENTRIES,
            usize::MAX,
        )?;
        Ok(listing
            .children
            .into_iter()
            .map(|child| DirEntry {
                name: child.name,
                is_file: child.is_file,
                is_directory: child.is_dir,
                is_symlink: child.is_reparse,
            })
            .collect())
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = path;
        Err(FsError::Unsupported {
            reason: "checked directory read is not supported on this platform",
        })
    }
}

/// Lists the entries of an already-pinned directory descriptor.
#[cfg(unix)]
fn read_dir_pinned_entries(dir: &File) -> Result<Vec<DirEntry>, FsError> {
    use rustix::fd::AsFd as _;
    use rustix::fs::{AtFlags, Dir, FileType, statat};
    use std::os::unix::ffi::OsStrExt as _;
    let mut entries = Vec::new();
    for item in Dir::read_from(dir.as_fd()).map_err(|e| map_io_error(io::Error::from(e)))? {
        let item = item.map_err(|e| map_io_error(io::Error::from(e)))?;
        let name_bytes = item.file_name().to_bytes();
        if matches!(name_bytes, b"." | b"..") {
            continue;
        }
        if entries.len() >= super::MAX_READDIR_ENTRIES {
            return Err(FsError::TooLarge {
                limit: super::MAX_READDIR_ENTRIES as u64,
                actual: None,
            });
        }
        let name = std::ffi::OsStr::from_bytes(name_bytes)
            .to_str()
            .ok_or(FsError::InvalidUtf8 {
                reason: "entry name is not UTF-8",
            })?
            .to_owned();
        let (is_file, is_directory, is_symlink) = match item.file_type() {
            FileType::RegularFile => (true, false, false),
            FileType::Directory => (false, true, false),
            FileType::Symlink => (false, false, true),
            FileType::Unknown => {
                let st = statat(
                    dir.as_fd(),
                    std::ffi::OsStr::from_bytes(name_bytes),
                    AtFlags::SYMLINK_NOFOLLOW,
                )
                .map_err(|e| map_io_error(io::Error::from(e)))?;
                let kind = FileType::from_raw_mode(st.st_mode);
                (
                    kind == FileType::RegularFile,
                    kind == FileType::Directory,
                    kind == FileType::Symlink,
                )
            }
            _ => (false, false, false),
        };
        entries.push(DirEntry {
            name,
            is_file,
            is_directory,
            is_symlink,
        });
    }
    entries.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(entries)
}

/// Recursively lists `path` through pinned descriptors, descending
/// only via `openat(parent, child, O_DIRECTORY | O_NOFOLLOW)` and
/// never following a symlink. Children are filtered by the caller
/// (checked-mode dispatch) before disclosure.
pub fn read_dir_recursive_checked_nofollow(path: &Path) -> Result<Vec<RecursiveDirEntry>, FsError> {
    validate_path(path)?;
    #[cfg(unix)]
    {
        let root = open_dir_checked_nofollow(path)?;
        let root_display = absolute_path(path)?.to_string_lossy().into_owned();
        let mut out = Vec::new();
        let mut remaining = super::MAX_READDIR_ENTRIES;
        walk_recursive_unix(&root, &root_display, "", 0, &mut remaining, &mut out)?;
        Ok(out)
    }
    #[cfg(windows)]
    {
        // Each level re-verifies its ancestor chain and lists from a
        // no-follow handle; symlink/reparse children are recorded but
        // never descended into.
        let root_display = absolute_path(path)?.to_string_lossy().into_owned();
        let mut out = Vec::new();
        let mut remaining = super::MAX_READDIR_ENTRIES;
        walk_recursive_windows(
            &absolute_path(path)?,
            &root_display,
            "",
            0,
            &mut remaining,
            &mut out,
        )?;
        Ok(out)
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = path;
        Err(FsError::Unsupported {
            reason: "checked recursive directory read is not supported on this platform",
        })
    }
}

/// Windows recursive walk (see [`read_dir_recursive_checked_nofollow`]).
#[cfg(windows)]
fn walk_recursive_windows(
    dir: &Path,
    parent_display: &str,
    rel_parent: &str,
    depth: usize,
    remaining: &mut usize,
    out: &mut Vec<RecursiveDirEntry>,
) -> Result<(), FsError> {
    if depth > super::MAX_READDIR_DEPTH {
        return Err(FsError::InvalidArgument {
            reason: "readdir recursive exceeded maximum directory depth",
        });
    }
    for entry in read_dir_checked_nofollow(dir)? {
        if *remaining == 0 {
            return Err(FsError::InvalidArgument {
                reason: "readdir recursive exceeded maximum entry count",
            });
        }
        *remaining -= 1;
        let relative_path = join_display(rel_parent, &entry.name);
        out.push(RecursiveDirEntry {
            name: entry.name.clone(),
            relative_path: relative_path.clone(),
            parent_path: parent_display.to_owned(),
            is_file: entry.is_file,
            is_directory: entry.is_directory,
            is_symlink: entry.is_symlink,
        });
        if entry.is_directory && !entry.is_symlink {
            let child = dir.join(&entry.name);
            let child_parent = join_display(parent_display, &entry.name);
            walk_recursive_windows(
                &child,
                &child_parent,
                &relative_path,
                depth + 1,
                remaining,
                out,
            )?;
        }
    }
    Ok(())
}

/// Unix recursive walk over pinned descriptors (see
/// [`read_dir_recursive_checked_nofollow`]).
#[cfg(unix)]
fn walk_recursive_unix(
    dir: &File,
    parent_display: &str,
    rel_parent: &str,
    depth: usize,
    remaining: &mut usize,
    out: &mut Vec<RecursiveDirEntry>,
) -> Result<(), FsError> {
    use rustix::fd::AsFd as _;
    use rustix::fs::{Mode, OFlags, openat};
    if depth > super::MAX_READDIR_DEPTH {
        return Err(FsError::InvalidArgument {
            reason: "readdir recursive exceeded maximum directory depth",
        });
    }
    for entry in read_dir_pinned_entries(dir)? {
        if *remaining == 0 {
            return Err(FsError::InvalidArgument {
                reason: "readdir recursive exceeded maximum entry count",
            });
        }
        *remaining -= 1;
        let relative_path = join_display(rel_parent, &entry.name);
        out.push(RecursiveDirEntry {
            name: entry.name.clone(),
            relative_path: relative_path.clone(),
            parent_path: parent_display.to_owned(),
            is_file: entry.is_file,
            is_directory: entry.is_directory,
            is_symlink: entry.is_symlink,
        });
        if entry.is_directory && !entry.is_symlink {
            let child = openat(
                dir.as_fd(),
                entry.name.as_str(),
                OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
                Mode::empty(),
            )
            .map_err(|e| map_io_error(io::Error::from(e)))?;
            let child_parent = join_display(parent_display, &entry.name);
            walk_recursive_unix(
                &File::from(child),
                &child_parent,
                &relative_path,
                depth + 1,
                remaining,
                out,
            )?;
        }
    }
    Ok(())
}

/// Creates a directory at `path` relative to pinned parents
/// (`mkdirat` per component on Unix). With `recursive`, missing
/// components are created one pinned level at a time and an existing
/// real directory (never a symlink) satisfies the component.
pub fn mkdir_checked_nofollow(
    path: &Path,
    recursive: bool,
    mode: Option<u32>,
) -> Result<(), FsError> {
    validate_path(path)?;
    let mode_bits = mode.unwrap_or(0o777) & 0o7777;
    #[cfg(unix)]
    {
        use rustix::fd::AsFd as _;
        use rustix::fs::{Mode, OFlags, mkdirat, openat};
        use rustix::io::Errno;
        let components = anchored_components(path)?;
        if components.is_empty() {
            return if recursive {
                Ok(())
            } else {
                Err(FsError::AlreadyExists {
                    source: io::Error::from(io::ErrorKind::AlreadyExists),
                })
            };
        }
        if !recursive {
            let (parent, leaf) = open_parent_dir_nofollow(path)?;
            let _gate = super::creation_gate();
            return mkdirat(parent.as_fd(), &leaf, mode_from_bits(mode_bits))
                .map_err(|e| map_io_error(io::Error::from(e)));
        }
        let mut dir = open_dir_chain(&[])?;
        for part in &components {
            let created = {
                let _gate = super::creation_gate();
                mkdirat(dir.as_fd(), part, mode_from_bits(mode_bits))
            };
            match created {
                Ok(()) => {}
                Err(Errno::EXIST) => {}
                Err(e) => return Err(map_io_error(io::Error::from(e))),
            }
            let next = openat(
                dir.as_fd(),
                part,
                OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
                Mode::empty(),
            )
            .map_err(|e| map_io_error(io::Error::from(e)))?;
            dir = File::from(next);
        }
        Ok(())
    }
    #[cfg(windows)]
    {
        let _ = mode_bits;
        // Each existing component is pin-verified (never a reparse
        // point) level by level; a missing component is created only
        // after its parent chain verified, then itself pin-verified.
        let absolute = absolute_path(path)?;
        let mut prefixes: Vec<&Path> = absolute.ancestors().collect();
        prefixes.reverse();
        if !recursive {
            // Only the full path may be missing; every ancestor must
            // already exist as a verified directory.
            let _pins = win_verify_ancestors(&absolute, "fs:write")?;
            match win_probe_leaf(&absolute, "fs:write")? {
                Some(_) => {
                    return Err(FsError::AlreadyExists {
                        source: io::Error::from(io::ErrorKind::AlreadyExists),
                    });
                }
                None => {
                    let _gate = super::creation_gate();
                    std::fs::create_dir(&absolute).map_err(map_io_error)?;
                    let _ = win_probe_leaf(&absolute, "fs:write")?;
                    Ok(())
                }
            }
        } else {
            // Verified pins for every level are RETAINED in `pins`
            // for the whole walk, so an ancestor-to-junction swap
            // mid-walk cannot redirect a later `create_dir`.
            let mut pins: Vec<File> = Vec::new();
            for prefix in prefixes {
                match win_pin_dir(prefix) {
                    Ok(file) => {
                        win_verify_opened(&file, prefix, "fs:write")?;
                        let meta = file.metadata().map_err(map_io_error)?;
                        if !meta.is_dir() {
                            return Err(FsError::NotADirectory {
                                source: io::Error::from(io::ErrorKind::NotADirectory),
                            });
                        }
                        pins.push(file);
                    }
                    Err(error) if error.code() == crate::fs::FsErrorCode::NotFound => {
                        let _gate = super::creation_gate();
                        match std::fs::create_dir(prefix) {
                            Ok(()) => {}
                            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
                            Err(e) => return Err(map_io_error(e)),
                        }
                        let file = win_pin_dir(prefix)?;
                        win_verify_opened(&file, prefix, "fs:write")?;
                        pins.push(file);
                    }
                    Err(error) => return Err(error),
                }
            }
            let _ = &pins;
            Ok(())
        }
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = (recursive, mode_bits);
        Err(FsError::Unsupported {
            reason: "checked mkdir is not supported on this platform",
        })
    }
}

/// Removes `path` relative to its pinned parent. Recursive removal
/// walks pinned directory descriptors (`openat(O_DIRECTORY |
/// O_NOFOLLOW)`) and `unlinkat`s each child from its pinned parent —
/// symlinks are unlinked as links, never followed.
pub fn remove_checked_nofollow(path: &Path, options: RemoveOptions) -> Result<(), FsError> {
    let mut authorize = noop_authorize;
    remove_checked_nofollow_authorized(path, options, &mut authorize)
}

/// [`remove_checked_nofollow`] with the caller's permission predicate
/// invoked for every entry during the pinned traversal itself.
pub fn remove_checked_nofollow_authorized(
    path: &Path,
    options: RemoveOptions,
    authorize: CheckedAuthorize<'_>,
) -> Result<(), FsError> {
    validate_path(path)?;
    #[cfg(unix)]
    {
        let (parent, leaf) = open_parent_dir_nofollow(path)?;
        if is_root_leaf(&leaf) {
            return Err(FsError::InvalidPath {
                reason: "the filesystem root cannot be removed",
                source: None,
            });
        }
        remove_at_authorized(
            &parent,
            Path::new(&leaf),
            options.recursive,
            0,
            path,
            authorize,
        )
    }
    #[cfg(windows)]
    {
        let absolute = absolute_path(path)?;
        if absolute
            .ancestors()
            .last()
            .is_some_and(|root| absolute == root)
        {
            return Err(FsError::InvalidPath {
                reason: "the filesystem root cannot be removed",
                source: None,
            });
        }
        let _pins = win_verify_ancestors(&absolute, "fs:remove")?;
        win_remove_at(&absolute, options.recursive, 0, authorize)
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = (options, authorize);
        Err(FsError::Unsupported {
            reason: "checked remove is not supported on this platform",
        })
    }
}

/// Windows recursive removal: each entry is pin-probed (reparse
/// leaves are removed as themselves, never followed), authorized
/// during the traversal before removal, and children are listed only
/// from verified no-follow directory handles.
#[cfg(windows)]
fn win_remove_at(
    path: &Path,
    recursive: bool,
    depth: usize,
    authorize: CheckedAuthorize<'_>,
) -> Result<(), FsError> {
    use std::os::windows::fs::OpenOptionsExt as _;
    let absolute = absolute_path(path)?;
    // Ancestor pins are verified (and held) by this call itself:
    // deletion must never act through a swapped ancestor chain
    // (P6-04a/Rev #2).
    let _pins = win_verify_ancestors(&absolute, "fs:remove")?;
    // Probe the leaf with an attribute-only pin first — no
    // delete-access handle is held while children are listed and
    // removed (a DELETE handle without delete-sharing conflicts
    // with the listing/child handles).
    let (is_reparse, is_directory, probe_identity) = {
        let file = win_pin(&absolute)?;
        let meta = file.metadata().map_err(map_io_error)?;
        let is_reparse = super::ops::is_symlink_or_reparse(&meta);
        if !is_reparse {
            win_verify_opened(&file, &absolute, "fs:remove")?;
        } else {
            win_verify_reparse_leaf(&file, &absolute, "fs:remove")?;
        }
        (
            is_reparse,
            meta.is_dir() && !is_reparse,
            super::ops::windows_file_identity(&file),
        )
    };
    authorize(path, CheckedFsVerb::Remove, is_directory)?;
    // Fail closed before recursively deleting any children when the
    // probed identity is missing or carries no file index: without a
    // verified identity the later reopen check cannot prove the leaf
    // being deleted is the probed/authorized one, so no child may be
    // removed on the strength of an unverifiable probe.
    if probe_identity.is_none_or(|identity| identity.1 == 0) {
        return Err(FsError::PolicyDenied { verb: "fs:remove" });
    }
    if is_directory && recursive {
        if depth >= super::MAX_CP_DEPTH {
            return Err(FsError::InvalidArgument {
                reason: "directory removal exceeded maximum depth",
            });
        }
        // List through the verified no-follow handle listing (which
        // verifies the final path of its own handle), remove the
        // children, and let that listing handle drop before the
        // leaf itself is opened for deletion below.
        let children = read_dir_checked_nofollow(&absolute)?;
        for entry in children {
            win_remove_at(&absolute.join(&entry.name), true, depth + 1, authorize)?;
        }
    }
    // Only now open the leaf with DELETE access, verify the opened
    // handle, and delete through the handle itself
    // (`FileDispositionInfo`) — never by pathname re-resolution.
    let file = win_open_with(&absolute, |cmd| {
        cmd.access_mode(0x0001_0000 | 0x0000_0080) // DELETE | FILE_READ_ATTRIBUTES
    })?;
    // Re-inspect the reopened DELETE handle itself (P6-04a): the
    // probe verdict is stale by now (children were listed/removed in
    // between), so a reparse→hardlink swap must not skip the
    // multi-link rejection, and an identity change must not delete a
    // different file than the one probed/authorized.
    let fresh_meta = file.metadata().map_err(map_io_error)?;
    let fresh_is_reparse = super::ops::is_symlink_or_reparse(&fresh_meta);
    // Fail closed when either identity query fails or the
    // filesystem supplies no file index (zero): without a verified
    // identity match the reopened handle may be a different file
    // than the probed/authorized one.
    let (Some(probe), Some(fresh)) = (probe_identity, super::ops::windows_file_identity(&file))
    else {
        return Err(FsError::PolicyDenied { verb: "fs:remove" });
    };
    if probe.1 == 0 || fresh.1 == 0 || probe != fresh {
        return Err(FsError::PolicyDenied { verb: "fs:remove" });
    }
    if !fresh_is_reparse {
        win_verify_opened(&file, &absolute, "fs:remove")?;
        win_reject_multi_link(&file, "fs:remove")?;
    } else if !is_reparse {
        // Regular file swapped for a reparse point after the probe:
        // refuse rather than deleting whichever object now sits at
        // the path.
        return Err(FsError::PolicyDenied { verb: "fs:remove" });
    } else {
        win_verify_reparse_leaf(&file, &absolute, "fs:remove")?;
    }
    win_delete_handle(&file)
}

/// Recursive pinned removal under `parent` (Unix), authorizing every
/// entry with `authorize` during the traversal before it is removed.
/// `display_path` is the full authorized path of `name` under `parent`.
#[cfg(unix)]
fn remove_at_authorized(
    parent: &File,
    name: &Path,
    recursive: bool,
    depth: usize,
    display_path: &Path,
    authorize: CheckedAuthorize<'_>,
) -> Result<(), FsError> {
    use rustix::fd::AsFd as _;
    use rustix::fs::{AtFlags, Dir, FileType, Mode, OFlags, fstat, openat, statat, unlinkat};
    use std::os::unix::ffi::OsStrExt as _;
    let expected = statat(parent.as_fd(), name, AtFlags::SYMLINK_NOFOLLOW)
        .map_err(|e| map_io_error(io::Error::from(e)))?;
    let is_directory = FileType::from_raw_mode(expected.st_mode) == FileType::Directory;
    authorize(display_path, CheckedFsVerb::Remove, is_directory)?;
    if !is_directory {
        // `unlinkat` never follows a terminal link.
        return unlinkat(parent.as_fd(), name, AtFlags::empty())
            .map_err(|e| map_io_error(io::Error::from(e)));
    }
    if !recursive {
        return unlinkat(parent.as_fd(), name, AtFlags::REMOVEDIR)
            .map_err(|e| map_io_error(io::Error::from(e)));
    }
    if depth >= super::MAX_CP_DEPTH {
        return Err(FsError::InvalidArgument {
            reason: "directory removal exceeded maximum depth",
        });
    }
    let dir = File::from(
        openat(
            parent.as_fd(),
            name,
            OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
            Mode::empty(),
        )
        .map_err(|e| map_io_error(io::Error::from(e)))?,
    );
    let opened = fstat(dir.as_fd()).map_err(|e| map_io_error(io::Error::from(e)))?;
    if opened.st_dev != expected.st_dev || opened.st_ino != expected.st_ino {
        return Err(FsError::InvalidPath {
            reason: "directory entry changed during operation",
            source: None,
        });
    }
    for item in Dir::read_from(dir.as_fd()).map_err(|e| map_io_error(io::Error::from(e)))? {
        let item = item.map_err(|e| map_io_error(io::Error::from(e)))?;
        let name_bytes = item.file_name().to_bytes();
        if matches!(name_bytes, b"." | b"..") {
            continue;
        }
        let child = Path::new(std::ffi::OsStr::from_bytes(name_bytes));
        let child_display = display_path.join(child);
        remove_at_authorized(&dir, child, true, depth + 1, &child_display, authorize)?;
    }
    let current = statat(parent.as_fd(), name, AtFlags::SYMLINK_NOFOLLOW)
        .map_err(|e| map_io_error(io::Error::from(e)))?;
    if current.st_dev != expected.st_dev || current.st_ino != expected.st_ino {
        return Err(FsError::InvalidPath {
            reason: "directory entry changed during operation",
            source: None,
        });
    }
    unlinkat(parent.as_fd(), name, AtFlags::REMOVEDIR).map_err(|e| map_io_error(io::Error::from(e)))
}

/// Truncates (or extends) the pinned leaf via `ftruncate` on an
/// `O_NOFOLLOW` descriptor.
pub fn truncate_checked_nofollow(path: &Path, len: u64) -> Result<(), FsError> {
    let file = open_checked_nofollow(
        path,
        &CheckedOpenOptions {
            write: true,
            nonblock: cfg!(unix),
            ..CheckedOpenOptions::default()
        },
    )?;
    file.set_len(len).map_err(map_io_error)
}

/// Reads a symlink target relative to its pinned parent (`readlinkat`
/// on Unix; the pin-verified link on Windows).
pub fn readlink_checked_nofollow(path: &Path) -> Result<PathBuf, FsError> {
    validate_path(path)?;
    #[cfg(unix)]
    {
        use rustix::fd::AsFd as _;
        use std::os::unix::ffi::OsStringExt as _;
        let (parent, leaf) = open_parent_dir_nofollow(path)?;
        if is_root_leaf(&leaf) {
            return Err(FsError::InvalidPath {
                reason: "the filesystem root is not a symbolic link",
                source: None,
            });
        }
        let target = rustix::fs::readlinkat(parent.as_fd(), &leaf, Vec::new())
            .map_err(|e| map_io_error(io::Error::from(e)))?;
        Ok(PathBuf::from(std::ffi::OsString::from_vec(
            target.into_bytes(),
        )))
    }
    #[cfg(windows)]
    {
        // Ancestors pin-verified; the leaf pin must itself be a reparse
        // point, and `read_link` reads the link's own stored target
        // (it never dereferences to the target's contents).
        let absolute = absolute_path(path)?;
        let _pins = win_verify_ancestors(&absolute, "fs:read")?;
        let meta = {
            let file = win_pin(&absolute)?;
            file.metadata().map_err(map_io_error)?
        };
        if !super::ops::is_symlink_or_reparse(&meta) {
            return Err(FsError::InvalidPath {
                reason: "path is not a symbolic link",
                source: None,
            });
        }
        std::fs::read_link(&absolute).map_err(map_io_error)
    }
    #[cfg(not(any(unix, windows)))]
    {
        Err(FsError::Unsupported {
            reason: "checked readlink is not supported on this platform",
        })
    }
}

/// Copies a regular file with both ends pinned: the source through
/// [`open_checked_nofollow`], the destination through `openat` on its
/// pinned parent with `O_NOFOLLOW` (a destination symlink is refused,
/// never followed).
pub fn copy_file_checked_nofollow(
    source: &Path,
    destination: &Path,
    options: super::types::CopyOptions,
) -> Result<(), FsError> {
    validate_path(source)?;
    validate_path(destination)?;
    let src = open_checked_nofollow(
        source,
        &CheckedOpenOptions {
            read: true,
            nonblock: cfg!(unix),
            ..CheckedOpenOptions::default()
        },
    )?;
    let src_meta = src.metadata().map_err(map_io_error)?;
    if src_meta.is_dir() {
        return Err(FsError::IsADirectory {
            source: io::Error::from(io::ErrorKind::IsADirectory),
        });
    }
    if !src_meta.file_type().is_file() {
        return Err(FsError::InvalidArgument {
            reason: "copy_file only supports regular files",
        });
    }
    // Same-file guard before any truncation.
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt as _;
        if let Ok(dst_info) = stat_checked_nofollow(destination, false)
            && dst_info.dev == src_meta.dev()
            && dst_info.ino == src_meta.ino()
        {
            return Err(FsError::InvalidArgument {
                reason: "copy onto same file",
            });
        }
    }
    #[cfg(unix)]
    {
        use rustix::fd::AsFd as _;
        use rustix::fs::{FileType, OFlags, fstat, openat};
        use rustix::io::Errno;
        use std::os::unix::fs::{MetadataExt as _, PermissionsExt as _};
        let (parent, leaf) = open_parent_dir_nofollow(destination)?;
        if is_root_leaf(&leaf) {
            return Err(FsError::IsADirectory {
                source: io::Error::from(io::ErrorKind::IsADirectory),
            });
        }
        // Open the destination WITHOUT `O_TRUNC` (and non-blocking, so
        // a destination swapped to a FIFO fails instead of hanging):
        // truncation happens only after both opened handles are
        // fstat-verified to be different regular files.
        let mut flags =
            OFlags::WRONLY | OFlags::CREATE | OFlags::NOFOLLOW | OFlags::CLOEXEC | OFlags::NONBLOCK;
        if !options.overwrite {
            flags |= OFlags::EXCL;
        }
        let mode = mode_from_bits(((src_meta.mode() & 0o777) | 0o200) & 0o7777);
        let dst = {
            let _gate = super::creation_gate();
            openat(parent.as_fd(), &leaf, flags, mode)
        }
        .map_err(|e| {
            if e == Errno::LOOP {
                FsError::InvalidPath {
                    reason: "copy_file destination must not be a symbolic link",
                    source: Some(io::Error::from(e)),
                }
            } else {
                map_io_error(io::Error::from(e))
            }
        })?;
        let mut dst_file = File::from(dst);
        let src_st = fstat(src.as_fd()).map_err(|e| map_io_error(io::Error::from(e)))?;
        let dst_st = fstat(dst_file.as_fd()).map_err(|e| map_io_error(io::Error::from(e)))?;
        if src_st.st_dev == dst_st.st_dev && src_st.st_ino == dst_st.st_ino {
            return Err(FsError::InvalidArgument {
                reason: "copy onto same file",
            });
        }
        if FileType::from_raw_mode(dst_st.st_mode) != FileType::RegularFile {
            return Err(FsError::InvalidArgument {
                reason: "copy_file destination must be a regular file",
            });
        }
        if options.overwrite {
            dst_file.set_len(0).map_err(map_io_error)?;
        }
        let mut src = src;
        std::io::copy(&mut src, &mut dst_file).map_err(map_io_error)?;
        dst_file
            .set_permissions(std::fs::Permissions::from_mode(src_meta.mode() & 0o777))
            .map_err(map_io_error)?;
        Ok(())
    }
    #[cfg(windows)]
    {
        // Both ends go through the checked open (reparse-proof): the
        // destination is opened without truncation first, identity
        // (volume+file index) is compared against the source handle,
        // and only then truncated and written.
        let mut dst_file = open_checked_nofollow(
            destination,
            &CheckedOpenOptions {
                write: true,
                create: true,
                create_new: !options.overwrite,
                ..CheckedOpenOptions::default()
            },
        )?;
        let dst_meta = dst_file.metadata().map_err(map_io_error)?;
        if !dst_meta.file_type().is_file() {
            return Err(FsError::InvalidArgument {
                reason: "copy_file destination must be a regular file",
            });
        }
        if super::ops::windows_file_identity(&dst_file).is_some_and(|identity| {
            identity.1 != 0 && Some(identity) == super::ops::windows_file_identity(&src)
        }) {
            return Err(FsError::InvalidArgument {
                reason: "copy onto same file",
            });
        }
        if options.overwrite {
            dst_file.set_len(0).map_err(map_io_error)?;
        }
        let mut src = src;
        std::io::copy(&mut src, &mut dst_file).map_err(map_io_error)?;
        Ok(())
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = (src, options);
        Err(FsError::Unsupported {
            reason: "checked copy_file is not supported on this platform",
        })
    }
}

/// Copies a file tree with every level pinned to its parent
/// descriptor (see `copy_entry_checked_nofollow_at`).
pub fn copy_entry_checked_nofollow(
    source: &Path,
    destination: &Path,
    options: super::parity::CopyTreeOptions,
) -> Result<(), FsError> {
    let mut authorize = noop_authorize;
    copy_entry_checked_nofollow_authorized(source, destination, options, &mut authorize)
}

/// [`copy_entry_checked_nofollow`] with the caller's permission
/// predicate invoked for every source/destination entry during the
/// pinned traversal itself.
pub fn copy_entry_checked_nofollow_authorized(
    source: &Path,
    destination: &Path,
    options: super::parity::CopyTreeOptions,
    authorize: CheckedAuthorize<'_>,
) -> Result<(), FsError> {
    validate_path(source)?;
    validate_path(destination)?;
    #[cfg(unix)]
    {
        // Refuse copying a directory into itself or a descendant.
        let src_info = stat_checked_nofollow(source, false)?;
        if src_info.is_directory {
            let src_abs = absolute_path(source)?;
            let dst_abs = absolute_path(destination)?;
            if dst_abs.starts_with(&src_abs) {
                return Err(FsError::SubdirectoryMove);
            }
        }
        let (src_parent, src_leaf) = open_parent_dir_nofollow(source)?;
        let (dst_parent, dst_leaf) = open_parent_dir_nofollow(destination)?;
        if is_root_leaf(&dst_leaf) {
            return Err(FsError::InvalidPath {
                reason: "copy destination is the filesystem root",
                source: None,
            });
        }
        let mut remaining = super::MAX_CP_ENTRIES;
        copy_entry_checked_nofollow_at(
            &src_parent,
            Path::new(&src_leaf),
            source,
            &dst_parent,
            Path::new(&dst_leaf),
            destination,
            &options,
            0,
            &mut remaining,
            authorize,
        )
    }
    #[cfg(windows)]
    {
        let src_info = stat_checked_nofollow(source, false)?;
        if src_info.is_directory {
            let src_abs = absolute_path(source)?;
            let dst_abs = absolute_path(destination)?;
            if win_path_starts_with_ci(&dst_abs, &src_abs) {
                return Err(FsError::SubdirectoryMove);
            }
        }
        let mut remaining = super::MAX_CP_ENTRIES;
        win_copy_entry_at(source, destination, &options, 0, &mut remaining, authorize)
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = (options, authorize);
        Err(FsError::Unsupported {
            reason: "checked tree copy is not supported on this platform",
        })
    }
}

/// Captures access/modification timestamps from `src` through a
/// verified attribute pin (Rev #7). Callers capture BEFORE reading
/// the source contents (or enumerating a source directory), so the
/// stamps describe the verified source handle rather than whatever
/// sits at the path after the read.
#[cfg(windows)]
fn win_capture_timestamps(src: &Path) -> Result<std::fs::FileTimes, FsError> {
    let src_file = win_pin(src)?;
    let src_meta = src_file.metadata().map_err(map_io_error)?;
    if !super::ops::is_symlink_or_reparse(&src_meta) {
        win_verify_opened(&src_file, src, "fs:read")?;
    }
    Ok(std::fs::FileTimes::new()
        .set_accessed(src_meta.accessed().map_err(map_io_error)?)
        .set_modified(src_meta.modified().map_err(map_io_error)?))
}

/// Applies previously captured timestamps onto the already-copied
/// `dst` on its opened destination handle (Rev #7): the destination
/// handle is opened with write-attributes access, verified against
/// its final path, and stamped via `File::set_times` (`SetFileTime`)
/// while ancestor pins are held.
#[cfg(windows)]
fn win_apply_timestamps(dst: &Path, times: std::fs::FileTimes) -> Result<(), FsError> {
    use std::os::windows::fs::OpenOptionsExt as _;
    use windows_sys::Win32::Storage::FileSystem::{FILE_READ_ATTRIBUTES, FILE_WRITE_ATTRIBUTES};
    let dst_abs = absolute_path(dst)?;
    let _pins = win_verify_ancestors(&dst_abs, "fs:write")?;
    let dst_file = win_open_with(&dst_abs, |cmd| {
        cmd.access_mode(FILE_WRITE_ATTRIBUTES | FILE_READ_ATTRIBUTES)
    })?;
    win_verify_opened(&dst_file, &dst_abs, "fs:write")?;
    dst_file.set_times(times).map_err(map_io_error)
}

/// Windows tree-copy step: every entry is stat-probed through its
/// verified ancestor chain and authorized (source `Read`, destination
/// `Write`) during the traversal before it is acted on; directories
/// merge level by level, files copy through checked opens, and
/// reparse sources fail closed in the checked open.
#[cfg(windows)]
fn win_copy_entry_at(
    source: &Path,
    destination: &Path,
    options: &super::parity::CopyTreeOptions,
    depth: usize,
    remaining: &mut usize,
    authorize: CheckedAuthorize<'_>,
) -> Result<(), FsError> {
    if depth > super::MAX_CP_DEPTH || *remaining == 0 {
        return Err(FsError::TooLarge {
            limit: super::MAX_CP_ENTRIES as u64,
            actual: None,
        });
    }
    *remaining -= 1;
    let src_info = stat_checked_nofollow(source, false)?;
    authorize(source, CheckedFsVerb::Read, src_info.is_directory)?;
    if src_info.is_directory && !src_info.is_symlink {
        authorize(destination, CheckedFsVerb::Write, true)?;
        match stat_checked_nofollow(destination, false) {
            Ok(dst_info) if dst_info.is_directory && !dst_info.is_symlink => {}
            Ok(_) if options.overwrite => {
                return Err(FsError::InvalidArgument {
                    reason: "copy destination exists and is not a directory",
                });
            }
            Ok(_) => {
                return Err(FsError::AlreadyExists {
                    source: io::Error::from(io::ErrorKind::AlreadyExists),
                });
            }
            Err(error) if error.code() == crate::fs::FsErrorCode::NotFound => {
                mkdir_checked_nofollow(destination, false, None)?;
            }
            Err(error) => return Err(error),
        }
        // Enumeration needs `fs:list` on the source directory —
        // `fs:read` alone does not authorize listing (Rev #2,
        // matching the Unix tree-copy step).
        authorize(source, CheckedFsVerb::List, true)?;
        // Capture dir stamps before enumerating/reading contents.
        let src_times = if options.preserve_timestamps {
            Some(win_capture_timestamps(source)?)
        } else {
            None
        };
        for entry in read_dir_checked_nofollow(source)? {
            win_copy_entry_at(
                &source.join(&entry.name),
                &destination.join(&entry.name),
                options,
                depth + 1,
                remaining,
                authorize,
            )?;
        }
        if let Some(times) = src_times {
            win_apply_timestamps(destination, times)?;
        }
        return Ok(());
    }
    if !src_info.is_file {
        return Err(FsError::InvalidArgument {
            reason: "copy_entry only supports regular files and directories",
        });
    }
    authorize(destination, CheckedFsVerb::Write, false)?;
    // Capture stamps from the verified source handle BEFORE reading
    // its contents via `copy_file_checked_nofollow`.
    let src_times = if options.preserve_timestamps {
        Some(win_capture_timestamps(source)?)
    } else {
        None
    };
    copy_file_checked_nofollow(
        source,
        destination,
        super::types::CopyOptions {
            overwrite: options.overwrite,
        },
    )?;
    if let Some(times) = src_times {
        win_apply_timestamps(destination, times)?;
    }
    Ok(())
}

/// One pinned tree-copy step (Unix): `lstat` the source leaf under
/// its pinned parent, open it `O_NOFOLLOW`, verify identity, then
/// create the destination leaf under its pinned parent.
#[cfg(unix)]
#[allow(clippy::too_many_arguments)]
fn copy_entry_checked_nofollow_at(
    src_parent: &File,
    src_name: &Path,
    src_display: &Path,
    dst_parent: &File,
    dst_name: &Path,
    dst_display: &Path,
    options: &super::parity::CopyTreeOptions,
    depth: usize,
    remaining: &mut usize,
    authorize: CheckedAuthorize<'_>,
) -> Result<(), FsError> {
    use rustix::fd::AsFd as _;
    use rustix::fs::{AtFlags, FileType, Mode, OFlags, fstat, mkdirat, openat, statat};
    use rustix::io::Errno;
    use std::os::unix::fs::{MetadataExt as _, PermissionsExt as _};
    if depth > super::MAX_CP_DEPTH || *remaining == 0 {
        return Err(FsError::TooLarge {
            limit: super::MAX_CP_ENTRIES as u64,
            actual: None,
        });
    }
    *remaining -= 1;
    let src_root = src_name.as_os_str().is_empty();
    let expected = if src_root {
        fstat(src_parent.as_fd()).map_err(|e| map_io_error(io::Error::from(e)))?
    } else {
        statat(src_parent.as_fd(), src_name, AtFlags::SYMLINK_NOFOLLOW)
            .map_err(|e| map_io_error(io::Error::from(e)))?
    };
    let kind = FileType::from_raw_mode(expected.st_mode);
    let dst_existing = match statat(dst_parent.as_fd(), dst_name, AtFlags::SYMLINK_NOFOLLOW) {
        Ok(st) => Some(st),
        Err(Errno::NOENT) => None,
        Err(e) => return Err(map_io_error(io::Error::from(e))),
    };
    let verify_same = |opened: &rustix::fs::Stat| -> Result<(), FsError> {
        if opened.st_dev == expected.st_dev && opened.st_ino == expected.st_ino {
            Ok(())
        } else {
            Err(FsError::InvalidPath {
                reason: "directory entry changed during operation",
                source: None,
            })
        }
    };
    match kind {
        FileType::Symlink => {
            // Checked mode refuses symlinks outright: copying the link
            // would materialize a target this traversal never authorized.
            let _ = dst_existing;
            Err(policy_denied_unix())
        }
        FileType::Directory => {
            authorize(src_display, CheckedFsVerb::List, true)?;
            authorize(dst_display, CheckedFsVerb::Write, true)?;
            let src_dir_owned;
            let src_dir: &File = if src_root {
                src_parent
            } else {
                src_dir_owned = File::from(
                    openat(
                        src_parent.as_fd(),
                        src_name,
                        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
                        Mode::empty(),
                    )
                    .map_err(|e| map_io_error(io::Error::from(e)))?,
                );
                verify_same(
                    &fstat(src_dir_owned.as_fd()).map_err(|e| map_io_error(io::Error::from(e)))?,
                )?;
                &src_dir_owned
            };
            let src_meta = src_dir.metadata().map_err(map_io_error)?;
            let dst_dir_owned;
            let dst_dir: &File = match dst_existing {
                Some(existing) => {
                    let existing_kind = FileType::from_raw_mode(existing.st_mode);
                    if existing_kind == FileType::Directory {
                        if !options.overwrite {
                            return Err(FsError::AlreadyExists {
                                source: io::Error::from(io::ErrorKind::AlreadyExists),
                            });
                        }
                        dst_dir_owned = File::from(
                            openat(
                                dst_parent.as_fd(),
                                dst_name,
                                OFlags::RDONLY
                                    | OFlags::DIRECTORY
                                    | OFlags::NOFOLLOW
                                    | OFlags::CLOEXEC,
                                Mode::empty(),
                            )
                            .map_err(|e| map_io_error(io::Error::from(e)))?,
                        );
                        let opened = fstat(dst_dir_owned.as_fd())
                            .map_err(|e| map_io_error(io::Error::from(e)))?;
                        if opened.st_dev != existing.st_dev || opened.st_ino != existing.st_ino {
                            return Err(FsError::InvalidPath {
                                reason: "directory entry changed during operation",
                                source: None,
                            });
                        }
                        &dst_dir_owned
                    } else if existing_kind == FileType::Symlink && options.overwrite {
                        remove_at_authorized(
                            dst_parent,
                            dst_name,
                            true,
                            0,
                            dst_display,
                            authorize,
                        )?;
                        {
                            let _gate = super::creation_gate();
                            mkdirat(dst_parent.as_fd(), dst_name, mode_from_bits(0o777))
                                .map_err(|e| map_io_error(io::Error::from(e)))?;
                        }
                        dst_dir_owned = File::from(
                            openat(
                                dst_parent.as_fd(),
                                dst_name,
                                OFlags::RDONLY
                                    | OFlags::DIRECTORY
                                    | OFlags::NOFOLLOW
                                    | OFlags::CLOEXEC,
                                Mode::empty(),
                            )
                            .map_err(|e| map_io_error(io::Error::from(e)))?,
                        );
                        &dst_dir_owned
                    } else if !options.overwrite {
                        return Err(FsError::AlreadyExists {
                            source: io::Error::from(io::ErrorKind::AlreadyExists),
                        });
                    } else {
                        return Err(FsError::NotADirectory {
                            source: io::Error::from(io::ErrorKind::NotADirectory),
                        });
                    }
                }
                None => {
                    {
                        let _gate = super::creation_gate();
                        mkdirat(dst_parent.as_fd(), dst_name, mode_from_bits(0o777))
                            .map_err(|e| map_io_error(io::Error::from(e)))?;
                    }
                    dst_dir_owned = File::from(
                        openat(
                            dst_parent.as_fd(),
                            dst_name,
                            OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
                            Mode::empty(),
                        )
                        .map_err(|e| map_io_error(io::Error::from(e)))?,
                    );
                    &dst_dir_owned
                }
            };
            for entry in read_dir_pinned_entries(src_dir)? {
                let child_src = src_display.join(&entry.name);
                let child_dst = dst_display.join(&entry.name);
                copy_entry_checked_nofollow_at(
                    src_dir,
                    Path::new(&entry.name),
                    &child_src,
                    dst_dir,
                    Path::new(&entry.name),
                    &child_dst,
                    options,
                    depth + 1,
                    remaining,
                    authorize,
                )?;
            }
            if options.preserve_timestamps {
                let times = std::fs::FileTimes::new()
                    .set_accessed(src_meta.accessed().map_err(map_io_error)?)
                    .set_modified(src_meta.modified().map_err(map_io_error)?);
                dst_dir.set_times(times).map_err(map_io_error)?;
            }
            dst_dir
                .set_permissions(std::fs::Permissions::from_mode(
                    src_meta.permissions().mode() & 0o777,
                ))
                .map_err(map_io_error)
        }
        FileType::RegularFile => {
            authorize(src_display, CheckedFsVerb::Read, false)?;
            authorize(dst_display, CheckedFsVerb::Write, false)?;
            let mut src_file = File::from(
                openat(
                    src_parent.as_fd(),
                    src_name,
                    OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC,
                    Mode::empty(),
                )
                .map_err(|e| map_io_error(io::Error::from(e)))?,
            );
            verify_same(&fstat(src_file.as_fd()).map_err(|e| map_io_error(io::Error::from(e)))?)?;
            let src_meta = src_file.metadata().map_err(map_io_error)?;
            if let Some(existing) = dst_existing {
                if !options.overwrite {
                    return Err(FsError::AlreadyExists {
                        source: io::Error::from(io::ErrorKind::AlreadyExists),
                    });
                }
                if existing.st_dev == expected.st_dev && existing.st_ino == expected.st_ino {
                    return Err(FsError::InvalidArgument {
                        reason: "copy onto same file",
                    });
                }
                if FileType::from_raw_mode(existing.st_mode) == FileType::Directory {
                    return Err(FsError::IsADirectory {
                        source: io::Error::from(io::ErrorKind::IsADirectory),
                    });
                }
                remove_at_authorized(dst_parent, dst_name, true, 0, dst_display, authorize)?;
            }
            let mut dst_file = {
                let _gate = super::creation_gate();
                File::from(
                    openat(
                        dst_parent.as_fd(),
                        dst_name,
                        OFlags::WRONLY
                            | OFlags::CREATE
                            | OFlags::EXCL
                            | OFlags::NOFOLLOW
                            | OFlags::CLOEXEC,
                        mode_from_bits(((src_meta.mode() & 0o777) | 0o200) & 0o7777),
                    )
                    .map_err(|e| {
                        if e == Errno::LOOP {
                            FsError::PolicyDenied { verb: "fs:read" }
                        } else {
                            map_io_error(io::Error::from(e))
                        }
                    })?,
                )
            };
            std::io::copy(&mut src_file, &mut dst_file).map_err(map_io_error)?;
            if options.preserve_timestamps {
                let times = std::fs::FileTimes::new()
                    .set_accessed(src_meta.accessed().map_err(map_io_error)?)
                    .set_modified(src_meta.modified().map_err(map_io_error)?);
                dst_file.set_times(times).map_err(map_io_error)?;
            }
            dst_file
                .set_permissions(std::fs::Permissions::from_mode(src_meta.mode() & 0o777))
                .map_err(map_io_error)
        }
        _ => Err(FsError::unsupported("special file copy")),
    }
}

/// Moves `source` to `destination` with both parents pinned
/// (`renameat` between pinned descriptors on Unix; a pinned
/// copy-plus-remove fallback only on `EXDEV`).
pub fn move_checked_nofollow(
    source: &Path,
    destination: &Path,
    options: super::parity::MoveOptions,
) -> Result<(), FsError> {
    let mut authorize = noop_authorize;
    move_checked_nofollow_authorized(source, destination, options, &mut authorize)
}

/// [`move_checked_nofollow`] with the caller's permission predicate
/// invoked during the pinned traversal for every destination
/// descendant removed on overwrite and for every entry in the
/// copy-plus-remove `EXDEV` fallback.
pub fn move_checked_nofollow_authorized(
    source: &Path,
    destination: &Path,
    options: super::parity::MoveOptions,
    authorize: CheckedAuthorize<'_>,
) -> Result<(), FsError> {
    validate_path(source)?;
    validate_path(destination)?;
    #[cfg(unix)]
    {
        let src_info = stat_checked_nofollow(source, false)?;
        if src_info.is_directory {
            let src_abs = absolute_path(source)?;
            let dst_abs = absolute_path(destination)?;
            if dst_abs.starts_with(&src_abs) && dst_abs != src_abs {
                return Err(FsError::SubdirectoryMove);
            }
        }
        if !options.overwrite && stat_checked_nofollow(destination, false).is_ok() {
            return Err(FsError::AlreadyExists {
                source: io::Error::from(io::ErrorKind::AlreadyExists),
            });
        }
        if options.overwrite
            && let Ok(dst_info) = stat_checked_nofollow(destination, false)
        {
            // Moving an entry onto itself (same device+inode) is a
            // no-op for files AND directories alike: checked before
            // any destination removal so a directory is never deleted
            // from under itself.
            if dst_info.dev == src_info.dev && dst_info.ino == src_info.ino {
                return Ok(());
            }
            // A directory destination that is an ancestor of the source
            // cannot be replaced by the move.
            if dst_info.is_directory {
                let dst_abs = absolute_path(destination)?;
                let src_abs = absolute_path(source)?;
                if src_abs.starts_with(&dst_abs) && src_abs != dst_abs {
                    return Err(FsError::SubdirectoryMove);
                }
            }
            remove_checked_nofollow_authorized(
                destination,
                RemoveOptions { recursive: true },
                authorize,
            )?;
        }
        match rename_checked_nofollow_authorized(source, destination, authorize) {
            Ok(()) => Ok(()),
            Err(error) if error.code() == crate::fs::FsErrorCode::CrossDevice => {
                copy_entry_checked_nofollow_authorized(
                    source,
                    destination,
                    super::parity::CopyTreeOptions {
                        overwrite: options.overwrite,
                        preserve_timestamps: true,
                    },
                    authorize,
                )?;
                remove_checked_nofollow_authorized(
                    source,
                    RemoveOptions { recursive: true },
                    authorize,
                )
            }
            Err(error) => Err(error),
        }
    }
    #[cfg(windows)]
    {
        let src_info = stat_checked_nofollow(source, false)?;
        if src_info.is_directory {
            let src_abs = absolute_path(source)?;
            let dst_abs = absolute_path(destination)?;
            if win_path_starts_with_ci(&dst_abs, &src_abs) && !win_path_eq_ci(&dst_abs, &src_abs) {
                return Err(FsError::SubdirectoryMove);
            }
        }
        if !options.overwrite && stat_checked_nofollow(destination, false).is_ok() {
            return Err(FsError::AlreadyExists {
                source: io::Error::from(io::ErrorKind::AlreadyExists),
            });
        }
        if options.overwrite
            && let Ok(dst_info) = stat_checked_nofollow(destination, false)
        {
            // Self-identity (case-insensitive path equality or the
            // same FILE_ID_INFO identity) and ancestor-destination
            // checks run BEFORE any destination removal, matching
            // the Unix branch: moving onto itself is a no-op, and
            // replacing an ancestor of the source is refused.
            let src_abs = absolute_path(source)?;
            let dst_abs = absolute_path(destination)?;
            if win_path_eq_ci(&src_abs, &dst_abs) || win_same_file(source, destination) {
                return Ok(());
            }
            if dst_info.is_directory && win_path_starts_with_ci(&src_abs, &dst_abs) {
                return Err(FsError::SubdirectoryMove);
            }
            remove_checked_nofollow_authorized(
                destination,
                RemoveOptions { recursive: true },
                authorize,
            )?;
        }
        match rename_checked_nofollow_authorized(source, destination, authorize) {
            Ok(()) => Ok(()),
            Err(error) if error.code() == crate::fs::FsErrorCode::CrossDevice => {
                copy_entry_checked_nofollow_authorized(
                    source,
                    destination,
                    super::parity::CopyTreeOptions {
                        overwrite: options.overwrite,
                        preserve_timestamps: true,
                    },
                    authorize,
                )?;
                remove_checked_nofollow_authorized(
                    source,
                    RemoveOptions { recursive: true },
                    authorize,
                )
            }
            Err(error) => Err(error),
        }
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = (options, authorize);
        Err(FsError::Unsupported {
            reason: "checked move is not supported on this platform",
        })
    }
}

/// Ensures a directory exists (pin-checked), creating it recursively
/// through pinned parents when missing.
pub fn ensure_dir_checked_nofollow(path: &Path) -> Result<(), FsError> {
    match stat_checked_nofollow(path, false) {
        Ok(info) if info.is_directory => Ok(()),
        Ok(_) => Err(FsError::NotADirectory {
            source: io::Error::from(io::ErrorKind::NotADirectory),
        }),
        Err(error) if error.code() == crate::fs::FsErrorCode::NotFound => {
            mkdir_checked_nofollow(path, true, None)?;
            match stat_checked_nofollow(path, false) {
                Ok(info) if info.is_directory => Ok(()),
                Ok(_) => Err(FsError::NotADirectory {
                    source: io::Error::from(io::ErrorKind::NotADirectory),
                }),
                Err(error) => Err(error),
            }
        }
        Err(error) => Err(error),
    }
}

/// Ensures a regular file exists (pin-checked), creating it empty
/// under its pinned parent when missing.
pub fn ensure_file_checked_nofollow(path: &Path) -> Result<(), FsError> {
    match stat_checked_nofollow(path, false) {
        Ok(info) if info.is_file => Ok(()),
        Ok(info) if info.is_directory => Err(FsError::IsADirectory {
            source: io::Error::from(io::ErrorKind::IsADirectory),
        }),
        Ok(_) => Err(FsError::InvalidArgument {
            reason: "target path must be a regular file",
        }),
        Err(error) if error.code() == crate::fs::FsErrorCode::NotFound => {
            let parent = path.parent().unwrap_or(Path::new("/"));
            ensure_dir_checked_nofollow(parent)?;
            let created = open_checked_nofollow(
                path,
                &CheckedOpenOptions {
                    write: true,
                    create: true,
                    create_new: true,
                    ..CheckedOpenOptions::default()
                },
            );
            match created {
                Ok(_) => Ok(()),
                Err(error) if error.code() == crate::fs::FsErrorCode::AlreadyExists => {
                    match stat_checked_nofollow(path, false) {
                        Ok(info) if info.is_file => Ok(()),
                        Ok(info) if info.is_directory => Err(FsError::IsADirectory {
                            source: io::Error::from(io::ErrorKind::IsADirectory),
                        }),
                        Ok(_) => Err(FsError::InvalidArgument {
                            reason: "target path must be a regular file",
                        }),
                        Err(error) => Err(error),
                    }
                }
                Err(error) => Err(error),
            }
        }
        Err(error) => Err(error),
    }
}

/// Empties a directory through its pinned descriptor, removing each
/// child relative to that descriptor.
pub fn empty_dir_checked_nofollow(path: &Path) -> Result<(), FsError> {
    let mut authorize = noop_authorize;
    empty_dir_checked_nofollow_authorized(path, &mut authorize)
}

/// [`empty_dir_checked_nofollow`] with the caller's permission
/// predicate invoked for every removed entry during the pinned
/// traversal itself.
pub fn empty_dir_checked_nofollow_authorized(
    path: &Path,
    authorize: CheckedAuthorize<'_>,
) -> Result<(), FsError> {
    validate_path(path)?;
    #[cfg(unix)]
    {
        let dir = open_dir_checked_nofollow(path)?;
        for entry in read_dir_pinned_entries(&dir)? {
            let child_display = path.join(&entry.name);
            remove_at_authorized(
                &dir,
                Path::new(&entry.name),
                true,
                0,
                &child_display,
                authorize,
            )?;
        }
        Ok(())
    }
    #[cfg(windows)]
    {
        let absolute = absolute_path(path)?;
        for entry in read_dir_checked_nofollow(&absolute)? {
            remove_checked_nofollow_authorized(
                &absolute.join(&entry.name),
                RemoveOptions { recursive: true },
                authorize,
            )?;
        }
        Ok(())
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = authorize;
        Err(FsError::Unsupported {
            reason: "checked empty_dir is not supported on this platform",
        })
    }
}

/// Atomic checked write: a unique sibling temporary is created under
/// the pinned parent with `O_EXCL | O_NOFOLLOW`, written and synced,
/// then published with `renameat` (overwrite) or a no-clobber
/// hard-link publication (no-overwrite) — the destination leaf itself
/// is never opened through a path.
pub fn write_file_atomic_checked_nofollow(
    path: &Path,
    data: &[u8],
    options: super::parity::AtomicFileOptions,
) -> Result<(), FsError> {
    validate_path(path)?;
    #[cfg(unix)]
    {
        use rustix::fd::AsFd as _;
        use rustix::fs::{AtFlags, OFlags, linkat, openat, renameat, unlinkat};
        use rustix::io::Errno;
        use std::io::Write as _;
        use std::sync::atomic::{AtomicU64, Ordering};
        static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);
        let (parent, leaf) = open_parent_dir_nofollow(path)?;
        if is_root_leaf(&leaf) {
            return Err(FsError::IsADirectory {
                source: io::Error::from(io::ErrorKind::IsADirectory),
            });
        }
        if !options.overwrite && stat_checked_nofollow(path, false).is_ok() {
            return Err(FsError::AlreadyExists {
                source: io::Error::from(io::ErrorKind::AlreadyExists),
            });
        }
        let mode = mode_from_bits(options.mode.unwrap_or(0o600) & 0o7777);
        let mut temp_name = OsString::new();
        let mut temp_file: Option<File> = None;
        for _attempt in 0..16 {
            let mut bytes = [0u8; 16];
            getrandom::fill(&mut bytes).map_err(super::error::map_getrandom_error)?;
            let seq = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
            temp_name = {
                let mut name = format!(".vael-tmp-{}-{seq}-", std::process::id());
                for byte in bytes {
                    use std::fmt::Write as _;
                    let _ = write!(name, "{byte:02x}");
                }
                OsString::from(name)
            };
            let opened = {
                let _gate = super::creation_gate();
                openat(
                    parent.as_fd(),
                    &temp_name,
                    OFlags::WRONLY
                        | OFlags::CREATE
                        | OFlags::EXCL
                        | OFlags::NOFOLLOW
                        | OFlags::CLOEXEC,
                    mode,
                )
            };
            match opened {
                Ok(file) => {
                    temp_file = Some(File::from(file));
                    break;
                }
                Err(Errno::EXIST) => continue,
                Err(e) => return Err(map_io_error(io::Error::from(e))),
            }
        }
        let Some(mut temp_file) = temp_file else {
            return Err(FsError::Io {
                reason: "could not create a unique temporary file".into(),
                source: None,
            });
        };
        let publish = (|| -> Result<(), FsError> {
            temp_file.write_all(data).map_err(map_io_error)?;
            if options.sync {
                temp_file.sync_all().map_err(map_io_error)?;
            }
            if options.overwrite {
                renameat(parent.as_fd(), &temp_name, parent.as_fd(), &leaf)
                    .map_err(|e| map_io_error(io::Error::from(e)))?;
            } else {
                match linkat(
                    parent.as_fd(),
                    &temp_name,
                    parent.as_fd(),
                    &leaf,
                    AtFlags::empty(),
                ) {
                    Ok(()) => {
                        unlinkat(parent.as_fd(), &temp_name, AtFlags::empty())
                            .map_err(|e| map_io_error(io::Error::from(e)))?;
                    }
                    Err(Errno::EXIST) => {
                        return Err(FsError::AlreadyExists {
                            source: io::Error::from(io::ErrorKind::AlreadyExists),
                        });
                    }
                    Err(e) => return Err(map_io_error(io::Error::from(e))),
                }
            }
            if options.sync {
                // Best-effort durability of the directory entry.
                let _ = parent.sync_all();
            }
            Ok(())
        })();
        if publish.is_err() {
            let _ = unlinkat(parent.as_fd(), &temp_name, AtFlags::empty());
        }
        publish
    }
    #[cfg(windows)]
    {
        use std::io::Write as _;
        let absolute = absolute_path(path)?;
        let parent_path =
            absolute
                .parent()
                .map(Path::to_path_buf)
                .ok_or(FsError::IsADirectory {
                    source: io::Error::from(io::ErrorKind::IsADirectory),
                })?;
        // Parent chain pin-verified and held for the whole operation.
        let _pins = win_verify_ancestors(&absolute, "fs:write")?;
        let _dir = open_dir_checked_nofollow(&parent_path)?;
        if !options.overwrite && stat_checked_nofollow(path, false).is_ok() {
            return Err(FsError::AlreadyExists {
                source: io::Error::from(io::ErrorKind::AlreadyExists),
            });
        }
        let mut temp_path: Option<PathBuf> = None;
        let mut temp_file: Option<File> = None;
        for _attempt in 0..16 {
            let name = make_temp_leaf(".vael-tmp-", "")?;
            let candidate = parent_path.join(&name);
            match open_checked_nofollow(
                &candidate,
                &CheckedOpenOptions {
                    write: true,
                    create: true,
                    create_new: true,
                    ..CheckedOpenOptions::default()
                },
            ) {
                Ok(file) => {
                    temp_path = Some(candidate);
                    temp_file = Some(file);
                    break;
                }
                Err(error) if error.code() == crate::fs::FsErrorCode::AlreadyExists => continue,
                Err(error) => return Err(error),
            }
        }
        let (Some(temp_path), Some(mut temp_file)) = (temp_path, temp_file) else {
            return Err(FsError::Io {
                reason: "could not create a unique temporary file".into(),
                source: None,
            });
        };
        let publish = (|| -> Result<(), FsError> {
            temp_file.write_all(data).map_err(map_io_error)?;
            if options.sync {
                temp_file.sync_all().map_err(map_io_error)?;
            }
            drop(temp_file);
            if options.overwrite {
                // Probe the destination leaf first: a reparse leaf is
                // rejected instead of silently replaced by the rename.
                let _ = win_probe_leaf(&absolute, "fs:write")?;
                rename_checked_nofollow(&temp_path, &absolute)
            } else {
                super::ops::rename_noreplace_windows(&temp_path, &absolute).map_err(map_io_error)
            }
        })();
        if publish.is_err() {
            let _ = unlink_checked_nofollow(&temp_path);
        }
        publish
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = data;
        Err(FsError::Unsupported {
            reason: "checked atomic write is not supported on this platform",
        })
    }
}

/// Creates an exclusive hard link with both parents pinned no-follow
/// (`linkat` without `AT_SYMLINK_FOLLOW` on Unix, so a source symlink
/// is linked as itself, never dereferenced to its target).
pub fn link_checked_nofollow(source: &Path, destination: &Path) -> Result<(), FsError> {
    validate_path(source)?;
    validate_path(destination)?;
    #[cfg(unix)]
    {
        use rustix::fd::AsFd as _;
        use rustix::fs::{AtFlags, linkat};
        let (src_parent, src_leaf) = open_parent_dir_nofollow(source)?;
        let (dst_parent, dst_leaf) = open_parent_dir_nofollow(destination)?;
        if is_root_leaf(&src_leaf) {
            return Err(FsError::InvalidPath {
                reason: "the filesystem root cannot be hard-linked",
                source: None,
            });
        }
        if is_root_leaf(&dst_leaf) {
            return Err(FsError::IsADirectory {
                source: io::Error::from(io::ErrorKind::IsADirectory),
            });
        }
        let _gate = super::creation_gate();
        linkat(
            src_parent.as_fd(),
            &src_leaf,
            dst_parent.as_fd(),
            &dst_leaf,
            AtFlags::empty(),
        )
        .map_err(|e| map_io_error(io::Error::from(e)))
    }
    #[cfg(windows)]
    {
        Err(windows_checked_denied("fs:link"))
    }
    #[cfg(not(any(unix, windows)))]
    {
        Err(FsError::Unsupported {
            reason: "checked link is not supported on this platform",
        })
    }
}

/// Creates a symbolic link at `destination` under its pinned parent
/// (`symlinkat` on Unix). `target` is stored verbatim; `kind` is a
/// Windows-only hint and ignored on Unix.
pub fn symlink_checked_nofollow(
    target: &Path,
    destination: &Path,
    kind: Option<super::types::SymlinkKind>,
) -> Result<(), FsError> {
    validate_path(target)?;
    validate_path(destination)?;
    #[cfg(unix)]
    {
        let _ = kind;
        use rustix::fd::AsFd as _;
        use rustix::fs::symlinkat;
        let (dst_parent, dst_leaf) = open_parent_dir_nofollow(destination)?;
        if is_root_leaf(&dst_leaf) {
            return Err(FsError::IsADirectory {
                source: io::Error::from(io::ErrorKind::IsADirectory),
            });
        }
        let _gate = super::creation_gate();
        symlinkat(target, dst_parent.as_fd(), &dst_leaf)
            .map_err(|e| map_io_error(io::Error::from(e)))
    }
    #[cfg(windows)]
    {
        // Destination parent chain pin-verified; the link itself is
        // created at the destination name (never through a target).
        let absolute = absolute_path(destination)?;
        let _pins = win_verify_ancestors(&absolute, "fs:link")?;
        let _gate = super::creation_gate();
        // No ambient probing: with no explicit `kind`, default to a
        // file symlink instead of stat-ing the (unverified) target
        // path, which would disclose its type/existence (P6-04c).
        let is_dir_target = match kind {
            Some(super::types::SymlinkKind::Dir | super::types::SymlinkKind::Junction) => true,
            Some(super::types::SymlinkKind::File) => false,
            None => false,
        };
        if is_dir_target {
            std::os::windows::fs::symlink_dir(target, &absolute)
        } else {
            std::os::windows::fs::symlink_file(target, &absolute)
        }
        .map_err(map_io_error)
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = kind;
        Err(FsError::Unsupported {
            reason: "checked symlink is not supported on this platform",
        })
    }
}

/// Ensures the parent directory of `destination` exists through the
/// pinned no-follow walk, returning the parent path used.
fn ensure_parent_dir_checked(destination: &Path) -> Result<PathBuf, FsError> {
    let parent = destination
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."));
    match stat_checked_nofollow(&parent, false) {
        Ok(info) if info.is_directory => Ok(parent),
        Ok(_) => Err(FsError::NotADirectory {
            source: io::Error::from(io::ErrorKind::NotADirectory),
        }),
        Err(error) if error.code() == crate::fs::FsErrorCode::NotFound => {
            ensure_dir_checked_nofollow(&parent)?;
            Ok(parent)
        }
        Err(error) => Err(error),
    }
}

/// Idempotent checked hard link: succeeds when `destination` is
/// already the same regular file as `source`.
pub fn ensure_link_checked_nofollow(source: &Path, destination: &Path) -> Result<(), FsError> {
    validate_path(source)?;
    validate_path(destination)?;
    let src_info = stat_checked_nofollow(source, false)?;
    if src_info.is_directory {
        return Err(FsError::IsADirectory {
            source: io::Error::from(io::ErrorKind::IsADirectory),
        });
    }
    if !src_info.is_file {
        return Err(FsError::InvalidArgument {
            reason: "regular non-symlink file required",
        });
    }
    ensure_parent_dir_checked(destination)?;
    match link_checked_nofollow(source, destination) {
        Ok(()) => Ok(()),
        Err(error) if error.code() == crate::fs::FsErrorCode::AlreadyExists => {
            let dst_info = stat_checked_nofollow(destination, false)?;
            if dst_info.is_file
                && src_info.ino != 0
                && dst_info.dev == src_info.dev
                && dst_info.ino == src_info.ino
            {
                Ok(())
            } else {
                Err(error)
            }
        }
        Err(error) => Err(error),
    }
}

/// Idempotent checked symlink: succeeds when `destination` is already
/// a symlink resolving (lexically) to the same target.
pub fn ensure_symlink_checked_nofollow(target: &Path, destination: &Path) -> Result<(), FsError> {
    validate_path(target)?;
    validate_path(destination)?;
    let parent = ensure_parent_dir_checked(destination)?;
    let absolute_target = super::parity::lexical_absolute(&parent.join(target))?;
    // The target must be live, mirroring the unchecked ensure surface.
    let _ = stat_checked_nofollow(&absolute_target, false)?;
    match symlink_checked_nofollow(target, destination, None) {
        Ok(()) => Ok(()),
        Err(error) if error.code() == crate::fs::FsErrorCode::AlreadyExists => {
            let existing_info = stat_checked_nofollow(destination, false)?;
            if !existing_info.is_symlink {
                return Err(error);
            }
            let existing = readlink_checked_nofollow(destination)?;
            if super::parity::lexical_absolute(&parent.join(existing))? == absolute_target {
                Ok(())
            } else {
                Err(error)
            }
        }
        Err(error) => Err(error),
    }
}

/// Validates that a generated temporary leaf is one normal component.
#[cfg(any(unix, windows))]
fn validate_temp_leaf(name: &std::ffi::OsStr) -> Result<(), FsError> {
    let path = Path::new(name);
    let mut components = path.components();
    if !matches!(components.next(), Some(Component::Normal(_))) || components.next().is_some() {
        return Err(FsError::InvalidPath {
            reason: "temporary name must be one normal component",
            source: None,
        });
    }
    Ok(())
}

/// Builds a random temporary leaf name from prefix + 16 hex bytes +
/// suffix (Unix checked temp creation).
#[cfg(any(unix, windows))]
fn make_temp_leaf(prefix: &str, suffix: &str) -> Result<OsString, FsError> {
    for part in [prefix, suffix] {
        if part.contains(['/', '\\', '\0']) {
            return Err(FsError::InvalidArgument {
                reason: "temporary name contains separator or NUL",
            });
        }
    }
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).map_err(super::error::map_getrandom_error)?;
    let mut name = prefix.to_owned();
    use std::fmt::Write as _;
    for byte in bytes {
        let _ = write!(name, "{byte:02x}");
    }
    name.push_str(suffix);
    let name = OsString::from(name);
    validate_temp_leaf(&name)?;
    Ok(name)
}

/// Pins the target directory of a checked temporary creation.
fn temp_dir_checked(options: &super::parity::MakeTempOptions) -> Result<PathBuf, FsError> {
    let dir = options.dir.clone().unwrap_or_else(std::env::temp_dir);
    validate_path(&dir)?;
    Ok(dir)
}

/// Creates a persistent private temporary file inside the pinned
/// parent directory (`openat(O_CREAT | O_EXCL | O_NOFOLLOW)` retry
/// loop, bounded at 16 attempts).
pub fn mktemp_checked_nofollow(
    options: super::parity::MakeTempOptions,
) -> Result<PathBuf, FsError> {
    let dir = temp_dir_checked(&options)?;
    #[cfg(unix)]
    {
        use rustix::fd::AsFd as _;
        use rustix::fs::{OFlags, openat};
        use rustix::io::Errno;
        let parent = open_dir_checked_nofollow(&dir)?;
        for _attempt in 0..16 {
            let name = make_temp_leaf(&options.prefix, &options.suffix)?;
            let created = {
                let _gate = super::creation_gate();
                openat(
                    parent.as_fd(),
                    &name,
                    OFlags::WRONLY
                        | OFlags::CREATE
                        | OFlags::EXCL
                        | OFlags::NOFOLLOW
                        | OFlags::CLOEXEC,
                    mode_from_bits(0o600),
                )
            };
            match created {
                Ok(file) => {
                    drop(File::from(file));
                    return Ok(dir.join(name));
                }
                Err(Errno::EXIST) => continue,
                Err(e) => return Err(map_io_error(io::Error::from(e))),
            }
        }
        Err(FsError::Io {
            reason: "could not create a unique temporary file".into(),
            source: None,
        })
    }
    #[cfg(windows)]
    {
        let _parent = open_dir_checked_nofollow(&dir)?;
        for _attempt in 0..16 {
            let name = make_temp_leaf(&options.prefix, &options.suffix)?;
            let candidate = dir.join(&name);
            match open_checked_nofollow(
                &candidate,
                &CheckedOpenOptions {
                    write: true,
                    create: true,
                    create_new: true,
                    ..CheckedOpenOptions::default()
                },
            ) {
                Ok(_file) => return Ok(candidate),
                Err(error) if error.code() == crate::fs::FsErrorCode::AlreadyExists => continue,
                Err(error) => return Err(error),
            }
        }
        Err(FsError::Io {
            reason: "could not create a unique temporary file".into(),
            source: None,
        })
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = (dir, options);
        Err(FsError::Unsupported {
            reason: "checked mktemp is not supported on this platform",
        })
    }
}

/// Creates a persistent private temporary directory inside the pinned
/// parent directory (`mkdirat` retry loop, bounded at 16 attempts).
pub fn mkdtemp_checked_nofollow(
    options: super::parity::MakeTempOptions,
) -> Result<PathBuf, FsError> {
    let dir = temp_dir_checked(&options)?;
    #[cfg(unix)]
    {
        use rustix::fd::AsFd as _;
        use rustix::fs::mkdirat;
        use rustix::io::Errno;
        let parent = open_dir_checked_nofollow(&dir)?;
        for _attempt in 0..16 {
            let name = make_temp_leaf(&options.prefix, &options.suffix)?;
            let created = {
                let _gate = super::creation_gate();
                mkdirat(parent.as_fd(), &name, mode_from_bits(0o700))
            };
            match created {
                Ok(()) => return Ok(dir.join(name)),
                Err(Errno::EXIST) => continue,
                Err(e) => return Err(map_io_error(io::Error::from(e))),
            }
        }
        Err(FsError::Io {
            reason: "could not create a unique temporary directory".into(),
            source: None,
        })
    }
    #[cfg(windows)]
    {
        let _parent = open_dir_checked_nofollow(&dir)?;
        for _attempt in 0..16 {
            let name = make_temp_leaf(&options.prefix, &options.suffix)?;
            let candidate = dir.join(&name);
            match mkdir_checked_nofollow(&candidate, false, None) {
                Ok(()) => return Ok(candidate),
                Err(error) if error.code() == crate::fs::FsErrorCode::AlreadyExists => continue,
                Err(error) => return Err(error),
            }
        }
        Err(FsError::Io {
            reason: "could not create a unique temporary directory".into(),
            source: None,
        })
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = (dir, options);
        Err(FsError::Unsupported {
            reason: "checked mkdtemp is not supported on this platform",
        })
    }
}

/// Splits a `node:fs` temp prefix path into its parent directory path
/// and literal leaf prefix at the last separator. Platform-aware
/// (Rev #8): `\` is a separator only on Windows (on Unix it is an
/// ordinary filename byte), and a Windows drive-root parent keeps
/// its root separator (`C:\foo` splits to parent `C:\`, never the
/// drive-relative `C:`).
#[cfg(any(unix, windows))]
fn split_temp_prefix(prefix: &Path) -> Result<(PathBuf, String), FsError> {
    validate_path(prefix)?;
    let text = prefix.to_string_lossy().into_owned();
    #[cfg(windows)]
    let separators = ['/', '\\'];
    #[cfg(not(windows))]
    let separators = ['/'];
    match text.rfind(separators) {
        Some(index) => {
            #[allow(unused_mut)]
            let mut parent = if index == 0 {
                text[..=0].to_owned()
            } else {
                text[..index].to_owned()
            };
            #[cfg(windows)]
            {
                // `C:\foo` / `C:/foo`: the parent slice `C:` is
                // drive-relative and loses the root; restore it. The
                // verbatim spelling `\\?\C:\foo` slices to `\\?\C:`
                // instead — detect the drive through the stripped
                // prefix and restore the separator there too.
                let stripped = strip_windows_verbatim_prefix_str(&parent);
                let bytes = stripped.as_bytes();
                if bytes.len() == 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
                    let separator = text[index..].chars().next().unwrap_or('\\');
                    parent.push(separator);
                }
            }
            Ok((PathBuf::from(parent), text[index + 1..].to_owned()))
        }
        None => Ok((PathBuf::from("."), text)),
    }
}

/// Builds a `node:fs`-style temporary leaf: literal prefix plus six
/// random alphanumeric characters (Unix).
#[cfg(any(unix, windows))]
fn temp_prefix_leaf(leaf_prefix: &str) -> Result<OsString, FsError> {
    const ALPHABET: &[u8] = b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";
    let mut bytes = [0u8; 6];
    getrandom::fill(&mut bytes).map_err(super::error::map_getrandom_error)?;
    let mut name = leaf_prefix.to_owned();
    for byte in bytes {
        let idx = usize::from(byte) % ALPHABET.len();
        name.push(char::from(ALPHABET[idx]));
    }
    let name = OsString::from(name);
    validate_temp_leaf(&name)?;
    Ok(name)
}

/// `node:fs` `mkdtemp` in checked mode: six random characters are
/// appended to the literal `prefix` path inside its pinned parent.
pub fn mkdtemp_prefix_checked_nofollow(prefix: &Path) -> Result<PathBuf, FsError> {
    validate_path(prefix)?;
    #[cfg(unix)]
    {
        use rustix::fd::AsFd as _;
        use rustix::fs::mkdirat;
        use rustix::io::Errno;
        let (parent_path, leaf_prefix) = split_temp_prefix(prefix)?;
        let parent = open_dir_checked_nofollow(&parent_path)?;
        for _attempt in 0..32 {
            let name = temp_prefix_leaf(&leaf_prefix)?;
            let created = {
                let _gate = super::creation_gate();
                mkdirat(parent.as_fd(), &name, mode_from_bits(0o700))
            };
            match created {
                Ok(()) => return Ok(parent_path.join(name)),
                Err(Errno::EXIST) => continue,
                Err(e) => return Err(map_io_error(io::Error::from(e))),
            }
        }
        Err(FsError::Io {
            reason: "could not create a unique temporary directory".into(),
            source: None,
        })
    }
    #[cfg(windows)]
    {
        let (parent_path, leaf_prefix) = split_temp_prefix(prefix)?;
        let _parent = open_dir_checked_nofollow(&parent_path)?;
        for _attempt in 0..32 {
            let name = temp_prefix_leaf(&leaf_prefix)?;
            let candidate = parent_path.join(&name);
            match mkdir_checked_nofollow(&candidate, false, None) {
                Ok(()) => return Ok(candidate),
                Err(error) if error.code() == crate::fs::FsErrorCode::AlreadyExists => continue,
                Err(error) => return Err(error),
            }
        }
        Err(FsError::Io {
            reason: "could not create a unique temporary directory".into(),
            source: None,
        })
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = prefix;
        Err(FsError::Unsupported {
            reason: "checked mkdtemp is not supported on this platform",
        })
    }
}

/// `node:fs` `mkstemp` in checked mode: creates the file with
/// `O_RDWR | O_CREAT | O_EXCL | O_NOFOLLOW` inside the pinned parent
/// and returns the open handle plus its path.
pub fn mkstemp_prefix_checked_nofollow(prefix: &Path) -> Result<(File, PathBuf), FsError> {
    validate_path(prefix)?;
    #[cfg(unix)]
    {
        use rustix::fd::AsFd as _;
        use rustix::fs::{OFlags, openat};
        use rustix::io::Errno;
        let (parent_path, leaf_prefix) = split_temp_prefix(prefix)?;
        let parent = open_dir_checked_nofollow(&parent_path)?;
        for _attempt in 0..32 {
            let name = temp_prefix_leaf(&leaf_prefix)?;
            let created = {
                let _gate = super::creation_gate();
                openat(
                    parent.as_fd(),
                    &name,
                    OFlags::RDWR
                        | OFlags::CREATE
                        | OFlags::EXCL
                        | OFlags::NOFOLLOW
                        | OFlags::CLOEXEC,
                    mode_from_bits(0o600),
                )
            };
            match created {
                Ok(file) => return Ok((File::from(file), parent_path.join(name))),
                Err(Errno::EXIST) => continue,
                Err(e) => return Err(map_io_error(io::Error::from(e))),
            }
        }
        Err(FsError::Io {
            reason: "could not create a unique temporary file".into(),
            source: None,
        })
    }
    #[cfg(windows)]
    {
        let (parent_path, leaf_prefix) = split_temp_prefix(prefix)?;
        let _parent = open_dir_checked_nofollow(&parent_path)?;
        for _attempt in 0..32 {
            let name = temp_prefix_leaf(&leaf_prefix)?;
            let candidate = parent_path.join(&name);
            match open_checked_nofollow(
                &candidate,
                &CheckedOpenOptions {
                    read: true,
                    write: true,
                    create: true,
                    create_new: true,
                    ..CheckedOpenOptions::default()
                },
            ) {
                Ok(file) => return Ok((file, candidate)),
                Err(error) if error.code() == crate::fs::FsErrorCode::AlreadyExists => continue,
                Err(error) => return Err(error),
            }
        }
        Err(FsError::Io {
            reason: "could not create a unique temporary file".into(),
            source: None,
        })
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = prefix;
        Err(FsError::Unsupported {
            reason: "checked mkstemp is not supported on this platform",
        })
    }
}

/// Eager checked-mode walk: materializes entries by traversing from
/// the pinned no-follow root descriptor (`read_dir_recursive` over
/// the retained `dirfd` stack) instead of handing a pathname to the
/// lazy path-based `NativeWalk`. Symlinks are listed, never followed;
/// `follow_symlinks`/`canonicalize` are ignored in checked mode.
/// Callers recheck permission per yielded entry at disclosure time.
/// On Windows it materializes from the verified no-follow recursive
/// listing.
pub fn walk_checked_nofollow(
    path: &Path,
    options: &super::walk::NativeWalkOptions,
) -> Result<Vec<super::walk::WalkEntry>, FsError> {
    validate_path(path)?;
    let recursive = read_dir_recursive_checked_nofollow(path)?;
    #[cfg(any(unix, windows))]
    let root_display = absolute_path(path)?.to_string_lossy().into_owned();
    #[cfg(not(any(unix, windows)))]
    let root_display = path.to_string_lossy().into_owned();
    let cap = options.max_entries.min(65_536);
    let mut out: Vec<super::walk::WalkEntry> = Vec::new();
    if options.include_dirs {
        if out.len() >= cap {
            return Err(FsError::TooLarge {
                limit: cap as u64,
                actual: None,
            });
        }
        let root_name = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| root_display.clone());
        out.push(super::walk::WalkEntry {
            path: root_display,
            name: root_name,
            is_file: false,
            is_directory: true,
            is_symlink: false,
        });
    }
    for entry in recursive {
        let depth = Path::new(&entry.relative_path).components().count();
        if depth > options.max_depth {
            continue;
        }
        let include = (entry.is_symlink && options.include_symlinks)
            || (entry.is_directory && !entry.is_symlink && options.include_dirs)
            || (entry.is_file && options.include_files);
        if !include {
            continue;
        }
        if out.len() >= cap {
            return Err(FsError::TooLarge {
                limit: cap as u64,
                actual: None,
            });
        }
        out.push(super::walk::WalkEntry {
            path: Path::new(&entry.parent_path)
                .join(&entry.name)
                .to_string_lossy()
                .into_owned(),
            name: entry.name,
            is_file: entry.is_file,
            is_directory: entry.is_directory,
            is_symlink: entry.is_symlink,
        });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verbatim_prefix_stripping() {
        assert_eq!(
            strip_windows_verbatim_prefix_str(r"\\?\C:\Users\dev\work"),
            r"C:\Users\dev\work"
        );
        assert_eq!(
            strip_windows_verbatim_prefix_str(r"\\?\UNC\server\share\dir\file.txt"),
            r"\\server\share\dir\file.txt"
        );
        assert_eq!(
            strip_windows_verbatim_prefix_str("//?/C:/Users/dev/work"),
            "C:/Users/dev/work"
        );
        assert_eq!(
            strip_windows_verbatim_prefix_str("//?/UNC/server/share/file"),
            "//server/share/file"
        );
        assert_eq!(
            strip_windows_verbatim_prefix_str(r"C:\plain\path"),
            r"C:\plain\path"
        );
        assert_eq!(
            strip_windows_verbatim_prefix_str("/home/dev/work"),
            "/home/dev/work"
        );
        assert_eq!(
            strip_windows_verbatim_prefix(Path::new(r"\\?\D:\data")),
            PathBuf::from(r"D:\data")
        );
    }

    #[test]
    fn symlink_leaf_and_ancestor_are_rejected() {
        let dir = tempfile::tempdir().expect("tempdir");
        let root = std::fs::canonicalize(dir.path()).expect("canonical tempdir");
        std::fs::write(root.join("real.txt"), b"data").unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(root.join("real.txt"), root.join("link.txt")).unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(root.join("real.txt"), root.join("linkdir")).unwrap();
        // Creating a symlink may be unprivileged-denied on Windows; the
        // fail-closed assertions below do not depend on the link existing.
        #[cfg(windows)]
        let _ = std::os::windows::fs::symlink_file(root.join("real.txt"), root.join("link.txt"));

        let read_opts = CheckedOpenOptions {
            read: true,
            ..Default::default()
        };
        // Windows checked opens are reparse-safe (Phase 6): a regular
        // file opens and reads back, a missing leaf reports NotFound,
        // and a symlink leaf (when creation was permitted) is denied
        // by the handle attribute probe.
        #[cfg(windows)]
        {
            let mut file =
                open_checked_nofollow(&root.join("real.txt"), &read_opts).expect("regular open");
            use std::io::Read as _;
            let mut text = String::new();
            file.read_to_string(&mut text).expect("read");
            assert_eq!(text, "data");
            if root.join("link.txt").exists() {
                let err = open_checked_nofollow(&root.join("link.txt"), &read_opts)
                    .expect_err("symlink leaf must be rejected");
                assert_eq!(err.code(), crate::fs::FsErrorCode::PolicyDenied);
                match &err {
                    FsError::PolicyDenied { verb } => assert_eq!(*verb, "fs:read"),
                    other => panic!("expected PolicyDenied, got {other:?}"),
                }
            }
            let err = open_checked_nofollow(&root.join("missing.txt"), &read_opts)
                .expect_err("missing file must fail");
            assert_eq!(err.code(), crate::fs::FsErrorCode::NotFound);
            let info = stat_checked_nofollow(&root.join("real.txt"), true).expect("stat regular");
            assert!(info.is_file);
            return;
        }
        #[cfg(not(windows))]
        {
            // Regular file opens fine and reads back.
            let mut file =
                open_checked_nofollow(&root.join("real.txt"), &read_opts).expect("regular open");
            use std::io::Read as _;
            let mut text = String::new();
            file.read_to_string(&mut text).expect("read");
            assert_eq!(text, "data");
            // Symlink leaf is rejected by the kernel-level NOFOLLOW open.
            let err = open_checked_nofollow(&root.join("link.txt"), &read_opts)
                .expect_err("symlink leaf must be rejected");
            assert!(
                matches!(
                    err.code(),
                    crate::fs::FsErrorCode::FilesystemLoop | crate::fs::FsErrorCode::PolicyDenied
                ),
                "unexpected code for symlink leaf: {}",
                err.code()
            );
            // Missing leaf reports NotFound (through the pinned parent).
            let err = open_checked_nofollow(&root.join("missing.txt"), &read_opts)
                .expect_err("missing file must fail");
            assert_eq!(err.code(), crate::fs::FsErrorCode::NotFound);
            // stat through the pinned parent resolves a regular file.
            let info = stat_checked_nofollow(&root.join("real.txt"), true).expect("stat regular");
            assert!(info.is_file);
        }
    }

    #[cfg(unix)]
    #[test]
    fn checked_at_mutations_round_trip() {
        let dir = tempfile::tempdir().expect("tempdir");
        let root = std::fs::canonicalize(dir.path()).expect("canonical tempdir");
        let file = root.join("a.txt");
        std::fs::write(&file, b"x").unwrap();
        // rename through pinned parents.
        let moved = root.join("sub").join("b.txt");
        std::fs::create_dir(root.join("sub")).unwrap();
        rename_checked_nofollow(&file, &moved).expect("rename checked");
        assert!(moved.exists() && !file.exists());
        // chmod + utimes through the pinned parent.
        #[cfg(unix)]
        {
            chmod_checked_nofollow(&moved, 0o600, true).expect("chmod checked");
            let info = stat_checked_nofollow(&moved, true).expect("stat after chmod");
            assert_eq!(info.mode & 0o777, 0o600);
        }
        utimes_checked_nofollow(&moved, 1_700_000_000.0, 1_700_000_000.0, true)
            .expect("utimes checked");
        // unlink through the pinned parent.
        unlink_checked_nofollow(&moved).expect("unlink checked");
        assert!(!moved.exists());
    }

    #[cfg(unix)]
    #[test]
    fn filesystem_root_stat_open_and_read_dir() {
        // Sync root handling: `/` (or the drive root) stats as a
        // directory, opens as a directory, and lists through the
        // pinned descriptor instead of being rejected for having no
        // normal components.
        let root = Path::new("/").to_path_buf();
        let info = stat_checked_nofollow(&root, false).expect("root stat");
        assert!(info.is_directory, "root must stat as a directory");
        let dir = open_dir_checked_nofollow(&root).expect("root dir open");
        assert!(dir.metadata().expect("root metadata").is_dir());
        let entries = read_dir_checked_nofollow(&root).expect("root read_dir");
        assert!(
            entries.iter().any(|entry| !entry.name.is_empty()),
            "root listing must be non-empty"
        );
        // The root itself cannot be removed or renamed.
        assert!(matches!(
            unlink_checked_nofollow(&root)
                .expect_err("root unlink")
                .code(),
            crate::fs::FsErrorCode::InvalidPath
        ));
        assert!(matches!(
            remove_checked_nofollow(&root, RemoveOptions { recursive: true })
                .expect_err("root remove")
                .code(),
            crate::fs::FsErrorCode::InvalidPath
        ));
    }

    #[cfg(unix)]
    #[test]
    fn checked_tree_copy_move_remove_and_atomic_write() {
        let dir = tempfile::tempdir().expect("tempdir");
        let root = std::fs::canonicalize(dir.path()).expect("canonical tempdir");
        let src = root.join("src");
        std::fs::create_dir_all(src.join("sub")).unwrap();
        std::fs::write(src.join("sub/file.txt"), b"payload").unwrap();
        std::fs::write(src.join("top.txt"), b"top").unwrap();
        // Tree copy through pinned parents.
        let dst = root.join("dst");
        copy_entry_checked_nofollow(
            &src,
            &dst,
            super::super::parity::CopyTreeOptions {
                overwrite: false,
                preserve_timestamps: false,
            },
        )
        .expect("checked tree copy");
        assert_eq!(
            std::fs::read_to_string(dst.join("sub/file.txt")).unwrap(),
            "payload"
        );
        // Move through pinned parents.
        let moved = root.join("moved");
        move_checked_nofollow(
            &dst,
            &moved,
            super::super::parity::MoveOptions { overwrite: false },
        )
        .expect("checked move");
        assert!(!dst.exists() && moved.join("top.txt").exists());
        // Recursive remove through pinned descriptors.
        remove_checked_nofollow(&moved, RemoveOptions { recursive: true })
            .expect("checked recursive remove");
        assert!(!moved.exists());
        // Atomic write + no-clobber refusal.
        let target = root.join("atomic.txt");
        write_file_atomic_checked_nofollow(
            &target,
            b"atomic",
            super::super::parity::AtomicFileOptions {
                sync: false,
                overwrite: false,
                mode: None,
            },
        )
        .expect("checked atomic write");
        assert_eq!(std::fs::read_to_string(&target).unwrap(), "atomic");
        let err = write_file_atomic_checked_nofollow(
            &target,
            b"nope",
            super::super::parity::AtomicFileOptions {
                sync: false,
                overwrite: false,
                mode: None,
            },
        )
        .expect_err("atomic no-clobber must refuse");
        assert_eq!(err.code(), crate::fs::FsErrorCode::AlreadyExists);
        // Recursive pinned listing.
        let listed = read_dir_recursive_checked_nofollow(&src).expect("recursive read_dir");
        let rels: Vec<&str> = listed.iter().map(|e| e.relative_path.as_str()).collect();
        assert!(rels.iter().any(|r| r.ends_with("file.txt")));
        assert!(listed.iter().all(|e| !e.is_symlink));
    }

    #[cfg(unix)]
    #[test]
    fn move_checked_directory_onto_itself_preserves_contents() {
        let dir = tempfile::tempdir().expect("tempdir");
        let root = std::fs::canonicalize(dir.path()).expect("canonical tempdir");
        let sub = root.join("sub");
        std::fs::create_dir_all(sub.join("nested")).unwrap();
        std::fs::write(sub.join("nested/file.txt"), b"keep-me").unwrap();
        move_checked_nofollow(
            &sub,
            &sub,
            super::super::parity::MoveOptions { overwrite: true },
        )
        .expect("moving a directory onto itself is a no-op");
        assert_eq!(
            std::fs::read_to_string(sub.join("nested/file.txt")).unwrap(),
            "keep-me"
        );
        // Files behave the same way.
        let file = sub.join("nested/file.txt");
        move_checked_nofollow(
            &file,
            &file,
            super::super::parity::MoveOptions { overwrite: true },
        )
        .expect("moving a file onto itself is a no-op");
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "keep-me");
    }

    #[cfg(unix)]
    #[test]
    fn copy_checked_onto_itself_never_truncates_source() {
        let dir = tempfile::tempdir().expect("tempdir");
        let file = std::fs::canonicalize(dir.path())
            .expect("canonical tempdir")
            .join("self.txt");
        std::fs::write(&file, b"preserve-me").unwrap();
        let result = copy_file_checked_nofollow(
            &file,
            &file,
            super::super::types::CopyOptions { overwrite: true },
        );
        // Same-object copies are refused cleanly — and, critically,
        // the destination is never truncated before the opened
        // handles are compared, so the source bytes survive intact.
        assert_eq!(
            result.expect_err("copy onto itself must refuse").code(),
            crate::fs::FsErrorCode::InvalidArgument
        );
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "preserve-me");
    }

    #[cfg(unix)]
    #[test]
    fn checked_link_symlink_temp_and_walk_helpers_round_trip() {
        let dir = tempfile::tempdir().expect("tempdir");
        let root = std::fs::canonicalize(dir.path()).expect("canonical tempdir");
        let src = root.join("src.txt");
        std::fs::write(&src, b"linked").unwrap();
        // Hard link through pinned parents; same inode on both names.
        let hard = root.join("hard.txt");
        link_checked_nofollow(&src, &hard).expect("checked link");
        let a = stat_checked_nofollow(&src, false).expect("stat src");
        let b = stat_checked_nofollow(&hard, false).expect("stat hard");
        assert_eq!((a.dev, a.ino), (b.dev, b.ino));
        ensure_link_checked_nofollow(&src, &hard).expect("ensure_link idempotent");
        // Symlink stored verbatim; readlink through the pinned parent.
        let link = root.join("link.txt");
        symlink_checked_nofollow(Path::new("src.txt"), &link, None).expect("checked symlink");
        assert_eq!(
            readlink_checked_nofollow(&link).expect("readlink checked"),
            PathBuf::from("src.txt")
        );
        ensure_symlink_checked_nofollow(Path::new("src.txt"), &link)
            .expect("ensure_symlink idempotent");
        // vael-style temp creation inside the pinned parent.
        let tmp_file = mktemp_checked_nofollow(super::super::parity::MakeTempOptions {
            dir: Some(root.to_path_buf()),
            prefix: "tmp-".into(),
            suffix: ".txt".into(),
        })
        .expect("checked mktemp");
        assert!(tmp_file.is_file());
        assert_eq!(tmp_file.parent(), Some(root.as_path()));
        let tmp_name = tmp_file.file_name().expect("tmp name").to_string_lossy();
        assert!(
            tmp_name.starts_with("tmp-") && tmp_name.ends_with(".txt"),
            "{tmp_name}"
        );
        let tmp_dir = mkdtemp_checked_nofollow(super::super::parity::MakeTempOptions {
            dir: Some(root.to_path_buf()),
            prefix: "d-".into(),
            suffix: String::new(),
        })
        .expect("checked mkdtemp");
        assert!(tmp_dir.is_dir());
        // node-style prefix temp creation inside the pinned parent.
        let (stem_file, stem_path) =
            mkstemp_prefix_checked_nofollow(&root.join("pfx-")).expect("checked mkstemp prefix");
        drop(stem_file);
        assert!(stem_path.is_file());
        assert_eq!(stem_path.parent(), Some(root.as_path()));
        assert!(
            stem_path
                .file_name()
                .expect("stem name")
                .to_string_lossy()
                .starts_with("pfx-")
        );
        let pdir =
            mkdtemp_prefix_checked_nofollow(&root.join("pdir-")).expect("checked mkdtemp prefix");
        assert!(pdir.is_dir());
        // Checked walk materializes from the pinned root stack.
        let entries =
            walk_checked_nofollow(&root, &super::super::walk::NativeWalkOptions::default())
                .expect("checked walk");
        assert!(entries.iter().any(|e| {
            e.is_directory && e.name == "src.txt"
                || e.name
                    == root
                        .file_name()
                        .expect("root name")
                        .to_string_lossy()
                        .as_ref()
        }));
        assert!(entries.iter().any(|e| e.name == "src.txt" && e.is_file));
        assert!(entries.iter().any(|e| e.name == "link.txt" && e.is_symlink));
    }

    /// Windows checked operations (Phase 6) are reparse-safe: regular
    /// entries open/stat/list/walk successfully through verified
    /// handles, while a symlink leaf is denied with `PolicyDenied`
    /// carrying the canonical `fs:*` verb.
    #[cfg(windows)]
    #[test]
    fn checked_operations_reparse_safe_on_windows() {
        let dir = tempfile::tempdir().expect("tempdir");
        // Strip the `\\?\` verbatim prefix `canonicalize` produces so
        // the fixture exercises the supported non-verbatim path
        // contract (Rev #8).
        let root = strip_windows_verbatim_prefix(
            &std::fs::canonicalize(dir.path()).expect("canonical tempdir"),
        );
        std::fs::write(root.join("real.txt"), b"data").unwrap();
        let read_opts = CheckedOpenOptions {
            read: true,
            ..Default::default()
        };
        let mut file =
            open_checked_nofollow(&root.join("real.txt"), &read_opts).expect("regular open");
        use std::io::Read as _;
        let mut text = String::new();
        file.read_to_string(&mut text).expect("read");
        assert_eq!(text, "data");
        let info = stat_checked_nofollow(&root.join("real.txt"), false).expect("stat regular");
        assert!(info.is_file);
        let (parent, leaf) = open_parent_dir_nofollow(&root.join("real.txt")).expect("open parent");
        assert_eq!(leaf, "real.txt");
        drop(parent);
        let entries = read_dir_checked_nofollow(&root).expect("read_dir regular");
        assert!(entries.iter().any(|e| e.name == "real.txt" && e.is_file));
        let recursive = read_dir_recursive_checked_nofollow(&root).expect("recursive read_dir");
        assert!(recursive.iter().any(|e| e.name == "real.txt" && e.is_file));
        let walked =
            walk_checked_nofollow(&root, &super::super::walk::NativeWalkOptions::default())
                .expect("walk regular");
        assert!(walked.iter().any(|e| e.name == "real.txt" && e.is_file));
        // A regular file is not a link.
        assert!(readlink_checked_nofollow(&root.join("real.txt")).is_err());
        // Symlink creation is privilege-gated on Windows; when it
        // succeeds, the checked open must deny the leaf.
        if std::os::windows::fs::symlink_file(root.join("real.txt"), root.join("link.txt")).is_ok()
        {
            let err = open_checked_nofollow(&root.join("link.txt"), &read_opts)
                .expect_err("symlink leaf must be denied");
            assert_eq!(err.code(), crate::fs::FsErrorCode::PolicyDenied);
            match &err {
                FsError::PolicyDenied { verb } => assert_eq!(*verb, "fs:read"),
                other => panic!("expected PolicyDenied, got {other:?}"),
            }
            // A write-mode open must also deny before modifying through
            // the link.
            let write_opts = CheckedOpenOptions {
                write: true,
                ..CheckedOpenOptions::default()
            };
            let err = open_checked_nofollow(&root.join("link.txt"), &write_opts)
                .expect_err("symlink write open must be denied");
            assert_eq!(err.code(), crate::fs::FsErrorCode::PolicyDenied);
        }

        // Held directory ancestor pins block rename of the pinned
        // parent directory while open (`FILE_SHARE_DELETE` omitted with
        // `FILE_READ_DATA`).
        let sub = root.join("pinned-dir");
        std::fs::create_dir(&sub).unwrap();
        let target_in_sub = sub.join("child.txt");
        let _pins = win_verify_ancestors(&target_in_sub, "fs:read").expect("verify ancestors");
        assert!(
            std::fs::rename(&sub, root.join("renamed-dir")).is_err(),
            "held ancestor pin must block rename of pinned directory"
        );
        drop(_pins);
        std::fs::rename(&sub, root.join("renamed-dir")).expect("rename succeeds after pin drop");

        // `win_verify_opened` rejects canonical/alias divergence (such
        // as `..` or non-matching expected paths).
        let opened = open_checked_nofollow(&root.join("real.txt"), &read_opts).expect("open");
        assert_eq!(
            win_verify_opened(&opened, &root.join("other.txt"), "fs:read")
                .expect_err("mismatched expected path denied")
                .code(),
            crate::fs::FsErrorCode::PolicyDenied
        );
    }

    #[test]
    fn win_83_short_component_detection() {
        assert!(is_win_83_short_component("RUNNER~1"));
        assert!(is_win_83_short_component("PROGRA~2.TXT"));
        assert!(!is_win_83_short_component("runneradmin"));
        assert!(!is_win_83_short_component("foo~bar"));
        assert!(!is_win_83_short_component("trailing~"));
    }

    #[cfg(windows)]
    #[test]
    fn win_verify_opened_allows_same_drive_83_short_name_and_rejects_mismatch() {
        // Same-drive 8.3 short-name expansion (`RUNNER~1` -> `runneradmin`)
        // matches when all other components and drive letter match.
        let actual = Path::new(r"C:\Users\runneradmin\AppData\Local\Temp\file.txt");
        let short_same_drive = Path::new(r"C:\Users\RUNNER~1\AppData\Local\Temp\file.txt");
        assert!(win_path_matches_expected(actual, short_same_drive));

        // Different drive (`subst` `Z:` -> `C:`) must fail closed even when
        // an 8.3 component is present.
        let diff_drive = Path::new(r"Z:\Users\RUNNER~1\AppData\Local\Temp\file.txt");
        assert!(!win_path_matches_expected(actual, diff_drive));

        // Non-8.3 component mismatch on the same drive must fail closed.
        let non_83_mismatch = Path::new(r"C:\Users\RUNNER~1\Other\Local\Temp\file.txt");
        assert!(!win_path_matches_expected(actual, non_83_mismatch));

        // Parent traversal or different component count must fail closed.
        let parent_dir = Path::new(r"C:\Users\RUNNER~1\AppData\Local\Temp\..\Temp\file.txt");
        assert!(!win_path_matches_expected(actual, parent_dir));
        let shorter = Path::new(r"C:\Users\RUNNER~1\Temp\file.txt");
        assert!(!win_path_matches_expected(actual, shorter));

        // End-to-end check on raw `tempfile::tempdir()` (which carries
        // `RUNNER~1` on GitHub Actions Windows runners) and `win_verify_opened`
        // failing closed on a different drive.
        let raw_dir = tempfile::tempdir().expect("tempdir");
        let raw_file = raw_dir.path().join("probe.txt");
        std::fs::write(&raw_file, b"ok").unwrap();
        let read_opts = CheckedOpenOptions {
            read: true,
            ..Default::default()
        };
        let opened = open_checked_nofollow(&raw_file, &read_opts).expect("open raw temp path");
        win_verify_opened(&opened, &raw_file, "fs:read").expect("raw temp path verify");
        let listed = read_dir_checked_nofollow(raw_dir.path()).expect("list raw temp dir");
        assert!(listed.iter().any(|e| e.name == "probe.txt" && e.is_file));

        let other_drive = Path::new(r"Z:\Users\RUNNER~1\probe.txt");
        assert_eq!(
            win_verify_opened(&opened, other_drive, "fs:read")
                .expect_err("different drive must be denied")
                .code(),
            crate::fs::FsErrorCode::PolicyDenied
        );
    }
}

//! `link` / `unlink` for local npm packages (Bun-style, no `node_modules`).
//!
//! `vjs link` in a package directory registers that package's `name` in a
//! global registry (`$XDG_DATA_HOME/vaeljs/links.json`, falling back to
//! `~/.local/share/vaeljs/links.json` on Unix or
//! `%LOCALAPPDATA%/vaeljs/links.json` on Windows) mapping the name to the
//! canonical package directory. In a consumer project, `vjs link <pkg>`
//! resolves the registered package's entry point (`exports` root
//! `default`/`import`, else `module`, else `main`, else `index.js`, always
//! validated inside the package directory) and writes a `file:` URL mapping
//! for the bare package name into the project's `vael.jsonc` `imports`.
//! Both runtimes already resolve such `file:` mappings through
//! `vaeljs-manifest`'s `ImportResolver`, so `import x from "my-local-pkg"`
//! executes the live files in place: edits are seen immediately with no
//! reinstall step. `edit_string_member` / `remove_string_member` preserve
//! comments and formatting of the consumer manifest.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::Value;
use vaeljs_manifest::{
    MANIFEST_FILE_NAME, MANIFEST_FILE_NAMES, MANIFEST_JSON_FILE_NAME, Manifest, SpecifierKind,
    VAELJS_MANIFEST_JSON_FILE_NAME, discover_manifest, edit_string_member, read_regular_utf8,
    remove_string_member,
};

use crate::cas::read_bounded_regular_file;
use crate::exports::ACTIVE_CONDITIONS;
use crate::install::{InstallFailure, usage, write_if_unchanged};
use crate::package_json::{ExportsField, MAX_PACKAGE_JSON_BYTES, PackageJson};
use crate::specifier::PackageName;

/// File name of the global link registry.
pub const LINKS_FILE_NAME: &str = "links.json";
/// File name of the cross-process lock guarding registry read-modify-write.
pub const LINKS_LOCK_FILE_NAME: &str = "links.lock";
/// Maximum bytes accepted for the global link registry.
pub const MAX_LINKS_BYTES: usize = 1024 * 1024;
/// `package.json` file name read by register/unregister and entry resolution.
const PACKAGE_JSON: &str = "package.json";

static WRITE_SEQ: AtomicU64 = AtomicU64::new(1);

/// Arguments for [`link_packages`] and [`unlink_packages`].
#[derive(Clone, Debug)]
pub struct LinkOptions {
    /// Directory the command was run from.
    pub cwd: PathBuf,
    /// Explicit `--config` path naming a `vaeljs.jsonc`, `vaeljs.json`, `vael.jsonc`, or `vael.json`.
    pub config: Option<PathBuf>,
    /// Package names to link/unlink. Empty means register/unregister the
    /// package in `cwd` globally.
    pub packages: Vec<String>,
    /// Global registry path (`links.json`). Callers pass
    /// [`default_links_file_path`] in production and a temp path in tests.
    pub links_path: PathBuf,
}

impl Default for LinkOptions {
    fn default() -> Self {
        Self {
            cwd: PathBuf::new(),
            config: None,
            packages: Vec::new(),
            links_path: PathBuf::new(),
        }
    }
}

/// Result of [`link_packages`] / [`unlink_packages`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinkReport {
    /// Lines to print, one per affected package.
    pub stdout: String,
    /// Affected package names, in argument order.
    pub packages: Vec<String>,
}

/// Returns the global link registry path from environmental variables via
/// `get`: `$XDG_DATA_HOME/vaeljs/links.json` when `XDG_DATA_HOME` is a
/// non-empty absolute path, else `%LOCALAPPDATA%/vaeljs/links.json` when
/// `LOCALAPPDATA` is absolute, else `$HOME/.local/share/vaeljs/links.json`
/// (or the `USERPROFILE` equivalent). Relative or empty values are ignored,
/// matching XDG base-directory rules, so tests stay isolated by pointing
/// `XDG_DATA_HOME` (and `HOME`) at a temp directory.
pub fn links_file_path_from_env(get: &dyn Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    for var in ["XDG_DATA_HOME", "LOCALAPPDATA"] {
        if let Some(value) = get(var)
            && !value.is_empty()
        {
            let path = PathBuf::from(value);
            if path.is_absolute() {
                return Some(path.join("vaeljs").join(LINKS_FILE_NAME));
            }
        }
    }
    for var in ["HOME", "USERPROFILE"] {
        if let Some(value) = get(var)
            && !value.is_empty()
        {
            let path = PathBuf::from(value);
            if path.is_absolute() {
                return Some(
                    path.join(".local")
                        .join("share")
                        .join("vaeljs")
                        .join(LINKS_FILE_NAME),
                );
            }
        }
    }
    None
}

/// Returns the global link registry path for this process (see
/// [`links_file_path_from_env`]).
///
/// # Errors
///
/// Returns a usage failure when no data directory can be determined.
pub fn default_links_file_path() -> Result<PathBuf, InstallFailure> {
    links_file_path_from_env(&|name| std::env::var_os(name))
        .ok_or_else(|| usage("no data directory is configured; set XDG_DATA_HOME or HOME"))
}

/// Loads the global link registry at `path` (`name -> canonical directory`).
///
/// A missing file is an empty registry. A symlinked or non-regular file, an
/// oversized file, malformed JSON, an invalid package name, or a
/// non-absolute target path fails loudly.
///
/// # Errors
///
/// Returns [`InstallFailure::Runtime`] for a malformed registry and
/// [`InstallFailure::Usage`] never from a well-formed missing file.
pub fn load_links(path: &Path) -> Result<BTreeMap<String, PathBuf>, InstallFailure> {
    match fs::symlink_metadata(path) {
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            return Ok(BTreeMap::new());
        }
        Err(_) => {
            return Err(InstallFailure::Runtime(
                "could not read the link registry".to_owned(),
            ));
        }
        Ok(meta) if meta.file_type().is_symlink() || !meta.is_file() => {
            return Err(InstallFailure::Runtime(
                "the link registry is not a regular file".to_owned(),
            ));
        }
        Ok(_) => {}
    }
    let bytes = read_bounded_regular_file(path, None, MAX_LINKS_BYTES)
        .map_err(|_| InstallFailure::Runtime("could not read the link registry".to_owned()))?;
    let text = String::from_utf8(bytes)
        .map_err(|_| InstallFailure::Runtime("the link registry is not valid UTF-8".to_owned()))?;
    parse_links(&text)
}

fn parse_links(text: &str) -> Result<BTreeMap<String, PathBuf>, InstallFailure> {
    let value: Value = serde_json::from_str(text)
        .map_err(|_| InstallFailure::Runtime("the link registry is not valid JSON".to_owned()))?;
    let Some(object) = value.as_object() else {
        return Err(InstallFailure::Runtime(
            "the link registry must be a JSON object".to_owned(),
        ));
    };
    let mut out = BTreeMap::new();
    for (name, target) in object {
        PackageName::parse(name).map_err(|_| {
            InstallFailure::Runtime("the link registry contains an invalid package name".to_owned())
        })?;
        let Some(target) = target.as_str() else {
            return Err(InstallFailure::Runtime(
                "the link registry target must be a string path".to_owned(),
            ));
        };
        let path = PathBuf::from(target);
        if !path.is_absolute() {
            return Err(InstallFailure::Runtime(
                "the link registry target must be an absolute path".to_owned(),
            ));
        }
        out.insert(name.clone(), path);
    }
    Ok(out)
}

/// Atomically writes the registry at `path` (temp file in the same
/// directory, `0600` on Unix, sync, then rename; symlinked destinations are
/// refused), creating parent directories as needed.
///
/// Every key must be a valid [`PackageName`] and every target must be an
/// absolute path, so a caller cannot produce a registry that
/// [`load_links`] would reject as unreadable.
///
/// # Errors
///
/// Returns [`InstallFailure::Runtime`] for an invalid package name, a
/// non-absolute or non-UTF-8 target path, or a write failure.
pub fn store_links(path: &Path, links: &BTreeMap<String, PathBuf>) -> Result<(), InstallFailure> {
    let mut object = serde_json::Map::new();
    for (name, target) in links {
        PackageName::parse(name).map_err(|_| {
            InstallFailure::Runtime("the link registry contains an invalid package name".to_owned())
        })?;
        if !target.is_absolute() {
            return Err(InstallFailure::Runtime(
                "the link registry target must be an absolute path".to_owned(),
            ));
        }
        let Some(text) = target.to_str() else {
            return Err(InstallFailure::Runtime(
                "a linked package path is not valid UTF-8".to_owned(),
            ));
        };
        object.insert(name.clone(), serde_json::Value::String(text.to_owned()));
    }
    let mut body = serde_json::to_string_pretty(&serde_json::Value::Object(object))
        .map_err(|_| InstallFailure::Runtime("could not serialize the link registry".to_owned()))?;
    body.push('\n');
    if body.len() > MAX_LINKS_BYTES {
        return Err(InstallFailure::Runtime(
            "the link registry exceeds the size limit".to_owned(),
        ));
    }
    atomic_write(path, &body)
}

fn atomic_write(path: &Path, body: &str) -> Result<(), InstallFailure> {
    if let Some(meta) = fs::symlink_metadata(path).ok()
        && (meta.file_type().is_symlink() || !meta.is_file())
    {
        return Err(InstallFailure::Runtime(
            "refusing to write through a non-regular link registry".to_owned(),
        ));
    }
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent).map_err(|_| {
        InstallFailure::Runtime("could not create the link registry directory".to_owned())
    })?;
    let seq = WRITE_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp = parent.join(format!(
        ".{LINKS_FILE_NAME}.tmp.{}-{seq}",
        std::process::id()
    ));
    let write = (|| -> Result<(), InstallFailure> {
        let mut opts = OpenOptions::new();
        opts.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
            opts.custom_flags(libc::O_NOFOLLOW);
        }
        let mut file = opts.open(&tmp).map_err(|_| {
            InstallFailure::Runtime("could not create a temporary link registry file".to_owned())
        })?;
        file.write_all(body.as_bytes()).map_err(|_| {
            InstallFailure::Runtime("could not write a temporary link registry file".to_owned())
        })?;
        file.sync_data().map_err(|_| {
            InstallFailure::Runtime("could not sync a temporary link registry file".to_owned())
        })?;
        drop(file);
        fs::rename(&tmp, path).map_err(|_| {
            InstallFailure::Runtime("could not replace the link registry".to_owned())
        })?;
        Ok(())
    })();
    if write.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    write
}

/// Guard for the cross-process link-registry lock; released on drop.
struct LinksLock {
    _file: File,
}

/// Acquires the exclusive registry lock (`links.lock` next to `links_path`)
/// without following a symlink, matching `acquire_project_lock` in
/// `install.rs`. Unix uses `O_NOFOLLOW`; a symlinked lock path fails
/// closed. Contention fails loudly (`try_lock`) rather than blocking, so
/// concurrent `link`/`unlink` calls cannot overwrite each other's
/// read-modify-write of `links.json`.
fn acquire_links_lock(links_path: &Path) -> Result<LinksLock, InstallFailure> {
    let parent = links_path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent).map_err(|_| {
        InstallFailure::Runtime("could not create the link registry directory".to_owned())
    })?;
    let file = open_links_lock(&parent.join(LINKS_LOCK_FILE_NAME))?;
    match file.try_lock() {
        Ok(()) => Ok(LinksLock { _file: file }),
        Err(std::fs::TryLockError::WouldBlock) => Err(InstallFailure::Runtime(
            "the link registry is locked by another process".to_owned(),
        )),
        Err(std::fs::TryLockError::Error(_)) => Err(InstallFailure::Runtime(
            "could not lock the link registry".to_owned(),
        )),
    }
}

fn open_links_lock(path: &Path) -> Result<File, InstallFailure> {
    match fs::symlink_metadata(path) {
        Ok(meta) => refuse_links_lock_metadata(&meta)?,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
        Err(_) => {
            return Err(InstallFailure::Runtime(
                "could not open the link registry lock".to_owned(),
            ));
        }
    }
    let mut opts = OpenOptions::new();
    opts.read(true).write(true).create(true).truncate(false);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.custom_flags(libc::O_NOFOLLOW);
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
        opts.custom_flags(FILE_FLAG_OPEN_REPARSE_POINT);
    }
    let file = opts
        .open(path)
        .map_err(|_| InstallFailure::Runtime("could not open the link registry lock".to_owned()))?;
    let post = file
        .metadata()
        .map_err(|_| InstallFailure::Runtime("could not open the link registry lock".to_owned()))?;
    refuse_links_lock_metadata(&post)?;
    Ok(file)
}

fn refuse_links_lock_metadata(meta: &fs::Metadata) -> Result<(), InstallFailure> {
    if is_links_lock_symlink(meta) {
        return Err(InstallFailure::Runtime(
            "refusing to open a symlinked link registry lock".to_owned(),
        ));
    }
    if !meta.is_file() {
        return Err(InstallFailure::Runtime(
            "could not open the link registry lock".to_owned(),
        ));
    }
    Ok(())
}

fn is_links_lock_symlink(meta: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt as _;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;
        if (meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT) != 0 {
            return true;
        }
    }
    meta.file_type().is_symlink()
}

/// Reads and parses `package.json` in `dir`, failing loudly when it is
/// missing, unreadable, oversized, or invalid.
fn read_package_json(dir: &Path) -> Result<PackageJson, InstallFailure> {
    let path = dir.join(PACKAGE_JSON);
    let text = read_regular_utf8(&path, MAX_PACKAGE_JSON_BYTES).map_err(|err| {
        if err.kind() == std::io::ErrorKind::NotFound {
            usage("no package.json found; run this command in a package directory")
        } else {
            InstallFailure::Runtime(format!("could not read package.json: {err}"))
        }
    })?;
    PackageJson::parse_str(&text).map_err(|err| usage(err.to_string()))
}

/// Returns the validated package `name` declared by `package.json` in `dir`.
fn local_package_name(dir: &Path) -> Result<PackageName, InstallFailure> {
    let pkg = read_package_json(dir)?;
    let Some(name) = pkg.parsed_name().map_err(|err| usage(err.to_string()))? else {
        return Err(usage(
            "package.json has no `name`; a linkable package must declare one",
        ));
    };
    Ok(name)
}

/// Registers the package in `cwd` in the registry at `links_path`, returning
/// its validated name and canonical directory.
///
/// # Errors
///
/// Fails loudly when `cwd/package.json` is missing/invalid, has no valid
/// `name`, or the registry cannot be read or written.
pub fn register_local_package(
    cwd: &Path,
    links_path: &Path,
) -> Result<(PackageName, PathBuf), InstallFailure> {
    let canonical =
        fs::canonicalize(cwd).map_err(|_| usage("could not resolve the working directory"))?;
    let name = local_package_name(&canonical)?;
    let _lock = acquire_links_lock(links_path)?;
    let mut links = load_links(links_path)?;
    links.insert(name.to_string(), canonical.clone());
    store_links(links_path, &links)?;
    Ok((name, canonical))
}

/// Removes the package declared in `cwd` from the registry at `links_path`,
/// returning its name.
///
/// # Errors
///
/// Fails loudly when the package is not registered, `cwd/package.json`
/// is missing/invalid, or the registration points at a different
/// directory than the canonical `cwd` (another checkout's registration).
pub fn unregister_local_package(
    cwd: &Path,
    links_path: &Path,
) -> Result<PackageName, InstallFailure> {
    let canonical =
        fs::canonicalize(cwd).map_err(|_| usage("could not resolve the working directory"))?;
    let name = local_package_name(&canonical)?;
    let _lock = acquire_links_lock(links_path)?;
    let mut links = load_links(links_path)?;
    let Some(stored) = links.get(name.as_str()) else {
        return Err(usage(format!(
            "package `{name}` is not registered; run `vjs link` in its directory first"
        )));
    };
    if *stored != canonical {
        return Err(usage(format!(
            "package `{name}` is registered to a different directory ({}); refusing to unregister it from {} — run `vjs unlink` in the registered directory instead",
            stored.display(),
            canonical.display()
        )));
    }
    links.remove(name.as_str());
    store_links(links_path, &links)?;
    Ok(name)
}

enum RootEntry {
    Found(String),
    Blocked,
    Missing,
}

/// Resolves the `"."` entry of an `exports` field. Only the ESM conditions
/// [`ACTIVE_CONDITIONS`] (`vael`/`import`/`default`) are active, consulted
/// in JSON key order; `node` is never activated ahead of `import`,
/// matching vaeljs-npm's ESM resolution.
fn exports_root(field: &ExportsField) -> RootEntry {
    match field {
        ExportsField::String(value) => {
            if value.is_empty() {
                RootEntry::Missing
            } else {
                RootEntry::Found(value.clone())
            }
        }
        ExportsField::Null => RootEntry::Blocked,
        ExportsField::Array(items) => {
            for item in items {
                match exports_root(item) {
                    RootEntry::Found(value) => return RootEntry::Found(value),
                    RootEntry::Blocked => return RootEntry::Blocked,
                    RootEntry::Missing => {}
                }
            }
            RootEntry::Missing
        }
        ExportsField::Object(map) => {
            if let Some(root) = map.get(".") {
                return exports_root(root);
            }
            if map.keys().any(|key| key.starts_with('.')) {
                return RootEntry::Missing;
            }
            for (key, value) in map {
                if ACTIVE_CONDITIONS.contains(&key.as_str()) {
                    match exports_root(value) {
                        RootEntry::Found(found) => return RootEntry::Found(found),
                        RootEntry::Blocked => return RootEntry::Blocked,
                        RootEntry::Missing => {}
                    }
                }
            }
            RootEntry::Missing
        }
    }
}

/// Validates a package-relative entry candidate and returns its canonical
/// path, requiring it to exist as a file inside `target_dir` (canonical).
fn validate_entry(
    name: &PackageName,
    target_dir: &Path,
    raw: &str,
) -> Result<PathBuf, InstallFailure> {
    let escape = || {
        InstallFailure::Runtime(format!(
            "linked package `{name}` entry point escapes the package directory"
        ))
    };
    if raw.is_empty()
        || raw.contains('\\')
        || raw.chars().any(|c| c.is_control())
        || raw.starts_with('/')
        || has_drive_prefix(raw)
    {
        return Err(escape());
    }
    // Collapse repeated slashes, then strip leading "./" segments.
    let mut collapsed = String::with_capacity(raw.len());
    let mut prev_slash = false;
    for ch in raw.chars() {
        if ch == '/' {
            if prev_slash {
                continue;
            }
            prev_slash = true;
        } else {
            prev_slash = false;
        }
        collapsed.push(ch);
    }
    let mut rel = collapsed.as_str();
    while let Some(rest) = rel.strip_prefix("./") {
        rel = rest;
    }
    if rel.is_empty() || rel == "." {
        return Err(escape());
    }
    for segment in rel.split('/') {
        if segment.is_empty() || segment == "." || segment == ".." {
            return Err(escape());
        }
    }
    let joined = target_dir.join(rel);
    let canonical = fs::canonicalize(&joined).map_err(|_| {
        InstallFailure::Runtime(format!(
            "linked package `{name}` entry point does not exist inside the package directory"
        ))
    })?;
    if !canonical.is_file() || !canonical.starts_with(target_dir) {
        return Err(escape());
    }
    Ok(canonical)
}

fn has_drive_prefix(raw: &str) -> bool {
    let bytes = raw.as_bytes();
    bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':'
}

/// Resolves and validates the entry file of the linked package `name` whose
/// directory is `target_dir`, checking the directory's `package.json` `name`
/// matches `name`.
///
/// Entry order: `exports` root (ESM conditions `vael`/`import`/`default`
/// in key order, never `node`), else
/// `module`, else `main`, else `index.js`. The resolved entry must be an
/// existing file inside the (canonical) package directory; `..` escapes,
/// absolute targets, and symlink escapes fail loudly.
///
/// # Errors
///
/// Fails loudly on a missing directory or `package.json`, a name mismatch, a
/// blocked/unexported root, or an escaping/missing entry point.
pub fn resolve_linked_entry(
    name: &PackageName,
    target_dir: &Path,
) -> Result<PathBuf, InstallFailure> {
    let canonical = fs::canonicalize(target_dir).map_err(|_| {
        InstallFailure::Runtime(format!("linked package `{name}` directory is missing"))
    })?;
    if !canonical.is_dir() {
        return Err(InstallFailure::Runtime(format!(
            "linked package `{name}` directory is missing"
        )));
    }
    let pkg = read_package_json(&canonical)?;
    let declared = pkg.parsed_name().map_err(|err| usage(err.to_string()))?;
    match declared {
        Some(declared) if declared == *name => {}
        Some(declared) => {
            return Err(InstallFailure::Runtime(format!(
                "linked package `{name}` directory declares a different name (`{declared}`)"
            )));
        }
        None => {
            return Err(InstallFailure::Runtime(format!(
                "linked package `{name}` package.json declares no `name`"
            )));
        }
    }
    if let Some(exports) = &pkg.exports {
        return match exports_root(exports) {
            RootEntry::Found(raw) => validate_entry(name, &canonical, &raw),
            RootEntry::Blocked => Err(InstallFailure::Runtime(format!(
                "linked package `{name}` exports block the package root"
            ))),
            RootEntry::Missing => Err(InstallFailure::Runtime(format!(
                "linked package `{name}` exports do not provide a package root entry"
            ))),
        };
    }
    if let Some(raw) = pkg.module.as_deref().filter(|value| !value.is_empty()) {
        return validate_entry(name, &canonical, raw);
    }
    if let Some(raw) = pkg.main.as_deref().filter(|value| !value.is_empty()) {
        return validate_entry(name, &canonical, raw);
    }
    validate_entry(name, &canonical, "index.js")
}

/// A consumer manifest selected for a `link` / `unlink <pkg>` edit.
enum LinkTarget {
    Existing { path: PathBuf, text: String },
    Create { path: PathBuf, name: String },
}

fn manifest_allows_comments(path: &Path) -> bool {
    !matches!(
        path.file_name().and_then(|name| name.to_str()),
        Some(MANIFEST_JSON_FILE_NAME | VAELJS_MANIFEST_JSON_FILE_NAME)
    )
}

fn read_manifest_text(path: &Path) -> Result<String, InstallFailure> {
    read_regular_utf8(path, vaeljs_manifest::MAX_MANIFEST_BYTES).map_err(|err| {
        if err.kind() == std::io::ErrorKind::NotFound {
            usage("could not read the manifest: file not found")
        } else {
            usage("could not read the manifest")
        }
    })
}

/// Derives a manifest name for a newly created `vael.jsonc`: the consumer
/// `package.json` name when it is a valid scoped manifest name, else
/// `@app/<sanitized directory name>`.
fn create_manifest_name(cwd: &Path) -> Result<String, InstallFailure> {
    if let Ok(pkg) = read_package_json(cwd)
        && let Some(name) = pkg.name.as_deref()
        && vaeljs_manifest::PackageName::parse(name).is_ok()
    {
        return Ok(name.to_owned());
    }
    let base = cwd.file_name().and_then(|name| name.to_str()).unwrap_or("");
    let sanitized: String = base
        .chars()
        .map(|c| {
            if c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '-' | '_' | '.') {
                c
            } else if c.is_ascii_uppercase() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    let sanitized = sanitized.trim_matches(|c| matches!(c, '-' | '.' | '_'));
    if sanitized.is_empty()
        || !sanitized
            .bytes()
            .next()
            .is_some_and(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit())
    {
        return Err(usage(
            "could not derive a manifest name; write vael.jsonc yourself",
        ));
    }
    let candidate = format!("@app/{sanitized}");
    vaeljs_manifest::PackageName::parse(&candidate)
        .map_err(|_| usage("could not derive a manifest name; write vael.jsonc yourself"))?;
    Ok(candidate)
}

/// Selects the consumer manifest: explicit `--config`, else the discovered
/// `vaeljs.jsonc`/`vaeljs.json`/`vael.jsonc`/`vael.json`, else (when
/// `allow_create`) a new `vael.jsonc`
/// in `cwd`. A discovered workspace-root manifest is only adopted from the
/// root itself.
fn select_link_target(
    options: &LinkOptions,
    allow_create: bool,
) -> Result<LinkTarget, InstallFailure> {
    if let Some(config) = &options.config {
        let Some(name) = config.file_name().and_then(|name| name.to_str()) else {
            return Err(usage(
                "`--config` must name vaeljs.jsonc, vaeljs.json, vael.jsonc, or vael.json",
            ));
        };
        if !MANIFEST_FILE_NAMES.contains(&name) {
            return Err(usage(
                "`link` and `unlink` write vaeljs.jsonc, vaeljs.json, vael.jsonc, or vael.json imports; `--config` must name vaeljs.jsonc, vaeljs.json, vael.jsonc, or vael.json",
            ));
        }
        let text = read_manifest_text(config)?;
        return Ok(LinkTarget::Existing {
            path: config.clone(),
            text,
        });
    }
    if let Some(found) =
        discover_manifest(&options.cwd, None).map_err(|err| usage(err.to_string()))?
    {
        let adopt = if found.manifest.workspaces.is_empty() {
            true
        } else {
            let cwd_canonical = fs::canonicalize(&options.cwd).ok();
            cwd_canonical.as_deref() == Some(found.dir.as_path())
        };
        if adopt {
            let text = read_manifest_text(&found.path)?;
            return Ok(LinkTarget::Existing {
                path: found.path,
                text,
            });
        }
    }
    if !allow_create {
        return Err(usage(
            "no vaeljs.jsonc, vaeljs.json, vael.jsonc, or vael.json found for this project; create one or pass `--config <path>`",
        ));
    }
    let name = create_manifest_name(&options.cwd)?;
    Ok(LinkTarget::Create {
        path: options.cwd.join(MANIFEST_FILE_NAME),
        name,
    })
}

fn render_created_link_manifest(name: &str, mappings: &[(String, String)]) -> String {
    let name = serde_json::to_string(name).unwrap_or_else(|_| "\"\"".to_owned());
    let mut imports = String::new();
    for (index, (key, value)) in mappings.iter().enumerate() {
        if index > 0 {
            imports.push_str(",\n");
        }
        let key = serde_json::to_string(key).unwrap_or_else(|_| "\"\"".to_owned());
        let value = serde_json::to_string(value).unwrap_or_else(|_| "\"\"".to_owned());
        imports.push_str(&format!("    {key}: {value}"));
    }
    format!("{{\n  \"name\": {name},\n  \"imports\": {{\n{imports}\n  }}\n}}\n")
}

fn parse_package_names(packages: &[String]) -> Result<Vec<PackageName>, InstallFailure> {
    let mut out = Vec::with_capacity(packages.len());
    for raw in packages {
        let name = PackageName::parse(raw).map_err(|_| {
            usage("link and unlink take bare package names (`name` or `@scope/name`)")
        })?;
        out.push(name);
    }
    Ok(out)
}

/// Returns the kind of the existing `imports` entry for `package` in the
/// consumer manifest `text`, or `None` when there is no such entry. A link
/// entry is exactly a `file:` URL ([`SpecifierKind::FileUrl`]); anything
/// else (`npm:`, `jsr:`, a path, ...) is not a link and must not be
/// silently overwritten or removed by `link`/`unlink`.
fn existing_import_kind(
    path: &Path,
    text: &str,
    package: &str,
) -> Result<Option<SpecifierKind>, InstallFailure> {
    let manifest = Manifest::parse_for_path(path, text).map_err(|err| usage(err.to_string()))?;
    Ok(manifest.imports.get(package).map(|target| target.kind()))
}

/// Links packages: with no packages, registers the package in `cwd`
/// globally; with package names, writes each registered package's entry
/// `file:` URL into the consumer manifest's `imports`.
///
/// # Errors
///
/// Fails loudly (writing nothing) when a package is not registered, its
/// directory is missing, its declared name mismatches, its entry point
/// escapes the package directory, the consumer manifest already maps the
/// package to a non-`file:` dependency, or the manifest cannot be read
/// or edited.
pub fn link_packages(options: &LinkOptions) -> Result<LinkReport, InstallFailure> {
    if options.packages.is_empty() {
        let (name, dir) = register_local_package(&options.cwd, &options.links_path)?;
        let dir_text = dir.to_string_lossy();
        return Ok(LinkReport {
            stdout: format!("linked {name} -> {dir_text}\n"),
            packages: vec![name.to_string()],
        });
    }
    let names = parse_package_names(&options.packages)?;
    let links = load_links(&options.links_path)?;
    // Resolve every entry first so a failure leaves the manifest untouched.
    let mut mappings: Vec<(String, String)> = Vec::with_capacity(names.len());
    for name in &names {
        let Some(dir) = links.get(name.as_str()) else {
            return Err(usage(format!(
                "package `{name}` is not registered; run `vjs link` in its directory first"
            )));
        };
        let entry = resolve_linked_entry(name, dir)?;
        let url = url::Url::from_file_path(&entry).map_err(|()| {
            InstallFailure::Runtime(format!(
                "linked package `{name}` entry is not a valid file path"
            ))
        })?;
        mappings.push((name.to_string(), url.to_string()));
    }
    let target = select_link_target(options, true)?;
    let mut lines = Vec::with_capacity(mappings.len());
    match &target {
        LinkTarget::Create { path, name } => {
            let body = render_created_link_manifest(name, &mappings);
            Manifest::parse_for_path(path, &body).map_err(|err| usage(err.to_string()))?;
            write_if_unchanged(path, None, &body)?;
        }
        LinkTarget::Existing { path, text } => {
            // Non-destructive: refuse to overwrite an existing non-`file:`
            // dependency entry. Re-linking an existing `file:` link is
            // idempotent and allowed.
            for (key, _) in &mappings {
                if let Some(kind) = existing_import_kind(path, text, key)?
                    && kind != SpecifierKind::FileUrl
                {
                    return Err(usage(format!(
                        "package `{key}` already has a non-`file:` entry in the project `imports`; remove it first (e.g. `vjs remove {key}`) before linking"
                    )));
                }
            }
            let allow_comments = manifest_allows_comments(path);
            let mut current = text.clone();
            for (key, value) in &mappings {
                current = edit_string_member(&current, &["imports"], key, value, allow_comments)
                    .map_err(|err| usage(err.to_string()))?;
            }
            if current != *text {
                Manifest::parse_for_path(path, &current).map_err(|err| usage(err.to_string()))?;
                write_if_unchanged(path, Some(text.as_bytes()), &current)?;
            }
        }
    }
    for (key, value) in &mappings {
        lines.push(format!("linked {key} -> {value}"));
    }
    let mut stdout = lines.join("\n");
    stdout.push('\n');
    Ok(LinkReport {
        stdout,
        packages: names.iter().map(|name| name.to_string()).collect(),
    })
}

/// Unlinks packages: with no packages, unregisters the package in `cwd`
/// globally; with package names, removes each mapping from the consumer
/// manifest's `imports`.
///
/// # Errors
///
/// Fails loudly (writing nothing) when the package is not registered, is
/// not linked in the consumer manifest, its `imports` entry is a
/// non-`file:` dependency, or the manifest cannot be edited.
pub fn unlink_packages(options: &LinkOptions) -> Result<LinkReport, InstallFailure> {
    if options.packages.is_empty() {
        let name = unregister_local_package(&options.cwd, &options.links_path)?;
        return Ok(LinkReport {
            stdout: format!("unlinked {name}\n"),
            packages: vec![name.to_string()],
        });
    }
    let names = parse_package_names(&options.packages)?;
    let target = select_link_target(options, false)?;
    let LinkTarget::Existing { path, text } = &target else {
        return Err(usage(
            "no vaeljs.jsonc, vaeljs.json, vael.jsonc, or vael.json found for this project; create one or pass `--config <path>`",
        ));
    };
    // Non-destructive: refuse to remove an existing non-`file:` entry;
    // that is a regular dependency, not a link.
    for name in &names {
        if let Some(kind) = existing_import_kind(path, text, name.as_str())?
            && kind != SpecifierKind::FileUrl
        {
            return Err(usage(format!(
                "package `{name}` is not a linked package: its `imports` entry is not a `file:` link; use `vjs remove {name}` instead"
            )));
        }
    }
    let allow_comments = manifest_allows_comments(path);
    let mut current = text.clone();
    for name in &names {
        current = remove_string_member(&current, &["imports"], name.as_str(), allow_comments)
            .map_err(|_| {
                usage(format!(
                    "package `{name}` is not linked in the project imports; refusing to unlink it"
                ))
            })?;
    }
    if current != *text {
        Manifest::parse_for_path(path, &current).map_err(|err| usage(err.to_string()))?;
        write_if_unchanged(path, Some(text.as_bytes()), &current)?;
    }
    let mut stdout = String::new();
    for name in &names {
        stdout.push_str(&format!("unlinked {name}\n"));
    }
    Ok(LinkReport {
        stdout,
        packages: names.iter().map(|name| name.to_string()).collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(dir: &Path, rel: &str, body: &str) {
        let path = dir.join(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, body).unwrap();
    }

    fn tempdir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "vaeljs-link-test-{}-{tag}-{}",
            std::process::id(),
            WRITE_SEQ.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn make_package(dir: &Path, body: &str, rel: &str, code: &str) {
        write(dir, "package.json", body);
        write(dir, rel, code);
    }

    #[test]
    fn links_file_path_honours_xdg_and_fallbacks() {
        fn env_from(map: &[(&str, &str)]) -> impl Fn(&str) -> Option<OsString> {
            let owned: Vec<(String, String)> = map
                .iter()
                .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
                .collect();
            move |key: &str| {
                owned
                    .iter()
                    .find(|(name, _)| name == key)
                    .map(|(_, value)| OsString::from(value))
            }
        }
        let get = env_from;
        // Absolute roots differ by platform: `/data` is not absolute on
        // Windows (no drive letter), so use drive-letter roots there.
        #[cfg(windows)]
        let (data_root, home_root, local_root) = (r"C:\data", r"C:\home\u", r"C:\local");
        #[cfg(not(windows))]
        let (data_root, home_root, local_root) = ("/data", "/home/u", "/local");
        assert_eq!(
            links_file_path_from_env(&get(&[("XDG_DATA_HOME", data_root), ("HOME", home_root),])),
            Some(PathBuf::from(data_root).join("vaeljs").join("links.json"))
        );
        // Relative XDG is ignored (XDG spec); falls back to HOME.
        assert_eq!(
            links_file_path_from_env(&get(&[("XDG_DATA_HOME", "rel"), ("HOME", home_root),])),
            Some(
                PathBuf::from(home_root)
                    .join(".local")
                    .join("share")
                    .join("vaeljs")
                    .join("links.json")
            )
        );
        assert_eq!(
            links_file_path_from_env(&get(&[("LOCALAPPDATA", local_root)])),
            Some(PathBuf::from(local_root).join("vaeljs").join("links.json"))
        );
        assert_eq!(links_file_path_from_env(&get(&[])), None);
        let _: &dyn Fn(&str) -> Option<OsString> = &get(&[]);
    }

    #[test]
    fn register_and_unregister_round_trip_and_failures() {
        let root = tempdir("register");
        let pkg_dir = root.join("my-pkg");
        make_package(
            &pkg_dir,
            r#"{"name":"my-pkg","version":"1.0.0","type":"module","exports":"./index.js"}"#,
            "index.js",
            "export const value = 1;\n",
        );
        let links_path = root.join("data").join("vaeljs").join("links.json");
        let (name, canonical) = register_local_package(&pkg_dir, &links_path).unwrap();
        assert_eq!(name.as_str(), "my-pkg");
        let loaded = load_links(&links_path).unwrap();
        assert_eq!(loaded.get("my-pkg"), Some(&canonical));
        // Registry file is written atomically with owner-only mode.
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                fs::metadata(&links_path).unwrap().permissions().mode() & 0o777,
                0o600
            );
        }
        // Unregistering twice fails loudly.
        assert_eq!(
            unregister_local_package(&pkg_dir, &links_path)
                .unwrap()
                .as_str(),
            "my-pkg"
        );
        assert!(load_links(&links_path).unwrap().is_empty());
        let err = unregister_local_package(&pkg_dir, &links_path).unwrap_err();
        assert!(err.to_string().contains("my-pkg"), "{err}");
        // Missing package.json fails loudly.
        let empty = root.join("empty");
        fs::create_dir_all(&empty).unwrap();
        assert!(register_local_package(&empty, &links_path).is_err());
        // Missing/invalid name fails loudly.
        let noname = root.join("noname");
        make_package(
            &noname,
            r#"{"version":"1.0.0"}"#,
            "index.js",
            "export {};\n",
        );
        assert!(register_local_package(&noname, &links_path).is_err());
        let badname = root.join("badname");
        make_package(
            &badname,
            r#"{"name":"Not A Name"}"#,
            "index.js",
            "export {};\n",
        );
        assert!(register_local_package(&badname, &links_path).is_err());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn entry_resolution_exports_module_main_and_index() {
        let root = tempdir("entry");
        let cases: Vec<(&str, &str, &str)> = vec![
            (
                "exports-string",
                r#"{"name":"p","exports":"./esm.mjs"}"#,
                "esm.mjs",
            ),
            (
                "exports-cond",
                r#"{"name":"p","exports":{".":{"import":"./imp.mjs","default":"./def.mjs"}}}"#,
                "imp.mjs",
            ),
            (
                "module-field",
                r#"{"name":"p","module":"./mod.mjs","main":"./cjs.cjs"}"#,
                "mod.mjs",
            ),
            (
                "main-field",
                r#"{"name":"p","main":"./main.cjs"}"#,
                "main.cjs",
            ),
            ("index-fallback", r#"{"name":"p"}"#, "index.js"),
        ];
        for (tag, manifest, rel) in cases {
            let dir = root.join(tag);
            make_package(&dir, manifest, rel, "export {};\n");
            // Ensure sibling candidates from other cases do not mask order.
            write(&dir, "index.js", "export {};\n");
            let name = PackageName::parse("p").unwrap();
            let entry = resolve_linked_entry(&name, &dir).unwrap();
            assert_eq!(
                entry,
                fs::canonicalize(dir.join(rel)).unwrap(),
                "case {tag}"
            );
        }
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn entry_resolution_rejects_escape_mismatch_and_missing() {
        let root = tempdir("escape");
        let name = PackageName::parse("p").unwrap();
        // Escaping exports entry.
        let dir = root.join("escape");
        make_package(
            &dir,
            r#"{"name":"p","exports":"./../outside.js","main":"./index.js"}"#,
            "index.js",
            "export {};\n",
        );
        write(&root, "outside.js", "export {};\n");
        let err = resolve_linked_entry(&name, &dir).unwrap_err();
        assert!(err.to_string().contains("escapes"), "{err}");
        // Absolute entry.
        let abs = root.join("abs");
        make_package(
            &abs,
            r#"{"name":"p","main":"/etc/passwd"}"#,
            "index.js",
            "export {};\n",
        );
        assert!(resolve_linked_entry(&name, &abs).is_err());
        // Name mismatch.
        let mismatch = root.join("mismatch");
        make_package(
            &mismatch,
            r#"{"name":"other","main":"./index.js"}"#,
            "index.js",
            "export {};\n",
        );
        let err = resolve_linked_entry(&name, &mismatch).unwrap_err();
        assert!(err.to_string().contains("other"), "{err}");
        // Missing directory.
        let err = resolve_linked_entry(&name, &root.join("nope")).unwrap_err();
        assert!(err.to_string().contains("missing"), "{err}");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn link_and_unlink_consumer_manifest_preserves_comments() {
        let root = tempdir("consumer");
        let pkg_dir = root.join("my-local-pkg");
        make_package(
            &pkg_dir,
            r#"{"name":"my-local-pkg","type":"module","exports":"./index.js"}"#,
            "index.js",
            "export const value = 1;\n",
        );
        let links_path = root.join("links.json");
        register_local_package(&pkg_dir, &links_path).unwrap();

        let consumer = root.join("app");
        fs::create_dir_all(&consumer).unwrap();
        write(
            &consumer,
            "vael.jsonc",
            "{\n  // keep comment\n  \"name\": \"@app/demo\",\n  \"imports\": {\n    \"kept\": \"npm:kept@1.0.0\"\n  }\n}\n",
        );
        let report = link_packages(&LinkOptions {
            cwd: consumer.clone(),
            config: None,
            packages: vec!["my-local-pkg".to_owned()],
            links_path: links_path.clone(),
        })
        .unwrap();
        assert!(report.stdout.contains("my-local-pkg"), "{}", report.stdout);
        let edited = fs::read_to_string(consumer.join("vael.jsonc")).unwrap();
        assert!(edited.contains("// keep comment"), "{edited}");
        assert!(edited.contains("\"kept\""), "{edited}");
        let manifest = Manifest::parse(&edited).unwrap();
        let target = manifest.imports.get("my-local-pkg").expect("mapping");
        assert!(target.canonical().starts_with("file://"), "{target}");
        assert!(target.canonical().ends_with("/index.js"), "{target}");

        // Live edit: rewriting the linked file is visible without re-linking
        // because the mapping points at the live directory.
        write(&pkg_dir, "index.js", "export const value = 2;\n");
        let edited_again = fs::read_to_string(consumer.join("vael.jsonc")).unwrap();
        assert_eq!(edited_again, edited);

        // Unregistered package fails loudly and writes nothing.
        let before = fs::read_to_string(consumer.join("vael.jsonc")).unwrap();
        let err = link_packages(&LinkOptions {
            cwd: consumer.clone(),
            config: None,
            packages: vec!["ghost-pkg".to_owned()],
            links_path: links_path.clone(),
        })
        .unwrap_err();
        assert!(err.to_string().contains("ghost-pkg"), "{err}");
        assert!(err.to_string().contains("not registered"), "{err}");
        assert_eq!(
            fs::read_to_string(consumer.join("vael.jsonc")).unwrap(),
            before
        );

        // Unlink removes the mapping, keeps the comment, and the registry
        // entry survives (project-local unlink only).
        unlink_packages(&LinkOptions {
            cwd: consumer.clone(),
            config: None,
            packages: vec!["my-local-pkg".to_owned()],
            links_path: links_path.clone(),
        })
        .unwrap();
        let edited = fs::read_to_string(consumer.join("vael.jsonc")).unwrap();
        assert!(!edited.contains("my-local-pkg"), "{edited}");
        assert!(edited.contains("// keep comment"), "{edited}");
        assert!(
            load_links(&links_path)
                .unwrap()
                .contains_key("my-local-pkg")
        );
        // Second unlink fails loudly.
        let err = unlink_packages(&LinkOptions {
            cwd: consumer.clone(),
            config: None,
            packages: vec!["my-local-pkg".to_owned()],
            links_path: links_path.clone(),
        })
        .unwrap_err();
        assert!(err.to_string().contains("my-local-pkg"), "{err}");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn link_rejects_commented_strict_json_manifest() {
        let root = tempdir("strict-json-link");
        let pkg_dir = root.join("my-local-pkg");
        make_package(
            &pkg_dir,
            r#"{"name":"my-local-pkg","type":"module","exports":"./index.js"}"#,
            "index.js",
            "export const value = 1;\n",
        );
        let links_path = root.join("links.json");
        register_local_package(&pkg_dir, &links_path).unwrap();
        let consumer = root.join("app");
        fs::create_dir_all(&consumer).unwrap();
        let original = "{\n  // not allowed in JSON\n  \"name\": \"@app/demo\"\n}\n";
        write(&consumer, "vaeljs.json", original);
        let err = link_packages(&LinkOptions {
            cwd: consumer.clone(),
            config: None,
            packages: vec!["my-local-pkg".to_owned()],
            links_path,
        })
        .unwrap_err();
        assert!(
            err.to_string().contains("comments are not allowed"),
            "{err}"
        );
        assert_eq!(
            fs::read_to_string(consumer.join("vaeljs.json")).unwrap(),
            original
        );
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn link_creates_manifest_when_missing() {
        let root = tempdir("create");
        let pkg_dir = root.join("p");
        make_package(
            &pkg_dir,
            r#"{"name":"p","type":"module","main":"./index.js"}"#,
            "index.js",
            "export {};\n",
        );
        let links_path = root.join("links.json");
        register_local_package(&pkg_dir, &links_path).unwrap();
        let consumer = root.join("my-app");
        fs::create_dir_all(&consumer).unwrap();
        link_packages(&LinkOptions {
            cwd: consumer.clone(),
            config: None,
            packages: vec!["p".to_owned()],
            links_path,
        })
        .unwrap();
        let created = fs::read_to_string(consumer.join("vael.jsonc")).unwrap();
        let manifest = Manifest::parse(&created).unwrap();
        assert_eq!(manifest.name.as_str(), "@app/my-app");
        assert!(manifest.imports.get("p").is_some(), "{created}");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn store_links_rejects_invalid_name_and_relative_path() {
        let root = tempdir("store-validation");
        let links_path = root.join("links.json");
        let mut bad_name = BTreeMap::new();
        bad_name.insert("Not A Name".to_owned(), root.join("some-pkg"));
        let err = store_links(&links_path, &bad_name).unwrap_err();
        assert!(err.to_string().contains("invalid package name"), "{err}");
        assert!(!links_path.exists());
        let mut relative = BTreeMap::new();
        relative.insert("good-pkg".to_owned(), PathBuf::from("relative/path"));
        let err = store_links(&links_path, &relative).unwrap_err();
        assert!(
            err.to_string().contains("must be an absolute path"),
            "{err}"
        );
        assert!(!links_path.exists());
        // A valid map still round-trips.
        let mut valid = BTreeMap::new();
        valid.insert("good-pkg".to_owned(), root.join("some-pkg"));
        store_links(&links_path, &valid).unwrap();
        assert_eq!(load_links(&links_path).unwrap(), valid);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn link_refuses_to_overwrite_npm_dependency_but_relinks_file_url() {
        let root = tempdir("link-provenance");
        let pkg_dir = root.join("dep-pkg");
        make_package(
            &pkg_dir,
            r#"{"name":"dep-pkg","type":"module","exports":"./index.js"}"#,
            "index.js",
            "export {};\n",
        );
        let links_path = root.join("links.json");
        register_local_package(&pkg_dir, &links_path).unwrap();
        let consumer = root.join("app");
        fs::create_dir_all(&consumer).unwrap();
        let original = "{\n  \"name\": \"@app/demo\",\n  \"imports\": {\n    \"dep-pkg\": \"npm:dep-pkg@1.0.0\"\n  }\n}\n";
        write(&consumer, "vael.jsonc", original);
        let err = link_packages(&LinkOptions {
            cwd: consumer.clone(),
            config: None,
            packages: vec!["dep-pkg".to_owned()],
            links_path: links_path.clone(),
        })
        .unwrap_err();
        assert!(err.to_string().contains("remove it first"), "{err}");
        assert!(err.to_string().contains("dep-pkg"), "{err}");
        assert_eq!(
            fs::read_to_string(consumer.join("vael.jsonc")).unwrap(),
            original
        );
        // Updating an existing `file:` link idempotently is allowed.
        // Build the URL via `Url::from_file_path` so it is a valid local
        // `file:` URL on Windows too (`file:///elsewhere/index.js` has
        // no drive letter and fails `to_file_path()` there).
        #[cfg(windows)]
        let elsewhere = PathBuf::from(r"C:\elsewhere\index.js");
        #[cfg(not(windows))]
        let elsewhere = PathBuf::from("/elsewhere/index.js");
        let elsewhere_url = url::Url::from_file_path(&elsewhere)
            .expect("elsewhere path converts to a file URL")
            .to_string();
        let existing_file = format!(
            "{{\n  \"name\": \"@app/demo\",\n  \"imports\": {{\n    \"dep-pkg\": \"{elsewhere_url}\"\n  }}\n}}\n"
        );
        write(&consumer, "vael.jsonc", &existing_file);
        link_packages(&LinkOptions {
            cwd: consumer.clone(),
            config: None,
            packages: vec!["dep-pkg".to_owned()],
            links_path,
        })
        .unwrap();
        let edited = fs::read_to_string(consumer.join("vael.jsonc")).unwrap();
        let manifest = Manifest::parse(&edited).unwrap();
        let target = manifest.imports.get("dep-pkg").expect("mapping");
        assert!(target.canonical().starts_with("file://"), "{target}");
        assert!(target.canonical().ends_with("/index.js"), "{target}");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn unlink_refuses_to_remove_npm_dependency() {
        let root = tempdir("unlink-provenance");
        let consumer = root.join("app");
        fs::create_dir_all(&consumer).unwrap();
        let original = "{\n  \"name\": \"@app/demo\",\n  \"imports\": {\n    \"dep-pkg\": \"npm:dep-pkg@1.0.0\"\n  }\n}\n";
        write(&consumer, "vael.jsonc", original);
        let err = unlink_packages(&LinkOptions {
            cwd: consumer.clone(),
            config: None,
            packages: vec!["dep-pkg".to_owned()],
            links_path: root.join("links.json"),
        })
        .unwrap_err();
        assert!(err.to_string().contains("not a linked package"), "{err}");
        assert!(err.to_string().contains("remove"), "{err}");
        assert!(err.to_string().contains("instead"), "{err}");
        assert_eq!(
            fs::read_to_string(consumer.join("vael.jsonc")).unwrap(),
            original
        );
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn global_unlink_refuses_mismatched_checkout_dir() {
        let root = tempdir("unregister-owner");
        let checkout_a = root.join("checkout-a");
        let checkout_b = root.join("checkout-b");
        let body = r#"{"name":"shared-pkg","type":"module","exports":"./index.js"}"#;
        make_package(&checkout_a, body, "index.js", "export {};\n");
        make_package(&checkout_b, body, "index.js", "export {};\n");
        let links_path = root.join("links.json");
        register_local_package(&checkout_a, &links_path).unwrap();
        let err = unregister_local_package(&checkout_b, &links_path).unwrap_err();
        assert!(err.to_string().contains("different directory"), "{err}");
        assert!(err.to_string().contains("shared-pkg"), "{err}");
        let loaded = load_links(&links_path).unwrap();
        assert_eq!(
            loaded.get("shared-pkg"),
            Some(&fs::canonicalize(&checkout_a).unwrap())
        );
        // The owning checkout can still unregister.
        assert_eq!(
            unregister_local_package(&checkout_a, &links_path)
                .unwrap()
                .as_str(),
            "shared-pkg"
        );
        assert!(load_links(&links_path).unwrap().is_empty());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn exports_condition_order_ignores_node_ahead_of_import() {
        let root = tempdir("exports-order");
        let cases: Vec<(&str, &str, &str)> = vec![
            (
                "node-before-import",
                r#"{"name":"p","exports":{".":{"node":"./node.mjs","import":"./esm.mjs","default":"./def.mjs"}}}"#,
                "esm.mjs",
            ),
            (
                "node-only-with-default",
                r#"{"name":"p","exports":{".":{"node":"./node.mjs","default":"./def.mjs"}}}"#,
                "def.mjs",
            ),
            (
                "vael-condition",
                r#"{"name":"p","exports":{".":{"vael":"./vael.mjs","import":"./esm.mjs"}}}"#,
                "vael.mjs",
            ),
        ];
        for (tag, manifest_json, rel) in cases {
            let dir = root.join(tag);
            make_package(&dir, manifest_json, "index.js", "export {};\n");
            for candidate in ["node.mjs", "esm.mjs", "def.mjs", "vael.mjs"] {
                write(&dir, candidate, "export {};\n");
            }
            let name = PackageName::parse("p").unwrap();
            let entry = resolve_linked_entry(&name, &dir).unwrap();
            assert_eq!(
                entry,
                fs::canonicalize(dir.join(rel)).unwrap(),
                "case {tag}"
            );
        }
        let _ = fs::remove_dir_all(&root);
    }
}

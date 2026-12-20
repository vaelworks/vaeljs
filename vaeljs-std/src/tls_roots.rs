//! Process-wide TLS trust-anchor resolution shared by every TLS consumer
//! (`vael:fetch`, `vael:s3`, `vael:otel`, `node:tls`/`node:https`/
//! `node:http2`/`node:quic`, global `fetch()`, WebSocket upgrade via the
//! node TLS client, and the `vaeljs-remote`/`vaeljs-npm` HTTPS transport).
//!
//! The CLI resolves one [`ResolvedRoots`] at startup ([`init_global`]) from
//! a [`CaStoreMode`] flag plus environment variables, and library embedders
//! that never call [`init_global`] get the same resolution lazily on first
//! use ([`global_roots`]). The bundled store is `webpki-roots`; PEM/DER
//! parsing and the pure-Rust system/OpenSSL bundle loaders are implemented
//! here over `rustls-pki-types` DER values (trust-anchor validation uses
//! `rustls-webpki`, already in the lock graph via `rustls`, with no crypto
//! provider), bounded (per-file byte caps, total certificate caps,
//! open-once regular-file checks), and safe (no `unsafe`).
//!
//! Modes:
//! * [`CaStoreMode::Bundled`] (default): Mozilla `webpki-roots`.
//! * [`CaStoreMode::System`]: the first existing usable standard OS CA
//!   bundle file for the target OS (Linux/BSD paths only; bundles are
//!   never unioned). On macOS and Windows, where the native
//!   keychain/CryptoAPI store is not wired, System mode fails loudly
//!   directing users to `--use-bundled-ca` plus `VAEL_EXTRA_CA_CERTS` or
//!   `--use-openssl-ca` instead of silently using Mozilla roots. A Linux/
//!   BSD platform with no readable bundle falls back to bundled with a
//!   warning, rather than running with an empty store.
//! * [`CaStoreMode::OpenSsl`] (Node-compatible `--use-openssl-ca`): the
//!   OpenSSL locations — `$SSL_CERT_FILE` (strict: a set-but-unreadable or
//!   invalid file is an error), else the first usable standard OpenSSL
//!   bundle path, plus files in `$SSL_CERT_DIR` or the standard OpenSSL
//!   certificate directories (regular-file symlinks in a directory are
//!   followed safely, matching the `c_rehash` layout). An explicit
//!   `$SSL_CERT_DIR` that is missing or unreadable is an error, never a
//!   silent bundled fallback. No OpenSSL C library is involved.
//!
//! Every parsed certificate is validated as a real X.509 trust anchor
//! (`rustls-webpki::anchor_from_trusted_cert`) during parsing, so a
//! non-X.509 DER SEQUENCE block in an explicit CA file fails closed at
//! startup.
//!
//! Extra trust anchors are appended on top of the active base store in
//! this order (duplicates removed): `$VAEL_EXTRA_CA_CERTS`,
//! `$NODE_EXTRA_CA_CERTS`, then `$SSL_CERT_FILE` when not already the
//! OpenSSL primary. Explicit extra files are strict: a missing,
//! oversized, or certificate-free file fails resolution. Symlinks are
//! rejected for `VAEL_EXTRA_CA_CERTS` / `NODE_EXTRA_CA_CERTS`, but
//! `SSL_CERT_FILE` may be a regular-file symlink (the standard OS
//! layout, e.g. `/usr/lib/ssl/cert.pem` ->
//! `/etc/ssl/certs/ca-certificates.crt` on Ubuntu): the opened handle
//! must still be a regular file within the byte cap.
//! Non-explicit system/OpenSSL directory entries that cannot be read are
//! skipped with the failure recorded as a warning where the base store
//! still resolves.

use std::collections::HashSet;
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, RwLock};

use rustls_pki_types::CertificateDer;

/// Maximum bytes accepted from one explicitly configured CA file
/// (`VAEL_EXTRA_CA_CERTS` / `NODE_EXTRA_CA_CERTS` / `SSL_CERT_FILE`).
pub const MAX_CA_FILE_BYTES: u64 = 4 * 1024 * 1024;
/// Maximum bytes accepted from one standard system/OpenSSL bundle file.
pub const MAX_SYSTEM_BUNDLE_BYTES: u64 = 8 * 1024 * 1024;
/// Maximum number of certificates appended from the extra-CA environment
/// variables, cumulatively.
pub const MAX_EXTRA_CERTS: usize = 512;
/// Maximum number of certificates in one resolved root store.
pub const MAX_TOTAL_CERTS: usize = 1024;
/// Maximum number of files scanned in one OpenSSL certificate directory.
pub const MAX_DIR_FILES: usize = 512;

/// Which base trust store a process uses.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum CaStoreMode {
    /// Bundled Mozilla roots from `webpki-roots` (the default).
    #[default]
    Bundled,
    /// Operating-system CA bundle files (pure-Rust bounded loader).
    System,
    /// OpenSSL-standard locations (`SSL_CERT_FILE`, `SSL_CERT_DIR`, and the
    /// standard OpenSSL bundle paths), loaded in pure Rust.
    OpenSsl,
}

impl CaStoreMode {
    /// Stable lowercase label for diagnostics and `--help` cross-checks.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Bundled => "bundled",
            Self::System => "system",
            Self::OpenSsl => "openssl",
        }
    }
}

/// Resolved TLS configuration handed to [`init_global`].
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct CaConfig {
    /// Base trust store selector.
    pub mode: CaStoreMode,
}

/// One resolved process-wide root store.
#[derive(Debug)]
pub struct ResolvedRoots {
    mode: CaStoreMode,
    certs: Vec<CertificateDer<'static>>,
    warnings: Vec<String>,
    bundled_only: bool,
}

impl ResolvedRoots {
    /// Base store mode this resolution used.
    #[must_use]
    pub const fn mode(&self) -> CaStoreMode {
        self.mode
    }

    /// Trust anchors (DER) in resolution order.
    #[must_use]
    pub fn certs(&self) -> &[CertificateDer<'static>] {
        &self.certs
    }

    /// Non-fatal resolution warnings (fallbacks, skipped entries).
    #[must_use]
    pub fn warnings(&self) -> &[String] {
        &self.warnings
    }

    /// Whether this is exactly the bundled Mozilla store with no extras,
    /// so consumers may use their `webpki-roots` fast path.
    #[must_use]
    pub const fn is_default_bundled(&self) -> bool {
        self.bundled_only
    }

    /// Number of trust anchors.
    #[must_use]
    pub fn len(&self) -> usize {
        self.certs.len()
    }

    /// Whether the store is empty (should not happen after resolution).
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.certs.is_empty()
    }
}

static GLOBAL: RwLock<Option<Arc<ResolvedRoots>>> = RwLock::new(None);

/// Deferred startup resolution recorded by [`init_global_lazy`] for the
/// default bundled store with no extra-CA environment variables: the
/// Mozilla DER copy is materialized by [`global_roots`] on first TLS
/// use instead of at process startup (W3-1 cold-start). Any non-bundled
/// mode or any set extra-CA variable resolves eagerly, so invalid CA
/// configuration still fails startup exactly as before.
static PENDING_MODE: RwLock<Option<CaStoreMode>> = RwLock::new(None);

/// Latched by [`init_global_lazy`] together with [`PENDING_MODE`] when
/// the default bundled mode was selected with no extra-CA environment
/// variables present: [`global_roots`] then builds bundled-only roots
/// directly instead of re-reading the live environment, so a later
/// `VAEL_EXTRA_CA_CERTS`/`NODE_EXTRA_CA_CERTS`/`SSL_CERT_FILE` mutation
/// cannot change (or warn about) the already-decided startup intent.
static PENDING_BUNDLED_ONLY: AtomicBool = AtomicBool::new(false);

fn pending_mode() -> Option<CaStoreMode> {
    *PENDING_MODE
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Startup entry point that avoids copying the bundled Mozilla roots
/// when nothing needs eager validation: in the default [`CaStoreMode::Bundled`]
/// mode with none of `VAEL_EXTRA_CA_CERTS`, `NODE_EXTRA_CA_CERTS`, or
/// `SSL_CERT_FILE` set (non-empty), this only records the mode and
/// returns `Ok(None)`; [`global_roots`] resolves lazily on first use.
/// In every other case (non-bundled `--use-*-ca` modes, or any extra-CA
/// variable present) it resolves eagerly via [`init_global`] and
/// returns the installed store, preserving fail-fast startup errors
/// and startup warnings for invalid CA configuration.
pub fn init_global_lazy(config: CaConfig) -> Result<Option<Arc<ResolvedRoots>>, String> {
    if let Some(existing) = installed() {
        return Ok(Some(existing));
    }
    let lookup = |name: &str| std::env::var_os(name);
    let needs_eager_validation = config.mode != CaStoreMode::Bundled
        || [
            "VAEL_EXTRA_CA_CERTS",
            "NODE_EXTRA_CA_CERTS",
            "SSL_CERT_FILE",
        ]
        .iter()
        .any(|name| env_path(&lookup, name).is_some());
    if needs_eager_validation {
        return init_global(config).map(Some);
    }
    *PENDING_MODE
        .write()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(config.mode);
    // `needs_eager_validation` is false here, so this is exactly the
    // default bundled mode with no extra-CA variables set: latch the
    // bundled-only intent for `global_roots`.
    PENDING_BUNDLED_ONLY.store(true, Ordering::Release);
    Ok(None)
}

/// Resolves the store for `config` from the live process environment and
/// installs it process-wide. Returns the installed store. Calling again
/// returns the already-installed store unchanged (first resolution wins),
/// which keeps every consumer on one consistent store.
pub fn init_global(config: CaConfig) -> Result<Arc<ResolvedRoots>, String> {
    if let Some(existing) = installed() {
        return Ok(existing);
    }
    let resolved = resolve_from_env(config.mode)?;
    let arc = Arc::new(resolved);
    let mut guard = GLOBAL
        .write()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let installed = guard.get_or_insert_with(|| Arc::clone(&arc)).clone();
    drop(guard);
    *PENDING_MODE
        .write()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
    PENDING_BUNDLED_ONLY.store(false, Ordering::Release);
    Ok(installed)
}

/// Returns the process-wide store, lazily resolving the Bundled default
/// (plus extra-CA environment variables) on first use. A lazy resolution
/// failure (an invalid explicit extra-CA file in a library embedder that
/// never called [`init_global`]) falls back to the plain bundled store
/// with the reason recorded as a warning; CLI processes go through
/// [`init_global_lazy`], which resolves eagerly (and fails startup)
/// whenever extra-CA configuration is present.
#[must_use]
pub fn global_roots() -> Arc<ResolvedRoots> {
    if let Some(existing) = installed() {
        return existing;
    }
    // Latched bundled-only intent (see `PENDING_BUNDLED_ONLY`): build
    // the bundled store directly without consulting the live
    // environment, so later env mutations cannot fail or warn here.
    let resolved = if PENDING_BUNDLED_ONLY.load(Ordering::Acquire) {
        ResolvedRoots {
            mode: CaStoreMode::Bundled,
            certs: bundled_certs(),
            warnings: Vec::new(),
            bundled_only: true,
        }
    } else {
        resolve_from_env(pending_mode().unwrap_or_default()).unwrap_or_else(|error| ResolvedRoots {
            mode: CaStoreMode::Bundled,
            certs: bundled_certs(),
            warnings: vec![format!(
                "extra CA configuration ignored: {error}; using bundled roots only"
            )],
            bundled_only: true,
        })
    };
    let arc = Arc::new(resolved);
    let mut guard = GLOBAL
        .write()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let installed = guard.get_or_insert_with(|| Arc::clone(&arc)).clone();
    drop(guard);
    *PENDING_MODE
        .write()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
    PENDING_BUNDLED_ONLY.store(false, Ordering::Release);
    installed
}

fn installed() -> Option<Arc<ResolvedRoots>> {
    GLOBAL
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone()
}

/// The bundled Mozilla trust anchors.
#[must_use]
pub fn bundled_certs() -> Vec<CertificateDer<'static>> {
    webpki_root_certs::TLS_SERVER_ROOT_CERTS
        .iter()
        .map(|cert| CertificateDer::from(cert.as_ref().to_vec()))
        .collect()
}

/// Convenience: DER clones of the process-wide roots.
#[must_use]
pub fn global_root_certs() -> Vec<CertificateDer<'static>> {
    global_roots().certs.clone()
}

/// Resolves a store using `std::env::var_os` lookups.
pub fn resolve_from_env(mode: CaStoreMode) -> Result<ResolvedRoots, String> {
    resolve(mode, &|name| std::env::var_os(name))
}

/// Resolves a store for `mode`, reading environment values through
/// `lookup` (a `None` result means unset; empty values count as unset).
/// File arguments are taken from `VAEL_EXTRA_CA_CERTS`,
/// `NODE_EXTRA_CA_CERTS`, and `SSL_CERT_FILE`; the OpenSSL mode also reads
/// `SSL_CERT_DIR`.
pub fn resolve(
    mode: CaStoreMode,
    lookup: &dyn Fn(&str) -> Option<std::ffi::OsString>,
) -> Result<ResolvedRoots, String> {
    let mut warnings: Vec<String> = Vec::new();
    let mut seen: HashSet<Vec<u8>> = HashSet::new();
    let mut certs: Vec<CertificateDer<'static>> = Vec::new();
    let mut extra_count = 0usize;

    let push = |certs: &mut Vec<CertificateDer<'static>>,
                seen: &mut HashSet<Vec<u8>>,
                cert: CertificateDer<'static>| {
        if seen.insert(cert.as_ref().to_vec()) {
            certs.push(cert);
        }
    };

    match mode {
        CaStoreMode::Bundled => {
            for cert in bundled_certs() {
                push(&mut certs, &mut seen, cert);
            }
        }
        CaStoreMode::System => {
            // The native macOS keychain / Windows CryptoAPI store is not
            // wired in this pure-Rust loader, so System mode there would
            // silently mean something other than the OS store. Fail loudly
            // instead of falling back to Mozilla roots.
            #[cfg(any(target_os = "macos", windows))]
            {
                return Err(
                    "--use-system-ca is not supported on this platform (the native OS trust store is not wired); use --use-bundled-ca with VAEL_EXTRA_CA_CERTS, or --use-openssl-ca, instead"
                        .to_owned(),
                );
            }
            #[cfg(not(any(target_os = "macos", windows)))]
            {
                let loaded = load_bundle_files(
                    &system_bundle_paths(),
                    MAX_SYSTEM_BUNDLE_BYTES,
                    &mut warnings,
                );
                if loaded.is_empty() {
                    warnings.push(
                        "no readable system CA bundle found; falling back to the bundled Mozilla roots"
                            .to_owned(),
                    );
                    for cert in bundled_certs() {
                        push(&mut certs, &mut seen, cert);
                    }
                } else {
                    for cert in loaded {
                        push(&mut certs, &mut seen, cert);
                    }
                }
            }
        }
        CaStoreMode::OpenSsl => {
            if let Some(file) = env_path(lookup, "SSL_CERT_FILE") {
                let loaded = load_ca_file_capped(&file, MAX_CA_FILE_BYTES, false, MAX_TOTAL_CERTS)
                    .map_err(|error| format!("SSL_CERT_FILE: {error}"))?;
                if loaded.is_empty() {
                    return Err(format!(
                        "SSL_CERT_FILE `{}` did not contain a certificate",
                        file.display()
                    ));
                }
                for cert in loaded {
                    push(&mut certs, &mut seen, cert);
                }
            } else {
                let loaded = load_bundle_files(
                    &openssl_bundle_paths(),
                    MAX_SYSTEM_BUNDLE_BYTES,
                    &mut warnings,
                );
                for cert in loaded {
                    push(&mut certs, &mut seen, cert);
                }
            }
            let explicit_dir = env_path(lookup, "SSL_CERT_DIR");
            let dirs: Vec<PathBuf> = match &explicit_dir {
                Some(dir) => vec![dir.clone()],
                None => openssl_cert_dirs(),
            };
            let explicit = explicit_dir.is_some();
            for dir in &dirs {
                // An explicit SSL_CERT_DIR that is missing/unreadable is a
                // startup error: propagate instead of silently falling back.
                load_cert_dir(dir, &mut certs, &mut seen, explicit, &mut warnings)?;
            }
            if certs.is_empty() {
                warnings.push(
                    "no OpenSSL CA bundle could be loaded; falling back to the bundled Mozilla roots"
                        .to_owned(),
                );
                for cert in bundled_certs() {
                    push(&mut certs, &mut seen, cert);
                }
            }
        }
    }

    // Extra anchors appended on top of the base store, in a fixed order.
    let mut extra_vars: Vec<(&str, PathBuf)> = Vec::new();
    for name in ["VAEL_EXTRA_CA_CERTS", "NODE_EXTRA_CA_CERTS"] {
        if let Some(path) = env_path(lookup, name) {
            extra_vars.push((name, path));
        }
    }
    if mode != CaStoreMode::OpenSsl
        && let Some(path) = env_path(lookup, "SSL_CERT_FILE")
    {
        extra_vars.push(("SSL_CERT_FILE", path));
    }
    for (name, path) in &extra_vars {
        // Cap inside the parser at the remaining extra allowance so an
        // oversized bundle fails without parsing unbounded blocks first.
        // `SSL_CERT_FILE` may point at an OS symlink to a regular PEM
        // bundle (Ubuntu's `/usr/lib/ssl/cert.pem`); the other extra-CA
        // variables keep rejecting symlinks. Either way the bounded
        // loader enforces `O_NONBLOCK`, post-open regular-file type,
        // the byte cap, and trust-anchor validation.
        let reject_symlinks = *name != "SSL_CERT_FILE";
        let remaining = MAX_EXTRA_CERTS.saturating_sub(extra_count);
        let loaded = load_ca_file_capped(path, MAX_CA_FILE_BYTES, reject_symlinks, remaining)
            .map_err(|error| format!("{name}: {error}"))?;
        if loaded.is_empty() {
            return Err(format!(
                "{name} `{}` did not contain a certificate",
                path.display()
            ));
        }
        extra_count = extra_count.saturating_add(loaded.len());
        if extra_count > MAX_EXTRA_CERTS {
            return Err(format!(
                "{name} exceeds the {MAX_EXTRA_CERTS}-certificate limit for extra CA files"
            ));
        }
        for cert in loaded {
            push(&mut certs, &mut seen, cert);
        }
    }

    if certs.len() > MAX_TOTAL_CERTS {
        return Err(format!(
            "resolved CA store exceeds the {MAX_TOTAL_CERTS}-certificate limit"
        ));
    }
    let bundled_only = mode == CaStoreMode::Bundled && extra_vars.is_empty();
    Ok(ResolvedRoots {
        mode,
        certs,
        warnings,
        bundled_only,
    })
}

fn env_path(lookup: &dyn Fn(&str) -> Option<std::ffi::OsString>, name: &str) -> Option<PathBuf> {
    let value = lookup(name)?;
    if value.is_empty() {
        return None;
    }
    Some(PathBuf::from(value))
}

/// Standard OS CA bundle file candidates, in preference order. This list
/// is only consulted by [`CaStoreMode::System`] on platforms other than
/// macOS and Windows: there the native keychain/CryptoAPI store is not
/// wired, so System mode fails loudly in [`resolve`] before this list is
/// consulted (on Windows there is also no on-disk PEM bundle, so the
/// fallback below yields an empty list). On the remaining platforms a
/// missing or unreadable list falls back to the bundled roots with a
/// warning in [`resolve`].
#[must_use]
pub fn system_bundle_paths() -> Vec<PathBuf> {
    #[cfg(target_os = "linux")]
    {
        vec![
            PathBuf::from("/etc/ssl/certs/ca-certificates.crt"),
            PathBuf::from("/etc/pki/tls/certs/ca-bundle.crt"),
            PathBuf::from("/etc/pki/tls/cert.pem"),
            PathBuf::from("/etc/pki/ca-trust/extracted/pem/tls-ca-bundle.pem"),
            PathBuf::from("/etc/ssl/cert.pem"),
            PathBuf::from("/etc/ssl/certs/ca-bundle.crt"),
        ]
    }
    #[cfg(target_os = "macos")]
    {
        vec![
            PathBuf::from("/etc/ssl/cert.pem"),
            PathBuf::from("/System/Library/OpenSSL/certs/cert.pem"),
        ]
    }
    #[cfg(any(
        target_os = "freebsd",
        target_os = "openbsd",
        target_os = "netbsd",
        target_os = "dragonfly"
    ))]
    {
        vec![
            PathBuf::from("/etc/ssl/cert.pem"),
            PathBuf::from("/usr/local/etc/openssl/cert.pem"),
            PathBuf::from("/etc/openssl/cert.pem"),
        ]
    }
    #[cfg(target_os = "android")]
    {
        vec![]
    }
    #[cfg(not(any(
        target_os = "linux",
        target_os = "macos",
        target_os = "freebsd",
        target_os = "openbsd",
        target_os = "netbsd",
        target_os = "dragonfly"
    )))]
    {
        vec![]
    }
}

/// Standard OpenSSL bundle file candidates (`SSL_CERT_FILE` defaults).
#[must_use]
pub fn openssl_bundle_paths() -> Vec<PathBuf> {
    vec![
        PathBuf::from("/usr/lib/ssl/cert.pem"),
        PathBuf::from("/usr/local/ssl/cert.pem"),
        PathBuf::from("/etc/pki/tls/cert.pem"),
        PathBuf::from("/etc/ssl/cert.pem"),
        PathBuf::from("/etc/openssl/cert.pem"),
        PathBuf::from("/etc/pki/tls/certs/ca-bundle.crt"),
        PathBuf::from("/etc/ssl/certs/ca-certificates.crt"),
        PathBuf::from("/etc/ssl/certs/ca-bundle.crt"),
    ]
}

/// Standard OpenSSL certificate directory candidates (`SSL_CERT_DIR`
/// defaults). Android keeps its system roots in a directory.
#[must_use]
pub fn openssl_cert_dirs() -> Vec<PathBuf> {
    #[cfg(target_os = "android")]
    {
        vec![
            PathBuf::from("/system/etc/security/cacerts"),
            PathBuf::from("/etc/ssl/certs"),
        ]
    }
    #[cfg(not(target_os = "android"))]
    {
        vec![
            PathBuf::from("/usr/lib/ssl/certs"),
            PathBuf::from("/usr/local/ssl/certs"),
            PathBuf::from("/etc/openssl/certs"),
        ]
    }
}

/// Loads the first existing usable bundle file in `paths` and stops:
/// bundles are never unioned, so the store is exactly one OS bundle.
/// Missing files are skipped silently; unreadable or invalid existing
/// files are recorded as warnings and the next candidate is tried. An
/// existing file that parses to zero certificates is not usable.
fn load_bundle_files(
    paths: &[PathBuf],
    max_bytes: u64,
    warnings: &mut Vec<String>,
) -> Vec<CertificateDer<'static>> {
    for path in paths {
        match load_ca_file_capped(path, max_bytes, false, MAX_TOTAL_CERTS) {
            Ok(certs) if !certs.is_empty() => return certs,
            Ok(_) => {
                warnings.push(format!(
                    "skipping CA bundle `{}`: did not contain a certificate",
                    path.display()
                ));
            }
            Err(error) if !path.exists() => {
                // Missing candidate: try the next standard location.
                let _ = error;
            }
            Err(error) => {
                warnings.push(format!("skipping CA bundle `{}`: {error}", path.display()));
            }
        }
    }
    Vec::new()
}

/// Scans one OpenSSL certificate directory. Regular-file symlinks are
/// followed safely (the `c_rehash` layout stores hash-named symlinks to
/// real certificate files): each entry is opened once with `O_NONBLOCK`
/// and must be a regular file within the byte cap, bounded by file count
/// and the total-certificate cap. Directories, FIFOs, and devices are
/// skipped. An explicit directory that cannot be read is an error.
fn load_cert_dir(
    dir: &Path,
    certs: &mut Vec<CertificateDer<'static>>,
    seen: &mut HashSet<Vec<u8>>,
    explicit: bool,
    warnings: &mut Vec<String>,
) -> Result<(), String> {
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(error) => {
            if explicit {
                return Err(format!(
                    "SSL_CERT_DIR `{}` cannot be read: {error}",
                    dir.display()
                ));
            }
            return Ok(());
        }
    };
    let mut count = 0usize;
    for entry in entries.flatten() {
        count += 1;
        if count > MAX_DIR_FILES {
            warnings.push(format!(
                "SSL_CERT_DIR `{}` exceeds the {MAX_DIR_FILES}-file scan limit; remaining entries skipped",
                dir.display()
            ));
            break;
        }
        let path = entry.path();
        if certs.len() >= MAX_TOTAL_CERTS {
            break;
        }
        let remaining = MAX_TOTAL_CERTS - certs.len();
        // Symlinks followed (reject_symlinks = false): open_regular_file
        // still enforces regular-file type on the opened handle, and the
        // byte cap + certificate cap bound the read.
        match load_ca_file_capped(&path, MAX_CA_FILE_BYTES, false, remaining) {
            Ok(loaded) => {
                for cert in loaded {
                    if seen.insert(cert.as_ref().to_vec()) {
                        certs.push(cert);
                    }
                }
            }
            Err(error) => warnings.push(format!(
                "skipping certificate file `{}`: {error}",
                path.display()
            )),
        }
    }
    Ok(())
}

/// Reads one CA file under `max_bytes`. When `reject_symlinks` is set a
/// symlinked path is an error; otherwise a symlink is followed but the
/// opened file must still be a regular file within the cap. Raw DER (a
/// single certificate) is accepted alongside PEM bundles.
pub fn load_ca_file(
    path: &Path,
    max_bytes: u64,
    reject_symlinks: bool,
) -> Result<Vec<CertificateDer<'static>>, String> {
    load_ca_file_capped(path, max_bytes, reject_symlinks, MAX_TOTAL_CERTS)
}

/// [`load_ca_file`] with the certificate-count cap enforced inside the
/// parser, so an over-cap bundle fails before unbounded blocks are parsed.
fn load_ca_file_capped(
    path: &Path,
    max_bytes: u64,
    reject_symlinks: bool,
    max_certs: usize,
) -> Result<Vec<CertificateDer<'static>>, String> {
    // Open once (O_NOFOLLOW/O_NONBLOCK on Unix when rejecting symlinks,
    // O_NONBLOCK always, reparse-point rejection on Windows) and check
    // the opened handle: no TOCTOU window, no FIFO/device hang.
    let (file, metadata) = crate::bounded_file::open_regular_file(path, reject_symlinks).map_err(
        |error| match error {
            crate::bounded_file::BoundedOpenError::NotFound(error) => {
                format!("cannot read CA file `{}`: {error}", path.display())
            }
            crate::bounded_file::BoundedOpenError::Symlink => {
                format!("CA file `{}` is a symbolic link", path.display())
            }
            crate::bounded_file::BoundedOpenError::NotFile => {
                format!("CA path `{}` is not a file", path.display())
            }
            crate::bounded_file::BoundedOpenError::Io(error) => {
                format!("cannot read CA file `{}`: {error}", path.display())
            }
        },
    )?;
    if metadata.len() > max_bytes {
        return Err(format!(
            "CA file `{}` exceeds the {max_bytes}-byte limit",
            path.display()
        ));
    }
    let mut bytes = Vec::new();
    file.take(max_bytes + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| format!("cannot read CA file `{}`: {error}", path.display()))?;
    if bytes.len() as u64 > max_bytes {
        return Err(format!(
            "CA file `{}` exceeds the {max_bytes}-byte limit",
            path.display()
        ));
    }
    parse_pem_or_der_certs_capped(&bytes, max_certs)
        .map_err(|error| format!("invalid CA file `{}`: {error}", path.display()))
}

/// Parses PEM certificate blocks (or one raw DER certificate) into DER
/// values, capped at [`MAX_TOTAL_CERTS`] certificates. Each certificate
/// must be a well-formed DER SEQUENCE whose declared length covers
/// exactly its bytes, and must validate as a real X.509 trust anchor.
pub fn parse_pem_or_der_certs(bytes: &[u8]) -> Result<Vec<CertificateDer<'static>>, String> {
    parse_pem_or_der_certs_capped(bytes, MAX_TOTAL_CERTS)
}

/// [`parse_pem_or_der_certs`] with an explicit certificate-count cap
/// enforced *inside* the parser: parsing stops with an error as soon as
/// the cap would be exceeded, rather than after decoding every block.
fn parse_pem_or_der_certs_capped(
    bytes: &[u8],
    max_certs: usize,
) -> Result<Vec<CertificateDer<'static>>, String> {
    const BEGIN: &[u8] = b"-----BEGIN CERTIFICATE-----";
    const END: &[u8] = b"-----END CERTIFICATE-----";
    let mut certs = Vec::new();
    let mut rest = bytes;
    while let Some(start) = find_subslice(rest, BEGIN) {
        if certs.len() >= max_certs {
            return Err(format!(
                "certificate count exceeds the {max_certs}-certificate limit"
            ));
        }
        let after_begin = start + BEGIN.len();
        let Some(end_offset) = find_subslice(&rest[after_begin..], END) else {
            return Err("unterminated PEM certificate block".to_owned());
        };
        let body = &rest[after_begin..after_begin + end_offset];
        let der = decode_pem_body(body)?;
        validate_der_sequence(&der)?;
        validate_trust_anchor(&der)?;
        certs.push(CertificateDer::from(der));
        rest = &rest[after_begin + end_offset + END.len()..];
    }
    if certs.is_empty() {
        if max_certs == 0 {
            return Err(format!(
                "certificate count exceeds the {max_certs}-certificate limit"
            ));
        }
        // Raw DER fallback: the whole file is one certificate.
        validate_der_sequence(bytes)?;
        validate_trust_anchor(bytes)?;
        certs.push(CertificateDer::from(bytes.to_vec()));
    }
    Ok(certs)
}

/// Real X.509 trust-anchor validation: a DER SEQUENCE that is not a
/// parseable X.509 certificate (no valid TBSCertificate subject/SPKI)
/// fails closed here instead of being silently skipped by consumers.
fn validate_trust_anchor(der: &[u8]) -> Result<(), String> {
    let cert = CertificateDer::from(der);
    webpki::anchor_from_trusted_cert(&cert)
        .map_err(|error| format!("certificate DER is not a valid X.509 trust anchor: {error}"))?;
    Ok(())
}

fn find_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || haystack.len() < needle.len() {
        return None;
    }
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

fn decode_pem_body(body: &[u8]) -> Result<Vec<u8>, String> {
    let mut encoded: Vec<u8> = Vec::new();
    for line in body.split(|byte| *byte == b'\n') {
        let line = std::str::from_utf8(line)
            .map_err(|_| "PEM body is not valid UTF-8".to_string())?
            .trim_end_matches('\r')
            .trim();
        if line.is_empty() || line.contains(':') {
            // Blank line or legacy PEM header (`Proc-Type:` etc.).
            continue;
        }
        encoded.extend_from_slice(line.as_bytes());
    }
    base64_decode(&encoded)
}

/// Minimal bounded base64 decoder for PEM bodies (standard alphabet,
/// optional padding). Rejects non-alphabet bytes and bad lengths.
fn base64_decode(input: &[u8]) -> Result<Vec<u8>, String> {
    fn value(byte: u8) -> Result<u32, String> {
        match byte {
            b'A'..=b'Z' => Ok(u32::from(byte - b'A')),
            b'a'..=b'z' => Ok(u32::from(byte - b'a') + 26),
            b'0'..=b'9' => Ok(u32::from(byte - b'0') + 52),
            b'+' => Ok(62),
            b'/' => Ok(63),
            _ => Err("invalid base64 in PEM certificate".to_owned()),
        }
    }
    let mut padding = 0usize;
    for byte in input {
        if *byte == b'=' {
            padding += 1;
        } else if padding > 0 {
            return Err("invalid base64 padding in PEM certificate".to_owned());
        }
    }
    if padding > 2 || !input.len().is_multiple_of(4) {
        return Err("invalid base64 length in PEM certificate".to_owned());
    }
    let mut out = Vec::with_capacity(input.len() / 4 * 3);
    for chunk in input.chunks(4) {
        let mut vals = [0u32; 4];
        for (index, byte) in chunk.iter().enumerate() {
            vals[index] = if *byte == b'=' { 0 } else { value(*byte)? };
        }
        let triple = (vals[0] << 18) | (vals[1] << 12) | (vals[2] << 6) | vals[3];
        out.push((triple >> 16) as u8);
        out.push((triple >> 8) as u8);
        out.push(triple as u8);
    }
    out.truncate(out.len() - padding);
    Ok(out)
}

fn validate_der_sequence(bytes: &[u8]) -> Result<(), String> {
    if bytes.len() < 2 || bytes[0] != 0x30 {
        return Err("certificate DER is not a SEQUENCE".to_owned());
    }
    let first = bytes[1];
    let (declared, header_len) = if first & 0x80 == 0 {
        (usize::from(first), 2usize)
    } else {
        let count = usize::from(first & 0x7f);
        if count == 0 || count > 4 || bytes.len() < 2 + count {
            return Err("certificate DER has an invalid length".to_owned());
        }
        let mut declared = 0usize;
        for byte in &bytes[2..2 + count] {
            declared = (declared << 8) | usize::from(*byte);
        }
        (declared, 2 + count)
    };
    if header_len.checked_add(declared) != Some(bytes.len()) {
        return Err("certificate DER length does not cover its bytes".to_owned());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{CaStoreMode, MAX_EXTRA_CERTS, bundled_certs, parse_pem_or_der_certs, resolve};
    use std::collections::HashMap;
    use std::ffi::OsString;

    fn lookup<'a>(map: &'a HashMap<String, OsString>) -> impl Fn(&str) -> Option<OsString> + 'a {
        move |name| map.get(name).cloned()
    }

    fn write_cert_file(dir: &std::path::Path, name: &str, pem: &str) -> std::path::PathBuf {
        let path = dir.join(name);
        std::fs::write(&path, pem).expect("write cert fixture");
        path
    }

    // Real self-signed X.509 certificates (public test fixtures, not in
    // the Mozilla bundle): parser validation requires genuine trust
    // anchors, so fake DER SEQUENCEs no longer pass.
    const TEST_CA_1_PEM: &str = r#"-----BEGIN CERTIFICATE-----
MIIC8jCCAdqgAwIBAgIUaL/LgMZe75OX1fxmNEfEra/s4pEwDQYJKoZIhvcNAQEL
BQAwGTEXMBUGA1UEAwwOVmFlbCBUZXN0IENBIDEwHhcNMjYxMjIwMjA1MjQzWhcN
MzYxMjE3MjA1MjQzWjAZMRcwFQYDVQQDDA5WYWVsIFRlc3QgQ0EgMTCCASIwDQYJ
KoZIhvcNAQEBBQADggEPADCCAQoCggEBAJdCO0670pjXMTFvc2P/6U8aD+DX+hcY
qXKStl/14kLPHsGICfAjj154/f2qbXJ4BeJZLEBC0Zqrx8ZCrGJGpZN/9t2pgZis
D5XrusX8pcrQSc0g8EXVgxpH2Cz2UA0fS1R90JZ7YnJty3bUJ7ZRIEqskcOLIyWn
TJ2mWfN5gn7KGU0Cb35Yj5Q4AdfWPwWf9xo+C7mEbkRP02GcVb7qB7AxU0hI5uJa
JE2yuDnjy7X4U3C1HPQifFsdHaT/3Jakotyf4+xWgaSayTXxITWGiq554l23JzRA
pbeh0jyZL9ACOUrU2OUq5eD2Lt4VC8bonw79hYYVlCh6N38jFr3gQjUCAwEAAaMy
MDAwHQYDVR0OBBYEFJbDXatz7V47CjYJE6p9/isjhPUhMA8GA1UdEwEB/wQFMAMB
Af8wDQYJKoZIhvcNAQELBQADggEBAAfoGz/XqVuQBjMHErp9qiC5CSNhdiseF9rZ
NLfDE6HCHnGOPxjnVzlg1be87coPsfVX/ODuN2Kn1yDs83E97nx3pjekyX7yZ3QB
+fzYK+i+TJO03GYvN93/E6UTT8M83OsVLPgxI0iJ2dXClI368xRtnJCIaSKR/xXr
8yOIUT4xqshGeU+5Bgm5b1edNAwIp0J8F0E9wXkajsn8untE/ZD+qRcv6MNsxERM
INFSmbCuOMwYdODjvr/53HMAIbR0eXhsnMyCSZhgWBQfnFr9Q1XETrsyF8+JExw0
Y/eigzWK+m+apkduXQAxxEtbALdERPo/H+PPQd3v8Kfi5F59LBc=
-----END CERTIFICATE-----
"#;
    const TEST_CA_2_PEM: &str = r#"-----BEGIN CERTIFICATE-----
MIIC8jCCAdqgAwIBAgIUENdjRaC6LjHzQKO2PwTOpAetZ00wDQYJKoZIhvcNAQEL
BQAwGTEXMBUGA1UEAwwOVmFlbCBUZXN0IENBIDIwHhcNMjYxMjIwMjA1MjQzWhcN
MzYxMjE3MjA1MjQzWjAZMRcwFQYDVQQDDA5WYWVsIFRlc3QgQ0EgMjCCASIwDQYJ
KoZIhvcNAQEBBQADggEPADCCAQoCggEBAJtkEA3YR5yhF0TTDAgjx+EMSfLwCLzA
6yGRVbJ2uGVR7m1HrtTv9KFZBFdfMVrhTo6YrhIbazjPBE7prwE4kl8wfny+Vx5Z
HNNtLwQcF+/Kb6WkAYtbVaMv4NuSeN6dhyNcPsWOTHLcYGAqv/Bb2gStdJGnYvtM
8gttFNda/iHBIWly6eVczS8GxtTIOASn/8lXWsLb3ayhYwA5iNJ/3qbSkH8sE1zQ
IdijlXhOK66fXovwp9A9jX7oKqsdU96bBqARFJsD7wTxy349fnfO2h0ui9GYXxTo
zZL7s0c00MOgyClLt1aAe8HFVxFfkdOSxSjXDOo7EeDQqzfkHUcJnB0CAwEAAaMy
MDAwHQYDVR0OBBYEFBRf5G7SJYKIbPER7eLuh7Px6+0OMA8GA1UdEwEB/wQFMAMB
Af8wDQYJKoZIhvcNAQELBQADggEBACtNTgMhk8kUBO1W2iMpJCU3NgrMYlms91bA
VWPh1YPD8fgdJ9yG8QTv3OOl2XtCpqFumlwsL5lmIwlMig/imNmx6MsdfrJXVIR4
KYUN5NSv2BEYu7thdJXW/XUNjtG3S8Edbx3vbGh8uVur7Ar3GARheHInQfz2eS5b
2CfLoIjQt/cexjbCD6/uDIndG4u8OsBfjyZ81oFqL/yY1Pl0ZK7RIOUdiSh8Nz4A
AP7oeRPEgJJd5Ixbh/K8lOeeR1MwkCsQ4RFzw4IvH455weu2uY5jsukpovnLsGD1
C4VtXvut6OuPmBxyXTdS1f+LPSuEGW+9fliWfg9bBBvVabDB0oA=
-----END CERTIFICATE-----
"#;

    fn fake_pem() -> String {
        TEST_CA_1_PEM.to_owned()
    }

    fn fake_pem_2() -> String {
        TEST_CA_2_PEM.to_owned()
    }

    #[test]
    fn pem_parsing_extracts_and_validates() {
        let certs = parse_pem_or_der_certs(fake_pem().as_bytes()).expect("one cert");
        assert_eq!(certs.len(), 1);
        let both = format!("{}{}", fake_pem(), fake_pem_2());
        assert_eq!(
            parse_pem_or_der_certs(both.as_bytes()).expect("two").len(),
            2
        );
        let der = certs[0].as_ref().to_vec();
        assert_eq!(parse_pem_or_der_certs(&der).expect("raw der").len(), 1);
        // Non-X.509 DER SEQUENCE fails trust-anchor validation.
        assert!(parse_pem_or_der_certs(&[0x30, 0x03, 0x02, 0x01, 0x05]).is_err());
        assert!(parse_pem_or_der_certs(b"not a cert").is_err());
        assert!(
            parse_pem_or_der_certs(
                b"-----BEGIN CERTIFICATE-----\n!!!\n-----END CERTIFICATE-----\n"
            )
            .is_err()
        );
        assert!(
            parse_pem_or_der_certs(
                b"-----BEGIN CERTIFICATE-----\nMAI=\n-----END CERTIFICATE-----\n"
            )
            .is_err()
        );
    }

    #[cfg(any(target_os = "macos", windows))]
    #[test]
    fn system_mode_returns_err_on_macos_and_windows() {
        let error = resolve(CaStoreMode::System, &|_| None).unwrap_err();
        assert!(
            error.contains("--use-system-ca is not supported"),
            "{error}"
        );
    }

    #[test]
    fn bundled_resolution_is_default_and_complete() {
        let resolved = resolve(CaStoreMode::Bundled, &|_| None).expect("bundled");
        assert!(resolved.is_default_bundled());
        assert_eq!(resolved.certs().len(), bundled_certs().len());
        assert!(resolved.certs().len() > 100);
    }

    #[test]
    fn extra_env_certs_append_on_top_of_bundled() {
        let dir = tempfile::tempdir().expect("tempdir");
        let extra = write_cert_file(dir.path(), "extra.pem", &fake_pem());
        let mut map = HashMap::new();
        map.insert(
            "VAEL_EXTRA_CA_CERTS".to_owned(),
            OsString::from(extra.as_os_str()),
        );
        let resolved = resolve(CaStoreMode::Bundled, &lookup(&map)).expect("resolve");
        assert!(!resolved.is_default_bundled());
        assert_eq!(resolved.certs().len(), bundled_certs().len() + 1);
    }

    #[test]
    fn node_extra_and_ssl_cert_file_append_in_bundled_mode() {
        let dir = tempfile::tempdir().expect("tempdir");
        let node_extra = write_cert_file(dir.path(), "node.pem", &fake_pem());
        let ssl = write_cert_file(dir.path(), "ssl.pem", &fake_pem_2());
        let mut map = HashMap::new();
        map.insert(
            "NODE_EXTRA_CA_CERTS".to_owned(),
            OsString::from(node_extra.as_os_str()),
        );
        map.insert("SSL_CERT_FILE".to_owned(), OsString::from(ssl.as_os_str()));
        let resolved = resolve(CaStoreMode::Bundled, &lookup(&map)).expect("resolve");
        assert_eq!(resolved.certs().len(), bundled_certs().len() + 2);
    }

    #[test]
    fn explicit_extra_missing_or_invalid_fails() {
        let mut map = HashMap::new();
        map.insert(
            "VAEL_EXTRA_CA_CERTS".to_owned(),
            OsString::from("/nonexistent/vael-extra-ca.pem"),
        );
        let error = resolve(CaStoreMode::Bundled, &lookup(&map)).unwrap_err();
        assert!(error.contains("VAEL_EXTRA_CA_CERTS"), "{error}");

        let dir = tempfile::tempdir().expect("tempdir");
        let bad = write_cert_file(dir.path(), "bad.pem", "not pem\n");
        map.insert(
            "VAEL_EXTRA_CA_CERTS".to_owned(),
            OsString::from(bad.as_os_str()),
        );
        assert!(resolve(CaStoreMode::Bundled, &lookup(&map)).is_err());
    }

    #[test]
    fn extra_cert_cap_is_enforced() {
        let dir = tempfile::tempdir().expect("tempdir");
        // One file past the cumulative cap: the parser must stop at the
        // cap (512) inside parsing, on the 513th block.
        let bundle = TEST_CA_1_PEM.repeat(MAX_EXTRA_CERTS + 1);
        let path = write_cert_file(dir.path(), "many.pem", &bundle);
        let mut map = HashMap::new();
        map.insert(
            "VAEL_EXTRA_CA_CERTS".to_owned(),
            OsString::from(path.as_os_str()),
        );
        let error = resolve(CaStoreMode::Bundled, &lookup(&map)).unwrap_err();
        assert!(error.contains("VAEL_EXTRA_CA_CERTS"), "{error}");
        assert!(error.contains("certificate limit"), "{error}");
    }

    #[test]
    fn openssl_mode_uses_ssl_cert_file_as_primary() {
        let dir = tempfile::tempdir().expect("tempdir");
        let ssl = write_cert_file(dir.path(), "ssl.pem", &fake_pem());
        let mut map = HashMap::new();
        map.insert("SSL_CERT_FILE".to_owned(), OsString::from(ssl.as_os_str()));
        // SSL_CERT_DIR points at an empty temp dir so the host's real
        // OpenSSL dirs cannot leak into the assertion.
        let certs_dir = dir.path().join("certs");
        std::fs::create_dir_all(&certs_dir).expect("certs dir");
        map.insert(
            "SSL_CERT_DIR".to_owned(),
            OsString::from(certs_dir.as_os_str()),
        );
        let resolved = resolve(CaStoreMode::OpenSsl, &lookup(&map)).expect("openssl resolve");
        assert_eq!(resolved.mode(), CaStoreMode::OpenSsl);
        // Not bundled: the primary store is exactly the SSL_CERT_FILE cert.
        assert_eq!(resolved.certs().len(), 1);
    }

    #[test]
    fn openssl_mode_scans_ssl_cert_dir() {
        let dir = tempfile::tempdir().expect("tempdir");
        let ssl = write_cert_file(dir.path(), "ssl.pem", &fake_pem());
        let certs_dir = dir.path().join("certs");
        std::fs::create_dir_all(&certs_dir).expect("certs dir");
        write_cert_file(&certs_dir, "extra.pem", &fake_pem_2());
        let mut map = HashMap::new();
        map.insert("SSL_CERT_FILE".to_owned(), OsString::from(ssl.as_os_str()));
        map.insert(
            "SSL_CERT_DIR".to_owned(),
            OsString::from(certs_dir.as_os_str()),
        );
        let resolved = resolve(CaStoreMode::OpenSsl, &lookup(&map)).expect("openssl resolve");
        assert_eq!(resolved.certs().len(), 2);
    }

    #[test]
    fn openssl_mode_missing_ssl_cert_file_fails() {
        let mut map = HashMap::new();
        map.insert(
            "SSL_CERT_FILE".to_owned(),
            OsString::from("/nonexistent/openssl-ca.pem"),
        );
        assert!(resolve(CaStoreMode::OpenSsl, &lookup(&map)).is_err());
    }

    #[test]
    fn openssl_mode_missing_ssl_cert_dir_fails_loudly() {
        let mut map = HashMap::new();
        map.insert(
            "SSL_CERT_DIR".to_owned(),
            OsString::from("/nonexistent/vael-certs-dir"),
        );
        let error = resolve(CaStoreMode::OpenSsl, &lookup(&map)).unwrap_err();
        assert!(error.contains("SSL_CERT_DIR"), "{error}");
    }

    #[test]
    fn bundle_files_stop_after_first_usable() {
        use super::load_bundle_files;
        let dir = tempfile::tempdir().expect("tempdir");
        let first = write_cert_file(dir.path(), "first.pem", &fake_pem());
        let second = write_cert_file(dir.path(), "second.pem", &fake_pem_2());
        let mut warnings = Vec::new();
        let loaded = load_bundle_files(
            &[first, second],
            super::MAX_SYSTEM_BUNDLE_BYTES,
            &mut warnings,
        );
        assert_eq!(loaded.len(), 1);
        assert_eq!(
            loaded[0].as_ref(),
            parse_pem_or_der_certs(fake_pem().as_bytes()).expect("pem")[0].as_ref()
        );
    }

    #[test]
    fn explicit_non_x509_sequence_fails_closed() {
        let dir = tempfile::tempdir().expect("tempdir");
        let bad = write_cert_file(
            dir.path(),
            "seq.pem",
            "-----BEGIN CERTIFICATE-----\nMAMCAQU=\n-----END CERTIFICATE-----\n",
        );
        let mut map = HashMap::new();
        map.insert(
            "VAEL_EXTRA_CA_CERTS".to_owned(),
            OsString::from(bad.as_os_str()),
        );
        let error = resolve(CaStoreMode::Bundled, &lookup(&map)).unwrap_err();
        assert!(error.contains("VAEL_EXTRA_CA_CERTS"), "{error}");
    }

    #[cfg(unix)]
    #[test]
    fn openssl_cert_dir_symlink_to_regular_file_is_followed() {
        let dir = tempfile::tempdir().expect("tempdir");
        let target = write_cert_file(dir.path(), "real.pem", &fake_pem());
        let certs_dir = dir.path().join("certs");
        std::fs::create_dir_all(&certs_dir).expect("certs dir");
        std::os::unix::fs::symlink(&target, certs_dir.join("hash.0")).expect("symlink");
        let mut map = HashMap::new();
        map.insert(
            "SSL_CERT_FILE".to_owned(),
            OsString::from(target.as_os_str()),
        );
        map.insert(
            "SSL_CERT_DIR".to_owned(),
            OsString::from(certs_dir.as_os_str()),
        );
        // SSL_CERT_FILE primary == dir target (dedup to 1) proves the dir
        // scan ran without error; use a distinct primary instead:
        let primary = write_cert_file(dir.path(), "primary.pem", &fake_pem_2());
        map.insert(
            "SSL_CERT_FILE".to_owned(),
            OsString::from(primary.as_os_str()),
        );
        let resolved = resolve(CaStoreMode::OpenSsl, &lookup(&map)).expect("openssl resolve");
        assert_eq!(resolved.certs().len(), 2);
    }

    #[cfg(unix)]
    #[test]
    fn explicit_extra_symlink_is_rejected() {
        let dir = tempfile::tempdir().expect("tempdir");
        let target = write_cert_file(dir.path(), "real.pem", &fake_pem());
        let link = dir.path().join("link.pem");
        std::os::unix::fs::symlink(&target, &link).expect("symlink");
        let mut map = HashMap::new();
        map.insert(
            "VAEL_EXTRA_CA_CERTS".to_owned(),
            OsString::from(link.as_os_str()),
        );
        let error = resolve(CaStoreMode::Bundled, &lookup(&map)).unwrap_err();
        assert!(error.contains("symbolic link"), "{error}");
    }

    #[cfg(unix)]
    #[test]
    fn ssl_cert_file_symlink_to_regular_pem_is_followed() {
        let dir = tempfile::tempdir().expect("tempdir");
        let target = write_cert_file(dir.path(), "ca-certificates.crt", &fake_pem());
        let link = dir.path().join("cert.pem");
        std::os::unix::fs::symlink(&target, &link).expect("symlink");
        // Bundled mode: `SSL_CERT_FILE` is an extra-CA variable here.
        let mut map = HashMap::new();
        map.insert("SSL_CERT_FILE".to_owned(), OsString::from(link.as_os_str()));
        let resolved = resolve(CaStoreMode::Bundled, &lookup(&map)).expect("bundled resolve");
        assert_eq!(resolved.certs().len(), bundled_certs().len() + 1);
        // OpenSSL mode: `SSL_CERT_FILE` is the primary store.
        let certs_dir = dir.path().join("certs");
        std::fs::create_dir_all(&certs_dir).expect("certs dir");
        map.insert(
            "SSL_CERT_DIR".to_owned(),
            OsString::from(certs_dir.as_os_str()),
        );
        let resolved = resolve(CaStoreMode::OpenSsl, &lookup(&map)).expect("openssl resolve");
        assert_eq!(resolved.certs().len(), 1);
    }

    #[cfg(unix)]
    #[test]
    fn ssl_cert_file_symlink_to_non_file_fails() {
        let dir = tempfile::tempdir().expect("tempdir");
        let target_dir = dir.path().join("certs-target");
        std::fs::create_dir_all(&target_dir).expect("target dir");
        let link = dir.path().join("cert.pem");
        std::os::unix::fs::symlink(&target_dir, &link).expect("symlink");
        let mut map = HashMap::new();
        map.insert("SSL_CERT_FILE".to_owned(), OsString::from(link.as_os_str()));
        let error = resolve(CaStoreMode::Bundled, &lookup(&map)).unwrap_err();
        assert!(error.contains("SSL_CERT_FILE"), "{error}");
        let certs_dir = dir.path().join("empty-certs");
        std::fs::create_dir_all(&certs_dir).expect("certs dir");
        map.insert(
            "SSL_CERT_DIR".to_owned(),
            OsString::from(certs_dir.as_os_str()),
        );
        assert!(resolve(CaStoreMode::OpenSsl, &lookup(&map)).is_err());
    }
}

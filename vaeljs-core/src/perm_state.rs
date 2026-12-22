//! Runtime permission state shared by the V8 `vael:*` and `node:*` host ops.
//!
//! One [`PermissionRuntimeState`] per isolate carries the tree-shared
//! `Arc<PermissionEngine>` (the same `Arc` is handed to every
//! `node:worker_threads` child, so a parent `revokeSync` narrows children
//! immediately) plus the startup working directory anchored at runtime
//! creation. Relative filesystem selectors are resolved against that anchor
//! and are never rebased by a later `chdir`.
//!
//! When the engine qualifies for the sealed unrestricted fast path the
//! cached flag short-circuits every check here with no event construction,
//! so default-open runtimes pay no permission dispatch cost.

use std::net::IpAddr;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

use deno_core::OpState;
#[cfg(feature = "node-compat")]
use vaeljs_module_policy::permissions::CanonicalVfsPath;
use vaeljs_module_policy::permissions::{
    CanonicalPath, FileRole, FsVerb, Mode, Namespace, PermissionDenied, PermissionDetail,
    PermissionEngine, PermissionEvent, Phase, Verb,
};
use vaeljs_module_policy::permissions::{EntryKind, FfiVerb, Image, NativeVerb, RunVerb, SysVerb};
#[cfg(any(
    feature = "vael-env",
    feature = "node-compat",
    feature = "vael-config",
    feature = "vael-ansi",
    feature = "vael-fmt",
    feature = "vael-log",
    feature = "vael-trace",
    feature = "vael-metrics",
    feature = "vael-s3",
    all(feature = "vael-otel", not(target_arch = "wasm32"))
))]
use vaeljs_module_policy::permissions::{EnvPurpose, EnvStore, EnvVerb};
use vaeljs_module_policy::permissions::{NetVerb, Transport};
#[cfg(any(feature = "vael-env", feature = "node-compat"))]
use vaeljs_module_policy::permissions::{PermissionDomain, PermissionError, PermissionState};

/// Per-isolate permission state installed in `OpState` at assembly time.
pub(crate) struct PermissionRuntimeState {
    pub(crate) engine: Arc<PermissionEngine>,
    /// Anchored startup cwd. `None` on the sealed fast path: no
    /// owned allocation (and no `canonicalize` syscall) is made when
    /// every permission check short-circuits. Callers that genuinely
    /// need a cwd value on the fast path use
    /// [`Self::startup_cwd_owned`].
    pub(crate) startup_cwd: Option<PathBuf>,
    unrestricted_fast_path: bool,
}

impl PermissionRuntimeState {
    pub(crate) fn new(engine: Arc<PermissionEngine>) -> Self {
        let unrestricted_fast_path = engine.is_unrestricted_fast_path();
        Self {
            engine,
            startup_cwd: if unrestricted_fast_path {
                None
            } else {
                Some(startup_cwd())
            },
            unrestricted_fast_path,
        }
    }

    /// The anchored startup cwd as a path slice; empty on the fast
    /// path (where checked-mode callers never reach a cwd use).
    pub(crate) fn startup_cwd_path(&self) -> &Path {
        self.startup_cwd.as_deref().unwrap_or_else(|| Path::new(""))
    }

    /// An owned startup cwd, computing the fallback only when the
    /// fast path deferred it (one-time wiring such as the fs backend).
    pub(crate) fn startup_cwd_owned(&self) -> PathBuf {
        match &self.startup_cwd {
            Some(cwd) => cwd.clone(),
            None => startup_cwd(),
        }
    }

    /// Whether the sealed unrestricted fast path applies. Cached at runtime
    /// creation: a fast-path engine is sealed with revocation disabled, so
    /// it can never stop qualifying later (revocation and hooks are both
    /// refused once sealed/locked).
    pub(crate) fn is_unrestricted_fast_path(&self) -> bool {
        self.unrestricted_fast_path
    }
}

/// Strips a Windows verbatim (`\\?\`) prefix from a canonicalized
/// path (`\\?\UNC\server\share` becomes `\\server\share`). Pure
/// lexical transform, duplicated here so this module needs no
/// `vaeljs-std` feature to compile.
fn strip_windows_verbatim_prefix(path: &Path) -> PathBuf {
    let text = path.to_string_lossy();
    for (verbatim, unc) in [
        (r"\\?\UNC\", r"\\"),
        ("//?/UNC/", "//"),
        (r"\\?\", ""),
        ("//?/", ""),
    ] {
        if let Some(rest) = text.strip_prefix(verbatim) {
            return PathBuf::from(format!("{unc}{rest}"));
        }
    }
    PathBuf::from(text.as_ref())
}

fn startup_cwd() -> PathBuf {
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("/"));
    // Windows `canonicalize` yields `\\?\`-verbatim paths (and
    // `\\?\UNC\server\share` for network roots); strip the prefix so
    // `CanonicalPath::resolve` sees ordinary absolute paths.
    strip_windows_verbatim_prefix(&std::fs::canonicalize(&cwd).unwrap_or(cwd))
}

/// The anchored startup cwd without an installed state (fallback helper).
pub(crate) fn startup_cwd_fallback() -> PathBuf {
    startup_cwd()
}

/// Returns the runtime's permission engine, or a process-wide closed
/// `deny_all` engine when no state was installed. Missing permission state
/// fails closed: a runtime assembled outside `Runtime::with_options` must
/// never silently become unrestricted.
pub(crate) fn engine_from_state(state: &OpState) -> Arc<PermissionEngine> {
    match state.try_borrow::<PermissionRuntimeState>() {
        Some(state) => Arc::clone(&state.engine),
        None => fallback_engine(),
    }
}

/// Returns `(engine, startup_cwd)` when checked mode applies, or
/// `None` on the sealed unrestricted fast path. A missing
/// `PermissionRuntimeState` fails closed with the deny-all fallback
/// engine (never silently unrestricted).
#[allow(dead_code)]
pub(crate) fn checked_engine_for_state(
    state: &OpState,
) -> Option<(Arc<PermissionEngine>, PathBuf)> {
    match state.try_borrow::<PermissionRuntimeState>() {
        Some(perm) if perm.is_unrestricted_fast_path() => None,
        Some(perm) => Some((Arc::clone(&perm.engine), perm.startup_cwd_owned())),
        None => Some((fallback_engine(), startup_cwd())),
    }
}

pub(crate) fn fallback_engine() -> Arc<PermissionEngine> {
    static ENGINE: std::sync::OnceLock<Arc<PermissionEngine>> = std::sync::OnceLock::new();
    Arc::clone(ENGINE.get_or_init(|| Arc::new(PermissionEngine::deny_all())))
}

fn event(origin: &str, operation: &str, detail: PermissionDetail) -> PermissionEvent {
    PermissionEvent {
        id: 0,
        step: 0,
        runtime_id: 0,
        origin: origin.to_owned(),
        operation: operation.to_owned(),
        mode: Mode::Sync,
        phase: Phase::Request,
        detail,
    }
}

/// Checks one environment effect. Callers must skip this entirely when the
/// runtime state reports the unrestricted fast path.
#[cfg(any(
    feature = "vael-env",
    feature = "node-compat",
    feature = "vael-config",
    feature = "vael-ansi",
    feature = "vael-fmt",
    feature = "vael-log",
    feature = "vael-trace",
    feature = "vael-metrics",
    feature = "vael-s3",
    all(feature = "vael-otel", not(target_arch = "wasm32"))
))]
pub(crate) fn check_env(
    engine: &PermissionEngine,
    verb: EnvVerb,
    key: &str,
    origin: &str,
    operation: &str,
) -> Result<(), PermissionDenied> {
    let event = event(
        origin,
        operation,
        PermissionDetail::Env {
            verb,
            key: key.to_owned(),
            store: EnvStore::Process,
            purpose: EnvPurpose::Direct,
        },
    );
    engine.evaluate(&event)
}

fn fs_denied(verb: FsVerb, operation: &str) -> PermissionDenied {
    PermissionDenied {
        verb: Verb::Fs(verb),
        by: vaeljs_module_policy::permissions::DecisionBy::Rules,
        operation: operation.to_owned(),
    }
}

/// True for a symlink (Unix) or any reparse point (Windows
/// `FILE_ATTRIBUTE_REPARSE_POINT`, which also covers symlinks and
/// junctions that `is_symlink()` alone misses).
fn metadata_is_link_or_reparse(meta: &std::fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt as _;
        meta.file_type().is_symlink() || meta.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    {
        meta.file_type().is_symlink()
    }
}

/// Resolves a guest host path into an anchored absolute `PathBuf` for
/// checked mode: rejects NUL bytes and any `..` component, anchors
/// relative paths against the canonical `base` (the startup cwd), and
/// walks every existing ancestor (plus the leaf unless
/// `follow_leaf_allowed`) rejecting symlink/reparse components. The
/// returned path is what Rust OS I/O must use — never the raw guest
/// string or the live OS cwd.
pub(crate) fn resolve_checked_host_path(
    base: &Path,
    raw_path: &str,
    verb: FsVerb,
    follow_leaf_allowed: bool,
    operation: &str,
) -> Result<PathBuf, PermissionDenied> {
    resolve_checked_host_path_inner(base, raw_path, verb, follow_leaf_allowed, operation, false)
}

fn resolve_checked_host_path_inner(
    base: &Path,
    raw_path: &str,
    verb: FsVerb,
    follow_leaf_allowed: bool,
    operation: &str,
    allow_windows: bool,
) -> Result<PathBuf, PermissionDenied> {
    // Path-based provider backends (`std::fs` opens in `vaeljs-std`
    // archive/config/keepass/SQLite, `watch`, `realpath`, etc.) stay
    // fail-closed on Windows (`allow_windows == false`), where a
    // check-then-open sequence would race reparse swaps. Callers whose
    // subsequent I/O runs exclusively through `vaeljs-std::fs::checked`
    // handle-verified primitives use `check_fs_host_handle_checked`
    // (`allow_windows == true`).
    if cfg!(windows) && !allow_windows {
        return Err(fs_denied(verb, operation));
    }
    if raw_path.contains('\0') {
        return Err(fs_denied(verb, operation));
    }
    if cfg!(windows) {
        let bytes = raw_path.as_bytes();
        let is_drive_prefix =
            bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':';
        if is_drive_prefix && (bytes.len() < 3 || !matches!(bytes[2], b'\\' | b'/')) {
            return Err(fs_denied(verb, operation));
        }
        if raw_path.starts_with(['\\', '/']) {
            return Err(fs_denied(verb, operation));
        }
    }
    let raw = Path::new(raw_path);
    if raw
        .components()
        .any(|component| matches!(component, Component::ParentDir))
    {
        return Err(fs_denied(verb, operation));
    }
    let absolute = if raw.is_absolute() {
        raw.to_path_buf()
    } else {
        base.join(raw)
    };
    let mut normalized = PathBuf::new();
    for component in absolute.components() {
        if !matches!(component, Component::CurDir) {
            normalized.push(component.as_os_str());
        }
    }
    if normalized.as_os_str().is_empty() {
        normalized = absolute;
    }
    let components: Vec<Component<'_>> = normalized.components().collect();
    let mut current = PathBuf::new();
    for (index, component) in components.iter().enumerate() {
        current.push(component.as_os_str());
        let is_leaf = index + 1 == components.len();
        if is_leaf && follow_leaf_allowed {
            break;
        }
        match std::fs::symlink_metadata(&current) {
            Ok(meta) if metadata_is_link_or_reparse(&meta) => {
                return Err(fs_denied(verb, operation));
            }
            Ok(_) => {}
            // A nonexistent ancestor means deeper components cannot exist.
            Err(_) => break,
        }
    }
    Ok(normalized)
}

#[allow(clippy::too_many_arguments)]
fn check_fs_host_checked_inner(
    engine: &PermissionEngine,
    base: &Path,
    verb: FsVerb,
    path: &str,
    follow_leaf_allowed: bool,
    origin: &str,
    operation: &str,
    allow_windows: bool,
) -> Result<PathBuf, PermissionDenied> {
    let resolved = resolve_checked_host_path_inner(
        base,
        path,
        verb,
        follow_leaf_allowed,
        operation,
        allow_windows,
    )?;
    let canonical = match CanonicalPath::resolve(&resolved.to_string_lossy(), base) {
        Ok(canonical) => canonical.as_str().to_owned(),
        Err(_) => return Err(fs_denied(verb, operation)),
    };
    check_fs_resolved(engine, verb, Namespace::Host, &canonical, origin, operation)?;
    Ok(resolved)
}

/// Resolves, anchors, symlink-checks, and policy-checks one host path,
/// returning the anchored absolute path for the subsequent OS I/O.
/// Fails closed on Windows for path-based provider backends.
pub(crate) fn check_fs_host_checked(
    engine: &PermissionEngine,
    base: &Path,
    verb: FsVerb,
    path: &str,
    follow_leaf_allowed: bool,
    origin: &str,
    operation: &str,
) -> Result<PathBuf, PermissionDenied> {
    check_fs_host_checked_inner(
        engine,
        base,
        verb,
        path,
        follow_leaf_allowed,
        origin,
        operation,
        false,
    )
}

/// Checked host-path resolution for callers whose subsequent I/O runs
/// exclusively through `vaeljs-std::fs::checked` handle-verified
/// primitives (safe against reparse-point swaps on Windows as well as
/// Unix).
pub(crate) fn check_fs_host_handle_checked(
    engine: &PermissionEngine,
    base: &Path,
    verb: FsVerb,
    path: &str,
    follow_leaf_allowed: bool,
    origin: &str,
    operation: &str,
) -> Result<PathBuf, PermissionDenied> {
    check_fs_host_checked_inner(
        engine,
        base,
        verb,
        path,
        follow_leaf_allowed,
        origin,
        operation,
        true,
    )
}

/// A cloned permission-check snapshot for host ops that must check
/// paths before (and possibly off-thread from) the isolate thread:
/// the tree-shared engine, the anchored startup cwd, and the sealed
/// fast-path flag. Missing permission state yields the closed
/// fallback engine (fail closed, never unrestricted).
#[derive(Clone)]
#[allow(dead_code, reason = "provider modules are feature-gated")]
pub(crate) struct PermCheck {
    pub(crate) engine: Arc<PermissionEngine>,
    pub(crate) base: PathBuf,
    pub(crate) fast: bool,
}

#[allow(dead_code, reason = "provider modules are feature-gated")]
impl PermCheck {
    pub(crate) fn from_state(state: &OpState) -> Self {
        match state.try_borrow::<PermissionRuntimeState>() {
            Some(perm) if perm.is_unrestricted_fast_path() => Self {
                engine: Arc::clone(&perm.engine),
                base: PathBuf::new(),
                fast: true,
            },
            Some(perm) => Self {
                engine: Arc::clone(&perm.engine),
                base: perm.startup_cwd_path().to_path_buf(),
                fast: false,
            },
            None => Self {
                engine: fallback_engine(),
                base: startup_cwd(),
                fast: false,
            },
        }
    }

    /// Resolves, symlink-checks, and policy-checks one host path,
    /// returning the anchored absolute path for the subsequent OS I/O.
    /// On the sealed fast path the raw path is returned untouched.
    pub(crate) fn check_fs(
        &self,
        verb: FsVerb,
        path: &str,
        origin: &str,
        operation: &str,
    ) -> Result<PathBuf, PermissionDenied> {
        if self.fast {
            return Ok(PathBuf::from(path));
        }
        check_fs_host_checked(
            &self.engine,
            &self.base,
            verb,
            path,
            false,
            origin,
            operation,
        )
    }
}

/// Checks one system-resource effect (for example `chdir` as
/// `SysVerb::Control` on resource `cwd`, action `chdir`).
#[allow(dead_code)]
pub(crate) fn check_sys(
    engine: &PermissionEngine,
    verb: SysVerb,
    resource: &str,
    action: &str,
    origin: &str,
    operation: &str,
) -> Result<(), PermissionDenied> {
    let event = event(
        origin,
        operation,
        PermissionDetail::Sys {
            verb,
            resource: resource.to_owned(),
            action: action.to_owned(),
            module: None,
            export_name: None,
        },
    );
    engine.evaluate(&event)
}

/// Queries the aggregate `env:list` state (no selector) used to decide
/// whether enumeration must fail closed with a denial.
#[cfg(any(feature = "vael-env", feature = "node-compat"))]
pub(crate) fn env_list_state(
    engine: &PermissionEngine,
    base: &Path,
) -> Result<PermissionState, PermissionError> {
    engine.query(
        PermissionDomain::Env,
        Some(Verb::Env(EnvVerb::List)),
        None,
        base,
    )
}

/// Whether enumeration must fail closed for lack of any `env:list`
/// permission: the aggregate state is denied, or the candidate key
/// universe is non-empty yet no candidate passes `List` (for example
/// an explicit deny-list over every key alongside a read grant). An
/// empty candidate universe defers to the aggregate state alone, so a
/// genuinely empty environment with a list grant still enumerates to
/// an empty result instead of throwing.
#[cfg(any(feature = "vael-env", feature = "node-compat"))]
pub(crate) fn env_list_gate_denied(
    engine: &PermissionEngine,
    base: &Path,
    candidates: &[String],
    origin: &str,
    operation: &str,
) -> bool {
    match env_list_state(engine, base) {
        Ok(PermissionState::Denied) | Err(_) => true,
        Ok(_) => {
            !candidates.is_empty()
                && !candidates
                    .iter()
                    .any(|key| check_env(engine, EnvVerb::List, key, origin, operation).is_ok())
        }
    }
}

/// Checks one virtual-filesystem effect. `path` must be an absolute `/`
/// VFS path (relative spellings are rooted at `/` for the check).
#[cfg(feature = "node-compat")]
pub(crate) fn check_fs_virtual(
    engine: &PermissionEngine,
    verb: FsVerb,
    path: &str,
    origin: &str,
    operation: &str,
) -> Result<(), PermissionDenied> {
    let rooted = if path.starts_with('/') {
        path.to_owned()
    } else {
        format!("/{path}")
    };
    let canonical = match CanonicalVfsPath::parse_absolute(&rooted) {
        Ok(canonical) => canonical.as_str().to_owned(),
        Err(_) => {
            return Err(PermissionDenied {
                verb: vaeljs_module_policy::permissions::Verb::Fs(verb),
                by: vaeljs_module_policy::permissions::DecisionBy::Rules,
                operation: operation.to_owned(),
            });
        }
    };
    check_fs_resolved(
        engine,
        verb,
        Namespace::Virtual,
        &canonical,
        origin,
        operation,
    )
}

/// Checks one npm-virtual-filesystem effect. A leading `/` (and the
/// `/__vael_npm__/` routing prefix used by the node facade) is stripped
/// before the canonical npm id is formed.
#[cfg(any(feature = "npm", feature = "node-compat"))]
pub(crate) fn check_fs_npm(
    engine: &PermissionEngine,
    verb: FsVerb,
    path: &str,
    origin: &str,
    operation: &str,
) -> Result<(), PermissionDenied> {
    let trimmed = path.trim_start_matches('/');
    let canonical = trimmed
        .strip_prefix("__vael_npm__/")
        .unwrap_or(trimmed)
        .to_owned();
    check_fs_resolved(engine, verb, Namespace::Npm, &canonical, origin, operation)
}

fn check_fs_resolved(
    engine: &PermissionEngine,
    verb: FsVerb,
    namespace: Namespace,
    canonical_path: &str,
    origin: &str,
    operation: &str,
) -> Result<(), PermissionDenied> {
    let event = event(
        origin,
        operation,
        PermissionDetail::Fs {
            verb,
            namespace,
            path: canonical_path.to_owned(),
            role: FileRole::Single,
            follow: false,
            via_handle: false,
        },
    );
    engine.evaluate(&event)
}

// ---------------------------------------------------------------------------
// Network permission checks (`net` domain)
//
// Every network effect is checked in Rust at the boundary that performs
// it, before DNS, before `connect()`, before `bind()`, and before an
// accepted peer is admitted to JS. Callers gate on the sealed
// `allow_all` fast path (`PermissionRuntimeState::is_unrestricted_fast_path`)
// and skip these helpers entirely there; the SSRF guard in
// `vaeljs-std::fetch` stays in force regardless.
//
// Phase contract (see the policy matcher): a `Request`-phase connect
// check may name a hostname with no resolved IP; a `Resolved`/`Use`
// check must carry the concrete pinned IP and a nonzero port. The
// resolved-IP check therefore runs twice for special-use addresses
// (loopback/private/link-local/...): once with the logical hostname
// (so `host:` name grants and CIDR denies both apply) and once with
// the bare IP (so a name grant alone cannot reach a special-use
// address without an explicit IP/CIDR/unscoped grant, per spec 5.2.3).
// ---------------------------------------------------------------------------

fn event_at(
    origin: &str,
    operation: &str,
    phase: Phase,
    detail: PermissionDetail,
) -> PermissionEvent {
    PermissionEvent {
        id: 0,
        step: 0,
        runtime_id: 0,
        origin: origin.to_owned(),
        operation: operation.to_owned(),
        mode: Mode::Sync,
        phase,
        detail,
    }
}

/// A cloned network-permission snapshot for checks that run off the
/// isolate thread (accept loops, dial workers): the tree-shared engine
/// plus the sealed fast-path flag captured at listener/dial creation.
#[derive(Clone)]
#[allow(dead_code)]
pub(crate) struct NetPermSnapshot {
    /// Tree-shared permission engine.
    pub(crate) engine: Arc<PermissionEngine>,
    /// Anchored startup cwd for selector queries. `None` on the
    /// sealed fast path — never cloned or computed there.
    pub(crate) cwd: Option<PathBuf>,
    /// Sealed unrestricted fast path: every check is skipped.
    pub(crate) fast_path: bool,
}

#[allow(dead_code)]
impl NetPermSnapshot {
    /// Captures the snapshot from an `OpState`, falling back to the
    /// closed `deny_all` engine when no permission state is installed
    /// (missing state fails closed, never unrestricted).
    pub(crate) fn from_state(state: &OpState) -> Self {
        match state.try_borrow::<PermissionRuntimeState>() {
            Some(perm) if perm.is_unrestricted_fast_path() => Self {
                engine: Arc::clone(&perm.engine),
                cwd: None,
                fast_path: true,
            },
            Some(perm) => Self {
                engine: Arc::clone(&perm.engine),
                cwd: perm.startup_cwd.clone(),
                fast_path: false,
            },
            None => Self {
                engine: fallback_engine(),
                cwd: Some(startup_cwd()),
                fast_path: false,
            },
        }
    }

    /// The snapshot cwd as a path slice; empty on the fast path.
    pub(crate) fn cwd_path(&self) -> &Path {
        self.cwd.as_deref().unwrap_or_else(|| Path::new(""))
    }
}

/// Whether `ip` is a special-use address (loopback, private, link-local,
/// unspecified, multicast, documentation, benchmarking, CGNAT, or
/// otherwise non-public) that a DNS name grant alone must not reach.
#[allow(dead_code)]
pub(crate) fn ip_requires_explicit_grant(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            let [a, b, c, _] = v4.octets();
            v4.is_loopback()
                || v4.is_private()
                || v4.is_link_local()
                || v4.is_unspecified()
                || v4.is_multicast()
                || v4.is_broadcast()
                || v4.is_documentation()
                || a == 0
                || (a == 100 && (64..=127).contains(&b))
                || (a == 192 && b == 0 && c == 0)
                || (a == 198 && (18..=19).contains(&b))
                || a >= 240
        }
        IpAddr::V6(v6) => {
            if let Some(v4) = v6.to_ipv4_mapped() {
                return ip_requires_explicit_grant(IpAddr::V4(v4));
            }
            if let Some(v4) = v6.to_ipv4() {
                return ip_requires_explicit_grant(IpAddr::V4(v4));
            }
            let segs = v6.segments();
            // IPv4-translated ::ffff:0:0:0/96 (before the mapped
            // shortcut below would otherwise return the embedded
            // address's own classification).
            (segs[0] == 0
                && segs[1] == 0
                && segs[2] == 0
                && segs[3] == 0
                && segs[4] == 0
                && segs[5] == 0xffff
                && segs[6] == 0)
                || v6.is_loopback()
                || v6.is_unspecified()
                || v6.is_multicast()
                || (segs[0] & 0xfe00) == 0xfc00
                || (segs[0] & 0xffc0) == 0xfe80
                || (segs[0] & 0xffc0) == 0xfec0
                || segs[0] == 0x0064
                || segs[0] == 0x2002
                || (segs[0] == 0x2001 && segs[1] == 0x0db8) // 2001:db8::/32 documentation
                || (segs[0] == 0x0100 && segs[1] == 0 && segs[2] == 0 && segs[3] == 0) // 0100::/64 discard-only
                || (segs[0] == 0x2001 && segs[1] == 0x0002 && segs[2] == 0) // 2001:2::/48 benchmarking
                || (segs[0] == 0x2001 && (segs[1] & 0xfff0) == 0x0010) // 2001:10::/28 ORCHID
                || (segs[0] == 0x2001 && (segs[1] & 0xfff0) == 0x0020) // 2001:20::/28 ORCHIDv2
        }
    }
}

#[allow(dead_code)]
#[allow(clippy::too_many_arguments)]
fn net_event(
    verb: NetVerb,
    transport: Transport,
    host: Option<&str>,
    port: Option<u16>,
    ip: Option<IpAddr>,
    peer_port: Option<u16>,
    ipc_path: Option<String>,
    scheme: Option<&str>,
    method: Option<&str>,
    rrtype: Option<&str>,
    hop: u32,
    attempt: u32,
    phase: Phase,
    origin: &str,
    operation: &str,
) -> PermissionEvent {
    event_at(
        origin,
        operation,
        phase,
        PermissionDetail::Net {
            verb,
            transport,
            host: host.map(ToOwned::to_owned),
            port,
            ip,
            peer_port,
            ipc_path,
            scheme: scheme.map(ToOwned::to_owned),
            method: method.map(ToOwned::to_owned),
            rrtype: rrtype.map(str::to_ascii_uppercase),
            hop,
            attempt,
        },
    )
}

/// Checks a DNS question (`net:dns` on the normalized name). Used for
/// explicit `node:dns` operations and for the implicit resolution a
/// dial performs before connecting. Literal-IP dials skip this check.
#[allow(dead_code)]
pub(crate) fn check_net_dns(
    engine: &PermissionEngine,
    name: &str,
    rrtype: Option<&str>,
    origin: &str,
    operation: &str,
) -> Result<(), PermissionDenied> {
    let event = net_event(
        NetVerb::Dns,
        Transport::Dns,
        Some(name),
        None,
        None,
        None,
        None,
        None,
        None,
        rrtype,
        0,
        0,
        Phase::Request,
        origin,
        operation,
    );
    engine.evaluate(&event)
}

/// Checks one resolved DNS answer IP (`net:dns` with a concrete
/// IP): explicit IP/CIDR denies on the `dns` verb apply to returned
/// A/AAAA records even when the name itself is granted (M5).
#[allow(dead_code)]
pub(crate) fn check_net_dns_resolved(
    engine: &PermissionEngine,
    name: &str,
    ip: IpAddr,
    rrtype: Option<&str>,
    origin: &str,
    operation: &str,
) -> Result<(), PermissionDenied> {
    let event = net_event(
        NetVerb::Dns,
        Transport::Dns,
        Some(name),
        None,
        Some(ip),
        None,
        None,
        None,
        None,
        rrtype,
        0,
        0,
        Phase::Resolved,
        origin,
        operation,
    );
    engine.evaluate(&event)
}

/// Checks one logical connect endpoint (`net:connect`) at request
/// phase: `host` is the logical hostname or literal IP as dialed and
/// `ip` is `None` until resolution pins a concrete address.
#[allow(clippy::too_many_arguments)]
#[allow(dead_code)]
pub(crate) fn check_net_connect(
    engine: &PermissionEngine,
    transport: Transport,
    host: Option<&str>,
    port: Option<u16>,
    ip: Option<IpAddr>,
    scheme: Option<&str>,
    method: Option<&str>,
    hop: u32,
    attempt: u32,
    origin: &str,
    operation: &str,
) -> Result<(), PermissionDenied> {
    let phase = if ip.is_some() {
        Phase::Resolved
    } else {
        Phase::Request
    };
    let event = net_event(
        NetVerb::Connect,
        transport,
        host,
        port,
        ip,
        None,
        None,
        scheme,
        method,
        None,
        hop,
        attempt,
        phase,
        origin,
        operation,
    );
    engine.evaluate(&event)
}

/// Checks a resolved concrete IP before `connect()` (DNS-rebinding
/// guard): the logical hostname check (name grants + IP/CIDR denies)
/// plus, for special-use addresses, a bare-IP check so a name grant
/// alone never reaches loopback/private space.
#[allow(clippy::too_many_arguments)]
#[allow(dead_code)]
pub(crate) fn check_net_connect_resolved(
    engine: &PermissionEngine,
    transport: Transport,
    host: Option<&str>,
    port: u16,
    ip: IpAddr,
    scheme: Option<&str>,
    method: Option<&str>,
    hop: u32,
    attempt: u32,
    origin: &str,
    operation: &str,
) -> Result<(), PermissionDenied> {
    check_net_connect(
        engine,
        transport,
        host,
        Some(port),
        Some(ip),
        scheme,
        method,
        hop,
        attempt,
        origin,
        operation,
    )?;
    if ip_requires_explicit_grant(ip) {
        check_net_connect(
            engine,
            transport,
            None,
            Some(port),
            Some(ip),
            scheme,
            method,
            hop,
            attempt,
            origin,
            operation,
        )?;
    }
    Ok(())
}

/// Checks a bind/listen endpoint (`net:listen`) before binding. Port
/// `0` (ephemeral) is allowed at request phase only with an explicit
/// ephemeral listen grant; see [`check_net_listen_assigned_denied`].
#[allow(dead_code)]
pub(crate) fn check_net_listen(
    engine: &PermissionEngine,
    transport: Transport,
    host: Option<&str>,
    port: Option<u16>,
    ip: Option<IpAddr>,
    origin: &str,
    operation: &str,
) -> Result<(), PermissionDenied> {
    let event = net_event(
        NetVerb::Listen,
        transport,
        host,
        port,
        ip,
        None,
        None,
        None,
        None,
        None,
        0,
        0,
        Phase::Request,
        origin,
        operation,
    );
    engine.evaluate(&event)
}

/// After binding an ephemeral (port `0`) listener, refuses to publish
/// or accept on the assigned port when an exact deny covers it.
#[allow(dead_code)]
pub(crate) fn check_net_listen_assigned_denied(
    engine: &PermissionEngine,
    base: &Path,
    host: &str,
    port: u16,
    origin: &str,
    operation: &str,
) -> Result<(), PermissionDenied> {
    check_net_listen_assigned_denied_for_host(
        engine,
        base,
        host,
        port,
        origin,
        operation,
        Transport::Tcp,
        None,
    )
}

/// [`check_net_listen_assigned_denied`] additionally checking the
/// original requested bind hostname when it differs from the
/// assigned local IP, failing closed on any `query` error, and
/// running hook evaluation (a concrete `net:listen` event) when the
/// query state is `Conditional`.
#[allow(dead_code)]
#[allow(clippy::too_many_arguments)]
pub(crate) fn check_net_listen_assigned_denied_for_host(
    engine: &PermissionEngine,
    base: &Path,
    host: &str,
    port: u16,
    origin: &str,
    operation: &str,
    transport: Transport,
    requested_host: Option<&str>,
) -> Result<(), PermissionDenied> {
    use vaeljs_module_policy::permissions::PermissionState;
    let denied = || PermissionDenied {
        verb: Verb::Net(NetVerb::Listen),
        by: vaeljs_module_policy::permissions::DecisionBy::Rules,
        operation: operation.to_owned(),
    };
    let mut candidates: Vec<&str> = vec![host];
    if let Some(requested) = requested_host
        && !requested.is_empty()
        && requested != host
    {
        candidates.push(requested);
    }
    for candidate in candidates {
        let selector = if candidate.contains(':') && !candidate.starts_with('[') {
            format!("host:[{candidate}]:{port}")
        } else {
            format!("host:{candidate}:{port}")
        };
        match engine.query(
            vaeljs_module_policy::permissions::PermissionDomain::Net,
            Some(Verb::Net(NetVerb::Listen)),
            Some(&selector),
            base,
        ) {
            Ok(PermissionState::Denied) => return Err(denied()),
            Ok(PermissionState::Granted) => {}
            Ok(PermissionState::Conditional) => {
                let ip = candidate.parse::<IpAddr>().ok();
                check_net_listen(
                    engine,
                    transport,
                    Some(candidate),
                    Some(port),
                    ip,
                    origin,
                    operation,
                )?;
            }
            // Fail closed: a query error must never read as granted.
            Err(_) => return Err(denied()),
        }
    }
    Ok(())
}

/// Checks admission of one accepted peer (`net:accept`) with the local
/// endpoint and the remote peer address. Denied peers are closed by
/// the caller before any byte reaches JS.
#[allow(dead_code)]
#[allow(clippy::too_many_arguments)]
pub(crate) fn check_net_accept(
    engine: &PermissionEngine,
    transport: Transport,
    local_host: Option<&str>,
    local_port: u16,
    peer_ip: IpAddr,
    peer_port: u16,
    origin: &str,
    operation: &str,
) -> Result<(), PermissionDenied> {
    let event = net_event(
        NetVerb::Accept,
        transport,
        local_host,
        Some(local_port),
        Some(peer_ip),
        Some(peer_port),
        None,
        None,
        None,
        None,
        0,
        0,
        Phase::Use,
        origin,
        operation,
    );
    engine.evaluate(&event)
}

/// Checks one datagram endpoint (`net:send` / `net:receive`).
#[allow(dead_code)]
#[allow(clippy::too_many_arguments)]
pub(crate) fn check_net_datagram(
    engine: &PermissionEngine,
    verb: NetVerb,
    host: Option<&str>,
    port: Option<u16>,
    ip: Option<IpAddr>,
    origin: &str,
    operation: &str,
) -> Result<(), PermissionDenied> {
    let phase = if ip.is_some() {
        Phase::Resolved
    } else {
        Phase::Request
    };
    let event = net_event(
        verb,
        Transport::Udp,
        host,
        port,
        ip,
        None,
        None,
        None,
        None,
        None,
        0,
        0,
        phase,
        origin,
        operation,
    );
    engine.evaluate(&event)
}

/// Canonicalizes a guest IPC path to the absolute form the policy
/// matcher expects: relative paths anchor at the startup cwd,
/// `..` components and symlink/reparse ancestors are rejected
/// outright, and Windows named pipes are normalized
/// case-insensitively to `\\.\pipe\...`.
#[allow(dead_code)]
pub(crate) fn canonical_ipc_path(base: &Path, raw: &str) -> Result<String, PermissionDenied> {
    let ipc_denied = || PermissionDenied {
        verb: Verb::Net(NetVerb::Ipc),
        by: vaeljs_module_policy::permissions::DecisionBy::Rules,
        operation: "ipc".to_owned(),
    };
    if raw.contains('\0') {
        return Err(ipc_denied());
    }
    // Windows named pipes, case-insensitive prefix normalization:
    // `\\.\PIPE\x`, `//./pipe/x` etc. canonicalize to `\\.\pipe\x`
    // so the matcher parses them as Windows pipes, not Unix paths.
    let lower = raw.to_ascii_lowercase();
    let pipe_rest = if lower.starts_with(r"\\.\pipe\") {
        Some(&raw[r"\\.\pipe\".len()..])
    } else if lower.starts_with("//./pipe/") {
        Some(&raw["//./pipe/".len()..])
    } else {
        None
    };
    if let Some(rest) = pipe_rest {
        if rest.is_empty()
            || rest
                .split(['\\', '/'])
                .any(|part| part.is_empty() || part == "." || part == "..")
        {
            return Err(ipc_denied());
        }
        return Ok(format!(r"\\.\pipe\{rest}"));
    }
    let raw_path = Path::new(raw);
    // Reject traversal outright — never fold `..` lexically across a
    // component the policy never saw.
    if raw_path
        .components()
        .any(|component| matches!(component, Component::ParentDir))
    {
        return Err(ipc_denied());
    }
    let absolute = if raw_path.is_absolute() {
        raw_path.to_path_buf()
    } else {
        base.join(raw_path)
    };
    let mut normalized = PathBuf::new();
    for component in absolute.components() {
        if !matches!(component, Component::CurDir) {
            normalized.push(component.as_os_str());
        }
    }
    if normalized.as_os_str().is_empty() {
        normalized = absolute;
    }
    // Reject symlink/reparse ancestors (and leaf) that exist.
    {
        let mut current = PathBuf::new();
        for component in normalized.components() {
            current.push(component.as_os_str());
            match std::fs::symlink_metadata(&current) {
                Ok(meta) if metadata_is_link_or_reparse(&meta) => {
                    return Err(ipc_denied());
                }
                Ok(_) => {}
                Err(_) => break,
            }
        }
    }
    if cfg!(windows) {
        Ok(normalized.to_string_lossy().replace('\\', "/"))
    } else {
        Ok(normalized.to_string_lossy().into_owned())
    }
}

/// Checks one local IPC endpoint (`net:ipc`) before connecting to or
/// binding a Unix-domain socket / named pipe. `ipc_path` must already
/// be canonical (see [`canonical_ipc_path`]).
#[allow(dead_code)]
pub(crate) fn check_net_ipc(
    engine: &PermissionEngine,
    ipc_path: &str,
    origin: &str,
    operation: &str,
) -> Result<(), PermissionDenied> {
    let event = net_event(
        NetVerb::Ipc,
        Transport::Unix,
        None,
        None,
        None,
        None,
        Some(ipc_path.to_owned()),
        None,
        None,
        None,
        0,
        0,
        Phase::Request,
        origin,
        operation,
    );
    engine.evaluate(&event)
}

/// [`vaeljs_std::fetch::FetchNetAuthorizer`] backed by one runtime's
/// permission engine. Installed on fetch/download options whenever
/// the runtime is not on the sealed fast path. Denials return the
/// canonical `domain:verb` name only — never target values.
#[cfg(any(
    feature = "vael-fetch",
    feature = "vael-s3",
    all(feature = "vael-otel", not(target_arch = "wasm32"))
))]
pub(crate) struct EngineFetchAuthorizer {
    engine: Arc<PermissionEngine>,
    origin: &'static str,
    operation: &'static str,
}

#[cfg(any(
    feature = "vael-fetch",
    feature = "vael-s3",
    all(feature = "vael-otel", not(target_arch = "wasm32"))
))]
impl vaeljs_std::fetch::FetchNetAuthorizer for EngineFetchAuthorizer {
    fn authorize_dns(&self, host: &str, rrtype: Option<&str>) -> Result<(), String> {
        check_net_dns(&self.engine, host, rrtype, self.origin, self.operation)
            .map_err(|denied| denied.verb.name().to_owned())
    }

    fn authorize_connect(
        &self,
        host: Option<&str>,
        port: u16,
        ip: Option<IpAddr>,
        scheme: Option<&str>,
        method: Option<&str>,
        hop: u32,
    ) -> Result<(), String> {
        let transport = if scheme == Some("https") {
            Transport::Tls
        } else {
            Transport::Tcp
        };
        let result = match ip {
            Some(ip) => check_net_connect_resolved(
                &self.engine,
                transport,
                host,
                port,
                ip,
                scheme,
                method,
                hop,
                0,
                self.origin,
                self.operation,
            ),
            None => check_net_connect(
                &self.engine,
                transport,
                host,
                Some(port),
                None,
                scheme,
                method,
                hop,
                0,
                self.origin,
                self.operation,
            ),
        };
        result.map_err(|denied| denied.verb.name().to_owned())
    }
}

/// Builds the fetch authorizer for one `{vael,web}:fetch` origin from
/// an `OpState`: `None` on the sealed fast path, otherwise an
/// engine-backed authorizer (the closed fallback engine when no
/// permission state is installed).
#[cfg(any(
    feature = "vael-fetch",
    feature = "vael-s3",
    all(feature = "vael-otel", not(target_arch = "wasm32"))
))]
#[allow(dead_code)] // caller(s) gated narrower than this helper in solo builds
pub(crate) fn fetch_authorizer_from_state(
    state: &OpState,
    origin: &'static str,
) -> Option<Arc<dyn vaeljs_std::fetch::FetchNetAuthorizer>> {
    net_authorizer_from_state(state, origin, "fetch")
}

/// Builds a fetch authorizer for any net service that speaks HTTP
/// (`vael:s3`, `vael:otel`, …) from an `OpState`: `None` on the
/// sealed fast path, otherwise engine-backed (closed fallback when
/// no permission state is installed).
#[cfg(any(
    feature = "vael-fetch",
    feature = "vael-s3",
    all(feature = "vael-otel", not(target_arch = "wasm32"))
))]
#[allow(dead_code)] // caller(s) gated narrower than this helper in solo builds
pub(crate) fn net_authorizer_from_state(
    state: &OpState,
    origin: &'static str,
    operation: &'static str,
) -> Option<Arc<dyn vaeljs_std::fetch::FetchNetAuthorizer>> {
    match state.try_borrow::<PermissionRuntimeState>() {
        Some(perm) if perm.is_unrestricted_fast_path() => None,
        Some(perm) => Some(Arc::new(EngineFetchAuthorizer {
            engine: Arc::clone(&perm.engine),
            origin,
            operation,
        })),
        None => Some(Arc::new(EngineFetchAuthorizer {
            engine: fallback_engine(),
            origin,
            operation,
        })),
    }
}

/// Builds a fetch authorizer directly from a permission engine (for
/// services constructed before any `OpState` exists, such as the
/// OTLP exporter table): `None` on the sealed fast path.
#[cfg(any(
    feature = "vael-fetch",
    feature = "vael-s3",
    all(feature = "vael-otel", not(target_arch = "wasm32"))
))]
#[allow(dead_code)]
pub(crate) fn net_authorizer_from_engine(
    engine: &Arc<PermissionEngine>,
    origin: &'static str,
    operation: &'static str,
) -> Option<Arc<dyn vaeljs_std::fetch::FetchNetAuthorizer>> {
    if engine.is_unrestricted_fast_path() {
        return None;
    }
    Some(Arc::new(EngineFetchAuthorizer {
        engine: Arc::clone(engine),
        origin,
        operation,
    }))
}

/// [`vaeljs_std::ssh::SshPermissionAuthorizer`] backed by one
/// runtime's permission engine (plus its anchored cwd for IPC
/// canonicalization and its isolated env store for the agent
/// socket lookup). Agent authorization covers, in order,
/// `sys:control@resource:agent`, `env:read@key:SSH_AUTH_SOCK` when
/// the socket path came from the environment, and `net:ipc` on the
/// canonical socket/pipe path. The `SSH_AUTH_SOCK` value is only
/// ever read through [`Self::agent_env_value`], which the SSH core
/// calls strictly after the sys/env access check succeeds.
pub(crate) struct EngineSshAuthorizer {
    engine: Arc<PermissionEngine>,
    cwd: PathBuf,
    /// The runtime's isolated env store, when one is installed
    /// (feature-dependent); the agent socket is read from it, never
    /// from the live host process environment.
    #[cfg(any(
        feature = "vael-env",
        feature = "node-compat",
        feature = "vael-ansi",
        feature = "vael-fmt",
        feature = "vael-log",
        feature = "vael-metrics",
        feature = "vael-trace"
    ))]
    env_store: Option<crate::runtime::WorkerEnvStore>,
}

impl EngineSshAuthorizer {
    /// `sys:control@resource:agent` plus, when `from_env`,
    /// `env:read@key:SSH_AUTH_SOCK` — the access half of agent
    /// authorization, evaluated before any env value is read.
    fn check_agent_access(&self, from_env: bool) -> Result<(), String> {
        check_sys(
            &self.engine,
            SysVerb::Control,
            "agent",
            "agent",
            "vael:ssh",
            "agent",
        )
        .map_err(|denied| denied.verb.name().to_owned())?;
        if from_env {
            let event = event(
                "vael:ssh",
                "agent",
                PermissionDetail::Env {
                    verb: vaeljs_module_policy::permissions::EnvVerb::Read,
                    key: "SSH_AUTH_SOCK".to_owned(),
                    store: vaeljs_module_policy::permissions::EnvStore::Process,
                    purpose: vaeljs_module_policy::permissions::EnvPurpose::Direct,
                },
            );
            self.engine
                .evaluate(&event)
                .map_err(|denied| denied.verb.name().to_owned())?;
        }
        Ok(())
    }

    /// `net:ipc` on the canonical form of `socket_path` — the path
    /// half of agent authorization.
    fn check_agent_path(&self, socket_path: &str) -> Result<(), String> {
        let canonical = canonical_ipc_path(&self.cwd, socket_path)
            .map_err(|denied| denied.verb.name().to_owned())?;
        check_net_ipc(&self.engine, &canonical, "vael:ssh", "agent")
            .map_err(|denied| denied.verb.name().to_owned())
    }
}

impl vaeljs_std::ssh::SshPermissionAuthorizer for EngineSshAuthorizer {
    fn authorize_dns(&self, host: &str) -> Result<(), String> {
        check_net_dns(&self.engine, host, None, "vael:ssh", "connect")
            .map_err(|denied| denied.verb.name().to_owned())
    }

    fn authorize_connect(
        &self,
        host: Option<&str>,
        port: u16,
        ip: Option<IpAddr>,
    ) -> Result<(), String> {
        let result = match ip {
            Some(ip) => check_net_connect_resolved(
                &self.engine,
                Transport::Tcp,
                host,
                port,
                ip,
                None,
                None,
                0,
                0,
                "vael:ssh",
                "connect",
            ),
            None => check_net_connect(
                &self.engine,
                Transport::Tcp,
                host,
                Some(port),
                None,
                None,
                None,
                0,
                0,
                "vael:ssh",
                "connect",
            ),
        };
        result.map_err(|denied| denied.verb.name().to_owned())
    }

    fn authorize_agent(&self, socket_path: &str, from_env: bool) -> Result<(), String> {
        self.check_agent_access(from_env)?;
        self.check_agent_path(socket_path)
    }

    fn authorize_agent_access(&self, from_env: bool) -> Result<(), String> {
        self.check_agent_access(from_env)
    }

    fn authorize_agent_path(&self, socket_path: &str) -> Result<(), String> {
        self.check_agent_path(socket_path)
    }

    fn agent_env_value(&self, key: &str) -> Option<String> {
        // Reached only after `authorize_agent_access` succeeded in
        // the checked flow: read the runtime's isolated env store,
        // never the live host process environment.
        #[cfg(any(
            feature = "vael-env",
            feature = "node-compat",
            feature = "vael-ansi",
            feature = "vael-fmt",
            feature = "vael-log",
            feature = "vael-metrics",
            feature = "vael-trace"
        ))]
        if let Some(store) = &self.env_store {
            return store.ssh_auth_sock(key);
        }
        std::env::var_os(key)
            .filter(|value| !value.is_empty())
            .map(|value| value.to_string_lossy().into_owned())
    }
}

/// Builds the SSH authorizer from an `OpState`: `None` on the sealed
/// fast path, otherwise engine-backed (closed fallback when no
/// permission state is installed).
pub(crate) fn ssh_authorizer_from_state(
    state: &OpState,
) -> Option<Arc<dyn vaeljs_std::ssh::SshPermissionAuthorizer>> {
    // Clone the isolated env-store handle (an `Arc` inside) so the
    // authorizer can read `SSH_AUTH_SOCK` from the runtime store
    // after authorization instead of the live process environment.
    #[cfg(any(
        feature = "vael-env",
        feature = "node-compat",
        feature = "vael-ansi",
        feature = "vael-fmt",
        feature = "vael-log",
        feature = "vael-metrics",
        feature = "vael-trace"
    ))]
    let env_store = state
        .try_borrow::<crate::runtime::WorkerEnvStore>()
        .cloned();
    match state.try_borrow::<PermissionRuntimeState>() {
        Some(perm) if perm.is_unrestricted_fast_path() => None,
        Some(perm) => Some(Arc::new(EngineSshAuthorizer {
            engine: Arc::clone(&perm.engine),
            cwd: perm.startup_cwd_owned(),
            #[cfg(any(
                feature = "vael-env",
                feature = "node-compat",
                feature = "vael-ansi",
                feature = "vael-fmt",
                feature = "vael-log",
                feature = "vael-metrics",
                feature = "vael-trace"
            ))]
            env_store,
        })),
        None => Some(Arc::new(EngineSshAuthorizer {
            engine: fallback_engine(),
            cwd: startup_cwd(),
            #[cfg(any(
                feature = "vael-env",
                feature = "node-compat",
                feature = "vael-ansi",
                feature = "vael-fmt",
                feature = "vael-log",
                feature = "vael-metrics",
                feature = "vael-trace"
            ))]
            env_store,
        })),
    }
}

/// [`vaeljs_messaging_core::MessagingNetAuthorizer`] backed by one
/// runtime's permission engine.
#[cfg(any(feature = "vael-redis", feature = "vael-nats", feature = "vael-amqp"))]
pub(crate) struct EngineMessagingAuthorizer {
    engine: Arc<PermissionEngine>,
    origin: &'static str,
}

#[cfg(any(feature = "vael-redis", feature = "vael-nats", feature = "vael-amqp"))]
impl vaeljs_messaging_core::MessagingNetAuthorizer for EngineMessagingAuthorizer {
    fn authorize_dns(&self, host: &str, tls: bool) -> Result<(), String> {
        let _ = tls;
        check_net_dns(&self.engine, host, None, self.origin, "connect")
            .map_err(|denied| denied.verb.name().to_owned())
    }

    fn authorize_connect(
        &self,
        host: Option<&str>,
        port: u16,
        ip: Option<IpAddr>,
        tls: bool,
    ) -> Result<(), String> {
        let transport = if tls { Transport::Tls } else { Transport::Tcp };
        let result = match ip {
            Some(ip) => check_net_connect_resolved(
                &self.engine,
                transport,
                host,
                port,
                ip,
                None,
                None,
                0,
                0,
                self.origin,
                "connect",
            ),
            None => check_net_connect(
                &self.engine,
                transport,
                host,
                Some(port),
                None,
                None,
                None,
                0,
                0,
                self.origin,
                "connect",
            ),
        };
        result.map_err(|denied| denied.verb.name().to_owned())
    }
}

/// Builds the messaging authorizer for one origin from an
/// `OpState`: `None` on the sealed fast path, otherwise
/// engine-backed (closed fallback when missing).
#[cfg(any(feature = "vael-redis", feature = "vael-nats", feature = "vael-amqp"))]
pub(crate) fn messaging_authorizer_from_state(
    state: &OpState,
    origin: &'static str,
) -> Option<Arc<dyn vaeljs_messaging_core::MessagingNetAuthorizer>> {
    match state.try_borrow::<PermissionRuntimeState>() {
        Some(perm) if perm.is_unrestricted_fast_path() => None,
        Some(perm) => Some(Arc::new(EngineMessagingAuthorizer {
            engine: Arc::clone(&perm.engine),
            origin,
        })),
        None => Some(Arc::new(EngineMessagingAuthorizer {
            engine: fallback_engine(),
            origin,
        })),
    }
}

/// [`vaeljs_remote::RemoteNetAuthorizer`] backed by one runtime's
/// permission engine. Installed on the guest runtime's remote
/// module client in checked mode only; host CLI package-management
/// clients (`vjs add`/`install`) never install one.
pub(crate) struct EngineRemoteAuthorizer {
    engine: Arc<PermissionEngine>,
}

impl vaeljs_remote::RemoteNetAuthorizer for EngineRemoteAuthorizer {
    fn authorize_dns(&self, host: &str) -> Result<(), String> {
        check_net_dns(&self.engine, host, None, "loader", "remoteImport")
            .map_err(|denied| denied.verb.name().to_owned())
    }

    fn authorize_connect(
        &self,
        host: Option<&str>,
        port: u16,
        ip: Option<IpAddr>,
        scheme: Option<&str>,
    ) -> Result<(), String> {
        let transport = if scheme == Some("https") {
            Transport::Tls
        } else {
            Transport::Tcp
        };
        let result = match ip {
            Some(ip) => check_net_connect_resolved(
                &self.engine,
                transport,
                host,
                port,
                ip,
                scheme,
                Some("GET"),
                0,
                0,
                "loader",
                "remoteImport",
            ),
            None => check_net_connect(
                &self.engine,
                transport,
                host,
                Some(port),
                None,
                scheme,
                Some("GET"),
                0,
                0,
                "loader",
                "remoteImport",
            ),
        };
        result.map_err(|denied| denied.verb.name().to_owned())
    }
}

/// Builds the remote-loader authorizer directly from a permission
/// engine: `None` on the sealed fast path (zero added work for
/// unrestricted runtimes).
pub(crate) fn remote_authorizer_from_engine(
    engine: &Arc<PermissionEngine>,
) -> Option<Arc<dyn vaeljs_remote::RemoteNetAuthorizer>> {
    if engine.is_unrestricted_fast_path() {
        return None;
    }
    Some(Arc::new(EngineRemoteAuthorizer {
        engine: Arc::clone(engine),
    }))
}

/// Resolves and policy-checks a `vael:fetch` download destination
/// (`fs:write` on the checked path, or the raw path on the fast
/// path). The returned anchored path is what the download staging
/// code must use — never the raw guest string.
#[cfg(feature = "vael-fetch")]
pub(crate) fn check_download_dest(
    state: &OpState,
    raw: &str,
    origin: &str,
    operation: &str,
    overwrite: bool,
) -> Result<PathBuf, PermissionDenied> {
    match state.try_borrow::<PermissionRuntimeState>() {
        Some(perm) if perm.is_unrestricted_fast_path() => Ok(PathBuf::from(raw)),
        Some(perm) => {
            let resolved = check_fs_host_checked(
                &perm.engine,
                perm.startup_cwd_path(),
                FsVerb::Write,
                raw,
                false,
                origin,
                operation,
            )?;
            // Replacing an existing file also requires `fs:remove`.
            if overwrite || resolved.exists() {
                check_fs_host_checked(
                    &perm.engine,
                    perm.startup_cwd_path(),
                    FsVerb::Remove,
                    raw,
                    false,
                    origin,
                    operation,
                )?;
            }
            Ok(resolved)
        }
        None => {
            let cwd = startup_cwd();
            let resolved = check_fs_host_checked(
                &fallback_engine(),
                &cwd,
                FsVerb::Write,
                raw,
                false,
                origin,
                operation,
            )?;
            if overwrite || resolved.exists() {
                check_fs_host_checked(
                    &fallback_engine(),
                    &cwd,
                    FsVerb::Remove,
                    raw,
                    false,
                    origin,
                    operation,
                )?;
            }
            Ok(resolved)
        }
    }
}

/// Builds the download pre-commit re-check (spec §2/M2): re-runs the
/// `fs:write` (and, when overwriting or the destination now exists,
/// `fs:remove`) policy check against the live engine right before
/// the atomic commit, so a `revokeSync` during streaming rejects
/// before rename. `None` on the sealed fast path.
#[cfg(feature = "vael-fetch")]
pub(crate) fn download_precommit_from_state(
    state: &OpState,
    raw: String,
    origin: &'static str,
    operation: &'static str,
    overwrite: bool,
) -> Option<vaeljs_std::fetch::FetchPreCommitCheck> {
    match state.try_borrow::<PermissionRuntimeState>() {
        Some(perm) if perm.is_unrestricted_fast_path() => None,
        Some(perm) => {
            let engine = Arc::clone(&perm.engine);
            let cwd = perm.startup_cwd_path().to_path_buf();
            Some(Arc::new(move || {
                let resolved = check_fs_host_checked(
                    &engine,
                    &cwd,
                    FsVerb::Write,
                    &raw,
                    false,
                    origin,
                    operation,
                )
                .map_err(|denied| denied.verb.name().to_owned())?;
                if overwrite || resolved.exists() {
                    check_fs_host_checked(
                        &engine,
                        &cwd,
                        FsVerb::Remove,
                        &raw,
                        false,
                        origin,
                        operation,
                    )
                    .map_err(|denied| denied.verb.name().to_owned())?;
                }
                Ok(())
            }))
        }
        None => {
            let cwd = startup_cwd();
            Some(Arc::new(move || {
                let resolved = check_fs_host_checked(
                    &fallback_engine(),
                    &cwd,
                    FsVerb::Write,
                    &raw,
                    false,
                    origin,
                    operation,
                )
                .map_err(|denied| denied.verb.name().to_owned())?;
                if overwrite || resolved.exists() {
                    check_fs_host_checked(
                        &fallback_engine(),
                        &cwd,
                        FsVerb::Remove,
                        &raw,
                        false,
                        origin,
                        operation,
                    )
                    .map_err(|denied| denied.verb.name().to_owned())?;
                }
                Ok(())
            }))
        }
    }
}

// ---------------------------------------------------------------------------
// Run / FFI / native permission checks (Phase 5A)
//
// Every process spawn, signal delivery, worker creation, FFI effect
// and native addon load is authorized in Rust at the effect boundary
// before the OS operation starts. Callers skip these helpers entirely
// on the sealed unrestricted fast path. Denials carry only the
// canonical `domain:verb` name — never target values.
// ---------------------------------------------------------------------------

fn run_denied(verb: RunVerb, operation: &str) -> PermissionDenied {
    PermissionDenied {
        verb: Verb::Run(verb),
        by: vaeljs_module_policy::permissions::DecisionBy::Rules,
        operation: operation.to_owned(),
    }
}

/// Canonical absolute spelling of `path` (joined against `base` when
/// relative, `canonicalize`d when it exists, Windows verbatim prefix
/// stripped). Returns `None` for NUL-containing or `..`-traversing
/// spellings, which checked mode rejects outright.
#[allow(dead_code)]
pub(crate) fn canonical_absolute_path(base: &Path, path: &Path) -> Option<PathBuf> {
    if path.as_os_str().is_empty() {
        return None;
    }
    let text = path.to_string_lossy();
    if text.contains('\0') {
        return None;
    }
    if path
        .components()
        .any(|component| matches!(component, Component::ParentDir))
    {
        return None;
    }
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        base.join(path)
    };
    let mut normalized = PathBuf::new();
    for component in absolute.components() {
        if !matches!(component, Component::CurDir) {
            normalized.push(component.as_os_str());
        }
    }
    if normalized.as_os_str().is_empty() {
        normalized = absolute;
    }
    if let Ok(canonical) = std::fs::canonicalize(&normalized) {
        return Some(strip_windows_verbatim_prefix(&canonical));
    }
    Some(normalized)
}

/// Resolves a guest program spelling to the canonical absolute
/// executable an authorizer should check: path-like spellings anchor
/// at the child cwd (or startup cwd); bare names search the supplied
/// `PATH`/`PATHEXT` (runtime env store first, host fallback).
#[allow(dead_code)]
#[cfg(feature = "vael-exec")]
pub(crate) fn resolve_executable_checked(
    base: &Path,
    program: &str,
    cwd: Option<&Path>,
    path_var: Option<&str>,
    pathext_var: Option<&str>,
) -> Option<PathBuf> {
    if program.is_empty() || program.contains('\0') {
        return None;
    }
    let path_like =
        program.contains('/') || program.contains('\\') || Path::new(program).is_absolute();
    if path_like {
        let anchor = cwd.unwrap_or(base);
        return canonical_absolute_path(anchor, Path::new(program));
    }
    let prepend = cwd.map(|path| path.as_os_str());
    let found = vaeljs_std::exec::which_with_path(
        program,
        prepend,
        path_var.map(std::ffi::OsStr::new),
        pathext_var.map(std::ffi::OsStr::new),
    )
    .ok()
    .flatten()?;
    canonical_absolute_path(base, &found)
}

/// Checks one resolved host path (`fs:read`/`fs:write`/…) without the
/// checked-open symlink walk: the path is already canonicalized by
/// the caller (executable/library resolution), and the policy check
/// itself is what gates the effect.
#[allow(dead_code)]
pub(crate) fn check_fs_canonical(
    engine: &PermissionEngine,
    base: &Path,
    verb: FsVerb,
    canonical_abs: &Path,
    origin: &str,
    operation: &str,
) -> Result<(), PermissionDenied> {
    // Windows `canonicalize` yields `\\?\`-verbatim paths, which
    // `CanonicalPath::resolve` rejects as device/UNC namespaces.
    // This path is already canonicalized by the caller (loader /
    // exec resolution), so strip the prefix and policy-check the
    // normalized absolute path directly via `check_fs_resolved`
    // (the engine event), never via the Unix-only checked host-path
    // resolver that fails closed on Windows for provider opens.
    let stripped = strip_windows_verbatim_prefix(canonical_abs);
    let text = stripped.to_string_lossy().into_owned();
    let canonical = match CanonicalPath::resolve(&text, base) {
        Ok(canonical) => canonical.as_str().to_owned(),
        Err(_) => {
            return Err(PermissionDenied {
                verb: Verb::Fs(verb),
                by: vaeljs_module_policy::permissions::DecisionBy::Rules,
                operation: operation.to_owned(),
            });
        }
    };
    check_fs_resolved(engine, verb, Namespace::Host, &canonical, origin, operation)
}

#[allow(clippy::too_many_arguments)]
fn run_event(
    verb: RunVerb,
    executable: Option<String>,
    argc: u32,
    cwd: Option<String>,
    shell: bool,
    inherited_env: bool,
    pid: Option<u32>,
    signal: Option<String>,
    entry: Option<EntryKind>,
    origin: &str,
    operation: &str,
) -> PermissionEvent {
    event_at(
        origin,
        operation,
        Phase::Use,
        PermissionDetail::Run {
            verb,
            executable,
            argc,
            cwd,
            shell,
            inherited_env,
            pid,
            signal,
            entry,
        },
    )
}

/// Authorizes one spawn: `run:spawn` on the resolved executable,
/// `run:shell` additionally for shell modes, `fs:read` on the
/// executable itself and on an explicit child cwd. An unresolved
/// executable fails closed in checked mode.
#[allow(dead_code)]
#[allow(clippy::too_many_arguments)]
pub(crate) fn check_run_spawn(
    engine: &PermissionEngine,
    base: &Path,
    resolved: Option<&Path>,
    argc: u32,
    cwd: Option<&Path>,
    shell: bool,
    inherited_env: bool,
    origin: &str,
    operation: &str,
) -> Result<(), PermissionDenied> {
    let Some(resolved) = resolved else {
        return Err(run_denied(RunVerb::Spawn, operation));
    };
    let executable = resolved.to_string_lossy().into_owned();
    let cwd_text = cwd.map(|path| path.to_string_lossy().into_owned());
    engine.evaluate(&run_event(
        RunVerb::Spawn,
        Some(executable.clone()),
        argc,
        cwd_text.clone(),
        shell,
        inherited_env,
        None,
        None,
        None,
        origin,
        operation,
    ))?;
    if shell {
        engine.evaluate(&run_event(
            RunVerb::Shell,
            Some(executable),
            argc,
            cwd_text,
            true,
            inherited_env,
            None,
            None,
            None,
            origin,
            operation,
        ))?;
    }
    check_fs_canonical(engine, base, FsVerb::Read, resolved, origin, operation)?;
    if let Some(cwd) = cwd {
        let cwd_abs = canonical_absolute_path(base, cwd).ok_or_else(|| PermissionDenied {
            verb: Verb::Fs(FsVerb::Read),
            by: vaeljs_module_policy::permissions::DecisionBy::Rules,
            operation: operation.to_owned(),
        })?;
        check_fs_canonical(engine, base, FsVerb::Read, &cwd_abs, origin, operation)?;
    }
    Ok(())
}

/// Authorizes one guest-requested signal delivery (`run:kill`).
#[allow(dead_code)]
pub(crate) fn check_run_kill(
    engine: &PermissionEngine,
    pid: u32,
    signal: Option<&str>,
    origin: &str,
    operation: &str,
) -> Result<(), PermissionDenied> {
    if pid == 0 {
        return Err(run_denied(RunVerb::Kill, operation));
    }
    engine.evaluate(&run_event(
        RunVerb::Kill,
        None,
        0,
        None,
        false,
        false,
        Some(pid),
        signal.map(ToOwned::to_owned),
        None,
        origin,
        operation,
    ))
}

/// Authorizes one worker creation (`run:worker` on the entry kind).
#[allow(dead_code)]
pub(crate) fn check_run_worker(
    engine: &PermissionEngine,
    entry: EntryKind,
    origin: &str,
    operation: &str,
) -> Result<(), PermissionDenied> {
    engine.evaluate(&run_event(
        RunVerb::Worker,
        None,
        0,
        None,
        false,
        false,
        None,
        None,
        Some(entry),
        origin,
        operation,
    ))
}

/// Whether ambient variable `key` may be inherited by a child process
/// or worker (checked `env:read` with the `Inherit` purpose).
#[allow(dead_code)]
pub(crate) fn env_inherit_allowed(engine: &PermissionEngine, key: &str) -> bool {
    use vaeljs_module_policy::permissions::{EnvPurpose, EnvStore, EnvVerb};
    let event = event(
        "process",
        "inherit",
        PermissionDetail::Env {
            verb: EnvVerb::Read,
            key: key.to_owned(),
            store: EnvStore::Process,
            purpose: EnvPurpose::Inherit,
        },
    );
    engine.evaluate(&event).is_ok()
}

/// Authorizes one FFI effect. For library images the canonical
/// absolute path is required (already resolved by the caller).
#[allow(dead_code)]
pub(crate) fn check_ffi(
    engine: &PermissionEngine,
    verb: FfiVerb,
    image: Image,
    path: Option<String>,
    symbol: Option<String>,
    origin: &str,
    operation: &str,
) -> Result<(), PermissionDenied> {
    let event = event_at(
        origin,
        operation,
        Phase::Use,
        PermissionDetail::Ffi {
            verb,
            image,
            path,
            symbol,
        },
    );
    engine.evaluate(&event)
}

/// Authorizes one native addon load (`native:load` on the canonical
/// absolute `.node` path).
#[allow(dead_code)]
pub(crate) fn check_native_load(
    engine: &PermissionEngine,
    base: &Path,
    canonical_abs: &Path,
    origin: &str,
    operation: &str,
) -> Result<(), PermissionDenied> {
    // Strip any Windows verbatim prefix (see `check_fs_canonical`).
    let stripped = strip_windows_verbatim_prefix(canonical_abs);
    let text = stripped.to_string_lossy().into_owned();
    let canonical = match CanonicalPath::resolve(&text, base) {
        Ok(canonical) => canonical.as_str().to_owned(),
        Err(_) => {
            return Err(PermissionDenied {
                verb: Verb::Native(NativeVerb::Load),
                by: vaeljs_module_policy::permissions::DecisionBy::Rules,
                operation: operation.to_owned(),
            });
        }
    };
    let event = event_at(
        origin,
        operation,
        Phase::Use,
        PermissionDetail::Native {
            verb: NativeVerb::Load,
            path: canonical,
        },
    );
    engine.evaluate(&event)
}

/// [`vaeljs_std::exec::ExecPermissionAuthorizer`] backed by one
/// runtime's permission engine. Installed on `vael:exec` specs
/// whenever the runtime is not on the sealed fast path; denials
/// carry only the canonical verb name.
#[allow(dead_code)]
#[cfg(feature = "vael-exec")]
pub(crate) struct EngineExecAuthorizer {
    engine: Arc<PermissionEngine>,
    cwd: PathBuf,
    origin: &'static str,
}

#[allow(dead_code)]
#[cfg(feature = "vael-exec")]
impl EngineExecAuthorizer {
    fn deny(&self, verb: &str) -> String {
        verb.to_owned()
    }
}

#[cfg(feature = "vael-exec")]
impl vaeljs_std::exec::ExecPermissionAuthorizer for EngineExecAuthorizer {
    fn authorize_spawn(&self, plan: &vaeljs_std::exec::ExecSpawnPlan) -> Result<(), String> {
        check_run_spawn(
            &self.engine,
            &self.cwd,
            plan.resolved.as_deref(),
            plan.argc,
            plan.cwd.as_deref(),
            plan.shell,
            plan.inherited_env,
            self.origin,
            "spawn",
        )
        .map_err(|denied| self.deny(denied.verb.name()))
    }

    fn authorize_kill(&self, pid: u32, signal: &str) -> Result<(), String> {
        check_run_kill(&self.engine, pid, Some(signal), self.origin, "kill")
            .map_err(|denied| denied.verb.name().to_owned())
    }

    fn authorize_lock(&self, path: &Path, needs_write: bool) -> Result<(), String> {
        let verb = if needs_write {
            FsVerb::Write
        } else {
            FsVerb::Read
        };
        let resolved =
            resolve_checked_host_path(&self.cwd, &path.to_string_lossy(), verb, false, "lockFile")
                .map_err(|denied| denied.verb.name().to_owned())?;
        check_fs_canonical(
            &self.engine,
            &self.cwd,
            verb,
            &resolved,
            self.origin,
            "lockFile",
        )
        .map_err(|denied| denied.verb.name().to_owned())
    }

    fn inherit_env_allowed(&self, key: &str) -> bool {
        env_inherit_allowed(&self.engine, key)
    }
}

/// Builds the `vael:exec` authorizer from an `OpState`: `None` on the
/// sealed fast path, otherwise engine-backed (closed fallback when
/// missing).
#[allow(dead_code)]
#[cfg(feature = "vael-exec")]
pub(crate) fn exec_authorizer_from_state(
    state: &OpState,
    origin: &'static str,
) -> Option<Arc<dyn vaeljs_std::exec::ExecPermissionAuthorizer>> {
    match state.try_borrow::<PermissionRuntimeState>() {
        Some(perm) if perm.is_unrestricted_fast_path() => None,
        Some(perm) => Some(Arc::new(EngineExecAuthorizer {
            engine: Arc::clone(&perm.engine),
            cwd: perm.startup_cwd_owned(),
            origin,
        })),
        None => Some(Arc::new(EngineExecAuthorizer {
            engine: fallback_engine(),
            cwd: startup_cwd(),
            origin,
        })),
    }
}

/// [`vaeljs_node_core::child_process::ChildProcessPermissionAuthorizer`]
/// backed by one runtime's permission engine (`node:child_process`).
#[allow(dead_code)]
#[cfg(feature = "node-compat")]
pub(crate) struct EngineChildAuthorizer {
    engine: Arc<PermissionEngine>,
    cwd: PathBuf,
}

#[cfg(feature = "node-compat")]
impl vaeljs_node_core::child_process::ChildProcessPermissionAuthorizer for EngineChildAuthorizer {
    fn authorize_spawn(
        &self,
        plan: &vaeljs_node_core::child_process::ChildSpawnPlan,
    ) -> Result<(), String> {
        check_run_spawn(
            &self.engine,
            &self.cwd,
            plan.resolved.as_deref(),
            plan.argc,
            plan.cwd.as_deref(),
            plan.shell,
            plan.inherited_env,
            "node:child_process",
            "spawn",
        )
        .map_err(|denied| denied.verb.name().to_owned())
    }

    fn authorize_kill(&self, pid: u32, signal: &str) -> Result<(), String> {
        check_run_kill(
            &self.engine,
            pid,
            Some(signal),
            "node:child_process",
            "kill",
        )
        .map_err(|denied| denied.verb.name().to_owned())
    }

    fn inherit_env_allowed(&self, key: &str) -> bool {
        env_inherit_allowed(&self.engine, key)
    }
}

/// Builds the `node:child_process` authorizer from an `OpState`:
/// `None` on the sealed fast path.
#[allow(dead_code)]
#[cfg(feature = "node-compat")]
pub(crate) fn child_authorizer_from_state(
    state: &OpState,
) -> Option<Arc<dyn vaeljs_node_core::child_process::ChildProcessPermissionAuthorizer>> {
    match state.try_borrow::<PermissionRuntimeState>() {
        Some(perm) if perm.is_unrestricted_fast_path() => None,
        Some(perm) => Some(Arc::new(EngineChildAuthorizer {
            engine: Arc::clone(&perm.engine),
            cwd: perm.startup_cwd_owned(),
        })),
        None => Some(Arc::new(EngineChildAuthorizer {
            engine: fallback_engine(),
            cwd: startup_cwd(),
        })),
    }
}

/// [`vaeljs_ffi::FfiPermissionAuthorizer`] backed by one runtime's
/// permission engine (`node:ffi`). Library opens additionally require
/// `fs:read` on the canonical library path.
#[allow(dead_code)]
pub(crate) struct EngineFfiAuthorizer {
    engine: Arc<PermissionEngine>,
    cwd: PathBuf,
}

#[cfg(all(feature = "node-ffi", not(target_arch = "wasm32")))]
impl vaeljs_ffi::FfiPermissionAuthorizer for EngineFfiAuthorizer {
    fn authorize(&self, request: &vaeljs_ffi::FfiPermissionRequest) -> Result<(), String> {
        let verb = match request.verb {
            "open" => FfiVerb::Open,
            "symbol" => FfiVerb::Symbol,
            "call" => FfiVerb::Call,
            "callback" => FfiVerb::Callback,
            _ => FfiVerb::Memory,
        };
        // Path-based libraries arrive with the canonical `PathBuf`
        // captured once at `open`; authorize that exact identity
        // directly and never re-canonicalize/re-resolve it against
        // the filesystem on later `symbol`/`call` checks (a path
        // replaced after `open` must not redirect policy). Bare
        // sonames authorize as the soname itself with no `fs:read`
        // check on a bogus cwd-joined spelling: the loader, not the
        // cwd, resolves them.
        let (image, canonical_path) = match &request.image {
            vaeljs_ffi::FfiImageKind::Path(path) => {
                if verb == FfiVerb::Open {
                    check_fs_canonical(
                        &self.engine,
                        &self.cwd,
                        FsVerb::Read,
                        path,
                        "node:ffi",
                        "open",
                    )
                    .map_err(|denied| denied.verb.name().to_owned())?;
                }
                (
                    Image::Library,
                    Some(
                        strip_windows_verbatim_prefix(path)
                            .to_string_lossy()
                            .into_owned(),
                    ),
                )
            }
            vaeljs_ffi::FfiImageKind::Soname(soname) => (Image::Library, Some(soname.clone())),
            vaeljs_ffi::FfiImageKind::SelfImage => (Image::SelfImage, None),
            vaeljs_ffi::FfiImageKind::Raw => (Image::Raw, None),
        };
        check_ffi(
            &self.engine,
            verb,
            image,
            canonical_path,
            request.symbol.clone(),
            "node:ffi",
            request.verb,
        )
        .map_err(|denied| denied.verb.name().to_owned())
    }
}

/// Builds the `node:ffi` authorizer directly from a permission
/// engine: `None` on the sealed fast path.
#[allow(dead_code)]
#[cfg(all(feature = "node-ffi", not(target_arch = "wasm32")))]
pub(crate) fn ffi_authorizer_from_engine(
    engine: &Arc<PermissionEngine>,
) -> Option<Arc<dyn vaeljs_ffi::FfiPermissionAuthorizer>> {
    if engine.is_unrestricted_fast_path() {
        return None;
    }
    Some(Arc::new(EngineFfiAuthorizer {
        engine: Arc::clone(engine),
        cwd: startup_cwd(),
    }))
}

/// [`vaeljs_napi::NativePermissionAuthorizer`] backed by one
/// runtime's permission engine. A load requires `native:load` and
/// `fs:read` on the canonical `.node` path.
#[allow(dead_code)]
#[cfg(feature = "native-addons")]
pub(crate) struct EngineNativeAuthorizer {
    engine: Arc<PermissionEngine>,
    cwd: PathBuf,
}

#[cfg(feature = "native-addons")]
impl vaeljs_napi::NativePermissionAuthorizer for EngineNativeAuthorizer {
    fn authorize_native_load(&self, path: &Path) -> Result<(), String> {
        let resolved =
            canonical_absolute_path(&self.cwd, path).ok_or_else(|| "native:load".to_owned())?;
        check_fs_canonical(
            &self.engine,
            &self.cwd,
            FsVerb::Read,
            &resolved,
            "node:process",
            "dlopen",
        )
        .map_err(|denied| denied.verb.name().to_owned())?;
        check_native_load(&self.engine, &self.cwd, &resolved, "node:process", "dlopen")
            .map_err(|denied| denied.verb.name().to_owned())
    }
}

/// Builds the native-addon authorizer directly from a permission
/// engine: `None` on the sealed fast path.
#[allow(dead_code)]
#[cfg(feature = "native-addons")]
pub(crate) fn native_authorizer_from_engine(
    engine: &Arc<PermissionEngine>,
) -> Option<Arc<dyn vaeljs_napi::NativePermissionAuthorizer>> {
    if engine.is_unrestricted_fast_path() {
        return None;
    }
    Some(Arc::new(EngineNativeAuthorizer {
        engine: Arc::clone(engine),
        cwd: startup_cwd(),
    }))
}

/// Checks one `sys:host` effect (`op:<specifier>#<export>`).
pub(crate) fn check_sys_host(
    engine: &PermissionEngine,
    specifier: &str,
    export: &str,
    origin: &str,
    operation: &str,
) -> Result<(), PermissionDenied> {
    let event = event(
        origin,
        operation,
        PermissionDetail::Sys {
            verb: SysVerb::Host,
            resource: "host".to_owned(),
            action: export.to_owned(),
            module: Some(specifier.to_owned()),
            export_name: Some(export.to_owned()),
        },
    );
    engine.evaluate(&event)
}

/// Gate for `sys` effects from an `OpState`: `Ok` on the sealed fast
/// path, otherwise the engine decision; missing state fails closed.
pub(crate) fn check_sys_for_state(
    state: &OpState,
    verb: SysVerb,
    resource: &str,
    action: &str,
    origin: &str,
    operation: &str,
) -> Result<(), PermissionDenied> {
    match state.try_borrow::<PermissionRuntimeState>() {
        Some(perm) if perm.is_unrestricted_fast_path() => Ok(()),
        Some(perm) => check_sys(&perm.engine, verb, resource, action, origin, operation),
        None => Err(PermissionDenied {
            verb: Verb::Sys(verb),
            by: vaeljs_module_policy::permissions::DecisionBy::Rules,
            operation: operation.to_owned(),
        }),
    }
}

/// `sys:vm` gate from an `OpState` on resource `eval`: `Err(())` when
/// denied (missing state fails closed).
#[allow(dead_code)]
pub(crate) fn check_sys_vm_for_scope(state: &OpState, operation: &str) -> Result<(), ()> {
    match state.try_borrow::<PermissionRuntimeState>() {
        Some(perm) if perm.is_unrestricted_fast_path() => Ok(()),
        Some(perm) => check_sys(
            &perm.engine,
            SysVerb::Vm,
            "eval",
            operation,
            "node:vm",
            operation,
        )
        .map_err(|_| ()),
        None => Err(()),
    }
}

/// `sys:host` gate from an `OpState` (see [`check_sys_for_state`]).
pub(crate) fn check_sys_host_for_state(
    state: &OpState,
    specifier: &str,
    export: &str,
    origin: &str,
    operation: &str,
) -> Result<(), PermissionDenied> {
    match state.try_borrow::<PermissionRuntimeState>() {
        Some(perm) if perm.is_unrestricted_fast_path() => Ok(()),
        Some(perm) => check_sys_host(&perm.engine, specifier, export, origin, operation),
        None => Err(PermissionDenied {
            verb: Verb::Sys(SysVerb::Host),
            by: vaeljs_module_policy::permissions::DecisionBy::Rules,
            operation: operation.to_owned(),
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn startup_cwd_strips_windows_verbatim_prefix() {
        // Windows `canonicalize` yields `\\?\C:\...` (and
        // `\\?\UNC\server\share` for network roots); the anchored
        // startup cwd must be the plain spelling so
        // `CanonicalPath::resolve` matches ordinary absolute paths.
        assert_eq!(
            strip_windows_verbatim_prefix(Path::new(r"\\?\C:\Users\dev\work")),
            PathBuf::from(r"C:\Users\dev\work")
        );
        assert_eq!(
            strip_windows_verbatim_prefix(Path::new(r"\\?\UNC\server\share\dir")),
            PathBuf::from(r"\\server\share\dir")
        );
        assert!(
            !startup_cwd().to_string_lossy().contains(r"\\?\\"),
            "startup cwd must never carry a verbatim prefix"
        );
    }

    #[test]
    fn resolve_checked_host_path_rejects_parent_and_windows_relative_roots() {
        let base = startup_cwd();
        assert!(
            resolve_checked_host_path_inner(&base, "../secret", FsVerb::Read, false, "read", true)
                .is_err()
        );
        #[cfg(windows)]
        {
            for bad in [
                "C:foo",
                "C:",
                r"\foo",
                "/foo",
                r"\\server\share\file",
                "//server/share/file",
            ] {
                assert!(
                    resolve_checked_host_path_inner(&base, bad, FsVerb::Read, false, "read", true)
                        .is_err(),
                    "expected Windows relative/UNC rejection for {bad}"
                );
            }
        }
    }
}

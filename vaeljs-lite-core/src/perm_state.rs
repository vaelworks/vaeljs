//! Runtime permission state shared by the QuickJS `vael:*` and `node:*`
//! host adapters.
//!
//! The tree-shared `Arc<PermissionEngine>` lives on [`crate::vael::VaelState`]
//! (the identical `Arc` is handed to every `node:worker_threads` child, so
//! a parent `revokeSync` narrows children immediately) together with the
//! startup working directory anchored at runtime creation. On the sealed
//! `allow_all` fast path every helper here short-circuits with no event
//! construction.
#![allow(dead_code)]

use std::net::IpAddr;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

use rquickjs::Ctx;
use vaeljs_module_policy::permissions::{
    CanonicalPath, CanonicalVfsPath, EntryKind, EnvPurpose, EnvStore, EnvVerb, FfiVerb, FileRole,
    FsVerb, Image, Mode, Namespace, NetVerb, PermissionDenied, PermissionDetail, PermissionDomain,
    PermissionEngine, PermissionError, PermissionEvent, PermissionState, Phase, RunVerb, SysVerb,
    Transport, Verb,
};

/// A cloned snapshot of the permission-relevant runtime state.
#[derive(Clone)]
pub(crate) struct PermSnapshot {
    pub(crate) engine: Arc<PermissionEngine>,
    pub(crate) cwd: std::path::PathBuf,
    pub(crate) fast_path: bool,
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

pub(crate) fn startup_cwd_canonical() -> PathBuf {
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("/"));
    // Windows `canonicalize` yields `\\?\`-verbatim paths (and
    // `\\?\UNC\server\share` for network roots); strip the prefix so
    // `CanonicalPath::resolve` sees ordinary absolute paths.
    strip_windows_verbatim_prefix(&std::fs::canonicalize(&cwd).unwrap_or(cwd))
}

/// Returns the installed permission snapshot, falling back to a closed
/// `deny_all` engine when no `VaelState` is present. Missing permission
/// state fails closed: a runtime assembled outside
/// `Runtime::with_options` must never silently become unrestricted.
pub(crate) fn snapshot(ctx: &Ctx<'_>) -> PermSnapshot {
    match ctx.userdata::<crate::vael::VaelState>() {
        // Fast path branches BEFORE any cwd clone: the snapshot
        // carries an empty (zero-allocation) cwd and every helper
        // short-circuits on `fast_path` without touching it.
        Some(state) if state.permission_fast_path => PermSnapshot {
            engine: Arc::clone(&state.permissions),
            cwd: PathBuf::new(),
            fast_path: true,
        },
        Some(state) => PermSnapshot {
            engine: Arc::clone(&state.permissions),
            cwd: state.permission_cwd.clone(),
            fast_path: false,
        },
        None => PermSnapshot {
            engine: fallback_engine(),
            cwd: startup_cwd_canonical(),
            fast_path: false,
        },
    }
}

/// Whether the sealed unrestricted fast path applies, without cloning
/// the engine `Arc` (or any cwd) that a full [`snapshot`] would carry.
/// Mirrors [`snapshot`]'s `VaelState` branch exactly; a missing state
/// reports `false` (fail closed).
pub(crate) fn is_fast_path(ctx: &Ctx<'_>) -> bool {
    ctx.userdata::<crate::vael::VaelState>()
        .is_some_and(|state| state.permission_fast_path)
}

/// Returns the snapshot from a `NodeCompatState`-only context, if any.
pub(crate) fn snapshot_from_node_state(ctx: &Ctx<'_>) -> Option<PermSnapshot> {
    if let Some(state) = ctx.userdata::<crate::vael::VaelState>() {
        return Some(if state.permission_fast_path {
            PermSnapshot {
                engine: Arc::clone(&state.permissions),
                cwd: PathBuf::new(),
                fast_path: true,
            }
        } else {
            PermSnapshot {
                engine: Arc::clone(&state.permissions),
                cwd: state.permission_cwd.clone(),
                fast_path: false,
            }
        });
    }
    #[cfg(feature = "node-compat")]
    {
        ctx.userdata::<crate::node_compat::NodeCompatState>()
            .map(|state| PermSnapshot {
                engine: Arc::clone(&state.permissions),
                cwd: if state.permission_fast_path {
                    PathBuf::new()
                } else {
                    state.permission_cwd.clone()
                },
                fast_path: state.permission_fast_path,
            })
    }
    #[cfg(not(feature = "node-compat"))]
    {
        None
    }
}

/// Builds a snapshot directly from a live engine + cwd anchor
/// (worker-thread re-authorization, where no JS context exists).
pub(crate) fn snapshot_from_engine(engine: &Arc<PermissionEngine>, cwd: PathBuf) -> PermSnapshot {
    let fast_path = engine.is_unrestricted_fast_path();
    PermSnapshot {
        engine: Arc::clone(engine),
        cwd: if fast_path { PathBuf::new() } else { cwd },
        fast_path,
    }
}

fn fallback_engine() -> Arc<PermissionEngine> {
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

/// Checks one environment effect against a snapshot.
pub(crate) fn check_env_snapshot(
    snap: &PermSnapshot,
    verb: EnvVerb,
    key: &str,
    origin: &str,
    operation: &str,
) -> Result<(), PermissionDenied> {
    if snap.fast_path {
        return Ok(());
    }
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
    snap.engine.evaluate(&event)
}

fn denied(verb: FsVerb, operation: &str) -> PermissionDenied {
    PermissionDenied {
        verb: vaeljs_module_policy::permissions::Verb::Fs(verb),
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
    // handle-verified primitives use `check_fs_host_snapshot_handle_checked`
    // (`allow_windows == true`).
    if cfg!(windows) && !allow_windows {
        return Err(denied(verb, operation));
    }
    if raw_path.contains('\0') {
        return Err(denied(verb, operation));
    }
    if cfg!(windows) {
        let bytes = raw_path.as_bytes();
        let is_drive_prefix =
            bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':';
        if is_drive_prefix && (bytes.len() < 3 || !matches!(bytes[2], b'\\' | b'/')) {
            return Err(denied(verb, operation));
        }
        if raw_path.starts_with(['\\', '/']) {
            return Err(denied(verb, operation));
        }
    }
    let raw = Path::new(raw_path);
    if raw
        .components()
        .any(|component| matches!(component, Component::ParentDir))
    {
        return Err(denied(verb, operation));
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
                return Err(denied(verb, operation));
            }
            Ok(_) => {}
            Err(_) => break,
        }
    }
    Ok(normalized)
}

fn check_fs_host_snapshot_checked_inner(
    snap: &PermSnapshot,
    verb: FsVerb,
    path: &str,
    follow_leaf_allowed: bool,
    origin: &str,
    operation: &str,
    allow_windows: bool,
) -> Result<PathBuf, PermissionDenied> {
    if snap.fast_path {
        return Ok(PathBuf::from(path));
    }
    let resolved = resolve_checked_host_path_inner(
        &snap.cwd,
        path,
        verb,
        follow_leaf_allowed,
        operation,
        allow_windows,
    )?;
    let canonical = match CanonicalPath::resolve(&resolved.to_string_lossy(), &snap.cwd) {
        Ok(canonical) => canonical.as_str().to_owned(),
        Err(_) => return Err(denied(verb, operation)),
    };
    check_fs_resolved(snap, verb, Namespace::Host, &canonical, origin, operation)?;
    Ok(resolved)
}

/// Resolves, anchors, symlink-checks, and policy-checks one host path,
/// returning the anchored absolute path for the subsequent OS I/O.
/// Fails closed on Windows for path-based provider backends.
pub(crate) fn check_fs_host_snapshot_checked(
    snap: &PermSnapshot,
    verb: FsVerb,
    path: &str,
    follow_leaf_allowed: bool,
    origin: &str,
    operation: &str,
) -> Result<PathBuf, PermissionDenied> {
    check_fs_host_snapshot_checked_inner(
        snap,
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
pub(crate) fn check_fs_host_snapshot_handle_checked(
    snap: &PermSnapshot,
    verb: FsVerb,
    path: &str,
    follow_leaf_allowed: bool,
    origin: &str,
    operation: &str,
) -> Result<PathBuf, PermissionDenied> {
    check_fs_host_snapshot_checked_inner(
        snap,
        verb,
        path,
        follow_leaf_allowed,
        origin,
        operation,
        true,
    )
}

/// Checks one host-filesystem effect after resolving `path` against the
/// snapshot's anchored startup cwd using the handle-verified path
/// resolver (`vael:fs` / `node:fs` checked primitives).
pub(crate) fn check_fs_host_snapshot_handle(
    snap: &PermSnapshot,
    verb: FsVerb,
    path: &str,
    origin: &str,
    operation: &str,
) -> Result<(), PermissionDenied> {
    if snap.fast_path {
        return Ok(());
    }
    check_fs_host_snapshot_handle_checked(snap, verb, path, false, origin, operation).map(|_| ())
}

/// Checks one host-filesystem effect after resolving `path` against the
/// snapshot's anchored startup cwd. Checked resolution rejects `..`, NUL
/// bytes, and symlink leaves.
pub(crate) fn check_fs_host_snapshot(
    snap: &PermSnapshot,
    verb: FsVerb,
    path: &str,
    origin: &str,
    operation: &str,
) -> Result<(), PermissionDenied> {
    if snap.fast_path {
        return Ok(());
    }
    check_fs_host_snapshot_checked(snap, verb, path, false, origin, operation).map(|_| ())
}

/// Checks one system-resource effect against a snapshot (for example
/// `chdir` as `SysVerb::Control` on resource `cwd`, action `chdir`).
pub(crate) fn check_sys_snapshot(
    snap: &PermSnapshot,
    verb: SysVerb,
    resource: &str,
    action: &str,
    origin: &str,
    operation: &str,
) -> Result<(), PermissionDenied> {
    if snap.fast_path {
        return Ok(());
    }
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
    snap.engine.evaluate(&event)
}

/// Queries the aggregate `env:list` state (no selector) used to decide
/// whether enumeration must fail closed with a denial.
pub(crate) fn env_list_state_snapshot(
    snap: &PermSnapshot,
) -> Result<PermissionState, PermissionError> {
    snap.engine.query(
        PermissionDomain::Env,
        Some(Verb::Env(EnvVerb::List)),
        None,
        &snap.cwd,
    )
}

/// Whether enumeration must fail closed for lack of any `env:list`
/// permission: the aggregate state is denied, or the candidate key
/// universe is non-empty yet no candidate passes `List` (for example
/// an explicit deny-list over every key alongside a read grant). An
/// empty candidate universe defers to the aggregate state alone, so a
/// genuinely empty environment with a list grant still enumerates to
/// an empty result instead of throwing.
pub(crate) fn env_list_gate_denied_snapshot(
    snap: &PermSnapshot,
    candidates: &[String],
    origin: &str,
    operation: &str,
) -> bool {
    match env_list_state_snapshot(snap) {
        Ok(PermissionState::Denied) | Err(_) => true,
        Ok(_) => {
            !candidates.is_empty()
                && !candidates.iter().any(|key| {
                    check_env_snapshot(snap, EnvVerb::List, key, origin, operation).is_ok()
                })
        }
    }
}

/// Checks one virtual-filesystem effect.
pub(crate) fn check_fs_virtual_snapshot(
    snap: &PermSnapshot,
    verb: FsVerb,
    path: &str,
    origin: &str,
    operation: &str,
) -> Result<(), PermissionDenied> {
    if snap.fast_path {
        return Ok(());
    }
    let rooted = if path.starts_with('/') {
        path.to_owned()
    } else {
        format!("/{path}")
    };
    let canonical = match CanonicalVfsPath::parse_absolute(&rooted) {
        Ok(canonical) => canonical.as_str().to_owned(),
        Err(_) => return Err(denied(verb, operation)),
    };
    check_fs_resolved(
        snap,
        verb,
        Namespace::Virtual,
        &canonical,
        origin,
        operation,
    )
}

/// Checks one npm-virtual-filesystem effect.
pub(crate) fn check_fs_npm_snapshot(
    snap: &PermSnapshot,
    verb: FsVerb,
    path: &str,
    origin: &str,
    operation: &str,
) -> Result<(), PermissionDenied> {
    if snap.fast_path {
        return Ok(());
    }
    let trimmed = path.trim_start_matches('/');
    let canonical = trimmed
        .strip_prefix("__vael_npm__/")
        .unwrap_or(trimmed)
        .to_owned();
    check_fs_resolved(snap, verb, Namespace::Npm, &canonical, origin, operation)
}

fn check_fs_resolved(
    snap: &PermSnapshot,
    verb: FsVerb,
    namespace: Namespace,
    canonical_path: &str,
    origin: &str,
    operation: &str,
) -> Result<(), PermissionDenied> {
    check_fs_engine(
        &snap.engine,
        verb,
        namespace,
        canonical_path,
        origin,
        operation,
    )
}

fn check_fs_engine(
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
// Mirror of the V8 helpers in `vaeljs-core/src/perm_state.rs`: every
// network effect is checked in Rust before DNS, `connect()`, `bind()`,
// or admission of an accepted peer to JS. Snapshot helpers short-
// circuit on the sealed `allow_all` fast path with no event
// construction; the SSRF guard in `vaeljs-std::fetch` stays in force
// regardless. Phase contract: `Request` may name a hostname with no
// resolved IP; `Resolved`/`Use` must carry the concrete pinned IP and
// a nonzero port. Special-use resolved addresses additionally require
// a bare-IP grant so a name grant alone cannot reach them (spec 5.2.3).
// ---------------------------------------------------------------------------

fn net_event_at(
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

/// Returns the snapshot only when the checked path applies (`None` on
/// the sealed fast path, where callers skip every net check).
pub(crate) fn net_snapshot_checked(ctx: &Ctx<'_>) -> Option<PermSnapshot> {
    let snap = snapshot(ctx);
    if snap.fast_path { None } else { Some(snap) }
}

/// Like [`net_snapshot_checked`] but from a `NodeCompatState`-only
/// context (the plain `snapshot` requires `VaelState`).
pub(crate) fn net_snapshot_checked_from(ctx: &Ctx<'_>) -> Option<PermSnapshot> {
    snapshot_from_node_state(ctx).filter(|snap| !snap.fast_path)
}

/// Whether `ip` is a special-use address (loopback, private, link-local,
/// unspecified, multicast, documentation, benchmarking, CGNAT, or
/// otherwise non-public) that a DNS name grant alone must not reach.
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
    net_event_at(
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

/// Checks a DNS question (`net:dns` on the normalized name).
pub(crate) fn check_net_dns_snapshot(
    snap: &PermSnapshot,
    name: &str,
    rrtype: Option<&str>,
    origin: &str,
    operation: &str,
) -> Result<(), PermissionDenied> {
    if snap.fast_path {
        return Ok(());
    }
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
    snap.engine.evaluate(&event)
}

/// Checks one resolved DNS answer IP (`net:dns` with a concrete
/// IP): explicit IP/CIDR denies apply to returned A/AAAA records
/// even when the name itself is granted (M5).
pub(crate) fn check_net_dns_resolved_snapshot(
    snap: &PermSnapshot,
    name: &str,
    ip: IpAddr,
    rrtype: Option<&str>,
    origin: &str,
    operation: &str,
) -> Result<(), PermissionDenied> {
    if snap.fast_path {
        return Ok(());
    }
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
    snap.engine.evaluate(&event)
}

/// Checks one logical connect endpoint (`net:connect`) at request phase.
#[allow(clippy::too_many_arguments)]
pub(crate) fn check_net_connect_snapshot(
    snap: &PermSnapshot,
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
    if snap.fast_path {
        return Ok(());
    }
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
    snap.engine.evaluate(&event)
}

/// Checks a resolved concrete IP before `connect()` (DNS-rebinding
/// guard): logical-hostname check plus, for special-use addresses, a
/// bare-IP check.
#[allow(clippy::too_many_arguments)]
pub(crate) fn check_net_connect_resolved_snapshot(
    snap: &PermSnapshot,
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
    check_net_connect_snapshot(
        snap,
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
        check_net_connect_snapshot(
            snap,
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

/// Checks a bind/listen endpoint (`net:listen`) before binding.
pub(crate) fn check_net_listen_snapshot(
    snap: &PermSnapshot,
    transport: Transport,
    host: Option<&str>,
    port: Option<u16>,
    ip: Option<IpAddr>,
    origin: &str,
    operation: &str,
) -> Result<(), PermissionDenied> {
    if snap.fast_path {
        return Ok(());
    }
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
    snap.engine.evaluate(&event)
}

/// After binding an ephemeral (port `0`) listener, refuses to publish
/// or accept on the assigned port when an exact deny covers it.
pub(crate) fn check_net_listen_assigned_denied_snapshot(
    snap: &PermSnapshot,
    host: &str,
    port: u16,
    operation: &str,
) -> Result<(), PermissionDenied> {
    check_net_listen_assigned_denied_for_host_snapshot(
        snap,
        host,
        port,
        operation,
        Transport::Tcp,
        None,
        "node:net",
    )
}

/// [`check_net_listen_assigned_denied_snapshot`] additionally
/// checking the original requested bind hostname when distinct,
/// failing closed on any `query` error, and evaluating a concrete
/// `net:listen` event when the query state is `Conditional` (hooks).
#[allow(clippy::too_many_arguments)]
pub(crate) fn check_net_listen_assigned_denied_for_host_snapshot(
    snap: &PermSnapshot,
    host: &str,
    port: u16,
    operation: &str,
    transport: Transport,
    requested_host: Option<&str>,
    origin: &str,
) -> Result<(), PermissionDenied> {
    if snap.fast_path {
        return Ok(());
    }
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
        match snap.engine.query(
            PermissionDomain::Net,
            Some(Verb::Net(NetVerb::Listen)),
            Some(&selector),
            &snap.cwd,
        ) {
            Ok(PermissionState::Denied) => return Err(denied()),
            Ok(PermissionState::Granted) => {}
            Ok(PermissionState::Conditional) => {
                let ip = candidate.parse::<IpAddr>().ok();
                check_net_listen_snapshot(
                    snap,
                    transport,
                    Some(candidate),
                    Some(port),
                    ip,
                    origin,
                    operation,
                )?;
            }
            Err(_) => return Err(denied()),
        }
    }
    Ok(())
}

/// Checks admission of one accepted peer (`net:accept`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn check_net_accept_snapshot(
    snap: &PermSnapshot,
    transport: Transport,
    local_host: Option<&str>,
    local_port: u16,
    peer_ip: IpAddr,
    peer_port: u16,
    origin: &str,
    operation: &str,
) -> Result<(), PermissionDenied> {
    if snap.fast_path {
        return Ok(());
    }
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
    snap.engine.evaluate(&event)
}

/// Checks one datagram endpoint (`net:send` / `net:receive`).
pub(crate) fn check_net_datagram_snapshot(
    snap: &PermSnapshot,
    verb: NetVerb,
    host: Option<&str>,
    port: Option<u16>,
    ip: Option<IpAddr>,
    origin: &str,
    operation: &str,
) -> Result<(), PermissionDenied> {
    if snap.fast_path {
        return Ok(());
    }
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
    snap.engine.evaluate(&event)
}

/// Canonicalizes a guest IPC path to the absolute form the policy
/// matcher expects: relative paths anchor at the startup cwd,
/// `..` components and symlink/reparse ancestors are rejected
/// outright, and Windows named pipes are normalized
/// case-insensitively to `\\.\pipe\...`.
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
/// binding a Unix-domain socket / named pipe.
pub(crate) fn check_net_ipc_snapshot(
    snap: &PermSnapshot,
    ipc_path: &str,
    origin: &str,
    operation: &str,
) -> Result<(), PermissionDenied> {
    if snap.fast_path {
        return Ok(());
    }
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
    snap.engine.evaluate(&event)
}

/// [`vaeljs_std::fetch::FetchNetAuthorizer`] backed by one runtime's
/// permission snapshot. Installed on fetch/download options whenever
/// the runtime is not on the sealed fast path. Denials return the
/// canonical `domain:verb` name only — never target values.
#[cfg(any(feature = "vael-fetch", feature = "vael-s3", feature = "vael-otel"))]
pub(crate) struct EngineFetchAuthorizer {
    snap: PermSnapshot,
    origin: &'static str,
    operation: &'static str,
}

#[cfg(any(feature = "vael-fetch", feature = "vael-s3", feature = "vael-otel"))]
impl vaeljs_std::fetch::FetchNetAuthorizer for EngineFetchAuthorizer {
    fn authorize_dns(&self, host: &str, rrtype: Option<&str>) -> Result<(), String> {
        check_net_dns_snapshot(&self.snap, host, rrtype, self.origin, self.operation)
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
            Some(ip) => check_net_connect_resolved_snapshot(
                &self.snap,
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
            None => check_net_connect_snapshot(
                &self.snap,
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

/// Builds the fetch authorizer for one `{vael,web}:fetch` origin:
/// `None` on the sealed fast path.
#[cfg(any(feature = "vael-fetch", feature = "vael-s3", feature = "vael-otel"))]
pub(crate) fn fetch_authorizer_from_snapshot(
    snap: &PermSnapshot,
    origin: &'static str,
) -> Option<Arc<dyn vaeljs_std::fetch::FetchNetAuthorizer>> {
    net_authorizer_from_snapshot(snap, origin, "fetch")
}

/// Builds a fetch authorizer for any HTTP-speaking net service
/// (`vael:s3`, `vael:otel`, …) from a snapshot: `None` on the
/// sealed fast path.
#[cfg(any(feature = "vael-fetch", feature = "vael-s3", feature = "vael-otel"))]
pub(crate) fn net_authorizer_from_snapshot(
    snap: &PermSnapshot,
    origin: &'static str,
    operation: &'static str,
) -> Option<Arc<dyn vaeljs_std::fetch::FetchNetAuthorizer>> {
    if snap.fast_path {
        return None;
    }
    Some(Arc::new(EngineFetchAuthorizer {
        snap: snap.clone(),
        origin,
        operation,
    }))
}

/// [`vaeljs_std::ssh::SshPermissionAuthorizer`] backed by one
/// runtime's permission snapshot. Agent authorization covers
/// `sys:control@resource:agent`, `env:read@key:SSH_AUTH_SOCK` when
/// the path came from the environment, and `net:ipc` on the
/// canonical socket/pipe path. The `SSH_AUTH_SOCK` value is read
/// from the runtime's isolated env store at construction and only
/// ever handed out by [`Self::agent_env_value`], which the SSH
/// core calls strictly after the sys/env access check succeeds —
/// never from the live host process environment.
#[cfg(feature = "vael-ssh")]
pub(crate) struct EngineSshAuthorizer {
    snap: PermSnapshot,
    /// `SSH_AUTH_SOCK` captured from the runtime env store when
    /// this authorizer was built (checked mode only).
    agent_sock: Option<String>,
}

#[cfg(feature = "vael-ssh")]
impl EngineSshAuthorizer {
    /// `sys:control@resource:agent` plus, when `from_env`,
    /// `env:read@key:SSH_AUTH_SOCK`.
    fn check_agent_access(&self, from_env: bool) -> Result<(), String> {
        check_sys_snapshot(
            &self.snap,
            SysVerb::Control,
            "agent",
            "agent",
            "vael:ssh",
            "agent",
        )
        .map_err(|denied| denied.verb.name().to_owned())?;
        if from_env {
            check_env_snapshot(
                &self.snap,
                EnvVerb::Read,
                "SSH_AUTH_SOCK",
                "vael:ssh",
                "agent",
            )
            .map_err(|denied| denied.verb.name().to_owned())?;
        }
        Ok(())
    }

    /// `net:ipc` on the canonical form of `socket_path`.
    fn check_agent_path(&self, socket_path: &str) -> Result<(), String> {
        let canonical = canonical_ipc_path(&self.snap.cwd, socket_path)
            .map_err(|denied| denied.verb.name().to_owned())?;
        check_net_ipc_snapshot(&self.snap, &canonical, "vael:ssh", "agent")
            .map_err(|denied| denied.verb.name().to_owned())
    }
}

#[cfg(feature = "vael-ssh")]
impl vaeljs_std::ssh::SshPermissionAuthorizer for EngineSshAuthorizer {
    fn authorize_dns(&self, host: &str) -> Result<(), String> {
        check_net_dns_snapshot(&self.snap, host, None, "vael:ssh", "connect")
            .map_err(|denied| denied.verb.name().to_owned())
    }

    fn authorize_connect(
        &self,
        host: Option<&str>,
        port: u16,
        ip: Option<IpAddr>,
    ) -> Result<(), String> {
        let result = match ip {
            Some(ip) => check_net_connect_resolved_snapshot(
                &self.snap,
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
            None => check_net_connect_snapshot(
                &self.snap,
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
        // Only reached after `authorize_agent_access` succeeds in
        // the checked flow; values come from the runtime env store.
        if key == "SSH_AUTH_SOCK" {
            self.agent_sock.clone()
        } else {
            None
        }
    }
}

/// Builds the SSH authorizer from a JS context: `None` on the
/// sealed fast path. In checked mode the runtime env store's
/// `SSH_AUTH_SOCK` value is captured here (the store is seeded at
/// runtime creation and guest-mutable only through checked env
/// ops); it is handed out solely through `agent_env_value` after
/// authorization succeeds.
#[cfg(feature = "vael-ssh")]
pub(crate) fn ssh_authorizer_from_ctx(
    ctx: &Ctx<'_>,
) -> Option<Arc<dyn vaeljs_std::ssh::SshPermissionAuthorizer>> {
    let snap = snapshot(ctx);
    if snap.fast_path {
        return None;
    }
    // `env_store` exists only under the env-consuming feature set;
    // without it there is no runtime store to read, so the agent
    // socket stays unset (fail closed).
    #[cfg(any(
        feature = "vael-env",
        feature = "node-compat",
        feature = "vael-ansi",
        feature = "vael-fmt",
        feature = "vael-log",
        feature = "vael-metrics",
        feature = "vael-trace"
    ))]
    let agent_sock = ctx.userdata::<crate::vael::VaelState>().and_then(|state| {
        state
            .env_store
            .borrow()
            .get_vael("SSH_AUTH_SOCK")
            .filter(|value| !value.is_empty())
    });
    #[cfg(not(any(
        feature = "vael-env",
        feature = "node-compat",
        feature = "vael-ansi",
        feature = "vael-fmt",
        feature = "vael-log",
        feature = "vael-metrics",
        feature = "vael-trace"
    )))]
    let agent_sock: Option<String> = None;
    Some(Arc::new(EngineSshAuthorizer { snap, agent_sock }))
}

/// [`vaeljs_remote::RemoteNetAuthorizer`] backed by one runtime's
/// permission engine. Installed on the guest runtime's remote
/// module client in checked mode only; host CLI package-management
/// clients (`vjs-lite add`/`install`) never install one.
#[cfg(feature = "remote")]
pub(crate) struct EngineRemoteAuthorizer {
    snap: PermSnapshot,
}

#[cfg(feature = "remote")]
impl vaeljs_remote::RemoteNetAuthorizer for EngineRemoteAuthorizer {
    fn authorize_dns(&self, host: &str) -> Result<(), String> {
        check_net_dns_snapshot(&self.snap, host, None, "loader", "remoteImport")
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
            Some(ip) => check_net_connect_resolved_snapshot(
                &self.snap,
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
            None => check_net_connect_snapshot(
                &self.snap,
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
/// engine: `None` on the sealed fast path.
#[cfg(feature = "remote")]
pub(crate) fn remote_authorizer_from_engine(
    engine: &Arc<PermissionEngine>,
) -> Option<Arc<dyn vaeljs_remote::RemoteNetAuthorizer>> {
    if engine.is_unrestricted_fast_path() {
        return None;
    }
    Some(Arc::new(EngineRemoteAuthorizer {
        snap: PermSnapshot {
            engine: Arc::clone(engine),
            // DNS/connect checks never resolve selectors against cwd.
            cwd: PathBuf::new(),
            fast_path: false,
        },
    }))
}

/// Resolves and policy-checks a `vael:fetch` download destination
/// (`fs:write` on the checked path, or the raw path on the fast
/// path). The returned anchored path is what the download staging
/// code must use — never the raw guest string.
#[cfg(feature = "vael-fetch")]
pub(crate) fn check_download_dest_snapshot(
    snap: &PermSnapshot,
    raw: &str,
    origin: &str,
    operation: &str,
    overwrite: bool,
) -> Result<PathBuf, PermissionDenied> {
    let resolved =
        check_fs_host_snapshot_checked(snap, FsVerb::Write, raw, false, origin, operation)?;
    if !snap.fast_path && (overwrite || resolved.exists()) {
        check_fs_host_snapshot_checked(snap, FsVerb::Remove, raw, false, origin, operation)?;
    }
    Ok(resolved)
}

/// Builds the download pre-commit re-check from a snapshot (see the
/// V8 counterpart): re-runs `fs:write` (+ `fs:remove` when
/// overwriting/existing) against the live engine before commit.
#[cfg(feature = "vael-fetch")]
pub(crate) fn download_precommit_from_snapshot(
    snap: &PermSnapshot,
    raw: String,
    origin: &'static str,
    operation: &'static str,
    overwrite: bool,
) -> Option<vaeljs_std::fetch::FetchPreCommitCheck> {
    if snap.fast_path {
        return None;
    }
    let snap = snap.clone();
    Some(Arc::new(move || {
        let resolved =
            check_fs_host_snapshot_checked(&snap, FsVerb::Write, &raw, false, origin, operation)
                .map_err(|denied| denied.verb.name().to_owned())?;
        if overwrite || resolved.exists() {
            check_fs_host_snapshot_checked(&snap, FsVerb::Remove, &raw, false, origin, operation)
                .map_err(|denied| denied.verb.name().to_owned())?;
        }
        Ok(())
    }))
}

// ---------------------------------------------------------------------------
// Run / FFI permission checks (Phase 5A)
//
// Mirror of the V8 helpers in `vaeljs-core/src/perm_state.rs`: every
// spawn, signal, worker creation and FFI effect is authorized in
// Rust before the OS operation starts. Snapshot helpers
// short-circuit on the sealed `allow_all` fast path.
// ---------------------------------------------------------------------------

fn run_denied_snap(verb: RunVerb, operation: &str) -> PermissionDenied {
    PermissionDenied {
        verb: Verb::Run(verb),
        by: vaeljs_module_policy::permissions::DecisionBy::Rules,
        operation: operation.to_owned(),
    }
}

/// Canonical absolute spelling of `path` against `base`; `None` for
/// empty, NUL-containing, or `..`-traversing spellings.
pub(crate) fn canonical_absolute_path(base: &Path, path: &Path) -> Option<PathBuf> {
    if path.as_os_str().is_empty() {
        return None;
    }
    if path.to_string_lossy().contains('\0') {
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

/// Checks one already-canonicalized host path without the
/// checked-open symlink walk.
pub(crate) fn check_fs_canonical_snapshot(
    snap: &PermSnapshot,
    verb: FsVerb,
    canonical_abs: &Path,
    origin: &str,
    operation: &str,
) -> Result<(), PermissionDenied> {
    if snap.fast_path {
        return Ok(());
    }
    // Windows `canonicalize` yields `\\?\`-verbatim paths, which
    // `CanonicalPath::resolve` rejects as device/UNC namespaces.
    // This path is already canonicalized by the caller (loader /
    // exec resolution), so strip the prefix and policy-check the
    // normalized absolute path directly via `check_fs_resolved`
    // (the engine event), never via the Unix-only checked host-path
    // resolver that fails closed on Windows for provider opens.
    let stripped = strip_windows_verbatim_prefix(canonical_abs);
    let text = stripped.to_string_lossy().into_owned();
    let canonical = match CanonicalPath::resolve(&text, &snap.cwd) {
        Ok(canonical) => canonical.as_str().to_owned(),
        Err(_) => return Err(denied(verb, operation)),
    };
    check_fs_resolved(snap, verb, Namespace::Host, &canonical, origin, operation)
}

#[allow(clippy::too_many_arguments)]
fn run_event_snap(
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
    net_event_at(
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

/// Authorizes one spawn (`run:spawn`, `run:shell`, `fs:read` on the
/// executable and explicit cwd). Unresolved executables fail closed.
#[allow(clippy::too_many_arguments)]
pub(crate) fn check_run_spawn_snapshot(
    snap: &PermSnapshot,
    resolved: Option<&Path>,
    argc: u32,
    cwd: Option<&Path>,
    shell: bool,
    inherited_env: bool,
    origin: &str,
    operation: &str,
) -> Result<(), PermissionDenied> {
    if snap.fast_path {
        return Ok(());
    }
    let Some(resolved) = resolved else {
        return Err(run_denied_snap(RunVerb::Spawn, operation));
    };
    let executable = resolved.to_string_lossy().into_owned();
    let cwd_text = cwd.map(|path| path.to_string_lossy().into_owned());
    snap.engine.evaluate(&run_event_snap(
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
        snap.engine.evaluate(&run_event_snap(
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
    check_fs_canonical_snapshot(snap, FsVerb::Read, resolved, origin, operation)?;
    if let Some(cwd) = cwd {
        let cwd_abs = canonical_absolute_path(&snap.cwd, cwd)
            .ok_or_else(|| denied(FsVerb::Read, operation))?;
        check_fs_canonical_snapshot(snap, FsVerb::Read, &cwd_abs, origin, operation)?;
    }
    Ok(())
}

/// Authorizes one guest-requested signal (`run:kill`).
pub(crate) fn check_run_kill_snapshot(
    snap: &PermSnapshot,
    pid: u32,
    signal: Option<&str>,
    origin: &str,
    operation: &str,
) -> Result<(), PermissionDenied> {
    if snap.fast_path {
        return Ok(());
    }
    if pid == 0 {
        return Err(run_denied_snap(RunVerb::Kill, operation));
    }
    snap.engine.evaluate(&run_event_snap(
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

/// Authorizes one worker creation (`run:worker`).
pub(crate) fn check_run_worker_snapshot(
    snap: &PermSnapshot,
    entry: EntryKind,
    origin: &str,
    operation: &str,
) -> Result<(), PermissionDenied> {
    if snap.fast_path {
        return Ok(());
    }
    snap.engine.evaluate(&run_event_snap(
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

/// Whether ambient variable `key` may be inherited by a child/worker.
pub(crate) fn env_inherit_allowed_snapshot(snap: &PermSnapshot, key: &str) -> bool {
    if snap.fast_path {
        return true;
    }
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
    snap.engine.evaluate(&event).is_ok()
}

/// Authorizes one FFI effect.
#[allow(clippy::too_many_arguments)]
pub(crate) fn check_ffi_snapshot(
    snap: &PermSnapshot,
    verb: FfiVerb,
    image: Image,
    path: Option<String>,
    symbol: Option<String>,
    origin: &str,
    operation: &str,
) -> Result<(), PermissionDenied> {
    if snap.fast_path {
        return Ok(());
    }
    let event = net_event_at(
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
    snap.engine.evaluate(&event)
}

/// [`vaeljs_std::exec::ExecPermissionAuthorizer`] backed by one
/// runtime's permission snapshot (`vael:exec`).
#[cfg(feature = "vael-exec")]
pub(crate) struct EngineExecAuthorizer {
    snap: PermSnapshot,
    origin: &'static str,
}

#[cfg(feature = "vael-exec")]
impl vaeljs_std::exec::ExecPermissionAuthorizer for EngineExecAuthorizer {
    fn authorize_spawn(&self, plan: &vaeljs_std::exec::ExecSpawnPlan) -> Result<(), String> {
        check_run_spawn_snapshot(
            &self.snap,
            plan.resolved.as_deref(),
            plan.argc,
            plan.cwd.as_deref(),
            plan.shell,
            plan.inherited_env,
            self.origin,
            "spawn",
        )
        .map_err(|denied| denied.verb.name().to_owned())
    }

    fn authorize_kill(&self, pid: u32, signal: &str) -> Result<(), String> {
        check_run_kill_snapshot(&self.snap, pid, Some(signal), self.origin, "kill")
            .map_err(|denied| denied.verb.name().to_owned())
    }

    fn authorize_lock(&self, path: &Path, needs_write: bool) -> Result<(), String> {
        let verb = if needs_write {
            FsVerb::Write
        } else {
            FsVerb::Read
        };
        let resolved = resolve_checked_host_path(
            &self.snap.cwd,
            &path.to_string_lossy(),
            verb,
            false,
            "lockFile",
        )
        .map_err(|denied| denied.verb.name().to_owned())?;
        check_fs_canonical_snapshot(&self.snap, verb, &resolved, self.origin, "lockFile")
            .map_err(|denied| denied.verb.name().to_owned())
    }

    fn inherit_env_allowed(&self, key: &str) -> bool {
        env_inherit_allowed_snapshot(&self.snap, key)
    }
}

/// Builds the `vael:exec` authorizer from a snapshot: `None` on the
/// sealed fast path.
#[cfg(feature = "vael-exec")]
pub(crate) fn exec_authorizer_from_snapshot(
    snap: &PermSnapshot,
    origin: &'static str,
) -> Option<Arc<dyn vaeljs_std::exec::ExecPermissionAuthorizer>> {
    if snap.fast_path {
        return None;
    }
    Some(Arc::new(EngineExecAuthorizer {
        snap: snap.clone(),
        origin,
    }))
}

/// [`vaeljs_node_core::child_process::ChildProcessPermissionAuthorizer`]
/// backed by one runtime's permission snapshot.
#[cfg(feature = "node-compat")]
pub(crate) struct EngineChildAuthorizer {
    snap: PermSnapshot,
}

#[cfg(feature = "node-compat")]
impl vaeljs_node_core::child_process::ChildProcessPermissionAuthorizer for EngineChildAuthorizer {
    fn authorize_spawn(
        &self,
        plan: &vaeljs_node_core::child_process::ChildSpawnPlan,
    ) -> Result<(), String> {
        check_run_spawn_snapshot(
            &self.snap,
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
        check_run_kill_snapshot(&self.snap, pid, Some(signal), "node:child_process", "kill")
            .map_err(|denied| denied.verb.name().to_owned())
    }

    fn inherit_env_allowed(&self, key: &str) -> bool {
        env_inherit_allowed_snapshot(&self.snap, key)
    }
}

/// Builds the `node:child_process` authorizer from a snapshot:
/// `None` on the sealed fast path.
#[cfg(feature = "node-compat")]
pub(crate) fn child_authorizer_from_snapshot(
    snap: &PermSnapshot,
) -> Option<Arc<dyn vaeljs_node_core::child_process::ChildProcessPermissionAuthorizer>> {
    if snap.fast_path {
        return None;
    }
    Some(Arc::new(EngineChildAuthorizer { snap: snap.clone() }))
}

/// [`vaeljs_ffi::FfiPermissionAuthorizer`] backed by one runtime's
/// permission snapshot (`node:ffi`).
#[cfg(all(feature = "node-ffi", not(target_arch = "wasm32")))]
pub(crate) struct EngineFfiAuthorizer {
    snap: PermSnapshot,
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
                    check_fs_canonical_snapshot(&self.snap, FsVerb::Read, path, "node:ffi", "open")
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
        check_ffi_snapshot(
            &self.snap,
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

/// Builds the `node:ffi` authorizer from a snapshot: `None` on the
/// sealed fast path.
#[cfg(all(feature = "node-ffi", not(target_arch = "wasm32")))]
pub(crate) fn ffi_authorizer_from_snapshot(
    snap: &PermSnapshot,
) -> Option<Arc<dyn vaeljs_ffi::FfiPermissionAuthorizer>> {
    if snap.fast_path {
        return None;
    }
    Some(Arc::new(EngineFfiAuthorizer { snap: snap.clone() }))
}

/// Checks one `sys:host` effect (`op:<specifier>#<export>`) against a snapshot.
pub(crate) fn check_sys_host_snapshot(
    snap: &PermSnapshot,
    specifier: &str,
    export: &str,
    origin: &str,
    operation: &str,
) -> Result<(), PermissionDenied> {
    if snap.fast_path {
        return Ok(());
    }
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
    snap.engine.evaluate(&event)
}

/// Checks one `sys:vm` effect on resource `context` or `eval` against a snapshot.
pub(crate) fn check_sys_vm_snapshot(
    snap: &PermSnapshot,
    resource: &str,
    origin: &str,
    operation: &str,
) -> Result<(), PermissionDenied> {
    check_sys_snapshot(snap, SysVerb::Vm, resource, operation, origin, operation)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn startup_cwd_strips_windows_verbatim_prefix() {
        assert_eq!(
            strip_windows_verbatim_prefix(Path::new(r"\\?\C:\Users\dev\work")),
            PathBuf::from(r"C:\Users\dev\work")
        );
        assert_eq!(
            strip_windows_verbatim_prefix(Path::new(r"\\?\UNC\server\share\dir")),
            PathBuf::from(r"\\server\share\dir")
        );
        assert!(
            !startup_cwd_canonical().to_string_lossy().contains(r"\\?\\"),
            "startup cwd must never carry a verbatim prefix"
        );
    }
}

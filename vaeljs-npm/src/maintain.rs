//! Package-maintenance commands: `outdated`, `audit`, `dedupe`, and `prune`.
//!
//! These are host-side, trusted launcher operations (like `add`/`install`/
//! `remove`): they never consult guest runtime permissions, so
//! `VAELJS_DENY_ALL=1` / `VAELJS_DENY_NET=1` / manifest `permissions` blocks
//! and deny-by-default policies do not affect them, and the CLI rejects
//! runtime permission flags on them. Registry and JSR clients are supplied
//! by callers (including in-memory mocks); this module constructs no HTTP
//! client itself except through the [`AuditClient`] trait, whose production
//! implementation ([`RemoteAuditClient`]) rides the SSRF-guarded
//! `vaeljs-remote` transport. No credential is ever included in an error or
//! report string: audit failures name only the host and HTTP status.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use vaeljs_remote::RemoteClient;
#[cfg(feature = "network")]
use vaeljs_remote::RemoteOptions;
use vaeljs_remote::jsr::{
    PackageMetadata, REGISTRY_ORIGIN as JSR_ORIGIN, VersionConstraint as JsrVersionConstraint,
};

use crate::cas::CasStore;
use crate::github_install::GithubPackageClient;
use crate::install::{
    InstallFailure, InstallOptions, acquire_project_lock, fill_github_npm_keys,
    install_github_imports, jsr_lock_keys_for_request, load_install_inputs, map_jsr_error,
    map_resolve_error, paths_match, prune_lockfile, read_lock_snapshot, record_github_adds,
    registry_origin_of, resolve_install_jsr, write_if_unchanged,
};
use crate::jsr_install::JsrRegistry;
use crate::lockfile::{LOCKFILE_NAME, LOCKFILE_VERSION_V2, Lockfile};
use crate::npmrc::NpmrcConfig;
use crate::package_json::TargetPlatform;
use crate::resolver::{
    DEFAULT_REGISTRY_ORIGIN, LockRequestOptions, NpmRegistry, NpmRootRequest, ResolverError,
    resolve_lock_requests,
};
use crate::semver::{NpmRange, NpmVersion, VersionConstraint};
use crate::tarball::NpmLimits;

/// Maximum accepted audit response body (16 MiB, mirroring remote modules).
pub const MAX_AUDIT_RESPONSE_BYTES: usize = 16 * 1024 * 1024;
/// Default OSV querybatch endpoint.
pub const OSV_QUERYBATCH_URL: &str = "https://api.osv.dev/v1/querybatch";
/// npm registry bulk-advisory endpoint suffix (the documented
/// `POST /-/npm/v1/security/advisories/bulk` endpoint).
pub const NPM_BULK_AUDIT_PATH: &str = "/-/npm/v1/security/advisories/bulk";
/// Maximum total advisories accepted from one audit response.
pub const MAX_AUDIT_ADVISORIES: usize = 10_000;
/// Maximum characters kept from one untrusted advisory string field.
pub const MAX_ADVISORY_FIELD_CHARS: usize = 512;
/// Maximum OSV querybatch pages followed for one audit.
pub const MAX_OSV_PAGES: usize = 10;
/// Maximum unique OSV vulnerability IDs fetched for one audit.
pub const MAX_OSV_UNIQUE_IDS: usize = 256;

/// Strips terminal-escape and bidi-control characters from an untrusted
/// string before it is printed: C0 controls, DEL, C1 controls
/// (`U+0080..=U+009F`, including the single-byte CSI `U+009B`), and Unicode
/// bidi override/isolate/mark characters. This prevents ANSI/OSC escape
/// injection and Trojan-Source style spoofing via registry data.
fn sanitize_terminal_text(raw: &str) -> String {
    raw.chars()
        .filter(|c| {
            let cp = *c as u32;
            !(cp < 0x20
                || cp == 0x7f
                || (0x80..=0x9f).contains(&cp)
                || (0x202a..=0x202e).contains(&cp)
                || (0x2066..=0x2069).contains(&cp)
                || cp == 0x200e
                || cp == 0x200f
                || cp == 0x061c)
        })
        .collect()
}

/// Truncates `raw` to at most `max_chars` characters (on a char boundary),
/// bounding memory amplification from untrusted advisory fields.
fn truncate_chars(raw: &str, max_chars: usize) -> String {
    raw.chars().take(max_chars).collect()
}

fn load_inputs(
    cwd: PathBuf,
    config: Option<PathBuf>,
) -> Result<crate::install::InstallInputs, InstallFailure> {
    load_install_inputs(&InstallOptions {
        cwd,
        config,
        frozen_lockfile: false,
        offline: false,
        auto_install_peers: true,
        cache_root: PathBuf::new(),
    })
}

/// Snapshots of every manifest file `inputs` was loaded from, for the
/// concurrent-change recheck before a lockfile rewrite.
fn manifest_snapshots(inputs: &crate::install::InstallInputs) -> Vec<(PathBuf, Option<Vec<u8>>)> {
    let mut rechecks: Vec<(PathBuf, Option<Vec<u8>>)> = Vec::new();
    for (path, text) in &inputs.vael_files {
        rechecks.push((path.clone(), Some(text.as_bytes().to_vec())));
    }
    if !inputs
        .vael_files
        .iter()
        .any(|(path, _)| paths_match(path, &inputs.layout.package_json))
    {
        rechecks.push((
            inputs.layout.package_json.clone(),
            inputs
                .package_file
                .as_ref()
                .map(|text| text.as_bytes().to_vec()),
        ));
    }
    rechecks
}

// ---------------------------------------------------------------------------
// outdated
// ---------------------------------------------------------------------------

/// Arguments for [`outdated_project`].
pub struct OutdatedOptions {
    /// Directory the command was run from.
    pub cwd: PathBuf,
    /// Explicit `--config` path.
    pub config: Option<PathBuf>,
    /// Emit a JSON array instead of the table.
    pub json: bool,
    /// Use only `vael.lock` and cached metadata (the CLI passes an offline
    /// registry, whose packument misses fall back to the locked version).
    pub offline: bool,
    /// CAS root (unused by outdated; accepted for CLI symmetry).
    pub cache_root: PathBuf,
}

impl Default for OutdatedOptions {
    fn default() -> Self {
        Self {
            cwd: PathBuf::new(),
            config: None,
            json: false,
            offline: false,
            cache_root: PathBuf::new(),
        }
    }
}

/// One outdated package row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OutdatedEntry {
    /// Package name (`@scope/name` for scoped and JSR packages).
    pub name: String,
    /// Locked version, when `vael.lock` pins this declaration.
    pub current: Option<String>,
    /// Highest version satisfying the declared range.
    pub wanted: String,
    /// `dist-tags.latest` (npm) or greatest non-yanked stable (JSR).
    pub latest: String,
    /// Registry origin the metadata came from (`https://jsr.io` for JSR).
    pub registry: String,
}

/// Result of [`outdated_project`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OutdatedReport {
    /// Table or JSON text to print.
    pub stdout: String,
    /// Outdated entries only (`current != wanted || current != latest`).
    pub outdated: Vec<OutdatedEntry>,
}

impl OutdatedReport {
    /// Returns true when any package is outdated (CLI exit 1).
    pub fn has_outdated(&self) -> bool {
        !self.outdated.is_empty()
    }
}

/// Reports declared packages whose locked version differs from the highest
/// version satisfying the declared range (`wanted`) or from `latest`.
///
/// npm metadata comes from `registry.fetch_packument`; JSR metadata comes
/// from `jsr.package_metadata` (`meta.json`) when a JSR client is supplied.
/// When metadata is unavailable (no client, or an offline-registry miss
/// such as `--offline` with an uncached packument) this fails loudly rather
/// than falling back to the locked version, so it never reports
/// "All packages are up to date" on unknown data.
/// GitHub packages are skipped (they pin commits, not versions).
pub fn outdated_project<R: NpmRegistry + ?Sized>(
    options: &OutdatedOptions,
    registry: Option<&R>,
    jsr: Option<&dyn JsrRegistry>,
) -> Result<OutdatedReport, InstallFailure> {
    let inputs = load_inputs(options.cwd.clone(), options.config.clone())?;
    let lock_path = inputs.layout.lock_dir.join(LOCKFILE_NAME);
    let (lockfile, _) = read_lock_snapshot(&lock_path)?;
    let mut entries: Vec<OutdatedEntry> = Vec::new();

    let mut seen_npm: BTreeSet<(String, String)> = BTreeSet::new();
    for request in &inputs.requests {
        let name = request.name.to_string();
        let constraint_key = format!("{name}@{}", request.constraint);
        if !seen_npm.insert((name.clone(), request.constraint.to_string())) {
            continue;
        }
        let current = locked_npm_version(&lockfile, &constraint_key);
        let origin = registry
            .map(|reg| reg.registry_origin_for_package(&request.name).to_owned())
            .unwrap_or_else(|| DEFAULT_REGISTRY_ORIGIN.to_owned());
        let (wanted, latest) = match registry {
            Some(reg) => match reg.fetch_packument(&request.name) {
                Ok(packument) => {
                    let wanted = packument
                        .select_version(&request.name, &request.constraint)
                        .map(|(_, version)| version.to_string())
                        .map_err(|err| InstallFailure::Runtime(err.to_string()))?;
                    let latest = packument
                        .dist_tags
                        .get("latest")
                        .cloned()
                        .or_else(|| highest_packument_version(&packument))
                        .unwrap_or_else(|| wanted.clone());
                    (wanted, latest)
                }
                Err(ResolverError::Offline { .. }) => {
                    return Err(InstallFailure::Runtime(format!(
                        "outdated: registry metadata unavailable for `{}`; \
                         cannot determine whether it is outdated (run without --offline)",
                        sanitize_terminal_text(&name)
                    )));
                }
                Err(err) => return Err(InstallFailure::Runtime(err.to_string())),
            },
            None => {
                return Err(InstallFailure::Runtime(format!(
                    "outdated: registry metadata unavailable for `{}`; \
                     cannot determine whether it is outdated (no registry client)",
                    sanitize_terminal_text(&name)
                )));
            }
        };
        push_outdated(
            &mut entries,
            OutdatedEntry {
                name,
                current,
                wanted,
                latest,
                registry: origin,
            },
        );
    }

    let mut seen_jsr: BTreeSet<String> = BTreeSet::new();
    for request in &inputs.jsr {
        let name = request.package.to_string();
        let token = request.explicit.clone().unwrap_or_default();
        if !seen_jsr.insert(format!("{name}@{token}")) {
            continue;
        }
        // An unversioned request (empty token) matches the generated
        // lockfile pin in `jsr.specifiers`, not the empty token.
        let current = jsr_lock_keys_for_request(&lockfile, request)
            .iter()
            .find_map(|key| lockfile.jsr.packages.get(key))
            .map(|pkg| pkg.version.clone());
        let (wanted, latest) = match jsr {
            Some(client) => jsr_wanted_latest(client, request, current.as_deref())?,
            None => {
                return Err(InstallFailure::Runtime(format!(
                    "outdated: JSR metadata unavailable for `{}`; \
                     cannot determine whether it is outdated (no JSR client)",
                    sanitize_terminal_text(&name)
                )));
            }
        };
        push_outdated(
            &mut entries,
            OutdatedEntry {
                name,
                current,
                wanted,
                latest,
                registry: JSR_ORIGIN.to_owned(),
            },
        );
    }

    entries.sort_by(|a, b| {
        a.name
            .cmp(&b.name)
            .then_with(|| a.registry.cmp(&b.registry))
    });
    let stdout = if options.json {
        outdated_json(&entries)
    } else {
        outdated_table(&entries)
    };
    Ok(OutdatedReport {
        stdout,
        outdated: entries,
    })
}

fn push_outdated(entries: &mut Vec<OutdatedEntry>, entry: OutdatedEntry) {
    let current = entry.current.as_deref();
    if current != Some(entry.wanted.as_str()) || current != Some(entry.latest.as_str()) {
        entries.push(entry);
    }
}

fn locked_npm_version(lockfile: &Lockfile, spec_key: &str) -> Option<String> {
    lockfile
        .specifiers
        .get(spec_key)
        .and_then(|key| lockfile.packages.get(key))
        .map(|pkg| pkg.version.clone())
}

fn highest_packument_version(packument: &crate::resolver::Packument) -> Option<String> {
    packument
        .versions
        .keys()
        .filter_map(|text| NpmVersion::parse(text).ok())
        .max()
        .map(|version| version.to_string())
}

fn jsr_wanted_latest(
    client: &dyn JsrRegistry,
    request: &crate::jsr_install::JsrRequest,
    current: Option<&str>,
) -> Result<(String, String), InstallFailure> {
    let bytes = client
        .package_metadata(&request.package)
        .map_err(|err| InstallFailure::Runtime(err.to_string()))?;
    let text = std::str::from_utf8(&bytes)
        .map_err(|_| InstallFailure::Runtime("JSR package metadata is not valid UTF-8".into()))?;
    let metadata =
        PackageMetadata::parse(text).map_err(|err| InstallFailure::Runtime(err.to_string()))?;
    let constraint = match request.explicit.as_deref() {
        Some(token) => JsrVersionConstraint::parse(token)
            .map_err(|err| InstallFailure::Runtime(err.to_string()))?,
        None => JsrVersionConstraint::unconstrained(),
    };
    let wanted = metadata
        .select(&constraint)
        .map(|selected| selected.version.to_string())
        .map_err(|err| InstallFailure::Runtime(err.to_string()))?;
    let latest = metadata
        .select(&JsrVersionConstraint::unconstrained())
        .map(|selected| selected.version.to_string())
        .unwrap_or_else(|_| wanted.clone());
    let _ = current;
    Ok((wanted, latest))
}

fn outdated_table(entries: &[OutdatedEntry]) -> String {
    if entries.is_empty() {
        return "All packages are up to date.\n".to_owned();
    }
    // Every field is untrusted registry/manifest data: strip terminal
    // escapes and bidi controls before printing.
    let rows: Vec<(String, String, String, String, String)> = entries
        .iter()
        .map(|entry| {
            (
                sanitize_terminal_text(&entry.name),
                sanitize_terminal_text(entry.current.as_deref().unwrap_or("-")),
                sanitize_terminal_text(&entry.wanted),
                sanitize_terminal_text(&entry.latest),
                sanitize_terminal_text(&entry.registry),
            )
        })
        .collect();
    let mut widths = (
        "Package".len(),
        "Current".len(),
        "Wanted".len(),
        "Latest".len(),
    );
    for row in &rows {
        widths.0 = widths.0.max(row.0.len());
        widths.1 = widths.1.max(row.1.len());
        widths.2 = widths.2.max(row.2.len());
        widths.3 = widths.3.max(row.3.len());
    }
    let mut out = format!(
        "{:<w0$}  {:<w1$}  {:<w2$}  {:<w3$}  Registry\n",
        "Package",
        "Current",
        "Wanted",
        "Latest",
        w0 = widths.0,
        w1 = widths.1,
        w2 = widths.2,
        w3 = widths.3,
    );
    for row in &rows {
        out.push_str(&format!(
            "{:<w0$}  {:<w1$}  {:<w2$}  {:<w3$}  {}\n",
            row.0,
            row.1,
            row.2,
            row.3,
            row.4,
            w0 = widths.0,
            w1 = widths.1,
            w2 = widths.2,
            w3 = widths.3,
        ));
    }
    out
}

fn outdated_json(entries: &[OutdatedEntry]) -> String {
    let array: Vec<serde_json::Value> = entries
        .iter()
        .map(|entry| {
            serde_json::json!({
                "name": entry.name,
                "current": entry.current,
                "wanted": entry.wanted,
                "latest": entry.latest,
                "registry": entry.registry,
            })
        })
        .collect();
    let mut text = serde_json::to_string_pretty(&serde_json::Value::Array(array))
        .unwrap_or_else(|_| "[]".to_owned());
    text.push('\n');
    text
}

// ---------------------------------------------------------------------------
// audit
// ---------------------------------------------------------------------------

/// Severity threshold for `audit` (`--audit-level`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum AuditLevel {
    /// Informational advisories only.
    Info,
    /// Low and above.
    Low,
    /// Moderate and above.
    Moderate,
    /// High and above.
    High,
    /// Critical only.
    Critical,
}

impl AuditLevel {
    /// Parses `info|low|moderate|medium|high|critical` (case-insensitive).
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.to_ascii_lowercase().as_str() {
            "info" => Some(Self::Info),
            "low" => Some(Self::Low),
            "moderate" | "medium" => Some(Self::Moderate),
            "high" => Some(Self::High),
            "critical" => Some(Self::Critical),
            _ => None,
        }
    }

    /// Canonical lowercase name.
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Info => "info",
            Self::Low => "low",
            Self::Moderate => "moderate",
            Self::High => "high",
            Self::Critical => "critical",
        }
    }

    fn rank(&self) -> u8 {
        match self {
            Self::Info => 1,
            Self::Low => 2,
            Self::Moderate => 3,
            Self::High => 4,
            Self::Critical => 5,
        }
    }
}

/// Advisory data source for `audit` (`--source`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AuditSource {
    /// The configured npm registry bulk advisory endpoint.
    Registry,
    /// `api.osv.dev` querybatch.
    Osv,
}

impl AuditSource {
    /// Parses `registry|osv` (case-insensitive).
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.to_ascii_lowercase().as_str() {
            "registry" => Some(Self::Registry),
            "osv" => Some(Self::Osv),
            _ => None,
        }
    }
}

/// Arguments for [`audit_project`].
pub struct AuditOptions {
    /// Directory the command was run from.
    pub cwd: PathBuf,
    /// Explicit `--config` path.
    pub config: Option<PathBuf>,
    /// Emit JSON instead of the text summary/table.
    pub json: bool,
    /// Minimum severity that fails the command.
    pub level: AuditLevel,
    /// Advisory source.
    pub source: AuditSource,
    /// npm registry origin for the bulk endpoint (source `registry`).
    pub registry_origin: String,
    /// OSV querybatch URL (source `osv`).
    pub osv_url: String,
}

impl Default for AuditOptions {
    fn default() -> Self {
        Self {
            cwd: PathBuf::new(),
            config: None,
            json: false,
            level: AuditLevel::Low,
            source: AuditSource::Registry,
            registry_origin: DEFAULT_REGISTRY_ORIGIN.to_owned(),
            osv_url: OSV_QUERYBATCH_URL.to_owned(),
        }
    }
}

/// One advisory affecting one locked package version.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Advisory {
    /// Advisory identifier (registry id or OSV id such as `GHSA-...`).
    pub id: String,
    /// Affected package name.
    pub package: String,
    /// Locked version the advisory applies to, when known.
    pub version: String,
    /// Normalized severity: `info|low|moderate|high|critical|unknown`.
    pub severity: String,
    /// Short title/summary.
    pub title: String,
    /// Vulnerable-version range from the advisory, when supplied.
    pub vulnerable_versions: String,
    /// Patched-version range from the advisory, when supplied.
    pub patched_versions: String,
    /// Advisory URL, when supplied.
    pub url: String,
}

/// Result of [`audit_project`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AuditReport {
    /// Summary/table or JSON text to print.
    pub stdout: String,
    /// Per-version advisories, sorted by package then id.
    pub advisories: Vec<Advisory>,
    /// Count per normalized severity (including `unknown` when present).
    pub counts: BTreeMap<String, usize>,
    /// True when any advisory meets or exceeds the requested level.
    pub failed: bool,
    /// Number of locked JSR packages not checked (registry source only;
    /// JSR packages are only audited via the OSV source).
    pub skipped_jsr_packages: usize,
}

impl AuditReport {
    /// Returns true when the CLI should exit 1.
    pub fn meets_threshold(&self) -> bool {
        self.failed
    }
}

/// Bounded JSON transport for audit endpoints.
///
/// Production code uses [`RemoteAuditClient`]; tests inject mocks keyed by
/// URL suffix. Implementations must not include credentials in errors.
/// [`Self::post_json`] is the registry-authenticated POST (npm bulk
/// advisories); the `*_unauthenticated` methods never carry `.npmrc`
/// credentials and are used for OSV, whose host must never receive them.
pub trait AuditClient {
    /// POSTs `body` to `url`, returning `(status, response body)`.
    fn post_json(&self, url: &str, body: &[u8]) -> Result<(u16, Vec<u8>), String>;

    /// POSTs `body` to `url` without any registry authorization.
    ///
    /// Fails closed by default: an unauthenticated request must never
    /// silently fall back to the authenticated [`Self::post_json`], which
    /// could leak registry credentials to a third-party host (e.g. OSV).
    fn post_json_unauthenticated(
        &self,
        _url: &str,
        _body: &[u8],
    ) -> Result<(u16, Vec<u8>), String> {
        Err("unauthenticated POST is not supported by this audit client".to_owned())
    }

    /// GETs `url`, returning `(status, response body)`.
    fn get_json(&self, _url: &str) -> Result<(u16, Vec<u8>), String> {
        Err("GET is not supported by this audit client".to_owned())
    }

    /// GETs `url` without any registry authorization, returning
    /// `(status, response body)`.
    ///
    /// Fails closed by default (never delegates to the authenticated
    /// [`Self::get_json`]), for the same credential-leak reason as
    /// [`Self::post_json_unauthenticated`].
    fn get_json_unauthenticated(&self, _url: &str) -> Result<(u16, Vec<u8>), String> {
        Err("unauthenticated GET is not supported by this audit client".to_owned())
    }
}

/// [`AuditClient`] over caller-built SSRF-guarded
/// [`vaeljs_remote::RemoteClient`]s, attaching `.npmrc` registry auth only
/// to the registry POST (never logged; `auth_for_url` fails closed
/// off-HTTPS). OSV requests ride the unauthenticated client with no
/// `.npmrc` lookup at all.
#[derive(Clone)]
pub struct RemoteAuditClient {
    client: RemoteClient,
    unauthenticated_client: RemoteClient,
    npmrc: NpmrcConfig,
}

impl RemoteAuditClient {
    /// Creates an audit client over `client` with `.npmrc` auth routing;
    /// unauthenticated (OSV) requests reuse the same client without auth.
    pub fn new(client: RemoteClient, npmrc: NpmrcConfig) -> Self {
        Self {
            unauthenticated_client: client.clone(),
            client,
            npmrc,
        }
    }

    /// Creates an audit client whose OSV requests ride
    /// `unauthenticated_client` (the CLI's shared, credential-free client)
    /// and never consult `.npmrc`.
    pub fn new_with_unauthenticated_client(
        client: RemoteClient,
        unauthenticated_client: RemoteClient,
        npmrc: NpmrcConfig,
    ) -> Self {
        Self {
            client,
            unauthenticated_client,
            npmrc,
        }
    }

    /// Creates an audit client with default remote options and no auth.
    #[cfg(feature = "network")]
    pub fn with_options(options: RemoteOptions) -> Self {
        Self {
            unauthenticated_client: RemoteClient::new(options.clone()),
            client: RemoteClient::new(options),
            npmrc: NpmrcConfig::default(),
        }
    }
}

impl AuditClient for RemoteAuditClient {
    fn post_json(&self, url: &str, body: &[u8]) -> Result<(u16, Vec<u8>), String> {
        let parsed: url::Url = url
            .parse()
            .map_err(|_| "invalid audit endpoint URL".to_owned())?;
        // Keep the Zeroizing header buffer alive for the whole call; never
        // copy it into a plain String.
        let authorization = self
            .npmrc
            .auth_for_url(&parsed)
            .map_err(|err| err.to_string())?
            .map(|auth| auth.authorization_header_value());
        let response = self
            .client
            .post_json(
                &parsed,
                body,
                authorization.as_ref().map(|a| a.as_str()),
                MAX_AUDIT_RESPONSE_BYTES,
            )
            .map_err(|err| err.to_string())?;
        Ok((response.status, response.body))
    }

    fn post_json_unauthenticated(&self, url: &str, body: &[u8]) -> Result<(u16, Vec<u8>), String> {
        let parsed: url::Url = url
            .parse()
            .map_err(|_| "invalid audit endpoint URL".to_owned())?;
        let response = self
            .unauthenticated_client
            .post_json(&parsed, body, None, MAX_AUDIT_RESPONSE_BYTES)
            .map_err(|err| err.to_string())?;
        Ok((response.status, response.body))
    }

    fn get_json_unauthenticated(&self, url: &str) -> Result<(u16, Vec<u8>), String> {
        let parsed: url::Url = url
            .parse()
            .map_err(|_| "invalid audit endpoint URL".to_owned())?;
        let response = self
            .unauthenticated_client
            .get_once(&parsed, &[], MAX_AUDIT_RESPONSE_BYTES)
            .map_err(|err| err.to_string())?;
        Ok((response.status, response.body))
    }
}

/// Audits every locked package in `vael.lock` (npm packages, including
/// transitive npm dependencies of JSR packages; plus JSR packages for the
/// OSV source) against the registry bulk advisory endpoint or OSV.
///
/// Exits are signalled through [`AuditReport::failed`]: the CLI returns 1
/// when any advisory severity meets or exceeds `options.level`.
pub fn audit_project(
    options: &AuditOptions,
    client: Option<&dyn AuditClient>,
) -> Result<AuditReport, InstallFailure> {
    let inputs = load_inputs(options.cwd.clone(), options.config.clone())?;
    let lock_path = inputs.layout.lock_dir.join(LOCKFILE_NAME);
    let (lockfile, _) = read_lock_snapshot(&lock_path)?;
    let npm_locked = locked_npm_packages(&lockfile);
    let jsr_locked = locked_jsr_packages(&lockfile);
    // Never report a clean audit on an absent/empty lockfile while the
    // manifest declares dependencies: there is nothing locked to audit.
    let declares_dependencies =
        !inputs.requests.is_empty() || !inputs.jsr.is_empty() || !inputs.github.is_empty();
    let lock_has_any =
        !npm_locked.is_empty() || !jsr_locked.is_empty() || !lockfile.github.packages.is_empty();
    if declares_dependencies && !lock_has_any {
        return Err(InstallFailure::Runtime(
            "vael.lock is missing or empty but the manifest declares dependencies; \
             run `vjs install` first"
                .to_owned(),
        ));
    }
    // Every declared npm dependency must be covered by vael.lock: auditing
    // a partial lock would silently skip unlocked declared packages.
    for request in &inputs.requests {
        let name = request.name.to_string();
        let constraint_key = format!("{name}@{}", request.constraint);
        let covered_by_specifier = locked_npm_version(&lockfile, &constraint_key).is_some();
        let covered_by_locked_version = npm_locked.get(&name).is_some_and(|versions| {
            versions.iter().any(|version| {
                let Ok(parsed) = NpmVersion::parse(version) else {
                    return true;
                };
                match &request.constraint {
                    VersionConstraint::Range(range) => range.matches(&parsed),
                    VersionConstraint::DistTag(_) => true,
                }
            })
        });
        if !covered_by_specifier && !covered_by_locked_version {
            return Err(InstallFailure::Runtime(format!(
                "declared npm dependency `{}` is missing from vael.lock; \
                 run `vjs install` first",
                sanitize_terminal_text(&name)
            )));
        }
    }
    // The npm registry audit cannot check JSR packages; only OSV can.
    // Count at least the declared JSR packages: an incomplete lock must
    // not under-report skipped JSR packages (and that count must survive
    // the early returns below).
    let skipped_jsr_packages = match options.source {
        AuditSource::Registry => {
            let locked_jsr_count: usize = jsr_locked.values().map(|versions| versions.len()).sum();
            locked_jsr_count.max(inputs.jsr.len())
        }
        AuditSource::Osv => 0,
    };
    if npm_locked.is_empty() && jsr_locked.is_empty() {
        return Ok(audit_report(options, Vec::new(), skipped_jsr_packages));
    }
    if options.source == AuditSource::Registry && npm_locked.is_empty() {
        return Ok(audit_report(options, Vec::new(), skipped_jsr_packages));
    }
    let Some(client) = client else {
        return Err(InstallFailure::Runtime(
            "audit requires an audit HTTP client".to_owned(),
        ));
    };
    let advisories = match options.source {
        AuditSource::Registry => audit_registry(options, client, &npm_locked)?,
        AuditSource::Osv => audit_osv(options, client, &npm_locked, &jsr_locked)?,
    };
    Ok(audit_report(options, advisories, skipped_jsr_packages))
}

fn audit_report(
    options: &AuditOptions,
    advisories: Vec<Advisory>,
    skipped_jsr_packages: usize,
) -> AuditReport {
    let mut advisories = advisories;
    advisories.sort_by(|a, b| {
        a.package
            .cmp(&b.package)
            .then_with(|| a.id.cmp(&b.id))
            .then_with(|| a.version.cmp(&b.version))
    });
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for name in ["info", "low", "moderate", "high", "critical"] {
        counts.insert(name.to_owned(), 0);
    }
    let mut failed = false;
    for advisory in &advisories {
        *counts.entry(advisory.severity.clone()).or_default() += 1;
        // `unknown` is treated as Low so it can never silently pass the
        // default `--audit-level=low` (or `info`): an advisory with no
        // usable severity still fails at or below Low.
        let effective = if advisory.severity == "unknown" {
            AuditLevel::Low.rank()
        } else {
            severity_rank(&advisory.severity)
        };
        if effective >= options.level.rank() {
            failed = true;
        }
    }
    let stdout = if options.json {
        audit_json(&advisories, &counts, failed, skipped_jsr_packages)
    } else {
        audit_text(
            &advisories,
            &counts,
            failed,
            options.level,
            skipped_jsr_packages,
        )
    };
    AuditReport {
        stdout,
        advisories,
        counts,
        failed,
        skipped_jsr_packages,
    }
}

fn severity_rank(severity: &str) -> u8 {
    match severity {
        "info" => 1,
        "low" => 2,
        "moderate" => 3,
        "high" => 4,
        "critical" => 5,
        _ => 0,
    }
}

/// Normalizes a free-form severity string to the canonical lowercase set.
fn normalize_severity(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "info" | "informational" | "none" => "info".to_owned(),
        "low" => "low".to_owned(),
        "moderate" | "medium" => "moderate".to_owned(),
        "high" => "high".to_owned(),
        "critical" | "error" => "critical".to_owned(),
        _ => "unknown".to_owned(),
    }
}

/// Splits a lockfile package key (`name@version`, optionally `~ctx`) into
/// `(name, version)` using the last `@`.
fn split_pkg_key(key: &str) -> Option<(&str, &str)> {
    let at = key.rfind('@')?;
    if at == 0 || at + 1 >= key.len() {
        return None;
    }
    let version = key[at + 1..].split('~').next().unwrap_or(&key[at + 1..]);
    Some((&key[..at], version))
}

/// Locked npm packages grouped as `name -> versions`.
fn locked_npm_packages(lockfile: &Lockfile) -> BTreeMap<String, BTreeSet<String>> {
    let mut out: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for (key, pkg) in &lockfile.packages {
        if let Some((name, _)) = split_pkg_key(key) {
            out.entry(name.to_owned())
                .or_default()
                .insert(pkg.version.clone());
        }
    }
    out
}

/// Locked JSR packages grouped as `name -> versions`.
fn locked_jsr_packages(lockfile: &Lockfile) -> BTreeMap<String, BTreeSet<String>> {
    let mut out: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for (key, pkg) in &lockfile.jsr.packages {
        if let Some((name, _)) = split_pkg_key(key) {
            out.entry(name.to_owned())
                .or_default()
                .insert(pkg.version.clone());
        }
    }
    out
}

fn audit_post(
    client: &dyn AuditClient,
    url: &str,
    body: &serde_json::Value,
    unauthenticated: bool,
) -> Result<serde_json::Value, InstallFailure> {
    let bytes = serde_json::to_vec(body)
        .map_err(|_| InstallFailure::Runtime("could not serialize the audit request".into()))?;
    let result = if unauthenticated {
        client.post_json_unauthenticated(url, &bytes)
    } else {
        client.post_json(url, &bytes)
    };
    let (status, response_body) = result
        .map_err(|reason| InstallFailure::Runtime(format!("audit request failed: {reason}")))?;
    audit_response_value(url, status, response_body)
}

fn audit_get_unauthenticated(
    client: &dyn AuditClient,
    url: &str,
) -> Result<serde_json::Value, InstallFailure> {
    let (status, response_body) = client
        .get_json_unauthenticated(url)
        .map_err(|reason| InstallFailure::Runtime(format!("audit request failed: {reason}")))?;
    audit_response_value(url, status, response_body)
}

fn audit_response_value(
    url: &str,
    status: u16,
    response_body: Vec<u8>,
) -> Result<serde_json::Value, InstallFailure> {
    if !(200..300).contains(&status) {
        let host = url::Url::parse(url)
            .ok()
            .and_then(|parsed| parsed.host_str().map(sanitize_terminal_text))
            .unwrap_or_else(|| "registry".to_owned());
        return Err(InstallFailure::Runtime(format!(
            "audit request to {host} failed with HTTP {status}"
        )));
    }
    if response_body.len() > MAX_AUDIT_RESPONSE_BYTES {
        return Err(InstallFailure::Runtime(format!(
            "audit response exceeds the {MAX_AUDIT_RESPONSE_BYTES}-byte limit"
        )));
    }
    serde_json::from_slice(&response_body)
        .map_err(|_| InstallFailure::Runtime("invalid audit response".to_owned()))
}

fn audit_registry(
    options: &AuditOptions,
    client: &dyn AuditClient,
    npm_locked: &BTreeMap<String, BTreeSet<String>>,
) -> Result<Vec<Advisory>, InstallFailure> {
    let origin = options.registry_origin.trim_end_matches('/');
    let url = format!("{origin}{NPM_BULK_AUDIT_PATH}");
    // The documented bulk-advisory protocol is a flat map of package name
    // to the locked versions to check -- no dependency tree is sent.
    let mut request = serde_json::Map::new();
    for (name, versions) in npm_locked {
        request.insert(
            name.clone(),
            serde_json::Value::Array(
                versions
                    .iter()
                    .cloned()
                    .map(serde_json::Value::String)
                    .collect(),
            ),
        );
    }
    let value = audit_post(client, &url, &serde_json::Value::Object(request), false)?;
    // Response: `{ "<pkg>": [ { id, url, title, severity,
    // vulnerable_versions } ] }`.
    let Some(by_package) = value.as_object() else {
        return Err(InstallFailure::Runtime(
            "invalid audit response: expected a map of package to advisories".to_owned(),
        ));
    };
    let mut out = Vec::new();
    let mut total = 0usize;
    for (package, advisories) in by_package {
        let Some(locked_versions) = npm_locked.get(package) else {
            continue;
        };
        let Some(advisories) = advisories.as_array() else {
            return Err(InstallFailure::Runtime(
                "invalid audit response: advisories are not an array".to_owned(),
            ));
        };
        for advisory in advisories {
            total += 1;
            if total > MAX_AUDIT_ADVISORIES {
                return Err(InstallFailure::Runtime(format!(
                    "audit response exceeds the {MAX_AUDIT_ADVISORIES}-advisory limit"
                )));
            }
            let text = |field: &str| {
                truncate_chars(
                    advisory
                        .get(field)
                        .and_then(|v| v.as_str())
                        .unwrap_or_default(),
                    MAX_ADVISORY_FIELD_CHARS,
                )
            };
            let id = truncate_chars(
                &advisory
                    .get("id")
                    .and_then(|v| {
                        v.as_i64()
                            .map(|n| n.to_string())
                            .or_else(|| v.as_u64().map(|n| n.to_string()))
                            .or_else(|| v.as_str().map(str::to_owned))
                    })
                    .unwrap_or_default(),
                MAX_ADVISORY_FIELD_CHARS,
            );
            let severity = normalize_severity(&text("severity"));
            let vulnerable_versions = text("vulnerable_versions");
            // Filter locked versions against the vulnerable range. An
            // empty/`*`/unparseable range (or unparseable locked version)
            // conservatively includes the version: never fail open.
            let vulnerable_range =
                if vulnerable_versions.trim().is_empty() || vulnerable_versions.trim() == "*" {
                    None
                } else {
                    NpmRange::parse(vulnerable_versions.trim()).ok()
                };
            let title = text("title");
            let url = text("url");
            for version in locked_versions {
                let included = match &vulnerable_range {
                    None => true,
                    Some(range) => match NpmVersion::parse(version) {
                        Ok(parsed) => range.matches(&parsed),
                        Err(_) => true,
                    },
                };
                if !included {
                    continue;
                }
                if out.len() >= MAX_AUDIT_ADVISORIES {
                    return Err(InstallFailure::Runtime(format!(
                        "audit response exceeds the {MAX_AUDIT_ADVISORIES}-advisory limit"
                    )));
                }
                out.push(Advisory {
                    id: id.clone(),
                    package: package.clone(),
                    version: version.clone(),
                    severity: severity.clone(),
                    title: title.clone(),
                    vulnerable_versions: vulnerable_versions.clone(),
                    patched_versions: String::new(),
                    url: url.clone(),
                });
            }
        }
    }
    if out.len() > MAX_AUDIT_ADVISORIES {
        return Err(InstallFailure::Runtime(format!(
            "audit response exceeds the {MAX_AUDIT_ADVISORIES}-advisory limit"
        )));
    }
    Ok(out)
}

fn audit_osv(
    options: &AuditOptions,
    client: &dyn AuditClient,
    npm_locked: &BTreeMap<String, BTreeSet<String>>,
    jsr_locked: &BTreeMap<String, BTreeSet<String>>,
) -> Result<Vec<Advisory>, InstallFailure> {
    let mut queries: Vec<(String, String, String)> = Vec::new(); // (ecosystem, name, version)
    for (name, versions) in npm_locked {
        for version in versions {
            queries.push(("npm".to_owned(), name.clone(), version.clone()));
        }
    }
    for (name, versions) in jsr_locked {
        for version in versions {
            queries.push(("JSR".to_owned(), name.clone(), version.clone()));
        }
    }
    // querybatch returns only minimal vulns (`id`, `modified`) plus an
    // optional `next_page_token`; severity/summary require a detail fetch.
    // Follow pagination (bounded), deduplicate IDs (bounded, fetched once).
    let mut ids_by_query: Vec<Vec<String>> = vec![Vec::new(); queries.len()];
    let mut unique_ids: Vec<String> = Vec::new();
    let mut seen_ids: BTreeSet<String> = BTreeSet::new();
    // Per-query pagination: each query object carries its own
    // `page_token`, and a subsequent page re-sends only the queries
    // whose result returned a non-empty `next_page_token`, each with
    // that token inside its query object (never at the batch root).
    let mut active: Vec<(usize, Option<String>)> =
        (0..queries.len()).map(|index| (index, None)).collect();
    let mut has_more_after_last_page = false;
    for page in 0..MAX_OSV_PAGES {
        let body = serde_json::json!({
            "queries": active.iter().map(|(index, token)| {
                let (ecosystem, name, version) = &queries[*index];
                let mut query = serde_json::json!({
                    "package": { "name": name, "ecosystem": ecosystem },
                    "version": version,
                });
                if let Some(token) = token {
                    query["page_token"] = serde_json::Value::String(token.clone());
                }
                query
            }).collect::<Vec<_>>(),
        });
        let value = audit_post(client, &options.osv_url, &body, true)?;
        let Some(results) = value.get("results").and_then(|v| v.as_array()) else {
            return Err(InstallFailure::Runtime(
                "invalid OSV response: missing `results`".to_owned(),
            ));
        };
        let mut next_active: Vec<(usize, Option<String>)> = Vec::new();
        for (position, result) in results.iter().enumerate() {
            let Some(&(index, _)) = active.get(position) else {
                continue;
            };
            if let Some(token) = result
                .get("next_page_token")
                .and_then(|v| v.as_str())
                .filter(|t| !t.is_empty())
            {
                next_active.push((index, Some(token.to_owned())));
            }
            let Some(vulns) = result.get("vulns").and_then(|v| v.as_array()) else {
                continue;
            };
            for vuln in vulns {
                let Some(id) = vuln.get("id").and_then(|v| v.as_str()) else {
                    continue;
                };
                if id.is_empty() || id == "." || id == ".." || id.len() > 128 {
                    continue;
                }
                if !ids_by_query[index].iter().any(|existing| existing == id) {
                    ids_by_query[index].push(id.to_owned());
                }
                if seen_ids.insert(id.to_owned()) {
                    unique_ids.push(id.to_owned());
                    if unique_ids.len() > MAX_OSV_UNIQUE_IDS {
                        return Err(InstallFailure::Runtime(format!(
                            "OSV audit returned more than the {MAX_OSV_UNIQUE_IDS}-vulnerability limit"
                        )));
                    }
                }
            }
        }
        has_more_after_last_page = !next_active.is_empty();
        if next_active.is_empty() {
            break;
        }
        if page + 1 == MAX_OSV_PAGES {
            has_more_after_last_page = true;
            break;
        }
        active = next_active;
    }
    if has_more_after_last_page {
        return Err(InstallFailure::Runtime(format!(
            "OSV audit pagination exceeds the {MAX_OSV_PAGES}-page limit"
        )));
    }
    // Fetch each unique vulnerability's detail once (unauthenticated GET).
    let vuln_base = osv_vuln_base(&options.osv_url)?;
    let mut detail_by_id: BTreeMap<String, (String, String, String)> = BTreeMap::new();
    for id in &unique_ids {
        if !id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
        {
            return Err(InstallFailure::Runtime(
                "invalid OSV vulnerability id in response".to_owned(),
            ));
        }
        let url = format!("{vuln_base}/{id}");
        let detail = audit_get_unauthenticated(client, &url)?;
        let text = |field: &str| {
            truncate_chars(
                detail
                    .get(field)
                    .and_then(|v| v.as_str())
                    .unwrap_or_default(),
                MAX_ADVISORY_FIELD_CHARS,
            )
        };
        let title = {
            let summary = text("summary");
            if summary.is_empty() {
                text("details")
            } else {
                summary
            }
        };
        let advisory_url = detail
            .get("references")
            .and_then(|v| v.as_array())
            .and_then(|refs| {
                refs.iter().find_map(|r| {
                    r.get("url")
                        .and_then(|v| v.as_str())
                        .map(|u| truncate_chars(u, MAX_ADVISORY_FIELD_CHARS))
                })
            })
            .unwrap_or_default();
        detail_by_id.insert(id.clone(), (osv_severity(&detail), title, advisory_url));
    }
    let mut out = Vec::new();
    for (index, (_, name, version)) in queries.iter().enumerate() {
        for id in &ids_by_query[index] {
            let Some((severity, title, advisory_url)) = detail_by_id.get(id) else {
                continue;
            };
            out.push(Advisory {
                id: id.clone(),
                package: name.clone(),
                version: version.clone(),
                severity: severity.clone(),
                title: title.clone(),
                vulnerable_versions: String::new(),
                patched_versions: String::new(),
                url: advisory_url.clone(),
            });
            if out.len() > MAX_AUDIT_ADVISORIES {
                return Err(InstallFailure::Runtime(format!(
                    "audit response exceeds the {MAX_AUDIT_ADVISORIES}-advisory limit"
                )));
            }
        }
    }
    Ok(out)
}

/// Derives the OSV vulnerability-detail base (`.../v1/vulns`) from a
/// querybatch URL such as `https://api.osv.dev/v1/querybatch`.
fn osv_vuln_base(querybatch_url: &str) -> Result<String, InstallFailure> {
    let parsed = url::Url::parse(querybatch_url)
        .map_err(|_| InstallFailure::Runtime("invalid OSV endpoint URL".to_owned()))?;
    let mut base = parsed.clone();
    base.set_query(None);
    base.set_fragment(None);
    let path = base.path().trim_end_matches('/').to_owned();
    let prefix = if let Some(stripped) = path.strip_suffix("/querybatch") {
        stripped.to_owned()
    } else if path.ends_with("/v1") {
        path.clone()
    } else {
        match path.rfind('/') {
            Some(at) if at > 0 => path[..at].to_owned(),
            _ => String::new(),
        }
    };
    base.set_path(&format!("{prefix}/vulns"));
    Ok(base.to_string().trim_end_matches('/').to_owned())
}

/// Extracts a normalized severity from one OSV vulnerability object:
/// `database_specific.severity` first, then a CVSS v3 vector score.
fn osv_severity(vuln: &serde_json::Value) -> String {
    if let Some(severity) = vuln
        .get("database_specific")
        .and_then(|v| v.get("severity"))
        .and_then(|v| v.as_str())
    {
        let normalized = normalize_severity(severity);
        if normalized != "unknown" {
            return normalized;
        }
    }
    if let Some(entries) = vuln.get("severity").and_then(|v| v.as_array()) {
        for entry in entries {
            let Some(vector) = entry.get("score").and_then(|v| v.as_str()) else {
                continue;
            };
            if let Some(severity) = cvss_base_severity(vector) {
                return severity;
            }
        }
    }
    "unknown".to_owned()
}

/// Computes the CVSS v3.1 base-score severity band for a vector such as
/// `CVSS:3.1/AV:N/AC:L/PR:N/UI:N/S:U/C:H/I:H/A:H`. Returns `None` for
/// malformed or unsupported (non-v3) vectors.
fn cvss_base_severity(vector: &str) -> Option<String> {
    let score = cvss_base_score(vector)?;
    Some(
        match score {
            s if s < 0.1 => "info",
            s if s < 4.0 => "low",
            s if s < 7.0 => "moderate",
            s if s < 9.0 => "high",
            _ => "critical",
        }
        .to_owned(),
    )
}

/// Computes the CVSS v3.1 base score (rounded up to one decimal place)
/// for a vector such as `CVSS:3.1/AV:N/AC:L/PR:N/UI:N/S:U/C:H/I:H/A:H`,
/// per the FIRST CVSS v3.1 specification: `I:L`/`A:L` weigh 0.22 (not
/// 0.56), a changed scope uses the `7.52 * (ISS - 0.029) - 3.25 *
/// (ISS - 0.02)^15` impact sub-score, and the S:C base score carries the
/// 1.08 multiplier. Returns `None` for malformed or non-v3 vectors.
fn cvss_base_score(vector: &str) -> Option<f64> {
    let mut metrics: BTreeMap<&str, &str> = BTreeMap::new();
    for (index, part) in vector.split('/').enumerate() {
        if index == 0 && part.starts_with("CVSS:") {
            if !matches!(part, "CVSS:3.0" | "CVSS:3.1") {
                return None;
            }
            continue;
        }
        let (key, value) = part.split_once(':')?;
        metrics.insert(key, value);
    }
    let value = |key: &str, table: &[(&str, f64)]| -> Option<f64> {
        let raw = metrics.get(key)?;
        table
            .iter()
            .find(|(name, _)| *name == *raw)
            .map(|(_, v)| *v)
    };
    let av = value("AV", &[("N", 0.85), ("A", 0.62), ("L", 0.55), ("P", 0.2)])?;
    let ac = value("AC", &[("L", 0.77), ("H", 0.44)])?;
    let ui = value("UI", &[("N", 0.85), ("R", 0.62)])?;
    let scope_changed = match metrics.get("S") {
        Some(&"U") => false,
        Some(&"C") => true,
        _ => return None,
    };
    let pr = if scope_changed {
        value("PR", &[("N", 0.85), ("L", 0.68), ("H", 0.5)])?
    } else {
        value("PR", &[("N", 0.85), ("L", 0.62), ("H", 0.27)])?
    };
    let conf = value("C", &[("N", 0.0), ("L", 0.22), ("H", 0.56)])?;
    let integ = value("I", &[("N", 0.0), ("L", 0.22), ("H", 0.56)])?;
    let avail = value("A", &[("N", 0.0), ("L", 0.22), ("H", 0.56)])?;
    let iss = 1.0 - (1.0 - conf) * (1.0 - integ) * (1.0 - avail);
    let impact = if scope_changed {
        7.52 * (iss - 0.029) - 3.25 * (iss - 0.02).powi(15)
    } else {
        6.42 * iss
    };
    if impact <= 0.0 {
        return Some(0.0);
    }
    let exploitability = 8.22 * av * ac * pr * ui;
    let base = if scope_changed {
        (1.08 * (impact + exploitability)).min(10.0)
    } else {
        (impact + exploitability).min(10.0)
    };
    // CVSS round-up to one decimal place (with an epsilon for float error).
    Some(((base * 100_000.0).ceil() / 100_000.0 * 10.0).ceil() / 10.0)
}

fn audit_text(
    advisories: &[Advisory],
    counts: &BTreeMap<String, usize>,
    failed: bool,
    level: AuditLevel,
    skipped_jsr_packages: usize,
) -> String {
    let mut out = format!(
        "{} vulnerabilities found (info: {}, low: {}, moderate: {}, high: {}, critical: {}{})\n",
        advisories.len(),
        counts.get("info").copied().unwrap_or(0),
        counts.get("low").copied().unwrap_or(0),
        counts.get("moderate").copied().unwrap_or(0),
        counts.get("high").copied().unwrap_or(0),
        counts.get("critical").copied().unwrap_or(0),
        match counts.get("unknown").copied().unwrap_or(0) {
            0 => String::new(),
            unknown => format!(", unknown: {unknown}"),
        },
    );
    if skipped_jsr_packages > 0 {
        out.push_str(&format!(
            "Note: {} JSR package(s) were not checked by the npm registry audit; \
             run with --source=osv to check JSR packages.\n",
            skipped_jsr_packages
        ));
    }
    if advisories.is_empty() {
        out.push_str("No vulnerabilities found.\n");
        return out;
    }
    out.push_str("Severity  Package  Version  ID  Title\n");
    for advisory in advisories {
        let version = sanitize_terminal_text(if advisory.version.is_empty() {
            "-"
        } else {
            advisory.version.as_str()
        });
        // Every field is untrusted advisory/registry data: strip terminal
        // escapes and bidi controls before printing.
        out.push_str(&format!(
            "{}  {}  {}  {}  {}\n",
            sanitize_terminal_text(&advisory.severity),
            sanitize_terminal_text(&advisory.package),
            version,
            sanitize_terminal_text(&advisory.id),
            sanitize_terminal_text(&advisory.title)
        ));
    }
    if failed {
        out.push_str(&format!(
            "Found vulnerabilities at or above the `{}` audit level.\n",
            level.as_str()
        ));
    }
    out
}

fn audit_json(
    advisories: &[Advisory],
    counts: &BTreeMap<String, usize>,
    failed: bool,
    skipped_jsr_packages: usize,
) -> String {
    let counts_value: serde_json::Map<String, serde_json::Value> = counts
        .iter()
        .map(|(name, count)| (name.clone(), serde_json::json!(count)))
        .collect();
    let value = serde_json::json!({
        "vulnerabilities": counts_value,
        "advisories": advisories.iter().map(|advisory| serde_json::json!({
            "id": advisory.id,
            "package": advisory.package,
            "version": advisory.version,
            "severity": advisory.severity,
            "title": advisory.title,
            "vulnerable_versions": advisory.vulnerable_versions,
            "patched_versions": advisory.patched_versions,
            "url": advisory.url,
        })).collect::<Vec<_>>(),
        "failed": failed,
        "skipped_jsr_packages": skipped_jsr_packages,
    });
    let mut text = serde_json::to_string_pretty(&value).unwrap_or_else(|_| "{}".to_owned());
    text.push('\n');
    text
}

// ---------------------------------------------------------------------------
// dedupe
// ---------------------------------------------------------------------------

/// Arguments for [`dedupe_project`].
pub struct DedupeOptions {
    /// Directory the command was run from.
    pub cwd: PathBuf,
    /// Explicit `--config` path.
    pub config: Option<PathBuf>,
    /// Resolve only from `vael.lock` and the CAS (lock-local collapse).
    pub offline: bool,
    /// Auto-install missing required `peerDependencies`.
    pub auto_install_peers: bool,
    /// Compute the fresh lockfile but do not write it.
    pub dry_run: bool,
    /// CAS root.
    pub cache_root: PathBuf,
}

impl Default for DedupeOptions {
    fn default() -> Self {
        Self {
            cwd: PathBuf::new(),
            config: None,
            offline: false,
            auto_install_peers: true,
            dry_run: false,
            cache_root: PathBuf::new(),
        }
    }
}

/// Result of [`dedupe_project`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DedupeReport {
    /// Report lines to print.
    pub stdout: String,
    /// Duplicate package versions eliminated (old excess minus new excess).
    pub removed_duplicates: usize,
}

/// Re-resolves the manifest declarations into a fresh lockfile so
/// compatible ranges collapse onto a single shared version, prunes
/// unreachable entries, and writes `vael.lock` unless `dry_run`.
///
/// Online, resolution starts from an empty lockfile and fetches through
/// `registry`/`jsr`/`github` into the CAS exactly like `install`. Offline,
/// the existing lockfile is collapsed in place only where every referencing
/// constraint is verified compatible: the highest locked version satisfying
/// every recorded specifier range (and every CAS-verified transitive range)
/// replaces the others; peer-contextualized entries are never collapsed.
/// The manifest is never modified.
pub fn dedupe_project<R: NpmRegistry + ?Sized, G: GithubPackageClient + ?Sized>(
    options: &DedupeOptions,
    registry: Option<&R>,
    jsr: Option<&dyn JsrRegistry>,
    github: Option<&G>,
) -> Result<DedupeReport, InstallFailure> {
    let inputs = load_inputs(options.cwd.clone(), options.config.clone())?;
    let cas = CasStore::new(&options.cache_root);
    let lock_dir = inputs.layout.lock_dir.clone();
    let lock_path = lock_dir.join(LOCKFILE_NAME);
    let (old_lock, lock_bytes) = read_lock_snapshot(&lock_path)?;
    let offline = options.offline;

    let mut fresh: Lockfile = if offline {
        let mut collapsed = old_lock.clone();
        collapse_duplicate_versions(&mut collapsed, &cas);
        collapsed
    } else {
        let mut fresh = Lockfile::new();
        let mut github_adds =
            install_github_imports(&inputs.github, &mut fresh, &cas, github, false, false)?;
        let mut requests = inputs.requests.clone();
        for add in &github_adds {
            for (name, range) in &add.npm_dependencies {
                let spec = crate::resolver::parse_dependency_spec(name, range)
                    .map_err(|err| InstallFailure::Runtime(err.to_string()))?;
                requests.push(NpmRootRequest {
                    name: spec.fetch_name,
                    constraint: spec.constraint,
                    optional: false,
                });
            }
        }
        if !requests.is_empty() {
            resolve_lock_requests(
                &requests,
                &mut fresh,
                &cas,
                registry,
                LockRequestOptions {
                    registry_origin: registry_origin_of(registry),
                    frozen_lockfile: false,
                    offline: false,
                    limits: NpmLimits::default(),
                    platform: &TargetPlatform::current(),
                    npmrc: None,
                    registry_origin_overridden: false,
                    audit: false,
                    auto_install_peers: options.auto_install_peers,
                    auto_peer_pins: BTreeMap::new(),
                    declared_peer_pins: BTreeMap::new(),
                },
            )
            .map_err(|err| map_resolve_error(err, false))?;
        }
        resolve_install_jsr(
            &inputs.jsr,
            jsr,
            &cas,
            &mut fresh,
            registry,
            false,
            false,
            options.auto_install_peers,
        )
        .map_err(|err| map_jsr_error(err, false))?;
        fill_github_npm_keys(&mut github_adds, &fresh)?;
        record_github_adds(&mut fresh, &github_adds)?;
        fresh
    };

    prune_lockfile(&mut fresh, &inputs.requests, &inputs.jsr, &inputs.github);
    fresh.version = LOCKFILE_VERSION_V2;
    let removed = duplicate_excess(&old_lock).saturating_sub(duplicate_excess(&fresh));
    let lock_json = fresh
        .to_json_pretty()
        .map_err(|err| InstallFailure::Runtime(err.to_string()))?;
    let lock_changes = Some(lock_json.as_bytes()) != lock_bytes.as_deref();
    if !options.dry_run && lock_changes {
        let rechecks = manifest_snapshots(&inputs);
        let _lock = acquire_project_lock(&options.cache_root, &lock_dir)?;
        crate::install::ensure_unchanged(&lock_path, lock_bytes.as_deref())?;
        for (path, expected) in &rechecks {
            crate::install::ensure_unchanged(path, expected.as_deref())?;
        }
        write_if_unchanged(&lock_path, lock_bytes.as_deref(), &lock_json)?;
    }
    let stdout = if options.dry_run {
        format!("dedupe (dry run): removed {removed} duplicate package version(s) (not written)\n")
    } else {
        format!("dedupe: removed {removed} duplicate package version(s)\n")
    };
    Ok(DedupeReport {
        stdout,
        removed_duplicates: removed,
    })
}

/// Total duplicate excess: `sum(max(0, distinct_versions(name) - 1))`.
fn duplicate_excess(lockfile: &Lockfile) -> usize {
    let mut versions: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for (key, pkg) in &lockfile.packages {
        if let Some((name, _)) = split_pkg_key(key) {
            versions
                .entry(name.to_owned())
                .or_default()
                .insert(pkg.version.clone());
        }
    }
    versions
        .values()
        .map(|set| set.len().saturating_sub(1))
        .sum()
}

/// Offline collapse: for each npm name with several locked versions, pick
/// the highest locked version satisfying every recorded specifier range
/// for that name and remap every specifier/dependency edge to it.
///
/// Conservative by construction: a name is not collapsed at all when any
/// locked key is peer-contextualized (`name@version~ctx`), when a
/// JSR/GitHub package has an npm edge to a replaced key (its range is not
/// verifiable from the lockfile alone), or when a transitive npm edge's
/// range cannot be verified from the parent package's CAS-verified
/// `package.json`. Only rewrites whose every referencing constraint --
/// root specifiers and transitive dependency ranges alike -- accepts the
/// target version are applied.
fn collapse_duplicate_versions(lockfile: &mut Lockfile, cas: &CasStore) {
    // name -> distinct locked versions
    let mut by_name: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut has_peer_ctx: BTreeSet<String> = BTreeSet::new();
    for (key, pkg) in &lockfile.packages {
        if let Some((name, _)) = split_pkg_key(key) {
            by_name
                .entry(name.to_owned())
                .or_default()
                .insert(pkg.version.clone());
            if key.contains('~') {
                has_peer_ctx.insert(name.to_owned());
            }
        }
    }
    for (name, versions) in &by_name {
        if versions.len() < 2 || has_peer_ctx.contains(name) {
            continue;
        }
        // Every recorded root range for this name must accept the target.
        let mut ranges: Vec<VersionConstraint> = Vec::new();
        let mut has_dist_tag = false;
        for spec_key in lockfile.specifiers.keys() {
            let Some((spec_name, range_text)) = split_pkg_key(spec_key) else {
                continue;
            };
            if spec_name != name {
                continue;
            }
            match VersionConstraint::parse(range_text) {
                Ok(constraint @ VersionConstraint::Range(_)) => ranges.push(constraint),
                Ok(VersionConstraint::DistTag(_)) => has_dist_tag = true,
                Err(_) => has_dist_tag = true,
            }
        }
        if has_dist_tag || ranges.is_empty() {
            continue;
        }
        let empty_tags: BTreeMap<String, String> = BTreeMap::new();
        let mut sorted: Vec<&String> = versions.iter().collect();
        sorted.sort_by(|a, b| {
            NpmVersion::parse(a)
                .ok()
                .cmp(&NpmVersion::parse(b).ok())
                .then_with(|| a.cmp(b))
        });
        let target = sorted.iter().rev().find(|candidate| {
            let Ok(version) = NpmVersion::parse(candidate) else {
                return false;
            };
            ranges.iter().all(|range| match range {
                VersionConstraint::Range(inner) => {
                    inner.matches_with_dist_tags(&version, &empty_tags)
                }
                VersionConstraint::DistTag(_) => false,
            })
        });
        let Some(target) = target else {
            continue;
        };
        let target_key = format!("{name}@{target}");
        let target_key = if lockfile.packages.contains_key(&target_key) {
            target_key
        } else {
            match lockfile
                .packages
                .keys()
                .filter(|key| {
                    split_pkg_key(key).is_some_and(|(n, v)| n == name.as_str() && v == *target)
                })
                .min()
                .cloned()
            {
                Some(key) => key,
                None => continue,
            }
        };
        if target_key.contains('~') {
            continue;
        }
        let replaced: BTreeSet<String> = lockfile
            .packages
            .keys()
            .filter(|key| {
                split_pkg_key(key).is_some_and(|(n, _)| n == name.as_str()) && **key != target_key
            })
            .cloned()
            .collect();
        if replaced.is_empty() {
            continue;
        }
        // Every transitive referencing constraint must be verified against
        // the target before any edge is rewritten.
        if !transitive_edges_verified(lockfile, cas, name, target, &target_key, &replaced) {
            continue;
        }
        for target_value in lockfile.specifiers.values_mut() {
            if replaced.contains(target_value.as_str()) {
                *target_value = target_key.clone();
            }
        }
        for pkg in lockfile.packages.values_mut() {
            for dep_target in pkg.dependencies.values_mut() {
                if replaced.contains(dep_target.as_str()) {
                    *dep_target = target_key.clone();
                }
            }
        }
        for section_deps in lockfile
            .jsr
            .packages
            .values_mut()
            .map(|pkg| &mut pkg.dependencies.npm)
            .chain(
                lockfile
                    .github
                    .packages
                    .values_mut()
                    .map(|pkg| &mut pkg.dependencies.npm),
            )
        {
            for dep_target in section_deps.values_mut() {
                if replaced.contains(dep_target.as_str()) {
                    *dep_target = target_key.clone();
                }
            }
        }
        lockfile.packages.retain(|key, _| !replaced.contains(key));
    }
}

/// Verifies every transitive edge into `replaced` for `name`: JSR/GitHub
/// edges make the name unverifiable (their ranges are not in the lockfile),
/// and each npm parent edge's declared range -- read from the parent's
/// CAS-verified `package.json` -- must accept `target`. A parent keyed with
/// a peer context (`~ctx`) also makes the name unverifiable, since
/// rewiring its edge to the plain target key would drop that context.
fn transitive_edges_verified(
    lockfile: &Lockfile,
    cas: &CasStore,
    _name: &str,
    target: &str,
    _target_key: &str,
    replaced: &BTreeSet<String>,
) -> bool {
    for pkg in lockfile.jsr.packages.values() {
        if pkg
            .dependencies
            .npm
            .values()
            .any(|key| replaced.contains(key))
        {
            return false;
        }
    }
    for pkg in lockfile.github.packages.values() {
        if pkg
            .dependencies
            .npm
            .values()
            .any(|key| replaced.contains(key))
        {
            return false;
        }
    }
    let Ok(target_version) = NpmVersion::parse(target) else {
        return false;
    };
    for (parent_key, pkg) in &lockfile.packages {
        for (dep_name, dep_key) in &pkg.dependencies {
            if !replaced.contains(dep_key) {
                continue;
            }
            if parent_key.contains('~') {
                return false;
            }
            match parent_dependency_range(cas, pkg, dep_name) {
                Some(VersionConstraint::Range(range)) => {
                    let empty_tags: BTreeMap<String, String> = BTreeMap::new();
                    if !range.matches_with_dist_tags(&target_version, &empty_tags) {
                        return false;
                    }
                }
                _ => return false,
            }
        }
    }
    true
}

/// Reads the range `parent` declares for `dep_name` from its CAS-verified
/// `package.json` (`dependencies`/`optionalDependencies` only; a peer-only
/// edge is not rewritten offline). Returns `None` when the parent's tree
/// or manifest cannot be verified from the CAS.
fn parent_dependency_range(
    cas: &CasStore,
    parent: &crate::lockfile::LockedPackage,
    dep_name: &str,
) -> Option<VersionConstraint> {
    let tree_sha256 = parent.tree_sha256.as_deref()?;
    let origin = url::Url::parse(&parent.tarball_url).ok()?;
    let registry_origin = origin.origin().ascii_serialization();
    let tree = crate::tarball::PackageTree::load_verified(
        cas.cache_root(),
        &registry_origin,
        &parent.integrity,
        Some(tree_sha256),
    )
    .ok()??;
    let entry = tree.get_file("package.json")?;
    let bytes = cas.read_verified(&entry.sha256, entry.size).ok()?;
    let text = std::str::from_utf8(&bytes).ok()?;
    let manifest = crate::package_json::PackageJson::parse_str(text).ok()?;
    let range_text = manifest
        .dependencies
        .get(dep_name)
        .or_else(|| manifest.optional_dependencies.get(dep_name))?;
    let spec = crate::resolver::parse_dependency_spec(dep_name, range_text).ok()?;
    Some(spec.constraint)
}

// ---------------------------------------------------------------------------
// prune
// ---------------------------------------------------------------------------

/// Arguments for [`prune_project`].
pub struct PruneOptions {
    /// Directory the command was run from.
    pub cwd: PathBuf,
    /// Explicit `--config` path.
    pub config: Option<PathBuf>,
    /// Report the count without writing `vael.lock`.
    pub dry_run: bool,
    /// CAS root.
    pub cache_root: PathBuf,
}

impl Default for PruneOptions {
    fn default() -> Self {
        Self {
            cwd: PathBuf::new(),
            config: None,
            dry_run: false,
            cache_root: PathBuf::new(),
        }
    }
}

/// Result of [`prune_project`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PruneReport {
    /// Report lines to print.
    pub stdout: String,
    /// Lockfile package entries removed (npm + JSR + GitHub sections).
    pub pruned: usize,
}

/// Prunes orphaned/unreferenced entries from `vael.lock` based on the
/// current manifest declarations, reusing the reachability walk from
/// `remove` — without editing the manifest and without any network or
/// CAS access. Writes `vael.lock` unless `dry_run`.
pub fn prune_project(options: &PruneOptions) -> Result<PruneReport, InstallFailure> {
    let inputs = load_inputs(options.cwd.clone(), options.config.clone())?;
    let lock_dir = inputs.layout.lock_dir.clone();
    let lock_path = lock_dir.join(LOCKFILE_NAME);
    let (mut lockfile, lock_bytes) = read_lock_snapshot(&lock_path)?;
    let before =
        lockfile.packages.len() + lockfile.jsr.packages.len() + lockfile.github.packages.len();
    prune_lockfile(&mut lockfile, &inputs.requests, &inputs.jsr, &inputs.github);
    let after =
        lockfile.packages.len() + lockfile.jsr.packages.len() + lockfile.github.packages.len();
    let pruned = before - after;
    lockfile.version = LOCKFILE_VERSION_V2;
    let lock_json = lockfile
        .to_json_pretty()
        .map_err(|err| InstallFailure::Runtime(err.to_string()))?;
    let lock_changes = Some(lock_json.as_bytes()) != lock_bytes.as_deref();
    // An absent lockfile with nothing to prune stays absent.
    let should_write = lock_changes && !(lock_bytes.is_none() && pruned == 0);
    if !options.dry_run && should_write {
        let rechecks = manifest_snapshots(&inputs);
        let _lock = acquire_project_lock(&options.cache_root, &lock_dir)?;
        crate::install::ensure_unchanged(&lock_path, lock_bytes.as_deref())?;
        for (path, expected) in &rechecks {
            crate::install::ensure_unchanged(path, expected.as_deref())?;
        }
        write_if_unchanged(&lock_path, lock_bytes.as_deref(), &lock_json)?;
    }
    let stdout = if options.dry_run {
        format!("prune (dry run): pruned {pruned} lockfile entries (not written)\n")
    } else {
        format!("pruned {pruned} lockfile entries\n")
    };
    Ok(PruneReport { stdout, pruned })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_strips_esc_csi_osc_and_bidi_controls() {
        // ESC [ ... m (ANSI), ESC ] ... BEL (OSC), single-byte C1 CSI,
        // C0 controls, DEL, and bidi overrides/isolates/marks.
        let dirty = "ok\u{1b}[31mred\u{1b}]8;;http://evil\u{07}\u{9b}31m\
                     \u{80}\u{7f}\n\r\t\u{202e}dlro\u{2066}x\u{2069}\
                     \u{200e}\u{200f}\u{061c}end";
        let clean = sanitize_terminal_text(dirty);
        assert_eq!(
            clean,
            "ok[31mred]8;;http://evil31mdlro xend"
                .replace(' ', "")
                .as_str()
        );
        assert!(
            !clean
                .chars()
                .any(|c| (c as u32) < 0x20 || (0x80..=0x9f).contains(&(c as u32)))
        );
    }

    #[test]
    fn audit_text_and_outdated_table_sanitize_untrusted_fields() {
        let advisory = Advisory {
            id: "GHSA\u{1b}[31m-x".to_owned(),
            package: "pkg\u{202e}".to_owned(),
            version: "1.0.0\u{9b}0m".to_owned(),
            severity: "high\u{1b}[0m".to_owned(),
            title: "bad\u{1b}]0;title\u{07}".to_owned(),
            vulnerable_versions: String::new(),
            patched_versions: String::new(),
            url: String::new(),
        };
        let text = audit_text(
            std::slice::from_ref(&advisory),
            &BTreeMap::from([("high\u{1b}[0m".to_owned(), 1)]),
            false,
            AuditLevel::Low,
            0,
        );
        assert!(!text.contains('\u{1b}'), "{text:?}");
        assert!(!text.contains('\u{202e}'), "{text:?}");
        assert!(!text.contains('\u{9b}'), "{text:?}");

        let row = OutdatedEntry {
            name: "pkg\u{1b}[31m".to_owned(),
            current: Some("1.0.0\u{202e}".to_owned()),
            wanted: "2.0.0\u{9b}".to_owned(),
            latest: "3.0.0\ninjected".to_owned(),
            registry: "https://example.test\u{1b}".to_owned(),
        };
        let table = outdated_table(std::slice::from_ref(&row));
        assert!(!table.contains('\u{1b}'), "{table:?}");
        assert!(!table.contains('\u{202e}'), "{table:?}");
        assert!(!table.contains('\u{9b}'), "{table:?}");
        assert!(
            !table.contains("injected\n") || table.matches('\n').count() == 2,
            "{table:?}"
        );
    }

    #[test]
    fn cvss_v31_published_boundary_vectors() {
        // Published FIRST CVSS v3.1 calculator vectors (S:U and S:C).
        let cases: &[(&str, f64)] = &[
            ("CVSS:3.1/AV:N/AC:L/PR:N/UI:N/S:U/C:H/I:H/A:H", 9.8),
            ("CVSS:3.1/AV:N/AC:L/PR:N/UI:N/S:C/C:H/I:H/A:H", 10.0),
            ("CVSS:3.1/AV:N/AC:L/PR:N/UI:N/S:U/C:H/I:N/A:N", 7.5),
            ("CVSS:3.1/AV:N/AC:L/PR:N/UI:N/S:U/C:N/I:N/A:N", 0.0),
            ("CVSS:3.1/AV:N/AC:L/PR:N/UI:R/S:C/C:L/I:L/A:N", 6.1),
        ];
        for (vector, expected) in cases {
            let score = cvss_base_score(vector).unwrap_or_else(|| panic!("{vector}"));
            assert!(
                (score - expected).abs() < 0.051,
                "{vector}: {score} != {expected}"
            );
        }
    }

    #[test]
    fn cvss_v31_low_integrity_and_availability_weigh_0_22() {
        // I:L / A:L are 0.22 (not 0.56): a lone low integrity impact at
        // S:U scores 5.3, and the S:C twin carries the 1.08 multiplier.
        let su = cvss_base_score("CVSS:3.1/AV:N/AC:L/PR:N/UI:N/S:U/C:N/I:L/A:N").expect("S:U I:L");
        assert!((su - 5.3).abs() < 0.051, "S:U I:L = {su}");
        let sa = cvss_base_score("CVSS:3.1/AV:N/AC:L/PR:N/UI:N/S:U/C:N/I:N/A:L").expect("S:U A:L");
        assert!((sa - 5.3).abs() < 0.051, "S:U A:L = {sa}");
        let sc = cvss_base_score("CVSS:3.1/AV:N/AC:L/PR:N/UI:N/S:C/C:N/I:L/A:N").expect("S:C I:L");
        assert!((sc - 5.8).abs() < 0.051, "S:C I:L = {sc}");
        assert_eq!(
            cvss_base_severity("CVSS:3.1/AV:N/AC:L/PR:N/UI:N/S:U/C:H/I:H/A:H").as_deref(),
            Some("critical")
        );
        assert_eq!(
            cvss_base_severity("CVSS:3.1/AV:N/AC:L/PR:N/UI:N/S:U/C:N/I:L/A:N").as_deref(),
            Some("moderate")
        );
    }

    #[test]
    fn unknown_severity_fails_at_low_and_below_but_not_above() {
        let advisory = Advisory {
            id: "X-1".to_owned(),
            package: "pkg".to_owned(),
            version: "1.0.0".to_owned(),
            severity: "unknown".to_owned(),
            title: String::new(),
            vulnerable_versions: String::new(),
            patched_versions: String::new(),
            url: String::new(),
        };
        for level in [AuditLevel::Info, AuditLevel::Low] {
            let report = audit_report(
                &AuditOptions {
                    level,
                    ..Default::default()
                },
                vec![advisory.clone()],
                0,
            );
            assert!(report.meets_threshold(), "{level:?} must fail on unknown");
        }
        let report = audit_report(
            &AuditOptions {
                level: AuditLevel::Moderate,
                ..Default::default()
            },
            vec![advisory],
            0,
        );
        assert!(!report.meets_threshold());
    }

    #[test]
    fn truncate_chars_bounds_untrusted_fields() {
        let long = "x".repeat(600);
        assert_eq!(
            truncate_chars(&long, MAX_ADVISORY_FIELD_CHARS)
                .chars()
                .count(),
            512
        );
        let multibyte = "\u{00e9}".repeat(600);
        assert_eq!(
            truncate_chars(&multibyte, MAX_ADVISORY_FIELD_CHARS)
                .chars()
                .count(),
            512
        );
    }
}

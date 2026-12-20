//! Permission authorizer seam for `vael:exec` process spawning.
//!
//! Engines install an implementation backed by their `PermissionGate`
//! whenever the runtime is not on the sealed unrestricted fast path.
//! The `*_with_authorizer` entrypoints in this module check the plan
//! *before* any OS process is created and sanitize the inherited
//! environment so variables the authorizer does not permit are never
//! leaked to the child. Denials return the canonical `domain:verb`
//! name only — never target values.

use std::path::{Path, PathBuf};

use crate::exec::error::ExecError;
use crate::exec::types::CommandSpec;

/// Resolved spawn plan handed to an [`ExecPermissionAuthorizer`].
#[derive(Clone, Debug)]
pub struct ExecSpawnPlan {
    /// Program spelling as supplied by the caller.
    pub program: String,
    /// Resolved absolute executable path, when resolution succeeded.
    pub resolved: Option<PathBuf>,
    /// Number of literal arguments.
    pub argc: u32,
    /// Child working directory, when configured.
    pub cwd: Option<PathBuf>,
    /// Whether a shell interpreter would interpret the command.
    pub shell: bool,
    /// Whether the child inherits ambient environment variables.
    pub inherited_env: bool,
}

/// Synchronous permission hook for process execution.
///
/// Implementations must return the canonical verb name (for example
/// `"run:spawn"`, `"run:shell"`, `"run:kill"`, `"fs:read"`,
/// `"fs:write"`) inside the error string on denial; the value is
/// surfaced as [`ExecError::PolicyDenied`]'s permission field and is
/// never augmented with target values.
pub trait ExecPermissionAuthorizer: Send + Sync {
    /// Authorizes one spawn plan before any process is created.
    ///
    /// # Errors
    ///
    /// Returns the denied `domain:verb` name when the spawn must not
    /// proceed.
    fn authorize_spawn(&self, plan: &ExecSpawnPlan) -> Result<(), String>;

    /// Authorizes one guest-requested signal delivery to a child.
    ///
    /// # Errors
    ///
    /// Returns the denied verb name (normally `"run:kill"`) when the
    /// signal must not be delivered. Mandatory cleanup (timeout
    /// escalation, dispose) does not call this hook.
    fn authorize_kill(&self, pid: u32, signal: &str) -> Result<(), String>;

    /// Authorizes one advisory lock-file acquisition.
    ///
    /// `needs_write` is true when the lock opens the target read-write
    /// (creating it, or holding an exclusive lock), so such locks
    /// require `fs:write` even when no file is created.
    ///
    /// # Errors
    ///
    /// Returns the denied verb name (normally `"fs:write"`) when the
    /// lock must not be taken.
    fn authorize_lock(&self, path: &Path, needs_write: bool) -> Result<(), String>;

    /// Whether ambient variable `key` may be inherited by a child.
    ///
    /// Explicitly supplied guest environment entries are guest data
    /// and are not filtered through this hook.
    fn inherit_env_allowed(&self, key: &str) -> bool {
        let _ = key;
        true
    }
}

fn policy_denied(verb: String) -> ExecError {
    // Authorizers return canonical verb names; bound the string so a
    // misbehaving hook cannot smuggle arbitrary text into diagnostics.
    let permission: &'static str = match verb.as_str() {
        "run:spawn" => "run:spawn",
        "run:shell" => "run:shell",
        "run:kill" => "run:kill",
        "run:worker" => "run:worker",
        "fs:read" => "fs:read",
        "fs:write" => "fs:write",
        "fs:remove" => "fs:remove",
        "env:read" => "env:read",
        _ => "run:spawn",
    };
    ExecError::PolicyDenied { permission }
}

/// Resolves the program for the authorization plan using the exact
/// same rule the spawner uses (`process::resolve_program_for_spawn`)
/// against the spec's final filtered environment and cwd, so the
/// authorized executable can never diverge from the executed one.
/// The result is canonicalized for selector matching; the spawner
/// executes the recorded resolved path verbatim.
pub(crate) fn resolved_program_for_plan(spec: &CommandSpec) -> Option<PathBuf> {
    let resolved = crate::exec::process::resolve_program_for_spawn(spec).ok()?;
    Some(canonical_or_lexical(resolved))
}

fn canonical_or_lexical(path: PathBuf) -> PathBuf {
    if let Ok(canonical) = std::fs::canonicalize(&path) {
        // Strip Windows verbatim prefixes so selectors match the
        // ordinary absolute spelling policies are written with.
        let text = canonical.to_string_lossy();
        for (verbatim, unc) in [(r"\\?\UNC\", r"\\"), ("//?/UNC/", "//")] {
            if let Some(rest) = text.strip_prefix(verbatim) {
                return PathBuf::from(format!("{unc}{rest}"));
            }
        }
        for verbatim in [r"\\?\", "//?/"] {
            if let Some(rest) = text.strip_prefix(verbatim) {
                if rest.len() >= 3
                    && rest.as_bytes()[0].is_ascii_alphabetic()
                    && rest.as_bytes()[1] == b':'
                    && matches!(rest.as_bytes()[2], b'\\' | b'/')
                {
                    return PathBuf::from(rest);
                }
                return canonical;
            }
        }
        return canonical;
    }
    path
}

/// Builds the spawn plan for `spec`.
#[must_use]
pub fn spawn_plan(spec: &CommandSpec, shell: bool) -> ExecSpawnPlan {
    ExecSpawnPlan {
        program: spec.program().to_owned(),
        resolved: resolved_program_for_plan(spec),
        argc: u32::try_from(spec.get_args().len()).unwrap_or(u32::MAX),
        cwd: spec.get_cwd().map(Path::to_path_buf),
        shell,
        inherited_env: !spec.is_env_cleared(),
    }
}

/// Checks `auth` against `spec` and returns a sanitized copy whose
/// inherited environment contains only permitted variables. Explicit
/// guest `env`/`env_remove` operations are preserved untouched.
///
/// Resolution is single-pass: the inherited environment is filtered
/// FIRST, the program is resolved once against that final environment
/// and the spec cwd, that exact resolved path is authorized, and the
/// resolved path is recorded on the returned spec so the spawner
/// executes precisely the authorized executable. Re-authorizing a
/// spec that already carries an absolute pinned `resolved_program`
/// preserves that pin: the same exact file is authorized and
/// executed, never a fresh re-resolution.
///
/// # Errors
///
/// Returns [`ExecError::PolicyDenied`] when the authorizer denies the
/// spawn.
pub fn authorize_spec(
    spec: &CommandSpec,
    auth: &dyn ExecPermissionAuthorizer,
) -> Result<CommandSpec, ExecError> {
    authorize_spec_with_shell(spec, auth, false)
}

/// Like [`authorize_spec`], but authorizes the plan as a shell
/// invocation (`run:shell` in addition to `run:spawn`) — used for
/// prepared `vael:exec/<runner>` interpreter commands.
pub fn authorize_spec_with_shell(
    spec: &CommandSpec,
    auth: &dyn ExecPermissionAuthorizer,
    shell: bool,
) -> Result<CommandSpec, ExecError> {
    // Preserve an already-pinned absolute `resolved_program` across
    // re-authorization (e.g. the runner's worker-thread re-check of
    // the already-authorized `exact` spec): the plan must authorize
    // that exact file again, never a freshly re-resolved one that a
    // PATH/cwd swap could have diverted. A relative pin (or none) is
    // dropped and re-resolved below against the effective child cwd.
    let pinned = spec
        .resolved_program()
        .filter(|path| path.is_absolute())
        .map(Path::to_path_buf);
    let filtered = spec
        .clone()
        .with_resolved_program(pinned)
        .with_filtered_inherited_env(|key| auth.inherit_env_allowed(key));
    // Single-pass resolution: resolve the program ONCE against the
    // final filtered environment and the effective child cwd
    // (`spec.cwd` if set, otherwise the host cwd — see
    // `resolve_program_for_spawn`, which absolutizes relative
    // path-like spellings such as `./tool` against that cwd). The
    // plan carries the canonicalized form of that exact result for
    // selector matching, and that same (non-canonical) result is
    // recorded on the returned spec so the spawner executes
    // precisely the authorized executable (argv0 keeps the requested
    // spelling for symlink shims; `build_command` canonicalizes it
    // for `execve` exactly as before). Propagate a resolution
    // failure instead of recording `None`, which would silently
    // trigger a fresh resolution at spawn time.
    let resolved = crate::exec::process::resolve_program_for_spawn(&filtered);
    let plan = ExecSpawnPlan {
        program: filtered.program().to_owned(),
        resolved: resolved
            .as_ref()
            .ok()
            .map(|path| canonical_or_lexical(path.clone())),
        argc: u32::try_from(filtered.get_args().len()).unwrap_or(u32::MAX),
        cwd: filtered.get_cwd().map(Path::to_path_buf),
        shell,
        inherited_env: !filtered.is_env_cleared(),
    };
    auth.authorize_spawn(&plan).map_err(policy_denied)?;
    let spawn_resolved = resolved?;
    Ok(filtered.with_resolved_program(Some(spawn_resolved)))
}

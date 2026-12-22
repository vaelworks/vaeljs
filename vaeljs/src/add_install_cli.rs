//! `add` and `install` argument parsing and dispatch for `vjs`.
//!
//! The npm orchestrator lives in `vaeljs-npm`. This module only parses argv,
//! builds the registry client, and prints. Production fetches use
//! `RemoteNpmRegistry::with_client_and_npmrc` and the HTTPS-only `RemoteClient`.
//! `VAELJS_ALLOW_REMOTE` is ignored: network is allowed unless `--offline` or
//! `--frozen-lockfile` is set.

#![forbid(unsafe_code)]

#[cfg(feature = "npm")]
use std::ffi::OsString;
#[cfg(feature = "npm")]
use std::path::PathBuf;
#[cfg(feature = "npm")]
use std::process::ExitCode;

#[cfg(feature = "npm")]
use crate::ConfigChoice;
#[cfg(feature = "npm")]
use crate::EXIT_RUNTIME_FAILURE;
#[cfg(feature = "npm")]
use crate::NpmFlags;
#[cfg(feature = "npm")]
use crate::startup_failure;

pub(crate) fn is_lifecycle_switch(arg: &std::ffi::OsStr) -> bool {
    let name = arg.as_encoded_bytes().split(|byte| *byte == b'=').next();
    matches!(
        name,
        Some(b"--allow-scripts" | b"--deny-lifecycle-scripts" | b"--script-key")
    )
}

pub(crate) const LIFECYCLE_POSITION: &str =
    "lifecycle policy options are only accepted after `add` or `install` and before `--`";

/// Parsed `add` arguments.
#[cfg(feature = "npm")]
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct AddArgs {
    pub policy: vaeljs_npm::LifecyclePolicy,
    /// Manifest selection. `--no-config` is rejected.
    pub config: ConfigChoice,
    /// Resolve only from `vael.lock` and the CAS.
    pub offline: bool,
    /// Auto-install missing required peers (`--no-peer` sets `false`).
    pub auto_install_peers: bool,
    /// Write `package.json` `devDependencies`.
    pub dev: bool,
    /// Import-map key override.
    pub name: Option<String>,
    /// Package name used only when creating `vael.jsonc`.
    pub package_name: Option<String>,
    /// Package specifiers, in order.
    pub specifiers: Vec<String>,
}

/// Parsed `install` arguments. Positionals are rejected before this is built.
#[cfg(feature = "npm")]
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct InstallArgs {
    pub policy: vaeljs_npm::LifecyclePolicy,
    /// Manifest selection.
    pub config: ConfigChoice,
    /// Do not use the network and do not write `vael.lock`.
    pub offline: bool,
    /// Refuse missing pins and do not write `vael.lock`.
    pub frozen_lockfile: bool,
    /// Auto-install missing required peers (`--no-peer` sets `false`).
    pub auto_install_peers: bool,
}

/// Parsed `remove` arguments.
#[cfg(feature = "npm")]
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct RemoveArgs {
    /// Manifest selection. `--no-config` is rejected.
    pub config: ConfigChoice,
    /// Resolve only from `vael.lock` and the CAS.
    pub offline: bool,
    /// Auto-install missing required peers (`--no-peer` sets `false`).
    pub auto_install_peers: bool,
    /// Package names or specifiers to remove, in order.
    pub packages: Vec<String>,
}

/// Parsed `outdated` arguments.
#[cfg(feature = "npm")]
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct OutdatedArgs {
    /// Manifest selection. `--no-config` is rejected.
    pub config: ConfigChoice,
    /// Print a JSON array instead of the table.
    pub json: bool,
    /// Use only `vael.lock` and the cache.
    pub offline: bool,
}

/// Parsed `audit` arguments.
#[cfg(feature = "npm")]
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct AuditArgs {
    /// Manifest selection. `--no-config` is rejected.
    pub config: ConfigChoice,
    /// Print JSON instead of the text summary.
    pub json: bool,
    /// Minimum severity that fails the command.
    pub level: vaeljs_npm::AuditLevel,
    /// Advisory source.
    pub source: vaeljs_npm::AuditSource,
}

/// Parsed `dedupe` arguments.
#[cfg(feature = "npm")]
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct DedupeArgs {
    /// Manifest selection. `--no-config` is rejected.
    pub config: ConfigChoice,
    /// Resolve only from `vael.lock` and the CAS.
    pub offline: bool,
    /// Auto-install missing required peers (`--no-peer` sets `false`).
    pub auto_install_peers: bool,
    /// Do not write `vael.lock`.
    pub dry_run: bool,
}

/// Parsed `prune` arguments.
#[cfg(feature = "npm")]
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct PruneArgs {
    /// Manifest selection. `--no-config` is rejected.
    pub config: ConfigChoice,
    /// Do not write `vael.lock`.
    pub dry_run: bool,
}

/// Parsed `link` arguments.
#[cfg(feature = "npm")]
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct LinkArgs {
    /// Manifest selection. `--no-config` is rejected.
    pub config: ConfigChoice,
    /// Package names to link into the project, in order. Empty registers
    /// the package in the working directory globally.
    pub packages: Vec<String>,
}

/// Parsed `unlink` arguments.
#[cfg(feature = "npm")]
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct UnlinkArgs {
    /// Manifest selection. `--no-config` is rejected.
    pub config: ConfigChoice,
    /// Package names to unlink from the project, in order. Empty
    /// unregisters the package in the working directory globally.
    pub packages: Vec<String>,
}

/// Returns the rejection message for a flag shared-rejected on the
/// package-maintenance subcommands, or `None` when `value` is not one.
#[cfg(feature = "npm")]
fn maintain_rejected_flag(value: &str, cmd: &str) -> Option<String> {
    if value == "--no-config" {
        Some(format!("`{cmd}` requires a manifest target"))
    } else if value == "--no-npm" {
        Some(format!("`{cmd}` cannot be combined with `--no-npm`"))
    } else if value == "--allow-native" || value.starts_with("--allow-native=") {
        Some(format!("`{cmd}` does not accept `--allow-native`"))
    } else if value == "--node-globals" || value == "--no-node-globals" {
        Some(format!(
            "`{cmd}` does not accept `--node-globals` or `--no-node-globals`"
        ))
    } else if value == "--frozen-lockfile" {
        Some(format!(
            "`{cmd}` does not accept --frozen-lockfile; it is only valid on install"
        ))
    } else if crate::is_permission_flag(value) {
        Some(format!(
            "`{cmd}` does not accept runtime permission flags (`--only-explicit`, `--allow-*`, `--deny-*`, `--policy`)"
        ))
    } else {
        None
    }
}

/// Pre-subcommand rejections shared by the maintenance commands.
#[cfg(feature = "npm")]
fn maintain_prefix_reject(cmd: &str, config: &ConfigChoice, npm: NpmFlags) -> Result<(), String> {
    if npm.frozen_lockfile {
        return Err(format!(
            "`{cmd}` does not accept --frozen-lockfile; it is only valid on install"
        ));
    }
    if matches!(config, ConfigChoice::Disabled) {
        return Err(format!("`{cmd}` requires a manifest target"));
    }
    if !npm.enabled {
        return Err(format!("`{cmd}` cannot be combined with `--no-npm`"));
    }
    if npm.allow_native {
        return Err(format!("`{cmd}` does not accept `--allow-native`"));
    }
    Ok(())
}

/// Flags that may appear before the `add` subcommand.
#[derive(Default)]
pub(crate) struct AddPrefix {
    /// `--dev` / `-D` seen before the subcommand.
    pub dev: bool,
    /// `--name` seen before the subcommand.
    pub name: Option<String>,
    /// `--package-name` seen before the subcommand.
    pub package_name: Option<String>,
}

impl AddPrefix {
    pub(crate) fn is_set(&self) -> bool {
        self.dev || self.name.is_some() || self.package_name.is_some()
    }
}

/// Help text for `add -h` / `add --help`.
pub(crate) fn add_help(prog_name: &str) -> String {
    format!(
        "\
{prog_name} add
Add packages to the manifest and pin them in vael.lock.

Usage:
  {prog_name} add [options] <specifier>...

Options:
  --config <path>      edit vaeljs.jsonc, vaeljs.json, vael.jsonc, vael.json, or package.json
  --name <key>         import-map key (vaeljs.jsonc, vaeljs.json, vael.jsonc, or vael.json)
  --package-name <n>   package name when creating vael.jsonc
  --dev, -D            write package.json devDependencies
  --offline            use only vael.lock and the cache
  --no-peer            do not auto-install missing peer dependencies
  --deny-lifecycle-scripts   reject any dependency declaring lifecycle hooks
  --allow-scripts[=LIST]    require signed authorization; execution unavailable
  --script-key=<hex>        Ed25519 public key (required with allow)
  -h, --help           show this help

A bare name (`is-number`, `pkg@1.2.3`, `@scope/pkg@^2`) is an `npm:` package.
`jsr:` is pinned in vael.lock. `github:` and `gh:` install public packages.
Hooks are ignored by default. Bare `add --allow-scripts a` selects all hooks
in the graph added by `a`. Use `--allow-scripts=a,@org/b@1.2.3` to select packages.
Nothing creates node_modules.
`a` is an alias for `add`.
Inside a vael.jsonc workspace, a single vael.lock lives beside the workspace root manifest.

Docs: https://vaeljs.com/cli/commands/
"
    )
}

/// Help text for `install -h` / `install --help`.
pub(crate) fn install_help(prog_name: &str) -> String {
    format!(
        "\
{prog_name} install
Cache the dependencies the manifest already declares.

Usage:
  {prog_name} install [options]

Options:
  --config <path>      read vaeljs.jsonc, vaeljs.json, vael.jsonc, vael.json, or package.json
  --frozen-lockfile    fail if vael.lock does not already pin every dependency
  --offline            use only vael.lock and the cache
  --no-peer            do not auto-install missing peer dependencies
  --deny-lifecycle-scripts   reject any dependency declaring lifecycle hooks
  --allow-scripts[=LIST]    require signed authorization; execution unavailable
  --script-key=<hex>        Ed25519 public key (required with allow)
  -h, --help           show this help

`install` takes no package arguments. Use `{prog_name} add` to add one.
`install` does not prune vael.lock and does not write the manifest.
Hooks are ignored by default. Signed allow requires an existing vael.lock v2
and a detached vael.scripts.lock. Nothing creates node_modules.
`i` is an alias for `install`.
Inside a vael.jsonc workspace, a single vael.lock lives beside the workspace root manifest.

Docs: https://vaeljs.com/cli/commands/
"
    )
}

/// Help text for `remove -h` / `remove --help` (alias `rm`).
pub(crate) fn remove_help(prog_name: &str) -> String {
    format!(
        "\
{prog_name} remove
Remove packages from the manifest and prune vael.lock.
Alias: `{prog_name} rm`.

Usage:
  {prog_name} remove [options] <package>...

Options:
  --config <path>      edit vaeljs.jsonc, vaeljs.json, vael.jsonc, vael.json, or package.json
  --offline            use only vael.lock and the cache
  --no-peer            do not auto-install missing peer dependencies of the remaining packages
  -h, --help           show this help

Each package may be an import key or package name (`lodash`, `@scope/pkg`), an
`npm:` specifier, a `jsr:` specifier, or a `github:` specifier. Removing a
package rewrites vael.lock from what remains, so orphaned transitive
dependencies and orphaned auto-installed peerDependencies are pruned, while
peers still needed by another remaining package -- or explicitly declared --
are kept. Nothing creates node_modules.
Inside a vael.jsonc workspace, a single vael.lock lives beside the workspace root manifest.

Docs: https://vaeljs.com/cli/commands/
"
    )
}

/// Help text for `outdated -h` / `outdated --help`.
pub(crate) fn outdated_help(prog_name: &str) -> String {
    format!(
        "\
{prog_name} outdated
Check declared packages against the registry for newer versions.

Usage:
  {prog_name} outdated [options]

Options:
  --config <path>      read vaeljs.jsonc, vaeljs.json, vael.jsonc, vael.json, or package.json
  --json               print a JSON array
  --offline            use only vael.lock and the cache
  -h, --help           show this help

Reports only outdated packages (the locked version differs from the
highest version satisfying the declared range (`wanted`) or from the
registry `latest` dist-tag). JSR packages are checked against JSR
metadata. Exits 0 when every package is up to date and 1 when outdated
packages exist, matching npm/bun `outdated`. Nothing is written.
Inside a vael.jsonc workspace, a single vael.lock lives beside the workspace root manifest.

Docs: https://vaeljs.com/cli/commands/
"
    )
}

/// Help text for `audit -h` / `audit --help`.
pub(crate) fn audit_help(prog_name: &str) -> String {
    format!(
        "\
{prog_name} audit
Check locked packages for known vulnerabilities.

Usage:
  {prog_name} audit [options]

Options:
  --config <path>          read vaeljs.jsonc, vaeljs.json, vael.jsonc, vael.json, or package.json
  --json                   print JSON
  --audit-level=<level>    fail at or above info|low|moderate|high|critical (default: low)
  --source=<registry|osv>  advisory source (default: registry)
  -h, --help               show this help

--source=registry POSTs the locked package versions to the configured npm
registry bulk advisory endpoint (/-/npm/v1/security/advisories/bulk).
--source=osv queries OSV
(https://api.osv.dev/v1/querybatch; override with VAELJS_OSV_API_URL)
for locked npm and JSR packages. Exits 1 when any vulnerability meets or
exceeds --audit-level, 0 otherwise. No credentials are printed.
Inside a vael.jsonc workspace, a single vael.lock lives beside the workspace root manifest.

Docs: https://vaeljs.com/cli/commands/
"
    )
}

/// Help text for `dedupe -h` / `dedupe --help`.
pub(crate) fn dedupe_help(prog_name: &str) -> String {
    format!(
        "\
{prog_name} dedupe
Re-resolve declarations into a fresh vael.lock, collapsing compatible ranges.

Usage:
  {prog_name} dedupe [options]

Options:
  --config <path>      read vaeljs.jsonc, vaeljs.json, vael.jsonc, vael.json, or package.json
  --offline            use only vael.lock and the cache
  --no-peer            do not auto-install missing peer dependencies
  --dry-run            report duplicates removed without writing vael.lock
  -h, --help           show this help

The manifest is not modified. Compatible ranges collapse onto a single
shared version; unreachable lockfile entries are pruned.
Inside a vael.jsonc workspace, a single vael.lock lives beside the workspace root manifest.

Docs: https://vaeljs.com/cli/commands/
"
    )
}

/// Help text for `prune -h` / `prune --help`.
pub(crate) fn prune_help(prog_name: &str) -> String {
    format!(
        "\
{prog_name} prune
Remove orphaned entries from vael.lock for the current manifest.

Usage:
  {prog_name} prune [options]

Options:
  --config <path>      read vaeljs.jsonc, vaeljs.json, vael.jsonc, vael.json, or package.json
  --dry-run            report entries pruned without writing vael.lock
  -h, --help           show this help

Only vael.lock is rewritten; the manifest is never modified and no
network or cache access is needed.
Inside a vael.jsonc workspace, a single vael.lock lives beside the workspace root manifest.

Docs: https://vaeljs.com/cli/commands/
"
    )
}

/// Help text for `link -h` / `link --help`.
pub(crate) fn link_help(prog_name: &str) -> String {
    format!(
        "\
{prog_name} link
Register a local package globally, or link it into this project.

Usage:
  {prog_name} link [options]                register this directory's package
  {prog_name} link [options] <package>...    link registered packages

Options:
  --config <path>      edit vaeljs.jsonc, vaeljs.json, vael.jsonc, or vael.json in the consumer project
  -h, --help           show this help

With no package arguments, reads `package.json` in the working directory,
validates its `name`, and registers `name -> this directory` in the global
link registry. With package names, looks each up in the registry, resolves
its entry point (`exports`, else `module`, else `main`, else `index.js`),
and writes a `file:` mapping for the bare name into the project's
`vael.jsonc` `imports`, so imports execute the live local files. Nothing
creates node_modules.
"
    )
}

/// Help text for `unlink -h` / `unlink --help`.
pub(crate) fn unlink_help(prog_name: &str) -> String {
    format!(
        "\
{prog_name} unlink
Unregister a local package globally, or unlink it from this project.

Usage:
  {prog_name} unlink [options]              unregister this directory's package
  {prog_name} unlink [options] <package>...  unlink packages from this project

Options:
  --config <path>      edit vaeljs.jsonc, vaeljs.json, vael.jsonc, or vael.json in the consumer project
  -h, --help           show this help

With no package arguments, reads `package.json` in the working directory,
validates its `name`, and removes it from the global link registry. With
package names, removes each mapping from the project's `vael.jsonc`
`imports` (the global registration is kept). Nothing creates node_modules.
"
    )
}

/// Parses arguments after the `add` subcommand.
#[cfg(feature = "npm")]
pub(crate) fn parse_add_args(
    args: &[OsString],
    mut config: ConfigChoice,
    npm: NpmFlags,
    prefix: AddPrefix,
) -> Result<AddArgs, String> {
    if npm.frozen_lockfile {
        return Err(
            "`add` updates vael.lock; --frozen-lockfile is only valid on install".to_owned(),
        );
    }
    if matches!(config, ConfigChoice::Disabled) {
        return Err("`add` requires a manifest target".to_owned());
    }
    let mut dev = prefix.dev;
    let mut name = prefix.name;
    let mut package_name = prefix.package_name;
    let mut offline = npm.offline;
    let mut auto_install_peers = npm.auto_install_peers;
    let mut specifiers = Vec::new();
    let mut lifecycle = vaeljs_npm::LifecycleArgs::default();
    let mut after_double_dash = false;
    let mut index = 0;
    while let Some(arg) = args.get(index) {
        let Some(value) = arg.to_str() else {
            return Err("add arguments must be valid UTF-8".to_owned());
        };
        if !after_double_dash && value == "--" {
            after_double_dash = true;
            index += 1;
            continue;
        }
        if !after_double_dash && lifecycle.push(value)? {
            index += 1;
            continue;
        }
        if !after_double_dash && matches!(value, "--allow-remote" | "--no-allow-remote") {
            index += 1;
            continue;
        }
        if !after_double_dash && value == "--offline" {
            offline = true;
            index += 1;
            continue;
        }
        if !after_double_dash && matches!(value, "--dev" | "-D") {
            dev = true;
            index += 1;
            continue;
        }
        if !after_double_dash && value == "--frozen-lockfile" {
            return Err(
                "`add` updates vael.lock; --frozen-lockfile is only valid on install".to_owned(),
            );
        }
        if !after_double_dash && value == "--no-peer" {
            auto_install_peers = false;
            index += 1;
            continue;
        }
        if !after_double_dash && value == "--no-config" {
            return Err("`add` requires a manifest target".to_owned());
        }
        if !after_double_dash && value == "--no-npm" {
            return Err("`add` cannot be combined with `--no-npm`".to_owned());
        }
        if !after_double_dash && value == "--config" {
            let path = args
                .get(index + 1)
                .ok_or_else(|| "`--config` requires a path".to_owned())?;
            config.set_explicit(PathBuf::from(path))?;
            index += 2;
            continue;
        }
        if !after_double_dash && let Some(path) = value.strip_prefix("--config=") {
            if path.is_empty() {
                return Err("`--config` requires a non-empty path".to_owned());
            }
            config.set_explicit(PathBuf::from(path))?;
            index += 1;
            continue;
        }
        if !after_double_dash && value == "--name" {
            let key = args
                .get(index + 1)
                .and_then(|arg| arg.to_str())
                .ok_or_else(|| "`--name` requires an import key".to_owned())?;
            if name.is_some() {
                return Err("`--name` cannot be specified more than once".to_owned());
            }
            name = Some(key.to_owned());
            index += 2;
            continue;
        }
        if !after_double_dash && let Some(key) = value.strip_prefix("--name=") {
            if name.is_some() {
                return Err("`--name` cannot be specified more than once".to_owned());
            }
            name = Some(key.to_owned());
            index += 1;
            continue;
        }
        if !after_double_dash && value == "--package-name" {
            let pkg = args
                .get(index + 1)
                .and_then(|arg| arg.to_str())
                .ok_or_else(|| "`--package-name` requires `@scope/name`".to_owned())?;
            if package_name.is_some() {
                return Err("`--package-name` cannot be specified more than once".to_owned());
            }
            package_name = Some(pkg.to_owned());
            index += 2;
            continue;
        }
        if !after_double_dash && let Some(pkg) = value.strip_prefix("--package-name=") {
            if package_name.is_some() {
                return Err("`--package-name` cannot be specified more than once".to_owned());
            }
            package_name = Some(pkg.to_owned());
            index += 1;
            continue;
        }
        if !after_double_dash && (value == "--allow-native" || value.starts_with("--allow-native="))
        {
            return Err("`add` does not accept `--allow-native`".to_owned());
        }
        if !after_double_dash && value.starts_with('-') {
            return Err(format!("unknown option `{value}`"));
        }
        specifiers.push(normalize_add_specifier(value)?);
        index += 1;
    }
    if specifiers.is_empty() {
        return Err("`add` requires at least one package specifier".to_owned());
    }
    Ok(AddArgs {
        policy: lifecycle.finish()?,
        config,
        offline,
        auto_install_peers,
        dev,
        name,
        package_name,
        specifiers,
    })
}

/// Parses arguments after the `install` subcommand.
///
/// A positional is the spec diagnostic, not a feature error.
#[cfg(feature = "npm")]
pub(crate) fn parse_install_args(
    args: &[OsString],
    mut config: ConfigChoice,
    mut offline: bool,
    mut frozen_lockfile: bool,
    mut auto_install_peers: bool,
) -> Result<InstallArgs, String> {
    let mut lifecycle = vaeljs_npm::LifecycleArgs::default();
    let mut after_double_dash = false;
    let mut index = 0;
    while let Some(arg) = args.get(index) {
        let Some(value) = arg.to_str() else {
            return Err(install_positionals());
        };
        if !after_double_dash && value == "--" {
            after_double_dash = true;
            index += 1;
            continue;
        }
        if !after_double_dash && lifecycle.push(value)? {
            index += 1;
            continue;
        }
        if !after_double_dash && matches!(value, "--allow-remote" | "--no-allow-remote") {
            index += 1;
            continue;
        }
        if !after_double_dash && value == "--offline" {
            offline = true;
            index += 1;
            continue;
        }
        if !after_double_dash && value == "--frozen-lockfile" {
            frozen_lockfile = true;
            index += 1;
            continue;
        }
        if !after_double_dash && value == "--no-peer" {
            auto_install_peers = false;
            index += 1;
            continue;
        }
        if !after_double_dash && value == "--no-config" {
            config.set_disabled()?;
            index += 1;
            continue;
        }
        if !after_double_dash && value == "--config" {
            let path = args
                .get(index + 1)
                .ok_or_else(|| "`--config` requires a path".to_owned())?;
            config.set_explicit(PathBuf::from(path))?;
            index += 2;
            continue;
        }
        if !after_double_dash && let Some(path) = value.strip_prefix("--config=") {
            if path.is_empty() {
                return Err("`--config` requires a non-empty path".to_owned());
            }
            config.set_explicit(PathBuf::from(path))?;
            index += 1;
            continue;
        }
        if !after_double_dash && value == "--no-npm" {
            return Err("`install` cannot be combined with `--no-npm`".to_owned());
        }
        if !after_double_dash && (value == "--allow-native" || value.starts_with("--allow-native="))
        {
            return Err("`install` does not accept `--allow-native`".to_owned());
        }
        if !after_double_dash && value.starts_with('-') {
            return Err(format!("unknown option `{value}`"));
        }
        return Err(install_positionals());
    }
    Ok(InstallArgs {
        policy: lifecycle.finish()?,
        config,
        offline,
        frozen_lockfile,
        auto_install_peers,
    })
}

/// Parses arguments after the `remove` subcommand.
#[cfg(feature = "npm")]
pub(crate) fn parse_remove_args(
    args: &[OsString],
    mut config: ConfigChoice,
    npm: NpmFlags,
) -> Result<RemoveArgs, String> {
    if npm.frozen_lockfile {
        return Err(
            "`remove` updates vael.lock; --frozen-lockfile is only valid on install".to_owned(),
        );
    }
    if matches!(config, ConfigChoice::Disabled) {
        return Err("`remove` requires a manifest target".to_owned());
    }
    if !npm.enabled {
        return Err("`remove` cannot be combined with `--no-npm`".to_owned());
    }
    let mut offline = npm.offline;
    let mut auto_install_peers = npm.auto_install_peers;
    let mut packages = Vec::new();
    let mut after_double_dash = false;
    let mut index = 0;
    while let Some(arg) = args.get(index) {
        let Some(value) = arg.to_str() else {
            return Err("remove arguments must be valid UTF-8".to_owned());
        };
        if !after_double_dash && value == "--" {
            after_double_dash = true;
            index += 1;
            continue;
        }
        if !after_double_dash && matches!(value, "--allow-remote" | "--no-allow-remote") {
            index += 1;
            continue;
        }
        if !after_double_dash && value == "--offline" {
            offline = true;
            index += 1;
            continue;
        }
        if !after_double_dash && value == "--no-peer" {
            auto_install_peers = false;
            index += 1;
            continue;
        }
        if !after_double_dash && value == "--frozen-lockfile" {
            return Err(
                "`remove` updates vael.lock; --frozen-lockfile is only valid on install".to_owned(),
            );
        }
        if !after_double_dash && value == "--no-config" {
            return Err("`remove` requires a manifest target".to_owned());
        }
        if !after_double_dash && value == "--no-npm" {
            return Err("`remove` cannot be combined with `--no-npm`".to_owned());
        }
        if !after_double_dash && value == "--config" {
            let path = args
                .get(index + 1)
                .ok_or_else(|| "`--config` requires a path".to_owned())?;
            config.set_explicit(PathBuf::from(path))?;
            index += 2;
            continue;
        }
        if !after_double_dash && let Some(path) = value.strip_prefix("--config=") {
            if path.is_empty() {
                return Err("`--config` requires a non-empty path".to_owned());
            }
            config.set_explicit(PathBuf::from(path))?;
            index += 1;
            continue;
        }
        if !after_double_dash && (value == "--allow-native" || value.starts_with("--allow-native="))
        {
            return Err("`remove` does not accept `--allow-native`".to_owned());
        }
        if !after_double_dash && value.starts_with('-') {
            return Err(format!("unknown option `{value}`"));
        }
        validate_remove_token(value)?;
        packages.push(value.to_owned());
        index += 1;
    }
    if packages.is_empty() {
        return Err("`remove` requires at least one package".to_owned());
    }
    Ok(RemoveArgs {
        config,
        offline,
        auto_install_peers,
        packages,
    })
}

/// Parses arguments after the `outdated` subcommand.
#[cfg(feature = "npm")]
pub(crate) fn parse_outdated_args(
    args: &[OsString],
    mut config: ConfigChoice,
    npm: NpmFlags,
) -> Result<OutdatedArgs, String> {
    maintain_prefix_reject("outdated", &config, npm)?;
    let mut json = false;
    let mut offline = npm.offline;
    let mut index = 0;
    while let Some(arg) = args.get(index) {
        let Some(value) = arg.to_str() else {
            return Err("outdated arguments must be valid UTF-8".to_owned());
        };
        if let Some(reason) = maintain_rejected_flag(value, "outdated") {
            return Err(reason);
        }
        match value {
            "--allow-remote" | "--no-allow-remote" => index += 1,
            "--json" => {
                json = true;
                index += 1;
            }
            "--offline" => {
                offline = true;
                index += 1;
            }
            "--config" => {
                let path = args
                    .get(index + 1)
                    .ok_or_else(|| "`--config` requires a path".to_owned())?;
                config.set_explicit(PathBuf::from(path))?;
                index += 2;
            }
            _ if value.starts_with("--config=") => {
                let path = &value["--config=".len()..];
                if path.is_empty() {
                    return Err("`--config` requires a non-empty path".to_owned());
                }
                config.set_explicit(PathBuf::from(path))?;
                index += 1;
            }
            _ if value.starts_with('-') => return Err(format!("unknown option `{value}`")),
            _ => return Err("`outdated` takes no package arguments".to_owned()),
        }
    }
    Ok(OutdatedArgs {
        config,
        json,
        offline,
    })
}

/// Parses arguments after the `audit` subcommand.
#[cfg(feature = "npm")]
pub(crate) fn parse_audit_args(
    args: &[OsString],
    mut config: ConfigChoice,
    npm: NpmFlags,
) -> Result<AuditArgs, String> {
    maintain_prefix_reject("audit", &config, npm)?;
    if npm.offline {
        return Err("`audit` does not accept `--offline`".to_owned());
    }
    let mut json = false;
    let mut level = vaeljs_npm::AuditLevel::Low;
    let mut source = vaeljs_npm::AuditSource::Registry;
    let mut index = 0;
    while let Some(arg) = args.get(index) {
        let Some(value) = arg.to_str() else {
            return Err("audit arguments must be valid UTF-8".to_owned());
        };
        if let Some(reason) = maintain_rejected_flag(value, "audit") {
            return Err(reason);
        }
        match value {
            "--offline" => return Err("`audit` does not accept `--offline`".to_owned()),
            "--allow-remote" | "--no-allow-remote" => index += 1,
            "--json" => {
                json = true;
                index += 1;
            }
            "--audit-level" => {
                let raw = args
                    .get(index + 1)
                    .and_then(|arg| arg.to_str())
                    .ok_or_else(|| "`--audit-level` requires a value".to_owned())?;
                level = vaeljs_npm::AuditLevel::parse(raw).ok_or_else(|| {
                    "`--audit-level` must be one of info, low, moderate, high, critical".to_owned()
                })?;
                index += 2;
            }
            _ if value.starts_with("--audit-level=") => {
                let raw = &value["--audit-level=".len()..];
                level = vaeljs_npm::AuditLevel::parse(raw).ok_or_else(|| {
                    "`--audit-level` must be one of info, low, moderate, high, critical".to_owned()
                })?;
                index += 1;
            }
            "--source" => {
                let raw = args
                    .get(index + 1)
                    .and_then(|arg| arg.to_str())
                    .ok_or_else(|| "`--source` requires a value".to_owned())?;
                source = vaeljs_npm::AuditSource::parse(raw)
                    .ok_or_else(|| "`--source` must be registry or osv".to_owned())?;
                index += 2;
            }
            _ if value.starts_with("--source=") => {
                let raw = &value["--source=".len()..];
                source = vaeljs_npm::AuditSource::parse(raw)
                    .ok_or_else(|| "`--source` must be registry or osv".to_owned())?;
                index += 1;
            }
            "--config" => {
                let path = args
                    .get(index + 1)
                    .ok_or_else(|| "`--config` requires a path".to_owned())?;
                config.set_explicit(PathBuf::from(path))?;
                index += 2;
            }
            _ if value.starts_with("--config=") => {
                let path = &value["--config=".len()..];
                if path.is_empty() {
                    return Err("`--config` requires a non-empty path".to_owned());
                }
                config.set_explicit(PathBuf::from(path))?;
                index += 1;
            }
            _ if value.starts_with('-') => return Err(format!("unknown option `{value}`")),
            _ => return Err("`audit` takes no package arguments".to_owned()),
        }
    }
    Ok(AuditArgs {
        config,
        json,
        level,
        source,
    })
}

/// Parses arguments after the `dedupe` subcommand.
#[cfg(feature = "npm")]
pub(crate) fn parse_dedupe_args(
    args: &[OsString],
    mut config: ConfigChoice,
    npm: NpmFlags,
) -> Result<DedupeArgs, String> {
    maintain_prefix_reject("dedupe", &config, npm)?;
    let mut offline = npm.offline;
    let mut auto_install_peers = npm.auto_install_peers;
    let mut dry_run = false;
    let mut index = 0;
    while let Some(arg) = args.get(index) {
        let Some(value) = arg.to_str() else {
            return Err("dedupe arguments must be valid UTF-8".to_owned());
        };
        if let Some(reason) = maintain_rejected_flag(value, "dedupe") {
            return Err(reason);
        }
        match value {
            "--allow-remote" | "--no-allow-remote" => index += 1,
            "--offline" => {
                offline = true;
                index += 1;
            }
            "--no-peer" => {
                auto_install_peers = false;
                index += 1;
            }
            "--dry-run" => {
                dry_run = true;
                index += 1;
            }
            "--config" => {
                let path = args
                    .get(index + 1)
                    .ok_or_else(|| "`--config` requires a path".to_owned())?;
                config.set_explicit(PathBuf::from(path))?;
                index += 2;
            }
            _ if value.starts_with("--config=") => {
                let path = &value["--config=".len()..];
                if path.is_empty() {
                    return Err("`--config` requires a non-empty path".to_owned());
                }
                config.set_explicit(PathBuf::from(path))?;
                index += 1;
            }
            _ if value.starts_with('-') => return Err(format!("unknown option `{value}`")),
            _ => return Err("`dedupe` takes no package arguments".to_owned()),
        }
    }
    Ok(DedupeArgs {
        config,
        offline,
        auto_install_peers,
        dry_run,
    })
}

/// Parses arguments after the `prune` subcommand.
#[cfg(feature = "npm")]
pub(crate) fn parse_prune_args(
    args: &[OsString],
    mut config: ConfigChoice,
    npm: NpmFlags,
) -> Result<PruneArgs, String> {
    maintain_prefix_reject("prune", &config, npm)?;
    let mut dry_run = false;
    let mut index = 0;
    while let Some(arg) = args.get(index) {
        let Some(value) = arg.to_str() else {
            return Err("prune arguments must be valid UTF-8".to_owned());
        };
        if let Some(reason) = maintain_rejected_flag(value, "prune") {
            return Err(reason);
        }
        match value {
            "--allow-remote" | "--no-allow-remote" => index += 1,
            "--dry-run" => {
                dry_run = true;
                index += 1;
            }
            "--config" => {
                let path = args
                    .get(index + 1)
                    .ok_or_else(|| "`--config` requires a path".to_owned())?;
                config.set_explicit(PathBuf::from(path))?;
                index += 2;
            }
            _ if value.starts_with("--config=") => {
                let path = &value["--config=".len()..];
                if path.is_empty() {
                    return Err("`--config` requires a non-empty path".to_owned());
                }
                config.set_explicit(PathBuf::from(path))?;
                index += 1;
            }
            _ if value.starts_with('-') => return Err(format!("unknown option `{value}`")),
            _ => return Err("`prune` takes no package arguments".to_owned()),
        }
    }
    Ok(PruneArgs { config, dry_run })
}

/// Parses arguments after `link` or `unlink` (shared shape).
#[cfg(feature = "npm")]
fn parse_link_like_args(
    cmd: &str,
    args: &[OsString],
    mut config: ConfigChoice,
    npm: NpmFlags,
) -> Result<(ConfigChoice, Vec<String>), String> {
    maintain_prefix_reject(cmd, &config, npm)?;
    let mut packages = Vec::new();
    let mut index = 0;
    while let Some(arg) = args.get(index) {
        let Some(value) = arg.to_str() else {
            return Err(format!("{cmd} arguments must be valid UTF-8"));
        };
        if let Some(reason) = maintain_rejected_flag(value, cmd) {
            return Err(reason);
        }
        match value {
            "--allow-remote" | "--no-allow-remote" => index += 1,
            "--config" => {
                let path = args
                    .get(index + 1)
                    .ok_or_else(|| "`--config` requires a path".to_owned())?;
                config.set_explicit(PathBuf::from(path))?;
                index += 2;
            }
            _ if value.starts_with("--config=") => {
                let path = &value["--config=".len()..];
                if path.is_empty() {
                    return Err("`--config` requires a non-empty path".to_owned());
                }
                config.set_explicit(PathBuf::from(path))?;
                index += 1;
            }
            _ if value.starts_with('-') => return Err(format!("unknown option `{value}`")),
            _ => {
                vaeljs_npm::PackageName::parse(value).map_err(|_| {
                    format!("`{cmd}` requires bare package names (`name` or `@scope/name`)")
                })?;
                packages.push(value.to_owned());
                index += 1;
            }
        }
    }
    Ok((config, packages))
}

/// Parses arguments after the `link` subcommand.
#[cfg(feature = "npm")]
pub(crate) fn parse_link_args(
    args: &[OsString],
    config: ConfigChoice,
    npm: NpmFlags,
) -> Result<LinkArgs, String> {
    let (config, packages) = parse_link_like_args("link", args, config, npm)?;
    Ok(LinkArgs { config, packages })
}

/// Parses arguments after the `unlink` subcommand.
#[cfg(feature = "npm")]
pub(crate) fn parse_unlink_args(
    args: &[OsString],
    config: ConfigChoice,
    npm: NpmFlags,
) -> Result<UnlinkArgs, String> {
    let (config, packages) = parse_link_like_args("unlink", args, config, npm)?;
    Ok(UnlinkArgs { config, packages })
}

/// Validates one `remove` argument without rewriting it: bare import keys and
/// package names pass through to the manifest lookup unchanged, while an
/// explicit scheme must be one `add` accepts. The argument is not echoed.
#[cfg(feature = "npm")]
fn validate_remove_token(raw: &str) -> Result<(), String> {
    if raw.is_empty() || raw.len() > 2048 {
        return Err("package name is empty or too long".to_owned());
    }
    if raw
        .chars()
        .any(|character| character.is_control() || character.is_whitespace())
    {
        return Err("package name contains whitespace or a control character".to_owned());
    }
    if let Some(scheme) = explicit_scheme(raw)?
        && !matches!(scheme, "npm" | "jsr" | "github" | "gh")
    {
        return Err(
            "remove does not accept this scheme; use `npm:`, `jsr:`, `github:`, or `gh:`"
                .to_owned(),
        );
    }
    Ok(())
}

/// Turns one `add` argument into a specifier `vaeljs-npm` can parse.
///
/// A token with no `:` before the first `/` is an npm package name, optionally
/// with `@range`, and is prefixed with `npm:`. Explicit `npm:`, `jsr:`,
/// `github:`, and `gh:` are unchanged. Any other scheme, including `http:`,
/// `https:`, and `file:`, is rejected. The argument is not included in the
/// error.
#[cfg(feature = "npm")]
fn normalize_add_specifier(raw: &str) -> Result<String, String> {
    if raw.is_empty() || raw.len() > 2048 {
        return Err("package specifier is empty or too long".to_owned());
    }
    if raw
        .chars()
        .any(|character| character.is_control() || character.is_whitespace())
    {
        return Err("package specifier contains whitespace or a control character".to_owned());
    }
    if let Some(scheme) = explicit_scheme(raw)? {
        return match scheme {
            "npm" | "jsr" | "github" | "gh" => Ok(raw.to_owned()),
            _ => Err(
                "add does not accept this scheme; use `npm:`, `jsr:`, `github:`, or `gh:`"
                    .to_owned(),
            ),
        };
    }
    validate_bare_npm(raw)?;
    Ok(format!("npm:{raw}"))
}

/// A `:` before the first `/` is a scheme. `@scope/pkg@1` has no scheme.
///
/// A colon that is not an alphabetic scheme is rejected rather than treated as
/// a bare npm name.
#[cfg(feature = "npm")]
fn explicit_scheme(raw: &str) -> Result<Option<&str>, String> {
    let Some(index) = raw.find([':', '/']) else {
        return Ok(None);
    };
    if raw.as_bytes()[index] != b':' || index == 0 {
        return Ok(None);
    }
    let scheme = &raw[..index];
    if scheme.bytes().all(|byte| byte.is_ascii_alphabetic()) {
        return Ok(Some(scheme));
    }
    Err("add does not accept this scheme; use `npm:`, `jsr:`, `github:`, or `gh:`".to_owned())
}

#[cfg(feature = "npm")]
fn validate_bare_npm(raw: &str) -> Result<(), String> {
    if raw.contains('\\') || raw.contains("..") || raw.starts_with('.') || raw.starts_with('/') {
        return Err("package specifier must be an npm package name, not a path".to_owned());
    }
    let parsed = vaeljs_npm::NpmSpecifier::parse(&format!("npm:{raw}")).map_err(|_| {
        "package specifier must be `name[@range]` or `@scope/name[@range]`".to_owned()
    })?;
    if parsed.subpath().is_some() {
        return Err(
            "add a package, then import the subpath; this specifier names a file".to_owned(),
        );
    }
    Ok(())
}

/// The diagnostic for `install <specifier>`.
pub(crate) fn install_positionals() -> String {
    "`install` takes no package arguments.\nTo add a dependency, use `vjs add <specifier>`.\nTo cache what the manifest already declares, use `vjs install`."
        .to_owned()
}

/// True when `install` argv contains a package argument.
///
/// `--config <path>` is a flag value. The path does not start with `-`, so a
/// dash-only scan would reject a valid install before the flag parser runs.
pub(crate) fn install_has_positional(args: &[std::ffi::OsString]) -> bool {
    let mut index = 0;
    let mut after_double_dash = false;
    while index < args.len() {
        let Some(value) = args[index].to_str() else {
            return true;
        };
        if !after_double_dash && value == "--" {
            after_double_dash = true;
            index += 1;
            continue;
        }
        if after_double_dash || !value.starts_with('-') {
            return true;
        }
        if value == "--config" {
            index += 2;
            continue;
        }
        index += 1;
    }
    false
}

/// Runs `add` and prints the report.
#[cfg(feature = "npm")]
pub(crate) fn run_add(prog_name: &str, args: &AddArgs) -> ExitCode {
    match execute_add(args) {
        Ok(report) => print_report(&report),
        Err(err) => fail(prog_name, err),
    }
}

/// Runs `install` and prints warnings.
#[cfg(feature = "npm")]
pub(crate) fn run_install(prog_name: &str, args: &InstallArgs) -> ExitCode {
    match execute_install(args) {
        Ok(report) => print_report(&report),
        Err(err) => fail(prog_name, err),
    }
}

/// Runs `remove` and prints the report.
#[cfg(feature = "npm")]
pub(crate) fn run_remove(prog_name: &str, args: &RemoveArgs) -> ExitCode {
    match execute_remove(args) {
        Ok(report) => print_report(&report),
        Err(err) => fail(prog_name, err),
    }
}

#[cfg(feature = "npm")]
fn print_report(report: &vaeljs_npm::InstallReport) -> ExitCode {
    print!("{}", report.stdout);
    eprint!("{}", report.stderr);
    ExitCode::SUCCESS
}

#[cfg(feature = "npm")]
fn fail(prog_name: &str, err: vaeljs_npm::InstallFailure) -> ExitCode {
    if err.is_usage() {
        startup_failure(prog_name, &err.to_string())
    } else {
        eprintln!("{prog_name}: {err}");
        ExitCode::from(EXIT_RUNTIME_FAILURE)
    }
}

#[cfg(feature = "npm")]
fn execute_add(args: &AddArgs) -> Result<vaeljs_npm::InstallReport, vaeljs_npm::InstallFailure> {
    let cwd = std::env::current_dir().map_err(|_| {
        vaeljs_npm::InstallFailure::Usage("could not resolve the working directory".to_owned())
    })?;
    let cache_root = package_cache_dir().map_err(vaeljs_npm::InstallFailure::Runtime)?;
    let built = build_clients(&cwd, args.offline).map_err(vaeljs_npm::InstallFailure::Runtime)?;
    vaeljs_npm::add_packages_with_clients_and_policy(
        &vaeljs_npm::AddOptions {
            auto_install_peers: args.auto_install_peers,
            cwd,
            config: match &args.config {
                ConfigChoice::Explicit(path) => Some(path.clone()),
                ConfigChoice::Auto | ConfigChoice::Disabled => None,
            },
            name: args.name.clone(),
            package_name: args.package_name.clone(),
            dev: args.dev,
            offline: args.offline,
            specifiers: args.specifiers.clone(),
            cache_root,
        },
        Some(built.npm.as_ref()),
        built
            .jsr
            .as_ref()
            .map(|jsr| jsr as &dyn vaeljs_npm::JsrRegistry),
        built.github.as_ref(),
        &args.policy,
    )
}

#[cfg(feature = "npm")]
fn execute_install(
    args: &InstallArgs,
) -> Result<vaeljs_npm::InstallReport, vaeljs_npm::InstallFailure> {
    let cwd = std::env::current_dir().map_err(|_| {
        vaeljs_npm::InstallFailure::Usage("could not resolve the working directory".to_owned())
    })?;
    let cache_root = package_cache_dir().map_err(vaeljs_npm::InstallFailure::Runtime)?;
    let offline = args.offline || args.frozen_lockfile;
    let built = build_clients(&cwd, offline).map_err(vaeljs_npm::InstallFailure::Runtime)?;
    vaeljs_npm::install_project_with_clients_and_policy(
        &vaeljs_npm::InstallOptions {
            auto_install_peers: args.auto_install_peers,
            cwd,
            config: match &args.config {
                ConfigChoice::Explicit(path) => Some(path.clone()),
                ConfigChoice::Auto | ConfigChoice::Disabled => None,
            },
            frozen_lockfile: args.frozen_lockfile,
            offline: args.offline,
            cache_root,
        },
        Some(built.npm.as_ref()),
        built
            .jsr
            .as_ref()
            .map(|jsr| jsr as &dyn vaeljs_npm::JsrRegistry),
        built.github.as_ref(),
        &args.policy,
    )
}

#[cfg(feature = "npm")]
fn execute_remove(
    args: &RemoveArgs,
) -> Result<vaeljs_npm::InstallReport, vaeljs_npm::InstallFailure> {
    let cwd = std::env::current_dir().map_err(|_| {
        vaeljs_npm::InstallFailure::Usage("could not resolve the working directory".to_owned())
    })?;
    let cache_root = package_cache_dir().map_err(vaeljs_npm::InstallFailure::Runtime)?;
    let built = build_clients(&cwd, args.offline).map_err(vaeljs_npm::InstallFailure::Runtime)?;
    vaeljs_npm::remove_packages_with_clients(
        &vaeljs_npm::RemoveOptions {
            auto_install_peers: args.auto_install_peers,
            cwd,
            config: match &args.config {
                ConfigChoice::Explicit(path) => Some(path.clone()),
                ConfigChoice::Auto | ConfigChoice::Disabled => None,
            },
            offline: args.offline,
            packages: args.packages.clone(),
            cache_root,
        },
        Some(built.npm.as_ref()),
        built
            .jsr
            .as_ref()
            .map(|jsr| jsr as &dyn vaeljs_npm::JsrRegistry),
        built.github.as_ref(),
    )
}

#[cfg(feature = "npm")]
fn package_cache_dir() -> Result<PathBuf, String> {
    if let Some(cache_home) = std::env::var_os("XDG_CACHE_HOME") {
        let path = PathBuf::from(&cache_home);
        if path.is_absolute() {
            return Ok(path.join("vaeljs").join("packages"));
        }
    }
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .ok_or_else(|| {
            "no CAS cache directory is configured; set XDG_CACHE_HOME or HOME".to_owned()
        })?;
    Ok(PathBuf::from(home)
        .join(".cache")
        .join("vaeljs")
        .join("packages"))
}

#[cfg(feature = "npm")]
struct BuiltClients {
    npm: Box<dyn vaeljs_npm::NpmRegistry>,
    jsr: Option<vaeljs_npm::RemoteJsrRegistry>,
    github: Option<vaeljs_npm::RemoteGithubClient>,
    audit: Option<vaeljs_npm::RemoteAuditClient>,
}

#[cfg(feature = "npm")]
/// Whether `origin` is a strict loopback HTTPS registry: `https`
/// scheme, no userinfo, and host `localhost`, an IPv4 loopback
/// (`127.0.0.0/8`), or IPv6 `::1`. Private/link-local/unspecified
/// ranges never qualify.
fn registry_origin_is_strict_loopback(origin: &str) -> bool {
    let Ok(url) = url::Url::parse(origin) else {
        return false;
    };
    if url.scheme() != "https" || !url.username().is_empty() || url.password().is_some() {
        return false;
    }
    match url.host() {
        Some(url::Host::Domain(domain)) => domain.eq_ignore_ascii_case("localhost"),
        Some(url::Host::Ipv4(ip)) => std::net::IpAddr::V4(ip).is_loopback(),
        Some(url::Host::Ipv6(ip)) => std::net::IpAddr::V6(ip).is_loopback(),
        None => false,
    }
}

#[cfg(feature = "npm")]
fn build_clients(project_dir: &std::path::Path, offline: bool) -> Result<BuiltClients, String> {
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from);
    let npmrc = vaeljs_npm::NpmrcConfig::load_for_project(project_dir, home.as_deref(), &|name| {
        std::env::var(name).ok()
    })
    .map_err(|err| err.to_string())?;
    if offline {
        return Ok(BuiltClients {
            npm: Box::new(vaeljs_npm::OfflineNpmRegistry::new(npmrc)),
            jsr: None,
            github: None,
            audit: None,
        });
    }
    let origin = npmrc.default_registry_origin().to_owned();
    // Shared client for jsr/github: never carries extra trust
    // anchors or a private-IP opt-in.
    let shared_client = vaeljs_remote::RemoteClient::new(vaeljs_remote::RemoteOptions::new());
    // Dedicated npm client: the only client that may carry the
    // user-configured `cafile` trust anchors, and (only for a
    // strict-loopback registry configured in trusted user
    // `~/.npmrc`, never an untrusted project `.npmrc`) the
    // per-origin loopback exception. Guest runtimes never take this path.
    let mut npm_remote_options = vaeljs_remote::RemoteOptions::new();
    if npmrc.cafile_from_user_config()
        && let Some(pem) = npmrc.ca_certs_pem().map_err(|err| err.to_string())?
    {
        let ders = vaeljs_remote::pem_certificates(&pem)?;
        npm_remote_options = npm_remote_options.with_ca_cert_ders(ders);
    }
    if npmrc.default_registry_from_user_config() && registry_origin_is_strict_loopback(&origin) {
        npm_remote_options = npm_remote_options.with_allowed_loopback_origin(origin.clone());
    }
    let npm_client = vaeljs_remote::RemoteClient::new(npm_remote_options.clone());
    // OSV audit traffic rides a credential-free client: it shares the npm
    // client's TLS trust anchors / loopback-registry exception (so a
    // loopback test registry verifies), but `RemoteAuditClient` never
    // attaches `.npmrc` authorization to it and never calls
    // `auth_for_url` for OSV requests.
    let osv_client = vaeljs_remote::RemoteClient::new(npm_remote_options);
    let jsr = vaeljs_npm::RemoteJsrRegistry::with_client(&shared_client);
    let github = vaeljs_npm::RemoteGithubClient::with_client(&shared_client);
    let audit = vaeljs_npm::RemoteAuditClient::new_with_unauthenticated_client(
        npm_client.clone(),
        osv_client,
        npmrc.clone(),
    );
    let npm = Box::new(vaeljs_npm::RemoteNpmRegistry::with_client_and_npmrc(
        origin, npm_client, npmrc, false,
    ));
    Ok(BuiltClients {
        npm,
        jsr: Some(jsr),
        github: Some(github),
        audit: Some(audit),
    })
}

/// Runs `outdated` and prints the report (exit 1 when outdated).
#[cfg(feature = "npm")]
pub(crate) fn run_outdated(prog_name: &str, args: &OutdatedArgs) -> ExitCode {
    match execute_outdated(args) {
        Ok(report) => {
            print!("{}", report.stdout);
            if report.has_outdated() {
                ExitCode::from(EXIT_RUNTIME_FAILURE)
            } else {
                ExitCode::SUCCESS
            }
        }
        Err(err) => fail(prog_name, err),
    }
}

/// Runs `audit` and prints the report (exit 1 at/above the threshold).
#[cfg(feature = "npm")]
pub(crate) fn run_audit(prog_name: &str, args: &AuditArgs) -> ExitCode {
    match execute_audit(args) {
        Ok(report) => {
            print!("{}", report.stdout);
            if report.meets_threshold() {
                ExitCode::from(EXIT_RUNTIME_FAILURE)
            } else {
                ExitCode::SUCCESS
            }
        }
        Err(err) => fail(prog_name, err),
    }
}

/// Runs `dedupe` and prints the report.
#[cfg(feature = "npm")]
pub(crate) fn run_dedupe(prog_name: &str, args: &DedupeArgs) -> ExitCode {
    match execute_dedupe(args) {
        Ok(report) => {
            print!("{}", report.stdout);
            ExitCode::SUCCESS
        }
        Err(err) => fail(prog_name, err),
    }
}

/// Runs `prune` and prints the report.
#[cfg(feature = "npm")]
pub(crate) fn run_prune(prog_name: &str, args: &PruneArgs) -> ExitCode {
    match execute_prune(args) {
        Ok(report) => {
            print!("{}", report.stdout);
            ExitCode::SUCCESS
        }
        Err(err) => fail(prog_name, err),
    }
}

#[cfg(feature = "npm")]
fn execute_outdated(
    args: &OutdatedArgs,
) -> Result<vaeljs_npm::OutdatedReport, vaeljs_npm::InstallFailure> {
    let cwd = std::env::current_dir().map_err(|_| {
        vaeljs_npm::InstallFailure::Usage("could not resolve the working directory".to_owned())
    })?;
    let cache_root = package_cache_dir().map_err(vaeljs_npm::InstallFailure::Runtime)?;
    let built = build_clients(&cwd, args.offline).map_err(vaeljs_npm::InstallFailure::Runtime)?;
    vaeljs_npm::outdated_project(
        &vaeljs_npm::OutdatedOptions {
            cwd,
            config: match &args.config {
                ConfigChoice::Explicit(path) => Some(path.clone()),
                ConfigChoice::Auto | ConfigChoice::Disabled => None,
            },
            json: args.json,
            offline: args.offline,
            cache_root,
        },
        Some(built.npm.as_ref()),
        built
            .jsr
            .as_ref()
            .map(|jsr| jsr as &dyn vaeljs_npm::JsrRegistry),
    )
}

#[cfg(feature = "npm")]
fn execute_audit(args: &AuditArgs) -> Result<vaeljs_npm::AuditReport, vaeljs_npm::InstallFailure> {
    let cwd = std::env::current_dir().map_err(|_| {
        vaeljs_npm::InstallFailure::Usage("could not resolve the working directory".to_owned())
    })?;
    let built = build_clients(&cwd, false).map_err(vaeljs_npm::InstallFailure::Runtime)?;
    vaeljs_npm::audit_project(
        &vaeljs_npm::AuditOptions {
            cwd,
            config: match &args.config {
                ConfigChoice::Explicit(path) => Some(path.clone()),
                ConfigChoice::Auto | ConfigChoice::Disabled => None,
            },
            json: args.json,
            level: args.level,
            source: args.source,
            registry_origin: built.npm.registry_origin().to_owned(),
            osv_url: std::env::var("VAELJS_OSV_API_URL")
                .ok()
                .filter(|value| !value.is_empty())
                .unwrap_or_else(|| vaeljs_npm::OSV_QUERYBATCH_URL.to_owned()),
        },
        built
            .audit
            .as_ref()
            .map(|audit| audit as &dyn vaeljs_npm::AuditClient),
    )
}

#[cfg(feature = "npm")]
fn execute_dedupe(
    args: &DedupeArgs,
) -> Result<vaeljs_npm::DedupeReport, vaeljs_npm::InstallFailure> {
    let cwd = std::env::current_dir().map_err(|_| {
        vaeljs_npm::InstallFailure::Usage("could not resolve the working directory".to_owned())
    })?;
    let cache_root = package_cache_dir().map_err(vaeljs_npm::InstallFailure::Runtime)?;
    let built = build_clients(&cwd, args.offline).map_err(vaeljs_npm::InstallFailure::Runtime)?;
    vaeljs_npm::dedupe_project(
        &vaeljs_npm::DedupeOptions {
            cwd,
            config: match &args.config {
                ConfigChoice::Explicit(path) => Some(path.clone()),
                ConfigChoice::Auto | ConfigChoice::Disabled => None,
            },
            offline: args.offline,
            auto_install_peers: args.auto_install_peers,
            dry_run: args.dry_run,
            cache_root,
        },
        Some(built.npm.as_ref()),
        built
            .jsr
            .as_ref()
            .map(|jsr| jsr as &dyn vaeljs_npm::JsrRegistry),
        built.github.as_ref(),
    )
}

#[cfg(feature = "npm")]
fn execute_prune(args: &PruneArgs) -> Result<vaeljs_npm::PruneReport, vaeljs_npm::InstallFailure> {
    let cwd = std::env::current_dir().map_err(|_| {
        vaeljs_npm::InstallFailure::Usage("could not resolve the working directory".to_owned())
    })?;
    let cache_root = package_cache_dir().map_err(vaeljs_npm::InstallFailure::Runtime)?;
    vaeljs_npm::prune_project(&vaeljs_npm::PruneOptions {
        cwd,
        config: match &args.config {
            ConfigChoice::Explicit(path) => Some(path.clone()),
            ConfigChoice::Auto | ConfigChoice::Disabled => None,
        },
        dry_run: args.dry_run,
        cache_root,
    })
}

/// Runs `link` and prints the report.
#[cfg(feature = "npm")]
pub(crate) fn run_link(prog_name: &str, args: &LinkArgs) -> ExitCode {
    match execute_link(args) {
        Ok(report) => {
            print!("{}", report.stdout);
            ExitCode::SUCCESS
        }
        Err(err) => fail(prog_name, err),
    }
}

/// Runs `unlink` and prints the report.
#[cfg(feature = "npm")]
pub(crate) fn run_unlink(prog_name: &str, args: &UnlinkArgs) -> ExitCode {
    match execute_unlink(args) {
        Ok(report) => {
            print!("{}", report.stdout);
            ExitCode::SUCCESS
        }
        Err(err) => fail(prog_name, err),
    }
}

#[cfg(feature = "npm")]
fn link_options(
    config: &ConfigChoice,
    packages: &[String],
) -> Result<vaeljs_npm::LinkOptions, vaeljs_npm::InstallFailure> {
    let cwd = std::env::current_dir().map_err(|_| {
        vaeljs_npm::InstallFailure::Usage("could not resolve the working directory".to_owned())
    })?;
    Ok(vaeljs_npm::LinkOptions {
        cwd,
        config: match config {
            ConfigChoice::Explicit(path) => Some(path.clone()),
            ConfigChoice::Auto | ConfigChoice::Disabled => None,
        },
        packages: packages.to_vec(),
        links_path: vaeljs_npm::default_links_file_path()?,
    })
}

#[cfg(feature = "npm")]
fn execute_link(args: &LinkArgs) -> Result<vaeljs_npm::LinkReport, vaeljs_npm::InstallFailure> {
    let options = link_options(&args.config, &args.packages)?;
    vaeljs_npm::link_packages(&options)
}

#[cfg(feature = "npm")]
fn execute_unlink(args: &UnlinkArgs) -> Result<vaeljs_npm::LinkReport, vaeljs_npm::InstallFailure> {
    let options = link_options(&args.config, &args.packages)?;
    vaeljs_npm::unlink_packages(&options)
}

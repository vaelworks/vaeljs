//! Build-time V8 startup snapshot generation (W2-5 Phase B).
//!
//! When the `startup-snapshot` feature is enabled, the build is native
//! (`HOST == TARGET`, never a wasm target — `wasm32` or `wasm64`), and the
//! enabled feature set exactly matches a canonical profile (the
//! `vaeljs-core` default profile, or the `vaeljs` CLI profile which
//! additionally enables `repl`), this script builds a `deno_core` startup
//! snapshot with [`deno_core::snapshot::create_snapshot`] and emits the
//! `vaeljs_startup_snapshot` cfg.
//!
//! The snapshot is created from inert stub extensions
//! (`snapshot_stubs.rs`) that mirror the canonical runtime extension list
//! — `deno_core` snapshots bind ops and sources by index, so the runtime
//! list must match exactly in extension order and in per-extension op
//! order. Before generating, this script re-parses the real
//! `deno_core::extension!` invocations under `src/`, the stub file, the
//! stub-extension function, and the runtime registration order in
//! `src/runtime.rs`, and refuses to emit a snapshot when the exact
//! ordered extension/op identity lists disagree with the canonical table
//! below (including any unexpected extra active extension in `src/`), or
//! when a built-in self-check that swaps two ops / two extensions is not
//! rejected; the runtime then falls back to source evaluation. `cfg`
//! evaluation reads the real `CARGO_CFG_TARGET_*` values (env, endian,
//! pointer width, arch, os, vendor, family) rather than assuming a
//! little-endian 64-bit target. A warmup script bakes only the
//! policy-free factory *definitions* (node-compat core factory, Web
//! platform installer, console installer) as functions — it never calls
//! them, so no permissions, blocked-builtin lists, environment, or other
//! runtime options are captured. Those are applied strictly after
//! snapshot restore by the runtime, exactly as on the source path.
//!
//! Generation failures are non-fatal: the cfg is not emitted and the
//! runtime evaluates source as before.

#[cfg(feature = "startup-snapshot")]
use std::collections::HashSet;
#[cfg(feature = "startup-snapshot")]
use std::path::PathBuf;

// The build dependencies are optional and only compiled when
// `startup-snapshot` is enabled (see `[build-dependencies]`).

#[cfg(feature = "startup-snapshot")]
include!(concat!(env!("CARGO_MANIFEST_DIR"), "/snapshot_stubs.rs"));

#[cfg(feature = "startup-snapshot")]
#[path = "snapshot_verify.rs"]
mod snapshot_verify;

/// Every `vaeljs-core` feature name (excluding the `default` meta-feature),
/// used to compute the enabled set from `CARGO_FEATURE_*` variables.
#[cfg(feature = "startup-snapshot")]
const ALL_FEATURES: &[&str] = &[
    "native-addons",
    "startup-snapshot",
    "vael-ansi",
    "vael-archive",
    "vael-keepass",
    "vael-config",
    "config-env",
    "config-dotenv",
    "config-json",
    "config-jsonc",
    "config-toml",
    "config-yaml",
    "config-keepass",
    "vael-chars",
    "vael-concurrency",
    "vael-db",
    "vael-db-postgres",
    "vael-db-mysql",
    "vael-db-mariadb",
    "vael-db-mssql",
    "vael-db-all",
    "vael-dotenv",
    "vael-env",
    "vael-os",
    "vael-error",
    "vael-exec",
    "vael-fetch",
    "vael-fmt",
    "vael-html",
    "vael-http",
    "vael-redis",
    "vael-nats",
    "vael-amqp",
    "vael-messaging",
    "vael-resilience",
    "vael-results",
    "vael-slices",
    "vael-strings",
    "vael-template",
    "vael-s3",
    "vael-darwin-plist",
    "vael-darwin",
    "vael-freebsd",
    "vael-linux",
    "vael-os-facades",
    "vael-unix",
    "vael-win32-pe",
    "vael-win32",
    "vael-log",
    "vael-trace",
    "vael-metrics",
    "vael-otel",
    "node-compat",
    "node-ffi",
    "node-http2",
    "node-quic",
    "node-sqlite",
    "npm",
    "cjs-exports",
    "repl",
    "test-support",
];

/// Canonical profile P1: the `vaeljs-core` default feature set (plus the
/// implied `cjs-exports` and `startup-snapshot` itself).
#[cfg(feature = "startup-snapshot")]
const PROFILE_P1: &[&str] = &[
    "cjs-exports",
    "config-dotenv",
    "config-env",
    "config-json",
    "config-jsonc",
    "config-keepass",
    "config-toml",
    "config-yaml",
    "node-compat",
    "node-ffi",
    "node-http2",
    "node-quic",
    "node-sqlite",
    "npm",
    "startup-snapshot",
    "vael-ansi",
    "vael-archive",
    "vael-chars",
    "vael-concurrency",
    "vael-config",
    "vael-darwin",
    "vael-darwin-plist",
    "vael-db",
    "vael-dotenv",
    "vael-env",
    "vael-error",
    "vael-exec",
    "vael-fetch",
    "vael-fmt",
    "vael-freebsd",
    "vael-html",
    "vael-http",
    "vael-keepass",
    "vael-linux",
    "vael-log",
    "vael-metrics",
    "vael-os-facades",
    "vael-resilience",
    "vael-results",
    "vael-s3",
    "vael-slices",
    "vael-strings",
    "vael-template",
    "vael-trace",
    "vael-unix",
    "vael-win32",
    "vael-win32-pe",
];

fn main() {
    println!("cargo::rustc-check-cfg=cfg(vaeljs_startup_snapshot)");
    if std::env::var_os("CARGO_FEATURE_NATIVE_ADDONS").is_some() {
        let flag = std::env::var("DEP_VAELJS_NODE_API_EXPORT_FLAG").expect("Node-API export flag");
        println!("cargo:rustc-link-arg-tests={flag}");
    }
    #[cfg(feature = "startup-snapshot")]
    startup_main();
}

/// Runs snapshot generation when the host/target match exactly and the
/// target is not a wasm target (`wasm32` or `wasm64`).
#[cfg(feature = "startup-snapshot")]
fn startup_main() {
    if std::env::var_os("CARGO_FEATURE_STARTUP_SNAPSHOT").is_none() {
        return;
    }
    let host = std::env::var("HOST").unwrap_or_default();
    let target = std::env::var("TARGET").unwrap_or_default();
    let target_arch = target.split('-').next().unwrap_or_default();
    if host.is_empty() || host != target || target_arch == "wasm32" || target_arch == "wasm64" {
        return;
    }
    match generate(&target) {
        Ok(()) => {
            println!("cargo:rustc-cfg=vaeljs_startup_snapshot");
        }
        Err(message) => {
            println!("cargo:warning=vaeljs-core startup snapshot skipped: {message}");
        }
    }
}

/// Returns the set of enabled `vaeljs-core` features.
#[cfg(feature = "startup-snapshot")]
fn enabled_features() -> HashSet<String> {
    let mut set = HashSet::new();
    for feature in ALL_FEATURES {
        let var = format!("CARGO_FEATURE_{}", feature.to_uppercase().replace('-', "_"));
        if std::env::var_os(var).is_some() {
            set.insert((*feature).to_owned());
        }
    }
    set
}

#[cfg(feature = "startup-snapshot")]
fn generate(target: &str) -> Result<(), String> {
    let features = enabled_features();
    let p1: HashSet<String> = PROFILE_P1.iter().map(|s| (*s).to_owned()).collect();
    let mut p2 = p1.clone();
    p2.insert("repl".to_owned());
    if features != p1 && features != p2 {
        return Err("non-canonical feature set".to_owned());
    }
    let target_cfg = snapshot_verify::TargetCfg::from_env(target);
    if target_cfg.is_wasm() {
        return Err("wasm target excluded from startup snapshot".to_owned());
    }
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    snapshot_verify::verify_snapshot(&manifest_dir, &features, &target_cfg)?;

    // Warmup: evaluate the policy-free factory/installer *definitions* and
    // park them on the global object for the runtime to retrieve and call
    // with real host arguments. Nothing is invoked, so no ops execute and
    // no runtime option (permissions, blocked builtins, env, cwd) can be
    // captured by the snapshot.
    let warmup: &'static str = Box::leak(
        format!(
            "globalThis.__vaelSnapNodeFactory = {};\nglobalThis.__vaelSnapWebPlatform = {};\nglobalThis.__vaelSnapConsoleInstaller = {};\n",
            vaeljs_node_core::NODE_COMPAT_CORE_FACTORY_SOURCE,
            vaeljs_builtins::web_intrinsics::WEB_PLATFORM_JS,
            vaeljs_builtins::console::INSTALLER_SOURCE,
        )
        .into_boxed_str(),
    );
    let output = deno_core::snapshot::create_snapshot(
        deno_core::snapshot::CreateSnapshotOptions {
            cargo_manifest_dir: env!("CARGO_MANIFEST_DIR"),
            startup_snapshot: None,
            skip_op_registration: false,
            extensions: vaeljs_snapshot_stub_extensions(),
            extension_transpiler: None,
            with_runtime_cb: None,
        },
        Some(warmup),
    )
    .map_err(|err| format!("create_snapshot failed: {err}"))?;
    let out_dir = PathBuf::from(std::env::var_os("OUT_DIR").expect("OUT_DIR"));
    std::fs::write(out_dir.join("startup-snapshot.bin"), &output.output)
        .map_err(|err| format!("write snapshot: {err}"))?;
    for file in &output.files_loaded_during_snapshot {
        println!("cargo:rerun-if-changed={}", file.display());
    }
    println!("cargo:rerun-if-changed=snapshot_stubs.rs");
    println!("cargo:rerun-if-changed=src");
    // The baked factory sources live in sibling crates; rerun (instead
    // of serving a stale snapshot) when they change.
    println!("cargo:rerun-if-changed=../vaeljs-node-core/src");
    println!("cargo:rerun-if-changed=../vaeljs-builtins/src");
    Ok(())
}

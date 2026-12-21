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
//! little-endian 64-bit target. A warmup script bakes the policy-free
//! factory *definitions* (node-compat core factory, Web platform
//! installer, console installer) as functions for the runtime to call
//! with real host arguments, and invokes each once against inert stub
//! hosts so V8 compiles (rather than lazy-parses) the inner JS into
//! the snapshot (W3-1). Warmup results are discarded and temporarily
//! installed globals deleted, so no permissions, blocked-builtin
//! lists, environment, or other runtime options are captured; those
//! are applied strictly after snapshot restore by the runtime,
//! exactly as on the source path.
//!
//! Generation failures are non-fatal: the cfg is not emitted and the
//! runtime evaluates source as before.

#[cfg(feature = "startup-snapshot")]
use std::collections::HashSet;
#[cfg(feature = "startup-snapshot")]
use std::path::Path;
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
    // Snapshot inputs outside the `src` rerun dir or re-parsed by
    // `generate` must retrigger snapshot generation rather than
    // leaving a stale snapshot in an incremental build.
    println!("cargo:rerun-if-changed=../vaeljs-std/src/crypto/hash.rs");
    println!("cargo:rerun-if-changed=src/node_compat_bootstrap.js");
    println!("cargo:rerun-if-changed=src/npm_cjs_bootstrap.js");
    println!("cargo:rerun-if-changed=src/web_platform.rs");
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

/// Extracts the canonical V8 host property names from the
/// `build_v8_node_bootstrap` template in
/// `src/node_compat_bootstrap.js`: the keys of the
/// `const host = { ... }` literal (colon entries and shorthand
/// entries at the literal's 8-space indent), plus every
/// `host.<name> = ...` assignment before `Object.freeze(host)` (the
/// conditional `ffi*` block and the `createRequire` /
/// `bootstrapConsole` fixups). Sorted and deduplicated.
#[cfg(feature = "startup-snapshot")]
fn v8_host_keys(manifest_dir: &Path) -> Result<Vec<String>, String> {
    let source = std::fs::read_to_string(manifest_dir.join("src/node_compat_bootstrap.js"))
        .map_err(|err| format!("read node_compat_bootstrap.js for host keys: {err}"))?;
    let start = source
        .find("const host = {")
        .ok_or_else(|| "V8 host object literal not found in node_compat_bootstrap.js".to_owned())?;
    let rest = &source[start..];
    let end = rest
        .find("\n    };\n")
        .ok_or_else(|| "V8 host object literal terminator not found".to_owned())?;
    fn ident(text: &str) -> &str {
        let len = text
            .find(|ch: char| !(ch.is_ascii_alphanumeric() || ch == '_' || ch == '$'))
            .unwrap_or(text.len());
        &text[..len]
    }
    let mut keys = HashSet::new();
    for line in rest[..end].lines() {
        // Host entries sit at exactly 8 spaces of indent in the
        // format-string source; deeper lines are nested literals or
        // arrow-function bodies and must not be mistaken for keys.
        if !line.starts_with("        ") || line.starts_with("         ") {
            continue;
        }
        let entry = &line[8..];
        let name = ident(entry);
        if name.is_empty() {
            continue;
        }
        let after = entry[name.len()..].trim_start();
        if after.starts_with(':') || after.starts_with(',') {
            keys.insert(name.to_owned());
        }
    }
    let freeze = rest
        .find("Object.freeze(host)")
        .ok_or_else(|| "Object.freeze(host) not found in node_compat_bootstrap.js".to_owned())?;
    let mut scan = &rest[..freeze];
    while let Some(pos) = scan.find("host.") {
        let after = &scan[pos + "host.".len()..];
        let name = ident(after);
        if !name.is_empty() {
            let tail = after[name.len()..].trim_start();
            if tail.starts_with('=') && !tail.starts_with("==") {
                keys.insert(name.to_owned());
            }
        }
        scan = after;
    }
    // `nativeOpen` is present-but-undefined on the canonical host
    // whenever the `native-addons` extension is absent, and the
    // startup snapshot is never used with that feature (the runtime
    // snapshot gate excludes it, and the canonical snapshot profiles
    // P1/P2 do not include it). Delegating it would capture a truthy
    // delegate for a binding that is always undefined on the snapshot
    // path, breaking the `ERR_NATIVE_NOT_BUILT` dlopen probe; like
    // every other absent optional binding it must read as undefined.
    keys.remove("nativeOpen");
    let mut keys: Vec<String> = keys.into_iter().collect();
    keys.sort();
    if keys.len() < 100 {
        return Err(format!(
            "parsed only {} V8 host keys; refusing to bake a truncated allowlist",
            keys.len()
        ));
    }
    Ok(keys)
}

/// Extracts the snapshot web-platform expression from
/// `bootstrap_snapshot` in `src/web_platform.rs`, parameterizing
/// the crypto flag as `__config.allowWebCrypto` for the baked
/// node-bootstrap wrapper. The two numeric format placeholders are
/// resolved from their defining constants; any drift is an error
/// (snapshot skipped, source fallback) rather than a wrong bake.
#[cfg(feature = "startup-snapshot")]
fn snapshot_web_platform_expr(manifest_dir: &Path) -> Result<String, String> {
    let source = std::fs::read_to_string(manifest_dir.join("src/web_platform.rs"))
        .map_err(|err| format!("read web_platform.rs for snapshot platform expr: {err}"))?;
    let start = source
        .find("((ops) => __vaelSnapWebPlatformFn({{")
        .ok_or_else(|| "bootstrap_snapshot expression not found in web_platform.rs".to_owned())?;
    let end_marker = "}}, {allow_crypto}))(Deno.core.ops)";
    let end = source[start..]
        .find(end_marker)
        .map(|offset| start + offset + end_marker.len())
        .ok_or_else(|| "bootstrap_snapshot expression terminator not found".to_owned())?;
    // `MAX_HMAC_KEY_BYTES` lives in vaeljs-std (not a build
    // dependency): parse its simple `a * b` literal definition.
    let hash_source =
        std::fs::read_to_string(manifest_dir.join("../vaeljs-std/src/crypto/hash.rs"))
            .map_err(|err| format!("read vaeljs-std crypto hash source: {err}"))?;
    let hmac_decl = hash_source
        .find("pub const MAX_HMAC_KEY_BYTES: usize = ")
        .ok_or_else(|| "MAX_HMAC_KEY_BYTES definition not found".to_owned())?;
    let hmac_expr = &hash_source[hmac_decl + "pub const MAX_HMAC_KEY_BYTES: usize = ".len()..];
    let hmac_expr = &hmac_expr[..hmac_expr
        .find(';')
        .ok_or_else(|| "MAX_HMAC_KEY_BYTES terminator not found".to_owned())?];
    let mut max_hmac_key_bytes: u64 = 1;
    for part in hmac_expr.split('*') {
        let value: u64 = part
            .trim()
            .replace('_', "")
            .parse()
            .map_err(|_| "MAX_HMAC_KEY_BYTES is not a simple product of literals".to_owned())?;
        max_hmac_key_bytes = max_hmac_key_bytes
            .checked_mul(value)
            .ok_or_else(|| "MAX_HMAC_KEY_BYTES overflow".to_owned())?;
    }
    let segment = &source[start..end];
    Ok(segment
        .replace("{allow_crypto}", "\u{1}ALLOW_WEB_CRYPTO\u{2}")
        .replace(
            "{MAX_TEXT_DECODE_BYTES}",
            &vaeljs_builtins::web_intrinsics::MAX_TEXT_DECODE_BYTES.to_string(),
        )
        .replace("{MAX_HMAC_KEY_BYTES}", &max_hmac_key_bytes.to_string())
        .replace("{{", "{")
        .replace("}}", "}")
        .replace("\u{1}ALLOW_WEB_CRYPTO\u{2}", "__config.allowWebCrypto"))
}

/// Builds the snapshot variant of the V8 node bootstrap wrapper
/// from the shared template (`src/node_compat_bootstrap.js`):
/// signature gains a `__config` parameter (blocked builtins, ffi,
/// fs-permission fast path, web-crypto — all applied post-snapshot
/// by the runtime), the factory/web-platform become the snapshot
/// binders, and every compile-time token is resolved from this
/// build's feature/target configuration exactly as
/// `build_v8_node_bootstrap` resolves them at runtime. Any
/// leftover token is an error (snapshot skipped).
#[cfg(feature = "startup-snapshot")]
fn snapshot_node_bootstrap(manifest_dir: &Path) -> Result<String, String> {
    let template = std::fs::read_to_string(manifest_dir.join("src/node_compat_bootstrap.js"))
        .map_err(|err| format!("read node_compat_bootstrap.js: {err}"))?;
    let web_platform = snapshot_web_platform_expr(manifest_dir)?;
    let quic_enabled = cfg!(all(feature = "node-quic", not(target_arch = "wasm32")));
    let web_fetch_available = cfg!(all(feature = "vael-fetch", not(target_arch = "wasm32")));
    // Mirrors `vaeljs_ffi::types::CHAR_UNSIGNED` (build host ==
    // target here; snapshot generation refuses wasm targets).
    let char_signed = if cfg!(all(feature = "node-ffi", not(target_arch = "wasm32"))) {
        !cfg!(all(
            any(
                target_os = "linux",
                target_os = "android",
                target_os = "freebsd"
            ),
            any(
                target_arch = "aarch64",
                target_arch = "arm",
                target_arch = "riscv32",
                target_arch = "riscv64"
            )
        ))
    } else {
        true
    };
    let user_agent = format!("{:?}", format!("VaelJS/{}", env!("CARGO_PKG_VERSION")));
    let out = template
        .replace("__CONFIG_PARAM__", ", __config")
        .replace("__POLICY_SOURCE__", "__config")
        .replace("__WEB_FETCH_AVAILABLE__", &web_fetch_available.to_string())
        .replace("__QUIC_ENABLED__", &quic_enabled.to_string())
        .replace("__CHAR_SIGNED__", &char_signed.to_string())
        .replace("__NAVIGATOR_USER_AGENT__", &user_agent)
        .replace("__CJS_HOOK__", "")
        .replace("__WEB_PLATFORM_SNAP__", &web_platform)
        .replace("__WEB_PLATFORM__", &web_platform)
        .replace("__FACTORY__", "__vaelSnapFactory");
    for token in [
        "__CONFIG_PARAM__",
        "__POLICY_SOURCE__",
        "__WEB_FETCH_AVAILABLE__",
        "__QUIC_ENABLED__",
        "__CHAR_SIGNED__",
        "__NAVIGATOR_USER_AGENT__",
        "__CJS_HOOK__",
        "__WEB_PLATFORM_SNAP__",
        "__WEB_PLATFORM__",
        "__FACTORY__",
    ] {
        if out.contains(token) {
            return Err(format!("snapshot node bootstrap still contains {token}"));
        }
    }
    if !out.starts_with("function __vaelNodeBootstrap(promiseHooks, __config) {") {
        return Err("snapshot node bootstrap signature drifted".to_owned());
    }
    Ok(out)
}

/// Builds the baked Web-globals installer factory: the shared
/// `WEB_GLOBALS_INSTALL_SOURCE` with the AbortSignal fs-hook
/// injection extracted verbatim from `install_web_globals` in
/// `src/node_compat.rs`, so the baked factory can never drift
/// from the source-path installer.
#[cfg(feature = "startup-snapshot")]
fn snapshot_web_globals_factory(manifest_dir: &Path) -> Result<String, String> {
    let compat = std::fs::read_to_string(manifest_dir.join("src/node_compat.rs"))
        .map_err(|err| format!("read node_compat.rs for web-globals hook: {err}"))?;
    let hook_start = compat
        .find("r#\"globalThis.__vaelFsSignalHooks(")
        .map(|offset| offset + "r#\"".len())
        .ok_or_else(|| "fs signal hook injection not found in node_compat.rs".to_owned())?;
    let hook_end = compat[hook_start..]
        .find("\"#")
        .map(|offset| hook_start + offset)
        .ok_or_else(|| "fs signal hook injection terminator not found".to_owned())?;
    let replacement = &compat[hook_start..hook_end];
    let anchor = "class AbortSignal extends EventTarget {";
    if !replacement.contains(anchor) {
        return Err("fs signal hook injection lost its AbortSignal anchor".to_owned());
    }
    let factory = vaeljs_node_core::WEB_GLOBALS_INSTALL_SOURCE;
    if !factory.contains(anchor) {
        return Err("WEB_GLOBALS_INSTALL_SOURCE lost its AbortSignal anchor".to_owned());
    }
    Ok(factory.replace(anchor, replacement))
}

/// Builds the baked CJS runtime bootstrap function from the
/// shared template (`src/npm_cjs_bootstrap.js`) with the factory
/// substituted. The capability token stays a runtime argument.
#[cfg(feature = "startup-snapshot")]
fn snapshot_cjs_bootstrap(manifest_dir: &Path) -> Result<String, String> {
    let template = std::fs::read_to_string(manifest_dir.join("src/npm_cjs_bootstrap.js"))
        .map_err(|err| format!("read npm_cjs_bootstrap.js: {err}"))?;
    if !template.contains("__FACTORY__") {
        return Err("npm_cjs_bootstrap.js lost its __FACTORY__ token".to_owned());
    }
    Ok(template.replace("__FACTORY__", vaeljs_node_core::NPM_CJS_RUNTIME_SOURCE))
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

    // Warmup (W3-1): evaluate the policy-free factory/installer
    // *definitions* and park them on the global object for the runtime to
    // retrieve and call with real host arguments. Defining alone left
    // ~1.2 MB of inner JS lazy-parsed, so every cold start paid full
    // parse+compile. The factories/installers are therefore also
    // *invoked once* here against inert stub hosts (plain JS stubs and
    // the snapshot's inert stub ops): V8 instantiates and compiles the
    // inner functions/classes, and the resulting bytecode is serialized
    // into the snapshot reachable from the retained factory functions.
    // The web platform and node-compat core factory additionally keep
    // their constructed results: the retained globals are replaced by
    // Phase-B binders that, at runtime, point delegating stub hosts /
    // loadGroup at the real host arguments and return the prebuilt
    // platform/root (falling back to the raw factory when construction
    // failed here). Stub hosts return target-correct constants for the
    // few structured values the factory captures at construction
    // (`osInfo`/`pathInfo`/`processInfo`/`osDevNull`); no permission,
    // blocked-builtin list, env, cwd, or other runtime option is baked
    // in — blocked builtins are still applied post-restore via
    // `__vaelSetBlockedBuiltins`, and the console installer, vael shim,
    // `Vael.permissions`, env/fs/net state, and the SharedArrayBuffer
    // capture in `build_v8_node_bootstrap` all stay post-snapshot, as
    // do caller-supplied console shims. Warmup failures are swallowed
    // per block: a partial invocation still compiles everything it
    // reached, and a full failure degrades to the previous lazy
    // behaviour for that block only (the retained definitions remain
    // usable).
    let mut warmup_src = String::with_capacity(
        vaeljs_node_core::NODE_COMPAT_CORE_FACTORY_SOURCE.len()
            + vaeljs_builtins::web_intrinsics::WEB_PLATFORM_JS.len()
            + vaeljs_builtins::console::INSTALLER_SOURCE.len()
            + 8192,
    );
    warmup_src.push_str("globalThis.__vaelSnapNodeFactory = ");
    warmup_src.push_str(vaeljs_node_core::NODE_COMPAT_CORE_FACTORY_SOURCE);
    warmup_src.push_str(";\nglobalThis.__vaelSnapWebPlatform = ");
    warmup_src.push_str(vaeljs_builtins::web_intrinsics::WEB_PLATFORM_JS);
    warmup_src.push_str(";\nglobalThis.__vaelSnapConsoleInstaller = ");
    warmup_src.push_str(vaeljs_builtins::console::INSTALLER_SOURCE);
    // W3-1: bake the substituted `<vaeljs:builtins>` shim as a callable
    // function (its trailing IIFE invocation stripped) so the runtime
    // calls pre-parsed bytecode instead of parsing ~360 KB of source on
    // every cold start. It is deliberately NOT invoked here: executing
    // it would install the non-configurable `Vael` global (including
    // the `Vael.permissions` facade) against stub ops. The runtime
    // invokes it strictly post-snapshot with real ops and policy.
    let shim_source = snapshot_verify::canonical_vael_shim(&manifest_dir, &features, &target_cfg)?;
    let shim_fn = shim_source
        .trim_end()
        .strip_suffix("();")
        .ok_or_else(|| "canonical vael shim does not end with an IIFE call".to_owned())?;
    warmup_src.push_str(";\nglobalThis.__vaelSnapBuiltinsFn = ");
    warmup_src.push_str(shim_fn);
    // W4-1: bake the remaining per-boot parsed sources as
    // define-only functions (never invoked here): the Web-globals
    // installer (~107 KB), the V8 node bootstrap wrapper (~69 KB,
    // parameterized by a runtime `__config` object), and the CJS
    // runtime bootstrap (~57 KB factory). The runtime invokes each
    // strictly post-snapshot with real ops/policy and deletes the
    // baked global first, exactly like the shim/console above.
    warmup_src.push_str(";\nglobalThis.__vaelSnapInstallWebGlobals = ");
    warmup_src.push_str(&snapshot_web_globals_factory(&manifest_dir)?);
    warmup_src.push_str(";\nglobalThis.__vaelSnapNodeBootstrap = ");
    warmup_src.push_str(&snapshot_node_bootstrap(&manifest_dir)?);
    warmup_src.push_str(";\nglobalThis.__vaelSnapCjsBootstrap = ");
    warmup_src.push_str(&snapshot_cjs_bootstrap(&manifest_dir)?);
    // W6-1: bake the early-bootstrap promise-hooks multiplexer and the
    // `__vael_get_own` helper as define-only functions. They are
    // invoked strictly post-snapshot (pre-guest) by the runtime's
    // snapshot early script, so every capture still happens against
    // the real runtime; baking only removes the per-startup parse.
    // The multiplexer is deliberately NOT invoked here: calling it
    // would register build-time hooks with `setPromiseHooks` (which
    // appends) in the snapshot.
    warmup_src.push_str(";\nglobalThis.__vaelSnapEarlyFn = (register) => { const carrier = ");
    warmup_src.push_str(vaeljs_builtins::PROMISE_HOOKS_CARRIER_SOURCE);
    warmup_src.push_str(";\n");
    // The build-time preparation call below must not register hooks:
    // `setPromiseHooks` appends, so a build-time registration would
    // persist in the snapshot alongside the runtime one.
    let registry_source = vaeljs_builtins::PROMISE_HOOKS_REGISTRY_SOURCE.replace(
        "\n            setPromiseHooks(\n",
        "\n            if (register) setPromiseHooks(\n",
    );
    if registry_source == vaeljs_builtins::PROMISE_HOOKS_REGISTRY_SOURCE {
        return Err("promise-hooks registry setPromiseHooks call anchor not found".to_owned());
    }
    warmup_src.push_str(&registry_source);
    warmup_src.push_str(
        "};\nglobalThis.__vaelSnapGetOwnFn = (() => { const apply = Reflect.apply; const hasOwn = Object.prototype.hasOwnProperty; return (m, key) => m != null && apply(hasOwn, m, [key]) ? m[key] : undefined; })()",
    );
    warmup_src.push_str(
        r#";
try {
    const __call = Function.prototype.call;
    const __uncurry = (fn) => __call.bind(fn);
    const __ctarget = {};
    globalThis.console = __ctarget;
    const __chost = {
        print: Deno.core.print,
        target: __ctarget,
        isProxy: Deno.core.ops.op_vael_console_is_proxy,
        getRegExpParts: Deno.core.ops.op_vael_console_regexp_parts,
        ownKeysBounded: Deno.core.ops.op_vael_console_own_keys,
        isError: Deno.core.ops.op_vael_console_is_error,
        stringCharCodeAt: __uncurry(String.prototype.charCodeAt),
        stringSlice: __uncurry(String.prototype.slice),
        stringIndexOf: __uncurry(String.prototype.indexOf),
        stringToUpperCase: __uncurry(String.prototype.toUpperCase),
        arrayJoin: __uncurry(Array.prototype.join),
    };
    globalThis.__vaelSnapConsoleInstaller(__chost);
    __chost.getRegExpParts(/./);
} catch (__e) {}
try {
    const __snapConsole = globalThis.console;
    const __stubFn = function () { return __stubObj; };
    const __stubObj = new Proxy(function () {}, {
        get(_t, prop) {
            if (prop === Symbol.toPrimitive) return () => 0;
            if (prop === Symbol.iterator) return function* () {};
            if (prop === "then" || prop === "toJSON") return undefined;
            if (prop === "length") return 0;
            return __stubFn;
        },
        apply() { return __stubObj; },
        construct() { return __stubObj; },
    });
    // Delegating stubs: at build time they return the inert stub
    // object; after snapshot restore the Phase-B binders below point
    // them at the real runtime host/web-ops, so every closure the
    // preconstructed modules captured at build time reaches real ops.
    // Fail-open stub returns are confined to the build-time warmup:
    // once Phase-A finishes (`__inWarmup = false` below), a missing
    // host binding throws instead of silently returning a truthy stub.
    let __inWarmup = true;
    // `Reflect.apply`, not spread calls: `h[prop](...args)` performs
    // iterator-protocol spread over the rest array, which consults
    // the guest-poisonable `Array.prototype[Symbol.iterator]` at call
    // time and would scramble the argument list under poison.
    const __reflectApply = Reflect.apply;
    const __delegate = (ref, prop) => (...args) => {
        const h = ref.current;
        if (h && typeof h[prop] === "function") return __reflectApply(h[prop], h, args);
        if (!__inWarmup) {
            throw new TypeError("snapshot host binding unavailable: " + String(prop));
        }
        return __stubObj;
    };
    const __webHostRef = { __proto__: null, current: null };
    const __parsed = () => ({
        __proto__: null, href: "http://127.0.0.1/", origin: "http://127.0.0.1",
        protocol: "http:", username: "", password: "", host: "127.0.0.1",
        hostname: "127.0.0.1", port: "", pathname: "/", search: "", hash: "",
    });
    const __platformHost = {
        __proto__: null,
        encodeUtf8: __delegate(__webHostRef, "encodeUtf8"),
        decodeUtf8: __delegate(__webHostRef, "decodeUtf8"),
        maxTextDecodeBytes: 67108864,
        urlParse: (input, base) => {
            const h = __webHostRef.current;
            if (h && typeof h.urlParse === "function") return h.urlParse(input, base);
            if (!__inWarmup) throw new Error("snapshot host binding unavailable");
            const p = __parsed(); p.href = String(input); return p;
        },
        urlUpdate: (href, component, value) => {
            const h = __webHostRef.current;
            if (h && typeof h.urlUpdate === "function") return h.urlUpdate(href, component, value);
            if (!__inWarmup) throw new Error("snapshot host binding unavailable");
            const p = __parsed(); p.href = String(href); return p;
        },
        urlPatternSource: __delegate(__webHostRef, "urlPatternSource"),
        randomBytes: __delegate(__webHostRef, "randomBytes"),
        digest: __delegate(__webHostRef, "digest"),
        hmac: __delegate(__webHostRef, "hmac"),
        verifyHmac: __delegate(__webHostRef, "verifyHmac"),
        maxHmacKeyBytes: 1048576,
    };
    const __rawWebPlatform = globalThis.__vaelSnapWebPlatform;
    const __prebuiltPlatform = __rawWebPlatform(__platformHost, true);
    globalThis.__vaelSnapWebPlatform = (ops, allowCrypto) => {
        // The prebuilt platform's crypto delegates (randomBytes/digest/
        // hmac/verifyHmac) reach real ops only through `__webHostRef`,
        // so arm it strictly inside the allowCrypto branch: with
        // crypto disallowed the delegates must never become live.
        if (allowCrypto) {
            __webHostRef.current = ops;
            // The build-time realm has no `SharedArrayBuffer` global, so
            // `sabByteLengthOf` in the web-platform factory is still
            // null; capture it now (before any guest code) so
            // TextDecoder SAB decode/length-pinning works post-restore.
            try {
                const __captureSab = __prebuiltPlatform.__vaelCaptureSabByteLengthOf;
                if (typeof __captureSab === "function") __captureSab();
            } catch (__e) {}
            return __prebuiltPlatform;
        }
        __webHostRef.current = null;
        for (const __k of ["Crypto", "CryptoKey", "SubtleCrypto", "crypto"]) {
            try { delete globalThis[__k]; } catch (__e) {}
        }
        return __rawWebPlatform(ops, allowCrypto);
    };
    try { new URL("http://127.0.0.1/"); } catch (__e) {}
    const __realHost = { __proto__: null, current: null };
    const __realLoadGroup = { current: null };
    const __stubPromiseHooks = { __proto__: null };
    const __hostTarget = {
        __proto__: null,
        isV8: true, hasTimers: true, hasFsPromises: true,
        hasAsyncZlib: true, hasAsyncCrypto: true, hasAsyncChildProcess: true,
        blockedBuiltins: [], promiseHooks: __stubPromiseHooks,
        webFetchAvailable: __SNAP_HAS_FETCH__,
        bootstrapConsole: globalThis.console, workerBroadcastMode: "value",
        navigatorUserAgent: __SNAP_USER_AGENT__, hasQuic: __SNAP_HAS_QUIC__,
        // Construction-time structured host reads: the factory captures
        // these results into module objects (osMeta/pathInfo/procMeta),
        // so they must carry target-correct constants (injected by
        // build.rs from the target triple) rather than stub values.
        // Dynamic probes (type/machine/cpus) stay empty here exactly as
        // in checked mode; on-demand ops serve them at runtime.
        osInfo: () => ({
            platform: __SNAP_NODE_PLATFORM__, arch: __SNAP_NODE_ARCH__,
            EOL: __SNAP_IS_WINDOWS__ ? "\r\n" : "\n",
            endianness: __SNAP_ENDIANNESS__, type: "", machine: "", cpusCount: 0,
        }),
        pathInfo: () => ({
            sep: __SNAP_IS_WINDOWS__ ? "\\" : "/",
            delimiter: __SNAP_IS_WINDOWS__ ? ";" : ":",
            isWindows: __SNAP_IS_WINDOWS__,
        }),
        osDevNull: () => __SNAP_IS_WINDOWS__ ? "\\\\.\\nul" : "/dev/null",
        processInfo: () => ({
            platform: __SNAP_NODE_PLATFORM__, arch: __SNAP_NODE_ARCH__,
            pid: 0, argv: [], execArgv: [], execPath: "", version: "v22.0.0",
            versions: {
                __proto__: null, node: "22.0.0",
                vjs: __SNAP_PKG_VERSION__, v8: __SNAP_V8_VERSION__,
            },
            stdinIsTTY: false, stdoutIsTTY: false, stderrIsTTY: false,
            hasUnixIdentity: !__SNAP_IS_WINDOWS__,
        }),
    };
    const __hostKeys = new Set(__SNAP_HOST_KEYS__);
    const __delegateCache = Object.create(null);
    const __host = new Proxy(__hostTarget, {
        get(target, prop) {
            if (typeof prop !== "string" || prop === "then") return undefined;
            if (prop in target) return target[prop];
            const real = __realHost.current;
            if (real) {
                // Bound: absence must stay absence so feature checks
                // (`typeof host.vmCreate === "function"`) keep working
                // for lazy groups; fields captured at build time
                // already hold delegating functions.
                return prop in real ? real[prop] : undefined;
            }
            // Unbound after warmup (e.g. the binder fell back to the
            // raw factory, but snapshot-installed `Promise.prototype.then`
            // / `queueMicrotask` wrappers from the prebuilt root still
            // probe optional host bindings): absence must stay
            // absence here too, never a delegating stub function.
            if (!__inWarmup) return undefined;
            // During warmup, only properties that actually exist on
            // the canonical V8 host (`build_v8_node_bootstrap` in
            // `src/node_compat.rs`, injected above as
            // `__SNAP_HOST_KEYS__`) may be captured as delegating
            // functions. Optional bindings the V8 host does not
            // provide (e.g. Lite-only `workerChannelCreate`,
            // `workerSpawn`, `_runBuiltinSync`, `vmCreate`) must
            // read as `undefined` here exactly as they do on the
            // source path: otherwise `typeof host.X === "function"`
            // probes at factory construction capture a truthy
            // delegate that later throws "snapshot host binding
            // unavailable" instead of taking the absent-feature
            // fallback.
            if (!__hostKeys.has(prop)) return undefined;
            let fn = __delegateCache[prop];
            if (!fn) fn = __delegateCache[prop] = __delegate(__realHost, prop);
            return fn;
        },
        set(target, prop, value) {
            // Preserve mutations made through the proxy (e.g.
            // `host.fsWatch = ...` from a lazy group, or a bootstrap
            // assigning `host._runBuiltinSync`): record them on the
            // target -- checked first by `get` above -- and forward
            // to the bound real host when there is one.
            target[prop] = value;
            const real = __realHost.current;
            if (real) {
                try { real[prop] = value; } catch (__e) {}
            }
            return true;
        },
        has(target, prop) {
            if (typeof prop !== "string") return prop in target;
            if (prop in target) return true;
            const real = __realHost.current;
            if (real) return prop in real;
            // Unbound: mirror the `get` allowlist so `in` /
            // `hasOwn`-style probes agree with property reads.
            return __hostKeys.has(prop);
        },
    });
    const __loadGroup = (group) => {
        const lg = __realLoadGroup.current;
        return lg ? lg(group) : __stubObj;
    };
    const __rawFactory = globalThis.__vaelSnapNodeFactory;
    let __prebuiltRoot = null;
    try { __prebuiltRoot = __rawFactory(__host, __loadGroup, __prebuiltPlatform); } catch (__e) { __prebuiltRoot = null; }
    globalThis.__vaelSnapNodeFactory = (host, loadGroup, web) => {
        // The prebuilt root was constructed with allowCrypto=true, an
        // empty blocklist, and the build-time console. Returning it
        // when the runtime host asks for anything else would bypass
        // that policy (web crypto, `vael:crypto`, `node:timers/promises`,
        // `node:async_hooks`, caller-supplied console shims, ...):
        // fall back to the raw factory, which re-reads the real host.
        // `web !== __prebuiltPlatform` is the allowCrypto proof: the
        // Phase-B web binder above returns the prebuilt platform only
        // when crypto is allowed, and a fresh raw platform otherwise.
        // `__snapConsole` is the console the prebuilt root captured
        // its `bootstrapConsole` methods from at build time; any
        // other (runtime-installed or caller-supplied) console must
        // use the raw factory so console identity stays correct.
        if (
            !__prebuiltRoot
            || !web
            || web !== __prebuiltPlatform
            || typeof web.createCrypto !== "function"
            || !host
            || (host.blockedBuiltins && host.blockedBuiltins.length > 0)
            || host.bootstrapConsole !== __snapConsole
        ) {
            return __rawFactory(host, loadGroup, web);
        }
        __realHost.current = host;
        __realLoadGroup.current = loadGroup;
        try {
            for (const k of Reflect.ownKeys(host)) {
                if (k === "promiseHooks") continue;
                try { __hostTarget[k] = host[k]; } catch (__e) {}
            }
            const rp = host.promiseHooks;
            if (rp !== null && (typeof rp === "object" || typeof rp === "function")) {
                for (const k of Reflect.ownKeys(rp)) {
                    try { __stubPromiseHooks[k] = rp[k]; } catch (__e) {}
                }
            }
        } catch (__e) {}
        // Construction-time `processInfo`/hrtime captures in the
        // prebuilt root hold build-time stub values; refresh them
        // from the now-bound real host before any guest code runs.
        try {
            const __rebind = __prebuiltRoot.__vaelRebindProcessInfo;
            if (typeof __rebind === "function") __rebind();
        } catch (__e) {}
        return __prebuiltRoot;
    };
    // W6-1: invoke the node bootstrap wrapper once against inert stub
    // ops so V8 compiles its inner functions into the snapshot instead
    // of lazy-parsing them on every cold start (~1 ms). The result is
    // discarded: the runtime call is authoritative and rebinds every
    // delegate (real host, loadGroup, web ops, console) before guest
    // code runs. The two baked globals the wrapper deletes on entry
    // are restored afterwards so the runtime call observes the same
    // snapshot state as the define-only path did.
    try {
        const __snapFactorySave = globalThis.__vaelSnapNodeFactory;
        const __snapWebSave = globalThis.__vaelSnapWebPlatform;
        globalThis.__vaelSnapNodeBootstrap(__stubPromiseHooks, {
            blockedBuiltins: [], ffiEnabled: false,
            fsPermissionFastPath: false, allowWebCrypto: true,
        });
        globalThis.__vaelSnapNodeFactory = __snapFactorySave;
        globalThis.__vaelSnapWebPlatform = __snapWebSave;
    } catch (__e) {}
    // W6-1: invoke the web-globals installer once against the
    // prebuilt root so its classes/globals are constructed in the
    // snapshot instead of on every cold start (~0.5 ms). The values
    // installed are the prebuilt root's own core-module objects (the
    // same objects the runtime binder returns), so identity is
    // preserved. The fs signal hooks and http-inspect helper the
    // installer hands out during that invocation are retained in
    // `__vaelSnapWebGlobalsState` for the runtime to deliver to the
    // genuine shim sinks pre-guest; the runtime uses the prebuilt
    // globals only when its root is the prebuilt root (the binder
    // gate: no blocked builtins, crypto allowed, genuine console),
    // and otherwise rolls them back from the retained descriptors
    // and re-runs the installer against the real root.
    try {
        const __snapWebState = {
            __proto__: null,
            root: __prebuiltRoot,
            fsState: null,
            fsSubscribe: null,
            inspect: null,
            names: [],
            addedKeys: [],
            before: Object.create(null),
            installed: Object.create(null),
        };
        // Capture the full pre-invocation descriptor map locally
        // BEFORE installing the stub sinks below, but retain on the
        // state ONLY the keys the installer actually defines
        // (`addedKeys` plus descriptor-changed keys in `before`):
        // rollback must never restore `console`, a `__vaelSnap*`
        // global, a stub sink, or a warmup-stub value for a key the
        // runtime bootstrap already replaced with the real binding
        // (`URL`/`TextEncoder`/`TextDecoder`/`URLPattern`). The
        // retained `installed` descriptors let the runtime rollback
        // delete/restore only values still identical to the warmup
        // installer output, leaving runtime replacements untouched.
        const __snapBeforeAll = Object.create(null);
        for (const __k of Reflect.ownKeys(globalThis)) {
            __snapBeforeAll[__k] = Object.getOwnPropertyDescriptor(globalThis, __k);
        }
        globalThis.__vaelSnapWebGlobalsState = __snapWebState;
        globalThis.__vaelFsSignalHooks = (__s, __u) => {
            __snapWebState.fsState = __s;
            __snapWebState.fsSubscribe = __u;
        };
        globalThis.__vaelHttpInspectSink = (__fn) => { __snapWebState.inspect = __fn; };
        try {
            globalThis.__vaelSnapInstallWebGlobals(__prebuiltRoot);
        } finally {
            const __excluded = (__k) => __k === "console"
                || __k === "__vaelSnapWebGlobalsState"
                || __k === "__vaelFsSignalHooks"
                || __k === "__vaelHttpInspectSink"
                || (typeof __k === "string" && __k.startsWith("__vaelSnap"));
            const __descDiffers = (__a, __b) => !__a || !__b
                || __a.value !== __b.value || __a.get !== __b.get || __a.set !== __b.set
                || __a.writable !== __b.writable || __a.enumerable !== __b.enumerable
                || __a.configurable !== __b.configurable;
            const __afterKeys = Reflect.ownKeys(globalThis);
            __snapWebState.addedKeys = __afterKeys.filter(
                (__k) => !Object.prototype.hasOwnProperty.call(__snapBeforeAll, __k) && !__excluded(__k),
            );
            __snapWebState.names = __snapWebState.addedKeys;
            for (let __i = 0; __i < __afterKeys.length; __i++) {
                const __k = __afterKeys[__i];
                if (__excluded(__k)) continue;
                const __cur = Object.getOwnPropertyDescriptor(globalThis, __k);
                const __isAdded = !Object.prototype.hasOwnProperty.call(__snapBeforeAll, __k);
                const __isModified = !__isAdded && __descDiffers(__snapBeforeAll[__k], __cur);
                if (!__isAdded && !__isModified) continue;
                __snapWebState.installed[__k] = __cur;
                if (__isModified && __k !== "URL" && __k !== "TextEncoder"
                    && __k !== "TextDecoder" && __k !== "URLPattern") {
                    __snapWebState.before[__k] = __snapBeforeAll[__k];
                }
            }
        }
        delete globalThis.__vaelFsSignalHooks;
        delete globalThis.__vaelHttpInspectSink;
    } catch (__e) {}
    // W6-1: invoke the builtins shim once against stub ops so V8
    // compiles its inner functions into the snapshot instead of
    // lazy-parsing them on every cold start. The non-configurable
    // `Vael` definition is guarded (the runtime shim invocation is
    // authoritative and installs it against real ops/policy), the
    // native-entries globals are stubbed empty for the registry
    // spread, and every global effect is rolled back afterwards.
    try {
        const __beforeDescs2 = Object.create(null);
        for (const __k of Reflect.ownKeys(globalThis)) {
            __beforeDescs2[__k] = Object.getOwnPropertyDescriptor(globalThis, __k);
        }
        globalThis.__vaelNativeBuiltins = [];
        globalThis.__vaelNativeStrings = [];
        const __realDefine = Object.defineProperty;
        Object.defineProperty = function (target, key, desc) {
            if (target === globalThis && key === "Vael") return target;
            return __realDefine(target, key, desc);
        };
        try {
            globalThis.__vaelSnapBuiltinsFn();
        } catch (__e) {}
        Object.defineProperty = __realDefine;
        for (const __k of Reflect.ownKeys(globalThis)) {
            if (!Object.prototype.hasOwnProperty.call(__beforeDescs2, __k)) {
                try { delete globalThis[__k]; } catch (__e) {}
            }
        }
        for (const __k of Reflect.ownKeys(__beforeDescs2)) {
            try { Object.defineProperty(globalThis, __k, __beforeDescs2[__k]); } catch (__e) {}
        }
        delete globalThis.__vaelNativeBuiltins;
        delete globalThis.__vaelNativeStrings;
    } catch (__e) {}
    // Phase-A warmup is finished: delegating stubs must fail closed
    // from here on instead of returning the truthy stub object.
    __inWarmup = false;
} catch (__e) {}
"#,
    );
    // Inject target-correct constants for the construction-time host
    // stubs (see `__hostTarget` in the warmup script).
    let triple_parts: Vec<&str> = target.split('-').collect();
    let target_arch_raw = triple_parts.first().copied().unwrap_or_default();
    let node_platform = if target.contains("windows") {
        "win32"
    } else if target.contains("darwin") {
        "darwin"
    } else if target.contains("android") {
        // Before `linux`: Android triples also contain `linux`
        // (e.g. `aarch64-linux-android`), and Node reports `android`.
        "android"
    } else if target.contains("linux") {
        "linux"
    } else if target.contains("freebsd") {
        "freebsd"
    } else if target.contains("openbsd") {
        "openbsd"
    } else if target.contains("netbsd") {
        "netbsd"
    } else if target.contains("solaris") || target.contains("illumos") {
        "sunos"
    } else if target.contains("aix") {
        "aix"
    } else {
        triple_parts.get(2).copied().unwrap_or_default()
    };
    let node_arch = match target_arch_raw {
        "x86_64" => "x64",
        "aarch64" => "arm64",
        "x86" | "i686" | "i586" | "i386" => "ia32",
        "powerpc64" => "ppc64",
        "powerpc" => "ppc",
        "loongarch64" => "loong64",
        other => other,
    };
    let is_windows = node_platform == "win32";
    let endianness = if std::env::var("CARGO_CFG_TARGET_ENDIAN").as_deref() == Ok("big") {
        "BE"
    } else {
        "LE"
    };
    let user_agent = format!("VaelJS/{}", env!("CARGO_PKG_VERSION"));
    // Canonical V8 host property names for the warmup `__host` proxy
    // allowlist (see `__hostKeys` in the warmup script): parsed from
    // the real `build_v8_node_bootstrap` host object so the list can
    // never drift from the runtime host. A parse failure skips the
    // snapshot (source fallback) rather than baking a wrong allowlist.
    let host_keys = v8_host_keys(&manifest_dir)?;
    let mut host_keys_json = String::from("[");
    for (index, key) in host_keys.iter().enumerate() {
        if index > 0 {
            host_keys_json.push(',');
        }
        host_keys_json.push_str(&format!("\"{key}\""));
    }
    host_keys_json.push(']');
    let warmup_src = warmup_src
        .replace("__SNAP_NODE_PLATFORM__", &format!("\"{node_platform}\""))
        .replace("__SNAP_NODE_ARCH__", &format!("\"{node_arch}\""))
        .replace(
            "__SNAP_IS_WINDOWS__",
            if is_windows { "true" } else { "false" },
        )
        .replace("__SNAP_ENDIANNESS__", &format!("\"{endianness}\""))
        .replace("__SNAP_USER_AGENT__", &format!("\"{user_agent}\""))
        .replace(
            "__SNAP_PKG_VERSION__",
            &format!("\"{}\"", env!("CARGO_PKG_VERSION")),
        )
        .replace(
            "__SNAP_V8_VERSION__",
            &format!("\"{}\"", deno_core::v8::VERSION_STRING),
        )
        .replace(
            "__SNAP_HAS_QUIC__",
            if cfg!(feature = "node-quic") {
                "true"
            } else {
                "false"
            },
        )
        .replace(
            "__SNAP_HAS_FETCH__",
            if cfg!(feature = "vael-fetch") {
                "true"
            } else {
                "false"
            },
        )
        .replace("__SNAP_HOST_KEYS__", &host_keys_json);
    let warmup: &'static str = Box::leak(warmup_src.into_boxed_str());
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

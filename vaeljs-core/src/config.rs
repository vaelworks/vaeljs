//! V8 host ops for `vael:config` / `vael:config/keepass`.
//!
//! The shared JS facade (in `vaeljs-std`) resolves custom JS providers,
//! then passes one JSON descriptor string to `op_vael_config_load`. All
//! loading, merging, provenance, and secret marking lives in
//! [`vaeljs_std::config`]; these ops return its JSON envelope verbatim.
//!
//! Isolation: each op captures a [`vaeljs_std::config::ConfigRuntime`]
//! from `OpState`. When a worker environment store is installed, its
//! snapshot is the authoritative environment for env/dotenv sources —
//! the host process environment is never consulted. The async op
//! dispatches the native load onto Tokio's blocking pool so file I/O
//! and KeePass KDF work do not block the JS thread or timers.

#![forbid(unsafe_code)]

use std::cell::RefCell;
use std::rc::Rc;

use deno_core::{OpState, op2, v8};

/// Captures the runtime isolation port from `OpState`: a worker-purpose
/// environment store, when present, is authoritative for this load.
/// In checked mode the captured environment is filtered through
/// `env:read`, and missing permission state fails closed to an empty
/// environment (the host process environment is never consulted).
fn capture_runtime(state: &OpState) -> vaeljs_std::config::ConfigRuntime {
    let perm_fast = state
        .try_borrow::<crate::perm_state::PermissionRuntimeState>()
        .is_some_and(|perm| perm.is_unrestricted_fast_path());
    if perm_fast {
        #[cfg(any(
            feature = "vael-env",
            feature = "node-compat",
            feature = "vael-ansi",
            feature = "vael-fmt"
        ))]
        {
            if let Some(store) = state.try_borrow::<crate::runtime::WorkerEnvStore>() {
                return vaeljs_std::config::ConfigRuntime::with_env(store.entries_snapshot());
            }
        }
        return vaeljs_std::config::ConfigRuntime::process();
    }
    // Checked (or missing state): isolated, permission-filtered env. A
    // worker store, when installed, is authoritative (even when empty);
    // otherwise the process environment entries are the candidate set.
    #[allow(unused_mut)]
    let mut entries: Vec<(String, String)> = Vec::new();
    #[allow(unused_mut)]
    let mut has_store = false;
    #[cfg(any(
        feature = "vael-env",
        feature = "node-compat",
        feature = "vael-ansi",
        feature = "vael-fmt"
    ))]
    {
        if let Some(store) = state.try_borrow::<crate::runtime::WorkerEnvStore>() {
            entries = store.entries_snapshot();
            has_store = true;
        }
    }
    if !has_store {
        #[cfg(not(target_arch = "wasm32"))]
        {
            entries = vaeljs_std::env::process::to_object().into_iter().collect();
        }
    }
    let _ = has_store;
    let engine = state
        .try_borrow::<crate::perm_state::PermissionRuntimeState>()
        .map(|perm| std::sync::Arc::clone(&perm.engine));
    let filtered = match engine {
        Some(engine) => entries
            .into_iter()
            .filter(|(key, _)| {
                crate::perm_state::check_env(
                    &engine,
                    vaeljs_module_policy::permissions::EnvVerb::Read,
                    key,
                    "vael:config",
                    "load",
                )
                .is_ok()
            })
            .collect(),
        None => Vec::new(),
    };
    let mut runtime = vaeljs_std::config::ConfigRuntime::with_env(filtered);
    // Not the sealed fast path: any host-file fallback inside the
    // loader must use identity-bound checked reads (P6-07).
    runtime.checked_host_files = true;
    runtime
}

/// Checked-mode descriptor rewrite (Phase 6, P6-02/P6-06/P6-07):
/// every host file source `path` and KeePass
/// `keyFile`/`keyFilePath` must be a string passing `fs:read`; each
/// field is rewritten to the anchored canonical `PathBuf` returned
/// by the check (which also rejects symlink leaves/ancestors on
/// Unix), so a later `chdir` cannot divert the load to a denied
/// relative path. On Unix the checked bytes are additionally read
/// once through the no-follow checked reader and handed to the
/// loader as an in-memory file map, so authorization is bound to
/// the bytes actually parsed — the std loader never reopens the
/// host path (zero check-then-reopen TOCTOU, Rev #3). On non-Unix
/// targets file-backed sources fail closed in checked mode.
/// Non-string path fields and unparseable descriptors fail closed
/// with the loader's invalid-option envelope; genuine read failures
/// (missing file, over-cap, I/O) keep their own envelope codes
/// instead of being mislabeled as permission denials (Rev #6). On
/// the sealed fast path the input passes through untouched (and no
/// file map is installed).
fn config_rewritten_input(state: &OpState, input: &str) -> CheckedConfigInput {
    let perm = crate::perm_state::PermCheck::from_state(state);
    if perm.fast {
        return Ok((input.to_owned(), None, Vec::new()));
    }
    let mut parsed: serde_json::Value =
        serde_json::from_str(input).map_err(|_| config_invalid_envelope())?;
    let sources = parsed
        .get_mut("sources")
        .and_then(|v| v.as_array_mut())
        .ok_or_else(config_invalid_envelope)?;
    #[allow(unused_mut)]
    let mut checked_files: std::collections::BTreeMap<String, Vec<u8>> =
        std::collections::BTreeMap::new();
    let mut checked_paths: Vec<String> = Vec::new();
    let mut has_file_source = false;
    for source in sources.iter_mut() {
        let Some(obj) = source.as_object_mut() else {
            continue;
        };
        let kind = obj
            .get("kind")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_owned();
        let is_file_kind = matches!(
            kind.as_str(),
            "json" | "jsonc" | "yaml" | "toml" | "dotenv" | "keepass" | "file"
        );
        let mut keys: Vec<&str> = Vec::new();
        if is_file_kind || (obj.contains_key("path") && kind != "map" && kind != "env") {
            keys.push("path");
        }
        // Both KeePass key-file spellings are host reads (P6-02).
        for key in ["keyFile", "keyFilePath"] {
            if obj.contains_key(key) {
                keys.push(key);
            }
        }
        if !keys.is_empty() {
            has_file_source = true;
        }
        let optional = obj
            .get("optional")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let cap = obj
            .get("maxBytes")
            .and_then(|v| v.as_u64())
            .map(|n| {
                usize::try_from(
                    n.min(u64::try_from(vaeljs_std::config::MAX_BYTES_CEILING).unwrap_or(u64::MAX)),
                )
                .unwrap_or(vaeljs_std::config::MAX_BYTES_CEILING)
            })
            .unwrap_or(vaeljs_std::config::DEFAULT_MAX_BYTES);
        for key in keys {
            let raw = obj
                .get(key)
                .and_then(|v| v.as_str())
                .ok_or_else(config_invalid_envelope)?
                .to_owned();
            let resolved = perm
                .check_fs(
                    vaeljs_module_policy::permissions::FsVerb::Read,
                    &raw,
                    "vael:config",
                    "load",
                )
                .map_err(|_| CONFIG_PERMISSION_DENIED_ENVELOPE.to_owned())?;
            let resolved_text = resolved.to_string_lossy().into_owned();
            checked_paths.push(resolved_text.clone());
            #[cfg(unix)]
            {
                use vaeljs_std::fs::FsErrorCode;
                match vaeljs_std::fs::read_file_checked_nofollow(
                    &resolved,
                    vaeljs_std::fs::ReadOptions {
                        max_bytes: Some(cap as u64),
                    },
                ) {
                    Ok(bytes) => {
                        checked_files.insert(resolved_text.clone(), bytes);
                    }
                    Err(err) if optional && err.code() == FsErrorCode::NotFound => {
                        // Optional missing source: leave it absent
                        // from the map; the loader treats an absent
                        // optional file as an empty layer.
                    }
                    // Real missing-file / I/O / limit failures keep
                    // their own codes (Rev #6), never the permission
                    // envelope.
                    Err(err) => return Err(config_read_error_envelope(&err)),
                }
                obj.insert(key.to_owned(), serde_json::Value::String(resolved_text));
            }
            #[cfg(not(unix))]
            {
                // Non-Unix checked mode: file-backed config stays
                // fail-closed (no TOCTOU-free checked reader bound
                // to the loader here).
                let _ = (&resolved_text, cap, optional, &checked_files);
                return Err(CONFIG_PERMISSION_DENIED_ENVELOPE.to_owned());
            }
        }
    }
    let files = if has_file_source {
        #[cfg(unix)]
        {
            Some(std::sync::Arc::new(checked_files))
        }
        #[cfg(not(unix))]
        {
            None
        }
    } else {
        None
    };
    let text = serde_json::to_string(&parsed).map_err(|_| config_invalid_envelope())?;
    Ok((text, files, checked_paths))
}

/// Rewritten descriptor plus, in Unix checked mode, the in-memory
/// file map of checked bytes bound to that descriptor and the
/// anchored host paths so async workers can re-authorize against
/// the live engine before the bytes are used (P6-07). The `Err`
/// side is a complete JS envelope string.
type CheckedConfigInput = Result<
    (
        String,
        Option<std::sync::Arc<std::collections::BTreeMap<String, Vec<u8>>>>,
        Vec<String>,
    ),
    String,
>;

/// Invalid-descriptor envelope (loader family, Rev #6).
fn config_invalid_envelope() -> String {
    config_error_envelope(
        "VAEL_CONFIG_INVALID_OPTION",
        "config load input must be a valid descriptor",
    )
}

/// Maps a checked-read failure to its loader-family envelope:
/// symlink/policy refusals stay permission denials, over-cap reads
/// are parse-family errors, and missing/other I/O failures mirror
/// the loader's unavailable-source mapping (Rev #6).
#[cfg(unix)]
fn config_read_error_envelope(err: &vaeljs_std::fs::FsError) -> String {
    use vaeljs_std::fs::FsErrorCode;
    match err.code() {
        FsErrorCode::PolicyDenied => CONFIG_PERMISSION_DENIED_ENVELOPE.to_owned(),
        FsErrorCode::TooLarge => {
            config_error_envelope("VAEL_CONFIG_PARSE_ERROR", "config source is invalid")
        }
        _ => config_error_envelope("VAEL_CONFIG_NOT_FOUND", "config source is unavailable"),
    }
}

fn config_error_envelope(code: &str, message: &str) -> String {
    serde_json::json!({
        "ok": false,
        "name": "ConfigError",
        "code": code,
        "message": message,
    })
    .to_string()
}

const CONFIG_PERMISSION_DENIED_ENVELOPE: &str =
    "{\"ok\":false,\"code\":\"VAEL_PERMISSION_DENIED\",\"message\":\"Permission denied: fs:read\"}";

/// Loads configuration sources described by `input` (JSON) and returns the
/// JSON envelope (`{ok:true,...}` or a sanitized `ConfigError` object).
/// Synchronous: native loading runs on the calling thread.
#[op2]
#[string]
fn op_vael_config_load(state: &mut OpState, #[string] input: String) -> String {
    let (input, files, _checked_paths) = match config_rewritten_input(state, &input) {
        Ok(parts) => parts,
        Err(envelope) => return envelope,
    };
    let mut runtime = capture_runtime(state);
    if files.is_some() {
        runtime.files = files;
    }
    vaeljs_std::config::load_envelope_with_runtime(&input, &runtime)
}

/// Asynchronous variant: native loading (file I/O, KeePass KDF) runs on
/// Tokio's blocking pool; the returned promise resolves to the envelope.
#[op2]
#[string]
async fn op_vael_config_load_async(state: Rc<RefCell<OpState>>, #[string] input: String) -> String {
    let (input, runtime, worker_perm, checked_paths) = {
        let borrowed = state.borrow();
        let (rewritten, files, checked_paths) = match config_rewritten_input(&borrowed, &input) {
            Ok(parts) => parts,
            Err(envelope) => return envelope,
        };
        let mut runtime = capture_runtime(&borrowed);
        if files.is_some() {
            runtime.files = files;
        }
        // Live-engine snapshot for the worker revocation recheck
        // (P6-07): the engine is tree-shared, so a revocation
        // committed after the isolate-thread pre-read is visible
        // to the worker before it uses the checked bytes.
        let worker_perm = crate::perm_state::PermCheck::from_state(&borrowed);
        (rewritten, runtime, worker_perm, checked_paths)
    };
    if tokio::runtime::Handle::try_current().is_ok() {
        match tokio::task::spawn_blocking(move || {
            if !worker_perm.fast {
                for path in &checked_paths {
                    if worker_perm
                        .check_fs(
                            vaeljs_module_policy::permissions::FsVerb::Read,
                            path,
                            "vael:config",
                            "load",
                        )
                        .is_err()
                    {
                        return CONFIG_PERMISSION_DENIED_ENVELOPE.to_owned();
                    }
                }
            }
            vaeljs_std::config::load_envelope_with_runtime(&input, &runtime)
        })
        .await
        {
            Ok(out) => out,
            Err(_) => "{\"ok\":false,\"code\":\"VAEL_CONFIG_PROVIDER_ERROR\",\"message\":\"config load worker failed\"}".to_owned(),
        }
    } else {
        vaeljs_std::config::load_envelope_with_runtime(&input, &runtime)
    }
}

/// Providers compiled into this build as a JSON array string, forwarded to
/// the JS facade so a compiled-out builtin fails with
/// `VAEL_CONFIG_PROVIDER_DISABLED`.
#[op2]
#[string]
fn op_vael_config_providers() -> String {
    let providers = vaeljs_std::config::enabled_providers();
    serde_json::to_string(&providers).unwrap_or_else(|_| "[]".to_owned())
}

/// Engine-native Proxy detection for the facade's plain-object guard
/// (avoids invoking proxy traps during validation).
#[op2(fast)]
fn op_vael_config_is_proxy(value: v8::Local<'_, v8::Value>) -> bool {
    value.is_proxy()
}

deno_core::extension!(
    vaeljs_config,
    ops = [
        op_vael_config_load,
        op_vael_config_load_async,
        op_vael_config_providers,
        op_vael_config_is_proxy
    ],
    docs = "Layered configuration loading behind `vael:config` and `vael:config/keepass`."
);

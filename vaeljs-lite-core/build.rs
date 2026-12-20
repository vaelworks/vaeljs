//! Build-time QuickJS bytecode precompilation for the static Lite boot
//! bundles (W2-5 Phase B).
//!
//! When the `precompiled-bytecode` feature is enabled and the build is
//! native (`HOST == TARGET`, never `wasm32`/`wasm64`), this script compiles the
//! policy-free static JS factory/installer sources into QuickJS bytecode
//! with [`rquickjs::Module::write`] and emits the `vaeljs_lite_precompiled`
//! cfg. The runtime loads the blobs with `Module::load`
//! (`JS_ReadObject`) and transparently falls back to source evaluation on
//! any mismatch or error, so cross-compiles, `wasm32`, and custom feature
//! subsets keep working unchanged.
//!
//! Bytecode is only generated when the host and target triples are
//! identical, which guarantees matching pointer width and endianness for
//! the QuickJS object format. Generation failures are non-fatal: the cfg
//! is simply not emitted and the runtime evaluates source.

#[cfg(feature = "precompiled-bytecode")]
use std::path::PathBuf;

/// Lazy node group names accepted by
/// `vaeljs_node_core::lazy_node_group_source(group, false)`.
#[cfg(feature = "precompiled-bytecode")]
const LAZY_GROUPS: &[&str] = &[
    "stream",
    "fs",
    "child_process",
    "string_decoder",
    "assert",
    "console",
    "diagnostics_channel",
    "querystring",
    "constants",
    "module",
    "v8",
    "vm",
    "punycode",
    "test",
    "test_reporters",
    "sea",
    "repl",
    "sqlite",
    "ffi",
    "readline",
    "zlib",
    "tty",
    "worker_threads",
    "dgram",
    "net",
    "tls",
    "dns",
    "http",
    "http2",
    "perf_hooks",
    "web_websocket",
    "quic",
];

fn main() {
    println!("cargo::rustc-check-cfg=cfg(vaeljs_lite_precompiled)");
    #[cfg(feature = "precompiled-bytecode")]
    precompiled_main();
}

/// Runs bytecode generation when the host/target match exactly and the
/// target is not a wasm target (`wasm32` or `wasm64`).
#[cfg(feature = "precompiled-bytecode")]
fn precompiled_main() {
    if std::env::var_os("CARGO_FEATURE_PRECOMPILED_BYTECODE").is_none() {
        return;
    }
    let host = std::env::var("HOST").unwrap_or_default();
    let target = std::env::var("TARGET").unwrap_or_default();
    let target_arch = target.split('-').next().unwrap_or_default();
    if host.is_empty() || host != target || target_arch == "wasm32" || target_arch == "wasm64" {
        return;
    }
    match generate() {
        Ok(()) => {
            println!("cargo:rustc-cfg=vaeljs_lite_precompiled");
        }
        Err(message) => {
            println!("cargo:warning=vaeljs-lite-core bytecode precompile skipped: {message}");
        }
    }
}

/// Compiles one expression-shaped source into a module whose default export
/// is the evaluated expression, and writes the bytecode to `OUT_DIR`.
#[cfg(feature = "precompiled-bytecode")]
fn compile_expr(
    ctx: &rquickjs::Ctx<'_>,
    out_dir: &std::path::Path,
    name: &str,
    source: &str,
) -> Result<(), String> {
    let module_source = format!("export default ({source});");
    let module_name = format!("vaeljs-precompiled/{name}.js");
    let module = rquickjs::Module::declare(ctx.clone(), module_name, module_source)
        .map_err(|err| format!("{name}: declare failed: {err}"))?;
    let bytecode = module
        .write(rquickjs::WriteOptions {
            endianness: if cfg!(target_endian = "big") {
                rquickjs::WriteOptionsEndianness::Big
            } else {
                rquickjs::WriteOptionsEndianness::Little
            },
            allow_shared_array_buffer: true,
            strip_source: true,
            // Keep debug info: stripped bytecode loses function
            // filenames, and QuickJS then rejects dynamic `import()`
            // from precompiled factories (e.g. `node:test`'s
            // `run({files})` loader) with "no function filename for
            // import()".
            strip_debug: false,
            ..Default::default()
        })
        .map_err(|err| format!("{name}: write failed: {err}"))?;
    let path: PathBuf = out_dir.join(format!("{name}.qbc"));
    std::fs::write(&path, &bytecode).map_err(|err| format!("{name}: write file: {err}"))?;
    Ok(())
}

#[cfg(feature = "precompiled-bytecode")]
fn generate() -> Result<(), String> {
    // The factory/installer sources live in sibling crates; without
    // these directives Cargo would not rerun this script (and stale
    // bytecode would be served) when they change.
    println!("cargo:rerun-if-changed=../vaeljs-node-core/src");
    println!("cargo:rerun-if-changed=../vaeljs-builtins/src");
    println!("cargo:rerun-if-changed=build.rs");
    let out_dir = PathBuf::from(std::env::var_os("OUT_DIR").expect("OUT_DIR"));
    let runtime = rquickjs::Runtime::new().map_err(|err| err.to_string())?;
    let context = rquickjs::Context::full(&runtime).map_err(|err| err.to_string())?;

    let mut named: Vec<(&'static str, String)> = vec![
        (
            "node_factory",
            vaeljs_node_core::NODE_COMPAT_CORE_FACTORY_SOURCE.to_owned(),
        ),
        (
            "web_platform",
            vaeljs_builtins::web_intrinsics::WEB_PLATFORM_JS.to_owned(),
        ),
        (
            "web_globals",
            vaeljs_builtins::web_intrinsics::WEB_GLOBALS_JS.to_owned(),
        ),
        (
            "node_globals",
            vaeljs_node_core::NODE_GLOBALS_INSTALL_SOURCE.to_owned(),
        ),
        (
            "vael_ansi",
            vaeljs_builtins::ansi::INSTALLER_SOURCE.to_owned(),
        ),
        (
            "vael_fmt",
            vaeljs_builtins::fmt::INSTALLER_SOURCE.to_owned(),
        ),
        (
            "vael_assert",
            vaeljs_builtins::assert::FACTORY_SOURCE.to_owned(),
        ),
        (
            "vael_path",
            vaeljs_builtins::path::FACTORY_SOURCE.to_owned(),
        ),
        (
            "vael_error",
            vaeljs_builtins::error::INSTALLER_SOURCE.to_owned(),
        ),
        (
            "vael_results",
            vaeljs_builtins::results::INSTALLER_SOURCE.to_owned(),
        ),
        (
            "vael_concurrency",
            vaeljs_builtins::concurrency::INSTALLER_SOURCE.to_owned(),
        ),
        (
            "vael_resilience",
            vaeljs_builtins::resilience::INSTALLER_SOURCE.to_owned(),
        ),
        (
            "vael_slices",
            vaeljs_builtins::slices::FACTORY_SOURCE.to_owned(),
        ),
        (
            "vael_test",
            vaeljs_builtins::test::FACTORY_SOURCE.to_owned(),
        ),
        (
            "vael_telemetry",
            vaeljs_builtins::telemetry::INSTALLER_SOURCE.to_owned(),
        ),
        // `vael_otel` is intentionally not generated: its source constant
        // needs the `vael-otel` builtins feature (and its tracing dep) in
        // the build graph. An empty placeholder blob is written below so
        // `include_bytes!` succeeds and the runtime falls back to source
        // evaluation for the opt-in OTEL installer.
        (
            "vael_stdio",
            vaeljs_builtins::stdio::FACTORY_SOURCE.to_owned(),
        ),
        (
            "vael_path_factory",
            vaeljs_builtins::fs::PATH_FACTORY_SOURCE.to_owned(),
        ),
    ];
    for group in LAZY_GROUPS {
        if let Some(source) = vaeljs_node_core::lazy_node_group_source(group, false) {
            named.push((
                Box::leak(format!("lazy_{group}").into_boxed_str()),
                source.to_owned(),
            ));
        } else {
            // Placeholder: `include_bytes!` must succeed at compile time;
            // the empty blob fails to load and the runtime falls back to
            // source evaluation for this group.
            let path: PathBuf = out_dir.join(format!("lazy_{group}.qbc"));
            std::fs::write(&path, b"")
                .map_err(|err| format!("lazy_{group}: placeholder: {err}"))?;
        }
    }

    std::fs::write(out_dir.join("vael_otel.qbc"), b"")
        .map_err(|err| format!("vael_otel placeholder: {err}"))?;
    context.with(|ctx| {
        for (name, source) in &named {
            compile_expr(&ctx, &out_dir, name, source)?;
        }
        Ok(())
    })
}

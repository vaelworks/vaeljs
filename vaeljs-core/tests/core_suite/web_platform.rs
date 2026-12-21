use vaeljs_core::{Runtime, RuntimeOptions};

const PROBE: &str = include_str!("../../../tests/js/shared/native_web_platform.mjs");

fn run_probe(options: RuntimeOptions, check: &str) {
    let mut runtime = Runtime::with_options(options).unwrap();
    runtime
        .run_source("native-web-platform.mjs", &format!("{PROBE}\n{check}"))
        .unwrap();
}

#[test]
fn native_web_platform_without_node() {
    run_probe(
        RuntimeOptions::allow_all()
            .with_node_compat(false)
            .with_node_globals(false),
        "await run('N'); await testTextDecodeByteLimit();",
    );
}

#[cfg(feature = "node-compat")]
#[test]
fn native_web_platform_with_node_modules_only() {
    run_probe(
        RuntimeOptions::allow_all()
            .with_node_compat(true)
            .with_node_globals(false),
        "await run('C');",
    );
}

#[cfg(feature = "node-compat")]
#[test]
fn blocked_builtins_node_crypto_snapshot_rollback_keeps_web_globals() {
    let mut runtime = Runtime::with_options(
        RuntimeOptions::allow_all().with_blocked_builtins(vec!["node:crypto".to_owned()]),
    )
    .unwrap();
    runtime
        .run_source(
            "snapshot-rollback.mjs",
            r#"
            const url = new URL("https://example.com/a?b=1");
            if (url.href !== "https://example.com/a?b=1") {
                throw new Error("URL broken after snapshot rollback");
            }
            if (url.origin !== "https://example.com") {
                throw new Error("URL origin broken after snapshot rollback");
            }
            if (url.hostname !== "example.com") {
                throw new Error("URL hostname broken after snapshot rollback");
            }
            if (url.pathname !== "/a") {
                throw new Error("URL pathname broken after snapshot rollback");
            }
            if (new TextEncoder().encode("hi").length !== 2) {
                throw new Error("TextEncoder broken after snapshot rollback");
            }
            if (typeof globalThis.__vaelSnapWebGlobalsState !== "undefined") {
                throw new Error("snapshot web-globals state leaked");
            }
            "#,
        )
        .unwrap();
}

#[cfg(feature = "node-compat")]
#[test]
fn native_web_platform_with_node_globals() {
    run_probe(
        RuntimeOptions::allow_all()
            .with_node_compat(true)
            .with_node_globals(true),
        "await run('G');",
    );
}

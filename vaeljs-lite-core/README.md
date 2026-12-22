# vaeljs-lite-core

Small embeddable QuickJS-NG runtime for VaelJS Lite in Rust, with the same module policy as `vaeljs`.

[![Neotales](https://github.com/neotales/brand/raw/main/assets/logo.png)](https://github.com/vaelworks/vaeljs)

[![crates.io](https://img.shields.io/crates/v/vaeljs-lite-core.svg)](https://crates.io/crates/vaeljs-lite-core) [![docs.rs](https://img.shields.io/docsrs/vaeljs-lite-core.svg)](https://docs.rs/vaeljs-lite-core) [![CI](https://github.com/vaelworks/vaeljs/actions/workflows/ci.yml/badge.svg)](https://github.com/vaelworks/vaeljs/actions/workflows/ci.yml)

## Install

```sh
cargo add vaeljs-lite-core
```

Use `--no-default-features` for the smallest QuickJS embedding, without optional `vael:*` modules, `node-compat`, `typescript`, `remote`, or `npm`.

## What you can do

**Run a local module file. 🚀** Create `main.js` with `console.log("hello from VaelJS");` first.

```rust,no_run
use vaeljs_lite_core::{Runtime, RuntimeOptions};

fn main() -> Result<(), vaeljs_lite_core::Error> {
    // Trusted local code: `allow_all()` opts out of the deny-by-default
    // policy (`Runtime::new()` alone would deny `fs:*` module loads).
    let mut runtime = Runtime::with_options(RuntimeOptions::allow_all())?;
    runtime.run_file("main.js")
}
```

**Run source you hold in memory.** The name sets the module identity and the base for relative imports. Nothing is read from that path.

```rust
use vaeljs_lite_core::{Runtime, RuntimeOptions};

fn main() -> Result<(), vaeljs_lite_core::Error> {
    let mut runtime = Runtime::with_options(RuntimeOptions::allow_all())?;
    runtime.run_source("/app/main.js", "console.log(40 + 2);")
}
```

**Register your own host module and keep the context alive.**

```rust,no_run
use std::sync::{Arc, Mutex};
use vaeljs_lite_core::{HostError, HostModule, HostValue, JsFunctionHandle, Runtime, RuntimeOptions};

fn main() -> Result<(), vaeljs_lite_core::Error> {
    let callbacks: Arc<Mutex<Vec<JsFunctionHandle>>> = Arc::new(Mutex::new(Vec::new()));
    let reg = Arc::clone(&callbacks);
    let tasks = HostModule::new("vael:tasks")
        .with_sync_fn("register", move |_ctx, args| {
            let Some(HostValue::Function(cb)) = args.into_iter().next() else {
                return Err(HostError::type_error("register requires a function"));
            };
            reg.lock().unwrap().push(cb);
            Ok(HostValue::Undefined)
        })
        .with_async_fn("greetAsync", |_ctx, args| async move {
            let who = args.first().and_then(HostValue::as_str).unwrap_or("world");
            Ok(HostValue::String(format!("hello, {who}")))
        })
        .with_esm_wrapper(
            r#"
            import * as native from "vael-host-native:vael:tasks";
            export function register(fn) { native.register(fn); }
            export async function greet(who) { return await native.greetAsync(who); }
            "#,
        );
    // Trusted embedder session code: `allow_all()` grants the `sys:host`
    // calls the session makes. A deny-by-default policy would reject them.
    let options = RuntimeOptions::allow_all()
        .with_host_module(tasks)
        .with_stdout(Arc::new(Mutex::new(Vec::<u8>::new())));
    let mut runtime = Runtime::with_options(options)?;
    let loaded = runtime.load_source(
        "session.ts",
        r#"
        import { greet, register } from "vael:tasks";
        register(async (name: string) => await greet(name));
        export function version(): number { return 1; }
        "#,
    )?;
    assert_eq!(runtime.call_export(&loaded, "version", vec![])?, HostValue::Int(1));
    let cb = callbacks.lock().unwrap().pop().unwrap();
    let out = runtime.call_function(cb, vec![HostValue::String("vael-lite".into())])?;
    assert_eq!(out, HostValue::String("hello, vael-lite".into()));
    runtime.release_function(cb);
    Ok(())
}
```

**Share a Tokio handle when you opt in.** Default builds do not use Tokio. The `tokio-reactor` feature lets you pass a handle with `with_tokio_handle`, and the `vael-db` features add `vael:db` on top.

```rust,ignore
use vaeljs_lite_core::{HostModule, HostValue, Runtime, RuntimeOptions};

async fn run_with_tokio() -> Result<(), vaeljs_lite_core::Error> {
    let handle = tokio::runtime::Handle::current();
    // Trusted code: `allow_all()` grants the `vael:db` and host module
    // calls below. `RuntimeOptions::new()` would deny them.
    let opts = RuntimeOptions::allow_all()
        .with_tokio_handle(handle)
        .with_host_module(HostModule::new("hearth:tools").with_async_fn("ping", |_ctx, _| async {
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
            Ok(HostValue::String("pong".to_owned()))
        }));
    let mut rt = Runtime::with_options(opts)?;
    let loaded = rt
        .load_source_async(
            "main.ts",
            r#"
            import { openSqlite } from "vael:db";
            import { ping } from "hearth:tools";
            export async function run(): Promise<string> {
                const db = await openSqlite(":memory:");
                const rows = await db.query("SELECT 1 AS n");
                await db.close();
                return `${await ping()}:${rows[0].n}`;
            }
            "#,
        )
        .await?;
    assert_eq!(
        rt.call_export_async(&loaded, "run", vec![]).await?,
        HostValue::String("pong:1".to_owned())
    );
    Ok(())
}
```

**Run a test file and read the report.**

```rust,no_run
use vaeljs_lite_core::{RemoteOptions, Runtime, RuntimeOptions};

fn main() -> Result<(), vaeljs_lite_core::Error> {
    // Trusted local test code: `allow_all()` grants the effects the
    // suite exercises. `RuntimeOptions::new()` alone is deny-by-default.
    let options = RuntimeOptions::allow_all()
        .with_memory_limit(16 * 1024 * 1024)
        .with_max_stack_size(512 * 1024)
        .with_interrupt_budget(1_000_000)
        .with_remote(RemoteOptions::new());
    let mut runtime = Runtime::with_options(options)?;
    runtime.run_file("example.test.ts")?;
    let report = runtime.run_tests()?;
    assert!(report.all_passed(), "{:?}", report.failures);
    Ok(())
}
```

**Resolve `vael.jsonc` imports only when you pass a resolver.** `Runtime::with_options` does no implicit manifest discovery.

```rust,ignore
use vaeljs_lite_core::{ImportResolver, RemoteOptions, Runtime, RuntimeOptions};
use vaeljs_manifest::{Workspace, discover_manifest};

fn run_with_manifest() -> Result<(), Box<dyn std::error::Error>> {
    // Trusted local project code: `allow_all()` grants the `fs:*` reads
    // module loading needs. The resolver only maps specifiers.
    let mut options = RuntimeOptions::allow_all().with_remote(RemoteOptions::new());
    if let Some(found) = discover_manifest(".", None)? {
        let resolver = if !found.manifest.workspaces.is_empty() {
            let ws = Workspace::load(&found.path)?;
            let active = ws.member_for_path("main.js")?.map(|m| m.name());
            ImportResolver::from_workspace(&ws, active)?
        } else {
            ImportResolver::from_manifest(&found)
        };
        options = options.with_import_resolver(resolver);
    }
    Runtime::with_options(options)?.run_file("main.js")?;
    Ok(())
}
```

## Scope

Default builds expose 147 built-in modules for the `vjs-lite` profile, which is 93 `vael:*` modules and 54 `node:*` modules. Opt-in `vael:db` and `vael:otel` need their Cargo features. The frozen `Vael` global reports `Vael.engine === "vael-lite"` and lists modules through `Vael.getBuiltInModulesList()`.

`Runtime::new()` and `RuntimeOptions::new()` deny every ambient effect until you grant it. Use `RuntimeOptions::allow_all()` for trusted code only. Use `.with_permissions(engine)` for scoped grants. See [`EMBEDDING.md`](../EMBEDDING.md) for REPL sessions, the virtual filesystem, and `wasm32` builds.

## Licence

[MIT](LICENSE.md). See [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

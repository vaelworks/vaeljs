# vaeljs-core

Embeddable ECMAScript and erasable TypeScript runtime on V8 for Rust applications.

[![Neotales](https://github.com/neotales/brand/raw/main/assets/logo.png)](https://github.com/vaelworks/vaeljs)

[![crates.io](https://img.shields.io/crates/v/vaeljs-core.svg)](https://crates.io/crates/vaeljs-core) [![docs.rs](https://img.shields.io/docsrs/vaeljs-core.svg)](https://docs.rs/vaeljs-core) [![CI](https://github.com/vaelworks/vaeljs/actions/workflows/ci.yml/badge.svg)](https://github.com/vaelworks/vaeljs/actions/workflows/ci.yml)

## Install

```sh
cargo add vaeljs-core
```

Use `--no-default-features` for a minimal V8 build without optional built-in modules, `node-compat`, or `npm`.

## What you can do

**Run a local module file. 🚀** Create `main.ts` with `console.log("hello from VaelJS");` first.

```rust,no_run
use vaeljs_core::{Runtime, RuntimeOptions};

fn main() -> Result<(), vaeljs_core::Error> {
    // Trusted local code: `allow_all()` opts out of the deny-by-default
    // policy (`Runtime::new()` alone would deny `fs:*` module loads).
    let mut runtime = Runtime::with_options(RuntimeOptions::allow_all())?;
    runtime.run_file("main.ts")
}
```

**Run source you hold in memory.** The name sets the module identity and the base for relative imports. Nothing is read from that path.

```rust
use vaeljs_core::{Runtime, RuntimeOptions};

fn main() -> Result<(), vaeljs_core::Error> {
    let mut runtime = Runtime::with_options(RuntimeOptions::allow_all())?;
    runtime.run_source("/app/main.js", "console.log(40 + 2);")
}
```

**Load remote code only when you opt in.** `RuntimeOptions::new()` keeps remote loading off. Add `RemoteOptions` to allow `https:`, `gh:`, and `jsr:` entrypoints.

```rust,no_run
use vaeljs_core::{RemoteOptions, Runtime, RuntimeOptions};

fn main() -> Result<(), vaeljs_core::Error> {
    let options = RuntimeOptions::allow_all()
        .with_remote(RemoteOptions::new())
        .with_node_compat(true);
    let mut runtime = Runtime::with_options(options)?;
    runtime.run_url("https://example.com/mod.ts")
}
```

**Register your own host module and keep the isolate alive.**

```rust,no_run
use std::sync::{Arc, Mutex};
use vaeljs_core::{HostError, HostModule, HostValue, JsFunctionHandle, Runtime, RuntimeOptions};

fn main() -> Result<(), vaeljs_core::Error> {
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
    let out = runtime.call_function(cb, vec![HostValue::String("vael".into())])?;
    assert_eq!(out, HostValue::String("hello, vael".into()));
    runtime.release_function(cb);
    Ok(())
}
```

**Run a test file and read the report.**

```rust,no_run
use vaeljs_core::{Runtime, RuntimeOptions};

fn main() -> Result<(), vaeljs_core::Error> {
    let mut runtime = Runtime::with_options(RuntimeOptions::allow_all())?;
    runtime.run_file("app.test.ts")?;
    let report = runtime.run_tests()?;
    assert!(report.all_passed(), "{:?}", report.failures);
    Ok(())
}
```

## Scope

Default builds expose 152 built-in modules for the `vjs` profile, which is 98 `vael:*` modules and 54 `node:*` modules. Opt-in messaging modules and the opt-in `vael:otel` exporter need their Cargo features. The frozen `Vael` global reports `Vael.engine === "vael"` and lists modules through `Vael.getBuiltInModulesList()`.

`Runtime::new()` and `RuntimeOptions::new()` deny every ambient effect until you grant it. Use `RuntimeOptions::allow_all()` for trusted code only. Use `.with_permissions(engine)` for scoped grants. Plaintext HTTP and credentialed URLs stay rejected even with remote loading on. See [`EMBEDDING.md`](../EMBEDDING.md) for manifest resolvers, REPL sessions, and the full guide.

## Licence

[MIT](LICENSE.md). See [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

# VaelJS Blood Port — Parity Status & Blockers

This document tracks the Blood rewrite of `vaeljs` under `pkgs/` (branch `blood`), backed by `vendor/blood` (`neotales/blood`).

## Workspace Packages (`pkgs/`)

| Blood Package | Path | Rust Counterpart | Status |
|---|---|---|---|
| `vaeljs.quickjs` | `pkgs/quickjs/` | `vaeljs-quickjs-sys` + `vaeljs-rquickjs-core` | Vendored patched QuickJS-NG 0.18.0 (all 3 NeoTales TLA + RegExp `/v` patches), linear `Runtime`/`Context`/`Value`, bytecode, virtual ESM loader, `@c_fn` host callbacks + catchable JS exceptions |
| `vaeljs.v8` | `pkgs/v8/` | `deno_v8` / `v8` 158.1.0 | `rusty_v8` v158.1.0 + `temporal_capi` 0.2.3 C ABI, linear `Isolate`/`Value`, ES modules + TLA, `@c_fn` host callbacks + catchable JS exceptions |
| `vaeljs.swc` | `pkgs/swc/` | `deno_ast` / `swc` | Pure-Blood ECMAScript/TS lexer (nested templates, regex-vs-division), erasable TS stripper (line/col preserving, rejects non-erasable constructs), static ESM scanner (with import attributes), static CJS named-export scanner & facade renderer |
| `vaeljs.module_policy` | `pkgs/module_policy/` | `vaeljs-module-policy` | Format/package/npm classifiers, `is_builtin_blocked` (`node:sys`<->`node:util`), `import_attr` (depth-capped RFC 8259 JSON, BOM, MIME checks), `host` specifier/op validation, layered `PermissionPolicy` + CLI flag parser |
| `vaeljs.manifest` | `pkgs/manifest/` | `vaeljs-manifest` | JSONC stripper, `MAX_MANIFEST_BYTES` cap, strict unknown-key rejection, upward discovery, import-map & task lookup, specifier classification |
| `vaeljs.dts` | `pkgs/dts/` | `vaeljs-dts` | `Profile` (`V8`/`Lite`), bundle renderer, `write_types_dir` (traversal-safe), declared-export parser |
| `vaeljs.builtins` | `pkgs/builtins/` | `vaeljs-builtins` | `console` bootstrap + 14 `vael:*` ES modules (`assert`, `results`, `path`, `console`, `error`, `fmt/bytes`, `fmt/duration`, `fmt/strip-ansi-code`, `ansi`, `slices`, `strings`, `resilience`, `concurrency`, `test`) |
| `vaeljs.node_core` | `pkgs/node_core/` | `vaeljs-node-core` | Core `node:*` ES modules (`node:path`, `node:events`, `node:assert`, `node:util`, `node:sys`, `node:querystring`) |
| `vaeljs.dbapi` | `pkgs/dbapi/` | `vaeljs-dbapi` | Built on `neotales.db` (`vendor/blood`), DSN dialect parser + credential redaction, migration filename validation |
| `vaeljs.messaging` | `pkgs/messaging/` | `vaeljs-messaging-core` | Built on `neotales.nats` & `neotales.amqp` (`vendor/blood`), NATS/AMQP/Redis subject/name/CRLF validation |
| `vaeljs.npm` | `pkgs/npm/` | `vaeljs-npm` | `npm:` specifier parser (scoped/versioned/subpath traversal guards) + `package.json` `PackageType` parser |
| `vaeljs.remote` | `pkgs/remote/` | `vaeljs-remote` | HTTPS-only URL validator, credential blocking, private/loopback/link-local/IPv4-mapped-IPv6 SSRF guard |
| `vaeljs.lsp` | `pkgs/lsp/` | `vaeljs-lsp` | LSP JSON-RPC 2.0 `Content-Length` framing (16 MiB cap) + `vaeljs.swc` TypeScript diagnostics |
| `vaeljs.core` | `pkgs/core/` | `vaeljs-core` | V8 runtime integrating `vaeljs.swc`, `vaeljs.manifest`, `vaeljs.module_policy`, `vaeljs.builtins`, `vaeljs.node_core`, recursive multi-file TS/ESM + import-attribute loader |
| `vaeljs.lite_core` | `pkgs/lite_core/` | `vaeljs-lite-core` | QuickJS-NG runtime with symmetric surface |
| `vaeljs.vjs` | `pkgs/vjs/` | `vaeljs` (`vjs`) | `vjs` CLI binary (`run`, `eval`, `task`, `types`, `--version`, `--help`) |
| `vaeljs.vjs_lite` | `pkgs/vjs_lite/` | `vaeljs-lite` (`vjs-lite`) | `vjs-lite` CLI binary (`run`, `eval`, `task`, `types`, `--version`, `--help`) |

## Remaining Blockers for 100% Full Parity

1. **Async Event Loop & Host I/O Ops (`vaeljs-core`, `vaeljs-lite-core`, `vaeljs-node-core`):**
   - Full `fetch`, `net`/`tls`/`http`/`http2`/`quic`, `timers`, `child_process`, `worker_threads`, and async `fs` require an async event loop driving V8/QuickJS `PromiseResolver` handles from Blood tasks/channels, plus dynamic `import()` and `import.meta` hooks in `v8_shim.c` and `qjs_shim.c`.
2. **Audited Cryptography & TLS (`vaeljs-std`):**
   - Blood's built-in `std.crypto` and `pkg/tls` are unaudited (pre-alpha). Full production parity with `ring`, `rustls`, `argon2`, `scrypt`, `ml-kem`, `ml-dsa`, `x-wing` requires either audited `neotales.crypto` or binding an audited C library (OpenSSL/BoringSSL/libsodium).
3. **Full SWC AST / REPL / Scope Analysis (`vaeljs.swc`):**
   - `vaeljs.swc` covers lexing, erasable TS stripping, static ESM scanning (with import attributes), and static CJS named-export scanning. Full AST-based REPL turn planning, complex destructured CJS exports, and full `vaeljs-lsp` hover/completion/go-to-definition require expanding `vaeljs.swc` into a full recursive-descent AST parser.
4. **Native Addons & Dynamic FFI (`vaeljs-napi`, `vaeljs-ffi`):**
   - `vaeljs-napi` requires `dlopen` + exported `napi_*` C ABI symbols (`@export` / `--export-rt`).
   - `vaeljs-ffi` requires `libffi` runtime call marshaling.
5. **Cross-Platform V8 Archives (`pkgs/v8/lib/`):**
   - Prebuilt `librusty_v8.a` + `libtemporal_capi.a` must be fetched/built per target triple (`linux-x86_64`, `linux-arm64`, `macos-arm64`, `macos-x86_64`, `windows-x86_64`, `windows-arm64`) in CI pipelines.

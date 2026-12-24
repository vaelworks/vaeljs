# VaelJS Blood Port — Parity Status & Remaining Gaps

This document tracks the Blood rewrite of `vaeljs` under `pkgs/` (branch `blood`), backed by upstream Blood packages (`source: .Blood` in `package.lock`) and `vendor/blood` (`neotales/blood`).

## Workspace Packages (`pkgs/`, 20 Packages)

| Blood Package | Path | Backing | Status |
|---|---|---|---|
| `vaeljs.ffi` | `pkgs/ffi/` | C shim (`dlopen`/`LoadLibrary` + `libffi`) | Engine-neutral dynamic FFI (`FfiRuntime`, `FfiType`, `FfiError` with exact `ERR_*` codes, DoS caps, `vael:ffi` & `node:ffi` `dlopen`/`types` gated by `Permissions.ffi`) |
| `vaeljs.quickjs` | `pkgs/quickjs/` | Vendored patched QuickJS-NG 0.18.0 | All 3 NeoTales TLA + RegExp `/v` patches, linear `Runtime`/`Context`/`Value`/`PromiseResolver`, bytecode, `import.meta.url`, dynamic `import()`, `@c_fn` host callbacks + catchable JS exceptions |
| `vaeljs.v8` | `pkgs/v8/` | Deno `rusty_v8` v158.1.0 + `temporal_capi` 0.2.3 | Linear `Isolate`/`Value`/`PromiseResolver`, ES modules + TLA, `import.meta.url`, dynamic `import()`, `terminate_execution`, `@c_fn` host callbacks + catchable JS exceptions |
| `vaeljs.swc` | `pkgs/swc/` | Pure Blood | ECMAScript/TS lexer (nested templates, regex-vs-division), line/col-preserving erasable TS stripper (ambient `declare`, class modifiers/fields/methods, typed arrow functions, generic calls/`extends`, non-erasable rejections), static ESM scanner (with import attributes), static CJS named-export scanner & facade renderer |
| `vaeljs.module_policy` | `pkgs/module_policy/` | Pure Blood | Format/package/npm classifiers, `is_builtin_blocked` (`node:sys`<->`node:util`), `import_attr` (depth-capped RFC 8259 JSON, BOM, MIME checks), `host` specifier/op validation, layered `PermissionPolicy` + CLI flag parser |
| `vaeljs.manifest` | `pkgs/manifest/` | Pure Blood | JSONC stripper, `MAX_MANIFEST_BYTES` cap, strict unknown-key rejection, upward discovery, import-map & task lookup, specifier classification |
| `vaeljs.dts` | `pkgs/dts/` | Pure Blood | `Profile` (`V8`/`Lite`), bundle renderer, `write_types_dir`, declared-export parser |
| `vaeljs.std` | `pkgs/std/` | Upstream Blood (`semver`, `regex`, `csv`, `toml`, `yaml`, `lz4`) + `vendor/blood` (`neotales.uuid`, `neotales.dotenv`, `neotales.crypto`) + `std.crypto` | Unified Blood stdlib facade (`uuid_v4`/`v7`/`validate`, `semver_valid`, `regex_is_match`, `dotenv_parse`, `csv_count_rows`, `csv_to_json`, `toml_to_json`, `yaml_to_json`, `sha256_hex`, `random_bytes`, `lz4_compress`, `lz4_decompress`) |
| `vaeljs.sqlite` | `pkgs/sqlite/` | Upstream Blood `bsqlite` via `neotales.db.sqlite` | Linear `Database` (`open_memory`, `open_file`, `exec`, `query`, `query_json`, `exec_batch`, `query_batch_json`, `begin`/`commit`/`rollback`, `close`, 4 MiB SQL cap) |
| `vaeljs.builtins` | `pkgs/builtins/` | Pure Blood + JS | `console` + Web globals (`TextEncoder`/`TextDecoder`, `atob`/`btoa`, `URL`/`URLSearchParams`, `queueMicrotask`, `performance.now`, `setTimeout`/`clearTimeout`/`clearInterval`, `Headers`/`Request`/`Response`/`fetch`) + 30 `vael:*` ES modules (including `vael:test` with `test.skip`/`skipIf`/`runIf`, `vael:os` with real host OS/arch, `vael:sqlite` with `query()`/`prepare()`, `vael:db`, `vael:messaging`, `vael:compress`, `vael:ffi`) |
| `vaeljs.node_core` | `pkgs/node_core/` | Pure Blood + JS | All 53 canonical `node:*` ES modules matching `vaeljs-node-core/src/canonical.rs` (`path`/`posix`/`win32`, `events`, `assert`/`strict`, `util`/`types`/`sys`, `querystring`, `buffer`, `url`, `os`, `process`, `fs`/`promises`, `crypto`, `timers`/`promises`, `perf_hooks`, `child_process`, `sqlite`, `stream`/`promises`/`web`/`consumers`, `string_decoder`, `diagnostics_channel`, `module`, `http`, `https`, `http2`, `vm`, `zlib`, `dns`/`promises`, `net`, `tls`, `console`, `tty`, `dgram`, `readline`/`promises`, `async_hooks`, `constants`, `v8`, `punycode`, `test`/`reporters`, `sea`, `repl`, `ffi`, `worker_threads`) |
| `vaeljs.dbapi` | `pkgs/dbapi/` | `vendor/blood/lib/db/api` | DSN dialect parser + credential redaction, migration filename validation |
| `vaeljs.messaging` | `pkgs/messaging/` | `vendor/blood/lib/{nats,amqp}` | NATS/AMQP/Redis subject/name/CRLF validation |
| `vaeljs.npm` | `pkgs/npm/` | Upstream Blood `semver` | `npm:` specifier parser (traversal guards), `package.json` `PackageType`, semver matching & highest-version selection |
| `vaeljs.remote` | `pkgs/remote/` | Upstream Blood `http` (`tls`/`tls.io`/`schedule`) | HTTPS-only URL validator, credential blocking, private/loopback/link-local/IPv4-mapped-IPv6 SSRF guard, `fetch_https` over `http.Client` (16 MiB cap) |
| `vaeljs.lsp` | `pkgs/lsp/` | `vaeljs.swc` + `vaeljs.dts` | LSP JSON-RPC 2.0 `Content-Length` framing (16 MiB cap), multi-frame `decode_next_frame`, `handle_message` (`initialize`, `shutdown`, `textDocument/didOpen`/`didChange` -> `publishDiagnostics`, `textDocument/completion`, `textDocument/hover`) |
| `vaeljs.core` | `pkgs/core/` | `vaeljs.v8` | V8 runtime with `globalThis.Vael`, Web globals, native `@c_fn` `__vael_op` host ops (ops 1–22) with per-runtime `Permissions` enforcement, TypeScript `eval_module`, recursive multi-file TS/ESM + import-map + import-attribute + `npm:` CJS-to-ESM facade + SSRF-guarded loader |
| `vaeljs.lite_core` | `pkgs/lite_core/` | `vaeljs.quickjs` | QuickJS-NG runtime with symmetric surface, `npm:` CJS facade, and per-runtime `Permissions` enforcement |
| `vaeljs.vjs` | `pkgs/vjs/` | `vaeljs.core` + `neotales.args` + `neotales.exec` | `vjs` CLI binary (`run`, `eval`, `test`, `check`, `info`, `task`/`tasks`, `repl`, `types [--out]`, `lsp`, `--allow-*`/`--deny-*`, `--version`, `--help`) |
| `vaeljs.vjs_lite` | `pkgs/vjs_lite/` | `vaeljs.lite_core` + `neotales.args` + `neotales.exec` | `vjs-lite` CLI binary with symmetric surface |

## Remaining Hard Platform / Native Blockers

1. **Native Addons (`vaeljs-napi`):**
   - Requires exporting ~200+ `napi_*` C symbols from the host executable (`-rdynamic` / Windows `.def`) and a non-blocking async event loop (`napi_create_async_work`, `napi_create_threadsafe_function`). (`vaeljs-ffi` / `node:ffi` is now implemented via `pkgs/ffi` over `libffi`.)
2. **True Non-Blocking Async Reactor & Multi-Threaded Workers:**
   - Concurrent `setInterval` / TCP & HTTP servers (`node:http.createServer`, `node:net.createServer`, `node:tls.createServer`), `node:worker_threads`, and streaming `fetch` bodies driven by a shared `std.tasks` / `std.sys.Poller` event loop resolving `PromiseResolver` handles across ticks.
3. **V8 Snapshots, Inspector Protocol, & Remaining Niche `node:*` Modules:**
   - V8 startup snapshot serialization, Chrome DevTools inspector WebSocket server, `node:http2`, `node:dgram`, `node:readline`, `node:v8`, `node:inspector`, `node:async_hooks`, and full `npm install` tarball extraction/lockfile materialization.
4. **Multi-Platform CI & V8 Archive Distribution:**
   - Blood CI workflow + `librusty_v8.a`/`libtemporal_capi.a` build/fetch matrix for Linux (`x86_64`/`arm64`), macOS (`arm64`/`x86_64`), and Windows (`x86_64`/`arm64`).

# VaelJS Blood Port — Parity Status & Remaining Gaps

This document tracks the Blood rewrite of `vaeljs` under `pkgs/` (branch `blood`), backed by upstream Blood packages (`source: .Blood` in `package.lock`) and `vendor/blood` (`neotales/blood`).

## Workspace Packages (`pkgs/`, 23 Packages)

| Blood Package | Path | Backing | Status |
|---|---|---|---|
| `vaeljs.ffi` | `pkgs/ffi/` | Zero-dep C11 shim (`dlopen`/`LoadLibrary`) | Engine-neutral dynamic FFI (`FfiRuntime`, `FfiType`, `FfiError` with exact `ERR_*` codes, DoS caps, `vael:ffi` & `node:ffi` `dlopen`/`types` gated by `Permissions.ffi`) |
| `vaeljs.os_native` | `pkgs/os_native/` | Zero-dep C11 shim (POSIX/Win32) | Real `isatty(fd)`, `hostname`, `cpu_count`, `homedir`, `tmpdir`, real `getaddrinfo` DNS lookup, full `stat_json`/`readdir_json`/`remove_path`/`rename_path`/`copy_file` |
| `vaeljs.server` | `pkgs/server/` | Pure Blood over `std.sys.Net` | Real HTTP/1.1 parser & response formatter (64 KiB header cap, 16 MiB body cap, CRLF sanitization), live `TcpServer`, and ordered `TimerQueue` (`setTimeout`/`setInterval`, 4096-timer cap) |
| `vaeljs.worker` | `pkgs/worker/` | `vaeljs.quickjs` + `std.tasks` | Granular per-path/host/env `HostPermissionGate` + real isolated QuickJS-NG workers (`run_worker`, bounded parallel `run_workers_parallel` up to 16 workers, `--tsan` clean) |
| `vaeljs.quickjs` | `pkgs/quickjs/` | Vendored patched QuickJS-NG 0.18.0 | All 3 NeoTales TLA + RegExp `/v` patches, `shareable` `Native`, linear `Runtime`/`Context`/`Value`/`PromiseResolver`, bytecode, `import.meta.url`, dynamic `import()`, `@c_fn` host callbacks + catchable JS exceptions |
| `vaeljs.v8` | `pkgs/v8/` | Deno `rusty_v8` v158.1.0 + `temporal_capi` 0.2.3 | Linear `Isolate`/`Value`/`PromiseResolver`, ES modules + TLA, `import.meta.url`, dynamic `import()`, `terminate_execution`, `@c_fn` host callbacks + catchable JS exceptions |
| `vaeljs.swc` | `pkgs/swc/` | Pure Blood | ECMAScript/TS lexer (nested templates, regex-vs-division), line/col-preserving erasable TS stripper (`abstract` classes/methods, TS function/method/ctor overloads, `readonly` tuples/arrays, `keyof`/`typeof`, ambient `declare`, class modifiers/fields/methods, typed arrow functions, generic calls/`extends`, non-erasable rejections), static ESM scanner (with import attributes), static CJS named-export scanner & facade renderer |
| `vaeljs.module_policy` | `pkgs/module_policy/` | Pure Blood | Format/package/npm classifiers, `is_builtin_blocked` (`node:sys`<->`node:util`), `import_attr` (depth-capped RFC 8259 JSON, BOM, MIME checks), `host` specifier/op validation, layered `PermissionPolicy` + granular CLI `--allow-*=` flag parser |
| `vaeljs.manifest` | `pkgs/manifest/` | Pure Blood | JSONC stripper, `MAX_MANIFEST_BYTES` cap, strict unknown-key rejection, upward discovery, import-map & task lookup, specifier classification, comment-preserving `edit_set_import`/`edit_remove_import` |
| `vaeljs.dts` | `pkgs/dts/` | Pure Blood | `Profile` (`V8`/`Lite`), bundle renderer, `write_types_dir`, declared-export parser |
| `vaeljs.std` | `pkgs/std/` | Upstream Blood (`semver`, `regex`, `csv`, `toml`, `yaml`, `lz4`, `brotli`) + `vendor/blood` (`neotales.uuid`, `neotales.dotenv`, `neotales.crypto`) + `std.crypto` | Unified Blood stdlib facade (`uuid_v4`/`v7`/`validate`, `semver_valid`, `regex_is_match`, `dotenv_parse`, `csv_count_rows`, `csv_to_json`, `toml_to_json`, `yaml_to_json`, `sha256_hex`, `random_bytes`, `lz4_compress`/`decompress`, pure-Blood RFC 1951/1950/1952 `deflate`/`inflate`/`gzip`/`gunzip`/`crc32`, `brotli_decompress`) |
| `vaeljs.sqlite` | `pkgs/sqlite/` | Upstream Blood `bsqlite` via `neotales.db.sqlite` | Linear `Database` (`open_memory`, `open_file`, `exec`, `query`, `query_json`, `exec_batch`, `query_batch_json`, `begin`/`commit`/`rollback`, `close`, 4 MiB SQL cap) |
| `vaeljs.builtins` | `pkgs/builtins/` | Pure Blood + JS | `console` + Web globals (`TextEncoder`/`TextDecoder`, `atob`/`btoa`, `URL`/`URLSearchParams`, `queueMicrotask`, `performance.now`, `setTimeout`/`clearTimeout`/`setInterval`/`clearInterval`, `Headers`/`Request`/`Response`/`fetch`) + 30 `vael:*` ES modules (including `vael:test` with `test.skip`/`skipIf`/`runIf`, `vael:os` with real host OS/arch, `vael:sqlite` with `query()`/`prepare()`, `vael:db`, `vael:messaging`, `vael:compress`, `vael:ffi`) |
| `vaeljs.node_core` | `pkgs/node_core/` | Pure Blood + JS | All 53 canonical `node:*` ES modules backed by real native ops (`node:zlib` real deflate/gzip/brotli, `node:dns` real `getaddrinfo`, `node:os`/`node:tty`/`node:fs` real OS/FS ops, `node:worker_threads` real isolated `Worker`, `node:ffi` real `dlopen`, plus `path`/`events`/`assert`/`util`/`querystring`/`buffer`/`url`/`process`/`crypto`/`timers`/`perf_hooks`/`child_process`/`sqlite`/`stream`/`net`/`tls`/`http`/`https`/`vm`/etc.) |
| `vaeljs.dbapi` | `pkgs/dbapi/` | `vendor/blood/lib/db/api` | DSN dialect parser + credential redaction, migration filename validation |
| `vaeljs.messaging` | `pkgs/messaging/` | `vendor/blood/lib/{nats,amqp}` | NATS/AMQP/Redis subject/name/CRLF validation |
| `vaeljs.npm` | `pkgs/npm/` | Upstream Blood `semver` | `npm:` specifier parser (traversal guards), `package.json` `PackageType`, full conditional `exports` map resolution (`resolve_package_export`), semver matching & highest-version selection |
| `vaeljs.remote` | `pkgs/remote/` | Upstream Blood `http` (`tls`/`tls.io`/`schedule`) | HTTPS-only URL validator, credential & authority blocking, private/loopback/link-local/IPv6 SSRF guard, `fetch_https` + disk-cached `fetch_remote_module_cached` + `resolve_remote_specifier` (16 MiB cap) |
| `vaeljs.lsp` | `pkgs/lsp/` | `vaeljs.swc` + `vaeljs.dts` | Stateful `LspServer` with open document store, JSON-RPC 2.0 `Content-Length` framing (16 MiB cap), `publishDiagnostics`, position-aware `textDocument/hover`, contextual `textDocument/completion`, and `textDocument/definition` |
| `vaeljs.core` | `pkgs/core/` | `vaeljs.v8` | V8 runtime with `globalThis.Vael`, Web globals, native `@c_fn` `__vael_op` host ops (ops 1–40) with per-runtime `Permissions` enforcement, TypeScript `eval_module`, recursive multi-file TS/ESM + import-map + import-attribute + `npm:` CJS-to-ESM facade + SSRF-guarded loader |
| `vaeljs.lite_core` | `pkgs/lite_core/` | `vaeljs.quickjs` | QuickJS-NG runtime with symmetric surface (ops 1–40), `npm:` CJS facade, and per-runtime `Permissions` enforcement |
| `vaeljs.vjs` | `pkgs/vjs/` | `vaeljs.core` + `neotales.args` + `neotales.exec` | `vjs` CLI binary (`run`, `eval`, `test`, `check`, `info`, `task`/`tasks`, `repl`, `types [--out]`, `lsp`, `add [--init]`, `remove`, `db <parse\|redact\|migration>`, `--allow-*`/`--deny-*`, `--version`, `--help`) |
| `vaeljs.vjs_lite` | `pkgs/vjs_lite/` | `vaeljs.lite_core` + `neotales.args` + `neotales.exec` | `vjs-lite` CLI binary with symmetric surface |

## Portable JS Conformance Suite (`tests/js/`, 31 Suites)
All 31 focused `.js` conformance & adversarial suites under `tests/js/{web,vael,node,ffi,esm}/` run on both `vjs` (V8) and `vjs-lite` (QuickJS-NG) with platform gating (`vael:os` `isWindows` + `test.skipIf`/`test.runIf`) and execute natively on `ubuntu-24.04`, `ubuntu-24.04-arm`, `macos-15`, and `windows-2025` CI runners from Ubuntu-cross-compiled binaries (`zig cc` for `linux-arm64`/`macos-arm64`, `clang` + `lld-link` + `xwin` for `windows-amd64`).

## Deferred / Explicitly Out-of-Scope Items

1. **Native Addons (`vaeljs-napi`):**
   - Explicitly deferred; requires exporting ~200+ `napi_*` C symbols from the host executable (`-rdynamic` / Windows `.def`) and a non-blocking async event loop (`napi_create_async_work`, `napi_create_threadsafe_function`).
2. **V8 Startup Snapshots, DevTools Inspector (`node:inspector`), & `vaeljs-playground-wasm`:**
   - Explicitly deferred.
3. **`macos-x64` (`x86_64-apple-darwin`) Cross-Build:**
   - Blocked upstream in Blood 0.0.19 LLVM IR Mach-O x86_64 inline-asm relocation lowering (`unsupported relocation with subtraction expression, symbol '_.fn_...' can not be undefined`); `macos-arm64` builds and links cleanly via `scripts/blood-zig-cc.sh`.

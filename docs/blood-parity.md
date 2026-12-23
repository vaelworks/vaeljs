# VaelJS Blood Port — Parity Status & Remaining Gaps

This document tracks the Blood rewrite of `vaeljs` under `pkgs/` (branch `blood`), backed by upstream Blood packages (`source: .Blood` in `package.lock`) and `vendor/blood` (`neotales/blood`).

## Workspace Packages (`pkgs/`, 19 Packages)

| Blood Package | Path | Backing | Status |
|---|---|---|---|
| `vaeljs.quickjs` | `pkgs/quickjs/` | Vendored patched QuickJS-NG 0.18.0 | All 3 NeoTales TLA + RegExp `/v` patches, linear `Runtime`/`Context`/`Value`/`PromiseResolver`, bytecode, `import.meta.url`, dynamic `import()`, `@c_fn` host callbacks + catchable JS exceptions |
| `vaeljs.v8` | `pkgs/v8/` | Deno `rusty_v8` v158.1.0 + `temporal_capi` 0.2.3 | Linear `Isolate`/`Value`/`PromiseResolver`, ES modules + TLA, `import.meta.url`, dynamic `import()`, `terminate_execution`, `@c_fn` host callbacks + catchable JS exceptions |
| `vaeljs.swc` | `pkgs/swc/` | Pure Blood | ECMAScript/TS lexer (nested templates, regex-vs-division), line/col-preserving erasable TS stripper (including typed arrow functions & non-erasable rejections), static ESM scanner (with import attributes), static CJS named-export scanner & facade renderer |
| `vaeljs.module_policy` | `pkgs/module_policy/` | Pure Blood | Format/package/npm classifiers, `is_builtin_blocked` (`node:sys`<->`node:util`), `import_attr` (depth-capped RFC 8259 JSON, BOM, MIME checks), `host` specifier/op validation, layered `PermissionPolicy` + CLI flag parser |
| `vaeljs.manifest` | `pkgs/manifest/` | Pure Blood | JSONC stripper, `MAX_MANIFEST_BYTES` cap, strict unknown-key rejection, upward discovery, import-map & task lookup, specifier classification |
| `vaeljs.dts` | `pkgs/dts/` | Pure Blood | `Profile` (`V8`/`Lite`), bundle renderer, `write_types_dir`, declared-export parser |
| `vaeljs.std` | `pkgs/std/` | Upstream Blood (`semver`, `regex`, `csv`, `toml`, `yaml`) + `vendor/blood` (`neotales.uuid`, `neotales.dotenv`, `neotales.crypto`) + `std.crypto` | Unified Blood stdlib facade (`uuid_v4`/`v7`/`validate`, `semver_valid`, `regex_is_match`, `dotenv_parse`, `csv_count_rows`, `sha256_hex`, `random_bytes`) |
| `vaeljs.sqlite` | `pkgs/sqlite/` | Upstream Blood `bsqlite` via `neotales.db.sqlite` | Linear `Database` (`open_memory`, `open_file`, `exec`, `query`, `begin`/`commit`/`rollback`, `close`, 4 MiB SQL cap) |
| `vaeljs.builtins` | `pkgs/builtins/` | Pure Blood + JS | `console` + Web globals (`TextEncoder`/`TextDecoder`, `atob`/`btoa`, `URL`/`URLSearchParams`, `queueMicrotask`) + 20 `vael:*` ES modules (including native-backed `vael:uuid`, `vael:dotenv`, `vael:fs`, `vael:env`, `vael:crypto`, `vael:os`) |
| `vaeljs.node_core` | `pkgs/node_core/` | Pure Blood + JS | 13 `node:*` ES modules (`node:path`, `node:events`, `node:assert`, `node:util`, `node:sys`, `node:querystring`, `node:buffer`, `node:url`, `node:os`, `node:process`, `node:fs`, `node:fs/promises`, `node:crypto`) |
| `vaeljs.dbapi` | `pkgs/dbapi/` | `vendor/blood/lib/db/api` | DSN dialect parser + credential redaction, migration filename validation |
| `vaeljs.messaging` | `pkgs/messaging/` | `vendor/blood/lib/{nats,amqp}` | NATS/AMQP/Redis subject/name/CRLF validation |
| `vaeljs.npm` | `pkgs/npm/` | Upstream Blood `semver` | `npm:` specifier parser (traversal guards), `package.json` `PackageType`, semver matching & highest-version selection |
| `vaeljs.remote` | `pkgs/remote/` | Pure Blood | HTTPS-only URL validator, credential blocking, private/loopback/link-local/IPv4-mapped-IPv6 SSRF guard |
| `vaeljs.lsp` | `pkgs/lsp/` | `vaeljs.swc` + `vaeljs.dts` | LSP JSON-RPC 2.0 `Content-Length` framing (16 MiB cap) + TypeScript diagnostics |
| `vaeljs.core` | `pkgs/core/` | `vaeljs.v8` | V8 runtime with `globalThis.Vael`, Web globals, native `@c_fn` `__vael_op` host ops, recursive multi-file TS/ESM + import-map + import-attribute loader |
| `vaeljs.lite_core` | `pkgs/lite_core/` | `vaeljs.quickjs` | QuickJS-NG runtime with symmetric surface |
| `vaeljs.vjs` | `pkgs/vjs/` | `vaeljs.core` + `neotales.args` | `vjs` CLI binary (`run`, `eval`, `test`, `task`, `types`, `lsp`, `--allow-*`/`--deny-*`, `--version`, `--help`) |
| `vaeljs.vjs_lite` | `pkgs/vjs_lite/` | `vaeljs.lite_core` + `neotales.args` | `vjs-lite` CLI binary with symmetric surface |

## Remaining Gaps for 100% Full Feature Parity

1. **Async Event Loop & Timers / Network I/O:**
   - `setTimeout`/`setInterval` + non-blocking `fetch`/`http`/`net`/`tls`/`quic`/`child_process` event loop driving `PromiseResolver` handles from Blood tasks/channels.
2. **Remaining `node:*` Modules (41 of 54):**
   - `node:stream`, `node:timers`, `node:child_process`, `node:http`/`https`/`http2`, `node:net`/`tls`/`dns`/`dgram`, `node:sqlite`, `node:vm`, `node:worker_threads`.
3. **Full Recursive-Descent SWC AST & REPL:**
   - Full AST for complex TS overloads/ambient `declare` blocks/generic call expressions, interactive `vjs repl`, and `vjs lsp` hover/completion/go-to-definition.
4. **Native Addons (`vaeljs-napi`), Dynamic FFI (`vaeljs-ffi`), & V8 Snapshots:**
   - `dlopen` + `@export` `napi_*` C symbols, `libffi` runtime marshaling, V8 startup snapshots, and `worker_threads` structured clone.
5. **Multi-Platform CI & V8 Archive Fetcher:**
   - Blood CI workflow + `librusty_v8.a`/`libtemporal_capi.a` matrix for Linux (`x86_64`/`arm64`), macOS (`arm64`/`x86_64`), and Windows (`x86_64`/`arm64`).

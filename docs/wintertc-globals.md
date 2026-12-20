# Web (WinterTC) globals and runtime-specific exports

VaelJS installs Web/WinterCG globals in three tiers. Which tier applies
depends only on the Node-compatibility profile, not on the engine: `vjs`
(V8) and `vjs-lite` (QuickJS-NG) run the same shared installers
(`vaeljs-builtins` `web_platform.js` / `web_globals.js`, plus the
`vaeljs-node-core` factories) and are tested against the same global lists.
The differences that remain are called out at the end.

## Tier 1: always present (including `--no-node-compat` and `wasm32`)

Installed by the web-platform layer on both engines, before any `node:*`
module exists:

- `TextEncoder`, `TextDecoder`
- `URL`, `URLSearchParams`, and lazy `URLPattern` (materialized on first
  access; identical to the `node:url` export in the node-compat tier)
- `crypto`, `Crypto`, `CryptoKey`, `SubtleCrypto` — the WebCrypto **subset**
  (below)
- `console` with the five shared methods `log`, `debug`, `info`, `warn`,
  `error` (`warn`/`error` go to stderr)

Everything else on `globalThis` in this tier — `fetch`, streams, timers,
`performance`, `queueMicrotask`, `structuredClone`, `EventTarget`, `Blob`,
`atob`/`btoa`, `DOMException`, `WebSocket`, … — is absent. Disabling Node
compatibility (`--no-node-compat`, `compat.nodeCompat: false`) also disables
`node:*` modules, Node globals, and npm CommonJS.

## Tier 2: the default node-compatibility profile

With Node compatibility enabled (the default), `installWebGlobals` copies the
following onto `globalThis`. Globals taken from a `node:*` module are the
identical object to that module's export (e.g. `globalThis.ReadableStream ===
(await import("node:stream/web")).ReadableStream`).

- **Fetch:** `fetch`, `Headers`, `Request`, `Response`. Global `fetch()`
  permits loopback/private endpoints, unlike the SSRF-hardened `vael:fetch`.
- **Streams:** `ReadableStream`, `ReadableStreamBYOBRequest`,
  `ReadableStreamDefaultController`, `ReadableStreamDefaultReader`,
  `WritableStream`, `WritableStreamDefaultController`,
  `WritableStreamDefaultWriter`, `TransformStream`,
  `TransformStreamDefaultController`, `TextEncoderStream`,
  `TextDecoderStream`, `CompressionStream`, `DecompressionStream`
  (`"gzip"`, `"deflate"`, `"deflate-raw"`), `ByteLengthQueuingStrategy`,
  `CountQueuingStrategy`.
- **Body types:** `Blob` and `atob`/`btoa` (from `node:buffer`), `File`,
  `FormData`.
- **Timers & scheduling:** `setTimeout`, `clearTimeout`, `setInterval`,
  `clearInterval` (from `node:timers`) and `queueMicrotask`.
- **Performance:** `performance` plus `Performance`, `PerformanceEntry`,
  `PerformanceMark`, `PerformanceMeasure`, `PerformanceObserver`,
  `PerformanceObserverEntryList`, `PerformanceResourceTiming` (lazy, from
  `node:perf_hooks`).
- **Events & abort:** `Event`, `CustomEvent`, `ErrorEvent`, `CloseEvent`,
  `MessageEvent`, `EventTarget`, `AbortSignal` (`abort`, `any`, `timeout`),
  `AbortController`, `DOMException`, `structuredClone` (bounded: depth 100,
  65,536 nodes, 64 MiB, 4,096 transfer items).
- **Channels & sockets:** `MessageChannel`, `MessagePort`,
  `BroadcastChannel`, and lazy `WebSocket` (bound on first access by the
  node-compat factory).
- **Navigator:** `Navigator` (constructor throws `Illegal constructor`) and
  the `navigator` instance: `navigator.userAgent` is
  `"VaelJS/<package version>"`, `navigator.hardwareConcurrency` comes from
  the host's available parallelism (fallback `1`), and
  `navigator.language` / `navigator.languages` are `"en-US"` / `["en-US"]`.
  `reportError` is also installed.
- **WebCrypto, extended:** because the node-compat factory supplies the
  extended adapter, `crypto.subtle` additionally supports AES-GCM/AES-CBC/
  AES-KW, HKDF, PBKDF2, RSA (`RSASSA-PKCS1`, `RSA-PSS`, `RSA-OAEP`), ECDSA,
  ECDH, Ed25519, and X25519 key generation, import/export (including `jwk`),
  sign/verify, encrypt/decrypt, and derive operations.

Blocking a backing module removes its globals: blocking `node:perf_hooks`
leaves no `performance`/`Performance*` property at all, and blocking
`node:timers` (which also blocks `node:timers/promises`) removes the timer
globals. Blocking `vael:crypto` or `node:crypto` removes the WebCrypto
globals in every tier.

### WebCrypto subset (Tier 1)

Without Node compatibility the factory is created with no extended adapter,
so `crypto` provides `getRandomValues`, `randomUUID`, SHA-2 digests
(SHA-256/384/512; a SHA-1 digest is rejected), and raw HMAC key
import/sign/verify (HMAC accepts SHA-1 for legacy interoperability only —
not for plain digests or HMAC JWK keys). Key generation and all other
algorithms require the extended tier and throw `NotSupportedError`.

## Tier 3: `--node-globals` only

Node-specific globals are **off by default** on both engines and are installed
by a separate installer only when Node compatibility is on and globals are
requested with `--node-globals`, `compat.nodeGlobals` in `vael.jsonc`, or
`VAELJS_NODE_GLOBALS=1` (`--no-node-globals` overrides project and environment
settings):

- `global` (=== `globalThis`)
- `process` (replaceable binding, identical to the `node:process` default export)
- `Buffer` (replaceable binding, identical to the `node:buffer` export)
- `setImmediate`, `clearImmediate` (from `node:timers`)

The flag is a no-op — it installs nothing and does not crash — when Node
compatibility is disabled or compiled out, inside a Lite virtual-filesystem
runtime, or on `wasm32`.

## `vjs` vs `vjs-lite` differences

| Area | `vjs` (V8) | `vjs-lite` (QuickJS-NG) |
| --- | --- | --- |
| Default global surface | Shared installers; identical Tier 1/2 lists | Shared installers; identical Tier 1/2 lists |
| Engine-native globals | `deno_core` pre-installs `Deno`, `__bootstrap`, and `queueMicrotask`; `Deno`/`__bootstrap` are always hidden before user code, and `queueMicrotask` is scrubbed in Tier 1 | QuickJS `Context::full` pre-installs `performance`, `atob`, `btoa`, `DOMException`; `performance` is always removed (Tier 2's comes from `node:perf_hooks`), and `atob`/`btoa`/`DOMException`/`queueMicrotask` are scrubbed in Tier 1 |
| Timers | Always present in the default profile | Absent — including `setImmediate`/`clearImmediate` and a working `AbortSignal.timeout` (it throws `TypeError: AbortSignal.timeout requires timers`) — when the Lite `timers` Cargo feature is off (52 `node:*` modules instead of 54) |
| WebCrypto subset (Tier 1) | Present unless `vael:crypto`/`node:crypto` is blocked | Present only when built with the `node-compat` or `vael-crypto` Cargo feature (and not blocked) |
| `console` | Shared formatted installer | Same shared installer by default; with the `vael-console` feature off, a minimal fallback provides the same five methods with bounded, non-coercing formatting |
| Runtime identity | `Vael.engine === "vael"` | `Vael.engine === "vael-lite"` |

## CLI startup flags: `--env-file` and CA stores

Both CLIs accept these startup-only flags before the script, `-e` code, or
subcommand (the same words after the script are script arguments):

- `--env-file <path>` / `--env-file=<path>` loads dotenv variables and is
  repeatable. Precedence: inline `KEY=VALUE` > existing process environment >
  `--env-file` files, with a later file overriding an earlier one.
- A **single trailing `?`** on an `--env-file` path makes it optional:
  `vjs --env-file ./.env.secret? app.js` and `vjs --env-file=./.env.secret? app.js`
  skip a missing file instead of exiting with code 2, exactly like
  `--env-file-if-exists`. Only one `?` is stripped (`a.env??` names the file
  `a.env?`), a bare `?` is rejected, and on `--env-file-if-exists` a trailing
  `?` is part of the literal path. Optionality excuses only a *missing* file:
  an existing file that is unreadable, malformed, a directory, or contains a
  privileged key (`VAELJS_ALLOW_*`, `HOME`, …) still fails startup.
- CA root store: `--use-bundled-ca` (default; Mozilla `webpki-roots`),
  `--use-system-ca`, or `--use-openssl-ca`; the last flag given wins.
  `--use-system-ca` uses the first existing standard OS bundle file
  (Linux/BSD paths; on macOS and Windows, where no native-store loader is
  wired, it fails loudly instead of silently falling back).
  `--use-openssl-ca` involves no OpenSSL library: in pure Rust it honors
  `SSL_CERT_FILE` (strict primary) or standard OpenSSL bundle paths, plus
  `SSL_CERT_DIR` or standard certificate directories (an explicit missing or
  unreadable `SSL_CERT_DIR` is an error).
- Extra trust anchors are appended on top of the selected base store, in
  order: `VAEL_EXTRA_CA_CERTS`, `NODE_EXTRA_CA_CERTS`, then `SSL_CERT_FILE`
  when it is not already the OpenSSL primary (duplicates removed). These
  variables may also come from an `--env-file` or inline assignment, since
  they are applied before CA resolution; an explicitly named extra-CA file
  that is missing or invalid fails startup. The subcommands these flags do
  not apply to (`types` and `tasks`) reject them.

# `vaeljs.playground_wasm`

Real WebAssembly (`wasm32-wasi` reactor) sandbox wrapping NeoTales' patched QuickJS-NG 0.18.0 (`pkgs/quickjs/vendor/quickjs/`) for in-browser and JS-host playground execution.

## Architecture

- **`playground_wasm.c`**: C11 reactor shim compiling QuickJS-NG 0.18.0 to `wasm32-wasi` with a 4 MiB linear-memory shadow stack (`-z stack-size=4194304`), per-run memory limits (`1 MiB..=32 MiB`, default `16 MiB`), `256 KiB` VM stack cap, interrupt-budget enforcement (`10..=50000`, default `5000`), in-memory virtual ES module loader, Top-Level `await` (TLA) job draining, and `console.*` capture (`512 KiB` per-stream cap).
- **`build.sh`**: Deterministic `zig cc -target wasm32-wasi` build script producing `dist/vaeljs_playground.wasm` (gitignored).
- **`index.js`**: Zero-dependency ESM loader with a minimal pure-JS `wasi_snapshot_preview1` shim that runs in Node.js, Bun, Deno, and browsers.
- **`smoke.mjs`**: End-to-end smoke test suite exercising the compiled WASM binary.
- **`package.blood` / `src/`**: Blood workspace package (`vaeljs.playground_wasm`) exposing the shared sandbox constants, limit clamping, and virtual path helpers.

## Build

Requires `zig` in `PATH`:

```sh
./pkgs/playground_wasm/build.sh
```

Outputs `pkgs/playground_wasm/dist/vaeljs_playground.wasm`.

## JavaScript API

```js
import { loadPlayground } from "./pkgs/playground_wasm/index.js";

const pg = await loadPlayground(); // or pass Uint8Array / ArrayBuffer / WebAssembly.Module

const info = pg.info();
const scriptRes = pg.evalScript("console.log('hi'); 6 * 7");
const moduleRes = pg.evalModule("const x = await Promise.resolve(42); console.log(x);");
const multiRes = pg.runPlayground({
  entry: "/main.js",
  files: {
    "/math.js": "export const add = (a, b) => a + b;",
    "/main.js": "import { add } from './math.js'; console.log(add(20, 22));",
  },
  mode: "run", // "run" | "module" | "script"
  memoryLimitBytes: 16 * 1024 * 1024,
  interruptBudget: 5000,
});

pg.dispose();
```

## Verification

```sh
# Build the WASM binary
./pkgs/playground_wasm/build.sh

# Run end-to-end WASM smoke tests
node pkgs/playground_wasm/smoke.mjs
bun pkgs/playground_wasm/smoke.mjs

# Run Blood package checks and tests
blood test pkgs/playground_wasm
blood check pkgs/
blood lint pkgs/
```

# `vaeljs.quickjs`

Blood bindings for NeoTales' patched [QuickJS-NG](https://quickjs-ng.github.io/quickjs/) 0.18.0 engine (matching `vaeljs-quickjs-sys`).

## Vendored Engine Patches

The vendored C sources in `vendor/quickjs/` include all three NeoTales engine patches:

1. `0001-tla-clear-async-evaluation.patch` — clears `async_evaluation` when a module settles successfully, including synchronous parents of top-level `await` dependencies.
2. `0002-tla-rejection-order.patch` — rejects a module's capability before propagating rejection to its async parents.
3. `0003-libregexp-v-inclass.patch` — applies RegExp `/v` class restrictions only inside character classes.

## Running Tests

```sh
blood test pkgs/quickjs
```

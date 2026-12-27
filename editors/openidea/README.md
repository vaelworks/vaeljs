# VaelJS (`vjs`) for OpenIDEA

Syntax highlighting and LSP support for VaelJS (`.vts`, `.vjs`) in [OpenIDEA](https://github.com/l0ng-ai/openidea) — the Rust/Tauri, IntelliJ-like IDE with built-in LSP support.

## Contents

- `vaeljs.json` — reference configuration wiring up:
  - file associations: `*.vts` → `vaeljs` (TypeScript grammar), `*.vjs` → `vaeljs-js` (JavaScript grammar), `vael.jsonc`/`vael.json` → `jsonc`, and `vjs`/`vjs-lite` shebang detection (`firstLineMatch: "^#!.*\\bvjs(?:-lite)?\\b"`);
  - one language server, `vaeljs-lsp`: `command: "vjs"`, `args: ["lsp"]`, for `*.vts`, `*.vjs`, `vael.jsonc`, and `vael.json`;
  - the reused TextMate grammar registration (`scopeName: "source.vts"`, `fileTypes: ["vts", "vjs"]`).
- `syntaxes/vaeljs.tmLanguage.json` — the TextMate grammar, reused verbatim from [`editors/ttt/vaeljs.tmLanguage.json`](../ttt/vaeljs.tmLanguage.json): `vael:*` and `node:*` module specifiers, the `Vael` global, TypeScript/JavaScript keywords, types, strings and template literals (with `${...}` interpolation), comments, numbers, functions, and operators, including `source.ts` for the remaining TypeScript constructs.

## Prerequisites

Install `vjs` so it is on your `PATH` (see the top-level README / <https://vaeljs.com/getting-started/installation/>) and confirm the language server runs:

```sh
vjs lsp --help
```

## Setup

OpenIDEA is a young IDE; its settings surface is evolving. Apply the three parts of `vaeljs.json` in whichever settings screen your build exposes — nothing here depends on a VAELJS-specific plugin, only on OpenIDEA's built-in file-association, LSP, and TextMate support:

1. **File associations.** In OpenIDEA's file-types / associations settings (or user config directory — `~/.config/openidea/` on Linux; check OpenIDEA's own README for your platform), register:
   - `*.vts` → TypeScript (`vaeljs`)
   - `*.vjs` → JavaScript (`vaeljs-js`)
   - `vael.jsonc`, `vael.json` → JSONC (`jsonc`)
   - shebang `#!…vjs` / `vjs-lite` → `vaeljs` (first-line match above), so extensionless scripts get highlighting too.

   If your build accepts a config file verbatim, copy this directory's `vaeljs.json` into the OpenIDEA user-config directory and restart; otherwise transcribe the `fileAssociations` array by hand.

2. **TextMate grammar.** Point OpenIDEA's TextMate grammar loader at `syntaxes/vaeljs.tmLanguage.json` from this directory (absolute path, or copy `syntaxes/` next to your imported `vaeljs.json`), scoped to `source.vts` for file types `vts` and `vjs`.

3. **Language server.** In OpenIDEA's LSP settings add a server:
   - **id:** `vaeljs-lsp`
   - **command:** `vjs`
   - **args:** `lsp`
   - **file patterns:** `*.vts`, `*.vjs`, `vael.jsonc`, `vael.json`

Restart OpenIDEA and open a `.vts` file to verify: the VaelJS grammar should highlight `vael:*`/`node:*` specifiers, and `vjs lsp` should provide diagnostics, completion, hover, and document symbols.

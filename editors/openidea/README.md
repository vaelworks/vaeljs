# VaelJS (`vjs`) for OpenIDEA

Syntax highlighting and LSP support for VaelJS (`.vts`, `.vjs`) in [OpenIDEA](https://github.com/l0ng-ai/openidea) — the Rust/Tauri, IntelliJ-like IDE with built-in LSP support.

## Contents

Upstream OpenIDEA defines languages with `languages/*.toml` files (see
[`l0ng-ai/openidea/languages/`](https://github.com/l0ng-ai/openidea/tree/main/languages),
e.g. `typescript.toml` / `javascript.toml`). This directory follows that
upstream schema:

- `vaeljs.toml` — upstream-schema language definition: `id = "vaeljs"`,
  `name = "VaelJS"`, `extensions = ["vts"]`, `line-comment = "//"`,
  `block-comment = ["/*", "*/"]`, `indent = { tab-size = 2, insert-spaces = true }`,
  `tree-sitter = "typescript"`, and one `[[language-servers]]` entry
  (`name = "vaeljs-lsp"`, `command = "vjs"`, `args = ["lsp"]`,
  `root-markers = ["vael.jsonc", "vael.json", "vael.lock"]`,
  `install-hint = "https://vaeljs.com/getting-started/installation/"`).
- `vaeljs-js.toml` — same shape for VaelJS JavaScript files:
  `id = "vaeljs-js"`, `name = "VaelJS JavaScript"`, `extensions = ["vjs"]`,
  `tree-sitter = "javascript"`, and the same `vaeljs-lsp` server entry.
- `syntaxes/vaeljs.tmLanguage.json` — the TextMate grammar (`scopeName: "source.vts"`, `fileTypes: ["vts", "vjs"]`), reused verbatim from [`editors/ttt/vaeljs.tmLanguage.json`](../ttt/vaeljs.tmLanguage.json) in the [`vaelworks/ttt-vaeljs`](https://github.com/vaelworks/ttt-vaeljs) submodule: `vael:*` and `node:*` module specifiers, the `Vael` global, TypeScript/JavaScript keywords, types, strings and template literals (with `${...}` interpolation), comments, numbers, functions, and operators, including `source.ts` for the remaining TypeScript constructs.

## Prerequisites

Install `vjs` so it is on your `PATH` (see the top-level README / <https://vaeljs.com/getting-started/installation/>) and confirm the language server runs:

```sh
vjs lsp --help
```

## Setup

Copy/symlink this directory's language files (and `syntaxes/`) into
OpenIDEA's user language directory — `~/.config/openidea/` on Linux; check
OpenIDEA's own docs for your platform — or transcribe the two TOML files
into its languages configuration:

1. `vaeljs.toml` registers `*.vts` as `vaeljs` (TypeScript tree-sitter
   grammar, `//` line comments, `/* … */` block comments, 2-space indent).
2. `vaeljs-js.toml` registers `*.vjs` as `vaeljs-js` (JavaScript tree-sitter
   grammar, same comment/indent settings).
3. Each file's `[[language-servers]]` entry starts `vjs lsp` (server name
   `vaeljs-lsp`) in projects rooted at `vael.jsonc` / `vael.json` /
   `vael.lock`.
4. Point OpenIDEA's TextMate grammar loader at
   `syntaxes/vaeljs.tmLanguage.json`, scoped to `source.vts` for file types
   `vts` and `vjs`.

Restart OpenIDEA and open a `.vts` file to verify: the VaelJS grammar should highlight `vael:*`/`node:*` specifiers, and `vjs lsp` should provide diagnostics, completion, hover, and document symbols.

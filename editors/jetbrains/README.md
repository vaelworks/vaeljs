# VaelJS (`vjs`) for JetBrains IDEs

Syntax highlighting and LSP support for VaelJS (`.vts`, `.vjs`) in IntelliJ IDEA, WebStorm, Rider, and Fleet, via the editor's TextMate grammar support plus `vjs lsp`.

## Contents

- `package.json` — TextMate bundle manifest declaring the `vaeljs` language (`.vts`, `.vjs`) and manifest files (`vael.jsonc`, `vael.json`), pointing at the grammar below.
- `syntaxes/vaeljs.tmLanguage.json` — the TextMate grammar (`scopeName: "source.vts"`, `fileTypes: ["vts", "vjs"]`, `firstLineMatch: "^#!.*\\bvjs(?:-lite)?\\b"`), identical in style to [`editors/ttt/vaeljs.tmLanguage.json`](../ttt/vaeljs.tmLanguage.json): `vael:*` and `node:*` module specifiers, the `Vael` global, TypeScript/JavaScript keywords, types, strings and template literals (with `${...}` interpolation), comments, numbers, functions, and operators, including `source.ts` for the remaining TypeScript constructs.

## Prerequisites

Install `vjs` so it is on your `PATH` (see the top-level README / <https://vaeljs.com/getting-started/installation/>) and confirm the language server runs:

```sh
vjs lsp --help
```

## 1. Load the TextMate bundle

JetBrains IDEs ship the **TextMate Bundles** plugin (enabled by default in recent versions; otherwise enable it under **Settings | Plugins**). It loads VS Code–style bundles: a directory containing `package.json` and `syntaxes/*.tmLanguage.json`.

1. Copy this whole directory into a stable location, for example:
   ```sh
   cp -R editors/jetbrains ~/.config/vaeljs-textmate-bundle
   # or symlink during development:
   # ln -s "$PWD/editors/jetbrains" ~/.config/vaeljs-textmate-bundle
   ```
2. Open **Settings | Editor | TextMate Bundles**, click **+**, and select the directory containing `package.json` (e.g. `~/.config/vaeljs-textmate-bundle`).
3. In Fleet, open **Settings**, add the same directory under the TextMate grammars / bundles setting, if present in your build.

Restart the IDE (or reopen the file) — `.vts`/`.vjs` files should now use the VaelJS TextMate grammar.

## 2. Associate file types

Confirm (or set) the file-type associations under **Settings | Editor | File Types**:

| Pattern | Associate with |
| --- | --- |
| `*.vts` | TypeScript (so the built-in TypeScript parser, not just TextMate highlighting, is used) |
| `*.vjs` | JavaScript |
| `vael.jsonc` / `vael.json` | JSON5 / JSONC (JSON with comments) — pick the JSON type that allows `//` comments in your IDE build |

Steps: open **Settings | Editor | File Types**, select **TypeScript** (or **JavaScript**), click **+** in *Registered Patterns*, and add `*.vts` (or `*.vjs`). For manifests, select **JSON5** (or your build's JSONC type) and register `vael.jsonc`; `vael.json` can stay plain JSON.

> Note: without the `*.vts` → TypeScript association the TextMate grammar still highlights the file, but code insight (resolving, inspections) will not treat it as TypeScript.

## 3. Wire up `vjs lsp`

There are two supported routes; pick one.

### Option A — LSP4IJ plugin (recommended for IntelliJ IDEA / WebStorm / Rider)

1. Install the **LSP4IJ** plugin from the JetBrains Marketplace (**Settings | Plugins | Marketplace**, search “LSP4IJ”) and restart the IDE.
2. Open **Settings | Language Servers** (the LSP4IJ page) and add a server:
   - **Server ID / name:** `vaeljs-lsp`
   - **Command:** `vjs`
   - **Arguments:** `lsp`
   - **Extensions / file patterns:** `*.vts`, `*.vjs`, `vael.jsonc`
3. Reopen a `.vts`/`.vjs` file — diagnostics, completion, hover, and document symbols from `vjs lsp` should appear.

### Option B — built-in JetBrains LSP (where available)

In IDEs/builds that expose the built-in LSP API (**Settings | Languages & Frameworks | Language Servers**, or the “custom language server” entries in newer builds):

1. Add a server named `vaeljs-lsp` with command `vjs` and argument `lsp`.
2. Map it to file patterns `*.vts`, `*.vjs`, and `vael.jsonc`.
3. Reopen a VaelJS file to verify.

Fleet users: Fleet's built-in LSP support takes the same command (`vjs`, args `lsp`) and the same file patterns in its LSP settings screen, where present.

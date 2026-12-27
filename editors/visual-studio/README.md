# VaelJS (`vjs`) for Visual Studio

Syntax highlighting for VaelJS (`.vts`, `.vjs`) in Microsoft Visual Studio (Windows), using Visual Studio's TextMate grammar support.

## Contents

- `vaeljs.tmLanguage.json` — the TextMate grammar (`scopeName: "source.vts"`, `fileTypes: ["vts", "vjs"]`, `firstLineMatch: "^#!.*\\bvjs(?:-lite)?\\b"`), same as [`editors/ttt/vaeljs.tmLanguage.json`](../ttt/vaeljs.tmLanguage.json): `vael:*` and `node:*` module specifiers, the `Vael` global, TypeScript/JavaScript keywords, types, strings and template literals (with `${...}` interpolation), comments, numbers, functions, and operators, including `source.ts` for the remaining TypeScript constructs.
- `language-configuration.json` — language configuration for the grammar: `//` and `/* */` comments, bracket pairs, auto-closing and surrounding pairs, region folding markers, indentation rules, and the word pattern.

## Prerequisites

Install `vjs` so it is on your `PATH` (see the top-level README / <https://vaeljs.com/getting-started/installation/>). Visual Studio itself does not run `vjs lsp` through this grammar — this integration is highlighting/configuration only; use one of the LSP-capable editors (VS Code, Helix, Emacs, JetBrains, …) for `vjs lsp` diagnostics and completion.

## Install

Visual Studio loads user TextMate grammars from `%USERPROFILE%\.vs\Extensions\`. Create (or reuse) a folder for this grammar and copy both files into it:

```bat
mkdir %USERPROFILE%\.vs\Extensions\vaeljs
copy editors\visual-studio\vaeljs.tmLanguage.json %USERPROFILE%\.vs\Extensions\vaeljs\
copy editors\visual-studio\language-configuration.json %USERPROFILE%\.vs\Extensions\vaeljs\
```

For example, in PowerShell:

```powershell
New-Item -ItemType Directory -Force "$env:USERPROFILE\.vs\Extensions\vaeljs"
Copy-Item editors\visual-studio\vaeljs.tmLanguage.json "$env:USERPROFILE\.vs\Extensions\vaeljs\"
Copy-Item editors\visual-studio\language-configuration.json "$env:USERPROFILE\.vs\Extensions\vaeljs\"
```

Restart Visual Studio, then open a `.vts` or `.vjs` file to verify highlighting:

```bat
devenv script.vts
```

## File associations

- `*.vts` and `*.vjs` are picked up by the grammar's `fileTypes` (`["vts", "vjs"]`), and files whose first line is `#!/usr/bin/env vjs` (or `vjs-lite`) match via `firstLineMatch`. On Windows the shebang case mainly matters for extensionless scripts opened from WSL or a shared checkout.
- `vael.jsonc` / `vael.json` manifests: no VaelJS grammar is registered for them here. Open them as JSON/JSONC: Visual Studio treats `.json` as JSON by default; for `vael.jsonc` (which allows `//` comments) use *Open With…* → JSON editor if needed, or rename a copy to `vael.json` only if it contains no comments. Do not associate `*.jsonc` wholesale to the VaelJS grammar — it is scoped to `source.vts` TypeScript-like code.
- If `.vts` files open in another Windows editor instead of Visual Studio, fix the Windows shell file association (*Settings → Apps → Default apps → Choose defaults by file extension*) — that is separate from the in-editor grammar registration above.

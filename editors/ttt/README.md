# VaelJS (`vjs`) for TTT

Syntax highlighting and LSP support for VaelJS (`.vts`, `.vjs`) in [TTT](https://github.com/eugenioenko/ttt) (`eugenioenko/ttt`).

## Contents

- `vaeljs.tmLanguage.json` — a TextMate grammar (`scopeName: "source.vts"`, `fileTypes: ["vts", "vjs"]`, `firstLineMatch: "^#!.*\\bvjs(?:-lite)?\\b"`) highlighting `vael:*` and `node:*` module specifiers, the `Vael` global, TypeScript/JavaScript keywords and types, strings and template literals (with `${...}` interpolation), comments, numbers, functions, and operators, and including `source.ts` for the remaining TypeScript constructs.

## Prerequisites

Build and install `vjs` so it is available on your `PATH` (see the
top-level README / <https://vaeljs.com/getting-started/installation/>), then
confirm the language server runs:

```sh
vjs lsp --help
```

## Register the TextMate grammar in TTT

Copy/symlink the grammar into TTT's grammars directory:

```sh
mkdir -p ~/.config/ttt/grammars
cp editors/ttt/vaeljs.tmLanguage.json ~/.config/ttt/grammars/vaeljs.tmLanguage.json
# or symlink during development:
ln -s "$PWD/editors/ttt/vaeljs.tmLanguage.json" ~/.config/ttt/grammars/vaeljs.tmLanguage.json
```

Then register the grammar in `~/.config/ttt/settings.json`:

```json
{
  "editor": {
    "grammars": [
      {
        "path": "grammars/vaeljs.tmLanguage.json",
        "fileTypes": ["vts", "vjs"]
      }
    ]
  }
}
```

Restart TTT and open a `.vts` or `.vjs` file to verify highlighting.

## Register the `vjs lsp` server (`vaeljs-lsp`) in TTT

Add a `vaeljs-lsp` server entry to `~/.config/ttt/settings.json`:

```json
{
  "lsp": {
    "servers": {
      "vaeljs-lsp": {
        "command": ["vjs", "lsp"],
        "languages": {
          ".vts": "typescript",
          ".vjs": "javascript"
        }
      }
    }
  }
}
```

Once registered, TTT provides `vjs lsp` diagnostics, completion, hover, and
document symbols for `.vts`/`.vjs` files.

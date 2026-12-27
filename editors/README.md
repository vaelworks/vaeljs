# VaelJS editor integrations

Lightweight in-repo editor configurations, plus pointers to the full
editor plugins (maintained as git submodules under `editors/`).
Integrations that support LSP target the same language server —
`vjs lsp` — while lightweight highlighting-only integrations (Nano,
Vim) provide syntax highlighting without LSP. All integrations target
the same file types: `.vts` and `.vjs` scripts (`#!/usr/bin/env vjs` /
`vjs-lite`), and `vael.jsonc` / `vael.json` manifests.

## Supported editors

| Editor | Path | Upstream / notes |
| --- | --- | --- |
| VS Code / Open VSX | [`editors/vscode`](vscode) | [`vaelworks/vaeljs-vscode-plugin`](https://github.com/vaelworks/vaeljs-vscode-plugin) — full extension (grammar, `vjs lsp`), also on Open VSX; git submodule |
| Zed | [`editors/zed`](zed) | [`vaelworks/zed-vaeljs`](https://github.com/vaelworks/zed-vaeljs) — Zed extension wrapping `vjs lsp`; git submodule |
| Neovim | [`editors/neovim`](neovim) | [`vaelworks/vaeljs.nvim`](https://github.com/vaelworks/vaeljs.nvim) — Neovim plugin: filetype detection, Vim syntax overlays + built-in TS/JS tree-sitter, and `vjs lsp` integration; git submodule |
| Fresh | [`editors/fresh`](fresh) | [`vaelworks/fresh-vaeljs`](https://github.com/vaelworks/fresh-vaeljs) — Fresh editor integration; git submodule |
| TTT | [`editors/ttt`](ttt) | In-repo TextMate grammar (`vaeljs.tmLanguage.json`) + `vaeljs-lsp` settings snippet — see [`editors/ttt/README.md`](ttt/README.md) |
| GNU Nano | [`editors/nano`](nano) | In-repo `vaeljs.nanorc` syntax highlighting — see [`editors/nano/README.md`](nano/README.md) |
| Vim | [`editors/vim`](vim) | In-repo `ftdetect`/`syntax` for Vim 8+/9+ (classic POSIX `vi` unsupported) — see [`editors/vim/README.md`](vim/README.md); Neovim users should use `editors/neovim` |

## `vjs lsp` setup

Most integrations above are thin wrappers around the language server
built into the `vjs` binary. Make sure `vjs` is on your `PATH` (see the
top-level README / <https://vaeljs.com/getting-started/installation/>),
then register a server named `vaeljs-lsp` that runs:

```sh
vjs lsp
# i.e. "command": "vjs", "args": ["lsp"]
```

That single server provides diagnostics (syntax / erasable-TypeScript
errors and `vael:*` / `node:*` / manifest import validation), completion,
hover, and document symbols for `.vts` / `.vjs` files in every editor
that consumes LSP. TTT configures `vjs lsp` directly via its settings
(see [`editors/ttt/README.md`](ttt/README.md)); Nano and Vim provide
syntax highlighting only and do not configure `vjs lsp`. VS Code, Zed,
Neovim, and Fresh wire it up in their submodule plugins.

## Git submodules

The VS Code, Zed, Neovim, and Fresh integrations live in
[`vaelworks`](https://github.com/vaelworks) repositories vendored here
as git submodules. After cloning, initialise them with:

```sh
git submodule update --init --recursive
```

Re-run the same command after pulling changes that move a submodule
pin, or use `git pull --recurse-submodules`.

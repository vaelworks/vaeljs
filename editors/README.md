# VaelJS editor integrations

Lightweight in-repo editor configurations, plus pointers to the full
editor plugins (maintained as git submodules under `editors/`).
Integrations that support LSP target the same language server —
`vjs lsp` — while lightweight highlighting-only integrations (Nano,
Vim, Visual Studio, bat/delta) provide syntax highlighting without LSP.
All integrations target the same file types: `.vts` and `.vjs` scripts
(`#!/usr/bin/env vjs` /
`vjs-lite`), and `vael.jsonc` / `vael.json` manifests.

## Supported editors

| Editor | Path | Upstream / notes |
| --- | --- | --- |
| VS Code / Open VSX | [`editors/vscode`](vscode) | [`vaelworks/vaeljs-vscode-plugin`](https://github.com/vaelworks/vaeljs-vscode-plugin) — full extension (grammar, `vjs lsp`), also on Open VSX; published to both marketplaces via OIDC Trusted Publishing only (no token secrets); git submodule |
| Zed | [`editors/zed`](zed) | [`vaelworks/zed-vaeljs`](https://github.com/vaelworks/zed-vaeljs) — Zed extension wrapping `vjs lsp`; git submodule |
| Neovim | [`editors/neovim`](neovim) | [`vaelworks/vaeljs.nvim`](https://github.com/vaelworks/vaeljs.nvim) — Neovim plugin: filetype detection, Vim syntax overlays + built-in TS/JS tree-sitter, and `vjs lsp` integration; git submodule |
| Fresh | [`editors/fresh`](fresh) | [`vaelworks/fresh-vaeljs`](https://github.com/vaelworks/fresh-vaeljs) — Fresh editor integration; git submodule |
| TTT | [`editors/ttt`](ttt) | In-repo TextMate grammar (`vaeljs.tmLanguage.json`) + `vaeljs-lsp` settings snippet — see [`editors/ttt/README.md`](ttt/README.md) |
| GNU Nano | [`editors/nano`](nano) | In-repo `vaeljs.nanorc` syntax highlighting — see [`editors/nano/README.md`](nano/README.md) |
| Vim | [`editors/vim`](vim) | In-repo `ftdetect`/`syntax` for Vim 8+/9+ (classic POSIX `vi`: see [`editors/vi`](vi)) — see [`editors/vim/README.md`](vim/README.md); Neovim users should use `editors/neovim` |
| POSIX vi | [`editors/vi`](vi) | In-repo `vaeljs.exrc` portable POSIX `ex`/`vi` config (`set tabstop=2 shiftwidth=2 autoindent showmatch`, `vjs run`/`vjs test` from vi) for POSIX `vi` / `nvi` / BusyBox `vi` — no syntax highlighting or LSP (use Vim/Neovim for those) — see [`editors/vi/README.md`](vi/README.md) |
| Helix | [`editors/helix`](helix) | In-repo `languages.toml` registering `vjs-lsp` (`vjs lsp`) for `vaeljs` (`.vts`), `vaeljs-js` (`.vjs`), and `vael.jsonc` — see [`editors/helix/README.md`](helix/README.md) |
| JetBrains IDEs | [`editors/jetbrains`](jetbrains) | In-repo TextMate bundle (`package.json` + `syntaxes/vaeljs.tmLanguage.json`) for IntelliJ IDEA / WebStorm / Rider / Fleet, with `vjs lsp` via LSP4IJ or built-in LSP — see [`editors/jetbrains/README.md`](jetbrains/README.md) |
| Visual Studio | [`editors/visual-studio`](visual-studio) | [`vaelworks/vaeljs-vs-plugin`](https://github.com/vaelworks/vaeljs-vs-plugin) — TextMate grammar (`Grammars/vaeljs.tmLanguage.json`) + `language-configuration.json` VSIX extension (highlighting only), also installable manually under `%USERPROFILE%\.vs\Extensions\vaeljs\`; published to the Visual Studio Marketplace via OIDC Trusted Publishing only (`VsixPublisher.exe -oidc`, no token secrets); git submodule — see [`editors/visual-studio/README.md`](visual-studio/README.md) |
| OpenIDEA | [`editors/openidea`](openidea) | In-repo `vaeljs.json` config (file associations + `vjs lsp` + reused TextMate grammar) for OpenIDEA — see [`editors/openidea/README.md`](openidea/README.md) |
| Emacs | [`editors/emacs`](emacs) | In-repo `vaeljs-mode.el` major modes (`vaeljs-ts-mode`/`vaeljs-mode`) with Eglot + lsp-mode registration for `vjs lsp` — see [`editors/emacs/README.md`](emacs/README.md) |
| bat / delta | [`editors/bat`](bat) | In-repo `VaelJS.sublime-syntax` for bat and git-delta (highlighting only) — see [`editors/bat/README.md`](bat/README.md) |

## Install from Source

All 14 editors can be installed (or uninstalled) from this checkout with
one command, using whichever shell you already have — the four scripts
share the same CLI, safety guarantees (existing user config is preserved;
managed blocks/marked directories are updated idempotently; `--force` is
required to overwrite non-managed files), and coverage:

```sh
# Bash — Linux/macOS/WSL/Git Bash
./editors/install.sh --editor all

# PowerShell — Windows/macOS/Linux
pwsh ./editors/install.ps1 -Editor all

# VaelJS — cross-platform (vjs needs --allow-all; vjs-lite does not)
vjs --allow-all ./editors/install.vts --editor all
vjs-lite ./editors/install.vts --editor all

# VaelShell — cross-platform (-- stops vsh intercepting --dry-run/--help)
vsh ./editors/install.vsh -- --editor all
```

Select specific editors instead of `all` — `--editor` is repeatable and
comma-separated, and bare positional names also work:

```sh
./editors/install.sh --editor nano,vi --editor helix
pwsh ./editors/install.ps1 -Editor nano,vi -Editor helix
vjs --allow-all ./editors/install.vts --editor nano,vi --editor helix
vjs-lite ./editors/install.vts --editor nano,vi --editor helix
vsh ./editors/install.vsh -- --editor nano,vi --editor helix
./editors/install.sh nano vim
```

Use `vjs --allow-all ./editors/install.vts ...` with `vjs`; with
`vjs-lite` use `vjs-lite ./editors/install.vts ...` (no `--allow-all`
needed). For VaelShell pass `--` before script flags —
`vsh ./editors/install.vsh -- --editor all` — so `vsh` does not
intercept `--dry-run`/`--help` itself.

Useful flags (same in all four scripts):

```sh
./editors/install.sh --list                     # list editors + target paths
./editors/install.sh --dry-run --editor all     # show actions, change nothing
./editors/install.sh --uninstall --editor all   # remove what was installed
./editors/install.sh --force --editor nano      # overwrite non-managed files
./editors/install.sh --help
vsh ./editors/install.vsh -- --dry-run --editor all
vsh ./editors/install.vsh -- --help
vjs --allow-all ./editors/install.vts --help
```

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
(see [`editors/ttt/README.md`](ttt/README.md)); Nano, Vim, Visual
Studio, and bat/delta provide syntax highlighting only and do not
configure `vjs lsp`. VS Code, Zed, Neovim, and Fresh wire it up in
their submodule plugins (Visual Studio's submodule plugin is
highlighting-only and does not configure `vjs lsp`); Helix, JetBrains, OpenIDEA, and Emacs wire
it up via their in-repo configurations above.

## Git submodules

The VS Code, Visual Studio, Zed, Neovim, and Fresh integrations live in
[`vaelworks`](https://github.com/vaelworks) repositories vendored here
as git submodules. Both the VS Code (`editors/vscode`) and Visual
Studio (`editors/visual-studio`) extensions publish to their
marketplaces via GitHub Actions OIDC Trusted Publishing only — no
token secrets are stored in either publishing repository. After
cloning, initialise them with:

```sh
git submodule update --init --recursive
```

Re-run the same command after pulling changes that move a submodule
pin, or use `git pull --recurse-submodules`.

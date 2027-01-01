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
| Zed | [`editors/zed`](zed) | [`vaelworks/zed-vaeljs`](https://github.com/vaelworks/zed-vaeljs) — Zed extension wrapping `vjs lsp`, including the Rust Wasm extension crate (`Cargo.toml`/`src/lib.rs`, `zed_extension_api`) required by Zed's official extension registry; git submodule |
| Neovim | [`editors/neovim`](neovim) | [`vaelworks/vaeljs.nvim`](https://github.com/vaelworks/vaeljs.nvim) — Neovim plugin: filetype detection, Vim syntax overlays + built-in TS/JS tree-sitter, and `vjs lsp` integration; git submodule |
| Fresh | [`editors/fresh`](fresh) | [`vaelworks/fresh-vaeljs`](https://github.com/vaelworks/fresh-vaeljs) — Fresh editor integration; git submodule |
| TTT | [`editors/ttt`](ttt) | [`vaelworks/ttt-vaeljs`](https://github.com/vaelworks/ttt-vaeljs) — standalone TTT plugin (`plugin.ttt.json` + `init.lua` commands + TextMate grammar) installable via TTT's **Plugins: Install from URL**; git submodule — see [`editors/ttt/README.md`](ttt/README.md) |
| GNU Nano | [`editors/nano`](nano) | In-repo `vaeljs.nanorc` syntax highlighting — see [`editors/nano/README.md`](nano/README.md) |
| Vim | [`editors/vim`](vim) | In-repo `ftdetect`/`syntax` for Vim 8+/9+ (classic POSIX `vi`: see [`editors/vi`](vi)) — see [`editors/vim/README.md`](vim/README.md); Neovim users should use `editors/neovim` |
| POSIX vi | [`editors/vi`](vi) | In-repo `vaeljs.exrc` portable POSIX `ex`/`vi` config (`set tabstop=2 shiftwidth=2 autoindent showmatch`, `vjs run`/`vjs test` from vi) for POSIX `vi` / `nvi` / BusyBox `vi` — no syntax highlighting or LSP (use Vim/Neovim for those) — see [`editors/vi/README.md`](vi/README.md) |
| Helix | [`editors/helix`](helix) | [`vaelworks/helix-vaeljs`](https://github.com/vaelworks/helix-vaeljs) — `languages.toml` registering `vjs-lsp` (`vjs lsp`) for `vaeljs` (`.vts`), `vaeljs-js` (`.vjs`), and `vael.jsonc`; git submodule — see [`editors/helix/README.md`](helix/README.md) |
| JetBrains IDEs | [`editors/jetbrains`](jetbrains) | In-repo TextMate bundle (`package.json` + `syntaxes/vaeljs.tmLanguage.json`) for IntelliJ IDEA / WebStorm / Rider / Fleet, with `vjs lsp` via LSP4IJ or built-in LSP — see [`editors/jetbrains/README.md`](jetbrains/README.md) |
| Visual Studio | [`editors/visual-studio`](visual-studio) | [`vaelworks/vaeljs-vs-plugin`](https://github.com/vaelworks/vaeljs-vs-plugin) — TextMate grammar (`Grammars/vaeljs.tmLanguage.json`) + `language-configuration.json` VSIX extension (highlighting only), also installable manually under `%USERPROFILE%\.vs\Extensions\vaeljs\`; published to the Visual Studio Marketplace via OIDC Trusted Publishing only (`VsixPublisher.exe -oidc`, no token secrets); git submodule — see [`editors/visual-studio/README.md`](visual-studio/README.md) |
| OpenIDEA | [`editors/openidea`](openidea) | In-repo upstream-schema `languages/*.toml` definitions (`vaeljs.toml` for `.vts`, `vaeljs-js.toml` for `.vjs`, each with a `vaeljs-lsp` `vjs lsp` server) + reused TextMate grammar for OpenIDEA — see [`editors/openidea/README.md`](openidea/README.md) |
| Emacs | [`editors/emacs`](emacs) | In-repo `vaeljs-mode.el` major modes (`vaeljs-ts-mode`/`vaeljs-mode`) with Eglot + lsp-mode registration for `vjs lsp` — see [`editors/emacs/README.md`](emacs/README.md) |
| bat / delta | [`editors/bat`](bat) | In-repo `VaelJS.sublime-syntax` for bat and git-delta (highlighting only) — see [`editors/bat/README.md`](bat/README.md) |

## Mixed Node/Deno + VaelJS repos (per-path LSP fallback)

In a mixed repository, configure the VaelJS LSP as the server for both
VaelJS and ordinary TypeScript/JavaScript files. The built-in server keeps
`.vts`, `.vjs`, and `vael*.jsonc` files; `.ts`/`.js` paths can route to an
external server:

```sh
vjs lsp --fallback-ts
```

`--fallback-ts` auto-detects `vtsls`, `typescript-language-server`, or
`tsc --lsp --stdio` on `PATH`. Or choose the process explicitly with
`vjs lsp --fallback <cmd> [--fallback-arg <arg>...]`, for example
`vjs lsp --fallback vtsls --fallback-arg --stdio`. The verbatim form
`vjs lsp -- <cmd> [args...]` also sets the fallback command.

Routing for TypeScript/JavaScript paths is ordered: `disablePaths` wins,
then `enablePaths` (when non-empty), then an ancestor `vael.jsonc` or
`vaeljs.jsonc` selects VaelJS; other paths use the fallback. `.vts`,
`.vjs`, and VaelJS manifest files always stay with VaelJS. With no
fallback configured, bare `vjs lsp` keeps its backwards-compatible
standalone `.ts`/`.js` behavior.

Workspace manifests may safely select paths but cannot select a fallback:
their `lsp` section honors only `enablePaths` and `disablePaths`. Configure
the fallback on the CLI or through the editor's LSP `initializationOptions`.
For example, in `vael.jsonc`:

```jsonc
{
  "lsp": {
    "enablePaths": ["src/vael"],
    "disablePaths": ["src/legacy"]
  }
}
```

Zed, Helix, TTT, OpenIDEA, Fresh, Emacs, and Neovim can all use this
per-path routing; set the VaelJS server command to `vjs` with these args
(using each editor's equivalent command/args fields):

```json
["lsp", "--fallback-ts"]
```

## Host-App LSP Packs (`.vael/lsp-hosts/<app>/vjs-host.json`)

Host apps built on VaelJS (`vaelget`, `vaelhearth`, `vaelflow`, …) can ship
static LSP metadata — activation file globs, ambient `.d.ts` types, virtual
module specifiers, globals, and JSON schemas — in a `vjs-host.json` pack.
`vjs lsp` discovers packs automatically, so every editor integration above
gets completions, hover docs, go-to-definition, and file activation for
those apps with zero per-editor configuration:

- **Workspace-local (highest precedence):**
  `<workspace_root>/.vael/lsp-hosts/<app>/vjs-host.json`
- **User-wide (first match per `<app>` wins):**
  `$VAEL_LSP_HOSTS_DIR/<app>/vjs-host.json`, then
  `$XDG_DATA_HOME/vael/lsp-hosts/<app>/vjs-host.json`, then
  `$HOME/.local/share/vael/lsp-hosts/<app>/vjs-host.json` (POSIX), then
  `%LOCALAPPDATA%\vael\lsp-hosts\<app>\vjs-host.json` (Windows).

A pack looks like:

```json
{
  "name": "vaelget",
  "version": "1.2.3",
  "files": ["vpkg.{vts,vjs,ts,js}", "scripts/{install,uninstall}.{vts,vjs}"],
  "types": ["vaelget.d.ts"],
  "virtualModules": {
    "vaelget/sdk": { "types": "sdk.d.ts", "doc": "VaelGet SDK" }
  },
  "globals": [
    { "name": "ctx", "type": "VaelGetContext", "doc": "Host context" }
  ]
}
```

`files` globs (supporting `{a,b}` braces, `*`, `**`, and `?`) decide which
documents activate the pack; matching `.ts`/`.js` files also route to the
built-in VaelJS server (unless listed in `disablePaths`). Every `types`
path must stay inside the pack's `<app>` directory — packs are purely
static metadata and never cause a command to run. Send the custom
`vael/reloadHostPacks` notification (or edit a watched `vjs-host.json` /
`.d.ts` under `lsp-hosts/`) to refresh loaded packs live.

## Remote install (no local clone required)

No local checkout needed: pipe the installer script straight from
GitHub and it will shallow-clone the repository at the requested ref
into a temporary directory (cleaned up when it exits), initialising
only the editor submodules you selected. Run `--help` or `--list`
(and `--uninstall`, which needs no sources) without any cloning.

```sh
# Bash — Linux/macOS/WSL/Git Bash
curl -fsSL https://raw.githubusercontent.com/vaelworks/vaeljs/dev/editors/install.sh | bash -s -- --editor all
```

```powershell
# PowerShell — Windows/macOS/Linux: install all editors
& ([scriptblock]::Create((irm https://raw.githubusercontent.com/vaelworks/vaeljs/dev/editors/install.ps1))) -Editor all
```

```sh
# VaelJS (vjs needs --allow-all; vjs-lite works without it)
curl -fsSL https://raw.githubusercontent.com/vaelworks/vaeljs/dev/editors/install.vts | vjs --allow-all - -- --editor all
curl -fsSL https://raw.githubusercontent.com/vaelworks/vaeljs/dev/editors/install.vts | vjs-lite - -- --editor all

# VaelShell
curl -fsSL https://raw.githubusercontent.com/vaelworks/vaeljs/dev/editors/install.vsh | vsh - -- --editor all
```

Plain `irm ... | iex` runs the installer interactively with its
defaults (no `-Editor all`, so it asks via its usage error unless you
pass arguments through the scriptblock form above):

```powershell
irm https://raw.githubusercontent.com/vaelworks/vaeljs/dev/editors/install.ps1 | iex
```

Select specific editors, pin a tag/ref, preview with `--dry-run`, or
remove installed integrations with `--uninstall`:

```sh
# Specific editors instead of `all` (same selection syntax everywhere)
curl -fsSL https://raw.githubusercontent.com/vaelworks/vaeljs/dev/editors/install.sh | bash -s -- --editor neovim,helix
curl -fsSL https://raw.githubusercontent.com/vaelworks/vaeljs/dev/editors/install.vts | vjs --allow-all - -- --editor neovim,helix
curl -fsSL https://raw.githubusercontent.com/vaelworks/vaeljs/dev/editors/install.vsh | vsh - -- --editor neovim,helix

# Pin a specific tag/ref (the default ref is `dev`)
curl -fsSL https://raw.githubusercontent.com/vaelworks/vaeljs/dev/editors/install.sh | bash -s -- --ref v0.0.0 --editor all
curl -fsSL https://raw.githubusercontent.com/vaelworks/vaeljs/dev/editors/install.sh | VAELJS_REF=v0.0.0 bash -s -- --editor all
export VAELJS_REF=v0.0.0   # order matters: export before the pipe, or set it on the right-hand side
curl -fsSL https://raw.githubusercontent.com/vaelworks/vaeljs/dev/editors/install.vts | vjs --allow-all - -- --ref v0.0.0 --editor all

# Preview every action, then uninstall later
curl -fsSL https://raw.githubusercontent.com/vaelworks/vaeljs/dev/editors/install.sh | bash -s -- --dry-run --editor all
curl -fsSL https://raw.githubusercontent.com/vaelworks/vaeljs/dev/editors/install.sh | bash -s -- --uninstall --editor all
```

```powershell
# PowerShell equivalents
& ([scriptblock]::Create((irm https://raw.githubusercontent.com/vaelworks/vaeljs/dev/editors/install.ps1))) -Editor neovim,helix
& ([scriptblock]::Create((irm https://raw.githubusercontent.com/vaelworks/vaeljs/dev/editors/install.ps1))) -Ref v0.0.0 -Editor all
$env:VAELJS_REF = 'v0.0.0'
& ([scriptblock]::Create((irm https://raw.githubusercontent.com/vaelworks/vaeljs/dev/editors/install.ps1))) -Editor all
& ([scriptblock]::Create((irm https://raw.githubusercontent.com/vaelworks/vaeljs/dev/editors/install.ps1))) -DryRun -Editor all
& ([scriptblock]::Create((irm https://raw.githubusercontent.com/vaelworks/vaeljs/dev/editors/install.ps1))) -Uninstall -Editor all
```

Prefer to inspect before executing? Download the script first, read
it, then run the local copy — the safety guarantees are identical:

```sh
curl -fsSL https://raw.githubusercontent.com/vaelworks/vaeljs/dev/editors/install.sh -o /tmp/vaeljs-install.sh
less /tmp/vaeljs-install.sh        # inspect before executing
bash /tmp/vaeljs-install.sh --editor all
```

```powershell
$installerPath = Join-Path $env:TEMP 'vaeljs-install.ps1'
Invoke-WebRequest https://raw.githubusercontent.com/vaelworks/vaeljs/dev/editors/install.ps1 -OutFile $installerPath
Get-Content $installerPath         # inspect before executing
& $installerPath -Editor all
```

The clone source can be overridden with `--repo <url>`
(`VAELJS_REPO`), and offline/local runs can point the scripts at an
existing checkout with `--source-dir <dir>` (`VAELJS_SOURCE_DIR`)
instead of cloning. Local checkouts are detected automatically when
the script sits next to (or is piped from within) a tree containing
`editors/nano/vaeljs.nanorc`, in which case no network is used at all.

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
(via the [`vaelworks/ttt-vaeljs`](https://github.com/vaelworks/ttt-vaeljs) plugin's commands;
see [`editors/ttt/README.md`](ttt/README.md)); Nano, Vim, Visual
Studio, and bat/delta provide syntax highlighting only and do not
configure `vjs lsp`. VS Code, Zed, Neovim, Fresh, and Helix wire it up in
their submodule plugins (Visual Studio's submodule plugin is
highlighting-only and does not configure `vjs lsp`); JetBrains, OpenIDEA, and Emacs wire
it up via their in-repo configurations above.

## Git submodules

The VS Code, Visual Studio, Zed, Neovim, Fresh, Helix, and TTT integrations live in
[`vaelworks`](https://github.com/vaelworks) repositories vendored here
as git submodules (7 submodules: fresh, helix, neovim, ttt, visual-studio, vscode, zed). Both the VS Code (`editors/vscode`) and Visual
Studio (`editors/visual-studio`) extensions publish to their
marketplaces via GitHub Actions OIDC Trusted Publishing only — no
token secrets are stored in either publishing repository. After
cloning, initialise them with:

```sh
git submodule update --init --recursive
```

Re-run the same command after pulling changes that move a submodule
pin, or use `git pull --recurse-submodules`.

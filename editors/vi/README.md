# VaelJS (`vjs`) for POSIX `vi` / `nvi` / BusyBox `vi`

Portable `ex`/`vi` settings for VaelJS (`.vts`, `.vjs`) in classic POSIX
`vi`, `nvi`, and BusyBox `vi`.

## Contents

- `vaeljs.exrc` — a portable POSIX `ex`/`vi` config: `set tabstop=2
  shiftwidth=2 autoindent showmatch`, plus `"`-comment documentation of
  `:!vjs run %` and `:!vjs test %` (in `ex`/`vi` config files comments
  start with `"`, not `#` — `#` is an ex command).

> **No syntax highlighting or LSP:** classic POSIX `vi` has no syntax
> highlighting or LSP mechanism, so there is nothing to install into it
> beyond these options. For syntax highlighting use
> [`editors/vim`](../vim) (Vim 8+/9+); for highlighting plus
> `vjs lsp` integration use [`editors/neovim`](../neovim)
> (Neovim with `vjs lsp`).

## Install

Source the file for a single session (from `vi` command mode, with the
path to this repository checkout):

```vim
:so /path/to/editors/vi/vaeljs.exrc
```

Make it permanent by copying or appending it to `~/.exrc`:

```sh
cp editors/vi/vaeljs.exrc ~/.exrc
# or, to keep your existing ~/.exrc settings, append instead:
cat editors/vi/vaeljs.exrc >> ~/.exrc
```

Alternatively, point `EXINIT` at the file when starting `vi`:

```sh
EXINIT="so /path/to/editors/vi/vaeljs.exrc" vi script.vts
```

You can also let the installer from the repository root do this for you
(it installs the contents of `vaeljs.exrc` as a managed block inside
`~/.exrc`, so re-running it is idempotent and `--uninstall` removes only
that block):

```sh
./editors/install.sh --editor vi
# or on Windows PowerShell:
pwsh ./editors/install.ps1 -Editor vi
```

## Usage

Open a VaelJS script and, from `vi` command mode, run:

```vim
:!vjs run %
:!vjs test %
```

For LSP diagnostics/completion (`vjs lsp`) use
[`editors/vim`](../vim) or [`editors/neovim`](../neovim) instead —
classic `vi` has no LSP mechanism.

`vjs` must be on your `PATH` (see the top-level README /
<https://vaeljs.com/getting-started/installation/>).

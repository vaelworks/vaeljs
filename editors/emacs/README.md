# VaelJS (`vjs`) for Emacs

Major modes and LSP support for VaelJS (`.vts`, `.vjs`) in Emacs 29+.

## Contents

- `vaeljs-mode.el` — clean Emacs Lisp major modes:
  - `vaeljs-ts-mode` for `.vts` files, deriving from the built-in `typescript-ts-mode` (tree-sitter) when available, with fallback to `js-mode`;
  - `vaeljs-mode` for `.vjs` files, deriving from `js-mode` (alias `vaeljs-js-mode`);
  - `auto-mode-alist` entries for `\.vts\'`, `\.vjs\'`, and `vael\.jsonc\'` (manifests open in `json-ts-mode`/`json-mode`);
  - `interpreter-mode-alist` entries for `vjs` and `vjs-lite`, so `#!/usr/bin/env vjs` scripts get `vaeljs-ts-mode`;
  - font-lock additions on top of the base TS/JS highlighting for `vael:*` / `node:*` module specifiers and the `Vael` global;
  - registration of the `vjs lsp` server (`vaeljs-lsp-command`, default `("vjs" "lsp")`) with both Eglot and, when installed, lsp-mode.

## Prerequisites

- Emacs 29+ (Eglot and `typescript-ts-mode` are built in; on older builds the modes still load via the `js-mode` fallback but LSP registration for Eglot is unavailable).
- `vjs` on your `PATH` for LSP (see the top-level README / <https://vaeljs.com/getting-started/installation/>). Confirm with `vjs lsp --help`.
- Optional for the tree-sitter path: Emacs built with tree-sitter support and the TypeScript/JavaScript grammars installed (`M-x treesit-install-language-grammar RET typescript` etc.). Without them, `vaeljs-ts-mode` falls back to `js-mode`.

## Setup

### use-package (built in, Emacs 29+)

```elisp
(use-package vaeljs-mode
  :load-path "/path/to/vaeljs/editors/emacs"  ; checkout path of this repo
  :mode (("\\.vts\\'" . vaeljs-ts-mode)
         ("\\.vjs\\'" . vaeljs-mode)
         ("vael\\.jsonc\\'" . vaeljs--json-mode))
  :interpreter (("vjs" . vaeljs-ts-mode)
                ("vjs-lite" . vaeljs-ts-mode)))
```

Eglot registration (`vjs lsp`) and `interpreter-mode-alist` are applied by the file itself when Eglot loads; if you use `use-package eglot` as well, load eglot first or rely on the mode hooks (`eglot-ensure` is added to both mode hooks by `vaeljs-mode.el`).

### straight.el

```elisp
(straight-use-package
 '(vaeljs-mode :local-repo "/path/to/vaeljs/editors/emacs"))
;; or, from a fork / published copy of just this directory:
;; (use-package vaeljs-mode :straight (:type git :host github :repo "YOUR-REPO"))
```

Then apply the same `:mode` / `:interpreter` entries as above (either via `use-package` or by loading the file — its autoloaded `auto-mode-alist`/`interpreter-mode-alist` additions apply on load).

### Manual load-path

```elisp
(add-to-list 'load-path "/path/to/vaeljs/editors/emacs")
(require 'vaeljs-mode)
```

That alone is enough: `vaeljs-mode.el` installs the `auto-mode-alist`, `interpreter-mode-alist`, font-lock, and (once Eglot loads) the LSP registration itself.

### lsp-mode instead of Eglot

If you use lsp-mode rather than Eglot, install it as usual and add:

```elisp
(require 'vaeljs-mode)
;; lsp-mode registration happens in `with-eval-after-load' inside
;; vaeljs-mode.el; make sure you do not also enable Eglot for these modes.
```

Pick Eglot **or** lsp-mode, not both — running two clients for the same buffers causes duplicate diagnostics. To change the server command, customize `vaeljs-lsp-command` (default `("vjs" "lsp")`).

Open any `.vts`, `.vjs`, or `vael.jsonc` file to verify highlighting and LSP (`M-x eglot` / the usual lsp-mode feedback).

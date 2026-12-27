# VaelJS (`vjs`) for Vim

Filetype detection and syntax highlighting for VaelJS (`.vts`, `.vjs`) in
Vim, reusing Vim's built-in TypeScript/JavaScript syntax.

> **Classic POSIX `vi` is not supported:** `vi` has no plugin or syntax
> highlighting mechanism, so there is nothing to install into it. This
> support targets **Vim 8+ / 9+**. Neovim users should use
> [`editors/neovim`](../neovim) (`vaelworks/vaeljs.nvim`) instead — it
> provides the same highlighting plus `vjs lsp` integration.

## Contents

- `ftdetect/vaeljs.vim` — maps `*.vts` and `*.vjs` to the `vaeljs`
  filetype, `vael.jsonc` / `vaeljs.jsonc` to `jsonc`,
  `vael.json` / `vaeljs.json` to `json`, and detects
  `#!/usr/bin/env vjs` / `vjs-lite` shebangs (first line
  `^#!.*\<vjs\(-lite\)\?\>`).
- `syntax/vaeljs.vim` — loads Vim's built-in TypeScript syntax
  (`runtime! syntax/typescript.vim`, falling back to
  `runtime! syntax/javascript.vim`) and adds `vael:*` / `node:*` module
  specifier and `Vael` global highlights on top. The `vaeljs` filetype
  therefore loads the TypeScript syntax rather than redefining it.

## Install in `~/.vim/`

Copy (or symlink) the two files into your Vim runtime directory:

```sh
mkdir -p ~/.vim/ftdetect ~/.vim/syntax
cp editors/vim/ftdetect/vaeljs.vim ~/.vim/ftdetect/vaeljs.vim
cp editors/vim/syntax/vaeljs.vim   ~/.vim/syntax/vaeljs.vim
```

Then enable filetype detection and syntax highlighting in `~/.vimrc`
(if they are not already enabled):

```vim
filetype plugin indent on
syntax enable
```

Open any `.vts` / `.vjs` file — or a file whose first line is
`#!/usr/bin/env vjs` — to verify:

```sh
vim script.vts
```

## Install with vim-plug / pathogen / packpath

Any plugin manager that puts a plugin directory on `'runtimepath'`
works: the `ftdetect/` and `syntax/` sub-directories are picked up
automatically.

vim-plug (add to `~/.vimrc`, then run `:PlugInstall`):

```vim
call plug#begin()
Plug '/path/to/vaeljs/editors/vim'   " or your fork / published copy
call plug#end()
```

pathogen (`~/.vim/bundle/vaeljs-vim`):

```sh
mkdir -p ~/.vim/bundle/vaeljs-vim
cp -R editors/vim/ftdetect editors/vim/syntax ~/.vim/bundle/vaeljs-vim/
```

packpath (native packages, Vim 8+):

```sh
mkdir -p ~/.local/share/vim/pack/vaeljs/start/vaeljs-vim
cp -R editors/vim/ftdetect editors/vim/syntax ~/.local/share/vim/pack/vaeljs/start/vaeljs-vim/
```

> During development you can skip copying altogether:
> `vim --cmd 'set rtp+=/path/to/vaeljs/editors/vim' script.vts`.

## Neovim

Use [`editors/neovim`](../neovim) (`vaelworks/vaeljs.nvim`) — out of
scope here, and deliberately not duplicated in this directory.

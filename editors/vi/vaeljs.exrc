" VaelJS (`vjs`) settings for POSIX `vi` / `nvi` / BusyBox `vi`.
"
" POSIX `vi` has no syntax highlighting or LSP mechanism, so this file
" only sets portable editing options. For syntax highlighting, use
" editors/vim/ (Vim 8+/9+); for highlighting plus `vjs lsp`, use
" editors/neovim/ (Neovim with `vjs lsp`).
"
" Handy commands while editing a VaelJS script (run from vi command mode):
"   :!vjs run %      " run the current file with VaelJS
"   :!vjs test %     " run the current file's tests with VaelJS
"
" For LSP (`vjs lsp`), use editors/vim/ or editors/neovim/ instead:
" classic `vi` has no LSP mechanism.
"
" NOTE: comments in `ex`/`vi` config files start with `"`, not `#`
" (in ex, `#` is an active command, not a comment character).
set tabstop=2 shiftwidth=2 autoindent showmatch

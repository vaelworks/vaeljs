" VaelJS filetype detection for Vim.
" Maps *.vts / *.vjs to the `vaeljs` filetype (see syntax/vaeljs.vim),
" vael.jsonc / vaeljs.jsonc to `jsonc`, vael.json / vaeljs.json to
" `json`, and files with a
" `#!/usr/bin/env vjs` / `vjs-lite` shebang to `vaeljs`.
"
" `setlocal filetype=...` is used instead of `:setfiletype` so these
" mappings win over Vim/Neovim's built-in guesses for *.vts / *.vjs
" (javascript/typescript): `:setfiletype` refuses to overwrite a
" filetype already set earlier in the same detection sequence.

augroup VaeljsFtdetect
  autocmd!
  autocmd BufNewFile,BufRead *.vts setlocal filetype=vaeljs
  autocmd BufNewFile,BufRead *.vjs setlocal filetype=vaeljs
  autocmd BufNewFile,BufRead vael.jsonc,vaeljs.jsonc setlocal filetype=jsonc
  autocmd BufNewFile,BufRead vael.json,vaeljs.json setlocal filetype=json
  autocmd BufNewFile,BufRead * call s:DetectVaeljsShebang()
augroup END

function! s:DetectVaeljsShebang() abort
  " A `vjs` / `vjs-lite` shebang is definitive, whatever (if anything)
  " the built-in detection guessed for an extensionless file.
  if expand('%:t') ==# ''
    return
  endif
  let l:first_line = getline(1)
  " Vim regex: \< \> are the word boundaries (\b is backspace here).
  if l:first_line =~# '^#!.*\<vjs\(-lite\)\?\>'
    setlocal filetype=vaeljs
  endif
endfunction

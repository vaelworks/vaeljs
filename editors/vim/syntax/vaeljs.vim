" VaelJS syntax highlighting for Vim.
"
" Reuses Vim's built-in TypeScript syntax (falling back to JavaScript)
" and adds VaelJS-specific highlights on top:
"   - `vael:*` / `node:*` module specifiers (e.g. "vael:fs", "node:path")
"   - the `Vael` global
"
" This file is loaded for the `vaeljs` filetype (see ftdetect/vaeljs.vim).

" Note: no `b:current_syntax` early-exit guard here. A compound
" filetype such as `typescript.vaeljs` loads syntax/typescript.vim
" first; we still need to add the VaelJS groups below and then mark
" the buffer as `vaeljs`.

" Reuse Vim's built-in TypeScript syntax; fall back to JavaScript.
runtime! syntax/typescript.vim
if !exists('b:current_syntax')
  runtime! syntax/javascript.vim
endif

" VaelJS module specifiers: vael:<path>/... and node:<path>/...
" Defined after the base syntax so they take precedence at the same
" position (e.g. for the specifier inside a quoted import path).
syntax match vaeljsModuleSpecifier '\v<(vael|node):[a-zA-Z0-9_/-]+'
" Same specifier inside a quoted string / template literal, where the
" base syntax's string region would otherwise win. Group names cover
" both the TypeScript (typescriptString/Template) and the fallback
" JavaScript (javaScriptStringD/S/T) syntax files.
syntax match vaeljsModuleSpecifier '\v<(vael|node):[a-zA-Z0-9_/-]+'
  \ containedin=typescriptString,typescriptTemplate,javaScriptStringD,javaScriptStringS,javaScriptStringT
  \ contained
syntax match vaeljsModulePrefix '\v<(vael|node):' containedin=vaeljsModuleSpecifier

" The Vael global (e.g. Vael.env, Vael.version). The TypeScript
" syntax wraps expressions in regions whose contains= list is the
" @typescriptExpression cluster, so a top-level match alone would
" never fire inside an expression; add the group to that cluster
" (retroactive, per :help syn-cluster) as well. Harmless when the
" JavaScript fallback was loaded instead (unused cluster).
syntax match vaeljsGlobal '\<Vael\>'
syntax cluster typescriptExpression add=vaeljsGlobal

highlight def link vaeljsModuleSpecifier String
highlight def link vaeljsModulePrefix Keyword
highlight def link vaeljsGlobal Special

let b:current_syntax = 'vaeljs'

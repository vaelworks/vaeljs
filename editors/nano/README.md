# VaelJS (`vjs`) for GNU Nano

Syntax highlighting for VaelJS (`.vts`, `.vjs`) in GNU Nano.

## Contents

- `vaeljs.nanorc` — `syntax "vaeljs" "\.v[tj]s$"` rules with a `^#!.*\bvjs(-lite)?\b` header (shebang) match and `//` comments, covering TypeScript/JavaScript keywords, primitive/built-in types, the `Vael` global, `vael:*` and `node:*` module specifiers, numbers, operators, strings and template literals, and `//` + `/* */` comments.

## Install

Copy the syntax file and include it from your `~/.nanorc`:

```sh
mkdir -p ~/.nano
cp editors/nano/vaeljs.nanorc ~/.nano/vaeljs.nanorc
printf '%s\n' 'include "~/.nano/vaeljs.nanorc"' >> ~/.nanorc
```

(Or add the line `include "~/.nano/vaeljs.nanorc"` to `~/.nanorc` by hand, or symlink `editors/nano/vaeljs.nanorc` to `~/.nano/vaeljs.nanorc` during development.)

Then open any `.vts`/`.vjs` file — or a file whose first line is `#!/usr/bin/env vjs` (or `vjs-lite`) — with `nano`:

```sh
nano script.vts
```

## `vael.jsonc` / `vael.json`

For VaelJS manifests (`vael.jsonc`, `vael.json`) you do not need a custom
syntax file: use GNU Nano's built-in JSON highlighting (`json.nanorc`),
shipped with most Nano installations. Point Nano at it from `~/.nanorc`,
for example:

```sh
printf '%s\n' 'include "~/.nano/json.nanorc"' >> ~/.nanorc
# or, on distributions that install it system-wide:
# include "/usr/share/nano/json.nanorc"
```

If your Nano build has no `json.nanorc`, `vael.json` / `vael.jsonc` will
still open as plain text (with `//` comments in `vael.jsonc` needing no
special handling).

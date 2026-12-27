# VaelJS (`vjs`, `vjs-lite`) for bat / delta

Syntax highlighting for VaelJS (`.vts`, `.vjs`) in [bat](https://github.com/sharkdp/bat) and in git-delta diffs ([delta](https://github.com/dlardinois/git-delta)), via a Sublime syntax definition.

## Contents

- `VaelJS.sublime-syntax` — a Sublime syntax definition (`name: VaelJS`, `scope: source.vts`, `file_extensions: [vts, vjs]`, `first_line_match: '^#!.*\bvjs(?:-lite)?\b'`) covering TypeScript/JavaScript constructs — shebang, `//` and `/* */` comments, strings and template literals with `${...}` interpolation and escapes, keywords, primitive/built-in types, constants, numbers, function declarations/calls, and operators — plus the VaelJS-specific `vael:*` / `node:*` module specifiers and the `Vael` global.

This is highlighting only (no LSP): `bat` and `delta` are pagers/diff viewers, so there is no language server to wire up.

## bat setup

Find your config directory with `bat --config-dir`, copy the syntax into its `syntaxes/` sub-directory, and rebuild bat's binary syntax cache:

```sh
mkdir -p "$(bat --config-dir)/syntaxes"
cp editors/bat/VaelJS.sublime-syntax "$(bat --config-dir)/syntaxes/VaelJS.sublime-syntax"
bat cache --build
```

Verify the built-in cache picked the language up:

```sh
bat --list-languages | grep -i vaeljs
# VaelJS:vts,vjs
```

Then `bat script.vts` (or `bat script.vjs`, or a `#!/usr/bin/env vjs` script) highlights as VaelJS.

Notes:

- In a temporary config dir for testing, set `BAT_CONFIG_DIR=/path/to/dir` before both `bat cache --build` and `bat --list-languages`.
- Re-run `bat cache --build` after editing the syntax file or upgrading `bat`.
- On Windows, `bat --config-dir` prints the equivalent `%APPDATA%\bat` (or similar); copy the file into `syntaxes\` under that directory and run `bat cache --build` in the same way.

## git-delta integration

delta highlights diffs with the same Sublime-syntax engine family as bat (via syntect). To get VaelJS highlighting in `git diff` output:

1. Build bat's cache as above (step 1), so the VaelJS syntax is available to syntect-based tools on this machine.
2. Point delta at bat's assets / enable syntax highlighting in delta's config (`~/.config/git-delta` or the `[delta]` section of `~/.gitconfig`), for example:

   ```gitconfig
   [delta]
       syntax-theme = "Monokai Extended"
   ```

   and, in the `[core]` / pager setup, keep delta as the pager with syntax highlighting on (delta's default when built with the `syntax` feature):

   ```gitconfig
   [core]
       pager = delta
   ```

3. If your delta build looks for syntaxes in its own assets directory rather than bat's cache, copy `VaelJS.sublime-syntax` there as well (delta docs: `--syntax-mapping` / assets) and add a mapping for the extensions, e.g.:

   ```gitconfig
   [delta]
       syntax-mapping = vts=VaelJS:.vts:.vjs, vjs=VaelJS:.vts:.vjs
   ```

   (Adjust the mapping syntax to your delta version — older builds use `BAT_CONFIG_DIR` assets directly, newer builds embed their own syntax set and only need the mapping name to match `VaelJS`.)

4. Verify with a diff touching a `.vts` file:

   ```sh
   git diff --color | delta
   ```

   VaelJS lines should render with the same `vael:*`/`node:*`, keyword, and type highlighting as in `bat`.

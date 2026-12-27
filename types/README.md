# `@vaeljs/types`

TypeScript type definitions for [VaelJS](https://github.com/vaelworks/vaeljs)
(`vjs`): the ambient `Vael` / `console` globals and the `vael:*` built-in
modules generated from `pkgs/dts`.

This package is types-only — it ships no JavaScript runtime code.

## Install

```bash
npm install -D @vaeljs/types
# or
pnpm add -D @vaeljs/types
```

## Usage

Add the package to the `types` array in your `tsconfig.json`:

```jsonc
{
  "compilerOptions": {
    "types": ["@vaeljs/types"]
  }
}
```

Or pull the declarations into an individual file with a triple-slash
reference:

```ts
/// <reference types="@vaeljs/types" />
```

The package entry point (`index.d.ts`) references the generated files
`globals.d.ts` and one `vael/<module>.d.ts` per generated module, so
`import ... from "vael:results"` (and the other generated `vael:*`
modules) type-check against these declarations.

Generated declarations currently cover:

- globals: `Vael`, `console`
- `vael:assert`, `vael:console`, `vael:error`, `vael:path`, `vael:results`

## Regenerating

The `.d.ts` files under `globals.d.ts` and `vael/` are generated from
`pkgs/dts` (`vaeljs.dts` in the repo root, `core_files`). Regenerate them
with the `types` subcommand of a built `vjs` binary:

```bash
vjs types --out types/
```

To build the generator binary from this repo with the pinned Blood
toolchain instead of using an installed `vjs`:

```bash
export BLOOD=/home/dev/.blood/toolchains/v0.0.19/blood
"$BLOOD" build pkgs/vjs_lite -o /tmp/vjs-lite
/tmp/vjs-lite types --out types/
```

Regeneration rewrites the generated `.d.ts` files in place; it does not
delete `package.json`, `README.md`, `LICENSE.md`, or the hand-written
`index.d.ts` aggregator (which triple-slash-references the generated
files). If a new generated module is added, add a matching
`/// <reference path="./vael/<module>.d.ts" />` line to `index.d.ts`.

One post-generation fix is currently applied by hand in `globals.d.ts`:
the generator emits `readonly engine: ...` members inside
`declare namespace Vael`, which TypeScript rejects (TS1128 — `readonly`
property syntax is interface syntax, not valid in a namespace body).
Those two members are written as `export const` instead, which keeps
the same `Vael.engine` / `Vael.version` access shape. Reapply this fix
after regenerating until it is fixed upstream in `pkgs/dts`
(`globals_dts` in `pkgs/dts/src/dts.blood`).

## Publishing

Publishing is automated by `.github/workflows/publish-types.yml` in the
repo root (tag `v*` trigger, or a manual `workflow_dispatch` run). See
that workflow for details.

## License

MIT — see `LICENSE.md`.

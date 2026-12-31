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

The declarations use `Symbol.dispose` / `Symbol.asyncDispose` and the
standard DOM types (`URL`, `AbortSignal`, `Headers`, ...), so consumers
should target a recent lib:

```jsonc
{
  "compilerOptions": {
    "target": "ESNext",
    "lib": ["ESNext", "DOM"],
    "types": ["@vaeljs/types"]
  }
}
```

Generated declarations currently cover the ambient globals `Vael` and
`console` plus all 112 canonical `vael:*` built-in modules: the 108
modules in `vaeljs.builtins.all_builtin_modules()` (including
`vael:fs`, `vael:http`, `vael:os` and its `dirs`/`env`/`keyring`/
`proc`/`release`/`service`/`signals`/`sysinfo`/`user` subpaths,
`vael:exec` and its interpreter subpaths, `vael:crypto`, `vael:db`,
`vael:s3`, `vael:ssh`, `vael:archive`, `vael:dotenv`, `vael:config`
and its subpaths, `vael:log`, `vael:metrics`, `vael:trace`,
`vael:otel`, `vael:test`, `vael:assert`, `vael:results`, `vael:error`,
`vael:path`, `vael:console`, `vael:strings`, `vael:slices`,
`vael:uuid`, `vael:concurrency`, `vael:resilience`, `vael:template`,
`vael:keepass`, `vael:cron`, `vael:html`, `vael:sqlite`,
`vael:toml`, `vael:yaml`, `vael:csv`, `vael:ffi`, `vael:messaging`,
`vael:compress`, `vael:vaults`, and the `unix/*`, `linux/*`,
`darwin/*`, `freebsd/*`, and `win32/*` platform modules), plus the
opt-in modules `vael:age`, `vael:redis`, `vael:nats`, and `vael:amqp`.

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
export BLOOD=/home/dev/.blood/toolchains/v0.0.28/blood
"$BLOOD" build pkgs/vjs_lite -o /tmp/vjs-lite
/tmp/vjs-lite types --out types/
```

Regeneration rewrites the generated `.d.ts` files in place; it does not
delete `package.json`, `README.md`, `LICENSE.md`, or the hand-written
`index.d.ts` aggregator (which triple-slash-references the generated
files). If a new generated module is added, add a matching
`/// <reference path="./vael/<module>.d.ts" />` line to `index.d.ts`
(sorted, after the `globals.d.ts` reference).

No post-generation fixes are needed: the generator emits
TypeScript-valid declarations directly (in particular
`globals_dts` in `pkgs/dts/src/dts.blood` writes
`export const engine: ...; export const version: string;` inside
`declare namespace Vael`, and `declare var console: Console;` so the
declarations merge cleanly with the DOM lib).

## Publishing

Publishing is automated by `.github/workflows/publish-types.yml` in the
repo root (tag `v*` trigger, or a manual `workflow_dispatch` run). See
that workflow for details.

## License

MIT — see `LICENSE.md`.

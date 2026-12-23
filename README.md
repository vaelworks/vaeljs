# vaeljs

Embeddable JavaScript and TypeScript runtimes focused on automation and getting stuff done, with `vjs` on V8 and `vjs-lite` on QuickJS-NG.

[![Neotales](https://github.com/neotales/brand/raw/main/assets/logo.png)](https://github.com/vaelworks/vaeljs)

[![crates.io](https://img.shields.io/crates/v/vaeljs.svg)](https://crates.io/crates/vaeljs) [![docs.rs](https://img.shields.io/docsrs/vaeljs.svg)](https://docs.rs/vaeljs) [![CI](https://github.com/vaelworks/vaeljs/actions/workflows/ci.yml/badge.svg)](https://github.com/vaelworks/vaeljs/actions/workflows/ci.yml)

> [!WARNING]
> `vjs` is in early alpha, with no backwards compatibility before `1.0.0`. Breaking changes will happen.
>
> We may move implementation languages in the future. Rust's lack of a garbage collector and its ecosystem were the original selling points, but Rust's slow compile times and heavy disk-space footprint are not great.

## Install

> [!NOTE]
> `.deb`, `.rpm`, and other OS packages will come later once the surrounding `vael*` tooling is in place. For now, use the prebuilt archives, `cargo install`, or the install script.

```sh
curl -fsSL https://vaeljs.com/install.sh | bash
vjs --version
```

```powershell
irm https://vaeljs.com/install.ps1 | iex
vjs --version
```

Rust embedders add a core crate instead.

```sh
cargo add vaeljs-core
cargo add vaeljs-lite-core
```

On Alpine Linux, install the runtime libraries first. Run `apk add --no-cache libgcc` for `vjs-lite`, or `apk add --no-cache libgcc libstdc++` for `vjs`. See [Installation](https://vaeljs.com/getting-started/installation/) for install flags and checksums.

## What you can do

**Run one line with no file and no clone. 🚀**

```sh
vjs -e "console.log('hello from VaelJS')"
```

You get `hello from VaelJS`. The same command works with `vjs-lite` if you installed it.

**Read one environment variable with a scoped grant.**

```sh
vjs MY_VAR=test --allow-env=read@key:MY_VAR -e "import { get } from 'vael:os/env'; console.log(get('MY_VAR'));"
```

You get `test`.

> [!TIP]
> Guest code starts deny-by-default, with no permissions except console output and reading the entry file. Grant only what the script needs, and use `--allow-all` only for trusted local code.

**Automate a small file task.**

```sh
mkdir -p in out
printf 'Ada\n' > in/name.txt
cat > greet.ts <<'EOF'
import { readTextFileSync, writeTextFileSync } from "vael:fs";

const name = readTextFileSync("./in/name.txt").trim();
writeTextFileSync("./out/greeting.txt", `Hello, ${name}!\n`);
console.log("wrote out/greeting.txt");
EOF
vjs --allow-fs=read@tree:./in --allow-fs=write@tree:./out greet.ts
cat out/greeting.txt
```

You get `Hello, Ada!`.

**Test TypeScript files in place.**

```sh
cat > math.test.ts <<'EOF'
import test from "vael:test";
import assert from "vael:assert";

test("adds numbers", () => assert.equals(1 + 1, 2));
EOF
vjs test math.test.ts
```

Each test file runs in a fresh runtime. Use `vjs test --help` for `--filter` and `-j, --jobs <N>`.

## Choose `vjs` or `vjs-lite`

| | `vjs` | `vjs-lite` |
| --- | --- | --- |
| Engine | V8 through `vaeljs-core` | QuickJS-NG through `vaeljs-lite-core` |
| Built-in modules | 152 (98 `vael:*` and 54 `node:*`) | 147 (93 `vael:*` and 54 `node:*`) |
| Best fit | Full module set, `vael:http`, `vael:db`, `vael:cron` by default | Small binary, no V8 and no Tokio by default |

Both runtimes run erasable TypeScript with no build step. Neither runtime type-checks your code. See [vjs vs vjs-lite](https://vaeljs.com/getting-started/vjs-vs-vjs-lite/) for the full matrix.

Built-ins use canonical specifiers only, such as `vael:fs`, `vael:db`, `vael:template`, `vael:ssh`, and `node:fs`. Note that `vael:env` moved to `vael:os/env` with no alias. See the [modules overview](https://vaeljs.com/modules/overview/) for every module.

## Crates

| Crate | Role |
| --- | --- |
| [`vaeljs`](vaeljs/README.md) | `vjs` command line runtime on V8 |
| [`vaeljs-core`](vaeljs-core/README.md) | Embeddable V8 runtime for Rust |
| [`vaeljs-lite`](vaeljs-lite/README.md) | `vjs-lite` command line runtime on QuickJS-NG |
| [`vaeljs-lite-core`](vaeljs-lite-core/README.md) | Embeddable QuickJS-NG runtime for Rust |

## Documentation

The documentation site is [vaeljs.com](https://vaeljs.com). Start with [Installation](https://vaeljs.com/getting-started/installation/), [Quickstart](https://vaeljs.com/getting-started/quickstart/), and [Commands and flags](https://vaeljs.com/cli/commands/). Rust embedders should read [`EMBEDDING.md`](EMBEDDING.md).

## Licence

[MIT](LICENSE.md). Third-party notices ship in [`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md).

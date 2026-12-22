# vaeljs-lite

Command-line JavaScript and TypeScript runtime (`vjs-lite`) on QuickJS-NG for automation and local scripts.

[![Neotales](https://github.com/neotales/brand/raw/main/assets/logo.png)](https://github.com/vaelworks/vaeljs)

[![crates.io](https://img.shields.io/crates/v/vaeljs-lite.svg)](https://crates.io/crates/vaeljs-lite) [![docs.rs](https://img.shields.io/docsrs/vaeljs-lite.svg)](https://docs.rs/vaeljs-lite) [![CI](https://github.com/vaelworks/vaeljs/actions/workflows/ci.yml/badge.svg)](https://github.com/vaelworks/vaeljs/actions/workflows/ci.yml)

## Install

```sh
curl -fsSL https://vaeljs.com/install.sh | bash -s -- --lite
vjs-lite --version
```

```sh
cargo install vaeljs-lite --locked
```

The default install script installs `vjs` only. Pass `--lite` to install `vjs-lite` instead. On Alpine Linux, run `apk add --no-cache libgcc` before you start the musl archive.

## What you can do

**Run one line with no file. 🚀**

```sh
vjs-lite -e "console.log('hello from VaelJS')"
```

You get `hello from VaelJS`.

**Render a template and write a file with scoped grants.**

```sh
cat > page.ts <<'EOF'
import { mkdirSync, readTextFileSync, writeTextFileSync } from "vael:fs";
import { createTemplateSet } from "vael:template";

const set = createTemplateSet({ htmlEscape: true })
  .add("layout", "<html><body>{{ block \"content\" . }}{{ end }}</body></html>")
  .add("page", "{{ template \"layout\" . }}{{ define \"content\" }}<p>{{ .msg }}</p>{{ end }}");
mkdirSync("./out", { recursive: true });
writeTextFileSync("./out/index.html", set.render("page", { msg: "<safe>" }));
console.log(readTextFileSync("./out/index.html"));
EOF
vjs-lite --allow-fs=read@tree:./out --allow-fs=write@tree:./out page.ts
```

Guest code starts with no permissions except console output and reading the entry file. Grant only what the script needs, or use `--allow-all` for trusted local code. Any `--deny-<domain>` flag wins.

**Run tests and emit types.**

```sh
vjs-lite test "tests/**/*.test.ts"
vjs-lite test --filter "parses config" --jobs 1 "tests/**/*.test.ts"
vjs-lite types --out-dir ./types
vjs-lite repl --no-config
```

## Scope

`vjs-lite` ships 147 built-in modules by default, which is 93 `vael:*` modules and 54 `node:*` modules. Default builds do not use Tokio, Hyper, or V8. `vael:db` and `vael:otel` are opt-in Cargo features. Modules that need V8, such as `vael:http` and `vael:cron`, are not in this runtime. Run `vjs-lite -e "console.log(Vael.getBuiltInModulesList().length)"` to check your build.

Full feature tables live in the [documentation](https://vaeljs.com/getting-started/vjs-vs-vjs-lite/) and on [docs.rs](https://docs.rs/vaeljs-lite).

## Licence

[MIT](LICENSE.md). See [`vaeljs-lite-core` third-party notices](https://github.com/vaelworks/vaeljs/blob/dev/vaeljs-lite-core/THIRD_PARTY_NOTICES.md).

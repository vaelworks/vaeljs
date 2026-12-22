# vaeljs

Command-line JavaScript and TypeScript runtime (`vjs`) on V8 for automation and local scripts.

[![Neotales](https://github.com/neotales/brand/raw/main/assets/logo.png)](https://github.com/vaelworks/vaeljs)

[![crates.io](https://img.shields.io/crates/v/vaeljs.svg)](https://crates.io/crates/vaeljs) [![docs.rs](https://img.shields.io/docsrs/vaeljs.svg)](https://docs.rs/vaeljs) [![CI](https://github.com/vaelworks/vaeljs/actions/workflows/ci.yml/badge.svg)](https://github.com/vaelworks/vaeljs/actions/workflows/ci.yml)

## Install

```sh
curl -fsSL https://vaeljs.com/install.sh | bash
vjs --version
```

```sh
cargo install vaeljs --locked
```

The install script is the default install path. Use `cargo install` if you build from source. On Alpine Linux, run `apk add --no-cache libgcc libstdc++` before you start the musl archive.

## What you can do

**Run one line with no file. 🚀**

```sh
vjs -e "console.log('hello from VaelJS')"
```

You get `hello from VaelJS`.

**Run a TypeScript file and read one scoped grant.**

```sh
cat > greet.ts <<'EOF'
import { readTextFileSync, writeTextFileSync } from "vael:fs";

const name = readTextFileSync("./in/name.txt").trim();
writeTextFileSync("./out/greeting.txt", `Hello, ${name}!\n`);
EOF
mkdir -p in out
printf 'Ada\n' > in/name.txt
vjs --allow-fs=read@tree:./in --allow-fs=write@tree:./out greet.ts
cat out/greeting.txt
```

Guest code starts with no permissions except console output and reading the entry file. Repeat the pattern for other domains, for example `--allow-env=read@glob:APP_*` or `--allow-net=connect@host:api.example.com:443`. Use `--allow-all` only for trusted local code. Any `--deny-<domain>` flag wins over a matching grant.

**Run tests and emit types.**

```sh
vjs test "tests/**/*.test.ts"
vjs test --filter "parses config" --jobs 1 "tests/**/*.test.ts"
vjs types --out-dir ./types
vjs lsp --stdio
```

**Query a database in three lines.**

```ts
import { openSqlite } from "vael:db";

await using db = await openSqlite(":memory:");
await db.execute("CREATE TABLE users (id INTEGER PRIMARY KEY, name TEXT NOT NULL)");
await db.insertInto("users").values({ name: "Ada" }).execute();
const users = await db.from("users").select("id", "name").all();
console.log(users);
```

Save the snippet as `users.ts` and run it with `vjs --allow-all users.ts`. SQLite runs by default. PostgreSQL, MySQL, MariaDB, and SQL Server need the matching Cargo feature at build time.

## Scope

`vjs` ships 152 built-in modules by default, which is 98 `vael:*` modules and 54 `node:*` modules. Opt-in messaging modules (`vael:redis`, `vael:nats`, `vael:amqp`) and the opt-in `vael:otel` exporter need their Cargo features. Run `vjs -e "console.log(Vael.getBuiltInModulesList().length)"` to check your build.

The experimental V8 native-addon build is off by default. See [`vaeljs-napi`](../vaeljs-napi/README.md) if you need trusted local `.node` loading with `--allow-native`. Full feature tables live in the [documentation](https://vaeljs.com/cli/commands/) and on [docs.rs](https://docs.rs/vaeljs).

## Licence

[MIT](LICENSE.md). See [`vaeljs-core` third-party notices](https://github.com/vaelworks/vaeljs/blob/dev/vaeljs-core/THIRD_PARTY_NOTICES.md).

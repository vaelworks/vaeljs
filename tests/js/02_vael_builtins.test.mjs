// System-language-agnostic vael:* built-in module conformance tests.
import { test } from "vael:test";
import { strictEqual, deepStrictEqual } from "node:assert/strict";
import { ok, err, isOk, isErr } from "vael:results";
import { join, dirname, basename, extname } from "vael:path";
import { VaelError } from "vael:error";
import { formatBytes } from "vael:fmt/bytes";
import { formatDuration } from "vael:fmt/duration";
import { stripAnsiCode } from "vael:fmt/strip-ansi-code";
import { red, bold } from "vael:ansi";
import { chunk, unique } from "vael:slices";
import { camelCase, snakeCase, kebabCase } from "vael:strings";
import { retry } from "vael:resilience";
import { mapConcurrent } from "vael:concurrency";
import { v4, v7, validate as validateUuid } from "vael:uuid";
import { parse as parseDotenv } from "vael:dotenv";
import { sha256Hex, randomBytes } from "vael:crypto";
import { parse as parseToml } from "vael:toml";
import { parse as parseYaml } from "vael:yaml";
import { parse as parseCsv } from "vael:csv";
import { Database } from "vael:sqlite";
import { execSync } from "vael:exec";
import { fetch } from "vael:http";

test("vael:results, vael:path, and vael:error", () => {
  strictEqual(isOk(ok(42)), true);
  strictEqual(isErr(err("bad")), true);
  strictEqual(join("a", "b", "c.ts"), "a/b/c.ts");
  strictEqual(dirname("/a/b/c.ts"), "/a/b");
  strictEqual(basename("/a/b/c.ts"), "c.ts");
  strictEqual(extname("c.ts"), ".ts");
  const e = new VaelError("E_CODE", "boom");
  strictEqual(e.code, "E_CODE");
  strictEqual(e.name, "VaelError");
});

test("vael:fmt/*, vael:ansi, vael:slices, and vael:strings", () => {
  strictEqual(formatBytes(0), "0 B");
  strictEqual(formatBytes(1024), "1.00 KB");
  strictEqual(formatBytes(1024 * 1024), "1.00 MB");
  strictEqual(typeof formatDuration(2500), "string");
  strictEqual(stripAnsiCode(bold(red("error"))), "error");
  deepStrictEqual(chunk([1, 2, 3, 4, 5], 2), [[1, 2], [3, 4], [5]]);
  deepStrictEqual(unique([3, 1, 2, 1, 3]), [3, 1, 2]);
  strictEqual(camelCase("foo_bar-baz"), "fooBarBaz");
  strictEqual(snakeCase("fooBarBaz"), "foo_bar_baz");
  strictEqual(kebabCase("fooBarBaz"), "foo-bar-baz");
});

test("vael:resilience retry and vael:concurrency mapConcurrent", async () => {
  let n = 0;
  const out = await retry(async () => {
    n++;
    if (n < 3) throw new Error("retryable");
    return "ok";
  }, { maxAttempts: 5, delayMs: 0 });
  strictEqual(out, "ok");
  strictEqual(n, 3);

  const squares = await mapConcurrent([1, 2, 3, 4, 5], async (x) => x * x, 2);
  deepStrictEqual(squares, [1, 4, 9, 16, 25]);
});

test("vael:uuid, vael:dotenv, and vael:crypto", () => {
  const u4 = v4();
  const u7 = v7();
  strictEqual(validateUuid(u4), true);
  strictEqual(validateUuid(u7), true);
  strictEqual(u4 !== u7, true);
  strictEqual(validateUuid("not-a-uuid"), false);

  const env = parseDotenv("A=1\nB=\"two\"\n# comment\n");
  strictEqual(env.A, "1");
  strictEqual(env.B, "two");

  strictEqual(sha256Hex("abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
  strictEqual(randomBytes(32).length, 32);
});

test("vael:toml, vael:yaml, vael:csv, vael:sqlite, vael:exec, and vael:http SSRF guard", async () => {
  const t = parseToml("[app]\nname = 'vael'\nport = 8080\n");
  strictEqual(t.app.name, "vael");
  strictEqual(t.app.port, 8080);

  const y = parseYaml("service: api\nreplicas: 3\nfeatures:\n  - fast\n  - safe\n");
  strictEqual(y.service, "api");
  strictEqual(y.replicas, 3);
  deepStrictEqual(y.features, ["fast", "safe"]);

  const c = parseCsv("k,v\na,1\nb,2\n");
  deepStrictEqual(c, [["k", "v"], ["a", "1"], ["b", "2"]]);

  const db = new Database(":memory:");
  strictEqual(typeof db.exec("CREATE TABLE t (id INTEGER PRIMARY KEY, name TEXT);"), "number");
  db.close();

  const res = execSync("echo portable-js");
  strictEqual(res.code, 0);
  strictEqual(res.stdout.trim(), "portable-js");

  let blocked = false;
  try { await fetch("https://169.254.169.254/latest/meta-data"); } catch { blocked = true; }
  strictEqual(blocked, true);
});

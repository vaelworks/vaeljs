import assert from "node:assert/strict";
import { loadPlayground } from "./index.js";

async function main() {
  const pg = await loadPlayground();
  let passed = 0;

  function check(name, fn) {
    fn();
    passed++;
    console.log(`  PASS: ${name}`);
  }

  console.log("Running vaeljs playground_wasm smoke tests...");

  // 1. info() metadata
  check("1. info() returns engine metadata", () => {
    const info = pg.info();
    assert.equal(info.engine, "vael-quickjs-wasm");
    assert.equal(info.target, "wasm32-wasi");
    assert.equal(info.quickjsVersion, "0.18.0");
    assert.ok(Array.isArray(info.features));
    for (const f of [
      "es2024",
      "tla",
      "regexp-v",
      "virtual-modules",
      "console-capture",
      "interrupt-budget",
      "memory-limit",
    ]) {
      assert.ok(info.features.includes(f), `missing feature ${f}`);
    }
  });

  // 2. evalScript return value + console capture
  check("2. evalScript captures return value, logs, stdout, and stderr", () => {
    const res = pg.evalScript(`
      console.log("hello", 42);
      console.info("info-msg");
      console.debug("debug-msg");
      console.warn("warn-msg");
      console.error("err-msg");
      6 * 7;
    `);
    assert.equal(res.ok, true, res.error ?? "");
    assert.equal(res.value, "42");
    assert.equal(res.error, null);
    assert.equal(res.logs.length, 5);
    assert.deepEqual(res.logs[0], { level: "log", text: "hello 42" });
    assert.deepEqual(res.logs[1], { level: "info", text: "info-msg" });
    assert.deepEqual(res.logs[2], { level: "debug", text: "debug-msg" });
    assert.deepEqual(res.logs[3], { level: "warn", text: "warn-msg" });
    assert.deepEqual(res.logs[4], { level: "error", text: "err-msg" });
    assert.equal(res.stdout, "hello 42\ninfo-msg\ndebug-msg\n");
    assert.equal(res.stderr, "warn-msg\nerr-msg\n");
  });

  // 3. evalModule with Top-Level await (TLA), including async dep + sync parent
  check("3. evalModule & runPlayground support TLA + async dep with sync parent", () => {
    const single = pg.evalModule(`
      const x = await Promise.resolve(21);
      const y = await Promise.resolve(x * 2);
      console.log("tla:", y);
    `);
    assert.equal(single.ok, true, single.error ?? "");
    assert.equal(single.value, null);
    assert.equal(single.stdout, "tla: 42\n");

    // Tests QuickJS-NG 0001-tla-clear-async-evaluation.patch (sync parent importing async dep)
    const graph = pg.runPlayground({
      entry: "/main.js",
      files: {
        "/async_dep.js": `
          export const val = await Promise.resolve("settled-tla");
        `,
        "/sync_mid.js": `
          import { val } from "./async_dep.js";
          export const wrapped = val + "!";
        `,
        "/main.js": `
          import { wrapped } from "./sync_mid.js";
          console.log(wrapped);
        `,
      },
    });
    assert.equal(graph.ok, true, graph.error ?? "");
    assert.equal(graph.stdout, "settled-tla!\n");
  });

  // 4. RegExp /v set notation & literal outside character class (0003-libregexp-v-inclass.patch)
  check("4. RegExp /v set notation and literal outside character class", () => {
    const res = pg.evalScript(`
      const reSet = /^[\\p{ASCII}--[0-9]]+$/v;
      const reOutside = /a&b/v;
      JSON.stringify({
        alpha: reSet.test("abc"),
        digit: reSet.test("abc1"),
        amp: reOutside.test("a&b"),
      });
    `);
    assert.equal(res.ok, true, res.error ?? "");
    assert.deepEqual(JSON.parse(res.value), {
      alpha: true,
      digit: false,
      amp: true,
    });
  });

  // 5. runPlayground with multi-file virtual ES modules (./math.js, ../util.js, /main.js)
  check("5. runPlayground resolves multi-file virtual ES modules", () => {
    const res = pg.runPlayground({
      entry: "/main.js",
      files: {
        "/util.js": `export const tag = "vael";`,
        "/sub/math.js": `
          import { tag } from "../util.js";
          export function add(a, b) { return tag + ":" + (a + b); }
        `,
        "/main.js": `
          import { add } from "./sub/math.js";
          console.log(add(20, 22));
        `,
      },
    });
    assert.equal(res.ok, true, res.error ?? "");
    assert.equal(res.stdout, "vael:42\n");
    assert.equal(res.files["/util.js"], `export const tag = "vael";`);
  });

  // 6. Exception handling & runtime reusability
  check("6. Exception handling preserves runtime usability", () => {
    const errRes = pg.evalScript(`
      function boom() { throw new TypeError("kaboom"); }
      boom();
    `);
    assert.equal(errRes.ok, false);
    assert.ok(
      typeof errRes.error === "string" && errRes.error.includes("kaboom"),
      `unexpected error: ${errRes.error}`
    );

    const nextRes = pg.evalScript(`1 + 1`);
    assert.equal(nextRes.ok, true, nextRes.error ?? "");
    assert.equal(nextRes.value, "2");
  });

  // 7. Interrupt budget enforcement
  check("7. Interrupt budget terminates infinite loops cleanly", () => {
    const res = pg.runPlayground({
      entry: "/loop.js",
      mode: "script",
      interruptBudget: 50,
      files: {
        "/loop.js": `while (true) {}`,
      },
    });
    assert.equal(res.ok, false);
    assert.ok(
      typeof res.error === "string" && res.error.toLowerCase().includes("interrupt"),
      `expected interrupt error, got: ${res.error}`
    );
  });

  // 8. Memory limit enforcement
  check("8. Memory limit rejects oversized allocations cleanly", () => {
    const res = pg.runPlayground({
      entry: "/oom.js",
      mode: "script",
      memoryLimitBytes: 1024 * 1024, // 1 MiB
      files: {
        "/oom.js": `
          const chunks = [];
          for (let i = 0; i < 1000; i++) {
            chunks.push("x".repeat(65536));
          }
        `,
      },
    });
    assert.equal(res.ok, false);
    assert.ok(
      typeof res.error === "string" && res.error.length > 0,
      `expected OOM error, got: ${res.error}`
    );
  });

  // 9. Request validation (missing entry, >128 files)
  check("9. Request validation rejects missing entry and >128 files", () => {
    const missingEntry = pg.runPlayground({
      entry: "/missing.js",
      files: { "/other.js": "console.log(1);" },
    });
    assert.equal(missingEntry.ok, false);
    assert.ok(missingEntry.error && missingEntry.error.includes("not found"));

    const tooManyFiles = {};
    for (let i = 0; i < 129; i++) {
      tooManyFiles[`/f${i}.js`] = `export const n = ${i};`;
    }
    const overLimit = pg.runPlayground({
      entry: "/f0.js",
      files: tooManyFiles,
    });
    assert.equal(overLimit.ok, false);
    assert.ok(overLimit.error && overLimit.error.includes("128"));
  });

  pg.dispose();
  console.log(`All ${passed} smoke tests passed.`);
}

main().catch((err) => {
  console.error(err);
  process.exit(1);
});

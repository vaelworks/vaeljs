import { test } from "vael:test";
import { strictEqual, throws } from "node:assert/strict";
import { setTimeout as delay } from "node:timers/promises";
import { performance as perf } from "node:perf_hooks";
import { execFileSync } from "node:child_process";
import { DatabaseSync } from "node:sqlite";
import { isBuiltin, builtinModules } from "node:module";
import { channel } from "node:diagnostics_channel";
import { AsyncLocalStorage } from "node:async_hooks";
import { isWindows } from "vael:os";

test("node:timers/promises, perf_hooks, sqlite, module, diagnostics_channel, async_hooks", async () => {
  const t0 = perf.now();
  strictEqual(await delay(1, "done"), "done");
  strictEqual(perf.now() >= t0, true);

  const db = new DatabaseSync(":memory:");
  strictEqual(typeof db.exec("CREATE TABLE x (id INT);"), "number");
  db.close();

  strictEqual(isBuiltin("node:fs"), true);
  strictEqual(isBuiltin("node:does_not_exist"), false);
  strictEqual(builtinModules.length >= 50, true);

  const ch = channel("test:evt");
  let got = 0;
  ch.subscribe((m) => { got = m.v; });
  ch.publish({ v: 11 });
  strictEqual(got, 11);

  const als = new AsyncLocalStorage();
  als.run("a", () => {
    throws(() => als.run("b", () => { throw new Error("err"); }));
    strictEqual(als.getStore(), "a");
  });
});

test.skipIf(isWindows, "node:child_process execFileSync works on POSIX", () => {
  strictEqual(execFileSync("echo", ["cp-ok"]).trim(), "cp-ok");
});

test.runIf(isWindows, "node:child_process execFileSync works on Windows", () => {
  strictEqual(execFileSync("cmd", ["/c", "echo", "cp-ok"]).trim(), "cp-ok");
});

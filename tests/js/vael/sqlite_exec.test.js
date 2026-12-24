import { test } from "vael:test";
import { strictEqual, throws } from "node:assert/strict";
import { Database } from "vael:sqlite";
import { execSync } from "vael:exec";
import { isWindows } from "vael:os";

test("vael:sqlite executes DDL and rejects invalid SQL syntax", () => {
  const db = new Database(":memory:");
  strictEqual(typeof db.exec("CREATE TABLE t (id INTEGER PRIMARY KEY, name TEXT);"), "number");
  throws(() => db.exec("SELECTT * FROMM broken"));
  db.close();
});

test.skipIf(isWindows, "vael:exec runs POSIX subprocess and captures stdout", () => {
  const res = execSync("echo portable-js");
  strictEqual(res.code, 0);
  strictEqual(res.stdout.trim(), "portable-js");
});

test.runIf(isWindows, "vael:exec runs Windows cmd subprocess and captures stdout", () => {
  const res = execSync("cmd /c echo portable-js");
  strictEqual(res.code, 0);
  strictEqual(res.stdout.trim(), "portable-js");
});

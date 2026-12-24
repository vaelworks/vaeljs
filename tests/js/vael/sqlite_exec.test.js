import { test } from "vael:test";
import { strictEqual } from "node:assert/strict";
import { Database } from "vael:sqlite";
import { execSync } from "vael:exec";

test("vael:sqlite executes in-memory DDL", () => {
  const db = new Database(":memory:");
  strictEqual(typeof db.exec("CREATE TABLE t (id INTEGER PRIMARY KEY, name TEXT);"), "number");
  db.close();
});

test("vael:exec runs subprocess and captures stdout", () => {
  const res = execSync("echo portable-js");
  strictEqual(res.code, 0);
  strictEqual(res.stdout.trim(), "portable-js");
});

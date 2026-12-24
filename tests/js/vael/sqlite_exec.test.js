import { test } from "vael:test";
import { strictEqual, deepStrictEqual, throws } from "node:assert/strict";
import { Database } from "vael:sqlite";
import { DatabaseSync } from "node:sqlite";
import { execSync } from "vael:exec";
import { isWindows } from "vael:os";

test("vael:sqlite & node:sqlite support full DDL, INSERT, query(), prepare().all()/.get(), and error handling", () => {
  const db = new Database(":memory:");
  db.exec("CREATE TABLE items (id INTEGER PRIMARY KEY, name TEXT NOT NULL)");
  db.exec("INSERT INTO items (id, name) VALUES (1, 'alpha')");
  db.exec("INSERT INTO items (id, name) VALUES (2, 'beta')");

  const rows = db.query("SELECT id, name FROM items ORDER BY id");
  deepStrictEqual(rows, [
    { id: 1, name: "alpha" },
    { id: 2, name: "beta" },
  ]);

  const first = db.prepare("SELECT name FROM items WHERE id = 2").get();
  deepStrictEqual(first, { name: "beta" });

  // Duplicate PK & invalid SQL fail cleanly
  throws(() => db.exec("INSERT INTO items (id, name) VALUES (1, 'dup')"));
  throws(() => db.exec("SELECTT * FROMM broken"));

  db.close();
  throws(() => db.query("SELECT 1"));

  const ndb = new DatabaseSync(":memory:");
  ndb.exec("CREATE TABLE kv (k TEXT, v INT)");
  ndb.prepare("INSERT INTO kv VALUES ('x', 99)").run();
  deepStrictEqual(ndb.prepare("SELECT k, v FROM kv").all(), [{ k: "x", v: 99 }]);
  ndb.close();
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

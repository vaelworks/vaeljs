import { test } from "vael:test";
import { strictEqual } from "node:assert/strict";
import { ok, fail, isOk, isFail } from "vael:results";
import { join, dirname, basename, extname } from "vael:path";
import { VaelError } from "vael:error";

test("vael:results, vael:path, and vael:error", () => {
  strictEqual(isOk(ok(42)), true);
  strictEqual(isFail(fail("bad")), true);
  strictEqual(join("a", "b", "c.js"), "a/b/c.js");
  strictEqual(dirname("/a/b/c.js"), "/a/b");
  strictEqual(basename("/a/b/c.js"), "c.js");
  strictEqual(extname("c.js"), ".js");
  const e = new VaelError("E_CODE", "boom");
  strictEqual(e.code, "E_CODE");
  strictEqual(e.name, "VaelError");
});

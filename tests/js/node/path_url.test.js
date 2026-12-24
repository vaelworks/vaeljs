import { test } from "vael:test";
import { strictEqual, deepStrictEqual } from "node:assert/strict";
import path from "node:path";
import win32 from "node:path/win32";
import { fileURLToPath, pathToFileURL } from "node:url";
import qs from "node:querystring";

test("node:path, node:path/win32, node:url, and node:querystring", () => {
  strictEqual(path.normalize("/a/b/../c/./d"), "/a/c/d");
  strictEqual(path.basename("/x/y/app.js", ".js"), "app");
  strictEqual(win32.basename("C:\\foo\\bar.js"), "bar.js");
  strictEqual(fileURLToPath("file:///tmp/demo.js"), "/tmp/demo.js");
  strictEqual(pathToFileURL("/tmp/demo.js").href, "file:///tmp/demo.js");
  const parsed = qs.parse("k=1&k=2&s=a+b");
  deepStrictEqual(parsed.k, ["1", "2"]);
  strictEqual(parsed.s, "a b");
});

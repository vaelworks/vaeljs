import { test } from "vael:test";
import { strictEqual } from "node:assert/strict";

const tlaValue = await Promise.resolve(42);

test("top-level await, RegExp /v Unicode set notation, import.meta.url, and dynamic import()", async () => {
  strictEqual(tlaValue, 42);

  const re = /[\p{ASCII}--[0-9]]+/v;
  strictEqual(re.test("abc"), true);
  strictEqual(re.test("123"), false);

  const pathMod = await import("vael:path");
  strictEqual(pathMod.join("dir", "file.js"), "dir/file.js");
  strictEqual(typeof import.meta.url, "string");
});

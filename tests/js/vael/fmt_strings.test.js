import { test } from "vael:test";
import { strictEqual, deepStrictEqual } from "node:assert/strict";
import { formatBytes } from "vael:fmt";
import { formatDuration } from "vael:fmt/duration";
import { stripAnsiCode } from "vael:fmt/strip-ansi-code";
import { red, bold } from "vael:ansi";
import { slice } from "vael:slices";
import { equalFold, trim } from "vael:strings";

test("vael:fmt/*, vael:ansi, vael:slices, and vael:strings", () => {
  strictEqual(formatBytes(0), "0 B");
  strictEqual(formatBytes(1000), "1 kB");
  strictEqual(formatBytes(1000 * 1000), "1 MB");
  strictEqual(typeof formatDuration(2500), "string");
  strictEqual(stripAnsiCode(bold(red("error"))), "error");
  deepStrictEqual(slice([1, 2, 3, 4, 5], 0, 2).copy(), [1, 2]);
  deepStrictEqual([...slice([1, 2, 3, 4, 5], 3)], [4, 5]);
  strictEqual(slice([1, 2, 3], 1).length, 2);
  strictEqual(equalFold("FooBar", "foobar"), true);
  strictEqual(equalFold("foo", "bar"), false);
  strictEqual(trim("  padded  "), "padded");
  strictEqual(trim("__padded__", "_"), "padded");
});

import { test } from "vael:test";
import { strictEqual, deepStrictEqual } from "node:assert/strict";
import { formatBytes } from "vael:fmt/bytes";
import { formatDuration } from "vael:fmt/duration";
import { stripAnsiCode } from "vael:fmt/strip-ansi-code";
import { red, bold } from "vael:ansi";
import { chunk, unique } from "vael:slices";
import { camelCase, snakeCase, kebabCase } from "vael:strings";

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

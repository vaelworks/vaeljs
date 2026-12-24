import { test } from "vael:test";
import { strictEqual, deepStrictEqual, throws } from "node:assert/strict";
import { parse as parseToml } from "vael:toml";
import { parse as parseYaml } from "vael:yaml";
import { parse as parseCsv } from "vael:csv";
import { parse as parseDotenv } from "vael:dotenv";

test("TOML, YAML, CSV, and dotenv adversarial and syntax-error cases", () => {
  // Invalid TOML & YAML throw cleanly
  throws(() => parseToml("a = [1, 2"));
  throws(() => parseYaml("a: [1, 2\n"));

  // YAML anchors, aliases, null, booleans, floats
  const y = parseYaml("base: &b\n  ok: true\n  empty: null\n  pi: 3.14\nchild: *b\n");
  strictEqual(y.child.ok, true);
  strictEqual(y.child.empty, null);
  strictEqual(y.child.pi, 3.14);

  // CSV RFC 4180 escaped quotes, embedded commas, CRLF, empty fields
  const rows = parseCsv('a,b,c\r\n"x""y","1,2",\r\n');
  deepStrictEqual(rows, [["a", "b", "c"], ['x"y', "1,2", ""]]);

  // Dotenv empty values, single/double quotes, comments
  const env = parseDotenv("# c\nEMPTY=\nSINGLE='a=b'\nDOUBLE=\"x\"\n");
  strictEqual(env.EMPTY, "");
  strictEqual(env.SINGLE, "a=b");
  strictEqual(env.DOUBLE, "x");
});

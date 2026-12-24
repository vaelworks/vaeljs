import { test } from "vael:test";
import { strictEqual } from "node:assert/strict";
import { v4, v7, validate as validateUuid } from "vael:uuid";
import { parse as parseDotenv } from "vael:dotenv";
import { sha256Hex, randomBytes } from "vael:crypto";

test("vael:uuid, vael:dotenv, and vael:crypto", () => {
  const u4 = v4();
  const u7 = v7();
  strictEqual(validateUuid(u4), true);
  strictEqual(validateUuid(u7), true);
  strictEqual(u4 !== u7, true);
  strictEqual(validateUuid("not-a-uuid"), false);

  const env = parseDotenv("A=1\nB=\"two\"\n# comment\n");
  strictEqual(env.A, "1");
  strictEqual(env.B, "two");

  strictEqual(sha256Hex("abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
  strictEqual(randomBytes(32).length, 32);
});

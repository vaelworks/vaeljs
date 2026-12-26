import { test } from "vael:test";
import { strictEqual } from "node:assert/strict";
import { v4, v7 } from "vael:uuid";
import { parse as parseDotenv } from "vael:dotenv";
import { createHash, randomBytes } from "vael:crypto";

// RFC 9562 UUIDv4 / UUIDv7 shapes (version nibble + variant bits).
const UUID_V4_RE = /^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/i;
const UUID_V7_RE = /^[0-9a-f]{8}-[0-9a-f]{4}-7[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/i;

test("vael:uuid, vael:dotenv, and vael:crypto", () => {
  const u4 = v4();
  const u7 = v7();
  strictEqual(UUID_V4_RE.test(u4), true);
  strictEqual(UUID_V7_RE.test(u7), true);
  strictEqual(u4 !== u7, true);
  strictEqual(UUID_V4_RE.test("not-a-uuid"), false);
  strictEqual(UUID_V7_RE.test("not-a-uuid"), false);

  const env = parseDotenv("A=1\nB=\"two\"\n# comment\n");
  strictEqual(env.A, "1");
  strictEqual(env.B, "two");

  strictEqual(createHash("sha256").update("abc").digest("hex"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
  strictEqual(randomBytes(32).length, 32);
});

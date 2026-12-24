import { test } from "vael:test";
import { strictEqual } from "node:assert/strict";
import { Buffer } from "node:buffer";
import { createHash, randomUUID } from "node:crypto";

test("node:buffer encodings and concat", () => {
  const b = Buffer.from("hello", "utf8");
  strictEqual(b.toString("base64"), "aGVsbG8=");
  strictEqual(Buffer.from("68656c6c6f", "hex").toString("utf8"), "hello");
  strictEqual(Buffer.concat([b, Buffer.from("!")]).toString("utf8"), "hello!");
});

test("node:crypto sha256 and randomUUID", () => {
  strictEqual(createHash("sha256").update("hello").digest("hex").slice(0, 8), "2cf24dba");
  strictEqual(randomUUID().length, 36);
});

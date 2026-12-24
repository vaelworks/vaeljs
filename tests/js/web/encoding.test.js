import { test } from "vael:test";
import { strictEqual } from "node:assert/strict";

test("TextEncoder & TextDecoder handle ASCII, Latin-1, CJK, and 4-byte emoji", () => {
  const enc = new TextEncoder();
  const dec = new TextDecoder();
  for (const s of ["", "hello", "café", "日本語", "🚀🔥✨", "mix: café 日本語 🚀"]) {
    strictEqual(dec.decode(enc.encode(s)), s);
  }
  strictEqual(enc.encoding, "utf-8");
});

test("btoa & atob round-trip with padding and whitespace tolerance", () => {
  strictEqual(btoa(""), "");
  strictEqual(btoa("f"), "Zg==");
  strictEqual(btoa("fo"), "Zm8=");
  strictEqual(btoa("foo"), "Zm9v");
  strictEqual(btoa("vaeljs"), "dmFlbGpz");
  strictEqual(atob("dmFl bGpz\n"), "vaeljs");
  strictEqual(atob("Zg=="), "f");
});

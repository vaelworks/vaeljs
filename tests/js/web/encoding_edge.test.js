import { test } from "vael:test";
import { strictEqual } from "node:assert/strict";

test("TextEncoder/TextDecoder handle exact UTF-8 byte-length boundaries", () => {
  const enc = new TextEncoder();
  const dec = new TextDecoder();
  const boundaries = [
    ["\u0000", 1],
    ["\u007f", 1],
    ["\u0080", 2],
    ["\u07ff", 2],
    ["\u0800", 3],
    ["\uffff", 3],
    ["\u{10000}", 4],
    ["\u{10ffff}", 4],
  ];
  for (const [ch, expectedLen] of boundaries) {
    const bytes = enc.encode(ch);
    strictEqual(bytes.length, expectedLen);
    strictEqual(dec.decode(bytes), ch);
  }
  strictEqual(dec.decode(new Uint8Array(0)), "");
});

test("atob/btoa handle all padding remainders and whitespace", () => {
  for (const s of ["", "a", "ab", "abc", "abcd", "hello world\n\t!"]) {
    strictEqual(atob(btoa(s)), s);
  }
  strictEqual(atob("  YW\tJj\r\n  "), "abc");
});

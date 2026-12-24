// System-language-agnostic Web Platform globals conformance tests.
import { test } from "vael:test";
import { strictEqual, deepStrictEqual } from "node:assert/strict";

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

test("URL & URLSearchParams parse, mutate, and serialize", () => {
  const u = new URL("https://vaelworks.dev:8443/docs/api?q=hello+world&tag=a&tag=b#top");
  strictEqual(u.protocol, "https:");
  strictEqual(u.hostname, "vaelworks.dev");
  strictEqual(u.port, "8443");
  strictEqual(u.pathname, "/docs/api");
  strictEqual(u.hash, "#top");
  strictEqual(u.origin, "https://vaelworks.dev:8443");
  strictEqual(u.searchParams.get("q"), "hello world");
  strictEqual(u.searchParams.has("tag"), true);
  u.searchParams.set("tag", "c");
  strictEqual(u.searchParams.get("tag"), "c");
  u.searchParams.delete("q");
  strictEqual(u.searchParams.has("q"), false);
});

test("Headers, Request, and Response follow case-insensitive semantics", async () => {
  const h = new Headers({ "Content-Type": "application/json", "X-Trace-Id": "abc123" });
  strictEqual(h.get("content-type"), "application/json");
  strictEqual(h.get("x-trace-id"), "abc123");
  strictEqual(h.has("X-TRACE-ID"), true);
  h.delete("x-trace-id");
  strictEqual(h.has("x-trace-id"), false);

  const req = new Request("https://example.com/items", { method: "post", body: '{"a":1}' });
  strictEqual(req.method, "POST");
  strictEqual(req.url, "https://example.com/items");

  const res = Response.json({ items: [1, 2, 3] }, { status: 201 });
  strictEqual(res.status, 201);
  strictEqual(res.ok, true);
  deepStrictEqual(await res.json(), { items: [1, 2, 3] });
});

test("performance.now, queueMicrotask, and setTimeout/clearTimeout work", async () => {
  const t0 = performance.now();
  let microRan = false;
  queueMicrotask(() => { microRan = true; });
  let cancelledRan = false;
  const tid = setTimeout(() => { cancelledRan = true; }, 1);
  clearTimeout(tid);
  await new Promise((r) => setTimeout(r, 1));
  const t1 = performance.now();
  strictEqual(microRan, true);
  strictEqual(cancelledRan, false);
  strictEqual(t1 >= t0, true);
});

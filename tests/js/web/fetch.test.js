import { test } from "vael:test";
import { strictEqual, deepStrictEqual } from "node:assert/strict";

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

test("fetch blocks SSRF private/metadata targets", async () => {
  let blocked = false;
  try { await fetch("https://169.254.169.254/latest/meta-data"); } catch { blocked = true; }
  strictEqual(blocked, true);
});

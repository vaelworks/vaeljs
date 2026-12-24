import { test } from "vael:test";
import { strictEqual } from "node:assert/strict";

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

import { test } from "vael:test";
import { strictEqual, throws } from "node:assert/strict";

test("URL rejects malformed inputs and preserves IPv6, empty port, and query escaping", () => {
  throws(() => new URL("not-a-url"));
  throws(() => new URL(""));

  const ipv6 = new URL("https://[::1]:8080/p?a=1%2B2&b=x+y#h");
  strictEqual(ipv6.hostname, "[::1]");
  strictEqual(ipv6.port, "8080");
  strictEqual(ipv6.searchParams.get("a"), "1+2");
  strictEqual(ipv6.searchParams.get("b"), "x y");

  const bare = new URL("https://example.com");
  strictEqual(bare.pathname, "/");
  strictEqual(bare.port, "");
  strictEqual(bare.search, "");
  strictEqual(bare.hash, "");
  bare.searchParams.delete("nonexistent");
  strictEqual(bare.searchParams.get("missing"), null);
});

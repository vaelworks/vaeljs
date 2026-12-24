import { test } from "vael:test";
import { strictEqual } from "node:assert/strict";
import net from "node:net";
import path from "node:path";
import win32 from "node:path/win32";
import qs from "node:querystring";

test("node:net rejects octal-smuggled IPv4, out-of-range octets, and malformed IPv6", () => {
  for (const bad of ["01.2.3.4", "127.0.0.01", "256.0.0.1", "1.2.3", "1.2.3.4.5", "-1.0.0.1", "1::2::3", "gggg::1", ""]) {
    strictEqual(net.isIP(bad), 0);
  }
  strictEqual(net.isIPv4("0.0.0.0"), true);
  strictEqual(net.isIPv4("255.255.255.255"), true);
  strictEqual(net.isIPv6("2001:db8::1"), true);
});

test("node:path & node:querystring handle traversal normalization and prototype-pollution keys", () => {
  strictEqual(path.normalize("a/b/../../c"), "c");
  strictEqual(path.normalize("/../../../etc/passwd"), "/etc/passwd");
  strictEqual(win32.isAbsolute("C:\\Windows"), true);
  strictEqual(win32.isAbsolute("rel\\path"), false);

  // querystring uses null-prototype object so __proto__ cannot pollute Object.prototype
  const parsed = qs.parse("__proto__=polluted&constructor=bad&ok=1");
  strictEqual(({}).polluted, undefined);
  strictEqual(parsed.ok, "1");
});

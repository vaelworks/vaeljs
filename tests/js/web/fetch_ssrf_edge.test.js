import { test } from "vael:test";
import { strictEqual } from "node:assert/strict";

test("fetch blocks full SSRF, insecure scheme, and embedded-credential adversarial matrix", async () => {
  const blockedUrls = [
    "http://example.com/downgrade",
    "https://user:pass@example.com/creds",
    "https://localhost/local",
    "https://sub.localhost/local",
    "https://127.0.0.1/loopback",
    "https://0.0.0.0/zero",
    "https://10.0.0.1/rfc1918",
    "https://172.16.0.1/rfc1918",
    "https://192.168.1.1/rfc1918",
    "https://100.64.0.1/cgnat",
    "https://169.254.169.254/latest/meta-data",
    "https://[::1]/ipv6-loopback",
    "https://[fc00::1]/ipv6-ula",
    "https://[fe80::1]/ipv6-link-local",
    "https://[::ffff:127.0.0.1]/ipv4-mapped",
  ];
  for (const url of blockedUrls) {
    let rejected = false;
    try {
      await fetch(url);
    } catch {
      rejected = true;
    }
    strictEqual(rejected, true, "expected SSRF/policy rejection for " + url);
  }
});

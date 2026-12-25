import { test } from "vael:test";
import { strictEqual, deepStrictEqual } from "node:assert/strict";
import { STATUS_CODES } from "node:http";
import { runInNewContext, Script } from "node:vm";
import { crc32 } from "node:zlib";
import { isIP, isIPv4, isIPv6 } from "node:net";
import { promises as dns } from "node:dns";
import { DEFAULT_MAX_VERSION } from "node:tls";
import { serialize, deserialize } from "node:v8";
import { MessageChannel, isMainThread } from "node:worker_threads";

test("node:http, vm, zlib, net, dns, tls, v8, and worker_threads", async () => {
  strictEqual(STATUS_CODES[200], "OK");
  strictEqual(runInNewContext("a * b", { a: 6, b: 7 }), 42);
  strictEqual(new Script("10 + 5").runInThisContext(), 15);
  strictEqual(crc32("hello"), 907060870);
  strictEqual(isIP("127.0.0.1"), 4);
  strictEqual(isIP("::1"), 6);
  strictEqual(isIPv4("01.2.3.4"), false);
  strictEqual(isIPv6("1::2::3"), false);
  const loc = await dns.lookup("localhost");
  strictEqual(loc.address === "127.0.0.1" || loc.address === "::1", true);
  strictEqual(DEFAULT_MAX_VERSION, "TLSv1.3");
  deepStrictEqual(deserialize(serialize({ n: 42 })), { n: 42 });

  const mc = new MessageChannel();
  let rx = "";
  mc.port2.on("message", (m) => { rx = m; });
  mc.port1.postMessage("pong");
  strictEqual(rx, "pong");
  strictEqual(isMainThread, true);
});

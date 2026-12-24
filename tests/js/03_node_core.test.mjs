// System-language-agnostic node:* compatibility conformance tests.
import { test } from "vael:test";
import { strictEqual, deepStrictEqual, throws } from "node:assert/strict";
import path from "node:path";
import win32 from "node:path/win32";
import { EventEmitter } from "node:events";
import util from "node:util";
import utilTypes from "node:util/types";
import sys from "node:sys";
import qs from "node:querystring";
import { Buffer } from "node:buffer";
import { fileURLToPath, pathToFileURL } from "node:url";
import { createHash, randomUUID } from "node:crypto";
import { setTimeout as delay } from "node:timers/promises";
import { performance as perf } from "node:perf_hooks";
import { execFileSync } from "node:child_process";
import { DatabaseSync } from "node:sqlite";
import { Readable, PassThrough } from "node:stream";
import { pipeline } from "node:stream/promises";
import { ReadableStream } from "node:stream/web";
import { text as streamText } from "node:stream/consumers";
import { StringDecoder } from "node:string_decoder";
import { channel } from "node:diagnostics_channel";
import { isBuiltin, builtinModules } from "node:module";
import { STATUS_CODES } from "node:http";
import { runInNewContext, Script } from "node:vm";
import { crc32 } from "node:zlib";
import { isIP, isIPv4, isIPv6 } from "node:net";
import { promises as dns } from "node:dns";
import { DEFAULT_MAX_VERSION } from "node:tls";
import { AsyncLocalStorage } from "node:async_hooks";
import { serialize, deserialize } from "node:v8";
import { MessageChannel, isMainThread } from "node:worker_threads";

test("node:path, node:path/win32, node:url, and node:querystring", () => {
  strictEqual(path.normalize("/a/b/../c/./d"), "/a/c/d");
  strictEqual(path.basename("/x/y/app.ts", ".ts"), "app");
  strictEqual(win32.basename("C:\\foo\\bar.js"), "bar.js");
  strictEqual(fileURLToPath("file:///tmp/demo.ts"), "/tmp/demo.ts");
  strictEqual(pathToFileURL("/tmp/demo.ts").href, "file:///tmp/demo.ts");
  const parsed = qs.parse("k=1&k=2&s=a+b");
  deepStrictEqual(parsed.k, ["1", "2"]);
  strictEqual(parsed.s, "a b");
});

test("node:events, node:util, node:sys, node:buffer, and node:crypto", () => {
  const ee = new EventEmitter();
  let n = 0;
  ee.once("tick", () => { n++; });
  ee.emit("tick");
  ee.emit("tick");
  strictEqual(n, 1);

  strictEqual(util.format("%% %s=%d", "x", 9), "% x=9");
  strictEqual(sys.format("%s", "alias"), "alias");
  strictEqual(utilTypes.isDate(new Date()), true);

  const b = Buffer.from("hello", "utf8");
  strictEqual(b.toString("base64"), "aGVsbG8=");
  strictEqual(Buffer.from("68656c6c6f", "hex").toString("utf8"), "hello");

  strictEqual(createHash("sha256").update("hello").digest("hex").slice(0, 8), "2cf24dba");
  strictEqual(randomUUID().length, 36);
});

test("node:stream/*, node:string_decoder, node:diagnostics_channel, node:async_hooks", async () => {
  const pt = new PassThrough();
  let joined = "";
  pt.on("data", (c) => { joined += c; });
  await pipeline(Readable.from(["x", "y", "z"]), pt);
  strictEqual(joined, "xyz");

  const rs = new ReadableStream({ start(c) { c.enqueue("hi "); c.enqueue("web"); c.close(); } });
  strictEqual(await streamText(rs), "hi web");

  const dec = new StringDecoder("utf8");
  strictEqual(dec.write(new Uint8Array([111, 107])), "ok");

  const ch = channel("test:evt");
  let got = 0;
  ch.subscribe((m) => { got = m.v; });
  ch.publish({ v: 11 });
  strictEqual(got, 11);

  const als = new AsyncLocalStorage();
  als.run("a", () => {
    throws(() => als.run("b", () => { throw new Error("err"); }));
    strictEqual(als.getStore(), "a");
  });
});

test("node:timers, node:perf_hooks, node:child_process, node:sqlite, node:module, node:http/vm/zlib/net/dns/tls/v8/worker_threads", async () => {
  const t0 = perf.now();
  strictEqual(await delay(1, "done"), "done");
  strictEqual(perf.now() >= t0, true);

  strictEqual(execFileSync("echo", ["cp-ok"]).trim(), "cp-ok");
  const db = new DatabaseSync(":memory:");
  strictEqual(typeof db.exec("CREATE TABLE x (id INT);"), "number");
  db.close();

  strictEqual(isBuiltin("node:fs"), true);
  strictEqual(builtinModules.length >= 50, true);
  strictEqual(STATUS_CODES[200], "OK");
  strictEqual(runInNewContext("a * b", { a: 6, b: 7 }), 42);
  strictEqual(new Script("10 + 5").runInThisContext(), 15);
  strictEqual(crc32("hello"), 907060870);
  strictEqual(isIP("127.0.0.1"), 4);
  strictEqual(isIP("::1"), 6);
  strictEqual(isIPv4("01.2.3.4"), false);
  strictEqual(isIPv6("1::2::3"), false);
  strictEqual((await dns.lookup("localhost")).address, "127.0.0.1");
  strictEqual(DEFAULT_MAX_VERSION, "TLSv1.3");
  deepStrictEqual(deserialize(serialize({ n: 42 })), { n: 42 });

  const mc = new MessageChannel();
  let rx = "";
  mc.port2.on("message", (m) => { rx = m; });
  mc.port1.postMessage("pong");
  strictEqual(rx, "pong");
  strictEqual(isMainThread, true);
});

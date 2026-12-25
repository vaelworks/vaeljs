import { test } from "vael:test";
import { strictEqual, deepStrictEqual, ok } from "node:assert/strict";
import {
  isMainThread,
  threadId,
  MessageChannel,
  Worker,
} from "node:worker_threads";

test("node:worker_threads exports main thread metadata and MessageChannel", () => {
  strictEqual(isMainThread, true);
  strictEqual(threadId, 0);
  const { port1, port2 } = new MessageChannel();
  const received = [];
  port2.on("message", (m) => received.push(m));
  port1.postMessage({ ping: 1 });
  port1.postMessage("pong");
  deepStrictEqual(received, [{ ping: 1 }, "pong"]);
});

test("node:worker_threads Worker executes isolated code with workerData and postMessage", async () => {
  const w = new Worker(
    "postMessage({ doubled: workerData.n * 2, tag: workerData.tag }); postMessage('done');",
    { eval: true, workerData: { n: 21, tag: "isolated" } },
  );
  ok(w.threadId > 0);
  const messages = [];
  let sawOnline = false;
  const exitCode = await new Promise((resolve) => {
    w.on("online", () => { sawOnline = true; });
    w.on("message", (m) => messages.push(m));
    w.on("exit", (code) => resolve(code));
  });
  strictEqual(sawOnline, true);
  strictEqual(exitCode, 0);
  deepStrictEqual(messages, [{ doubled: 42, tag: "isolated" }, "done"]);
});

test("node:worker_threads Worker isolates globals from main thread", async () => {
  globalThis.__vael_main_secret = "main-only";
  const w = new Worker(
    "postMessage(typeof globalThis.__vael_main_secret); globalThis.__vael_worker_only = 99;",
    { eval: true },
  );
  const messages = [];
  const exitCode = await new Promise((resolve) => {
    w.on("message", (m) => messages.push(m));
    w.on("exit", (code) => resolve(code));
  });
  strictEqual(exitCode, 0);
  deepStrictEqual(messages, ["undefined"]);
  strictEqual(typeof globalThis.__vael_worker_only, "undefined");
  delete globalThis.__vael_main_secret;
});

test("node:worker_threads Worker strips TypeScript when filename ends with .ts", async () => {
  const w = new Worker(
    "const add = (a: number, b: number): number => a + b; postMessage(add(workerData.a, workerData.b));",
    { eval: true, filename: "calc.ts", workerData: { a: 19, b: 23 } },
  );
  const messages = [];
  const exitCode = await new Promise((resolve) => {
    w.on("message", (m) => messages.push(m));
    w.on("exit", (code) => resolve(code));
  });
  strictEqual(exitCode, 0);
  deepStrictEqual(messages, [42]);
});

test("node:worker_threads Worker emits error and non-zero exit on uncaught throw", async () => {
  const w = new Worker("throw new Error('worker-boom');", { eval: true });
  let errMsg = "";
  const exitCode = await new Promise((resolve) => {
    w.on("error", (e) => { errMsg = String(e.message || e); });
    w.on("exit", (code) => resolve(code));
  });
  strictEqual(exitCode, 1);
  ok(errMsg.includes("worker-boom"), `expected worker-boom in '${errMsg}'`);
});

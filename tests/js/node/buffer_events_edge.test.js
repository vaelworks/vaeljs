import { test } from "vael:test";
import { strictEqual, deepStrictEqual } from "node:assert/strict";
import { Buffer } from "node:buffer";
import { EventEmitter } from "node:events";

test("Buffer.alloc, byteLength multi-byte UTF-8, isBuffer, and empty concat", () => {
  const zero = Buffer.alloc(4);
  deepStrictEqual(Array.from(zero), [0, 0, 0, 0]);
  const filled = Buffer.alloc(3, 0x41);
  strictEqual(filled.toString("utf8"), "AAA");
  strictEqual(Buffer.isBuffer(filled), true);
  strictEqual(Buffer.isBuffer(new Uint8Array(3)), false);
  strictEqual(Buffer.byteLength("🚀"), 4);
  strictEqual(Buffer.concat([]).length, 0);
});

test("EventEmitter handles self-removal during emit and removeAllListeners", () => {
  const ee = new EventEmitter();
  const order = [];
  const first = () => {
    order.push("first");
    ee.off("e", first);
  };
  const second = () => { order.push("second"); };
  ee.on("e", first);
  ee.on("e", second);
  ee.emit("e");
  ee.emit("e");
  deepStrictEqual(order, ["first", "second", "second"]);

  ee.removeAllListeners("e");
  strictEqual(ee.listenerCount("e"), 0);
  strictEqual(ee.emit("e"), false);
});

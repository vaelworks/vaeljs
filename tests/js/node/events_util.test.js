import { test } from "vael:test";
import { strictEqual } from "node:assert/strict";
import { EventEmitter } from "node:events";
import util from "node:util";
import utilTypes from "node:util/types";
import sys from "node:sys";

test("node:events, node:util, node:util/types, and node:sys", () => {
  const ee = new EventEmitter();
  let n = 0;
  ee.once("tick", () => { n++; });
  ee.emit("tick");
  ee.emit("tick");
  strictEqual(n, 1);

  strictEqual(util.format("%% %s=%d", "x", 9), "% x=9");
  strictEqual(sys.format("%s", "alias"), "alias");
  strictEqual(utilTypes.isDate(new Date()), true);
});

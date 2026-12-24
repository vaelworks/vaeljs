import { test } from "vael:test";
import { strictEqual } from "node:assert/strict";

test("performance.now, queueMicrotask, and setTimeout/clearTimeout work", async () => {
  const t0 = performance.now();
  let microRan = false;
  queueMicrotask(() => { microRan = true; });
  let cancelledRan = false;
  const tid = setTimeout(() => { cancelledRan = true; }, 1);
  clearTimeout(tid);
  await new Promise((r) => setTimeout(r, 1));
  const t1 = performance.now();
  strictEqual(microRan, true);
  strictEqual(cancelledRan, false);
  strictEqual(t1 >= t0, true);
});

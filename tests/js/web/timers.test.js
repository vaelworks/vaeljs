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

test("setInterval ticks repeatedly until clearInterval is called", async () => {
  let count = 0;
  await new Promise((resolve) => {
    const id = setInterval(() => {
      count += 1;
      if (count >= 3) {
        clearInterval(id);
        resolve();
      }
    }, 0);
  });
  strictEqual(count, 3);
});

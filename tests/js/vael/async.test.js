import { test } from "vael:test";
import { strictEqual, deepStrictEqual } from "node:assert/strict";
import { retry } from "vael:resilience";
import { mapConcurrent } from "vael:concurrency";

test("vael:resilience retry and vael:concurrency mapConcurrent", async () => {
  let n = 0;
  const out = await retry(async () => {
    n++;
    if (n < 3) throw new Error("retryable");
    return "ok";
  }, { maxAttempts: 5, delayMs: 0 });
  strictEqual(out, "ok");
  strictEqual(n, 3);

  const squares = await mapConcurrent([1, 2, 3, 4, 5], async (x) => x * x, 2);
  deepStrictEqual(squares, [1, 4, 9, 16, 25]);
});

// U1.2: the chart kit's 95% interval, against hand computations.
import { test } from "node:test";
import assert from "node:assert/strict";
import { interval95 } from "../src/components/interval.ts";

test("a mean's 95% interval is mean ± t(0.975, n−1)·s/√n", () => {
  // 1..5: mean 3, s = √2.5 = 1.58114, t(0.975, 4) = 2.776: half = 2.776 × 1.58114 / √5 = 1.96295.
  const iv = interval95([1, 2, 3, 4, 5])!;
  assert.ok(Math.abs(iv.lo - (3 - 1.96295)) < 1e-4 && Math.abs(iv.hi - (3 + 1.96295)) < 1e-4, JSON.stringify(iv));
  // Two values 10 and 12: mean 11, s = √2, t(0.975, 1) = 12.706: half = 12.706 × √2 / √2 = 12.706.
  const two = interval95([10, 12])!;
  assert.ok(Math.abs(two.lo - (11 - 12.706)) < 1e-9 && Math.abs(two.hi - (11 + 12.706)) < 1e-9, JSON.stringify(two));
  // Past 31 values, the normal's 1.96.
  const many = Array.from({ length: 40 }, (_, i) => (i % 2 ? 1 : -1));
  const s = Math.sqrt(40 / 39);
  const m = interval95(many)!;
  assert.ok(Math.abs(m.hi - (1.96 * s) / Math.sqrt(40)) < 1e-9, JSON.stringify(m));
});

test("no interval under two values", () => {
  assert.equal(interval95([]), null);
  assert.equal(interval95([4]), null);
});

// U1.7, batch 3's checks (docs/U1-7-PERFORMANCE.md §3.4): when a text is long enough to draw line by line.
import { test } from "node:test";
import assert from "node:assert/strict";
import { isLong, LONG_TEXT } from "../src/data/longText.ts";

test("long past 2,000 lines, not at 2,000; nothing is never long", () => {
  const lines = (n: number) => Array.from({ length: n }, (_, i) => `line ${i}`).join("\n");
  assert.equal(LONG_TEXT, 2000);
  assert.equal(isLong(lines(2000)), false);
  assert.equal(isLong(lines(2001)), true);
  assert.equal(isLong(`${lines(2000)}\n`), true, "a trailing newline starts a line");
  assert.equal(isLong(lines(1)), false);
  for (const nothing of ["", null, undefined]) assert.equal(isLong(nothing), false);
});

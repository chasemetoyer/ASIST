// U2.3: Tasks' inspector in three levels (docs/U2-3-TASKS-INSPECTOR.md §3), checked without a browser: the
// details first, why leading; every other section in the technical record, none lost or shown twice; and each
// record section's summary line saying what it holds.
import { test } from "node:test";
import assert from "node:assert/strict";
import { DETAIL_CAP, inspectorOrder, recordSize, SECTIONS } from "../src/views/tasks.ts";

test("the details first, why leading, then reports, effects and its family; every other section in the record, each once", () => {
  const { details, record } = inspectorOrder();
  assert.deepEqual(details.map((s) => s.key), ["history", "reports", "effects", "tree"]);
  assert.deepEqual([...details, ...record].map((s) => s.key).sort(), SECTIONS.map((s) => s.key).sort());
  assert.deepEqual(record.map((s) => s.key), SECTIONS.map((s) => s.key).filter((k) => !["history", "reports", "effects", "tree"].includes(k)));
  assert.equal(record[0].key, "ticket");
});

test("a record section's summary line: a list's count, present for a record, none when empty", () => {
  assert.equal(recordSize([1, 2, 3]), "3");
  assert.equal(recordSize(Array(200).fill(0)), "200");
  assert.equal(recordSize([]), "none");
  assert.equal(recordSize({ a: 1 }), "present");
  assert.equal(recordSize({}), "none");
  assert.equal(recordSize(null), "none");
  assert.equal(recordSize(undefined), "none");
  assert.equal(recordSize("x"), "present");
  assert.equal(recordSize(""), "none");
});

test("the rows of a detail list in view: 5 effects, 8 of its family", () => {
  assert.deepEqual(DETAIL_CAP, { effects: 5, tree: 8 });
});

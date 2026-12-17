// U2.7: the line of state on the pages that had none (docs/U2-7-CONSISTENCY.md §2), checked without a browser, at
// your store's volume: 49 tickets (44 done, 2 blocked, 2 cancelled, 1 failed), 13 experiments with 15 runs (13 done,
// 1 failed, 1 cancelled), 324 records (253 claims …), 5 variables, 15 skills, no run active.
import { test } from "node:test";
import assert from "node:assert/strict";
import { computeStateLine, environmentStateLine, experimentsStateLine, memoryStateLine, runsStateLine, skillsStateLine, tasksStateLine } from "../src/views/stateLines.ts";

const many = (n: number, x: string) => Array(n).fill(x);

test("Tasks: the tickets it lists, by status, most advanced first; the newest when there are more", () => {
  const yours = [...many(44, "done"), ...many(2, "blocked"), ...many(2, "cancelled"), "failed"];
  assert.equal(tasksStateLine({ statuses: yours, more: false, total: 49, filtered: false }), "All 49 tickets: 2 blocked, 44 done, 1 failed, 2 cancelled.");
  assert.equal(tasksStateLine({ statuses: many(100, "done"), more: true, total: 340, filtered: false }), "The 100 newest of 340 tickets: 100 done.");
  assert.equal(tasksStateLine({ statuses: ["running"], more: false, total: 1, filtered: true }), "The one ticket matching your filters: 1 running.");
  assert.equal(tasksStateLine({ statuses: [], more: false, total: 0, filtered: true }), "No ticket matches your filters.");
});

test("Experiments: how many, and their runs by status", () => {
  assert.equal(experimentsStateLine({ runs: [["done", "done", "failed", "cancelled"], ["done"]], more: false, filtered: false }), "All 2 experiments, with 5 runs: 3 done, 1 failed, 1 cancelled.");
  assert.equal(experimentsStateLine({ runs: [[]], more: false, filtered: false }), "The one experiment, with 0 runs.");
  assert.equal(experimentsStateLine({ runs: [], more: false, filtered: true }), "No experiment matches your phase.");
});

test("Research Memory: the records it lists, by kind, most first, each kind in words", () => {
  const kinds = [...many(60, "claim"), ...many(28, "source"), ...many(9, "hypothesis"), ...many(2, "novelty"), "survey"];
  assert.equal(memoryStateLine({ kinds, more: true, filtered: false }), "The 100 newest records: 60 claims, 28 sources, 9 hypotheses, 2 novelty assessments, 1 survey.");
  assert.equal(memoryStateLine({ kinds: [], more: false, filtered: false }), "No research records yet.");
});

test("Compute, Run history, Environment and Skills: each page's state in one line", () => {
  assert.equal(computeStateLine({ running: 0, destination: "This Mac", configured: 2 }), "Nothing runs now · new runs execute on This Mac · 2 backends set up.");
  assert.equal(computeStateLine({ running: 1, destination: null, configured: 1 }), "1 run running now · no destination is chosen for new runs · 1 backend set up.");
  assert.equal(runsStateLine([...many(13, "done"), "failed", "cancelled"]), "15 runs on every backend: 13 done, 1 failed, 1 cancelled.");
  assert.equal(environmentStateLine({ variables: 5, withValue: 5 }), "5 variables, each with its value stored.");
  assert.equal(environmentStateLine({ variables: 5, withValue: 3 }), "5 variables, 3 with a value stored.");
  assert.equal(skillsStateLine({ skills: 15, imported: "3 days ago" }), "15 skills in the catalog, imported 3 days ago.");
  assert.equal(skillsStateLine(null), "No skill catalog imported yet.");
});

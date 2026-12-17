// U1.3: the command palette's matching and its ids (docs/U1-3-SHELL.md §6).
import { test } from "node:test";
import assert from "node:assert/strict";
import { idTarget, rank, score } from "../src/shell/paletteRank.ts";

const hex = "0123456789abcdef0123456789abcdef";

test("a match is scored: whole, start, a word's start, inside, every word, then the hint", () => {
  assert.equal(score("Tasks", "tasks"), 100);
  assert.equal(score("Task Explorer", "task"), 80);
  assert.equal(score("Agent Control Center", "control"), 60);
  assert.equal(score("Research Memory", "emor"), 40);
  assert.equal(score("Providers & Spending", "spending providers"), 30);
  assert.equal(score("Compute", "system", "System"), 10);
  assert.equal(score("Compute", "zzz", "System"), 0);
});

test("rank keeps the matches, best first, the given order among equals", () => {
  const items = [{ key: "a", label: "Research Memory" }, { key: "b", label: "Experiments" }, { key: "c", label: "Research pane" }];
  assert.deepEqual(rank(items, "research").map((i) => i.key), ["a", "c"]);
  assert.deepEqual(rank(items, "exp").map((i) => i.key), ["b"]);
  assert.deepEqual(rank(items, "").map((i) => i.key), ["a", "b", "c"]);
  assert.equal(rank(items, "r", 1).length, 1);
});

test("an id typed whole opens its object; anything else isn't an id", () => {
  assert.equal(idTarget(`tk_${hex}`, []), `/tasks?open=tk_${hex}`);
  assert.equal(idTarget(` rr_${hex} `, []), `/memory?open=rr_${hex}`);
  assert.equal(idTarget(`exp_${hex}`, []), `/experiments?open=exp_${hex}`);
  assert.equal(idTarget(`proj_${hex}`, []), `/projects/proj_${hex}`);
  assert.equal(idTarget(`chat_${hex}`, [{ id: `chat_${hex}`, projectId: `proj_${hex}` }]), `/projects/proj_${hex}/chats/chat_${hex}`);
  assert.equal(idTarget(`chat_${hex}`, []), null);
  for (const notId of ["tk_123", `ap_${hex}`, `tk_${hex}x`, "tasks", ""]) assert.equal(idTarget(notId, []), null, notId);
});

// I1.8: Harness Evolution's additions (docs/I1-PLAN.md § I1.8; I1-H1, I1-H2).
import { test } from "node:test";
import assert from "node:assert/strict";
import { claimsImprovement, evidenceSummary, judgeCaveat, OUTCOME_WORDS, outcomeLine } from "../src/views/harness.ts";

test("a run's outcome: its word and why; nothing recorded says so", () => {
  assert.equal(outcomeLine({ word: "no candidate cleared", why: "the rule was applied to every candidate, and none cleared it" }), "No candidate cleared: the rule was applied to every candidate, and none cleared it");
  assert.equal(outcomeLine(undefined), "Its outcome isn't recorded");
  assert.ok(OUTCOME_WORDS.includes("demonstrated") && OUTCOME_WORDS.includes("not reproduced"));
});

test("only a demonstrated run may claim an improvement (I1-H1)", () => {
  assert.equal(claimsImprovement("The harness improved by 3 points"), true);
  assert.equal(claimsImprovement("An improvement was found"), true);
  assert.equal(claimsImprovement("It is not evidence that an AI agent learned or improved."), false, "a negation");
  assert.equal(claimsImprovement("No candidate cleared: the rule was applied to every candidate"), false);
  for (const w of OUTCOME_WORDS) assert.equal(claimsImprovement(outcomeLine({ word: w, why: "" })), false, w);
});

test("a judged run carries the same-model judge caveat, its own note first (I1-H2)", () => {
  const named = "The claim judge is Wonder, the same model as the agents it judges: its verdicts can share their blind spots.";
  assert.equal(judgeCaveat({ word: "demonstrated", why: "", judged: true, notes: ["All of its tasks come from one objective.", named] }), named);
  assert.match(judgeCaveat({ word: "inconclusive", why: "", judged: true, notes: [] }) ?? "", /same model as the agents it judges/);
  assert.equal(judgeCaveat({ word: "inconclusive", why: "" }), null, "an unjudged run has no judge to caveat");
});

test("a version's evidence in one line", () => {
  assert.equal(
    evidenceSummary({ assignments: [1, 2], chatTurns: [], quality: [1], proposals: [], runs: [1, 2, 3], adoptions: [1], spend: { meteredUsd: 1.5, reportedUsd: 0 } }),
    "2 agent turns · 0 chat turns · 1 quality record · 0 stagnation proposals · 3 Harness² runs · 1 adoption or rollback · $1.50 metered, $0.00 reported",
  );
});

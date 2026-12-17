// I1.7: the Experiment Explorer's view model (docs/I1-PLAN.md § I1.7; I1-X1, I1-X2, I1-X3).
import { test } from "node:test";
import assert from "node:assert/strict";
import { chartsOf, gridOf, hypothesesOf, lineageOf, operationToken, outcomeToken, phaseLabel, type SweepRow } from "../src/views/experiments.ts";

const row = (phase: string, arm: string, seed: number, value: number | null, why: string | null = null): SweepRow => ({ arm, seed, metric: "steps", value, censored: why !== null, why, phase });
const rows: SweepRow[] = [
  row("pilot", "small", 1, 101), row("pilot", "small", 2, 102), row("pilot", "large", 1, 81, "cut at the wall clock"), row("pilot", "large", 2, 82),
  row("confirmatory", "small", 6, 106), row("confirmatory", "large", 6, 86),
];

test("one chart per phase, never two phases in one; each point a row's own value; censored seeds apart (I1-X1, I1-X2)", () => {
  const charts = chartsOf(rows);
  assert.deepEqual(charts.map((c) => c.phase), ["pilot", "confirmatory"]);
  const pilot = charts[0];
  assert.deepEqual(pilot.arms.find((a) => a.arm === "small")!.points, [{ seed: 1, value: 101 }, { seed: 2, value: 102 }]);
  const large = pilot.arms.find((a) => a.arm === "large")!;
  assert.deepEqual(large.points, [{ seed: 2, value: 82 }], "a censored seed is never plotted");
  assert.deepEqual(large.censored, [{ seed: 1, why: "cut at the wall clock" }]);
  assert.equal(large.n, 1);
  assert.equal(pilot.arms.find((a) => a.arm === "small")!.mean, 101.5);
  const plotted = charts.flatMap((c) => c.arms.flatMap((a) => a.points.map((p) => `${c.phase}|${a.arm}|${p.seed}|${p.value}`))).sort();
  const expected = rows.filter((r) => !r.censored).map((r) => `${r.phase}|${r.arm}|${r.seed}|${r.value}`).sort();
  assert.deepEqual(plotted, expected, "every plotted value is exactly a row's");
});

test("the grid: each cell a value, a censored mark with its reason, or empty", () => {
  const g = gridOf(rows.filter((r) => r.phase === "pilot"));
  assert.deepEqual(g.arms, ["large", "small"]);
  assert.deepEqual(g.seeds, [1, 2]);
  assert.deepEqual(g.cell("small", 1), { value: 101 });
  assert.deepEqual(g.cell("large", 1), { censored: "cut at the wall clock" });
  assert.equal(g.cell("small", 9), null);
});

test("an outcome never wears an operation's token (I1-X3)", () => {
  assert.equal(outcomeToken("refuted"), "outcome-refuted");
  assert.equal(operationToken("failed"), "op-failed");
  for (const s of ["supported", "refuted", "inconclusive"]) assert.ok(outcomeToken(s).startsWith("outcome-") && !outcomeToken(s).startsWith("op-"));
  assert.equal(phaseLabel("pilot"), "Pilot (exploratory)");
  assert.equal(phaseLabel(null), "No phase recorded");
});

test("lineage in its order; a result's hypotheses", () => {
  assert.deepEqual(lineageOf([{ kind: "result" }, { kind: "hypothesis" }, { kind: "pilot" }, { kind: "design" }]).map((x) => x.kind), ["hypothesis", "design", "pilot", "result"]);
  assert.deepEqual(hypothesesOf({ hypotheses: { rr_h: { status: "refuted", tests: [{ test: "primary", status: "refuted" }] } } }), [{ hypothesis: "rr_h", status: "refuted", tests: [{ test: "primary", status: "refuted" }] }]);
});

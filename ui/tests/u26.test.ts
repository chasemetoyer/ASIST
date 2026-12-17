// U2.6: Research's workflow, Experiments' run charts and Settings' line of state
// (docs/U2-6-RESEARCH-EXPERIMENTS-SETTINGS.md §2–§4), checked without a browser.
import { test } from "node:test";
import assert from "node:assert/strict";
import { firstStepAt, R3_LOOPS, R3_WHO, workflowOf } from "../src/views/workflow.ts";
import { R3_STAGES } from "../src/research.ts";
import { lastValues, lengthWords, metricSeries, runSpans, shortRun } from "../src/views/runCharts.ts";
import { SETTINGS_SECTIONS, settingsStateLine } from "../src/views/settings.ts";

const step = (seq: number, kind: string, stage: string) => ({ seq, kind, stage, round: 1, detail: {}, at: seq });
// Your store's plan: R2's stages taken, R2 ended, continued into R3 and stopped at evidence repair.
const r2Steps = ["survey", "survey", "novelty", "hypotheses", "hypotheses", "critique", "critique", "critique", "revision", "contribution", "contribution", "design", "design-review", "design-revision", "design-rereview"].map((s, i) => step(i + 1, "stage", s));
const continued = {
  plan: {},
  status: { state: "continued", stage: "r3-repair", started: true, stopped: { stage: "r3-repair", diagnosis: "held claims", held: null, at: 1 } },
  card: null,
  steps: [...r2Steps, step(16, "asked", "choice"), step(17, "chosen", "choice"), step(18, "ended", "ended"), step(19, "continued", "r3-repair"), step(20, "stage", "r3-repair"), step(21, "stopped", "r3-repair")],
};

test("the workflow of your plan: R2 as one done stage, evidence repair stopped and current, the rest to come", () => {
  const { stages, where } = workflowOf(continued as never);
  assert.equal(stages.length, 1 + R3_STAGES.length);
  assert.deepEqual([stages[0].id, stages[0].status], ["r2", "done"]);
  assert.deepEqual([stages[1].id, stages[1].statusLabel, stages[1].current], ["r3-repair", "stopped", true]);
  assert.ok(stages.slice(2).every((s) => s.planned && s.statusLabel === "to come" && !s.current));
  assert.equal(where, "Evidence repair, stopped · stage 2 of 13");
});

test("each stage's steps: R2's node counts all of R2's (its choice and its end too); a stage links to its first", () => {
  const { stages } = workflowOf(continued as never);
  assert.equal(stages[0].steps, 18);
  assert.equal(stages[1].steps, 3);
  assert.equal(stages[2].steps, 0);
  assert.equal(firstStepAt(continued as never, "r2"), 1);
  assert.equal(firstStepAt(continued as never, "r3-repair"), 19);
  assert.equal(firstStepAt(continued as never, "r3-pilot"), null);
});

test("who works each of R3's stages, and its loops beside the stages that decide them, as the server's limits", () => {
  assert.deepEqual(Object.keys(R3_WHO), R3_STAGES.map((s) => s.id));
  const { stages } = workflowOf(continued as never);
  assert.equal(stages.find((s) => s.id === "r3-design-approval")!.who, "you");
  assert.match(R3_LOOPS["r3-code-review"], /at most 2 times/);
  assert.match(R3_LOOPS["r3-design-review"], /at most 3 rounds/);
  assert.match(R3_LOOPS["r3-decision"], /at most once/);
  assert.deepEqual(stages.filter((s) => s.loop).map((s) => s.id), ["r3-code-review", "r3-design-review", "r3-decision"]);
});

test("an ended plan: no stage current, its words count the stages it took", () => {
  const ended = { plan: {}, status: { state: "ended", outcome: "reviewed-design" }, card: null, steps: r2Steps };
  const { stages, where } = workflowOf(ended as never);
  assert.ok(stages.every((s) => !s.current));
  assert.match(where, /^\d+ of \d+ stages done$/);
});

const run = (id: string, startedAt: number, finishedAt: number | null, metrics: Record<string, unknown> = {}, status = "done") => ({ id, status, startedAt, finishedAt, metrics });

test("the runs over time: each run's span, to now while it runs; none for a single run", () => {
  const now = 10_000;
  const s = runSpans([run("run_a", 1_000, 4_000), run("run_b", 5_000, null, {}, "running")], now)!;
  assert.deepEqual(s.spans.map((x) => [x.from, x.to, x.running]), [[1_000, 4_000, false], [5_000, now, true]]);
  assert.deepEqual([s.lo, s.hi], [1_000, now]);
  assert.equal(runSpans([run("run_a", 1, 2)], now), null);
  assert.deepEqual(["45 s", "3 min", "2.5 h", "4 d"], [45_000, 180_000, 9_000_000, 345_600_000].map(lengthWords));
});

test("the metrics' series: a line per run that has it, its values in the order logged; non-numbers left out and counted", () => {
  const runs = [run("run_aaaaaaaaaaaa1", 0, 1, { loss: 0.2, series: { loss: Array.from({ length: 18 }, (_, i) => 1 / (i + 1)) } }), run("run_bbbbbbbbbbbb2", 0, 1, { loss: 0.5, series: { loss: [0.9, "x", 0.5] } }), run("run_c", 0, 1, {})];
  const m = metricSeries(runs);
  assert.deepEqual(m.map((x) => x.metric), ["loss"]);
  assert.deepEqual(m[0].series.map((x) => [x.name, x.points.length]), [[shortRun("run_aaaaaaaaaaaa1"), 18], [shortRun("run_bbbbbbbbbbbb2"), 2]]);
  assert.deepEqual(m[0].series[1].points, [{ x: 1, y: 0.9 }, { x: 3, y: 0.5 }]);
  assert.equal(m[0].skipped, 1);
  assert.deepEqual(lastValues(runs).map((l) => [l.run, l.values]), [["run_aaaaaaaaaaaa1", [{ name: "loss", value: 0.2 }]], ["run_bbbbbbbbbbbb2", [{ name: "loss", value: 0.5 }]]]);
});

test("Settings' line of state: your appearance, the harnesses available, the claim judge in its card's words", () => {
  assert.equal(
    settingsStateLine({ theme: "light", density: "compact", textScale: 90, reduceMotion: false, harnesses: { available: 4, all: 4 }, judge: false }),
    "The light theme, compact rows, text at 90% · 4 of 4 harnesses available · the claim judge: no calibration holds, so its verdicts don't count.",
  );
  assert.equal(settingsStateLine({ theme: "system", density: "comfortable", textScale: 130, reduceMotion: true, harnesses: null, judge: true }), "Your system's theme, comfortable rows, text at 130%, motion reduced · the claim judge: a calibration holds, so its verdicts count.");
  assert.deepEqual(SETTINGS_SECTIONS.map((s) => s.label), ["Appearance", "Rail", "Agents", "Research", "Storage", "About"]);
});

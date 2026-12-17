// U2.1: the Overview's rules (docs/U2-1-OVERVIEW.md §2), checked without a browser: the plan's stage lists
// against the server's own, the workflow strip, the two new needs-you items, each agent's status, the state
// line, a continuation's days left, an objective's claim counts, and the latest results in words.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { R2_STAGES, R3_STAGES, planStrip, type PlanView } from "../src/research.ts";
import { labelBoxes } from "../src/components/stripLabels.ts";
import { needsYou } from "../src/views/control.ts";
import { agentCounts, agentStatus, claimCounts, daysLeft, objectiveState, orderAgents, planSummary, renewalDue, resultWords, runtimeWords, stateLine } from "../src/views/overview.ts";

/** A Rust `STAGES` array's ids, in order, read from the server's source. */
function serverStages(file: string): string[] {
  const src = readFileSync(new URL(`../../src/engine/${file}`, import.meta.url), "utf8");
  const block = src.slice(src.indexOf("STAGES: &[(&str, &str, &str, &str)] = &["));
  return [...block.slice(0, block.indexOf("];")).matchAll(/\(\s*"([a-z0-9-]+)",/g)].map((m) => m[1]);
}

test("the strip's stage lists are the server's, in its order (your choice of question is the UI's own, between novelty and hypotheses)", () => {
  assert.deepEqual(R2_STAGES.map((s) => s.id).filter((id) => id !== "choice"), serverStages("research_plan.rs"));
  assert.deepEqual(R3_STAGES.map((s) => s.id), serverStages("r3_plan.rs"));
  assert.equal(R2_STAGES.findIndex((s) => s.id === "choice"), R2_STAGES.findIndex((s) => s.id === "novelty") + 1);
});

const step = (stage: string, kind = "stage") => ({ seq: 1, kind, stage, round: 1, detail: {}, at: 0 });
const plan = (status: PlanView["status"], steps: ReturnType<typeof step>[] = []): PlanView => ({ plan: {}, status, card: null, steps });
const states = (p: PlanView) => planStrip(p).map((n) => `${n.id}:${n.statusLabel}`);

test("a plan continued into R3 and stopped: R2 as one finished group, the stage it stopped at, the rest to come", () => {
  const strip = planStrip(plan({ state: "continued", stage: "r3-repair", started: true, stopped: { stage: "r3-repair", diagnosis: "x", held: null, at: 0 } }));
  assert.equal(strip[0].id, "r2");
  assert.equal(strip[0].status, "done");
  assert.deepEqual(strip.slice(1, 3).map((n) => [n.id, n.status, n.statusLabel, n.planned]), [["r3-repair", "blocked", "stopped", false], ["r3-implementation", "queued", "to come", true]]);
  assert.equal(strip.length, 1 + R3_STAGES.length);
});

test("a plan working in R3: the stages before done, its stage working; before it starts, starting", () => {
  assert.deepEqual(states(plan({ state: "continued", stage: "r3-pilot", started: true })).slice(1, 6), ["r3-repair:done", "r3-implementation:done", "r3-code-review:done", "r3-pilot:working", "r3-design-revision:to come"]);
  assert.equal(states(plan({ state: "continued", stage: "r3-repair", started: false }))[1], "r3-repair:starting");
});

test("an R2 plan: your choice done once you chose, a conditional stage only once taken, and waiting for your choice", () => {
  const working = planStrip(plan({ state: "working", stage: "hypotheses" }, [step("survey"), step("novelty"), step("novelty", "chosen")]));
  assert.deepEqual(working.slice(0, 5).map((n) => `${n.id}:${n.statusLabel}`), ["survey:done", "novelty:done", "choice:done", "hypotheses:working", "critique:to come"]);
  assert.equal(working.some((n) => n.id === "novelty-revision"), false);
  const revised = planStrip(plan({ state: "working", stage: "design" }, [step("novelty-revision")]));
  assert.equal(revised.some((n) => n.id === "novelty-revision"), true);
  assert.equal(states(plan({ state: "waiting-for-your-choice" }))[2], "choice:waits for you");
  assert.equal(states(plan({ state: "stopped", stage: "critique" })).find((x) => x.startsWith("critique")), "critique:stopped");
});

test("a plan that ended early: the stages it took done, the rest never reached, not done", () => {
  const strip = planStrip(plan({ state: "ended", outcome: "no-question-chosen" }, [step("survey"), step("novelty")]));
  assert.deepEqual(strip.slice(0, 4).map((n) => `${n.id}:${n.statusLabel}`), ["survey:done", "novelty:done", "choice:not reached", "hypotheses:not reached"]);
});

test("a stage the lists don't know: no stage is marked current, rather than a guess", () => {
  const strip = planStrip(plan({ state: "working", stage: "some-new-stage" }, [step("survey")]));
  assert.equal(strip.filter((n) => n.status !== "done" && !n.planned).length, 0);
  assert.equal(strip[0].status, "done");
});

const none = { cards: [], blocked: { count: 0, first: null }, stoppedPlans: [], proposals: [] };

test("needs you: a continued plan that stopped, which the list never reported, links to its panel", () => {
  const items = needsYou({ ...none, continuedStopped: [{ root: "tk_r", title: "Intrinsic motivation", stage: "evidence repair" }] });
  assert.deepEqual(items, [{ label: "Research plan stopped at evidence repair, for your call: Intrinsic motivation", to: "/agents?ticket=tk_r" }]);
});

test("needs you: a continuation's end, in whole days, within a day, or ended (still renewable)", () => {
  const label = (days: number) => needsYou({ ...none, expiring: [{ root: "tk_r", title: "Q", days }] })[0].label;
  assert.equal(label(12), "Its continuation ends in 12 days: ask to renew (Q)");
  assert.equal(label(1), "Its continuation ends in 1 day: ask to renew (Q)");
  assert.equal(label(0), "Its continuation ends within a day: ask to renew (Q)");
  assert.equal(label(-1), "Its continuation has ended: ask to renew (Q)");
  assert.equal(needsYou({ ...none, expiring: [{ root: "tk_r", title: "Q", days: 3 }] })[0].to, "/agents?ticket=tk_r");
});

test("a continuation's days left: whole days rounded down, less than a day is 0, past is -1", () => {
  const day = 86_400_000;
  assert.equal(daysLeft(12 * day + 5, 0), 12);
  assert.equal(daysLeft(day - 1, 0), 0);
  assert.equal(daysLeft(-1, 0), -1);
});

test("an agent's status from the tickets naming it: working first, then blocked, then waiting, else idle", () => {
  const t = { running: ["a", "b"], queued: ["c", "b"], blocked: ["b", "d"] };
  assert.equal(agentStatus("a", t).state, "working");
  assert.equal(agentStatus("b", t).state, "working");
  assert.equal(agentStatus("d", t).state, "blocked");
  assert.equal(agentStatus("c", t).state, "waiting");
  assert.equal(agentStatus("e", t).state, "idle");
  assert.equal(agentStatus("d", t).status, "blocked");
  assert.equal(agentCounts(agentStatus("b", t)), "1 ticket running · 1 blocked ticket · 1 queued");
  assert.equal(agentCounts(agentStatus("e", t)), "");
  assert.equal(runtimeWords("opencode", "v2"), "opencode, v2");
  assert.equal(runtimeWords("opencode", null), "opencode");
});

test("the agents in order: working, then blocked, then waiting, each in the profiles' order; the idle ones apart, in theirs", () => {
  const a = (id: string, state: "working" | "blocked" | "waiting" | "idle") => ({ id, state });
  const { active, idle } = orderAgents([a("p1", "idle"), a("p2", "waiting"), a("p3", "blocked"), a("p4", "working"), a("p5", "blocked"), a("p6", "idle")]);
  assert.deepEqual(active.map((x) => x.id), ["p4", "p3", "p5", "p2"]);
  assert.deepEqual(idle.map((x) => x.id), ["p1", "p6"]);
});

test("the state line: nothing running, your objective's state, what's blocked, and the metered total, labelled", () => {
  const idle = stateLine({ running: 0, slotsWorking: 0, objectives: [{ title: "Q", words: "is stopped at evidence repair", waitsOnYou: true }], blocked: 2, meteredUsd: 58.14 });
  assert.equal(idle, "Nothing is running. Your research objective is stopped at evidence repair and waits on you; 2 tickets are blocked. $58.14 metered.");
  const busy = stateLine({ running: 3, slotsWorking: 2, objectives: [{ title: "a", words: "x", waitsOnYou: false }, { title: "b", words: "y", waitsOnYou: true }], blocked: 0, meteredUsd: null });
  assert.equal(busy, "3 tickets running. 2 research objectives are active, 1 waiting on you.");
});

test("an objective's claims: the newest only, MROS's check apart from each standing, in the server's words", () => {
  const c = claimCounts([
    { kind: "claim", newest: true, verification: { status: "verified" }, standing: { standing: "supports", why: "" } },
    { kind: "claim", newest: true, verification: { status: "checked" }, standing: { standing: "overstated", why: "" } },
    { kind: "claim", newest: false, verification: { status: "verified" }, standing: { standing: "supports", why: "" } },
    { kind: "design", newest: true, verification: {}, standing: undefined },
  ]);
  assert.deepEqual(c, { claims: 2, verified: 1, standings: [{ standing: "supports", word: "supported", n: 1 }, { standing: "overstated", word: "overstated", n: 1 }], reviews: 0 });
});

test("an objective's counts: its newest reviews counted apart, and a standing's words keep MROS's name as it is", () => {
  const c = claimCounts([
    { kind: "claim", newest: true, verification: { status: "checked" }, standing: { standing: "unsupported", why: "" } },
    { kind: "review", newest: true, verification: {}, standing: undefined },
    { kind: "review", newest: false, verification: {}, standing: undefined },
  ]);
  assert.equal(c.reviews, 1);
  assert.deepEqual(c.standings, [{ standing: "unsupported", word: "unsupported by MROS's own check", n: 1 }]);
});

test("results in words: the payload's own fields, the timeline's words otherwise", () => {
  const e = (kind: string, payload: Record<string, unknown>) => ({ id: "e", seq: 1, at: 0, kind, source: "mros", payload });
  assert.equal(resultWords(e("taskbench-outcome", { status: "completed", evaluated: 12 })), "Run completed, 12 rollouts scored");
  assert.equal(resultWords(e("judge-calibrated", { passed: true, results: 9, count: 10 })), "Passed: 9 of 10 right");
  assert.equal(resultWords(e("harness-adopt", { profile: "research-critic", version: "hv_1" })), "research-critic adopted hv_1");
  assert.equal(resultWords(e("sweep-results", { written: 240, censored: 3, refused: 0 })), "240 rows written, 3 censored");
});

test("a continuation's renewal is due in Needs you only while its plan is stopped, within 14 days, and with no renewal card waiting", () => {
  const day = 86_400_000;
  const view = (state: string, stopped: boolean, days: number) => ({
    plan: { plan: {}, status: { state, stage: "r3-repair", ...(stopped ? { stopped: { stage: "r3-repair", diagnosis: "", held: null, at: 0 } } : {}) }, card: null, steps: [] },
    continuation: { expiresAt: days * day + 5 } as never,
  });
  assert.equal(renewalDue("tk_r", view("continued", true, 12), [], 0), 12);
  assert.equal(renewalDue("tk_r", view("continued", true, -2), [], 0), -1);
  assert.equal(renewalDue("tk_r", view("continued", false, 12), [], 0), null, "a working plan: the server takes no renewal");
  assert.equal(renewalDue("tk_r", view("continued", true, 20), [], 0), null, "more than 14 days left");
  assert.equal(renewalDue("tk_r", view("continued", true, 12), [{ kind: "research-continuation-renewal", subject: { objective: "tk_r" } }], 0), null, "its card already waits");
  assert.equal(renewalDue("tk_r", view("continued", true, 12), [{ kind: "research-continuation-renewal", subject: { objective: "tk_other" } }], 0), 12);
  assert.equal(renewalDue("tk_r", undefined, [], 0), null);
});

test("an objective's state in words: stopped (R2 or R3) and your choice wait on you; working doesn't; not started says so", () => {
  const o = (state: string | null) => ({ title: "Q", state });
  assert.deepEqual(objectiveState(o("continued"), { state: "continued", stage: "r3-repair", stopped: { stage: "r3-repair", diagnosis: "", held: null, at: 0 } }), { title: "Q", words: "is stopped at evidence repair", waitsOnYou: true });
  assert.deepEqual(objectiveState(o("continued"), { state: "continued", stage: "r3-pilot" }), { title: "Q", words: "is at the pilot, on your card", waitsOnYou: false });
  assert.equal(objectiveState(o("stopped"), { state: "stopped", stage: "critique" }).waitsOnYou, true);
  assert.deepEqual(objectiveState(o("waiting-for-your-choice"), { state: "waiting-for-your-choice" }), { title: "Q", words: "waits for your choice of question", waitsOnYou: true });
  assert.equal(objectiveState(o("working"), { state: "working", stage: "survey" }).waitsOnYou, false);
  assert.deepEqual(objectiveState(o(null), undefined), { title: "Q", words: "has not started", waitsOnYou: false });
});

test("the strip's labels: on each row none overlaps another, each inside the strip, the current one four slots wide and whole", () => {
  for (let n = 1; n <= 16; n++) {
    for (let current = -1; current < n; current++) {
      const boxes = labelBoxes(n, current);
      const at = `${n} stages, current ${current}`;
      for (const [i, b] of boxes.entries()) {
        assert.ok(b.left >= 0 && b.left + b.width <= n + 1e-9 && b.width > 0, `${at}: ${i} inside`);
        for (let j = i + 2; j < n; j += 2) {
          const o = boxes[j];
          if (!b.hidden && !o.hidden) assert.ok(b.left + b.width <= o.left + 1e-9, `${at}: ${i} and ${j} apart`);
        }
      }
      if (current >= 0) {
        assert.equal(boxes[current].width, Math.min(4, n), `${at}: the current label's width`);
        assert.equal(boxes[current].hidden, false, `${at}: the current label shown`);
      }
    }
  }
  // Your R3 plan stopped at evidence repair (its second node): its label moved in from the edge, the label it would touch hidden.
  const r3 = labelBoxes(13, 1);
  assert.deepEqual([r3[1].left, r3[1].width, r3[1].align], [0, 4, "start"]);
  assert.deepEqual(r3.flatMap((b, i) => (b.hidden ? [i] : [])), [3]);
  // At the implementation (its third): both labels beside it on its row hidden.
  assert.deepEqual(labelBoxes(13, 2).flatMap((b, i) => (b.hidden ? [i] : [])), [0, 4]);
});

test("a plan's line on the Overview: its state and what the judge held, the whole diagnosis one step away (your R3's, shaped)", () => {
  const held = (n: number) => `rr_${String(n).repeat(32).slice(0, 32)}, its passage supports only part of it: it is overstated, and blocks until narrowed`;
  const full = `R3, evidence repair: stopped. MROS's claim judge held 5 of its claims: ${[1, 2, 3, 4, 5].map(held).join("; ")}. Review them in the window, which moves the plan on, or resume the plan to run its stage again, revising them to what their passages support.`;
  const s = planSummary(full);
  assert.equal(s.line, "R3, evidence repair: stopped. MROS's claim judge held 5 of its claims.");
  assert.equal(s.more, full);
  assert.deepEqual(planSummary("Working: survey."), { line: "Working: survey.", more: null });
  assert.deepEqual(planSummary("R3, the pilot, on your card."), { line: "R3, the pilot, on your card.", more: null });
  assert.deepEqual(planSummary("Ended: no question chosen. Nobody chose."), { line: "Ended: no question chosen. Nobody chose.", more: null });
});

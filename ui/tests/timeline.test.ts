// I1.4: the Activity Timeline's view model (docs/I1-PLAN.md § I1.4; I1-T1, I1-T3).
import { test } from "node:test";
import assert from "node:assert/strict";
import { agentFields, awaySummary, droppedNote, factChips, laneOf, NEEDS_YOU, objectsOf, wordsOf, type Facts, type TimelineEvent } from "../src/views/timeline.ts";

const facts = (origin: string, more: Partial<Facts> = {}): Facts => ({ origin, fields: {}, verification: [], standing: "settled", authorization: null, filters: [], ...more });
const ev = (kind: string, source: string, payload: Record<string, unknown>, f?: Facts, more: Partial<TimelineEvent> = {}): TimelineEvent => ({ id: `ev_${kind}`, seq: 1, at: 0, kind, source, payload, facts: f, ...more });

test("each row's lane follows its origin; MROS's row with an agent's words says so field by field", () => {
  assert.equal(laneOf(ev("agent-message", "agent", { summary: "I read the survey" }, facts("agent"))), "reported");
  assert.equal(laneOf(ev("approval-approved", "mros", {}, facts("you"))), "mros");
  assert.equal(laneOf(ev("research-judged", "mros", {}, facts("judge"))), "mros", "the judge's verdict is MROS's record of a model's judgment");
  const search = ev("literature-query", "mros", { query: "count bonus" }, facts("mros", { fields: { query: { origin: "agent" } } }));
  assert.equal(laneOf(search), "mros");
  assert.deepEqual(agentFields(search), ["query"]);
  // A row written before I1: its facts are assigned when read, so it is labelled the same way.
  const oldBlocked = ev("ticket-status", "mros", { status: "blocked", reason: "the units are missing" }, facts("mros", { fields: { reason: { origin: "agent" } } }));
  assert.deepEqual(agentFields(oldBlocked), ["reason"]);
  assert.equal(laneOf(ev("agent-message", "agent", { summary: "x" })), "reported", "with no facts, the source decides");
});

test("a row's words", () => {
  assert.equal(wordsOf(ev("ticket-status", "mros", { status: "blocked", reason: "no data" })), "Ticket blocked: no data");
  assert.equal(wordsOf(ev("ticket-created", "mros", { title: "Read the survey" })), "Ticket “Read the survey” created");
  assert.equal(wordsOf(ev("approval-requested", "mros", { title: "Start it", maxUsd: 2.5 })), "Card asked: “Start it” (at most $2.50)");
  assert.equal(wordsOf(ev("mros-started", "mros", { runsRequeued: 1, assignmentsAdopted: 2 })), "MROS started: 1 runs re-queued, 2 turns adopted");
  assert.equal(wordsOf(ev("mros-started", "mros", {})), "MROS started, with nothing to recover");
  assert.equal(wordsOf(ev("research-judged", "mros", { kind: "support", verdict: "supports" })), "The claim judge judged its support: supports");
  assert.equal(wordsOf(ev("settings-changed", "you", { keys: "theme", droppedFields: 1 })), "Settings changed: keys theme", "an unknown kind: its name and its fields");
});

test("a row's facts in words: a judgment is never MROS's check, a card is not a verdict", () => {
  const judged = factChips(facts("judge", { verification: [{ method: "model-judgment", result: "supports", calibrated: true, accuracy: 0.902 }] }));
  assert.ok(judged.some((c) => c.label === "A model's judgment, not MROS's verification: supports (calibrated, 90.2% right)"), JSON.stringify(judged));
  assert.ok(!judged.some((c) => c.kind === "check"));
  const checked = factChips(facts("mros", { verification: [{ method: "mros-check", result: "failed", passed: false }] }));
  assert.ok(checked.some((c) => c.label === "MROS check: failed (not passed)"));
  const carded = factChips(facts("you", { authorization: { by: "your-card", approval: "appr_1" } }));
  assert.ok(carded.some((c) => c.kind === "card" && c.label === "On your card appr_1"));
  assert.ok(factChips(facts("mros", { standing: "changed-outside-mros" })).some((c) => c.label === "Changed outside MROS"));
  assert.deepEqual(factChips(undefined), [{ label: "Facts unavailable", kind: "standing" }]);
});

test("fields MROS's event rules dropped are said", () => {
  assert.equal(droppedNote(ev("r2-rechecked", "mros", { droppedFields: 2 })), "2 fields dropped by MROS's event rules");
  assert.equal(droppedNote(ev("r2-rechecked", "mros", { droppedFields: 1 })), "1 field dropped by MROS's event rules");
  assert.equal(droppedNote(ev("ticket-status", "mros", { status: "done" })), null);
});

test("the ids a row names, for its inspector", () => {
  assert.deepEqual(objectsOf(ev("ticket-status", "mros", {}, undefined, { ticketId: "tk_1", approvalId: "appr_2" })), [{ label: "Ticket", id: "tk_1" }, { label: "Card", id: "appr_2" }]);
});

test("since you were away: restarts, what needs you, and the rest by kind", () => {
  const events = [ev("mros-started", "mros", { runsRequeued: 1 }), ev("approval-requested", "mros", {}), ev("ticket-status", "mros", {}), ev("ticket-status", "mros", {})];
  const s = awaySummary(events);
  assert.equal(s.total, 4);
  assert.equal(s.restarts.length, 1);
  assert.equal(s.needsYou, 1);
  assert.deepEqual(s.byKind[0], ["ticket-status", 2]);
  assert.ok(NEEDS_YOU.includes("approval-requested") && NEEDS_YOU.includes("research-plan-stopped"));
});

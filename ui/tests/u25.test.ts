// U2.5: the Agent Control Center and Activity's timeline (docs/U2-5-CONTROL-CENTER-AND-ACTIVITY.md §2–§3),
// checked without a browser: the objectives' two groups and their words, the Control Center's line of state, an
// explanation's split, and the timeline's bins, sums, axis, filters and words; §6, the away box's starts and count.
import { test } from "node:test";
import assert from "node:assert/strict";
import { controlStateLine, endedSummary, firstSentence, objectiveGroups, statusCounts } from "../src/views/agents.ts";
import { BIN_STEPS, chartOf, chartWords, floorTo, localInput, MAX_BINS, tableRows, ticksOf } from "../src/views/activityBins.ts";
import { awayCount, startRecovery, startsLine, wordsOf, type TimelineEvent } from "../src/views/timeline.ts";

const HOUR = 3_600_000, DAY = 86_400_000;
// 2026-11-09 00:00 in New York (UTC−5, Date.getTimezoneOffset 300).
const EST = 300;
const MIDNIGHT = Date.UTC(2026, 10, 9, 5, 0);

test("the objectives in two groups: those not ended in view, the ended ones apart, each once, in the list's order", () => {
  const o = (status: string | null, i: number) => ({ status, i });
  const list = [o("blocked", 0), o("done", 1), o("running", 2), o("failed", 3), o("cancelled", 4), o("paused", 5), o("refused", 6), o("dropped", 7), o(null, 8)];
  const g = objectiveGroups(list);
  assert.deepEqual(g.open.map((x) => x.i), [0, 2, 5, 8]);
  assert.deepEqual(g.ended.map((x) => x.i), [1, 3, 4, 6, 7]);
});

test("the ended objectives' summary: how many, and how they ended, most advanced first", () => {
  const statuses = [...Array(16).fill("done"), "cancelled", "cancelled", "failed"];
  assert.equal(endedSummary(statuses), "Ended: 19 objectives (16 done, 1 failed, 2 cancelled)");
  assert.equal(endedSummary(["refused"]), "Ended: 1 objective (1 not approved)");
  assert.equal(statusCounts(["blocked", "running", "blocked"]), "1 running, 2 blocked");
});

test("the Control Center's line of state: its agents in the Overview's words, its objectives, the engine", () => {
  const idle = Array(8).fill("idle");
  assert.equal(
    controlStateLine({ agents: ["blocked", ...idle], open: ["blocked"], ended: 19, engine: { active: 0, maxWorkers: 2, queued: 0 } }),
    "9 agents: 1 blocked, 8 idle · 1 objective open (1 blocked), 19 ended · the engine: 0 of 2 slots working, none queued.",
  );
  assert.equal(controlStateLine({ agents: idle, open: [], ended: 3, engine: null }), "8 agents, all idle · no objective open, 3 ended.");
  assert.equal(
    controlStateLine({ agents: ["working", "waiting", "working"], open: ["running", "queued"], ended: 0, engine: { active: 1, maxWorkers: 1, queued: 1 } }),
    "3 agents: 2 working, 1 waiting · 2 objectives open (1 running, 1 queued) · the engine: 1 of 1 slot working, 1 queued.",
  );
  assert.equal(controlStateLine({ agents: [], open: [], ended: 0, engine: null }), "No agent profile is set up · no objective open.");
});

test("an explanation split at its first sentence: the rest one step away, none for one sentence", () => {
  assert.deepEqual(firstSentence("One. Two and three. Four."), { first: "One.", rest: "Two and three. Four." });
  assert.deepEqual(firstSentence("Just one sentence."), { first: "Just one sentence.", rest: null });
  // A full stop inside a name (version 2.1) doesn't end the sentence.
  assert.deepEqual(firstSentence("Uses v2.1 today. Then more."), { first: "Uses v2.1 today.", rest: "Then more." });
});

const ev = (at: number, source = "mros", kind = "ticket-status") => ({ at, kind, source, facts: undefined });

test("the timeline's bins: the smallest width that keeps within 60, on round local times, each event in one bin of one lane", () => {
  // 51 hours of events, the list's first page on your store: hourly bins, starting on the hour.
  const events = Array.from({ length: 200 }, (_, i) => ev(MIDNIGHT - Math.round(i * (51 * HOUR) / 199), i % 3 === 0 ? "agent" : "mros"));
  const c = chartOf(events, EST)!;
  assert.equal(c.step.unit, "events per hour");
  assert.ok(c.bins.length <= MAX_BINS);
  assert.equal(floorTo(c.bins[0].start, HOUR, EST), c.bins[0].start);
  for (const b of c.bins) assert.equal(b.end - b.start, HOUR);
  assert.equal(c.bins.reduce((s, b) => s + b.mros + b.reported, 0), 200);
  assert.equal(c.bins.reduce((s, b) => s + b.reported, 0), events.filter((e) => e.source === "agent").length);
  assert.equal(c.most, Math.max(...c.bins.map((b) => Math.max(b.mros, b.reported))));
  // A week of events: 3-hour bins (56 of them); six days and a half on your whole store: the same.
  assert.equal(chartOf([ev(MIDNIGHT), ev(MIDNIGHT + 6.9 * DAY)], EST)!.step.unit, "events per 3 hours");
  // An hour: 5-minute bins.
  assert.equal(chartOf([ev(MIDNIGHT), ev(MIDNIGHT + HOUR - 1)], EST)!.step.ms, BIN_STEPS[0].ms);
  assert.equal(chartOf([], EST), null);
});

test("an event on a bin's edge is in the bin it starts, as the filters' Since (from) and Until (before) are", () => {
  // 20 hours of events, so the bins are hourly.
  const c = chartOf([ev(MIDNIGHT), ev(MIDNIGHT + HOUR), ev(MIDNIGHT + 2 * HOUR - 1), ev(MIDNIGHT + 20 * HOUR)], EST)!;
  assert.equal(c.step.ms, HOUR);
  assert.deepEqual(c.bins.slice(0, 2).map((b) => b.mros), [1, 2]);
  assert.equal(c.bins[1].start, MIDNIGHT + HOUR);
});

test("restarts at their own times, and what needs you, counted in their bins", () => {
  const c = chartOf([ev(MIDNIGHT + 10 * 60_000, "mros", "mros-started"), ev(MIDNIGHT + 20 * 60_000, "mros", "approval-requested"), ev(MIDNIGHT + 2 * HOUR, "agent", "agent-message")], EST)!;
  assert.deepEqual(c.restarts, [MIDNIGHT + 10 * 60_000]);
  assert.equal(c.bins.reduce((s, b) => s + b.needsYou, 0), 1);
  assert.equal(c.bins.reduce((s, b) => s + b.restarts, 0), 1);
});

test("the time axis: at most the ticks asked for, on round local times, midnight marked as a day", () => {
  const t = ticksOf(MIDNIGHT - 30 * HOUR, MIDNIGHT + 21 * HOUR, EST, 8);
  assert.ok(t.length <= 9 && t.length >= 2);
  assert.ok(t.some((x) => x.at === MIDNIGHT && x.day));
  for (const x of t) assert.equal(floorTo(x.at, 6 * HOUR, EST), x.at);
});

test("a bin's edges as the Since and Until fields take them: local time, to the minute", () => {
  assert.equal(localInput(MIDNIGHT, EST), "2026-11-09T00:00");
  assert.equal(localInput(MIDNIGHT + 90 * 60_000, EST), "2026-11-09T01:30");
});

test("the table lists the bins with events, newest first", () => {
  const c = chartOf([ev(MIDNIGHT), ev(MIDNIGHT + 3 * HOUR)], EST)!;
  assert.deepEqual(tableRows(c.bins).map((b) => b.start), [MIDNIGHT + 3 * HOUR, MIDNIGHT]);
});

test("the chart's words, Activity's line of state: what the list holds, from when to when, each lane, and the marks", () => {
  const words = (o: Partial<Parameters<typeof chartWords>[0]>) => chartWords({ shown: 200, more: true, filtered: false, from: "Nov 6, 23:00", to: "Nov 9, 02:30", mros: 120, reported: 80, needsYou: 0, restarts: 0, ...o });
  assert.equal(words({}), "The 200 newest events, from Nov 6, 23:00 to Nov 9, 02:30: 120 in MROS's record, 80 reported.");
  assert.equal(words({ more: false, shown: 37, needsYou: 2, restarts: 1 }), "All 37 events, from Nov 6, 23:00 to Nov 9, 02:30: 120 in MROS's record, 80 reported; 2 needing you; 1 restart.");
  assert.equal(words({ filtered: true }), "The 200 newest events matching your filters, from Nov 6, 23:00 to Nov 9, 02:30: 120 in MROS's record, 80 reported.");
  assert.equal(words({ more: false, shown: 1, from: "Nov 9, 02:30", to: "Nov 9, 02:30", mros: 1, reported: 0 }), "The one event, at Nov 9, 02:30: 1 in MROS's record, 0 reported.");
});

// §6: the away box's starts on one line, and its count.
const quiet = { assignmentsAdopted: 0, assignmentsFinished: 0, effectsRedelivered: 0, effectsUncertain: 0, grantsFinished: 0, messagesInterrupted: 0, plans: 1, runsAdopted: 0, runsFinished: 0, runsRequeued: 0, version: "0.2.0" };
const start = (at: number, payload: Record<string, unknown> = quiet): TimelineEvent => ({ id: `ev_${at}`, seq: at, at, kind: "mros-started", source: "mros", payload });
const T = (at: number) => `t${at}`;

test("§6: a start's recovery in the words its line names, one rule for its line and the box's count", () => {
  assert.deepEqual(startRecovery(quiet), []);
  assert.equal(wordsOf(start(1)), "MROS started, with nothing to recover");
  const busy = { ...quiet, runsRequeued: 2, runsAdopted: 1, assignmentsAdopted: 3, assignmentsFinished: 4, effectsUncertain: 5 };
  assert.deepEqual(startRecovery(busy), ["2 runs re-queued", "1 adopted", "3 turns adopted", "4 turns finished", "5 effects MROS can't check"]);
  assert.equal(wordsOf(start(1, busy)), "MROS started: 2 runs re-queued, 1 adopted, 3 turns adopted, 4 turns finished, 5 effects MROS can't check");
  // A count the line doesn't name doesn't make a start recovering: the same counts, read the same way.
  assert.deepEqual(startRecovery({ ...quiet, messagesInterrupted: 1, effectsRedelivered: 2 }), []);
});

test("§6: the starts on one line: none for one start (its own line stands), then how many, how they went, and the last", () => {
  assert.equal(startsLine([], T), null);
  assert.equal(startsLine([start(5)], T), null);
  const nine = Array.from({ length: 9 }, (_, i) => start(10 + i));
  assert.equal(startsLine(nine, T), "MROS started 9 times, with nothing to recover; the last t18.");
  const mixed = [start(30), start(10, { ...quiet, runsRequeued: 2 }), start(20)];
  assert.equal(startsLine(mixed, T), "MROS started 3 times: 1 recovering work, 2 with nothing to recover; the last t30.");
  const all = [start(1, { ...quiet, assignmentsAdopted: 1 }), start(2, { ...quiet, effectsUncertain: 1 })];
  assert.equal(startsLine(all, T), "MROS started 2 times, recovering work each time; the last t2.");
});

test("§6: the away box's count: 1 event, N events, and 500 or more when the read was full", () => {
  assert.equal(awayCount(1), "1 event");
  assert.equal(awayCount(0), "0 events");
  assert.equal(awayCount(26), "26 events");
  assert.equal(awayCount(500), "500 or more events");
});

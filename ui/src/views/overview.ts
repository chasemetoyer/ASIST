// U2.1: the Overview's words and states (docs/U2-1-OVERVIEW.md §2), pure, so `node --test` checks them:
// each agent's status from the tickets naming it, a continuation's days left, the state line, and the
// latest results in words. Nothing here reads anything; every figure is an existing read's own.
import { wordsOf, type TimelineEvent } from "./timeline.ts";
import { stageName, standingWord, type PlanView, type ResearchObjectiveView, type ResearchRecord, type Standing } from "../research.ts";

/** An objective's records, counted apart by who says what: its claims, those verified by MROS's own check, each
 *  standing in the Research view's words (a claim the judge held says why: overstated, not supported, …), and
 *  its reviews. Never merged into one verdict; only each lineage's newest version counts. */
export function claimCounts(records: Pick<ResearchRecord, "kind" | "newest" | "verification" | "standing">[]): { claims: number; verified: number; standings: { standing: Standing; word: string; n: number }[]; reviews: number } {
  const claims = records.filter((r) => r.kind === "claim" && r.newest);
  const by = new Map<Standing, number>();
  for (const r of claims) if (r.standing) by.set(r.standing.standing, (by.get(r.standing.standing) ?? 0) + 1);
  const order: Standing[] = ["supports", "overstated", "requires-review", "does-not-support", "contradicts", "unsupported"];
  return {
    claims: claims.length,
    verified: claims.filter((r) => r.verification?.status === "verified").length,
    // Lower-cased at its first letter only: "unsupported by MROS's own check".
    standings: order.filter((s) => by.has(s)).map((s) => ({ standing: s, word: lowerFirst(standingWord({ standing: s, why: "" }) ?? s), n: by.get(s)! })),
    reviews: records.filter((r) => r.kind === "review" && r.newest).length,
  };
}

const lowerFirst = (w: string) => w.charAt(0).toLowerCase() + w.slice(1);

const DAY = 86_400_000;

/** Whole days left before `expiresAt`, rounded down: 0 is less than a day, negative has ended. */
export function daysLeft(expiresAt: number, now: number): number {
  const left = expiresAt - now;
  return left < 0 ? -1 : Math.floor(left / DAY);
}

/** The days left on an objective's continuation, when Needs you should say to ask for its renewal; null when
 *  not. As the Research view offers "Ask to renew": only while its continued plan is stopped (the only time the
 *  server takes a renewal, even after the continuation has ended), and not while a renewal card for it already
 *  waits (Needs you lists that card). Only within `within` days of its end. */
export function renewalDue(root: string, view: Pick<ResearchObjectiveView, "plan" | "continuation"> | undefined, pending: { kind: string; subject?: unknown }[], now: number, within = 14): number | null {
  const s = view?.plan?.status;
  const expiresAt = view?.continuation?.expiresAt;
  if (!expiresAt || !(s?.state === "continued" && s.stopped)) return null;
  if (pending.some((a) => a.kind === "research-continuation-renewal" && (a.subject as { objective?: string } | null)?.objective === root)) return null;
  const days = daysLeft(expiresAt, now);
  return days <= within ? days : null;
}

export type AgentState = "working" | "waiting" | "blocked" | "idle";

/** A profile's status, from the tickets naming it: running is working, queued is waiting, blocked is blocked,
 *  and none of them is idle. Working comes first, then blocked, then waiting; each count is kept for its line. */
export function agentStatus(profileId: string, tickets: { running: (string | null | undefined)[]; queued: (string | null | undefined)[]; blocked: (string | null | undefined)[] }): {
  state: AgentState;
  /** StateChip's status for the state's glyph. */
  status: string;
  running: number;
  queued: number;
  blocked: number;
} {
  const count = (list: (string | null | undefined)[]) => list.filter((p) => p === profileId).length;
  const running = count(tickets.running), queued = count(tickets.queued), blocked = count(tickets.blocked);
  const state: AgentState = running ? "working" : blocked ? "blocked" : queued ? "waiting" : "idle";
  const status = { working: "running", waiting: "waiting", blocked: "blocked", idle: "idle" }[state];
  return { state, status, running, queued, blocked };
}

/** An agent's ticket counts, after its state's word: running, blocked, queued; none for an idle one. */
export function agentCounts(a: { running: number; queued: number; blocked: number }): string {
  const parts: string[] = [];
  if (a.running) parts.push(`${a.running} ticket${a.running === 1 ? "" : "s"} running`);
  if (a.blocked) parts.push(`${a.blocked} blocked ticket${a.blocked === 1 ? "" : "s"}`);
  if (a.queued) parts.push(`${a.queued} queued`);
  return parts.join(" · ");
}

/** A profile's runtime and active version, as "At a glance" gave them ("runtime, version"; inventory AC-40). */
export function runtimeWords(runtime: string, version: string | null): string {
  return version ? `${runtime}, ${version}` : runtime;
}

/** The agents as the Overview lists them: each one that isn't idle on a line of its own, working first, then
 *  blocked, then waiting, each group in the profiles' order; then the idle ones, named together under their word. */
export function orderAgents<T extends { state: AgentState }>(agents: T[]): { active: T[]; idle: T[] } {
  const rank: Record<AgentState, number> = { working: 0, blocked: 1, waiting: 2, idle: 3 };
  const active = agents.filter((a) => a.state !== "idle").map((a, i) => ({ a, i })).sort((x, y) => rank[x.a.state] - rank[y.a.state] || x.i - y.i).map((x) => x.a);
  return { active, idle: agents.filter((a) => a.state === "idle") };
}

/** An objective's state, in words for the state line. */
export interface ObjectiveState { title: string; words: string; waitsOnYou: boolean }

/** An objective's state, in words for the state line, from its plan's status in its own view: where it works,
 *  where it stopped, or that it waits for your choice; one not started says so, as the Research pane does. */
export function objectiveState(o: { title: string; state?: string | null }, s: PlanView["status"] | undefined): ObjectiveState {
  if (!o.state) return { title: o.title, words: "has not started", waitsOnYou: false };
  if (!s) return { title: o.title, words: "is active", waitsOnYou: false };
  const stopped = s.state === "stopped" || (s.state === "continued" && !!s.stopped);
  const words = s.state === "continued" ? (s.stopped ? `is stopped at ${stageName(s.stopped.stage)}` : `is at ${stageName(s.stage)}`)
    : s.state === "stopped" ? `is stopped at ${stageName(s.stage)}`
    : s.state === "waiting-for-your-choice" ? "waits for your choice of question"
    : `is working on ${stageName(s.stage)}`;
  return { title: o.title, words, waitsOnYou: stopped || s.state === "waiting-for-your-choice" };
}

/** A plan's line for the Overview: its first sentence, then the next up to its first colon or stop, when there
 *  is more (a stop's diagnosis lists each held claim, with why, and what you can do). The whole line, as the
 *  Research pane gives it, is one step away: `more` (found by U2's read-only five-second test on your app). */
export function planSummary(full: string): { line: string; more: string | null } {
  const first = full.search(/\.\s+(?=[A-Z])/);
  if (first < 0) return { line: full, more: null };
  const rest = full.slice(first + 1).trim();
  const stop = rest.search(/[:.](\s|$)/);
  const line = `${full.slice(0, first + 1)} ${stop < 0 ? rest : rest.slice(0, stop)}.`;
  return line.length >= full.length ? { line: full, more: null } : { line, more: full };
}

/** The one sentence at the Overview's top, from its parts: what runs, each objective, what's blocked, and the
 *  metered total with its label. "Nothing is running" only when no ticket runs and no slot works. */
export function stateLine(p: { running: number; slotsWorking: number; objectives: ObjectiveState[]; blocked: number; meteredUsd: number | null }): string {
  const parts: string[] = [];
  const busy = p.running || p.slotsWorking;
  parts.push(busy ? `${p.running || p.slotsWorking} ticket${(p.running || p.slotsWorking) === 1 ? "" : "s"} running.` : "Nothing is running.");
  const said: string[] = [];
  if (p.objectives.length === 1) said.push(`Your research objective ${p.objectives[0].words}${p.objectives[0].waitsOnYou ? " and waits on you" : ""}`);
  else if (p.objectives.length > 1) {
    const waiting = p.objectives.filter((o) => o.waitsOnYou).length;
    said.push(`${p.objectives.length} research objectives are active${waiting ? `, ${waiting} waiting on you` : ""}`);
  }
  if (p.blocked) said.push(`${p.blocked} ticket${p.blocked === 1 ? " is" : "s are"} blocked`);
  if (said.length) parts.push(`${said.join("; ")}.`);
  if (p.meteredUsd !== null) parts.push(`$${p.meteredUsd.toFixed(2)} metered.`);
  return parts.join(" ");
}

/** The event kinds that are results (docs/EVENT-SCHEMA.md): claims recorded with their check, turns held, runs
 *  finished, sweeps' results, harness versions created, evaluated or adopted, TaskBench and refinement outcomes,
 *  and the claim judge's calibrations. */
export const RESULT_KINDS = [
  "research-recorded", "quality-recorded", "run-finished", "sweep-results", "harness-version-created", "harness-evaluation-recorded",
  "harness-adopt", "taskbench-outcome", "refinement-outcome", "judge-calibrated",
];

const s = (v: unknown) => (typeof v === "string" ? v : typeof v === "number" ? String(v) : "");

/** A result's kind as a short heading. */
export function resultKind(e: TimelineEvent): string {
  return ({
    "research-recorded": "Record", "quality-recorded": "Turn held", "run-finished": "Run finished", "sweep-results": "Sweep results",
    "harness-version-created": "Harness version", "harness-evaluation-recorded": "Harness evaluation", "harness-adopt": "Adopted",
    "taskbench-outcome": "TaskBench", "refinement-outcome": "Refinement", "judge-calibrated": "Judge calibration",
  } as Record<string, string>)[e.kind] ?? e.kind;
}

/** A result in words: the timeline's own words where it has them, else the payload's fields, never more than
 *  the server says (U1-B1). */
export function resultWords(e: TimelineEvent): string {
  const p = e.payload ?? {};
  switch (e.kind) {
    case "quality-recorded":
      return "A turn whose claims the claim judge held, recorded as a failure";
    case "sweep-results":
      return `${s(p.written) || "0"} rows written${s(p.censored) && s(p.censored) !== "0" ? `, ${s(p.censored)} censored` : ""}${s(p.refused) && s(p.refused) !== "0" ? `, ${s(p.refused)} refused` : ""}`;
    case "harness-version-created":
      return `${s(p.name) || "A version"} created${s(p.stage) ? ` (${s(p.stage)})` : ""}`;
    case "harness-evaluation-recorded":
      return `${s(p.kind) || "An"} evaluation recorded${s(p.n) ? `, n = ${s(p.n)}` : ""}`;
    case "harness-adopt":
      return `${s(p.profile) || "A profile"} adopted ${s(p.version) || "a version"}`;
    case "taskbench-outcome":
      return `Run ${s(p.status) || "ended"}${s(p.evaluated) ? `, ${s(p.evaluated)} rollouts scored` : ""}`;
    case "refinement-outcome":
      return `Run ${s(p.outcome) || "ended"}${s(p.cause) ? `: ${s(p.cause)}` : ""}`;
    case "judge-calibrated":
      return `${p.passed === true ? "Passed" : p.passed === false ? "Failed" : "Ran"}${s(p.results) && s(p.count) ? `: ${s(p.results)} of ${s(p.count)} right` : ""}`;
    default:
      return wordsOf(e);
  }
}

/** Whose word a result is, as its source says: MROS's own record, an agent's report, or yours. */
export function sourceWords(source: string): string {
  return ({ mros: "MROS's record", agent: "an agent's report", you: "your action" } as Record<string, string>)[source] ?? source;
}

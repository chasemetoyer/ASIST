// I1.4: the Activity Timeline's view model (docs/I1-PLAN.md § I1.4). Pure, so `node --test` checks
// the words, lanes, facts and the "since you were away" summary a row is given.

/** Each statement's facts, as the event log returns them (EVENT-SCHEMA § Facts). */
export interface Facts {
  origin: string;
  fields: Record<string, { origin: string }>;
  verification: { method: string; result?: unknown; passed?: boolean; calibrated?: boolean; accuracy?: number | null }[];
  standing: string;
  authorization: { by: string; approval?: string } | null;
  filters: string[];
}

export interface TimelineEvent {
  id: string;
  seq: number;
  at: number;
  kind: string;
  source: string;
  payload: Record<string, unknown>;
  error?: string | null;
  ticketId?: string | null;
  assignmentId?: string | null;
  runId?: string | null;
  approvalId?: string | null;
  harnessVersionId?: string | null;
  correlationId?: string | null;
  projectId?: string | null;
  experimentId?: string | null;
  facts?: Facts;
}

/** The two lanes: MROS's own record (observed, verified, approved), and what was reported. */
export type Lane = "mros" | "reported";

export const LANES: { id: Lane; title: string; detail: string }[] = [
  { id: "mros", title: "MROS's record", detail: "observed, verified or approved: MROS's own, yours, or the claim judge's" },
  { id: "reported", title: "Reported", detail: "an agent's or a provider's own words" },
];

export function laneOf(e: TimelineEvent): Lane {
  const origin = e.facts?.origin ?? (e.source === "agent" ? "agent" : "mros");
  return origin === "agent" || origin === "provider" ? "reported" : "mros";
}

/** A row of MROS's that carries an agent's words: which of its fields. */
export function agentFields(e: TimelineEvent): string[] {
  return Object.entries(e.facts?.fields ?? {}).filter(([, f]) => f.origin === "agent").map(([k]) => k);
}

/** "Needs you": what waits on your decision or attention. */
export const NEEDS_YOU = ["approval-requested", "research-plan-stopped", "stagnation-detected", "effect-uncertain", "engine-notice"];

const s = (v: unknown) => (typeof v === "string" ? v : v === undefined || v === null ? "" : String(v));
const quoted = (v: unknown) => (s(v) ? `“${s(v)}”` : "");

/** A row's words, from its kind and payload. Unknown kinds read as their name, with their fields. */
/** What a start of the app recovered, in the words its line names them; none when it had nothing to recover. */
export function startRecovery(p: Record<string, unknown>): string[] {
  const n = (k: string) => (typeof p[k] === "number" ? (p[k] as number) : 0);
  return [
    n("runsRequeued") && `${n("runsRequeued")} runs re-queued`,
    n("runsAdopted") && `${n("runsAdopted")} adopted`,
    n("assignmentsAdopted") && `${n("assignmentsAdopted")} turns adopted`,
    n("assignmentsFinished") && `${n("assignmentsFinished")} turns finished`,
    n("effectsUncertain") && `${n("effectsUncertain")} effects MROS can't check`,
  ].filter((x): x is string => Boolean(x));
}

/** U2.5 §6: the away box's starts on one line when there are two or more, however many; none for one (its own
 *  line stands as it is). A start recovered work when its own line names something recovered. */
export function startsLine(starts: TimelineEvent[], time: (at: number) => string): string | null {
  if (starts.length < 2) return null;
  const recovering = starts.filter((e) => startRecovery(e.payload ?? {}).length > 0).length;
  const quiet = starts.length - recovering;
  const how = recovering === 0 ? ", with nothing to recover" : quiet === 0 ? ", recovering work each time" : `: ${recovering} recovering work, ${quiet} with nothing to recover`;
  return `MROS started ${starts.length} times${how}; the last ${time(Math.max(...starts.map((e) => e.at)))}.`;
}

/** The away box's count of events: "1 event", "26 events", and "500 or more events" when the read was full. */
export function awayCount(total: number, full = 500): string {
  return total >= full ? `${full} or more events` : `${total} event${total === 1 ? "" : "s"}`;
}

export function wordsOf(e: TimelineEvent): string {
  const p = e.payload ?? {};
  switch (e.kind) {
    case "ticket-created":
      return `Ticket ${quoted(p.title)} created`;
    case "ticket-status":
      return `Ticket ${s(p.status)}${s(p.reason) ? `: ${s(p.reason)}` : ""}`;
    case "approval-requested":
      return `Card asked: ${quoted(p.title)}${typeof p.maxUsd === "number" ? ` (at most $${p.maxUsd.toFixed(2)})` : ""}`;
    case "approval-approved":
      return "You approved a card";
    case "approval-denied":
      return "You denied a card";
    case "approval-consumed":
      return "A card was used";
    case "approval-lapsed":
      return `A card lapsed${s(p.reason) ? `: ${s(p.reason)}` : ""}`;
    case "research-recorded":
      return `Recorded a ${s(p.kind) || "record"}${p.version !== undefined ? ` (version ${s(p.version)})` : ""}`;
    case "research-judged":
      return `The claim judge judged its ${s(p.kind) || "aspect"}: ${s(p.verdict) || s(p.status)}`;
    case "research-claim-reviewed":
      return `You reviewed a claim: ${s(p.verdict)}`;
    case "literature-query":
      return `Searched the literature: ${quoted(p.query)}`;
    case "engine-notice":
      return s(p.reason) || "A notice from the engine";
    case "assignment-ended":
      return `An agent's turn ended: ${s(p.outcome)}`;
    case "mros-started": {
      const parts = startRecovery(p);
      return `MROS started${parts.length ? `: ${parts.join(", ")}` : ", with nothing to recover"}`;
    }
    case "agent-message":
      return s(p.summary) || "The agent wrote";
    case "tool-started":
      return `Started ${s(p.tool) || "a tool"}`;
    case "run-started":
      return "A run started";
    case "run-finished":
      return `A run finished${s(p.status) ? `: ${s(p.status)}` : ""}`;
    default: {
      const name = e.kind.replace(/-/g, " ");
      const shown = Object.entries(p).filter(([k, v]) => k !== "droppedFields" && (typeof v === "string" || typeof v === "number" || typeof v === "boolean")).slice(0, 3);
      return `${name[0]?.toUpperCase() ?? ""}${name.slice(1)}${shown.length ? `: ${shown.map(([k, v]) => `${k} ${s(v)}`).join(", ")}` : ""}`;
    }
  }
}

/** A row's facts, in words: who it is from, how it was checked, what remains open, and on what card. */
export function factChips(f: Facts | undefined): { label: string; kind: "origin" | "check" | "judgment" | "review" | "standing" | "card"; passed?: boolean; agent?: boolean }[] {
  if (!f) return [{ label: "Facts unavailable", kind: "standing" }];
  const origins: Record<string, string> = { mros: "MROS's record", agent: "From an agent", judge: "The claim judge's", you: "Yours", provider: "A provider's figure", mixed: "MROS's words, quoting another's", unknown: "Origin unknown" };
  const out: ReturnType<typeof factChips> = [{ label: origins[f.origin] ?? f.origin, kind: "origin" }];
  for (const v of f.verification) {
    if (v.method === "mros-check") out.push({ label: `MROS check: ${s(v.result)}${v.passed ? "" : " (not passed)"}`, kind: "check", passed: !!v.passed });
    else if (v.method === "model-judgment") out.push({ label: `A model's judgment, not MROS's verification: ${s(v.result)}${v.calibrated ? (typeof v.accuracy === "number" ? ` (calibrated, ${Math.round(v.accuracy * 1000) / 10}% right)` : " (calibrated)") : " (uncalibrated)"}`, kind: "judgment" });
    else if (v.method === "your-review") out.push({ label: `Your review: ${s(v.result)}`, kind: "review" });
    else if (v.method === "agent-review") out.push({ label: `An agent's review: ${s(v.result)}`, kind: "review", agent: true });
  }
  const standing: Record<string, string> = { open: "Open", contested: "Contested", superseded: "Superseded", "changed-outside-mros": "Changed outside MROS" };
  if (standing[f.standing]) out.push({ label: standing[f.standing], kind: "standing" });
  if (f.authorization?.by === "your-card") out.push({ label: `On your card ${f.authorization.approval ?? ""}`.trim(), kind: "card" });
  else if (f.authorization?.by === "your-action") out.push({ label: "Your action", kind: "card" });
  return out;
}

/** What MROS's event rules dropped from a row, in words; or why an older row can't tell. */
export function droppedNote(e: TimelineEvent): string | null {
  const n = e.payload?.droppedFields;
  if (typeof n === "number" && n > 0) return `${n} field${n === 1 ? "" : "s"} dropped by MROS's event rules`;
  return null;
}

/** The ids a row names, for its inspector. */
export function objectsOf(e: TimelineEvent): { label: string; id: string }[] {
  const named: [string, string | null | undefined][] = [
    ["Ticket", e.ticketId], ["Turn", e.assignmentId], ["Run", e.runId], ["Card", e.approvalId], ["Harness version", e.harnessVersionId],
    ["Objective", e.correlationId], ["Project", e.projectId], ["Experiment", e.experimentId],
  ];
  return named.filter((x): x is [string, string] => !!x[1]).map(([label, id]) => ({ label, id }));
}

/** "Since you were away": the events after the newest you've seen, summed up. */
export function awaySummary(events: TimelineEvent[]): { total: number; restarts: TimelineEvent[]; needsYou: number; byKind: [string, number][] } {
  const counts = new Map<string, number>();
  for (const e of events) counts.set(e.kind, (counts.get(e.kind) ?? 0) + 1);
  return {
    total: events.length,
    restarts: events.filter((e) => e.kind === "mros-started"),
    needsYou: events.filter((e) => NEEDS_YOU.includes(e.kind)).length,
    byKind: [...counts.entries()].sort((a, b) => b[1] - a[1] || a[0].localeCompare(b[0])),
  };
}

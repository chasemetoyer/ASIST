// The engine's tickets in words (S1), kept apart from the page so they can be tested.
import type { EngineLimits } from "./api";

const LABELS: Record<string, string> = {
  queued: "Queued", running: "Running", waiting: "Waiting", blocked: "Blocked", paused: "Paused",
  done: "Done", failed: "Failed", cancelled: "Cancelled", dropped: "Dropped", refused: "Not approved",
};

/** Statuses in which a ticket's work has ended. Only a failed one can be retried, by you. */
export const FINAL = ["done", "failed", "cancelled", "dropped", "refused"];

export function ticketStatusLabel(status: string | null | undefined): string {
  return status ? (LABELS[status] ?? status) : "Unknown";
}

/** The `StatusDot` colour for a ticket status. */
export function ticketDot(status: string | null | undefined): string {
  switch (status) {
    case "done": case "running": case "queued": case "failed": case "cancelled": return status;
    case "blocked": return "interrupted";
    case "dropped": case "refused": return "cancelled";
    default: return "idle";
  }
}

/** "3 tickets: 2 done, 1 running", most advanced first. */
export function treeSummary(statuses: Record<string, number>): string {
  const order = ["running", "queued", "waiting", "blocked", "paused", "done", "failed", "cancelled", "dropped", "refused"];
  const rank = (status: string) => (order.includes(status) ? order.indexOf(status) : order.length);
  const total = Object.values(statuses).reduce((a, b) => a + b, 0);
  const parts = Object.entries(statuses)
    .sort(([a], [b]) => rank(a) - rank(b))
    .map(([status, n]) => `${n} ${ticketStatusLabel(status).toLowerCase()}`);
  return `${total} ticket${total === 1 ? "" : "s"}: ${parts.join(", ")}`;
}

export function limitsSummary(l: EngineLimits): string {
  return [
    `${l.maxAssignments} assignments`,
    `${l.wallClockMinutes} min of agent time (${l.assignmentMinutes} per assignment)`,
    `${l.maxWorkers} at a time`,
    `${l.maxAttempts} attempt${l.maxAttempts === 1 ? "" : "s"} per ticket`,
    `follow-ups ${l.maxDepth} deep, ${l.maxChildren} per ticket`,
    l.usd > 0 ? `metered spending up to $${l.usd.toFixed(2)}` : "no metered spending",
    `reported usage up to ${(l.reportedTokens ?? 2_000_000).toLocaleString("en-US")} tokens ($${(l.reportedUsd ?? 10).toFixed(2)} for Claude Code at API prices)`,
    // A mandate signed before agents could make experiments allows none (as MROS reads it).
    l.maxExperiments ? `up to ${l.maxExperiments} experiments by its agents, ${l.maxRuns ?? 10} runs, ${l.runMinutes ?? 30} min a run` : "no experiments by its agents",
  ].join(" · ");
}

/** What a waiting ticket waits for, from its status detail. */
export function waitingFor(detail: Record<string, unknown> | null | undefined): string | null {
  const w = detail?.waiting as { kind?: string; key?: string } | undefined;
  if (!w?.kind) return null;
  switch (w.kind) {
    case "run": return "a run it started to finish";
    case "runs": return "the first of its runs to finish";
    case "time": return "its timer";
    case "human": return "your decision";
    case "proposal": return "your approval of this follow-up";
    case "dependency": return `ticket ${w.key ?? ""} to end`;
    default: return w.kind;
  }
}

/** Which of your controls apply to a ticket in this status. */
export function controls(status: string | null | undefined): ("pause" | "resume" | "retry" | "cancel")[] {
  if (status === "failed") return ["retry"];
  if (!status || FINAL.includes(status)) return [];
  const out: ("pause" | "resume" | "retry" | "cancel")[] = [];
  if (status === "paused") out.push("resume");
  else out.push("pause");
  if (status === "failed" || status === "blocked") out.push("retry");
  out.push("cancel");
  return out;
}

/** "in 3m", "in 2h": how long until a time in the future. */
export function untilTime(ms: number, now = Date.now()): string {
  const s = Math.max(0, Math.round((ms - now) / 1000));
  if (s < 60) return `in ${s}s`;
  const m = Math.round(s / 60);
  if (m < 60) return `in ${m}m`;
  return `in ${Math.round(m / 60)}h`;
}

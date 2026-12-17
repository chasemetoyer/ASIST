// U2.5: the Agent Control Center's line of state and its objectives' groups
// (docs/U2-5-CONTROL-CENTER-AND-ACTIVITY.md §2). Pure, so `node --test` checks the words.
import { FINAL, ticketStatusLabel } from "../tickets.ts";
import type { AgentState } from "./overview.ts";

/** The objectives in the Control Center's two groups: those not ended in view, the ended ones (done, failed,
 *  cancelled, dropped, not approved) apart. Each keeps the list's own order, and each objective is in one. */
export function objectiveGroups<T extends { status?: string | null }>(objectives: T[]): { open: T[]; ended: T[] } {
  const ended = (o: T) => FINAL.includes(o.status ?? "");
  return { open: objectives.filter((o) => !ended(o)), ended: objectives.filter(ended) };
}

const ORDER = ["running", "queued", "waiting", "blocked", "paused", "done", "failed", "cancelled", "dropped", "refused"];

/** Statuses counted in words, most advanced first, as a ticket's tree is: "16 done, 1 failed, 2 cancelled". */
export function statusCounts(statuses: (string | null | undefined)[]): string {
  const counts = new Map<string, number>();
  for (const s of statuses) counts.set(s ?? "", (counts.get(s ?? "") ?? 0) + 1);
  const rank = (s: string) => (ORDER.includes(s) ? ORDER.indexOf(s) : ORDER.length);
  return [...counts].sort(([a], [b]) => rank(a) - rank(b)).map(([s, n]) => `${n} ${ticketStatusLabel(s || null).toLowerCase()}`).join(", ");
}

/** The ended objectives' disclosure: "Ended: 19 objectives (16 done, 1 failed, 2 cancelled)". */
export function endedSummary(statuses: (string | null | undefined)[]): string {
  const n = statuses.length;
  return `Ended: ${n} objective${n === 1 ? "" : "s"} (${statusCounts(statuses)})`;
}

const AGENT_ORDER: AgentState[] = ["working", "blocked", "waiting", "idle"];

/** The Control Center's line of state: its agents in the Overview's words, its objectives (those open by their
 *  status, then how many ended), and the engine's slots. */
export function controlStateLine(p: {
  agents: AgentState[];
  open: (string | null | undefined)[];
  ended: number;
  engine: { active: number; maxWorkers: number; queued: number } | null;
}): string {
  const parts: string[] = [];
  const n = p.agents.length;
  if (n === 0) parts.push("No agent profile is set up");
  else {
    const counts = AGENT_ORDER.map((s) => [s, p.agents.filter((a) => a === s).length] as const).filter(([, k]) => k > 0);
    parts.push(counts.length === 1 ? `${n} agent${n === 1 ? "" : "s"}, ${n === 1 ? "" : "all "}${counts[0][0]}` : `${n} agents: ${counts.map(([s, k]) => `${k} ${s}`).join(", ")}`);
  }
  const k = p.open.length;
  const open = k ? `${k} objective${k === 1 ? "" : "s"} open (${statusCounts(p.open)})` : "no objective open";
  parts.push(p.ended ? `${open}, ${p.ended} ended` : open);
  if (p.engine) {
    const e = p.engine;
    parts.push(`the engine: ${e.active} of ${e.maxWorkers} slot${e.maxWorkers === 1 ? "" : "s"} working, ${e.queued ? `${e.queued} queued` : "none queued"}`);
  }
  return `${parts.join(" · ")}.`;
}

/** An explanation split at its first sentence: that sentence in view, the rest one step away (U2.2's rule, shared
 *  from U2.5). No rest when the text is one sentence. */
export function firstSentence(text: string): { first: string; rest: string | null } {
  const end = text.search(/\.\s+(?=[A-Z])/);
  if (end < 0) return { first: text, rest: null };
  return { first: text.slice(0, end + 1), rest: text.slice(end + 1).trim() };
}

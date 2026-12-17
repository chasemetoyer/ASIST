// I1.5: the Task Explorer's view model (docs/I1-PLAN.md § I1.5). Pure, so `node --test` checks the
// words a ticket's "why", its creator and its family are given.
import type { Facts } from "./timeline";

export interface TicketRow {
  ticket: { id: string; parentId: string | null; rootId: string; depth: number; title: string; objective: string; profileId: string | null; runtime: string; proposedBy: string; createdAt: number; [k: string]: unknown };
  verified: boolean;
  status: string | null;
  reason: string | null;
  statusAt: number | null;
  dependsOn: string[];
  facts?: Facts;
}

export interface HistoryRow {
  status: { status: string; reason: string; actor: string; at: number };
  verified: boolean;
  facts?: Facts;
}

/** Who created a ticket, in words, from its signed `proposed_by`. */
export function proposerWords(p: string): string {
  if (p === "you") return "You";
  if (p.startsWith("as_")) return `An agent's follow-up (proposed by turn ${p})`;
  if (p === "plan") return "MROS's research plan";
  return "MROS";
}

/** Who wrote a status row's reason, in words. */
export function actorWords(actor: string): string {
  return actor === "agent" ? "the agent" : actor === "you" || actor === "user" ? "you" : actor === "plan" ? "MROS's research plan" : "MROS's engine";
}

/** A ticket's "why": each status row, its reason and who wrote it, newest first; a row changed
 *  outside MROS says so, and its author can't be told. */
export function whyLines(history: HistoryRow[]): { status: string; reason: string; by: string; at: number; changed: boolean; reported: boolean }[] {
  return [...history]
    .sort((a, b) => b.status.at - a.status.at)
    .map((h) => ({
      status: h.status.status,
      reason: h.status.reason,
      by: h.verified ? actorWords(h.status.actor) : "unknown: the row was changed outside MROS",
      at: h.status.at,
      changed: !h.verified,
      reported: h.verified && h.status.actor === "agent",
    }));
}

/** Whether a ticket's title is an agent's words (it proposed the ticket). */
export function titleReported(t: TicketRow): boolean {
  return t.facts?.fields?.title?.origin === "agent";
}

/** One objective's tickets as a tree: each with its depth, children after their parent, oldest first. */
export function treeRows(tickets: TicketRow[]): { row: TicketRow; depth: number }[] {
  const byParent = new Map<string | null, TicketRow[]>();
  const ids = new Set(tickets.map((t) => t.ticket.id));
  for (const t of tickets) {
    const parent = t.ticket.parentId && ids.has(t.ticket.parentId) ? t.ticket.parentId : null;
    byParent.set(parent, [...(byParent.get(parent) ?? []), t]);
  }
  const out: { row: TicketRow; depth: number }[] = [];
  const walk = (parent: string | null, depth: number) => {
    for (const t of (byParent.get(parent) ?? []).sort((a, b) => a.ticket.createdAt - b.ticket.createdAt)) {
      out.push({ row: t, depth });
      walk(t.ticket.id, depth + 1);
    }
  };
  walk(null, 0);
  return out;
}

/** What the detail returns: each shown in its own section (I1-K1). */
export const SECTIONS: { key: string; title: string }[] = [
  { key: "ticket", title: "The ticket" },
  { key: "history", title: "Why: its status, row by row" },
  { key: "tree", title: "Its family" },
  { key: "assignments", title: "Its turns" },
  { key: "reports", title: "Reports" },
  { key: "effects", title: "Effects" },
  { key: "subscriptions", title: "What it waits for" },
  { key: "triggers", title: "Triggers" },
  { key: "mandate", title: "Its mandate" },
  { key: "extensions", title: "Extensions you approved" },
  { key: "continuation", title: "Its continuation" },
  { key: "harness", title: "Its harness" },
  { key: "events", title: "Its events" },
  { key: "workspace", title: "Its workspace" },
];

/** U2.3 (docs/U2-3-TASKS-INSPECTOR.md §3): the inspector's details, in view, in this order. Every other section
 *  is its technical record, each closed, its summary line saying what it holds. */
export const DETAIL_KEYS = ["history", "reports", "effects", "tree"];

/** U2.3: how many rows of a detail list are in view; the rest are one step away ("All N …"). */
export const DETAIL_CAP: Record<string, number> = { effects: 5, tree: 8 };

/** U2.3: a record section's summary line: a list's count, "present" for a record, "none" when empty. */
export function recordSize(v: unknown): string {
  if (v === null || v === undefined) return "none";
  if (Array.isArray(v)) return v.length === 0 ? "none" : String(v.length);
  if (typeof v === "object") return Object.keys(v as object).length === 0 ? "none" : "present";
  return String(v) === "" ? "none" : "present";
}

/** U2.3: the inspector's sections in its order: the details first, then the record, as SECTIONS orders them. */
export function inspectorOrder(): { details: typeof SECTIONS; record: typeof SECTIONS } {
  const details = DETAIL_KEYS.map((k) => SECTIONS.find((s) => s.key === k)!).filter(Boolean);
  return { details, record: SECTIONS.filter((s) => !DETAIL_KEYS.includes(s.key)) };
}

/** Fields deliberately not shown, and why (I1-K1). None today: everything the detail returns is shown. */
export const OMITTED: Record<string, string> = {};

/** The list's filters as the API takes them. */
export function listQuery(f: { status: string; profile: string; objective: string; runtime: string; q: string; since: string; until: string; sort: string }): Record<string, string> {
  const out: Record<string, string> = {};
  for (const k of ["status", "profile", "objective", "runtime", "q"] as const) if (f[k].trim()) out[k] = f[k].trim();
  if (f.since) out.since = String(new Date(f.since).getTime());
  if (f.until) out.until = String(new Date(f.until).getTime());
  if (f.sort && f.sort !== "created") out.sort = f.sort;
  return out;
}

// R1.3: a harness's recurring difficulties as proposals, and the improvement requests you draft
// from them or from one failure. Nothing here changes a harness: a proposal is a notice, and a
// draft names tasks. You make a TaskBench request from a draft (R1.4), which asks for its run's
// approval.

export type Rule = "process" | "implementation" | "stagnation" | "cost";

export interface ProposalEvidence {
  assignment?: string;
  ticket: string;
  endedAt?: number;
  cause?: string | null;
  certainty?: string | null;
  says?: string;
  cost?: number;
  done?: boolean;
  /** The R1 revision: its attempt, and the task criteria it failed (format 3). */
  attempt?: number;
  failedCriteria?: { index: number; kind: string; expects: string; detail?: string }[];
}

export interface Proposal {
  id: string;
  rule: Rule;
  key: string;
  generation: number;
  profile: string;
  harnessVersion: string;
  runtime: string;
  says: string;
  tickets: number;
  evidence: ProposalEvidence[];
  cost: { current: number; earlier: number; ratio: number; currentDone: number; earlierDone: number } | null;
  notCounted: string[];
  /** What remains uncertain (the R1 revision): never a demonstrated harness failure on its own. */
  uncertainty?: string;
  createdAt: number;
}

export interface ProposalEntry {
  proposal: Proposal | { id: string };
  status: "open" | "dismissed" | "changed outside MROS";
  dismissedAt: number | null;
  /** On a version the profile no longer runs. */
  superseded?: boolean;
}

export interface ProfileProposals {
  profile: string;
  proposals: ProposalEntry[];
  thresholds: Thresholds;
  notCounted: string[];
}

export interface DraftTask {
  assignment: string;
  ticket: string;
  attempt: number;
  outcome: string | null;
  cause: string | null;
  certainty: string | null;
  verdict: { usable: boolean; reasons: string[] };
  ticketHasChecks: boolean;
}

export interface Draft {
  id: string;
  origin: { kind: "proposal" | "assignment"; id: string };
  restsOnOneCase: boolean;
  benchmark: string;
  profile: string;
  targetVersion: string;
  targetVersionName?: string;
  profileName?: string;
  targetIsActive: boolean;
  runtime: string;
  tasks: { development: DraftTask[]; heldOut: DraftTask[]; regression: DraftTask[] };
  notUsable: DraftTask[];
  says: string;
  runnable: boolean;
  why: string;
  createdAt: number;
  error?: string;
}

export interface Thresholds {
  windowDays: number;
  minTickets: number;
  costRatio: number;
  minCompleted: number;
  stagnationAttempts: number;
}

/** The open proposals among a profile's, verified, each with whether the profile has moved on from its version. */
export function openProposals(list: ProposalEntry[]): (Proposal & { superseded: boolean })[] {
  return list.filter((p) => p.status === "open" && "rule" in p.proposal).map((p) => ({ ...(p.proposal as Proposal), superseded: !!p.superseded }));
}

/** Whether MROS drafts from a proposal: not a cost one, which rests on completed tickets of different objectives. */
export function draftable(p: Proposal): boolean {
  return p.rule !== "cost";
}

export function ruleLabel(rule: Rule): string {
  return { process: "Recurring process failures", implementation: "The same implementation error", stagnation: "Demonstrated stagnation", cost: "Cost per completed ticket" }[rule] ?? rule;
}

/** A turn of a proposal's evidence in a line: its ticket and attempt, its cause, and the criteria
 * it failed, each with what it expects. */
export function evidenceLine(e: ProposalEvidence): string {
  if (!e.assignment) return `${e.ticket.slice(0, 16)} · $${(e.cost ?? 0).toFixed(4)}${e.done ? " · completed" : ""}`;
  const failed = (e.failedCriteria ?? []).map((c) => `criterion ${c.index + 1} failed (it expects that ${c.expects})`);
  return `${e.ticket.slice(0, 16)}${e.attempt ? `, attempt ${e.attempt}` : ""} · ${e.cause ?? "undetermined"}, ${e.certainty ?? ""}: ${e.says ?? ""}${failed.length ? ` ${failed.join("; ")}` : ""}`;
}

/** A draft's tasks in a line. */
export function draftCounts(d: Draft): string {
  const n = (k: keyof Draft["tasks"]) => d.tasks[k].length;
  const out = [`${n("development")} to develop on`, `${n("heldOut")} held out`, `${n("regression")} for regression`];
  if (d.notUsable.length > 0) out.push(`${d.notUsable.length} not usable as tasks`);
  return out.join(" · ");
}

/** Its target, and whether the profile still runs it. */
export function targetLine(d: Draft, versionName?: string): string {
  const name = versionName ?? d.targetVersionName ?? d.targetVersion.slice(0, 12);
  return d.targetIsActive ? `Targets ${name}, the profile's harness when it was drafted` : `Targets ${name}, which the profile no longer ran when it was drafted (superseded)`;
}

/**
 * Whether a diagnosis can be drafted from: a difficulty a harness can address. MROS refuses the
 * others itself; this only hides the button.
 */
export function canImprove(d: { difficulty: boolean; cause: string | null; competing?: string[] }): boolean {
  if (d.cause === null && (d.competing ?? []).includes("research-outcome")) return false;
  return d.difficulty && d.cause !== "research-outcome" && d.cause !== "environmental";
}

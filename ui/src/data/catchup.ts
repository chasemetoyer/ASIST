// I1.3b: the event log is the record, the stream a doorbell (docs/I1-PLAN.md § I1.3). The page
// keeps its newest `seq`; on a ring, or on the stream's hello after a reconnect, it reads the
// events after it, and each event names the queries it changes. Pure, so `node --test` checks it.

/** An event as `GET /api/event-log` returns it (the fields the map reads). */
export interface LogEvent {
  seq: number;
  kind: string;
  ticketId?: string | null;
  assignmentId?: string | null;
  runId?: string | null;
  approvalId?: string | null;
  harnessVersionId?: string | null;
  correlationId?: string | null;
  projectId?: string | null;
  experimentId?: string | null;
  /** Its payload: a harness event names its profile there. */
  payload?: Record<string, unknown> | null;
}

export type Key = readonly unknown[];

/** How many events a catch-up reads at once; more than that missed, the page refetches everything. */
export const CATCH_UP_PAGE = 500;

/**
 * The queries an event changes: hierarchical keys, so one ticket's event invalidates that ticket,
 * not every ticket. A key invalidates every query it prefixes, so an entity's family is named
 * whole only when the event doesn't name the entity (I1-D1, as I1's gate found it: a research
 * event invalidated every objective's view). Every event changes the timeline (`["event-log"]`).
 */
export function keysFor(e: LogEvent): Key[] {
  const keys: Key[] = [["event-log"]];
  const k = e.kind;
  const add = (...more: Key[]) => keys.push(...more);
  /** One entity's key where the event names it, else its whole family. */
  const one = (family: string, id: string | null | undefined): Key => (id ? [family, id] : [family]);
  if (k.startsWith("ticket-") || k === "assignment-ended" || k === "follow-ups-proposed" || k === "engine-notice") {
    add(["tickets"], ["engine"], ["notices"]);
    if (e.ticketId) add(["ticket", e.ticketId]);
  }
  if (e.assignmentId) add(["activity", e.assignmentId], one("diagnoses", e.ticketId));
  if (k.startsWith("approval-")) add(["approvals"], ["providers"], ["usage"], ["spend"]);
  if (k.startsWith("research-") || k === "quality-recorded" || k === "objective-continued" || k === "continuation-renewed") {
    add(one("research", e.correlationId), ["research-objectives"], ["research-memory"], ["experiments-all"]);
  }
  if (k === "quality-recorded") add(one("harness-evidence", e.harnessVersionId), ["profiles"]);
  if (k.startsWith("sweep-") || k.startsWith("run-") || k === "prediction-checked") {
    add(["runs"], ["experiments"], ["experiments-all"], ["spend"], ["compute"]);
    if (e.runId) add(["sweep", e.runId]);
  }
  if (k.startsWith("experiment-")) add(["experiments"], ["experiments-all"]);
  if (k.startsWith("harness-")) {
    const profile = typeof e.payload?.profile === "string" ? e.payload.profile : null;
    // The improvement a version came from isn't named by its event: every improvement's view.
    add(["harness-versions"], ["harnesses"], ["profiles"], one("profile", profile), ["improvements"], ["improvement"]);
    if (e.harnessVersionId) add(["harness-version", e.harnessVersionId], ["harness-evidence", e.harnessVersionId]);
  }
  if (k.startsWith("stagnation-")) add(["proposals"], ["drafts"], one("harness-evidence", e.harnessVersionId));
  // U1.7: a draft is written with its event, which names its profile, so a profile's drafts need no timer.
  if (k === "improvement-drafted") add(one("drafts", typeof e.payload?.profile === "string" ? e.payload.profile : null));
  if (k.startsWith("improvement-") || k.startsWith("taskbench-") || k.startsWith("refinement-")) {
    add(["improvements"], one("improvement", k.startsWith("improvement-") ? e.correlationId : null), one("harness-evidence", e.harnessVersionId));
  }
  if (k === "budget-refused") add(["spend"], ["usage"], ["providers"]);
  if (k === "judge-calibrated") add(["judge"]);
  if (k.startsWith("literature-")) add(["literature"]);
  return keys;
}

/** What a catch-up does with the events after `last`: refetch everything, or invalidate these keys. */
export interface Plan {
  resync: boolean;
  keys: Key[];
  newest: number;
}

/**
 * The plan for `events` read after `last` (oldest first, at most `limit`). A full page means more
 * may be missing: refetch everything. A start of MROS since (`mros-started`) also refetches all.
 */
export function planCatchUp(last: number, events: LogEvent[], limit = CATCH_UP_PAGE): Plan {
  const newest = events.reduce((m, e) => Math.max(m, e.seq), last);
  if (events.length >= limit || events.some((e) => e.kind === "mros-started")) return { resync: true, keys: [], newest };
  const seen = new Set<string>();
  const keys: Key[] = [];
  for (const e of events) {
    for (const key of keysFor(e)) {
      const id = JSON.stringify(key);
      if (!seen.has(id)) {
        seen.add(id);
        keys.push(key);
      }
    }
  }
  return { resync: false, keys, newest };
}

/**
 * The queries a live message changes (the stream's messages beside the doorbell), named as
 * narrowly as the message names its entity (I1-D1).
 */
export function keysForMessage(type: string, data: Record<string, unknown> | null | undefined): Key[] {
  const id = (k: string) => (typeof data?.[k] === "string" ? (data[k] as string) : null);
  const one = (family: string, x: string | null): Key => (x ? [family, x] : [family]);
  switch (type) {
    case "chat":
    case "chat-deleted":
      return [["chats"]];
    case "project":
    case "project-deleted":
      return [["projects"]];
    case "experiment":
      return [["experiments"]];
    case "run":
      // A run's improvement isn't named by its message.
      return [["runs"], ["measure"], ["compute"], ["improvements"], ["improvement"], ["canary"]];
    case "improvement":
      return [["improvements"], one("improvement", id("id"))];
    case "env":
      return [["env"], ["compute"]];
    case "settings":
      return [["settings"]];
    case "providers":
    case "approval":
    case "model-call":
      return [["providers"], ["usage"], ["model-config"], ["measure"], ["canary"], ["improvements"], ["improvement"]];
    case "harness-version": {
      const version = id("version") ?? id("id");
      const keys: Key[] = [["improvements"], ["improvement"], ["profiles"], one("profile", id("profile")), ["harness-versions"], ["harness-diff"], ["model-config"]];
      keys.push(version ? ["harness-version", version] : ["harness-version"]);
      return keys;
    }
    case "ticket":
      return [["tickets"], one("ticket", id("id")), ["engine"]];
    case "notice":
      // A notice about a ticket changes that ticket; one about a proposal, none.
      return id("ticketId") ? [["tickets"], ["ticket", id("ticketId")!], ["engine"]] : [["tickets"], ["engine"]];
    default:
      return [];
  }
}

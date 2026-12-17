// Pure helpers for improvement requests (H4), kept apart from the page so they can be tested.
import type { ImprovementCandidate, ImprovementRequest, ImprovementSummary } from "./api";

export function statusLabel(status: ImprovementSummary["status"]): string {
  switch (status) {
    case "awaiting-approval":
      return "its run awaits your approval";
    case "approved":
      return "approved, ready to start";
    case "running":
      return "running";
    case "ended":
      return "its last run ended";
    case "cancelled":
      return "cancelled";
    default:
      return "no run asked for";
  }
}

/** What a candidate changed against the version it was built from, and whether the request allows it. */
export function verdictNote(c: Pick<ImprovementCandidate, "verdict">, editable: string[]): string {
  const v = c.verdict;
  if (v.ok === null || v.ok === undefined) return `what it changed is unknown${v.reason ? `: ${v.reason}` : ""}`;
  const roles = v.roles ?? [];
  if (roles.length === 0) return "changes nothing";
  if (v.ok) return `changes ${roles.join(", ")}: allowed`;
  return `changes ${(v.outside ?? []).join(", ")}, which this request does not allow (it allows ${editable.join(", ")})`;
}

export type TaskRole = "development" | "held-out" | "";

export function taskRole(r: Pick<ImprovementRequest, "tasks">, id: string): TaskRole {
  return r.tasks.development.includes(id) ? "development" : r.tasks.heldOut.includes(id) ? "held-out" : "";
}

/** The request with one task moved to a role, or out of both. */
export function withTaskRole<T extends Pick<ImprovementRequest, "tasks">>(r: T, id: string, role: TaskRole): T {
  const development = r.tasks.development.filter((t) => t !== id);
  const heldOut = r.tasks.heldOut.filter((t) => t !== id);
  if (role === "development") development.push(id);
  if (role === "held-out") heldOut.push(id);
  return { ...r, tasks: { development, heldOut } };
}

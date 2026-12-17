// R1.4b: a TaskBench run's results, as the improvement view shows them. Counts with their
// sample sizes, by role: what they show is for you to read, never called an improvement.

export interface TaskBenchCounts { n: number; passed: number; failed: number; unavailable: number; validReports?: number; done?: number }
export interface TaskBenchRow {
  task: string;
  /** What its rollouts are counted by (the R1 revision): its criteria, or done as production counts a turn done. */
  measure?: "criteria" | "done" | null;
  base: TaskBenchCounts;
  adopted: { arm: number; task: string; mode: string; counts: TaskBenchCounts }[];
}
export interface TaskBenchResults {
  evaluated: number;
  heldOut: number;
  repair: TaskBenchRow[];
  generalization: TaskBenchRow[];
  regression: TaskBenchRow[];
  /** R1.6d: held out though not independent of the target, kept at your request (absent before). */
  exposed?: TaskBenchRow[];
  /** The base (arm 0) and each adopted harness it evaluated. */
  arms?: TaskBenchArm[];
  skipped?: { arm: number; why: string; task?: string; mode?: string }[];
  /** The R1 revision's reproduction gate: whether any development failure reproduced under the
   * base harness, each task's rollout, and the tasks left out (absent before). */
  reproduced?: boolean;
  reproduction?: { rollout: string; task: string; reproduced: boolean; why: string | null }[];
  leftOut?: string[];
  note: string;
}
export interface TaskBenchRun {
  tasks: { improvement: string[]; heldOut: string[]; regression: string[] };
  turns: Record<string, string>;
  counts: Record<string, number>;
  adopted: boolean;
  evaluationImage?: string | null;
  results: TaskBenchResults | null;
  /** R1.6b: what its improver was seeded with (null for a run from before improvement memory). */
  memory?: import("./memory").MemorySeed | null;
}

/** An adopted harness as a run evaluated it (R1.7): the digest of the version it is, and what its catalog skills became. */
export interface TaskBenchArm {
  arm: number;
  task: string;
  mode: string;
  digest?: string | null;
  skills?: { kept: string[]; own: string[]; dropped: string[]; restored: string[] } | null;
}

/** What an adopted harness's catalog skills became (R1.7), in words; null when there is nothing to say. */
export function armSkillsLine(a: TaskBenchArm): string | null {
  const s = a.skills;
  if (!s || (s.kept.length === 0 && s.own.length === 0 && s.dropped.length === 0)) return null;
  const parts: string[] = [];
  if (s.kept.length > 0) {
    const restored = s.restored.length === 0 ? "" : ` (${s.restored.length === 1 ? "1 file" : `${s.restored.length} files`} Harness² doesn't carry restored)`;
    parts.push(`kept in full: ${s.kept.join(", ")}${restored}`);
  }
  if (s.dropped.length > 0) parts.push(`dropped: ${s.dropped.join(", ")}`);
  if (s.own.length > 0) parts.push(`its own: ${s.own.join(", ")}`);
  return `Adopted harness ${a.arm}'s skills, ${parts.join("; ")}`;
}

/** Why a run shows no results: still going, or nothing adopted it could evaluate. */
export function noResults(status: string, adopted: boolean): string {
  if (status === "queued" || status === "running") return "Its sweep and evaluation are going: its results come when it ends.";
  return adopted ? "Its sweep adopted a harness, but its evaluation wrote no results." : "No results: its sweep adopted nothing it could evaluate.";
}

/** "1 of 2 passed", and what couldn't be measured apart (never counted as failed). */
export function countsLine(c: TaskBenchCounts): string {
  const unavailable = c.unavailable > 0 ? `, ${c.unavailable} couldn't be measured` : "";
  return c.n === 0 ? "not run" : `${c.passed} of ${c.n} passed${unavailable}`;
}

export const SECTIONS: { key: "repair" | "generalization" | "regression" | "exposed"; title: string }[] = [
  { key: "repair", title: "Repair: each development task, under the harness adopted for it" },
  { key: "generalization", title: "Generalization: held-out tasks the improver never saw" },
  { key: "regression", title: "Regression: turns that went right" },
  { key: "exposed", title: "Held out though not independent of the target, kept at your request: never generalization" },
];

export function modeName(mode: string): string {
  return mode === "agg" ? "parallel" : mode === "seq" ? "sequential" : mode;
}

/** What a run without held-out tasks can show, said plainly; one whose failures didn't reproduce, too. */
export function headline(r: TaskBenchResults): string {
  if (r.reproduced === false) return "Not reproduced: no development failure reproduced under the base harness, so no improver session ran and nothing is claimed.";
  const base = `${r.evaluated} evaluation rollout(s), scored by MROS's own checks`;
  const left = (r.leftOut ?? []).length > 0 ? ` Left out, their failure not reproduced under the base harness: ${(r.leftOut ?? []).join(", ")}.` : "";
  return r.heldOut === 0 ? `${base}. With no held-out task, it shows repair only.${left}` : `${base}.${left}`;
}

/** What a row is counted by, and its valid reports apart (the R1 revision); empty before it. */
export function measureLine(row: TaskBenchRow): string {
  if (!row.measure) return "";
  const by = row.measure === "criteria" ? "counted by its criteria, whatever a rollout reported" : "counted as production counts a turn done";
  const reports = row.base.validReports === undefined ? "" : `; valid reports: the base ${row.base.validReports} of ${row.base.n}${row.adopted.map((a) => `, harness ${a.arm} ${a.counts.validReports ?? 0} of ${a.counts.n}`).join("")}`;
  return ` (${by}${reports})`;
}

// ---------- R1.4c: a request's frozen tasks, and its evaluations in the registry

/** A turn as MROS froze it into a request: its role, its prompt (its ticket's title and objective), what it failed on. */
export interface FrozenTask {
  assignment: string;
  ticket: string;
  role: "development" | "heldOut" | "regression";
  /** R1.6d: why it isn't independent of the target, when it was kept held out at your request. */
  exposed?: string;
  prompt: string;
  failure: { cause: string | null; keys: string[] } | null;
  criteria: { kind: string; index?: number }[];
  notMeasured: { kind: string; why: string }[];
}
export interface Frozen {
  version: number;
  draft: string;
  restsOnOneCase: boolean;
  tasks: Record<string, FrozenTask>;
  refused: { assignment: string; role: string; why: string }[];
}
export interface TaskBenchCountsBeside { n?: number; passed?: number; failed?: number; unavailable?: number; base?: TaskBenchCounts | null; complete?: boolean }

/** A request's groups of tasks: its roles, and (R1.6d) the held-out tasks kept though exposed. */
export type TaskGroup = FrozenTask["role"] | "exposed";

export const ROLE_LABELS: Record<TaskGroup, string> = {
  development: "Develops on",
  heldOut: "Held out (the improver never sees them)",
  regression: "Regression (turns that went right)",
  exposed: "Held out though not independent of the target, kept at your request (reported apart, never as generalization)",
};

/** A frozen task's title: its prompt's first line. */
export function titleOf(t: FrozenTask): string {
  return t.prompt.split("\n")[0]?.trim() || t.assignment;
}

/** A request's frozen tasks by role, in their order, each with its title and what it failed on. */
export function tasksByRole(frozen: Frozen, order: { development: string[]; heldOut: string[]; regression?: string[]; exposed?: string[] }): { role: TaskGroup; label: string; tasks: { assignment: string; title: string; failedOn: string | null; exposed: string | null }[] }[] {
  const roles: TaskGroup[] = ["development", "heldOut", "regression", "exposed"];
  return roles
    .map((role) => ({
      role,
      label: ROLE_LABELS[role],
      tasks: (order[role] ?? []).map((a) => frozen.tasks[a]).filter(Boolean).map((t) => ({ assignment: t.assignment, title: titleOf(t), failedOn: t.failure ? t.failure.keys.join(", ") : null, exposed: t.exposed ?? null })),
    }))
    .filter((r) => r.tasks.length > 0);
}

/** The names the improver's container knew a run's turns by (`turn-…`), as their tickets' titles. */
export function titlesByName(turns: Record<string, string> | undefined, frozen: Frozen | null | undefined): Record<string, string> {
  const out: Record<string, string> = {};
  for (const [name, assignment] of Object.entries(turns ?? {})) {
    const t = frozen?.tasks[assignment];
    if (t) out[name] = titleOf(t);
  }
  return out;
}

/** A TaskBench evaluation in words: its passes of its sample, and the base's beside it. */
export function countsBeside(c: TaskBenchCountsBeside): string {
  const n = (c.passed ?? 0) + (c.failed ?? 0) + (c.unavailable ?? 0);
  const own = countsLine({ n, passed: c.passed ?? 0, failed: c.failed ?? 0, unavailable: c.unavailable ?? 0 });
  const line = c.base ? `${own}, the base ${countsLine(c.base)}` : own;
  return c.complete === false ? `${line}, from a run stopped short (no result)` : line;
}

const SECTION_OF: Record<string, string> = { "held-out": "held out", repair: "repair", regression: "regression", exposed: "held out though not independent (never generalization)" };

/** An evaluation's line when TaskBench made it (by MROS's checks), else null. */
export function taskbenchEvaluationLine(kind: string, m: TaskBenchCountsBeside & { benchmark?: string }): string | null {
  if (m.benchmark !== "taskbench") return null;
  return `TaskBench, ${SECTION_OF[kind] ?? kind}: ${countsBeside(m)} (MROS's own checks)`;
}

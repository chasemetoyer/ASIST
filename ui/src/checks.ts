// R1.1's completion checks: what you set in an objective's mandate, which MROS runs on a ready
// report, and what it found. Each result is passed, failed, or unavailable (a check MROS
// couldn't run, which is never the agent's failure and blocks the ticket for you).

export type Check =
  | { kind: "artifact"; path: string; sha256?: string }
  | { kind: "unchanged"; paths: string[] }
  | { kind: "metric"; name: string }
  | { kind: "command"; run: string; protect?: string[]; minutes?: number }
  | { kind: "citations" | "quoted-metrics"; in?: string; atLeast?: number }
  | { kind: "rubric"; items: string[] };

export interface CheckResult {
  kind: string;
  by: string;
  result?: "passed" | "failed" | "unavailable";
  passed: boolean;
  detail?: string;
  path?: string;
  sha256?: string;
  paths?: string[];
  name?: string;
  run?: string;
  protect?: string[];
  minutes?: number;
  output?: string;
  putBack?: string[];
  value?: number;
  in?: string;
  unresolved?: string[];
  notChecked?: string[];
  /** A rubric's items, each with the judge's verdict. */
  items?: (string | { item: string; passed: boolean; reason: string })[];
}

/** The objective form's check fields. */
export interface CheckFields {
  artifact: string;
  sha256: string;
  unchanged: string;
  metric: string;
  command: string;
  protect: string;
  minutes: number;
  /** Evidence: the citations, and the run metrics quoted, in its report (or in `evidenceIn`, a file). */
  citations: boolean;
  quotedMetrics: boolean;
  evidenceIn: string;
  /** Rubric items, one a line, for a judge model to find met. */
  rubric: string;
}

export const NO_CHECKS: CheckFields = { artifact: "", sha256: "", unchanged: "", metric: "", command: "", protect: "", minutes: 10, citations: false, quotedMetrics: false, evidenceIn: "", rubric: "" };

/** Rubric items typed one a line, trimmed, blank lines left out. */
export function rubricItems(text: string): string[] {
  return text
    .split(/\r?\n/)
    .map((line) => line.trim())
    .filter((line) => line.length > 0);
}

/** Patterns typed one a line (or separated by commas), trimmed, blank ones left out. */
export function patternList(text: string): string[] {
  return text
    .split(/[\r\n,]+/)
    .map((p) => p.trim())
    .filter((p) => p.length > 0);
}

/** The checks the form's fields describe, in order: none for an empty field. */
export function checksFrom(f: CheckFields): Check[] {
  const out: Check[] = [];
  if (f.artifact.trim()) out.push(f.sha256.trim() ? { kind: "artifact", path: f.artifact.trim(), sha256: f.sha256.trim().toLowerCase() } : { kind: "artifact", path: f.artifact.trim() });
  const unchanged = patternList(f.unchanged);
  if (unchanged.length > 0) out.push({ kind: "unchanged", paths: unchanged });
  if (f.metric.trim()) out.push({ kind: "metric", name: f.metric.trim() });
  if (f.command.trim()) {
    const protect = patternList(f.protect);
    out.push({ kind: "command", run: f.command.trim(), minutes: f.minutes, ...(protect.length > 0 ? { protect } : {}) });
  }
  const where = f.evidenceIn.trim() ? { in: f.evidenceIn.trim() } : {};
  if (f.citations) out.push({ kind: "citations", ...where });
  if (f.quotedMetrics) out.push({ kind: "quoted-metrics", ...where });
  const items = rubricItems(f.rubric);
  if (items.length > 0) out.push({ kind: "rubric", items });
  return out;
}

/** What a check names, in a few words. */
export function checkLabel(c: { kind: string; path?: string; paths?: string[]; name?: string; run?: string; in?: string; items?: unknown[] }): string {
  const where = !c.in || c.in === "report" ? "its report" : `the file ${c.in}`;
  switch (c.kind) {
    case "artifact":
      return `the file ${c.path ?? ""}`;
    case "unchanged":
      return `unchanged: ${(c.paths ?? []).join(", ")}`;
    case "metric":
      return `the metric ${c.name ?? ""}`;
    case "command":
      return `the command \`${c.run ?? ""}\``;
    case "citations":
      return `the citations in ${where}`;
    case "quoted-metrics":
      return `the metrics quoted in ${where}`;
    case "rubric":
      return `the rubric (${(c.items ?? []).length} items)`;
    default:
      return `a ${c.kind} check`;
  }
}

/** A result in a line: whose check, what it names, how it came out, and why. */
export function resultLine(c: CheckResult): string {
  const whose = c.by === "mandate" ? "yours" : "the agent's own";
  const result = c.result ?? (c.passed ? "passed" : "failed");
  const said = result === "unavailable" ? "couldn't run" : result;
  return `Check (${whose}) ${checkLabel(c)}: ${said}${c.detail ? `: ${c.detail}` : ""}`;
}

/** Its colour: green passed, red failed, amber couldn't run. */
export function resultTone(c: CheckResult): "green" | "red" | "amber" {
  const result = c.result ?? (c.passed ? "passed" : "failed");
  return result === "passed" ? "green" : result === "failed" ? "red" : "amber";
}

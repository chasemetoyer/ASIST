// R1.2's diagnosis of an ended assignment, decided once by MROS from its own records (never the
// agent's words): a cause with its evidence and a certainty, or undetermined, with what would
// tell the competing causes apart. A research outcome is never a failure.

export type Cause = "research-outcome" | "implementation" | "environmental" | "insufficient-evidence" | "process";

export interface DiagnosisSignal {
  cause: Cause;
  strength: "strong" | "weak";
  says: string;
  evidence: Record<string, unknown>[];
  flag?: string | null;
}

export interface DiagnosisFinding {
  kind: "result" | "prediction-held" | "prediction-refuted";
  run: string;
  experiment: string;
  source: string;
  says: string;
}

/** The R1 revision's records (format 3), beside the cause: whether its report was valid and
 * whether it misstated the task outcome; its task criteria as MROS measured them, whatever it
 * reported; and whether its pre-registered predictions held. */
export interface ReportValidity {
  report: "valid" | "invalid" | "missing";
  kind: string | null;
  misstates: boolean;
  says: string;
}

export interface Criterion {
  index: number;
  kind: string;
  result: "passed" | "failed" | "unavailable";
  expects: string;
  detail?: string;
  output?: string;
}

export interface TaskOutcome {
  measured: boolean;
  why: string | null;
  result: "passed" | "failed" | "unavailable" | "none" | null;
  criteria: Criterion[];
  says: string;
}

export interface ScientificOutcome {
  result: "supported" | "refuted" | "inconclusive" | "none";
  says: string;
}

export interface Diagnosis {
  version?: number;
  reportValidity?: ReportValidity;
  taskOutcome?: TaskOutcome;
  scientificOutcome?: ScientificOutcome;
  difficulty: boolean;
  cause: Cause | null;
  certainty: "clear" | "likely" | "undetermined" | null;
  says: string;
  follows: string | null;
  signals: DiagnosisSignal[];
  competing: Cause[];
  tellApart: { between: Cause[]; how: string }[];
  findings: DiagnosisFinding[];
  flags: string[];
  countsTowardRecurrence: boolean;
  decidedAt: number;
}

export interface AssignmentDiagnosis {
  assignment: string;
  attempt: number;
  status: string;
  outcome: string | null;
  diagnosis: Diagnosis | null;
  /** Why there is none: one changed outside MROS no longer verifies. */
  error: string | null;
}

export interface TicketDiagnoses {
  ticket: string;
  assignments: AssignmentDiagnosis[];
}

const NAMES: Record<Cause, string> = {
  "research-outcome": "a research outcome",
  implementation: "an implementation error",
  environmental: "an environmental limit",
  "insufficient-evidence": "insufficient evidence",
  process: "a process failure",
};

export function causeName(c: Cause): string {
  return NAMES[c] ?? c;
}

/** Its colour: plain for no difficulty, a result, or evidence still to find; amber for a limit
 * or an open question; red for the agent's own failure. */
export function diagnosisTone(d: Diagnosis): "plain" | "amber" | "red" {
  if (!d.difficulty || d.cause === "research-outcome" || d.cause === "insufficient-evidence") return "plain";
  if (d.cause === "implementation" || d.cause === "process") return "red";
  return "amber";
}

/** Causes in words: "a, b or c". */
export function causeNames(list: Cause[]): string {
  const names = list.map(causeName);
  return names.length <= 1 ? (names[0] ?? "") : `${names.slice(0, -1).join(", ")} or ${names[names.length - 1]}`;
}

/** What would tell its competing causes apart, a line each. */
export function tellApartLines(d: Diagnosis): string[] {
  return d.tellApart.filter((t) => t.how).map((t) => `${causeNames(t.between)}: ${t.how}`);
}

/** Format 3's three records in lines, each apart (none for a turn that ended before them). A
 * failed criterion gets its own line: what it expects, and what MROS observed. */
export function recordLines(d: Diagnosis): string[] {
  const lines: string[] = [];
  if (d.reportValidity) lines.push(`Report: ${d.reportValidity.says}`);
  if (d.taskOutcome) {
    lines.push(`Task outcome: ${d.taskOutcome.says}`);
    for (const c of d.taskOutcome.criteria.filter((c) => c.result !== "passed")) {
      lines.push(`Criterion ${c.index + 1} ${c.result === "failed" ? "failed" : "couldn't be measured"}: it expects that ${c.expects}; MROS found: ${c.detail ?? "nothing recorded"}`);
    }
  }
  if (d.scientificOutcome) lines.push(`Scientific outcome: ${d.scientificOutcome.says}`);
  return lines;
}

/** A signal in a line, with its strength. */
export function signalLine(s: DiagnosisSignal): string {
  return `${s.says} (${s.strength === "strong" ? "strong" : "weak"} sign of ${causeName(s.cause)})`;
}

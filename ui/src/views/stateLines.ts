// U2.7: the line of state on the pages that had none (docs/U2-7-CONSISTENCY.md §2), each from the reads its page
// already makes. Pure, so `node --test` checks the words.
import { statusCounts } from "./agents.ts";

const plural = (n: number, one: string, many = `${one}s`) => `${n} ${n === 1 ? one : many}`;

/** What a paged list holds: all of it, or its newest when there are more; "matching your filters" when filtered. */
function held(p: { shown: number; more: boolean; filtered: boolean; total?: number | null }, one: string, many = `${one}s`): string {
  const which = p.more
    ? p.total ? `The ${p.shown} newest of ${plural(p.total, one, many)}` : `The ${p.shown} newest ${many}`
    : p.shown === 1 ? `The one ${one}` : `All ${p.shown} ${many}`;
  return `${which}${p.filtered ? " matching your filters" : ""}`;
}

/** Tasks: the tickets it lists, by status, most advanced first. */
export function tasksStateLine(p: { statuses: (string | null | undefined)[]; more: boolean; total: number | null; filtered: boolean }): string {
  if (p.statuses.length === 0) return p.filtered ? "No ticket matches your filters." : "No tickets yet.";
  return `${held({ shown: p.statuses.length, more: p.more, filtered: p.filtered, total: p.total }, "ticket")}: ${statusCounts(p.statuses)}.`;
}

/** Experiments: how many it lists, and their runs by status. */
export function experimentsStateLine(p: { runs: string[][]; more: boolean; filtered: boolean }): string {
  const n = p.runs.length;
  if (n === 0) return p.filtered ? "No experiment matches your phase." : "No experiments yet.";
  const all = p.runs.flat();
  return `${held({ shown: n, more: p.more, filtered: p.filtered }, "experiment")}, with ${plural(all.length, "run")}${all.length ? `: ${statusCounts(all)}` : ""}.`;
}

/** The records' kinds in words, one and many (the server's kinds: claim, source, critique, question, hypothesis,
 *  novelty, review, design, survey; any other is its own name). */
const KIND_WORDS: Record<string, [string, string]> = {
  hypothesis: ["hypothesis", "hypotheses"],
  novelty: ["novelty assessment", "novelty assessments"],
};

/** Research Memory: the records it lists, by kind, most first. */
export function memoryStateLine(p: { kinds: string[]; more: boolean; filtered: boolean }): string {
  if (p.kinds.length === 0) return p.filtered ? "No record matches your filters." : "No research records yet.";
  const counts = new Map<string, number>();
  for (const k of p.kinds) counts.set(k, (counts.get(k) ?? 0) + 1);
  const parts = [...counts].sort((a, b) => b[1] - a[1] || a[0].localeCompare(b[0])).map(([k, c]) => plural(c, KIND_WORDS[k]?.[0] ?? k, KIND_WORDS[k]?.[1] ?? `${k}s`));
  return `${held({ shown: p.kinds.length, more: p.more, filtered: p.filtered }, "record")}: ${parts.join(", ")}.`;
}

/** Compute: what runs now, and where new runs execute. */
export function computeStateLine(p: { running: number; destination: string | null; configured: number }): string {
  const now = p.running ? `${plural(p.running, "run")} running now` : "Nothing runs now";
  const where = p.destination ? `new runs execute on ${p.destination}` : "no destination is chosen for new runs";
  return `${now} · ${where} · ${plural(p.configured, "backend")} set up.`;
}

/** Run history: the runs it lists, by status. */
export function runsStateLine(statuses: string[]): string {
  return statuses.length ? `${plural(statuses.length, "run")} on every backend: ${statusCounts(statuses)}.` : "No runs yet.";
}

/** Environment: how many variables, how many with a value stored. */
export function environmentStateLine(p: { variables: number; withValue: number }): string {
  if (p.variables === 0) return "No variables yet.";
  return `${plural(p.variables, "variable")}, ${p.withValue === p.variables ? (p.variables === 1 ? "its value stored" : "each with its value stored") : `${p.withValue} with a value stored`}.`;
}

/** Skills: the catalog's skills and when it was imported, or that none is. */
export function skillsStateLine(p: { skills: number; imported: string } | null): string {
  return p ? `${plural(p.skills, "skill")} in the catalog, imported ${p.imported}.` : "No skill catalog imported yet.";
}

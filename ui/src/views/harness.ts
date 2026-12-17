// I1.8: Harness Evolution's additions, in words (docs/I1-PLAN.md § I1.8). Pure, so `node --test`
// checks each run's outcome word and that no text claims an improvement the rule didn't clear.

export interface OutcomeWord { word: string; why: string; judged?: boolean; notes?: string[] | null }

/** The taxonomy (the server decides each run's word from its records; this only shows it). */
export const OUTCOME_WORDS = ["demonstrated", "inconclusive", "not reproduced", "no candidate cleared", "incomplete", "in progress"];

/** A run's outcome, as a headline: its word, with why. */
export function outcomeLine(o: OutcomeWord | undefined): string {
  if (!o) return "Its outcome isn't recorded";
  const word = o.word[0].toUpperCase() + o.word.slice(1);
  return o.why ? `${word}: ${o.why}` : word;
}

/** Whether a text claims an improvement. Only a demonstrated run's may (I1-H1). */
export function claimsImprovement(text: string): boolean {
  return /\bimprov(ed|ement)\b/i.test(text) && !/\bnot (evidence|a demonstration)\b/i.test(text);
}

/** The same-model judge caveat, from a judged run's own notes (I1-H2), or the general one. */
export function judgeCaveat(o: OutcomeWord | undefined): string | null {
  if (!o?.judged) return null;
  const named = (o.notes ?? []).find((n) => /same model|authors' model|judge's model/i.test(n));
  return named ?? "Judged by MROS's claim judge: a model's judgment, not MROS's verification, and the judge may be the same model as the agents it judges.";
}

/** What a version's evidence holds, in words. */
export function evidenceSummary(e: { assignments: unknown[]; chatTurns: unknown[]; quality: unknown[]; proposals: unknown[]; runs: unknown[]; adoptions: unknown[]; spend: { meteredUsd: number; reportedUsd: number } }): string {
  const n = (x: unknown[], one: string, many: string) => `${x.length} ${x.length === 1 ? one : many}`;
  return [
    n(e.assignments, "agent turn", "agent turns"), n(e.chatTurns, "chat turn", "chat turns"), n(e.quality, "quality record", "quality records"),
    n(e.proposals, "stagnation proposal", "stagnation proposals"), n(e.runs, "Harness² run", "Harness² runs"), n(e.adoptions, "adoption or rollback", "adoptions and rollbacks"),
    `$${e.spend.meteredUsd.toFixed(2)} metered, $${e.spend.reportedUsd.toFixed(2)} reported`,
  ].join(" · ");
}

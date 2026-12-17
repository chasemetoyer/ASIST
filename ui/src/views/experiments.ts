// I1.7: the Experiment Explorer's view model (docs/I1-PLAN.md § I1.7). Pure, so `node --test`
// checks that a chart's points are MROS's rows exactly, that phases never share a chart, and that
// a scientific outcome never wears an operation's token.

export interface SweepRow { arm: string; seed: number; metric: string; value: number | null; censored: boolean; why: string | null; phase: string; verified?: boolean }

export interface ChartArm { arm: string; points: { seed: number; value: number }[]; mean: number | null; n: number; censored: { seed: number; why: string }[] }
export interface Chart { phase: string; metric: string; arms: ChartArm[] }

export function phaseLabel(p: string | null | undefined): string {
  if (p === "pilot") return "Pilot (exploratory)";
  if (p === "confirmatory") return "Confirmatory";
  if (p === "exploratory") return "Exploratory";
  return "No phase recorded";
}

/** One chart per phase and metric: never two phases in one (I1-X2). Each point is a row's own value
 *  (I1-X1); a censored seed is listed apart with its reason, never plotted. */
export function chartsOf(rows: SweepRow[]): Chart[] {
  const charts = new Map<string, Chart>();
  for (const r of rows) {
    const key = `${r.phase}|${r.metric}`;
    const c = charts.get(key) ?? { phase: r.phase, metric: r.metric, arms: [] };
    charts.set(key, c);
    let a = c.arms.find((x) => x.arm === r.arm);
    if (!a) {
      a = { arm: r.arm, points: [], mean: null, n: 0, censored: [] };
      c.arms.push(a);
    }
    if (r.censored || r.value === null) a.censored.push({ seed: r.seed, why: r.why ?? "censored, no reason recorded" });
    else a.points.push({ seed: r.seed, value: r.value });
  }
  for (const c of charts.values()) {
    for (const a of c.arms) {
      a.points.sort((x, y) => x.seed - y.seed);
      a.censored.sort((x, y) => x.seed - y.seed);
      a.n = a.points.length;
      a.mean = a.n ? a.points.reduce((s, p) => s + p.value, 0) / a.n : null;
    }
    c.arms.sort((x, y) => x.arm.localeCompare(y.arm));
  }
  const order = (p: string) => (p === "pilot" ? 0 : p === "confirmatory" ? 1 : 2);
  return [...charts.values()].sort((a, b) => order(a.phase) - order(b.phase) || a.metric.localeCompare(b.metric));
}

/** The sweep grid: arms × seeds, each cell its value, a censored mark with its reason, or empty. */
export function gridOf(rows: SweepRow[]): { arms: string[]; seeds: number[]; cell: (arm: string, seed: number) => { value: number } | { censored: string } | null } {
  const arms = [...new Set(rows.map((r) => r.arm))].sort();
  const seeds = [...new Set(rows.map((r) => r.seed))].sort((a, b) => a - b);
  const at = new Map(rows.map((r) => [`${r.arm}|${r.seed}`, r]));
  return {
    arms,
    seeds,
    cell: (arm, seed) => {
      const r = at.get(`${arm}|${seed}`);
      if (!r) return null;
      return r.censored || r.value === null ? { censored: r.why ?? "censored" } : { value: r.value };
    },
  };
}

/** A hypothesis's status is a scientific outcome: its own family of tokens. */
export function outcomeToken(status: string): string {
  return ["supported", "refuted", "inconclusive", "exploratory", "pre-registered"].includes(status) ? `outcome-${status}` : "outcome-unknown";
}

/** A run's status is an operation: another family. A refuted result never wears these. */
export function operationToken(status: string): string {
  return status === "failed" || status === "cancelled" ? "op-failed" : status === "done" ? "op-done" : "op-running";
}

const LINEAGE = ["hypothesis", "design", "pilot", "registration", "result", "decision"];

/** The records citing an experiment, in the lineage's order. */
export function lineageOf<T extends { kind: string }>(cited: T[]): T[] {
  const rank = (k: string) => (LINEAGE.includes(k) ? LINEAGE.indexOf(k) : LINEAGE.length);
  return [...cited].sort((a, b) => rank(a.kind) - rank(b.kind));
}

/** A result record's hypotheses, each with its status and its tests. */
export function hypothesesOf(body: { hypotheses?: Record<string, { status: string; tests?: { test: string; status: string }[] }> }): { hypothesis: string; status: string; tests: { test: string; status: string }[] }[] {
  return Object.entries(body.hypotheses ?? {}).map(([hypothesis, h]) => ({ hypothesis, status: h.status, tests: h.tests ?? [] }));
}

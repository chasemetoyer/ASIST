// U2.6: an experiment's runs as charts (docs/U2-6-RESEARCH-EXPERIMENTS-SETTINGS.md §3). Pure, so `node --test`
// checks them: each run's span on one time axis, its metrics' series, and its last values, all from the runs
// read (GET /api/experiments/{id}/runs). A series is what MROS parsed from the run's `METRIC` lines, in the order
// they were logged (src/runs.rs, parse_metric_line: `step=` isn't kept, and a series holds at most 2,000 values).

export interface RunLike { id: string; status: string; startedAt: number; finishedAt: number | null; metrics: Record<string, unknown> }

export interface Span { id: string; status: string; from: number; to: number; running: boolean }

/** A run's id, short, as the charts label it. */
export const shortRun = (id: string) => id.slice(0, 12);

/** Each run's span, from its start to its end (to now while it has none), in the runs' order, and the axis's ends.
 *  Null with fewer than two runs: the runs table says it all then. */
export function runSpans(runs: RunLike[], now: number): { spans: Span[]; lo: number; hi: number } | null {
  if (runs.length < 2) return null;
  const spans = runs.map((r) => ({ id: r.id, status: r.status, from: r.startedAt, to: Math.max(r.startedAt, r.finishedAt ?? now), running: r.finishedAt === null }));
  const lo = Math.min(...spans.map((s) => s.from));
  const hi = Math.max(...spans.map((s) => s.to));
  return { spans, lo, hi: hi > lo ? hi : lo + 1 };
}

/** A span's length in words: "45 s", "3 min", "2.5 h", "4 d". */
export function lengthWords(ms: number): string {
  const s = ms / 1000;
  if (s < 90) return `${Math.round(s)} s`;
  if (s < 5400) return `${Math.round(s / 60)} min`;
  if (s < 172_800) return `${(s / 3600).toFixed(1).replace(/\.0$/, "")} h`;
  return `${Math.round(s / 86_400)} d`;
}

/** Each metric that some run logged as a series, with one line per run that has it: its values in the order they
 *  were logged (x = 1, 2, …). A value that isn't a finite number is left out, and counted. */
export function metricSeries(runs: RunLike[]): { metric: string; series: { name: string; run: string; points: { x: number; y: number }[] }[]; skipped: number }[] {
  const out = new Map<string, { metric: string; series: { name: string; run: string; points: { x: number; y: number }[] }[]; skipped: number }>();
  for (const r of runs) {
    const series = r.metrics?.series;
    if (!series || typeof series !== "object" || Array.isArray(series)) continue;
    for (const [metric, values] of Object.entries(series as Record<string, unknown>)) {
      if (!Array.isArray(values) || values.length === 0) continue;
      const entry = out.get(metric) ?? { metric, series: [], skipped: 0 };
      const points: { x: number; y: number }[] = [];
      values.forEach((v, i) => (typeof v === "number" && Number.isFinite(v) ? points.push({ x: i + 1, y: v }) : entry.skipped++));
      if (points.length) entry.series.push({ name: shortRun(r.id), run: r.id, points });
      out.set(metric, entry);
    }
  }
  return [...out.values()].filter((m) => m.series.length > 0).sort((a, b) => a.metric.localeCompare(b.metric));
}

/** Each run's last values, the metrics MROS kept as single numbers (the newest value of each). */
export function lastValues(runs: RunLike[]): { run: string; values: { name: string; value: number }[] }[] {
  return runs.flatMap((r) => {
    const values = Object.entries(r.metrics ?? {}).filter(([k, v]) => k !== "series" && typeof v === "number" && Number.isFinite(v)).map(([name, value]) => ({ name, value: value as number }));
    return values.length ? [{ run: r.id, values }] : [];
  });
}

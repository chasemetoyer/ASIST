// I1.7: the Experiment Explorer (docs/I1-PLAN.md § I1.7): every project's experiments, each with
// its runs and their phases, its sweeps (a chart per phase, the grid, the shards, the censoring),
// its results' outcomes and its lineage. Plain styling: U1 restyles it.
import { configSeed, IdentityGlyph } from "../components/Identity";
import { StateChip } from "../components/StateChip";
import { InlineError } from "../components/InlineError";
import { FIELD, SELECT } from "../components/formClasses";
import { EmptyState, ErrorState, LoadingState } from "../components/States";
import { useOpenParam } from "../shell/openParam";
import { StateLine } from "../components/StateLine";
import { experimentsStateLine } from "./stateLines";
import { AsYouLeftIt, useRememberedFilters } from "../shell/rememberedFilters";
import type { FilterRules } from "../shell/viewPrefs";
import { DotIntervalPlot, LinePlot, SweepGrid } from "../components/Charts";
import { OutcomeTag } from "../components/OutcomeTag";
import { useEffect, useRef, useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { api, relativeTime } from "../api";
import { chartsOf, gridOf, hypothesesOf, lineageOf, operationToken, outcomeToken, phaseLabel, type SweepRow } from "./experiments";
import { lastValues, lengthWords, metricSeries, runSpans, shortRun, type RunLike } from "./runCharts";
import { ticksOf } from "./activityBins";

// Two families that never share a colour: outcomes are outcome tags (U1.2), and operations are state
// chips (U1.4), each a glyph in its state's hue beside its word in the text color.

interface ExperimentEntry {
  // The server sends the whole experiment (src/explore.rs serializes it), its command and config included.
  id: string; title: string; slug: string; command: string; config: Record<string, unknown>; project: { id: string; name: string | null }; phases: string[];
  runs: { id: string; status: string; backend: string; startedAt: number; finishedAt: number | null; phase: string | null; phaseFrom: string; sweep: { values: number; censored: number } | null }[];
  citedBy: { id: string; kind: string; version: number; rootId: string; phase: string | null }[];
}

const ANY_PHASE = { phase: "" };
// U1.6: what the phase takes, when your saved filter is read back.
const PHASE_RULES: FilterRules<typeof ANY_PHASE> = { phase: ["", "pilot", "confirmatory"] };

export default function ExperimentExplorer() {
  // U1.6: your phase, remembered; the list waits for it (`settled`).
  const remembered = useRememberedFilters("experiments", ANY_PHASE, PHASE_RULES);
  const phase = remembered.filters.phase;
  const [open, setOpen] = useState<string | null>(null);
  useOpenParam(setOpen);
  const list = useQuery({ queryKey: ["experiments-all", phase], queryFn: () => api.experimentsAll(phase ? { phase } : {}), enabled: remembered.settled });
  const experiments = (list.data?.experiments ?? []) as unknown as ExperimentEntry[];
  const listed = experiments.find((e) => e.id === open) ?? null;
  // U1.6: a link (?open=) opens its experiment even when your remembered phase leaves it off the list: it's
  // looked for among every phase's, and your phase stays as it was.
  const everyPhase = useQuery({ queryKey: ["experiments-all", ""], queryFn: () => api.experimentsAll({}), enabled: !!open && !!phase && list.isSuccess && !listed });
  const chosen = listed ?? ((everyPhase.data?.experiments ?? []) as unknown as ExperimentEntry[]).find((e) => e.id === open) ?? null;
  return (
    <div className="flex min-h-0 min-w-0 flex-1">
      <section aria-labelledby="experiments-title" className="flex min-h-0 w-[380px] shrink-0 flex-col overflow-y-auto border-e border-border px-5 pt-6">
        <h1 id="experiments-title" className="m-0 text-xl font-semibold">Experiments</h1>
        <p className="mt-1 mb-1 text-sm text-subtext">Every project's experiments. A pilot is exploratory; only a confirmatory sweep tests a registered hypothesis.</p>
        {/* U2.7: its line of state, the experiments it lists and their runs. */}
        <StateLine className="mt-0 mb-3 min-h-12">{list.data ? experimentsStateLine({ runs: experiments.map((x) => x.runs.map((r) => r.status)), more: !!list.data.next, filtered: !!phase }) : <span className="text-subtext">Reading the experiments…</span>}</StateLine>
        <label className={`${FIELD} mb-4`}>Phase
          <select value={phase} onChange={(e) => remembered.apply({ phase: e.target.value })} className={SELECT}>
            <option value="">Any</option>
            <option value="pilot">Pilot (exploratory)</option>
            <option value="confirmatory">Confirmatory</option>
          </select>
        </label>
        <AsYouLeftIt restored={remembered.restored} onClear={remembered.clear} className="-mt-2 mb-4" />
        {list.isError ? <ErrorState error={list.error} />
        : !list.data ? <LoadingState />
        : experiments.length === 0 ? <EmptyState drawing={phase ? undefined : "experiments"}>{phase ? `No experiment has a ${phaseLabel(phase).toLowerCase()} run.` : "No experiments yet."}</EmptyState>
        : (
          <ul aria-label="Experiments" className="m-0 list-none p-0">
            {experiments.map((e) => (
              <li key={e.id}>
                <button type="button" aria-pressed={open === e.id} onClick={() => setOpen(e.id)} data-experiment={e.id} className={`block w-full border-b border-l-2 border-b-border-variant ps-2 pe-1 py-1.5 text-start ${open === e.id ? "border-l-text bg-highlight" : "border-l-transparent hover:bg-surface"}`}>
                  <span className="block truncate text-sm font-medium text-text">{e.title}</span>
                  <span className="block truncate text-xs text-subtext">{e.project.name ?? e.project.id} · <span className="font-mono tabular-nums">{e.runs.length}</span> runs · {e.phases.length ? e.phases.map(phaseLabel).join(", ") : "no phase recorded"}</span>
                </button>
              </li>
            ))}
          </ul>
        )}
      </section>
      <section aria-label="The experiment" className="min-h-0 min-w-0 flex-1 overflow-y-auto px-6 pt-6">
        {chosen ? <Detail e={chosen} />
          : open && !phase && list.isSuccess ? <p role="status" className="text-sm text-subtext"><span className="font-mono">{open}</span> isn't among the {experiments.length} newest experiments this view lists, so it can't be shown here yet.</p>
          : open && phase && everyPhase.isSuccess ? <p role="status" className="text-sm text-subtext"><span className="font-mono">{open}</span> isn't among the {everyPhase.data.experiments.length} newest experiments, of any phase, so it can't be shown here yet.</p>
          : open && phase && everyPhase.isError ? <ErrorState error={everyPhase.error} />
          : <p className="text-sm text-subtext">Choose an experiment to see its runs, sweeps and results.</p>}
      </section>
    </div>
  );
}

function Token({ token, children, status }: { token: string; children: React.ReactNode; status?: string }) {
  if (token.startsWith("outcome-")) return <OutcomeTag outcome={token.slice("outcome-".length)} data-token={token}>{children}</OutcomeTag>;
  return <span data-token={token} className="text-xs"><StateChip status={status ?? ""} label={String(children)} /></span>;
}

function Detail({ e }: { e: ExperimentEntry }) {
  const root = e.citedBy[0]?.rootId;
  const results = useQuery({ queryKey: ["research-memory", "results", root ?? null], queryFn: () => api.researchMemory({ objective: root!, kind: "result", limit: "100" }), enabled: !!root });
  const sweeps = e.runs.filter((r) => r.sweep);
  // U2.6 (docs/U2-6-RESEARCH-EXPERIMENTS-SETTINGS.md §3): the runs read the Experiments pane makes, for its charts.
  const full = useQuery({ queryKey: ["runs", e.id], queryFn: () => api.runs(e.id) });
  const [marked, setMarked] = useState<string | null>(null);
  const table = useRef<HTMLTableElement>(null);
  const mark = (id: string) => {
    setMarked(id);
    requestAnimationFrame(() => table.current?.querySelector<HTMLElement>(`[data-run="${id}"]`)?.scrollIntoView({ block: "nearest" }));
  };
  return (
    <>
      {/* U1.5: its identity glyph beside its title, outside the heading so the heading's name stays its title. */}
      <div className="flex items-center gap-2">
        <IdentityGlyph seed={configSeed(e.command, e.config)} size={18} className="text-text" />
        <h2 className="m-0 text-xl font-semibold">{e.title}</h2>
      </div>
      <p className="mt-1 text-sm text-subtext"><span className="font-mono text-xs">{e.slug}</span> · {e.project.name ?? e.project.id}</p>
      {full.data && <RunsOverTime runs={full.data as RunLike[]} onRun={mark} />}
      <InlineError error={full.error} className="mt-2" />
      <h3 className="mt-5 mb-1 text-base font-semibold">Runs</h3>
      {/* An index table (Design A): hairline rows, a 13 px header, mono ids and times. No cell wraps; in a
          narrow pane the run id gives way, cut with an ellipsis (its full text stays, and in its tooltip). */}
      <table ref={table} className="w-full border-collapse text-sm whitespace-nowrap [&_td]:pe-4 [&_th]:pe-4">
        <thead><tr className="h-8 text-dense text-subtext"><th className="text-start font-normal">Run</th><th className="text-start font-normal">Status</th><th className="text-start font-normal">Phase</th><th className="text-start font-normal">Where</th><th className="text-start font-normal">Started</th></tr></thead>
        <tbody>
          {e.runs.map((r) => (
            <tr key={r.id} className={`h-8 border-t border-border-variant${marked === r.id ? " bg-highlight" : ""}`} data-run={r.id} data-marked={marked === r.id || undefined}>
              <td className="w-full max-w-0 truncate font-mono text-xs" title={r.id}>{r.id}</td>
              <td><Token token={operationToken(r.status)} status={r.status}>{r.status}</Token></td>
              <td title={`from ${r.phaseFrom}`}>{phaseLabel(r.phase)}</td>
              <td>{r.backend}</td>
              <td className="font-mono text-xs tabular-nums">{relativeTime(r.startedAt)}</td>
            </tr>
          ))}
        </tbody>
      </table>
      {full.data && <RunMetrics runs={full.data as RunLike[]} onRun={mark} />}
      {sweeps.map((r) => <Sweep key={r.id} runId={r.id} />)}
      <h3 className="mt-6 mb-1 text-base font-semibold">Results</h3>
      {!root ? <p className="m-0 text-sm text-subtext">No research record cites this experiment yet.</p>
        : results.isError ? <InlineError error={results.error} />
        : results.isLoading ? <LoadingState>Loading its results…</LoadingState>
        : (results.data?.records ?? []).length === 0 ? <p className="m-0 text-sm text-subtext">No result recorded yet.</p> : (
        <ul className="m-0 list-none p-0 text-sm">
          {(results.data?.records ?? []).map((rec) => (
            <li key={rec.id as string} className="py-1">
              <span className="text-subtext">MROS's result <span className="font-mono text-xs">{rec.id as string}</span> ({phaseLabel(rec.phase as string | null)}): </span>
              {hypothesesOf(rec.body as never).map((h) => <span key={h.hypothesis} className="me-2" data-hypothesis={h.hypothesis}>hypothesis <span className="font-mono text-xs">{h.hypothesis}</span>: <Token token={outcomeToken(h.status)}>{h.status}</Token></span>)}
            </li>
          ))}
        </ul>
      )}
      <h3 className="mt-6 mb-1 text-base font-semibold">Lineage</h3>
      {e.citedBy.length === 0 ? <p className="m-0 text-sm text-subtext">No research record cites it.</p> : (
        <ol className="m-0 ps-5 text-sm">{lineageOf(e.citedBy).map((c) => <li key={c.id}>{c.kind} <span className="font-mono text-xs">{c.id}</span> (version {c.version}{c.phase ? `, ${phaseLabel(c.phase)}` : ""})</li>)}</ol>
      )}
    </>
  );
}

const timeWords = (t: number) => new Date(t).toLocaleString([], { month: "short", day: "numeric", hour: "2-digit", minute: "2-digit" });

/** U2.6: its runs over time: each run a bar from its start to its end (to now while it runs) on one time axis,
 *  labelled by its id and by its status and length in words; a bar clicked marks its row in the runs table, its
 *  table equivalent. Only for two runs or more. */
function RunsOverTime({ runs, onRun }: { runs: RunLike[]; onRun: (id: string) => void }) {
  // Its width is its column's, measured, so it never scrolls sideways.
  const box = useRef<HTMLElement>(null);
  const [width, setWidth] = useState(560);
  const drawn = runs.length >= 2;
  useEffect(() => {
    if (!box.current) return;
    const o = new ResizeObserver(([e]) => setWidth(Math.floor(e.contentRect.width)));
    o.observe(box.current);
    return () => o.disconnect();
  }, [drawn]);
  const s = runSpans(runs, Date.now());
  if (!s) return null;
  const LABEL = 104, RIGHT = 132, ROW = 18, TOP = 6, AXIS = 22;
  const PLOT = Math.max(120, width - LABEL - RIGHT);
  const W = LABEL + PLOT + RIGHT, H = TOP + s.spans.length * ROW + AXIS;
  const sx = (t: number) => LABEL + ((t - s.lo) / (s.hi - s.lo)) * PLOT;
  const offset = new Date(s.hi).getTimezoneOffset();
  const ticks = ticksOf(s.lo, s.hi, offset, 4);
  const tickWords = (t: { at: number; day: boolean }) => (t.day ? new Date(t.at).toLocaleDateString([], { month: "short", day: "numeric" }) : new Date(t.at).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" }));
  return (
    <figure ref={box} className="m-0 mt-5" data-runs-chart>
      <figcaption className="mb-1 text-sm font-semibold text-text">Its runs over time <span className="text-xs font-normal text-subtext">· {s.spans.length} runs, from {timeWords(s.lo)} to {timeWords(s.hi)}; the runs table under it gives each one</span></figcaption>
      <div>
        <svg width={W} height={H} role="img" aria-label={`Its runs over time: ${s.spans.length} runs, from ${timeWords(s.lo)} to ${timeWords(s.hi)}; the runs table under it gives each one`} className="block text-text">
          {s.spans.map((r, i) => {
            const y = TOP + i * ROW;
            const x0 = sx(r.from), x1 = Math.max(sx(r.to), x0 + 2);
            return (
              <g key={r.id} data-run-bar={r.id} className="cursor-pointer" onClick={() => onRun(r.id)}>
                <title>{`${r.id}: ${r.status}, ${lengthWords(r.to - r.from)}${r.running ? " so far" : ""}`}</title>
                <rect x={0} y={y} width={W} height={ROW} fill="currentColor" fillOpacity={0} />
                <text x={0} y={y + 12} fontSize={10} fill="currentColor" className="font-mono">{shortRun(r.id)}</text>
                <rect x={x0} y={y + 4} width={x1 - x0} height={ROW - 8} fill="currentColor" fillOpacity={r.running ? 0.35 : 0.8} stroke={r.running ? "currentColor" : "none"} strokeDasharray={r.running ? "3 2" : undefined} />
                <text x={LABEL + PLOT + 6} y={y + 12} fontSize={10} fill="currentColor">{r.status} · {lengthWords(r.to - r.from)}{r.running ? " so far" : ""}</text>
              </g>
            );
          })}
          <line x1={LABEL} x2={LABEL + PLOT} y1={H - AXIS} y2={H - AXIS} stroke="currentColor" data-axis="x" />
          {ticks.map((t) => (
            <g key={t.at}>
              <line x1={sx(t.at)} x2={sx(t.at)} y1={H - AXIS} y2={H - AXIS + 3} stroke="currentColor" />
              <text x={sx(t.at)} y={H - 6} textAnchor="middle" fontSize={9} fill="currentColor" className="font-mono">{tickWords(t)}</text>
            </g>
          ))}
        </svg>
      </div>
    </figure>
  );
}

/** U2.6: its metrics: each series a line per run (LinePlot), its values in the order the run logged them, each
 *  line labelled at its end; the values as a table, each run's id marking its row in the runs table, its source
 *  row; and each run's last values in words. */
function RunMetrics({ runs, onRun }: { runs: RunLike[]; onRun: (id: string) => void }) {
  const metrics = metricSeries(runs);
  const last = lastValues(runs);
  if (!metrics.length && !last.length) return null;
  const skipped = metrics.reduce((n, m) => n + m.skipped, 0);
  return (
    <section aria-label="Its metrics" data-run-metrics className="mt-6">
      <h3 className="mt-0 mb-1 text-base font-semibold">Its metrics</h3>
      <p className="mt-0 mb-2 text-xs text-subtext">Each run's <span className="font-mono">METRIC</span> lines, as MROS parsed them from its log, in the order the run logged them (MROS keeps their values, not their steps). No unit is recorded, so each metric names its axis.</p>
      {metrics.length > 0 && <div className="flex flex-wrap gap-6">{metrics.map((m) => <LinePlot key={m.metric} title={`${m.metric}: each run's values, in the order logged`} xLabel="value, in the order logged" yUnit={m.metric} series={m.series} />)}</div>}
      {skipped > 0 && <p className="mt-1 mb-0 text-xs text-subtext">{skipped} logged value{skipped === 1 ? "" : "s"} that weren't numbers are left out.</p>}
      {metrics.length > 0 && (
        <details className="mt-2 text-xs" data-run-values>
          <summary className="cursor-pointer text-subtext">The values as a table</summary>
          <table className="mt-1 w-full border-collapse">
            <thead><tr className="text-subtext"><th className="pe-3 text-start font-normal">Run</th><th className="pe-3 text-start font-normal">Metric</th><th className="pe-3 text-end font-normal">Values</th><th className="text-start font-normal">In the order logged</th></tr></thead>
            <tbody>
              {metrics.flatMap((m) => m.series.map((ser) => (
                <tr key={`${m.metric}|${ser.run}`} className="border-t border-border-variant align-top" data-values-row={ser.run}>
                  <td className="pe-3 font-mono"><button type="button" title={ser.run} onClick={() => onRun(ser.run)} className="underline hover:text-text" aria-label={`Mark ${ser.name} in the runs table`}>{ser.name}</button></td>
                  <td className="pe-3">{m.metric}</td>
                  <td className="pe-3 text-end font-mono tabular-nums">{ser.points.length}</td>
                  <td className="font-mono tabular-nums break-all">{ser.points.map((pt) => pt.y).join(", ")}</td>
                </tr>
              )))}
            </tbody>
          </table>
        </details>
      )}
      {last.length > 0 && (
        <ul className="m-0 mt-2 list-none p-0 text-xs" data-last-values>
          {last.map((l) => <li key={l.run}><span className="font-mono" title={l.run}>{shortRun(l.run)}</span>: its last values, {l.values.map((v) => `${v.name} ${v.value}`).join(", ")}</li>)}
        </ul>
      )}
    </section>
  );
}

function Sweep({ runId }: { runId: string }) {
  const v = useQuery({ queryKey: ["sweep", runId], queryFn: () => api.sweep(runId) });
  if (v.isError) return <ErrorState error={v.error} />;
  if (!v.data) return <LoadingState>Loading its sweep…</LoadingState>;
  const rows = v.data.rows as SweepRow[];
  const grid = gridOf(rows);
  return (
    <section aria-label={`Sweep ${runId}`} data-sweep={runId} className="mt-6">
      <h3 className="mt-0 mb-1 text-base font-semibold">Sweep <span className="font-mono">{runId}</span>: {phaseLabel(v.data.phase)}</h3>
      {!v.data.verified && <p className="mt-0 mb-2 text-sm">Some of its rows were changed outside MROS.</p>}
      {/* The chart kit (U1.2): axes, units, n and a 95% interval; one phase per chart. The sweep records no unit, so the metric names the axis. */}
      <div className="flex flex-wrap gap-6">{chartsOf(rows).map((c) => <DotIntervalPlot key={`${c.phase}|${c.metric}`} metric={c.metric} unit={c.metric} phase={c.phase} phaseLabel={phaseLabel(c.phase)} arms={c.arms} />)}</div>
      <h4 className="mt-4 mb-1 text-sm font-semibold">Arms × seeds</h4>
      <SweepGrid label={`Sweep ${runId}'s grid`} arms={grid.arms} seeds={grid.seeds} cell={grid.cell} />
      {(v.data.censoring ?? []).length > 0 && <p className="mt-2 mb-0 text-xs">Censored: {(v.data.censoring as { why: string; seeds: number }[]).map((c) => `${c.seeds} seed${c.seeds === 1 ? "" : "s"}: ${c.why}`).join("; ")}</p>}
      <p className="mt-1 mb-0 text-xs text-subtext">Shards: {(v.data.shards as { shard: number; seconds: number | null; cut: boolean; notStarted: boolean }[]).map((s) => `${s.shard}: ${s.notStarted ? "never started" : s.cut ? "cut at the wall clock" : `${Math.round(s.seconds ?? 0)} s`}`).join(" · ") || "no shard records"}</p>
    </section>
  );
}


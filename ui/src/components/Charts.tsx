// U1.2: the chart kit (docs/U1-2-COMPONENTS.md; design system §7). Every chart has axes, units, n and
// its source rows (the caption table). Pilot and confirmatory are never in one chart: a chart refuses
// arms of another phase. Figures are mono. Data colors come only from the data palette; the sweep grid
// is never colored by arm.
import type { ReactNode } from "react";
import { cx } from "../cx";
import { InlineError } from "./InlineError";
import { interval95 } from "./interval";

export { interval95 };

const fmt = (v: number) => (Math.abs(v) >= 100 ? v.toFixed(0) : Math.abs(v) >= 10 ? v.toFixed(1) : v.toFixed(2));
/** A little room past the data, so no mark sits on an axis or the frame's edge. */
const padded = (lo: number, hi: number) => (hi === lo ? [lo - 1, hi + 1] : [lo - (hi - lo) * 0.06, hi + (hi - lo) * 0.06]);
// Above the plot, a row of its own for the unit, so it never meets the top tick.
const UNIT_ROW = 24;

export type PlotArm = { arm: string; points: { seed: number; value: number }[]; mean: number | null; n: number; censored: { seed: number; why: string }[]; phase?: string };

/** Arms × seeds: each seed a dot, each arm's mean a bar, its 95% interval a capped line. */
export function DotIntervalPlot({ metric, unit, phase, phaseLabel, arms, caption }: { metric: string; unit: string; phase: string; phaseLabel: string; arms: PlotArm[]; caption?: ReactNode }) {
  const mixed = arms.find((a) => a.phase !== undefined && a.phase !== phase);
  // U1.4: the refusal in the text color, after a red mark (hues are marks).
  if (mixed) return <InlineError error={`A chart holds one phase: pilot and confirmatory are never in one chart (${mixed.arm} is ${mixed.phase}, not ${phase}).`} />;
  const ivs = arms.map((a) => interval95(a.points.map((p) => p.value)));
  const all = [...arms.flatMap((a) => a.points.map((p) => p.value)), ...ivs.flatMap((iv) => (iv ? [iv.lo, iv.hi] : []))];
  const lo = all.length ? Math.min(...all) : 0, hi = all.length ? Math.max(...all) : 1;
  const W = 360, H = 214, left = 44, right = 8, top = UNIT_ROW, bottom = 34;
  const band = (W - left - right) / Math.max(1, arms.length);
  const [dlo, dhi] = padded(lo, hi);
  const y = (v: number) => H - bottom - ((v - dlo) / (dhi - dlo)) * (H - bottom - top);
  const label = `${metric}, ${phaseLabel}: ${arms.map((a) => `${a.arm} n=${a.n}${a.mean !== null ? `, mean ${a.mean.toFixed(2)}` : ""}`).join("; ")}`;
  return (
    <figure data-chart={phase} className="m-0">
      <svg width={W} height={H} role="img" aria-label={label} className="rounded border border-border-variant text-text">
        <line x1={left} x2={left} y1={top} y2={H - bottom} stroke="currentColor" strokeWidth={1} data-axis="y" />
        <line x1={left} x2={W - right} y1={H - bottom} y2={H - bottom} stroke="currentColor" strokeWidth={1} data-axis="x" />
        {[lo, (lo + hi) / 2, hi].map((t, i) => (
          <g key={i} data-tick>
            <line x1={left - 3} x2={left} y1={y(t)} y2={y(t)} stroke="currentColor" />
            <text x={left - 5} y={y(t) + 3} textAnchor="end" fontSize={9} fill="currentColor" className="font-mono">{fmt(t)}</text>
          </g>
        ))}
        <text x={4} y={12} fontSize={9} fill="currentColor" data-unit>{unit}</text>
        {arms.map((a, i) => {
          const x0 = left + band * i + band / 2;
          const iv = ivs[i];
          return (
            <g key={a.arm}>
              {a.points.map((p, k) => <circle key={p.seed} cx={x0 + (k - (a.points.length - 1) / 2) * 3} cy={y(p.value)} r={2.5} fill="currentColor" fillOpacity={0.55} data-arm={a.arm} data-seed={p.seed} data-value={p.value} />)}
              {iv && (
                <g data-interval={a.arm}>
                  <line x1={x0 + band / 3} x2={x0 + band / 3} y1={y(iv.lo)} y2={y(iv.hi)} stroke="currentColor" strokeWidth={1.5} />
                  <line x1={x0 + band / 3 - 4} x2={x0 + band / 3 + 4} y1={y(iv.lo)} y2={y(iv.lo)} stroke="currentColor" />
                  <line x1={x0 + band / 3 - 4} x2={x0 + band / 3 + 4} y1={y(iv.hi)} y2={y(iv.hi)} stroke="currentColor" />
                </g>
              )}
              {a.mean !== null && <line x1={x0 - band / 3} x2={x0 + band / 3} y1={y(a.mean)} y2={y(a.mean)} stroke="currentColor" strokeWidth={2} data-mean={a.arm} />}
              <text x={x0} y={H - bottom + 13} textAnchor="middle" fontSize={10} fill="currentColor">{a.arm}</text>
              <text x={x0} y={H - bottom + 25} textAnchor="middle" fontSize={9} fill="currentColor" className="font-mono" data-n={a.arm}>n={a.n}</text>
            </g>
          );
        })}
      </svg>
      <figcaption className="text-xs">
        {caption ?? (
          <table className="mt-1 border-collapse">
            <caption className="text-start text-subtext">{metric} ({unit}), {phaseLabel}; bars are means, capped lines 95% intervals</caption>
            <thead><tr><th className="pe-2 text-start font-normal">Arm</th><th className="pe-2 font-normal">n</th><th className="pe-2 font-normal">Mean</th><th className="pe-2 font-normal">95% interval</th><th className="font-normal">Censored</th></tr></thead>
            <tbody>
              {arms.map((a, i) => (
                <tr key={a.arm}>
                  <td className="pe-2">{a.arm}</td>
                  <td className="pe-2 text-end font-mono">{a.n}</td>
                  <td className="pe-2 text-end font-mono">{a.mean?.toFixed(2) ?? "–"}</td>
                  <td className="pe-2 text-end font-mono">{ivs[i] ? `${ivs[i]!.lo.toFixed(2)} – ${ivs[i]!.hi.toFixed(2)}` : "–"}</td>
                  <td>{a.censored.map((x) => `seed ${x.seed}: ${x.why}`).join("; ") || "none"}</td>
                </tr>
              ))}
            </tbody>
          </table>
        )}
      </figcaption>
    </figure>
  );
}

/** Arms × seeds as numbers on a neutral ramp; a censored cell hatched, with its reason. Never colored by arm. */
export function SweepGrid({ label, arms, seeds, cell }: { label: string; arms: string[]; seeds: number[]; cell: (arm: string, seed: number) => { value: number } | { censored: string } | null }) {
  const values = arms.flatMap((a) => seeds.map((s) => cell(a, s))).flatMap((c) => (c && "value" in c ? [c.value] : []));
  const lo = values.length ? Math.min(...values) : 0, hi = values.length ? Math.max(...values) : 1;
  const depth = (v: number) => (hi === lo ? 0.25 : 0.08 + 0.42 * ((v - lo) / (hi - lo)));
  return (
    <div tabIndex={0} aria-label={label} className="max-w-full overflow-x-auto">
      <table className="border-collapse text-xs">
        <thead><tr><th className="px-1 text-start font-normal text-subtext">Arm</th>{seeds.map((s) => <th key={s} className="px-1 font-normal text-subtext">{s}</th>)}</tr></thead>
        <tbody>
          {arms.map((a) => (
            <tr key={a}>
              <th className="px-1 text-start font-normal">{a}</th>
              {seeds.map((s) => {
                const c = cell(a, s);
                const censored = c !== null && "censored" in c;
                return (
                  <td key={s} className={cx("relative border border-border-variant px-1 text-end font-mono", censored && "[background-image:var(--hatch)]")} data-cell={`${a}|${s}`} title={censored ? (c as { censored: string }).censored : undefined}>
                    {c !== null && "value" in c && <span aria-hidden="true" data-ramp className="absolute inset-0 bg-[var(--sweep-ramp)]" style={{ opacity: depth(c.value) }} />}
                    <span className="relative">{c === null ? "" : "value" in c ? c.value : <span aria-label={`censored: ${c.censored}`}>✕</span>}</span>
                  </td>
                );
              })}
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}

/** Lines with units, each series labelled directly at its end (never by color alone), from the data palette. */
export function LinePlot({ title, xLabel, yUnit, series }: { title: string; xLabel: string; yUnit: string; series: { name: string; points: { x: number; y: number }[] }[] }) {
  const xs = series.flatMap((s) => s.points.map((p) => p.x)), ys = series.flatMap((s) => s.points.map((p) => p.y));
  const [x0, x1, y0, y1] = [Math.min(...xs), Math.max(...xs), Math.min(...ys), Math.max(...ys)];
  const names = series.map((s) => `${s.name} (n=${s.points.length})`);
  // Room on the right for the longest end label (about 6.2 px a character at 10 px).
  const left = 44, plot = 286, right = 12 + Math.ceil(Math.max(0, ...names.map((n) => n.length)) * 6.2), top = UNIT_ROW, bottom = 30;
  const W = left + plot + right, H = 234;
  const [dy0, dy1] = padded(y0, y1);
  const sx = (v: number) => left + (x1 === x0 ? 0.5 : (v - x0) / (x1 - x0)) * plot;
  const sy = (v: number) => H - bottom - ((v - dy0) / (dy1 - dy0)) * (H - bottom - top);
  // A tick at each x when there are few (versions, rounds), whole numbers written as such.
  const distinct = [...new Set(xs)].sort((a, b) => a - b);
  const xTicks = distinct.length <= 10 ? distinct : [x0, x1];
  const xText = (v: number) => (Number.isInteger(v) ? String(v) : fmt(v));
  // End labels kept at least a line apart.
  const ends = series.flatMap((s, i) => (s.points.length ? [{ i, y: sy(s.points[s.points.length - 1].y) + 3 }] : [])).sort((a, b) => a.y - b.y);
  for (let k = 1; k < ends.length; k++) ends[k].y = Math.max(ends[k].y, ends[k - 1].y + 11);
  const labelY = new Map(ends.map((e) => [e.i, e.y]));
  return (
    <figure className="m-0">
      <svg width={W} height={H} role="img" aria-label={`${title}: ${series.map((s) => `${s.name}, n=${s.points.length}`).join("; ")}`} className="rounded border border-border-variant text-text">
        <line x1={left} x2={left} y1={top} y2={H - bottom} stroke="currentColor" data-axis="y" />
        <line x1={left} x2={W - right} y1={H - bottom} y2={H - bottom} stroke="currentColor" data-axis="x" />
        {[y0, y1].map((t, i) => <text key={i} x={left - 5} y={sy(t) + 3} textAnchor="end" fontSize={9} fill="currentColor" className="font-mono">{fmt(t)}</text>)}
        {xTicks.map((t, i) => <text key={i} x={sx(t)} y={H - bottom + 12} textAnchor="middle" fontSize={9} fill="currentColor" className="font-mono">{xText(t)}</text>)}
        <text x={4} y={12} fontSize={9} fill="currentColor" data-unit>{yUnit}</text>
        <text x={(left + W - right) / 2} y={H - 4} textAnchor="middle" fontSize={9} fill="currentColor">{xLabel}</text>
        {series.map((s, i) => {
          const last = s.points[s.points.length - 1];
          return (
            <g key={s.name} data-series={s.name} style={{ color: `var(--data-${(i % 4) + 1})` }}>
              <polyline fill="none" stroke="currentColor" strokeWidth={1.75} points={s.points.map((p) => `${sx(p.x)},${sy(p.y)}`).join(" ")} />
              {last && <text x={sx(last.x) + 4} y={labelY.get(i)} fontSize={10} fill="var(--text-1)">{names[i]}</text>}
            </g>
          );
        })}
      </svg>
      <figcaption className="text-xs text-subtext">{title}</figcaption>
    </figure>
  );
}

// U2.5: "When things happened", Activity's timeline (docs/U2-5-CONTROL-CENTER-AND-ACTIVITY.md §3). The events the
// list holds on one time axis, in its two lanes, each named at its left; each bar a bin's events in its lane, both
// lanes to one scale, its unit stated; restarts drawn across both lanes and what needs you above them, both named
// in the legend. A bin's column, clicked, shows its events in the list; the table equivalent gives each bin a
// button, so the keyboard reaches them all. Built on the timeline's own lanes (TimelineLanes' LANES).
import { useEffect, useRef, useState } from "react";
import { LANES, type TimelineEvent } from "./timeline";
import { chartOf, tableRows, ticksOf, type Bin } from "./activityBins";

// Compact, so a bottom inspector keeps its room under the list (docs/U2-5-CONTROL-CENTER-AND-ACTIVITY.md §5).
const LABEL_W = 108;
const LANE_H = 30;
const GAP = 4;
const MARKS = 10;
const AXIS = 18;
const RIGHT = 8;

const dayWords = (t: number) => new Date(t).toLocaleDateString([], { month: "short", day: "numeric" });
const timeWords = (t: number) => new Date(t).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });
/** A bin's edge in words: its date and time. */
export const whenWords = (t: number) => `${dayWords(t)}, ${timeWords(t)}`;

export function ActivityChart({ events, onBin, more, onMore, loadingMore }: { events: TimelineEvent[]; onBin: (b: Bin) => void; more: boolean; onMore: () => void; loadingMore: boolean }) {
  const box = useRef<HTMLDivElement>(null);
  const [width, setWidth] = useState(640);
  const [hover, setHover] = useState<number | null>(null);
  useEffect(() => {
    if (!box.current) return;
    const o = new ResizeObserver(([e]) => setWidth(Math.floor(e.contentRect.width)));
    o.observe(box.current);
    return () => o.disconnect();
  }, []);
  const offset = new Date(events[0]?.at ?? 0).getTimezoneOffset();
  const chart = chartOf(events, offset);
  const plot = Math.max(120, width - LABEL_W - RIGHT);
  const H = MARKS + LANE_H * 2 + GAP + AXIS;
  if (!chart) return <div ref={box} />;
  const lo = chart.bins[0].start, hi = chart.bins[chart.bins.length - 1].end;
  const sx = (t: number) => LABEL_W + ((t - lo) / (hi - lo)) * plot;
  const laneTop = (i: number) => MARKS + i * (LANE_H + GAP);
  const bar = (n: number) => (chart.most ? (n / chart.most) * (LANE_H - 4) : 0);
  const ticks = ticksOf(lo, hi, offset, Math.max(2, Math.floor(plot / 96)));
  const rows = tableRows(chart.bins);
  const binWords = (b: Bin) => `${whenWords(b.start)} to ${timeWords(b.end)}: ${b.mros} in MROS's record, ${b.reported} reported${b.needsYou ? `, ${b.needsYou} needing you` : ""}${b.restarts ? `, ${b.restarts} restart${b.restarts === 1 ? "" : "s"}` : ""}`;
  return (
    <figure ref={box} className="m-0 mb-2" data-activity-chart data-bins={chart.bins.length} data-step={chart.step.ms}>
      <figcaption className="mb-1 flex flex-wrap items-baseline gap-x-3 gap-y-1 text-xs text-subtext">
        <span className="text-sm font-semibold text-text">When things happened</span>
        <span data-chart-unit>Bars: {chart.step.unit}, both lanes to one scale (the tallest, <span className="font-mono tabular-nums">{chart.most}</span>)</span>
        <span className="inline-flex items-center gap-1"><span aria-hidden="true" className="inline-block h-3 w-0.5 bg-text" />a restart</span>
        <span className="inline-flex items-center gap-1"><span aria-hidden="true" data-mark className="inline-block size-2 rounded-full bg-human-action" />needs you</span>
        {more && <span className="ms-auto" data-chart-more><button type="button" onClick={onMore} disabled={loadingMore} className="text-xs text-subtext underline hover:text-text disabled:no-underline">{loadingMore ? "Loading…" : "Load 200 older events"}</button></span>}
      </figcaption>
      <svg width={LABEL_W + plot + RIGHT} height={H} role="img" aria-label={`When things happened: ${chart.bins.length} bins of ${chart.step.unit.replace("events per ", "")}, from ${whenWords(lo)} to ${whenWords(hi)}; the table under the chart gives each one`} className="block text-text">
        {LANES.map((l, i) => (
          <g key={l.id} data-chart-lane={l.id}>
            <text x={0} y={laneTop(i) + LANE_H / 2 + 4} fontSize={11} fill="currentColor">{l.title}</text>
            <line x1={LABEL_W} x2={LABEL_W + plot} y1={laneTop(i) + LANE_H} y2={laneTop(i) + LANE_H} stroke="var(--border-variant)" />
            {chart.bins.map((b, k) => {
              const n = l.id === "mros" ? b.mros : b.reported;
              if (!n) return null;
              const h = Math.max(1, bar(n));
              return <rect key={k} x={sx(b.start) + 0.5} y={laneTop(i) + LANE_H - h} width={Math.max(1, sx(b.end) - sx(b.start) - 1)} height={h} fill={`var(--data-${i + 1})`} data-bar={l.id} data-count={n} />;
            })}
          </g>
        ))}
        {chart.bins.map((b, k) => b.needsYou > 0 && <circle key={k} cx={(sx(b.start) + sx(b.end)) / 2} cy={MARKS / 2} r={3} fill="var(--human-action)" data-needs-you={b.needsYou} />)}
        {chart.restarts.map((t) => <line key={t} x1={sx(t)} x2={sx(t)} y1={0} y2={laneTop(1) + LANE_H} stroke="currentColor" strokeWidth={1.5} data-restart-at={t} />)}
        <line x1={LABEL_W} x2={LABEL_W + plot} y1={laneTop(1) + LANE_H} y2={laneTop(1) + LANE_H} stroke="currentColor" data-axis="x" />
        {ticks.map((t) => (
          <g key={t.at} data-tick={t.at}>
            <line x1={sx(t.at)} x2={sx(t.at)} y1={laneTop(1) + LANE_H} y2={laneTop(1) + LANE_H + 3} stroke="currentColor" />
            <text x={sx(t.at)} y={H - 4} textAnchor="middle" fontSize={10} fill="currentColor" className="font-mono">{t.day ? dayWords(t.at) : timeWords(t.at)}</text>
          </g>
        ))}
        {/* Each bin's column, to click: it shows the bin's events in the list. */}
        {chart.bins.map((b, k) => (
          <rect key={k} x={sx(b.start)} y={0} width={Math.max(1, sx(b.end) - sx(b.start))} height={laneTop(1) + LANE_H} fill="currentColor" fillOpacity={hover === k ? 0.07 : 0} className="cursor-pointer" data-bin-column={b.start}
            onClick={() => onBin(b)} onMouseEnter={() => setHover(k)} onMouseLeave={() => setHover((h) => (h === k ? null : h))}>
            <title>{binWords(b)}</title>
          </rect>
        ))}
      </svg>
      {/* Its table equivalent, under the chart, the figure's full width when open. */}
      <div className="mt-1 text-xs">
        <details data-activity-table>
          <summary className="cursor-pointer text-subtext">The chart as a table · {rows.length} bin{rows.length === 1 ? "" : "s"} with events</summary>
          <div className="mt-2 max-h-64 overflow-y-auto rounded border border-border-variant">
            <table className="w-full border-collapse text-xs">
              <thead>
                <tr className="h-7 border-b border-border-variant text-subtext">
                  <th className="px-2 text-start font-normal">From</th>
                  <th className="px-2 text-start font-normal">To</th>
                  <th className="px-2 text-end font-normal">MROS's record</th>
                  <th className="px-2 text-end font-normal">Reported</th>
                  <th className="px-2 text-end font-normal">Needs you</th>
                  <th className="px-2 text-end font-normal">Restarts</th>
                  <th className="px-2 font-normal"><span className="sr-only">Its events</span></th>
                </tr>
              </thead>
              <tbody>
                {rows.map((b) => (
                  <tr key={b.start} className="border-b border-border-variant last:border-b-0" data-bin={b.start}>
                    <td className="px-2 py-1 font-mono tabular-nums">{whenWords(b.start)}</td>
                    <td className="px-2 py-1 font-mono tabular-nums">{whenWords(b.end)}</td>
                    <td className="px-2 py-1 text-end font-mono tabular-nums">{b.mros}</td>
                    <td className="px-2 py-1 text-end font-mono tabular-nums">{b.reported}</td>
                    <td className="px-2 py-1 text-end font-mono tabular-nums">{b.needsYou}</td>
                    <td className="px-2 py-1 text-end font-mono tabular-nums">{b.restarts}</td>
                    <td className="px-2 py-1"><button type="button" onClick={() => onBin(b)} className="text-text underline" aria-label={`Show them: the events from ${whenWords(b.start)} to ${whenWords(b.end)}`}>Show them</button></td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        </details>
      </div>
    </figure>
  );
}

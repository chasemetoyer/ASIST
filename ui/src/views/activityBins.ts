// U2.5: Activity's timeline, "When things happened" (docs/U2-5-CONTROL-CENTER-AND-ACTIVITY.md §3): the events
// the list holds, in time bins, lane by lane, with their restarts and what needs you. Pure, so `node --test`
// checks the bins and their sums, the axis, a bin's filters and the words.
import { laneOf, NEEDS_YOU, type TimelineEvent } from "./timeline.ts";

const MINUTE = 60_000, HOUR = 3_600_000, DAY = 86_400_000;

/** The bins' widths, smallest first, each with its unit in words. */
export const BIN_STEPS: { ms: number; unit: string }[] = [
  { ms: 5 * MINUTE, unit: "events per 5 minutes" },
  { ms: 15 * MINUTE, unit: "events per 15 minutes" },
  { ms: HOUR, unit: "events per hour" },
  { ms: 3 * HOUR, unit: "events per 3 hours" },
  { ms: 6 * HOUR, unit: "events per 6 hours" },
  { ms: 12 * HOUR, unit: "events per 12 hours" },
  { ms: DAY, unit: "events per day" },
  { ms: 7 * DAY, unit: "events per week" },
];

/** The most bins a chart draws: it takes the smallest width that keeps within it. */
export const MAX_BINS = 60;

export interface Bin {
  start: number;
  /** Its end, not in it: the bin is [start, end), as the list's Since and Until filters are. */
  end: number;
  mros: number;
  reported: number;
  needsYou: number;
  restarts: number;
}

export interface Chart {
  step: { ms: number; unit: string };
  bins: Bin[];
  /** When each restart happened, drawn at its own time. */
  restarts: number[];
  /** The tallest bar, in either lane: the scale both share. */
  most: number;
}

type Ev = Pick<TimelineEvent, "at" | "kind" | "source" | "facts">;

/** `t` floored to a multiple of `ms` in local time (`offsetMin` as `Date.getTimezoneOffset` gives it), so an hour's
 *  bins start on the hour and a day's at midnight. */
export function floorTo(t: number, ms: number, offsetMin: number): number {
  const off = offsetMin * MINUTE;
  return Math.floor((t + -off) / ms) * ms + off;
}

/** The chart of the events the list holds: each in one bin of one lane. Null when there are none. */
export function chartOf(events: Ev[], offsetMin = 0): Chart | null {
  if (events.length === 0) return null;
  let lo = Infinity, hi = -Infinity;
  for (const e of events) { lo = Math.min(lo, e.at); hi = Math.max(hi, e.at); }
  const count = (ms: number) => (floorTo(hi, ms, offsetMin) - floorTo(lo, ms, offsetMin)) / ms + 1;
  const step = BIN_STEPS.find((s) => count(s.ms) <= MAX_BINS) ?? BIN_STEPS[BIN_STEPS.length - 1];
  const first = floorTo(lo, step.ms, offsetMin);
  const bins: Bin[] = Array.from({ length: count(step.ms) }, (_, i) => ({ start: first + i * step.ms, end: first + (i + 1) * step.ms, mros: 0, reported: 0, needsYou: 0, restarts: 0 }));
  const restarts: number[] = [];
  for (const e of events) {
    const b = bins[Math.floor((e.at - first) / step.ms)];
    if (laneOf(e as TimelineEvent) === "reported") b.reported++;
    else b.mros++;
    if (NEEDS_YOU.includes(e.kind)) b.needsYou++;
    if (e.kind === "mros-started") { b.restarts++; restarts.push(e.at); }
  }
  const most = Math.max(...bins.map((b) => Math.max(b.mros, b.reported)));
  return { step, bins, restarts: restarts.sort((a, b) => a - b), most };
}

const TICK_STEPS = [15 * MINUTE, HOUR, 3 * HOUR, 6 * HOUR, 12 * HOUR, DAY, 2 * DAY, 7 * DAY, 28 * DAY];

/** The time axis's ticks between `lo` and `hi`: at most `most` of them, on round local times; `day` marks a tick at
 *  midnight, which is written as its date. */
export function ticksOf(lo: number, hi: number, offsetMin = 0, most = 8): { at: number; day: boolean }[] {
  const ms = TICK_STEPS.find((s) => (hi - lo) / s <= most) ?? TICK_STEPS[TICK_STEPS.length - 1];
  const out: { at: number; day: boolean }[] = [];
  for (let t = floorTo(lo, ms, offsetMin); t <= hi; t += ms) {
    if (t >= lo) out.push({ at: t, day: floorTo(t, DAY, offsetMin) === t });
  }
  return out;
}

/** A time as the filters' "Since" and "Until" fields take it (`datetime-local`, to the minute, local time). */
export function localInput(t: number, offsetMin = new Date(t).getTimezoneOffset()): string {
  return new Date(t - offsetMin * MINUTE).toISOString().slice(0, 16);
}

/** The bins the table lists: those with events, newest first. */
export function tableRows(bins: Bin[]): Bin[] {
  return bins.filter((b) => b.mros + b.reported > 0).reverse();
}

/** The chart's words, which are also Activity's line of state: what the list holds, from when to when, each lane's
 *  count, and what needs you and the restarts when there are any. */
export function chartWords(p: { shown: number; more: boolean; filtered: boolean; from: string; to: string; mros: number; reported: number; needsYou: number; restarts: number }): string {
  const which = p.more ? `The ${p.shown} newest events` : p.shown === 1 ? "The one event" : `All ${p.shown} events`;
  const span = p.shown === 1 || p.from === p.to ? `, at ${p.from}` : `, from ${p.from} to ${p.to}`;
  const extra = [p.needsYou ? `${p.needsYou} needing you` : "", p.restarts ? `${p.restarts} restart${p.restarts === 1 ? "" : "s"}` : ""].filter(Boolean);
  return `${which}${p.filtered ? " matching your filters" : ""}${span}: ${p.mros} in MROS's record, ${p.reported} reported${extra.length ? `; ${extra.join("; ")}` : ""}.`;
}

/** What the list holds, for the line of state: each lane's count, what needs you, the restarts, and its span. */
export function sums(events: Ev[]): { mros: number; reported: number; needsYou: number; restarts: number; lo: number; hi: number } {
  let mros = 0, reported = 0, needsYou = 0, restarts = 0, lo = Infinity, hi = -Infinity;
  for (const e of events) {
    if (laneOf(e as TimelineEvent) === "reported") reported++;
    else mros++;
    if (NEEDS_YOU.includes(e.kind)) needsYou++;
    if (e.kind === "mros-started") restarts++;
    lo = Math.min(lo, e.at);
    hi = Math.max(hi, e.at);
  }
  return { mros, reported, needsYou, restarts, lo, hi };
}

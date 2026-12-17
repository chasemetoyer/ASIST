// U1.2: timeline lanes (docs/U1-2-COMPONENTS.md; design system §7). Two lanes on one time axis:
// what MROS observed, verified or recorded as approved, and what agents or providers reported. The
// header names the lanes; each row sits in its lane's column, and a restart draws a marker across
// both. Narrow, the lanes fold into one column and each row names its lane.
import type { ReactNode } from "react";
import { cx } from "../cx";

export type LaneDef<L extends string> = { id: L; title: string; detail: string };

export function LanesHeader<L extends string>({ lanes, className }: { lanes: LaneDef<L>[]; className?: string }) {
  return (
    <div aria-hidden="true" className={cx("grid gap-4 border-b border-border-variant pb-1 text-xs text-subtext", className)} style={{ gridTemplateColumns: `repeat(${lanes.length}, minmax(0, 1fr))` }}>
      {lanes.map((l) => <div key={l.id}><span className="font-semibold text-text">{l.title}</span>: {l.detail}</div>)}
    </div>
  );
}

/** A row's content placed in its lane's column (or full width when narrow); a restart adds its marker. */
export function LaneRow<L extends string>({ lanes, lane, wide, restart, children }: { lanes: LaneDef<L>[]; lane: L; wide: boolean; restart?: boolean; children: ReactNode }) {
  const marker = restart ? <div data-restart aria-hidden="true" className="absolute inset-x-0 top-0 border-t-2 border-text" /> : null;
  if (!wide) return <div className="relative">{marker}{children}</div>;
  return (
    <div className="relative grid gap-4" style={{ gridTemplateColumns: `repeat(${lanes.length}, minmax(0, 1fr))` }}>
      {marker}
      {lanes.map((l) => <div key={l.id} className="min-w-0">{l.id === lane ? children : null}</div>)}
    </div>
  );
}

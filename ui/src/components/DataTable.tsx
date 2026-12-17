// U1.2: the data table (docs/U1-2-COMPONENTS.md; design system §7). Virtualized fixed-height rows,
// a sticky header, figures in mono, a column chooser, and keyboard row focus: ↑ ↓ Home End PageUp
// PageDown move it, Enter opens the row. An ARIA grid that is itself the scrolling, focusable region;
// the active row is its `aria-activedescendant`, since only the rows in view exist.
import { useId, useRef, useState, type KeyboardEvent, type ReactNode } from "react";
import { windowOf } from "../data/virtual";
import { cx } from "../cx";
import { rowHeight as rowHeightOf } from "../appearance";
import { useAppearance } from "../appearanceDom";
import { readShownColumns } from "../shell/viewPrefs";

export type Column<T> = {
  id: string;
  header: string;
  cell: (row: T) => ReactNode;
  /** A CSS grid track, such as "8rem" or "1fr". */
  width?: string;
  /** Figures: mono, right-aligned. */
  figure?: boolean;
  /** Hidden until the reader shows it with the column chooser. */
  hidden?: boolean;
};

const HEADER = 28;

export function DataTable<T>({ rows, columns, label, keyOf, rowHeight: rowBase = 32, height = 360, onOpen, empty = "No rows.", className, savedColumns, onColumns }: {
  rows: T[];
  columns: Column<T>[];
  label: string;
  keyOf: (row: T) => string;
  rowHeight?: number;
  /** The most the table grows to; a short table is only as tall as its rows. */
  height?: number;
  onOpen?: (row: T) => void;
  empty?: ReactNode;
  className?: string;
  /** U1.6: the columns shown as you last chose them (`columns:<table>` in your layout), checked here; with
   *  `onColumns`, the chooser saves each change. Without it, a choice lasts as long as the table. */
  savedColumns?: unknown;
  onColumns?: (shown: string[]) => void;
}) {
  const appearance = useAppearance();
  // U1.6: the rows follow density and text size; the header's text fits its 28 px at every size.
  const rowHeight = rowHeightOf(rowBase, "table", appearance);
  const id = useId();
  const grid = useRef<HTMLDivElement>(null);
  const [top, setTop] = useState(0);
  const [active, setActive] = useState(-1);
  const ids = columns.map((c) => c.id);
  const own = columns.filter((c) => c.hidden).map((c) => c.id);
  const [mine, setMine] = useState<Set<string>>(() => new Set(own));
  // U1.6: the columns you saved that still exist; none of them, the table's own.
  const saved = onColumns ? readShownColumns(savedColumns, ids) : null;
  const hidden = onColumns ? new Set(saved ? ids.filter((id) => !saved.includes(id)) : own) : mine;
  const shown = columns.filter((c) => !hidden.has(c.id));
  const template = shown.map((c) => c.width ?? "1fr").join(" ");
  const viewport = Math.min(height, HEADER + Math.max(rows.length, 1) * rowHeight);
  const w = windowOf(top, viewport - HEADER, rowHeight, rows.length);
  const rowId = (i: number) => `${id}-r${i}`;

  const moveTo = (i: number) => {
    if (!rows.length) return;
    const next = Math.max(0, Math.min(rows.length - 1, i));
    setActive(next);
    const el = grid.current;
    if (!el) return;
    // The row's place below the sticky header; scroll only as far as it needs.
    const y = next * rowHeight;
    if (y < el.scrollTop) el.scrollTop = y;
    else if (HEADER + y + rowHeight > el.scrollTop + el.clientHeight) el.scrollTop = HEADER + y + rowHeight - el.clientHeight;
    setTop(el.scrollTop);
  };
  const onKey = (e: KeyboardEvent) => {
    const page = Math.max(1, Math.floor((viewport - HEADER) / rowHeight) - 1);
    const moves: Record<string, number> = { ArrowDown: active + 1, ArrowUp: active - 1, Home: 0, End: rows.length - 1, PageDown: active + page, PageUp: active - page };
    if (e.key in moves) {
      e.preventDefault();
      moveTo(active < 0 && e.key === "ArrowDown" ? 0 : moves[e.key]);
    } else if (e.key === "Enter" && active >= 0 && onOpen) {
      e.preventDefault();
      onOpen(rows[active]);
    }
  };
  const toggle = (c: string) => {
    const n = new Set(hidden);
    if (n.has(c)) n.delete(c);
    else n.add(c);
    if (onColumns) onColumns(ids.filter((id) => !n.has(id)));
    else setMine(n);
  };

  return (
    <div className={cx("text-sm", className)}>
      <details className="mb-1 text-xs">
        <summary className="w-fit cursor-default rounded px-1 text-subtext hover:text-text">Columns</summary>
        <fieldset className="mt-1 flex flex-wrap gap-x-3 gap-y-1 border-0 p-0">
          <legend className="sr-only">Columns shown in {label}</legend>
          {columns.map((c) => (
            <label key={c.id} className="inline-flex items-center gap-1">
              <input type="checkbox" checked={!hidden.has(c.id)} disabled={!hidden.has(c.id) && shown.length === 1} onChange={() => toggle(c.id)} />
              {c.header}
            </label>
          ))}
        </fieldset>
      </details>
      <div
        ref={grid}
        role="grid"
        aria-label={label}
        aria-rowcount={rows.length + 1}
        aria-colcount={shown.length}
        aria-activedescendant={active >= 0 ? rowId(active) : undefined}
        tabIndex={0}
        onKeyDown={onKey}
        onFocus={() => { if (active < 0 && rows.length) setActive(0); }}
        onScroll={(e) => setTop(e.currentTarget.scrollTop)}
        className="relative rounded-md border border-border-variant"
        style={{ height: viewport, overflowY: "auto" }}
      >
        <div role="row" aria-rowindex={1} className="sticky top-0 z-10 grid items-center border-b border-border-variant bg-surface text-xs text-subtext" style={{ gridTemplateColumns: template, height: HEADER }}>
          {shown.map((c) => <div key={c.id} role="columnheader" className={cx("truncate px-2 font-medium", c.figure && "text-end")}>{c.header}</div>)}
        </div>
        {rows.length === 0 ? (
          <div role="row"><div role="gridcell" className="px-2 py-1.5 text-subtext">{empty}</div></div>
        ) : (
          <div role="rowgroup">
            <div style={{ height: w.before }} aria-hidden="true" />
            {rows.slice(w.start, w.end).map((row, k) => {
              const i = w.start + k;
              return (
                <div
                  key={keyOf(row)}
                  id={rowId(i)}
                  role="row"
                  aria-rowindex={i + 2}
                  aria-selected={i === active}
                  data-row={i}
                  onClick={() => { setActive(i); onOpen?.(row); }}
                  className={cx("grid items-center border-b border-border-variant", i === active && "bg-highlight outline outline-2 -outline-offset-2 outline-[var(--focus-ring)]")}
                  style={{ gridTemplateColumns: template, height: rowHeight }}
                >
                  {shown.map((c) => <div key={c.id} role="gridcell" className={cx("truncate px-2", c.figure && "text-end font-mono tabular-nums")}>{c.cell(row)}</div>)}
                </div>
              );
            })}
            <div style={{ height: w.after }} aria-hidden="true" />
          </div>
        )}
      </div>
    </div>
  );
}

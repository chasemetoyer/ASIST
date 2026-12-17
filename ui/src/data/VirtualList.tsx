// I1.3b: a minimal virtualized list: fixed-height rows, only those in view rendered (plain
// styling; U1 restyles it). No new package (docs/I1-PLAN.md § I1.3).
import { useRef, useState, type ReactNode } from "react";
import { windowOf } from "./virtual";

export function VirtualList<T>({ items, rowHeight, height, label, render, keyOf, onEnd }: {
  items: T[];
  rowHeight: number;
  height: number;
  /** The list's accessible name. */
  label: string;
  render: (item: T, index: number) => ReactNode;
  keyOf: (item: T) => string;
  /** Called when the last rows come into view: load the next page. */
  onEnd?: () => void;
}) {
  const [top, setTop] = useState(0);
  const ended = useRef(-1);
  const w = windowOf(top, height, rowHeight, items.length);
  if (onEnd && w.end >= items.length && items.length > 0 && ended.current !== items.length) {
    ended.current = items.length;
    queueMicrotask(onEnd);
  }
  return (
    <div role="list" aria-label={label} tabIndex={0} style={{ height, overflowY: "auto" }} onScroll={(e) => setTop(e.currentTarget.scrollTop)}>
      <div style={{ height: w.before }} aria-hidden="true" />
      {items.slice(w.start, w.end).map((item, i) => (
        // Its place in the whole list, which a screen reader can't count from the rows rendered.
        <div role="listitem" key={keyOf(item)} aria-setsize={items.length} aria-posinset={w.start + i + 1} style={{ height: rowHeight }}>
          {render(item, w.start + i)}
        </div>
      ))}
      <div style={{ height: w.after }} aria-hidden="true" />
    </div>
  );
}

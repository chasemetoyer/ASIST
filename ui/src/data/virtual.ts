// I1.3b: the window a virtualized list renders, and a run log's size cap. Pure, for `node --test`.

/** The rows to render: those in view, and `overscan` more on each side. */
export function windowOf(scrollTop: number, viewport: number, rowHeight: number, count: number, overscan = 8): { start: number; end: number; before: number; after: number } {
  if (count <= 0 || rowHeight <= 0) return { start: 0, end: 0, before: 0, after: 0 };
  const first = Math.max(0, Math.floor(scrollTop / rowHeight) - overscan);
  const last = Math.min(count, Math.ceil((scrollTop + Math.max(viewport, 0)) / rowHeight) + overscan);
  return { start: first, end: Math.max(first, last), before: first * rowHeight, after: Math.max(0, count - Math.max(first, last)) * rowHeight };
}

/** A run log kept in the page: at most `cap` characters, the newest; and from where it now begins. */
export function capLog(text: string, startsAt: number, cap: number): { text: string; startsAt: number } {
  if (text.length <= cap) return { text, startsAt };
  // Cut at a line's start, so the first line shown is whole.
  let cut = text.length - cap;
  const nl = text.indexOf("\n", cut);
  if (nl !== -1 && nl < text.length - 1) cut = nl + 1;
  return { text: text.slice(cut), startsAt: startsAt + cut };
}

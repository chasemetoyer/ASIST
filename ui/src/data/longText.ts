// U1.7 (docs/U1-7-PERFORMANCE.md §3.4): when a text (a run's log, a file, a diff) is long enough to draw line by
// line, only the lines in view (components/LongText.tsx). Pure, for `node --test`.

export const LONG_TEXT = 2000;

/** Whether a text has more than LONG_TEXT lines. */
export function isLong(text: string | null | undefined): boolean {
  if (!text) return false;
  let lines = 1;
  for (let i = text.indexOf("\n"); i !== -1; i = text.indexOf("\n", i + 1)) if (++lines > LONG_TEXT) return true;
  return false;
}

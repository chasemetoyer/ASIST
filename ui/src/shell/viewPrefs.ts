// U1.6, batch 3 (docs/U1-6-CUSTOMIZATION.md §4): each explorer's filters, and a table's columns, kept in
// the layout state on the server (ui_state) as `filters:<view>` and `columns:<table>`, each a top-level
// key. The server stores whatever it's sent, so every value is checked when it's read: a key the view
// doesn't have is dropped, and a value it can't take is its default. Pure, so the unit tests can read it.

/** What a filter takes: any text, one of a list, a date and time as its field gives it, or on and off. */
export type Rule = "text" | "date" | "flag" | readonly string[];
export type Filters = Record<string, string | boolean>;
export type FilterRules<F extends Filters> = { [K in keyof F]: Rule };

// A datetime-local field's value ("2026-11-08T09:30"): the date and time you chose, kept as you chose it,
// never as "the last N days".
const DATE_TIME = /^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}(:\d{2}(\.\d{1,3})?)?$/;
export const isDateTime = (v: string) => DATE_TIME.test(v) && !Number.isNaN(new Date(v).getTime());

/** Your saved filters for a view, each checked against the view's rules; anything else is its default. */
export function readFilters<F extends Filters>(raw: unknown, none: F, rules: FilterRules<F>): F {
  const saved = raw && typeof raw === "object" && !Array.isArray(raw) ? (raw as Record<string, unknown>) : {};
  const out: F = { ...none };
  for (const k of Object.keys(none) as (keyof F & string)[]) {
    if (!Object.prototype.hasOwnProperty.call(saved, k)) continue;
    const v = saved[k];
    const rule = rules[k];
    const ok =
      rule === "flag" ? typeof v === "boolean"
      : typeof v !== "string" ? false
      : rule === "text" ? true
      : rule === "date" ? v === "" || isDateTime(v)
      : rule.includes(v);
    if (ok) out[k] = v as F[typeof k];
  }
  return out;
}

/** Whether a view is filtered: any filter not at its default, text compared as it's searched (trimmed).
 *  `besides` names what isn't a filter, such as Tasks' sort, which is kept with them but filters nothing. */
export function isFiltered<F extends Filters>(f: F, none: F, besides: readonly (keyof F)[] = []): boolean {
  return (Object.keys(none) as (keyof F)[]).some((k) => {
    if (besides.includes(k)) return false;
    const a = f[k];
    const b = none[k];
    return typeof a === "string" && typeof b === "string" ? a.trim() !== b.trim() : a !== b;
  });
}

/** The columns a table shows as you last chose them: the saved ids that still exist, in the table's own
 *  order, once each. None of them existing (or nothing saved) gives null: the table's own columns. So at
 *  least one column always shows (U1.2's rule). */
export function readShownColumns(raw: unknown, ids: readonly string[]): string[] | null {
  if (!Array.isArray(raw)) return null;
  const shown = ids.filter((id) => raw.includes(id));
  return shown.length ? shown : null;
}

// U1.6, batch 3 (docs/U1-6-CUSTOMIZATION.md §4): an explorer's filters, remembered in your layout on the
// server as `filters:<view>`, and the line that says a view opened filtered as you left it.
import { useEffect, useId, useState } from "react";
import type { UiState } from "../api";
import { Button } from "../ui";
import { useUiState } from "./uiState";
import { isFiltered, readFilters, type FilterRules, type Filters } from "./viewPrefs";

type State<F> = { draft: F; filters: F; restored: boolean; settled: boolean };

/** A view's filters: those in force, and those being edited in its form.
 *  - It opens with the filters you last applied, once your layout is read. Until then `settled` is false
 *    and the list waits, so it never shows unfiltered first. If your layout can't be read, it opens
 *    unfiltered.
 *  - Applying saves them, and clearing saves the reset. A link's filters (`?status=`) are applied, so
 *    they're saved too; `?open=` leaves them alone.
 *  - `restored`: the filters in force are the ones you left, for the line that says so. It ends when you
 *    apply or clear. `besides` names what's kept with the filters but filters nothing (Tasks' sort). */
export function useRememberedFilters<F extends Filters>(view: string, none: F, rules: FilterRules<F>, besides: readonly (keyof F)[] = []) {
  const { ui, ready, save } = useUiState();
  const key = `filters:${view}` as const;
  const opened = (): State<F> => {
    const f = readFilters(ui?.[key], none, rules);
    return { draft: f, filters: f, restored: isFiltered(f, none, besides), settled: true };
  };
  const [s, setS] = useState<State<F>>(() => (ready ? opened() : { draft: none, filters: none, restored: false, settled: false }));
  useEffect(() => {
    // A link may have applied filters while your layout was being read: they stand.
    if (ready) setS((x) => (x.settled ? x : opened()));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [ready]);
  const apply = (f: F) => {
    setS({ draft: f, filters: f, restored: false, settled: true });
    save({ [key]: isFiltered(f, none) ? f : null } as Partial<UiState>);
  };
  return {
    draft: s.draft,
    setDraft: (draft: F) => setS((x) => ({ ...x, draft })),
    filters: s.filters,
    settled: s.settled,
    restored: s.restored,
    apply,
    clear: () => apply(none),
  };
}

/** The line under a view's filters when it opened filtered as you left it, with Clear. */
export function AsYouLeftIt({ restored, onClear, className = "" }: { restored: boolean; onClear: () => void; className?: string }) {
  const id = useId();
  if (!restored) return null;
  // The form's own Clear is beside it, so this one is described by the line.
  return (
    <p data-remembered-filters className={`m-0 flex flex-wrap items-center gap-x-2 gap-y-1 text-sm text-subtext ${className}`}>
      <span id={id}>Filtered as you left it.</span>
      <Button onClick={onClear} describedBy={id}>Clear</Button>
    </p>
  );
}

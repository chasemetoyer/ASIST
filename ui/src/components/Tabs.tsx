// U1.2: tabs (docs/U1-2-COMPONENTS.md; U1-A2). One tab stop: the selected tab. ← → move focus
// across the tabs (Home, End to the ends); Enter or Space opens the focused tab, since opening a
// panel can start work (a terminal starts a shell); Delete closes a closable one. Each tab is linked
// to its panel (`aria-controls`), and the panel to its tab.
import { useId, useRef, type HTMLAttributes, type KeyboardEvent, type ReactNode } from "react";
import { X } from "lucide-react";
import { cx } from "../cx";

export type Tab = { id: string; label: string; icon?: ReactNode };

export function useTabIds(prefix?: string) {
  const base = useId();
  return { tab: (id: string) => `${prefix ?? base}-tab-${id}`, panel: (id: string) => `${prefix ?? base}-panel-${id}` };
}

export function TabList({ label, tabs, value, onSelect, onClose, closeLabel, ids, className, tabClassName, ...rest }: {
  label: string;
  tabs: Tab[];
  value: string | null;
  onSelect: (id: string) => void;
  onClose?: (id: string) => void;
  /** The close button's accessible name, per tab. */
  closeLabel?: (tab: Tab) => string;
  ids: { tab: (id: string) => string; panel: (id: string) => string };
  className?: string;
  tabClassName?: (selected: boolean) => string;
} & Omit<HTMLAttributes<HTMLDivElement>, "role" | "aria-label" | "onSelect">) {
  const refs = useRef<Record<string, HTMLButtonElement | null>>({});
  const focusAt = (i: number) => {
    const t = tabs[(i + tabs.length) % tabs.length];
    if (t) refs.current[t.id]?.focus();
  };
  const onKeyDown = (e: KeyboardEvent<HTMLButtonElement>, i: number, t: Tab) => {
    const moves: Record<string, number> = { ArrowRight: i + 1, ArrowLeft: i - 1, Home: 0, End: tabs.length - 1 };
    if (e.key in moves) {
      e.preventDefault();
      focusAt(moves[e.key]);
    } else if (e.key === "Delete" && onClose) {
      e.preventDefault();
      onClose(t.id);
      focusAt(i === tabs.length - 1 ? i - 1 : i + 1);
    }
  };
  return (
    <div role="tablist" aria-label={label} className={className} {...rest}>
      {tabs.map((t, i) => {
        const selected = t.id === value;
        return (
          <div key={t.id} role="presentation" className={cx("group/tab flex shrink-0 items-center", tabClassName?.(selected))}>
            <button
              ref={(el) => { refs.current[t.id] = el; }}
              type="button"
              role="tab"
              id={ids.tab(t.id)}
              aria-selected={selected}
              aria-controls={selected ? ids.panel(t.id) : undefined}
              tabIndex={selected || (value === null && i === 0) ? 0 : -1}
              aria-keyshortcuts={onClose ? "Delete" : undefined}
              onClick={() => onSelect(t.id)}
              onKeyDown={(e) => onKeyDown(e, i, t)}
              className="flex items-center gap-1.5"
            >
              {t.icon}
              {t.label}
            </button>
            {onClose && (
              // The mouse's way to close; the keyboard's is Delete on the tab (aria-keyshortcuts). A tab
              // list may own only tabs, so this button is hidden from assistive technology.
              <button type="button" tabIndex={-1} aria-hidden="true" title={closeLabel ? closeLabel(t) : `Close ${t.label}`} data-close-tab={t.id} onClick={() => onClose(t.id)} className="ms-1.5 inline-flex size-5 items-center justify-center rounded text-subtext hover:bg-surface hover:text-text">
                <X size={13} aria-hidden="true" />
              </button>
            )}
          </div>
        );
      })}
    </div>
  );
}

/** A tab's panel, labelled by its tab. */
export function TabPanel({ id, ids, children, className }: { id: string; ids: { tab: (id: string) => string; panel: (id: string) => string }; children: ReactNode; className?: string }) {
  return (
    <div role="tabpanel" id={ids.panel(id)} aria-labelledby={ids.tab(id)} className={className}>
      {children}
    </div>
  );
}

// U1.2: the inspector frame (docs/U1-2-COMPONENTS.md; design system §7): its title and Close, the
// object's sections (facts, state or outcome, the why, relations) as its children, and the raw JSON
// one keystroke away: J shows or hides it while focus is in the inspector.
import { useState, type HTMLAttributes, type KeyboardEvent, type ReactNode } from "react";
import { cx } from "../cx";

export function Inspector({ label, title, onClose, raw, children, className, fill, ...rest }: {
  label: string;
  /** Inside the shell's inspector column (U1.3): it fills the column, whose width you set. */
  fill?: boolean;
  title: ReactNode;
  onClose: () => void;
  /** The object as the API gave it, for its raw JSON. */
  raw?: unknown;
  children: ReactNode;
  className?: string;
} & Omit<HTMLAttributes<HTMLElement>, "title">) {
  const [showRaw, setShowRaw] = useState(false);
  const onKeyDown = (e: KeyboardEvent<HTMLElement>) => {
    const typing = e.target instanceof HTMLInputElement || e.target instanceof HTMLTextAreaElement || e.target instanceof HTMLSelectElement;
    if (raw !== undefined && !typing && !e.metaKey && !e.ctrlKey && !e.altKey && (e.key === "j" || e.key === "J")) {
      e.preventDefault();
      setShowRaw((v) => !v);
    }
  };
  return (
    <aside aria-label={label} data-inspector onKeyDown={onKeyDown} className={cx("flex flex-col overflow-y-auto border-l border-border p-4 text-sm", fill ? "min-w-0 flex-1" : "w-[380px] shrink-0", className)} {...rest}>
      <div className="flex items-start justify-between gap-2">
        <h2 className="m-0 text-base font-semibold">{title}</h2>
        <button type="button" onClick={onClose} className="rounded border border-border px-2 py-0.5 text-xs hover:bg-surface">Close</button>
      </div>
      {children}
      {raw !== undefined && (
        <div className="mt-4">
          <button type="button" aria-expanded={showRaw} aria-keyshortcuts="J" onClick={() => setShowRaw((v) => !v)} className="rounded border border-border px-2 py-0.5 text-xs hover:bg-surface">
            {showRaw ? "Hide the raw JSON (J)" : "Show the raw JSON (J)"}
          </button>
          {/* Scrolled from the keyboard too (U1's gate, U1-A1). */}
          {showRaw && <pre data-raw role="region" tabIndex={0} aria-label="The raw JSON" className="mt-2 max-h-80 overflow-auto rounded bg-canvas p-2 font-mono text-xs whitespace-pre-wrap break-all">{JSON.stringify(raw, null, 2)}</pre>}
        </div>
      )}
    </aside>
  );
}

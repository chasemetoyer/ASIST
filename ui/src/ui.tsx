import type { DrawingName } from "./components/Drawings";
import type { ReactNode } from "react";
import { cx } from "./cx";
import { StateChip } from "./components/StateChip";
import { EmptyState } from "./components/States";

export { cx };

export function IconButton({ label, tip, pressed, onClick, children, disabled, className, tipAlign }: {
  label: string; tip?: string; pressed?: boolean; onClick?: () => void; children: ReactNode; disabled?: boolean; className?: string; tipAlign?: "end";
}) {
  return (
    <button
      type="button"
      aria-label={label}
      aria-pressed={pressed}
      data-tip={tip ?? label}
      data-tip-align={tipAlign}
      disabled={disabled}
      onClick={onClick}
      className={cx(
        "inline-flex size-8 shrink-0 items-center justify-center rounded-md text-subtext hover:bg-surface hover:text-text disabled:opacity-40",
        pressed && "bg-surface text-text",
        className,
      )}
    >
      {children}
    </button>
  );
}

export function Segmented<T extends string>({ label, options, value, onChange }: {
  label: string; options: { id: T; label: string; icon?: ReactNode }[]; value: T; onChange: (value: T) => void;
}) {
  return (
    <div role="group" aria-label={label} className="inline-flex shrink-0 rounded-md bg-surface p-0.5">
      {options.map((o) => (
        <button
          key={o.id}
          type="button"
          aria-pressed={value === o.id}
          onClick={() => onChange(o.id)}
          className={cx(
            "inline-flex items-center gap-1.5 rounded-[5px] px-3 py-1 text-sm",
            value === o.id ? "bg-background text-text shadow-[0_0_0_1px_var(--border-variant)]" : "text-subtext hover:text-text",
          )}
        >
          {o.icon}
          {o.label}
        </button>
      ))}
    </div>
  );
}

// Today's run words. An unknown status reads "Idle", as before U1.2.
const STATUS_LABEL: Record<string, string> = {
  done: "Done", running: "Running", queued: "Queued", failed: "Failed", cancelled: "Cancelled", interrupted: "Interrupted", idle: "Idle",
};

/** A run's status as a state chip (U1.2): today's words, Design A's glyphs (components/StateChip). */
export function StatusDot({ status, withLabel = true, className }: { status: string; withLabel?: boolean; className?: string }) {
  const known = STATUS_LABEL[status] ? status : "idle";
  return <StateChip status={known} label={STATUS_LABEL[known]} withLabel={withLabel} className={className} />;
}

export function PageHeader({ title, subtitle, action }: { title: string; subtitle?: string; action?: ReactNode }) {
  return (
    <header className="mb-6 flex items-start justify-between gap-6">
      <div className="min-w-0">
        <h1 className="m-0 text-display font-semibold tracking-tight">{title}</h1>
        {subtitle && <p className="mt-2 mb-0 text-base leading-relaxed text-text">{subtitle}</p>}
      </div>
      {action && <div className="mt-11 shrink-0">{action}</div>}
    </header>
  );
}

export function Button({ children, onClick, variant = "outline", disabled, type = "button", className, describedBy, wrap }: {
  children: ReactNode; onClick?: () => void; variant?: "outline" | "primary" | "ghost"; disabled?: boolean; type?: "button" | "submit"; className?: string;
  /** U1.4: the id of what explains it, such as why it needs you at the window. */
  describedBy?: string;
  /** U1.6: above 100% text, a long label may wrap, in a narrow pane; at 100% and below it's as it always was. */
  wrap?: boolean;
}) {
  return (
    <button
      type={type}
      disabled={disabled}
      aria-describedby={describedBy}
      onClick={onClick}
      className={cx(
        "inline-flex items-center gap-1.5 rounded-md px-3 text-sm disabled:opacity-50",
        wrap ? "h-8 whitespace-nowrap larger-text:h-auto larger-text:min-h-8 larger-text:py-1 larger-text:text-start larger-text:whitespace-normal" : "h-8 whitespace-nowrap",
        variant === "outline" && "border border-border text-text hover:bg-surface",
        variant === "primary" && "bg-primary text-primary-fg hover:opacity-90",
        variant === "ghost" && "text-subtext hover:bg-surface hover:text-text",
        className,
      )}
    >
      {children}
    </button>
  );
}

/** The MROS mark: its own identity, not the reference app's logo. */

/** An empty state (U1.2: components/States). */
export function Empty({ children, drawing }: { children: ReactNode; drawing?: DrawingName }) {
  return <EmptyState drawing={drawing}>{children}</EmptyState>;
}

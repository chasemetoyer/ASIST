// U1.2: the empty, loading and error states (docs/U1-2-COMPONENTS.md; design system §9). One
// sentence, and one action where there is one; an error shows its message as the server sent it.
import { Drawing, type DrawingName } from "./Drawings";
import { CircleAlert } from "lucide-react";
import type { ReactNode } from "react";
import { cx } from "../cx";

/** U1.5: with a drawing, the empty state stands for a whole view or pane: its drawing above, centred. */
export function EmptyState({ children, action, className, drawing }: { children: ReactNode; action?: ReactNode; className?: string; drawing?: DrawingName }) {
  return (
    <div data-state-kind="empty" className={cx("rounded-2xl border border-border px-6 py-5 text-base text-subtext", drawing && "flex flex-col items-center text-center", className)}>
      {drawing && <Drawing name={drawing} className="mb-3" />}
      {children}
      {action && <div className="mt-3">{action}</div>}
    </div>
  );
}

/** While something loads: said politely, not as an alert. */
export function LoadingState({ children = "Loading…", className }: { children?: ReactNode; className?: string }) {
  return <p role="status" data-state-kind="loading" className={cx("m-0 text-sm text-subtext", className)}>{children}</p>;
}

/** A failure's message, as the server or the request gave it; nothing when there is no error. U1.4: the
 *  words in the text color, after a hue mark (hues are marks, design system §5). */
export function ErrorState({ error, className }: { error: unknown; className?: string }) {
  if (!error) return null;
  const message = error instanceof Error ? error.message : String(error);
  return (
    <p role="alert" data-state-kind="error" className={cx("mt-1 mb-0 flex items-start gap-1.5 text-sm text-text", className)}>
      <CircleAlert size={14} aria-hidden="true" className="mt-0.5 shrink-0 text-red" />
      <span className="min-w-0">{message}</span>
    </p>
  );
}

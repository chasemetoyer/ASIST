// U1.4: an error in a line (docs/U1-4-VIEWS.md §1): the message in the text color, after a hue mark,
// since hues are marks and words keep the text colors (design system §5). The message is the
// server's, as it sent it.
import { CircleAlert } from "lucide-react";
import { cx } from "../cx";

export function InlineError({ error, className, small }: { error: unknown; className?: string; small?: boolean }) {
  if (!error) return null;
  const message = error instanceof Error ? error.message : String(error);
  return (
    <p role="alert" className={cx("m-0 flex items-start gap-1.5 text-text", small ? "text-xs" : "text-sm", className)}>
      <CircleAlert size={small ? 12 : 14} aria-hidden="true" className="mt-0.5 shrink-0 text-red" />
      <span className="min-w-0">{message}</span>
    </p>
  );
}

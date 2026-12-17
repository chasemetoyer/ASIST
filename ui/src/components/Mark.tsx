// U1.4: words after a mark (docs/U1-4-VIEWS.md §1; hues are marks): the hue is the icon's, and the
// words keep the text color. For notes that aren't a state, an outcome or an error: a sign-in that
// is set, a check that passed, a warning. "ok" is a check in the done color, which Design A draws in
// ink (the theme's green is that ink), so it reads by its shape; "warn" is amber, "bad" red.
import { CircleCheck, CircleX, TriangleAlert } from "lucide-react";
import type { ReactNode } from "react";
import { cx } from "../cx";

export type Tone = "ok" | "warn" | "bad";

export function Mark({ tone }: { tone: Tone }) {
  if (tone === "ok") return <CircleCheck size={12} aria-hidden="true" data-tone="ok" className="mt-0.5 shrink-0 text-green" />;
  if (tone === "warn") return <TriangleAlert size={12} aria-hidden="true" data-tone="warn" className="mt-0.5 shrink-0 text-amber" />;
  return <CircleX size={12} aria-hidden="true" data-tone="bad" className="mt-0.5 shrink-0 text-red" />;
}

/** Words after their mark. */
export function Marked({ tone, children, className, ...rest }: { tone: Tone; children: ReactNode; className?: string } & Record<`data-${string}`, string | undefined>) {
  return <span className={cx("inline-flex items-start gap-1", className)} {...rest}><Mark tone={tone} /><span className="min-w-0">{children}</span></span>;
}

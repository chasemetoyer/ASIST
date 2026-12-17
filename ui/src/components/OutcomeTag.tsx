// U1.2: an outcome tag (docs/U1-2-COMPONENTS.md; design system §2.4, §5): a small-caps word on a
// tinted ground with a side bar, both in the outcome's hue; the word in the text color; a lock on
// pre-registered. A tag never takes a status token: a refuted hypothesis is never a failure.
import { Lock } from "lucide-react";
import type { HTMLAttributes, ReactNode } from "react";
import { cx } from "../cx";

export const OUTCOMES = ["pre-registered", "supported", "refuted", "inconclusive", "exploratory"] as const;
export type Outcome = (typeof OUTCOMES)[number];
export const isOutcome = (s: string): s is Outcome => (OUTCOMES as readonly string[]).includes(s);

export function OutcomeTag({ outcome, children, className, ...rest }: { outcome: string; children: ReactNode; className?: string } & HTMLAttributes<HTMLSpanElement>) {
  if (!isOutcome(outcome)) {
    return <span data-outcome="unknown" className={cx("inline-block rounded border border-border px-1.5 text-xs text-text", className)} {...rest}>{children}</span>;
  }
  return (
    <span
      data-outcome={outcome}
      className={cx("inline-flex items-center gap-1 rounded-sm border-s-[3px] px-1.5 text-xs leading-5 text-text [font-variant-caps:all-small-caps] tracking-wide", className)}
      style={{ borderInlineStartColor: `var(--outcome-${outcome})`, background: `var(--outcome-${outcome}-tint)` }}
      {...rest}
    >
      {outcome === "pre-registered" && <Lock size={10} aria-hidden="true" />}
      {children}
    </span>
  );
}

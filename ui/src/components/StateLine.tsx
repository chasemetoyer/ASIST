// U2.7 (docs/U2-7-CONSISTENCY.md §2): the page template's second line, the page's state in one line, from one
// component, so every page's line has the same type: 16 px, in the text color. Its margins are the page's own.
import type { ReactNode } from "react";
import { cx } from "../cx";

export function StateLine({ children, className = "mt-0 mb-4" }: { children: ReactNode; className?: string }) {
  return <p className={cx(className, "text-base text-text")} data-state-line>{children}</p>;
}

// U1.2: the page section, the card and the list row (docs/U1-2-COMPONENTS.md), today re-written on
// each page. Hairlines are decoration; a control's own boundary uses the control border (3:1).
import type { HTMLAttributes, ReactNode } from "react";
import { cx } from "../cx";

/** A page section: its title, an aside (a count, an action), and its body. */
export function Section({ title, aside, children, className, ...rest }: { title: ReactNode; aside?: ReactNode; children: ReactNode; className?: string } & Omit<HTMLAttributes<HTMLElement>, "title">) {
  return (
    <section className={cx("rounded-2xl border border-border px-6 py-4", className)} {...rest}>
      <div className="mb-3 flex items-center justify-between gap-4">
        <h3 className="m-0 text-base font-semibold">{title}</h3>
        {aside}
      </div>
      {children}
    </section>
  );
}

/** A bordered card inside a section. */
export function Card({ children, className, ...rest }: { children: ReactNode; className?: string } & HTMLAttributes<HTMLDivElement>) {
  return <div className={cx("rounded-xl border border-border-variant px-4 py-3", className)} {...rest}>{children}</div>;
}

/** A list row: its items in a line, a hairline between rows. */
export function Row({ children, className, ...rest }: { children: ReactNode; className?: string } & HTMLAttributes<HTMLLIElement>) {
  return <li className={cx("flex items-center gap-4 border-b border-border-variant px-5 py-3 last:border-b-0", className)} {...rest}>{children}</li>;
}

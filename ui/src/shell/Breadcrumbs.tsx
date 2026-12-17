// U1.3: where you are (docs/U1-3-SHELL.md §4): group › page, and the inspected object last while an
// inspector is open. Groups aren't pages, so their step is plain text; the page's step, while an
// inspector is open, closes it. The current step carries aria-current.
import { Fragment } from "react";
import { navigate, type Route } from "../router";
import { runCommand } from "./commands";
import { useInspected } from "./inspected";
import { groupOf, PAGE_LABEL } from "./nav";

type Step = { label: string; go?: () => void };

export function pageSteps(route: Route & { kind: "page" }, inspected: string | null): Step[] {
  // U2.1: a page in no group (the Overview) is its own trail.
  const group = groupOf(route.page);
  const steps: Step[] = group ? [{ label: group.label }] : [];
  if (route.page === "instances") steps.push({ label: PAGE_LABEL.compute, go: () => navigate("/compute") });
  steps.push({ label: PAGE_LABEL[route.page], go: inspected ? () => runCommand("close-inspector") : undefined });
  if (inspected) steps.push({ label: inspected });
  return steps;
}

export function Breadcrumbs({ route }: { route: Route & { kind: "page" } }) {
  const inspected = useInspected();
  return <Trail steps={pageSteps(route, inspected)} />;
}

export function Trail({ steps, last }: { steps: Step[]; last?: React.ReactNode }) {
  return (
    <nav aria-label="Breadcrumb" className="min-w-0">
      <ol className="m-0 flex min-w-0 list-none items-center gap-1.5 p-0 text-sm text-subtext">
        {steps.map((s, i) => {
          const current = i === steps.length - 1 && !last;
          return (
            <Fragment key={i}>
              {i > 0 && <li aria-hidden="true" className="select-none">›</li>}
              {/* U1.6: above 100% text, the crumbs before the current one yield first (shrinking four times
                  as fast), each cut with its own ellipsis, so the page you're on keeps its name. */}
              <li className={current ? "min-w-0 truncate text-text" : "shrink-0 larger-text:flex larger-text:min-w-0 larger-text:shrink-[4]"} aria-current={current ? "page" : undefined}>
                {s.go && !current ? <button type="button" onClick={s.go} className="rounded px-0.5 hover:bg-surface hover:text-text larger-text:min-w-0 larger-text:truncate">{s.label}</button> : current ? s.label : <span className="larger-text:min-w-0 larger-text:truncate">{s.label}</span>}
              </li>
            </Fragment>
          );
        })}
        {last && (
          <>
            <li aria-hidden="true" className="select-none">›</li>
            <li aria-current="page" className="min-w-0 truncate">{last}</li>
          </>
        )}
      </ol>
    </nav>
  );
}

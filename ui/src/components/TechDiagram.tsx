// U1.2: the technical diagram primitive (docs/U1-2-COMPONENTS.md; design system §7, §2.4): hairline
// boxes, crisp for what has happened and dashed for what is planned; each stage's state as its chip;
// small-caps mono labels; drawn from the state it is given (a plan's stages, a run's shards).
// U2.1 (docs/U2-1-OVERVIEW.md §2): a compact form for the Overview's workflow strip: each stage a glyph on
// one line, its label above or below by turns, two slots wide, so labels don't collide (stripLabels.ts); the
// current stage's label four slots wide and bold, in the text color (its glyph carries the state's hue: Design A,
// hues are marks), the labels it would touch hidden; and each stage's name and state in words for screen readers.
// The boxed form is unchanged.
import { StateChip } from "./StateChip";
import { labelBoxes } from "./stripLabels";
import { cx } from "../cx";

export type DiagramStage = { id: string; label: string; status: string; statusLabel: string; planned: boolean };

export function TechDiagram({ label, stages, compact = false }: { label: string; stages: DiagramStage[]; compact?: boolean }) {
  if (compact) return <CompactDiagram label={label} stages={stages} />;
  return (
    <ol aria-label={label} className="m-0 flex list-none flex-wrap items-center gap-2 p-0">
      {stages.map((s, i) => (
        <li key={s.id} className="flex items-center gap-2" data-stage={s.id} data-planned={s.planned}>
          <div className={cx("rounded border px-2.5 py-1.5", s.planned ? "border-dashed border-border" : "border-solid border-text")}>
            <div className="font-mono text-xs tracking-wide text-subtext [font-variant-caps:all-small-caps]">{s.label}</div>
            <StateChip status={s.status} label={s.statusLabel} className="text-xs" />
          </div>
          {i < stages.length - 1 && <span aria-hidden="true" className={cx("w-6 border-t", stages[i + 1].planned ? "border-dashed border-border" : "border-text")} />}
        </li>
      ))}
    </ol>
  );
}

/** The current stage: neither done nor still to come. */
const isCurrent = (s: DiagramStage) => !s.planned && s.status !== "done";

function CompactDiagram({ label, stages }: { label: string; stages: DiagramStage[] }) {
  const boxes = labelBoxes(stages.length, stages.findIndex(isCurrent));
  return (
    <ol aria-label={label} className="m-0 flex list-none items-start p-0" data-compact>
      {stages.map((s, i) => {
        const current = isCurrent(s);
        const box = boxes[i];
        // Placed in slots of this stage's width: its box may reach over its neighbors', never over its row's labels.
        const text = box.hidden ? null : (
          <span
            className={cx("absolute top-0 block h-4 truncate px-0.5 text-xs leading-4", box.align === "start" ? "text-start" : box.align === "end" ? "text-end" : "text-center", current ? "font-semibold text-text" : "text-subtext")}
            style={{ left: `${(box.left - i) * 100}%`, width: `${box.width * 100}%` }}
            data-label={s.id}
            data-current-label={current || undefined}
          >
            {s.label}
          </span>
        );
        return (
          <li key={s.id} className="relative flex min-w-0 flex-1 flex-col items-center" data-stage={s.id} data-planned={s.planned} data-status={s.status}>
            <span aria-hidden="true" className="relative block h-4 w-full">{i % 2 ? text : null}</span>
            <span className="relative my-0.5 flex h-4 w-full items-center justify-center">
              {i > 0 && <span aria-hidden="true" className={cx("absolute top-1/2 right-1/2 left-[-50%] border-t", s.planned ? "border-dashed border-border" : "border-text")} />}
              <span className="relative z-10 flex rounded-full bg-background p-0.5 [&_svg]:h-3 [&_svg]:w-3">
                <StateChip status={s.status} label={s.statusLabel} withLabel={false} />
              </span>
              <span className="sr-only">{s.label}: {s.statusLabel}</span>
            </span>
            <span aria-hidden="true" className="relative block h-4 w-full">{i % 2 ? null : text}</span>
          </li>
        );
      })}
    </ol>
  );
}

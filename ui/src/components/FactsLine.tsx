// U1.2: a statement's facts, and a claim's evidence chip (docs/U1-2-COMPONENTS.md; design system
// §2.2, §2.4). Origin, verification, standing and authorization, each apart, each by a mark or a word
// in the text colors and never by a hue. A model's judgment is a balance, never a seal.
import { BadgeCheck, BadgeX, KeyRound, PenTool, Quote, Scale } from "lucide-react";
import type { ReactNode } from "react";
import { cx } from "../cx";

export type FactKind = "origin" | "check" | "judgment" | "review" | "standing" | "card";
export type Fact = { label: string; kind: FactKind; passed?: boolean; agent?: boolean };

/** A fact's mark: seal or broken seal (an MROS check), balance (a model judgment), pen nib (your
 *  review), quote mark (an agent's review), key (an authorization). Decorative: the words say it. */
function Mark({ fact }: { fact: Fact }) {
  const p = { size: 12, "aria-hidden": true as const, className: "me-1 inline-block align-[-2px]" };
  if (fact.kind === "check") return fact.passed === false ? <BadgeX {...p} data-mark="broken-seal" /> : <BadgeCheck {...p} data-mark="seal" />;
  if (fact.kind === "judgment") return <Scale {...p} data-mark="balance" />;
  if (fact.kind === "review") return fact.agent ? <Quote {...p} data-mark="quote" /> : <PenTool {...p} data-mark="pen" />;
  if (fact.kind === "card") return <KeyRound {...p} data-mark="key" />;
  return null;
}

/** The facts under a statement, in today's words, each with its mark, joined by " · ". */
export function FactsLine({ facts, extra, className, ...rest }: { facts: Fact[]; extra?: ReactNode; className?: string } & Record<`data-${string}`, string | boolean | undefined>) {
  return (
    <span data-facts-line className={cx("inline text-subtext", className)} {...rest}>
      {facts.map((f, i) => (
        <span key={`${f.kind}-${i}`}>
          {i > 0 && " · "}
          <span data-fact={f.kind}>
            <Mark fact={f} />
            {f.label}
          </span>
        </span>
      ))}
      {extra}
    </span>
  );
}

/** A claim as a chip: its short id, then its standing, its MROS check, the judge's judgment and your
 *  review, each apart, in words, with the full text on hover. */
export function EvidenceChip({ id, title, standing, check, judgment, review }: {
  id: string; title?: string; standing?: string; check?: { passed: boolean }; judgment?: string; review?: string;
}) {
  return (
    <span title={title} data-evidence-chip={id} className="me-1 inline-flex items-center gap-1 rounded border border-border px-1 text-xs text-text">
      <span className="font-mono">{id}</span>
      {standing && <span className="text-subtext">{standing}</span>}
      {check && (check.passed ? <BadgeCheck size={11} aria-label="MROS check passed" role="img" /> : <BadgeX size={11} aria-label="MROS check failed" role="img" />)}
      {judgment && <span className="inline-flex items-center gap-0.5 text-subtext"><Scale size={11} aria-hidden="true" />{judgment}</span>}
      {review && <span className="inline-flex items-center gap-0.5 text-subtext"><PenTool size={11} aria-hidden="true" />{review}</span>}
    </span>
  );
}

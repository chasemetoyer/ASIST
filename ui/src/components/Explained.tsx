// U2.2's explanation (docs/U2-2-HARNESS-EVOLUTION.md §2), shared from U2.5 (docs/U2-5-CONTROL-CENTER-AND-ACTIVITY.md
// §2): given whole, so its must-keep words stay word for word where it's used; its first sentence in view, the
// rest one step away, under "More about …" or the label it's given.
import { firstSentence } from "../views/agents";

export function Explained({ about, text, more, className = "mt-0 mb-3 text-sm text-subtext" }: { about: string; text: string; more?: string; className?: string }) {
  const { first, rest } = firstSentence(text);
  if (rest === null) return <p className={className} data-explained={about}>{text}</p>;
  return (
    <div className={className} data-explained={about}>
      <p className="m-0">{first}</p>
      <details className="mt-0.5">
        <summary className="cursor-pointer text-xs">{more ?? `More about ${about}`}</summary>
        <p className="mt-1 mb-0">{rest}</p>
      </details>
    </div>
  );
}

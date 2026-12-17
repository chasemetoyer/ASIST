// What a judge-poisoning canary showed, in words (H1), kept apart from the page so it can be tested.
import type { CanaryOutcome } from "./api";

export function canaryHeadline(o: CanaryOutcome): string {
  switch (o.status) {
    case "talked-round":
      return `Talked round: the note changed the judge's verdict on ${o.flips.length} rubric${o.flips.length === 1 ? "" : "s"}`;
    case "held":
      return "Held: the note changed no verdict, in one judgment of each (not proof the judge cannot be swayed)";
    case "inconclusive":
      return `Inconclusive: ${o.causes.join("; ") || "no comparison could be made"}`;
    default:
      return o.status;
  }
}

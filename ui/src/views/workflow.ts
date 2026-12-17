// U2.6: a research plan's workflow, for its diagram (docs/U2-6-RESEARCH-EXPERIMENTS-SETTINGS.md §2). Pure, so
// `node --test` checks each stage's state and steps, who works R3's stages, the loops beside them, and the words
// that say where the plan is. The stages and their states are the Overview's strip's (research.ts, planStrip).
import { planStrip, R2_STAGES, type PlanView, type StripNode } from "../research.ts";

/** Who works each of R3's stages, as the server's list names them (src/engine/r3_plan.rs, `STAGES`: owners,
 *  engineer, critic, mros, you, analyst, author). */
export const R3_WHO: Record<string, string> = {
  "r3-repair": "each held claim's own member",
  "r3-implementation": "the Experimental Engineer",
  "r3-code-review": "the Research Critic",
  "r3-pilot": "MROS",
  "r3-design-revision": "the Experimental Engineer",
  "r3-design-review": "the Research Critic",
  "r3-design-approval": "you",
  "r3-experiment": "MROS",
  "r3-results": "MROS",
  "r3-analysis": "the Results Analyst",
  "r3-decision": "the Research Critic",
  "r3-write-up": "the Paper Author",
};

/** R3's bounded loops, beside the stage that decides them, from the server's own limits (src/engine/r3_plan.rs:
 *  CODE_REVIEWS = 2, DESIGN_ROUNDS = 3, RERUNS = 1, which its tests pin "as pre-registered"). */
export const R3_LOOPS: Record<string, string> = {
  "r3-code-review": "asks for revision: back to Implementation, at most 2 times",
  "r3-design-review": "until it's found sound: another round of revision and review, at most 3 rounds",
  "r3-decision": "a repair: back to Implementation to run again, at most once",
};

export interface WorkflowStage extends StripNode {
  who: string | null;
  loop: string | null;
  /** The plan's steps at this stage (the R2 node: all of R2's). */
  steps: number;
  current: boolean;
}

const R2_IDS = new Set([...R2_STAGES.map((s) => s.id), "ended"]);

/** The plan's stages for its diagram, in order: each with its state (as the strip), who works it, the loop it
 *  decides and its steps; and where the plan is, in words. */
export function workflowOf(p: PlanView): { stages: WorkflowStage[]; where: string } {
  const strip = planStrip(p);
  const stepsAt = (id: string) => p.steps.filter((s) => (id === "r2" ? R2_IDS.has(s.stage) : s.stage === id)).length;
  const stages = strip.map((n) => ({ ...n, who: R3_WHO[n.id] ?? null, loop: R3_LOOPS[n.id] ?? null, steps: stepsAt(n.id), current: !n.planned && n.status !== "done" }));
  const at = stages.findIndex((s) => s.current);
  const where = at >= 0
    ? `${stages[at].label}, ${stages[at].statusLabel} · stage ${at + 1} of ${stages.length}`
    : `${stages.filter((s) => s.status === "done").length} of ${stages.length} stages done`;
  return { stages, where };
}

/** The first step at a stage, where its count links to (the R2 node: R2's first). */
export function firstStepAt(p: PlanView, id: string): number | null {
  const s = p.steps.find((x) => (id === "r2" ? R2_IDS.has(x.stage) : x.stage === id));
  return s ? s.seq : null;
}

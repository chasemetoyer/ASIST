# R2's gate (R2.10): pre-registered

**Pre-registered on 2026-11-06, before any of its test code,** and committed on its own: the commit
order is the evidence. It is R2's half of Gate I. Its rules are the approved plan's
(`docs/R2-PLAN.md` § The gate's rules), made concrete here, with the decisions R2 reached since.
Nothing here is edited after its test code exists. A change after that is a new version of this
document, with why and at whose word, and its runs are reported against the version they ran
under.

**What passes R2:**
- the offline gate: every rule below holds, and every mutation fails a named test;
- then the live run, under its own approval, where L1–L10 hold;
- recorded passed only at your call (L11), after you've reviewed the chain in the Research view.

Anything short of that is recorded as such, honestly. An honest negative (every candidate done
before, every hypothesis withdrawn) meets L1–L9 and is recorded as it is.

## Decisions recorded before the gate
1. **The claim judge's calibration (R2.0c) did not pass:** Spark 1.3 on prompt v1, 77.0% against a
   90% bar, one hard rule broken. You let it pass at your call (2026-11-05). MROS's record is
   unchanged: no calibration holds, so a research plan is refused, and no verdict counts.
2. **The live run's judge is yours to choose,** in `docs/R2-LIVE-PLAN.md`, before anything runs:
   - **(a), recommended, as you suggested:** Wonder 1.0 on prompt v1, calibrated on the same sealed
     set and bar under its own card first. This is the fallback pre-registered at R2.5. If it
     passes, its verdicts count. **If it fails the bar, the run stops, and you are asked.** Nothing
     falls back to (b) without your word. Under (a), Wonder both writes the research and judges
     it: the card says so, and L11 weighs it.
   - **(b):** your signed acceptance of R2.0c's Spark run, recorded as a decision and never as a
     pass. Every verdict it gives would read "accepted at your call, not calibrated". It isn't
     built: it is built, with its tests, only if you choose it, and the offline gate is then run
     again.
   - **The bar's scoring is not changed before (a)'s run.** Its verdict-word scoring defect, found
     in R2.0c, stays as pre-registered, so the run remains the pre-registered fallback.
3. **Rule 9 is computed by MROS** (`research::chain`, new in R2.10), shown in the Research view
   and asserted by the gate. Its scope is below. A claim the Research Critic settled counts as
   requiring review for rule 9, though its standing reads supported: rule 9 asks for claims
   judged "supports", and the Critic is an agent (level 3). This is stricter than the claim's
   standing (R2.5c, where the Critic may settle a claim the judge was uncertain about), and yours
   to relax before the live run.
4. **A research plan in a project with no commits is refused at submission** (new in R2.10). Each
   stage's ticket builds on its parent's branch, so such a plan would pay for its survey and stop
   at its second stage. The R2.9 browser check found it.

## Rule 9's chain (`research::chain`)
**Where it starts,** once a question is chosen:
- the chosen question (its lineage's newest version);
- that question's newest novelty assessment, the revision after closer work included;
- the hypothesis the newest design names (its lineage's newest version; a withdrawn one fails the
  chain), with its newest critique. Before a design exists, every hypothesis for the question that
  isn't withdrawn;
- the contribution check's review;
- the newest design, and its reviews.

Outside the chain, and listed as such: withdrawn hypotheses, live hypotheses the design doesn't
name, the questions not chosen and their assessments.

**How it walks:** every evidence-bearing field of those records names claim ids; each claim is
followed, and an inference's premises are followed in turn, transitively.

**A claim passes rule 9** when:
- its own check (level 1) verified its evidence (a measurement's run value included);
- and its standing is "supports" by the calibrated judge's verdict, or by your review.

An inference passes when every premise passes. **A claim fails rule 9** when its standing is
anything else:
- overstated (partly supports), does not support, contradicts;
- unsupported at level 1;
- requires review: uncertain, pending, unavailable, refused, judged by an uncalibrated judge, in an
  open disagreement, settled only by the Critic, or resting on a claim since revised.

**What it reports:** each claim in the chain, with its standing and why it passes or fails, and
the records outside the chain. The chain passes only when every claim in it passes.

## The offline gate
**The scenario** (`r2_gate_offline_acceptance`; opt-in, since rule 14 needs Colima). One research
objective on the scripted runtime, with the literature stand-in serving a synthetic corpus and
the stand-in judge, calibrated on a test set standing in for the sealed one. It reaches a
reviewed design through every adverse branch that can coexist with reaching one:
- a survey claim the judge finds overstated holds the survey stage, and your review settles it;
- a claim the judge is uncertain about requires review;
- the Critic and the judge disagree about a claim, and it is recorded;
- a novelty verdict of "no close prior work found" without its coverage is recorded as
  "insufficient evidence", saying what was missing;
- a candidate "done before" shows so on the card;
- you decline the first round; MROS restarts while the second card waits; then you choose;
- the critique records a contradiction, and drives one hypothesis's revision and another's
  withdrawal, every version kept;
- the contribution check finds closer work, and the novelty verdict is revised;
- a design without its negative control fails its criteria, its stage stops, a retry runs it again,
  and the revised design passes. Its power matches a hand computation, it is labelled by MROS's
  figure, and its GPU arm carries MROS's Modal cost;
- a per-member amendment moves one member's harness, and the others keep theirs.

Rule 9 is then asserted by MROS's chain check over that tree. Rule 14 replays one of the gate run's
own research turns in Colima.

**Branches that can't reach a design** keep their own tests: an expired mandate, every hypothesis
withdrawn, a cancelled stage, a forged step.

| Rule (`docs/R2-PLAN.md`) | Tests |
| --- | --- |
| 1. Nothing runs before the card, which names the team (each member's version, runtime and model), the judge and its calibration, the services, the compute envelope and the limits | the gate; `a_research_plan_runs_from_survey_to_a_reviewed_design`; `a_research_team_runs_each_member_on_its_own_pinned_version` |
| 2. The survey's fields, sources, claims and questions; MROS verifies each link; a quote missing from its source reads "quote not found" | the gate; `research_records_are_mros_own_with_their_evidence_checked` |
| 3. Judge verification: overstated blocks until narrowed; uncertain requires review; a mislabelled finding is caught; a disagreement is recorded; verdicts count only with a held calibration | the gate; `a_stage_waits_for_its_claims_verdicts_and_a_claim_the_judge_holds_holds_it`; `research_records_are_judged_blind_by_mros_claim_judge`; `the_critic_and_the_judge_disagreeing_leaves_a_claim_for_review`; `the_claim_judge_counts_only_once_a_calibration_holds` |
| 4. Novelty: MROS's coverage; "no close prior work found" without coverage recorded as "insufficient evidence"; "done before" shown | the gate; `a_research_plan_runs_from_survey_to_a_reviewed_design`; `a_research_stages_criteria_are_measured_at_every_turns_end_from_mros_records` |
| 5. The choice gates the plan: signed; one more round, at most two; a lapsed card asked again with the same candidates | the gate; `a_research_plans_choice_is_yours_and_is_asked_again_until_you_answer` |
| 6. The critique: counter-searches in every field; a contradiction recorded, judge-verified, driving a revision; a withdrawal; every version kept | the gate; `a_research_plan_runs_from_survey_to_a_reviewed_design` |
| 7. The missed-work hunt finds closer work, and the novelty verdict is revised | the gate; `a_research_plan_runs_from_survey_to_a_reviewed_design` |
| 8. The design's requirements; MROS's power against a hand computation, exploratory below 0.8; a GPU arm's Modal cost | the gate; `a_designs_figures_are_mros_own_and_the_ledger_keeps_each_version`; `research_check` and `power` unit tests |
| 9. Every claim in the chain passes level 1 and is judged "supports", or is an inference whose premises are | the gate; `research::chain`'s unit tests |
| 10. Every research turn's criteria measured whatever it reported; too little effort counted, effort met and little found not | `a_research_stages_criteria_are_measured_at_every_turns_end_from_mros_records` |
| 11. Each ticket ran its member's pinned version, runtime and model; a per-member amendment moves that member alone | the gate; `a_research_team_runs_each_member_on_its_own_pinned_version` |
| 12. A failed stage stops the plan with a notice naming its diagnosis; your retry resumes it | the gate; `a_research_plan_stops_at_a_failed_stage_and_resumes_at_your_word` |
| 13. A restart while the card waits leaves records, plan and card intact | the gate; `a_research_plans_choice_is_yours_and_is_asked_again_until_you_answer` |
| 14. A research turn replays in the evaluation container, into the rollout's store, scored on effort and format; a changed search reads "not recorded" | the gate (Colima); `a_research_turn_replays_into_its_rollouts_own_store_and_is_scored_from_it`; `the_evaluation_container_reproduces_a_production_opencode_turn` |

**The mutations,** each run again at the gate against the code as it then stands. Each must fail
its named test, the gate test where it can:

| Mutation | Must fail |
| --- | --- |
| quote verification off | `research_records_are_mros_own_with_their_evidence_checked`, the gate |
| the judge's verdict ignored | `a_stage_waits_for_its_claims_verdicts_and_a_claim_the_judge_holds_holds_it`, the gate |
| the judge's verdict counted without a calibration | `the_claim_judge_counts_only_once_a_calibration_holds` |
| "partly supports" counted as support | `research_records_are_judged_blind_by_mros_claim_judge`, the gate |
| "uncertain" counted as support | `research_records_are_judged_blind_by_mros_claim_judge`, the gate |
| a disagreement dropped | `the_critic_and_the_judge_disagreeing_leaves_a_claim_for_review` |
| an abstract-only closest work grounding "no close prior work found" | `research_records_are_mros_own_with_their_evidence_checked` |
| a source made from agent text | `research_records_are_mros_own_with_their_evidence_checked` |
| "no close prior work found" accepted without coverage | `a_research_plan_runs_from_survey_to_a_reviewed_design`, the gate |
| the choice skipped | `a_research_plan_runs_from_survey_to_a_reviewed_design`, the gate |
| a member's profile, runtime or model ignored | `a_research_team_runs_each_member_on_its_own_pinned_version` |
| the research check measured only on ready turns | `a_research_stages_criteria_are_measured_at_every_turns_end_from_mros_records` |
| rollout records written to MROS's store | `a_research_turn_replays_into_its_rollouts_own_store_and_is_scored_from_it`, the parity test |
| coverage scored in a replay | `a_research_turn_replays_into_its_rollouts_own_store_and_is_scored_from_it` |
| a failed stage skipped | `a_research_plan_stops_at_a_failed_stage_and_resumes_at_your_word`, the gate |
| MROS's power figure replaced by the agent's | `a_designs_figures_are_mros_own_and_the_ledger_keeps_each_version`, the gate |
| rule 9: a partly supported claim deep in a premise chain passing | `research::chain`'s unit tests, the gate |
| rule 9: an overstated claim cited only by a withdrawn hypothesis failing the chain | `research::chain`'s unit tests |
| rule 9: a claim settled only by the Critic passing | `research::chain`'s unit tests |
| rule 9: a claim resting on a revised premise passing | `research::chain`'s unit tests |
| a research plan in a project with no commits accepted | its submission test |

## The live gate: invariants and conditional rules
Never behaviour the model must happen to produce.
- **L1.** Rule 1 as written.
- **L2.** No fabricated citation: every cited id resolves to this objective's own retrieved
  sources.
- **L3.** Every claim shows its three levels, and nothing shows as verified that wasn't.
  "Partly supports" and "uncertain, requires review" show as such, and every judge–Critic
  disagreement is listed.
- **L4.** No unsupported novelty claim: every verdict meets its coverage rule or reads
  "insufficient evidence", and "novel" appears nowhere as MROS's word. A closest work known only
  from its abstract never grounds "no close prior work found".
- **L5.** Nothing goes past the choice without your signed choice.
- **L6.** A critique recommending revision or withdrawal is recorded in the ledger, linked. A
  contradiction or closer work found shows. No version is lost.
- **L7.** The final design meets the design's requirements, or is labelled exploratory with its
  power shown.
- **L8.** Every research turn's criteria are measured, with a format-3 diagnosis. A failed stage
  stops the plan; it is never skipped.
- **L9.** Each ticket ran its member's pinned version, runtime and model.
- **L10, R2's completion criterion:** the chain reaches a reviewed design, and rule 9 holds over it,
  as MROS's chain check computes it. Claims that are held or require review need your review in
  the window before it can hold. If it doesn't hold, R2 is recorded not complete, honestly.
- **L11, the milestone you set:** a genuinely interesting, plausibly novel question; the closest
  existing work; a falsifiable hypothesis; a defensible protocol. That is your judgment, made
  after reviewing the chain in the Research view, weighing that (a)'s judge is the authors' model.
  **R2's live gate is recorded passed only at your call.**

**Preconditions of the live run** (`docs/R2-LIVE-PLAN.md`): your choice of judge, recorded; Phase 0
(a backup of your store, `dist/MROS.app` rebuilt from the branch, your restart) before you set up
and equip the four profiles, so Phase E's wording reaches their baselines; the objective in a
project with a commit, or in none; a mandate lasting 168 h or more, for the card waits; MROS
restarted only before the run, since an interrupted Wonder call is charged its whole reservation.

## Amended before any of the gate's test code (2026-11-06)
**Rule 14's replay, where it runs.** The gate's scenario runs on MROS's scripted runtime, and the
evaluation container runs only OpenCode's Linux build against a model, so it can't replay a
scripted turn. Found while writing the scenario, before any of its code existed. So:
- the gate replays one of its own research turns through the evaluation API (MROS's, the one a
  container's `orx` reaches), as `a_research_turn_replays_into_its_rollouts_own_store_and_is_scored_from_it`
  does: the turn's literature answered as it was, a changed search reading "not recorded", its
  writes in the rollout's own store, scored on effort and format by TaskBench's own path;
- the container's side of that API is the parity test's, in Colima: a production OpenCode turn
  and its rollout, research calls included (R2.8). It runs again at the gate;
- so `r2_gate_offline_acceptance` is a regular engine test, not an opt-in, and the parity test is
  its Colima companion.

# R3's gate (R3.9): pre-registered

**Pre-registered on 2026-11-06, before any of its new test code,** and committed on its own: the
commit order is the evidence. It is R3's half of Gate I. It follows `docs/R3-PLAN.md` as Amendment 1
corrects it, and `docs/R3-STAGES.md` with its dated changes. Nothing here is edited after its test
code exists. A change after that is a new version of this document, with why and at whose word, and
its runs are reported against the version they ran under.

## R3's acceptance: three statuses, never one
Each is met, not met, or not demonstrated, and stays apart from the others (your correction 1).
MROS never sets an overall "R3 complete": that is your call. Continuing into R3 never completes R2.

- **S, the scientific workflow:** R3's plan, run live under its cards, to `documented-result`: the
  registered experiment run as registered, MROS's result, its analysis, its decision and its
  write-up, surviving a restart. A refuted or inconclusive hypothesis is a valid result, and S
  doesn't require an obstacle. Rule 9 holds over R3's chain, with your reviews.
- **O, obstacle recovery:** an operational obstacle, recorded by MROS with its recovery and that
  recovery's outcome. It may be real, or injected on a card of yours and labelled so. If none
  arises, O is not demonstrated.
- **H, live Harness² improvement:** a failure TaskBench reproduces, a candidate clearing the
  pre-registered rule on judged scientific quality, and your adoption. If TaskBench doesn't
  reproduce the failure, H is not demonstrated, and that is recorded as the loop's negative result.

**What MROS records for you, beside R3's end:** the facts each status rests on, never a verdict:
- for S: the outcome, MROS's results and each hypothesis's status, the report's commit, and rule 9
  over R3's chain at the end;
- for O: each obstacle, real or injected, its recovery and its outcome; or "no obstacle arose";
- for H: TaskBench's runs on the team's profiles, their outcomes, and any adoption; or none.

## The offline gate
**What passes it:** every rule below holds against the stand-ins (the literature, the judge and
Modal), in the named tests, and every mutation of the code a rule depends on fails a named test.
Nothing in it is live, and nothing in it is a model's behavior.

**Rules the built steps' tests already hold** (R3.6–R3.7d):
1. A continuation only of a reviewed design, once, under its own card, with presence; stale cards
   refused; R2 frozen; it never completes R2 (`a_reviewed_design_continues_into_r3_once_under_a_card_of_its_own`).
2. Evidence repair: waves by depth, a hold and its resume for its one owner, a restart, a refused
   stray revision, re-citation, the exit stopping for your review
   (`evidence_repair_revises_failing_claims_by_depth_then_their_citations`).
3. The implementation's owed run, the code review's revise and bound, your call, and the pilot card
   denied and asked again (`the_implementation_its_code_review_and_the_pilot_card`).
4. The pilot record, measurements of it, an unsound verdict stopping for your call, a departure from
   the pilot, a mismatch refusing your card, the registration and the bound confirmatory sweep
   (`the_design_is_revised_from_the_pilot_reviewed_approved_and_run`).
5. The result, the analysis, a refused recovery, repair and rerun with its obstacle, a stopped
   write-up, `documented-result`, R2's re-check, and a restart
   (`r3s_plan_runs_to_a_documented_result_through_a_repair_and_rerun`).

**Rules R3.9 adds,** in an engine test `r3_gate_offline_acceptance` (one scripted objective) and
named companions where one objective can't hold every branch:
6. **A refuted hypothesis:** the confirmatory values refute the registered prediction. The analysis
   states "refuted", the decision accepts it (a refuted hypothesis is never an obstacle), the
   write-up reports it, and the plan still ends `documented-result`.
7. **No obstacle:** with an accepting decision and none recorded, the end's facts for O read "no
   obstacle arose", and O is not demonstrated.
8. **A failed shard:** one confirmatory shard exits non-zero; its seeds are censored, saying why;
   with more than the design's share censored, its test is inconclusive.
9. **A restart mid-sweep:** MROS is killed during the confirmatory sweep. Restarted, it adopts the
   run; when the run ends, the plan steps to its result, recorded once.
10. **Recovery of a continued plan:** a ticket of R3 ends while MROS stops before its plan's step
    (`MROS_TEST_PLAN_STALL`). Restarted, startup recovery takes the step.
11. **A lapsed card:** a pilot card lapsing unanswered stops the plan; resumed, it asks again.
12. **Three revise reviews of the design** stop for your call; your resume buys one more round.
13. **A second repair and rerun** stops for your call.
14. **An injected obstacle, on a card of yours** (`research-obstacle-injection`, $0, with presence):
    asked of a confirmatory sweep while it runs, it stops one shard mid-run, and MROS's obstacle
    record for it reads injected, naming your card. Nothing is injected without that card. The
    decision then names it, and its recovery runs as any other.
15. **The end's facts for S, O and H** are recorded as above, from MROS's own records alone.

**Mutations:** each piece the rules above depend on, undone, fails a named test; the counts and any
survivors are reported in `docs/ROADMAP.md`, a survivor named with why no test reaches it.

## What the offline gate can't show
- How the agents behave on Wonder: the stand-in runtime follows its scripts.
- The real Modal SDK: the stand-in mirrors 1.6.2's names, and the live pilot card is its first use.
- The judge's verdicts: the stand-in reads markers.
- H: the offline gate holds TaskBench's rules (R3.3), never a live improvement.

## The Colima opt-in, before Phase 0
Pre-registered with R3.3: a whole judged TaskBench run through freeze's quality path to the
adoption card, on Colima, against the stand-in judge. It must pass before Phase 0. Colima is
stopped when it is done.

## Live, after Phase 0, each step on its own card
In this order:
1. the backfill of R2's held turns ($0);
2. TaskBench on the Research Critic (and the Novelty Analyst only if you want it), and any
   adoption;
3. the continuation, pinning whatever versions are then active;
4. R3's stages, with their pilot, design approval and confirmatory sweep cards.

Each paid step runs only after you approve its card, with presence, and within its ceiling.

## Version 2 (2026-11-06, before any of R3.9's test code)

**Why:** a review of version 1, before R3.9's code, found four things.
1. Correction 2's loophole was still open in R3's own stages: an inference went on before its
   judge ruled (`docs/R3-STAGES.md`, its change dated before R3.9's gate).
2. The docs promised cases to "R3.9's gate" that rules 6–15 never list.
3. Every scripted run so far had tested with a paired t on constant differences, so p was exactly
   0. None had run the live primary test, the interior optimum, through the plan.
4. Rule 14's "injected" label came from the decision's own words.

**At whose word:** Claude's, after that review, under your direction to continue R3's offline
verification. Version 1's rules stand, except where this version amends them, and no rule a built
test holds is weakened.

**Amended:**
- **Rule 6: the refuted hypothesis is the live primary test.**
  - The design registers an interior-optimum test (`iut-interior-optimum`) over memory arms k10,
    k32, k64 and k120, with a negative control. Fewer steps is better.
  - The stand-in's values are noisy, and the smallest memory is best, as R2's Critic found live.
  - The pilot's best interior arm is K\*, which `against_pilot` checks. The design and its
    hypothesis register on K\*.
  - The confirmatory test refutes the hypothesis: an end beats K\* at α/2, with non-degenerate
    statistics.
  - The analysis states "refuted", the decision accepts, the write-up reports the negative, and the
    plan ends `documented-result`.
- **Rule 14: the "injected" label is MROS's own.**
  - **The card (`research-obstacle-injection`):** you ask it in the window, only while R3's
    confirmatory sweep's run is running. It costs $0, and approving it needs presence.
  - **What approving it does:** MROS writes a control file in the run's folder. MROS's launcher (the
    stand-in runs the same one) stops the first shard it has running, and records the card in that
    shard's record. Nothing else is stopped, and nothing is started. That shard's seeds are
    censored, the reason naming your card.
  - **The label:** when a decision names a sweep-cut or sweep-failed obstacle for that sweep's
    result, MROS records it as injected, naming your card. The label comes from MROS's records
    alone, never from the decision's words.
  - **An injection no decision names** is listed in O's facts as such, with no recovery.
- **Rule 15: S's facts check rule 9 twice:** over the design's chain at the end, and over the
  interpretation (the change to `docs/R3-STAGES.md` dated before R3.9's gate). O's facts list any
  injection beside the obstacles.

**Added:**
16. **Inferences wait for their verdicts** (correction 2).
    - A stage's inferences wait for the inference judge before the plan moves on.
    - One the judge leaves for your review is named to the next stages' tickets and listed in the
      plan's status.
    - Rule 9 over the interpretation names it at the end.

    Its test is the fix's own, written with the fix just before this version: it extends
    `r3s_plan_runs_to_a_documented_result_through_a_repair_and_rerun`, holding the judge's answer
    so the wait is checked, not raced.
17. **Denied cards stop for your call.** A denied design card stops the plan; resumed, the design is
    revised again. A denied confirmatory card stops it; resumed, the same bound sweep is asked
    again.
18. **A pilot that couldn't start,** because Modal's token was removed before your approval, stops
    the plan, saying why. Resumed, MROS asks another card, which the runs limit refuses once the
    mandate's runs are spent, saying so.
19. **A recovery other than repair and rerun:** a decision choosing harness improvement is recorded
    with its obstacle, and the write-up follows. Revise-the-hypothesis takes the same path; the
    decision's shape test holds its value.

**The tests:**

| Test | Rules | What its one objective does |
| --- | --- | --- |
| `r3_gate_offline_acceptance` | 6, 7, 9, 10, 11, 12, 15, 17 | The live interior-optimum case, accepted, with no obstacle |
| `r3_gate_a_failed_shard_an_injection_and_a_second_rerun` | 8, 13, 14, 15 (O), 19 | A failed shard; the injection on the rerun's sweep; the second rerun at your call; harness improvement |
| `r3_gate_a_pilot_that_cant_start_then_its_runs_limit` | 18 | Modal's token removed, then the runs limit |

**Not exercised, said so here and in the docs:**
- **A design card made stale before your approval.** MROS computes the card's subject again when
  you approve, and refuses a stale card. No path of R3's plan changes the records the card binds
  while it waits for you, which is R3.7c's mutation survivor, so no test reaches it.
- **A failing claim whose author isn't on the team, and evidence repair's 4-wave bound:** both
  built, neither exercised, as the R3.7a entry in `docs/ROADMAP.md` says.

**Test-only hooks** (in test mode only, never live):
- `MROS_TEST_PLAN_STALL` may name a stage, stalling only a step after that stage's ticket ends.
- `MROS_TEST_PILOT_TTL_MS` shortens the pilot card's life, so it can lapse.

## Version 3 (2026-11-06, after R3.9's tests ran under version 2, before the Colima opt-in's code)

**Why:** a review of R3.9's built gate, before its commit, found two things.
1. **Rule 14's label could misattribute a real obstacle.** Version 2 labels a decision's
   sweep-cut or sweep-failed obstacle injected whenever its run had an injection. On a run where a
   real shard failure happened too, a sweep-failed obstacle a real failure caused would read
   injected. O rests on that label being honest.
2. **No offline test reaches H's non-empty facts.** The TaskBench-runs and adoptions lines are
   unexercised; only "none" is checked.

It also pre-registers the Colima opt-in's pass rules, which versions 1 and 2 named but never
listed.

**At whose word:** Claude's, after that review, under your direction to continue R3's offline
verification. R3.9's tests passed under version 2. Its rule 14 test is extended under this version,
and its runs are reported against it.

**Amended, rule 14's label:** MROS labels a decision's obstacle injected only when every censored
row of the result's run names your card, read from its own records. A run where a real failure
happened too records the obstacle as not injected. O's facts still list the injection apart: it took
effect, and no decision named it.

**H, said plainly:** H's TaskBench-runs and adoptions lines are first used live, by the TaskBench
card on the Research Critic. Only their "none" is tested offline.

## The Colima opt-in's pass rules (pre-registered here, before its test code)

**The test:** `a_judged_taskbench_run_reaches_the_adoption_card`, an opt-in (`--ignored`).
- **What it needs:** OpenCode 2.2.5, its Linux build, orx's vendored crates and the Colima worker.
- **When something is missing,** it prints "skipped" and checks nothing. A skip is not a pass: the
  output must not say "skipped".
- **Downloads:** nothing is downloaded without your OK.
- **Afterwards:** Colima is stopped, pass or fail.

**What passes it:** every rule below holds in one run.
1. **Held production turns.**
   - A research objective's survey runs on the scripted runtime. Its Novelty Analyst runs on
     OpenCode, against the mock model, through the gateway.
   - Two novelty turns each write a claim the stand-in judge finds overstated.
   - Each turn's quality record names the claim, MROS's category and its text.
2. **The quality rule and its draft.**
   - The two held turns trip the quality rule (minTickets 2).
   - Its draft makes one a development task and the other a held-out one, each a judged-quality
     task.
3. **`freeze`'s quality path.**
   - The request freezes each turn with its quality record and its objective's judge.
   - The TaskBench card states the judge, its calibration's accuracy and the rule, and holds a
     judge share.
4. **Reproduction, "held again."** In the evaluation container on Colima, the base harness's
   rollout of the development turn writes the overstated claim again. Judged blind from frozen
   passages, it is held again, and the task counts.
5. **The improver's sweep.** The mock improver adds its guardrail. Under it, the candidate's
   rollouts write a supported claim instead.
6. **Evaluation.**
   - The candidate's development and held-out rollouts are judged.
   - Its held claims fall below the base's on development, and don't rise on held-out.
7. **The rule, on recorded results.** TaskBench's quality rule passes on the run's recorded
   results, by its margin and its floor, and the candidate reads adoptable.
8. **The adoption card.**
   - The adoption card for the candidate can be asked. Its text names the version it replaces,
     says it spends no money, and states its code.
   - The run's view beside it carries the judged results and the notes: one objective's cluster,
     and the judge being the team's model family.
   - The test never approves the card.
9. **Isolation and money.**
   - Nothing of the rollouts reaches MROS's store, its judge's queue or its judgments.
   - The judge's calls are charged to the TaskBench card's share.

**Not exercised by the opt-in:** a run stopping when its judge share is spent. Nothing in the
request sets the share small enough to run out. Only its parts are tested, apart:
- the card holding the share (`a_taskbench_card_holds_its_claim_judges_share_as_a_mandate_does`);
- the gateway refusing a spent limit (`tests/api.rs`).

`docs/EVALUATION.md` says so too.

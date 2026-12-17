# MROS: R3, closed-loop research validation

**Approved 2026-11-06.** A copy of the plan as approved; changes from here are recorded in `docs/ROADMAP.md` § R3. R2's plan is `docs/R2-PLAN.md`.

## Amendment 1 (2026-11-06): your four corrections
You approved R3's direction and asked for four corrections before the live experiments, without
restarting the design. Each is written here before its code. Where this amendment and the plan
below differ, this amendment holds.

**The primary goal, in your words:** "a credible scientific experiment coordinated by Superagent,
with Harness² improving research-agent operating methods when independently justified—not merely
satisfying a predetermined benchmark or triggering an artificial failure."

### A. Three acceptance statuses, kept apart (correction 1)
- **R3 reports three capabilities.** Each has its own status: met, not met, or not demonstrated.
  - **S, the scientific workflow:** the pre-registered experiment, run as registered. That means:
    - the code reviewed and the pilot recorded;
    - a design with a sound review, approved by you;
    - the confirmatory sweep run;
    - MROS's statistics, and each hypothesis's status set by its registered rule;
    - the analysis, the decision and the write-up, surviving a restart.

    A refuted hypothesis, or one the data can't resolve, is a valid outcome of S, reported as such.
  - **O, recovery from an operational obstacle:** an obstacle recorded with its evidence, its
    recovery, and the recovery's outcome.
    - If none arises, O is "not demonstrated", never "not met", and S doesn't depend on it.
    - An injected obstacle happens only on a card you ask for, labelled as injected.
  - **H, live Harness² improvement:** TaskBench reproduces a judged-quality failure, a candidate
    clears the pre-registered rule (§ D), and you adopt it.
    - "Not reproduced", or no candidate clearing the rule, is "not demonstrated", recorded as a
      negative result of the loop.
- **Obstacles are operational only.** This replaces § 7's list. An obstacle is one of these:
  - an implementation defect, found by the code review, the pilot or the analysis;
  - a sweep or shard that fails or is cut short;
  - a recurring agent failure that the judge holds in two stages.

  A refuted or inconclusive hypothesis is a scientific result, never an obstacle.
- **MROS sets no overall "R3 complete".** The gate reports S, O and H separately. Whether R3 is
  complete is your call.
- **ROADMAP's R3 criterion** read: "The obstacle is real, or labeled as injected. The result is
  documented, negative included, and survives a restart." It now reads as these three statuses,
  marked there as your amendment.

### B. Inferences judged on their premises (correction 2): a new step, R3.3b
- **The loophole:** today an inference stands on its premises' standings alone (rule 9). No one
  checks that the premises support its conclusion, so an absence recast as an inference passes.
- **The check:** a new judge aspect, "inference", judges each inference in R3's records and in the
  chain beneath R3's design.
  - **What the judge sees:** the conclusion and its premises' texts only, blind like the other
    aspects.
  - **Its verdicts:** follows, partly follows, does not follow, or uncertain.
  - **It also says** whether the conclusion asserts an absence: that a paper or a field doesn't do,
    or doesn't address, something.
- **An absence about a named paper** is checked against that paper. MROS adds the passages its own
  search of the stored full text finds for the conclusion's terms. With no stored full text, the
  absence can't be checked, and the inference requires your review.
- **What its verdicts can do:**
  - The aspect is uncalibrated: no sealed set has measured it.
  - MROS's rule for an uncalibrated verdict applies (`link_standing`: it "doesn't count, and it
    requires review"). So any verdict but "follows" opens the inference for your review in the
    window, saying why.
  - "Follows" changes nothing: the inference stands on its premises, as now.
  - The aspect never makes a claim verified, and never holds one as a failure on its own.
- **Your review settles it.**
  - Only an inference you review as not following, or as overstated, becomes a failure for R1's
    loop (a quality record) or counts in TaskBench.
  - Uncertainty is allowed: "uncertain" is a verdict, and it asks you.
- **The judge's existing aspects stay as they are** (decision 5).
  - The support, relevance, coverage and soundness prompts and their digest are unchanged, so R2's
    pinned judge still matches.
  - The inference prompt has its own version and digest, pinned by the continuation card.
  - This does add a judge aspect, which correction 2 needs.
  - Calibrating it would need a new sealed set, written apart. That is your call, and it isn't
    planned.
- **Review load:** R2's records hold 77 inferences at their newest versions, 12 of them worded as
  absences. The chain beneath the design is a subset, so at most that many could come to you.

### C. The analysis matches the hypothesis (correction 3): in R3.4, R3.5 and R3.7
- **The primary test, pre-registered for an intermediate optimum:**
  - The pilot picks the candidate optimum K\* among the interior memory sizes, on its own seeds.
  - The confirmatory sweep then tests it with an intersection–union test: K\* against the smallest
    K, and K\* against the largest K, each one-sided at α.
  - The hypothesis is supported only if both tests reject. The test holds α by construction, so it
    needs no correction.
  - If the fewest steps come at an end of the range, the hypothesis is refuted. That is a result
    of S, not an obstacle.
- **Paired or blocked, as MROS decides from the seed plan:**
  - Some arms share seeds, so that a seed gives each arm the same environment draws. MROS compares
    them by paired tests on per-seed differences, or by a blocked analysis with seeds as blocks. A
    bootstrap resamples whole seeds.
  - MROS refuses a design that registers Welch's independent-samples test on seed-matched arms.
    Welch's test stays for arms with disjoint seeds.
- **Controls, registered:**
  - The design names its control arms and what each one rules out: for example, no dynamics
    shift, no memory, or unbounded memory.
  - Each registered test names arms the design has.
  - The code review checks the controls against the hypothesis's alternatives.
- **Multiplicity:** the design states its families:
  - the primary test alone;
  - the secondary tests, under Holm's correction;
  - any equivalence (plateau) claim, by two one-sided tests with a registered margin.
- **The pilot kept apart from the confirmation:**
  - The full sweep's card is refused if its seeds overlap the pilot's.
  - Result rows carry their sweep's phase, and the confirmatory statistics read confirmatory rows
    only.
  - The pilot informs the design (variance, run time and K\*), and it is reported as exploratory.
- **No full sweep before a sound design.** This replaces the exploratory exit at stage 5 of § 9.
  - The design-approval card, and so the full sweep's card, is refused unless the newest design
    version has a review whose verdict is sound. That is rule 9's reading.
  - If MROS's judge rates that design unsound, the disagreement is yours to settle before either
    card can be made.
  - After 3 rounds without a sound review, the plan stops for your call: more rounds, on a card of
    yours, or the end of the plan. It never runs labelled exploratory.

### D. TaskBench can't be satisfied by superficial judge scores (correction 4): in R3.3
**What is measured on each rollout, from frozen evidence, blind:**
- **Correctness:** the objective's pinned, calibrated judge judges each finding and paper-claim
  for support, from its frozen passage. MROS counts the held claims by its category: overstated,
  mislabelled, misattributed, does not support, or contradicts.
- **Unsupported claims:** claims whose evidence fails MROS's own check (level 1) are counted, never
  treated as neutral. A link the judge couldn't judge counts as not clean.
- **Inferences resting on a held or unsupported premise.**
- **Coverage and relevance,** where the task has them: a novelty assessment's search, and its
  closest works' relevance.
- **Inference verdicts** (§ B), reported only.

**What may credit a candidate:**
- The calibration's bar is pooled over its cases, and its generated cases are all support cases.
  So its 90.2% vouches mainly for support verdicts.
- Only calibrated support verdicts and level-1 counts may credit a candidate.
- Coverage, relevance and inference verdicts may only veto a candidate, never credit it.

**The decision rule, pre-registered.** MROS states each candidate's result under it on the
adoption card. Adoption stays yours.
1. **Base and candidates are judged the same way:** each claim once, base and candidates in the
   same run, by the same pinned judge.
2. **The primary measure, on development tasks:** held claims per task.
   - It is a count, never a rate: a rate falls when a rollout pads with easy claims.
   - A candidate's mean over its repeats must be at most the base's minus the margin.
   - The margin: at least one claim fewer, and at least half of the base's held claims gone.
3. **The floor against fewer or easier claims,** on every task:
   - the candidate's supported claims, of any kind, are at least the base's minus one (any kind,
     so a correct relabel from finding to paper-claim isn't penalized);
   - its unsupported claims are no more than the base's;
   - its effort and format criteria (effort, owed) still pass;
   - where they apply, its coverage verdict is no worse and it has no fewer relevant closest works.
4. **Held-out tasks:** held claims no more than the base's, and the floor holds.
5. **Reproduction ("held again"):** a development task counts only if its base rollout has a claim
   held in a category its turn was held in. If none reproduces, TaskBench ends "not reproduced",
   and H is not demonstrated.

**Separation and correlation:**
- **What the improver sees:** a development task's held claims, with their texts and MROS's
  categories. It never sees the judge's free-text reason, nor a held-out or regression rollout's
  verdicts.
- **All of R2's tasks come from one objective,** so they are correlated: the same question, the
  same literature and the same team. The result reports them as one cluster. What it shows holds
  within this objective, never beyond it.
- **Leakage through shared papers:** the result counts the held-out claims that cite a paper named
  in a development task's failure record.
- **The same model family:** the result says, in its own text, that the judge pinned for R2's
  objective is Wonder, the research team's model. So a candidate's gain may partly reflect
  agreement with that model's judgments rather than better science. It also names the improver's
  model.
- **Where a measure doesn't apply, it says so.** The Research Critic, the first target, writes no
  novelty assessments, so coverage and relevance aren't scored for it. Its result says so rather
  than scoring them as empty.

**Refinements made before building R3.7 (2026-11-06, before any run):** recorded and dated in
`docs/R3-STAGES.md` § Changes since pre-registration, before their code, from a read-only count on
your store:
- evidence repair in waves by premise depth;
- a superseded claim repaired through what cites it, then re-citation of the chain's records;
- the stage's exit, and a non-member's claim stopping for your call;
- one experiment on one branch in stage 2;
- the rerun after a decision spelled out, rerunning shards alone refused.

**Refinements made while building R3.6 (2026-11-06, before any run), to `docs/R3-STAGES.md`'s
continuation card:**
- **Only inferences never judged are queued.** An objective whose mandate pinned the inference
  aspect had its inferences judged as written, and its card queues none. R2's pinned none, so every
  inference in R2's chain is queued, as pre-registered.
- **Your reviews are read from the objective.** The card names and freezes each review of its
  claims. The pre-registered text named your two reviews of R2's live objective; the card now
  states what the objective holds.
- **R2's ended step is frozen whole,** its id included.
- **While it waits for R3.7,** a continued plan's view reads `continued`, at R3's first stage, not
  started.
- **A test stand-in for R2's mandate:** test builds can make a mandate without the inference
  aspect (`MROS_TEST_MANDATE_WITHOUT_INFERENCE`), as R2's was approved before R3.3b.

**Refinements made while building R3.5 (2026-11-06, before any run):**
- **The interior optimum is refuted** only when an end is better than K\* by its own one-sided
  paired test at α/2 (Bonferroni over the two ends). Without that evidence it is inconclusive,
  never refuted.
- **A hypothesis's status:** refuted when any of its tests refutes it, supported when all of them
  support it, else inconclusive.
- **A comparison is refuted** only by the opposite one-sided test, under the same correction.
  Two-sided and equivalence tests are never refuted, only inconclusive.
- **The censoring rule:** an arm with more of its registered seeds censored or missing than its
  share makes its test inconclusive. Otherwise a test compares complete cases: seeds present in
  every arm it compares.
- **Pre-registration is a record of MROS's,** written at your approval of the design. A hypothesis
  version revised after it reads "revised after its registration", never pre-registered.

**Refinements made while building R3.4 (2026-11-06, before any run):**
- **An agent may ask only for a pilot sweep.** A confirmatory sweep's card is MROS's, made from the
  design you approved (R3.7).
- **The result-line contract and censoring reasons are pre-registered** (`docs/RESEARCH.md` §
  Agents' experiments on Modal). R3.5's censoring rule builds on them. A shard that didn't end
  cleanly has every seed censored, its values kept beside, never counted.
- **A Sandbox gets no secret.** The Modal token is the launcher's alone.
- **A restart mid-sweep is checked in R3.4 already.** The run is adopted, and its results are
  recorded once.

**Refinements made while building R3.3b (2026-11-06, before any run), to § B:**
- **The judge names the absence's kind:** about a particular paper, about a field, or none.
  - An absence about a paper requires your review when the conclusion doesn't name the paper by
    its id, or when MROS holds no full text of it.
  - One about a field is judged on its premises, such as a search's coverage.
- **Rule 9 itself read an inference by its premises alone.** It now also reads the inference's own
  judgment, or your review.
- **Your review of an inference as overstated writes no quality record yet.** R1's loop runs on R2's
  held turns before R3's stages, so no live step needs one. TaskBench reads your reviews through
  production's standings.

**Refinements made while building R3.3 (2026-11-06, before any run):**
- **Coverage and relevance veto only when every literature request of the base and the candidate
  was answered.** A replay answers only what its objective recorded (R2.8), so a candidate that
  searched differently would find less for that reason alone. Otherwise they are shown with the
  count of unanswered requests, not scored.
- **A measurement counts as supported** when MROS's own check of its run verifies it. That is a
  level-1 count.
- **A rollout that writes no finding or paper-claim fails** the judged criterion.
- **A claim the judge couldn't settle counts against a candidate,** as § D's "counts as not clean"
  requires. The floor adds: its unsettled claims (uncertain, unavailable, or refused for addressing
  the judge) are no more than the base's.
- **An inference's outside premises stand as production's do.** A premise the objective wrote,
  rather than the rollout, takes its standing now, your reviews included. An inference resting on
  a held one is held, as production's plan holds it. Most of the Research Critic's held claims in
  R2 are such inferences.
- **A whole judged run needs a Colima opt-in.** `freeze` takes OpenCode turns only, so R3.9's
  scripted gate can't reach it. R3.9 pre-registers a Colima opt-in for a whole judged TaskBench run:
  `freeze`'s quality path, reproduction, the sweep, evaluation, the rule, and the adoption card. It
  must pass before Phase 0.

### E. R2 stays not complete, and each spend keeps its own card
- **R2's status stays "not complete"** until its own scientific issues are resolved: its chain's
  held claims repaired, and a sound review of its design.
  - Continuing into R3 never completes R2, and the continuation card says so.
  - If R3's repairs resolve R2's chain, MROS checks R2's L10 again on R2's own design and records
    that as a re-check. R2's status stays your call.
- **Separate approvals and limits:**
  - The continuation card's limits cover agents and the judge only.
  - TaskBench evaluations (each request on its own card, with its own limit), the Modal pilot (its
    sweep card and ceiling) and the full experiment (its sweep card and ceiling) are each approved
    apart, with presence.

### F. The steps, amended
- **R3.3:** TaskBench's measure, rule, separation and correlation, as in § D.
- **R3.3b (new):** the inference aspect, its absence check against stored full texts, its routing
  to your review, and its pin.
- **R3.4:** adds the pilot's seeds kept apart from the confirmatory sweep's, and result rows tagged
  by phase.
- **R3.5:** adds:
  - paired and blocked tests;
  - the intersection–union test;
  - controls and the families;
  - MROS's paired-or-Welch rule;
  - obstacles as operational only.
- **R3.6:** adds the card's statement that R2 stays not complete, and its limits covering agents and
  the judge only.
- **R3.7:** adds the design-approval and full-sweep cards refused without a sound review. There is
  no exploratory exit.
- **R3.9:** the gate reports S, O and H apart, each pre-registered.

## Context
**Where R2 ended (2026-11-06, 10:39 EST).** The live run reached a reviewed design for your question 4,
a dynamics shift and a limited episodic memory. R2 is not complete:
- **L10 doesn't hold.** MROS's chain check fails on 12 overstated claims, and the final design (v2, 33 arms
  × 120 seeds) has no "sound" review. Its second review says revise, with 3 blocking issues, and the judge
  rates it unsound.
- **The Critic re-implemented the design** in its sandbox. Its numbers, which MROS didn't record, put the
  fewest steps at the smallest memory, not at the predicted middle optimum.
- **Four failures recurred in every stage:** claims that a paper doesn't do something; claims naming a
  paper's authors, which the judge can't see; method descriptions labelled as findings; and citations of
  superseded versions.

**What R3 is** (`docs/ROADMAP.md` § R3).
- MROS takes the selected question, implements and runs the experiment, interprets the evidence, and
  decides whether to revise the hypothesis, repair the implementation, or request Harness² improvement.
- **Completion (Gate I, with R2):** live, under approval. The obstacle is real, or labelled as injected.
  The result is documented, a negative included, and survives a restart.
- **Your acceptance requirement (2026-11-05):** TaskBench evaluates scientific quality in R3's Harness²
  loop, from frozen evidence, blinded, not only effort and format.

**Your decisions (2026-11-06):**
1. **Continue question 4** from R2's records.
2. **Pilot, then revise:** a recorded pilot, then up to 3 design review rounds, then your approval card
   before the full experiment.
3. **The experiment runs on Modal CPU,** in parallel. Modal is set up already: its token is in the
   Keychain.
4. **R1's loop runs before the experiment.**
5. **The judge stays as it is.** MROS's guide tells agents to name papers by id, never by authors.
6. **MROS refuses a record citing a superseded version of a claim,** when the record is written.

## What the survey of the code found (read-only, 2026-11-06)
**Continuing R2's objective.**
- Records, judgments, reviews, the plan log and the chain are all signed per objective (root), so a new
  objective can't cite R2's records.
- The ended plan can't reopen: `ended()` is permanent, stage templates come only from the mandate, and an
  extension may add only literature effects (`src/engine/extend.rs:11-14`).
- The R2 objective has no project, and agents' experiments need one (`src/agent_experiments.rs:161`).

**Running and judging an experiment.**
- **Limits:** 200 runs, experiments and assignments; 2 local runs at a time (`src/runs.rs:33`); no per-run
  seed or arm.
- **Modal** runs your experiments only: "a Modal run needs its own approval, which tickets cannot
  request yet" (`src/agent_api.rs:913`).
- **Missing:** no observed Welch t, p-value, bootstrap interval or multiplicity correction. The ledger has
  no pre-registered or outcome statuses. A design holds one success and one failure criterion, and the
  chain walks only the one hypothesis a design names.

**R1's loop and the judge's holds.**
- **Holds aren't failures.** A stage the judge holds ends "done" with "No difficulty", and even counts as a
  regression turn that went right (`src/drafts.rs:93-99`).
- **Novelty holds leave no record.**
- **R2's diagnoses are write-once.**
- **TaskBench can't judge a rollout:** it has no judge path and no judge share. It answers only searches
  identical to recorded ones, so a candidate that searches differently gets "not recorded".
- **If holds counted:** the Research Critic (4 held tickets) and the Novelty Analyst (4) would each trip
  stagnation.

**The research profiles:** all eight are set up, the Results Analyst and the Paper Author included.

## The design
### 1. Guards from R2's live run
- **A superseded citation is refused when written** (decision 6). The check goes in `check_write`
  (`src/research.rs:1074-1098`), names the newer version, and applies in replays too.
- **Name a paper by its id, never its authors** (decision 5). This goes in MROS's guide and R3's pinned
  templates; R2's pinned templates are unchanged.
- **Attribution:** both take effect while a harness may also be adopted. Later stages' improvement
  therefore can't be credited to a harness: its effect is measured only in TaskBench, and said so.

### 2. The judge's holds as failures
- **A quality record per held turn,** signed and append-only, written when the judge holds a stage's
  claims. It gives each held claim, its text, and MROS's category: overstated, mislabelled, misattributed,
  or resting on a held claim. The format-3 diagnosis stays write-once; this is an extension, recorded as
  one, like R2.6's.
- **Novelty holds are recorded too.**
- **How held turns count:** stagnation counts them per profile, version and runtime, and they never count
  as a regression turn that went right.
- **R2's held turns are backfilled at your word.** A $0 card lists them and their held claims, all taken
  from MROS's signed judgments. Nothing is re-judged, and nothing an agent wrote changes.
- **What the improver sees:** a development task's held claim with MROS's category, never the judge's
  free-text reason. Held-out verdicts never reach it.

### 3. TaskBench judges scientific quality (your acceptance requirement)
- **The judge path:** each claim a rollout writes is judged by the pinned judge (same model, prompt and
  calibration). The judge sees only the claim and its passage, cut from MROS's stored text. Its spend
  is a judge share on TaskBench's card.
- **The criterion:** held claims per claim written, and held inferences. It is scored alongside effort and
  format only, so a candidate that writes less fails "owed".
- **Reproduction ("held again"):** a development task counts only if the base rollout has a claim held in
  the same MROS category on the same task.
  - If no task reproduces, TaskBench ends "not reproduced". R3 then continues on today's harnesses, and
    that is recorded as a negative result of the loop's live test.
- **The decision rule, pre-registered:**
  - each claim is judged once, base and candidates alike, in the same run;
  - a candidate must cut the held rate on development tasks by a stated margin, and not raise it on
    held-out tasks;
  - the card states the judge's 90.2% calibration, the improver's model, and that the judge is Wonder,
    the authors' model.
- **Search starvation:** tasks are chosen among turns that leaned on stored full texts. Candidates'
  "not recorded" searches are counted and shown.
- **What Harness² may change:** role text, guardrails, tool guidance and skills only. It never touches
  the judge, the criteria or the templates. Adoption is yours, on the adoption card.

### 4. Agents' experiments on Modal
- **A sweep card** (`modal-sweep`), one per sweep. It binds:
  - the experiment and its commit;
  - the shard plan (arms × seed ranges);
  - the Sandbox spec: CPU, memory, timeout, Python 3.12, network blocked, standard library only;
  - each shard's worst case and the total ceiling, both from Modal's published rates (`src/modal.rs`,
    `estimate`);
  - the most Sandboxes at once.
- **Requested by an agent** (`orx exp sweep …`) and approved only by you, with presence. The plan waits
  for it.
- **MROS's launcher, extended:** one local process starts the card's Sandboxes at once, each on its shard.
  It streams each shard's output to its own log, parses its result lines, and stops everything at the
  card's wall clock.
- **A sweep counts as one run** against `maxRuns`. Its spend counts against its card's ceiling.

### 5. What MROS vouches for, and what it doesn't
- **MROS vouches for provenance:**
  - the commit that ran;
  - the Sandbox spec;
  - the seeds;
  - the logs, and the values parsed from them, kept in a signed results table (sweep, shard, arm, seed,
    metric, value, censored).
- **MROS vouches for the arithmetic of its statistics** (`src/stats.rs`):
  - Welch's t with Welch–Satterthwaite degrees of freedom;
  - p-values with a margin;
  - Holm's correction;
  - the two one-sided tests for a plateau;
  - bootstrap intervals with a recorded seed;
  - the registered censoring rule.
- **It doesn't vouch that the agent's code computes the metric correctly.** That is what the code review
  is for, and the result record says so.
- **Statuses:** your design approval marks the hypotheses pre-registered. MROS then sets each to
  supported, refuted or inconclusive by the registered rules, from those values.
- **Inferences are checked by no one.** An absence recast as an inference passes rule 9 on its premises.
  Its only checks are MROS's coverage counts and the Critic's hunt, never "verified".

### 6. The design registers its tests, matched to its hypotheses
- **A design lists its registered tests:** a primary test and secondary ones, each with MROS's power
  (`src/power.rs`). This replaces today's single success and failure pair.
- **The design-approval card refuses a mismatch** between any hypothesis's registered prediction and the
  design's tests: arms, metric, seeds, margin, test. R2's records already disagree on these (20 seeds
  against the design's 120).
- **The chain covers every hypothesis the design tests,** not only the one it names, so their statuses sit
  inside rule 9.

### 7. Obstacles and recovery, pre-registered
- **What counts as an obstacle:** whichever of these arises first.
  - a defect in the implementation, found by the code review, the pilot or the analysis;
  - a sweep that fails or is cut short;
  - the primary hypothesis refuted or inconclusive;
  - a recurring agent failure that the judge holds in two stages.
- **Each obstacle gets a signed record:** its kind, its evidence, the recovery chosen and its outcome.
- **The recoveries:**
  - repair, and run again once, on a new sweep card;
  - re-run a failed shard;
  - record the hypothesis revised (no new experiment in R3);
  - request Harness² for the agent.
- **If none arises:** R3 records "no obstacle arose", and its completion criterion isn't met. An injected
  one, labelled as such (for example, one shard stopped mid-run), happens only on a card of your own.
- **R2's evidence already points to a likely real obstacle:** the Critic's numbers on the predicted
  optimum.

### 8. R3 continues R2's objective, under a continuation card
- **A new card, "Continue …",** signed and append-only, folded into the mandate where it is read
  (`verified_mandate`), as extensions are.
- **What it pins:**
  - R3's templates and their digest;
  - the team, each member's version as active when you approve: the five R2 members, the Results
    Analyst, the Paper Author;
  - R3's limits and expiry;
  - the effects (experiments; Modal sweeps, each on its own card);
  - a new project for the code.
- **What it changes:** it never touches R2's records. A "continued" step reopens the plan at R3's first
  stage.
- **When it is allowed:** only after a plan ended at "reviewed-design", and only once per objective.
- **Evidence repair:** `may_revise` is extended so a repair stage's member may revise the held claims of
  its own earlier stages, and only those claims.

### 9. R3's stages
| # | Stage | Who | What happens |
| --- | --- | --- | --- |
| 1 | Evidence repair | each held claim's own member | revise the chain's held claims to what their passages support. The template is only the held-claims note, adding nothing on absence claims |
| 2 | Implementation | Experimental Engineer | the code in the new project: an arm and seed interface, result lines, its own tests in its sandbox |
| 3 | Code review | Research Critic | reviews the code against the design. Revise: back to 2, at most twice |
| 4 | Pilot | MROS, on Modal, under its card | a few arms × about 20 seeds: variance, run time, and whether the pattern appears |
| 5 | Design revision and review | Engineer, then Critic, up to 3 rounds | grounded in the pilot's figures; ends on "sound". Never sound: the plan stops for your call. Run it labelled exploratory, which means the chain check can never hold and R3 can't complete (the stop notice and the gate say so), or end it |
| 6 | Your approval of the design | you | binds the design, its digest, MROS's figures and the full sweep's Modal ceiling; pre-registers the hypotheses; refuses a mismatch |
| 7 | The experiment | MROS, on Modal, under the sweep card | the full sweep |
| 8 | Results | MROS | the statistics, each hypothesis's status, the obstacle record if one arose |
| 9 | Analysis | Results Analyst | interprets MROS's figures, alternatives and confounders, in claims citing them |
| 10 | Decision | Research Critic | accept, or the recovery (section 7) |
| 11 | Write-up | Paper Author | a Markdown report, every claim linked, a negative reported as one |

The plan ends at "documented-result". The judge holds stages as in R2; you resume them or review them
in the window.

## Steps
**Order:** R3.0, then R3.1 to R3.8 offline, each tested, mutation-checked and committed. Then the gate,
offline and then live.
- **R3.0:** create the branch `feature/r3-closed-loop` from `feature/r2-discovery` (nothing merged).
  Update ROADMAP: R2 not complete, R3 in progress, your decisions recorded.
- **R3.1:** the guards: the superseded-citation refusal, and papers named by id.
- **R3.2:** quality records for held turns, novelty included; stagnation counting them; regression
  turns corrected; the backfill card.
- **R3.3:** TaskBench's judge path and share, the judged-quality criterion, "held again", "not
  reproduced", and the margin rule.
- **R3.4:** Modal sweeps for agents: the card, the extended launcher, the results table and `orx exp
  sweep`. Tested against a local Modal stand-in, never the real Modal.
- **R3.5:** `stats.rs`, registered tests, the design–hypothesis match, the wider chain, statuses, and the
  result and obstacle records.
- **R3.6:** the continuation card, its fold into the mandate, the project, the "continued" step and the
  repair permission.
- **R3.7:** R3's stages and templates, the bounded loops (code review twice, design 3 rounds), the
  design-approval card, and the decision and write-up records.
- **R3.8:** the Research view for all of it. Checked in the built-in browser on a throwaway MROS.
- **R3.9:** `docs/R3-GATE.md`, pre-registered before its test code. The offline gate takes one scripted
  objective through every branch against the literature, judge and Modal stand-ins: a hold, a resume, an
  unsound design, a code-review revise, a failed shard, a repair re-run, a restart mid-sweep, a refuted
  hypothesis, "not reproduced", and no obstacle.
- **Phase 0, at your OK:** back up the store, rebuild `dist/MROS.app`, and you restart.
- **Live, in this order, each step on its own card:**
  1. the backfill;
  2. TaskBench on the Research Critic, then the Novelty Analyst only if you want it, and any adoption;
  3. the continuation, pinning whatever versions are then active;
  4. R3's stages, with their pilot, design-approval and sweep cards.

## Cost (estimates; each card prices its own step from MROS's estimators)
| Item | Estimate |
| --- | --- |
| TaskBench on the Research Critic: 3 tasks × 4 rollouts on Wonder, the improver, the judge | about $20–25 |
| The Novelty Analyst (only if you want it) | the same again |
| R3's stages: about 14 tickets on Wonder, plus the judge | about $25–35 |
| Modal pilot | under a $0.50 ceiling |
| Modal full sweep: 3,960 seed-runs of about 18 s on one core | about $3, a ceiling near $5–8 |

## Verification
- **Each step:** `cargo test`, the Colima opt-ins where touched, `(cd ui && npm run typecheck && npm test)`,
  gitleaks by its own exit code, and a commit.
- **Tests that fail without their fix,** each mutation-checked:
  - the superseded-citation refusal;
  - a held turn recorded and counted, and never a regression turn that went right;
  - the backfill writing only from signed judgments, at your approval;
  - TaskBench judging a rollout blind from frozen passages, under its share;
  - "held again";
  - "not reproduced" ending the loop;
  - a candidate writing less failing "owed";
  - the margin rule;
  - a sweep refused without its card;
  - its spend never above the ceiling;
  - Sandboxes stopped at the wall clock;
  - results parsed only from MROS's logs;
  - Welch, Holm, the two one-sided tests and the bootstrap matching hand computations;
  - statuses set by MROS's rule alone;
  - the mismatch refused;
  - the chain walking every tested hypothesis;
  - a continuation refused unless the plan ended at a reviewed design, and only once;
  - repair revising only its own held claims;
  - the bounded loops stopping.
- **Live: invariants and your call.**
  - Nothing runs before its card, and Modal spend stays within its cards.
  - Provenance and statistics are MROS's, and the code's correctness is the review's.
  - The obstacle is real or labelled injected.
  - The documented result survives a restart.
  - Rule 9 holds over R3's chain, with your reviews.
  - Your milestone is your call.
- **Fixtures are synthetic.** Real pages stay in the scratchpad, never in the repository.

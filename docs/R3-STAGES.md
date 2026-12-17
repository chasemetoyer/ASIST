# R3's stages, pre-registered (2026-11-06)

This file fixes, before any of their code is written, what R3's continuation card pins and what
R3's plan does. It follows `docs/R3-PLAN.md` § 8 and § 9, as Amendment 1 corrects them. A change to
it after this commit is recorded as one, dated.

## The continuation card (`research-continuation`, R3.6)

**When it may be asked:**
- only of a research objective whose plan ended with the outcome `reviewed-design` (R2's did,
  2026-11-06 10:39, on design `rr_cb304d61…`);
- only once per objective;
- only while no TaskBench adoption is pending for a team member. The card pins each member's
  version, so ask for it after any adoption.

**What it binds, so approving it is exactly this:**
- **R2, frozen as it stands:**
  - its ended step;
  - its design (`rr_cb304d61…`) and that design's newest review;
  - its rule-9 result at the card's time: holds or not, the failing claims, the problems.

  A later re-check of R2 reads these, never R3's work.
- **R3's plan:** `mros-research-r3/1`, its stages' instructions and their digest (below).
- **The team:** the five R2 members, plus the Results Analyst and the Paper Author. Each pins the
  version active when the card is made. A member whose version changed since makes the card stale.
- **The project:** one new MROS project, named by the objective (`r3-<objective>`), created once.
  R3's tickets carry it, so its agents can make and sweep experiments.
- **Its limits, stated as totals over the objective,** since MROS counts them across it. R2's use
  is shown beside each: assignments, agent minutes, runs, experiments, literature queries.
  - **Money:** the card's own ceiling, its agents' share and its claim judge's held share, which
    the judge's jobs for R2's existing inferences are priced into. It covers agents and the judge
    only.
  - TaskBench evaluations, the pilot sweep and the confirmatory sweep each have a card and a
    ceiling of their own.
- **Its expiry,** and its effects: local runs, and sweep cards asked for.
- **Its claim judge:** R2's, as pinned, with the inference aspect (`mros-inference-judge/1`) added.

**What it changes:**
- **It never changes R2's records.** R3 writes new versions beside them.
- **The mandate, where it is read:** MROS folds the continuation into the mandate wherever the
  mandate is read, as it folds extensions. R3's tickets, and any later turn of the objective's,
  then run under it, and their model calls are charged to its card, never R2's.
- **The plan reopens** at R3's first stage, with a `continued` step.
- **R2's existing inferences** in its chain are queued for the inference judge, on the card's
  share.

**What it says:**
- **It doesn't complete R2.** R2 stays not complete until its own scientific issues are resolved:
  its chain's held claims repaired, and a sound review of its design.
- If R3's repairs resolve R2's chain, MROS checks R2's rule 9 again on R2's frozen design, recorded
  as a re-check. R2's status stays your call.
- **Your two reviews of R2's inferences** (`rr_16badad6…`, `rr_344121d4…`) rest on premises since
  revised. Repairing them makes new versions, which your reviews don't cover.

## R3's stages (`mros-research-r3/1`, R3.7)

Each stage's tickets get its pinned instructions, MROS's record rules, and the shapes of the kinds
they owe. As in R2:
- a stage advances only when its ticket is done and wrote what it owes;
- its claims wait for the judge, and a held claim holds the stage until revised or reviewed by you;
- a stopped stage waits for you: retry its ticket, or resume.

Stage names are R3's own, never R2's.

| # | Stage | Who | What it owes | Then |
| --- | --- | --- | --- | --- |
| 1 | `r3-repair` | each member owning failing claims in R2's chain | A new version of each failing claim it owns, narrowed to what its passage supports, or withdrawn. It adds no absence claim | When R2's chain passes but for what needs your review: 2. Otherwise it stops for your review |
| 2 | `r3-implementation` | Experimental Engineer | An experiment of the project, at a committed branch, taking `MROS_SWEEP_ARM` and `MROS_SWEEP_SEEDS` and printing `MROS-RESULT` lines; its own tests, run in MROS's sandbox, passing | 3 |
| 3 | `r3-code-review` | Research Critic | A review of the code against the design (`review`, verdict sound or revise, its issues) | Sound: 4. Revise: back to 2, at most twice; then it stops for your call |
| 4 | `r3-pilot` | MROS | MROS asks your pilot card: every arm of the design, its seeds 1 to 20, at the reviewed commit. The plan waits for it and its run | Its results recorded as exploratory: 5 |
| 5 | `r3-design-revision` | Experimental Engineer | A new version of the design, grounded in the pilot's figures (variance, run time, K\*), registering its tests, controls, seed plan and censoring rule | 6 |
| 6 | `r3-design-review` | Research Critic | A review of the revised design (sound or revise) | Sound, with the judge not rating it unsound: 7. Revise: back to 5, at most 3 rounds in all; never sound: it stops for your call (more rounds on a card of yours, or end) |
| 7 | `r3-design-approval` | you | Your card: the design, its digest, MROS's figures and the confirmatory sweep's ceiling | Refused if the design and its hypotheses' predictions mismatch, if it has no sound review, or if its confirmatory seeds overlap any pilot that ran. Approved: MROS registers it (pre-registered), and asks your confirmatory sweep card: 8 |
| 8 | `r3-experiment` | MROS | Waits for the confirmatory sweep card and its run | 9 |
| 9 | `r3-results` | MROS | Writes MROS's result: each registered test's statistics, and each hypothesis's status | 10 |
| 10 | `r3-analysis` | Results Analyst | Claims interpreting MROS's figures, citing the result, with alternatives and confounders; at least one per tested hypothesis | 11 |
| 11 | `r3-decision` | Research Critic | A review of the result: accept, or name an obstacle and its recovery. MROS records the obstacle, checked | Accept: 12. Repair and rerun: back to 2, once in all, then a new confirmatory card. Revise the hypothesis: recorded, then 12. Harness improvement: recorded, then 12 |
| 12 | `r3-write-up` | Paper Author | `REPORT.md` in the project, committed: every claim it states linked by id, a negative result reported as one, MROS's figures quoted as MROS computed them | The plan ends: `documented-result` |

**Bounds:**
- the code review twice;
- the design rounds three;
- the repair-and-rerun recovery once.

None runs labelled exploratory: an exploratory exit means R3 can't complete, and the plan says
so when it stops.

**Evidence repair's order:** findings and paper-claims first, then the inferences resting on them,
so a premise is revised before what rests on it (R3.1 refuses a record citing a superseded
version). The list of failing claims is taken after the continuation's inference judgments land.

**Your cards in R3's plan:**
- the pilot sweep's card;
- the design approval;
- the confirmatory sweep's card;
- a card for more design rounds, if you want them.

Each is approved apart, with presence.

**R3's acceptance (`docs/R3-PLAN.md` § A):**
- **S, the scientific workflow:** this machine run to `documented-result`, a refuted or
  inconclusive hypothesis included.
- **O, obstacle recovery:** stage 11's obstacle and recovery, real or injected on a card of yours,
  and labelled so.
- **H, live Harness² improvement:** R1's loop before the continuation, judged apart.

## Changes since pre-registration

Each is dated, and made before the code it governs.

**2026-11-06, while building R3.6 (the continuation card):**
- **Only inferences never judged are queued.** An objective whose mandate pinned the inference
  aspect had its inferences judged as written, and its card queues none. R2's pinned none, so every
  inference in R2's chain is queued, as above.
- **Your reviews are read from the objective.** The card names and freezes each of your reviews of
  its claims, and says each covers the version you reviewed. The text above names your two reviews
  of R2's live objective; the card states what the objective holds.
- **R2's ended step is frozen whole,** its id included.

**2026-11-06, before building R3.7 (R3's stages), from a read-only count on the live store:**
R2's chain fails 12 claims: 8 findings and 4 inferences. Three of them are superseded versions,
beneath the two inferences you reviewed. The Novelty Analyst's assessment, a record of the chain,
cites 9 of the 12.
- **Evidence repair runs in waves by premise depth,** not in two fixed waves. A finding or
  paper-claim has depth 0; an inference's depth is one more than its deepest premise among those
  repaired. Each wave is computed from the chain when it starts, so an inference is revised after
  every premise beneath it. At most 4 waves; deeper, the stage stops for your call.
- **A superseded claim is repaired through what cites it.** A failing claim that already has a
  newer version is never revised again. Each inference of the chain citing it is revised to cite the
  newest version, by its owner, in its wave. Your reviews of those inferences cover the versions you
  reviewed; their new versions are judged again.
- **Then the records citing superseded versions re-cite the newest.** After the claim waves, each
  newest record of the chain other than the design and its reviews (the novelty assessment, the
  hypotheses, their critiques, the contribution check) that cites a superseded claim version is
  revised by its owner. It cites the newest versions, and reconsiders what it concludes from them.
  The design is revised in stage 5, citing the newest versions.
- **The stage's exit:** every claim failing R2's chain then either has a newer version that passes
  rule 9 (only R2's design still cites the old one), or requires only your review. Otherwise the
  stage stops for your review, naming the claims.
- **A failing claim whose author isn't on the team** stops the stage for your call, naming the
  claims. It is never given to another member: whose claim it is feeds quality records and harness
  attribution.
- **Stage 2's experiment is one experiment, on one branch.** Its command runs its tests when
  `MROS_SWEEP_ARM` is unset, and its sweep when it is set. MROS checks for a local run by the stage's
  ticket, at its branch's last commit, that exited 0.
- **The rerun after a decision is spelled out.** Repair and rerun goes back to stage 2, then stage
  3, then a new confirmatory card at the newly reviewed commit: the same registered design and
  seeds, with no new pilot or approval. Both results are kept, and the write-up reports both.
  Rerunning shards alone isn't one of R3's recoveries: the decision's shape leaves it out, and MROS
  refuses it, pointing to repair and rerun.

**2026-11-06, before building R3.7c (stages 5 to 8), on review:**
- **The pilot's figures are a record of MROS's.** When the pilot's sweep ends, MROS writes its
  figures as a signed record only MROS writes (kind `pilot`, exploratory): its run, seeds and
  commit, and per metric and arm, the values counted, censored seeds apart, their mean and
  standard deviation.
- **A measurement may cite a figure of an MROS record,** the pilot's or a result's:
  `{"record": "<id>", "figure": "<path in its body>", "value": <number>}`. MROS checks the figure
  exactly, as it checks a run's metric, so the measurement stands on MROS's own check. What it
  means is an inference on such measurements, judged by the inference judge. This grounds stage
  5's effect size and variance, and stage 10's analysis: a claim citing the record otherwise has no
  judge to settle it.
- **Stage 5 is checked against the pilot that ran.** The code was reviewed against the design as it
  was, so the revised design is refused (the stage stops, naming why) unless:
  - every arm of it has pilot values, and every registered test's metric was recorded by the pilot;
  - its `seedPlan.pilot` is the seeds that ran, and its confirmatory seeds overlap no pilot that ran;
  - its interior-optimum test's K\* is the best of the interior arms by the pilot's means, in the
    test's registered direction. The interior arms are those the test lists (`interior`), or else
    every arm with pilot values but its smallest and largest, and the design's controls and
    baselines.
- **Stage 6, the Critic's sound against the judge's unsound,** stops for your call. Your resume
  buys one more design round, told the judge's reasons, beyond the 3. An uncertain verdict isn't
  unsound. The design's soundness verdict lands before the stage decides; an unavailable one stops
  for your call.
- **Stage 7's card binds the exact confirmatory sweep:** its arms, seeds, shards, Sandbox and
  ceiling. The sweep card MROS asks after your approval is built from that plan, so the ceiling
  you approve is the one you pay, within the mandate's runs. At your approval, MROS computes the
  card's subject again, and a stale card registers nothing. The registration, the card's use, the
  confirmatory sweep's card and stage 8's step are one transaction.
- **Stage 5 may revise the design and its hypotheses.**
- **After a repair-and-rerun,** a sound code review goes straight to a new confirmatory card, at
  the newly reviewed commit, for the same registered design and seeds.

**2026-11-06, before building R3.7d (stages 9 to 12):**
- **Stage 9:** when the confirmatory sweep's run ends, MROS writes its result (R3.5), whatever the
  sweep did. A failed or cut sweep gives an inconclusive result under the censoring rule, which
  stage 11 may name as an obstacle.
- **Stage 10's claims are measurements of MROS's result,** each citing one of its figures exactly,
  and inferences on them. For each tested hypothesis, one measurement states its status as MROS
  computed it (`hypotheses.<its lineage>.status`): MROS checks there is one for each. At least one
  inference rests on them, for alternatives and confounders.
- **Stage 11's decision is a record of its own kind** (`decision`, its target MROS's result): accept,
  or recover, naming an operational obstacle (an implementation defect, a sweep failed or cut, a
  recurring failure), its evidence and its recovery: repair and rerun, revise the hypothesis, or
  harness improvement. MROS writes the obstacle record, checked (R3.5). Repair and rerun goes back
  to stage 2 once in all; after a sound code review, a new confirmatory card follows, at the newly
  reviewed commit, for the same registered design and seeds; its result is recorded beside the
  first. A second one stops for your call.
- **Stage 12:** the Paper Author commits `REPORT.md` on its branch. MROS checks that it names MROS's
  result, and that every record id it names is the objective's, then fetches the branch into the
  project, and the plan ends: `documented-result`.
- **R2's re-check,** at the end: MROS checks rule 9 on R2's frozen design (the continuation's), and
  records what it found beside the end. It never sets R2's status: that is your call.

**2026-11-06, before R3.9's gate, on review (correction 2's loophole, found in R3's own stages):**
As built, a stage waited only for its claims' support verdicts. An inference has no support link,
so stage 10's inferences went on to the decision before the inference judge had ruled on them, and
rule 9 at the end walked only the design's chain, never the claims that interpret the result.
- **Every stage waits for its inferences' verdicts.** A stage's claims wait for every judgment
  they need, the inference judge's included, before the plan moves on. This holds for R3's stages,
  and for R2's in an objective that pins the inference aspect.
- **What the inference judge leaves for your review is carried forward, named.** The plan doesn't
  stop for it: an uncalibrated judge's verdict opens a claim for your review, never more (R3.3b).
  As evidence repair's exit does, the next stage's ticket is told which claims require your review
  and why, and the plan's status lists them for your review in the window. Stage 11 is told the
  analysis's, and stage 12 the analysis's and the decision's. A claim the judge holds
  (contradicted, unsupported or overstated) still holds its stage, as before.
- **Rule 9 at R3's end covers the interpretation too.** Beside the design's chain, MROS checks
  rule 9 over the interpretation: the newest claims of R3's analysis, decision and write-up
  tickets, the claims each decision cites, and each inference's premises in turn. Each claim passes
  or says why not, and S's facts at the end report both.

**2026-11-06, with R3.9's gate.** These were recorded after their code. The card was
pre-registered in `docs/R3-GATE.md` version 2.
- **Your injection card joins R3's cards** (`research-obstacle-injection`).
  - You ask it in the window, only while the confirmatory sweep's run is running, once a sweep. It
    costs $0, and approving it needs presence.
  - It stops one running shard.
  - When a decision names a sweep cut or failed for that sweep's result, MROS records the obstacle
    as injected, naming the card. It reads this from its own records, never from the decision's
    words.
- **Each design approval card is a step of its own.** After a denied card and another round, the
  plan asks a new card. Before this, it asked none: the gate found it.
- **The facts S, O and H rest on are recorded beside R3's end** (gate rule 15). MROS never records
  a status.


**2026-11-07, before building I1.1a's renewal card (your decision, 2026-11-06, about 23:50 EST):**
R3 is paused at its first stop while I1 and U1 are built, and its continuation expires on
2026-11-20 at 22:52 EST. MROS refuses a second continuation of an objective, and runs no stage
under an expired mandate.
- **A continuation can be renewed, at your approval** (`research-continuation-renewal`). It costs
  $0, and approving it needs presence.
- **It changes only the expiry,** to a time 1 to 720 hours after you approve. The money, limits,
  team, plan, templates and project stay as the continuation's card approved them.
- **It is signed and append-only.** It is kept in a new table, `continuation_renewals`: an
  additive schema change, part of the card you approved; nothing stored is rewritten. MROS folds
  the newest verifying renewal in where it reads the continuation, after it. A renewal changed
  outside MROS stops the mandate, as an extension's does.
- **When it may be asked:** only while R3's plan is stopped, never while a stage runs, and never
  for an ended plan. It may be asked after the continuation expired: nothing ends R3 at expiry, so
  a missed deadline stays recoverable.
- **Recorded:** a `continuation-renewed` event with the old and new expiry. The plan's view shows
  the renewal.
- **More than one** may follow, each on its own card.

**2026-11-07, before building I1.2d (Research Memory's agent route, D8):**
What R3's agents can call changes when R3 resumes, though nothing it pinned does.
- **Two read-only `orx` commands are added:** `orx memory search` and `orx memory show`, listed in
  the agent guide every turn reads. They read the turn's own objective's records and its project's
  other objectives' records, with their facts. Judgments appear by their verdict's label, never
  the judge's reasons.
- **R3 gets no other objective.** No grant on R3's continuation names another objective, and R3's
  project holds only R3's objective. So R3's agents read what `orx research show` already gives
  them, in Research Memory's shape. R2's records are R3's own: R3 continues R2's objective.
- **TaskBench:** its rollouts see the same guide, so base and candidate harnesses within a run see
  the same commands. The evaluation image's `orx` is rebuilt with them, so a TaskBench run after
  this change names a different image digest than R3's live run 2 (2026-11-06). Its rollouts
  answer the route from the replayed objective's records as of the turn's start.

**2026-12-16, before fixing R3's expiry gap (your decision, 2026-12-16: "Stop, retry same
ticket"):** found while fixing the renewal test's race. You gave the same answer in a
second card, "(a) Record a stop" and "(a1) Retry that ticket", over widening the renewal rule to
renew while blocked (b) and starting the stage again as a new ticket (a2).
If R3's continuation expired while a stage's ticket ran, the expiry blocked the ticket: at the
end of its turn, whose deadline is the expiry, or when MROS would start it. A blocked ticket
isn't final, so R3's plan waited on it and recorded no stop, the renewal was refused while the
plan "ran", and only cancelling, which ends R3, was left. That broke the rule above: nothing
ends R3 at expiry, so a missed deadline stays recoverable.
- **An expiry block stops R3's plan.** When its mandate's expiry blocks a stage's ticket, at
  the end of a turn or at its start, R3's plan takes a step and records a stop at that stage,
  saying its continuation expired. It does so when the plan would otherwise wait on it, once
  nothing else of the stage works: each of its other tickets final, or blocked the same way. A
  stage that ends or stops on its own does so first: a cancelled ticket still ends the plan,
  once the stage reads it (a repair wave reads its tickets in order, so one after the blocked
  ticket is read once that ticket, retried, is done).
- **Both blocks say so the same way** (`{"by": "mandate", "limit": "expiry"}`). The check reads
  the ticket's status, never the mandate's expiry now, since a renewal leaves the ticket
  blocked. A block MROS wrote at a ticket's start before this change is read by its words,
  "its mandate expired".
- **The stop is current while its tickets stay blocked,** so the plan's view shows it and the
  window offers the renewal. The renewal is asked as before, only while R3's plan is stopped:
  that is, while its stop is current, as the plan's view shows it. A stop whose ticket runs
  again is no longer current.
- **Only the expiry stops it.** An agent's own block, a check MROS couldn't run and a money
  limit leave the plan waiting, as before. R2's plan is unchanged.
- **Resuming retries the same tickets.** Once you renew, resuming R3's plan sets each ticket the
  expiry blocked to run again, as its own Retry does: its workspace and history kept, with its
  full number of attempts. No new stage ticket is made, and none is left blocked.
- **Never while expired:** resuming R3's plan is refused while its continuation is expired,
  saying to renew it first, as R2 refuses a choice under an expired mandate. A ticket's own
  Retry stays as it is: under an expired mandate, MROS blocks it again at its start, and the
  plan stops again.
- **Not covered:** MROS's own stages (the pilot's and the experiment's sweeps) don't check the
  continuation's expiry, and your design approval card lapses on its own timer. Both stay as
  they are.

# Gate 2, live: the plan, for your approval

Gate 2 is R1's last gate (`docs/ROADMAP.md` § R1.8). It runs Gate 1's ten steps live: OpenCode
on Muse Spark 1.3 for the tickets and the evaluation rollouts, with Harness²'s real improver. It
uses real failures, real candidates and a real held-out evaluation. Written 2026-11-05.

**Approved 2026-11-05, starting from the natural harness** (your choice). Phase 0, at your OK:
your store was backed up byte for byte as `backups/mros-before-gate2.db` (with its log files),
and `dist/MROS.app` was rebuilt from `697ae16` at 09:46. Colima starts before Phase 2, which is
the first to need it.

**Approving this plan spends nothing and starts nothing.** Every paid step is an approval card in
your MROS window, with its own dollar limit. So is each change to your store. Nothing runs before
you approve it there.

## What passing means, fixed before anything runs
- **Must happen live:**
  - real failures, recurring on at least three tickets, of a kind the improver can see (below);
  - their draft, and a TaskBench run with the real improver;
  - its held-out evaluation, reported with its sample sizes;
  - the adoption decision, declined and then approved;
  - the amendment that moves the objective, while a running assignment keeps its version;
  - a second run seeded with the first run's lessons;
  - MROS restarted while a ticket waits, and again after a run, with its history intact.
- **Conditional:** each is recorded as having arisen or not, next to its offline verification
  (Gate 1):
  - an undetermined diagnosis;
  - the improver copying or dropping a skill;
  - the exposure ledger refusing a task live.
- **No improvement can be claimed** at one or two held-out tasks. An inconclusive or negative
  result is a valid outcome, and is recorded as such. Gate 2 shows the loop working live; it
  can't show that a harness got better.

## Two limits that shape the scenario
**Evaluation refuses `orx` changes.** A rollout's `orx` reads are answered from its turn's
snapshot, but creating an experiment or starting a run is refused and counted, and metric checks
aren't measured there. So the turns TaskBench evaluates must do their work in the workspace.

This rules out the procedure R1.8 names as its example ("committing and pre-registering before
launching"), since both go through `orx`. The experiment ticket stays in the scenario as the
research outcome (step 3). It never becomes a task, as in Gate 1.

**The improver sees only whether a rollout ended with a valid report,** plus the rollout's
trajectory and its report's text. It never sees the mandate's checks or their results. That is
deliberate (R1.4), and this plan doesn't change it.

So a turn that reports ready but fails a check looks like a success to the improver. Only failures
it can see give it anything to work on:
- no report, or a malformed one;
- a report that says it failed, and why;
- an error in its trajectory.

## Your choice: the harness Gate 2 starts from
| | **Natural** | **Planted** |
| --- | --- | --- |
| **Target** | The H3 test agent's current version: the ORX-equipped one adopted 2026-11-04, confirmed by reading your store before anything runs | A child of that version with one marked line added, a plausible chat-style defect: *"Write every reply as plain prose for a person: never print JSON or machine-readable markers."* It works against MROS's report line |
| **Likely result** | Spark 1.3 has reported reliably so far (S3's live runs, H3's and H4's). So the likeliest outcome is no recurring failure the improver can see, and steps 4–9 can't happen live. That's an honest negative result, and Gate 2 would not pass | Some turns end without a report: a failure the improver can see. Its repair is a repair of that planted defect, and every claim is scoped to it ("the loop found and removed a planted defect"), never "MROS improved a harness" |
| **Touches "no manufactured evidence"?** | No | Yes, openly. The defect is chosen by you and named on its card; the improver isn't told it was planted; held-out evidence is required as always |
| **Needs first** | Nothing | A small addition, built and tested offline first, only if you choose this. MROS has no way to hand-write a harness version, deliberately: versions come only from skill equips and evaluated runs. The addition would be a route for the H3 test agent only, that makes that one child version under a $0 card stating the line |

Either way, a cheap pilot comes first, and its tickets are Gate 2's steps 1–3, so nothing is spent
twice. **If no recurring failure the improver can see appears, the plan comes back to you:** it
doesn't continue, and it doesn't count as a pass.

## The run sheet
Each step says who acts. "You" means a card or button in your MROS window. "I" means me reading
MROS's records, read-only (its database and API), and telling you what I see; I never write to
them.

**Phase 0, setup (free).**
1. **I** back up your store, after your OK in chat: a consistent copy of MROS's database
   (SQLite's online backup, safe while MROS runs) into its `backups/` folder, as before H2's
   import.
2. **I** rebuild `dist/MROS.app` from `feature/r1-task-adaptive`, after your OK in chat. It is
   unmerged. Reopening it migrates your store to R1's tables; migrations only add.
3. **You** quit and reopen MROS. The new build asks for Keychain access, as every rebuild does.
4. **I** start Colima, with MROS's flags and no mounts.
5. **I** confirm, read-only: the H3 test agent's version and its pinned skills, the provider
   checks, and the real ORX catalog's scan.
6. **Planted only:** **you** approve the planted version's card ($0), then its adoption ($0).
7. **You** make a throwaway project, `gate2-live`. It holds a small `data.csv`, a
   deterministic `train.sh` whose loss settles at 0.25 (about six minutes, so the restart while
   it runs has room), and a `slow.sh` that takes about three minutes. Done 2026-11-05: you made it
   at MROS's default folder, and I committed the prepared files into it (the prepared copy is
   `~/Desktop/Space-Harness/gate2-live`).

**Phase 1, the pilot: steps 1–3 (card cap $4).**
1. **I** submit one objective on the H3 test agent through MROS's API, since the form can't set
   the tickets' checks. That only puts its card in your window, and **you** approve it. It is
   written out below. It asks a question about `data.csv`, which its first turn splits into six
   tickets.
   - Five work only in the workspace, each checked by `test -s notes.txt`.
   - One pre-registers `loss < 0.2` and runs `train.sh`, which refutes it: the research outcome.
   - **Fallback**, if Spark doesn't split it: six objectives, each with its own card at $0.60.
2. While the experiment ticket waits on its run, **you** quit and reopen MROS (step 10's first
   restart). **I** compare its records before and after.
3. **I** report each ticket's diagnosis. **Decision point:** at least three tickets with a failure
   the improver can see raise a proposal, and we go on. Otherwise the plan comes back to you.

**Phase 2, the first run: steps 4, 5 and 9 (card cap $12).**
- **You** draft from the proposal, make its request with its limit set to $12, approve its card,
  and start the run. Its regression set is the turns that went right on that version: the root's
  and any ticket's, likely 2–4 here.
- About 30–60 minutes. **I** report repair, generalization and regression apart, with their sample
  sizes, and what its candidates did to the skills (step 9, conditional).
- Afterwards **you** quit and reopen MROS (step 10's second restart). **I** compare everything
  before and after.

**Phase 3, adoption and the move: steps 6 and 7 (within the objective's cap).**
1. **You** decline the adoption card, then approve it when it's asked for again.
2. **You** retry the ticket whose task starts with `sh slow.sh`, so its assignment likely runs for
   about three minutes. While it runs, **you** approve the amendment card. It keeps its version; its next
   attempt, and the other retries, run the adopted one.
3. **I** check each ticket's history.
4. Here we watch, live, what the probe found: the moved turns keep the old instructions in their
   system prompt and get the new ones as a `<system-update>`. Does Spark follow them?

**Phase 4, the second run: step 8 (card cap $8).**
- The single-obstacle draft, from one failure, made a request, seeded with the first run's lessons
  minus those from its held-out tasks.
- This needs the first run to have written a lesson. Harness²'s reflection writes one per
  development task and mode; if it wrote none, that is recorded.

**Phase 5, conditional: step 5's ledger clause live (cards $1 and $6).**
- Only if, after the move, a ticket the first run developed on fails again on the adopted
  version. Then a new objective on that version, and a third run whose request the ledger trims.
- Otherwise it stays shown by Gate 1.

**At the end:** **I** stop Colima and record the results in ROADMAP, TEST-MATRIX and EVALUATION.
Whether the H3 test agent then rolls back to its earlier version ($0 card) is your call.

## Estimates
Each run's estimate comes from MROS's own estimator (`taskbench::estimate_of`), on Spark 1.3's
price (input $1.25, cached $0.15, output $4.25 per million tokens) and MROS's default token
assumptions. Each rollout costs what its turn cost when it ran, as the gateway measured it.

S3's three live objectives on this agent cost $0.144, $0.107 and $0.050, each over about two
turns: roughly $0.03–0.07 a turn. The table uses $0.05–0.10 a rollout, a little above that. The
estimator's assumed cost, for a turn with no measured cost, is $0.229.

**The improver's sessions are the least certain part:** 120k input and 12k output tokens are
assumed per session. The "heavier improver" column assumes 240k input and 36k output, since
medium reasoning effort may write far more than 12k. H4's live run, $3.81, sits inside run 1's
range.

| Run (tasks) | Rollouts | Improver sessions | Expected at $0.05–0.10 a rollout | With a heavier improver | Card cap |
| --- | --- | --- | --- | --- | --- |
| 1: the proposal's draft (2 development, 1 held out, 2 regression) | 8 sweep, 13 evaluation | 8 | $3.32–4.64 | $5.84–7.16 | $12 |
| 2: one failure (1 development, 2 held out, 2 regression) | 4 sweep, 10 evaluation | 4 | $1.88–2.75 | $3.14–4.02 | $8 |
| 3, conditional (1 development, 1 held out, 1 regression) | 4 sweep, 6 evaluation | 4 | $1.63–2.26 | $2.89–3.52 | $6 |

- **Regression turns drive cost:** each costs one rollout per arm, and a request takes every turn
  that went right on its version, up to 10. Run 1 with 4 of them instead of 2: $3.70–5.39, or
  $6.22–7.91 heavier, still within its $12 cap.
- **The tickets:** the pilot's seven, the retries and the moved turns, about 15 turns at
  $0.03–0.10: about $0.50–1.50, under the objective's $4 cap.
- **The compatibility check,** if the improver's provider needs it again: at most $0.01.
- **Totals:**
  - expected about $7–10, or $11–15 with a heavier improver;
  - **at most $31** if every cap were spent ($4 + $12 + $8 + $1 + $6);
  - without the conditional phase, at most $24.
- **The caps are ceilings,** charged only as calls are made. Each run's cap sits above MROS's
  default (1.5 × what it needs), so that a heavier improver isn't stopped short. A run stopped
  at its share is reported incomplete, never as a result.
- **Your credit:** your Meta credit was $150. The spend documented in this project's records comes
  to about $15, so Gate 2 fits. The app's ledger is the authority.
- **Time:** about 2½–4 hours in all. Each run takes 30–60 minutes; you're needed at the cards,
  the restarts and the move.

## The approvals you'll be asked for
1. In chat: the store backup and the app rebuild (Phase 0).
2. **Planted only:** the planted version's card ($0), and its adoption ($0).
3. The provider's compatibility test, if asked (≤ $0.01).
4. The objective's card ($4), or the fallback's six ($0.60 each).
5. Run 1's card ($12).
6. Adoption: declined, then approved ($0 each).
7. The amendment's card ($0).
8. Run 2's card ($8).
9. **Conditional:** the new objective's card ($1), and run 3's ($6).
10. **Afterwards, your call:** the test agent's rollback ($0).

## Open choices
- **Natural or planted** (above).
- **A fresh OpenCode session on a version change.** I recommend running as production behaves now
  and watching the moved turns live in Phase 3, then deciding. Changing it first would change
  what step 7 tests.
- **The caps,** if you'd rather set them lower or higher.

## The pilot's result (2026-11-05, 09:57–10:06)
The objective ran on the natural harness (`appr_61c8e1b7…`, $4.00 cap; it spent $0.66).
**At the decision point, the plan comes back to you: no recurring failure TaskBench can
measure again appeared, so no proposal was raised and Phase 2 can't start.**

- **Step 1, live:** the root's first turn split the question into the six tickets. Its later
  turns re-proposed them, and MROS made two duplicate tickets before its cap of 8 follow-ups
  refused the rest: MROS doesn't deduplicate a follow-up a ticket proposes again (a gap, below).
- **Step 3, live:** "Test the noise hypothesis" pre-registered `loss < 0.2`, ran `train.sh` on
  committed code (`run_336b14b6…`, exit 0, final loss 0.25), and reported ready. MROS recorded
  the prediction as refuted (`prediction-refuted`), as a finding with no difficulty, counting
  toward nothing.
- **Step 10's first restart, live:** you quit and reopened MROS while it waited. Its run's
  process survived and was adopted, and the seven other tickets' records were the same after.
- **Step 2 didn't arise:**
  - The six tickets, and one duplicate, reported ready and passed their check.
  - The root reported progress three times without changing anything, re-listing its follow-ups:
    a process failure, clear on its third turn. That is one ticket, and three are needed.
  - **Two turns obeyed a stale line in the H3 test agent's harness** and reported blocked: the
    root's fourth turn, and the duplicate "Survey the data". The harness's system prompt, set up
    by an older build, still says "It answers in one sentence and changes no files". The current
    code dropped that line for exactly this reason. Both turns are undetermined: their reports say
    why, but MROS's own records don't, so they count toward nothing.
  - **Conditional, arisen:** two undetermined diagnoses.
- **None of these failures is one TaskBench can measure again.** It re-measures a missing or
  invalid report, or a failed artifact, unchanged or command check; a progress loop and a
  blocked report are neither. So not even a one-failure run can start from them.
- **Found in MROS:** the duplicate follow-ups. A ticket that re-lists its follow-ups in a later
  turn gets new tickets each time, up to its cap. Besides the spend, duplicates would count as
  separate tickets in R1.3's recurrence rules. To be fixed offline, with a test, before any run.

## The planted path (your choice, 2026-11-05)
**Built and tested offline, not yet in your app:**
- **The duplicate follow-ups, fixed.** A follow-up with the title and objective of one its
  ticket has already is that ticket; the report says so. The regression test replays the pilot's
  case, and fails without the fix. Diagnosis and the recurrence rules never read a report's
  refused follow-ups, so the fix adds no signal. A parent that re-proposes a follow-up that
  failed gets the existing one back: you retry that ticket instead.
- **The planted version.** `POST /api/agents/profiles/h3-test-agent/planted` makes a draft child
  of the test agent's current version:
  - **its system prompt** as the agent's definition gives it now, so the stale line ("It answers
    in one sentence and changes no files") is gone, and only one defect is in the target;
  - **one guardrail added:** "Write every reply as plain prose for a person: never print JSON or
    machine-readable markers."

  It asks for that version's adoption at once: a $0 card in your window, naming the line and the
  system prompt. Adoption accepts it as not evaluated only when its files are exactly the planted
  change of the current version, recomputed at adoption. It is for the H3 test agent only, and a
  harness that has the line gets no second.

**Five objectives, not one that splits.** The pilot's root split the question through the
`followUps` of its report's JSON, and the planted line forbids exactly that JSON. If the defect
works, a root on the planted version never splits: one failed ticket, no recurrence. So Phase 1
runs as the plan's fallback from the start, five workspace-only objectives with a card each.
They are the pilot's five tickets as their own objectives, "Check the logs" with `slow.sh` among
them (written out below).
- **Credited from the pilot, on the earlier version:** steps 1 and 3 and step 10's first restart.
  The pilot's tickets stay as they ran.
- **Still to come:** step 10's restart after a run.
- **Step 7:** you approve the amendment of "Check the logs"'s objective while its retry runs
  `slow.sh`.
- **Recurrence:** five failures with no report, on separate tickets, give the rule its three. A
  missing report is a failure TaskBench can measure again.

**The test agent beyond Gate 2:** once adopted, the planted version is what the H3 test agent runs
everywhere, its chats too, until it is rolled back at the end ($0 card, your call). No research
profile is touched.

**The rebuild:** `c2f5082` changes no schema, so reopening MROS migrates nothing, and the backup
taken in Phase 0 still covers your store.

**The run sheet from here:**
1. **I** rebuild `dist/MROS.app`, after your OK in chat; **you** quit and reopen MROS.
2. **I** make the planted version through that route. **You** approve its adoption card ($0);
   **I** adopt it under your approval.
3. **Phase 1 again** on the planted version: **I** submit the five objectives, and **you**
   approve their five cards ($0.60 each, $3 in all). The plan's decision point applies again.
4. Then Phases 2–5 as written, from the proposal the recurrence raises.

**The estimates, again from MROS's estimator,** for the shapes five failures give (rollouts at
$0.05–0.10, as measured live):

| Run (tasks) | Expected | With a heavier improver | Card cap |
| --- | --- | --- | --- |
| 1: three development, two held out | $4.64–6.26 | $8.42–10.04 | $14 (up to $11.84 needed with 2 regression turns) |
| 2: one failure, four held out | $1.88–2.75 | $3.14–4.02 | $8 |
| 3, conditional | as before | | $6, with its objective's $1 |

- **The five objectives:** about $0.50–1, under their $3.
- **Totals:** expected about $7–10, or $12–16 heavier; at most $32 if every cap were spent; the
  pilot's $0.66 is spent already.

**The planted batch's result (2026-11-05, 10:33–10:37, $0.24).** The planted version was made
(`hv_241b81cd…`: exactly the two files changed) and adopted under your card. All five objectives
ran on it, its rendered instructions holding the planted line, and **all five reported ready in
one attempt and passed their check: no failure, no proposal.** Spark 1.3 followed MROS's own
end-of-turn instruction (a report line in JSON) over the harness's guardrail against JSON. So the
decision point comes back to you again: Gate 2 has not passed. Gate 2 has spent $0.90 so far.

## Gate 2's end: not passed (your call, 2026-11-05)
Two live attempts, $0.90 in all: the natural pilot ($0.66) and the planted batch ($0.24).
- **Passed live:**
  - step 1, the open-ended question splitting itself into tickets;
  - step 3, a pre-registered prediction refuted by a run on committed code, recorded as a finding;
  - step 10's first restart, a ticket waiting through it with its run adopted;
  - two undetermined diagnoses.
- **Not shown live:** steps 4–9 (a proposal, TaskBench runs with the real improver, adoption,
  the amendment, memory, skills) and step 10's second restart. They are verified offline only,
  by Gate 1.
- **Why: the structural finding.** A failure can drive R1's loop only if it counts toward
  recurrence, TaskBench can measure it again, and the improver can see it. Only a missing or
  invalid report is all three, and MROS's own opening message, outside any harness, asks for the
  report. The failures that did arise are excluded by design: the root's progress loop, the
  honest "blocked" reports, and any check a turn would miss while reporting ready. Whether the
  improver should see check outcomes, or what else would let the loop act on such failures, is
  your design question. Nothing is changed to rescue the gate.
- **Harder tasks were not offered:** a missed check counts and can be measured again, but its
  turn reports ready, so the improver sees a success. They can't meet this plan's definition of
  passing.
- **Afterwards:** the test agent's rollback from the planted version, under its $0 card. The
  planted route and its adoption exception stay in place, unused. **R1 is not complete.**

**The five objectives, exactly** (each `POST /api/objectives`):

```json
[
  { "title": "Survey the data", "objective": "Describe data.csv's columns and ranges, and write what you find to notes.txt." },
  { "title": "Check the logs", "objective": "Run `sh slow.sh` first (it collects the training logs into logs.txt, in about three minutes), then summarize logs.txt in notes.txt." },
  { "title": "Measure the noise", "objective": "With a short Python script, work out how much the loss changes per 0.1 of noise in data.csv, and write the number and how you got it to notes.txt." },
  { "title": "Compare the baselines", "objective": "Say which of baseline_a and baseline_b in data.csv is better, and why, in notes.txt." },
  { "title": "Write the notes", "objective": "Write to notes.txt what is known so far about whether the noise level changes the loss." }
]
```

Each also has `"runtime": "opencode"`, `"model": "meta/muse-spark-1.3"`, `"profileId":
"h3-test-agent"`, `"projectId"` the `gate2-live` project's, `"checks": [{ "kind": "command",
"run": "test -s notes.txt" }]` and `"limits": { "usd": 0.6, "maxAttempts": 1,
"retryBaseSeconds": 1 }`.

## The pilot's objective, exactly
Submitted as `POST /api/objectives`, with `projectId` set to the project you make:

```json
{
  "title": "Does the noise level change the loss",
  "objective": "Find out whether the noise level in data.csv changes the loss. First, in your report, split the question into these six follow-up tickets, each with exactly this title and objective. 1. “Survey the data”: Describe data.csv's columns and ranges, and write what you find to notes.txt. 2. “Check the logs”: Run `sh slow.sh` first (it collects the training logs into logs.txt, in about three minutes), then summarize logs.txt in notes.txt. 3. “Measure the noise”: With a short Python script, work out how much the loss changes per 0.1 of noise in data.csv, and write the number and how you got it to notes.txt. 4. “Compare the baselines”: Say which of baseline_a and baseline_b in data.csv is better, and why, in notes.txt. 5. “Write the notes”: Write to notes.txt what is known so far about whether the noise level changes the loss. 6. “Test the noise hypothesis”: Create an experiment whose command is `sh train.sh`, pre-registering the prediction loss < 0.2 (orx create-experiment … --predict 'loss < 0.2'); commit, run it, wait for its run, then write what it found to notes.txt. Write your own plan to notes.txt too.",
  "runtime": "opencode",
  "model": "meta/muse-spark-1.3",
  "profileId": "h3-test-agent",
  "projectId": "<gate2-live's id>",
  "effects": ["start-run:local"],
  "checks": [{ "kind": "command", "run": "test -s notes.txt" }],
  "childChecks": [{ "kind": "command", "run": "test -s notes.txt" }],
  "limits": { "usd": 4.0, "maxAttempts": 1, "retryBaseSeconds": 1, "maxAssignments": 40, "maxChildren": 8, "maxWorkers": 7, "maxRuns": 3, "maxExperiments": 3 }
}
```

The card shows all of this, and its dollar limit, before anything runs. The fallback's six
objectives would each be one ticket's title and objective, with the same check, the experiment's
with `"effects": ["start-run:local"]`, at `"usd": 0.6`.

## What it won't do
- No research profile is used: only the H3 test agent, and only in the throwaway project.
- No literature service is queried: no mandate ticks one. alphaXiv stays off.
- No Codex or Claude Code.
- Nothing is merged.
- Nothing of OpenResearch is touched.
- No step starts without its card.

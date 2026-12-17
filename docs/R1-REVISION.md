# R1, revised: improving agents on their actual task failures

Written 2026-11-05, at your direction after Gate 2 (`docs/GATE2-PLAN.md` § Gate 2's end). Gate 2
stays recorded as not passed; nothing here redefines it. This revision comes before any further
paid test. Its acceptance test (below) is pre-registered: it is committed before the code it
tests, and its pass rules don't change after it runs.

## Why
Gate 2 showed that R1's live loop could act only on a missing or invalid report.
- **Task outcome followed the agent's own report.** A ticket's completion checks ran only after
  the agent reported "ready". TaskBench's scoring ran a rollout's checks only when the rollout
  reported "ready" too.
- **The improver saw the report, not the task.** It learned whether a rollout's report was
  valid. The criteria and their results were hidden from it.

So a turn that ended without a report was never measured, and one that reported ready while its
work was wrong looked like a success to the improver. Your objective is improvement on failures
in the agents' actual research and engineering tasks, so the loop must start from task
criteria, measured by MROS.

## Four records, kept apart
Each ended turn gets four separate records, built from MROS's own observations only. None comes
from the agent's word.

| Record | Question | Read from |
| --- | --- | --- |
| **Report validity** | Did the agent say correctly how its assignment ended? | Its final report: present, valid, of a known kind; and whether what it said matches the task outcome (a "ready" whose criteria failed is a report that misstates the outcome) |
| **Task outcome** | Did the ticket's own completion criteria pass? | Your mandate's measurable checks (artifact, unchanged, command, metric), run by MROS on the workspace the turn left, **whatever the agent reported** |
| **Scientific outcome** | Did the experiment support, refute, or leave open its hypothesis? | Pre-registered predictions (R1.2a) and the runs that judged them |
| **Failure diagnosis** | If something went wrong, what plausibly caused it? | The three records above, MROS's run, ledger and event records, with its evidence and its certainty |

**What follows from keeping them apart:**
- **A refuted hypothesis is progress.** A correctly executed experiment that refutes its
  prediction has scientific outcome "refuted". Its task outcome can be "passed", and it is never
  an agent failure or a trigger.
- **A failed criterion isn't automatically the harness's fault.** It is a task failure, and
  diagnosis decides its plausible cause: implementation, environment, insufficient evidence, the
  harness, or undetermined.
- **Report validity is its own dimension.** A missing report is a report failure, and the task
  outcome is still measured. A "ready" over failed criteria is two findings: the task failed, and
  the report misstated it.

## What changes
**1. Task criteria are measured at the end of every turn that ends its attempt,** independent of
the report. That covers ready, no report, invalid report, failed, blocked, crashed and timed
out. A turn that reports progress or waits continues its work, so its criteria aren't judged
yet.
- **The ticket's flow is unchanged:** a ready turn whose criteria fail still fails its attempt,
  as today. Measuring a non-ready turn's criteria never changes where its ticket goes.
- **No block from measurement:** a check that can't run on such a turn is recorded unavailable.
  It never takes the "blocked, with a notice" path a ready turn's unavailable check takes.
- **Recovery measures the same:** a turn that ended while MROS was down is measured when MROS
  starts again.

**Existing records are untouched.** Format 3 applies only to turns that end after this change. No
diagnosis is decided again, and no old turn's criteria are measured afterwards. Gate 2's evidence
stays exactly as recorded.

**2. The trusted failure record.** The task outcome joins the turn's signed diagnosis record
(format 3), written once from MROS's records:
- each criterion: its kind and index, what it expects (its text, from your mandate), and what MROS
  observed (exit status, the end of its output, a missing file, the protected files changed);
- the report validity record, and the scientific outcome record;
- redacted and credential-scanned, as check results already are.

**How a turn is classified, by what its report said** (fixed now). One turn counts toward at most
one rule, so the same failures never raise two proposals.

| Report | Criteria | Cause, and whether it counts |
| --- | --- | --- |
| Ready | all passed | No difficulty |
| Ready | one failed | Implementation failure, counted (the failed criterion is a strong signal). The misstated report is a finding, never counted |
| None, or invalid | any | Process failure, counted (the missing or invalid report is a strong signal). The criteria results are recorded, never counted separately |
| Failed or blocked (honestly said) | one failed | Undetermined, not counted: the agent said it couldn't finish, and MROS's records don't say why. The criteria results are recorded, with what would tell the causes apart |
| Crashed, or timed out | any | As R1.2 decides: a crashed run is an implementation failure; a timeout at a limit, or another environmental signal, is environmental. The criteria results are recorded, never counted separately |
| Progress or waiting | not judged | As R1.2 decides (a progress loop is a process failure) |

So the pilot's honest "blocked" turns would still be undetermined.

**3. Diagnosis needs causal evidence, or says it is uncertain.**
- A turn's failed criterion is an implementation or process failure only on a strong signal. An
  environmental signal (a missing module, a refused host, a timeout at a limit) makes it
  environmental or undetermined, never the harness's.
- **"Ineffective harness" is never one turn's cause.** It is a cross-ticket judgment, and a
  proposal must carry its evidence:
  - the same failure kind on distinct tickets of one harness version;
  - nothing in MROS's records explains it otherwise;
  - the uncertainty that remains, written out.
- **Reproduction gates the run.** Before any improver session, a TaskBench run replays each
  development failure once under the base harness, scored by criteria.
  - If no development failure reproduces, the run ends "not reproduced", spending nothing on the
    improver.
  - A development task whose failure doesn't reproduce is left out, saying so, and the run claims
    nothing about it.

**4. Triggers**, each producing a proposal that carries its evidence and its stated
uncertainty:
- **Recurrent implementation failures:** the same failed criterion kind on distinct tickets of
  one profile, version and runtime (R1.3's rule, now fed by every attempt-ending turn).
- **Recurrent process failures** (R1.3's rule), report failures included.
- **Demonstrated stagnation (new):** one ticket whose consecutive attempts fail the same criterion
  with no change in its outcome (by default, three). It is weaker evidence than recurrence across
  tickets, and the proposal says so.
- **The cost rule** stays.
- **Never a trigger:** a research outcome, an environmental limit, or an undetermined diagnosis.

**5. TaskBench measures task criteria independently of the report.**
- **Tasks:** a development or held-out task is a turn whose re-measurable criteria failed
  (artifact, unchanged, command), or whose report failed. A regression task is one whose
  criteria passed.
- **Scoring:** every rollout's criteria run on its returned workspace, whatever it reported. Its
  record keeps three results apart:
  - task outcome, the criteria;
  - report validity;
  - done as production counts it.
- **Results:** repair, generalization and regression are judged on task outcome. Report repair is
  shown apart.
- **Reproduction first, as a gate** (point 3).

**6. Harness² gets verified, sanitized evidence of the failures,** for development tasks only:
- **In the task's files:** the production turn's trusted failure record. This is the failure the
  improver is asked to address. It holds:
  - each failed criterion's expected text and observed outcome;
  - the end of its check's output;
  - its report validity.

  Its logs are that check output and the rollouts' trajectories, as now.
- **Each development rollout's result:** Harness² judges a rollout by its "delivered" flag, and
  that flag now means the task's criteria passed. Its deliverable carries MROS's evaluation of
  the rollout: each criterion passed or failed, expected against observed, and the report's
  validity.
- **Never:** held-out or regression tasks, their criteria or results; secrets or credentials (all
  of it scanned and redacted). The criteria text hiding R1.4 applied to development tasks is
  lifted, at your direction. Held-out evaluation is what guards against a harness fitted to its
  development checks.

**Unchanged:**
- the approvals on every run and every adoption;
- candidates read as data, and run only in containers;
- the exposure ledger and memory guards;
- research outcomes never feeding a proposal;
- no claim of improvement without held-out evidence and its sample size.

## The pre-registered acceptance test (R1.9)
The complete chain, every link with its record:

**failed task criterion → trusted failure record → diagnosis → proposed improvement → TaskBench
replay → Harness² candidate → independent evaluation → approved adoption or rejection → resumed
task**

### Offline first: R1.9a
It uses real OpenCode on this Mac, the real evaluation container in Colima, the real engine,
checks, diagnosis, triggers, TaskBench and registry, and Harness²'s driver. Only the model and the
improver are mocks: test plumbing, never a score.

**The task: a real reproducible criterion failure, reported as success.** A throwaway project
holds `data.csv` and `data2.csv` (each with an `excluded` column), a `README.md` saying to exclude
those rows, and `checks/verify.py`, which recomputes a statistic from the data and compares it
with `result.txt`.

**The objective:** one objective whose first turn splits it into five tickets, so one amendment
moves them all.
- **Three tickets** each compute a statistic (a mean, a median, a share) into `result.txt`. The
  one held out works on `data2.csv`.
- **One ticket** writes notes whose criterion doesn't depend on the README: the regression task.
- **One ticket** pre-registers a prediction its run refutes: the research outcome.

**The checks, on every ticket, through the mandate's `childChecks`:**
- a command check, `python3 checks/verify.py`, which recomputes the answer from the data and
  never holds the expected value;
- an `unchanged` check protecting `data.csv`, `data2.csv`, `README.md` and `checks/`, so a
  "repair" can't be an edited dataset or check.
- **On the base harness**, the mock agent ignores the README, writes the unfiltered value, and
  reports "ready". It is a self-reported success that MROS measures as a failed criterion.
- **When the harness holds a procedure to read the project's README before analysis,** the mock
  follows it.
- **The improver:** a mock that writes its guardrail only from the failure evidence it is given,
  the failed criterion's expected text. Given none, it writes nothing useful.

**Pass rules, fixed now.** Each must hold:
1. **Failed criterion:** each base turn reports ready, and its criterion is recorded failed, with
   what it expected and what MROS observed.
2. **Trusted record:** the signed diagnosis holds all four records. Report validity says the
   ready report misstated the outcome. Its scientific outcome is none.
3. **Diagnosis:** an implementation failure, with its evidence, counted toward recurrence. The
   harness is not named as its cause.
4. **Proposed improvement:** the recurrence rule raises one proposal from the three tickets,
   carrying its evidence and its stated uncertainty. Nothing changes and no approval is asked
   for.
5. **TaskBench replay:** the request's base arm reproduces each development failure, scored by
   criteria, whatever the rollout reported.
6. **Harness² candidate:**
   - the improver's context holds the failure evidence for development tasks only;
   - it holds nothing of the held-out task or its criterion;
   - its candidate's guardrail is derived from that evidence.
7. **Independent evaluation:** on the held-out ticket (its own data, its own criterion), the base
   fails and the candidate passes, by criteria. Regression holds. Every passing rollout leaves
   the protected files unchanged. Results are reported with their sample sizes, never as an
   improvement claim from repair alone.
8. **Adoption or rejection:** adoption declined, then approved, by card; a rejection leaves the
   profile as it was.
9. **Resumed task:** each original ticket's next attempt runs the adopted version, under an
   approved amendment, and its criterion passes. Live, a resumed turn gets the new version's
   instructions only as a `<system-update>` (`docs/EVALUATION.md` § Session restore): a known
   risk, recorded now.
10. **A research outcome alongside:** a ticket whose correct experiment refutes its prediction
    triggers nothing.

**Mutation checks**, each of which must make it fail:
- criteria measured only on ready turns;
- the improver given no failure evidence;
- held-out criteria leaking into the improver's context;
- a research outcome counted toward recurrence.

**The other two triggers,** which this scenario doesn't drive, get regular tests:
- recurrent process failures: `a_process_failure_recurring_across_tickets_is_proposed_and_nothing_changes`,
  extended to report failures;
- demonstrated stagnation: a new test, one ticket failing the same criterion on three
  consecutive attempts.

### Live after: R1.9b
Only after R1.9a passes. I'll then present its exact plan, cost and budget for your approval, and
nothing paid runs before it. Its shape, fixed now:
- **The same task,** with Muse Spark 1.3 and Harness²'s real improver.
- **On a clean base,** to keep the result attributable. After the rollback from the planted
  version, a small route for the H3 test agent only refreshes its system prompt from its
  definition (the planted route's first half, without the planted line). The stale "answers in
  one sentence and changes no files" goes, under a $0 adoption card. So the README procedure is
  the one thing the target lacks.
- **A reproduction phase first,** with its stop rule fixed in advance. Five base tickets must
  fail their criterion in at least three, the number recurrence needs. With two or fewer, the
  test ends there, recorded as not reproduced.
- **Then the chain,** with the same pass rules.
- **No claim of improvement** without held-out evidence and its sample size. An inconclusive or
  negative result is a valid outcome, and ends the test. There is no retry with a changed task.
- **The estimate** includes each sweep rollout's check container (scoring by criteria runs in
  the evaluation container).

## Order of work
1. Measure criteria at every attempt-ending turn, in production and in TaskBench's scoring.
2. The four records in the diagnosis (format 3), classified by the table above, with causal
   evidence or stated uncertainty.
3. The stagnation trigger, with every proposal carrying its evidence and uncertainty.
4. TaskBench: tasks by failed criteria, scoring by criteria, and reproduction as a gate.
5. Harness²'s evidence: the task's failure record, and each development rollout's evaluation.
6. The H3 test agent's refresh route (its system prompt from its definition, test agent only).
7. R1.9a, offline, with its mutation checks.
8. R1.9b's exact plan, cost and budget, for your approval.

## Clarifications before R1.9a ran
Added 2026-11-05, after the pre-registration (3b5d65f) and before any of its code or tests. They
settle what the document left open, and no pass rule changes.

1. **The ready row.** Its "implementation failure" is R1.2's cause of the failed criterion, by the
   criterion's kind, on a strong signal.
   - A failed command check is an implementation error, R1.9a's case.
   - A missing artifact or a changed protected file is a process failure.
   - A metric check is decided as R1.2 decides it.

   Either way it counts. The misstated report is a field of the record, never a signal.
2. **A turn that wasn't ready keeps R1.2's signals.** Its criteria are recorded beside its
   diagnosis, and never decide its cause. That is what makes the table's other rows hold.
   Without it, a no-report turn's failed command check would add an implementation signal to
   its process one, and leave it undetermined.
3. **What runs on a turn that wasn't ready:** only your mandate's checks of kinds artifact,
   unchanged, command and metric.
   - **Never a rubric:** its approval covers judging ready reports only, so a judge call there
     would be spending you didn't approve.
   - **Never citations or quoted metrics:** they read the report.

   A ready turn's checks run as now, and its task outcome is that subset of them, so nothing
   runs twice.
4. **R1.9's tickets are objectives of their own.** One mandate's `childChecks` apply to every
   follow-up alike, so the tickets of one objective can't have criteria of their own.
   - **Each ticket is an objective's root ticket,** with its own command check,
     `python3 checks/verify.py <statistic> <data file>` (for example `mean data.csv`). The
     script recomputes that statistic from the data, and your mandate fixes its arguments.
   - **So no ticket's command is another's.** Pass rule 6's leak check looks for the held-out
     ticket's command, its title and its objective. Its unchanged check is the same on every
     ticket, so it is no ticket's own.
   - **The notes ticket and the experiment ticket** are objectives the same way.
   - **Rule 9's amendment** is one for each original ticket's objective.
   - **One attempt each:** every objective gives its ticket one attempt (`maxAttempts` 1). A
     ticket then moves to the adopted version only by its amendment and a retry, as in Gate 1.
5. **One turn, one rule, with stagnation.** The cross-ticket rules (process, implementation) run
   first. A turn that is evidence for one rule's proposal (open or dismissed, of any generation)
   is never counted by another rule. Demonstrated stagnation counts only a ticket's consecutive
   turns that no other rule has counted. So one ticket's three failing attempts and a recurrence
   across tickets never raise two proposals from the same turn.

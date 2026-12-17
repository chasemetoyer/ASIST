# A.S.I.S.T.: the I1 + U1 master plan

**Status (2026-11-08):**
- **I1:** I1.0–I1.9 built and deployed. I1.10, the sync, waits on your D9 decision. Its gate isn't
  passed: two rows failed as pre-registered (`docs/I1-GATE-RESULTS.md`). Whether I1 is complete is
  your call.
- **U1:** complete, by your call at its gate (`docs/U1-GATE-RESULTS.md`).

The plan below is kept as it was written.

**Status as written: revised with your decisions (2026-11-06, 23:10 EST); nothing built yet.**
- **How it was written:** while R3's live run waited, from a read-only audit of the repository at
  `cb480c4` (the code, the docs and the tests; your live store was not opened).
- **Reviewed:** an independent reviewer then checked the plans against the code. Its 12 findings,
  each confirmed in the code, are folded in.
- **Your decisions** (§0) then changed the order: R3 is paused, and I1 starts now, before R3
  passes. U1 follows I1, in Design A.

The companion documents:
- `docs/I1-PLAN.md`: the executable plan for Unified Observability.
- `docs/U1-PLAN.md`: the executable plan for GUI design and customization.
- `docs/ASIST-DESIGN-SYSTEM.md`: the design charter: Design A, with its remaining choices marked.
- `docs/I1-U1-TEST-MATRIX.md`: requirements mapped to verification.

## 0. Your decisions (2026-11-06, about 23:10 EST)
**R3 pauses, and I1 and U1 start now.** In your words: "lets stop this phase and come back here
after the model etc is built", "So we can have some observability, and actually see whats going
on".
- **R3's statuses are kept apart and documented as they stand** ("Never mislabel an unverified
  capability as passed"):
  - **Scientific workflow (S):** not reached. R3 stopped in stage 1 of 11, and no experiment ran.
  - **Operational recovery (O):** no obstacle has arisen.
  - **Harness² improvement (H):** not demonstrated. The Research Critic's live TaskBench run
    cleared nothing. No naturally occurring improvement opportunity has arisen in R3 yet, and
    that stays documented.
- **I1's start is authorized by you,** so the missing H doesn't block it: "should not
  automatically block I1 if I explicitly authorize progression". R2 and R3 stay not complete.
- **R3 returns later as the end-to-end test** (§11), in the redesigned app. Its continuation card
  expires on 2026-11-20 at 22:52 EST, which is the first open decision (§13 #1).

**Your corrections to this plan:**
1. **Provenance as separate dimensions.** "Separate information origin, verification method and
   uncertainty instead of forcing overlapping concepts into one exclusive provenance
   classification. An approved operation is not necessarily a verified scientific claim." This is
   now §3.
2. **Real rendering tests in I1.** "Include functional rendering, WebKit interaction and
   accessibility testing during I1, not only U1. Validate important workflows in the actual
   packaged macOS application as well." This is now D12, I1.0 and the test matrix.
3. **The credential-retention defect goes first.** "Prioritize the identified credential-retention
   issue. Fix future request handling, safely scan historical records without displaying secrets,
   and protect existing records, backups and evaluation replays. Do not destroy or rewrite signed
   historical evidence without an explicit migration and my approval." This is now D13 and I1.1a,
   I1's first stage.
4. **Research Memory defined.** "a cross-objective evidence ledger that is searchable and
   retrievable, including appropriately scoped access for future research agents. Preserve source
   provenance and project permissions." This is now D8 and I1.9.
5. **U1 in Design A.** "For U1, prefer Design A."
6. **The name.** "Keep A.S.I.S.T. as the public branding and MROS as the internal implementation
   name. Do not imply that Harness² updates model weights." This is now §1.

## Executive summary
**A.S.I.S.T. already records most of what I1 must show.** The audit found:
- a durable, append-only event log of 97 documented kinds;
- 41 of 60 tables signed, row by row;
- labelled reports, research records with three levels of evidence, a harness registry with
  signed adoptions, and MROS's own statistical results.

Two of the six views already exist by name (Agent Control Center, Harness Evolution). What is
missing is mostly connective:
- **Correct paging.** Events that share a millisecond can be skipped at a page boundary.
- **Provenance per field.** An event's `source` names who wrote the row, not whose words or whose
  action it records, so origin, verification and standing must be assigned per kind and field.
- **Spending per objective and per agent.** Calls aren't linked to tickets; Modal's spend is read
  only as a monthly account summary.
- **Cross-objective and cross-project queries.**
- **The timeline itself.**

**One defect in today's code comes first (§2; I1.1a).** The agent API stores every request an
agent makes in full (path, query and body), including requests MROS refused as credential-shaped,
and one search parameter (`field`) is never checked for credentials. It was found by reading the
code; no test has shown it yet, and your store wasn't scanned. By your decision, its fix is I1's
first stage, under your rules: future requests fixed, history scanned without showing a value,
records, backups and replays protected, and nothing signed rewritten without a migration you
approve.

**The proposed architecture is an extension, not a rebuild.**
- No new database or graph store.
- Event integrity is fixed first.
- A read model is built from the existing signed tables and the event log, behind filtered,
  cursor-paged endpoints.
- Six views are built in today's layout (I1). Then a semantic design-token layer and the approved
  visual direction are applied (U1).
- The scientific backend never changes for a visual reason.

**Design A, "Lab Notebook," is your choice for U1** (§8): Non-Brand Academia's restraint, with
technical diagrams drawn only from real state.

**What remains for you** (§13): R3's continuation before it expires on Nov 20; the event cursor;
I1's explorer width; any migration of historical records after the scan; two permissions on this
Mac (the WebKit download, and the privacy settings for checking the app's window); Research
Memory's cross-project grants; development aids; the Hugging Face sync; and U1.0's remaining design choices.

## 1. The name
**The public name is A.S.I.S.T., Autonomous Synthesis and Iterative Self-Training Lab** (your choice,
2026-11-06, kept at 23:10). It is branding only. MROS stays the internal name of:
- the binary, data paths, databases and API routes;
- the environment variables and event kinds.

A rename of any of those would be a separate, approved migration.

**Never implying that Harness² updates model weights** (your rule). Harness² changes an agent's
harness: its system prompt, guardrails, skills and tool guidance.
- The interface says A.S.I.S.T.
- The long form appears only together with its clarifying line (the About screen, the docs): "In
  A.S.I.S.T., self-training means the lab revises its agents' working methods: their prompts,
  guardrails, skills and tool guidance. It never trains a model's weights."
- No copy says Harness² "trains", "learns" or "fine-tunes".

## 2. The verified baseline
Statuses (only these four):
- **Verified:** a named test exercises it. Each row says whether that test runs **offline** (on a
  scripted store) or the behaviour was also seen **live** (on your store). Offline tests are
  plumbing, not evidence of live behaviour (ROADMAP's rule).
- **Built, unverified:** code exists, no test.
- **Partial:** some of the view's needs are met.
- **Missing:** nothing yet.

| Capability | Status | Evidence (audit) |
| --- | --- | --- |
| Durable event log, append-only, filtered reads | Verified, offline | `store.rs` events table; `/api/event-log` (run, kind, harness, ticket, assignment, correlation, `before`; at most 2,000); test `events_keep_only_allowed_fields_and_record_approvals` |
| Event paging without loss | **Missing (bug)** | `find_events` pages with `at < before`, newest first (`ORDER BY at DESC` with SQLite's implicit row number as tiebreak); events of one transaction share `at`, so some at a page boundary are never returned. Event ids are random (`new_id`), and the implicit row number can change when MROS runs `VACUUM` (`blank_env_values`) |
| Signed rows (identity) | Verified, offline | HMAC-SHA256, Keychain key; 41 tables; checked when read. Tests `signatures_bind_every_field_and_fail_closed`, `a_diagnosis_changed_outside_mros_is_never_evidence`, `a_research_plan_takes_its_missed_step_on_restart_and_refuses_a_forged_one` |
| Signed lifecycle (status, usage) | Missing | deliberately, today: assignment and effect signatures exclude status, outcome and usage; `events`, `model_calls`, `runs`, `reports` and `waits` are unsigned |
| Provenance of text and actions | Partial | `events.source` (`mros`, `gateway`, `job`, `agent`, `you`, `user`), `ticket_status.actor`, `reports.source`, `research_records.author`, judge labels. But `source` names the row's writer. `ticket-status` reasons and follow-up titles carry an agent's words under `mros`; `literature-query` (`engine/agent.rs:280`) records a request MROS carried out under `agent`; `tool-installed` and `runtime-sign-in` (`api.rs:1807`, `:1869`) are unsigned actions under `you` |
| Agent Control Center | Partial | `AgentsPage.tsx` (1,039 lines): runtimes, profiles, engine, needs attention, memory, tickets; one long scroll; no spend per agent |
| Task Explorer | Partial | ticket list (roots, at most 200) and ticket panel (tree, history with actor, reports labelled by source, checks, diagnosis, activity); no filter, search or paging; effects, subscriptions, triggers and events are fetched but never shown |
| Harness Evolution | Partial | `HarnessPage.tsx`: requests, candidates, TaskBench results, registry, diff, canary; lineage is an indented list; no join of a version to its production turns, quality records, adoptions and spend |
| Experiment Explorer | Partial | per-project Experiments pane (table and tree, logs, provenance, trackio); flat run history; R3's records in the Research pane; **no UI for sweep results**; nothing across projects |
| Research Memory | Missing | not yet defined: research records per objective (Research pane) and profile "improvement memory" (Agents) share the name; nothing searches across objectives; no listing of stored full texts |
| Activity Timeline | Missing | backend ready except paging; the UI shows only notices, a ticket's last 12 history rows and an assignment's activity |
| Spending attribution | Partial | `model_calls` keyed by approval (never null), grant, role and an overloaded `run_id` in eight forms (I1.2), NULL for a profile's direct turns; no ticket or objective column. Modal: the provider check reads Modal's monthly account summary (`modal.rs:194`, shown on Providers & Spending), not per sandbox; the launcher records each shard's start and end. Reported runtimes' usage is agent-reported |
| Restart reconstruction | Verified offline for work; Partial for history | tests `a_crashed_server_adopts_live_runs_and_keeps_their_full_logs`, `a_queued_run_with_tokens_of_its_own_fails_closed_after_a_restart` and the plan restart test above; a live restart was also checked after Phase 0. There is no restart event (the summary goes only to stderr); grants and the count of unrecorded observations (held in memory, `snapshots.rs:738`) are lost on restart |
| trackio sync to Hugging Face | Missing | trackio runs offline (`share=False`, empty egress allow-list); no hub code; the pinned client is `huggingface-hub==2.4.0` |
| Development aids | Missing (in the app) | used outside the app only (D10); nothing in `src/` or `ui/` |
| Design tokens and themes | Built, unverified | `theme.css` (Tailwind 4 tokens, OpenResearch's values per `reuse-ledger.md`), dark/light by token swap; no contrast test; muted text about 2.6:1 on white, below WCAG AA |
| Charts, lists, a11y tooling | Missing | no charting library, no list virtualization, no DOM or visual tests (`ui` tests are `node --test` over pure modules); focus rings are removed on 19 elements |

**A defect in today's code: stored requests can hold a credential.** This is confirmed by reading
the code. No test has shown it yet, and your store was not scanned.
- **Every request is stored in full.** The agent API's middleware passes each request's whole path
  and query, and its body, to `snapshots::observe`, for every route (`agent_api.rs:152–168`). It
  does so after the handler runs, so requests MROS refused are stored too. The path is kept in
  plain text; its signature covers the path's hash.
- **One parameter is never checked.** `leaks()` checks only a search's query and venue
  (`agent_api.rs:1073`). A credential-shaped `field` value passes `field_ok`
  (`literature.rs:470`). It then lands in the observation, the activity line (`activity.rs:67`)
  and the unsigned `literature-query` event.
- **Where it shows:**
  - the assignment's observations (`?bodies=1`, `api.rs:1380`);
  - its activity;
  - the event log;
  - later, anything I1 or U1 exports or screenshots.
- **Why the fix needs care.** Replay looks recorded literature answers up by the exact stored path
  (`evaluation_api.rs:534`), and observation rows are signed. Redacting stored rows in place would
  change replay's keys, and make those rows read as "changed outside MROS".
- **The fix:** D13 and I1.1a, I1's first stage.

**Where the docs and the code disagree** (the audit's list, abridged):
- `EVENT-SCHEMA.md` omits the sources `you` and `user`, and eight kinds R3 added:
  - `objective-continued`, `research-plan-continued`, `obstacle-injection-approved`, `r2-rechecked`;
  - `sweep-requested`, `sweep-started`, `sweep-not-started`, `sweep-results`.
- Documented payload fields are dropped by the allow-list: `credential-found.rules`,
  `quality-recorded.categories`, and `mandate-extended`'s fields.
- ROADMAP says events come "from trusted sources only", but `agent` events share the table.
- Several status lines are out of date: milestone 1's parity checklist and plan (both removed on
  2026-12-16), `HARNESS-REGISTRY.md`, `ARCHITECTURE.md`, and comments in `results.rs` and `sweep.rs`.
- **ROADMAP's I1 line on development aids says "with no guardrails"**, against the closed scope
  in `CONTROLS.md` and Claude Code's strict MCP configuration. That is a policy decision, not a gap
  (§13).

## 3. The shared product vision
A.S.I.S.T. is an independent research laboratory you can inspect.
- Every view answers three questions: what happened, how MROS knows it, and what needs you.
- Every statement on screen carries its provenance.
- A refuted hypothesis is a result, never an error.
- Decoration never imitates data.

**Every statement carries separate facts, never one exclusive label** (your correction 1). They are
assigned per event kind and field, from a table in `EVENT-SCHEMA.md`, when MROS reads the row. So
the history written before I1 is labelled by the same rules as new rows. `events.source` alone
can't decide them (§2).

| Dimension | The question it answers | Its values |
| --- | --- | --- |
| **Origin** | who produced it | an agent (its profile and turn); MROS (its own computation or record); the judge (a pinned model, named); you (your words or decisions); a source (a stored passage of a paper); a provider (its own usage figures) |
| **Verification** | how it was checked, and the result | none; an MROS check (a level-1 evidence check against stored text, a signature check, the arithmetic of MROS's statistics, a parser's validation), passed or failed; a model judgment (calibrated, with its accuracy, or uncalibrated), with its verdict; your review, with your verdict; an agent's review (the Critic's), with its verdict |
| **Standing** | what remains uncertain | settled, and by which check; open (pending, unavailable, waiting for your review); contested (its judgments disagree); superseded (a newer version exists); changed outside MROS (its signature fails) |
| **Authorization** (operational only) | who allowed it to happen | your signed card; an action you took at the window without a card; MROS's own rules; none |

**An approved operation is not a verified claim.** Approving the design card lets the experiment
run; it says nothing about whether the design's claims hold. Verification never authorizes
anything, either.

**The brief's five words become filters over these facts.** Nothing the brief required is lost, and
no filter excludes another.

| Filter | Shows what |
| --- | --- |
| Reported | origin is an agent, or a provider's own usage figures, or a field in an agent's words, such as a search MROS ran for one (revised 2026-11-07) |
| Observed | origin is MROS, recording something that happened |
| Verified | an MROS check passed |
| Approved | authorization is your signed card: an operation, never a verdict |
| Uncertain | standing is open, contested, or changed outside MROS (revised 2026-11-07: what MROS can no longer vouch for is uncertain) |

A claim can be Reported, Verified and Uncertain at once. For example: an agent wrote it, MROS found
its quote in the stored passage, and its inference judgment waits for your review.

**The judge's verdicts:** origin the judge; verification a model judgment, calibrated (with its
accuracy) or uncalibrated (the inference judge). They are never shown as an MROS check (the
enforced wording: "a model's judgment, not MROS's verification"). The Critic's reviews are an
agent's reviews.

**Two axes, never one.**
- **Operational state:** queued, working, waiting, blocked, failed, done, cancelled.
- **Scientific outcome:** pre-registered, supported, refuted, inconclusive, exploratory.

An inconclusive result is an outcome, not uncertainty: MROS's registered rule settled it. It is
settled by an MROS check (its statistics), and its outcome is inconclusive. The two axes get
different words, different shapes, and colors from different families, so a refuted hypothesis
never reads as a failed run.

## 4. The information architecture
### The objects and how they relate
```
Objective (root ticket) ── Mandate ── its cards (approvals, continuations, extensions)
  └─ Tickets (tree, deps) ── Assignments ── Turns (profile, harness version, runtime, model)
       │                          └─ observations · reports · diagnoses · quality records
       └─ Research records: question → novelty → hypotheses → critique → design → reviews
            └─ registration → sweeps (pilot / confirmatory) → runs → sweep results
                 → result → analysis → decision (+ obstacle) → write-up
Profiles ── harness versions (lineage) ── evaluations · TaskBench runs · adoptions · rollbacks
Approvals ── model calls (spend) ── grants
Events: the cross-cutting record that links all of the above by id
```

### One inspector per object
- Each object kind gets one detail pane, the **inspector**, reachable from every view through the
  existing `?pane=` URL shape. The kinds: objective, ticket, assignment, record, run, sweep,
  harness version, approval.
- I1 builds the inspectors working and plainly styled; U1 styles them.
- This is the main shared contract: the views list and filter, and the inspectors explain.

### Navigation
- **I1:** the rail adds Activity, Tasks, Experiments and Research Memory beside the existing Agent
  Control Center and Harness Evolution. Each fits today's page shell.
- **U1:** after your approval, the rail can be regrouped (a proposal; the design system has it):
  - **Research:** objectives, Research Memory, Experiments;
  - **Agents:** Control Center, Tasks, Harness Evolution;
  - **Record:** Activity;
  - **Workspace:** chats and projects;
  - **System:** Compute, Environment, Providers & Spending, Settings, Skills.
- **The command palette (⌘K) and the inspector** make every object one step away.

### Inside the current layout (I1's constraint)
- Pages render in an 880 px centred column today, and ROADMAP keeps that layout until you approve
  changes.
- Explorer views need more width. Whether I1's four new explorer routes may use the full window
  width is your decision (§13 #3). Without it, they stay in the column and wide tables scroll
  sideways.
- Everything else keeps the parity constants until U1 is approved.

## 5. User journeys
Each journey uses the same eight fields, and drives both I1's data needs and U1's screens.

**Journey 1: launching a research objective**
- **Objective:** start research in an area and watch the team move from literature to a design.
- **Entry:** Agent Control Center → New objective (the existing objective form).
- **Flow:**
  1. the mandate card, which states limits, team, judge and spending;
  2. your approval, with presence;
  3. the plan's stages on the objective's timeline;
  4. the choice card (question);
  5. hypotheses → critique → design → reviews.
- **Screens:** objective form, approval card, objective inspector (plan line, stages), Activity
  Timeline filtered to the objective, Research Memory (records as they land).
- **Records and APIs:**
  - `mandates`, `approvals`, `tickets`, `research_plan_steps`, `research_records`, `events`;
  - endpoints: `/api/tickets/{id}`, `/api/research/{root}`, `/api/event-log?correlation=`
    (cursor, I1.1).
- **Your approvals:** the mandate, the choice of question, each spend card.
- **Errors and uncertainty:**
  - held claims block a stage, named;
  - an unavailable judge shows "couldn't judge" (not "failed");
  - a stopped plan shows Resume with its reason.
- **Done when:** the plan line reads its end state; every stage is on the timeline with its
  tickets; Research Memory lists the records with their standings.

**Journey 2: investigating a scientific claim**
- **Objective:** follow a finding to its source and see what is uncertain.
- **Entry:** any claim chip (Research Memory, Research pane, a report).
- **Flow:** claim inspector:
  1. the claim's text (reported);
  2. its evidence links;
  3. the level-1 check (verified or not);
  4. the stored passage (observed: MROS's stored full text, with a quote highlight);
  5. the judge's verdict (a model's judgment, calibration named);
  6. the Critic's assessment (an agent's review);
  7. your reviews;
  8. its rule-9 standing.

  For an inference, its premises in turn.
- **Screens:** claim inspector, passage reader, citation graph (Research Memory).
- **Records and APIs:** `research_records`, `research_judgments`, `research_disagreements`,
  `research_reviews`, `literature_texts`; endpoints `/api/research/{root}` and the new full-text
  passage read.
- **Your approvals:** review a claim (supported or not, with a note), with presence.
- **Errors and uncertainty:**
  - a missing passage reads "MROS holds no full text of X";
  - requires-review is shown as open, never as passed.
- **Done when:** every link from claim to passage is followable in at most three steps, and each
  step's origin, verification and standing are visible.

**Journey 3: monitoring autonomous work**
- **Objective:** follow an active team; know when you're needed.
- **Entry:** Agent Control Center summary, then Task Explorer.
- **Flow:**
  1. profile cards (working, waiting, blocked counts, spend against limits);
  2. "needs you" list (pending cards, held stages, blocked tickets);
  3. a ticket's dependencies, waits and assignments;
  4. its live activity.
- **Screens:** Control Center summary, needs-you list, Task Explorer (list + tree), ticket
  inspector, assignment activity.
- **Records and APIs:** `/api/engine`, `/api/tickets` with new filters, `/api/approvals`, spend
  attribution (I1.2), the SSE stream.
- **Your approvals:** pause, resume and cancel need presence. Information-only controls are visibly
  different from authorizing ones.
- **Errors and uncertainty:**
  - an agent's "blocked" reason shows as **reported**, never as MROS's;
  - spend on reported runtimes is labelled agent-reported.
- **Done when:** from the summary, any blocked ticket's cause and the action it needs are two
  clicks away.

**Journey 4: reviewing an agent improvement**
- **Objective:** see a recurring failure, the proposed harness change, the independent comparison;
  then adopt, decline or roll back.
- **Entry:** a stagnation proposal (Control Center, needs you) or Harness Evolution.
- **Flow:**
  1. proposal (evidence: held turns, categories);
  2. draft;
  3. request card (price, judge caveats);
  4. run: reproduction, sweep, evaluation;
  5. results: the rule's parts, repair, held-out and regression with sample sizes;
  6. candidate diff;
  7. adoption card;
  8. version lineage;
  9. rollback.
- **Screens:** Harness Evolution (lineage graph), improvement inspector, version inspector (diff,
  evaluations, production turns on it, adoptions), adoption card.
- **Records and APIs:** `improvements`, `improvement_runs`, `harness_*`, `stagnation_*`,
  `quality_records`, TaskBench results files, model calls (spend); `/api/improvements/{id}`,
  `/api/harness-versions/{id}`, a new per-version evidence join (I1.2).
- **Your approvals:** the request card, the adoption card, the rollback card.
- **Errors and uncertainty:** the outcome taxonomy, said plainly:
  - demonstrated (cleared the rule; adopted or not);
  - inconclusive;
  - not reproduced;
  - no candidate cleared;
  - incomplete (stopped at a share).

  Never "improved" without the rule.
- **Done when:** a version's adoption is traceable to its run, the rule's numbers and your card.

**Journey 5: inspecting an experiment**
- **Objective:** follow an experiment from hypothesis and pre-registration to conclusion.
- **Entry:** Experiment Explorer, or a hypothesis in Research Memory.
- **Flow:**
  1. hypothesis and its prediction;
  2. design with registered tests;
  3. pilot (exploratory, figures);
  4. registration (your card);
  5. confirmatory sweep (shards, censored seeds with reasons);
  6. MROS's result (each test's statistics, each hypothesis's status);
  7. analysis claims;
  8. decision and obstacle;
  9. report.
- **Screens:** Experiment Explorer (lineage, runs, sweeps), sweep inspector (arms × seeds grid, real
  values), result inspector (statistics, intervals), report reader.
- **Records and APIs:** `experiments`, `runs`, `sweep_results`, R3 records; `/api/runs/{id}/sweep`,
  `/api/research/{root}`, a new cross-project listing (I1.2).
- **Your approvals:** the pilot card, the design card, the confirmatory card, any injection card.
- **Errors and uncertainty:**
  - pilot and confirmatory are never mixed;
  - censored seeds are shown with their reasons;
  - refuted and inconclusive are scientific outcomes, styled apart from failures.
- **Done when:** every number on the result is traceable to MROS's rows and its rule.

**Journey 6: returning after interruption**
- **Objective:** reopen A.S.I.S.T. and know what completed, failed, recovered or waits for you.
- **Entry:** home (the Activity Timeline's "since you were away" view).
- **Flow:**
  1. restart marker (new event, I1.1) with recovery counts;
  2. what ended while MROS was down, finished from exit files;
  3. adopted runs;
  4. effects marked uncertain;
  5. cards pending;
  6. plans stopped.
- **Screens:** timeline since your last visit, needs-you list.
- **Records and APIs:** `events` (cursor from your last-seen marker), recovery events, approvals,
  plan steps.
- **Your approvals:** none are needed to read; acting on an item goes through its card.
- **Errors and uncertainty:** an "uncertain" effect says so, with what MROS can't check.
- **Done when:** after a scripted restart, the timeline matches an independent record:
  - the restart script's own log of what it stopped and what was in flight;
  - and the signed tables (ticket status, plan steps, adoptions).

  It is never checked against the event log it reads from (I1-U1-TEST-MATRIX, I1-T2).

**Journey 7: a research agent consults earlier evidence** (your correction 4)
- **Objective:** an agent starting work finds what earlier objectives established, with each
  record's standing, instead of searching the literature again blind.
- **Entry:** the agent's `orx memory search` (a new agent API route), inside its turn.
- **Flow:**
  1. the search, scoped to what its mandate may read;
  2. matching records with their origin, verification and standing;
  3. the agent reads a record and its stored passage;
  4. it writes its own claims, citing the paper and passage, never another objective's record.
- **Screens:** the turn's activity (each memory read shown as an observed request), the Activity
  Timeline, Research Memory (which records were read, by whom).
- **Records and APIs:** `research_records`, `research_judgments`, `research_reviews`,
  `literature_texts`; `/agent/v1/research/memory` (new, read-only, observed and replayable).
- **Your approvals:** a grant on a mandate, for any objective outside the agent's own objective and
  project. There is none by default.
- **Errors and uncertainty:**
  - a held, superseded or open record comes back as such, never as established;
  - evaluator-only data never comes back: TaskBench's tasks, held-out verdicts, calibration cases,
    and the judge's own reasons;
  - a search outside the grant is refused, saying why.
- **Done when:** an agent's search returns exactly the records its scope allows, each with its
  facts, and the read shows in its turn's activity.

## 6. Dependencies across phases
- **I1 depends on:**
  - R3's data model, built and offline-verified: pilot, registration, result, obstacle and
    decision records, and sweep results. Their live rows are few, since R3 stopped in its first
    stage, so I1's views are also checked on scripted objectives that reach every stage;
  - not on R3 passing: you authorized I1 first (§0);
  - your open decisions where a stage needs them: the cursor (I1.1b), the explorer width
    (I1.4–I1.9), the WebKit download and the privacy permissions (I1.0), cross-project grants
    (I1.9), the HF sync (I1.10).
- **U1 depends on:**
  - I1's views and inspectors working;
  - the contracts below;
  - Design A (chosen), and U1.0's remaining choices;
  - an update to `reuse-ledger.md` when OpenResearch's token values are replaced;
  - no backend change: U1's gate checks that `src/` and `workers/` are unchanged since I1's gate,
    apart from exceptions you approve one by one.
- **R3's return depends on** its continuation, which expires on 2026-11-20 at 22:52 EST (§13 #1).
- **Shared contracts, fixed in I1 and styled in U1:**
  1. each statement's facts (origin, verification with method and result, standing, and
     authorization for operations) and their API fields, assigned per kind and field;
  2. the two axes' vocabularies (operational state, scientific outcome);
  3. the entity URL scheme and the inspector per kind;
  4. the chart data contract (values, units, n, interval, source rows);
  5. semantic token names (`--status-*`, `--outcome-*`, `--facts-*`, `--human-action`),
     aliased to today's tokens in I1 and given new values in U1.

## 7. Architectural decisions (proposed)
Each decision is reversible unless marked.

| # | Decision | Alternatives considered | Why |
| --- | --- | --- | --- |
| D1 | No new database or graph store; a read model over SQLite's events and signed tables, with derived queries and new indexes. Any schema change (a column, a table) is a separate decision of yours (§13) | a graph DB; a separate observability store | the relationships exist as foreign ids; volume is small (hundreds of tickets, thousands of records); one store keeps signing and recovery intact |
| D2 | Fix event integrity before any view: a lossless cursor (a `seq` column or the `(at, id)` keyset, §13 #2), filters by source, project, approval and objective, a restart event, the dropped payload fields, and each statement's facts (origin, verification, standing, authorization) assigned per kind and field on read | build views on the current API; one exclusive provenance label; mark only new events | views built on a lossy page, or on history labelled by its writer, would misrepresent history (Journey 6); one label can't say that an agent's claim was also checked (your correction 1) |
| D3 | Extend existing endpoints with filters and cursors; add new routes only where none exists (spend, research memory, cross-project experiments, per-version evidence) | a parallel `/api/observe/*` family | one place per object; fewer contracts to keep in step |
| D4 | Spending: derived attribution first. One mapping takes every `run_id` form and approval to a ticket, objective or profile, with an explicit "unattributed" bucket, and a test fails on an unmapped form; no migration. Columns only by your later decision, if queries prove slow. Modal: each shard's cost estimated from its recorded wall time and published rates, labelled an estimate, shown beside the monthly account summary MROS already reads | add columns now; attribute Modal from its billing | no migration for a read need; Modal's billing is monthly and account-wide, not per sandbox |
| D5 | Frontend data layer: the server notifies every entity a view shows; invalidation narrowed to that entity; a catch-up on reconnect; a visible "stale since" marker; cursor-paged hooks; polling removed only in I1's new views | keep polling; remove polling everywhere | 24 polling queries and broad refetch cost the live app now, but the stream drops updates while closed (`server.rs:52`), so it can't replace polling without a catch-up |
| D6 | Charts: small in-house SVG primitives (dot and interval plots, lines, grids), with uPlot only if long series need it | Recharts, visx, Plotly | few chart types are needed; full control over honesty (axes, n, intervals); no large dependency |
| D7 | Graphs: reuse `@xyflow/react` (already a dependency) and `lineage.ts` | Cytoscape, D3 force | already in the bundle and tested |
| D8 | **Research Memory (your definition):** a cross-objective evidence ledger, searchable and retrievable. It holds sources, passages, claims, hypotheses, designs, results and decisions, with their citation edges and each one's facts. Research agents read it through a read-only, observed agent route, scoped to their own objective, their project, and objectives you grant on their mandate. It never returns evaluator-only data or the judge's own reasons, and it never lets one objective cite another's records. Profile "improvement memory" is renamed "Lessons" in the UI | a knowledge graph with entity extraction; agents reading the store directly | uses only records MROS already signs; no model-extracted entities presented as fact; scoped reads preserve your project permissions and keep each objective's signed chain its own |
| D9 | trackio sync: one approval card per sync, a private Space only, metrics only (never logs, full texts or secrets), a preview of exactly what uploads, the egress opened for that sync alone | automatic sync | ROADMAP requires your approval per sync; it publishes data outside this Mac |
| D10 | A development aid stays outside the agents' sandbox, with its evidence scanned for credentials before anything is kept. No agent runtime can reach one: each runs without MCP servers, checked by a test | an MCP tool for agents | standing rules: a development aid is never a research agent's runtime dependency; the closed scope |
| D11 | Semantic token layer: I1 adds names aliased to today's values; U1 changes the values | restyle per view | U1 then changes values, not views |
| D12 | **Test tooling from I1.0 (your correction 2):** Playwright with WebKit (rendering, interaction, timing, later visual regression) and axe-core (accessibility), dev-only, beside the existing `node --test` view-model tests. Each check is labelled by what it reaches: WebKit (Playwright's); the packaged binary's own UI (Playwright against its loopback server, which tests that binary and its bundle, not the native window); or the packaged app's window (through macOS Accessibility, or a recorded walkthrough) | a DOM library such as happy-dom; Chromium-based tools; Safari's WebDriver as a fallback if Playwright's WebKit doesn't support this macOS | WebKit is the engine of the app's WKWebView; you asked for rendering, interaction and accessibility in I1, and for workflows checked in the packaged app |
| D13 | **The credential-retention fix (your correction 3):** future requests fixed (every parameter checked; a refused value never stored; replay checks a request the same way); history scanned read-only, reporting counts, rules and row ids, never a value; existing records, backups and replays protected by redaction on every output; signed history never rewritten or deleted without an explicit migration you approve | redact in place; leave as is | protects without destroying evidence; replay stays faithful; the scan can't leak what it finds |

## 8. The design direction: A, "Lab Notebook" (your choice)
The full specification is in `docs/ASIST-DESIGN-SYSTEM.md`. Design A keeps Non-Brand Academia as the
foundation: substance shown rather than styled, typography and layout doing the work, color spent
only on meaning.
- Warm graphite or paper; a serif for reading, a sans for the interface, mono for every number.
- Hairline technical diagrams only where they show real state, like your "How Tinker works"
  reference.
- Original ink spot drawings in empty states only.

**Why it fits the six views:**
- **Density.** The Activity Timeline and Task Explorer need many rows legible at small sizes, and
  A's index tables handle that.
- **Accessibility.** A has the fewest contrast risks.
- **Cost.** A needs no diagram renderer beyond the primitive I1 builds anyway, and no commissioned
  art.

**What it gives up:** distinctiveness at a glance, and it relies on typographic craft.

**Not chosen, kept on record:** B, "Field Instruments" (Nerdy Idealists lead) and C, "Field Notes"
(Gentle Humanists lead), in the design system's §3.

**The theme.** Your references are mostly light and saturated, while your directive asks for dark
graphite workspaces. A ships both themes; the default is yours at U1.0 (§13).

## 9. The implementation sequence
Each stage is tested, mutation-checked and committed, as in R1–R3. Each rebuild of
`dist/MROS.app` is at your OK, with the store backed up first, as in Phase 0. After each rebuild, a
read-only check confirms that R3's plan is still stopped and nothing ran.
- **I1.1a's code and offline tests, first:** the credential-retention fix (D13), with no download
  and no rebuild. If you choose R3's renewal card (§13 #1), it is built here too, so one rebuild
  carries both.
- **I1.0, once you approve its downloads:** the test tooling, the packaged-app harness, and the doc
  reconciliation, including the table of each statement's facts.
- **I1.1a's rebuild and packaged-app check,** with I1.0's harness, at your OK.
- **I1.1b:** event integrity: the cursor, filters, the restart event, dropped fields, lifecycle
  events, durable lost counts.
- **I1.1c:** each statement's facts assigned on read.
- **I1.2:** the read model and endpoints, Research Memory's included.
- **I1.3:** the frontend data layer.
- **I1.4–I1.9:** the six views, in dependency order: Activity Timeline, Task Explorer, Agent
  Control Center, Experiment Explorer, Harness Evolution additions, Research Memory with the
  agents' route. Each is tested rendered in WebKit, with axe-core, in its own stage.
- **I1.10:** the trackio sync (optional, by your card).
- **I1.11:** I1's gate, with the packaged-app checks.
- **U1.0:** U1's remaining design choices, and the inventory of today's features.
- **U1.1:** the tokens.
- **U1.2:** components.
- **U1.3:** the shell and navigation.
- **U1.4:** views restyled.
- **U1.5:** identity and illustration.
- **U1.6:** customization.
- **U1.7:** performance.
- **U1.8:** U1's gate.
- **Then R3's return**, as the end-to-end test (§11).

## 10. Risks, ranked
| # | Risk | Evidence | Likelihood | Impact | Mitigation | How it is checked |
| --- | --- | --- | --- | --- | --- | --- |
| 1 | Views misstate history because the data layer loses or mislabels rows | paging skips equal-millisecond events; the implicit row number can change on `VACUUM`; `source` names the writer, not the author | high, if unfixed | high | I1.1b and I1.1c before any view; a stable cursor; each statement's facts assigned per kind and field, on read | failing tests first; hand-labelled fixtures including rows written before I1; a restart test against an independent record |
| 2 | Observability exposes a secret | every agent request stored in full, refused ones included; `field` never checked for credentials; observations served with `?bodies=1` | medium | high | I1.1a first (D13): every parameter checked, refused values never stored, redaction on every output, a scan that shows no value, signed history untouched; a secret scan of every API output before any screenshot or export | a failing test with a credential-shaped `field`; replay's scores of recorded turns unchanged; the scan's output checked to hold no value; gitleaks over API outputs |
| 3 | R3 can't return: its continuation expires on 2026-11-20 at 22:52 EST, and MROS refuses a second continuation | `research_plan.rs`: no stage runs under an expired mandate; `continuation.rs`: "once an objective" | high, if I1 and U1 outlast it | high | your decision before I1.1a's rebuild (§13 #1): return after I1, or a renewal card built in that rebuild, which may also accept an expired continuation | the date; the renewal's own tests |
| 4 | Visual polish before workflows are right | the U1 temptation; directive standard 3 | medium | high | I1's views are functional and plain; U1 starts only after I1's gate and your direction | the gate order; journey walk-throughs |
| 5 | Scientific outcomes shown as success or failure | today's green/red habits | medium | high | two axes with separate vocabularies and token families | UI unit tests on words and tokens per outcome |
| 6 | Polling and refetch load slows the live app as history grows | 24 polling queries; broad invalidation; 299 records refetched every 5 s | high | medium | I1.3 targeted invalidation, cursors, virtualization | a performance budget test on a synthetic large store |
| 7 | Spending misattributed | an overloaded `run_id` in eight forms; Modal billed monthly per account; reported usage unsigned | high | medium | D4: one mapping with an "unattributed" bucket; labelled estimates beside Modal's monthly summary; "reported" provenance | every call maps to one attribution or "unattributed"; totals reconcile per approval |
| 8 | Scope creep into a knowledge-graph product | "Research Memory" is undefined | medium | medium | D8; your definition first | the stage's acceptance list |
| 9 | Breaking the native shell or parity tests | titlebar and vibrancy ties; parity baselines | medium | medium | I1 keeps the layout; U1 replaces the baselines deliberately | build checks; visual regression |
| 10 | Premature renaming | A.S.I.S.T. vs MROS identifiers | low | medium | branding only; any migration is separate | grep in U1's gate: no internal identifier changed |
| 11 | Brand overstates capability | "Self-Training"; generative motifs that look like activity | medium | medium | charter rules: decoration never imitates data, never animates idle | design review checklist |
| 12 | A view shows stale data as current | the stream drops updates while it is closed, and a reconnect fetches nothing it missed (`server.rs:52`, `events.ts`); records, sweeps and plan steps send no notification | high, if polling is removed | medium | D5: notifications per entity, a catch-up on reconnect, a "stale since" marker | a failure-injection test: drop the stream, write, reconnect, compare |

## 11. The acceptance strategy
Three gates, each with its own pre-registered rules (in the test matrix). Negative and inconclusive
results are recorded as such.
- **I1's gate:**
  - each view works on genuine records: your live store, read-only, plus scripted objectives that
    reach every stage;
  - each statement's facts are correct, and no secret appears;
  - restarts are reconstructed faithfully, checked against an independent record;
  - each view renders and responds in WebKit, and passes axe-core;
  - Journeys 3 and 6 and the credential redaction work in the packaged app, each check labelled by
    what it reached;
  - performance holds on a large synthetic history, measured in WebKit.

  Anything not checked is reported as not checked, never as passed.
- **U1's gate:**
  - the approved design is applied coherently;
  - each journey is walked;
  - WCAG 2.2 AA contrast and keyboard access hold;
  - no capability is lost: a feature inventory taken before U1 is ticked off after it;
  - visual regression baselines are approved by you.
- **The integrated acceptance: R3's return** (your decision). R3 resumes from its stop in the
  redesigned app and runs to its documented result: evidence repair, implementation, pilot,
  design, experiment, results, analysis, decision, write-up, and a restart, reconstructed in the
  new views.
  - It runs under its continuation card ($80; $3.72 spent when paused), or its renewal (§13 #1).
    The Modal pilot and the full experiment each get their own card.
  - R3's three statuses are reported apart: scientific workflow, operational recovery and Harness²
    improvement. None is shown as passed without its evidence.
  - Harness²'s path is walked only if a real opportunity arises. If none does, that stays
    documented.
  - A failure is never manufactured to show an improvement.

## 12. Out of scope, proposed separately
- A public website, or marketing material for A.S.I.S.T.
- Renaming internal identifiers.
- Multi-user or remote access.
- A mobile layout (the app is desktop-only).
- Model-extracted knowledge graphs.
- Exporting views as papers.

## 13. Decisions for you
### Decided on 2026-11-06 (§0)
- I1 starts before R3 passes, with R3 paused and its statuses documented.
- The credential-retention fix comes first, under your four rules (D13).
- Each statement's facts are kept apart: origin, verification, standing, and authorization for
  operations (§3). This replaces the question of where the judge sits.
- Rendering, WebKit interaction and accessibility tests in I1, with workflows checked in the
  packaged app (D12).
- Research Memory is your cross-objective evidence ledger, with scoped agent access (D8).
- U1 uses Design A.
- The name: A.S.I.S.T., never implying that Harness² updates model weights (§1).

### Decided on 2026-11-06, about 23:50 EST (your answers)
- **#1: build the renewal card,** in I1.1a's rebuild, recorded first as a dated change in
  `docs/R3-STAGES.md`. You approve the actual renewal on its own card.
- **#2: add the `seq` column.** Your store is backed up before the rebuild that applies it.
- **#3: full width** for I1's four new explorer views only. Every existing page keeps its column
  until U1.
- **#5's downloads:** approved, as named there. The privacy permissions stay yours, at I1.0.

### Still open, numbered as first asked
1. **R3's continuation expires on 2026-11-20 at 22:52 EST.** Decided: the renewal card (above). After that no R3 stage can run, and
   MROS refuses a second continuation of an objective. Nothing ends R3 at expiry, by reading the
   code; its work just can't run. Decide before I1.1a's rebuild, which could come within a day or
   two, between:
   - **returning to R3 right after I1,** before U1, within the card's window. I1's views would
     make it observable; U1's design would come after;
   - **a renewal card** (recommended, since you want to return after both I1 and U1). It is
     signed, append-only and $0, and it extends only the expiry, and only of a stopped plan. It
     would be a dated change to R3's pre-registered stages (`docs/R3-STAGES.md`), recorded before
     its code, and built in I1.1a's rebuild. Your option: let it accept an already-expired
     continuation too, so a missed deadline stays recoverable.

   Parked under R3 meanwhile:
   - its stop on the Novelty Analyst's 5 held claims;
   - 46 inferences waiting for your review (recounted at 23:35, after the judge ruled on wave 1's
     revisions); 54 of its chain's 80 claims don't pass yet;
   - $76.28 of its $80, unspent.

   **The pause is the plan's stop.** Resuming it, or reviewing its held claims in the window,
   moves R3 on and spends from its card. A restart re-reads the stop and starts nothing: the hold
   is recorded once, keyed by its claims (by reading the code; checked after each rebuild).
2. **The event cursor.** Decided: the `seq` column (above). Lossless paging needs a stable order:
   - **a `seq` column** (recommended): an additive migration, numbered in today's order, giving
     true insertion order;
   - **the `(at, id)` keyset:** no migration and lossless, but events written in the same
     millisecond show in a fixed, arbitrary order, since ids are random.
3. **I1's explorer width.** Decided: full width for the four new views (above). ROADMAP keeps the 880 px column until you approve changes. Design A's
   explorers use the full width. May I1's four new explorer views use it now, or wait for U1?
4. **Historical records, after the scan.** I1.1a's read-only scan reports how many stored rows,
   events and backups hold a credential-shaped value, as counts only. By default nothing is
   rewritten: outputs are redacted, and signed history stays intact. Any blanking would be an
   explicit migration for your approval. It would break those rows' signatures, so MROS would show
   them as "changed outside MROS" and their turns as not replayable.
5. **Two permissions on this Mac** (I1.0):
   - **The test tooling's downloads (approved):** from registry.npmjs.org, `@playwright/test`,
     `playwright` and `playwright-core` 1.65.0 (about 19 MB unpacked), `@axe-core/playwright` and
     `axe-core` 4.14.0 (about 3.5 MB); from cdn.playwright.dev, WebKit 27.2 for macOS 26 on Apple
     silicon (`webkit-mac-26-arm64.zip`, 85.8 MB). Playwright 1.65 supports macOS 26 officially.
   - **Checking the app's window:** driving it through macOS Accessibility, and screenshotting it,
     need the Accessibility and Screen Recording permissions, which only you can grant. Without
     them, those checks are walkthroughs recorded by hand.
6. **Research Memory's cross-project grants.** By default an agent reads only its own objective and
   its project. Reading another objective needs your grant on its mandate. R3's continuation grants
   none, and running work never gains access mid-run.
7. **Development aids:** ROADMAP's "no guardrails" line vs the closed scope (D10).
8. **The Hugging Face sync:** which private Space, where its token lives (Keychain), and whether to
   do it at all in I1 (D9).
9. **At U1.0:** the default theme, the font pair, the human accent, the rail grouping, KaTeX, the
   identity glyph, illustrations and the color-difference thresholds (`ASIST-DESIGN-SYSTEM.md`
   §13).

## 14. How these documents fit with the existing ones
- `EVENT-SCHEMA.md` stays the event reference. I1.1 updates it; it is not duplicated here.
- Milestone 1's parity checklist and baselines are retired only when U1 is approved, and replaced
  by A.S.I.S.T.'s own baselines. (Both were removed on 2026-12-16.)
- Milestone 1's plan's stage 8 (Research Memory) is superseded by I1.9. (That plan was removed on
  2026-12-16.)
- `reuse-ledger.md` is updated in U1.1 when token values change.
- ROADMAP's I1 and U1 entries will point to these files once you approve them.

# I1's gate (I1.11): pre-registered

**Version 1, pre-registered on 2026-11-07, before any of its new test code,** and committed on its
own: the commit order is the evidence. It follows `docs/I1-PLAN.md` § I1.11 and every row of
`docs/I1-U1-TEST-MATRIX.md` § I1. Nothing here is edited after its test code exists. A change after
that is a new version of this document, with why and at whose word, and each check is reported
against the version it ran under. Results go in `docs/I1-GATE-RESULTS.md`, never here.

## What the gate decides, and what it doesn't
- **Each matrix row gets one status:**
  - **passed:** every check named for it ran and held;
  - **failed:** a check ran and didn't hold;
  - **partly checked:** what ran held, and what wasn't checked is named;
  - **not exercised:** it couldn't run yet, with why and what it waits on;
  - **not built:** I1.10's rows, while the sync waits on your D9 decision.
- **A row passes only if its tests assert all of it.** Before the gate runs, each named test is read
  against its row. Where a test asserts less, the missing part becomes new gate code if it can be
  checked offline; otherwise the row is "partly checked". It is never shown as passed.
- **No overall verdict.** Whether I1 is complete is your call. The offline part passing completes
  nothing by itself; the live and packaged parts need your rebuild.
- **Every check is deterministic.** None rests on a model's behavior.

## Part 1: offline, run now
### 1a. Rows held by tests that exist (re-run under the gate)
Unit tests are named `module::tests::name`; the rest are in `tests/engine.rs` unless another file
is given. WebKit specs are in `ui/e2e/`, view-model tests in `ui/tests/`.

| Row | Held by |
| --- | --- |
| I1-E1 | `store::tests::paging_never_skips_or_repeats_events_and_survives_a_vacuum` |
| I1-E2 | `store::tests::each_event_filter_returns_exactly_its_events_and_uses_an_index` |
| I1-E3 | `each_start_records_what_recovery_did` (a real kill-9) |
| I1-E4 | `each_event_carries_its_facts_assigned_when_read`; `facts::tests::each_kind_gets_the_facts_its_row_in_the_table_gives`; `facts::tests::a_check_is_verified_only_when_it_passed_and_a_refuted_prediction_is_a_result`; `facts::tests::a_judgment_is_calibrated_only_when_a_calibration_that_verifies_held_for_it`; `the_claim_judge_counts_only_once_a_calibration_holds`; `store::tests::every_event_kind_the_code_writes_is_documented` |
| I1-E5 | `store::tests::documented_fields_are_kept_and_arrays_joined`; `store::tests::every_event_kind_the_code_writes_is_documented` |
| I1-E6 | `a_credential_shaped_request_is_refused_on_any_route_and_never_kept`; `every_output_redacts_what_was_stored_before_the_fix`; the credentials module's unit tests. Its gitleaks part is new (1b, item 4) |
| I1-E7 | `your_changes_to_the_judge_the_engine_and_settings_are_recorded` (`tests/api.rs`) |
| I1-E8 | `unrecorded_answers_are_counted_from_a_file_that_outlives_a_restart` (the file only; Part 4) |
| I1-E9 | `a_credential_shaped_request_is_refused_on_any_route_and_never_kept`; `credentials::tests::a_kept_request_holds_no_value_and_tells_two_values_apart`; `credentials::tests::a_tag_is_keyed_stable_and_tells_values_apart` |
| I1-E10 | `a_research_turn_replays_into_its_rollouts_own_store_and_is_scored_from_it` (its part D); `an_evaluation_replays_a_turns_literature_and_refuses_changes` |
| I1-E11 | `scan::tests::the_scan_counts_what_was_stored_and_shows_no_value_and_writes_nothing`; `scan::tests::the_scan_opens_stores_read_only` |
| I1-R2 | `spend::tests::each_run_id_shape_is_placed_by_lookup_or_listed_unattributed`; `spend::tests::every_grant_call_site_is_in_the_mapping`; `spend::tests::the_ledger_is_attributed_and_reconciles_with_each_cards_spend`; live in Part 2 |
| I1-R3 | `an_agents_pilot_sweep_runs_on_its_card_in_parallel_sandboxes_and_records_only_its_logs` (the estimate from shard timings); `control.test.ts` "each spend figure is /api/spend's own number, with its label" |
| I1-R4 | `held_turns_are_recorded_as_failures_counted_drafted_and_backfilled_at_your_word` (a version's evidence); `harness.spec.ts`; live in Part 3 |
| I1-R6 | `every_output_redacts_what_was_stored_before_the_fix` (every I1.2 route). Its gitleaks sweep is new (1b, item 4) |
| I1-R7 | `research_records_are_mros_own_with_their_evidence_checked` (Research Memory's phase); `an_agents_pilot_sweep_runs_on_its_card_in_parallel_sandboxes_and_records_only_its_logs` (a sweep's rows); `experiments.test.ts`; `experiments.spec.ts` |
| I1-D1 | `data.test.ts`: "each event names the queries it changes, narrowly"; "every query family is listed with what keeps it current" |
| I1-D2 | `z-scale.spec.ts` (four views); `first_pages_are_served_within_their_budget`, run with `--ignored`. The other two views are new (1b, item 10); the packaged spot check is in Part 3 |
| I1-D3 | the quiet checks in `timeline.spec.ts`, `tasks.spec.ts`, `experiments.spec.ts` and `memory.spec.ts`. The other two views are new (1b, item 11) |
| I1-D4 | `timeline.spec.ts` "the stream dropped…"; `smoke.spec.ts` "the page catches up from the event log when MROS rings" |
| I1-D5 | `store::tests::every_entity_a_view_shows_is_announced`; `a_write_that_adds_events_rings_the_doorbell_after_it_commits` |
| I1-RM1 | `an_agent_reads_research_memory_within_its_objective_and_project`. Grants on a mandate aren't built (your decision, master plan §13 #6), so "with a grant" is not exercised |
| I1-RM2 | `an_agent_reads_research_memory_within_its_objective_and_project`; seeded evaluator-only data is added if it is missing (the reading rule above) |
| I1-RM3 | `an_agent_reads_research_memory_within_its_objective_and_project` (observed); `a_research_turn_replays_into_its_rollouts_own_store_and_is_scored_from_it` (replayed the same); the cross-objective citation refused by `research::check_write`, its test found or added |
| I1-T1 | `timeline.test.ts`; `timeline.spec.ts` "a scripted objective's history, complete and in order, in both lanes…" |
| I1-T2 | `each_start_records_what_recovery_did` (`ticket_status`); the other signed tables are new (1b, item 6) |
| I1-T3 | `timeline.test.ts` "each row's lane follows its origin…"; `timeline.spec.ts` |
| I1-K1 | `tasks.spec.ts` ("every field shown"); `tasks.test.ts` "every section of the detail has a title, and none is left out silently" |
| I1-K2 | `tasks.spec.ts` ("a blocked cause in two interactions"); Journey 3's walkthrough in Part 3 |
| I1-C1 | `control.test.ts`; `control.spec.ts` |
| I1-C2 | `control.test.ts` "an authorizing control says why it can't act without you"; `control.spec.ts`; `secrets_endpoints_and_spending_need_presence_not_just_the_token` (`tests/api.rs`) |
| I1-X1, X2, X3 | `experiments.test.ts`; `experiments.spec.ts` |
| I1-H1, H2 | `explore::tests::a_runs_outcome_word_follows_its_records`; `harness.test.ts`; `harness.spec.ts` |
| I1-M1, M2 | `researchRecords.test.ts`; `memory.spec.ts`; Journey 2's walkthrough in Part 3 |
| I1-V1 | each view's spec renders it and runs axe-core (serious and critical violations: none). The keyboard part is new (1b, item 7) |
| I1-P3 | the WebKit harness (`ui/e2e/global-setup.ts`): its data and secrets in a temporary folder, removed after; read and stated. Live in Part 3 |

### 1b. New gate code, written after this document's commit
Each test guarding server code is mutation-checked.
1. **I1-E12, offline.** An engine test hashes every row of the 39 signed tables (by rowid, every
   column) and a backup's bytes. It then runs I1.1a's paths: refused requests on several routes,
   every redacting output read, the scan. The hashes after must equal the ones before.
2. **I1-R1.** One sweep over every endpoint I1 added or changed, on a scripted objective and the
   fixtures. Each row must carry `facts` with origin; verification, each entry with method and
   result; standing; and authorization where the row is an operation. Correctness per kind stays
   I1-E4's.
3. **I1-R5.** Two scripted objectives and one Research Memory search. Each entry's standing must
   equal the one `/api/research/{root}` gives that record, and the scripted records' standings must
   equal hand-labelled expectations.
4. **I1-R6, with I1-E6's gitleaks part and I1-G3's offline half.** Every endpoint's output on the fixtures, the credential
   tests' seeded fake values among them, is written to a temporary folder. gitleaks scans it
   (`--redact`, judged by its own exit code), and so do MROS's own rules. Each must find nothing,
   and none of the fake values may appear.
5. **I1-RM4.** A continued objective (R3's continuation): its turn's memory scope is its own
   objective and its project's, and the continuation grants nothing.
6. **I1-G2, and I1-T2's other tables.** A kill-9 during a research plan, after you've seen the
   timeline, with a plan step and a harness adoption made after that. After the restart:
   - every `research_plan_steps`, `ticket_status` and `harness_adoptions` row written after what
     you'd seen appears once, among the "since you were away" events of the kind that announces it;
   - no such event lacks its row;
   - the start's counts equal what the test left in flight.
7. **I1-V1's keyboard part.** In WebKit, each of the six views, by keyboard only (Alt+Tab, as
   WebKit reaches buttons; Enter; Space; typing):
   - reach its first filter, type, and submit;
   - reach its first row and open it with Enter, then reach the inspector's first control;
   - Alt+Tab leaves the view, so there is no trap.

   The Control Center and Harness Evolution have controls rather than rows: there, reach one that
   doesn't authorize anything and activate it.
8. **I1-DEV1.** A test of each runtime's launch configuration:
   - Claude Code's arguments hold `--strict-mcp-config` and no MCP configuration;
   - Codex's and OpenCode's configurations hold no MCP server, and turn MCP off where they can.

   A runtime that can reach an MCP server is a finding to fix (a behavior change, at your OK),
   never a softened rule.
9. **I1-DEV2.** gitleaks over any evidence a development aid kept in the repository, judged by its
   exit code.
10. **I1-D2, the other two views.** The Control Center's and Harness Evolution's first pages,
    timed in WebKit on the synthetic store, against the same 1 s budget.
11. **I1-D3, the other two views.** The Control Center's and Harness Evolution's requests over 10
    quiet seconds. Each polling query found is listed with what it polls, and passes only if that
    is a live stream (a running turn's output or status).

### 1c. What the offline gate runs
- `cargo test`, all of it, and `first_pages_are_served_within_their_budget` with `--ignored`.
- `npm run typecheck`, `npm test`, `npm run build` and `npm run e2e` (WebKit with axe, the scale
  tests last).
- The new tests' mutation checks. Earlier stages' mutation results stand in their commits.
- gitleaks on the staged changes before each commit, judged by its own exit code.

## Part 2: live and read-only, needing nothing from you
- **First:** a read-only check that R3 is still stopped and nothing is running.
- **I1-R2, live:** `spend::tests::a_live_store_places_every_call`, run with `--ignored` and
  `MROS_SPEND_LIVE_DB` set to your store, opened `mode=ro`. Every model call must be placed, and
  the totals must reconcile to the cent.
- **I1-E11, again:** `mros audit-credentials` over your store and backups, read-only. It reports
  counts only.

## Part 3: after the rebuild, at your OK
**Why the live view checks can't run before it.** The packaged app predates I1's views and
endpoints. A debug build on a copy of your store couldn't verify its signatures without your
signing key, so every record would read "changed outside MROS". Giving it your Keychain would break
I1-P3. So the view checks wait for the rebuild.

**The protocol, in this order:**
1. **Nothing running:** a read-only check that R3 is still stopped and nothing is running.
2. **Hashes before (I1-E12, live),** computed read-only (`mode=ro`; backups as files):
   - every row of the 39 signed tables, by rowid;
   - the `events` table on its columns from before I1;
   - each backup file's bytes.
3. **The rebuild:**
   - you quit the app;
   - your store is backed up (a copy, hashed);
   - `dist/MROS.app` is rebuilt;
   - you start it.
4. **Hashes after the first start.** Every row that existed before must hash the same. The approved
   migration is the only exception: events gain `seq` and are compared on their original columns.
   New rows (the start's own) and the new `continuation_renewals` table are counted and listed by
   kind. Any other change fails I1-E12, listed by table and rowid.
5. **I1-G1.** For each view's kind, the five newest rows by rowid, read by SQL (`mode=ro`):

   | Kind | Fields that must equal SQL |
   | --- | --- |
   | events | id, kind, time, ticket |
   | tickets | id, title, current status |
   | each card's spend | its total, to the cent |
   | experiments | id, project, title |
   | their runs | id, status |
   | harness versions | id, profile |
   | Harness² runs | id |
   | research records | id, kind, version, objective, author |

   Each must appear in its view in the packaged app's own UI (WebKit, `npm run e2e:live`, every
   request but a read blocked and counted), with those fields equal to SQL. Mismatches are listed
   by id.
6. **I1-G3.** Every GET endpoint the six views read is fetched once from the packaged app, and each
   view's rendered text is captured. gitleaks and MROS's rules scan both and must find nothing.
   Counts only are reported, never a value.
7. **I1-R4, live.** The Research Critic's baseline version's evidence, in the packaged app, must
   equal SQL over its turns, quality records, runs, adoptions and spend.
8. **I1-D2, packaged.** Each view's first page, timed on your real store in the packaged UI and
   reported against the 1 s budget.
9. **I1-P1.** Journeys 3 and 6 through the packaged app's own UI, read-only.
10. **I1-P2.** The same journeys in the app's window:
    - with your Accessibility and Screen Recording permissions, Claude drives the window and records
      it;
    - without them, you walk through it, and it is recorded as yours.
11. **I1-P3, live.** The live run's blocked requests are counted, and no write may reach your app.
12. **I1-K2 and I1-M1's walkthroughs** (Journeys 3 and 2), in the packaged UI and read-only. Claude
    does them, recorded as screenshots in its scratchpad (never committed) and labelled Claude's,
    not yours.
13. **Last:** a read-only check that R3 is still stopped.

## Part 4: not exercised in this gate
- **I1-P4,** a refused request in the packaged app, needs a real turn, at R3's return. Until then
  the debug build's engine tests hold it (I1-E6, I1-E9).
- **I1-E8's restart.** A store refusing a write can't be staged without a hook, so only the file is
  tested.
- **I1-RM1's grant path:** grants aren't built.
- **I1-S1 to I1-S4:** not built, while I1.10 waits on your D9 decision. If you decline the sync,
  they stay "not built, at your decision". I1-S4's list review would be yours.

## Version 2 (2026-11-07, after version 1's gate code ran; a naming correction only)
At the independent review's word: version 1's Part 1a names I1-E11's tests
`scan::tests::the_scan_counts_what_was_stored_and_shows_no_value_and_writes_nothing` and
`scan::tests::the_scan_opens_stores_read_only`. They are `credential_audit::tests::…`, so a filter on
version 1's names runs nothing and passes. No rule changes; results are in
`docs/I1-GATE-RESULTS.md`.


# I1: Unified Observability, the executable plan

**Status: approved to start, before R3 passes, by your decision (2026-11-06, 23:10 EST). Built
offline so far (2026-11-07): I1.0 to I1.9, each tested, its server parts mutation-checked; I1.10
waits on your D9 decision, and I1.11, the gate, is next. None of it is in your packaged app yet (a
rebuild is yours to approve).** R3 is paused (`docs/I1-U1-MASTER-PLAN.md` §0). The master plan holds the shared
vision, journeys and design decisions; this plan is self-contained for I1.

**What I1 delivers.** The work of A.S.I.S.T.'s agents, plans, evaluations and experiments made
observable, inspectable, traceable and scientifically interpretable. Every statement on screen
shows its facts apart (master plan §3):
- its **origin**: an agent, MROS, the judge, you, a source or a provider;
- its **verification**: none, an MROS check, a model judgment, your review or an agent's review,
  each with its result;
- its **standing**: settled, open, contested, superseded, or changed outside MROS;
- for an operation, its **authorization**: your card, your action, MROS's rules, or none.

The brief's five words (reported, observed, verified, approved, uncertain) are filters over these
facts. "Approved" filters authorization only, never verification.

**What I1 does not do.**
- **No visual redesign.** Views use today's layout and tokens through semantic aliases; U1 restyles
  them in Design A.
- **No change to how the engine, plans or judge behave,** beyond I1.1's fixes, I1.3's
  notifications and I1.9's read-only agent route.
- **No new database,** and no schema change without your decision (master plan §13 #2).
- **No rewriting or deleting of signed history** without an explicit migration you approve.

**How every stage works:**
- Pre-register the stage's rules in this file's stage notes before its code.
- Failing tests first for every fix.
- Mutation-check each change.
- Run the full suites: `cargo test`; the `ui` typecheck and tests; from I1.0 on, the WebKit and
  axe-core suites.
- Check gitleaks by its own exit code, then commit.
- Live checks are read-only, against your store.
- **Each check is labelled by what it reaches** (D12):
  - WebKit (Playwright's);
  - the packaged binary's own UI: Playwright against its loopback server, which tests the binary
    and its bundle, not the native window;
  - the packaged app's window: macOS Accessibility, or a walkthrough recorded by hand.
- Each rebuild of `dist/MROS.app` is at your OK, with the store backed up first. After it, a
  read-only check confirms that R3's plan is still stopped and nothing ran.
- **Order:** I1.1a's code and offline tests come first, with no download and no rebuild. I1.0
  follows once you approve its downloads. I1.1a's packaged-app check uses I1.0's harness.

---

## I1.0: tooling, the packaged-app harness, and reconciliation
**Deliverables:**
- **WebKit and accessibility tooling, dev-only:** `@playwright/test` with Playwright's WebKit
  build, and `@axe-core/playwright`, pinned in `ui/package.json`'s dev dependencies.
  - Before installing: check that Playwright's WebKit supports macOS 26.3, then ask you before the
    downloads (the npm registry for the packages, Playwright's servers for the WebKit build), naming
    each source and size. If WebKit doesn't support this macOS, the fallback is Safari's WebDriver,
    with axe-core injected into the page.
  - A first rendered test of an existing page proves the setup.
- **The harnesses, as built (2026-11-07):**
  - **WebKit tests** (`npm run e2e`): each run starts a throwaway MROS, the debug binary with a
    temporary data folder and its secrets in a file there (`MROS_SECRET_STORE=file`), on its own
    port. It stops it and removes the folder after. Your store and Keychain are never touched.
  - **The packaged app's own UI** (`npm run e2e:live`): Playwright's WebKit opens your running
    app's loopback UI with its API token, read-only. Every request but a read is aborted before it
    leaves the page, and counted. It checks the real packaged binary on your real data, and changes
    nothing.
  - **Why not a throwaway copy of the release build:** release builds keep secrets in the Keychain
    (a disposable copy would leave a Keychain item whose removal can prompt you), have no test
    runtimes, and never show the approval secret. So they can't run an objective unattended.
  - **The native window** (its titlebar, vibrancy and window messages) is checked through macOS
    Accessibility, with screenshots, if you grant this terminal the Accessibility and Screen
    Recording permissions. Otherwise, by a walkthrough recorded by hand.
- **`EVENT-SCHEMA.md` reconciled with the code:**
  - the sources `you` and `user`;
  - the eight undocumented kinds;
  - the fields the allow-list drops;
  - tool events marked recorded, not planned;
  - **the facts table:** each kind's fields with their origin, verification and authorization,
    and the discriminator where one field can be written either way. It is written with I1.1c,
    which applies it and tests it against the code.
- **Out-of-date lines fixed** (pointing to the current state):
  - `ARCHITECTURE.md`, `HARNESS-REGISTRY.md`, and milestone 1's parity checklist and plan (both
    removed on 2026-12-16);
  - comments in `results.rs` and `sweep.rs`;
  - the compute view's `executable: ["local"]`.

**Done when:**
- a rendered WebKit test and an axe-core check run in the suite;
- the harness starts, checks and cleans up a disposable packaged instance;
- every contradiction in the master plan's §2 is either fixed in the docs or listed as an I1.1
  code fix.

## I1.1a: the credential-retention fix (first; D13)
**Your rules:** fix future request handling; scan history without displaying a secret; protect
existing records, backups and evaluation replays; never destroy or rewrite signed historical
evidence without an explicit migration and your approval.

**Deliverables:**
1. **Future requests.**
   - `leaks()` is extended from a search's query and venue to every parameter and body of every
     agent-API route that takes free text. Its rules stay `scan::scan` plus MROS's own secrets.
   - A refused request's value is never stored. Its observation keeps the route, the parameter's
     name, the rule that matched and a keyed hash of the value, in place of the value itself.
   - **Replay checks a candidate's request the same way,** before looking it up, so a refusal is
     reproduced without the stored value.
   - **A disclosed change:** a recorded turn whose credential-shaped `field` production *answered*,
     before this fix, gets a refusal in replay. A test lists which fixture turns this affects.
2. **History, scanned read-only.**
   - The scan covers `turn_observations` paths, request and answer blobs, event payloads, and the
     backups, each opened read-only (backups with `immutable=1`).
   - It reports counts per table and rule, and row ids. No value appears on stdout, in an error, in
     a log or in any file in the repository. A test seeds fake values and checks the output for
     them.
   - It runs on your store only after its seeded-fake-value test passes and is mutation-checked.
   - Its counts go to you. Any change to stored rows is a separate migration you approve (master
     plan §13 #4).
3. **Protection of what exists.**
   - Redaction on every output: `assignment_observations` (`?bodies=1`), `activity::of`, the event
     log's output, and every export, sync and screenshot.
   - Signed rows and backups stay exactly as they are. A test compares their hashes before and
     after.
   - **Found by I1's gate (2026-11-07):** redaction was added per handler, and a project's
     experiments list had none, so a credential-shaped hypothesis showed. One layer now redacts
     every JSON answer to a read (`server::redact_json`); a call that issues a credential (a gateway
     grant's token) still answers with it. I1-R6's seeded sweep checks every endpoint with gitleaks.
4. **R3's renewal card, if you choose it** (master plan §13 #1). It is recorded first as a dated
   change in `docs/R3-STAGES.md`, and built here, so one rebuild carries both.

**Code areas:** `agent_api.rs`, `literature.rs`, `snapshots.rs`, `activity.rs`, `api.rs`,
`evaluation_api.rs`, and a scan module with its script; `engine/continuation.rs` only for the
renewal.

**Verification:**
- failing tests first: a credential-shaped `field` refused, and absent from every output; each
  other free-text parameter likewise;
- replay: a candidate's credential-shaped request refused as in production; recorded fixture
  turns' scores unchanged, apart from the disclosed ones, listed;
- the scan's output holds none of the seeded fake values;
- hashes of signed rows and backups unchanged;
- mutation checks per fix.

**Done when:**
- all of that passes offline, and you have the scan's counts;
- after the rebuild, at your OK and once I1.0's harness exists, a refused request and its redacted
  observation are checked in the packaged app.

**Stage notes, pre-registered on 2026-11-06 before its code.** I1.1a lands in four commits, each
with its own tests and mutation checks.
1. **The request check** (`src/credentials.rs`, both agent-API servers' request handlers):
   - every request carrying an agent's token, on any route and method, is checked before its
     handler runs: its path and its query, decoded, and its body. The check uses MROS's built-in
     rules (`scan::scan`) and the assignment's own secrets;
   - a hit is refused with 400 and "MROS takes no such request: it looks like it holds a credential
     (<rules>). Nothing was sent or kept." Its handler never runs;
   - its observation keeps the path and body with each value replaced by
     `[redacted:credential:<rule>:<tag>]`. The tag is 8 hex digits of a keyed hash of the value,
     never the value. No row or blob holds the value;
   - a literature route's refusal records `literature-refused` (why `secret`), as before; any other
     route's records `agent-request-refused`;
   - the replay server applies the same check, in the same words, and its rollout record keeps only
     the redacted form;
   - **tests:** `a_credential_shaped_request_is_refused_on_any_route_and_never_kept` (engine;
     fails before the fix, since a credential-shaped `field` is sent and its raw path stored), and
     the module's unit tests.
2. **Redaction on every output:** observations (`?bodies=1`), activity, the event log, the ticket
   view, the research view and reports. Tested on rows stored the old way.
3. **The history scan** (`mros audit-credentials`): read-only, counts, rules and row ids only.
   Tested on fixtures seeded with fake values that its output must not contain. It runs on your
   store only after that test passes and is mutation-checked.
4. **R3's renewal card,** recorded first as a dated change in `docs/R3-STAGES.md`.

## I1.1b: event integrity
**Why before any view:** views built on lossy paging would misrepresent history.

**Deliverables:**
1. **Paging without loss.**
   - `find_events` takes a cursor in both directions: `before` and a new `after`.
   - The cursor uses the order you choose (master plan §13 #2): the `seq` column, or the
     `(at, id)` keyset. It never uses SQLite's implicit row number: events have a text key, so
     `VACUUM`, which MROS runs in `blank_env_values`, may renumber it.
   - Failing tests first:
     - one transaction writes 3 events with one `at`, and a page boundary falls among them; none
       may be skipped or repeated;
     - a second test pages across a `VACUUM`.
2. **New filters:** by `source`, `project`, `experiment`, `approval` and objective (root, via the
   ticket).
3. **New indexes:** `(source, at)` and `(at)`, checked with `EXPLAIN QUERY PLAN` in a unit test.
   The catch-all `?n IS NULL OR …` predicates are rewritten so indexes are used.
4. **A restart event.** `mros-started` (source `mros`) carries what recovery did:
   - requeued, adopted and finished runs;
   - assignments adopted or finished;
   - effects re-delivered or marked uncertain;
   - plans stepped.

   It is written once per start, after recovery. Its counts come from recovery's own results, and
   the restart test checks them against the test's own record of what it stopped, never against
   the event itself.
5. **Dropped fields restored:**
   - arrays as joined strings or counts (`credential-found.rules`, `quality-recorded.categories`,
     `mandate-extended`'s fields);
   - payload keys for the eight new kinds added to the allow-list, each documented.
6. **Missing lifecycle events:** judge-model changes, engine-slot changes and settings changes
   become events (origin you; authorization your action).
7. **Unrecorded observations counted durably.**
   - Today the count lives in memory (`snapshots.rs:738`), so a restart resets it, and a turn whose
     answers weren't recorded can then look replayable.
   - The count goes to an append-only file beside the store, since the store is what failed. It is
     read at start-up.

**Code areas:**
- `store.rs`: find_events, indexes, the allow-list, and the `seq` migration if you choose it;
- `main.rs`: the restart event;
- `snapshots.rs`: the durable count;
- `judge.rs`: the config event;
- `docs/EVENT-SCHEMA.md`.

**Verification:**
- unit tests per fix;
- an engine test of the restart event after a kill-9 with work in flight, against the test's own
  record;
- paging tests, across a `VACUUM` too;
- mutation checks per fix.

**Done when:** no event of a reconstructed objective is missing at any page size from 1 to 2,000,
before or after a `VACUUM`.

## I1.1c: each statement's facts, on read
**Deliverables:**
- The facts table (I1.0) applied when rows are read, so the history written before I1 is labelled
  by the same rules as new rows.
- Where one field can be written either way, a discriminator decides. For example, a
  `ticket-status` reason is an agent's words when the status came from an agent's report; the
  signed `ticket_status.actor` says so. An old row without one is labelled origin unknown and
  standing open, saying why.
- Authorization reads "your card" only where the card's signature verifies. Actions you took at
  the window without a card read "your action".
- Verification reads "an MROS check" only for deterministic checks, with their result. The judge's
  verdicts are model judgments: calibrated, with their accuracy, or uncalibrated.
- The API exposes `origin`, `verification` (a list of method and result), `standing` and, for
  operations, `authorization`, beside the five filters derived from them.
- A doc-check test fails when the code writes a kind or field the table lacks.

**Code areas:** a facts module read by every endpoint; `engine/mod.rs` and `dispatch.rs`, where a
discriminator must be written for new rows.

**Verification:**
- hand-labelled fixtures of each kind's shape, rows written before I1 included;
- a test that "approved" never filters on verification;
- mutation checks.

**Stage notes, pre-registered on 2026-11-07 before its code:**
- **The table** is `docs/EVENT-SCHEMA.md` § Facts: defaults by source, then each kind and field
  that differs. A `src/facts.rs` applies it to every event the event log and the ticket view
  return, as `facts`: `origin`, `fields`, `verification`, `standing`, `authorization` and
  `filters`.
- **Its discriminators are signed rows:** a status reason's author is the actor of the status row
  written beside it, if that row verifies; a ticket's title's, its `proposed_by`, if the ticket
  verifies; an authorization's card, only if its signature verifies. Otherwise `unknown`, standing
  `open`.
  - *Revised 2026-11-07, before its commit:* a row that fails its signature is
    `changed-outside-mros`; only a missing one is `open`. A judgment is calibrated only when a
    calibration whose record verifies held for it. Each check's result and pass rule are named per
    kind, and `verified` takes only a check that passed (`docs/EVENT-SCHEMA.md` § Facts, its
    dated note).
- **Tests:** `each_event_carries_its_facts_assigned_when_read` (engine: your card; a search MROS
  carried out; an agent's blocked reason; MROS's status; a status row changed outside MROS, and
  one gone), `the_claim_judge_counts_only_once_a_calibration_holds` (a judgment's facts, and its
  row changed), the facts module's own hand-labelled tests, and
  `every_event_kind_the_code_writes_is_documented` (a doc-check of `src/` against the table).
- **Records' facts** (research records, with their checks, judgments and reviews) come in I1.2,
  with Research Memory's endpoint.

## I1.2: the read model and its endpoints
Built on existing tables. Each endpoint has filters, a cursor and a limit (at most 500 a page), and
returns each row's facts (I1.1c).

| Endpoint | New or extended | What it returns |
| --- | --- | --- |
| `GET /api/event-log` | extended (I1.1b) | events with cursor, filters, and each one's facts |
| `GET /api/tickets` | extended | all tickets, not only roots: filters by status, profile, objective, runtime, text (title or objective), time; sort; cursor |
| `GET /api/tickets/{id}` | extended | adds effects, subscriptions, triggers and events (already fetched, never shown), each labelled |
| `GET /api/spend` | new | spending by objective, ticket, assignment, profile, role and approval: derived from `model_calls` (the mapping below, approvals, mandates and continuations) and from Modal estimates. Each figure labelled **metered**, **estimated** (Modal from wall time × published rates) or **reported** (an agent runtime's own usage); calls the mapping can't place are shown as **unattributed** |
| `GET /api/experiments` | extended | across projects: experiments with their runs, sweeps, and the research records that cite them. Every result row and aggregate carries its phase (pilot, confirmatory, exploratory), with a phase filter |
| `GET /api/runs/{id}/sweep` | extended | adds shard timing, censoring reasons grouped, the phase |
| `GET /api/harness-versions/{id}/evidence` | new | for one version: production turns run on it (`assignments.harness_version_id`, `harness_turns`), quality records, stagnation proposals, TaskBench runs and results, adoptions and rollbacks, spend |
| `GET /api/research-memory` | new (D8) | records across objectives with their facts, citation edges (from `research::cited`), filters by kind, standing, source paper, project, phase and text; every result and count labelled by phase; plus stored full texts' metadata (never served beyond this Mac) |
| `GET /agent/v1/research/memory` | new, for agents (D8) | the same search, read-only, scoped to the agent's own objective, its project, and objectives granted on its mandate; observed and replayable like every agent request (I1.9) |
| `GET /api/literature/texts/{id}/passage` | new | a window of a stored full text around a quote, for the claim inspector |

**Spend attribution (D4).** `model_calls.run_id` takes eight forms today, read by one mapping:
- an assignment id: an agent's turn;
- `{root}-verify`: the research judge;
- `{calibration}-verify`: a judge calibration;
- `{TaskBench run}~…-verify`: TaskBench's judge, read by `refine::taskbench_run_of`;
- `{run}-improver` and `taskbench-{id}-improver`: Harness²'s improver;
- `{check key}-judge`: a check's judge;
- `evaluation-{id}`: an evaluation's rollout;
- NULL: a profile's direct turn, placed by its approval.

Every call maps to one ticket, objective or profile, or to an explicit **unattributed** bucket. A
test scans `src/` for `gateway::issue` call sites and fails on a run id form the mapping doesn't
cover.

**Modal (D4).**
- MROS's launcher records each shard's start and end. MROS estimates each run's cost from the
  card's spec and published rates, labelled an estimate, and shows it beside the card's ceiling.
- Modal's own figure is the monthly account summary that the provider check already reads (before
  credits). The estimates' monthly sum is shown beside it, never presented as billing.

**I1.2a stage notes (`GET /api/spend`), pre-registered on 2026-11-07 before its code.** The list
of eight forms above was written from a survey; the code and your store show more, so these notes
replace it.
- **What your store holds** (read-only, 2026-11-07): 3,264 calls. Their run ids:
  - an assignment id: 804 (the `agent` role);
  - a run id: 1,772 (`executor`, `held-out executor`, `evaluation`, `judge`, `improver`), from
    refinement, TaskBench, measurement and canary runs;
  - `{root}-verify`: 258 (the claim judge); `{calibration}-verify`: 180;
  - `{run}-improver`: 131;
  - `{run}~{task}-{p|s|e}N-verify`: 91 (TaskBench's claim judge, per rollout);
  - none: 28 (15 under `compat-test` cards, 13 under `agent-turn` cards).
- **The mapping reads each run id by lookup, in a fixed order,** never by its suffix alone:
  1. none: by its card's kind: `agent-turn` → the card's profile; `compat-test` → a provider
     check; `model-grant` → a grant you issued;
  2. an assignment → its ticket, objective, profile and runtime;
  3. a run → the run, and its improvement's profile when it has one;
  4. anything naming a TaskBench rollout (`{run}~…`, whatever its suffix) → that run;
  5. `-verify` stripped: a root ticket → its objective's claim judge; a calibration → the judge's
     calibration;
  6. `-improver` stripped: a run → its improver; `taskbench-{spike}` → a spike (debug builds);
  7. `-judge` stripped: an assignment → its check's judge (its ticket); a rollout → its run;
  8. `evaluation-{rollout}` → the rollout's run, where it names one;
  9. anything else, or an id whose row is gone: **unattributed**, listed with its run id.
- **The figures:**
  - **metered:** the ledger's own spend expression (a call in flight at its reservation; else the
    gateway's figure, or the reservation where no usage was reported). It is the one the ceilings
    enforce, so per card it equals the card's spend to the cent. The part charged at the
    reservation is shown within it, labelled.
  - **the provider's figure** (`actual_usd`), where a provider reported one: shown beside, never
    summed in.
  - **reported:** an assignment's runtime-reported dollars, counted only when it made no gateway
    call (never both), outside any card's total.
  - **estimated (Modal):** each shard's end minus start × its card's per-second rate. The image
    build and the Sandbox's start aren't in a shard's timing, and the label says so.
- **Grouping:** by place, objective, ticket, assignment, profile, role and card. A call adds to
  each that applies, so each grouping sums to the calls it covers; unattributed calls have a
  bucket of their own.
- **Tests:** the mapping's unit test, one case per shape above (synthetic ids); an API test where
  an objective, a calibration and a direct turn make calls, and every call is placed, each card's
  metered total equals its spend to the cent, and the groupings sum to the total; a doc-check of
  every `gateway::issue(` call site by file; mutation checks.

**I1.2b stage notes (`GET /api/tickets`, `GET /api/tickets/{id}`), pre-registered on 2026-11-07
before its code.**
- **The list keeps its shape:** with no parameters, `GET /api/tickets` still returns your
  objectives, which today's UI reads. `?all=1`, or any filter, returns every ticket, roots and
  follow-ups.
- **Filters:** status (its newest status row's), profile, objective (its root), runtime, text (title
  or objective, ignoring case), and created since or until. **Sort:** created (the default) or
  updated (its newest status), newest first. **Cursor:** a keyset on the sort key and the row, so
  paging never skips or repeats a ticket; at most 500 a page, with a count of all matches.
- **Each ticket's facts:** its title's origin from its signed proposer; its status reason's from
  the actor of its current status that verifies. A ticket that fails its signature, or a newer
  status row that does, is changed outside MROS, and uncertain.
- **The detail labels what it already returns:**
  - each status row: its reason by its actor; a row that fails: changed outside MROS;
  - each report: an agent's is reported; MROS's own account is observed;
  - each effect: its card's authorization where the card verifies; one whose outcome MROS can't
    check is open; an effect row that fails its signature: changed outside MROS;
  - subscriptions: MROS's; triggers: your objective request is yours, the rest MROS's observation.
- **No schema change:** the newest status per ticket reads the existing `ticket_status(ticket_id,
  at)` index.
- **Tests:** an objective with follow-ups, and a second objective: every ticket listed, each filter,
  paging at page size 1 with no ticket skipped or repeated, the default shape unchanged; the
  detail's labels, with a status row and an effect changed outside MROS; mutation checks.

**I1.2c stage notes (`GET /api/research-memory`, its passages, and a stored text's passage),
pre-registered on 2026-11-07 before its code.**
- **What it reads:** every objective's records, judgments, disagreements and your reviews, each
  checked against its signature, as the research view reads one objective's. No new table, index
  or text search: your store holds 324 records over 2 objectives, and the 5,000-record budget is
  met by scanning.
- **Each record's facts:**
  - origin: MROS for its own records (`source`, `registration`, `result`, `obstacle`, `pilot`),
    else the agent whose turn wrote it (its profile and assignment);
  - verification: MROS's level-1 check of its evidence (passed when every link and premise
    verified); each judgment, a model's judgment with its verdict's label (never the judge's
    reason), calibrated only when its judge's calibration verifies; your reviews; the Critic's
    assessment (an agent's review);
  - standing: changed outside MROS (its signature fails); superseded (a newer version exists);
    contested (a disagreement not yet resolved); open (it requires review: pending, unavailable,
    uncertain or uncalibrated); else settled.
- **Its phase** only from a signed record: a result's or a pilot's `phase`. Otherwise "no phase
  recorded", never a default.
- **Citations:** the records it cites (`research::cited`) and the records citing it, within its
  objective. Citations never cross objectives.
- **Filters:** kind, standing, source paper (its evidence's, or a source record's), project,
  objective, phase and text; newest first, with a keyset cursor, at most 500 a page, and counts by
  kind, standing and phase over every match.
- **Stored full texts** (`?texts=1`): their metadata only (paper, source, title, sections, size,
  when fetched, and whether the row verifies).
- **Passages:** a claim link's frozen passage, cut by the judge's own window function, so it is
  what MROS checked and the judge read (`GET /api/research-memory/records/{id}/links/{n}`); and a
  window of a stored full text around a quote (`GET /api/literature/texts/{paper}/passage`). Never
  a blob by its hash alone: only a passage a record names.
- **Redaction:** every response passes MROS's output redaction.
- **Tests:** two objectives with claims, a revised claim, a judged claim and a review: each fact,
  each filter, cursor paging with nothing skipped or repeated, citations both ways and none across
  objectives, a record changed outside MROS, a link's passage, and a stored text's window;
  mutation checks.

**I1.2d stage notes (`GET /agent/v1/research/memory`, `orx memory search|show`), pre-registered on
2026-11-07 before its code.**
- **Its scope comes from signed rows only:** the turn's assignment, ticket and mandate, checked as
  every agent request checks them; its objective (its root, verified); and the other objectives
  of that root's project, each root verifying. A root with no project: its own objective only.
  Another objective only by your grant on its mandate. No such grant exists yet (cross-project
  grants are your decision, still open), so none is read.
- **Read-only and replayable:** the route only reads, and passes the same credential check and
  observation as every agent request. In an evaluation's replay, it answers from the replayed
  objective's records as of the turn's start and the rollout's own: that objective only.
- **What it returns:** each record with its facts, MROS's category for it (held, unsupported,
  superseded, open, settled, or changed outside MROS), its citations and phase. Judgments by their
  verdict's label only, never the judge's reasons. It reads research records alone, so never
  TaskBench's frozen tasks, held-out verdicts or calibration cases.
- **Outside its scope:** an objective or a record outside it is refused, saying why.
- **orx:** `orx memory search [<text>] [--kind K] [--source P] [--standing S] [--phase P]
  [--objective R] [--cursor C]` and `orx memory show <id>`. The agent guide lists them. That
  changes what R3's agents and TaskBench's rollouts see, and the evaluation image's `orx`: a dated
  change in `docs/R3-STAGES.md`.
- **Tests:** an agent in a project with two objectives, and a third objective with no project: its
  search returns exactly its objective's and its project's records, with facts and no reasons; the
  third is refused, and so is a record in it; the request is in the turn's observations; a replay
  answers it from the turn's capture and the rollout's own records; mutation checks.

**I1.2e stage notes (`GET /api/experiments`, the sweep view, a harness version's evidence),
pre-registered on 2026-11-07 before its code.**
- **`GET /api/experiments` is new** (today there is only each project's list). It returns every
  project's experiments, each with its runs, its sweeps and the research records citing it or its
  runs (a record that names its id or a run's, each record verifying). Filters: project and phase;
  a cursor; at most 500 a page.
- **A run's phase comes only from a signed record:** a sweep's from its card's subject, where the
  card's signature verifies, and its result rows' own (each signed). Any other run says "no phase
  recorded", never a default. The phase filter keeps the runs in that phase, and the experiments
  that have one.
- **The sweep view adds:** its phase (its card's, and its rows'); each shard of its plan, numbered
  from 1, with its start, end, duration, exit, whether the wall clock cut it, or that it never
  started; and its censored seeds grouped by reason, with counts.
- **`GET /api/harness-versions/{id}/evidence` is new:** for one version, the production turns run
  on it (agents' assignments, and chat turns), its quality records, its stagnation proposals, the
  runs that produced, evaluated or targeted it, its adoptions and rollbacks, and its spend (metered
  over its assignments' calls, their checks' judges included, and reported apart). Each signed row
  says whether it verifies.
- **Tests:** the pilot sweep test (the run's phase from its card, each shard's timing, censoring
  grouped, the experiment in `/api/experiments` with its phase, and spend's Modal estimate from the
  launcher's own shard records), a confirmatory filter excluding it, and a harness version's
  evidence with a changed row; mutation checks.

**Verification:**
- API tests per endpoint, against a scripted objective;
- every `model_calls` row maps to one attribution or to "unattributed", and totals per approval
  reconcile with `model_calls` to the cent;
- every row's facts match the hand-labelled fixtures (I1.1c);
- every result row, aggregate and search result carries its phase;
- no endpoint returns a credential-shaped value (a fixture sweep).

**Done when:** every view's data in I1.4–I1.9 is served, and no view needs a query outside these
endpoints.

**Found by I1's gate (2026-11-07):** "each row's facts" wasn't met as built. Spend's figures,
experiments with their runs and citing records, a sweep's rows and shards, a version's evidence
lists and a ticket's turns carried labels but no facts. I1-R1's test failed on its first run
(`docs/I1-GATE-RESULTS.md`); the rules are now in `docs/EVENT-SCHEMA.md` § Facts, "Rows of the read
model", and the test passes.

## I1.3: the frontend data layer
**Deliverables:**
- **Server notifications for every entity a view shows.** The server notifies harness versions,
  approvals, runs, experiments, improvements, model calls, tickets and a few more today. It sends
  nothing when research records, sweeps or plan steps change; each gets a notification where it is
  written.
- **SSE invalidation narrowed** to the entity a notification names (one ticket, not every query
  family).
- **A catch-up on reconnect.** The stream drops updates while it is closed (`server.rs:52`), and
  today a reconnect fetches nothing it missed (`events.ts`). On reconnect, the timeline fetches the
  events after its cursor, and every mounted view refetches once.
- **A visible "stale since" marker** on every view while the stream is down.
- **Polling removed only in I1's new views,** except on genuinely live streams (run logs, live
  activity). Existing pages keep theirs until U1.7.
- **Cursor-paged hooks** and a **minimal virtualized list primitive** (functional, plain styling;
  U1 restyles it).
- **Run logs streamed** with a size cap and a "show earlier" control.
- **Lazy-loaded routes** for the new explorer views, so the 1.23 MB bundle doesn't grow.

**Code areas:**
- `ui/src/api.ts`, `events.ts`, a new `ui/src/data/` (hooks), `App.tsx` (lazy routes);
- on the server, the new notifications in `research.rs`, `sweep.rs` and `engine/research_plan.rs`.

**Verification:**
- UI unit tests of the invalidation map (notification → entities);
- an engine test that each write of a record, sweep or plan step sends its notification;
- **a failure-injection test:** drop the stream, write a record, reconnect; the view catches up and
  the stale marker clears;
- a performance budget test: a synthetic store with 100,000 events, 2,000 tickets and 5,000
  records loads each view's first page in under 1 s. It is measured in WebKit (Playwright's), the
  engine of the app's window, and spot-checked through the packaged binary's own UI. Never only in
  a Chromium browser;
- no request loops (counted).

**Done when:** budgets are met; I1's new views poll only what is live by nature.

**Stage notes, pre-registered on 2026-11-07 before its code.** I1.3 is built in two parts.

*I1.3a, the server:*
- **The event log is the record; the stream is a doorbell.** The stream loses what it sends while
  closed, and sends `resync` when a page falls behind; the event log, by `seq`, loses nothing. So
  after each write that commits new events, MROS rings once with the newest `seq` (`events`), after
  the commit, never inside it, so a page that fetches at once finds the rows. One ring per
  committed write, never one per event.
- **What a view shows is covered by events:** a research record (`research-recorded`), a judgment
  (`research-judged`), a sweep's results (`sweep-results`), a plan's steps (`research-plan-*` and
  the tickets each stage creates), a ticket (`ticket-*`), a card (`approval-*`). A check lists each
  entity the new views show with the event kinds that announce it.
- **A synthetic store, signed by the server's own key:** a test-only route builds 100,000 events,
  2,000 tickets with their status rows, and 5,000 research records with their judgments, in realistic
  shapes. Rows signed with any other key would all read "changed outside MROS" and time the wrong
  path.
- **Server timings, on a release build** (`cargo test --release -- --ignored`): each I1.2 endpoint's
  first page under 300 ms of server time on the synthetic store, leaving the rest of each view's
  1 s budget to the page. Hotspots are fixed first: the facts step's status rows are read once per
  ticket per page.
- **The WebKit budget** (each view's first page under 1 s on the same store) is checked in each
  view's own stage, I1.4 to I1.9, once the view exists. A check through the packaged app waits for
  your OK to rebuild it.

*I1.3a, revised 2026-11-07 while building it, and what it measured:*
- **Timed on the debug build, not release.** Release builds have no test mode, by design (test
  hooks never ship), so the synthetic store can't be built in one. A debug build only overstates a
  release build's time, so the same 300 ms budget is stricter there. Debug builds now compile their
  dependencies optimized (`Cargo.toml`); MROS's own code stays unoptimized.
- **Research Memory keeps each objective's entries** while nothing they rest on has changed: per
  table, its rows' count and newest row (MROS only appends these rows), the calibrations', and the
  database's `data_version`, which any other connection's write moves, so a row changed outside
  MROS empties it. MROS fills it in the background at start. The cold build, before the cache
  exists, is reported, not budgeted.
- **Fixed on the way:** every signature check copied the whole secret map to read one key; the hex
  and canonical-JSON helpers allocated per byte and per field (rewritten byte for byte, with the old
  form kept in a test); the experiments list verified every record of any objective that mentioned
  a run, and now verifies only the records that could name one, indexed by name.
- **Measured** (synthetic store: 100,000 events, 2,000 tickets, 5,100 records, 200 experiments
  with 1,000 runs; debug build, after its start-up warming): every first page from 3 to 69 ms
  (event log 19, one objective's 12, catch-up of 500 events 26; your objectives 65, all tickets 15,
  one ticket 14; Research Memory 69, one objective's 8; experiments 43; spend 3). Research
  Memory's cold build: 395 ms. The facts step's status reads stay per event: the event log's pages
  measured well inside the budget without a per-ticket cache.

*I1.3b, the page:*
- The client keeps its newest `seq`. On a ring, and on the stream's `hello` after a reconnect, it
  fetches the events after it; past one page, it refetches everything. A pure function maps each
  event's kind and ids to the queries it invalidates, tested under `node --test`.
- Every query family in `ui/src` is listed with the events that invalidate it, so narrowing can't
  silently stop a page updating. Keys are hierarchical (`["tickets", filters]`, `["ticket", id]`).
- "Stale since" shows while the stream is down, and clears only after the catch-up fetch succeeds.
- No new package: the virtualized list and the paged hooks are MROS's own.
- **Its failure-injection test** runs against a real view: the Activity Timeline (I1.4), where a
  record is written while the stream is held down by a test-only hook. Dated here, so it isn't built
  against a throwaway view.
- **No request loops:** with the views mounted and nothing happening, requests are counted over
  10 s.

*I1.3b as built (2026-11-07):* `ui/src/data/` holds the catch-up's map and plan (`catchup.ts`), the
query-family table (`families.ts`, which corrected four families the stream never refreshed:
approvals, judge, literature and notices are kept by the log now), "stale since" (`stale.ts`, shown
on every view), the paged hook, the virtual list's window and a run log's cap (the run log keeps its
newest 512 KB, with "Show earlier"). Tested under `node --test`, and in WebKit: the page reads the
events after its `seq` when MROS rings. **Moved to I1.4, dated here:** lazy-loaded routes (no new view
exists to load yet), the request-loop count and the stale marker's failure injection (both need a
real view mounted), and the WebKit budget.

---

## The six views
Each view states:
- its users;
- its data inputs, relationships and interactions;
- its failure and empty states;
- its API needs;
- its acceptance tests.

The tests are in `docs/I1-U1-TEST-MATRIX.md`. Each view is tested three ways, in its own stage
(your correction 2):
- **view-model tests** under `node --test`: the words, facts, phases and series a view is given;
- **rendered and interaction tests in WebKit** (Playwright): the rows, chips and charts on the
  page, clicks and the keyboard;
- **axe-core**: no serious or critical accessibility violation.

Journeys 3 and 6 are also checked in the packaged app, at I1's gate (I1.11).

Shared rules:
- every statement shows its facts: origin, verification, standing, and authorization for
  operations;
- operational state and scientific outcome never share a word or a color;
- every object opens its inspector;
- **every view has the same three failure states,** besides its own:
  - an API error, with its text and a retry;
  - stale data, with the "stale since" marker (I1.3);
  - a dropped stream, caught up on reconnect.

### I1.4: the Activity Timeline (first, because it is the backbone of Journey 6)
- **Users:** you, returning, auditing or reconstructing.
- **Data:** `events` (cursor), plus signed lifecycle rows merged in by time:
  - `ticket_status`;
  - `research_plan_steps`;
  - approval decisions;
  - harness adoptions.
- **Relationships:** each event links to its objective, ticket, assignment, run, approval or
  harness version (all already carried by events).
- **Interactions:**
  - two lanes, **observed/verified/approved** and **reported**, side by side or merged with a
    marker;
  - filters: objective, kind, source, time, "needs you";
  - "since you were away", from a last-seen marker kept server-side;
  - jump to any object's inspector.
- **Failure states:**
  - an event whose payload fails the allow-list shows "fields dropped by MROS's event rules";
  - a gap in sequence never appears silently: paging is lossless (I1.1b).
- **Empty states:** "No activity yet", with how to start an objective.
- **API:** `/api/event-log`, `/api/tickets/{id}` history.
- **Acceptance:**
  - a scripted objective's full history appears in order, with no event lost at any page size;
  - after a kill-9 and restart, the restart marker and recovery outcomes appear, matching the
    restart script's own record and the signed tables;
  - an agent's words are marked as reported, in rows written before I1 too.

**I1.4 stage notes, pre-registered on 2026-11-07 before its code:**
- **Where:** a page of its own, `/activity`, in the sidebar, full width (your decision), loaded
  lazily so the bundle doesn't grow.
- **Its data is the event log alone,** each event with its facts. The signed lifecycle rows
  (status rows, plan steps, card decisions, adoptions) each write an event, and the facts are read
  from those signed rows (I1.1c), so merging them in again would show each twice.
- **The server adds** to `GET /api/event-log`: `kinds` (a list), and `since` and `until` (by when
  an event happened); and, on new events, `droppedFields`, the count of fields MROS's event rules
  dropped, so the row can say so. Rows written before it can't say so, and the row says that too.
- **Two lanes:** MROS's (observed, verified, approved: origin MROS, you or the judge) and the
  reported (origin an agent or a provider). Side by side when wide; one column with each row's lane
  named when narrow. A row of MROS's that carries an agent's words (a search MROS ran for one) is
  marked so, field by field.
- **Filters:** objective, kinds, source, time, and "needs you" (cards asked, plans stopped,
  stagnation found, effects MROS can't check, the engine's notices).
- **"Since you were away":** the newest `seq` you've seen is kept server-side (your UI state); the
  events after it are summed up (restarts with their recovery counts, what needs you, the rest by
  kind) until you mark them seen.
- **Each row opens its inspector:** the event's fields, its facts and the ids it names. Objects'
  own inspectors come with their views (I1.5 to I1.9) and are linked from here as they arrive.
- **Failure states:** an API error with its text and a retry; "stale since" (I1.3); a gap never
  shows, since paging is lossless.
- **Tests:** view-model tests (lanes, words, facts, the away summary, dropped fields); in WebKit, a
  scripted objective's history complete and in order in both lanes, an agent's words marked as
  reported, the inspector, the stream dropped while a record is written then caught up with the
  marker cleared, no requests while nothing happens (10 s), axe with no serious or critical
  violation, and the first page under 1 s on the synthetic store. The throwaway MROS runs with test
  runtimes for this (`MROS_TEST_RUNTIMES=1`, debug builds only). "Since you were away" after a
  kill-9 is checked in the engine test against the test's own record and the signed tables.

*I1.4 as built (2026-11-07):* `/activity`, lazily loaded (its own chunk), full width. In WebKit: a
scripted objective's whole history in order across both lanes, the agent's words marked on MROS's
rows, the inspector, axe with no serious or critical violation (it found two, fixed: a selected
row's background dropped grey text below contrast, and each row's label replaced its visible text);
no request in 10 quiet seconds; the stream held down by a test-only hook (`POST
/api/test/streams/drop`, debug builds) while a card is asked, then caught up with the marker
cleared (WebKit's offline mode doesn't end an open stream, so the hook does); the first page in
134 ms on the synthetic store. I1-T2 in the engine: after a kill-9, the events after your last-seen
`seq` hold exactly the test's one restart, and their status changes are exactly the store's signed
rows.

### I1.5: the Task Explorer
- **Users:** you, following work and debugging it.
- **Data:** tickets (all), deps, assignments, waits, effects, subscriptions, triggers, reports,
  checks, diagnoses, history.
- **Relationships:** a ticket links to:
  - its objective (root), parent and children, and dependencies;
  - its assignments, each with its profile, harness version and turns;
  - the cards that paid for it;
  - its effects and reports;
  - the research records it wrote.
- **Interactions:**
  - list (filter, sort, search, cursor) and tree;
  - the ticket inspector as a pane, not in-place expansion;
  - each ticket's "why": created by whom (`proposed_by`), what it did, why it advanced, stopped or
    failed, from signed history and checks; its words labelled.
- **Failure states:**
  - a report whose author is an agent says so;
  - a ticket whose signature fails shows "changed outside MROS" (as today);
  - uncertain effects say what MROS can't check.
- **Empty states:** no tickets; a filter with no matches.
- **API:** `/api/tickets` (extended), `/api/tickets/{id}` (extended).
- **Acceptance:**
  - every field the API returns is shown or deliberately omitted (listed);
  - a blocked ticket's cause is reachable in two clicks;
  - follow-up titles proposed by agents read as reported.

**I1.5 stage notes, pre-registered on 2026-11-07 before its code:**
- **Where:** `/tasks`, in the sidebar, full width, lazily loaded.
- **List:** every ticket (`/api/tickets?all=1`), with its filters, sort and cursor (I1.2b), each row
  its title (marked when an agent proposed it), status and reason, profile, runtime, objective and
  times. **Tree:** one objective's tickets by parent, from its detail.
- **The inspector, as a pane:** the ticket's own fields; its "why" (each status row, its reason,
  who wrote it, and whether it verifies); who created it (`proposed_by`: you, an agent's follow-up,
  or MROS's research plan); its family (parent, children, what it depends on), each opening its own
  inspector; its turns, reports (an agent's marked as reported), effects (one MROS can't check says
  so), subscriptions, triggers, mandate and its extensions, harness and events.
- **Every field the detail returns is shown or listed as deliberately omitted** (I1-K1), with the
  reason for each omission, checked in WebKit against the API's own response.
- **A blocked ticket's cause in two interactions** (I1-K2): its row, then its "why".
- **Tests:** view-model tests; in WebKit, the list and its filters, the tree, the inspector, I1-K1,
  I1-K2, axe, no requests while quiet, and the first page on the synthetic store.

*I1.5 as built (2026-11-07):* `/tasks`, lazily loaded. In WebKit: an objective with two follow-ups
(one blocked) lists all three, the follow-ups' titles marked as the agent's words; the blocked
ticket's cause, in the agent's words, one click from its row (I1-K2); every top-level field the
detail returns, and every field of the ticket itself, has its section in the inspector (I1-K1: none
omitted); the family opens another ticket's inspector; the tree; axe (it found the inspector's
scrollable values unreachable by keyboard, fixed); no request in 10 quiet seconds; the first page
in 80 ms on the synthetic store. The at-scale timings now run last in their own file
(`e2e/z-scale.spec.ts`), since they fill the shared throwaway store.

### I1.6: the Agent Control Center (reworked from today's page)
- **Users:** you, at a glance.
- **Data:**
  - profiles: version, runtime, model;
  - engine slots and the queue;
  - active and waiting assignments;
  - needs you: pending cards, held stages, blocked tickets, stagnation proposals;
  - spend against each mandate's limits (`/api/spend`);
  - runtime sign-in status.
- **Relationships:**
  - a profile links to its harness version, its assignments and tickets, and its spend by
    approval;
  - a needs-you item links to the card or stage it names.
- **Interactions:**
  - a summary grid, with drill-down into the Task Explorer and Harness Evolution;
  - controls in two visible groups: **information** (filters, links) and **requires your
    authorization** (pause, resume, cancel, approve), the latter disabled without presence, with
    the reason.
- **Failure states:**
  - an unavailable runtime says why;
  - spend from reported runtimes is labelled reported.
- **Empty states:** no profiles set up; no objectives.
- **API:** `/api/engine`, `/api/harnesses`, profiles, `/api/approvals`, `/api/spend`.
- **Acceptance:**
  - spend figures reconcile with `/api/spend` and the ledger;
  - authorization controls never act without presence;
  - every needs-you item opens the card or stage it names.

**I1.6 as built (2026-11-07), notes written with it:** the Agent Control Center keeps today's page
(its runtimes, profiles, tasks and runs) and gains "At a glance" at its top: what needs you (cards
waiting, blocked tickets, research plans stopped for your call, each linking where to act); spend
from `/api/spend`, each figure its own number and label (metered, of it charged at the reservation,
the providers' own figure, reported by runtimes, Modal estimated, unattributed), and each card's
spend against its ceiling; the engine's slots and queue; the profiles. Information and the controls
that need your authorization are two groups; the latter (approve, deny) are off without the
window's presence secret, saying why. It is not one of the four full-width explorers, so it keeps
the page's width. Tests: the view model under node --test (I1-C1's figures, I1-C2's reason); in
WebKit, the figures equal `/api/spend`'s, the server refuses an approval without presence (403), the
controls are off and say why, and with the secret in the link they act (a card denied); axe over
the summary. Stagnation proposals stay in each profile's section below: there is no cross-profile
count to read yet.

### I1.7: the Experiment Explorer
- **Users:** you, reading results.
- **Data:**
  - experiments across projects;
  - runs: config, commit, environment, metrics, logs;
  - sweeps: shards, rows, censoring;
  - R3's pilot, registration, result, obstacle and decision records;
  - trackio.
- **Relationships:** an experiment links to:
  - its project, runs and sweeps;
  - the research records that cite it: hypothesis, design, registration, result, analysis,
    decision;
  - its cards: pilot, design, confirmatory, any injection.
- **Interactions:**
  - lineage per objective: hypothesis → design → pilot → registration → confirmatory → result →
    decision;
  - pilot (exploratory) and confirmatory **never mixed in one chart**, and every table, count and
    search labels each row's phase;
  - a sweep grid: arms × seeds, each cell a real value or a censored mark with its reason;
  - result statistics with intervals and n;
  - charts per the data contract (values, units, n, interval, source rows).
- **Failure states:** a failed or cut shard, a censored arm, an inconclusive test (with the rule's
  reason).
- **Scientific outcomes:** refuted and inconclusive are styled as outcomes, never as failures.
- **Empty states:** "No experiments yet"; "This objective hasn't reached its pilot".
- **API:** `/api/experiments` (extended), `/api/runs/{id}/sweep`, `/api/research/{root}`.
- **Acceptance:**
  - every chart's numbers equal MROS's rows (checked in a test);
  - pilot and confirmatory rows never share a chart, and no table, count or search mixes them
    unlabelled;
  - a refuted result renders with the outcome token, not the failure token.

**I1.7 stage notes, pre-registered on 2026-11-07 before its code:**
- **Where:** `/experiments`, in the sidebar, full width, lazily loaded; today's per-project pane stays.
- **Its data:** `/api/experiments` (every project's, each run with its phase from a signed record),
  each sweep's view (`/api/runs/{id}/sweep`: its rows, shards and censoring), and the result records
  citing them, read from Research Memory (their hypotheses' statuses).
- **Charts, one per phase, never mixed** (I1-X2): each arm's values as points, its mean, and n; every
  point is a row's own value (I1-X1), each censored seed shown apart with its reason, never plotted.
  Each chart has its numbers as a table beside it. No chart library: an SVG of MROS's own.
- **The sweep grid:** arms × seeds, each cell its value or a censored mark with its reason; each
  shard with its timing, cut or never started.
- **Outcomes and operations never share a token** (I1-X3): a hypothesis's status (supported,
  refuted, inconclusive) is an outcome, styled from one family; a run's status (done, failed) is an
  operation, from another. A refuted result never wears the failure token.
- **Lineage:** the records citing an experiment, in their order (hypothesis, design, pilot,
  registration, result, decision), each with its phase.
- **A test-only fixture route** (`POST /api/test/synthetic/sweep`, debug builds) builds an
  experiment with a pilot and a confirmatory sweep (cards signed, rows signed, some seeds censored)
  and MROS's result record with a refuted hypothesis, so the WebKit tests read the paths real rows
  take.
- **Tests:** view-model tests (charts' values equal the rows, phases apart, outcome tokens); in
  WebKit, the fixture's experiment: two charts, one per phase, their points equal to the rows, the
  censored seeds apart with their reasons, the grid, the refuted hypothesis in an outcome token
  whose computed colour isn't the failure token's, axe, no requests while quiet, and the first page
  on the synthetic store.

*I1.7 as built (2026-11-07):* `/experiments`, lazily loaded. In WebKit, on the fixture (an
experiment with a pilot and a confirmatory sweep, cards and rows signed, one seed censored in each,
MROS's result with a refuted hypothesis): one chart per sweep, of its phase only (I1-X2); every
plotted point equal to a row's value and every value plotted (I1-X1); the censored seeds apart,
their reason on the grid's mark; the refuted hypothesis in an outcome token whose computed colour
differs from the failure token's (I1-X3); the phase filter; axe; no request in 10 quiet seconds; the
first page in 129 ms on the synthetic store.

### I1.8: the Harness Evolution additions
- **Users:** you, deciding about agents' harnesses.
- **Data:**
  - versions and their lineage (`@xyflow/react` with `lineage.ts`);
  - per-version evidence (`/api/harness-versions/{id}/evidence`);
  - improvement requests, runs, candidates, rule results;
  - adoptions and rollbacks;
  - spend.
- **Relationships:** a version links to:
  - its parent and its profile;
  - the production turns run on it;
  - its quality records and stagnation proposals;
  - the improvement runs that produced or tested it;
  - its adoptions and rollbacks, and their cards.
- **Interactions:**
  - a lineage graph with adoption markers;
  - a version inspector: diff, evaluations, production turns, quality records;
  - an outcome taxonomy on every run:
    - **demonstrated** (cleared the pre-registered rule);
    - **inconclusive**;
    - **not reproduced**;
    - **no candidate cleared**;
    - **incomplete** (stopped at a share).
- **Failure states:** a run interrupted by a restart; a candidate that changed files outside its
  allowance.
- **Empty states:** "No versions beyond the baseline".
- **API:** the existing ones plus the evidence join.
- **Acceptance:**
  - the R1–R3 live records render with the right outcome words;
  - "improved" never appears without the rule's clearance;
  - the same-model judge caveat shows on every judged result.

**I1.8 as built (2026-11-07), notes written with it:**
- **Each Harness² run's outcome word is decided by the server, from the run's own records**
  (`explore::outcome_word`): "demonstrated" only when a candidate cleared MROS's pre-registered
  judged-quality rule, recorded in TaskBench's results; "no candidate cleared" when the rule was
  applied to every candidate and none cleared; "inconclusive" when it couldn't be applied, or a run
  had no such rule (every refinement run before R3: its held-out comparisons are reported, never a
  demonstration); "not reproduced"; "incomplete"; "in progress". Every run card and a version's
  evidence show it, with why. A unit test covers each word, and that no refinement run is ever
  "demonstrated".
- **A judged run carries the same-model judge caveat,** from its own notes (the judge's model beside
  its authors').
- **A version's evidence** (I1.2e) heads its detail: its turns, quality records, proposals, the runs
  that produced, evaluated or targeted it with their words, its adoptions and spend.
- **No text claims an improvement the rule didn't clear:** two step labels and the demonstration's
  disclaimer that used the word are reworded ("compose a candidate harness", "each candidate's
  repairs and regressions", "not evidence that an AI agent learned anything").
- **A test-only fixture route** (`POST /api/test/synthetic/harness-runs`, debug builds) writes three
  TaskBench runs on a version, one per word, as TaskBench writes its results. In WebKit: each run's
  word, the caveat on the judged runs only, no "improved" on the page, axe over the evidence.
  The lineage graph itself is today's page's, unchanged: its adoption markers and the version
  inspector's diff were already there.

### I1.9: Research Memory, with the agents' route (D8, your definition)
A cross-objective evidence ledger, searchable and retrievable. It covers sources (papers), stored
passages, claims (finding, paper-claim, inference, measurement), hypotheses, critiques, designs,
reviews, registrations, results, obstacles and decisions, with the citation edges between them and
each one's facts.
- **Users:** you, investigating claims (Journey 2); research agents, consulting earlier evidence
  (Journey 7).
- **Relationships:** a record links to:
  - its objective;
  - its author, a profile and a turn;
  - the records it cites, its premises;
  - its passages, judgments and reviews;
  - the records citing it.

  Results carry their phase.
- **Interactions:**
  - search and filter across objectives;
  - a citation graph around one record, its premises in turn, using `@xyflow/react`;
  - the claim inspector with the passage reader;
  - "what remains uncertain" lists: requires-review, pending and unavailable judgments.
- **Failure states:**
  - a source with no stored text: "MROS holds no full text";
  - a record changed outside MROS (its signature fails).
- **Empty states:** "No research records yet".
- **API:** `/api/research-memory`, `/api/literature/texts/{id}/passage`, `/api/research/{root}`.
- **The agents' route** (`/agent/v1/research/memory`, and `orx memory search` and `orx memory
  show`):
  - **Scope, preserving your project permissions:** the agent's own objective and its project;
    another objective only by your grant on the agent's mandate. None is granted by default, and
    running work never gains access mid-run: R3's continuation grants none.
  - **Read-only:** an agent cites the paper and its passage, never another objective's record, so
    each objective's signed chain stays its own.
  - **Observed and replayable,** like every agent request.
  - **What it returns:** each record with its facts, and its standing in MROS's categories (held,
    superseded, open, settled). Never the judge's own reasons, so a development task's trajectory
    can't carry them to Harness²'s improver (Amendment 1).
  - **Never evaluator-only data:** TaskBench's frozen tasks, held-out verdicts, calibration cases.
- **Rename:** the profile "improvement memory" shows as **Lessons** in the UI. Its API is
  unchanged.
- **Acceptance:**
  - every claim's chain to its passage is followable;
  - standings match `research::standings`;
  - nothing presents a model's judgment as an MROS check;
  - an agent's search returns exactly what its scope allows, each record with its facts and
    without the judge's reasons; a search outside the scope is refused, saying why;
  - the read shows in the agent's turn activity, and replays the same.

**I1.9 stage notes, pre-registered on 2026-11-07 before its code:**
- **Where:** `/memory`, in the sidebar, full width, lazily loaded. Its data is Research Memory's
  endpoint (I1.2c) and a link's passage; the agents' route is built (I1.2d).
- **Search and filters** across objectives (text, kind, standing, source paper, project,
  objective, phase), paged by its cursor; "What remains uncertain" lists the open records
  (requires review, pending, unavailable).
- **The inspector follows a claim's chain** (I1-M1), each step with its facts: the claim; each link;
  MROS's level-1 check of it; its passage, read in place with the quote marked; the claim judge's
  verdict (a model's judgment, never shown as MROS's check, I1-M2); the Research Critic's
  assessment (an agent's review); your review.
- **Citations:** a graph around the record (`@xyflow/react`, already in the app): what it cites, and
  what cites it, each opening its own inspector. Citations never cross objectives.
- **"Lessons":** the profile's improvement memory is shown under that name. Its API is unchanged.
- **A test-only fixture route** (`POST /api/test/synthetic/memory`, debug builds) writes a stored
  passage, a claim verified against it, an inference citing the claim, the judge's verdict, the
  Critic's assessment and your review, along the paths real rows take.
- **Tests:** view-model tests (each verification in its words; no model judgment as an MROS check);
  in WebKit, the fixture's chain step by step to the passage and your review, the citation to the
  inference and back, axe, no requests while quiet, and the first page on the synthetic store.

**I1.9 as built (2026-11-07), notes written with it:**
- **`/memory`,** "Research Memory" in the sidebar, lazily loaded (its own chunk), full width. Its
  filters: text, kind, source paper, objective, project, phase, and standing (MROS's five), with
  "What remains uncertain" as one button for the open records. Paged by the endpoint's cursor, in a
  virtual list.
- **The inspector follows a record's chain** (`ui/src/views/researchRecords.ts`, `chainOf`): the
  record; MROS's level-1 check; each link, to a paper, a run or a record, with its check and where
  it was found, and "MROS holds no full text of it, only its abstract" where that is so; its
  passage, read in place, the quote marked at the byte offsets where MROS located it; the claim
  judge's verdicts, each "a model's judgment, not MROS's verification", calibrated or not; the
  Research Critic's assessment, "an agent's review", which opens its critique; your reviews. A
  record changed outside MROS says so above its facts. The judge's own reasons are never shown: the
  endpoint never sends them.
- **Its citations:** a picture (`@xyflow/react`) of what the record cites and what cites it, its
  nodes not focusable; under it, a button per citation, the keyboard and screen-reader path, each
  opening that record's inspector. The graph is one record's neighbours: a premise's own premises
  are reached by opening it, not drawn.
- **One addition to the endpoint:** `id`, an exact filter, so an inspector can open a citation that
  isn't on its page (`research_memory::Query.id`). Its engine test reads one record by id and none
  for an unknown id; both mutations (the filter ignored, the id never passed) were caught.
- **"Lessons":** the Agents page's heading and the sentences in `ui/src/memory.ts` say "lessons".
  The API and the code's names are unchanged.
- **Tests:** seven view-model tests (each verification's words; the chain's order; no model's words
  in a check's step; the abstract-only note; the quote marked by offsets past a window's lead and in
  multibyte text, and by its words otherwise). In WebKit, on the fixture: the claim found by its
  words; its chain's six steps in order, each in its words; the passage read in place, its quote
  marked; the judge's reasons nowhere on the page; the inference opened by its id from the claim's
  citations, and back; the critique opened from the Critic's step; "What remains uncertain"; axe; no
  request in 10 quiet seconds; the first page in 136 ms on the synthetic store. The WebKit budget
  test first timed it with Research Memory's cache still cold (846 ms, inside the budget, but not
  the method I1.3a registered); it now does the cold build first, as MROS does at start, and
  reports it apart: 391 ms, not budgeted.

## I1.10: the trackio sync to a private Hugging Face Space (optional, after your D9 decision)
- **The card:** `trackio-sync`. It names the Space (private), the projects and runs, and exactly
  what uploads: metrics only, never logs, full texts or secrets. It shows a preview and needs
  presence.
- **The egress:** opened for that sync alone, and only to the hosts the pinned client
  (`huggingface-hub==2.4.0`) needs for an upload. That list comes from the client's code and a dry
  run against a mock, before the first sync, and you review it.
- **The token:** the Hugging Face token comes from the Keychain and is never shown or logged.
- **Recorded:** a `trackio-synced` event with counts.

**Acceptance:**
- a sync never runs without its card;
- the upload equals the preview;
- a mock Hub in tests; the first live sync is under your card;
- **after each live sync, a read of the Space without a token must fail,** showing it is private.

## I1.11: I1's gate (pre-registered before its test code, as R3's was)
- **Offline:** every requirement in `docs/I1-U1-TEST-MATRIX.md` § I1 passes.
- **Live, read-only on your store:**
  - each view renders your real R1–R3 records;
  - five objects of each kind are spot-checked against the store by SQL;
  - no secret appears (a scan of every view's API output).
- **Restart:** a scripted kill-9 mid-objective. The timeline's reconstruction matches the restart
  script's own record and the signed tables.
- **Rendering and accessibility:** each view's WebKit and axe-core tests pass.
- **The packaged app** (the harness, a disposable data folder, at your OK to rebuild), each check
  labelled by what it reached:
  - Journeys 3 and 6 through the packaged binary's own UI;
  - the same in the app's window, through macOS Accessibility or a walkthrough recorded by hand;
  - a refused credential-shaped request, and its redacted observation.
- **Performance:** I1.3's budgets on the synthetic large store, measured in WebKit.
- **Reported apart:**
  - what passed and what didn't;
  - anything unexercised;
  - anything not checked, never shown as passed.

**Development aids (D10).** A development aid stays outside the agents' sandbox.
- Its evidence is scanned for credentials before anything is kept in the repository.
- It has no role in I1's runtime, and is never a research agent's dependency.
- A test checks that no agent runtime can reach an MCP server. Claude Code's runs with
  `--strict-mcp-config`; Codex's and OpenCode's launch configurations are checked by the same
  test.

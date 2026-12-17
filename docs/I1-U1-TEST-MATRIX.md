# The I1 + U1 test matrix

**Status: revised with your decisions (2026-11-06, 23:10 EST).** Each requirement maps to how it
will be verified. Test names are proposals, fixed when each stage is pre-registered.

**Kinds of check:**
- **O**, offline automated: `cargo test` (unit, API, engine), the `ui` tests, and from I1.0 the
  WebKit (Playwright) and axe-core suites.
- **L**, live, read-only against your store or app.
- **V**, visual regression (Playwright with WebKit; baselines you approve).
- **A**, accessibility (axe-core plus a manual keyboard and screen-reader pass).
- **P**, the packaged app, through the I1.0 harness: a disposable data folder and port, never your
  store.
- **M**, manual review by you.
- **F**, failure injection.

**Each check is labelled by what it reaches** (D12):
- **WebKit:** Playwright's WebKit;
- **packaged UI:** Playwright against the packaged binary's own loopback server, which tests that
  binary and its bundle, not the native window;
- **app window:** the packaged app's window, through macOS Accessibility (with your Accessibility
  and Screen Recording permissions) or a walkthrough recorded by hand.

**Every row:** the test fails first where it guards a fix, and a mutation of the code it guards
must fail it. Negative and inconclusive results are recorded as such. Nothing not checked is shown
as passed.

## I1: the credential-retention fix (I1.1a, first)
| ID | Requirement | Kind | Verification |
| --- | --- | --- | --- |
| I1-E6 | No credential-shaped value an agent sends, in any parameter or body of any agent-API route, appears in any output: observations (`?bodies=1`), activity, the event log, exports | O, F | API tests with fake credential-shaped values per parameter, `field` first (failing before the fix); gitleaks over the outputs |
| I1-E9 | A refused request's value is never stored: its observation keeps the route, parameter, rule and a keyed hash | O | engine test: refuse, then read the stored row and its blobs |
| I1-E10 | Replay refuses a candidate's credential-shaped request as production did; recorded turns' scores are unchanged, apart from the disclosed ones (production answered a credential-shaped `field` before the fix) | O | replay tests over fixture turns, listing the affected ones |
| I1-E11 | The historical scan reports counts, rules and row ids only: no value on stdout, in an error, in a log or in any file in the repository; backups opened only with `immutable=1`; nothing written | O, F | the scan run over fixtures seeded with fake values, its output searched for them, and mutation-checked, before it ever runs on your store |
| I1-E12 | Signed rows and backups are unchanged by I1.1a | O, L | hashes before and after, offline and on your store (read-only) |
| I1-P4 | A refused request and its redacted observation, in the packaged app | P, L | only when a real turn makes one (R3's return): release builds have no test runtimes, and only a running turn holds an agent's grant. Until then it is checked in the debug build's engine tests (I1-E6, I1-E9) |

## I1: event integrity (I1.1b) and each statement's facts (I1.1c)
| ID | Requirement | Kind | Verification |
| --- | --- | --- | --- |
| I1-E1 | Paging never skips or repeats an event, at any page size from 1 to 2,000, with many events sharing a millisecond, and across a `VACUUM` | O | engine test: 3 events of one transaction across a boundary; a property test over page sizes; a cursor held across a `VACUUM` |
| I1-E2 | Filters by source, project, experiment, approval and objective return exactly the matching events, using indexes | O | API test against expected sets; `EXPLAIN QUERY PLAN` shows the index |
| I1-E3 | One `mros-started` event per start, its counts equal to what the test itself stopped and left in flight | O, F | engine test: kill-9 with work in flight, restart; compare with the test's own record |
| I1-E4 | Each statement's facts are assigned per kind and field when read: origin; verification, with method and result; standing; authorization for operations. Rows written before I1 are labelled like new ones. "Approved" filters authorization only, never verification. The judge's verdicts are model judgments, never MROS checks | O | hand-labelled fixtures of every kind's shape, rows written before I1 included; a test that "approved" never filters on verification; a doc-check that every kind and field the code writes has an entry in the table |
| I1-E5 | The documented payload fields are stored (`credential-found.rules`, `quality-recorded.categories`, `mandate-extended`'s fields, the eight R3 kinds) | O | unit tests on the allow-list; EVENT-SCHEMA.md matches the code (a doc-check test that lists kinds) |
| I1-E7 | Judge-model, engine-slot and settings changes are recorded as events: origin you, authorization your action | O | API tests per change |
| I1-E8 | The count of an assignment's unrecorded observations survives a restart | O | unit test of the file it's noted in (`unrecorded_answers_are_counted_from_a_file_that_outlives_a_restart`); a store refusing a write can't be staged in an engine test without a hook, so the restart itself isn't exercised there |

## I1: the read model (I1.2) and the data layer (I1.3)
| ID | Requirement | Kind | Verification |
| --- | --- | --- | --- |
| I1-R1 | Every row from every endpoint carries the facts I1-E4 assigns | O | API tests per endpoint against a scripted objective and the hand-labelled fixtures |
| I1-R2 | Every `model_calls` row maps to one ticket, objective or profile, or to "unattributed"; totals per approval reconcile to the cent; each figure is labelled metered, estimated or reported | O, L | a test over every run-id form, failing on a `gateway::issue` call site the mapping doesn't cover; live read-only reconciliation on your store |
| I1-R3 | Modal estimates come from MROS's own shard timings and published rates, labelled estimates; their monthly sum is shown beside Modal's account summary, never as billing | O | unit test on the arithmetic; engine test on a stand-in sweep |
| I1-R4 | The per-version evidence join returns the production turns, quality records, TaskBench runs, adoptions and spend for a version, and only that version's | O, L | API test; live spot check of the Research Critic's baseline |
| I1-R5 | Research Memory search returns records across objectives with standings equal to `research::standings` | O | API test on two scripted objectives |
| I1-R6 | No endpoint returns a credential-shaped value | O | a sweep of every endpoint's output on fixtures, with gitleaks |
| I1-R7 | Every result row, aggregate and search result carries its phase; none mixes pilot and confirmatory unlabelled | O | API tests on `/api/experiments`, `/api/runs/{id}/sweep` and `/api/research-memory` |
| I1-D1 | One notification invalidates only its entity's queries | O | UI unit test of the invalidation map |
| I1-D2 | First page of each view loads in under 1 s on a synthetic store (100,000 events, 2,000 tickets, 5,000 records) | O, P | a performance budget test in WebKit; a spot check through the packaged UI |
| I1-D3 | In I1's new views, polling remains only for genuinely live streams | O | UI test counting polling queries per new view |
| I1-D4 | A dropped stream is caught up on reconnect, and the view shows "stale since" while it is down | O, F | WebKit: drop the stream, write a record, reconnect; the view matches the store and the marker clears |
| I1-D5 | Every entity a new view shows sends a notification when written | O | engine test: each write of a record, sweep or plan step sends its notification |

## I1: Research Memory's agent route (I1.9)
| ID | Requirement | Kind | Verification |
| --- | --- | --- | --- |
| I1-RM1 | An agent's search returns only records from its own objective, its project, and objectives granted on its mandate; a search outside that is refused, saying why | O | API tests with three scripted objectives across two projects, with and without a grant |
| I1-RM2 | Each result carries its facts and MROS's standing; never the judge's own reasons, never evaluator-only data (TaskBench's frozen tasks, held-out verdicts, calibration cases) | O | API test seeded with each kind of evaluator-only data and a judged record |
| I1-RM3 | Memory reads are read-only, observed in the turn's activity, and replay the same; no record of one objective can cite another's | O | engine test: a read, its observation, its replay; a cross-objective citation refused |
| I1-RM4 | Running work gains no memory access mid-run: R3's continuation grants none | O | engine test on a continued objective |

## I1: the six views (I1.4–I1.9)
Each view's rows are checked three ways in its own stage: view-model tests (`node --test`),
rendered and interaction tests in WebKit, and axe-core.

| ID | View | Requirement | Kind | Verification |
| --- | --- | --- | --- | --- |
| I1-T1 | Activity Timeline | A scripted objective's history is complete and in order, both lanes | O | view-model test; WebKit render |
| I1-T2 | Activity Timeline | "Since you were away" matches an independent record | O, F | kill-9 and restart; compare with the restart script's own log and the signed tables (`ticket_status`, `research_plan_steps`, adoptions), never with the event log alone |
| I1-T3 | Activity Timeline | An agent's words show their origin, in rows written before I1 too | O | view-model test over the hand-labelled fixtures; WebKit render |
| I1-K1 | Task Explorer | Every field the API returns is shown, or listed as deliberately omitted | O | a test comparing the API's fields to the rendered view's |
| I1-K2 | Task Explorer | A blocked ticket's cause is reachable in two interactions | O, M | WebKit interaction test; Journey 3 walkthrough |
| I1-C1 | Control Center | Spend figures equal `/api/spend`; reported spend and unattributed calls are labelled | O | view-model test; WebKit render |
| I1-C2 | Control Center | Authorizing controls never act without presence, and say why | O | API test (403); WebKit: disabled, with its reason |
| I1-X1 | Experiment Explorer | Chart values equal MROS's rows exactly | O | view-model test against the result record and sweep rows |
| I1-X2 | Experiment Explorer | Pilot and confirmatory never share a chart, and no table, count or search mixes them unlabelled | O | view-model test; WebKit render |
| I1-X3 | Experiment Explorer | A refuted result uses outcome tokens, never failure tokens | O | view-model test; WebKit computed style |
| I1-H1 | Harness Evolution | Every run shows its outcome word from the taxonomy; "improved" never appears without the rule's clearance | O | view-model test over fixtures of each outcome; WebKit render |
| I1-H2 | Harness Evolution | The same-model judge caveat shows on judged results | O | WebKit render |
| I1-M1 | Research Memory | Claim → link → level-1 check → passage → judge → Critic → your review is followable, each step with its facts | O, M | WebKit interaction test; Journey 2 walkthrough |
| I1-M2 | Research Memory | A model's judgment is never shown as an MROS check, and an approval never as a verification | O | view-model test on the wording; WebKit render |
| I1-V1 | All six | Each view renders its rows, chips and charts; its keyboard interactions work; axe-core reports no serious or critical violation | O, A | WebKit and axe-core, per view, in its stage |

## I1: the packaged app, the sync, development aids and the gate
| ID | Requirement | Kind | Verification |
| --- | --- | --- | --- |
| I1-P1 | Journeys 3 and 6 work through the packaged binary's own UI | P, L | your running app's loopback UI, read-only (`npm run e2e:live`: every request but a read blocked and counted) |
| I1-P2 | The same journeys work in the packaged app's window | P, M | app window: macOS Accessibility if you grant the permissions; otherwise a walkthrough recorded by hand |
| I1-P3 | The WebKit tests' throwaway instance never touches your store or Keychain, and the live check writes nothing | O, P | the throwaway instance keeps its secrets in a file in its temporary folder, removed after; the live check aborts and counts every request but a read |
| I1-S1 | No sync without its card; the upload equals the preview; only metrics leave | O | API test against a mock Hub |
| I1-S2 | The first live sync runs under your card | L | live, at your approval only |
| I1-S3 | After each live sync, the Space can't be read without a token | L | an unauthenticated read-back, expected to fail |
| I1-S4 | The sync's egress allow-list holds only the hosts `huggingface-hub==2.4.0` needs for an upload | O, M | from the pinned client's code and a dry run against a mock; you review the list |
| I1-DEV1 | No agent runtime can reach an MCP server | O | a test of each runtime's launch configuration: Claude Code's `--strict-mcp-config`; Codex's and OpenCode's checked |
| I1-DEV2 | Evidence a development aid keeps in the repository holds no credential | O | gitleaks over any evidence kept |
| I1-G1 | Each view renders your real R1–R3 records, with five objects per kind spot-checked by SQL | L | read-only live check |
| I1-G2 | A kill-9 mid-objective is reconstructed faithfully | O, F | engine test against the restart script's own record and the signed tables |
| I1-G3 | No secret appears in any view | O, L | a scan of the API output; a manual check of each view |

## U1 (Design A)
| ID | Requirement | Kind | Verification |
| --- | --- | --- | --- |
| U1-K1 | Every text and UI token pair meets WCAG 2.2 AA in both themes | O | a contrast unit test computed from `theme.css` |
| U1-K2 | No literal colors outside `theme.css` | O | a lint script |
| U1-K3 | The theme paints from browser storage's copy of the server's setting, with no flash of the wrong theme | O, V | a WebKit start-up test |
| U1-K4 | Every pair of semantic colors that can share a view passes the color-difference thresholds, in both themes, in normal vision and under simulated protanopia, deuteranopia and tritanopia | O | a unit test computed from `theme.css` |
| U1-C1 | State chips use glyphs, outcome tags use tags, and a statement's facts use their own labels, marks and words; none borrows another's channel (design system §2.4) | O | component tests |
| U1-C2 | The approval card keeps the enforced integrity wording and is disabled without presence | O | component test |
| U1-C3 | The data table virtualizes 100,000 rows smoothly | O | Playwright performance test |
| U1-N1 | Every journey's entry point is at most one step from the rail or ⌘K | M, O | Playwright navigation test |
| U1-N2 | Keyboard-only walkthroughs of Journeys 3 and 6 complete | A | Playwright keyboard test plus manual |
| U1-N3 | No backend change in U1, and no internal identifier, route or API changed (MROS names, `/api/*`, data paths, event kinds) | O | `git diff <I1 gate>..HEAD -- src/ workers/` empty apart from your approved exceptions; a grep against the I1 baseline list |
| U1-V1 | Each page's visual baseline is approved by you, in both themes | V, M | Playwright screenshots, taken after I1.1a; your approval |
| U1-A1 | axe-core reports no serious or critical violations on any page | A | axe-core per page |
| U1-A2 | Focus is visible everywhere; dialogs trap focus; tabs work with arrow keys | A | Playwright plus manual |
| U1-P1 | Preferences persist across a restart; 130% font scaling breaks no layout; reduced motion removes transitions | O, V | Playwright |
| U1-P2 | First-load bundle is under 600 KB; I1's budgets still hold | O | build check plus the budget test |
| U1-P3 | Memory holds within 10% over a 2-hour session | L, P | the packaged app with a scripted objective |
| U1-I1 | The feature inventory (`docs/U1-INVENTORY.md`) is fully ticked: no capability lost, apart from removals you approved (each ticked as removed, with its date) | M | your review, page by page |
| U1-D1 | Decoration never imitates data: no decorative graphic carries axes, units or metric-like labels, or animates while idle | M, O | a charter checklist; a test that identity glyphs never render with axes |
| U1-B1 | The long name never appears without its clarifying line, and no copy says Harness² "trains", "learns" or "fine-tunes" | O | a copy check over the UI's strings |

## Integrated acceptance: R3's return
| ID | Requirement | Kind | Verification |
| --- | --- | --- | --- |
| X-1 | R3 resumes from its stop and runs to its documented result in the redesigned app, a restart included, reconstructed in the new views | L, M, P | a recorded walkthrough of Journeys 1, 2, 5 and 6 on R3, under its continuation card (or its renewal), each paid step on its own card |
| X-2 | Harness²'s path is walked only if a real opportunity arises, and no failure is manufactured | L, M | Journey 4 on a real stagnation proposal, or documented as "not exercised" if none arises |
| X-3 | Negative and inconclusive results are shown as such everywhere | M | review of each outcome's rendering |
| X-4 | R3's three statuses (scientific workflow, operational recovery, Harness² improvement) are shown apart, and none as passed without its evidence | M, O | a view-model test on each status's wording; your review |

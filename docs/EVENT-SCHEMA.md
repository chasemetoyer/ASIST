# Event schema

MROS keeps a durable, append-only record of what happened: the `events` table in
`mros.db` (`src/store.rs`). There are no UPDATE or DELETE statements for it. The SSE
stream the window listens to (`/api/events`) is separate and not persisted.

## Sources

An event has exactly one source (the `source` column). It names who **wrote the row**, not whose
words or whose action the row records: a `mros` event can carry an agent's words (a blocked
report's reason inside `ticket-status`), and an `agent` event can record a request MROS carried
out (`literature-query`). Each statement's facts (its origin, its verification and its
authorization) are assigned per kind and field when MROS reads the row (I1.1c), never from
`source` alone.

| Source | What writes it |
| --- | --- |
| `mros` | MROS's own actions, recorded by the store methods that make the change, so no path can skip them |
| `gateway` | The metering gateway (`src/gateway.rs`), for refusals |
| `job` | A job script's own record, `refine/events.jsonl` in the run directory. MROS imports it when the run ends; only the host-side script writes it, and only from its own values |
| `judging` | Reserved for a judging container's results. Today MROS records the outcome it computes from `results.json` under `mros` |
| `agent` | A runtime's own account of an assignment (S1): its event stream and its report, parsed into allow-listed fields. **Untrusted:** it records what the agent says it did, not what happened. MROS's own record of the same assignment (`assignment-*`, `ticket-status`) is under `mros`. Some `agent` events are MROS's record of a request it carried out for the agent (`literature-query`, `sweep-requested`, `experiment-created`, `skill-loaded`) |
| `you` | Something you did in the window, which needs presence: a decision on a card, a review, a tool installed, a runtime sign-in, a continuation. Only a card's approval is signed (`approvals`); the rest are your actions, recorded unsigned |
| `user` | A request you cancelled from the window (`improvement-cancelled`) |

**Never the run log.** It includes containers' stdout, and an agent there can write any
line to it.

## Columns

| Column | Meaning |
| --- | --- |
| `id` | `ev_…` |
| `seq` | (I1.1b) Its place in the log, in the order written: 1, 2, 3… A store from before `seq` numbers its events once, when opened, in the order the log listed them (their time, then the order written). The lossless cursor |
| `at` | Milliseconds since the epoch. Events of one transaction share it |
| `kind` | One of the kinds below |
| `source` | As above |
| `project_id`, `experiment_id`, `run_id`, `approval_id`, `harness_version_id`, `correlation_id` | The records the event belongs to; any may be empty. On an engine event, `harness_version_id` is the version its assignment ran when it has an `assignment_id` (an effect's, the assignment's that asked for it), else the version its ticket was made with. After an amendment (R1.5) the two differ |
| `ticket_id`, `assignment_id`, `session_id`, `runtime`, `model` | The engine's records (S1): the ticket, the assignment working on it, the runtime's own session id, the runtime and the model. An engine event's `correlation_id` is its objective (the root ticket) |
| `payload` | A JSON object of allowed fields only |
| `error` | Up to 300 characters |

**Payload rules** (`EVENT_FIELDS` in `src/store.rs`):
- **Allowed fields:** names, statuses, counts and amounts, such as `status`, `exit`, `exitCode`, `failure`, `kind`, `title`, `maxUsd`, `spentUsd`, `budgetUsd`, `role`, `model`, `request`, `label`, `task`, `arm`, `repeat`, `reason`, `output`, `results`, `requests`, `outcome`, `cause` and `comparisons`; for the harness registry, `digest`, `name`, `parent`, `stage`, `mode`, `n`, `baseline`, `versions`, `created`, `evaluations` and `refused`; for profiles, `profile`, `version`, `previous`, `rendered`, `metered` and `runtime`; for the engine, `disposition`, `source`, `key`, `attempt`, `priority`, `depth`, `waiting`, `retryAt`, `independent`, `tool`, `durationMs`, `tokens`, `path`, `effect`, `summary`, `parentId`, `mandate`, `pid` and `ticket`.
- **Dropped:** any other field, and any value that isn't a string, number, boolean or null.
- **Lists of names** (`rules`, `categories`, `addEffects`, `problems`, `keys`) are kept as their
  items joined by ", " (I1.1b). Any other array, and any object, is dropped.
- **Restored in I1.1b** (dropped before, though documented or written): `credential-found`'s
  `rules`; `quality-recorded`'s `categories`; `mandate-extended`'s `addEffects` and
  `literatureQueries`; the `plan` of `objective-continued` and `research-plan-continued`, and the
  `project` (its name) of `objective-continued`; `obstacle-injection-approved`'s `card`;
  `r2-rechecked`'s `design`, `holds`, `failing` and `problems` (its `failingClaims`, objects, are
  still dropped); `sweep-requested`'s `shards`, `phase` and `ceilingUsd`; and `sweep-results`'
  `rows`, `censored`, `duplicates` and `written`.
- **Truncated:** strings are cut to 300 characters.

So prompts, replies, file contents and tokens can't enter the log even by mistake.

## Kinds

### Runs (`mros`)
| Kind | When | Payload |
| --- | --- | --- |
| `run-queued` | The run row is created | `backend`, `command` |
| `run-started` | It leaves the queue | — |
| `run-finished` | Its final status is recorded, once | `status`, `exitCode`, `failure` |

### Approvals (`mros`)
| Kind | When | Payload |
| --- | --- | --- |
| `approval-requested` | Requested | `kind`, `title`, `maxUsd` |
| `approval-approved`, `approval-denied` | Decided | — |
| `approval-consumed` | Used by its action | `kind` |
| `approval-revoked` | Revoked | — |

### Spending (`gateway`)
| Kind | When | Payload |
| --- | --- | --- |
| `budget-refused` | A call was refused at a role's share or the approval's ceiling | `role`, `spentUsd`, `maxUsd` |

### Refinement job (`job`, imported at the end of the run)
| Kind | Payload |
| --- | --- |
| `job-started` | — |
| `mask-check` | `exit` |
| `rollout-started` | `request` |
| `rollout-ended` | `request`, `exit`, `output` |
| `rollout-refused` | `request`, `reason` (unreadable, over 100 MB, over the schedule, executor share exhausted) |
| `sweep-stopped` | `reason` |
| `sweep-ended` | `exit`, `requests` |
| `adoption` | `exit` (3 means nothing adopted) |
| `held-out-started` | `label`, `task`, `arm`, `repeat` |
| `held-out-ended` | `label`, `output` |
| `judging-ended` | `results` |

### Refinement outcome (`mros`)
| Kind | Payload |
| --- | --- |
| `refinement-outcome` | `outcome` (complete or incomplete), `cause` (the first cause), `comparisons`, `results` |
| `taskbench-outcome` | A TaskBench run ended (R1.4b), however it ended: `status` (the run's), `results` (whether its evaluation wrote results), `evaluated` (how many rollouts it scored). Its results are in `refine/taskbench-results.json`; JobBench's after-run step and its `refinement-outcome` never run on it |
| `improvement-memory-recorded` | After a TaskBench run that ended with an adoption record (R1.6): `status` (`recorded`, the lessons its sweep wrote made its profile's next memory version; `none`, it wrote none, or its version was recorded already; `not recorded`, with `why`), `profile`, `version`, `new` (the lessons it added), `count` (the version's lessons in all), `refused` (how many of its entries MROS refused, each named in the version). The version is in `improvement_memories`, signed |

The outcome is computed by `refine::outcome` from:
- the run's status;
- the gateway's refusals;
- the job's events;
- `results.json`.

It is never taken from the improver's own summary.

### Harness registry (`mros`; see `docs/HARNESS-REGISTRY.md`)
| Kind | When | Payload |
| --- | --- | --- |
| `harness-version-created` | A new version is registered (with `harness_version_id` and the run) | `digest`, `name`, `parent`, `task`, `mode`, `stage` |
| `harness-status-changed` | A status row is added: `draft`, `evaluated` or `rejected` | `status`, `reason` |
| `harness-evaluation-recorded` | A run's scores are recorded for a version | `kind` (held-out or diagnostic), `n`, `task`, `baseline` |
| `harness-imported` | A run's import is written, in the same transaction as its rows | `versions` (sightings), `created`, `evaluations`, `refused` |
| `harness-import-failed` | An import found a mismatch or an unreadable archive and wrote nothing | — (the reason is in `error`) |

### Agent profiles and harnessed turns (`mros`; H3)
| Kind | When | Payload |
| --- | --- | --- |
| `harness-baseline` | A profile is set up with its baseline version | `profile`, `version` |
| `harness-adopt` | A profile adopts a version under its approval (`approval_id` set) | `profile`, `version`, `previous` |
| `harness-rollback` | A profile rolls back under its approval | `profile`, `version`, `previous` |
| `harness-turn` | A harnessed turn's record is written, before the agent starts | `profile`, `version`, `rendered`, `runtime`, `model`, `metered` |

### Improvement requests (`mros`; H4)
Each carries the request's id in `correlation_id`.

| Kind | When | Payload |
| --- | --- | --- |
| `improvement-requested` | A request is made (`harness_version_id` is its target) | `kind` (the benchmark), `profile`, `version` |
| `improvement-started` | One of its runs starts (`run_id`, `approval_id`) | — |
| `improvement-candidate-refused` | A candidate version of its run changes a role the request does not allow (`harness_version_id` set) | `version`, `reason` |
| `improvement-checked` | Its run's import was checked against the request, once per run | `candidates` (versions checked), `refused` |
| `improvement-check-failed` | That check could not be made | — (the reason is in `error`) |
| `improvement-cancelled` | It was cancelled (`source` is `user`) | — |

### The engine (S1; see `src/engine/`)
MROS's own record of tickets, assignments and effects is under `mros`. What a runtime reports while it works, and the report it ends with, are under `agent`: untrusted, with every text field bounded to 300 characters. No reasoning content is ever stored.

| Kind | Source | When | Payload |
| --- | --- | --- | --- |
| `trigger-received` | `mros` | A trigger is recorded, once per source and key (`ticket_id` set when it was routed to a ticket) | `source`, `key`, `disposition` (awaiting-approval, admitted, routed, observed, refused) |
| `ticket-created` | `mros` | A ticket is created: a root when its mandate is granted (`approval_id` set), a follow-up a report proposed, or (R2.4) a research plan's stage ticket | `title`, `depth`, `priority`, `parentId`, `stage` (a plan's stage ticket) |
| `ticket-authorized` | `mros` | A root ticket's mandate is granted, in the same transaction that uses its approval | `mandate`, `maxUsd` |
| `ticket-status` | `mros` | Every status change (queued, running, waiting, blocked, paused, done, failed, cancelled, dropped, refused) | `status`, `reason`, `waiting` (`kind:key`), `retryAt` |
| `assignment-created` | `mros` | The scheduler starts an attempt | `attempt`, `runtime` |
| `assignment-started` | `mros` | Its process starts | `pid`, `attempt`, `runtime` |
| `assignment-ended` | `mros` | It ends, once | `outcome` (ready, waiting, progress, blocked, failed, dropped, crashed, no-report, malformed, check-failed, check-unavailable, timed-out, over-cap, interrupted, cancelled, start-failed), `attempt`. `check-unavailable` (R1.1): a completion check MROS couldn't run; the ticket is blocked for you, never retried |
| `checks-run` | `mros` | A ready turn's completion checks ran (R1.1; `docs/EVALUATION.md`). Each result, with what MROS found, is in the report's `checks` | `passed`, `failed`, `unavailable` (how many) |
| `criteria-measured` | `mros` | A turn that wasn't ready had its task criteria measured at its end, whatever it reported (the R1 revision; `docs/EVALUATION.md`). Each result is in its signed criteria record, and in its diagnosis | `outcome`, `passed`, `failed`, `unavailable` (how many) |
| `report-recorded` | `agent` | Its report is stored | `kind`, `summary` |
| `follow-ups-proposed` | `mros` | Its report proposed follow-up tickets | `count`; `via` (`orx`, when the agent proposed one through it) |
| `effect-queued`, `effect-delivered` | `mros` | An effect (start-assignment, start-run, wake, request-approval, notify, cancel-run) is written, and delivered | `kind`, `effect` |
| `effect-uncertain` | `mros` | MROS stopped while delivering an effect it cannot check afterwards; it is not repeated | `kind`, `effect` |
| `engine-notice` | `mros` | Something you should know: a ticket blocked or failed, an uncertain effect, or (R1.3, with no ticket) a stagnation proposal | `reason` |
| `agent-session`, `agent-message`, `tool-started`, `tool-completed`, `command`, `file-changed`, `usage`, `agent-error` | `agent` | The runtime's event stream, normalized per runtime (`src/runtimes/`), at most 5,000 per assignment | `summary`, `tool`, `status`, `durationMs`, `command`, `exitCode`, `path`, `tokens` |
| `turn-verdict` | `mros` | Whether an ended turn can be an evaluation task, decided once (R1.0b). Counts only: the verdict itself is in `turn_verdicts` | `replayable`, `sensitive`, `reasons` (how many), `observations` (answers recorded) |
| `private-files-set` | `you` | You set the patterns of a project's files that are private (R1.0b) | `count` |
| `turn-snapshot-taken` | `mros` | What an assignment starts from is recorded, before its runtime runs (R1.0b; `docs/EVALUATION.md`). Counts only: the snapshot itself is in `turn_snapshots` | `files`, `bytes` (its workspace's), `runs` (rows recorded), `unreplayable` (how many reasons it can't be replayed), `failed`. Until 2026-11-04 (R1.1) the store's list of fields an event may carry left these and `turn-verdict`'s out, so the events of turns before then have empty payloads; the snapshots and verdicts themselves were kept whole |
| `workspace-prepared` | `mros` | An assignment's workspace is ready: made (a clone or a scratch folder), or found from an earlier attempt (S2.2) | `kind`, `source` (project, parent), `branch`, `commit` (where it started), `count` and `summary` (the project's runtime files left out of it) |
| `runtime-sign-in` | `you` | You stored or removed a runtime's sign-in: Claude Code's setup token. Never its value | `runtime`, `status` (stored, removed) |
| `branch-fetched` | `you` | You fetched a ticket's branch into its project | `branch`, `commit`, `count` and `summary` (what on it would configure or run something when you use the project) |
| `egress` | `mros` | A tunnel through the assignment's egress proxy closed (S2.1). Never its content: the tunnel carries TLS end to end | `host`, `port`, `bytesUp`, `bytesDown`, `durationMs` |
| `egress-refused` | `mros` | The proxy refused a connection: not CONNECT, an address instead of a name, a host or port not on the assignment's allow-list, or a listed name resolving to a local address. Also when an adopted runtime's proxy could not come back after a restart | `host`, `port`, `reason` |
| `egress-summary` | `mros` | When an assignment's proxy is gone: what was only counted. The first 20 connections per host and outcome are recorded one by one, and at most 100 hosts separately; the rest are counted, so a loop of requests can't flood the store | `host` (or "(other hosts)"), `allowed`, `count`, `bytesUp`, `bytesDown` |

| `credential-found` | `mros` | The credential scan (S2.1) found what looks like a credential: in the agent's report (redacted before it was stored) or in an artifact (kept as written, flagged) | `where` (report, artifact), `rules`, `count` or `path`. Never a value |
| `skill-loaded` | `agent` | The agent loaded a skill or one of its files through `orx skills show` (S2.5) | `skill`, `package`, `digest`, `file` |
| `experiment-created` | `agent` | The agent made an experiment through `orx create-experiment` (S3.4); `experiment_id` is set | `experiment`, `branch`, `parent`, `commit` (where its branch started) |
| `prediction-checked` | `mros` | A run of an experiment with a pre-registered prediction (R1.2; `orx create-experiment --predict`) finished for the first time; MROS judged the prediction against the last value the run logged. Whether it held is a research outcome, never the agent's failure | `experiment`, `run`, `status` (the run's), `metric`, `op`, `threshold` (the number predicted), `logged` (the last value, or none), `held` (true, false, or none when the run didn't finish or logged nothing of the metric) |
| `run-refused` | `mros` | MROS refused a run the agent asked for (R1.2b): through `orx exp run` on a branch with uncommitted changes, or past the mandate's run limit there or in its report's requests | `experiment` (or `request`, the report's index), `why` (uncommitted, limit), `reason` |
| `workspace-measured` | `mros` | A turn that reported progress at a clean exit: its workspace measured before its ticket moves on, as its start snapshot measured it (R1.2b) | `changed`, `tree` (the working tree's id), `commit` (HEAD's) |
| `assignment-diagnosed` | `mros` | An ended assignment's diagnosis, decided once from MROS's own records (R1.2b; `docs/EVALUATION.md`). Its body is in `assignment_diagnoses`, signed; from the R1 revision on (format 3) it also holds the report's validity, the task outcome and the scientific outcome | `cause` (research-outcome, implementation, environmental, insufficient-evidence or process; none without a difficulty or when undetermined), `certainty` (clear, likely, undetermined), `difficulty`, `recurrence` (whether it counts toward R1.3's rules), `findings` (how many) |
| `stagnation-detected` | `mros` | One of R1.3's rules tripped for a profile's harness version on a runtime: a signed proposal was made (`docs/EVALUATION.md`), once per rule and kind until you dismiss it. Nothing changes. `harness_version_id` and `runtime` are set; no ticket | `proposal`, `rule` (process, implementation, stagnation, cost), `key` (an implementation error's kind; for stagnation, its ticket and criterion as `<ticket>#<index>`), `tickets` (how many), `profile`, `version`, `runtime`, `generation` (0, then one more after each dismissal) |
| `stagnation-dismissed` | `you` | You dismissed a proposal, at the window | `proposal`, `rule`, `generation` |
| `improvement-drafted` | `you` | You drafted an improvement request (R1.3b), from a proposal or from one failure. Its body is in `improvement_drafts`, signed; it changes nothing. A TaskBench request made from it (R1.4a) is recorded as `improvement-requested` with `kind` `taskbench` | `draft`, `origin` (proposal, assignment), `development`, `heldOut`, `regression` (how many tasks), `profile`, `version` (its target) |
| `quality-recorded` | `mros` | R3.2: a turn whose claims MROS's claim judge held, recorded as a failure (`quality_records`, signed): when the plan holds its stage, when its choice card shows a novelty assessment's holds, or at your approval of a backfill card | `record`, `stage`, `held` (how many), `categories`, `source` (`hold` or `backfill`) |
| `mandate-extended` | `you` | R2.10: you approved an extension of an objective's mandate: one on each of its tickets. The extension is in `mandate_extensions`, signed; only literature services are added and only the literature query limit raised | `addEffects`, `literatureQueries` |
| `objective-amended` | `you` | You moved an objective to its profile's harness (R1.5), under the amendment's approval: one on each of its tickets, so each one's history shows the switch. R2.3: in a team, only the moved member's tickets. The amendment is in `objective_amendments`, signed; new assignments run it, running ones keep theirs | `from`, `to` (the versions) |
| `experiment-changed` | `agent` | The agent changed one of its ticket's experiments: its description, its parent, or archived it | `experiment` (one or several ids), `field`, `parent` or `archived`, `count` |
| `literature-query` | `agent` | A literature query MROS sent for the agent (S3.4), recorded before it was sent, where it was checked and counted. R2.1: each request to a host is one, so a venue's lookup, a full text's page from each source tried, and a graph's two steps each count | `service`, `host`, `kind` (discover, paper, venue, fulltext, graph), `query` (its text, bounded); R2.1: `strategy`, `field` (the field the agent says a search is for), `venue`, `source` (arxiv-html or ar5iv, for a full text) |
| `research-recorded` | `agent` | A research record an agent wrote through `orx research` (R2.2), validated, verified at level 1 and signed by MROS. A replayed turn's writes (R2.8) are its rollout's own, with no event | `kind`, `version`, `record` (its id), `status` (MROS's level-1 check: verified, unsupported or checked), `verdict` (a novelty assessment's, as MROS recorded it) |
| `judge-calibrated` | `mros` | A calibration of MROS's claim judge ran under its card (R2.5b), signed in `judge_calibrations` | `passed`, `count` (the cases counted), `results` (how many were right) |
| `research-disagreement` | `mros` | The Critic's newest assessment of a claim and the judge's settled verdict differ (R2.5c), recorded once, signed | `record` (the claim), `verdict` (the judge's, in the Critic's words), `kind` (the Critic's assessment) |
| `research-claim-reviewed` | `you` | You reviewed a research claim in the window (R2.5c): it settles the claim's standing | `record`, `verdict` |
| `research-judged` | `mros` | MROS's claim judge judged a research record's aspect (R2.5): a model's judgment, labelled so | `record`, `kind` (support, relevance, coverage or soundness), `status` (judged, refused when its input addressed its judge, or unavailable), `verdict` |
| `research-stage-started` | `mros` | A research plan's stage started (R2.4): its tickets made, each for the member its role names | `stage`, `round`, `tickets` (how many), `attempt` (1, or more after a resume) |
| `research-plan-stopped` | `mros` | A research plan stopped at a stage whose ticket failed, or that didn't write the record it owes; or (R2.6b) held there by claims MROS's claim judge found overstated, unsupported or contradicted, or couldn't judge; or (`docs/R3-STAGES.md`, 2026-12-16) at an R3 stage whose tickets its continuation's expiry blocked, its diagnosis saying so. You are notified; you resume it (after renewing an expired continuation), or your review of a held claim moves it on | `stage`, `round`, `ticket`, `diagnosis`, `held` (true when the judge held it) |
| `research-choice-asked` | `mros` | A research plan asked for your choice of question: its `research-choice` card, first or again | `round`, `approval`, `candidates` (how many) |
| `research-question-chosen` | `you` | You chose a research plan's question, in the window | `round`, `question`, `approval` |
| `research-round-declined` | `you` | You declined a round's candidates: in the window, asking for another round, or by denying its card | `round`, `approval` |
| `research-plan-ended` | `mros` | A research plan ended: at a reviewed design, or honestly short of one | `outcome` (reviewed-design, every-hypothesis-withdrawn, no-question-chosen, cancelled or mandate-expired), `round`, `reason` |
| `approval-lapsed` | `mros` | A pending approval that a newer one replaced lapsed, as an expired one does (R2.4: a choice card whose candidates changed) | `reason` |
| `literature-result` | `mros` | What the query came back with | `service`, `count`, `ids` (the results' ids), `bytesDown`; R2.1: `paper` and `source` for a full text (arxiv-html, ar5iv, arxiv-pdf, or abstract when none of them exists), `stored` when it came from MROS's record with no request |
| `literature-failed` | `mros` | The service didn't answer usably: a redirect (not followed), an oversized answer, an error. R2.10: or OpenAlex's allowance is spent, or OpenAlex asked MROS to wait with money left, so MROS sent nothing (`why`: `allowance-spent` or `paced`, and no `literature-query` is counted) | `service`, `reason`; R2.10: `why` |
| `literature-refused` | `mros` | A query MROS didn't send: it looked like it held a credential, one of MROS's secrets or the assignment's token; or its service isn't one the mandate ticked; or the mandate's query limit was reached | `service`, `why` (R1.2b: secret, not-allowed or limit, the cause R1.2's diagnosis reads), `reason` (for a credential, the rule names, never the value) |
| `agent-request-refused` | `mros` | I1.1a: a request to any other agent-API route that MROS refused before its handler ran, because a parameter or its body looked like a credential or held one of MROS's secrets. Its recorded request keeps only the redacted form | `path` (the route, redacted), `why` (`secret`), `reason` and `rules` (the rule names, never the value) |
| `trackio-mirrored` | `mros` | A finished run's metrics were mirrored into trackio's local store (S3.5), or left alone because the run logged to trackio itself | `outcome` (mirrored, skipped), `count` (points) or `reason` |
| `trackio-failed` | `mros` | Mirroring a run into trackio failed; nothing of the run's changed | `reason` |
| `tool-installed` | `you` | You installed one of MROS's tools from the app (S3.5) | `name`, `version` |
| `wait-recorded` | `agent` | `orx exp wait` (or `exp wake`) recorded what the assignment waits for (S3.3); its turn should end | `kind` (run, runs), `run` (the run ids), `count` |
| `skill-catalog-imported` | `you` | You imported OpenResearch's skills and they made a new catalog snapshot (S2.6) | `catalog`, `packages`, `new`, `commit` |
| `budget-refused` | `gateway` | The gateway refused a model call that could cross its approval's ceiling; for an assignment, `run_id` is the assignment's id, and the engine blocks its ticket | `role`, `spentUsd`, `maxUsd` |

A ticket's whole lifecycle can be rebuilt from these, in order: they are listed by time, then in the order they were written.

### R3 (`mros`, `you`, `agent`; see `docs/R3-STAGES.md`)
| Kind | Source | When | Payload (kept) |
| --- | --- | --- | --- |
| `objective-continued` | `you` | Your continuation card applied, on each ticket of the objective | `continuation`, `plan`, `project` (its name) |
| `research-plan-continued` | `mros` | The plan steps into R3's first stage | `continuation`, `plan` |
| `obstacle-injection-approved` | `mros` | Your injection card applied to the running confirmatory sweep | `run`, `card` |
| `r2-rechecked` | `mros` | Rule 9 rechecked on R2's own frozen design, at R3's end | `design`, `holds`, `failing`, `problems` (`failingClaims`, objects, dropped) |
| `sweep-requested` | `agent` | An agent asked a pilot sweep's card (`orx exp sweep`), which MROS made | `experiment`, `commit`, `shards`, `phase`, `ceilingUsd` |
| `sweep-started`, `sweep-not-started` | `mros` | An approved sweep card started its run, or couldn't | `run`; or `why` |
| `sweep-results` | `mros` | A sweep's result lines were checked and written | `run`, `rows`, `censored`, `refused`, `duplicates`, `written` |
| `continuation-renewed` | `you` | (I1.1a) your renewal card applied, only while R3's plan is stopped | `continuation`, `previous`, `until` (the expiry before and after, in ms) |

### MROS's starts and your changes (I1.1b)
| Kind | Source | When | Payload |
| --- | --- | --- | --- |
| `mros-started` | `mros` | Once per start, after recovery: what it did. A recovery that failed is named in the event's `error` | `version`, `runsRequeued`, `runsAdopted`, `runsFinished`, `messagesInterrupted`, `grantsFinished`, `assignmentsAdopted`, `assignmentsFinished`, `effectsRedelivered`, `effectsUncertain`, `plans` (the plans recovery stepped, each step idempotent) |
| `settings-changed` | `you` | You changed settings | `keys`: which, never their values |
| `engine-changed` | `you` | You set the engine's workers (presence) | `workers` |
| `judge-changed` | `you` | You set the claim judge's model (presence) | `provider`, `model`, `reasoningEffort` |

### Planned (not recorded yet)
- A budget threshold reached before a refusal.

Tool use by Codex, Claude Code and OpenCode assignments has been recorded since S2: see the
engine's `tool-started` and `tool-completed`, above.

## Dropped fields (I1.4)

MROS keeps only the payload fields this file lists. Since I1.4, an event that had any of its fields
dropped carries `droppedFields`, how many, so the Activity Timeline can say "fields dropped by
MROS's event rules". An event written before I1.4 has no such count, so its row can't tell.

## Facts (I1.1c)

Each event's facts are assigned when MROS reads it, by these rules, so rows written before I1 are
labelled like new ones (`docs/I1-U1-MASTER-PLAN.md` §3). `GET /api/event-log` returns them as
`facts`: `origin`, `fields` (per-field origins, where they differ), `verification` (a list of
method and result), `standing`, `authorization`, and the five `filters` derived from them.

**Values.**
- **Origin:** `mros` (MROS's own record), `agent`, `judge` (the pinned claim judge), `you`,
  `provider`, `mixed` (MROS's words quoting another's), or `unknown` (an old row with nothing to
  tell by).
- **Verification:** `mros-check` (a deterministic check MROS ran, with whether it `passed`),
  `model-judgment` (`calibrated`, with its calibration's `accuracy`, or uncalibrated),
  `your-review`, `agent-review`; each with its `result`. None, for a plain record.
- **Standing:** `settled`, `open`, `contested`, `superseded`, `changed-outside-mros` (a signed row
  the fact rests on fails its signature).
- **Authorization** (operations only): `your-card` (the event's `approval_id`, when that card's
  signature verifies), `your-action` (presence, no card), `mros-rules`, or none.
- **Filters:** `reported` (origin an agent or a provider, or a field in an agent's words),
  `observed` (origin MROS), `verified` (an `mros-check` that passed), `approved` (authorization
  `your-card`: never a verdict), `uncertain` (standing open, contested, or changed outside MROS).

**Defaults by source.**

| Source | Origin | Verification | Authorization |
| --- | --- | --- | --- |
| `mros`, `gateway`, `job`, `judging` | `mros` | none | `your-card` when its `approval_id` verifies; else `mros-rules` |
| `agent` | `agent` | none | none |
| `you`, `user` | `you` | none | `your-card` when its `approval_id` verifies; else `your-action` |

**Kinds and fields that differ.**

| Kind | Facts |
| --- | --- |
| `literature-query`, `sweep-requested`, `experiment-created`, `experiment-changed`, `skill-loaded` | origin `mros` (MROS's record of a request it carried out for the agent); the request's own words (`query`, `field`, `venue`) origin `agent` |
| `report-recorded`, `research-recorded`, `wait-recorded`, the runtime's stream (`agent-message`, `tool-started`, …) | origin `agent` (the default for `agent`) |
| `ticket-status` | its `reason`'s origin is the actor of the status row written beside it (same ticket, time and status): `agent`, `you`, or MROS's (`engine`, `plan` → `mros`). That row fails its signature: `unknown`, standing `changed-outside-mros`. No such row: `unknown`, standing `open` |
| `ticket-created` | its `title`'s origin is the ticket's `proposed_by`: an assignment (an agent's follow-up) → `agent`; `you`; else (`plan`) `mros`. The ticket fails its signature: `unknown`, standing `changed-outside-mros` |
| `follow-ups-proposed` | origin `mros`: MROS's count of the follow-ups an agent proposed. Their titles are in each ticket's `ticket-created`, origin `agent` |
| `engine-notice` | its `reason` origin `mixed`: MROS's words, which may quote a title or reason an agent wrote |
| `approval-approved`, `approval-denied` | origin `you` (your decision, recorded by MROS); authorization `your-card` when the card verifies |
| `research-judged` | origin `judge`; verification `model-judgment`, its result the verdict (with none, why: `unavailable`, `refused`). Calibrated only when every judgment of its record and aspect names a calibration whose signed record verifies, with that calibration's accuracy; the inference aspect is never calibrated. A judgment or calibration that fails its signature, or is gone: uncalibrated, standing `changed-outside-mros` |
| `research-claim-reviewed` | origin `you`; verification `your-review`, with your verdict |
| `quality-recorded` | origin `mros`; verification `model-judgment` (the judge's holds it records) |
| `workspace-measured`, `harness-evaluation-recorded`, `taskbench-outcome` | origin `mros`, no verification: MROS's own measurement, or its record that a run ended. TaskBench's criteria, judged quality and decision are on its own record |
| `research-disagreement` | standing `contested` |
| `effect-uncertain` | standing `open`: MROS can't check whether it happened |
| `budget-refused` | origin `mros` (the gateway's metering) |

**Checks.** Each kind that records a deterministic check MROS ran has verification `mros-check`,
with its result, and `passed` as this table says. Only a check that passed is `verified`.

| Kind | Result | Passed when |
| --- | --- | --- |
| `checks-run`, `criteria-measured` | from its counts: `failed` if any failed; else `unavailable` if any couldn't run; else `passed`; `none` with no checks | `passed` |
| `judge-calibrated` (MROS's scoring of the judge's answers) | `passed` or `failed` | `passed` |
| `turn-verdict` | `usable` (replayable, nothing sensitive) or `unusable` | `usable` |
| `sweep-results` (a parser's validation) | `parsed` (values written, none refused or duplicated) or `refused some` | `parsed` |
| `refinement-outcome` | its `outcome` | `complete` |
| `credential-found` | `found` | never: a finding, what the scan checked failed it |
| `prediction-checked` (MROS's arithmetic) | `held`, `not held`, or `untested` (its run didn't finish) | `held` or `not held`: a scientific outcome, settled either way, never a failure |

**Revised 2026-11-07, before I1.1c's commit,** where checking the first draft against the code
found it wrong:
- a check's result is named per kind (the draft took a generic field, which gave a prediction its
  run's status and a count of checks as a result);
- `verified` takes only a check that passed, as the master plan §3 says;
- a judgment is calibrated only when a calibration that verifies held for it, never by its aspect
  alone;
- a status set by MROS's research plan is MROS's, not unknown;
- a signed row that fails its signature is `changed-outside-mros` (no longer `open`), and
  `uncertain` takes it;
- `workspace-measured`, `harness-evaluation-recorded` and `taskbench-outcome` are records, not
  checks;
- `follow-ups-proposed` holds a count, not titles;
- `reported` also takes an event whose fields hold an agent's words (a search MROS carried out for
  one), as the code did.

A doc-check test (`every_event_kind_the_code_writes_is_documented`) fails when the code writes a
kind this file lacks.

### Rows of the read model (added 2026-11-07, found by I1's gate)
I1.2 said each endpoint returns each row's facts. As built, only the event log, the tickets, a
ticket's history, effects and events, and Research Memory did. I1's gate (I1-R1) found the rest
without, and these rules now give them theirs. None makes an approval a verification, and no row
claims a check MROS didn't make: their verification is empty unless named.

| Row | Origin | Fields | Standing | Authorization |
| --- | --- | --- | --- | --- |
| A ticket's turn (`assignments`) | MROS's record of a turn it ran | | open while queued or running; changed outside MROS when its signature fails; else settled | the objective's card, where it verifies |
| A spend figure (each grouping, each place, the totals) | MROS's metering | `providerUsd`: the provider's own, where one reported it | open while a call is in flight, else settled | its card, where the row is one card's (a place, a card's total) and the card verifies |
| A runtime's reported spend | the agent's (its runtime's report) | `usd`: the agent's | settled | none |
| A Modal estimate | MROS's estimate | | open while its run is | its sweep's card, where it verifies |
| An experiment | an agent's, where its signed origin verifies; else MROS's for its own kinds (Harness², TaskBench); else yours | its title, hypothesis and interpretation: its author's | open while it runs; changed outside MROS when its agent origin fails | none |
| A run | MROS's (it ran it) | `metrics`: its code's, so its experiment's author's | open while it runs; changed outside MROS when a result row fails | its sweep's card, where it verifies |
| A sweep's result row | MROS's record of what the code printed, never vouched for as correct (R3's plan §5) | `value`: its code's, so its experiment's author's | settled, or changed outside MROS | its sweep's card, where it verifies |
| A sweep's shard | MROS's timing | | open while its run is | its sweep's card, where it verifies |
| A record citing an experiment | as Research Memory gives it | | as Research Memory gives it | none |
| A version's turns, chat turns, proposals and runs | MROS's | | open while a turn or run is; changed outside MROS when its signature fails | none |
| A version's quality record | MROS's (its categories) | `held`: the claim judge's | settled, or changed outside MROS | none |
| A version's adoption or rollback | yours | | settled, or changed outside MROS | its card, where it verifies |

An experiment's row isn't signed beyond an agent's origin, so "yours" and "MROS's" are read from
its kind. Tests: `every_row_of_every_i1_endpoint_carries_its_facts` (every row has its facts, and
the rules' values on the fixtures), the spend ledger's unit test, and the held-turns test.

## Announcements (I1.3)

The stream rings once with the newest `seq` after each write that commits events (`events`); a
page then reads the events after its own. So each entity a view shows must be announced by an
event kind written with it. A test (`every_entity_a_view_shows_is_announced`) checks that the code
writes each kind listed here.

| What a view shows | Announced by |
| --- | --- |
| a ticket and its status | `ticket-created`, `ticket-status` |
| a card and its decision | `approval-requested`, `approval-approved`, `approval-denied`, `approval-consumed` |
| a research record | `research-recorded` |
| a judgment of one | `research-judged` |
| your review of a claim | `research-claim-reviewed` |
| a disagreement | `research-disagreement` |
| a research plan's state | `research-plan-stopped`, `research-plan-ended`, `research-plan-continued` |
| a quality record | `quality-recorded` |
| a sweep's results | `sweep-results` |
| a run | `run-started`, `run-finished` |
| a harness version, its adoption or rollback | `harness-version-created`, `harness-baseline`, `harness-adopt`, `harness-rollback` |
| a stagnation proposal | `stagnation-detected`, `stagnation-dismissed` |
| spend | `budget-refused`; model calls themselves are not events (the spend view reads the ledger when a ring arrives) |

## Query

`GET /api/event-log?run=<id>&harness=<version id>&kind=<kind>&ticket=<id>&assignment=<id>&correlation=<id>&source=<source>&project=<id>&experiment=<id>&approval=<id>&objective=<root>&beforeSeq=<seq>&afterSeq=<seq>&limit=<n>`, at most 2,000 a page.
- **Newest first,** by `seq`; page back with `beforeSeq`, the last event's `seq`. Paging never
  skips or repeats an event (I1.1b).
- **Oldest first after `afterSeq`:** what a reconnecting view catches up on.
- **`objective`** takes the objective's tickets' events, and those correlated to it.
- **Each filter given uses its index;** filters not given cost nothing.
- **`before=<ms>`** still works for older callers, but it can skip events that share a
  millisecond. A ticket's events are also in `GET /api/tickets/{id}`.

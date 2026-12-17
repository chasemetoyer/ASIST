# Milestone 1.1 audit: what is proven, what is partial, what blocks autonomy

Scope: MROS after the hardening pass that followed the baseline commit `d273abc`.
Baseline findings (A1–E4) are in `baseline-findings.md`. "Proven" means an automated
test exercises it against the real binary, or it was verified on the rebuilt app; the
test names are in `tests/api.rs` and the unit tests are in `src/`.

Test totals: **21 unit tests, 10 end-to-end tests, 1 opt-in worker test, 4 UI tests,
all passing**. The end-to-end suite passed repeated consecutive runs with no stray
processes afterwards.

## 1. Proven to work

| Area | Behavior | Evidence |
| --- | --- | --- |
| Authorization | Every `/api` request needs the data directory's token (A1–A3). Missing or wrong token → 401. A query-string token is accepted only on `/api/events` and `/api/terminal`. The terminal websocket without a token → 401 | `every_api_request_needs_the_token_and_the_loopback_guard_holds` |
| Loopback guard | Foreign `Host` → 403; foreign `Origin` or `Sec-Fetch-Site: cross-site` on writes → 403 | same test |
| File permissions | `api-token` and `mros.db` are `0600` inside a `0700` data directory (E1) | same test; verified on the real store after migration |
| Secrets | Values are write-only over the API. Values printed by a run are redacted to `[redacted:KEY]` in the API and the event stream. The manifest records variable *names* only (E3, E4) | `secrets_are_write_only_and_redacted_from_logs` |
| Failed subprocesses | A non-zero exit is `failed` with its code, and a missing command is `failed` with exit 127. Partial output is kept | `failed_and_missing_commands_are_recorded_as_failed` |
| Concurrency | At most 2 local runs at once; further runs are `queued`, not mislabelled `running` (P2), and start only when a slot frees. **Also across a restart:** adopted runs take slots before re-queued runs. This was a defect in the first hardening commit, found in review; the test now fails with the fix reverted | `concurrent_runs_are_bounded_and_the_rest_queue`, `graceful_shutdown_leaves_runs_running_and_requeues_the_queue` |
| Cancellation | A queued run is cancelled without starting. A running run's whole process group is stopped (SIGTERM, then SIGKILL after 5 s) (S3, P3). A finished run cannot be cancelled again | `running_and_queued_runs_can_be_cancelled` |
| Crash recovery | After SIGKILL of MROS a run keeps running and logging. The restarted MROS adopts it (PID plus start-time identity, so a reused PID is never mistaken for it) and records its real exit code (P1) | `a_crashed_server_adopts_live_runs_and_keeps_their_full_logs` |
| Downtime | A run that ends while MROS is down is finished from its `exit-code` file at the next start | `runs_that_end_while_the_server_is_down_are_finished_from_their_exit_code` |
| Graceful shutdown | SIGTERM leaves runs running. At restart, running runs are adopted and queued runs re-queued; all complete with no `failed`/`interrupted` | `graceful_shutdown_leaves_runs_running_and_requeues_the_queue` |
| Agent turns | A streaming turn can be cancelled (agent process group stopped). A crash mid-turn leaves the message `interrupted` with its partial text. One turn per chat; a failed start releases the chat (fixed defect) | `agent_turns_can_be_cancelled_and_are_marked_interrupted_by_a_crash` |
| Provenance | Each run records `HEAD`, branch, dirty flag, a `source.patch` of uncommitted changes (SHA-256), untracked files (SHA-256), config, seed, injected variable names, OS/arch and tool versions (R1–R3). Metrics come from the code that actually ran | `run_records_identify_code_config_and_environment_and_are_never_rewritten` |
| Retention | `manifest.json` and `result.json` are write-once. The store's final status is written once (`a_finished_run_is_never_rewritten`). A later run never changes an earlier run's files. The log's SHA-256 is recorded (R4). Deleting a project archives it and keeps every record (R5) | same test; unit tests in `store.rs`, `runs.rs` |
| Migration | The milestone-1 store gains 8 columns in place. A snapshot of the user's real store migrated with all 1/2/11/3 project/chat/message/experiment records. An inspection of the migrated database confirmed the full schema | `columns_added_later_migrate_an_existing_database`; snapshot check |
| Live provider | One real Codex turn completed through MROS in milestone 1 | milestone 1's parity checklist (removed on 2026-12-16) |
| Rebuild | The release bundle is assembled beside the old one and swapped by rename. A running instance survived the swap in a controlled test. The rebuilt app runs on the user's real store (401 without token, data intact). The desktop page authenticates with the injected token | verified 2026-11-02 |
| OpenResearch untouched | `/Applications/OpenResearch.app` passes `codesign --verify --deep --strict`. Its store and settings changed only after the user launched OpenResearch themselves (parent launchd, 17:13:38). No `orx` process was started by this work | verified 2026-11-02 |

### Harness² worker (added after the hardening commit)

| Behavior | Evidence |
| --- | --- |
| The Colima VM has no host mounts (no `/Users`, no `~/.ssh`) and no SSH agent. The user's Docker context is unchanged | inspected inside the VM |
| The demo container runs with network none, no mounts or env, non-root, caps dropped, read-only root, CPU/memory/PID limits | `worker.json` of every run; opt-in e2e test |
| MROS launches the demo, monitors it as a normal run, copies the genuine artifacts, and scores them with its own evaluator | `harness2_demo_runs_on_the_worker_and_is_scored_by_mros` (opt-in), `a_real_demo_output_is_scored_independently` |
| The same works from the desktop app (Finder-style launch, `PATH` from the login shell), including starting and stopping the worker | throwaway `open -n` instance, 2026-11-02 |
| Cancelling a demo removes its container and volume; completed runs leave none either. Fixed: cleanup previously leaked one anonymous volume per run | verified from the app (container label `mros.run=<id>`) |
| Results are labeled deterministic and not model-backed; no improvement is claimed for MROS agents | `docs/integrations/harness2.md` |

## 2. Partially tested

| Item | What is and is not covered |
| --- | --- |
| Desktop window chrome | Window, title-hidden titlebar, traffic-light inset and vibrancy are implemented. Visual confirmation needs the Screen Recording and Accessibility permissions, which are not granted |
| Terminal | PTY relay and resize parsing are unit-tested. An end-to-end websocket session is not |
| UI | Type-checked and 4 unit tests (routing, pane URLs, lineage layout, time). There is no automated browser test of the new Stop buttons or the provenance panel |
| CLI agent adapters | Codex: one live turn. Claude Code and OpenCode: argument shapes untested live. Cancel and process-group handling are tested with the Echo harness only |
| Redaction | Exact-match only, for values ≥ 8 characters. Encoded or transformed secrets (base64, split across lines) are not caught |
| Exit of the user's MROS window | Three times, a window MROS work had opened later exited, with no crash report. Two controlled tests showed the bundle swap does not kill a running instance. Resolved: you have been closing it yourself (you said so on 2026-11-03), and closing the window quits MROS by design |
| Harness² evaluation | It re-scores the same tasks the selector used, with no held-out task, so a correct adopted harness is expected by construction |
| Adoption of very long runs | Tested with 3 s jobs. Hours-long jobs rely on the same mechanism but were not exercised |

## 3. Implemented vs planned protections

| Baseline | Status |
| --- | --- |
| A1–A3 no authentication | **Fixed**: token on every `/api` request |
| A4 no Content-Security-Policy | Planned |
| S1 no sandbox or resource limits for runs and agents | **Planned.** Runs and agents still execute with the user's full privileges and network access |
| S2 every secret goes to every subprocess | **Planned** (per-experiment variable scoping). Names are now recorded per run |
| S3 orphaned grandchildren | **Fixed**: process groups for runs and agent turns |
| S4 agents edit the project checkout directly | **Planned** (per-chat worktrees) |
| P1 runs lost on crash | **Fixed**: detached runs with adoption and exit-code files |
| P2 queued shown as running | **Fixed** |
| P3 no cancel | **Fixed** for runs and agent turns |
| P4 no turn resume | Planned |
| P5 PATH import could hang | **Fixed**: 3 s timeout |
| R1–R4 provenance gaps | **Fixed**: manifest, patch, untracked hashes, versions, log hash, write-once results |
| R5 hard delete | **Fixed**: archive |
| E1 database permissions | **Fixed**: `0600` |
| E2 plaintext, not in Keychain | Planned |
| E3 values never returned | Implemented (unchanged) |
| E4 secrets in logs and transcripts | **Fixed** at the API boundary. Raw `output.log` on disk still contains what the job printed; it sits in the owner-only data dir next to the store that holds the values |

## 4. Data storage and recovery (as implemented)

```
~/Library/Application Support/MROS/     0700
  mros.db (+ -wal, -shm)                 0600  SQLite, WAL; schema only grows
  api-token                              0600  required on /api
  backups/                               0700  snapshot taken before this migration
  runs/<run-id>/
    manifest.json      write-once  what ran (source, patch hash, config, seed, env names, versions)
    source.patch       write-once  uncommitted changes at launch (if any)
    output.log         append-only job stdout+stderr, MROS header and footer lines
    exit-code          written by the job's wrapper shell, even if MROS is down
    result.json        write-once  final status, exit code, metrics, log SHA-256
  run-logs/                              milestone-1 logs (still referenced by old runs)
  artifacts/<project-id>/                $MROS_ARTIFACTS_DIR for runs
  projects/<slug>/                       Git repositories of projects created without a path
```

Recovery at startup: `queued` → re-queued; `running` with the same PID and start
time → adopted; `running` but gone → finished from `exit-code` (or `interrupted` if
none); streaming messages → `interrupted`.

## 5. Must be addressed before autonomous operation

1. **Sandboxing (S1).** Run experiments and agents under an OS sandbox
   (`sandbox-exec` profile or a container/VM worker) with filesystem, network, CPU,
   memory and wall-clock limits. Today an agent or experiment can do anything the user can.
2. **Secret scoping (S2, E2).** Inject only the variables an experiment declares, and
   move values into the macOS Keychain.
3. **Worktrees (S4).** Give each agent chat its own Git worktree, and snapshot code
   into an immutable archive per run, so concurrent edits cannot change a running job.
4. **Approval gates.** Require explicit user approval for spend (cloud backends,
   paid model APIs), pushes and publication. None of these paths exist yet; they must
   be gated before they do.
5. **Budgets and timeouts.** Per-run and per-task wall-clock and cost ceilings; runs
   currently have none.
6. **Durable task queue.** Agent turns are still in-process. Multi-stage autonomous
   tasks (DeepSeek-style tickets) need the same adopt-or-finish recovery that runs now have.
7. **Audit log.** An append-only record of every state-changing API call and agent action.

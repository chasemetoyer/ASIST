# DeepSeek Superagent — what MROS takes from it

**Status:**
- MROS builds its own orchestration engine (milestone S1, `docs/ROADMAP.md`) from the prototype's mechanisms.
- No prototype code runs in MROS. DeepSeek's models, its harness and its host are never required.
- DeepSeek Harness could become one more optional runtime adapter later, beside Codex, Claude Code and OpenCode (S2).

This replaces the earlier plan to wrap the prototype (`agents/superagent.rs`). After the study below, the prototype turned out to be bound to DeepSeek Harness and to one GitHub repository. Wrapping it would make both mandatory, which the directive rules out.

## What the prototype is
- **Source:** `~/Desktop/dsh-superagent-prototype` (MIT), commit `6337fc8`, studied on 2026-11-03.
- **Its README** calls it a "research prototype for reference only, not an official DeepSeek product".
- **Its job:** a proactive coding agent for one GitHub repository, packaged as a bundle for DeepSeek Harness. It listens to GitHub, and optionally to Feishu.
- **Its docs:** principle (000), domain (001), authorization (002), execution (003), prompts (004), panel (005), deployment (006), architecture (007) and cookbook (008).
- **Domain model** (`src/core/model.ts`): Trigger and TriggerDisposition, Thread, Evaluation, Decision, Mandate, Ticket and Assignment, and Reports (progress, waiting, ready, blocked, failed, dropped).
- **Executor:** one port (`src/core/ports.ts`), implemented once, by `DshExecutor`.
- **Persistence:** SQLite (WAL, `synchronous=FULL`). Records are JSON with generated columns, and each command runs in one savepoint. An effects table is written in the same transaction and delivered after commit (`src/app/effects.ts`).
- **Recovery:** `resume()` interrupts running assignments and restarts them with the note "Do not repeat an already completed external operation". Unread inputs are queued again.
- **Scheduling:** a pass every 2 seconds, per-kind effect limits, and worker slots (1–16, default 3, one kept for a person's message). No priorities, dependencies or timers.
- **Authorization** decides only who may start work: allow-lists, an admission table, and accept modes (off, observe, auto). No per-action approval and no cost tracking. Workers run with full access.

## What MROS takes, and where it departs

| Prototype | MROS | Departure and why |
| --- | --- | --- |
| Trigger, idempotent intake with content-hash ids | `triggers`, the same | MROS's own sources: objectives, finished runs, approval decisions, timers, added files, resolved dependencies. GitHub events are off by policy |
| Evaluation and Decision (a model call, 120 s) | Deterministic policy rules, plus your approval of each mandate | No model call decides admission, so intake costs nothing and you stay in control |
| Mandate (immutable, with a policy version) | `mandates`, signed, granted through a `ticket-mandate` approval | Adds limits: money, wall clock, assignments, depth, workers, allowed effects, expiry |
| Thread and follow-ups | `subscriptions` | — |
| Ticket and Assignment, stages computed from history | The same | Adds priorities, dependencies and completion checks run by MROS |
| The engine owns every write; one savepoint per command; effects delivered after commit | The same, with one SQLite transaction per command for status, events and effects | Effects also cover approvals and runs |
| `resume()` with the recovery note | The same note, plus adopting live processes and resuming runtime sessions | Agents act externally only through MROS effects, so a resumed turn can't repeat one |
| Retries for 408, 429 and 5xx, kept in memory | Retry state persisted on the ticket | Survives restarts |
| Worker slots, one kept for a person | Engine slots (default 2) | Chats use no engine slot at all |
| Workers with full access, limited by command allow-lists | MROS's macOS sandbox, an egress proxy, per-assignment tokens | Command restrictions aren't an OS boundary (directive) |
| One executor | A `Runtime` trait with negotiated capabilities | Codex, Claude Code and OpenCode adapters, and a scripted test runtime |
| A pass every 2 seconds | Event-driven: the dispatcher sleeps until something happens or the next timer is due | A dormant ticket costs nothing |

## What MROS doesn't take
- The DeepSeek Harness coupling: its bundle format, executor and host.
- The GitHub and Feishu event sources.
- Full-access workers.

## The question the study left open
The prototype assumes long-lived sessions that can be steered. MROS's adapters ran one-shot CLI turns. The installed CLIs (2026-11-03) all resume a session by id and stream structured events:
- Codex 0.164: `codex exec --json` and `exec resume`.
- Claude Code 2.1.316: `claude -p --output-format stream-json`, `--resume` and `--session-id`.
- OpenCode 2.2.5: `opencode run --format json` and `--session`.

An assignment is therefore a sequence of resumable turns. Whether each runtime resumes after a kill mid-turn, under MROS's isolation, is probed in S2 and recorded in `docs/SUPERAGENT-ADAPTERS.md`.

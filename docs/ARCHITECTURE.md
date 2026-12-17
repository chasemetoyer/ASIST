# MROS architecture

One Rust binary (`mros`): the desktop app (Tao/Wry, WebKit), the API server, the CLI, and
the embedded React UI. State lives in one data directory (`MROS_DATA_DIR`, by default
`~/Library/Application Support/MROS`): `mros.db` (SQLite, WAL), run directories, project
repositories, and an exclusive lock so only one instance uses it.

```
 UI (React, ui/src) ──HTTP + SSE──▶ API (axum, src/api.rs, src/server.rs) ──▶ store (src/store.rs, SQLite)
                                         │                                    │
                                         ├─ secrets (src/secrets.rs, Keychain)  ├─ events (append-only)
                                         ├─ approvals + integrity (signed)     └─ ledger (model_calls)
                                         ├─ runs (src/runs.rs) ──▶ job scripts ──▶ Colima worker containers
                                         ├─ agents (src/agents.rs) ──▶ codex / claude / opencode CLIs (chat turns)
                                         ├─ engine (src/engine/) ──▶ runtimes (src/runtimes/) ──▶ assignment processes
                                         └─ gateway (src/gateway.rs, 127.0.0.1) ◀── worker relay ◀── containers
```

## Subsystems and their interfaces

| Subsystem | Module | Interface |
| --- | --- | --- |
| Store | `store.rs` | Tables are created in one `SCHEMA` and grow only through `ADDED_COLUMNS`. Status changes are guarded `UPDATE … WHERE status = …`. Events are written by the store methods that make each change |
| Secrets | `secrets.rs` | One Keychain item per data directory, holding a JSON blob; values are never listed. The file backend exists for tests only |
| Integrity | `integrity.rs` | HMAC-SHA256 with a key in the Keychain over approvals, per-experiment and per-agent variable lists, and endpoint overrides. Revocations and uses are recorded in the Keychain |
| Approvals | `approvals.rs` | A canonical subject hash. Single use (`consume`), with a 24 h pending TTL. Approving needs the window's presence secret |
| Gateway | `gateway.rs` | OpenAI-compatible `/v1` on loopback. Grants are per run and per role, held in memory, each with a budget share. It meters every call into `model_calls`, refuses over-share calls, and stops a starved refinement sweep (`refine::on_budget_refusal`) |
| Providers | `providers.rs` | The Meta, Baseten and Modal catalogs, free checks, and the paid tool-call test |
| Continuation | `engine/continuation.rs`, `engine/r3_plan.rs` | R3.6: a research objective continued into R3 under a `research-continuation` card, once. I1.1a: its expiry renewable at a `research-continuation-renewal` card, only while R3's plan is stopped. A signed record folded into the mandate where it is read, after its extensions: its card pays, and R3's plan, team, limits, expiry, effects, project and judge hold. R3's stages and their pinned instructions are `r3_plan.rs`'s, and so is the machine that runs them after the plan's `continued` step (R3.7a: evidence repair, in waves by premise depth, then re-citation; R3.7b: the implementation, its code review, and the pilot card MROS asks; R3.7c: the design's revision checked against the pilot, its review, your design approval card and the confirmatory sweep; R3.7d: MROS's result, the analysis, the decision and its obstacle, a repair and rerun, the write-up, and R2's re-check at the end) |
| Sweeps | `sweep.rs` | R3.4: an agent's experiment swept on Modal under a `modal-sweep` card. It covers the card's shards, spec and ceiling, its start from the commit's files, and the signed results parsed only from MROS's logs |
| Runs | `runs.rs` | Manifest, then queue, then a process group under `/bin/sh`. Cancel sends SIGTERM, then SIGKILL after a grace (30 s for Colima). Wall-clock limits apply. At the end: the result is written once, grants are revoked, Colima leftovers are removed, and refinement events are imported |
| Agents | `agents.rs` | One CLI process per chat turn. History is replayed in the prompt. A profile's chat runs its pinned harness version in a sealed OpenCode session inside MROS's sandbox, metered through the gateway (`serve` plus `run --server`; S2.4). A chat without a profile runs your own agent CLI as you |
| Agent profiles | `profiles.rs` | Profiles, baselines, adoption and rollback under approval, pinning, signed turn records, and metered turns through the gateway (`docs/HARNESS-REGISTRY.md` § H3) |
| Improvement service | `improve.rs` | Signed improvement requests; a `Benchmark` trait, which JobBench implements in `refine.rs`; each run under its own approval; the editable check; and the handoff to H3's adoption (`docs/HARNESS-REGISTRY.md` § H4) |
| Harness rendering | `harness_render.rs` | Harness²'s `compose_agent_body` and `render_opencode_tree`, ported and checked byte for byte, into an OpenCode 2 session folder |
| Harness² demo | `harness2.rs` | The deterministic demo on Colima, scored by MROS |
| Model-backed Harness² | `harness2_model.rs` | Refinement config, task split, estimate from measured per-task costs, shares with headroom, preconditions, and the approval subject |
| Measured rollout | `measure.rs` | One rollout plus judging. Its per-task executor costs feed the estimate. Holds the worker image identity (tag with the build-file hash, content digest) |
| Refinement run | `refine.rs` | Launch with four grants, outcome, results, and the job-event import. When a run ends, its harnesses go to the registry |
| Engine (S1) | `engine/` | Durable, authorized work (`docs/integrations/deepseek-superagent.md`). Triggers recorded once; mandates you approve (`ticket-mandate`); tickets with priorities, dependencies and completion checks MROS runs; assignments; subscriptions; and an outbox of effects. Each command is one `Store::write` transaction for its status, events and effects. The dispatcher (`dispatch.rs`) starts work and delivers effects when notified or when the next effect falls due, and otherwise sleeps. Assignments are supervised like runs (`supervise.rs`: process group, pid and exit files, adoption). Recovery (`engine::recover`) finishes grants, adopts or finishes assignments, and marks effects it cannot check as uncertain. Authority rows are signed |
| Runtimes (S1) | `runtimes/` | The neutral contract: `Runtime` (detect, validate, prepare, its sandbox rules and egress hosts, parse events, final report) with declared `Capabilities`. A runtime is not a model. S1 has only the scripted test runtime, in debug builds with `MROS_TEST_RUNTIMES=1`; Codex, Claude Code and OpenCode come in S2 |
| Sandbox (S2.1) | `sandbox.rs` | Each assignment's macOS Seatbelt profile, run with `sandbox-exec` around the runtime (and inherited by the agent's commands). From `(allow default)`, it denies by family: reads under `/Users`, `/Volumes`, the shared temp folders and MROS's folder; writes everywhere; then allows the workspace, a private home and temp folder, the assignment folder read-only, and the runtime's own paths. Secrets, runtime configuration, instruction files and a workspace's git configuration are denied again last. Other processes, launchd jobs, and the system services that act outside the sandbox (LaunchServices, Apple Events, the clipboard, preferences, the Keychain unless needed) are denied. Network: listed loopback ports only. Every deny is tagged with the assignment. The probes behind each rule: `docs/SUPERAGENT-ADAPTERS.md` |
| Workspaces (S2.2) | `workspaces.rs` | A ticket of a project works in its own `--no-hardlinks` Git clone on `mros/<ticket>`, from the project's last commit or, for a follow-up, its parent's branch; without a project, a scratch folder. The project's runtime configuration and instruction files stay on the branch but out of the working tree (a sparse checkout), listed with hashes in the workspace's record, kept beside it out of the agent's reach. MROS's own git runs with git's configuration, hooks and monitor off. A ticket's branch reaches your project only when you fetch it (never forced, never merged), with what on it would configure or run something flagged |
| Agent API (S2.5) | `agent_api.rs` | A loopback listener serving only `/agent/v1`, on a port kept across starts. Per-assignment tokens derived from MROS's key, armed at launch and on adoption, disarmed at the end, redacted. Answers only for its assignment's project and pinned skills |
| `orx` (S2.5) | `orx.rs` | MROS's own `orx`: the binary started under that name, from a link first on each assignment's PATH. One table of every command the ORX skills use, each supported, planned or not in MROS |
| Literature (S3.4) | `literature.rs` | `orx discover` and `orx paper`, answered by MROS: the services an objective may tick and the hosts each reaches, a client of its own that follows no redirect and caps sizes, checked paper ids, results normalized and headed as untrusted. `engine::agent` checks and records each query (its text) where it is counted against the mandate's limit |
| trackio, local (S3.5) | `trackio.rs`, `tools/trackio/requirements.lock` | MROS's own install of trackio (a virtual environment in `<data>/tools/trackio` from the pinned, hash-checked lock), its store in `<data>/trackio`, the sandboxed mirror of finished runs' metrics, and the on-demand dashboard (sandboxed, 127.0.0.1 only, stopped when idle or with MROS) the run view embeds |
| Agent experiments (S3.4) | `agent_experiments.rs`, `engine/agent.rs` | Experiments an agent makes through `orx`: a branch `orx/<slug>` in its ticket's workspace and a signed origin. Their runs run only in MROS's sandbox, without network, from a copy of the branch's last commit (`runs` sends them there, whoever starts them), writing under `<data>/engine/run-outputs/<ticket>/<run>/`, which the ticket's assignments can read. `engine::agent` checks each `orx` request that changes something in the transaction that records it, and turns runs, cancels and follow-ups into effects keyed by their normalized arguments |
| Skill catalog (S2.6, S3.7) | `skills.rs`, `profiles.rs` | OpenResearch's skills imported read-only into signed, content-addressed packages and snapshots; `skill-equip` and the mechanical check that lets such a version be adopted as not evaluated; each profile's role selects skills, which its baseline starts with after an import and its panel equips |
| Egress proxy (S2.1) | `egress.rs` | One HTTP CONNECT proxy per assignment on loopback, the sandbox's only way out. A host allow-list per assignment; refuses plain HTTP, addresses, unlisted hosts or ports, and names resolving to local addresses. Records host, port and bytes, never content (`egress`, `egress-refused` events). Its port is kept in the assignment folder, so an adopted runtime gets it back after a restart |
| Harness registry | `harness_registry.rs` | Immutable versions in MROS's format (`mros-harness/1`), content-addressed blobs (`harness-blobs/`), signed origins, statuses and evaluations, the OpenCode tree adapters, and the in-memory import of a run's archives (`docs/HARNESS-REGISTRY.md`) |

## The worker (Colima, `--mount none`, 4 CPUs, 8 GiB)

Every model-backed container:
- runs as user 10001 with no capabilities and a read-only root;
- sits on a per-run `--internal` network whose only exit is a relay to the gateway;
- carries only its own role's token.

The image `mros-harness2-model:<harness2 commit>-<build-file hash>` moves every task's grading material to `/opt/mros/withheld`.

A refinement run is a host script (`workers/harness2-model/run-refine.sh`) and a driver (`refine.py`), with `worker_common.py`'s checks in front of it:

1. **Mask check.**
2. **Improver's container.** Harness²'s unchanged `run_sweep`, with `JobBenchAdapter._run_runner` delegated: each rollout is a request file. The host script passes only `r<number>` ids, as tars, and never unpacks on the Mac.
3. **Sweep rollouts.** One container each.
4. **Adoption.** No network.
5. **Held-out rollouts.** One container each.
6. **Judging.** The grading material, the judge's token only, and neutral labels.

Details: `docs/integrations/harness2.md`.

## Status and what's next (see `docs/ROADMAP.md`)
- **Built:** S1–S3 (the engine, the Codex, Claude Code and OpenCode adapters, `orx`, long-lived objectives, local trackio), H1–H4 (Harness²), and R1–R3 offline. Each phase's status, live checks included, is in ROADMAP. R1, R2 and R3 are not complete.
- **Now:** I1, Unified Observability (`docs/I1-PLAN.md`), started before R3 passes by your decision of 2026-11-06, with R3 paused.
- **Then:** U1 in Design A (`docs/U1-PLAN.md`), and R3's return as the end-to-end test (`docs/I1-U1-MASTER-PLAN.md` §11).

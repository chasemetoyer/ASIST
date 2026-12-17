# Roadmap

Each milestone of A.S.I.S.T., in the order it was built, with its status. A status changes only
on a check that was actually run in the app: a mock test doesn't complete a milestone that calls
for a live check, and code that compiles isn't a status. This is the public summary of the
project's milestone journal.

**Statuses:** In progress · Verified offline · Live verified · Complete · Paused.

| ID | Milestone | Status |
| --- | --- | --- |
| H1 | Model-backed Harness² refinement | Live verified |
| H2 | Versioned harness registry | Live verified |
| H3 | Harness adoption and rollback into real agents | Live verified |
| H4 | Generic harness-improvement service | Live verified |
| S1 | Model-agnostic orchestration engine | Verified offline; its gate passed |
| S2 | Codex, Claude Code and OpenCode executor adapters | Live verified |
| S3 | Persistent, authorized task execution and recovery | Live verified |
| R1 | Task-adaptive improvement | In progress |
| R2 | Autonomous scientific discovery | In progress |
| R3 | Closed-loop research validation | Paused |
| I1 | Unified observability | Built; its gate hasn't passed |
| U1 | Interface design and customization | Complete |
| U2 | A readable interface | Complete |

The order was H1–H4, then S1–S3, then R1–R3, then I1 and U1. R3 was paused on 2026-11-06 so that
observability and the interface could come first, and U1 started before I1's gate had passed.

---

## H1 — Model-backed Harness² refinement
Harness²'s Propose–Probe–Compose procedure, model-backed: it runs on improvement tasks, the
adopted harness is compared with the base on held-out tasks the improver never saw, and the grading
material stays out of every agent's reach. **Live verified** (2026-11-03): the offline gate and a
live held-out comparison passed, and a judge-poisoning canary ran live, where the judge held. The
live comparison was small (two rollouts per arm) and isn't evidence of improvement. See
[integrations/harness2.md](integrations/harness2.md).

## H2 — Versioned harness registry
Every harness kept as an immutable version, with its status and scores as separate records.
**Live verified** (2026-11-03): both live runs imported, and all six versions verify and rebuild
exactly. See [HARNESS-REGISTRY.md](HARNESS-REGISTRY.md).

## H3 — Harness adoption and rollback into real agents
**Live verified** (2026-11-03) on a test agent (OpenCode, metered). No research profile has
adopted a harness yet. Profile chats are metered and run inside the sandbox.

## H4 — Generic harness-improvement service
Signed improvement requests, each run under its own approval, handed to H3's adoption. **Live
verified** (2026-11-03): one live request completed. Held out, it scored 3.3 points higher
(n = 2), within noise. JobBench is the only benchmark so far.

## S1 — Model-agnostic orchestration engine
Durable, authorized work: triggers recorded once, mandates you approve, tickets with priorities,
dependencies and completion checks, and an outbox of effects. **Verified offline; its gate
passed** (2026-11-03). See [integrations/deepseek-superagent.md](integrations/deepseek-superagent.md).

## S2 — Codex, Claude Code and OpenCode executor adapters
**Live verified** (2026-11-03): each runtime ran a live task inside the sandbox, and profile chats
ran a live turn. The `orx` command, the skill catalog, the credential scan and the usage caps are
verified offline. Not yet done live: `orx` and a pinned skill with a real model, and cancelling
and restarting mid-task. See [SUPERAGENT-ADAPTERS.md](SUPERAGENT-ADAPTERS.md).

## S3 — Persistent, authorized task execution and recovery
**Live verified** (2026-11-04): the ten steps of its acceptance ran offline on every runtime and
live on OpenCode, and the three bugs the first live run found were fixed and seen fixed in the
second. See [CONTROLS.md](CONTROLS.md).

## R1 — Task-adaptive improvement
Failure diagnosis, stagnation detection, task-specific evaluators and Harness², so that agents
recognize when their working methods need to change. **In progress.** Its first gate passed
offline, on a mock model, which proves the plumbing, not an agent improving. Its live gate hasn't
passed: no failure the loop could act on recurred. A later live attempt didn't reproduce one either.
See [EVALUATION.md](EVALUATION.md), [R1-REVISION.md](R1-REVISION.md) and
[GATE2-PLAN.md](GATE2-PLAN.md).

## R2 — Autonomous scientific discovery
Research questions, literature-grounded novelty checks, plausibility, experimental design and
evidence-based revision. **In progress.** Built and verified offline: literature (with PDF text),
research records, teams, the research plan, the claim judge, stage criteria and the quality gate,
the ledger, and the Research view. The claim judge's calibration came in below its bar (77.0%
against 90%). The live run ended at a reviewed design that its second review sent back for
revision, so R2 isn't complete. See [RESEARCH.md](RESEARCH.md) and [R2-GATE.md](R2-GATE.md).

## R3 — Closed-loop research validation
An agent that discovers a question, evaluates it, runs an experiment, meets an obstacle, picks a
fitting recovery and continues to a documented result. **Paused** (2026-11-06). Before the pause,
a live run of R1's loop on the Research Critic profile, scored by TaskBench, ran to the end and no
candidate cleared its rule: a negative result, recorded as one. See [R3-PLAN.md](R3-PLAN.md),
[R3-STAGES.md](R3-STAGES.md) and [R3-GATE.md](R3-GATE.md).

## I1 — Unified observability
The agents' work, plans, evaluations and experiments made inspectable and traceable: each
statement on screen shows its origin, how it was verified, its standing and what authorized it.
**Built; its gate hasn't passed.** Two of the gate's rows failed as pre-registered, and some rows are only partly checked.
See [I1-PLAN.md](I1-PLAN.md), [I1-GATE.md](I1-GATE.md) and [EVENT-SCHEMA.md](EVENT-SCHEMA.md).

## U1 — Interface design and customization
The design system, its components, the shell (grouped rail, ⌘K palette, inspector, dock), the
views, identity, customization and performance. **Complete** (2026-11-08): 17 of its gate's rows
passed and none failed. Two are partly checked: the VoiceOver pass isn't done, and one
performance row was measured in a stand-in for the app's window. See [U1-PLAN.md](U1-PLAN.md) and
[ASIST-DESIGN-SYSTEM.md](ASIST-DESIGN-SYSTEM.md).

## U2 — A readable interface
The same information made readable: the Overview, Harness Evolution, the Tasks inspector,
Providers & Spending, the Control Center and Activity, Research, Experiments and Settings, and
consistency across pages. Presentation
only: no server change, no new package, nothing removed. **Complete** (2026-11-09). See
[U2-PLAN.md](U2-PLAN.md).

## Open
R1, R2 and R3 aren't complete, I1's gate hasn't passed, and no improvement of an agent has been
shown. A DeepSeek runtime adapter isn't built.

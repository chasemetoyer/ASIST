# A.S.I.S.T.'s documentation

## How to read these documents

Most of them were written during development as plans, decisions and audits addressed to the
maintainer. "You" in them is the maintainer, and "your store" or "your app" is the maintainer's
own data folder and build. A plan was written before its code, and a gate's checks were
registered before their results. Code comments cite the plan and section that decided a behavior.

Part of the development record isn't in this repository: the full milestone journal (summarized
in [ROADMAP.md](ROADMAP.md)), the plans and gate results nothing in the code cites
(`AFTER-U1.md`, `I1-GATE-RESULTS.md`, `R1-9B-PLAN.md`, `R2-LIVE-PLAN.md`, `R2-PLAN.md`,
`U1-4-NOTHING-LOST.md`, `U1-GATE-RESULTS.md`, `U2-8-GATE.md`), and the screenshot folders
`u1-4-journeys/`, `u1-reference/` and `u2-gate/`. A reference to one of them points to that
private record.

## Start here

| Document | What it covers |
| --- | --- |
| [ARCHITECTURE.md](ARCHITECTURE.md) | The binary, the store, and each subsystem with its interface |
| [CONTROLS.md](CONTROLS.md) | Every limit on autonomous work, how it's enforced, and its tests |
| [ROADMAP.md](ROADMAP.md) | Each milestone and its status |

## The engine and its agents

| Document | What it covers |
| --- | --- |
| [SUPERAGENT-ADAPTERS.md](SUPERAGENT-ADAPTERS.md) | What Codex, Claude Code and OpenCode do, as probed |
| [EVENT-SCHEMA.md](EVENT-SCHEMA.md) | The append-only event log |
| [integrations/providers.md](integrations/providers.md) | Model providers, spending, approvals and the metering gateway |
| [integrations/orx-commands.md](integrations/orx-commands.md) | The `orx` commands A.S.I.S.T. answers for OpenResearch's agent skills |
| [integrations/deepseek-superagent.md](integrations/deepseek-superagent.md) | What the engine took from the DeepSeek Superagent prototype (no code) |
| [audit/](audit/) | Baseline findings and the milestone audits |

## Research, evaluation and harness improvement

| Document | What it covers |
| --- | --- |
| [RESEARCH.md](RESEARCH.md) | Literature, research records, the claim judge, research plans |
| [EVALUATION.md](EVALUATION.md) | The isolated evaluation environment that replays agent turns |
| [HARNESS-REGISTRY.md](HARNESS-REGISTRY.md) | Harness versions, adoption, rollback and the improvement service |
| [integrations/harness2.md](integrations/harness2.md) | The Harness² integration, from its deterministic demo to refinement runs |
| [R1-REVISION.md](R1-REVISION.md), [GATE2-PLAN.md](GATE2-PLAN.md) | R1's revision and its live gate |
| [R2-GATE.md](R2-GATE.md) | R2's offline gate |
| [R3-PLAN.md](R3-PLAN.md), [R3-STAGES.md](R3-STAGES.md), [R3-GATE.md](R3-GATE.md) | R3's plan, stages and gate |
| [I1-PLAN.md](I1-PLAN.md), [I1-GATE.md](I1-GATE.md) | Observability and its gate |

## The interface

| Document | What it covers |
| --- | --- |
| [ASIST-DESIGN-SYSTEM.md](ASIST-DESIGN-SYSTEM.md) | The design system: identity, color, type, components |
| [U1-INVENTORY.md](U1-INVENTORY.md) | Every feature of the interface and where it lives |
| [I1-U1-MASTER-PLAN.md](I1-U1-MASTER-PLAN.md), [U1-PLAN.md](U1-PLAN.md), [U2-PLAN.md](U2-PLAN.md) | The interface milestones' plans |
| `U1-1` to `U1-8`, `U2-1` to `U2-7` | Each step's rules, written before its code |

## Tests

| Document | What it covers |
| --- | --- |
| [TEST-MATRIX.md](TEST-MATRIX.md) | Every test and what it proves |
| [I1-U1-TEST-MATRIX.md](I1-U1-TEST-MATRIX.md) | The checks registered for I1 and U1 |

## Provenance

| Document | What it covers |
| --- | --- |
| [reuse-ledger.md](reuse-ledger.md) | Everything taken from other projects, and how |

# Notes for coding agents

You're working on A.S.I.S.T., a local-first macOS lab for AI research agents. One Rust binary,
`mros`, is the desktop app, the loopback API server and the CLI, and it embeds a React UI.
A.S.I.S.T. is the public name; MROS is the engine's internal name, kept in the binary, the data
paths, the API routes, the environment variables and the event kinds.

## Where things are

- `src/`: the Rust engine. `main.rs` (CLI and app), `server.rs` and `api.rs` (the API),
  `store.rs` (SQLite), `engine/` (objectives, tickets, dispatch, recovery), `runtimes/` (Codex,
  Claude Code, OpenCode), `sandbox.rs`, `gateway.rs` (metered model calls), `approvals.rs`,
  `integrity.rs` and `secrets.rs`.
- `ui/`: React, Vite and Tailwind. Pages in `ui/src/pages`, views in `ui/src/views`, shared
  components in `ui/components`; unit tests in `ui/tests`, WebKit tests in `ui/e2e`.
- `tests/`: end-to-end tests that start the real binary (`api.rs`, `engine.rs`).
- `workers/`: the Linux worker images and scripts for Colima (Harness², evaluation, Modal).
- `docs/`: start with [docs/README.md](docs/README.md) and [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md).

## Commands

```sh
(cd ui && npm ci && npm run build)        # the UI the binary serves
cargo test                                # see CONTRIBUTING.md for the three tests that need Colima
(cd ui && npm run typecheck && npm test)
./scripts/build-macos-app.sh              # dist/MROS.app
```

## Rules

- Report only what you ran and saw. Never invent a test, benchmark or compatibility result, and
  never call unfinished work done.
- Never read, print or commit a secret. In tests, build fake secret values at run time so no
  secret-shaped literal sits in the source, and scan with gitleaks before committing, judged by
  its own exit code.
- Never print process listings with full command lines (`ps aux`, `pgrep -fl`): environments and
  URLs in them can hold tokens. Find processes by id.
- Tests use temporary data folders and the test-only secret file. Never touch
  `~/Library/Application Support/MROS`, which holds the user's real store.
- Nothing may let an agent change its own scoring criteria, hide failures or manufacture evidence
  of improvement.
- Comments cite the plan and section that decided a behavior (for example
  `docs/U2-5-CONTROL-CENTER-AND-ACTIVITY.md §2`). Keep doing so.
- No text may say that Harness² trains, learns or fine-tunes. It revises an agent's working
  method, never a model's weights.
- Add new tests to [docs/TEST-MATRIX.md](docs/TEST-MATRIX.md), and update
  [docs/ROADMAP.md](docs/ROADMAP.md) when a milestone's status changes.

# Contributing to A.S.I.S.T.

Thanks for helping. A.S.I.S.T. is a lab for autonomous research agents, so most of its rules are
about trust: what agents may do, what money they may spend, and what the lab may claim.

## Ground rules

1. **Report only what was measured.** Never write a test, benchmark or compatibility result that
   wasn't actually run, and never mark unfinished work as done. A mock test doesn't verify a
   live path, and code that compiles isn't a status.
2. **No secrets in the repository.** Build fake secrets in tests at run time, for example
   `["mros", "ag", "forged"].join("_")`, so no secret-shaped literal sits in the source. Scan
   before every commit and judge the scan by its own exit code (piping it into `tail` hides a
   finding):

   ```sh
   gitleaks git --pre-commit --staged --no-banner --redact && git commit
   ```

3. **Tests never spend money or touch real data.** The default suite uses temporary data
   folders and a test-only secret file, never your store or your Keychain. Paid paths are tested
   against local mocks.
4. **An optimizing agent never grades itself.** No change may let an agent alter its own scoring
   criteria, hide failures or manufacture evidence of improvement.
5. **Names.** A.S.I.S.T. is the public name. MROS is the engine's internal name: the binary, the
   data paths, the API routes, the environment variables and the event kinds keep it, and renaming
   any of them needs a migration. No text may say that Harness² trains, learns or fine-tunes:
   it revises an agent's working method, never a model's weights.

## Build and run

You need a Mac with Apple silicon, the Xcode Command Line Tools, Rust (stable), Node.js 22.12 or
later, Git and Python 3.

```sh
./scripts/build-macos-app.sh   # the UI, the release binary, dist/MROS.app
```

For development, run the backend and the UI with hot reload:

```sh
MROS_DEV_ORIGIN=http://127.0.0.1:5174 cargo run -- up --no-browser   # backend on 127.0.0.1:4801
(cd ui && npm ci && npm run dev)                                      # UI on 127.0.0.1:5174
```

Then open `http://127.0.0.1:5174/#token=<token>`, with the token from `cargo run -- token`.
`MROS_DATA_DIR` points the backend at a throwaway data folder, and `MROS_NO_DEMO=1` skips
the demo project.

## Tests

```sh
(cd ui && npm ci && npm run build)   # the UI that the binary serves
cargo test                           # unit tests, and end-to-end tests of the real binary
(cd ui && npm run typecheck && npm test)
```

- The end-to-end tests (`tests/api.rs`, `tests/engine.rs`) start `mros up` on free ports with
  temporary data folders. Some kill and restart it mid-run.
- Three tests in `tests/api.rs` need the Colima worker running and the `mros-harness2-model`
  image built (`sh workers/harness2-model/build.sh <your Harness² checkout>`). Without them,
  skip those three, as CI does:

  ```sh
  cargo test -- \
    --skip an_improvement_request_is_frozen_and_starts_only_under_its_own_approval \
    --skip model_backed_harness2_is_configured_separately_and_starts_only_under_its_approval \
    --skip the_judge_canary_runs_only_under_its_own_approval
  ```

- One engine test, `no_output_holds_a_seeded_credential_and_gitleaks_finds_none`, runs gitleaks,
  so install it first (`brew install gitleaks`). CI installs a pinned release.
- `cargo test -- --ignored` runs the opt-in tests, which need Colima, and some of them the worker
  image. None of them spends money.
- The WebKit tests drive the real UI on a throwaway server: `cargo build`, then
  `(cd ui && npm run build && npx playwright install webkit && npm run e2e)`.

[docs/TEST-MATRIX.md](docs/TEST-MATRIX.md) lists every test and what it proves. Add yours there.

## Pull requests

- Keep each pull request to one change, and say what you verified and how, with the commands you
  ran and what they printed.
- If a change alters behavior that a document describes, update the document in the same pull
  request. If it changes a milestone's status, update [docs/ROADMAP.md](docs/ROADMAP.md).
- New dependencies need a reason. Pin them, and record their license in
  [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
- By contributing, you agree that your contribution is licensed under the MIT License.

## Conduct and security

Everyone taking part agrees to the [Code of Conduct](CODE_OF_CONDUCT.md). Report security
problems privately, as [SECURITY.md](SECURITY.md) describes, never in a public issue.

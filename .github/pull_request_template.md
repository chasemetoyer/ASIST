## What this changes

<!-- One change per pull request. Say what it does and why. -->

## How it was verified

<!-- The commands you ran and what they printed. A mock test doesn't verify a live path: say which one this is. -->

## Checklist

- [ ] `cargo test` and `(cd ui && npm run typecheck && npm test)` pass, apart from the tests CONTRIBUTING.md says need Colima.
- [ ] New tests are listed in `docs/TEST-MATRIX.md`.
- [ ] Documents describing the changed behavior are updated, and `docs/ROADMAP.md` too if a milestone's status changed.
- [ ] No secrets: `gitleaks git --pre-commit --staged --no-banner --redact` exits 0, and test secrets are built at run time.
- [ ] Every result reported here was actually run.

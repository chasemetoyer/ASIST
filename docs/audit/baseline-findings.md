# Security and reliability findings at the baseline (`d273abc`)

Written before any hardening change, from a review of `src/` and `ui/src/` at commit
`d273abc`. Severity reflects a single-user Mac with possible additional local accounts.
Status after hardening is tracked in `milestone-1-audit.md`.

## API authorization and loopback security

| # | Finding | Severity |
| --- | --- | --- |
| A1 | **No authentication.** Any local process, including other macOS user accounts (127.0.0.1 is shared by all users), can call the API. That includes creating an experiment with any `command` and starting it (arbitrary code execution as the MROS user), reading project files, and opening `/api/terminal` (an interactive login shell). | High |
| A2 | The websocket Origin check is the only gate on `/api/terminal`. A non-browser client can send any `Origin` header. | High (same root cause as A1) |
| A3 | Requests without `Origin` are accepted as "local CLI". That is safe only if every local client already has the user's privileges, which A1 shows is false. | Medium |
| A4 | Host check (DNS rebinding), cross-site/foreign-Origin refusal for writes, `X-Frame-Options`, `nosniff` and `Referrer-Policy` are **implemented** and tested. There is no Content-Security-Policy. | — / Low |

## Subprocess isolation

| # | Finding | Severity |
| --- | --- | --- |
| S1 | Runs (`/bin/sh -c`) and agent CLIs run as the user with full filesystem and network access. There is no sandbox, no CPU/memory/time limits for runs, and only a 15 min limit for agent turns. | Medium (by design for milestone 1; must be addressed before autonomy) |
| S2 | Every stored environment variable is injected into every run and every agent turn. | Medium |
| S3 | Children are not placed in their own process group. `kill_on_drop` kills only the direct child (`sh`), so grandchildren (e.g. `python3`) are orphaned on shutdown or kill. | High (defect) |
| S4 | Agents run in the project directory itself, not in a per-chat worktree, so an agent can modify the user's checkout directly. Codex and Claude Code rely on their own default sandboxes; OpenCode's permissions are its own configuration. | Medium |

## Persistent task handling

| # | Finding | Severity |
| --- | --- | --- |
| P1 | Runs are supervised only in-process and their output is piped through MROS. A crash loses all later output, and the orphaned job dies on its next write (SIGPIPE) or keeps running unseen. At restart every unfinished run is marked `failed` even if it is still running. | High (defect) |
| P2 | A run waiting for one of the 2 concurrency slots is recorded as `running`, not `queued`. | Medium (defect) |
| P3 | Runs and agent turns cannot be cancelled. | Medium (missing) |
| P4 | An interrupted agent turn is recorded as `interrupted` at restart (implemented, unit-tested); there is no resume. | — |
| P5 | The app's login-shell `PATH` import has no timeout; a shell profile that blocks hangs app startup. | Low (defect) |

## Experiment reproducibility and retention

| # | Finding | Severity |
| --- | --- | --- |
| R1 | A run records `HEAD` only. Uncommitted changes and untracked files are not detected, so "source revision" can be wrong. | High (defect) |
| R2 | Command, config and seed are read from the experiment row at run time, not snapshotted with the run. | Medium |
| R3 | The software environment (OS version, interpreter versions, which variables were injected) is not recorded. | Medium |
| R4 | Run logs and results have no integrity record (hash), so later modification is undetectable. | Medium |
| R5 | `DELETE /api/projects/{id}` hard-deletes the project's chats, messages, experiments and runs from the store. | High (silent loss of retained results) |
| R6 | Log files are per run (`run-logs/log_<uuid>.log`) and never reused, which is **implemented**. | — |

## Environment-variable storage

| # | Finding | Severity |
| --- | --- | --- |
| E1 | Values are stored in plaintext in `mros.db`. The data directory is `0700` (implemented), but the database file is created with the default umask. | Medium |
| E2 | Not in the macOS Keychain; Time Machine backups contain the plaintext. | Medium (planned) |
| E3 | The API never returns values; it returns masks (`abc…wxyz`). **Implemented** and tested. | — |
| E4 | A run or agent that prints a secret puts it in the log, the SSE stream and the transcript unredacted. | Medium (defect) |

# Superagent adapters: what each runtime does

What the engine's adapters (S2) can rely on for each agent runtime, from S2.0's probes on 2026-11-03.

**How the probes ran.** Each CLI was run against a local mock model, at no cost and without your accounts:
- the mock spoke OpenAI chat completions, OpenAI Responses and Anthropic Messages;
- each run had a throwaway home directory and a test key;
- each run was inside a macOS sandbox profile allowing network to loopback only.

The mock asked each runtime to run one shell command, so tool events show too. Planted canary lines and skills showed what each runtime loads, and a runner killed the whole process group mid-request to test resume.

**On your real sign-ins** (approved, 2026-11-03), Codex and Claude Code were then probed with the production flags (§ The sign-in probe).

## Each runtime at a glance

| | OpenCode 2.2.5 | Codex 0.164 | Claude Code 2.1.316 |
| --- | --- | --- | --- |
| Run | `opencode run --standalone --format json -m <provider/model> [--session <id>] <message>` | `codex exec --json … <prompt>`; resume: `codex exec … resume <thread> <prompt>` | `claude -p --output-format stream-json --verbose … [--session-id <uuid> \| --resume <id>] <prompt>` |
| stdin | Must be `/dev/null`: with an open stdin it waits for the message there, indefinitely | Reads it ("Reading additional input from stdin"), so `/dev/null` | — |
| Model protocol | OpenAI chat completions, for any provider in its config | **OpenAI Responses only**: `wire_api = "chat"` is refused as "no longer supported" | Anthropic Messages (`/v1/messages?beta=true`) |
| Event stream | `step_start`; `tool_use` (tool, status, input, output, exit code); `text`; `step_finish` (reason, tokens, cost); `error`. Each carries `sessionID` | `thread.started` (its `thread_id`, first); `turn.started`; `item.started`/`item.completed` (`command_execution` with command, output and exit code; `agent_message`; `error`); `turn.completed` (token usage) | `system` `init` (session id, tools, skills, plugins, MCP servers); `assistant`/`user` (tool use and results); `system` `permission_denied`; `result` (cost in USD, turns, session id, stop reason) |
| Session id before a kill | Not in the stream until the first reply, so MROS chooses it: `--session ses_…` creates it | Yes: `thread.started` comes first | Yes: the first event has it, and MROS can choose it with `--session-id` |
| Resume, finished turn | Same session, with the whole history | Same thread, with the whole history | Same session, with the whole history |
| Resume after a kill mid-turn | The interrupted prompt is kept and the turn runs again | Same | Same |
| After a kill of its process group | Nothing left: its private server is in the group | Nothing left | Nothing left |
| Its own sandbox, inside MROS's | Has none | Fails (`sandbox_apply: Operation not permitted`). Inside MROS's sandbox it runs with `--dangerously-bypass-approvals-and-sandbox`, the flag Codex provides for externally sandboxed environments | Fails the same way if enabled. It is off by default, and stays off |
| Permissions | Its permission config (S2.4) | Within MROS's sandbox, MROS's profile is the boundary | `--permission-mode dontAsk --permission-prompts none` refuses every tool not in `--allowedTools`, so MROS pre-approves each assignment's tools |
| Tools it offers | `shell`, `read`, `edit`, `write`, `glob`, `grep`, `skill`, `subagent`, `execute`, `question`, `webfetch`, `websearch`, `experimental_image_generate` | `exec_command`, `write_stdin`, `request_user_input`, `view_image`, a multi-agent tool, goal tools, `web_search` | Only what `--tools` allows (here `Bash`, `Skill`) |
| Where it keeps state | Under `XDG_DATA_HOME` and `XDG_STATE_HOME` (`opencode/`): its database, log and shell outputs | `CODEX_HOME`: thread history, sessions, logs, memories and goals (SQLite) | `~/.claude.json` (rewritten as it runs, with backups), `~/.claude/projects/<path>/<session>.jsonl`, the plugin store |
| Usage it reports | Tokens and cost per step | Tokens per turn | Cost in USD, and turns, per result |
| Outside hosts it tried | opencode.ai (provider config), GitHub Copilot models, `models.opencode.ai` (off with `OPENCODE_DISABLE_MODELS_FETCH`). Refused by the sandbox; it carried on | `chatgpt.com`, `ab.chatgpt.com` and `github.com`, once each per run, even with a custom provider and no sign-in (its ChatGPT backend and analytics, and its curated skills on GitHub). Seen through the logging proxy in S2.1; S2.0's first probes had no proxy, so their refused attempts didn't show. Refused, it carries on | None seen, with telemetry off |

## What else each runtime loads

**OpenCode**, sealed as H3 seals it (`OPENCODE_CONFIG_DIR`, an empty `OPENCODE_TEST_HOME`, its disable switches):
- **Loaded:** the session's `AGENTS.md` and skills. Skills are listed by description, and a body loads only when used.
- **Kept out:** your global config (no MCP server started) and your global skills (`orx` not listed).
- **Its state:** without `XDG_DATA_HOME` and `XDG_STATE_HOME`, OpenCode keeps a sealed session's database, log and shell outputs in your own `~/.local/share/opencode`. H3's sealed chats have been writing there. It is harmless, but those sessions belong in MROS's folder. With both variables set, nothing reaches your folder, and startup takes 1.6 s instead of a 30 s stall.

**Codex.** In the probe its home and the home directory were throwaway; on your sign-in they are your real ones.
- **Loaded:**
  - from its home: `AGENTS.md` (global instructions) and `skills/`;
  - from the home directory: `~/.agents/skills`;
  - from the workspace: `AGENTS.md`, `.agents/skills` and `.codex/skills`;
  - MROS's `developer_instructions`.
- **Switches that help:**
  - `--ignore-user-config` skips `config.toml` only;
  - `-c project_doc_max_bytes=0` drops the workspace's `AGENTS.md`;
  - `-c 'skills.config=[{path=…, enabled=false}]'` switches a skill off by its path;
  - the in-development `skip_host_skill_discovery` changes nothing yet.
- **What MROS can do on your sign-in:**
  - switch off each skill it finds in your `~/.codex/skills` and `~/.agents/skills`, by path, without reading them;
  - record your global `AGENTS.md`: there is a `~/.codex/AGENTS.md`, and no switch keeps it out. Until one exists, Codex assignments on your sign-in are marked "harness identity incomplete" and name it.

**Claude Code** (throwaway home, a test key, the mock as its base URL):
- **Kept out by `--setting-sources project`:** your personal `CLAUDE.md`, your skills and your settings hooks. A planted hook ran with the user setting source and did not without it.
- **Loaded:**
  - the workspace's `CLAUDE.md`;
  - MROS's `--append-system-prompt-file`;
  - `--plugin-dir` skills;
  - Claude Code's own built-in skills and bundled plugins.
- **`--strict-mcp-config`** with no config: no MCP server.
- **Skill descriptions:** workspace and plugin skills reach the model by name only. Their descriptions did not, in either of two wordings, while built-in skills kept theirs. So MROS lists each selected skill's name and description in the appended system prompt itself.

**Your shell's startup files** (probed with canary lines in a throwaway home):
- OpenCode and Claude Code run their commands in a shell that reads `~/.zshenv`. Codex runs `/bin/zsh -lc` and replays a snapshot of your shell, so it reads `.zshenv`, `.zprofile`, `.zshrc` and `.zlogin`.
- With `ZDOTDIR` pointing at an empty MROS folder, no canary loaded for any runtime. For Codex this was tested together with `-c allow_login_shell=false --disable shell_snapshot`.
- **zsh's own temporary files** (a heredoc's, a `=(…)` substitution's) go under `TMPPREFIX`, `/tmp/zsh` by default. The sandbox refuses `/tmp`, so until 2026-11-04 an assignment's `cat > file <<EOF` in zsh wrote an empty file. Now an assignment's `TMPPREFIX` is its own temp folder (`supervise::base_env`), with a test that fails without it (`an_assignments_zsh_can_use_a_heredoc`). R1.0's parity probe found it.

## What the adapters take from this
1. **`/dev/null` as stdin** for every runtime.
2. **Session ids MROS can resume by:**
   - OpenCode: `ses_mros…`, chosen by MROS;
   - Claude Code: `--session-id`, chosen by MROS;
   - Codex: its thread id, from its first event.
   - The resumed message carries the recovery note. The real semantics, for all three: they continue after the last completed turn, and an interrupted turn runs again from its prompt. None is uninterrupted computation.
3. **MROS's sandbox is the boundary for all three:** Codex with its bypass flag, Claude Code with its sandbox off, OpenCode as it is. The leak probes (S2.1) check it.
4. **OpenCode's state in MROS's folder** (`XDG_DATA_HOME`, `XDG_STATE_HOME`). H3's sealed chats get the same fix.
5. **Codex on your sign-in:** your skills switched off by path; your global `AGENTS.md` recorded, with harness identity marked incomplete.
6. **Claude Code on your sign-in:**
   - `--setting-sources project`, `--strict-mcp-config` and pre-approved tools;
   - the executable keys of `~/.claude.json` compared before and after each assignment.
7. **Metering Codex or Claude Code through MROS's gateway** would need a Responses endpoint (chat is refused) or an Anthropic Messages endpoint. Not needed while they run on your sign-ins.
8. **Tools to leave off unless a mandate allows them:**
   - OpenCode's `webfetch`, `websearch`, `question` and image tool;
   - Codex's `web_search`, `request_user_input` and multi-agent tool;
   - for Claude Code, what `--tools` names.

## The sign-in probe (2026-11-03, approved)
One tiny turn each on your real sign-ins ("Reply with only the word ok"):
- **Sandbox:** inside the loopback-only sandbox.
- **Network:** only through a logging proxy, which records host, port and byte counts, never content.
- **Workspace:** a scratch one.

| | Codex 0.164 (your ChatGPT sign-in) | Claude Code 2.1.316 (your Claude sign-in) |
| --- | --- | --- |
| Flags | `exec --json --skip-git-repo-check --ignore-user-config --ignore-rules --dangerously-bypass-approvals-and-sandbox -c project_doc_max_bytes=0`, and your 27 personal skills switched off by path | `-p --output-format stream-json --verbose --permission-mode dontAsk --permission-prompts none --tools "" --strict-mcp-config --setting-sources project`, telemetry and error reporting off |
| Sign-in under those flags | Works | Works (your default model, `claude-opus-5-5`) |
| Result | "ok" in 7.7 s; 17,030 input tokens (12,416 cached) and 5 output | "ok" in 2.4 s, 1 turn; the cost it reports is $0.021, at API prices. On your subscription it counts against your plan |
| Proxy | Honored | Honored |
| Hosts it contacted | `chatgpt.com` (13 connections), `ab.chatgpt.com` (1) | `api.anthropic.com` (4), `platform.claude.com` (1) |
| What of your setup loaded | Not visible: its requests go to OpenAI. From the mock probes, it loads your global `~/.codex/AGENTS.md` (no switch keeps it out). Your skills were switched off | No MCP server, none of your personal skills. Only Claude Code's built-in skills and its three bundled plugins |
| Your config afterwards | — | None of the 98 executable sections of `~/.claude.json` changed (hashes compared before and after; values never read out) |
| Where its session went | Your `~/.codex` history | Your `~/.claude/projects` history |

**For the egress allow-list:**
- Codex: `chatgpt.com`. (`ab.chatgpt.com`, where its telemetry goes, came off the list on 2026-11-03, when you had its telemetry turned off.)
- Claude Code: `api.anthropic.com` and `platform.claude.com`.
- OpenCode reaches only the MROS gateway on loopback. Its outside attempts (opencode.ai, GitHub Copilot models) are refused, and it carries on.
- Literature hosts are added only when a mandate allows them.

## The sandbox probes (S2.1, 2026-11-03, free)
What MROS's sandbox profile relies on, each checked with `sandbox-exec` on this Mac. The profile starts from `(allow default)` and denies by family: files, network, other processes, and a list of system services. Any system service not on that list stays reachable; the leak tests re-check the list after every macOS or CLI update.

**Seatbelt itself:**
- **Rule order:** the last matching rule wins. A folder is denied, a subfolder allowed, and a path inside that denied again.
- **Inherited files:** writes through a file opened outside the sandbox are not checked by path. A runtime's stdout still reaches the events file in its assignment folder, while opening any new file there is refused. So the assignment folder (process id, exit code, input, profile) is write-denied to the runtime.
- **Folders themselves:** denying writes to a folder's own path stops it being renamed, removed or recreated, while files inside it stay writable. A workspace's `.git` is protected this way.
- **launchd:** a sandboxed process can't submit a launchd job (`launchctl submit` is refused even under `(allow default)` alone). `(deny job-creation)` is added anyway.
- **System services left open by `(allow default)`,** and closed by denying their mach services:
  - LaunchServices, which opens apps and URLs (`lsappinfo` then reaches nothing);
  - Apple Events;
  - the clipboard (`pbpaste` then reads nothing);
  - preferences through `cfprefsd`. Without this, `defaults write` from inside the sandbox changes any app's settings, such as an app's startup command, and `defaults read` reads them. Seatbelt's `user-preference-*` operations did not stop it; denying `cfprefsd` did.
    - **On macOS 27** (27.2.1, 2026-12-16), a process denied `cfprefsd` reads preference files itself. With every mach service denied except the user database (`com.apple.system.opendirectoryd.libinfo`, through which it finds your home; `HOME` is not used), `defaults read com.apple.Terminal` printed the same settings as without a sandbox. So with `cfprefsd` denied, the file rules are what keep preferences out. Under the profile nothing came back: no key, no domain, an empty global domain. With a folder covering `~/Library/Preferences` allowed, Terminal's full settings came back, so that folder is now hidden too (read- and write-denied after the allows).
    - Denying `cfprefsd` still matters there: with it reachable and that folder allowed, it returned the settings even with the Preferences folder hidden. Seatbelt's `user-preference-*` operations still stopped nothing.
    - `defaults read` of a domain it can't read prints an empty dictionary and exits 0 there, for any domain, even one that doesn't exist (without a sandbox, that one exits 1). So the leak test checks whether a setting comes back, not the exit status.
- **Other processes:** `ps` lists only the sandbox's own processes, and `kill` of an outside process is refused.
- **Network:**
  - `(remote ip "localhost:N")` allows port N only;
  - ICMP (`ping`), UDP (to port 53) and DNS are refused (DNS needs the mDNSResponder socket, which is not allowed);
  - unix sockets work only inside the assignment's temp folder.
- **Listening:** a bind rule pins the port, not the address. With port N allowed, binding 0.0.0.0:N or the LAN address works, and a LAN peer can connect (tested from this Mac's LAN address). So no runtime listens, except OpenCode on one MROS-chosen port, recorded as a limit.
- **Denial records:** every deny rule carries `(with message "mros:<assignment>")`, and the kernel's record of a denial in the unified log carries that tag.

**The runtimes inside the candidate profile.** Reads under `/Users`, `/Volumes`, `/private/tmp` and `/private/var/folders` are denied, then each runtime's own paths allowed:
- **OpenCode.**
  - `run --standalone` starts its private server on a random port (`serve --stdio --port 0`), which a per-port rule can't allow, so it fails.
  - Instead MROS starts `opencode serve --hostname 127.0.0.1 --port <N>` with a per-assignment `OPENCODE_SERVER_PASSWORD`, and runs `opencode run --server http://127.0.0.1:<N>`.
  - On the mock: the tool ran. Killed mid-request, the group left nothing behind. Resumed with the same `--session`, the interrupted prompt ran again with its history.
  - It fetched `models.opencode.ai`; `OPENCODE_DISABLE_MODELS_FETCH` and `OPENCODE_DISABLE_FREE_MODELS` turn that off.
  - Your own OpenCode background service also listens on a loopback port. That is why loopback is allowed per port, never `localhost:*`.
- **Codex** (throwaway home, the mock):
  - With its home's `AGENTS.md` and `skills/` and `~/.agents` read-denied, none of three planted canaries reached the model, and the turn completed. Codex reports the refusal as an item ("Failed to read global AGENTS.md instructions…: Operation not permitted").
  - So on your sign-in, read-denying `~/.codex/AGENTS.md`, `~/.codex/skills`, its rules and its prompts keeps them out, and the harness identity is complete.
  - `-c sqlite_home=… -c log_dir=…` moved all its databases (state, thread history, memories, goals, logs) out of its home.
  - With `config.toml` write-denied the turn worked, and no trust entry was written.
- **Claude Code** (throwaway home, the mock, a test key):
  - It needs `CLAUDE_CODE_TMPDIR`; otherwise it opens `/tmp/claude-<uid>`.
  - It ran and resumed with only: `~/.claude.json` readable but write-denied (unchanged after both turns), and `~/.claude/projects/<its workspace>/` readable and writable (made by MROS beforehand). Nothing else of its home: no plugin store, backups or shell snapshots.
- **Claude Code on your sign-in** (`claude auth status`: no model call, no network):
  - Signed in under the tight profile once `~/Library/Keychains` is readable and the Keychain services allowed. `~/.claude.json` was unchanged.
  - With a private `HOME` or `CLAUDE_CONFIG_DIR` it is signed out, so it runs with your real home and the tight allow-list above.
  - **Recorded limit:** with the Keychain reachable, the agent's commands can read, without a prompt, any Keychain item that trusts the `security` tool: Claude Code's own sign-in, and any other CLI's token stored the same way. A token from `claude setup-token`, held by MROS, would take the Keychain out of the profile. Only you can create that token.
- **git:** `/usr/bin/git` is xcrun's shim, which tries to write a cache in `/var/folders`. That is denied and harmless, and never allowed: a planted cache would redirect your own `git`. Git also stops on an unreadable `~/.gitconfig`, so assignments get an MROS `GIT_CONFIG_GLOBAL` and `GIT_CONFIG_NOSYSTEM=1`.
- **TLS** through the proxy works with the Keychain services denied (curl, SecureTransport).

**A side effect of the S2.0 sign-in probe:** Codex wrote a trust entry for the probe's scratch workspace into your `~/.codex/config.toml` (lines 149–150, `[projects."…/s2-probes/signin/ws"]`). Production assignments write-deny that file. **Removed at your OK (2026-11-03):** only those lines; the rest of the file is unchanged.

**Follow-up probes (S2.1, after review; free):**
- **Links don't get around a rule.**
  - A hard link needs write access to its source: linking the workspace's protected `.git/config`, or a readable but unwritable file such as an installed CLI, is refused.
  - A write through a symbolic link is checked at its target.
  - `cp -c` (an APFS clone) of an unreadable file is refused; a clone of a readable file is an ordinary copy, and the original stays unchanged.
- **A project's committed runtime files** (a workspace will be a clone of your project). Each runtime ran on the mock with planted canaries, first readable, then read-denied:
  - **Codex** loads the workspace's `AGENTS.md`, `.agents/skills` and `.codex/skills`. Its skills load even with `project_doc_max_bytes=0`.
  - **Claude Code** loads the workspace's `CLAUDE.md`. A `SessionStart` hook in `.claude/settings.json` did not run in `-p` mode.
  - **OpenCode,** with `OPENCODE_DISABLE_PROJECT_CONFIG`, loaded none of them.
  - With `.claude/`, `.codex/`, `.agents/`, `.opencode/`, `CLAUDE.md` and `AGENTS.md` read-denied, all three ran normally and loaded none.
  - So the profile hides these files in a workspace (read- and write-denied) rather than only protecting them. A project's committed files never join the pinned harness unannounced. The workspace step (S2.2) records which ones a clone holds, with their hashes.
  - **Git:** with these files only hidden by the sandbox, `git status` and `git add` stop on them ("Operation not permitted"). Left out of the clone's working tree by a sparse checkout instead (S2.2), git works normally, the branch keeps them unchanged, and a diff shows only the agent's changes.
- **Names in any case:** on this Mac's case-insensitive volume, Seatbelt's rules match every case variant of a name: creating `agents.md`, `Claude.MD`, `.Claude/settings.json`, `.Agents/skills/…` or `.git/CONFIG` from inside the sandbox is refused. MROS's own name checks (the workspace record, the flags, the sparse checkout) compare in any case too.
- **What the logging proxy let through during these probes:** Codex's background requests above, OpenCode's `models.opencode.ai`, and one `example.com` request, with no sign-in or key of yours (a throwaway Codex home, test keys). Production proxies refuse every host not on the assignment's list.

## Claude Code with a setup token (your decision, 2026-11-03)
You chose a `claude setup-token` token held by MROS over opening your Keychain to the sandbox. You create it once (`claude setup-token`, which needs your Claude subscription) and paste it into MROS. MROS keeps it in its own Keychain item, under a reserved name: never listed with your environment variables, never given to runs, and redacted from every log.

**Probed with a fake token and the mock** (no model call, nothing sent outside):
- With a private `HOME` and `CLAUDE_CONFIG_DIR`, no Keychain access and nothing of your `~/.claude`, `claude auth status` reports `loggedIn: true`, `authMethod: oauth_token`, and a turn runs in OAuth mode (`anthropic-beta: oauth-2025-04-20`).
- Claude Code takes the token either as `CLAUDE_CODE_OAUTH_TOKEN` or on a file descriptor it is told about (`CLAUDE_CODE_OAUTH_TOKEN_FILE_DESCRIPTOR`). In both cases, the agent's own command saw no token: not in its environment, not on any descriptor from 3 to 9, not through `ps`.
- **Corrected by the live check (2026-11-03):** MROS first used the descriptor. Claude Code reads a descriptor token into a slot of its own meant for its cloud sessions (`oauthTokenFromFd`), and with your real setup token Anthropic answered "401 OAuth access token is invalid", while the same token worked in Terminal through `CLAUDE_CODE_OAUTH_TOKEN`. So the token still leaves MROS on descriptor 3, but a one-line shell inside the sandbox sets it as `CLAUDE_CODE_OAUTH_TOKEN` on Claude Code alone. It is in no environment of MROS's own processes, and Claude Code keeps it out of its tools' commands (the probe above, and each opt-in test). Other programs running as you could read Claude Code's environment, as for any process.
- **Checking a paste:** the sign-in card shows the stored token's length and the first 8 characters of its SHA-256, so you can compare with your token (`shasum -a 256`) without either being shown.
- **Not excluded:** a debugger attaching to Claude Code's own process, within the same sandbox.

So Claude Code's profile has no Keychain, no `~/Library/Keychains` and no part of your home. Its session store is a per-ticket `CLAUDE_CONFIG_DIR` in MROS's folder, which a resumed attempt reuses.

## Codex with a sign-in of its own (your decision, 2026-11-03)
Codex replaces its `auth.json` by writing a temporary file and renaming it over the old one, under a lock in its home (`FileAuthStorage::save` in its source). A ticket's Codex home therefore can't share your `~/.codex/auth.json` through a link: the first refresh would replace the link with a file, and your own Codex could be left with a token already rotated away. Running on your real `~/.codex` instead would let agents read your whole Codex history and would need write access there.

So MROS keeps a Codex sign-in of its own:
- you run `codex login` once with `CODEX_HOME` pointing into MROS's folder and `cli_auth_credentials_store="file"`, so the sign-in is a file there and never goes to your Keychain, which an assignment's sandbox doesn't reach (the command is in the sign-in card); assignments read it the same way;
- each ticket gets its own Codex home in MROS's folder, with a copy of that sign-in, so tickets can't read or change each other's sessions;
- the copy is deleted when the assignment ends, and nothing is ever copied back: it is writable from the sandbox, so its bytes are the agent's. Your `~/.codex` is never read or written.
- Codex refreshes a ChatGPT sign-in through `auth.openai.com/oauth/token` (on a 401, near expiry, and on an 8-unit interval that is likely days), saving a rotated refresh token when it gets one. That host is not on its list, so inside the sandbox it can't refresh: when MROS's Codex sign-in ages out, you sign it in for MROS again.

**What else is off in every Codex assignment** (`codex features list`, 0.164): `shell_snapshot`, `memories`, `goals`, `hooks`, `plugins`, `remote_plugin`, `plugin_sharing`, `multi_agent` and `image_generation`, and `-c web_search="disabled"`. With the mock, the tools offered went from `create_goal, exec_command, get_goal, namespace, request_user_input, update_goal, view_image, web_search, write_stdin` to `exec_command, request_user_input, view_image, write_stdin`. Web search runs on OpenAI's side, past the egress proxy. `request_user_input` has no switch; in `exec` there is no one to answer it. `-c tools.web_search=false` did nothing.

Probed offline on the real Codex 0.164 with a mock Responses API: it runs in that home inside the sandbox, and none of its background connections (`chatgpt.com`, `ab.chatgpt.com`, GitHub) is let through when they aren't on the list.

## What a restart means on each runtime (offline acceptance, 2026-11-03)
MROS killed while the agent waited on its model, then restarted:
- **Claude Code and Codex:** the runtime's process is not MROS's child in any way that dies with it, so it keeps waiting, and the restarted MROS adopts it: one assignment, uninterrupted. In production their model traffic goes through the assignment's egress proxy, which lives in MROS; a restart brings the proxy back on the same port, but a connection open through it when MROS died breaks, as OpenCode's did here.
- **OpenCode:** its model call goes through MROS's gateway, which died with MROS, so the call fails and its turn ends. The next attempt resumes the same session (`--session`, chosen by MROS from the ticket) and finishes. That is "continues after the last completed turn", not uninterrupted computation.

Cancelled mid-request, each leaves nothing: no process of its group, OpenCode's own server included, and no later model call.

## Codex's first live check, and the certificate trust service (2026-11-03)
Codex's first live objective failed twice with "workspace routing discovery failed", after reconnecting over WebSockets and then HTTPS. Its only hosts were `chatgpt.com`, and nothing was refused.
- **MROS's proxy hid the cause:** it counted 0 bytes for any tunnel that ended in an error. It now counts what each side carried either way, and records how a tunnel ended.
- **What the corrected counts showed (free, Codex aimed at `https://example.com` through the proxy):** inside the sandbox, Codex sends its 171-byte TLS hello, receives the server's certificates (about 4.5 KB) and resets the connection: it rejects the certificate check. Outside the sandbox the same request goes through.
- **The cause:** Codex checks certificates through macOS, which consults its trust settings through `com.apple.SecurityServer`, a Keychain service the profile denied. S2.1's TLS probe used curl, which checks certificates without it; Claude Code carries its own certificates.
- **Probed, one service at a time:** all Keychain services denied, the handshake is abandoned; only `com.apple.SecurityServer` allowed, the whole request goes through (41 KB).
- **The fix:** Codex's profile allows that one service (`Profile::certificate_trust`), and the rest of the Keychain stays denied. With your Keychain files still unreadable, the leak tests show your login keychain stays out of sight, and a throwaway secret stays unreadable.
- **Not available afterwards:** macOS did not keep the sandbox's denial records long enough to be read after the run. Evidence from them needs MROS to capture the log while an assignment runs (S3.7).

## Codex's live check, passed (2026-11-03)
`tk_7e1b4649…`: one assignment, 22 s, MROS's own sign-in. What its record adds to the probes:
- **Hosts:** `chatgpt.com` for the model (11 tunnels over the turn: about 76 KB up, 2.8 MB down) and `ab.chatgpt.com` once, at the end, with 618 KB up. Codex's binary names `https://ab.chatgpt.com/otlp/v1/metrics` there, with a Statsig key: an OpenTelemetry metrics endpoint. MROS can't see what was sent, and 618 KB is a lot for plain counters. Codex tries that host even offline (refused in the mock test). With `-c analytics.enabled=false`, or `-c otel.metrics_exporter="none"`, it no longer does, and the mock test still passes. At your decision (2026-11-03) MROS sets both, with `otel.exporter` and `otel.trace_exporter` also "none" and `otel.log_user_prompt=false`, and `ab.chatgpt.com` is off Codex's list. Codex refuses a value it can't read for any of these keys (`failed to load bootstrap configuration`), so a mistake can't pass unnoticed. Offline, Codex now tries no outside host, which the mock test asserts. **Seen live** (`tk_2e6c23de…`): no connection to `ab.chatgpt.com`, allowed or refused; only `chatgpt.com`, 5 tunnels. Two early downloads of about 664 KB each are in both runs: not the connectors, and likely including the model catalog (`models_cache.json`, 465 KB).
- **Its bundled skills:** at start, Codex installs built-in skills into `$CODEX_HOME/skills`. Inside the sandbox that folder is write-protected, so the install fails (`Operation not permitted`, five times on stderr), and Codex goes on without them. Its prompt listed no skills.
- **Your ChatGPT connectors (`apps`):** on a ChatGPT sign-in, Codex fetched the account's connector tools and cached them in `$CODEX_HOME/cache/codex_apps_tools` (2.5 MB: 420 tools across 17 connectors, among them GitHub, Google Drive, Gmail, Outlook and Google Calendar). Its built-in prompt says apps provide tools and how to find them (`ALL_TOOLS`), and that cloud skills are listed with `skills.list`. Connector calls run on OpenAI's side, past MROS's sandbox and proxy. The session record doesn't keep the tools offered, and the mock test can't show them (no ChatGPT sign-in, so it is offered four tools: `exec_command`, `request_user_input`, `view_image`, `write_stdin`). The run called none.
- **Turned off since (`FEATURES_OFF`):** `apps`, `skill_search`, `skill_mcp_dependency_install`, `tool_suggest`, `browser_use`, `browser_use_external`, `browser_use_full_cdp_access`, `browser_annotation_api`, `in_app_browser`, `computer_use`, `in_app_local_automation` and `daemon_auto_start`, beside the nine already off. Codex refuses an unknown feature name (`Unknown feature flag`), reads all 21 as off, and still works offline. **Seen live** (`tk_2e6c23de…`): no connector cache in its home, and the first run's 1.35 MB download connection is gone. Both runs sent about the same to the model (25 KB up on the turn's connection), so the connector tools were probably not sent in full with each request; they may have been reachable through Codex's tool search.
- **Its edits:** `item.completed` items of type `file_change` list each changed path (`changes[].path`, with `kind` add or update). MROS records one `file-changed` event per path once the item is completed.
- **Usage:** `turn.completed` carries `input_tokens`, `cached_input_tokens` (part of the input), `cache_write_input_tokens`, `output_tokens` and `reasoning_output_tokens`. MROS counts input, output and reasoning.

## Version checks run in MROS's own home (2026-11-03)
`detect` runs each CLI's `--version` outside the sandbox. Probed with an empty home, `codex --version` makes helper links in `$CODEX_HOME/tmp/arg0-macos`, `opencode --version` makes its folders and writes `log/opencode.log` under the XDG directories, and `claude --version` writes nothing. Because the Tasks view lists the runtimes every 5 seconds, MROS was rewriting your `~/.local/share/opencode/log/opencode.log` and Codex's helper folder in your `~/.codex/tmp` at that rate. Each check now runs with no inherited environment, with `HOME`, `TMPDIR`, `CODEX_HOME`, `CLAUDE_CONFIG_DIR` and the four XDG directories inside `<data>/runtimes/version-check`, and once per binary (its resolved path, size and change time).

## What a sandboxed agent can read, re-checked (2026-11-03)
Under the Codex live run's own profile (`sandbox-exec -f profile.sb`, each file opened and nothing read):
- **Denied:** your `~/.codex/auth.json`, `config.toml` and `sessions`; `~/.claude.json` and `~/.claude`; OpenCode's `~/.local/share/opencode/auth.json` and `~/.config/opencode`; `~/.config/gh/hosts.yml`, `~/.npmrc`, `~/.aws/credentials`, `~/.docker/config.json`, `~/.cache/huggingface/token`; `~/.ssh`; `~/.zsh_history` and `~/.gitconfig`; MROS's `runtimes/codex/auth.json`, `api-token` and `mros.db`; `~/Desktop`, `~/Documents` and OpenResearch's checkout.
- **Opened (control):** `result.txt` in the ticket's workspace.

The profile denies reading `/Users` and re-allows only the assignment's own folders, Codex's release folder and directory metadata. OpenCode's profile re-allows `~/.opencode/bin` (its two binaries) and Claude Code's its npm package (`locate` resolves links first). Since the setup token, no profile allows the Keychain, which closes S2.1's Keychain limit. What an agent can still reach is what MROS gives its runtime: the ticket's copy of MROS's Codex sign-in, Claude Code's setup token in its environment, or OpenCode's per-assignment gateway grant. Each reaches only its provider's hosts.

## OpenCode's live check, passed (2026-11-03)
`tk_bbcdb8e0…`: one assignment, 20 s, Spark 1.3 through MROS's gateway. What its record adds:
- **Network:** nothing went through the egress proxy, and its log shows no outside fetch. A direct connection that skipped the proxy would have been denied by the sandbox, which leaves no record MROS can read afterwards.
- **The dollar limit:** the gateway reserves each call's worst case against the objective's approval (`max_usd`) and refuses the call if it could cross it. The engine now blocks the ticket on such a refusal instead of retrying; tested with the real OpenCode and a one-cent limit.
- **Calls:** the gateway answered 7, six for the steps in its stream and one more of OpenCode's own (815 prompt tokens). $0.030 in all, estimated from the usage Meta reports.
- **Managed settings:** OpenCode watches `/Library/Application Support` for system-wide settings that override a user's. That folder is root's, and there is no `opencode` folder in it here.
- **Stream shapes in 2.2.5:** a shell's exit code is at `part.state.metadata.metadata.exit`; `write` and `edit` name their file in `part.state.input.path`; `step_finish` counts `tokens.input` without the cache, which it gives as `tokens.cache.read` and `tokens.cache.write`, and `tokens.reasoning` apart from `tokens.output`.

## What a usage event counts
Every token the model processed: its input, cached input included, and its output, reasoning included. Each runtime reports these differently:
- **Claude Code:** `input_tokens`, `cache_read_input_tokens` and `cache_creation_input_tokens` are separate; `output_tokens` includes thinking. MROS adds all four.
- **Codex:** `input_tokens` includes `cached_input_tokens`, and `output_tokens` includes `reasoning_output_tokens`: Codex passes the Responses API's counts on unchanged (checked with the mock, which reports reasoning inside output). MROS adds input and output.
- **OpenCode:** input, both cache counts, output and reasoning are separate. MROS adds all five. The gateway's ledger is the authority for OpenCode's cost.

## Profile chats in the sandbox (S2.4, 2026-11-03)
A profile's chat (H3) runs each turn inside MROS's sandbox, built with the engine's own helpers. Your decision: metered only.
- **Run:** `serve` on a port MROS chose, then `run --server` against it, from a script in the session's folder. The reply is OpenCode's plain text.
- **Environment:** built from scratch, as an assignment's is: MROS's base variables, the session's sealing switches, its data folders, the grant token for its gateway. Nothing of MROS's own environment, and not the variables you assign to your own agents.
- **Files:** it writes the chat's project, through the same rules as a ticket's workspace (instruction and runtime files hidden, `.git` configuration and hooks protected), plus the session's data folders and a private temp folder. The rendered harness is read-only to it.
- **Network:** MROS's gateway and its own server on loopback, through an egress proxy with no outside host. Its refusals are recorded under the chat's id.
- **Tested** with the real OpenCode and a mock model behind the gateway (`tests/api.rs`): sealing, which the H3 chain checks; writes and an outside request refused, the project written; cancel mid-request; nothing left afterwards.

## MROS's `orx` in each runtime (S2.5, 2026-11-03)
Every assignment gets `orx` first on PATH (a link to MROS's binary, in MROS's own folder), `MROS_AGENT_URL` and `MROS_AGENT_TOKEN`, a sandbox rule to reach the agent API's port, and read access to the binary's folder. Each runtime's opt-in test has the agent's shell run `orx skill`; all three got MROS's guide back. Claude Code's, Codex's and OpenCode's shells keep the PATH MROS gives them.

## Skills on each runtime (S2.6, 2026-11-03)
A harness version's skills (`skills/<name>/…`) reach each runtime its own way, as the canaries show:
- **Codex:** in the private home's `.agents/skills`, listed by Codex with its name, description and path. Its `skill_search` stays off; filesystem skills don't need it.
- **Claude Code:** in the plugin folder MROS passes with `--plugin-dir` (its manifest in `.claude-plugin/plugin.json`), with each skill's description listed in the appended system prompt.
- **OpenCode:** in the session's configuration folder (`skills/`), listed by its skill tool.

In each, the first request that lists the skill carries its description and not its body; the agent loads the body when it needs it, through the runtime or through `orx skills show`.

## Caps on reported usage, per runtime (S2.4, 2026-11-03)
A mandate caps the usage its runtimes report: `reportedTokens` (default 2,000,000) over all its assignments, and `reportedUsd` (default $10 at API prices) for Claude Code's reported cost. Each assignment's totals are kept as its events arrive. When a mandate's total reaches a cap, MROS stops the assignment and blocks its ticket, and starts none over it. How soon a runtime's usage is seen differs:
- **Claude Code** reports tokens and cost when its run ends. It also gets what is left of `reportedUsd` as `--max-budget-usd`, and stops itself there.
- **Codex** reports tokens when a turn ends (`turn.completed`). Its cap acts from the end of the turn that crosses it, not inside the turn.
- **OpenCode** reports tokens step by step, so MROS can stop it between steps. Its metered spending is capped separately by the gateway (`usd`), before each call.

## Waiting and resuming on each runtime (S3's acceptance, offline, 2026-11-04)
The directive's ten steps passed on each runtime, the three real CLIs against the local mock model (`the_s3_acceptance_passes_on_*`). Each runtime did the same work:
- an experiment of its own through `orx`, committed on its branch;
- a run in MROS's sandbox, then `orx exp wait`;
- MROS killed and restarted while the ticket waited;
- the run's end woke it;
- it read the run's log and metrics and wrote its results.

What happened, and what it means on each runtime:

| | Scripted | OpenCode 2.2.5 | Codex 0.164 | Claude Code 2.1.316 |
| --- | --- | --- | --- | --- |
| While it waits | No process: the turn ended. The ticket holds no slot, the dispatcher sleeps, no model call | Same | Same | Same |
| MROS restarted while it waits | Nothing of the agent's to adopt; the run (its own process group) outlives MROS and is adopted | Same | Same | Same |
| The wake | A new attempt on the same ticket, its input saying what woke it (`run-finished`) | Same | Same | Same |
| Its session in the new attempt | A new one (the scripted runtime has none to resume) | The same (`--session`, chosen by MROS per ticket) | The same thread (`exec resume <thread>`) | The same session (`--resume <id>`) |
| Harness and workspace | The version pinned when the objective was approved (not one the profile adopted meanwhile), and the same workspace | Same | Same | Same |

**What "resumes" means.** The new attempt continues after the last completed turn: the runtime replays the session's history, and the model sees what it did and why it was woken. Nothing of the earlier turn's process runs on. An interrupted turn (MROS killed mid-request) restarts with the recovery note, as § What a restart means on each runtime says. No runtime gives uninterrupted computation across a wait or a restart, and MROS doesn't claim it.

**What OpenCode tells a resumed session** (probed on OpenCode 2.2.5 against a mock, 2026-11-05). Its session keeps the system prompt it started with. Whatever changed since (its instructions, its environment, the day) reaches the model as a `<system-update>` message before the new prompt. Each MROS assignment renders its harness into its own folder and has its own temp folder, so every resumed attempt is told its instructions moved and its environment changed, even when nothing else did. Its tools run in the folder its session recorded. R1's session restore reproduces all of this in evaluation (`docs/EVALUATION.md` § Session restore).

**Claude Code drops a tool call whose id it has seen before in the session.** On `--resume`, Claude Code 2.1.316 replays the session's history as it happened: the first prompt, the tool call and its result, the turn's closing text, then the new prompt. A real model gives every call a new id. The mock model first gave every call the same one, and Claude Code then behaved differently:
- it ran the new call, but left it out of the history it sent next, putting "[Tool use interrupted]" and a "(no content)" message in its place;
- it reshaped the earlier turns, adding a "No response requested." turn;
- so the resumed turn looped.

The mock now gives each reply ids of its own, and the history Claude Code sends is the plain one above (checked from the requests the mock received, 2026-11-04).

**Not shown offline:** a real model choosing to wait and to read its results; whether its sign-in or gateway token still works after a long wait (a token's lifetime, for one). The live acceptance (under your approval) is where those are checked.

## OpenCode's live S3 acceptance (2026-11-04, approved)
On Muse Spark 1.3 through MROS's gateway, metered, $0.144 of $0.75 (16 calls). OpenCode behaved as the offline acceptance showed:
- **Waiting:** its turn ended, and it ran nothing while it waited.
- **The wake:** the second attempt resumed the same session (`ses_mros…`, chosen by MROS for the ticket), and the model saw its first turn.

What a real model did that the mock doesn't:
- **It ended its first turn with a waiting report** naming a run request, rather than `orx exp wait`. MROS honours both. Asking twice (`orx exp run` and the report) started two runs, which MROS now merges into one.
- **It loaded its pinned `orx-create` and `orx-experiment-tree`** through OpenCode's own skill tool. MROS records it as tool use; the skill names are in OpenCode's stream.
- **It noticed the H3 test agent's harness check line** in its system prompt, and carried on with its task.
- **It found its run's log empty and its metrics missing** (the Python output bug, now fixed), said so in its results, and worked the final loss out from the script rather than claiming to have measured it.

**Again, on the fixes (2026-11-04, 04:02 build):** two objectives, $0.157.
- One woke on its run's end, after you quit and reopened MROS, and resumed its session. Its Python run's output and metrics were kept.
- The other was cancelled while it waited: its run stopped, and nothing was left.
- That agent ran `orx exp run` and `orx exp wait` and also asked for the run in its report. MROS took the request as the same run.
- Both agents ran `orx --help`, and the first also ran `orx exp run --help` and `orx exp wait --help`. Each got only the list of commands, so the first learned nothing about `exp wait` and asked for its run in its report instead. `orx <command> --help` now prints that command's line from MROS's table.


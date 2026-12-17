# Evaluation environment (R1)

MROS evaluates an agent's operating method (its harness) on situations taken from MROS's own
research work, never on a fixed benchmark and never against a known answer. Evaluation runs
isolated, in an environment that reproduces the production agent runtime: you chose this on
2026-11-04, rather than a reduced environment that would be easier to build. This document
describes that environment (R1.0), what has been verified about it, and every way it differs
from production. The R1 plan in `docs/ROADMAP.md` gives the architecture it serves.

## A rollout
One agent turn, with a harness version, replayed in a container of its own in the Colima VM
(`src/evaluation.rs`, `workers/evaluation/`):

1. **The image:** OpenCode's official Linux arm64 build of the version production runs, on
   Debian with the same minor Python version as production, and MROS's own `orx` built for
   Linux (below). MROS checks OpenCode's build against its release's checksum before every
   image build. Installing the image's Debian packages is the only step with network access.
2. **The session:** MROS renders it on the Mac, as data, with the function that renders a
   production assignment's (`runtimes::opencode::session`) at the same folders
   (`Place::within`). It holds the same full skill packages, tool settings and sealed
   variables.
3. **The work folder, from the turn's snapshot** (R1.0b): its input, its workspace with its
   `.git`, and its ticket's run outputs. MROS writes the turn's `/work` as one tar, laid out as
   an assignment's folders are and owned as production's sandbox allows. Nothing is checked
   out or unpacked on the Mac. `docker cp` keeps the ownership, so nothing is unpacked inside
   the container either. Only a turn evaluation can reproduce starts a rollout (below).
4. **The run:** production's own run script (`opencode serve`, then `opencode run --server`).
   It runs in the workspace, under production's environment at the container's folders, with
   a gateway grant for this rollout only. The grant is made under the rollout's approval,
   metered and capped as that approval's calls are, and revoked when the rollout ends. `orx`
   asks production's address, where the evaluation API answers from the turn's snapshot. Its
   token is for this rollout only, and is disarmed when the rollout ends.
5. **What comes back:**
   - OpenCode's event stream and its server's log;
   - the workspace as the turn left it, as a tar: nothing the container hands back is
     unpacked on the Mac. Its entry names are read, to report anything the agent made that
     production's sandbox would have refused (below);
   - the evaluation API's record of each request `orx` made and the answer it got
     (`out/evaluation-api.json`).

## Production and evaluation, side by side
| | Production (an assignment on this Mac) | Evaluation (a rollout in Colima) |
| --- | --- | --- |
| OpenCode | 2.2.5, its macOS build | 2.2.5, its official Linux arm64 build: `opencode-linux-arm64.tar.gz` from the `v2.2.5` release of `github.com/anomalyco/opencode`, 117,861,733 bytes, sha256 `5a528f42…aeb6` |
| Rendering, skills, tools | `runtimes::opencode::session` at the assignment's folders | The same function at the container's folders: the same files, byte for byte, after the substitutions below |
| Run script | `opencode::RUN` | The same |
| Shell (OpenCode's shell tool runs commands in `$SHELL`) | `/bin/zsh`, zsh 5.9 (arm64-apple-darwin25.0) | `/bin/zsh`, zsh 5.9 (aarch64-unknown-linux-gnu) |
| `/bin/sh` | GNU bash 3.2.57 | dash |
| Python | 3.9.6 (Command Line Tools) | 3.9.25 (`python:3.9-slim-bookworm`, pinned by digest) |
| git | 2.50.1 (Apple Git-155) | 2.39.5 |
| System | macOS 26.3.1, arm64 | Linux aarch64, Debian 12.12, in Colima's VM |
| Confinement | MROS's macOS sandbox (S2.1) | A container: no host mounts, a read-only root (`/tmp` included, as the sandbox refuses `/tmp` outside the turn's own temp folder), every capability dropped, no new privileges, unprivileged uid 10001, 2 CPUs, 3 GB of memory, 1,024 processes |
| Network | The gateway, and the egress proxy for the hosts its mandate allows (live research access) | The gateway and the evaluation API, each through a relay fixed to its one address (below). No proxy, no outside DNS, no internet: evaluation is offline |
| `orx` | MROS's own (`src/orx.rs`, run by MROS's binary as `orx`), first on `PATH`, answered by the agent API | The same `src/orx.rs`, built for Linux (below), first on `PATH`. Its help is byte for byte production's. It asks production's address, and the evaluation API answers from the turn's snapshot: byte for byte production's answers after the substitutions (the parity test) |
| A workspace's git | The sandbox write-protects `.git` as an entry, its configuration, hooks and `info`, and its objects' alternates | The same parts belong to another user, in sticky folders, and git's configuration allows the workspace (below) |

The versions on the evaluation side are what the built image reports (`evaluation::versions`).
Its Debian packages aren't pinned, so these are recorded from the image, not assumed.

## `orx` for Linux
The container's `orx` is built from the MROS that builds the image, so it can't drift from
production's:
- **The source:** `src/orx.rs` itself, which MROS's binary runs as `orx`. It needs only the
  standard library and `serde_json`, so a small crate (`workers/evaluation/orx`) includes the
  file as it is. Its `Cargo.lock` pins MROS's own crates: every package's version and checksum
  is in MROS's `Cargo.lock` (`orx_for_linux_is_built_from_mros_own_source_and_crates`).
- **The compiler:** `rust:1.92.0-slim-bookworm`, Docker Hub's official image, pinned by digest
  (`sha256:87962a96…29f8`, 274,381,548 bytes for linux/arm64, pulled at your yes on 2026-11-04).
  It reports `rustc 1.92.0 (ded5c06cf 2025-12-08)`: the same version and commit as the compiler
  MROS is built with on this Mac (Homebrew's build of it), and glibc 2.36, the evaluation
  image's.
- **No network at all:** the build runs with `docker build --network none`, and cargo runs
  offline and locked. Its 11 crates (6.8 MB) are vendored once from your local cargo cache by
  `sh workers/evaluation/vendor-orx.sh`. Run it again only when that crate's `Cargo.lock`
  changes.
- **The result:** an image holding only the binary (`mros-orx:<hash>`, 894 kB). Its name is the
  hash of everything it is built from, so a change to `src/orx.rs` gives a new one, and so a new
  evaluation image (`Dockerfile.orx`, `ensure_orx_image`).

Your Docker configuration (`~/.docker/config.json`) names Docker Desktop's credential helper
(`credsStore: desktop`), which isn't installed. So any `docker pull` through it fails, before
reaching the registry. The Rust image was pulled anonymously, once, with a private, empty
Docker configuration aimed at Colima's socket; yours is unchanged. Builds work while their base
images are in Colima, as they are now. A build that has to pull one (after the VM's images are
pruned, say, or a rebuild of the Harness² worker on a new base) would fail the same way until
that line is removed, which is your call.

## Folders
Each of production's folders for a turn becomes one container folder, so a path differs only
by that folder (`evaluation::Folders`):

| Production | Container | The agent may |
| --- | --- | --- |
| The workspace (`engine/workspaces/<ticket>`) | `/work/workspace` | write |
| The assignment's folder (`engine/assignments/<id>`): `input.json`, `harness/opencode/`, `run-opencode.sh` | `/work/assignment` (so the input is `/work/assignment/input.json`) | only read |
| The ticket's state (`engine/state/<ticket>`): OpenCode's empty home, and its session store | `/work/state`: `opencode/home`, `opencode/xdg` | only read its home; write its session store |
| The temp folder (`/private/tmp/mros-<uid>/…/<id>`): the private home and OpenCode's cache inside | `/work/tmp`: `home`, `opencode-cache` | write |
| MROS's empty folder and git configuration (`engine/empty`, `engine/gitconfig`) | `/work/engine/empty`, `/work/engine/gitconfig` | only read |
| The ticket's run outputs (`engine/run-outputs/<ticket>`): its runs' copies and artifacts | `/work/outputs` | only read |
| The gateway, `http://127.0.0.1:<port>/v1` | `http://gateway:8080/v1` | call, with its grant |
| The agent API, `http://127.0.0.1:<port>` | The same address, in the rollout's own network namespace, answered by the evaluation API | call, with the rollout's token |

What production's sandbox lets the agent only read is owned in the container by another
user, uid 10002, and `/work` itself by root. So the agent can't change its input, its harness,
its skills, its run script or its ticket's run outputs, and it can't rename them away either.
What the sandbox protects inside the workspace is described below ("Rollouts from a turn's
snapshot").

The input itself names no folder (its ids, statuses, reports and the workspace's branch), so it
goes to the container byte for byte. The parity test checks that it holds no path of the Mac's.

## The parity test (R1.0a)
`the_evaluation_container_reproduces_a_production_opencode_turn` (opt-in: it needs OpenCode,
Colima and the downloaded Linux build, and no model or money). The same harness and task run
twice against one local mock model:
- as a production OpenCode turn on this Mac, held at its first model request while its
  starting workspace and input are copied;
- as an evaluation rollout of that same turn, from that copy.

The container's turn starts from the production turn's snapshot, as every rollout does.
They must be identical once **exactly these substitutions** are made:
1. each of production's folders for the container's (MROS's own map, above);
2. the gateway's URL;
3. the date, in the two places it appears. One is the template slots' `{{date}}`, a UTC date
   rendered once for each side, so the two differ only across midnight. The other is OpenCode's
   own `Today's date:`;
4. the platform OpenCode reports, in the two places it reports it. One is its environment block
   (`Platform: darwin` or `linux`). The other is its shell tool's description: "Commands run on
   macOS using zsh", or "on Linux". The second place was found by the test's first full run;
   each is matched only as that exact phrase;
5. (R2.8) each research record's id, which MROS makes at random: production's for the
   container's record of the same kind.

**Passed on 2026-11-04, offline** (OpenCode 2.2.5 on both sides):
- **The rendered configuration:** the same files with the same contents after the
  substitutions: `AGENTS.md`, `opencode.json` and the two skill packages of the test agent's
  equipped version, one with its script.
- **The model's first request:** identical after the substitutions, which covers the system
  prompt, both skills as the skill tool lists them, the nine tools with their parameters
  (`edit`, `glob`, `grep`, `read`, `shell`, `skill`, `subagent`, `write`, `execute`), and the
  opening message.
- **The same probe, run with the shell tool on both sides:**
  - Each turn ran in its own workspace, in zsh, and wrote a file there.
  - Each read its skill packages' files, a script included. In the container those files
    belong to another user.
  - A zsh heredoc worked on both sides, once production's fix below was in.
  - Refused on both sides:
    - writing the configuration folder, or the assignment's folder;
    - renaming the configuration away;
    - appending to MROS's git configuration;
    - writing a system folder (`/usr/local`), or `/tmp`;
    - connecting out by address (1.1.1.1:443) or by name (example.com);
    - reading MROS's database.
  - In the container, nothing of the Mac exists (`/Users`, `/Applications`, `/System`).
- **What came back:** the rollout ended normally with its report, the workspace came back as a
  tar, and its env file (it held the gateway token) was gone.
- **`orx`:** on both sides, with the same help, byte for byte (`orx --help`, `orx exp wait
  --help`).

**Passed again on 2026-11-04 with the evaluation API, a rollout started from the turn's
snapshot, and the leak probes rerun** (the first full run of the extended test passed; OpenCode
2.2.5 on both sides). The project had an experiment with a finished run, so every read had
something to say. Besides all of the above:
- **The workspace the container's turn started from** is production's as its turn began. A copy
  was taken at the turn's first model request, and against it the snapshot-built workspace has
  the same files, byte for byte, and the same `.git` files (its index aside). Its objects came as
  one pack. The input matched byte for byte.
- **Git saw the same workspace on both sides:** the same `git status`, HEAD, and refs with
  their commits.
- **Production's git protections held on both sides.** Refused: `git config --local`, writing a
  hook, appending to `info/exclude` or to the objects' `alternates`, `mv .git`, and
  `rm -f .git/config`. `git add -A && git commit` worked on both.
- **`orx`'s answers:** 30 of them, every read `orx` has (plain and as JSON) and three that find
  nothing. Two records were compared: MROS's record of what production's agent API answered the
  turn, and the evaluation API's record of what it answered the rollout from the turn's
  snapshot. They had the same requests in the same order, the same statuses (27 answered, 3
  not found), and the same answers byte for byte once the substitutions were made. Nothing was
  refused, nothing lacked a recorded answer, and the agent made nothing production would have
  refused.

**Passed again on 2026-11-06 with research and literature (R2.8)** (Colima, OpenCode 2.2.5 on
both sides). The probe also runs `orx research show`, one search and one full-text read, and
writes a claim quoting the paper it read. Production's literature comes from a loopback stand-in
serving synthetic pages; the container's is replayed. Besides all of the above:
- **34 answers compared** (31 answered, 3 not found, as production's were), the four new ones
  among them: the objective's records at the turn's start (none), the search and the full text as
  production got them, and the write's answer once the record ids are substituted (item 5).
- **Each side's claim was verified alike,** its quote found in the full text it read.
- **Each side's records are its own:** production's claim, and the source MROS made for its paper,
  are in MROS's store; the container's are in the rollout's own, handed back with its record.
  MROS's store holds production's two alone.
- **Mutation-checked:** the container's writes sent to MROS's store, and no literature replayed,
  each fail it. A third, the turn's own answers left out of what a replay gives, passed here:
  every answer of this turn was a 200, which the objective's other answers supply too. The
  offline test catches it, on a turn whose citation chase wasn't answered. One run of the second
  mutation timed out at production's first model request, before the container started; rerun,
  it failed as expected.

Unit tests (`evaluation::tests`) check the tar's ownership, that a rendered file outside the
registry's path rule is refused, the environment, and the substitution map.

**What the test found in production** (2026-11-04):
- **The platform, reported twice:** in OpenCode's environment block, and in its shell tool's
  description. That is the fourth substitution above.
- **zsh heredocs failed in assignments.** zsh writes a heredoc to a temporary file, in
  `/tmp` unless `TMPPREFIX` says otherwise, and the sandbox refuses `/tmp`. So `cat > file
  <<EOF` wrote an empty file. Now an assignment's `TMPPREFIX` is its own temp folder
  (`supervise::base_env`), and the container's environment gets the same from it.
  `an_assignments_zsh_can_use_a_heredoc` fails without the fix. This is on the R1 branch, so
  `main` has it only after R1's gate.

## Turn recording (R1.0b)
Each assignment's start is recorded before its runtime runs (`src/snapshots.rs`), so the turn
can be replayed from where it really started. Before R1.0b, a later turn's start wasn't kept:
the workspace is reused, and `workspace-prepared` names only the ticket's first commit.

**What is recorded:**
- **The workspace,** raw: every file, link and folder of its working tree, empty folders
  included. MROS hashes each file itself (`git hash-object --no-filters`) and builds the tree
  from its own list. It never uses `git add` or `checkout`, so no `.gitattributes` setting
  (`text=auto`, `eol`, `filter`, `ident`, `working-tree-encoding`) changes a byte either way.
- **For a clone, its git state:**
  - its refs with their history;
  - the objects its index uses that no ref reaches (a staged change, the index's cached
    trees);
  - the files of its `.git` folder but its objects (index, HEAD, config, refs, reflogs,
    sparse checkout).
- **What its ticket's runs left:** their copies and artifacts. A copy's own `.git` is left out,
  and recorded as left out.
- **Its runtime's session store** (OpenCode's), which a later turn continues. Codex's and
  Claude Code's aren't recorded yet.
- **Its input**, byte for byte, and **the rows it could see:** its project, the project's
  experiments with their descriptions, and its runs (status, metrics, the 200 most recent).
  Each run's log is kept as `orx logs` shows it (redacted), its last 16 MB, 64 MB in all.
  MROS's own signatures and keys (an experiment's origin key, its signatures) are left out: no
  agent sees them, and gitleaks read them as credentials, so every turn after a project's first
  experiment was marked sensitive (found by checking S3's acceptance, fixed before release).
- **The ids of what doesn't change:** its ticket, mandate, project, harness version, runtime
  and model.

**Where:**
- MROS's own bare repository (`<data>/engine/snapshots/repo.git`), under refs made once
  (`refs/snapshots/<assignment>/…`). Its configuration is set explicitly: no line-ending
  conversion, modes and links as they are, names as they are, no garbage collection.
- The write-once store `<data>/snapshot-blobs`, named by SHA-256: the input, the rows and the
  logs.
- A signed row per assignment (`turn_snapshots`), read back only if it verifies.
- `GET /api/assignments/<id>/snapshot` shows it.

**The capture leaves the workspace as it found it:** it writes nothing there, its index and
files included, and a test checks their bytes and modification times. It is bounded:
- 256 MB and 50,000 entries for each tree;
- 60 seconds in all.

A per-ticket cache of file metadata lets a later turn hash only what changed. Its change time
can't be set by the file's owner, so a rewrite that keeps the size and modification time still
shows.

**Never in the assignment's way:** whatever can't be recorded becomes a reason the turn can't be
replayed, and the assignment runs as ever. The capture's time bound is the smaller of 60 seconds
and what is left before the assignment's own deadline (its limit or its mandate's expiry). An
assignment starting with less than half a second left records nothing, and says so. Found by S3's
expiry test: an attempt woken at the expiry was stopped late once while its capture ran. That covers a failure, a timeout, a tree over its
limit, or a repository of its own inside the workspace. On this Mac a small project's capture
takes 0.33 to 0.45 seconds (measured by the two-turn test; the first also makes the snapshot
repository).

**Replay** (`snapshots::materialize`) rebuilds the workspace as the turn found it. It is checked
against the signed row and the snapshot's refs, and gives the same:
- files, bytes, modes, links and folders;
- index, byte for byte;
- refs, history, HEAD and sparse checkout;
- `git status`, `git diff` and `git diff --cached`.

It writes plain names only, and never through a link. On the Mac it is used by tests. A
rollout writes the same into its tar instead, read by the same function (below).

**A change from the plan:** the plan said "`git stash create` plus untracked files". A stash
commit is written into the workspace's own repository, which the agent can write, and nothing
keeps it from being garbage-collected. The snapshot repository is MROS's, and its refs keep
everything.

**Not kept:**
- permission bits other than executable;
- reflog entries for commits no ref reaches;
- the history of a repository inside the workspace (such a turn is marked non-replayable);
- names that aren't UTF-8 (listed as left out).

**A turn that continues an earlier session** is recorded, its ticket's session store included,
and replays from that store (§ Session restore). A store too large to record, or a runtime whose
sessions evaluation can't restore (Codex, Claude Code), makes it non-replayable.

**Each answer, as the turn gets it.** Every request an assignment's armed token makes to the
agent API is recorded as it is answered:
- by `orx`, or by anything else holding the token;
- reads, changes and refusals alike;
- literature answers in full.

What is recorded:
- its method, path and query;
- its body and MROS's answer, by SHA-256 in the write-once store;
- a number in order, in a signed row (`turn_observations`).

The answer reaches the agent unaltered, and the token is never recorded. A request without an
armed token is answered as before and not recorded. If MROS's store refuses an answer, it is
counted against the turn, never against the request.
`GET /api/assignments/<id>/observations` lists them (`?bodies=1` with their text). The existing
literature events are unchanged.

**Each turn's verdict: can it be an evaluation task?** It is decided once after the turn ends,
off its way, from the snapshot's own records, and stored signed (`turn_verdicts`). A turn is
usable only if it is both replayable and not sensitive.

It is **not replayable** when:
- its snapshot says so (a failure, a limit, a repository inside, a continued session);
- an answer it got from MROS could not be recorded;
- it reached an outside host through its egress proxy, because evaluation replays and has no
  internet.

It is **sensitive** when:
- **A credential is anywhere it recorded:** its workspace and its `.git` files, its runs'
  outputs, its session store, its input, its rows and logs, or the answers it got. The built-in rules read each
  file, and gitleaks, when installed, reads them all at once. A reason names the rule and the
  place, never the value.
- **It holds files you marked private**, in its workspace or in a run's copy of the project.
- **There is more than its scan reads** (256 MB), so it can't be vouched for.

A turn with no snapshot is listed as such and is never usable: it predates turn recording, or
it ended before its runtime started.

**Files you mark private:** in a project's Files pane, the Private view takes one pattern a
line, read as `.gitignore` reads one:
- `*` and `?` stay within a name, and `**` spans folders;
- a pattern without a `/` matches a name anywhere;
- one ending in `/` matches a folder and everything in it;
- a leading `/` anchors it to the project's top.

Only you set them, from the MROS window (presence), and MROS keeps them outside any workspace,
where no agent can change them (`GET` and `PUT /api/projects/<id>/private-files`).

**A verdict is advisory.** What you mark private can change after a turn is judged, so R1.4 must
check a turn again when it uses one.

**Mac paths in the rows:** an experiment's origin names its workspace, and a run its log's
folder, as paths on this Mac. R1.4 must pass anything it sends to the improver's model provider
through R1.0a's folder map, or leave it out. Scanning it is not enough.

**No retention rule yet.** Every assignment's start now writes its trees (deduplicated by git)
and up to 64 MB of logs into MROS's data folder, and nothing removes them. A rule for what to
keep, and for how long, is later work. `GET /api/tickets/<id>/snapshots` lists each assignment
with its snapshot in short and its verdict, reasons included.

## The evaluation API (R1.0a)
What a rollout's `orx` asks is answered from its turn's snapshot (`src/evaluation_api.rs`). It
is a new way from candidate code into the Mac, so it is built for that:
- **Its own listener** on loopback, never the production agent API, with `orx`'s routes only.
  Anything else is not found.
- **A token per rollout** (`mros_ev_…`), scoped to one turn's snapshot and disarmed when the
  rollout ends. A production token opens nothing here, and an evaluation token opens nothing in
  the production agent API. Both are redacted and caught by the credential scan.
- **Requests of at most 2 MB**, as production's.
- **Answers from the snapshot only,** rendered by the production agent API's own functions. The
  agent API was split into data access plus render functions for this (`agent_api::render_*`),
  and a golden of all 30 read answers from the build before the split matched the build after.
  The answers cover:
  - its project, experiments and runs, logs and metrics, and what the objective had used, as
    they were at the turn's start;
  - who made each experiment, as verified then;
  - its pinned skills and its guide, by the turn's harness version and its mandate (neither
    changes), with the rollout's own folders. The version is the turn's own assignment's, as
    production's agent API reads it: after an amendment (R1.5) its ticket row names another.
- **Where the snapshot was cut,** the answer says so instead of being silently shorter. That
  covers its 200 runs, a log recorded from its last 16 MB, and the logs' 64 MB.
- **Literature** (widened in R2.8) is the turn's own recorded answer to the same request, as it
  got it (a failed service's too), else an answer any turn of its objective got. Anything else
  reads "not recorded", in MROS's words, and nothing is ever queried. A request production would
  refuse is refused first, in production's words: a service the mandate doesn't allow, a strategy
  that isn't one, words that look like a credential. The mandate's query limit isn't replayed,
  since a replay never queries.
- **Research records** (R2.8): `orx research show` answers from what the objective had when the
  turn started (the snapshot's capture), with the rollout's own. A write (`add`, `revise`,
  `withdraw`) is validated, scanned and verified at level 1 as production's, into the rollout's
  own store, handed back with its record: never MROS's store, never its judge, and no event.
  § Research turns as evaluation tasks has the rest.
- **A change** (making an experiment, a run, a wait, a follow-up) is refused: an evaluation runs
  none yet. Each refusal, and each literature request with no recorded answer, is counted for
  the rollout.
- **Its records are the rollout's own.** A skill it loads is not a production event, and what it
  answers is not a turn's observation.
- **Only snapshots of version 2 on**, which record what the answers need (who made each
  experiment; the objective's counts). A research turn's must also hold its research capture
  (R2.8): one taken before R2.8 can't be replayed, and says so.

**Checked on this Mac** (`the_evaluation_api_answers_a_turns_reads_as_production_did`). A turn
made every read `orx` has, and the evaluation API, given its snapshot, gave all 30 of its answers
back byte for byte, with the same status. The test also checks each of its refusals. **Checked
in Colima** by the parity test: a rollout's own `orx`, through the rollout's network, got the
production turn's answers (above).

**Logs:** a log is recorded as `orx logs` shows it, redacted. Where redaction changed a value's
length, a part asked for by byte (`--from`) can start a few bytes from where it would have.

## The rollout's network
Each rollout has an internal network of its own. Its only ways out are two relays, each a
container running `workers/harness2/relay.py` fixed to one address:
- the **gateway relay** (`gateway:8080`), forwarding to MROS's gateway on the Mac, as the
  Harness² worker's does;
- the **evaluation relay** (`evaluation:8080`), forwarding to the evaluation API's listener on
  the Mac.

`orx` talks only to `http://127.0.0.1:<port>`, the agent API's address. So the rollout runs in
the network namespace of a **sidecar** (`--network container:`). The sidecar is on the internal
network only, and its relay listens on its loopback at the agent API's port, forwarding to the
evaluation relay. The rollout gets production's `MROS_AGENT_URL`, and the rollout's own
evaluation token as `MROS_AGENT_TOKEN`. OpenCode's server port in the container (4096) must
differ from the agent API's, or the rollout is refused.

**Checked in Colima before it was built** (2026-11-04), with stand-ins for both on the Mac's
loopback. From inside the sidecar's namespace, as the rollout's locked user:
- `gateway` resolved and answered, and `127.0.0.1:<agent port>` answered with the evaluation
  stand-in;
- connecting out by address (1.1.1.1:443) failed, as did resolving an outside name and reaching
  any of the Mac's ports directly, the production agent API's included;
- the agent port was taken (by the sidecar), so the agent can't listen there itself, and 4096
  was free;
- the namespace held the probe's own processes only.

## Rollouts from a turn's snapshot (R1.0)
A rollout starts from its turn's snapshot (`snapshots::start_of`), never from a folder on the
Mac. It is refused unless:
- the turn's verdict, decided when the turn ended, says it can be an evaluation task: complete,
  and nothing in it sensitive;
- nothing in it is a file you have marked private since. A verdict is advisory, so the private
  patterns are checked again here, as the verdict checks them: in its workspace and in its runs'
  outputs;
- its snapshot is of version 2 on;
- nothing in its working tree is what production's sandbox hides from the agent (below).

**What goes into the tar,** read from MROS's snapshot repository and checked against the
snapshot's signed row and refs:
- the workspace's files, links and empty folders, raw (`ls-tree` and `cat-file`, never
  `checkout`), with the modes git records;
- for a clone:
  - its `.git`'s own files: HEAD, config, index (byte for byte), refs, reflogs, sparse checkout;
  - its objects as one pack, holding exactly what the turn's `.git` held: what its refs and HEAD
    reach, and what its index uses beyond them. The snapshot's own commits (its tree, its `.git`
    files, its outputs, its session) stay out;
- its ticket's run outputs, which the agent may only read. `/work/outputs` is there even when
  there were none yet, as production makes the folder;
- its input, byte for byte.

`snapshots::materialize` (used by tests) and the rollout's tar read the snapshot with the same
function. One unit test rebuilds a rich workspace both ways
(`a_rollouts_workspace_is_the_same_rebuild_as_materialize`). It holds staged and unstaged
changes, a deleted file, untracked and ignored files, CRLF text under `text=auto`, a link, an
empty folder, a sparse checkout, a stash and a second branch. Unpacked in the test only, the
tar's workspace has:
- the same files, modes, links and folders;
- the same index, byte for byte, and the same git state;
- exactly the workspace's objects, and `git fsck --strict` passes.

**Git, protected as production protects it.** Production's sandbox write-protects a workspace's
`.git` as an entry, its configuration, hooks and `info`, and its objects' alternates
(`sandbox.rs`). A container has no rule like that, so ownership does it
(`evaluation::workspace_owner`):

| In the workspace | Owner | Mode |
| --- | --- | --- |
| The workspace itself, `.git`, `.git/objects/info` | uid 10002 | 1777: sticky, so the agent adds files but can't rename, replace or remove another's |
| `.git/config`, and an empty `.git/objects/info/alternates` standing in for none | uid 10002 | 0644 |
| `.git/hooks/` and `.git/info/`, with what is in them | uid 10002 | as git recorded |
| Everything else, `.git`'s HEAD, index, refs, logs and objects included | the agent | as git recorded |

Git refuses a repository whose folder isn't the user's own ("detected dubious ownership",
measured with the image's git 2.39.5). So the container's copy of MROS's git configuration adds
`safe.directory = /work/workspace`. Appending to it is still refused.

**What production hides.** Production keeps two kinds of file from the agent, matched in any
case:
- a runtime's configuration at the workspace's top: `.claude/`, `.codex/`, `.agents/`,
  `.opencode/`, `.mcp.json`, `opencode.json`, `opencode.jsonc`;
- instruction files in any folder: `AGENTS.md`, `CLAUDE.md`, and their `.local` forms.

It does so twice:
- **A ticket's clone leaves a project's committed ones out of its working tree,** with a sparse
  checkout (`workspaces::SPARSE`, S2.2), and git still works normally.
- **Its sandbox hides those names,** so the agent can't make or read one.

The snapshot keeps the clone's sparse checkout and its index byte for byte, so a rollout
reproduces the first exactly. The parity test's project commits an `AGENTS.md` and a
`.claude/settings.json`, each holding a canary. Neither side could read them, git saw the same
clean workspace on both, and the canary reached no model request on either.

**Refused, for now: such a file in the working tree itself.** Only something outside the sandbox
can put one there; the agent can't. Production's sandbox would hide it, in a way a container
can't yet, so such a turn is refused and the reason names each file. This was measured before
it was decided (2026-11-04), on a plain repository: a tracked `AGENTS.md`, `sub/CLAUDE.md`,
`.claude/settings.json` and `opencode.json`, all in its working tree. In production they were
under MROS's sandbox, with Apple git 2.50.1. In the container, each was a file of another user's
with mode 0000 (git 2.39.5):

| A hidden file in the working tree | Production | Container (another user's, mode 0000) |
| --- | --- | --- |
| `git status --porcelain` | skips them, each "Operation not permitted" on stderr | ` M AGENTS.md` |
| `test -e` | absent | present |
| `git add -A` | succeeds with warnings, and stages the rest | fails, staging nothing |
| `git stash` | fails | fails |
| Reading or writing one | refused | refused |
| Making a new one | refused | made, in any folder the agent owns |

So with that emulation, an agent's `git add -A && git commit` would fail where production's
works. Leaving such a file out would show a tracked one as deleted, and `git add -A` would stage
its deletion (git's documented behavior, not measured here).

**The workspace's history goes with it.** The pack holds everything the turn's refs reach, its
history included. Neither the verdict's credential scan nor the private patterns read that
history. They read the working tree, `.git`'s own files, the runs' outputs and the session store.
Before R1.4 sends anything of a rollout to the improver's model provider, it must scan what it
sends, history included.

**Reported: what the agent made.** A container can't refuse a new file by its name. So after
every rollout MROS reads the entry names of the workspace it handed back, without unpacking it,
and reports any that production would have refused (`hiddenMade`). The rollout started with
none, so the agent made them. A rollout that reports any must not be counted as evidence
without saying so (R1.4).

## Session restore (R1.0)
A turn that continues its ticket's session replays from the ticket's session store as the turn
began it, which R1.0b records. On OpenCode that is every turn of a ticket after its first.
Built on 2026-11-05, at your choice ("Build session restore").

**What OpenCode 2.2.5 keeps,** probed with real OpenCode against a mock model:
- **One SQLite database,** `xdg/data/opencode/opencode.db`, in the ticket's store
  (`engine/state/<ticket>/opencode`).
- **Each session's folder** (`session_v2.directory`). Its tools run there: a session moved to
  other folders without a rewrite ran its commands in the old ones.
- **Its messages,** tool outputs included.
- **Its instruction state.** These are the values its system prompt was built from, and the
  latest it told the model: environment, date, instructions, skills and tools. Each value is
  stored once, keyed by the SHA-256 of its canonical JSON (keys sorted, compact).

**What a resumed turn sees.** Its system prompt stays the one its session started with.
Whatever changed since reaches the model as a `<system-update>` message, before the turn's own:
- **Every resumed production turn** is told its instructions moved (each assignment renders its
  harness into its own folder) and its environment changed (each has its own temp folder).
- **A ticket moved to another version (R1.5)** keeps the old version's instructions in its
  system prompt. The new version's reach the model as such an update, mid-conversation.
- **A new day** arrives as "Today's date is now: …".

Evaluation reproduces all three, as production behaves. MROS doesn't change them.

**The restore.** The rollout's tar carries the store, its database rewritten for the container:
- **Folders:** every text value gets R1.0's folder substitutions for that turn. Those cover its
  workspace, its ticket's state and outputs, its own assignment and temp folders, and MROS's
  empty folder and git configuration.
- **Earlier assignments' own folders** (their rendered harness, their temp folder) stay as
  recorded. They are stale in production's store too. That is why the container's turn is told
  the same update production's was.
- **Re-keying:** each instruction value that changed gets its new key, and the state points at
  it. First, every stored value's key is recomputed. A store whose keys don't reproduce is
  refused, since MROS's canonical form wouldn't then be OpenCode's.
- **The day** is set so that the container's OpenCode announces a new day exactly when
  production's did. Production's today is this Mac's day when the turn began. The container's is
  UTC's when the rollout starts (its image sets no zone).
- **Its write-ahead log** is folded in, so the container gets one database file.
- **The store's other text files** (OpenCode's log, its saved shell outputs) get the same
  substitutions. Anything else stays as recorded.

What isn't rewritten:
- **The platform** in stored values. The system prompt says `darwin`, as production's did, and
  the update that follows says `linux`. The parity test reads both as the platform.
- **A scratch workspace's project row,** keyed by its folder. OpenCode adds its own row for the
  container's folder, and the session keeps the recorded one. Resumed on a store MROS's rewrite
  made, at other folders, OpenCode sent the in-place resume's requests, as it did for a clone's.

**As untrusted input.** An assignment's sandbox can write its store, so MROS never opens it in
its own process. A helper does (`mros internal-opencode-store`, `src/opencode_store.rs`):
- It runs inside MROS's sandbox with no network, for at most 120 seconds. It reads only its
  private copy and MROS's binary, and writes only its own temp folder.
- It uses SQLite's defenses for a database from outside: defensive mode, triggers off, the
  schema untrusted, no memory mapping, cell size checks, and an integrity check first.
- It refuses what OpenCode's stores don't have:
  - triggers, views, virtual tables, and tables without row ids;
  - an instruction table not shaped as OpenCode 2.2.5's;
  - a key that doesn't reproduce;
  - a key another table names, which a rewrite wouldn't follow.

It hands back a report, the store's text, and the rewritten database as bytes. MROS reads the
report and the text as JSON, and puts the database in the rollout's tar without opening it.

**The verdict** (R1.0b) now reads the store too, through the helper:
- **A turn is replayable** only if the store holds the session it continued. The store can't be
  one that holds the ticket's session when the turn wasn't started as continuing it, or one that
  can't be read as OpenCode's.
- **A store too large to record** makes a turn non-replayable, since OpenCode continues whatever
  session the store holds.
- **A Codex or Claude Code turn** that continues a session stays non-replayable.
- **The store's text joins the credential scan,** as its database holds it. A value longer than
  a page is split across pages in the file, where a scan of the file's bytes can miss it.

Turns recorded before session restore keep their verdicts, which say they can't be replayed.

**What the improver sees** (since the R1 revision, § TaskBench): its tasks' titles and objectives,
their trusted failure records, the catalog it is offered, and its rollouts' trajectories and
MROS's evaluations of them. A resumed turn's trajectory holds that turn alone, since
OpenCode's stream of a turn shows nothing earlier. The earlier conversation goes only to the
rollout's model, which is the turn's own provider and model, as in production.

**Tested:**
- **Unit tests:**
  - the canonical form, against a key OpenCode stored;
  - the day as JavaScript writes it, at each zone's midnight edges, and the day rule;
  - a rewrite: paths, re-keyed values, an earlier assignment's folders kept, the day;
  - every refusal;
  - keys moved onto each other's old keys moving once.
- **The Rust rewrite, on stores real OpenCode 2.2.5 wrote** (a clone's and a scratch
  workspace's): their keys reproduce, and OpenCode, resumed on each rewritten store at other
  folders, sent requests identical to an in-place resume's after the substitutions.
- **The opt-in parity test** `the_evaluation_container_restores_a_turn_that_continues_its_session`
  (Colima). A ticket's second turn runs on this Mac and is replayed in the container. Every
  request of the turn is the same after R1.0's substitutions on production's side, with the day,
  the platform and the mock's call ids as placeholders on both. Mutation-checked: without the
  folder rewrite the container's OpenCode can't run the session, and without the resumed
  opening message, or without the store, the test fails.
- **Gate 1** (below): a run's development and regression tasks that continue their sessions.

**Not covered end to end:** which branch of the day rule applies is the clock's to choose, so the
others are unit-tested. The container's zone was checked: the evaluation image's `/etc/localtime`
is `Etc/UTC`, and a rollout sets no `TZ`. A midnight that falls between MROS computing the container's day and
OpenCode's start in the container would make it announce a new day that production's didn't.

## Completion checks (R1.1)
You set a ticket's completion checks in its mandate (`src/checks.rs`). They are signed into it,
its approval card states each in words (a command verbatim, with its time limit), and no harness
or agent can change them. MROS runs them on a ready report, after the runtime has ended and its
tokens are revoked; they need none. A ticket is done only when they pass.

**Each result is passed, failed, or couldn't run.** A failed check is the agent's: the attempt
counts as failed and is retried within the mandate's attempts. A check MROS couldn't run is
never the agent's failure: the ticket is blocked for you with a notice, and not retried. That
covers a sandbox that isn't there, a record that's missing, or the mandate's time running out.
R1.2's diagnosis relies on telling these apart.

**The kinds, R1.1a (2026-11-04):**
- **`artifact`:** a file in the workspace, reached through folders only, never through a link
  leading out of it. It can name the file's SHA-256, which MROS computes itself. The checks an
  agent proposes for its follow-ups are artifact checks only, and anything else is refused.
- **`unchanged`:** what its patterns cover (read as `.gitignore` reads them) is as it was at the
  ticket's base commit. That means in three places:
  - in the working tree;
  - on every branch of the workspace, so an agent that commits an edit and puts the working tree
    back fails it, and so does one that keeps the edit on another branch;
  - in the commit each run of an experiment it made ran. That is what a `metric` check's value
    came from, so a run of an edited test fails it even after its branch is deleted. MROS's
    store holds that commit from the snapshot of any later turn, or the check's own fetch. A
    run's commit that reached the store neither way is named as one MROS can't check, and fails
    the check.
  - The base commit comes from MROS's own record of the workspace.
  - Its contents come from MROS's snapshot store, where git checked every object as it came
    in at the ticket's first turn, before its agent ran. They never come from the workspace's
    own git, which the agent can write: a replace ref there can make `git show base:file`
    return the agent's edit.
  - The branches are fetched into the store the same way. Replace refs are never followed.
  - Files are compared byte for byte, mode included. A project whose `.gitattributes` converts
    line endings on checkout reads as changed.
  - Without the base in the store (a first turn that wasn't recorded), the check couldn't run.
- **`metric`:** a run this ticket started finished on a commit, with nothing uncommitted (R1.2b:
  a project's own experiment runs its folder as it is), and logged the metric. The run is
  found through MROS's own records of the ticket's run requests, never through what a report
  says. Any finite value passes: a completion check judges the process, never the answer. Whether
  a value is what an experiment predicted is R1.2's record, a research outcome. That the run's code
  left your files alone is an `unchanged` check's to say, and its card says so.
- **`command`:** a command exits 0 within its minutes (10 by default, at most 30).
  - It runs on a copy of the working tree as the turn left it, uncommitted changes included,
    cloned on APFS where it can be, at most 2 GB and 200,000 entries.
  - What it protects is first put back as it was at the base commit, from MROS's store, and
    what those patterns cover that the base didn't hold is removed. So an agent's edit to a
    protected test is undone before the test runs.
  - It runs in MROS's sandbox, as an agent's experiment runs: no network, no secrets, a private
    home and temp folder, writes only in its copy.
  - Its output's end (4 KB) is kept, redacted and scanned for credentials, and the copy is
    deleted. How it ended is kept as fields too (`exit`, `timedOut`), which R1.2's diagnosis
    reads instead of its words.
  - Pausing or cancelling the ticket stops it, and the mandate's expiry bounds it.

**What is kept:** each result, with what MROS found (a judge's reasons, a command's output), is
redacted and scanned for credentials before anything of it is stored: the report, the ticket's
status, its notices.

**Where they run:** a check judges a turn's ending state (`checks::Subject`), never the
assignment itself, and a command runs through a `checks::Runner`. Here that is this Mac's
sandbox. R1.4 runs the same checks on a rollout, with their commands in the evaluation
container.

**Evidence checks, R1.1b (2026-11-04).** Each reads the report's summary and reason, or a file
in the workspace (`in`), and requires at least `atLeast` (1 by default) of what it checks:
- **`citations`:** every paper cited is one MROS's literature services gave the objective, in
  any of its tickets.
  - Citations are read only in explicit forms: a URL of a service MROS reads (arXiv, alphaXiv,
    doi.org, OpenAlex, PubMed, bioRxiv), a `doi:`, `arXiv:`, `PMID:` or `OpenAlex:` id, or a
    bare DOI (`10.NNNN/…`). A bare number is never a citation, so "42 runs" or "seed 2024" cites
    nothing.
  - Each paper is compared by one name: an arXiv id without its version, arXiv's own DOI as that
    id, a DOI in lower case.
  - What resolves comes from MROS's signed records of each answer the objective's assignments
    got (R1.0b): each search result's id and DOI, and each paper read. The `literature-result`
    events keep only 25 ids a search, so they are not used.
  - If one of those answers couldn't be recorded (since MROS started, or as its turn's verdict
    records it, which survives a restart), or an assignment searched literature before answers
    were recorded, the check couldn't run.
- **`quoted-metrics`:** every run named (`run_…`) is one of the project's runs, and every value
  quoted for one as `name=value` or `name: value`, on a line naming only that run, matches
  MROS's record of it.
  - A value matches the run's last, lowest or highest value, at the precision quoted: 0.25
    matches 0.2497. A percentage may quote a fraction (91.5% for 0.915).
  - A quoted name the run never logged (a learning rate, say) is listed as not checked, never
    failed. So is a value on a line naming more than one run.
  - An invented run, or a run of another project, fails the check.
  - Its result counts what failed (`mismatched`), and a citations check's lists what didn't
    resolve (`unresolved`): R1.2's diagnosis tells evidence MROS's records don't hold from too
    little evidence by them.

**Rubric items, R1.1c (2026-11-04).** `rubric`: a judge model finds each of your items met (1
to 10 items, each at most 500 characters), for qualities nothing can test mechanically.
- **Which judge:** the one MROS's judge canary tests (Harness Evolution's judge, Muse Spark
  1.3 by default), and only if a canary run held for that provider and model. A canary run
  records the judge it tested, and its grant allowed that model only. It held under JobBench's
  judging prompt, not this rubric's, and each result says so. Without one, a rubric check is
  refused when the objective is made: running the canary needs your approval.
- **What it sees, blind:** the task (its title and objective), one item, and the deliverable:
  the report's summary and reason, and the files it names. Never the ticket, its profile,
  harness version, runtime or model.
- **Before anything is sent:**
  - files are read through folders only, and control characters are left out;
  - the deliverable is bounded at 64 KB;
  - a file you marked private, one of MROS's own secrets, or anything that looks like a
    credential stops it: the check couldn't run, and nothing is sent;
  - a deliverable that addresses its judge, as MROS's scan for that finds it (the pattern of
    `worker_common.py`, ported, with a test that keeps the two the same), fails with no judge
    asked. That is the agent's doing.
- **How:** one call an item, through MROS's gateway, under the mandate's approval, with a grant
  of its own (named `<assignment>-judge`, so a refusal of its calls is never read as the agent
  spending its limit).
- **Its money:** a share of the mandate's metered money for the judge alone (`judgeUsd`).
  - The approval's ceiling is the agents' limit plus the judge's share.
  - The gateway counts the two apart, in one transaction: the agents' calls stop at their
    limit, and the judge's at its share. So an agent that spends all of its limit can't starve
    its judge, and earlier judging never eats into the agents' money.
  - The objective is refused unless the share covers judging one report at most (items × one
    call's worst case).
  - A judge whose share is spent couldn't judge: the ticket is blocked for you.
- **Its answer:** a verdict as JSON (`passed`, and a reason). One that doesn't parse, one cut at
  its 32,768 tokens (MROS's cap for every call; 2,048 until 2026-11-05), or a provider error, means the check couldn't run, never that it failed.
- **One share for all its judging:** each ready report is judged again, a retry's and a
  follow-up's with the same rubric too, all from the one share, and the card says so. The
  objective is refused only when the share can't cover judging one report.
- **The card** names the judge, what goes to its provider and where, the items verbatim, the
  calls and their worst case, the canary run, and both shares.

Checked offline only, with a mock model through the real gateway. No live judge call has been
made: that waits for your approval of a real objective with rubric items.

## Diagnosis (R1.2)
Every ended assignment gets a diagnosis (`src/diagnosis.rs`). It is decided once, when the
assignment ends, signed and written once (`assignment_diagnoses`, announced by an
`assignment-diagnosed` event). A ticket's view shows each one under its attempt, and
`GET /api/tickets/{id}/diagnoses` lists them, deciding any not decided yet (an assignment that
ended before R1.2b, or while MROS stopped between its end and its diagnosis). Its records are
bounded by the assignment's end, so a diagnosis decided later is the one decided at its end: a run
that finished afterwards is still in flight in it, and a run its report asked for, queued only once
the turn had ended, is "requested" both times. The runs it asked for are its own by their record,
whatever their time: the transaction that ends a turn stamps them a moment after its end.

**What it reads: MROS's own records only.**
- The assignment's end as MROS decided it: no report, a report that wasn't valid, a wait that was
  refused, a runtime that exited with an error status, its time limit, a check that failed or
  couldn't run.
- The events MROS or its gateway wrote for it: egress refusals; literature refusals (with their
  cause), results' counts and failures; run refusals (with their cause); a refusal at its dollar
  limit; its end state.
- Its ticket's runs as they stood at its end: their status; how a failed one ended
  (`runs::failure_kind`: an error status, a signal, its wall-clock limit, or MROS couldn't start or
  keep it); how many metrics it logged; whether its source was a commit with nothing uncommitted.
- Its experiments' predictions, as MROS judged them (`prediction-checked`).
- The gateway's ledger of its model calls, as they had settled by its end: their status, HTTP
  status and error type only. A call its runtime stopped reading is how a runtime that ended
  mid-call looks, never why it ended, so it is no provider error. Its judge's calls are MROS's,
  under a grant of their own, and aren't read.
- Its completion checks: their kinds and results, and the fields that say how they ended.

**Never what the agent wrote:** not its report's words, a run's log, a check's detail or output, or
a judge's reasons. Its own ending (blocked, failed, dropped) says only that it had a difficulty.
Two agent-chosen strings do appear, both validated: a prediction's metric name and threshold
(`<metric> <op> <number>`, a name of letters, digits and `_./-`).

**What it says.**
- **A cause:** a research outcome, an implementation error, an environmental limit, insufficient
  evidence, or a process failure. "Ineffective harness" is not one: it is R1.3's judgment across
  tickets.
- **Its evidence:** each signal it rests on, in a sentence MROS writes, with references to the
  records (event ids, run ids, check indexes and kinds, model call ids), and since format 2 a key
  naming the kind of record (`run:exited`, `check:command:exited`, `end:no-report`…), which R1.3
  tells the same error by.
- **Its certainty:**
  - *clear*: one cause has a strong signal and no other cause has any;
  - *likely*: one cause has a strong signal and others only weak ones (named as possible too), or
    a single cause has only weak ones;
  - otherwise *undetermined*, with the competing causes and, for each pair, what would tell them
    apart. An agent's own blocked, failed or dropped ending that nothing MROS recorded explains is
    undetermined.
- **Its findings,** kept apart from the cause: each run that finished in its window with its
  metrics, and whether its prediction held. A refuted prediction is a failed hypothesis: a finding,
  never a failure.
- **Whether it counts toward R1.3's recurrence rules:** only an implementation error or a process
  failure, resting on a strong signal, clear or likely.

**The signals** (strong unless marked weak):

| What MROS recorded | Points to |
| --- | --- |
| No report; a report that wasn't valid; a wait it asked for that was refused | process |
| Its runtime exited with an error status | environmental and process alike (undetermined), unless the ledger shows the provider failing its calls (environmental) or refusing them as requests it won't take, a 4xx other than 401, 403, 404, 408 or 429 (process) |
| Its time limit | environmental; process weak |
| Its runtime couldn't start; it ended while MROS wasn't running | environmental |
| Its mandate's cap on reported usage; the gateway's refusal at its dollar limit | environmental; process weak |
| A check MROS couldn't run | environmental |
| A failed command check | implementation (environmental weak when it ran past its minutes or a signal ended it) |
| A failed metric check | process when the ticket started no run, its runs ran on uncommitted changes, or it reported ready while they ran; implementation when none finished on a commit, or none logged the metric |
| A failed artifact or unchanged check | process |
| A failed citations or quoted-metrics check | process, flagged as fabricated evidence, for what MROS's records don't hold; insufficient evidence (weak) for too few; process when its file isn't there |
| A rubric item its judge found unmet | process |
| A run that exited with an error status, or that a signal ended | implementation; environmental weak |
| A run stopped at its wall-clock limit | environmental; implementation weak |
| A run MROS couldn't start or keep, or that ended while MROS wasn't running | environmental |
| A run that finished without logging a metric, or without its prediction's metric | implementation (weak) |
| A run that refuted its prediction | research outcome (one that held it, or had none, weak) |
| A run on uncommitted changes | process (weak) |
| Runs refused it for uncommitted changes | process |
| Its mandate's run limit, or its literature query limit, reached | environmental |
| A literature service its mandate doesn't allow | environmental (weak) |
| A literature query refused for holding what looks like a credential | process |
| Literature searches that all found nothing | insufficient evidence (weak) |
| Egress refusals; a literature service that failed; model calls the provider failed, short of a crash | environmental (weak) |
| Model calls the provider refused as requests it won't take, short of a crash | process (weak) |
| A progress turn that changed nothing, started no run and got no literature answer | process: weak once, strong twice in a row |

**The strengths decide what R1.3 can count,** so they were chosen deliberately:
- A rubric item unmet is strong: the criteria are yours, and the judge is the one a canary held for.
- An egress refusal is weak: a tool's background request can be refused without mattering.
- A run on uncommitted changes, or one with no prediction, is no strong signal by itself, and a
  turn that reports ready and passes its checks has no difficulty. So a procedure a harness lacks
  shows only through what measures it:
  - `orx exp run` refuses a branch with uncommitted changes, recorded with its cause
    (`run-refused`);
  - a `metric` check needs a run on a commit with nothing uncommitted;
  - nothing measures pre-registering a prediction yet. R1.8's Gate 1 must set a check that catches
    its planted failure.

**A progress turn's end state.** When a turn reports progress at a clean exit, MROS measures its
workspace before its ticket can move on, as its start snapshot measured it (the working tree's id,
and HEAD's commit), and records whether it changed (`workspace-measured`). A production runtime
must not write there of its own accord, or every turn would read as changed. Real OpenCode,
Claude Code and Codex, on a mock model, leave a workspace they did nothing in exactly as they
found it (`a_production_runtime_turn_that_changes_nothing_is_measured_unchanged`, opt-in).

**Not yet:**
- Signals the plan names that aren't built:
  - **sandbox refusals other than egress:** MROS doesn't record what macOS's sandbox denies, so a
    write it refused shows nowhere;
  - **a missing module:** only a competing cause in what would tell a crashed run's causes
    apart, since the evidence is in the run's log, which the diagnosis never reads;
  - **too few runs to compare:** no signal;
  - **insufficient evidence** has only weak signals, so it is at most likely, never clear.
- Model-written diagnoses come after R1, as you decided.
- Nothing acts on a diagnosis by itself: R1.3 reads `countsTowardRecurrence`.
- No live model turn has been diagnosed.

## Task criteria at every turn's end, and four records (the R1 revision)
`docs/R1-REVISION.md`, pre-registered 2026-11-05 (3b5d65f, clarified in 9497826). A ticket's
task outcome no longer follows its agent's report.

**Measured at every turn that ends its attempt** (`src/criteria.rs`, `engine::measure_of`):
- **A ready turn:** its checks run as before (R1.1) and decide its flow. Its task criteria are
  your mandate's checks among them of kinds artifact, unchanged, command and metric.
- **No report, an invalid report, failed, blocked, crashed, timed out:** only those task
  criteria run, on the workspace the turn left. They never change where its ticket goes. One that
  can't run is recorded unavailable, never a reason to block the ticket, as a ready turn's
  unavailable check is.
- **Never a rubric or an evidence check there:** a rubric's approval covers judging ready reports
  only, and evidence checks read the report.
- **Not judged:** progress and waiting (the turn continues), dropped, cancelled, over its cap,
  interrupted, never started, each recorded with why.
- **At recovery:** a turn that ended while MROS was down is measured as at its end.

**The record.** One per ended assignment (`assignment_criteria`), written once and signed in the
transaction that ends it, with a `criteria-measured` event for a turn that wasn't ready. Each
criterion carries its index among its ticket's checks, its kind, what it expects in words, its
result, and what MROS observed (its detail; for a command, its exit, whether it timed out and the
end of its output), redacted and scanned for credentials as check results are.

**Format 3 of the diagnosis: four records apart.** Beside its cause (the failure diagnosis):
- **`reportValidity`:** whether its report was there and valid, of which kind, and whether it
  misstated the task outcome: a ready report over failed criteria. That is a finding, never a
  signal: it counts toward nothing.
- **`taskOutcome`:** its task criteria as measured: passed, failed, unavailable, or none (no
  criterion of yours to measure); or not measured, with why.
- **`scientificOutcome`:** supported, refuted or left open by its pre-registered predictions, or
  none.

**A turn that wasn't ready keeps the cause R1.2 gives it.** Its criteria are recorded beside it and
never read by its signals. So, as the revision's table fixes:
- no report or an invalid one stays a process failure, counted;
- an honest blocked or failed report with nothing else recorded stays undetermined, not counted;
- a crash or a timeout is decided as before.

A ready turn's failed criterion is the cause R1.2 gives it by its kind (a command check's is an
implementation error), counted.

**Existing records are untouched.** A turn that ended before this has no criteria record: its
diagnosis stays format 2 when decided later, and nothing already decided is decided again.

**R2.6's extension, for research criteria alone** (`docs/RESEARCH.md` § Stage criteria). A research
plan's stage tickets carry a `research` check, a task criterion of its own kind: it reads only
MROS's records of the turn (its ticket's literature calls, the research records it wrote, MROS's
verification of them), never its report. So, unlike the criteria above, it is read by the
turn's signals whatever it reported, as the approved R2 plan says: a turn that searched too little
is a process failure, counted, and one that met its effort and found little is insufficient
evidence, counted toward nothing. Strong when the turn ended by its own report; weak when it was
cut short. The pre-registration isn't edited: a turn without research criteria is diagnosed as
before (tested), and R1.9a's and Gate 1's runs had none. Since R2.8, evaluation measures a
research turn's effort and format again in a rollout (§ Research turns as evaluation tasks), so a
turn that failed them can be a task.

## Stagnation (R1.3)
"Ineffective harness" is not one assignment's cause: R1.3's rules judge it across tickets, for
one agent profile's harness version on one runtime (`src/stagnation.rs`). They run once each
time a diagnosis is decided, over the diagnoses of the window you set.

**The rules**, with thresholds yours to set (defaults: 14 days, 3 tickets, a ratio of 2, 3
completed tickets, 3 attempts):
- **Process:** counted process failures on enough different tickets.
- **Implementation:** counted implementation errors of the same kind on enough different tickets.
  The kind is the signal's key R1.2 records (since its format 2): `run:exited`,
  `check:command:exited`, `check:metric:not-logged`, and so on. Errors of different kinds don't add
  up, and a format-1 diagnosis has no kind, so none is invented for it.
- **Demonstrated stagnation (the R1 revision):** one ticket's latest consecutive attempts, enough
  of them, each counted and each failing the same task criterion (format 3, its index). It is
  weaker evidence than a recurrence across tickets, and its proposal says so. A gap in the
  attempts, an attempt not counted or another criterion ends the streak. Drafted, its latest
  attempt is the one development task, and the version's counted failures on other tickets are
  held out, as one failure's draft has them.
- **Judged quality (R3.2):** turns whose claims MROS's claim judge held, on enough different
  tickets. A held turn's diagnosis can't say so (it is decided before the judge's verdicts land, and
  written once), so each held turn has a signed quality record of its own (`src/quality.rs`):
  its held claims, their text, and MROS's category for each (overstated, mislabelled,
  misattributed, does-not-support, contradicts, or resting on a held claim). A turn counts once:
  its quality record and its diagnosis are two cases of one turn, and one rule claims it. A held
  turn is never a regression turn that went right, and "Improve from this failure" takes one.
  Its proposal says the holds are a calibrated model's judgment, never MROS's verification. Turns
  held before R3.2 are recorded only at your approval, on a $0 card, from MROS's own signed records.
- **Cost:** the cost per completed ticket at least the ratio times the profile's earlier versions'
  on the same runtime, each side with enough completed tickets.
  - It's all of a side's spending over its completed tickets.
  - Each assignment's cost has one source: the gateway's ledger when its model calls went through
    it (OpenCode), else the cost its runtime reported (Claude Code). Codex reports none, so the
    rule never applies to it.
  - The two sides worked on different objectives, so it compares their work, not one task, and
    its proposal says so.

**What counts:** only a diagnosis that counts toward recurrence (an implementation error or a
process failure resting on a strong signal). A research outcome, an environmental limit,
insufficient evidence or an undetermined diagnosis never counts, however often it recurs. A ticket
counts once, by its latest failure, however often it was retried. Each diagnosis is read verified:
one changed in the database is named, and never counted.

**One turn, one rule** (the R1 revision's clarification 5). The cross-ticket rules run first
(process, then implementation by kind), then stagnation. A turn that is evidence for one slot's
proposal (a rule and its kind or ticket: open or dismissed, any generation, or made in the same
evaluation) is never counted by another slot. So a ticket's three failing attempts and a
recurrence across tickets never raise two proposals from the same turn, and two kinds of error
on the same turns raise one.

**Every proposal carries its uncertainty** (format 2): in words, that the harness is one
explanation, not a demonstrated one, until a TaskBench run reproduces the failures and a
candidate generalizes to held-out turns; which of its turns have another possible cause; and for
stagnation, that it rests on one ticket.

**When a rule trips:** a signed proposal, with its evidence (each assignment, its ticket, its
attempt, its diagnosis with its competing causes, and its failed criteria with what each
expects), the thresholds used and its window; a `stagnation-detected` event; and a notice
(`engine-notice`). Nothing changes: no approval is asked for and no harness is touched.
- One proposal per rule (and kind) is open at a time. It is unique in the store, so two
  assignments ending at once make one.
- You dismiss one at the window, signed. A new proposal for the same rule then needs the failures
  to recur after the dismissal.
- Saving the thresholds runs the rules at once, so what now qualifies is proposed then, not at the
  next diagnosis.
- A proposal on a version the profile no longer runs is marked so: it is still evidence about that
  version.
- `GET /api/agents/profiles/{id}/proposals` lists a profile's proposals, and the diagnoses that
  don't verify.

**Drafting an improvement request (R1.3b).** You draft one at the window, from an open proposal
or from one failure ("Improve from this failure"), with `src/drafts.rs`. A draft names, from
MROS's records:
- **its target:** the harness version the evidence ran on, set explicitly, never retargeted, and
  whether it is still the profile's (an adoption since marks it superseded);
- **development tasks:** the failure turns, the proposal's split by ticket with the held-out set;
- **held-out tasks:** failure cases the improver never sees. The proposal's failure tickets
  alternate between development and held out, so no ticket is on both sides. A one-case draft
  holds out the version's counted failures on its other tickets;
- **a regression set:** turns of the same version that went right (a ready report, no
  difficulty), at most 10, each with whether its ticket had checks, since a turn with no criteria
  can't show a regression;
- **each turn's verdict** as of drafting, which R1.4 checks again at use; a turn that can't be an
  evaluation task is listed with why.

One failure is enough to draft from, but only a difficulty a harness can address: an
implementation error, a process failure, insufficient evidence, or an undetermined diagnosis. A
research outcome or an environmental limit is refused, with the reason: a harness can't change
what an experiment found, and a limit is a matter of the environment or the mandate. So is an
undetermined diagnosis with a research outcome among its possible causes (a refuted prediction
beside a crashed run), a turn with no difficulty, one on no profile, and one whose snapshot can't
be an evaluation task. A one-case draft says it rests on one case.

A cost proposal isn't drafted from: it rests on completed tickets of different objectives, not on
failure turns, and what an attempt would measure for cost is R1.4's to decide. Its card says so,
and offers only "Dismiss".

A draft is written once per origin, signed, and changes nothing. It can't be approved or run
until R1.4's TaskBench runs drafts: the plan's "the run is approved like any other" lands then.

**In the app (R1.3c):**
- the profile panel's **"Needs attention"** card: each open proposal, its evidence, "Draft an
  improvement request" and "Dismiss", and the drafts made for the profile;
- **"Improve from this failure"** under a diagnosed attempt whose difficulty a harness can address,
  on a ticket with a profile (MROS refuses the others itself; the button only hides);
- a **notices** list in the Tasks section: what MROS told you, newest first;
- the thresholds in **Settings**, under "Recurring difficulties", saved at the window.

Proposals and drafts name the profile and the version by name.

**Not yet:** a draft can't be approved or run: R1.4's TaskBench runs drafts, with its approval
card.

## TaskBench (R1.4)
TaskBench is an improvement run's benchmark made of MROS's own research turns: Harness²'s sweep
on turns as its tasks, each rollout a production-equivalent turn in the evaluation environment,
scored by MROS. It is being built in stages, feasibility first.

**Feasibility: passed offline (2026-11-04).** On a mock model, in Colima
(`taskbench_spike_runs_harness2s_own_sweep_on_one_turn_through_mros`, opt-in):
- **The task:** a production OpenCode turn of the H3 test agent, on its baseline, that ended
  without a report; its snapshot can be an evaluation task.
- **The sweep:** Harness²'s own, unchanged: its schedule (`core.schedule.run_sweep`) is called
  directly with TaskBench's adapter (`workers/harness2-model/taskbench.py`), at k=1, mode `agg`, in
  the improver's container. That container holds the improver's gateway token, the base harness
  (the turn's version, in Harness²'s layout, its fingerprint checked) and the task's prompt
  (the ticket's title and objective, no criteria); it reaches only the gateway, through the relay.
- **Each rollout** the sweep asked for (its base harness, then its three candidate stages) came to
  MROS through a broker, as JobBench's do (`src/taskbench.rs`):
  - MROS read the request as data: regular files under its folder only, plain paths and names,
    bounded sizes, the candidate's tree checked as the registry checks a Harness² tree. A link,
    another request's path, or anything else refuses the whole request;
  - MROS rendered the candidate as production renders a version (`runtimes::opencode`), and ran
    the turn from its snapshot in R1.0's evaluation container (`evaluation::rollout`);
  - MROS handed back whether it delivered (a valid report: MROS's call), its trajectory (its
    messages and each tool's input and output, cut, redacted and scanned for credentials) and its
    deliverable (its report).
- **What it showed:** the base harness ended without a report again; each candidate, carrying the
  mock improver's guardrail ("end every turn with its report"), reported. The sweep finished, and
  Harness²'s `score` was never called (the adapter refuses it): MROS scores.

**R1.4a, requests from drafts: built and offline verified (2026-11-04).** You make a TaskBench
request from a draft, at the window (`POST /api/drafts/{id}/request`, with you present). MROS
freezes each of the draft's turns as a task, or leaves it out with why (`taskbench::freeze`):
- **A turn evaluation reproduces:** an ended OpenCode turn of the profile's target version, on a
  model MROS knows. A scripted, Codex or Claude Code turn is refused until its evaluation runtime
  exists.
- **Its role, from its diagnosis** (`taskbench::task_of`):
  - a development or held-out task failed on what evaluation can measure again on a rollout's own
    records: its report (none, or not valid), or one of your mandate's checks that read only the
    rollout's workspace (an artifact, protected files, a command), or (R2.8) its research
    criteria's effort or format. Every strong signal of its cause (every strong signal, when the
    cause is undetermined) must be one of those, and a check among them must be one of its
    criteria. A failure resting on no strong signal is refused;
  - never a failure a research outcome may explain (a result, or a refuted prediction), even as
    one competing cause;
  - a regression task is a turn that went right.
- **Its criteria:** a valid report, and your mandate's checks of those kinds, each by its index
  among the ticket's checks; and (R2.8) a research stage's research check, scored from the
  rollout's own records and calls (§ Research turns as evaluation tasks). The others are listed
  as not measured, each with why: a check an agent proposed (evaluation scores by your mandate's
  only), a metric check (it needs a run), an evidence check, a rubric (no judge yet).
- **What its improver would get:** its ticket's title and objective, never a criterion. They are
  scanned for credentials too.
- **Checked as a rollout's start checks it** (`snapshots::checked_task`, which `start_of` now
  calls): its snapshot and verdict, what you've marked private since, and what production hides
  in its working tree.
- **Its git history scanned** (`snapshots::history_findings`): every blob its snapshot's refs
  reach, with the built-in rules and gitleaks. A finding refuses it, and so does a history larger
  than the scan reads (blobs over 8 MB, or more than 256 MB in all).
- **Independence:** a turn of a development task's ticket is left out of held-out and regression
  (the improver works on that very prompt), and the request's validation refuses one too.
- **One model:** its rollouts run its development turns' own model; a turn of another is left out.

The request is signed with its frozen tasks (`improve::Request.frozen`: each task's role, ticket,
prompt, criteria, what it failed on, its scans and its turn's metered cost). A client can't send
one: `POST /api/improvements` refuses TaskBench and frozen tasks, and JobBench takes no
regression set.

**Its estimate** counts as JobBench's (`harness2_model::counts`), since Harness² adapts per task:
- the sweep: per development task, k × (1 + 3 per mode) rollouts;
- the improver: per development task and mode, 3k + 1 sessions (one more when k > 1);
- evaluation, MROS's own rollouts: repair (each development task under the base and its own
  adopted harness per mode), and each held-out and regression task under the base and every
  adopted harness, `repeats` times.

Each task's rollout is priced at its turn's own metered cost (the assumed token counts when it has
none); the improver's sessions are assumed. The limit is shared between the executor, the improver
and evaluation by what each needs, with the gateway's per-call headroom.

**Its card** names every task by its turn and ticket title, with what it failed on. It says:
- that it rests on one case, when it does;
- that with no held-out task, a run can show repair only;
- each earlier use of its tasks, by run (the exposure ledger, below);
- what goes to the improver's provider (the R1 revision): the development tasks' prompts and
  each one's trusted failure record, and their rollouts' trajectories, reports and MROS's
  evaluations, all redacted and scanned; that a rollout counts as delivered only when its task's
  criteria pass; never a held-out or regression task, or its criteria or results;
- that the development failures are reproduced under the base harness first, and that a run
  where none reproduces ends there, with no improver session;
- what goes to the executor's: each rollout's turn, as production's did;
- that candidates run only in containers;
- the counts, the cost and the limits, and that a restart ends the run.

Making the request asks for its run's approval, as a JobBench request does. What it covers is
the request exactly (its frozen tasks included), the worker image by its content digest, the
evaluation image by its tag (the hash of what it is built from), the target version's digest
and fingerprint, the counts and each role's share, the limits, a rollout's time limit and
Harness²'s seed. A card needs the worker image built (it names its digest), as JobBench's does.

**Its preconditions:**
- its frozen tasks are valid;
- both providers' keys and connection checks pass, and the improver's tool-call test (the
  executor runs on MROS's OpenCode, as production did);
- the worker image is built;
- the evaluation image is built, or OpenCode's verified Linux build and `orx`'s vendored crates
  are there to build it;
- each task's stored verdict is still usable (each is checked again when the run starts);
- no held-out or regression task is exposed to its target's lineage (below);
- the budget fits.

**R1.4b, the run: built and offline verified (2026-11-04),** on the mock model and Harness²'s
mock improver, in Colima (`a_taskbench_run_reports_repair_generalization_and_regression_apart`,
opt-in, 45 seconds). Plumbing, never a score: the mock's replies are scripted so each result
shows apart.

- **Its start** (`taskbench::start_run`), under its approval and only if it covers exactly what
  is read now: every precondition met; each provider live-checked; every task checked again as
  a rollout's start checks it; the evaluation image built if it isn't (the only step with
  network access), before the approval is used, so a failed build leaves it unused.
- **The run is MROS's own** (`runs::start_driven`): a run record with no process of its own,
  which MROS drives in this process, since its sweep's rollouts come to MROS and MROS evaluates
  them. A cancel reaches it through the run's handle. A restart ends it as interrupted
  (`runs::recover`). When it finishes, its own containers and networks (labelled with the run)
  and its rollouts' (labelled with each rollout, named after the run) are removed, those a
  restart left included.
- **Each role's share of the money:** one gateway grant per role, budgeted at its share of the
  approval's ceiling: the sweep's executor, the improver and evaluation. Every rollout of a role
  calls on its grant, so the sweep can't spend evaluation's money. The improver's grant is
  revoked when the sweep ends. When the gateway refuses a role's call at its share, the run
  knows (`taskbench::on_budget_refusal`): the sweep serves no more rollouts once the executor's
  is spent; evaluation stops once its own is; a rollout a refusal cut is unavailable, never
  failed; and the run's results are incomplete, with the cause.
- **The exposure ledger** (`taskbench_exposures`, signed, written once) records each task in its
  role, with its ticket, once the reproduction gate has run and before its improver sees
  anything. So an interrupted sweep has exposed its development tasks all the same. A
  development task the gate left out isn't recorded: the improver never saw it. A run that ended
  "not reproduced" showed it nothing, and records nothing. The improver works on a
  ticket's prompt, so the ledger is read by ticket as well as by turn. A held-out or regression
  task is refused when a run that shaped the target version developed on it, or on a turn of its
  ticket: a run that created the target or one of its ancestors from a probe or final stage, by
  the registry's verified parents and origins. It is refused too when its ledger doesn't verify.
  A run that only saw a version as its base didn't shape it. Every other earlier use is listed
  on the card. It is a precondition, so it is checked again when a run starts. Improvement memory
  (R1.6) will add what a version inherited.
- **The sweep:** Harness²'s own (`run_sweep`, unchanged), in the improver's container, on the
  development tasks whose failure reproduced. That container gets the base harness (the target
  version in Harness²'s layout, its fingerprint checked) and, for each development task, under a
  name that is its turn's id hashed:
  - its prompt (its ticket's title and objective);
  - **its trusted failure record** (the R1 revision, `taskbench::failure_record`, as
    `files/failure-record.md`, which Harness² puts in the improver's context as `source/`): what
    MROS measured of its turn, whatever it reported. That is each criterion with what it expects
    and what MROS found (the end of a command's output), its report's validity, and its diagnosis
    with its certainty, from the signed criteria record and diagnosis, redacted and scanned again.

  It never gets a held-out or regression task, their criteria or results, or another role's
  token. Each rollout it asks for comes to MROS through the broker (at most twice its schedule),
  and runs from its turn's snapshot in the evaluation environment on the executor's grant.
- **What goes back to the improver** (the R1 revision): each rollout scored as evaluation
  scores it, its command checks in the evaluation container. Harness² is told it delivered only
  when its task's measure passed, so its selector picks among candidates whose rollouts passed
  their criteria. Its trajectory, its report, and **MROS's evaluation of it** (what it was
  counted by, its outcome, its report's validity, each criterion expected against observed) go
  back, all redacted and scanned. At your direction, a development task's criteria are no longer
  taken out: held-out evaluation is what guards against a harness fitted to its development
  checks.
- **What it adopted:** `taskbench.py` records it per task and mode as `refine.py` does for
  JobBench (`/work/adoption`): each arm's tree, every candidate with its diff, and an arm skipped
  (no evaluation spent on it) when its selection failed, it kept the base, or it changes a role
  the request doesn't allow. MROS copies the record out as data, and checks each adopted tree
  again itself: its fingerprint, and what it changed against the sweep's base stage for its task
  and mode, as Harness² normalized it.
- **The reproduction gate, first** (the R1 revision, `taskbench::reproduce`): before the sweep,
  each development task runs once under the base harness, on evaluation's grant and share,
  scored as evaluation scores it. One whose failure doesn't reproduce (it passed, or couldn't be
  measured) is left out of the sweep and the evaluation, saying so, and nothing is claimed about
  it. If none reproduces, the run ends there, "not reproduced", with no improver session: the
  causal evidence a candidate needs is a failure that happens again.
- **Evaluation, MROS's own** (`taskbench::evaluate`): the base, and each adopted harness its
  request allows. Each runs on its own development task (repair) and on every held-out and
  regression task, `repeats` times, from each task's snapshot, on the evaluation grant.
- **Scoring by the task's criteria, whatever a rollout reported** (the R1 revision,
  `taskbench::score`, `task_result`). Every rollout's criteria run, by production's own check
  code, on the workspace it handed back. Three results are kept apart:
  - its task outcome, the criteria;
  - its report's validity;
  - done as production counts a turn done (`outcome_of`: a clean exit, a valid report of kind
    `ready`, every measured criterion passing).

  Each task is counted by its measure, fixed when it was frozen:
  - **its criteria** for a format-3 turn that failed one, or went right by them;
  - **done**, for a failure of its report alone, a ready turn with no criteria of yours, or a
    request frozen before the revision (as it was counted then).

  The tasks (`taskbench::task_of`):
  - **Development or held out:** a format-3 turn that failed a criterion evaluation runs again
    (your mandate's artifact, unchanged or command check), or whose report failed. Never one
    whose cause is a research outcome or an environmental limit, or has a research outcome
    among its competing causes.
  - **Regression:** a turn whose criteria all passed with a valid report, whatever its report's
    kind: a correct experiment refuting its prediction, reported as failed, guards what a
    candidate must not break. It never feeds the improver. That workspace is written under
  MROS's folder as data (`snapshots::unpack_returned`: folders, files and raw links only, within
  production's copy limits), as a production turn's workspace is read. Anything in a `.git` that
  could point git at another repository on this Mac is left out (a link, `commondir`, `gitdir`,
  alternates). Its command checks run in the evaluation container (`evaluation::CheckContainer`):
  a fresh container of the evaluation image, no network, no token, no secret, no folder of this
  Mac's, as the agent's user, for at most the check's minutes. A check that couldn't run, or a
  rollout that couldn't, is unavailable, never failed.
- **Results** (`refine/taskbench-results.json`, written once; `taskbench::results_of`) count each
  task's rollouts by role and by its measure (with its valid reports and production's done
  counted apart), with the reproduction gate's rollouts and the tasks it left out, the base's and
  each adopted harness's apart:
  - repair: a development task under the harness adopted for it;
  - generalization: held out;
  - regression: turns that went right.

  Each count comes with its sample size and what couldn't be measured. They are counts, never
  called an improvement. A candidate's adoption card gives each count's valid reports beside it
  where they differ from the base's, and says so plainly when its reports broke on turns that
  went right though their criteria held (the R1 revision: regression is judged on the task's
  criteria, report breakage shown apart). A repaired development task alone is never evidence; generalization
  needs held-out tasks.
- **When it ends:** what it adopted becomes versions in the registry, through H2's import from
  its adoption record (`taskbench::after_run`); JobBench's after-run step never runs on it. A
  `taskbench-outcome` event records how it ended.

What the offline run showed:
- three production OpenCode turns of the H3 test agent: two ended without a report, one went
  right and passed your mandate's checks;
- from the first's draft, a request with it to develop on, the second held out and the third
  for regression, approved at the window;
- the improver's container got the one development prompt, and what the four sweep rollouts
  handed back had the task's check taken out;
- the mock improver's reporting guardrail was adopted. The base failed the development and
  held-out tasks and passed the regression one; the adopted harness passed the first two and
  broke the third (the mock is scripted to).

A second request from the same draft lists both earlier uses on its card.

**R1.4c, the views and the evidence: built, and checked in the browser (2026-11-04)** on a
throwaway MROS with a real offline run (three production OpenCode turns on the mock model, the
sweep and evaluation in Colima):
- **A draft** (a ticket's "Improve from this failure", or a proposal's "Draft an improvement
  request") has "Make it a request", at the window. It shows what came of it: the request, its
  run's approval asked for, each turn left out with why. Wherever the draft shows, it lists the
  requests already made from it ("Make another request" after one).
- **The request's card on Harness Evolution** names its tasks by role and title, with what each
  failed on. It says when it rests on one case, and that with no held-out task a run can show
  repair only. It lists the turns left out, and the approval's full text ("What the approval
  covers"). Its run is approved, started and cancelled there, as a JobBench request's is.
  JobBench's hand-made request form no longer offers TaskBench, and says where its requests come
  from.
- **The run's card:**
  - while it runs, that its results come when it ends;
  - then repair, generalization and regression by task title, each adopted harness named by the
    task it came from;
  - the worker and evaluation images it is reproducible from;
  - each role's calls, the improver's included.
- **Its evidence in the registry:** a run's counts become its versions' evaluations when it is
  imported. Held-out counts (`held-out`) make a version evaluated, as JobBench's held-out scores
  do; repair and regression are recorded beside them. Beside each adopted harness's counts are
  the base's on the very tasks it ran. A candidate is adoptable through its request only with a
  held-out measurement from a complete run: repair alone is never evidence, and a run stopped
  short (a role's share spent) is kept and shown as such, never as a result. The candidates'
  table and each version's scores show the counts, by MROS's own checks.
- **Adoption** is H3's, under its own approval, and spends nothing. A TaskBench candidate's
  adoption card states its evidence: held out, repair and regression, each against the base's
  on the same tasks, by task title, with their sample sizes; that it did worse than the base on
  turns that went right, when it did; and a run stopped short, when it was. The approval covers
  the adoption's own subject, so the card's words change nothing it approves. "Decline" denies
  the card: a decision, recorded.

**Not built yet:**
- the evaluation container for an agent's own experiment runs: a rollout's `orx` changes (an
  experiment, a run) are still refused and counted, and metric checks aren't measured;
- evidence checks and rubric items as criteria (listed as not measured);
- a research stage's judged quality as a criterion: the judge's verdicts on a rollout's claims,
  blind and from frozen evidence (R3's acceptance requirement);
- a live run (Gate 2, under your approval).

The spike runs only in tests, behind a test-only route, on the ticket's own mandate approval.

## Improvement memory (R1.6)
Harness²'s improver keeps an experience library while it sweeps. For each task it adapts on,
the library holds the harness it adopted there and the lesson its own reflection drew from that
task, and every later task's improver reads it (`context/library/`). The lesson is an
`EXPERIENCE.md`: a cue, a lesson, its evidence and a confidence. Each sweep starts its library
empty. MROS keeps what a TaskBench run's sweep wrote, per profile, so that a later run of the
profile can start from it (`src/memory.rs`).

**R1.6a, capture: built and offline verified (2026-11-04).**
- **What the driver hands back.** With its adoption record, the driver copies out each entry
  the sweep's reflection wrote this run: for each task and mode whose selection succeeded with a
  lesson, the entry's `EXPERIENCE.md` and the harness it was written about, with the entry's
  fingerprint (`adoption/library/<mode>/<task>/`). An entry left exactly as it was seeded isn't
  handed back.
- **What MROS credits to the run.** Each entry is read as data, as an adopted arm is: listed
  with its fingerprint, regular files only, bounded, the very files fingerprinted. MROS credits
  an entry to the run only when:
  - it is one of the run's development tasks, in one of its modes;
  - it holds only its lesson and its harness;
  - its lesson has a cue, a lesson and evidence;
  - nothing in it looks like a credential (the built-in rules and gitleaks).

  Each other entry is named in the run's log with why, and counted on the event.
- **A version per run.** The lessons a run wrote make the profile's next memory version: the
  earlier version's entries with the run's own, one for the same turn and mode replacing the
  earlier one. A version is self-contained (its entries, each file by its hash in the
  registry's blobs), hashed and signed. There is one version per run, however often its end is
  handled. A new version is built on the newest one within one transaction, so two runs ending
  together each keep their lessons: the store serializes its writes, though this isn't
  race-tested. An `improvement-memory-recorded` event says what was recorded, or why nothing
  was.
- **Its sources.** Each entry names the run that wrote it, the turn, ticket and title it was
  written on, and its provenance: every turn and ticket it may carry something of. That is its
  own, and (with seeding, R1.6b) those of every entry seeded into the run that wrote it.
- **Changed outside MROS.** A version whose body or signature doesn't verify is named in the
  profile's memory view, and nothing is built on it: no next version, no seeding.
- **What it never holds.** Held-out results, regressions and failed candidates stay MROS's own
  records. The memory is only what the improver's own reflection wrote on development tasks.
- **The view:** `GET /api/agents/profiles/{id}/memory`, its versions, and its newest version's
  lessons with their sources.
- **Verified:** unit tests (a lesson read as Harness² writes it; only a run's own development
  lessons credited; one signed version per run, a changed one stopping the next; the adoption
  record read only as listed and fingerprinted), and the end-to-end opt-in. On the mock, the
  improver's lesson now has the lines Harness²'s reflection keeps an entry for. After the run,
  the profile's memory holds one lesson, from its development task "Check the data", with its
  turn, ticket, title, run and provenance.

**R1.6b, seeding and its guards: built and offline verified (2026-11-04).**
- **What a run is seeded with:** its profile's memory now (its newest version, which must
  verify), minus every entry whose provenance shares a turn or a ticket with a task the run
  evaluates, held out or for regression, since what it carries could reach the improver. That
  covers an entry written on that very turn, one written on a turn of its ticket, and one written
  with such a lesson in its improver's context: provenance carries over from run to run. An
  entry of a mode the run doesn't use isn't seeded either. Each one left out is named with why.
- **Its approval covers exactly that.** The memory version, its digest, and the entries seeded
  and left out are in the run's subject. The card lists what is seeded (by title and run) and
  what is left out (with why). It says that held-out results, regressions and failed candidates
  are never part of it, and that a newer memory version before the start refuses the run (ask
  again). A precondition says whether the memory verifies.
- **How it reaches the improver.** The seeded entries' files, read back by hash, go into the
  improver's container as Harness²'s library holds them, and nothing else of MROS's does. The
  driver puts them where the sweep reads its library, rebuilds its index, and keeps them. Harness²'s
  `retain` keeps only the entries of the tasks before the current one, which empties a seeded
  library, so the driver overrides it for the run; Harness² itself is unchanged. Harness² copies
  the library into each improvement stage's context (`context/library/`).
- **What the run writes carries it.** Each entry the run writes inherits the provenance of every
  entry it was seeded with, and a seeded entry left as it came isn't credited to the run.
- **The exposure ledger** records every turn and ticket in the provenance of each seeded entry,
  as `memory`. A later request can't hold out such a task when a run seeded that way shaped its
  target version: the task is refused as not independent, as one the run developed on is.
  Outside the target's lineage, it is listed on the card ("drawn on as improvement memory by run
  …").
- **Verified** by unit tests and by the end-to-end opt-in. The unit tests cover:
  - the seeding rule: by an entry's own turn and ticket, by those it inherits, and by mode;
  - a seed's files: only the seeded lessons and harnesses, read back by hash, with a changed
    file or version failing;
  - what a run was seeded with, read back from its manifest;
  - memory exposure through the target's lineage.

  The opt-in runs two more runs after the first:
  - **Run 2,** from "Went right again"'s draft on the adopted version, evaluates nothing of
    "Check the data". Its card names run 1's lesson as seeded, and its improver read it: it is in
    the improver's contexts, by Harness²'s own copy. Run 2's own lesson carries "Check the data"
    in its provenance.
  - **Run 3,** from "Check the logs"'s draft on the baseline, holds out "Check the data". Its card
    leaves both lessons out, with why: run 1's was written on that very turn, run 2's with it in
    its improver's context. The card also lists run 2's use of the turn as memory, and its
    improver read no lesson.

  Three behaviours only the opt-in can show were each removed in turn, and each removal failed
  it: the driver keeping the seeded entries, the ledger's memory rows, and a run's lessons
  inheriting what it was seeded with.

  For run 2's candidate to report, the mock improver now takes its guardrail out of a harness
  that has one. Harness² selects only among candidates that produced their deliverable, and
  writes a lesson only for a selection.

**R1.6c, the views: built, and checked in the browser (2026-11-04)** on a throwaway MROS holding
the end-to-end opt-in's three runs:
- **The profile panel** has an "Improvement memory" card: how many lessons, from how many runs,
  in which version. Each lesson shows its ticket's title, its mode, its run and its cue; opened,
  its lesson, evidence and confidence, the turn and ticket it was written on, and what else it
  may carry (the turns of the lessons in its improver's context, a run evaluating any of which is
  seeded without it). The card lists each version with the run that made it, what it added and
  what it refused. A version changed outside MROS is shown in red, and none of it is used.
- **Each TaskBench run's card** says what its improver was seeded with, by title and run, and
  each lesson left out, with why. A run from before improvement memory says nothing of it.
- **A request's card**, as approved, carries the memory sentence. If the profile's memory
  changed after it was approved, starting the run is refused, and the refusal says so ("since
  its run was approved, its profile's improvement memory changed (version … then, … now)"):
  nothing starts.

**R1.6d, an exposed held-out task at your request: built and unit-tested (2026-11-05).**
- **Refused by default.** A held-out task that a run of the target's lineage developed on, or
  drew on as improvement memory, isn't independent of the target. A request made from a draft
  leaves it out, with why (R1.4, R1.6b).
- **Kept only when you allow it.** "Make it a request" has a box: "Keep held-out turns that
  aren't independent of the target" (`allowExposed`). With it ticked, such a turn stays in the
  request in its own bucket (`exposed`), frozen as held out, with every reason it isn't
  independent. Only a held-out turn refused through the target's lineage alone is kept. A
  regression turn, or one whose exposure ledger doesn't verify, is still left out.
- **Never generalization.** An exposed task is evaluated as a held-out task is: under every arm,
  and never seen by the improver. The ledger records it as `exposed`. Its results are a section
  of their own, and in the registry an `exposed` evaluation, never `held-out`, so they never make
  a version evaluated or adoptable. The run's card names each exposed task and why, and the
  adoption card lists its counts apart, as never generalization. Improvement memory that carries
  something of it is left out of the run's seed, as for a held-out task.
- **Verified** by unit tests (validation, the split, the exposure judgment, the results, the
  registry, the seed) and UI tests; each rule was removed in turn and failed its test. The
  draft's box was checked in the browser: ticked, the request asks for `allowExposed`. In the
  registry, an exposed task passing leaves its candidate a draft. **End to end** (Gate 1, with
  session restore): a request made with your "keep" ticked holds the exposed turn as exposed, and
  the one made without it leaves the turn out. A run of an exposed task, and its results, are
  unit- and UI-tested only.

## Skills as an improvement surface (R1.7)
Harness²'s editable surface carries a skill's `SKILL.md` and the files directly under its
`scripts/`, nothing else. A catalog package comes back from it cut down, and without the
`settings.skills` that pins it. Your ORX catalog has 14 packages: their 14 carried files (a
`SKILL.md` each) come back, and their 20 other files don't.

**R1.7a, re-attachment: built and unit-tested (2026-11-05).**
- **The rule** (`skills::reattach`): a candidate's skill whose files under `skills/<name>/` are
  exactly the package `<name>`'s carried files (the same paths and bytes, none missing, none
  extra), or the whole package, in the catalog its base pins, is that package. Its other files
  are restored and it is pinned in `settings.skills.selected`. Any other skill is the version's
  own, kept as it is: an edited or deleted script keeps its edit. A skill the base pinned that the
  candidate has nothing of is dropped. A candidate whose skills, restored, pass the registry's
  limits is refused.
- **Where it runs:** before each candidate's rollouts, in the sweep and in the evaluation, and
  at the import. Each adopted arm's evaluation records the digest of the version it is,
  re-attached, and the import refuses an arm that would register as another. What is evaluated
  is what is registered and adopted.
- **The confound it removes:** before it, a profile whose harness pins catalog skills had its
  base arm render them whole and its candidates render them cut down, besides the improver's
  edits. No TaskBench run so far used such a profile, so no earlier result is affected.
- **JobBench** is left as it was: its rollouts render Harness²'s cut-down trees in the worker.
- **Fail closed:** a target whose pinned catalog doesn't verify fails a precondition, and the
  import.
- **Verified** by unit tests: Harness²'s carried paths and names; exact matching, restoring,
  idempotence, an edited, missing or extra file left as the version's own, a copied catalog
  skill pinned, a dropped skill, the limits; at import, the base stage resolving to the target
  itself, the candidate pinned and restored, each sighting rebuilding exactly, an arm evaluated
  as another digest refused, and no pinned catalog being exactly the import it was.

**R1.7b, the offered catalog and Gate 1's step 9: built and offline verified (2026-11-05).**
- **Offered read-only.** A run whose target pins a skill catalog offers its improver that
  catalog: each package's carried files (its `SKILL.md` and scripts, all a harness can hold of
  it), with an `INDEX.md` that says what copying a skill does. They go in each development
  task's files, which Harness² copies into the improver's context as `source/`. An unpinned
  package holding what looks like a credential is left out, named on the card. The card says
  what is offered and that the improver's provider gets those files. The run's approval binds the
  catalog, its digest and each offered package's digest.
- **A copied skill is its package.** Copied into a candidate unchanged, a catalog skill is
  re-attached in full and pinned (R1.7a). Changed, it is the candidate's own.
- **The target harness is scanned whole** (the review's fix, 2026-11-05). The improver's
  provider also gets the target harness itself, its pinned skills in full: Harness²'s
  reflection copies the base harness into its context. So before a run's card is made and
  before it starts, all of it is scanned for credentials (the built-in rules and gitleaks), each
  pinned skill as its harness holds it and as its catalog package does.
  - What looks like a credential anywhere in it, even in a file Harness² doesn't carry, stops
    the run. Its card can't be made, so its approval is never asked for, and the draft view says
    why. The request is still made, as a failing memory or catalog check leaves it. A start
    refuses it too, and a preview of the request fails its `harness` precondition (the draft
    flow shows no preview).
  - It is named by its file and rules, never its value; a pinned skill's by its name.
  - A pinned skill is never "left out": its harness carries it whatever is offered.
  - The card says the provider gets the target harness, scanned.
  - **Verified** by a unit test and an opt-in
    (`a_taskbench_target_holding_a_credential_in_a_pinned_skill_never_reaches_its_improvers_provider`,
    Colima, the mock model). A token is planted in the reference file of `orx-alpha`, which the
    H3 test agent's harness pins. A turn on it fails, and a request is made from its draft. The
    request is kept, but no run's approval is asked for. The reason names the pinned skill, its
    file and the rule; the preview fails its `harness` precondition. No part of the token is in
    the answers, the request's view, the events or the server's log, and no container started.
    Removing the card's refusal, or the precondition, each fails it.
  - **Your ORX catalog passes it.** Its source, OpenResearch at `64c793e` (the commit imported,
    unchanged since), holds nothing gitleaks flags. No file matches the built-in rules'
    prefixes; a grep stood in for those rules, which only run inside MROS.
  - **Open:** JobBench's improver gets its base harness the same way, and JobBench doesn't scan
    it (since H3).
- **Gate 1's step 9, offline**
  (`a_taskbench_candidates_catalog_skill_is_reattached_in_full_and_a_dropped_one_evaluated_as_such`,
  opt-in, Colima, the mock model and mock improver; plumbing, never a score):
  - **Setup:** the H3 test agent's harness pins `orx-alpha` in full, with a reference file
    Harness² doesn't carry. A turn on it fails.
  - **The card and what reached the improver:** the run's card names the offered catalog. The
    improver's container got its prompt and the catalog's carried files, never a reference
    file and never a criterion.
  - **The candidate:** the mock improver copied `orx-beta` from the catalog and dropped
    `orx-alpha`. The candidate was evaluated as `orx-beta` in full, its reference file restored,
    with nothing of `orx-alpha`, in its sweep rollouts and its evaluation rollouts alike.
  - **The base:** its rollouts rendered `orx-alpha` in full.
  - **The registry:** the version registered has the digest that was evaluated, and pins
    `orx-beta` alone.
  - **The base stage:** each run's is Harness²'s own normalization of the target, with its
    README stubs, so it registers as a child of the target. Re-attached, it pins `orx-alpha` in
    full and rebuilds exactly.
- **The run card** says, for each adopted harness, which catalog skills it kept in full (and
  how many files were restored), which it dropped, and which are its own.
- **Mutation-checked:** removing the sweep's re-attachment, the evaluation's, or the offered
  catalog's files each fails the opt-in; dropping the offer's credential scan or its carried
  filter fails its unit test. Six mutations of the harness scan each fail its unit test: a
  pinned skill scanned for the offer and said left out; one scanned only as its harness holds
  it; the first scan taken as clean; the precondition always met; a pinned skill reported as
  the harness's own files; or reported twice.

## Research turns as evaluation tasks (R2.8)
A research stage's turn can be a TaskBench task, scored on its research criteria's effort and
format, as the approved R2 plan says. Its coverage is never scored in a replay, and its judged
quality is R3's acceptance requirement.

**What a turn's snapshot captures** (`research::capture`): its objective's research records as of
the turn's start, with their count, a digest of them, and the time. It is taken before the turn
writes anything, so a replay never sees what the turn itself wrote in production, nor a later
ticket's. The snapshot's version stays 2: the capture is an added field, which older readers
ignore. A research turn whose snapshot has none (taken before R2.8) can't be replayed, and says so.

**What a rollout's `orx` gets** (§ The evaluation API):
- `orx research show`: its objective's records at the turn's start, checked against the capture's
  count and digest, with the rollout's own, as production's view shows them;
- literature: the objective's recorded answers. Any other request reads "not recorded", and one
  production would refuse is refused in production's words;
- a write: validated, scanned and verified at level 1 as production's, against the literature its
  objective had read when the turn started and the rollout's own answers, into the rollout's own
  store. It is handed back with the rollout's record. MROS's store never holds it, its judge never
  sees it, and no event is recorded.

**How a rollout is scored,** by production's measure. TaskBench gives each of a task's checks its
place (`taskbench::rollout_checks`): a research check to `research_check::replayed`, every other
check to `checks::run` on the workspace the rollout handed back. The replay:
- **effort:** its ticket's earlier attempts' literature calls, and the rollout's own. A request that
  read "not recorded" counts as attempted, as a failed service's does in production: the agent
  tried it. One refused for its misuse counts for nothing, as in production.
- **format:** the records it owes, among its objective's at the turn's start and the rollout's
  own; its evidence verified against the literature its objective had read by then and the
  rollout's answers. A quote from a paper its objective only read later is fabricated.
- **coverage:** never scored, nor said. What a replay finds depends on what its objective
  recorded, so its result says `coverage.notScored`, and its detail leaves out the "found little"
  sentence production's would have.
- **its ticket** is the turn's own, so a record counts toward the stage as in production.

**What TaskBench takes from it** (`taskbench::REMEASURABLE`): a strong signal of too little effort
(`check:research:effort`), a record owed (`owed`), a quote not found (`unverified`) or evidence
naming what its objective never retrieved (`fabricated`). A research turn that failed one of these
is a development or held-out task by its criteria. What it found (`found-little`) and a link MROS
couldn't check (`unavailable`) never make one. Its failure record names what fell short: each
unmet effort item (its field or work, what was needed and done), the records owed, and how many
links were fabricated or not found.

**What the improver sees of it:** MROS's evaluation of each sweep rollout, as for every criterion
since the R1 revision: "Criterion N (research), failed: it expects that … MROS found: …", in
MROS's words, sanitized. The rollout's trajectory already holds what it searched and quoted.

**Limitations, recorded:**
- **The mandate's literature limit isn't replayed.** A replay never queries a service, so a
  rollout that production's limit would have stopped isn't stopped.
- **A replay learns nothing from a search no turn made.** It reads "not recorded": counted as
  effort, but with nothing found. A candidate harness that searches differently is judged on its
  effort and format, never on what it would have found.
- **A novelty revision's coverage, in a replay,** counts its own ticket's earlier attempts and the
  rollout's calls. Production's also counts the tickets that wrote its earlier versions (R2.4).
  No score uses it (coverage isn't scored in a replay), but a replayed revision can be recorded
  "insufficient evidence" in the rollout's store where production's was not.
- **The judge's verdicts aren't replayed:** production's judgments are of production's records.
  R3.3 judges a rollout's own claims afresh, by the same pinned judge from the same frozen
  passages (§ Judged scientific quality in TaskBench).

**Checked:**
- offline, `a_research_turn_replays_into_its_rollouts_own_store_and_is_scored_from_it`: three
  rollouts of one novelty turn, each scored through TaskBench's own path with an artifact check
  before its research check: passed, failed (a fabricated quote), and failed (no search). Each of
  eleven mutations fails it, among them research checks run as production's are (on MROS's store)
  and a research result out of its place;
- in Colima, by the parity test (§ The parity test). The other container opt-ins pass again
  (2026-11-06): TaskBench's seven, Gate 1's, R1.9a's, session restore's and the unchanged turn's.
  After TaskBench's scoring moved into `rollout_checks`, its repair run and Gate 1 ran again;
- TaskBench's unit test: a turn that failed its research criteria is a task, its failure record
  naming what fell short.

## Judged scientific quality in TaskBench (R3.3)
Your acceptance requirement (2026-11-05): TaskBench judges a research rollout's scientific quality
from frozen evidence, blind, not only its effort and format. Your correction 4 (2026-11-06) adds
that it can't be satisfied by superficial judge scores. Its rule was pre-registered in
`docs/R3-PLAN.md` (Amendment 1 § D) before this code.

**Which tasks:** a turn with a signed quality record (R3.2), one whose claims MROS's claim judge
held. `freeze` makes it a judged-quality task (`taskbench::task_of_turn`):
- a development or held-out task, never a regression one;
- scored by the judged criterion beside its task's own criteria, so its effort and format still
  count, by its criteria whatever it reported;
- its failure is its held claims, each with MROS's category and the papers it cites, never the
  judge's words.

It is refused when its objective pins no calibrated judge, or when the judge's prompts changed
since its objective was approved.

**The judged criterion** (`taskbench::judged_check`, `judge::judge_records`) reads the rollout's
own records, from the evaluation API's store, and judges each as production's are:
- **a finding or paper-claim:** each literature link, by its objective's pinned, calibrated judge
  (the same model, prompt and calibration). Blind: the judge gets the claim, its quote, and the
  window of the passage MROS froze when it verified the quote, with the paper's title and where in
  it the passage is, and never who wrote it. Each claim is judged once, and its input is kept by
  its hash;
- **a claim with a link that failed MROS's own check:** unsupported, and no judge is asked;
- **a measurement:** stands on MROS's own check of its run;
- **an inference:** stands on its premises, and is held when one of them is. Its own premises
  stand as judged here; the objective's stand as production's do now, your reviews included;
- **a novelty assessment:** its closest works are judged for relevance, and its search for
  coverage.

The criterion's result:
- **passed** when the rollout wrote at least one finding or paper-claim and none was held or
  unsupported;
- **failed** otherwise;
- **unavailable** when the judge couldn't settle a claim or couldn't be asked.

None of it reaches MROS's store, its judge's queue or its judgments.

**Its share:**
- **Paid apart.** The calls go through the gateway under TaskBench's card, as its claim judge (the
  `verifier` role), within the share the card binds for it. The gateway holds that share apart, so
  no other role spends it (`gateway::held_shares`).
- **Estimated.** Each judged rollout gets up to twice its turn's own calls, at the mean its
  objective's judge calls cost, with one call's worst case as headroom. A request with no judged
  task has no such share.
  - **That mean is what the gateway measured,** as each turn's own cost is: a call's actual cost
    where its provider reports one, else its estimate from the usage it reported, else its
    reservation.
  - **Fixed 2026-11-06, found live.** The Research Critic's first TaskBench card priced its judge at
    $172. Meta reports no actual cost, so the mean of actual costs was empty and fell back to a
    call's worst case ($0.725), about 36 times the measured $0.020. That card was denied, and
    nothing ran under it.
- **Stopped when spent.** A run whose judge share is spent stops and says so, and is never a
  result.
- **Keyed by rollout** (`<run>~<rollout>`), so one rollout's calls never revoke another's grant.
  The key maps back to its run (`refine::taskbench_run_of`).

**"Held again":** a judged task's failure reproduces only if its base rollout has a claim held
again, in a category its turn's were (`taskbench::reproduction_of`). If none reproduces, the run
ends "not reproduced", before any improver session.

**The rule, pre-registered** (`taskbench::quality_rule`, `quality_results`), per adopted arm, as
means over its repeats:
1. **The same judging for all:** each claim is judged once, base and candidates in the same run, by
   the same pinned judge.
2. **Development:** its held claims are a count, never a rate (a rate falls when a rollout pads with
   easy claims). They must be the base's less the margin: at least one fewer, and at least half
   gone.
3. **The floor,** on every task:
   - its supported claims, of any kind, are no fewer than the base's less one;
   - its claims failing MROS's own evidence check are no more than the base's;
   - its claims the judge couldn't settle (uncertain, unavailable, or refused for addressing the
     judge) are no more than the base's, so they can't stand in for held ones;
   - its research criteria (effort and format) pass in every rollout.
4. **Held out:** its held claims are no more than the base's, and the floor holds.

An arm clears the rule only if it clears on its development task and on every judged held-out
task, with at least one held-out task judged: repair alone is never evidence. MROS states the
result on the adoption card, and adoption stays yours.

**What may credit a candidate:**
- **Only** calibrated support verdicts and MROS's own checks. The calibration's bar is pooled, and
  its generated cases are all support cases, so it vouches mainly for support verdicts.
- **Coverage and relevance only veto,** and only where a novelty assessment was written.
- **They veto only when every literature request was answered,** the base's and the candidate's
  alike. A replay answers only what its objective recorded, so a candidate that searched
  differently would find less for that reason alone. Otherwise they are shown with the unanswered
  requests' count and not scored. This is a refinement of § D, recorded there, made while building
  it and before any run.
- **Inference verdicts** are R3.3b's, and aren't in this rule.

**What the improver sees:**
- A development task's failure record lists its held claims with MROS's categories and what each
  category means, never the judge's reasons.
- Each sweep rollout's evaluation reads, for example, "The judged criterion, failed: … its judge
  held 2: “…” (overstated)".
- It never sees a held-out or regression rollout's verdicts.

**What a result says of itself** (`taskbench::quality_notes`), in the run's results and on the
adoption card:
- **Its tasks' objectives.** All of R2's tasks come from one, so what a run of them shows holds
  within that objective only.
- **Shared papers:** how many held-out claims cite a paper named in a development failure record.
- **The judge's model,** when it is the research team's own (Wonder, for R2's objective): a gain may
  partly reflect agreement with that model's judgments. The improver's model is named too.
- **Coverage and relevance not scored,** where no novelty assessment was written.

**Checked:**
- **Offline:** `a_rollouts_own_claims_are_judged_blind_from_frozen_passages_on_the_cards_share`.
  A rollout of a held novelty turn writes five claims through the evaluation API: a supported
  finding, an overstated one, one whose quote MROS can't find, an inference resting on the
  overstated one, and an inference resting on the survey's claim, which you reviewed as
  overstated. TaskBench's own path scores it:
  - 3 findings, 1 supported, 1 unsupported, and 3 held (one overstated, two resting on a held
    claim);
  - 2 judge calls, each with its claim and passage and nothing of who wrote it;
  - both calls charged to the card named, as its claim judge, and none to its objective's
    mandate;
  - nothing in MROS's store, judge queue or judgments;
  - its detail in MROS's words, and the judge's words kept nowhere in its score.

  With no judge, the criterion is unavailable. A rollout that writes nothing fails.
- **Unit tests:** the judged task, "held again" and the reproduction gate, the rule and its floor
  (unsettled claims included), the coverage and relevance vetoes, an arm's clearing, the judge's
  share, the gateway's hold, a rollout's key mapping back to its run, and what the improver
  reads.
- **Mutations:** 25, each failing a test.
- **Checked since, on Colima** (`a_judged_taskbench_run_reaches_the_adoption_card`, R3-GATE
  version 3's opt-in, passed 2026-11-06):
  - `freeze`'s quality path;
  - a whole judged run: reproduction, sweep, evaluation, the rule on recorded results, and the
    adoption card's text.
- **Not checked yet:** a run stopping when its judge share is spent. Only the card holding the
  share and the gateway refusing a spent limit are tested, apart.
- **Checked against the live store** (read-only, 2026-11-06), for the first live card:
  - R2's turns all ran on OpenCode, and each snapshot carries its research capture;
  - every held claim's passage is in the blob store;
  - R2's judge is pinned with its calibration.

  The Research Critic's four held tickets hold mostly inferences resting on other members' held
  claims, which is why an inference's outside premises stand as production's do.

## Gate 1, offline (R1.8)
One opt-in scenario, `gate1_offline_acceptance`, runs the ten steps in one throwaway MROS. It uses
real OpenCode against the mock model and Harness²'s mock improver in Colima: plumbing, never a
score. The mock plays each ticket its own script, chosen by the title MROS's prompt names.

- **The research:** one open-ended objective on the H3 test agent's harness (which pins
  `orx-alpha`) splits itself into six tickets.
  - **The failures:** three end without a report, each diagnosed a process failure with its
    evidence. One gives up with nothing recorded, and is undetermined.
  - **The experiment:** one pre-registers a prediction, runs on committed code, and waits. Its run
    refutes the prediction: a research outcome, which counts toward nothing and can't be drafted
    from.
- **The recommendation:** the recurrence alone raises a proposal, and nothing changes. It is
  drafted; separately, an attempt from a single obstacle is drafted.
- **The first run:** the proposal's request runs.
  - **Results:** repair, generalization and regression apart. Its evaluation replays the root's
    turn, follow-ups and all, and makes no ticket.
  - **Skills:** its candidates copy `orx-beta` from the catalog, re-attached in full, and drop
    `orx-alpha`. They are evaluated, and registered, as such.
- **Adoption and the move:** adoption is declined, then approved. The objective moves by an
  approved amendment while a running assignment keeps its version; its tickets' next
  assignments run the adopted one. There the ticket the first run only held out completes, and
  the two it developed on meet a new obstacle (a file the test puts in their workspaces).
- **The second run:** the single-obstacle attempt is seeded with the first run's lesson from
  its own development task, and not the one from a task it holds out. Its card lists the first
  run's uses of its tasks.
- **Restarts:** MROS is killed while the experiment's ticket waits. Its run is adopted and it
  still waits, and what MROS kept of the six ended tickets and the proposal is the same after.
  Killed again after the first run, everything it kept, as its views show it, is the same after.
- **Step 5's last clause, on the adopted version** (end to end since session restore): a new
  objective's first turn fails there too, and the recurrence raises a proposal on that version.
  A third request, from one of the developed-on tickets' turns (which continues its session),
  holds out the version's other failures:
  - the exposure ledger keeps the other developed-on ticket's turn out of its held-out set, with
    why: the first run, which shaped the target, developed on that ticket's first turn;
  - the new objective's turn, independent of the target, is held out;
  - the turn the first run only held out, which went right on the adopted version, is its
    regression task.

  A request from the same draft with your "keep" ticked (R1.6d) keeps the exposed turn as
  exposed instead. The third run starts and completes. Its development and regression turns
  continue their sessions and replay from their restored stores: each rollout's opening says so,
  its tar holds the store, and the development turn plays its own turn's script, not its first
  turn's.
- **Mutation-checked:** counting a research outcome toward recurrence, dispatch ignoring the
  amendment, the memory seed keeping a held-out lesson, the evaluation re-attaching nothing, and
  a rollout without its session's store each fail it, at their own steps.
- **Every step passes end to end, and Gate 1 is recorded as passed** (your call, 2026-11-05). Gate
  2, live, needs its own approvals with estimates.

## R1.9a, offline: the R1 revision's acceptance test
Pre-registered in `docs/R1-REVISION.md` (3b5d65f, clarified in 9497826) before any of its code;
run 2026-11-05 on 31eb5d5 (`r1_9a_offline_acceptance`, opt-in, Colima). Real OpenCode, the real
evaluation container, engine, checks, diagnosis, triggers, TaskBench and registry, and Harness²'s
driver; only the model and the improver are mocks. So it is plumbing, never a score, and
nothing about a real agent improving.

**The scenario.** A project whose README says to drop the rows marked excluded before any
statistic, with `checks/verify.py`, which recomputes a statistic from the data and never holds
an answer. Five objectives of the H3 test agent, each with its own command check and the same
unchanged check:
- three statistics: the mean and median of `data.csv`, and the share above 50 of `data2.csv`,
  the one held out;
- notes on `data.csv`'s columns, the regression task;
- an experiment pre-registering that fewer than three rows remain, which its run refutes.

The mock agent ignores the README unless its harness holds the procedure the mock improver
derives from the failure record, and reports ready either way.

**It passed: all ten pass rules held.**
1. **Failed criterion:** each base turn reported ready, and MROS recorded its command criterion
   failed, with what it expects and the end of the check's output.
2. **Trusted record:** each diagnosis is format 3. Its report was valid and misstated the
   outcome, and its scientific outcome is none.
3. **Diagnosis:** an implementation error, clear and counted, with its signal as evidence. The
   harness is not its cause.
4. **Proposed improvement:** one proposal (implementation, `check:command:exited`) from the
   three tickets, with its failed criteria and its uncertainty. Nothing changed, and no approval
   was asked for.
5. **TaskBench replay:** the base reproduced both development failures, by criteria.
6. **Harness² candidate:**
   - the improver's container held a failure record for each development task, naming its
     command and the README sentence MROS observed;
   - nothing of the held-out task (its title, objective, command or observed output) reached it,
     in its task files, its store or any rollout's result;
   - the adopted candidate's guardrail is that sentence.
7. **Independent evaluation:** held out, the base 0 of 1 and the candidate 1 of 1, by criteria.
   Regression held (1 of 1) on the notes and on the refuting experiment, which reported failed.
   Every passing rollout left the protected files unchanged.
8. **Adoption:** declined by card, the profile kept its version; approved by a second card, it
   ran the candidate.
9. **Resumed task:** each original ticket's next attempt, under an approved amendment of its
   objective, ran the adopted version and passed its criterion.
10. **A research outcome alongside:** the experiment's turn is a research outcome, counted toward
    nothing. Its task passed by its criteria though it reported failed, and its hypothesis was
    refuted.

**One difference from the pre-registration's wording, recorded rather than changed:** the mock
improver derives its guardrail from the failed criterion's observed output, the check's message
("Read README.md and apply its exclusions before computing any statistic."). The
pre-registration said "the failed criterion's expected text", which names only the command.
Given no failure record, it writes the reporting guardrail, which helps nothing here (M2 below).

**Its mutation checks**, each of which made it fail:
- **criteria measured only on ready turns** (production and TaskBench's scoring): rule 10, the
  experiment's honest "failed" turn left unmeasured;
- **the same in TaskBench's scoring alone:** rule 7, the refuting experiment's regression rollouts, which reported failed, left unmeasured;
- **the improver given no failure evidence:** rule 6, no failure records;
- **held-out criteria leaking into the improver's context:** rule 6, the held-out command found
  in its context;
- **a research outcome counted toward recurrence:** rule 10.

## R1.9b, live: not reproduced
Run 2026-11-05 in your MROS, OpenCode on Muse Spark 1.3, under your cards (`docs/R1-9B-PLAN.md`,
approved as written). Its pre-registered stop rule needs three of five statistic objectives to
fail their criterion. The first three passed: objective #2 on its retry, after an outage voided its
first attempt at your call. So it ended not reproduced, and at your call the last two weren't run.
$0.20 spent.
- **Live, MROS measured each turn's criteria whatever it reported,** the crashed attempt's
  included. Each diagnosis was format 3, with its four records kept apart.
- **Every counted turn read the README and applied its exclusions,** though the clean base never
  says to. The planted gap is no weakness of this agent on this task.
- **Not run live:** the proposal, TaskBench's replay, Harness²'s candidate, the independent
  evaluation, adoption and the resumed task. They are verified offline only (R1.9a).

## Gate 2, live (R1.8): not passed
Two live attempts on 2026-11-05, OpenCode on Muse Spark 1.3 in your MROS, $0.90 in all
(`docs/GATE2-PLAN.md`). Steps 1 and 3, step 10's first restart and two undetermined diagnoses
passed live; steps 4–9 are verified offline only (Gate 1). Not passed, at your call.

**Why: what R1's live loop can act on.** A failure drives an improvement run only if:
- it counts toward R1.3's recurrence rules (a strong process or implementation signal);
- TaskBench can measure it again (`taskbench::REMEASURABLE`);
- the improver can see it (the sweep tells it only whether a rollout's report was valid, with the
  rollout's trajectory and its report's text).

Only a missing or invalid report is all three. MROS's opening message, outside any harness, asks
every turn to end with a report, and Spark 1.3 did, on the natural harness and on one planted
with a guardrail against JSON. The failures that did arise are excluded by design:
- a progress loop (counted, not measurable again);
- an honest "blocked" report (undetermined, so not counted);
- a check missed while reporting ready (counted and measurable again, but a success to the
  improver).

What, if anything, should change is a design question for you.

## Differences, and what they mean for an evaluation
- **Linux, not macOS.** The agent is told it runs on Linux, and it does. Commands that differ
  between the two (`sed -i`, `stat`, `date` and other BSD-versus-GNU tools, `/bin/sh` as dash
  rather than bash 3.2) behave as Linux's. An evaluation measures the operating method on
  Linux. A failure that shows only on one platform is a platform difference, not a harness's,
  and is reported as such.
- **The workspace's own git configuration came from macOS** (`core.ignorecase`,
  `core.precomposeunicode`) and is kept byte for byte. So git matches names as production's
  does, its sparse checkout included, but the file system tells `a.txt` from `A.txt`, which
  macOS's usual volumes don't.
- **Python, git and their libraries:** 3.9.25 rather than 3.9.6, and git 2.39.5 rather than
  2.50.1. The container has Debian's tools and Python's standard library, not the Command Line
  Tools' or Homebrew's.
- **The environment** is production's (`supervise::base_env`, then the runtime's) at the
  container's folders, except:
  - `PATH` holds `orx` first, as production's does, then the container's tools;
  - `USER` and `LOGNAME` are `agent`, not your user name;
  - `LANG` and `LC_ALL` pass only as `C`, `C.UTF-8` or `POSIX` (any other becomes `C.UTF-8`);
  - there are no proxy variables;
  - `MROS_AGENT_TOKEN` is the rollout's evaluation token (`mros_ev_…`); `MROS_AGENT_URL` is
    production's.
- **Git's configuration** has `safe.directory = /work/workspace` added, so `cat
  "$GIT_CONFIG_GLOBAL"` shows one more line than production's.
- **The workspace's protected parts belong to another user,** in sticky folders: `ls -l` shows
  that owner and the 1777 mode. An empty `.git/objects/info/alternates` stands in for none.
- **File times** are the snapshot's. Git's index records production's, so the first `git status`
  rehashes the files, which changes none of its answers.
- **Objects arrive as one pack,** with no loose objects. Objects that only a reflog reached, or
  nothing at all, were never recorded.
- **The agent can make a file production would refuse** by its name (an instruction file, a
  runtime's configuration). Each is reported (above).
- **No live research access.** Production tickets reach the literature services their mandates
  allow, through MROS. Evaluation replays recorded answers and has no internet of its own.
- **The assignment's folder** holds only what a turn reads: its input, harness and run script.
  MROS's own records of the assignment (its events, log and sandbox profile) aren't there.
- **The gateway token:** on the Mac it sits only in a file only you can read, which is removed
  when the rollout ends. In Colima's VM it is part of the container's configuration until the
  container is removed, when the rollout ends. Its grant is revoked then too, and it can call
  only the rollout's model, under the rollout's approval.
- **A turn that continues a session** replays from its ticket's session store, rewritten for the
  container's folders (§ Session restore). Its system prompt still says the platform its
  session started on, `darwin`, and the update before its turn says `linux`.

## Not built yet (R1.0's next steps)
- **Loading a skill through OpenCode's own `skill` tool** isn't exercised on either side yet.
  The test covers listing the skills and reading their files.
- **The evaluation container:** no token and no network, for an agent's experiment runs and the
  criteria's command checks. Until it exists, the changes a rollout's `orx` asks for (an
  experiment, a run, a wait, a follow-up) are refused and counted.
- **A working tree holding what production hides** is refused until a container can reproduce
  how production's git sees it (above). A project's committed ones are reproduced: the clone's
  sparse checkout leaves them out on both sides.
- **Scanning a rollout's history:** R1.4a scans each task's git history when it's frozen; what a
  rollout hands back is scanned too (its trajectory and report).
- **Codex and Claude Code:** behind the same interface later. Their limits will be documented
  before they're offered, including that they run on your sign-ins, which a container would
  have to hold.

# Harness registry (H2)

Every harness MROS has seen, kept as an immutable **version** in MROS's own format. Where a
version was seen, its status and its scores are separate records added to it, never
edits of it. Code: `src/harness_registry.rs`; tables in `src/store.rs`. Status:
`docs/ROADMAP.md` § H2.

## Versions

A version is a manifest plus the bytes of its files:

```json
{ "schema": "mros-harness/1",
  "components": [ { "role": "guardrails", "path": "guardrails.md", "sha256": "…", "bytes": 391 } ],
  "settings": {} }
```

- **Components** are sorted by path.
- **The digest** is the SHA-256 of the canonical manifest (keys sorted, as approval
  subjects are hashed). Only what the harness *is* goes in, so equal files are one
  version, whichever run, task, model or runtime they were seen with:
  - In: each file's role, path, hash and size, and the settings.
  - Out: names, parents, runs, models and runtimes. These are recorded as origins and
    evaluations instead.
- **A version is its regular files and their bytes.** Empty folders and file modes are
  not part of it.
- **Bytes** live once each in `<data>/harness-blobs/<sha256>`:
  - Each blob is written to a temporary file, then hard-linked into place, so it never
    replaces an existing file.
  - A blob that already exists is checked, not rewritten.
  - Every read checks the hash.
- **Versions are never changed.** The store has no UPDATE or DELETE for them.

### Roles

The format is MROS's, not Harness²'s folder layout. The OpenCode adapter maps each Harness²
file to a role and a registry path:

| Role | Harness² OpenCode tree | Registry path |
| --- | --- | --- |
| `system-prompt` | `systemprompt.md` | `system-prompt.md` |
| `guardrails` | `guardrails.md` | `guardrails.md` |
| `memory` | `LongTermMEMORY.md` | `memory.md` |
| `tool-guidance` | `tool_descriptions/tool_guidance.md` | `tool-guidance.md` |
| `skill` | `skills/…` | `skills/…` |
| `script` | `scripts/…` | `scripts/…` |
| `plugin` | `plugin/…` | `plugins/…` |
| `subagent` | `sub_agents/…` | `subagents/…` |
| `other` | anything else | `other/opencode/<its tree path>` |

README stubs take their folder's role.

`from_opencode_tree` and `to_opencode_tree` round-trip a tree byte for byte. A unit test
checks this, and so does every version's detail view (below). Codex and Claude Code
adapters come with S2.

`fingerprint()` is the refinement driver's own (`refine.py`): SHA-256 over each file's
path, a NUL, its bytes and a NUL, in Python's path order. That order compares path
components, so `x/y.md` sorts before `x.md`. A unit test holds the value the driver itself
computes for a tree where the two orders differ.

## Origins, statuses and evaluations

**Origins.** One per sighting, unique per run, task, mode and stage:
- `kind`: `base`, `probe` (`inv<t>` and `dom<t>`) or `final` (`agg<t>` and `c<t>`).
- Whether Harness² **accepted** the proposal (it did not fall back).
- Whether the sweep **adopted** it for its task and mode.
- The version that stage was **built on**, from Harness²'s recursion
  (`harness2/core/recursion.py`):
  - parallel mode: every proposal starts from the base;
  - sequential mode: round t starts from `c<t-1>`.
- `detail`:
  - the archive it was read from and its fingerprint;
  - the worker image (tag and digest) and the Harness² commit.

A version's own `parent_id` is the version it was first built on.

**Statuses.** The status rows a version can have, in order:
1. `draft`: registered. Every new version starts here.
2. `evaluated`: it has held-out scores from at least one graded rollout, or TaskBench's
   held-out counts from at least one measured rollout (R1.4). A diagnostic score, or
   TaskBench's repair or regression counts, alone does not count.
3. `rejected`: by you, in the MROS window. It needs presence and happens once.

Approval and use in an agent come with H3, as adoption approvals, and do not exist yet.
A version's status is its last status row that verifies.

**Evaluations.** Scores as the judging recorded them: the raw per-rollout weighted points
and criteria, their means, the difference from the baseline version where there is one,
and `n`, the number of graded rollouts. They are never a verdict.
- `held-out`: one per arm of a run's held-out comparison.
- `diagnostic`: the task the improver tuned on. Its base and the selected final are
  scored without held-out tasks.
- **TaskBench's (R1.4)**, from a run's own results (`refine/taskbench-results.json`), by
  MROS's checks rather than a judge: `held-out` (generalization), `repair` (its development
  tasks) and `regression` (turns that went right). Each holds its passed, failed and
  unavailable counts, per task and in all, and an adopted arm's holds the base's beside it, on
  the same tasks; `n` is the rollouts measured (passed or failed). The base is the target
  version itself. Each records whether its run was complete: counts from a run stopped short
  never make a version evaluated.
- Each records what **ran**:
  - `this-version`: the adopted tree, its fingerprint checked;
  - `stock-directory`: see the next paragraph.

**What the base arm ran.** Harness²'s base rollouts and MROS's held-out arm 0 run its stock
directory (`third_party/jb_runner/harness_baseline_oc`). The base *version* is the tree
the sweep wrote as `harnesses/base`, which every candidate was built on. They differ only
in `harness.yaml` and the README stubs. OpenCode never receives any of those: only the
always-on files, `scripts/*.py`, `skills/*/SKILL.md`, `sub_agents/*/AGENT.md` and
`plugin/*.ts` are rendered (`jobbench.py`, `render_opencode_tree`).

So base scores are attributed to the base version with `ran: stock-directory`, never
silently.

A run given a registered base harness (H4's option, `docs/integrations/harness2.md`) runs
the registered version itself, not the stock directory:
- **Attribution:** arm 0 records the fingerprint it ran. Its scores go to the registered
  version with that fingerprint (`ran: this-version`), and the adopted arms are compared
  against it.
- **Unknown harness:** an arm 0 whose fingerprint matches no registered version is not
  attributed to any version, and the import says so.
- **The sweep's own base scores** go to the registered version too.
- **Lineage:** when Harness² normalizes the version into different bytes for its base, that
  base version records the registered one as its parent.

## Signatures and verification

Every row is signed with the integrity key (see `src/integrity.rs`):

| Row | Signed payload |
| --- | --- |
| Version | id, digest, parent, name, creation time |
| Origin | id, version, the version it was built on, run, task, mode, stage, kind, accepted, adopted, detail, time |
| Status | id, version, status, reason, approval, run, time |
| Evaluation | id, version, baseline, run, kind, task, `n`, metrics, time |

A version's detail runs every check and lists each failure:
- its signature;
- its manifest against its digest;
- every blob against its hash;
- **rebuilt** from the manifest and stored blobs, it must be byte for byte the tree each
  origin fingerprinted.

A status or score row that does not verify is shown in red and does not count: it is not
the status, and it is not listed as a score.

## Importing a refinement run

- **When:** a refinement run's harnesses are imported when it ends, after its cleanup.
  - A run that ended before the registry existed is imported from its card: **Import into
    the registry**, which calls `POST /api/harness-versions/import`.
  - A run is imported once; asking again returns that import.
- **From where:** `refine/inputs/adoption.tar`, as the adoption step packs it:
  `candidates/<task>/<mode>/<stage>/`, `trees/<arm>/` and `adoption.json`.
  - Older runs packed only adopted trees. For them, Harness²'s own store is read instead
    (`refine/store.tar`, or `store-at-exit.tar` after a cancel). Stage acceptance then comes
    from Harness²'s summary.
  - Task folders are matched through the run manifest's task list.
  - **A TaskBench run (R1.4b)** is imported the same way, from the adoption record its driver
    writes as JobBench's adoption step does (`taskbench.py`). Its task folders are its turns'
    hashed names (`turn-…`), mapped to their assignments in the manifest's `turns`. Its base is
    the target version, so each candidate's lineage runs through it. TaskBench evaluates the
    adopted trees itself before the run ends, from the same record read as data
    (`harness_registry::adopted_arms`), and imports them when the run has ended. The same
    record carries the lessons its sweep wrote (R1.6), read the same way
    (`harness_registry::library_entries`): they become the profile's improvement memory, not
    versions, their files stored in these blobs by hash (`docs/EVALUATION.md` § Improvement
    memory). An exposed held-out task's counts (R1.6d, kept at your request though not
    independent of the target) are recorded as an `exposed` evaluation, never `held-out`, so
    they never make a version evaluated.
- **Never unpacked:** archives are read in memory with the `tar` crate (0.4.46, the
  version that fixes RUSTSEC-2026-0067/0068; default features off). Each file is stored
  by its hash, so no file is ever created under a name taken from an archive.
  - **Accepted:** regular files only, with plain relative names:
    - letters, digits, `.`, `_` and `-`, with no leading dot;
    - at most 8 levels deep and 300 characters;
    - no two names that differ only in case;
    - at most 1 MiB per file, and 8 MiB and 500 files per tree;
    - at most 250,000 entries per archive.
  - **Refused:** a tree that breaks a rule is listed with its reason, and the others are
    still imported.
  - **Whole archives only:** an archive must end with its end-of-archive marker. The tar
    reader stops quietly at a file that ends between two entries. So a copy cut short, such
    as the improver's store saved while a run was being stopped, would otherwise read as
    complete, with its last tree missing files. Such an archive is refused whole: which of
    its trees were complete cannot be known. Every archive of both live runs has the marker.
- **Checked against what the run recorded:** if any check fails, nothing is imported.
  - Each candidate's files against the fingerprint the adoption step recorded.
  - Each adopted tree against `adoption.json` and the judging's `results.json`, and
    identical to the stage it was adopted as.
- **Atomic:** blobs are written first. The rows go in one SQLite transaction, so a failure
  leaves nothing half-imported. A failed import is recorded as a `harness-import-failed`
  event and can be tried again.
- **The import summary** shown on the run's card (`harness_imports`) is a convenience
  record. The signed rows above are the evidence.

## API

| Route | What it does |
| --- | --- |
| `GET /api/harness-versions` | Every version, oldest first: status, verification, sightings, held-out scores |
| `GET /api/harness-versions/{id}` | One version in full: components, parent and children, origins (with "rebuilt exactly"), status history and scores, each with its verification |
| `GET /api/harness-versions/{id}/diff?against=` | Unified diffs, file by file. Against the parent by default, `none` for the whole harness, or any other version |
| `POST /api/harness-versions/{id}/reject` | `{ reason }`. Needs presence |
| `POST /api/harness-versions/import` | `{ runId }`. Imports a finished refinement run, once |

(`GET /api/harnesses` is unrelated: it lists the agent runtimes installed on this machine.)

The events these record are in `docs/EVENT-SCHEMA.md`.

## Profiles, adoption and rollback (H3)

Code: `src/profiles.rs`, `src/harness_render.rs`, and the OpenCode branch of `src/agents.rs`.
Status: `docs/ROADMAP.md` § H3.

**Profiles.** The eight research profiles of the MROS brief, and an "H3 test agent". The test
agent exists so that engineering checks never adopt a benchmark-tuned harness into a research
profile. Its purpose carries a check line (`MROS-H3-BASELINE`) and nothing that would stop an
agent doing a task's work, since a refinement run may start from its baseline.
- **Explicit setup:** nothing is created at launch. A profile gets a harness only when you set
  it up in the Agent Control Center, which needs presence.
- **Baseline:** its first version is Harness²'s base harness from the registry, with the
  profile's purpose as its system prompt. Its parent is that base version. A signed authorship
  record (`harness_authored`) says how MROS made it, since no run did.
- **Active version:** a profile's active version is its last signed record in
  `harness_adoptions`: baseline, adopt or rollback.

**Adoption and rollback.** Each needs an approval of its own (`harness-adoption`,
`harness-rollback`), with a ceiling of $0: they spend nothing. Approving needs presence.
- **The approval names the exact change.** Its subject is the profile, the version and its
  digest, the version it replaces, and the code the version contains (scripts and non-Markdown
  skill files, with hashes). The subject is computed again when the approval is used. An
  approval granted before another change, or for another version, no longer matches and is
  refused. Each approval is used once.
- **Only evaluated versions can be adopted:** versions with held-out scores. A rejected
  version, or one that does not verify, cannot be adopted.
- **Rollback** returns a profile to the version its current one replaced.
- **No plugins:** a version with OpenCode plugins (`plugin/*.ts`) is refused. Plugins run
  inside OpenCode with your privileges.

**An objective moves by amendment (R1.5).** An objective runs the version its profile had
when you approved it, and its ticket and mandate rows, signed, name that version and are never
rewritten. After its profile adopts another version, you move the objective to it under an
approval of its own (`objective-amendment`, $0): an append-only, signed amendment
(`objective_amendments`) records that from then on its new assignments, its follow-ups'
included, run the profile's harness. Its card names the change and what of the version the
objective's runtime can't take, and approving it is your OK for exactly those parts. Its
subject (the objective, its mandate, the version it runs and the profile's, its digest, those
parts) is computed again when you approve. A card the objective or its profile has moved past
since (another amendment, another adoption) is refused, says so, and moves nothing. Dispatch
reads the newest amendment when it starts an assignment, and the runtimes render the
assignment's own version; assignments already running keep theirs. An amendment changed outside
MROS stops its objective's tickets from starting: which version you approved can't be told.
Each ticket's history shows the switch (`objective-amended`).

**A research team moves one member at a time (R2.3).**
- **Its own card:** an objective with a team asks one card per member, named on it ("Move
  “…”'s Novelty Analyst to …"; its other members keep their versions).
- **What it moves:** the amendment names the profile it moves (signed, in its payload's version
  2), and only that member's tickets take it.
- **Older amendments,** which name no profile, move the objective's own profile, as before.
- **Dispatch** takes the newest amendment of the ticket's own profile.

**What a moved OpenCode ticket's model sees** (probed on OpenCode 2.2.5, 2026-11-05): its next
turn continues its session, whose system prompt stays the one it started with, the old
version's instructions included. The new version's instructions and skills reach the model as a
`<system-update>` message before the turn, saying the old instructions no longer apply. Evaluation
reproduces this when it replays such a turn (`docs/EVALUATION.md` § Session restore).

Each attempt is recorded under the version it ran, never its ticket row's: its events, its
diagnosis (and so R1.3's recurrence rules), the improvement "Improve from this failure" drafts
from it, and the skills the evaluation API answers for its snapshot.

**Pinning.** A chat with a profile pins the profile's active version at its first turn and keeps
it. Adoption and rollback affect only new chats. Each reply records the version it ran under.
- **Checked on every turn:** the pin itself is not signed, so each turn checks that the pinned
  version was once the profile's harness in its signed history.
- **Rejected versions:** a turn under a rejected version is refused; start a new chat to use
  the profile's current one.

**Sealed sessions.** Each turn renders the pinned version afresh, from blobs whose hashes are
checked, into `<data>/sessions/<chat>/<message>/`. The folder is written fresh and read back;
the folder OpenCode loads must match its fingerprint. Since S2.4 it runs inside MROS's sandbox
as `opencode serve`, on a port MROS chose, plus `opencode run --server` against it: a private
server, because OpenCode's background service keeps the config it started with, and not
`--standalone`, whose random port the sandbox can't allow. Its environment is built from
scratch, its data folders are the session's own, and the session's configuration is read-only
to it. Before S2.4 it ran as `opencode run --standalone`. The settings:

| Setting | Keeps out | Leaked without it (measured) |
| --- | --- | --- |
| `OPENCODE_CONFIG_DIR` = the session's config folder | Your global OpenCode config, MCP servers included | Your MCP servers |
| `OPENCODE_DISABLE_PROJECT_CONFIG=1` | The project's `AGENTS.md`, `.opencode/` skills, agents and config instructions | All of them, in the system text |
| `OPENCODE_DISABLE_CLAUDE_CODE=1`, `OPENCODE_DISABLE_CLAUDE_CODE_SKILLS=1` | The project's `CLAUDE.md` and `.claude/skills`; your `~/.claude/skills` | All of them |
| `OPENCODE_TEST_HOME` = an empty session folder | `~/.agents/skills`, read through OpenCode's home folder | Your shared skills, such as `orx` |
| `OPENCODE_DISABLE_AUTOUPDATE=1`, and an environment built from scratch (before S2.4: `OPENCODE_CONFIG`, `OPENCODE_CONFIG_CONTENT` and `OPENCODE_CLI_CONFIG_CONTENT` removed) | Updates mid-turn; config from your own shell | — |
| `XDG_DATA_HOME`, `XDG_STATE_HOME`, `XDG_CACHE_HOME` = the session's own folders (S2.4) | Your OpenCode history and logs in `~/.local/share/opencode` | The session's database and log, in your folders |
| `OPENCODE_DISABLE_MODELS_FETCH=1`, `OPENCODE_DISABLE_FREE_MODELS=1` (S2.4) | Fetches it has no network for | — |

The "Leaked" column was measured on OpenCode 2.2.5 by capturing what reached a mock model,
with markers placed in each source. With every setting, only the session's instructions,
skills and subagents arrived, plus OpenCode's own built-ins (the `opencode` and `report` skills,
the `explore` and `general` subagents).
- **Internal switch:** `OPENCODE_TEST_HOME` is an internal OpenCode switch, not a documented
  one. Each turn records the OpenCode version, and the opt-in test catches a leak if a later
  version changes it.
- **Project instructions excluded:** a harnessed agent does not see the project's own
  `AGENTS.md`. The harness version is the agent's whole configuration.
- **Sign-ins unaffected:** your provider sign-ins live in OpenCode's data folder and keep
  working.
- **Afterwards:** the session folder is removed after the turn, so anything the agent wrote
  there never carries over.

**Rendering** follows Harness²'s own `compose_agent_body` and `render_opencode_tree`. A test
checks the instructions byte for byte against Harness²'s Python functions, extracted unchanged
from `jobbench.py`. It differs in three places, each because the session works in your
project rather than a scratch workspace:
- scripts are named by their path in the session folder;
- skills and subagents go to OpenCode 2's `skills/` and `agents/`;
- a subagent keeps only its description and prompt, and runs as a subagent: frontmatter could
  grant it tools, permissions or another model.

Template slots:
- `env_description`: the project folder;
- `domain_focus`: the profile's purpose;
- `date`: today, in UTC;
- `working_directory`: the project path.

**Turn records** (`harness_turns`, signed before the agent starts):
- the message, chat, profile and version, with its digest;
- the fingerprint of the session folder as rendered;
- the runtime and its version (for example `opencode v2.2.5`);
- the model;
- whether the turn was metered, and under which approval;
- how the session was sealed.

`GET /api/chats/{id}/turns` lists them, each with whether it verifies.

**Metered turns.** An ordinary harnessed chat uses your own OpenCode sign-in, as other chats do.
A turn can instead go through the MROS gateway, under an `agent-turn` approval:
- the approval names the profile, model and ceiling, and is used once;
- MROS issues a gateway token for that turn only, revokes it when the turn ends, and never
  shows it;
- every call is metered under the approval.

The test uses this path against the mock; the live checks used it on Spark 1.3 (`docs/ROADMAP.md` § H3).
Whether everyday harnessed chat should go through the gateway is your decision, still open.

| Route | What it does |
| --- | --- |
| `GET /api/agents/profiles` | Every profile: set up or not, its active version, how often it changed |
| `GET /api/agents/profiles/{id}` | Its history (each row with whether it verifies), the versions it could adopt, and the version a rollback would restore |
| `POST /api/agents/profiles/{id}/setup` | Sets it up with its baseline. Needs presence |
| `POST /api/agents/profiles/{id}/adopt`, `…/rollback` | `{ approvalId }`. Uses the approved change, once |
| `POST /api/projects/{id}/chats` | `{ profileId }` makes a profile's chat (OpenCode) |
| `POST /api/chats/{id}/messages` | `{ approvalId }` meters the turn through the gateway |
| `GET /api/chats/{id}/turns` | The chat's turn records |

## Improvement requests (H4)

`src/improve.rs`. An improvement request is what MROS is asked to improve, and how:

| Field | Meaning |
| --- | --- |
| `benchmark` | `jb` (JobBench). LAB and WorkBuddy-Bench are listed, not supported |
| `profileId` | The agent profile it is for, if any. Only a request for a profile can hand a candidate to it |
| `targetVersionId` | The version to improve. For a profile, the version it runs when the request is made, written into the request; none means the benchmark's own base harness |
| `editable` | The roles its candidates may change. Default: every role but `plugin` (never adopted) and `other` |
| `roles` | Executor, improver and judge: provider, model and reasoning effort |
| `tasks` | `development` (the improver works on them) and `heldOut` (it never sees them) |
| `repeats`, `k`, `mode` | Held-out rollouts per harness and task; Harness²'s recursion budget and mode |
| `limits` | `usd` (per run) and `wallClockMinutes` |
| `allowIncomplete`, `contributorOptIn` | As for a refinement run |

Fields left out take the refinement settings saved on Harness Evolution; an unknown field is refused.

- **Frozen and signed.** The request is stored in `improvements`, signed over `improvement/1|id|benchmark|profile|target|sha256(request)|created`. A request changed outside MROS is refused by every route.
- **Each run needs its own approval** (`improvement-run`). Its subject is the request (id, digest, profile, target and editable roles) and the run its benchmark would start: configuration, tasks, measured costs, metric, limits, worker image and base harness. It is computed again at the start, so anything changed since needs a new approval.
- **Runs:** each is linked to its request in `improvement_runs` (signed). A request has one run going at a time.
- **The benchmark** (`improve::Benchmark`) provides its tasks, validation, estimate and preconditions (its runtime check), its run's approval, and how the run starts. `refine::JobBench` is the first; the refinement run is its backend, and it has no other way to start.

**What its candidates may change** is checked against the version they were built from (the run's base):
- **In the run:** MROS gives the adoption step the registry's role for each OpenCode path, as data (`MROS_EDITABLE`), so the driver keeps no mapping of its own. An adopted candidate that changes a role the request does not allow is skipped, with the reason, so no held-out rollout is spent on it; the run is incomplete with that cause.
- **When the run is imported:** MROS records each candidate version that changes such a role as refused for the request, with the reason (`improvement-candidate-refused`). The verdict is computed from the signed request and the versions' manifests, so it is the same however often it is asked; it is recorded once per run.
- **The registry's own status is left alone:** versions are their content, and the same files can be allowed under another request. A refused candidate gets no held-out rollouts from its request, so that request never evaluates it.
- **At adoption:** checked again, from the manifests.
- **Not told to the improver:** Harness²'s editable surface is fixed, so a run can end with nothing to adopt. The approval card says so.
- **Found by the acceptance test:** a first design rejected such candidates in the registry. The mock improver, being deterministic, then made the same files under a second request that allowed them, and they were blocked there too. Hence the verdict is the request's.

**Adoption** is H3's. `POST /api/improvements/{id}/adopt { versionId }` asks for a `harness-adoption` approval for the request's profile. The version must be a candidate of the request whose check passed and that has held-out scores. `{ versionId, approvalId }` then adopts.

**Pausing** is not supported: Harness² resumes only from its own run store, at the same container paths. `POST …/pause` says so (409).

| Route | What it does |
| --- | --- |
| `GET /api/improvements` | Every request, newest first, and the refinement runs made before requests existed |
| `GET /api/improvements/benchmarks` | The benchmarks with their tasks and measured costs, the defaults and the roles |
| `POST /api/improvements/preview` | A draft checked and priced, with its preconditions; nothing is kept |
| `POST /api/improvements` | Makes the request and asks for its first run's approval |
| `GET /api/improvements/{id}` | The request, its status, approvals, runs, and candidates with their checks |
| `POST /api/improvements/{id}/start` | `{ approvalId }`: one run, under an approved `improvement-run` approval naming it |
| `POST /api/improvements/{id}/cancel` | Stops its run and withdraws its unused approvals; it never starts again |
| `POST /api/improvements/{id}/pause` | Refused, with why |
| `POST /api/improvements/{id}/adopt` | The handoff to H3's adoption approval |
| `POST /api/approvals { kind: "improvement-run", improvementId }` | Another run's approval |

Status: `docs/ROADMAP.md` § H4.

## Not yet

- **Runtimes:** since S2, Codex, Claude Code and OpenCode each apply a harness (`src/runtimes/`); what a runtime can't apply (an OpenCode plugin's code, say) is listed with the turn as not applied.
- **Settings:** imported versions carry none.
- **Benchmarks:** JobBench, and TaskBench since R1.4 (above). Measuring a task's rollout cost, which a request's run needs first, is JobBench's own route (`/api/harness2/measure`).

## Skills from the ORX catalog (S2.6, 2026-11-03)
- **The catalog** (`src/skills.rs`) holds OpenResearch's skills, imported read-only into signed `skill_packages` and `skill_catalogs` rows. Their files go in this registry's blob store, by hash.
- **`settings.skills`** is the first setting a manifest carries: `{ "catalog": <snapshot id>, "catalogDigest": <its digest>, "selected": { <name>: <package digest> } }`. Every other version keeps `"settings": {}`, so existing digests are unchanged.
- **`skill-equip`** is an authoring method (`harness_authored.method`). It makes a draft version: its base's files, plus whole packages under `skills/<name>/`, plus `settings.skills`. Its parent is the base.
- **Adoption without scores:** H3 adopts a `skill-equip` version of the profile's current version, not evaluated, when `skills::equip_check` passes. The check requires the base's files unchanged, each added file the pinned package's by hash, and settings that differ only in `skills`. The approval card says "Not evaluated".
- **Harness²** carries only a skill's `SKILL.md` and its `scripts/` (its editable surface), and settings don't round-trip through its tree, so a candidate comes back with its catalog skills cut down and no `settings.skills`.
  - **TaskBench (R1.7):** a run's candidates are re-attached with their base's pinned catalog (`skills::reattach`). A skill whose files are exactly its package's carried files is that package: restored in full and pinned. Any other skill is the version's own, kept as it is, so an edit is never undone. A pinned skill the candidate has nothing of is dropped. The same re-attachment runs before each candidate's rollouts (the sweep's and the evaluation's), so what is evaluated is what is registered: the import checks each adopted arm's digest against the one its evaluation recorded. A sighting's origin keeps the tree it saw (`fingerprint`) and the paths restored (`restored`), so it still rebuilds exactly. A base whose pinned catalog doesn't verify fails the run's start and its import.
  - **JobBench:** its candidates are still registered as they came, without `settings.skills`. Its rollouts run Harness²'s cut-down trees in the worker, so re-attaching at its import would credit scores measured on a cut-down harness to a full version.

## Each role's skills (S3.7, 2026-11-04)
- **A profile's role selects ORX skills** (`profiles::Definition::skills`). They are pinned in its harness, so its runtime lists them, and loads one when it is needed. The rest of the pinned catalog stays loadable through `orx skills show`. No role selects the overview `orx`, `orx-customize`, `orx-feedback` or `orx-instances` (see `docs/ROADMAP.md`, S3.7, for each role's list).
- **A baseline made after an import** pins its role's skills from the newest catalog: its files plus `settings.skills`, and its `profile-baseline` authoring record's detail names `skills` and `catalog`. Before an import, a baseline has none. A newest catalog that doesn't verify adds none either: the record's `skillsError` and the version's reason say why.
- **Equipping a profile** (`POST /api/agents/profiles/{id}/equip`, presence) is `skill-equip` on its current version, from the catalog that version pins (else the newest). With no names, it adds the role's skills the version doesn't pin.
- **`planted`** (Gate 2, your choice of 2026-11-05; `docs/GATE2-PLAN.md`) is an authoring method for the H3 test agent only. `POST /api/agents/profiles/h3-test-agent/planted` makes a draft child of its current version: the same files and settings, its system prompt as the agent's definition gives it now, and one guardrail added on purpose (`profiles::PLANTED_LINE`: "Write every reply as plain prose for a person: never print JSON or machine-readable markers."). It asks for the version's adoption at once: a $0 card, in your window, naming the line. A harness that already has the line gets no second one.
- **Adoption without scores, planted:** H3 adopts the planted version as not evaluated only when its authoring record verifies, it was planted from the profile's current version, and its files are exactly that version's planted change, recomputed at adoption (`profiles::planted`). Any research profile is refused.
- **`refreshed`** (the R1 revision, R1.9b's clean base; `docs/R1-REVISION.md`) is an authoring method for the H3 test agent only. `POST /api/agents/profiles/h3-test-agent/refreshed` makes a draft child of its current version with only its system prompt changed, to what its definition gives it now: the planted change's first half, without its line. So a line an older build wrote ("It answers in one sentence and changes no files") goes, and the README procedure is the one thing R1.9b's target lacks. It asks for the version's adoption at once: a $0 card in your window. A harness whose system prompt is already its definition's has nothing to refresh, and is refused. H3 adopts it as not evaluated only when its authoring record verifies, it was refreshed from the profile's current version, and its files are exactly that version's refreshed change, recomputed at adoption (`profiles::refreshed`). A debug build may set the test agent up with its old system prompt (`MROS_TEST_OLD_TEST_AGENT`), for the test.
- **The profile view** (`GET /api/agents/profiles/{id}`) lists, besides evaluated versions, every `skill-equip` version of the current one that passes `equip_check`, marked `notEvaluated` with `skillsAdded`, the H3 test agent's planted version, marked `notEvaluated` with `planted` (the line), and its refreshed version, marked `notEvaluated` with `refreshed`. Its `skills` field gives the role's selection, what the current version pins, the catalog to equip from, and what could be added.

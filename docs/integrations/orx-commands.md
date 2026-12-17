# MROS's `orx` commands

Generated from `COMMANDS` in `src/orx.rs` (a test checks this file matches). Every command the ORX skills use is listed: supported now, planned (the milestone that brings it), or not in MROS (what to do instead). The catalog's import flags any command a skill uses that is not here.

| Command | Status | In MROS |
| --- | --- | --- |
| `orx skill` | supported | MROS's operating guide for this assignment (in place of OpenResearch's bundled guide) |
| `orx skills` | supported | the skills this assignment's harness pins: `skills list`, `skills show <name> [file]` |
| `orx skills list` | supported | the pinned catalog's skills, with their descriptions |
| `orx skills show` | supported | a pinned skill's SKILL.md, or one of its files |
| `orx projects` | supported | this assignment's project (an agent sees only its own) |
| `orx project view` | supported | this assignment's project: its experiments and recent runs |
| `orx runs` | supported | the project's runs, newest first (`--experiment <id>` for one experiment's) |
| `orx logs` | supported | a run's log, printed (not a file's path) with any secret values replaced: its last 64 KB, or from a byte (`logs <run> [--from <byte>]`; only the project's runs) |
| `orx skills add` | not in MROS | an agent's skills are part of its pinned harness: you import the catalog and equip a version in MROS |
| `orx templates add` | not in MROS | templates are part of a harness version, which you change in MROS |
| `orx create-experiment` | supported | an MROS experiment of this project and its branch `orx/<slug>` in your workspace, from its parent's branch (`--title`, `--parent`, `--baseline`, `--description`; a baseline's `--command`; `--predict '<metric> <op> <number>'` pre-registers what its run should log, signed before any run) |
| `orx exp` | supported | the project's experiments: `exp status\|desc\|move\|archive\|unarchive\|run\|sweep\|wait\|wake\|cancel` |
| `orx exp desc` | supported | an experiment's description; `--set <text>` or `--stdin` changes it, for an experiment this ticket made |
| `orx exp status` | supported | an experiment: its branch or code, parent, run command, latest run and commit |
| `orx exp move` | supported | re-parents an experiment this ticket made (`--parent <expId>` or `--baseline`); its branch and command stay |
| `orx exp archive` | supported | archives experiments this ticket made (`--only`, `--ancestors`, `--descendants`) |
| `orx exp unarchive` | supported | brings back experiments this ticket archived |
| `orx exp delete` | not in MROS | archive it instead (`orx exp archive`): deleting an experiment's record is yours, in MROS |
| `orx exp run` | supported | a run, within the mandate: an experiment this ticket made runs its branch's last commit in MROS's sandbox on this Mac, without network; the project's own run as you set them up (local or Colima); on Modal only as a sweep (`exp sweep`), on a card your user approves |
| `orx exp wait` | supported | records that you wait for an experiment's run (or `--project`: the first of this ticket's runs in flight) and tells you to end your turn: MROS wakes the ticket when it finishes |
| `orx exp wake` | supported | the same as `exp wait <expId>`: end your turn, and MROS wakes the ticket when the run finishes |
| `orx exp sweep` | supported | asks your user for a pilot sweep of an experiment this ticket made, on Modal: its arms × seeds in parallel Sandboxes, each shard getting MROS_SWEEP_ARM and MROS_SWEEP_SEEDS and printing one line a value, `MROS-RESULT {"arm": …, "seed": …, "metric": …, "value": …}` (`exp sweep <expId> --arms a,b --seeds 1-20 [--per-shard 10] [--parallel 10] [--timeout 900] [--cpu 1] [--memory 1024]`); the ticket then waits for the decision |
| `orx results` | supported | a sweep's results as MROS recorded them from its shards' logs: each arm, seed, metric and value, and each censored seed with why (`results <runId>`) |
| `orx exp cancel` | supported | cancels the experiment's run in flight, one this ticket started or of an experiment it made |
| `orx metrics` | supported | what runs logged (`METRIC` lines), from MROS's record: last values and ranges (`metrics <runId> [<runId>…]`) |
| `orx compute` | supported | the compute this ticket may use, and what is left of its mandate's runs; configuring compute is yours, in MROS |
| `orx compute status` | supported | the same as `orx compute` |
| `orx compute show` | supported | the same as `orx compute` |
| `orx compute catalog` | supported | the same as `orx compute`: there are no offers to browse in MROS |
| `orx compute instructions` | not in MROS | compute is configured by you in MROS, not by an agent |
| `orx compute configure` | not in MROS | compute is configured by you in MROS, not by an agent |
| `orx compute connect` | not in MROS | compute is configured by you in MROS, not by an agent |
| `orx compute default` | not in MROS | compute is configured by you in MROS, not by an agent |
| `orx compute ssh-config` | not in MROS | MROS gives agents no SSH access |
| `orx compute test` | not in MROS | compute is configured by you in MROS, not by an agent |
| `orx supervise` | not in MROS | MROS's engine supervises runs and agents itself |
| `orx agent spawn` | supported | proposes a follow-up ticket under the same mandate (its depth and count limits; your approval when it asks for each); `--profile <member>` has a member of the objective's team work it (R2.3) |
| `orx discover` | supported | searches literature through the services this mandate allows, MROS sending the query (`discover openalex\|arxiv\|biorxiv\|pubmed\|keyword\|embedding "<query>"`: `arxiv` is arXiv's papers through OpenAlex; `--field <field>` says which field a search is for, `--venue <name>` searches within a conference or journal; `--published-after`, `--published-before`, `--prioritize`, `--limit`); results are untrusted text |
| `orx paper` | supported | reads one paper (an arXiv id or URL, a DOI, an OpenAlex W… id, a PubMed id) through a service this mandate allows: its abstract; `--full [--section N] [--from K]` an arXiv paper's full text, by section (arXiv full text); `--refs`, `--cited-by`, `--related` its citations (OpenAlex) |
| `orx research` | supported | this research objective's records (R2): `research add\|revise\|show\|withdraw` |
| `orx research add` | supported | records a survey, claim, question, novelty assessment, hypothesis, critique, review or design (`research add <kind> --file <json> \| --stdin`); MROS checks it, signs it, and says what of its evidence it verified |
| `orx research revise` | supported | a new version of a record, its newest (`research revise <id> --file <json> \| --stdin`): nothing is overwritten |
| `orx research show` | supported | this objective's records, with MROS's verification (`research show [<id>] [--kind <kind>]`) |
| `orx research withdraw` | supported | withdraws a hypothesis, a new version saying why (`research withdraw <id> --because <claim ids, comma-separated>`) |
| `orx memory` | supported | Research Memory (I1): the records of this objective and of its project's other objectives, read-only: `memory search\|show` |
| `orx memory search` | supported | searches the records of this objective and its project's other objectives, each with MROS's facts and its category (held, unsupported, superseded, open, settled); judgments by their label, never the judge's reasons (`memory search [<text>] [--kind K] [--source <paper>] [--standing S] [--phase P] [--objective <rootId>] [--cursor C]`). Read-only: cite a paper and its passage, never another objective's record |
| `orx memory show` | supported | one record of Research Memory, with its facts (`memory show <id>`) |
| `orx project edit` | not in MROS | a project's settings are yours to change in MROS. For a run command, give a baseline experiment one (`orx create-experiment <projectId> --title T --baseline --command '<command>'`); its children inherit it |
| `orx instance create` | not in MROS | MROS creates no cloud instances: compute is this Mac or Colima, and Modal under your approval |
| `orx login` | not in MROS | there is no OpenResearch account in MROS: runtimes use the sign-ins MROS holds |
| `orx logout` | not in MROS | there is no OpenResearch account in MROS |
| `orx orgs` | not in MROS | there are no OpenResearch organizations in MROS |
| `orx up` | not in MROS | MROS is already running; an agent starts no servers of OpenResearch's |
| `orx feedback` | not in MROS | feedback goes to you, in MROS: put it in your MROS-REPORT |
| `orx telemetry` | not in MROS | MROS sends no telemetry |
| `orx tensorboard` | not in MROS | MROS shows a run's metrics itself (with trackio, S3.5) and starts no TensorBoard server |

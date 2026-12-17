# Providers, secrets and spending

Status on 2026-11-02, MROS 0.2.0. Your keys are stored in the Keychain, the free checks
and the paid tool-call tests have passed against the real APIs (about $0.011 in total),
and no paid compute has run.

| Piece | State |
| --- | --- |
| Secrets in the macOS Keychain, scoped per experiment and per agent harness | Built and tested |
| Approvals (single-use, with a dollar ceiling, signed when you approve in the MROS window) | Built and tested, including direct edits of the store |
| Meta Model API and Baseten adapters, free connection checks | Built; **passed against the real APIs** with your keys |
| Paid tool-call compatibility test | **Passed for four models** under your approvals (below) |
| Model gateway: metering, ceilings, ledger | Built and tested against the mock |
| Network for model-backed workers (gateway only) | Built and verified on the Colima worker |
| Modal compute backend | Built; token and rates verified (free); **no run on Modal yet** (each needs your approval) |
| Model-backed Harness² configuration, estimate and preconditions | Built. The measured rollout ran with your keys; the refinement run is built and verified against a mock (`harness2.md`); **no paid refinement run yet** |

## Results with your keys (2026-11-02)

| Check | Result |
| --- | --- |
| Meta status and model list (free) | HTTP 200 in 44 ms; HTTP 200, 9 models offered, including `muse-spark-1.3`, `muse-wonder-1.0` and `muse-spark-1.3-contributor` (also 1.2, 1.1, image, voice and SAM) |
| Meta tool-call tests | All three steps passed for Spark 1.3 ($0.0020), Wonder 1.0 ($0.0064) and Spark 1.3 contributor ($0.00013) |
| Baseten model list (free) | HTTP 200, 21 models, including **`meta-models/muse-spark-open-1026`** and `meta-models/muse-spark-open` |
| Baseten tool-call test | All three steps passed for `muse-spark-open-1026` ($0.0027) |
| Baseten costs report (free) | HTTP 403 `PERMISSION_DENIED`: the hackathon key cannot read billing, so MROS's ledger is the only per-call record |
| Modal (free) | The token works (the workspace has one deployed app, `openresearch`, which MROS never touches). Live rates: CPU $0.0473/h list, $0.1419/h in a Sandbox, matching MROS's table. This month's metered cost: $0 |

Twelve calls in all, every one with usage reported and none failed or retried: about
$0.011 at published prices (Meta $0.0085, Baseten $0.0027). Neither provider reports a
per-call cost, so these figures are MROS's estimates; Meta's and Baseten's dashboards are
the bills. Both providers applied prompt caching on their own (about 500–640 cached tokens
on the second and third calls), reported reasoning tokens (4–130 per call), and settled at
roughly a third to a half of the gateway's reservation (Spark: $0.0011 against $0.0024).

## The integration strategy

The simplest arrangement that is compatible with all three providers and with Harness²:

1. **One adapter for both model APIs.** Meta and Baseten both serve OpenAI-compatible
   Chat Completions at `/v1/chat/completions`, with Bearer keys, `/v1/models`,
   server-sent-event streaming, tool calls and the OpenAI error envelope. MROS uses
   one client for both and records the differences (below) as data.
2. **Every model call goes through the MROS gateway.** A job gets a token for one role
   (executor, improver, judge) under one approval, never a provider key. The gateway
   checks the role's models, reserves the worst-case cost against the approval's
   ceiling, adds the key from the Keychain, streams the answer back and meters it.
   Harness²'s own cost figure is not used: OpenCode reports $0 for custom providers.
3. **OpenCode points at the gateway.** The executor and improver use OpenCode's
   `@ai-sdk/openai-compatible` adapter with the gateway as its base URL and the role's
   token as its key. Meta recommends its Responses adapter for reasoning carried across
   turns; the gateway meters Chat Completions only for now, so that is deferred.
4. **Model-backed workers can reach only the gateway** (see [Worker network](#worker-network)).
5. **Modal is a compute backend, not a model-credit pool.** Experiments run through an
   MROS-owned launcher in a Modal Sandbox, each run under its own approval.

Muse Wonder is selectable for any role; Meta describes it as the choice for complex,
long-running work, at about 3–5× Spark's price. Muse Spark 1.3 is the default.

## What the providers offer

Checked against official pages on 2026-11-02.

**Meta Model API** ([docs](https://dev.meta.ai/docs/), [pricing](https://dev.meta.ai/docs/pricing-rate-limits), [API reference](https://dev.meta.ai/docs/api-reference))

- `https://api.meta.ai/v1`, `Authorization: Bearer $MODEL_API_KEY` (MROS stores it under that name).
- Endpoints: `/chat/completions`, `/responses`, `/messages`, `GET /models`, and `GET /status` without authentication.
- Chat Completions rejects `n > 1` and `logprobs` (HTTP 400). Streaming reports usage only in the last chunk and only with `stream_options.include_usage`. Non-streaming requests have a server time limit (HTTP 504); streaming is exempt.
- No billing, usage or credit-balance endpoint.

| Model | Input | Cached input | Output (per 1M tokens) | Note |
| --- | --- | --- | --- | --- |
| `muse-spark-1.3` | $1.25 | $0.15 | $4.25 | 3,000 RPM, 4M TPM per team |
| `muse-wonder-1.0` | $4.00 | $0.20 | $20.00 | no contributor mode on pay-as-you-go |
| `muse-spark-1.3-contributor` | $0.10 | $0.002 | $0.20 | Meta may train on your prompts and completions; 150 RPM. MROS requires an explicit opt-in |

**Baseten Model APIs** ([overview](https://docs.baseten.co/inference/model-apis/overview), [pricing and limits](https://docs.baseten.co/inference/model-apis/pricing-and-limits), [model page](https://www.baseten.co/library/muse-spark-open/), [management API](https://docs.baseten.co/reference/management-api/overview))

- `https://inference.baseten.co/v1`, `Authorization: Bearer $BASETEN_API_KEY`, `GET /v1/models`.
- Hackathon model `meta-models/muse-spark-open-1026` at $1.25 / $0.15 / $4.25. Baseten's catalog names the model `meta-models/muse-spark-open`; participants report that the promotional key is scoped to exactly the `-1026` ID. MROS's connection check compares the ID with the key's live model list.
- Tool calling is supported. Structured outputs and JSON mode are not, for this model only. `n > 1` returns 400; `logprobs` are ignored. A streamed request can fail without a new HTTP status.
- Usage and pre-credit daily costs: `GET https://api.baseten.co/v1/model_apis/usage` and `/v1/billing/model_apis`. A restricted key may get 403; the check records whatever happens. No remaining-credit balance.

**Modal** ([pricing](https://modal.com/pricing), [billing CLI](https://modal.com/docs/reference/cli/billing))

- `modal app list` checks the token; `modal billing rates`, `summary` and `report` give rates and pre-credit costs (client 1.6.2 is installed with Homebrew). No remaining-credit balance.
- Sandboxes bill CPU at $0.00003942 per core-second and memory at $0.00000667 per GiB-second (3× list, non-preemptible); GPUs at list, from T4 $0.000164/s to B200 $0.001736/s.
- This Mac has a `~/.modal.toml`. MROS never reads it: the client gets the token from the Keychain and a config path of MROS's own.

## How keys are stored

- One generic-password item in the login Keychain: service `com.metoyer.mros`, account
  `secrets:<hash of the data directory>`, holding every value. The store keeps only
  names. The API never returns a value, not even a masked one.
- **After every rebuild, macOS asks once** to let the new build use the item (choose
  Always Allow). Verified with a throwaway item: a rebuilt binary reading with dialogs
  disabled was refused (-25293), and deleting was refused as not the owner (-25244).
  So MROS reads the Keychain at startup (the dialog appears at launch, not mid-chat),
  never deletes its item, and remembers a refusal until you retry from the Environment page.
- Values in a milestone-1 store are moved once, read back, blanked, and the database is
  rebuilt so they survive in neither freed pages nor the WAL. Your store held no values,
  so nothing was moved; the path is tested on synthetic stores.
- A test-only file store exists for debug builds; a release build refuses it.

## Who can do what

The API token is a file any process running as you can read, including the agents
MROS starts. Actions that cost money, decide where a key is sent, or give a secret to a
job also need the **presence secret**: random per start, held only in memory, and given
only to the MROS window. `mros up` does not print it in release builds (an agent could
start `mros up` itself), so approvals and secrets are handled in the desktop app.

| Action | API token alone | Needs presence |
| --- | --- | --- |
| Read providers, ledger, approvals; run free checks; request an approval; revoke (stop spending) | yes | |
| Approve or retrieve a gateway token | | yes |
| Store or remove a key or variable; change a provider endpoint | | yes |
| Attach variables to an experiment or an agent harness | | yes |

The store is a file too, and an agent can edit it directly. So the API check alone would
not be enough:

- **Signatures.** Approval decisions, experiment variable lists, agent assignments and
  endpoint overrides are signed with a key held only in the Keychain item. A record
  changed in the database fails verification: an approval flipped to approved or given
  a higher ceiling is refused, a variable list stops the run, and an endpoint is refused
  outright, so no key is sent there.
- **Grants live in memory.** The gateway accepts only tokens this MROS process issued,
  so a grant row inserted into the database grants nothing. Every grant ends when MROS stops.
- **Revocations and uses are recorded in the Keychain item.** A database edit cannot
  undo a revocation, and a used approval set back to `approved` cannot run again; if
  recording the use fails, the action does not start.
- **A spend floor in memory.** Deleting ledger rows does not free budget while MROS runs.
- **One MROS per data directory.** A second app or `mros up` on the same store exits.

The end-to-end test `editing_the_store_directly_grants_nothing` performs each of these
attacks against a running server.

**Not covered.** An agent can still delete ledger rows before an MROS restart (the floor
is lost), delete or corrupt records (denial of service), drive the GUI if its process has
macOS Accessibility permission, and edit project code that an experiment holding a secret
runs. Run agents without Accessibility permission, and keep secrets off experiments whose
code agents edit. Sandboxing runs and agents remains on the audit's list.

## Approvals and the gateway

- Kinds: `compat-test`, `model-grant` (a budgeted token for manual use), `modal-run`,
  `harness2-measure`, `judge-canary`, `improvement-run` (one run of an improvement request; it
  replaced `harness2-model-run`), `harness-adoption`, `harness-rollback` and `agent-turn`. Each names
  its exact subject (hashed canonically), is used once,
  expires after a day if not decided, and can be revoked at any time.
- **Checked live before a paid run uses its approval:** a refinement run from an improvement
  request, a measured rollout and the judge-poisoning canary each run the free check again,
  waiting at most 10 seconds for each answer, for every provider they will call. If one fails,
  nothing starts and the approval is not used; the refusal says why (no answer, an HTTP error,
  a missing key or model), and the result is kept like any check's. Added after the canary's
  first live attempt started against an API this Mac could not reach (2026-11-03).
- Before forwarding, the gateway reserves `estimated input × input price + capped output
  × output price`, estimating about 3 characters per token, and refuses (HTTP 402) if
  spent plus in-flight reservations would pass the ceiling. Reasoning tokens count as output.
- Each call is settled from the provider's reported usage. A refused request is charged
  nothing. A call whose usage never arrives (a broken stream, an MROS crash mid-call) is
  charged its full reservation, never zero.
- The ledger keeps per call: role, model, status, HTTP status, error type, tokens
  (prompt, cached, completion, reasoning), reserved, estimated and (if reported) actual
  cost, the attempt number (a repeated identical body counts as a retry) and timing.
  It never keeps a prompt, a completion or a header; the tests check the database bytes.
- Limits: the ceiling can be exceeded only if a provider counts more input tokens than
  the 3-characters-per-token estimate. Neither Meta nor Baseten reports a per-call cost,
  so "provider cost" shows as not reported.

## Worker network

Verified on the Colima worker on 2026-11-02:

- Lima maps `192.168.5.2` to the Mac's loopback, so the VM and any container on the
  default bridge can reach services bound to 127.0.0.1. The MROS API refuses them
  (HTTP 403, foreign Host), and the demo containers use `--network none`.
- A model-backed worker runs on a per-job `--internal` network. Its only way out is a
  relay container (`workers/harness2/relay.py`), the sole member also on the bridge,
  which forwards to one address: the MROS gateway.

From inside the worker (`a_model_backed_worker_reaches_the_gateway_and_nothing_else`):

| Probe | Result |
| --- | --- |
| `gateway:8080/healthz` | reached: `ok` |
| Chat completion through the gateway | reached: `hello`, metered as role `executor` |
| DNS `example.com`, `huggingface.co` | Temporary failure in name resolution |
| `1.1.1.1:443` | Network is unreachable |
| The Mac's MROS API (port 4801) | Network is unreachable |

## Modal runs

An experiment with backend `modal` and `config.modal` (`cpu`, `memoryMiB`, `gpu`,
`timeoutSeconds`, `python`, `pip`, `network` blocked by default) runs `modal run` on
MROS's launcher, which uploads a copy of the project into a Modal Sandbox and runs the
command there. The run needs an approval for exactly that experiment, command and
spec; the ceiling is the Sandbox rates times the timeout (0.25 CPU, 512 MiB, 60 s rounds
up to a cent; one H100 with 8 cores and 32 GiB for an hour is about $5.85). MROS stops
the run at the timeout plus 15 minutes for the image build. Tested without contacting
Modal: the gate, the upload, the spec and the launcher's dry run.

## Model-backed Harness²

Configured on the Harness Evolution page, separately from the deterministic demo:
executor, improver and judge (provider, model, reasoning effort), benchmark, improvement
and held-out task counts, recursion mode and budget `k`, spending limit, and the
contributor opt-in. Held-out tasks are required: an improvement is reported only after
the baseline and the adopted harness are both evaluated on tasks the improver never saw.

- Benchmarks: JobBench is supported, because its judge takes an OpenAI-compatible base URL.
  LAB (the judge picks its provider from the model name) and WorkBuddy (Docker and Vertex)
  are not yet.
- The estimate follows Harness²'s schedule:
  - per improvement task, k base rollouts;
  - per mode, 3k more rollouts, 3k improver sessions, a reflection, and a selector session
    when k > 1;
  - on the held-out tasks, the base harness and each adopted harness, repeated as set;
  - judging, one call per rubric of each task.

  Applying the measured rollout replaces the executor's and judge's token counts. The
  improver's stay assumed (about $0.20 per session); the first live refinement run measured
  about $0.31 per session.

  With the measured numbers, the smallest run comes to about **$2.52 expected**. That run
  is 1 improvement and 1 held-out task, k=1, Spark 1.3, seed 42. The split is:
  - **improving on** `sociology_teachers_postsecondary/task1`;
  - **holding out** `secretaries_and_administrative_assistants_except_legal_medical_and_executive/task1`.

  The expected cost splits as:

  | Role | Expected |
  | --- | --- |
  | Executor | $0.72 |
  | Held-out executor | $0.36 |
  | Improver | $1.01 (a guess) |
  | Judge | $0.44 |

  The tasks differ in size from the measured one, so these are estimates.
- **Shares:** four gateway tokens (executor, improver, held-out executor, judge), each
  stopped at its share of the spending limit, in proportion to the estimate.
- **Starting it:** a run starts only from an improvement request, under an approved
  `improvement-run` approval naming it, with every precondition met (see `harness2.md` and
  `docs/HARNESS-REGISTRY.md` § H4).

## Not verified yet

- Any Modal run (each needs your approval).
- The improver's cost per session in the estimate (assumed; one live run measured about $0.31).
- A paid refinement run (needs your approval).

# Milestone 2 audit: providers, secrets and spending

Scope: MROS 0.2.0 on branch `feature/providers`, on top of the milestone 1.1 audit
(`milestone-1-audit.md`). Details and sources are in `docs/integrations/providers.md`.
Test totals: **39 unit, 17 end-to-end, 4 opt-in (Colima), 6 UI, all passing**. Your keys
are in the Keychain; the paid tool-call tests spent about $0.011 in total.

## 1. Proven to work

| Area | Behavior | Evidence |
| --- | --- | --- |
| Secret storage (S2, E2 from the baseline) | Values live in the login Keychain (one item per data directory) and never in the store. The API returns names only, not even masks | `secrets_are_write_only_scoped_to_declaring_experiments_and_redacted`; unit tests in `secrets.rs` |
| Keychain behavior after a rebuild | A rebuilt binary cannot read silently (-25293 with dialogs disabled) or delete (-25244). MROS asks once at launch, never deletes, and remembers a refusal | throwaway probe item, created and removed 2026-11-02 |
| Migration | A milestone-1 store's plaintext values move to the secret store, are read back, then blanked. The rebuilt database and WAL no longer contain them, and old experiments keep their variables as an explicit list | `a_milestone_one_store_is_migrated_scrubbed_and_keeps_its_variables_explicitly`, `migrated_env_values_leave_neither_the_database_nor_its_log` |
| Your store | 0.2.0 on a snapshot kept all records (2 projects, 2 chats, 11 messages, 4 experiments, 1 run) and added the three tables. It held no secret values, so nothing moved and no Keychain item was created | snapshot check, 2026-11-02 (snapshot deleted) |
| Scoping | A run gets only its experiment's declared variables, and a missing one stops it before it starts. Agent CLIs get none unless assigned | same e2e test |
| Presence | Approving, revealing a gateway token, storing or removing secrets, changing an endpoint, and attaching secrets to jobs all refuse the file token alone (403) | `secrets_endpoints_and_spending_need_presence_not_just_the_token` |
| Approvals | Single-use, bound to a canonical subject hash, expiring, revocable; agents can request but not approve | same test; `approvals_are_single_use_and_bound_to_their_subject` |
| Direct edits of the store | Signed approvals, variable lists, assignments and endpoints; memory-only grants; revocations and uses kept in the Keychain item; an in-memory spend floor; one MROS per data directory. Forging, raising, redirecting, un-revoking, replaying a used approval, freeing budget and a second instance all fail | `editing_the_store_directly_grants_nothing`; `signatures_bind_every_field_and_fail_closed` |
| Gateway | The key is added by the gateway and never reaches the job, and the grant token never reaches the provider. Output is capped and stream usage is requested. Out-of-grant models, rejected parameters and over-ceiling calls are refused for free and recorded. A broken stream is charged its full reservation. Revocation is immediate. The database holds neither prompt text nor the key | `the_gateway_meters_caps_and_stops_spending_and_never_records_prompts` |
| Compatibility test | Runs only under an approved, unused approval for the same provider and model. Three metered calls (tool call, tool result, streamed tool call) | `the_paid_compatibility_test_runs_only_under_its_own_approval` |
| Worker network | A model worker reaches the gateway and nothing else: no DNS, no internet, no Mac loopback, no Hugging Face | `a_model_backed_worker_reaches_the_gateway_and_nothing_else` (opt-in, Colima) |
| Modal gating | Refused without an approval. The project is uploaded, not imported; the launcher's plan has network blocked and the requested limits. Unsupported backends (ssh, hf-jobs, runpod) now refuse instead of running locally | `modal_runs_need_their_approval_and_never_run_the_experiment_here` |
| Model-backed config | Held-out tasks and contributor opt-in are required. Improvement and held-out tasks come from the 8 self-contained ones, split by seed and named in the approval. Nothing starts without an approved approval and every precondition met; the demo is unchanged | `model_backed_harness2_is_configured_separately_and_starts_only_under_its_approval` |
| Refinement run | The sweep, held-out rollouts and judging each run in containers of their own, and each role has its own token. The improver could not see the held-out task or open a rubric. No rubric text or held-out instructions reached the sweep's agents. The adopted harness reached only the adopted held-out arm, and judging used neutral labels | `a_refinement_run_adapts_on_one_task_and_compares_on_one_it_never_saw` (opt-in, Colima) |
| UI | Providers & Spending, the Environment page and the model-backed configuration, driven in the browser against a scratch instance and a mock provider: check, request, approve, run, ledger | 2026-11-02 |
| Model-backed worker | Image built with Harness²'s own JobBench setup (OpenCode `23fb5e05` patched, Bun 1.3.11, job-bench-eval `fa03a17f`, 65 tasks at revision `d43a6657`). `harness2-check` passes offline. The pinned OpenCode completes a turn from the worker through the relay and gateway, sending only parameters both providers accept | `the_pinned_opencode_completes_a_turn_through_the_gateway_from_the_worker` (opt-in, Colima) |
| Rubrics withheld from the agent | The image moves rubrics, task cards and search files to `/opt/mros/withheld`. The rollout container masks it, and judging runs in a fresh container after the rollout's is gone. A probe that gets past OpenCode's command check still finds nothing, and a planted link is removed before judging. The rollout refuses to start, before any model call, unless the material is withheld; no other copy is readable in the image | measured-rollout test (contamination probes), and direct container checks (image search, refusal without the mount and on an image with the material restored) |
| Measured rollout | Harness²'s JobBench adapter runs one base-harness rollout and its judging in the worker. The executor and the judge get separate gateway tokens under one approval. Judging is capped so 8 parallel calls fit the ceiling. Results go into the estimate | `a_measured_rollout_runs_jobbench_in_the_worker_and_is_metered_per_role` (opt-in, mock provider) |
| Real providers | Meta: status and model list HTTP 200; tool calls, tool results and streamed tool calls with usage passed for Spark 1.3, Wonder 1.0 and Spark 1.3 contributor. Baseten: the key offers `meta-models/muse-spark-open-1026` and its tool-call test passed; its billing report refuses the key (403). Modal: token, live rates and month summary read. 12 calls, all with usage, about $0.011 | your approvals in the MROS window, 2026-11-02 |

## 2. Not yet verified

| Item | Why |
| --- | --- |
| Modal runs | Paid; each needs your approval |
| A paid refinement run | Built and verified against a mock provider only. The improver's cost is unmeasured; the first run needs your approval |
| The estimate's token counts | Assumptions until a measured rollout |
| The Keychain dialog after installing 0.2.0 | Seen on your Mac only when 0.2.0 first stores a secret and is later rebuilt |

## 3. Implemented vs planned (baseline items)

| Baseline | Status |
| --- | --- |
| S2 every secret to every subprocess | **Fixed**: declared per experiment, assigned per harness |
| E2 plaintext, not in Keychain | **Fixed** |
| E4 secrets in logs | Fixed at the API boundary (now also live gateway tokens). A raw `output.log` still holds what a job printed |
| S1 no sandbox for runs and agents | **Planned** for local runs and agents. Model-backed workers and Modal Sandboxes are isolated. Until it lands, an agent can still: delete ledger rows before an MROS restart, delete or corrupt records, drive the GUI if its process has Accessibility permission, and edit code that a secret-holding experiment runs |
| S4 agents edit the checkout | **Planned.** A secret given to an experiment is visible to its code, which an agent can edit |
| Approval gates for spend | **Implemented** for model calls and Modal |
| Budgets and timeouts | **Implemented** for gateway calls (ceilings) and Modal (wall-clock). Local runs still have none |

## 4. Before the first paid experiment

1. ~~You store keys in the MROS window; the free checks pass.~~ Done.
2. ~~You approve the tool-call tests; they pass.~~ Done: four models.
3. ~~The model-backed worker image is built and its OpenCode talks to the gateway.~~ Done.
4. One measured rollout replaces the assumed token counts (built; waiting for your approval).
5. You approve the experiment with its ceiling.

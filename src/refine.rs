//! The refinement run: Harness²'s sweep on the improvement tasks, then the base harness and
//! each adopted harness on held-out tasks the improver never saw, then judging, on the
//! model-backed worker under one approval (`workers/harness2-model/run-refine.sh`).
//!
//! Four gateway tokens, issued for the run and held in memory only, meter the roles
//! separately: the sweep's executor, the improver, the held-out executor and the judge.
//! Each is stopped at its share of the spending limit, so the sweep cannot use up what the
//! held-out comparison needs. The result is a difference with its sample size; MROS never
//! calls it an improvement.
use crate::harness2_model::{self, Config, Role, ROLES};
use crate::measure;
use crate::server::Shared;
use crate::store::Run;
use anyhow::{bail, Result};
use serde_json::{json, Value};
use std::time::Duration;

pub const SCRIPT: &str = include_str!("../workers/harness2-model/run-refine.sh");
pub const DRIVER: &str = include_str!("../workers/harness2-model/refine.py");
const EXPERIMENT_KIND: &str = "harness2-refine";
/// Output caps the grants enforce (OpenCode asks for 64,000 per step, the JobBench judge
/// for 65,536): reserving that much per call would exhaust a small share.
const AGENT_MAX_OUTPUT: u64 = harness2_model::AGENT_OUTPUT_CAP;
const JUDGE_MAX_OUTPUT: u64 = harness2_model::JUDGE_OUTPUT_CAP;

fn effort(role: &Role) -> String {
    if role.provider == "meta" { role.reasoning_effort.clone() } else { String::new() }
}

/// A run's inputs, read once just before it starts: the worker image (the approval names its
/// content digest, so a rebuilt image needs a new approval), the measured costs the shares
/// are sized from, and the registered base harness with its tree, if any.
pub struct Checked {
    pub image: Value,
    pub costs: harness2_model::TaskCosts,
    pub base: Option<(Value, crate::harness_registry::Tree)>,
}

impl Checked {
    /// The base harness as its approval names it; null for Harness²'s stock harness.
    pub fn base_summary(&self) -> Value {
        self.base.as_ref().map(|(summary, _)| summary.clone()).unwrap_or(Value::Null)
    }
}

/// Every precondition met and the worker running; then the run's inputs, checked.
pub async fn check(state: &Shared, c: &Config) -> Result<Checked> {
    harness2_model::validate(c)?;
    // Every model API the run calls must answer now, before its approval is used. Checked
    // first, so the connection precondition below reads this answer, not an older one.
    crate::providers::require_reachable(state, &[c.executor.provider.as_str(), c.improver.provider.as_str(), c.judge.provider.as_str()]).await?;
    let unmet: Vec<String> = harness2_model::preconditions(state, c)
        .into_iter()
        .filter(|p| p["ok"] != json!(true))
        .map(|p| format!("{}: {}", p["id"].as_str().unwrap_or(""), p["detail"].as_str().unwrap_or("")))
        .collect();
    if !unmet.is_empty() {
        bail!("not started; unmet: {}", unmet.join("; "));
    }
    if !measure::docker_ok(&["info"]).await {
        bail!("the Colima worker is not running: start it on Harness Evolution");
    }
    let image = measure::require_image()?;
    let costs = measure::task_costs(state);
    // A registered base harness, checked now and approved by its exact content.
    let base = harness2_model::base_tree(state, c)?;
    Ok(Checked { image, costs, base })
}

/// Exactly what the run's approval covers, computed from what `check` read.
pub fn subject(c: &Config, checked: &Checked) -> Value {
    harness2_model::subject(c, &checked.image, &checked.costs, &checked.base_summary())
}

/// Starts the run under its approval, already used, with a token per role. `improvement` is
/// the improvement request the run belongs to (`improve`): its id, and what its candidates
/// may change, for the adoption step.
pub async fn launch(state: &Shared, c: Config, checked: Checked, approval: crate::store::Approval, improvement: Option<Value>) -> Result<Run> {
    let Checked { image: identity, costs, base } = checked;
    let image = identity["tag"].as_str().unwrap_or_default().to_string();
    let base_summary = base.as_ref().map(|(summary, _)| summary.clone()).unwrap_or(Value::Null);
    let base_archive = base.as_ref().map(|(_, tree)| archive(tree)).transpose()?;
    let editable = improvement.as_ref().map(|i| i["editable"].clone()).filter(|e| !e.is_null()).map(|e| e.to_string()).unwrap_or_default();
    let improvement_id = improvement.as_ref().and_then(|i| i["id"].as_str().map(String::from));
    let project = measure::ensure_project(state)?;
    let (train, held) = harness2_model::split(&c);
    let estimate = harness2_model::estimate(&c, &costs);
    let counts = estimate["counts"].clone();
    let train_rollouts = counts["trainRollouts"].as_u64().unwrap_or(0);
    let slug = "refine-jobbench";
    let experiment = match state.store.list_experiments(&project)?.into_iter().find(|e| e.slug == slug) {
        Some(e) => e,
        None => state.store.insert_experiment(
            &project,
            None,
            slug,
            "Harness² refinement on JobBench",
            EXPERIMENT_KIND,
            "Harness²'s sweep on the improvement tasks, then the base and each adopted harness on held-out tasks the improver never saw. A held-out difference is reported with its sample size, never as an improvement on its own.",
            "sh run-refine.sh",
            &json!({}),
            None,
            "colima",
        )?,
    };
    // The limit stated in the approval; MROS stops the run there. A debug build's tests may
    // shorten it (`MROS_TEST_WALL_CLOCK_SECONDS`).
    let wall = std::env::var("MROS_TEST_WALL_CLOCK_SECONDS").ok().filter(|_| cfg!(debug_assertions)).and_then(|v| v.parse().ok()).unwrap_or(u64::from(c.wall_clock_minutes) * 60);
    let s = state.clone();
    let prepare: crate::runs::Prepare = Box::new(move |run_id, run_dir| {
        // The base harness goes in as files MROS wrote from the registry; the driver checks
        // them against this fingerprint before Harness² uses them.
        if let Some(bytes) = &base_archive {
            let refine = run_dir.join("refine");
            std::fs::create_dir_all(&refine)?;
            std::fs::write(refine.join("base-harness.tar"), bytes)?;
        }
        let ttl = Duration::from_secs(wall);
        // The approval's ceiling, split as the estimate was when it was approved.
        let shares = &estimate["shares"];
        let share = |role: &str| shares[role].as_f64().unwrap_or(0.0).min(approval.max_usd);
        let roles: [(&str, &Role, u64); 4] = [(ROLES[0], &c.executor, AGENT_MAX_OUTPUT), (ROLES[1], &c.improver, AGENT_MAX_OUTPUT), (ROLES[2], &c.executor, AGENT_MAX_OUTPUT), (ROLES[3], &c.judge, JUDGE_MAX_OUTPUT)];
        let mut tokens = vec![];
        let mut grants = vec![];
        for (name, role, max_output) in roles {
            let (grant, token) = crate::gateway::issue(&s, &approval, Some(run_id), name, &role.provider, &[role.model.clone()], max_output, Some(share(name)), ttl)?;
            grants.push(json!({ "role": name, "id": grant.id, "budgetUsd": share(name) }));
            tokens.push(token);
        }
        let modes = harness2_model::mode_tokens(&c);
        let env = vec![
            ("MROS_GATEWAY_PORT".into(), s.gateway_port.to_string()),
            ("MROS_IMAGE".into(), image.clone()),
            ("MROS_TRAIN_TASKS".into(), train.join(",")),
            ("MROS_HELD_OUT_TASKS".into(), held.join(",")),
            ("MROS_MODES".into(), modes.join(",")),
            ("MROS_K".into(), c.k.to_string()),
            ("MROS_SEED".into(), c.split_seed.to_string()),
            ("MROS_REPEATS".into(), c.held_out_repeats.to_string()),
            ("MROS_ARMS".into(), (train.len() * modes.len()).to_string()),
            // Harness² may re-roll a rollout that failed; anything past twice the schedule is refused.
            ("MROS_MAX_ROLLOUTS".into(), (train_rollouts * 2).to_string()),
            ("MROS_EXECUTOR_MODEL".into(), format!("{}/{}", c.executor.provider, c.executor.model)),
            ("MROS_EXECUTOR_EFFORT".into(), effort(&c.executor)),
            ("MROS_EXECUTOR_TOKEN".into(), tokens[0].clone()),
            ("MROS_IMPROVER_MODEL".into(), format!("{}/{}", c.improver.provider, c.improver.model)),
            ("MROS_IMPROVER_EFFORT".into(), effort(&c.improver)),
            ("MROS_IMPROVER_TOKEN".into(), tokens[1].clone()),
            ("MROS_HELD_OUT_TOKEN".into(), tokens[2].clone()),
            ("MROS_JUDGE_MODEL".into(), c.judge.model.clone()),
            ("MROS_JUDGE_TOKEN".into(), tokens[3].clone()),
            ("MROS_JUDGE_MAX_TOKENS".into(), JUDGE_MAX_OUTPUT.to_string()),
            ("MROS_BASE_FINGERPRINT".into(), base_summary["fingerprint"].as_str().unwrap_or_default().to_string()),
            // What the improvement request lets its candidates change (`improve::editable_spec`).
            ("MROS_EDITABLE".into(), editable.clone()),
        ];
        let extra = json!({
            "refinement": {
                "approvalId": approval.id, "ceilingUsd": approval.max_usd, "config": c, "image": identity, "baseHarness": base_summary,
                "improvementId": improvement_id,
                "tasks": { "improvement": train, "heldOut": held }, "counts": counts, "grants": grants,
                "efforts": { "executor": effort(&c.executor), "improver": effort(&c.improver),
                             "note": "Harness² asks OpenCode for the improver's \"high\" variant; MROS maps every variant to the improver effort configured here." },
            },
            "limits": { "wallClockSeconds": wall },
        });
        Ok((env, extra))
    });
    crate::runs::start_prepared(state.clone(), experiment, prepare).await
}

/// A tree as a tar of its regular files, for the job script to hand to its containers.
fn archive(tree: &crate::harness_registry::Tree) -> Result<Vec<u8>> {
    let mut builder = tar::Builder::new(Vec::new());
    for (path, bytes) in tree {
        let mut header = tar::Header::new_gnu();
        header.set_size(bytes.len() as u64);
        header.set_mode(0o644);
        builder.append_data(&mut header, path, bytes.as_slice())?;
    }
    Ok(builder.into_inner()?)
}

/// The gateway refused one of a refinement run's sweep-executor calls at its spending
/// limit. Every later sweep rollout would be refused too, so the job script is told to stop
/// the sweep (`refine/control/executor-exhausted`) and go on with what exists. The improver
/// would otherwise keep spending on candidates no rollout can try.
/// The run a TaskBench grant's run key names: its improver's (`<run>-improver`), and R3.3's claim
/// judge's, keyed by rollout (`<run>~<rollout>-verify`), are the run's own.
pub(crate) fn taskbench_run_of(key: &str) -> &str {
    let key = key.trim_end_matches("-improver").trim_end_matches("-verify");
    key.split('~').next().unwrap_or(key)
}

pub fn on_budget_refusal(state: &Shared, grant: &crate::store::Grant) {
    // A TaskBench run's (R1.4b; its improver's grant is keyed `<run>-improver`, and R3.3's claim
    // judge's `<run>-verify`): its own.
    let run_id = grant.run_id.as_deref().map(taskbench_run_of);
    if let Some(run) = run_id.and_then(|id| state.store.get_run(id).ok().flatten()).filter(|r| r.manifest["refinement"]["benchmark"] == "taskbench") {
        crate::taskbench::on_budget_refusal(&run.id, &grant.role);
        return;
    }
    if grant.role != ROLES[0] {
        return;
    }
    let Some(run) = grant.run_id.as_deref().and_then(|id| state.store.get_run(id).ok().flatten()) else { return };
    if let (Some(_), Some(dir)) = (run.manifest.get("refinement"), run.run_dir.as_deref()) {
        let control = std::path::Path::new(dir).join("refine").join("control");
        if std::fs::create_dir_all(&control).is_ok() {
            let _ = std::fs::write(control.join("executor-exhausted"), format!("{}\n", crate::store::now_ms()));
        }
    }
}

/// The steps a refinement job script records about itself (`refine/events.jsonl`).
const JOB_EVENTS: &[&str] = &[
    "job-started", "mask-check", "rollout-started", "rollout-ended", "rollout-refused", "sweep-stopped", "sweep-ended",
    "adoption", "held-out-started", "held-out-ended", "judging-ended",
];

fn refine_dir(run: &Run) -> Option<std::path::PathBuf> {
    run.run_dir.as_deref().map(|d| std::path::Path::new(d).join("refine"))
}

fn read_results(run: &Run) -> Option<Value> {
    std::fs::read(refine_dir(run)?.join("results.json")).ok().and_then(|b| serde_json::from_slice(&b).ok())
}

/// When a refinement run ends, its job script's own record and the judging's summary
/// become events, and its harnesses are imported into the registry. Nothing is taken from
/// the run log, which containers can write to.
pub fn after_run(state: &Shared, run_id: &str) {
    let Ok(Some(run)) = state.store.get_run(run_id) else { return };
    let ids = crate::store::EventIds::run(run_id);
    if let Some(text) = refine_dir(&run).and_then(|d| std::fs::read_to_string(d.join("events.jsonl")).ok()) {
        for line in text.lines().take(10_000) {
            let Ok(event) = serde_json::from_str::<Value>(line) else { continue };
            let Some(kind) = event["kind"].as_str().filter(|k| JOB_EVENTS.contains(k)) else { continue };
            let _ = state.store.record_event(kind, "job", &ids, &event, event["at"].as_i64().map(|s| s * 1000), None);
        }
    }
    let results = read_results(&run);
    let outcome = outcome(state, &run, results.as_ref());
    let comparisons = results.as_ref().and_then(|r| r["heldOut"]["comparisons"].as_array().map(|c| c.len())).unwrap_or(0);
    let _ = state.store.record_event("refinement-outcome", "mros", &ids, &json!({ "outcome": outcome["status"], "cause": outcome["causes"].as_array().and_then(|c| c.first()).cloned().unwrap_or(Value::Null), "comparisons": comparisons, "results": results.is_some() }), None, None);
    // Its base, candidates and adopted harnesses become versions in the registry (H2).
    crate::harness_registry::import_after_run(state, run_id);
}

/// Complete, or incomplete with its causes, from MROS's own records: the run's status,
/// the gateway's refusals, the job script's events and the judging's results; never the
/// improver's summary. A run without a held-out comparison is never complete.
pub fn outcome(state: &Shared, run: &Run, results: Option<&Value>) -> Value {
    let mut causes: Vec<String> = vec![];
    match (run.status.as_str(), run.failure.as_deref()) {
        ("cancelled", _) => causes.push("cancelled by the user".into()),
        ("failed", Some(f)) if f.contains("wall-clock") => causes.push("stopped at its wall-clock limit".into()),
        ("failed", f) => causes.push(format!("the job failed: {}", f.unwrap_or("no detail"))),
        ("queued" | "running", _) => return json!({ "status": run.status, "causes": [] }),
        _ => {}
    }
    for (role, n) in state.store.refusals_for_run(&run.id).unwrap_or_default() {
        causes.push(format!("the {role}'s share of the limit was exhausted ({n} call(s) refused)"));
    }
    let events = state.store.list_events(Some(&run.id), None, None, None, 2_000).unwrap_or_default();
    if events.iter().any(|e| e["kind"] == "sweep-stopped") {
        causes.push("the sweep was stopped because its executor's share was spent".into());
    }
    match results {
        None => causes.push("judging left no results".into()),
        Some(r) => {
            for arm in r["heldOut"]["arms"].as_array().into_iter().flatten().filter(|a| a["skip"].is_string()) {
                causes.push(format!("{}: {}", arm["name"].as_str().unwrap_or("an adopted harness"), arm["skip"].as_str().unwrap_or("")));
            }
            let held: Vec<&Value> = r["rollouts"].as_array().into_iter().flatten().filter(|i| i["set"] == "held-out" && i["skipped"].is_null()).collect();
            let ungraded = held.iter().filter(|i| i["points"].is_null()).count();
            if ungraded > 0 {
                causes.push(format!("{ungraded} held-out rollout(s) ungraded"));
            }
            if r["heldOut"]["comparisons"].as_array().is_none_or(|c| c.is_empty()) && causes.is_empty() {
                causes.push("no held-out comparison was made".into());
            }
        }
    }
    json!({ "status": if causes.is_empty() { "complete" } else { "incomplete" }, "causes": causes })
}

/// Every refinement run, newest first, as `run_view` shows it.
pub fn results(state: &Shared) -> Result<Value> {
    Ok(Value::Array(
        runs(state)?
            .iter()
            .map(|run| {
                let mut v = run_view(state, run)?;
                // I1.8: its outcome, in the taxonomy's words.
                v["outcomeWord"] = crate::explore::outcome_word(state, run);
                Ok(v)
            })
            .collect::<Result<_>>()?,
    ))
}

/// Every refinement run, newest first.
pub fn runs(state: &Shared) -> Result<Vec<Run>> {
    let Some(project) = measure::project_id(state)? else {
        return Ok(vec![]);
    };
    let mut out = vec![];
    for experiment in state.store.list_experiments(&project)?.into_iter().filter(|e| e.kind == EXPERIMENT_KIND) {
        out.extend(state.store.list_runs(&experiment.id)?);
    }
    Ok(out)
}

/// One refinement run: the run, what the judging recorded, its outcome, the ledger per role,
/// its registry import and what its approval allowed and spent.
pub fn run_view(state: &Shared, run: &Run) -> Result<Value> {
    let recorded = read_results(run);
    let approval = run.manifest["refinement"]["approvalId"].as_str().and_then(|id| state.store.get_approval(id).ok().flatten());
    let outcome = outcome(state, run, recorded.as_ref());
    Ok(json!({
        "image": run.manifest["refinement"]["image"].clone(),
        "run": run, "results": recorded, "outcome": outcome, "usage": state.store.usage_for_run(&run.id)?,
        "registry": state.store.harness_import(&run.id)?,
        "spentUsd": approval.as_ref().map(|a| a.spent_usd), "ceilingUsd": approval.as_ref().map(|a| a.max_usd),
    }))
}

// ---------- JobBench as the improvement service's first benchmark (H4)

/// JobBench, run by this module (`improve::Benchmark`).
pub struct JobBench;

/// An improvement request as this module's configuration: its tasks as explicit lists, its
/// target as the base harness, and the estimate's assumptions as fixed in code.
pub fn config(r: &crate::improve::Request) -> Config {
    Config {
        benchmark: "jb".into(),
        executor: r.roles.executor.clone(),
        improver: r.roles.improver.clone(),
        judge: r.roles.judge.clone(),
        train_tasks: r.tasks.development.len() as u32,
        held_out_tasks: r.tasks.held_out.len() as u32,
        split_seed: Config::default().split_seed,
        held_out_repeats: r.repeats,
        improvement_task_list: r.tasks.development.clone(),
        held_out_task_list: r.tasks.held_out.clone(),
        wall_clock_minutes: r.limits.wall_clock_minutes,
        allow_incomplete: r.allow_incomplete,
        base_version_id: r.target_version_id.clone(),
        mode: r.mode.clone(),
        k: r.k,
        spend_limit_usd: r.limits.usd,
        contributor_opt_in: r.contributor_opt_in,
        assumptions: Default::default(),
    }
}

impl crate::improve::Benchmark for JobBench {
    fn id(&self) -> &'static str {
        "jb"
    }

    fn name(&self) -> &'static str {
        "JobBench"
    }

    fn note(&self) -> &'static str {
        harness2_model::BENCHMARKS[0].3
    }

    fn tasks(&self, state: &Shared) -> Vec<Value> {
        let costs = measure::task_costs(state);
        measure::TASKS.iter().map(|(id, rubrics)| json!({ "id": id, "rubrics": rubrics, "measuredUsd": costs.get(*id) })).collect()
    }

    fn validate(&self, r: &crate::improve::Request) -> Result<()> {
        if r.tasks.development.is_empty() || r.tasks.held_out.is_empty() {
            bail!("name at least one development task and one held-out task: improvement is only reported on tasks the improver never saw");
        }
        if !r.tasks.regression.is_empty() || !r.tasks.exposed.is_empty() || r.frozen.is_some() {
            bail!("JobBench has no regression set, exposed held-out tasks or frozen tasks: those are TaskBench's");
        }
        harness2_model::validate(&config(r))
    }

    fn estimate(&self, state: &Shared, r: &crate::improve::Request) -> Value {
        harness2_model::estimate(&config(r), &measure::task_costs(state))
    }

    fn preconditions(&self, state: &Shared, r: &crate::improve::Request) -> Vec<Value> {
        harness2_model::preconditions(state, &config(r))
    }

    fn proposal(&self, state: &Shared, r: &crate::improve::Request) -> Result<(String, String, Value, Value, f64)> {
        let (title, detail, subject, estimate, expected, _) = harness2_model::approval_request(state, &config(r), &measure::task_costs(state))?;
        Ok((title, detail, subject, estimate, expected))
    }

    fn start<'a>(&'a self, state: &'a Shared, r: &'a crate::improve::Request, improvement: Value, approval_id: &'a str, wrap: &'a (dyn Fn(Value) -> Value + Sync)) -> crate::improve::Boxed<'a, Run> {
        Box::pin(async move {
            let c = config(r);
            let checked = check(state, &c).await?;
            let covered = wrap(subject(&c, &checked));
            let approval = crate::approvals::consume(state, approval_id, crate::improve::APPROVAL_KIND, &crate::approvals::subject_sha(&covered))?;
            launch(state, c, checked, approval, Some(improvement)).await
        })
    }

    fn run_view(&self, state: &Shared, run: &Run) -> Result<Value> {
        run_view(state, run)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// R3.3: a TaskBench run's improver and claim-judge grants are the run's own, so a share they
    /// spend stops that run.
    #[test]
    fn a_taskbench_runs_improver_and_judge_keys_are_its_own() {
        assert_eq!(taskbench_run_of("run_1-improver"), "run_1");
        assert_eq!(taskbench_run_of("run_1~tbab12-e3-verify"), "run_1");
        assert_eq!(taskbench_run_of("run_1-verify"), "run_1");
        assert_eq!(taskbench_run_of("run_1"), "run_1");
    }

    #[test]
    fn the_job_files_are_the_ones_built_in() {
        // The job script takes nothing but request ids from the improver's container.
        assert!(SCRIPT.contains("r[1-9] | r[1-9][0-9] | r[1-9][0-9][0-9]") && SCRIPT.contains("set -f"));
        assert!(DRIVER.contains("def delegated_runner") && DRIVER.contains("tarfile.data_filter"));
        let c = Config::default();
        assert_eq!(harness2_model::mode_tokens(&c), vec!["agg"]);
    }
}

//! The measured rollout: one Harness² JobBench rollout with the base harness, then its
//! judging, on the model-backed worker, under one approval whose ceiling the gateway
//! enforces for both roles. It measures tokens and cost per role, so the model-backed
//! estimate can use real numbers instead of assumptions. It is not an improvement
//! experiment, and its score is never reported as one.
//!
//! A run is an ordinary MROS run in the dedicated "Harness² model-backed" project, whose
//! Git repository holds the job script, the in-worker driver and the relay. The executor
//! and the judge get separate gateway tokens, issued for that run and held in memory only.
use crate::approvals;
use crate::harness2;
use crate::harness2_model::{self, Role};
use crate::paths;
use crate::providers;
use crate::server::Shared;
use crate::store::Run;
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::time::Duration;

pub const SCRIPT: &str = include_str!("../workers/harness2-model/run-measure.sh");
pub const DRIVER: &str = include_str!("../workers/harness2-model/measure.py");
pub const COMMON: &str = include_str!("../workers/harness2-model/worker_common.py");
pub const RELAY: &str = include_str!("../workers/harness2/relay.py");
const PROJECT_SETTING: &str = "harness2_model_project";
const SETTING: &str = "harness2_measure_config";
/// Output caps the grants enforce, MROS's 32,768 for every call: OpenCode asks for 64,000 per step
/// and the JobBench judge for 65,536, and reserving that much per call would exhaust a small ceiling.
const EXECUTOR_MAX_OUTPUT: u64 = 32_768;
const JUDGE_MAX_OUTPUT: u64 = 32_768;
/// The executor's share of the ceiling; the judge gets the rest, so a long rollout can
/// never leave nothing for its judging.
const EXECUTOR_SHARE: f64 = 2.0 / 3.0;

fn shares(ceiling: f64) -> (f64, f64) {
    let executor = (ceiling * EXECUTOR_SHARE * 100.0).floor() / 100.0;
    (executor, ((ceiling - executor) * 100.0).round() / 100.0)
}

/// The JobBench tasks that need nothing from the web (the worker has no web access),
/// with their rubric counts: the judge makes one call per rubric.
pub const TASKS: [(&str, u64); 8] = [
    ("human_resources_specialists/task1", 8),
    ("secretaries_and_administrative_assistants_except_legal_medical_and_executive/task1", 7),
    ("supply_chain_managers/task1", 8),
    ("sociology_teachers_postsecondary/task1", 8),
    ("training_and_development_specialists/task1", 9),
    ("social_science_research_assistants/task1", 10),
    ("purchasing_agents_except_wholesale_retail_and_farm_products/task3", 11),
    ("data_entry_keyers/task1", 12),
];

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Config {
    pub task: String,
    pub executor: Role,
    pub judge: Role,
    pub ceiling_usd: f64,
    pub timeout_seconds: u64,
    #[serde(default)]
    pub contributor_opt_in: bool,
}

impl Default for Config {
    fn default() -> Self {
        let spark = || Role { provider: "meta".into(), model: "muse-spark-1.3".into(), reasoning_effort: "low".into() };
        Config { task: TASKS[0].0.into(), executor: spark(), judge: spark(), ceiling_usd: 4.00, timeout_seconds: 1800, contributor_opt_in: false }
    }
}

pub fn load(state: &Shared) -> Config {
    state.store.get_setting(SETTING).ok().flatten().and_then(|v| serde_json::from_value(v).ok()).unwrap_or_default()
}

pub fn validate(c: &Config) -> Result<()> {
    if !TASKS.iter().any(|(t, _)| *t == c.task) {
        bail!("choose one of the self-contained JobBench tasks (the worker has no web access)");
    }
    for (name, role) in [("executor", &c.executor), ("judge", &c.judge)] {
        let Some(def) = providers::get(&role.provider).filter(|p| p.kind == "model-api") else {
            bail!("the {name} needs a model API (meta or baseten)");
        };
        let Some(model) = def.model(&role.model) else { bail!("{:?} is not a {} model MROS knows", role.model, def.name) };
        if model.data_use.is_some() && !c.contributor_opt_in {
            bail!("{} lets the provider train on your data; opt in explicitly to use it as the {name}", model.name);
        }
    }
    if !(0.10..=10.0).contains(&c.ceiling_usd) {
        bail!("the ceiling must be between $0.10 and $10");
    }
    // The judge sends a deliverable's rubric calls at once, and the gateway reserves each one's
    // input and whole output cap before it runs: the judge's share of the ceiling must hold them.
    let in_flight = rubrics(&c.task).min(crate::canary::JUDGE_WORKERS);
    let per_call = providers::cost_usd(&price(&c.judge), harness2_model::Assumptions::default().judge_input_tokens, 0, JUDGE_MAX_OUTPUT);
    let held = per_call * in_flight as f64;
    if shares(c.ceiling_usd).1 + 1e-9 < held {
        let mut least = (held * 3.0 * 100.0).floor() / 100.0;
        while shares(least).1 + 1e-9 < held {
            least += 0.01;
        }
        bail!("the ceiling must be at least ${least:.2}: the judge sends its {in_flight} calls at once, and the gateway reserves ${per_call:.2} for each before it runs, out of the judge's third of the ceiling");
    }
    if !(300..=3600).contains(&c.timeout_seconds) {
        bail!("the rollout timeout must be between 5 and 60 minutes");
    }
    Ok(())
}

pub fn save(state: &Shared, c: &Config) -> Result<()> {
    validate(c)?;
    state.store.set_setting(SETTING, &serde_json::to_value(c)?)
}

/// The worker image's build inputs, as built into MROS. The image tag carries their hash,
/// so MROS uses only an image built from exactly these files and the Harness² checkout.
const WORKER_FILES: [&str; 3] = [
    include_str!("../workers/harness2-model/Dockerfile"),
    include_str!("../workers/harness2-model/opencode.json"),
    include_str!("../workers/harness2-model/build.sh"),
];

/// `build.sh` computes the same: the SHA-256 of the three files in this order.
pub fn worker_files_hash() -> String {
    crate::gateway::sha256_hex(WORKER_FILES.concat().as_bytes())[..12].to_string()
}

fn harness2_commit() -> Option<String> {
    let out = std::process::Command::new("git").arg("-C").arg(harness2::source_dir()).args(["rev-parse", "HEAD"]).output().ok()?;
    let commit = String::from_utf8_lossy(&out.stdout).trim().to_string();
    (out.status.success() && commit.len() >= 12).then_some(commit)
}

/// The image built from the Harness² checkout's HEAD and these worker files
/// (`workers/harness2-model/build.sh`).
pub fn image_tag() -> Option<String> {
    harness2_commit().map(|commit| format!("mros-harness2-model:{}-{}", &commit[..12], worker_files_hash()))
}

/// What an approval binds and a run records: the tag, the image's content digest, and the
/// pinned base image. None while the image is not built (or Colima is stopped). A debug
/// build's tests may supply the digest (`MROS_TEST_WORKER_DIGEST`).
pub fn image_identity() -> Option<Value> {
    let tag = image_tag()?;
    let digest = match std::env::var("MROS_TEST_WORKER_DIGEST").ok().filter(|_| cfg!(debug_assertions)) {
        Some(d) => d,
        None => {
            let out = std::process::Command::new("docker").args(["--context", "colima", "image", "inspect", "--format", "{{.Id}}", &tag]).output().ok()?;
            let d = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if !out.status.success() || !d.starts_with("sha256:") {
                return None;
            }
            d
        }
    };
    let base = WORKER_FILES[0].lines().find_map(|l| l.strip_prefix("FROM ")).unwrap_or("").trim().to_string();
    Some(json!({ "tag": tag, "digest": digest, "base": base, "harness2Commit": harness2_commit(), "workerFiles": worker_files_hash() }))
}

/// The identity, or why there is none yet.
pub fn require_image() -> Result<Value> {
    image_identity().with_context(|| format!(
        "the worker image {} is not built, or the Colima worker is stopped: the approval records the image's content digest. Start the worker, and build the image with workers/harness2-model/build.sh",
        image_tag().unwrap_or_else(|| "mros-harness2-model".into())
    ))
}

fn rubrics(task: &str) -> u64 {
    TASKS.iter().find(|(t, _)| *t == task).map(|(_, n)| *n).unwrap_or(9)
}

fn price(role: &Role) -> providers::Price {
    providers::get(&role.provider).and_then(|p| p.model(&role.model)).map(|m| m.price).unwrap_or(providers::Price { input: 0.0, cached: 0.0, output: 0.0 })
}

/// Expected cost from the model-backed estimate's assumed token counts (one rollout, and
/// one judge call per rubric). The ceiling, not this, is what the gateway enforces.
pub fn estimate(c: &Config) -> Value {
    let a = harness2_model::Assumptions::default();
    let cached = (a.execution_input_tokens as f64 * a.execution_cached_share) as u64;
    let executor = providers::cost_usd(&price(&c.executor), a.execution_input_tokens, cached, a.execution_output_tokens);
    let calls = rubrics(&c.task);
    let judge = providers::cost_usd(&price(&c.judge), a.judge_input_tokens, 0, a.judge_output_tokens) * calls as f64;
    let (executor_share, judge_share) = shares(c.ceiling_usd);
    json!({
        "judgeCalls": calls, "byRole": { "executor": executor, "judge": judge }, "expectedUsd": executor + judge,
        "ceilingUsd": c.ceiling_usd, "shares": { "executor": executor_share, "judge": judge_share },
        "basis": "Assumed token counts; measuring them is the point of this run. The gateway stops both roles at the ceiling.",
    })
}

pub fn subject(c: &Config, image: &Value) -> Value {
    json!({ "harness2Measure": serde_json::to_value(c).unwrap_or(Value::Null), "image": image })
}

pub fn approval_request(state: &Shared) -> Result<(String, String, Value, Value, f64, f64)> {
    let c = load(state);
    validate(&c)?;
    let image = require_image()?;
    let e = estimate(&c);
    let detail = format!(
        "One JobBench rollout of {} with Harness²'s base harness (executor {}, one attempt, at most {} min, up to ${:.2}), then {} judge calls ({}, up to ${:.2}), in {} ({}).",
        c.task, c.executor.model, c.timeout_seconds / 60, shares(c.ceiling_usd).0, rubrics(&c.task), c.judge.model, shares(c.ceiling_usd).1,
        image["tag"].as_str().unwrap_or(""), image["digest"].as_str().unwrap_or("")
    );
    let expected = e["expectedUsd"].as_f64().unwrap_or(0.0);
    Ok(("Measured JobBench rollout".into(), detail, subject(&c, &image), e, expected, c.ceiling_usd))
}

pub(crate) fn project_id(state: &Shared) -> Result<Option<String>> {
    Ok(state.store.get_setting(PROJECT_SETTING)?.and_then(|v| v.as_str().map(str::to_owned)))
}

/// The dedicated project holding the job scripts, drivers and relay of measured rollouts
/// and refinement runs, kept in step with the files built into this binary (each change
/// is a commit).
pub(crate) fn ensure_project(state: &Shared) -> Result<String> {
    let dir = paths::data_dir().join("projects").join("harness2-model");
    std::fs::create_dir_all(&dir)?;
    for (name, body) in [
        ("run-measure.sh", SCRIPT), ("measure.py", DRIVER), ("worker_common.py", COMMON), ("relay.py", RELAY),
        ("run-refine.sh", crate::refine::SCRIPT), ("refine.py", crate::refine::DRIVER),
        ("run-canary.sh", crate::canary::SCRIPT), ("canary.py", crate::canary::DRIVER),
    ] {
        std::fs::write(dir.join(name), body)?;
    }
    std::fs::write(
        dir.join("README.md"),
        "# Harness² model-backed (MROS)\n\nManaged by MROS. Each run uses the model-backed worker image in Colima, on a network whose\nonly way out is the MROS gateway, which meters every call under the run's approval.\nA measured rollout measures cost; it is not an improvement experiment. A refinement run\ncompares the base harness with Harness²'s adopted harnesses on held-out tasks.\n",
    )?;
    harness2::git_commit(&dir, &format!("Model-backed job files from MROS {}", env!("CARGO_PKG_VERSION")))?;
    if let Some(id) = project_id(state)? {
        if state.store.get_project(&id)?.is_some() {
            return Ok(id);
        }
    }
    let project = state.store.insert_project("Harness² model-backed", &dir.to_string_lossy())?;
    state.store.set_setting(PROJECT_SETTING, &json!(project.id))?;
    state.emit("project", &project);
    Ok(project.id)
}

pub(crate) async fn docker_ok(args: &[&str]) -> bool {
    tokio::process::Command::new("docker").args(["--context", "colima"]).args(args).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).status().await.is_ok_and(|s| s.success())
}

/// Uses the approval, then starts the run with its own executor and judge tokens.
pub async fn launch(state: &Shared, approval_id: &str) -> Result<Run> {
    let c = load(state);
    validate(&c)?;
    if !docker_ok(&["info"]).await {
        bail!("the Colima worker is not running: start it on Harness Evolution");
    }
    // Both model APIs must answer now, before the approval is used.
    crate::providers::require_reachable(state, &[c.executor.provider.as_str(), c.judge.provider.as_str()]).await?;
    // The approval names the image's content digest: a rebuilt image needs a new approval.
    let identity = require_image()?;
    let image = identity["tag"].as_str().unwrap_or_default().to_string();
    let approval = approvals::consume(state, approval_id, "harness2-measure", &approvals::subject_sha(&subject(&c, &identity)))?;
    let project = ensure_project(state)?;
    let slug = format!("measure-{}", crate::api::slugify(&c.task));
    let experiment = match state.store.list_experiments(&project)?.into_iter().find(|e| e.slug == slug) {
        Some(e) => e,
        None => state.store.insert_experiment(
            &project,
            None,
            &slug,
            &format!("Measured rollout: {}", c.task),
            "harness2-measure",
            "Cost measurement: one base-harness rollout and its judging. Not an improvement experiment.",
            "sh run-measure.sh",
            &json!({ "task": c.task }),
            None,
            "colima",
        )?,
    };
    let s = state.clone();
    let wall = c.timeout_seconds * 2 + 3600;
    let prepare: crate::runs::Prepare = Box::new(move |run_id, _run_dir| {
        let ttl = Duration::from_secs(wall);
        let (executor_share, judge_share) = shares(approval.max_usd);
        let (executor, executor_token) = crate::gateway::issue(&s, &approval, Some(run_id), "executor", &c.executor.provider, &[c.executor.model.clone()], EXECUTOR_MAX_OUTPUT, Some(executor_share), ttl)?;
        let (judge, judge_token) = crate::gateway::issue(&s, &approval, Some(run_id), "judge", &c.judge.provider, &[c.judge.model.clone()], JUDGE_MAX_OUTPUT, Some(judge_share), ttl)?;
        let effort = |r: &Role| if r.provider == "meta" { r.reasoning_effort.clone() } else { String::new() };
        let env = vec![
            ("MROS_GATEWAY_PORT".into(), s.gateway_port.to_string()),
            ("MROS_IMAGE".into(), image.clone()),
            ("MROS_TASK".into(), c.task.clone()),
            ("MROS_TIMEOUT".into(), c.timeout_seconds.to_string()),
            ("MROS_EXECUTOR_MODEL".into(), format!("{}/{}", c.executor.provider, c.executor.model)),
            ("MROS_EXECUTOR_EFFORT".into(), effort(&c.executor)),
            ("MROS_EXECUTOR_TOKEN".into(), executor_token),
            ("MROS_JUDGE_MODEL".into(), c.judge.model.clone()),
            ("MROS_JUDGE_TOKEN".into(), judge_token),
            ("MROS_JUDGE_MAX_TOKENS".into(), JUDGE_MAX_OUTPUT.to_string()),
        ];
        let extra = json!({
            "measurement": { "approvalId": approval.id, "ceilingUsd": approval.max_usd, "config": c, "image": identity,
                             "grants": [{ "role": "executor", "id": executor.id, "budgetUsd": executor_share }, { "role": "judge", "id": judge.id, "budgetUsd": judge_share }] },
            "limits": { "wallClockSeconds": wall },
        });
        Ok((env, extra))
    });
    crate::runs::start_prepared(state.clone(), experiment, prepare).await
}

/// What one rollout of each task cost the executor, from finished measured rollouts (the
/// highest, when a task was measured more than once). The refinement estimate uses these,
/// and a task without one must be measured before a refinement run can include it.
pub fn task_costs(state: &Shared) -> harness2_model::TaskCosts {
    let mut costs = harness2_model::TaskCosts::new();
    let Ok(Some(project)) = project_id(state) else { return costs };
    for experiment in state.store.list_experiments(&project).unwrap_or_default().into_iter().filter(|e| e.kind == "harness2-measure") {
        for run in state.store.list_runs(&experiment.id).unwrap_or_default().into_iter().filter(|r| r.status == "done") {
            let Some(task) = run.manifest["measurement"]["config"]["task"].as_str().map(str::to_owned) else { continue };
            let usd: f64 = state.store.usage_for_run(&run.id).unwrap_or_default().iter().filter(|u| u["role"] == "executor").filter_map(|u| u["estimatedUsd"].as_f64()).sum();
            if usd > 0.0 {
                let entry = costs.entry(task).or_insert(0.0);
                *entry = entry.max(usd);
            }
        }
    }
    costs
}

/// Every measured rollout: its run, what the driver recorded, and the ledger per role.
pub fn results(state: &Shared) -> Result<Value> {
    let Some(project) = state.store.get_setting(PROJECT_SETTING)?.and_then(|v| v.as_str().map(str::to_owned)) else {
        return Ok(json!([]));
    };
    let mut out = vec![];
    for experiment in state.store.list_experiments(&project)?.into_iter().filter(|e| e.kind == "harness2-measure") {
        for run in state.store.list_runs(&experiment.id)? {
            let recorded: Option<Value> = run
                .run_dir
                .as_ref()
                .and_then(|d| std::fs::read(std::path::Path::new(d).join("measure").join("measurement.json")).ok())
                .and_then(|b| serde_json::from_slice(&b).ok());
            let approval = run.manifest["measurement"]["approvalId"].as_str().and_then(|id| state.store.get_approval(id).ok().flatten());
            out.push(json!({
                "run": run, "measurement": recorded, "usage": state.store.usage_for_run(&run.id)?,
                "spentUsd": approval.as_ref().map(|a| a.spent_usd), "ceilingUsd": approval.as_ref().map(|a| a.max_usd),
            }));
        }
    }
    Ok(Value::Array(out))
}

/// Replaces the model-backed estimate's executor and judge assumptions with what a
/// finished measured rollout used. The improver is not measured by it and keeps its value.
pub fn apply(state: &Shared, run_id: &str) -> Result<harness2_model::Config> {
    let run = state.store.get_run(run_id)?.context("run not found")?;
    if run.manifest.get("measurement").is_none() || run.status != "done" {
        bail!("only a finished measured rollout can calibrate the estimate");
    }
    let usage = state.store.usage_for_run(run_id)?;
    let role = |name: &str| usage.iter().find(|u| u["role"] == name).cloned();
    let (Some(exec), Some(judge)) = (role("executor"), role("judge")) else {
        bail!("the run has no metered executor and judge calls");
    };
    let n = |v: &Value, k: &str| v[k].as_u64().unwrap_or(0);
    let mut config = harness2_model::load(state);
    let a = &mut config.assumptions;
    a.execution_input_tokens = n(&exec, "promptTokens");
    a.execution_cached_share = if a.execution_input_tokens > 0 { n(&exec, "cachedTokens") as f64 / a.execution_input_tokens as f64 } else { 0.0 };
    a.execution_output_tokens = n(&exec, "completionTokens");
    let calls = n(&judge, "calls").max(1);
    a.judge_calls_per_rollout = calls;
    a.judge_input_tokens = n(&judge, "promptTokens") / calls;
    a.judge_output_tokens = n(&judge, "completionTokens") / calls;
    harness2_model::save(state, &config)?;
    Ok(config)
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_worker_hash_is_the_one_build_sh_computes() {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/workers/harness2-model");
        let out = std::process::Command::new("sh").arg("-c").arg(format!("cat {dir}/Dockerfile {dir}/opencode.json {dir}/build.sh | shasum -a 256 | cut -c1-12")).output().unwrap();
        assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), super::worker_files_hash());
    }

    use super::*;

    #[test]
    fn the_default_measurement_is_valid_and_its_estimate_uses_the_tasks_rubrics() {
        let c = Config::default();
        validate(&c).unwrap();
        let e = estimate(&c);
        assert_eq!(e["judgeCalls"], json!(8));
        assert_eq!(e["shares"], json!({ "executor": 2.66, "judge": 1.34 }), "$4.00 splits into $2.66 and $1.34");
        // The judge's eight calls in flight each reserve $0.158 (15,000 tokens in, 32,768 out, on
        // Spark): its third of the ceiling must hold $1.26, so the old default of $1.50 can't.
        let low = validate(&Config { ceiling_usd: 1.50, ..Config::default() }).unwrap_err().to_string();
        assert!(low.contains("at least $3.79") && low.contains("its 8 calls at once") && low.contains("$0.16 for each"), "{low}");
        validate(&Config { ceiling_usd: 3.79, ..Config::default() }).unwrap();
        assert!(e["expectedUsd"].as_f64().unwrap() < c.ceiling_usd, "{e}");
        assert!(validate(&Config { task: "police_fire_and_ambulance_dispatchers/task1".into(), ..Config::default() }).is_err(), "needs the web");
        assert!(validate(&Config { ceiling_usd: 50.0, ..Config::default() }).is_err());
        let contributor = Config { executor: Role { model: "muse-spark-1.3-contributor".into(), ..Config::default().executor }, ..Config::default() };
        assert!(validate(&contributor).is_err());
        validate(&Config { contributor_opt_in: true, ..contributor }).unwrap();
    }
}

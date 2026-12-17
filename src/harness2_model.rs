//! Model-backed Harness² runs: their configuration, cost estimate, and the conditions
//! that must all hold before one can start. The deterministic demo (`harness2`) is
//! separate and unchanged.
//!
//! Nothing here claims improvement. A configuration must hold out tasks the improver
//! never sees, and a result can be reported as an improvement only after the baseline
//! and the adopted harness have both been evaluated on those tasks. Harness² itself adapts
//! on the task it scores; MROS adds the held-out comparison (`refine`).
use crate::measure::TASKS;
use crate::providers;
use crate::server::Shared;
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

const SETTING: &str = "harness2_model_config";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Role {
    pub provider: String,
    pub model: String,
    /// Meta's reasoning_effort (minimal … xhigh); lower is cheaper. Ignored by Baseten.
    #[serde(default = "low")]
    pub reasoning_effort: String,
}

fn low() -> String {
    "low".into()
}

fn one() -> u32 {
    1
}

fn default_wall_clock() -> u32 {
    180
}

/// Token counts the estimate assumes. They are guesses until a measured rollout
/// replaces them, and the page says so.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Assumptions {
    pub execution_input_tokens: u64,
    pub execution_cached_share: f64,
    pub execution_output_tokens: u64,
    pub improver_input_tokens: u64,
    pub improver_output_tokens: u64,
    pub judge_calls_per_rollout: u64,
    pub judge_input_tokens: u64,
    pub judge_output_tokens: u64,
    /// Extra calls for retried stages and calls.
    pub retry_factor: f64,
}

impl Default for Assumptions {
    fn default() -> Self {
        Assumptions {
            execution_input_tokens: 300_000,
            execution_cached_share: 0.7,
            execution_output_tokens: 20_000,
            improver_input_tokens: 120_000,
            improver_output_tokens: 12_000,
            // JobBench judges each rubric item separately, over a deliverable of up to 50,000 characters.
            judge_calls_per_rollout: 15,
            judge_input_tokens: 15_000,
            judge_output_tokens: 500,
            retry_factor: 1.25,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Config {
    pub benchmark: String,
    pub executor: Role,
    pub improver: Role,
    pub judge: Role,
    pub train_tasks: u32,
    pub held_out_tasks: u32,
    pub split_seed: u64,
    /// Rollouts of each harness on each held-out task: more of them measure how much one
    /// rollout's score varies.
    #[serde(default = "one")]
    pub held_out_repeats: u32,
    /// Explicit tasks, used instead of the seed's split when both lists are given.
    #[serde(default)]
    pub improvement_task_list: Vec<String>,
    #[serde(default)]
    pub held_out_task_list: Vec<String>,
    /// MROS stops the run at this wall-clock limit.
    #[serde(default = "default_wall_clock")]
    pub wall_clock_minutes: u32,
    /// Start even when the estimate exceeds the spending limit, so the run may end
    /// incomplete. Off by default: such a run is refused.
    #[serde(default)]
    pub allow_incomplete: bool,
    /// A registered harness version to start from instead of Harness²'s stock harness: the
    /// sweep's base rollouts, every candidate and held-out arm 0 use it (H4's base option).
    #[serde(default)]
    pub base_version_id: Option<String>,
    /// parallel, sequential or both.
    pub mode: String,
    pub k: u32,
    pub spend_limit_usd: f64,
    /// Needed before any model that lets the provider train on your data.
    #[serde(default)]
    pub contributor_opt_in: bool,
    #[serde(default)]
    pub assumptions: Assumptions,
}

impl Default for Config {
    fn default() -> Self {
        let spark = |effort: &str| Role { provider: "meta".into(), model: "muse-spark-1.3".into(), reasoning_effort: effort.into() };
        Config {
            benchmark: "jb".into(),
            executor: spark("low"),
            improver: spark("medium"),
            judge: spark("low"),
            train_tasks: 1,
            held_out_tasks: 1,
            split_seed: 42,
            held_out_repeats: 1,
            improvement_task_list: vec![],
            held_out_task_list: vec![],
            wall_clock_minutes: default_wall_clock(),
            allow_incomplete: false,
            base_version_id: None,
            mode: "parallel".into(),
            k: 1,
            spend_limit_usd: 5.0,
            contributor_opt_in: false,
            assumptions: Assumptions::default(),
        }
    }
}

/// (id, name, supported, why)
pub const BENCHMARKS: [(&str, &str, bool, &str); 3] = [
    ("jb", "JobBench", true,
     "Its judge takes any OpenAI-compatible endpoint, so every role goes through the gateway. The worker has no web access, so tasks come from the 8 that need nothing from the web; choose them, or let the split seed draw them."),
    ("lab", "LAB (Harvey)", false,
     "The upstream judge picks its provider from the model name (vertex/, claude, gemini, gpt); sending it to Meta or Baseten needs a patch."),
    ("wb", "WorkBuddy-Bench", false,
     "Each rollout runs in Docker and the judge on Vertex AI; neither fits the isolated worker yet."),
];

const EFFORTS: [&str; 5] = ["minimal", "low", "medium", "high", "xhigh"];

pub fn load(state: &Shared) -> Config {
    state.store.get_setting(SETTING).ok().flatten().and_then(|v| serde_json::from_value(v).ok()).unwrap_or_default()
}

pub fn validate(c: &Config) -> Result<()> {
    match BENCHMARKS.iter().find(|b| b.0 == c.benchmark) {
        None => bail!("unknown benchmark {:?}", c.benchmark),
        Some(b) if !b.2 => bail!("{} is not supported yet: {}", b.1, b.3),
        _ => {}
    }
    for (name, role) in [("executor", &c.executor), ("improver", &c.improver), ("judge", &c.judge)] {
        let Some(def) = providers::get(&role.provider).filter(|p| p.kind == "model-api") else {
            bail!("the {name} needs a model API (meta or baseten), not {:?}", role.provider);
        };
        let Some(model) = def.model(&role.model) else {
            bail!("{:?} is not a {} model MROS knows", role.model, def.name);
        };
        if model.data_use.is_some() && !c.contributor_opt_in {
            bail!("{} lets the provider train on your data; opt in explicitly to use it as the {name}", model.name);
        }
        if !EFFORTS.contains(&role.reasoning_effort.as_str()) {
            bail!("reasoning effort must be one of {}", EFFORTS.join(", "));
        }
        if !model.tools && name != "judge" {
            bail!("the {name} needs tool calling, which {} lacks", model.name);
        }
    }
    if !matches!(c.mode.as_str(), "parallel" | "sequential" | "both") {
        bail!("mode must be parallel, sequential or both");
    }
    if !(1..=4).contains(&c.k) {
        bail!("k (the recursion budget) must be between 1 and 4");
    }
    let (lists, train_list, held_list) = (!c.improvement_task_list.is_empty() || !c.held_out_task_list.is_empty(), &c.improvement_task_list, &c.held_out_task_list);
    if lists {
        if train_list.is_empty() || held_list.is_empty() {
            bail!("give both task lists (improvement and held-out), or neither to let the split seed choose");
        }
        let all: Vec<&String> = train_list.iter().chain(held_list.iter()).collect();
        if let Some(t) = all.iter().find(|t| !TASKS.iter().any(|(x, _)| x == &t.as_str())) {
            bail!("{t} is not one of the {} self-contained JobBench tasks", TASKS.len());
        }
        let mut sorted: Vec<&String> = all.clone();
        sorted.sort();
        sorted.dedup();
        if sorted.len() != all.len() {
            bail!("a task appears twice: improvement and held-out tasks must all differ");
        }
    } else {
        if c.held_out_tasks == 0 {
            bail!("at least one held-out task is required: improvement is only reported on tasks the improver never saw");
        }
        if c.train_tasks == 0 || (c.train_tasks + c.held_out_tasks) as usize > TASKS.len() {
            bail!("improvement and held-out tasks together come from the {} self-contained JobBench tasks: use at least one of each, {} at most", TASKS.len(), TASKS.len());
        }
    }
    if !(15..=720).contains(&c.wall_clock_minutes) {
        bail!("the wall-clock limit must be between 15 minutes and 12 hours");
    }
    if !(1..=4).contains(&c.held_out_repeats) {
        bail!("held-out repeats must be between 1 and 4");
    }
    if !(0.01..=150.0).contains(&c.spend_limit_usd) {
        bail!("the spending limit must be between $0.01 and $150");
    }
    let a = &c.assumptions;
    if !(0.0..=1.0).contains(&a.execution_cached_share) || !(1.0..=5.0).contains(&a.retry_factor) {
        bail!("assumptions out of range");
    }
    Ok(())
}

pub fn save(state: &Shared, config: &Config) -> Result<()> {
    validate(config)?;
    state.store.set_setting(SETTING, &serde_json::to_value(config)?)
}

fn price(role: &Role) -> providers::Price {
    providers::get(&role.provider).and_then(|p| p.model(&role.model)).map(|m| m.price).unwrap_or(providers::Price { input: 0.0, cached: 0.0, output: 0.0 })
}

/// Harness²'s on-disk names for the modes: parallel is `agg`, sequential `seq`.
pub fn mode_tokens(c: &Config) -> Vec<&'static str> {
    match c.mode.as_str() {
        "sequential" => vec!["seq"],
        "both" => vec!["agg", "seq"],
        _ => vec!["agg"],
    }
}

/// The improvement and held-out tasks: the explicit lists when given; otherwise the
/// self-contained JobBench tasks shuffled by the split seed (SplitMix64, Fisher–Yates), the
/// first `train_tasks` to improve on and the next `held_out_tasks` held out. The same seed
/// always gives the same split.
pub fn split(c: &Config) -> (Vec<&'static str>, Vec<&'static str>) {
    if !c.improvement_task_list.is_empty() && !c.held_out_task_list.is_empty() {
        let known = |list: &[String]| list.iter().filter_map(|t| TASKS.iter().find(|(x, _)| x == t).map(|(x, _)| *x)).collect::<Vec<_>>();
        return (known(&c.improvement_task_list), known(&c.held_out_task_list));
    }
    let mut tasks: Vec<&'static str> = TASKS.iter().map(|(t, _)| *t).collect();
    let mut state = c.split_seed;
    let mut next = || {
        state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    };
    for i in (1..tasks.len()).rev() {
        tasks.swap(i, (next() % (i as u64 + 1)) as usize);
    }
    let train = (c.train_tasks as usize).min(tasks.len());
    let held = (train + c.held_out_tasks as usize).min(tasks.len());
    (tasks[..train].to_vec(), tasks[train..held].to_vec())
}

fn rubrics(task: &str) -> u64 {
    TASKS.iter().find(|(t, _)| *t == task).map(|(_, n)| *n).unwrap_or(9)
}

/// Rollouts, sessions and judge calls of a run, from Harness²'s schedule. Per improvement
/// task: k base rollouts shared by the modes; per mode 3k more rollouts, 3k improver
/// sessions, a reflection, and a selector session when k > 1. Held out: the base harness
/// and every adopted harness (one per improvement task and mode) on each held-out task,
/// `held_out_repeats` times. Judged: the improvement tasks' bases and adopted finals (a
/// diagnostic) and every held-out rollout, one call per rubric.
pub fn counts(c: &Config) -> Value {
    let (train, held) = split(c);
    let (modes, k, repeats) = (mode_tokens(c).len() as u64, c.k as u64, c.held_out_repeats as u64);
    let arms = 1 + train.len() as u64 * modes;
    let judge_calls = train.iter().map(|t| rubrics(t) * (k + modes)).sum::<u64>() + held.iter().map(|t| rubrics(t) * repeats * arms).sum::<u64>();
    json!({
        "trainRollouts": train.len() as u64 * k * (1 + 3 * modes),
        "improverCalls": train.len() as u64 * modes * (3 * k + 1 + u64::from(k > 1)),
        "arms": arms,
        "heldOutRollouts": held.len() as u64 * repeats * arms,
        "judgedRollouts": train.len() as u64 * (k + modes) + held.len() as u64 * repeats * arms,
        "judgeCalls": judge_calls,
    })
}

/// Measured executor cost of one rollout, per task (`measure::task_costs`). Tasks differ by
/// about 5× (HR task1 $0.14, sociology task1 about $0.76), so no task borrows another's.
pub type TaskCosts = std::collections::BTreeMap<String, f64>;

/// Expected cost from the schedule's counts: each task's measured rollout cost where it
/// has one (the assumed token counts otherwise, flagged as unmeasured), the improver's
/// assumed counts (never measured), and the judge's per call. The spending limit, enforced
/// by the gateway per role, is the real ceiling.
pub fn estimate(c: &Config, costs: &TaskCosts) -> Value {
    let a = &c.assumptions;
    let n = counts(c);
    let count = |key: &str| n[key].as_u64().unwrap_or(0) as f64;
    let cached = (a.execution_input_tokens as f64 * a.execution_cached_share) as u64;
    let assumed_rollout = providers::cost_usd(&price(&c.executor), a.execution_input_tokens, cached, a.execution_output_tokens);
    let per_improver = providers::cost_usd(&price(&c.improver), a.improver_input_tokens, 0, a.improver_output_tokens);
    let per_judge = providers::cost_usd(&price(&c.judge), a.judge_input_tokens, 0, a.judge_output_tokens);
    let (train, held) = split(c);
    let (modes, k, repeats) = (mode_tokens(c).len() as f64, c.k as f64, c.held_out_repeats as f64);
    let rollout = |t: &str| costs.get(t).copied().unwrap_or(assumed_rollout);
    let unmeasured: Vec<&str> = train.iter().chain(held.iter()).copied().filter(|t| !costs.contains_key(*t)).collect();
    let executor = train.iter().map(|t| rollout(t) * k * (1.0 + 3.0 * modes)).sum::<f64>() * a.retry_factor;
    let held_out = held.iter().map(|t| rollout(t) * repeats * count("arms")).sum::<f64>() * a.retry_factor;
    let improver = per_improver * count("improverCalls") * a.retry_factor;
    let judge = per_judge * count("judgeCalls") * a.retry_factor;
    let expected = executor + held_out + improver + judge;
    // The gateway reserves a call's worst case before sending it (its input, and the whole
    // output cap), so each role needs that much headroom above its estimate to make its
    // last call: about $0.26 for an agent call and $0.16 for a judge call on Spark 1.3.
    let headroom = [
        providers::cost_usd(&price(&c.executor), 100_000, 0, AGENT_OUTPUT_CAP),
        providers::cost_usd(&price(&c.improver), 100_000, 0, AGENT_OUTPUT_CAP),
        providers::cost_usd(&price(&c.executor), 100_000, 0, AGENT_OUTPUT_CAP),
        providers::cost_usd(&price(&c.judge), 20_000, 0, JUDGE_OUTPUT_CAP),
    ];
    let needed = expected + headroom.iter().sum::<f64>();
    let per_task: serde_json::Map<String, Value> = train.iter().chain(held.iter()).map(|t| ((*t).to_string(), json!({ "rolloutUsd": rollout(t), "measured": costs.contains_key(*t) }))).collect();
    json!({
        "tasks": { "improvement": train, "heldOut": held },
        "counts": n,
        "perTask": per_task,
        "unmeasured": unmeasured,
        "perCallUsd": { "rollout": assumed_rollout, "improver": per_improver, "judge": per_judge },
        "byRole": { "executor": executor, "improver": improver, "heldOut": held_out, "judge": judge },
        "expectedUsd": expected,
        "headroomUsd": headroom.iter().sum::<f64>(),
        "neededUsd": needed,
        "spendLimitUsd": c.spend_limit_usd,
        "shares": shares(c, &[executor, improver, held_out, judge], &headroom),
        "fitsLimit": needed <= c.spend_limit_usd,
        "basis": "Each task's rollout cost comes from its own measured rollout; a task without one uses the assumed token counts and blocks the start until it is measured. The improver's cost is assumed, not measured per task: each session is an agent run of up to 120 steps, and the first live run's sessions cost about 1.5 times the assumption. The gateway stops each role at its share of the limit; a run stopped there is reported as incomplete, never as a result.",
    })
}

/// Fixed before any result exists, and part of what is approved.
pub fn metric() -> Value {
    json!({ "primary": "weighted rubric points (Harness²'s own score)", "secondary": "share of criteria passed" })
}

/// The limits a run stops at, stated in its approval.
pub fn limits(c: &Config) -> Value {
    json!({ "wallClockMinutes": c.wall_clock_minutes, "runnerAttemptsPerRollout": 2, "improverStageAttempts": "2, each with Harness²'s transport retries" })
}

/// The gateway roles of a run and their shares of the spending limit, so the sweep cannot
/// use up what the held-out rollouts and their judging need.
pub const ROLES: [&str; 4] = ["executor", "improver", "held-out executor", "judge"];
/// The output caps the refinement run's grants enforce (`refine.rs`).
pub const AGENT_OUTPUT_CAP: u64 = 32_768;
pub const JUDGE_OUTPUT_CAP: u64 = 32_768;

/// Each role gets what it needs (its estimate plus one call's reservation), and the rest
/// of the limit in proportion to that need. Below the need, the limit is split in
/// proportion and the budget precondition fails. Shares are rounded down to the cent; the
/// judge gets the remainder.
fn shares(c: &Config, expected: &[f64; 4], headroom: &[f64; 4]) -> Value {
    let need: Vec<f64> = expected.iter().zip(headroom).map(|(e, h)| e + h).collect();
    let total: f64 = need.iter().sum();
    let mut out = serde_json::Map::new();
    let mut given = 0.0;
    for (i, role) in ROLES.iter().enumerate() {
        let share = if i == ROLES.len() - 1 {
            ((c.spend_limit_usd - given) * 100.0).round() / 100.0
        } else {
            let part = if total > 0.0 { need[i] / total } else { 0.25 };
            (c.spend_limit_usd * part * 100.0).floor() / 100.0
        };
        given += share;
        out.insert((*role).into(), json!(share));
    }
    Value::Object(out)
}

/// Exactly what an approval covers: the configuration, the tasks, the costs the shares
/// were sized from, the metric and limits fixed in advance, and the worker image.
/// `base` is the run's base harness (`base_harness`): approving a run approves its exact content.
pub fn subject(c: &Config, image: &Value, costs: &TaskCosts, base: &Value) -> Value {
    let (train, held) = split(c);
    let used: TaskCosts = train.iter().chain(held.iter()).filter_map(|t| costs.get(*t).map(|v| ((*t).to_string(), *v))).collect();
    json!({
        "harness2ModelRun": serde_json::to_value(c).unwrap_or(Value::Null), "tasks": { "improvement": train, "heldOut": held },
        "taskCosts": used, "metric": metric(), "limits": limits(c), "image": image, "baseHarness": base,
    })
}

/// Harness²'s always-on files: a tree with none of them is not an OpenCode harness to it.
const ALWAYS_ON: [&str; 4] = ["systemprompt.md", "guardrails.md", "LongTermMEMORY.md", "tool_descriptions/tool_guidance.md"];

/// The registered version a run starts from, checked: its id, name, digest and fingerprint,
/// and its tree; `None` for Harness²'s stock harness. It must verify, not be rejected, and hold
/// one of Harness²'s always-on files.
pub fn base_tree(state: &Shared, c: &Config) -> Result<Option<(Value, crate::harness_registry::Tree)>> {
    let Some(id) = c.base_version_id.as_deref().filter(|id| !id.is_empty()) else { return Ok(None) };
    let r = crate::harness_registry::registry(state);
    let v = state.store.harness_version(id)?.with_context(|| format!("base harness version {} not found", crate::harness_registry::shown(id)))?;
    if !r.version_verified(&v) {
        bail!("base harness {} does not verify: it was changed outside MROS", v.name);
    }
    if r.current_status(&v.id)?.is_some_and(|s| s.status == "rejected") {
        bail!("base harness {} was rejected", v.name);
    }
    let tree = crate::harness_registry::to_opencode_tree(&v.manifest, |sha| r.blobs.get(sha))?;
    if !ALWAYS_ON.iter().any(|f| tree.contains_key(*f)) {
        bail!("{} has none of Harness²'s always-on files, so it is not an OpenCode harness to Harness²", v.name);
    }
    let summary = json!({ "versionId": v.id, "name": v.name, "digest": v.digest, "fingerprint": crate::harness_registry::fingerprint(&tree) });
    Ok(Some((summary, tree)))
}

/// `base_tree`'s summary, or null for Harness²'s stock harness.
pub fn base_harness(state: &Shared, c: &Config) -> Result<Value> {
    Ok(base_tree(state, c)?.map(|(summary, _)| summary).unwrap_or(Value::Null))
}

pub fn approval_request(state: &Shared, c: &Config, costs: &TaskCosts) -> Result<(String, String, Value, Value, f64, f64)> {
    validate(c)?;
    let base = base_harness(state, c)?;
    let image = crate::measure::require_image()?;
    let e = estimate(c, costs);
    let (train, held) = split(c);
    let detail = format!(
        "Harness² refinement on JobBench in {} ({}): executor {}, improver {} (the least certain cost in the estimate), judge {}; improving on {}, then the base and each adopted harness on {} held-out ({} time(s) each), {} mode, k={}. Primary score: weighted rubric points; secondary: criteria passed. Stops at {} min; each rollout gets 2 runner attempts.",
        image["tag"].as_str().unwrap_or(""), image["digest"].as_str().unwrap_or(""),
        c.executor.model, c.improver.model, c.judge.model, train.join(", "), held.join(", "), c.held_out_repeats, c.mode, c.k, c.wall_clock_minutes
    );
    let detail = match base["name"].as_str() {
        Some(name) => format!("{detail} Starts from the registered version “{name}” instead of Harness²'s stock harness: the sweep's base rollouts, its candidates and held-out arm 0 use it."),
        None => detail,
    };
    let expected = e["expectedUsd"].as_f64().unwrap_or(0.0);
    Ok(("Harness² refinement run".into(), detail, subject(c, &image, costs, &base), e, expected, c.spend_limit_usd))
}

/// Whether these roles can run here: their providers' keys stored, the free connection check
/// and the paid tool-call test passed for each, and the worker image built (Colima running).
pub fn readiness(state: &Shared, roles: &[&Role]) -> Vec<Value> {
    let stored = state.secrets.names().unwrap_or_default();
    let checks = state.store.get_setting("provider_checks").ok().flatten().unwrap_or(json!({}));
    let compat = state.store.get_setting("provider_compat").ok().flatten().unwrap_or(json!({}));
    let mut providers_used: Vec<&str> = roles.iter().map(|r| r.provider.as_str()).collect();
    providers_used.sort();
    providers_used.dedup();
    let mut models_used: Vec<(&str, &str)> = roles.iter().map(|r| (r.provider.as_str(), r.model.as_str())).collect();
    models_used.sort();
    models_used.dedup();
    let keys_missing: Vec<&str> = providers_used
        .iter()
        .filter_map(|p| providers::get(p))
        .flat_map(|p| p.credentials.iter().copied())
        .filter(|c| !stored.iter().any(|s| s == c))
        .collect();
    let checks_failing: Vec<&str> = providers_used.iter().copied().filter(|p| checks[*p]["ok"] != json!(true)).collect();
    let compat_failing: Vec<String> = models_used.iter().filter(|(p, m)| compat[*p][*m]["ok"] != json!(true)).map(|(p, m)| format!("{p}/{m}")).collect();
    let worker_image = crate::measure::image_tag().filter(|tag| {
        std::process::Command::new("docker").args(["--context", "colima", "image", "inspect", tag]).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).status().is_ok_and(|s| s.success())
    });
    vec![
        json!({ "id": "keys", "ok": keys_missing.is_empty(), "detail": if keys_missing.is_empty() { format!("keys stored ({})", state.secrets.kind()) } else { format!("missing: {}", keys_missing.join(", ")) } }),
        json!({ "id": "connection", "ok": checks_failing.is_empty(), "detail": if checks_failing.is_empty() { "free connection checks passed".to_string() } else { format!("run the free check for: {}", checks_failing.join(", ")) } }),
        json!({ "id": "compatibility", "ok": compat_failing.is_empty(), "detail": if compat_failing.is_empty() { "tool-call tests passed".to_string() } else { format!("tool-call test (paid, needs approval) not passed for: {}", compat_failing.join(", ")) } }),
        json!({ "id": "worker", "ok": worker_image.is_some(), "detail": worker_image.map(|t| format!("{t} is built")).unwrap_or_else(|| "the model-backed worker image is not built (or Colima is stopped): workers/harness2-model/build.sh".into()) }),
    ]
}

/// Every condition for starting a run, each with what it found.
pub fn preconditions(state: &Shared, c: &Config) -> Vec<Value> {
    let valid = validate(c);
    let costs = crate::measure::task_costs(state);
    let e = estimate(c, &costs);
    let unmeasured: Vec<String> = e["unmeasured"].as_array().map(|a| a.iter().filter_map(|t| t.as_str().map(str::to_owned)).collect()).unwrap_or_default();
    let expected = e["neededUsd"].as_f64().unwrap_or(0.0);
    let mut checks = vec![json!({ "id": "config", "ok": valid.is_ok(), "detail": valid.err().map(|e| e.to_string()).unwrap_or_else(|| "valid, with held-out tasks".into()) })];
    checks.extend(readiness(state, &[&c.executor, &c.improver, &c.judge]));
    checks.extend([
        json!({ "id": "costs", "ok": unmeasured.is_empty(), "detail": if unmeasured.is_empty() { "every task's rollout cost is measured".to_string() } else { format!("measure first (Measured rollout): {}", unmeasured.join(", ")) } }),
        json!({ "id": "budget", "ok": expected <= c.spend_limit_usd || c.allow_incomplete, "detail": if expected <= c.spend_limit_usd { format!("expected ${expected:.2}, with the gateway's per-call headroom, fits the ${:.2} limit", c.spend_limit_usd) } else if c.allow_incomplete { format!("expected ${expected:.2} with headroom exceeds the ${:.2} limit; you allowed an incomplete run", c.spend_limit_usd) } else { format!("expected ${expected:.2} with headroom exceeds the ${:.2} limit: raise it, choose cheaper tasks, or allow an incomplete run", c.spend_limit_usd) } }),
        match base_harness(state, c) {
            Ok(Value::Null) => json!({ "id": "base", "ok": true, "detail": "Harness²'s stock harness" }),
            Ok(base) => json!({ "id": "base", "ok": true, "detail": format!("starts from “{}” ({}): the sweep's base rollouts, its candidates and held-out arm 0 use it", base["name"].as_str().unwrap_or(""), base["digest"].as_str().unwrap_or("").chars().take(12).collect::<String>()) }),
            Err(e) => json!({ "id": "base", "ok": false, "detail": e.to_string() }),
        },
        json!({ "id": "rubrics", "ok": true, "detail": "Every rollout and the improver run with the grading material masked (and refuse to start otherwise); the sweep's containers also mask the held-out tasks; judging runs in its own container." }),
        json!({ "id": "runner", "ok": true, "detail": "The refinement job: Harness²'s sweep on the improvement tasks, then the base and each adopted harness on the held-out tasks, then judging." }),
    ]);
    checks
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_is_valid_and_the_estimate_counts_harness2s_schedule() {
        let c = Config::default();
        validate(&c).unwrap();
        let e = estimate(&c, &TaskCosts::new());
        let (train, held) = split(&c);
        // 1 improvement task, parallel, k=1: 1 base + 3 more rollouts, 3 sessions and a
        // reflection; held out: the base and the adopted harness; judged: the base and
        // the final, then both held-out rollouts.
        let judge_calls = rubrics(train[0]) * 2 + rubrics(held[0]) * 2;
        assert_eq!(e["counts"], json!({ "trainRollouts": 4, "improverCalls": 4, "arms": 2, "heldOutRollouts": 2, "judgedRollouts": 4, "judgeCalls": judge_calls }));
        assert!(e["expectedUsd"].as_f64().unwrap() > 0.0);
        let shares = e["shares"].as_object().unwrap();
        let total: f64 = shares.values().map(|v| v.as_f64().unwrap()).sum();
        assert!((total - c.spend_limit_usd).abs() < 1e-9 && shares.len() == 4, "{shares:?}");
        // Both modes at k=2: 2 base + 2×6, and per mode 6 sessions, a reflection and a selector.
        let both = Config { mode: "both".into(), k: 2, held_out_repeats: 2, ..Config::default() };
        let n = counts(&both);
        assert_eq!((n["trainRollouts"].as_u64(), n["improverCalls"].as_u64(), n["arms"].as_u64(), n["heldOutRollouts"].as_u64()), (Some(14), Some(16), Some(3), Some(6)));
    }

    #[test]
    fn the_split_is_fixed_by_its_seed_and_never_overlaps() {
        let c = Config { train_tasks: 3, held_out_tasks: 4, ..Config::default() };
        let (train, held) = split(&c);
        assert_eq!((train.len(), held.len()), (3, 4));
        assert!(train.iter().all(|t| !held.contains(t)), "{train:?} {held:?}");
        assert_eq!(split(&c), (train.clone(), held.clone()), "the same seed, the same split");
        let other = split(&Config { split_seed: 7, ..c.clone() });
        assert_ne!((train, held), other, "another seed, another split");
        assert!(validate(&Config { train_tasks: 5, held_out_tasks: 4, ..Config::default() }).unwrap_err().to_string().contains("self-contained"));
    }

    #[test]
    fn held_out_tasks_contributor_opt_in_and_supported_benchmarks_are_required() {
        let mut c = Config { held_out_tasks: 0, ..Config::default() };
        assert!(validate(&c).unwrap_err().to_string().contains("held-out"));
        c.held_out_tasks = 1;
        c.executor.model = "muse-spark-1.3-contributor".into();
        assert!(validate(&c).unwrap_err().to_string().contains("opt in"));
        c.contributor_opt_in = true;
        validate(&c).unwrap();
        c.benchmark = "lab".into();
        assert!(validate(&c).unwrap_err().to_string().contains("not supported"));
    }
}

//! The harness-improvement service (H4). An improvement request names the version to improve
//! and the agent profile it is for, which roles its candidates may change, the model roles,
//! a benchmark with development and held-out tasks, and limits for money and wall clock. It
//! is frozen and signed when it is made: a profile's request targets the version the profile
//! runs at that moment. Each run of it needs an approval of its own that names the request;
//! the run's candidates and their evaluations land in the registry (H2), and reach a profile
//! only through H3's adoption approval.
//!
//! What each candidate changed is checked against the request: by the run's adoption step,
//! so no held-out rollout is spent on a candidate the request does not allow; by MROS when the
//! run is imported, which records such candidates as refused for the request; and again at
//! adoption. The registry's own status is left alone: versions are their content, and the
//! same files can be allowed under another request. Harness²'s improver is not told the
//! restriction (its editable surface is fixed), so a run can end with nothing to adopt.
use crate::approvals;
use crate::harness2_model::{self, Role};
use crate::harness_registry::{self, components_of, shown, Component};
use crate::integrity;
use crate::server::Shared;
use crate::store::{new_id, now_ms, Approval, EventIds, Improvement, ImprovementRun, Run};
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::future::Future;
use std::pin::Pin;

/// The approval a run of an improvement request needs.
pub const APPROVAL_KIND: &str = "improvement-run";

/// What a request lets its candidates change unless it says otherwise: every role but OpenCode
/// plugins (MROS never adopts a version with them) and files outside the runtime's layout.
pub const DEFAULT_EDITABLE: &[&str] = &["system-prompt", "guardrails", "memory", "tool-guidance", "skill", "script", "subagent"];

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Roles {
    pub executor: Role,
    pub improver: Role,
    pub judge: Role,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Tasks {
    /// What the improver works on.
    pub development: Vec<String>,
    /// What the base and each adopted harness are compared on; the improver never sees them.
    pub held_out: Vec<String>,
    /// TaskBench (R1.4): turns that went right, so a candidate that breaks one shows it. The
    /// improver never sees them either. JobBench has none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub regression: Vec<String>,
    /// TaskBench (R1.6d): held-out tasks that aren't independent of the target (a run of its
    /// lineage developed on them, or drew on them as improvement memory), kept at your request.
    /// They are evaluated as held-out tasks are and never seen by the improver, but reported
    /// apart: never generalization, never what makes a version evaluated.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub exposed: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Limits {
    pub usd: f64,
    pub wall_clock_minutes: u32,
}

/// An improvement request as a client gives it, over `defaults`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Request {
    pub benchmark: String,
    pub profile_id: Option<String>,
    /// The version to improve; for a profile, the one it runs when the request is made.
    /// None: the benchmark's own base harness.
    pub target_version_id: Option<String>,
    /// The registry roles its candidates may change.
    pub editable: Vec<String>,
    pub roles: Roles,
    pub tasks: Tasks,
    /// Rollouts of each harness on each held-out task.
    pub repeats: u32,
    /// Harness²'s recursion budget, and its mode: parallel, sequential or both.
    pub k: u32,
    pub mode: String,
    pub limits: Limits,
    pub allow_incomplete: bool,
    pub contributor_opt_in: bool,
    /// TaskBench (R1.4): each task's definition as MROS froze it from a draft, signed with the
    /// request: its role, its criteria (never given to the improver), what it failed on and
    /// whether evaluation can measure that again, its verdict and its history's scan. MROS
    /// makes it; a request a client sends with one is refused.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frozen: Option<Value>,
}

pub type Boxed<'a, T> = Pin<Box<dyn Future<Output = Result<T>> + Send + 'a>>;

/// A benchmark an improvement request can run: its tasks, how a request is priced and
/// checked, what its run's approval covers, and how the run starts. JobBench is the first
/// (`refine::JobBench`).
pub trait Benchmark: Sync {
    fn id(&self) -> &'static str;
    fn name(&self) -> &'static str;
    fn note(&self) -> &'static str;
    /// Its tasks, each with its size and its measured cost per rollout when there is one.
    fn tasks(&self, state: &Shared) -> Vec<Value>;
    fn validate(&self, r: &Request) -> Result<()>;
    /// Counts, the expected cost by role and the shares of the limit.
    fn estimate(&self, state: &Shared, r: &Request) -> Value;
    /// Every condition for starting it (its runtime check), each with what it found.
    fn preconditions(&self, state: &Shared, r: &Request) -> Vec<Value>;
    /// (title, detail, subject, estimate, expected) of the run's approval, as things are now.
    fn proposal(&self, state: &Shared, r: &Request) -> Result<(String, String, Value, Value, f64)>;
    /// Reads the run's inputs now, uses the approval only if it covers exactly them (`wrap`
    /// puts the benchmark's subject inside the request's), and starts the run.
    fn start<'a>(&'a self, state: &'a Shared, r: &'a Request, improvement: Value, approval_id: &'a str, wrap: &'a (dyn Fn(Value) -> Value + Sync)) -> Boxed<'a, Run>;
    /// One of its runs, as a request's view shows it.
    fn run_view(&self, state: &Shared, run: &Run) -> Result<Value>;
}

pub fn benchmark(id: &str) -> Result<&'static dyn Benchmark> {
    match id {
        "jb" => Ok(&crate::refine::JobBench),
        "taskbench" => Ok(&crate::taskbench::TaskBench),
        other => match harness2_model::BENCHMARKS.iter().find(|b| b.0 == other) {
            Some(b) => bail!("{} is not supported yet: {}", b.1, b.3),
            None => bail!("unknown benchmark {}", shown(other)),
        },
    }
}

/// Every benchmark MROS knows, with its tasks when it can run: Harness²'s (JobBench's list,
/// which its refinement settings use too), then TaskBench, whose tasks come from a draft.
pub fn benchmarks(state: &Shared) -> Vec<Value> {
    let mut out: Vec<Value> = harness2_model::BENCHMARKS
        .iter()
        .map(|(id, name, supported, note)| match benchmark(id) {
            Ok(b) => json!({ "id": b.id(), "name": b.name(), "supported": true, "note": b.note(), "tasks": b.tasks(state) }),
            Err(_) => json!({ "id": id, "name": name, "supported": supported, "note": note, "tasks": [] }),
        })
        .collect();
    let t = &crate::taskbench::TaskBench;
    out.push(json!({ "id": t.id(), "name": t.name(), "supported": true, "note": t.note(), "tasks": [], "fromDraft": true }));
    out
}

/// A new request's fields until a client gives others: the refinement settings saved on
/// Harness Evolution, with every role but plugins editable.
pub fn defaults(state: &Shared) -> Request {
    let c = harness2_model::load(state);
    let (train, held) = harness2_model::split(&c);
    Request {
        benchmark: c.benchmark.clone(),
        profile_id: None,
        target_version_id: c.base_version_id.clone().filter(|v| !v.is_empty()),
        editable: DEFAULT_EDITABLE.iter().map(|r| r.to_string()).collect(),
        roles: Roles { executor: c.executor.clone(), improver: c.improver.clone(), judge: c.judge.clone() },
        tasks: Tasks { development: train.iter().map(|t| t.to_string()).collect(), held_out: held.iter().map(|t| t.to_string()).collect(), regression: vec![], exposed: vec![] },
        repeats: c.held_out_repeats,
        k: c.k,
        mode: c.mode.clone(),
        limits: Limits { usd: c.spend_limit_usd, wall_clock_minutes: c.wall_clock_minutes },
        allow_incomplete: c.allow_incomplete,
        contributor_opt_in: c.contributor_opt_in,
        frozen: None,
    }
}

/// Objects are merged key by key; anything else is replaced.
fn merge(base: &mut Value, patch: &Value) {
    match (base, patch) {
        (Value::Object(b), Value::Object(p)) => {
            for (key, value) in p {
                merge(b.entry(key.clone()).or_insert(Value::Null), value);
            }
        }
        (b, p) => *b = p.clone(),
    }
}

/// A request from a client's body, field by field over `defaults`. An unknown field is refused.
pub fn from_body(state: &Shared, body: &Value) -> Result<Request> {
    if !body.is_object() {
        bail!("an improvement request is a JSON object");
    }
    let mut merged = serde_json::to_value(defaults(state))?;
    merge(&mut merged, body);
    serde_json::from_value(merged).map_err(|e| anyhow::anyhow!("{e}"))
}

/// The request checked and frozen: a profile's request targets the version the profile runs now.
pub fn resolve(state: &Shared, mut r: Request) -> Result<Request> {
    let b = benchmark(&r.benchmark)?;
    if r.editable.is_empty() {
        bail!("name at least one role its candidates may change");
    }
    let mut seen = BTreeSet::new();
    for role in &r.editable {
        if !harness_registry::ROLES.contains(&role.as_str()) {
            bail!("{} is not a harness role (one of {})", shown(role), harness_registry::ROLES.join(", "));
        }
        if role == "plugin" {
            bail!("plugins cannot be editable: MROS never adopts a version with OpenCode plugins");
        }
        if !seen.insert(role.clone()) {
            bail!("{role} is listed twice");
        }
    }
    if let Some(profile) = r.profile_id.as_deref() {
        crate::profiles::checked_profile(state, profile)?;
        if r.target_version_id.is_none() {
            r.target_version_id = Some(crate::profiles::active(state, profile)?.context("the profile has no active harness")?.version_id);
        }
    }
    if let Some(id) = r.target_version_id.as_deref() {
        let reg = harness_registry::registry(state);
        let v = state.store.harness_version(id)?.with_context(|| format!("version {} not found", shown(id)))?;
        if !reg.version_verified(&v) {
            bail!("{} does not verify: it was changed outside MROS", v.name);
        }
        if reg.current_status(&v.id)?.is_some_and(|s| s.status == "rejected") {
            bail!("{} was rejected", v.name);
        }
    }
    b.validate(&r)?;
    Ok(r)
}

fn payload(i: &Improvement) -> String {
    format!(
        "improvement/1|{}|{}|{}|{}|{}|{}",
        i.id, i.benchmark, i.profile_id.as_deref().unwrap_or(""), i.target_version_id.as_deref().unwrap_or(""), approvals::subject_sha(&i.request), i.created_at
    )
}

fn run_payload(l: &ImprovementRun) -> String {
    format!("improvement-run/1|{}|{}|{}|{}", l.improvement_id, l.run_id, l.approval_id, l.at)
}

/// Makes the request. It must be one its benchmark can price now; asking for its approval is
/// separate (`approval_request`). A TaskBench request is made from a draft instead
/// (`taskbench::request_from_draft`), which freezes its tasks.
pub fn create(state: &Shared, body: &Value) -> Result<Improvement> {
    let r = from_body(state, body)?;
    if r.benchmark == "taskbench" || r.frozen.is_some() {
        bail!("a TaskBench request is made from a draft (`POST /api/drafts/{{id}}/request`), which freezes its tasks");
    }
    create_resolved(state, r)
}

/// TaskBench's: a request MROS built itself, its tasks frozen.
pub(crate) fn create_frozen(state: &Shared, r: Request) -> Result<Improvement> {
    if r.benchmark != "taskbench" || r.frozen.is_none() {
        bail!("only a TaskBench request with its frozen tasks is made this way");
    }
    create_resolved(state, r)
}

fn create_resolved(state: &Shared, r: Request) -> Result<Improvement> {
    let r = resolve(state, r)?;
    let b = benchmark(&r.benchmark)?;
    let _ = b.estimate(state, &r);
    let mut i = Improvement {
        id: new_id("imp"), benchmark: r.benchmark.clone(), profile_id: r.profile_id.clone(), target_version_id: r.target_version_id.clone(),
        request: serde_json::to_value(&r)?, created_at: now_ms(), signature: String::new(),
    };
    i.signature = integrity::sign(&state.secrets, &payload(&i))?;
    state.store.insert_improvement(&i)?;
    Ok(i)
}

/// The request, if it was made in MROS and is unchanged since.
pub fn load(state: &Shared, id: &str) -> Result<(Improvement, Request)> {
    let i = state.store.improvement(id)?.with_context(|| format!("improvement request {} not found", shown(id)))?;
    if !integrity::verify(&state.secrets, &payload(&i), Some(&i.signature)) {
        bail!("improvement request {} was changed outside MROS", i.id);
    }
    let r: Request = serde_json::from_value(i.request.clone()).context("its request cannot be read")?;
    if r.benchmark != i.benchmark || r.profile_id != i.profile_id || r.target_version_id != i.target_version_id {
        bail!("improvement request {} does not match its own record", i.id);
    }
    Ok((i, r))
}

/// The request's runs, oldest first; a link changed outside MROS is not one.
fn links(state: &Shared, id: &str) -> Result<Vec<ImprovementRun>> {
    Ok(state.store.improvement_runs(id)?.into_iter().filter(|l| integrity::verify(&state.secrets, &run_payload(l), Some(&l.signature))).collect())
}

fn approvals_for(state: &Shared, id: &str) -> Result<Vec<Approval>> {
    Ok(state.store.approvals_of_kind(APPROVAL_KIND)?.into_iter().filter(|a| a.subject["improvement"]["id"] == id).collect())
}

fn cancelled(state: &Shared, id: &str) -> Result<bool> {
    Ok(state.store.correlated_kinds(id)?.iter().any(|k| k == "improvement-cancelled"))
}

fn active_run(state: &Shared, id: &str) -> Result<Option<Run>> {
    for link in links(state, id)? {
        if let Some(run) = state.store.get_run(&link.run_id)?.filter(|r| matches!(r.status.as_str(), "queued" | "running")) {
            return Ok(Some(run));
        }
    }
    Ok(None)
}

/// What a run's approval covers: the request, exactly, and the run its benchmark would start.
fn wrap(i: &Improvement, r: &Request, run: Value) -> Value {
    json!({
        "improvement": {
            "id": i.id, "requestSha256": approvals::subject_sha(&i.request), "benchmark": i.benchmark,
            "profile": i.profile_id, "targetVersionId": i.target_version_id, "editable": r.editable,
        },
        "run": run,
    })
}

fn version_name(state: &Shared, id: Option<&str>) -> String {
    match id.and_then(|id| state.store.harness_version(id).ok().flatten()) {
        Some(v) => format!("“{}” ({})", v.name, v.digest.chars().take(12).collect::<String>()),
        None => "the benchmark's own base harness".into(),
    }
}

/// (title, detail, subject, estimate, expected, ceiling) of the approval for one run of it.
pub fn approval_request(state: &Shared, id: &str) -> Result<(String, String, Value, Value, f64, f64)> {
    let (i, r) = load(state, id)?;
    if cancelled(state, &i.id)? {
        bail!("this improvement request was cancelled");
    }
    let b = benchmark(&r.benchmark)?;
    let (_, detail, subject, estimate, expected) = b.proposal(state, &r)?;
    let target = version_name(state, i.target_version_id.as_deref());
    let profile = match r.profile_id.as_deref().and_then(|p| crate::profiles::definition(p).ok()) {
        Some(def) => format!(" for {}", def.name),
        None => String::new(),
    };
    let intro = format!(
        "Improvement request {}{profile}: improve {target} on {}. Its candidates may change only: {}. Harness²'s improver is not told this; a candidate that changes anything else gets no held-out rollouts and cannot be adopted through this request, so the run can end with nothing to adopt. Adopting a candidate needs an approval of its own.",
        i.id, b.name(), r.editable.join(", ")
    );
    Ok((format!("Improvement run: {target} on {}", b.name()), format!("{intro} {detail}"), wrap(&i, &r, subject), estimate, expected, r.limits.usd))
}

/// One start at a time: a request has at most one run going.
static STARTING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// Starts one run of the request under its approval.
pub async fn start(state: &Shared, id: &str, approval_id: &str) -> Result<Run> {
    let _one = STARTING.lock().await;
    let (i, r) = load(state, id)?;
    if cancelled(state, &i.id)? {
        bail!("this improvement request was cancelled");
    }
    if let Some(run) = active_run(state, &i.id)? {
        bail!("its run {} has not finished", run.id);
    }
    if let Some(profile) = r.profile_id.as_deref() {
        crate::profiles::checked_profile(state, profile)?;
    }
    let b = benchmark(&r.benchmark)?;
    let improvement = json!({ "id": i.id, "editable": editable_spec(&r.editable) });
    let wrapped = |run: Value| wrap(&i, &r, run);
    let run = b.start(state, &r, improvement, approval_id, &wrapped).await?;
    let mut link = ImprovementRun { improvement_id: i.id.clone(), run_id: run.id.clone(), approval_id: approval_id.into(), at: now_ms(), signature: String::new() };
    link.signature = integrity::sign(&state.secrets, &run_payload(&link))?;
    state.store.link_improvement_run(&link)?;
    // A run that ended before it was linked was imported unchecked: check it now.
    if state.store.harness_import(&run.id)?.is_some() {
        after_import(state, &run.id);
    }
    Ok(run)
}

/// Stops its run, if one is going, and withdraws its approvals not yet used. A cancelled
/// request cannot start again.
pub async fn cancel(state: &Shared, id: &str) -> Result<Option<Run>> {
    let (i, _) = load(state, id)?;
    let run = match active_run(state, &i.id)? {
        Some(run) => Some(crate::runs::cancel(state, &run.id).await?),
        None => None,
    };
    for a in approvals_for(state, &i.id)? {
        match a.status.as_str() {
            "pending" => {
                state.store.decide_approval(&a.id, false, None)?;
            }
            "approved" => {
                state.store.revoke_approval(&a.id)?;
                crate::gateway::revoke_for_approval(state, &a.id);
                let _ = integrity::add_revoked(&state.secrets, &a.id);
            }
            _ => {}
        }
    }
    state.store.record_event("improvement-cancelled", "user", &EventIds { correlation_id: Some(i.id.clone()), ..Default::default() }, &json!({}), None, None)?;
    Ok(run)
}

// ---------- what the candidates changed

/// What `after` changed from `before`, by role, and the roles among them that `editable`
/// does not allow.
pub fn verdict(before: &[Component], after: &[Component], editable: &[String]) -> Value {
    let old: BTreeMap<&str, &Component> = before.iter().map(|c| (c.path.as_str(), c)).collect();
    let new: BTreeMap<&str, &Component> = after.iter().map(|c| (c.path.as_str(), c)).collect();
    let paths: BTreeSet<&str> = old.keys().chain(new.keys()).copied().collect();
    let (mut changed, mut roles) = (vec![], BTreeSet::new());
    for path in paths {
        let (a, b) = (old.get(path).copied(), new.get(path).copied());
        if a.zip(b).is_some_and(|(a, b)| a.sha256 == b.sha256 && a.role == b.role) {
            continue;
        }
        for c in [a, b].into_iter().flatten() {
            roles.insert(c.role.as_str());
        }
        changed.push(json!({ "path": path, "role": b.or(a).map(|c| c.role.as_str()), "status": match (a, b) { (None, _) => "added", (_, None) => "removed", _ => "changed" } }));
    }
    let outside: Vec<&str> = roles.iter().copied().filter(|role| !editable.iter().any(|e| e == role)).collect();
    json!({ "ok": outside.is_empty(), "roles": roles, "outside": outside, "changed": changed })
}

/// What the run's adoption step needs to check a candidate without a copy of MROS's code:
/// the roles allowed, and the role of each path in Harness²'s OpenCode layout.
pub fn editable_spec(editable: &[String]) -> Value {
    let mut spec = harness_registry::opencode_layout();
    spec["roles"] = json!(editable);
    spec
}

/// The version a run's candidates were built from: its one base, or the request's target.
fn run_base(origins: &[crate::store::HarnessOrigin], target: Option<&str>) -> Option<String> {
    let bases: BTreeSet<&str> = origins.iter().filter(|o| o.kind == "base").map(|o| o.version_id.as_str()).collect();
    match bases.len() {
        1 => bases.first().map(|b| b.to_string()),
        _ => target.map(String::from),
    }
}

/// Each candidate of one of the request's runs: where it came from, its status and held-out
/// scores, and what it changed against the version it was built from, checked against the request.
fn run_candidates(state: &Shared, i: &Improvement, r: &Request, run_id: &str) -> Result<Vec<Value>> {
    let reg = harness_registry::registry(state);
    let origins: Vec<_> = state.store.harness_origins(None, Some(run_id))?.into_iter().filter(|o| reg.origin_verified(o)).collect();
    let base_id = run_base(&origins, i.target_version_id.as_deref());
    let base = base_id.as_deref().map(|id| state.store.harness_version(id)).transpose()?.flatten().filter(|b| reg.version_verified(b));
    let before = base.as_ref().map(|b| components_of(&b.manifest)).transpose()?;
    let mut out = vec![];
    for o in origins.iter().filter(|o| o.kind != "base") {
        let Some(v) = state.store.harness_version(&o.version_id)? else { continue };
        let verdict = match &before {
            Some(before) => verdict(before, &components_of(&v.manifest)?, &r.editable),
            None => json!({ "ok": null, "reason": "the version it was built from is not in the registry, so what it changed is unknown" }),
        };
        let status = reg.current_status(&v.id)?.map(|s| s.status);
        let verified = reg.version_verified(&v);
        let evaluations = state.store.harness_evaluations(&v.id)?;
        let held_out: Vec<Value> = evaluations.iter()
            .filter(|e| e.kind == "held-out" && e.run_id == run_id)
            .map(|e| json!({ "n": e.n, "meanPoints": e.metrics["meanPoints"], "difference": e.metrics["difference"], "criteriaDifference": e.metrics["criteriaDifference"], "baselineVersionId": e.baseline_version_id,
                             "benchmark": e.metrics["benchmark"], "passed": e.metrics["passed"], "failed": e.metrics["failed"], "unavailable": e.metrics["unavailable"], "base": e.metrics["base"], "complete": e.metrics["complete"] }))
            .collect();
        // TaskBench's repair and regression counts for it (R1.4b), beside its held-out ones.
        let taskbench: serde_json::Map<String, Value> = evaluations.iter()
            .filter(|e| e.run_id == run_id && matches!(e.kind.as_str(), "repair" | "regression" | "exposed"))
            .map(|e| (e.kind.clone(), json!({ "n": e.metrics["n"], "passed": e.metrics["passed"], "failed": e.metrics["failed"], "unavailable": e.metrics["unavailable"], "validReports": e.metrics["validReports"], "base": e.metrics["base"], "complete": e.metrics["complete"] })))
            .collect();
        let adoptable = i.profile_id.is_some() && verdict["ok"] == true && status.as_deref() == Some("evaluated") && verified;
        out.push(json!({
            "versionId": v.id, "name": v.name, "digest": v.digest, "runId": run_id, "task": o.task, "mode": o.mode, "stage": o.stage, "kind": o.kind,
            "accepted": o.accepted, "adopted": o.adopted, "status": status, "verified": verified, "builtOn": base_id, "verdict": verdict,
            "heldOut": held_out, "taskbench": taskbench, "adoptable": adoptable,
        }));
    }
    Ok(out)
}

fn candidates(state: &Shared, i: &Improvement, r: &Request) -> Result<Vec<Value>> {
    let mut out = vec![];
    for link in links(state, &i.id)? {
        out.extend(run_candidates(state, i, r, &link.run_id)?);
    }
    Ok(out)
}

/// After a linked run's import: each candidate version it produced that changes a role its
/// request does not allow is recorded as refused for the request, with the reason. The
/// registry's own status is left as it is: the verdict belongs to the request, since the same
/// files can be allowed under another (versions are their content). It is computed from the
/// signed request and the versions' manifests, so it is the same however often it is asked;
/// it is recorded once per run.
pub fn after_import(state: &Shared, run_id: &str) {
    if let Err(e) = check_run(state, run_id) {
        let _ = state.store.record_event("improvement-check-failed", "mros", &EventIds::run(run_id), &json!({}), None, Some(&format!("{e:#}")));
    }
}

fn check_run(state: &Shared, run_id: &str) -> Result<()> {
    let Some(link) = state.store.improvement_of_run(run_id)? else { return Ok(()) };
    if !integrity::verify(&state.secrets, &run_payload(&link), Some(&link.signature)) {
        bail!("the run's link to its improvement request was changed outside MROS");
    }
    if !state.store.list_events(Some(run_id), None, Some("improvement-checked"), None, 1)?.is_empty() {
        return Ok(());
    }
    let (i, r) = load(state, &link.improvement_id)?;
    state.store.harness_import(run_id)?.context("the run is not imported")?;
    // Two stages can be one version: each version is checked once.
    let mut seen = BTreeSet::new();
    let candidates: Vec<Value> = run_candidates(state, &i, &r, run_id)?.into_iter().filter(|c| seen.insert(c["versionId"].as_str().unwrap_or_default().to_string())).collect();
    let mut refused = 0;
    for c in candidates.iter().filter(|c| c["verdict"]["ok"] == false) {
        let outside: Vec<&str> = c["verdict"]["outside"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
        let paths: Vec<&str> = c["verdict"]["changed"].as_array().into_iter().flatten().filter(|f| f["role"].as_str().is_some_and(|role| outside.contains(&role))).filter_map(|f| f["path"].as_str()).take(5).collect();
        let reason = format!("changes {} ({}), which improvement request {} does not let its candidates change; it allows {}", outside.join(", "), paths.join(", "), i.id, r.editable.join(", "));
        let ids = EventIds { correlation_id: Some(i.id.clone()), run_id: Some(run_id.into()), harness_version_id: c["versionId"].as_str().map(String::from), ..Default::default() };
        state.store.record_event("improvement-candidate-refused", "mros", &ids, &json!({ "version": c["versionId"], "reason": reason }), None, None)?;
        refused += 1;
    }
    let ids = EventIds { correlation_id: Some(i.id.clone()), run_id: Some(run_id.into()), ..Default::default() };
    state.store.record_event("improvement-checked", "mros", &ids, &json!({ "candidates": candidates.len(), "refused": refused }), None, None)?;
    Ok(())
}

// ---------- the adoption handoff (H3)

/// A candidate of this request, for its profile: without an approval, the H3 adoption
/// approval to ask for; with one, the adoption itself.
pub enum Handoff {
    Ask((String, String, Value)),
    Adopted(crate::store::HarnessAdoption),
}

pub fn adopt(state: &Shared, id: &str, version_id: &str, approval_id: Option<&str>) -> Result<Handoff> {
    let (i, r) = load(state, id)?;
    let profile = i.profile_id.as_deref().context("this improvement request names no agent profile, so nothing is adopted through it")?;
    let candidate = candidates(state, &i, &r)?.into_iter().find(|c| c["versionId"] == version_id).context("that version is not a candidate of this improvement request")?;
    if candidate["verdict"]["ok"] != true {
        let outside: Vec<&str> = candidate["verdict"]["outside"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
        match outside.is_empty() {
            true => bail!("what {} changed cannot be checked: {}", candidate["name"].as_str().unwrap_or(""), candidate["verdict"]["reason"].as_str().unwrap_or("")),
            false => bail!("{} changes {}, which this request does not let its candidates change", candidate["name"].as_str().unwrap_or(""), outside.join(", ")),
        }
    }
    match approval_id {
        None => {
            let (title, mut detail, subject) = crate::profiles::adoption_request(state, profile, version_id)?;
            // A TaskBench candidate's card states its evidence (R1.4c): the subject, what the
            // approval covers, stays the adoption's own.
            if r.benchmark == "taskbench" {
                if let Some(run) = candidate["runId"].as_str() {
                    detail.push_str(&crate::taskbench::adoption_evidence(state, &r, version_id, run)?);
                }
            }
            Ok(Handoff::Ask((title, detail, subject)))
        }
        Some(approval_id) => {
            let approval = state.store.get_approval(approval_id)?.context("approval not found")?;
            if approval.subject["version"] != version_id {
                bail!("this approval is for another version");
            }
            Ok(Handoff::Adopted(crate::profiles::adopt(state, profile, approval_id)?))
        }
    }
}

// ---------- views

/// Where a request stands: running, cancelled, approved (ready to start), awaiting approval,
/// ended (its last run finished), or a draft with nothing asked yet.
fn status(state: &Shared, i: &Improvement, runs: &[Run], approvals: &[Approval]) -> Result<&'static str> {
    Ok(if runs.iter().any(|r| matches!(r.status.as_str(), "queued" | "running")) {
        "running"
    } else if cancelled(state, &i.id)? {
        "cancelled"
    } else if approvals.iter().any(|a| a.status == "approved") {
        "approved"
    } else if approvals.iter().any(|a| a.status == "pending") {
        "awaiting-approval"
    } else if !runs.is_empty() {
        "ended"
    } else {
        "draft"
    })
}

fn summary(state: &Shared, i: &Improvement, r: &Request) -> Result<Value> {
    let runs: Vec<Run> = links(state, &i.id)?.iter().filter_map(|l| state.store.get_run(&l.run_id).ok().flatten()).collect();
    let approvals = approvals_for(state, &i.id)?;
    let spent: f64 = runs.iter().filter_map(|run| run.manifest["refinement"]["approvalId"].as_str()).filter_map(|a| state.store.get_approval(a).ok().flatten()).map(|a| a.spent_usd).sum();
    Ok(json!({
        "id": i.id, "benchmark": i.benchmark, "profileId": i.profile_id, "targetVersionId": i.target_version_id, "createdAt": i.created_at,
        "target": version_name(state, i.target_version_id.as_deref()), "editable": r.editable, "status": status(state, i, &runs, &approvals)?,
        "runIds": runs.iter().map(|run| run.id.clone()).collect::<Vec<_>>(), "spentUsd": spent, "limitUsd": r.limits.usd,
        // A TaskBench request's draft (R1.4): the draft's view lists the requests made from it.
        "draft": r.frozen.as_ref().and_then(|f| f["draft"].as_str()),
    }))
}

/// Every request, newest first, and the refinement runs made before requests existed.
pub fn list(state: &Shared) -> Result<Value> {
    let mut items = vec![];
    for i in state.store.list_improvements()? {
        items.push(match load(state, &i.id) {
            Ok((i, r)) => summary(state, &i, &r)?,
            Err(e) => json!({ "id": i.id, "verified": false, "problem": format!("{e:#}") }),
        });
    }
    let mut earlier = vec![];
    for run in crate::refine::runs(state)? {
        if state.store.improvement_of_run(&run.id)?.is_none() {
            earlier.push(crate::refine::run_view(state, &run)?);
        }
    }
    Ok(json!({ "improvements": items, "earlierRuns": earlier }))
}

/// One request in full: its request, status, approvals, runs, candidates with their checks,
/// and what it has spent.
pub fn detail(state: &Shared, id: &str) -> Result<Value> {
    let (i, r) = load(state, id)?;
    let b = benchmark(&r.benchmark)?;
    let mut runs = vec![];
    for link in links(state, &i.id)? {
        if let Some(run) = state.store.get_run(&link.run_id)? {
            let mut v = b.run_view(state, &run)?;
            // I1.8: its outcome, in the taxonomy's words.
            v["outcomeWord"] = crate::explore::outcome_word(state, &run);
            runs.push(v);
        }
    }
    let profile = r.profile_id.as_deref().and_then(|p| crate::profiles::definition(p).ok()).map(|d| json!({ "id": d.id, "name": d.name }));
    Ok(json!({
        "improvement": summary(state, &i, &r)?, "request": r, "verified": true, "profile": profile,
        "approvals": approvals_for(state, &i.id)?, "runs": runs, "candidates": candidates(state, &i, &r)?,
        "pause": "not supported: Harness² resumes only from its own run store, at the same container paths; cancel, then make a new request",
    }))
}

/// A draft request checked and priced without making it.
pub fn preview(state: &Shared, body: &Value) -> Value {
    let r = match from_body(state, body) {
        Ok(r) => r,
        Err(e) => return json!({ "request": null, "valid": format!("{e:#}") }),
    };
    let resolved = resolve(state, r.clone());
    let r = resolved.as_ref().cloned().unwrap_or(r);
    let valid = resolved.err().map(|e| format!("{e:#}"));
    match benchmark(&r.benchmark) {
        Ok(b) => {
            let mut preconditions = b.preconditions(state, &r);
            if let Some(p) = r.profile_id.as_deref() {
                let check = crate::profiles::checked_profile(state, p);
                preconditions.insert(0, json!({ "id": "profile", "ok": check.is_ok(), "detail": match check { Ok(profile) => format!("for {}; it runs {} now", profile.name, version_name(state, r.target_version_id.as_deref())), Err(e) => e.to_string() } }));
            }
            json!({ "request": r, "valid": valid, "estimate": b.estimate(state, &r), "preconditions": preconditions, "roles": harness_registry::ROLES })
        }
        Err(e) => json!({ "request": r, "valid": valid.unwrap_or_else(|| e.to_string()), "estimate": null, "preconditions": [], "roles": harness_registry::ROLES }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn c(role: &str, path: &str, sha: &str) -> Component {
        Component { role: role.into(), path: path.into(), sha256: sha.into(), bytes: 1 }
    }

    #[test]
    fn a_verdict_names_each_changed_role_and_the_ones_not_allowed() {
        let base = vec![c("guardrails", "guardrails.md", "a"), c("system-prompt", "system-prompt.md", "b"), c("skill", "skills/README.md", "c")];
        let same = verdict(&base, &base, &["skill".into()]);
        assert_eq!((same["ok"].clone(), same["roles"].clone()), (json!(true), json!([])), "no change is allowed under any list");
        let mut edited = base.clone();
        edited[0].sha256 = "a2".into();
        edited.push(c("skill", "skills/x/SKILL.md", "d"));
        let v = verdict(&base, &edited, &["skill".into()]);
        assert_eq!((v["ok"].clone(), v["roles"].clone(), v["outside"].clone()), (json!(false), json!(["guardrails", "skill"]), json!(["guardrails"])), "{v}");
        let paths: Vec<&str> = v["changed"].as_array().unwrap().iter().map(|f| f["path"].as_str().unwrap()).collect();
        assert_eq!(paths, ["guardrails.md", "skills/x/SKILL.md"]);
        assert_eq!(verdict(&base, &edited, &["skill".into(), "guardrails".into()])["ok"], true);
        // A removed file counts as a change of its role.
        let removed = verdict(&base, &base[1..], &["skill".into()]);
        assert_eq!((removed["outside"].clone(), removed["changed"][0]["status"].clone()), (json!(["guardrails"]), json!("removed")));
    }

    #[test]
    fn the_driver_is_given_the_registrys_own_layout() {
        let spec = editable_spec(&["skill".into()]);
        assert_eq!(spec["roles"], json!(["skill"]));
        let files = spec["files"].as_array().unwrap();
        assert!(files.contains(&json!(["systemprompt.md", "system-prompt"])) && files.contains(&json!(["guardrails.md", "guardrails"])), "{spec}");
        assert!(spec["folders"].as_array().unwrap().contains(&json!(["plugin/", "plugin"])), "{spec}");
        // Each layout path maps to the role the registry gives it on import.
        for entry in files.iter().chain(spec["folders"].as_array().unwrap()) {
            let (path, role) = (entry[0].as_str().unwrap(), entry[1].as_str().unwrap());
            let probe = if path.ends_with('/') { format!("{path}x.md") } else { path.to_string() };
            let tree: harness_registry::Tree = [(probe, b"x".to_vec())].into_iter().collect();
            assert_eq!(harness_registry::from_opencode_tree(&tree).unwrap()[0].0.role, role, "{path}");
        }
    }

    #[test]
    fn merging_a_body_replaces_values_and_merges_objects() {
        let mut base = json!({ "a": 1, "roles": { "executor": { "model": "m", "provider": "meta" } }, "tasks": { "development": ["x"] } });
        merge(&mut base, &json!({ "roles": { "executor": { "model": "n" } }, "tasks": { "development": ["y", "z"] }, "b": true }));
        assert_eq!(base, json!({ "a": 1, "b": true, "roles": { "executor": { "model": "n", "provider": "meta" } }, "tasks": { "development": ["y", "z"] } }));
    }
}

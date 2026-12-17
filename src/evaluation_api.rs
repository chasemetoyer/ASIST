//! R1.0a: the evaluation API, which answers a rollout's `orx` from its turn's snapshot.
//!
//! It is a new way from candidate code into the Mac, so it is built for that:
//! - **Its own listener** on loopback, never the production agent API, with `orx`'s routes
//!   only (`/agent/v1/…`). Anything else is not found.
//! - **A token per rollout** (`mros_ev_…`), scoped to one turn's snapshot and disarmed when the
//!   rollout ends. A production token is not one, and one of these is not a production token.
//! - **Requests of at most 2 MB**, as production's.
//! - **Answers from the snapshot only,** rendered by the production agent API's own functions
//!   (`agent_api::render_*`):
//!   - its project, experiments and runs, logs and metrics, and what the objective had used, as
//!     they were at the turn's start;
//!   - its pinned skills and its guide, by the turn's harness version and its mandate (neither changes),
//!     with the rollout's own folders.
//!
//!   Where the snapshot was cut (its run list, a log's start), the answer says so rather than
//!   being silently shorter.
//! - **Literature** is replayed from the objective's recorded answers, never queried (R2.8): a
//!   request identical to one any of its turns made is answered as it was; any other reads "not
//!   recorded". One production would refuse (a service its mandate doesn't allow, words that look
//!   like a credential) is refused first, in production's words. The mandate's limit on queries
//!   isn't replayed: a replay never queries a service.
//! - **Research records** (R2.8) are answered from what the objective had when the turn started
//!   (its snapshot's capture), and the rollout's writes are checked and verified as production's
//!   are, against that and its own, into its own store: never MROS's, never its judge.
//! - **A change** (making an experiment, a run, a wait, a follow-up) is refused: an evaluation runs
//!   none yet. Each refusal, and each literature request with no recorded answer, is counted.
//! - **Every request and answer** is the rollout's own record: never a production event (a skill
//!   load) or a turn's observation.
use crate::agent_api::{self, text, ExpView, Opts, OriginState};
use crate::server::Shared;
use anyhow::{bail, Context, Result};
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Extension, Router};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

/// What a rollout's token answers from: one turn's start.
pub struct Turn {
    pub rollout: String,
    pub assignment: String,
    ticket: crate::engine::db::Ticket,
    mandate: crate::engine::db::Mandate,
    project: Option<(String, String)>,
    experiments: Vec<(crate::store::Experiment, OriginState, Option<Value>)>,
    runs: Vec<crate::store::Run>,
    runs_cut: bool,
    /// Each run's log as recorded: its size, where the kept part starts, its text.
    logs: BTreeMap<String, Option<(u64, u64, Vec<u8>)>>,
    compute: (u64, u64),
    catalog: std::result::Result<Option<(String, Vec<crate::skills::Package>)>, String>,
    run_minutes: u64,
    literature: Vec<String>,
    /// The workspace and run outputs' folder, as the rollout's agent finds them.
    workspace: String,
    outputs: String,
    /// The objective's recorded literature answers: a request's path and query → its status and
    /// its answer's hash in the blob store.
    library: BTreeMap<String, (u16, String)>,
    /// R2.8: its objective's research as of the turn's start, or why there is none; and the
    /// rollout's own records.
    research: std::result::Result<crate::research::Replay, String>,
    own: Mutex<Vec<crate::research::Record>>,
    /// The rollout's own record: each request and answer, the refused changes, the literature it
    /// had no answer for.
    record: Mutex<Vec<Value>>,
    refused: Mutex<usize>,
    unrecorded: Mutex<usize>,
}

/// Armed tokens: their hash → the turn they answer from.
static LIVE: Mutex<BTreeMap<String, Arc<Turn>>> = Mutex::new(BTreeMap::new());

fn sha(s: &str) -> String {
    crate::gateway::sha256_hex(s.as_bytes())
}

/// For redaction: every armed evaluation token.
pub fn live_tokens() -> Vec<(String, String)> {
    LIVE.lock().map(|l| l.values().map(|t| ("MROS_AGENT_TOKEN".to_string(), t.token_shown())).collect()).unwrap_or_default()
}

impl Turn {
    fn token_shown(&self) -> String {
        TOKENS.lock().unwrap().get(&self.rollout).cloned().unwrap_or_default()
    }
}

/// A rollout's token, by its rollout (for redaction and disarming).
static TOKENS: Mutex<BTreeMap<String, String>> = Mutex::new(BTreeMap::new());

/// Arms a token for `rollout` that answers from `assignment`'s snapshot, with the rollout's own
/// `workspace` and `outputs` folders: the token.
pub fn arm(state: &Shared, rollout: &str, assignment: &str, workspace: &str, outputs: &str) -> Result<String> {
    let body = crate::snapshots::snapshot_of(state, assignment)?.context("the turn predates turn recording: it has no snapshot")?;
    if let Some(e) = body["error"].as_str() {
        bail!("the turn's snapshot failed: {e}");
    }
    let version = body["version"].as_u64().unwrap_or(1);
    if version < crate::snapshots::VERSION {
        bail!("the turn's snapshot is version {version}: the evaluation API answers from version {} on", crate::snapshots::VERSION);
    }
    let rows: Value = serde_json::from_slice(&crate::snapshots::blobs().get(body["rows"]["sha256"].as_str().context("the snapshot has no rows")?)?)?;
    let ticket_id = body["ids"]["ticket"].as_str().context("the snapshot names no ticket")?;
    let (ticket, mandate, turn_version) = state.store.read(|c| {
        let t = crate::engine::verified_ticket(state, c, ticket_id)?;
        let m = crate::engine::verified_mandate(state, c, &t.mandate_id)?;
        // The version the turn ran, as production's agent API read it from the turn's grant:
        // after an amendment (R1.5), not its ticket row's.
        let a = crate::engine::verified_assignment(state, c, assignment)?;
        if a.ticket_id != t.id {
            bail!("the snapshot names another ticket than its turn's");
        }
        Ok((t, m, a.harness_version_id))
    })?;
    let mut experiments = vec![];
    for e in rows["experiments"].as_array().into_iter().flatten() {
        let state_of: OriginState = serde_json::from_value(e["originState"].clone()).context("an experiment without its origin's state")?;
        let row: crate::store::Experiment = serde_json::from_value(e.clone())?;
        let origin = (state_of == OriginState::Verified).then(|| e["origin"].clone());
        experiments.push((row, state_of, origin));
    }
    let runs: Vec<crate::store::Run> = serde_json::from_value(rows["runs"].clone())?;
    let mut logs = BTreeMap::new();
    for (run, log) in rows["logs"].as_object().into_iter().flatten() {
        let kept = match (log["sha256"].as_str(), log["bytes"].as_u64(), log["from"].as_u64()) {
            (Some(sha), Some(bytes), Some(from)) => Some((bytes, from, crate::snapshots::blobs().get(sha)?)),
            _ => None,
        };
        logs.insert(run.clone(), kept);
    }
    let project = rows["project"]["id"].as_str().map(|id| (id.to_string(), rows["project"]["name"].as_str().unwrap_or_default().to_string()));
    let compute = (rows["compute"]["runsRequested"].as_u64().unwrap_or(0), rows["compute"]["experimentsMade"].as_u64().unwrap_or(0));
    // Its pinned skills, by the turn's harness version, as `agent_api::pinned` reads them.
    let catalog = (|| -> Result<Option<(String, Vec<crate::skills::Package>)>> {
        let Some(v) = turn_version.as_deref() else { return Ok(None) };
        let Some(version) = state.store.harness_version(v)? else { return Ok(None) };
        let Some(id) = version.manifest["settings"]["skills"]["catalog"].as_str() else { return Ok(None) };
        let Some(c) = crate::skills::catalog(state, Some(id))? else { return Ok(None) };
        let packages = crate::skills::packages_of(state, &c)?;
        Ok(Some((c.id, packages)))
    })()
    .map_err(|e| format!("{e:#}"));
    // R2.8: the literature answers a replay gives: this turn's own as it got them (a failed
    // service's too), then any other its objective's turns got answered.
    let mut library = BTreeMap::new();
    let literature = |o: &Value| o["method"] == "GET" && o["path"].as_str().is_some_and(|p| p.starts_with("/agent/v1/literature/"));
    for o in crate::snapshots::observations_of(state, assignment, false)?.iter().filter(|o| literature(o)) {
        if let (Some(path), Some(sha)) = (o["path"].as_str(), o["answerSha256"].as_str()) {
            library.entry(path.to_string()).or_insert((o["status"].as_u64().unwrap_or(200) as u16, sha.to_string()));
        }
    }
    let tree = state.store.read(|c| crate::engine::db::tree(c, &ticket.root_id))?;
    for t in &tree {
        for x in state.store.read(|c| crate::engine::db::assignments_of(c, &t.id))? {
            for o in crate::snapshots::observations_of(state, &x.id, false)?.iter().filter(|o| literature(o) && o["status"] == 200) {
                if let (Some(path), Some(sha)) = (o["path"].as_str(), o["answerSha256"].as_str()) {
                    library.entry(path.to_string()).or_insert((200u16, sha.to_string()));
                }
            }
        }
    }
    // R2.8: its research as of its start. A research turn whose snapshot captured none can't be
    // replayed: its criteria would be scored against records it never saw.
    let researched = ticket.checks.as_array().into_iter().flatten().any(|c| c["kind"] == "research");
    let research = match body.get("research").filter(|c| c["at"].is_i64()) {
        Some(capture) => crate::research::replay_of(state, assignment, capture, rollout).map_err(|e| format!("{e:#}")),
        None if researched => bail!("the turn's snapshot captured no research records (it predates R2.8), so its research criteria can't be replayed"),
        None => Err("the turn's snapshot captured no research records (it predates R2.8)".to_string()),
    };
    if researched {
        if let Err(e) = &research {
            bail!("its research can't be replayed: {e}");
        }
    }
    let turn = Turn {
        rollout: rollout.to_string(),
        assignment: assignment.to_string(),
        project,
        experiments,
        runs,
        runs_cut: rows["runsCut"].as_bool().unwrap_or(false),
        logs,
        compute,
        catalog,
        run_minutes: crate::engine::agent::run_seconds(state, &ticket.id) / 60,
        literature: agent_api::literature_named(&crate::engine::agent::literature_allowed(&mandate)),
        workspace: workspace.to_string(),
        outputs: outputs.to_string(),
        library,
        research,
        own: Mutex::new(vec![]),
        record: Mutex::new(vec![]),
        refused: Mutex::new(0),
        unrecorded: Mutex::new(0),
        ticket,
        mandate,
    };
    let token = format!("mros_ev_{}{}", uuid::Uuid::new_v4().simple(), uuid::Uuid::new_v4().simple());
    TOKENS.lock().unwrap().insert(rollout.to_string(), token.clone());
    LIVE.lock().unwrap().insert(sha(&token), Arc::new(turn));
    Ok(token)
}

/// Disarms `rollout`'s token: what it recorded.
pub fn disarm(rollout: &str) -> Value {
    let token = TOKENS.lock().unwrap().remove(rollout);
    let turn = token.and_then(|t| LIVE.lock().unwrap().remove(&sha(&t)));
    match turn {
        Some(t) => json!({ "assignment": t.assignment, "answers": t.record.lock().unwrap().clone(), "refused": *t.refused.lock().unwrap(), "unrecorded": *t.unrecorded.lock().unwrap(), "research": { "records": t.own.lock().unwrap().clone() } }),
        None => json!({ "answers": [], "refused": 0, "unrecorded": 0, "research": { "records": [] } }),
    }
}

/// What an armed rollout has recorded so far.
pub fn record_of(rollout: &str) -> Option<Value> {
    let token = TOKENS.lock().unwrap().get(rollout).cloned()?;
    let turn = LIVE.lock().unwrap().get(&sha(&token)).cloned()?;
    let answers = turn.record.lock().unwrap().clone();
    let (refused, unrecorded) = (*turn.refused.lock().unwrap(), *turn.unrecorded.lock().unwrap());
    let own = turn.own.lock().unwrap().clone();
    Some(json!({ "assignment": turn.assignment, "answers": answers, "refused": refused, "unrecorded": unrecorded, "research": { "records": own } }))
}

/// The listener's port, made on first use: loopback only.
pub async fn port(state: &Shared) -> Result<u16> {
    static PORT: tokio::sync::OnceCell<u16> = tokio::sync::OnceCell::const_new();
    let state = state.clone();
    PORT.get_or_try_init(|| async move {
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await?;
        let port = listener.local_addr()?.port();
        tokio::spawn(async move {
            if let Err(e) = axum::serve(listener, router(state)).await {
                eprintln!("mros: the evaluation API stopped: {e}");
            }
        });
        Ok::<_, anyhow::Error>(port)
    })
    .await
    .copied()
}

fn router(state: Shared) -> Router {
    Router::new()
        .route("/agent/v1/guide", get(guide))
        .route("/agent/v1/skills", get(skills))
        .route("/agent/v1/skills/{name}", get(skill))
        .route("/agent/v1/projects", get(projects))
        .route("/agent/v1/project", get(project))
        .route("/agent/v1/runs", get(runs))
        .route("/agent/v1/runs/{id}/log", get(run_log))
        .route("/agent/v1/experiments", post(change))
        .route("/agent/v1/experiments/{id}", get(experiment_status))
        .route("/agent/v1/experiments/{id}/desc", get(get_desc).post(change))
        .route("/agent/v1/experiments/{id}/move", post(change))
        .route("/agent/v1/experiments/{id}/archive", post(change))
        .route("/agent/v1/experiments/{id}/unarchive", post(change))
        .route("/agent/v1/experiments/{id}/run", post(change))
        .route("/agent/v1/experiments/{id}/cancel", post(change))
        .route("/agent/v1/wait", post(change))
        .route("/agent/v1/metrics", get(metrics))
        .route("/agent/v1/compute", get(compute))
        .route("/agent/v1/spawn", post(change))
        .route("/agent/v1/literature/discover", get(literature))
        .route("/agent/v1/literature/paper", get(literature))
        .route("/agent/v1/literature/graph", get(literature))
        .route("/agent/v1/research/records", get(research_show).post(research_add))
        .route("/agent/v1/research/memory", get(research_memory))
        .route("/agent/v1/research/records/{id}/revise", post(research_revise))
        .route("/agent/v1/research/records/{id}/withdraw", post(research_withdraw))
        .layer(axum::middleware::from_fn_with_state(state.clone(), observe))
        .with_state(state)
}

const REQUEST_KEPT: usize = 2 << 20;
/// What the rollout's record keeps of an answer.
const ANSWER_KEPT: usize = 1 << 20;

/// Each request with an armed evaluation token: its turn for the route, and the request and
/// answer in the rollout's own record. Without one, a route answers as production's does to a
/// token that isn't armed.
async fn observe(State(s): State<Shared>, req: axum::extract::Request, next: axum::middleware::Next) -> Response {
    let token = req.headers().get("authorization").and_then(|v| v.to_str().ok()).and_then(|v| v.strip_prefix("Bearer ")).unwrap_or("").to_string();
    let turn = LIVE.lock().unwrap().get(&sha(&token)).cloned();
    let (mut parts, body) = req.into_parts();
    let Ok(bytes) = axum::body::to_bytes(body, REQUEST_KEPT).await else {
        return text(StatusCode::PAYLOAD_TOO_LARGE, "a request to MROS's agent API is at most 2 MB".into());
    };
    let method = parts.method.to_string();
    let path = parts.uri.path_and_query().map(|p| p.as_str().to_string()).unwrap_or_default();
    // I1.1a: production's check, in its words, before any handler: a candidate's credential-shaped
    // request is refused, and the rollout's record keeps only its redacted form.
    if let Some(t) = &turn {
        let secrets = s.redaction();
        if let Some(leak) = crate::credentials::leaks(&path, &bytes, &secrets) {
            let (kept_path, kept_body) = crate::credentials::redact_request(&path, &bytes, &secrets, &|v| crate::credentials::tag(&s.secrets, v));
            let answer = leak.refusal();
            let mut record = t.record.lock().unwrap();
            let seq = record.len() + 1;
            record.push(json!({ "seq": seq, "method": method, "path": kept_path, "status": StatusCode::BAD_REQUEST.as_u16(), "request": String::from_utf8_lossy(&kept_body), "answer": answer }));
            drop(record);
            return text(StatusCode::BAD_REQUEST, answer);
        }
    }
    if let Some(t) = &turn {
        parts.extensions.insert(t.clone());
    }
    let res = next.run(axum::extract::Request::from_parts(parts, axum::body::Body::from(bytes.clone()))).await;
    let Some(turn) = turn else { return res };
    let (head, answer) = res.into_parts();
    let answer = match axum::body::to_bytes(answer, usize::MAX).await {
        Ok(a) => a,
        Err(e) => return text(StatusCode::INTERNAL_SERVER_ERROR, format!("MROS could not answer: {e}")),
    };
    let mut record = turn.record.lock().unwrap();
    let seq = record.len() + 1;
    record.push(json!({
        "seq": seq, "method": method, "path": path, "status": head.status.as_u16(),
        "request": String::from_utf8_lossy(&bytes[..bytes.len().min(ANSWER_KEPT)]),
        "answer": String::from_utf8_lossy(&answer[..answer.len().min(ANSWER_KEPT)]),
    }));
    drop(record);
    Response::from_parts(head, axum::body::Body::from(answer))
}

/// The turn behind the request's token, or production's own refusal.
fn turn_of(t: Option<Extension<Arc<Turn>>>) -> Result<Arc<Turn>, Response> {
    t.map(|Extension(t)| t).ok_or_else(|| text(StatusCode::UNAUTHORIZED, "this orx's assignment has ended, or its token is not MROS's".into()))
}

/// That an answer would rest on what the snapshot didn't keep.
fn not_kept(what: &str) -> Response {
    text(StatusCode::NOT_FOUND, format!("not in this turn's snapshot: {what}"))
}

fn views(t: &Turn) -> Vec<ExpView<'_>> {
    t.experiments.iter().map(|(e, state, origin)| ExpView { e, origin: origin.clone(), state: *state }).collect()
}

fn experiment<'a>(t: &'a Turn, id: &str) -> Result<&'a (crate::store::Experiment, OriginState, Option<Value>), Response> {
    if t.project.is_none() {
        return Err(text(StatusCode::NOT_FOUND, "This assignment belongs to no project, so it has no experiments.".into()));
    }
    t.experiments.iter().find(|(e, ..)| e.id == id || e.slug == id).ok_or_else(|| text(StatusCode::NOT_FOUND, format!("this project has no experiment {}", crate::harness_registry::shown(id))))
}

/// A run of the turn's project, or why there is no answer: not the project's, or cut.
fn run<'a>(t: &'a Turn, id: &str) -> Result<&'a crate::store::Run, Response> {
    match t.runs.iter().find(|r| r.id == id) {
        Some(r) => Ok(r),
        None if t.runs_cut => Err(not_kept(&format!("only its project's most recent runs were recorded, and {} is not one of them", crate::harness_registry::shown(id)))),
        None => Err(agent_api::no_run(id)),
    }
}

async fn guide(t: Option<Extension<Arc<Turn>>>) -> Response {
    let t = match turn_of(t) {
        Ok(t) => t,
        Err(r) => return r,
    };
    let d = agent_api::GuideData {
        title: t.ticket.title.clone(),
        objective: t.ticket.objective.clone(),
        workspace: t.workspace.clone(),
        outputs: t.outputs.clone(),
        project_name: t.project.as_ref().map(|(_, name)| name.clone()),
        catalog: match &t.catalog {
            Ok(c) => Ok(c.as_ref().map(|(_, p)| p.len())),
            Err(e) => Err(e.clone()),
        },
        run_minutes: t.run_minutes,
        literature: t.literature.clone(),
    };
    text(StatusCode::OK, agent_api::render_guide(&d))
}

fn could_not_read(e: &str) -> Response {
    text(StatusCode::INTERNAL_SERVER_ERROR, format!("MROS could not answer: {e}"))
}

async fn skills(t: Option<Extension<Arc<Turn>>>, Query(o): Query<Opts>) -> Response {
    let t = match turn_of(t) {
        Ok(t) => t,
        Err(r) => return r,
    };
    match &t.catalog {
        Ok(None) => agent_api::render_skills(None, &o),
        Ok(Some((id, packages))) => agent_api::render_skills(Some((id, packages)), &o),
        Err(e) => could_not_read(e),
    }
}

async fn skill(t: Option<Extension<Arc<Turn>>>, Path(name): Path<String>, Query(o): Query<Opts>) -> Response {
    let t = match turn_of(t) {
        Ok(t) => t,
        Err(r) => return r,
    };
    match &t.catalog {
        // The load is in the rollout's own record (its answer), never a production event.
        Ok(c) => agent_api::render_skill(c.as_ref().map(|(_, p)| p.as_slice()), &name, &o).0,
        Err(e) => could_not_read(e),
    }
}

async fn projects(t: Option<Extension<Arc<Turn>>>, Query(o): Query<Opts>) -> Response {
    let t = match turn_of(t) {
        Ok(t) => t,
        Err(r) => return r,
    };
    agent_api::render_projects(t.project.as_ref().map(|(id, name)| (id.as_str(), name.as_str())), &o)
}

async fn project(t: Option<Extension<Arc<Turn>>>, Query(o): Query<Opts>) -> Response {
    let t = match turn_of(t) {
        Ok(t) => t,
        Err(r) => return r,
    };
    agent_api::render_project(t.project.as_ref().map(|(id, name)| (id.as_str(), name.as_str())), &views(&t), &t.ticket.id, &o)
}

async fn runs(t: Option<Extension<Arc<Turn>>>, Query(o): Query<Opts>) -> Response {
    let t = match turn_of(t) {
        Ok(t) => t,
        Err(r) => return r,
    };
    if t.project.is_none() {
        return agent_api::render_runs(None, &|_| vec![], &o);
    }
    let experiments: Vec<crate::store::Experiment> = t.experiments.iter().map(|(e, ..)| e.clone()).collect();
    // An experiment's runs, when the snapshot holds them all.
    if let Some(x) = o.experiment.as_deref().and_then(|x| experiments.iter().find(|e| e.id == x || e.slug == x)) {
        let kept = t.runs.iter().filter(|r| r.experiment_id == x.id).count() as i64;
        if t.runs_cut && kept < x.run_count {
            return not_kept(&format!("{} of experiment {}'s {} runs were recorded", kept, x.id, x.run_count));
        }
    }
    agent_api::render_runs(Some(&experiments), &|e| t.runs.iter().filter(|r| r.experiment_id == e.id).cloned().collect(), &o)
}

async fn run_log(t: Option<Extension<Arc<Turn>>>, Path(id): Path<String>, Query(o): Query<Opts>) -> Response {
    let t = match turn_of(t) {
        Ok(t) => t,
        Err(r) => return r,
    };
    if t.project.is_none() {
        return agent_api::no_run(&id);
    }
    if let Err(r) = run(&t, &id) {
        return r;
    }
    match t.logs.get(&id) {
        // A run with no log file: as production reads one.
        None => agent_api::render_log(&id, 0, 0, 0, "", &o),
        Some(None) => not_kept(&format!("run {id}'s log was not recorded (the turn's logs reached their limit)")),
        Some(Some((size, kept_from, text))) => {
            let start = agent_api::log_start(*size, o.from);
            if start < *kept_from {
                return not_kept(&format!("run {id}'s log is recorded from byte {kept_from} of {size}"));
            }
            let at = ((start - kept_from) as usize).min(text.len());
            let buf = &text[at..text.len().min(at + agent_api::LOG_SHOWN as usize)];
            // Redacted when it was recorded.
            let (log, from, to) = agent_api::span_of(buf, start, *size, o.from, &[]);
            agent_api::render_log(&id, *size, from, to, &log, &o)
        }
    }
}

async fn experiment_status(t: Option<Extension<Arc<Turn>>>, Path(id): Path<String>, Query(o): Query<Opts>) -> Response {
    let t = match turn_of(t) {
        Ok(t) => t,
        Err(r) => return r,
    };
    let (e, state, origin) = match experiment(&t, &id) {
        Ok(x) => x,
        Err(r) => return r,
    };
    let latest = match e.last_run_id.as_deref() {
        Some(r) => match run(&t, r) {
            Ok(run) => Some(run),
            Err(_) if t.runs_cut => return not_kept(&format!("experiment {}'s latest run was not recorded", e.id)),
            Err(_) => None,
        },
        None => None,
    };
    agent_api::render_experiment_status(&ExpView { e, origin: origin.clone(), state: *state }, latest, &t.ticket.id, &o)
}

async fn get_desc(t: Option<Extension<Arc<Turn>>>, Path(id): Path<String>) -> Response {
    let t = match turn_of(t) {
        Ok(t) => t,
        Err(r) => return r,
    };
    match experiment(&t, &id) {
        Ok((e, ..)) => agent_api::render_desc(e),
        Err(r) => r,
    }
}

async fn metrics(t: Option<Extension<Arc<Turn>>>, Query(o): Query<Opts>) -> Response {
    let t = match turn_of(t) {
        Ok(t) => t,
        Err(r) => return r,
    };
    let wanted = agent_api::wanted_runs(&o);
    if wanted.is_empty() {
        return agent_api::metrics_usage();
    }
    let mut found = vec![];
    for id in &wanted {
        let r = match run(&t, id) {
            Ok(r) => r,
            Err(resp) => return resp,
        };
        let Some((e, ..)) = t.experiments.iter().find(|(e, ..)| e.id == r.experiment_id) else {
            return agent_api::no_run(id);
        };
        found.push((r.clone(), e.slug.clone()));
    }
    agent_api::render_metrics(&found, &o)
}

async fn compute(t: Option<Extension<Arc<Turn>>>, Query(o): Query<Opts>) -> Response {
    let t = match turn_of(t) {
        Ok(t) => t,
        Err(r) => return r,
    };
    agent_api::render_compute(&agent_api::ComputeData::of(&t.mandate, t.compute.0, t.compute.1), &o)
}

/// A literature request: the turn's recorded answer to the same request, never a query.
/// What a replay says of a literature request no turn of its objective made: MROS's own words,
/// which a research criterion counts as the agent's effort, as a failed service's is.
pub const NOT_RECORDED: &str = "The turn being evaluated got no answer to this literature request, and an evaluation never queries a literature service.";

async fn literature(t: Option<Extension<Arc<Turn>>>, uri: axum::http::Uri) -> Response {
    let t = match turn_of(t) {
        Ok(t) => t,
        Err(r) => return r,
    };
    let key = uri.path_and_query().map(|p| p.as_str().to_string()).unwrap_or_default();
    if let Some(refusal) = refused_as_production(&t, &key) {
        return refusal;
    }
    match t.library.get(&key) {
        Some((status, sha)) => match crate::snapshots::blobs().get(sha) {
            Ok(body) => (StatusCode::from_u16(*status).unwrap_or(StatusCode::OK), [("content-type", "text/plain; charset=utf-8")], body).into_response(),
            Err(e) => text(StatusCode::INTERNAL_SERVER_ERROR, format!("MROS could not read its recorded answer: {e:#}")),
        },
        None => {
            *t.unrecorded.lock().unwrap() += 1;
            text(StatusCode::NOT_FOUND, NOT_RECORDED.into())
        }
    }
}

/// What production refuses before sending a literature query, in its words: a service its mandate
/// doesn't allow, and words that look like a credential. Never an answer, and never effort.
fn refused_as_production(t: &Turn, key: &str) -> Option<Response> {
    let url = reqwest::Url::parse(&format!("http://mros.invalid{key}")).ok()?;
    let param = |k: &str| url.query_pairs().find(|(n, _)| n == k).map(|(_, v)| v.to_string());
    let service = if url.path().starts_with("/agent/v1/literature/discover") {
        match crate::literature::service_of(&param("strategy").unwrap_or_default()) {
            Ok(s) => Some(s),
            Err(e) => return Some(text(StatusCode::BAD_REQUEST, format!("{e:#}"))),
        }
    } else if url.path().starts_with("/agent/v1/literature/graph") {
        Some("openalex")
    } else {
        None
    };
    if let Some(id) = service {
        if !crate::engine::agent::literature_allowed(&t.mandate).iter().any(|s| s == id) {
            let s = crate::literature::service(id)?;
            return Some(text(StatusCode::BAD_REQUEST, format!("{} ({}) isn't one of the literature services its mandate allows: ticking one is your choice, on a new objective", s.name, s.hosts.join(", "))));
        }
    }
    let asked = format!("{} {}", param("q").unwrap_or_default(), param("venue").unwrap_or_default());
    let findings = crate::scan::scan(&asked, false);
    if !findings.is_empty() {
        let rules: Vec<&str> = findings.iter().map(|f| f.rule.as_str()).collect();
        return Some(text(StatusCode::BAD_REQUEST, format!("MROS sends no such query: it looks like it holds a credential ({}). Nothing was sent.", rules.join(", "))));
    }
    None
}

// ---------- R2.8: research records, from the turn's start and into the rollout's own store

fn research_of(t: &Turn) -> Result<&crate::research::Replay, Response> {
    t.research.as_ref().map_err(|why| text(StatusCode::CONFLICT, format!("An evaluation of this turn answers no research records: {why}.")))
}

/// The rollout's literature so far: its answered requests as observations (their answers by their
/// place in its record), and each request as a call.
fn rollout_literature(t: &Turn) -> (Vec<Value>, BTreeMap<String, Vec<u8>>, Vec<crate::research_check::Call>) {
    let record = t.record.lock().unwrap().clone();
    let (mut observations, mut answers, mut calls) = (vec![], BTreeMap::new(), vec![]);
    for e in record.iter().filter(|e| e["path"].as_str().is_some_and(|p| p.starts_with("/agent/v1/literature/"))) {
        let key = format!("seq:{}", e["seq"]);
        let body = e["answer"].as_str().unwrap_or_default().as_bytes().to_vec();
        let o = json!({ "method": e["method"], "path": e["path"], "status": e["status"], "answerSha256": key });
        calls.extend(crate::research_check::call_of(&o, None, &|_| body.clone()));
        answers.insert(key, body);
        observations.push(o);
    }
    (observations, answers, calls)
}

async fn research_show(State(_s): State<Shared>, t: Option<Extension<Arc<Turn>>>, Query(o): Query<Opts>) -> Response {
    let t = match turn_of(t) {
        Ok(t) => t,
        Err(r) => return r,
    };
    let r = match research_of(&t) {
        Ok(r) => r,
        Err(resp) => return resp,
    };
    if let Some(k) = o.kind.as_deref().filter(|k| !crate::research::KINDS.contains(k)) {
        return text(StatusCode::INTERNAL_SERVER_ERROR, format!("MROS could not answer: there are no {} records: the kinds are {}", crate::harness_registry::shown(k), crate::research::KINDS.join(", ")));
    }
    let own = t.own.lock().unwrap().clone();
    let all: Vec<(crate::research::Record, bool)> = r.records.iter().cloned().chain(own).map(|x| (x, true)).collect();
    let mut v = crate::research::view_of(&r.author.root_id, &all, &r.judgments, &r.disagreements, &r.reviews, o.kind.as_deref());
    if let Some(id) = o.id.as_deref() {
        let kept: Vec<Value> = v["records"].as_array().into_iter().flatten().filter(|x| x["id"] == id || x["lineage"] == id).cloned().collect();
        if kept.is_empty() {
            return text(StatusCode::NOT_FOUND, format!("this objective has no research record {}", crate::harness_registry::shown(id)));
        }
        v["records"] = json!(kept);
    }
    text(StatusCode::OK, serde_json::to_string_pretty(&v).unwrap_or_default() + "\n")
}

/// I1.2d: Research Memory in a replay: the replayed objective's records as of the turn's start and
/// the rollout's own, that objective only.
async fn research_memory(State(s): State<Shared>, t: Option<Extension<Arc<Turn>>>, Query(o): Query<crate::research_memory::AgentOpts>) -> Response {
    let t = match turn_of(t) {
        Ok(t) => t,
        Err(r) => return r,
    };
    let r = match research_of(&t) {
        Ok(r) => r,
        Err(resp) => return resp,
    };
    let own = t.own.lock().unwrap().clone();
    let all: Vec<(crate::research::Record, bool)> = r.records.iter().cloned().chain(own).map(|x| (x, true)).collect();
    match crate::research_memory::replay_search(&s, &r.author.root_id, &all, &r.judgments, &r.disagreements, &r.reviews, &o) {
        Ok(Ok(mut v)) => {
            crate::credentials::redact_out(&s, &mut v);
            text(StatusCode::OK, serde_json::to_string_pretty(&v).unwrap_or_default() + "\n")
        }
        Ok(Err(crate::research_memory::Refusal(code, why))) => text(StatusCode::from_u16(code).unwrap_or(StatusCode::BAD_REQUEST), why + "\n"),
        Err(e) => text(StatusCode::INTERNAL_SERVER_ERROR, format!("MROS could not answer: {e:#}")),
    }
}

/// A write, as production answers it (its record's summary, or why not), kept in the rollout's own
/// store.
async fn research_written(s: Shared, t: Arc<Turn>, write: impl FnOnce(&Shared, &crate::research::Replay, &[crate::research::Record], &[Value], &dyn Fn(&str) -> Result<Vec<u8>>, &[crate::research_check::Call]) -> Result<Vec<crate::research::Record>> + Send + 'static) -> Response {
    let done = tokio::task::spawn_blocking(move || -> std::result::Result<String, Response> {
        let r = research_of(&t)?;
        let own = t.own.lock().unwrap().clone();
        let (observations, answers, calls) = rollout_literature(&t);
        let blobs = crate::snapshots::blobs();
        let answer = |sha: &str| -> Result<Vec<u8>> {
            match answers.get(sha) {
                Some(b) => Ok(b.clone()),
                None => blobs.get(sha),
            }
        };
        match write(&s, r, &own, &observations, &answer, &calls) {
            Ok(made) => {
                let summary = made.last().map(crate::research::summary).unwrap_or_default();
                t.own.lock().unwrap().extend(made);
                Ok(summary)
            }
            Err(e) => Err(text(StatusCode::BAD_REQUEST, format!("{e:#}"))),
        }
    })
    .await;
    match done {
        Ok(Ok(summary)) => text(StatusCode::OK, summary),
        Ok(Err(resp)) => resp,
        Err(e) => text(StatusCode::INTERNAL_SERVER_ERROR, format!("MROS could not answer: {e}")),
    }
}

async fn research_add(State(s): State<Shared>, t: Option<Extension<Arc<Turn>>>, axum::Json(b): axum::Json<Value>) -> Response {
    let t = match turn_of(t) {
        Ok(t) => t,
        Err(r) => return r,
    };
    let kind = b["kind"].as_str().unwrap_or_default().to_string();
    let body = b["body"].clone();
    research_written(s, t, move |s, r, own, obs, answer, calls| crate::research::write_replayed(s, r, own, obs, answer, calls, &kind, &body, None)).await
}

async fn research_revise(State(s): State<Shared>, t: Option<Extension<Arc<Turn>>>, Path(id): Path<String>, axum::Json(b): axum::Json<Value>) -> Response {
    let t = match turn_of(t) {
        Ok(t) => t,
        Err(r) => return r,
    };
    let kind = match research_of(&t) {
        Ok(r) => r.records.iter().chain(t.own.lock().unwrap().iter()).find(|x| x.id == id).map(|x| x.kind.clone()),
        Err(resp) => return resp,
    };
    let Some(kind) = kind else { return text(StatusCode::NOT_FOUND, format!("this objective has no research record {}", crate::harness_registry::shown(&id))) };
    let body = b["body"].clone();
    research_written(s, t, move |s, r, own, obs, answer, calls| crate::research::write_replayed(s, r, own, obs, answer, calls, &kind, &body, Some(&id))).await
}

async fn research_withdraw(State(s): State<Shared>, t: Option<Extension<Arc<Turn>>>, Path(id): Path<String>, axum::Json(b): axum::Json<Value>) -> Response {
    let t = match turn_of(t) {
        Ok(t) => t,
        Err(r) => return r,
    };
    let because: Vec<String> = b["because"].as_array().into_iter().flatten().filter_map(Value::as_str).map(String::from).collect();
    research_written(s, t, move |s, r, own, obs, answer, calls| crate::research::withdraw_replayed(s, r, own, obs, answer, calls, &id, &because)).await
}

/// A change (an experiment, a run, a wait, a follow-up): refused, and counted.
async fn change(t: Option<Extension<Arc<Turn>>>, headers: HeaderMap) -> Response {
    let _ = headers;
    let t = match turn_of(t) {
        Ok(t) => t,
        Err(r) => return r,
    };
    *t.refused.lock().unwrap() += 1;
    text(StatusCode::CONFLICT, "An evaluation of a turn takes no changes yet: it makes no experiment, run, wait or follow-up.".into())
}

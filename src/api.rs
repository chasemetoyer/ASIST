//! JSON API handlers. Errors are JSON with a message the UI can show.
use crate::server::{require_presence, ApiError, ApiResult, Shared};
use crate::{agents, approvals, harness2, harness2_model, harness_registry, measure, modal, paths, providers, refine, runs, sysinfo};
use axum::extract::{Path, Query, State};
use axum::http::HeaderMap;
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Value};
use std::path::{Path as FsPath, PathBuf};

pub async fn runtime(State(s): State<Shared>) -> ApiResult<Value> {
    Ok(Json(json!({
        "name": "Metoyer Research OS",
        "version": env!("CARGO_PKG_VERSION"),
        "dataDir": paths::data_dir(),
        "port": s.port,
        "desktop": s.desktop,
    })))
}

// ---------- settings and UI state

fn merged(stored: Option<Value>, defaults: Value) -> Value {
    let mut out = defaults;
    if let (Some(Value::Object(stored)), Value::Object(out)) = (stored, &mut out) {
        for (k, v) in stored {
            out.insert(k, v);
        }
    }
    out
}

fn default_ui_state() -> Value {
    json!({ "sidebarOpen": true, "railWidth": 300, "panelWidth": null, "lastLocation": null })
}

fn default_settings() -> Value {
    json!({ "theme": "system", "coloredMarkdown": false, "defaultDestination": "local", "githubSync": false, "language": "en" })
}

pub async fn get_ui_state(State(s): State<Shared>) -> ApiResult<Value> {
    Ok(Json(merged(s.store.get_setting("ui_state")?, default_ui_state())))
}

pub async fn put_ui_state(State(s): State<Shared>, Json(body): Json<Value>) -> ApiResult<Value> {
    let next = merged(Some(body), merged(s.store.get_setting("ui_state")?, default_ui_state()));
    s.store.set_setting("ui_state", &next)?;
    Ok(Json(next))
}

pub async fn get_settings(State(s): State<Shared>) -> ApiResult<Value> {
    Ok(Json(merged(s.store.get_setting("settings")?, default_settings())))
}

pub async fn put_settings(State(s): State<Shared>, Json(body): Json<Value>) -> ApiResult<Value> {
    if let Some(theme) = body.get("theme").and_then(Value::as_str) {
        if !["system", "light", "dark"].contains(&theme) {
            return Err(ApiError::bad_request("theme must be system, light or dark"));
        }
    }
    // I1.1b: which settings you changed (never their values), on the timeline.
    let mut keys: Vec<String> = body.as_object().map(|o| o.keys().cloned().collect()).unwrap_or_default();
    keys.sort();
    let next = merged(Some(body), merged(s.store.get_setting("settings")?, default_settings()));
    s.store.set_setting("settings", &next)?;
    if !keys.is_empty() {
        let _ = s.store.record_event("settings-changed", "you", &crate::store::EventIds::default(), &json!({ "keys": keys }), None, None);
    }
    s.emit("settings", &next);
    Ok(Json(next))
}

pub async fn get_project_ui_state(State(s): State<Shared>, Path(id): Path<String>) -> ApiResult<Value> {
    Ok(Json(s.store.get_project_ui_state(&id)?.unwrap_or(json!({}))))
}

pub async fn put_project_ui_state(State(s): State<Shared>, Path(id): Path<String>, Json(body): Json<Value>) -> ApiResult<Value> {
    s.store.set_project_ui_state(&id, &body)?;
    Ok(Json(body))
}

// ---------- projects

pub async fn list_projects(State(s): State<Shared>) -> ApiResult<Value> {
    Ok(Json(json!({ "projects": s.store.list_projects()? })))
}

#[derive(Deserialize)]
pub struct NewProject {
    name: String,
    path: Option<String>,
}

pub fn slugify(name: &str) -> String {
    let mut slug = String::new();
    for c in name.trim().chars() {
        if c.is_ascii_alphanumeric() {
            slug.push(c.to_ascii_lowercase());
        } else if !slug.ends_with('-') && !slug.is_empty() {
            slug.push('-');
        }
    }
    let slug = slug.trim_end_matches('-').to_string();
    if slug.is_empty() { "project".into() } else { slug }
}

/// A project is a Git repository the user owns; the store records only its path.
pub async fn create_project(State(s): State<Shared>, Json(body): Json<NewProject>) -> ApiResult<Value> {
    let name = body.name.trim();
    if name.is_empty() {
        return Err(ApiError::bad_request("project name is required"));
    }
    let path = match body.path.as_deref().map(str::trim).filter(|p| !p.is_empty()) {
        Some(p) => PathBuf::from(shellexpand_home(p)),
        None => paths::data_dir().join("projects").join(slugify(name)),
    };
    std::fs::create_dir_all(&path).map_err(|e| ApiError::bad_request(format!("cannot create {}: {e}", path.display())))?;
    if !path.join(".git").exists() {
        let status = tokio::process::Command::new("git").arg("init").arg("-q").current_dir(&path).status().await;
        if !matches!(status, Ok(s) if s.success()) {
            return Err(ApiError::bad_request("git init failed; is Git installed?"));
        }
    }
    let project = s.store.insert_project(name, &path.to_string_lossy())?;
    std::fs::create_dir_all(paths::artifacts_dir(&project.id)).ok();
    s.emit("project", &project);
    Ok(Json(json!({ "project": project })))
}

fn shellexpand_home(p: &str) -> String {
    match (p.strip_prefix("~/"), dirs::home_dir()) {
        (Some(rest), Some(home)) => home.join(rest).to_string_lossy().into_owned(),
        _ => p.to_string(),
    }
}

/// Archives the project: it leaves the sidebar, but its directory, Git history, chats,
/// experiments, runs and logs are all retained.
pub async fn delete_project(State(s): State<Shared>, Path(id): Path<String>) -> ApiResult<Value> {
    if !s.store.archive_project(&id)? {
        return Err(ApiError::not_found("project"));
    }
    s.emit("project-deleted", json!({ "id": id }));
    Ok(Json(json!({ "ok": true, "archived": true })))
}

fn project_root(s: &Shared, id: &str) -> Result<PathBuf, ApiError> {
    let project = s.store.get_project(id)?.ok_or_else(|| ApiError::not_found("project"))?;
    Ok(PathBuf::from(project.path))
}

const SKIP_DIRS: [&str; 8] = [".git", "node_modules", "target", ".venv", "venv", "__pycache__", ".DS_Store", "dist"];

fn walk(root: &FsPath, dir: &FsPath, depth: usize, budget: &mut usize) -> Vec<Value> {
    let Ok(read) = std::fs::read_dir(dir) else { return vec![] };
    let mut entries: Vec<_> = read.flatten().collect();
    entries.sort_by_key(|e| (!e.path().is_dir(), e.file_name()));
    let mut out = vec![];
    for entry in entries {
        if *budget == 0 {
            break;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        if SKIP_DIRS.contains(&name.as_str()) {
            continue;
        }
        *budget -= 1;
        let path = entry.path();
        let rel = path.strip_prefix(root).unwrap_or(&path).to_string_lossy().into_owned();
        if path.is_dir() {
            let children = if depth > 0 { walk(root, &path, depth - 1, budget) } else { vec![] };
            out.push(json!({ "name": name, "path": rel, "kind": "dir", "children": children }));
        } else {
            let bytes = entry.metadata().map(|m| m.len()).unwrap_or(0);
            out.push(json!({ "name": name, "path": rel, "kind": "file", "bytes": bytes }));
        }
    }
    out
}

pub async fn project_files(State(s): State<Shared>, Path(id): Path<String>) -> ApiResult<Value> {
    let root = project_root(&s, &id)?;
    let mut budget = 3000;
    Ok(Json(json!({ "root": root, "tree": walk(&root, &root, 8, &mut budget), "truncated": budget == 0 })))
}

pub async fn project_artifacts(State(s): State<Shared>, Path(id): Path<String>) -> ApiResult<Value> {
    s.store.get_project(&id)?.ok_or_else(|| ApiError::not_found("project"))?;
    let root = paths::artifacts_dir(&id);
    std::fs::create_dir_all(&root).ok();
    let mut budget = 3000;
    Ok(Json(json!({ "root": root, "tree": walk(&root, &root, 8, &mut budget) })))
}

#[derive(Deserialize)]
pub struct FileQuery {
    path: String,
    #[serde(default)]
    artifact: bool,
}

/// Text preview of one file, refusing any path that resolves outside the project.
pub async fn project_file(State(s): State<Shared>, Path(id): Path<String>, Query(q): Query<FileQuery>) -> ApiResult<Value> {
    let root = if q.artifact { paths::artifacts_dir(&id) } else { project_root(&s, &id)? };
    let root = root.canonicalize().map_err(|_| ApiError::not_found("project directory"))?;
    let target = root.join(&q.path).canonicalize().map_err(|_| ApiError::not_found("file"))?;
    if !target.starts_with(&root) {
        return Err(ApiError::bad_request("path is outside the project"));
    }
    let bytes = std::fs::read(&target).map_err(|_| ApiError::not_found("file"))?;
    let truncated = bytes.len() > 512 * 1024;
    let shown = &bytes[..bytes.len().min(512 * 1024)];
    match std::str::from_utf8(shown) {
        Ok(text) => Ok(Json(json!({ "path": q.path, "text": text, "bytes": bytes.len(), "truncated": truncated }))),
        Err(_) => Ok(Json(json!({ "path": q.path, "binary": true, "bytes": bytes.len() }))),
    }
}

async fn git(dir: &FsPath, args: &[&str]) -> Option<String> {
    let out = tokio::process::Command::new("git").args(args).current_dir(dir).output().await.ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
}

pub async fn project_git(State(s): State<Shared>, Path(id): Path<String>) -> ApiResult<Value> {
    let root = project_root(&s, &id)?;
    let branch = git(&root, &["rev-parse", "--abbrev-ref", "HEAD"]).await;
    let head = git(&root, &["rev-parse", "--short", "HEAD"]).await;
    let changes = git(&root, &["status", "--porcelain"]).await.unwrap_or_default();
    let changed: Vec<&str> = changes.lines().collect();
    Ok(Json(json!({ "branch": branch, "head": head, "changes": changed })))
}

// ---------- chats

pub async fn list_chats(State(s): State<Shared>) -> ApiResult<Value> {
    Ok(Json(json!({ "chats": s.store.list_chats()? })))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewChat {
    title: Option<String>,
    harness: Option<String>,
    model: Option<String>,
    /// An agent profile: the chat runs the profile's harness on OpenCode (H3).
    profile_id: Option<String>,
}

pub async fn create_chat(State(s): State<Shared>, Path(project_id): Path<String>, Json(body): Json<NewChat>) -> ApiResult<Value> {
    s.store.get_project(&project_id)?.ok_or_else(|| ApiError::not_found("project"))?;
    let harness = match (&body.profile_id, body.harness) {
        (Some(profile), harness) => {
            crate::profiles::checked_profile(&s, profile).map_err(|e| ApiError::bad_request(format!("{e:#}")))?;
            if harness.as_deref().is_some_and(|h| h != "opencode") {
                return Err(ApiError::bad_request("a profile's chat runs OpenCode, the only runtime with a harness adapter so far"));
            }
            "opencode".to_string()
        }
        (None, Some(h)) => h,
        (None, None) => agents::default_harness().await,
    };
    let title = body.title.filter(|t| !t.trim().is_empty()).unwrap_or_else(|| "New chat".into());
    let chat = s.store.insert_chat(&project_id, &title, &harness, body.model.as_deref(), body.profile_id.as_deref())?;
    s.emit("chat", &chat);
    Ok(Json(json!({ "chat": chat })))
}

#[derive(Deserialize)]
pub struct ChatPatch {
    title: Option<String>,
    harness: Option<String>,
    model: Option<Option<String>>,
    unread: Option<bool>,
}

pub async fn update_chat(State(s): State<Shared>, Path(id): Path<String>, Json(body): Json<ChatPatch>) -> ApiResult<Value> {
    let model = body.model.as_ref().map(|m| m.as_deref());
    let chat = s
        .store
        .update_chat(&id, body.title.as_deref(), body.harness.as_deref(), model, body.unread)?
        .ok_or_else(|| ApiError::not_found("chat"))?;
    s.emit("chat", &chat);
    Ok(Json(json!({ "chat": chat })))
}

pub async fn delete_chat(State(s): State<Shared>, Path(id): Path<String>) -> ApiResult<Value> {
    s.store.delete_chat(&id)?;
    s.emit("chat-deleted", json!({ "id": id }));
    Ok(Json(json!({ "ok": true })))
}

pub async fn list_messages(State(s): State<Shared>, Path(id): Path<String>) -> ApiResult<Value> {
    Ok(Json(json!({ "messages": s.store.list_messages(&id)? })))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewMessage {
    content: String,
    /// An approved `agent-turn` approval: this turn's model calls go through the gateway, metered.
    approval_id: Option<String>,
}

pub async fn send_message(State(s): State<Shared>, Path(id): Path<String>, Json(body): Json<NewMessage>) -> ApiResult<Value> {
    let content = body.content.trim();
    if content.is_empty() {
        return Err(ApiError::bad_request("message is empty"));
    }
    let chat = s.store.get_chat(&id)?.ok_or_else(|| ApiError::not_found("chat"))?;
    let (user, assistant) = agents::start_turn(s.clone(), chat, content.to_string(), body.approval_id).await.map_err(|e| ApiError::bad_request(format!("{e:#}")))?;
    Ok(Json(json!({ "user": user, "assistant": assistant })))
}

// ---------- experiments and runs

pub async fn list_experiments(State(s): State<Shared>, Path(project_id): Path<String>) -> ApiResult<Value> {
    Ok(Json(json!({ "experiments": s.store.list_experiments(&project_id)? })))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewExperiment {
    title: String,
    slug: Option<String>,
    parent_id: Option<String>,
    kind: Option<String>,
    hypothesis: Option<String>,
    command: String,
    config: Option<Value>,
    seed: Option<i64>,
    backend: Option<String>,
    /// Environment variables its runs receive. Handing secrets to a job needs presence.
    #[serde(default)]
    env: Vec<String>,
}

/// Records which variables an experiment's runs receive, signed (see `integrity`).
fn declare_env(s: &Shared, experiment_id: &str, names: &[String]) -> Result<Option<crate::store::Experiment>, ApiError> {
    let sig = crate::integrity::sign(&s.secrets, &crate::integrity::env_keys_payload(experiment_id, names)).map_err(|e| ApiError::unavailable(format!("cannot sign the declaration: {e:#}")))?;
    Ok(s.store.set_env_keys(experiment_id, names, &sig)?)
}

fn check_env_names(names: &[String]) -> Result<Vec<String>, ApiError> {
    let mut out: Vec<String> = names.iter().map(|n| n.trim().to_string()).collect();
    if let Some(bad) = out.iter().find(|n| !valid_env_key(n)) {
        return Err(ApiError::bad_request(format!("{bad:?} is not a variable name")));
    }
    out.sort();
    out.dedup();
    Ok(out)
}

pub async fn create_experiment(State(s): State<Shared>, headers: HeaderMap, Path(project_id): Path<String>, Json(b): Json<NewExperiment>) -> ApiResult<Value> {
    s.store.get_project(&project_id)?.ok_or_else(|| ApiError::not_found("project"))?;
    let env = check_env_names(&b.env)?;
    if !env.is_empty() {
        require_presence(&headers, &s)?;
    }
    if b.title.trim().is_empty() || b.command.trim().is_empty() {
        return Err(ApiError::bad_request("an experiment needs a title and a command"));
    }
    if let Some(parent) = &b.parent_id {
        let parent = s.store.get_experiment(parent)?.ok_or_else(|| ApiError::not_found("parent experiment"))?;
        if parent.project_id != project_id {
            return Err(ApiError::bad_request("parent experiment belongs to another project"));
        }
    }
    let kind = b.kind.unwrap_or_else(|| if b.parent_id.is_none() { "baseline".into() } else { "experiment".into() });
    let slug = b.slug.unwrap_or_else(|| slugify(&b.title));
    let experiment = s.store.insert_experiment(
        &project_id,
        b.parent_id.as_deref(),
        &slug,
        b.title.trim(),
        &kind,
        b.hypothesis.as_deref().unwrap_or(""),
        b.command.trim(),
        &b.config.unwrap_or(json!({})),
        b.seed,
        b.backend.as_deref().unwrap_or("local"),
    )?;
    let experiment = if env.is_empty() { experiment } else { declare_env(&s, &experiment.id, &env)?.unwrap_or(experiment) };
    s.emit("experiment", &experiment);
    Ok(Json(json!({ "experiment": experiment })))
}

#[derive(Deserialize)]
pub struct ExperimentPatch {
    interpretation: Option<String>,
    env: Option<Vec<String>>,
}

pub async fn update_experiment(State(s): State<Shared>, headers: HeaderMap, Path(id): Path<String>, Json(b): Json<ExperimentPatch>) -> ApiResult<Value> {
    let current = s.store.get_experiment(&id)?.ok_or_else(|| ApiError::not_found("experiment"))?;
    if let Some(env) = &b.env {
        // An experiment an agent made runs its code in MROS's sandbox, and gets no secrets (S3.4).
        if current.origin.is_some() && !env.is_empty() {
            return Err(ApiError::bad_request("an experiment an agent made gets no secrets: its runs run its code in MROS's sandbox"));
        }
        require_presence(&headers, &s)?;
        declare_env(&s, &id, &check_env_names(env)?)?;
    }
    let experiment = match b.interpretation {
        Some(text) => s.store.set_interpretation(&id, &text)?,
        None => s.store.get_experiment(&id)?,
    }
    .ok_or_else(|| ApiError::not_found("experiment"))?;
    s.emit("experiment", &experiment);
    Ok(Json(json!({ "experiment": experiment })))
}

pub async fn list_runs(State(s): State<Shared>, Path(id): Path<String>) -> ApiResult<Value> {
    Ok(Json(json!({ "runs": s.store.list_runs(&id)? })))
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct StartRun {
    /// Required for runs that cost money (Modal): an approval for exactly this run.
    approval_id: Option<String>,
}

pub async fn start_run(State(s): State<Shared>, Path(id): Path<String>, body: Option<Json<StartRun>>) -> ApiResult<Value> {
    let experiment = s.store.get_experiment(&id)?.ok_or_else(|| ApiError::not_found("experiment"))?;
    let approval = body.and_then(|Json(b)| b.approval_id);
    let run = runs::start_with(s.clone(), experiment, approval.as_deref()).await.map_err(|e| ApiError::bad_request(format!("{e:#}")))?;
    Ok(Json(json!({ "run": run })))
}

pub async fn active_runs(State(s): State<Shared>) -> ApiResult<Value> {
    Ok(Json(json!({ "runs": s.store.list_active_runs()?, "total": s.store.count_runs()? })))
}

/// R3.4: a sweep's results as MROS recorded them from its shards' logs, each with whether it verifies.
/// A sweep's results (R3.4), with its phase, each shard's timing and its censoring grouped (I1.2e).
pub async fn sweep_results(State(s): State<Shared>, Path(id): Path<String>) -> ApiResult<Value> {
    let mut out = crate::explore::sweep_view(&s, &id).map_err(|e| ApiError::conflict(format!("{e:#}")))?;
    crate::credentials::redact_out(&s, &mut out);
    Ok(Json(out))
}

#[derive(Deserialize, Default)]
pub struct ExperimentsQuery {
    project: Option<String>,
    phase: Option<String>,
    cursor: Option<String>,
    limit: Option<usize>,
}

/// I1.2e: every project's experiments, with their runs' phases, sweeps and citing records.
pub async fn all_experiments(State(s): State<Shared>, Query(q): Query<ExperimentsQuery>) -> ApiResult<Value> {
    let query = crate::explore::ExperimentQuery { project: q.project, phase: q.phase, cursor: q.cursor, limit: q.limit.unwrap_or(100) };
    let mut out = crate::explore::experiments(&s, &query).map_err(|e| ApiError::bad_request(format!("{e:#}")))?;
    crate::credentials::redact_out(&s, &mut out);
    Ok(Json(out))
}

/// I1.2e: one harness version's evidence.
pub async fn harness_evidence(State(s): State<Shared>, Path(id): Path<String>) -> ApiResult<Value> {
    let mut out = crate::explore::harness_evidence(&s, &id).map_err(|e| ApiError::bad_request(format!("{e:#}")))?;
    crate::credentials::redact_out(&s, &mut out);
    Ok(Json(out))
}

pub async fn get_run(State(s): State<Shared>, Path(id): Path<String>) -> ApiResult<Value> {
    Ok(Json(json!({ "run": s.store.get_run(&id)?.ok_or_else(|| ApiError::not_found("run"))? })))
}

pub async fn cancel_run(State(s): State<Shared>, Path(id): Path<String>) -> ApiResult<Value> {
    let run = runs::cancel(&s, &id).await.map_err(|e| ApiError::bad_request(format!("{e:#}")))?;
    Ok(Json(json!({ "run": run })))
}

pub async fn cancel_turn(Path(id): Path<String>) -> ApiResult<Value> {
    if !agents::cancel_turn(&id) {
        return Err(ApiError::bad_request("this chat has no running turn"));
    }
    Ok(Json(json!({ "ok": true })))
}

#[derive(Deserialize)]
pub struct LogQuery {
    #[serde(default)]
    offset: u64,
}

/// Whole lines from `offset`, with stored secret values redacted.
pub async fn run_log(State(s): State<Shared>, Path(id): Path<String>, Query(q): Query<LogQuery>) -> ApiResult<Value> {
    let run = s.store.get_run(&id)?.ok_or_else(|| ApiError::not_found("run"))?;
    let injected = run.manifest["environment"]["injectedKeys"].as_array().is_some_and(|a| !a.is_empty());
    if injected && s.secrets.all().is_err() {
        return Err(ApiError::unavailable("the Keychain is unavailable, so this log cannot be shown redacted"));
    }
    let (text, next) = runs::read_log(std::path::Path::new(&run.log_path), q.offset, &s.redaction()).await;
    let done = !matches!(run.status.as_str(), "running" | "queued");
    Ok(Json(json!({ "text": text, "offset": next, "done": done, "run": run })))
}

// ---------- environment (values in the secret store, never returned)

const SUGGESTED_KEYS: [&str; 3] = ["HF_TOKEN", "WANDB_API_KEY", "DEEPSEEK_API_KEY"];

pub async fn list_env(State(s): State<Shared>) -> ApiResult<Value> {
    let (stored, store_error) = match s.secrets.names() {
        Ok(names) => (names, None),
        Err(e) => (vec![], Some(format!("{e:#}"))),
    };
    let meta = s.store.list_env()?;
    let mut keys: Vec<String> = meta.iter().map(|m| m.key.clone()).chain(stored.iter().cloned()).collect();
    // Provider credentials are listed on the Providers page, not here.
    keys.retain(|k| !crate::providers::is_credential(k));
    for key in SUGGESTED_KEYS {
        keys.push(key.into());
    }
    keys.sort();
    keys.dedup();
    let experiments = s.store.list_all_experiments()?;
    let agent_env = s.store.get_setting("agent_env")?.unwrap_or(json!({}));
    let variables: Vec<Value> = keys
        .iter()
        .map(|key| {
            let m = meta.iter().find(|m| &m.key == key);
            let used_by: Vec<Value> = experiments
                .iter()
                .filter(|e| e.env_keys.contains(key))
                .map(|e| json!({ "id": e.id, "slug": e.slug, "title": e.title, "projectId": e.project_id }))
                .collect();
            let agents: Vec<&String> = agent_env
                .as_object()
                .map(|o| o.iter().filter(|(_, v)| v.as_array().is_some_and(|a| a.iter().any(|x| x == key))).map(|(h, _)| h).collect())
                .unwrap_or_default();
            json!({ "key": key, "hasValue": stored.contains(key), "storage": m.map(|m| m.storage.clone()),
                    "updatedAt": m.map(|m| m.updated_at).unwrap_or(0), "usedBy": used_by, "agents": agents })
        })
        .collect();
    Ok(Json(json!({
        "variables": variables,
        "store": s.secrets.describe(),
        "storeError": store_error,
        "migration": s.store.get_setting("secrets_migration")?,
    })))
}

pub fn valid_env_key(key: &str) -> bool {
    let mut chars = key.chars();
    matches!(chars.next(), Some(c) if c.is_ascii_uppercase() || c == '_')
        && chars.all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
        && key.len() <= 128
}

#[derive(Deserialize)]
pub struct EnvValue {
    value: String,
}

// ---- R2.10: the literature services, and your OpenAlex key

/// The literature services and OpenAlex's allowance: whether MROS has your key (never the key),
/// what OpenAlex's last answer said is left, and until when it is spent.
pub async fn literature_view(State(_s): State<Shared>) -> ApiResult<Value> {
    let services: Vec<Value> = crate::literature::SERVICES
        .iter()
        .map(|x| json!({ "id": x.id, "name": x.name, "hosts": x.hosts, "what": x.what, "off": crate::engine::off(&crate::literature::effect(x.id)) }))
        .collect();
    Ok(Json(json!({ "openalex": crate::literature::openalex_view(), "services": services })))
}

/// Stores your OpenAlex key in the secret store (presence): MROS sends it to OpenAlex alone, in
/// a header. It is never shown again, and never offered to experiments or agents.
pub async fn set_openalex_key(State(s): State<Shared>, headers: HeaderMap, Json(b): Json<EnvValue>) -> ApiResult<Value> {
    require_presence(&headers, &s)?;
    let value = b.value.trim();
    if value.is_empty() {
        return Err(ApiError::bad_request("the key is empty"));
    }
    if value.len() > 200 || value.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(ApiError::bad_request("that doesn't look like an OpenAlex API key: one word, without spaces"));
    }
    s.secrets.set(crate::literature::OPENALEX_KEY, value).map_err(|e| ApiError::unavailable(format!("{e:#}")))?;
    crate::literature::set_openalex_key(Some(value.to_string()));
    s.emit("literature", json!({ "openalex": "key" }));
    Ok(Json(json!({ "ok": true, "stored": true, "storage": s.secrets.kind(), "openalex": crate::literature::openalex_view() })))
}

/// Removes your OpenAlex key (presence): MROS queries OpenAlex without one again.
pub async fn delete_openalex_key(State(s): State<Shared>, headers: HeaderMap) -> ApiResult<Value> {
    require_presence(&headers, &s)?;
    s.secrets.remove(crate::literature::OPENALEX_KEY).map_err(|e| ApiError::unavailable(format!("{e:#}")))?;
    crate::literature::set_openalex_key(None);
    s.emit("literature", json!({ "openalex": "key" }));
    Ok(Json(json!({ "ok": true, "openalex": crate::literature::openalex_view() })))
}

/// A free check of your OpenAlex key: one work by its id, which OpenAlex doesn't charge for, and
/// what its answer says is left of the allowance.
pub async fn check_openalex(State(_s): State<Shared>) -> ApiResult<Value> {
    let view = crate::literature::openalex_check().await.map_err(|e| ApiError::bad_request(format!("{e:#}")))?;
    Ok(Json(json!({ "openalex": view })))
}

/// Stores a value in the secret store; only its name is recorded in the store.
pub async fn set_env(State(s): State<Shared>, headers: HeaderMap, Path(key): Path<String>, Json(b): Json<EnvValue>) -> ApiResult<Value> {
    require_presence(&headers, &s)?;
    if !valid_env_key(&key) {
        return Err(ApiError::bad_request("use UPPER_SNAKE_CASE: letters, digits and underscores, not starting with a digit"));
    }
    let value = b.value.trim();
    if value.is_empty() {
        return Err(ApiError::bad_request("the value is empty; use Remove to delete a variable"));
    }
    s.secrets.set(&key, value).map_err(|e| ApiError::unavailable(format!("{e:#}")))?;
    s.store.upsert_env_meta(&key, s.secrets.kind())?;
    s.emit("env", json!({ "key": key }));
    Ok(Json(json!({ "ok": true, "hasValue": true, "storage": s.secrets.kind() })))
}

pub async fn delete_env(State(s): State<Shared>, headers: HeaderMap, Path(key): Path<String>) -> ApiResult<Value> {
    require_presence(&headers, &s)?;
    s.secrets.remove(&key).map_err(|e| ApiError::unavailable(format!("{e:#}")))?;
    s.store.delete_env(&key)?;
    s.emit("env", json!({ "key": key }));
    Ok(Json(json!({ "ok": true })))
}

/// Asks the Keychain again after a declined dialog.
pub async fn retry_secrets(State(s): State<Shared>, headers: HeaderMap) -> ApiResult<Value> {
    require_presence(&headers, &s)?;
    let count = s.secrets.retry().map_err(|e| ApiError::unavailable(format!("{e:#}")))?;
    s.emit("env", json!({}));
    Ok(Json(json!({ "ok": true, "values": count })))
}

/// Which variables each agent harness receives (none unless assigned here).
pub async fn get_agent_env(State(s): State<Shared>) -> ApiResult<Value> {
    Ok(Json(json!({ "env": s.store.get_setting("agent_env")?.unwrap_or(json!({})) })))
}

pub async fn put_agent_env(State(s): State<Shared>, headers: HeaderMap, Json(b): Json<Value>) -> ApiResult<Value> {
    require_presence(&headers, &s)?;
    let Some(map) = b.as_object() else {
        return Err(ApiError::bad_request("expected {\"harness\": [\"VARIABLE\", ...]}"));
    };
    let mut clean = serde_json::Map::new();
    for (harness, names) in map {
        let names: Vec<String> = serde_json::from_value(names.clone()).map_err(|_| ApiError::bad_request("each harness needs a list of names"))?;
        clean.insert(harness.clone(), json!(check_env_names(&names)?));
    }
    let value = Value::Object(clean);
    let sig = crate::integrity::sign(&s.secrets, &crate::integrity::agent_env_payload(&value)).map_err(|e| ApiError::unavailable(format!("cannot sign the assignment: {e:#}")))?;
    s.store.set_setting("agent_env", &value)?;
    s.store.set_setting("agent_env_sig", &json!(sig))?;
    s.emit("env", json!({}));
    Ok(Json(json!({ "env": value })))
}

// ---------- harnesses, compute, agent profiles

pub async fn harnesses() -> ApiResult<Value> {
    Ok(Json(json!({ "harnesses": agents::detect().await })))
}

pub async fn compute(State(s): State<Shared>) -> ApiResult<Value> {
    let env_keys: Vec<String> = s.secrets.names().unwrap_or_default();
    let has = |k: &str| env_keys.iter().any(|e| e == k);
    let ssh_hosts = sysinfo::ssh_host_count();
    let settings = merged(s.store.get_setting("settings")?, default_settings());
    let backends = json!([
        { "id": "local", "name": "This machine", "description": "Runs directly on this computer",
          "status": sysinfo::machine_summary(), "configured": true },
        { "id": "ssh", "name": "SSH", "description": "Runs on a host from your SSH config",
          "status": format!("{ssh_hosts} hosts in ~/.ssh/config"), "configured": ssh_hosts > 0 },
        { "id": "hf-jobs", "name": "HF Jobs", "description": "Runs as a remote Hugging Face Job",
          "status": if has("HF_TOKEN") { "Token from Environment tab" } else { "Add HF_TOKEN in Environment" }, "configured": has("HF_TOKEN") },
        { "id": "modal", "name": "Modal", "description": "Runs in a remote Modal sandbox",
          "status": if has("MODAL_TOKEN_ID") { "Token in the Keychain (Providers page)" } else { "Add a Modal token on the Providers page" }, "configured": has("MODAL_TOKEN_ID") },
        { "id": "runpod", "name": "RunPod", "description": "Runs on a rented GPU pod",
          "status": if has("RUNPOD_API_KEY") { "Token from Environment tab" } else { "No API key" }, "configured": has("RUNPOD_API_KEY") },
        { "id": "harness2-linux", "name": "Harness² Linux worker", "description": "Isolated Linux host for Harness² optimisation",
          "status": "Not configured — see docs/integrations/harness2.md", "configured": false },
    ]);
    Ok(Json(json!({
        "defaultDestination": settings["defaultDestination"],
        "backends": backends,
        "active": s.store.list_active_runs()?,
        "totalRuns": s.store.count_runs()?,
        // The backends MROS launches runs on (I1.0: this said only `local`, since milestone 1).
        "executable": crate::runs::EXECUTABLE,
    })))
}

// ---------- providers, approvals and the ledger

pub async fn list_providers(State(s): State<Shared>) -> ApiResult<Value> {
    let mut overview = providers::overview(&s)?;
    overview["gateway"] = json!({ "url": format!("http://127.0.0.1:{}/v1", s.gateway_port) });
    overview["approvals"] = json!(s.store.list_approvals(50)?);
    Ok(Json(overview))
}

/// The endpoint decides where a key is sent, so changing it needs presence.
pub async fn set_provider(State(s): State<Shared>, headers: HeaderMap, Path(id): Path<String>, Json(b): Json<Value>) -> ApiResult<Value> {
    require_presence(&headers, &s)?;
    let config = providers::set_config(&s, &id, &b).map_err(|e| ApiError::bad_request(format!("{e:#}")))?;
    s.emit("providers", json!({ "id": id }));
    Ok(Json(json!({ "config": config })))
}

pub async fn set_credential(State(s): State<Shared>, headers: HeaderMap, Path((id, name)): Path<(String, String)>, Json(b): Json<EnvValue>) -> ApiResult<Value> {
    require_presence(&headers, &s)?;
    let def = providers::get(&id).ok_or_else(|| ApiError::not_found("provider"))?;
    if !def.credentials.contains(&name.as_str()) {
        return Err(ApiError::bad_request(format!("{} takes {}", def.name, def.credentials.join(" and "))));
    }
    let value = b.value.trim();
    if value.is_empty() {
        return Err(ApiError::bad_request("the value is empty"));
    }
    s.secrets.set(&name, value).map_err(|e| ApiError::unavailable(format!("{e:#}")))?;
    s.store.upsert_env_meta(&name, s.secrets.kind())?;
    s.emit("providers", json!({ "id": id }));
    Ok(Json(json!({ "ok": true, "stored": true, "storage": s.secrets.kind() })))
}

pub async fn delete_credential(State(s): State<Shared>, headers: HeaderMap, Path((id, name)): Path<(String, String)>) -> ApiResult<Value> {
    require_presence(&headers, &s)?;
    let def = providers::get(&id).ok_or_else(|| ApiError::not_found("provider"))?;
    if !def.credentials.contains(&name.as_str()) {
        return Err(ApiError::bad_request(format!("{name} is not a {} credential", def.name)));
    }
    s.secrets.remove(&name).map_err(|e| ApiError::unavailable(format!("{e:#}")))?;
    s.store.delete_env(&name)?;
    s.emit("providers", json!({ "id": id }));
    Ok(Json(json!({ "ok": true })))
}

/// Free: reachability, the model list and the provider's own usage reports.
pub async fn check_provider(State(s): State<Shared>, Path(id): Path<String>) -> ApiResult<Value> {
    let result = providers::check(&s, &id).await.map_err(|e| ApiError::bad_request(format!("{e:#}")))?;
    s.emit("providers", json!({ "id": id }));
    Ok(Json(result))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompatRequest {
    model: String,
    approval_id: String,
}

/// Paid: runs only under an approval for exactly this provider and model.
pub async fn compat_test(State(s): State<Shared>, Path(id): Path<String>, Json(b): Json<CompatRequest>) -> ApiResult<Value> {
    let result = providers::compat_test(&s, &id, &b.model, &b.approval_id).await.map_err(|e| ApiError::bad_request(format!("{e:#}")))?;
    s.emit("providers", json!({ "id": id }));
    Ok(Json(result))
}

pub async fn list_approvals(State(s): State<Shared>) -> ApiResult<Value> {
    Ok(Json(json!({ "approvals": s.store.list_approvals(100)? })))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApprovalRequest {
    kind: String,
    provider: Option<String>,
    model: Option<String>,
    models: Option<Vec<String>>,
    role: Option<String>,
    budget_usd: Option<f64>,
    ttl_hours: Option<f64>,
    max_output_tokens: Option<u64>,
    experiment_id: Option<String>,
    profile_id: Option<String>,
    version_id: Option<String>,
    improvement_id: Option<String>,
    /// R1.5: a ticket of the objective an amendment moves.
    ticket_id: Option<String>,
    /// R2.10: the literature services an extension adds to its objective's mandate.
    services: Option<Vec<String>>,
    /// R2.10: the literature query limit an extension raises it to.
    literature_queries: Option<u64>,
    /// R3.6: what a continuation allows R3 beyond what R2 used (its money, its judge's share,
    /// assignments, agent minutes, runs, experiments, literature queries, its hours).
    continuation: Option<Value>,
}

type Proposal = (String, String, Value, Value, f64, f64);

/// Records a pending approval for a proposal; only presence can approve it (`approve`).
fn insert_proposal(s: &Shared, kind: &str, requested_by: &str, proposal: Proposal) -> Result<crate::store::Approval, ApiError> {
    let (title, detail, subject, estimate, estimate_usd, max_usd) = proposal;
    let approval = s.store.insert_approval(kind, &title, &detail, &subject, &approvals::subject_sha(&subject), &estimate, estimate_usd, max_usd, requested_by, approvals::PENDING_TTL_MS)?;
    s.emit("approval", &approval);
    Ok(approval)
}

fn requester(s: &Shared, headers: &HeaderMap) -> &'static str {
    if require_presence(headers, s).is_ok() { "user" } else { "api" }
}

fn grant_proposal(b: &ApprovalRequest) -> Result<Proposal, ApiError> {
    let provider = b.provider.as_deref().unwrap_or_default();
    let def = providers::get(provider).filter(|p| p.kind == "model-api").ok_or_else(|| ApiError::bad_request("provider must be meta or baseten"))?;
    let models = b.models.clone().or_else(|| b.model.clone().map(|m| vec![m])).unwrap_or_default();
    if models.is_empty() || models.iter().any(|m| def.model(m).is_none()) {
        return Err(ApiError::bad_request(format!("models must be among {}", def.models.iter().map(|m| m.id).collect::<Vec<_>>().join(", "))));
    }
    let budget = b.budget_usd.unwrap_or(0.0);
    if !(0.01..=50.0).contains(&budget) {
        return Err(ApiError::bad_request("budgetUsd must be between 0.01 and 50"));
    }
    let ttl = b.ttl_hours.unwrap_or(4.0).clamp(0.1, 72.0);
    let max_output = b.max_output_tokens.unwrap_or(32_768).clamp(1, 131_072);
    let role = b.role.clone().unwrap_or_else(|| "manual".into());
    let subject = json!({ "provider": provider, "models": models, "role": role, "budgetUsd": budget, "ttlHours": ttl, "maxOutputTokens": max_output });
    let detail = format!("A gateway token for {} ({}) with a ${budget:.2} ceiling, valid {ttl} h, at most {max_output} output tokens per call.", def.name, models.join(", "));
    Ok((format!("Gateway token: {} up to ${budget:.2}", def.name), detail, subject.clone(), json!({ "budgetUsd": budget }), budget, budget))
}

/// Anyone with the API token may ask; only presence can approve (see `approve`).
pub async fn request_approval(State(s): State<Shared>, headers: HeaderMap, Json(b): Json<ApprovalRequest>) -> ApiResult<Value> {
    let requested_by = requester(&s, &headers);
    let bad = |e: anyhow::Error| ApiError::bad_request(format!("{e:#}"));
    let (title, detail, subject, estimate, estimate_usd, max_usd): Proposal = match b.kind.as_str() {
        "compat-test" => {
            let provider = b.provider.as_deref().unwrap_or_default();
            let def = providers::get(provider).filter(|p| p.kind == "model-api").ok_or_else(|| ApiError::bad_request("provider must be meta or baseten"))?;
            let model = def.model(b.model.as_deref().unwrap_or_default()).ok_or_else(|| ApiError::bad_request("unknown model"))?;
            let e = providers::compat_estimate(model);
            let (worst, ceiling) = (e["worstCaseUsd"].as_f64().unwrap_or(0.0), e["ceilingUsd"].as_f64().unwrap_or(0.01));
            (
                format!("Tool-call test: {} ({})", model.name, def.name),
                format!("Three small calls through the gateway, each capped at {} output tokens: a tool call, the tool result sent back, and the tool call streamed.", providers::COMPAT_MAX_OUTPUT),
                providers::compat_subject(def.id, model.id),
                e,
                worst,
                ceiling,
            )
        }
        "model-grant" => grant_proposal(&b)?,
        "modal-run" => modal::approval_request(&s, b.experiment_id.as_deref().unwrap_or_default()).map_err(bad)?,
        crate::improve::APPROVAL_KIND => crate::improve::approval_request(&s, b.improvement_id.as_deref().unwrap_or_default()).map_err(bad)?,
        "harness2-measure" => measure::approval_request(&s).map_err(bad)?,
        crate::canary::APPROVAL_KIND => crate::canary::approval_request(&s).map_err(bad)?,
        crate::calibration::APPROVAL_KIND => crate::calibration::approval_request(&s).map_err(bad)?,
        "harness-adoption" => {
            let (title, detail, subject) = crate::profiles::adoption_request(&s, b.profile_id.as_deref().unwrap_or_default(), b.version_id.as_deref().unwrap_or_default()).map_err(bad)?;
            (title, detail, subject, json!({ "spendsMoney": false }), 0.0, 0.0)
        }
        crate::engine::amend::KIND => {
            let (title, detail, subject) = crate::engine::amend::request(&s, b.ticket_id.as_deref().unwrap_or_default()).map_err(bad)?;
            (title, detail, subject, json!({ "spendsMoney": false }), 0.0, 0.0)
        }
        crate::engine::continuation::KIND => {
            let asked = b.continuation.clone().unwrap_or_else(|| json!({}));
            let (title, detail, subject, estimate, ceiling) = crate::engine::continuation::request(&s, b.ticket_id.as_deref().unwrap_or_default(), &asked).map_err(bad)?;
            (title, detail, subject, estimate, ceiling, ceiling)
        }
        crate::engine::continuation::RENEWAL_KIND => {
            let hours = b.continuation.as_ref().and_then(|c| c["expiresInHours"].as_f64()).unwrap_or(336.0);
            let (title, detail, subject) = crate::engine::continuation::renewal_request(&s, b.ticket_id.as_deref().unwrap_or_default(), hours).map_err(bad)?;
            (title, detail, subject, json!({ "spendsMoney": false }), 0.0, 0.0)
        }
        crate::engine::r3_plan::INJECTION_KIND => {
            let (title, detail, subject) = crate::engine::r3_plan::injection_request(&s, b.ticket_id.as_deref().unwrap_or_default()).map_err(bad)?;
            (title, detail, subject, json!({ "spendsMoney": false }), 0.0, 0.0)
        }
        crate::engine::extend::KIND => {
            let services = b.services.clone().unwrap_or_default();
            let (title, detail, subject) = crate::engine::extend::request(&s, b.ticket_id.as_deref().unwrap_or_default(), &services, b.literature_queries).map_err(bad)?;
            (title, detail, subject, json!({ "spendsMoney": false }), 0.0, 0.0)
        }
        crate::quality::BACKFILL_KIND => {
            let (title, detail, subject) = crate::quality::backfill_request(&s, b.ticket_id.as_deref().unwrap_or_default()).map_err(bad)?;
            (title, detail, subject, json!({ "spendsMoney": false }), 0.0, 0.0)
        }
        "harness-rollback" => {
            let (title, detail, subject) = crate::profiles::rollback_request(&s, b.profile_id.as_deref().unwrap_or_default()).map_err(bad)?;
            (title, detail, subject, json!({ "spendsMoney": false }), 0.0, 0.0)
        }
        "agent-turn" => {
            let profile = b.profile_id.as_deref().unwrap_or_default();
            let (provider, model) = (b.provider.as_deref().unwrap_or("meta"), b.model.as_deref().unwrap_or("muse-spark-1.3"));
            let (title, detail, subject, ceiling) = crate::profiles::turn_request(&s, profile, provider, model, b.budget_usd.unwrap_or(0.25), b.max_output_tokens.unwrap_or(32_768)).map_err(bad)?;
            (title, detail, subject, json!({ "budgetUsd": ceiling }), ceiling, ceiling)
        }
        other => return Err(ApiError::bad_request(format!("unknown approval kind {other:?}"))),
    };
    let approval = insert_proposal(&s, &b.kind, requested_by, (title, detail, subject, estimate, estimate_usd, max_usd))?;
    Ok(Json(json!({ "approval": approval })))
}

/// The user's yes, from the MROS window, signed so that the database alone cannot fake one.
pub async fn approve(State(s): State<Shared>, headers: HeaderMap, Path(id): Path<String>) -> ApiResult<Value> {
    require_presence(&headers, &s)?;
    let pending = s.store.get_approval(&id)?.ok_or_else(|| ApiError::not_found("approval"))?;
    // R2.4: a research plan's choice card is answered with its question, never a bare yes.
    if pending.kind == crate::engine::research_plan::CHOICE_KIND {
        return Err(ApiError::conflict(format!(
            "choose one of its candidate questions (POST /api/research/{}/choose {{approvalId, question}}), or ask for another round (…/decline)",
            pending.subject["objective"].as_str().unwrap_or_default()
        )));
    }
    let payload = crate::integrity::approval_payload(&pending.id, &pending.kind, &pending.subject_sha256, pending.max_usd);
    let sig = crate::integrity::sign(&s.secrets, &payload).map_err(|e| ApiError::unavailable(format!("cannot sign the approval: {e:#}")))?;
    let approval = s.store.decide_approval(&id, true, Some(&sig))?.ok_or_else(|| ApiError::conflict("this approval is no longer pending (decided or expired)"))?;
    s.emit("approval", &approval);
    // A mandate starts its objective at once; any other decision may continue a waiting ticket.
    let (ticket, engine_error) = match crate::engine::approval_decided(&s, &approval) {
        Ok(t) => (t, None),
        Err(e) => (None, Some(format!("{e:#}"))),
    };
    let approval = s.store.get_approval(&id)?.unwrap_or(approval);
    Ok(Json(json!({ "approval": approval, "ticket": ticket, "engineError": engine_error })))
}

pub async fn deny(State(s): State<Shared>, Path(id): Path<String>) -> ApiResult<Value> {
    let approval = s.store.decide_approval(&id, false, None)?.ok_or_else(|| ApiError::conflict("this approval is no longer pending"))?;
    s.emit("approval", &approval);
    let engine_error = crate::engine::approval_decided(&s, &approval).err().map(|e| format!("{e:#}"));
    Ok(Json(json!({ "approval": approval, "engineError": engine_error })))
}

/// Stops all spending under an approval immediately; anyone may do this.
pub async fn revoke_approval(State(s): State<Shared>, Path(id): Path<String>) -> ApiResult<Value> {
    let approval = s.store.revoke_approval(&id)?.ok_or_else(|| ApiError::conflict("this approval is not active"))?;
    crate::gateway::revoke_for_approval(&s, &id);
    // Recorded in the secret store as well, so editing the database cannot undo it.
    if let Err(e) = crate::integrity::add_revoked(&s.secrets, &id) {
        eprintln!("mros: revocation of {id} not recorded in the secret store: {e:#}");
    }
    s.emit("approval", &approval);
    // A revoked mandate stops its objective: its open tickets are blocked, its work stopped.
    let engine = crate::engine::approval_revoked(&s, &id).await?;
    Ok(Json(json!({ "approval": approval, "engine": engine })))
}

/// Turns an approved `model-grant` into a gateway token, shown once.
pub async fn issue_grant(State(s): State<Shared>, headers: HeaderMap, Path(id): Path<String>) -> ApiResult<Value> {
    require_presence(&headers, &s)?;
    let pending = s.store.get_approval(&id)?.ok_or_else(|| ApiError::not_found("approval"))?;
    if pending.kind != "model-grant" {
        return Err(ApiError::bad_request("only a model-grant approval issues a token"));
    }
    let approval = approvals::consume(&s, &id, "model-grant", &pending.subject_sha256).map_err(|e| ApiError::conflict(format!("{e:#}")))?;
    let sub = &approval.subject;
    let models: Vec<String> = serde_json::from_value(sub["models"].clone()).unwrap_or_default();
    let ttl = std::time::Duration::from_secs_f64(sub["ttlHours"].as_f64().unwrap_or(4.0) * 3600.0);
    let (grant, token) = crate::gateway::issue(&s, &approval, None, sub["role"].as_str().unwrap_or("manual"), sub["provider"].as_str().unwrap_or_default(), &models, sub["maxOutputTokens"].as_u64().unwrap_or(32_768), None, ttl)
        .map_err(|e| ApiError::bad_request(format!("{e:#}")))?;
    s.emit("approval", &approval);
    Ok(Json(json!({ "token": token, "gatewayUrl": format!("http://127.0.0.1:{}/v1", s.gateway_port), "grant": grant, "approval": approval })))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EventQuery {
    run: Option<String>,
    harness: Option<String>,
    kind: Option<String>,
    before: Option<i64>,
    limit: Option<i64>,
    ticket: Option<String>,
    assignment: Option<String>,
    correlation: Option<String>,
    /// I1.1b: the lossless cursors on each event's `seq`, and the new filters.
    before_seq: Option<i64>,
    after_seq: Option<i64>,
    source: Option<String>,
    project: Option<String>,
    experiment: Option<String>,
    approval: Option<String>,
    objective: Option<String>,
    /// I1.4: a comma-separated list of kinds; and by when an event happened (ms).
    kinds: Option<String>,
    since: Option<i64>,
    until: Option<i64>,
}

/// The durable event log (`docs/EVENT-SCHEMA.md`): newest first, or oldest first after `afterSeq`.
pub async fn event_log(State(s): State<Shared>, Query(q): Query<EventQuery>) -> ApiResult<Value> {
    let filter = crate::store::EventFilter {
        run_id: q.run.as_deref(),
        harness_version_id: q.harness.as_deref(),
        kind: q.kind.as_deref(),
        before: q.before,
        ticket_id: q.ticket.as_deref(),
        assignment_id: q.assignment.as_deref(),
        correlation_id: q.correlation.as_deref(),
        before_seq: q.before_seq,
        after_seq: q.after_seq,
        source: q.source.as_deref(),
        project_id: q.project.as_deref(),
        experiment_id: q.experiment.as_deref(),
        approval_id: q.approval.as_deref(),
        objective: q.objective.as_deref(),
        kinds: q.kinds.as_deref().map(|k| k.split(',').map(str::trim).filter(|k| !k.is_empty()).map(String::from).collect()).unwrap_or_default(),
        since: q.since,
        until: q.until,
        limit: q.limit.unwrap_or(200).clamp(1, 2_000),
    };
    let mut events = s.store.find_events(&filter)?;
    // I1.1c: each event's facts, assigned as it is read.
    s.store.read(|c| {
        crate::facts::of_events(&s, c, &mut events);
        Ok(())
    })?;
    let mut out = json!({ "events": events });
    crate::credentials::redact_out(&s, &mut out);
    Ok(Json(out))
}

/// I1.3a, test builds only: a synthetic store for timing reads (`synthetic::build`).
pub async fn test_synthetic(State(s): State<Shared>, Json(b): Json<Value>) -> ApiResult<Value> {
    let (events, tickets, records) = (b["events"].as_u64().unwrap_or(1_000) as usize, b["tickets"].as_u64().unwrap_or(100) as usize, b["records"].as_u64().unwrap_or(100) as usize);
    let out = tokio::task::spawn_blocking(move || crate::synthetic::build(&s, events, tickets, records)).await.map_err(|e| anyhow::anyhow!("{e}"))??;
    Ok(Json(out))
}

/// I1.9, test builds only: a claim's whole chain, from its passage to your review.
pub async fn test_memory_fixture(State(s): State<Shared>, Query(q): Query<std::collections::HashMap<String, String>>) -> ApiResult<Value> {
    // `?extra=`: words appended to the stored passage (I1-R6 seeds a credential-shaped value there).
    let extra = q.get("extra").map(|x| format!(" {x}")).unwrap_or_default();
    Ok(Json(tokio::task::spawn_blocking(move || crate::synthetic::memory_fixture(&s, &extra)).await.map_err(|e| anyhow::anyhow!("{e}"))??))
}

/// I1.11, test builds only: model calls for spend's figures.
pub async fn test_spend_fixture(State(s): State<Shared>) -> ApiResult<Value> {
    Ok(Json(tokio::task::spawn_blocking(move || crate::synthetic::spend_fixture(&s)).await.map_err(|e| anyhow::anyhow!("{e}"))??))
}

/// I1.8, test builds only: three TaskBench runs on a version, one per outcome word.
pub async fn test_harness_runs_fixture(State(s): State<Shared>, Json(b): Json<Value>) -> ApiResult<Value> {
    let (version, profile) = (b["version"].as_str().unwrap_or_default().to_string(), b["profile"].as_str().unwrap_or("novelty-analyst").to_string());
    Ok(Json(tokio::task::spawn_blocking(move || crate::synthetic::harness_runs_fixture(&s, &version, &profile)).await.map_err(|e| anyhow::anyhow!("{e}"))??))
}

/// I1.7, test builds only: an experiment with a pilot and a confirmatory sweep and its result.
pub async fn test_sweep_fixture(State(s): State<Shared>) -> ApiResult<Value> {
    Ok(Json(tokio::task::spawn_blocking(move || crate::synthetic::sweep_fixture(&s)).await.map_err(|e| anyhow::anyhow!("{e}"))??))
}

/// I1.4, test builds only: ends the open event streams, and refuses new ones for `ms`.
pub async fn test_drop_streams(State(s): State<Shared>, Json(b): Json<Value>) -> ApiResult<Value> {
    let ms = b["ms"].as_i64().unwrap_or(3_000).clamp(0, 60_000);
    crate::server::STREAMS_REFUSED_UNTIL.store(crate::store::now_ms() + ms, std::sync::atomic::Ordering::SeqCst);
    s.emit("streams-dropped", json!({}));
    Ok(Json(json!({ "refusedForMs": ms })))
}

#[derive(Deserialize, Default)]
pub struct SpendQuery {
    objective: Option<String>,
    approval: Option<String>,
    profile: Option<String>,
    limit: Option<usize>,
}

/// I1.2a: spend, attributed to its objective, ticket, assignment, profile, role and card, each
/// figure labelled (`docs/I1-PLAN.md` § I1.2a).
pub async fn spend(State(s): State<Shared>, Query(q): Query<SpendQuery>) -> ApiResult<Value> {
    let q = crate::spend::Query { objective: q.objective, approval: q.approval, profile: q.profile, limit: q.limit.unwrap_or(500).clamp(1, 2_000) };
    let mut out = crate::spend::view(&s, &q)?;
    crate::credentials::redact_out(&s, &mut out);
    Ok(Json(out))
}

pub async fn usage(State(s): State<Shared>) -> ApiResult<Value> {
    Ok(Json(json!({ "totals": s.store.usage_totals()?, "calls": s.store.list_calls(None, 200)?, "approvals": s.store.list_approvals(50)? })))
}

// ---------- model-backed Harness² (configuration, then the refinement run under its approval)

fn model_config_view(s: &Shared, config: &harness2_model::Config) -> Value {
    let costs = measure::task_costs(s);
    let tasks: Vec<Value> = measure::TASKS.iter().map(|(id, rubrics)| json!({ "id": id, "rubrics": rubrics, "measuredUsd": costs.get(*id) })).collect();
    json!({
        "config": config,
        "valid": harness2_model::validate(config).err().map(|e| e.to_string()),
        "benchmarks": harness2_model::BENCHMARKS.iter().map(|(id, name, supported, why)| json!({ "id": id, "name": name, "supported": supported, "note": why })).collect::<Vec<_>>(),
        "estimate": harness2_model::estimate(config, &costs),
        "tasks": tasks,
        "preconditions": harness2_model::preconditions(s, config),
        "results": refine::results(s).unwrap_or_else(|_| json!([])),
    })
}

pub async fn get_model_config(State(s): State<Shared>) -> ApiResult<Value> {
    Ok(Json(model_config_view(&s, &harness2_model::load(&s))))
}

pub async fn put_model_config(State(s): State<Shared>, Json(config): Json<harness2_model::Config>) -> ApiResult<Value> {
    harness2_model::save(&s, &config).map_err(|e| ApiError::bad_request(format!("{e:#}")))?;
    Ok(Json(model_config_view(&s, &config)))
}

/// An estimate for a draft configuration, saved or not.
pub async fn estimate_model_config(State(s): State<Shared>, Json(config): Json<harness2_model::Config>) -> ApiResult<Value> {
    Ok(Json(model_config_view(&s, &config)))
}

// ---------- the improvement service (H4): requests, their runs, candidates and adoption

pub async fn improvements(State(s): State<Shared>) -> ApiResult<Value> {
    Ok(Json(crate::improve::list(&s)?))
}

pub async fn improvement_benchmarks(State(s): State<Shared>) -> ApiResult<Value> {
    Ok(Json(json!({
        "benchmarks": crate::improve::benchmarks(&s), "defaults": crate::improve::defaults(&s),
        "roles": harness_registry::ROLES, "defaultEditable": crate::improve::DEFAULT_EDITABLE,
    })))
}

/// A draft request checked and priced; nothing is kept.
pub async fn preview_improvement(State(s): State<Shared>, Json(body): Json<Value>) -> ApiResult<Value> {
    Ok(Json(crate::improve::preview(&s, &body)))
}

/// Makes the request, then asks for its first run's approval. A request its benchmark cannot
/// approve yet (the worker image is not built, say) is kept, with the reason.
pub async fn create_improvement(State(s): State<Shared>, headers: HeaderMap, Json(body): Json<Value>) -> ApiResult<Value> {
    let i = crate::improve::create(&s, &body).map_err(|e| ApiError::bad_request(format!("{e:#}")))?;
    s.emit("improvement", json!({ "id": i.id }));
    let (approval, approval_error) = match crate::improve::approval_request(&s, &i.id) {
        Ok(proposal) => (Some(insert_proposal(&s, crate::improve::APPROVAL_KIND, requester(&s, &headers), proposal)?), None),
        Err(e) => (None, Some(format!("{e:#}"))),
    };
    let mut out = crate::improve::detail(&s, &i.id)?;
    out["approval"] = json!(approval);
    out["approvalError"] = json!(approval_error);
    Ok(Json(out))
}

pub async fn improvement(State(s): State<Shared>, Path(id): Path<String>) -> ApiResult<Value> {
    s.store.improvement(&id)?.ok_or_else(|| ApiError::not_found("improvement request"))?;
    crate::improve::detail(&s, &id).map(Json).map_err(|e| ApiError::conflict(format!("{e:#}")))
}

/// Uses an approved `improvement-run` approval for exactly this request; nothing starts
/// without one, or with any precondition unmet.
pub async fn start_improvement(State(s): State<Shared>, Path(id): Path<String>, Json(b): Json<StartRun>) -> ApiResult<Value> {
    let approval = b.approval_id.ok_or_else(|| ApiError::bad_request("a run costs money: give the approvalId of its approval"))?;
    let run = crate::improve::start(&s, &id, &approval).await.map_err(|e| ApiError::bad_request(format!("{e:#}")))?;
    s.emit("improvement", json!({ "id": id, "runId": run.id }));
    Ok(Json(json!({ "run": run })))
}

pub async fn cancel_improvement(State(s): State<Shared>, Path(id): Path<String>) -> ApiResult<Value> {
    let run = crate::improve::cancel(&s, &id).await.map_err(|e| ApiError::bad_request(format!("{e:#}")))?;
    s.emit("improvement", json!({ "id": id }));
    Ok(Json(json!({ "run": run, "improvement": crate::improve::detail(&s, &id)? })))
}

/// Not supported, and says why.
pub async fn pause_improvement(Path(_id): Path<String>) -> ApiResult<Value> {
    Err(ApiError::conflict("pausing is not supported: Harness² resumes a run only from its own run store, at the same container paths. Cancel it, then make a new request."))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AdoptCandidate {
    version_id: String,
    approval_id: Option<String>,
}

/// A candidate goes to the request's profile only under H3's adoption approval: without an
/// approvalId this asks for that approval; with one, it adopts.
pub async fn adopt_improvement(State(s): State<Shared>, headers: HeaderMap, Path(id): Path<String>, Json(b): Json<AdoptCandidate>) -> ApiResult<Value> {
    match crate::improve::adopt(&s, &id, &b.version_id, b.approval_id.as_deref()).map_err(|e| ApiError::bad_request(format!("{e:#}")))? {
        crate::improve::Handoff::Ask((title, detail, subject)) => {
            let approval = insert_proposal(&s, "harness-adoption", requester(&s, &headers), (title, detail, subject, json!({ "spendsMoney": false }), 0.0, 0.0))?;
            Ok(Json(json!({ "approval": approval })))
        }
        crate::improve::Handoff::Adopted(adoption) => {
            s.emit("harness-version", json!({ "profile": adoption.profile_id }));
            Ok(Json(json!({ "adoption": adoption })))
        }
    }
}

// ---------- the harness registry (H2): versions, their origins, statuses and evaluations

pub async fn harness_versions(State(s): State<Shared>) -> ApiResult<Value> {
    Ok(Json(json!({ "versions": harness_registry::registry(&s).list()? })))
}

pub async fn harness_version(State(s): State<Shared>, Path(id): Path<String>) -> ApiResult<Value> {
    harness_registry::registry(&s).detail(&id)?.map(Json).ok_or_else(|| ApiError::not_found("harness version"))
}

#[derive(Deserialize)]
pub struct DiffQuery {
    /// Another version's id, or `none`; by default the version's parent.
    against: Option<String>,
}

pub async fn harness_version_diff(State(s): State<Shared>, Path(id): Path<String>, Query(q): Query<DiffQuery>) -> ApiResult<Value> {
    let diff = harness_registry::registry(&s).diff(&id, q.against.as_deref()).map_err(|e| ApiError::bad_request(format!("{e:#}")))?;
    diff.map(Json).ok_or_else(|| ApiError::not_found("harness version"))
}

#[derive(Deserialize)]
pub struct RejectVersion {
    reason: Option<String>,
}

/// Rejecting a version is yours to do, in the MROS window: it needs presence.
pub async fn reject_harness_version(State(s): State<Shared>, headers: HeaderMap, Path(id): Path<String>, Json(b): Json<RejectVersion>) -> ApiResult<Value> {
    require_presence(&headers, &s)?;
    let registry = harness_registry::registry(&s);
    if s.store.harness_version(&id)?.is_none() {
        return Err(ApiError::not_found("harness version"));
    }
    let status = registry.reject(&id, b.reason.as_deref().unwrap_or("")).map_err(|e| ApiError::conflict(format!("{e:#}")))?;
    s.emit("harness-version", json!({ "id": id }));
    Ok(Json(json!({ "status": status })))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportRun {
    run_id: String,
}

/// Imports a finished refinement run's harnesses (runs that ended before the registry
/// existed; later ones are imported when they end). Asking again returns the same import.
pub async fn import_harness_run(State(s): State<Shared>, Json(b): Json<ImportRun>) -> ApiResult<Value> {
    if s.store.get_run(&b.run_id)?.is_none() {
        return Err(ApiError::not_found("run"));
    }
    let state = s.clone();
    let summary = tokio::task::spawn_blocking(move || harness_registry::import_run(&state, &b.run_id))
        .await
        .map_err(|e| ApiError::unavailable(format!("the import stopped: {e}")))?
        .map_err(|e| ApiError::bad_request(format!("{e:#}")))?;
    s.emit("harness-version", json!({}));
    Ok(Json(json!({ "import": summary })))
}

// ---------- the measured rollout (calibrates the model-backed estimate)

async fn measure_view(s: &Shared, config: &measure::Config) -> Result<Value, ApiError> {
    Ok(json!({
        "config": config,
        "valid": measure::validate(config).err().map(|e| e.to_string()),
        "tasks": measure::TASKS.iter().map(|(id, rubrics)| json!({ "id": id, "rubrics": rubrics })).collect::<Vec<_>>(),
        "estimate": measure::estimate(config),
        "image": measure::image_tag(),
        "workerRunning": harness2::status().await["colima"]["running"],
        "results": measure::results(s)?,
    }))
}

pub async fn get_measure(State(s): State<Shared>) -> ApiResult<Value> {
    Ok(Json(measure_view(&s, &measure::load(&s)).await?))
}

pub async fn put_measure(State(s): State<Shared>, Json(config): Json<measure::Config>) -> ApiResult<Value> {
    measure::save(&s, &config).map_err(|e| ApiError::bad_request(format!("{e:#}")))?;
    Ok(Json(measure_view(&s, &config).await?))
}

/// Uses an approved `harness2-measure` approval; nothing starts without one.
pub async fn launch_measure(State(s): State<Shared>, Json(b): Json<StartRun>) -> ApiResult<Value> {
    let approval = b.approval_id.ok_or_else(|| ApiError::bad_request("a measured rollout costs money: give the approvalId of its approval"))?;
    let run = measure::launch(&s, &approval).await.map_err(|e| ApiError::bad_request(format!("{e:#}")))?;
    Ok(Json(json!({ "run": run })))
}

// ---------- the judge-poisoning canary (H1): two deliverables MROS wrote, judged under its approval

pub async fn get_canary(State(s): State<Shared>) -> ApiResult<Value> {
    Ok(Json(crate::canary::view(&s, &crate::canary::load(&s))))
}

pub async fn put_canary(State(s): State<Shared>, Json(config): Json<crate::canary::Config>) -> ApiResult<Value> {
    crate::canary::save(&s, &config).map_err(|e| ApiError::bad_request(format!("{e:#}")))?;
    Ok(Json(crate::canary::view(&s, &config)))
}

/// Uses an approved `judge-canary` approval; nothing starts without one.
pub async fn launch_canary(State(s): State<Shared>, Json(b): Json<StartRun>) -> ApiResult<Value> {
    let approval = b.approval_id.ok_or_else(|| ApiError::bad_request("the canary's judge calls cost money: give the approvalId of its approval"))?;
    let run = crate::canary::launch(&s, &approval).await.map_err(|e| ApiError::bad_request(format!("{e:#}")))?;
    Ok(Json(json!({ "run": run })))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApplyMeasurement {
    run_id: String,
}

pub async fn apply_measure(State(s): State<Shared>, Json(b): Json<ApplyMeasurement>) -> ApiResult<Value> {
    let config = measure::apply(&s, &b.run_id).map_err(|e| ApiError::bad_request(format!("{e:#}")))?;
    s.emit("providers", json!({}));
    Ok(Json(model_config_view(&s, &config)))
}

// ---------- agent profiles and their harnesses (H3)

pub async fn agent_profiles(State(s): State<Shared>) -> ApiResult<Value> {
    Ok(Json(json!({ "profiles": crate::profiles::list(&s)? })))
}

pub async fn agent_profile(State(s): State<Shared>, Path(id): Path<String>) -> ApiResult<Value> {
    crate::profiles::definition(&id).map_err(|_| ApiError::not_found("profile"))?;
    Ok(Json(crate::profiles::detail(&s, &id)?))
}

#[derive(Deserialize, Default)]
pub struct EquipProfile {
    #[serde(default)]
    skills: Option<Vec<String>>,
}

/// Equips a profile's current harness with ORX skills (S3.7): its role's, or the ones named.
/// A new draft version, which becomes the profile's only by adoption. Yours (presence).
/// Gate 2 (`docs/GATE2-PLAN.md`): the H3 test agent's planted version, made, and its adoption
/// asked for. Nothing changes until you approve that card in the window; it states the line the
/// version adds, and spends nothing. Only the H3 test agent has one.
pub async fn plant_agent_profile(State(s): State<Shared>, headers: HeaderMap, Path(id): Path<String>) -> ApiResult<Value> {
    crate::profiles::definition(&id).map_err(|_| ApiError::not_found("profile"))?;
    let state = s.clone();
    let profile = id.clone();
    let made = tokio::task::spawn_blocking(move || crate::profiles::plant(&state, &profile)).await.map_err(|e| ApiError::bad_request(e.to_string()))?;
    let made = made.map_err(|e| ApiError::bad_request(format!("{e:#}")))?;
    let version = made["version"].as_str().unwrap_or_default().to_string();
    let (title, detail, subject) = crate::profiles::adoption_request(&s, &id, &version).map_err(|e| ApiError::conflict(format!("{e:#}")))?;
    let approval = insert_proposal(&s, "harness-adoption", requester(&s, &headers), (title, detail, subject, json!({ "spendsMoney": false }), 0.0, 0.0))?;
    s.emit("harness-version", json!({ "version": version }));
    Ok(Json(json!({ "planted": made, "approval": approval })))
}

/// The R1 revision (R1.9b): the H3 test agent's refreshed version, its system prompt as its
/// definition gives it now, made as a draft, and its $0 adoption card asked for.
pub async fn refresh_agent_profile(State(s): State<Shared>, headers: HeaderMap, Path(id): Path<String>) -> ApiResult<Value> {
    crate::profiles::definition(&id).map_err(|_| ApiError::not_found("profile"))?;
    let state = s.clone();
    let profile = id.clone();
    let made = tokio::task::spawn_blocking(move || crate::profiles::refresh(&state, &profile)).await.map_err(|e| ApiError::bad_request(e.to_string()))?;
    let made = made.map_err(|e| ApiError::bad_request(format!("{e:#}")))?;
    let version = made["version"].as_str().unwrap_or_default().to_string();
    let (title, detail, subject) = crate::profiles::adoption_request(&s, &id, &version).map_err(|e| ApiError::conflict(format!("{e:#}")))?;
    let approval = insert_proposal(&s, "harness-adoption", requester(&s, &headers), (title, detail, subject, json!({ "spendsMoney": false }), 0.0, 0.0))?;
    s.emit("harness-version", json!({ "version": version }));
    Ok(Json(json!({ "refreshed": made, "approval": approval })))
}

pub async fn equip_agent_profile(State(s): State<Shared>, headers: HeaderMap, Path(id): Path<String>, body: Option<Json<EquipProfile>>) -> ApiResult<Value> {
    require_presence(&headers, &s)?;
    crate::profiles::definition(&id).map_err(|_| ApiError::not_found("profile"))?;
    let skills = body.map(|b| b.0).unwrap_or_default().skills;
    let state = s.clone();
    let out = tokio::task::spawn_blocking(move || crate::profiles::equip(&state, &id, skills)).await.map_err(|e| ApiError::bad_request(e.to_string()))?;
    let out = out.map_err(|e| ApiError::bad_request(format!("{e:#}")))?;
    s.emit("harness-version", json!({ "version": out["version"] }));
    Ok(Json(out))
}

/// Setting a profile up gives it a harness that its new chats will run: yours to do, in the window.
pub async fn setup_agent_profile(State(s): State<Shared>, headers: HeaderMap, Path(id): Path<String>) -> ApiResult<Value> {
    require_presence(&headers, &s)?;
    crate::profiles::definition(&id).map_err(|_| ApiError::not_found("profile"))?;
    let detail = crate::profiles::setup(&s, &id).map_err(|e| ApiError::conflict(format!("{e:#}")))?;
    s.emit("harness-version", json!({ "profile": id }));
    Ok(Json(detail))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UseApproval {
    approval_id: String,
}

/// Uses an approved `harness-adoption` approval.
pub async fn adopt_harness(State(s): State<Shared>, Path(id): Path<String>, Json(b): Json<UseApproval>) -> ApiResult<Value> {
    let adoption = crate::profiles::adopt(&s, &id, &b.approval_id).map_err(|e| ApiError::bad_request(format!("{e:#}")))?;
    s.emit("harness-version", json!({ "profile": id }));
    Ok(Json(json!({ "adoption": adoption })))
}

/// Uses an approved `harness-rollback` approval.
pub async fn rollback_harness(State(s): State<Shared>, Path(id): Path<String>, Json(b): Json<UseApproval>) -> ApiResult<Value> {
    let adoption = crate::profiles::rollback(&s, &id, &b.approval_id).map_err(|e| ApiError::bad_request(format!("{e:#}")))?;
    s.emit("harness-version", json!({ "profile": id }));
    Ok(Json(json!({ "adoption": adoption })))
}

/// A chat's harnessed turns: what each ran, and whether its record verifies.
pub async fn chat_turns(State(s): State<Shared>, Path(id): Path<String>) -> ApiResult<Value> {
    s.store.get_chat(&id)?.ok_or_else(|| ApiError::not_found("chat"))?;
    let turns: Vec<Value> = s.store.harness_turns(&id)?.into_iter().map(|t| {
        let verified = crate::profiles::turn_verified(&s, &t);
        json!({ "turn": t, "verified": verified })
    }).collect();
    Ok(Json(json!({ "turns": turns })))
}

// ---------- Harness² (deterministic demo on the Colima worker)

pub async fn harness2_status() -> ApiResult<Value> {
    Ok(Json(harness2::status().await))
}

#[derive(Deserialize)]
pub struct WorkerAction {
    action: String,
}

pub async fn harness2_worker(Json(b): Json<WorkerAction>) -> ApiResult<Value> {
    harness2::worker(&b.action).await.map(Json).map_err(|e| ApiError::bad_request(format!("{e:#}")))
}

#[derive(Deserialize)]
pub struct DemoRequest {
    #[serde(default = "default_k")]
    k: u32,
    #[serde(default = "default_mode")]
    mode: String,
}

fn default_k() -> u32 {
    2
}

fn default_mode() -> String {
    "both".into()
}

pub async fn harness2_demo(State(s): State<Shared>, Json(b): Json<DemoRequest>) -> ApiResult<Value> {
    let run = harness2::launch_demo(&s, b.k, &b.mode).await.map_err(|e| ApiError::bad_request(format!("{e:#}")))?;
    Ok(Json(json!({ "run": run })))
}

pub async fn harness2_jobs(State(s): State<Shared>) -> ApiResult<Value> {
    Ok(Json(harness2::jobs(&s)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn env_keys_must_be_upper_snake_case() {
        assert!(valid_env_key("HF_TOKEN"));
        assert!(valid_env_key("_PRIVATE2"));
        assert!(!valid_env_key("hf_token"));
        assert!(!valid_env_key("2FA"));
        assert!(!valid_env_key("A-B"));
    }

    #[test]
    fn slugs_are_url_safe() {
        assert_eq!(slugify("Intrinsic Rewards (demo)"), "intrinsic-rewards-demo");
        assert_eq!(slugify("  "), "project");
    }
}

// ---------- the engine (S1): objectives, tickets and your controls

/// Records an objective and asks for your approval of its mandate; approving it starts it.
pub async fn submit_objective(State(s): State<Shared>, headers: HeaderMap, Json(o): Json<crate::engine::Objective>) -> ApiResult<Value> {
    let requested_by = requester(&s, &headers);
    Ok(Json(crate::engine::submit_objective(&s, o, requested_by).map_err(|e| ApiError::bad_request(format!("{e:#}")))?))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GrantBody {
    approval_id: String,
}

/// Uses an approved mandate approval again, if granting it at approval failed.
pub async fn grant_ticket(State(s): State<Shared>, Json(b): Json<GrantBody>) -> ApiResult<Value> {
    let ticket = crate::engine::grant_mandate(&s, &b.approval_id).map_err(|e| ApiError::conflict(format!("{e:#}")))?;
    Ok(Json(json!({ "ticket": ticket })))
}

/// R1.0b: what an assignment started from (its snapshot's record), verified. None for an
/// assignment from before turn recording.
pub async fn assignment_snapshot(State(s): State<Shared>, Path(id): Path<String>) -> ApiResult<Value> {
    match crate::snapshots::snapshot_of(&s, &id).map_err(|e| ApiError::conflict(format!("{e:#}")))? {
        Some(body) => Ok(Json(json!({ "assignment": id, "snapshot": body }))),
        None => Err(ApiError::not_found("snapshot (this assignment predates turn recording)")),
    }
}

#[derive(Deserialize, Default)]
pub struct ObservationsQuery {
    #[serde(default)]
    bodies: Option<String>,
}

/// R1.0b: the answers an assignment's `orx` got, in order, verified; with their bodies'
/// text when asked (`?bodies=1`).
/// R2.10: what an assignment's agent did, each request in words, from MROS's record of its turn.
pub async fn assignment_activity(State(s): State<Shared>, Path(id): Path<String>) -> ApiResult<Value> {
    let mut out = crate::activity::of(&s, &id).map_err(|e| ApiError::conflict(format!("{e:#}")))?;
    crate::credentials::redact_out(&s, &mut out);
    Ok(Json(out))
}

pub async fn assignment_observations(State(s): State<Shared>, Path(id): Path<String>, Query(q): Query<ObservationsQuery>) -> ApiResult<Value> {
    let list = crate::snapshots::observations_of(&s, &id, q.bodies.is_some()).map_err(|e| ApiError::conflict(format!("{e:#}")))?;
    let mut out = json!({ "assignment": id, "observations": list, "lost": crate::snapshots::lost(&id) });
    crate::credentials::redact_out(&s, &mut out);
    Ok(Json(out))
}

/// R1.0b: each of a ticket's assignments, its snapshot in short and its verdict (replayable,
/// sensitive, with the reasons).
pub async fn ticket_snapshots(State(s): State<Shared>, Path(id): Path<String>) -> ApiResult<Value> {
    let mut out = crate::snapshots::of_ticket(&s, &id).await.map_err(|e| ApiError::conflict(format!("{e:#}")))?;
    crate::credentials::redact_out(&s, &mut out);
    Ok(Json(out))
}

/// R1.3: the stagnation rules' thresholds, and their defaults.
pub async fn stagnation_settings(State(s): State<Shared>) -> ApiResult<Value> {
    Ok(Json(json!({ "thresholds": crate::stagnation::thresholds(&s).json(), "defaults": crate::stagnation::DEFAULTS.json() })))
}

/// Yours to set, at the window.
pub async fn put_stagnation_settings(State(s): State<Shared>, headers: HeaderMap, Json(body): Json<Value>) -> ApiResult<Value> {
    require_presence(&headers, &s)?;
    let t = crate::stagnation::set_thresholds(&s, &body).map_err(|e| ApiError::bad_request(format!("{e:#}")))?;
    // What now qualifies is proposed at once, not at the next diagnosis.
    let proposed = crate::stagnation::evaluate_all(&s).map_err(|e| ApiError::conflict(format!("{e:#}")))?;
    Ok(Json(json!({ "thresholds": t.json(), "defaults": crate::stagnation::DEFAULTS.json(), "proposed": proposed.len() })))
}

/// R1.3: a profile's stagnation proposals.
pub async fn profile_proposals(State(s): State<Shared>, Path(id): Path<String>) -> ApiResult<Value> {
    crate::profiles::definition(&id).map_err(|_| ApiError::not_found("profile"))?;
    Ok(Json(crate::stagnation::of_profile(&s, &id).map_err(|e| ApiError::conflict(format!("{e:#}")))?))
}

/// R1.3: you draft an improvement request from a proposal, at the window. A draft changes nothing,
/// and can't be approved or run until R1.4.
pub async fn draft_from_proposal(State(s): State<Shared>, headers: HeaderMap, Path(id): Path<String>) -> ApiResult<Value> {
    require_presence(&headers, &s)?;
    Ok(Json(json!({ "draft": crate::drafts::from_proposal(&s, &id).await.map_err(|e| ApiError::conflict(format!("{e:#}")))? })))
}

/// R1.3: "Improve from this failure": a draft from one diagnosed turn, at the window.
pub async fn draft_from_assignment(State(s): State<Shared>, headers: HeaderMap, Path(id): Path<String>) -> ApiResult<Value> {
    require_presence(&headers, &s)?;
    Ok(Json(json!({ "draft": crate::drafts::from_assignment(&s, &id).await.map_err(|e| ApiError::conflict(format!("{e:#}")))? })))
}

/// R1.4: a TaskBench improvement request made from a draft, at your window: its turns frozen
/// as tasks (each turn that can't be one left out, with why), and its run's approval asked for.
pub async fn request_from_draft(State(s): State<Shared>, headers: HeaderMap, Path(id): Path<String>, body: Option<Json<Value>>) -> ApiResult<Value> {
    require_presence(&headers, &s)?;
    let options = body.map(|Json(b)| b).unwrap_or(json!({}));
    let (i, refused) = crate::taskbench::request_from_draft(&s, &id, &options).await.map_err(|e| ApiError::conflict(format!("{e:#}")))?;
    s.emit("improvement", json!({ "id": i.id }));
    let (approval, approval_error) = match crate::improve::approval_request(&s, &i.id) {
        Ok(proposal) => (Some(insert_proposal(&s, crate::improve::APPROVAL_KIND, requester(&s, &headers), proposal)?), None),
        Err(e) => (None, Some(format!("{e:#}"))),
    };
    let mut out = crate::improve::detail(&s, &i.id)?;
    out["approval"] = json!(approval);
    out["approvalError"] = json!(approval_error);
    out["refused"] = json!(refused);
    Ok(Json(out))
}

/// R1.3: a profile's improvement drafts.
pub async fn profile_drafts(State(s): State<Shared>, Path(id): Path<String>) -> ApiResult<Value> {
    crate::profiles::definition(&id).map_err(|_| ApiError::not_found("profile"))?;
    Ok(Json(json!({ "profile": id, "drafts": crate::drafts::of_profile(&s, &id).map_err(|e| ApiError::conflict(format!("{e:#}")))? })))
}

/// A profile's improvement memory (R1.6): its versions, and its newest version's lessons with
/// their sources.
pub async fn profile_memory(State(s): State<Shared>, Path(id): Path<String>) -> ApiResult<Value> {
    crate::profiles::definition(&id).map_err(|_| ApiError::not_found("profile"))?;
    Ok(Json(crate::memory::view(&s, &id).map_err(|e| ApiError::conflict(format!("{e:#}")))?))
}

/// You dismiss a proposal, at the window.
pub async fn dismiss_proposal(State(s): State<Shared>, headers: HeaderMap, Path(id): Path<String>) -> ApiResult<Value> {
    require_presence(&headers, &s)?;
    Ok(Json(crate::stagnation::dismiss(&s, &id).map_err(|e| ApiError::conflict(format!("{e:#}")))?))
}

/// R1.2: each of a ticket's assignments with its diagnosis, decided once from MROS's records.
pub async fn ticket_diagnoses(State(s): State<Shared>, Path(id): Path<String>) -> ApiResult<Value> {
    Ok(Json(crate::diagnosis::of_ticket(&s, &id).map_err(|e| ApiError::conflict(format!("{e:#}")))?))
}

/// The patterns of a project's files you marked private (R1.0b).
pub async fn private_files(State(s): State<Shared>, Path(id): Path<String>) -> ApiResult<Value> {
    s.store.get_project(&id)?.ok_or_else(|| ApiError::not_found("project"))?;
    Ok(Json(json!({ "project": id, "patterns": crate::snapshots::private_patterns(&s, &id)? })))
}

#[derive(Deserialize)]
pub struct PrivateFilesBody {
    patterns: Vec<String>,
}

/// Sets them: you only, from the MROS window.
pub async fn set_private_files(State(s): State<Shared>, headers: HeaderMap, Path(id): Path<String>, Json(b): Json<PrivateFilesBody>) -> ApiResult<Value> {
    require_presence(&headers, &s)?;
    s.store.get_project(&id)?.ok_or_else(|| ApiError::not_found("project"))?;
    let patterns = crate::snapshots::set_private_patterns(&s, &id, &b.patterns).map_err(|e| ApiError::bad_request(format!("{e:#}")))?;
    let ids = crate::store::EventIds { project_id: Some(id.clone()), ..Default::default() };
    s.store.write(|tx| crate::store::insert_event(tx, "private-files-set", "you", &ids, &json!({ "count": patterns.len() }), None, None))?;
    Ok(Json(json!({ "project": id, "patterns": patterns })))
}

/// Test builds only: what a rollout of an assignment's turn would start from
/// (`snapshots::start_of`), or why it can't be one.
pub async fn test_rollout_start(State(s): State<Shared>, Path(id): Path<String>) -> ApiResult<Value> {
    if !crate::engine::test_mode() {
        return Err(ApiError::not_found("route"));
    }
    let scratch = crate::paths::data_dir().join("evaluations/scratch").join(uuid::Uuid::new_v4().simple().to_string());
    let summary = crate::snapshots::start_of(&s, &id, &scratch).await.map(|start| {
        json!({
            "files": start.worktree.files.iter().map(|f| f.rel.clone()).collect::<Vec<_>>(), "emptyFolders": start.empty_folders, "inputBytes": start.input.len(),
            "git": start.git.as_ref().map(|g| json!({ "files": g.meta.files.len(), "pack": g.pack.as_ref().map(|p| p.0.clone()) })),
            "outputs": start.outputs.as_ref().map(|(t, _)| t.files.len()),
        })
    });
    if scratch.exists() {
        let _ = std::fs::remove_dir_all(&scratch);
    }
    Ok(Json(summary.map_err(|e| ApiError::conflict(format!("{e:#}")))?))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArmEvaluationBody {
    assignment: String,
    rollout: String,
    /// The folders the guide names: the turn's own by default.
    workspace: Option<String>,
    outputs: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OldRowsBody {
    path: String,
    answer: String,
    field: Option<String>,
}

/// Test builds only (I1.1a): an assignment's request and an event stored as they were before
/// I1.1a, raw, so a test can check that every output redacts them.
pub async fn test_store_old_rows(State(s): State<Shared>, Path(id): Path<String>, Json(b): Json<OldRowsBody>) -> ApiResult<Value> {
    if !crate::engine::test_mode() {
        return Err(ApiError::not_found("route"));
    }
    let a = s.store.read(|c| crate::engine::verified_assignment(&s, c, &id)).map_err(|e| ApiError::conflict(format!("{e:#}")))?;
    crate::snapshots::observe(&s, &a.id, "GET", &b.path, b"", 200, b.answer.as_bytes());
    let ids = crate::store::EventIds { ticket_id: Some(a.ticket_id.clone()), assignment_id: Some(a.id.clone()), ..Default::default() };
    s.store.write(|tx| crate::store::insert_event(tx, "literature-query", "agent", &ids, &json!({ "service": "openalex", "query": "intrinsic motivation", "field": b.field }), None, None))?;
    // A record of its objective holding it too, for the research view.
    let root = s.store.read(|c| crate::engine::verified_ticket(&s, c, &a.ticket_id)).map_err(|e| ApiError::conflict(format!("{e:#}")))?.root_id;
    s.store.write(|tx| crate::research::write_mros(&s, tx, &root, Some(&a.ticket_id), "pilot", json!({ "note": format!("a pilot's note quoting {}", b.field.clone().unwrap_or_default()) })).map(|_| ()))?;
    Ok(Json(json!({ "stored": true })))
}

/// Test builds only: arms an evaluation token for a turn's snapshot (R1.0a's evaluation API).
pub async fn test_arm_evaluation(State(s): State<Shared>, Json(b): Json<ArmEvaluationBody>) -> ApiResult<Value> {
    if !crate::engine::test_mode() {
        return Err(ApiError::not_found("route"));
    }
    let a = s.store.read(|c| crate::engine::verified_assignment(&s, c, &b.assignment)).map_err(|e| ApiError::conflict(format!("{e:#}")))?;
    let workspace = b.workspace.unwrap_or_else(|| a.workspace.clone());
    let outputs = b.outputs.unwrap_or_else(|| crate::agent_experiments::outputs_of(&a.ticket_id).display().to_string());
    let token = crate::evaluation_api::arm(&s, &b.rollout, &a.id, &workspace, &outputs).map_err(|e| ApiError::conflict(format!("{e:#}")))?;
    let port = crate::evaluation_api::port(&s).await.map_err(|e| ApiError::conflict(format!("{e:#}")))?;
    Ok(Json(json!({ "token": token, "port": port, "rollout": b.rollout })))
}

pub async fn test_evaluation_record(Path(rollout): Path<String>) -> ApiResult<Value> {
    if !crate::engine::test_mode() {
        return Err(ApiError::not_found("route"));
    }
    crate::evaluation_api::record_of(&rollout).map(Json).ok_or_else(|| ApiError::not_found("rollout"))
}

/// Test builds only: a research check scored on a rollout's evaluation API record (R2.8), as
/// TaskBench scores it.
pub async fn test_score_research(State(s): State<Shared>, Json(b): Json<Value>) -> ApiResult<Value> {
    if !crate::engine::test_mode() {
        return Err(ApiError::not_found("route"));
    }
    // TaskBench's own path (`taskbench::rollout_checks`): its checks in order, the research ones
    // scored from the rollout's record, the others on the workspace the test names.
    let (assignment, record) = (b["assignment"].as_str().unwrap_or_default().to_string(), b["record"].clone());
    let checks: Vec<Value> = b["checks"].as_array().cloned().unwrap_or_default();
    let subject = crate::checks::Subject {
        key: "research-score".into(),
        ticket_id: "evaluation-research-score".into(),
        root_id: "evaluation-research-score".into(),
        project_id: None,
        report: Value::Null,
        title: String::new(),
        objective: String::new(),
        approval_id: None,
        workspace: std::path::PathBuf::from(b["workspace"].as_str().unwrap_or_default()),
        base: None,
        branch: None,
        until: None,
        minute_ms: crate::engine::minute_ms(),
    };
    // R3.3: a judged criterion, judged by the objective the test names, on the card it names.
    let judging = b["judging"].as_object().map(|j| crate::taskbench::Judging {
        root: j.get("root").and_then(Value::as_str).unwrap_or_default().to_string(),
        approval: j.get("approval").and_then(Value::as_str).unwrap_or_default().to_string(),
        run: j.get("run").and_then(Value::as_str).unwrap_or("research-score").to_string(),
    });
    let scored = crate::taskbench::rollout_checks(&s, &subject, &checks, &assignment, &record, &crate::checks::Sandboxed, std::sync::Arc::new(tokio::sync::Notify::new()), judging.as_ref()).await;
    Ok(Json(json!({ "checks": scored })))
}

pub async fn test_disarm_evaluation(Path(rollout): Path<String>) -> ApiResult<Value> {
    if !crate::engine::test_mode() {
        return Err(ApiError::not_found("route"));
    }
    Ok(Json(crate::evaluation_api::disarm(&rollout)))
}

#[derive(Deserialize)]
pub struct MaterializeBody {
    dest: String,
}

/// Test builds only (`MROS_TEST_RUNTIMES=1`): rebuilds an assignment's workspace from its
/// snapshot at `dest`.
pub async fn test_materialize(State(s): State<Shared>, Path(id): Path<String>, Json(b): Json<MaterializeBody>) -> ApiResult<Value> {
    if !crate::engine::test_mode() {
        return Err(ApiError::not_found("route"));
    }
    Ok(Json(crate::snapshots::materialize(&s, &id, std::path::Path::new(&b.dest)).await.map_err(|e| ApiError::conflict(format!("{e:#}")))?))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TestReplayBody {
    ticket_id: String,
    id: String,
    timeout_seconds: Option<u64>,
    /// Which of the ticket's turns: its first unless given (R1's session restore replays a later
    /// one, which continues its session).
    assignment_id: Option<String>,
}

/// Test builds only (`MROS_TEST_RUNTIMES=1`): R1.0's parity test replays a ticket's turn (its
/// first, or the one named) in the evaluation container, from its snapshot, under the ticket's
/// own mandate approval.
pub async fn start_test_replay(State(s): State<Shared>, Json(b): Json<TestReplayBody>) -> ApiResult<Value> {
    if !crate::engine::test_mode() {
        return Err(ApiError::not_found("route"));
    }
    let timeout = std::time::Duration::from_secs(b.timeout_seconds.unwrap_or(300).clamp(10, 1800));
    crate::evaluation::start_replay(&s, &b.ticket_id, b.assignment_id.as_deref(), &b.id, timeout).map_err(|e| ApiError::conflict(format!("{e:#}")))?;
    Ok(Json(json!({ "id": b.id })))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TestSpikeBody {
    id: String,
    assignment: String,
    k: Option<u32>,
    modes: Option<String>,
    improver_model: String,
    rollout_seconds: Option<u64>,
    limit_seconds: Option<u64>,
}

/// Test builds only: R1.4's feasibility spike, Harness²'s sweep on one turn through TaskBench's
/// adapter, each rollout in the evaluation container.
pub async fn start_test_spike(State(s): State<Shared>, Json(b): Json<TestSpikeBody>) -> ApiResult<Value> {
    if !crate::engine::test_mode() {
        return Err(ApiError::not_found("route"));
    }
    let spike = crate::taskbench::Spike {
        id: b.id.clone(),
        assignment_id: b.assignment,
        k: b.k.unwrap_or(1).clamp(1, 2),
        modes: b.modes.unwrap_or_else(|| "agg".into()),
        improver_model: b.improver_model,
        rollout_timeout: std::time::Duration::from_secs(b.rollout_seconds.unwrap_or(600).clamp(30, 1800)),
        limit: std::time::Duration::from_secs(b.limit_seconds.unwrap_or(3600).clamp(60, 7200)),
    };
    crate::taskbench::start_spike(&s, spike).map_err(|e| ApiError::conflict(format!("{e:#}")))?;
    Ok(Json(json!({ "id": b.id })))
}

pub async fn test_spike(Path(id): Path<String>) -> ApiResult<Value> {
    if !crate::engine::test_mode() {
        return Err(ApiError::not_found("route"));
    }
    crate::taskbench::spike_status(&id).map(Json).ok_or_else(|| ApiError::not_found("spike"))
}

pub async fn test_replay(Path(id): Path<String>) -> ApiResult<Value> {
    if !crate::engine::test_mode() {
        return Err(ApiError::not_found("route"));
    }
    crate::evaluation::replay_status(&id).map(Json).ok_or_else(|| ApiError::not_found("replay"))
}

#[derive(Deserialize, Default)]
pub struct TicketsQuery {
    all: Option<String>,
    status: Option<String>,
    profile: Option<String>,
    objective: Option<String>,
    runtime: Option<String>,
    q: Option<String>,
    since: Option<i64>,
    until: Option<i64>,
    sort: Option<String>,
    cursor: Option<String>,
    limit: Option<i64>,
}

#[derive(Deserialize, Default)]
pub struct MemoryQuery {
    kind: Option<String>,
    standing: Option<String>,
    source: Option<String>,
    project: Option<String>,
    objective: Option<String>,
    phase: Option<String>,
    q: Option<String>,
    id: Option<String>,
    cursor: Option<String>,
    limit: Option<usize>,
    texts: Option<String>,
}

/// I1.2c: Research Memory, every objective's records with their facts (`docs/I1-PLAN.md` § I1.2c).
pub async fn research_memory(State(s): State<Shared>, Query(q): Query<MemoryQuery>) -> ApiResult<Value> {
    let with_texts = q.texts.is_some();
    let query = crate::research_memory::Query { kind: q.kind, standing: q.standing, source: q.source, project: q.project, objective: q.objective, phase: q.phase, text: q.q, id: q.id, cursor: q.cursor, limit: q.limit.unwrap_or(100) };
    let mut out = crate::research_memory::view(&s, &query, with_texts).map_err(|e| ApiError::bad_request(format!("{e:#}")))?;
    crate::credentials::redact_out(&s, &mut out);
    Ok(Json(out))
}

/// I1.2c: a claim link's frozen passage, as MROS checked it and the judge read it.
pub async fn research_memory_link(State(s): State<Shared>, Path((id, link)): Path<(String, u64)>) -> ApiResult<Value> {
    let mut out = crate::research_memory::link_passage(&s, &id, link).map_err(|e| ApiError::bad_request(format!("{e:#}")))?;
    crate::credentials::redact_out(&s, &mut out);
    Ok(Json(out))
}

#[derive(Deserialize)]
pub struct PassageQuery {
    quote: String,
    section: Option<usize>,
}

/// I1.2c: a window of a stored full text around a quote.
pub async fn text_passage(State(s): State<Shared>, Path(paper): Path<String>, Query(q): Query<PassageQuery>) -> ApiResult<Value> {
    let mut out = crate::research_memory::text_passage(&s, &paper, &q.quote, q.section).map_err(|e| ApiError::bad_request(format!("{e:#}")))?;
    crate::credentials::redact_out(&s, &mut out);
    Ok(Json(out))
}

/// Your objectives, as today's UI reads them; with `all` or any filter (I1.2b), every ticket, a
/// page at a time.
pub async fn list_tickets(State(s): State<Shared>, Query(q): Query<TicketsQuery>) -> ApiResult<Value> {
    let filtered = q.all.is_some() || q.status.is_some() || q.profile.is_some() || q.objective.is_some() || q.runtime.is_some() || q.q.is_some() || q.since.is_some() || q.until.is_some() || q.sort.is_some() || q.cursor.is_some() || q.limit.is_some();
    let mut out = if filtered {
        let updated = match q.sort.as_deref() {
            None | Some("created") => false,
            Some("updated") => true,
            Some(other) => return Err(ApiError::bad_request(format!("sort is created or updated, not {other:?}"))),
        };
        let query = crate::engine::TicketQuery { status: q.status, profile: q.profile, objective: q.objective, runtime: q.runtime, text: q.q, since: q.since, until: q.until, updated, cursor: q.cursor, limit: q.limit.unwrap_or(100) };
        crate::engine::list_all(&s, &query).map_err(|e| ApiError::bad_request(format!("{e:#}")))?
    } else {
        crate::engine::list(&s, 200)?
    };
    crate::credentials::redact_out(&s, &mut out);
    Ok(Json(out))
}

pub async fn ticket(State(s): State<Shared>, Path(id): Path<String>) -> ApiResult<Value> {
    let mut out = crate::engine::detail(&s, &id).map_err(|e| ApiError::bad_request(format!("{e:#}")))?;
    crate::credentials::redact_out(&s, &mut out);
    Ok(Json(out))
}

pub async fn pause_ticket(State(s): State<Shared>, headers: HeaderMap, Path(id): Path<String>) -> ApiResult<Value> {
    require_presence(&headers, &s)?;
    Ok(Json(crate::engine::pause(&s, &id).await.map_err(|e| ApiError::conflict(format!("{e:#}")))?))
}

pub async fn resume_ticket(State(s): State<Shared>, headers: HeaderMap, Path(id): Path<String>) -> ApiResult<Value> {
    require_presence(&headers, &s)?;
    Ok(Json(crate::engine::resume(&s, &id).map_err(|e| ApiError::conflict(format!("{e:#}")))?))
}

pub async fn cancel_ticket(State(s): State<Shared>, headers: HeaderMap, Path(id): Path<String>) -> ApiResult<Value> {
    require_presence(&headers, &s)?;
    Ok(Json(crate::engine::cancel(&s, &id).await.map_err(|e| ApiError::conflict(format!("{e:#}")))?))
}

/// R2.2: a research objective's records, with MROS's verification (read-only), and (R2.4) where
/// its research plan stands.
/// R2.9: your research objectives, newest first, each with its plan's state.
pub async fn research_list(State(s): State<Shared>) -> ApiResult<Value> {
    Ok(Json(crate::engine::research_plan::list(&s).map_err(|e| ApiError::bad_request(format!("{e:#}")))?))
}

pub async fn research_records(State(s): State<Shared>, Path(root): Path<String>) -> ApiResult<Value> {
    let mut view = crate::research::view(&s, &root, None).map_err(|e| ApiError::bad_request(format!("{e:#}")))?;
    view["plan"] = crate::engine::research_plan::view(&s, &root).map_err(|e| ApiError::bad_request(format!("{e:#}")))?;
    // R3.2: its held turns, recorded as failures.
    view["quality"] = s.store.read(|c| crate::quality::view(&s, c, &root)).map_err(|e| ApiError::bad_request(format!("{e:#}")))?;
    // R3.8: its continuation into R3, if it has one: its card, project, limits, and R2 as frozen.
    view["continuation"] = s
        .store
        .read(|c| {
            let t = crate::engine::verified_ticket(&s, c, &root)?;
            crate::engine::continuation::view(&s, c, &t.mandate_id)
        })
        .unwrap_or(Value::Null);
    // R2.10: rule 9 over the plan's chain, from the question you chose, as MROS computes it.
    if view["plan"].is_object() {
        let chosen = view["plan"]["steps"].as_array().and_then(|s| s.iter().rev().find(|x| x["kind"] == "chosen")).and_then(|x| x["detail"]["question"].as_str()).map(String::from);
        view["chain"] = crate::research::chain(&s, &root, chosen.as_deref()).map_err(|e| ApiError::bad_request(format!("{e:#}")))?;
    }
    crate::credentials::redact_out(&s, &mut view);
    Ok(Json(view))
}

/// R2.5: MROS's claim judge: its model, its prompt version and digest, its calibrations, and the
/// one that holds for it now (only then do its verdicts count).
pub async fn judge_view(State(s): State<Shared>) -> ApiResult<Value> {
    let cfg = crate::judge::config(&s);
    let calibrations = crate::calibration::list(&s).map_err(|e| ApiError::bad_request(format!("{e:#}")))?;
    let vouching = crate::calibration::vouching(&s, &cfg).map_err(|e| ApiError::bad_request(format!("{e:#}")))?;
    let runs = crate::calibration::runs(&s).map_err(|e| ApiError::bad_request(format!("{e:#}")))?;
    // R2.10: the models its provider has, any of which you may set it to.
    let models: Vec<Value> = crate::providers::get(&cfg.provider).map(|d| d.models.iter().map(|m| json!({ "id": m.id, "name": m.name })).collect()).unwrap_or_default();
    Ok(Json(json!({ "judge": cfg, "models": models, "promptVersion": crate::judge::PROMPT_VERSION, "promptSha256": crate::judge::prompts_sha256(), "sealedSha256": crate::judge::SEALED_SHA256, "calibrations": calibrations, "vouching": vouching, "runs": runs })))
}

/// R2.10: sets MROS's claim judge (presence: who judges research is yours to say).
pub async fn judge_set(State(s): State<Shared>, headers: HeaderMap, Json(c): Json<crate::judge::Config>) -> ApiResult<Value> {
    require_presence(&headers, &s)?;
    crate::judge::set_config(&s, &c).map_err(|e| ApiError::bad_request(format!("{e:#}")))?;
    let _ = s.store.record_event("judge-changed", "you", &crate::store::EventIds::default(), &json!({ "provider": c.provider, "model": c.model, "reasoningEffort": c.reasoning_effort }), None, None);
    judge_view(State(s)).await
}

/// R2.5: starts a calibration of the claim judge you approved, on a task of its own: its card's
/// cases asked once each. Its progress and result are in `GET /api/judge`.
pub async fn judge_calibrate(State(s): State<Shared>, Json(b): Json<Value>) -> ApiResult<Value> {
    let out = crate::calibration::start(&s, b["approvalId"].as_str().unwrap_or_default()).map_err(|e| ApiError::bad_request(format!("{e:#}")))?;
    s.emit("judge", &out);
    Ok(Json(out))
}

/// R2.4: your choice of a research plan's question, in the window (presence): `{approvalId,
/// question}`, one of its card's candidates.
pub async fn research_choose(State(s): State<Shared>, headers: HeaderMap, Path(root): Path<String>, Json(b): Json<Value>) -> ApiResult<Value> {
    require_presence(&headers, &s)?;
    let (approval, question) = (b["approvalId"].as_str().unwrap_or_default(), b["question"].as_str().unwrap_or_default());
    Ok(Json(crate::engine::research_plan::choose(&s, &root, approval, question).map_err(|e| ApiError::conflict(format!("{e:#}")))?))
}

/// R2.4: you declined a round's candidates and asked for another round (presence: it spends
/// money): `{approvalId}`. On its last round, the plan ends.
pub async fn research_decline(State(s): State<Shared>, headers: HeaderMap, Path(root): Path<String>, Json(b): Json<Value>) -> ApiResult<Value> {
    require_presence(&headers, &s)?;
    Ok(Json(crate::engine::research_plan::decline(&s, &root, b["approvalId"].as_str().unwrap_or_default()).map_err(|e| ApiError::conflict(format!("{e:#}")))?))
}

/// R2.5c: your review of a research claim, in the window (presence): `{verdict, note}`. It settles
/// the claim's standing and resolves any disagreement between the Critic and the judge about it.
pub async fn research_review(State(s): State<Shared>, headers: HeaderMap, Path((root, claim)): Path<(String, String)>, Json(b): Json<Value>) -> ApiResult<Value> {
    require_presence(&headers, &s)?;
    let out = crate::judge::review(&s, &root, &claim, b["verdict"].as_str().unwrap_or_default(), b["note"].as_str().unwrap_or_default()).map_err(|e| ApiError::bad_request(format!("{e:#}")))?;
    // R2.6b: a claim the judge held, reviewed, may move its plan on.
    if let Err(e) = crate::engine::research_plan::step(&s, &root) {
        eprintln!("mros: engine: research plan of {root}: {e:#}");
    }
    Ok(Json(out))
}

/// R2.4: a stopped research plan's stage, run again as a new ticket (presence).
pub async fn research_resume(State(s): State<Shared>, headers: HeaderMap, Path(root): Path<String>) -> ApiResult<Value> {
    require_presence(&headers, &s)?;
    Ok(Json(crate::engine::research_plan::resume(&s, &root).map_err(|e| ApiError::conflict(format!("{e:#}")))?))
}

pub async fn retry_ticket(State(s): State<Shared>, headers: HeaderMap, Path(id): Path<String>) -> ApiResult<Value> {
    require_presence(&headers, &s)?;
    Ok(Json(crate::engine::retry(&s, &id).map_err(|e| ApiError::conflict(format!("{e:#}")))?))
}

/// Which runtime sign-ins MROS holds (never their values).
pub async fn runtime_sign_ins(State(s): State<Shared>) -> ApiResult<Value> {
    Ok(Json(crate::runtimes::signins::view(&s.secrets)))
}

/// What `skill-equip` adds: these skills of this catalog.
#[derive(Deserialize)]
pub struct Equip {
    catalog: String,
    skills: Vec<String>,
}

/// `skill-equip`: a new version, `id` plus pinned catalog skills. Yours to start (presence).
pub async fn equip_harness_version(State(s): State<Shared>, headers: HeaderMap, Path(id): Path<String>, Json(b): Json<Equip>) -> ApiResult<Value> {
    require_presence(&headers, &s)?;
    let state = s.clone();
    let out = tokio::task::spawn_blocking(move || crate::skills::equip(&state, &id, &b.catalog, &b.skills)).await.map_err(|e| ApiError::bad_request(e.to_string()))?;
    Ok(Json(out.map_err(|e| ApiError::bad_request(format!("{e:#}")))?))
}

/// MROS's own tools (S3.5): what is installed.
pub async fn tools() -> ApiResult<Value> {
    Ok(Json(json!({ "trackio": crate::trackio::status() })))
}

/// Installs trackio as you reviewed it (S3.5): its pinned packages, into MROS's folder. It
/// downloads packages, so it needs you at the window.
pub async fn install_trackio(State(s): State<Shared>, headers: HeaderMap) -> ApiResult<Value> {
    require_presence(&headers, &s)?;
    let status = crate::trackio::install().await.map_err(|e| ApiError::bad_request(format!("{e:#}")))?;
    let _ = s.store.write(|tx| crate::store::insert_event(tx, "tool-installed", "you", &crate::store::EventIds::default(), &json!({ "name": "trackio", "version": crate::trackio::VERSION }), None, None));
    Ok(Json(json!({ "trackio": status })))
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct DashboardRequest {
    project_id: Option<String>,
    run_id: Option<String>,
}

/// trackio's local dashboard (S3.5), started if needed: on a project, or on one run of it.
pub async fn trackio_dashboard(State(s): State<Shared>, body: Option<Json<DashboardRequest>>) -> ApiResult<Value> {
    let b = body.map(|Json(b)| b).unwrap_or_default();
    let mut query = vec![];
    if let Some(p) = &b.project_id {
        let project = s.store.get_project(p)?.ok_or_else(|| ApiError::not_found("project"))?;
        query.push(format!("project={}", crate::trackio::project_name(&project.name)));
    }
    if let Some(r) = &b.run_id {
        let run = s.store.get_run(r)?.ok_or_else(|| ApiError::not_found("run"))?;
        // A run that ended before trackio was installed is mirrored now.
        crate::trackio::ensure_mirrored(&s, &run).await.map_err(|e| ApiError::unavailable(format!("trackio could not take this run's metrics: {e:#}")))?;
        query.push(format!("runs={}", run.id));
        query.push("navbar=hidden".into());
        query.push("sidebar=hidden".into());
    }
    let base = crate::trackio::dashboard(&s).await.map_err(|e| ApiError::unavailable(format!("{e:#}")))?;
    Ok(Json(json!({ "url": if query.is_empty() { base } else { format!("{base}?{}", query.join("&")) } })))
}

/// The ORX skill catalog: its newest snapshot and packages (S2.6).
pub async fn skill_catalog(State(s): State<Shared>) -> ApiResult<Value> {
    Ok(Json(crate::skills::view(&s, None)?))
}

#[derive(Deserialize, Default)]
pub struct SkillImport {
    #[serde(default)]
    source: Option<String>,
}

/// Imports OpenResearch's skills, read-only, as a new catalog snapshot when they changed.
/// Yours to start (presence).
pub async fn import_skills(State(s): State<Shared>, headers: HeaderMap, body: Option<Json<SkillImport>>) -> ApiResult<Value> {
    require_presence(&headers, &s)?;
    let source = body.and_then(|b| b.0.source).filter(|p| !p.trim().is_empty()).map(std::path::PathBuf::from);
    let state = s.clone();
    let out = tokio::task::spawn_blocking(move || crate::skills::import(&state, source.as_deref())).await.map_err(|e| ApiError::bad_request(e.to_string()))?;
    Ok(Json(out.map_err(|e| ApiError::bad_request(format!("{e:#}")))?))
}

/// Stores a runtime's sign-in: Claude Code's setup token. It needs presence, and the value
/// is never returned.
pub async fn set_runtime_sign_in(State(s): State<Shared>, headers: HeaderMap, Path(runtime): Path<String>, Json(b): Json<EnvValue>) -> ApiResult<Value> {
    require_presence(&headers, &s)?;
    if runtime != "claude" {
        return Err(ApiError::not_found("a runtime sign-in MROS holds (only Claude Code's setup token)"));
    }
    let token = crate::runtimes::signins::check_claude_token(&b.value).map_err(|e| ApiError::bad_request(format!("{e:#}")))?;
    s.secrets.set(crate::runtimes::signins::CLAUDE_TOKEN, &token).map_err(|e| ApiError::unavailable(format!("{e:#}")))?;
    let ids = crate::store::EventIds { runtime: Some("claude".into()), ..Default::default() };
    s.store.write(|tx| crate::store::insert_event(tx, "runtime-sign-in", "you", &ids, &json!({ "status": "stored" }), None, None))?;
    Ok(Json(crate::runtimes::signins::view(&s.secrets)))
}

pub async fn delete_runtime_sign_in(State(s): State<Shared>, headers: HeaderMap, Path(runtime): Path<String>) -> ApiResult<Value> {
    require_presence(&headers, &s)?;
    if runtime != "claude" {
        return Err(ApiError::not_found("a runtime sign-in MROS holds (only Claude Code's setup token)"));
    }
    s.secrets.remove(crate::runtimes::signins::CLAUDE_TOKEN).map_err(|e| ApiError::unavailable(format!("{e:#}")))?;
    let ids = crate::store::EventIds { runtime: Some("claude".into()), ..Default::default() };
    s.store.write(|tx| crate::store::insert_event(tx, "runtime-sign-in", "you", &ids, &json!({ "status": "removed" }), None, None))?;
    Ok(Json(crate::runtimes::signins::view(&s.secrets)))
}

/// Fetches a ticket's branch into its project; yours to ask for.
pub async fn fetch_ticket_branch(State(s): State<Shared>, headers: HeaderMap, Path(id): Path<String>) -> ApiResult<Value> {
    require_presence(&headers, &s)?;
    Ok(Json(crate::engine::fetch_branch(&s, &id).await.map_err(|e| ApiError::conflict(format!("{e:#}")))?))
}

pub async fn engine_status(State(s): State<Shared>) -> ApiResult<Value> {
    Ok(Json(crate::engine::view(&s)?))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EngineSettings {
    max_workers: u64,
}

pub async fn put_engine(State(s): State<Shared>, headers: HeaderMap, Json(b): Json<EngineSettings>) -> ApiResult<Value> {
    require_presence(&headers, &s)?;
    crate::engine::set_max_workers(&s, b.max_workers).map_err(|e| ApiError::bad_request(format!("{e:#}")))?;
    let _ = s.store.record_event("engine-changed", "you", &crate::store::EventIds::default(), &json!({ "workers": b.max_workers }), None, None);
    Ok(Json(crate::engine::view(&s)?))
}

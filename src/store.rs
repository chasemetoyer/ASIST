//! The SQLite store: MROS's truth for everything that is not code or a log file.
//! The schema only grows — tables are created if missing and columns are added,
//! never renamed or repurposed — so older and newer binaries can share one file.
use anyhow::{Context, Result};
use rusqlite::{params, Connection, OptionalExtension, Row};
use serde_json::json;
use serde::Serialize;
use std::path::Path;
use std::sync::Mutex;

pub fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

pub fn new_id(prefix: &str) -> String {
    format!("{prefix}_{}", uuid::Uuid::new_v4().simple())
}

const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS projects (
  id TEXT PRIMARY KEY, name TEXT NOT NULL, path TEXT NOT NULL,
  created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS chats (
  id TEXT PRIMARY KEY, project_id TEXT NOT NULL, title TEXT NOT NULL,
  harness TEXT NOT NULL, model TEXT, unread INTEGER NOT NULL DEFAULT 0,
  created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS messages (
  id TEXT PRIMARY KEY, chat_id TEXT NOT NULL, role TEXT NOT NULL, content TEXT NOT NULL,
  status TEXT NOT NULL, created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS experiments (
  id TEXT PRIMARY KEY, project_id TEXT NOT NULL, parent_id TEXT, slug TEXT NOT NULL,
  title TEXT NOT NULL, kind TEXT NOT NULL, hypothesis TEXT NOT NULL DEFAULT '',
  command TEXT NOT NULL DEFAULT '', config TEXT NOT NULL DEFAULT '{}', seed INTEGER,
  backend TEXT NOT NULL DEFAULT 'local', interpretation TEXT NOT NULL DEFAULT '',
  created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS runs (
  id TEXT PRIMARY KEY, experiment_id TEXT NOT NULL, status TEXT NOT NULL,
  exit_code INTEGER, source_rev TEXT, backend TEXT NOT NULL, command TEXT NOT NULL,
  log_path TEXT NOT NULL, metrics TEXT NOT NULL DEFAULT '{}', failure TEXT,
  started_at INTEGER NOT NULL, finished_at INTEGER);
CREATE TABLE IF NOT EXISTS env_vars (
  key TEXT PRIMARY KEY, value TEXT NOT NULL, updated_at INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS settings (
  key TEXT PRIMARY KEY, value TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS project_ui_state (
  project_id TEXT PRIMARY KEY, state TEXT NOT NULL, updated_at INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS approvals (
  id TEXT PRIMARY KEY, kind TEXT NOT NULL, title TEXT NOT NULL, detail TEXT NOT NULL DEFAULT '',
  subject TEXT NOT NULL, subject_sha256 TEXT NOT NULL, estimate TEXT NOT NULL,
  estimate_usd REAL NOT NULL, max_usd REAL NOT NULL, status TEXT NOT NULL,
  requested_by TEXT NOT NULL, created_at INTEGER NOT NULL, expires_at INTEGER NOT NULL,
  decided_at INTEGER, consumed_at INTEGER);
CREATE TABLE IF NOT EXISTS grants (
  id TEXT PRIMARY KEY, token_sha256 TEXT NOT NULL UNIQUE, approval_id TEXT NOT NULL,
  run_id TEXT, role TEXT NOT NULL, provider TEXT NOT NULL, models TEXT NOT NULL,
  max_output_tokens INTEGER NOT NULL, created_at INTEGER NOT NULL, expires_at INTEGER NOT NULL,
  revoked_at INTEGER);
CREATE TABLE IF NOT EXISTS model_calls (
  id TEXT PRIMARY KEY, approval_id TEXT NOT NULL, grant_id TEXT NOT NULL, run_id TEXT,
  role TEXT NOT NULL, provider TEXT NOT NULL, model TEXT NOT NULL, endpoint TEXT NOT NULL,
  stream INTEGER NOT NULL, status TEXT NOT NULL, http_status INTEGER, error_type TEXT,
  error_message TEXT, prompt_tokens INTEGER, cached_tokens INTEGER, completion_tokens INTEGER,
  reasoning_tokens INTEGER, reserved_usd REAL NOT NULL, estimated_usd REAL, actual_usd REAL,
  usage_reported INTEGER NOT NULL DEFAULT 0, request_sha256 TEXT NOT NULL, attempt INTEGER NOT NULL,
  upstream_id TEXT, started_at INTEGER NOT NULL, finished_at INTEGER, latency_ms INTEGER);
CREATE INDEX IF NOT EXISTS chats_project ON chats(project_id);
CREATE INDEX IF NOT EXISTS approvals_created ON approvals(created_at);
CREATE INDEX IF NOT EXISTS model_calls_approval ON model_calls(approval_id, started_at);
CREATE INDEX IF NOT EXISTS messages_chat ON messages(chat_id, created_at);
CREATE INDEX IF NOT EXISTS experiments_project ON experiments(project_id);
CREATE INDEX IF NOT EXISTS runs_experiment ON runs(experiment_id, started_at);
CREATE TABLE IF NOT EXISTS events (
  id TEXT PRIMARY KEY, at INTEGER NOT NULL, kind TEXT NOT NULL, source TEXT NOT NULL,
  project_id TEXT, experiment_id TEXT, run_id TEXT, approval_id TEXT, harness_version_id TEXT,
  correlation_id TEXT, payload TEXT NOT NULL DEFAULT '{}', error TEXT);
CREATE INDEX IF NOT EXISTS events_run ON events(run_id, at);
CREATE INDEX IF NOT EXISTS events_kind ON events(kind, at);
CREATE INDEX IF NOT EXISTS events_harness ON events(harness_version_id, at);
CREATE TABLE IF NOT EXISTS harness_versions (
  id TEXT PRIMARY KEY, parent_id TEXT, name TEXT NOT NULL, digest TEXT NOT NULL UNIQUE,
  manifest TEXT NOT NULL, created_at INTEGER NOT NULL, signature TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS harness_origins (
  id TEXT PRIMARY KEY, version_id TEXT NOT NULL, parent_version_id TEXT, run_id TEXT NOT NULL,
  task TEXT NOT NULL, mode TEXT NOT NULL, stage TEXT NOT NULL, kind TEXT NOT NULL, accepted INTEGER,
  adopted INTEGER NOT NULL, detail TEXT NOT NULL DEFAULT '{}', at INTEGER NOT NULL, signature TEXT NOT NULL,
  UNIQUE (run_id, task, mode, stage));
CREATE TABLE IF NOT EXISTS harness_status (
  id TEXT PRIMARY KEY, version_id TEXT NOT NULL, status TEXT NOT NULL, reason TEXT NOT NULL DEFAULT '',
  approval_id TEXT, run_id TEXT, at INTEGER NOT NULL, signature TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS harness_evaluations (
  id TEXT PRIMARY KEY, version_id TEXT NOT NULL, baseline_version_id TEXT, run_id TEXT NOT NULL,
  kind TEXT NOT NULL, task TEXT, metrics TEXT NOT NULL, n INTEGER NOT NULL, at INTEGER NOT NULL,
  signature TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS harness_imports (
  run_id TEXT PRIMARY KEY, at INTEGER NOT NULL, summary TEXT NOT NULL);
CREATE INDEX IF NOT EXISTS harness_origins_version ON harness_origins(version_id, at);
CREATE INDEX IF NOT EXISTS harness_status_version ON harness_status(version_id, at);
CREATE INDEX IF NOT EXISTS harness_evaluations_version ON harness_evaluations(version_id, at);
CREATE TABLE IF NOT EXISTS agent_profiles (
  id TEXT PRIMARY KEY, name TEXT NOT NULL, purpose TEXT NOT NULL, runtime TEXT NOT NULL, model TEXT,
  created_at INTEGER NOT NULL, signature TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS harness_authored (
  id TEXT PRIMARY KEY, version_id TEXT NOT NULL, method TEXT NOT NULL, profile_id TEXT, from_version_id TEXT,
  detail TEXT NOT NULL DEFAULT '{}', at INTEGER NOT NULL, signature TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS harness_adoptions (
  id TEXT PRIMARY KEY, profile_id TEXT NOT NULL, version_id TEXT NOT NULL, previous_version_id TEXT,
  kind TEXT NOT NULL, approval_id TEXT, at INTEGER NOT NULL, signature TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS harness_turns (
  id TEXT PRIMARY KEY, message_id TEXT NOT NULL, chat_id TEXT NOT NULL, profile_id TEXT NOT NULL,
  version_id TEXT NOT NULL, digest TEXT NOT NULL, rendered TEXT NOT NULL, runtime TEXT NOT NULL, model TEXT,
  metered INTEGER NOT NULL, approval_id TEXT, settings TEXT NOT NULL DEFAULT '{}', at INTEGER NOT NULL,
  signature TEXT NOT NULL);
CREATE INDEX IF NOT EXISTS harness_authored_version ON harness_authored(version_id);
CREATE INDEX IF NOT EXISTS harness_adoptions_profile ON harness_adoptions(profile_id, at);
CREATE INDEX IF NOT EXISTS harness_turns_chat ON harness_turns(chat_id, at);
CREATE TABLE IF NOT EXISTS improvements (
  id TEXT PRIMARY KEY, benchmark TEXT NOT NULL, profile_id TEXT, target_version_id TEXT,
  request TEXT NOT NULL, created_at INTEGER NOT NULL, signature TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS improvement_runs (
  run_id TEXT PRIMARY KEY, improvement_id TEXT NOT NULL, approval_id TEXT NOT NULL,
  at INTEGER NOT NULL, signature TEXT NOT NULL);
CREATE INDEX IF NOT EXISTS improvement_runs_improvement ON improvement_runs(improvement_id, at);
CREATE INDEX IF NOT EXISTS events_correlation ON events(correlation_id, at);
CREATE TABLE IF NOT EXISTS engine_policies (
  id TEXT PRIMARY KEY, version INTEGER NOT NULL UNIQUE, body TEXT NOT NULL, created_at INTEGER NOT NULL,
  signature TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS triggers (
  id TEXT PRIMARY KEY, source TEXT NOT NULL, key TEXT NOT NULL, payload TEXT NOT NULL DEFAULT '{}',
  disposition TEXT NOT NULL, ticket_id TEXT, reason TEXT NOT NULL DEFAULT '', at INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS mandates (
  id TEXT PRIMARY KEY, approval_id TEXT NOT NULL UNIQUE, policy_id TEXT NOT NULL, body TEXT NOT NULL,
  created_at INTEGER NOT NULL, expires_at INTEGER, signature TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS tickets (
  id TEXT PRIMARY KEY, parent_id TEXT, root_id TEXT NOT NULL, depth INTEGER NOT NULL, title TEXT NOT NULL,
  objective TEXT NOT NULL, priority INTEGER NOT NULL, mandate_id TEXT NOT NULL, project_id TEXT,
  profile_id TEXT, runtime TEXT NOT NULL, model TEXT, harness_version_id TEXT, checks TEXT NOT NULL DEFAULT '[]',
  trigger_id TEXT, proposed_by TEXT NOT NULL, created_at INTEGER NOT NULL, signature TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS ticket_status (
  id TEXT PRIMARY KEY, ticket_id TEXT NOT NULL, status TEXT NOT NULL, detail TEXT NOT NULL DEFAULT '{}',
  reason TEXT NOT NULL DEFAULT '', actor TEXT NOT NULL, at INTEGER NOT NULL, signature TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS ticket_deps (
  ticket_id TEXT NOT NULL, depends_on TEXT NOT NULL, PRIMARY KEY (ticket_id, depends_on));
CREATE TABLE IF NOT EXISTS subscriptions (
  id TEXT PRIMARY KEY, ticket_id TEXT NOT NULL, source TEXT NOT NULL, key TEXT NOT NULL,
  created_at INTEGER NOT NULL, ended_at INTEGER);
CREATE TABLE IF NOT EXISTS assignments (
  id TEXT PRIMARY KEY, ticket_id TEXT NOT NULL, attempt INTEGER NOT NULL, runtime TEXT NOT NULL, model TEXT,
  harness_version_id TEXT, workspace TEXT NOT NULL, dir TEXT NOT NULL, session_id TEXT, pid INTEGER, pid_start TEXT,
  status TEXT NOT NULL, outcome TEXT, deadline_at INTEGER, events_offset INTEGER NOT NULL DEFAULT 0,
  usage TEXT NOT NULL DEFAULT '{}', created_at INTEGER NOT NULL, started_at INTEGER, ended_at INTEGER,
  signature TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS reports (
  id TEXT PRIMARY KEY, assignment_id TEXT NOT NULL, ticket_id TEXT NOT NULL, kind TEXT NOT NULL,
  body TEXT NOT NULL, source TEXT NOT NULL, at INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS effects (
  id TEXT PRIMARY KEY, kind TEXT NOT NULL, ticket_id TEXT, assignment_id TEXT, body TEXT NOT NULL DEFAULT '{}',
  status TEXT NOT NULL, attempts INTEGER NOT NULL DEFAULT 0, next_at INTEGER NOT NULL, approval_id TEXT,
  result TEXT, created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL, signature TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS turn_snapshots (
  assignment_id TEXT PRIMARY KEY, ticket_id TEXT NOT NULL, taken_at INTEGER NOT NULL,
  body TEXT NOT NULL, signature TEXT NOT NULL);
CREATE INDEX IF NOT EXISTS turn_snapshots_ticket ON turn_snapshots(ticket_id, taken_at);
CREATE TABLE IF NOT EXISTS turn_observations (
  assignment_id TEXT NOT NULL, seq INTEGER NOT NULL, at INTEGER NOT NULL, method TEXT NOT NULL,
  path TEXT NOT NULL, request_sha256 TEXT, status INTEGER NOT NULL, answer_sha256 TEXT NOT NULL,
  signature TEXT NOT NULL, PRIMARY KEY (assignment_id, seq));
CREATE TABLE IF NOT EXISTS turn_verdicts (
  assignment_id TEXT PRIMARY KEY, decided_at INTEGER NOT NULL, body TEXT NOT NULL,
  signature TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS waits (
  assignment_id TEXT PRIMARY KEY, ticket_id TEXT NOT NULL, body TEXT NOT NULL, at INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS assignment_diagnoses (
  assignment_id TEXT PRIMARY KEY, ticket_id TEXT NOT NULL, decided_at INTEGER NOT NULL,
  body TEXT NOT NULL, signature TEXT NOT NULL);
CREATE INDEX IF NOT EXISTS assignment_diagnoses_ticket ON assignment_diagnoses(ticket_id, decided_at);
CREATE TABLE IF NOT EXISTS literature_texts (
  paper TEXT PRIMARY KEY, source TEXT NOT NULL, url TEXT NOT NULL, title TEXT NOT NULL,
  sections INTEGER NOT NULL, chars INTEGER NOT NULL, cut INTEGER NOT NULL,
  raw_sha256 TEXT NOT NULL, text_sha256 TEXT NOT NULL, fetched_at INTEGER NOT NULL, signature TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS research_records (
  id TEXT PRIMARY KEY, root_id TEXT NOT NULL, kind TEXT NOT NULL, version INTEGER NOT NULL,
  lineage TEXT NOT NULL, replaces TEXT, body TEXT NOT NULL, verification TEXT NOT NULL,
  author TEXT NOT NULL, ticket_id TEXT, profile_id TEXT, harness_version_id TEXT, model TEXT,
  created_at INTEGER NOT NULL, signature TEXT NOT NULL, UNIQUE (lineage, version));
CREATE INDEX IF NOT EXISTS research_records_root ON research_records(root_id, kind, created_at);
CREATE TABLE IF NOT EXISTS judge_jobs (
  id TEXT PRIMARY KEY, root_id TEXT NOT NULL, record_id TEXT NOT NULL, aspect TEXT NOT NULL,
  item TEXT NOT NULL, approval_id TEXT NOT NULL, state TEXT NOT NULL, attempts INTEGER NOT NULL,
  created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL, UNIQUE (record_id, aspect, item));
CREATE INDEX IF NOT EXISTS judge_jobs_state ON judge_jobs(state, created_at);
CREATE TABLE IF NOT EXISTS research_disagreements (
  id TEXT PRIMARY KEY, root_id TEXT NOT NULL, claim_id TEXT NOT NULL, critic_record TEXT NOT NULL,
  critic_assessment TEXT NOT NULL, judge_standing TEXT NOT NULL, at INTEGER NOT NULL,
  signature TEXT NOT NULL, UNIQUE (claim_id, critic_record));
CREATE TABLE IF NOT EXISTS research_reviews (
  id TEXT PRIMARY KEY, root_id TEXT NOT NULL, claim_id TEXT NOT NULL, verdict TEXT NOT NULL,
  note TEXT NOT NULL, at INTEGER NOT NULL, signature TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS judge_calibration_runs (
  id TEXT PRIMARY KEY, approval_id TEXT NOT NULL, state TEXT NOT NULL, cases INTEGER NOT NULL,
  answered INTEGER NOT NULL, started_at INTEGER NOT NULL, finished_at INTEGER, calibration_id TEXT,
  error TEXT);
CREATE TABLE IF NOT EXISTS judge_calibrations (
  id TEXT PRIMARY KEY, judge TEXT NOT NULL, approval_id TEXT NOT NULL, sets TEXT NOT NULL,
  summary TEXT NOT NULL, results_sha256 TEXT NOT NULL, passed INTEGER NOT NULL, spent_usd REAL NOT NULL,
  at INTEGER NOT NULL, signature TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS research_judgments (
  id TEXT PRIMARY KEY, root_id TEXT NOT NULL, record_id TEXT NOT NULL, aspect TEXT NOT NULL,
  item TEXT NOT NULL, judge TEXT NOT NULL, input_sha256 TEXT NOT NULL, passage_sha256 TEXT,
  window TEXT NOT NULL, outcome TEXT NOT NULL, verdict TEXT NOT NULL, at INTEGER NOT NULL,
  signature TEXT NOT NULL, UNIQUE (record_id, aspect, item));
CREATE INDEX IF NOT EXISTS research_judgments_root ON research_judgments(root_id, record_id);
CREATE TABLE IF NOT EXISTS research_plan_steps (
  id TEXT PRIMARY KEY, root_id TEXT NOT NULL, seq INTEGER NOT NULL, key TEXT NOT NULL,
  kind TEXT NOT NULL, stage TEXT NOT NULL, round INTEGER NOT NULL, detail TEXT NOT NULL,
  at INTEGER NOT NULL, signature TEXT NOT NULL, UNIQUE (root_id, seq), UNIQUE (root_id, key));
CREATE TABLE IF NOT EXISTS assignment_criteria (
  assignment_id TEXT PRIMARY KEY, ticket_id TEXT NOT NULL, measured_at INTEGER NOT NULL,
  body TEXT NOT NULL, signature TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS stagnation_proposals (
  id TEXT PRIMARY KEY, profile_id TEXT NOT NULL, version_id TEXT NOT NULL, runtime TEXT NOT NULL, rule TEXT NOT NULL,
  key TEXT NOT NULL, generation INTEGER NOT NULL, created_at INTEGER NOT NULL, body TEXT NOT NULL, signature TEXT NOT NULL,
  UNIQUE (profile_id, version_id, runtime, rule, key, generation));
CREATE INDEX IF NOT EXISTS stagnation_proposals_profile ON stagnation_proposals(profile_id, created_at);
CREATE TABLE IF NOT EXISTS stagnation_dismissals (
  proposal_id TEXT PRIMARY KEY, at INTEGER NOT NULL, signature TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS improvement_drafts (
  id TEXT PRIMARY KEY, profile_id TEXT NOT NULL, version_id TEXT NOT NULL, runtime TEXT NOT NULL,
  origin_kind TEXT NOT NULL, origin_id TEXT NOT NULL, created_at INTEGER NOT NULL, body TEXT NOT NULL,
  signature TEXT NOT NULL, UNIQUE (origin_kind, origin_id));
CREATE INDEX IF NOT EXISTS improvement_drafts_profile ON improvement_drafts(profile_id, created_at);
CREATE TABLE IF NOT EXISTS objective_amendments (
  id TEXT PRIMARY KEY, root_id TEXT NOT NULL, mandate_id TEXT NOT NULL, from_version_id TEXT,
  to_version_id TEXT NOT NULL, approval_id TEXT NOT NULL UNIQUE, at INTEGER NOT NULL, signature TEXT NOT NULL);
CREATE INDEX IF NOT EXISTS objective_amendments_root ON objective_amendments(root_id, at);
CREATE TABLE IF NOT EXISTS mandate_extensions (
  id TEXT PRIMARY KEY, mandate_id TEXT NOT NULL, root_id TEXT NOT NULL, body TEXT NOT NULL,
  approval_id TEXT NOT NULL UNIQUE, at INTEGER NOT NULL, signature TEXT NOT NULL);
CREATE INDEX IF NOT EXISTS mandate_extensions_mandate ON mandate_extensions(mandate_id, at);
CREATE TABLE IF NOT EXISTS mandate_continuations (
  id TEXT PRIMARY KEY, mandate_id TEXT NOT NULL UNIQUE, root_id TEXT NOT NULL UNIQUE, body TEXT NOT NULL,
  approval_id TEXT NOT NULL, at INTEGER NOT NULL, signature TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS continuation_renewals (
  id TEXT PRIMARY KEY, continuation_id TEXT NOT NULL, mandate_id TEXT NOT NULL, root_id TEXT NOT NULL,
  expires_at INTEGER NOT NULL, previous_expires_at INTEGER NOT NULL, approval_id TEXT NOT NULL UNIQUE,
  at INTEGER NOT NULL, signature TEXT NOT NULL);
CREATE INDEX IF NOT EXISTS continuation_renewals_of ON continuation_renewals(continuation_id, at);
CREATE TABLE IF NOT EXISTS sweep_results (
  id TEXT PRIMARY KEY, run_id TEXT NOT NULL, root_id TEXT NOT NULL, experiment_id TEXT NOT NULL,
  shard INTEGER NOT NULL, arm TEXT NOT NULL, seed INTEGER NOT NULL, metric TEXT NOT NULL,
  value REAL, censored INTEGER NOT NULL, why TEXT, phase TEXT NOT NULL, at INTEGER NOT NULL,
  signature TEXT NOT NULL, UNIQUE (run_id, arm, seed, metric));
CREATE INDEX IF NOT EXISTS sweep_results_root ON sweep_results(root_id, phase);
CREATE TABLE IF NOT EXISTS quality_records (
  id TEXT PRIMARY KEY, root_id TEXT NOT NULL, ticket_id TEXT NOT NULL, assignment_id TEXT NOT NULL UNIQUE,
  profile_id TEXT NOT NULL, harness_version_id TEXT NOT NULL, runtime TEXT NOT NULL, stage TEXT NOT NULL,
  held TEXT NOT NULL, source TEXT NOT NULL, approval_id TEXT, at INTEGER NOT NULL, signature TEXT NOT NULL);
CREATE INDEX IF NOT EXISTS quality_records_root ON quality_records(root_id, at);
CREATE INDEX IF NOT EXISTS quality_records_group ON quality_records(profile_id, harness_version_id, runtime);
CREATE TABLE IF NOT EXISTS taskbench_exposures (
  id TEXT PRIMARY KEY, assignment_id TEXT NOT NULL, run_id TEXT NOT NULL, improvement_id TEXT NOT NULL,
  role TEXT NOT NULL, at INTEGER NOT NULL, signature TEXT NOT NULL, ticket_id TEXT NOT NULL DEFAULT '',
  UNIQUE (assignment_id, run_id));
CREATE INDEX IF NOT EXISTS taskbench_exposures_assignment ON taskbench_exposures(assignment_id, at);
CREATE TABLE IF NOT EXISTS improvement_memories (
  id TEXT PRIMARY KEY, profile_id TEXT NOT NULL, parent_id TEXT, run_id TEXT NOT NULL UNIQUE,
  digest TEXT NOT NULL, body TEXT NOT NULL, at INTEGER NOT NULL, signature TEXT NOT NULL);
CREATE INDEX IF NOT EXISTS improvement_memories_profile ON improvement_memories(profile_id, at);
CREATE INDEX IF NOT EXISTS triggers_source ON triggers(source, key);
CREATE INDEX IF NOT EXISTS tickets_root ON tickets(root_id, created_at);
CREATE INDEX IF NOT EXISTS tickets_parent ON tickets(parent_id);
CREATE INDEX IF NOT EXISTS ticket_status_ticket ON ticket_status(ticket_id, at);
CREATE INDEX IF NOT EXISTS subscriptions_key ON subscriptions(source, key);
CREATE INDEX IF NOT EXISTS assignments_ticket ON assignments(ticket_id, attempt);
CREATE INDEX IF NOT EXISTS reports_ticket ON reports(ticket_id, at);
CREATE INDEX IF NOT EXISTS effects_due ON effects(status, next_at);
CREATE INDEX IF NOT EXISTS effects_ticket ON effects(ticket_id);
"#;

/// What an event may carry: names, statuses, counts and amounts. Never prompts, replies,
/// file contents or tokens: anything else is dropped, and strings are cut to 300 characters.
/// I1.1b: the allowed fields whose value is a list of names, kept as the names joined.
const JOINED_FIELDS: &[&str] = &["rules", "categories", "addEffects", "problems", "keys"];

const EVENT_FIELDS: &[&str] = &[
    "continuation", "until",
    // I1.1b: fields documented, or written, that were dropped before.
    "addEffects", "literatureQueries", "categories", "plan", "project", "card", "design", "holds", "failing", "problems", "shards", "phase",
    "ceilingUsd", "rows", "censored", "duplicates", "written", "workers", "keys", "reasoningEffort",
    // I1.1b: what recovery did at a start (`mros-started`).
    "runsRequeued", "runsAdopted", "runsFinished", "messagesInterrupted", "grantsFinished", "assignmentsAdopted", "assignmentsFinished",
    "effectsRedelivered", "effectsUncertain", "plans",
    "status", "exit", "exitCode", "failure", "kind", "title", "maxUsd", "spentUsd", "budgetUsd", "role", "model", "provider",
    "request", "label", "task", "arm", "repeat", "reason", "output", "results", "requests", "backend", "command", "outcome",
    "cause", "comparisons", "count", "digest", "name", "parent", "stage", "mode", "n", "baseline",
    "versions", "created", "evaluations", "refused", "profile", "version", "previous", "rendered", "metered", "runtime",
    "candidates", "disposition", "source", "key", "attempt", "priority", "depth", "waiting", "retryAt", "independent",
    "tool", "durationMs", "tokens", "path", "effect", "summary", "parentId", "mandate", "from", "pid", "ticket",
    "host", "port", "allowed", "bytesUp", "bytesDown", "branch", "commit", "skill", "file", "package", "catalog", "packages", "new", "where", "rules",
    "experiment", "field", "archived", "run", "via", "service", "query", "ids",
    // R2.1: a literature query's venue and what it read (a paper's id, its text's source).
    "venue", "paper",
    // R2.2: a research record's id and its novelty verdict.
    "record", "verdict",
    // R2.1: a search's strategy; a full text answered from MROS's record.
    "strategy", "stored",
    // R1.0b's turn records and R1.1's checks: counts and flags only.
    "files", "bytes", "runs", "unreplayable", "failed", "replayable", "sensitive", "reasons", "observations", "passed", "unavailable",
    // R1.2: a prediction's judgement; a literature refusal's cause; a turn's end state; a diagnosis.
    "metric", "op", "threshold", "logged", "held", "why", "changed", "tree", "certainty", "difficulty", "recurrence", "findings",
    // R1.3: a stagnation proposal; an improvement draft.
    "proposal", "rule", "tickets", "generation", "draft", "origin", "development", "heldOut", "regression",
    // R1.4: a TaskBench run's steps and outcome: counts only.
    // (I1.11: `repair`, `generalization`, `rollouts`, `exposed`, `adopted`, `arms`, `graded` and
    // `flagged` removed: no event writes them, and a field no one documented shouldn't be kept.)
    "evaluated",
    // R1.5: an objective's amendment.
    "to",
    // R2.4: a research plan's step: its stage and round, the question chosen, why it stopped.
    "round", "question", "diagnosis", "approval",
];

/// The records an event belongs to.
#[derive(Debug, Default, Clone)]
pub struct EventIds {
    pub project_id: Option<String>,
    pub experiment_id: Option<String>,
    pub run_id: Option<String>,
    pub approval_id: Option<String>,
    pub harness_version_id: Option<String>,
    pub correlation_id: Option<String>,
    /// The engine's records (S1): the ticket, the assignment working on it, the runtime's
    /// own session id, the runtime and the model.
    pub ticket_id: Option<String>,
    pub assignment_id: Option<String>,
    pub session_id: Option<String>,
    pub runtime: Option<String>,
    pub model: Option<String>,
}

impl EventIds {
    pub fn run(run_id: &str) -> Self {
        EventIds { run_id: Some(run_id.into()), ..Default::default() }
    }
    pub fn approval(approval_id: &str) -> Self {
        EventIds { approval_id: Some(approval_id.into()), ..Default::default() }
    }
    pub fn harness(version_id: &str, run_id: Option<&str>) -> Self {
        EventIds { harness_version_id: Some(version_id.into()), run_id: run_id.map(Into::into), ..Default::default() }
    }
}

/// Which events to list (`Store::find_events`); unset fields don't narrow.
#[derive(Debug, Default)]
pub struct EventFilter<'a> {
    pub run_id: Option<&'a str>,
    pub harness_version_id: Option<&'a str>,
    pub kind: Option<&'a str>,
    /// Before a time (ms): kept for older callers; it can skip events that share a millisecond.
    pub before: Option<i64>,
    pub ticket_id: Option<&'a str>,
    pub assignment_id: Option<&'a str>,
    pub correlation_id: Option<&'a str>,
    /// I1.1b: the lossless cursors, on each event's `seq`: newest first before it; oldest first
    /// after it (what a reconnecting view catches up on).
    pub before_seq: Option<i64>,
    pub after_seq: Option<i64>,
    pub source: Option<&'a str>,
    pub project_id: Option<&'a str>,
    pub experiment_id: Option<&'a str>,
    pub approval_id: Option<&'a str>,
    /// An objective (root ticket): its tickets' events, and those correlated to it.
    pub objective: Option<&'a str>,
    /// I1.4: any of these kinds; and by when an event happened (ms).
    pub kinds: Vec<String>,
    pub since: Option<i64>,
    pub until: Option<i64>,
    pub limit: i64,
}

/// Writes one event; also used inside the engine's transactions, so an event is recorded
/// exactly when the change it describes is.
/// Changes an agent makes to one of its experiments through `orx` (S3.4), inside the
/// `Store::write` that checks it may (`engine::agent::scope`): its description, its place in
/// the tree, whether it is archived.
pub(crate) fn update_hypothesis(conn: &Connection, id: &str, text: &str) -> Result<()> {
    conn.execute("UPDATE experiments SET hypothesis = ?2, updated_at = ?3 WHERE id = ?1", params![id, text, now_ms()])?;
    Ok(())
}

pub(crate) fn update_parent(conn: &Connection, id: &str, parent_id: Option<&str>) -> Result<()> {
    let kind = if parent_id.is_some() { "experiment" } else { "baseline" };
    conn.execute("UPDATE experiments SET parent_id = ?2, kind = ?3, updated_at = ?4 WHERE id = ?1", params![id, parent_id, kind, now_ms()])?;
    Ok(())
}

pub(crate) fn update_archived(conn: &Connection, id: &str, at: Option<i64>) -> Result<()> {
    conn.execute("UPDATE experiments SET archived_at = ?2, updated_at = ?3 WHERE id = ?1", params![id, at, now_ms()])?;
    Ok(())
}

pub(crate) fn insert_event(conn: &Connection, kind: &str, source: &str, ids: &EventIds, payload: &serde_json::Value, at: Option<i64>, error: Option<&str>) -> Result<String> {
    let id = new_id("ev");
    conn.execute(
        "INSERT INTO events (id, at, kind, source, project_id, experiment_id, run_id, approval_id, harness_version_id, correlation_id, payload, error, \
         ticket_id, assignment_id, session_id, runtime, model, seq) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, (SELECT COALESCE(MAX(seq), 0) + 1 FROM events))",
        params![
            id, at.unwrap_or_else(now_ms), kind, source, ids.project_id, ids.experiment_id, ids.run_id, ids.approval_id, ids.harness_version_id, ids.correlation_id,
            event_payload(payload).to_string(), error.map(|e| e.chars().take(300).collect::<String>()),
            ids.ticket_id, ids.assignment_id, ids.session_id, ids.runtime, ids.model
        ],
    )?;
    Ok(id)
}

fn event_payload(payload: &serde_json::Value) -> serde_json::Value {
    let mut out = serde_json::Map::new();
    // I1.4: how many of its fields MROS's event rules dropped, so the timeline can say so.
    let given = payload.as_object().map(|o| o.len()).unwrap_or(0);
    if let Some(fields) = payload.as_object() {
        for (key, value) in fields.iter().filter(|(k, _)| EVENT_FIELDS.contains(&k.as_str())) {
            let value = match value {
                serde_json::Value::String(text) => serde_json::Value::String(text.chars().take(300).collect()),
                serde_json::Value::Number(_) | serde_json::Value::Bool(_) | serde_json::Value::Null => value.clone(),
                // I1.1b: for the fields that are lists of names, the items joined; any other array,
                // and anything else, dropped, so text can't enter the log by mistake.
                serde_json::Value::Array(items) if JOINED_FIELDS.contains(&key.as_str()) && items.iter().all(|x| x.is_string() || x.is_number() || x.is_boolean()) => {
                    let joined = items.iter().map(|x| x.as_str().map(String::from).unwrap_or_else(|| x.to_string())).collect::<Vec<_>>().join(", ");
                    serde_json::Value::String(joined.chars().take(300).collect())
                }
                _ => continue,
            };
            out.insert(key.clone(), value);
        }
    }
    if out.len() < given {
        out.insert("droppedFields".into(), serde_json::json!(given - out.len()));
    }
    serde_json::Value::Object(out)
}

/// Columns added after the first release. Each is added once with a default an
/// older binary can live with, and is never renamed or repurposed.
const ADDED_COLUMNS: &[(&str, &str, &str)] = &[
    // I1.1b: each event's place in the log, in the order written (your decision, 2026-11-06).
    ("events", "seq", "INTEGER"),
    // R2.3: which team member an amendment moves (none before: the objective's own profile).
    ("objective_amendments", "profile_id", "TEXT"),
    ("taskbench_exposures", "ticket_id", "TEXT NOT NULL DEFAULT ''"),
    ("projects", "archived_at", "INTEGER"),
    ("runs", "queued_at", "INTEGER"),
    ("runs", "pid", "INTEGER"),
    ("runs", "pid_start", "TEXT"),
    ("runs", "run_dir", "TEXT"),
    ("runs", "manifest", "TEXT NOT NULL DEFAULT '{}'"),
    ("runs", "log_sha256", "TEXT"),
    ("runs", "cancel_requested", "INTEGER NOT NULL DEFAULT 0"),
    // Names of the environment variables the experiment's runs receive; nothing else is injected.
    ("experiments", "env_keys", "TEXT NOT NULL DEFAULT '[]'"),
    // Where the value lives: `keychain` or `file`. The `value` column stays empty from 0.2 on.
    ("env_vars", "storage", "TEXT NOT NULL DEFAULT 'store'"),
    // Signatures (see `integrity`): a value changed outside MROS no longer verifies.
    ("experiments", "env_keys_sig", "TEXT"),
    ("approvals", "signature", "TEXT"),
    // A role's share of its approval's ceiling (e.g. the judge's part of a measured rollout).
    ("grants", "budget_usd", "REAL"),
    // H3: a chat's agent profile and the harness version pinned at its first turn, and the
    // version each reply was produced under.
    ("chats", "profile_id", "TEXT"),
    ("chats", "harness_version_id", "TEXT"),
    ("messages", "harness_version_id", "TEXT"),
    // S1: the engine's records an event belongs to.
    ("events", "ticket_id", "TEXT"),
    ("events", "assignment_id", "TEXT"),
    ("events", "session_id", "TEXT"),
    ("events", "runtime", "TEXT"),
    ("events", "model", "TEXT"),
    // S3.4: an experiment an agent's ticket made through `orx` (its signed origin), and when
    // it was archived.
    ("experiments", "origin", "TEXT"),
    ("experiments", "origin_sig", "TEXT"),
    ("experiments", "archived_at", "INTEGER"),
];

/// Statuses a run can still leave; every other status is final and never rewritten.
pub const UNFINISHED: &str = "('queued', 'running')";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Project {
    pub id: String,
    pub name: String,
    pub path: String,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Chat {
    pub id: String,
    pub project_id: String,
    pub title: String,
    pub harness: String,
    pub model: Option<String>,
    pub unread: bool,
    pub created_at: i64,
    pub updated_at: i64,
    /// The agent profile whose harness it runs (H3), if any.
    pub profile_id: Option<String>,
    /// The harness version pinned at its first turn; adoption never changes it.
    pub harness_version_id: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Message {
    pub id: String,
    pub chat_id: String,
    pub role: String,
    pub content: String,
    pub status: String,
    pub created_at: i64,
    pub updated_at: i64,
    /// The harness version this reply was produced under (see `harness_turns`).
    pub harness_version_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Experiment {
    pub id: String,
    pub project_id: String,
    pub parent_id: Option<String>,
    pub slug: String,
    pub title: String,
    pub kind: String,
    pub hypothesis: String,
    pub command: String,
    pub config: serde_json::Value,
    pub seed: Option<i64>,
    pub backend: String,
    pub interpretation: String,
    /// The environment variables its runs receive (names; values stay in the secret store).
    pub env_keys: Vec<String>,
    #[serde(skip)]
    pub env_keys_sig: Option<String>,
    /// Who made it, when it was an agent: its ticket, workspace and branch, through `orx`
    /// (S3.4), signed. Its runs run only in MROS's sandbox (`crate::agent_experiments`).
    pub origin: Option<serde_json::Value>,
    #[serde(skip)]
    pub origin_sig: Option<String>,
    pub archived_at: Option<i64>,
    pub created_at: i64,
    pub updated_at: i64,
    /// Derived from the newest run: idle, queued, running, done, failed, cancelled or interrupted.
    pub status: String,
    pub run_count: i64,
    pub last_run_at: Option<i64>,
    pub last_run_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Run {
    pub id: String,
    pub experiment_id: String,
    pub status: String,
    pub exit_code: Option<i64>,
    pub source_rev: Option<String>,
    pub backend: String,
    pub command: String,
    pub log_path: String,
    pub metrics: serde_json::Value,
    pub failure: Option<String>,
    /// When the run left the queue (equal to `queued_at` until then).
    pub started_at: i64,
    pub finished_at: Option<i64>,
    pub queued_at: Option<i64>,
    /// Process-group leader while running; kept afterwards for the record.
    pub pid: Option<i64>,
    /// `ps -o lstart` of `pid` at spawn, so a reused PID is never mistaken for the run.
    #[serde(skip)]
    pub pid_start: Option<String>,
    pub run_dir: Option<String>,
    /// What exactly ran: source state, config, seed, environment (see `runs::manifest`).
    pub manifest: serde_json::Value,
    pub log_sha256: Option<String>,
    pub cancel_requested: bool,
}

/// An environment variable's record in the store: its name and where its value lives.
/// The value itself is only ever in the secret store (see `secrets`).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EnvMeta {
    pub key: String,
    pub storage: String,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Approval {
    pub id: String,
    /// `compat-test`, `model-grant`, `harness2-model-run` or `modal-run`.
    pub kind: String,
    pub title: String,
    pub detail: String,
    /// Exactly what is approved; an action must present the same subject to use it.
    pub subject: serde_json::Value,
    pub subject_sha256: String,
    pub estimate: serde_json::Value,
    pub estimate_usd: f64,
    /// The hard ceiling the gateway enforces for everything done under this approval.
    pub max_usd: f64,
    /// pending, approved, denied, expired, consumed or revoked.
    pub status: String,
    pub requested_by: String,
    pub created_at: i64,
    pub expires_at: i64,
    pub decided_at: Option<i64>,
    pub consumed_at: Option<i64>,
    /// Spent so far under this approval, from the ledger (in-flight calls at their reservation).
    pub spent_usd: f64,
    /// Made when the user approved it in the MROS window (see `integrity`).
    #[serde(skip)]
    pub signature: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Grant {
    pub id: String,
    pub approval_id: String,
    pub run_id: Option<String>,
    /// executor, improver, judge or test: each role gets its own token and model list.
    pub role: String,
    pub provider: String,
    pub models: Vec<String>,
    pub max_output_tokens: i64,
    /// This role's share of the approval's ceiling; `None` shares the whole ceiling.
    pub budget_usd: Option<f64>,
    pub created_at: i64,
    pub expires_at: i64,
    pub revoked_at: Option<i64>,
}

/// An immutable harness version (see `harness_registry`): no UPDATE or DELETE exists for it.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HarnessVersion {
    pub id: String,
    /// The version it was first derived from.
    pub parent_id: Option<String>,
    pub name: String,
    /// SHA-256 of the canonical manifest: equal files are one version.
    pub digest: String,
    pub manifest: serde_json::Value,
    pub created_at: i64,
    #[serde(skip)]
    pub signature: String,
}

/// One place a version was seen: a refinement run's task, mode and stage.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HarnessOrigin {
    pub id: String,
    pub version_id: String,
    /// What this stage was built on, in this run.
    pub parent_version_id: Option<String>,
    pub run_id: String,
    pub task: String,
    pub mode: String,
    pub stage: String,
    /// base, probe or final.
    pub kind: String,
    /// Whether Harness² accepted the proposal; none for the base.
    pub accepted: Option<bool>,
    /// Whether the sweep adopted it for its task and mode.
    pub adopted: bool,
    /// Where it was read and what it was checked against.
    pub detail: serde_json::Value,
    pub at: i64,
    #[serde(skip)]
    pub signature: String,
}

/// A version's status history, append-only: draft, evaluated or rejected.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HarnessStatus {
    pub id: String,
    pub version_id: String,
    pub status: String,
    pub reason: String,
    pub approval_id: Option<String>,
    pub run_id: Option<String>,
    pub at: i64,
    #[serde(skip)]
    pub signature: String,
}

/// Scores a version received in a run, raw and with their sample size: never a verdict.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HarnessEvaluation {
    pub id: String,
    pub version_id: String,
    pub baseline_version_id: Option<String>,
    pub run_id: String,
    /// held-out, or diagnostic (the task the improver tuned on).
    pub kind: String,
    pub task: Option<String>,
    pub metrics: serde_json::Value,
    pub n: i64,
    pub at: i64,
    #[serde(skip)]
    pub signature: String,
}

/// An agent profile (H3): who an agent is and which runtime renders its harness.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentProfile {
    pub id: String,
    pub name: String,
    pub purpose: String,
    /// `opencode`: the only runtime with a harness adapter so far.
    pub runtime: String,
    pub model: Option<String>,
    pub created_at: i64,
    #[serde(skip)]
    pub signature: String,
}

/// How MROS made a version itself (a profile's baseline), where no run made it.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HarnessAuthored {
    pub id: String,
    pub version_id: String,
    pub method: String,
    pub profile_id: Option<String>,
    pub from_version_id: Option<String>,
    pub detail: serde_json::Value,
    pub at: i64,
    #[serde(skip)]
    pub signature: String,
}

/// A profile's harness changing: its baseline, an adoption or a rollback. Append-only; the
/// last verified row is the profile's active version.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HarnessAdoption {
    pub id: String,
    pub profile_id: String,
    pub version_id: String,
    pub previous_version_id: Option<String>,
    /// baseline, adopt or rollback.
    pub kind: String,
    pub approval_id: Option<String>,
    pub at: i64,
    #[serde(skip)]
    pub signature: String,
}

/// What one harnessed turn ran: the evidence, signed before the agent started.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HarnessTurn {
    pub id: String,
    pub message_id: String,
    pub chat_id: String,
    pub profile_id: String,
    pub version_id: String,
    pub digest: String,
    /// The fingerprint of the session folder OpenCode loaded.
    pub rendered: String,
    /// The runtime and its version, e.g. `opencode v2.2.5`.
    pub runtime: String,
    pub model: Option<String>,
    /// Whether its model calls went through the gateway, under `approval_id`.
    pub metered: bool,
    pub approval_id: Option<String>,
    /// How the runtime was sealed: its flags and switches.
    pub settings: serde_json::Value,
    pub at: i64,
    #[serde(skip)]
    pub signature: String,
}

fn agent_profile_from_row(r: &Row) -> rusqlite::Result<AgentProfile> {
    Ok(AgentProfile {
        id: r.get("id")?,
        name: r.get("name")?,
        purpose: r.get("purpose")?,
        runtime: r.get("runtime")?,
        model: r.get("model")?,
        created_at: r.get("created_at")?,
        signature: r.get("signature")?,
    })
}

fn harness_authored_from_row(r: &Row) -> rusqlite::Result<HarnessAuthored> {
    Ok(HarnessAuthored {
        id: r.get("id")?,
        version_id: r.get("version_id")?,
        method: r.get("method")?,
        profile_id: r.get("profile_id")?,
        from_version_id: r.get("from_version_id")?,
        detail: json_column(r, "detail")?,
        at: r.get("at")?,
        signature: r.get("signature")?,
    })
}

pub(crate) fn harness_adoption_from_row(r: &Row) -> rusqlite::Result<HarnessAdoption> {
    Ok(HarnessAdoption {
        id: r.get("id")?,
        profile_id: r.get("profile_id")?,
        version_id: r.get("version_id")?,
        previous_version_id: r.get("previous_version_id")?,
        kind: r.get("kind")?,
        approval_id: r.get("approval_id")?,
        at: r.get("at")?,
        signature: r.get("signature")?,
    })
}

fn harness_turn_from_row(r: &Row) -> rusqlite::Result<HarnessTurn> {
    Ok(HarnessTurn {
        id: r.get("id")?,
        message_id: r.get("message_id")?,
        chat_id: r.get("chat_id")?,
        profile_id: r.get("profile_id")?,
        version_id: r.get("version_id")?,
        digest: r.get("digest")?,
        rendered: r.get("rendered")?,
        runtime: r.get("runtime")?,
        model: r.get("model")?,
        metered: r.get::<_, i64>("metered")? != 0,
        approval_id: r.get("approval_id")?,
        settings: json_column(r, "settings")?,
        at: r.get("at")?,
        signature: r.get("signature")?,
    })
}

/// An improvement request (H4): what is to be improved and how, frozen when it was made.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Improvement {
    pub id: String,
    pub benchmark: String,
    pub profile_id: Option<String>,
    pub target_version_id: Option<String>,
    pub request: serde_json::Value,
    pub created_at: i64,
    #[serde(skip)]
    pub signature: String,
}

/// A run started for an improvement request, and the approval it used.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImprovementRun {
    pub improvement_id: String,
    pub run_id: String,
    pub approval_id: String,
    pub at: i64,
    #[serde(skip)]
    pub signature: String,
}

fn improvement_from_row(r: &Row) -> rusqlite::Result<Improvement> {
    Ok(Improvement {
        id: r.get("id")?,
        benchmark: r.get("benchmark")?,
        profile_id: r.get("profile_id")?,
        target_version_id: r.get("target_version_id")?,
        request: serde_json::from_str(&r.get::<_, String>("request")?).unwrap_or(serde_json::Value::Null),
        created_at: r.get("created_at")?,
        signature: r.get("signature")?,
    })
}

fn improvement_run_from_row(r: &Row) -> rusqlite::Result<ImprovementRun> {
    Ok(ImprovementRun { improvement_id: r.get("improvement_id")?, run_id: r.get("run_id")?, approval_id: r.get("approval_id")?, at: r.get("at")?, signature: r.get("signature")? })
}

fn insert_adoption(conn: &Connection, a: &HarnessAdoption) -> Result<()> {
    conn.execute(
        "INSERT INTO harness_adoptions (id, profile_id, version_id, previous_version_id, kind, approval_id, at, signature) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![a.id, a.profile_id, a.version_id, a.previous_version_id, a.kind, a.approval_id, a.at, a.signature],
    )?;
    let ids = EventIds { approval_id: a.approval_id.clone(), ..EventIds::harness(&a.version_id, None) };
    insert_event(conn, &format!("harness-{}", a.kind), "mros", &ids, &json!({ "profile": a.profile_id, "version": a.version_id, "previous": a.previous_version_id }), Some(a.at), None)?;
    Ok(())
}

/// Everything one run's import adds, written in one transaction.
pub struct HarnessImport {
    pub run_id: String,
    pub versions: Vec<HarnessVersion>,
    pub origins: Vec<HarnessOrigin>,
    pub statuses: Vec<HarnessStatus>,
    pub evaluations: Vec<HarnessEvaluation>,
    pub summary: serde_json::Value,
}

fn json_column(r: &Row, name: &str) -> rusqlite::Result<serde_json::Value> {
    Ok(serde_json::from_str(&r.get::<_, String>(name)?).unwrap_or(serde_json::Value::Null))
}

fn harness_version_from_row(r: &Row) -> rusqlite::Result<HarnessVersion> {
    Ok(HarnessVersion {
        id: r.get("id")?,
        parent_id: r.get("parent_id")?,
        name: r.get("name")?,
        digest: r.get("digest")?,
        manifest: json_column(r, "manifest")?,
        created_at: r.get("created_at")?,
        signature: r.get("signature")?,
    })
}

fn harness_origin_from_row(r: &Row) -> rusqlite::Result<HarnessOrigin> {
    Ok(HarnessOrigin {
        id: r.get("id")?,
        version_id: r.get("version_id")?,
        parent_version_id: r.get("parent_version_id")?,
        run_id: r.get("run_id")?,
        task: r.get("task")?,
        mode: r.get("mode")?,
        stage: r.get("stage")?,
        kind: r.get("kind")?,
        accepted: r.get::<_, Option<i64>>("accepted")?.map(|a| a != 0),
        adopted: r.get::<_, i64>("adopted")? != 0,
        detail: json_column(r, "detail")?,
        at: r.get("at")?,
        signature: r.get("signature")?,
    })
}

fn harness_status_from_row(r: &Row) -> rusqlite::Result<HarnessStatus> {
    Ok(HarnessStatus {
        id: r.get("id")?,
        version_id: r.get("version_id")?,
        status: r.get("status")?,
        reason: r.get("reason")?,
        approval_id: r.get("approval_id")?,
        run_id: r.get("run_id")?,
        at: r.get("at")?,
        signature: r.get("signature")?,
    })
}

fn harness_evaluation_from_row(r: &Row) -> rusqlite::Result<HarnessEvaluation> {
    Ok(HarnessEvaluation {
        id: r.get("id")?,
        version_id: r.get("version_id")?,
        baseline_version_id: r.get("baseline_version_id")?,
        run_id: r.get("run_id")?,
        kind: r.get("kind")?,
        task: r.get("task")?,
        metrics: json_column(r, "metrics")?,
        n: r.get("n")?,
        at: r.get("at")?,
        signature: r.get("signature")?,
    })
}

fn insert_harness_status(conn: &Connection, s: &HarnessStatus) -> Result<()> {
    conn.execute(
        "INSERT INTO harness_status (id, version_id, status, reason, approval_id, run_id, at, signature) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![s.id, s.version_id, s.status, s.reason, s.approval_id, s.run_id, s.at, s.signature],
    )?;
    insert_event(conn, "harness-status-changed", "mros", &EventIds::harness(&s.version_id, s.run_id.as_deref()), &json!({ "status": s.status, "reason": s.reason }), Some(s.at), None)?;
    Ok(())
}

/// One model call as the gateway saw it. Metadata only: no prompt, completion or header.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelCall {
    pub id: String,
    pub approval_id: String,
    pub grant_id: String,
    pub run_id: Option<String>,
    pub role: String,
    pub provider: String,
    pub model: String,
    pub endpoint: String,
    pub stream: bool,
    /// in_flight, ok, upstream_error, failed, incomplete or rejected.
    pub status: String,
    pub http_status: Option<i64>,
    pub error_type: Option<String>,
    pub error_message: Option<String>,
    pub prompt_tokens: Option<i64>,
    pub cached_tokens: Option<i64>,
    pub completion_tokens: Option<i64>,
    pub reasoning_tokens: Option<i64>,
    pub reserved_usd: f64,
    pub estimated_usd: Option<f64>,
    pub actual_usd: Option<f64>,
    pub usage_reported: bool,
    pub request_sha256: String,
    /// 1 for the first time this exact request body was sent under the approval, 2+ for retries.
    pub attempt: i64,
    pub upstream_id: Option<String>,
    pub started_at: i64,
    pub finished_at: Option<i64>,
    pub latency_ms: Option<i64>,
}

pub struct CallStart<'a> {
    pub approval_id: &'a str,
    pub grant_id: &'a str,
    pub run_id: Option<&'a str>,
    pub role: &'a str,
    pub provider: &'a str,
    pub model: &'a str,
    pub endpoint: &'a str,
    pub stream: bool,
    pub reserved_usd: f64,
    pub request_sha256: &'a str,
}

#[derive(Default)]
pub struct CallEnd {
    pub status: String,
    pub http_status: Option<i64>,
    pub error_type: Option<String>,
    pub error_message: Option<String>,
    pub prompt_tokens: Option<i64>,
    pub cached_tokens: Option<i64>,
    pub completion_tokens: Option<i64>,
    pub reasoning_tokens: Option<i64>,
    pub estimated_usd: f64,
    pub actual_usd: Option<f64>,
    pub usage_reported: bool,
    pub upstream_id: Option<String>,
}

#[derive(Debug)]
pub enum Reservation {
    Granted { call_id: String },
    /// Refused before anything was sent: the reservation would pass the approval's ceiling.
    OverBudget { spent: f64, max: f64 },
}

/// Spend under one approval: final calls at their estimate, in-flight calls at their reservation.
const SPEND: &str = "SELECT COALESCE(SUM(CASE WHEN status = 'in_flight' THEN reserved_usd ELSE COALESCE(estimated_usd, reserved_usd) END), 0) FROM model_calls WHERE approval_id = ?1";

fn approval_from_row(r: &Row) -> rusqlite::Result<Approval> {
    Ok(Approval {
        id: r.get("id")?,
        kind: r.get("kind")?,
        title: r.get("title")?,
        detail: r.get("detail")?,
        subject: serde_json::from_str(&r.get::<_, String>("subject")?).unwrap_or(serde_json::Value::Null),
        subject_sha256: r.get("subject_sha256")?,
        estimate: serde_json::from_str(&r.get::<_, String>("estimate")?).unwrap_or(serde_json::Value::Null),
        estimate_usd: r.get("estimate_usd")?,
        max_usd: r.get("max_usd")?,
        status: r.get("status")?,
        requested_by: r.get("requested_by")?,
        created_at: r.get("created_at")?,
        expires_at: r.get("expires_at")?,
        decided_at: r.get("decided_at")?,
        consumed_at: r.get("consumed_at")?,
        spent_usd: r.get("spent_usd")?,
        signature: r.get("signature")?,
    })
}

const APPROVAL_SELECT: &str = "SELECT a.*, (SELECT COALESCE(SUM(CASE WHEN c.status = 'in_flight' THEN c.reserved_usd ELSE COALESCE(c.estimated_usd, c.reserved_usd) END), 0) FROM model_calls c WHERE c.approval_id = a.id) AS spent_usd FROM approvals a";

fn grant_from_row(r: &Row) -> rusqlite::Result<Grant> {
    Ok(Grant {
        id: r.get("id")?,
        approval_id: r.get("approval_id")?,
        run_id: r.get("run_id")?,
        role: r.get("role")?,
        provider: r.get("provider")?,
        models: serde_json::from_str(&r.get::<_, String>("models")?).unwrap_or_default(),
        max_output_tokens: r.get("max_output_tokens")?,
        budget_usd: r.get("budget_usd")?,
        created_at: r.get("created_at")?,
        expires_at: r.get("expires_at")?,
        revoked_at: r.get("revoked_at")?,
    })
}

fn call_from_row(r: &Row) -> rusqlite::Result<ModelCall> {
    Ok(ModelCall {
        id: r.get("id")?,
        approval_id: r.get("approval_id")?,
        grant_id: r.get("grant_id")?,
        run_id: r.get("run_id")?,
        role: r.get("role")?,
        provider: r.get("provider")?,
        model: r.get("model")?,
        endpoint: r.get("endpoint")?,
        stream: r.get::<_, i64>("stream")? != 0,
        status: r.get("status")?,
        http_status: r.get("http_status")?,
        error_type: r.get("error_type")?,
        error_message: r.get("error_message")?,
        prompt_tokens: r.get("prompt_tokens")?,
        cached_tokens: r.get("cached_tokens")?,
        completion_tokens: r.get("completion_tokens")?,
        reasoning_tokens: r.get("reasoning_tokens")?,
        reserved_usd: r.get("reserved_usd")?,
        estimated_usd: r.get("estimated_usd")?,
        actual_usd: r.get("actual_usd")?,
        usage_reported: r.get::<_, i64>("usage_reported")? != 0,
        request_sha256: r.get("request_sha256")?,
        attempt: r.get("attempt")?,
        upstream_id: r.get("upstream_id")?,
        started_at: r.get("started_at")?,
        finished_at: r.get("finished_at")?,
        latency_ms: r.get("latency_ms")?,
    })
}

/// The store's connection while held: released, it rings the doorbell if what was written on it
/// added events (I1.3a), on every path that writes, after it committed.
pub struct Held<'a> {
    conn: std::sync::MutexGuard<'a, Connection>,
    store: &'a Store,
}

impl std::ops::Deref for Held<'_> {
    type Target = Connection;
    fn deref(&self) -> &Connection {
        &self.conn
    }
}

impl std::ops::DerefMut for Held<'_> {
    fn deref_mut(&mut self) -> &mut Connection {
        &mut self.conn
    }
}

impl Drop for Held<'_> {
    fn drop(&mut self) {
        self.store.ring(&self.conn);
    }
}

pub struct Store {
    conn: Mutex<Connection>,
    /// I1.3a: rung after a write commits new events, with the newest `seq` (the doorbell).
    on_events: std::sync::OnceLock<Box<dyn Fn(i64) + Send + Sync>>,
    /// The newest `seq` rung so far: one ring per write that added events, never one per event.
    rung: std::sync::atomic::AtomicI64,
}

fn experiment_from_row(row: &Row) -> rusqlite::Result<Experiment> {
    let config: String = row.get("config")?;
    let last_status: Option<String> = row.get("last_status")?;
    Ok(Experiment {
        id: row.get("id")?,
        project_id: row.get("project_id")?,
        parent_id: row.get("parent_id")?,
        slug: row.get("slug")?,
        title: row.get("title")?,
        kind: row.get("kind")?,
        hypothesis: row.get("hypothesis")?,
        command: row.get("command")?,
        config: serde_json::from_str(&config).unwrap_or(serde_json::Value::Null),
        seed: row.get("seed")?,
        backend: row.get("backend")?,
        interpretation: row.get("interpretation")?,
        env_keys: serde_json::from_str(&row.get::<_, String>("env_keys")?).unwrap_or_default(),
        env_keys_sig: row.get("env_keys_sig")?,
        origin: row.get::<_, Option<String>>("origin")?.and_then(|o| serde_json::from_str(&o).ok()),
        origin_sig: row.get("origin_sig")?,
        archived_at: row.get("archived_at")?,
        created_at: row.get("created_at")?,
        updated_at: row.get("updated_at")?,
        status: last_status.unwrap_or_else(|| "idle".into()),
        run_count: row.get("run_count")?,
        last_run_at: row.get("last_run_at")?,
        last_run_id: row.get("last_run_id")?,
    })
}

pub(crate) fn run_from_row(row: &Row) -> rusqlite::Result<Run> {
    let metrics: String = row.get("metrics")?;
    Ok(Run {
        id: row.get("id")?,
        experiment_id: row.get("experiment_id")?,
        status: row.get("status")?,
        exit_code: row.get("exit_code")?,
        source_rev: row.get("source_rev")?,
        backend: row.get("backend")?,
        command: row.get("command")?,
        log_path: row.get("log_path")?,
        metrics: serde_json::from_str(&metrics).unwrap_or(serde_json::Value::Null),
        failure: row.get("failure")?,
        started_at: row.get("started_at")?,
        finished_at: row.get("finished_at")?,
        queued_at: row.get("queued_at")?,
        pid: row.get("pid")?,
        pid_start: row.get("pid_start")?,
        run_dir: row.get("run_dir")?,
        manifest: serde_json::from_str(&row.get::<_, String>("manifest")?).unwrap_or(serde_json::Value::Null),
        log_sha256: row.get("log_sha256")?,
        cancel_requested: row.get::<_, i64>("cancel_requested")? != 0,
    })
}

/// Newest run first: queue order, then insertion order for runs queued in the same millisecond.
const NEWEST_RUN: &str = "ORDER BY COALESCE(r.queued_at, r.started_at) DESC, r.rowid DESC LIMIT 1";

fn experiment_select() -> String {
    format!(
        "SELECT e.*, \
         (SELECT status FROM runs r WHERE r.experiment_id = e.id {NEWEST_RUN}) AS last_status, \
         (SELECT id FROM runs r WHERE r.experiment_id = e.id {NEWEST_RUN}) AS last_run_id, \
         (SELECT COUNT(*) FROM runs r WHERE r.experiment_id = e.id) AS run_count, \
         (SELECT MAX(started_at) FROM runs r WHERE r.experiment_id = e.id) AS last_run_at \
         FROM experiments e"
    )
}

/// Owner-only: the store holds research records and, before 0.2, API keys.
#[cfg(unix)]
fn restrict_permissions(db: &Path) {
    use std::os::unix::fs::PermissionsExt;
    for suffix in ["", "-wal", "-shm"] {
        let file = std::path::PathBuf::from(format!("{}{suffix}", db.display()));
        if file.exists() {
            let _ = std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600));
        }
    }
}

impl Store {
    pub fn open(path: &Path) -> Result<Store> {
        let conn = Connection::open(path).with_context(|| format!("opening {}", path.display()))?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.busy_timeout(std::time::Duration::from_secs(5))?;
        conn.execute_batch(SCHEMA)?;
        conn.execute_batch(crate::skills::SCHEMA)?;
        for (table, column, decl) in ADDED_COLUMNS {
            match conn.execute(&format!("ALTER TABLE {table} ADD COLUMN {column} {decl}"), []) {
                Ok(_) => {}
                Err(e) if e.to_string().contains("duplicate column name") => {}
                Err(e) => return Err(e).with_context(|| format!("adding {table}.{column}")),
            }
        }
        // I1.1b: events written before `seq` are numbered once, in the order the log listed them
        // (their time, then the order written), after any already numbered.
        let base: i64 = conn.query_row("SELECT COALESCE(MAX(seq), 0) FROM events", [], |r| r.get(0))?;
        conn.execute(
            "UPDATE events SET seq = ?1 + t.n FROM (SELECT rowid AS r, ROW_NUMBER() OVER (ORDER BY at, rowid) AS n FROM events WHERE seq IS NULL) AS t WHERE events.rowid = t.r",
            [base],
        )?;
        conn.execute_batch(
            "CREATE UNIQUE INDEX IF NOT EXISTS events_seq ON events(seq); \
             CREATE INDEX IF NOT EXISTS events_run_seq ON events(run_id, seq); \
             CREATE INDEX IF NOT EXISTS events_kind_seq ON events(kind, seq); \
             CREATE INDEX IF NOT EXISTS events_ticket_seq ON events(ticket_id, seq); \
             CREATE INDEX IF NOT EXISTS events_assignment_seq ON events(assignment_id, seq); \
             CREATE INDEX IF NOT EXISTS events_correlation_seq ON events(correlation_id, seq); \
             CREATE INDEX IF NOT EXISTS events_source_seq ON events(source, seq); \
             CREATE INDEX IF NOT EXISTS events_approval_seq ON events(approval_id, seq); \
             CREATE INDEX IF NOT EXISTS events_project_seq ON events(project_id, seq); \
             CREATE INDEX IF NOT EXISTS events_experiment_seq ON events(experiment_id, seq); \
             CREATE INDEX IF NOT EXISTS events_harness_seq ON events(harness_version_id, seq);",
        )?;
        // Indexes on added columns, which an older store gains only above.
        conn.execute_batch(
            "CREATE INDEX IF NOT EXISTS taskbench_exposures_ticket ON taskbench_exposures(ticket_id, at); \
             CREATE INDEX IF NOT EXISTS events_ticket ON events(ticket_id, at); \
             CREATE INDEX IF NOT EXISTS events_assignment ON events(assignment_id, at);",
        )?;
        #[cfg(unix)]
        restrict_permissions(path);
        Ok(Store { conn: Mutex::new(conn), on_events: std::sync::OnceLock::new(), rung: std::sync::atomic::AtomicI64::new(i64::MAX) })
    }

    fn conn(&self) -> Held<'_> {
        Held { conn: self.conn.lock().unwrap_or_else(|poisoned| poisoned.into_inner()), store: self }
    }

    /// One IMMEDIATE transaction for a change that spans rows (the engine's commands):
    /// its rows, events and effects are recorded together or not at all. `f` must not call
    /// other `Store` methods, which would wait for the connection it holds.
    pub fn write<T>(&self, f: impl FnOnce(&rusqlite::Transaction) -> Result<T>) -> Result<T> {
        let mut conn = self.conn();
        let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let out = f(&tx)?;
        tx.commit()?;
        Ok(out)
    }

    /// I1.3a: what the doorbell calls with the newest `seq`, set once by the server at start. The
    /// newest `seq` then is its starting point: only writes after it ring.
    pub fn on_events(&self, f: impl Fn(i64) + Send + Sync + 'static) {
        let now = self.conn().query_row("SELECT COALESCE(MAX(seq), 0) FROM events", [], |r| r.get::<_, i64>(0)).unwrap_or(0);
        self.rung.store(now, std::sync::atomic::Ordering::SeqCst);
        let _ = self.on_events.set(Box::new(f));
    }

    /// Rings once, after a commit, if it added events: never inside a write, so a page that fetches
    /// at the ring finds the rows. Called as the connection is released (`Held`), after whatever
    /// was written on it committed.
    fn ring(&self, conn: &Connection) {
        let Some(f) = self.on_events.get() else { return };
        let Ok(seq) = conn.query_row("SELECT COALESCE(MAX(seq), 0) FROM events", [], |r| r.get::<_, i64>(0)) else { return };
        if seq > self.rung.fetch_max(seq, std::sync::atomic::Ordering::SeqCst) {
            f(seq);
        }
    }

    /// Queries on the store's connection (the engine's); `f` must not call other `Store` methods.
    pub fn read<T>(&self, f: impl FnOnce(&Connection) -> Result<T>) -> Result<T> {
        f(&self.conn())
    }

    // ---- projects
    fn project_from_row(r: &Row) -> rusqlite::Result<Project> {
        Ok(Project {
            id: r.get("id")?,
            name: r.get("name")?,
            path: r.get("path")?,
            created_at: r.get("created_at")?,
            updated_at: r.get("updated_at")?,
        })
    }

    /// Projects that are not archived.
    pub fn list_projects(&self) -> Result<Vec<Project>> {
        let conn = self.conn();
        let mut stmt = conn.prepare("SELECT * FROM projects WHERE archived_at IS NULL ORDER BY created_at")?;
        let rows = stmt.query_map([], Self::project_from_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Any project, archived or not: archived projects keep their runs resolvable.
    pub fn get_project(&self, id: &str) -> Result<Option<Project>> {
        let conn = self.conn();
        Ok(conn.query_row("SELECT * FROM projects WHERE id = ?1", [id], Self::project_from_row).optional()?)
    }

    pub fn insert_project(&self, name: &str, path: &str) -> Result<Project> {
        let now = now_ms();
        let project = Project { id: new_id("proj"), name: name.into(), path: path.into(), created_at: now, updated_at: now };
        self.conn().execute(
            "INSERT INTO projects (id, name, path, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![project.id, project.name, project.path, now, now],
        )?;
        Ok(project)
    }

    /// Hides the project. Its chats, experiments, runs and logs are retained, never deleted.
    pub fn archive_project(&self, id: &str) -> Result<bool> {
        let changed = self.conn().execute(
            "UPDATE projects SET archived_at = ?2 WHERE id = ?1 AND archived_at IS NULL",
            params![id, now_ms()],
        )?;
        Ok(changed == 1)
    }

    // ---- chats and messages
    fn chat_from_row(r: &Row) -> rusqlite::Result<Chat> {
        Ok(Chat {
            id: r.get("id")?,
            project_id: r.get("project_id")?,
            title: r.get("title")?,
            harness: r.get("harness")?,
            model: r.get("model")?,
            unread: r.get::<_, i64>("unread")? != 0,
            created_at: r.get("created_at")?,
            updated_at: r.get("updated_at")?,
            profile_id: r.get("profile_id")?,
            harness_version_id: r.get("harness_version_id")?,
        })
    }

    pub fn list_chats(&self) -> Result<Vec<Chat>> {
        let conn = self.conn();
        let mut stmt = conn.prepare("SELECT * FROM chats ORDER BY created_at")?;
        let rows = stmt.query_map([], Self::chat_from_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn get_chat(&self, id: &str) -> Result<Option<Chat>> {
        let conn = self.conn();
        Ok(conn.query_row("SELECT * FROM chats WHERE id = ?1", [id], Self::chat_from_row).optional()?)
    }

    pub fn insert_chat(&self, project_id: &str, title: &str, harness: &str, model: Option<&str>, profile_id: Option<&str>) -> Result<Chat> {
        let now = now_ms();
        let chat = Chat {
            id: new_id("chat"),
            project_id: project_id.into(),
            title: title.into(),
            harness: harness.into(),
            model: model.map(str::to_owned),
            unread: false,
            created_at: now,
            updated_at: now,
            profile_id: profile_id.map(str::to_owned),
            harness_version_id: None,
        };
        self.conn().execute(
            "INSERT INTO chats (id, project_id, title, harness, model, unread, created_at, updated_at, profile_id) VALUES (?1, ?2, ?3, ?4, ?5, 0, ?6, ?7, ?8)",
            params![chat.id, chat.project_id, chat.title, chat.harness, chat.model, now, now, chat.profile_id],
        )?;
        Ok(chat)
    }

    /// Pins a chat's harness version, once: `false` if it already has one.
    pub fn pin_chat_version(&self, chat_id: &str, version_id: &str) -> Result<bool> {
        Ok(self.conn().execute("UPDATE chats SET harness_version_id = ?2 WHERE id = ?1 AND harness_version_id IS NULL", params![chat_id, version_id])? == 1)
    }

    pub fn set_message_version(&self, message_id: &str, version_id: &str) -> Result<()> {
        self.conn().execute("UPDATE messages SET harness_version_id = ?2 WHERE id = ?1", params![message_id, version_id])?;
        Ok(())
    }

    pub fn update_chat(&self, id: &str, title: Option<&str>, harness: Option<&str>, model: Option<Option<&str>>, unread: Option<bool>) -> Result<Option<Chat>> {
        let now = now_ms();
        {
            let conn = self.conn();
            if let Some(title) = title {
                conn.execute("UPDATE chats SET title = ?2, updated_at = ?3 WHERE id = ?1", params![id, title, now])?;
            }
            if let Some(harness) = harness {
                conn.execute("UPDATE chats SET harness = ?2, updated_at = ?3 WHERE id = ?1", params![id, harness, now])?;
            }
            if let Some(model) = model {
                conn.execute("UPDATE chats SET model = ?2, updated_at = ?3 WHERE id = ?1", params![id, model, now])?;
            }
            if let Some(unread) = unread {
                conn.execute("UPDATE chats SET unread = ?2 WHERE id = ?1", params![id, unread as i64])?;
            }
        }
        self.get_chat(id)
    }

    pub fn delete_chat(&self, id: &str) -> Result<()> {
        let conn = self.conn();
        conn.execute("DELETE FROM messages WHERE chat_id = ?1", [id])?;
        conn.execute("DELETE FROM chats WHERE id = ?1", [id])?;
        Ok(())
    }

    fn message_from_row(r: &Row) -> rusqlite::Result<Message> {
        Ok(Message {
            id: r.get("id")?,
            chat_id: r.get("chat_id")?,
            role: r.get("role")?,
            content: r.get("content")?,
            status: r.get("status")?,
            created_at: r.get("created_at")?,
            updated_at: r.get("updated_at")?,
            harness_version_id: r.get("harness_version_id")?,
        })
    }

    pub fn list_messages(&self, chat_id: &str) -> Result<Vec<Message>> {
        let conn = self.conn();
        let mut stmt = conn.prepare("SELECT * FROM messages WHERE chat_id = ?1 ORDER BY created_at, rowid")?;
        let rows = stmt.query_map([chat_id], Self::message_from_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn insert_message(&self, chat_id: &str, role: &str, content: &str, status: &str) -> Result<Message> {
        let now = now_ms();
        let message = Message {
            id: new_id("msg"),
            chat_id: chat_id.into(),
            role: role.into(),
            content: content.into(),
            status: status.into(),
            created_at: now,
            updated_at: now,
            harness_version_id: None,
        };
        let conn = self.conn();
        conn.execute(
            "INSERT INTO messages (id, chat_id, role, content, status, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![message.id, message.chat_id, message.role, message.content, message.status, now, now],
        )?;
        conn.execute("UPDATE chats SET updated_at = ?2 WHERE id = ?1", params![chat_id, now])?;
        Ok(message)
    }

    pub fn update_message(&self, id: &str, content: &str, status: &str) -> Result<Option<Message>> {
        let conn = self.conn();
        conn.execute(
            "UPDATE messages SET content = ?2, status = ?3, updated_at = ?4 WHERE id = ?1",
            params![id, content, status, now_ms()],
        )?;
        Ok(conn.query_row("SELECT * FROM messages WHERE id = ?1", [id], Self::message_from_row).optional()?)
    }

    /// Messages left streaming by a process that died; called at startup.
    pub fn interrupt_streaming_messages(&self) -> Result<usize> {
        Ok(self.conn().execute(
            "UPDATE messages SET status = 'interrupted', updated_at = ?1 WHERE status = 'streaming'",
            [now_ms()],
        )?)
    }

    // ---- experiments and runs
    pub fn list_experiments(&self, project_id: &str) -> Result<Vec<Experiment>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(&format!("{} WHERE e.project_id = ?1 ORDER BY e.created_at", experiment_select()))?;
        let rows = stmt.query_map([project_id], experiment_from_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn list_all_experiments(&self) -> Result<Vec<Experiment>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(&format!("{} ORDER BY e.created_at", experiment_select()))?;
        let rows = stmt.query_map([], experiment_from_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// R3.7: an experiment, on a connection already open (a plan's step holds one).
    pub(crate) fn experiment_in(conn: &Connection, id: &str) -> Result<Option<Experiment>> {
        Ok(conn.query_row(&format!("{} WHERE e.id = ?1", experiment_select()), [id], experiment_from_row).optional()?)
    }

    /// R3.7: an experiment's runs, newest first, on a connection already open.
    pub(crate) fn runs_in(conn: &Connection, experiment_id: &str) -> Result<Vec<Run>> {
        let mut stmt = conn.prepare("SELECT * FROM runs r WHERE experiment_id = ?1 ORDER BY COALESCE(r.queued_at, r.started_at) DESC, r.rowid DESC")?;
        let rows = stmt.query_map([experiment_id], run_from_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn get_experiment(&self, id: &str) -> Result<Option<Experiment>> {
        let conn = self.conn();
        Ok(conn
            .query_row(&format!("{} WHERE e.id = ?1", experiment_select()), [id], experiment_from_row)
            .optional()?)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn insert_experiment(
        &self,
        project_id: &str,
        parent_id: Option<&str>,
        slug: &str,
        title: &str,
        kind: &str,
        hypothesis: &str,
        command: &str,
        config: &serde_json::Value,
        seed: Option<i64>,
        backend: &str,
    ) -> Result<Experiment> {
        let now = now_ms();
        let id = new_id("exp");
        self.conn().execute(
            "INSERT INTO experiments (id, project_id, parent_id, slug, title, kind, hypothesis, command, config, seed, backend, created_at, updated_at) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
            params![id, project_id, parent_id, slug, title, kind, hypothesis, command, config.to_string(), seed, backend, now, now],
        )?;
        self.get_experiment(&id)?.context("experiment vanished after insert")
    }

    /// An experiment an agent's ticket makes (`crate::agent_experiments`), with its signed origin.
    /// Its `origin.key` (its normalized request) is checked again here: the same request from
    /// the same ticket returns the experiment the first one made, and `false`. Otherwise
    /// `check` runs first, in the same transaction (the engine's scope and limits).
    #[allow(clippy::too_many_arguments)]
    pub fn insert_agent_experiment(
        &self,
        id: &str,
        project_id: &str,
        parent_id: Option<&str>,
        slug: &str,
        title: &str,
        kind: &str,
        hypothesis: &str,
        command: &str,
        config: &serde_json::Value,
        seed: Option<i64>,
        origin: &serde_json::Value,
        origin_sig: &str,
        check: impl FnOnce(&rusqlite::Transaction) -> Result<()>,
    ) -> Result<(Experiment, bool)> {
        let now = now_ms();
        let (id, fresh) = self.write(|tx| {
            let ticket = origin["ticket"].as_str().unwrap_or_default();
            let key = origin["key"].as_str().unwrap_or_default();
            let existing: Option<String> = tx
                .query_row(
                    "SELECT id FROM experiments WHERE json_extract(origin, '$.ticket') = ?1 AND json_extract(origin, '$.key') = ?2",
                    params![ticket, key],
                    |r| r.get(0),
                )
                .optional()?;
            if let Some(existing) = existing {
                return Ok((existing, false));
            }
            check(tx)?;
            tx.execute(
                "INSERT INTO experiments (id, project_id, parent_id, slug, title, kind, hypothesis, command, config, seed, backend, origin, origin_sig, created_at, updated_at) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, 'local', ?11, ?12, ?13, ?13)",
                params![id, project_id, parent_id, slug, title, kind, hypothesis, command, config.to_string(), seed, origin.to_string(), origin_sig, now],
            )?;
            Ok((id.to_string(), true))
        })?;
        Ok((self.get_experiment(&id)?.context("experiment vanished after insert")?, fresh))
    }

    /// Whether a project already has an experiment with this slug.
    pub fn slug_taken(&self, project_id: &str, slug: &str) -> Result<bool> {
        Ok(self.conn().query_row("SELECT 1 FROM experiments WHERE project_id = ?1 AND slug = ?2", params![project_id, slug], |_| Ok(())).optional()?.is_some())
    }

    pub fn set_interpretation(&self, id: &str, interpretation: &str) -> Result<Option<Experiment>> {
        self.conn().execute(
            "UPDATE experiments SET interpretation = ?2, updated_at = ?3 WHERE id = ?1",
            params![id, interpretation, now_ms()],
        )?;
        self.get_experiment(id)
    }

    pub fn list_runs(&self, experiment_id: &str) -> Result<Vec<Run>> {
        let conn = self.conn();
        let mut stmt = conn.prepare("SELECT * FROM runs r WHERE experiment_id = ?1 ORDER BY COALESCE(r.queued_at, r.started_at) DESC, r.rowid DESC")?;
        let rows = stmt.query_map([experiment_id], run_from_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Queued and running runs, oldest first (queue order).
    pub fn list_active_runs(&self) -> Result<Vec<Run>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(&format!("SELECT * FROM runs r WHERE status IN {UNFINISHED} ORDER BY COALESCE(r.queued_at, r.started_at), r.rowid"))?;
        let rows = stmt.query_map([], run_from_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn count_runs(&self) -> Result<i64> {
        Ok(self.conn().query_row("SELECT COUNT(*) FROM runs", [], |r| r.get(0))?)
    }

    pub fn get_run(&self, id: &str) -> Result<Option<Run>> {
        let conn = self.conn();
        Ok(conn.query_row("SELECT * FROM runs WHERE id = ?1", [id], run_from_row).optional()?)
    }

    /// The run an engine effect started, if it started one (its manifest names the effect).
    pub fn run_for_effect(&self, effect_id: &str) -> Result<Option<String>> {
        Ok(self.conn().query_row("SELECT id FROM runs WHERE json_extract(manifest, '$.engine.effectId') = ?1", [effect_id], |r| r.get(0)).optional()?)
    }

    /// A new run waits in `queued` until a slot frees; its manifest is fixed from here on.
    #[allow(clippy::too_many_arguments)]
    pub fn insert_run(&self, id: &str, experiment_id: &str, backend: &str, command: &str, source_rev: Option<&str>, log_path: &str, run_dir: &str, manifest: &serde_json::Value) -> Result<Run> {
        let now = now_ms();
        self.conn().execute(
            "INSERT INTO runs (id, experiment_id, status, backend, command, source_rev, log_path, run_dir, manifest, queued_at, started_at) \
             VALUES (?1, ?2, 'queued', ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?9)",
            params![id, experiment_id, backend, command, source_rev, log_path, run_dir, manifest.to_string(), now],
        )?;
        let ids = EventIds { experiment_id: Some(experiment_id.into()), ..EventIds::run(id) };
        self.record_event("run-queued", "mros", &ids, &json!({ "backend": backend, "command": command }), None, None)?;
        self.get_run(id)?.context("run vanished after insert")
    }

    // ---- events: an append-only record of what happened, from trusted sources only
    /// `source` is `mros` (its own actions), `gateway` (the ledger), `job` (a job script's
    /// own record) or `judging` (a judging container's results). `at` defaults to now.
    pub fn record_event(&self, kind: &str, source: &str, ids: &EventIds, payload: &serde_json::Value, at: Option<i64>, error: Option<&str>) -> Result<String> {
        insert_event(&self.conn(), kind, source, ids, payload, at, error)
    }

    /// Calls the gateway refused at a spending limit, per role, for one run.
    pub fn refusals_for_run(&self, run_id: &str) -> Result<Vec<(String, i64)>> {
        let conn = self.conn();
        let mut stmt = conn.prepare("SELECT role, COUNT(*) FROM model_calls WHERE run_id = ?1 AND status = 'rejected' AND error_type = 'mros_spend_limit' GROUP BY role ORDER BY role")?;
        let rows = stmt.query_map([run_id], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Newest first, optionally for one run, one harness version or one kind, before a time.
    pub fn list_events(&self, run_id: Option<&str>, harness_version_id: Option<&str>, kind: Option<&str>, before: Option<i64>, limit: i64) -> Result<Vec<serde_json::Value>> {
        self.find_events(&EventFilter { run_id, harness_version_id, kind, before, limit, ..Default::default() })
    }

    /// Newest first, narrowed by any of the filter's fields.
    pub fn find_events(&self, f: &EventFilter) -> Result<Vec<serde_json::Value>> {
        let (sql, args) = Self::events_query(f);
        let conn = self.conn();
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt.query_map(rusqlite::params_from_iter(args.iter()), |r| {
            Ok(json!({
                "id": r.get::<_, String>(0)?, "at": r.get::<_, i64>(1)?, "kind": r.get::<_, String>(2)?, "source": r.get::<_, String>(3)?,
                "projectId": r.get::<_, Option<String>>(4)?, "experimentId": r.get::<_, Option<String>>(5)?, "runId": r.get::<_, Option<String>>(6)?,
                "approvalId": r.get::<_, Option<String>>(7)?, "harnessVersionId": r.get::<_, Option<String>>(8)?, "correlationId": r.get::<_, Option<String>>(9)?,
                "payload": serde_json::from_str::<serde_json::Value>(&r.get::<_, String>(10)?).unwrap_or(serde_json::Value::Null),
                "error": r.get::<_, Option<String>>(11)?,
                "ticketId": r.get::<_, Option<String>>(12)?, "assignmentId": r.get::<_, Option<String>>(13)?, "sessionId": r.get::<_, Option<String>>(14)?,
                "runtime": r.get::<_, Option<String>>(15)?, "model": r.get::<_, Option<String>>(16)?, "seq": r.get::<_, Option<i64>>(17)?,
            }))
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// I1.1b: the events query for `f`: only the filters given, so each can use its index; paged
    /// by `seq`, never skipping or repeating an event.
    pub(crate) fn events_query(f: &EventFilter) -> (String, Vec<rusqlite::types::Value>) {
        let mut clauses: Vec<String> = vec![];
        let mut args: Vec<rusqlite::types::Value> = vec![];
        let mut eq = |column: &str, value: Option<&str>| {
            if let Some(v) = value {
                args.push(v.to_string().into());
                clauses.push(format!("{column} = ?{}", args.len()));
            }
        };
        eq("run_id", f.run_id);
        eq("kind", f.kind);
        eq("harness_version_id", f.harness_version_id);
        eq("ticket_id", f.ticket_id);
        eq("assignment_id", f.assignment_id);
        eq("correlation_id", f.correlation_id);
        eq("source", f.source);
        eq("project_id", f.project_id);
        eq("experiment_id", f.experiment_id);
        eq("approval_id", f.approval_id);
        if let Some(root) = f.objective {
            args.push(root.to_string().into());
            let n = args.len();
            clauses.push(format!("(correlation_id = ?{n} OR ticket_id IN (SELECT id FROM tickets WHERE root_id = ?{n}))"));
        }
        if let Some(at) = f.before {
            args.push(at.into());
            clauses.push(format!("at < ?{}", args.len()));
        }
        if !f.kinds.is_empty() {
            let mut slots = vec![];
            for k in &f.kinds {
                args.push(k.clone().into());
                slots.push(format!("?{}", args.len()));
            }
            clauses.push(format!("kind IN ({})", slots.join(", ")));
        }
        if let Some(at) = f.since {
            args.push(at.into());
            clauses.push(format!("at >= ?{}", args.len()));
        }
        if let Some(at) = f.until {
            args.push(at.into());
            clauses.push(format!("at < ?{}", args.len()));
        }
        if let Some(seq) = f.before_seq {
            args.push(seq.into());
            clauses.push(format!("seq < ?{}", args.len()));
        }
        if let Some(seq) = f.after_seq {
            args.push(seq.into());
            clauses.push(format!("seq > ?{}", args.len()));
        }
        args.push(f.limit.into());
        let sql = format!(
            "SELECT id, at, kind, source, project_id, experiment_id, run_id, approval_id, harness_version_id, correlation_id, payload, error, \
             ticket_id, assignment_id, session_id, runtime, model, seq FROM events {} ORDER BY seq {} LIMIT ?{}",
            if clauses.is_empty() { String::new() } else { format!("WHERE {}", clauses.join(" AND ")) },
            if f.after_seq.is_some() { "ASC" } else { "DESC" },
            args.len()
        );
        (sql, args)
    }

    // ---- the harness registry: versions are inserted once and never changed; origins,
    // statuses and evaluations are only ever appended
    pub fn harness_version(&self, id: &str) -> Result<Option<HarnessVersion>> {
        Ok(self.conn().query_row("SELECT * FROM harness_versions WHERE id = ?1", [id], harness_version_from_row).optional()?)
    }

    pub fn harness_version_by_digest(&self, digest: &str) -> Result<Option<HarnessVersion>> {
        Ok(self.conn().query_row("SELECT * FROM harness_versions WHERE digest = ?1", [digest], harness_version_from_row).optional()?)
    }

    /// Oldest first.
    pub fn list_harness_versions(&self) -> Result<Vec<HarnessVersion>> {
        let conn = self.conn();
        let mut stmt = conn.prepare("SELECT * FROM harness_versions ORDER BY created_at, rowid")?;
        let rows = stmt.query_map([], harness_version_from_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// For one version, or for one run.
    pub fn harness_origins(&self, version_id: Option<&str>, run_id: Option<&str>) -> Result<Vec<HarnessOrigin>> {
        let conn = self.conn();
        let mut stmt = conn.prepare("SELECT * FROM harness_origins WHERE (?1 IS NULL OR version_id = ?1) AND (?2 IS NULL OR run_id = ?2) ORDER BY at, rowid")?;
        let rows = stmt.query_map(params![version_id, run_id], harness_origin_from_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Oldest first; the last verified row is the version's status.
    pub fn harness_statuses(&self, version_id: &str) -> Result<Vec<HarnessStatus>> {
        let conn = self.conn();
        let mut stmt = conn.prepare("SELECT * FROM harness_status WHERE version_id = ?1 ORDER BY at, rowid")?;
        let rows = stmt.query_map([version_id], harness_status_from_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn harness_evaluations(&self, version_id: &str) -> Result<Vec<HarnessEvaluation>> {
        let conn = self.conn();
        let mut stmt = conn.prepare("SELECT * FROM harness_evaluations WHERE version_id = ?1 ORDER BY at, rowid")?;
        let rows = stmt.query_map([version_id], harness_evaluation_from_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// The summary of a run's import, if it was imported.
    pub fn harness_import(&self, run_id: &str) -> Result<Option<serde_json::Value>> {
        let conn = self.conn();
        let summary: Option<String> = conn.query_row("SELECT summary FROM harness_imports WHERE run_id = ?1", [run_id], |r| r.get(0)).optional()?;
        Ok(summary.map(|s| serde_json::from_str(&s).unwrap_or(serde_json::Value::Null)))
    }

    /// Writes a run's import in one transaction, so a failure leaves nothing half-imported.
    /// A run is imported once; a version whose digest exists is an error here (the caller
    /// resolves known digests to their versions first).
    pub fn record_harness_import(&self, import: &HarnessImport) -> Result<()> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        let at = now_ms();
        tx.execute("INSERT INTO harness_imports (run_id, at, summary) VALUES (?1, ?2, ?3)", params![import.run_id, at, import.summary.to_string()])?;
        let run = Some(import.run_id.as_str());
        for v in &import.versions {
            tx.execute(
                "INSERT INTO harness_versions (id, parent_id, name, digest, manifest, created_at, signature) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![v.id, v.parent_id, v.name, v.digest, crate::approvals::canonical(&v.manifest), v.created_at, v.signature],
            )?;
            let origin = import.origins.iter().find(|o| o.version_id == v.id);
            insert_event(&tx, "harness-version-created", "mros", &EventIds::harness(&v.id, run), &json!({
                "digest": v.digest, "name": v.name, "parent": v.parent_id,
                "task": origin.map(|o| o.task.clone()), "mode": origin.map(|o| o.mode.clone()), "stage": origin.map(|o| o.stage.clone()),
            }), Some(v.created_at), None)?;
        }
        for o in &import.origins {
            tx.execute(
                "INSERT INTO harness_origins (id, version_id, parent_version_id, run_id, task, mode, stage, kind, accepted, adopted, detail, at, signature) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
                params![o.id, o.version_id, o.parent_version_id, o.run_id, o.task, o.mode, o.stage, o.kind, o.accepted, o.adopted, o.detail.to_string(), o.at, o.signature],
            )?;
        }
        for s in &import.statuses {
            insert_harness_status(&tx, s)?;
        }
        for e in &import.evaluations {
            tx.execute(
                "INSERT INTO harness_evaluations (id, version_id, baseline_version_id, run_id, kind, task, metrics, n, at, signature) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                params![e.id, e.version_id, e.baseline_version_id, e.run_id, e.kind, e.task, crate::approvals::canonical(&e.metrics), e.n, e.at, e.signature],
            )?;
            insert_event(&tx, "harness-evaluation-recorded", "mros", &EventIds::harness(&e.version_id, run), &json!({ "kind": e.kind, "n": e.n, "task": e.task, "baseline": e.baseline_version_id }), Some(e.at), None)?;
        }
        let summary = &import.summary;
        insert_event(&tx, "harness-imported", "mros", &EventIds::run(&import.run_id), &json!({
            "versions": summary["versions"].as_array().map(|v| v.len()), "created": import.versions.len(),
            "evaluations": import.evaluations.len(), "refused": summary["refused"].as_array().map(|r| r.len()),
        }), Some(at), None)?;
        tx.commit()?;
        Ok(())
    }

    pub fn append_harness_status(&self, status: &HarnessStatus) -> Result<()> {
        insert_harness_status(&self.conn(), status)
    }

    // ---- agent profiles and their harnesses (H3)
    pub fn agent_profile(&self, id: &str) -> Result<Option<AgentProfile>> {
        Ok(self.conn().query_row("SELECT * FROM agent_profiles WHERE id = ?1", [id], agent_profile_from_row).optional()?)
    }

    pub fn harness_authored(&self, version_id: &str) -> Result<Vec<HarnessAuthored>> {
        let conn = self.conn();
        let mut stmt = conn.prepare("SELECT * FROM harness_authored WHERE version_id = ?1 ORDER BY at, rowid")?;
        let rows = stmt.query_map([version_id], harness_authored_from_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Oldest first.
    pub fn harness_adoptions(&self, profile_id: &str) -> Result<Vec<HarnessAdoption>> {
        let conn = self.conn();
        let mut stmt = conn.prepare("SELECT * FROM harness_adoptions WHERE profile_id = ?1 ORDER BY at, rowid")?;
        let rows = stmt.query_map([profile_id], harness_adoption_from_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// A profile, its baseline version (new or already registered) and the record that it is
    /// the profile's harness, in one transaction.
    pub fn insert_profile(&self, profile: &AgentProfile, version: Option<&HarnessVersion>, draft: Option<&HarnessStatus>, authored: &HarnessAuthored, baseline: &HarnessAdoption) -> Result<()> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        tx.execute(
            "INSERT INTO agent_profiles (id, name, purpose, runtime, model, created_at, signature) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![profile.id, profile.name, profile.purpose, profile.runtime, profile.model, profile.created_at, profile.signature],
        )?;
        if let Some(v) = version {
            tx.execute(
                "INSERT INTO harness_versions (id, parent_id, name, digest, manifest, created_at, signature) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![v.id, v.parent_id, v.name, v.digest, crate::approvals::canonical(&v.manifest), v.created_at, v.signature],
            )?;
            insert_event(&tx, "harness-version-created", "mros", &EventIds::harness(&v.id, None), &json!({ "digest": v.digest, "name": v.name, "parent": v.parent_id, "profile": profile.id }), Some(v.created_at), None)?;
        }
        if let Some(s) = draft {
            insert_harness_status(&tx, s)?;
        }
        tx.execute(
            "INSERT INTO harness_authored (id, version_id, method, profile_id, from_version_id, detail, at, signature) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![authored.id, authored.version_id, authored.method, authored.profile_id, authored.from_version_id, crate::approvals::canonical(&authored.detail), authored.at, authored.signature],
        )?;
        insert_adoption(&tx, baseline)?;
        tx.commit()?;
        Ok(())
    }

    /// A version authored in MROS (such as `skill-equip`), with its draft status and its
    /// authoring record, in one transaction; the version only when it is new.
    pub fn insert_authored_version(&self, version: Option<&HarnessVersion>, draft: Option<&HarnessStatus>, authored: &HarnessAuthored) -> Result<()> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        if let Some(v) = version {
            tx.execute(
                "INSERT INTO harness_versions (id, parent_id, name, digest, manifest, created_at, signature) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![v.id, v.parent_id, v.name, v.digest, crate::approvals::canonical(&v.manifest), v.created_at, v.signature],
            )?;
            insert_event(&tx, "harness-version-created", "mros", &EventIds::harness(&v.id, None), &json!({ "digest": v.digest, "name": v.name, "parent": v.parent_id, "method": authored.method }), Some(v.created_at), None)?;
        }
        if let Some(s) = draft {
            insert_harness_status(&tx, s)?;
        }
        tx.execute(
            "INSERT INTO harness_authored (id, version_id, method, profile_id, from_version_id, detail, at, signature) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![authored.id, authored.version_id, authored.method, authored.profile_id, authored.from_version_id, crate::approvals::canonical(&authored.detail), authored.at, authored.signature],
        )?;
        tx.commit()?;
        Ok(())
    }

    pub fn append_adoption(&self, adoption: &HarnessAdoption) -> Result<()> {
        insert_adoption(&self.conn(), adoption)
    }

    pub fn insert_turn(&self, turn: &HarnessTurn) -> Result<()> {
        let conn = self.conn();
        conn.execute(
            "INSERT INTO harness_turns (id, message_id, chat_id, profile_id, version_id, digest, rendered, runtime, model, metered, approval_id, settings, at, signature) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
            params![turn.id, turn.message_id, turn.chat_id, turn.profile_id, turn.version_id, turn.digest, turn.rendered, turn.runtime, turn.model, turn.metered, turn.approval_id, crate::approvals::canonical(&turn.settings), turn.at, turn.signature],
        )?;
        let ids = EventIds { approval_id: turn.approval_id.clone(), ..EventIds::harness(&turn.version_id, None) };
        insert_event(&conn, "harness-turn", "mros", &ids, &json!({ "profile": turn.profile_id, "version": turn.version_id, "rendered": turn.rendered, "runtime": turn.runtime, "model": turn.model, "metered": turn.metered }), Some(turn.at), None)?;
        Ok(())
    }

    /// I1.2e: every adoption naming a version, as adopted or as the one it replaced; oldest first.
    pub fn harness_adoptions_naming(&self, version_id: &str) -> Result<Vec<HarnessAdoption>> {
        let conn = self.conn();
        let mut stmt = conn.prepare("SELECT * FROM harness_adoptions WHERE version_id = ?1 OR previous_version_id = ?1 ORDER BY at, rowid")?;
        let rows = stmt.query_map([version_id], harness_adoption_from_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// I1.2e: the chat turns run on a version, newest first, at most `limit`.
    pub fn harness_turns_on(&self, version_id: &str, limit: i64) -> Result<Vec<HarnessTurn>> {
        let conn = self.conn();
        let mut stmt = conn.prepare("SELECT * FROM harness_turns WHERE version_id = ?1 ORDER BY at DESC, rowid DESC LIMIT ?2")?;
        let rows = stmt.query_map(params![version_id, limit], harness_turn_from_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Oldest first.
    pub fn harness_turns(&self, chat_id: &str) -> Result<Vec<HarnessTurn>> {
        let conn = self.conn();
        let mut stmt = conn.prepare("SELECT * FROM harness_turns WHERE chat_id = ?1 ORDER BY at, rowid")?;
        let rows = stmt.query_map([chat_id], harness_turn_from_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    // ---- improvement requests (H4): inserted once, never changed; their runs only appended
    pub fn insert_improvement(&self, i: &Improvement) -> Result<()> {
        let conn = self.conn();
        conn.execute(
            "INSERT INTO improvements (id, benchmark, profile_id, target_version_id, request, created_at, signature) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![i.id, i.benchmark, i.profile_id, i.target_version_id, crate::approvals::canonical(&i.request), i.created_at, i.signature],
        )?;
        let ids = EventIds { correlation_id: Some(i.id.clone()), harness_version_id: i.target_version_id.clone(), ..Default::default() };
        insert_event(&conn, "improvement-requested", "mros", &ids, &json!({ "kind": i.benchmark, "profile": i.profile_id, "version": i.target_version_id }), Some(i.created_at), None)?;
        Ok(())
    }

    pub fn improvement(&self, id: &str) -> Result<Option<Improvement>> {
        Ok(self.conn().query_row("SELECT * FROM improvements WHERE id = ?1", [id], improvement_from_row).optional()?)
    }

    /// Newest first.
    pub fn list_improvements(&self) -> Result<Vec<Improvement>> {
        let conn = self.conn();
        let mut stmt = conn.prepare("SELECT * FROM improvements ORDER BY created_at DESC, rowid DESC")?;
        let rows = stmt.query_map([], improvement_from_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn link_improvement_run(&self, link: &ImprovementRun) -> Result<()> {
        let conn = self.conn();
        conn.execute(
            "INSERT INTO improvement_runs (run_id, improvement_id, approval_id, at, signature) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![link.run_id, link.improvement_id, link.approval_id, link.at, link.signature],
        )?;
        let ids = EventIds { correlation_id: Some(link.improvement_id.clone()), run_id: Some(link.run_id.clone()), approval_id: Some(link.approval_id.clone()), ..Default::default() };
        insert_event(&conn, "improvement-started", "mros", &ids, &json!({}), Some(link.at), None)?;
        Ok(())
    }

    /// Oldest first.
    pub fn improvement_runs(&self, improvement_id: &str) -> Result<Vec<ImprovementRun>> {
        let conn = self.conn();
        let mut stmt = conn.prepare("SELECT * FROM improvement_runs WHERE improvement_id = ?1 ORDER BY at, rowid")?;
        let rows = stmt.query_map([improvement_id], improvement_run_from_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn improvement_of_run(&self, run_id: &str) -> Result<Option<ImprovementRun>> {
        Ok(self.conn().query_row("SELECT * FROM improvement_runs WHERE run_id = ?1", [run_id], improvement_run_from_row).optional()?)
    }

    /// Every approval of one kind, newest first.
    pub fn approvals_of_kind(&self, kind: &str) -> Result<Vec<Approval>> {
        self.expire_approvals()?;
        let conn = self.conn();
        let mut stmt = conn.prepare(&format!("{APPROVAL_SELECT} WHERE a.kind = ?1 ORDER BY a.created_at DESC"))?;
        let rows = stmt.query_map([kind], approval_from_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// What one completed call of a role and model has cost on average, from the ledger, with
    /// the number of calls it is the mean of; `None` before there is one.
    pub fn mean_call_cost(&self, role: &str, model: &str) -> Result<Option<(f64, i64)>> {
        let conn = self.conn();
        let (mean, n): (Option<f64>, i64) = conn.query_row(
            "SELECT AVG(COALESCE(estimated_usd, reserved_usd)), COUNT(*) FROM model_calls WHERE role = ?1 AND model = ?2 AND status = 'ok'",
            params![role, model],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        Ok(mean.filter(|_| n > 0).map(|m| (m, n)))
    }

    /// The kinds of the events recorded for one correlation id, oldest first.
    pub fn correlated_kinds(&self, correlation_id: &str) -> Result<Vec<String>> {
        let conn = self.conn();
        let mut stmt = conn.prepare("SELECT kind FROM events WHERE correlation_id = ?1 ORDER BY at, id")?;
        let rows = stmt.query_map([correlation_id], |r| r.get(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// queued → running; false if the run already left the queue (e.g. it was cancelled).
    pub fn mark_run_started(&self, id: &str, pid: i64, pid_start: Option<&str>) -> Result<bool> {
        let started = self.conn().execute(
            "UPDATE runs SET status = 'running', started_at = ?2, pid = ?3, pid_start = ?4 WHERE id = ?1 AND status = 'queued'",
            params![id, now_ms(), pid, pid_start],
        )? == 1;
        if started {
            self.record_event("run-started", "mros", &EventIds::run(id), &json!({}), None, None)?;
        }
        Ok(started)
    }

    /// Records a final status exactly once. A run that already finished is never
    /// overwritten; `None` means this call changed nothing.
    pub fn finish_run(&self, id: &str, status: &str, exit_code: Option<i64>, metrics: &serde_json::Value, failure: Option<&str>, log_sha256: Option<&str>) -> Result<Option<Run>> {
        let changed = self.conn().execute(
            &format!("UPDATE runs SET status = ?2, exit_code = ?3, metrics = ?4, failure = ?5, log_sha256 = ?6, finished_at = ?7 WHERE id = ?1 AND status IN {UNFINISHED}"),
            params![id, status, exit_code, metrics.to_string(), failure, log_sha256, now_ms()],
        )?;
        if changed == 0 {
            return Ok(None);
        }
        self.record_event("run-finished", "mros", &EventIds::run(id), &json!({ "status": status, "exitCode": exit_code, "failure": failure }), None, None)?;
        self.get_run(id)
    }

    pub fn request_cancel(&self, id: &str) -> Result<bool> {
        Ok(self.conn().execute(&format!("UPDATE runs SET cancel_requested = 1 WHERE id = ?1 AND status IN {UNFINISHED}"), [id])? == 1)
    }

    // ---- environment variables (names here, values in the secret store)
    pub fn list_env(&self) -> Result<Vec<EnvMeta>> {
        let conn = self.conn();
        let mut stmt = conn.prepare("SELECT key, storage, updated_at FROM env_vars ORDER BY key")?;
        let rows = stmt.query_map([], |r| Ok(EnvMeta { key: r.get(0)?, storage: r.get(1)?, updated_at: r.get(2)? }))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Records that a variable exists and where its value is kept; the value column stays empty.
    pub fn upsert_env_meta(&self, key: &str, storage: &str) -> Result<()> {
        self.conn().execute(
            "INSERT INTO env_vars (key, value, storage, updated_at) VALUES (?1, '', ?2, ?3) \
             ON CONFLICT(key) DO UPDATE SET value = '', storage = excluded.storage, updated_at = excluded.updated_at",
            params![key, storage, now_ms()],
        )?;
        Ok(())
    }

    pub fn delete_env(&self, key: &str) -> Result<()> {
        self.conn().execute("DELETE FROM env_vars WHERE key = ?1", [key])?;
        Ok(())
    }

    /// Values a milestone-1 store still holds in plaintext; empty once migrated.
    pub fn plaintext_env(&self) -> Result<Vec<(String, String)>> {
        let conn = self.conn();
        let mut stmt = conn.prepare("SELECT key, value FROM env_vars WHERE value != '' ORDER BY key")?;
        let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Blanks the plaintext values of `keys` and rebuilds the database file, so the old
    /// values survive neither in freed pages nor in the write-ahead log.
    pub fn blank_env_values(&self, keys: &[String], storage: &str) -> Result<()> {
        let conn = self.conn();
        conn.pragma_update(None, "secure_delete", "ON")?;
        conn.pragma_update(None, "temp_store", "MEMORY")?;
        for key in keys {
            conn.execute("UPDATE env_vars SET value = '', storage = ?2 WHERE key = ?1", params![key, storage])?;
        }
        conn.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()))?;
        conn.execute_batch("VACUUM")?;
        conn.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()))?;
        Ok(())
    }

    /// Stores the declaration with its signature (see `integrity`).
    pub fn set_env_keys(&self, experiment_id: &str, keys: &[String], signature: &str) -> Result<Option<Experiment>> {
        self.conn().execute(
            "UPDATE experiments SET env_keys = ?2, env_keys_sig = ?3, updated_at = ?4 WHERE id = ?1",
            params![experiment_id, serde_json::to_string(keys)?, signature, now_ms()],
        )?;
        self.get_experiment(experiment_id)
    }

    /// Milestone-1 runs received every variable. Existing experiments (not MROS's own
    /// demo jobs) are the ones that will keep exactly the variables that existed.
    pub fn legacy_experiment_ids(&self) -> Result<Vec<String>> {
        let conn = self.conn();
        let mut stmt = conn.prepare("SELECT id FROM experiments WHERE env_keys = '[]' AND kind != 'harness2-demo' ORDER BY created_at")?;
        let rows = stmt.query_map([], |r| r.get(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    // ---- approvals: what the user allowed to cost money, and how much
    #[allow(clippy::too_many_arguments)]
    pub fn insert_approval(&self, kind: &str, title: &str, detail: &str, subject: &serde_json::Value, subject_sha256: &str, estimate: &serde_json::Value, estimate_usd: f64, max_usd: f64, requested_by: &str, ttl_ms: i64) -> Result<Approval> {
        let now = now_ms();
        let id = new_id("appr");
        self.conn().execute(
            "INSERT INTO approvals (id, kind, title, detail, subject, subject_sha256, estimate, estimate_usd, max_usd, status, requested_by, created_at, expires_at) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, 'pending', ?10, ?11, ?12)",
            params![id, kind, title, detail, subject.to_string(), subject_sha256, estimate.to_string(), estimate_usd, max_usd, requested_by, now, now + ttl_ms],
        )?;
        self.record_event("approval-requested", "mros", &EventIds::approval(&id), &json!({ "kind": kind, "title": title, "maxUsd": max_usd }), None, None)?;
        self.get_approval(&id)?.context("approval vanished after insert")
    }

    pub fn get_approval(&self, id: &str) -> Result<Option<Approval>> {
        let conn = self.conn();
        Ok(conn.query_row(&format!("{APPROVAL_SELECT} WHERE a.id = ?1"), [id], approval_from_row).optional()?)
    }

    pub fn list_approvals(&self, limit: i64) -> Result<Vec<Approval>> {
        self.expire_approvals()?;
        let conn = self.conn();
        let mut stmt = conn.prepare(&format!("{APPROVAL_SELECT} ORDER BY a.created_at DESC LIMIT ?1"))?;
        let rows = stmt.query_map([limit], approval_from_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Pending approvals past their expiry can no longer be approved.
    pub fn expire_approvals(&self) -> Result<usize> {
        Ok(self.conn().execute("UPDATE approvals SET status = 'expired' WHERE status = 'pending' AND expires_at <= ?1", [now_ms()])?)
    }

    /// pending → approved (with its signature) or denied, once; `None` if it was not
    /// pending (or had expired).
    pub fn decide_approval(&self, id: &str, approve: bool, signature: Option<&str>) -> Result<Option<Approval>> {
        self.expire_approvals()?;
        let changed = self.conn().execute(
            "UPDATE approvals SET status = ?2, decided_at = ?3, signature = ?4 WHERE id = ?1 AND status = 'pending'",
            params![id, if approve { "approved" } else { "denied" }, now_ms(), signature],
        )?;
        if changed == 0 {
            return Ok(None);
        }
        self.record_event(if approve { "approval-approved" } else { "approval-denied" }, "mros", &EventIds::approval(id), &json!({}), None, None)?;
        self.get_approval(id)
    }

    /// A pending approval, recorded inside a caller's transaction (R2.4: a research plan's choice
    /// card commits with the plan step that asks it, so a crash between them can't ask twice).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn insert_approval_in(conn: &Connection, kind: &str, title: &str, detail: &str, subject: &serde_json::Value, subject_sha256: &str, estimate: &serde_json::Value, estimate_usd: f64, max_usd: f64, requested_by: &str, ttl_ms: i64) -> Result<Approval> {
        let now = now_ms();
        let id = new_id("appr");
        conn.execute(
            "INSERT INTO approvals (id, kind, title, detail, subject, subject_sha256, estimate, estimate_usd, max_usd, status, requested_by, created_at, expires_at) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, 'pending', ?10, ?11, ?12)",
            params![id, kind, title, detail, subject.to_string(), subject_sha256, estimate.to_string(), estimate_usd, max_usd, requested_by, now, now + ttl_ms],
        )?;
        insert_event(conn, "approval-requested", "mros", &EventIds::approval(&id), &json!({ "kind": kind, "title": title, "maxUsd": max_usd }), None, None)?;
        Self::approval_in(conn, &id)?.context("approval vanished after insert")
    }

    /// pending → approved (with its signature) or denied, once, inside a caller's transaction
    /// (R2.4: your choice of question, recorded with the step it decides). `None` if it was not
    /// pending, or had expired.
    pub(crate) fn decide_approval_in(conn: &Connection, id: &str, approve: bool, signature: Option<&str>) -> Result<Option<Approval>> {
        let now = now_ms();
        conn.execute("UPDATE approvals SET status = 'expired' WHERE id = ?1 AND status = 'pending' AND expires_at <= ?2", params![id, now])?;
        let changed = conn.execute(
            "UPDATE approvals SET status = ?2, decided_at = ?3, signature = ?4 WHERE id = ?1 AND status = 'pending'",
            params![id, if approve { "approved" } else { "denied" }, now, signature],
        )?;
        if changed == 0 {
            return Ok(None);
        }
        insert_event(conn, if approve { "approval-approved" } else { "approval-denied" }, "mros", &EventIds::approval(id), &json!({}), None, None)?;
        Self::approval_in(conn, id)
    }

    /// An approval, read inside a caller's transaction.
    pub(crate) fn approval_in(conn: &Connection, id: &str) -> Result<Option<Approval>> {
        Ok(conn.query_row(&format!("{APPROVAL_SELECT} WHERE a.id = ?1"), [id], approval_from_row).optional()?)
    }

    /// A pending approval a newer one replaced lapses, as an expired one does, so it can't be
    /// approved (R2.4: a choice card whose candidates changed). False if it wasn't pending.
    pub(crate) fn lapse_approval_in(conn: &Connection, id: &str, why: &str) -> Result<bool> {
        let changed = conn.execute("UPDATE approvals SET status = 'expired' WHERE id = ?1 AND status = 'pending'", [id])?;
        if changed == 1 {
            insert_event(conn, "approval-lapsed", "mros", &EventIds::approval(id), &json!({ "reason": why }), None, None)?;
        }
        Ok(changed == 1)
    }

    /// The same change as `consume_approval`, inside a caller's transaction, so that using an
    /// approval and the action it allows are recorded together (the engine's mandates).
    pub(crate) fn consume_approval_in(conn: &Connection, id: &str, kind: &str, subject_sha256: &str) -> Result<()> {
        let changed = conn.execute(
            "UPDATE approvals SET status = 'consumed', consumed_at = ?4 WHERE id = ?1 AND status = 'approved' AND kind = ?2 AND subject_sha256 = ?3",
            params![id, kind, subject_sha256, now_ms()],
        )?;
        if changed != 1 {
            anyhow::bail!("approval {id} is not approved for this action");
        }
        insert_event(conn, "approval-consumed", "mros", &EventIds::approval(id), &json!({ "kind": kind }), None, None)?;
        Ok(())
    }

    /// approved → consumed, once, and only for the same kind and exactly the same subject.
    pub fn consume_approval(&self, id: &str, kind: &str, subject_sha256: &str) -> Result<Approval> {
        let changed = self.conn().execute(
            "UPDATE approvals SET status = 'consumed', consumed_at = ?4 WHERE id = ?1 AND status = 'approved' AND kind = ?2 AND subject_sha256 = ?3",
            params![id, kind, subject_sha256, now_ms()],
        )?;
        let approval = self.get_approval(id)?.with_context(|| format!("approval {id} not found"))?;
        if changed == 1 {
            self.record_event("approval-consumed", "mros", &EventIds::approval(id), &json!({ "kind": kind }), None, None)?;
            return Ok(approval);
        }
        if approval.kind != kind || approval.subject_sha256 != subject_sha256 {
            anyhow::bail!("approval {id} was given for a different action; request a new one");
        }
        anyhow::bail!("approval {id} is {}, not approved", approval.status)
    }

    /// Stops spending under an approval at once: the gateway refuses its grants from now on.
    pub fn revoke_approval(&self, id: &str) -> Result<Option<Approval>> {
        let changed = self.conn().execute(
            "UPDATE approvals SET status = 'revoked', decided_at = COALESCE(decided_at, ?2) WHERE id = ?1 AND status IN ('pending', 'approved', 'consumed')",
            params![id, now_ms()],
        )?;
        if changed == 0 {
            return Ok(None);
        }
        self.record_event("approval-revoked", "mros", &EventIds::approval(id), &json!({}), None, None)?;
        self.get_approval(id)
    }

    // ---- grants: a record of the per-job, per-role tokens (the gateway's live set is in memory)
    #[allow(clippy::too_many_arguments)]
    pub fn insert_grant(&self, token_sha256: &str, approval_id: &str, run_id: Option<&str>, role: &str, provider: &str, models: &[String], max_output_tokens: i64, budget_usd: Option<f64>, ttl_ms: i64) -> Result<Grant> {
        let now = now_ms();
        let id = new_id("grant");
        self.conn().execute(
            "INSERT INTO grants (id, token_sha256, approval_id, run_id, role, provider, models, max_output_tokens, budget_usd, created_at, expires_at) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            params![id, token_sha256, approval_id, run_id, role, provider, serde_json::to_string(models)?, max_output_tokens, budget_usd, now, now + ttl_ms],
        )?;
        let conn = self.conn();
        Ok(conn.query_row("SELECT * FROM grants WHERE id = ?1", [&id], grant_from_row)?)
    }

    pub fn revoke_grants_for_run(&self, run_id: &str) -> Result<usize> {
        Ok(self.conn().execute("UPDATE grants SET revoked_at = ?2 WHERE run_id = ?1 AND revoked_at IS NULL", params![run_id, now_ms()])?)
    }

    pub fn revoke_grants_for_approval(&self, approval_id: &str) -> Result<usize> {
        Ok(self.conn().execute("UPDATE grants SET revoked_at = ?2 WHERE approval_id = ?1 AND revoked_at IS NULL", params![approval_id, now_ms()])?)
    }

    // ---- the model-call ledger
    pub fn approval_spend(&self, approval_id: &str) -> Result<f64> {
        Ok(self.conn().query_row(SPEND, [approval_id], |r| r.get(0))?)
    }

    /// Checks the ceiling (and the role's share of it, if it has one) and records the call
    /// as in flight in one transaction, so two concurrent calls can never both fit into the
    /// same remaining budget. `floor` is the highest spend this process has seen, so
    /// deleting ledger rows frees nothing. `held` is what a mandate holds back for roles of its
    /// own: its rubric judge (`judge`, R1.1c) and its claim judge (`verifier`, R2.5). A held
    /// role's calls fit within its share, and every other role's within what is left, each
    /// counted apart, so none can spend another's.
    pub fn begin_call(&self, c: &CallStart, max_usd: f64, floor: f64, role_budget: Option<f64>, held: &[(&str, f64)]) -> Result<Reservation> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        let spent: f64 = tx.query_row(SPEND, [c.approval_id], |r| r.get::<_, f64>(0))?.max(floor);
        if spent + c.reserved_usd > max_usd + 1e-9 {
            return Ok(Reservation::OverBudget { spent, max: max_usd });
        }
        if !held.is_empty() {
            // Held roles are MROS's own names, never input: plain words only.
            anyhow::ensure!(held.iter().all(|(r, _)| !r.is_empty() && r.chars().all(|ch| ch.is_ascii_lowercase() || ch == '-')), "a held share's role is a plain word");
            let (part, cap): (f64, f64) = match held.iter().find(|(r, _)| *r == c.role) {
                Some((role, share)) => (tx.query_row(&format!("{SPEND} AND role = '{role}'"), [c.approval_id], |r| r.get(0))?, *share),
                None => {
                    let roles = held.iter().map(|(r, _)| format!("'{r}'")).collect::<Vec<_>>().join(", ");
                    let rest = (max_usd - held.iter().map(|(_, s)| s).sum::<f64>()).max(0.0);
                    (tx.query_row(&format!("{SPEND} AND role NOT IN ({roles})"), [c.approval_id], |r| r.get(0))?, rest)
                }
            };
            if part + c.reserved_usd > cap + 1e-9 {
                return Ok(Reservation::OverBudget { spent: part, max: cap });
            }
        }
        if let Some(budget) = role_budget {
            let role_spent: f64 = tx.query_row(&SPEND.replace("approval_id = ?1", "grant_id = ?1"), [c.grant_id], |r| r.get(0))?;
            if role_spent + c.reserved_usd > budget + 1e-9 {
                return Ok(Reservation::OverBudget { spent: role_spent, max: budget });
            }
        }
        let prior: i64 = tx.query_row(
            "SELECT COUNT(*) FROM model_calls WHERE approval_id = ?1 AND request_sha256 = ?2",
            params![c.approval_id, c.request_sha256],
            |r| r.get(0),
        )?;
        let id = new_id("call");
        tx.execute(
            "INSERT INTO model_calls (id, approval_id, grant_id, run_id, role, provider, model, endpoint, stream, status, reserved_usd, request_sha256, attempt, started_at) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, 'in_flight', ?10, ?11, ?12, ?13)",
            params![id, c.approval_id, c.grant_id, c.run_id, c.role, c.provider, c.model, c.endpoint, c.stream as i64, c.reserved_usd, c.request_sha256, prior + 1, now_ms()],
        )?;
        tx.commit()?;
        Ok(Reservation::Granted { call_id: id })
    }

    /// A call refused before it was sent (over budget, model not allowed, unsupported
    /// parameter): recorded at zero cost so failures are never invisible.
    pub fn record_rejected_call(&self, c: &CallStart, error_type: &str, message: &str) -> Result<()> {
        let now = now_ms();
        self.conn().execute(
            "INSERT INTO model_calls (id, approval_id, grant_id, run_id, role, provider, model, endpoint, stream, status, error_type, error_message, reserved_usd, estimated_usd, request_sha256, attempt, started_at, finished_at, latency_ms) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, 'rejected', ?10, ?11, 0, 0, ?12, 0, ?13, ?13, 0)",
            params![new_id("call"), c.approval_id, c.grant_id, c.run_id, c.role, c.provider, c.model, c.endpoint, c.stream as i64, error_type, message, c.request_sha256, now],
        )?;
        Ok(())
    }

    /// in_flight → final, once.
    pub fn finish_call(&self, id: &str, e: &CallEnd) -> Result<()> {
        let now = now_ms();
        self.conn().execute(
            "UPDATE model_calls SET status = ?2, http_status = ?3, error_type = ?4, error_message = ?5, prompt_tokens = ?6, cached_tokens = ?7, \
             completion_tokens = ?8, reasoning_tokens = ?9, estimated_usd = ?10, actual_usd = ?11, usage_reported = ?12, upstream_id = ?13, \
             finished_at = ?14, latency_ms = ?14 - started_at WHERE id = ?1 AND status = 'in_flight'",
            params![id, e.status, e.http_status, e.error_type, e.error_message, e.prompt_tokens, e.cached_tokens, e.completion_tokens, e.reasoning_tokens,
                    e.estimated_usd, e.actual_usd, e.usage_reported as i64, e.upstream_id, now],
        )?;
        Ok(())
    }

    /// Calls a crashed MROS left in flight: their cost is unknown, so they are charged
    /// at their full reservation, never at zero.
    pub fn interrupt_in_flight_calls(&self) -> Result<usize> {
        Ok(self.conn().execute(
            "UPDATE model_calls SET status = 'incomplete', estimated_usd = reserved_usd, error_type = 'mros_restarted', \
             error_message = 'MROS stopped while the call was in flight; charged at its reservation', finished_at = ?1 WHERE status = 'in_flight'",
            [now_ms()],
        )?)
    }

    pub fn list_calls(&self, approval_id: Option<&str>, limit: i64) -> Result<Vec<ModelCall>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(
            "SELECT * FROM model_calls WHERE (?1 IS NULL OR approval_id = ?1) ORDER BY started_at DESC, rowid DESC LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![approval_id, limit], call_from_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// One run's ledger, per role and model: what the measured rollout reports.
    pub fn usage_for_run(&self, run_id: &str) -> Result<Vec<serde_json::Value>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(
            "SELECT role, provider, model, COUNT(*), \
               SUM(CASE WHEN status IN ('upstream_error', 'failed', 'incomplete', 'rejected') THEN 1 ELSE 0 END), \
               SUM(CASE WHEN attempt > 1 THEN 1 ELSE 0 END), \
               COALESCE(SUM(prompt_tokens), 0), COALESCE(SUM(cached_tokens), 0), COALESCE(SUM(completion_tokens), 0), COALESCE(SUM(reasoning_tokens), 0), \
               COALESCE(SUM(CASE WHEN status = 'in_flight' THEN reserved_usd ELSE COALESCE(estimated_usd, reserved_usd) END), 0), \
               SUM(CASE WHEN usage_reported = 0 AND status != 'rejected' THEN 1 ELSE 0 END), MIN(started_at), MAX(finished_at) \
             FROM model_calls WHERE run_id = ?1 GROUP BY role, provider, model ORDER BY role",
        )?;
        let rows = stmt.query_map([run_id], |r| {
            Ok(serde_json::json!({
                "role": r.get::<_, String>(0)?, "provider": r.get::<_, String>(1)?, "model": r.get::<_, String>(2)?,
                "calls": r.get::<_, i64>(3)?, "failures": r.get::<_, i64>(4)?, "retries": r.get::<_, i64>(5)?,
                "promptTokens": r.get::<_, i64>(6)?, "cachedTokens": r.get::<_, i64>(7)?,
                "completionTokens": r.get::<_, i64>(8)?, "reasoningTokens": r.get::<_, i64>(9)?,
                "estimatedUsd": r.get::<_, f64>(10)?, "withoutUsage": r.get::<_, i64>(11)?,
                "firstCallAt": r.get::<_, Option<i64>>(12)?, "lastCallAt": r.get::<_, Option<i64>>(13)?,
            }))
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Totals per provider and model across the whole ledger.
    pub fn usage_totals(&self) -> Result<Vec<serde_json::Value>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(
            "SELECT provider, model, COUNT(*), \
               SUM(CASE WHEN status IN ('upstream_error', 'failed', 'incomplete', 'rejected') THEN 1 ELSE 0 END), \
               SUM(CASE WHEN attempt > 1 THEN 1 ELSE 0 END), \
               COALESCE(SUM(prompt_tokens), 0), COALESCE(SUM(cached_tokens), 0), COALESCE(SUM(completion_tokens), 0), COALESCE(SUM(reasoning_tokens), 0), \
               COALESCE(SUM(CASE WHEN status = 'in_flight' THEN reserved_usd ELSE COALESCE(estimated_usd, reserved_usd) END), 0), \
               SUM(actual_usd), SUM(CASE WHEN usage_reported = 0 AND status NOT IN ('rejected') THEN 1 ELSE 0 END), MAX(started_at) \
             FROM model_calls GROUP BY provider, model ORDER BY provider, model",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(serde_json::json!({
                "provider": r.get::<_, String>(0)?, "model": r.get::<_, String>(1)?,
                "calls": r.get::<_, i64>(2)?, "failures": r.get::<_, i64>(3)?, "retries": r.get::<_, i64>(4)?,
                "promptTokens": r.get::<_, i64>(5)?, "cachedTokens": r.get::<_, i64>(6)?,
                "completionTokens": r.get::<_, i64>(7)?, "reasoningTokens": r.get::<_, i64>(8)?,
                "estimatedUsd": r.get::<_, f64>(9)?, "actualUsd": r.get::<_, Option<f64>>(10)?,
                "withoutUsage": r.get::<_, i64>(11)?, "lastCallAt": r.get::<_, Option<i64>>(12)?,
            }))
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    // ---- settings and UI state
    pub fn get_setting(&self, key: &str) -> Result<Option<serde_json::Value>> {
        let conn = self.conn();
        let value: Option<String> = conn.query_row("SELECT value FROM settings WHERE key = ?1", [key], |r| r.get(0)).optional()?;
        Ok(value.and_then(|v| serde_json::from_str(&v).ok()))
    }

    pub fn set_setting(&self, key: &str, value: &serde_json::Value) -> Result<()> {
        self.conn().execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value.to_string()],
        )?;
        Ok(())
    }

    pub fn get_project_ui_state(&self, project_id: &str) -> Result<Option<serde_json::Value>> {
        let conn = self.conn();
        let value: Option<String> = conn
            .query_row("SELECT state FROM project_ui_state WHERE project_id = ?1", [project_id], |r| r.get(0))
            .optional()?;
        Ok(value.and_then(|v| serde_json::from_str(&v).ok()))
    }

    pub fn set_project_ui_state(&self, project_id: &str, state: &serde_json::Value) -> Result<()> {
        self.conn().execute(
            "INSERT INTO project_ui_state (project_id, state, updated_at) VALUES (?1, ?2, ?3) ON CONFLICT(project_id) DO UPDATE SET state = excluded.state, updated_at = excluded.updated_at",
            params![project_id, state.to_string(), now_ms()],
        )?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_store() -> (tempfile::TempDir, Store) {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("t.db")).unwrap();
        (dir, store)
    }

    /// I1.1b: every event's place in the log is its `seq`, in the order written. Paged by it, the
    /// log never skips or repeats an event, at any page size, though a transaction's events share
    /// their millisecond, and a cursor taken before a `VACUUM` still holds after it.
    #[test]
    fn paging_never_skips_or_repeats_events_and_survives_a_vacuum() {
        let (_dir, store) = temp_store();
        store.record_event("e", "mros", &EventIds::run("r"), &json!({ "n": 0 }), Some(10), None).unwrap();
        store.write(|tx| {
            for n in 1..=7 {
                insert_event(tx, "e", "mros", &EventIds::run("r"), &json!({ "n": n }), Some(20), None)?;
            }
            Ok(())
        })
        .unwrap();
        store.record_event("e", "mros", &EventIds::run("r"), &json!({ "n": 8 }), Some(30), None).unwrap();
        let all = store.find_events(&EventFilter { run_id: Some("r"), limit: 100, ..Default::default() }).unwrap();
        let ids = |v: &[serde_json::Value]| v.iter().map(|e| e["id"].as_str().unwrap().to_string()).collect::<Vec<_>>();
        let n: Vec<i64> = all.iter().map(|e| e["payload"]["n"].as_i64().unwrap()).collect();
        assert_eq!(n, vec![8, 7, 6, 5, 4, 3, 2, 1, 0], "newest first, in the order written");
        let page_all = |size: i64| -> Vec<String> {
            let (mut seen, mut cursor) = (vec![], None);
            // Bounded: a cursor that repeats an event must fail here, never loop.
            for _ in 0..20 {
                let batch = store.find_events(&EventFilter { run_id: Some("r"), before_seq: cursor, limit: size, ..Default::default() }).unwrap();
                if batch.is_empty() {
                    return seen;
                }
                cursor = batch.last().unwrap()["seq"].as_i64();
                seen.extend(ids(&batch));
            }
            panic!("paging didn't end: its cursor repeats events ({} seen)", seen.len());
        };
        for size in 1..=9 {
            assert_eq!(page_all(size), ids(&all), "page size {size}");
        }
        // Oldest first after a cursor: what a reconnecting view catches up on.
        let after: Vec<i64> = store.find_events(&EventFilter { run_id: Some("r"), after_seq: all[5]["seq"].as_i64(), limit: 100, ..Default::default() }).unwrap().iter().map(|e| e["payload"]["n"].as_i64().unwrap()).collect();
        assert_eq!(after, vec![4, 5, 6, 7, 8]);
        // A cursor taken before a VACUUM still holds after it. I1.11 (I1-E1): the VACUUM follows
        // the deletion of 50 rows that exist. (This SQLite keeps rowids through a VACUUM, so the
        // check shows the seq cursor holds, not that a rowid cursor would fail; seq's reason is the
        // events a transaction writes in one millisecond, which an (at, id) cursor can't order.)
        let first = store.find_events(&EventFilter { run_id: Some("r"), limit: 4, ..Default::default() }).unwrap();
        store
            .write(|tx| {
                for n in 0..50 {
                    insert_event(tx, "other", "mros", &EventIds::run("o"), &json!({ "n": n }), Some(5), None)?;
                }
                Ok(())
            })
            .unwrap();
        let deleted = store.write(|tx| Ok(tx.execute("DELETE FROM events WHERE run_id = 'o'", [])?)).unwrap();
        assert_eq!(deleted, 50, "rows that existed were deleted");
        store.conn().execute_batch("VACUUM").unwrap();
        let rest = store.find_events(&EventFilter { run_id: Some("r"), before_seq: first.last().unwrap()["seq"].as_i64(), limit: 100, ..Default::default() }).unwrap();
        assert_eq!([ids(&first), ids(&rest)].concat(), ids(&all));
    }

    /// I1.11 (I1-E1): a log of 2,500 events, most written 500 to a transaction (each transaction's
    /// events sharing their millisecond), paged at sizes from 1 to 2,000: never an event skipped or
    /// repeated.
    #[test]
    fn a_large_log_pages_whole_at_every_size() {
        let (_dir, store) = temp_store();
        store.write(|tx| {
            for batch in 0..5 {
                for n in 0..500 {
                    insert_event(tx, "e", "mros", &EventIds::run("r"), &json!({ "n": batch * 500 + n }), Some(1_000 + batch), None)?;
                }
            }
            Ok(())
        })
        .unwrap();
        let all: Vec<String> = store.find_events(&EventFilter { run_id: Some("r"), limit: 5_000, ..Default::default() }).unwrap().iter().map(|e| e["id"].as_str().unwrap().to_string()).collect();
        assert_eq!(all.len(), 2_500);
        for size in [1, 2, 3, 7, 64, 499, 500, 501, 1_999, 2_000] {
            let (mut seen, mut cursor) = (vec![], None);
            for _ in 0..(2_500 / size + 2) {
                let batch = store.find_events(&EventFilter { run_id: Some("r"), before_seq: cursor, limit: size, ..Default::default() }).unwrap();
                let Some(last) = batch.last() else { break };
                cursor = last["seq"].as_i64();
                seen.extend(batch.iter().map(|e| e["id"].as_str().unwrap().to_string()));
            }
            assert_eq!(seen, all, "page size {size}");
        }
    }

    /// I1.1b: each filter returns exactly its events, and each uses its index (SQLite's own query
    /// plan says so). An objective's filter takes its tickets' events and those correlated to it.
    #[test]
    fn each_event_filter_returns_exactly_its_events_and_uses_an_index() {
        let (_dir, store) = temp_store();
        store.conn().execute_batch("INSERT INTO tickets (id, root_id, depth, title, objective, priority, mandate_id, runtime, proposed_by, created_at, signature) VALUES ('tk_c', 'tk_root', 1, 't', 'o', 0, 'md', 'script', 'mros', 0, 'x')").unwrap();
        let ev = |ids: EventIds, source: &str| store.record_event("e", source, &ids, &json!({}), None, None).unwrap();
        let a = ev(EventIds { project_id: Some("p1".into()), experiment_id: Some("x1".into()), ..Default::default() }, "mros");
        let b = ev(EventIds { approval_id: Some("ap1".into()), ..Default::default() }, "you");
        let c = ev(EventIds { ticket_id: Some("tk_c".into()), ..Default::default() }, "agent");
        let d = ev(EventIds { correlation_id: Some("tk_root".into()), ..Default::default() }, "mros");
        let found = |f: EventFilter| -> Vec<String> {
            let mut v: Vec<String> = store.find_events(&EventFilter { limit: 100, ..f }).unwrap().iter().map(|e| e["id"].as_str().unwrap().to_string()).collect();
            v.sort();
            v
        };
        let sorted = |mut v: Vec<String>| { v.sort(); v };
        assert_eq!(found(EventFilter { source: Some("you"), ..Default::default() }), vec![b.clone()]);
        assert_eq!(found(EventFilter { project_id: Some("p1"), ..Default::default() }), vec![a.clone()]);
        assert_eq!(found(EventFilter { experiment_id: Some("x1"), ..Default::default() }), vec![a.clone()]);
        assert_eq!(found(EventFilter { approval_id: Some("ap1"), ..Default::default() }), vec![b.clone()]);
        assert_eq!(found(EventFilter { objective: Some("tk_root"), ..Default::default() }), sorted(vec![c.clone(), d.clone()]));
        assert_eq!(found(EventFilter { source: Some("agent"), objective: Some("tk_root"), ..Default::default() }), vec![c.clone()]);
        // I1.4: any of several kinds; by when it happened.
        let k1 = store.record_event("first", "mros", &EventIds::default(), &json!({}), Some(1_000), None).unwrap();
        let k2 = store.record_event("second", "mros", &EventIds::default(), &json!({}), Some(2_000), None).unwrap();
        store.record_event("third", "mros", &EventIds::default(), &json!({}), Some(3_000), None).unwrap();
        assert_eq!(found(EventFilter { kinds: vec!["first".into(), "second".into()], ..Default::default() }), sorted(vec![k1.clone(), k2.clone()]));
        assert_eq!(found(EventFilter { kinds: vec!["first".into(), "second".into(), "third".into()], since: Some(1_500), until: Some(3_000), ..Default::default() }), vec![k2.clone()]);
        let conn = store.conn();
        for (f, index) in [
            (EventFilter { source: Some("you"), limit: 10, ..Default::default() }, "events_source_seq"),
            (EventFilter { project_id: Some("p1"), limit: 10, ..Default::default() }, "events_project_seq"),
            (EventFilter { approval_id: Some("ap1"), limit: 10, ..Default::default() }, "events_approval_seq"),
            (EventFilter { ticket_id: Some("tk_c"), before_seq: Some(9), limit: 10, ..Default::default() }, "events_ticket_seq"),
            (EventFilter { limit: 10, ..Default::default() }, "events_seq"),
            // I1.11 (I1-E2): the experiment's filter and the objective's (its correlation's index;
            // its tickets', by their root).
            (EventFilter { experiment_id: Some("x1"), limit: 10, ..Default::default() }, "events_experiment_seq"),
            (EventFilter { objective: Some("tk_root"), limit: 10, ..Default::default() }, "events_correlation"),
            (EventFilter { objective: Some("tk_root"), limit: 10, ..Default::default() }, "events_ticket"),
        ] {
            let (sql, args) = Store::events_query(&f);
            let mut st = conn.prepare(&format!("EXPLAIN QUERY PLAN {sql}")).unwrap();
            let plan: Vec<String> = st.query_map(rusqlite::params_from_iter(args.iter()), |r| r.get::<_, String>(3)).unwrap().map(|x| x.unwrap()).collect();
            assert!(plan.iter().any(|line| line.contains(index)), "{index}: {plan:?}");
        }
    }

    /// I1.1b: a store from before `seq` gets it when opened: numbered in the order its events were
    /// listed (their time, then the order written), after any already numbered.
    #[test]
    fn an_older_store_numbers_its_events_in_order_when_opened() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("t.db");
        let store = Store::open(&path).unwrap();
        for (n, at) in [(0, 30), (1, 10), (2, 20), (3, 20)] {
            store.record_event("e", "mros", &EventIds::run("r"), &json!({ "n": n }), Some(at), None).unwrap();
        }
        store.conn().execute("UPDATE events SET seq = NULL", []).unwrap();
        drop(store);
        let store = Store::open(&path).unwrap();
        let n: Vec<i64> = store.find_events(&EventFilter { run_id: Some("r"), limit: 10, ..Default::default() }).unwrap().iter().map(|e| e["payload"]["n"].as_i64().unwrap()).collect();
        assert_eq!(n, vec![0, 3, 2, 1], "by time, then the order written, newest first");
        store.record_event("e", "mros", &EventIds::run("r"), &json!({ "n": 4 }), Some(5), None).unwrap();
        let newest = store.find_events(&EventFilter { run_id: Some("r"), limit: 1, ..Default::default() }).unwrap();
        assert_eq!(newest[0]["payload"]["n"], 4, "a new event comes last whatever its time says");
    }

    /// I1.1b: the fields documented but dropped before are kept: an array of names or numbers as
    /// its items joined (`credential-found`'s rules, `quality-recorded`'s categories, an
    /// extension's effects), and R3's fields. An object is still dropped.
    #[test]
    fn documented_fields_are_kept_and_arrays_joined() {
        let (_dir, store) = temp_store();
        let ids = EventIds::run("r");
        store.record_event("credential-found", "mros", &ids, &json!({ "where": "report", "rules": ["github-token", "aws-access-key"], "count": 2 }), None, None).unwrap();
        store.record_event("quality-recorded", "mros", &ids, &json!({ "record": "qr_1", "held": 3, "categories": ["overstated", "mislabelled"] }), None, None).unwrap();
        store.record_event("mandate-extended", "you", &ids, &json!({ "addEffects": ["literature:openalex"], "literatureQueries": 400 }), None, None).unwrap();
        store.record_event("sweep-requested", "agent", &ids, &json!({ "experiment": "x", "commit": "c", "shards": 4, "phase": "pilot", "ceilingUsd": 0.5 }), None, None).unwrap();
        store.record_event("sweep-results", "mros", &ids, &json!({ "run": "r", "rows": 10, "censored": 2, "refused": 0, "duplicates": 0, "written": 12 }), None, None).unwrap();
        store.record_event("r2-rechecked", "mros", &ids, &json!({ "design": "rr_d", "holds": false, "failing": 12, "problems": ["a", "b"], "failingClaims": [ { "claim": "rr_1" } ] }), None, None).unwrap();
        store.record_event("objective-continued", "you", &ids, &json!({ "continuation": "mc_1", "plan": "mros-research-r3/1", "project": "r3-x" }), None, None).unwrap();
        store.record_event("obstacle-injection-approved", "mros", &ids, &json!({ "run": "r", "card": "appr_1" }), None, None).unwrap();
        let of = |kind: &str| store.find_events(&EventFilter { kind: Some(kind), limit: 1, ..Default::default() }).unwrap()[0]["payload"].clone();
        assert_eq!(of("credential-found"), json!({ "where": "report", "rules": "github-token, aws-access-key", "count": 2 }));
        assert_eq!(of("quality-recorded")["categories"], "overstated, mislabelled");
        assert_eq!(of("mandate-extended"), json!({ "addEffects": "literature:openalex", "literatureQueries": 400 }));
        assert_eq!(of("sweep-requested"), json!({ "experiment": "x", "commit": "c", "shards": 4, "phase": "pilot", "ceilingUsd": 0.5 }));
        assert_eq!(of("sweep-results"), json!({ "run": "r", "rows": 10, "censored": 2, "refused": 0, "duplicates": 0, "written": 12 }));
        assert_eq!(of("r2-rechecked"), json!({ "design": "rr_d", "holds": false, "failing": 12, "problems": "a, b", "droppedFields": 1 }), "the claims' objects still dropped, and counted (I1.4)");
        assert_eq!(of("objective-continued"), json!({ "continuation": "mc_1", "plan": "mros-research-r3/1", "project": "r3-x" }));
        assert_eq!(of("obstacle-injection-approved"), json!({ "run": "r", "card": "appr_1" }));
        // I1.11 (I1-E5): the kinds no other test records, `why` among their fields.
        store.record_event("research-plan-continued", "mros", &ids, &json!({ "continuation": "mc_1", "plan": "mros-research-r3/1" }), None, None).unwrap();
        store.record_event("sweep-started", "mros", &ids, &json!({ "run": "run_1" }), None, None).unwrap();
        store.record_event("sweep-not-started", "mros", &ids, &json!({ "why": "its card expired" }), None, None).unwrap();
        assert_eq!(of("research-plan-continued"), json!({ "continuation": "mc_1", "plan": "mros-research-r3/1" }));
        assert_eq!(of("sweep-started"), json!({ "run": "run_1" }));
        assert_eq!(of("sweep-not-started"), json!({ "why": "its card expired" }));
    }

    /// I1.0 and I1.1c: every event kind the code writes is documented in `docs/EVENT-SCHEMA.md`,
    /// whose facts table labels it. A kind added without its row fails here.
    #[test]
    fn every_event_kind_the_code_writes_is_documented() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let doc = std::fs::read_to_string(root.join("docs/EVENT-SCHEMA.md")).unwrap();
        let kinds = kinds_written();
        assert!(kinds.len() > 50, "the scan found the code's kinds: {kinds:?}");
        // I1.11 (I1-E4): each in the Kinds section itself, not anywhere in the file.
        let section = doc.split("\n## Kinds").nth(1).unwrap().split("\n## ").next().unwrap();
        let missing: Vec<&String> = kinds.iter().filter(|k| !section.contains(&format!("`{k}`"))).collect();
        assert!(missing.is_empty(), "kinds the code writes that docs/EVENT-SCHEMA.md's Kinds section doesn't document: {missing:?}");
        // And every field the code keeps in an event is documented.
        let fields: Vec<&&str> = EVENT_FIELDS.iter().filter(|f| !doc.contains(&format!("`{f}`"))).collect();
        assert!(fields.is_empty(), "fields the code keeps that docs/EVENT-SCHEMA.md doesn't document: {fields:?}");
    }

    /// I1.3: each entity a view shows is announced by kinds the code writes (EVENT-SCHEMA's
    /// Announcements table), so the doorbell rings when it changes.
    #[test]
    fn every_entity_a_view_shows_is_announced() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let doc = std::fs::read_to_string(root.join("docs/EVENT-SCHEMA.md")).unwrap();
        let section = doc.split("## Announcements (I1.3)").nth(1).unwrap().split("\n## ").next().unwrap();
        let written = kinds_written();
        let mut listed = vec![];
        for row in section.lines().filter(|l| l.starts_with("| ") && !l.starts_with("| What") && !l.starts_with("| ---")) {
            let announced = row.split(" | ").nth(1).unwrap_or_default();
            listed.extend(announced.split('`').skip(1).step_by(2).map(String::from));
        }
        assert!(listed.len() >= 15, "{listed:?}");
        // A kind written by an expression (`if approve { "approval-approved" } else { "approval-denied" }`,
        // `format!("harness-{}", kind)`) is found as its literal, or as its prefix's format.
        let source = source_text();
        let found = |k: &str| written.contains(k) || source.contains(&format!("\"{k}\"")) || k.split_once('-').is_some_and(|(p, rest)| source.contains(&format!("\"{p}-{{}}\"")) && source.contains(&format!("\"{rest}\"")));
        let missing: Vec<&String> = listed.iter().filter(|k| !found(k)).collect();
        assert!(missing.is_empty(), "announced by kinds the code never writes: {missing:?}");
    }

    /// All of `src/`'s Rust, concatenated.
    fn source_text() -> String {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let (mut dirs, mut out) = (vec![root.join("src")], String::new());
        while let Some(dir) = dirs.pop() {
            for entry in std::fs::read_dir(&dir).unwrap().flatten() {
                let path = entry.path();
                if path.is_dir() {
                    dirs.push(path);
                } else if path.extension().is_some_and(|x| x == "rs") {
                    out.push_str(&std::fs::read_to_string(&path).unwrap());
                }
            }
        }
        out
    }

    /// Every event kind the code writes: the first string literal of each `insert_event(`,
    /// `record_event(` and `literature_record(` call in `src/`.
    fn kinds_written() -> std::collections::BTreeSet<String> {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let mut dirs = vec![root.join("src")];
        let mut kinds = std::collections::BTreeSet::new();
        while let Some(dir) = dirs.pop() {
            for entry in std::fs::read_dir(&dir).unwrap().flatten() {
                let path = entry.path();
                if path.is_dir() {
                    dirs.push(path);
                    continue;
                }
                if path.extension().is_none_or(|x| x != "rs") {
                    continue;
                }
                let text = std::fs::read_to_string(&path).unwrap();
                for call in ["insert_event(", "record_event(", "literature_record("] {
                    for (i, _) in text.match_indices(call) {
                        // The call's kind: its first string literal, within the call's opening.
                        let opening = &text[i + call.len()..text.len().min(i + call.len() + 120)];
                        let opening = &opening[..opening.find(';').unwrap_or(opening.len())];
                        let Some(start) = opening.find('"') else { continue };
                        let Some(len) = opening[start + 1..].find('"') else { continue };
                        let kind = &opening[start + 1..start + 1 + len];
                        if kind.contains('-') && kind.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-') {
                            kinds.insert(kind.to_string());
                        }
                    }
                }
            }
        }
        kinds
    }

    #[test]
    fn events_keep_only_allowed_fields_and_record_approvals() {
        let (_dir, store) = temp_store();
        // I1.4: the fields dropped are counted, so the timeline can say so; none dropped, no count.
        store.record_event("counted", "mros", &EventIds::default(), &json!({ "status": "ok", "secretNote": "x", "other": 1 }), None, None).unwrap();
        store.record_event("whole", "mros", &EventIds::default(), &json!({ "status": "ok" }), None, None).unwrap();
        let of = |kind: &str| store.find_events(&EventFilter { kind: Some(kind), limit: 1, ..Default::default() }).unwrap()[0]["payload"].clone();
        assert_eq!(of("counted"), json!({ "status": "ok", "droppedFields": 2 }));
        assert_eq!(of("whole"), json!({ "status": "ok" }));
        let a = store.insert_approval("compat-test", "t", "d", &json!({}), "sha", &json!({}), 0.0, 0.01, "test", 60_000).unwrap();
        store.decide_approval(&a.id, true, Some("sig")).unwrap();
        let payload = json!({ "task": "a".repeat(400), "prompt": "words a model saw", "nested": { "exit": 1 }, "exit": 3 });
        store.record_event("rollout-ended", "job", &EventIds::run("run_1"), &payload, Some(5), None).unwrap();
        let events = store.list_events(Some("run_1"), None, None, None, 10).unwrap();
        assert_eq!(events[0]["payload"], json!({ "task": "a".repeat(300), "exit": 3, "droppedFields": 2 }), "only allowed scalar fields, cut to 300; the two dropped counted (I1.4)");
        assert_eq!((events[0]["at"].as_i64(), events[0]["source"].as_str()), (Some(5), Some("job")));
        let kinds: Vec<String> = store.list_events(None, None, None, None, 10).unwrap().iter().map(|e| e["kind"].as_str().unwrap().to_string()).collect();
        assert!(kinds.contains(&"approval-requested".into()) && kinds.contains(&"approval-approved".into()), "{kinds:?}");
    }

    #[test]
    fn migrated_env_values_leave_neither_the_database_nor_its_log() {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join("t.db");
        let secret = "fake-value-for-tests-a1b2c3d4e5f6";
        let store = Store::open(&db).unwrap();
        // A milestone-1 row: the value in plaintext.
        store.conn().execute("INSERT INTO env_vars (key, value, updated_at) VALUES ('HF_TOKEN', ?1, 1)", [secret]).unwrap();
        let bytes_now = || [db.clone(), dir.path().join("t.db-wal")].iter().filter_map(|p| std::fs::read(p).ok()).flatten().collect::<Vec<u8>>();
        assert!(bytes_now().windows(secret.len()).any(|w| w == secret.as_bytes()), "precondition: the plaintext is on disk");
        assert_eq!(store.plaintext_env().unwrap(), vec![("HF_TOKEN".to_string(), secret.to_string())]);
        store.blank_env_values(&["HF_TOKEN".to_string()], "keychain").unwrap();
        assert!(store.plaintext_env().unwrap().is_empty());
        assert!(!bytes_now().windows(secret.len()).any(|w| w == secret.as_bytes()), "the value survived on disk");
        let meta = store.list_env().unwrap();
        assert_eq!((meta[0].key.as_str(), meta[0].storage.as_str()), ("HF_TOKEN", "keychain"));
    }

    #[test]
    fn approvals_are_single_use_and_bound_to_their_subject() {
        let (_d, store) = temp_store();
        let a = store.insert_approval("compat-test", "t", "", &serde_json::json!({"x": 1}), "sha-x", &serde_json::json!({}), 0.01, 0.02, "test", 60_000).unwrap();
        assert_eq!(a.status, "pending");
        assert!(store.consume_approval(&a.id, "compat-test", "sha-x").is_err(), "pending cannot be used");
        assert_eq!(store.decide_approval(&a.id, true, Some("sig")).unwrap().unwrap().status, "approved");
        assert!(store.decide_approval(&a.id, false, None).unwrap().is_none(), "decided once");
        assert!(store.consume_approval(&a.id, "compat-test", "sha-other").is_err(), "other subject");
        assert!(store.consume_approval(&a.id, "modal-run", "sha-x").is_err(), "other kind");
        assert_eq!(store.consume_approval(&a.id, "compat-test", "sha-x").unwrap().status, "consumed");
        assert!(store.consume_approval(&a.id, "compat-test", "sha-x").is_err(), "single use");
        let expired = store.insert_approval("compat-test", "t", "", &serde_json::json!({}), "s", &serde_json::json!({}), 0.0, 0.0, "test", -1).unwrap();
        assert!(store.decide_approval(&expired.id, true, Some("sig")).unwrap().is_none(), "an expired approval cannot be approved");
    }

    #[test]
    fn the_ledger_enforces_the_ceiling_and_charges_unknown_calls_in_full() {
        let (_d, store) = temp_store();
        let start = |reserve: f64, sha: &'static str| CallStart {
            approval_id: "appr_1", grant_id: "g", run_id: None, role: "test", provider: "meta", model: "m",
            endpoint: "chat.completions", stream: false, reserved_usd: reserve, request_sha256: sha,
        };
        let first = match store.begin_call(&start(0.6, "a"), 1.0, 0.0, None, &[]).unwrap() { Reservation::Granted { call_id } => call_id, _ => panic!() };
        assert!(matches!(store.begin_call(&start(0.6, "b"), 1.0, 0.0, None, &[]).unwrap(), Reservation::OverBudget { .. }), "0.6 in flight + 0.6 > 1.0");
        store.finish_call(&first, &CallEnd { status: "ok".into(), estimated_usd: 0.1, usage_reported: true, ..Default::default() }).unwrap();
        assert!((store.approval_spend("appr_1").unwrap() - 0.1).abs() < 1e-9, "settled at its real cost");
        let retry = match store.begin_call(&start(0.6, "a"), 1.0, 0.0, None, &[]).unwrap() { Reservation::Granted { call_id } => call_id, _ => panic!() };
        assert_eq!(store.interrupt_in_flight_calls().unwrap(), 1);
        let calls = store.list_calls(Some("appr_1"), 10).unwrap();
        let interrupted = calls.iter().find(|c| c.id == retry).unwrap();
        assert_eq!((interrupted.status.as_str(), interrupted.estimated_usd), ("incomplete", Some(0.6)));
        assert_eq!(interrupted.attempt, 2, "the same body again is a retry");
        assert_eq!(calls.iter().find(|c| c.id == first).unwrap().attempt, 1);
        assert!((store.approval_spend("appr_1").unwrap() - 0.7).abs() < 1e-9);
        // A role's share binds below the approval's ceiling.
        assert!(matches!(store.begin_call(&start(0.3, "d"), 1.0, 0.0, Some(0.25), &[]).unwrap(), Reservation::OverBudget { .. }));
        // A floor of 0.9 (spend seen earlier) still binds after rows disappear.
        store.conn().execute("DELETE FROM model_calls", []).unwrap();
        assert!(matches!(store.begin_call(&start(0.2, "c"), 1.0, 0.9, None, &[]).unwrap(), Reservation::OverBudget { .. }));
    }

    /// R1.1c: a mandate's judge share is its judge's alone. Its agents stop short of it, and its
    /// judge's calls fit within it, each counted apart: neither spends the other's.
    #[test]
    fn a_judge_share_is_held_back_from_the_agents_and_caps_the_judge() {
        let (_d, store) = temp_store();
        let call = |role: &'static str, reserve: f64, sha: &'static str| CallStart {
            approval_id: "appr_j", grant_id: "g", run_id: None, role, provider: "meta", model: "m",
            endpoint: "chat.completions", stream: false, reserved_usd: reserve, request_sha256: sha,
        };
        let settle = |id: String, usd: f64| store.finish_call(&id, &CallEnd { status: "ok".into(), estimated_usd: usd, usage_reported: true, ..Default::default() }).unwrap();
        let granted = |r: Reservation| match r { Reservation::Granted { call_id } => call_id, other => panic!("{other:?}") };
        // $1.00 in all, $0.25 of it held back for the judge: the agents get $0.75.
        let a = granted(store.begin_call(&call("agent", 0.7, "a"), 1.0, 0.0, None, &[("judge", 0.25)]).unwrap());
        settle(a, 0.7);
        match store.begin_call(&call("agent", 0.1, "b"), 1.0, 0.0, None, &[("judge", 0.25)]).unwrap() {
            Reservation::OverBudget { spent, max } => assert_eq!((spent, max), (0.7, 0.75), "the agents' share, not the whole"),
            other => panic!("an agent reached the judge's share: {other:?}"),
        }
        // The judge still has its own.
        let j = granted(store.begin_call(&call("judge", 0.2, "c"), 1.0, 0.0, None, &[("judge", 0.25)]).unwrap());
        settle(j, 0.2);
        match store.begin_call(&call("judge", 0.1, "d"), 1.0, 0.0, None, &[("judge", 0.25)]).unwrap() {
            Reservation::OverBudget { spent, max } => assert_eq!((spent, max), (0.2, 0.25)),
            other => panic!("the judge passed its share: {other:?}"),
        }
        // Its spending never eats into the agents' share: an agent call that fits theirs fits.
        granted(store.begin_call(&call("agent", 0.05, "e"), 1.0, 0.0, None, &[("judge", 0.25)]).unwrap());
        // Without a share (any approval but a mandate with rubric items), nothing changes.
        assert!(matches!(store.begin_call(&call("agent", 0.05, "f"), 1.0, 0.0, None, &[]).unwrap(), Reservation::Granted { .. }));
    }

    #[test]
    fn a_claim_judges_share_is_held_apart_from_the_agents_and_the_rubric_judges() {
        let (_d, store) = temp_store();
        let call = |role: &'static str, reserve: f64, sha: &'static str| CallStart {
            approval_id: "appr_v", grant_id: "g", run_id: None, role, provider: "meta", model: "m",
            endpoint: "chat.completions", stream: false, reserved_usd: reserve, request_sha256: sha,
        };
        let settle = |id: String, usd: f64| store.finish_call(&id, &CallEnd { status: "ok".into(), estimated_usd: usd, usage_reported: true, ..Default::default() }).unwrap();
        let granted = |r: Reservation| match r { Reservation::Granted { call_id } => call_id, other => panic!("{other:?}") };
        // $1.00 in all: $0.20 for the rubric judge, $0.30 for the claim judge, $0.50 for the agents.
        let held = [("judge", 0.2), ("verifier", 0.3)];
        settle(granted(store.begin_call(&call("verifier", 0.25, "a"), 1.0, 0.0, None, &held).unwrap()), 0.25);
        match store.begin_call(&call("verifier", 0.1, "b"), 1.0, 0.0, None, &held).unwrap() {
            Reservation::OverBudget { spent, max } => assert_eq!((spent, max), (0.25, 0.3), "the claim judge's own share"),
            other => panic!("the claim judge passed its share: {other:?}"),
        }
        settle(granted(store.begin_call(&call("agent", 0.45, "c"), 1.0, 0.0, None, &held).unwrap()), 0.45);
        match store.begin_call(&call("agent", 0.1, "d"), 1.0, 0.0, None, &held).unwrap() {
            Reservation::OverBudget { spent, max } => assert!((spent, max) == (0.45, 0.5), "the agents' share is what both judges leave: {spent} {max}"),
            other => panic!("an agent reached a judge's share: {other:?}"),
        }
        // The rubric judge's share is untouched by either.
        granted(store.begin_call(&call("judge", 0.15, "e"), 1.0, 0.0, None, &held).unwrap());
    }

    #[test]
    fn experiment_status_derives_from_newest_run_and_survives_reopen() {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join("t.db");
        let exp_id;
        {
            let store = Store::open(&db).unwrap();
            let p = store.insert_project("p", "/tmp/p").unwrap();
            let e = store
                .insert_experiment(&p.id, None, "base", "Baseline", "baseline", "h", "echo hi", &serde_json::json!({}), Some(1), "local")
                .unwrap();
            assert_eq!(e.status, "idle");
            let r = store.insert_run("run_a", &e.id, "local", "echo hi", None, "/tmp/log", "/tmp/run_a", &serde_json::json!({})).unwrap();
            assert_eq!(r.status, "queued");
            assert!(store.mark_run_started(&r.id, 4242, Some("start")).unwrap());
            store.finish_run(&r.id, "done", Some(0), &serde_json::json!({"loss": 0.5}), None, Some("abc")).unwrap();
            exp_id = e.id;
        }
        let store = Store::open(&db).unwrap();
        let e = store.get_experiment(&exp_id).unwrap().unwrap();
        assert_eq!((e.status.as_str(), e.run_count, e.last_run_id.as_deref()), ("done", 1, Some("run_a")));
    }

    #[test]
    fn a_finished_run_is_never_rewritten() {
        let (_d, store) = temp_store();
        let p = store.insert_project("p", "/tmp/p").unwrap();
        let e = store.insert_experiment(&p.id, None, "s", "t", "experiment", "", "true", &serde_json::json!({}), None, "local").unwrap();
        let r = store.insert_run("run_b", &e.id, "local", "true", None, "/tmp/l", "/tmp/run_b", &serde_json::json!({"seed": 1})).unwrap();
        let first = store.finish_run(&r.id, "done", Some(0), &serde_json::json!({"x": 1.0}), None, Some("sha-1")).unwrap();
        assert!(first.is_some());
        assert!(store.finish_run(&r.id, "failed", Some(1), &serde_json::json!({}), Some("late"), Some("sha-2")).unwrap().is_none());
        assert!(!store.mark_run_started(&r.id, 1, None).unwrap(), "a finished run cannot restart");
        assert!(!store.request_cancel(&r.id).unwrap(), "a finished run cannot be cancelled");
        let r = store.get_run(&r.id).unwrap().unwrap();
        assert_eq!((r.status.as_str(), r.exit_code, r.log_sha256.as_deref()), ("done", Some(0), Some("sha-1")));
        assert_eq!(r.manifest["seed"], 1);
    }

    #[test]
    fn archiving_a_project_retains_its_records_and_streams_are_marked_interrupted() {
        let (_d, store) = temp_store();
        let p = store.insert_project("p", "/tmp/p").unwrap();
        let e = store.insert_experiment(&p.id, None, "s", "t", "experiment", "", "true", &serde_json::json!({}), None, "local").unwrap();
        let c = store.insert_chat(&p.id, "c", "echo", None, None).unwrap();
        store.insert_message(&c.id, "assistant", "partial", "streaming").unwrap();
        assert!(store.archive_project(&p.id).unwrap());
        assert!(store.list_projects().unwrap().is_empty());
        assert!(store.get_project(&p.id).unwrap().is_some());
        assert!(store.get_experiment(&e.id).unwrap().is_some());
        assert_eq!(store.interrupt_streaming_messages().unwrap(), 1);
        assert_eq!(store.list_messages(&c.id).unwrap()[0].content, "partial");
    }

    #[test]
    fn columns_added_later_migrate_an_existing_database() {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join("old.db");
        // The milestone-1 runs table, before any ADDED_COLUMNS existed.
        let conn = Connection::open(&db).unwrap();
        conn.execute_batch(
            "CREATE TABLE runs (id TEXT PRIMARY KEY, experiment_id TEXT NOT NULL, status TEXT NOT NULL, exit_code INTEGER, source_rev TEXT, backend TEXT NOT NULL, command TEXT NOT NULL, log_path TEXT NOT NULL, metrics TEXT NOT NULL DEFAULT '{}', failure TEXT, started_at INTEGER NOT NULL, finished_at INTEGER);
             INSERT INTO runs (id, experiment_id, status, backend, command, log_path, started_at) VALUES ('old', 'e', 'done', 'local', 'true', '/tmp/x', 1);",
        )
        .unwrap();
        drop(conn);
        let store = Store::open(&db).unwrap();
        let old = store.get_run("old").unwrap().unwrap();
        assert_eq!((old.status.as_str(), old.cancel_requested, old.manifest.clone()), ("done", false, serde_json::json!({})));
        Store::open(&db).unwrap(); // reopening is idempotent
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(&db).unwrap().permissions().mode() & 0o777, 0o600);
        }
    }
}

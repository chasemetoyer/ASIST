//! The engine's rows (their schema is in `store.rs`): written inside one `Store::write`
//! transaction per command, read through `Store::read`. Signatures are made by the caller
//! (`engine::sign`) before a row is written, and checked when it is used.
use anyhow::Result;
use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::Serialize;
use serde_json::Value;

fn json_col(r: &Row, name: &str) -> rusqlite::Result<Value> {
    Ok(serde_json::from_str(&r.get::<_, String>(name)?).unwrap_or(Value::Null))
}

fn opt_json_col(r: &Row, name: &str) -> rusqlite::Result<Option<Value>> {
    Ok(r.get::<_, Option<String>>(name)?.and_then(|s| serde_json::from_str(&s).ok()))
}

fn rows<T>(conn: &Connection, sql: &str, p: impl rusqlite::Params, f: fn(&Row) -> rusqlite::Result<T>) -> Result<Vec<T>> {
    let mut stmt = conn.prepare(sql)?;
    let out = stmt.query_map(p, f)?.collect::<rusqlite::Result<Vec<T>>>()?;
    Ok(out)
}

// ---- policies: versioned and immutable

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Policy {
    pub id: String,
    pub version: i64,
    pub body: Value,
    pub created_at: i64,
    #[serde(skip)]
    pub signature: String,
}

fn policy_from_row(r: &Row) -> rusqlite::Result<Policy> {
    Ok(Policy { id: r.get("id")?, version: r.get("version")?, body: json_col(r, "body")?, created_at: r.get("created_at")?, signature: r.get("signature")? })
}

pub fn latest_policy(conn: &Connection) -> Result<Option<Policy>> {
    Ok(conn.query_row("SELECT * FROM engine_policies ORDER BY version DESC LIMIT 1", [], policy_from_row).optional()?)
}

pub fn insert_policy(conn: &Connection, p: &Policy) -> Result<()> {
    conn.execute(
        "INSERT INTO engine_policies (id, version, body, created_at, signature) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![p.id, p.version, p.body.to_string(), p.created_at, p.signature],
    )?;
    Ok(())
}

// ---- triggers: one row per distinct (source, key), so intake is idempotent

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Trigger {
    pub id: String,
    pub source: String,
    pub key: String,
    pub payload: Value,
    pub disposition: String,
    pub ticket_id: Option<String>,
    pub reason: String,
    pub at: i64,
}

fn trigger_from_row(r: &Row) -> rusqlite::Result<Trigger> {
    Ok(Trigger {
        id: r.get("id")?,
        source: r.get("source")?,
        key: r.get("key")?,
        payload: json_col(r, "payload")?,
        disposition: r.get("disposition")?,
        ticket_id: r.get("ticket_id")?,
        reason: r.get("reason")?,
        at: r.get("at")?,
    })
}

/// False when the trigger was already recorded: the second arrival is a duplicate.
pub fn insert_trigger(conn: &Connection, t: &Trigger) -> Result<bool> {
    Ok(conn.execute(
        "INSERT OR IGNORE INTO triggers (id, source, key, payload, disposition, ticket_id, reason, at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![t.id, t.source, t.key, t.payload.to_string(), t.disposition, t.ticket_id, t.reason, t.at],
    )? == 1)
}

pub fn trigger(conn: &Connection, id: &str) -> Result<Option<Trigger>> {
    Ok(conn.query_row("SELECT * FROM triggers WHERE id = ?1", [id], trigger_from_row).optional()?)
}

pub fn set_trigger_disposition(conn: &Connection, id: &str, disposition: &str, ticket_id: Option<&str>, reason: &str) -> Result<()> {
    conn.execute("UPDATE triggers SET disposition = ?2, ticket_id = COALESCE(?3, ticket_id), reason = ?4 WHERE id = ?1", params![id, disposition, ticket_id, reason])?;
    Ok(())
}

pub fn triggers_for_ticket(conn: &Connection, ticket_id: &str) -> Result<Vec<Trigger>> {
    rows(conn, "SELECT * FROM triggers WHERE ticket_id = ?1 ORDER BY at, rowid", [ticket_id], trigger_from_row)
}

// ---- mandates: what you approved, immutable

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Mandate {
    pub id: String,
    pub approval_id: String,
    pub policy_id: String,
    pub body: Value,
    pub created_at: i64,
    pub expires_at: Option<i64>,
    #[serde(skip)]
    pub signature: String,
}

fn mandate_from_row(r: &Row) -> rusqlite::Result<Mandate> {
    Ok(Mandate {
        id: r.get("id")?,
        approval_id: r.get("approval_id")?,
        policy_id: r.get("policy_id")?,
        body: json_col(r, "body")?,
        created_at: r.get("created_at")?,
        expires_at: r.get("expires_at")?,
        signature: r.get("signature")?,
    })
}

pub fn insert_mandate(conn: &Connection, m: &Mandate) -> Result<()> {
    conn.execute(
        "INSERT INTO mandates (id, approval_id, policy_id, body, created_at, expires_at, signature) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![m.id, m.approval_id, m.policy_id, m.body.to_string(), m.created_at, m.expires_at, m.signature],
    )?;
    Ok(())
}

pub fn mandate(conn: &Connection, id: &str) -> Result<Option<Mandate>> {
    Ok(conn.query_row("SELECT * FROM mandates WHERE id = ?1", [id], mandate_from_row).optional()?)
}

pub fn mandate_by_approval(conn: &Connection, approval_id: &str) -> Result<Option<Mandate>> {
    Ok(conn.query_row("SELECT * FROM mandates WHERE approval_id = ?1", [approval_id], mandate_from_row).optional()?)
}

// ---- tickets: immutable; their status is an append-only history

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Ticket {
    pub id: String,
    pub parent_id: Option<String>,
    pub root_id: String,
    pub depth: i64,
    pub title: String,
    pub objective: String,
    pub priority: i64,
    pub mandate_id: String,
    pub project_id: Option<String>,
    pub profile_id: Option<String>,
    pub runtime: String,
    pub model: Option<String>,
    pub harness_version_id: Option<String>,
    pub checks: Value,
    pub trigger_id: Option<String>,
    /// `you` for a root ticket, else the assignment whose report proposed it.
    pub proposed_by: String,
    pub created_at: i64,
    #[serde(skip)]
    pub signature: String,
}

fn ticket_from_row(r: &Row) -> rusqlite::Result<Ticket> {
    Ok(Ticket {
        id: r.get("id")?,
        parent_id: r.get("parent_id")?,
        root_id: r.get("root_id")?,
        depth: r.get("depth")?,
        title: r.get("title")?,
        objective: r.get("objective")?,
        priority: r.get("priority")?,
        mandate_id: r.get("mandate_id")?,
        project_id: r.get("project_id")?,
        profile_id: r.get("profile_id")?,
        runtime: r.get("runtime")?,
        model: r.get("model")?,
        harness_version_id: r.get("harness_version_id")?,
        checks: json_col(r, "checks")?,
        trigger_id: r.get("trigger_id")?,
        proposed_by: r.get("proposed_by")?,
        created_at: r.get("created_at")?,
        signature: r.get("signature")?,
    })
}

pub fn tickets_of_mandate(conn: &Connection, mandate_id: &str) -> Result<Vec<Ticket>> {
    rows(conn, "SELECT * FROM tickets WHERE mandate_id = ?1 ORDER BY depth, created_at, rowid", [mandate_id], ticket_from_row)
}

/// The status of an approval (the engine checks its mandate's approval for revocation).
pub fn approval_status(conn: &Connection, id: &str) -> Result<Option<String>> {
    Ok(conn.query_row("SELECT status FROM approvals WHERE id = ?1", [id], |r| r.get(0)).optional()?)
}

pub fn insert_ticket(conn: &Connection, t: &Ticket) -> Result<()> {
    conn.execute(
        "INSERT INTO tickets (id, parent_id, root_id, depth, title, objective, priority, mandate_id, project_id, profile_id, runtime, model, \
         harness_version_id, checks, trigger_id, proposed_by, created_at, signature) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18)",
        params![
            t.id, t.parent_id, t.root_id, t.depth, t.title, t.objective, t.priority, t.mandate_id, t.project_id, t.profile_id, t.runtime, t.model,
            t.harness_version_id, t.checks.to_string(), t.trigger_id, t.proposed_by, t.created_at, t.signature
        ],
    )?;
    Ok(())
}

pub fn ticket(conn: &Connection, id: &str) -> Result<Option<Ticket>> {
    Ok(conn.query_row("SELECT * FROM tickets WHERE id = ?1", [id], ticket_from_row).optional()?)
}

/// A whole tree, root first, in creation order.
pub fn tree(conn: &Connection, root_id: &str) -> Result<Vec<Ticket>> {
    rows(conn, "SELECT * FROM tickets WHERE root_id = ?1 ORDER BY depth, created_at, rowid", [root_id], ticket_from_row)
}

/// Root tickets, newest first.
pub fn roots(conn: &Connection, limit: i64) -> Result<Vec<Ticket>> {
    rows(conn, "SELECT * FROM tickets WHERE parent_id IS NULL ORDER BY created_at DESC, rowid DESC LIMIT ?1", [limit], ticket_from_row)
}

pub fn count_children(conn: &Connection, parent_id: &str) -> Result<i64> {
    Ok(conn.query_row("SELECT COUNT(*) FROM tickets WHERE parent_id = ?1", [parent_id], |r| r.get(0))?)
}

/// The follow-up of `parent_id` with this title and objective, if it has one (its first).
pub fn child_with(conn: &Connection, parent_id: &str, title: &str, objective: &str) -> Result<Option<String>> {
    Ok(conn
        .query_row("SELECT id FROM tickets WHERE parent_id = ?1 AND title = ?2 AND objective = ?3 ORDER BY created_at, id LIMIT 1", params![parent_id, title, objective], |r| r.get(0))
        .optional()?)
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub id: String,
    pub ticket_id: String,
    pub status: String,
    pub detail: Value,
    pub reason: String,
    pub actor: String,
    pub at: i64,
    #[serde(skip)]
    pub signature: String,
}

fn status_from_row(r: &Row) -> rusqlite::Result<Status> {
    Ok(Status {
        id: r.get("id")?,
        ticket_id: r.get("ticket_id")?,
        status: r.get("status")?,
        detail: json_col(r, "detail")?,
        reason: r.get("reason")?,
        actor: r.get("actor")?,
        at: r.get("at")?,
        signature: r.get("signature")?,
    })
}

pub fn insert_status(conn: &Connection, s: &Status) -> Result<()> {
    conn.execute(
        "INSERT INTO ticket_status (id, ticket_id, status, detail, reason, actor, at, signature) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![s.id, s.ticket_id, s.status, s.detail.to_string(), s.reason, s.actor, s.at, s.signature],
    )?;
    Ok(())
}

/// Oldest first.
pub fn statuses(conn: &Connection, ticket_id: &str) -> Result<Vec<Status>> {
    rows(conn, "SELECT * FROM ticket_status WHERE ticket_id = ?1 ORDER BY at, rowid", [ticket_id], status_from_row)
}

/// Tickets whose latest status is `status`, highest priority first, then oldest.
pub fn tickets_in(conn: &Connection, status: &str) -> Result<Vec<Ticket>> {
    rows(
        conn,
        "SELECT t.* FROM tickets t WHERE (SELECT s.status FROM ticket_status s WHERE s.ticket_id = t.id ORDER BY s.at DESC, s.rowid DESC LIMIT 1) = ?1 \
         ORDER BY t.priority DESC, t.created_at, t.rowid",
        [status],
        ticket_from_row,
    )
}

// ---- dependencies and subscriptions

pub fn insert_dep(conn: &Connection, ticket_id: &str, depends_on: &str) -> Result<()> {
    conn.execute("INSERT OR IGNORE INTO ticket_deps (ticket_id, depends_on) VALUES (?1, ?2)", params![ticket_id, depends_on])?;
    Ok(())
}

pub fn deps(conn: &Connection, ticket_id: &str) -> Result<Vec<String>> {
    let mut stmt = conn.prepare("SELECT depends_on FROM ticket_deps WHERE ticket_id = ?1 ORDER BY depends_on")?;
    let out = stmt.query_map([ticket_id], |r| r.get(0))?.collect::<rusqlite::Result<Vec<String>>>()?;
    Ok(out)
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Subscription {
    pub id: String,
    pub ticket_id: String,
    pub source: String,
    pub key: String,
    pub created_at: i64,
    pub ended_at: Option<i64>,
}

fn subscription_from_row(r: &Row) -> rusqlite::Result<Subscription> {
    Ok(Subscription { id: r.get("id")?, ticket_id: r.get("ticket_id")?, source: r.get("source")?, key: r.get("key")?, created_at: r.get("created_at")?, ended_at: r.get("ended_at")? })
}

pub fn insert_subscription(conn: &Connection, s: &Subscription) -> Result<()> {
    conn.execute(
        "INSERT INTO subscriptions (id, ticket_id, source, key, created_at, ended_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![s.id, s.ticket_id, s.source, s.key, s.created_at, s.ended_at],
    )?;
    Ok(())
}

pub fn active_subscriptions(conn: &Connection, source: &str, key: &str) -> Result<Vec<Subscription>> {
    rows(conn, "SELECT * FROM subscriptions WHERE source = ?1 AND key = ?2 AND ended_at IS NULL ORDER BY created_at, rowid", [source, key], subscription_from_row)
}

pub fn subscriptions_of(conn: &Connection, ticket_id: &str) -> Result<Vec<Subscription>> {
    rows(conn, "SELECT * FROM subscriptions WHERE ticket_id = ?1 ORDER BY created_at, rowid", [ticket_id], subscription_from_row)
}

pub fn end_subscription(conn: &Connection, id: &str, at: i64) -> Result<()> {
    conn.execute("UPDATE subscriptions SET ended_at = ?2 WHERE id = ?1 AND ended_at IS NULL", params![id, at])?;
    Ok(())
}

pub fn end_subscriptions_of(conn: &Connection, ticket_id: &str, at: i64) -> Result<usize> {
    Ok(conn.execute("UPDATE subscriptions SET ended_at = ?2 WHERE ticket_id = ?1 AND ended_at IS NULL", params![ticket_id, at])?)
}

// ---- assignments: one attempt by one runtime

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Assignment {
    pub id: String,
    pub ticket_id: String,
    pub attempt: i64,
    pub runtime: String,
    pub model: Option<String>,
    pub harness_version_id: Option<String>,
    pub workspace: String,
    pub dir: String,
    pub session_id: Option<String>,
    pub pid: Option<i64>,
    #[serde(skip)]
    pub pid_start: Option<String>,
    /// starting · running · ended
    pub status: String,
    pub outcome: Option<String>,
    pub deadline_at: Option<i64>,
    #[serde(skip)]
    pub events_offset: i64,
    pub usage: Value,
    pub created_at: i64,
    pub started_at: Option<i64>,
    pub ended_at: Option<i64>,
    #[serde(skip)]
    pub signature: String,
}

fn assignment_from_row(r: &Row) -> rusqlite::Result<Assignment> {
    Ok(Assignment {
        id: r.get("id")?,
        ticket_id: r.get("ticket_id")?,
        attempt: r.get("attempt")?,
        runtime: r.get("runtime")?,
        model: r.get("model")?,
        harness_version_id: r.get("harness_version_id")?,
        workspace: r.get("workspace")?,
        dir: r.get("dir")?,
        session_id: r.get("session_id")?,
        pid: r.get("pid")?,
        pid_start: r.get("pid_start")?,
        status: r.get("status")?,
        outcome: r.get("outcome")?,
        deadline_at: r.get("deadline_at")?,
        events_offset: r.get("events_offset")?,
        usage: json_col(r, "usage")?,
        created_at: r.get("created_at")?,
        started_at: r.get("started_at")?,
        ended_at: r.get("ended_at")?,
        signature: r.get("signature")?,
    })
}

pub fn insert_assignment(conn: &Connection, a: &Assignment) -> Result<()> {
    conn.execute(
        "INSERT INTO assignments (id, ticket_id, attempt, runtime, model, harness_version_id, workspace, dir, session_id, status, deadline_at, usage, \
         created_at, signature) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
        params![a.id, a.ticket_id, a.attempt, a.runtime, a.model, a.harness_version_id, a.workspace, a.dir, a.session_id, a.status, a.deadline_at, a.usage.to_string(), a.created_at, a.signature],
    )?;
    Ok(())
}

pub fn assignment(conn: &Connection, id: &str) -> Result<Option<Assignment>> {
    Ok(conn.query_row("SELECT * FROM assignments WHERE id = ?1", [id], assignment_from_row).optional()?)
}

/// Oldest first.
pub fn assignments_of(conn: &Connection, ticket_id: &str) -> Result<Vec<Assignment>> {
    rows(conn, "SELECT * FROM assignments WHERE ticket_id = ?1 ORDER BY attempt, rowid", [ticket_id], assignment_from_row)
}

/// Starting or running, in every tree.
pub fn active_assignments(conn: &Connection) -> Result<Vec<Assignment>> {
    rows(conn, "SELECT * FROM assignments WHERE status IN ('starting', 'running') ORDER BY created_at, rowid", [], assignment_from_row)
}

/// Assignments in one tree: (all of them, active ones, wall-clock milliseconds used).
/// What a ticket tree (one mandate) has used: assignments, those still active, agent time,
/// and the usage its runtimes reported (S2.4).
pub struct TreeUsage {
    pub assignments: i64,
    pub active: i64,
    pub wall_ms: i64,
    pub tokens: i64,
    pub reported_usd: f64,
}

pub fn usage_of_tree(conn: &Connection, root_id: &str, now: i64) -> Result<TreeUsage> {
    Ok(conn.query_row(
        "SELECT COUNT(*), COALESCE(SUM(a.status IN ('starting', 'running')), 0), \
         COALESCE(SUM(CASE WHEN a.started_at IS NULL THEN 0 ELSE COALESCE(a.ended_at, ?2) - a.started_at END), 0), \
         COALESCE(SUM(json_extract(a.usage, '$.tokens')), 0), COALESCE(SUM(json_extract(a.usage, '$.reportedUsd')), 0.0) \
         FROM assignments a JOIN tickets t ON t.id = a.ticket_id WHERE t.root_id = ?1",
        params![root_id, now],
        |r| Ok(TreeUsage { assignments: r.get(0)?, active: r.get(1)?, wall_ms: r.get(2)?, tokens: r.get(3)?, reported_usd: r.get(4)? }),
    )?)
}

/// Adds what a runtime reported to its assignment's totals, as its events arrive.
pub fn add_usage(conn: &Connection, id: &str, tokens: i64, usd: f64) -> Result<()> {
    conn.execute(
        "UPDATE assignments SET usage = json_set(COALESCE(usage, '{}'), '$.tokens', COALESCE(json_extract(usage, '$.tokens'), 0) + ?2, \
         '$.reportedUsd', COALESCE(json_extract(usage, '$.reportedUsd'), 0.0) + ?3) WHERE id = ?1",
        params![id, tokens, usd],
    )?;
    Ok(())
}

/// starting → running, once, with the process that does the work.
pub fn mark_assignment_running(conn: &Connection, id: &str, pid: i64, pid_start: Option<&str>, at: i64) -> Result<bool> {
    Ok(conn.execute(
        "UPDATE assignments SET status = 'running', pid = ?2, pid_start = ?3, started_at = ?4 WHERE id = ?1 AND status = 'starting'",
        params![id, pid, pid_start, at],
    )? == 1)
}

/// starting or running → ended, once.
pub fn end_assignment(conn: &Connection, id: &str, outcome: &str, usage: &Value, at: i64) -> Result<bool> {
    Ok(conn.execute(
        "UPDATE assignments SET status = 'ended', outcome = ?2, usage = json_patch(COALESCE(usage, '{}'), ?3), ended_at = ?4 WHERE id = ?1 AND status IN ('starting', 'running')",
        params![id, outcome, usage.to_string(), at],
    )? == 1)
}

/// Corrects an ended assignment's outcome when MROS refuses what its report asked for.
pub fn set_outcome(conn: &Connection, id: &str, outcome: &str) -> Result<()> {
    conn.execute("UPDATE assignments SET outcome = ?2 WHERE id = ?1 AND status = 'ended'", params![id, outcome])?;
    Ok(())
}

pub fn set_events_offset(conn: &Connection, id: &str, offset: i64) -> Result<()> {
    conn.execute("UPDATE assignments SET events_offset = ?2 WHERE id = ?1", params![id, offset])?;
    Ok(())
}

pub fn set_session_id(conn: &Connection, id: &str, session_id: &str) -> Result<()> {
    conn.execute("UPDATE assignments SET session_id = ?2 WHERE id = ?1 AND session_id IS NULL", params![id, session_id])?;
    Ok(())
}

// ---- reports: what an assignment said when it ended (its text is untrusted)

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub id: String,
    pub assignment_id: String,
    pub ticket_id: String,
    pub kind: String,
    pub body: Value,
    /// `agent` (the runtime's report, untrusted) or `mros` (MROS's own account of an end).
    pub source: String,
    pub at: i64,
}

fn report_from_row(r: &Row) -> rusqlite::Result<Report> {
    Ok(Report {
        id: r.get("id")?,
        assignment_id: r.get("assignment_id")?,
        ticket_id: r.get("ticket_id")?,
        kind: r.get("kind")?,
        body: json_col(r, "body")?,
        source: r.get("source")?,
        at: r.get("at")?,
    })
}

pub fn insert_report(conn: &Connection, r: &Report) -> Result<()> {
    conn.execute(
        "INSERT INTO reports (id, assignment_id, ticket_id, kind, body, source, at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![r.id, r.assignment_id, r.ticket_id, r.kind, r.body.to_string(), r.source, r.at],
    )?;
    Ok(())
}

/// Oldest first.
pub fn reports_of(conn: &Connection, ticket_id: &str) -> Result<Vec<Report>> {
    rows(conn, "SELECT * FROM reports WHERE ticket_id = ?1 ORDER BY at, rowid", [ticket_id], report_from_row)
}

// ---- effects: the outbox, delivered after the transaction that wrote them commits

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Effect {
    pub id: String,
    pub kind: String,
    pub ticket_id: Option<String>,
    pub assignment_id: Option<String>,
    pub body: Value,
    /// pending · delivering · done · failed · uncertain · cancelled
    pub status: String,
    pub attempts: i64,
    pub next_at: i64,
    pub approval_id: Option<String>,
    pub result: Option<Value>,
    pub created_at: i64,
    pub updated_at: i64,
    #[serde(skip)]
    pub signature: String,
}

fn effect_from_row(r: &Row) -> rusqlite::Result<Effect> {
    Ok(Effect {
        id: r.get("id")?,
        kind: r.get("kind")?,
        ticket_id: r.get("ticket_id")?,
        assignment_id: r.get("assignment_id")?,
        body: json_col(r, "body")?,
        status: r.get("status")?,
        attempts: r.get("attempts")?,
        next_at: r.get("next_at")?,
        approval_id: r.get("approval_id")?,
        result: opt_json_col(r, "result")?,
        created_at: r.get("created_at")?,
        updated_at: r.get("updated_at")?,
        signature: r.get("signature")?,
    })
}

/// False when an effect with this id (its idempotency key) already exists.
pub fn insert_effect(conn: &Connection, e: &Effect) -> Result<bool> {
    Ok(conn.execute(
        "INSERT OR IGNORE INTO effects (id, kind, ticket_id, assignment_id, body, status, attempts, next_at, approval_id, result, created_at, updated_at, signature) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
        params![
            e.id, e.kind, e.ticket_id, e.assignment_id, e.body.to_string(), e.status, e.attempts, e.next_at, e.approval_id,
            e.result.as_ref().map(Value::to_string), e.created_at, e.updated_at, e.signature
        ],
    )? == 1)
}

/// Pending effects that are due, oldest first.
pub fn due_effects(conn: &Connection, now: i64, limit: i64) -> Result<Vec<Effect>> {
    rows(conn, "SELECT * FROM effects WHERE status = 'pending' AND next_at <= ?1 ORDER BY next_at, created_at, rowid LIMIT ?2", params![now, limit], effect_from_row)
}

/// When the next pending effect is due, if any is pending.
pub fn next_effect_at(conn: &Connection) -> Result<Option<i64>> {
    Ok(conn.query_row("SELECT MIN(next_at) FROM effects WHERE status = 'pending'", [], |r| r.get(0))?)
}

pub fn effects_in(conn: &Connection, status: &str) -> Result<Vec<Effect>> {
    rows(conn, "SELECT * FROM effects WHERE status = ?1 ORDER BY created_at, rowid", [status], effect_from_row)
}

pub fn effect(conn: &Connection, id: &str) -> Result<Option<Effect>> {
    Ok(rows(conn, "SELECT * FROM effects WHERE id = ?1", [id], effect_from_row)?.into_iter().next())
}

/// The run an assignment already asked for with `orx exp run` for an experiment, unless it
/// was cancelled or failed: the newest.
pub fn orx_run_of(conn: &Connection, ticket_id: &str, assignment_id: &str, experiment_id: &str) -> Result<Option<Effect>> {
    Ok(rows(
        conn,
        "SELECT * FROM effects WHERE ticket_id = ?1 AND assignment_id = ?2 AND kind = 'start-run' AND json_extract(body, '$.experimentId') = ?3 \
         AND json_extract(body, '$.via') = 'orx' AND status NOT IN ('cancelled', 'failed') ORDER BY created_at DESC, rowid DESC LIMIT 1",
        [ticket_id, assignment_id, experiment_id],
        effect_from_row,
    )?
    .into_iter()
    .next())
}

pub fn effects_of(conn: &Connection, ticket_id: &str) -> Result<Vec<Effect>> {
    rows(conn, "SELECT * FROM effects WHERE ticket_id = ?1 ORDER BY created_at, rowid", [ticket_id], effect_from_row)
}

/// Moves an effect from `from` to `to`, once; false if it was no longer in `from`.
pub fn move_effect(conn: &Connection, id: &str, from: &str, to: &str, result: Option<&Value>, next_at: Option<i64>, at: i64) -> Result<bool> {
    Ok(conn.execute(
        "UPDATE effects SET status = ?3, result = COALESCE(?4, result), next_at = COALESCE(?5, next_at), updated_at = ?6, \
         attempts = attempts + (CASE WHEN ?3 = 'delivering' THEN 1 ELSE 0 END) WHERE id = ?1 AND status = ?2",
        params![id, from, to, result.map(Value::to_string), next_at, at],
    )? == 1)
}

/// A ticket's effects that have not been delivered yet are cancelled with it.
pub fn cancel_pending_effects(conn: &Connection, ticket_id: &str, at: i64) -> Result<usize> {
    Ok(conn.execute(
        "UPDATE effects SET status = 'cancelled', updated_at = ?2 WHERE ticket_id = ?1 AND status = 'pending'",
        params![ticket_id, at],
    )?)
}

/// Runs requested by an objective's tickets (its root's tree), not counting requests that
/// failed or were cancelled: what its mandate's `maxRuns` limits.
pub fn runs_requested(conn: &Connection, root_id: &str) -> Result<i64> {
    Ok(conn.query_row(
        "SELECT COUNT(*) FROM effects e JOIN tickets t ON t.id = e.ticket_id WHERE t.root_id = ?1 AND e.kind = 'start-run' AND e.status IN ('pending', 'delivering', 'done')",
        [root_id],
        |r| r.get(0),
    )?)
}

/// Experiments an objective's tickets made through `orx`: what its mandate's
/// `maxExperiments` limits.
pub fn experiments_made(conn: &Connection, root_id: &str) -> Result<i64> {
    Ok(conn.query_row("SELECT COUNT(*) FROM experiments WHERE json_extract(origin, '$.root') = ?1", [root_id], |r| r.get(0))?)
}

/// What an assignment said it waits for, through `orx exp wait` (S3.3): the last one counts.
pub fn set_wait(conn: &Connection, assignment_id: &str, ticket_id: &str, body: &Value, at: i64) -> Result<()> {
    conn.execute(
        "INSERT INTO waits (assignment_id, ticket_id, body, at) VALUES (?1, ?2, ?3, ?4) \
         ON CONFLICT(assignment_id) DO UPDATE SET body = excluded.body, at = excluded.at",
        params![assignment_id, ticket_id, body.to_string(), at],
    )?;
    Ok(())
}

pub fn wait_of(conn: &Connection, assignment_id: &str) -> Result<Option<Value>> {
    let mut q = conn.prepare("SELECT body FROM waits WHERE assignment_id = ?1")?;
    let mut rows = q.query([assignment_id])?;
    Ok(match rows.next()? {
        Some(r) => serde_json::from_str(&r.get::<_, String>(0)?).ok(),
        None => None,
    })
}

/// Runs a ticket's effects started (their results name them).
pub fn runs_started_by(conn: &Connection, ticket_id: &str) -> Result<Vec<String>> {
    let mut stmt = conn.prepare("SELECT json_extract(result, '$.runId') FROM effects WHERE ticket_id = ?1 AND kind = 'start-run' AND status = 'done'")?;
    let out = stmt.query_map([ticket_id], |r| r.get::<_, Option<String>>(0))?.collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(out.into_iter().flatten().collect())
}

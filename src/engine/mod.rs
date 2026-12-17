//! The orchestration engine (S1): durable, authorized work that survives the window closing
//! and MROS restarting. It is MROS's own, built from the DeepSeek Superagent prototype's
//! mechanisms (`docs/integrations/deepseek-superagent.md`).
//!
//! - A **trigger** may introduce or continue work; each distinct one is recorded once.
//! - A **mandate** is what you approved: an objective, its scope and its limits.
//! - A **ticket** is a unit of accepted work under a mandate; an **assignment** is one
//!   attempt at it by one runtime, ending in a **report** (untrusted: MROS checks it).
//! - A **subscription** routes a later trigger to a waiting ticket.
//! - An **effect** is an operation decided in a transaction and performed after it commits:
//!   starting an assignment or a run, a timer, an approval request.
//!
//! Every change is one command in one transaction (`Store::write`) that writes the status,
//! its events and its effects together. The dispatcher (`dispatch`) starts work and delivers
//! effects when something happens or a timer falls due, and sleeps otherwise, so a waiting
//! ticket costs nothing. Rows that carry authority are signed (`integrity`), and a row
//! changed outside MROS is ignored.
pub(crate) mod agent;
pub(crate) mod amend;
pub(crate) mod continuation;
pub mod db;
mod dispatch;
pub(crate) mod extend;
pub mod research_plan;
pub(crate) mod r3_plan;
pub(crate) mod supervise;

use crate::approvals;
use crate::integrity;
use crate::server::Shared;
use crate::store::{insert_event, new_id, now_ms, EventIds, Store};
use anyhow::{bail, Context, Result};
use db::{Assignment, Effect, Mandate, Policy, Report, Status, Subscription, Ticket, Trigger};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

pub use dispatch::{notify, passes, start};

/// The approval that grants a mandate, and the one for a follow-up ticket you review.
pub const MANDATE_KIND: &str = "ticket-mandate";
pub const FOLLOWUP_KIND: &str = "ticket-followup";

/// Given to an assignment whose ticket's previous attempt ended without reporting.
pub const RECOVERY_NOTE: &str = "Your previous attempt at this ticket ended before it reported (MROS or the runtime stopped). \
Do not repeat an already completed external operation: check the workspace and the history below first.";

/// Statuses in which a ticket's work has ended: nothing more is done for it, and tickets
/// that depend on it learn so. Only a failed ticket can be started again, by you (`retry`).
pub const FINAL: &[&str] = &["done", "failed", "cancelled", "dropped", "refused"];

/// Why a ticket is blocked at its mandate's expiry, at the end of a turn or at its start (S3.6).
pub const EXPIRED: &str = "its mandate expired";

/// Whether a status is a block by its mandate's expiry (`docs/R3-STAGES.md`, 2026-12-16). Read
/// from the status itself, never from the mandate's expiry now, since a renewal leaves the ticket
/// blocked. Both blocks say `{"by": "mandate", "limit": "expiry"}`; one at a ticket's start
/// written before they did is read by its words.
pub fn blocked_by_expiry(s: &Status) -> bool {
    s.status == "blocked" && ((s.detail["by"] == "mandate" && s.detail["limit"] == "expiry") || (s.detail["limit"] == true && s.reason == EXPIRED))
}

/// Assignment outcomes that count as a failed attempt.
const FAILURES: &[&str] = &["failed", "crashed", "timed-out", "interrupted", "no-report", "malformed", "check-failed", "start-failed"];

/// Effects a mandate may allow, besides the ones every ticket has (starting its
/// assignments, retries, approval requests, notices).
const EFFECTS: &[&str] = &[
    "start-run:local",
    "start-run:colima",
    "wake",
    // The literature services its agents may query, each through MROS (`crate::literature`).
    "literature:openalex",
    "literature:pubmed",
    "literature:biorxiv",
    "literature:arxiv",
    // R2.1: arXiv's HTML pages (and ar5iv's), for a paper's full text.
    "literature:arxiv-fulltext",
    "literature:alphaxiv",
];
const TEST_EFFECTS: &[&str] = &["test-external"];

/// Effects you turned off for now, each with why. None is off now: alphaXiv was, from your
/// decision of 2026-11-04 ("not for now": it is run by the makers of OpenResearch) until
/// 2026-11-06, when you turned it back on as a fallback for OpenAlex and arXiv. The switch stays
/// for the next one you turn off: no mandate can allow an effect that is off, and one a mandate
/// allowed before can't be used. Test mode alone still reaches its client, against a stand-in.
const OFF: &[(&str, &str)] = &[];

/// Why `effect` is off, if it is.
pub(crate) fn off(effect: &str) -> Option<&'static str> {
    if test_mode() {
        return None;
    }
    OFF.iter().find(|(e, _)| *e == effect).map(|(_, why)| *why)
}

/// Debug builds started with `MROS_TEST_RUNTIMES=1`: the scripted runtime and test-only effects.
pub fn test_mode() -> bool {
    cfg!(debug_assertions) && std::env::var("MROS_TEST_RUNTIMES").as_deref() == Ok("1")
}

/// A minute of a mandate's limits, in milliseconds. Tests shorten it (`MROS_TEST_MINUTE_MS`)
/// so time limits can be checked in seconds.
pub(crate) fn minute_ms() -> i64 {
    if test_mode() {
        std::env::var("MROS_TEST_MINUTE_MS").ok().and_then(|m| m.parse().ok()).unwrap_or(60_000)
    } else {
        60_000
    }
}

/// An hour of a mandate's expiry; shortened in tests (`MROS_TEST_HOUR_MS`).
pub(super) fn hour_ms() -> i64 {
    if test_mode() {
        std::env::var("MROS_TEST_HOUR_MS").ok().and_then(|m| m.parse().ok()).unwrap_or(3_600_000)
    } else {
        3_600_000
    }
}

pub(crate) fn engine_dir() -> PathBuf {
    crate::paths::data_dir().join("engine")
}

fn sha(text: &str) -> String {
    crate::gateway::sha256_hex(text.as_bytes())
}

fn h(v: &Value) -> String {
    approvals::subject_sha(v)
}

fn opt(v: &Option<String>) -> &str {
    v.as_deref().unwrap_or("")
}

// ---- signatures

fn sign(state: &Shared, payload: &str) -> Result<String> {
    integrity::sign(&state.secrets, payload)
}

fn verifies(state: &Shared, payload: &str, signature: &str) -> bool {
    integrity::verify(&state.secrets, payload, Some(signature))
}

fn policy_payload(p: &Policy) -> String {
    format!("policy/1|{}|{}|{}", p.id, p.version, h(&p.body))
}

fn mandate_payload(m: &Mandate) -> String {
    format!("mandate/1|{}|{}|{}|{}|{}", m.id, m.approval_id, m.policy_id, h(&m.body), m.expires_at.unwrap_or(0))
}

fn ticket_payload(t: &Ticket) -> String {
    let content = json!({ "title": t.title, "objective": t.objective, "checks": t.checks, "priority": t.priority });
    format!(
        "ticket/1|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}",
        t.id, opt(&t.parent_id), t.root_id, t.depth, t.mandate_id, t.runtime, opt(&t.model), opt(&t.harness_version_id),
        opt(&t.project_id), opt(&t.profile_id), h(&content), opt(&t.trigger_id), t.proposed_by
    )
}

fn status_payload(s: &Status) -> String {
    format!("ticket-status/1|{}|{}|{}|{}|{}|{}|{}", s.id, s.ticket_id, s.status, h(&s.detail), sha(&s.reason), s.actor, s.at)
}

fn assignment_payload(a: &Assignment) -> String {
    format!("assignment/1|{}|{}|{}|{}|{}|{}|{}|{}", a.id, a.ticket_id, a.attempt, a.runtime, opt(&a.model), opt(&a.harness_version_id), a.workspace, a.dir)
}

fn effect_payload(e: &Effect) -> String {
    format!("effect/1|{}|{}|{}|{}|{}|{}", e.id, e.kind, opt(&e.ticket_id), opt(&e.assignment_id), h(&e.body), opt(&e.approval_id))
}

pub fn verified_ticket(state: &Shared, conn: &Connection, id: &str) -> Result<Ticket> {
    let t = db::ticket(conn, id)?.with_context(|| format!("ticket {id} not found"))?;
    if !verifies(state, &ticket_payload(&t), &t.signature) {
        bail!("ticket {id} does not verify: it was changed outside MROS");
    }
    Ok(t)
}

/// A mandate as you approved it, with the extensions you approved since folded in (R2.10), each
/// checked: one changed outside MROS stops it.
pub fn verified_mandate(state: &Shared, conn: &Connection, id: &str) -> Result<Mandate> {
    let m = db::mandate(conn, id)?.with_context(|| format!("mandate {id} not found"))?;
    if !verifies(state, &mandate_payload(&m), &m.signature) {
        bail!("mandate {id} does not verify: it was changed outside MROS");
    }
    // R2.10's extensions, then R3.6's continuation, folded in where the mandate is read.
    let m = extend::fold(state, conn, m)?;
    continuation::fold(state, conn, m)
}

pub(crate) fn verified_assignment(state: &Shared, conn: &Connection, id: &str) -> Result<Assignment> {
    let a = db::assignment(conn, id)?.with_context(|| format!("assignment {id} not found"))?;
    if !verifies(state, &assignment_payload(&a), &a.signature) {
        bail!("assignment {id} does not verify: it was changed outside MROS");
    }
    Ok(a)
}

/// I1.1c: the status row a `ticket-status` event was written beside (same ticket, time and
/// status): its actor, and whether it verifies (`docs/EVENT-SCHEMA.md` § Facts). One that
/// verifies is preferred; none: no such row.
pub(crate) fn status_row_at(state: &Shared, conn: &Connection, ticket_id: &str, at: i64, status: &str) -> Option<(String, bool)> {
    let rows: Vec<Status> = db::statuses(conn, ticket_id).ok()?.into_iter().rev().filter(|s| s.at == at && s.status == status).collect();
    rows.iter().find(|s| verifies(state, &status_payload(s), &s.signature)).map(|s| (s.actor.clone(), true)).or_else(|| rows.first().map(|s| (s.actor.clone(), false)))
}

/// I1.1c: who proposed a ticket, and whether the ticket verifies. None: no such ticket.
pub(crate) fn proposer_of(state: &Shared, conn: &Connection, ticket_id: &str) -> Option<(String, bool)> {
    let t = db::ticket(conn, ticket_id).ok()??;
    let ok = verifies(state, &ticket_payload(&t), &t.signature);
    Some((t.proposed_by, ok))
}

/// The newest status that verifies; a status row written outside MROS is skipped.
pub fn current_status(state: &Shared, conn: &Connection, ticket_id: &str) -> Result<Option<Status>> {
    Ok(db::statuses(conn, ticket_id)?.into_iter().rev().find(|s| verifies(state, &status_payload(s), &s.signature)))
}

pub(crate) fn ticket_ids(t: &Ticket) -> EventIds {
    EventIds {
        ticket_id: Some(t.id.clone()),
        project_id: t.project_id.clone(),
        harness_version_id: t.harness_version_id.clone(),
        runtime: Some(t.runtime.clone()),
        model: t.model.clone(),
        correlation_id: Some(t.root_id.clone()),
        ..Default::default()
    }
}

/// An assignment's event ids: its ticket's, with the version the assignment runs. After an
/// amendment (R1.5) that isn't its ticket row's, which names the version it was made with.
pub(crate) fn assignment_ids(t: &Ticket, a: &Assignment) -> EventIds {
    EventIds { assignment_id: Some(a.id.clone()), session_id: a.session_id.clone(), harness_version_id: a.harness_version_id.clone(), ..ticket_ids(t) }
}

/// An effect's event ids: its ticket's, with the version of the assignment that asked for it,
/// when one did.
fn effect_ids(conn: &Connection, t: &Ticket, assignment_id: Option<&str>) -> Result<EventIds> {
    let mut ids = EventIds { assignment_id: assignment_id.map(String::from), ..ticket_ids(t) };
    if let Some(a) = assignment_id.map(|id| db::assignment(conn, id)).transpose()?.flatten() {
        ids.harness_version_id = a.harness_version_id;
    }
    Ok(ids)
}

/// I1.3a (test builds): one synthetic objective of `n` tickets, a root and its follow-ups, each
/// with three status rows and their events, signed with this MROS's own key, so a timed read takes
/// the path real rows take.
pub(crate) fn synthetic_tree(state: &Shared, tx: &Connection, n: usize, at: i64) -> Result<Vec<String>> {
    let root = new_id("tk");
    // After U1: the objective's own mandate, signed as a real one is, so a read of the objective finds it.
    // Before, its tickets named a mandate that was never written, and the research list failed whole on it.
    // It isn't a research plan, and its approval id is synthetic: test builds only.
    let mut mandate = Mandate {
        id: new_id("md"), approval_id: format!("ap_synthetic_{root}"), policy_id: "pol_default".into(),
        body: json!({ "title": format!("Synthetic ticket 0 of {root}"), "objective": "A synthetic objective, for timing reads.", "runtime": "script", "profileId": "h3-test-agent", "priority": 0, "synthetic": true }),
        created_at: at, expires_at: None, signature: String::new(),
    };
    mandate.signature = sign(state, &mandate_payload(&mandate))?;
    db::insert_mandate(tx, &mandate)?;
    let mut ids = vec![];
    for i in 0..n.max(1) {
        let id = if i == 0 { root.clone() } else { new_id("tk") };
        let mut t = Ticket {
            id: id.clone(), parent_id: (i > 0).then(|| root.clone()), root_id: root.clone(), depth: i64::from(i > 0), title: format!("Synthetic ticket {i} of {root}"),
            objective: "A synthetic objective, for timing reads.".into(), priority: 0, mandate_id: mandate.id.clone(), project_id: None, profile_id: Some("h3-test-agent".into()),
            runtime: "script".into(), model: None, harness_version_id: None, checks: json!([]), trigger_id: None,
            proposed_by: if i == 0 { "you".into() } else { "as_synthetic".into() }, created_at: at + i as i64 * 10, signature: String::new(),
        };
        t.signature = sign(state, &ticket_payload(&t))?;
        db::insert_ticket(tx, &t)?;
        insert_event(tx, "ticket-created", "mros", &ticket_ids(&t), &json!({ "title": t.title }), Some(t.created_at), None)?;
        for (k, (status, actor)) in [("queued", "you"), ("running", "engine"), ("done", "agent")].into_iter().enumerate() {
            let mut s = Status { id: new_id("ts"), ticket_id: id.clone(), status: status.into(), detail: json!({}), reason: format!("synthetic: {status}"), actor: actor.into(), at: t.created_at + 1 + k as i64, signature: String::new() };
            s.signature = sign(state, &status_payload(&s))?;
            db::insert_status(tx, &s)?;
            insert_event(tx, "ticket-status", "mros", &ticket_ids(&t), &json!({ "status": status, "reason": s.reason }), Some(s.at), None)?;
        }
        ids.push(id);
    }
    Ok(ids)
}

/// I1.11 (test builds): a turn on `ticket` that ended, its runtime having reported spending `usd`
/// outside the gateway, its row signed as a turn's is (its usage and status aren't signed).
pub(crate) fn synthetic_turn(state: &Shared, tx: &Connection, ticket: &str, usd: f64, at: i64) -> Result<String> {
    let mut a = Assignment {
        id: new_id("as"), ticket_id: ticket.into(), attempt: 1, runtime: "script".into(), model: None, harness_version_id: None,
        workspace: "/nonexistent/workspace".into(), dir: "/nonexistent/dir".into(), session_id: None, pid: None, pid_start: None,
        status: "ended".into(), outcome: Some("done".into()), deadline_at: None, events_offset: 0, usage: json!({ "reportedUsd": usd }),
        created_at: at, started_at: Some(at), ended_at: Some(at + 1_000), signature: String::new(),
    };
    a.signature = sign(state, &assignment_payload(&a))?;
    db::insert_assignment(tx, &a)?;
    tx.execute(
        "UPDATE assignments SET status = 'ended', outcome = 'done', usage = ?2, started_at = ?3, ended_at = ?4 WHERE id = ?1",
        rusqlite::params![a.id, a.usage.to_string(), at, at + 1_000],
    )?;
    Ok(a.id)
}

fn emit_ticket(state: &Shared, id: &str) {
    state.emit("ticket", json!({ "id": id }));
}

// ---- policy

fn default_policy_body() -> Value {
    json!({
        "schema": "mros-policy/1",
        // What each trigger source may do when no ticket is waiting for it: `ask` (an
        // objective, which needs your approval), `follow-up` (only continues tickets that
        // wait for it), `observe` (recorded only) or `off` (refused).
        "admission": {
            "objective": "ask", "run-finished": "follow-up", "approval-decided": "follow-up", "timer": "follow-up",
            "dependency-ended": "follow-up", "effect": "follow-up", "file-added": "observe", "github": "off"
        },
        // `mandate`: allowed when the mandate allows it; `approval`: each one needs its own.
        "effects": {
            "start-assignment": "mandate", "wake": "mandate", "request-approval": "mandate", "notify": "mandate", "cancel-run": "mandate",
            "start-run:local": "mandate", "start-run:colima": "mandate", "start-run:modal": "approval"
        },
        "defaults": Limits::default(),
    })
}

/// The engine's current policy, created (version 1) on first use.
pub fn ensure_policy(state: &Shared) -> Result<Policy> {
    if state.store.read(db::latest_policy)?.is_none() {
        let mut p = Policy { id: "pol_default".into(), version: 1, body: default_policy_body(), created_at: now_ms(), signature: String::new() };
        p.signature = sign(state, &policy_payload(&p))?;
        state.store.write(|tx| {
            if db::latest_policy(tx)?.is_none() {
                db::insert_policy(tx, &p)?;
            }
            Ok(())
        })?;
    }
    let p = state.store.read(db::latest_policy)?.context("the engine has no policy")?;
    if !verifies(state, &policy_payload(&p), &p.signature) {
        bail!("the engine's policy does not verify: it was changed outside MROS");
    }
    Ok(p)
}

// ---- mandates

/// A mandate's limits. `wallClockMinutes` is agent working time (all its assignments);
/// the mandate's expiry is the calendar limit.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
pub struct Limits {
    /// Metered spending (gateway-backed runtimes): the ceiling of the mandate's approval.
    pub usd: f64,
    pub wall_clock_minutes: u64,
    pub assignment_minutes: u64,
    pub max_assignments: u64,
    pub max_depth: u64,
    pub max_children: u64,
    pub max_workers: u64,
    pub max_attempts: u64,
    pub retry_base_seconds: u64,
    /// Usage the runtimes report (S2.4), over all the mandate's assignments: tokens (every
    /// runtime), and cost at API prices (Claude Code, which also gets what is left as its own
    /// `--max-budget-usd`). Neither is money MROS meters; `usd` is.
    pub reported_tokens: u64,
    pub reported_usd: f64,
    /// Runs its tickets may request in all, and experiments they may make through `orx`, and
    /// the wall-clock minutes of each run of an experiment an agent made (S3.4).
    pub max_runs: u64,
    pub max_experiments: u64,
    pub run_minutes: u64,
    /// Queries its agents may send to the literature services it allows, in all (S3.4).
    pub literature_queries: u64,
    /// Metered money held back for its rubric judge (R1.1c): the approval's ceiling is
    /// `usd + judge_usd`, its agents' calls stop at `usd`, and its judge's at this.
    pub judge_usd: f64,
    /// R2.5: metered money held back for its claim judge, which judges its research records: the
    /// approval's ceiling is `usd + judge_usd + verify_usd`, and the claim judge's calls stop at this.
    pub verify_usd: f64,
}

impl Default for Limits {
    fn default() -> Self {
        Limits {
            usd: 0.0,
            wall_clock_minutes: 240,
            assignment_minutes: 30,
            max_assignments: 12,
            max_depth: 3,
            max_children: 8,
            max_workers: 1,
            max_attempts: 3,
            retry_base_seconds: 30,
            reported_tokens: 2_000_000,
            reported_usd: 10.0,
            max_runs: 10,
            max_experiments: 20,
            run_minutes: 30,
            literature_queries: 50,
            judge_usd: 0.0,
            verify_usd: 0.0,
        }
    }
}

impl Limits {
    fn check(&self) -> Result<()> {
        if !(0.0..=50.0).contains(&self.usd) {
            bail!("usd must be between 0 and 50");
        }
        if !(0.0..=10.0).contains(&self.judge_usd) {
            bail!("judgeUsd must be between 0 and 10");
        }
        if !(0.0..=10.0).contains(&self.verify_usd) {
            bail!("verifyUsd must be between 0 and 10");
        }
        if !(0.01..=500.0).contains(&self.reported_usd) {
            bail!("reportedUsd must be between 0.01 and 500");
        }
        if !(1_000..=100_000_000).contains(&self.reported_tokens) {
            bail!("reportedTokens must be between 1,000 and 100,000,000");
        }
        for (name, value, lo, hi) in [
            ("wallClockMinutes", self.wall_clock_minutes, 1, 10_080),
            ("assignmentMinutes", self.assignment_minutes, 1, 240),
            ("maxAssignments", self.max_assignments, 1, 200),
            ("maxDepth", self.max_depth, 0, 6),
            ("maxChildren", self.max_children, 0, 50),
            ("maxWorkers", self.max_workers, 1, 8),
            ("maxAttempts", self.max_attempts, 1, 5),
            ("retryBaseSeconds", self.retry_base_seconds, 1, 600),
            ("maxRuns", self.max_runs, 0, 200),
            ("maxExperiments", self.max_experiments, 0, 200),
            ("runMinutes", self.run_minutes, 1, 1_440),
            ("literatureQueries", self.literature_queries, 0, 1_000),
        ] {
            if !(lo..=hi).contains(&value) {
                bail!("{name} must be between {lo} and {hi}");
            }
        }
        Ok(())
    }

    pub(crate) fn of(mandate: &Mandate) -> Limits {
        Self::in_body(&mandate.body)
    }

    /// A mandate body's limits. One approved before agents could make experiments (S3.4)
    /// allows them none: its approval card never said they could. (Its run limit can only
    /// have tightened, and its run time applies only to such experiments.)
    pub(crate) fn in_body(body: &Value) -> Limits {
        let mut l: Limits = serde_json::from_value(body["limits"].clone()).unwrap_or_default();
        if body["limits"].get("maxExperiments").is_none() {
            l.max_experiments = 0;
        }
        l
    }
}

fn auto() -> String {
    "auto".into()
}

/// A research objective as submitted; it becomes a mandate once you approve it.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Objective {
    pub title: String,
    pub objective: String,
    #[serde(default)]
    pub scope: String,
    pub project_id: Option<String>,
    pub runtime: String,
    pub model: Option<String>,
    pub profile_id: Option<String>,
    #[serde(default)]
    pub priority: i64,
    #[serde(default)]
    pub limits: Limits,
    /// `auto`: follow-up tickets within the limits start on their own; `ask`: each one waits for you.
    #[serde(default = "auto")]
    pub follow_ups: String,
    #[serde(default)]
    pub effects: Vec<String>,
    #[serde(default)]
    pub checks: Vec<Value>,
    #[serde(default)]
    pub child_checks: Vec<Value>,
    pub expires_in_hours: Option<f64>,
    /// Your OK to run a profile's harness on a runtime that can't take all of it (S2.3).
    #[serde(default)]
    pub partly_applied: bool,
    #[serde(default)]
    pub runtime_options: Value,
    /// Makes submitting the same objective twice return the first request.
    pub request_id: Option<String>,
    /// R2.3: a research objective's team. Each member is a profile pinned at submission, with
    /// its own runtime and model (the objective's by default); its lead is `profileId`.
    #[serde(default)]
    pub team: Vec<TeamMember>,
    /// R2.4: MROS's research plan for it, its stages worked by its team's members.
    #[serde(default)]
    pub research: Option<research_plan::Request>,
}

/// One member of an objective's team (R2.3).
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TeamMember {
    pub profile_id: String,
    pub runtime: Option<String>,
    pub model: Option<String>,
}

/// An objective's team, each member checked and pinned now, as `mandate_body` pins its lead: its
/// profile's active version, its runtime and model, and what of its harness that runtime can't
/// take. The lead is a member, first.
fn team_of(state: &Shared, o: &Objective) -> Result<Vec<Value>> {
    if o.team.is_empty() {
        return Ok(vec![]);
    }
    let lead = o.profile_id.as_deref().context("a team needs its lead: the objective's own profile (profileId)")?;
    let mut members = o.team.clone();
    if !members.iter().any(|m| m.profile_id == lead) {
        members.insert(0, TeamMember { profile_id: lead.to_string(), runtime: None, model: None });
    }
    if members.len() > 12 {
        bail!("a team has at most 12 members");
    }
    let mut seen = std::collections::BTreeSet::new();
    let mut out = vec![];
    for m in &members {
        if !seen.insert(m.profile_id.clone()) {
            bail!("{} is on the team twice", crate::harness_registry::shown(&m.profile_id));
        }
        let profile = crate::profiles::checked_profile(state, &m.profile_id)?;
        let version = crate::profiles::active(state, &m.profile_id)?.with_context(|| format!("{} has no harness version: set it up first", profile.name))?.version_id;
        let runtime_id = m.runtime.clone().unwrap_or_else(|| o.runtime.clone());
        let runtime = crate::runtimes::get(&runtime_id).with_context(|| format!("unknown runtime {runtime_id:?}"))?;
        let model = m.model.clone().or_else(|| o.model.clone());
        if runtime_id != o.runtime || m.model.is_some() {
            let detected = runtime.detect();
            if !detected.available {
                bail!("{} is not available for {}: {}", runtime.name(), profile.name, detected.note);
            }
            runtime.validate_model(model.as_deref(), o.limits.usd)?;
            runtime.ready(state)?;
        }
        let not_applied = crate::harness_render::not_applied_on(&runtime_id, &crate::profiles::version_tree(state, &version)?);
        if !not_applied.is_empty() && !o.partly_applied {
            bail!("{} can't take all of {}'s harness ({}). To run it anyway, partly applied, tick “Run it partly applied”", runtime.name(), profile.name, not_applied.join("; "));
        }
        let version_name = state.store.harness_version(&version)?.map(|v| v.name);
        out.push(json!({ "profileId": m.profile_id, "profileName": profile.name, "harnessVersionId": version, "harnessVersionName": version_name, "harnessNotApplied": not_applied, "runtime": runtime_id, "model": model }));
    }
    Ok(out)
}

/// The completion checks MROS runs itself (`crate::checks`); `by` says whose they are. Only the
/// mandate's may be more than artifact checks.
fn checks_of(list: &[Value], by: &str) -> Result<Vec<Value>> {
    crate::checks::parse_all(list, by)
}

fn bounded(name: &str, text: &str, max: usize, required: bool) -> Result<()> {
    if required && text.trim().is_empty() {
        bail!("{name} is required");
    }
    if text.chars().count() > max {
        bail!("{name} is longer than {max} characters");
    }
    Ok(())
}

fn mandate_body(state: &Shared, o: &Objective, policy: &Policy, request_id: &str) -> Result<Value> {
    bounded("title", &o.title, 200, true)?;
    bounded("objective", &o.objective, 8_000, true)?;
    bounded("scope", &o.scope, 4_000, false)?;
    let runtime = crate::runtimes::get(&o.runtime).with_context(|| format!("unknown runtime {:?}", o.runtime))?;
    let detected = runtime.detect();
    if !detected.available {
        bail!("{} is not available: {}", runtime.name(), detected.note);
    }
    runtime.validate(&o.runtime_options)?;
    runtime.validate_model(o.model.as_deref(), o.limits.usd)?;
    runtime.ready(state)?;
    o.limits.check()?;
    if !matches!(o.follow_ups.as_str(), "auto" | "ask") {
        bail!("followUps is auto or ask");
    }
    let mut effects = o.effects.clone();
    effects.sort();
    effects.dedup();
    for e in &effects {
        if !EFFECTS.contains(&e.as_str()) && !(test_mode() && TEST_EFFECTS.contains(&e.as_str())) {
            bail!("unknown effect {e:?}: a mandate may allow {}", EFFECTS.join(", "));
        }
        if let Some(why) = off(e) {
            bail!("{why}");
        }
    }
    let project_name = match &o.project_id {
        Some(p) => Some(state.store.get_project(p)?.with_context(|| format!("project {p} not found"))?.name),
        None => None,
    };
    let (harness, profile_name) = match &o.profile_id {
        Some(p) => {
            let profile = crate::profiles::checked_profile(state, p)?;
            (crate::profiles::active(state, p)?.map(|a| a.version_id), Some(profile.name))
        }
        None => (None, None),
    };
    // What of the profile's harness this runtime can't take: run so only with your OK, which
    // the approval card states (S2.3).
    let not_applied: Vec<String> = match &harness {
        Some(v) => crate::harness_render::not_applied_on(&o.runtime, &crate::profiles::version_tree(state, v)?),
        None => vec![],
    };
    if !not_applied.is_empty() && !o.partly_applied {
        bail!("{} can't take all of this profile's harness ({}). To run it anyway, partly applied, tick “Run it partly applied”", runtime.name(), not_applied.join("; "));
    }
    if !(-10..=10).contains(&o.priority) {
        bail!("priority must be between -10 and 10");
    }
    let hours = o.expires_in_hours.unwrap_or(168.0);
    if !(1.0..=720.0).contains(&hours) {
        bail!("expiresInHours must be between 1 and 720");
    }
    // Rubric items (R1.1c): judged by the judge a canary vouches for, within a share of their own.
    let mut checks = checks_of(&o.checks, "mandate")?;
    let mut child_checks = checks_of(&o.child_checks, "mandate")?;
    let per_report = with_judge(state, &mut checks)?.max(with_judge(state, &mut child_checks)?);
    if per_report > 0.0 && o.limits.judge_usd + 1e-9 < per_report {
        bail!("its rubric items need a judge share (judgeUsd) of at least ${per_report:.2}: what judging one report could cost at most");
    }
    if per_report == 0.0 && o.limits.judge_usd > 0.0 {
        bail!("judgeUsd is for a rubric check's judge, and this objective has none");
    }
    let team = team_of(state, o)?;
    let now = now_ms();
    let mut body = json!({
        "schema": "mros-mandate/1", "policy": policy.id, "policyVersion": policy.version,
        "title": o.title.trim(), "objective": o.objective.trim(), "scope": o.scope.trim(),
        "projectId": o.project_id, "projectName": project_name, "runtime": o.runtime, "model": o.model, "profileId": o.profile_id, "profileName": profile_name, "harnessVersionId": harness,
        "harnessVersionName": harness.as_deref().map(|v| state.store.harness_version(v)).transpose()?.flatten().map(|v| v.name), "harnessNotApplied": not_applied,
        "priority": o.priority, "limits": o.limits, "followUps": o.follow_ups, "effects": effects,
        "checks": checks, "childChecks": child_checks,
        "runtimeOptions": o.runtime_options, "expiresAt": now + (hours * hour_ms() as f64) as i64,
        "requestId": request_id, "requestedAt": now,
    });
    if !team.is_empty() {
        body["team"] = json!(team);
    }
    // R2.4: its research plan, each role a member pinned above, its instructions pinned with it.
    if let Some(r) = &o.research {
        body["research"] = research_plan::plan_body(r, &body, &o.limits)?;
    }
    // R2.5: its claim judge, pinned by model and prompt version, when its limits hold a share.
    if o.limits.verify_usd > 0.0 {
        let judge = crate::judge::pin(state, &body)?;
        let per_call = judge["perCallUsd"].as_f64().unwrap_or(0.0);
        if o.limits.verify_usd + 1e-9 < per_call {
            bail!("its claim judge's share (verifyUsd) must hold at least one call: ${per_call:.3}");
        }
        body["judge"] = judge;
    }
    // R2.5b: a research plan's chain can pass only on calibrated verdicts: without a judge that
    // holds a calibration, and a share for it, it could only run toward a certain fail.
    if body["research"].is_object() {
        if !body["judge"].is_object() {
            bail!("its research plan needs MROS's claim judge: give the judge a share of its limits (verifyUsd)");
        }
        if body["judge"]["calibration"].is_null() {
            bail!("no calibration of MROS's claim judge ({}) holds: run its calibration first, under its own card", body["judge"]["modelName"].as_str().unwrap_or_default());
        }
        // R2.10: its stages build on its survey's branch, which starts from its project's
        // history: in a project with no commit, they would have nothing to build on, and the plan
        // would stop at its second stage, its survey paid for.
        if let Some(p) = &o.project_id {
            let project = state.store.get_project(p)?.with_context(|| format!("project {p} not found"))?;
            if !crate::workspaces::has_commit(Path::new(&project.path)) {
                bail!("its research plan's stages build on its survey's branch, which starts from its project's history, and “{}” has no commit yet: commit something in it first, or run the plan without a project", project.name);
            }
        }
    }
    Ok(body)
}

/// Gives each rubric check its judge: the one MROS's judge canary tests, recorded with the canary
/// run that held for it, and what one of its calls could cost at most. What judging one report
/// with them could cost at most.
fn with_judge(state: &Shared, checks: &mut [Value]) -> Result<f64> {
    let mut most = 0.0;
    for c in checks.iter_mut().filter(|c| c["kind"] == "rubric") {
        let judge = crate::canary::judge(state);
        let run = crate::canary::vouching(state, &judge)?.with_context(|| {
            format!("no judge canary has held for {}/{}: run the judge canary in Harness Evolution first (it needs your approval), then set rubric items", judge.provider, judge.model)
        })?;
        let def = crate::providers::get(&judge.provider).with_context(|| format!("unknown provider {}", judge.provider))?;
        let model = def.model(&judge.model).with_context(|| format!("{} has no model {}", judge.provider, judge.model))?;
        let per_call = crate::checks::judge_call_worst_usd(&model.price);
        // Where what it judges goes: the provider's API as MROS's gateway reaches it.
        let base = crate::providers::base_url(state, def)?;
        let host = reqwest::Url::parse(&base).ok().and_then(|u| u.host_str().map(String::from)).unwrap_or(base);
        c["judge"] = json!({ "provider": judge.provider, "providerName": def.name, "model": judge.model, "reasoningEffort": judge.reasoning_effort, "host": host });
        c["canary"] = json!({ "run": run, "held": "under JobBench's judging prompt, not this rubric's" });
        c["perCallUsd"] = json!(per_call);
        most += per_call * c["items"].as_array().map(Vec::len).unwrap_or(0) as f64;
    }
    Ok(most)
}

/// The approval card's text: what the runtime may do, and every limit.
fn mandate_detail(body: &Value) -> String {
    let l = Limits::in_body(body);
    let runtime = crate::runtimes::get(body["runtime"].as_str().unwrap_or_default()).map(|r| r.name()).unwrap_or("its runtime");
    let all: Vec<&str> = body["effects"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    // The literature services get a sentence of their own, with their hosts.
    let effects: Vec<&str> = all.iter().copied().filter(|e| !e.starts_with("literature:")).collect();
    let services: Vec<&crate::literature::Service> = all.iter().filter_map(|e| e.strip_prefix("literature:")).filter_map(crate::literature::service).collect();
    let follow = if body["followUps"] == "ask" { "each follow-up ticket waits for your approval" } else { "follow-up tickets within these limits start on their own" };
    let held: Vec<String> = [(l.judge_usd, "its rubric judge"), (l.verify_usd, "its claim judge")].iter().filter(|(v, _)| *v > 0.0).map(|(v, who)| format!("${v:.2} for {who}")).collect();
    let money = match (l.usd > 0.0, held.is_empty()) {
        (_, false) => format!("Metered spending stops at ${:.2} for its agents, and at {}, {}held apart.", l.usd, held.join(" and "), if held.len() > 1 { "each " } else { "" }),
        (true, true) => format!("Metered spending stops at ${:.2}.", l.usd),
        (false, true) => "It spends no metered money.".into(),
    };
    let money = format!(
        "{money} The usage runtimes report stops at {} tokens, and Claude Code's at ${:.2} at API prices (it also stops itself there).",
        l.reported_tokens.to_string().as_bytes().rchunks(3).rev().map(|c| std::str::from_utf8(c).unwrap_or("")).collect::<Vec<_>>().join(","),
        l.reported_usd
    );
    let experiments = if effects.contains(&"start-run:local") {
        format!(
            " Its agents may make up to {} experiments and request {} runs in all. An experiment an agent makes runs only in MROS's sandbox on this Mac, without network or secrets, for at most {} minutes a run.",
            l.max_experiments, l.max_runs, l.run_minutes
        )
    } else {
        format!(" Its agents may make up to {} experiments, but not run them.", l.max_experiments)
    };
    let partly: Vec<&str> = body["harnessNotApplied"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    let partly = if partly.is_empty() { String::new() } else { format!(" You asked to run its profile's harness partly applied: on {runtime}, these parts won't apply: {}.", partly.join("; ")) };
    // Who it works as, and whose account its model use counts against (S3.1).
    let who = match body["profileName"].as_str() {
        Some(name) => match body["harnessVersionId"].as_str() {
            Some(v) => match body["harnessVersionName"].as_str() {
                Some(version) => format!(" It works as the {name} profile, on its harness version “{version}” ({v}), pinned for the whole objective."),
                None => format!(" It works as the {name} profile, on its harness version {v}, pinned for the whole objective."),
            },
            None => format!(" It works as the {name} profile, which has no harness version: the runtime's own harness."),
        },
        None => " It works with the runtime's own harness, as no profile.".to_string(),
    };
    let usage = match body["runtime"].as_str().unwrap_or_default() {
        "codex" | "claude" => format!(" {runtime} runs on your own sign-in: what it uses counts against your plan, and MROS knows its usage only as {runtime} reports it."),
        "opencode" => " OpenCode's model calls go through MROS's gateway, which meters them.".to_string(),
        _ => String::new(),
    };
    // Which code it gets, and which model (what OpenCode's dollar limit pays for).
    let place = match body["projectName"].as_str() {
        Some(name) => format!(" It works in the project “{name}”, on a clone of its last commit"),
        None => " It works on no project, in an empty folder".to_string(),
    };
    let model = match body["model"].as_str().filter(|m| !m.is_empty()) {
        Some(m) => format!(", with the model {m}."),
        None => ", with the runtime's default model.".to_string(),
    };
    // R2.3: its team, each member pinned, with its runtime and model.
    let team = match body["team"].as_array().filter(|t| !t.is_empty()) {
        Some(members) => {
            let each: Vec<String> = members
                .iter()
                .map(|m| {
                    let version = m["harnessVersionName"].as_str().map(|n| format!("“{n}”")).unwrap_or_else(|| "its harness".into());
                    let rt = crate::runtimes::get(m["runtime"].as_str().unwrap_or_default()).map(|r| r.name()).unwrap_or("its runtime");
                    let model = m["model"].as_str().map(|x| format!(", {x}")).unwrap_or_default();
                    format!("{} on {version} ({}), {rt}{model}", m["profileName"].as_str().unwrap_or_default(), m["harnessVersionId"].as_str().unwrap_or_default())
                })
                .collect();
            let off: Vec<&str> = members.iter().filter(|m| m["runtime"] != "opencode").filter_map(|m| m["profileName"].as_str()).collect();
            let loop_note = if off.is_empty() { String::new() } else { format!(" {} run off OpenCode, so R1's improvement loop can't replay their turns.", off.join(", ")) };
            format!(" Its team, each member pinned for the whole objective: {}. A follow-up names the member who works it.{loop_note}", each.join("; "))
        }
        None => String::new(),
    };
    let plan = if body["research"].is_object() { research_plan::describe(body) } else { String::new() };
    let judge = crate::judge::describe(body);
    let who = format!("{place}{model}{who}{team}{plan}{judge}");
    // What MROS checks before a ticket counts as done (R1.1), each in words.
    let said = |key: &str| body[key].as_array().into_iter().flatten().map(crate::checks::describe).collect::<Vec<_>>();
    let (own, children) = (said("checks"), said("childChecks"));
    let mut checks = if own.is_empty() {
        " MROS runs no completion check of yours: a ticket counts as done on its agent's report.".to_string()
    } else {
        format!(" Before a ticket counts as done, MROS checks that {}.", own.join("; and that "))
    };
    if !children.is_empty() {
        checks.push_str(&format!(" For each follow-up ticket, MROS also checks that {}.", children.join("; and that ")));
    }
    let literature = if services.is_empty() {
        " No literature service sees its queries: its agents can't search literature.".to_string()
    } else {
        let list: Vec<String> = services.iter().map(|s| format!("{} ({}; {})", s.name, s.hosts.join(", "), s.what)).collect();
        format!(
            " These literature services would see its agents' search queries, at most {} in all, each sent by MROS itself (the agents' sandbox reaches none of them): {}.",
            l.literature_queries,
            list.join("; ")
        )
    };
    format!(
        "{runtime} works on this objective under these limits: at most {} assignments and {} minutes of agent time in all ({} per assignment), \
         {} at a time, {} attempts per ticket, follow-ups {} levels deep and {} per ticket; {follow}. It may also: {}.{experiments} {money}{usage}{who}{literature}{checks} \
         The mandate expires {} hours after it was requested. You can pause or cancel it at any time.{partly}",
        l.max_assignments, l.wall_clock_minutes, l.assignment_minutes, l.max_workers, l.max_attempts, l.max_depth, l.max_children,
        if effects.is_empty() { "nothing else".to_string() } else { effects.join(", ") },
        ((body["expiresAt"].as_i64().unwrap_or(0) - body["requestedAt"].as_i64().unwrap_or(0)) / hour_ms()),
    )
}

pub fn trigger_id(source: &str, key: &str) -> String {
    format!("tr_{}", &sha(&format!("{source}|{key}"))[..32])
}

/// Records an objective and asks for your approval of its mandate. Submitting the same
/// `requestId` again returns the first request.
pub fn submit_objective(state: &Shared, o: Objective, requested_by: &str) -> Result<Value> {
    let policy = ensure_policy(state)?;
    let request_id = o.request_id.clone().unwrap_or_else(|| new_id("req"));
    bounded("requestId", &request_id, 100, true)?;
    let tid = trigger_id("objective", &request_id);
    if let Some(t) = state.store.read(|c| db::trigger(c, &tid))? {
        let approval = t.payload["approvalId"].as_str().and_then(|a| state.store.get_approval(a).ok().flatten());
        return Ok(json!({ "trigger": t, "approval": approval, "duplicate": true }));
    }
    let body = mandate_body(state, &o, &policy, &request_id)?;
    // The approval's ceiling holds its judges' shares too (R1.1c, R2.5), which its agents can't spend.
    let usd = o.limits.usd + o.limits.judge_usd + o.limits.verify_usd;
    let estimate = json!({ "limits": body["limits"], "spendsMoney": usd > 0.0, "runtime": body["runtime"] });
    let title = format!("Start the objective “{}”", body["title"].as_str().unwrap_or_default());
    let approval = state.store.insert_approval(MANDATE_KIND, &title, &mandate_detail(&body), &body, &approvals::subject_sha(&body), &estimate, usd, usd, requested_by, approvals::PENDING_TTL_MS)?;
    state.emit("approval", &approval);
    let now = now_ms();
    let trigger = Trigger {
        id: tid,
        source: "objective".into(),
        key: request_id,
        payload: json!({ "approvalId": approval.id, "title": body["title"] }),
        disposition: "awaiting-approval".into(),
        ticket_id: None,
        reason: String::new(),
        at: now,
    };
    state.store.write(|tx| {
        db::insert_trigger(tx, &trigger)?;
        let ids = EventIds { approval_id: Some(approval.id.clone()), ..Default::default() };
        insert_event(tx, "trigger-received", "mros", &ids, &json!({ "source": "objective", "disposition": "awaiting-approval", "title": body["title"] }), Some(now), None)?;
        Ok(())
    })?;
    Ok(json!({ "trigger": trigger, "approval": approval, "mandate": body }))
}

static GRANTING: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Uses an approved mandate approval: the mandate and its root ticket are created in the
/// same transaction that marks the approval used. The use is recorded in the secret store
/// first; if MROS stops between the two, recovery completes the grant (`recover`).
pub fn grant_mandate(state: &Shared, approval_id: &str) -> Result<Ticket> {
    let _one = GRANTING.lock().unwrap_or_else(|p| p.into_inner());
    if let Some(m) = state.store.read(|c| db::mandate_by_approval(c, approval_id))? {
        return state.store.read(|c| {
            let root = c.query_row("SELECT id FROM tickets WHERE mandate_id = ?1 AND parent_id IS NULL", [&m.id], |r| r.get::<_, String>(0))?;
            verified_ticket(state, c, &root)
        });
    }
    let approval = state.store.get_approval(approval_id)?.with_context(|| format!("approval {approval_id} not found"))?;
    if approval.kind != MANDATE_KIND {
        bail!("approval {approval_id} is not for a mandate");
    }
    if approval.status != "approved" {
        bail!("approval {approval_id} is {}, not approved", approval.status);
    }
    if !integrity::approval_valid(&state.secrets, &approval) {
        bail!("approval {approval_id} does not verify: it was changed outside MROS or revoked; request a new one");
    }
    // The decision signs the subject's hash; the mandate is the subject, so it must match.
    if approvals::subject_sha(&approval.subject) != approval.subject_sha256 {
        bail!("approval {approval_id}'s mandate was changed outside MROS; request a new one");
    }
    // Already marked used by a grant that MROS stopped before finishing: complete that one.
    if !integrity::was_used(&state.secrets, approval_id) && !integrity::mark_used(&state.secrets, approval_id)? {
        bail!("approval {approval_id} was already used");
    }
    let body = approval.subject.clone();
    let now = now_ms();
    let mut mandate = Mandate {
        id: new_id("md"),
        approval_id: approval_id.into(),
        policy_id: body["policy"].as_str().unwrap_or("pol_default").into(),
        body: body.clone(),
        created_at: now,
        expires_at: body["expiresAt"].as_i64(),
        signature: String::new(),
    };
    mandate.signature = sign(state, &mandate_payload(&mandate))?;
    let id = new_id("tk");
    let text = |k: &str| body[k].as_str().map(String::from);
    let mut ticket = Ticket {
        id: id.clone(),
        parent_id: None,
        root_id: id,
        depth: 0,
        title: text("title").unwrap_or_default(),
        // A research objective's own ticket is its plan's survey (R2.4): your objective, then the
        // survey's pinned instructions.
        objective: if body["research"].is_object() { research_plan::root_objective(&body) } else { text("objective").unwrap_or_default() },
        priority: body["priority"].as_i64().unwrap_or(0),
        mandate_id: mandate.id.clone(),
        project_id: text("projectId"),
        profile_id: text("profileId"),
        runtime: text("runtime").unwrap_or_default(),
        model: text("model"),
        harness_version_id: text("harnessVersionId"),
        checks: research_plan::root_checks(&body),
        trigger_id: Some(trigger_id("objective", body["requestId"].as_str().unwrap_or_default())),
        proposed_by: "you".into(),
        created_at: now,
        signature: String::new(),
    };
    ticket.signature = sign(state, &ticket_payload(&ticket))?;
    state.store.write(|tx| {
        Store::consume_approval_in(tx, approval_id, MANDATE_KIND, &approval.subject_sha256)?;
        db::insert_mandate(tx, &mandate)?;
        db::insert_ticket(tx, &ticket)?;
        if let Some(t) = &ticket.trigger_id {
            db::set_trigger_disposition(tx, t, "admitted", Some(&ticket.id), "")?;
        }
        let ids = EventIds { approval_id: Some(approval_id.into()), ..ticket_ids(&ticket) };
        insert_event(tx, "ticket-created", "mros", &ids, &json!({ "title": ticket.title, "depth": 0, "priority": ticket.priority }), Some(now), None)?;
        insert_event(tx, "ticket-authorized", "mros", &ids, &json!({ "mandate": mandate.id, "maxUsd": approval.max_usd }), Some(now), None)?;
        set_status(state, tx, &ticket, "queued", json!({}), "you approved its mandate", "you")?;
        research_plan::begin(state, tx, &ticket, &mandate)?;
        Ok(())
    })?;
    notify();
    emit_ticket(state, &ticket.id);
    Ok(ticket)
}

/// An approval was decided: a mandate is granted at once, and the decision is a trigger
/// for any ticket waiting for it.
pub fn approval_decided(state: &Shared, approval: &crate::store::Approval) -> Result<Option<Ticket>> {
    let mut granted = None;
    if approval.kind == MANDATE_KIND && approval.status == "approved" {
        granted = Some(grant_mandate(state, &approval.id)?);
    }
    if approval.kind == FOLLOWUP_KIND && approval.status == "approved" {
        if approvals::subject_sha(&approval.subject) != approval.subject_sha256 {
            bail!("approval {} was changed outside MROS", approval.id);
        }
        approvals::consume(state, &approval.id, FOLLOWUP_KIND, &approval.subject_sha256)?;
    }
    // R1.5: an objective moves to its profile's harness once you approve the amendment.
    if approval.kind == amend::KIND && approval.status == "approved" {
        amend::apply(state, approval)?;
    }
    // R2.10: a mandate takes the literature services and queries you approve adding to it.
    if approval.kind == extend::KIND && approval.status == "approved" {
        extend::apply(state, approval)?;
    }
    // R3.2: the holds of turns judged before R3.2, recorded as failures at your approval.
    if approval.kind == crate::quality::BACKFILL_KIND && approval.status == "approved" {
        crate::quality::backfill_apply(state, approval)?;
    }
    // R3.6: an objective continued into R3, once, at your approval of its card.
    if approval.kind == continuation::KIND && approval.status == "approved" {
        continuation::apply(state, approval)?;
    }
    // I1.1a: a continuation's expiry renewed, at your approval of its card (R3-STAGES, 2026-11-07).
    if approval.kind == continuation::RENEWAL_KIND && approval.status == "approved" {
        continuation::renew(state, approval)?;
    }
    // R3.9: an obstacle injected into R3's running confirmatory sweep, at your card (gate rule 14).
    if approval.kind == r3_plan::INJECTION_KIND && approval.status == "approved" {
        r3_plan::inject(state, approval)?;
    }
    // R3.4: a sweep you approved starts at once, before its ticket wakes, so it finds the run.
    let mut swept: Option<anyhow::Error> = None;
    if approval.kind == crate::sweep::APPROVAL_KIND && approval.status == "approved" {
        match crate::sweep::start(state, approval) {
            Ok(run) => {
                let _ = state.store.record_event("sweep-started", "mros", &EventIds { approval_id: Some(approval.id.clone()), run_id: Some(run.id.clone()), ..Default::default() }, &json!({ "run": run.id }), None, None);
            }
            Err(e) => {
                let _ = state.store.record_event("sweep-not-started", "mros", &EventIds { approval_id: Some(approval.id.clone()), ..Default::default() }, &json!({ "why": format!("{e:#}") }), None, None);
                swept = Some(e);
            }
        }
    }
    // R3.7c: your approval of R3's design: registered, and its confirmatory sweep's card asked. The
    // plan takes its step whatever you decided (a denial stops it for your call).
    let mut design_error = None;
    if approval.kind == r3_plan::DESIGN_CARD_KIND {
        if approval.status == "approved" {
            design_error = r3_plan::design_approved(state, approval).err();
        }
        if let Some(root) = approval.subject["objective"].as_str() {
            if let Err(e) = research_plan::step(state, root) {
                eprintln!("mros: engine: research plan of {root}: {e:#}");
            }
        }
    }
    if let Some(e) = design_error {
        return Err(e);
    }
    // R3.7: a sweep card of a research objective's plan (its pilot or its experiment), decided: the
    // plan takes its step, now its sweep has started or won't.
    if approval.kind == crate::sweep::APPROVAL_KIND && approval.subject["ticketId"].is_null() {
        if let Some(root) = approval.subject["rootId"].as_str() {
            if let Err(e) = research_plan::step(state, root) {
                eprintln!("mros: engine: research plan of {root}: {e:#}");
            }
        }
    }
    // R2.4: a choice of question denied in the approvals list ends its plan.
    if approval.kind == research_plan::CHOICE_KIND && approval.status == "denied" {
        research_plan::denied(state, approval)?;
    }
    if approval.kind == MANDATE_KIND && approval.status != "approved" {
        let key = approval.subject["requestId"].as_str().unwrap_or_default();
        state.store.write(|tx| db::set_trigger_disposition(tx, &trigger_id("objective", key), "refused", None, "you did not approve its mandate"))?;
    }
    intake(state, "approval-decided", &approval.id, json!({ "status": approval.status, "kind": approval.kind }))?;
    if let Some(e) = swept {
        return Err(e.context("the sweep you approved couldn't start"));
    }
    Ok(granted)
}

// ---- triggers and routing

/// Records a trigger once and routes it to the tickets waiting for it. Returns the trigger
/// and whether it was new (false: a duplicate, and nothing happened).
pub fn intake(state: &Shared, source: &str, key: &str, payload: Value) -> Result<(Trigger, bool)> {
    let policy = ensure_policy(state)?;
    let rule = admission(&policy.body, source).to_string();
    let now = now_ms();
    let id = trigger_id(source, key);
    let (trigger, fresh, woke) = state.store.write(|tx| {
        let mut t = Trigger { id: id.clone(), source: source.into(), key: key.into(), payload: payload.clone(), disposition: "observed".into(), ticket_id: None, reason: String::new(), at: now };
        if !db::insert_trigger(tx, &t)? {
            return Ok((db::trigger(tx, &id)?.context("trigger vanished")?, false, vec![]));
        }
        let mut woke = vec![];
        if rule == "off" {
            t.disposition = "refused".into();
            t.reason = "this source is off by policy".into();
        } else {
            for s in db::active_subscriptions(tx, source, key)? {
                if route(state, tx, &s, &t)? {
                    woke.push(s.ticket_id.clone());
                }
            }
            if let Some(first) = woke.first() {
                t.disposition = "routed".into();
                t.ticket_id = Some(first.clone());
            }
        }
        db::set_trigger_disposition(tx, &id, &t.disposition, t.ticket_id.as_deref(), &t.reason)?;
        let ids = EventIds { ticket_id: t.ticket_id.clone(), ..Default::default() };
        insert_event(tx, "trigger-received", "mros", &ids, &json!({ "source": source, "key": key, "disposition": t.disposition }), Some(now), None)?;
        Ok((t, true, woke))
    })?;
    if !woke.is_empty() {
        notify();
        for w in &woke {
            emit_ticket(state, w);
        }
    }
    Ok((trigger, fresh))
}

/// What a policy lets a trigger source do; a source it doesn't name is off.
fn admission<'a>(policy: &'a Value, source: &str) -> &'a str {
    policy["admission"][source].as_str().unwrap_or("off")
}

fn describe(t: &Trigger) -> String {
    match t.source.as_str() {
        "run-finished" => format!("run {} finishing", t.key),
        "approval-decided" => format!("your decision on {}", t.key),
        "timer" => "its timer".into(),
        "dependency-ended" => format!("ticket {} ending", t.key),
        "effect" => format!("its request {} failing", t.key),
        _ => format!("{} {}", t.source, t.key),
    }
}

/// Wakes a ticket that waits for this trigger. A proposal you denied ends instead.
fn route(state: &Shared, tx: &Connection, s: &Subscription, t: &Trigger) -> Result<bool> {
    let Ok(ticket) = verified_ticket(state, tx, &s.ticket_id) else { return Ok(false) };
    let Some(current) = current_status(state, tx, &ticket.id)? else { return Ok(false) };
    if current.status != "waiting" {
        return Ok(false);
    }
    db::end_subscriptions_of(tx, &ticket.id, now_ms())?;
    let decision = t.payload["status"].as_str().unwrap_or_default();
    if current.detail["waiting"]["kind"] == "proposal" {
        if decision == "approved" {
            set_status(state, tx, &ticket, "queued", json!({ "wokenBy": t.id }), "you approved this follow-up", "you")?;
        } else {
            set_status(state, tx, &ticket, "refused", json!({ "wokenBy": t.id }), "you did not approve this follow-up", "you")?;
        }
    } else {
        set_status(state, tx, &ticket, "queued", json!({ "wokenBy": t.id, "source": t.source, "key": t.key }), &format!("woken by {}", describe(t)), "engine")?;
    }
    Ok(true)
}

fn waiting_label(detail: &Value) -> Value {
    let w = &detail["waiting"];
    if w.is_object() {
        json!(format!("{}:{}", w["kind"].as_str().unwrap_or(""), w["key"].as_str().unwrap_or("")))
    } else {
        Value::Null
    }
}

fn set_status(state: &Shared, tx: &Connection, ticket: &Ticket, status: &str, detail: Value, reason: &str, actor: &str) -> Result<Status> {
    let mut s = Status {
        id: new_id("ts"),
        ticket_id: ticket.id.clone(),
        status: status.into(),
        detail,
        reason: reason.chars().take(500).collect(),
        actor: actor.into(),
        at: now_ms(),
        signature: String::new(),
    };
    s.signature = sign(state, &status_payload(&s))?;
    db::insert_status(tx, &s)?;
    let payload = json!({ "status": status, "reason": s.reason, "waiting": waiting_label(&s.detail), "retryAt": s.detail["retryAt"] });
    insert_event(tx, "ticket-status", "mros", &ticket_ids(ticket), &payload, Some(s.at), None)?;
    Ok(s)
}

fn new_effect(state: &Shared, kind: &str, ticket: &Ticket, assignment: Option<&str>, body: Value, key: &str, next_at: i64) -> Result<Effect> {
    let now = now_ms();
    let mut e = Effect {
        id: format!("ef_{}", &sha(&format!("{}|{kind}|{key}", ticket.id))[..32]),
        kind: kind.into(),
        ticket_id: Some(ticket.id.clone()),
        assignment_id: assignment.map(String::from),
        body,
        status: "pending".into(),
        attempts: 0,
        next_at,
        approval_id: None,
        result: None,
        created_at: now,
        updated_at: now,
        signature: String::new(),
    };
    e.signature = sign(state, &effect_payload(&e))?;
    Ok(e)
}

/// Writes an effect once (its id is its idempotency key); false if it already existed.
fn queue_effect(tx: &Connection, ticket: &Ticket, e: &Effect) -> Result<bool> {
    let fresh = db::insert_effect(tx, e)?;
    if fresh {
        let ids = effect_ids(tx, ticket, e.assignment_id.as_deref())?;
        insert_event(tx, "effect-queued", "mros", &ids, &json!({ "kind": e.kind, "effect": e.id }), None, None)?;
    }
    Ok(fresh)
}

/// What a report waits for, recorded as a subscription (or a timer). If it already
/// happened, the ticket doesn't wait at all.
fn start_waiting(state: &Shared, tx: &Connection, ticket: &Ticket, mandate: &Mandate, waiting: &Value, requests: &[Effect]) -> Result<Status> {
    let now = now_ms();
    let kind = waiting["kind"].as_str().unwrap_or_default();
    // The first of several runs to finish (`orx exp wait --project`, S3.3).
    if kind == "runs" {
        let runs: Vec<&str> = waiting["runIds"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
        if runs.is_empty() || runs.len() > 50 {
            bail!("a wait for runs names 1 to 50 runIds");
        }
        for r in &runs {
            if db::trigger(tx, &trigger_id("run-finished", r))?.is_some() {
                return set_status(state, tx, ticket, "queued", json!({ "wokenBy": trigger_id("run-finished", r) }), &format!("run {r} had already finished"), "engine");
            }
        }
        for r in &runs {
            db::insert_subscription(tx, &Subscription { id: new_id("sub"), ticket_id: ticket.id.clone(), source: "run-finished".into(), key: r.to_string(), created_at: now, ended_at: None })?;
        }
        let label = format!("waiting for the first of {} runs to finish", runs.len());
        return set_status(state, tx, ticket, "waiting", json!({ "waiting": { "kind": "runs", "source": "run-finished", "key": runs[0], "keys": runs } }), &label, "agent");
    }
    let (source, key, label) = match kind {
        "run" => match waiting["request"].as_u64() {
            Some(i) => {
                let e = requests.get(i as usize).with_context(|| format!("it waits for request {i}, which it did not make"))?;
                // A run already started (the one its turn asked for with `orx exp run`): its end.
                let started = db::effect(tx, &e.id)?.and_then(|x| x.result).and_then(|r| r["runId"].as_str().map(String::from));
                match started {
                    Some(run) => ("run-finished".to_string(), run.clone(), format!("run {run}")),
                    None => ("effect".to_string(), e.id.clone(), format!("the run its request {i} starts")),
                }
            }
            None => {
                let run = waiting["runId"].as_str().context("a wait for a run names runId or request")?;
                ("run-finished".to_string(), run.to_string(), format!("run {run}"))
            }
        },
        "time" => {
            if !mandate.body["effects"].as_array().is_some_and(|a| a.iter().any(|e| e == "wake")) {
                bail!("its mandate does not allow timed wakeups");
            }
            let at = waiting["at"].as_i64().unwrap_or_else(|| now + waiting["seconds"].as_i64().unwrap_or(0).max(1) * 1000);
            if mandate.expires_at.is_some_and(|x| at > x) {
                bail!("it asked to wake after its mandate expires");
            }
            let e = new_effect(state, "wake", ticket, None, json!({ "reason": "timer", "at": at }), &format!("timer|{at}|{}", new_id("w")), at)?;
            queue_effect(tx, ticket, &e)?;
            ("timer".to_string(), e.id.clone(), format!("{} seconds", (at - now) / 1000))
        }
        "human" => {
            let a = waiting["approvalId"].as_str().context("a wait for you names approvalId")?;
            ("approval-decided".to_string(), a.to_string(), format!("your decision on {a}"))
        }
        "dependency" => {
            let d = waiting["ticketId"].as_str().context("a wait for a dependency names ticketId")?;
            let dep = db::ticket(tx, d)?.filter(|x| x.root_id == ticket.root_id).context("it waits for a ticket outside its objective")?;
            ("dependency-ended".to_string(), dep.id, format!("ticket {d}"))
        }
        other => bail!("unknown wait {other:?}"),
    };
    let happened = matches!(source.as_str(), "run-finished" | "approval-decided" | "dependency-ended") && db::trigger(tx, &trigger_id(&source, &key))?.is_some();
    if happened {
        return set_status(state, tx, ticket, "queued", json!({ "wokenBy": trigger_id(&source, &key) }), &format!("{label} had already happened"), "engine");
    }
    db::insert_subscription(tx, &Subscription { id: new_id("sub"), ticket_id: ticket.id.clone(), source: source.clone(), key: key.clone(), created_at: now, ended_at: None })?;
    set_status(state, tx, ticket, "waiting", json!({ "waiting": { "kind": kind, "source": source, "key": key } }), &format!("waiting for {label}"), "agent")
}

// ---- reports

/// The fields of a report MROS uses, checked and bounded. The agent's text stays untrusted.
pub(crate) fn check_report(r: &Value) -> Result<Value> {
    let kind = r["kind"].as_str().context("a report has a kind")?;
    if !matches!(kind, "ready" | "waiting" | "blocked" | "failed" | "dropped" | "progress") {
        bail!("unknown report kind {kind:?}");
    }
    let text = |k: &str, max: usize| r[k].as_str().map(|s| s.chars().take(max).collect::<String>()).unwrap_or_default();
    let artifacts: Vec<String> = r["artifacts"].as_array().map(Vec::as_slice).unwrap_or_default().iter().take(50).filter_map(Value::as_str).map(String::from).collect();
    if let Some(bad) = artifacts.iter().find(|p| !crate::runtimes::safe_relative(p)) {
        bail!("artifact {bad:?} is not a relative path in the workspace");
    }
    let follow_ups = r["followUps"].as_array().map(Vec::as_slice).unwrap_or_default();
    if follow_ups.len() > 20 {
        bail!("at most 20 follow-ups");
    }
    for f in follow_ups {
        bounded("a follow-up's title", f["title"].as_str().unwrap_or_default(), 200, true)?;
        bounded("a follow-up's objective", f["objective"].as_str().unwrap_or_default(), 4_000, true)?;
    }
    let requests = r["requests"].as_array().map(Vec::as_slice).unwrap_or_default();
    if requests.len() > 10 {
        bail!("at most 10 requests");
    }
    if kind == "waiting" && !r["waitingFor"].is_object() {
        bail!("a waiting report says what it waits for");
    }
    Ok(json!({
        "kind": kind, "summary": text("summary", 2_000), "reason": text("reason", 1_000), "artifacts": artifacts,
        "followUps": follow_ups, "requests": requests, "waitingFor": r["waitingFor"],
    }))
}

/// The file at `rel` in the workspace, if it is there: a path that leaves the workspace,
/// through `..` or a symbolic link anywhere along it, is refused.
pub(crate) fn inside(workspace: &Path, rel: &str) -> Option<PathBuf> {
    let root = std::fs::canonicalize(workspace).ok()?;
    let path = std::fs::canonicalize(root.join(rel)).ok()?;
    (path.starts_with(&root) && path.is_file()).then_some(path)
}

/// Copies the artifacts a report names out of the workspace, once, with their hashes.
fn keep_artifacts(a: &Assignment, ticket: &Ticket, paths: &[Value]) -> Vec<Value> {
    let kept = engine_dir().join("artifacts").join(&ticket.id).join(&a.id);
    paths
        .iter()
        .filter_map(Value::as_str)
        .map(|p| match inside(Path::new(&a.workspace), p) {
            Some(source) if std::fs::metadata(&source).is_ok_and(|m| m.len() <= 50 * 1024 * 1024) => {
                let bytes = std::fs::read(&source).unwrap_or_default();
                let dest = kept.join(p);
                let copied = dest.parent().map(std::fs::create_dir_all).transpose().is_ok() && (dest.exists() || std::fs::write(&dest, &bytes).is_ok());
                // Checked for credentials (S2.1): flagged, with rules and lines, never values.
                let findings = crate::scan::scan_file(&source);
                let mut entry = json!({ "path": p, "sha256": crate::gateway::sha256_hex(&bytes), "bytes": bytes.len(), "kept": copied });
                if !findings.is_empty() {
                    entry["flagged"] = json!(true);
                    entry["findings"] = json!(findings.iter().map(|(rule, line)| json!({ "rule": rule, "line": line })).collect::<Vec<_>>());
                }
                entry
            }
            Some(_) => json!({ "path": p, "missing": "larger than 50 MB" }),
            None => json!({ "path": p, "missing": "not a file in the workspace" }),
        })
        .collect()
}

/// How a turn ended, before its checks: from its process's end, its report (checked), and whether
/// it recorded a wait through `orx exp wait`. `assignment_ended` decides the same way; a ready
/// turn whose checks fail is `check-failed` after them.
pub(crate) fn ended_as(end: &End, checked: Option<&Result<Value>>, recorded_wait: bool) -> String {
    let outcome = match (end, checked) {
        (End::Cancelled, _) => "cancelled".to_string(),
        (End::OutOfTime, _) => "timed-out".to_string(),
        (End::OverCap(_), _) => "over-cap".to_string(),
        (End::Interrupted, _) => "interrupted".to_string(),
        (End::StartFailed(_), _) => "start-failed".to_string(),
        (End::Exited(0), Some(Ok(r))) => r["kind"].as_str().unwrap_or("failed").to_string(),
        (End::Exited(0), Some(Err(_))) => "malformed".to_string(),
        (End::Exited(0), None) => "no-report".to_string(),
        (End::Exited(_), _) => "crashed".to_string(),
    };
    // It ended its turn after `orx exp wait`, reporting progress or nothing: it waits for that.
    // Any other report it made stands.
    if recorded_wait && matches!(end, End::Exited(0)) && matches!(outcome.as_str(), "progress" | "no-report") {
        return "waiting".into();
    }
    outcome
}

/// What a turn's end measures of its ticket's checks (R1.1, and the R1 revision's task criteria,
/// `crate::criteria`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Measure {
    /// A ready turn: all its checks, which decide its flow.
    All,
    /// Any other turn that ends its attempt: its task criteria only, which never change its flow.
    Task,
    /// Not judged, with why: a turn that continues its work, or that ended its ticket or was
    /// stopped without ending its attempt.
    Not(&'static str),
}

/// What a turn that ended `outcome` (`ended_as`) measures.
pub(crate) fn measure_of(outcome: &str) -> Measure {
    match outcome {
        "ready" => Measure::All,
        "no-report" | "malformed" | "failed" | "blocked" | "crashed" | "timed-out" => Measure::Task,
        "progress" => Measure::Not("it reported progress and continues its work, so its criteria aren't judged yet"),
        "waiting" => Measure::Not("it ended its turn waiting for what it asked for, so its criteria aren't judged yet"),
        "dropped" => Measure::Not("its agent dropped its ticket"),
        "cancelled" => Measure::Not("you stopped it"),
        "over-cap" => Measure::Not("MROS stopped it at its mandate's cap on reported usage"),
        "interrupted" => Measure::Not("it ended while MROS wasn't running, without an exit status"),
        "start-failed" => Measure::Not("it never started"),
        _ => Measure::Not("MROS doesn't judge a turn that ended so"),
    }
}

/// What a turn's end measures, from its end, its report and the wait it recorded.
pub(crate) fn measure_at_end(state: &Shared, a: &Assignment, end: &End, report: Option<&Value>) -> Measure {
    let checked = report.map(check_report);
    let waits = state.store.read(|c| db::wait_of(c, &a.id)).ok().flatten().is_some();
    measure_of(&ended_as(end, checked.as_ref(), waits))
}

/// A turn's completion checks (R1.1, `crate::checks`), on the workspace it left, after its
/// runtime ended and its tokens were revoked: all of them on a ready turn, its task criteria on
/// any other that ends its attempt (`Measure`), each with its index among its ticket's checks.
/// `cancel` stops a command check when the ticket is paused or cancelled; the mandate's expiry
/// bounds them all.
pub(crate) async fn completion_checks(state: &Shared, a: &Assignment, ticket: &Ticket, report: Option<&Value>, measure: Measure, cancel: std::sync::Arc<tokio::sync::Notify>) -> Vec<Value> {
    let checks = match measure {
        Measure::All => crate::criteria::indexed(&ticket.checks, false),
        Measure::Task => crate::criteria::indexed(&ticket.checks, true),
        Measure::Not(_) => vec![],
    };
    if checks.is_empty() {
        return vec![];
    }
    // MROS's own record of the workspace: the commit it started from, and its branch.
    let ws: Option<crate::workspaces::Workspace> = std::fs::read(Path::new(&a.dir).join("workspace.json")).ok().and_then(|b| serde_json::from_slice(&b).ok());
    let until = state.store.read(|c| verified_mandate(state, c, &ticket.mandate_id)).ok().and_then(|m| m.expires_at);
    let subject = crate::checks::Subject {
        key: a.id.clone(),
        ticket_id: ticket.id.clone(),
        root_id: ticket.root_id.clone(),
        project_id: ticket.project_id.clone(),
        title: ticket.title.clone(),
        objective: ticket.objective.clone(),
        approval_id: state.store.read(|c| verified_mandate(state, c, &ticket.mandate_id)).ok().map(|m| m.approval_id),
        // The report as MROS keeps it: its summary and reason, cut as they are stored.
        report: report.and_then(|r| check_report(r).ok()).unwrap_or(Value::Null),
        workspace: PathBuf::from(&a.workspace),
        base: ws.as_ref().and_then(|w| w.base.clone()),
        branch: ws.as_ref().and_then(|w| w.branch.clone()),
        until,
        minute_ms: minute_ms(),
    };
    crate::checks::run(state, &subject, &checks, &crate::checks::Sandboxed, cancel).await
}

/// A ready turn's checks, had none been run: each unavailable.
fn unrun(ticket: &Ticket) -> Vec<Value> {
    ticket
        .checks
        .as_array()
        .into_iter()
        .flatten()
        .map(|c| {
            let mut r = c.clone();
            r["result"] = json!("unavailable");
            r["passed"] = json!(false);
            r["detail"] = json!("MROS didn't run it");
            r
        })
        .collect()
}

/// How an assignment's process ended.
#[derive(Debug, Clone)]
pub enum End {
    Exited(i32),
    Cancelled,
    OutOfTime,
    /// Stopped by MROS: its mandate's cap on reported usage was reached (S2.4).
    OverCap(String),
    /// Gone while MROS was down, without an exit status.
    Interrupted,
    StartFailed(String),
}

fn failures_since_retry(conn: &Connection, ticket_id: &str, statuses: &[Status]) -> Result<i64> {
    let from = statuses.iter().rev().find_map(|s| s.detail["retriesFrom"].as_i64()).unwrap_or(0);
    Ok(db::assignments_of(conn, ticket_id)?.iter().filter(|a| a.attempt > from && a.outcome.as_deref().is_some_and(|o| FAILURES.contains(&o))).count() as i64)
}

fn backoff_ms(base_seconds: u64, failures: i64) -> i64 {
    let exp = u32::try_from((failures - 1).clamp(0, 16)).unwrap_or(0);
    (base_seconds.saturating_mul(2u64.saturating_pow(exp)).min(1_800) as i64) * 1000
}

/// The gateway's latest refusal of this assignment's model calls for its approval's dollar
/// ceiling (the mandate's limit), if any.
fn spend_refused(tx: &Connection, assignment_id: &str) -> Result<Option<Value>> {
    let mut q = tx.prepare("SELECT payload FROM events WHERE kind = 'budget-refused' AND run_id = ?1 ORDER BY at DESC LIMIT 1")?;
    let mut rows = q.query([assignment_id])?;
    Ok(match rows.next()? {
        Some(r) => serde_json::from_str(&r.get::<_, String>(0)?).ok(),
        None => None,
    })
}

fn retry_or_fail(state: &Shared, tx: &Connection, ticket: &Ticket, mandate: &Mandate, outcome: &str, reason: &str) -> Result<Status> {
    let limits = Limits::of(mandate);
    let statuses = db::statuses(tx, &ticket.id)?;
    let failures = failures_since_retry(tx, &ticket.id, &statuses)?;
    if failures < limits.max_attempts as i64 {
        let at = now_ms() + backoff_ms(limits.retry_base_seconds, failures);
        let e = new_effect(state, "wake", ticket, None, json!({ "reason": "retry", "at": at }), &format!("retry|{failures}|{at}"), at)?;
        queue_effect(tx, ticket, &e)?;
        set_status(state, tx, ticket, "queued", json!({ "retryAt": at, "failures": failures, "after": outcome }), &format!("{reason}; it will try again"), "engine")
    } else {
        let e = new_effect(state, "notify", ticket, None, json!({ "reason": format!("“{}” failed: {reason}", ticket.title) }), &format!("failed|{failures}"), now_ms())?;
        queue_effect(tx, ticket, &e)?;
        set_status(state, tx, ticket, "failed", json!({ "failures": failures, "after": outcome }), &format!("{reason}; it stopped after {failures} failed attempts"), "engine")
    }
}

/// A request from a report, checked against the mandate before anything is written.
struct Planned {
    kind: String,
    body: Value,
    key: String,
    /// The effect that already does what it asks: a run its own turn asked for with
    /// `orx exp run`, which the report's request is, not another run.
    existing: Option<String>,
}

/// Why a report's request was refused: its words, and its cause when R1.2's diagnosis reads it
/// (`limit`, the mandate's run limit reached).
struct Refusal {
    text: String,
    why: Option<&'static str>,
}

impl From<String> for Refusal {
    fn from(text: String) -> Refusal {
        Refusal { text, why: None }
    }
}

impl From<&str> for Refusal {
    fn from(text: &str) -> Refusal {
        Refusal { text: text.to_string(), why: None }
    }
}

fn plan_requests(state: &Shared, ticket: &Ticket, mandate: &Mandate, assignment_id: &str, report: &Value) -> Vec<Result<Planned, Refusal>> {
    let allowed: Vec<&str> = mandate.body["effects"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    let limit = Limits::of(mandate).max_runs;
    let mut used = state.store.read(|c| db::runs_requested(c, &ticket.root_id)).map(|n| n as u64).unwrap_or(u64::MAX);
    report["requests"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default()
        .iter()
        .map(|r| {
            let key = r["key"].as_str().unwrap_or_default();
            match r["kind"].as_str().unwrap_or_default() {
                "start-run" => {
                    let id = r["experimentId"].as_str().ok_or("a run request names experimentId")?;
                    let exp = state.store.get_experiment(id).ok().flatten().ok_or(format!("experiment {id} not found"))?;
                    // The same rule as `orx exp run`: the project's experiments, and this ticket's own.
                    agent::may_run(state, ticket, mandate, &exp)?;
                    // A run this turn already asked for with `orx exp run`, of the same code, is
                    // this request too (S3's live acceptance: an agent did both, and two runs
                    // ran). A commit since makes it a new run, as `orx exp run` would.
                    if let Some(e) = state.store.read(|c| db::orx_run_of(c, &ticket.id, assignment_id, id)).ok().flatten() {
                        let code = match crate::agent_experiments::origin_of(state, &exp) {
                            Ok(Some(o)) => crate::agent_experiments::branch_tip(Path::new(o["workspace"].as_str().unwrap_or_default()), o["branch"].as_str().unwrap_or_default()),
                            Ok(None) => Some("project".to_string()),
                            Err(_) => None,
                        };
                        if code.is_some() && code.as_deref() == e.body["code"].as_str() {
                            return Ok(Planned { kind: "start-run".into(), body: json!({ "experimentId": id }), key: String::new(), existing: Some(e.id) });
                        }
                    }
                    if used >= limit {
                        return Err(Refusal { text: format!("its mandate's limit of {limit} runs was reached"), why: Some("limit") });
                    }
                    used = used.saturating_add(1);
                    Ok(Planned { kind: "start-run".into(), body: json!({ "experimentId": id }), key: format!("run|{id}|{key}"), existing: None })
                }
                "test-external" if test_mode() && allowed.contains(&"test-external") => {
                    Ok(Planned { kind: "test-external".into(), body: json!({ "note": r["note"], "holdMs": r["holdMs"].as_u64().unwrap_or(0).min(30_000) }), key: format!("ext|{key}"), existing: None })
                }
                other => Err(format!("{other:?} is not something a ticket may request").into()),
            }
        })
        .collect()
}

/// Follow-up tickets a report proposed, admitted within the mandate's limits.
fn propose_children(state: &Shared, tx: &Connection, parent: &Ticket, mandate: &Mandate, a: &Assignment, report: &Value) -> Result<Vec<Value>> {
    let limits = Limits::of(mandate);
    let ask = mandate.body["followUps"] == "ask";
    let child_checks = mandate.body["childChecks"].as_array().cloned().unwrap_or_default();
    // R2.3: the team a follow-up may name a member of.
    let team = mandate.body["team"].as_array().cloned().unwrap_or_default();
    let mut created: Vec<Option<String>> = vec![];
    let mut out = vec![];
    for (i, f) in report["followUps"].as_array().map(Vec::as_slice).unwrap_or_default().iter().enumerate() {
        // A follow-up this ticket has already, by its title and objective: the same ticket, never
        // a second one. A turn that lists its follow-ups again (a later turn re-proposing the work
        // it delegated) makes nothing new, and what depends on it depends on the one there is.
        let (title, objective) = (f["title"].as_str().unwrap_or_default().trim(), f["objective"].as_str().unwrap_or_default().trim());
        if let Some(existing) = db::child_with(tx, &parent.id, title, objective)? {
            out.push(json!({ "index": i, "existing": existing, "refused": format!("this ticket proposed it already ({existing})") }));
            created.push(Some(existing));
            continue;
        }
        let depth = parent.depth + 1;
        let refused = if depth as u64 > limits.max_depth {
            Some(format!("follow-ups may go {} levels deep", limits.max_depth))
        } else if db::count_children(tx, &parent.id)? as u64 >= limits.max_children {
            Some(format!("a ticket may have {} follow-ups", limits.max_children))
        } else {
            None
        };
        if let Some(reason) = refused {
            out.push(json!({ "index": i, "refused": reason }));
            created.push(None);
            continue;
        }
        // The member it names works it, on that member's pinned harness, runtime and model; one
        // the objective's team doesn't have is refused, never ignored.
        let member = match f["profile"].as_str().map(str::trim).filter(|p| !p.is_empty()) {
            None => None,
            Some(p) => match team.iter().find(|m| m["profileId"] == p) {
                Some(m) => Some(m.clone()),
                None => {
                    let names: Vec<&str> = team.iter().filter_map(|m| m["profileId"].as_str()).collect();
                    let why = if names.is_empty() { format!("{} is not on this objective's team: it has none", crate::harness_registry::shown(p)) } else { format!("{} is not on this objective's team ({})", crate::harness_registry::shown(p), names.join(", ")) };
                    out.push(json!({ "index": i, "refused": why }));
                    created.push(None);
                    continue;
                }
            },
        };
        let mut checks = child_checks.clone();
        match checks_of(f["checks"].as_array().map(Vec::as_slice).unwrap_or_default(), "agent") {
            Ok(own) => checks.extend(own),
            Err(e) => {
                out.push(json!({ "index": i, "refused": format!("{e:#}") }));
                created.push(None);
                continue;
            }
        }
        let now = now_ms();
        let mut t = Ticket {
            id: new_id("tk"),
            parent_id: Some(parent.id.clone()),
            root_id: parent.root_id.clone(),
            depth,
            title: f["title"].as_str().unwrap_or_default().trim().to_string(),
            objective: f["objective"].as_str().unwrap_or_default().trim().to_string(),
            priority: f["priority"].as_i64().unwrap_or(parent.priority).clamp(-10, 10),
            mandate_id: parent.mandate_id.clone(),
            project_id: parent.project_id.clone(),
            profile_id: member.as_ref().and_then(|m| m["profileId"].as_str().map(String::from)).or_else(|| parent.profile_id.clone()),
            runtime: member.as_ref().and_then(|m| m["runtime"].as_str().map(String::from)).unwrap_or_else(|| parent.runtime.clone()),
            model: match &member {
                Some(m) => m["model"].as_str().map(String::from),
                None => parent.model.clone(),
            },
            // The harness the mandate was approved with, its member's for a member's, as its
            // tree's rows name it. Which version its assignments run is dispatch's: the newest
            // amendment of its profile (R1.5, R2.3), if any.
            harness_version_id: member.as_ref().and_then(|m| m["harnessVersionId"].as_str().map(String::from)).or_else(|| parent.harness_version_id.clone()),
            checks: Value::Array(checks),
            trigger_id: None,
            proposed_by: a.id.clone(),
            created_at: now,
            signature: String::new(),
        };
        t.signature = sign(state, &ticket_payload(&t))?;
        db::insert_ticket(tx, &t)?;
        insert_event(tx, "ticket-created", "mros", &ticket_ids(&t), &json!({ "title": t.title, "depth": depth, "parentId": parent.id, "priority": t.priority }), Some(now), None)?;
        for d in f["dependsOn"].as_array().map(Vec::as_slice).unwrap_or_default() {
            // Only on earlier proposals of the same report, so no cycle can form.
            if let Some(Some(dep)) = d.as_u64().and_then(|d| created.get(d as usize)) {
                db::insert_dep(tx, &t.id, dep)?;
            }
        }
        if ask {
            let e = new_effect(state, "request-approval", &t, Some(&a.id), json!({ "ticketId": t.id }), "proposal", now)?;
            queue_effect(tx, &t, &e)?;
            db::insert_subscription(tx, &Subscription { id: new_id("sub"), ticket_id: t.id.clone(), source: "effect".into(), key: e.id.clone(), created_at: now, ended_at: None })?;
            set_status(state, tx, &t, "waiting", json!({ "waiting": { "kind": "proposal", "source": "effect", "key": e.id } }), "waiting for your approval of this follow-up", "engine")?;
        } else {
            set_status(state, tx, &t, "queued", json!({}), "proposed by its parent; within the mandate", "engine")?;
        }
        out.push(json!({ "index": i, "ticketId": t.id }));
        created.push(Some(t.id.clone()));
    }
    Ok(out)
}

/// Whether a turn's end state is measured (R1.2): a progress report at a clean exit, the one
/// whose diagnosis tells whether it changed anything.
pub(crate) fn measures_end(end: &End, report: Option<&Value>) -> bool {
    matches!(end, End::Exited(0)) && report.is_some_and(|r| r["kind"] == "progress")
}

/// An assignment ended: its report is recorded and the ticket moves on (done, waiting,
/// blocked, continued, retried or failed). Called once per assignment by its supervisor.
pub fn assignment_ended(state: &Shared, assignment_id: &str, end: End, report: Option<Value>, checks_run: Option<Vec<Value>>) -> Result<()> {
    let (a, ticket, mandate) = state.store.read(|c| {
        let a = verified_assignment(state, c, assignment_id)?;
        let t = verified_ticket(state, c, &a.ticket_id)?;
        let m = verified_mandate(state, c, &t.mandate_id)?;
        Ok((a, t, m))
    })?;
    if a.status == "ended" {
        return Ok(());
    }
    // Every caller's report is redacted before it is checked and stored (the watcher's already
    // was, while its tokens were armed).
    // Then scanned for credentials of any kind (S2.1): what it finds is redacted too, and
    // recorded by rule and line.
    let mut report_findings = vec![];
    // What it said it waits for through `orx exp wait` (S3.3), if anything.
    let recorded = state.store.read(|c| db::wait_of(c, &a.id)).ok().flatten();
    let report = report.map(|mut r| {
        crate::procs::redact_value(&mut r, &supervise::redaction_for(state, &a.id));
        report_findings = crate::scan::scan_value(&mut r, true);
        // A waiting report that doesn't say for what waits for what it recorded.
        if r["kind"] == "waiting" && !r["waitingFor"].is_object() {
            if let Some(w) = &recorded {
                r["waitingFor"] = w.clone();
            }
        }
        r
    });
    let checked = report.as_ref().map(check_report);
    let usage = json!({ "durationMs": a.started_at.map(|s| now_ms() - s) });
    let mut outcome = ended_as(&end, checked.as_ref(), recorded.is_some());
    // What it waits for, when it ended its turn after `orx exp wait` (`ended_as`).
    let waits = recorded.filter(|_| outcome == "waiting");
    let good = checked.as_ref().and_then(|c| c.as_ref().ok()).filter(|_| matches!(end, End::Exited(0)));
    let artifacts = good.map(|r| keep_artifacts(&a, &ticket, r["artifacts"].as_array().map(Vec::as_slice).unwrap_or_default())).unwrap_or_default();
    // Its completion checks, run on the workspace it left (`completion_checks`). On a ready turn
    // one that failed is the agent's, and one MROS couldn't run is not, and stops the ticket for
    // you. On any other turn that ends its attempt, its task criteria were measured all the same,
    // and they never change where its ticket goes (the R1 revision).
    let measure = measure_of(&outcome);
    let measured = checks_run.is_some();
    let mut check_results = match measure {
        Measure::All => checks_run.unwrap_or_else(|| unrun(&ticket)),
        Measure::Task => checks_run.unwrap_or_default().into_iter().filter(crate::criteria::is_task_criterion).collect(),
        Measure::Not(_) => vec![],
    };
    // What its checks found (a judge's reasons, a command's output) is redacted and scanned
    // before anything of it is kept: its report, its status, its notices.
    if !check_results.is_empty() {
        let mut found = Value::Array(check_results);
        crate::procs::redact_value(&mut found, &supervise::redaction_for(state, &a.id));
        crate::scan::scan_value(&mut found, true);
        check_results = found.as_array().cloned().unwrap_or_default();
    }
    // The trusted record of its task criteria, whatever it reported (`crate::criteria`).
    let criteria = crate::criteria::body(
        &a.id,
        &ticket.id,
        &outcome,
        match measure {
            Measure::All => Ok(check_results.as_slice()),
            Measure::Task if measured => Ok(check_results.as_slice()),
            Measure::Task => Err("MROS didn't measure them"),
            Measure::Not(why) => Err(why),
        },
        now_ms(),
    );
    // Only a ready turn's checks decide its flow.
    if measure != Measure::All {
        check_results.clear();
    }
    let failed = check_results.iter().find(|r| r["result"] == "failed").cloned();
    let unavailable = check_results.iter().find(|r| r["result"] == "unavailable").cloned();
    let independent = failed.is_none() && unavailable.is_none() && check_results.iter().any(|r| r["by"] == "mandate");
    if outcome == "ready" && failed.is_some() {
        outcome = "check-failed".into();
    } else if outcome == "ready" && unavailable.is_some() {
        outcome = "check-unavailable".into();
    }
    let check_said = |r: &Option<Value>| r.as_ref().map(|r| format!("{} ({})", crate::checks::label(r), r["detail"].as_str().unwrap_or_default())).unwrap_or_default();
    let planned = good.map(|r| plan_requests(state, &ticket, &mandate, &a.id, r)).unwrap_or_default();
    let reason = match (&end, &checked) {
        (End::StartFailed(e), _) => format!("it could not start: {e}"),
        (End::Cancelled, _) => "stopped by you".into(),
        (End::OutOfTime, _) => "it ran past its time limit".into(),
        (End::OverCap(why), _) => why.clone(),
        (End::Interrupted, _) => "it ended while MROS was not running, without an exit status".into(),
        (End::Exited(code), _) if *code != 0 => format!("its runtime exited with status {code}"),
        (_, Some(Err(e))) => format!("its report was not valid: {e:#}"),
        (_, None) => "it ended without a report".into(),
        _ if outcome == "check-failed" => format!("a completion check failed: {}", check_said(&failed)),
        _ if outcome == "check-unavailable" => format!("a completion check couldn't run: {}", check_said(&unavailable)),
        (_, Some(Ok(r))) => r["reason"].as_str().filter(|s| !s.is_empty()).or(r["summary"].as_str()).unwrap_or("").to_string(),
    };
    let now = now_ms();
    let finished = state.store.write(|tx| {
        if !db::end_assignment(tx, &a.id, &outcome, &usage, now)? {
            return Ok(None);
        }
        let ids = assignment_ids(&ticket, &a);
        insert_event(tx, "assignment-ended", "mros", &ids, &json!({ "outcome": outcome, "attempt": a.attempt }), Some(now), None)?;
        let mut criteria = criteria.clone();
        criteria["outcome"] = json!(outcome);
        crate::criteria::record(state, tx, &criteria)?;
        if criteria["measured"] == true && measure == Measure::Task {
            let count = |v: &str| criteria["criteria"].as_array().into_iter().flatten().filter(|r| r["result"] == v).count();
            insert_event(tx, "criteria-measured", "mros", &ids, &json!({ "outcome": outcome, "passed": count("passed"), "failed": count("failed"), "unavailable": count("unavailable") }), Some(now), None)?;
        }
        if !check_results.is_empty() {
            let count = |v: &str| check_results.iter().filter(|r| r["result"] == v).count();
            insert_event(tx, "checks-run", "mros", &ids, &json!({ "passed": count("passed"), "failed": count("failed"), "unavailable": count("unavailable") }), Some(now), None)?;
        }
        // Paused or cancelled while it ran: that status stands, and nothing it asked for happens.
        let still_running = current_status(state, tx, &ticket.id)?.is_some_and(|s| s.status == "running" && s.detail["assignment"] == a.id);
        let mut requests = vec![];
        let mut mros_notes = vec![];
        let mut reused = vec![];
        for (i, p) in planned.iter().enumerate() {
            match p {
                Ok(_) if !still_running => mros_notes.push(json!({ "request": i, "refused": "the ticket was paused or cancelled" })),
                Ok(Planned { existing: Some(id), .. }) => match db::effect(tx, id)? {
                    Some(e) => {
                        reused.push(json!({ "request": i, "effect": e.id, "note": "the run this turn already asked for with orx exp run" }));
                        requests.push(e);
                    }
                    None => mros_notes.push(json!({ "request": i, "refused": "the run it names is gone" })),
                },
                Ok(p) => {
                    let e = new_effect(state, &p.kind, &ticket, Some(&a.id), p.body.clone(), &p.key, now)?;
                    queue_effect(tx, &ticket, &e)?;
                    requests.push(e);
                }
                Err(r) => {
                    mros_notes.push(json!({ "request": i, "refused": r.text, "why": r.why }));
                    if let Some(why) = r.why {
                        insert_event(tx, "run-refused", "mros", &ids, &json!({ "why": why, "reason": r.text, "request": i }), Some(now), None)?;
                    }
                }
            }
        }
        let proposals = match good {
            Some(r) if still_running => propose_children(state, tx, &ticket, &mandate, &a, r)?,
            _ => vec![],
        };
        if !proposals.is_empty() {
            insert_event(tx, "follow-ups-proposed", "mros", &ids, &json!({ "count": proposals.len() }), Some(now), None)?;
        }
        match &checked {
            Some(Ok(r)) => {
                let mut body = r.clone();
                body["artifacts"] = Value::Array(artifacts.clone());
                body["checks"] = Value::Array(check_results.clone());
                body["mros"] = json!({ "refusedRequests": mros_notes, "requests": requests.iter().map(|e| &e.id).collect::<Vec<_>>(), "sameAsOrx": reused, "followUps": proposals });
                db::insert_report(tx, &Report { id: new_id("rp"), assignment_id: a.id.clone(), ticket_id: ticket.id.clone(), kind: r["kind"].as_str().unwrap_or_default().into(), body, source: "agent".into(), at: now })?;
                insert_event(tx, "report-recorded", "agent", &ids, &json!({ "kind": r["kind"], "summary": r["summary"] }), Some(now), None)?;
                if !report_findings.is_empty() {
                    insert_event(tx, "credential-found", "mros", &ids, &json!({ "where": "report", "rules": report_findings.iter().map(|(r, _)| r).collect::<Vec<_>>(), "count": report_findings.len() }), Some(now), None)?;
                }
                // A flagged artifact is kept as the agent wrote it, and you are told.
                for f in artifacts.iter().filter(|f| f["flagged"] == true) {
                    insert_event(tx, "credential-found", "mros", &ids, &json!({ "where": "artifact", "path": f["path"], "rules": f["findings"].as_array().map(|x| x.iter().map(|y| y["rule"].clone()).collect::<Vec<_>>()) }), Some(now), None)?;
                    let e = new_effect(state, "notify", &ticket, Some(&a.id), json!({ "reason": format!("“{}”: the artifact {} holds what looks like a credential; MROS keeps it flagged and sends it nowhere", ticket.title, f["path"].as_str().unwrap_or("")) }), &format!("credential|{}|{}", a.id, f["path"].as_str().unwrap_or("")), now)?;
                    queue_effect(tx, &ticket, &e)?;
                }
            }
            Some(Err(e)) => {
                db::insert_report(tx, &Report { id: new_id("rp"), assignment_id: a.id.clone(), ticket_id: ticket.id.clone(), kind: "malformed".into(), body: json!({ "reason": format!("{e:#}") }), source: "mros".into(), at: now })?;
            }
            None if waits.is_some() => {
                let body = json!({ "summary": "It ended its turn after `orx exp wait`, without a report.", "waitingFor": waits });
                db::insert_report(tx, &Report { id: new_id("rp"), assignment_id: a.id.clone(), ticket_id: ticket.id.clone(), kind: "waiting".into(), body, source: "mros".into(), at: now })?;
            }
            None => {}
        }
        if !still_running {
            return Ok(None);
        }
        // Past its mandate's expiry, nothing continues: the ticket stops here (a ready report
        // still counts), for you to decide (S3.6).
        let expired = mandate.expires_at.is_some_and(|x| now >= x);
        let status = match outcome.as_str() {
            o if expired && !matches!(o, "ready" | "dropped") => {
                let e = new_effect(state, "notify", &ticket, Some(&a.id), json!({ "reason": format!("“{}” stopped: its mandate expired", ticket.title) }), &format!("expired|{}", a.id), now)?;
                queue_effect(tx, &ticket, &e)?;
                set_status(state, tx, &ticket, "blocked", json!({ "by": "mandate", "limit": "expiry", "after": o }), EXPIRED, "engine")?
            }
            "ready" => set_status(
                state,
                tx,
                &ticket,
                "done",
                json!({ "independent": independent, "checks": check_results.len() }),
                if independent { "done, and MROS's completion checks passed" } else { "done on its own report: none of MROS's checks were the mandate's" },
                "engine",
            )?,
            "waiting" => match start_waiting(state, tx, &ticket, &mandate, &waits.clone().or_else(|| good.map(|r| r["waitingFor"].clone())).unwrap_or_default(), &requests) {
                Ok(s) => s,
                Err(e) => {
                    // Asking to wait for something it may not is a failed attempt.
                    db::set_outcome(tx, &a.id, "malformed")?;
                    retry_or_fail(state, tx, &ticket, &mandate, "malformed", &format!("its wait was refused: {e:#}"))?
                }
            },
            "blocked" => {
                let e = new_effect(state, "notify", &ticket, Some(&a.id), json!({ "reason": format!("“{}” is blocked: {reason}", ticket.title) }), &format!("blocked|{}", a.id), now)?;
                queue_effect(tx, &ticket, &e)?;
                set_status(state, tx, &ticket, "blocked", json!({ "by": "agent" }), &reason, "agent")?
            }
            "progress" => set_status(state, tx, &ticket, "queued", json!({ "continues": a.id }), "it reported progress and continues", "agent")?,
            "dropped" => set_status(state, tx, &ticket, "dropped", json!({}), &reason, "agent")?,
            // Its mandate's cap on reported usage was reached: a new attempt would be over it too.
            "over-cap" => {
                let e = new_effect(state, "notify", &ticket, Some(&a.id), json!({ "reason": format!("“{}” is blocked: {reason}", ticket.title) }), &format!("blocked|{}", a.id), now)?;
                queue_effect(tx, &ticket, &e)?;
                set_status(state, tx, &ticket, "blocked", json!({ "by": "mandate", "limit": "reported-usage" }), &reason, "engine")?
            }
            // A check MROS couldn't run: not the agent's failure, and a new attempt can't help,
            // so the ticket stops here for you, and you are told why.
            "check-unavailable" => {
                let e = new_effect(state, "notify", &ticket, Some(&a.id), json!({ "reason": format!("“{}” is blocked: {reason}", ticket.title) }), &format!("blocked|{}", a.id), now)?;
                queue_effect(tx, &ticket, &e)?;
                set_status(state, tx, &ticket, "blocked", json!({ "by": "checks" }), &reason, "engine")?
            }
            // The gateway refused one of its model calls for the mandate's dollar limit: a new
            // attempt would be refused too, so the ticket stops here, for you to decide.
            _ if spend_refused(tx, &a.id)?.is_some() => {
                let p = spend_refused(tx, &a.id)?.unwrap_or_default();
                let why = format!(
                    "its dollar limit is spent: ${:.4} of ${:.2} used, and its next model call could cost more than is left",
                    p["spentUsd"].as_f64().unwrap_or(0.0),
                    p["maxUsd"].as_f64().unwrap_or(0.0)
                );
                let e = new_effect(state, "notify", &ticket, Some(&a.id), json!({ "reason": format!("“{}” is blocked: {why}", ticket.title) }), &format!("blocked|{}", a.id), now)?;
                queue_effect(tx, &ticket, &e)?;
                set_status(state, tx, &ticket, "blocked", json!({ "by": "mandate", "limit": "usd", "after": outcome }), &why, "engine")?
            }
            _ => retry_or_fail(state, tx, &ticket, &mandate, &outcome, &reason)?,
        };
        Ok(Some(status))
    })?;
    if let Some(status) = finished {
        if FINAL.contains(&status.status.as_str()) {
            intake(state, "dependency-ended", &ticket.id, json!({ "status": status.status }))?;
            // R2.4: its research plan's next step, every time (a retried ticket ending again too).
            research_plan::after_final(state, &ticket.root_id);
        } else if blocked_by_expiry(&status) {
            // R3-STAGES (2026-12-16): its plan takes a step too, so R3's stops at the expiry.
            research_plan::after_expiry_block(state, &ticket.root_id);
        }
    }
    notify();
    emit_ticket(state, &ticket.id);
    Ok(())
}

/// How an assignment reports, as runtimes are told (S2's adapters put it in their prompt).
pub const REPORT_GUIDE: &str = "End with a report: {\"kind\": \"ready\" | \"waiting\" | \"blocked\" | \"progress\" | \"failed\" | \"dropped\", \
\"summary\": text, \"artifacts\": [paths in the workspace], \"followUps\": [{\"title\", \"objective\", \"dependsOn\": [indices], \"profile\": a member of the objective's team, when it has one}], \
\"requests\": [{\"kind\": \"start-run\", \"experimentId\"}], \"waitingFor\": {\"kind\": \"run\", \"request\": index} | {\"kind\": \"time\", \"seconds\"} | \
{\"kind\": \"human\", \"approvalId\"} | {\"kind\": \"dependency\", \"ticketId\"}, \"reason\": text}. MROS performs what you request, \
and checks your work itself: say what you did, not that it passed.";

/// What a runtime is given to work from: the ticket, the mandate it works under, what
/// earlier attempts reported, what woke it, and the recovery note when the attempt before
/// it ended without reporting.
fn input_for(state: &Shared, ticket: &Ticket, mandate: &Mandate, a: &Assignment) -> Result<Value> {
    let (reports, statuses, assignments, effects) = state.store.read(|c| Ok((db::reports_of(c, &ticket.id)?, db::statuses(c, &ticket.id)?, db::assignments_of(c, &ticket.id)?, db::effects_of(c, &ticket.id)?)))?;
    let previous = assignments.iter().filter(|x| x.attempt < a.attempt).last();
    let unreported = previous.is_some_and(|p| matches!(p.outcome.as_deref(), Some("interrupted" | "crashed" | "timed-out" | "cancelled" | "no-report" | "start-failed")));
    let woken = statuses.iter().rev().find(|s| s.status == "queued").map(|s| json!({ "detail": s.detail, "reason": s.reason }));
    let mut requests = vec![];
    for e in effects.iter().filter(|e| matches!(e.kind.as_str(), "start-run" | "test-external")) {
        let run = e.result.as_ref().and_then(|r| r["runId"].as_str()).and_then(|id| state.store.get_run(id).ok().flatten());
        requests.push(json!({
            "effect": e.id, "kind": e.kind, "status": e.status, "body": e.body,
            "run": run.map(|r| json!({ "id": r.id, "status": r.status, "exitCode": r.exit_code, "metrics": r.metrics, "failure": r.failure })),
        }));
    }
    Ok(json!({
        "schema": "mros-assignment-input/1",
        "assignment": { "id": a.id, "attempt": a.attempt },
        "ticket": { "id": ticket.id, "title": ticket.title, "objective": ticket.objective, "depth": ticket.depth, "parentId": ticket.parent_id, "checks": ticket.checks },
        "mandate": {
            "title": mandate.body["title"], "objective": mandate.body["objective"], "scope": mandate.body["scope"],
            "limits": mandate.body["limits"], "followUps": mandate.body["followUps"], "effects": mandate.body["effects"],
        },
        "recoveryNote": unreported.then_some(RECOVERY_NOTE),
        "wokenBy": woken,
        "history": reports.iter().map(|r| json!({ "kind": r.kind, "source": r.source, "summary": r.body["summary"], "artifacts": r.body["artifacts"], "at": r.at })).collect::<Vec<_>>(),
        "requests": requests,
        "report": REPORT_GUIDE,
    }))
}

/// A run ended: a trigger for any ticket waiting for it.
pub fn run_finished(state: &Shared, run_id: &str, status: &str) {
    if let Err(e) = intake(state, "run-finished", run_id, json!({ "status": status })) {
        eprintln!("mros: engine: run {run_id} finishing was not recorded: {e:#}");
    }
}

// ---- your controls

fn current_or_fail(state: &Shared, conn: &Connection, ticket_id: &str) -> Result<(Ticket, Status)> {
    let t = verified_ticket(state, conn, ticket_id)?;
    let s = current_status(state, conn, ticket_id)?.context("the ticket has no status that verifies")?;
    Ok((t, s))
}

/// Ends a ticket's assignments that never started, and returns the running ones to stop.
fn stop_assignments(tx: &Connection, ticket: &Ticket) -> Result<Vec<String>> {
    let mut running = vec![];
    for a in db::assignments_of(tx, &ticket.id)? {
        match a.status.as_str() {
            "starting" => {
                if db::end_assignment(tx, &a.id, "cancelled", &json!({}), now_ms())? {
                    insert_event(tx, "assignment-ended", "mros", &assignment_ids(ticket, &a), &json!({ "outcome": "cancelled", "attempt": a.attempt }), None, None)?;
                }
            }
            "running" => running.push(a.id),
            _ => {}
        }
    }
    Ok(running)
}

/// Pauses a ticket: no new assignment starts, and a running one is stopped (its next
/// assignment replays the ticket's history when you resume).
pub async fn pause(state: &Shared, ticket_id: &str) -> Result<Value> {
    let stop = state.store.write(|tx| {
        let (t, s) = current_or_fail(state, tx, ticket_id)?;
        if FINAL.contains(&s.status.as_str()) {
            bail!("the ticket is already {}", s.status);
        }
        if s.status == "paused" {
            return Ok(vec![]);
        }
        db::end_subscriptions_of(tx, &t.id, now_ms())?;
        db::cancel_pending_effects(tx, &t.id, now_ms())?;
        let stop = stop_assignments(tx, &t)?;
        set_status(state, tx, &t, "paused", json!({ "from": s.status }), "paused by you", "you")?;
        Ok(stop)
    })?;
    for a in &stop {
        supervise::stop(state, a).await;
    }
    emit_ticket(state, ticket_id);
    notify();
    Ok(json!({ "stopped": stop }))
}

pub fn resume(state: &Shared, ticket_id: &str) -> Result<Value> {
    state.store.write(|tx| {
        let (t, s) = current_or_fail(state, tx, ticket_id)?;
        if s.status != "paused" {
            bail!("only a paused ticket can be resumed; this one is {}", s.status);
        }
        set_status(state, tx, &t, "queued", json!({ "resumed": true }), "resumed by you", "you")?;
        Ok(())
    })?;
    notify();
    emit_ticket(state, ticket_id);
    Ok(json!({ "resumed": ticket_id }))
}

/// A failed or blocked ticket tries again, with its full number of attempts.
pub fn retry(state: &Shared, ticket_id: &str) -> Result<Value> {
    state.store.write(|tx| retry_in(state, tx, ticket_id, "you asked it to try again"))?;
    notify();
    emit_ticket(state, ticket_id);
    Ok(json!({ "retried": ticket_id }))
}

/// `retry`'s change, in the caller's transaction, saying why: R3's resume retries the tickets its
/// continuation's expiry blocked this way (`docs/R3-STAGES.md`, 2026-12-16).
pub(super) fn retry_in(state: &Shared, tx: &Connection, ticket_id: &str, reason: &str) -> Result<()> {
    let (t, s) = current_or_fail(state, tx, ticket_id)?;
    if !matches!(s.status.as_str(), "failed" | "blocked") {
        bail!("only a failed or blocked ticket can be retried; this one is {}", s.status);
    }
    let from = db::assignments_of(tx, &t.id)?.len() as i64;
    set_status(state, tx, &t, "queued", json!({ "retriesFrom": from }), reason, "you")?;
    Ok(())
}

/// Cancels a ticket and everything under it: assignments stopped, runs it started
/// cancelled, effects not yet delivered dropped.
pub async fn cancel(state: &Shared, ticket_id: &str) -> Result<Value> {
    let (stop, runs, cancelled) = state.store.write(|tx| {
        let top = verified_ticket(state, tx, ticket_id)?;
        let tree = db::tree(tx, &top.root_id)?;
        let mut under = vec![top.id.clone()];
        let mut changed = true;
        while changed {
            changed = false;
            for t in &tree {
                if t.parent_id.as_ref().is_some_and(|p| under.contains(p)) && !under.contains(&t.id) {
                    under.push(t.id.clone());
                    changed = true;
                }
            }
        }
        let (mut stop, mut runs, mut cancelled) = (vec![], vec![], vec![]);
        for id in &under {
            let Ok((t, s)) = current_or_fail(state, tx, id) else { continue };
            if FINAL.contains(&s.status.as_str()) {
                continue;
            }
            db::end_subscriptions_of(tx, &t.id, now_ms())?;
            db::cancel_pending_effects(tx, &t.id, now_ms())?;
            stop.extend(stop_assignments(tx, &t)?);
            runs.extend(db::runs_started_by(tx, &t.id)?);
            let reason = if t.id == top.id { "cancelled by you" } else { "cancelled with the ticket it belongs to" };
            set_status(state, tx, &t, "cancelled", json!({}), reason, "you")?;
            cancelled.push(t.id.clone());
        }
        Ok((stop, runs, cancelled))
    })?;
    for a in &stop {
        supervise::stop(state, a).await;
    }
    for r in &runs {
        let _ = crate::runs::cancel(state, r).await;
    }
    for t in &cancelled {
        emit_ticket(state, t);
        let _ = intake(state, "dependency-ended", t, json!({ "status": "cancelled" }));
    }
    // R2.4: a research plan whose stage ticket you cancelled ends.
    if !cancelled.is_empty() {
        if let Some(root) = state.store.read(|c| db::ticket(c, ticket_id))?.map(|t| t.root_id) {
            research_plan::after_final(state, &root);
        }
    }
    notify();
    Ok(json!({ "cancelled": cancelled, "stopped": stop, "runsCancelled": runs }))
}

/// You revoked an approval: if it granted a mandate, every open ticket under it is blocked,
/// its running assignments are stopped and the runs it started are cancelled.
pub async fn approval_revoked(state: &Shared, approval_id: &str) -> Result<Value> {
    let Some(mandate) = state.store.read(|c| db::mandate_by_approval(c, approval_id))? else { return Ok(json!({})) };
    let (stop, runs, blocked) = state.store.write(|tx| {
        let (mut stop, mut runs, mut blocked) = (vec![], vec![], vec![]);
        for t in db::tickets_of_mandate(tx, &mandate.id)? {
            let Ok((t, s)) = current_or_fail(state, tx, &t.id) else { continue };
            if FINAL.contains(&s.status.as_str()) {
                continue;
            }
            db::end_subscriptions_of(tx, &t.id, now_ms())?;
            db::cancel_pending_effects(tx, &t.id, now_ms())?;
            stop.extend(stop_assignments(tx, &t)?);
            runs.extend(db::runs_started_by(tx, &t.id)?);
            set_status(state, tx, &t, "blocked", json!({ "revoked": true }), "you revoked its mandate", "you")?;
            blocked.push(t.id.clone());
        }
        Ok((stop, runs, blocked))
    })?;
    for a in &stop {
        supervise::stop(state, a).await;
    }
    for r in &runs {
        let _ = crate::runs::cancel(state, r).await;
    }
    for t in &blocked {
        emit_ticket(state, t);
    }
    notify();
    Ok(json!({ "blocked": blocked, "stopped": stop }))
}

/// Whether the approval that granted a mandate was revoked since (read inside a transaction).
fn revoked(state: &Shared, conn: &Connection, mandate: &Mandate) -> Result<bool> {
    Ok(db::approval_status(conn, &mandate.approval_id)?.as_deref() == Some("revoked") || integrity::revoked(&state.secrets).contains(&mandate.approval_id))
}

// ---- views

fn status_view(state: &Shared, conn: &Connection, t: &Ticket) -> Result<Value> {
    let verified = verifies(state, &ticket_payload(t), &t.signature);
    let statuses = db::statuses(conn, &t.id)?;
    let current = statuses.iter().rev().find(|s| verifies(state, &status_payload(s), &s.signature));
    // I1.2b: a status row newer than the current one, which fails its signature.
    let newer_changed = statuses.last().map(|s| s.id.as_str()) != current.map(|s| s.id.as_str());
    Ok(json!({
        "ticket": t, "verified": verified, "status": current.map(|s| &s.status), "statusDetail": current.map(|s| &s.detail),
        "reason": current.map(|s| &s.reason), "statusAt": current.map(|s| s.at),
        "dependsOn": db::deps(conn, &t.id)?,
        "facts": crate::facts::of_ticket(verified, &t.proposed_by, current.map(|s| s.actor.as_str()), newer_changed),
    }))
}

/// I1.2b: what a list of every ticket is narrowed to.
#[derive(Debug, Default)]
pub struct TicketQuery {
    pub status: Option<String>,
    pub profile: Option<String>,
    pub objective: Option<String>,
    pub runtime: Option<String>,
    pub text: Option<String>,
    pub since: Option<i64>,
    pub until: Option<i64>,
    /// Sorted by its newest status, not its creation.
    pub updated: bool,
    pub cursor: Option<String>,
    pub limit: i64,
}

/// I1.2b: every ticket, roots and follow-ups, narrowed by `q`, newest first, a page at a time. The
/// cursor is a keyset on the sort key and the row, so paging never skips or repeats a ticket.
pub fn list_all(state: &Shared, q: &TicketQuery) -> Result<Value> {
    let key = if q.updated { "upd" } else { "created_at" };
    let base = "SELECT t.rowid AS rid, t.id AS id, t.created_at AS created_at, COALESCE(s.at, t.created_at) AS upd FROM tickets t \
        LEFT JOIN ticket_status s ON s.rowid = (SELECT s2.rowid FROM ticket_status s2 WHERE s2.ticket_id = t.id ORDER BY s2.at DESC, s2.rowid DESC LIMIT 1) \
        WHERE (?1 IS NULL OR s.status = ?1) AND (?2 IS NULL OR t.profile_id = ?2) AND (?3 IS NULL OR t.root_id = ?3) AND (?4 IS NULL OR t.runtime = ?4) \
        AND (?5 IS NULL OR t.title LIKE ?5 ESCAPE '\\' OR t.objective LIKE ?5 ESCAPE '\\') AND (?6 IS NULL OR t.created_at >= ?6) AND (?7 IS NULL OR t.created_at < ?7)";
    let like = q.text.as_ref().filter(|t| !t.is_empty()).map(|t| format!("%{}%", t.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_")));
    let cursor = match q.cursor.as_deref() {
        Some(c) => {
            let (k, rid) = c.split_once(':').context("a cursor is the one a page gave")?;
            (Some(k.parse::<i64>().context("a cursor is the one a page gave")?), Some(rid.parse::<i64>().context("a cursor is the one a page gave")?))
        }
        None => (None, None),
    };
    let limit = q.limit.clamp(1, 500);
    state.store.read(|c| {
        let filters = rusqlite::params![q.status, q.profile, q.objective, q.runtime, like, q.since, q.until];
        let count: i64 = c.query_row(&format!("SELECT COUNT(*) FROM ({base})"), filters, |r| r.get(0))?;
        let sql = format!("SELECT id, {key}, rid FROM ({base}) WHERE (?8 IS NULL OR {key} < ?8 OR ({key} = ?8 AND rid < ?9)) ORDER BY {key} DESC, rid DESC LIMIT ?10");
        let mut st = c.prepare(&sql)?;
        let rows = st
            .query_map(rusqlite::params![q.status, q.profile, q.objective, q.runtime, like, q.since, q.until, cursor.0, cursor.1, limit], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?, r.get::<_, i64>(2)?)))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let mut out = vec![];
        for (id, _, _) in &rows {
            let t = db::ticket(c, id)?.with_context(|| format!("ticket {id} vanished"))?;
            out.push(status_view(state, c, &t)?);
        }
        let next = if rows.len() as i64 == limit { rows.last().map(|(_, k, rid)| format!("{k}:{rid}")) } else { None };
        Ok(json!({ "tickets": out, "next": next, "count": count, "sort": if q.updated { "updated" } else { "created" } }))
    })
}

/// Your objectives (root tickets), newest first, each with its tree's counts.
pub fn list(state: &Shared, limit: i64) -> Result<Value> {
    state.store.read(|c| {
        let mut out = vec![];
        for root in db::roots(c, limit)? {
            let tree = db::tree(c, &root.id)?;
            let mut counts = serde_json::Map::new();
            for t in &tree {
                let s = current_status(state, c, &t.id)?.map(|s| s.status).unwrap_or_else(|| "unknown".into());
                let n = counts.get(&s).and_then(Value::as_i64).unwrap_or(0);
                counts.insert(s, json!(n + 1));
            }
            let mut v = status_view(state, c, &root)?;
            v["tree"] = json!({ "tickets": tree.len(), "statuses": counts });
            out.push(v);
        }
        Ok(json!({ "objectives": out }))
    })
}

/// I1.2b: a ticket's effects, each with whether it verifies and its facts: its card's
/// authorization where the card verifies; one whose outcome MROS can't check is open.
fn effects_view(state: &Shared, c: &Connection, ticket_id: &str) -> Result<Vec<Value>> {
    let effects = db::effects_of(c, ticket_id)?;
    let ids: std::collections::BTreeSet<String> = effects.iter().filter_map(|e| e.approval_id.clone()).collect();
    let cards = crate::facts::verified_cards(state, c, &ids);
    Ok(effects
        .iter()
        .map(|e| {
            let ok = verifies(state, &effect_payload(e), &e.signature);
            let standing = if !ok { "changed-outside-mros" } else if e.status == "uncertain" { "open" } else { "settled" };
            let authorization = match &e.approval_id {
                Some(a) if cards.contains(a) => json!({ "by": "your-card", "approval": a }),
                _ => json!({ "by": "mros-rules" }),
            };
            let mut v = json!(e);
            v["verified"] = json!(ok);
            v["facts"] = crate::facts::of_row("mros", &[], standing, authorization);
            if e.status == "uncertain" {
                v["facts"]["why"] = json!("MROS can't check whether it happened");
            }
            v
        })
        .collect())
}

/// One ticket with its whole tree, mandate, history, assignments, reports, effects and events.
pub fn detail(state: &Shared, id: &str) -> Result<Value> {
    let (t, view) = state.store.read(|c| {
        let t = db::ticket(c, id)?.with_context(|| format!("ticket {id} not found"))?;
        let mandate = db::mandate(c, &t.mandate_id)?;
        let tree = db::tree(c, &t.root_id)?.iter().map(|x| status_view(state, c, x)).collect::<Result<Vec<_>>>()?;
        // I1.11 (I1-R1): each turn with its facts: MROS's record of a turn it ran, open while it
        // runs, done under the objective's card where the card verifies.
        let card = mandate.as_ref().map(|m| m.approval_id.clone()).filter(|a| crate::facts::verified_cards(state, c, &[a.clone()].into_iter().collect()).contains(a));
        let card = card.map(|a| json!({ "by": "your-card", "approval": a })).unwrap_or(Value::Null);
        let turns: Vec<Value> = db::assignments_of(c, &t.id)?
            .into_iter()
            .map(|a| {
                let ok = verified_assignment(state, c, &a.id).is_ok();
                let standing = if !ok { "changed-outside-mros" } else if matches!(a.status.as_str(), "queued" | "running") { "open" } else { "settled" };
                let mut v = json!(a);
                v["facts"] = crate::facts::of_row("mros", &[], standing, card.clone());
                v
            })
            .collect();
        let view = json!({
            "ticket": status_view(state, c, &t)?,
            "mandate": mandate.as_ref().map(|m| json!({ "mandate": m, "verified": verifies(state, &mandate_payload(m), &m.signature) })),
            // R2.10: what you approved adding to it since, each with whether it verifies.
            "extensions": match &mandate { Some(m) => extend::view(state, c, &m.id)?, None => json!([]) },
            // R3.6: its continuation into R3, if it has one.
            "continuation": match &mandate { Some(m) => continuation::view(state, c, &m.id)?, None => Value::Null },
            "tree": tree,
            // I1.2b: each row with its facts.
            "history": db::statuses(c, &t.id)?.iter().map(|s| {
                let ok = verifies(state, &status_payload(s), &s.signature);
                let reason = if ok { crate::facts::origin_of_actor(&s.actor) } else { "unknown" };
                json!({ "status": s, "verified": ok, "facts": crate::facts::of_row("mros", &[("reason", reason)], if ok { "settled" } else { "changed-outside-mros" }, Value::Null) })
            }).collect::<Vec<_>>(),
            "assignments": turns,
            "reports": db::reports_of(c, &t.id)?.iter().map(|r| {
                let mut v = json!(r);
                v["facts"] = crate::facts::of_row(if r.source == "agent" { "agent" } else { "mros" }, &[], "settled", Value::Null);
                v
            }).collect::<Vec<_>>(),
            "effects": effects_view(state, c, &t.id)?,
            "subscriptions": db::subscriptions_of(c, &t.id)?.iter().map(|x| {
                let mut v = json!(x);
                v["facts"] = crate::facts::of_row("mros", &[], "settled", Value::Null);
                v
            }).collect::<Vec<_>>(),
            "triggers": db::triggers_for_ticket(c, &t.id)?.iter().map(|x| {
                let mut v = json!(x);
                v["facts"] = crate::facts::of_row(if x.source == "objective" { "you" } else { "mros" }, &[], "settled", Value::Null);
                v
            }).collect::<Vec<_>>(),
        });
        Ok((t, view))
    })?;
    let mut view = view;
    // R1.5: the version its new assignments run, and each amendment of its objective.
    view["harness"] = amend::view(state, &t)?;
    let mut events = state.store.find_events(&crate::store::EventFilter { ticket_id: Some(&t.id), limit: 200, ..Default::default() })?;
    // I1.1c: each event's facts, assigned as it is read.
    state.store.read(|c| {
        crate::facts::of_events(state, c, &mut events);
        Ok(())
    })?;
    view["events"] = json!(events);
    view["workspace"] = json!(crate::workspaces::record(&crate::workspaces::path_of(&engine_dir(), &t.id)));
    Ok(view)
}

/// Fetches a ticket's branch into its project, as `mros/<ticket>`, when you ask: never
/// forcing, never merging, and naming what on the branch would configure or run
/// something when you use the project.
pub async fn fetch_branch(state: &Shared, ticket_id: &str) -> Result<Value> {
    let ticket = state.store.read(|c| verified_ticket(state, c, ticket_id))?;
    let status = state.store.read(|c| current_status(state, c, ticket_id))?.map(|s| s.status).unwrap_or_default();
    if status == "running" {
        bail!("it is running; fetch its branch once it stops");
    }
    let project_id = ticket.project_id.as_deref().context("this ticket has no project")?;
    let project = state.store.get_project(project_id)?.context("its project is gone")?;
    let ws = crate::workspaces::path_of(&engine_dir(), &ticket.id);
    let record = crate::workspaces::record(&ws).filter(|w| w.kind == "clone").context("its workspace is not a clone of the project")?;
    let flagged = crate::workspaces::flagged(&ws, record.project_base.as_deref(), &ticket.id).await?;
    let commit = crate::workspaces::fetch_into_project(Path::new(&project.path), &ws, &ticket.id).await?;
    let branch = crate::workspaces::branch(&ticket.id);
    let ids = EventIds { project_id: Some(project_id.to_string()), ticket_id: Some(ticket.id.clone()), ..Default::default() };
    let payload = json!({ "branch": branch, "commit": commit, "count": flagged.len(), "summary": flagged.join(", ") });
    state.store.write(|tx| insert_event(tx, "branch-fetched", "you", &ids, &payload, None, None))?;
    Ok(json!({ "branch": branch, "commit": commit, "flagged": flagged }))
}

fn max_workers(state: &Shared) -> u64 {
    state.store.get_setting("engine").ok().flatten().and_then(|v| v["maxWorkers"].as_u64()).unwrap_or(2).clamp(1, 8)
}

pub fn set_max_workers(state: &Shared, n: u64) -> Result<()> {
    if !(1..=8).contains(&n) {
        bail!("maxWorkers must be between 1 and 8");
    }
    state.store.set_setting("engine", &json!({ "maxWorkers": n }))?;
    notify();
    Ok(())
}

/// The engine as it stands: its slots, its queue, when it next wakes and its runtimes.
pub fn view(state: &Shared) -> Result<Value> {
    let (active, next, queued, waiting) = state.store.read(|c| Ok((db::active_assignments(c)?, db::next_effect_at(c)?, db::tickets_in(c, "queued")?.len(), db::tickets_in(c, "waiting")?.len())))?;
    Ok(json!({
        "maxWorkers": max_workers(state), "active": active, "queued": queued, "waiting": waiting, "nextWakeAt": next,
        "passes": passes(), "runtimes": crate::runtimes::list(), "policy": ensure_policy(state)?,
    }))
}

// ---- recovery

/// At startup: finish grants MROS stopped in the middle of, adopt or finish assignments,
/// and settle effects that were being delivered (an effect that cannot be checked is
/// never repeated: it is marked uncertain and reported). Then the dispatcher starts.
pub async fn recover(state: &Shared) -> Result<Value> {
    ensure_policy(state)?;
    // Approving a mandate is the go-ahead: one MROS stopped before granting (approved, maybe
    // already marked used, but with no mandate) is granted now.
    let mut granted = 0;
    for a in state.store.approvals_of_kind(MANDATE_KIND)? {
        let ungranted = a.status == "approved" && state.store.read(|c| db::mandate_by_approval(c, &a.id))?.is_none();
        if ungranted && grant_mandate(state, &a.id).is_ok() {
            granted += 1;
        }
    }
    // R3.6: a continuation approved before MROS stopped, and never applied: applied now.
    let _ = continuation::recover(state);
    let (adopted, finished) = supervise::recover(state).await?;
    let mut uncertain = 0;
    let mut redelivered = 0;
    for e in state.store.read(|c| db::effects_in(c, "delivering"))? {
        if dispatch::idempotent(&e.kind) {
            state.store.write(|tx| db::move_effect(tx, &e.id, "delivering", "pending", None, None, now_ms()))?;
            redelivered += 1;
        } else {
            uncertain += 1;
            let ticket = e.ticket_id.as_deref().and_then(|t| state.store.read(|c| db::ticket(c, t)).ok().flatten());
            state.store.write(|tx| {
                db::move_effect(tx, &e.id, "delivering", "uncertain", Some(&json!({ "why": "MROS stopped while delivering it; it is not repeated, since it cannot be checked" })), None, now_ms())?;
                if let Some(t) = &ticket {
                    insert_event(tx, "effect-uncertain", "mros", &ticket_ids(t), &json!({ "kind": e.kind, "effect": e.id }), None, None)?;
                    let n = new_effect(state, "notify", t, None, json!({ "reason": format!("MROS stopped while performing {} for “{}”; check whether it happened", e.kind, t.title) }), &format!("uncertain|{}", e.id), now_ms())?;
                    queue_effect(tx, t, &n)?;
                }
                Ok(())
            })?;
        }
    }
    // R2.4: every research plan that hasn't ended takes its next step.
    let plans = research_plan::recover(state).unwrap_or_else(|e| {
        eprintln!("mros: engine: research plans not recovered: {e:#}");
        0
    });
    Ok(json!({ "granted": granted, "adopted": adopted, "finished": finished, "redelivered": redelivered, "uncertain": uncertain, "plans": plans }))
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_approval_card_says_who_works_whose_account_it_uses_and_what_sees_its_queries() {
        let mut body = json!({
            "runtime": "codex", "limits": serde_json::to_value(Limits::default()).unwrap(), "effects": ["start-run:local"], "followUps": "auto",
            "expiresAt": 7_200_000, "requestedAt": 0, "profileName": "Novelty Analyst", "harnessVersionId": "hv_1", "harnessVersionName": "Novelty Analyst v2",
            "projectName": "intrinsic-motivation", "model": "gpt-5.5",
        });
        let card = mandate_detail(&body);
        for want in [
            "Codex runs on your own sign-in", "MROS knows its usage only as Codex reports it", "It works in the project “intrinsic-motivation”, on a clone of its last commit, with the model gpt-5.5.",
            "It works as the Novelty Analyst profile, on its harness version “Novelty Analyst v2” (hv_1)", "No literature service sees its queries", "up to 20 experiments and request 10 runs",
        ] {
            assert!(card.contains(want), "{want:?} in {card}");
        }
        // The literature services it ticked, each with the hosts that would see its queries.
        body["effects"] = json!(["start-run:local", "literature:biorxiv", "literature:alphaxiv"]);
        let card = mandate_detail(&body);
        for want in [
            "These literature services would see its agents' search queries, at most 50 in all, each sent by MROS itself",
            "bioRxiv (api.openalex.org, api.biorxiv.org;",
            "alphaXiv (api.alphaxiv.org, www.alphaxiv.org; run by alphaXiv, the makers of OpenResearch",
            "It may also: start-run:local.",
        ] {
            assert!(card.contains(want), "{want:?} in {card}");
        }
        assert!(!card.contains("OpenAlex (") && !card.contains("PubMed") && !card.contains("No literature service"), "only the ticked services: {card}");
        body["effects"] = json!([]);
        body["runtime"] = json!("opencode");
        body["profileName"] = Value::Null;
        body["projectName"] = Value::Null;
        body["model"] = Value::Null;
        let card = mandate_detail(&body);
        assert!(card.contains("OpenCode's model calls go through MROS's gateway") && card.contains("as no profile") && !card.contains("sign-in"), "{card}");
        assert!(card.contains("It works on no project, in an empty folder, with the runtime's default model."), "{card}");
    }

    #[test]
    fn a_mandate_from_before_agent_experiments_allows_none() {
        // As S2 signed them: every limit of the time, none for experiments.
        let old = json!({ "limits": { "usd": 0.0, "wallClockMinutes": 240, "assignmentMinutes": 30, "maxAssignments": 12, "maxDepth": 3, "maxChildren": 8, "maxWorkers": 1, "maxAttempts": 3, "retryBaseSeconds": 30, "reportedTokens": 2_000_000, "reportedUsd": 10.0 } });
        let l = Limits::in_body(&old);
        assert_eq!((l.max_experiments, l.max_assignments), (0, 12), "the card never said agents could make experiments");
        let new = json!({ "limits": serde_json::to_value(Limits::default()).unwrap() });
        assert_eq!(Limits::in_body(&new).max_experiments, 20);
        let none = json!({ "limits": { "maxExperiments": 0 } });
        assert_eq!(Limits::in_body(&none).max_experiments, 0);
    }

    use super::*;

    #[test]
    fn the_default_policy_admits_objectives_only_with_approval_and_refuses_what_it_does_not_name() {
        let p = default_policy_body();
        assert_eq!(admission(&p, "objective"), "ask");
        assert_eq!(admission(&p, "run-finished"), "follow-up");
        assert_eq!(admission(&p, "github"), "off");
        assert_eq!(admission(&p, "something-new"), "off");
    }

    #[test]
    fn limits_are_checked_and_retries_back_off_to_a_ceiling() {
        assert!(Limits::default().check().is_ok());
        assert!(Limits { usd: 51.0, ..Limits::default() }.check().is_err());
        assert!(Limits { max_workers: 0, ..Limits::default() }.check().is_err());
        assert!(Limits { max_depth: 7, ..Limits::default() }.check().is_err());
        assert_eq!(backoff_ms(30, 1), 30_000);
        assert_eq!(backoff_ms(30, 2), 60_000);
        assert_eq!(backoff_ms(30, 3), 120_000);
        assert_eq!(backoff_ms(600, 9), 1_800_000);
    }

    #[test]
    fn a_command_that_fails_leaves_none_of_its_effects_or_events() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("mros.db")).unwrap();
        let effect = Effect {
            id: "ef_test".into(),
            kind: "start-run".into(),
            ticket_id: Some("tk_test".into()),
            assignment_id: None,
            body: json!({}),
            status: "pending".into(),
            attempts: 0,
            next_at: 0,
            approval_id: None,
            result: None,
            created_at: 0,
            updated_at: 0,
            signature: "unsigned".into(),
        };
        let command = |fail: bool| {
            store.write(|tx| {
                assert!(db::insert_effect(tx, &effect)?);
                insert_event(tx, "effect-queued", "mros", &EventIds::default(), &json!({ "kind": "start-run" }), None, None)?;
                if fail {
                    bail!("the command fails after writing them");
                }
                Ok(())
            })
        };
        assert!(command(true).is_err());
        assert!(store.read(|c| db::due_effects(c, i64::MAX, 10)).unwrap().is_empty(), "no effect is left to deliver");
        assert!(store.list_events(None, None, Some("effect-queued"), None, 10).unwrap().is_empty(), "and no event says it was");
        command(false).unwrap();
        assert_eq!(store.read(|c| db::due_effects(c, i64::MAX, 10)).unwrap().len(), 1);
        assert_eq!(store.list_events(None, None, Some("effect-queued"), None, 10).unwrap().len(), 1);
    }

    #[test]
    fn a_workspace_path_cannot_leave_the_workspace() {
        let tmp = tempfile::tempdir().unwrap();
        let (ws, outside) = (tmp.path().join("ws"), tmp.path().join("outside"));
        std::fs::create_dir_all(ws.join("out")).unwrap();
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::write(ws.join("out/result.txt"), "ok").unwrap();
        std::fs::write(outside.join("secret"), "no").unwrap();
        std::os::unix::fs::symlink(&outside, ws.join("linked")).unwrap();
        std::os::unix::fs::symlink(outside.join("secret"), ws.join("file-link")).unwrap();
        std::os::unix::fs::symlink(ws.join("out/result.txt"), ws.join("inner-link")).unwrap();
        assert!(inside(&ws, "out/result.txt").is_some());
        assert!(inside(&ws, "inner-link").is_some(), "a link that stays inside is fine");
        assert!(inside(&ws, "linked/secret").is_none(), "a linked directory leads outside");
        assert!(inside(&ws, "file-link").is_none(), "a linked file outside");
        assert!(inside(&ws, "../outside/secret").is_none());
        assert!(inside(&ws, "out").is_none(), "a directory is not a file");
        assert!(inside(&ws, "missing.txt").is_none());
    }

    #[test]
    fn reports_are_bounded_and_checked() {
        assert!(check_report(&json!({ "kind": "ready", "artifacts": ["out/a.txt"] })).is_ok());
        assert!(check_report(&json!({ "kind": "ready", "artifacts": ["../secret"] })).is_err());
        assert!(check_report(&json!({ "kind": "waiting" })).is_err());
        assert!(check_report(&json!({ "kind": "done" })).is_err());
        let long = "x".repeat(5_000);
        assert_eq!(check_report(&json!({ "kind": "progress", "summary": long })).unwrap()["summary"].as_str().unwrap().len(), 2_000);
        assert_eq!(trigger_id("run-finished", "run_1"), trigger_id("run-finished", "run_1"));
        assert_ne!(trigger_id("run-finished", "run_1"), trigger_id("timer", "run_1"));
    }

    /// Your decision (2026-11-06): alphaXiv is on again, as a fallback; it was off from
    /// 2026-11-04. Outside test mode (the app), a mandate that ticks it may query it, and one that
    /// doesn't still can't.
    #[test]
    fn alphaxiv_is_on_again_for_a_mandate_that_ticks_it() {
        assert!(!test_mode());
        assert!(OFF.is_empty() && off("literature:alphaxiv").is_none());
        assert!(off("literature:openalex").is_none() && off("start-run:local").is_none());
        let m = Mandate { id: "md_1".into(), approval_id: "appr_1".into(), policy_id: "pol_default".into(), body: json!({ "effects": ["literature:openalex", "literature:alphaxiv", "start-run:local"] }), created_at: 0, expires_at: None, signature: String::new() };
        assert_eq!(agent::literature_allowed(&m), vec!["openalex".to_string(), "alphaxiv".to_string()]);
        // R2.1: the query gate itself says so, not only the list of services.
        assert!(agent::literature_usable(&m, "alphaxiv") && agent::literature_usable(&m, "openalex"));
        assert!(!agent::literature_usable(&m, "pubmed"), "not ticked");
    }

    /// R3-STAGES (2026-12-16): a block by its mandate's expiry, from its status alone. Both blocks
    /// say so the same way, and a block at a ticket's start written before they did is read by its
    /// words. Every other block is no expiry block, and neither is a status that isn't a block.
    #[test]
    fn an_expiry_block_is_read_from_its_status_alone() {
        let s = |status: &str, detail: Value, reason: &str| Status { id: "ts_1".into(), ticket_id: "tk_1".into(), status: status.into(), detail, reason: reason.into(), actor: "engine".into(), at: 0, signature: String::new() };
        assert!(blocked_by_expiry(&s("blocked", json!({ "by": "mandate", "limit": "expiry", "after": "timed-out" }), EXPIRED)), "at a turn's end");
        assert!(blocked_by_expiry(&s("blocked", json!({ "by": "mandate", "limit": "expiry" }), EXPIRED)), "at its start");
        assert!(blocked_by_expiry(&s("blocked", json!({ "limit": true }), EXPIRED)), "at its start, written before");
        for (detail, reason) in [
            (json!({ "limit": true }), "its mandate's limit of 20 assignments was reached"),
            (json!({ "limit": true }), "its mandate's 900 minutes of agent time were used"),
            (json!({ "by": "agent" }), "a scripted block"),
            (json!({ "by": "mandate", "limit": "usd", "after": "failed" }), "its dollar limit is spent"),
            (json!({ "by": "mandate", "limit": "reported-usage" }), "over its cap"),
            (json!({ "by": "checks" }), "a check couldn't run"),
            (json!({ "revoked": true }), "you revoked its mandate"),
            (json!({ "dependency": "tk_2" }), "it depends on ticket tk_2, which ended as failed"),
            (json!({ "amendment": true }), "its amendment changed outside MROS"),
        ] {
            assert!(!blocked_by_expiry(&s("blocked", detail.clone(), reason)), "{detail} {reason}");
        }
        for status in ["queued", "running", "paused", "failed", "done"] {
            assert!(!blocked_by_expiry(&s(status, json!({ "by": "mandate", "limit": "expiry" }), EXPIRED)), "{status}");
        }
    }
}

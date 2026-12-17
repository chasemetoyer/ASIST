//! What an assignment's `orx` asks the engine for (S3.3, S3.4): a run of an experiment, the
//! cancelling of one, a wait, a follow-up ticket.
//!
//! - **Scope, checked where it is recorded:** in the transaction that records a request, the
//!   assignment must still be the one running its ticket, under a mandate that still holds
//!   (not expired, not revoked) and allows what it asks, within the mandate's limits.
//! - **Asked twice, done once:** a request is an effect whose idempotency key comes from its
//!   normalized arguments, so a resumed turn asking again gets what the first request got.
//! - **Delivered by the engine:** MROS, not the agent, starts or cancels the run.
use super::{db, Limits};
use crate::agent_api::Grant;
use crate::server::Shared;
use crate::store::{insert_event, now_ms, EventIds, Experiment, Run};
use anyhow::{anyhow, bail, Context, Result};
use db::{Assignment, Effect, Mandate, Ticket};
use rusqlite::Connection;
use serde_json::{json, Value};
use std::path::Path;
use std::time::Duration;

/// How long `orx exp run` and `orx exp cancel` wait for MROS to act on what they asked.
const SETTLE: Duration = Duration::from_secs(30);

/// The assignment, its ticket and its mandate, when the assignment may still act for its ticket.
pub(crate) fn scope(state: &Shared, conn: &Connection, g: &Grant) -> Result<(Assignment, Ticket, Mandate)> {
    let a = super::verified_assignment(state, conn, &g.assignment_id)?;
    if a.ticket_id != g.ticket_id || a.status != "running" {
        bail!("this assignment has ended: end your turn");
    }
    let t = super::verified_ticket(state, conn, &a.ticket_id)?;
    let s = super::current_status(state, conn, &t.id)?.context("its ticket has no status that verifies")?;
    if s.status != "running" || s.detail["assignment"] != a.id.as_str() {
        bail!("its ticket is {} now: end your turn", s.status);
    }
    let m = super::verified_mandate(state, conn, &t.mandate_id)?;
    if m.expires_at.is_some_and(|x| now_ms() >= x) {
        bail!("its mandate expired");
    }
    if super::revoked(state, conn, &m)? {
        bail!("its mandate was revoked");
    }
    Ok((a, t, m))
}

fn ids(t: &Ticket, a: &Assignment) -> EventIds {
    super::assignment_ids(t, a)
}

pub(crate) fn allows(m: &Mandate, effect: &str) -> bool {
    m.body["effects"].as_array().is_some_and(|a| a.iter().any(|e| e == effect))
}

/// Whether a ticket may run this experiment: its project's (for a ticket of one), made by you
/// or by this ticket, not archived, on a backend its mandate allows. The same rule for
/// `orx exp run` and for a report's requests.
pub(crate) fn may_run(state: &Shared, ticket: &Ticket, mandate: &Mandate, e: &Experiment) -> Result<(), String> {
    if ticket.project_id.as_deref().is_some_and(|p| p != e.project_id) {
        return Err(format!("experiment {} is in another project", e.id));
    }
    match crate::agent_experiments::origin_of(state, e) {
        Err(err) => return Err(format!("{err:#}")),
        Ok(Some(o)) if o["ticket"] != ticket.id.as_str() => return Err(format!("experiment {} was made by another ticket: run this ticket's own, or the project's", e.id)),
        _ => {}
    }
    if e.archived_at.is_some() {
        return Err(format!("experiment {} is archived", e.id));
    }
    match e.backend.as_str() {
        "modal" => Err("a ticket never starts a Modal run itself: an experiment this ticket made runs on Modal only as a sweep, on a card your user approves (`orx exp sweep <expId> --arms … --seeds …`)".into()),
        b if !allows(mandate, &format!("start-run:{b}")) => Err(format!("its mandate does not allow {b} runs")),
        _ => Ok(()),
    }
}

/// The time a run of an experiment an agent made may take: its ticket's mandate's `runMinutes`.
pub(crate) fn run_seconds(state: &Shared, ticket_id: &str) -> u64 {
    let minutes = state
        .store
        .read(|c| {
            let t = super::verified_ticket(state, c, ticket_id)?;
            let m = super::verified_mandate(state, c, &t.mandate_id)?;
            Ok(Limits::of(&m).run_minutes)
        })
        .unwrap_or_else(|_| Limits::default().run_minutes);
    // A "minute" is shortened in tests, as for every other limit.
    (minutes as i64).saturating_mul(super::minute_ms()).max(1_000) as u64 / 1_000
}

/// Seconds until the ticket's mandate expires, if it does.
pub(crate) fn seconds_left(state: &Shared, ticket_id: &str) -> Option<i64> {
    let expires = state.store.read(|c| {
        let t = super::verified_ticket(state, c, ticket_id)?;
        Ok(super::verified_mandate(state, c, &t.mandate_id)?.expires_at)
    });
    expires.ok().flatten().map(|x| (x - now_ms()) / 1_000)
}

fn effect(conn: &Connection, id: &str) -> Result<Option<Effect>> {
    db::effect(conn, id)
}

/// Waits for MROS to act on an effect: its last state within `SETTLE`, or as soon as a
/// delivery failed (the dispatcher then tries it again later).
async fn settled(state: &Shared, id: &str) -> Option<Effect> {
    let until = tokio::time::Instant::now() + SETTLE;
    loop {
        let e = state.store.read(|c| effect(c, id)).ok().flatten();
        let failed_once = |e: &Effect| e.status == "pending" && e.result.as_ref().is_some_and(|r| r["lastError"].is_string());
        if e.as_ref().is_none_or(|e| matches!(e.status.as_str(), "done" | "failed" | "cancelled" | "uncertain") || failed_once(e)) || tokio::time::Instant::now() >= until {
            return e;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

fn outcome(e: Option<Effect>) -> Value {
    match e {
        Some(e) => json!({ "effect": e.id, "status": e.status, "result": e.result }),
        None => json!({ "effect": null, "status": "unknown" }),
    }
}

/// `orx exp run`: a `start-run` effect within the mandate. Its key is the experiment and the
/// code it would run (its branch's last commit, or the project for one of the project's own),
/// so asking again for the same code returns the same run; `again` asks for one more.
pub(crate) async fn request_run(state: &Shared, g: &Grant, e: &Experiment, again: bool) -> Result<Value> {
    let out = run_requested(state, g, e, again).await;
    // Refused for uncommitted changes, or at its mandate's run limit: recorded with its cause.
    if let Err(err) = &out {
        if let Some(why) = Refused::why_of(err) {
            record_for(state, g, "run-refused", json!({ "experiment": e.id, "why": why, "reason": format!("{err:#}") }));
        }
    }
    out
}

async fn run_requested(state: &Shared, g: &Grant, e: &Experiment, again: bool) -> Result<Value> {
    let code = match crate::agent_experiments::origin_of(state, e)? {
        Some(o) => {
            let ws = Path::new(o["workspace"].as_str().unwrap_or_default());
            let branch = o["branch"].as_str().unwrap_or_default();
            if crate::agent_experiments::uncommitted(ws, branch).await {
                return Err(Refused { why: "uncommitted", message: format!("{branch} has uncommitted changes: commit first. A run uses the branch's last commit; uncommitted files never run") }.into());
            }
            crate::workspaces::rev(ws, &format!("refs/heads/{branch}")).await.with_context(|| format!("the branch {branch} is not in your workspace"))?
        }
        None => "project".to_string(),
    };
    let (id, fresh) = state.store.write(|tx| {
        let (a, t, m) = scope(state, tx, g)?;
        may_run(state, &t, &m, e).map_err(|w| anyhow!(w))?;
        let n: i64 = if again {
            tx.query_row(
                "SELECT COUNT(*) FROM effects WHERE ticket_id = ?1 AND kind = 'start-run' AND json_extract(body, '$.experimentId') = ?2 AND json_extract(body, '$.code') = ?3",
                rusqlite::params![t.id, e.id, code],
                |r| r.get(0),
            )?
        } else {
            0
        };
        let ef = super::new_effect(state, "start-run", &t, Some(&a.id), json!({ "experimentId": e.id, "code": code, "via": "orx" }), &format!("orx-run|{}|{code}|{n}", e.id), now_ms())?;
        if effect(tx, &ef.id)?.is_some() {
            return Ok((ef.id, false));
        }
        let limit = Limits::of(&m).max_runs;
        if db::runs_requested(tx, &t.root_id)? as u64 >= limit {
            return Err(Refused { why: "limit", message: format!("its mandate's limit of {limit} runs was reached") }.into());
        }
        super::queue_effect(tx, &t, &ef)?;
        Ok((ef.id, true))
    })?;
    super::notify();
    let mut out = outcome(settled(state, &id).await);
    out["fresh"] = json!(fresh);
    out["code"] = json!(code);
    Ok(out)
}

fn active(r: &Run) -> bool {
    matches!(r.status.as_str(), "queued" | "running")
}

/// The runs this ticket's effects started that are still queued or running.
fn in_flight(state: &Shared, ticket_id: &str) -> Result<Vec<Run>> {
    let ids = state.store.read(|c| db::runs_started_by(c, ticket_id))?;
    Ok(ids.into_iter().filter_map(|id| state.store.get_run(&id).ok().flatten()).filter(active).collect())
}

/// `orx exp cancel`: a `cancel-run` effect for the experiment's run in flight, when this
/// ticket started that run or made the experiment.
pub(crate) async fn cancel_run(state: &Shared, g: &Grant, e: &Experiment) -> Result<Value> {
    let run = state.store.list_runs(&e.id)?.into_iter().filter(active).max_by_key(|r| r.queued_at.unwrap_or(r.started_at)).with_context(|| format!("no run of {} is in flight", e.id))?;
    let mine = crate::agent_experiments::made_by(state, e, &g.ticket_id);
    let id = state.store.write(|tx| {
        let (a, t, _) = scope(state, tx, g)?;
        if !mine && !db::runs_started_by(tx, &t.id)?.contains(&run.id) {
            bail!("run {} was not started by this ticket", run.id);
        }
        let ef = super::new_effect(state, "cancel-run", &t, Some(&a.id), json!({ "runId": run.id, "via": "orx" }), &format!("orx-cancel|{}", run.id), now_ms())?;
        super::queue_effect(tx, &t, &ef)?;
        Ok(ef.id)
    })?;
    super::notify();
    let mut out = outcome(settled(state, &id).await);
    out["runId"] = json!(run.id);
    Ok(out)
}

/// The literature services the mandate lets its agents query (`literature:<service>`).
pub(crate) fn literature_allowed(m: &Mandate) -> Vec<String> {
    m.body["effects"].as_array().into_iter().flatten().filter_map(Value::as_str).filter(|e| super::off(e).is_none()).filter_map(|e| e.strip_prefix("literature:")).map(String::from).collect()
}

/// Whether a mandate lets its agents query `service` now: ticked, and not turned off since
/// (alphaXiv, 2026-11-04), even when a mandate made before allowed it.
pub(crate) fn literature_usable(m: &Mandate, service: &str) -> bool {
    let effect = crate::literature::effect(service);
    allows(m, &effect) && super::off(&effect).is_none()
}

/// The services this assignment may query, now.
pub(crate) fn literature_services(state: &Shared, g: &Grant) -> Result<Vec<String>> {
    state.store.read(|c| scope(state, c, g).map(|(_, _, m)| literature_allowed(&m)))
}

/// Why MROS refused a literature query or a run, as a cause R1.2's diagnosis can read (never
/// the words, which it doesn't trust): `not-allowed`, a literature service its mandate doesn't
/// tick; `limit`, its mandate's query or run limit reached; `secret`, a query that looked like
/// it held a credential or one of MROS's secrets; `uncommitted`, a run asked for on a branch
/// with uncommitted changes.
#[derive(Debug)]
pub(crate) struct Refused {
    pub why: &'static str,
    pub message: String,
}

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for Refused {}

impl Refused {
    /// The cause an error carries, when it is a refusal.
    pub(crate) fn why_of(e: &anyhow::Error) -> Option<&'static str> {
        e.downcast_ref::<Refused>().map(|r| r.why)
    }
}

/// A literature query about to leave the Mac (`crate::literature`), checked where it is
/// recorded: the assignment still running its ticket, its mandate ticking the service, and
/// within its `literatureQueries`. Recorded with its text, as the agent's.
pub(crate) fn literature_query(state: &Shared, g: &Grant, service: &str, kind: &str, text: &str) -> Result<()> {
    literature_query_with(state, g, service, kind, text, &json!({}))
}

/// The same, recording more of what was asked (R2.1: the field a search is for, its venue).
pub(crate) fn literature_query_with(state: &Shared, g: &Grant, service: &str, kind: &str, text: &str, extra: &Value) -> Result<()> {
    let s = crate::literature::service(service).context("an unknown literature service")?;
    state.store.write(|tx| {
        let (a, t, m) = scope(state, tx, g)?;
        if !literature_usable(&m, service) {
            return Err(Refused { why: "not-allowed", message: format!("{} ({}) isn't one of the literature services its mandate allows: ticking one is your choice, on a new objective", s.name, s.hosts.join(", ")) }.into());
        }
        let limit = Limits::of(&m).literature_queries;
        let used: i64 = tx.query_row(
            "SELECT COUNT(*) FROM events e JOIN tickets t ON t.id = e.ticket_id WHERE t.root_id = ?1 AND e.kind = 'literature-query'",
            [&t.root_id],
            |r| r.get(0),
        )?;
        if used as u64 >= limit {
            return Err(Refused { why: "limit", message: format!("its mandate's limit of {limit} literature queries was reached") }.into());
        }
        let mut payload = json!({ "service": service, "host": s.hosts.join(", "), "kind": kind, "query": text });
        for (k, v) in extra.as_object().into_iter().flatten() {
            payload[k] = v.clone();
        }
        insert_event(tx, "literature-query", "agent", &ids(&t, &a), &payload, None, None)?;
        Ok(())
    })
}

/// What a literature query came back with, or why it was refused before it was sent.
pub(crate) fn literature_record(state: &Shared, g: &Grant, kind: &str, payload: Value) {
    record_for(state, g, kind, payload);
}

/// One of MROS's records of what the assignment asked for, under its ids.
fn record_for(state: &Shared, g: &Grant, kind: &str, payload: Value) {
    let _ = state.store.write(|tx| {
        let (a, t, _) = scope(state, tx, g)?;
        insert_event(tx, kind, "mros", &ids(&t, &a), &payload, None, None)?;
        Ok(())
    });
}

/// What `orx exp wait` waits for.
pub(crate) enum WaitFor<'a> {
    /// The experiment's latest run.
    Experiment(&'a Experiment),
    /// The first of the runs this ticket started that are in flight.
    Runs,
}

/// `orx exp wait` (and `exp wake`): records what the assignment waits for. Its turn should end
/// now; when it ends without a report, or reporting progress, the ticket waits for it
/// (`assignment_ended`). A run that already finished needs no wait: its result is returned.
pub(crate) fn record_wait(state: &Shared, g: &Grant, target: WaitFor) -> Result<Value> {
    let body = match target {
        WaitFor::Experiment(e) => {
            if g.project_id.as_deref() != Some(e.project_id.as_str()) {
                bail!("experiment {} is not in this ticket's project", e.id);
            }
            let run = e.last_run_id.as_deref().and_then(|r| state.store.get_run(r).ok().flatten()).with_context(|| format!("experiment {} has no run to wait for: start one with `orx exp run {}`", e.id, e.id))?;
            if !active(&run) {
                return Ok(json!({ "finished": { "runId": run.id, "status": run.status, "exitCode": run.exit_code, "failure": run.failure, "metrics": run.metrics } }));
            }
            json!({ "kind": "run", "runId": run.id })
        }
        WaitFor::Runs => {
            let runs = in_flight(state, &g.ticket_id)?;
            if runs.is_empty() {
                return Ok(json!({ "drained": true }));
            }
            json!({ "kind": "runs", "runIds": runs.iter().map(|r| r.id.clone()).collect::<Vec<_>>() })
        }
    };
    state.store.write(|tx| {
        let (a, t, _) = scope(state, tx, g)?;
        db::set_wait(tx, &a.id, &t.id, &body, now_ms())?;
        let runs: Vec<&str> = body["runIds"].as_array().map(|r| r.iter().filter_map(Value::as_str).collect()).unwrap_or_else(|| body["runId"].as_str().into_iter().collect());
        let payload = json!({ "kind": body["kind"], "run": runs.join(", "), "count": runs.len() });
        insert_event(tx, "wait-recorded", "agent", &ids(&t, &a), &payload, None, None)?;
        Ok(())
    })?;
    Ok(json!({ "recorded": body }))
}

/// `orx agent spawn`: a follow-up ticket, proposed as a report's follow-up is
/// (`propose_children`: the mandate's depth and count, and your approval in "ask" mode). The
/// same proposal again (a resumed turn) returns the ticket the first one made.
pub(crate) fn spawn(state: &Shared, g: &Grant, title: &str, objective: &str, profile: Option<&str>) -> Result<Value> {
    let (title, objective) = (title.trim(), objective.trim());
    super::bounded("a follow-up's title", title, 200, true)?;
    super::bounded("a follow-up's objective", objective, 4_000, true)?;
    let out = state.store.write(|tx| {
        let (a, t, m) = scope(state, tx, g)?;
        let ask = m.body["followUps"] == "ask";
        if let Some(existing) = db::tree(tx, &t.root_id)?.into_iter().find(|x| x.parent_id.as_deref() == Some(t.id.as_str()) && x.title == title && x.objective == objective) {
            return Ok(json!({ "ticketId": existing.id, "fresh": false, "ask": ask }));
        }
        let made = super::propose_children(state, tx, &t, &m, &a, &json!({ "followUps": [ { "title": title, "objective": objective, "profile": profile } ] }))?;
        let first = made.into_iter().next().unwrap_or_default();
        if let Some(why) = first["refused"].as_str() {
            bail!("{why}");
        }
        insert_event(tx, "follow-ups-proposed", "mros", &ids(&t, &a), &json!({ "count": 1, "via": "orx" }), None, None)?;
        Ok(json!({ "ticketId": first["ticketId"], "fresh": true, "ask": ask }))
    })?;
    super::notify();
    if let Some(id) = out["ticketId"].as_str() {
        super::emit_ticket(state, id);
    }
    Ok(out)
}

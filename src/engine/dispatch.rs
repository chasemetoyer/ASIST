//! The dispatcher: one task that starts runnable tickets and delivers due effects whenever
//! something happens (`notify`) or the next effect falls due, and otherwise sleeps. Nothing
//! polls: a ticket that waits for a run, a decision or a time holds no process and makes no
//! model call until its trigger arrives.
use super::{db, End, Limits, FINAL};
use crate::server::Shared;
use crate::store::{insert_event, new_id, now_ms};
use anyhow::{anyhow, bail, Context, Result};
use db::{Assignment, Effect};
use rusqlite::Connection;
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::OnceLock;
use std::time::Duration;
use tokio::sync::Notify;

static WAKE: OnceLock<Notify> = OnceLock::new();
static PASSES: AtomicU64 = AtomicU64::new(0);
static STARTED: AtomicBool = AtomicBool::new(false);

fn wake() -> &'static Notify {
    WAKE.get_or_init(Notify::new)
}

/// Something changed: the dispatcher makes a pass (at once, or right after the current one).
pub fn notify() {
    wake().notify_one();
}

/// How many passes the dispatcher has made since MROS started (an idle engine makes none).
pub fn passes() -> u64 {
    PASSES.load(Ordering::Relaxed)
}

/// Starts the dispatcher, once, after recovery.
pub fn start(state: Shared) {
    if STARTED.swap(true, Ordering::SeqCst) {
        return;
    }
    tokio::spawn(async move { run(state).await });
}

async fn run(state: Shared) {
    loop {
        PASSES.fetch_add(1, Ordering::Relaxed);
        if let Err(e) = schedule(&state) {
            eprintln!("mros: engine: scheduling failed: {e:#}");
        }
        let due = state.store.read(|c| db::due_effects(c, now_ms(), 50)).unwrap_or_else(|e| {
            eprintln!("mros: engine: cannot read effects: {e:#}");
            vec![]
        });
        if !due.is_empty() {
            for e in due {
                deliver(&state, e).await;
            }
            // Deliveries change what can run next.
            continue;
        }
        match state.store.read(db::next_effect_at).ok().flatten() {
            Some(at) => {
                let wait = Duration::from_millis(u64::try_from(at - now_ms()).unwrap_or(0).max(1));
                tokio::select! {
                    _ = wake().notified() => {}
                    _ = tokio::time::sleep(wait) => {}
                }
            }
            None => wake().notified().await,
        }
    }
}

/// Starts queued tickets while the engine has free slots, highest priority first.
fn schedule(state: &Shared) -> Result<()> {
    let max = super::max_workers(state);
    let mut active = state.store.read(db::active_assignments)?.len() as u64;
    for t in state.store.read(|c| db::tickets_in(c, "queued"))? {
        if active >= max {
            break;
        }
        match try_start(state, &t.id) {
            Ok(true) => active += 1,
            Ok(false) => {}
            Err(e) => eprintln!("mros: engine: ticket {} not started: {e:#}", t.id),
        }
    }
    Ok(())
}

/// The first limit of its mandate a ticket's tree has reached, if any.
fn limit_reached(conn: &Connection, ticket: &db::Ticket, mandate: &db::Mandate, now: i64) -> Result<(Option<String>, i64)> {
    let limits = Limits::of(mandate);
    let used = db::usage_of_tree(conn, &ticket.root_id, now)?;
    let (count, active, wall_ms) = (used.assignments, used.active, used.wall_ms);
    let problem = if mandate.expires_at.is_some_and(|x| now >= x) {
        Some(super::EXPIRED.to_string())
    } else if count as u64 >= limits.max_assignments {
        Some(format!("its mandate's limit of {} assignments was reached", limits.max_assignments))
    } else if wall_ms >= limits.wall_clock_minutes as i64 * super::minute_ms() {
        Some(format!("its mandate's {} minutes of agent time were used", limits.wall_clock_minutes))
    } else if let Some(over) = super::supervise::over_cap(&limits, &used) {
        Some(over)
    } else {
        None
    };
    Ok((problem, active))
}

/// Starts one assignment for a queued ticket, if its dependencies, its mandate and the
/// mandate's worker limit allow. The assignment row, the ticket's status and the effect
/// that starts the process are written together.
fn try_start(state: &Shared, ticket_id: &str) -> Result<bool> {
    // The ticket started, or the objective whose ticket its mandate's expiry blocked.
    let (started, expired) = state.store.write(|tx| {
        let ticket = super::verified_ticket(state, tx, ticket_id)?;
        let Some(status) = super::current_status(state, tx, ticket_id)? else { return Ok((None, None)) };
        if status.status != "queued" || status.detail["retryAt"].as_i64().is_some_and(|at| at > now_ms()) {
            return Ok((None, None));
        }
        for d in db::deps(tx, &ticket.id)? {
            let ended = super::current_status(state, tx, &d)?.map(|s| s.status).unwrap_or_default();
            if ended == "done" {
                continue;
            }
            if FINAL.contains(&ended.as_str()) {
                let why = format!("it depends on ticket {d}, which ended as {ended}");
                let e = super::new_effect(state, "notify", &ticket, None, json!({ "reason": format!("“{}” is blocked: {why}", ticket.title) }), &format!("dependency|{d}"), now_ms())?;
                super::queue_effect(tx, &ticket, &e)?;
                super::set_status(state, tx, &ticket, "blocked", json!({ "dependency": d }), &why, "engine")?;
            }
            return Ok((None, None));
        }
        let mandate = super::verified_mandate(state, tx, &ticket.mandate_id)?;
        let now = now_ms();
        if super::revoked(state, tx, &mandate)? {
            super::set_status(state, tx, &ticket, "blocked", json!({ "revoked": true }), "you revoked its mandate", "engine")?;
            return Ok((None, None));
        }
        let (problem, active) = limit_reached(tx, &ticket, &mandate, now)?;
        if let Some(problem) = problem {
            let e = super::new_effect(state, "notify", &ticket, None, json!({ "reason": format!("“{}” is blocked: {problem}", ticket.title) }), &format!("limit|{}", status.id), now)?;
            super::queue_effect(tx, &ticket, &e)?;
            // The expiry, checked first, says so as a turn's end does, so R3's plan stops on it
            // (`docs/R3-STAGES.md`, 2026-12-16).
            let expired = mandate.expires_at.is_some_and(|x| now >= x);
            let detail = if expired { json!({ "by": "mandate", "limit": "expiry" }) } else { json!({ "limit": true }) };
            super::set_status(state, tx, &ticket, "blocked", detail, &problem, "engine")?;
            return Ok((None, expired.then(|| ticket.root_id.clone())));
        }
        let limits = Limits::of(&mandate);
        if active as u64 >= limits.max_workers {
            return Ok((None, None));
        }
        // The version it runs: its objective's newest amendment (R1.5), else its own.
        let version = match super::amend::version_now(state, tx, &ticket) {
            Ok(v) => v,
            Err(e) => {
                super::set_status(state, tx, &ticket, "blocked", json!({ "amendment": true }), &format!("{e:#}"), "engine")?;
                return Ok((None, None));
            }
        };
        let attempt = db::assignments_of(tx, &ticket.id)?.len() as i64 + 1;
        let id = new_id("as");
        let mut a = Assignment {
            id: id.clone(),
            ticket_id: ticket.id.clone(),
            attempt,
            runtime: ticket.runtime.clone(),
            model: ticket.model.clone(),
            harness_version_id: version,
            workspace: super::engine_dir().join("workspaces").join(&ticket.id).to_string_lossy().into_owned(),
            dir: super::engine_dir().join("assignments").join(&id).to_string_lossy().into_owned(),
            session_id: None,
            pid: None,
            pid_start: None,
            status: "starting".into(),
            outcome: None,
            // Its own time limit, and never past its mandate's expiry (S3.6).
            deadline_at: Some((now + limits.assignment_minutes as i64 * super::minute_ms()).min(mandate.expires_at.unwrap_or(i64::MAX))),
            events_offset: 0,
            usage: json!({}),
            created_at: now,
            started_at: None,
            ended_at: None,
            signature: String::new(),
        };
        a.signature = super::sign(state, &super::assignment_payload(&a))?;
        db::insert_assignment(tx, &a)?;
        insert_event(tx, "assignment-created", "mros", &super::assignment_ids(&ticket, &a), &json!({ "attempt": attempt, "runtime": a.runtime }), Some(now), None)?;
        let e = super::new_effect(state, "start-assignment", &ticket, Some(&id), json!({}), &id, now)?;
        super::queue_effect(tx, &ticket, &e)?;
        super::set_status(state, tx, &ticket, "running", json!({ "assignment": id, "attempt": attempt }), &format!("assignment {attempt} started"), "engine")?;
        Ok((Some(ticket.id.clone()), None))
    })?;
    if let Some(t) = &started {
        super::emit_ticket(state, t);
    }
    // R3-STAGES (2026-12-16): its plan takes a step, so R3's stops at the expiry.
    if let Some(root) = &expired {
        super::research_plan::after_expiry_block(state, root);
    }
    Ok(started.is_some())
}

/// Whether an effect can be delivered again after MROS stopped in the middle of it: each
/// of these checks for its own result first. Anything else is never repeated.
pub(super) fn idempotent(kind: &str) -> bool {
    matches!(kind, "start-assignment" | "wake" | "request-approval" | "start-run" | "cancel-run" | "notify") || kind == super::research_plan::EFFECT
}

async fn deliver(state: &Shared, e: Effect) {
    if !super::verifies(state, &super::effect_payload(&e), &e.signature) {
        let why = json!({ "error": "it does not verify: it was changed outside MROS" });
        let _ = state.store.write(|tx| db::move_effect(tx, &e.id, "pending", "failed", Some(&why), None, now_ms()));
        return;
    }
    // A ticket that was paused or has ended gets nothing more done for it, except notices.
    if let Some(t) = &e.ticket_id {
        let status = state.store.read(|c| super::current_status(state, c, t)).ok().flatten().map(|s| s.status).unwrap_or_default();
        // A research plan's timer is its objective's, whose own ticket (the survey) has ended.
        if (FINAL.contains(&status.as_str()) || status == "paused") && e.kind != "notify" && e.kind != super::research_plan::EFFECT {
            let why = json!({ "why": format!("its ticket is {status}") });
            let _ = state.store.write(|tx| db::move_effect(tx, &e.id, "pending", "cancelled", Some(&why), None, now_ms()));
            return;
        }
    }
    if !state.store.write(|tx| db::move_effect(tx, &e.id, "pending", "delivering", None, None, now_ms())).unwrap_or(false) {
        return;
    }
    let outcome = match e.kind.as_str() {
        "start-assignment" => super::supervise::start(state, &e).await,
        "wake" => wake_ticket(state, &e),
        "request-approval" => request_approval(state, &e),
        "start-run" => start_run(state, &e).await,
        "cancel-run" => cancel_run(state, &e).await,
        "notify" => notice(state, &e),
        "test-external" => test_external(&e).await,
        super::research_plan::EFFECT => super::research_plan::tick(state, &e),
        other => Err(anyhow!("unknown effect kind {other:?}")),
    };
    if outcome.is_ok() {
        hold_for_test(&e.kind).await;
    }
    match outcome {
        Ok(result) => {
            let done = state.store.write(|tx| {
                if db::move_effect(tx, &e.id, "delivering", "done", Some(&result), None, now_ms())? {
                    after_done(state, tx, &e, &result)?;
                    if let Some(t) = e.ticket_id.as_deref().map(|t| db::ticket(tx, t)).transpose()?.flatten() {
                        let ids = super::effect_ids(tx, &t, e.assignment_id.as_deref())?;
                        insert_event(tx, "effect-delivered", "mros", &ids, &json!({ "kind": e.kind, "effect": e.id }), None, None)?;
                    }
                }
                Ok(())
            });
            if let Err(err) = done {
                eprintln!("mros: engine: effect {} delivered but not recorded: {err:#}", e.id);
            }
        }
        Err(err) => failed(state, &e, err).await,
    }
    if let Some(t) = &e.ticket_id {
        super::emit_ticket(state, t);
    }
}

/// A delivered run or approval request: a ticket waiting for it now waits for the run to
/// finish, or for your decision.
fn after_done(state: &Shared, tx: &Connection, e: &Effect, result: &Value) -> Result<()> {
    let next = match e.kind.as_str() {
        "start-run" => result["runId"].as_str().map(|r| ("run-finished", r.to_string())),
        "request-approval" => result["approvalId"].as_str().map(|a| ("approval-decided", a.to_string())),
        _ => None,
    };
    let Some((source, key)) = next else { return Ok(()) };
    for s in db::active_subscriptions(tx, "effect", &e.id)? {
        db::end_subscription(tx, &s.id, now_ms())?;
        let moved = db::Subscription { id: new_id("sub"), ticket_id: s.ticket_id.clone(), source: source.into(), key: key.clone(), created_at: now_ms(), ended_at: None };
        db::insert_subscription(tx, &moved)?;
        // It may already have happened (a run that finished at once).
        if let Some(t) = db::trigger(tx, &super::trigger_id(source, &key))? {
            super::route(state, tx, &moved, &t)?;
        }
    }
    Ok(())
}

async fn failed(state: &Shared, e: &Effect, err: anyhow::Error) {
    let message = format!("{err:#}");
    let attempt = e.attempts + 1;
    if e.kind == "start-assignment" {
        let why = json!({ "error": message });
        let _ = state.store.write(|tx| db::move_effect(tx, &e.id, "delivering", "failed", Some(&why), None, now_ms()));
        if let Some(a) = &e.assignment_id {
            if let Err(err) = super::assignment_ended(state, a, End::StartFailed(message), None, None) {
                eprintln!("mros: engine: assignment {a} could not be ended: {err:#}");
            }
        }
        return;
    }
    if attempt < 3 && idempotent(&e.kind) {
        let next = now_ms() + 5_000 * (1i64 << attempt.clamp(0, 6));
        let why = json!({ "lastError": message });
        let _ = state.store.write(|tx| db::move_effect(tx, &e.id, "delivering", "pending", Some(&why), Some(next), now_ms()));
        return;
    }
    let why = json!({ "error": message });
    let _ = state.store.write(|tx| db::move_effect(tx, &e.id, "delivering", "failed", Some(&why), None, now_ms()));
    // A ticket waiting for it wakes, and its next assignment sees that it failed.
    if e.ticket_id.is_some() {
        let _ = super::intake(state, "effect", &e.id, json!({ "status": "failed", "error": message }));
    }
}

fn wake_ticket(state: &Shared, e: &Effect) -> Result<Value> {
    if e.body["reason"] == "timer" {
        super::intake(state, "timer", &e.id, json!({}))?;
    }
    Ok(json!({ "woke": e.body["reason"] }))
}

/// Your approval of a proposed follow-up ticket. Checks first for one already requested.
fn request_approval(state: &Shared, e: &Effect) -> Result<Value> {
    if let Some(a) = state.store.approvals_of_kind(super::FOLLOWUP_KIND)?.into_iter().find(|a| a.subject["effect"] == e.id) {
        return Ok(json!({ "approvalId": a.id }));
    }
    let tid = e.ticket_id.as_deref().context("no ticket")?;
    let (t, parent) = state.store.read(|c| {
        let t = super::verified_ticket(state, c, tid)?;
        let parent = t.parent_id.as_deref().map(|p| db::ticket(c, p)).transpose()?.flatten();
        Ok((t, parent))
    })?;
    let subject = json!({ "effect": e.id, "ticket": t.id, "parent": t.parent_id, "mandate": t.mandate_id, "title": t.title, "objective": t.objective });
    let title = format!("Start the follow-up “{}”", t.title);
    let objective: String = t.objective.chars().take(300).collect();
    let detail = format!(
        "Proposed by the agent working on “{}”, under the same mandate and its limits. It spends no money by itself. The agent's text: {objective}",
        parent.map(|p| p.title).unwrap_or_default()
    );
    let approval = state.store.insert_approval(super::FOLLOWUP_KIND, &title, &detail, &subject, &crate::approvals::subject_sha(&subject), &json!({ "spendsMoney": false }), 0.0, 0.0, "engine", crate::approvals::PENDING_TTL_MS)?;
    state.emit("approval", &approval);
    Ok(json!({ "approvalId": approval.id }))
}

/// A run of an MROS experiment. A run already started for this effect is returned instead.
async fn start_run(state: &Shared, e: &Effect) -> Result<Value> {
    if let Some(run) = state.store.run_for_effect(&e.id)? {
        return Ok(json!({ "runId": run, "already": true }));
    }
    let id = e.body["experimentId"].as_str().context("no experiment")?;
    let experiment = state.store.get_experiment(id)?.with_context(|| format!("experiment {id} not found"))?;
    if !matches!(experiment.backend.as_str(), "local" | "colima") {
        bail!("a ticket may start only local or Colima runs; this experiment runs on {}", experiment.backend);
    }
    let marker = json!({ "engine": { "effectId": e.id, "ticketId": e.ticket_id } });
    let run = crate::runs::start_prepared(state.clone(), experiment, Box::new(move |_, _| Ok((vec![], marker)))).await?;
    Ok(json!({ "runId": run.id }))
}

async fn cancel_run(state: &Shared, e: &Effect) -> Result<Value> {
    let run = e.body["runId"].as_str().context("no run")?;
    let outcome = crate::runs::cancel(state, run).await.map(|r| r.status).unwrap_or_else(|err| format!("{err:#}"));
    Ok(json!({ "runId": run, "outcome": outcome }))
}

fn notice(state: &Shared, e: &Effect) -> Result<Value> {
    let reason = e.body["reason"].as_str().unwrap_or_default();
    if let Some(t) = e.ticket_id.as_deref().and_then(|t| state.store.read(|c| db::ticket(c, t)).ok().flatten()) {
        state.store.record_event("engine-notice", "mros", &super::ticket_ids(&t), &json!({ "reason": reason }), None, None)?;
    }
    state.emit("notice", json!({ "ticketId": e.ticket_id, "reason": reason }));
    Ok(json!({}))
}

/// Tests only: an external operation that cannot be checked afterwards. It writes its line,
/// then holds, so a test can stop MROS between doing it and recording it.
async fn test_external(e: &Effect) -> Result<Value> {
    if !super::test_mode() {
        bail!("test-external exists only in tests");
    }
    let log = super::engine_dir().join("test-external.log");
    std::fs::create_dir_all(super::engine_dir())?;
    use std::io::Write;
    writeln!(std::fs::OpenOptions::new().create(true).append(true).open(&log)?, "{}", e.id)?;
    tokio::time::sleep(Duration::from_millis(e.body["holdMs"].as_u64().unwrap_or(0))).await;
    Ok(json!({ "wrote": true }))
}

/// Tests only: `MROS_TEST_HOLD_EFFECT=<kind>:<ms>` holds after an effect of that kind is
/// performed and before it is recorded as done.
async fn hold_for_test(kind: &str) {
    if !super::test_mode() {
        return;
    }
    let Ok(spec) = std::env::var("MROS_TEST_HOLD_EFFECT") else { return };
    if let Some((k, ms)) = spec.split_once(':') {
        if k == kind {
            tokio::time::sleep(Duration::from_millis(ms.parse().unwrap_or(0))).await;
        }
    }
}

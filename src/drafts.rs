//! R1.3: drafts of improvement requests, from a stagnation proposal or from one failure.
//!
//! A draft names, from MROS's own records, what an improvement attempt would work on and be
//! judged by:
//! - **its target:** the profile's harness version the evidence ran on, set explicitly and never
//!   retargeted; it says whether that version is still the profile's;
//! - **development tasks:** the failure turns the improver works on;
//! - **held-out tasks:** failure cases it never sees, on tickets apart from the development set's,
//!   so no ticket is on both sides;
//! - **a regression set:** turns of the same harness version that went right, each with whether
//!   its ticket had checks (a turn with no criteria can't show a regression).
//!
//! Each turn carries its snapshot's verdict as of drafting (R1.4 checks it again at use); one that
//! can't be an evaluation task is listed with why. One failure is enough to draft from, but only a
//! difficulty a harness can address: never a research outcome or an environmental limit.
//!
//! A draft is written once per origin, signed, and changes nothing. You make a TaskBench request
//! from it (R1.4: `taskbench::request_from_draft`), which asks for its run's approval.

use crate::engine::db::{self, Assignment};
use crate::server::Shared;
use crate::store::{insert_event, now_ms, EventIds};
use anyhow::{bail, Context, Result};
use rusqlite::OptionalExtension;
use serde_json::{json, Value};
use std::collections::BTreeSet;

/// Turns that went right kept for regression, at most.
const REGRESSION_MAX: usize = 10;
/// Related failure cases held out from a one-case draft, at most.
const HELD_OUT_MAX: usize = 10;

/// What a draft says it can't do yet.
pub const NOT_RUNNABLE: &str = "A draft changes nothing by itself: it names the tasks an attempt would use. Make it a request to have its run's approval asked for.";

/// Failure tickets in the order they failed, alternating between development and held out
/// (development first), so no ticket is on both sides.
pub fn split(tickets: &[String]) -> (Vec<String>, Vec<String>) {
    let (mut dev, mut held) = (vec![], vec![]);
    for (i, t) in tickets.iter().enumerate() {
        if i % 2 == 0 { dev.push(t.clone()) } else { held.push(t.clone()) }
    }
    (dev, held)
}

/// Why a turn's diagnosis can't be drafted from, if it can't: a difficulty a harness can address
/// (an implementation error, a process failure, insufficient evidence, or one undetermined).
pub fn refusal(diagnosis: &Value) -> Option<&'static str> {
    if diagnosis["difficulty"] != true {
        return Some("its turn had no difficulty to improve on");
    }
    match diagnosis["cause"].as_str() {
        Some("research-outcome") => Some("its diagnosis is a research outcome: a harness can't change what an experiment found, and a negative result never asks for one"),
        Some("environmental") => Some("its diagnosis is an environmental limit: a matter of its environment or its mandate, for you, never of its harness"),
        None if diagnosis["competing"].as_array().is_some_and(|c| c.iter().any(|x| x == "research-outcome")) => {
            Some("its diagnosis is undetermined, with a research outcome among its possible causes: a negative result never asks for an improvement")
        }
        _ => None,
    }
}

/// A turn as a task: its assignment, its ticket, its diagnosis in short, and its snapshot's verdict.
async fn turn(state: &Shared, a: &Assignment) -> Result<Value> {
    let diagnosis = crate::diagnosis::of(state, &a.id)?.unwrap_or(Value::Null);
    // R3.2: a turn whose claims MROS's claim judge held is that failure's task.
    let quality = state.store.read(|c| crate::quality::of_assignment(state, c, &a.id))?.filter(|(_, ok)| *ok).map(|(r, _)| r);
    let verdict = crate::snapshots::decide(state, a).await?;
    let reasons: Vec<Value> = verdict["unreplayable"].as_array().into_iter().flatten().chain(verdict["sensitiveReasons"].as_array().into_iter().flatten()).cloned().collect();
    let has_checks = state.store.read(|c| Ok(db::ticket(c, &a.ticket_id)?.map(|t| t.checks.as_array().is_some_and(|l| !l.is_empty()))))?.unwrap_or(false);
    Ok(json!({
        "assignment": a.id, "ticket": a.ticket_id, "attempt": a.attempt, "outcome": a.outcome,
        "cause": if quality.is_some() { json!("judged-quality") } else { diagnosis["cause"].clone() }, "certainty": if quality.is_some() { json!("clear") } else { diagnosis["certainty"].clone() },
        "quality": quality.map(|q| json!({ "record": q.id, "stage": q.stage, "held": q.held })),
        "verdict": { "usable": verdict["usable"] == true, "reasons": reasons },
        "ticketHasChecks": has_checks,
    }))
}

fn assignment(state: &Shared, id: &str) -> Result<Assignment> {
    state.store.read(|c| crate::engine::verified_assignment(state, c, id))
}

/// Turns as tasks, the usable ones apart from those that can't be.
async fn tasks(state: &Shared, ids: &[String]) -> Result<(Vec<Value>, Vec<Value>)> {
    let (mut usable, mut not) = (vec![], vec![]);
    for id in ids {
        let t = turn(state, &assignment(state, id)?).await?;
        if t["verdict"]["usable"] == true { usable.push(t) } else { not.push(t) }
    }
    Ok((usable, not))
}

/// Whether a turn went right, for regression: format 3 (the R1 revision), its task criteria passed
/// with a valid report, whatever its report's kind (a correct experiment refuting its prediction
/// too) and counting toward nothing; before, a ready report and no difficulty.
pub fn went_right_by(b: &Value) -> bool {
    // Format 3 with criteria of yours: those decide. With none, its ready report does, as before.
    if b["version"].as_u64().is_some_and(|v| v >= 3) && b["taskOutcome"]["measured"] == true && b["taskOutcome"]["result"] != "none" {
        return b["taskOutcome"]["result"] == "passed" && b["reportValidity"]["report"] == "valid" && b["countsTowardRecurrence"] != true;
    }
    b["difficulty"] == false && b["outcome"] == "ready"
}

/// The group's turns that went right (`went_right_by`), newest first, on tickets apart from
/// `exclude`.
fn went_right(state: &Shared, profile: &str, version: &str, runtime: &str, exclude: &BTreeSet<String>) -> Result<Vec<String>> {
    let (bodies, _) = crate::diagnosis::of_group(state, profile, version, runtime, None)?;
    let held = state.store.read(|c| crate::quality::held_assignments(state, c))?;
    Ok(went_right_of(&bodies, &held, exclude))
}

/// The turns of `bodies` that went right, newest first: never one `held` (R3.2: a turn whose claims
/// the judge held never went right, whatever its diagnosis says), nor one on a ticket of `exclude`.
fn went_right_of(bodies: &[Value], held: &BTreeSet<String>, exclude: &BTreeSet<String>) -> Vec<String> {
    let mut out: Vec<(i64, String)> = bodies
        .iter()
        .filter(|b| went_right_by(b))
        .filter(|b| b["assignment"].as_str().is_some_and(|a| !held.contains(a)))
        .filter(|b| b["ticket"].as_str().is_some_and(|t| !exclude.contains(t)))
        .filter_map(|b| Some((b["endedAt"].as_i64()?, b["assignment"].as_str()?.to_string())))
        .collect();
    out.sort_by(|a, b| b.0.cmp(&a.0));
    out.into_iter().map(|(_, a)| a).collect()
}

fn payload(id: &str, kind: &str, origin: &str, created_at: i64, body: &str) -> String {
    format!("improvement-draft/1|{id}|{kind}|{origin}|{created_at}|{}", crate::gateway::sha256_hex(body.as_bytes()))
}

type Row = (String, String, String, i64, String, String);

fn row(r: &rusqlite::Row) -> rusqlite::Result<Row> {
    Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?))
}

/// A stored draft, verified (its id set in its body).
fn verified(state: &Shared, (id, kind, origin, at, body, signature): Row) -> Result<Value> {
    if !crate::integrity::verify(&state.secrets, &payload(&id, &kind, &origin, at, &body), Some(&signature)) {
        bail!("improvement draft {id} does not verify: it was changed outside MROS");
    }
    let mut v: Value = serde_json::from_str(&body)?;
    v["id"] = json!(id);
    Ok(v)
}

fn existing(state: &Shared, kind: &str, origin: &str) -> Result<Option<Value>> {
    let found: Option<Row> = state.store.read(|c| {
        Ok(c.query_row("SELECT id, origin_kind, origin_id, created_at, body, signature FROM improvement_drafts WHERE origin_kind = ?1 AND origin_id = ?2", [kind, origin], row).optional()?)
    })?;
    found.map(|r| verified(state, r)).transpose()
}

/// Writes the draft once for its origin, with its event; a second drafting finds the first.
fn write(state: &Shared, mut body: Value) -> Result<Value> {
    let (kind, origin) = (body["origin"]["kind"].as_str().unwrap_or_default().to_string(), body["origin"]["id"].as_str().unwrap_or_default().to_string());
    let id = crate::store::new_id("drf");
    let at = now_ms();
    body["createdAt"] = json!(at);
    let text = serde_json::to_string(&body)?;
    let signature = crate::integrity::sign(&state.secrets, &payload(&id, &kind, &origin, at, &text))?;
    let count = |k: &str| body["tasks"][k].as_array().map(Vec::len).unwrap_or(0);
    let event = json!({ "draft": id, "origin": kind, "development": count("development"), "heldOut": count("heldOut"), "regression": count("regression"), "profile": body["profile"], "version": body["targetVersion"] });
    let ids = EventIds { harness_version_id: body["targetVersion"].as_str().map(String::from), runtime: body["runtime"].as_str().map(String::from), ..Default::default() };
    let inserted = state.store.write(|tx| {
        let n = tx.execute(
            "INSERT OR IGNORE INTO improvement_drafts (id, profile_id, version_id, runtime, origin_kind, origin_id, created_at, body, signature) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            rusqlite::params![id, body["profile"].as_str(), body["targetVersion"].as_str(), body["runtime"].as_str(), kind, origin, at, text, signature],
        )?;
        if n == 1 {
            insert_event(tx, "improvement-drafted", "you", &ids, &event, Some(at), None)?;
        }
        Ok(n == 1)
    })?;
    if !inserted {
        return existing(state, &kind, &origin)?.context("the draft vanished");
    }
    body["id"] = json!(id);
    Ok(body)
}

/// Whether `version` is still the profile's harness.
fn active(state: &Shared, profile: &str, version: &str) -> Result<bool> {
    Ok(crate::profiles::active(state, profile)?.is_some_and(|a| a.version_id == version))
}

/// From a stagnation proposal: its failure turns, split by ticket between development and held
/// out, and the turns that went right on its version for regression.
pub async fn from_proposal(state: &Shared, proposal_id: &str) -> Result<Value> {
    if let Some(d) = existing(state, "proposal", proposal_id)? {
        return Ok(d);
    }
    let (p, status) = crate::stagnation::proposal(state, proposal_id)?;
    if status != "open" {
        bail!("proposal {proposal_id} is {status}: draft from an open one");
    }
    if p["rule"] == "cost" {
        bail!("MROS doesn't draft from a cost proposal: it rests on completed tickets of different objectives, not on failure turns, and TaskBench measures failure turns, not cost. Dismiss it, or draft from a failure");
    }
    let (profile, version, runtime) = (p["profile"].as_str().unwrap_or_default(), p["harnessVersion"].as_str().unwrap_or_default(), p["runtime"].as_str().unwrap_or_default());
    // Its evidence, one turn a ticket, in the order they failed.
    let failures: Vec<(String, String)> = p["evidence"].as_array().into_iter().flatten().filter_map(|e| Some((e["ticket"].as_str()?.to_string(), e["assignment"].as_str()?.to_string()))).collect();
    if failures.is_empty() {
        bail!("proposal {proposal_id} rests on no turn a draft can use (its rule is {})", p["rule"].as_str().unwrap_or_default());
    }
    // Demonstrated stagnation rests on one ticket: its latest turn to develop on, and the version's
    // counted failures on its other tickets held out, as one failure's draft has them.
    if p["rule"] == "stagnation" {
        let (ticket, latest) = failures.last().cloned().context("its evidence is empty")?;
        let (development, held_out, regression, not_usable) = around_one(state, profile, version, runtime, &ticket, &latest).await?;
        let (profile_name, version_name) = crate::stagnation::names(state, profile, version);
        let body = json!({
            "version": 1, "origin": { "kind": "proposal", "id": proposal_id }, "restsOnOneCase": true,
            "benchmark": "taskbench", "profile": profile, "targetVersion": version, "targetIsActive": active(state, profile, version)?, "runtime": runtime,
            "profileName": profile_name, "targetVersionName": version_name,
            "tasks": { "development": development, "heldOut": held_out, "regression": regression }, "notUsable": not_usable,
            "says": format!("From the proposal: {} It rests on one ticket, its latest attempt to develop on.", p["says"].as_str().unwrap_or_default()), "rule": p["rule"], "runnable": false, "why": NOT_RUNNABLE,
        });
        return write(state, body);
    }
    let tickets: Vec<String> = failures.iter().map(|(t, _)| t.clone()).collect();
    let (dev_tickets, held_tickets) = split(&tickets);
    let pick = |side: &[String]| failures.iter().filter(|(t, _)| side.contains(t)).map(|(_, a)| a.clone()).collect::<Vec<_>>();
    let (development, mut not_usable) = tasks(state, &pick(&dev_tickets)).await?;
    let (held_out, unusable_held) = tasks(state, &pick(&held_tickets)).await?;
    not_usable.extend(unusable_held);
    let exclude: BTreeSet<String> = tickets.iter().cloned().collect();
    let (regression, unusable_regression) = tasks(state, &went_right(state, profile, version, runtime, &exclude)?.into_iter().take(REGRESSION_MAX).collect::<Vec<_>>()).await?;
    not_usable.extend(unusable_regression);
    let (profile_name, version_name) = crate::stagnation::names(state, profile, version);
    let body = json!({
        "version": 1, "origin": { "kind": "proposal", "id": proposal_id }, "restsOnOneCase": false,
        "benchmark": "taskbench", "profile": profile, "targetVersion": version, "targetIsActive": active(state, profile, version)?, "runtime": runtime,
        "profileName": profile_name, "targetVersionName": version_name,
        "tasks": { "development": development, "heldOut": held_out, "regression": regression }, "notUsable": not_usable,
        "says": format!("From the proposal: {}", p["says"].as_str().unwrap_or_default()), "rule": p["rule"], "runnable": false, "why": NOT_RUNNABLE,
    });
    write(state, body)
}

/// One turn of `ticket` to develop on; the version's counted failures on its other tickets, one a
/// ticket, held out; and turns that went right on other tickets for regression. Returns
/// (development, held out, regression, not usable).
async fn around_one(state: &Shared, profile: &str, version: &str, runtime: &str, ticket: &str, assignment_id: &str) -> Result<(Vec<Value>, Vec<Value>, Vec<Value>, Vec<Value>)> {
    let (development, mut not_usable) = tasks(state, &[assignment_id.to_string()]).await?;
    let (bodies, _) = crate::diagnosis::of_group(state, profile, version, runtime, None)?;
    let cases: Vec<crate::stagnation::Case> = bodies.iter().filter_map(crate::stagnation::Case::of).filter(|c| c.ticket != ticket).collect();
    let related: Vec<String> = crate::stagnation::per_ticket(&cases, i64::MIN, |_| true).into_iter().rev().take(HELD_OUT_MAX).map(|c| c.assignment.clone()).collect();
    let (held_out, unusable) = tasks(state, &related).await?;
    not_usable.extend(unusable);
    let mut exclude: BTreeSet<String> = cases.iter().filter(|c| related.contains(&c.assignment)).map(|c| c.ticket.clone()).collect();
    exclude.insert(ticket.to_string());
    let (regression, unusable_regression) = tasks(state, &went_right(state, profile, version, runtime, &exclude)?.into_iter().take(REGRESSION_MAX).collect::<Vec<_>>()).await?;
    not_usable.extend(unusable_regression);
    Ok((development, held_out, regression, not_usable))
}

/// From one failure ("Improve from this failure"): that turn to develop on, its harness
/// version's other failure cases held out, and its turns that went right for regression. It rests
/// on one case, and says so.
pub async fn from_assignment(state: &Shared, assignment_id: &str) -> Result<Value> {
    if let Some(d) = existing(state, "assignment", assignment_id)? {
        return Ok(d);
    }
    let a = assignment(state, assignment_id)?;
    if a.status != "ended" {
        bail!("assignment {assignment_id} hasn't ended");
    }
    let diagnosis = crate::diagnosis::decide(state, &a.id)?;
    // R3.2: a turn whose claims the judge held had a difficulty its diagnosis couldn't see.
    let held = state.store.read(|c| crate::quality::of_assignment(state, c, &a.id))?.filter(|(_, ok)| *ok).map(|(r, _)| r);
    if held.is_none() {
        if let Some(why) = refusal(&diagnosis) {
            bail!("MROS doesn't draft an improvement from this turn: {why}");
        }
    }
    let (Some(profile), Some(version)) = (diagnosis["profile"].as_str(), diagnosis["harnessVersion"].as_str()) else {
        bail!("MROS doesn't draft an improvement from this turn: it ran as no profile, on no harness version of MROS's to improve");
    };
    let runtime = diagnosis["runtime"].as_str().unwrap_or_default();
    let this = turn(state, &a).await?;
    if this["verdict"]["usable"] != true {
        let reasons: Vec<String> = this["verdict"]["reasons"].as_array().into_iter().flatten().filter_map(|r| r.as_str().map(String::from)).collect();
        bail!("its turn can't be an evaluation task: {}", if reasons.is_empty() { "its snapshot isn't usable".to_string() } else { reasons.join("; ") });
    }
    // Related failure cases: the version's counted failures on its other tickets, one a ticket.
    let (bodies, _) = crate::diagnosis::of_group(state, profile, version, runtime, None)?;
    let cases: Vec<crate::stagnation::Case> = bodies.iter().filter_map(crate::stagnation::Case::of).filter(|c| c.ticket != a.ticket_id).collect();
    let related: Vec<String> = crate::stagnation::per_ticket(&cases, i64::MIN, |_| true).into_iter().rev().take(HELD_OUT_MAX).map(|c| c.assignment.clone()).collect();
    let (held_out, mut not_usable) = tasks(state, &related).await?;
    // Regression turns come from other tickets than the failures it uses, as a proposal's
    // draft's do: every diagnosis is a case, so excluding all of them left none.
    let mut exclude: BTreeSet<String> = cases.iter().filter(|c| related.contains(&c.assignment)).map(|c| c.ticket.clone()).collect();
    exclude.insert(a.ticket_id.clone());
    let (regression, unusable_regression) = tasks(state, &went_right(state, profile, version, runtime, &exclude)?.into_iter().take(REGRESSION_MAX).collect::<Vec<_>>()).await?;
    not_usable.extend(unusable_regression);
    let judged = held.as_ref().map(|q| format!("whose claims MROS's claim judge held ({} of them)", q.held.as_array().map(Vec::len).unwrap_or(0)));
    let diagnosed = match diagnosis["cause"].as_str() {
        _ if judged.is_some() => judged.as_deref().unwrap_or_default(),
        Some("implementation") => "which MROS diagnosed as an implementation error",
        Some("process") => "which MROS diagnosed as a process failure",
        Some("insufficient-evidence") => "which MROS diagnosed as insufficient evidence",
        _ => "whose cause MROS left undetermined",
    };
    let (profile_name, version_name) = crate::stagnation::names(state, profile, version);
    let body = json!({
        "version": 1, "origin": { "kind": "assignment", "id": a.id }, "restsOnOneCase": true,
        "benchmark": "taskbench", "profile": profile, "targetVersion": version, "targetIsActive": active(state, profile, version)?, "runtime": runtime,
        "profileName": profile_name, "targetVersionName": version_name,
        "tasks": { "development": [this], "heldOut": held_out, "regression": regression }, "notUsable": not_usable,
        "says": format!("From one failure: attempt {} of its ticket, {diagnosed}. It rests on one case.", a.attempt),
        "runnable": false, "why": NOT_RUNNABLE,
    });
    write(state, body)
}

/// One draft, verified.
pub fn draft(state: &Shared, id: &str) -> Result<Value> {
    let found: Option<Row> = state.store.read(|c| Ok(c.query_row("SELECT id, origin_kind, origin_id, created_at, body, signature FROM improvement_drafts WHERE id = ?1", [id], row).optional()?))?;
    verified(state, found.with_context(|| format!("draft {id} not found"))?)
}

/// A profile's drafts, newest first; one that doesn't verify is named as such.
pub fn of_profile(state: &Shared, profile: &str) -> Result<Vec<Value>> {
    let rows: Vec<Row> = state.store.read(|c| {
        let mut st = c.prepare("SELECT id, origin_kind, origin_id, created_at, body, signature FROM improvement_drafts WHERE profile_id = ?1 ORDER BY created_at DESC")?;
        let rows = st.query_map([profile], row)?.collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    })?;
    Ok(rows
        .into_iter()
        .map(|r| {
            let id = r.0.clone();
            verified(state, r).unwrap_or_else(|e| json!({ "id": id, "error": format!("{e:#}") }))
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// R3.2: a turn whose claims the judge held never went right, though its diagnosis passed.
    #[test]
    fn a_held_turn_is_never_a_turn_that_went_right() {
        let good = |a: &str, t: &str, at: i64| json!({ "version": 3, "assignment": a, "ticket": t, "endedAt": at, "taskOutcome": { "measured": true, "result": "passed" }, "reportValidity": { "report": "valid" }, "countsTowardRecurrence": false });
        let bodies = vec![good("as_1", "tk_1", 1), good("as_2", "tk_2", 2), good("as_3", "tk_3", 3)];
        let none = BTreeSet::new();
        assert_eq!(went_right_of(&bodies, &none, &none), ["as_3", "as_2", "as_1"]);
        let held: BTreeSet<String> = ["as_2".to_string()].into();
        assert_eq!(went_right_of(&bodies, &held, &none), ["as_3", "as_1"]);
        let exclude: BTreeSet<String> = ["tk_3".to_string()].into();
        assert_eq!(went_right_of(&bodies, &held, &exclude), ["as_1"]);
    }

    #[test]
    fn failure_tickets_alternate_so_none_is_on_both_sides() {
        let t = |n: &[&str]| n.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(split(&t(&["t1", "t2", "t3"])), (t(&["t1", "t3"]), t(&["t2"])));
        assert_eq!(split(&t(&["t1"])), (t(&["t1"]), t(&[])));
        let (dev, held) = split(&t(&["a", "b", "c", "d", "e"]));
        assert!(dev.iter().all(|x| !held.contains(x)) && dev.len() + held.len() == 5);
    }

    #[test]
    fn a_draft_from_one_failure_needs_a_difficulty_a_harness_can_address() {
        let d = |difficulty: bool, cause: Option<&str>| json!({ "difficulty": difficulty, "cause": cause });
        assert!(refusal(&d(false, None)).is_some_and(|w| w.contains("no difficulty")));
        assert!(refusal(&d(true, Some("research-outcome"))).is_some_and(|w| w.contains("research outcome")));
        assert!(refusal(&d(true, Some("environmental"))).is_some_and(|w| w.contains("environmental limit")));
        for ok in [Some("implementation"), Some("process"), Some("insufficient-evidence"), None] {
            assert_eq!(refusal(&d(true, ok)), None, "{ok:?}");
        }
        // Undetermined between a refuted hypothesis and a crashed run: a research outcome may be why.
        let mixed = json!({ "difficulty": true, "cause": null, "competing": ["research-outcome", "implementation"] });
        assert!(refusal(&mixed).is_some_and(|w| w.contains("research outcome among its possible causes")));
        let open = json!({ "difficulty": true, "cause": null, "competing": ["environmental", "process"] });
        assert_eq!(refusal(&open), None);
    }
}

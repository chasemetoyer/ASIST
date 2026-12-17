//! The R1 revision (`docs/R1-REVISION.md`): a turn's task criteria, measured by MROS at the end
//! of every turn that ends its attempt, whatever its agent reported.
//!
//! **What is measured.**
//! - **A ready turn:** its checks run as before (R1.1), and they decide its flow. Its task
//!   criteria are your mandate's checks among them, of the kinds below.
//! - **Any other turn that ends its attempt** (no report, an invalid one, failed, blocked,
//!   crashed, timed out): only those task criteria run. They never change where its ticket goes,
//!   and one that can't run is recorded unavailable, never a reason to block it.
//! - **Not judged:** a turn that continues its work (progress, waiting), one its agent dropped, and
//!   one you or MROS stopped.
//!
//! **Never a rubric or an evidence check** on a turn that wasn't ready: a rubric's approval covers
//! judging ready reports only, and evidence checks read the report.
//!
//! **The record.** One per ended assignment, written once and signed in the transaction that ends
//! it. It says whether its criteria were measured, and why not when they weren't. Each criterion
//! carries:
//! - its kind and its index among its ticket's checks;
//! - what it expects, in words (`checks::describe`);
//! - its result, and what MROS observed, redacted and scanned for credentials as check results
//!   are.
//!
//! Its diagnosis (format 3) reads it, and TaskBench and the improver are given it of a failure. An
//! assignment that ended before this has no record, and its diagnosis stays format 2.

use crate::server::Shared;
use anyhow::{bail, Result};
use rusqlite::{Connection, OptionalExtension};
use serde_json::{json, Value};

/// The check kinds that are task criteria: what MROS measures on the workspace and the runs a
/// turn left, whatever it reported. R2.6 adds a research stage's criteria, which read MROS's own
/// records of the turn (its literature calls and research records), never its report.
pub const TASK_KINDS: &[&str] = &["artifact", "unchanged", "command", "metric", "research"];

/// The record's format.
pub const FORMAT: u64 = 1;

/// Whether a check is a task criterion: your mandate's, of a kind MROS measures at any turn's end.
pub fn is_task_criterion(c: &Value) -> bool {
    c["by"] == "mandate" && TASK_KINDS.contains(&c["kind"].as_str().unwrap_or_default())
}

/// A ticket's checks, each with its index among them: all of them, or its task criteria only.
pub fn indexed(checks: &Value, task_only: bool) -> Vec<Value> {
    checks
        .as_array()
        .into_iter()
        .flatten()
        .enumerate()
        .filter(|(_, c)| !task_only || is_task_criterion(c))
        .map(|(i, c)| {
            let mut c = c.clone();
            c["index"] = json!(i);
            c
        })
        .collect()
}

/// A criterion's result as the record keeps it: the check's result, with what it expects.
fn kept(r: &Value) -> Value {
    let mut out = r.clone();
    out["expects"] = json!(crate::checks::describe(r));
    out
}

fn payload(assignment_id: &str, ticket_id: &str, at: i64, body: &str) -> String {
    format!("assignment-criteria/{FORMAT}|{assignment_id}|{ticket_id}|{at}|{}", crate::gateway::sha256_hex(body.as_bytes()))
}

/// The record's body: its criteria's results (already redacted and scanned), or why they weren't
/// measured.
pub fn body(assignment_id: &str, ticket_id: &str, outcome: &str, measured: std::result::Result<&[Value], &str>, at: i64) -> Value {
    match measured {
        Ok(results) => {
            let criteria: Vec<Value> = results.iter().filter(|r| is_task_criterion(r)).map(kept).collect();
            json!({ "format": FORMAT, "assignment": assignment_id, "ticket": ticket_id, "outcome": outcome, "measured": true, "why": null, "criteria": criteria, "at": at })
        }
        Err(why) => json!({ "format": FORMAT, "assignment": assignment_id, "ticket": ticket_id, "outcome": outcome, "measured": false, "why": why, "criteria": [], "at": at }),
    }
}

/// Writes an ended assignment's record once, in the transaction that ends it.
pub fn record(state: &Shared, tx: &Connection, body: &Value) -> Result<()> {
    let (Some(assignment), Some(ticket), Some(at)) = (body["assignment"].as_str(), body["ticket"].as_str(), body["at"].as_i64()) else { bail!("a criteria record names its assignment, its ticket and when") };
    let text = serde_json::to_string(body)?;
    let signature = crate::integrity::sign(&state.secrets, &payload(assignment, ticket, at, &text))?;
    tx.execute(
        "INSERT OR IGNORE INTO assignment_criteria (assignment_id, ticket_id, measured_at, body, signature) VALUES (?1, ?2, ?3, ?4, ?5)",
        rusqlite::params![assignment, ticket, at, text, signature],
    )?;
    Ok(())
}

/// An assignment's record, verified: `None` when it ended before MROS measured criteria at every
/// turn's end. One changed outside MROS is refused, never read.
pub fn of(state: &Shared, assignment_id: &str) -> Result<Option<Value>> {
    let row: Option<(String, i64, String, String)> = state.store.read(|c| {
        Ok(c.query_row("SELECT ticket_id, measured_at, body, signature FROM assignment_criteria WHERE assignment_id = ?1", [assignment_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))).optional()?)
    })?;
    let Some((ticket, at, body, signature)) = row else { return Ok(None) };
    if !crate::integrity::verify(&state.secrets, &payload(assignment_id, &ticket, at, &body), Some(&signature)) {
        bail!("assignment {assignment_id}'s criteria record does not verify: it was changed outside MROS");
    }
    Ok(Some(serde_json::from_str(&body)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn task_criteria_are_the_mandates_measurable_checks_by_their_index() {
        let checks = json!([
            { "kind": "command", "run": "true", "by": "mandate" },
            { "kind": "rubric", "items": ["clear"], "by": "mandate" },
            { "kind": "artifact", "path": "a.txt", "by": "agent" },
            { "kind": "unchanged", "paths": ["data.csv"], "by": "mandate" },
            { "kind": "citations", "by": "mandate" },
            { "kind": "metric", "name": "loss", "by": "mandate" },
        ]);
        let task: Vec<(u64, String)> = indexed(&checks, true).iter().map(|c| (c["index"].as_u64().unwrap(), c["kind"].as_str().unwrap().to_string())).collect();
        assert_eq!(task, vec![(0, "command".to_string()), (3, "unchanged".to_string()), (5, "metric".to_string())]);
        assert_eq!(indexed(&checks, false).len(), 6);
        // What a record keeps: task criteria only, each with what it expects in words.
        let results: Vec<Value> = indexed(&checks, false).into_iter().map(|mut c| {
            c["result"] = json!("failed");
            c
        }).collect();
        let b = body("as_1", "tk_1", "check-failed", Ok(&results), 7);
        let kinds: Vec<&str> = b["criteria"].as_array().unwrap().iter().map(|c| c["kind"].as_str().unwrap()).collect();
        assert_eq!(kinds, vec!["command", "unchanged", "metric"]);
        assert!(b["criteria"][0]["expects"].as_str().unwrap().contains("the command `true` exits 0"), "{b}");
        let not = body("as_1", "tk_1", "progress", Err("its turn continues its work"), 7);
        assert_eq!((not["measured"].as_bool(), not["criteria"].as_array().map(Vec::len)), (Some(false), Some(0)));
    }
}

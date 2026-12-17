//! R3.2: the claim judge's holds, as failures a harness can learn from.
//!
//! When MROS's claim judge holds a research stage's claims (overstated, mislabelled, misattributed,
//! not supported, contradicted, or resting on a held claim), the turn that wrote them failed in a
//! way R1's loop can act on. Its format-3 diagnosis can't say so: it is decided when the assignment
//! ends, before the judge's verdicts land, and it is written once. So MROS appends a **quality
//! record** per held turn (assignment): signed, write-once, naming each held claim, its version, its
//! text, and MROS's category for why it was held. The diagnosis stays as it was; this extends it,
//! as R2.6's research check extended the R1 revision (`docs/RESEARCH.md`).
//!
//! - **Written by MROS** when the plan holds a stage (`research_plan::hold`), and, for the novelty
//!   stage, whose holds its choice card shows, when the card is asked.
//! - **Counted** by stagnation's `quality` rule: held turns on enough different tickets of one
//!   profile's harness version and runtime (`stagnation::quality_trip`).
//! - **Never a regression turn that went right** (`drafts::went_right`).
//! - **Backfilled at your approval** for turns held before R3.2: a $0 card lists them, from MROS's
//!   own signed records (the plan's stopped steps and its choice cards' subjects). Nothing is judged
//!   again, and nothing an agent wrote changes.
//! - **What it carries is MROS's:** each held claim's text (the agent's, as recorded) and MROS's
//!   category, never the judge's free-text reason, so an improver given a development task's
//!   record learns what was held and why in MROS's words.
//!
//! A hold for a judge that couldn't judge is the judge's, not the agent's: it is never recorded.

use crate::engine::db;
use crate::server::Shared;
use crate::store::{insert_event, new_id, now_ms, Approval, EventIds};
use anyhow::{bail, Context, Result};
use rusqlite::{Connection, OptionalExtension};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

pub const BACKFILL_KIND: &str = "quality-backfill";

/// MROS's category for why a claim was held, from the words its standing gives (`why`): `None`
/// for a reason that isn't the agent's failure (its judge couldn't judge it, or it is pending).
pub fn category_of(why: &str) -> Option<&'static str> {
    // The exact words `judge::link_standing` and `research::standings` give; a test checks each.
    if why.starts_with("its passage supports only part of it") {
        Some("overstated")
    } else if why.starts_with("a finding, but its passage isn't a result the paper reports") {
        Some("mislabelled")
    } else if why.starts_with("its passage describes another work's result") {
        Some("misattributed")
    } else if why == "its passage does not support it" {
        Some("does-not-support")
    } else if why == "its passage contradicts it" {
        Some("contradicts")
    } else if why == "an inference: it stands on its premises" {
        Some("rests-on-held")
    } else {
        None
    }
}

fn payload(id: &str, r: &Stored) -> String {
    format!(
        "quality-record/1|{id}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}",
        r.root_id, r.ticket_id, r.assignment_id, r.profile_id, r.harness_version_id, r.runtime, r.stage, crate::approvals::subject_sha(&r.held), r.source, r.approval_id.as_deref().unwrap_or(""), r.at
    )
}

/// One quality record, as stored.
#[derive(Debug, Clone)]
pub struct Stored {
    pub id: String,
    pub root_id: String,
    pub ticket_id: String,
    pub assignment_id: String,
    pub profile_id: String,
    pub harness_version_id: String,
    pub runtime: String,
    pub stage: String,
    /// Each held claim: `{claim, version, text, category}`.
    pub held: Value,
    /// `hold` (written by MROS as it held the stage) or `backfill` (at your approval).
    pub source: String,
    pub approval_id: Option<String>,
    pub at: i64,
    pub signature: String,
}

const COLUMNS: &str = "id, root_id, ticket_id, assignment_id, profile_id, harness_version_id, runtime, stage, held, source, approval_id, at, signature";

fn row(r: &rusqlite::Row) -> rusqlite::Result<Stored> {
    let held: String = r.get(8)?;
    Ok(Stored {
        id: r.get(0)?,
        root_id: r.get(1)?,
        ticket_id: r.get(2)?,
        assignment_id: r.get(3)?,
        profile_id: r.get(4)?,
        harness_version_id: r.get(5)?,
        runtime: r.get(6)?,
        stage: r.get(7)?,
        held: serde_json::from_str(&held).unwrap_or(Value::Null),
        source: r.get(9)?,
        approval_id: r.get(10)?,
        at: r.get(11)?,
        signature: r.get(12)?,
    })
}

fn verified(state: &Shared, rows: Vec<Stored>) -> Vec<(Stored, bool)> {
    rows.into_iter().map(|r| {
        let ok = crate::integrity::verify(&state.secrets, &payload(&r.id, &r), Some(&r.signature));
        (r, ok)
    }).collect()
}

/// A root's quality records, oldest first, each with whether it verifies.
pub fn of_root(state: &Shared, conn: &Connection, root_id: &str) -> Result<Vec<(Stored, bool)>> {
    let mut st = conn.prepare(&format!("SELECT {COLUMNS} FROM quality_records WHERE root_id = ?1 ORDER BY at, id"))?;
    let rows = st.query_map([root_id], row)?.collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(verified(state, rows))
}

/// I1.2e: a harness version's quality records, oldest first, each with whether it verifies.
pub fn of_version(state: &Shared, conn: &Connection, version_id: &str) -> Result<Vec<(Stored, bool)>> {
    let mut st = conn.prepare(&format!("SELECT {COLUMNS} FROM quality_records WHERE harness_version_id = ?1 ORDER BY at, id"))?;
    let rows = st.query_map([version_id], row)?.collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(verified(state, rows))
}

/// One assignment's quality record, with whether it verifies.
pub fn of_assignment(state: &Shared, conn: &Connection, assignment_id: &str) -> Result<Option<(Stored, bool)>> {
    let r: Option<Stored> = conn.query_row(&format!("SELECT {COLUMNS} FROM quality_records WHERE assignment_id = ?1"), [assignment_id], row).optional()?;
    Ok(r.map(|r| {
        let ok = crate::integrity::verify(&state.secrets, &payload(&r.id, &r), Some(&r.signature));
        (r, ok)
    }))
}

/// The assignments a verified quality record holds: turns that never went right.
pub fn held_assignments(state: &Shared, conn: &Connection) -> Result<BTreeSet<String>> {
    let mut st = conn.prepare(&format!("SELECT {COLUMNS} FROM quality_records"))?;
    let rows = st.query_map([], row)?.collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(verified(state, rows).into_iter().filter(|(_, ok)| *ok).map(|(r, _)| r.assignment_id).collect())
}

/// A group's quality records as stagnation's cases read them (`stagnation::Case::of`): one per held
/// turn, ended after `since`, its cause `judged-quality`, counted, its keys the categories held. A
/// record changed outside MROS is never counted, and is named.
pub fn of_group(state: &Shared, profile: &str, version: &str, runtime: &str, since: Option<i64>) -> Result<(Vec<Value>, Vec<String>)> {
    let since = since.unwrap_or(i64::MIN);
    let rows: Vec<(Stored, Option<db::Assignment>)> = state.store.read(|c| {
        let mut st = c.prepare(&format!("SELECT {COLUMNS} FROM quality_records WHERE profile_id = ?1 AND harness_version_id = ?2 AND runtime = ?3"))?;
        let rows = st.query_map(rusqlite::params![profile, version, runtime], row)?.collect::<rusqlite::Result<Vec<_>>>()?;
        let mut out = vec![];
        for r in rows {
            let a = db::assignment(c, &r.assignment_id)?;
            out.push((r, a));
        }
        Ok(out)
    })?;
    let (mut bodies, mut not_counted) = (vec![], vec![]);
    for (r, a) in rows {
        let ok = crate::integrity::verify(&state.secrets, &payload(&r.id, &r), Some(&r.signature));
        if !ok {
            not_counted.push(format!("{} (its quality record was changed outside MROS)", r.assignment_id));
            continue;
        }
        let Some(a) = a else { continue };
        let ended = a.ended_at.unwrap_or(r.at);
        if ended < since {
            continue;
        }
        bodies.push(case_body(&r, &a, ended));
    }
    Ok((bodies, not_counted))
}

/// A held turn as a diagnosis-shaped body for stagnation (`stagnation::Case::of`).
fn case_body(r: &Stored, a: &db::Assignment, ended: i64) -> Value {
    let held = r.held.as_array().cloned().unwrap_or_default();
    let mut categories: Vec<String> = held.iter().filter_map(|h| h["category"].as_str().map(String::from)).collect();
    categories.sort();
    categories.dedup();
    let signals: Vec<Value> = categories.iter().map(|k| json!({ "key": format!("quality:{k}"), "strength": "strong", "cause": "judged-quality" })).collect();
    json!({
        "version": 3, "assignment": r.assignment_id, "ticket": r.ticket_id, "attempt": a.attempt, "endedAt": ended,
        "profile": r.profile_id, "harnessVersion": r.harness_version_id, "runtime": r.runtime,
        "cause": "judged-quality", "certainty": "clear", "countsTowardRecurrence": true, "signals": signals, "competing": [],
        "says": format!("MROS's claim judge held {} of its claims ({}), at its {} stage", held.len(), categories.join(", "), r.stage),
        "taskOutcome": { "measured": false },
        "quality": { "record": r.id, "stage": r.stage, "held": held },
    })
}

/// The held claims of `pairs` (`{claim, why}`, as a stopped step or a card's quality lists them),
/// grouped by the assignment that wrote each, with each claim's version, text and category. A claim
/// whose reason isn't the agent's failure is left out, and so is one MROS didn't record.
fn by_assignment(records: &[(crate::research::Record, bool)], pairs: &[Value]) -> BTreeMap<String, Vec<Value>> {
    let mut out: BTreeMap<String, Vec<Value>> = BTreeMap::new();
    for p in pairs {
        let (Some(id), Some(why)) = (p["claim"].as_str(), p["why"].as_str()) else { continue };
        let Some(category) = category_of(why) else { continue };
        let Some((r, true)) = records.iter().find(|(r, _)| r.id == id) else { continue };
        if !r.author.starts_with("as_") {
            continue;
        }
        let entry = json!({ "claim": r.id, "version": r.version, "kind": r.body["kind"], "text": r.body["text"], "category": category });
        let list = out.entry(r.author.clone()).or_default();
        if !list.iter().any(|x| x["claim"] == r.id.as_str()) {
            list.push(entry);
        }
    }
    out
}

/// Records the held claims `pairs` of a root's stage, one record per assignment that wrote them,
/// once (an assignment already recorded is left as it was). Returns the records made.
pub fn record(state: &Shared, tx: &Connection, root_id: &str, stage: &str, pairs: &[Value], source: &str, approval: Option<&str>) -> Result<Vec<String>> {
    let records = crate::research::of_root(state, tx, root_id)?;
    let mut made = vec![];
    for (assignment_id, held) in by_assignment(&records, pairs) {
        let Some(a) = db::assignment(tx, &assignment_id)? else { continue };
        let Some(t) = db::ticket(tx, &a.ticket_id)? else { continue };
        let exists: Option<String> = tx.query_row("SELECT id FROM quality_records WHERE assignment_id = ?1", [&assignment_id], |r| r.get(0)).optional()?;
        if exists.is_some() {
            continue;
        }
        let r = Stored {
            id: new_id("qr"),
            root_id: root_id.to_string(),
            ticket_id: a.ticket_id.clone(),
            assignment_id: assignment_id.clone(),
            profile_id: t.profile_id.clone().unwrap_or_default(),
            harness_version_id: a.harness_version_id.clone().unwrap_or_default(),
            runtime: a.runtime.clone(),
            stage: stage.to_string(),
            held: json!(held),
            source: source.to_string(),
            approval_id: approval.map(String::from),
            at: now_ms(),
            signature: String::new(),
        };
        let signature = crate::integrity::sign(&state.secrets, &payload(&r.id, &r))?;
        tx.execute(
            &format!("INSERT INTO quality_records ({COLUMNS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)"),
            rusqlite::params![r.id, r.root_id, r.ticket_id, r.assignment_id, r.profile_id, r.harness_version_id, r.runtime, r.stage, r.held.to_string(), r.source, r.approval_id, r.at, signature],
        )?;
        let ids = EventIds { ticket_id: Some(r.ticket_id.clone()), assignment_id: Some(r.assignment_id.clone()), approval_id: r.approval_id.clone(), correlation_id: Some(root_id.to_string()), harness_version_id: Some(r.harness_version_id.clone()), runtime: Some(r.runtime.clone()), ..Default::default() };
        let categories: BTreeSet<&str> = held.iter().filter_map(|h| h["category"].as_str()).collect();
        insert_event(tx, "quality-recorded", "mros", &ids, &json!({ "record": r.id, "stage": stage, "held": held.len(), "categories": categories, "source": source }), Some(r.at), None)?;
        made.push(r.id);
    }
    Ok(made)
}

// ---------- the backfill, at your approval

/// The card recording the holds of a root's turns held before R3.2: each turn not yet recorded,
/// with its held claims, from the plan's own signed record.
pub fn backfill_request(state: &Shared, ticket_id: &str) -> Result<(String, String, Value)> {
    let (root, turns) = state.store.read(|c| {
        let t = crate::engine::verified_ticket(state, c, ticket_id)?;
        let root = crate::engine::verified_ticket(state, c, &t.root_id)?;
        let records = crate::research::of_root(state, c, &root.id)?;
        let recorded: BTreeSet<String> = of_root(state, c, &root.id)?.into_iter().map(|(r, _)| r.assignment_id).collect();
        let mut turns: Vec<Value> = vec![];
        for h in crate::engine::research_plan::past_holds(state, c, &root.id)? {
            let stage = h["stage"].as_str().unwrap_or_default().to_string();
            let pairs = h["held"].as_array().cloned().unwrap_or_default();
            for (assignment, held) in by_assignment(&records, &pairs) {
                if recorded.contains(&assignment) || turns.iter().any(|t| t["assignment"] == assignment.as_str()) {
                    continue;
                }
                let Some(a) = db::assignment(c, &assignment)? else { continue };
                let profile = db::ticket(c, &a.ticket_id)?.and_then(|t| t.profile_id).unwrap_or_default();
                turns.push(json!({ "assignment": assignment, "ticket": a.ticket_id, "stage": stage, "profile": profile, "harnessVersion": a.harness_version_id, "runtime": a.runtime, "held": held.iter().map(|x| json!({ "claim": x["claim"], "category": x["category"] })).collect::<Vec<_>>() }));
            }
        }
        Ok((root, turns))
    })?;
    if turns.is_empty() {
        bail!("“{}” has no held turn left to record: each is recorded already, or none was held", root.title);
    }
    let subject = json!({ "objective": root.id, "turns": turns });
    let claims: usize = turns.iter().map(|t| t["held"].as_array().map(Vec::len).unwrap_or(0)).sum();
    let mut per: BTreeMap<String, (usize, BTreeSet<String>)> = BTreeMap::new();
    for t in &turns {
        let e = per.entry(t["profile"].as_str().unwrap_or("?").to_string()).or_default();
        e.0 += 1;
        e.1.insert(t["ticket"].as_str().unwrap_or_default().to_string());
    }
    let who: Vec<String> = per.iter().map(|(p, (n, tickets))| format!("{} {n} turn{} on {} ticket{}", crate::profiles::definition(p).map(|d| d.name.to_string()).unwrap_or_else(|_| p.clone()), if *n == 1 { "" } else { "s" }, tickets.len(), if tickets.len() == 1 { "" } else { "s" })).collect();
    let plural = |n: usize, one: &str, many: &str| format!("{n} {}", if n == 1 { one } else { many });
    let title = format!("Record “{}”'s held turns as failures: {}, {}", root.title, plural(turns.len(), "turn", "turns"), plural(claims, "claim", "claims"));
    let detail = format!(
        "MROS's claim judge held claims in {} of “{}”'s turns before MROS recorded such holds as failures (R3.2): {}. Approving records each as a quality record, signed, from MROS's own signed records: the plan's stopped steps and its choice cards. Nothing is judged again, and nothing an agent wrote changes. R1's loop then counts them: a profile's harness version with held turns on {} different tickets in {} days is proposed for improvement, which changes nothing until you decide. It spends no money.",
        turns.len(), root.title, who.join("; "), crate::stagnation::thresholds(state).min_tickets, crate::stagnation::thresholds(state).window_days
    );
    Ok((title, detail, subject))
}

/// Records what an approved backfill card covers, once: its subject, computed again now, must be
/// exactly what was approved.
pub fn backfill_apply(state: &Shared, approval: &Approval) -> Result<Value> {
    let root_id = approval.subject["objective"].as_str().context("the approval names no objective")?.to_string();
    let (_, _, subject) = backfill_request(state, &root_id)?;
    if crate::approvals::subject_sha(&subject) != approval.subject_sha256 {
        bail!("since this card was made, what it would record changed, so nothing was recorded. Ask again");
    }
    let approval = crate::approvals::consume(state, &approval.id, BACKFILL_KIND, &crate::approvals::subject_sha(&subject))?;
    let made = state.store.write(|tx| {
        let mut made = vec![];
        let holds = crate::engine::research_plan::past_holds(state, tx, &root_id)?;
        for h in holds {
            let stage = h["stage"].as_str().unwrap_or_default().to_string();
            let pairs = h["held"].as_array().cloned().unwrap_or_default();
            made.extend(record(state, tx, &root_id, &stage, &pairs, "backfill", Some(&approval.id))?);
        }
        Ok(made)
    })?;
    let _ = crate::stagnation::evaluate_all(state);
    Ok(json!({ "objective": root_id, "recorded": made }))
}

/// A root's quality records, as its Research view shows them.
pub fn view(state: &Shared, conn: &Connection, root_id: &str) -> Result<Value> {
    Ok(json!(of_root(state, conn, root_id)?
        .into_iter()
        .map(|(r, ok)| json!({ "id": r.id, "ticket": r.ticket_id, "assignment": r.assignment_id, "profile": r.profile_id, "stage": r.stage, "held": r.held, "source": r.source, "approval": r.approval_id, "at": r.at, "verified": ok }))
        .collect::<Vec<_>>()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A held turn is a counted case of its own, its cause judged quality, its keys the categories,
    /// and held turns on enough tickets trip stagnation's quality rule, never its process rule.
    #[test]
    fn a_held_turn_is_a_counted_case_that_trips_the_quality_rule() {
        let a = |id: &str, ticket: &str| db::Assignment {
            id: id.into(), ticket_id: ticket.into(), attempt: 1, runtime: "opencode".into(), model: None, harness_version_id: Some("hv_1".into()),
            workspace: String::new(), dir: String::new(), session_id: None, pid: None, pid_start: None, status: "ended".into(), outcome: Some("ready".into()),
            deadline_at: None, events_offset: 0, usage: Value::Null, created_at: 0, started_at: None, ended_at: Some(10), signature: String::new(),
        };
        let r = |id: &str, ticket: &str| Stored {
            id: format!("qr_{id}"), root_id: "tk_root".into(), ticket_id: ticket.into(), assignment_id: id.into(), profile_id: "research-critic".into(),
            harness_version_id: "hv_1".into(), runtime: "opencode".into(), stage: "critique".into(),
            held: json!([{ "claim": "rr_c1", "version": 1, "kind": "finding", "text": "x", "category": "overstated" }, { "claim": "rr_i1", "version": 1, "kind": "inference", "text": "y", "category": "rests-on-held" }]),
            source: "hold".into(), approval_id: None, at: 5, signature: String::new(),
        };
        let bodies: Vec<Value> = [("as_1", "tk_1"), ("as_2", "tk_2"), ("as_3", "tk_3")].iter().map(|(id, t)| case_body(&r(id, t), &a(id, t), 10)).collect();
        let cases: Vec<crate::stagnation::Case> = bodies.iter().filter_map(crate::stagnation::Case::of).collect();
        assert_eq!(cases.len(), 3);
        assert!(cases.iter().all(|c| c.counts && c.cause.as_deref() == Some("judged-quality") && c.keys == ["quality:overstated", "quality:rests-on-held"]), "{cases:?}");
        assert!(crate::stagnation::quality_trip(&cases, 0, 3).is_some_and(|h| h.len() == 3));
        assert!(crate::stagnation::quality_trip(&cases, 0, 4).is_none());
        assert!(crate::stagnation::process_trip(&cases, 0, 1).is_none(), "a hold is never counted as a process failure too");
        assert!(crate::stagnation::implementation_kinds(&cases).is_empty());
    }

    /// Each reason a stage is held for maps to its category, the judge's own words checked: a
    /// pending or unjudged claim, and one MROS's own check failed, are no hold of the agent's here.
    #[test]
    fn a_held_claims_reason_maps_to_its_category() {
        use crate::judge::{link_standing, LinkJudgment};
        let j = |verdict: &str, kind: &str| LinkJudgment { verified: true, outcome: Some("judged".into()), verdict: Some(verdict.into()), passage_kind: Some(kind.into()), calibrated: true };
        let cat = |claim_kind: &str, l: LinkJudgment| category_of(link_standing(claim_kind, &l).1);
        assert_eq!(cat("finding", j("partly-supports", "reported-result")), Some("overstated"));
        assert_eq!(cat("finding", j("supports", "authors-interpretation")), Some("mislabelled"));
        assert_eq!(cat("paper-claim", j("supports", "others-work")), Some("misattributed"));
        assert_eq!(cat("finding", j("does-not-support", "reported-result")), Some("does-not-support"));
        assert_eq!(cat("finding", j("contradicts", "reported-result")), Some("contradicts"));
        assert_eq!(cat("finding", j("supports", "reported-result")), None, "a supported claim holds nothing");
        assert_eq!(cat("finding", j("uncertain", "reported-result")), None);
        assert_eq!(cat("finding", LinkJudgment { verified: true, outcome: Some("unavailable".into()), ..Default::default() }), None, "the judge's own failure is no hold of the agent's");
        assert_eq!(cat("finding", LinkJudgment { verified: true, ..Default::default() }), None, "pending");
        assert_eq!(category_of("an inference: it stands on its premises"), Some("rests-on-held"));
        assert_eq!(category_of("its judge couldn't judge it"), None);
    }
}

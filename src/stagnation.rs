//! R1.3: a harness's recurring difficulties, turned into proposals for you.
//!
//! **The rules** judge "ineffective harness" across tickets, for one agent profile's harness
//! version on one runtime, over a window (thresholds you set in Settings):
//! - **process:** counted process failures on `minTickets` different tickets;
//! - **implementation:** counted implementation errors of the same kind (a signal's key, as R1.2
//!   records it: `run:exited`, `check:command:exited`…) on `minTickets` different tickets;
//! - **demonstrated stagnation (the R1 revision):** one ticket's last `stagnationAttempts`
//!   consecutive attempts each failed the same task criterion (format 3), each counted. It is
//!   weaker evidence than recurrence across tickets, and its proposal says so;
//! - **cost:** the cost per completed ticket at least `costRatio` times the profile's earlier
//!   versions' on the same runtime, each side with `minCompleted` completed tickets. It compares
//!   different objectives, and its proposal says so. Cost is one source per assignment: the
//!   gateway's ledger when its calls went through it, else the cost its runtime reported. Codex
//!   reports none, so this rule never applies to it.
//!
//! Only diagnoses that count toward recurrence are counted (R1.2: an implementation error or a
//! process failure resting on a strong signal), never a research outcome, an environmental limit,
//! insufficient evidence or an undetermined diagnosis. Each is read verified: one changed outside
//! MROS is named, and never counted.
//!
//! **One turn, one rule** (`docs/R1-REVISION.md` § Clarifications, 5): the cross-ticket rules run
//! first, then stagnation. A turn that is evidence for one rule's proposal (any slot's, open or
//! dismissed, of any generation, or one made in the same evaluation) is never counted by another,
//! so the same failures never raise two proposals.
//!
//! **Every proposal carries its evidence and its uncertainty:** each counted turn with its cause,
//! certainty and competing causes, its failed criteria (expected and observed, format 3), and in
//! words what remains uncertain: the harness is one explanation of a recurrence, never a
//! demonstrated one, until a TaskBench run reproduces it and generalizes to held-out turns.
//!
//! **When a rule trips:** a signed proposal with its evidence, a `stagnation-detected` event and a
//! notice. Nothing changes: no approval is asked for and no harness is touched. One proposal per
//! rule (and kind) is open at a time, made once however many assignments end at once; after you
//! dismiss it, a new one needs failures after the dismissal.

use crate::server::Shared;
use crate::store::{insert_event, now_ms, EventIds};
use anyhow::{bail, Context, Result};
use rusqlite::OptionalExtension;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

const SETTING: &str = "stagnation";
const DAY_MS: i64 = 86_400_000;

/// The rules' thresholds, yours to set in Settings.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Thresholds {
    pub window_days: u32,
    pub min_tickets: u32,
    pub cost_ratio: f64,
    pub min_completed: u32,
    /// Demonstrated stagnation: how many consecutive attempts of one ticket fail the same criterion.
    pub stagnation_attempts: u32,
}

pub const DEFAULTS: Thresholds = Thresholds { window_days: 14, min_tickets: 3, cost_ratio: 2.0, min_completed: 3, stagnation_attempts: 3 };

impl Thresholds {
    pub fn json(&self) -> Value {
        json!({ "windowDays": self.window_days, "minTickets": self.min_tickets, "costRatio": self.cost_ratio, "minCompleted": self.min_completed, "stagnationAttempts": self.stagnation_attempts })
    }

    /// From a body, field by field over `base`; refused unless each is within its bounds.
    pub fn from(body: &Value, base: Thresholds) -> Result<Thresholds> {
        let int = |k: &str, d: u32, lo: u32, hi: u32| -> Result<u32> {
            match &body[k] {
                Value::Null => Ok(d),
                v => v.as_u64().filter(|n| (lo as u64..=hi as u64).contains(n)).map(|n| n as u32).with_context(|| format!("{k} is a whole number from {lo} to {hi}")),
            }
        };
        let ratio = match &body["costRatio"] {
            Value::Null => base.cost_ratio,
            v => v.as_f64().filter(|r| r.is_finite() && (1.1..=100.0).contains(r)).context("costRatio is a number from 1.1 to 100")?,
        };
        Ok(Thresholds {
            window_days: int("windowDays", base.window_days, 1, 365)?,
            min_tickets: int("minTickets", base.min_tickets, 2, 100)?,
            cost_ratio: ratio,
            min_completed: int("minCompleted", base.min_completed, 1, 100)?,
            stagnation_attempts: int("stagnationAttempts", base.stagnation_attempts, 2, 20)?,
        })
    }
}

/// The thresholds in force: yours, or the defaults where you set none.
pub fn thresholds(state: &Shared) -> Thresholds {
    state.store.get_setting(SETTING).ok().flatten().and_then(|v| Thresholds::from(&v, DEFAULTS).ok()).unwrap_or(DEFAULTS)
}

/// Sets them (the API asks for your presence first).
pub fn set_thresholds(state: &Shared, body: &Value) -> Result<Thresholds> {
    if !body.is_object() {
        bail!("the thresholds are a JSON object");
    }
    let t = Thresholds::from(body, thresholds(state))?;
    state.store.set_setting(SETTING, &t.json())?;
    Ok(t)
}

// ---------- the rules, over facts

/// One diagnosed assignment of a group, as its verified diagnosis says.
#[derive(Debug, Clone, Default)]
pub struct Case {
    pub assignment: String,
    pub ticket: String,
    pub ended_at: i64,
    pub cause: Option<String>,
    pub certainty: Option<String>,
    pub counts: bool,
    /// The keys of its cause's strong signals (format 2 on).
    pub keys: Vec<String>,
    pub format: u64,
    pub says: String,
    /// Its attempt on its ticket.
    pub attempt: u64,
    /// The causes its diagnosis leaves possible beside its own.
    pub competing: Vec<String>,
    /// Format 3: its task criteria were measured, and those that failed (each with its index, kind,
    /// what it expects and what MROS found).
    pub task_measured: bool,
    pub failed_criteria: Vec<Value>,
}

impl Case {
    pub fn of(body: &Value) -> Option<Case> {
        let cause = body["cause"].as_str().map(String::from);
        let keys = body["signals"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|s| s["strength"] == "strong" && cause.as_deref().is_some_and(|c| s["cause"] == c))
            .filter_map(|s| s["key"].as_str().map(String::from))
            .collect();
        Some(Case {
            assignment: body["assignment"].as_str()?.to_string(),
            ticket: body["ticket"].as_str()?.to_string(),
            ended_at: body["endedAt"].as_i64()?,
            cause,
            certainty: body["certainty"].as_str().map(String::from),
            counts: body["countsTowardRecurrence"] == true,
            keys,
            format: body["version"].as_u64().unwrap_or(1),
            says: body["says"].as_str().unwrap_or_default().to_string(),
            attempt: body["attempt"].as_u64().unwrap_or(0),
            competing: body["competing"].as_array().into_iter().flatten().filter_map(|c| c.as_str().map(String::from)).collect(),
            task_measured: body["taskOutcome"]["measured"] == true,
            failed_criteria: body["taskOutcome"]["criteria"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|c| c["result"] == "failed")
                .map(|c| json!({ "index": c["index"], "kind": c["kind"], "expects": c["expects"], "detail": c["detail"] }))
                .collect(),
        })
    }

    /// The indexes of its task criteria that failed.
    fn failed(&self) -> BTreeSet<u64> {
        self.failed_criteria.iter().filter_map(|c| c["index"].as_u64()).collect()
    }
}

/// The counted cases `pick` chooses, ended after `since`: one per ticket, its latest, so a
/// ticket's retries count once.
pub fn per_ticket<'a>(cases: &'a [Case], since: i64, pick: impl Fn(&Case) -> bool) -> Vec<&'a Case> {
    let mut latest: BTreeMap<&str, &Case> = BTreeMap::new();
    for c in cases.iter().filter(|c| c.counts && c.ended_at > since && pick(c)) {
        match latest.get(c.ticket.as_str()) {
            Some(seen) if seen.ended_at >= c.ended_at => {}
            _ => {
                latest.insert(&c.ticket, c);
            }
        }
    }
    let mut out: Vec<&Case> = latest.into_values().collect();
    out.sort_by(|a, b| a.ended_at.cmp(&b.ended_at).then(a.assignment.cmp(&b.assignment)));
    out
}

/// Process failures on enough different tickets.
pub fn process_trip(cases: &[Case], since: i64, min: usize) -> Option<Vec<&Case>> {
    let hit = per_ticket(cases, since, |c| c.cause.as_deref() == Some("process"));
    (hit.len() >= min).then_some(hit)
}

/// The kinds of implementation error among the cases (format 2 on: a format-1 diagnosis has no
/// kinds, and none is invented for it).
pub fn implementation_kinds(cases: &[Case]) -> BTreeSet<String> {
    cases.iter().filter(|c| c.counts && c.format >= 2 && c.cause.as_deref() == Some("implementation")).flat_map(|c| c.keys.iter().cloned()).collect()
}

/// R3.2: turns whose claims MROS's claim judge held, on enough different tickets.
pub fn quality_trip(cases: &[Case], since: i64, min: usize) -> Option<Vec<&Case>> {
    let hit = per_ticket(cases, since, |c| c.cause.as_deref() == Some("judged-quality"));
    (hit.len() >= min).then_some(hit)
}

/// One kind of implementation error on enough different tickets.
pub fn implementation_trip<'a>(cases: &'a [Case], key: &str, since: i64, min: usize) -> Option<Vec<&'a Case>> {
    let hit = per_ticket(cases, since, |c| c.format >= 2 && c.cause.as_deref() == Some("implementation") && c.keys.iter().any(|k| k == key));
    (hit.len() >= min).then_some(hit)
}

/// Demonstrated stagnation on one ticket: its latest counted attempts, consecutive and of format 3,
/// each failing a criterion they all failed, at least `min` of them. Returns that criterion's
/// index (the lowest, when several) and the attempts, oldest first.
pub fn stagnation_trip<'a>(cases: &'a [Case], ticket: &str, since: i64, min: usize) -> Option<(u64, Vec<&'a Case>)> {
    let mut mine: Vec<&Case> = cases.iter().filter(|c| c.ticket == ticket && c.ended_at > since).collect();
    mine.sort_by(|a, b| a.attempt.cmp(&b.attempt).then(a.ended_at.cmp(&b.ended_at)));
    let mut common: Option<BTreeSet<u64>> = None;
    let mut streak: Vec<&Case> = vec![];
    for c in mine.iter().rev() {
        let next_attempt = streak.last().map(|s| s.attempt);
        if !(c.counts && c.format >= 3 && c.task_measured) || next_attempt.is_some_and(|n| c.attempt + 1 != n) {
            break;
        }
        let both: BTreeSet<u64> = match &common {
            None => c.failed(),
            Some(s) => s.intersection(&c.failed()).copied().collect(),
        };
        if both.is_empty() {
            break;
        }
        common = Some(both);
        streak.push(c);
    }
    streak.reverse();
    (streak.len() >= min).then(|| (common.and_then(|s| s.first().copied()).unwrap_or(0), streak))
}

/// What a rule over turns found: its rule and slot key, its generation, and the turns it rests on.
#[derive(Debug, Clone)]
pub struct TurnTrip<'a> {
    pub rule: &'static str,
    pub key: String,
    pub generation: i64,
    pub since: i64,
    pub hit: Vec<&'a Case>,
}

/// The rules over turns, in order (process, implementation by kind, then stagnation by ticket),
/// each over the turns no other slot has counted: those `claimed` (assignment → slot, from the
/// group's stored proposals) and those an earlier rule counted here. `slot(rule, key)` is the
/// slot's next generation and what counts from, or `None` while its proposal is open.
pub fn turn_trips<'a>(cases: &'a [Case], claimed: &BTreeMap<String, String>, slot: &dyn Fn(&str, &str) -> Option<(i64, i64)>, t: &Thresholds) -> Vec<TurnTrip<'a>> {
    let mut claimed = claimed.clone();
    let mut out: Vec<TurnTrip<'a>> = vec![];
    let free = |claimed: &BTreeMap<String, String>, me: &str| -> Vec<Case> { cases.iter().filter(|c| claimed.get(&c.assignment).is_none_or(|s| s == me)).cloned().collect() };
    let mut take = |claimed: &mut BTreeMap<String, String>, rule: &'static str, key: String, generation: i64, since: i64, hit: Vec<&Case>| {
        let me = format!("{rule}|{key}");
        // A turn may be two cases (its diagnosis, and R3.2's quality record): each is found by its
        // assignment and its cause.
        let hit: Vec<&'a Case> = hit.iter().filter_map(|h| cases.iter().find(|c| c.assignment == h.assignment && c.cause == h.cause)).collect();
        for c in &hit {
            claimed.insert(c.assignment.clone(), me.clone());
        }
        out.push(TurnTrip { rule, key, generation, since, hit });
    };
    let min = t.min_tickets as usize;
    if let Some((generation, since)) = slot("process", "") {
        let mine = free(&claimed, "process|");
        if let Some(hit) = process_trip(&mine, since, min) {
            take(&mut claimed, "process", String::new(), generation, since, hit);
        }
    }
    for key in implementation_kinds(cases) {
        let me = format!("implementation|{key}");
        if let Some((generation, since)) = slot("implementation", &key) {
            let mine = free(&claimed, &me);
            if let Some(hit) = implementation_trip(&mine, &key, since, min) {
                take(&mut claimed, "implementation", key, generation, since, hit);
            }
        }
    }
    if let Some((generation, since)) = slot("quality", "") {
        let mine = free(&claimed, "quality|");
        if let Some(hit) = quality_trip(&mine, since, min) {
            take(&mut claimed, "quality", String::new(), generation, since, hit);
        }
    }
    let tickets: BTreeSet<&str> = cases.iter().filter(|c| c.format >= 3).map(|c| c.ticket.as_str()).collect();
    for ticket in tickets {
        // Its slot is the ticket and the criterion; which criterion is known only once it trips,
        // so each of its criteria's slots is asked.
        let mine = free(&claimed, "");
        let mine: Vec<Case> = mine.into_iter().filter(|c| c.ticket == ticket).collect();
        let Some((index, _)) = stagnation_trip(&mine, ticket, i64::MIN, t.stagnation_attempts as usize) else { continue };
        let key = format!("{ticket}#{index}");
        let me = format!("stagnation|{key}");
        if let Some((generation, since)) = slot("stagnation", &key) {
            let mine: Vec<Case> = free(&claimed, &me).into_iter().filter(|c| c.ticket == ticket).collect();
            if let Some((i, hit)) = stagnation_trip(&mine, ticket, since, t.stagnation_attempts as usize) {
                if i == index {
                    take(&mut claimed, "stagnation", key, generation, since, hit);
                }
            }
        }
    }
    out
}

/// What remains uncertain about a rule's finding, in words.
pub fn uncertainty(rule: &str, hit: &[&Case]) -> String {
    let unsure: Vec<String> = hit.iter().filter(|c| c.certainty.as_deref() != Some("clear")).map(|c| format!("{} ({})", c.assignment, c.competing.join(" or "))).collect();
    let others = if unsure.is_empty() { "Each turn's cause is clear in MROS's records.".to_string() } else { format!("Another cause is possible for {}: {}.", if unsure.len() == 1 { "one turn" } else { "some turns" }, unsure.join("; ")) };
    let base = match rule {
        "stagnation" => "It rests on one ticket only: weaker evidence than a recurrence across tickets. The task itself may be beyond what any harness can do with this model, or its criterion may be wrong.",
        "cost" => "Its two sides worked on different objectives, so the cost may reflect their work rather than the harness.",
        "quality" => "Its holds are MROS's claim judge's verdicts, a calibrated model's judgment and never MROS's verification. They may reflect the judge's limits (it sees only a claim and its passage, never a paper's authors), the passages' ambiguity, or the tasks, as much as the harness.",
        _ => "The harness is one explanation of a recurrence, not a demonstrated one: the tickets' own difficulty or the model may explain it too.",
    };
    format!("{base} {others} What would tell: a TaskBench run that reproduces these failures under the base harness and shows a candidate generalizing to held-out turns, with its sample sizes.")
}

/// A ticket's cost and whether it was completed.
#[derive(Debug, Clone, PartialEq)]
pub struct TicketCost {
    pub ticket: String,
    pub cost: f64,
    pub done: bool,
}

/// The cost per completed ticket on each side, and their ratio.
#[derive(Debug, Clone, PartialEq)]
pub struct CostFinding {
    pub current: f64,
    pub earlier: f64,
    pub ratio: f64,
    pub current_done: usize,
    pub earlier_done: usize,
}

/// All of a side's spending over its completed tickets.
fn per_completed(side: &[TicketCost]) -> (f64, usize) {
    let done = side.iter().filter(|t| t.done).count();
    let spent: f64 = side.iter().map(|t| t.cost).filter(|c| c.is_finite() && *c > 0.0).sum();
    (if done > 0 { spent / done as f64 } else { f64::NAN }, done)
}

/// The cost per completed ticket far above the earlier versions': at least `ratio` times, each
/// side with enough completed tickets, and the earlier versions' cost known (above zero).
pub fn cost_trip(current: &[TicketCost], earlier: &[TicketCost], t: &Thresholds) -> Option<CostFinding> {
    let (now, now_done) = per_completed(current);
    let (before, before_done) = per_completed(earlier);
    let enough = now_done >= t.min_completed as usize && before_done >= t.min_completed as usize;
    if !enough || !(before > 0.0) || !now.is_finite() {
        return None;
    }
    let ratio = now / before;
    (ratio >= t.cost_ratio).then_some(CostFinding { current: now, earlier: before, ratio, current_done: now_done, earlier_done: before_done })
}

// ---------- the records

/// A profile's harness version on one runtime: what the rules judge.
#[derive(Debug, Clone, PartialEq)]
pub struct Group {
    pub profile: String,
    pub version: String,
    pub runtime: String,
}

fn proposal_payload(id: &str, g: &Group, rule: &str, key: &str, generation: i64, created_at: i64, body: &str) -> String {
    format!("stagnation-proposal/1|{id}|{}|{}|{}|{rule}|{key}|{generation}|{created_at}|{}", g.profile, g.version, g.runtime, crate::gateway::sha256_hex(body.as_bytes()))
}

/// I1.2e: a harness version's stagnation proposals, oldest first, each with whether it verifies.
pub fn proposals_of_version(state: &Shared, conn: &rusqlite::Connection, version_id: &str) -> Result<Vec<Value>> {
    let mut st = conn.prepare("SELECT id, profile_id, version_id, runtime, rule, key, generation, created_at, body, signature FROM stagnation_proposals WHERE version_id = ?1 ORDER BY created_at, id")?;
    let rows = st
        .query_map([version_id], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?, r.get::<_, String>(4)?, r.get::<_, String>(5)?, r.get::<_, i64>(6)?, r.get::<_, i64>(7)?, r.get::<_, String>(8)?, r.get::<_, String>(9)?))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows
        .into_iter()
        .map(|(id, profile, version, runtime, rule, key, generation, created_at, body, signature)| {
            let g = Group { profile: profile.clone(), version: version.clone(), runtime: runtime.clone() };
            let ok = crate::integrity::verify(&state.secrets, &proposal_payload(&id, &g, &rule, &key, generation, created_at, &body), Some(&signature));
            json!({ "id": id, "profileId": profile, "versionId": version, "runtime": runtime, "rule": rule, "key": key, "generation": generation, "createdAt": created_at, "body": serde_json::from_str::<Value>(&body).unwrap_or(Value::Null), "verified": ok })
        })
        .collect())
}

fn dismissal_payload(proposal: &str, at: i64) -> String {
    format!("stagnation-dismissal/1|{proposal}|{at}")
}

/// A stored proposal, with whether it verifies and when you dismissed it.
#[derive(Debug, Clone)]
struct Stored {
    id: String,
    generation: i64,
    body: Value,
    verified: bool,
    dismissed_at: Option<i64>,
}

fn stored(state: &Shared, rows: Vec<(String, String, String, String, String, String, i64, i64, String, String)>) -> Result<Vec<Stored>> {
    let mut out = vec![];
    for (id, profile, version, runtime, rule, key, generation, created_at, body, signature) in rows {
        let g = Group { profile, version, runtime };
        let verified = crate::integrity::verify(&state.secrets, &proposal_payload(&id, &g, &rule, &key, generation, created_at, &body), Some(&signature));
        let dismissal: Option<(i64, String)> = state.store.read(|c| Ok(c.query_row("SELECT at, signature FROM stagnation_dismissals WHERE proposal_id = ?1", [&id], |r| Ok((r.get(0)?, r.get(1)?))).optional()?))?;
        let dismissed_at = dismissal.filter(|(at, sig)| crate::integrity::verify(&state.secrets, &dismissal_payload(&id, *at), Some(sig))).map(|(at, _)| at);
        let mut body: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
        body["id"] = json!(id);
        out.push(Stored { id, generation, body, verified, dismissed_at });
    }
    Ok(out)
}

const COLUMNS: &str = "id, profile_id, version_id, runtime, rule, key, generation, created_at, body, signature";

type Row = (String, String, String, String, String, String, i64, i64, String, String);

fn row(r: &rusqlite::Row) -> rusqlite::Result<Row> {
    Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?, r.get(8)?, r.get(9)?))
}

/// The latest proposal of a slot (its rule and kind, for a group).
fn latest(state: &Shared, g: &Group, rule: &str, key: &str) -> Result<Option<Stored>> {
    let rows: Vec<Row> = state.store.read(|c| {
        let mut st = c.prepare(&format!("SELECT {COLUMNS} FROM stagnation_proposals WHERE profile_id = ?1 AND version_id = ?2 AND runtime = ?3 AND rule = ?4 AND key = ?5 ORDER BY generation DESC LIMIT 1"))?;
        let rows = st.query_map(rusqlite::params![g.profile, g.version, g.runtime, rule, key], row)?.collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    })?;
    Ok(stored(state, rows)?.pop())
}

/// One assignment's cost: the gateway's ledger when its calls went through it, else what its
/// runtime reported; never both.
fn assignment_cost(c: &rusqlite::Connection, a: &crate::engine::db::Assignment) -> Result<f64> {
    let (calls, spent): (i64, f64) = c.query_row(
        "SELECT COUNT(*), COALESCE(SUM(COALESCE(actual_usd, estimated_usd, reserved_usd)), 0) FROM model_calls WHERE run_id = ?1 AND status NOT IN ('rejected', 'in_flight')",
        [&a.id],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    Ok(if calls > 0 { spent } else { a.usage["reportedUsd"].as_f64().unwrap_or(0.0) })
}

/// Each ticket's cost (all its ended assignments) and whether it is done.
fn ticket_costs(state: &Shared, tickets: &BTreeSet<String>) -> Result<Vec<TicketCost>> {
    state.store.read(|c| {
        let mut out = vec![];
        for t in tickets {
            let mut cost = 0.0;
            for a in crate::engine::db::assignments_of(c, t)?.iter().filter(|a| a.status == "ended") {
                cost += assignment_cost(c, a)?;
            }
            let done = crate::engine::current_status(state, c, t)?.is_some_and(|s| s.status == "done");
            out.push(TicketCost { ticket: t.clone(), cost, done });
        }
        Ok(out)
    })
}

/// What a rule found, before it is a proposal.
struct Trip {
    rule: &'static str,
    key: String,
    generation: i64,
    since: i64,
    evidence: Vec<Value>,
    tickets: usize,
    says: String,
    cost: Option<Value>,
    uncertainty: String,
}

/// Each slot a rule over turns could fill now: process, each implementation kind, and each
/// ticket's criteria for stagnation.
fn candidate_slots(cases: &[Case], t: &Thresholds) -> Vec<(String, String)> {
    let mut out = vec![("process".to_string(), String::new())];
    out.extend(implementation_kinds(cases).into_iter().map(|k| ("implementation".to_string(), k)));
    out.push(("quality".to_string(), String::new()));
    let tickets: BTreeSet<&str> = cases.iter().filter(|c| c.format >= 3).map(|c| c.ticket.as_str()).collect();
    for ticket in tickets {
        if let Some((index, _)) = stagnation_trip(cases, ticket, i64::MIN, t.stagnation_attempts as usize) {
            out.push(("stagnation".to_string(), format!("{ticket}#{index}")));
        }
    }
    out
}

/// The turns the group's stored proposals rest on (every generation, open or dismissed), each with
/// its slot (`rule|key`); one changed outside MROS isn't read.
fn claimed_turns(state: &Shared, g: &Group) -> Result<BTreeMap<String, String>> {
    let rows: Vec<Row> = state.store.read(|c| {
        let mut st = c.prepare(&format!("SELECT {COLUMNS} FROM stagnation_proposals WHERE profile_id = ?1 AND version_id = ?2 AND runtime = ?3"))?;
        let rows = st.query_map(rusqlite::params![g.profile, g.version, g.runtime], row)?.collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    })?;
    let mut out = BTreeMap::new();
    for s in stored(state, rows)?.into_iter().filter(|s| s.verified) {
        let me = format!("{}|{}", s.body["rule"].as_str().unwrap_or_default(), s.body["key"].as_str().unwrap_or_default());
        for e in s.body["evidence"].as_array().into_iter().flatten() {
            if let Some(a) = e["assignment"].as_str() {
                out.entry(a.to_string()).or_insert_with(|| me.clone());
            }
        }
    }
    Ok(out)
}

/// Runs the rules for the group of a diagnosis just decided (R1.2), and makes a proposal for
/// each that trips. Errors are logged: the rules never stop an assignment's end.
pub fn after_diagnosis(state: &Shared, diagnosis: &Value) {
    let (Some(profile), Some(version)) = (diagnosis["profile"].as_str(), diagnosis["harnessVersion"].as_str()) else { return };
    let g = Group { profile: profile.into(), version: version.into(), runtime: diagnosis["runtime"].as_str().unwrap_or_default().into() };
    if let Err(e) = evaluate(state, &g) {
        eprintln!("mros: the stagnation rules for {} on {} were not run: {e:#}", g.profile, g.runtime);
    }
}

/// The rules for one group: the proposals made now.
pub fn evaluate(state: &Shared, g: &Group) -> Result<Vec<Value>> {
    let t = thresholds(state);
    let now = now_ms();
    let from = now - t.window_days as i64 * DAY_MS;
    let (bodies, mut not_counted) = crate::diagnosis::of_group(state, &g.profile, &g.version, &g.runtime, Some(from))?;
    // R3.2: and its held turns, from their quality records.
    let (quality, quality_not_counted) = crate::quality::of_group(state, &g.profile, &g.version, &g.runtime, Some(from))?;
    not_counted.extend(quality_not_counted);
    let cases: Vec<Case> = bodies.iter().chain(quality.iter()).filter_map(Case::of).collect();
    // A slot's next proposal: none while one is open; after a dismissal, the next generation,
    // over what ended after it.
    let slot = |rule: &str, key: &str| -> Result<Option<(i64, i64)>> {
        Ok(match latest(state, g, rule, key)? {
            None => Some((0, from)),
            Some(s) if s.verified => s.dismissed_at.map(|at| (s.generation + 1, at.max(from))),
            // Changed outside MROS: nothing is proposed over it.
            Some(_) => None,
        })
    };
    let evidence = |hit: &[&Case]| -> Vec<Value> {
        hit.iter()
            .map(|c| json!({ "assignment": c.assignment, "ticket": c.ticket, "attempt": c.attempt, "endedAt": c.ended_at, "cause": c.cause, "certainty": c.certainty, "competing": c.competing, "says": c.says, "failedCriteria": c.failed_criteria }))
            .collect()
    };
    // The turns other slots' proposals already rest on: never counted again (one turn, one rule).
    let claimed = claimed_turns(state, g)?;
    let mut slots: BTreeMap<(String, String), Option<(i64, i64)>> = BTreeMap::new();
    for (rule, key) in candidate_slots(&cases, &t) {
        let s = slot(&rule, &key)?;
        slots.insert((rule, key), s);
    }
    let lookup = |rule: &str, key: &str| -> Option<(i64, i64)> { slots.get(&(rule.to_string(), key.to_string())).copied().flatten() };
    let mut trips: Vec<Trip> = vec![];
    for tt in turn_trips(&cases, &claimed, &lookup, &t) {
        let n = tt.hit.len();
        let says = match tt.rule {
            "process" => format!("Process failures on {n} different tickets"),
            "implementation" => format!("The same implementation error ({}) on {n} different tickets", tt.key),
            "quality" => format!("MROS's claim judge held claims in turns on {n} different tickets"),
            _ => {
                let expects = tt.hit.last().and_then(|c| c.failed_criteria.iter().find(|x| format!("{}#{}", c.ticket, x["index"]) == tt.key)).and_then(|x| x["expects"].as_str()).unwrap_or("its criterion");
                format!("One ticket's last {n} consecutive attempts each failed the same criterion ({expects})")
            }
        };
        let tickets = tt.hit.iter().map(|c| c.ticket.as_str()).collect::<BTreeSet<_>>().len();
        trips.push(Trip { rule: tt.rule, uncertainty: uncertainty(tt.rule, &tt.hit), key: tt.key, generation: tt.generation, since: tt.since, tickets, says, evidence: evidence(&tt.hit), cost: None });
    }
    if let Some((generation, since)) = slot("cost", "")? {
        let current: BTreeSet<String> = cases.iter().filter(|c| c.ended_at > since).map(|c| c.ticket.clone()).collect();
        let mut earlier_tickets = BTreeSet::new();
        for v in crate::profiles::versions_before(state, &g.profile, &g.version)? {
            let (earlier, _) = crate::diagnosis::of_group(state, &g.profile, &v, &g.runtime, None)?;
            earlier_tickets.extend(earlier.iter().filter_map(|b| b["ticket"].as_str().map(String::from)));
        }
        if !current.is_empty() && !earlier_tickets.is_empty() {
            let (now_costs, earlier_costs) = (ticket_costs(state, &current)?, ticket_costs(state, &earlier_tickets)?);
            if let Some(f) = cost_trip(&now_costs, &earlier_costs, &t) {
                let says = format!(
                    "${:.4} a completed ticket, {:.1} times its earlier versions' ${:.4} ({} and {} completed tickets). They worked on different objectives, so this compares their work, not one task",
                    f.current, f.ratio, f.earlier, f.current_done, f.earlier_done
                );
                let cost = json!({ "current": f.current, "earlier": f.earlier, "ratio": f.ratio, "currentDone": f.current_done, "earlierDone": f.earlier_done, "tickets": now_costs.len(), "earlierTickets": earlier_costs.len() });
                let evidence = now_costs.iter().map(|c| json!({ "ticket": c.ticket, "cost": c.cost, "done": c.done })).collect();
                trips.push(Trip { rule: "cost", key: String::new(), generation, since, tickets: now_costs.len(), says, evidence, cost: Some(cost), uncertainty: uncertainty("cost", &[]) });
            }
        }
    }
    let mut made = vec![];
    for trip in trips {
        if let Some(p) = propose(state, g, &t, trip, &not_counted, now)? {
            made.push(p);
        }
    }
    Ok(made)
}

/// A profile's name, and a harness version's, for words (their ids when unknown).
pub(crate) fn names(state: &Shared, profile: &str, version: &str) -> (String, String) {
    let profile_name = crate::profiles::definition(profile).map(|d| d.name.to_string()).unwrap_or_else(|_| profile.to_string());
    let version_name = state.store.harness_version(version).ok().flatten().map(|v| v.name).unwrap_or_else(|| version.to_string());
    (profile_name, version_name)
}

/// Writes a proposal once (a slot and generation is unique in the store), with its event and
/// its notice when it is new.
fn propose(state: &Shared, g: &Group, t: &Thresholds, trip: Trip, not_counted: &[String], now: i64) -> Result<Option<Value>> {
    let id = crate::store::new_id("stg");
    let (profile_name, version_name) = names(state, &g.profile, &g.version);
    let says = format!("{}, in {} days, for {profile_name}'s harness version “{version_name}” on {}.", trip.says, t.window_days, g.runtime);
    let body = json!({
        "version": 2, "rule": trip.rule, "key": trip.key, "generation": trip.generation,
        "profile": g.profile, "harnessVersion": g.version, "runtime": g.runtime, "profileName": profile_name, "harnessVersionName": version_name,
        "says": says, "tickets": trip.tickets, "evidence": trip.evidence, "cost": trip.cost, "uncertainty": trip.uncertainty,
        "notCounted": not_counted, "thresholds": t.json(), "window": { "from": trip.since, "to": now }, "createdAt": now,
    });
    let text = serde_json::to_string(&body)?;
    let signature = crate::integrity::sign(&state.secrets, &proposal_payload(&id, g, trip.rule, &trip.key, trip.generation, now, &text))?;
    let ids = EventIds { harness_version_id: Some(g.version.clone()), runtime: Some(g.runtime.clone()), ..Default::default() };
    let event = json!({ "proposal": id, "rule": trip.rule, "key": trip.key, "tickets": trip.tickets, "profile": g.profile, "version": g.version, "runtime": g.runtime, "generation": trip.generation });
    let notice = format!("{says} MROS proposes an improvement attempt: nothing changes until you decide.");
    let inserted = state.store.write(|tx| {
        let n = tx.execute(
            &format!("INSERT OR IGNORE INTO stagnation_proposals ({COLUMNS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)"),
            rusqlite::params![id, g.profile, g.version, g.runtime, trip.rule, trip.key, trip.generation, now, text, signature],
        )?;
        if n == 1 {
            insert_event(tx, "stagnation-detected", "mros", &ids, &event, Some(now), None)?;
            insert_event(tx, "engine-notice", "mros", &ids, &json!({ "reason": notice }), Some(now), None)?;
        }
        Ok(n == 1)
    })?;
    if !inserted {
        return Ok(None);
    }
    state.emit("notice", json!({ "reason": notice, "proposal": id }));
    let mut out = body;
    out["id"] = json!(id);
    Ok(Some(out))
}

/// The rules for every profile's harness version and runtime MROS has diagnoses of: after you
/// change the thresholds, what now qualifies is proposed at once.
pub fn evaluate_all(state: &Shared) -> Result<Vec<Value>> {
    let groups: Vec<(String, String, String)> = state.store.read(|c| {
        let mut st = c.prepare(
            "SELECT DISTINCT json_extract(body, '$.profile'), json_extract(body, '$.harnessVersion'), COALESCE(json_extract(body, '$.runtime'), '') FROM assignment_diagnoses \
             WHERE json_extract(body, '$.profile') IS NOT NULL AND json_extract(body, '$.harnessVersion') IS NOT NULL",
        )?;
        let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    })?;
    let mut made = vec![];
    for (profile, version, runtime) in groups {
        made.extend(evaluate(state, &Group { profile, version, runtime })?);
    }
    Ok(made)
}

/// A profile's proposals, newest first: open, dismissed, or changed outside MROS.
pub fn of_profile(state: &Shared, profile: &str) -> Result<Value> {
    let rows: Vec<Row> = state.store.read(|c| {
        let mut st = c.prepare(&format!("SELECT {COLUMNS} FROM stagnation_proposals WHERE profile_id = ?1 ORDER BY created_at DESC, generation DESC"))?;
        let rows = st.query_map([profile], row)?.collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    })?;
    let active = crate::profiles::active(state, profile)?.map(|a| a.version_id);
    let list: Vec<Value> = stored(state, rows)?
        .into_iter()
        .map(|s| {
            let status = if !s.verified { "changed outside MROS" } else if s.dismissed_at.is_some() { "dismissed" } else { "open" };
            // On a version the profile no longer runs: still evidence about that version.
            let superseded = s.verified && s.body["harnessVersion"].as_str() != active.as_deref();
            json!({ "proposal": if s.verified { s.body } else { json!({ "id": s.id }) }, "status": status, "dismissedAt": s.dismissed_at, "superseded": superseded })
        })
        .collect();
    let (_, not_counted) = crate::diagnosis::of_profile(state, profile)?;
    Ok(json!({ "profile": profile, "proposals": list, "thresholds": thresholds(state).json(), "notCounted": not_counted }))
}

/// One proposal, verified, and its status (open or dismissed).
pub fn proposal(state: &Shared, id: &str) -> Result<(Value, &'static str)> {
    let rows: Vec<Row> = state.store.read(|c| {
        let mut st = c.prepare(&format!("SELECT {COLUMNS} FROM stagnation_proposals WHERE id = ?1"))?;
        let rows = st.query_map([id], row)?.collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    })?;
    let s = stored(state, rows)?.pop().with_context(|| format!("proposal {id} not found"))?;
    if !s.verified {
        bail!("proposal {id} does not verify: it was changed outside MROS");
    }
    let status = if s.dismissed_at.is_some() { "dismissed" } else { "open" };
    Ok((s.body, status))
}

/// You dismiss a proposal (the API asks for your presence first): kept, signed, once.
pub fn dismiss(state: &Shared, id: &str) -> Result<Value> {
    let rows: Vec<Row> = state.store.read(|c| {
        let mut st = c.prepare(&format!("SELECT {COLUMNS} FROM stagnation_proposals WHERE id = ?1"))?;
        let rows = st.query_map([id], row)?.collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    })?;
    let s = stored(state, rows)?.pop().with_context(|| format!("proposal {id} not found"))?;
    if !s.verified {
        bail!("proposal {id} does not verify: it was changed outside MROS");
    }
    let at = now_ms();
    let signature = crate::integrity::sign(&state.secrets, &dismissal_payload(id, at))?;
    let ids = EventIds { harness_version_id: s.body["harnessVersion"].as_str().map(String::from), runtime: s.body["runtime"].as_str().map(String::from), ..Default::default() };
    let event = json!({ "proposal": id, "rule": s.body["rule"], "generation": s.generation });
    state.store.write(|tx| {
        if tx.execute("INSERT OR IGNORE INTO stagnation_dismissals (proposal_id, at, signature) VALUES (?1, ?2, ?3)", rusqlite::params![id, at, signature])? == 1 {
            insert_event(tx, "stagnation-dismissed", "you", &ids, &event, Some(at), None)?;
        }
        Ok(())
    })?;
    Ok(json!({ "proposal": id, "status": "dismissed" }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn case(ticket: &str, at: i64, cause: &str, counts: bool, keys: &[&str]) -> Case {
        Case { assignment: format!("as_{ticket}_{at}"), ticket: ticket.into(), ended_at: at, cause: Some(cause.into()), certainty: Some("clear".into()), counts, keys: keys.iter().map(|k| k.to_string()).collect(), format: 2, says: String::new(), ..Default::default() }
    }

    /// A format-3 implementation error of `ticket`'s `attempt`: its command check failed, and the
    /// task criteria at `failed` (their indexes).
    fn turn(ticket: &str, attempt: u64, at: i64, failed: &[u64]) -> Case {
        Case {
            assignment: format!("as_{ticket}_{attempt}"),
            attempt,
            format: 3,
            task_measured: true,
            failed_criteria: failed.iter().map(|i| json!({ "index": i, "kind": "command", "expects": "the command `python3 checks/verify.py mean data.csv` exits 0" })).collect(),
            ..case(ticket, at, "implementation", true, &["check:command:exited"])
        }
    }

    #[test]
    fn stagnation_is_one_tickets_consecutive_attempts_failing_the_same_criterion() {
        let three = vec![turn("t1", 1, 10, &[0]), turn("t1", 2, 20, &[0, 1]), turn("t1", 3, 30, &[0])];
        assert_eq!(stagnation_trip(&three, "t1", 0, 3).map(|(i, h)| (i, h.iter().map(|c| c.attempt).collect::<Vec<_>>())), Some((0, vec![1, 2, 3])));
        assert!(stagnation_trip(&three[..2], "t1", 0, 3).is_none(), "two attempts");
        assert!(stagnation_trip(&three, "t1", 10, 3).is_none(), "only what ended after a dismissal counts");
        // Another criterion each time; an attempt not counted (undetermined, or a research outcome);
        // one of format 2, which has no task record; a gap in the attempts: no streak of three.
        let other = vec![turn("t1", 1, 10, &[0]), turn("t1", 2, 20, &[1]), turn("t1", 3, 30, &[0])];
        assert!(stagnation_trip(&other, "t1", 0, 3).is_none());
        let mut uncounted = three.clone();
        uncounted[1] = Case { counts: false, cause: None, certainty: Some("undetermined".into()), ..uncounted[1].clone() };
        assert!(stagnation_trip(&uncounted, "t1", 0, 3).is_none());
        let mut old = three.clone();
        old[0].format = 2;
        assert!(stagnation_trip(&old, "t1", 0, 3).is_none());
        let gap = vec![turn("t1", 1, 10, &[0]), turn("t1", 3, 30, &[0]), turn("t1", 4, 40, &[0])];
        assert!(stagnation_trip(&gap, "t1", 0, 3).is_none());
        // Its latest attempts are the streak: an earlier one that passed doesn't break it.
        let later = vec![turn("t1", 1, 10, &[]), turn("t1", 2, 20, &[0]), turn("t1", 3, 30, &[0]), turn("t1", 4, 40, &[0])];
        assert_eq!(stagnation_trip(&later, "t1", 0, 3).map(|(_, h)| h.len()), Some(3));
    }

    #[test]
    fn one_turn_counts_toward_one_rule() {
        let t = DEFAULTS;
        let open = |_: &str, _: &str| Some((0i64, i64::MIN));
        let rules = |trips: &[TurnTrip]| trips.iter().map(|x| (x.rule, x.key.clone(), x.hit.iter().map(|c| c.assignment.clone()).collect::<Vec<_>>())).collect::<Vec<_>>();
        // Ticket a's three attempts failed its criterion, and b's and c's first once each, the same
        // kind: the recurrence across tickets comes first, a's latest turn its evidence, so a's other
        // two aren't three of a stagnation.
        let cases = vec![turn("a", 1, 10, &[0]), turn("a", 2, 20, &[0]), turn("a", 3, 30, &[0]), turn("b", 1, 31, &[0]), turn("c", 1, 32, &[0])];
        let trips = turn_trips(&cases, &BTreeMap::new(), &open, &t);
        assert_eq!(rules(&trips), vec![("implementation", "check:command:exited".to_string(), vec!["as_a_3".to_string(), "as_b_1".to_string(), "as_c_1".to_string()])]);
        // A stagnation proposal on a, stored first: its turns never count again, so b and c are two.
        let claimed: BTreeMap<String, String> = ["as_a_1", "as_a_2", "as_a_3"].iter().map(|a| (a.to_string(), "stagnation|a#0".to_string())).collect();
        assert!(turn_trips(&cases, &claimed, &open, &t).is_empty());
        let mut four = cases.clone();
        four.push(turn("d", 1, 33, &[0]));
        assert_eq!(rules(&turn_trips(&four, &claimed, &open, &t))[0].2, vec!["as_b_1", "as_c_1", "as_d_1"]);
        // Two kinds of implementation error on the same turns: one proposal, not two.
        let both: Vec<Case> = ["x", "y", "z"].iter().enumerate().map(|(i, k)| Case { keys: vec!["check:command:exited".into(), "run:exited".into()], ..turn(k, 1, i as i64 + 1, &[0]) }).collect();
        assert_eq!(turn_trips(&both, &BTreeMap::new(), &open, &t).len(), 1);
        // Stagnation alone, and nothing new while its slot's proposal is open.
        let alone = vec![turn("a", 1, 10, &[0]), turn("a", 2, 20, &[0]), turn("a", 3, 30, &[0])];
        assert_eq!(rules(&turn_trips(&alone, &BTreeMap::new(), &open, &t)), vec![("stagnation", "a#0".to_string(), vec!["as_a_1".to_string(), "as_a_2".to_string(), "as_a_3".to_string()])]);
        let shut = |r: &str, _: &str| if r == "stagnation" { None } else { Some((0, i64::MIN)) };
        assert!(turn_trips(&alone, &BTreeMap::new(), &shut, &t).is_empty());
        // Its uncertainty says it rests on one ticket.
        let hit: Vec<&Case> = alone.iter().collect();
        assert!(uncertainty("stagnation", &hit).contains("one ticket only") && uncertainty("implementation", &hit).contains("not a demonstrated one"));
    }

    #[test]
    fn process_failures_trip_on_enough_different_tickets_and_a_tickets_retries_count_once() {
        let two = vec![case("t1", 10, "process", true, &["end:no-report"]), case("t1", 20, "process", true, &["end:no-report"]), case("t2", 30, "process", true, &["end:no-report"])];
        assert!(process_trip(&two, 0, 3).is_none(), "three failures, on two tickets");
        let mut three = two.clone();
        three.push(case("t3", 40, "process", true, &["end:report-not-valid"]));
        let hit = process_trip(&three, 0, 3).expect("three tickets");
        assert_eq!(hit.iter().map(|c| c.ticket.as_str()).collect::<Vec<_>>(), ["t1", "t2", "t3"]);
        assert_eq!(hit[0].ended_at, 20, "a ticket's latest failure stands for it");
        assert!(process_trip(&three, 10, 3).is_some() && process_trip(&three, 20, 3).is_none(), "only what ended after a dismissal counts");
    }

    #[test]
    fn only_what_counts_toward_recurrence_is_counted() {
        // Research outcomes, environmental limits, insufficient evidence, undetermined, and a
        // process failure on a weak signal only: none counts, however many tickets.
        let cases: Vec<Case> = (0..6)
            .flat_map(|i| {
                let t = format!("t{i}");
                vec![
                    case(&t, i * 10 + 1, "research-outcome", false, &["run:prediction-refuted"]),
                    case(&t, i * 10 + 2, "environmental", false, &["end:timed-out"]),
                    case(&t, i * 10 + 3, "insufficient-evidence", false, &[]),
                    Case { cause: None, certainty: Some("undetermined".into()), ..case(&t, i * 10 + 4, "process", false, &[]) },
                    Case { certainty: Some("likely".into()), ..case(&t, i * 10 + 5, "process", false, &[]) },
                ]
            })
            .collect();
        assert!(process_trip(&cases, 0, 3).is_none());
        assert!(implementation_kinds(&cases).is_empty());
    }

    #[test]
    fn an_implementation_error_trips_only_as_the_same_kind_on_enough_tickets() {
        let cases = vec![
            case("t1", 10, "implementation", true, &["run:exited"]),
            case("t2", 20, "implementation", true, &["check:command:exited"]),
            case("t3", 30, "implementation", true, &["run:exited"]),
            case("t4", 40, "implementation", true, &["check:command:exited"]),
            Case { format: 1, keys: vec![], ..case("t5", 50, "implementation", true, &[]) },
        ];
        assert_eq!(implementation_kinds(&cases).into_iter().collect::<Vec<_>>(), ["check:command:exited", "run:exited"]);
        assert!(implementation_trip(&cases, "run:exited", 0, 3).is_none(), "two of each kind: not the same error three times");
        let mut more = cases.clone();
        more.push(case("t6", 60, "implementation", true, &["run:exited"]));
        assert_eq!(implementation_trip(&more, "run:exited", 0, 3).map(|h| h.len()), Some(3));
        // A format-1 diagnosis has no kinds, and none is made up for it.
        let old = vec![Case { format: 1, ..case("t1", 1, "implementation", true, &["run:exited"]) }, Case { format: 1, ..case("t2", 2, "implementation", true, &["run:exited"]) }, Case { format: 1, ..case("t3", 3, "implementation", true, &["run:exited"]) }];
        assert!(implementation_kinds(&old).is_empty() && implementation_trip(&old, "run:exited", 0, 3).is_none());
    }

    #[test]
    fn the_cost_rule_needs_its_ratio_and_enough_completed_tickets_on_each_side() {
        let side = |costs: &[(f64, bool)]| costs.iter().enumerate().map(|(i, (c, d))| TicketCost { ticket: format!("t{i}"), cost: *c, done: *d }).collect::<Vec<_>>();
        let earlier = side(&[(0.01, true), (0.01, true), (0.01, true)]);
        // $0.06 a completed ticket now (a failed ticket's spending counts too), $0.01 before.
        let now = side(&[(0.05, true), (0.05, true), (0.05, true), (0.03, false)]);
        let f = cost_trip(&now, &earlier, &DEFAULTS).expect("six times as much");
        assert!((f.current - 0.06).abs() < 1e-9 && (f.earlier - 0.01).abs() < 1e-9 && (f.ratio - 6.0).abs() < 1e-6, "{f:?}");
        assert_eq!((f.current_done, f.earlier_done), (3, 3));
        assert!(cost_trip(&side(&[(0.015, true), (0.015, true), (0.015, true)]), &earlier, &DEFAULTS).is_none(), "1.5 times is under 2");
        assert!(cost_trip(&side(&[(0.05, true), (0.05, true)]), &earlier, &DEFAULTS).is_none(), "two completed tickets now");
        assert!(cost_trip(&now, &side(&[(0.01, true), (0.01, true)]), &DEFAULTS).is_none(), "two completed before");
        assert!(cost_trip(&now, &side(&[(0.0, true), (0.0, true), (0.0, true)]), &DEFAULTS).is_none(), "no cost known before (Codex reports none)");
    }

    #[test]
    fn a_case_keeps_only_the_strong_kinds_of_its_own_cause() {
        let body = json!({
            "assignment": "as_1", "ticket": "tk_1", "endedAt": 5, "cause": "implementation", "certainty": "likely", "countsTowardRecurrence": true, "version": 2, "says": "Likely an implementation error.",
            "signals": [
                { "key": "run:exited", "cause": "implementation", "strength": "strong" },
                { "key": "run:exited", "cause": "environmental", "strength": "weak" },
                { "key": "run:no-metrics", "cause": "implementation", "strength": "weak" },
                { "key": "egress", "cause": "environmental", "strength": "weak" },
                { "key": "check:command:exited", "cause": "implementation", "strength": "strong" },
                { "key": "end:no-report", "cause": "process", "strength": "strong" },
            ],
        });
        let c = Case::of(&body).unwrap();
        assert_eq!(c.keys, ["run:exited", "check:command:exited"]);
        assert!(c.counts && c.format == 2 && c.cause.as_deref() == Some("implementation") && c.ended_at == 5);
        // Undetermined: no cause, so no kinds.
        let mut open = body.clone();
        open["cause"] = Value::Null;
        assert!(Case::of(&open).unwrap().keys.is_empty());
    }

    #[test]
    fn thresholds_are_yours_within_bounds() {
        let t = Thresholds::from(&json!({ "minTickets": 4, "costRatio": 3.5, "stagnationAttempts": 5 }), DEFAULTS).unwrap();
        assert_eq!(t, Thresholds { window_days: 14, min_tickets: 4, cost_ratio: 3.5, min_completed: 3, stagnation_attempts: 5 });
        for bad in [json!({ "minTickets": 1 }), json!({ "windowDays": 0 }), json!({ "costRatio": 1.0 }), json!({ "minCompleted": "3" }), json!({ "windowDays": 400 }), json!({ "stagnationAttempts": 1 })] {
            assert!(Thresholds::from(&bad, DEFAULTS).is_err(), "{bad}");
        }
    }
}

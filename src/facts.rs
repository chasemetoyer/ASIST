//! I1.1c: each statement's facts, assigned when a row is read (`docs/EVENT-SCHEMA.md` § Facts):
//! its origin, its verification (method and result), its standing, and, for an operation, its
//! authorization. They are kept apart, never one exclusive label (your correction 1): an agent's
//! claim can also be checked, and an approved operation is not a verified claim. The brief's five
//! words are filters over them, and "approved" filters authorization only, never verification.
//!
//! What a fact rests on is read from MROS's signed rows beside the event (the status row, the
//! ticket, the judgment and its calibration, the card), never from the event alone. A row that
//! fails its signature leaves the fact unknown, its standing "changed outside MROS".
use crate::server::Shared;
use rusqlite::Connection;
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, BTreeSet};

/// Kinds that are MROS's record of a request it carried out for an agent, and the request's own
/// words in them.
const CARRIED_OUT: &[(&str, &[&str])] = &[
    ("literature-query", &["query", "field", "venue"]),
    ("sweep-requested", &[]),
    ("experiment-created", &[]),
    ("experiment-changed", &[]),
    ("skill-loaded", &[]),
];

/// The deterministic check an event records, if it records one: what it found, and whether it
/// passed. An operational check passes or fails. A prediction's check is MROS's arithmetic, which
/// settles a scientific outcome either way: "not held" is a result, never a failure.
fn check_of(kind: &str, p: &Value) -> Option<(Value, bool)> {
    let n = |k: &str| p[k].as_u64().unwrap_or(0);
    let word = |ok: bool, yes: &str, no: &str| Some((json!(if ok { yes } else { no }), ok));
    match kind {
        // By its counts: any failed, it failed; else any that couldn't run, it is unavailable.
        "checks-run" | "criteria-measured" => {
            let r = if n("failed") > 0 {
                "failed"
            } else if n("unavailable") > 0 {
                "unavailable"
            } else if n("passed") > 0 {
                "passed"
            } else {
                "none"
            };
            Some((json!(r), r == "passed"))
        }
        "judge-calibrated" => word(p["passed"] == true, "passed", "failed"),
        "turn-verdict" => word(p["replayable"] == true && p["sensitive"] == false, "usable", "unusable"),
        "sweep-results" => word(n("written") > 0 && n("refused") == 0 && n("duplicates") == 0, "parsed", "refused some"),
        "refinement-outcome" => Some((p["outcome"].clone(), p["outcome"] == "complete")),
        // A finding: what MROS's scan checked failed it.
        "credential-found" => Some((json!("found"), false)),
        "prediction-checked" => Some(match p["held"].as_bool() {
            Some(held) => (json!(if held { "held" } else { "not held" }), true),
            None => (json!("untested"), false),
        }),
        _ => None,
    }
}

/// A status row's actor or a ticket's proposer, as an origin: an agent's (an assignment proposes
/// its follow-ups), yours, or else MROS's (its engine, its research plan).
pub(crate) fn origin_of_actor(actor: &str) -> &'static str {
    match actor {
        "agent" => "agent",
        "you" | "user" => "you",
        a if a.starts_with("as_") => "agent",
        _ => "mros",
    }
}

/// Who wrote a statement, as the signed row beside it says.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Author {
    /// The row verifies: its author's origin.
    Is(&'static str),
    /// No such row: nothing to tell by.
    Missing,
    /// The row fails its signature.
    Changed,
}

impl Author {
    fn origin(self) -> &'static str {
        match self {
            Author::Is(o) => o,
            _ => "unknown",
        }
    }

    fn standing(self) -> Option<&'static str> {
        match self {
            Author::Is(_) => None,
            Author::Missing => Some("open"),
            Author::Changed => Some("changed-outside-mros"),
        }
    }
}

/// A `research-judged` event's judgment, as its signed rows say.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Judged {
    /// A calibration held for its judge, and that calibration's record verifies.
    calibrated: bool,
    /// That calibration's accuracy.
    accuracy: Option<f64>,
    /// None while its rows verify; else changed outside MROS.
    standing: Option<&'static str>,
}

/// The judgments behind a page's `research-judged` events, read once per objective.
#[derive(Default)]
struct Judgments {
    /// By record and aspect: each judgment's calibration, and whether it verifies.
    rows: BTreeMap<(String, String), Vec<(Option<String>, bool)>>,
    /// Each calibration whose record verifies, with its accuracy.
    calibrations: BTreeMap<String, Option<f64>>,
}

impl Judgments {
    fn read(state: &Shared, conn: &Connection, events: &[Value]) -> Judgments {
        let roots: BTreeSet<&str> = events.iter().filter(|e| e["kind"] == "research-judged").filter_map(|e| e["correlationId"].as_str()).collect();
        let mut out = Judgments::default();
        if roots.is_empty() {
            return out;
        }
        for root in roots {
            for (j, ok) in crate::judge::of_root(state, conn, root).unwrap_or_default() {
                out.rows.entry((j.record_id.clone(), j.aspect.clone())).or_default().push((j.judge["calibration"].as_str().map(String::from), ok));
            }
        }
        out.calibrations = verified_calibrations(state, conn);
        out
    }

    /// An event's judgment: calibrated only if every judgment of its record and aspect names a
    /// calibration whose record verifies. A judgment or calibration that fails its signature or is
    /// missing was changed outside MROS (MROS writes each judgment with its event).
    fn of(&self, e: &Value) -> Judged {
        let changed = Judged { calibrated: false, accuracy: None, standing: Some("changed-outside-mros") };
        let key = (e["payload"]["record"].as_str().unwrap_or_default().to_string(), e["payload"]["kind"].as_str().unwrap_or_default().to_string());
        let Some(rows) = self.rows.get(&key) else { return changed };
        if rows.iter().any(|(c, ok)| !ok || c.as_ref().is_some_and(|c| !self.calibrations.contains_key(c))) {
            return changed;
        }
        let ids: BTreeSet<Option<&String>> = rows.iter().map(|(c, _)| c.as_ref()).collect();
        let calibrated = ids.iter().all(Option::is_some);
        let accuracy = match (calibrated, ids.len()) {
            (true, 1) => ids.into_iter().next().flatten().and_then(|c| self.calibrations.get(c).copied().flatten()),
            _ => None,
        };
        Judged { calibrated, accuracy, standing: None }
    }
}

/// Each calibration whose record verifies, with its accuracy.
pub(crate) fn verified_calibrations(state: &Shared, conn: &Connection) -> BTreeMap<String, Option<f64>> {
    let mut out = BTreeMap::new();
    for c in crate::calibration::list_in(state, conn).unwrap_or_default() {
        if let (Some(id), true) = (c["id"].as_str(), c["verified"] == true) {
            out.insert(id.to_string(), c["summary"]["accuracy"].as_f64());
        }
    }
    out
}

/// The approvals among `ids` whose signature verifies: an event names its card by id, and only a
/// card that verifies authorizes anything.
pub(crate) fn verified_cards(state: &Shared, conn: &Connection, ids: &BTreeSet<String>) -> BTreeSet<String> {
    ids.iter()
        .filter(|id| {
            crate::store::Store::approval_in(conn, id).ok().flatten().is_some_and(|a| {
                matches!(a.status.as_str(), "approved" | "consumed")
                    && crate::integrity::verify(&state.secrets, &crate::integrity::approval_payload(&a.id, &a.kind, &a.subject_sha256, a.max_usd), a.signature.as_deref())
            })
        })
        .cloned()
        .collect()
}

/// Who wrote a `ticket-status` event's reason: the actor of the status row written beside it
/// (same ticket, time and status).
fn status_actor(state: &Shared, conn: &Connection, e: &Value) -> Author {
    let (Some(ticket), Some(at), Some(status)) = (e["ticketId"].as_str(), e["at"].as_i64(), e["payload"]["status"].as_str()) else { return Author::Missing };
    match crate::engine::status_row_at(state, conn, ticket, at, status) {
        Some((actor, true)) => Author::Is(origin_of_actor(&actor)),
        Some((_, false)) => Author::Changed,
        None => Author::Missing,
    }
}

/// Who proposed a `ticket-created` event's ticket, as the ticket's row says.
fn proposer(state: &Shared, conn: &Connection, e: &Value) -> Author {
    let Some(ticket) = e["ticketId"].as_str() else { return Author::Missing };
    match crate::engine::proposer_of(state, conn, ticket) {
        Some((by, true)) => Author::Is(origin_of_actor(&by)),
        Some((_, false)) => Author::Changed,
        None => Author::Missing,
    }
}

/// What an event's facts read from the signed rows beside it.
struct Beside<'a> {
    /// The cards among the page's that verify.
    cards: &'a BTreeSet<String>,
    /// A `ticket-status` event's status row: who wrote its reason.
    actor: &'a dyn Fn(&Value) -> Author,
    /// A `ticket-created` event's ticket: who proposed it.
    proposer: &'a dyn Fn(&Value) -> Author,
    /// A `research-judged` event's judgment rows.
    judgment: &'a dyn Fn(&Value) -> Judged,
}

/// The facts of each event in `events`, set as its `facts`.
pub fn of_events(state: &Shared, conn: &Connection, events: &mut [Value]) {
    let ids: BTreeSet<String> = events.iter().filter_map(|e| e["approvalId"].as_str().map(String::from)).collect();
    let cards = verified_cards(state, conn, &ids);
    let judgments = Judgments::read(state, conn, events);
    let beside = Beside { cards: &cards, actor: &|e| status_actor(state, conn, e), proposer: &|e| proposer(state, conn, e), judgment: &|e| judgments.of(e) };
    for e in events.iter_mut() {
        let facts = of_event(e, &beside);
        e["facts"] = facts;
    }
}

/// An event's facts by the table.
fn of_event(e: &Value, beside: &Beside) -> Value {
    let kind = e["kind"].as_str().unwrap_or_default();
    let source = e["source"].as_str().unwrap_or_default();
    let payload = &e["payload"];
    let mut origin = match source {
        "agent" => "agent",
        "you" | "user" => "you",
        _ => "mros",
    };
    let mut fields = Map::new();
    let mut verification: Vec<Value> = vec![];
    let mut standing = "settled";
    if let Some((_, words)) = CARRIED_OUT.iter().find(|(k, _)| *k == kind) {
        origin = "mros";
        for w in *words {
            if !payload[*w].is_null() {
                fields.insert(w.to_string(), json!({ "origin": "agent" }));
            }
        }
    }
    match kind {
        "ticket-status" if !payload["reason"].is_null() => {
            let a = (beside.actor)(e);
            fields.insert("reason".into(), json!({ "origin": a.origin() }));
            standing = a.standing().unwrap_or(standing);
        }
        "ticket-created" => {
            let a = (beside.proposer)(e);
            fields.insert("title".into(), json!({ "origin": a.origin() }));
            standing = a.standing().unwrap_or(standing);
        }
        "engine-notice" => {
            fields.insert("reason".into(), json!({ "origin": "mixed" }));
        }
        "approval-approved" | "approval-denied" => origin = "you",
        "research-judged" => {
            origin = "judge";
            let j = (beside.judgment)(e);
            let result = if payload["verdict"].is_null() { payload["status"].clone() } else { payload["verdict"].clone() };
            verification.push(json!({ "method": "model-judgment", "result": result, "calibrated": j.calibrated, "accuracy": j.accuracy }));
            standing = j.standing.unwrap_or(standing);
        }
        "research-claim-reviewed" => verification.push(json!({ "method": "your-review", "result": payload["verdict"] })),
        // The judge's holds it records: each from a support judgment a calibration held for (an
        // uncalibrated verdict is never a hold), or a claim resting on a held one.
        "quality-recorded" => verification.push(json!({ "method": "model-judgment", "result": "held", "calibrated": true })),
        "research-disagreement" => standing = "contested",
        "effect-uncertain" => standing = "open",
        _ => {}
    }
    if let Some((result, passed)) = check_of(kind, payload) {
        verification.push(json!({ "method": "mros-check", "result": result, "passed": passed }));
    }
    let authorization = match (e["approvalId"].as_str(), source) {
        (_, "agent") => Value::Null,
        (Some(a), _) if beside.cards.contains(a) => json!({ "by": "your-card", "approval": a }),
        (_, "you" | "user") => json!({ "by": "your-action" }),
        _ => json!({ "by": "mros-rules" }),
    };
    let filters = filters_of(origin, &fields, &verification, standing, &authorization);
    json!({ "origin": origin, "fields": fields, "verification": verification, "standing": standing, "authorization": authorization, "filters": filters })
}

/// The five filters, derived from the four facts.
fn filters_of(origin: &str, fields: &Map<String, Value>, verification: &[Value], standing: &str, authorization: &Value) -> Vec<&'static str> {
    let agent_words = fields.values().any(|f| f["origin"] == "agent");
    let mut filters = vec![];
    if origin == "agent" || origin == "provider" || agent_words {
        filters.push("reported");
    }
    if origin == "mros" {
        filters.push("observed");
    }
    if verification.iter().any(|v| v["method"] == "mros-check" && v["passed"] == true) {
        filters.push("verified");
    }
    if authorization["by"] == "your-card" {
        filters.push("approved");
    }
    if matches!(standing, "open" | "contested" | "changed-outside-mros") {
        filters.push("uncertain");
    }
    filters
}

/// I1.2b: the facts of a row MROS keeps other than an event: who wrote it and its fields, its
/// standing, and for an operation its authorization.
pub fn of_row(origin: &str, fields: &[(&str, &str)], standing: &str, authorization: Value) -> Value {
    let fields: Map<String, Value> = fields.iter().map(|(k, o)| (k.to_string(), json!({ "origin": o }))).collect();
    let filters = filters_of(origin, &fields, &[], standing, &authorization);
    json!({ "origin": origin, "fields": fields, "verification": [], "standing": standing, "authorization": authorization, "filters": filters })
}

/// I1.2c: the facts of a statement with its own verification (a research record): who wrote it,
/// how it was checked, and its standing.
pub fn of_statement(origin: &str, standing: &str, verification: Vec<Value>) -> Value {
    let fields = Map::new();
    let filters = filters_of(origin, &fields, &verification, standing, &Value::Null);
    json!({ "origin": origin, "fields": fields, "verification": verification, "standing": standing, "authorization": Value::Null, "filters": filters })
}

/// I1.2b: a ticket's facts. Its title's origin is its signed proposer's; its status reason's, the
/// actor of its current status that verifies. A ticket that fails its signature, or a newer status
/// row that does, was changed outside MROS.
pub fn of_ticket(verified: bool, proposed_by: &str, status_actor: Option<&str>, newer_changed: bool) -> Value {
    let mut fields = vec![("title", if verified { origin_of_actor(proposed_by) } else { "unknown" })];
    if let Some(a) = status_actor {
        fields.push(("reason", origin_of_actor(a)));
    }
    of_row("mros", &fields, if verified && !newer_changed { "settled" } else { "changed-outside-mros" }, Value::Null)
}

#[cfg(test)]
mod tests {
    use super::*;

    const CALIBRATED: Judged = Judged { calibrated: true, accuracy: Some(0.9), standing: None };

    /// Hand-labelled: each kind's shape, with the facts the table gives it, its signed rows saying
    /// `author` and `judged`. Rows written before I1 have the same shapes, so they get the same facts.
    fn facts_with(e: Value, cards: &[&str], author: Author, judged: Judged) -> Value {
        let cards: BTreeSet<String> = cards.iter().map(|c| c.to_string()).collect();
        of_event(&e, &Beside { cards: &cards, actor: &|_| author, proposer: &|_| author, judgment: &|_| judged })
    }
    fn facts(e: Value, cards: &[&str]) -> Value {
        facts_with(e, cards, Author::Is("agent"), CALIBRATED)
    }
    fn filters(f: &Value) -> Vec<&str> {
        f["filters"].as_array().unwrap().iter().map(|x| x.as_str().unwrap()).collect()
    }

    #[test]
    fn each_kind_gets_the_facts_its_row_in_the_table_gives() {
        let judged = facts(json!({ "kind": "research-judged", "source": "mros", "payload": { "kind": "support", "status": "judged", "verdict": "supports" } }), &[]);
        let v = &judged["verification"][0];
        assert!(judged["origin"] == "judge" && v["method"] == "model-judgment" && v["calibrated"] == true && v["accuracy"] == 0.9 && v["result"] == "supports", "{judged}");
        assert!(!filters(&judged).contains(&"verified"), "a model's judgment is never MROS's verification: {judged}");
        let unavailable = facts(json!({ "kind": "research-judged", "source": "mros", "payload": { "kind": "support", "status": "unavailable" } }), &[]);
        assert_eq!(unavailable["verification"][0]["result"], "unavailable", "no verdict: why");
        let reviewed = facts(json!({ "kind": "research-claim-reviewed", "source": "you", "payload": { "record": "rr_1", "verdict": "supported" } }), &[]);
        assert!(reviewed["origin"] == "you" && reviewed["verification"][0]["method"] == "your-review" && reviewed["verification"][0]["result"] == "supported" && reviewed["authorization"]["by"] == "your-action", "{reviewed}");
        let held = facts(json!({ "kind": "quality-recorded", "source": "mros", "payload": { "held": 2 } }), &[]);
        assert_eq!(held["verification"][0]["method"], "model-judgment");
        let disagree = facts(json!({ "kind": "research-disagreement", "source": "mros", "payload": {} }), &[]);
        assert!(disagree["standing"] == "contested" && filters(&disagree).contains(&"uncertain"), "{disagree}");
        let uncertain = facts(json!({ "kind": "effect-uncertain", "source": "mros", "payload": {} }), &[]);
        assert!(uncertain["standing"] == "open" && filters(&uncertain).contains(&"uncertain"), "{uncertain}");
        let passed = facts(json!({ "kind": "checks-run", "source": "mros", "payload": { "passed": 2, "failed": 0, "unavailable": 0 } }), &[]);
        assert!(passed["verification"][0]["method"] == "mros-check" && filters(&passed).contains(&"verified"), "{passed}");
        for checked in [&judged, &passed, &reviewed] {
            assert!(!filters(checked).contains(&"approved"), "a check, a judgment or a review is never an approval: {checked}");
        }
        let denied = facts(json!({ "kind": "approval-denied", "source": "mros", "approvalId": "appr_x", "payload": {} }), &[]);
        assert!(denied["origin"] == "you" && denied["authorization"]["by"] == "mros-rules", "a denied card authorizes nothing: {denied}");
        let stream = facts(json!({ "kind": "tool-started", "source": "agent", "payload": { "tool": "bash" } }), &["appr_1"]);
        assert!(stream["origin"] == "agent" && stream["authorization"].is_null() && filters(&stream) == vec!["reported"], "{stream}");
        let cancelled = facts(json!({ "kind": "improvement-cancelled", "source": "user", "payload": {} }), &[]);
        assert!(cancelled["origin"] == "you" && cancelled["authorization"]["by"] == "your-action", "{cancelled}");
        let continued = facts(json!({ "kind": "objective-continued", "source": "you", "approvalId": "appr_c", "payload": {} }), &["appr_c"]);
        assert!(continued["authorization"]["by"] == "your-card" && filters(&continued) == vec!["approved"], "approved, never verified: {continued}");
        let unverified = facts(json!({ "kind": "run-started", "source": "mros", "approvalId": "appr_changed", "payload": {} }), &[]);
        assert_eq!(unverified["authorization"]["by"], "mros-rules", "a card whose signature fails authorizes nothing");
        let notice = facts(json!({ "kind": "engine-notice", "source": "mros", "payload": { "reason": "“x” is blocked: y" } }), &[]);
        assert_eq!(notice["fields"]["reason"]["origin"], "mixed");
        let followup = facts(json!({ "kind": "ticket-created", "source": "mros", "payload": { "title": "Read the survey" } }), &[]);
        assert!(followup["fields"]["title"]["origin"] == "agent" && filters(&followup).contains(&"reported"), "an agent's follow-up's title: {followup}");
        let status = json!({ "kind": "ticket-status", "source": "mros", "payload": { "status": "blocked", "reason": "r" } });
        let missing = facts_with(status.clone(), &[], Author::Missing, CALIBRATED);
        assert!(missing["fields"]["reason"]["origin"] == "unknown" && missing["standing"] == "open" && filters(&missing).contains(&"uncertain"), "{missing}");
        let changed = facts_with(status, &[], Author::Changed, CALIBRATED);
        assert!(changed["fields"]["reason"]["origin"] == "unknown" && changed["standing"] == "changed-outside-mros" && filters(&changed).contains(&"uncertain"), "{changed}");
        let retitled = facts_with(json!({ "kind": "ticket-created", "source": "mros", "payload": { "title": "t" } }), &[], Author::Changed, CALIBRATED);
        assert!(retitled["fields"]["title"]["origin"] == "unknown" && retitled["standing"] == "changed-outside-mros", "{retitled}");
        assert_eq!(["agent", "engine", "plan", "you", "as_1"].map(origin_of_actor), ["agent", "mros", "mros", "you", "agent"], "a status or ticket's author");
        // I1.2b: a ticket's facts, from its signed rows.
        let t = of_ticket(true, "as_1", Some("plan"), false);
        assert!(t["fields"]["title"]["origin"] == "agent" && t["fields"]["reason"]["origin"] == "mros" && t["standing"] == "settled" && filters(&t) == vec!["reported", "observed"], "{t}");
        let changed = of_ticket(false, "you", None, false);
        assert!(changed["fields"]["title"]["origin"] == "unknown" && changed["standing"] == "changed-outside-mros" && filters(&changed).contains(&"uncertain"), "{changed}");
        assert_eq!(of_ticket(true, "you", Some("you"), true)["standing"], "changed-outside-mros", "a newer status row fails");
        let started = facts(json!({ "kind": "mros-started", "source": "mros", "payload": {} }), &[]);
        assert!(started["origin"] == "mros" && started["authorization"]["by"] == "mros-rules" && filters(&started) == vec!["observed"], "{started}");
    }

    /// "Verified" is an MROS check that passed (§ Facts). A failed check is recorded with its
    /// result, never as verified; a prediction that didn't hold is MROS's settled result, not a
    /// failure; and MROS's own measurements are observed, not checks.
    #[test]
    fn a_check_is_verified_only_when_it_passed_and_a_refuted_prediction_is_a_result() {
        let cases = [
            ("checks-run", json!({ "passed": 3, "failed": 0, "unavailable": 0 }), "passed", true),
            ("checks-run", json!({ "passed": 3, "failed": 1, "unavailable": 0 }), "failed", false),
            ("criteria-measured", json!({ "outcome": "completed", "passed": 2, "failed": 0, "unavailable": 1 }), "unavailable", false),
            ("criteria-measured", json!({ "outcome": "check-failed", "passed": 0, "failed": 0, "unavailable": 0 }), "none", false),
            ("judge-calibrated", json!({ "passed": true }), "passed", true),
            ("judge-calibrated", json!({ "passed": false }), "failed", false),
            ("turn-verdict", json!({ "replayable": true, "sensitive": false }), "usable", true),
            ("turn-verdict", json!({ "replayable": true, "sensitive": true }), "unusable", false),
            ("sweep-results", json!({ "rows": 10, "refused": 0, "duplicates": 0, "written": 10 }), "parsed", true),
            ("sweep-results", json!({ "rows": 10, "refused": 1, "duplicates": 0, "written": 9 }), "refused some", false),
            ("refinement-outcome", json!({ "outcome": "complete" }), "complete", true),
            ("refinement-outcome", json!({ "outcome": "not reproduced" }), "not reproduced", false),
            ("credential-found", json!({ "rules": "github-token", "count": 1 }), "found", false),
            ("prediction-checked", json!({ "status": "done", "held": true }), "held", true),
            ("prediction-checked", json!({ "status": "done", "held": false }), "not held", true),
            ("prediction-checked", json!({ "status": "failed", "held": null }), "untested", false),
        ];
        for (kind, payload, result, verified) in cases {
            let f = facts(json!({ "kind": kind, "source": "mros", "payload": payload }), &[]);
            let check = f["verification"].as_array().unwrap().iter().find(|x| x["method"] == "mros-check").cloned().unwrap_or_else(|| panic!("{kind}: no check: {f}"));
            assert_eq!(check["result"], result, "{kind}: {f}");
            assert_eq!(filters(&f).contains(&"verified"), verified, "{kind}: {f}");
            assert_eq!(f["standing"], "settled", "a check's result is settled, a prediction that didn't hold included: {f}");
        }
        for kind in ["workspace-measured", "harness-evaluation-recorded", "taskbench-outcome"] {
            let f = facts(json!({ "kind": kind, "source": "mros", "payload": { "status": "done", "changed": true, "passed": true } }), &[]);
            assert!(f["verification"].as_array().unwrap().is_empty() && filters(&f) == vec!["observed"], "MROS's record, not a check: {kind}: {f}");
        }
    }

    /// A judgment is calibrated only when every judgment of its record and aspect names a
    /// calibration whose record verifies; its accuracy is that calibration's. A judgment or a
    /// calibration changed outside MROS, or missing, makes it changed, and uncertain.
    #[test]
    fn a_judgment_is_calibrated_only_when_a_calibration_that_verifies_held_for_it() {
        let key = |r: &str, a: &str| (r.to_string(), a.to_string());
        let mut j = Judgments::default();
        j.calibrations.insert("cal_1".into(), Some(0.902));
        j.rows.insert(key("rr_1", "support"), vec![(Some("cal_1".into()), true), (Some("cal_1".into()), true)]);
        j.rows.insert(key("rr_1", "inference"), vec![(None, true)]);
        j.rows.insert(key("rr_2", "support"), vec![(None, true)]);
        j.rows.insert(key("rr_3", "support"), vec![(Some("cal_1".into()), true), (Some("cal_1".into()), false)]);
        j.rows.insert(key("rr_4", "support"), vec![(Some("cal_gone".into()), true)]);
        let ev = |r: &str, a: &str| json!({ "kind": "research-judged", "source": "mros", "payload": { "record": r, "kind": a, "verdict": "supports" } });
        assert_eq!(j.of(&ev("rr_1", "support")), Judged { calibrated: true, accuracy: Some(0.902), standing: None });
        assert_eq!(j.of(&ev("rr_1", "inference")), Judged { calibrated: false, accuracy: None, standing: None }, "the inference judge: uncalibrated");
        assert_eq!(j.of(&ev("rr_2", "support")), Judged { calibrated: false, accuracy: None, standing: None }, "a support judgment no calibration held for");
        let changed = Judged { calibrated: false, accuracy: None, standing: Some("changed-outside-mros") };
        assert_eq!(j.of(&ev("rr_3", "support")), changed, "one of its judgments fails its signature");
        assert_eq!(j.of(&ev("rr_4", "support")), changed, "its calibration's record is missing or fails");
        assert_eq!(j.of(&ev("rr_9", "support")), changed, "no judgment beside it");
        let f = facts_with(ev("rr_3", "support"), &[], Author::Is("agent"), changed);
        assert!(f["standing"] == "changed-outside-mros" && filters(&f).contains(&"uncertain") && !filters(&f).contains(&"verified"), "{f}");
    }
}

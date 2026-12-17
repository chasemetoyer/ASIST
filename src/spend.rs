//! I1.2a: spend, attributed (`docs/I1-PLAN.md` § I1.2a). Every model call MROS's gateway metered
//! is placed by its grant's run id, read by lookup in a fixed order, or listed as unattributed:
//! nothing is dropped. Its metered figure is the ledger's own spend expression, the one each card's
//! ceiling enforces, so per card the totals equal the card's spend to the cent.
//!
//! Beside it, labelled apart and never summed in: a provider's own figure, where it reported one;
//! what an agent runtime reported spending outside the gateway; and Modal's cost, estimated from
//! each shard's timing and its card's rate.
use anyhow::Result;
use rusqlite::Connection;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

/// Every `gateway::issue(` call site, by file, with the run id it gives its grant. A test fails
/// when a site is added that this table lacks: its form must be placed by [`place_of`] first.
#[cfg(test)]
pub const SITES: &[(&str, usize, &str)] = &[
    ("src/runtimes/opencode.rs", 1, "an assignment id"),
    ("src/judge.rs", 1, "`{root}-verify`, `{calibration}-verify`, `{TaskBench run}~…-verify`"),
    ("src/checks.rs", 1, "`{check key}-judge`: an assignment's, or a TaskBench rollout's"),
    ("src/evaluation.rs", 1, "`evaluation-{rollout}`"),
    ("src/taskbench.rs", 4, "a run id (executor, evaluation), `{run}-improver`, `taskbench-{spike}-improver`"),
    ("src/refine.rs", 1, "a run id (a refinement's roles)"),
    ("src/measure.rs", 2, "a run id (a measurement's executor and judge)"),
    ("src/canary.rs", 1, "a run id (a canary's judge)"),
    ("src/profiles.rs", 1, "none: an `agent-turn` card's direct turn"),
    ("src/api.rs", 1, "none: a `model-grant` card's grant you issued"),
    ("src/providers.rs", 1, "none: a `compat-test` card's provider check"),
];

/// Where a call's money went, as its run id names it.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Place {
    /// `assignment`, `check-judge`, `objective-judge`, `calibration`, `run`, `spike`, `card` or
    /// `unattributed`.
    pub kind: &'static str,
    /// What it names: the assignment, root, calibration, run or card; for unattributed, the run id.
    pub id: String,
    pub objective: Option<String>,
    pub ticket: Option<String>,
    pub assignment: Option<String>,
    pub profile: Option<String>,
    /// A run's kind (`refinement`, `taskbench`, `canary`, `sweep`, `run`), or a card's kind.
    pub what: Option<String>,
}

impl Place {
    fn json(&self) -> Value {
        json!({ "kind": self.kind, "id": self.id, "objective": self.objective, "ticket": self.ticket, "assignment": self.assignment, "profile": self.profile, "what": self.what })
    }
}

/// What the mapping looks up.
pub trait Lookup {
    /// An assignment's ticket, objective (root) and profile.
    fn assignment(&self, id: &str) -> Option<(String, String, Option<String>)>;
    fn root(&self, id: &str) -> bool;
    fn calibration(&self, id: &str) -> bool;
    /// A run's kind, and its improvement's profile.
    fn run(&self, id: &str) -> Option<(String, Option<String>)>;
    /// A card's kind, and the profile it names.
    fn card(&self, id: &str) -> Option<(String, Option<String>)>;
}

/// The run a TaskBench rollout id names: `{run}-pN`, `{run}-sN` or `{run}-eN` (and `{run}~…`).
fn rollout_run(id: &str) -> Option<&str> {
    if let Some((run, _)) = id.split_once('~') {
        return Some(run);
    }
    let (run, n) = id.rsplit_once('-')?;
    (n.len() > 1 && matches!(&n[..1], "p" | "s" | "e") && n[1..].chars().all(|c| c.is_ascii_digit())).then_some(run)
}

/// Where a call went, from its grant's run id (and with none, its card), by lookup in the order
/// `docs/I1-PLAN.md` § I1.2a gives.
pub fn place_of(run_id: Option<&str>, approval: &str, l: &dyn Lookup) -> Place {
    let unattributed = |id: &str| Place { kind: "unattributed", id: id.to_string(), ..Default::default() };
    let Some(id) = run_id else {
        return match l.card(approval) {
            Some((what, profile)) => Place { kind: "card", id: approval.to_string(), profile, what: Some(what), ..Default::default() },
            None => unattributed(""),
        };
    };
    let assignment = |a: &str, kind: &'static str| l.assignment(a).map(|(ticket, root, profile)| Place { kind, id: a.to_string(), objective: Some(root), ticket: Some(ticket), assignment: Some(a.to_string()), profile, what: None });
    let run = |r: &str| l.run(r).map(|(what, profile)| Place { kind: "run", id: r.to_string(), profile, what: Some(what), ..Default::default() });
    if let Some(p) = assignment(id, "assignment") {
        return p;
    }
    if let Some(p) = run(id) {
        return p;
    }
    // A TaskBench rollout's, whatever its suffix.
    if let Some((r, _)) = id.split_once('~') {
        return run(r.trim_start_matches("evaluation-")).unwrap_or_else(|| unattributed(id));
    }
    if let Some(x) = id.strip_suffix("-verify") {
        if l.root(x) {
            return Place { kind: "objective-judge", id: x.to_string(), objective: Some(x.to_string()), ..Default::default() };
        }
        if l.calibration(x) {
            return Place { kind: "calibration", id: x.to_string(), what: Some("the claim judge's calibration".into()), ..Default::default() };
        }
    }
    if let Some(x) = id.strip_suffix("-improver") {
        if let Some(p) = run(x) {
            return p;
        }
        if let Some(spike) = x.strip_prefix("taskbench-") {
            return Place { kind: "spike", id: spike.to_string(), what: Some("a TaskBench spike (debug builds)".into()), ..Default::default() };
        }
    }
    if let Some(x) = id.strip_suffix("-judge") {
        if let Some(p) = assignment(x, "check-judge") {
            return p;
        }
        if let Some(p) = rollout_run(x).and_then(run) {
            return p;
        }
    }
    if let Some(p) = id.strip_prefix("evaluation-").and_then(rollout_run).and_then(run) {
        return p;
    }
    unattributed(id)
}

/// The tables the mapping reads, loaded once.
#[derive(Default)]
struct Tables {
    assignments: BTreeMap<String, (String, String, Option<String>)>,
    roots: BTreeSet<String>,
    calibrations: BTreeSet<String>,
    runs: BTreeMap<String, (String, Option<String>)>,
    cards: BTreeMap<String, (String, Option<String>, String, f64)>,
    titles: BTreeMap<String, String>,
}

impl Lookup for Tables {
    fn assignment(&self, id: &str) -> Option<(String, String, Option<String>)> {
        self.assignments.get(id).cloned()
    }
    fn root(&self, id: &str) -> bool {
        self.roots.contains(id)
    }
    fn calibration(&self, id: &str) -> bool {
        self.calibrations.contains(id)
    }
    fn run(&self, id: &str) -> Option<(String, Option<String>)> {
        self.runs.get(id).cloned()
    }
    fn card(&self, id: &str) -> Option<(String, Option<String>)> {
        self.cards.get(id).map(|(kind, profile, _, _)| (kind.clone(), profile.clone()))
    }
}

/// A run's kind, from its manifest.
fn run_kind(manifest: &Value) -> &'static str {
    if manifest["refinement"]["benchmark"] == "taskbench" {
        "taskbench"
    } else if manifest["refinement"].is_object() {
        "refinement"
    } else if manifest["canary"].is_object() {
        "canary"
    } else if manifest["sweep"].is_object() {
        "sweep"
    } else {
        "run"
    }
}

fn load(c: &Connection) -> Result<Tables> {
    let mut t = Tables::default();
    let mut st = c.prepare("SELECT a.id, a.ticket_id, k.root_id, k.profile_id FROM assignments a JOIN tickets k ON k.id = a.ticket_id")?;
    for row in st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, Option<String>>(3)?)))? {
        let (a, ticket, root, profile) = row?;
        t.assignments.insert(a, (ticket, root, profile));
    }
    let mut st = c.prepare("SELECT id, parent_id IS NULL, title FROM tickets")?;
    for row in st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, bool>(1)?, r.get::<_, String>(2)?)))? {
        let (id, root, title) = row?;
        if root {
            t.roots.insert(id.clone());
        }
        t.titles.insert(id, title);
    }
    let mut st = c.prepare("SELECT id FROM judge_calibrations")?;
    for row in st.query_map([], |r| r.get::<_, String>(0))? {
        t.calibrations.insert(row?);
    }
    let mut st = c.prepare("SELECT r.id, r.manifest, i.profile_id FROM runs r LEFT JOIN improvement_runs ir ON ir.run_id = r.id LEFT JOIN improvements i ON i.id = ir.improvement_id")?;
    for row in st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, Option<String>>(1)?, r.get::<_, Option<String>>(2)?)))? {
        let (id, manifest, profile) = row?;
        let manifest: Value = manifest.and_then(|m| serde_json::from_str(&m).ok()).unwrap_or_default();
        t.runs.insert(id, (run_kind(&manifest).to_string(), profile));
    }
    let mut st = c.prepare("SELECT id, kind, title, subject, max_usd FROM approvals")?;
    for row in st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?, r.get::<_, f64>(4)?)))? {
        let (id, kind, title, subject, max) = row?;
        let subject: Value = serde_json::from_str(&subject).unwrap_or_default();
        let profile = (kind == "agent-turn").then(|| subject["profile"].as_str().map(String::from)).flatten();
        t.cards.insert(id, (kind, profile, title, max));
    }
    Ok(t)
}

/// A call's spend, as the ledger counts it (`store::SPEND`): in flight at its reservation, else
/// the gateway's figure, or the reservation where no usage was reported.
const SPEND_OF_CALL: &str = "CASE WHEN status = 'in_flight' THEN reserved_usd ELSE COALESCE(estimated_usd, reserved_usd) END";

/// What a view of spend is narrowed to.
#[derive(Debug, Default, Clone)]
pub struct Query {
    pub objective: Option<String>,
    pub approval: Option<String>,
    pub profile: Option<String>,
    /// How many places are listed, at most (every call is still summed).
    pub limit: usize,
}

#[derive(Default, Clone)]
struct Sum {
    calls: i64,
    metered: f64,
    at_reservation: f64,
    provider: f64,
    provider_calls: i64,
    in_flight: i64,
}

impl Sum {
    fn add(&mut self, o: &Sum) {
        self.calls += o.calls;
        self.metered += o.metered;
        self.at_reservation += o.at_reservation;
        self.provider += o.provider;
        self.provider_calls += o.provider_calls;
        self.in_flight += o.in_flight;
    }
    fn json(&self) -> Value {
        self.json_with(Value::Null)
    }
    /// I1.11 (I1-R1): a figure with its facts. It is MROS's metering; a provider's own cost, where
    /// one was reported, is that field's. It stays open while a call is in flight. Its
    /// authorization is its card, where it is one card's and the card verifies.
    fn json_with(&self, authorization: Value) -> Value {
        let fields: &[(&str, &str)] = if self.provider_calls > 0 { &[("providerUsd", "provider")] } else { &[] };
        json!({
            "calls": self.calls, "meteredUsd": self.metered, "atReservationUsd": self.at_reservation,
            "providerUsd": (self.provider_calls > 0).then_some(self.provider), "providerCalls": self.provider_calls, "inFlight": self.in_flight,
            "facts": crate::facts::of_row("mros", fields, if self.in_flight > 0 { "open" } else { "settled" }, authorization),
        })
    }
}

fn grouped(m: &BTreeMap<String, Sum>, extra: &dyn Fn(&str) -> Value, authorization: &dyn Fn(&str) -> Value) -> Value {
    let mut rows: Vec<(&String, &Sum)> = m.iter().collect();
    rows.sort_by(|a, b| b.1.metered.total_cmp(&a.1.metered).then(a.0.cmp(b.0)));
    json!(rows
        .into_iter()
        .map(|(id, s)| {
            let mut v = s.json_with(authorization(id));
            v["id"] = json!(id);
            if let Value::Object(more) = extra(id) {
                for (k, x) in more {
                    v[k] = x;
                }
            }
            v
        })
        .collect::<Vec<_>>())
}

/// The per-second rate of a Modal spec as a sweep's manifest keeps it, at the published rates.
fn per_second(spec: &Value) -> Option<f64> {
    let config = json!({ "modal": { "cpu": spec["cpu"], "memoryMiB": spec["memoryMib"].as_u64().or(spec["memoryMiB"].as_u64()), "gpu": spec["gpu"], "timeoutSeconds": spec["timeoutSeconds"] } });
    let spec = crate::modal::spec_from_config(&config).ok()?;
    crate::modal::estimate(&spec)["perSecondUsd"].as_f64()
}

/// Modal's cost, estimated: a sweep's shards from their launcher records (start to end), a run of
/// your experiment from its wall time. Never billing.
fn modal(c: &Connection, run_dir: &dyn Fn(&str) -> Option<PathBuf>, card_of: &dyn Fn(&str) -> Value) -> Result<Value> {
    let mut st = c.prepare("SELECT id, backend, manifest, started_at, finished_at, status FROM runs WHERE backend = 'modal' OR manifest LIKE '%\"sweep\"%' ORDER BY started_at")?;
    let rows = st
        .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, Option<String>>(2)?, r.get::<_, Option<i64>>(3)?, r.get::<_, Option<i64>>(4)?, r.get::<_, String>(5)?)))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut out = vec![];
    let (mut total, mut this_month) = (0.0, 0.0);
    let month = month_start(crate::store::now_ms());
    for (id, backend, manifest, started, finished, status) in rows {
        let in_month = started.is_some_and(|s| s >= month);
        let manifest: Value = manifest.and_then(|m| serde_json::from_str(&m).ok()).unwrap_or_default();
        let sweep = &manifest["sweep"];
        if sweep.is_object() {
            let rate = per_second(&sweep["spec"]);
            let (mut seconds, mut shards, mut running) = (0.0, 0, 0);
            for (_, status) in run_dir(&id).map(|d| crate::sweep::shard_records(&d)).unwrap_or_default() {
                match status.as_ref().map(|s| (s["started"].as_f64(), s["ended"].as_f64())) {
                    Some((Some(a), Some(b))) if b >= a => {
                        seconds += b - a;
                        shards += 1;
                    }
                    Some((Some(_), None)) => running += 1,
                    _ => {}
                }
            }
            let usd = rate.map(|r| r * seconds);
            total += usd.unwrap_or(0.0);
            if in_month {
                this_month += usd.unwrap_or(0.0);
            }
            // I1.11 (I1-R1): MROS's estimate, open while the run is; its card where it verifies.
            let open = if matches!(status.as_str(), "queued" | "running") { "open" } else { "settled" };
            out.push(json!({
                "facts": crate::facts::of_row("mros", &[], open, sweep["approvalId"].as_str().map(card_of).unwrap_or(Value::Null)),
                "runId": id, "kind": "sweep", "approvalId": sweep["approvalId"], "ceilingUsd": sweep["ceilingUsd"], "status": status, "startedAt": started,
                "shardsTimed": shards, "shardsRunning": running, "seconds": seconds, "perSecondUsd": rate, "estimatedUsd": usd,
                "label": "estimated: each shard's start to end × its card's rate; the image build and each Sandbox's start aren't in a shard's timing",
            }));
        } else if backend == "modal" {
            let rate = crate::modal::spec_from_config(&manifest["config"]).ok().and_then(|s| crate::modal::estimate(&s)["perSecondUsd"].as_f64());
            let seconds = match (started, finished) {
                (Some(a), Some(b)) if b >= a => Some((b - a) as f64 / 1000.0),
                _ => None,
            };
            let usd = rate.zip(seconds).map(|(r, s)| r * s);
            total += usd.unwrap_or(0.0);
            if in_month {
                this_month += usd.unwrap_or(0.0);
            }
            let open = if matches!(status.as_str(), "queued" | "running") { "open" } else { "settled" };
            out.push(json!({
                "facts": crate::facts::of_row("mros", &[], open, Value::Null),
                "runId": id, "kind": "run", "status": status, "startedAt": started, "seconds": seconds, "perSecondUsd": rate, "estimatedUsd": usd,
                "label": "estimated: the run's wall time × its spec's rate, its image build included",
            }));
        }
    }
    Ok(json!({
        "runs": out, "estimatedUsd": total,
        // I1.11 (I1-R3): this month's sum, to show beside Modal's own monthly figure.
        "thisMonthUsd": this_month, "monthFrom": crate::profiles::utc_date(month),
        "label": "estimated from MROS's own timings and Modal's published rates: never billing. Modal's own monthly figure is on its provider check.",
    }))
}

/// The first instant (UTC) of the month `now` falls in, in ms.
fn month_start(now: i64) -> i64 {
    let day: i64 = crate::profiles::utc_date(now)[8..10].parse().unwrap_or(1);
    (now.div_euclid(86_400_000) - (day - 1)) * 86_400_000
}

/// The labels every figure carries.
fn labels() -> Value {
    json!({
        "metered": "metered: MROS's gateway's ledger, the figure each card's ceiling enforces",
        "atReservation": "within metered, charged at the reservation: no usage was reported, or the call is still in flight",
        "provider": "the provider's own figure, where it reported one: shown beside, never summed in",
        "reported": "reported: what an agent runtime said it spent outside MROS's gateway; MROS can't meter it",
        "estimated": "estimated: Modal, from MROS's timings and the published rates",
        "unattributed": "calls MROS can't place: listed by run id, never dropped",
    })
}

/// Spend, attributed, from the ledger on `c`; `run_dir` finds a run's folder (for Modal's shards).
pub fn view_in(c: &Connection, q: &Query, run_dir: &dyn Fn(&str) -> Option<PathBuf>, cards: &dyn Fn(&str) -> bool) -> Result<Value> {
    let t = load(c)?;
    let card_of = |id: &str| if cards(id) { json!({ "by": "your-card", "approval": id }) } else { Value::Null };
    let sql = format!(
        "SELECT run_id, approval_id, role, COUNT(*), SUM({SPEND_OF_CALL}), SUM(CASE WHEN usage_reported = 0 OR status = 'in_flight' THEN {SPEND_OF_CALL} ELSE 0 END), \
         COALESCE(SUM(actual_usd), 0), SUM(actual_usd IS NOT NULL), SUM(status = 'in_flight') FROM model_calls GROUP BY run_id, approval_id, role ORDER BY MIN(started_at)"
    );
    let mut st = c.prepare(&sql)?;
    let groups = st
        .query_map([], |r| {
            Ok((
                r.get::<_, Option<String>>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                Sum { calls: r.get(3)?, metered: r.get(4)?, at_reservation: r.get(5)?, provider: r.get(6)?, provider_calls: r.get(7)?, in_flight: r.get(8)? },
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let (mut total, mut unattributed) = (Sum::default(), Sum::default());
    let mut unattributed_ids = BTreeSet::new();
    let mut by: BTreeMap<&str, BTreeMap<String, Sum>> = BTreeMap::new();
    let mut places = vec![];
    for (run_id, approval, role, sum) in groups {
        let p = place_of(run_id.as_deref(), &approval, &t);
        if q.objective.as_ref().is_some_and(|o| p.objective.as_ref() != Some(o)) || q.approval.as_ref().is_some_and(|a| *a != approval) || q.profile.as_ref().is_some_and(|x| p.profile.as_ref() != Some(x)) {
            continue;
        }
        total.add(&sum);
        if p.kind == "unattributed" {
            unattributed.add(&sum);
            unattributed_ids.insert(run_id.clone().unwrap_or_default());
        }
        let keys = [
            ("place", Some(format!("{}:{}", p.kind, p.id))),
            ("objective", p.objective.clone()),
            ("ticket", p.ticket.clone()),
            ("assignment", p.assignment.clone()),
            ("profile", p.profile.clone()),
            ("role", Some(role.clone())),
            ("approval", Some(approval.clone())),
        ];
        for (k, v) in keys {
            if let Some(v) = v {
                by.entry(k).or_default().entry(v).or_default().add(&sum);
            }
        }
        if places.len() < q.limit.max(1) {
            let mut v = sum.json_with(card_of(&approval));
            v["place"] = p.json();
            v["runId"] = json!(run_id);
            v["approvalId"] = json!(approval);
            v["role"] = json!(role);
            places.push(v);
        }
    }
    let none = BTreeMap::new();
    let nobody = |_: &str| Value::Null;
    let group = |k: &str, extra: &dyn Fn(&str) -> Value| grouped(by.get(k).unwrap_or(&none), extra, if k == "approval" { &card_of } else { &nobody });
    let title = |id: &str| json!({ "title": t.titles.get(id) });
    let card = |id: &str| match t.cards.get(id) {
        Some((kind, _, title, max)) => json!({ "kind": kind, "title": title, "maxUsd": max }),
        None => json!({ "kind": null, "title": null, "note": "its card is gone" }),
    };
    let nothing = |_: &str| Value::Null;
    // Reported: an assignment's runtime-reported dollars, only when it made no gateway call.
    let mut st = c.prepare(
        "SELECT a.id, a.ticket_id, k.root_id, k.profile_id, a.runtime, json_extract(a.usage, '$.reportedUsd') FROM assignments a JOIN tickets k ON k.id = a.ticket_id \
         WHERE COALESCE(json_extract(a.usage, '$.reportedUsd'), 0) > 0 AND NOT EXISTS (SELECT 1 FROM model_calls m WHERE m.run_id = a.id) ORDER BY a.created_at",
    )?;
    let reported: Vec<Value> = st
        .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, Option<String>>(3)?, r.get::<_, String>(4)?, r.get::<_, f64>(5)?)))?
        .collect::<rusqlite::Result<Vec<_>>>()?
        .into_iter()
        .filter(|(_, _, root, profile, _, _)| q.objective.as_ref().is_none_or(|o| o == root) && q.profile.as_ref().is_none_or(|x| profile.as_ref() == Some(x)) && q.approval.is_none())
        .map(|(a, ticket, root, profile, runtime, usd)| json!({ "assignment": a, "ticket": ticket, "objective": root, "profile": profile, "runtime": runtime, "usd": usd, "facts": crate::facts::of_row("agent", &[("usd", "agent")], "settled", Value::Null) }))
        .collect();
    let reported_usd: f64 = reported.iter().filter_map(|r| r["usd"].as_f64()).sum();
    Ok(json!({
        "labels": labels(),
        "total": total.json(),
        "places": places,
        "truncated": by.get("place").map(|m| m.len()).unwrap_or(0) > places.len(),
        "byPlace": group("place", &nothing),
        "byObjective": group("objective", &title),
        "byTicket": group("ticket", &title),
        "byAssignment": group("assignment", &nothing),
        "byProfile": group("profile", &nothing),
        "byRole": group("role", &nothing),
        "byApproval": group("approval", &card),
        "unattributed": { "total": unattributed.json(), "runIds": unattributed_ids },
        "reported": { "usd": reported_usd, "assignments": reported },
        "modal": if q.objective.is_some() || q.approval.is_some() || q.profile.is_some() { Value::Null } else { modal(c, run_dir, &card_of)? },
        "filters": { "objective": q.objective, "approval": q.approval, "profile": q.profile },
    }))
}

/// A run's folder, as the run's row records it.
pub fn run_dir_in(c: &Connection, id: &str) -> Option<PathBuf> {
    c.query_row("SELECT run_dir FROM runs WHERE id = ?1", [id], |r| r.get::<_, Option<String>>(0)).ok().flatten().map(PathBuf::from)
}

/// [`view_in`] for the API: the run folders as recorded.
pub fn view(state: &crate::server::Shared, q: &Query) -> Result<Value> {
    state.store.read(|c| {
        // The cards its figures name, and which of them verify.
        let mut st = c.prepare("SELECT DISTINCT approval_id FROM model_calls UNION SELECT json_extract(manifest, '$.sweep.approvalId') FROM runs WHERE manifest LIKE '%\"sweep\"%'")?;
        let ids: BTreeSet<String> = st.query_map([], |r| r.get::<_, Option<String>>(0))?.collect::<rusqlite::Result<Vec<_>>>()?.into_iter().flatten().collect();
        let verified = crate::facts::verified_cards(state, c, &ids);
        view_in(c, q, &|id| run_dir_in(c, id), &|id| verified.contains(id))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    /// One case per shape your store holds or the code writes (synthetic ids).
    struct Fake;
    impl Lookup for Fake {
        fn assignment(&self, id: &str) -> Option<(String, String, Option<String>)> {
            (id == "as_1").then(|| ("tk_2".into(), "tk_1".into(), Some("novelty-analyst".into())))
        }
        fn root(&self, id: &str) -> bool {
            id == "tk_1"
        }
        fn calibration(&self, id: &str) -> bool {
            id == "jc_1"
        }
        fn run(&self, id: &str) -> Option<(String, Option<String>)> {
            (id == "run_1").then(|| ("taskbench".into(), Some("research-critic".into())))
        }
        fn card(&self, id: &str) -> Option<(String, Option<String>)> {
            match id {
                "appr_turn" => Some(("agent-turn".into(), Some("h3".into()))),
                "appr_compat" => Some(("compat-test".into(), None)),
                _ => None,
            }
        }
    }

    #[test]
    fn each_run_id_shape_is_placed_by_lookup_or_listed_unattributed() {
        let p = |run: Option<&str>| place_of(run, "appr_turn", &Fake);
        let cases: &[(Option<&str>, &str, &str)] = &[
            (Some("as_1"), "assignment", "as_1"),
            (Some("run_1"), "run", "run_1"),
            (Some("tk_1-verify"), "objective-judge", "tk_1"),
            (Some("jc_1-verify"), "calibration", "jc_1"),
            (Some("run_1-improver"), "run", "run_1"),
            (Some("run_1~t3-s2-verify"), "run", "run_1"),
            (Some("run_1~t3-e1-verify"), "run", "run_1"),
            (Some("run_1~t3-p1-verify"), "run", "run_1"),
            (Some("run_1~t3-p1-judge"), "run", "run_1"),
            (Some("run_1-p1-judge"), "run", "run_1"),
            (Some("as_1-judge"), "check-judge", "as_1"),
            (Some("evaluation-run_1-e2"), "run", "run_1"),
            (Some("evaluation-run_1~t1-e2"), "run", "run_1"),
            (Some("taskbench-sp_1-improver"), "spike", "sp_1"),
            (None, "card", "appr_turn"),
            (Some("tk_9-verify"), "unattributed", "tk_9-verify"),
            (Some("as_gone"), "unattributed", "as_gone"),
            (Some("evaluation-tb-sp_1-r1"), "unattributed", "evaluation-tb-sp_1-r1"),
        ];
        for (run, kind, id) in cases {
            let place = p(*run);
            assert_eq!((place.kind, place.id.as_str()), (*kind, *id), "{run:?}: {place:?}");
        }
        let a = p(Some("as_1"));
        assert_eq!((a.ticket.as_deref(), a.objective.as_deref(), a.profile.as_deref()), (Some("tk_2"), Some("tk_1"), Some("novelty-analyst")));
        assert_eq!(p(Some("as_1-judge")).objective.as_deref(), Some("tk_1"), "a check's judge: its assignment's objective");
        assert_eq!(p(Some("tk_1-verify")).objective.as_deref(), Some("tk_1"));
        assert_eq!(p(None).profile.as_deref(), Some("h3"), "a direct turn: its card's profile");
        assert_eq!(place_of(None, "appr_compat", &Fake).what.as_deref(), Some("compat-test"));
        assert_eq!(place_of(None, "appr_gone", &Fake).kind, "unattributed", "a card that's gone");
        assert_eq!(p(Some("run_1")).profile.as_deref(), Some("research-critic"), "a run: its improvement's profile");
    }

    /// Every `gateway::issue(` call site is in [`SITES`]: a new one must be placed first.
    #[test]
    fn every_grant_call_site_is_in_the_mapping() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let mut found: BTreeMap<String, usize> = BTreeMap::new();
        let mut dirs = vec![root.join("src")];
        while let Some(dir) = dirs.pop() {
            for entry in std::fs::read_dir(&dir).unwrap().flatten() {
                let path = entry.path();
                if path.is_dir() {
                    dirs.push(path);
                } else if path.extension().is_some_and(|x| x == "rs") && !path.ends_with("spend.rs") {
                    let n = std::fs::read_to_string(&path).unwrap().matches("gateway::issue(").count();
                    if n > 0 {
                        found.insert(path.strip_prefix(root).unwrap().to_string_lossy().into_owned(), n);
                    }
                }
            }
        }
        let table: BTreeMap<String, usize> = SITES.iter().map(|(f, n, _)| (f.to_string(), *n)).collect();
        assert_eq!(found, table, "a grant call site changed: place its run id's form in spend::place_of, then list it in spend::SITES");
    }

    /// Opt-in, read-only: your store's ledger, placed. `MROS_SPEND_LIVE_DB` names it; it is
    /// opened `mode=ro`, and only counts and run ids are printed.
    #[test]
    #[ignore]
    fn a_live_store_places_every_call() {
        let path = std::env::var("MROS_SPEND_LIVE_DB").expect("MROS_SPEND_LIVE_DB");
        let flags = rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_URI | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX;
        let c = Connection::open_with_flags(format!("file:{path}?mode=ro"), flags).unwrap();
        let v = view_in(&c, &Query { limit: 1, ..Default::default() }, &|_| None, &|_| false).unwrap();
        let mut kinds: BTreeMap<String, i64> = BTreeMap::new();
        for p in v["byPlace"].as_array().unwrap() {
            *kinds.entry(p["id"].as_str().unwrap().split(':').next().unwrap().to_string()).or_default() += p["calls"].as_i64().unwrap();
        }
        println!("calls {} by place {kinds:?} unattributed {}", v["total"]["calls"], v["unattributed"]);
        let spent: f64 = c.query_row(&format!("SELECT COALESCE(SUM({SPEND_OF_CALL}), 0) FROM model_calls"), [], |r| r.get(0)).unwrap();
        assert!((v["total"]["meteredUsd"].as_f64().unwrap() - spent).abs() < 1e-6, "the total is the ledger's");
        assert!(v["unattributed"]["runIds"].as_array().unwrap().is_empty(), "{}", v["unattributed"]);
    }

    fn temp() -> (tempfile::TempDir, crate::store::Store) {
        let dir = tempfile::tempdir().unwrap();
        let store = crate::store::Store::open(&dir.path().join("t.db")).unwrap();
        (dir, store)
    }

    /// I1.11 (I1-R3): a month starts on its first day, at midnight UTC.
    #[test]
    fn a_month_starts_on_its_first_day_utc() {
        // 2026-11-07 12:00 UTC, and the turn of a year.
        assert_eq!(crate::profiles::utc_date(month_start(1_794_052_800_000)), "2026-11-01");
        assert_eq!(month_start(1_794_052_800_000) % 86_400_000, 0);
        assert_eq!(crate::profiles::utc_date(month_start(1_798_761_599_999)), "2026-12-01", "the last instant of 2026");
        assert_eq!(month_start(1_798_761_600_000), 1_798_761_600_000, "the first of 2027 is its own month's start");
    }

    /// The ledger, attributed: every call placed or unattributed, each card's metered total equal
    /// to its spend to the cent, the groupings summing to the total, reported spend counted only
    /// without gateway calls, and Modal's shards estimated from their timings.
    #[test]
    fn the_ledger_is_attributed_and_reconciles_with_each_cards_spend() {
        let (dir, store) = temp();
        store
            .write(|tx| {
                let card = |id: &str, kind: &str, subject: Value| {
                    tx.execute(
                        "INSERT INTO approvals (id, kind, title, subject, subject_sha256, estimate, estimate_usd, max_usd, status, requested_by, created_at, expires_at) VALUES (?1, ?2, ?3, ?4, 'x', '{}', 1, 5, 'approved', 'test', 0, 0)",
                        rusqlite::params![id, kind, format!("card {id}"), subject.to_string()],
                    )
                };
                card("appr_m", "research-objective", json!({}))?;
                card("appr_t", "agent-turn", json!({ "profile": "h3" }))?;
                card("appr_c", "judge-calibration", json!({}))?;
                for (id, parent, root, profile) in [("tk_1", None, "tk_1", Some("h3")), ("tk_2", Some("tk_1"), "tk_1", Some("novelty-analyst"))] {
                    tx.execute(
                        "INSERT INTO tickets (id, parent_id, root_id, depth, title, objective, priority, mandate_id, project_id, profile_id, runtime, model, harness_version_id, checks, trigger_id, proposed_by, created_at, signature) VALUES (?1, ?2, ?3, 0, ?4, 'o', 0, 'md_1', NULL, ?5, 'opencode', NULL, NULL, '[]', NULL, 'you', 0, 's')",
                        rusqlite::params![id, parent, root, format!("ticket {id}"), profile],
                    )?;
                }
                for (a, ticket, usage) in [("as_1", "tk_2", json!({ "reportedUsd": 0.5 })), ("as_2", "tk_2", json!({ "reportedUsd": 0.75 })), ("as_3", "tk_1", json!({ "reportedUsd": 9.0 }))] {
                    tx.execute(
                        "INSERT INTO assignments (id, ticket_id, attempt, runtime, workspace, dir, status, usage, created_at, signature) VALUES (?1, ?2, 1, 'claude', 'w', 'd', 'ended', ?3, 0, 's')",
                        rusqlite::params![a, ticket, usage.to_string()],
                    )?;
                }
                tx.execute("INSERT INTO judge_calibrations (id, judge, approval_id, sets, summary, results_sha256, passed, spent_usd, at, signature) VALUES ('jc_1', '{}', 'appr_c', '{}', '{}', 'x', 1, 0, 0, 's')", [])?;
                let manifest = json!({ "sweep": { "approvalId": "appr_m", "ceilingUsd": 2.0, "shards": 3, "spec": { "cpu": 1.0, "memoryMib": 1024, "timeoutSeconds": 600 } } });
                tx.execute(
                    "INSERT INTO runs (id, experiment_id, status, backend, command, log_path, started_at, run_dir, manifest) VALUES ('run_s', 'exp_1', 'done', 'modal', 'modal run', 'l', 0, ?1, ?2)",
                    rusqlite::params![dir.path().join("run_s").to_string_lossy(), manifest.to_string()],
                )?;
                // A TaskBench run improving a profile: its calls are that profile's.
                tx.execute("INSERT INTO runs (id, experiment_id, status, backend, command, log_path, started_at, manifest) VALUES ('run_t', 'exp_2', 'done', 'colima', 'x', 'l', 0, ?1)", [json!({ "refinement": { "benchmark": "taskbench" } }).to_string()])?;
                tx.execute("INSERT INTO improvements (id, benchmark, profile_id, target_version_id, request, created_at, signature) VALUES ('imp_1', 'taskbench', 'research-critic', NULL, '{}', 0, 's')", [])?;
                tx.execute("INSERT INTO improvement_runs (run_id, improvement_id, approval_id, at, signature) VALUES ('run_t', 'imp_1', 'appr_b', 0, 's')", [])?;
                card("appr_b", "taskbench", json!({}))?;
                // Calls: (run id, card, role, status, reserved, estimated, actual, usage reported).
                let calls: &[(Option<&str>, &str, &str, &str, f64, Option<f64>, Option<f64>, bool)] = &[
                    (Some("as_1"), "appr_m", "agent", "ok", 0.5, Some(0.1234), Some(0.12), true),
                    (Some("as_1"), "appr_m", "agent", "ok", 0.5, Some(0.5), None, false),
                    (Some("as_1"), "appr_m", "agent", "in_flight", 0.3, None, None, false),
                    (Some("tk_1-verify"), "appr_m", "verifier", "ok", 0.2, Some(0.0101), None, true),
                    (Some("as_1-judge"), "appr_m", "judge", "ok", 0.2, Some(0.02), None, true),
                    (Some("jc_1-verify"), "appr_c", "verifier", "ok", 0.2, Some(0.0333), None, true),
                    (None, "appr_t", "agent", "ok", 0.25, Some(0.0444), None, true),
                    (Some("as_gone"), "appr_m", "agent", "ok", 0.1, Some(0.0077), None, true),
                    (Some("run_t~t1-s1-verify"), "appr_b", "verifier", "ok", 0.1, Some(0.0055), None, true),
                ];
                for (n, (run, card, role, status, reserved, estimated, actual, reported)) in calls.iter().enumerate() {
                    tx.execute(
                        "INSERT INTO model_calls (id, approval_id, grant_id, run_id, role, provider, model, endpoint, stream, status, reserved_usd, estimated_usd, actual_usd, usage_reported, request_sha256, attempt, started_at) \
                         VALUES (?1, ?2, 'g', ?3, ?4, 'meta', 'm', '/v1', 0, ?5, ?6, ?7, ?8, ?9, 'x', 1, ?10)",
                        rusqlite::params![format!("call_{n}"), card, run, role, status, reserved, estimated, actual, reported, n as i64],
                    )?;
                }
                Ok(())
            })
            .unwrap();
        // Modal: its plan's shards, numbered from 1 as the launcher numbers them: two timed, one
        // still running, and one with no record (never started).
        let shards = dir.path().join("run_s/shards");
        std::fs::create_dir_all(&shards).unwrap();
        std::fs::write(dir.path().join("run_s/sweep.json"), json!({ "shards": [ { "shard": 1 }, { "shard": 2 }, { "shard": 3 }, { "shard": 4 } ] }).to_string()).unwrap();
        std::fs::write(shards.join("1.json"), json!({ "shard": 1, "started": 100.0, "ended": 130.0 }).to_string()).unwrap();
        std::fs::write(shards.join("2.json"), json!({ "shard": 2, "started": 100.0, "ended": 110.0 }).to_string()).unwrap();
        std::fs::write(shards.join("3.json"), json!({ "shard": 3, "started": 100.0 }).to_string()).unwrap();
        std::fs::write(shards.join("0.json"), json!({ "shard": 0, "started": 0.0, "ended": 1000.0 }).to_string()).unwrap();

        let v = store.read(|c| view_in(c, &Query { limit: 500, ..Default::default() }, &|id| run_dir_in(c, id), &|id| id == "appr_t")).unwrap();
        // I1.11 (I1-R1): each figure's facts: MROS's metering, its card only where it is one card's
        // and the card verifies (here only appr_t), open while a call is in flight.
        for card in v["byApproval"].as_array().unwrap() {
            let f = &card["facts"];
            assert!(f["origin"] == "mros" && f["verification"] == json!([]), "{card}");
            let want = if card["id"] == "appr_t" { json!({ "by": "your-card", "approval": "appr_t" }) } else { Value::Null };
            assert_eq!(f["authorization"], want, "{card}");
            assert_eq!(f["standing"], if card["inFlight"].as_i64() > Some(0) { "open" } else { "settled" }, "{card}");
        }
        assert!(v["byRole"].as_array().unwrap().iter().all(|g| g["facts"]["authorization"].is_null()), "a grouping across cards has none");
        assert!(v["reported"]["assignments"].as_array().unwrap().iter().all(|r| r["facts"]["origin"] == "agent"), "a runtime's own report is the agent's");
        // I1.11 (I1-R2): each figure's label says what kind it is: metered, estimated, reported.
        let labels = &v["labels"];
        for (k, says) in [("metered", "metered:"), ("atReservation", "charged at the reservation"), ("provider", "never summed in"), ("reported", "reported:"), ("estimated", "estimated:"), ("unattributed", "never dropped")] {
            assert!(labels[k].as_str().is_some_and(|l| l.contains(says)), "{k}: {labels}");
        }
        // Every call placed or unattributed, none dropped.
        assert_eq!(v["total"]["calls"], 9, "{v}");
        assert_eq!(v["unattributed"]["runIds"], json!(["as_gone"]), "{v}");
        let cents = |x: f64| (x * 100.0).round() as i64;
        // Each card's metered total is its spend, to the cent.
        for card in v["byApproval"].as_array().unwrap() {
            let id = card["id"].as_str().unwrap();
            assert_eq!(cents(card["meteredUsd"].as_f64().unwrap()), cents(store.approval_spend(id).unwrap()), "{id}: {card}");
            assert!((card["meteredUsd"].as_f64().unwrap() - store.approval_spend(id).unwrap()).abs() < 1e-9, "{id}");
        }
        let total = v["total"]["meteredUsd"].as_f64().unwrap();
        assert!((total - (0.1234 + 0.5 + 0.3 + 0.0101 + 0.02 + 0.0333 + 0.0444 + 0.0077 + 0.0055)).abs() < 1e-9, "{v}");
        // Groupings that cover every call sum to the total.
        for k in ["byPlace", "byRole", "byApproval"] {
            let sum: f64 = v[k].as_array().unwrap().iter().map(|g| g["meteredUsd"].as_f64().unwrap()).sum();
            assert!((sum - total).abs() < 1e-9, "{k}: {sum} against {total}");
        }
        // The objective's: its assignment, its check's judge and its claim judge.
        let objective = v["byObjective"].as_array().unwrap().iter().find(|g| g["id"] == "tk_1").cloned().unwrap();
        assert!((objective["meteredUsd"].as_f64().unwrap() - (0.1234 + 0.5 + 0.3 + 0.0101 + 0.02)).abs() < 1e-9 && objective["title"] == "ticket tk_1", "{objective}");
        // Charged at the reservation, labelled within metered; the provider's figure beside it.
        let a1 = v["byAssignment"].as_array().unwrap().iter().find(|g| g["id"] == "as_1").cloned().unwrap();
        assert!((a1["atReservationUsd"].as_f64().unwrap() - 0.8).abs() < 1e-9 && a1["providerUsd"] == 0.12 && a1["inFlight"] == 1, "{a1}");
        let profiles: BTreeMap<String, f64> = v["byProfile"].as_array().unwrap().iter().map(|g| (g["id"].as_str().unwrap().to_string(), g["meteredUsd"].as_f64().unwrap())).collect();
        assert!((profiles["h3"] - 0.0444).abs() < 1e-9 && profiles.contains_key("novelty-analyst"), "a direct turn's card names its profile: {profiles:?}");
        assert!((profiles["research-critic"] - 0.0055).abs() < 1e-9, "a TaskBench run's judge: its improvement's profile: {profiles:?}");
        // Reported: only an assignment with no gateway call, never both.
        let reported: Vec<&str> = v["reported"]["assignments"].as_array().unwrap().iter().map(|r| r["assignment"].as_str().unwrap()).collect();
        assert_eq!(reported, vec!["as_2", "as_3"], "{v}");
        assert!((v["reported"]["usd"].as_f64().unwrap() - 9.75).abs() < 1e-9);
        // Modal: 40 s of shards at its spec's rate; the running shard counted apart.
        let sweep = &v["modal"]["runs"][0];
        let rate = sweep["perSecondUsd"].as_f64().unwrap();
        assert!(sweep["seconds"] == 40.0 && sweep["shardsTimed"] == 2 && sweep["shardsRunning"] == 1 && (sweep["estimatedUsd"].as_f64().unwrap() - 40.0 * rate).abs() < 1e-12, "{sweep}");
        // Narrowed to one objective: only its calls, and still reconciled within it.
        let narrowed = store.read(|c| view_in(c, &Query { objective: Some("tk_1".into()), limit: 500, ..Default::default() }, &|id| run_dir_in(c, id), &|_| false)).unwrap();
        assert_eq!(narrowed["total"]["calls"], 5, "{narrowed}");
        assert!(narrowed["modal"].is_null() && narrowed["reported"]["assignments"].as_array().unwrap().len() == 2);
    }
}

//! I1.2e: the explorers' reads (`docs/I1-PLAN.md` § I1.2e): every project's experiments with their
//! runs, sweeps, phases and the research records citing them; a sweep's shards, timings and
//! censoring; and one harness version's evidence. Each phase comes only from a signed record, and
//! each signed row says whether it verifies. Nothing here writes.
use crate::server::Shared;
use crate::store::Run;
use anyhow::{Context, Result};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// A sweep run's phase, from its card's subject where the card's signature verifies. `None`: no
/// sweep, or no card that verifies.
fn card_phase(state: &Shared, run: &Run) -> Option<String> {
    let id = run.manifest["sweep"]["approvalId"].as_str()?;
    let a = state.store.get_approval(id).ok()??;
    let ok = crate::integrity::verify(&state.secrets, &crate::integrity::approval_payload(&a.id, &a.kind, &a.subject_sha256, a.max_usd), a.signature.as_deref());
    ok.then(|| a.subject["phase"].as_str().map(String::from)).flatten()
}

/// A card as an operation's authorization: yours where it verifies (`facts::verified_cards`),
/// otherwise none.
fn card_of(state: &Shared, id: Option<&str>) -> Value {
    let Some(id) = id else { return Value::Null };
    let ids: BTreeSet<String> = [id.to_string()].into_iter().collect();
    match state.store.read(|c| Ok(crate::facts::verified_cards(state, c, &ids))) {
        Ok(ok) if ok.contains(id) => json!({ "by": "your-card", "approval": id }),
        _ => Value::Null,
    }
}

/// I1.11 (I1-R1): who made an experiment. An agent, where its signed origin verifies (S3.4); one
/// that fails it was changed outside MROS. Otherwise MROS for its own kinds (Harness², TaskBench)
/// and you for the rest: an experiment's row isn't signed beyond an agent's origin.
fn author_of(state: &Shared, e: &crate::store::Experiment) -> (&'static str, bool) {
    match crate::agent_experiments::origin_of(state, e) {
        Ok(Some(_)) => ("agent", true),
        Err(_) => ("unknown", false),
        Ok(None) if e.kind.starts_with("harness2") || e.kind == "taskbench" => ("mros", true),
        Ok(None) => ("you", true),
    }
}

/// Settled, open while it is queued or running, or changed outside MROS.
fn standing_of(ok: bool, status: &str) -> &'static str {
    if !ok {
        "changed-outside-mros"
    } else if matches!(status, "queued" | "running") {
        "open"
    } else {
        "settled"
    }
}

/// A run as the explorers show it: its phase from a signed record, or "no phase recorded". Its
/// facts (I1.11): MROS ran it, and its metrics are its code's, so its experiment's author's.
fn run_view(state: &Shared, run: &Run, author: &str) -> Value {
    let sweep = run.manifest["sweep"].is_object();
    let rows = if sweep { crate::sweep::of_run(state, &run.id).unwrap_or_default() } else { vec![] };
    let row_phases: BTreeSet<String> = rows.iter().filter(|(_, ok)| *ok).map(|(r, _)| r.phase.clone()).collect();
    let phase = card_phase(state, run).or_else(|| (row_phases.len() == 1).then(|| row_phases.iter().next().cloned()).flatten());
    let facts = crate::facts::of_row("mros", &[("metrics", author)], standing_of(rows.iter().all(|(_, ok)| *ok), &run.status), card_of(state, run.manifest["sweep"]["approvalId"].as_str()));
    json!({
        "facts": facts,
        "id": run.id, "experimentId": run.experiment_id, "status": run.status, "backend": run.backend, "startedAt": run.started_at, "finishedAt": run.finished_at,
        "failure": run.failure, "metrics": run.metrics, "sourceRev": run.source_rev,
        "phase": phase, "phaseFrom": if card_phase(state, run).is_some() { "its card" } else if phase.is_some() { "its result rows" } else { "no phase recorded" },
        "sweep": if sweep {
            json!({ "approvalId": run.manifest["sweep"]["approvalId"], "values": rows.iter().filter(|(r, _)| !r.censored).count(), "censored": rows.iter().filter(|(r, _)| r.censored).count(), "verified": rows.iter().all(|(_, ok)| *ok), "rowPhases": row_phases })
        } else {
            Value::Null
        },
    })
}

/// Every string in a record's body.
fn strings_of(v: &Value, out: &mut BTreeSet<String>) {
    match v {
        Value::String(s) => {
            out.insert(s.clone());
        }
        Value::Array(a) => a.iter().for_each(|x| strings_of(x, out)),
        Value::Object(o) => o.values().for_each(|x| strings_of(x, out)),
        _ => {}
    }
}

/// What the experiments explorer is narrowed to.
#[derive(Debug, Default)]
pub struct ExperimentQuery {
    pub project: Option<String>,
    pub phase: Option<String>,
    pub cursor: Option<String>,
    pub limit: usize,
}

/// Every project's experiments, newest first, each with its runs (and their phases), its sweeps,
/// and the verified research records naming it or one of its runs.
pub fn experiments(state: &Shared, q: &ExperimentQuery) -> Result<Value> {
    let projects: BTreeMap<String, String> = state.store.list_projects()?.into_iter().map(|p| (p.id, p.name)).collect();
    let ids: Vec<(String, i64)> = state.store.read(|c| {
        let mut st = c.prepare("SELECT id, created_at FROM experiments WHERE (?1 IS NULL OR project_id = ?1) ORDER BY created_at DESC, id DESC")?;
        let rows = st.query_map([&q.project], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))?.collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    })?;
    // The research records naming an experiment or its runs, indexed by the name: each verified
    // record that could name one (an id starts `exp_` or `run_`), read once.
    let mut naming: BTreeMap<String, Vec<Value>> = BTreeMap::new();
    if !ids.is_empty() {
        for (r, ok) in state.store.read(|c| crate::research::naming_experiments(state, c))? {
            if !ok {
                continue;
            }
            let mut s = BTreeSet::new();
            strings_of(&r.body, &mut s);
            let entry = json!({ "id": r.id, "kind": r.kind, "version": r.version, "rootId": r.root_id, "phase": crate::research_memory::phase_of(&r) });
            for name in s.into_iter().filter(|x| x.starts_with("exp_") || x.starts_with("run_")) {
                naming.entry(name).or_default().push(entry.clone());
            }
        }
    }
    let after = match q.cursor.as_deref() {
        Some(cur) => {
            let (at, id) = cur.split_once(':').context("a cursor is the one a page gave")?;
            Some((at.parse::<i64>().context("a cursor is the one a page gave")?, id.to_string()))
        }
        None => None,
    };
    let limit = q.limit.clamp(1, 500);
    let (mut out, mut count, mut last) = (vec![], 0usize, None);
    for (id, at) in ids {
        let Some(e) = state.store.get_experiment(&id)? else { continue };
        let (author, ok) = author_of(state, &e);
        let runs: Vec<Value> = state.store.list_runs(&id)?.iter().map(|r| run_view(state, r, author)).filter(|r| q.phase.as_ref().is_none_or(|p| r["phase"] == p.as_str())).collect();
        if q.phase.is_some() && runs.is_empty() {
            continue;
        }
        count += 1;
        if after.as_ref().is_some_and(|(a, i)| !(at < *a || (at == *a && id.as_str() < i.as_str()))) || out.len() >= limit {
            continue;
        }
        let names: BTreeSet<String> = std::iter::once(id.clone()).chain(runs.iter().filter_map(|r| r["id"].as_str().map(String::from))).collect();
        let mut seen = BTreeSet::new();
        let cited_by: Vec<Value> = names.iter().flat_map(|n| naming.get(n).cloned().unwrap_or_default()).filter(|r| seen.insert(r["id"].as_str().unwrap_or_default().to_string())).collect();
        let phases: BTreeSet<String> = runs.iter().filter_map(|r| r["phase"].as_str().map(String::from)).collect();
        let mut v = serde_json::to_value(&e)?;
        v["project"] = json!({ "id": e.project_id, "name": projects.get(&e.project_id) });
        v["runs"] = json!(runs);
        v["phases"] = json!(phases);
        v["citedBy"] = json!(cited_by);
        v["facts"] = crate::facts::of_row(author, &[("title", author), ("hypothesis", author), ("interpretation", author)], standing_of(ok, &e.status), Value::Null);
        last = Some(format!("{at}:{id}"));
        out.push(v);
    }
    // The records citing them, with the facts Research Memory gives each (I1.11, I1-R1).
    let cited: Vec<(String, String)> = out.iter().flat_map(|e| e["citedBy"].as_array().cloned().unwrap_or_default()).filter_map(|r| Some((r["id"].as_str()?.to_string(), r["rootId"].as_str()?.to_string()))).collect();
    if !cited.is_empty() {
        let ids: BTreeSet<String> = cited.iter().map(|(i, _)| i.clone()).collect();
        let roots: BTreeSet<String> = cited.iter().map(|(_, r)| r.clone()).collect();
        let facts = state.store.read(|c| crate::research_memory::facts_of(state, c, &roots, &ids))?;
        for e in &mut out {
            for r in e["citedBy"].as_array_mut().into_iter().flatten() {
                r["facts"] = r["id"].as_str().and_then(|i| facts.get(i).cloned()).unwrap_or_else(|| crate::facts::of_row("unknown", &[], "open", Value::Null));
            }
        }
    }
    let next = (out.len() == limit).then_some(last).flatten();
    Ok(json!({ "experiments": out, "count": count, "next": next, "filters": { "project": q.project, "phase": q.phase } }))
}

/// A sweep's shards from its plan, numbered from 1, each with what its launcher recorded.
fn shards_of(dir: &Path) -> Vec<Value> {
    let plan: Value = std::fs::read(dir.join("sweep.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    let planned: BTreeMap<u64, Value> = plan["shards"].as_array().into_iter().flatten().filter_map(|s| s["shard"].as_u64().map(|n| (n, s.clone()))).collect();
    crate::sweep::shard_records(dir)
        .into_iter()
        .map(|(n, status)| {
            let p = planned.get(&n).cloned().unwrap_or_default();
            let (started, ended) = status.as_ref().map(|s| (s["started"].as_f64(), s["ended"].as_f64())).unwrap_or((None, None));
            json!({
                "shard": n, "arm": p["arm"], "from": p["from"], "to": p["to"], "started": started, "ended": ended,
                "seconds": started.zip(ended).map(|(a, b)| b - a), "exit": status.as_ref().map(|s| s["exit"].clone()), "cut": status.as_ref().is_some_and(|s| s["cut"] == true),
                "notStarted": status.as_ref().is_none_or(|s| s["notStarted"] == true || s["started"].is_null()), "injected": status.as_ref().map(|s| s["injected"].clone()),
            })
        })
        .collect()
}

/// The sweep view (R3.4's), with its phase, each shard's timing, and its censoring grouped.
pub fn sweep_view(state: &Shared, run_id: &str) -> Result<Value> {
    let mut v = crate::sweep::view(state, run_id)?;
    let run = state.store.get_run(run_id)?.with_context(|| format!("there is no run {run_id}"))?;
    let author = state.store.get_experiment(&run.experiment_id)?.map(|e| author_of(state, &e).0).unwrap_or("unknown");
    let rv = run_view(state, &run, author);
    v["phase"] = rv["phase"].clone();
    v["phaseFrom"] = rv["phaseFrom"].clone();
    v["rowPhases"] = rv["sweep"]["rowPhases"].clone();
    // I1.11 (I1-R1): each row is MROS's record of what the code printed, its value the code's (so
    // its experiment's author's), never vouched for as correct; each shard, MROS's timing.
    let card = card_of(state, run.manifest["sweep"]["approvalId"].as_str());
    for r in v["rows"].as_array_mut().into_iter().flatten() {
        r["facts"] = crate::facts::of_row("mros", &[("value", author)], if r["verified"] == true { "settled" } else { "changed-outside-mros" }, card.clone());
    }
    let mut shards = run.run_dir.as_deref().map(|d| shards_of(Path::new(d))).unwrap_or_default();
    for s in &mut shards {
        s["facts"] = crate::facts::of_row("mros", &[], standing_of(true, &run.status), card.clone());
    }
    v["shards"] = json!(shards);
    let mut why: BTreeMap<String, usize> = BTreeMap::new();
    for r in v["rows"].as_array().into_iter().flatten().filter(|r| r["censored"] == true) {
        *why.entry(r["why"].as_str().unwrap_or("no reason recorded").to_string()).or_default() += 1;
    }
    v["censoring"] = json!(why.into_iter().map(|(why, n)| json!({ "why": why, "seeds": n })).collect::<Vec<_>>());
    Ok(v)
}

/// I1.8: a Harness² run's outcome, in the taxonomy's words (`docs/I1-PLAN.md` § I1.8), and why.
/// "Demonstrated" only when a candidate cleared MROS's pre-registered rule (R3's judged-quality
/// rule, recorded with the run's results); a run with no such rule is never a demonstration.
pub fn outcome_word(_state: &Shared, run: &Run) -> Value {
    let refine = run.run_dir.as_deref().map(|d| Path::new(d).join("refine"));
    let results = refine.as_ref().and_then(|d| std::fs::read(d.join("taskbench-results.json")).ok()).and_then(|b| serde_json::from_slice::<Value>(&b).ok());
    let mut out = outcome_of(&run.status, &run.manifest, results.as_ref());
    // A judged run's own notes: the judge's model beside its authors', and what didn't apply.
    if let Some(q) = results.as_ref().map(|r| &r["quality"]).filter(|q| q.is_object()) {
        out["judged"] = json!(true);
        out["notes"] = q["notes"].clone();
    }
    out
}

/// [`outcome_word`] from a run's status, manifest and TaskBench results.
fn outcome_of(status: &str, manifest: &Value, results: Option<&Value>) -> Value {
    let word = |w: &str, why: &str| json!({ "word": w, "why": why });
    if matches!(status, "queued" | "running") {
        return word("in progress", "it hasn't ended");
    }
    if manifest["refinement"]["benchmark"] == "taskbench" {
        let Some(r) = results else { return word("incomplete", "it left no results") };
        if status != "done" {
            return word("incomplete", &format!("it ended {status}"));
        }
        if r["reproduced"] == false {
            return word("not reproduced", "no development task's held claim was held again by the base harness, so there was nothing to improve on");
        }
        if r["complete"] != true {
            return word("incomplete", "it stopped before every rollout was scored (a share was spent, or it failed)");
        }
        let arms: Vec<&Value> = r["quality"]["rule"].as_object().map(|m| m.values().collect()).unwrap_or_default();
        if arms.is_empty() {
            return word("inconclusive", "no pre-registered rule was applied to its results");
        }
        if arms.iter().any(|a| a["clears"] == true) {
            return word("demonstrated", "a candidate cleared MROS's pre-registered judged-quality rule");
        }
        let measured = arms.iter().all(|a| a["why"].is_null() && a["parts"].as_array().is_some_and(|p| p.iter().all(|x| x["rule"]["measured"] == true)));
        return if measured { word("no candidate cleared", "the rule was applied to every candidate, and none cleared it") } else { word("inconclusive", "the rule couldn't be applied to every candidate") };
    }
    if manifest["refinement"].is_object() {
        if status != "done" {
            return word("incomplete", &format!("it ended {status}"));
        }
        return word("inconclusive", "this refinement run had no pre-registered rule to clear: its held-out comparisons are reported, never a demonstration");
    }
    word("not a Harness² run", "")
}

/// One harness version's evidence: the turns run on it, its quality records and stagnation
/// proposals, the runs that produced, evaluated or targeted it, its adoptions and rollbacks, and
/// its spend. Each signed row says whether it verifies.
pub fn harness_evidence(state: &Shared, version_id: &str) -> Result<Value> {
    let registry = crate::harness_registry::registry(state);
    let version = registry.detail(version_id)?.with_context(|| format!("there is no harness version {version_id}"))?;
    let (assignments, quality, proposals, related, spend) = state.store.read(|c| {
        let mut st = c.prepare("SELECT a.id, a.ticket_id, k.root_id, k.profile_id, a.runtime, a.status, a.outcome, a.created_at, a.ended_at FROM assignments a JOIN tickets k ON k.id = a.ticket_id WHERE a.harness_version_id = ?1 ORDER BY a.created_at DESC")?;
        let rows = st
            .query_map([version_id], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, Option<String>>(3)?, r.get::<_, String>(4)?, r.get::<_, String>(5)?, r.get::<_, Option<String>>(6)?, r.get::<_, i64>(7)?, r.get::<_, Option<i64>>(8)?))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let assignments: Vec<Value> = rows
            .iter()
            .map(|(id, ticket, root, profile, runtime, status, outcome, created, ended)| {
                let ok = crate::engine::verified_assignment(state, c, id).is_ok();
                json!({ "assignment": id, "ticket": ticket, "objective": root, "profile": profile, "runtime": runtime, "status": status, "outcome": outcome, "createdAt": created, "endedAt": ended, "verified": ok, "facts": crate::facts::of_row("mros", &[], standing_of(ok, status), Value::Null) })
            })
            .collect();
        let quality: Vec<Value> = crate::quality::of_version(state, c, version_id)?
            .into_iter()
            .map(|(r, ok)| json!({ "id": r.id, "assignment": r.assignment_id, "ticket": r.ticket_id, "objective": r.root_id, "stage": r.stage, "held": r.held, "source": r.source, "at": r.at, "verified": ok, "facts": crate::facts::of_row("mros", &[("held", "judge")], standing_of(ok, ""), Value::Null) }))
            .collect();
        let mut proposals = crate::stagnation::proposals_of_version(state, c, version_id)?;
        for p in &mut proposals {
            p["facts"] = crate::facts::of_row("mros", &[], standing_of(p["verified"] == true, ""), Value::Null);
        }
        let mut related: BTreeMap<String, BTreeSet<&'static str>> = BTreeMap::new();
        for (sql, why) in [
            ("SELECT run_id FROM harness_origins WHERE version_id = ?1", "produced it"),
            ("SELECT run_id FROM harness_evaluations WHERE version_id = ?1 OR baseline_version_id = ?1", "evaluated it"),
            ("SELECT ir.run_id FROM improvements i JOIN improvement_runs ir ON ir.improvement_id = i.id WHERE i.target_version_id = ?1", "targeted it"),
        ] {
            let mut st = c.prepare(sql)?;
            for run in st.query_map([version_id], |r| r.get::<_, String>(0))? {
                related.entry(run?).or_default().insert(why);
            }
        }
        // Spend: its assignments' calls, their checks' judges included; reported apart.
        let ids: Vec<String> = rows.iter().map(|r| r.0.clone()).collect();
        let (mut calls, mut metered, mut reported) = (0i64, 0.0f64, 0.0f64);
        for id in &ids {
            let (n, usd): (i64, f64) = c.query_row(
                "SELECT COUNT(*), COALESCE(SUM(CASE WHEN status = 'in_flight' THEN reserved_usd ELSE COALESCE(estimated_usd, reserved_usd) END), 0) FROM model_calls WHERE run_id = ?1 OR run_id = ?1 || '-judge'",
                [id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )?;
            calls += n;
            metered += usd;
            if n == 0 {
                reported += c.query_row("SELECT COALESCE(json_extract(usage, '$.reportedUsd'), 0) FROM assignments WHERE id = ?1", [id], |r| r.get::<_, f64>(0)).unwrap_or(0.0);
            }
        }
        let spend = json!({ "calls": calls, "meteredUsd": metered, "reportedUsd": reported, "label": "metered over its assignments' gateway calls (their checks' judges included); reported: what runtimes said they spent outside the gateway, never both" });
        Ok((assignments, quality, proposals, related, spend))
    })?;
    let runs: Vec<Value> = related
        .into_iter()
        .map(|(id, why)| match state.store.get_run(&id).ok().flatten() {
            Some(r) => json!({ "facts": crate::facts::of_row("mros", &[], standing_of(true, &r.status), Value::Null), "run": id, "why": why, "status": r.status, "kind": if r.manifest["refinement"]["benchmark"] == "taskbench" { "taskbench" } else if r.manifest["refinement"].is_object() { "refinement" } else { "run" }, "startedAt": r.started_at, "finishedAt": r.finished_at, "outcome": outcome_word(state, &r) }),
            None => json!({ "facts": crate::facts::of_row("mros", &[], "open", Value::Null), "run": id, "why": why, "note": "its run is not in this store" }),
        })
        .collect();
    let adoptions: Vec<Value> = state
        .store
        .harness_adoptions_naming(version_id)?
        .into_iter()
        .map(|a| {
            let ok = crate::profiles::adoption_verified(state, &a);
            json!({ "id": a.id, "profile": a.profile_id, "version": a.version_id, "previous": a.previous_version_id, "kind": a.kind, "approval": a.approval_id, "at": a.at, "verified": ok, "this": if a.version_id == version_id { "adopted" } else { "replaced" },
                "facts": crate::facts::of_row("you", &[], standing_of(ok, ""), card_of(state, a.approval_id.as_deref())) })
        })
        .collect();
    let turns: Vec<Value> = state
        .store
        .harness_turns_on(version_id, 200)?
        .into_iter()
        .map(|t| {
            let ok = crate::profiles::turn_verified(state, &t);
            json!({ "id": t.id, "chat": t.chat_id, "profile": t.profile_id, "runtime": t.runtime, "model": t.model, "metered": t.metered, "at": t.at, "verified": ok, "facts": crate::facts::of_row("mros", &[], standing_of(ok, ""), Value::Null) })
        })
        .collect();
    Ok(json!({
        "version": { "id": version["version"]["id"], "name": version["version"]["name"], "problems": version["problems"] },
        "assignments": assignments, "chatTurns": turns, "quality": quality, "proposals": proposals, "runs": runs, "adoptions": adoptions, "spend": spend,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each word of the taxonomy, from the records that decide it; "demonstrated" only with a
    /// candidate that cleared the pre-registered rule.
    #[test]
    fn a_runs_outcome_word_follows_its_records() {
        let tb = json!({ "refinement": { "benchmark": "taskbench" } });
        let arm = |clears: bool, measured: bool| json!({ "clears": clears, "why": null, "parts": [ { "rule": { "clears": clears, "measured": measured } } ] });
        let results = |rule: Value| json!({ "complete": true, "reproduced": true, "quality": { "rule": rule } });
        let w = |status: &str, m: &Value, r: Option<Value>| outcome_of(status, m, r.as_ref())["word"].as_str().unwrap().to_string();
        assert_eq!(w("running", &tb, None), "in progress");
        assert_eq!(w("done", &tb, Some(results(json!({ "1": arm(true, true), "2": arm(false, true) })))), "demonstrated");
        assert_eq!(w("done", &tb, Some(results(json!({ "1": arm(false, true), "2": arm(false, true) })))), "no candidate cleared");
        assert_eq!(w("done", &tb, Some(results(json!({ "1": arm(false, false) })))), "inconclusive", "the rule couldn't be applied");
        assert_eq!(w("done", &tb, Some(results(Value::Null))), "inconclusive", "no rule applied: never a demonstration");
        assert_eq!(w("done", &tb, Some(json!({ "complete": false, "reproduced": false }))), "not reproduced");
        assert_eq!(w("done", &tb, Some(json!({ "complete": false, "reproduced": true }))), "incomplete");
        assert_eq!(w("failed", &tb, Some(results(json!({ "1": arm(true, true) })))), "incomplete", "a failed run demonstrates nothing");
        assert_eq!(w("done", &tb, None), "incomplete");
        let refinement = json!({ "refinement": { "approvalId": "appr_1" } });
        assert_eq!(w("done", &refinement, None), "inconclusive", "a refinement run had no rule to clear");
        assert_eq!(w("cancelled", &refinement, None), "incomplete");
        for status in ["done", "failed", "cancelled", "running"] {
            for r in [None, Some(results(json!({ "1": arm(false, true) })))] {
                assert_ne!(w(status, &refinement, r.clone()), "demonstrated");
            }
        }
    }
}

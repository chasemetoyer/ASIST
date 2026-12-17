//! R3.5: what MROS makes of a confirmatory sweep, by the tests its design registered (your
//! correction 3): each test's statistics from the sweep's signed results (`crate::stats`), each
//! hypothesis's status by the registered rule, and nothing else. MROS vouches for the arithmetic
//! and for where the values came from (its own logs, `crate::sweep`); never that the code
//! computed its metric correctly (the code review's), nor for the design's assumptions.
//!
//! Also here: the design–hypothesis match your design-approval card checks (`mismatches`), a
//! registration's body, and an obstacle's (your correction 1: obstacles are operational only).
//!
//! R3.7's stages call these: its design-approval card, its results and decision stages.
use crate::stats::{self, Alternative};
use anyhow::{bail, Context, Result};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

/// What MROS vouches for, in every result's own words.
pub const VOUCHES: &str = "MROS computed these figures itself, from the values its own logs recorded of the confirmatory sweep, by the tests the design registered before it ran. It vouches for their arithmetic and their provenance, never that the experiment's code computed its metric correctly (the code review's to judge), nor for the design's assumptions.";

/// One arm's values of a metric by seed, over the registered seeds: those present, and those
/// censored or missing.
struct Arm {
    values: BTreeMap<i64, f64>,
    censored: BTreeSet<i64>,
}

fn arm_of(rows: &[&crate::sweep::Row], arm: &str, metric: &str, seeds: (i64, i64)) -> Arm {
    let mut values = BTreeMap::new();
    for r in rows.iter().filter(|r| r.arm == arm && r.metric == metric && !r.censored) {
        if let Some(v) = r.value {
            values.entry(r.seed).or_insert(v);
        }
    }
    let censored = (seeds.0..=seeds.1).filter(|s| !values.contains_key(s)).collect();
    Arm { values, censored }
}

/// A one-sided direction's p, or the two-sided p.
fn directed(a: &[f64], b: &[f64], alternative: Alternative, paired: bool) -> Option<stats::Test> {
    if paired {
        stats::paired_t(a, b, alternative)
    } else {
        stats::welch_t(a, b, alternative)
    }
}

fn opposite(a: Alternative) -> Alternative {
    match a {
        Alternative::Less => Alternative::Greater,
        Alternative::Greater => Alternative::Less,
        Alternative::TwoSided => Alternative::TwoSided,
    }
}

/// A seed for a test's bootstrap, from its run and its name: recorded, so anyone draws it again.
pub fn bootstrap_seed(run_id: &str, test: &str) -> u64 {
    let h = crate::gateway::sha256_hex(format!("{run_id}|{test}").as_bytes());
    u64::from_str_radix(&h[..16], 16).unwrap_or(0)
}

/// R3.5: a confirmatory sweep's statistics, by its design's registered tests.
/// - **Its rows:** the confirmatory sweep's, each verifying; anything else is refused.
/// - **The censoring rule:** a test of an arm with more of its registered seeds censored or
///   missing than the design's `maxShare` is inconclusive, saying so. Otherwise a test uses the
///   seeds present in every arm it compares.
/// - **Paired tests** take each seed in both arms; Welch's, each arm's own seeds.
/// - **Multiplicity:** the primary test alone, at its alpha (an interior optimum's by its own
///   intersection–union rule); the secondary tests together, by Holm's adjusted p-values, each in
///   its registered direction and, apart, the opposite one.
/// - **Each comparison's statuses:** supported when it rejects in its registered direction;
///   refuted when the opposite one-sided test rejects (never for a two-sided or an equivalence
///   test, which are inconclusive when they don't reject); else inconclusive.
/// - **A hypothesis's status:** refuted when any of its tests refutes it, supported when all of
///   them support it, else inconclusive.
/// - **Bootstrap:** each paired comparison's mean difference, with its 95% interval resampling
///   whole seeds, from a seed recorded beside it.
pub fn compute(design: &Value, rows: &[(crate::sweep::Row, bool)], run_id: &str, lineage_of: &dyn Fn(&str) -> String) -> Result<Value> {
    if rows.iter().any(|(_, ok)| !ok) {
        bail!("a row of its results was changed outside MROS, so none of them can be counted");
    }
    let rows: Vec<&crate::sweep::Row> = rows.iter().map(|(r, _)| r).collect();
    if rows.is_empty() {
        bail!("its sweep recorded no results");
    }
    if rows.iter().any(|r| r.phase != "confirmatory") {
        bail!("a pilot's results are exploratory: only a confirmatory sweep's are tested");
    }
    let tests = design["registeredTests"].as_array().filter(|t| !t.is_empty()).context("its design registered no tests")?;
    let plan = &design["seedPlan"]["confirmatory"];
    let seeds = (plan["from"].as_i64().context("its design has no confirmatory seeds")?, plan["to"].as_i64().context("its design has no confirmatory seeds")?);
    let registered = (seeds.1 - seeds.0 + 1) as f64;
    let max_share = design["censoring"]["maxShare"].as_f64().unwrap_or(0.1);
    let paired = design["seedPlan"]["shared"].as_bool().unwrap_or(true);
    let mut out_tests: Vec<Value> = vec![];
    // (index in out_tests, p in its direction, p in the opposite one) for Holm, over the secondaries.
    let mut family: Vec<(usize, f64, Option<f64>)> = vec![];
    for t in tests {
        let name = t["name"].as_str().unwrap_or_default();
        let metric = t["metric"].as_str().unwrap_or_default();
        let alpha = t["alpha"].as_f64().unwrap_or(0.05);
        let kind = t["test"].as_str().unwrap_or_default();
        let arm_names: Vec<&str> = match kind {
            "iut-interior-optimum" => vec![t["arms"]["optimum"].as_str().unwrap_or_default(), t["arms"]["smallest"].as_str().unwrap_or_default(), t["arms"]["largest"].as_str().unwrap_or_default()],
            _ => vec![t["arms"]["a"].as_str().unwrap_or_default(), t["arms"]["b"].as_str().unwrap_or_default()],
        };
        let arms: Vec<Arm> = arm_names.iter().map(|a| arm_of(&rows, a, metric, seeds)).collect();
        let censored: Value = arm_names.iter().zip(&arms).map(|(n, a)| (n.to_string(), json!({ "censored": a.censored.len(), "of": registered as u64 }))).collect::<serde_json::Map<_, _>>().into();
        let mut out = json!({ "name": name, "role": t["role"], "hypothesis": t["hypothesis"], "test": kind, "metric": metric, "alpha": alpha, "censored": censored });
        if let Some((n, a)) = arm_names.iter().zip(&arms).find(|(_, a)| a.censored.len() as f64 / registered > max_share) {
            out["status"] = json!("inconclusive");
            out["why"] = json!(format!("arm {n} has {} of its {} registered seeds censored or missing, more than the design's {:.0}%", a.censored.len(), registered as u64, max_share * 100.0));
            out_tests.push(out);
            continue;
        }
        // The seeds present in every arm it compares (complete cases), for a paired test.
        let common: Vec<i64> = (seeds.0..=seeds.1).filter(|s| arms.iter().all(|a| a.values.contains_key(s))).collect();
        let pick = |a: &Arm| -> Vec<f64> { if paired { common.iter().map(|s| a.values[s]).collect() } else { a.values.values().copied().collect() } };
        out["seeds"] = json!(if paired { common.len() } else { arms.iter().map(|a| a.values.len()).min().unwrap_or(0) });
        match kind {
            "iut-interior-optimum" => {
                let r = stats::interior_optimum(&pick(&arms[0]), &pick(&arms[1]), &pick(&arms[2]), alpha, t["lowerIsBetter"].as_bool().unwrap_or(true));
                match r {
                    Some(r) => {
                        out["status"] = r["status"].clone();
                        out["statistics"] = r;
                    }
                    None => {
                        out["status"] = json!("inconclusive");
                        out["why"] = json!("too few seeds present in all three arms to test");
                    }
                }
            }
            "tost-paired" => match stats::tost_paired(&pick(&arms[0]), &pick(&arms[1]), t["margin"].as_f64().unwrap_or(0.0)) {
                Some(r) => {
                    let p = r["p"].as_f64().unwrap_or(1.0);
                    out["statistics"] = r;
                    out["p"] = json!(p);
                    if t["role"] == "secondary" {
                        family.push((out_tests.len(), p, None));
                    } else {
                        out["status"] = json!(if p < alpha { "supported" } else { "inconclusive" });
                    }
                }
                None => {
                    out["status"] = json!("inconclusive");
                    out["why"] = json!("too few seeds present in both arms to test");
                }
            },
            _ => {
                let alternative = Alternative::parse(t["alternative"].as_str().unwrap_or("two-sided")).unwrap_or(Alternative::TwoSided);
                let (a, b) = (pick(&arms[0]), pick(&arms[1]));
                match (directed(&a, &b, alternative, kind == "paired-t"), directed(&a, &b, opposite(alternative), kind == "paired-t")) {
                    (Some(s), Some(o)) => {
                        let against = (alternative != Alternative::TwoSided).then_some(o.p);
                        out["p"] = json!(s.p);
                        out["pOpposite"] = json!(against);
                        if kind == "paired-t" {
                            let d: Vec<f64> = a.iter().zip(&b).map(|(x, y)| x - y).collect();
                            let seed = bootstrap_seed(run_id, name);
                            if let Some((lo, hi)) = stats::bootstrap_mean(&d, 10_000, seed, 0.95) {
                                out["bootstrap"] = json!({ "meanDifference": stats::mean(&d), "interval95": [lo, hi], "resamples": 10_000, "seed": seed.to_string(), "resampling": "whole seeds" });
                            }
                        }
                        out["statistics"] = json!(s);
                        if t["role"] == "secondary" {
                            family.push((out_tests.len(), s.p, against));
                        } else {
                            out["status"] = json!(if s.p < alpha {
                                "supported"
                            } else if against.is_some_and(|p| p < alpha) {
                                "refuted"
                            } else {
                                "inconclusive"
                            });
                        }
                    }
                    _ => {
                        out["status"] = json!("inconclusive");
                        out["why"] = json!("too few seeds to test");
                    }
                }
            }
        }
        out_tests.push(out);
    }
    // The secondary tests, corrected together by Holm's, in each direction apart.
    if !family.is_empty() {
        let supporting = stats::holm(&family.iter().map(|(_, p, _)| *p).collect::<Vec<_>>());
        let opposing_ps: Vec<f64> = family.iter().map(|(_, _, o)| o.unwrap_or(1.0)).collect();
        let opposing = stats::holm(&opposing_ps);
        for (k, (i, _, against)) in family.iter().enumerate() {
            let alpha = out_tests[*i]["alpha"].as_f64().unwrap_or(0.05);
            out_tests[*i]["adjustedP"] = json!(supporting[k]);
            out_tests[*i]["status"] = json!(if supporting[k] <= alpha {
                "supported"
            } else if against.is_some() && opposing[k] <= alpha {
                "refuted"
            } else {
                "inconclusive"
            });
            out_tests[*i]["correction"] = json!("Holm's, over the design's secondary tests");
        }
    }
    // Each hypothesis's status, by its tests'.
    let mut by: BTreeMap<String, Vec<(String, String)>> = BTreeMap::new();
    for t in &out_tests {
        let lineage = lineage_of(t["hypothesis"].as_str().unwrap_or_default());
        by.entry(lineage).or_default().push((t["name"].as_str().unwrap_or_default().to_string(), t["status"].as_str().unwrap_or("inconclusive").to_string()));
    }
    let hypotheses: serde_json::Map<String, Value> = by
        .into_iter()
        .map(|(lineage, ts)| {
            let status = if ts.iter().any(|(_, s)| s == "refuted") {
                "refuted"
            } else if ts.iter().all(|(_, s)| s == "supported") {
                "supported"
            } else {
                "inconclusive"
            };
            (lineage, json!({ "status": status, "tests": ts.iter().map(|(n, s)| json!({ "test": n, "status": s })).collect::<Vec<_>>() }))
        })
        .collect();
    Ok(json!({
        "run": run_id, "phase": "confirmatory", "tests": out_tests, "hypotheses": hypotheses,
        "seeds": { "from": seeds.0, "to": seeds.1 }, "censoring": { "maxShare": max_share }, "paired": paired, "vouches": VOUCHES,
    }))
}

/// R3.5: MROS's result record for a confirmatory sweep of a design (`compute`), signed and written
/// once. Refused for a pilot, a sweep of another objective, a design never registered (your design
/// approval registers it, before its sweep runs), or a run whose result is recorded already.
#[allow(dead_code)] // Unused: R3.7's results stage calls `record_in`, inside its own transaction.
pub fn record(state: &crate::server::Shared, root_id: &str, design_id: &str, run_id: &str) -> Result<crate::research::Record> {
    state.store.write(|tx| record_in(state, tx, root_id, design_id, run_id))
}

/// R3.7d: the same, in the transaction a plan's step holds.
pub fn record_in(state: &crate::server::Shared, tx: &rusqlite::Connection, root_id: &str, design_id: &str, run_id: &str) -> Result<crate::research::Record> {
    use rusqlite::OptionalExtension;
    let run = tx.query_row("SELECT * FROM runs WHERE id = ?1", [run_id], crate::store::run_from_row).optional()?.context("its run is gone")?;
    if run.manifest["sweep"]["rootId"] != root_id {
        bail!("run {run_id} isn't a sweep of this objective");
    }
    if run.manifest["sweep"]["phase"] != "confirmatory" {
        bail!("a pilot's results are exploratory: only a confirmatory sweep's are tested");
    }
    let rows = crate::sweep::of_run_in(state, tx, run_id)?;
    {
        let records = crate::research::trusted(state, tx, root_id)?;
        let design = records.iter().find(|r| r.id == design_id && r.kind == "design").context("its design isn't one of this objective's records")?;
        if !records.iter().any(|r| r.kind == "registration" && r.author == "mros" && r.body["design"] == design_id) {
            bail!("its design was never registered: your approval of it registers it, before its sweep runs");
        }
        if records.iter().any(|r| r.kind == "result" && r.author == "mros" && r.body["run"] == run_id) {
            bail!("run {run_id}'s result is recorded already");
        }
        let lineage_of = |id: &str| records.iter().find(|r| r.id == id).map(|r| r.lineage.clone()).unwrap_or_else(|| id.to_string());
        let mut body = compute(&design.body, &rows, run_id, &lineage_of)?;
        body["design"] = json!(design.id);
        crate::research::write_mros(state, tx, root_id, None, "result", body)
    }
}

/// R3.5: the registration your approval of a design writes (R3.7), once a design: so the hypothesis
/// versions it tests read pre-registered. Refused for a design that registers no tests.
pub fn register(state: &crate::server::Shared, tx: &rusqlite::Connection, root_id: &str, design_id: &str, approval_id: &str) -> Result<crate::research::Record> {
    let records = crate::research::trusted(state, tx, root_id)?;
    let design = records.iter().find(|r| r.id == design_id && r.kind == "design").context("its design isn't one of this objective's records")?;
    if design.body["registeredTests"].as_array().is_none_or(|t| t.is_empty()) {
        bail!("its design registers no tests, so there is nothing to pre-register");
    }
    if records.iter().any(|r| r.kind == "registration" && r.author == "mros" && r.body["design"] == design_id) {
        bail!("its design is registered already");
    }
    crate::research::write_mros(state, tx, root_id, None, "registration", registration(design, approval_id))
}

/// R3.5: an obstacle, checked (`obstacle`), its evidence among this objective's records or MROS's
/// runs, signed and written once.
pub fn record_obstacle(state: &crate::server::Shared, tx: &rusqlite::Connection, root_id: &str, ticket_id: Option<&str>, body: &Value) -> Result<crate::research::Record> {
    let records = crate::research::trusted(state, tx, root_id)?;
    let known = |e: &str| records.iter().any(|r| r.id == e) || tx.query_row("SELECT COUNT(*) FROM runs WHERE id = ?1", [e], |r| r.get::<_, i64>(0)).unwrap_or(0) > 0;
    let checked = obstacle(body, &known)?;
    crate::research::write_mros(state, tx, root_id, ticket_id, "obstacle", checked)
}

/// The registered test a hypothesis's free-text test names, if MROS can tell.
fn named_test(text: &str) -> Option<&'static str> {
    let t = text.to_ascii_lowercase();
    if t.contains("welch") {
        Some("welch-t")
    } else if t.contains("interior") || t.contains("intersection") || t.contains("iut") {
        Some("iut-interior-optimum")
    } else if t.contains("tost") || t.contains("equivalen") {
        Some("tost-paired")
    } else if t.contains("paired") || t.contains("blocked") {
        Some("paired-t")
    } else {
        None
    }
}

/// R3.5: where a design's registered tests and its hypotheses' registered predictions disagree:
/// a metric, the seeds (the design's confirmatory ones), the test, the arms, the direction or an
/// equivalence's margin. Your design-approval card refuses a design with any (R3.7), naming each.
pub fn mismatches(design: &Value, hypothesis_of: &dyn Fn(&str) -> Option<Value>) -> Vec<String> {
    let mut out = vec![];
    let plan = &design["seedPlan"]["confirmatory"];
    let seeds = match (plan["from"].as_u64(), plan["to"].as_u64()) {
        (Some(a), Some(b)) => Some(b - a + 1),
        _ => None,
    };
    let tests = design["registeredTests"].as_array().cloned().unwrap_or_default();
    if tests.is_empty() {
        out.push("the design registers no tests".to_string());
    }
    for t in &tests {
        let name = t["name"].as_str().unwrap_or("its test");
        let Some(h) = hypothesis_of(t["hypothesis"].as_str().unwrap_or_default()) else {
            out.push(format!("test {name}'s hypothesis isn't one of this objective's records"));
            continue;
        };
        let p = &h["prediction"];
        match p["form"].as_str() {
            Some("comparative") => {
                if p["metric"] != t["metric"] {
                    out.push(format!("test {name} measures {}; its hypothesis predicts {}", t["metric"].as_str().unwrap_or("?"), p["metric"].as_str().unwrap_or("?")));
                }
                if let (Some(predicted), Some(design_seeds)) = (p["seeds"].as_u64(), seeds) {
                    if predicted != design_seeds {
                        out.push(format!("test {name}'s hypothesis predicts on {predicted} seeds, and the design's confirmatory sweep runs {design_seeds}"));
                    }
                }
                let kind = t["test"].as_str().unwrap_or_default();
                match named_test(p["test"].as_str().unwrap_or_default()) {
                    Some(k) if k == kind => {}
                    Some(k) => out.push(format!("test {name} is {kind}; its hypothesis registered {k} (“{}”)", p["test"].as_str().unwrap_or_default())),
                    None => out.push(format!("test {name}'s hypothesis names its test as “{}”, which MROS can't match to a registered test", p["test"].as_str().unwrap_or_default())),
                }
                let (arm, baseline) = (p["arm"].as_str().unwrap_or_default(), p["baseline"].as_str().unwrap_or_default());
                let direction = p["direction"].as_str().unwrap_or_default();
                if kind == "iut-interior-optimum" {
                    let ends = [t["arms"]["smallest"].as_str().unwrap_or_default(), t["arms"]["largest"].as_str().unwrap_or_default()];
                    if t["arms"]["optimum"].as_str() != Some(arm) || !ends.contains(&baseline) {
                        out.push(format!("test {name} compares {} with its ends; its hypothesis predicts {arm} against {baseline}", t["arms"]["optimum"].as_str().unwrap_or("?")));
                    }
                    let lower = t["lowerIsBetter"].as_bool().unwrap_or(true);
                    if (direction == "less") != lower {
                        out.push(format!("test {name} takes {} as better; its hypothesis predicts {direction}", if lower { "lower" } else { "higher" }));
                    }
                } else {
                    let (a, b) = (t["arms"]["a"].as_str().unwrap_or_default(), t["arms"]["b"].as_str().unwrap_or_default());
                    if BTreeSet::from([a, b]) != BTreeSet::from([arm, baseline]) {
                        out.push(format!("test {name} compares {a} with {b}; its hypothesis predicts {arm} against {baseline}"));
                    } else if kind != "tost-paired" {
                        let alternative = t["alternative"].as_str().unwrap_or("two-sided");
                        let expected = if a == arm { direction.to_string() } else { if direction == "less" { "greater" } else { "less" }.to_string() };
                        if alternative != "two-sided" && alternative != expected {
                            out.push(format!("test {name}'s direction ({alternative}, {a} against {b}) isn't its hypothesis's ({arm} {direction} than {baseline})"));
                        }
                    }
                    if kind == "tost-paired" && p["margin"].as_f64() != t["margin"].as_f64() {
                        out.push(format!("test {name}'s margin ({}) isn't its hypothesis's ({})", t["margin"], p["margin"]));
                    }
                }
            }
            Some(_) => out.push(format!("test {name}'s hypothesis predicts an absolute value, which no registered comparison tests")),
            None => out.push(format!("test {name}'s hypothesis registers no prediction")),
        }
    }
    out
}

/// R3.5: a registration's body, written by MROS at your approval of a design (R3.7): the design,
/// the hypothesis versions it tests, its tests' names, its seed plan, and your approval.
pub fn registration(design: &crate::research::Record, approval_id: &str) -> Value {
    let hypotheses: BTreeSet<&str> = design.body["registeredTests"].as_array().into_iter().flatten().filter_map(|t| t["hypothesis"].as_str()).collect();
    json!({
        "design": design.id, "designVersion": design.version, "hypotheses": hypotheses, "approval": approval_id,
        "tests": design.body["registeredTests"].as_array().into_iter().flatten().map(|t| t["name"].clone()).collect::<Vec<_>>(),
        "seedPlan": design.body["seedPlan"], "censoring": design.body["censoring"],
    })
}

/// The obstacles R3 records (your correction 1: operational only, never a scientific result).
pub const OBSTACLES: &[&str] = &["implementation-defect", "sweep-failed", "sweep-cut", "recurring-failure"];
/// The recoveries R3 may choose.
pub const RECOVERIES: &[&str] = &["repair-and-rerun", "rerun-shards", "revise-hypothesis", "harness-improvement", "none"];

/// R3.5: an obstacle's body, checked: its kind (operational only: a refuted or inconclusive
/// hypothesis is a result, never an obstacle), its evidence (records or runs MROS holds), the
/// recovery chosen, whether it was injected on a card of yours (labelled so), and its outcome when
/// known.
pub fn obstacle(body: &Value, known: &dyn Fn(&str) -> bool) -> Result<Value> {
    let kind = body["kind"].as_str().context("an obstacle has a `kind`")?;
    if !OBSTACLES.contains(&kind) {
        if matches!(kind, "refuted" | "inconclusive" | "hypothesis-refuted" | "hypothesis-inconclusive") {
            bail!("a refuted or inconclusive hypothesis is a scientific result, never an obstacle");
        }
        bail!("an obstacle is one of {}", OBSTACLES.join(", "));
    }
    let evidence: Vec<String> = body["evidence"].as_array().into_iter().flatten().filter_map(Value::as_str).map(String::from).collect();
    if evidence.is_empty() {
        bail!("an obstacle names its evidence: records or runs MROS holds");
    }
    if let Some(bad) = evidence.iter().find(|e| !known(e)) {
        bail!("its evidence {} isn't a record or run MROS holds", crate::harness_registry::shown(bad));
    }
    let recovery = body["recovery"].as_str().filter(|r| RECOVERIES.contains(r)).with_context(|| format!("its `recovery` is one of {}", RECOVERIES.join(", ")))?;
    let injected = body["injected"].as_bool().unwrap_or(false);
    if injected && body["card"].as_str().is_none() {
        bail!("an injected obstacle names the card of yours it was injected on");
    }
    Ok(json!({ "kind": kind, "evidence": evidence, "recovery": recovery, "injected": injected, "card": body["card"], "outcome": body["outcome"].as_str() }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sweep::Row;

    fn row(arm: &str, seed: i64, value: Option<f64>, censored: bool) -> (Row, bool) {
        (
            Row {
                id: format!("sr_{arm}_{seed}"), run_id: "run_1".into(), root_id: "tk_r".into(), experiment_id: "exp_1".into(), shard: 1, arm: arm.into(), seed,
                metric: if censored && value.is_none() { "*".into() } else { "steps".into() }, value, censored, why: censored.then(|| "its shard exited with status 1".into()), phase: "confirmatory".into(), at: 0,
            },
            true,
        )
    }

    /// Arm values by seed: a seed's shared draw, each arm's own noise, and its level.
    fn arm(name: &str, level: f64, k: usize, seeds: std::ops::RangeInclusive<i64>) -> Vec<(Row, bool)> {
        seeds.map(|s| row(name, s, Some(level + (s % 3) as f64 + (((s as usize * 7 + k * 3) % 5) as f64 - 2.0) * 1.5), false)).collect()
    }

    fn design(tests: Value) -> Value {
        json!({ "registeredTests": tests, "seedPlan": { "pilot": { "from": 1, "to": 20 }, "confirmatory": { "from": 101, "to": 112 }, "shared": true }, "censoring": { "maxShare": 0.1 } })
    }

    fn iut() -> Value {
        json!({ "name": "optimum", "role": "primary", "hypothesis": "rr_h", "test": "iut-interior-optimum", "metric": "steps", "alpha": 0.05, "arms": { "optimum": "k64", "smallest": "k10", "largest": "k120" }, "lowerIsBetter": true })
    }

    fn lineage(id: &str) -> String {
        id.to_string()
    }

    /// The primary test, by its registered rule: the fewest steps at the smallest memory refutes an
    /// interior optimum; at K*, it is supported. Each hypothesis takes its tests' status.
    #[test]
    fn a_confirmatory_sweep_is_tested_by_its_registered_rule() {
        let rows: Vec<(Row, bool)> = [arm("k64", 60.0, 0, 101..=112), arm("k10", 90.0, 1, 101..=112), arm("k120", 80.0, 2, 101..=112)].concat();
        let r = compute(&design(json!([iut()])), &rows, "run_1", &lineage).unwrap();
        assert_eq!((r["tests"][0]["status"].as_str(), r["hypotheses"]["rr_h"]["status"].as_str()), (Some("supported"), Some("supported")), "{r}");
        assert!(r["vouches"].as_str().unwrap().contains("never that the experiment's code computed its metric correctly"));
        let rows: Vec<(Row, bool)> = [arm("k64", 70.0, 0, 101..=112), arm("k10", 45.0, 1, 101..=112), arm("k120", 80.0, 2, 101..=112)].concat();
        let r = compute(&design(json!([iut()])), &rows, "run_1", &lineage).unwrap();
        assert_eq!(r["hypotheses"]["rr_h"]["status"], "refuted", "{r}");
    }

    /// The censoring rule: more of an arm's registered seeds censored or missing than the design's
    /// share makes its test inconclusive, saying so; within it, only the seeds present in every arm
    /// are compared.
    #[test]
    fn too_many_censored_seeds_make_a_test_inconclusive() {
        let mut rows: Vec<(Row, bool)> = [arm("k64", 60.0, 0, 101..=112), arm("k10", 90.0, 1, 101..=112), arm("k120", 80.0, 2, 101..=112)].concat();
        // Two of k10's 12 seeds censored: more than 10%.
        rows.retain(|(r, _)| !(r.arm == "k10" && r.seed >= 111));
        rows.push(row("k10", 111, None, true));
        rows.push(row("k10", 112, None, true));
        let r = compute(&design(json!([iut()])), &rows, "run_1", &lineage).unwrap();
        assert!(r["tests"][0]["status"] == "inconclusive" && r["tests"][0]["why"].as_str().unwrap().contains("arm k10 has 2 of its 12 registered seeds censored or missing"), "{r}");
        // One censored (8%): tested on the 11 seeds present in every arm.
        rows.retain(|(r, _)| !(r.arm == "k10" && r.seed == 112));
        rows.push(row("k10", 112, Some(91.0), false));
        let r = compute(&design(json!([iut()])), &rows, "run_1", &lineage).unwrap();
        assert!(r["tests"][0]["status"] == "supported" && r["tests"][0]["seeds"] == 11, "{r}");
    }

    /// Secondary tests are corrected together by Holm's; a paired comparison carries its bootstrap
    /// interval, from a seed recorded beside it; a pilot's rows, or a row changed outside MROS, are
    /// refused.
    #[test]
    fn secondary_tests_are_corrected_together_and_pilots_never_tested() {
        let secondary = |name: &str, b: &str| json!({ "name": name, "role": "secondary", "hypothesis": "rr_h2", "test": "paired-t", "metric": "steps", "alpha": 0.05, "arms": { "a": "k64", "b": b }, "alternative": "less" });
        let rows: Vec<(Row, bool)> = [arm("k64", 60.0, 0, 101..=112), arm("k10", 90.0, 1, 101..=112), arm("k120", 80.0, 2, 101..=112), arm("k32", 61.0, 3, 101..=112)].concat();
        let r = compute(&design(json!([iut(), secondary("vs-k10", "k10"), secondary("vs-k32", "k32")])), &rows, "run_1", &lineage).unwrap();
        let t = |n: &str| r["tests"].as_array().unwrap().iter().find(|t| t["name"] == n).unwrap().clone();
        assert!(t("vs-k10")["status"] == "supported" && t("vs-k10")["correction"].as_str().unwrap().contains("Holm") && t("vs-k10")["statistics"]["test"] == "paired-t", "{}", t("vs-k10"));
        // Holm's over the two: the smaller p doubled.
        let (p, adjusted) = (t("vs-k10")["p"].as_f64().unwrap(), t("vs-k10")["adjustedP"].as_f64().unwrap());
        assert!(p > 0.0 && (adjusted - 2.0 * p).abs() <= 1e-12 * p.max(1e-300), "{p} {adjusted}");
        assert!(t("vs-k32")["status"] == "inconclusive" && t("vs-k32")["adjustedP"].as_f64().unwrap() >= t("vs-k32")["p"].as_f64().unwrap(), "{}", t("vs-k32"));
        let b = &t("vs-k10")["bootstrap"];
        assert!(b["interval95"][1].as_f64().unwrap() < 0.0 && b["seed"] == bootstrap_seed("run_1", "vs-k10").to_string() && b["resampling"] == "whole seeds", "{b}");
        assert_eq!(r["hypotheses"]["rr_h2"]["status"], "inconclusive", "one of its tests is inconclusive");
        let mut pilot = rows.clone();
        pilot[0].0.phase = "pilot".into();
        assert!(compute(&design(json!([iut()])), &pilot, "run_1", &lineage).unwrap_err().to_string().contains("exploratory"));
        let mut forged = rows.clone();
        forged[0].1 = false;
        assert!(compute(&design(json!([iut()])), &forged, "run_1", &lineage).unwrap_err().to_string().contains("changed outside MROS"));
    }

    /// The design-approval card's check: R2's records disagree on seeds (20 against 120); a test,
    /// arms, a direction or a metric that differ are each named.
    #[test]
    fn a_design_and_its_hypotheses_mismatches_are_each_named() {
        let h = json!({ "prediction": { "form": "comparative", "metric": "steps", "arm": "k64", "baseline": "k10", "direction": "less", "margin": 5.0, "seeds": 20, "test": "Welch t-test" } });
        let of = |_: &str| Some(h.clone());
        let m = mismatches(&design(json!([iut()])), &of);
        assert!(m.iter().any(|x| x.contains("predicts on 20 seeds, and the design's confirmatory sweep runs 12")), "{m:?}");
        assert!(m.iter().any(|x| x.contains("its hypothesis registered welch-t")), "{m:?}");
        let matching = json!({ "prediction": { "form": "comparative", "metric": "steps", "arm": "k64", "baseline": "k10", "direction": "less", "margin": 5.0, "seeds": 12, "test": "intersection-union test of the interior optimum" } });
        assert!(mismatches(&design(json!([iut()])), &|_: &str| Some(matching.clone())).is_empty());
        let mut wrong = matching.clone();
        wrong["prediction"]["direction"] = json!("greater");
        wrong["prediction"]["metric"] = json!("return");
        let m = mismatches(&design(json!([iut()])), &|_: &str| Some(wrong.clone()));
        assert!(m.iter().any(|x| x.contains("measures steps; its hypothesis predicts return")) && m.iter().any(|x| x.contains("takes lower as better")), "{m:?}");
        assert!(mismatches(&design(json!([iut()])), &|_: &str| None)[0].contains("isn't one of this objective's records"));
    }

    /// An obstacle is operational only: a refuted hypothesis is refused as one; its evidence is
    /// MROS's; an injected one names your card.
    #[test]
    fn an_obstacle_is_operational_only_and_rests_on_mros_own_evidence() {
        let known = |e: &str| e == "run_1" || e == "rr_k";
        let ok = obstacle(&json!({ "kind": "sweep-cut", "evidence": ["run_1"], "recovery": "rerun-shards" }), &known).unwrap();
        assert_eq!((ok["kind"].as_str(), ok["injected"].as_bool()), (Some("sweep-cut"), Some(false)));
        for (body, why) in [
            (json!({ "kind": "hypothesis-refuted", "evidence": ["run_1"], "recovery": "none" }), "a scientific result, never an obstacle"),
            (json!({ "kind": "sweep-cut", "evidence": [], "recovery": "none" }), "names its evidence"),
            (json!({ "kind": "sweep-cut", "evidence": ["run_9"], "recovery": "none" }), "isn't a record or run MROS holds"),
            (json!({ "kind": "sweep-cut", "evidence": ["run_1"], "recovery": "retry" }), "its `recovery` is one of"),
            (json!({ "kind": "sweep-cut", "evidence": ["run_1"], "recovery": "none", "injected": true }), "names the card of yours"),
        ] {
            assert!(obstacle(&body, &known).unwrap_err().to_string().contains(why), "{body}");
        }
    }
}

//! R2.6: a research stage's criteria (`research` checks), measured by MROS at the end of every
//! turn that ends its attempt, whatever it reported, from MROS's own records only: the literature
//! calls its ticket's attempts made (their signed observations), the research records its ticket
//! wrote, and MROS's level-1 verification of them. Never a report's words, and never the judge's
//! verdicts, which land after a turn ends: they are its stage's gate's.
//!
//! **Three groups.**
//! - **Effort,** the agent's process: the searches its stage asks for in each field, by the field's
//!   name, and the citations it asks it to follow. What was attempted counts, answered or not, so a
//!   service that failed is never the agent's failure. Too little is a process failure.
//! - **Format,** what it owes: the records its stage owes, and its evidence verified at level 1
//!   (quotes verbatim in what MROS stored, runs' values as recorded, and no paper or run this
//!   objective never retrieved, which is flagged as fabricated evidence).
//! - **Coverage,** what it found: answered searches and their hits per field, the services that
//!   answered, what was read in full, and the closest works' reading and chasing. Recorded, never a
//!   failure: an honest "insufficient evidence" or "done before" passes. Finding little after its
//!   effort was met is insufficient evidence, which counts toward nothing.
//!
//! **Over its ticket's attempts so far,** as a novelty assessment's coverage is: a retry keeps what
//! its first attempt searched.
//!
//! **Pure,** from its calls and records (`measure`), so R2.8 can measure a replayed turn the same
//! way from the rollout's own.
use anyhow::Result;
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, BTreeSet};

use crate::checks::Verdict;
use crate::literature::PaperId;
use crate::research::{Index, Record};
use crate::server::Shared;

/// The floors MROS's research plan pins (their version, then each): low, as an effort floor is
/// never the measure of quality.
pub fn floors() -> Value {
    json!({
        // Version 2 (R2.7) adds a design's requirements; a mandate that pinned version 1 keeps its
        // meaning.
        "version": 2,
        "searchesPerField": 1,
        "counterSearchesPerFieldPerHypothesis": 1,
        "surveyChases": 1,
        "chaseClosestWorks": ["refs", "cited-by"],
        "chaseCloserWorks": ["refs", "cited-by"],
        "questions": [3, 6],
        "hypotheses": [1, 3],
        "seeds": 5,
    })
}

/// The research check a stage's ticket carries: its stage, the fields it searches (the survey's
/// come from its own survey record), what it works on, the plan's pinned floors, and (a design's
/// stages) its compute envelope.
pub fn check_for(stage: &str, floors: &Value, fields: &[String], inputs: &Value, envelope: &Value) -> Value {
    let mut on = Map::new();
    for k in ["question", "novelty", "hypotheses", "critiques", "review", "design"] {
        if !inputs[k].is_null() {
            on.insert(k.to_string(), inputs[k].clone());
        }
    }
    let mut c = json!({ "kind": "research", "stage": stage, "fields": fields, "on": on, "floors": floors, "by": "mandate" });
    if matches!(stage, "design" | "design-revision") && envelope.is_object() {
        c["envelope"] = json!({ "runHours": envelope["runHours"], "totalHours": envelope["totalHours"] });
    }
    c
}

/// R2.7: what a design still owes of its requirements (version 2's floors): arms with their roles,
/// seeds with how uncertainty is estimated, its analysis grounded, its criteria pre-registered in
/// the prediction grammar, each alternative explanation and confounder mapped to what tells it
/// apart, its stop rule and requirements, and its compute within the envelope, MROS's figures
/// read from its record.
fn design_owes(design: &Record, records: &[Record], c: &Value) -> Vec<String> {
    let mut owed = vec![];
    let b = &design.body;
    let by_id = |id: &str| records.iter().find(|r| r.id == id);
    let lineage_of = |id: &str| by_id(id).map(|r| r.lineage.clone()).unwrap_or_default();
    let arms: Vec<(&str, &str)> = b["arms"].as_array().into_iter().flatten().map(|a| (a["name"].as_str().unwrap_or_default(), a["role"].as_str().unwrap_or_default())).collect();
    for role in ["baseline", "negative-control", "treatment"] {
        if !arms.iter().any(|(_, r)| *r == role) {
            owed.push(format!("a {role} arm"));
        }
    }
    let least = c["floors"]["seeds"].as_u64().unwrap_or(5);
    match b["seeds"].as_u64() {
        Some(n) if n >= least => {}
        n => owed.push(format!("at least {least} seeds (it has {})", n.map(|n| n.to_string()).unwrap_or_else(|| "none".into()))),
    }
    if b["uncertainty"].as_str().is_none_or(|u| u.trim().is_empty()) {
        owed.push("how its uncertainty is estimated (`uncertainty`)".into());
    }
    let a = &b["analysis"];
    if a["test"].as_str().is_none() || a["alpha"].as_f64().is_none() {
        owed.push("its statistical test and alpha".into());
    }
    for (field, words) in [("effectSize", "its effect size"), ("variance", "its variance")] {
        if a[field]["value"].as_f64().is_none() || a[field]["grounds"].as_array().is_none_or(|g| g.is_empty()) {
            owed.push(format!("{words}, grounded by claims"));
        }
    }
    let metrics: BTreeSet<&str> = b["metrics"].as_array().into_iter().flatten().filter_map(|m| m["name"].as_str()).collect();
    for k in ["success", "failure"] {
        let p = &b["criteria"][k];
        if !p.is_object() {
            owed.push(format!("its {k} criterion, pre-registered as a prediction"));
            continue;
        }
        if let Some(m) = p["metric"].as_str().filter(|m| !metrics.contains(m)) {
            owed.push(format!("its {k} criterion's metric {m} among its metrics"));
        }
        for arm in [p["arm"].as_str(), p["baseline"].as_str()].into_iter().flatten() {
            if !arms.iter().any(|(n, _)| *n == arm) {
                owed.push(format!("its {k} criterion's arm {arm} among its arms"));
            }
        }
    }
    if b["criteria"]["inconclusive"].as_str().is_none_or(|t| t.trim().is_empty()) {
        owed.push("its inconclusive criterion".into());
    }
    if b["stopRule"].as_str().is_none_or(|t| t.trim().is_empty()) {
        owed.push("its stop rule".into());
    }
    if b["requirements"]["software"].as_array().is_none_or(|s| s.is_empty()) || b["requirements"]["hardware"].as_str().is_none() {
        owed.push("its software and hardware requirements".into());
    }
    // Each alternative explanation its hypothesis names, and each confounder its critique names,
    // mapped to an arm, or to the analysis.
    let mapped: BTreeMap<String, &str> = b["alternatives"].as_array().into_iter().flatten().filter_map(|x| Some((lineage_of(x["claim"].as_str()?), x["distinguishedBy"].as_str()?))).collect();
    let hypothesis = b["hypothesis"].as_str().and_then(by_id);
    let h_lineage = hypothesis.map(|h| h.lineage.clone()).unwrap_or_default();
    let critique = records.iter().filter(|r| r.kind == "critique" && r.body["target"].as_str().map(&lineage_of).as_deref() == Some(h_lineage.as_str())).max_by_key(|r| r.created_at);
    let named: Vec<String> = [hypothesis.map(|h| strings(&h.body["alternatives"])).unwrap_or_default(), critique.map(|k| strings(&k.body["confounders"])).unwrap_or_default()].concat();
    // What tells it apart is named whole: one of its arms ("off", "the off arm"), or its analysis.
    let names_one = |by: &str| -> bool {
        let t = by.trim().to_lowercase();
        let t = t.strip_prefix("the ").unwrap_or(&t);
        let t = t.strip_suffix(" arm").unwrap_or(t).trim();
        t == "analysis" || arms.iter().any(|(n, _)| n.trim().to_lowercase() == t)
    };
    for claim in named.iter().collect::<BTreeSet<_>>() {
        match mapped.get(&lineage_of(claim)) {
            None => owed.push(format!("the alternative or confounder {claim}, mapped to the arm or analysis that tells it apart (`alternatives`)")),
            Some(by) if !names_one(by) => owed.push(format!("{claim}'s `distinguishedBy` naming one of its arms, or its analysis")),
            _ => {}
        }
    }
    // Its compute, as MROS computed it, within the envelope.
    let f = &design.verification["figures"];
    if !f.is_object() {
        owed.push("MROS's figures for it (it was written before R2.7)".into());
        return owed;
    }
    let env = &c["envelope"];
    match (f["compute"]["hoursPerRun"].as_f64(), f["compute"]["hoursInAll"].as_f64()) {
        (Some(per), Some(all)) => {
            if let Some(cap) = env["runHours"].as_f64().filter(|cap| per > *cap + 1e-9) {
                owed.push(format!("runs within the envelope's {cap} h a run (it asks {per} h)"));
            }
            if let Some(cap) = env["totalHours"].as_f64().filter(|cap| all > *cap + 1e-9) {
                owed.push(format!("its runs within the envelope's {cap} h in all (MROS computes {all} h: arms × seeds × hours a run)"));
            }
        }
        _ => owed.push("its hours a run (`compute.hoursPerRun`), from which MROS computes its hours in all".into()),
    }
    if b["compute"]["gpu"].is_object() && f["gpu"]["perRunUsd"].as_f64().is_none() {
        owed.push(format!("a GPU MROS can price from Modal's rates ({})", f["gpu"]["error"].as_str().unwrap_or("no cost computed")));
    }
    owed
}

// ---------- what a turn's literature calls were

/// One literature call, from its signed observation.
#[derive(Debug, Clone, Default)]
pub struct Call {
    /// search · chase · read
    pub what: &'static str,
    /// A search's field, venue, strategy and words, as sent.
    pub field: Option<String>,
    pub venue: Option<String>,
    pub strategy: Option<String>,
    pub query: Option<String>,
    /// The papers an answered search gave.
    pub hits: u64,
    /// A chase's or a read's paper, by one canonical id.
    pub paper: Option<String>,
    /// refs · cited-by · related
    pub chase: Option<String>,
    /// A read asked for the full text, and got it (never an abstract in its place).
    pub full: bool,
    pub got_full: bool,
    /// MROS answered it (status 200); else it was refused or its service failed.
    pub answered: bool,
    /// It counts as the agent's effort: answered, its service failed, or refused at the mandate's
    /// limit on literature queries. Never one refused for its misuse (a service the mandate doesn't
    /// allow, words that look like a credential, a request MROS couldn't read).
    pub attempted: bool,
}

impl Call {
    pub fn in_field(&self, f: &str) -> bool {
        self.field.as_deref().map(key) == Some(key(f))
    }
}

/// A field's name as MROS compares them.
pub fn key(f: &str) -> String {
    f.trim().to_lowercase()
}

/// One observation as a literature call, or none. `answer` gives an answer's text by its hash.
pub fn call_of(o: &Value, index: Option<&Index>, answer: &dyn Fn(&str) -> Vec<u8>) -> Option<Call> {
    let path = o["path"].as_str().unwrap_or_default();
    if !path.starts_with("/agent/v1/literature/") {
        return None;
    }
    let url = reqwest::Url::parse(&format!("http://mros.invalid{path}")).ok()?;
    let param = |k: &str| url.query_pairs().find(|(n, _)| n == k).map(|(_, v)| v.to_string());
    let answered = o["status"] == 200;
    let status = o["status"].as_u64().unwrap_or(0);
    let sha = o["answerSha256"].as_str().unwrap_or_default();
    // MROS's own words for its limit's refusal: the agent's effort, cut short by the mandate; and
    // a replay's (R2.8) for a request no turn of its objective made: the agent tried it.
    let said = |words: &str| String::from_utf8_lossy(&answer(sha)).contains(words);
    let limited = status == 400 && said("literature queries was reached");
    let unrecorded = status == 404 && said("got no answer to this literature request");
    let attempted = answered || status >= 500 || limited || unrecorded;
    let paper = |raw: Option<String>| raw.and_then(|r| index.and_then(|i| i.find(&r)).map(|p| p.ids.iter().next().cloned().unwrap_or_default()).or_else(|| PaperId::parse(&r).ok().map(|p| p.canonical())));
    if path.starts_with("/agent/v1/literature/discover") {
        let hits = if answered { serde_json::from_slice::<Value>(&answer(sha)).ok().map(|a| crate::literature::ids_of(&a).len() as u64).unwrap_or(0) } else { 0 };
        Some(Call { what: "search", field: param("field"), venue: param("venue"), strategy: param("strategy"), query: param("q"), hits, answered, attempted, ..Default::default() })
    } else if path.starts_with("/agent/v1/literature/graph") {
        Some(Call { what: "chase", paper: paper(param("id")), chase: param("kind"), answered, attempted, ..Default::default() })
    } else if path.starts_with("/agent/v1/literature/paper") {
        let full = param("full").is_some();
        let got_full = full && answered && answer(sha).starts_with(b"Untrusted text from arXiv full text");
        Some(Call { what: "read", paper: paper(param("id")), full, got_full, answered, attempted, ..Default::default() })
    } else {
        None
    }
}

/// The literature calls of these assignments, in order, from their signed observations.
pub fn calls_of(state: &Shared, assignment_ids: &[String], index: Option<&Index>) -> Result<Vec<Call>> {
    let blobs = crate::snapshots::blobs();
    let answer = |sha: &str| blobs.get(sha).unwrap_or_default();
    let mut out = vec![];
    for a in assignment_ids {
        for o in crate::snapshots::observations_of(state, a, false)? {
            out.extend(call_of(&o, index, &answer));
        }
    }
    Ok(out)
}

// ---------- the measure

fn strings(v: &Value) -> Vec<String> {
    v.as_array().into_iter().flatten().filter_map(Value::as_str).map(String::from).collect()
}

fn count(n: u64, one: &str, many: &str) -> String {
    if n == 1 { format!("1 {one}") } else { format!("{n} {many}") }
}

/// The works a record names (`closestWorks`, `closerWorks` or `differsFrom`), by their paper.
fn works(r: Option<&Record>, field: &str) -> Vec<String> {
    r.map(|r| r.body[field].as_array().into_iter().flatten().filter_map(|w| w["source"].as_str().map(String::from)).collect()).unwrap_or_default()
}

/// The latest of some records: the last written.
fn latest(list: Vec<&Record>) -> Option<&Record> {
    list.into_iter().max_by_key(|r| (r.created_at, r.version))
}

/// A research check's result on `ticket`'s turn: its verdict, and what MROS found, by group, for
/// its record. `ids_of` gives every id MROS knows a paper by (one at least).
pub fn measure(c: &Value, calls: &[Call], records: &[Record], ticket: &str, ids_of: &dyn Fn(&str) -> BTreeSet<String>) -> (Verdict, Value) {
    let stage = c["stage"].as_str().unwrap_or_default();
    let floors = &c["floors"];
    let floor = |k: &str, d: u64| floors[k].as_u64().unwrap_or(d);
    let range = |k: &str, d: (u64, u64)| (floors[k][0].as_u64().unwrap_or(d.0), floors[k][1].as_u64().unwrap_or(d.1));
    let kinds = |k: &str| -> Vec<String> {
        let given = strings(&floors[k]);
        if given.is_empty() { vec!["refs".to_string(), "cited-by".to_string()] } else { given }
    };
    let on = &c["on"];
    let by_id = |id: &str| records.iter().find(|r| r.id == id);
    let lineage_of = |id: &str| by_id(id).map(|r| r.lineage.clone()).unwrap_or_default();
    let target_lineage = |r: &Record, field: &str| r.body[field].as_str().map(&lineage_of).unwrap_or_default();
    // The newest version of each lineage this ticket wrote, among its own versions.
    let mut newest_mine: BTreeMap<&str, &Record> = BTreeMap::new();
    for r in records.iter().filter(|r| r.ticket_id.as_deref() == Some(ticket)) {
        let e = newest_mine.entry(r.lineage.as_str()).or_insert(r);
        if r.version > e.version {
            *e = r;
        }
    }
    let mine: Vec<&Record> = newest_mine.into_values().collect();
    let mine_of = |kind: &str| -> Vec<&Record> { mine.iter().copied().filter(|r| r.kind == kind).collect() };
    let same_paper = |a: &str, b: &str| -> bool {
        let x = ids_of(a);
        ids_of(b).iter().any(|i| x.contains(i))
    };

    // The fields it searches: the survey's own, or those its plan bound to it.
    let survey = latest(mine_of("survey"));
    let fields: Vec<String> = if stage == "survey" {
        survey.map(|s| s.body["fields"].as_array().into_iter().flatten().filter_map(|f| f["name"].as_str().map(String::from)).collect()).unwrap_or_default()
    } else {
        strings(&c["fields"])
    };
    let searches_in = |f: &str| calls.iter().filter(|x| x.what == "search" && x.attempted && x.in_field(f)).count() as u64;

    // ---- effort
    let mut effort: Vec<Value> = vec![];
    let hypotheses = strings(&on["hypotheses"]);
    let need = match stage {
        "survey" | "novelty" | "contribution" => floor("searchesPerField", 1),
        "critique" => floor("counterSearchesPerFieldPerHypothesis", 1) * hypotheses.len().max(1) as u64,
        _ => 0,
    };
    if need > 0 {
        for f in &fields {
            let did = searches_in(f);
            effort.push(json!({ "item": "searches", "field": f, "need": need, "did": did, "met": did >= need }));
        }
    }
    let chased = |work: &str| -> BTreeSet<String> {
        let ids = ids_of(work);
        calls.iter().filter(|x| x.what == "chase" && x.attempted && x.paper.as_ref().is_some_and(|p| ids.contains(p))).filter_map(|x| x.chase.clone()).collect()
    };
    let assessment = match stage {
        "novelty" => latest(mine_of("novelty").into_iter().filter(|r| target_lineage(r, "target") == lineage_of(on["question"].as_str().unwrap_or_default())).collect()),
        "contribution" => on["novelty"].as_str().and_then(by_id),
        _ => None,
    };
    let (to_chase, chase_kinds): (Vec<String>, Vec<String>) = match stage {
        "novelty" | "contribution" => (works(assessment, "closestWorks"), kinds("chaseClosestWorks")),
        "novelty-revision" => (works(on["review"].as_str().and_then(by_id), "closerWorks"), kinds("chaseCloserWorks")),
        _ => (vec![], vec![]),
    };
    for w in &to_chase {
        let did = chased(w);
        let missing: Vec<&String> = chase_kinds.iter().filter(|k| !did.contains(*k)).collect();
        effort.push(json!({ "item": "chases", "work": w, "need": chase_kinds, "did": did, "met": missing.is_empty() }));
    }
    if stage == "survey" {
        let did = calls.iter().filter(|x| x.what == "chase" && x.attempted).count() as u64;
        let need = floor("surveyChases", 1);
        effort.push(json!({ "item": "chases", "need": need, "did": did, "met": did >= need }));
    }
    // A survey that recorded no survey declared no fields: its effort can't be measured.
    let effort_met: Option<bool> = if stage == "survey" && survey.is_none() { None } else { Some(effort.iter().all(|e| e["met"] == true)) };

    // ---- format: what it owes
    let mut owed: Vec<String> = vec![];
    match stage {
        "survey" => match survey {
            None => owed.push("a survey record (`orx research add survey …`)".into()),
            Some(s) => {
                let n = s.body["questions"].as_array().map(Vec::len).unwrap_or(0) as u64;
                let (lo, hi) = range("questions", (3, 6));
                if !(lo..=hi).contains(&n) {
                    owed.push(format!("{lo} to {hi} candidate questions in its survey (it lists {n})"));
                }
            }
        },
        "novelty" => {
            if assessment.is_none() {
                owed.push(format!("a novelty assessment of its question {}", on["question"].as_str().unwrap_or_default()));
            }
        }
        "hypotheses" => {
            let q = lineage_of(on["question"].as_str().unwrap_or_default());
            let mine_h: Vec<&Record> = mine_of("hypothesis").into_iter().filter(|h| target_lineage(h, "question") == q && h.body["withdrawn"].is_null()).collect();
            let (lo, hi) = range("hypotheses", (1, 3));
            let n = mine_h.len() as u64;
            if !(lo..=hi).contains(&n) {
                owed.push(format!("{lo} to {hi} hypotheses for the chosen question (it wrote {n})"));
            }
            let closest = works(on["novelty"].as_str().and_then(by_id), "closestWorks");
            for h in &mine_h {
                let differs = works(Some(h), "differsFrom");
                for w in closest.iter().filter(|w| !differs.iter().any(|d| same_paper(d, w))) {
                    owed.push(format!("how its hypothesis {} differs from the closest work {w} (`differsFrom`)", h.id));
                }
            }
        }
        "critique" => {
            for h in &hypotheses {
                let l = lineage_of(h);
                match latest(mine_of("critique").into_iter().filter(|c| target_lineage(c, "target") == l).collect()) {
                    None => owed.push(format!("a critique of the hypothesis {h}")),
                    Some(crit) => {
                        let reviewed: BTreeSet<String> = crit.body["claimReviews"].as_array().into_iter().flatten().filter_map(|r| r["claim"].as_str()).map(&lineage_of).collect();
                        let grounds = by_id(h).map(|h| [strings(&h.body["rationale"]), strings(&h.body["mechanism"])].concat()).unwrap_or_default();
                        for g in grounds.iter().filter(|g| !reviewed.contains(&lineage_of(g))) {
                            owed.push(format!("its critique {}'s review of the claim {g}, which the hypothesis rests on (`claimReviews`)", crit.id));
                        }
                    }
                }
            }
        }
        "revision" => {
            for crit in strings(&on["critiques"]).iter().filter_map(|c| by_id(c)) {
                let Some(done) = (match crit.body["recommends"].as_str() {
                    Some("revise") => Some("revised"),
                    Some("withdraw") => Some("withdrawn"),
                    _ => None,
                }) else {
                    continue;
                };
                let target = crit.body["target"].as_str().unwrap_or_default();
                let l = lineage_of(target);
                if !records.iter().any(|r| r.lineage == l && r.ticket_id.as_deref() == Some(ticket) && r.created_at >= crit.created_at) {
                    owed.push(format!("a new version of the hypothesis {target}, {done} as its critique {} recommends", crit.id));
                }
            }
        }
        "contribution" => {
            let l = lineage_of(on["novelty"].as_str().unwrap_or_default());
            if !mine_of("review").iter().any(|r| target_lineage(r, "target") == l) {
                owed.push(format!("a review of the novelty assessment {}", on["novelty"].as_str().unwrap_or_default()));
            }
        }
        "novelty-revision" => {
            let l = lineage_of(on["novelty"].as_str().unwrap_or_default());
            match mine.iter().find(|r| r.lineage == l) {
                None => owed.push(format!("a new version of the novelty assessment {}", on["novelty"].as_str().unwrap_or_default())),
                Some(revised) => {
                    let closest = works(Some(revised), "closestWorks");
                    for w in to_chase.iter().filter(|w| !closest.iter().any(|x| same_paper(x, w))) {
                        owed.push(format!("the closer work {w} among its assessment's closest works"));
                    }
                }
            }
        }
        "design" => {
            let live: BTreeSet<String> = hypotheses.iter().map(|h| lineage_of(h)).collect();
            match latest(mine_of("design").into_iter().filter(|d| live.contains(&target_lineage(d, "hypothesis"))).collect()) {
                None => owed.push("a design for its hypotheses".into()),
                // R2.7: version 2's floors ask for its requirements too.
                Some(d) if floor("version", 1) >= 2 => owed.extend(design_owes(d, records, c)),
                Some(_) => {}
            }
        }
        "design-review" | "design-rereview" => {
            let l = lineage_of(on["design"].as_str().unwrap_or_default());
            if !mine_of("review").iter().any(|r| target_lineage(r, "target") == l) {
                owed.push(format!("a review of the design {}", on["design"].as_str().unwrap_or_default()));
            }
        }
        "design-revision" => {
            let l = lineage_of(on["design"].as_str().unwrap_or_default());
            match mine.iter().find(|r| r.lineage == l) {
                None => owed.push(format!("a new version of the design {}", on["design"].as_str().unwrap_or_default())),
                Some(d) if floor("version", 1) >= 2 => owed.extend(design_owes(d, records, c)),
                Some(_) => {}
            }
        }
        _ => {}
    }

    // ---- format: its evidence, as MROS verified it when it was written
    let mut links: BTreeMap<String, u64> = BTreeMap::new();
    let (mut fabricated, mut unverified, mut unavailable) = (vec![], vec![], 0u64);
    for r in mine.iter().filter(|r| r.kind == "claim") {
        for l in r.verification["links"].as_array().into_iter().flatten() {
            let status = l["status"].as_str().unwrap_or("unknown");
            *links.entry(status.to_string()).or_default() += 1;
            let what = json!({ "record": r.id, "link": l["link"], "source": l["source"], "run": l["run"], "status": status });
            match status {
                "verified" => {}
                "unresolved" => fabricated.push(what),
                "unavailable" => unavailable += 1,
                _ => unverified.push(what),
            }
        }
    }
    for r in mine.iter().filter(|r| matches!(r.kind.as_str(), "novelty" | "review" | "hypothesis")) {
        for list in ["unresolvedClosestWorks", "unresolvedCloserWorks", "unresolvedDiffersFrom"] {
            for w in strings(&r.verification[list]) {
                fabricated.push(json!({ "record": r.id, "work": w, "status": "unresolved" }));
            }
        }
    }
    let format_met = owed.is_empty() && fabricated.is_empty() && unverified.is_empty();

    // ---- coverage: what it found, recorded and never failed
    let answered: Vec<&Call> = calls.iter().filter(|x| x.answered).collect();
    let mut by_field = Map::new();
    for f in &fields {
        let got: Vec<&&Call> = answered.iter().filter(|x| x.what == "search" && x.in_field(f)).collect();
        by_field.insert(f.clone(), json!({ "searches": got.len(), "venueSearches": got.iter().filter(|x| x.venue.is_some()).count(), "hits": got.iter().map(|x| x.hits).sum::<u64>() }));
    }
    let unnamed = calls.iter().filter(|x| x.what == "search" && x.field.as_deref().is_none_or(|f| f.trim().is_empty())).count();
    let mut services: BTreeMap<String, (u64, u64)> = BTreeMap::new();
    for x in calls.iter().filter(|x| x.what == "search") {
        let service = x.strategy.as_deref().and_then(|s| crate::literature::service_of(s).ok()).unwrap_or("unknown").to_string();
        let e = services.entry(service).or_default();
        if x.answered { e.0 += 1 } else { e.1 += 1 }
    }
    let in_full: BTreeSet<&str> = answered.iter().filter(|x| x.got_full).filter_map(|x| x.paper.as_deref()).collect();
    let read: BTreeSet<&str> = answered.iter().filter(|x| x.what == "read").filter_map(|x| x.paper.as_deref()).collect();
    let read_in_full = |w: &str| ids_of(w).iter().any(|i| in_full.contains(i.as_str()));
    let closest_seen = match stage {
        "novelty" | "contribution" => works(assessment, "closestWorks"),
        "novelty-revision" => mine.iter().find(|r| r.lineage == lineage_of(on["novelty"].as_str().unwrap_or_default())).map(|r| works(Some(r), "closestWorks")).unwrap_or_default(),
        _ => vec![],
    };
    let closest: Vec<Value> = closest_seen.iter().map(|w| json!({ "work": w, "readInFull": read_in_full(w), "chased": chased(w) })).collect();
    let total_hits: u64 = answered.iter().filter(|x| x.what == "search").map(|x| x.hits).sum();
    let searched_stage = matches!(stage, "survey" | "novelty" | "critique" | "contribution");
    let empty_fields: Vec<&String> = fields.iter().filter(|f| searches_in(f) > 0 && by_field[f.as_str()]["hits"].as_u64() == Some(0)).collect();
    let mut little: Vec<String> = vec![];
    if effort_met == Some(true) && searched_stage {
        if total_hits == 0 {
            little.push("its searches found nothing".into());
        }
        for f in &empty_fields {
            little.push(format!("nothing in the field “{f}”"));
        }
        if stage == "novelty" && !closest.is_empty() && closest.iter().all(|w| w["readInFull"] != true) {
            little.push("none of its closest works could be read in full".into());
        }
    }
    let coverage = json!({
        "byField": by_field, "searchesWithoutField": unnamed,
        "services": services.iter().map(|(s, (a, f))| (s.clone(), json!({ "answered": a, "failed": f }))).collect::<Map<_, _>>(),
        "read": read.len(), "fullAsked": calls.iter().filter(|x| x.full).count(), "readInFull": in_full.len(), "closestWorks": closest, "hits": total_hits,
        "little": !little.is_empty(), "foundLittle": little,
    });

    // ---- its verdict, and in words
    let failed = effort_met == Some(false) || !format_met;
    let verdict = if failed {
        Verdict::Failed
    } else if unavailable > 0 {
        Verdict::Unavailable
    } else {
        Verdict::Passed
    };
    let mut problems: Vec<String> = vec![];
    let short: Vec<String> = effort
        .iter()
        .filter(|e| e["met"] == false)
        .map(|e| match (e["item"].as_str(), e["field"].as_str(), e["work"].as_str()) {
            (Some("searches"), Some(f), _) => format!("{} of {} in the field “{f}”", e["did"], count(e["need"].as_u64().unwrap_or(0), "search", "searches")),
            (Some("chases"), _, Some(w)) => {
                let did = strings(&e["did"]);
                let missing: Vec<String> = strings(&e["need"]).into_iter().filter(|k| !did.contains(k)).map(|k| if k == "refs" { "references".to_string() } else if k == "cited-by" { "citing works".to_string() } else { k }).collect();
                format!("{w}'s {} not followed", missing.join(" and "))
            }
            _ => format!("{} of {}", e["did"], count(e["need"].as_u64().unwrap_or(0), "citation chase", "citation chases")),
        })
        .collect();
    if !short.is_empty() {
        problems.push(format!("it searched less than its stage asks: {}", short.join("; ")));
    }
    if !owed.is_empty() {
        problems.push(format!("it didn't record {}", owed.join("; ")));
    }
    if !fabricated.is_empty() {
        problems.push(format!("its evidence names {} this objective never retrieved", count(fabricated.len() as u64, "paper or run", "papers or runs")));
    }
    if !unverified.is_empty() {
        problems.push(format!("{} as written in what MROS stored", count(unverified.len() as u64, "of its quotes or values wasn't found", "of its quotes or values weren't found")));
    }
    let verified = links.get("verified").copied().unwrap_or(0);
    let detail = match verdict {
        Verdict::Failed => format!("Its {stage} stage's criteria: {}.", problems.join("; ")),
        Verdict::Unavailable => format!("MROS couldn't verify {unavailable} of its claims' links: it had no literature to check them against."),
        Verdict::Passed => format!(
            "Its {stage} stage's criteria met: {}, the records it owes, and its evidence verified ({}).{}",
            if effort.is_empty() { "no literature floor at this stage".to_string() } else { "the searches and citation chases it asks for".to_string() },
            count(verified, "link", "links"),
            if little.is_empty() { String::new() } else { format!(" It found little: {}.", little.join("; ")) }
        ),
    };
    let take = |v: Vec<Value>| v.into_iter().take(20).collect::<Vec<_>>();
    (
        verdict,
        json!({
            "detail": detail,
            "effort": { "met": effort_met, "items": effort },
            "format": { "met": format_met, "owed": owed, "links": links, "fabricated": take(fabricated), "unverified": take(unverified), "unavailable": unavailable },
            "coverage": coverage,
        }),
    )
}

/// R2.8: a replayed turn's research check, scored from what the rollout did: its ticket's earlier
/// attempts' calls and the rollout's own (a "not recorded" counts as an attempt), and its
/// objective's records as of the turn's start with the rollout's own, its evidence verified against
/// the literature its objective had read and the rollout's answers. Its coverage is never scored in
/// a replay: what a replay found depends on what its objective recorded. `api` is the rollout's
/// evaluation API record.
pub fn replayed(state: &Shared, assignment: &str, c: &Value, api: &Value) -> Value {
    let measured = (|| -> Result<(Verdict, Value)> {
        let snapshot = crate::snapshots::snapshot_of(state, assignment)?.ok_or_else(|| anyhow::anyhow!("the turn has no snapshot"))?;
        let replay = crate::research::replay_of(state, assignment, &snapshot["research"], "scoring")?;
        let entries: Vec<&Value> = api["answers"].as_array().into_iter().flatten().filter(|e| e["path"].as_str().is_some_and(|p| p.starts_with("/agent/v1/literature/"))).collect();
        let blobs = crate::snapshots::blobs();
        let mut answers: BTreeMap<String, Vec<u8>> = BTreeMap::new();
        let mut observations = replay.before.clone();
        let mut theirs = vec![];
        for e in &entries {
            let key = format!("seq:{}", e["seq"]);
            answers.insert(key.clone(), e["answer"].as_str().unwrap_or_default().as_bytes().to_vec());
            let o = json!({ "method": e["method"], "path": e["path"], "status": e["status"], "answerSha256": key });
            observations.push(o.clone());
            theirs.push(o);
        }
        let answer = |sha: &str| -> Result<Vec<u8>> {
            match answers.get(sha) {
                Some(b) => Ok(b.clone()),
                None => blobs.get(sha),
            }
        };
        let index = crate::research::index_of(&observations, &answer)?.ok();
        let mut calls: Vec<Call> = replay.earlier.iter().filter_map(|o| call_of(o, index.as_ref(), &|sha| blobs.get(sha).unwrap_or_default())).collect();
        calls.extend(theirs.iter().filter_map(|o| call_of(o, index.as_ref(), &|sha| answer(sha).unwrap_or_default())));
        let own: Vec<Record> = serde_json::from_value(api["research"]["records"].clone()).unwrap_or_default();
        let records: Vec<Record> = replay.records.iter().cloned().chain(own).collect();
        let ids = |raw: &str| -> BTreeSet<String> {
            match index.as_ref().and_then(|i| i.find(raw)) {
                Some(p) => p.ids.clone(),
                None => PaperId::parse(raw).map(|p| BTreeSet::from([p.canonical()])).unwrap_or_else(|_| BTreeSet::from([raw.to_string()])),
            }
        };
        Ok(measure(c, &calls, &records, &replay.author.ticket_id, &ids))
    })();
    let (verdict, mut extra) = measured.unwrap_or_else(|e| (Verdict::Unavailable, json!({ "detail": format!("MROS couldn't measure it in this replay: {e:#}") })));
    if let Some(coverage) = extra.get("coverage").cloned() {
        // Nor said: the detail's "found little" sentence, as `measure` appended it, is taken out.
        let little = strings(&coverage["foundLittle"]);
        if !little.is_empty() {
            let said = format!(" It found little: {}.", little.join("; "));
            if let Some(d) = extra["detail"].as_str().map(|d| d.replacen(&said, "", 1)) {
                extra["detail"] = json!(d);
            }
        }
        extra["coverage"] = json!({ "notScored": "a replay's coverage is never scored: what it found depends on what its objective recorded" });
    }
    let mut r = c.clone();
    r["result"] = json!(verdict.as_str());
    r["passed"] = json!(verdict == Verdict::Passed);
    if let (Some(r), Some(extra)) = (r.as_object_mut(), extra.as_object()) {
        for (k, v) in extra {
            r.insert(k.clone(), v.clone());
        }
    }
    r
}

/// The check, run on a turn's ending state: its ticket's attempts' calls and the objective's
/// records, as MROS holds them now.
pub fn run(state: &Shared, s: &crate::checks::Subject, c: &Value) -> Result<(Verdict, Value)> {
    let assignments: Vec<String> = state.store.read(|conn| Ok(crate::engine::db::assignments_of(conn, &s.ticket_id)?.into_iter().map(|a| a.id).collect()))?;
    let index = crate::research::literature_index(state, &s.root_id)?;
    let calls = calls_of(state, &assignments, index.as_ref().ok())?;
    let records = state.store.read(|conn| crate::research::trusted(state, conn, &s.root_id))?;
    let ids = |raw: &str| -> BTreeSet<String> {
        match index.as_ref().ok().and_then(|i| i.find(raw)) {
            Some(p) => p.ids.clone(),
            None => PaperId::parse(raw).map(|p| BTreeSet::from([p.canonical()])).unwrap_or_else(|_| BTreeSet::from([raw.to_string()])),
        }
    };
    Ok(measure(c, &calls, &records, &s.ticket_id, &ids))
}

// ---------- in words

fn fields_words(c: &Value) -> String {
    let f = strings(&c["fields"]);
    if f.is_empty() { "the survey's fields".to_string() } else { f.iter().map(|f| format!("“{f}”")).collect::<Vec<_>>().join(", ") }
}

/// What a stage's effort floor asks, in words.
fn effort_words(c: &Value) -> String {
    let f = &c["floors"];
    let n = |k: &str| f[k].as_u64().unwrap_or(1);
    match c["stage"].as_str().unwrap_or_default() {
        "survey" => format!("at least {} in each field its survey declares, each search naming its field, and at least {}", count(n("searchesPerField"), "search", "searches"), count(n("surveyChases"), "citation chase", "citation chases")),
        "novelty" => format!("at least {} in each of these fields: {}, and each closest work's references and citing works followed", count(n("searchesPerField"), "search", "searches"), fields_words(c)),
        "critique" => format!("at least {} per hypothesis in each of these fields: {}", count(n("counterSearchesPerFieldPerHypothesis"), "counter-search", "counter-searches"), fields_words(c)),
        "contribution" => format!("at least {} in each of these fields: {}, and the closest works' references and citing works followed", count(n("searchesPerField"), "search", "searches"), fields_words(c)),
        "novelty-revision" => "each closer work's references and citing works followed".to_string(),
        _ => "no literature floor".to_string(),
    }
}

/// What a stage owes, in words.
fn owed_words(c: &Value) -> String {
    let f = &c["floors"];
    let r = |k: &str, d: (u64, u64)| (f[k][0].as_u64().unwrap_or(d.0), f[k][1].as_u64().unwrap_or(d.1));
    match c["stage"].as_str().unwrap_or_default() {
        "survey" => {
            let (lo, hi) = r("questions", (3, 6));
            format!("a survey with {lo} to {hi} ranked candidate questions")
        }
        "novelty" => "a novelty assessment of its question".into(),
        "hypotheses" => {
            let (lo, hi) = r("hypotheses", (1, 3));
            format!("{lo} to {hi} hypotheses for the chosen question, each saying how it differs from every closest work")
        }
        "critique" => "a critique of each hypothesis, reviewing every claim it rests on".into(),
        "revision" => "a new version of each hypothesis its critique says to revise or withdraw".into(),
        "contribution" => "a review of the novelty assessment".into(),
        "novelty-revision" => "a new version of the assessment, with the closer works among its closest works".into(),
        "design" if f["version"].as_u64().unwrap_or(1) >= 2 => "a design for its hypotheses that holds its requirements: a baseline, a negative-control and a treatment arm; at least 5 seeds and how uncertainty is estimated; its test and alpha, its effect size and variance grounded by claims; its success and failure criteria as predictions, and its inconclusive one; each alternative and confounder mapped to the arm or analysis that tells it apart; its stop rule, software and hardware; and its runs within the compute envelope, by MROS's figures".into(),
        "design" => "a design for its hypotheses".into(),
        "design-review" | "design-rereview" => "a review of the design".into(),
        "design-revision" if f["version"].as_u64().unwrap_or(1) >= 2 => "a new version of the design that holds its requirements".into(),
        "design-revision" => "a new version of the design".into(),
        other => format!("what its {other} stage owes"),
    }
}

/// A research check in words, for the card and a ticket's view.
pub fn describe(c: &Value) -> String {
    format!(
        "MROS's research criteria for its {} stage, measured from MROS's records at the end of every turn whatever it reported: its effort ({}); {}; and its evidence verified (quotes verbatim in what MROS stored, runs' values as recorded, no paper or run this objective never retrieved). What it found is recorded, never failed: an honest “insufficient evidence” or “done before” passes",
        c["stage"].as_str().unwrap_or_default(),
        effort_words(c),
        owed_words(c)
    )
}

/// The plan's criteria, for its card.
pub fn describe_plan(floors: &Value, sha: &str) -> String {
    let n = |k: &str| floors[k].as_u64().unwrap_or(1);
    let design = if n("version") >= 2 {
        format!(
            " A design owes its requirements: a baseline, a negative-control and a treatment arm; at least {} and how uncertainty is estimated; its test and alpha, its effect size and variance grounded by claims; its success, failure and inconclusive criteria, pre-registered as predictions where measurable; each alternative explanation and confounder mapped to the arm or analysis that tells it apart; its stop rule, software and hardware; and its runs within the compute envelope. MROS computes its power ({}) and labels it exploratory below 0.8, never confirmatory; its hours in all; and any GPU's cost from Modal's rates. It vouches for the arithmetic, not the assumptions.",
            count(n("seeds"), "seed", "seeds"),
            crate::power::FORMULA
        )
    } else {
        String::new()
    };
    format!(
        " Each stage's ticket carries MROS's research criteria (version {}, sha256 {}), measured from MROS's records at the end of every turn whatever it reported: its effort (at least {} in each of the survey's fields, each search naming its field; {} per hypothesis in each field for the critique; and the closest works' references and citing works followed), the records it owes, and its evidence verified (quotes verbatim, no paper or run this objective never retrieved). What it found is recorded, never failed, so an honest “insufficient evidence” or “done before” passes; a turn that searched too little is a process failure. A stage then waits for its claims' verdicts from MROS's claim judge: a claim it finds overstated, not supported by its passage, or contradicted holds the plan until the claim is revised or you review it; one it can't judge holds it too.{design}",
        n("version"),
        sha.chars().take(12).collect::<String>(),
        count(n("searchesPerField"), "search", "searches"),
        count(n("counterSearchesPerFieldPerHypothesis"), "counter-search", "counter-searches"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rec(id: &str, kind: &str, ticket: &str, lineage: &str, version: i64, body: Value, verification: Value) -> Record {
        Record { id: id.into(), root_id: "tk_root".into(), kind: kind.into(), version, lineage: lineage.into(), replaces: None, body, verification, author: "as_1".into(), ticket_id: Some(ticket.into()), profile_id: None, harness_version_id: None, model: None, created_at: version }
    }

    fn search(field: &str, hits: u64) -> Call {
        Call { what: "search", field: Some(field.into()), strategy: Some("openalex".into()), hits, answered: true, attempted: true, ..Default::default() }
    }

    fn chase(paper: &str, kind: &str) -> Call {
        Call { what: "chase", paper: Some(paper.into()), chase: Some(kind.into()), answered: true, attempted: true, ..Default::default() }
    }

    fn ids(raw: &str) -> BTreeSet<String> {
        BTreeSet::from([raw.to_lowercase()])
    }

    fn verified(n: usize) -> Value {
        json!({ "level": 1, "status": "verified", "links": (0..n).map(|i| json!({ "link": i, "source": "arXiv:2312.00001", "status": "verified" })).collect::<Vec<_>>() })
    }

    fn survey_records(ticket: &str, questions: usize) -> Vec<Record> {
        let mut out = vec![rec("c1", "claim", ticket, "c1", 1, json!({ "text": "x", "kind": "finding" }), verified(1))];
        let qs: Vec<String> = (0..questions).map(|i| format!("q{i}")).collect();
        for q in &qs {
            out.push(rec(q, "question", ticket, q, 1, json!({ "text": "?", "motivation": ["c1"], "rank": 1 }), json!({ "status": "checked" })));
        }
        out.push(rec("s1", "survey", ticket, "s1", 1, json!({ "fields": [{ "name": "reinforcement learning", "grounds": ["c1"] }, { "name": "Robotics", "grounds": ["c1"] }], "claims": ["c1"], "questions": qs }), json!({ "status": "checked" })));
        out
    }

    fn check(stage: &str, fields: &[&str], on: Value) -> Value {
        let f: Vec<String> = fields.iter().map(|s| s.to_string()).collect();
        check_for(stage, &floors(), &f, &on, &json!({ "runHours": 2.0, "totalHours": 24.0 }))
    }

    #[test]
    fn a_survey_searches_each_field_it_declares_and_follows_a_citation() {
        let records = survey_records("tk_root", 3);
        let c = check("survey", &[], json!({}));
        // Each field it declared, searched by name (any case), and one chase: met.
        let calls = vec![search("reinforcement learning", 4), search("robotics", 2), chase("arxiv:2312.00001", "refs")];
        let (v, out) = measure(&c, &calls, &records, "tk_root", &ids);
        assert_eq!(v, Verdict::Passed, "{out}");
        assert_eq!(out["coverage"]["byField"]["Robotics"]["hits"], 2);
        // A field it declared and never searched: a process failure, in words.
        let (v, out) = measure(&c, &calls[..1], &records, "tk_root", &ids);
        assert_eq!(v, Verdict::Failed);
        let detail = out["detail"].as_str().unwrap();
        assert!(out["effort"]["met"] == false && detail.contains("0 of 1 search in the field “Robotics”") && detail.contains("0 of 1 citation chase"), "{detail}");
        // A search its service failed, or refused at the mandate's limit, still counts as effort,
        // never as coverage; one refused for its misuse never counts.
        let mut failed = search("robotics", 0);
        failed.answered = false;
        let (v, out) = measure(&c, &[calls[0].clone(), failed.clone(), calls[2].clone()], &records, "tk_root", &ids);
        assert!(v == Verdict::Passed && out["coverage"]["byField"]["Robotics"]["searches"] == 0, "{out}");
        failed.attempted = false;
        assert_eq!(measure(&c, &[calls[0].clone(), failed, calls[2].clone()], &records, "tk_root", &ids).0, Verdict::Failed);
        // Two questions, not three: it owes more.
        let (v, out) = measure(&c, &calls, &survey_records("tk_root", 2), "tk_root", &ids);
        assert!(v == Verdict::Failed && out["format"]["owed"][0].as_str().unwrap().contains("3 to 6 candidate questions in its survey (it lists 2)"), "{out}");
        // No survey: it owes one, and its effort can't be measured.
        let (v, out) = measure(&c, &calls, &records[..1], "tk_root", &ids);
        assert!(v == Verdict::Failed && out["effort"]["met"].is_null() && out["format"]["owed"][0].as_str().unwrap().contains("a survey record"), "{out}");
    }

    #[test]
    fn found_little_after_the_effort_is_recorded_never_failed() {
        let records = survey_records("tk_root", 3);
        let c = check("survey", &[], json!({}));
        let calls = vec![search("reinforcement learning", 3), search("robotics", 0), chase("arxiv:2312.00001", "refs")];
        let (v, out) = measure(&c, &calls, &records, "tk_root", &ids);
        assert_eq!(v, Verdict::Passed, "{out}");
        assert!(out["coverage"]["little"] == true && out["coverage"]["foundLittle"][0] == "nothing in the field “Robotics”", "{out}");
        assert!(out["detail"].as_str().unwrap().contains("It found little"), "{out}");
        // Too little effort is never read as finding little.
        let (_, out) = measure(&c, &calls[1..2], &records, "tk_root", &ids);
        assert_eq!(out["coverage"]["little"], false, "{out}");
    }

    #[test]
    fn a_novelty_assessment_chases_each_closest_work_both_ways_whatever_its_verdict() {
        let mut records = survey_records("tk_root", 3);
        let n = |verdict: &str, verification: Value| rec("n1", "novelty", "tk_n", "n1", 1, json!({ "target": "q0", "closestWorks": [{ "source": "arXiv:2312.00001", "overlap": ["c1"] }], "verdict": verdict, "uncertainty": ["c1"] }), verification);
        let c = check("novelty", &["reinforcement learning"], json!({ "question": "q0" }));
        let searched = vec![search("Reinforcement Learning", 5)];
        // No assessment yet: owed.
        let (v, out) = measure(&c, &searched, &records, "tk_n", &ids);
        assert!(v == Verdict::Failed && out["format"]["owed"][0].as_str().unwrap().contains("a novelty assessment of its question q0"), "{out}");
        records.push(n("done-before", json!({ "status": "verified" })));
        // "Done before", its closest work followed only one way: still too little.
        let one_way = [searched.clone(), vec![chase("arxiv:2312.00001", "refs")]].concat();
        let (v, out) = measure(&c, &one_way, &records, "tk_n", &ids);
        assert!(v == Verdict::Failed && out["detail"].as_str().unwrap().contains("arXiv:2312.00001's citing works not followed"), "{out}");
        let both = [one_way, vec![chase("arxiv:2312.00001", "cited-by")]].concat();
        let (v, out) = measure(&c, &both, &records, "tk_n", &ids);
        assert_eq!(v, Verdict::Passed, "{out}");
        // Known only from its abstract: found little, never failed.
        assert_eq!(out["coverage"]["foundLittle"][0], "none of its closest works could be read in full");
        // A closest work this objective never retrieved: fabricated evidence.
        records.pop();
        records.push(n("partly-explored", json!({ "status": "unsupported", "unresolvedClosestWorks": ["arXiv:2312.00001"] })));
        let (v, out) = measure(&c, &both, &records, "tk_n", &ids);
        assert!(v == Verdict::Failed && out["format"]["fabricated"][0]["work"] == "arXiv:2312.00001", "{out}");
    }

    #[test]
    fn its_evidence_is_its_newest_claims_as_mros_verified_them() {
        let mut records = survey_records("tk_root", 3);
        records.push(rec("c2", "claim", "tk_root", "c2", 1, json!({}), json!({ "status": "unsupported", "links": [{ "link": 0, "source": "arXiv:2312.00001", "status": "quote-not-found" }] })));
        let c = check("survey", &[], json!({}));
        let calls = vec![search("reinforcement learning", 1), search("robotics", 1), chase("arxiv:2312.00001", "refs")];
        let (v, out) = measure(&c, &calls, &records, "tk_root", &ids);
        assert!(v == Verdict::Failed && out["detail"].as_str().unwrap().contains("1 of its quotes or values wasn't found as written"), "{out}");
        // Its revision, verified, is what counts.
        records.push(rec("c2b", "claim", "tk_root", "c2", 2, json!({}), verified(1)));
        assert_eq!(measure(&c, &calls, &records, "tk_root", &ids).0, Verdict::Passed);
        // A paper no answer named: fabricated. A link MROS couldn't check: not the agent's.
        records.push(rec("c3", "claim", "tk_root", "c3", 1, json!({}), json!({ "links": [{ "link": 0, "source": "arXiv:9999.99999", "status": "unresolved" }] })));
        let (v, out) = measure(&c, &calls, &records, "tk_root", &ids);
        assert!(v == Verdict::Failed && out["format"]["fabricated"][0]["source"] == "arXiv:9999.99999", "{out}");
        records.pop();
        records.push(rec("c4", "claim", "tk_root", "c4", 1, json!({}), json!({ "links": [{ "link": 0, "source": "arXiv:2312.00001", "status": "unavailable" }] })));
        assert_eq!(measure(&c, &calls, &records, "tk_root", &ids).0, Verdict::Unavailable);
        // Another ticket's claims are never this turn's.
        records.pop();
        records.push(rec("c5", "claim", "tk_other", "c5", 1, json!({}), json!({ "links": [{ "link": 0, "source": "arXiv:9", "status": "unresolved" }] })));
        assert_eq!(measure(&c, &calls, &records, "tk_root", &ids).0, Verdict::Passed);
    }

    #[test]
    fn a_critique_counter_searches_each_field_per_hypothesis_and_reviews_what_each_rests_on() {
        let mut records = survey_records("tk_root", 3);
        records.push(rec("h1", "hypothesis", "tk_h", "h1", 1, json!({ "question": "q0", "rationale": ["c1"], "mechanism": ["c1"] }), json!({})));
        records.push(rec("h2", "hypothesis", "tk_h", "h2", 1, json!({ "question": "q0", "rationale": ["c1"], "mechanism": ["c1"] }), json!({})));
        let c = check("critique", &["reinforcement learning"], json!({ "hypotheses": ["h1", "h2"] }));
        let crit = |id: &str, target: &str, reviews: Value| rec(id, "critique", "tk_c", id, 1, json!({ "target": target, "claimReviews": reviews }), json!({}));
        records.push(crit("k1", "h1", json!([{ "claim": "c1", "assessment": "supported" }])));
        records.push(crit("k2", "h2", json!([])));
        let (v, out) = measure(&c, &[search("reinforcement learning", 2)], &records, "tk_c", &ids);
        let detail = out["detail"].as_str().unwrap();
        assert!(v == Verdict::Failed && detail.contains("1 of 2 searches in the field “reinforcement learning”") && detail.contains("its critique k2's review of the claim c1"), "{detail}");
        records.pop();
        records.push(crit("k2", "h2", json!([{ "claim": "c1", "assessment": "overstated" }])));
        let (v, out) = measure(&c, &[search("reinforcement learning", 2), search("reinforcement learning", 0)], &records, "tk_c", &ids);
        assert_eq!(v, Verdict::Passed, "{out}");
    }

    #[test]
    fn hypotheses_say_how_each_differs_from_every_closest_work() {
        let mut records = survey_records("tk_root", 3);
        records.push(rec("n1", "novelty", "tk_n", "n1", 1, json!({ "target": "q0", "closestWorks": [{ "source": "arXiv:2312.00001" }, { "source": "arXiv:1810.00002" }] }), json!({})));
        let h = |id: &str, differs: Value| rec(id, "hypothesis", "tk_h", id, 1, json!({ "question": "q0", "differsFrom": differs }), json!({}));
        records.push(h("h1", json!([{ "source": "arXiv:2312.00001", "how": ["c1"] }])));
        let c = check("hypotheses", &["reinforcement learning"], json!({ "question": "q0", "novelty": "n1" }));
        let (v, out) = measure(&c, &[], &records, "tk_h", &ids);
        assert!(v == Verdict::Failed && out["format"]["owed"][0].as_str().unwrap().contains("how its hypothesis h1 differs from the closest work arXiv:1810.00002"), "{out}");
        assert!(out["effort"]["items"].as_array().unwrap().is_empty() && out["effort"]["met"] == true, "no literature floor at this stage: {out}");
        records.pop();
        records.push(h("h1", json!([{ "source": "arXiv:2312.00001", "how": ["c1"] }, { "source": "arXiv:1810.00002", "how": ["c1"] }])));
        assert_eq!(measure(&c, &[], &records, "tk_h", &ids).0, Verdict::Passed);
        // Four: more than a stage asks for.
        for i in 2..=4 {
            records.push(h(&format!("h{i}"), json!([{ "source": "arXiv:2312.00001", "how": ["c1"] }, { "source": "arXiv:1810.00002", "how": ["c1"] }])));
        }
        let (v, out) = measure(&c, &[], &records, "tk_h", &ids);
        assert!(v == Verdict::Failed && out["format"]["owed"][0].as_str().unwrap().contains("1 to 3 hypotheses for the chosen question (it wrote 4)"), "{out}");
    }

    /// R2.7: a design's requirements, owed under version 2's floors.
    fn design_case(edit: impl Fn(&mut Value, &mut Value)) -> (Verdict, Value) {
        let mut body = json!({
            "hypothesis": "h1",
            "arms": [{ "name": "base", "role": "baseline" }, { "name": "off", "role": "negative-control" }, { "name": "bonus", "role": "treatment" }],
            "metrics": [{ "name": "coverage" }],
            "alternatives": [{ "claim": "a1", "distinguishedBy": "off" }, { "claim": "k1", "distinguishedBy": "the analysis" }],
            "seeds": 5, "uncertainty": "bootstrap 95% confidence intervals",
            "analysis": { "test": "welch-t", "alpha": 0.05, "effectSize": { "value": 0.4, "grounds": ["a1"] }, "variance": { "value": 0.04, "grounds": ["a1"] } },
            "criteria": {
                "success": { "form": "comparative", "metric": "coverage", "arm": "bonus", "baseline": "base", "direction": "greater", "margin": 0.1, "seeds": 5, "test": "welch-t" },
                "failure": { "form": "comparative", "metric": "coverage", "arm": "bonus", "baseline": "base", "direction": "less", "margin": 0.0, "seeds": 5, "test": "welch-t" },
                "inconclusive": "neither holds",
            },
            "stopRule": "five seeds per arm", "requirements": { "software": ["Python"], "hardware": "this Mac" },
            "compute": { "where": "cpu", "hoursPerRun": 0.5, "gpu": null },
        });
        let mut figures = json!({ "compute": { "hoursPerRun": 0.5, "hoursInAll": 7.5 }, "gpu": null, "power": { "computed": true, "value": 0.7905 }, "label": "exploratory" });
        edit(&mut body, &mut figures);
        let records = vec![
            rec("a1", "claim", "tk_h", "a1", 1, json!({}), json!({})),
            rec("k1", "claim", "tk_k", "k1", 1, json!({}), json!({})),
            rec("h1", "hypothesis", "tk_h", "h1", 1, json!({ "alternatives": ["a1"] }), json!({})),
            rec("cr", "critique", "tk_k", "cr", 1, json!({ "target": "h1", "confounders": ["k1"] }), json!({})),
            rec("d1", "design", "tk_d", "d1", 1, body, json!({ "status": "checked", "figures": figures })),
        ];
        measure(&check("design", &[], json!({ "hypotheses": ["h1"] })), &[], &records, "tk_d", &ids)
    }

    #[test]
    fn a_design_owes_its_requirements_by_mros_figures() {
        let owes = |out: &Value, words: &str| out["format"]["owed"].as_array().unwrap().iter().any(|o| o.as_str().unwrap().contains(words));
        let (v, out) = design_case(|_, _| {});
        assert_eq!(v, Verdict::Passed, "an exploratory design passes: its label is shown, never failed: {out}");
        let (v, out) = design_case(|b, _| b["arms"].as_array_mut().unwrap().retain(|a| a["role"] != "negative-control"));
        assert!(v == Verdict::Failed && owes(&out, "a negative-control arm"), "{out}");
        let (_, out) = design_case(|b, _| b["analysis"]["effectSize"]["grounds"] = json!([]));
        assert!(owes(&out, "its effect size, grounded by claims"), "{out}");
        let (_, out) = design_case(|b, _| b["seeds"] = json!(3));
        assert!(owes(&out, "at least 5 seeds (it has 3)"), "{out}");
        let (_, out) = design_case(|b, _| b["criteria"]["success"] = json!("coverage goes up"));
        assert!(owes(&out, "its success criterion, pre-registered as a prediction"), "{out}");
        let (_, out) = design_case(|b, _| b["criteria"]["failure"]["arm"] = json!("missing-arm"));
        assert!(owes(&out, "its failure criterion's arm missing-arm among its arms"), "{out}");
        // The critique's confounder unmapped; one mapped to nothing it has.
        let (_, out) = design_case(|b, _| b["alternatives"].as_array_mut().unwrap().retain(|a| a["claim"] != "k1"));
        assert!(owes(&out, "the alternative or confounder k1"), "{out}");
        let (_, out) = design_case(|b, _| b["alternatives"][0]["distinguishedBy"] = json!("good luck"));
        assert!(owes(&out, "a1's `distinguishedBy` naming one of its arms, or its analysis"), "{out}");
        // Named whole: a one-letter arm inside other words, or "analysis" inside a phrase, names nothing.
        let (_, out) = design_case(|b, _| {
            b["arms"][1]["name"] = json!("a");
            b["alternatives"][0]["distinguishedBy"] = json!("a careful look");
            b["alternatives"][1]["distinguishedBy"] = json!("no analysis needed");
        });
        assert!(owes(&out, "a1's `distinguishedBy`") && owes(&out, "k1's `distinguishedBy`"), "{out}");
        let (v, out) = design_case(|b, _| {
            b["arms"][1]["name"] = json!("a");
            b["alternatives"][0]["distinguishedBy"] = json!("The A arm");
            b["alternatives"][1]["distinguishedBy"] = json!("analysis");
        });
        assert_eq!(v, Verdict::Passed, "{out}");
        // Over the envelope, by MROS's figures.
        let (_, out) = design_case(|_, f| f["compute"]["hoursInAll"] = json!(30.0));
        assert!(owes(&out, "within the envelope's 24 h in all (MROS computes 30 h"), "{out}");
        let (_, out) = design_case(|_, f| f["compute"]["hoursPerRun"] = json!(3.0));
        assert!(owes(&out, "within the envelope's 2 h a run"), "{out}");
        // A GPU arm MROS couldn't price.
        let (_, out) = design_case(|b, f| {
            b["compute"]["gpu"] = json!({ "type": "TPU9000", "reason": ["a1"] });
            f["gpu"] = json!({ "error": "modal.gpu \"TPU9000\" is not one of …" });
        });
        assert!(owes(&out, "a GPU MROS can price from Modal's rates"), "{out}");
        // A plan that pinned version 1 owes none of it.
        let mut c = check("design", &[], json!({ "hypotheses": ["h1"] }));
        c["floors"]["version"] = json!(1);
        let (_, mut records) = (0, vec![rec("h1", "hypothesis", "tk_h", "h1", 1, json!({}), json!({}))]);
        records.push(rec("d1", "design", "tk_d", "d1", 1, json!({ "hypothesis": "h1", "arms": [] }), json!({})));
        assert_eq!(measure(&c, &[], &records, "tk_d", &ids).0, Verdict::Passed);
    }

    #[test]
    fn a_literature_call_is_read_from_its_observation() {
        let answer = |sha: &str| -> Vec<u8> {
            match sha {
                "s1" => serde_json::to_vec(&json!({ "results": [{ "id": "arXiv:1" }, { "id": "arXiv:2" }] })).unwrap(),
                "s2" => b"Untrusted text from arXiv full text of arXiv:2312.00001".to_vec(),
                "limit" => b"its mandate's limit of 20 literature queries was reached".to_vec(),
                "not-allowed" => b"alphaXiv (api.alphaxiv.org) isn't one of the literature services its mandate allows".to_vec(),
                _ => b"Full text unavailable; its abstract:".to_vec(),
            }
        };
        let o = |path: &str, status: u16, sha: &str| json!({ "path": path, "status": status, "answerSha256": sha });
        let s = call_of(&o("/agent/v1/literature/discover?q=count+bonus&field=Robotics&venue=CoRL&strategy=openalex", 200, "s1"), None, &answer).unwrap();
        assert!(s.what == "search" && s.hits == 2 && s.in_field(" robotics ") && s.venue.as_deref() == Some("CoRL"), "{s:?}");
        let failed = call_of(&o("/agent/v1/literature/discover?q=x&field=Robotics&strategy=openalex", 502, "s1"), None, &answer).unwrap();
        assert!(!failed.answered && failed.attempted && failed.hits == 0, "a failed service is never the agent's: {failed:?}");
        let limited = call_of(&o("/agent/v1/literature/discover?q=x&field=Robotics&strategy=openalex", 400, "limit"), None, &answer).unwrap();
        assert!(!limited.answered && limited.attempted, "refused at the mandate's limit: {limited:?}");
        let misused = call_of(&o("/agent/v1/literature/discover?q=x&field=Robotics&strategy=keyword", 400, "not-allowed"), None, &answer).unwrap();
        assert!(!misused.attempted, "refused for a service its mandate doesn't allow: {misused:?}");
        let full = call_of(&o("/agent/v1/literature/paper?id=arXiv:2312.00001&full=1", 200, "s2"), None, &answer).unwrap();
        assert!(full.got_full && full.paper.as_deref() == Some("arxiv:2312.00001"), "{full:?}");
        let fallback = call_of(&o("/agent/v1/literature/paper?id=arXiv:2312.00001&full=1", 200, "s3"), None, &answer).unwrap();
        assert!(fallback.full && !fallback.got_full, "an abstract in its place is never a full read");
        let g = call_of(&o("/agent/v1/literature/graph?id=arXiv:2312.00001&kind=cited-by", 200, "s4"), None, &answer).unwrap();
        assert!(g.what == "chase" && g.chase.as_deref() == Some("cited-by"));
        assert!(call_of(&o("/agent/v1/research/records", 200, "s1"), None, &answer).is_none());
    }
}

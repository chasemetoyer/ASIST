//! I1.2c: Research Memory (D8, your definition): a cross-objective evidence ledger, searchable and
//! retrievable (`docs/I1-PLAN.md` § I1.2c). Each record comes with its facts, the records it cites
//! and the records citing it (within its objective: citations never cross objectives), and its
//! phase where a signed record gives one. It reads what the research view reads, for every
//! objective, each row checked against its signature; it writes nothing.
use crate::judge::{Judgment, Standing};
use crate::research::Record;
use crate::server::Shared;
use anyhow::{Context, Result};
use rusqlite::Connection;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

/// What a search of the memory is narrowed to.
#[derive(Debug, Default, Clone)]
pub struct Query {
    pub kind: Option<String>,
    /// A fact's standing: `settled`, `open`, `contested`, `superseded`, `changed-outside-mros`.
    pub standing: Option<String>,
    /// A paper, as its evidence or a source record names it (ignoring case).
    pub source: Option<String>,
    pub project: Option<String>,
    pub objective: Option<String>,
    pub phase: Option<String>,
    pub text: Option<String>,
    /// One record, by its id (I1.9: an inspector opening a citation that isn't on its page).
    pub id: Option<String>,
    pub cursor: Option<String>,
    pub limit: usize,
}

/// The objectives a search reads: their root, title and project.
pub struct Scope {
    pub roots: Vec<(String, String, Option<String>)>,
}

/// Every objective with research records, narrowed by `q`'s objective and project.
pub fn all_objectives(c: &Connection, q: &Query) -> Result<Scope> {
    let mut st = c.prepare(
        "SELECT t.id, t.title, t.project_id FROM tickets t WHERE t.parent_id IS NULL AND EXISTS (SELECT 1 FROM research_records r WHERE r.root_id = t.id) \
         AND (?1 IS NULL OR t.id = ?1) AND (?2 IS NULL OR t.project_id = ?2) ORDER BY t.created_at DESC, t.rowid DESC",
    )?;
    let roots = st
        .query_map(rusqlite::params![q.objective, q.project], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, Option<String>>(2)?)))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(Scope { roots })
}

/// I1.11 (I1-R1): the facts Research Memory gives each record of `ids`, read from its cache for
/// the objectives `roots`, so a record shown elsewhere carries the same facts.
pub(crate) fn facts_of(state: &Shared, c: &Connection, roots: &BTreeSet<String>, ids: &BTreeSet<String>) -> Result<BTreeMap<String, Value>> {
    let mut out = BTreeMap::new();
    if ids.is_empty() {
        return Ok(out);
    }
    let scope = all_objectives(c, &Query::default())?;
    let calibrations = crate::facts::verified_calibrations(state, c);
    let keys = keys(c)?;
    for (root, title, project) in scope.roots.iter().filter(|(r, _, _)| roots.contains(r)) {
        for e in cached_entries(state, c, &keys, root, title, project.as_deref(), &calibrations)?.iter() {
            if let Some(id) = e["id"].as_str().filter(|id| ids.contains(*id)) {
                out.insert(id.to_string(), e["facts"].clone());
            }
        }
    }
    Ok(out)
}

/// A record's phase, only from a signed record that states one (a result's or a pilot's).
pub fn phase_of(r: &Record) -> Option<&str> {
    r.body["phase"].as_str().filter(|_| r.author == "mros")
}

/// The papers a record names: its evidence's sources, or a source record's paper.
fn papers_of(r: &Record) -> Vec<String> {
    let mut out: Vec<String> = r.body["evidence"].as_array().into_iter().flatten().filter_map(|e| e["source"].as_str().map(String::from)).collect();
    if r.kind == "source" {
        out.extend(r.body["ids"].as_array().into_iter().flatten().filter_map(|p| p.as_str().map(String::from)));
    }
    out
}

/// One judgment as a fact: a model's judgment, its verdict's label only (never the judge's
/// reason), calibrated only when its judge's calibration record verifies.
fn judgment_entry(j: &Judgment, ok: bool, calibrations: &BTreeMap<String, Option<f64>>) -> Value {
    let calibration = j.judge["calibration"].as_str().filter(|c| ok && calibrations.contains_key(*c));
    json!({
        "method": "model-judgment", "aspect": j.aspect, "item": j.item, "outcome": j.outcome, "result": j.verdict["verdict"],
        "calibrated": calibration.is_some(), "accuracy": calibration.and_then(|c| calibrations.get(c).copied().flatten()),
        "verified": ok, "by": "MROS's claim judge: a model's judgment, not MROS's verification",
    })
}

/// A record's facts (`docs/I1-PLAN.md` § I1.2c).
fn record_facts(r: &Record, ok: bool, newest: bool, standing: Option<&(Standing, String)>, contested: bool, verification: Vec<Value>) -> Value {
    let origin = if r.author == "mros" { "mros" } else { "agent" };
    let s = if !ok {
        "changed-outside-mros"
    } else if !newest {
        "superseded"
    } else if contested {
        "contested"
    } else if standing.is_some_and(|(s, _)| *s == Standing::RequiresReview) {
        "open"
    } else {
        "settled"
    };
    crate::facts::of_statement(origin, s, verification)
}

/// One objective's records as memory entries, each with its facts, citations and phase.
fn entries_of(state: &Shared, c: &Connection, root: &str, title: &str, project: Option<&str>, calibrations: &BTreeMap<String, Option<f64>>) -> Result<Vec<Value>> {
    let all = crate::research::of_root(state, c, root)?;
    let judgments = crate::judge::of_root(state, c, root)?;
    let (disagreements, reviews) = crate::judge::disagreements_and_reviews(state, c, root)?;
    entries_from(root, title, project, &all, &judgments, &disagreements, &reviews, calibrations)
}

/// I1.3a: each objective's entries, kept while nothing they rest on has changed. MROS only ever
/// appends these rows, so their counts and newest rows say when MROS added one; the database's
/// `data_version` moves on any other connection's write, so a row changed outside MROS empties
/// the cache. Reading every record's facts for each search otherwise scales with the store.
type Cached = std::collections::HashMap<String, (Vec<i64>, std::sync::Arc<Vec<Value>>)>;
static CACHE: std::sync::OnceLock<std::sync::Mutex<Cached>> = std::sync::OnceLock::new();

/// What each objective's entries rest on: per table, its rows' count and newest row; then the
/// calibrations' and the database's data version.
fn keys(c: &Connection) -> Result<BTreeMap<String, Vec<i64>>> {
    let mut out: BTreeMap<String, Vec<i64>> = BTreeMap::new();
    let shared: Vec<i64> = vec![
        c.query_row("PRAGMA data_version", [], |r| r.get(0))?,
        c.query_row("SELECT COUNT(*) FROM judge_calibrations", [], |r| r.get(0))?,
        c.query_row("SELECT COALESCE(MAX(rowid), 0) FROM judge_calibrations", [], |r| r.get(0))?,
    ];
    for (i, table) in ["research_records", "research_judgments", "research_disagreements", "research_reviews"].iter().enumerate() {
        let mut st = c.prepare(&format!("SELECT root_id, COUNT(*), MAX(rowid) FROM {table} GROUP BY root_id"))?;
        for row in st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?, r.get::<_, i64>(2)?)))? {
            let (root, n, max) = row?;
            let k = out.entry(root).or_insert_with(|| vec![0; 8]);
            k[2 * i] = n;
            k[2 * i + 1] = max;
        }
    }
    for k in out.values_mut() {
        k.extend(&shared);
    }
    Ok(out)
}

/// [`entries_of`], from the cache while its key holds.
fn cached_entries(state: &Shared, c: &Connection, keys: &BTreeMap<String, Vec<i64>>, root: &str, title: &str, project: Option<&str>, calibrations: &BTreeMap<String, Option<f64>>) -> Result<std::sync::Arc<Vec<Value>>> {
    let Some(key) = keys.get(root) else { return Ok(std::sync::Arc::new(vec![])) };
    let cache = CACHE.get_or_init(Default::default);
    if let Some((k, entries)) = cache.lock().unwrap_or_else(|p| p.into_inner()).get(root) {
        if k == key {
            return Ok(entries.clone());
        }
    }
    let entries = std::sync::Arc::new(entries_of(state, c, root, title, project, calibrations)?);
    cache.lock().unwrap_or_else(|p| p.into_inner()).insert(root.to_string(), (key.clone(), entries.clone()));
    Ok(entries)
}

/// Fills the cache once (at start, so your first search finds it warm).
pub fn warm(state: &Shared) {
    let _ = view(state, &Query { limit: 1, ..Default::default() }, false);
}

/// The entries of one objective's records, from what is given (I1.2d: a replay's, as its objective
/// had them when the turn started, and the rollout's own).
#[allow(clippy::too_many_arguments)]
fn entries_from(
    root: &str, title: &str, project: Option<&str>, all: &[(Record, bool)], judgments: &[(Judgment, bool)], disagreements: &[(crate::judge::Disagreement, bool)], reviews: &[(crate::judge::Review, bool)],
    calibrations: &BTreeMap<String, Option<f64>>,
) -> Result<Vec<Value>> {
    let all = all.to_vec();
    let standings = crate::research::standings(&all, judgments, disagreements, reviews);
    let trusted: Vec<Record> = all.iter().filter(|(_, ok)| *ok).map(|(r, _)| r.clone()).collect();
    let critic = crate::judge::critic_assessments(&trusted);
    let newest_version: BTreeMap<&str, i64> = all.iter().fold(BTreeMap::new(), |mut m, (r, _)| {
        let v = m.entry(r.lineage.as_str()).or_insert(r.version);
        *v = (*v).max(r.version);
        m
    });
    let ids: BTreeSet<&str> = all.iter().map(|(r, _)| r.id.as_str()).collect();
    let mut cited_by: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut cites: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    for (r, _) in &all {
        let mine: Vec<String> = crate::research::cited(&r.body).into_iter().filter(|x| ids.contains(x.as_str()) && x != &r.id).collect();
        for x in &mine {
            cited_by.entry(x.clone()).or_default().push(r.id.clone());
        }
        cites.insert(r.id.as_str(), mine);
    }
    let mut out = vec![];
    for (r, ok) in &all {
        let newest = newest_version.get(r.lineage.as_str()).is_none_or(|v| *v == r.version);
        let mut verification = vec![];
        let check = "level 1: its evidence against MROS's stored text, runs and records";
        if !ok {
            verification.push(json!({ "method": "mros-check", "check": check, "result": "changed outside MROS: it can't be vouched for", "passed": false }));
        } else if r.verification["level"] == 1 {
            let status = r.verification["status"].as_str().unwrap_or_default();
            verification.push(json!({ "method": "mros-check", "check": check, "result": status, "passed": status == "verified" }));
        }
        verification.extend(judgments.iter().filter(|(j, _)| j.record_id == r.id).map(|(j, ok)| judgment_entry(j, *ok, calibrations)));
        verification.extend(reviews.iter().filter(|(rv, _)| rv.claim_id == r.id).map(|(rv, ok)| json!({ "method": "your-review", "result": rv.verdict, "at": rv.at, "verified": ok })));
        if let Some((record, assessment, _)) = critic.get(&r.id) {
            verification.push(json!({ "method": "agent-review", "result": assessment, "record": record, "by": "the Research Critic: an agent's review" }));
        }
        let contested = disagreements.iter().any(|(d, dok)| {
            *dok && d.claim_id == r.id && !reviews.iter().any(|(rv, rok)| *rok && rv.claim_id == r.id && rv.at >= d.at) && newest
        });
        let standing = standings.get(r.id.as_str());
        let mut v = serde_json::to_value(r)?;
        v["verified"] = json!(ok);
        v["newest"] = json!(newest);
        v["standing"] = standing.map(|(s, why)| json!({ "standing": s, "why": why })).unwrap_or(Value::Null);
        v["phase"] = json!(phase_of(r));
        v["papers"] = json!(papers_of(r));
        v["cites"] = json!(cites.get(r.id.as_str()).cloned().unwrap_or_default());
        v["citedBy"] = json!(cited_by.get(&r.id).cloned().unwrap_or_default());
        v["objective"] = json!({ "id": root, "title": title, "projectId": project });
        v["facts"] = record_facts(r, *ok, newest, standing, contested, verification);
        out.push(v);
    }
    Ok(out)
}

/// Whether an entry passes `q`'s record filters (its scope's are applied before).
fn matches(e: &Value, q: &Query) -> bool {
    let lower = |s: &str| s.to_lowercase();
    q.kind.as_ref().is_none_or(|k| e["kind"] == k.as_str())
        && q.id.as_ref().is_none_or(|i| e["id"] == i.as_str())
        && q.standing.as_ref().is_none_or(|s| e["facts"]["standing"] == s.as_str())
        && q.phase.as_ref().is_none_or(|p| e["phase"] == p.as_str())
        && q.source.as_ref().is_none_or(|s| e["papers"].as_array().into_iter().flatten().filter_map(Value::as_str).any(|p| lower(p).contains(&lower(s))))
        && q.text.as_ref().filter(|t| !t.is_empty()).is_none_or(|t| lower(&e["body"].to_string()).contains(&lower(t)))
}

/// A search of `scope`: matching entries, newest first, a page at a time (a keyset on when it was
/// written and its id), with counts over every match.
pub fn search(state: &Shared, c: &Connection, scope: &Scope, q: &Query) -> Result<Value> {
    let calibrations = crate::facts::verified_calibrations(state, c);
    let keys = keys(c)?;
    let mut all = vec![];
    for (root, title, project) in &scope.roots {
        all.extend(cached_entries(state, c, &keys, root, title, project.as_deref(), &calibrations)?.iter().cloned());
    }
    page_of(all, q)
}

/// A page of `entries` matching `q`: newest first, a keyset on when each was written and its id,
/// with counts over every match.
fn page_of(entries: Vec<Value>, q: &Query) -> Result<Value> {
    let mut all: Vec<Value> = entries.into_iter().filter(|e| matches(e, q)).collect();
    all.sort_by(|a, b| b["createdAt"].as_i64().cmp(&a["createdAt"].as_i64()).then_with(|| b["id"].as_str().cmp(&a["id"].as_str())));
    let mut counts = json!({ "kind": {}, "standing": {}, "phase": {} });
    for e in &all {
        for (k, v) in [("kind", e["kind"].as_str().unwrap_or("?")), ("standing", e["facts"]["standing"].as_str().unwrap_or("?")), ("phase", e["phase"].as_str().unwrap_or("no phase recorded"))] {
            let n = counts[k][v].as_i64().unwrap_or(0);
            counts[k][v] = json!(n + 1);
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
    let page: Vec<Value> = all
        .iter()
        .filter(|e| after.as_ref().is_none_or(|(at, id)| {
            let (eat, eid) = (e["createdAt"].as_i64().unwrap_or(0), e["id"].as_str().unwrap_or_default());
            eat < *at || (eat == *at && eid < id.as_str())
        }))
        .take(limit)
        .cloned()
        .collect();
    let next = (page.len() == limit).then(|| page.last().map(|e| format!("{}:{}", e["createdAt"], e["id"].as_str().unwrap_or_default()))).flatten();
    Ok(json!({ "records": page, "next": next, "count": all.len(), "counts": counts }))
}

/// Stored full texts' metadata: never a text, beyond a passage.
pub fn texts(state: &Shared, c: &Connection) -> Result<Vec<Value>> {
    let mut st = c.prepare("SELECT paper FROM literature_texts ORDER BY fetched_at DESC")?;
    let papers = st.query_map([], |r| r.get::<_, String>(0))?.collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(papers
        .into_iter()
        .map(|p| match crate::fulltext::record_in(state, c, &p) {
            Ok(Some(r)) => json!({ "paper": r.paper, "source": r.source, "title": r.title, "sections": r.sections, "chars": r.chars, "cut": r.cut, "fetchedAt": r.fetched_at, "verified": true }),
            _ => json!({ "paper": p, "verified": false, "note": "its record was changed outside MROS" }),
        })
        .collect())
}

/// The memory for your window: every objective, narrowed by `q`.
pub fn view(state: &Shared, q: &Query, with_texts: bool) -> Result<Value> {
    state.store.read(|c| {
        let scope = all_objectives(c, q)?;
        let mut out = search(state, c, &scope, q)?;
        if with_texts {
            out["texts"] = json!(texts(state, c)?);
        }
        Ok(out)
    })
}

/// A claim link's frozen passage: the window the judge's own function cuts around its quote, from
/// the passage MROS kept when it checked the quote. Only a passage a record names.
pub fn link_passage(state: &Shared, record_id: &str, link: u64) -> Result<Value> {
    let (r, ok, judgments) = state.store.read(|c| {
        let root: String = c.query_row("SELECT root_id FROM research_records WHERE id = ?1", [record_id], |r| r.get(0)).map_err(|_| anyhow::anyhow!("there is no record {record_id}"))?;
        let all = crate::research::of_root(state, c, &root)?;
        let (r, ok) = all.into_iter().find(|(r, _)| r.id == record_id).context("the record vanished")?;
        let calibrations = crate::facts::verified_calibrations(state, c);
        let item = format!("link:{link}");
        let judgments: Vec<Value> = crate::judge::of_root(state, c, &root)?.iter().filter(|(j, _)| j.record_id == record_id && j.item == item).map(|(j, ok)| judgment_entry(j, *ok, &calibrations)).collect();
        Ok((r, ok, judgments))
    })?;
    anyhow::ensure!(ok, "record {record_id} was changed outside MROS: its passage can't be vouched for");
    let l = r.verification["links"].as_array().into_iter().flatten().find(|l| l["link"] == link).with_context(|| format!("record {record_id} has no link {link}"))?;
    let sha = l["found"]["passageSha256"].as_str().with_context(|| format!("link {link} of {record_id} holds no passage MROS kept: {}", l["why"].as_str().unwrap_or("its quote wasn't found")))?;
    let quote = r.body["evidence"][link as usize]["quote"].as_str().unwrap_or_default();
    let raw = String::from_utf8_lossy(&crate::snapshots::blobs().get(sha)?).into_owned();
    let (text, window) = crate::judge::window(&raw, quote, sha);
    Ok(json!({ "record": record_id, "link": link, "source": l["source"], "where": l["where"], "in": l["found"]["in"], "quote": quote, "text": text, "window": window, "judgments": judgments }))
}

/// A window of a stored full text around a quote: in `section` if given, else the first section
/// where it is found.
pub fn text_passage(state: &Shared, paper: &str, quote: &str, section: Option<usize>) -> Result<Value> {
    let (r, parsed) = crate::fulltext::stored(state, paper)?.with_context(|| format!("MROS holds no full text of {paper}"))?;
    let sections: Vec<usize> = match section {
        Some(n) if n < parsed.sections.len() => vec![n],
        Some(n) => anyhow::bail!("{paper}'s stored text has {} sections, not {}", parsed.sections.len(), n + 1),
        None => (0..parsed.sections.len()).collect(),
    };
    for n in sections {
        let s = &parsed.sections[n];
        let (text, window) = crate::judge::window(&s.text, quote, &r.text_sha256);
        if window["located"] == true || section.is_some() {
            return Ok(json!({ "paper": paper, "title": r.title, "section": n, "sectionTitle": s.title, "quote": quote, "located": window["located"], "text": text, "window": window }));
        }
    }
    Ok(json!({ "paper": paper, "title": r.title, "quote": quote, "located": false, "why": "these words appear nowhere in its stored text" }))
}

// ---------- I1.2d: the agents' route (read-only, scoped)

/// What an agent's search asks, as `orx memory search|show` sends it.
#[derive(Debug, Default, serde::Deserialize)]
pub struct AgentOpts {
    pub q: Option<String>,
    pub kind: Option<String>,
    pub source: Option<String>,
    pub standing: Option<String>,
    pub phase: Option<String>,
    pub objective: Option<String>,
    pub id: Option<String>,
    pub cursor: Option<String>,
    pub limit: Option<usize>,
}

/// Why an agent's search is refused: its status and MROS's words.
pub struct Refusal(pub u16, pub String);

/// The objectives a turn may read: its own, and its root's project's (each root verifying).
/// Another only by your grant on its mandate: none exists yet, so none is read.
pub fn agent_scope(state: &Shared, c: &Connection, g: &crate::agent_api::Grant) -> Result<Scope> {
    let (_, t, _) = crate::engine::agent::scope(state, c, g)?;
    let root = crate::engine::verified_ticket(state, c, &t.root_id)?;
    let mut roots = vec![(root.id.clone(), root.title.clone(), root.project_id.clone())];
    if let Some(project) = root.project_id.as_deref() {
        let mut st = c.prepare("SELECT id FROM tickets WHERE parent_id IS NULL AND project_id = ?1 AND id != ?2 AND EXISTS (SELECT 1 FROM research_records r WHERE r.root_id = tickets.id) ORDER BY created_at DESC, rowid DESC")?;
        let others = st.query_map(rusqlite::params![project, root.id], |r| r.get::<_, String>(0))?.collect::<rusqlite::Result<Vec<_>>>()?;
        for id in others {
            if let Ok(o) = crate::engine::verified_ticket(state, c, &id) {
                if o.project_id.as_deref() == Some(project) {
                    roots.push((o.id, o.title, o.project_id));
                }
            }
        }
    }
    Ok(Scope { roots })
}

/// MROS's category for a record, in the words an agent reads.
fn category(e: &Value) -> &'static str {
    match (e["facts"]["standing"].as_str(), e["standing"]["standing"].as_str()) {
        (Some("changed-outside-mros"), _) => "changed outside MROS",
        (Some("superseded"), _) => "superseded",
        (_, Some("overstated" | "does-not-support" | "contradicts")) => "held",
        (_, Some("unsupported")) => "unsupported",
        (Some("open" | "contested"), _) => "open",
        _ => "settled",
    }
}

/// An entry as an agent reads it: its record, MROS's category for it, and its facts; never a
/// signature, a passage's hash, or the judge's reasons (its judgments carry their label only).
fn for_agent(e: &Value) -> Value {
    json!({
        "id": e["id"], "kind": e["kind"], "version": e["version"], "lineage": e["lineage"], "newest": e["newest"],
        "objective": { "id": e["objective"]["id"], "title": e["objective"]["title"] }, "createdAt": e["createdAt"],
        "body": e["body"], "category": category(e), "why": e["standing"]["why"], "phase": e["phase"],
        "cites": e["cites"], "citedBy": e["citedBy"], "papers": e["papers"],
        "facts": { "origin": e["facts"]["origin"], "standing": e["facts"]["standing"], "filters": e["facts"]["filters"], "verification": e["facts"]["verification"] },
    })
}

/// An agent's search of the entries in its scope (`roots`): refused, saying why, for an objective
/// or record outside it. `exists_elsewhere` says whether a record id is one MROS holds at all.
pub fn agent_answer(entries: Vec<Value>, roots: &[(String, String, Option<String>)], o: &AgentOpts, exists_elsewhere: &dyn Fn(&str) -> bool) -> std::result::Result<Value, Refusal> {
    let outside = "outside this turn's scope: its own objective and its project's other objectives; another needs your grant on its mandate";
    if let Some(obj) = o.objective.as_deref() {
        if !roots.iter().any(|(r, _, _)| r == obj) {
            return Err(Refusal(403, format!("objective {} is {outside}", crate::harness_registry::shown(obj))));
        }
    }
    let scope = json!(roots.iter().map(|(id, title, _)| json!({ "id": id, "title": title })).collect::<Vec<_>>());
    let note = "Read-only. Cite a paper and its passage, never another objective's record: each objective's chain is its own.";
    if let Some(id) = o.id.as_deref() {
        let kept: Vec<Value> = entries.iter().filter(|e| e["id"] == id || e["lineage"] == id).map(for_agent).collect();
        if kept.is_empty() {
            return Err(if exists_elsewhere(id) {
                Refusal(403, format!("record {} belongs to an objective {outside}", crate::harness_registry::shown(id)))
            } else {
                Refusal(404, format!("there is no research record {}", crate::harness_registry::shown(id)))
            });
        }
        return Ok(json!({ "records": kept, "scope": scope, "note": note }));
    }
    let q = Query { kind: o.kind.clone(), standing: o.standing.clone(), source: o.source.clone(), objective: o.objective.clone(), phase: o.phase.clone(), text: o.q.clone(), cursor: o.cursor.clone(), limit: o.limit.unwrap_or(50), ..Default::default() };
    let entries: Vec<Value> = entries.into_iter().filter(|e| q.objective.as_ref().is_none_or(|obj| e["objective"]["id"] == obj.as_str())).collect();
    let mut page = page_of(entries, &q).map_err(|e| Refusal(400, format!("{e:#}")))?;
    page["records"] = json!(page["records"].as_array().into_iter().flatten().map(for_agent).collect::<Vec<_>>());
    page["scope"] = scope;
    page["note"] = json!(note);
    Ok(page)
}

/// The agents' route in production: the turn's scope, from signed rows.
pub fn agent_search(state: &Shared, g: &crate::agent_api::Grant, o: &AgentOpts) -> Result<std::result::Result<Value, Refusal>> {
    state.store.read(|c| {
        let scope = agent_scope(state, c, g)?;
        let calibrations = crate::facts::verified_calibrations(state, c);
        let keys = keys(c)?;
        let mut entries = vec![];
        for (root, title, project) in &scope.roots {
            entries.extend(cached_entries(state, c, &keys, root, title, project.as_deref(), &calibrations)?.iter().cloned());
        }
        let exists = |id: &str| c.query_row("SELECT COUNT(*) FROM research_records WHERE id = ?1 OR lineage = ?1", [id], |r| r.get::<_, i64>(0)).unwrap_or(0) > 0;
        Ok(agent_answer(entries, &scope.roots, o, &exists))
    })
}

/// The agents' route in an evaluation's replay: the replayed objective's records as of the turn's
/// start, and the rollout's own; that objective only.
#[allow(clippy::too_many_arguments)]
pub fn replay_search(state: &Shared, root: &str, all: &[(Record, bool)], judgments: &[(Judgment, bool)], disagreements: &[(crate::judge::Disagreement, bool)], reviews: &[(crate::judge::Review, bool)], o: &AgentOpts) -> Result<std::result::Result<Value, Refusal>> {
    state.store.read(|c| {
        let calibrations = crate::facts::verified_calibrations(state, c);
        let title: String = c.query_row("SELECT title FROM tickets WHERE id = ?1", [root], |r| r.get(0)).unwrap_or_default();
        let roots = vec![(root.to_string(), title.clone(), None)];
        let entries = entries_from(root, &title, None, all, judgments, disagreements, reviews, &calibrations)?;
        let exists = |id: &str| c.query_row("SELECT COUNT(*) FROM research_records WHERE id = ?1 OR lineage = ?1", [id], |r| r.get::<_, i64>(0)).unwrap_or(0) > 0;
        Ok(agent_answer(entries, &roots, o, &exists))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A phase comes only from MROS's own signed records, never from an agent's words.
    #[test]
    fn a_phase_is_taken_only_from_mros_own_record() {
        let record = |author: &str| Record {
            id: "rr_1".into(), root_id: "tk_1".into(), kind: "result".into(), version: 1, lineage: "rr_1".into(), replaces: None,
            body: json!({ "phase": "confirmatory", "evidence": [ { "source": "arXiv:1" } ] }), verification: json!({}), author: author.into(),
            ticket_id: None, profile_id: None, harness_version_id: None, model: None, created_at: 0,
        };
        assert_eq!(phase_of(&record("mros")), Some("confirmatory"));
        assert_eq!(phase_of(&record("as_1")), None, "an agent's record states no phase MROS vouches for");
        assert_eq!(papers_of(&record("as_1")), vec!["arXiv:1".to_string()]);
    }

    /// An agent reads MROS's category for each record, from its facts and its standing.
    #[test]
    fn an_agents_category_follows_the_facts() {
        let e = |facts: &str, standing: &str| json!({ "facts": { "standing": facts }, "standing": { "standing": standing } });
        let cases = [
            (e("changed-outside-mros", "supports"), "changed outside MROS"),
            (e("superseded", "overstated"), "superseded"),
            (e("settled", "overstated"), "held"),
            (e("settled", "does-not-support"), "held"),
            (e("settled", "contradicts"), "held"),
            (e("settled", "unsupported"), "unsupported"),
            (e("open", "requires-review"), "open"),
            (e("contested", "requires-review"), "open"),
            (e("settled", "supports"), "settled"),
        ];
        for (entry, want) in cases {
            assert_eq!(category(&entry), want, "{entry}");
        }
    }
}

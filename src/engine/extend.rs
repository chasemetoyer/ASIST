//! R2.10: a running objective's mandate extended, at your approval: more literature services, or
//! a higher literature query limit. Nothing else.
//!
//! A mandate is signed as you approved it and never rewritten. An extension is an append-only,
//! signed record under an approval card of its own, which states what it adds and what stays as
//! approved. MROS folds a mandate's extensions in where it reads the mandate
//! (`verified_mandate`), after checking the mandate's signature and each extension's, so the
//! query gate, the query limit and an agent's own list of its services all see one mandate. An
//! extension changed outside MROS stops the mandate: what you approved can't be told.
//!
//! What an extension may do is narrow: add literature services (a `literature:` effect, of a
//! service MROS knows and hasn't turned off) and raise the literature query limit, within what any
//! mandate may have. It never touches money, time, runs, experiments, the team, the runtime or
//! the model, and it never adds another kind of effect.

use super::db::{self, Mandate};
use crate::server::Shared;
use crate::store::{insert_event, new_id, now_ms, Approval, EventIds};
use anyhow::{bail, Context, Result};
use rusqlite::Connection;
use serde_json::{json, Value};

pub const KIND: &str = "mandate-extension";

/// The most literature queries any mandate may allow (`Limits::check`).
const MOST_QUERIES: u64 = 1_000;

/// OpenAlex's published prices (checked 2026-11-06, help.openalex.org/access/example-costs): its
/// dearest call MROS sends, a search, per query.
const OPENALEX_SEARCH_USD: f64 = 0.001;

fn payload(id: &str, mandate: &str, root: &str, body: &Value, approval: &str, at: i64) -> String {
    format!("mandate-extension/1|{id}|{mandate}|{root}|{}|{approval}|{at}", super::h(body))
}

/// One extension of a mandate, as stored.
#[derive(Debug, Clone)]
pub struct Extension {
    pub id: String,
    pub mandate_id: String,
    pub root_id: String,
    pub body: Value,
    pub approval_id: String,
    pub at: i64,
    pub signature: String,
}

/// A mandate's extensions, oldest first, each with whether it verifies.
pub fn of(state: &Shared, conn: &Connection, mandate_id: &str) -> Result<Vec<(Extension, bool)>> {
    let mut st = conn.prepare("SELECT id, mandate_id, root_id, body, approval_id, at, signature FROM mandate_extensions WHERE mandate_id = ?1 ORDER BY at, id")?;
    let rows = st
        .query_map([mandate_id], |r| {
            let body: String = r.get(3)?;
            Ok(Extension { id: r.get(0)?, mandate_id: r.get(1)?, root_id: r.get(2)?, body: serde_json::from_str(&body).unwrap_or(Value::Null), approval_id: r.get(4)?, at: r.get(5)?, signature: r.get(6)? })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows
        .into_iter()
        .map(|e| {
            let ok = crate::integrity::verify(&state.secrets, &payload(&e.id, &e.mandate_id, &e.root_id, &e.body, &e.approval_id, e.at), Some(&e.signature));
            (e, ok)
        })
        .collect())
}

/// A literature service's effect, of a service MROS knows.
fn literature_effect(effect: &str) -> bool {
    effect.strip_prefix("literature:").and_then(crate::literature::service).is_some()
}

/// A mandate with the extensions you approved folded in: their literature services added, and
/// its literature query limit raised. Errs when one was changed outside MROS, or asks for more
/// than an extension may.
pub fn fold(state: &Shared, conn: &Connection, mut m: Mandate) -> Result<Mandate> {
    let list = of(state, conn, &m.id)?;
    if let Some((e, _)) = list.iter().find(|(_, ok)| !ok) {
        bail!("extension {} of mandate {} was changed outside MROS, so what you approved can't be told", e.id, m.id);
    }
    for (e, _) in &list {
        add(&mut m.body, &e.body)?;
    }
    Ok(m)
}

/// Adds an extension's literature services to a mandate's body and raises its query limit:
/// never anything else.
fn add(body: &mut Value, extension: &Value) -> Result<()> {
    for effect in extension["addEffects"].as_array().into_iter().flatten() {
        let effect = effect.as_str().unwrap_or_default();
        if !literature_effect(effect) {
            bail!("an extension adds only literature services, not {}", crate::harness_registry::shown(effect));
        }
        if !body["effects"].is_array() {
            body["effects"] = json!([]);
        }
        let effects = body["effects"].as_array_mut().expect("an array");
        if !effects.iter().any(|x| x == effect) {
            effects.push(json!(effect));
        }
    }
    if let Some(q) = extension["literatureQueries"].as_u64() {
        if q > MOST_QUERIES {
            bail!("an extension may raise the literature query limit to at most {MOST_QUERIES}");
        }
        if !body["limits"].is_object() {
            bail!("its mandate states no limits to raise");
        }
        if q > super::Limits::in_body(body).literature_queries {
            body["limits"]["literatureQueries"] = json!(q);
        }
    }
    Ok(())
}

/// The literature queries an objective's agents have made.
fn queries_used(conn: &Connection, root: &str) -> Result<u64> {
    let n: i64 = conn.query_row(
        "SELECT COUNT(*) FROM events e JOIN tickets t ON t.id = e.ticket_id WHERE t.root_id = ?1 AND e.kind = 'literature-query'",
        [root],
        |r| r.get(0),
    )?;
    Ok(n.max(0) as u64)
}

/// Dollars as the window shows them: cents, and fractions of one below a cent.
fn money(usd: f64) -> String {
    if usd > 0.0 && usd < 0.01 { format!("${usd:.4}") } else { format!("${usd:.2}") }
}

fn names(ids: &[String]) -> String {
    let list: Vec<&str> = ids.iter().filter_map(|s| crate::literature::service(s)).map(|s| s.name).collect();
    match list.len() {
        0 => "no literature service".into(),
        1 => list[0].to_string(),
        n => format!("{} and {}", list[..n - 1].join(", "), list[n - 1]),
    }
}

/// What extending the mandate of `ticket_id`'s objective would be, as its approval card: (title,
/// detail, subject). Refused unless it adds something: a literature service its mandate doesn't
/// allow (one MROS knows and hasn't turned off), or a higher literature query limit, up to 1,000.
pub fn request(state: &Shared, ticket_id: &str, services: &[String], queries: Option<u64>) -> Result<(String, String, Value)> {
    let (root, mandate, used) = state.store.read(|c| {
        let t = super::verified_ticket(state, c, ticket_id)?;
        let root = super::verified_ticket(state, c, &t.root_id)?;
        // What it allows now: as approved, with the extensions approved since.
        let m = super::verified_mandate(state, c, &root.mandate_id)?;
        let used = queries_used(c, &root.id)?;
        Ok((root, m, used))
    })?;
    if mandate.expires_at.is_some_and(|x| x <= now_ms()) {
        bail!("its mandate has expired: an expired mandate isn't extended");
    }
    let allowed = super::agent::literature_allowed(&mandate);
    let limit = super::Limits::of(&mandate).literature_queries;
    let mut adding: Vec<String> = vec![];
    for s in services {
        let s = s.trim().trim_start_matches("literature:");
        let def = crate::literature::service(s).with_context(|| format!("MROS has no literature service {}", crate::harness_registry::shown(s)))?;
        if let Some(why) = super::off(&crate::literature::effect(def.id)) {
            bail!("{why}");
        }
        if allowed.iter().any(|a| a == def.id) {
            bail!("its mandate already allows {}", def.name);
        }
        if !adding.iter().any(|a| a == def.id) {
            adding.push(def.id.to_string());
        }
    }
    if let Some(q) = queries {
        if q <= limit {
            bail!("its mandate allows {limit} literature queries already: an extension only raises the limit");
        }
        if q > MOST_QUERIES {
            bail!("a mandate may allow at most {MOST_QUERIES} literature queries");
        }
    }
    if adding.is_empty() && queries.is_none() {
        bail!("an extension adds a literature service or raises the literature query limit: this one asks for neither");
    }
    let effects: Vec<String> = adding.iter().map(|s| crate::literature::effect(s)).collect();
    let subject = json!({
        "objective": root.id, "mandate": mandate.id, "addEffects": effects, "literatureQueries": queries,
        "before": { "services": allowed, "literatureQueries": limit },
    });
    let title = match (adding.is_empty(), queries) {
        (false, Some(q)) => format!("Extend “{}”: {}, and {q} literature queries", root.title, names(&adding)),
        (false, None) => format!("Extend “{}”: {}", root.title, names(&adding)),
        (true, Some(q)) => format!("Extend “{}”: {q} literature queries", root.title),
        (true, None) => unreachable!("refused above"),
    };
    let mut detail = format!(
        "“{}” runs under the mandate you approved: its agents may query {}, up to {limit} literature queries in all, {used} of them made so far.",
        root.title,
        names(&allowed)
    );
    for s in adding.iter().filter_map(|s| crate::literature::service(s)) {
        detail.push_str(&format!(" Approving lets them also query {} ({}: {}).", s.name, s.hosts.join(", "), s.what));
    }
    let new_limit = queries.unwrap_or(limit);
    if let Some(q) = queries {
        detail.push_str(&format!(" It raises the limit to {q} queries."));
    }
    detail.push_str(" Nothing else changes: its money limits, its time limits, its team, runtimes and models, its other effects and when it expires stay as you approved them. Assignments already running see the change at their next literature query.");
    if allowed.iter().chain(adding.iter()).any(|s| s == "openalex" || s == "biorxiv") {
        let left = new_limit.saturating_sub(used);
        detail.push_str(&format!(
            " MROS meters no money for literature queries, but OpenAlex charges its searches and lists to your key's allowance, then to its prepaid balance. At its published prices (checked 2026-11-06), even if every one of the {left} queries left were an OpenAlex search, the dearest kind MROS sends, they would cost at most {}.",
            money(left as f64 * OPENALEX_SEARCH_USD)
        ));
    }
    Ok((title, detail, subject))
}

/// Records the extension an approved card covers, once: its subject, computed again now, must be
/// exactly what was approved (another extension may have changed the mandate since).
pub fn apply(state: &Shared, approval: &Approval) -> Result<Value> {
    let root_id = approval.subject["objective"].as_str().context("the approval names no objective")?.to_string();
    let services: Vec<String> = approval.subject["addEffects"].as_array().into_iter().flatten().filter_map(Value::as_str).map(|e| e.trim_start_matches("literature:").to_string()).collect();
    let queries = approval.subject["literatureQueries"].as_u64();
    let (_, _, subject) = request(state, &root_id, &services, queries)?;
    if crate::approvals::subject_sha(&subject) != approval.subject_sha256 {
        bail!("since this card was made, its mandate changed, so nothing was extended. Ask again");
    }
    let approval = crate::approvals::consume(state, &approval.id, KIND, &crate::approvals::subject_sha(&subject))?;
    let mandate = subject["mandate"].as_str().unwrap_or_default().to_string();
    let body = json!({ "addEffects": subject["addEffects"], "literatureQueries": subject["literatureQueries"] });
    let (id, at) = (new_id("mx"), now_ms());
    let signature = crate::integrity::sign(&state.secrets, &payload(&id, &mandate, &root_id, &body, &approval.id, at))?;
    let tickets = state.store.write(|tx| {
        tx.execute(
            "INSERT INTO mandate_extensions (id, mandate_id, root_id, body, approval_id, at, signature) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            rusqlite::params![id, mandate, root_id, body.to_string(), approval.id, at, signature],
        )?;
        // Each of its tickets' history shows it.
        let tree = db::tree(tx, &root_id)?;
        for t in &tree {
            let ids = EventIds { ticket_id: Some(t.id.clone()), approval_id: Some(approval.id.clone()), correlation_id: Some(root_id.clone()), ..Default::default() };
            insert_event(tx, "mandate-extended", "you", &ids, &body, Some(at), None)?;
        }
        Ok(tree.into_iter().map(|t| t.id).collect::<Vec<_>>())
    })?;
    for t in &tickets {
        super::emit_ticket(state, t);
    }
    super::notify();
    Ok(json!({ "extension": id, "objective": root_id, "added": body }))
}

/// A mandate's extensions, as its tickets' views show them.
pub fn view(state: &Shared, conn: &Connection, mandate_id: &str) -> Result<Value> {
    Ok(json!(of(state, conn, mandate_id)?
        .iter()
        .map(|(e, ok)| json!({ "id": e.id, "addEffects": e.body["addEffects"], "literatureQueries": e.body["literatureQueries"], "approval": e.approval_id, "at": e.at, "verified": ok }))
        .collect::<Vec<_>>()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An extension adds literature services and raises the query limit, and nothing else.
    #[test]
    fn an_extension_adds_literature_services_and_queries_and_nothing_else() {
        let mut body = json!({ "effects": ["literature:openalex", "start-run:local"], "limits": { "usd": 45.0, "literatureQueries": 400 } });
        add(&mut body, &json!({ "addEffects": ["literature:alphaxiv"], "literatureQueries": 1000 })).unwrap();
        assert_eq!(body["effects"], json!(["literature:openalex", "start-run:local", "literature:alphaxiv"]));
        assert_eq!((body["limits"]["literatureQueries"].as_u64(), body["limits"]["usd"].as_f64()), (Some(1000), Some(45.0)));
        // Twice is the same as once, and a lower limit never lowers it.
        add(&mut body, &json!({ "addEffects": ["literature:alphaxiv"], "literatureQueries": 500 })).unwrap();
        assert_eq!((body["effects"].as_array().unwrap().len(), body["limits"]["literatureQueries"].as_u64()), (3, Some(1000)));
        for wider in [json!({ "addEffects": ["start-run:colima"] }), json!({ "addEffects": ["wake"] }), json!({ "addEffects": ["literature:nowhere"] }), json!({ "literatureQueries": 1001 })] {
            let mut b = body.clone();
            assert!(add(&mut b, &wider).is_err(), "{wider}");
        }
    }
}

//! R1.5: an objective continues on an adopted harness version.
//!
//! Ticket and mandate rows are signed and name their version, so they are never rewritten.
//! Instead an append-only, signed amendment records that from now on the objective's new
//! assignments (its follow-ups' included) run another version: its profile's harness, under an
//! approval of its own that states the change and what of it the objective's runtime can't
//! take. Dispatch reads the newest verified amendment when it starts an assignment; assignments
//! already running keep their version, and each ticket's history shows the switch.
//!
//! R2.3: an objective with a team moves one member at a time. An amendment names the profile it
//! moves (signed, in its payload's version 2), and only that member's tickets take it; one made
//! before names none and moves the objective's own profile, as it always did.

use super::db::{self, Ticket};
use crate::server::Shared;
use crate::store::{insert_event, new_id, now_ms, Approval, EventIds};
use anyhow::{bail, Context, Result};
use rusqlite::Connection;
use serde_json::{json, Value};

pub const KIND: &str = "objective-amendment";

fn payload(id: &str, root: &str, mandate: &str, from: Option<&str>, to: &str, approval: &str, at: i64, profile: Option<&str>) -> String {
    match profile {
        None => format!("objective-amendment/1|{id}|{root}|{mandate}|{}|{to}|{approval}|{at}", from.unwrap_or("")),
        Some(p) => format!("objective-amendment/2|{id}|{root}|{mandate}|{}|{to}|{approval}|{at}|{p}", from.unwrap_or("")),
    }
}

/// One amendment of an objective, as stored.
#[derive(Debug, Clone)]
pub struct Amendment {
    pub id: String,
    pub root_id: String,
    pub mandate_id: String,
    pub from: Option<String>,
    pub to: String,
    pub approval_id: String,
    pub at: i64,
    pub signature: String,
    /// The team member it moves (R2.3); none for one made before, which moves the objective's
    /// own profile.
    pub profile_id: Option<String>,
}

/// An objective's amendments, oldest first, each with whether it verifies.
pub fn of(state: &Shared, conn: &Connection, root_id: &str) -> Result<Vec<(Amendment, bool)>> {
    let mut st = conn.prepare("SELECT id, root_id, mandate_id, from_version_id, to_version_id, approval_id, at, signature, profile_id FROM objective_amendments WHERE root_id = ?1 ORDER BY at, id")?;
    let rows = st
        .query_map([root_id], |r| Ok(Amendment { id: r.get(0)?, root_id: r.get(1)?, mandate_id: r.get(2)?, from: r.get(3)?, to: r.get(4)?, approval_id: r.get(5)?, at: r.get(6)?, signature: r.get(7)?, profile_id: r.get(8)? }))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows
        .into_iter()
        .map(|a| {
            let ok = crate::integrity::verify(&state.secrets, &payload(&a.id, &a.root_id, &a.mandate_id, a.from.as_deref(), &a.to, &a.approval_id, a.at, a.profile_id.as_deref()), Some(&a.signature));
            (a, ok)
        })
        .collect())
}

/// The harness version a new assignment of `ticket` runs: the newest amendment of its profile in
/// its objective (R2.3: a team moves one member at a time), else the ticket's own. One made
/// before teams moves the objective's own profile. An amendment changed outside MROS stops it:
/// which version you approved can't be told.
pub fn version_now(state: &Shared, conn: &Connection, ticket: &Ticket) -> Result<Option<String>> {
    let list = of(state, conn, &ticket.root_id)?;
    if let Some((a, _)) = list.iter().find(|(_, ok)| !ok) {
        bail!("amendment {} of its objective was changed outside MROS, so which harness version it runs can't be told", a.id);
    }
    if list.is_empty() {
        return Ok(ticket.harness_version_id.clone());
    }
    let lead = if ticket.id == ticket.root_id { ticket.profile_id.clone() } else { super::verified_ticket(state, conn, &ticket.root_id)?.profile_id };
    let moves = |a: &Amendment| a.profile_id.as_deref().or(lead.as_deref()) == ticket.profile_id.as_deref();
    Ok(match list.iter().rev().find(|(a, _)| moves(a)) {
        Some((a, _)) => Some(a.to.clone()),
        None => ticket.harness_version_id.clone(),
    })
}

fn name(state: &Shared, id: Option<&str>) -> String {
    match id.and_then(|id| state.store.harness_version(id).ok().flatten()) {
        Some(v) => format!("“{}” ({})", v.name, v.digest.chars().take(12).collect::<String>()),
        None => "no harness version".to_string(),
    }
}

/// What moving `ticket`'s objective to its profile's harness now would be, as its approval
/// card: (title, detail, subject). Refused when its objective runs on no profile, or already
/// runs its profile's harness.
pub fn request(state: &Shared, ticket_id: &str) -> Result<(String, String, Value)> {
    let (ticket, root, mandate, current) = state.store.read(|c| {
        let t = super::verified_ticket(state, c, ticket_id)?;
        let root = super::verified_ticket(state, c, &t.root_id)?;
        let m = super::verified_mandate(state, c, &root.mandate_id)?;
        let current = version_now(state, c, &t)?;
        Ok((t, root, m, current))
    })?;
    // R2.3: the member whose ticket it is moves; the objective's own profile for one with none.
    let profile = ticket.profile_id.clone().or_else(|| root.profile_id.clone()).context("its objective runs on no agent profile, so there is no adopted version to move it to")?;
    let team = mandate.body["team"].as_array().is_some_and(|t| !t.is_empty());
    let def = crate::profiles::checked_profile(state, &profile)?;
    let target = crate::profiles::active(state, &profile)?.context("its profile has no harness")?.version_id;
    if current.as_deref() == Some(target.as_str()) {
        bail!("its objective already runs {}, its profile's harness", name(state, Some(&target)));
    }
    let reg = crate::harness_registry::registry(state);
    let v = state.store.harness_version(&target)?.context("its profile's harness version is gone")?;
    if !reg.version_verified(&v) {
        bail!("{} does not verify: it was changed outside MROS", v.name);
    }
    if reg.current_status(&v.id)?.is_some_and(|s| s.status == "rejected") {
        bail!("{} was rejected", v.name);
    }
    // What of it the objective's runtime can't take, stated on the card: approving it is your OK.
    let not_applied = crate::harness_render::not_applied_on(&ticket.runtime, &crate::profiles::version_tree(state, &target)?);
    let mut subject = json!({
        "objective": root.id, "mandate": mandate.id, "profile": profile, "runtime": ticket.runtime,
        "from": current, "to": target, "digest": v.digest, "notApplied": not_applied,
    });
    if team {
        subject["ticket"] = json!(ticket.id);
    }
    let title = if team { format!("Move “{}”'s {} to {}", root.title, def.name, name(state, Some(&target))) } else { format!("Move “{}” to {}", root.title, name(state, Some(&target))) };
    let partly = if not_applied.is_empty() { String::new() } else { format!(" Its runtime can't take all of it, so it runs partly applied: {}.", not_applied.join("; ")) };
    let others = if team { " Its team's other members keep their versions." } else { "" };
    let detail = format!(
        "{}'s objective “{}” runs {}. From now on its new assignments, its follow-ups' included, run {}, its profile's harness; assignments already running keep theirs, and each of its tickets' history shows the switch.{others}{partly} It spends no money: its mandate's limits stay as they are.",
        def.name,
        root.title,
        name(state, current.as_deref()),
        name(state, Some(&target)),
    );
    Ok((title, detail, subject))
}

/// Records the amendment an approved card covers, once: its subject, computed again now, must
/// be exactly what was approved (its profile may have adopted another version since).
pub fn apply(state: &Shared, approval: &Approval) -> Result<Value> {
    let root_id = approval.subject["objective"].as_str().context("the approval names no objective")?.to_string();
    // A team member's card names its ticket; one made before teams, its objective.
    let asked = approval.subject["ticket"].as_str().unwrap_or(&root_id).to_string();
    let (_, _, subject) = request(state, &asked)?;
    if crate::approvals::subject_sha(&subject) != approval.subject_sha256 {
        bail!(
            "since this card was made, its objective or its profile's harness changed: moving it now would take it from {} to {}, so nothing was moved. Ask again",
            name(state, subject["from"].as_str()),
            name(state, subject["to"].as_str()),
        );
    }
    let approval = crate::approvals::consume(state, &approval.id, KIND, &crate::approvals::subject_sha(&subject))?;
    let (mandate, from, to) = (subject["mandate"].as_str().unwrap_or_default().to_string(), subject["from"].as_str().map(String::from), subject["to"].as_str().unwrap_or_default().to_string());
    let profile = subject["profile"].as_str().map(String::from);
    let (id, at) = (new_id("am"), now_ms());
    let signature = crate::integrity::sign(&state.secrets, &payload(&id, &root_id, &mandate, from.as_deref(), &to, &approval.id, at, profile.as_deref()))?;
    let tickets = state.store.write(|tx| {
        tx.execute(
            "INSERT INTO objective_amendments (id, root_id, mandate_id, from_version_id, to_version_id, approval_id, at, signature, profile_id) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            rusqlite::params![id, root_id, mandate, from, to, approval.id, at, signature, profile],
        )?;
        // Each of the moved member's tickets' history shows the switch.
        let tree = db::tree(tx, &root_id)?;
        let lead = tree.iter().find(|t| t.id == root_id).and_then(|t| t.profile_id.clone());
        let tree: Vec<Ticket> = tree.into_iter().filter(|t| t.profile_id.as_deref().or(lead.as_deref()) == profile.as_deref()).collect();
        for t in &tree {
            let ids = EventIds { ticket_id: Some(t.id.clone()), approval_id: Some(approval.id.clone()), harness_version_id: Some(to.clone()), ..Default::default() };
            insert_event(tx, "objective-amended", "you", &ids, &json!({ "from": from, "to": to }), Some(at), None)?;
        }
        Ok(tree.into_iter().map(|t| t.id).collect::<Vec<_>>())
    })?;
    for t in &tickets {
        super::emit_ticket(state, t);
    }
    super::notify();
    Ok(json!({ "amendment": id, "objective": root_id, "from": from, "to": to }))
}

/// An objective's harness, as its tickets' views show it: what its new assignments run, the
/// version its tickets were made with, its profile's harness now, and each amendment. It reads
/// the store itself, so it is called outside another read.
pub fn view(state: &Shared, ticket: &Ticket) -> Result<Value> {
    let (list, now) = state.store.read(|c| Ok((of(state, c, &ticket.root_id)?, version_now(state, c, ticket).ok().flatten())))?;
    let profile_now = ticket.profile_id.as_deref().and_then(|p| crate::profiles::active(state, p).ok().flatten()).map(|a| a.version_id);
    let reference = |id: Option<&str>| match id.and_then(|id| state.store.harness_version(id).ok().flatten()) {
        Some(v) => json!({ "id": v.id, "name": v.name, "digest": v.digest }),
        None => Value::Null,
    };
    Ok(json!({
        "now": reference(now.as_deref()),
        "made": reference(ticket.harness_version_id.as_deref()),
        "profile": reference(profile_now.as_deref()),
        "amendments": list.iter().map(|(a, ok)| json!({ "id": a.id, "from": reference(a.from.as_deref()), "to": reference(Some(&a.to)), "approval": a.approval_id, "at": a.at, "verified": ok, "profile": a.profile_id })).collect::<Vec<_>>(),
    }))
}

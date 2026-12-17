//! R3.6: a research objective continued into R3, at your approval (`docs/R3-STAGES.md` § The
//! continuation card).
//!
//! A mandate is signed as you approved it and never rewritten. A continuation is an append-only,
//! signed record under a card of its own. MROS folds it into the mandate where the mandate is read
//! (`verified_mandate`), after the mandate's signature and its extensions', as it folds those:
//! - **The card pays:** its approval, not the mandate's, carries R3's model calls, its claim
//!   judge's on its own held share.
//! - **The rest:** R3's plan and instructions, its team, its limits (as totals over the
//!   objective), its expiry, its effects, its project, and its judge with the inference aspect.
//!
//! A continuation changed outside MROS stops the mandate: what you approved can't be told.
//!
//! **When:** only of a plan that ended at `reviewed-design`, and only once an objective.
//!
//! **R2, frozen:** the card binds R2 as it stood: its ended step, its design and that design's
//! newest review, and its rule-9 result. A later re-check of R2 reads these, never R3's work.
//! Continuing never completes R2, and the card says so.
use super::db::{self, Mandate};
use crate::server::Shared;
use crate::store::{insert_event, new_id, now_ms, Approval, EventIds};
use anyhow::{bail, Context, Result};
use rusqlite::{Connection, OptionalExtension};
use serde_json::{json, Value};

pub const KIND: &str = "research-continuation";
/// I1.1a: a continuation's expiry renewed, at your approval (`docs/R3-STAGES.md`, 2026-11-07).
pub const RENEWAL_KIND: &str = "research-continuation-renewal";

/// What R3 may use by default, beyond what R2 used: its agents' and its judge's money (the judge's
/// share held within it), assignments, agent minutes, runs, experiments and literature queries.
const DEFAULTS: &[(&str, f64)] = &[("usd", 35.0), ("verifyUsd", 10.0), ("assignments", 40.0), ("agentMinutes", 900.0), ("runs", 30.0), ("experiments", 20.0), ("literatureQueries", 200.0), ("expiresInHours", 336.0)];

fn payload(id: &str, mandate: &str, root: &str, body: &Value, approval: &str, at: i64) -> String {
    format!("research-continuation/1|{id}|{mandate}|{root}|{}|{approval}|{at}", super::h(body))
}

/// A mandate's continuation, as stored.
#[derive(Debug, Clone)]
pub struct Continuation {
    pub id: String,
    pub mandate_id: String,
    pub root_id: String,
    pub body: Value,
    pub approval_id: String,
    pub at: i64,
    pub signature: String,
}

/// A mandate's continuation, if it has one, with whether it verifies.
pub fn of(state: &Shared, conn: &Connection, mandate_id: &str) -> Result<Option<(Continuation, bool)>> {
    let c = conn
        .query_row("SELECT id, mandate_id, root_id, body, approval_id, at, signature FROM mandate_continuations WHERE mandate_id = ?1", [mandate_id], |r| {
            let body: String = r.get(3)?;
            Ok(Continuation { id: r.get(0)?, mandate_id: r.get(1)?, root_id: r.get(2)?, body: serde_json::from_str(&body).unwrap_or(Value::Null), approval_id: r.get(4)?, at: r.get(5)?, signature: r.get(6)? })
        })
        .optional()?;
    Ok(c.map(|c| {
        let ok = crate::integrity::verify(&state.secrets, &payload(&c.id, &c.mandate_id, &c.root_id, &c.body, &c.approval_id, c.at), Some(&c.signature));
        (c, ok)
    }))
}

/// A mandate with its continuation folded in, when it has one. Errs when it was changed outside
/// MROS.
pub fn fold(state: &Shared, conn: &Connection, mut m: Mandate) -> Result<Mandate> {
    let Some((c, ok)) = of(state, conn, &m.id)? else { return Ok(m) };
    if !ok {
        bail!("continuation {} of mandate {} was changed outside MROS, so what you approved can't be told", c.id, m.id);
    }
    apply_to(&mut m, &c);
    // I1.1a: its newest renewal's expiry, when renewed. A renewal changed outside MROS stops the
    // mandate, as a changed continuation does.
    let renewed = renewals(state, conn, &c.id)?;
    if let Some((r, _)) = renewed.iter().find(|(_, ok)| !ok) {
        bail!("renewal {} of continuation {} was changed outside MROS, so what you approved can't be told", r.id, c.id);
    }
    if let Some((r, _)) = renewed.last() {
        m.expires_at = Some(r.expires_at);
        m.body["expiresAt"] = json!(r.expires_at);
    }
    Ok(m)
}

fn renewal_payload(r: &Renewal) -> String {
    format!("continuation-renewal/1|{}|{}|{}|{}|{}|{}|{}|{}", r.id, r.continuation_id, r.mandate_id, r.root_id, r.expires_at, r.previous_expires_at, r.approval_id, r.at)
}

/// A continuation's renewal, as stored.
#[derive(Debug, Clone)]
pub struct Renewal {
    pub id: String,
    pub continuation_id: String,
    pub mandate_id: String,
    pub root_id: String,
    pub expires_at: i64,
    pub previous_expires_at: i64,
    pub approval_id: String,
    pub at: i64,
    pub signature: String,
}

/// A continuation's renewals, oldest first, each with whether it verifies.
pub fn renewals(state: &Shared, conn: &Connection, continuation_id: &str) -> Result<Vec<(Renewal, bool)>> {
    let mut st = conn.prepare("SELECT id, continuation_id, mandate_id, root_id, expires_at, previous_expires_at, approval_id, at, signature FROM continuation_renewals WHERE continuation_id = ?1 ORDER BY at, id")?;
    let rows = st.query_map([continuation_id], |r| {
        Ok(Renewal { id: r.get(0)?, continuation_id: r.get(1)?, mandate_id: r.get(2)?, root_id: r.get(3)?, expires_at: r.get(4)?, previous_expires_at: r.get(5)?, approval_id: r.get(6)?, at: r.get(7)?, signature: r.get(8)? })
    })?;
    let mut out = vec![];
    for r in rows {
        let r = r?;
        let ok = crate::integrity::verify(&state.secrets, &renewal_payload(&r), Some(&r.signature));
        out.push((r, ok));
    }
    Ok(out)
}

/// A time, in UTC to the minute.
pub(super) fn when(ms: i64) -> String {
    let minutes = ms.rem_euclid(86_400_000) / 60_000;
    format!("{} {:02}:{:02} UTC", crate::profiles::utc_date(ms), minutes / 60, minutes % 60)
}

/// What renewing `root_id`'s continuation would be, as its card: (title, detail, subject). Refused
/// unless its objective was continued and R3's plan is stopped: never while a stage runs, never
/// for an ended plan. Allowed after the continuation expired, so a missed deadline stays
/// recoverable.
pub fn renewal_request(state: &Shared, root_id: &str, hours: f64) -> Result<(String, String, Value)> {
    if !(1.0..=720.0).contains(&hours) {
        bail!("its new expiry is 1 to 720 hours away");
    }
    let (root, mandate, c, log, stopped_now) = state.store.read(|conn| {
        let root = super::verified_ticket(state, conn, root_id)?;
        if root.id != root.root_id {
            bail!("{root_id} isn't an objective: renew its objective's own continuation");
        }
        let Some((c, ok)) = of(state, conn, &root.mandate_id)? else { bail!("its objective was never continued into R3: there is no continuation to renew") };
        if !ok {
            bail!("its continuation was changed outside MROS, so it can't be renewed");
        }
        let mandate = super::verified_mandate(state, conn, &root.mandate_id)?;
        let log = super::research_plan::log_view(state, conn, &root.id)?;
        // Stopped as the plan's view says: a stop whose ticket runs again, retried or resumed,
        // isn't current (`docs/R3-STAGES.md`, 2026-12-16).
        let steps = super::research_plan::steps(state, conn, &root.id)?;
        let stopped_now = steps.iter().rev().find(|s| s.kind == "continued").is_some_and(|k| super::r3_plan::status(state, conn, &steps, k)["stopped"].is_object());
        Ok((root, mandate, c, log, stopped_now))
    })?;
    let continued = log.iter().rev().find(|s| s["kind"] == "continued").and_then(|s| s["seq"].as_i64()).unwrap_or(i64::MAX);
    let last = log.last().filter(|s| s["seq"].as_i64().is_some_and(|q| q > continued));
    match last.map(|s| s["kind"].as_str().unwrap_or_default()) {
        Some("stopped") if stopped_now => {}
        Some("ended") => bail!("R3's plan ended: an ended plan isn't renewed"),
        _ => bail!("R3's plan is running: a continuation is renewed only while its plan is stopped, never while a stage runs"),
    }
    let now = now_ms();
    let previous = mandate.expires_at.unwrap_or(0);
    let expires_at = now + (hours * super::hour_ms() as f64) as i64;
    let subject = json!({ "objective": root.id, "mandate": mandate.id, "continuation": c.id, "previousExpiresAt": previous, "expiresAt": expires_at, "expiresInHours": hours });
    let stage = last.and_then(|s| s["stage"].as_str()).unwrap_or_default();
    let detail = format!(
        "Renew the continuation of “{}” into R3: its expiry moves from {} to {}, {hours} hours after this card was asked. Only the expiry changes: its money, limits, team, plan, templates and project stay as the continuation's card approved them. It costs $0. {}R3's plan is stopped at its {stage} stage: renewing it starts nothing, and resuming the plan stays yours, in the window.",
        root.title,
        when(previous),
        when(expires_at),
        if previous <= now { "The continuation has expired, and nothing of R3's has run since. " } else { "" },
    );
    Ok((format!("Renew “{}”'s R3 continuation", root.title), detail, subject))
}

/// Records a renewal you approved, once. What it renews must still hold (the same continuation and
/// expiry before it, its plan still stopped): otherwise nothing is renewed, and you ask again.
pub fn renew(state: &Shared, approval: &Approval) -> Result<Value> {
    let root_id = approval.subject["objective"].as_str().context("the card names no objective")?.to_string();
    let hours = approval.subject["expiresInHours"].as_f64().unwrap_or(0.0);
    let (_, _, now) = renewal_request(state, &root_id, hours)?;
    if ["continuation", "mandate", "previousExpiresAt"].iter().any(|k| now[*k] != approval.subject[*k]) {
        bail!("since this card was made, the continuation it renews changed, so nothing was renewed. Ask again");
    }
    let approval = crate::approvals::consume(state, &approval.id, RENEWAL_KIND, &approval.subject_sha256)?;
    let mut r = Renewal {
        id: new_id("cr"),
        continuation_id: approval.subject["continuation"].as_str().unwrap_or_default().into(),
        mandate_id: approval.subject["mandate"].as_str().unwrap_or_default().into(),
        root_id: root_id.clone(),
        expires_at: approval.subject["expiresAt"].as_i64().context("the card names no expiry")?,
        previous_expires_at: approval.subject["previousExpiresAt"].as_i64().unwrap_or(0),
        approval_id: approval.id.clone(),
        at: now_ms(),
        signature: String::new(),
    };
    r.signature = crate::integrity::sign(&state.secrets, &renewal_payload(&r))?;
    state.store.write(|tx| {
        tx.execute(
            "INSERT INTO continuation_renewals (id, continuation_id, mandate_id, root_id, expires_at, previous_expires_at, approval_id, at, signature) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            rusqlite::params![r.id, r.continuation_id, r.mandate_id, r.root_id, r.expires_at, r.previous_expires_at, r.approval_id, r.at, r.signature],
        )?;
        let ids = EventIds { ticket_id: Some(root_id.clone()), approval_id: Some(approval.id.clone()), correlation_id: Some(root_id.clone()), ..Default::default() };
        insert_event(tx, "continuation-renewed", "you", &ids, &json!({ "continuation": r.continuation_id, "previous": r.previous_expires_at, "until": r.expires_at }), Some(r.at), None)?;
        Ok(())
    })?;
    super::emit_ticket(state, &root_id);
    Ok(json!({ "renewal": r.id, "objective": root_id, "expiresAt": r.expires_at }))
}

/// What a continuation changes of a mandate, where it is read.
fn apply_to(m: &mut Mandate, c: &Continuation) {
    let b = &c.body;
    m.approval_id = c.approval_id.clone();
    m.expires_at = b["expiresAt"].as_i64();
    m.body["expiresAt"] = b["expiresAt"].clone();
    m.body["limits"] = b["limits"].clone();
    m.body["team"] = b["team"].clone();
    m.body["effects"] = b["effects"].clone();
    m.body["projectId"] = b["project"]["id"].clone();
    m.body["projectName"] = b["project"]["name"].clone();
    if m.body["judge"].is_object() {
        m.body["judge"]["inference"] = b["inference"].clone();
    }
    if m.body["research"].is_object() {
        m.body["research"]["r3"] = json!({
            "continuation": c.id, "plan": b["plan"], "templates": b["templates"], "templatesSha256": b["templatesSha256"], "roles": b["roles"], "r2": b["r2"],
        });
    }
}

/// The literature queries an objective's agents have made.
fn queries_used(conn: &Connection, root: &str) -> Result<u64> {
    let n: i64 = conn.query_row("SELECT COUNT(*) FROM events e JOIN tickets t ON t.id = e.ticket_id WHERE t.root_id = ?1 AND e.kind = 'literature-query'", [root], |r| r.get(0))?;
    Ok(n.max(0) as u64)
}

/// A project's name for an objective's continuation, the same every time.
pub fn project_name(root_id: &str) -> String {
    format!("r3-{}", root_id.trim_start_matches("tk_").chars().take(12).collect::<String>())
}

/// Each of the team's members at the version active now: R2's members as the mandate pinned them
/// (their runtime and model kept), and R3's Results Analyst and Paper Author, as its lead runs.
fn team_now(state: &Shared, mandate: &Mandate) -> Result<Vec<Value>> {
    let mut members: Vec<Value> = mandate.body["team"].as_array().cloned().unwrap_or_default();
    if members.is_empty() {
        bail!("its objective has no team: R3's stages need R2's team, its Results Analyst and its Paper Author");
    }
    let lead = members[0].clone();
    for (_, profile) in super::r3_plan::NEW_ROLES {
        if !members.iter().any(|m| m["profileId"] == *profile) {
            members.push(json!({ "profileId": profile, "runtime": lead["runtime"], "model": lead["model"] }));
        }
    }
    let mut out = vec![];
    for m in members {
        let id = m["profileId"].as_str().unwrap_or_default();
        let profile = crate::profiles::checked_profile(state, id)?;
        let version = crate::profiles::active(state, id)?.with_context(|| format!("{} has no harness version: set it up first", profile.name))?.version_id;
        let name = state.store.harness_version(&version)?.map(|v| v.name);
        out.push(json!({ "profileId": id, "profileName": profile.name, "harnessVersionId": version, "harnessVersionName": name, "harnessNotApplied": m["harnessNotApplied"], "runtime": m["runtime"], "model": m["model"] }));
    }
    Ok(out)
}

/// R3's roles, by the team's research profiles.
fn roles(team: &[Value]) -> Value {
    let has = |p: &str| team.iter().any(|m| m["profileId"] == p);
    let pick = |p: &str| if has(p) { json!(p) } else { team.first().map(|m| m["profileId"].clone()).unwrap_or(Value::Null) };
    json!({ "engineer": pick("experimental-engineer"), "critic": pick("research-critic"), "analyst": pick("results-analyst"), "author": pick("paper-author"), "hypotheses": pick("hypothesis-scientist"), "novelty": pick("novelty-analyst") })
}

/// The step a plan ended at, when it may be continued: only a plan that ended at a reviewed design.
fn continuable(log: &[Value]) -> Result<Value> {
    let ended = log.iter().rev().find(|s| s["kind"] == "ended").cloned().context("its plan hasn't ended: only an ended plan is continued")?;
    if ended["detail"]["outcome"] != "reviewed-design" {
        bail!("its plan ended {}: only a plan that ended at a reviewed design is continued", ended["detail"]["outcome"].as_str().unwrap_or("otherwise"));
    }
    Ok(ended)
}

/// What continuing `root_id`'s objective into R3 would be, as its card: (title, detail, subject,
/// estimate, ceiling). Refused unless its plan ended at a reviewed design and it was never
/// continued. `asked` may set R3's allowances beyond what R2 used (`DEFAULTS`).
pub fn request(state: &Shared, root_id: &str, asked: &Value) -> Result<(String, String, Value, Value, f64)> {
    let num = |k: &str| -> f64 { asked[k].as_f64().unwrap_or_else(|| DEFAULTS.iter().find(|(n, _)| *n == k).map(|(_, v)| *v).unwrap_or(0.0)) };
    let (usd, verify) = (num("usd"), num("verifyUsd"));
    if !(1.0..=200.0).contains(&usd) || verify <= 0.0 || verify >= usd {
        bail!("R3's money is $1 to $200, its claim judge's held share above $0 and below it");
    }
    let hours = num("expiresInHours");
    if !(1.0..=720.0).contains(&hours) {
        bail!("its expiry is 1 to 720 hours away");
    }
    let (root, mandate, log, chain, used, unjudged, reviews) = state.store.read(|c| {
        let root = super::verified_ticket(state, c, root_id)?;
        if root.id != root.root_id {
            bail!("{root_id} isn't an objective: continue its objective's own ticket");
        }
        let mandate = super::verified_mandate(state, c, &root.mandate_id)?;
        if !mandate.body["research"].is_object() {
            bail!("its objective has no research plan to continue");
        }
        if of(state, c, &mandate.id)?.is_some() {
            bail!("its objective was continued already: once an objective");
        }
        let log = super::research_plan::log_view(state, c, &root.id)?;
        let chain = crate::research::chain_now(state, c, &root.id)?;
        let usage = db::usage_of_tree(c, &root.id, now_ms())?;
        let used = json!({
            "assignments": usage.assignments, "agentMinutes": (usage.wall_ms / 60_000) as u64, "runs": db::runs_requested(c, &root.id)?,
            "experiments": db::experiments_made(c, &root.id)?, "literatureQueries": queries_used(c, &root.id)?,
        });
        // R2's inferences in its chain that no judgment was asked of: a mandate approved before
        // R3.3b pinned no inference aspect.
        let mut unjudged = 0usize;
        for claim in chain["claims"].as_array().into_iter().flatten().filter(|x| x["kind"] == "inference") {
            let asked: i64 = c.query_row("SELECT COUNT(*) FROM judge_jobs WHERE record_id = ?1 AND aspect = 'inference' AND item = 'record'", [claim["claim"].as_str().unwrap_or_default()], |r| r.get(0))?;
            unjudged += usize::from(asked == 0);
        }
        // Your reviews of its claims: each covers the version you reviewed, never a repair's.
        let mut st = c.prepare("SELECT id, claim_id FROM research_reviews WHERE root_id = ?1 ORDER BY at")?;
        let reviews: Vec<Value> = st.query_map([&root.id], |r| Ok(json!({ "review": r.get::<_, String>(0)?, "claim": r.get::<_, String>(1)? })))?.collect::<rusqlite::Result<_>>()?;
        Ok((root, mandate, log, chain, used, unjudged, reviews))
    })?;
    let ended = continuable(&log)?;
    let team = team_now(state, &mandate)?;
    // The card pins each member's version: an adoption for one that waits for you is decided first.
    let members: Vec<&str> = team.iter().filter_map(|m| m["profileId"].as_str()).collect();
    if let Some(a) = state.store.approvals_of_kind("harness-adoption")?.into_iter().find(|a| a.status == "pending" && a.subject["profile"].as_str().is_some_and(|p| members.contains(&p))) {
        bail!("an adoption for its team member {} waits for you ({}): approve or deny it first, since this card pins each member's version", a.subject["profile"].as_str().unwrap_or_default(), a.id);
    }
    let now = now_ms();
    let total = |k: &str, r3: f64| -> u64 { used[k].as_u64().unwrap_or(0) + r3.max(0.0) as u64 };
    let limits = json!({
        "usd": usd, "verifyUsd": verify, "judgeUsd": 0.0,
        "maxAssignments": total("assignments", num("assignments")), "wallClockMinutes": total("agentMinutes", num("agentMinutes")),
        "maxRuns": total("runs", num("runs")), "maxExperiments": total("experiments", num("experiments")), "literatureQueries": total("literatureQueries", num("literatureQueries")).min(1_000),
        "maxAttempts": mandate.body["limits"]["maxAttempts"].as_u64().unwrap_or(3), "maxDepth": mandate.body["limits"]["maxDepth"].as_u64().unwrap_or(3),
        "maxChildren": mandate.body["limits"]["maxChildren"].as_u64().unwrap_or(8), "maxWorkers": mandate.body["limits"]["maxWorkers"].as_u64().unwrap_or(1),
        "assignmentMinutes": mandate.body["limits"]["assignmentMinutes"].as_u64().unwrap_or(30), "runMinutes": mandate.body["limits"]["runMinutes"].as_u64().unwrap_or(30),
        "retryBaseSeconds": mandate.body["limits"]["retryBaseSeconds"].as_u64().unwrap_or(30),
        "reportedTokens": mandate.body["limits"]["reportedTokens"].as_u64().unwrap_or(2_000_000), "reportedUsd": mandate.body["limits"]["reportedUsd"].as_f64().unwrap_or(10.0),
    });
    let mut effects: Vec<Value> = mandate.body["effects"].as_array().cloned().unwrap_or_default();
    if !effects.iter().any(|e| e == "start-run:local") {
        effects.push(json!("start-run:local"));
    }
    let inference_jobs = unjudged;
    let per_call = mandate.body["judge"]["perCallUsd"].as_f64().unwrap_or(0.0);
    let r2 = json!({
        "ended": ended, "design": ended["detail"]["design"], "review": ended["detail"]["review"], "question": ended["detail"]["question"],
        "chain": { "holds": chain["holds"], "failing": chain["failing"], "problems": chain["problems"], "failingClaims": chain["claims"].as_array().map(|c| c.iter().filter(|x| x["passes"] != true).map(|x| json!({ "claim": x["claim"], "why": x["why"] })).collect::<Vec<_>>()) },
        "used": used, "reviews": reviews,
    });
    let subject = json!({
        "objective": root.id, "mandate": mandate.id, "plan": super::r3_plan::PLAN, "templates": super::r3_plan::templates(), "templatesSha256": super::r3_plan::digest(),
        "team": team, "roles": roles(&team), "limits": limits, "expiresAt": now + (hours * super::hour_ms() as f64) as i64, "effects": effects,
        "project": { "name": project_name(&root.id) }, "inference": crate::judge::inference_pin(), "inferenceJobs": inference_jobs, "r2": r2,
    });
    let estimate = json!({ "agentsUsd": usd - verify, "judgeUsd": verify, "inferenceJobs": inference_jobs, "perJudgeCallUsd": per_call, "inferenceJobsWorstUsd": inference_jobs as f64 * per_call });
    if inference_jobs as f64 * per_call > verify {
        bail!("its claim judge's share (${verify:.2}) can't hold the {inference_jobs} judgments of R2's inferences it queues, each up to ${per_call:.3}: raise verifyUsd");
    }
    let member_names: Vec<String> = team.iter().map(|m| format!("{} ({})", m["profileName"].as_str().unwrap_or_default(), m["harnessVersionName"].as_str().unwrap_or("its version"))).collect();
    let line = |k: &str, total: &str, label: &str| format!("{label} {} in all ({} used by R2)", limits[total], used[k]);
    let detail = format!(
        "Continue “{}” into R3, MROS's closed-loop research plan (“{}”, its instructions pinned by their digest {}): evidence repair, the implementation and its code review, a pilot on Modal, up to 3 design rounds, your approval of the design, the confirmatory experiment, MROS's results, the analysis, the decision and a write-up, as docs/R3-STAGES.md pre-registered them. Its evidence repair gives each claim failing R2's chain to its author, in waves by premise depth, then has the chain's records that cite superseded versions re-cite the newest; what then waits only for your review is named in the plan's view. \
         Its team, each at the version active now: {}. A member's version that changes before you approve makes this card stale: ask again. \
         Its project, for the code: {}, made when you approve. \
         It pays from its own ceiling, ${usd:.2}: its agents' share, and its claim judge's ${verify:.2}, held apart. {} It never pays a Modal sweep or a TaskBench evaluation: each has a card and a ceiling of its own. \
         Its limits, as totals over the objective: {}, {}, {}, {} and {}. It expires in {} hours. \
         It never changes R2's records: R3 writes new versions beside them. It doesn't complete R2: R2 stays not complete until its own chain's held claims are repaired and its design has a sound review, rechecked on R2's own design ({}), which this card freezes as it stands ({} of its chain's claims failing now).{}",
        root.title,
        super::r3_plan::PLAN,
        &super::r3_plan::digest()[..12],
        member_names.join(", "),
        project_name(&root.id),
        match inference_jobs {
            0 => "Every inference in R2's chain was judged as it was written: it queues no judgment.".to_string(),
            n => format!("That share also holds the judgments of the {n} inference{} in R2's chain never judged, queued at once (at most ${:.2}).", if n == 1 { "" } else { "s" }, n as f64 * per_call),
        },
        line("assignments", "maxAssignments", "assignments"),
        line("agentMinutes", "wallClockMinutes", "agent minutes"),
        line("runs", "maxRuns", "runs"),
        line("experiments", "maxExperiments", "experiments"),
        line("literatureQueries", "literatureQueries", "literature queries"),
        hours,
        ended["detail"]["design"].as_str().unwrap_or("its design"),
        chain["failing"],
        if reviews.is_empty() {
            String::new()
        } else {
            let ids: Vec<&str> = reviews.iter().filter_map(|r| r["review"].as_str()).collect();
            format!(" Your {} review{} of its claims ({}) cover{} the versions you reviewed: repairing a claim makes a new version, which no review of yours covers.", ids.len(), if ids.len() == 1 { "" } else { "s" }, ids.join(", "), if ids.len() == 1 { "s" } else { "" })
        },
    );
    Ok((format!("Continue “{}” into R3", root.title), detail, subject, estimate, usd))
}

/// The objective's project, made once: a folder of its own under MROS's projects, a Git repository
/// with a first commit (R3's stages branch from its history), and its record. Made outside any
/// transaction, and found again if it was made already.
fn project(state: &Shared, name: &str) -> Result<crate::store::Project> {
    if let Some(p) = state.store.list_projects()?.into_iter().find(|p| p.name == name) {
        return Ok(p);
    }
    let path = crate::paths::data_dir().join("projects").join(name);
    std::fs::create_dir_all(&path)?;
    let git = |args: &[&str]| -> Result<()> {
        let ok = std::process::Command::new("git").args(args).current_dir(&path).env("GIT_AUTHOR_NAME", "MROS").env("GIT_AUTHOR_EMAIL", "mros@mros.invalid").env("GIT_COMMITTER_NAME", "MROS").env("GIT_COMMITTER_EMAIL", "mros@mros.invalid").status()?.success();
        if !ok {
            bail!("git {} failed in {}", args.join(" "), path.display());
        }
        Ok(())
    };
    if !path.join(".git").exists() {
        git(&["init", "-q"])?;
    }
    if std::process::Command::new("git").args(["rev-parse", "--verify", "-q", "HEAD"]).current_dir(&path).output()?.stdout.is_empty() {
        std::fs::write(path.join("README.md"), format!("# {name}\n\nThe code of an MROS research objective continued into R3: its experiment, its tests and its report. MROS made this project when you approved the continuation.\n"))?;
        git(&["add", "README.md"])?;
        git(&["commit", "-q", "-m", "MROS: the project R3's continuation made"])?;
    }
    let project = state.store.insert_project(name, &path.to_string_lossy())?;
    std::fs::create_dir_all(crate::paths::artifacts_dir(&project.id)).ok();
    state.emit("project", &project);
    Ok(project)
}

/// Records the continuation an approved card covers, once. Its subject, computed again now, must
/// be exactly what was approved: a member's version, the plan's end or R2's chain changed since
/// makes it stale, and nothing is continued. Then its project is made, the plan continues at R3's
/// first stage, and R2's inferences in its chain are queued for the inference judge.
pub fn apply(state: &Shared, approval: &Approval) -> Result<Value> {
    let root_id = approval.subject["objective"].as_str().context("the card names no objective")?.to_string();
    let asked = json!({
        "usd": approval.subject["limits"]["usd"], "verifyUsd": approval.subject["limits"]["verifyUsd"],
        "assignments": approval.subject["limits"]["maxAssignments"].as_u64().unwrap_or(0).saturating_sub(approval.subject["r2"]["used"]["assignments"].as_u64().unwrap_or(0)),
        "agentMinutes": approval.subject["limits"]["wallClockMinutes"].as_u64().unwrap_or(0).saturating_sub(approval.subject["r2"]["used"]["agentMinutes"].as_u64().unwrap_or(0)),
        "runs": approval.subject["limits"]["maxRuns"].as_u64().unwrap_or(0).saturating_sub(approval.subject["r2"]["used"]["runs"].as_u64().unwrap_or(0)),
        "experiments": approval.subject["limits"]["maxExperiments"].as_u64().unwrap_or(0).saturating_sub(approval.subject["r2"]["used"]["experiments"].as_u64().unwrap_or(0)),
        "literatureQueries": approval.subject["limits"]["literatureQueries"].as_u64().unwrap_or(0).saturating_sub(approval.subject["r2"]["used"]["literatureQueries"].as_u64().unwrap_or(0)),
        "expiresInHours": ((approval.subject["expiresAt"].as_i64().unwrap_or(0) - approval.created_at) as f64 / super::hour_ms() as f64).round(),
    });
    let (_, _, mut subject, _, _) = request(state, &root_id, &asked)?;
    // Its expiry is the card's, as approved: the hour it was asked plus its hours.
    subject["expiresAt"] = approval.subject["expiresAt"].clone();
    if crate::approvals::subject_sha(&subject) != approval.subject_sha256 {
        bail!("since this card was made, what it would continue changed (a member's version, R2's chain, or its usage), so nothing was continued. Ask again");
    }
    let project = project(state, subject["project"]["name"].as_str().unwrap_or_default())?;
    let approval = crate::approvals::consume(state, &approval.id, KIND, &approval.subject_sha256)?;
    let mut body = subject.clone();
    body["project"] = json!({ "id": project.id, "name": project.name });
    let (id, at) = (new_id("mc"), now_ms());
    let mandate_id = subject["mandate"].as_str().unwrap_or_default().to_string();
    let signature = crate::integrity::sign(&state.secrets, &payload(&id, &mandate_id, &root_id, &body, &approval.id, at))?;
    let tickets = state.store.write(|tx| {
        tx.execute(
            "INSERT INTO mandate_continuations (id, mandate_id, root_id, body, approval_id, at, signature) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            rusqlite::params![id, mandate_id, root_id, body.to_string(), approval.id, at, signature],
        )?;
        let tree = db::tree(tx, &root_id)?;
        for t in &tree {
            let ids = EventIds { ticket_id: Some(t.id.clone()), approval_id: Some(approval.id.clone()), correlation_id: Some(root_id.clone()), ..Default::default() };
            insert_event(tx, "objective-continued", "you", &ids, &json!({ "continuation": id, "plan": body["plan"], "project": body["project"]["name"] }), Some(at), None)?;
        }
        super::research_plan::continued(state, tx, &root_id, &id)?;
        crate::judge::queue_inferences(state, tx, &root_id)?;
        Ok(tree.into_iter().map(|t| t.id).collect::<Vec<_>>())
    })?;
    for t in &tickets {
        super::emit_ticket(state, t);
    }
    super::notify();
    // The judgments it queued: its claim judge takes them now. With none to wait for, R3's plan
    // takes its first step at once (R3.7).
    crate::judge::notify();
    if let Err(e) = super::research_plan::step(state, &root_id) {
        eprintln!("mros: engine: research plan of {root_id}: {e:#}");
    }
    Ok(json!({ "continuation": id, "objective": root_id, "project": body["project"] }))
}

/// A mandate's continuation, as its tickets' views show it.
pub fn view(state: &Shared, conn: &Connection, mandate_id: &str) -> Result<Value> {
    Ok(match of(state, conn, mandate_id)? {
        Some((c, ok)) => {
            let renewed = renewals(state, conn, &c.id)?;
            let shown: Vec<Value> = renewed.iter().map(|(r, ok)| json!({ "id": r.id, "approval": r.approval_id, "expiresAt": r.expires_at, "previousExpiresAt": r.previous_expires_at, "at": r.at, "verified": ok })).collect();
            let expires = renewed.last().map(|(r, _)| json!(r.expires_at)).unwrap_or_else(|| c.body["expiresAt"].clone());
            json!({ "id": c.id, "approval": c.approval_id, "plan": c.body["plan"], "project": c.body["project"], "limits": c.body["limits"], "expiresAt": expires, "r2": c.body["r2"], "at": c.at, "verified": ok && renewed.iter().all(|(_, ok)| *ok), "renewals": shown })
        }
        None => Value::Null,
    })
}

/// A continuation MROS stopped before applying (approved, with no record): applied now.
pub fn recover(state: &Shared) -> Result<usize> {
    let mut n = 0;
    for a in state.store.approvals_of_kind(KIND)?.into_iter().filter(|a| a.status == "approved") {
        let root = a.subject["objective"].as_str().unwrap_or_default().to_string();
        let done = state.store.read(|c| Ok(c.query_row("SELECT COUNT(*) FROM mandate_continuations WHERE root_id = ?1", [&root], |r| r.get::<_, i64>(0))?))? > 0;
        if !done && apply(state, &a).is_ok() {
            n += 1;
        }
    }
    // A renewal you approved that MROS stopped before recording: recorded now.
    for a in state.store.approvals_of_kind(RENEWAL_KIND)?.into_iter().filter(|a| a.status == "approved") {
        let done = state.store.read(|c| Ok(c.query_row("SELECT COUNT(*) FROM continuation_renewals WHERE approval_id = ?1", [&a.id], |r| r.get::<_, i64>(0))?))? > 0;
        if !done && renew(state, &a).is_ok() {
            n += 1;
        }
    }
    Ok(n)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A continuation folds in where the mandate is read: its card pays, its plan, team, limits,
    /// expiry, effects, project and inference aspect hold; R2's own plan and judge stay beside.
    #[test]
    fn a_continuation_folds_into_the_mandate_and_its_card_pays() {
        let mut m = Mandate {
            id: "md_1".into(), approval_id: "appr_r2".into(), policy_id: "pol".into(), created_at: 0, expires_at: Some(10), signature: String::new(),
            body: json!({ "limits": { "usd": 55.0, "verifyUsd": 10.0 }, "team": [ { "profileId": "h3" } ], "effects": ["literature:openalex"], "projectId": null, "judge": { "model": "w", "promptSha256": "x" }, "research": { "plan": "mros-research/1", "templates": { "survey": "…" } } }),
        };
        let c = Continuation {
            id: "mc_1".into(), mandate_id: "md_1".into(), root_id: "tk_r".into(), approval_id: "appr_r3".into(), at: 5, signature: String::new(),
            body: json!({ "plan": "mros-research-r3/1", "templates": { "r3-repair": "…" }, "templatesSha256": "d", "roles": { "engineer": "experimental-engineer" }, "team": [ { "profileId": "h3" }, { "profileId": "paper-author" } ], "limits": { "usd": 35.0, "verifyUsd": 10.0, "maxExperiments": 20 }, "expiresAt": 99, "effects": ["literature:openalex", "start-run:local"], "project": { "id": "proj_r3", "name": "r3-x" }, "inference": { "promptVersion": "mros-inference-judge/1" }, "r2": { "design": "rr_d" } }),
        };
        apply_to(&mut m, &c);
        assert_eq!((m.approval_id.as_str(), m.expires_at), ("appr_r3", Some(99)), "its card pays, until its expiry");
        assert_eq!(m.body["limits"]["usd"], 35.0);
        assert_eq!(super::super::Limits::of(&m).max_experiments, 20, "its experiments allowed, stated");
        assert!(super::super::agent::allows(&m, "start-run:local"));
        assert_eq!((m.body["projectId"].as_str(), m.body["team"].as_array().unwrap().len()), (Some("proj_r3"), 2));
        assert_eq!(m.body["judge"]["inference"]["promptVersion"], "mros-inference-judge/1");
        assert!(m.body["judge"]["promptSha256"] == "x" && m.body["research"]["plan"] == "mros-research/1" && m.body["research"]["templates"]["survey"] == "…", "R2's own plan and judge stay as approved");
        assert!(m.body["research"]["r3"]["plan"] == "mros-research-r3/1" && m.body["research"]["r3"]["r2"]["design"] == "rr_d", "{}", m.body);
        assert_eq!(project_name("tk_4ed54e12257c4ca29b813d837e4e89ed"), "r3-4ed54e12257c");
    }

    /// Only a plan that ended at a reviewed design is continued: never one still running, nor one
    /// that ended otherwise; its newest end counts.
    #[test]
    fn only_a_plan_ended_at_a_reviewed_design_is_continued() {
        let step = |kind: &str, outcome: &str| json!({ "kind": kind, "detail": { "outcome": outcome } });
        let err = |log: &[Value]| format!("{:#}", continuable(log).unwrap_err());
        assert!(err(&[step("stage", ""), step("chosen", "")]).contains("hasn't ended"));
        assert!(err(&[step("stage", ""), step("ended", "every-hypothesis-withdrawn")]).contains("ended every-hypothesis-withdrawn"));
        assert!(err(&[step("ended", "reviewed-design"), step("continued", ""), step("ended", "documented-result")]).contains("ended documented-result"));
        assert_eq!(continuable(&[step("stage", ""), step("ended", "reviewed-design")]).unwrap()["detail"]["outcome"], "reviewed-design");
    }
}

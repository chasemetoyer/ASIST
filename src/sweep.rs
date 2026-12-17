//! R3.4: an agent's experiment swept on Modal. Its arms × seeds are split into shards, each run
//! in a Modal Sandbox of its own, in parallel, under a card of its own (`modal-sweep`) that only
//! you approve, with presence.
//!
//! MROS vouches for provenance: the commit that ran (uploaded as that commit's files, `git
//! archive`, never a working tree), the Sandbox spec, the seeds, each shard's log as MROS's
//! launcher kept it, and the values parsed from those logs into a signed results table. It
//! doesn't vouch that the code computes its metric correctly: that is the code review's (R3.7).
//!
//! An agent may ask only for a pilot. A confirmatory sweep's card is made by MROS from the
//! design you approved (R3.7), never by an agent (your correction 3: no full sweep before a sound
//! design), and its seeds may never overlap its objective's pilots' (`overlap`).
use crate::server::Shared;
use crate::store::{Approval, Experiment, Run};
use anyhow::{bail, Context, Result};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

pub const APPROVAL_KIND: &str = "modal-sweep";
/// A result line, one metric a line: `MROS-RESULT {"arm": "<arm>", "seed": <n>, "metric": "<name>", "value": <number>}`.
pub const RESULT_PREFIX: &str = "MROS-RESULT ";
pub const MAX_SHARDS: usize = 400;
pub const MAX_ARMS: usize = 64;
pub const MAX_SEEDS: u64 = 10_000;
pub const MAX_PARALLEL: u64 = 100;
/// The most of a shard's output its launcher keeps; past it, the log says so and keeps no more.
pub const SHARD_LOG_BYTES: u64 = 8 << 20;
/// The most a sweep's code may be, as its commit's files.
const MAX_SOURCE_BYTES: u64 = 64 << 20;
const MAX_SOURCE_FILES: usize = 5_000;

/// Arms and metrics are plain names: an arm travels to its Sandbox as a variable.
fn plain(s: &str) -> bool {
    !s.is_empty() && s.len() <= 64 && s.chars().all(|c| c.is_ascii_alphanumeric() || "-_.=".contains(c))
}

/// A sweep's shards: each arm's seeds in ranges of `per`, arm by arm, numbered from 1.
pub fn shard_plan(arms: &[String], from: u64, to: u64, per: u64) -> Vec<Value> {
    let mut out = vec![];
    for arm in arms {
        let mut a = from;
        while a <= to {
            let b = a.saturating_add(per.max(1) - 1).min(to);
            out.push(json!({ "shard": out.len() + 1, "arm": arm, "from": a, "to": b }));
            a = b + 1;
        }
    }
    out
}

/// Whether two sets of seed ranges share a seed: a confirmatory sweep's never may with its
/// objective's pilots' (your correction 3).
pub fn overlap(a: &[(u64, u64)], b: &[(u64, u64)]) -> bool {
    a.iter().any(|(x1, x2)| b.iter().any(|(y1, y2)| x1 <= y2 && y1 <= x2))
}

/// What a sweep may cost at most: each shard's Sandbox for its whole timeout at Modal's published
/// rates (`modal::estimate`), summed. A shard is never relaunched, so no sweep costs more in
/// Sandbox time. The ceiling rounds it up to the cent.
pub fn estimate(spec: &crate::modal::Spec, shards: usize) -> Value {
    let one = crate::modal::estimate(spec);
    let per = one["worstCaseUsd"].as_f64().unwrap_or(0.0);
    let total = per * shards as f64;
    json!({
        "perShardWorstUsd": per, "shards": shards, "worstCaseUsd": total, "ceilingUsd": ((total * 100.0).ceil() / 100.0).max(0.01),
        "perSecondUsd": one["perSecondUsd"], "ratesSource": crate::modal::RATES_SOURCE, "ratesChecked": crate::modal::RATES_CHECKED,
        "note": "Each shard's worst case is its Sandbox's CPU and memory at 3× list for its whole timeout. Image builds and uploads aren't Sandbox time and may add cost. MROS never relaunches a shard: running one again needs a card of its own.",
    })
}

/// What is asked: the experiment's arms and seeds, how many seeds a shard, how many Sandboxes at
/// once, its phase, and each Sandbox's spec.
#[derive(Debug, Clone)]
pub struct Asked {
    pub arms: Vec<String>,
    pub seeds: (u64, u64),
    pub per_shard: u64,
    pub parallel: u64,
    pub phase: String,
    pub spec: crate::modal::Spec,
}

/// A request's body, checked: arms (a list, or names separated by commas), seeds (`"1-120"` or
/// `{from, to}`), `perShard`, `parallel`, `phase`, and its Sandbox (`cpu`, `memoryMiB`,
/// `timeoutSeconds`, `python`). Network blocked, Python's standard library only, no GPU, as
/// pre-registered: anything else is refused.
pub fn asked_of(body: &Value) -> Result<Asked> {
    let arms: Vec<String> = match &body["arms"] {
        Value::Array(a) => a.iter().filter_map(Value::as_str).map(|s| s.trim().to_string()).collect(),
        Value::String(s) => s.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect(),
        _ => vec![],
    };
    if arms.is_empty() || arms.len() > MAX_ARMS {
        bail!("a sweep names 1 to {MAX_ARMS} arms");
    }
    if let Some(bad) = arms.iter().find(|a| !plain(a)) {
        bail!("{} isn't an arm's name: letters, digits and - _ . = only, at most 64", crate::harness_registry::shown(bad));
    }
    if arms.iter().collect::<BTreeSet<_>>().len() != arms.len() {
        bail!("an arm is named twice");
    }
    let seeds = match &body["seeds"] {
        Value::String(s) => {
            let (a, b) = s.split_once('-').context("seeds are a range, `1-120`")?;
            (a.trim().parse::<u64>().context("a seed is a whole number")?, b.trim().parse::<u64>().context("a seed is a whole number")?)
        }
        v => (v["from"].as_u64().context("seeds are a range, `1-120`")?, v["to"].as_u64().context("seeds are a range, `1-120`")?),
    };
    if seeds.0 > seeds.1 || seeds.1 - seeds.0 + 1 > MAX_SEEDS {
        bail!("seeds run from one to a later one, at most {MAX_SEEDS} of them");
    }
    // A whole number, however it was written (`2` or `2.0`); a fraction is refused below.
    let whole = |k: &str| -> Option<u64> { body[k].as_u64().or_else(|| body[k].as_f64().filter(|v| v.fract() == 0.0 && *v >= 0.0).map(|v| v as u64)) };
    for k in ["perShard", "parallel", "timeoutSeconds", "memoryMiB"] {
        if !body[k].is_null() && whole(k).is_none() {
            bail!("{k} is a whole number");
        }
    }
    let per_shard = whole("perShard").unwrap_or(10);
    let parallel = whole("parallel").unwrap_or(10);
    if per_shard == 0 || !(1..=MAX_PARALLEL).contains(&parallel) {
        bail!("a shard holds at least one seed, and 1 to {MAX_PARALLEL} Sandboxes run at once");
    }
    let phase = body["phase"].as_str().unwrap_or("pilot").to_string();
    if !["pilot", "confirmatory"].contains(&phase.as_str()) {
        bail!("a sweep is a pilot or confirmatory");
    }
    let modal = json!({ "modal": {
        "cpu": body["cpu"].as_f64().unwrap_or(1.0), "memoryMiB": whole("memoryMiB").unwrap_or(1024),
        "timeoutSeconds": whole("timeoutSeconds").unwrap_or(900), "python": body["python"].as_str().unwrap_or("3.12"),
    } });
    let spec = crate::modal::spec_from_config(&modal)?;
    let n = shard_plan(&arms, seeds.0, seeds.1, per_shard).len();
    if n > MAX_SHARDS {
        bail!("that is {n} shards, more than a sweep's {MAX_SHARDS}: put more seeds in a shard");
    }
    Ok(Asked { arms, seeds, per_shard, parallel, phase, spec })
}

/// How long a sweep may take: its shards in waves of `parallel`, each up to its timeout, and
/// Modal's build allowance.
pub fn wall_clock_seconds(shards: usize, parallel: u64, timeout: u64) -> u64 {
    (shards as u64).div_ceil(parallel.max(1)) * timeout + crate::modal::BUILD_ALLOWANCE.as_secs()
}

/// Every sweep card: its subject and its status, a pending one past its time read as expired.
pub(crate) fn cards(c: &rusqlite::Connection) -> Result<Vec<(Value, String)>> {
    let now = crate::store::now_ms();
    let mut st = c.prepare("SELECT subject, status, expires_at FROM approvals WHERE kind = ?1")?;
    let rows = st.query_map([APPROVAL_KIND], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?)))?.collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows.into_iter().map(|(s, status, expires)| (serde_json::from_str(&s).unwrap_or(Value::Null), if status == "pending" && expires <= now { "expired".into() } else { status })).collect())
}

/// The seeds of an objective's pilot sweeps, from their cards (approved or used): what a
/// confirmatory sweep's seeds may never overlap.
#[allow(dead_code)] // Unused: R3.7's design card checks seeds against the pilots that ran (`r3_plan`).
pub fn pilot_seeds(state: &Shared, root_id: &str) -> Result<Vec<(u64, u64)>> {
    Ok(state
        .store
        .read(cards)?
        .into_iter()
        .filter(|(s, status)| s["rootId"] == root_id && s["phase"] == "pilot" && matches!(status.as_str(), "approved" | "consumed"))
        .filter_map(|(s, _)| Some((s["seeds"]["from"].as_u64()?, s["seeds"]["to"].as_u64()?)))
        .collect())
}

/// A commit's files, never a working tree, written under `dest` (or, without one, only checked):
/// regular files only, within limits, each scanned for what looks like a credential (named by its
/// file and rule, never its value). Returns their count and size.
pub fn archive(repo: &Path, commit: &str, dest: Option<&Path>) -> Result<(usize, u64)> {
    if commit.len() < 7 || !commit.chars().all(|c| c.is_ascii_hexdigit()) {
        bail!("{} isn't a commit", crate::harness_registry::shown(commit));
    }
    let out = std::process::Command::new("git").args(["archive", "--format=tar", commit]).current_dir(repo).output().context("git couldn't be run")?;
    if !out.status.success() {
        bail!("commit {} isn't in its workspace", &commit[..12.min(commit.len())]);
    }
    if let Some(dest) = dest {
        std::fs::create_dir_all(dest)?;
    }
    let (mut files, mut bytes) = (0usize, 0u64);
    let mut found: Vec<String> = vec![];
    let mut archive = tar::Archive::new(std::io::Cursor::new(out.stdout));
    for entry in archive.entries()? {
        let mut entry = entry?;
        let kind = entry.header().entry_type();
        if kind.is_dir() || kind == tar::EntryType::XGlobalHeader {
            continue;
        }
        if !kind.is_file() {
            bail!("its commit holds {}, which isn't a regular file: a sweep uploads files only", entry.path()?.display());
        }
        let rel = entry.path()?.into_owned();
        if rel.components().any(|c| !matches!(c, std::path::Component::Normal(_))) {
            bail!("its commit holds a path outside its folder");
        }
        files += 1;
        bytes += entry.size();
        if files > MAX_SOURCE_FILES || bytes > MAX_SOURCE_BYTES {
            bail!("its commit is more than {MAX_SOURCE_FILES} files or {} MiB", MAX_SOURCE_BYTES >> 20);
        }
        let mut content = vec![];
        std::io::Read::read_to_end(&mut entry, &mut content)?;
        if let Ok(text) = std::str::from_utf8(&content) {
            for f in crate::scan::builtin(text) {
                found.push(format!("{} ({})", rel.display(), f.rule));
            }
        }
        if let Some(dest) = dest {
            let to = dest.join(&rel);
            std::fs::create_dir_all(to.parent().context("a file has no folder")?)?;
            std::fs::write(&to, &content)?;
        }
    }
    if !found.is_empty() {
        found.sort();
        found.dedup();
        bail!("its commit holds what looks like a credential, which would go to Modal: {}", found.join(", "));
    }
    Ok((files, bytes))
}

/// When the launcher stops a sweep: a minute before MROS's own hard stop (its run's wall clock),
/// so every shard's record is written. Debug builds only: `MROS_TEST_SWEEP_WALL_SECONDS` sooner,
/// so tests reach it.
fn launcher_wall(run_wall: u64) -> u64 {
    let test = if cfg!(debug_assertions) { std::env::var("MROS_TEST_SWEEP_WALL_SECONDS").ok().and_then(|v| v.parse().ok()) } else { None };
    test.unwrap_or_else(|| run_wall.saturating_sub(60).max(30))
}

fn shell_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

/// A sweep's card: title, detail, subject, estimate, expected and ceiling.
pub fn card(experiment: &Experiment, root_id: &str, ticket_id: Option<&str>, commit: &str, asked: &Asked) -> (String, String, Value, Value, f64, f64) {
    let shards = shard_plan(&asked.arms, asked.seeds.0, asked.seeds.1, asked.per_shard);
    let estimate = estimate(&asked.spec, shards.len());
    let wall = wall_clock_seconds(shards.len(), asked.parallel, asked.spec.timeout_seconds);
    let (worst, ceiling) = (estimate["worstCaseUsd"].as_f64().unwrap_or(0.0), estimate["ceilingUsd"].as_f64().unwrap_or(0.01));
    let seeds = asked.seeds.1 - asked.seeds.0 + 1;
    let subject = json!({
        "experimentId": experiment.id, "projectId": experiment.project_id, "rootId": root_id, "ticketId": ticket_id,
        "commit": commit, "command": experiment.command, "arms": asked.arms, "seeds": { "from": asked.seeds.0, "to": asked.seeds.1 },
        "perShard": asked.per_shard, "shards": shards, "parallel": asked.parallel, "phase": asked.phase, "spec": asked.spec,
        "wallClockSeconds": wall, "resultLine": format!("{RESULT_PREFIX}{{\"arm\": …, \"seed\": …, \"metric\": …, \"value\": …}}"), "ceilingUsd": ceiling,
    });
    let phase = if asked.phase == "pilot" {
        " A pilot: its results are exploratory, reported as such, and kept apart from any confirmatory sweep, whose seeds may never overlap these."
    } else {
        " Confirmatory: its seeds overlap none of its objective's pilots'."
    };
    let detail = format!(
        "`{}` at commit {} of its ticket's branch, uploaded as that commit's files (never a working tree), scanned for credentials with none found. \
         {} arm{} ({}) × {} seed{} ({} to {}): {} shards of up to {} seeds, at most {} at once, each in a Sandbox of its own: {} CPU, {} MiB, at most {} s, network blocked, Python {} standard library only, no secret. \
         Each shard gets its arm and seeds as MROS_SWEEP_ARM and MROS_SWEEP_SEEDS, and reports each value as a line `{RESULT_PREFIX}{{…}}`: MROS records those lines only, from its own logs, and a seed with none as censored, saying why. \
         Worst case ${worst:.2} (each shard's whole timeout at Modal's Sandbox rates, 3× list), ceiling ${ceiling:.2}; image builds and uploads may add cost. It stops at {} minutes, and no shard is relaunched. It counts as one of its mandate's runs.{phase}",
        experiment.command,
        &commit[..12.min(commit.len())],
        asked.arms.len(),
        if asked.arms.len() == 1 { "" } else { "s" },
        asked.arms.join(", "),
        seeds,
        if seeds == 1 { "" } else { "s" },
        asked.seeds.0,
        asked.seeds.1,
        shards.len(),
        asked.per_shard,
        asked.parallel,
        asked.spec.cpu,
        asked.spec.memory_mib,
        asked.spec.timeout_seconds,
        asked.spec.python,
        wall.div_ceil(60),
    );
    let title = format!("Sweep {} on Modal ({}): {} arms × {} seeds in {} Sandboxes", experiment.slug, asked.phase, asked.arms.len(), seeds, shards.len());
    (title, detail, subject, estimate, worst, ceiling)
}

/// R3.4: `orx exp sweep`: a pilot of an experiment its ticket made, at its branch's last commit,
/// committed, as a card asking you. At most one pending a ticket, and within its mandate's runs.
/// The ticket then waits for your decision on it (recorded as `orx exp wait` records a run's).
pub async fn request_for_ticket(state: &Shared, g: &crate::agent_api::Grant, e: &Experiment, body: &Value) -> Result<Approval> {
    let asked = asked_of(body)?;
    if asked.phase != "pilot" {
        bail!("an agent may ask only for a pilot: a confirmatory sweep's card is made by MROS from the design you approved, never by an agent");
    }
    let origin = crate::agent_experiments::origin_of(state, e)?.context("a sweep runs an experiment its ticket made")?;
    if origin["ticket"] != g.ticket_id.as_str() {
        bail!("experiment {} was made by another ticket", e.id);
    }
    let ws = PathBuf::from(origin["workspace"].as_str().unwrap_or_default());
    let branch = origin["branch"].as_str().unwrap_or_default();
    if crate::agent_experiments::uncommitted(&ws, branch).await {
        bail!("{branch} has uncommitted changes: commit first. A sweep runs the branch's last commit; uncommitted files never run");
    }
    let commit = crate::workspaces::rev(&ws, &format!("refs/heads/{branch}")).await.with_context(|| format!("the branch {branch} is not in your workspace"))?;
    // Its code, checked now as it will be uploaded: a commit holding a credential is refused here.
    archive(&ws, &commit, None)?;
    let (title, detail, subject, estimate, expected, ceiling) = state.store.read(|c| {
        let (_, t, m) = crate::engine::agent::scope(state, c, g)?;
        let limit = crate::engine::Limits::of(&m).max_runs;
        let all = cards(c)?;
        // A sweep counts as one run: those asked for, approved or used, and its objective's runs.
        let sweeps = all.iter().filter(|(s, status)| s["rootId"] == t.root_id.as_str() && matches!(status.as_str(), "pending" | "approved" | "consumed")).count() as u64;
        if crate::engine::db::runs_requested(c, &t.root_id)? as u64 + sweeps >= limit {
            bail!("its mandate's limit of {limit} runs was reached");
        }
        if all.iter().any(|(s, status)| status == "pending" && s["ticketId"] == t.id.as_str()) {
            bail!("this ticket already asked for a sweep that waits for you");
        }
        Ok(card(e, &t.root_id, Some(&t.id), &commit, &asked))
    })?;
    let approval = state.store.insert_approval(APPROVAL_KIND, &title, &detail, &subject, &crate::approvals::subject_sha(&subject), &estimate, expected, ceiling, &format!("ticket:{}", g.ticket_id), crate::approvals::PENDING_TTL_MS)?;
    state.emit("approval", &approval);
    // The ticket waits for your decision on it.
    state.store.write(|tx| {
        let (a, t, _) = crate::engine::agent::scope(state, tx, g)?;
        crate::engine::db::set_wait(tx, &a.id, &t.id, &json!({ "kind": "human", "approvalId": approval.id }), crate::store::now_ms())?;
        let ids = crate::store::EventIds { approval_id: Some(approval.id.clone()), ..crate::engine::ticket_ids(&t) };
        crate::store::insert_event(tx, "sweep-requested", "agent", &ids, &json!({ "experiment": e.id, "commit": commit, "shards": subject["shards"].as_array().map(Vec::len), "phase": asked.phase, "ceilingUsd": ceiling }), None, None)?;
        Ok(())
    })?;
    Ok(approval)
}

/// R3.4: a sweep you approved, started at once: its card used, its commit's files written under
/// the run's folder, MROS's launcher and its plan beside them, and the run queued (on Modal, as
/// one run). Its Sandboxes get no secret: the Modal token is the launcher's own, never theirs.
pub fn start(state: &Shared, approval: &Approval) -> Result<Run> {
    let s = &approval.subject;
    let experiment = state.store.get_experiment(s["experimentId"].as_str().unwrap_or_default())?.context("its experiment is gone")?;
    let origin = crate::agent_experiments::origin_of(state, &experiment)?.context("a sweep runs an experiment an agent made")?;
    let ws = PathBuf::from(origin["workspace"].as_str().unwrap_or_default());
    let commit = s["commit"].as_str().unwrap_or_default();
    let run_id = crate::store::new_id("run");
    let run_dir = crate::paths::run_dir(&run_id);
    let source = run_dir.join("sweep-src");
    let (files, bytes) = archive(&ws, commit, Some(&source))?;
    // Used only now that its code is in hand: a card isn't spent on a commit that can't run.
    let approval = crate::approvals::consume(state, &approval.id, APPROVAL_KIND, &crate::approvals::subject_sha(s))?;
    let spec: crate::modal::Spec = crate::modal::spec_from_config(&json!({ "modal": s["spec"] }))?;
    let logs = run_dir.join("shards");
    std::fs::create_dir_all(&logs)?;
    let launcher = run_dir.join("mros_modal_launcher.py");
    std::fs::write(&launcher, crate::modal::LAUNCHER)?;
    let plan = json!({
        "command": s["command"], "python": spec.python, "cpu": spec.cpu, "memoryMiB": spec.memory_mib, "timeoutSeconds": spec.timeout_seconds,
        // A minute before MROS's own hard stop (its run's wall clock), so every shard's record is written.
        "shards": s["shards"], "parallel": s["parallel"], "wallClockSeconds": launcher_wall(s["wallClockSeconds"].as_u64().unwrap_or(0)), "source": source, "logs": logs, "logBytes": SHARD_LOG_BYTES,
    });
    let plan_path = run_dir.join("sweep.json");
    std::fs::write(&plan_path, serde_json::to_vec_pretty(&plan)?)?;
    let command = format!("modal run {} --sweep {}", shell_quote(&launcher.to_string_lossy()), shell_quote(&plan_path.to_string_lossy()));
    let manifest = json!({
        "schema": 1, "runId": run_id, "createdAt": crate::store::now_ms(), "cwd": run_dir,
        "experiment": { "id": experiment.id, "slug": experiment.slug, "title": experiment.title },
        "source": { "head": commit, "dirty": false, "uploaded": "git archive of its commit" },
        "sweep": {
            "approvalId": approval.id, "ceilingUsd": approval.max_usd, "rootId": s["rootId"], "ticketId": s["ticketId"], "phase": s["phase"],
            "arms": s["arms"], "seeds": s["seeds"], "shards": s["shards"].as_array().map(Vec::len), "parallel": s["parallel"],
            "spec": spec, "estimate": approval.estimate, "upload": { "files": files, "bytes": bytes },
            "launcherSha256": crate::gateway::sha256_hex(crate::modal::LAUNCHER.as_bytes()), "resultPrefix": RESULT_PREFIX,
        },
        "limits": { "wallClockSeconds": s["wallClockSeconds"] },
    });
    crate::runs::start_sweep(state, &experiment, &run_id, &run_dir, &command, commit, &manifest)
}

// ---------- results

/// One row of a sweep's results: a value parsed from a shard's log, or a seed with none (censored,
/// saying why). Signed and written once.
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Row {
    pub id: String,
    pub run_id: String,
    pub root_id: String,
    pub experiment_id: String,
    pub shard: i64,
    pub arm: String,
    pub seed: i64,
    /// `*` for a censored seed.
    pub metric: String,
    pub value: Option<f64>,
    pub censored: bool,
    pub why: Option<String>,
    pub phase: String,
    pub at: i64,
}

pub(crate) fn payload(r: &Row) -> String {
    format!(
        "sweep-result/1|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}",
        r.id, r.run_id, r.root_id, r.experiment_id, r.shard, r.arm, r.seed, r.metric, r.value.map(|v| format!("{v:e}")).unwrap_or_default(), r.censored, r.why.as_deref().unwrap_or(""), r.phase, r.at
    )
}

/// A result line, checked against its shard: its arm, a seed in its range, a plain metric name
/// and a finite number. Anything else is refused, saying why.
pub fn parse_line(line: &str, arm: &str, from: u64, to: u64) -> std::result::Result<(u64, String, f64), (Option<u64>, String)> {
    let Some(rest) = line.strip_prefix(RESULT_PREFIX) else { return Err((None, "not a result line".into())) };
    let v: Value = serde_json::from_str(rest.trim()).map_err(|_| (None, "its line isn't one JSON object".to_string()))?;
    let seed = v["seed"].as_u64();
    if v["arm"].as_str() != Some(arm) {
        return Err((seed, format!("it names arm {}, not its shard's {arm}", crate::harness_registry::shown(v["arm"].as_str().unwrap_or("none")))));
    }
    let Some(seed) = seed.filter(|s| (from..=to).contains(s)) else { return Err((None, format!("its seed isn't one of its shard's, {from} to {to}"))) };
    let Some(metric) = v["metric"].as_str().filter(|m| plain(m)) else { return Err((Some(seed), "its metric isn't a plain name".into())) };
    let Some(value) = v["value"].as_f64().filter(|x| x.is_finite()) else { return Err((Some(seed), "its value isn't a finite number".into())) };
    Ok((seed, metric.to_string(), value))
}

/// What one shard's log and its launcher's record of it give: its rows, and what was refused.
/// The first line for an arm, seed and metric counts; a later one is a duplicate, counted.
/// - **A shard that ended cleanly** (exit 0, not cut): each seed's values; a seed with no line that
///   counts is censored, saying why (its line was refused, or it wrote none).
/// - **One that didn't** (it never started, the sweep's wall clock cut it, it exited nonzero, or it
///   left no record): every seed censored, saying why, the values it printed kept beside as
///   recorded, never counted.
///
/// Its exit comes from its launcher's record, never from its log, which its code wrote.
pub fn shard_rows(shard: &Value, status: Option<&Value>, log: &str) -> (Vec<(u64, String, Option<f64>, Option<String>)>, usize, usize) {
    let (arm, from, to) = (shard["arm"].as_str().unwrap_or_default(), shard["from"].as_u64().unwrap_or(0), shard["to"].as_u64().unwrap_or(0));
    let mut seen: BTreeMap<(u64, String), f64> = BTreeMap::new();
    let mut refused_for: BTreeMap<u64, String> = BTreeMap::new();
    let (mut refused, mut duplicates) = (0usize, 0usize);
    for line in log.lines().filter(|l| l.starts_with(RESULT_PREFIX)) {
        match parse_line(line, arm, from, to) {
            Ok((seed, metric, value)) => {
                if seen.contains_key(&(seed, metric.clone())) {
                    duplicates += 1;
                } else {
                    seen.insert((seed, metric), value);
                }
            }
            Err((seed, why)) => {
                refused += 1;
                if let Some(s) = seed {
                    refused_for.entry(s).or_insert(why);
                }
            }
        }
    }
    let clean = status.is_some_and(|st| st["exit"].as_i64() == Some(0) && st["cut"] != true && st["notStarted"] != true && st["injected"].is_null());
    let why_missing = match status {
        None => "its shard left no record: its launcher ended before it".to_string(),
        // R3.9: stopped by MROS's launcher at your injection card (its id as the card has it).
        Some(st) if !st["injected"].is_null() => match st["injected"]["card"].as_str().filter(|c| !c.is_empty() && c.len() <= 64 && c.chars().all(|x| x.is_ascii_alphanumeric() || x == '_')) {
            Some(card) => format!("its shard was stopped mid-run on your card {card}: an injected obstacle"),
            None => "its shard was stopped mid-run on a card MROS can't name: an injected obstacle".to_string(),
        },
        Some(st) if st["notStarted"] == true => "its shard never started: the sweep's wall clock passed first".to_string(),
        Some(st) if st["cut"] == true => "its shard was cut at the sweep's wall clock".to_string(),
        Some(st) if st["exit"].as_i64() != Some(0) => match st["exit"].as_i64() {
            Some(code) => format!("its shard exited with status {code}"),
            None => "its shard ended without an exit status".to_string(),
        },
        Some(_) => "it wrote no result line".to_string(),
    };
    if !clean {
        let mut rows = vec![];
        for seed in from..=to {
            let mine: Vec<(String, f64)> = seen.iter().filter(|((s, _), _)| *s == seed).map(|((_, m), v)| (m.clone(), *v)).collect();
            if mine.is_empty() {
                rows.push((seed, "*".to_string(), None, Some(why_missing.clone())));
            }
            rows.extend(mine.into_iter().map(|(m, v)| (seed, m, Some(v), Some(why_missing.clone()))));
        }
        return (rows, refused, duplicates);
    }
    let mut rows: Vec<(u64, String, Option<f64>, Option<String>)> = seen.iter().map(|((s, m), v)| (*s, m.clone(), Some(*v), None)).collect();
    for seed in from..=to {
        if !seen.keys().any(|(s, _)| *s == seed) {
            let why = match refused_for.get(&seed) {
                Some(r) if why_missing == "it wrote no result line" => format!("its result line was refused: {r}"),
                _ => why_missing.clone(),
            };
            rows.push((seed, "*".to_string(), None, Some(why)));
        }
    }
    (rows, refused, duplicates)
}

/// R3.4: a sweep's results, recorded as its run ends (`runs::finish`), once: every shard's rows
/// from its log as MROS's launcher kept it, signed. A second call records nothing again.
pub fn after_run(state: &Shared, run: &Run) -> Result<Value> {
    let dir = PathBuf::from(run.run_dir.as_deref().context("a sweep's run has a folder")?);
    let plan: Value = serde_json::from_slice(&std::fs::read(dir.join("sweep.json"))?)?;
    let sweep = &run.manifest["sweep"];
    let (root, phase) = (sweep["rootId"].as_str().unwrap_or_default().to_string(), sweep["phase"].as_str().unwrap_or_default().to_string());
    let (mut rows, mut refused, mut duplicates) = (vec![], 0usize, 0usize);
    for shard in plan["shards"].as_array().into_iter().flatten() {
        let n = shard["shard"].as_u64().unwrap_or(0);
        let status: Option<Value> = std::fs::read(dir.join("shards").join(format!("{n}.json"))).ok().and_then(|b| serde_json::from_slice(&b).ok());
        let log = std::fs::read(dir.join("shards").join(format!("{n}.log"))).map(|b| String::from_utf8_lossy(&b[..b.len().min(SHARD_LOG_BYTES as usize)]).into_owned()).unwrap_or_default();
        let (r, x, d) = shard_rows(shard, status.as_ref(), &log);
        refused += x;
        duplicates += d;
        let at = crate::store::now_ms();
        for (seed, metric, value, why) in r {
            let mut row = Row {
                id: crate::store::new_id("sr"), run_id: run.id.clone(), root_id: root.clone(), experiment_id: run.experiment_id.clone(), shard: n as i64,
                arm: shard["arm"].as_str().unwrap_or_default().to_string(), seed: seed as i64, metric, value, censored: why.is_some(), why, phase: phase.clone(), at,
            };
            row.id = format!("sr_{}", crate::gateway::sha256_hex(format!("{}|{}|{}|{}", row.run_id, row.arm, row.seed, row.metric).as_bytes()).chars().take(24).collect::<String>());
            rows.push(row);
        }
    }
    let written = state.store.write(|tx| {
        let mut n = 0;
        for r in &rows {
            let signature = crate::integrity::sign(&state.secrets, &payload(r))?;
            n += tx.execute(
                "INSERT OR IGNORE INTO sweep_results (id, run_id, root_id, experiment_id, shard, arm, seed, metric, value, censored, why, phase, at, signature) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
                rusqlite::params![r.id, r.run_id, r.root_id, r.experiment_id, r.shard, r.arm, r.seed, r.metric, r.value, r.censored, r.why, r.phase, r.at, signature],
            )?;
        }
        Ok(n)
    })?;
    let censored = rows.iter().filter(|r| r.censored).count();
    let summary = json!({ "run": run.id, "rows": rows.len() - censored, "censored": censored, "refused": refused, "duplicates": duplicates, "written": written });
    if written > 0 {
        let _ = state.store.record_event("sweep-results", "mros", &crate::store::EventIds { run_id: Some(run.id.clone()), ..Default::default() }, &summary, None, None);
    }
    Ok(summary)
}

/// Each shard of a sweep's plan (numbered from 1, as its launcher numbers them) with the record its
/// launcher wrote of it, if any: its start and end, its exit, or that it was cut. I1.2: read for
/// its timing (spend's Modal estimate, the sweep view).
pub fn shard_records(dir: &Path) -> Vec<(u64, Option<Value>)> {
    let Some(plan) = std::fs::read(dir.join("sweep.json")).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok()) else { return vec![] };
    plan["shards"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|s| s["shard"].as_u64())
        .map(|n| (n, std::fs::read(dir.join("shards").join(format!("{n}.json"))).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok())))
        .collect()
}

/// A sweep's results, each with whether it verifies (a row changed outside MROS doesn't).
pub fn of_run(state: &Shared, run_id: &str) -> Result<Vec<(Row, bool)>> {
    state.store.read(|c| of_run_in(state, c, run_id))
}

/// R3.7: the same, on a connection already open (a plan's step holds one).
pub(crate) fn of_run_in(state: &Shared, c: &rusqlite::Connection, run_id: &str) -> Result<Vec<(Row, bool)>> {
    {
        let mut st = c.prepare("SELECT id, run_id, root_id, experiment_id, shard, arm, seed, metric, value, censored, why, phase, at, signature FROM sweep_results WHERE run_id = ?1 ORDER BY shard, seed, metric")?;
        let rows = st
            .query_map([run_id], |r| {
                Ok((
                    Row {
                        id: r.get(0)?, run_id: r.get(1)?, root_id: r.get(2)?, experiment_id: r.get(3)?, shard: r.get(4)?, arm: r.get(5)?, seed: r.get(6)?, metric: r.get(7)?,
                        value: r.get(8)?, censored: r.get(9)?, why: r.get(10)?, phase: r.get(11)?, at: r.get(12)?,
                    },
                    r.get::<_, String>(13)?,
                ))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows.into_iter().map(|(row, sig)| { let ok = crate::integrity::verify(&state.secrets, &payload(&row), Some(&sig)); (row, ok) }).collect())
    }
}

/// A sweep's results as the API gives them: each row with whether it verifies, and counts.
pub fn view(state: &Shared, run_id: &str) -> Result<Value> {
    let rows = of_run(state, run_id)?;
    let censored = rows.iter().filter(|(r, _)| r.censored).count();
    Ok(json!({
        "run": run_id, "values": rows.len() - censored, "censored": censored, "verified": rows.iter().all(|(_, ok)| *ok),
        "rows": rows.iter().map(|(r, ok)| { let mut v = serde_json::to_value(r).unwrap_or_default(); v["verified"] = json!(ok); v }).collect::<Vec<_>>(),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sweeps_shards_cover_each_arms_seeds_in_order() {
        let shards = shard_plan(&["a".into(), "b".into()], 1, 25, 10);
        let got: Vec<(u64, &str, u64, u64)> = shards.iter().map(|s| (s["shard"].as_u64().unwrap(), s["arm"].as_str().unwrap(), s["from"].as_u64().unwrap(), s["to"].as_u64().unwrap())).collect();
        assert_eq!(got, [(1, "a", 1, 10), (2, "a", 11, 20), (3, "a", 21, 25), (4, "b", 1, 10), (5, "b", 11, 20), (6, "b", 21, 25)]);
        assert!(overlap(&[(1, 20)], &[(20, 40)]) && !overlap(&[(1, 20)], &[(21, 140)]), "a confirmatory sweep's seeds never overlap its pilots'");
        assert_eq!(wall_clock_seconds(6, 4, 600), 2 * 600 + 15 * 60, "two waves of at most 600 s, and the build allowance");
    }

    #[test]
    fn a_sweeps_ceiling_is_every_shards_worst_case() {
        let spec = crate::modal::spec_from_config(&json!({ "modal": { "cpu": 1, "memoryMiB": 1024, "timeoutSeconds": 900 } })).unwrap();
        let e = estimate(&spec, 66);
        let one = crate::modal::estimate(&spec)["worstCaseUsd"].as_f64().unwrap();
        assert!((e["worstCaseUsd"].as_f64().unwrap() - 66.0 * one).abs() < 1e-12, "{e}");
        assert!(e["ceilingUsd"].as_f64().unwrap() >= e["worstCaseUsd"].as_f64().unwrap() && e["ceilingUsd"].as_f64().unwrap() - e["worstCaseUsd"].as_f64().unwrap() < 0.01, "{e}");
        assert!(e["note"].as_str().unwrap().contains("never relaunches a shard"));
    }

    #[test]
    fn a_sweep_is_asked_for_within_its_limits_only() {
        let ok = asked_of(&json!({ "arms": "k10,k64", "seeds": "1-20", "perShard": 5 })).unwrap();
        assert_eq!((ok.arms.len(), ok.seeds, ok.per_shard, ok.parallel, ok.phase.as_str(), ok.spec.network.as_str()), (2, (1, 20), 5, 10, "pilot", "blocked"));
        for (body, why) in [
            (json!({ "arms": [], "seeds": "1-2" }), "1 to 64 arms"),
            (json!({ "arms": ["a b"], "seeds": "1-2" }), "isn't an arm's name"),
            (json!({ "arms": ["a;rm"], "seeds": "1-2" }), "isn't an arm's name"),
            (json!({ "arms": ["a", "a"], "seeds": "1-2" }), "named twice"),
            (json!({ "arms": ["a"], "seeds": "9-2" }), "from one to a later one"),
            (json!({ "arms": ["a"], "seeds": "1-20000" }), "at most 10000"),
            (json!({ "arms": ["a"], "seeds": "1-2", "parallel": 0 }), "1 to 100 Sandboxes"),
            (json!({ "arms": ["a"], "seeds": "1-2", "phase": "final" }), "a pilot or confirmatory"),
            (json!({ "arms": ["a"], "seeds": "1-2", "timeoutSeconds": 999_999 }), "timeoutSeconds"),
            (json!({ "arms": ["a"], "seeds": "1-4000", "perShard": 1 }), "more than a sweep's 400"),
            (json!({ "arms": ["a"], "seeds": "1-4", "perShard": 1.5 }), "perShard is a whole number"),
        ] {
            let e = asked_of(&body).unwrap_err().to_string();
            assert!(e.contains(why), "{body}: {e}");
        }
    }

    #[test]
    fn a_result_line_counts_only_for_its_shards_arm_and_seeds() {
        let ok = parse_line(r#"MROS-RESULT {"arm": "k10", "seed": 3, "metric": "steps", "value": 44.5}"#, "k10", 1, 10).unwrap();
        assert_eq!(ok, (3, "steps".to_string(), 44.5));
        for (line, why) in [
            (r#"MROS-RESULT {"arm": "k64", "seed": 3, "metric": "steps", "value": 1}"#, "not its shard's k10"),
            (r#"MROS-RESULT {"arm": "k10", "seed": 11, "metric": "steps", "value": 1}"#, "isn't one of its shard's"),
            (r#"MROS-RESULT {"arm": "k10", "seed": 3, "metric": "a b", "value": 1}"#, "plain name"),
            (r#"MROS-RESULT {"arm": "k10", "seed": 3, "metric": "steps", "value": "1"}"#, "finite number"),
            (r#"MROS-RESULT {"arm": "k10", "seed": 3, "metric": "steps", "value": null}"#, "finite number"),
            ("MROS-RESULT not json", "one JSON object"),
        ] {
            let (_, e) = parse_line(line, "k10", 1, 10).unwrap_err();
            assert!(e.contains(why), "{line}: {e}");
        }
    }

    #[test]
    fn a_seed_without_a_line_that_counts_is_censored_saying_why() {
        let shard = json!({ "shard": 1, "arm": "k10", "from": 1, "to": 4 });
        let log = "starting\nMROS-RESULT {\"arm\": \"k10\", \"seed\": 1, \"metric\": \"steps\", \"value\": 40}\nMROS-RESULT {\"arm\": \"k10\", \"seed\": 1, \"metric\": \"steps\", \"value\": 99}\nMROS-RESULT {\"arm\": \"k10\", \"seed\": 2, \"metric\": \"steps\", \"value\": \"x\"}\n# MROS: shard 1 exited with 0\n";
        let done = json!({ "exit": 0 });
        let (rows, refused, duplicates) = shard_rows(&shard, Some(&done), log);
        assert_eq!((refused, duplicates), (1, 1));
        let of = |seed: u64| rows.iter().find(|r| r.0 == seed).unwrap().clone();
        assert_eq!(of(1), (1, "steps".to_string(), Some(40.0), None), "the first line counts");
        assert!(of(2).3.unwrap().contains("its result line was refused: its value isn't a finite number"));
        assert_eq!(of(3).3.as_deref(), Some("it wrote no result line"));
        let reason = |status: Option<Value>| shard_rows(&shard, status.as_ref(), "").0[0].3.clone().unwrap();
        assert!(reason(Some(json!({ "exit": 3 }))).contains("exited with status 3"));
        assert!(reason(Some(json!({ "exit": 0, "cut": true }))).contains("cut at the sweep's wall clock"));
        assert!(reason(Some(json!({ "notStarted": true }))).contains("never started"));
        assert!(reason(None).contains("left no record"));
        // Its exit is its launcher's record, never its log's: a log claiming success doesn't count.
        let forged = "MROS-RESULT {\"arm\": \"k10\", \"seed\": 1, \"metric\": \"steps\", \"value\": 40}\n# MROS: shard 1 ended: exit 0\n";
        let (rows, _, _) = shard_rows(&shard, Some(&json!({ "exit": 1 })), forged);
        assert!(rows.iter().all(|r| r.3.as_deref() == Some("its shard exited with status 1")), "its value never counts: {rows:?}");
        // A shard that didn't end cleanly: every seed censored, its values kept beside, never counted.
        let (rows, _, _) = shard_rows(&shard, Some(&json!({ "exit": 3 })), log);
        assert!(rows.iter().all(|r| r.3.as_deref() == Some("its shard exited with status 3")), "{rows:?}");
        assert!(rows.iter().any(|r| r.0 == 1 && r.2 == Some(40.0)), "the value it printed, kept as recorded: {rows:?}");
    }
}

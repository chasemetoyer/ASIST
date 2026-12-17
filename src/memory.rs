//! R1.6: improvement memory.
//!
//! Harness²'s improver keeps an experience library while it sweeps: for each task it adapts
//! on, the harness it adopted there and the lesson its own reflection drew (`EXPERIENCE.md`:
//! a cue, a lesson, its evidence and a confidence), which every later task's improver reads.
//! Each sweep starts it empty. MROS keeps what a TaskBench run's sweep wrote, per profile, so
//! a later run of the profile can start from it (R1.6b):
//! - **Signed and versioned.** Each run that wrote lessons makes one new version: the earlier
//!   version's entries with its own, an entry for the same turn and mode replacing the earlier
//!   one. A version is self-contained, hashed and signed; one changed outside MROS is named, and
//!   nothing is built on it.
//! - **With its sources.** Each entry names the run that wrote it, the turn and ticket it was
//!   written on, and its provenance: every turn and ticket it may carry something of. That is
//!   its own, and those of every entry seeded into the run that wrote it, whose context it was
//!   written in.
//! - **Development only.** An entry is credited to a run only when it is one of that run's
//!   development tasks, its selection succeeded with a lesson, and it isn't a seeded entry left
//!   as it came. Its files are read as data, never run on the Mac, and scanned for credentials.
//!   Held-out results, regressions and failed candidates are never part of it.

use crate::harness_registry::{Registry, Tree};
use crate::server::Shared;
use crate::store::{now_ms, EventIds};
use anyhow::{bail, Context, Result};
use rusqlite::OptionalExtension;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

/// The most of each lesson field kept (characters).
pub const FIELD_MAX_CHARS: usize = 2_000;

/// A turn and its ticket: what an entry was written on, or may carry something of.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
pub struct Source {
    pub turn: String,
    pub ticket: String,
}

/// One lesson, as MROS keeps it.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    /// Harness²'s recursion mode token (`agg`, `seq`): its library is per mode.
    pub mode: String,
    /// The task's name in the run that wrote it (`turn-…`).
    pub task: String,
    pub turn: String,
    pub ticket: String,
    /// Its ticket's title, as its task's prompt began.
    pub title: String,
    /// The run whose sweep wrote it.
    pub run: String,
    pub cue: String,
    pub lesson: String,
    pub evidence: String,
    pub confidence: String,
    /// Each file (`EXPERIENCE.md`, `harness/…`) by its SHA-256 in the registry's blobs.
    pub files: BTreeMap<String, String>,
    /// The fingerprint of its files, as its run's driver computed it.
    pub digest: String,
    /// Every turn and ticket it may carry something of, its own first.
    pub provenance: Vec<Source>,
}

impl Entry {
    /// Its key: one entry per turn and mode.
    pub fn key(&self) -> String {
        format!("{}/{}", self.mode, self.turn)
    }
}

/// One version of a profile's memory, as stored.
#[derive(Debug, Clone)]
pub struct Version {
    pub id: String,
    pub profile: String,
    pub parent: Option<String>,
    pub run: String,
    pub digest: String,
    pub body: String,
    pub at: i64,
    pub signature: String,
}

impl Version {
    pub fn entries(&self) -> Result<Vec<Entry>> {
        let body: Value = serde_json::from_str(&self.body).context("its body is not JSON")?;
        Ok(serde_json::from_value(body["entries"].clone()).context("its entries are malformed")?)
    }
}

fn payload(id: &str, profile: &str, parent: Option<&str>, run: &str, digest: &str, at: i64) -> String {
    format!("improvement-memory/1|{id}|{profile}|{}|{run}|{digest}|{at}", parent.unwrap_or(""))
}

fn verified(reg: &Registry, v: &Version) -> bool {
    crate::gateway::sha256_hex(v.body.as_bytes()) == v.digest && crate::integrity::verify(reg.secrets, &payload(&v.id, &v.profile, v.parent.as_deref(), &v.run, &v.digest, v.at), Some(&v.signature))
}

/// A profile's versions as stored, oldest first.
fn rows_of(c: &rusqlite::Connection, profile: &str) -> Result<Vec<Version>> {
    let mut st = c.prepare("SELECT id, profile_id, parent_id, run_id, digest, body, at, signature FROM improvement_memories WHERE profile_id = ?1 ORDER BY at, rowid")?;
    let rows = st
        .query_map([profile], |r| Ok(Version { id: r.get(0)?, profile: r.get(1)?, parent: r.get(2)?, run: r.get(3)?, digest: r.get(4)?, body: r.get(5)?, at: r.get(6)?, signature: r.get(7)? }))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

/// A profile's versions, oldest first, each with whether it verifies.
pub fn versions(reg: &Registry, profile: &str) -> Result<Vec<(Version, bool)>> {
    let rows = reg.store.read(|c| rows_of(c, profile))?;
    Ok(rows.into_iter().map(|v| {
        let ok = verified(reg, &v);
        (v, ok)
    }).collect())
}

/// A profile's memory now: its newest version, which must verify (one changed outside MROS
/// can't say what it holds, so nothing is built on it or seeded from it).
pub fn current(reg: &Registry, profile: &str) -> Result<Option<Version>> {
    match versions(reg, profile)?.pop() {
        None => Ok(None),
        Some((v, true)) => Ok(Some(v)),
        Some((v, false)) => bail!("its improvement memory {} doesn't verify: it was changed outside MROS", v.id),
    }
}

/// The lesson fields of an `EXPERIENCE.md` as Harness²'s library writes it (`- **cue**: …`),
/// each cut to `FIELD_MAX_CHARS`. A cue, a lesson and its evidence are required, as Harness²
/// requires them to keep an entry at all.
pub fn lesson_of(text: &str) -> Result<BTreeMap<&'static str, String>> {
    let mut out = BTreeMap::new();
    for field in ["cue", "lesson", "evidence", "confidence"] {
        let prefix = format!("- **{field}**:");
        if let Some(line) = text.lines().find(|l| l.starts_with(&prefix)) {
            let value: String = line[prefix.len()..].trim().chars().take(FIELD_MAX_CHARS).collect();
            if !value.is_empty() {
                out.insert(field, value);
            }
        }
    }
    if let Some(missing) = ["cue", "lesson", "evidence"].iter().find(|f| !out.contains_key(*f)) {
        bail!("its EXPERIENCE.md has no {missing}");
    }
    Ok(out)
}

/// A run's development task, as its manifest and request name it.
#[derive(Debug, Clone)]
pub struct Task {
    pub turn: String,
    pub ticket: String,
    pub title: String,
}

/// An entry a run's sweep wrote, judged creditable: not yet stored.
#[derive(Debug, Clone)]
pub struct Written {
    pub mode: String,
    pub task: String,
    pub source: Task,
    pub lesson: BTreeMap<&'static str, String>,
    pub files: Tree,
    pub digest: String,
}

/// Which of the entries a run's adoption record holds MROS credits to it, and each other one
/// with why: an entry must be one of the run's development tasks in one of its modes, hold
/// only its lesson and its harness, have a cue, a lesson and evidence, and hold nothing that
/// looks like a credential. One left exactly as it was seeded (`seeded`: mode/task → digest)
/// isn't this run's, and is passed over.
pub fn judge(entries: Vec<crate::harness_registry::LibraryEntry>, tasks: &BTreeMap<String, Task>, modes: &[String], seeded: &BTreeMap<String, String>) -> (Vec<Written>, Vec<Value>) {
    let (mut written, mut refused) = (vec![], vec![]);
    for (mode, task, files) in entries {
        let digest = crate::harness_registry::fingerprint(&files);
        let why = (|| -> Result<Option<Written>> {
            if !modes.contains(&mode) {
                bail!("its mode {} isn't one of this run's", crate::harness_registry::shown(&mode));
            }
            let Some(source) = tasks.get(&task) else {
                bail!("{} isn't one of this run's development tasks", crate::harness_registry::shown(&task));
            };
            if let Some(other) = files.keys().find(|p| p.as_str() != "EXPERIENCE.md" && !p.starts_with("harness/")) {
                bail!("it holds {}, which is neither its lesson nor its harness", crate::harness_registry::shown(other));
            }
            let text = files.get("EXPERIENCE.md").context("it has no EXPERIENCE.md")?;
            let lesson = lesson_of(&String::from_utf8_lossy(text))?;
            let mut rules: BTreeSet<String> = BTreeSet::new();
            for bytes in files.values() {
                rules.extend(crate::scan::scan(&String::from_utf8_lossy(bytes), true).into_iter().map(|f| f.rule));
            }
            if !rules.is_empty() {
                bail!("it holds what looks like a credential ({})", rules.into_iter().collect::<Vec<_>>().join(", "));
            }
            if seeded.get(&format!("{mode}/{task}")) == Some(&digest) {
                return Ok(None);
            }
            Ok(Some(Written { mode: mode.clone(), task: task.clone(), source: source.clone(), lesson, files: files.clone(), digest: digest.clone() }))
        })();
        match why {
            Ok(Some(w)) => written.push(w),
            Ok(None) => {}
            Err(e) => refused.push(json!({ "mode": mode, "task": task, "why": format!("{e:#}") })),
        }
    }
    (written, refused)
}

/// The entries of a profile's next version: the earlier version's, each replaced by a newly
/// written one for the same turn and mode, then the new ones, each with its provenance: its
/// own turn and ticket, then `inherited` (every turn and ticket of the entries seeded into the
/// run that wrote it).
pub fn merged(earlier: Vec<Entry>, mut added: Vec<Entry>, inherited: &[Source]) -> Vec<Entry> {
    for e in &mut added {
        let own = Source { turn: e.turn.clone(), ticket: e.ticket.clone() };
        let mut rest: BTreeSet<Source> = inherited.iter().cloned().collect();
        rest.remove(&own);
        e.provenance = std::iter::once(own).chain(rest).collect();
    }
    let replaced: BTreeSet<String> = added.iter().map(Entry::key).collect();
    earlier.into_iter().filter(|e| !replaced.contains(&e.key())).chain(added).collect()
}

/// Records the new version a run's written entries make, once per run: its files stored by
/// hash, its body hashed and signed, on the newest version as one transaction reads it (the
/// store's writes are serialized, so concurrent runs each build on the other). Returns its id,
/// or `None` when the run wrote nothing new (or its version was recorded already). Nothing is
/// built on an earlier version that doesn't verify.
pub fn record(reg: &Registry, profile: &str, run_id: &str, written: Vec<Written>, refused: &[Value], inherited: &[Source]) -> Result<Option<String>> {
    if written.is_empty() {
        return Ok(None);
    }
    let mut added = vec![];
    for w in written {
        let mut files = BTreeMap::new();
        for (path, bytes) in &w.files {
            files.insert(path.clone(), reg.blobs.put(bytes)?);
        }
        let field = |f: &str| w.lesson.get(f).cloned().unwrap_or_default();
        added.push(Entry {
            mode: w.mode, task: w.task, turn: w.source.turn, ticket: w.source.ticket, title: w.source.title, run: run_id.to_string(),
            cue: field("cue"), lesson: field("lesson"), evidence: field("evidence"), confidence: field("confidence"), files, digest: w.digest, provenance: vec![],
        });
    }
    let keys: Vec<String> = added.iter().map(Entry::key).collect();
    // Its parent read, merged and its row written in one transaction: two runs ending together
    // can't both build on the same parent, the later dropping the other's lessons.
    reg.store.write(|tx| {
        let done: Option<String> = tx.query_row("SELECT id FROM improvement_memories WHERE run_id = ?1", [run_id], |r| r.get(0)).optional()?;
        if done.is_some() {
            return Ok(None);
        }
        let parent = rows_of(tx, profile)?.pop();
        if let Some(p) = parent.as_ref().filter(|p| !verified(reg, p)) {
            bail!("its improvement memory {} doesn't verify: it was changed outside MROS", p.id);
        }
        let earlier = match &parent {
            Some(v) => v.entries()?,
            None => vec![],
        };
        let entries = merged(earlier, added, inherited);
        let parent_id = parent.as_ref().map(|v| v.id.clone());
        let body = serde_json::to_string(&json!({ "format": 1, "profile": profile, "parent": parent_id, "run": run_id, "entries": entries, "added": keys, "refused": refused }))?;
        let (id, at, digest) = (crate::store::new_id("mem"), now_ms(), crate::gateway::sha256_hex(body.as_bytes()));
        let signature = crate::integrity::sign(reg.secrets, &payload(&id, profile, parent_id.as_deref(), run_id, &digest, at))?;
        tx.execute(
            "INSERT INTO improvement_memories (id, profile_id, parent_id, run_id, digest, body, at, signature) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            rusqlite::params![id, profile, parent_id, run_id, digest, body, at, signature],
        )?;
        Ok(Some(id))
    })
}

// ---------- R1.6b: seeding a run

/// One version by its id, verified.
pub fn version_by_id(reg: &Registry, id: &str) -> Result<Version> {
    let v = reg.store.read(|c| {
        Ok(c.query_row("SELECT id, profile_id, parent_id, run_id, digest, body, at, signature FROM improvement_memories WHERE id = ?1", [id], |r| {
            Ok(Version { id: r.get(0)?, profile: r.get(1)?, parent: r.get(2)?, run: r.get(3)?, digest: r.get(4)?, body: r.get(5)?, at: r.get(6)?, signature: r.get(7)? })
        })
        .optional()?)
    })?;
    let v = v.with_context(|| format!("improvement memory {} is gone", crate::harness_registry::shown(id)))?;
    if !verified(reg, &v) {
        bail!("improvement memory {} doesn't verify: it was changed outside MROS", v.id);
    }
    Ok(v)
}

/// A task a run evaluates: its turn, its ticket, its role (`heldOut`, `regression`) and its
/// title.
pub type Evaluated = (String, String, &'static str, String);

/// Which entries of a memory a run is seeded with, and each other one with why. An entry whose
/// provenance shares a turn or a ticket with a task the run evaluates (held out, or for
/// regression) is left out: what it carries could reach the improver. So is one for a mode the
/// run doesn't use, whose library it has none of.
pub fn seed_of(entries: &[Entry], evaluated: &[Evaluated], modes: &[String]) -> (Vec<Entry>, Vec<Value>) {
    let (mut seeded, mut dropped) = (vec![], vec![]);
    for e in entries {
        let why = if !modes.contains(&e.mode) {
            Some(format!("it is for Harness²'s {} mode, which this run doesn't use", e.mode))
        } else {
            e.provenance.iter().enumerate().find_map(|(i, s)| {
                evaluated.iter().find(|(turn, ticket, _, _)| &s.turn == turn || (!s.ticket.is_empty() && &s.ticket == ticket)).map(|(turn, _, role, title)| {
                    let task = format!("“{title}” ({turn})");
                    let what = match (i == 0, &s.turn == turn) {
                        (true, true) => format!("it was written on {task} itself"),
                        (true, false) => format!("it was written on a turn of the ticket of {task}"),
                        (false, true) => format!("it was written with a lesson drawn from {task} in its improver's context"),
                        (false, false) => format!("it was written with a lesson drawn from a turn of the ticket of {task} in its improver's context"),
                    };
                    let does = match *role {
                        "regression" => "evaluates for regression",
                        "exposed" => "holds out, though it isn't independent of the target",
                        _ => "holds out",
                    };
                    format!("{what}, which this run {does}: what it carries could reach the improver")
                })
            })
        };
        match why {
            Some(why) => dropped.push(json!({ "key": e.key(), "title": e.title, "run": e.run, "why": why })),
            None => seeded.push(e.clone()),
        }
    }
    (seeded, dropped)
}

/// What a run of `r` evaluates, by turn, ticket, role and title: its held-out and regression
/// tasks, and (R1.6d) the held-out tasks it keeps though they aren't independent.
pub fn evaluated_of(r: &crate::improve::Request) -> Vec<Evaluated> {
    let frozen = crate::taskbench::TaskBench::frozen(r).cloned().unwrap_or_default();
    r.tasks
        .held_out
        .iter()
        .map(|t| (t, "heldOut"))
        .chain(r.tasks.regression.iter().map(|t| (t, "regression")))
        .chain(r.tasks.exposed.iter().map(|t| (t, "exposed")))
        .map(|(t, role)| {
            let f = frozen.get(t).cloned().unwrap_or(Value::Null);
            let title: String = f["prompt"].as_str().unwrap_or_default().lines().next().unwrap_or_default().chars().take(200).collect();
            (t.clone(), f["ticket"].as_str().unwrap_or_default().to_string(), role, title)
        })
        .collect()
}

/// What a run of `r` is seeded with, as its approval covers it and its manifest records it:
/// its profile's memory now (which must verify), minus what `seed_of` leaves out.
pub fn seed(state: &Shared, r: &crate::improve::Request) -> Result<Value> {
    let empty = json!({ "version": null, "digest": null, "seeded": [], "dropped": [] });
    let Some(profile) = r.profile_id.as_deref() else { return Ok(empty) };
    let reg = crate::harness_registry::registry(state);
    let Some(v) = current(&reg, profile)? else { return Ok(empty) };
    let evaluated = evaluated_of(r);
    let modes: Vec<String> = crate::taskbench::modes_of(&r.mode).into_iter().map(String::from).collect();
    let (seeded, dropped) = seed_of(&v.entries()?, &evaluated, &modes);
    Ok(json!({
        "version": v.id, "digest": v.digest,
        "seeded": seeded.iter().map(|e| json!({ "key": e.key(), "mode": e.mode, "task": e.task, "turn": e.turn, "ticket": e.ticket, "title": e.title, "run": e.run, "digest": e.digest, "cue": e.cue, "provenance": e.provenance })).collect::<Vec<_>>(),
        "dropped": dropped,
    }))
}

fn plain(part: &str) -> bool {
    !part.is_empty() && part.len() <= 64 && part.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// The files a run's improver is seeded with, as Harness²'s library holds them
/// (`library/<mode>/<task>/EXPERIENCE.md` and `…/harness/…`): each seeded entry of its seed's
/// version (which must still verify), each file read back by its hash (one changed outside MROS
/// fails it). Only those files, nothing else of MROS's.
pub fn seed_files(reg: &Registry, seed: &Value) -> Result<Vec<(String, Vec<u8>)>> {
    let Some(id) = seed["version"].as_str() else { return Ok(vec![]) };
    let keys: BTreeSet<&str> = seed["seeded"].as_array().into_iter().flatten().filter_map(|s| s["key"].as_str()).collect();
    if keys.is_empty() {
        return Ok(vec![]);
    }
    let v = version_by_id(reg, id)?;
    let mut out = vec![];
    for e in v.entries()?.iter().filter(|e| keys.contains(e.key().as_str())) {
        if !plain(&e.mode) || !plain(&e.task) {
            bail!("an entry of improvement memory {} names a mode or task that isn't plain", v.id);
        }
        for (path, sha) in &e.files {
            if path.as_str() != "EXPERIENCE.md" && !path.starts_with("harness/") {
                bail!("an entry of improvement memory {} holds {}, which is neither its lesson nor its harness", v.id, crate::harness_registry::shown(path));
            }
            out.push((format!("library/{}/{}/{path}", e.mode, e.task), reg.blobs.get(sha)?));
        }
    }
    Ok(out)
}

/// Why a run's approval no longer covers what its improver would be seeded with: its profile's
/// improvement memory changed since (a later run wrote lessons), or what of it the run gets did.
/// `None` when it is the same, or the approval predates improvement memory.
pub fn memory_changed(approved: &Value, now: &Value) -> Option<String> {
    if approved.is_null() || approved == now {
        return None;
    }
    let name = |v: &Value| v.as_str().map(|s| s.to_string()).unwrap_or_else(|| "none".to_string());
    if approved["version"] != now["version"] {
        return Some(format!("since its run was approved, its profile's improvement memory changed (version {} then, {} now)", name(&approved["version"]), name(&now["version"])));
    }
    Some("since its run was approved, what of its profile's improvement memory it would be seeded with changed".to_string())
}

/// What a run's manifest says it was seeded with: each seeded entry's mode/task and digest, and
/// every turn and ticket in their provenance, which every entry the run writes inherits.
pub fn seeded_of(manifest: &Value) -> (BTreeMap<String, String>, Vec<Source>) {
    let mut digests = BTreeMap::new();
    let mut inherited: BTreeSet<Source> = BTreeSet::new();
    for s in manifest["refinement"]["memory"]["seeded"].as_array().into_iter().flatten() {
        if let (Some(mode), Some(task), Some(digest)) = (s["mode"].as_str(), s["task"].as_str(), s["digest"].as_str()) {
            digests.insert(format!("{mode}/{task}"), digest.to_string());
        }
        inherited.extend(s["provenance"].as_array().into_iter().flatten().filter_map(|p| serde_json::from_value::<Source>(p.clone()).ok()));
    }
    (digests, inherited.into_iter().collect())
}

/// A run's development tasks by their names in it (`refinement.tasks.improvement`, through its
/// `turns`), each with its turn's ticket and title from its request's frozen tasks.
fn development_tasks(run: &crate::store::Run, r: &crate::improve::Request) -> BTreeMap<String, Task> {
    let refinement = &run.manifest["refinement"];
    let frozen = crate::taskbench::TaskBench::frozen(r).cloned().unwrap_or_default();
    let mut out = BTreeMap::new();
    for name in refinement["tasks"]["improvement"].as_array().into_iter().flatten().filter_map(Value::as_str) {
        let Some(turn) = refinement["turns"][name].as_str() else { continue };
        if !r.tasks.development.iter().any(|t| t == turn) {
            continue;
        }
        let f = frozen.get(turn).cloned().unwrap_or(Value::Null);
        let title: String = f["prompt"].as_str().unwrap_or_default().lines().next().unwrap_or_default().chars().take(200).collect();
        out.insert(name.to_string(), Task { turn: turn.to_string(), ticket: f["ticket"].as_str().unwrap_or_default().to_string(), title });
    }
    out
}

/// After a TaskBench run ends with an adoption record: the lessons its sweep wrote become its
/// profile's next memory version. Recorded as an event either way, with what was refused.
pub fn capture_after_run(state: &Shared, run_id: &str) {
    let ids = EventIds::run(run_id);
    let outcome = (|| -> Result<Value> {
        let run = state.store.get_run(run_id)?.context("the run is gone")?;
        let dir = run.run_dir.as_deref().context("the run has no folder")?;
        let adoption = std::path::Path::new(dir).join("refine/inputs/adoption.tar");
        if !adoption.is_file() {
            return Ok(Value::Null);
        }
        let improvement = run.manifest["refinement"]["improvementId"].as_str().context("the run names no request")?;
        let (_, r) = crate::improve::load(state, improvement)?;
        let profile = r.profile_id.clone().context("its request names no profile")?;
        let tasks = development_tasks(&run, &r);
        let modes: Vec<String> = crate::taskbench::modes_of(&r.mode).into_iter().map(String::from).collect();
        let (entries, mut refused) = crate::harness_registry::library_entries(&adoption)?;
        let (seeded, inherited) = seeded_of(&run.manifest);
        let (written, more) = judge(entries, &tasks, &modes, &seeded);
        refused.extend(more);
        // Each entry refused, named with why in the run's log (the event counts them).
        for r in &refused {
            crate::taskbench::log_line(state, run_id, &format!("# improvement memory: {}/{} not kept: {}", r["mode"].as_str().unwrap_or("?"), r["task"].as_str().unwrap_or("?"), r["why"].as_str().unwrap_or_default()));
        }
        let reg = crate::harness_registry::registry(state);
        let added = written.len();
        let version = record(&reg, &profile, run_id, written, &refused, &inherited)?;
        let total = match &version {
            Some(id) => versions(&reg, &profile)?.into_iter().find(|(v, _)| &v.id == id).map(|(v, _)| v.entries().map(|e| e.len()).unwrap_or(0)).unwrap_or(0),
            None => 0,
        };
        let said = match &version {
            Some(id) => format!("# improvement memory: {added} lesson(s) of this run's development tasks kept as {profile}'s memory version {id} ({total} in all)"),
            None => "# improvement memory: no new lesson of this run's kept".to_string(),
        };
        crate::taskbench::log_line(state, run_id, &said);
        Ok(json!({ "status": if version.is_some() { "recorded" } else { "none" }, "profile": profile, "version": version, "new": if version.is_some() { added } else { 0 }, "count": total, "refused": refused.len() }))
    })();
    let payload = match outcome {
        Ok(Value::Null) => return,
        Ok(p) => p,
        Err(e) => json!({ "status": "not recorded", "why": format!("{e:#}") }),
    };
    let _ = state.store.record_event("improvement-memory-recorded", "mros", &ids, &payload, None, None);
}

/// A profile's memory, as its views read it: its versions, newest last, each with whether it
/// verifies, and its newest version's entries with their sources.
pub fn view(state: &Shared, profile: &str) -> Result<Value> {
    let reg = crate::harness_registry::registry(state);
    let all = versions(&reg, profile)?;
    let listed: Vec<Value> = all
        .iter()
        .map(|(v, ok)| {
            let body: Value = serde_json::from_str(&v.body).unwrap_or(Value::Null);
            json!({ "id": v.id, "parent": v.parent, "run": v.run, "at": v.at, "verified": ok, "added": body["added"], "refused": body["refused"], "entries": body["entries"].as_array().map(Vec::len) })
        })
        .collect();
    let (current, entries, problem) = match all.last() {
        None => (Value::Null, json!([]), Value::Null),
        Some((v, true)) => (json!(v.id), serde_json::to_value(v.entries()?)?, Value::Null),
        Some((v, false)) => (Value::Null, json!([]), json!(format!("its newest version {} doesn't verify: it was changed outside MROS, so none of it is used", v.id))),
    };
    Ok(json!({ "profile": profile, "current": current, "entries": entries, "versions": listed, "problem": problem }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::harness_registry::Blobs;
    use crate::secrets::SecretStore;
    use crate::store::Store;

    struct Fixture {
        dir: tempfile::TempDir,
        store: Store,
        secrets: SecretStore,
    }

    impl Fixture {
        fn new() -> Fixture {
            let dir = tempfile::tempdir().unwrap();
            let store = Store::open(&dir.path().join("mros.db")).unwrap();
            let secrets = SecretStore::file(dir.path().join("secrets.json"));
            crate::integrity::ensure_key(&secrets).unwrap();
            Fixture { dir, store, secrets }
        }

        fn registry(&self) -> Registry<'_> {
            Registry { store: &self.store, secrets: &self.secrets, blobs: Blobs(self.dir.path().join("harness-blobs")) }
        }

        fn sql(&self, statement: &str) {
            rusqlite::Connection::open(self.dir.path().join("mros.db")).unwrap().execute(statement, []).unwrap();
        }
    }

    fn experience(cue: &str) -> Vec<u8> {
        format!("# turn-a\n\n- adopted: `agg1`\n\n## Transferable lesson\n- **cue**: {cue}\n- **lesson**: end every turn with its report\n- **evidence**: the base ended without one\n- **confidence**: high\n").into_bytes()
    }

    fn files(cue: &str, guardrail: &str) -> Tree {
        Tree::from([("EXPERIENCE.md".to_string(), experience(cue)), ("harness/guardrails.md".to_string(), guardrail.as_bytes().to_vec())])
    }

    fn tasks() -> BTreeMap<String, Task> {
        BTreeMap::from([
            ("turn-a".to_string(), Task { turn: "as_a".into(), ticket: "tk_a".into(), title: "Check the data".into() }),
            ("turn-b".to_string(), Task { turn: "as_b".into(), ticket: "tk_b".into(), title: "Check the logs".into() }),
        ])
    }

    #[test]
    fn a_lesson_is_read_from_harness2s_experience_and_needs_its_cue_lesson_and_evidence() {
        let l = lesson_of(&String::from_utf8(experience("a turn without a report")).unwrap()).unwrap();
        assert_eq!((l["cue"].as_str(), l["lesson"].as_str(), l["confidence"].as_str()), ("a turn without a report", "end every turn with its report", "high"));
        let no_evidence = "- **cue**: x\n- **lesson**: y\n";
        assert!(lesson_of(no_evidence).unwrap_err().to_string().contains("no evidence"));
        let long = format!("- **cue**: {}\n- **lesson**: y\n- **evidence**: z\n", "c".repeat(5_000));
        assert_eq!(lesson_of(&long).unwrap()["cue"].chars().count(), FIELD_MAX_CHARS, "cut to the most kept");
    }

    #[test]
    fn only_a_runs_own_development_lessons_are_credited_to_it() {
        let modes = vec!["agg".to_string()];
        let entries = vec![
            ("agg".to_string(), "turn-a".to_string(), files("a turn without a report", "- report\n")),
            ("seq".to_string(), "turn-a".to_string(), files("x", "- x\n")),
            ("agg".to_string(), "turn-held".to_string(), files("x", "- x\n")),
            ("agg".to_string(), "turn-b".to_string(), Tree::from([("EXPERIENCE.md".to_string(), experience("x")), ("notes.txt".to_string(), b"x".to_vec())])),
            ("agg".to_string(), "turn-b".to_string(), Tree::from([("EXPERIENCE.md".to_string(), b"- **cue**: only a cue\n".to_vec())])),
            ("agg".to_string(), "turn-b".to_string(), files("x", &format!("token {}\n", ["ghp", "_", "abcdefghijklmnopqrstuvwxyz0123456789"].concat()))),
        ];
        let (written, refused) = judge(entries, &tasks(), &modes, &BTreeMap::new());
        assert_eq!(written.iter().map(|w| (w.mode.as_str(), w.task.as_str(), w.source.turn.as_str())).collect::<Vec<_>>(), [("agg", "turn-a", "as_a")]);
        let why: Vec<String> = refused.iter().map(|r| r["why"].as_str().unwrap().to_string()).collect();
        for (i, said) in ["isn't one of this run's", "isn't one of this run's development tasks", "neither its lesson nor its harness", "has no lesson", "looks like a credential"].iter().enumerate() {
            assert!(why[i].contains(said), "{i}: {said} in {why:?}");
        }
        assert!(!why[4].contains("abcdefghij"), "a credential's rule is named, never its value: {}", why[4]);
        // An entry left exactly as it was seeded isn't the run's.
        let seeded = BTreeMap::from([("agg/turn-a".to_string(), crate::harness_registry::fingerprint(&files("a turn without a report", "- report\n")))]);
        let (written, refused) = judge(vec![("agg".to_string(), "turn-a".to_string(), files("a turn without a report", "- report\n"))], &tasks(), &modes, &seeded);
        assert!(written.is_empty() && refused.is_empty(), "passed over, not refused");
        let (written, _) = judge(vec![("agg".to_string(), "turn-a".to_string(), files("rewritten", "- report\n"))], &tasks(), &modes, &seeded);
        assert_eq!(written.len(), 1, "rewritten this run, it is");
    }

    #[test]
    fn each_run_adds_one_signed_version_and_a_changed_one_stops_the_next() {
        let f = Fixture::new();
        let reg = f.registry();
        let modes = vec!["agg".to_string()];
        let write = |task: &str, cue: &str| judge(vec![("agg".to_string(), task.to_string(), files(cue, "- report\n"))], &tasks(), &modes, &BTreeMap::new()).0;
        assert_eq!(record(&reg, "h3", "run_1", vec![], &[], &[]).unwrap(), None, "a run that wrote nothing makes no version");
        let v1 = record(&reg, "h3", "run_1", write("turn-a", "first"), &[], &[]).unwrap().unwrap();
        assert_eq!(record(&reg, "h3", "run_1", write("turn-a", "again"), &[], &[]).unwrap(), None, "one version per run");
        // A second run: a lesson for another turn, and one replacing the first's.
        let mut both = write("turn-b", "second");
        both.extend(write("turn-a", "replaced"));
        let inherited = [Source { turn: "as_a".into(), ticket: "tk_a".into() }, Source { turn: "as_z".into(), ticket: "tk_z".into() }];
        let v2 = record(&reg, "h3", "run_2", both, &[json!({ "task": "turn-c", "why": "x" })], &inherited).unwrap().unwrap();
        let now = current(&reg, "h3").unwrap().unwrap();
        assert_eq!((now.id.as_str(), now.parent.as_deref(), now.run.as_str()), (v2.as_str(), Some(v1.as_str()), "run_2"));
        let entries = now.entries().unwrap();
        let cues: Vec<(&str, &str, &str)> = entries.iter().map(|e| (e.turn.as_str(), e.cue.as_str(), e.run.as_str())).collect();
        assert_eq!(cues, [("as_b", "second", "run_2"), ("as_a", "replaced", "run_2")]);
        let provenance: Vec<&str> = entries[0].provenance.iter().map(|s| s.turn.as_str()).collect();
        assert_eq!(provenance, ["as_b", "as_a", "as_z"], "its own first, then what the run was seeded with");
        assert_eq!(entries[1].provenance.iter().map(|s| s.turn.as_str()).collect::<Vec<_>>(), ["as_a", "as_z"], "its own turn once");
        // Its files are stored by hash, the same bytes as were written.
        let sha = &entries[0].files["harness/guardrails.md"];
        assert_eq!(reg.blobs.get(sha).unwrap(), b"- report\n");
        assert_eq!(current(&reg, "other").unwrap().map(|v| v.id), None, "per profile");
        // Changed outside MROS, the newest version stops both seeding and the next version.
        f.sql(&format!("UPDATE improvement_memories SET body = replace(body, 'replaced', 'tampered') WHERE id = '{v2}'"));
        assert!(current(&reg, "h3").unwrap_err().to_string().contains("doesn't verify"));
        assert!(record(&reg, "h3", "run_3", write("turn-b", "third"), &[], &[]).unwrap_err().to_string().contains("doesn't verify"));
        assert_eq!(versions(&reg, "h3").unwrap().iter().map(|(_, ok)| *ok).collect::<Vec<_>>(), [true, false]);
    }

    fn entry(mode: &str, turn: &str, ticket: &str, provenance: &[(&str, &str)]) -> Entry {
        Entry {
            mode: mode.into(), task: format!("turn-{turn}"), turn: turn.into(), ticket: ticket.into(), title: format!("Ticket {ticket}"), run: "run_1".into(),
            cue: "c".into(), lesson: "l".into(), evidence: "e".into(), confidence: String::new(), files: BTreeMap::new(), digest: "d".into(),
            provenance: provenance.iter().map(|(turn, ticket)| Source { turn: turn.to_string(), ticket: ticket.to_string() }).collect(),
        }
    }

    /// R1.6b: a run is seeded with what of its profile's memory carries nothing of what it
    /// evaluates: an entry whose provenance shares a turn or a ticket with a held-out or a
    /// regression task is left out, its own or inherited, and so is one of a mode it doesn't use.
    #[test]
    fn a_run_is_seeded_with_no_lesson_that_carries_something_of_what_it_evaluates() {
        let entries = [
            entry("agg", "as_held", "tk_held", &[("as_held", "tk_held")]),
            entry("agg", "as_other", "tk_reg", &[("as_other", "tk_reg")]),
            entry("agg", "as_c", "tk_c", &[("as_c", "tk_c"), ("as_held", "tk_held")]),
            entry("agg", "as_d", "tk_d", &[("as_d", "tk_d"), ("as_x", "tk_reg")]),
            entry("seq", "as_e", "tk_e", &[("as_e", "tk_e")]),
            entry("agg", "as_f", "tk_f", &[("as_f", "tk_f"), ("as_g", "tk_g")]),
        ];
        let evaluated: Vec<Evaluated> = vec![("as_held".into(), "tk_held".into(), "heldOut", "Held".into()), ("as_reg".into(), "tk_reg".into(), "regression", "Went right".into())];
        let (seeded, dropped) = seed_of(&entries, &evaluated, &["agg".to_string()]);
        assert_eq!(seeded.iter().map(|e| e.turn.as_str()).collect::<Vec<_>>(), ["as_f"]);
        let why: Vec<&str> = dropped.iter().map(|d| d["why"].as_str().unwrap()).collect();
        for (i, said) in [
            "it was written on “Held” (as_held) itself, which this run holds out",
            "it was written on a turn of the ticket of “Went right” (as_reg), which this run evaluates for regression",
            "it was written with a lesson drawn from “Held” (as_held) in its improver's context, which this run holds out",
            "it was written with a lesson drawn from a turn of the ticket of “Went right” (as_reg) in its improver's context",
            "it is for Harness²'s seq mode, which this run doesn't use",
        ]
        .iter()
        .enumerate()
        {
            assert!(why[i].contains(said), "{i}: {said} in {why:?}");
        }
        assert_eq!(dropped[0]["key"], "agg/as_held");
        let (seeded, dropped) = seed_of(&entries, &[], &["agg".to_string(), "seq".to_string()]);
        assert_eq!((seeded.len(), dropped.len()), (6, 0), "nothing evaluated, nothing left out");
        // R1.6d: an exposed held-out task, kept at your request, is evaluated all the same.
        let (seeded, dropped) = seed_of(&entries, &[("as_f".into(), "tk_f".into(), "exposed", "Kept".into())], &["agg".to_string()]);
        assert!(!seeded.iter().any(|e| e.turn == "as_f"), "left out");
        assert!(dropped.iter().any(|d| d["why"].as_str().unwrap().contains("which this run holds out, though it isn't independent of the target")), "{dropped:?}");
    }

    /// The files a run's improver gets are the seeded entries' lessons and harnesses only, as
    /// Harness²'s library holds them, read back by hash; a dropped entry's aren't there, and a
    /// file or a version changed outside MROS fails it.
    #[test]
    fn a_seed_holds_only_the_seeded_lessons_and_harnesses_read_back_by_hash() {
        let f = Fixture::new();
        let reg = f.registry();
        let modes = vec!["agg".to_string()];
        let mut written = judge(vec![("agg".to_string(), "turn-a".to_string(), files("kept", "- report\n"))], &tasks(), &modes, &BTreeMap::new()).0;
        written.extend(judge(vec![("agg".to_string(), "turn-b".to_string(), files("dropped", "- other\n"))], &tasks(), &modes, &BTreeMap::new()).0);
        let id = record(&reg, "h3", "run_1", written, &[], &[]).unwrap().unwrap();
        let seed = json!({ "version": id, "seeded": [{ "key": "agg/as_a" }], "dropped": ["agg/as_b"] });
        let got = seed_files(&reg, &seed).unwrap();
        let paths: Vec<&str> = got.iter().map(|(p, _)| p.as_str()).collect();
        assert_eq!(paths, ["library/agg/turn-a/EXPERIENCE.md", "library/agg/turn-a/harness/guardrails.md"]);
        assert_eq!(got[1].1, b"- report\n");
        assert!(String::from_utf8_lossy(&got[0].1).contains("kept") && !got.iter().any(|(_, b)| String::from_utf8_lossy(b).contains("dropped")));
        assert!(seed_files(&reg, &json!({ "version": null, "seeded": [] })).unwrap().is_empty(), "no memory, no files");
        // A file changed outside MROS fails it.
        let entries = version_by_id(&reg, &id).unwrap().entries().unwrap();
        let sha = &entries[0].files["harness/guardrails.md"];
        std::fs::write(f.dir.path().join("harness-blobs").join(sha), b"- swapped\n").unwrap();
        assert!(seed_files(&reg, &seed).unwrap_err().to_string().contains("no longer matches its hash"));
        // So does a version changed outside MROS.
        f.sql(&format!("UPDATE improvement_memories SET at = at + 1 WHERE id = '{id}'"));
        assert!(seed_files(&reg, &seed).unwrap_err().to_string().contains("doesn't verify"));
    }

    #[test]
    fn a_run_approved_before_its_memory_changed_is_told_so() {
        let seed = |version: Value, seeded: &[&str]| json!({ "version": version, "digest": "d", "seeded": seeded.iter().map(|k| json!({ "key": k, "digest": "x" })).collect::<Vec<_>>(), "dropped": [] });
        let then = seed(json!("mem_1"), &["agg/as_a"]);
        assert_eq!(memory_changed(&then, &then), None);
        assert_eq!(memory_changed(&Value::Null, &then), None, "an approval from before memory says nothing of it");
        let said = memory_changed(&then, &seed(json!("mem_2"), &["agg/as_a"])).unwrap();
        assert!(said.contains("improvement memory changed (version mem_1 then, mem_2 now)"), "{said}");
        assert!(memory_changed(&seed(Value::Null, &[]), &then).unwrap().contains("(version none then, mem_1 now)"));
        assert!(memory_changed(&then, &seed(json!("mem_1"), &[])).unwrap().contains("what of its profile's improvement memory it would be seeded with changed"));
    }

    #[test]
    fn what_a_run_was_seeded_with_is_read_from_its_manifest() {
        let manifest = json!({ "refinement": { "memory": { "seeded": [
            { "mode": "agg", "task": "turn-a", "digest": "d1", "provenance": [{ "turn": "as_a", "ticket": "tk_a" }] },
            { "mode": "agg", "task": "turn-b", "digest": "d2", "provenance": [{ "turn": "as_b", "ticket": "tk_b" }, { "turn": "as_a", "ticket": "tk_a" }] },
        ] } } });
        let (digests, inherited) = seeded_of(&manifest);
        assert_eq!(digests, BTreeMap::from([("agg/turn-a".to_string(), "d1".to_string()), ("agg/turn-b".to_string(), "d2".to_string())]));
        assert_eq!(inherited.iter().map(|s| s.turn.as_str()).collect::<Vec<_>>(), ["as_a", "as_b"], "each turn once");
        assert_eq!(seeded_of(&json!({})), (BTreeMap::new(), vec![]), "a run seeded with nothing");
    }
}

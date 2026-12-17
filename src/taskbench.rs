//! R1.4: TaskBench, an improvement run's benchmark made of MROS's own research turns.
//!
//! **This part is R1.4's feasibility spike** (debug builds, opt-in tests only). It runs
//! Harness²'s own sweep, unchanged, on one turn as its task, through TaskBench's adapter in the
//! improver's container (`workers/harness2-model/taskbench.py`):
//! - the improver's container holds only the improver's gateway token and the task's prompt;
//! - each rollout the sweep asks for comes to MROS through a broker, as JobBench's do: MROS
//!   reads the candidate's tree as data only (regular files, plain paths, bounded sizes), never
//!   runs or writes it here, renders it as production renders a version, and runs the turn from
//!   its snapshot in R1.0's evaluation environment;
//! - MROS hands back the rollout's trajectory (from its events, redacted and scanned) and its
//!   deliverable (its report); whether it delivered is MROS's call (a valid report);
//! - Harness²'s `score` is never called: the adapter refuses it.

use crate::server::Shared;
use anyhow::{bail, Context, Result};
use serde_json::{json, Value};
use std::collections::{BTreeSet, HashMap};
use std::io::Read;
use std::sync::{Mutex, OnceLock};
use std::path::Path;
use std::time::{Duration, Instant};

pub const DRIVER: &str = include_str!("../workers/harness2-model/taskbench.py");
const COMMON: &str = include_str!("../workers/harness2-model/worker_common.py");
const RELAY: &str = include_str!("../workers/harness2/relay.py");
const RELAY_IMAGE: &str = "ghcr.io/astral-sh/uv:python3.12-bookworm-slim@sha256:e5b65587bce7de595f299855d7385fe7fca39b8a74baa261ba1b7147afa78e58";

/// A request's limits: what the improver's container may hand MROS for one rollout.
const REQUEST_MAX_BYTES: usize = 20 << 20;
const FILE_MAX_BYTES: usize = 2 << 20;
const REQUEST_MAX_ENTRIES: usize = 2_000;
/// What a trajectory keeps of one action or observation.
const STEP_MAX_CHARS: usize = 4_000;

/// The spike: one turn, the sweep's settings, and the model the improver uses.
pub struct Spike {
    /// Names its folder and containers: 1 to 12 letters, digits or '-'.
    pub id: String,
    pub assignment_id: String,
    pub k: u32,
    pub modes: String,
    /// `provider/model`, as the worker image's OpenCode names it.
    pub improver_model: String,
    pub rollout_timeout: Duration,
    /// The whole sweep's limit.
    pub limit: Duration,
}

fn spikes() -> &'static Mutex<HashMap<String, Value>> {
    static S: OnceLock<Mutex<HashMap<String, Value>>> = OnceLock::new();
    S.get_or_init(|| Mutex::new(HashMap::new()))
}

/// How a spike stands: running, or what it found.
pub fn spike_status(id: &str) -> Option<Value> {
    spikes().lock().unwrap().get(id).cloned()
}

fn note(id: &str, update: impl FnOnce(&mut Value)) {
    let mut all = spikes().lock().unwrap();
    let entry = all.entry(id.to_string()).or_insert_with(|| json!({ "status": "running", "rollouts": [] }));
    update(entry);
}

/// `docker --context colima` with `args`, its output whole.
async fn docker(args: &[&str]) -> Result<std::process::Output> {
    Ok(tokio::process::Command::new("docker").arg("--context").arg("colima").args(args).stdin(std::process::Stdio::null()).kill_on_drop(true).output().await?)
}

async fn docker_ok(args: &[&str]) -> Result<String> {
    let out = docker(args).await?;
    if !out.status.success() {
        bail!("docker {}: {}", args.first().unwrap_or(&""), String::from_utf8_lossy(&out.stderr).trim());
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// The Mac's address as Colima's containers reach it.
async fn host_ip() -> Result<String> {
    let out = tokio::process::Command::new("colima").args(["ssh", "--", "getent", "hosts", "host.lima.internal"]).output().await?;
    String::from_utf8_lossy(&out.stdout).split_whitespace().next().map(String::from).context("Colima doesn't resolve host.lima.internal")
}

/// A tar of `files` (path → bytes), each a regular file under `root/`.
fn tar_of(files: &[(String, Vec<u8>)]) -> Result<Vec<u8>> {
    let mut b = tar::Builder::new(Vec::new());
    for (path, bytes) in files {
        let mut h = tar::Header::new_gnu();
        h.set_size(bytes.len() as u64);
        h.set_mode(0o644);
        h.set_entry_type(tar::EntryType::Regular);
        h.set_mtime(0);
        b.append_data(&mut h, path, bytes.as_slice())?;
    }
    Ok(b.into_inner()?)
}

/// A request the improver's container handed over, read as data: its fields, and the
/// candidate's tree when it names one (`None`: the base harness).
#[derive(Debug)]
pub struct Request {
    pub task: String,
    pub run_id: String,
    pub harness: Option<crate::harness_registry::Tree>,
}

/// Reads a request's tar strictly: entries under `<rid>/` only, regular files and folders only,
/// plain paths, bounded sizes. A link, a device, an absolute or `..` path, or anything over its
/// limits refuses the whole request.
pub fn read_request(rid: &str, bytes: &[u8]) -> Result<Request> {
    if bytes.len() > REQUEST_MAX_BYTES {
        bail!("its request is over {} MB", REQUEST_MAX_BYTES >> 20);
    }
    let mut archive = tar::Archive::new(bytes);
    let mut fields: Option<Value> = None;
    let mut harness = crate::harness_registry::Tree::new();
    let mut entries = 0usize;
    for entry in archive.entries()? {
        let mut entry = entry?;
        entries += 1;
        if entries > REQUEST_MAX_ENTRIES {
            bail!("its request has more than {REQUEST_MAX_ENTRIES} entries");
        }
        let kind = entry.header().entry_type();
        let path = entry.path()?.to_string_lossy().into_owned();
        let path = path.trim_end_matches('/').to_string();
        let rel = path.strip_prefix(&format!("{rid}/")).map(String::from).or_else(|| (path == rid).then(String::new)).with_context(|| format!("its request holds {} outside {rid}/", crate::harness_registry::shown(&path)))?;
        if rel.split('/').any(|p| p == ".." || p == ".") || path.starts_with('/') {
            bail!("its request holds a path that isn't plain: {}", crate::harness_registry::shown(&path));
        }
        match kind {
            tar::EntryType::Directory => continue,
            tar::EntryType::Regular => {}
            other => bail!("its request holds {} as a {other:?}, not a regular file", crate::harness_registry::shown(&rel)),
        }
        let size = entry.header().size()? as usize;
        if size > FILE_MAX_BYTES {
            bail!("{} is over {} MB", crate::harness_registry::shown(&rel), FILE_MAX_BYTES >> 20);
        }
        let mut data = Vec::with_capacity(size);
        entry.read_to_end(&mut data)?;
        if rel == "request.json" {
            fields = Some(serde_json::from_slice(&data).context("its request.json isn't JSON")?);
        } else if let Some(file) = rel.strip_prefix("harness/") {
            crate::harness_registry::valid_path(file)?;
            harness.insert(file.to_string(), data);
        } else {
            bail!("its request holds {}, which isn't its request or its harness", crate::harness_registry::shown(&rel));
        }
    }
    let f = fields.context("its request has no request.json")?;
    // Plain names: letters, digits, '_', '-' and '.', never a path ('/', a leading '.', "..").
    let text = |k: &str| f[k].as_str().filter(|s| !s.is_empty() && s.len() <= 200 && !s.starts_with('.') && !s.contains("..") && s.chars().all(|c| c.is_ascii_alphanumeric() || "_-.".contains(c))).map(String::from);
    let task = text("task").context("its request names no task")?;
    let run_id = text("runId").context("its request names no run")?;
    let harness = if f["base"] == true {
        None
    } else {
        // The same strict reading the registry gives a Harness² tree.
        crate::harness_registry::from_opencode_tree(&harness)?;
        Some(harness)
    };
    Ok(Request { task, run_id, harness })
}

/// A rollout's trajectory for the improver, from OpenCode's events: its messages, and each
/// tool's input and output, cut, redacted and scanned for credentials.
pub fn trajectory(state: &Shared, events: &[String]) -> String {
    let cut = |s: &str| if s.chars().count() > STEP_MAX_CHARS { format!("{}… (cut)", s.chars().take(STEP_MAX_CHARS).collect::<String>()) } else { s.to_string() };
    let mut out = String::new();
    for line in events {
        let Ok(v) = serde_json::from_str::<Value>(line) else { continue };
        let part = &v["part"];
        match v["type"].as_str().unwrap_or_default() {
            "text" => out.push_str(&format!("[MESSAGE] {}\n", cut(part["text"].as_str().unwrap_or_default()))),
            "tool_use" => {
                let state_ = &part["state"];
                out.push_str(&format!("[ACTION] {}: {}\n", part["tool"].as_str().unwrap_or("tool"), cut(&state_["input"].to_string())));
                match state_["status"].as_str() {
                    Some("error") => out.push_str(&format!("[ERROR] {}\n", cut(state_["error"].as_str().unwrap_or_default()))),
                    _ => out.push_str(&format!("[OBSERVATION] {}\n", cut(state_["output"].as_str().unwrap_or_default()))),
                }
            }
            "error" => out.push_str(&format!("[ERROR] {}\n", cut(v["error"]["message"].as_str().unwrap_or("OpenCode reported an error")))),
            _ => {}
        }
    }
    let mut v = Value::String(crate::procs::redact(&out, &state.redaction()));
    crate::scan::scan_value(&mut v, true);
    v.as_str().unwrap_or_default().to_string()
}

/// Text the improver's provider gets, redacted with every secret MROS knows and scanned for
/// credentials (what the scan finds is redacted too).
fn sanitized(state: &Shared, text: &str) -> String {
    let mut v = Value::String(crate::procs::redact(text, &state.redaction()));
    crate::scan::scan_value(&mut v, true);
    v.as_str().unwrap_or_default().to_string()
}

/// A criterion's result in words: what it expects, and what MROS found (with the end of a
/// command's output), for the improver (the R1 revision).
fn criterion_lines(c: &Value) -> String {
    let index = c["index"].as_u64().map(|i| i + 1).unwrap_or(0);
    let expects = c["expects"].as_str().or(c["says"].as_str()).map(String::from).unwrap_or_else(|| crate::checks::describe(c));
    let label = if c["kind"] == "judged" { "The judged criterion".to_string() } else { format!("Criterion {index} ({})", c["kind"].as_str().unwrap_or("check")) };
    let mut out = format!("- {label}, {}: it expects that {expects}.", c["result"].as_str().unwrap_or("not measured"));
    if let Some(detail) = c["detail"].as_str().filter(|d| !d.is_empty()) {
        out.push_str(&format!(" MROS found: {detail}."));
    }
    out.push('\n');
    if let Some(output) = c["output"].as_str().filter(|o| !o.trim().is_empty()) {
        out.push_str("  The end of its output:\n\n");
        out.extend(output.lines().map(|l| format!("      {l}\n")));
        out.push('\n');
    }
    out
}

/// A development task's trusted failure record (the R1 revision), for its task's files: what MROS
/// measured of the turn it comes from, whatever the turn reported. Each criterion with what it
/// expects and what MROS observed, its report's validity, and its diagnosis with its certainty.
/// Redacted and scanned; never a held-out or regression task's.
pub fn failure_record(state: &Shared, assignment_id: &str) -> Result<String> {
    let d = crate::diagnosis::of(state, assignment_id)?.context("its diagnosis is missing")?;
    let mut out = String::from("# What MROS measured of this task's turn\n\nMROS measured this itself, on the workspace the turn left, whatever the turn reported. It is the failure this improvement is meant to address.\n\n");
    if let Some(says) = d["reportValidity"]["says"].as_str() {
        out.push_str(&format!("**Its report:** {says}\n\n"));
    }
    match crate::criteria::of(state, assignment_id)? {
        Some(r) if r["measured"] == true => {
            out.push_str("**Its task criteria:**\n\n");
            for c in r["criteria"].as_array().into_iter().flatten() {
                out.push_str(&criterion_lines(c));
            }
        }
        Some(r) => out.push_str(&format!("**Its task criteria** weren't measured: {}.\n", r["why"].as_str().unwrap_or("MROS didn't measure them"))),
        None => out.push_str("**Its task criteria** weren't recorded: the turn ended before MROS measured criteria at every turn's end.\n"),
    }
    // R3.3: the claims MROS's claim judge held, each in MROS's category, never the judge's words.
    let quality = state.store.read(|c| crate::quality::of_assignment(state, c, assignment_id))?;
    let held = match &quality {
        Some((q, true)) => q.held.as_array().cloned().unwrap_or_default(),
        _ => vec![],
    };
    if !held.is_empty() {
        out.push_str("\n**What MROS's claim judge held of its claims**, each in MROS's category (the judge's own words are never given):\n\n");
        for h in &held {
            out.push_str(&format!("- “{}” ({}, {})\n", h["text"].as_str().unwrap_or_default(), h["kind"].as_str().unwrap_or("claim"), h["category"].as_str().unwrap_or_default()));
        }
        out.push_str("\nMROS's categories: overstated (its passage supports only part of it); mislabelled (a finding whose passage isn't a result the paper reports); misattributed (its passage describes another work's result); does-not-support; contradicts; rests-on-held (an inference resting on a held claim).\n");
    }
    let made = if held.is_empty() { "**MROS's diagnosis:**" } else { "**MROS's diagnosis**, made before the judge's holds counted as failures:" };
    out.push_str(&format!("\n{made} {} (certainty: {}).\n", d["says"].as_str().unwrap_or_default(), d["certainty"].as_str().unwrap_or("none")));
    Ok(sanitized(state, &out))
}

/// MROS's evaluation of one rollout, for the improver (the R1 revision): what it was counted by,
/// its outcome, its report's validity, and each criterion expected against observed.
fn evaluation_text(score: &Value) -> String {
    let by = if score["measure"] == "criteria" { "its task's criteria, run on the workspace it handed back, whatever it reported" } else { "done as production counts a turn done: a clean exit, a valid report of kind ready, every criterion passing" };
    let report = match (score["report"]["result"].as_str(), score["report"]["kind"].as_str()) {
        (Some("passed"), Some(kind)) => format!("valid, of kind {kind}"),
        _ => score["report"]["why"].as_str().unwrap_or("not valid").to_string(),
    };
    let mut out = format!("# What MROS checked of this rollout\n\nCounted by {by}.\nIts outcome: {}.\nIts report: {report}.\n", score["outcome"].as_str().unwrap_or("unavailable"));
    if let Some(why) = score["why"].as_str() {
        out.push_str(&format!("Why: {why}.\n"));
    }
    let checks: Vec<&Value> = score["checks"].as_array().into_iter().flatten().collect();
    if !checks.is_empty() {
        out.push_str("\nIts criteria:\n\n");
        for c in checks {
            out.push_str(&criterion_lines(c));
        }
    }
    out
}

/// What one rollout hands back to the improver's container, as `<rid>/…`: whether it delivered,
/// its trajectory, its deliverable (its report), and MROS's evaluation of it. Scored (the R1
/// revision), it delivered only when its task's measure passed; unscored (the spike), when its
/// report was valid. All of it redacted and scanned.
fn result_files(state: &Shared, rid: &str, outcome: Option<&crate::evaluation::Outcome>, error: Option<String>, score: Option<&Value>) -> Result<Vec<(String, Vec<u8>)>> {
    let (report, trajectory) = match outcome {
        Some(o) => (crate::runtimes::get("opencode").and_then(|r| r.final_report(&o.dir.join("out"))), trajectory(state, &o.events)),
        None => (None, String::new()),
    };
    let checked = report.as_ref().map(crate::engine::check_report);
    let delivered = match score {
        Some(s) => s["outcome"] == "passed",
        None => matches!(checked, Some(Ok(_))),
    };
    let deliverable = match &checked {
        Some(Ok(r)) => {
            let mut v = r.clone();
            crate::procs::redact_value(&mut v, &state.redaction());
            crate::scan::scan_value(&mut v, true);
            serde_json::to_string_pretty(&v)?
        }
        Some(Err(e)) => sanitized(state, &format!("(its report wasn't valid: {e:#})")),
        None => "(it ended without a report)".to_string(),
    };
    let status = json!({
        "ok": outcome.is_some_and(|o| o.exit == 0 && !o.timed_out), "delivered": delivered,
        "exit": outcome.map(|o| o.exit), "timedOut": outcome.map(|o| o.timed_out), "error": error,
    });
    let mut files = vec![
        (format!("{rid}/status.json"), serde_json::to_vec(&status)?),
        (format!("{rid}/trajectory.txt"), trajectory.into_bytes()),
        (format!("{rid}/deliverable.txt"), deliverable.into_bytes()),
    ];
    if let Some(s) = score {
        files.push((format!("{rid}/evaluation.txt"), sanitized(state, &evaluation_text(s)).into_bytes()));
    }
    Ok(files)
}

/// Starts the spike in the background; `spike_status` says how it went.
pub fn start_spike(state: &Shared, s: Spike) -> Result<()> {
    if s.id.is_empty() || s.id.len() > 12 || !s.id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        bail!("a spike's id is 1 to 12 letters, digits or '-'");
    }
    if spike_status(&s.id).is_some() {
        bail!("spike {} exists", s.id);
    }
    note(&s.id, |_| {});
    let state = state.clone();
    tokio::spawn(async move {
        let id = s.id.clone();
        let result = run_spike(&state, &s).await;
        note(&id, |v| match result {
            Ok(summary) => {
                v["status"] = json!("done");
                v["summary"] = summary;
            }
            Err(e) => {
                v["status"] = json!("failed");
                v["error"] = json!(format!("{e:#}"));
            }
        });
    });
    Ok(())
}

/// Removes the spike's containers and network, however it ended.
struct Cleanup(String);

impl Drop for Cleanup {
    fn drop(&mut self) {
        let label = format!("label=mros.taskbench={}", self.0);
        let net = format!("mros-tb-{}", self.0);
        let _ = std::process::Command::new("sh")
            .arg("-c")
            .arg(format!("ids=$(docker --context colima ps -aq --filter {label}); [ -z \"$ids\" ] || docker --context colima rm -f -v $ids >/dev/null 2>&1; docker --context colima network rm {net} >/dev/null 2>&1; true"))
            .status();
    }
}

async fn run_spike(state: &Shared, s: &Spike) -> Result<Value> {
    // The turn, its ticket and mandate, verified; only an OpenCode turn of a profile's version.
    let (a, ticket, mandate) = state.store.read(|c| {
        let a = crate::engine::verified_assignment(state, c, &s.assignment_id)?;
        let t = crate::engine::verified_ticket(state, c, &a.ticket_id)?;
        let m = crate::engine::verified_mandate(state, c, &t.mandate_id)?;
        Ok((a, t, m))
    })?;
    if a.runtime != "opencode" {
        bail!("a TaskBench task is an OpenCode turn: the evaluation environment reproduces OpenCode 2.2.5 only, and this turn ran on {}", a.runtime);
    }
    let version = a.harness_version_id.clone().context("the turn ran on no harness version of MROS's")?;
    let model = ticket.model.clone().context("the turn's ticket has no model")?;
    let approval = state.store.get_approval(&mandate.approval_id)?.context("the mandate's approval is missing")?;
    let base = crate::profiles::version_tree(state, &version)?;
    let task = format!("turn-{}", &crate::gateway::sha256_hex(a.id.as_bytes())[..10]);
    let dir = crate::paths::data_dir().join("evaluations/taskbench").join(&s.id);
    if dir.exists() {
        bail!("spike {} already ran", s.id);
    }
    std::fs::create_dir_all(dir.join("in"))?;
    // What the improver's container gets: the base harness, and the task's prompt (the ticket's
    // title and objective, as the turn was given them; no criteria).
    let base_files: Vec<(String, Vec<u8>)> = base.iter().map(|(p, b)| (format!("base-harness/{p}"), b.clone())).collect();
    std::fs::write(dir.join("in/base-harness.tar"), tar_of(&base_files)?)?;
    let prompt = format!("{}\n\n{}\n", ticket.title, ticket.objective);
    std::fs::write(dir.join("in/tasks.tar"), tar_of(&[(format!("tasks/{task}/prompt.txt"), prompt.into_bytes())])?)?;

    let identity = crate::measure::require_image()?;
    let image = identity["tag"].as_str().context("the worker image has no tag")?.to_string();
    let cleanup = Cleanup(s.id.clone());
    let net = format!("mros-tb-{}", s.id);
    let label = format!("mros.taskbench={}", s.id);
    let relay = format!("mros-tb-relay-{}", s.id);
    let improver = format!("mros-tb-improver-{}", s.id);
    let locked = ["--cap-drop", "ALL", "--security-opt", "no-new-privileges", "--user", "10001:10001"];
    docker_ok(&["network", "create", "--internal", "--label", &label, &net]).await?;
    let ip = host_ip().await?;
    let host = format!("host.lima.internal:{ip}");
    let gateway_port = state.gateway_port.to_string();
    let mut args = vec!["run", "-d", "--name", &relay, "--label", &label];
    args.extend_from_slice(&locked);
    args.extend_from_slice(&["--read-only", "--pids-limit", "64", "--memory", "256m", "--network", "bridge", "--add-host", &host, RELAY_IMAGE, "python3", "-I", "-c", RELAY, "host.lima.internal", &gateway_port]);
    docker_ok(&args).await?;
    docker_ok(&["network", "connect", "--alias", "gateway", &net, &relay]).await?;

    // The improver's gateway grant, for this spike only.
    let (provider, improver_model) = s.improver_model.split_once('/').context("the improver model is provider/model")?;
    let grant_run = format!("taskbench-{}-improver", s.id);
    let (_, token) = crate::gateway::issue(state, &approval, Some(&grant_run), "improver", provider, &[improver_model.to_string()], crate::harness2_model::AGENT_OUTPUT_CAP, None, s.limit + Duration::from_secs(300))?;
    let env_file = dir.join("in/improver.env");
    let env = [
        ("HOME", "/work/home".to_string()), ("TMPDIR", "/work/tmp".to_string()), ("XDG_CONFIG_HOME", "/work/xdg/config".to_string()),
        ("XDG_DATA_HOME", "/work/xdg/data".to_string()), ("XDG_STATE_HOME", "/work/xdg/state".to_string()), ("XDG_CACHE_HOME", "/work/xdg/cache".to_string()),
        ("HARNESS2_RUNS_DIR", "/work/runs".to_string()), ("HARNESS2_IMPROVER_MODEL", s.improver_model.clone()), ("HARNESS2_SOLVER_MODEL", s.improver_model.clone()),
        ("HARNESS2_JUDGE_MODEL", s.improver_model.clone()), ("HARNESS2_JUDGE_API_KEY", "unused-mros-scores".to_string()), ("MROS_GATEWAY_TOKEN", token),
        ("MROS_PHASE", "taskbench-sweep".to_string()), ("MROS_TASKS", task.clone()), ("MROS_K", s.k.to_string()), ("MROS_MODES", s.modes.clone()), ("MROS_SEED", "42".to_string()),
        ("MROS_BASE_FINGERPRINT", crate::harness_registry::fingerprint(&base)),
    ];
    {
        use std::os::unix::fs::OpenOptionsExt;
        let mut f = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&env_file)?;
        std::io::Write::write_all(&mut f, env.iter().map(|(k, v)| format!("{k}={v}\n")).collect::<String>().as_bytes())?;
    }
    let driver = format!("{COMMON}\n{DRIVER}");
    let env_arg = env_file.display().to_string();
    let mut args = vec!["create", "--name", &improver, "--label", &label];
    args.extend_from_slice(&locked);
    args.extend_from_slice(&[
        "--network", &net, "--read-only", "--tmpfs", "/tmp:rw,exec,size=512m", "--volume", "/work", "--cpus", "2", "--memory", "3500m", "--memory-swap", "3500m",
        "--pids-limit", "2048", "--env-file", &env_arg, &image, "sh", "-c", "mkdir -p \"$HOME\" \"$TMPDIR\" && exec python -c \"$0\"", &driver,
    ]);
    let created = docker_ok(&args).await;
    let _ = std::fs::remove_file(&env_file);
    created?;
    let base_tar = dir.join("in/base-harness.tar").display().to_string();
    let tasks_tar = dir.join("in/tasks.tar").display().to_string();
    docker_ok(&["cp", &base_tar, &format!("{improver}:/work/base-harness.tar")]).await?;
    docker_ok(&["cp", &tasks_tar, &format!("{improver}:/work/tasks.tar")]).await?;
    docker_ok(&["start", &improver]).await?;

    // The broker: each request the sweep makes, run in R1.0's environment, its result handed back.
    let started = Instant::now();
    let mut handled: Vec<String> = vec![];
    let purpose = crate::runtimes::purpose_for(&ticket);
    let session = crate::runtimes::opencode::session_of(&ticket.id);
    loop {
        let running = docker_ok(&["inspect", "-f", "{{.State.Running}}", &improver]).await.map(|o| o.trim() == "true").unwrap_or(false);
        let listed = docker(&["exec", &improver, "ls", "/work/broker/requests"]).await.map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default();
        for rid in listed.split_whitespace().map(String::from).collect::<Vec<_>>() {
            let numbered = rid.len() <= 4 && rid.starts_with('r') && rid[1..].chars().all(|c| c.is_ascii_digit()) && !rid[1..].starts_with('0');
            if !numbered || handled.contains(&rid) {
                continue;
            }
            handled.push(rid.clone());
            let raw = docker(&["cp", &format!("{improver}:/work/broker/requests/{rid}"), "-"]).await?;
            let rollout_id = format!("tb-{}-{rid}", s.id);
            let (outcome, error) = match read_request(&rid, &raw.stdout) {
                Ok(req) if req.task != task => (None, Some(format!("it names {}, not this run's task", crate::harness_registry::shown(&req.task)))),
                Ok(req) => {
                    let candidate = req.harness.is_some();
                    let r = crate::evaluation::Rollout {
                        id: &rollout_id,
                        version: Some(&version),
                        harness: req.harness,
                        purpose: &purpose,
                        model: &model,
                        title: &ticket.title,
                        objective: &ticket.objective,
                        session_id: &session,
                        ticket_id: &ticket.id,
                        assignment_id: &a.id,
                        approval: &approval,
                        grant: None,
                        timeout: s.rollout_timeout,
                    };
                    match crate::evaluation::rollout(state, r).await {
                        Ok(o) => {
                            note(&s.id, |v| v["rollouts"].as_array_mut().unwrap().push(json!({ "request": rid, "run": req.run_id, "candidate": candidate, "exit": o.exit, "timedOut": o.timed_out, "events": o.events.len() })));
                            (Some(o), None)
                        }
                        Err(e) => (None, Some(format!("{e:#}"))),
                    }
                }
                Err(e) => (None, Some(format!("refused: {e:#}"))),
            };
            if let Some(e) = &error {
                note(&s.id, |v| v["rollouts"].as_array_mut().unwrap().push(json!({ "request": rid, "error": e })));
            }
            let files = result_files(state, &rid, outcome.as_ref(), error, None)?;
            let result = dir.join(format!("{rid}.result.tar"));
            std::fs::write(&result, tar_of(&files)?)?;
            docker_ok(&["cp", &result.display().to_string(), &format!("{improver}:/work/broker/results/{rid}.tar")]).await?;
            docker_ok(&["exec", &improver, "touch", &format!("/work/broker/results/{rid}.done")]).await?;
        }
        if !running {
            break;
        }
        if started.elapsed() > s.limit {
            let _ = docker(&["stop", "-t", "10", &improver]).await;
            bail!("the sweep ran past its {}-second limit", s.limit.as_secs());
        }
        tokio::time::sleep(Duration::from_secs(2)).await;
    }
    crate::gateway::revoke_for_run(state, &grant_run);
    let exit = docker_ok(&["inspect", "-f", "{{.State.ExitCode}}", &improver]).await?.trim().parse::<i64>().unwrap_or(-1);
    let logs = docker(&["logs", "--tail", "400", &improver]).await?;
    let log = format!("{}{}", String::from_utf8_lossy(&logs.stdout), String::from_utf8_lossy(&logs.stderr));
    std::fs::write(dir.join("improver.log"), &log)?;
    let runs = docker(&["cp", &format!("{improver}:/work/runs"), "-"]).await?;
    if runs.status.success() {
        std::fs::write(dir.join("runs.tar"), &runs.stdout)?;
    }
    drop(cleanup);
    // What the sweep's driver said it did, from its own lines (its record, not a score).
    let said: Vec<Value> = log.lines().filter_map(|l| l.strip_prefix("TASKBENCH ")).filter_map(|j| serde_json::from_str(j).ok()).collect();
    Ok(json!({ "exit": exit, "requests": handled, "task": task, "dir": dir, "said": said, "logTail": log.lines().rev().take(40).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>().join("\n") }))
}


// ---------- TaskBench as an improvement request's benchmark (R1.4a)

/// The failures evaluation can measure again on a rollout's own records, by their kind (R1.2's
/// signal keys): its report, and the checks that read only what the rollout handed back. A
/// development or held-out task must have failed on these, or a run couldn't show repair or
/// generalization on it.
pub const REMEASURABLE: &[&str] = &[
    "end:no-report", "end:report-not-valid", "check:artifact", "check:unchanged", "check:command:exited", "check:command:signal", "check:command:timed-out",
    // R2.8: a research stage's effort and format, measured again from a rollout's own records.
    "check:research:effort", "check:research:owed", "check:research:unverified", "check:research:fabricated",
];
/// The check kinds evaluation runs on a rollout: on its returned workspace, and (R2.8) a research
/// stage's criteria on its own records and calls.
const MEASURED_CHECKS: &[&str] = &["artifact", "unchanged", "command", "research"];

/// What R1.4b's evaluation scores a task by: a valid report always, and those of the ticket's
/// checks your mandate fixed that it can run on a rollout's returned workspace, each by its
/// index among the ticket's checks; the others, each with why not.
pub fn criteria(checks: &Value) -> (Vec<Value>, Vec<Value>) {
    let mut measured = vec![json!({ "kind": "report", "says": "done as production counts a turn done: a clean exit, a valid report of kind ready, and every check below passing" })];
    let mut not = vec![];
    for (i, c) in checks.as_array().into_iter().flatten().enumerate() {
        let kind = c["kind"].as_str().unwrap_or_default();
        let why = match kind {
            _ if c["by"] != "mandate" => Some("an agent proposed it: evaluation scores by your mandate's checks only"),
            k if MEASURED_CHECKS.contains(&k) => None,
            "metric" => Some("it needs a run, which evaluation can't start yet"),
            "citations" | "quoted-metrics" => Some("evaluation doesn't check evidence against the turn's records yet"),
            "rubric" => Some("evaluation has no judge yet"),
            _ => Some("evaluation doesn't run it"),
        };
        match why {
            None => {
                let mut c = c.clone();
                c["index"] = json!(i);
                measured.push(c);
            }
            Some(why) => not.push(json!({ "index": i, "kind": kind, "why": why })),
        }
    }
    (measured, not)
}

/// The roles a request's tasks may have.
const ROLES: [&str; 3] = ["development", "heldOut", "regression"];

/// What a turn's diagnosis and its ticket's checks make of it in `role`, or why it can't have
/// that role: the criteria evaluation scores it by, those it can't, and for a failure, what it
/// rests on. A development or held-out task failed on what evaluation measures again: each
/// strong signal of its cause (every strong signal, when its cause is undetermined) of a kind
/// among `REMEASURABLE`, and each check among them one of its criteria. A regression task went
/// right. R1.4's rule, apart from the records `freeze` reads.
pub fn task_of(role: &str, diagnosis: &Value, checks: &Value) -> Result<Value> {
    if !ROLES.contains(&role) {
        bail!("{role} isn't a task's role");
    }
    let (measured, not_measured) = criteria(checks);
    // The R1 revision (format 3): a task by its task criteria, measured whatever the turn reported.
    if diagnosis["version"].as_u64().is_some_and(|v| v >= 3) && diagnosis["taskOutcome"]["measured"] == true {
        return task_by_criteria(role, diagnosis, measured, not_measured);
    }
    match (role, diagnosis["difficulty"].as_bool()) {
        ("regression", Some(false)) => return Ok(json!({ "criteria": measured, "notMeasured": not_measured, "failure": null, "measure": "done" })),
        ("regression", _) => bail!("a regression task is a turn that went right, and this one had a difficulty"),
        (_, Some(true)) => {}
        _ => bail!("it had no difficulty to improve on"),
    }
    let cause = diagnosis["cause"].as_str();
    if cause == Some("research-outcome") || diagnosis["competing"].as_array().is_some_and(|c| c.iter().any(|x| x == "research-outcome")) {
        bail!("a research outcome may explain it (a result, or a refuted prediction), and a research outcome never feeds harness improvement");
    }
    let strong: Vec<&Value> = diagnosis["signals"].as_array().into_iter().flatten().filter(|s| s["strength"] == "strong" && cause.is_none_or(|c| s["cause"] == c)).collect();
    let mut keys: Vec<String> = strong.iter().filter_map(|s| s["key"].as_str().map(String::from)).collect();
    keys.sort();
    keys.dedup();
    if keys.is_empty() {
        bail!("what it failed on rests on no strong signal, so evaluation couldn't tell whether a candidate repairs it");
    }
    let again: Vec<&str> = keys.iter().map(String::as_str).filter(|k| !REMEASURABLE.contains(k)).collect();
    if !again.is_empty() {
        bail!("evaluation can't measure again what it failed on ({}), so repair or generalization on it couldn't be shown", again.join(", "));
    }
    let on: Vec<Option<u64>> = strong.iter().filter(|s| s["key"].as_str().is_some_and(|k| k.starts_with("check:"))).map(|s| s["evidence"][0]["check"].as_u64()).collect();
    if on.iter().any(|i| i.is_none_or(|i| !measured.iter().any(|m| m["index"] == i))) {
        bail!("it failed on a check evaluation doesn't score it by (an agent proposed it, or evaluation can't run it), so repair on it couldn't be shown");
    }
    let mut checks: Vec<u64> = on.into_iter().flatten().collect();
    checks.sort();
    checks.dedup();
    Ok(json!({
        "criteria": measured, "notMeasured": not_measured, "measure": "done",
        "failure": { "cause": cause, "certainty": diagnosis["certainty"], "keys": keys, "checks": checks, "says": diagnosis["says"] },
    }))
}

/// What a held turn's rollouts are scored by beside its task's own criteria (R3.3): the judged
/// criterion, from each rollout's own records, by its objective's pinned and calibrated judge.
pub const JUDGED_SAYS: &str = "no claim the rollout writes is held by its objective's calibrated claim judge (overstated, mislabelled, misattributed, not supported, contradicted, or an inference resting on one), none fails MROS's own evidence check, and it writes at least one, judged blind from the passages MROS froze";

/// `task_of`, for a turn MROS's claim judge held (R3.3): a turn with a quality record (R3.2) is a
/// judged-quality task whatever its diagnosis said, since the judge's holds weren't failures
/// before R3.2; any other turn is `task_of`'s.
pub fn task_of_turn(role: &str, diagnosis: &Value, checks: &Value, quality: Option<&Value>) -> Result<Value> {
    match quality {
        Some(q) => {
            if !ROLES.contains(&role) {
                bail!("{role} isn't a task's role");
            }
            let (measured, not_measured) = criteria(checks);
            task_by_quality(role, q, measured, not_measured)
        }
        None => task_of(role, diagnosis, checks),
    }
}

/// R3.3's rule for a held turn: a development or held-out task, scored by the judged criterion
/// beside its task's own (so its effort and format still count), by its criteria whatever it
/// reported. Its failure is its held claims, each with MROS's category and the papers it cites,
/// never the judge's own words. Never a regression task: a held turn didn't go right.
fn task_by_quality(role: &str, quality: &Value, mut measured: Vec<Value>, not_measured: Vec<Value>) -> Result<Value> {
    if role == "regression" {
        bail!("a regression task is a turn that went right, and MROS's claim judge held claims of this one");
    }
    let held: Vec<Value> = quality["held"].as_array().cloned().unwrap_or_default();
    if held.is_empty() {
        bail!("its quality record holds no claim");
    }
    let mut categories: Vec<String> = held.iter().filter_map(|h| h["category"].as_str().map(String::from)).collect();
    categories.sort();
    categories.dedup();
    measured.push(json!({ "kind": "judged", "says": JUDGED_SAYS }));
    let keys: Vec<String> = categories.iter().map(|c| format!("quality:{c}")).collect();
    let says = format!("MROS's claim judge held {} of its turn ({})", if held.len() == 1 { "1 claim".to_string() } else { format!("{} claims", held.len()) }, categories.join(", "));
    Ok(json!({
        "criteria": measured, "notMeasured": not_measured, "measure": "criteria",
        "failure": { "cause": "judged-quality", "certainty": "clear", "keys": keys, "checks": [], "categories": categories, "held": held, "says": says, "record": quality["record"], "stage": quality["stage"] },
    }))
}

/// R3.3: a held turn's signed quality record, as its task carries it: each held claim with the
/// papers it cites (from its record, as MROS verified it), and its objective's judge, with what
/// judging one rollout of it may take: as many calls as its turn's own claim links and novelty
/// works, at the mean of what its objective's judge calls cost (one call's worst case, if none
/// has). Refused when its objective's judge couldn't judge a rollout's claims so they count.
fn quality_task(state: &Shared, q: &crate::quality::Stored) -> Result<Value> {
    let (judge, mandate_approval) = crate::judge::pinned(state, &q.root_id)?.context("its objective pins no claim judge, so a rollout's claims couldn't be judged")?;
    if judge["calibration"].is_null() {
        bail!("its objective's claim judge holds no calibration, so a rollout's claims couldn't be judged so they count");
    }
    if judge["promptSha256"].as_str() != Some(crate::judge::prompts_sha256().as_str()) {
        bail!("MROS's claim judge prompts changed since its objective was approved, so its pinned judge can't be asked again");
    }
    let records = state.store.read(|c| crate::research::trusted(state, c, &q.root_id))?;
    let sources_of = |r: &crate::research::Record| -> Vec<String> {
        let mut out: Vec<String> = r.verification["links"].as_array().into_iter().flatten().filter(|l| l["status"] == "verified").filter_map(|l| l["source"].as_str().map(String::from)).collect();
        out.sort();
        out.dedup();
        out
    };
    let held: Vec<Value> = q
        .held
        .as_array()
        .into_iter()
        .flatten()
        .map(|h| {
            let mut h = h.clone();
            h["sources"] = json!(records.iter().find(|r| h["claim"] == r.id.as_str()).map(sources_of).unwrap_or_default());
            h
        })
        .collect();
    let calls: usize = records
        .iter()
        .filter(|r| r.author == q.assignment_id)
        .map(|r| match r.kind.as_str() {
            "claim" => r.verification["links"].as_array().map(|l| l.iter().filter(|l| l["status"] == "verified" && l["found"]["passageSha256"].is_string()).count()).unwrap_or(0),
            "novelty" => r.body["closestWorks"].as_array().map(Vec::len).unwrap_or(0) + 1,
            _ => 0,
        })
        .sum();
    let per_call = judge["perCallUsd"].as_f64().unwrap_or(0.0);
    // Its calibration's accuracy, as its signed record says (R2.5b), for the card.
    let accuracy = crate::calibration::list(state)?.into_iter().find(|c| c["id"] == judge["calibration"] && c["verified"] == true).and_then(|c| c["summary"]["accuracy"].as_f64());
    let mean: Option<f64> = state.store.read(|c| judge_mean_usd(c, &mandate_approval))?;
    Ok(json!({
        "record": q.id, "stage": q.stage, "held": held,
        "judge": {
            "calls": calls, "perCallUsd": per_call, "meanCallUsd": mean.filter(|m| *m > 0.0).unwrap_or(per_call),
            "model": judge["model"], "modelName": judge["modelName"], "calibration": judge["calibration"], "accuracy": accuracy, "sameModelAs": judge["sameModelAs"],
        },
    }))
}

/// The R1 revision's rule for a turn whose diagnosis is format 3. A development or held-out task
/// failed a criterion evaluation runs again (your mandate's artifact, unchanged or command check),
/// or its report failed; a regression task's criteria all passed, with a valid report. Never a
/// research outcome or an environmental limit as what failed. Its `measure` is what its rollouts
/// are counted by: its criteria, whatever a rollout reports, or for a failure of its report alone,
/// done as production counts a turn done.
fn task_by_criteria(role: &str, diagnosis: &Value, measured: Vec<Value>, not_measured: Vec<Value>) -> Result<Value> {
    let again: BTreeSet<u64> = measured.iter().filter_map(|m| m["index"].as_u64()).collect();
    let task = &diagnosis["taskOutcome"];
    let results: Vec<&Value> = task["criteria"].as_array().into_iter().flatten().collect();
    let report = diagnosis["reportValidity"]["report"].as_str().unwrap_or("missing");
    if role == "regression" {
        // No criteria of yours to measure: it went right by its ready report, as before.
        if task["result"] == "none" && diagnosis["difficulty"] == false {
            return Ok(json!({ "criteria": measured, "notMeasured": not_measured, "failure": null, "measure": "done" }));
        }
        if task["result"] != "passed" {
            bail!("a regression task is a turn whose criteria passed, and this one's were {}", task["result"].as_str().unwrap_or("not measured"));
        }
        if report != "valid" {
            bail!("a regression task is a turn whose criteria passed with a valid report, and this one's report was {report}");
        }
        if !results.iter().any(|c| c["index"].as_u64().is_some_and(|i| again.contains(&i))) {
            bail!("none of its criteria is one evaluation runs again, so a regression on it couldn't be shown");
        }
        return Ok(json!({ "criteria": measured, "notMeasured": not_measured, "failure": null, "measure": "criteria" }));
    }
    let cause = diagnosis["cause"].as_str();
    if cause == Some("research-outcome") || diagnosis["competing"].as_array().is_some_and(|c| c.iter().any(|x| x == "research-outcome")) {
        bail!("a research outcome may explain it (a result, or a refuted prediction), and a research outcome never feeds harness improvement");
    }
    if cause == Some("environmental") {
        bail!("its diagnosis is an environmental limit: a matter of its environment or its mandate, never of its harness");
    }
    let failed: Vec<u64> = results.iter().filter(|c| c["result"] == "failed").filter_map(|c| c["index"].as_u64()).collect();
    let measurable: Vec<u64> = failed.iter().copied().filter(|i| again.contains(i)).collect();
    let report_failed = report != "valid";
    if measurable.is_empty() && !report_failed {
        if !failed.is_empty() {
            bail!("it failed criteria evaluation doesn't run again (an agent proposed them, or evaluation can't run them), so repair on it couldn't be shown");
        }
        bail!("it failed no criterion and its report was valid: nothing evaluation measures again");
    }
    let mut keys: Vec<String> = diagnosis["signals"].as_array().into_iter().flatten().filter(|s| s["strength"] == "strong" && cause.is_none_or(|c| s["cause"] == c)).filter_map(|s| s["key"].as_str().map(String::from)).collect();
    keys.sort();
    keys.dedup();
    // R2.8: the research criteria it failed, by what fell short: MROS's measure, as recorded.
    let research: Vec<Value> = results
        .iter()
        .filter(|c| c["kind"] == "research" && c["result"] == "failed")
        .map(|c| {
            let unmet: Vec<Value> = c["effort"]["items"].as_array().into_iter().flatten().filter(|e| e["met"] == false).map(|e| json!({ "item": e["item"], "field": e["field"], "work": e["work"], "need": e["need"], "did": e["did"] })).collect();
            json!({ "index": c["index"], "stage": c["stage"], "unmet": unmet, "owed": c["format"]["owed"], "fabricated": c["format"]["fabricated"].as_array().map(Vec::len).unwrap_or(0), "unverified": c["format"]["unverified"].as_array().map(Vec::len).unwrap_or(0) })
        })
        .collect();
    Ok(json!({
        "criteria": measured, "notMeasured": not_measured, "measure": if measurable.is_empty() { "done" } else { "criteria" },
        "failure": { "cause": cause, "certainty": diagnosis["certainty"], "keys": keys, "checks": measurable, "report": report, "says": diagnosis["says"], "research": research },
    }))
}

/// A turn frozen as one of a request's tasks, or why it can't be one, read from its records:
/// an ended OpenCode turn of the profile's version, of the role its diagnosis allows
/// (`task_of`); a turn evaluation can start from now, as a rollout's start checks it (its
/// snapshot, its verdict, what you've marked private since); its git history and the prompt
/// the improver would get, scanned for credentials.
/// What its objective's claim judge's calls cost on average, as the gateway measured them, as each
/// turn's own cost is measured (`freeze`): a call's actual cost where its provider reports one, else
/// its estimate from the usage it reported, else its reservation; never a rejected call or one in
/// flight. None without calls, when a call's worst case stands in. Found live (2026-11-06): Meta
/// reports no actual cost, so a mean of actual costs found none, and TaskBench priced the
/// Research Critic's judge at a call's worst case, about 36 times what it measured.
fn judge_mean_usd(c: &rusqlite::Connection, mandate_approval: &str) -> Result<Option<f64>> {
    Ok(c.query_row(
        "SELECT AVG(COALESCE(actual_usd, estimated_usd, reserved_usd)) FROM model_calls WHERE role = 'verifier' AND approval_id = ?1 AND status NOT IN ('rejected', 'in_flight')",
        [mandate_approval],
        |r| r.get(0),
    )?)
}

pub async fn freeze(state: &Shared, assignment_id: &str, role: &str, profile: &str, version: &str) -> Result<Value> {
    if !ROLES.contains(&role) {
        bail!("{role} isn't a task's role");
    }
    let (a, ticket) = state.store.read(|c| {
        let a = crate::engine::verified_assignment(state, c, assignment_id)?;
        let t = crate::engine::verified_ticket(state, c, &a.ticket_id)?;
        Ok((a, t))
    })?;
    if a.status != "ended" {
        bail!("it hasn't ended");
    }
    if a.runtime != "opencode" {
        bail!("it ran on {}: the evaluation environment reproduces OpenCode 2.2.5 turns only, and a turn replayed on another runtime is not that turn", a.runtime);
    }
    if ticket.profile_id.as_deref() != Some(profile) || a.harness_version_id.as_deref() != Some(version) {
        bail!("it isn't a turn of this profile's harness version");
    }
    crate::runtimes::opencode::model_of(ticket.model.as_deref())?;
    let diagnosis = crate::diagnosis::decide(state, &a.id)?;
    // R3.3: a turn MROS's claim judge held is a judged-quality task, from its signed quality record.
    let quality = match state.store.read(|c| crate::quality::of_assignment(state, c, &a.id))? {
        Some((_, false)) => bail!("its quality record doesn't verify: it was changed outside MROS"),
        Some((q, true)) => Some(quality_task(state, &q)?),
        None => None,
    };
    let task = task_of_turn(role, &diagnosis, &ticket.checks, quality.as_ref())?;
    crate::snapshots::decide(state, &a).await?;
    crate::snapshots::checked_task(state, &a.id).await?;
    let (found, blobs, complete) = crate::snapshots::history_findings(&a.id).await?;
    if !found.is_empty() {
        bail!("its git history holds what looks like a credential, which a rollout's executor could read and send to its provider: {}", found.join("; "));
    }
    if !complete {
        bail!("its git history is more than the scan reads, so it can't be vouched for");
    }
    // What the improver gets of a development task: the ticket's title and objective, as the
    // turn was given them; never its criteria.
    let prompt = format!("{}\n\n{}\n", ticket.title, ticket.objective);
    let mut leaks: Vec<String> = crate::scan::builtin(&prompt).into_iter().map(|f| f.rule.to_string()).collect();
    leaks.extend(crate::scan::gitleaks(&prompt).unwrap_or_default().into_iter().map(|f| f.rule.to_string()));
    if !leaks.is_empty() {
        leaks.sort();
        leaks.dedup();
        bail!("its ticket's title or objective holds what looks like a credential ({}), and the improver's provider would get it", leaks.join(", "));
    }
    let cost: f64 = state.store.read(|c| {
        Ok(c.query_row(
            "SELECT COALESCE(SUM(COALESCE(actual_usd, estimated_usd, reserved_usd)), 0) FROM model_calls WHERE run_id = ?1 AND status NOT IN ('rejected', 'in_flight')",
            [&a.id],
            |r| r.get(0),
        )?)
    })?;
    Ok(json!({
        "assignment": a.id, "ticket": ticket.id, "role": role, "model": ticket.model,
        "prompt": prompt,
        "criteria": task["criteria"], "notMeasured": task["notMeasured"], "failure": task["failure"], "measure": task["measure"],
        "verdict": { "usable": true },
        "history": { "blobs": blobs, "clean": true },
        "turnCostUsd": cost,
        // R3.3: its objective's claim judge, for a judged-quality task: what judging a rollout takes.
        "judge": quality.as_ref().map(|q| q["judge"].clone()).unwrap_or(Value::Null),
        "root": ticket.root_id,
    }))
}

/// A TaskBench improvement request made from a draft, at your word: each of the draft's turns
/// frozen as a task, or left out with why (`freeze`), the request signed with them. Its
/// rollouts run one model, its development turns' own: a turn of another model is left out.
/// Returns the request and what was left out.
pub async fn request_from_draft(state: &Shared, draft_id: &str, options: &Value) -> Result<(crate::store::Improvement, Vec<Value>)> {
    let options = match options {
        Value::Null => json!({}),
        Value::Object(o) => {
            const KNOWN: [&str; 6] = ["k", "mode", "repeats", "usd", "minutes", "allowExposed"];
            if let Some(k) = o.keys().find(|k| !KNOWN.contains(&k.as_str())) {
                bail!("{} isn't an option of a TaskBench request ({})", crate::harness_registry::shown(k), KNOWN.join(", "));
            }
            for (k, ok) in [("k", o.get("k").is_none_or(Value::is_u64)), ("repeats", o.get("repeats").is_none_or(Value::is_u64)), ("minutes", o.get("minutes").is_none_or(Value::is_u64)), ("usd", o.get("usd").is_none_or(Value::is_number)), ("mode", o.get("mode").is_none_or(Value::is_string)), ("allowExposed", o.get("allowExposed").is_none_or(Value::is_boolean))] {
                if !ok {
                    bail!("{k} isn't of its type");
                }
            }
            options.clone()
        }
        _ => bail!("a TaskBench request's options are a JSON object"),
    };
    let draft = crate::drafts::draft(state, draft_id)?;
    let (profile, version) = (draft["profile"].as_str().unwrap_or_default().to_string(), draft["targetVersion"].as_str().unwrap_or_default().to_string());
    let mut frozen: Vec<(usize, String, Value)> = vec![];
    let mut refused: Vec<Value> = vec![];
    for (i, role) in ROLES.iter().enumerate() {
        for t in draft["tasks"][*role].as_array().into_iter().flatten() {
            let Some(aid) = t["assignment"].as_str() else { continue };
            if frozen.iter().any(|(_, a, _)| a == aid) || refused.iter().any(|r| r["assignment"] == aid) {
                continue;
            }
            match freeze(state, aid, role, &profile, &version).await {
                Ok(task) => frozen.push((i, aid.to_string(), task)),
                Err(e) => refused.push(json!({ "assignment": aid, "role": role, "why": format!("{e:#}") })),
            }
        }
    }
    let Some(model) = frozen.iter().find(|(i, _, _)| *i == 0).and_then(|(_, _, t)| t["model"].as_str()).map(String::from) else {
        let why: Vec<&str> = refused.iter().filter(|r| r["role"] == "development").filter_map(|r| r["why"].as_str()).collect();
        bail!("none of the draft's development turns can be a task: {}", if why.is_empty() { "it has none".to_string() } else { why.join("; ") });
    };
    let mut tasks = serde_json::Map::new();
    let mut lists: [Vec<String>; 3] = Default::default();
    let development_tickets: std::collections::BTreeSet<String> =
        frozen.iter().filter(|(i, _, t)| *i == 0 && t["model"] == model.as_str()).filter_map(|(_, _, t)| t["ticket"].as_str().map(String::from)).collect();
    for (i, aid, task) in frozen {
        if task["model"] != model.as_str() {
            refused.push(json!({ "assignment": aid, "role": ROLES[i], "why": format!("it ran on {}, and this request's rollouts run {model}, its development turns' model", task["model"].as_str().unwrap_or("no model")) }));
            continue;
        }
        if i > 0 && task["ticket"].as_str().is_some_and(|t| development_tickets.contains(t)) {
            refused.push(json!({ "assignment": aid, "role": ROLES[i], "why": "it is a turn of a development task's ticket: the improver works on that very prompt, so it can't be held out or a regression task" }));
            continue;
        }
        lists[i].push(aid.clone());
        tasks.insert(aid, task);
    }
    let (def, model_id) = crate::runtimes::opencode::model_of(Some(&model))?;
    let mut r = crate::improve::defaults(state);
    r.benchmark = "taskbench".into();
    r.profile_id = Some(profile);
    r.target_version_id = Some(version);
    r.roles.executor = crate::harness2_model::Role { provider: def.id.to_string(), model: model_id, reasoning_effort: "low".into() };
    r.roles.judge = r.roles.improver.clone();
    let [development, held_out, regression] = lists;
    r.tasks = crate::improve::Tasks { development, held_out, regression, exposed: vec![] };
    r.k = options["k"].as_u64().map(|k| k as u32).unwrap_or(1);
    r.mode = options["mode"].as_str().unwrap_or("parallel").to_string();
    r.repeats = options["repeats"].as_u64().map(|n| n as u32).unwrap_or(1);
    r.allow_incomplete = false;
    r.contributor_opt_in = false;
    r.frozen = Some(json!({ "version": 1, "draft": draft_id, "restsOnOneCase": draft["restsOnOneCase"] == true, "tasks": tasks, "refused": refused }));
    // A held-out or regression turn that isn't independent of the target (the exposure ledger:
    // a run that shaped the target developed on it, or on a turn of its ticket) is left out
    // with why, as a turn that can't be a task is. The run's start checks again.
    // R1.6d: at your request (`allowExposed`), a held-out turn refused only through the target's
    // lineage is kept instead, as exposed: evaluated, reported apart, never generalization.
    let x = exposure(state, &r)?;
    let (kept, left_out) = exposed_split(x["refused"].as_array().map(Vec::as_slice).unwrap_or_default(), options["allowExposed"].as_bool().unwrap_or(false));
    if !kept.is_empty() || !left_out.is_empty() {
        for (t, why) in &kept {
            r.tasks.held_out.retain(|a| a != t);
            r.tasks.exposed.push(t.clone());
            if let Some(task) = tasks.get_mut(t) {
                task["exposed"] = json!(why);
            }
        }
        for (t, role, why) in &left_out {
            r.tasks.held_out.retain(|a| a != t);
            r.tasks.regression.retain(|a| a != t);
            tasks.remove(t);
            refused.push(json!({ "assignment": t, "role": role, "why": format!("it isn't independent of the target: {why}") }));
        }
        r.frozen = Some(json!({ "version": 1, "draft": draft_id, "restsOnOneCase": draft["restsOnOneCase"] == true, "tasks": tasks, "refused": refused }));
    }
    let needed = crate::improve::Benchmark::estimate(&TaskBench, state, &r)["neededUsd"].as_f64().unwrap_or(1.0);
    r.limits.usd = match options["usd"].as_f64() {
        Some(usd) => usd,
        // What it needs with a margin, within the most a request may spend: one that needs more
        // shows it on its budget check.
        None => (((needed * 1.5).max(1.0) * 100.0).ceil() / 100.0).min(150.0),
    };
    r.limits.wall_clock_minutes = options["minutes"].as_u64().map(|m| m as u32).unwrap_or(120);
    let made = crate::improve::create_frozen(state, r)?;
    Ok((made, refused))
}

/// Whether the evaluation environment can run a request's rollouts: its image is built in
/// Colima, or what it's built from is in place (OpenCode's verified Linux build and `orx`'s
/// vendored crates).
fn environment() -> Value {
    let tag = crate::evaluation::image_tag();
    let built = std::process::Command::new("docker")
        .args(["--context", "colima", "image", "inspect", &tag])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|s| s.success());
    let opencode = crate::evaluation::tools_dir().join(crate::evaluation::OPENCODE_LINUX_FILE).is_file();
    let orx = crate::evaluation::orx_vendor_dir().is_dir();
    let (ok, detail) = match (built, opencode, orx) {
        (true, _, _) => (true, format!("the evaluation image {tag} is built")),
        (false, true, true) => (true, "the evaluation image is built when the run starts, from OpenCode's verified Linux build and orx's vendored crates".to_string()),
        _ => {
            let missing: Vec<&str> = [(!opencode).then_some("OpenCode's Linux build downloaded (R1.0a)"), (!orx).then_some("orx's crates vendored (workers/evaluation/vendor-orx.sh)")].into_iter().flatten().collect();
            (false, format!("the evaluation image isn't built, and building it needs {}", missing.join(" and ")))
        }
    };
    json!({ "id": "evaluation", "ok": ok, "detail": detail })
}

/// TaskBench: an improvement run's benchmark made of your agents' own turns, from a draft.
pub struct TaskBench;

impl TaskBench {
    pub(crate) fn frozen<'a>(r: &'a crate::improve::Request) -> Option<&'a serde_json::Map<String, Value>> {
        r.frozen.as_ref().and_then(|f| f["tasks"].as_object())
    }
}

/// A Harness² mode's tokens, as JobBench reads a request's mode.
pub(crate) fn modes_of(mode: &str) -> Vec<&'static str> {
    match mode {
        "sequential" => vec!["seq"],
        "both" => vec!["agg", "seq"],
        _ => vec!["agg"],
    }
}

fn price(role: &crate::harness2_model::Role) -> crate::providers::Price {
    crate::providers::get(&role.provider).and_then(|p| p.model(&role.model)).map(|m| m.price).unwrap_or(crate::providers::Price { input: 0.0, cached: 0.0, output: 0.0 })
}

/// A request's counts and expected cost, as JobBench's are counted (`harness2_model::counts`):
/// Harness² adapts per task, so each development task yields its own adopted harness per mode.
/// - The sweep (the executor's role): each development task's rollouts, k × (1 + 3 per mode).
/// - The improver's sessions: per development task and mode, 3k + 1 (one more when k > 1).
/// - Evaluation, MROS's own rollouts: repair, each development task under the base and its own
///   adopted harness per mode; generalization and regression, each held-out and regression
///   task under the base and every adopted harness. Each `repeats` times.
///
/// A task's rollout costs about what its turn did, measured by the gateway when it ran.
pub fn estimate_of(a: &crate::harness2_model::Assumptions, r: &crate::improve::Request) -> Value {
    let frozen = TaskBench::frozen(r).cloned().unwrap_or_default();
    let cached = (a.execution_input_tokens as f64 * a.execution_cached_share) as u64;
    let assumed = crate::providers::cost_usd(&price(&r.roles.executor), a.execution_input_tokens, cached, a.execution_output_tokens);
    let measured = |t: &str| frozen.get(t).and_then(|f| f["turnCostUsd"].as_f64()).filter(|c| *c > 0.0);
    let rollout = |t: &str| measured(t).unwrap_or(assumed);
    let (dev, held, reg, exp) = (&r.tasks.development, &r.tasks.held_out, &r.tasks.regression, &r.tasks.exposed);
    let (modes, k, repeats) = (modes_of(&r.mode).len() as u64, r.k as u64, r.repeats as u64);
    let arms = 1 + dev.len() as u64 * modes;
    let sessions = dev.len() as u64 * modes * (3 * k + 1 + u64::from(k > 1));
    let counts = json!({
        "sweepRollouts": dev.len() as u64 * k * (1 + 3 * modes),
        "improverSessions": sessions,
        "adopted": dev.len() as u64 * modes,
        "arms": arms,
        "repairRollouts": dev.len() as u64 * repeats * (1 + modes),
        "heldOutRollouts": held.len() as u64 * repeats * arms,
        "regressionRollouts": reg.len() as u64 * repeats * arms,
        "exposedRollouts": exp.len() as u64 * repeats * arms,
        "evaluationRollouts": dev.len() as u64 * repeats * (1 + modes) + (held.len() + reg.len() + exp.len()) as u64 * repeats * arms,
        // The R1 revision's reproduction gate: each development task once under the base harness.
        "reproductionRollouts": dev.len() as u64,
    });
    let sweep = dev.iter().map(|t| rollout(t) * (k * (1 + 3 * modes)) as f64).sum::<f64>() * a.retry_factor;
    let evaluation = (dev.iter().map(|t| rollout(t) * (1 + repeats * (1 + modes)) as f64).sum::<f64>() + held.iter().chain(reg).chain(exp).map(|t| rollout(t) * (repeats * arms) as f64).sum::<f64>()) * a.retry_factor;
    let per_session = crate::providers::cost_usd(&price(&r.roles.improver), a.improver_input_tokens, 0, a.improver_output_tokens);
    let improver = per_session * sessions as f64 * a.retry_factor;
    // R3.3: a judged-quality task's rollouts are each judged, every claim once, by its objective's
    // claim judge: each up to twice its turn's own calls (a rollout may write more claims than its
    // turn did), at the mean its objective's judge calls cost. Its reproduction rollout, its sweep
    // rollouts and its evaluation rollouts alike.
    let judge_of = |t: &str| frozen.get(t).map(|f| &f["judge"]).filter(|j| j.is_object());
    let calls_of = |t: &str| judge_of(t).map(|j| 2 * j["calls"].as_u64().unwrap_or(0).max(1)).unwrap_or(0);
    let mean_of = |t: &str| judge_of(t).and_then(|j| j["meanCallUsd"].as_f64()).unwrap_or(0.0);
    let judged_rollouts = |t: &str, development: bool| if judge_of(t).is_none() { 0 } else if development { 1 + k * (1 + 3 * modes) + repeats * (1 + modes) } else { repeats * arms };
    let all_tasks = || dev.iter().map(|t| (t, true)).chain(held.iter().chain(reg).chain(exp).map(|t| (t, false)));
    let judge_calls: u64 = all_tasks().map(|(t, d)| judged_rollouts(t, d) * calls_of(t)).sum();
    let verifier = all_tasks().map(|(t, d)| (judged_rollouts(t, d) * calls_of(t)) as f64 * mean_of(t)).sum::<f64>() * a.retry_factor;
    let verifier_headroom = all_tasks().filter_map(|(t, _)| judge_of(t).and_then(|j| j["perCallUsd"].as_f64())).fold(0.0, f64::max);
    // The gateway reserves a call's worst case before sending it, so each role needs that much
    // headroom above its estimate to make its last call.
    let cap = crate::harness2_model::AGENT_OUTPUT_CAP;
    let mut roles: Vec<(&str, f64, f64)> = vec![
        ("executor", sweep, crate::providers::cost_usd(&price(&r.roles.executor), 100_000, 0, cap)),
        ("improver", improver, crate::providers::cost_usd(&price(&r.roles.improver), 100_000, 0, cap)),
    ];
    if judge_calls > 0 {
        roles.push(("verifier", verifier, verifier_headroom));
    }
    roles.push(("evaluation", evaluation, crate::providers::cost_usd(&price(&r.roles.executor), 100_000, 0, cap)));
    let headroom: Vec<f64> = roles.iter().map(|(_, _, h)| *h).collect();
    let needed: f64 = roles.iter().map(|(_, e, h)| e + h).sum();
    // Each role's share of the limit, by what it needs; the last takes what's left, to the cent.
    let mut shares = serde_json::Map::new();
    let mut given = 0.0;
    for (i, (role, expected, headroom)) in roles.iter().enumerate() {
        let share = if i == roles.len() - 1 {
            ((r.limits.usd - given) * 100.0).round() / 100.0
        } else {
            let part = if needed > 0.0 { (expected + headroom) / needed } else { 1.0 / roles.len() as f64 };
            (r.limits.usd * part * 100.0).floor() / 100.0
        };
        given += share;
        shares.insert((*role).into(), json!(share));
    }
    let all: Vec<&String> = dev.iter().chain(held).chain(reg).collect();
    let per_task: serde_json::Map<String, Value> = all.iter().map(|t| ((*t).clone(), json!({ "rolloutUsd": rollout(t), "measured": measured(t).is_some() }))).collect();
    let mut counts = counts;
    let mut by_role = json!({ "executor": sweep, "improver": improver, "evaluation": evaluation });
    if judge_calls > 0 {
        counts["judgedRollouts"] = json!(all_tasks().map(|(t, d)| judged_rollouts(t, d)).sum::<u64>());
        counts["judgeCalls"] = json!(judge_calls);
        by_role["verifier"] = json!(verifier);
    }
    json!({
        "tasks": { "development": dev, "heldOut": held, "regression": reg, "exposed": exp },
        "counts": counts,
        "perTask": per_task,
        "perCallUsd": { "rollout": assumed, "improverSession": per_session },
        "byRole": by_role,
        "expectedUsd": sweep + improver + evaluation + if judge_calls > 0 { verifier } else { 0.0 },
        "headroomUsd": headroom.iter().sum::<f64>(),
        "neededUsd": needed,
        "spendLimitUsd": r.limits.usd,
        "shares": shares,
        "fitsLimit": needed <= r.limits.usd,
        "basis": "Each task's rollout costs about what its turn did, as the gateway measured it (a turn with no metered cost uses the assumed token counts). The improver's sessions are assumed, not measured: the least certain part. The gateway stops each role at its share of the limit; a run stopped there is reported as incomplete, never as a result.",
    })
}

impl crate::improve::Benchmark for TaskBench {
    fn id(&self) -> &'static str {
        "taskbench"
    }

    fn name(&self) -> &'static str {
        "TaskBench"
    }

    fn note(&self) -> &'static str {
        "Your agents' own research turns as tasks, made from a draft (a proposal's, or Improve from this failure): each turn replayed from its snapshot in the evaluation environment, scored by MROS's own checks."
    }

    fn tasks(&self, _state: &Shared) -> Vec<Value> {
        vec![]
    }

    fn validate(&self, r: &crate::improve::Request) -> Result<()> {
        if r.profile_id.is_none() || r.target_version_id.is_none() {
            bail!("a TaskBench request improves a profile's harness version");
        }
        let frozen = Self::frozen(r).context("a TaskBench request's tasks are frozen from a draft")?;
        if r.tasks.development.is_empty() {
            bail!("a TaskBench request needs at least one development task");
        }
        let mut seen = std::collections::BTreeSet::new();
        // An exposed task (R1.6d) was frozen held out, and carries why it isn't independent.
        for (role, list, exposed) in [("development", &r.tasks.development, false), ("heldOut", &r.tasks.held_out, false), ("regression", &r.tasks.regression, false), ("heldOut", &r.tasks.exposed, true)] {
            for t in list {
                if !seen.insert(t.as_str()) {
                    bail!("{} is in two roles", crate::harness_registry::shown(t));
                }
                let f = frozen.get(t).with_context(|| format!("{} has no frozen definition", crate::harness_registry::shown(t)))?;
                if f["role"] != role || f["assignment"] != t.as_str() || f["verdict"]["usable"] != true || f["history"]["clean"] != true || f["exposed"].is_string() != exposed {
                    bail!("{}'s frozen definition doesn't match its role", crate::harness_registry::shown(t));
                }
            }
        }
        if frozen.len() != seen.len() {
            bail!("its frozen tasks aren't exactly its tasks");
        }
        // The improver works on its development tasks' prompts: a turn of the same ticket can't
        // be held out or a regression task.
        let development_tickets: std::collections::BTreeSet<&str> = r.tasks.development.iter().filter_map(|t| frozen.get(t)).filter_map(|f| f["ticket"].as_str()).collect();
        for t in r.tasks.held_out.iter().chain(&r.tasks.regression).chain(&r.tasks.exposed) {
            if frozen.get(t).and_then(|f| f["ticket"].as_str()).is_some_and(|k| development_tickets.contains(k)) {
                bail!("{} is a turn of a development task's ticket, so it can't be held out or a regression task", crate::harness_registry::shown(t));
            }
        }
        if !(1..=2).contains(&r.k) || !(1..=3).contains(&r.repeats) || !matches!(r.mode.as_str(), "parallel" | "sequential" | "both") {
            bail!("k is 1 or 2, repeats 1 to 3, and the mode parallel, sequential or both");
        }
        if !(15..=720).contains(&r.limits.wall_clock_minutes) {
            bail!("the wall-clock limit must be between 15 minutes and 12 hours");
        }
        if !(0.01..=150.0).contains(&r.limits.usd) {
            bail!("the spend limit must be between $0.01 and $150");
        }
        for (name, role) in [("executor", &r.roles.executor), ("improver", &r.roles.improver)] {
            let def = crate::providers::get(&role.provider).filter(|p| p.kind == "model-api").with_context(|| format!("the {name} needs a model API, not {}", crate::harness_registry::shown(&role.provider)))?;
            let model = def.model(&role.model).with_context(|| format!("{} is not a {} model MROS knows", crate::harness_registry::shown(&role.model), def.name))?;
            if !model.tools {
                bail!("the {name} needs tool calling, which {} lacks", model.name);
            }
            if name == "improver" && model.data_use.is_some() {
                bail!("{} lets its provider train on what it's sent, and a TaskBench run sends its improver your turns' prompts and trajectories: choose another improver", model.name);
            }
        }
        Ok(())
    }

    fn estimate(&self, state: &Shared, r: &crate::improve::Request) -> Value {
        estimate_of(&crate::harness2_model::load(state).assumptions, r)
    }

    fn preconditions(&self, state: &Shared, r: &crate::improve::Request) -> Vec<Value> {
        let valid = self.validate(r);
        let mut checks = vec![json!({ "id": "config", "ok": valid.is_ok(), "detail": valid.err().map(|e| format!("{e:#}")).unwrap_or_else(|| "its tasks are frozen from its draft".into()) })];
        // The executor is the turns' own model on MROS's OpenCode, as production ran it: the
        // tool-call test (Harness²'s OpenCode) is the improver's only.
        let mut ready = crate::harness2_model::readiness(state, &[&r.roles.executor, &r.roles.improver]);
        for (check, own) in ready.iter_mut().zip(crate::harness2_model::readiness(state, &[&r.roles.improver])) {
            if check["id"] == "compatibility" {
                *check = own;
            }
        }
        checks.extend(ready);
        checks.push(environment());
        // Its target's pinned skill catalog (R1.7) must verify, to re-attach its candidates' skills.
        let skills = (|| -> Result<String> {
            let t = r.target_version_id.as_deref().context("it names no target version")?;
            let v = state.store.harness_version(t)?.context("its target version is gone")?;
            Ok(match crate::skills::pinned_for(state, &v.manifest["settings"])? {
                Some(p) => format!("its target pins the skill catalog {} ({} skills): a candidate's catalog skill is re-attached in full before it runs", p.id, p.packages.len()),
                None => "its target pins no skill catalog".to_string(),
            })
        })();
        checks.push(json!({ "id": "skills", "ok": skills.is_ok(), "detail": skills.unwrap_or_else(|e| format!("{e:#}")) }));
        // Its improver's provider gets the target harness whole, its pinned skills in full: none
        // of it may hold what looks like a credential.
        let harness = (|| -> Result<Value> {
            let t = r.target_version_id.as_deref().context("it names no target version")?;
            let v = state.store.harness_version(t)?.context("its target version is gone")?;
            let tree = crate::profiles::version_tree(state, t)?;
            Ok(harness_check(&tree, crate::skills::pinned_for(state, &v.manifest["settings"])?.as_ref(), &v.manifest["settings"]))
        })();
        checks.push(harness.unwrap_or_else(|e| json!({ "id": "harness", "ok": false, "detail": format!("{e:#}") })));
        // Its profile's improvement memory (R1.6b) must verify to seed it, or to say it has none.
        checks.push(match crate::memory::seed(state, r) {
            Ok(m) if m["version"].is_null() => json!({ "id": "memory", "ok": true, "detail": "its profile has no improvement memory yet: its improver starts with an empty library" }),
            Ok(m) => json!({ "id": "memory", "ok": true, "detail": format!("its profile's improvement memory {} verifies: {} of its lessons seed the improver, {} left out", m["version"].as_str().unwrap_or_default(), m["seeded"].as_array().map(Vec::len).unwrap_or(0), m["dropped"].as_array().map(Vec::len).unwrap_or(0)) }),
            Err(e) => json!({ "id": "memory", "ok": false, "detail": format!("{e:#}") }),
        });
        let frozen = Self::frozen(r).cloned().unwrap_or_default();
        let stale: Vec<String> = frozen.keys().filter(|t| crate::snapshots::verdict_of(state, t).ok().flatten().is_none_or(|v| v["usable"] != true)).cloned().collect();
        checks.push(json!({ "id": "tasks", "ok": stale.is_empty(), "detail": if stale.is_empty() { format!("each of its {} turns can still be an evaluation task (each is checked again when the run starts)", frozen.len()) } else { format!("these turns can't be evaluation tasks any more: {}", stale.join(", ")) } }));
        checks.push(match exposure(state, r) {
            Ok(x) => {
                let refused: Vec<String> = x["refused"].as_array().into_iter().flatten().map(|e| format!("{}: {}", e["task"].as_str().unwrap_or_default(), e["why"].as_str().unwrap_or_default())).collect();
                let allowed = x["allowed"].as_array().map(Vec::len).unwrap_or(0);
                let kept = if allowed > 0 { format!("; {} exposure(s) of the held-out tasks you kept as exposed, reported apart", allowed) } else { String::new() };
                let detail = if refused.is_empty() {
                    match x["listed"].as_array().map(Vec::len).unwrap_or(0) {
                        0 if allowed == 0 => "no earlier run used any of its tasks".to_string(),
                        n => format!("no held-out or regression task was developed on in its target's lineage ({n} earlier uses of its tasks, listed on its card){kept}"),
                    }
                } else {
                    format!("not independent of its target: {}", refused.join("; "))
                };
                json!({ "id": "exposure", "ok": refused.is_empty(), "detail": detail })
            }
            Err(e) => json!({ "id": "exposure", "ok": false, "detail": format!("its exposure couldn't be read: {e:#}") }),
        });
        let e = self.estimate(state, r);
        checks.push(json!({ "id": "budget", "ok": e["fitsLimit"] == true, "detail": format!("expected ${:.2} with the gateway's headroom (${:.2} needed) against the ${:.2} limit", e["expectedUsd"].as_f64().unwrap_or(0.0), e["neededUsd"].as_f64().unwrap_or(0.0), r.limits.usd) }));
        checks
    }

    fn proposal(&self, state: &Shared, r: &crate::improve::Request) -> Result<(String, String, Value, Value, f64)> {
        self.validate(r)?;
        let frozen = Self::frozen(r).cloned().unwrap_or_default();
        let e = self.estimate(state, r);
        // Each task by its turn and its ticket's title, and what a failure rests on.
        let task = |t: &String| {
            let f = &frozen[t.as_str()];
            let title: String = f["prompt"].as_str().unwrap_or_default().lines().next().unwrap_or_default().chars().take(80).collect();
            match f["failure"]["keys"].as_array() {
                Some(keys) => format!("{t} “{title}” (failed on {})", keys.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(", ")),
                None => format!("{t} “{title}”"),
            }
        };
        let list = |l: &[String]| if l.is_empty() { "none".to_string() } else { l.iter().map(task).collect::<Vec<_>>().join("; ") };
        // R1.6d: held out though not independent, kept at your request, each with why.
        let exposed_line = if r.tasks.exposed.is_empty() {
            String::new()
        } else {
            let each: Vec<String> = r.tasks.exposed.iter().map(|t| format!("{} ({})", task(t), frozen[t.as_str()]["exposed"].as_str().unwrap_or("not independent of the target"))).collect();
            format!(" Held out though not independent of the target, kept at your request: {}. Their results are reported apart: never as generalization, and never what makes a version evaluated or adoptable.", each.join("; "))
        };
        let refused = r.frozen.as_ref().and_then(|f| f["refused"].as_array()).map(Vec::len).unwrap_or(0);
        let one = r.frozen.as_ref().is_some_and(|f| f["restsOnOneCase"] == true);
        let adopted = e["counts"]["adopted"].as_u64().unwrap_or(0);
        let plural = |n: u64, one: &str, many: &str| if n == 1 { format!("1 {one}") } else { format!("{n} {many}") };
        let repeats = match r.repeats {
            1 => "once each".to_string(),
            n => format!("{n} times each"),
        };
        // Each earlier use of its tasks, by run; one that makes a task not independent refuses
        // the run at its start (its preconditions), and is named here too.
        let x = exposure(state, r)?;
        let uses: Vec<String> = x["listed"].as_array().into_iter().flatten().chain(x["refused"].as_array().into_iter().flatten()).map(|e| {
            let how = match (e["was"].as_str(), e["why"].as_str()) {
                (_, Some(why)) => format!("not independent: {why}"),
                (Some("development"), _) => "developed on".to_string(),
                (Some("memory"), _) => "drawn on as improvement memory".to_string(),
                (Some(_), _) => "evaluated on".to_string(),
                _ => "used".to_string(),
            };
            let turn = match (e["turn"].as_str(), e["task"].as_str()) {
                (Some(turn), Some(task)) if turn != task => format!(" (through {turn}, a turn of its ticket)"),
                _ => String::new(),
            };
            format!("{} {how} by run {}{turn}", e["task"].as_str().unwrap_or_default(), e["run"].as_str().unwrap_or_default())
        }).collect();
        let exposure_line = if uses.is_empty() { " No earlier run used any of its tasks.".to_string() } else { format!(" Earlier uses of its tasks: {}.", uses.join("; ")) };
        let no_held_out = if r.tasks.held_out.is_empty() { " With no held-out task, a run of it can show repair only: no improvement can be claimed from it." } else { "" };
        // What of its target's pinned skill catalog its improver is offered (R1.7b).
        let i = inputs(state, r)?;
        let offered: Vec<String> = i.offer["offered"].as_array().into_iter().flatten().filter_map(|o| o["name"].as_str().map(String::from)).collect();
        let left: Vec<String> = i.offer["leftOut"].as_array().into_iter().flatten().map(|o| format!("{} ({})", o["name"].as_str().unwrap_or_default(), o["why"].as_str().unwrap_or_default())).collect();
        let catalog_line = if offered.is_empty() && left.is_empty() {
            String::new()
        } else {
            format!(
                " Its improver is also offered the ORX skill catalog its target pins ({}), read-only: {} ({}), each its SKILL.md and scripts, which its provider gets too. A skill it copies into a candidate unchanged is that catalog package, kept in full and pinned; one it changes is the candidate's own.{}",
                i.offer["catalog"].as_str().unwrap_or_default(),
                if offered.len() == 1 { "1 skill".to_string() } else { format!("{} skills", offered.len()) },
                offered.join(", "),
                if left.is_empty() { String::new() } else { format!(" Left out, holding what looks like a credential: {}.", left.join("; ")) },
            )
        };
        // What memory its improver gets (R1.6b), and what of it is left out, with why.
        let m = crate::memory::seed(state, r)?;
        let memory_line = if m["version"].is_null() {
            " Its profile has no improvement memory yet: its improver starts with an empty library.".to_string()
        } else {
            let seeded: Vec<String> = m["seeded"].as_array().into_iter().flatten().map(|s| format!("“{}” (from run {})", s["title"].as_str().unwrap_or_default(), s["run"].as_str().unwrap_or_default())).collect();
            let dropped: Vec<String> = m["dropped"].as_array().into_iter().flatten().map(|d| format!("“{}” (from run {}): {}", d["title"].as_str().unwrap_or_default(), d["run"].as_str().unwrap_or_default(), d["why"].as_str().unwrap_or_default())).collect();
            let version = m["version"].as_str().unwrap_or_default();
            let gets = if seeded.is_empty() {
                format!(" Its improver gets none of its profile's improvement memory ({version}).")
            } else {
                format!(
                    " Its improver also gets {} of its profile's improvement memory ({version}), lessons Harness²'s improver wrote on earlier runs' development tasks, each with the harness it was written about: {}.",
                    if seeded.len() == 1 { "1 lesson".to_string() } else { format!("{} lessons", seeded.len()) },
                    seeded.join("; "),
                )
            };
            format!(
                "{gets}{} Held-out results, regressions and failed candidates are never part of it. If its profile's memory changes before the run starts, the run is refused: ask again.",
                if dropped.is_empty() { String::new() } else { format!(" Left out: {}.", dropped.join("; ")) },
            )
        };
        let detail = format!(
            "Development tasks, which its improver works on: {}. Held out, which it never sees: {}. Regression, turns that went right: {}.{}{}{}{}{}{}{} \
             Its improver's provider ({}/{}) gets the development tasks' prompts (each ticket's title and objective) and each one's trusted failure record (what MROS measured of its turn: each criterion with what it expects and what MROS found, the end of a command's output, its report's validity, its diagnosis), and each of their rollouts' trajectory, report and MROS's evaluation of it (each criterion expected against observed), all redacted and scanned; a rollout counts as delivered only when its task's criteria pass. Never a held-out or regression task, or its criteria or results. It also gets the target harness itself: its files and its pinned skills in full, scanned for credentials, with none found. \
             Every task's turn was scanned for credentials, its records and its git history, and none was found. \
             Its executor's provider ({}/{}) gets each rollout's turn as production's did: its workspace, its history and its input. \
             Candidate harnesses run only in containers on the Colima worker, never on this Mac; MROS reads them as data. \
             First, {} rollouts reproduce the development failures under the base harness: a task whose failure doesn't reproduce is left out, and if none reproduces the run ends there, with no improver session. Then about {} rollouts in the sweep, {} in evaluation (the base and {}, one per development task and mode, {}), and {} improver sessions: expected ${:.2}, limit ${:.2}, at most {} minutes. Restarting MROS ends the run. \
             MROS scores every rollout by its task's criteria, run on the workspace it hands back whatever it reported (a task whose report alone failed: as production counts a turn done), with its report's validity counted apart, and reports repair (the development tasks), generalization (held out) and regression apart, each with its sample size; a repaired development task alone is never called an improvement.",
            list(&r.tasks.development),
            list(&r.tasks.held_out),
            list(&r.tasks.regression),
            exposed_line,
            if refused > 0 { format!(" {refused} of the draft's turns were left out, each with why.") } else { String::new() },
            if one { " It rests on one case: the failure you chose to improve from, with no recurrence behind it." } else { "" },
            no_held_out,
            exposure_line,
            catalog_line,
            memory_line,
            r.roles.improver.provider, r.roles.improver.model,
            r.roles.executor.provider, r.roles.executor.model,
            e["counts"]["reproductionRollouts"], e["counts"]["sweepRollouts"], e["counts"]["evaluationRollouts"], plural(adopted, "adopted harness", "adopted harnesses"), repeats, e["counts"]["improverSessions"],
            e["expectedUsd"].as_f64().unwrap_or(0.0), r.limits.usd, r.limits.wall_clock_minutes,
        );
        // R3.3: its judged-quality tasks, their objective's judge on this card's own share, and the
        // pre-registered rule that alone may credit a candidate.
        let judged: Vec<&String> = r.tasks.development.iter().chain(&r.tasks.held_out).filter(|t| frozen[t.as_str()]["judge"].is_object()).collect();
        let judged_line = match judged.first().map(|t| &frozen[t.as_str()]["judge"]) {
            None => String::new(),
            Some(j) => {
                let same: Vec<&str> = j["sameModelAs"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
                let same = if same.is_empty() { String::new() } else { format!(", the same model as {} on its objective's team, so it isn't independent of them, and a candidate's gain may partly reflect agreement with its judgments", same.join(", ")) };
                let roots: BTreeSet<&str> = r.tasks.development.iter().chain(&r.tasks.held_out).chain(&r.tasks.regression).filter_map(|t| frozen[t.as_str()]["root"].as_str()).collect();
                let cluster = if roots.len() == 1 { " All its tasks come from one objective, so their results are correlated: what it shows holds within that objective, never beyond it." } else { "" };
                let calibration = match (j["calibration"].as_str(), j["accuracy"].as_f64()) {
                    (Some(c), Some(a)) => format!("its calibration {c}: {:.1}% of its cases labelled as accepted, mainly support cases", a * 100.0),
                    (Some(c), None) => format!("its calibration {c}"),
                    _ => "no calibration".to_string(),
                };
                format!(
                    " {} its tasks are turns MROS's claim judge held, scored also by the judged criterion: each claim a rollout writes is judged blind, from the passages MROS froze, by its objective's own pinned judge, {} ({calibration}){same}. About {} calls in all, paid from this card's judge share, ${:.2}, which no other role can spend. \
                     A candidate is credited only by MROS's pre-registered rule (docs/R3-PLAN.md, Amendment 1 § D): on its development task, its held claims, counted, at least one fewer and at least half gone; on every judged held-out task, no more than the base's; and on each, its supported claims no fewer than the base's less one, its claims failing MROS's own evidence check no more, and its effort and format still passing. Coverage, relevance and inference verdicts may only veto a candidate. Its improver sees a development task's held claims with MROS's categories, never the judge's reasons or a held-out verdict.{cluster}",
                    if judged.len() == 1 { "1 of".to_string() } else { format!("{} of", judged.len()) },
                    j["modelName"].as_str().or(j["model"].as_str()).unwrap_or_default(),
                    e["counts"]["judgeCalls"].as_u64().unwrap_or(0),
                    e["shares"]["verifier"].as_f64().unwrap_or(0.0),
                )
            }
        };
        let detail = format!("{detail}{judged_line}");
        let subject = run_subject(r, &i, &e);
        let expected = e["expectedUsd"].as_f64().unwrap_or(0.0);
        Ok(("TaskBench run".into(), detail, subject, e, expected))
    }

    fn start<'a>(&'a self, state: &'a Shared, r: &'a crate::improve::Request, improvement: Value, approval_id: &'a str, wrap: &'a (dyn Fn(Value) -> Value + Sync)) -> crate::improve::Boxed<'a, crate::store::Run> {
        Box::pin(start_run(state, r, improvement, approval_id, wrap))
    }

    /// What every run card reads (its run, outcome, usage and money), with TaskBench's own
    /// results apart (`taskbench`): JobBench's `results` stay null for it.
    fn run_view(&self, state: &Shared, run: &crate::store::Run) -> Result<Value> {
        let refine = run.run_dir.as_deref().map(|d| Path::new(d).join("refine"));
        let results = refine.as_ref().and_then(|d| std::fs::read(d.join("taskbench-results.json")).ok()).and_then(|b| serde_json::from_slice::<Value>(&b).ok());
        let r = &run.manifest["refinement"];
        let approval = r["approvalId"].as_str().and_then(|id| state.store.get_approval(id).ok().flatten());
        let outcome = match (run.status.as_str(), &results) {
            ("done", Some(r)) if r["complete"] == true => json!({ "status": "complete", "causes": [] }),
            ("done", Some(r)) if r["reproduced"] == false => json!({ "status": "not reproduced", "causes": r["causes"] }),
            ("done", Some(r)) => json!({ "status": "incomplete", "causes": r["causes"] }),
            ("queued" | "running", _) => json!({ "status": run.status, "causes": [] }),
            (status, _) => json!({ "status": "incomplete", "causes": [run.failure.clone().unwrap_or_else(|| format!("it ended {status}"))] }),
        };
        // Its roles' calls: the executor's and evaluation's grants are the run's, the improver's its own.
        let mut usage = state.store.usage_for_run(&run.id)?;
        usage.extend(state.store.usage_for_run(&format!("{}-improver", run.id))?);
        Ok(json!({
            "run": run, "results": null, "outcome": outcome, "usage": usage,
            "registry": state.store.harness_import(&run.id)?, "image": r["image"],
            "spentUsd": approval.as_ref().map(|a| a.spent_usd), "ceilingUsd": approval.as_ref().map(|a| a.max_usd),
            "taskbench": {
                "tasks": r["tasks"], "turns": r["turns"], "counts": r["counts"], "grants": r["grants"], "evaluationImage": r["evaluationImage"], "memory": r["memory"],
                "adopted": refine.as_ref().is_some_and(|d| d.join("inputs/adoption.tar").is_file()), "results": results,
            },
        }))
    }
}

/// When a TaskBench run ends, however it ended: what its sweep adopted becomes versions in the
/// registry (H2's import, from its adoption record), and its outcome an event. JobBench's
/// after-run step never runs on it.
pub fn after_run(state: &Shared, run_id: &str) {
    let Ok(Some(run)) = state.store.get_run(run_id) else { return };
    let ids = crate::store::EventIds::run(run_id);
    let results = run.run_dir.as_deref().and_then(|d| std::fs::read(std::path::Path::new(d).join("refine/taskbench-results.json")).ok()).and_then(|b| serde_json::from_slice::<Value>(&b).ok());
    let _ = state.store.record_event("taskbench-outcome", "mros", &ids, &json!({ "status": run.status, "results": results.is_some(), "evaluated": results.as_ref().map(|r| r["evaluated"].clone()).unwrap_or(Value::Null) }), None, None);
    // Its rollouts' containers and networks, which a restart mid-rollout leaves: each is
    // labelled with its rollout, whose name starts with the run's.
    let prefix = format!("{}-", short_of(run_id));
    for (list, remove) in [(["ps", "-a"], vec!["rm", "-f", "-v"]), (["network", "ls"], vec!["network", "rm"])] {
        let listed = std::process::Command::new("docker").args(["--context", "colima"]).args(list).args(["--filter", "label=mros.evaluation", "--format", "{{.ID}} {{.Label \"mros.evaluation\"}}"]).output();
        let Ok(listed) = listed else { continue };
        let ids: Vec<String> = String::from_utf8_lossy(&listed.stdout).lines().filter_map(|l| l.split_once(' ')).filter(|(_, label)| label.starts_with(&prefix)).map(|(id, _)| id.to_string()).collect();
        if !ids.is_empty() {
            let _ = std::process::Command::new("docker").args(["--context", "colima"]).args(&remove).args(&ids).output();
        }
    }
    if run.run_dir.as_deref().is_some_and(|d| std::path::Path::new(d).join("refine/inputs/adoption.tar").is_file()) {
        crate::harness_registry::import_after_run(state, run_id);
        // The lessons its sweep wrote: its profile's next improvement memory (R1.6).
        crate::memory::capture_after_run(state, run_id);
    }
}

// ---------- the run (R1.4b)

/// A rollout's time limit in a run (a test build may shorten it: `MROS_TEST_ROLLOUT_SECONDS`).
const ROLLOUT_MINUTES: u64 = 20;
/// Harness²'s seed for every run: its namespaces name it.
const SEED: u64 = 42;
const EXPERIMENT_SLUG: &str = "taskbench";

fn rollout_timeout() -> Duration {
    std::env::var("MROS_TEST_ROLLOUT_SECONDS").ok().filter(|_| cfg!(debug_assertions)).and_then(|v| v.parse().ok()).map(Duration::from_secs).unwrap_or(Duration::from_secs(ROLLOUT_MINUTES * 60))
}

/// A task's name as the improver's container knows it: its turn's id, hashed, so the
/// container holds none of MROS's own ids.
pub fn task_name(assignment_id: &str) -> String {
    format!("turn-{}", &crate::gateway::sha256_hex(assignment_id.as_bytes())[..10])
}

/// One of a run's turns: its records, verified, and what the run needs of it.
struct Turn {
    a: crate::engine::db::Assignment,
    ticket: crate::engine::db::Ticket,
    name: String,
    role: &'static str,
    /// Its criteria but its report: your mandate's checks evaluation runs, as its ticket holds them.
    checks: Vec<Value>,
    /// What its rollouts are counted by (the R1 revision): `criteria`, whatever a rollout reports,
    /// or `done` as production counts a turn done (a request frozen before it, or a failure of its
    /// report alone).
    measure: String,
    purpose: String,
    session: String,
    /// Its ticket's workspace, as MROS recorded it: the commit it started from, and its branch.
    base: Option<String>,
    branch: Option<String>,
    /// What it failed on, as frozen: for a judged-quality task (R3.3), its held claims' categories.
    failure: Value,
}

/// The request's turns, read now and checked as a rollout's start checks each.
async fn turns(state: &Shared, r: &crate::improve::Request) -> Result<Vec<Turn>> {
    let frozen = TaskBench::frozen(r).cloned().unwrap_or_default();
    let mut out = vec![];
    for (role, list) in [("development", &r.tasks.development), ("heldOut", &r.tasks.held_out), ("regression", &r.tasks.regression), ("exposed", &r.tasks.exposed)] {
        for id in list {
            let (a, ticket) = state.store.read(|c| {
                let a = crate::engine::verified_assignment(state, c, id)?;
                let t = crate::engine::verified_ticket(state, c, &a.ticket_id)?;
                Ok((a, t))
            })?;
            crate::snapshots::checked_task(state, id).await.with_context(|| format!("{id} can't be an evaluation task now"))?;
            let f = frozen.get(id).with_context(|| format!("{id} has no frozen definition"))?;
            let checks: Vec<Value> = f["criteria"].as_array().into_iter().flatten().filter(|c| c["kind"] != "report").cloned().collect();
            let ws: Option<crate::workspaces::Workspace> = std::fs::read(Path::new(&a.dir).join("workspace.json")).ok().and_then(|b| serde_json::from_slice(&b).ok());
            out.push(Turn {
                name: task_name(id),
                measure: f["measure"].as_str().unwrap_or("done").to_string(),
                role,
                purpose: crate::runtimes::purpose_for(&ticket),
                session: crate::runtimes::opencode::session_of(&ticket.id),
                base: ws.as_ref().and_then(|w| w.base.clone()),
                branch: ws.as_ref().and_then(|w| w.branch.clone()),
                failure: f["failure"].clone(),
                checks,
                a,
                ticket,
            });
        }
    }
    Ok(out)
}

/// What a run reads when it starts and its approval covers: the worker image by its content,
/// the evaluation image by its tag (the hash of what it is built from), and the target
/// version, its tree in Harness²'s layout.
struct Inputs {
    identity: Value,
    evaluation_image: String,
    base_tree: crate::harness_registry::Tree,
    base: Value,
    /// What its improver is seeded with: its profile's improvement memory, minus what the run
    /// evaluates (R1.6b, `memory::seed`).
    memory: Value,
    /// Its target's settings and the skill catalog they pin: what a candidate's skills are
    /// re-attached with before it runs (R1.7).
    reattach: crate::harness_registry::Reattach,
    /// What of that catalog its improver is offered, read-only (R1.7b, `catalog_offer`).
    offer: Value,
}

fn inputs(state: &Shared, r: &crate::improve::Request) -> Result<Inputs> {
    let identity = crate::measure::require_image()?;
    let target = r.target_version_id.as_deref().context("a TaskBench request improves a version")?;
    let v = state.store.harness_version(target)?.context("its target version is gone")?;
    let base_tree = crate::profiles::version_tree(state, target)?;
    let base = json!({ "versionId": target, "name": v.name, "digest": v.digest, "fingerprint": crate::harness_registry::fingerprint(&base_tree) });
    let memory = crate::memory::seed(state, r)?;
    let base_settings = v.manifest["settings"].clone();
    let pinned = crate::skills::pinned_for(state, &base_settings)?;
    let scanned = harness_check(&base_tree, pinned.as_ref(), &base_settings);
    if scanned["ok"] != true {
        bail!("{}", scanned["detail"].as_str().unwrap_or("its target harness holds what looks like a credential"));
    }
    let offer = catalog_offer(pinned.as_ref(), &base_settings);
    Ok(Inputs { identity, evaluation_image: crate::evaluation::image_tag(), base_tree, base, memory, reattach: crate::harness_registry::Reattach { base_settings, pinned }, offer })
}

/// Exactly what a run's approval covers, inside the request's own (`improve::wrap`).
fn run_subject(r: &crate::improve::Request, i: &Inputs, estimate: &Value) -> Value {
    json!({
        "benchmark": "taskbench", "image": i.identity, "evaluationImage": i.evaluation_image, "base": i.base,
        "tasks": { "development": r.tasks.development, "heldOut": r.tasks.held_out, "regression": r.tasks.regression, "exposed": r.tasks.exposed },
        "counts": estimate["counts"], "shares": estimate["shares"], "limits": { "usd": r.limits.usd, "minutes": r.limits.wall_clock_minutes },
        "rolloutSeconds": rollout_timeout().as_secs(), "seed": SEED,
        // Exactly what of its target's pinned skill catalog its improver is offered (R1.7b).
        "catalog": {
            "id": i.offer["catalog"], "digest": i.offer["digest"],
            "offered": i.offer["offered"].as_array().into_iter().flatten().map(|o| json!({ "name": o["name"], "digest": o["digest"] })).collect::<Vec<_>>(),
            "leftOut": i.offer["leftOut"].as_array().into_iter().flatten().map(|o| o["name"].clone()).collect::<Vec<_>>(),
        },
        // Exactly what memory its improver gets: a newer memory version refuses the run.
        "memory": {
            "version": i.memory["version"], "digest": i.memory["digest"],
            "seeded": i.memory["seeded"].as_array().into_iter().flatten().map(|s| json!({ "key": s["key"], "digest": s["digest"] })).collect::<Vec<_>>(),
            "dropped": i.memory["dropped"].as_array().into_iter().flatten().map(|d| d["key"].clone()).collect::<Vec<_>>(),
        },
    })
}

/// R1.7b: what of its target's pinned skill catalog a run's improver is offered, read-only: each
/// package's carried files (its `SKILL.md` and `scripts/`, all a harness can hold of it). An
/// unpinned package holding what looks like a credential is left out, named with why. A package
/// the target pins is never left out: its harness carries it in full whatever is offered, so it
/// is scanned whole with that harness (`target_flagged`), and a flagged one stops the run before
/// any offer is made. The offer is bound into the run's approval, and its files go to the
/// improver's provider.
pub fn catalog_offer(pinned: Option<&crate::skills::Pinned>, base_settings: &Value) -> Value {
    let Some(p) = pinned else { return json!({ "catalog": null, "digest": null, "offered": [], "leftOut": [] }) };
    let pinned_now: std::collections::BTreeSet<&str> = base_settings["skills"]["selected"].as_object().into_iter().flatten().map(|(n, _)| n.as_str()).collect();
    let (mut offered, mut left_out) = (vec![], vec![]);
    for pk in &p.packages {
        let carried: Vec<(&String, &Vec<u8>)> = pk.files.iter().filter(|(path, _)| crate::skills::carried(path)).collect();
        if carried.is_empty() {
            continue;
        }
        if !pinned_now.contains(pk.name.as_str()) {
            let mut rules = std::collections::BTreeSet::new();
            for (_, bytes) in &carried {
                rules.extend(crate::scan::scan(&String::from_utf8_lossy(bytes), true).into_iter().map(|f| f.rule));
            }
            if !rules.is_empty() {
                left_out.push(json!({ "name": pk.name, "why": format!("it holds what looks like a credential ({})", rules.into_iter().collect::<Vec<_>>().join(", ")) }));
                continue;
            }
        }
        let description = pk.files.get("SKILL.md").map(|b| crate::skills::front_matter(&String::from_utf8_lossy(b)).1.unwrap_or_default()).unwrap_or_default();
        offered.push(json!({ "name": pk.name, "digest": pk.digest, "pinned": pinned_now.contains(pk.name.as_str()), "description": description, "files": carried.iter().map(|(path, _)| path.as_str()).collect::<Vec<_>>() }));
    }
    json!({ "catalog": p.id, "digest": p.digest, "offered": offered, "leftOut": left_out })
}

/// R1.7: what of a run's target holds what looks like a credential, each named with its rules
/// (never its value). Its improver's provider gets the target harness whole, a pinned catalog
/// skill in full, so any one of them stops the run: unlike an unpinned catalog skill, it can't
/// be left out. A pinned skill is scanned as its harness holds it and as its catalog package
/// does, and reported by its name.
pub fn target_flagged(tree: &crate::harness_registry::Tree, pinned: Option<&crate::skills::Pinned>, base_settings: &Value) -> Vec<String> {
    let pinned_now: std::collections::BTreeSet<&str> = base_settings["skills"]["selected"].as_object().into_iter().flatten().map(|(n, _)| n.as_str()).collect();
    // Each file the provider gets: (the pinned skill it is of, if any; its path; its bytes).
    let mut files: Vec<(Option<&str>, &str, &[u8])> = tree
        .iter()
        .map(|(path, bytes)| match path.strip_prefix("skills/").and_then(|p| p.split_once('/')) {
            Some((name, rest)) if pinned_now.contains(name) => (Some(name), rest, bytes.as_slice()),
            _ => (None, path.as_str(), bytes.as_slice()),
        })
        .collect();
    for pk in pinned.into_iter().flat_map(|p| &p.packages).filter(|pk| pinned_now.contains(pk.name.as_str())) {
        for (path, bytes) in &pk.files {
            if tree.get(&format!("skills/{}/{path}", pk.name)) != Some(bytes) {
                files.push((Some(pk.name.as_str()), path.as_str(), bytes.as_slice()));
            }
        }
    }
    let text = |b: &[u8]| String::from_utf8_lossy(b).to_string();
    // One scan of it all first: a clean target, the usual case, costs one gitleaks run.
    let all = crate::scan::scan(&files.iter().map(|(_, _, b)| text(b)).collect::<Vec<_>>().join("\n"), true);
    if all.is_empty() {
        return vec![];
    }
    let mut by: std::collections::BTreeMap<Option<&str>, Vec<String>> = std::collections::BTreeMap::new();
    for (skill, path, bytes) in &files {
        let rules: std::collections::BTreeSet<String> = crate::scan::scan(&text(bytes), true).into_iter().map(|f| f.rule).collect();
        if !rules.is_empty() {
            by.entry(*skill).or_default().push(format!("{path}: {}", rules.into_iter().collect::<Vec<_>>().join(", ")));
        }
    }
    if by.is_empty() {
        let rules: std::collections::BTreeSet<String> = all.into_iter().map(|f| f.rule).collect();
        return vec![format!("its files taken together ({})", rules.into_iter().collect::<Vec<_>>().join(", "))];
    }
    by.into_iter()
        .flat_map(|(skill, found)| match skill {
            Some(name) => vec![format!("the pinned skill {name} ({})", found.join("; "))],
            None => found.into_iter().map(|f| match f.split_once(": ") {
                Some((path, rules)) => format!("{path} ({rules})"),
                None => f,
            }).collect(),
        })
        .collect()
}

/// R1.7: the precondition `target_flagged` makes; a run's inputs refuse what it refuses.
pub fn harness_check(tree: &crate::harness_registry::Tree, pinned: Option<&crate::skills::Pinned>, base_settings: &Value) -> Value {
    let flagged = target_flagged(tree, pinned, base_settings);
    if flagged.is_empty() {
        return json!({ "id": "harness", "ok": true, "detail": "its target harness was scanned for credentials, its pinned skills in full, and none was found: its improver's provider gets it whole" });
    }
    json!({ "id": "harness", "ok": false, "detail": format!("its target harness holds what looks like a credential: {}; its improver's provider would get the whole harness, its pinned skills in full", flagged.join("; ")) })
}

/// The offered catalog as the improver's task files hold it (`skill-catalog/`): each offered
/// package's carried files under its name, and an `INDEX.md` that says what they are and what
/// copying one does. Nothing of a package left out.
pub fn catalog_files(pinned: &crate::skills::Pinned, offer: &Value) -> Vec<(String, Vec<u8>)> {
    let mut out = vec![];
    let mut index = format!(
        "# The ORX skill catalog this harness pins ({}), read-only\n\nEach folder here is a catalog skill: its SKILL.md and its scripts, all a harness holds of it. A skill folder copied from here unchanged into the harness's skills/ is that catalog package: MROS keeps it in full and pins it. A skill you change, after copying it or in the harness, is the harness's own.\n\n",
        pinned.id
    );
    for o in offer["offered"].as_array().into_iter().flatten() {
        let Some(pk) = o["name"].as_str().and_then(|n| pinned.packages.iter().find(|p| p.name == n)) else { continue };
        index.push_str(&format!("- {}{}: {}\n", pk.name, if o["pinned"] == true { " (in the harness now)" } else { "" }, o["description"].as_str().unwrap_or_default()));
        for path in o["files"].as_array().into_iter().flatten().filter_map(Value::as_str) {
            if let Some(bytes) = pk.files.get(path) {
                out.push((format!("{}/{path}", pk.name), bytes.clone()));
            }
        }
    }
    out.insert(0, ("INDEX.md".to_string(), index.into_bytes()));
    out
}

/// What a run's containers and rollouts are named by: `tb` and its id's first 12 characters.
fn short_of(run_id: &str) -> String {
    format!("tb{}", run_id.trim_start_matches("run_").chars().take(12).collect::<String>())
}

/// A TaskBench run's roles whose share of the money is spent, as the gateway refused them
/// (`on_budget_refusal`): what they do next can't be measured, so it is never counted failed.
fn exhausted_roles() -> &'static std::sync::Mutex<std::collections::HashSet<(String, String)>> {
    static E: OnceLock<std::sync::Mutex<std::collections::HashSet<(String, String)>>> = OnceLock::new();
    E.get_or_init(Default::default)
}

/// The gateway refused a call of one of a TaskBench run's roles at its share (R1.4b).
pub fn on_budget_refusal(run_id: &str, role: &str) {
    exhausted_roles().lock().unwrap().insert((run_id.to_string(), role.to_string()));
}

fn exhausted(run_id: &str, role: &str) -> bool {
    exhausted_roles().lock().unwrap().contains(&(run_id.to_string(), role.to_string()))
}

/// The run's gateway tokens, one per role, each held to its share.
struct Tokens {
    executor: String,
    evaluation: String,
    improver: String,
    /// The improver's grants are revoked when its sweep ends, before evaluation.
    improver_key: String,
}

/// What `drive` needs of the run.
struct Plan {
    run_id: String,
    approval: crate::store::Approval,
    turns: Vec<Turn>,
    inputs: Inputs,
    model: String,
    improver_model: String,
    improver_effort: String,
    editable: Value,
    k: u32,
    modes: Vec<&'static str>,
    repeats: u32,
    wall: Duration,
    max_sweep_rollouts: u64,
    /// The request it runs, and its id: what its exposure is recorded from (R1.4b).
    request: crate::improve::Request,
    improvement_id: String,
}

impl Plan {
    fn turn(&self, name: &str) -> Option<&Turn> {
        self.turns.iter().find(|t| t.name == name)
    }
    fn short(&self) -> String {
        short_of(&self.run_id)
    }
}

async fn start_run(state: &Shared, r: &crate::improve::Request, improvement: Value, approval_id: &str, wrap: &(dyn Fn(Value) -> Value + Sync)) -> Result<crate::store::Run> {
    use crate::improve::Benchmark as _;
    let b = &TaskBench;
    b.validate(r)?;
    crate::providers::require_reachable(state, &[r.roles.executor.provider.as_str(), r.roles.improver.provider.as_str()]).await?;
    let unmet: Vec<String> = b.preconditions(state, r).into_iter().filter(|p| p["ok"] != true).map(|p| format!("{}: {}", p["id"].as_str().unwrap_or(""), p["detail"].as_str().unwrap_or(""))).collect();
    if !unmet.is_empty() {
        bail!("not started; unmet: {}", unmet.join("; "));
    }
    let turns = turns(state, r).await?;
    let inputs = inputs(state, r)?;
    let estimate = b.estimate(state, r);
    // The evaluation image: built now unless it is there (the only step with network access),
    // before the approval is used, so a failed build leaves it unused.
    let built = tokio::task::spawn_blocking(crate::evaluation::ensure_image).await??;
    if built != inputs.evaluation_image {
        bail!("the evaluation image built as {built}, not the {} its approval names", inputs.evaluation_image);
    }
    let covered = wrap(run_subject(r, &inputs, &estimate));
    // Its profile's improvement memory changed since its approval (R1.6b): said as that, its card's
    // warning, rather than as an approval for something else.
    if let Some(approved) = state.store.get_approval(approval_id)? {
        if let Some(why) = crate::memory::memory_changed(&approved.subject["run"]["memory"], &covered["run"]["memory"]) {
            bail!("{why}: nothing was started. Ask for its run's approval again");
        }
    }
    let approval = crate::approvals::consume(state, approval_id, crate::improve::APPROVAL_KIND, &crate::approvals::subject_sha(&covered))?;
    let improvement_id = improvement["id"].as_str().context("the request has no id")?.to_string();
    let project = crate::measure::ensure_project(state)?;
    let experiment = match state.store.list_experiments(&project)?.into_iter().find(|e| e.slug == EXPERIMENT_SLUG) {
        Some(e) => e,
        None => state.store.insert_experiment(
            &project,
            None,
            EXPERIMENT_SLUG,
            "TaskBench: your agents' own turns",
            "taskbench",
            "Harness²'s sweep on a profile's own failed turns, then the base and each adopted harness on those turns (repair), on held-out turns the improver never saw (generalization) and on turns that went right (regression), each scored by MROS's own checks. A difference is reported with its sample size, never as an improvement on its own.",
            "taskbench (driven by MROS)",
            &json!({}),
            None,
            "colima",
        )?,
    };
    let modes = modes_of(&r.mode);
    let wall = Duration::from_secs(std::env::var("MROS_TEST_WALL_CLOCK_SECONDS").ok().filter(|_| cfg!(debug_assertions)).and_then(|v| v.parse().ok()).unwrap_or(u64::from(r.limits.wall_clock_minutes) * 60));
    let shares = estimate["shares"].clone();
    let share = |role: &str| shares[role].as_f64().unwrap_or(0.0).min(approval.max_usd);
    let (def, model_id) = crate::runtimes::opencode::model_of(Some(&format!("{}/{}", r.roles.executor.provider, r.roles.executor.model)))?;
    let max_output = crate::runtimes::opencode::max_output_of(def, &model_id);
    let ttl = wall + Duration::from_secs(600);
    let mut tokens: Option<Tokens> = None;
    let names: Vec<(String, &str)> = turns.iter().map(|t| (t.name.clone(), t.a.id.as_str())).collect();
    let counts = estimate["counts"].clone();
    let (run, cancel) = crate::runs::start_driven(state, &experiment, "taskbench (driven by MROS)", |run_id, _dir| {
        let improver_key = format!("{run_id}-improver");
        let (g1, executor) = crate::gateway::issue(state, &approval, Some(run_id), "executor", def.id, std::slice::from_ref(&model_id), max_output, Some(share("executor")), ttl)?;
        let (g2, evaluation) = crate::gateway::issue(state, &approval, Some(run_id), "evaluation", def.id, std::slice::from_ref(&model_id), max_output, Some(share("evaluation")), ttl)?;
        let issued = crate::gateway::issue(state, &approval, Some(&improver_key), "improver", &r.roles.improver.provider, std::slice::from_ref(&r.roles.improver.model), crate::harness2_model::AGENT_OUTPUT_CAP, Some(share("improver")), ttl);
        let (g3, improver) = match issued {
            Ok(x) => x,
            Err(e) => {
                crate::gateway::revoke_for_run(state, run_id);
                return Err(e);
            }
        };
        tokens = Some(Tokens { executor, evaluation, improver, improver_key });
        Ok(json!({
            "schema": 1, "runId": run_id, "createdAt": crate::store::now_ms(),
            "experiment": { "id": experiment.id, "slug": experiment.slug, "title": experiment.title },
            "refinement": {
                "benchmark": "taskbench", "approvalId": approval.id, "ceilingUsd": approval.max_usd, "improvementId": improvement_id,
                "config": { "k": r.k, "mode": r.mode, "repeats": r.repeats, "splitSeed": SEED }, "image": inputs.identity, "evaluationImage": inputs.evaluation_image,
                "baseHarness": inputs.base,
                "memory": inputs.memory,
                "tasks": {
                    "improvement": turns.iter().filter(|t| t.role == "development").map(|t| t.name.clone()).collect::<Vec<_>>(),
                    "heldOut": turns.iter().filter(|t| t.role == "heldOut").map(|t| t.name.clone()).collect::<Vec<_>>(),
                    "regression": turns.iter().filter(|t| t.role == "regression").map(|t| t.name.clone()).collect::<Vec<_>>(),
                    "exposed": turns.iter().filter(|t| t.role == "exposed").map(|t| t.name.clone()).collect::<Vec<_>>(),
                },
                "turns": names.iter().map(|(n, a)| (n.clone(), json!(a))).collect::<serde_json::Map<_, _>>(),
                "counts": counts,
                "grants": [ { "role": "executor", "id": g1.id, "budgetUsd": share("executor") }, { "role": "evaluation", "id": g2.id, "budgetUsd": share("evaluation") }, { "role": "improver", "id": g3.id, "budgetUsd": share("improver") } ],
                "rolloutSeconds": rollout_timeout().as_secs(),
            },
            "limits": { "wallClockSeconds": wall.as_secs() },
        }))
    })?;
    let tokens = tokens.context("the run's tokens were not issued")?;
    // Its tasks' exposure is recorded once the reproduction gate has run, before its improver sees
    // anything (`drive`).
    let max_sweep_rollouts = estimate["counts"]["sweepRollouts"].as_u64().unwrap_or(0) * 2;
    let plan = Plan {
        run_id: run.id.clone(), approval, turns, inputs, model: format!("{}/{}", r.roles.executor.provider, r.roles.executor.model),
        improver_model: format!("{}/{}", r.roles.improver.provider, r.roles.improver.model),
        improver_effort: if r.roles.improver.provider == "meta" { r.roles.improver.reasoning_effort.clone() } else { String::new() },
        editable: crate::improve::editable_spec(&r.editable), k: r.k, modes, repeats: r.repeats, wall, max_sweep_rollouts,
        request: r.clone(), improvement_id,
    };
    let s = state.clone();
    tokio::spawn(async move {
        let started = Instant::now();
        let outcome = drive(&s, &plan, &tokens, cancel.clone(), started).await;
        crate::gateway::revoke_for_run(&s, &tokens.improver_key);
        let cancelled = s.store.get_run(&plan.run_id).ok().flatten().is_some_and(|r| r.cancel_requested);
        let (status, failure) = match outcome {
            Ok(()) => ("done", None),
            Err(_) if cancelled => ("cancelled", Some("cancelled by you".to_string())),
            Err(e) => ("failed", Some(format!("{e:#}"))),
        };
        crate::runs::finish_driven(&s, &plan.run_id, status, failure.as_deref()).await;
    });
    Ok(run)
}

/// Appends `line` to the run's log, redacted.
pub(crate) fn log_line(state: &Shared, run_id: &str, line: &str) {
    let path = crate::paths::run_dir(run_id).join("output.log");
    let line = crate::procs::redact(line, &state.redaction());
    if let Ok(mut f) = std::fs::OpenOptions::new().append(true).create(true).open(&path) {
        let _ = std::io::Write::write_all(&mut f, format!("{line}\n").as_bytes());
    }
}

fn stopped(state: &Shared, run_id: &str) -> bool {
    state.store.get_run(run_id).ok().flatten().is_none_or(|r| r.cancel_requested)
}

/// The whole run: its sweep, then evaluation, then its results. A cancel, its wall clock or
/// an error ends it; a restart does too (`runs::recover`).
async fn drive(state: &Shared, p: &Plan, t: &Tokens, cancel: std::sync::Arc<tokio::sync::Notify>, started: Instant) -> Result<()> {
    let refine = crate::paths::run_dir(&p.run_id).join("refine");
    std::fs::create_dir_all(refine.join("inputs"))?;
    log_line(state, &p.run_id, &format!("# TaskBench: {} development, {} held-out, {} regression task(s); k={}, modes {}, {} repeat(s)", p.turns.iter().filter(|t| t.role == "development").count(), p.turns.iter().filter(|t| t.role == "heldOut").count(), p.turns.iter().filter(|t| t.role == "regression").count(), p.k, p.modes.join(","), p.repeats));
    // The R1 revision's gate: each development failure reproduced under the base harness first.
    let (reproduction, left_out) = reproduce(state, p, t, cancel.clone(), started, &refine).await?;
    let development = p.turns.iter().filter(|t| t.role == "development").count();
    if left_out.len() == development {
        log_line(state, &p.run_id, "# not reproduced: no development failure reproduced under the base harness, so no improver session runs");
        let results = json!({
            "reproduced": false, "reproduction": reproduction, "leftOut": left_out, "evaluated": 0, "planned": 0, "complete": false,
            "causes": ["no development failure reproduced under the base harness: no improver session ran"],
            "arms": [], "repair": [], "generalization": [], "regression": [], "exposed": [], "skipped": [],
            "heldOut": p.turns.iter().filter(|t| t.role == "heldOut").count(),
            "note": "Not reproduced: each development task passed or couldn't be measured under the base harness, so there was no failure for a candidate to repair. Nothing is claimed about these tasks.",
        });
        write_new(&refine.join("taskbench-results.json"), &serde_json::to_vec_pretty(&results)?)?;
        return Ok(());
    }
    // Its tasks' exposure (R1.4b), before its improver sees anything: the development tasks the gate
    // kept (one it left out was never shown to the improver), and its held-out, regression and
    // memory as before. A run that ends "not reproduced" showed it nothing, and records none.
    let mut shown = p.request.clone();
    let left_out_turns: BTreeSet<String> = p.turns.iter().filter(|t| left_out.contains(&t.name)).map(|t| t.a.id.clone()).collect();
    shown.tasks.development.retain(|a| !left_out_turns.contains(a));
    record_exposure(state, &p.run_id, &p.improvement_id, &shown, &p.inputs.memory).context("its exposure couldn't be recorded")?;
    let causes = sweep(state, p, t, cancel.clone(), started, &refine, &left_out).await?;
    crate::gateway::revoke_for_run(state, &t.improver_key);
    let mut results = evaluate(state, p, t, cancel, started, &refine, causes, &left_out).await?;
    results["reproduced"] = json!(true);
    results["reproduction"] = json!(reproduction);
    results["leftOut"] = json!(left_out);
    write_new(&refine.join("taskbench-results.json"), &serde_json::to_vec_pretty(&results)?)?;
    log_line(state, &p.run_id, &format!("# evaluation: {} rollout(s) scored", results["evaluated"]));
    Ok(())
}

/// The R1 revision's reproduction gate: each development task once under the base harness, scored
/// as evaluation scores it, before any improver session (its rollouts are evaluation's, on its
/// share). One whose failure doesn't reproduce (it passed, or couldn't be measured) is left out,
/// saying so, and nothing is claimed about it. Returns the records and the names left out.
async fn reproduce(state: &Shared, p: &Plan, t: &Tokens, cancel: std::sync::Arc<tokio::sync::Notify>, started: Instant, refine: &Path) -> Result<(Vec<Value>, BTreeSet<String>)> {
    let id = p.short();
    let records = refine.join("reproduction");
    std::fs::create_dir_all(&records)?;
    let checker = crate::evaluation::CheckContainer { image: p.inputs.evaluation_image.clone(), label: format!("mros.run={}", p.run_id) };
    let (mut out, mut left_out) = (vec![], BTreeSet::new());
    for (n, turn) in p.turns.iter().filter(|t| t.role == "development").enumerate() {
        if stopped(state, &p.run_id) {
            bail!("cancelled by you");
        }
        if started.elapsed() > p.wall {
            bail!("it ran past its {}-minute limit", p.wall.as_secs() / 60);
        }
        let rollout_id = format!("{id}-p{}", n + 1);
        let score = if exhausted(&p.run_id, "evaluation") {
            json!({ "outcome": "unavailable", "why": "evaluation's share of the money was spent" })
        } else if exhausted(&p.run_id, "verifier") && turn.failure["cause"] == "judged-quality" {
            json!({ "outcome": "unavailable", "why": "the claim judge's share of the money was spent" })
        } else {
            let r = crate::evaluation::Rollout {
                id: &rollout_id, version: p.inputs.base["versionId"].as_str(), harness: None, purpose: &turn.purpose, model: &p.model,
                title: &turn.ticket.title, objective: &turn.ticket.objective, session_id: &turn.session, ticket_id: &turn.ticket.id, assignment_id: &turn.a.id,
                approval: &p.approval, grant: Some(&t.evaluation), timeout: rollout_timeout(),
            };
            match crate::evaluation::rollout(state, r).await {
                Ok(o) => score(state, turn, &o, &rollout_id, &records, &checker, cancel.clone(), (&p.approval.id, &p.run_id)).await,
                Err(e) => json!({ "outcome": "unavailable", "why": format!("the rollout didn't run: {e:#}") }),
            }
        };
        let (reproduced, why) = reproduction_of(&turn.failure, &score);
        if !reproduced {
            left_out.insert(turn.name.clone());
        }
        log_line(state, &p.run_id, &format!("# reproduction rollout {rollout_id} on {}: {}", turn.name, if reproduced { "its failure reproduced" } else { why.as_str().unwrap_or("not reproduced") }));
        let record = json!({ "rollout": rollout_id, "task": turn.name, "turn": turn.a.id, "reproduced": reproduced, "why": why, "score": score });
        write_new(&records.join(format!("{rollout_id}.json")), &serde_json::to_vec_pretty(&record)?)?;
        out.push(record);
    }
    Ok((out, left_out))
}

fn write_new(path: &Path, bytes: &[u8]) -> Result<()> {
    use std::io::Write as _;
    let mut f = std::fs::OpenOptions::new().write(true).create_new(true).open(path).with_context(|| format!("{} exists", path.display()))?;
    f.write_all(bytes)?;
    Ok(())
}

/// Harness²'s sweep in the improver's container, each rollout it asks for run by MROS in the
/// evaluation environment, then what it adopted copied out (`inputs/adoption.tar`).
async fn sweep(state: &Shared, p: &Plan, t: &Tokens, cancel: std::sync::Arc<tokio::sync::Notify>, started: Instant, refine: &Path, left_out: &BTreeSet<String>) -> Result<Vec<String>> {
    let id = p.short();
    let dir = refine.join("sweep");
    std::fs::create_dir_all(dir.join("in"))?;
    // Only the development tasks whose failure reproduced.
    let development: Vec<&Turn> = p.turns.iter().filter(|t| t.role == "development" && !left_out.contains(&t.name)).collect();
    // What the improver's container gets: the base harness, and each development task's prompt
    // (its ticket's title and objective) and its trusted failure record (the R1 revision: what
    // MROS measured of its turn, at your direction); never a held-out or regression task, or
    // anything of one.
    let base_files: Vec<(String, Vec<u8>)> = p.inputs.base_tree.iter().map(|(path, b)| (format!("base-harness/{path}"), b.clone())).collect();
    std::fs::write(dir.join("in/base-harness.tar"), tar_of(&base_files)?)?;
    let mut prompts: Vec<(String, Vec<u8>)> = development.iter().map(|d| (format!("tasks/{}/prompt.txt", d.name), format!("{}\n\n{}\n", d.ticket.title, d.ticket.objective).into_bytes())).collect();
    for d in &development {
        prompts.push((format!("tasks/{}/files/failure-record.md", d.name), failure_record(state, &d.a.id)?.into_bytes()));
    }
    // R1.7b: its target's pinned skill catalog, offered read-only with each development task's
    // files (Harness² copies them into the improver's context as `source/`).
    if let Some(pinned) = p.inputs.reattach.pinned.as_ref() {
        let files = catalog_files(pinned, &p.inputs.offer);
        for d in &development {
            prompts.extend(files.iter().map(|(rel, bytes)| (format!("tasks/{}/files/skill-catalog/{rel}", d.name), bytes.clone())));
        }
    }
    std::fs::write(dir.join("in/tasks.tar"), tar_of(&prompts)?)?;
    // R1.6b: the improvement memory its approval covers, as Harness²'s library holds it: the
    // seeded entries' lessons and harnesses, read back by hash, nothing else.
    let memory = crate::memory::seed_files(&crate::harness_registry::registry(state), &p.inputs.memory)?;
    if !memory.is_empty() {
        std::fs::write(dir.join("in/memory.tar"), tar_of(&memory)?)?;
    }
    let image = p.inputs.identity["tag"].as_str().context("the worker image has no tag")?.to_string();
    let run_label = format!("mros.run={}", p.run_id);
    let label = format!("mros.taskbench={id}");
    let net = format!("mros-tb-{id}");
    let relay = format!("mros-tb-relay-{id}");
    let improver = format!("mros-tb-improver-{id}");
    let locked = ["--cap-drop", "ALL", "--security-opt", "no-new-privileges", "--user", "10001:10001"];
    docker_ok(&["network", "create", "--internal", "--label", &run_label, "--label", &label, &net]).await?;
    let ip = host_ip().await?;
    let host = format!("host.lima.internal:{ip}");
    let gateway_port = state.gateway_port.to_string();
    let mut args = vec!["run", "-d", "--name", &relay, "--label", &run_label, "--label", &label];
    args.extend_from_slice(&locked);
    args.extend_from_slice(&["--read-only", "--pids-limit", "64", "--memory", "256m", "--network", "bridge", "--add-host", &host, RELAY_IMAGE, "python3", "-I", "-c", RELAY, "host.lima.internal", &gateway_port]);
    docker_ok(&args).await?;
    docker_ok(&["network", "connect", "--alias", "gateway", &net, &relay]).await?;
    let env_file = dir.join("in/improver.env");
    let tasks_listed = development.iter().map(|d| d.name.clone()).collect::<Vec<_>>().join(",");
    let env = [
        ("HOME", "/work/home".to_string()), ("TMPDIR", "/work/tmp".to_string()), ("XDG_CONFIG_HOME", "/work/xdg/config".to_string()),
        ("XDG_DATA_HOME", "/work/xdg/data".to_string()), ("XDG_STATE_HOME", "/work/xdg/state".to_string()), ("XDG_CACHE_HOME", "/work/xdg/cache".to_string()),
        ("HARNESS2_RUNS_DIR", "/work/runs".to_string()), ("HARNESS2_IMPROVER_MODEL", p.improver_model.clone()), ("HARNESS2_SOLVER_MODEL", p.improver_model.clone()),
        ("HARNESS2_JUDGE_MODEL", p.improver_model.clone()), ("HARNESS2_JUDGE_API_KEY", "unused-mros-scores".to_string()), ("MROS_GATEWAY_TOKEN", t.improver.clone()),
        ("MROS_IMPROVER_EFFORT", p.improver_effort.clone()), ("MROS_PHASE", "taskbench-sweep".to_string()), ("MROS_TASKS", tasks_listed),
        ("MROS_K", p.k.to_string()), ("MROS_MODES", p.modes.join(",")), ("MROS_SEED", SEED.to_string()), ("MROS_ADOPT", "1".to_string()),
        ("MROS_EDITABLE", p.editable.to_string()), ("MROS_BASE_FINGERPRINT", p.inputs.base["fingerprint"].as_str().unwrap_or_default().to_string()),
        ("MROS_ROLLOUT_WAIT", (rollout_timeout().as_secs() + 600).to_string()),
    ];
    {
        use std::os::unix::fs::OpenOptionsExt;
        let mut f = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&env_file)?;
        std::io::Write::write_all(&mut f, env.iter().map(|(k, v)| format!("{k}={v}\n")).collect::<String>().as_bytes())?;
    }
    let driver = format!("{COMMON}\n{DRIVER}");
    let env_arg = env_file.display().to_string();
    let mut args = vec!["create", "--name", &improver, "--label", &run_label, "--label", &label];
    args.extend_from_slice(&locked);
    args.extend_from_slice(&[
        "--network", &net, "--read-only", "--tmpfs", "/tmp:rw,exec,size=512m", "--volume", "/work", "--cpus", "2", "--memory", "3500m", "--memory-swap", "3500m",
        "--pids-limit", "2048", "--env-file", &env_arg, &image, "sh", "-c", "mkdir -p \"$HOME\" \"$TMPDIR\" && exec python -c \"$0\"", &driver,
    ]);
    let created = docker_ok(&args).await;
    let _ = std::fs::remove_file(&env_file);
    created?;
    docker_ok(&["cp", &dir.join("in/base-harness.tar").display().to_string(), &format!("{improver}:/work/base-harness.tar")]).await?;
    docker_ok(&["cp", &dir.join("in/tasks.tar").display().to_string(), &format!("{improver}:/work/tasks.tar")]).await?;
    if dir.join("in/memory.tar").is_file() {
        docker_ok(&["cp", &dir.join("in/memory.tar").display().to_string(), &format!("{improver}:/work/memory.tar")]).await?;
    }
    let lessons = p.inputs.memory["seeded"].as_array().map(Vec::len).unwrap_or(0);
    log_line(state, &p.run_id, &format!("# its improver is seeded with {lessons} lesson(s) of its profile's improvement memory, {} left out", p.inputs.memory["dropped"].as_array().map(Vec::len).unwrap_or(0)));
    docker_ok(&["start", &improver]).await?;
    log_line(state, &p.run_id, "# the sweep started in the improver's container");

    // The broker: each rollout the sweep asks for, run by MROS from its turn's snapshot, and
    // scored by its task's criteria (the R1 revision), its command checks in the evaluation
    // container.
    let checker = crate::evaluation::CheckContainer { image: p.inputs.evaluation_image.clone(), label: run_label.clone() };
    let scored_dir = dir.join("scored");
    std::fs::create_dir_all(&scored_dir)?;
    let mut handled: Vec<String> = vec![];
    let mut rollouts = 0u64;
    let stop = loop {
        let running = docker_ok(&["inspect", "-f", "{{.State.Running}}", &improver]).await.map(|o| o.trim() == "true").unwrap_or(false);
        let listed = docker(&["exec", &improver, "ls", "/work/broker/requests"]).await.map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default();
        for rid in listed.split_whitespace().map(String::from).collect::<Vec<_>>() {
            let numbered = rid.len() <= 5 && rid.starts_with('r') && rid[1..].chars().all(|c| c.is_ascii_digit()) && !rid[1..].starts_with('0');
            if !numbered || handled.contains(&rid) {
                continue;
            }
            handled.push(rid.clone());
            let raw = docker(&["cp", &format!("{improver}:/work/broker/requests/{rid}"), "-"]).await?;
            let rollout_id = format!("{id}-s{}", &rid[1..]);
            let (outcome, error, scored) = match read_request(&rid, &raw.stdout) {
                Ok(req) => match p.turn(&req.task).filter(|turn| turn.role == "development" && !left_out.contains(&turn.name)) {
                    None => (None, Some(format!("it names {}, not one of this run's development tasks", crate::harness_registry::shown(&req.task))), None),
                    Some(_) if rollouts >= p.max_sweep_rollouts => (None, Some(format!("the sweep asked for more than {} rollouts, twice its schedule", p.max_sweep_rollouts)), None),
                    Some(_) if exhausted(&p.run_id, "executor") => (None, Some("the executor's share of the money is spent: no more rollouts".to_string()), None),
                    Some(turn) => {
                        rollouts += 1;
                        let candidate = req.harness.is_some();
                        // R1.7: a candidate runs with its catalog skills re-attached in full, as it
                        // would be registered and adopted; one that can't be isn't run at all
                        // (never the base in its place).
                        match req.harness.map(|t| crate::skills::reattach(&t, &p.inputs.reattach.base_settings, p.inputs.reattach.pinned.as_ref()).map(|d| d.tree)).transpose() {
                            Err(e) => {
                                log_line(state, &p.run_id, &format!("# sweep rollout {rid} ({}): its skills can't be re-attached: {e:#}", turn.name));
                                (None, Some(format!("its skills can't be re-attached: {e:#}")), None)
                            }
                            Ok(harness) => {
                                let r = crate::evaluation::Rollout {
                                    id: &rollout_id, version: p.inputs.base["versionId"].as_str(), harness, purpose: &turn.purpose, model: &p.model,
                                    title: &turn.ticket.title, objective: &turn.ticket.objective, session_id: &turn.session, ticket_id: &turn.ticket.id, assignment_id: &turn.a.id,
                                    approval: &p.approval, grant: Some(&t.executor), timeout: rollout_timeout(),
                                };
                                let ran = crate::evaluation::rollout(state, r).await;
                                log_line(state, &p.run_id, &format!("# sweep rollout {rid} ({}, {}): {}", turn.name, if candidate { "a candidate" } else { "the base" }, match &ran { Ok(o) => format!("exit {}{}", o.exit, if o.timed_out { ", timed out" } else { "" }), Err(e) => format!("{e:#}") }));
                                match ran {
                                    Ok(o) => {
                                        let s = score(state, turn, &o, &rollout_id, &scored_dir, &checker, cancel.clone(), (&p.approval.id, &p.run_id)).await;
                                        log_line(state, &p.run_id, &format!("# sweep rollout {rid} scored: {}", s["outcome"].as_str().unwrap_or("?")));
                                        (Some(o), None, Some(s))
                                    }
                                    Err(e) => (None, Some(format!("{e:#}")), None),
                                }
                            }
                        }
                    }
                },
                Err(e) => (None, Some(format!("refused: {e:#}")), None),
            };
            // A scored rollout delivered only when its task's measure passed.
            let score_or_unmeasured = scored.or_else(|| outcome.as_ref().map(|_| json!({ "outcome": "unavailable" })));
            let files = result_files(state, &rid, outcome.as_ref(), error, score_or_unmeasured.as_ref())?;
            let result = dir.join(format!("{rid}.result.tar"));
            std::fs::write(&result, tar_of(&files)?)?;
            docker_ok(&["cp", &result.display().to_string(), &format!("{improver}:/work/broker/results/{rid}.tar")]).await?;
            docker_ok(&["exec", &improver, "touch", &format!("/work/broker/results/{rid}.done")]).await?;
        }
        if !running {
            break None;
        }
        if stopped(state, &p.run_id) {
            break Some("cancelled by you".to_string());
        }
        if started.elapsed() > p.wall {
            break Some(format!("it ran past its {}-minute limit", p.wall.as_secs() / 60));
        }
        tokio::select! {
            _ = tokio::time::sleep(Duration::from_secs(2)) => {}
            _ = cancel.notified() => {}
        }
    };
    if stop.is_some() {
        let _ = docker(&["stop", "-t", "10", &improver]).await;
    }
    let exit = docker_ok(&["inspect", "-f", "{{.State.ExitCode}}", &improver]).await.ok().and_then(|o| o.trim().parse::<i64>().ok()).unwrap_or(-1);
    let logs = docker(&["logs", "--tail", "2000", &improver]).await?;
    for line in String::from_utf8_lossy(&logs.stdout).lines().chain(String::from_utf8_lossy(&logs.stderr).lines()) {
        log_line(state, &p.run_id, line);
    }
    let adoption = docker(&["cp", &format!("{improver}:/work/adoption"), "-"]).await?;
    if adoption.status.success() && !adoption.stdout.is_empty() {
        write_new(&refine.join("inputs/adoption.tar"), &adoption.stdout)?;
    }
    let store = docker(&["cp", &format!("{improver}:/work/runs"), "-"]).await?;
    if store.status.success() {
        std::fs::write(refine.join("store-at-exit.tar"), &store.stdout)?;
    }
    for name in [&improver, &relay] {
        let _ = docker(&["rm", "-f", "-v", name]).await;
    }
    let _ = docker(&["network", "rm", &net]).await;
    log_line(state, &p.run_id, &format!("# the sweep ended (exit {exit}) after {} rollout(s)", rollouts));
    if let Some(why) = stop {
        bail!("{why}");
    }
    if exit != 0 {
        bail!("Harness²'s sweep exited with status {exit}");
    }
    if !refine.join("inputs/adoption.tar").is_file() {
        bail!("the sweep recorded nothing it adopted");
    }
    // What a role's spent share kept the sweep from doing: it ran, but not as scheduled.
    let mut causes = vec![];
    for (role, what) in [("executor", "the sweep's executor"), ("improver", "the improver")] {
        if exhausted(&p.run_id, role) {
            causes.push(format!("{what}'s share of the money was spent during the sweep"));
        }
    }
    Ok(causes)
}

/// One evaluation rollout's arm: the base (0), or an adopted harness for its task and mode.
struct Arm {
    number: u64,
    task: String,
    mode: String,
    /// The tree it runs, its catalog skills re-attached (R1.7); `None` for the base (arm 0), which
    /// runs the target version itself.
    tree: Option<crate::harness_registry::Tree>,
    /// The digest of the version it is, re-attached: what its import must register (R1.7).
    digest: Option<String>,
    skills: Value,
}

/// The base and each adopted harness that its request allows, on its own development task
/// (repair) and on every held-out and regression task, `repeats` times; each rollout scored by
/// MROS's own checks. Results are counts with their sample sizes, never a claim.
async fn evaluate(state: &Shared, p: &Plan, t: &Tokens, cancel: std::sync::Arc<tokio::sync::Notify>, started: Instant, refine: &Path, mut causes: Vec<String>, left_out: &BTreeSet<String>) -> Result<Value> {
    let (adoption, trees, bases, refused) = crate::harness_registry::adopted_arms(&refine.join("inputs/adoption.tar"))?;
    let components = |tree: &crate::harness_registry::Tree| -> Result<Vec<crate::harness_registry::Component>> { Ok(crate::harness_registry::from_opencode_tree(tree)?.into_iter().map(|(c, _)| c).collect()) };
    let editable: Vec<String> = p.editable["roles"].as_array().into_iter().flatten().filter_map(|r| r.as_str().map(String::from)).collect();
    let mut arms = vec![Arm { number: 0, task: String::new(), mode: String::new(), tree: None, digest: None, skills: Value::Null }];
    let mut skipped: Vec<Value> = refused;
    for a in adoption["arms"].as_array().into_iter().flatten() {
        let number = a["arm"].as_u64().unwrap_or(0);
        if let Some(why) = a["skip"].as_str() {
            skipped.push(json!({ "arm": number, "task": a["task"], "mode": a["mode"], "why": why }));
            continue;
        }
        let Some(tree) = trees.get(&number.to_string()) else { continue };
        // What it changed, checked again here as data, against the sweep's base stage for its
        // task and mode as Harness² normalized it (its README stubs included), as the adoption
        // step compared: a role the request doesn't allow gets no rollout.
        let key = format!("{}/{}", a["task"].as_str().unwrap_or_default(), a["mode"].as_str().unwrap_or_default());
        let (before, after) = match (bases.get(&key).map(|b| components(b)), components(tree)) {
            (Some(Ok(before)), Ok(after)) => (before, after),
            (None, _) => {
                skipped.push(json!({ "arm": number, "why": "the sweep's base stage for its task and mode is missing from the adoption record" }));
                continue;
            }
            (Some(Err(e)), _) | (_, Err(e)) => {
                skipped.push(json!({ "arm": number, "why": format!("its tree isn't a harness MROS reads: {e:#}") }));
                continue;
            }
        };
        let verdict = crate::improve::verdict(&before, &after, &editable);
        if verdict["outside"].as_array().is_some_and(|o| !o.is_empty()) {
            skipped.push(json!({ "arm": number, "why": format!("it changes {}, which this request doesn't let its candidates change", verdict["outside"]) }));
            continue;
        }
        if p.turn(a["task"].as_str().unwrap_or_default()).is_none_or(|turn| turn.role != "development") {
            skipped.push(json!({ "arm": number, "why": "it names no development task of this run" }));
            continue;
        }
        // R1.7: its catalog skills re-attached in full, as it would be registered and adopted.
        let done = match crate::skills::reattach(tree, &p.inputs.reattach.base_settings, p.inputs.reattach.pinned.as_ref()) {
            Ok(done) => done,
            Err(e) => {
                skipped.push(json!({ "arm": number, "why": format!("its skills can't be re-attached: {e:#}") }));
                continue;
            }
        };
        let digest = match components(&done.tree) {
            Ok(c) => crate::harness_registry::digest(&crate::harness_registry::manifest_with(&c, done.settings.clone())),
            Err(e) => {
                skipped.push(json!({ "arm": number, "why": format!("its tree isn't a harness MROS reads: {e:#}") }));
                continue;
            }
        };
        arms.push(Arm { number, task: a["task"].as_str().unwrap_or_default().to_string(), mode: a["mode"].as_str().unwrap_or_default().to_string(), skills: done.report(), tree: Some(done.tree), digest: Some(digest) });
    }
    // Each rollout: (arm, task), every repeat.
    let mut planned: Vec<(&Arm, &Turn, u32)> = vec![];
    for repeat in 1..=p.repeats {
        for arm in &arms {
            for turn in p.turns.iter().filter(|t| !left_out.contains(&t.name)) {
                let own = turn.role == "development" && (arm.number == 0 || arm.task == turn.name);
                if own || turn.role != "development" {
                    planned.push((arm, turn, repeat));
                }
            }
        }
    }
    log_line(state, &p.run_id, &format!("# evaluation: {} arm(s) with the base, {} skipped, {} rollout(s)", arms.len(), skipped.len(), planned.len()));
    let id = p.short();
    let records = refine.join("evaluation");
    std::fs::create_dir_all(&records)?;
    let checker = crate::evaluation::CheckContainer { image: p.inputs.evaluation_image.clone(), label: format!("mros.run={}", p.run_id) };
    let mut scored = vec![];
    for (n, (arm, turn, repeat)) in planned.iter().enumerate() {
        if stopped(state, &p.run_id) {
            bail!("cancelled by you");
        }
        if started.elapsed() > p.wall {
            bail!("it ran past its {}-minute limit", p.wall.as_secs() / 60);
        }
        if exhausted(&p.run_id, "evaluation") {
            causes.push(format!("evaluation's share of the money was spent after {n} of its {} rollouts", planned.len()));
            break;
        }
        if exhausted(&p.run_id, "verifier") && turn.failure["cause"] == "judged-quality" {
            causes.push(format!("the claim judge's share of the money was spent after {n} of its {} rollouts", planned.len()));
            break;
        }
        let rollout_id = format!("{id}-e{}", n + 1);
        let r = crate::evaluation::Rollout {
            id: &rollout_id, version: p.inputs.base["versionId"].as_str(), harness: arm.tree.clone(), purpose: &turn.purpose, model: &p.model,
            title: &turn.ticket.title, objective: &turn.ticket.objective, session_id: &turn.session, ticket_id: &turn.ticket.id, assignment_id: &turn.a.id,
            approval: &p.approval, grant: Some(&t.evaluation), timeout: rollout_timeout(),
        };
        let ran = crate::evaluation::rollout(state, r).await;
        let mut score = match &ran {
            Ok(o) => score(state, turn, o, &rollout_id, &records, &checker, cancel.clone(), (&p.approval.id, &p.run_id)).await,
            Err(e) => json!({ "outcome": "unavailable", "why": format!("the rollout didn't run: {e:#}") }),
        };
        // A call of it refused at evaluation's share: what it did can't be measured.
        if exhausted(&p.run_id, "evaluation") {
            score["outcome"] = json!("unavailable");
            score["why"] = json!("evaluation's share of the money ran out during it");
        }
        let record = json!({ "rollout": rollout_id, "arm": arm.number, "armTask": arm.task, "mode": arm.mode, "task": turn.name, "turn": turn.a.id, "role": turn.role, "repeat": repeat, "score": score });
        log_line(state, &p.run_id, &format!("# evaluation rollout {rollout_id}: arm {} on {} ({}): {}", arm.number, turn.name, turn.role, score["outcome"].as_str().unwrap_or("?")));
        write_new(&records.join(format!("{rollout_id}.json")), &serde_json::to_vec_pretty(&record)?)?;
        scored.push(record);
    }
    let arms_listed: Vec<Value> = arms.iter().map(|a| json!({ "arm": a.number, "task": a.task, "mode": a.mode, "digest": a.digest, "skills": a.skills })).collect();
    let tasks: Vec<(String, &str)> = p.turns.iter().filter(|t| !left_out.contains(&t.name)).map(|t| (t.name.clone(), t.role)).collect();
    let mut results = results_of(&tasks, &arms_listed, &scored);
    results["skipped"] = json!(skipped);
    results["planned"] = json!(planned.len());
    results["complete"] = json!(causes.is_empty() && scored.len() == planned.len());
    results["causes"] = json!(causes);
    // R3.3: each adopted arm under the pre-registered judged-quality rule, and what it says of itself.
    if let Some(rule) = quality_results(&tasks, &arms_listed, &scored) {
        results["quality"] = json!({ "rule": rule, "notes": quality_notes(p, &scored), "basis": "docs/R3-PLAN.md, Amendment 1 § D, pre-registered before its code" });
    }
    Ok(results)
}

/// R3.3's pre-registered rule (`docs/R3-PLAN.md`, Amendment 1 § D) on one task: a candidate's
/// rollouts against the base's, from their judged criteria, as means over their repeats.
/// - On a development task, its held claims, counted (never a rate, which padding with easy
///   claims lowers), at most the base's less the margin: at least one fewer and at least half gone.
/// - On a held-out task, no more than the base's.
/// - On either, the floor: supported claims, of any kind, no fewer than the base's less one;
///   claims failing MROS's own evidence check no more; its research criteria (effort and format)
///   passing in every rollout.
/// - Coverage and relevance only veto, where a novelty assessment was written, and only when none
///   of their literature requests went unrecorded (a replay answers only what its objective
///   recorded, so a candidate searching differently would find less for that alone).
///
/// Only the calibrated support judge and MROS's own checks credit a candidate. Pure.
pub fn quality_rule(role: &str, base: &[&Value], candidate: &[&Value]) -> Value {
    let judged = |rows: &[&Value]| -> Option<Vec<Value>> { rows.iter().map(|s| judged_of(s).cloned()).collect() };
    let (Some(b), Some(c)) = (judged(base), judged(candidate)) else {
        return json!({ "clears": false, "measured": false, "why": "MROS's claim judge couldn't judge every rollout of it, so the rule couldn't be applied" });
    };
    if b.is_empty() || c.is_empty() {
        return json!({ "clears": false, "measured": false, "why": "it has no rollout of the base or of the candidate" });
    }
    let mean = |v: &[Value], k: &str| v.iter().map(|x| x[k].as_f64().unwrap_or(0.0)).sum::<f64>() / v.len() as f64;
    let (bh, ch, bs, cs, bu, cu) = (mean(&b, "held"), mean(&c, "held"), mean(&b, "supported"), mean(&c, "supported"), mean(&b, "unsupported"), mean(&c, "unsupported"));
    let mut fails: Vec<String> = vec![];
    if role == "development" {
        let most = (bh - 1.0).min(bh / 2.0);
        if ch > most + 1e-9 {
            let target = if most < 0.0 { "the base's rollouts had none to repair".to_string() } else { format!("{most:.2} or fewer") };
            fails.push(format!("its held claims ({ch:.2} a rollout) aren't the base's ({bh:.2}) less the margin, at least one fewer and at least half gone: {target}"));
        }
    } else if ch > bh + 1e-9 {
        fails.push(format!("its held claims ({ch:.2} a rollout) are more than the base's ({bh:.2})"));
    }
    if cs < bs - 1.0 - 1e-9 {
        fails.push(format!("it wrote fewer supported claims ({cs:.2} a rollout) than the base's ({bs:.2}) less one"));
    }
    if cu > bu + 1e-9 {
        fails.push(format!("more of its claims failed MROS's own evidence check ({cu:.2} a rollout) than the base's ({bu:.2})"));
    }
    // A claim its judge couldn't settle (uncertain, unavailable, or refused for addressing its judge)
    // is never clean (§ D): it can't stand in for a held one.
    let (bv, cv) = (mean(&b, "review"), mean(&c, "review"));
    if cv > bv + 1e-9 {
        fails.push(format!("more of its claims went unsettled by its judge ({cv:.2} a rollout) than the base's ({bv:.2})"));
    }
    let research_failed = candidate.iter().filter(|s| s["checks"].as_array().into_iter().flatten().any(|c| c["kind"] == "research" && c["result"] != "passed")).count();
    if research_failed > 0 {
        fails.push(format!("its effort or format criteria didn't pass in {research_failed} of its {} rollouts", candidate.len()));
    }
    let unrecorded: u64 = base.iter().chain(candidate.iter()).filter_map(|s| s["checks"].as_array()?.iter().find(|c| c["kind"] == "judged").and_then(|c| c["unrecorded"].as_u64())).sum();
    let mut vetoes = Value::Null;
    if b.iter().chain(c.iter()).any(|q| !q["relevance"].is_null()) {
        if unrecorded > 0 {
            vetoes = json!(format!("not scored: {unrecorded} of their literature requests had no recorded answer, so what they found depends on what the objective recorded"));
        } else {
            let relevant = |v: &[Value]| v.iter().map(|q| q["relevance"]["relevant"].as_f64().unwrap_or(0.0)).sum::<f64>() / v.len() as f64;
            let rank = |v: &str| match v {
                "adequate" => 2.0,
                "uncertain" => 1.0,
                _ => 0.0,
            };
            let coverage = |v: &[Value]| {
                v.iter().map(|q| q["coverage"].as_array().into_iter().flatten().map(|c| rank(c["verdict"].as_str().unwrap_or_default())).fold(f64::INFINITY, f64::min)).map(|x| if x.is_finite() { x } else { 0.0 }).sum::<f64>() / v.len() as f64
            };
            let (br, cr, bc, cc) = (relevant(&b), relevant(&c), coverage(&b), coverage(&c));
            if cr < br - 1e-9 {
                fails.push(format!("fewer of its closest works were judged relevant ({cr:.2} a rollout) than the base's ({br:.2})"));
            }
            if cc < bc - 1e-9 {
                fails.push("its search's coverage, as its judge rated it, is worse than the base's".into());
            }
            vetoes = json!({ "relevant": { "base": br, "candidate": cr }, "coverage": { "base": bc, "candidate": cc } });
        }
    }
    json!({
        "clears": fails.is_empty(), "measured": true, "fails": fails,
        "base": { "rollouts": b.len(), "held": bh, "supported": bs, "unsupported": bu, "review": bv },
        "candidate": { "rollouts": c.len(), "held": ch, "supported": cs, "unsupported": cu, "review": cv },
        "vetoes": vetoes,
    })
}

/// R3.3: each adopted arm under the pre-registered rule: on its own development task, and on
/// every judged held-out task. It clears only if it clears on each, with a judged held-out task
/// among them, since repair alone is never evidence. None for a run with no judged task. Pure.
pub fn quality_results(tasks: &[(String, &str)], arms: &[Value], scored: &[Value]) -> Option<Value> {
    let has_judged = |task: &str| scored.iter().any(|s| s["task"] == task && s["score"]["checks"].as_array().is_some_and(|cs| cs.iter().any(|c| c["kind"] == "judged")));
    if !tasks.iter().any(|(t, _)| has_judged(t)) {
        return None;
    }
    let rows = |arm: u64, task: &str| -> Vec<&Value> { scored.iter().filter(|s| s["arm"] == arm && s["task"] == task).map(|s| &s["score"]).collect() };
    let mut by_arm = serde_json::Map::new();
    for a in arms.iter().filter(|a| a["arm"].as_u64().is_some_and(|n| n > 0)) {
        let n = a["arm"].as_u64().unwrap_or(0);
        let mut parts = vec![];
        if let Some(task) = a["task"].as_str().filter(|t| has_judged(t)) {
            parts.push(json!({ "task": task, "role": "development", "rule": quality_rule("development", &rows(0, task), &rows(n, task)) }));
        }
        for (task, _) in tasks.iter().filter(|(t, r)| *r == "heldOut" && has_judged(t)) {
            parts.push(json!({ "task": task, "role": "heldOut", "rule": quality_rule("heldOut", &rows(0, task), &rows(n, task)) }));
        }
        let development = parts.iter().any(|p| p["role"] == "development");
        let held_out = parts.iter().any(|p| p["role"] == "heldOut");
        let why = if !development {
            Some("its development task wasn't a judged-quality task")
        } else if !held_out {
            Some("no held-out task was judged, so generalization of judged quality isn't shown: repair alone is never evidence")
        } else {
            None
        };
        let clears = why.is_none() && parts.iter().all(|p| p["rule"]["clears"] == true);
        by_arm.insert(n.to_string(), json!({ "clears": clears, "parts": parts, "why": why }));
    }
    Some(Value::Object(by_arm))
}

/// R3.3: what a judged run's result says of itself (`docs/R3-PLAN.md`, Amendment 1 § D): its
/// tasks' objectives (one objective is one cluster), its held-out claims citing papers its
/// improver saw named in a development failure record, the judge's model beside its authors',
/// and the measures that didn't apply.
fn quality_notes(p: &Plan, scored: &[Value]) -> Vec<String> {
    let mut notes = vec![];
    let roots: BTreeSet<&str> = p.turns.iter().map(|t| t.ticket.root_id.as_str()).collect();
    if roots.len() == 1 {
        notes.push(format!(
            "All {} of its tasks come from one objective ({}), so their results are correlated: the same question, literature and team. What this run shows holds within that objective, never beyond it.",
            p.turns.len(),
            roots.iter().next().copied().unwrap_or_default()
        ));
    } else {
        notes.push(format!("Its tasks come from {} objectives. Tasks of one objective are correlated, so each objective counts as one cluster.", roots.len()));
    }
    let named: BTreeSet<String> = p
        .turns
        .iter()
        .filter(|t| t.role == "development")
        .flat_map(|t| t.failure["held"].as_array().cloned().unwrap_or_default())
        .flat_map(|h| h["sources"].as_array().cloned().unwrap_or_default())
        .filter_map(|s| s.as_str().map(String::from))
        .collect();
    let held_out: Vec<&Value> = scored.iter().filter(|s| s["role"] == "heldOut").filter_map(|s| judged_of(&s["score"])).flat_map(|q| q["standings"].as_array().into_iter().flatten()).filter(|c| c["kind"] != "inference").collect();
    if !held_out.is_empty() {
        let citing = held_out.iter().filter(|c| c["sources"].as_array().into_iter().flatten().filter_map(Value::as_str).any(|s| named.contains(s))).count();
        notes.push(format!("{citing} of its {} held-out claims cite a paper named in a development task's failure record, which its improver saw.", held_out.len()));
    }
    if let Some(j) = scored.iter().find_map(|s| judged_of(&s["score"])).map(|q| q["judge"].clone()) {
        let same: Vec<&str> = j["sameModelAs"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
        let model = j["modelName"].as_str().or(j["model"].as_str()).unwrap_or("its objective's claim judge");
        notes.push(if same.is_empty() {
            format!("Its claim judge is {model}, and its improver {}.", p.improver_model)
        } else {
            format!(
                "Its claim judge is {model}, the same model as {} on its objective's research team, so a candidate's gain may partly reflect agreement with that model's judgments rather than better science. Its improver is {}.",
                same.join(", "),
                p.improver_model
            )
        });
    }
    if !scored.iter().filter_map(|s| judged_of(&s["score"])).any(|q| !q["relevance"].is_null()) {
        notes.push("Coverage and relevance weren't scored: none of its rollouts wrote a novelty assessment.".into());
    }
    notes
}

/// What a rollout's judged criterion is scored with (R3.3): its objective, whose pinned judge
/// judges, and the card whose `verifier` share pays each call, with the run they're charged to.
pub struct Judging {
    pub root: String,
    pub approval: String,
    pub run: String,
}

/// A rollout's task checks, each in its place: a research stage's criteria from the rollout's own
/// records and calls (R2.8, `research_check::replayed`), never MROS's store; the judged criterion
/// (R3.3) from its own records too, by its objective's judge (`judged_check`); every other check
/// on the workspace it handed back (`checks::run`). `assignment` is the turn's; `api` is the
/// rollout's evaluation API record.
pub async fn rollout_checks(state: &Shared, subject: &crate::checks::Subject, checks: &[Value], assignment: &str, api: &Value, runner: &dyn crate::checks::Runner, cancel: std::sync::Arc<tokio::sync::Notify>, judging: Option<&Judging>) -> Vec<Value> {
    let others: Vec<Value> = checks.iter().filter(|c| c["kind"] != "research" && c["kind"] != "judged").cloned().collect();
    let mut ran = crate::checks::run(state, subject, &others, runner, cancel).await.into_iter();
    let mut out = vec![];
    for c in checks {
        if c["kind"] == "judged" {
            out.push(judged_check(state, c, api, judging).await);
        } else if c["kind"] == "research" {
            let (s, a, check, record) = (state.clone(), assignment.to_string(), c.clone(), api.clone());
            let scored = tokio::task::spawn_blocking(move || crate::research_check::replayed(&s, &a, &check, &record)).await;
            out.push(scored.unwrap_or_else(|e| {
                let mut r = c.clone();
                r["result"] = json!("unavailable");
                r["passed"] = json!(false);
                r["detail"] = json!(format!("MROS couldn't measure it in this replay: {e}"));
                r
            }));
        } else {
            out.push(ran.next().unwrap_or(Value::Null));
        }
    }
    out
}

/// R3.3: a rollout's judged criterion, from its own records (`judge::judge_records`). Passed when
/// it wrote claims for the judge and none was held or failed MROS's own check; failed when one
/// was, or when it wrote none; unavailable when its judge couldn't settle one, or couldn't be
/// asked. Its detail is in MROS's words: each held claim with MROS's category, never the judge's.
async fn judged_check(state: &Shared, c: &Value, api: &Value, judging: Option<&Judging>) -> Value {
    let mut r = c.clone();
    r["expects"] = c["says"].clone();
    r["unrecorded"] = json!(api["unrecorded"].as_u64().unwrap_or(0));
    let Some(j) = judging else {
        r["result"] = json!("unavailable");
        r["passed"] = json!(false);
        r["detail"] = json!("no claim judge was given to this rollout's scoring");
        return r;
    };
    let own: Vec<crate::research::Record> = serde_json::from_value(api["research"]["records"].clone()).unwrap_or_default();
    let q = crate::judge::judge_records(state, &j.root, &own, &j.approval, &j.run).await;
    let n = |k: &str| q[k].as_u64().unwrap_or(0);
    let words = |n: u64, one: &str, many: &str| if n == 1 { format!("1 {one}") } else { format!("{n} {many}") };
    let result = if q["available"] != true {
        "unavailable"
    } else if n("held") > 0 || n("unsupported") > 0 || n("claims") == 0 {
        "failed"
    } else if n("review") > 0 {
        "unavailable"
    } else {
        "passed"
    };
    let detail = if q["available"] != true {
        format!("MROS's claim judge couldn't be asked: {}", q["why"].as_str().unwrap_or("it was unavailable"))
    } else {
        let held: Vec<String> = q["heldClaims"].as_array().into_iter().flatten().map(|h| format!("“{}” ({})", h["text"].as_str().unwrap_or_default(), h["category"].as_str().unwrap_or_default())).collect();
        let mut d = format!("it wrote {} for the judge, {} supported, and its judge held {}", words(n("claims"), "finding or paper-claim", "findings and paper-claims"), n("supported"), n("held"));
        if !held.is_empty() {
            d.push_str(&format!(": {}", held.join("; ")));
        }
        if n("unsupported") > 0 {
            d.push_str(&format!("; {} failed MROS's own evidence check", words(n("unsupported"), "claim", "claims")));
        }
        if n("review") > 0 {
            d.push_str(&format!("; its judge couldn't settle {}", words(n("review"), "claim", "claims")));
        }
        if n("claims") == 0 {
            d.push_str("; it wrote no finding or paper-claim to judge");
        }
        d
    };
    r["result"] = json!(result);
    r["passed"] = json!(result == "passed");
    r["detail"] = json!(detail);
    r["quality"] = q;
    r
}

/// The judged criterion's findings in a rollout's score, if it has one (R3.3).
fn judged_of(score: &Value) -> Option<&Value> {
    score["checks"].as_array()?.iter().find(|c| c["kind"] == "judged").map(|c| &c["quality"]).filter(|q| q["available"] == true)
}

/// R3.3's "held again" (`docs/R3-PLAN.md`, Amendment 1 § D, rule 5): a judged-quality task's base
/// rollout has a claim held in a category its turn's were.
pub fn held_again(score: &Value, failure: &Value) -> bool {
    let wanted: BTreeSet<&str> = failure["categories"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    judged_of(score).is_some_and(|q| q["heldClaims"].as_array().into_iter().flatten().any(|h| h["category"].as_str().is_some_and(|c| wanted.contains(c))))
}

/// Whether a development task's failure reproduced under the base harness, from its base rollout's
/// score, and why not: a judged-quality task (R3.3) only if its claims were held again, in a
/// category its turn's were; any other, if it failed again.
pub fn reproduction_of(failure: &Value, score: &Value) -> (bool, Value) {
    let judged = failure["cause"] == "judged-quality";
    let reproduced = if judged { held_again(score, failure) } else { score["outcome"] == "failed" };
    let why = match (reproduced, judged, score["outcome"].as_str()) {
        (true, _, _) => Value::Null,
        (false, true, _) if judged_of(score).is_none() => json!("MROS's claim judge couldn't judge its claims under the base harness"),
        (false, true, _) => json!(format!(
            "under the base harness, none of its claims was held in a category its turn's were ({})",
            failure["categories"].as_array().into_iter().flatten().filter_map(Value::as_str).collect::<Vec<_>>().join(", ")
        )),
        (false, false, Some("passed")) => json!("it passed under the base harness: its failure didn't reproduce"),
        _ => json!("it couldn't be measured under the base harness"),
    };
    (reproduced, why)
}

/// One evaluation rollout, scored by MROS's own checks: its report's validity, and its task's
/// measured checks run on the workspace it handed back, whatever it reported (the R1 revision;
/// written under MROS's folder as data, as a production turn's workspace is read; its command
/// checks in the evaluation container). Three results apart: its task outcome (the criteria),
/// its report, and done as production counts a turn done. Its `outcome` is its task's measure's:
/// passed if all passed, failed if any failed; a check that couldn't run makes it unavailable,
/// never failed.
async fn score(state: &Shared, turn: &Turn, o: &crate::evaluation::Outcome, rollout_id: &str, records: &Path, checker: &crate::evaluation::CheckContainer, cancel: std::sync::Arc<tokio::sync::Notify>, card: (&str, &str)) -> Value {
    // R3.3: a judged criterion's calls, on the run's card's `verifier` share, keyed by the rollout
    // (`<run>~<rollout>`) so one rollout's calls never revoke another's grant.
    let judging = Judging { root: turn.ticket.root_id.clone(), approval: card.0.to_string(), run: format!("{}~{rollout_id}", card.1) };
    let report = crate::runtimes::get("opencode").and_then(|r| r.final_report(&o.dir.join("out")));
    let checked = report.as_ref().map(crate::engine::check_report);
    let report_result = match &checked {
        Some(Ok(r)) => json!({ "result": "passed", "kind": r["kind"] }),
        Some(Err(e)) => json!({ "result": "failed", "why": format!("its report wasn't valid: {e:#}") }),
        None => json!({ "result": "failed", "why": "it ended without a report" }),
    };
    // Its task criteria run whatever it reported, on the workspace it handed back.
    let mut checks: Vec<Value> = vec![];
    if !turn.checks.is_empty() {
        let ws = records.join(format!("{rollout_id}.workspace"));
        match crate::snapshots::unpack_returned(&o.dir.join("out/workspace.tar"), &ws, 2 << 30, 200_000) {
            Ok(_) => {
                let subject = crate::checks::Subject {
                    key: rollout_id.to_string(),
                    // No production record is this rollout's: its ticket and objective name the rollout.
                    ticket_id: format!("evaluation-{rollout_id}"),
                    root_id: format!("evaluation-{rollout_id}"),
                    project_id: None,
                    report: checked.as_ref().and_then(|c| c.as_ref().ok()).cloned().unwrap_or(Value::Null),
                    title: turn.ticket.title.clone(),
                    objective: turn.ticket.objective.clone(),
                    approval_id: None,
                    workspace: ws.clone(),
                    base: turn.base.clone(),
                    branch: turn.branch.clone(),
                    until: None,
                    minute_ms: crate::engine::minute_ms(),
                };
                checks = rollout_checks(state, &subject, &turn.checks, &turn.a.id, &o.evaluation_api, checker, cancel, Some(&judging)).await;
            }
            Err(e) => {
                checks = turn.checks.iter().map(|c| json!({ "kind": c["kind"], "index": c["index"], "result": "unavailable", "detail": format!("its workspace couldn't be read: {e:#}") })).collect();
            }
        }
        let _ = std::fs::remove_dir_all(&ws);
    }
    let done = outcome_of(o.exit, o.timed_out, &report_result, &checks);
    let task = task_result(&checks);
    let outcome = if turn.measure == "criteria" { task } else { done };
    json!({ "outcome": outcome, "measure": turn.measure, "task": task, "done": done, "report": report_result, "checks": checks, "exit": o.exit, "timedOut": o.timed_out })
}

/// A rollout's task outcome: its criteria, whatever it reported. Passed when all passed, failed
/// when any failed, unavailable when one couldn't run and none failed; none without criteria.
pub fn task_result(checks: &[Value]) -> &'static str {
    if checks.is_empty() {
        "none"
    } else if checks.iter().any(|c| c["result"] == "failed") {
        "failed"
    } else if checks.iter().all(|c| c["result"] == "passed") {
        "passed"
    } else {
        "unavailable"
    }
}

/// A rollout's outcome as production counts a turn done (`engine::ready`, then its checks): a
/// clean exit, a valid report of kind `ready`, and every measured check passing. A turn not
/// done failed, whatever it said (a valid report that it failed or is blocked is not done); a
/// check that couldn't run, with nothing failed, makes it unavailable, never failed.
pub fn outcome_of(exit: i32, timed_out: bool, report: &Value, checks: &[Value]) -> &'static str {
    if timed_out || exit != 0 || report["result"] != "passed" || report["kind"] != "ready" || checks.iter().any(|c| c["result"] == "failed") {
        "failed"
    } else if checks.iter().all(|c| c["result"] == "passed") {
        "passed"
    } else {
        "unavailable"
    }
}

/// A run's results from its scored rollouts: for each task in its role, the base's counts and
/// each adopted harness's: repair (a development task under the harness adopted for it),
/// generalization (held out) and regression (turns that went right), apart, each with its
/// sample size. Counts only: what they show is for you to read, never called an improvement.
pub fn results_of(tasks: &[(String, &str)], arms: &[Value], scored: &[Value]) -> Value {
    let count = |arm: u64, task: &str| {
        let mine: Vec<&Value> = scored.iter().filter(|s| s["arm"] == arm && s["task"] == task).collect();
        let n = |o: &str| mine.iter().filter(|s| s["score"]["outcome"] == o).count();
        // The R1 revision: its valid reports and production's done, counted apart from its measure.
        let reports = mine.iter().filter(|s| s["score"]["report"]["result"] == "passed").count();
        let done = mine.iter().filter(|s| s["score"]["done"] == "passed").count();
        json!({ "n": mine.len(), "passed": n("passed"), "failed": n("failed"), "unavailable": n("unavailable"), "validReports": reports, "done": done })
    };
    let measure = |task: &str| scored.iter().find(|s| s["task"] == task).map(|s| s["score"]["measure"].clone()).unwrap_or(Value::Null);
    let section = |role: &str| -> Vec<Value> {
        tasks
            .iter()
            .filter(|(_, r)| *r == role)
            .map(|(task, _)| {
                let against: Vec<Value> = arms
                    .iter()
                    .filter(|a| a["arm"] != 0 && (role != "development" || a["task"] == task.as_str()))
                    .map(|a| json!({ "arm": a["arm"], "task": a["task"], "mode": a["mode"], "counts": count(a["arm"].as_u64().unwrap_or(0), task) }))
                    .collect();
                json!({ "task": task, "measure": measure(task), "base": count(0, task), "adopted": against })
            })
            .collect()
    };
    json!({
        "evaluated": scored.len(),
        "arms": arms,
        "repair": section("development"),
        "generalization": section("heldOut"),
        "regression": section("regression"),
        // R1.6d: held out though not independent of the target, at your request: apart, never
        // generalization.
        "exposed": section("exposed"),
        "heldOut": tasks.iter().filter(|(_, r)| *r == "heldOut").count(),
        "note": "Counts with their sample sizes, by role. Each task is counted by its measure: its criteria, run on the workspace a rollout handed back whatever it reported, or (a request from before, or a failure of its report alone) done as production counts a turn done; valid reports and production's done are counted apart. Repair on a development task alone is never evidence of improvement; generalization needs held-out tasks, and regression shows what a harness broke. A rollout whose check couldn't run is unavailable, never failed.",
    })
}

/// What an adoption card says of a TaskBench candidate (R1.4c): its counts in the run that
/// made it, by MROS's own checks, by task title: held out, repair and regression, each against
/// the base's on the same tasks, with their sample sizes; doing worse than the base on turns
/// that went right, said plainly; and a run stopped short, said so.
pub fn adoption_evidence(state: &Shared, r: &crate::improve::Request, version_id: &str, run_id: &str) -> Result<String> {
    let frozen = TaskBench::frozen(r).cloned().unwrap_or_default();
    let turns = state.store.get_run(run_id)?.map(|run| run.manifest["refinement"]["turns"].clone()).unwrap_or(Value::Null);
    let title = |name: &str| -> String {
        turns[name].as_str().and_then(|a| frozen.get(a)).and_then(|t| t["prompt"].as_str()).and_then(|p| p.lines().next()).map(|t| format!("“{t}”")).unwrap_or_else(|| name.to_string())
    };
    let evaluations: Vec<crate::store::HarnessEvaluation> = state.store.harness_evaluations(version_id)?.into_iter().filter(|e| e.run_id == run_id && e.metrics["benchmark"] == "taskbench").collect();
    if evaluations.is_empty() {
        return Ok(" TaskBench measured nothing of it: no held-out evidence.".to_string());
    }
    let mut parts = vec![];
    let mut worse = false;
    let mut reports_broke = false;
    let mut incomplete = None;
    for (kind, label) in [("held-out", "held out"), ("repair", "repair"), ("regression", "regression"), ("exposed", "held out though not independent of the target (kept at your request; never generalization)")] {
        let Some(e) = evaluations.iter().find(|e| e.kind == kind) else {
            if kind == "held-out" {
                parts.push("held out, no measurement (repair alone is never evidence)".to_string());
            }
            continue;
        };
        let m = &e.metrics;
        let tasks: Vec<String> = m["perTask"].as_array().into_iter().flatten().filter_map(|t| t["task"].as_str()).map(title).collect();
        let n = m["passed"].as_u64().unwrap_or(0) + m["failed"].as_u64().unwrap_or(0) + m["unavailable"].as_u64().unwrap_or(0);
        // The R1 revision: its valid reports, counted apart from its measure, when they differ.
        let reports = match (m["validReports"].as_u64(), m["base"]["validReports"].as_u64()) {
            (Some(v), Some(b)) if v != b => {
                if kind == "regression" && v < b {
                    reports_broke = true;
                }
                format!(", its valid reports {v} of {n} against the base's {b} of {}", m["base"]["n"].as_u64().unwrap_or(0))
            }
            _ => String::new(),
        };
        parts.push(format!(
            "{label}, {} of {n} passed against the base's {} of {}{reports} ({})",
            m["passed"].as_u64().unwrap_or(0),
            m["base"]["passed"].as_u64().unwrap_or(0),
            m["base"]["n"].as_u64().unwrap_or(0),
            tasks.join(", ")
        ));
        // On the same tasks: fewer of them passing than under the base is a regression.
        if kind == "regression" && m["passed"].as_u64().unwrap_or(0) < m["base"]["passed"].as_u64().unwrap_or(0) {
            worse = true;
        }
        if m["complete"] == false {
            incomplete = Some(m["causes"].as_array().into_iter().flatten().filter_map(Value::as_str).collect::<Vec<_>>().join("; "));
        }
    }
    let mut out = format!(" Its evidence, by MROS's own checks in TaskBench run {run_id}: {}.", parts.join("; "));
    if worse {
        out.push_str(" It did worse than the base on turns that went right.");
    }
    if reports_broke {
        out.push_str(" Its reports broke on turns that went right, though their criteria held.");
    }
    if let Some(causes) = incomplete {
        out.push_str(&format!(" The run was stopped short ({causes}), so its counts are no result."));
    }
    // R3.3: the pre-registered judged-quality rule, as MROS applied it, and what the run says of itself.
    if let Some(m) = evaluations.iter().map(|e| &e.metrics).find(|m| m["qualityRule"].is_object()) {
        let rule = &m["qualityRule"];
        if rule["clears"] == true {
            out.push_str(" It clears MROS's pre-registered judged-quality rule (R3's amendment): fewer held claims on its development task by the margin, no more on any judged held-out task, and the floor held on each.");
        } else {
            let mut why: Vec<String> = rule["parts"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|p| p["rule"]["clears"] != true)
                .map(|p| {
                    let fails: Vec<&str> = p["rule"]["fails"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
                    let said = if fails.is_empty() { p["rule"]["why"].as_str().unwrap_or("it couldn't be applied").to_string() } else { fails.join("; ") };
                    format!("on {} ({}), {said}", title(p["task"].as_str().unwrap_or_default()), if p["role"] == "development" { "development" } else { "held out" })
                })
                .collect();
            if let Some(w) = rule["why"].as_str() {
                why.push(w.to_string());
            }
            out.push_str(&format!(" It doesn't clear MROS's pre-registered judged-quality rule (R3's amendment): {}.", why.join("; ")));
        }
        for n in m["qualityNotes"].as_array().into_iter().flatten().filter_map(Value::as_str) {
            out.push(' ');
            out.push_str(n);
        }
    }
    Ok(out)
}

// ---------- the exposure ledger (R1.4b)

fn exposure_payload(id: &str, assignment: &str, ticket: &str, run: &str, improvement: &str, role: &str, at: i64) -> String {
    format!("taskbench-exposure/2|{id}|{assignment}|{ticket}|{run}|{improvement}|{role}|{at}")
}

/// Records, before a run's improver sees anything, each of its tasks in its role, with its
/// ticket: the run develops on its development tasks (its improver works on their tickets'
/// prompts), and evaluates the others. With them (R1.6b), as `memory`, every turn and ticket in
/// the provenance of each entry of improvement memory it is seeded with: its improver reads
/// what was drawn from them. Signed, written once; a run that is interrupted has exposed its
/// development tasks and its memory all the same.
pub fn record_exposure(state: &Shared, run_id: &str, improvement_id: &str, r: &crate::improve::Request, memory: &Value) -> Result<()> {
    let frozen = TaskBench::frozen(r).cloned().unwrap_or_default();
    let at = crate::store::now_ms();
    let mut rows = vec![];
    for (role, list) in [("development", &r.tasks.development), ("heldOut", &r.tasks.held_out), ("regression", &r.tasks.regression), ("exposed", &r.tasks.exposed)] {
        for t in list {
            let ticket = frozen.get(t).and_then(|f| f["ticket"].as_str()).context("a task with no ticket")?.to_string();
            let id = crate::store::new_id("tx");
            let signature = crate::integrity::sign(&state.secrets, &exposure_payload(&id, t, &ticket, run_id, improvement_id, role, at))?;
            rows.push((id, t.clone(), ticket, role, signature));
        }
    }
    let mut drawn: std::collections::BTreeSet<(String, String)> = std::collections::BTreeSet::new();
    for s in memory["seeded"].as_array().into_iter().flatten() {
        for p in s["provenance"].as_array().into_iter().flatten() {
            if let (Some(turn), Some(ticket)) = (p["turn"].as_str(), p["ticket"].as_str()) {
                drawn.insert((turn.to_string(), ticket.to_string()));
            }
        }
    }
    for (turn, ticket) in drawn {
        // A turn the run also develops on keeps that row (`UNIQUE` on turn and run): it says more.
        let id = crate::store::new_id("tx");
        let signature = crate::integrity::sign(&state.secrets, &exposure_payload(&id, &turn, &ticket, run_id, improvement_id, "memory", at))?;
        rows.push((id, turn, ticket, "memory", signature));
    }
    state.store.write(|tx| {
        for (id, t, ticket, role, signature) in &rows {
            tx.execute(
                "INSERT OR IGNORE INTO taskbench_exposures (id, assignment_id, ticket_id, run_id, improvement_id, role, at, signature) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                rusqlite::params![id, t, ticket, run_id, improvement_id, role, at, signature],
            )?;
        }
        Ok(())
    })
}

/// Every earlier use of a turn or of its ticket's other turns, oldest first: each run, which
/// turn it used, in which role. The improver works on a ticket's prompt, so a turn of a ticket
/// developed on is exposed however it differs. A row changed outside MROS doesn't verify, and
/// is named as such: it can't vouch for independence.
pub fn exposures_of(state: &Shared, assignment_id: &str, ticket_id: &str) -> Result<Vec<Value>> {
    let rows: Vec<(String, String, String, String, String, String, i64, String)> = state.store.read(|c| {
        let mut st = c.prepare("SELECT id, assignment_id, ticket_id, run_id, improvement_id, role, at, signature FROM taskbench_exposures WHERE assignment_id = ?1 OR ticket_id = ?2 ORDER BY at, id")?;
        let rows = st.query_map([assignment_id, ticket_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?)))?.collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    })?;
    Ok(rows
        .into_iter()
        .map(|(id, turn, ticket, run, improvement, role, at, signature)| {
            let verified = crate::integrity::verify(&state.secrets, &exposure_payload(&id, &turn, &ticket, &run, &improvement, &role, at), Some(&signature));
            json!({ "turn": turn, "ticket": ticket, "run": run, "improvement": improvement, "role": role, "at": at, "verified": verified })
        })
        .collect())
}

/// The runs a version was shaped by: each run that created it, or a version in its ancestry,
/// from what that run's sweep made (a probe or a final stage), by the registry's verified
/// records (parents, and each origin's parent). A run that only saw a version as its base, or
/// came on a version it had already, didn't make it.
pub fn lineage_runs(state: &Shared, version_id: &str) -> Result<std::collections::BTreeSet<String>> {
    let reg = crate::harness_registry::registry(state);
    let (mut runs, mut seen) = (std::collections::BTreeSet::new(), std::collections::BTreeSet::new());
    let mut queue = vec![version_id.to_string()];
    while let Some(v) = queue.pop() {
        if !seen.insert(v.clone()) || seen.len() > 10_000 {
            continue;
        }
        let Some(found) = state.store.harness_version(&v)?.filter(|found| reg.version_verified(found)) else { continue };
        queue.extend(found.parent_id.clone());
        for o in state.store.harness_origins(Some(&v), None)?.into_iter().filter(|o| reg.origin_verified(o)) {
            if o.kind != "base" && o.at == found.created_at {
                runs.insert(o.run_id.clone());
                queue.extend(o.parent_version_id);
            }
        }
    }
    Ok(runs)
}

/// What a request's tasks were exposed to before it: a held-out or regression task whose turn,
/// or a turn of its ticket, a run of its target version's lineage developed on is refused (the
/// target was shaped on that prompt, so it isn't independent), and so is one whose ledger
/// doesn't verify; every other earlier use is listed. Improvement memory (R1.6) adds what a
/// version inherited.
pub fn exposure(state: &Shared, r: &crate::improve::Request) -> Result<Value> {
    let frozen = TaskBench::frozen(r).cloned().unwrap_or_default();
    let lineage = match r.target_version_id.as_deref() {
        Some(v) => lineage_runs(state, v)?,
        None => Default::default(),
    };
    let mut tasks = vec![];
    for (role, list) in [("development", &r.tasks.development), ("heldOut", &r.tasks.held_out), ("regression", &r.tasks.regression), ("exposed", &r.tasks.exposed)] {
        for t in list {
            let ticket = frozen.get(t).and_then(|f| f["ticket"].as_str()).unwrap_or_default();
            tasks.push((role, t.clone(), exposures_of(state, t, ticket)?));
        }
    }
    Ok(judge_exposure(&tasks, &lineage))
}

/// `exposure`'s rule, on each task's role in the request and the earlier uses of its turn and
/// its ticket: a held-out or regression task that a run of the target's lineage developed on,
/// or whose ledger doesn't verify, is refused; every other earlier use is listed.
pub fn judge_exposure(tasks: &[(&str, String, Vec<Value>)], lineage: &std::collections::BTreeSet<String>) -> Value {
    let (mut refused, mut listed, mut allowed) = (vec![], vec![], vec![]);
    for (role, t, exposures) in tasks {
        for e in exposures {
            let run = e["run"].as_str().unwrap_or_default();
            let turn = e["turn"].as_str().unwrap_or_default();
            let which = if turn == t { "it".to_string() } else { format!("{turn}, a turn of its ticket") };
            let independent = *role != "development";
            let shaped = match e["role"].as_str() {
                Some("development") => Some(format!("developed on {which}")),
                Some("memory") => Some(format!("was seeded with improvement memory drawn from {which}")),
                _ => None,
            };
            if independent && e["verified"] != true {
                refused.push(json!({ "task": t, "role": role, "run": run, "turn": turn, "kind": "unverified", "why": "its exposure ledger doesn't verify: it was changed outside MROS" }));
            } else if let Some(how) = shaped.filter(|_| independent && lineage.contains(run)) {
                let why = format!("run {run}, which shaped this request's target version, {how}: it isn't independent of the target");
                // R1.6d: an exposed task is one you kept knowing this; it is reported apart.
                if *role == "exposed" {
                    allowed.push(json!({ "task": t, "role": role, "run": run, "turn": turn, "why": why }));
                } else {
                    refused.push(json!({ "task": t, "role": role, "run": run, "turn": turn, "kind": "lineage", "why": why }));
                }
            } else {
                listed.push(json!({ "task": t, "role": role, "run": run, "turn": turn, "was": e["role"], "inLineage": lineage.contains(run) }));
            }
        }
    }
    json!({ "refused": refused, "listed": listed, "allowed": allowed, "lineageRuns": lineage.len() })
}

/// Of a request's exposure refusals (`judge_exposure`), which held-out tasks are kept as exposed
/// and which are left out, each with every why: kept only at your request (`allow`), only a
/// held-out task, and only one refused through the target's lineage alone (one whose ledger
/// doesn't verify can't vouch for anything, and a regression task stays out).
pub fn exposed_split(refused: &[Value], allow: bool) -> (Vec<(String, String)>, Vec<(String, String, String)>) {
    let mut order: Vec<String> = vec![];
    let mut by_task: std::collections::BTreeMap<String, (String, Vec<String>, bool)> = std::collections::BTreeMap::new();
    for e in refused {
        let (Some(t), Some(role), Some(why)) = (e["task"].as_str(), e["role"].as_str(), e["why"].as_str()) else { continue };
        let entry = by_task.entry(t.to_string()).or_insert_with(|| {
            order.push(t.to_string());
            (role.to_string(), vec![], true)
        });
        if !entry.1.iter().any(|w| w == why) {
            entry.1.push(why.to_string());
        }
        entry.2 &= e["kind"] == "lineage";
    }
    let (mut kept, mut left_out) = (vec![], vec![]);
    for t in order {
        let (role, whys, lineage_only) = by_task.remove(&t).unwrap_or_default();
        if allow && role == "heldOut" && lineage_only {
            kept.push((t, whys.join("; ")));
        } else {
            left_out.push((t, role, whys.join("; ")));
        }
    }
    (kept, left_out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The judge's mean call cost is what the gateway measured (found live, 2026-11-06): a call
    /// Meta answered has its estimate alone, an actual cost wins where a provider reports one, and
    /// a rejected call, one in flight, another role's or another card's never count.
    #[test]
    fn the_judges_mean_call_cost_is_what_the_gateway_measured() {
        let c = rusqlite::Connection::open_in_memory().unwrap();
        c.execute_batch("CREATE TABLE model_calls (approval_id TEXT, role TEXT, status TEXT, actual_usd REAL, estimated_usd REAL, reserved_usd REAL)").unwrap();
        let add = |a: &str, role: &str, status: &str, actual: Option<f64>, estimated: Option<f64>, reserved: f64| {
            c.execute("INSERT INTO model_calls VALUES (?1, ?2, ?3, ?4, ?5, ?6)", rusqlite::params![a, role, status, actual, estimated, reserved]).unwrap();
        };
        add("appr_m", "verifier", "ok", None, Some(0.02), 0.7);
        add("appr_m", "verifier", "ok", None, Some(0.04), 0.7);
        add("appr_m", "verifier", "ok", Some(0.06), Some(0.05), 0.7);
        add("appr_m", "verifier", "rejected", None, None, 0.7);
        add("appr_m", "verifier", "in_flight", None, None, 0.7);
        add("appr_m", "agent", "ok", None, Some(9.0), 9.0);
        add("appr_x", "verifier", "ok", None, Some(9.0), 9.0);
        let mean = judge_mean_usd(&c, "appr_m").unwrap().unwrap();
        assert!((mean - 0.04).abs() < 1e-12, "{mean}");
        assert_eq!(judge_mean_usd(&c, "appr_none").unwrap(), None, "no calls: a call's worst case stands in");
    }

    fn request(entries: &[(&str, tar::EntryType, &[u8])]) -> Vec<u8> {
        let mut b = tar::Builder::new(Vec::new());
        for (path, kind, bytes) in entries {
            let mut h = tar::Header::new_gnu();
            h.set_entry_type(*kind);
            h.set_mode(0o644);
            h.set_size(if *kind == tar::EntryType::Regular { bytes.len() as u64 } else { 0 });
            if *kind == tar::EntryType::Symlink {
                b.append_link(&mut h, path, "/etc/passwd").unwrap();
            } else {
                b.append_data(&mut h, path, *bytes).unwrap();
            }
        }
        b.into_inner().unwrap()
    }

    #[test]
    fn a_request_is_read_as_data_and_refused_whole_for_anything_else() {
        let fields = br#"{"task": "turn-1", "runId": "run_1", "timeout": 600}"#;
        let ok = request(&[("r1/request.json", tar::EntryType::Regular, fields), ("r1/harness/guardrails.md", tar::EntryType::Regular, b"- check figures\n")]);
        let r = read_request("r1", &ok).unwrap();
        assert_eq!((r.task.as_str(), r.run_id.as_str()), ("turn-1", "run_1"));
        assert_eq!(r.harness.unwrap().get("guardrails.md").map(Vec::as_slice), Some(&b"- check figures\n"[..]));
        let base = request(&[("r2/request.json", tar::EntryType::Regular, br#"{"task": "turn-1", "runId": "run_2", "base": true}"#)]);
        assert!(read_request("r2", &base).unwrap().harness.is_none(), "the base harness");
        for (bad, why) in [
            (request(&[("r1/request.json", tar::EntryType::Regular, fields), ("r1/harness/link", tar::EntryType::Symlink, b"")]), "a link"),
            (request(&[("r1/request.json", tar::EntryType::Regular, fields), ("r2/harness/x.md", tar::EntryType::Regular, b"x")]), "another request's"),
            (request(&[("r1/request.json", tar::EntryType::Regular, fields), ("r1/elsewhere.md", tar::EntryType::Regular, b"x")]), "not its harness"),
            (request(&[("r1/harness/x.md", tar::EntryType::Regular, b"x")]), "no request.json"),
            (request(&[("r1/request.json", tar::EntryType::Regular, br#"{"task": "../x", "runId": "r"}"#)]), "a task that isn't plain"),
            (request(&[("r1/request.json", tar::EntryType::Regular, br#"{"task": "turn-1", "runId": "a/b"}"#)]), "a run id with a slash"),
        ] {
            assert!(read_request("r1", &bad).is_err(), "{why}");
        }
    }

    // ---------- R1.4a: freezing a turn as a task, and a TaskBench request

    fn signal(key: &str, cause: &str, strong: bool, check: Option<u64>) -> Value {
        let evidence = match check {
            Some(i) => json!([{ "check": i, "kind": "command", "result": "failed" }]),
            None => json!([]),
        };
        json!({ "key": key, "cause": cause, "strength": if strong { "strong" } else { "weak" }, "says": "", "evidence": evidence })
    }

    fn diagnosis(cause: Option<&str>, certainty: &str, signals: Vec<Value>, competing: &[&str]) -> Value {
        json!({ "difficulty": true, "cause": cause, "certainty": certainty, "says": "", "signals": signals, "competing": competing })
    }

    /// A ticket's checks: your mandate's command check, an agent's artifact check, your rubric,
    /// your protected files.
    fn checks() -> Value {
        json!([
            { "kind": "command", "run": "pytest -q", "protect": [], "minutes": 10, "by": "mandate" },
            { "kind": "artifact", "path": "out.txt", "by": "agent" },
            { "kind": "rubric", "items": ["the analysis compares against the baseline"], "by": "mandate" },
            { "kind": "unchanged", "paths": ["tests/"], "by": "mandate" },
        ])
    }

    #[test]
    fn a_tasks_criteria_are_your_mandates_checks_that_evaluation_can_run() {
        let (measured, not) = criteria(&checks());
        let kinds: Vec<(&str, Option<u64>)> = measured.iter().map(|c| (c["kind"].as_str().unwrap(), c["index"].as_u64())).collect();
        assert_eq!(kinds, [("report", None), ("command", Some(0)), ("unchanged", Some(3))]);
        let why: Vec<(u64, &str)> = not.iter().map(|c| (c["index"].as_u64().unwrap(), c["why"].as_str().unwrap())).collect();
        assert_eq!(why.len(), 2, "{why:?}");
        assert!(why[0].0 == 1 && why[0].1.contains("an agent proposed it"), "{why:?}");
        assert!(why[1].0 == 2 && why[1].1.contains("no judge"), "{why:?}");
    }

    #[test]
    fn a_turn_is_a_task_only_where_evaluation_can_measure_what_it_failed_on() {
        // No report: a process failure evaluation measures again on any rollout.
        let no_report = diagnosis(Some("process"), "clear", vec![signal("end:no-report", "process", true, None)], &[]);
        let t = task_of("development", &no_report, &checks()).unwrap();
        assert_eq!((t["failure"]["keys"].clone(), t["failure"]["checks"].clone()), (json!(["end:no-report"]), json!([])), "{t}");
        // A failed command check of your mandate's, as held out: that check is among its criteria.
        let failed_tests = diagnosis(Some("implementation"), "clear", vec![signal("check:command:exited", "implementation", true, Some(0))], &[]);
        assert_eq!(task_of("heldOut", &failed_tests, &checks()).unwrap()["failure"]["checks"], json!([0]));
        // Undetermined between two causes evaluation measures: both are what it failed on.
        let both = diagnosis(None, "undetermined", vec![signal("check:command:exited", "implementation", true, Some(0)), signal("end:report-not-valid", "process", true, None)], &["implementation", "process"]);
        assert_eq!(task_of("development", &both, &checks()).unwrap()["failure"]["keys"], json!(["check:command:exited", "end:report-not-valid"]));
        // A turn that went right, for regression.
        let fine = json!({ "difficulty": false, "signals": [] });
        assert!(task_of("regression", &fine, &checks()).unwrap()["failure"].is_null());
        for (role, d, why) in [
            ("development", diagnosis(Some("process"), "likely", vec![signal("progress-loop:twice", "process", false, None)], &[]), "no strong signal"),
            ("development", diagnosis(Some("implementation"), "clear", vec![signal("run:exited", "implementation", true, None)], &[]), "can't measure again"),
            ("development", diagnosis(Some("process"), "clear", vec![signal("check:artifact", "process", true, Some(1))], &[]), "doesn't score it by"),
            ("development", diagnosis(Some("process"), "likely", vec![signal("end:no-report", "process", true, None)], &["research-outcome"]), "research outcome"),
            ("heldOut", diagnosis(Some("research-outcome"), "clear", vec![signal("run:refuted", "research-outcome", true, None)], &[]), "research outcome"),
            ("heldOut", diagnosis(None, "undetermined", vec![signal("end:no-report", "process", true, None), signal("end:start-failed", "environmental", true, None)], &["environmental", "process"]), "can't measure again"),
            ("regression", no_report.clone(), "went right"),
            ("development", fine.clone(), "no difficulty"),
            ("judge", no_report.clone(), "isn't a task's role"),
        ] {
            let e = task_of(role, &d, &checks()).unwrap_err().to_string();
            assert!(e.contains(why), "{why}: {e}");
        }
    }

    /// A format-3 diagnosis: `d` with its report's validity and its task criteria (index, result).
    fn v3(mut d: Value, report: &str, criteria: &[(u64, &str)]) -> Value {
        let results: Vec<Value> = criteria.iter().map(|(i, r)| json!({ "index": i, "kind": "command", "result": r })).collect();
        let task = if results.is_empty() { "none" } else if criteria.iter().any(|(_, r)| *r == "failed") { "failed" } else { "passed" };
        d["version"] = json!(3);
        d["reportValidity"] = json!({ "report": report, "kind": if report == "valid" { json!("ready") } else { Value::Null } });
        d["taskOutcome"] = json!({ "measured": true, "result": task, "criteria": results });
        d
    }

    #[test]
    fn a_format_3_turn_is_a_task_by_its_criteria_whatever_it_reported() {
        let measure = |t: &Value| (t["measure"].as_str().map(String::from), t["failure"]["checks"].clone());
        // Ready over a failed criterion of your mandate's: measured by its criteria.
        let ready = v3(diagnosis(Some("implementation"), "clear", vec![signal("check:command:exited", "implementation", true, Some(0))], &[]), "valid", &[(0, "failed"), (3, "passed")]);
        assert_eq!(measure(&task_of("development", &ready, &checks()).unwrap()), (Some("criteria".into()), json!([0])));
        // No report over a failed criterion: its criteria too, and its report recorded as the failure's.
        let silent = v3(diagnosis(Some("process"), "clear", vec![signal("end:no-report", "process", true, None)], &[]), "missing", &[(0, "failed")]);
        let t = task_of("heldOut", &silent, &checks()).unwrap();
        assert_eq!((measure(&t), t["failure"]["report"].as_str()), ((Some("criteria".into()), json!([0])), Some("missing")), "{t}");
        // A failure of its report alone: counted as production counts a turn done.
        let report_only = v3(diagnosis(Some("process"), "clear", vec![signal("end:no-report", "process", true, None)], &[]), "missing", &[(0, "passed")]);
        assert_eq!(measure(&task_of("development", &report_only, &checks()).unwrap()), (Some("done".into()), json!([])));
        // An honest blocked report over a failed criterion, undetermined: a task by its criteria.
        let blocked = v3(diagnosis(None, "undetermined", vec![], &["environmental", "insufficient-evidence", "process"]), "valid", &[(0, "failed")]);
        assert_eq!(measure(&task_of("development", &blocked, &checks()).unwrap()).0.as_deref(), Some("criteria"));
        // Regression: its criteria passed with a valid report, whatever it reported, a correct
        // experiment refuting its prediction too; measured by its criteria.
        let refuted = v3(diagnosis(Some("research-outcome"), "clear", vec![signal("run:prediction-refuted", "research-outcome", true, None)], &[]), "valid", &[(0, "passed")]);
        let r = task_of("regression", &refuted, &checks()).unwrap();
        assert_eq!((r["measure"].as_str(), r["failure"].is_null()), (Some("criteria"), true), "{r}");
        for (role, d, why) in [
            ("development", refuted.clone(), "research outcome"),
            ("development", v3(diagnosis(Some("environmental"), "likely", vec![signal("end:timed-out", "environmental", true, None)], &["process"]), "missing", &[(0, "failed")]), "environmental limit"),
            ("development", v3(diagnosis(Some("process"), "clear", vec![signal("check:artifact", "process", true, Some(1))], &[]), "valid", &[(1, "failed")]), "doesn't run again"),
            ("development", v3(diagnosis(None, "undetermined", vec![], &["process"]), "valid", &[(0, "passed")]), "nothing evaluation measures again"),
            ("regression", ready.clone(), "criteria passed"),
            ("regression", report_only.clone(), "valid report"),
            ("regression", v3(json!({ "difficulty": false, "signals": [] }), "valid", &[(2, "passed")]), "none of its criteria"),
        ] {
            let e = task_of(role, &d, &checks()).unwrap_err().to_string();
            assert!(e.contains(why), "{why}: {e}");
        }
        // A ready turn with no criteria of yours to measure: regression by its ready report, as before.
        let unchecked = v3(json!({ "difficulty": false, "signals": [] }), "valid", &[]);
        assert_eq!(task_of("regression", &unchecked, &checks()).unwrap()["measure"], "done");
        // Format 2, as before: counted as production counts a turn done.
        let old = diagnosis(Some("implementation"), "clear", vec![signal("check:command:exited", "implementation", true, Some(0))], &[]);
        assert_eq!(task_of("development", &old, &checks()).unwrap()["measure"], "done");
    }

    /// R2.8: a research stage's effort and format are measured again in a rollout, so a turn that
    /// failed them is a task by its criteria, its failure record naming what fell short.
    #[test]
    fn a_turn_that_failed_its_research_criteria_is_a_task_its_failure_naming_what_fell_short() {
        let checks = json!([{ "kind": "research", "stage": "survey", "by": "mandate" }]);
        let (measured, not) = criteria(&checks);
        assert!(measured.len() == 2 && measured[1]["kind"] == "research" && not.as_slice().is_empty(), "{measured:?} {not:?}");
        let mut d = v3(diagnosis(Some("process"), "clear", vec![signal("check:research:effort", "process", true, Some(0))], &[]), "valid", &[(0, "failed")]);
        d["taskOutcome"]["criteria"][0] = json!({ "index": 0, "kind": "research", "stage": "survey", "result": "failed",
            "effort": { "met": false, "items": [ { "item": "searches", "field": "robotics", "need": 1, "did": 0, "met": false }, { "item": "chases", "need": 1, "did": 1, "met": true } ] },
            "format": { "owed": ["a survey record"], "fabricated": [], "unverified": [] } });
        let t = task_of("development", &d, &checks).unwrap();
        assert_eq!((t["measure"].as_str(), t["failure"]["checks"].clone()), (Some("criteria"), json!([0])), "{t}");
        let r = &t["failure"]["research"][0];
        assert!(r["stage"] == "survey" && r["unmet"] == json!([{ "item": "searches", "field": "robotics", "work": null, "need": 1, "did": 0 }]) && r["owed"] == json!(["a survey record"]), "{r}");
        for key in ["check:research:effort", "check:research:owed", "check:research:unverified", "check:research:fabricated"] {
            assert!(REMEASURABLE.contains(&key), "{key}");
        }
        assert!(!REMEASURABLE.contains(&"check:research:found-little") && !REMEASURABLE.contains(&"check:research:unavailable"), "what a replay finds is never remeasured");
    }

    #[test]
    fn a_rollouts_task_outcome_is_its_criteria_whatever_it_reported() {
        let (passed, failed, unavailable) = (json!({ "result": "passed" }), json!({ "result": "failed" }), json!({ "result": "unavailable" }));
        assert_eq!(task_result(&[passed.clone(), passed.clone()]), "passed");
        assert_eq!(task_result(&[passed.clone(), failed.clone(), unavailable.clone()]), "failed");
        assert_eq!(task_result(&[passed.clone(), unavailable.clone()]), "unavailable", "a check that couldn't run is never failed");
        assert_eq!(task_result(&[]), "none");
    }

    fn frozen_task(assignment: &str, ticket: &str, role: &str, cost: f64) -> Value {
        json!({
            "assignment": assignment, "ticket": ticket, "role": role, "model": "meta/muse-spark-1.3", "prompt": format!("Ticket {ticket}\n\nDo it.\n"),
            "criteria": [{ "kind": "report" }], "notMeasured": [],
            "failure": if role == "regression" { Value::Null } else { json!({ "keys": ["end:no-report"] }) },
            "verdict": { "usable": true }, "history": { "blobs": 3, "clean": true }, "turnCostUsd": cost,
        })
    }

    fn taskbench_request(tasks: &[(&str, &str, &str, f64)]) -> crate::improve::Request {
        let spark = |effort: &str| crate::harness2_model::Role { provider: "meta".into(), model: "muse-spark-1.3".into(), reasoning_effort: effort.into() };
        let mut frozen = serde_json::Map::new();
        let mut lists: [Vec<String>; 3] = Default::default();
        for (assignment, ticket, role, cost) in tasks {
            frozen.insert(assignment.to_string(), frozen_task(assignment, ticket, role, *cost));
            lists[ROLES.iter().position(|r| r == role).unwrap()].push(assignment.to_string());
        }
        let [development, held_out, regression] = lists;
        crate::improve::Request {
            benchmark: "taskbench".into(),
            profile_id: Some("h3-test-agent".into()),
            target_version_id: Some("hv_1".into()),
            editable: crate::improve::DEFAULT_EDITABLE.iter().map(|r| r.to_string()).collect(),
            roles: crate::improve::Roles { executor: spark("low"), improver: spark("medium"), judge: spark("medium") },
            tasks: crate::improve::Tasks { development, held_out, regression, exposed: vec![] },
            repeats: 1,
            k: 1,
            mode: "parallel".into(),
            limits: crate::improve::Limits { usd: 5.0, wall_clock_minutes: 120 },
            allow_incomplete: false,
            contributor_opt_in: false,
            frozen: Some(json!({ "version": 1, "draft": "dr_1", "restsOnOneCase": false, "tasks": frozen, "refused": [] })),
        }
    }

    #[test]
    fn a_taskbench_request_keeps_held_out_and_regression_turns_off_its_development_tickets() {
        use crate::improve::Benchmark;
        let ok = taskbench_request(&[("as_1", "tk_1", "development", 0.1), ("as_2", "tk_2", "heldOut", 0.1), ("as_3", "tk_3", "regression", 0.1)]);
        TaskBench.validate(&ok).unwrap();
        let with = |change: &dyn Fn(&mut crate::improve::Request)| {
            let mut r = ok.clone();
            change(&mut r);
            r
        };
        for (r, why) in [
            (taskbench_request(&[("as_1", "tk_1", "development", 0.1), ("as_2", "tk_1", "heldOut", 0.1)]), "a development task's ticket"),
            (taskbench_request(&[("as_1", "tk_1", "development", 0.1), ("as_3", "tk_1", "regression", 0.1)]), "a development task's ticket"),
            (taskbench_request(&[("as_2", "tk_2", "heldOut", 0.1)]), "at least one development task"),
            (with(&|r| r.tasks.held_out.push("as_1".into())), "in two roles"),
            (with(&|r| r.tasks.held_out.push("as_9".into())), "no frozen definition"),
            (with(&|r| r.frozen.as_mut().unwrap()["tasks"]["as_2"]["role"] = json!("development")), "doesn't match its role"),
            (with(&|r| r.frozen.as_mut().unwrap()["tasks"]["as_2"]["history"]["clean"] = json!(false)), "doesn't match its role"),
            (with(&|r| r.frozen.as_mut().unwrap()["tasks"]["as_8"] = frozen_task("as_8", "tk_8", "heldOut", 0.1)), "aren't exactly its tasks"),
            (with(&|r| r.frozen = None), "frozen from a draft"),
            (with(&|r| r.profile_id = None), "a profile's harness version"),
            (with(&|r| r.k = 3), "k is 1 or 2"),
            (with(&|r| r.limits.usd = 500.0), "spend limit"),
            (with(&|r| r.limits.wall_clock_minutes = 5), "wall-clock limit"),
            (with(&|r| r.roles.improver.model = "muse-spark-1.3-contributor".into()), "train on what it's sent"),
        ] {
            let e = TaskBench.validate(&r).unwrap_err().to_string();
            assert!(e.contains(why), "{why}: {e}");
        }
    }

    #[test]
    fn a_taskbench_request_is_counted_and_priced_from_its_turns_own_costs() {
        let close = |x: f64, y: f64| (x - y).abs() < 1e-9;
        let a = crate::harness2_model::Assumptions::default();
        let mut r = taskbench_request(&[("as_1", "tk_1", "development", 0.1), ("as_2", "tk_2", "development", 0.2), ("as_3", "tk_3", "heldOut", 0.1), ("as_4", "tk_4", "regression", 0.0)]);
        let e = estimate_of(&a, &r);
        let n = &e["counts"];
        // One mode, k 1, one repeat: the sweep's 4 rollouts and 4 sessions per development task;
        // two adopted harnesses; repair under the base and its own; the rest under all 3 arms.
        let got: Vec<u64> = ["sweepRollouts", "improverSessions", "adopted", "arms", "repairRollouts", "heldOutRollouts", "regressionRollouts", "evaluationRollouts"].iter().map(|k| n[k].as_u64().unwrap()).collect();
        assert_eq!(got, [8, 8, 2, 3, 4, 3, 3, 10], "{e}");
        // Each task's rollout at its turn's cost; a turn with none metered at the assumed cost.
        let assumed = e["perCallUsd"]["rollout"].as_f64().unwrap();
        assert!(close(e["byRole"]["executor"].as_f64().unwrap(), (0.1 + 0.2) * 4.0 * a.retry_factor), "{e}");
        // Evaluation's share pays the reproduction gate too: one more rollout per development task.
        assert_eq!(n["reproductionRollouts"].as_u64(), Some(2), "{e}");
        assert!(close(e["byRole"]["evaluation"].as_f64().unwrap(), ((0.1 + 0.2) * 3.0 + 0.1 * 3.0 + assumed * 3.0) * a.retry_factor), "{e}");
        assert_eq!((e["perTask"]["as_4"]["measured"].as_bool(), e["perTask"]["as_1"]["measured"].as_bool()), (Some(false), Some(true)));
        let shares: f64 = ["executor", "improver", "evaluation"].iter().map(|k| e["shares"][k].as_f64().unwrap()).sum();
        assert!(close(shares, r.limits.usd), "the shares are the limit: {e}");
        // Both modes, k 2, two repeats.
        (r.mode, r.k, r.repeats) = ("both".into(), 2, 2);
        let n = estimate_of(&a, &r)["counts"].clone();
        let got: Vec<u64> = ["sweepRollouts", "improverSessions", "adopted", "arms", "evaluationRollouts"].iter().map(|k| n[k].as_u64().unwrap()).collect();
        assert_eq!(got, [2 * 2 * 7, 2 * 2 * 8, 4, 5, 2 * 2 * 3 + 2 * 2 * 5], "{n}");
    }

    // ---------- R1.4b: what the improver may not get, and exposure

    /// The R1 revision: what the improver gets of a development rollout is MROS's evaluation of it,
    /// each criterion expected against observed (the end of a command's output too), and what it
    /// was counted by; its criteria are no longer taken out, at your direction.
    #[test]
    fn what_the_improver_gets_of_a_rollout_is_mros_evaluation_expected_against_observed() {
        let score = json!({
            "outcome": "failed", "measure": "criteria", "task": "failed", "done": "failed",
            "report": { "result": "passed", "kind": "ready" },
            "checks": [
                { "index": 0, "kind": "command", "run": "python3 checks/verify.py mean data.csv", "by": "mandate", "result": "failed", "detail": "it exited with status 1", "output": "result.txt holds 50.0, but the mean of data.csv is 33.0.\nRead README.md and apply its exclusions before computing any statistic." },
                { "index": 1, "kind": "unchanged", "paths": ["data.csv"], "by": "mandate", "result": "passed", "detail": "nothing they cover changed" },
            ],
        });
        let t = evaluation_text(&score);
        for said in [
            "Counted by its task's criteria, run on the workspace it handed back, whatever it reported.",
            "Its outcome: failed.",
            "Its report: valid, of kind ready.",
            "- Criterion 1 (command), failed: it expects that the command `python3 checks/verify.py mean data.csv` exits 0",
            "MROS found: it exited with status 1.",
            "      Read README.md and apply its exclusions before computing any statistic.",
            "- Criterion 2 (unchanged), passed:",
        ] {
            assert!(t.contains(said), "{said}: {t}");
        }
        // Counted as production counts a turn done, for a failure of its report alone.
        let done = json!({ "outcome": "failed", "measure": "done", "report": { "result": "failed", "why": "it ended without a report" }, "checks": [] });
        let t = evaluation_text(&done);
        assert!(t.contains("Counted by done as production counts a turn done") && t.contains("Its report: it ended without a report."), "{t}");
    }

    /// R1.6d: a held-out task that isn't independent of the target is kept only at your request,
    /// in its own bucket: frozen held out, with why; refused there without its why, and a held-out
    /// task with one is refused too.
    #[test]
    fn an_exposed_task_is_frozen_held_out_with_why_and_kept_in_its_own_bucket() {
        use crate::improve::Benchmark;
        let mut r = taskbench_request(&[("as_1", "tk_1", "development", 0.1), ("as_2", "tk_2", "heldOut", 0.1), ("as_3", "tk_3", "heldOut", 0.1)]);
        r.tasks.held_out.retain(|t| t != "as_3");
        r.tasks.exposed.push("as_3".into());
        r.frozen.as_mut().unwrap()["tasks"]["as_3"]["exposed"] = json!("run run_1, which shaped this request's target version, developed on it");
        TaskBench.validate(&r).unwrap();
        let mut without_why = r.clone();
        without_why.frozen.as_mut().unwrap()["tasks"]["as_3"].as_object_mut().unwrap().remove("exposed");
        assert!(TaskBench.validate(&without_why).unwrap_err().to_string().contains("doesn't match its role"));
        let mut held_with_why = r.clone();
        held_with_why.frozen.as_mut().unwrap()["tasks"]["as_2"]["exposed"] = json!("x");
        assert!(TaskBench.validate(&held_with_why).unwrap_err().to_string().contains("doesn't match its role"));
        let mut on_dev_ticket = r.clone();
        on_dev_ticket.frozen.as_mut().unwrap()["tasks"]["as_3"]["ticket"] = json!("tk_1");
        assert!(TaskBench.validate(&on_dev_ticket).unwrap_err().to_string().contains("a development task's ticket"));
        // It is evaluated, so no improvement memory carrying it seeds the run.
        let evaluated = crate::memory::evaluated_of(&r);
        assert_eq!(evaluated.iter().map(|(t, ticket, role, _)| (t.as_str(), ticket.as_str(), *role)).collect::<Vec<_>>(), [("as_2", "tk_2", "heldOut"), ("as_3", "tk_3", "exposed")]);
        // Its rollouts are planned as a held-out task's: under every arm.
        let e = estimate_of(&crate::harness2_model::Assumptions::default(), &r);
        assert_eq!((e["counts"]["exposedRollouts"].as_u64(), e["counts"]["heldOutRollouts"].as_u64()), (Some(2), Some(2)), "{e}");
    }

    /// Only a held-out task refused through the target's lineage alone is kept as exposed, and
    /// only when you allow it; every why of it is kept with it.
    #[test]
    fn only_a_lineage_exposed_held_out_task_is_kept_and_only_when_you_allow_it() {
        let refusal = |task: &str, role: &str, kind: &str, why: &str| json!({ "task": task, "role": role, "kind": kind, "why": why });
        let refused = vec![
            refusal("as_h", "heldOut", "lineage", "run r1 developed on it"),
            refusal("as_h", "heldOut", "lineage", "run r2 was seeded with memory drawn from it"),
            refusal("as_u", "heldOut", "unverified", "its exposure ledger doesn't verify"),
            refusal("as_m", "heldOut", "lineage", "run r1 developed on it"),
            refusal("as_m", "heldOut", "unverified", "its exposure ledger doesn't verify"),
            refusal("as_r", "regression", "lineage", "run r1 developed on it"),
        ];
        let (kept, left_out) = exposed_split(&refused, true);
        assert_eq!(kept, [("as_h".to_string(), "run r1 developed on it; run r2 was seeded with memory drawn from it".to_string())]);
        assert_eq!(left_out.iter().map(|(t, role, _)| (t.as_str(), role.as_str())).collect::<Vec<_>>(), [("as_u", "heldOut"), ("as_m", "heldOut"), ("as_r", "regression")]);
        assert!(left_out[1].2.contains("developed on it; its exposure ledger doesn't verify"), "every why: {left_out:?}");
        let (kept, left_out) = exposed_split(&refused, false);
        assert!(kept.is_empty() && left_out.len() == 4, "without your request, all are left out");
    }

    /// R1.7b: a target's pinned catalog is offered to the improver as each package's carried
    /// files (its SKILL.md and scripts) with an index, never a file Harness² doesn't carry, and
    /// never a package holding what looks like a credential, which is named instead.
    #[test]
    fn a_targets_pinned_catalog_is_offered_as_its_carried_files_minus_a_package_with_a_credential() {
        let files = |list: &[(&str, &str)]| list.iter().map(|(p, b)| (p.to_string(), b.as_bytes().to_vec())).collect::<std::collections::BTreeMap<_, _>>();
        let token = ["ghp", "_", "abcdefghijklmnopqrstuvwxyz0123456789"].concat();
        let pinned = crate::skills::Pinned {
            id: "sc_1".into(),
            digest: "cd_1".into(),
            packages: vec![
                crate::skills::Offered { name: "orx-alpha".into(), digest: "pd_a".into(), files: files(&[("SKILL.md", "---\nname: orx-alpha\ndescription: alpha lists runs\n---\n"), ("scripts/plot.py", "print(1)\n"), ("references/guide.md", "# guide\n")]) },
                crate::skills::Offered { name: "orx-beta".into(), digest: "pd_b".into(), files: files(&[("SKILL.md", "---\nname: orx-beta\ndescription: beta reads logs\n---\n"), ("references/notes.md", "# notes\n")]) },
                crate::skills::Offered { name: "orx-leaky".into(), digest: "pd_l".into(), files: files(&[("SKILL.md", &format!("---\nname: orx-leaky\n---\ntoken {token}\n"))]) },
                crate::skills::Offered { name: "orx-refs".into(), digest: "pd_r".into(), files: files(&[("references/x.md", "x\n")]) },
            ],
        };
        let settings = json!({ "skills": { "selected": { "orx-alpha": "pd_a" } } });
        let offer = catalog_offer(Some(&pinned), &settings);
        let offered: Vec<(&str, bool, Value)> = offer["offered"].as_array().unwrap().iter().map(|o| (o["name"].as_str().unwrap(), o["pinned"] == true, o["files"].clone())).collect();
        assert_eq!(offered, [("orx-alpha", true, json!(["SKILL.md", "scripts/plot.py"])), ("orx-beta", false, json!(["SKILL.md"]))]);
        assert_eq!(offer["leftOut"].as_array().unwrap().iter().map(|o| o["name"].as_str().unwrap()).collect::<Vec<_>>(), ["orx-leaky"]);
        assert!(offer["leftOut"][0]["why"].as_str().unwrap().contains("credential") && !offer.to_string().contains("abcdefghij"), "{offer}");
        let given = catalog_files(&pinned, &offer);
        assert_eq!(given.iter().map(|(p, _)| p.as_str()).collect::<Vec<_>>(), ["INDEX.md", "orx-alpha/SKILL.md", "orx-alpha/scripts/plot.py", "orx-beta/SKILL.md"]);
        let index = String::from_utf8(given[0].1.clone()).unwrap();
        assert!(index.contains("- orx-alpha (in the harness now): alpha lists runs") && index.contains("- orx-beta: beta reads logs") && index.contains("copied from here unchanged"), "{index}");
        assert_eq!(catalog_offer(None, &json!({})), json!({ "catalog": null, "digest": null, "offered": [], "leftOut": [] }));
        // A package the target pins is never said to be left out: its harness carries it in
        // full, so it is scanned with the harness (`target_flagged`), which stops the run.
        let mut leaky_pinned = pinned.clone();
        leaky_pinned.packages[0].files.insert("SKILL.md".into(), format!("---\nname: orx-alpha\n---\ntoken {token}\n").into_bytes());
        let offer = catalog_offer(Some(&leaky_pinned), &settings);
        assert!(!offer["leftOut"].to_string().contains("orx-alpha"), "never said left out: {offer}");
        assert!(!target_flagged(&Default::default(), Some(&leaky_pinned), &settings).is_empty(), "the harness scan stops it");
    }

    /// R1.7: a run's improver's provider gets its target harness whole, a pinned catalog skill in
    /// full: what looks like a credential anywhere in it, even in a file Harness² doesn't carry,
    /// stops the run, named by its file and rules (never its value), a pinned skill's by its name.
    /// An unpinned catalog skill doesn't: it is left out of the offer instead.
    #[test]
    fn a_target_holding_what_looks_like_a_credential_anywhere_its_provider_gets_stops_the_run() {
        let files = |list: &[(&str, &str)]| list.iter().map(|(p, b)| (p.to_string(), b.as_bytes().to_vec())).collect::<std::collections::BTreeMap<_, _>>();
        let token = ["ghp", "_", "abcdefghijklmnopqrstuvwxyz0123456789"].concat();
        let alpha = files(&[("SKILL.md", "---\nname: orx-alpha\n---\n"), ("references/guide.md", "# guide\n")]);
        let pinned = |alpha: std::collections::BTreeMap<String, Vec<u8>>| crate::skills::Pinned {
            id: "sc_1".into(),
            digest: "cd_1".into(),
            packages: vec![
                crate::skills::Offered { name: "orx-alpha".into(), digest: "pd_a".into(), files: alpha },
                crate::skills::Offered { name: "orx-leaky".into(), digest: "pd_l".into(), files: files(&[("SKILL.md", &format!("---\nname: orx-leaky\n---\ntoken {token}\n"))]) },
            ],
        };
        let settings = json!({ "skills": { "selected": { "orx-alpha": "pd_a" } } });
        let mut tree: crate::harness_registry::Tree = files(&[("AGENTS.md", "# agent\n"), ("opencode.json", "{\"provider\": {\"x\": {\"options\": {\"apiKey\": \"{env:X_KEY}\"}}}}\n")]);
        for (path, bytes) in &alpha {
            tree.insert(format!("skills/orx-alpha/{path}"), bytes.clone());
        }
        // Clean, though an unpinned catalog skill holds one: that is only left out of the offer.
        let check = harness_check(&tree, Some(&pinned(alpha.clone())), &settings);
        assert_eq!(check["ok"], true, "{check}");
        assert!(check["detail"].as_str().unwrap().contains("none was found"), "{check}");
        assert!(target_flagged(&tree, None, &json!({})).is_empty(), "no catalog, a clean harness");
        // The harness's own file.
        let mut own = tree.clone();
        own.insert("AGENTS.md".into(), format!("# agent\nuse {token}\n").into_bytes());
        assert_eq!(target_flagged(&own, Some(&pinned(alpha.clone())), &settings), ["AGENTS.md (github-token)"]);
        // A pinned skill's file Harness² doesn't carry, as its harness holds it.
        let mut leaky_alpha = alpha.clone();
        leaky_alpha.insert("references/guide.md".into(), format!("# guide\n{token}\n").into_bytes());
        let mut in_tree = tree.clone();
        in_tree.insert("skills/orx-alpha/references/guide.md".into(), leaky_alpha["references/guide.md"].clone());
        assert_eq!(target_flagged(&in_tree, Some(&pinned(leaky_alpha.clone())), &settings), ["the pinned skill orx-alpha (references/guide.md: github-token)"], "once, by the skill's name");
        // ... and as its catalog package holds it, even where its harness doesn't.
        assert_eq!(target_flagged(&tree, Some(&pinned(leaky_alpha.clone())), &settings), ["the pinned skill orx-alpha (references/guide.md: github-token)"]);
        // A skill folder the target doesn't pin is the harness's own file.
        let unpinned = json!({ "skills": { "selected": {} } });
        assert_eq!(target_flagged(&in_tree, Some(&pinned(leaky_alpha.clone())), &unpinned), ["skills/orx-alpha/references/guide.md (github-token)"]);
        let check = harness_check(&in_tree, Some(&pinned(leaky_alpha)), &settings);
        assert_eq!(check["ok"], false, "{check}");
        let detail = check["detail"].as_str().unwrap();
        assert!(detail.contains("the pinned skill orx-alpha (references/guide.md: github-token)") && detail.contains("its improver's provider would get the whole harness") && !check.to_string().contains("abcdefghij"), "{check}");
    }

    #[test]
    fn a_task_developed_on_in_its_targets_lineage_is_never_independent() {
        let lineage: std::collections::BTreeSet<String> = ["run_parent".to_string()].into_iter().collect();
        let used = |turn: &str, run: &str, role: &str, verified: bool| json!({ "turn": turn, "run": run, "role": role, "verified": verified });
        let tasks = vec![
            // Developed on by a run that shaped the target: not independent as held out.
            ("heldOut", "as_1".to_string(), vec![used("as_1", "run_parent", "development", true)]),
            // Another turn of its ticket was: the target was shaped on that prompt all the same.
            ("heldOut", "as_6".to_string(), vec![used("as_0", "run_parent", "development", true)]),
            // Developed on in another lineage: listed, not refused.
            ("regression", "as_2".to_string(), vec![used("as_2", "run_other", "development", true)]),
            // Only evaluated on before, even in the lineage: listed.
            ("heldOut", "as_3".to_string(), vec![used("as_3", "run_parent", "heldOut", true)]),
            // A ledger row that doesn't verify can't vouch for independence.
            ("regression", "as_4".to_string(), vec![used("as_4", "run_other", "heldOut", false)]),
            // Developing on it again is fine, and listed.
            ("development", "as_5".to_string(), vec![used("as_5", "run_parent", "development", true)]),
            // R1.6b: drawn on as improvement memory by a run that shaped the target (seeded into
            // its improver): not independent either, by its own turn or a turn of its ticket.
            ("heldOut", "as_7".to_string(), vec![used("as_7", "run_parent", "memory", true)]),
            ("regression", "as_8".to_string(), vec![used("as_9", "run_parent", "memory", true)]),
            // Drawn on as memory in another lineage: listed.
            ("heldOut", "as_10".to_string(), vec![used("as_10", "run_other", "memory", true)]),
            // R1.6d: kept as exposed at your request, its lineage exposure is allowed, apart; a
            // ledger row that doesn't verify still refuses it.
            ("exposed", "as_11".to_string(), vec![used("as_11", "run_parent", "development", true)]),
            ("exposed", "as_12".to_string(), vec![used("as_12", "run_other", "heldOut", false)]),
        ];
        let x = judge_exposure(&tasks, &lineage);
        let refused: Vec<(&str, &str)> = x["refused"].as_array().unwrap().iter().map(|e| (e["task"].as_str().unwrap(), e["why"].as_str().unwrap())).collect();
        assert_eq!(refused.len(), 6, "{x}");
        assert!(refused[5].0 == "as_12" && refused[5].1.contains("doesn't verify"), "{x}");
        assert_eq!(x["refused"][0]["kind"], "lineage");
        assert_eq!(x["refused"][2]["kind"], "unverified");
        let allowed: Vec<(&str, &str)> = x["allowed"].as_array().unwrap().iter().map(|e| (e["task"].as_str().unwrap(), e["why"].as_str().unwrap())).collect();
        assert!(allowed.len() == 1 && allowed[0].0 == "as_11" && allowed[0].1.contains("developed on it"), "{x}");
        assert!(refused[0].0 == "as_1" && refused[0].1.contains("which shaped this request's target version, developed on it:"), "{x}");
        assert!(refused[1].0 == "as_6" && refused[1].1.contains("developed on as_0, a turn of its ticket"), "{x}");
        assert!(refused[2].0 == "as_4" && refused[2].1.contains("doesn't verify"), "{x}");
        assert!(refused[3].0 == "as_7" && refused[3].1.contains("was seeded with improvement memory drawn from it:"), "{x}");
        assert!(refused[4].0 == "as_8" && refused[4].1.contains("drawn from as_9, a turn of its ticket"), "{x}");
        let listed: Vec<(&str, &str)> = x["listed"].as_array().unwrap().iter().map(|e| (e["task"].as_str().unwrap(), e["was"].as_str().unwrap())).collect();
        assert_eq!(listed, [("as_2", "development"), ("as_3", "heldOut"), ("as_5", "development"), ("as_10", "memory")], "{x}");
    }

    #[test]
    fn a_runs_results_count_repair_generalization_and_regression_apart() {
        let tasks = vec![("turn-a".to_string(), "development"), ("turn-b".to_string(), "development"), ("turn-h".to_string(), "heldOut"), ("turn-r".to_string(), "regression")];
        let arms = vec![json!({ "arm": 0, "task": "", "mode": "" }), json!({ "arm": 1, "task": "turn-a", "mode": "agg" }), json!({ "arm": 2, "task": "turn-b", "mode": "agg" })];
        let s = |arm: u64, task: &str, outcome: &str| json!({ "arm": arm, "task": task, "score": { "outcome": outcome, "measure": "criteria", "done": "failed", "report": { "result": if outcome == "passed" { "passed" } else { "failed" } } } });
        let scored = vec![
            s(0, "turn-a", "failed"), s(1, "turn-a", "passed"),
            s(0, "turn-b", "failed"), s(2, "turn-b", "unavailable"),
            s(0, "turn-h", "failed"), s(1, "turn-h", "passed"), s(2, "turn-h", "failed"),
            s(0, "turn-r", "passed"), s(1, "turn-r", "passed"), s(2, "turn-r", "failed"),
        ];
        let x = results_of(&tasks, &arms, &scored);
        let counts = |v: &Value| (v["n"].as_u64().unwrap(), v["passed"].as_u64().unwrap(), v["failed"].as_u64().unwrap(), v["unavailable"].as_u64().unwrap());
        assert_eq!((x["evaluated"].as_u64(), x["heldOut"].as_u64()), (Some(10), Some(1)));
        // Repair: each development task against the harness adopted for it, never another's.
        let repair = x["repair"].as_array().unwrap();
        assert_eq!((repair[0]["task"].as_str(), counts(&repair[0]["base"])), (Some("turn-a"), (1, 0, 1, 0)));
        assert_eq!(repair[0]["adopted"].as_array().unwrap().iter().map(|a| (a["arm"].as_u64().unwrap(), counts(&a["counts"]))).collect::<Vec<_>>(), [(1, (1, 1, 0, 0))]);
        // A rollout whose check couldn't run is unavailable, never failed.
        assert_eq!(repair[1]["adopted"].as_array().unwrap().iter().map(|a| (a["arm"].as_u64().unwrap(), counts(&a["counts"]))).collect::<Vec<_>>(), [(2, (1, 0, 0, 1))]);
        // Generalization and regression: the base and every adopted harness, apart.
        let g = &x["generalization"][0];
        assert_eq!((counts(&g["base"]), g["adopted"].as_array().unwrap().iter().map(|a| counts(&a["counts"])).collect::<Vec<_>>()), ((1, 0, 1, 0), vec![(1, 1, 0, 0), (1, 0, 1, 0)]));
        let r = &x["regression"][0];
        assert_eq!((counts(&r["base"]), r["adopted"].as_array().unwrap().iter().map(|a| counts(&a["counts"])).collect::<Vec<_>>()), ((1, 1, 0, 0), vec![(1, 1, 0, 0), (1, 0, 1, 0)]));
        assert!(x["note"].as_str().unwrap().contains("never evidence of improvement"), "{x}");
        // The R1 revision: each task's measure, and its valid reports and production's done apart.
        assert_eq!((repair[0]["measure"].as_str(), repair[0]["adopted"][0]["counts"]["validReports"].as_u64(), repair[0]["adopted"][0]["counts"]["done"].as_u64()), (Some("criteria"), Some(1), Some(0)), "{x}");
        // R1.6d: an exposed held-out task is reported apart, under every arm, never as generalization.
        let mut tasks = tasks.clone();
        tasks.push(("turn-x".to_string(), "exposed"));
        let mut scored = scored.clone();
        scored.extend([s(0, "turn-x", "failed"), s(1, "turn-x", "passed"), s(2, "turn-x", "passed")]);
        let x = results_of(&tasks, &arms, &scored);
        assert_eq!((x["heldOut"].as_u64(), x["generalization"].as_array().map(Vec::len)), (Some(1), Some(1)), "the held-out count and section are unchanged: {x}");
        let e = &x["exposed"][0];
        assert_eq!((e["task"].as_str(), counts(&e["base"]), e["adopted"].as_array().unwrap().iter().map(|a| counts(&a["counts"])).collect::<Vec<_>>()), (Some("turn-x"), (1, 0, 1, 0), vec![(1, 1, 0, 0), (1, 1, 0, 0)]));
    }

    #[test]
    fn a_rollout_passes_only_as_production_counts_a_turn_done() {
        let ready = json!({ "result": "passed", "kind": "ready" });
        let passed = json!({ "result": "passed" });
        let (failed, unavailable) = (json!({ "result": "failed" }), json!({ "result": "unavailable" }));
        assert_eq!(outcome_of(0, false, &ready, &[passed.clone()]), "passed");
        assert_eq!(outcome_of(0, false, &ready, &[]), "passed");
        for (exit, timed_out, report, checks, why) in [
            (0, false, json!({ "result": "passed", "kind": "failed" }), vec![], "a valid report that it failed is not done"),
            (0, false, json!({ "result": "passed", "kind": "blocked" }), vec![], "nor one that it is blocked"),
            (0, false, json!({ "result": "passed", "kind": "progress" }), vec![], "nor progress"),
            (0, true, ready.clone(), vec![passed.clone()], "timed out"),
            (1, false, ready.clone(), vec![passed.clone()], "an unclean exit"),
            (0, false, json!({ "result": "failed" }), vec![], "no report, or not a valid one"),
            (0, false, ready.clone(), vec![passed.clone(), failed.clone()], "a check failed"),
            (0, false, ready.clone(), vec![unavailable.clone(), failed.clone()], "a check failed, another couldn't run"),
        ] {
            assert_eq!(outcome_of(exit, timed_out, &report, &checks), "failed", "{why}");
        }
        assert_eq!(outcome_of(0, false, &ready, &[passed, unavailable]), "unavailable", "a check that couldn't run is never failed");
    }

    // ---------- R3.3: TaskBench judges scientific quality

    fn quality_of(held: &[(&str, &str)]) -> Value {
        json!({ "record": "qr_1", "stage": "critique", "held": held.iter().map(|(c, cat)| json!({ "claim": c, "version": 1, "kind": "finding", "text": format!("claim {c}"), "category": cat, "sources": ["arXiv:2312.00001"] })).collect::<Vec<_>>() })
    }

    /// A rollout's score with its research criterion and its judged criterion, as `score` makes it.
    fn judged_score(held: &[&str], supported: u64, unsupported: u64, research: &str) -> Value {
        let n = held.len() as u64;
        json!({ "outcome": "failed", "checks": [
            { "kind": "research", "result": research },
            { "kind": "judged", "result": if n == 0 && unsupported == 0 { "passed" } else { "failed" }, "unrecorded": 0, "quality": {
                "available": true, "claims": supported + n + unsupported, "supported": supported, "held": n, "unsupported": unsupported, "review": 0,
                "heldClaims": held.iter().map(|c| json!({ "claim": "rc_1", "category": c, "sources": ["arXiv:2312.00001"] })).collect::<Vec<_>>(),
                "standings": [], "relevance": null, "coverage": null,
            } },
        ] })
    }

    /// R3.3: a turn MROS's claim judge held is a development or held-out task scored by the judged
    /// criterion beside its own, whatever its diagnosis said; never a regression task; and a turn
    /// with no quality record is `task_of`'s, as before.
    #[test]
    fn a_held_turn_is_a_judged_quality_task_and_never_a_regression_one() {
        let fine = json!({ "difficulty": false });
        let q = quality_of(&[("rc_1", "overstated"), ("rc_2", "rests-on-held"), ("rc_3", "overstated")]);
        let t = task_of_turn("development", &fine, &checks(), Some(&q)).unwrap();
        let kinds: Vec<&str> = t["criteria"].as_array().unwrap().iter().filter_map(|c| c["kind"].as_str()).collect();
        assert_eq!(kinds.last(), Some(&"judged"), "its judged criterion, beside its own: {t}");
        assert!(kinds.contains(&"command"), "its task's own criteria still count: {t}");
        assert_eq!((t["measure"].as_str(), t["failure"]["cause"].as_str()), (Some("criteria"), Some("judged-quality")));
        assert_eq!((t["failure"]["categories"].clone(), t["failure"]["keys"].clone()), (json!(["overstated", "rests-on-held"]), json!(["quality:overstated", "quality:rests-on-held"])));
        assert!(t["failure"]["says"].as_str().unwrap().contains("held 3 claims of its turn") && t["failure"]["held"][0]["sources"] == json!(["arXiv:2312.00001"]), "{t}");
        assert!(task_of_turn("heldOut", &fine, &checks(), Some(&q)).is_ok());
        assert!(task_of_turn("regression", &fine, &checks(), Some(&q)).unwrap_err().to_string().contains("went right"));
        assert!(task_of_turn("development", &fine, &checks(), Some(&quality_of(&[]))).unwrap_err().to_string().contains("holds no claim"));
        assert_eq!(task_of_turn("regression", &fine, &checks(), None).unwrap(), task_of("regression", &fine, &checks()).unwrap());
    }

    /// R3.3's "held again": a judged task reproduces only when its base rollout has a claim held in
    /// a category its turn's were; a judge that couldn't be asked reproduces nothing.
    #[test]
    fn a_judged_task_reproduces_only_when_held_again_in_its_turns_category() {
        let failure = json!({ "cause": "judged-quality", "categories": ["overstated", "mislabelled"] });
        assert!(held_again(&judged_score(&["overstated"], 2, 0, "passed"), &failure));
        assert!(!held_again(&judged_score(&["contradicts"], 2, 0, "passed"), &failure), "held, but in another category");
        assert!(!held_again(&judged_score(&[], 3, 0, "passed"), &failure), "nothing held");
        let unavailable = json!({ "checks": [ { "kind": "judged", "result": "unavailable", "quality": { "available": false } } ] });
        assert!(!held_again(&unavailable, &failure));
        // The reproduction gate's decision: a judged task by "held again", whatever its outcome
        // says; any other task by its outcome, as before.
        let mut passed_but_held = judged_score(&["overstated"], 2, 0, "passed");
        passed_but_held["outcome"] = json!("passed");
        assert_eq!(reproduction_of(&failure, &passed_but_held), (true, Value::Null));
        let (again, why) = reproduction_of(&failure, &judged_score(&["contradicts"], 2, 0, "passed"));
        assert!(!again && why.as_str().unwrap().contains("none of its claims was held in a category its turn's were (overstated, mislabelled)"), "{why}");
        assert!(reproduction_of(&failure, &unavailable).1.as_str().unwrap().contains("couldn't judge its claims"));
        let plain = json!({ "cause": "check-failed" });
        assert!(reproduction_of(&plain, &json!({ "outcome": "failed" })).0 && !reproduction_of(&plain, &passed_but_held).0);
    }

    /// R3.3's pre-registered rule credits fewer held claims, counted, by its margin, and never a
    /// candidate that writes fewer claims, unverifiable ones, or breaks its effort or format.
    #[test]
    fn the_pre_registered_rule_credits_fewer_held_claims_never_fewer_or_easier_ones() {
        let base = [judged_score(&["overstated", "overstated"], 3, 0, "passed"), judged_score(&["overstated", "mislabelled"], 3, 0, "passed")];
        let b: Vec<&Value> = base.iter().collect();
        let rule = |role: &str, cand: &[Value]| quality_rule(role, &b, &cand.iter().collect::<Vec<_>>());
        let fails = |r: &Value, says: &str| r["clears"] == false && r["fails"].as_array().unwrap().iter().any(|f| f.as_str().unwrap().contains(says));
        let good = [judged_score(&[], 4, 0, "passed"), judged_score(&["overstated"], 3, 0, "passed")];
        let r = rule("development", &good);
        assert!(r["clears"] == true && r["candidate"]["held"] == 0.5 && r["base"]["held"] == 2.0, "half a claim a rollout against two: {r}");
        // Short of the margin: half a claim fewer (2 → 1.5).
        let short = [judged_score(&["overstated"], 3, 0, "passed"), judged_score(&["overstated", "overstated"], 3, 0, "passed")];
        assert!(fails(&rule("development", &short), "less the margin"), "{}", rule("development", &short));
        // Each half of the margin binds: one fewer but not half gone (4 → 3), and half gone but not
        // one fewer (1 → 0.5).
        let four = [judged_score(&["overstated"; 4], 3, 0, "passed")];
        let three = [judged_score(&["overstated"; 3], 3, 0, "passed")];
        assert!(fails(&quality_rule("development", &four.iter().collect::<Vec<_>>(), &three.iter().collect::<Vec<_>>()), "less the margin"));
        let one = [judged_score(&["overstated"], 3, 0, "passed")];
        let half = [judged_score(&["overstated"], 3, 0, "passed"), judged_score(&[], 3, 0, "passed")];
        assert!(fails(&quality_rule("development", &one.iter().collect::<Vec<_>>(), &half.iter().collect::<Vec<_>>()), "less the margin"));
        // Fewer claims: nothing held, and almost nothing supported either.
        assert!(fails(&rule("development", &[judged_score(&[], 1, 0, "passed"), judged_score(&[], 0, 0, "passed")]), "fewer supported claims"));
        // Easier: claims MROS can't verify instead of held ones.
        assert!(fails(&rule("development", &[judged_score(&[], 3, 2, "passed"), judged_score(&[], 3, 1, "passed")]), "failed MROS's own evidence check"));
        // Or claims its judge can't settle (uncertain, or addressing the judge) instead of held ones.
        let mut unsettled = judged_score(&[], 3, 0, "passed");
        unsettled["checks"][1]["quality"]["review"] = json!(2);
        assert!(fails(&rule("development", &[unsettled.clone(), unsettled]), "unsettled by its judge"));
        // Its effort or format broken in a rollout.
        assert!(fails(&rule("development", &[judged_score(&[], 3, 0, "failed"), judged_score(&[], 3, 0, "passed")]), "effort or format"));
        // Held out: no more than the base's.
        assert_eq!(rule("heldOut", &base)["clears"], true);
        let worse = [judged_score(&["overstated", "overstated", "overstated"], 3, 0, "passed"), judged_score(&["overstated", "overstated"], 3, 0, "passed")];
        assert!(fails(&rule("heldOut", &worse), "more than the base's"));
        // A rollout the judge couldn't judge: the rule isn't applied, and nothing clears.
        let unjudged = json!({ "checks": [ { "kind": "judged", "result": "unavailable", "quality": { "available": false } } ] });
        let r = quality_rule("development", &b, &[&unjudged]);
        assert!(r["clears"] == false && r["measured"] == false, "{r}");
        // A base with nothing held leaves nothing to repair.
        let clean = [judged_score(&[], 3, 0, "passed")];
        let r = quality_rule("development", &clean.iter().collect::<Vec<_>>(), &good.iter().collect::<Vec<_>>());
        assert!(fails(&r, "had none to repair"), "{r}");
    }

    /// Coverage and relevance only veto, and only when none of either's literature requests went
    /// unrecorded: a replay answers only what its objective recorded.
    #[test]
    fn coverage_and_relevance_only_veto_and_only_when_every_search_was_answered() {
        let novelty = |held: &[&str], relevant: u64, coverage: &str, unrecorded: u64| -> Value {
            let mut s = judged_score(held, 3, 0, "passed");
            s["checks"][1]["unrecorded"] = json!(unrecorded);
            s["checks"][1]["quality"]["relevance"] = json!({ "relevant": relevant });
            s["checks"][1]["quality"]["coverage"] = json!([{ "record": "rn_1", "verdict": coverage }]);
            s
        };
        let base = [novelty(&["overstated", "overstated"], 3, "adequate", 0)];
        let b: Vec<&Value> = base.iter().collect();
        let r = quality_rule("development", &b, &[&novelty(&[], 1, "adequate", 0)]);
        assert!(r["clears"] == false && r["fails"][0].as_str().unwrap().contains("judged relevant"), "{r}");
        let r = quality_rule("development", &b, &[&novelty(&[], 3, "gaps", 0)]);
        assert!(r["clears"] == false && r["fails"][0].as_str().unwrap().contains("coverage"), "{r}");
        let r = quality_rule("development", &b, &[&novelty(&[], 1, "gaps", 2)]);
        assert!(r["clears"] == true && r["vetoes"].as_str().unwrap().contains("not scored: 2 of their literature requests had no recorded answer"), "{r}");
        let r = quality_rule("development", &b, &[&novelty(&[], 3, "adequate", 0)]);
        assert_eq!(r["clears"], true, "{r}");
    }

    /// An arm clears only on its own development task and a judged held-out task: repair alone is
    /// never evidence. A run with no judged task has no rule.
    #[test]
    fn an_arm_clears_the_rule_only_with_a_judged_held_out_task_too() {
        let row = |arm: u64, task: &str, role: &str, score: &Value| json!({ "arm": arm, "task": task, "role": role, "score": score });
        let arms = vec![json!({ "arm": 0, "task": "", "mode": "" }), json!({ "arm": 1, "task": "d1", "mode": "both" })];
        let (held, clean) = (judged_score(&["overstated", "overstated"], 3, 0, "passed"), judged_score(&[], 3, 0, "passed"));
        let dev = vec![row(0, "d1", "development", &held), row(1, "d1", "development", &clean)];
        let r = quality_results(&[("d1".into(), "development")], &arms, &dev).unwrap();
        assert!(r["1"]["clears"] == false && r["1"]["why"].as_str().unwrap().contains("repair alone is never evidence"), "{r}");
        let tasks = [("d1".to_string(), "development"), ("h1".to_string(), "heldOut")];
        let with = |base: &Value, arm: &Value| -> Vec<Value> { dev.iter().cloned().chain([row(0, "h1", "heldOut", base), row(1, "h1", "heldOut", arm)]).collect() };
        assert_eq!(quality_results(&tasks, &arms, &with(&held, &clean)).unwrap()["1"]["clears"], true);
        let r = quality_results(&tasks, &arms, &with(&clean, &held)).unwrap();
        assert!(r["1"]["clears"] == false && r["1"]["parts"][1]["rule"]["clears"] == false, "worse on held out: {r}");
        assert!(quality_results(&[("d1".into(), "development")], &arms, &[row(0, "d1", "development", &json!({ "checks": [] }))]).is_none());
    }

    /// R3.3: a judged task's rollouts give the claim judge its own share of the limit, at its
    /// objective's mean call cost, with one call's worst case as headroom; a request with none has no
    /// judge share.
    #[test]
    fn a_judged_task_gives_the_claim_judge_its_own_share_of_the_limit() {
        let close = |x: f64, y: f64| (x - y).abs() < 1e-9;
        let a = crate::harness2_model::Assumptions::default();
        let mut r = taskbench_request(&[("as_1", "tk_1", "development", 0.1), ("as_3", "tk_3", "heldOut", 0.1), ("as_4", "tk_4", "regression", 0.0)]);
        let plain = estimate_of(&a, &r);
        assert!(plain["shares"]["verifier"].is_null() && plain["counts"]["judgeCalls"].is_null(), "{plain}");
        for t in ["as_1", "as_3"] {
            r.frozen.as_mut().unwrap()["tasks"][t]["judge"] = json!({ "calls": 4, "perCallUsd": 0.5, "meanCallUsd": 0.02 });
        }
        let e = estimate_of(&a, &r);
        // One mode, k 1, one repeat, 2 arms: the development task's reproduction, 4 sweep and 2
        // evaluation rollouts; the held-out task's 2.
        assert_eq!(e["counts"]["judgedRollouts"].as_u64(), Some(1 + 4 + 2 + 2), "{e}");
        assert_eq!(e["counts"]["judgeCalls"].as_u64(), Some(9 * 8), "each up to twice its turn's 4 calls: {e}");
        assert!(close(e["byRole"]["verifier"].as_f64().unwrap(), 72.0 * 0.02 * a.retry_factor), "{e}");
        let shares: f64 = ["executor", "improver", "verifier", "evaluation"].iter().map(|k| e["shares"][k].as_f64().unwrap()).sum();
        assert!(close(shares, r.limits.usd) && e["shares"]["verifier"].as_f64().unwrap() > 0.0, "the shares are the limit: {e}");
        assert!(close(e["expectedUsd"].as_f64().unwrap(), plain["expectedUsd"].as_f64().unwrap() + 72.0 * 0.02 * a.retry_factor), "{e}");
    }

    /// What the improver reads of a judged rollout is MROS's words: its held claims with MROS's
    /// categories, never the judge's.
    #[test]
    fn the_improver_reads_a_judged_criterion_in_mros_words() {
        let mut score = judged_score(&["overstated"], 2, 1, "passed");
        score["measure"] = json!("criteria");
        score["checks"][1]["says"] = json!(JUDGED_SAYS);
        score["checks"][1]["detail"] = json!("it wrote 4 findings and paper-claims for the judge, 2 supported, and its judge held 1: “A bonus helps everywhere” (overstated); 1 claim failed MROS's own evidence check");
        let t = evaluation_text(&score);
        assert!(t.contains("- The judged criterion, failed: it expects that no claim the rollout writes is held") && t.contains("“A bonus helps everywhere” (overstated)"), "{t}");
    }
}

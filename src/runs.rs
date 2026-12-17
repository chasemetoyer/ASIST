//! Local experiment runs.
//!
//! A run is the leader of its own process group, and its stdout and stderr are
//! appended straight to `runs/<id>/output.log`, not piped through MROS. A small shell
//! wrapper writes the exit code to `runs/<id>/exit-code`. So a run keeps running and
//! keeps its output if MROS quits or crashes. On the next start MROS adopts runs that
//! are still alive, and finishes the ones that ended while it was down from their
//! exit-code file.
//!
//! What ran is fixed in `runs/<id>/manifest.json` before the run starts. How it ended
//! is written once to `runs/<id>/result.json` and to the store; neither is ever rewritten.
//!
//! Jobs report metrics by printing `METRIC name=value [name=value ...]` lines.
//!
//! An experiment an agent made (`crate::agent_experiments`) runs differently, whoever starts
//! it: from a copy of its branch's last commit, inside MROS's sandbox, with no network, no
//! secret and an environment of its own (`start_agent`, and the sandboxed half of `execute`).
use crate::paths;
use crate::procs;
use crate::server::Shared;
use crate::store::{now_ms, Experiment, Run};
use anyhow::{bail, Context, Result};
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;
use tokio::sync::{Notify, Semaphore};

/// Concurrent local runs started by this process; more wait in `queued`.
pub const MAX_CONCURRENT: usize = 2;
/// How long a cancelled run gets between SIGTERM and SIGKILL.
const CANCEL_GRACE: Duration = Duration::from_secs(5);
/// A Colima job cleans up containers over the VM's socket, which can take longer.
const COLIMA_GRACE: Duration = Duration::from_secs(30);

fn grace(run: &Run) -> Duration {
    if run.backend == "colima" { COLIMA_GRACE } else { CANCEL_GRACE }
}

/// Containers and networks a Colima job left behind, if it was killed before its own
/// cleanup ran. Everything a job starts carries its run id as a label.
async fn remove_colima_leftovers(run_id: &str) {
    let label = format!("label=mros.run={run_id}");
    for (list, remove) in [(vec!["ps", "-aq", "--filter"], vec!["rm", "-f", "-v"]), (vec!["network", "ls", "-q", "--filter"], vec!["network", "rm"])] {
        let Ok(out) = tokio::process::Command::new("docker").args(["--context", "colima"]).args(&list).arg(&label).output().await else { continue };
        let ids: Vec<String> = String::from_utf8_lossy(&out.stdout).split_whitespace().map(str::to_owned).collect();
        if !ids.is_empty() {
            let _ = tokio::process::Command::new("docker").args(["--context", "colima"]).args(&remove).args(&ids).output().await;
        }
    }
}
const MAX_PARSED_LOG: u64 = 64 * 1024 * 1024;

fn slots() -> &'static Semaphore {
    static SLOTS: OnceLock<Semaphore> = OnceLock::new();
    SLOTS.get_or_init(|| Semaphore::new(MAX_CONCURRENT))
}

/// Variables a run gets only from this process's memory, such as its gateway grant
/// tokens. Like the grants themselves, they do not survive an MROS restart.
fn run_env() -> &'static Mutex<HashMap<String, Vec<(String, String)>>> {
    static RUN_ENV: OnceLock<Mutex<HashMap<String, Vec<(String, String)>>>> = OnceLock::new();
    RUN_ENV.get_or_init(Default::default)
}

/// Called with the new run's id and directory before it is queued; returns variables
/// held in memory for it and fields added to its manifest.
pub type Prepare = Box<dyn FnOnce(&str, &Path) -> Result<(Vec<(String, String)>, Value)> + Send>;

/// Cancellation signals for runs this process is supervising.
fn handles() -> &'static Mutex<HashMap<String, Arc<Notify>>> {
    static HANDLES: OnceLock<Mutex<HashMap<String, Arc<Notify>>>> = OnceLock::new();
    HANDLES.get_or_init(Default::default)
}

fn register(run_id: &str) -> Arc<Notify> {
    let notify = Arc::new(Notify::new());
    handles().lock().unwrap().insert(run_id.to_string(), notify.clone());
    notify
}

fn unregister(run_id: &str) {
    handles().lock().unwrap().remove(run_id);
}

fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

fn sha256_file(path: &Path) -> Option<String> {
    let mut file = std::fs::File::open(path).ok()?;
    let mut hasher = Sha256::new();
    std::io::copy(&mut file, &mut hasher).ok()?;
    Some(hasher.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// Writes a file that must never be replaced; an existing file is an error.
fn write_once(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut file = std::fs::OpenOptions::new().write(true).create_new(true).open(path)?;
    file.write_all(bytes)?;
    file.sync_all()
}

fn append_line(path: &Path, line: &str) {
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(f, "{line}");
    }
}

fn iso_now() -> String {
    let out = std::process::Command::new("/bin/date").args(["-u", "+%Y-%m-%dT%H:%M:%SZ"]).output();
    out.ok().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default()
}

async fn output(dir: &Path, program: &str, args: &[&str]) -> Option<String> {
    let out = tokio::process::Command::new(program).args(args).current_dir(dir).output().await.ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).trim_end().to_string())
}

/// Records exactly what will run: the source state (including uncommitted changes as
/// a patch and untracked files by hash), the command, config, seed and environment.
async fn build_manifest(state: &Shared, experiment: &Experiment, run_id: &str, dir: &Path, run_dir: &Path) -> Value {
    let head = output(dir, "git", &["rev-parse", "HEAD"]).await;
    let branch = output(dir, "git", &["rev-parse", "--abbrev-ref", "HEAD"]).await;
    let status = output(dir, "git", &["status", "--porcelain=v1", "--untracked-files=all"]).await.unwrap_or_default();
    let status_lines: Vec<&str> = status.lines().take(500).collect();
    let tracked_changes = status_lines.iter().any(|l| !l.starts_with("??"));

    let mut patch = Value::Null;
    if head.is_some() && tracked_changes {
        let diff = tokio::process::Command::new("git").args(["diff", "HEAD", "--binary"]).current_dir(dir).output().await;
        if let Some(diff) = diff.ok().filter(|d| d.status.success()) {
            let file = run_dir.join("source.patch");
            if write_once(&file, &diff.stdout).is_ok() {
                patch = json!({ "file": "source.patch", "sha256": sha256_hex(&diff.stdout), "bytes": diff.stdout.len() });
            }
        }
    }
    let untracked_list = output(dir, "git", &["ls-files", "--others", "--exclude-standard"]).await.unwrap_or_default();
    let untracked: Vec<Value> = untracked_list
        .lines()
        .take(200)
        .map(|rel| {
            let path = dir.join(rel);
            let bytes = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
            let sha = (bytes <= 1024 * 1024).then(|| sha256_file(&path)).flatten();
            json!({ "path": rel, "bytes": bytes, "sha256": sha })
        })
        .collect();

    let available = state.secrets.names().unwrap_or_default();
    let mut declared = experiment.env_keys.clone();
    declared.sort();
    declared.dedup();
    let injected: Vec<String> = declared.iter().filter(|k| available.contains(k)).cloned().collect();
    let mut tools = Map::new();
    if let Some(v) = output(dir, "git", &["--version"]).await {
        tools.insert("git".into(), json!(v));
    }
    if experiment.command.contains("python") {
        if let Some(v) = output(dir, "python3", &["--version"]).await {
            tools.insert("python3".into(), json!(v));
        }
    }
    let os_version = output(dir, "/usr/bin/sw_vers", &["-productVersion"]).await;

    json!({
        "schema": 1,
        "runId": run_id,
        "createdAt": now_ms(),
        "experiment": { "id": experiment.id, "slug": experiment.slug, "title": experiment.title,
                        "parentId": experiment.parent_id, "hypothesis": experiment.hypothesis },
        "command": experiment.command,
        "config": experiment.config,
        "seed": experiment.seed,
        "backend": experiment.backend,
        "cwd": dir,
        "source": {
            "head": head, "branch": branch,
            "dirty": !status_lines.is_empty(),
            "status": status_lines,
            "patch": patch,
            "untracked": untracked,
        },
        "environment": {
            // Names only: values are secrets and never leave the secret store.
            "declaredKeys": declared,
            "injectedKeys": injected,
            "secretStore": state.secrets.kind(),
            "mrosVersion": env!("CARGO_PKG_VERSION"),
            "os": std::env::consts::OS, "osVersion": os_version, "arch": std::env::consts::ARCH,
            "tools": tools,
        },
    })
}

pub async fn start(state: Shared, experiment: Experiment) -> Result<Run> {
    start_with(state, experiment, None).await
}

/// Backends that execute today. Others (SSH, HF Jobs, RunPod) are listed on the
/// Compute page but refuse to run rather than silently running on this Mac.
pub(crate) const EXECUTABLE: [&str; 3] = ["local", "colima", "modal"];

pub async fn start_with(state: Shared, experiment: Experiment, approval_id: Option<&str>) -> Result<Run> {
    start_inner(state, experiment, approval_id, None).await
}

/// A run whose job needs per-run secrets (gateway tokens) issued for its id.
pub async fn start_prepared(state: Shared, experiment: Experiment, prepare: Prepare) -> Result<Run> {
    start_inner(state, experiment, None, Some(prepare)).await
}

async fn start_inner(state: Shared, experiment: Experiment, approval_id: Option<&str>, prepare: Option<Prepare>) -> Result<Run> {
    // An experiment an agent made runs only in MROS's sandbox, from its ticket's workspace,
    // whoever asks (S3.4). One whose record no longer verifies runs nowhere.
    if let Some(origin) = crate::agent_experiments::origin_of(&state, &experiment)? {
        return start_agent(state, experiment, origin, prepare).await;
    }
    if !EXECUTABLE.contains(&experiment.backend.as_str()) {
        bail!("the {} backend cannot run experiments yet", experiment.backend);
    }
    if experiment.backend == "modal" && approval_id.is_none() {
        bail!("Modal runs cost money: request an approval for this run and start it with its approvalId");
    }
    let project = state.store.get_project(&experiment.project_id)?.context("project not found")?;
    if !experiment.env_keys.is_empty()
        && !crate::integrity::verify(&state.secrets, &crate::integrity::env_keys_payload(&experiment.id, &experiment.env_keys), experiment.env_keys_sig.as_deref())
    {
        bail!("this experiment's variable list was changed outside MROS; set it again in the MROS window");
    }
    let available = state.secrets.names().context("the secret store is unavailable")?;
    let missing: Vec<&str> = experiment.env_keys.iter().filter(|k| !available.contains(k)).map(String::as_str).collect();
    if !missing.is_empty() {
        bail!("this experiment declares {}; set it in Environment first", missing.join(", "));
    }
    let dir = PathBuf::from(&project.path);
    if !dir.is_dir() {
        bail!("project directory {} is missing", dir.display());
    }
    let run_id = crate::store::new_id("run");
    let run_dir = paths::run_dir(&run_id);
    std::fs::create_dir_all(&run_dir)?;
    let mut manifest = build_manifest(&state, &experiment, &run_id, &dir, &run_dir).await;
    // A Modal run executes MROS's launcher, which runs the experiment's command remotely.
    let mut command = experiment.command.clone();
    if experiment.backend == "modal" {
        let (launcher, modal) = crate::modal::prepare_run(&state, &experiment, approval_id.unwrap_or_default(), &run_dir, &dir)?;
        command = launcher;
        manifest["limits"] = json!({ "wallClockSeconds": modal["wallClockLimitSeconds"] });
        manifest["modal"] = modal;
    }
    if let Some(prepare) = prepare {
        let (env, extra) = prepare(&run_id, &run_dir)?;
        if let (Some(m), Some(extra)) = (manifest.as_object_mut(), extra.as_object()) {
            for (k, v) in extra {
                m.insert(k.clone(), v.clone());
            }
        }
        // Names only: a restart needs to know the run had secrets of its own, never their values.
        manifest["runSecrets"] = json!(env.iter().map(|(k, _)| k.as_str()).collect::<Vec<_>>());
        run_env().lock().unwrap().insert(run_id.clone(), env);
    }
    let log_path = run_dir.join("output.log");
    let queued = (|| -> Result<Run> {
        write_once(&run_dir.join("manifest.json"), serde_json::to_string_pretty(&manifest)?.as_bytes())?;
        state.store.insert_run(
            &run_id,
            &experiment.id,
            &experiment.backend,
            &command,
            manifest["source"]["head"].as_str(),
            &log_path.to_string_lossy(),
            &run_dir.to_string_lossy(),
            &manifest,
        )
    })();
    let run = match queued {
        Ok(run) => run,
        Err(e) => {
            // Tokens issued for a run that never existed must not stay usable.
            run_env().lock().unwrap().remove(&run_id);
            crate::gateway::revoke_for_run(&state, &run_id);
            return Err(e);
        }
    };
    state.emit("run", &run);
    emit_experiment(&state, &experiment.id);
    spawn_queued(state, run.clone());
    Ok(run)
}

/// R3.4: a sweep you approved, as one run on Modal: MROS's launcher runs its shards in Sandboxes
/// (`sweep::start` prepared its folder, command and manifest). Queued as any run, so a restart
/// adopts it as one, its wall clock kept, and it counts as one run.
pub(crate) fn start_sweep(state: &Shared, experiment: &Experiment, run_id: &str, run_dir: &Path, command: &str, commit: &str, manifest: &Value) -> Result<Run> {
    let log_path = run_dir.join("output.log");
    write_once(&run_dir.join("manifest.json"), serde_json::to_string_pretty(manifest)?.as_bytes())?;
    let run = state.store.insert_run(run_id, &experiment.id, "modal", command, Some(commit), &log_path.to_string_lossy(), &run_dir.to_string_lossy(), manifest)?;
    state.emit("run", &run);
    emit_experiment(state, &experiment.id);
    spawn_queued(state.clone(), run.clone());
    Ok(run)
}

/// A run MROS drives itself, in this process (R1.4's TaskBench: its sweep's rollouts come to
/// MROS through a broker, and MROS evaluates them). Its row is written running from the start,
/// with no process of its own, so a restart finds nothing to adopt and ends it as interrupted
/// (`recover`). `manifest` is given the run's id and folder; a cancel reaches the driver
/// through the handle returned, and `finish_driven` ends it, once.
pub(crate) fn start_driven(state: &Shared, experiment: &Experiment, command: &str, manifest: impl FnOnce(&str, &Path) -> Result<Value>) -> Result<(Run, Arc<Notify>)> {
    let run_id = crate::store::new_id("run");
    let run_dir = paths::run_dir(&run_id);
    std::fs::create_dir_all(&run_dir)?;
    let made = (|| -> Result<Run> {
        let manifest = manifest(&run_id, &run_dir)?;
        let log_path = run_dir.join("output.log");
        write_once(&run_dir.join("manifest.json"), serde_json::to_string_pretty(&manifest)?.as_bytes())?;
        state.store.insert_run(&run_id, &experiment.id, &experiment.backend, command, None, &log_path.to_string_lossy(), &run_dir.to_string_lossy(), &manifest)?;
        // No process of its own: a pid with no start signature is no process (`procs::is_same_process`).
        state.store.mark_run_started(&run_id, 0, None)?;
        append_line(&log_path, &format!("# MROS run {run_id}, driven by MROS itself\n# started: {}", iso_now()));
        state.store.get_run(&run_id)?.context("the run vanished")
    })();
    let run = match made {
        Ok(run) => run,
        Err(e) => {
            crate::gateway::revoke_for_run(state, &run_id);
            return Err(e);
        }
    };
    let notify = register(&run_id);
    state.emit("run", &run);
    emit_experiment(state, &experiment.id);
    Ok((run, notify))
}

/// Ends a run `start_driven` started, exactly once, with a run's final bookkeeping.
pub(crate) async fn finish_driven(state: &Shared, run_id: &str, status: &str, failure: Option<&str>) {
    if let Ok(Some(run)) = state.store.get_run(run_id) {
        finish(state, &run, status, None, failure).await;
    }
    unregister(run_id);
}

/// A run of an experiment an agent made: a copy of its branch's last commit, run in MROS's
/// sandbox without network or secrets, for at most its mandate's time per run.
async fn start_agent(state: Shared, experiment: Experiment, origin: Value, prepare: Option<Prepare>) -> Result<Run> {
    if experiment.backend != "local" {
        bail!("an experiment an agent made runs only on this Mac, in MROS's sandbox; this one says {}", experiment.backend);
    }
    if !experiment.env_keys.is_empty() {
        bail!("an experiment an agent made gets no secrets: remove its variables first");
    }
    if !crate::sandbox::available() {
        bail!("an experiment an agent made runs only inside MROS's macOS sandbox, and sandbox-exec is not available here");
    }
    let ticket = origin["ticket"].as_str().context("its origin names no ticket")?.to_string();
    let run_id = crate::store::new_id("run");
    let run_dir = paths::run_dir(&run_id);
    std::fs::create_dir_all(&run_dir)?;
    let places = crate::agent_experiments::places(&ticket, &run_id);
    let discard = || {
        let _ = std::fs::remove_dir_all(&places.root);
        let _ = std::fs::remove_dir_all(&run_dir);
    };
    let source = match crate::agent_experiments::copy_source(&origin, &places).await {
        Ok(s) => s,
        Err(e) => {
            discard();
            return Err(e);
        }
    };
    let os_version = output(&run_dir, "/usr/bin/sw_vers", &["-productVersion"]).await;
    let mut manifest = json!({
        "schema": 1,
        "runId": run_id,
        "createdAt": now_ms(),
        "experiment": { "id": experiment.id, "slug": experiment.slug, "title": experiment.title,
                        "parentId": experiment.parent_id, "hypothesis": experiment.hypothesis },
        "command": experiment.command,
        "config": experiment.config,
        "seed": experiment.seed,
        "backend": "local",
        "cwd": places.src,
        "source": source,
        "origin": { "by": "agent", "ticket": ticket, "branch": origin["branch"], "workspace": origin["workspace"] },
        "sandbox": { "src": places.src, "artifacts": places.artifacts, "network": "none", "secrets": "none", "profile": "profile.sb" },
        "limits": { "wallClockSeconds": crate::engine::agent::run_seconds(&state, &ticket) },
        "environment": {
            "declaredKeys": [], "injectedKeys": [],
            "mrosVersion": env!("CARGO_PKG_VERSION"),
            "os": std::env::consts::OS, "osVersion": os_version, "arch": std::env::consts::ARCH,
        },
    });
    if let Some(prepare) = prepare {
        let (env, extra) = match prepare(&run_id, &run_dir) {
            Ok(p) => p,
            Err(e) => {
                discard();
                return Err(e);
            }
        };
        if !env.is_empty() {
            discard();
            bail!("a run of an experiment an agent made gets no secrets");
        }
        if let (Some(m), Some(extra)) = (manifest.as_object_mut(), extra.as_object()) {
            for (k, v) in extra {
                m.insert(k.clone(), v.clone());
            }
        }
    }
    // A run its ticket started ends by its mandate's expiry (S3.6); one you start yourself
    // runs its full time.
    if let Some(left) = manifest["engine"]["ticketId"].as_str().and_then(|t| crate::engine::agent::seconds_left(&state, t)) {
        if left <= 0 {
            discard();
            bail!("its mandate expired");
        }
        let own = manifest["limits"]["wallClockSeconds"].as_u64().unwrap_or(u64::MAX);
        if (left as u64) < own {
            manifest["limits"] = json!({ "wallClockSeconds": left, "byExpiry": true });
        }
    }
    let log_path = run_dir.join("output.log");
    let queued = (|| -> Result<Run> {
        write_once(&run_dir.join("manifest.json"), serde_json::to_string_pretty(&manifest)?.as_bytes())?;
        state.store.insert_run(&run_id, &experiment.id, "local", &experiment.command, manifest["source"]["head"].as_str(), &log_path.to_string_lossy(), &run_dir.to_string_lossy(), &manifest)
    })();
    let run = match queued {
        Ok(run) => run,
        Err(e) => {
            discard();
            return Err(e);
        }
    };
    state.emit("run", &run);
    emit_experiment(&state, &experiment.id);
    spawn_queued(state, run.clone());
    Ok(run)
}

fn emit_experiment(state: &Shared, experiment_id: &str) {
    if let Ok(Some(e)) = state.store.get_experiment(experiment_id) {
        state.emit("experiment", &e);
    }
}

/// Waits for a slot, then runs. A cancel while queued ends the run without starting it.
fn spawn_queued(state: Shared, run: Run) {
    let notify = register(&run.id);
    tokio::spawn(async move {
        let permit = tokio::select! {
            permit = slots().acquire() => permit.ok(),
            _ = notify.notified() => None,
        };
        let cancelled = state.store.get_run(&run.id).ok().flatten().map(|r| r.cancel_requested).unwrap_or(false);
        if permit.is_none() || cancelled {
            finish(&state, &run, "cancelled", None, Some("cancelled before it started")).await;
        } else {
            execute(&state, &run, notify).await;
        }
        drop(permit);
        unregister(&run.id);
    });
}

fn redaction_secrets(state: &Shared) -> Vec<(String, String)> {
    state.redaction()
}

/// Whether the run was started with secrets of its own (gateway tokens), which live only
/// in the MROS process that issued them. Runs queued before `runSecrets` was recorded are
/// recognized by the kinds that always had them.
fn has_run_secrets(manifest: &Value) -> bool {
    manifest["runSecrets"].as_array().is_some_and(|names| !names.is_empty()) || ["measurement", "refinement", "canary"].iter().any(|k| manifest.get(k).is_some())
}

/// When an adopted run must stop: its start plus the wall-clock limit its manifest fixed.
fn deadline_ms(run: &Run) -> Option<i64> {
    let limit = run.manifest["limits"]["wallClockSeconds"].as_u64()?;
    Some(run.started_at.saturating_add(i64::try_from(limit).ok()?.saturating_mul(1000)))
}

/// The values of the variables the manifest fixed at launch, and nothing else.
fn declared_values(state: &Shared, manifest: &Value) -> Result<Vec<(String, String)>> {
    let names: Vec<String> = manifest["environment"]["injectedKeys"]
        .as_array()
        .map(|a| a.iter().filter_map(|v| v.as_str().map(str::to_owned)).collect())
        .unwrap_or_default();
    let stored = state.secrets.all().context("the secret store is unavailable")?;
    names
        .into_iter()
        .map(|k| match stored.get(&k) {
            Some(v) => Ok((k, v.clone())),
            None => Err(anyhow::anyhow!("{k} was removed from Environment after the run was queued")),
        })
        .collect()
}

async fn execute(state: &Shared, run: &Run, notify: Arc<Notify>) {
    let log_path = PathBuf::from(&run.log_path);
    let run_dir = PathBuf::from(run.run_dir.clone().unwrap_or_default());
    let manifest = &run.manifest;
    let dir = PathBuf::from(manifest["cwd"].as_str().unwrap_or("."));
    let header = format!(
        "# MROS run {}\n# experiment {} ({})\n# command: {}\n# source: {}{}\n# seed: {}\n# config: {}\n# started: {}\n",
        run.id,
        manifest["experiment"]["slug"].as_str().unwrap_or(""),
        run.experiment_id,
        run.command,
        manifest["source"]["head"].as_str().unwrap_or("no commit"),
        if manifest["source"]["dirty"].as_bool() == Some(true) { " (with uncommitted changes, see source.patch)" } else { "" },
        manifest["seed"],
        manifest["config"],
        iso_now(),
    );
    let log = match std::fs::OpenOptions::new().create(true).append(true).open(&log_path) {
        Ok(mut f) => {
            let _ = f.write_all(header.as_bytes());
            f
        }
        Err(e) => return finish(state, run, "failed", None, Some(&format!("cannot open log: {e}"))).await,
    };
    let (Ok(out), Ok(err)) = (log.try_clone(), log.try_clone()) else {
        return finish(state, run, "failed", None, Some("cannot share the log with the job")).await;
    };
    let exit_file = run_dir.join("exit-code");
    let mut cmd = tokio::process::Command::new("/bin/sh");
    if manifest["sandbox"].is_object() {
        // An experiment an agent made: inside MROS's sandbox, without network, with an
        // environment of its own and none of MROS's.
        let src = PathBuf::from(manifest["sandbox"]["src"].as_str().unwrap_or_default());
        let artifacts = PathBuf::from(manifest["sandbox"]["artifacts"].as_str().unwrap_or_default());
        let sandboxed = (|| -> Result<(String, Vec<String>, Vec<(String, String)>)> {
            let confined = crate::engine::supervise::confinement(&run.id)?;
            let profile = crate::agent_experiments::profile(&run.id, &confined, &src, &artifacts, Path::new(&run.log_path))?;
            let path = run_dir.join("profile.sb");
            std::fs::write(&path, profile.render()?)?;
            let (program, args) = crate::sandbox::wrap(&path, "/bin/sh", &["-c".to_string(), run.command.clone()]);
            Ok((program, args, confined.env_offline()))
        })();
        let (program, args, env) = match sandboxed {
            Ok(s) => s,
            Err(e) => return finish(state, run, "failed", None, Some(&format!("its sandbox could not be set up: {e:#}"))).await,
        };
        // The outer shell, outside the sandbox, outlives an MROS crash and records how the job ended.
        cmd.arg("-c")
            .arg(r#"exit_file=$1; shift; "$@"; code=$?; printf '%s' "$code" > "$exit_file"; exit "$code""#)
            .arg("mros-run")
            .arg(&exit_file)
            .arg(&program)
            .args(&args)
            .env_clear()
            .envs(env)
            .env("MROS_ARTIFACTS_DIR", &artifacts);
    } else {
        // The outer shell outlives an MROS crash and records how the job ended.
        cmd.arg("-c").arg(r#"/bin/sh -c "$1"; code=$?; printf '%s' "$code" > "$2"; exit "$code""#).arg("mros-run").arg(&run.command).arg(&exit_file);
        match declared_values(state, manifest) {
            Ok(vars) => {
                cmd.envs(vars);
            }
            Err(e) => return finish(state, run, "failed", None, Some(&format!("{e:#}"))).await,
        }
        let in_memory = run_env().lock().unwrap().remove(&run.id);
        match in_memory {
            Some(vars) => {
                cmd.envs(vars);
            }
            // Its grants ended with the MROS process that issued them.
            None if has_run_secrets(manifest) => {
                return finish(state, run, "failed", None, Some("its gateway tokens ended when MROS restarted; start it again")).await;
            }
            None => {}
        }
        if run.backend == "modal" {
            match crate::modal::client_env(state) {
                Ok(vars) => {
                    cmd.envs(vars);
                }
                Err(e) => return finish(state, run, "failed", None, Some(&format!("{e:#}"))).await,
            }
        }
        cmd.env("MROS_RUN_DIR", &run_dir);
        // Code of its own that logs to trackio logs where MROS's dashboard reads (S3.5), not
        // to a Space or server an inherited variable names.
        for (k, _) in std::env::vars().filter(|(k, _)| k.starts_with("TRACKIO_")) {
            cmd.env_remove(k);
        }
        if let Ok(Some(experiment)) = state.store.get_experiment(&run.experiment_id) {
            cmd.env("MROS_ARTIFACTS_DIR", paths::artifacts_dir(&experiment.project_id).join(&experiment.slug));
            if let Ok(Some(project)) = state.store.get_project(&experiment.project_id) {
                cmd.envs(crate::trackio::run_env(&project.name));
            }
        }
    }
    cmd.current_dir(&dir)
        .process_group(0)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::from(out))
        .stderr(std::process::Stdio::from(err))
        .env("MROS_RUN_ID", &run.id)
        .env("MROS_EXPERIMENT", manifest["experiment"]["slug"].as_str().unwrap_or(""))
        .env("MROS_CONFIG", manifest["config"].to_string())
        .env("PYTHONUNBUFFERED", "1");
    if let Some(seed) = manifest["seed"].as_i64() {
        cmd.env("MROS_SEED", seed.to_string());
    }
    let mut child = match cmd.spawn() {
        Ok(child) => child,
        Err(e) => return finish(state, run, "failed", None, Some(&format!("could not start: {e}"))).await,
    };
    let pid = child.id().map(i64::from).unwrap_or_default();
    let signature = procs::start_signature(pid);
    if !state.store.mark_run_started(&run.id, pid, signature.as_deref()).unwrap_or(false) {
        // Cancelled between leaving the queue and spawning.
        procs::stop_group(pid, grace(run)).await;
        let _ = child.wait().await;
        return finish(state, run, "cancelled", None, Some("cancelled before it started")).await;
    }
    if let Ok(Some(started)) = state.store.get_run(&run.id) {
        state.emit("run", &started);
        emit_experiment(state, &run.experiment_id);
    }
    let tail = tokio::spawn(tail_log(state.clone(), run.id.clone(), log_path.clone(), header.len() as u64));
    let mut cancelled = false;
    let mut out_of_time = false;
    // Runs that cost money also stop at a wall-clock limit of MROS's own.
    let limit = manifest["limits"]["wallClockSeconds"].as_u64().map(Duration::from_secs);
    let deadline = async move {
        match limit {
            Some(limit) => tokio::time::sleep(limit).await,
            None => std::future::pending().await,
        }
    };
    let status = tokio::select! {
        status = child.wait() => status,
        _ = notify.notified() => {
            cancelled = true;
            procs::stop_group(pid, grace(run)).await;
            child.wait().await
        }
        _ = deadline => {
            out_of_time = true;
            procs::stop_group(pid, grace(run)).await;
            child.wait().await
        }
    };
    tail.abort();
    // Background processes the job left in its group do not outlive it.
    if procs::group_alive(pid) {
        procs::stop_group(pid, Duration::from_secs(2)).await;
    }
    let (outcome, code, failure) = match status {
        _ if cancelled => ("cancelled", None, Some("cancelled by the user".to_string())),
        _ if out_of_time => ("failed", None, Some(WALL_CLOCK.to_string())),
        Ok(s) if s.success() => ("done", Some(0), None),
        Ok(s) => match s.code() {
            Some(code) => ("failed", Some(i64::from(code)), Some(format!("exited with status {code}"))),
            None => {
                use std::os::unix::process::ExitStatusExt;
                ("failed", None, Some(format!("terminated by signal {}", s.signal().unwrap_or_default())))
            }
        },
        Err(e) => ("failed", None, Some(format!("lost the job: {e}"))),
    };
    finish(state, run, outcome, code, failure.as_deref()).await;
}

/// What MROS records when it stops a run at its wall-clock limit.
pub(crate) const WALL_CLOCK: &str = "stopped at its wall-clock limit";

/// How a failed run ended, from MROS's own record of it (R1.2's diagnosis reads this, never
/// the run's log): `exited`, its code exited with an error status; `signal`, a signal ended
/// it; `wall-clock`, MROS stopped it at its limit; `setup`, MROS couldn't start or keep it.
pub(crate) fn failure_kind(run: &Run) -> &'static str {
    match (run.exit_code, run.failure.as_deref()) {
        (Some(code), _) if code != 0 => "exited",
        (_, Some(WALL_CLOCK)) => "wall-clock",
        (_, Some(f)) if f.starts_with("terminated by signal") => "signal",
        _ => "setup",
    }
}

/// Streams new complete lines of the log to the page, redacted.
async fn tail_log(state: Shared, run_id: String, path: PathBuf, mut offset: u64) {
    let secrets = redaction_secrets(&state);
    loop {
        tokio::time::sleep(Duration::from_millis(300)).await;
        let (text, next) = read_log(&path, offset, &secrets).await;
        offset = next;
        for line in text.lines() {
            state.emit("run-log", json!({ "runId": run_id, "line": line }));
        }
    }
}

/// Final bookkeeping, exactly once: footer, metrics, log hash, `result.json`, store row.
async fn finish(state: &Shared, run: &Run, status: &str, exit_code: Option<i64>, failure: Option<&str>) {
    let log_path = PathBuf::from(&run.log_path);
    let footer = match exit_code {
        Some(code) => format!("# MROS: run {status} (exit {code}) at {}", iso_now()),
        None => format!("# MROS: run {status}{} at {}", failure.map(|f| format!(": {f}")).unwrap_or_default(), iso_now()),
    };
    append_line(&log_path, &footer);
    let metrics = parse_metrics_file(&log_path);
    let log_sha = sha256_file(&log_path);
    if let Some(dir) = &run.run_dir {
        let result = json!({
            "runId": run.id, "status": status, "exitCode": exit_code, "failure": failure,
            "metrics": metrics, "log": { "file": "output.log", "sha256": log_sha }, "finishedAt": now_ms(),
        });
        // A second writer (a racing cancel, an adopting restart) loses; the first result stands.
        let _ = write_once(&Path::new(dir).join("result.json"), serde_json::to_string_pretty(&result).unwrap_or_default().as_bytes());
    }
    if let Ok(Some(done)) = state.store.finish_run(&run.id, status, exit_code, &metrics, failure, log_sha.as_deref()) {
        state.emit("run", &done);
        // Its experiment's prediction (R1.2), judged once: on this, its first finish.
        crate::agent_experiments::judge_prediction(state, &done);
    }
    // A finished run's gateway tokens stop working.
    crate::gateway::revoke_for_run(state, &run.id);
    // A sandboxed run's private temp folder and home go with it.
    if run.manifest["sandbox"].is_object() {
        crate::engine::supervise::release_confinement(&run.id);
    }
    if run.backend == "colima" {
        remove_colima_leftovers(&run.id).await;
    }
    // An improvement run's own record, by its benchmark: JobBench's job script's, or TaskBench's.
    match run.manifest["refinement"]["benchmark"].as_str() {
        Some("taskbench") => crate::taskbench::after_run(state, &run.id),
        _ if run.manifest.get("refinement").is_some() => crate::refine::after_run(state, &run.id),
        _ => {}
    }
    // R3.4: a sweep's results, from its shards' logs, before its ticket wakes.
    if run.manifest["sweep"].is_object() {
        if let Err(e) = crate::sweep::after_run(state, run) {
            append_line(&log_path, &format!("# MROS: the sweep's results couldn't be recorded: {e:#}"));
        }
        // R3.7: a sweep its objective's plan asked for (no ticket's): the plan takes its step.
        if run.manifest["sweep"]["ticketId"].is_null() {
            if let Some(root) = run.manifest["sweep"]["rootId"].as_str() {
                if let Err(e) = crate::engine::research_plan::step(state, root) {
                    eprintln!("mros: engine: research plan of {root}: {e:#}");
                }
            }
        }
    }
    // Its metrics, mirrored into trackio's local store when trackio is installed (S3.5).
    crate::trackio::mirror_soon(state, run);
    // A ticket waiting for this run continues (see `engine`).
    crate::engine::run_finished(state, &run.id, status);
    emit_experiment(state, &run.experiment_id);
}

/// Cancels a queued or running run. Returns the run as it stands; the final status
/// (`cancelled`) is recorded once its process group has stopped.
pub async fn cancel(state: &Shared, run_id: &str) -> Result<Run> {
    let run = state.store.get_run(run_id)?.context("run not found")?;
    if !matches!(run.status.as_str(), "queued" | "running") {
        bail!("run already {}", run.status);
    }
    state.store.request_cancel(run_id)?;
    let handle = handles().lock().unwrap().get(run_id).cloned();
    match handle {
        Some(notify) => notify.notify_one(),
        // Not supervised by this process (should not happen after recovery): stop it directly.
        None => {
            if procs::is_same_process(run.pid, run.pid_start.as_deref()) {
                procs::stop_group(run.pid.unwrap_or_default(), grace(&run)).await;
            }
            finish(state, &run, "cancelled", None, Some("cancelled by the user")).await;
        }
    }
    Ok(state.store.get_run(run_id)?.unwrap_or(run))
}

/// At startup: re-queue queued runs, adopt runs that are still alive, and finish runs
/// that ended while MROS was not running. Returns (requeued, adopted, finished).
pub async fn recover(state: &Shared) -> Result<(usize, usize, usize)> {
    let (mut requeued, mut adopted, mut finished) = (0, 0, 0);
    let active = state.store.list_active_runs()?;
    // Live runs first: each takes a concurrency slot before any queued run can, so a
    // restart never runs more than MAX_CONCURRENT jobs at once.
    for run in active.iter().filter(|r| r.status == "running") {
        // A run MROS drove itself ended with the MROS process that drove it.
        if run.manifest["refinement"]["benchmark"] == "taskbench" {
            finished += 1;
            let (status, why) = if run.cancel_requested { ("cancelled", "cancelled; MROS restarted before it stopped") } else { ("interrupted", "MROS restarted while it ran: a TaskBench run ends with the MROS process that drove it") };
            finish(state, run, status, None, Some(why)).await;
            continue;
        }
        if procs::is_same_process(run.pid, run.pid_start.as_deref()) {
            adopted += 1;
            append_line(Path::new(&run.log_path), &format!("# MROS: supervision resumed after a restart at {}", iso_now()));
            spawn_adopted(state.clone(), run.clone(), slots().try_acquire().ok());
        } else {
            finished += 1;
            finish_from_exit_file(state, run, true).await;
        }
    }
    for run in active.into_iter().filter(|r| r.status == "queued") {
        requeued += 1;
        spawn_queued(state.clone(), run);
    }
    Ok((requeued, adopted, finished))
}

/// Finishes a run from the exit-code file its outer shell leaves: one found ended at MROS's
/// start (`while_down`), or one MROS supervised again after a restart that ended since.
async fn finish_from_exit_file(state: &Shared, run: &Run, while_down: bool) {
    let code = run
        .run_dir
        .as_ref()
        .and_then(|d| std::fs::read_to_string(Path::new(d).join("exit-code")).ok())
        .and_then(|c| c.trim().parse::<i64>().ok());
    let when = if while_down { "while MROS was not running" } else { "under MROS's supervision, resumed after a restart" };
    match code {
        Some(0) => finish(state, run, "done", Some(0), Some(&format!("finished {when}"))).await,
        Some(code) => finish(state, run, "failed", Some(code), Some(&format!("exited with status {code} {when}"))).await,
        None if run.cancel_requested => finish(state, run, "cancelled", None, Some(&format!("cancelled; stopped {when}"))).await,
        None => finish(state, run, "interrupted", None, Some(&format!("the process ended {when} and left no exit status"))).await,
    }
}

/// Supervises a run started by an earlier MROS process: tails its log, honours
/// cancel and the run's wall-clock limit, and finishes it from its exit-code file when
/// the process group is gone. It holds `permit` (when a slot was free) until the run
/// ends; a run already running is supervised even without one, since it cannot be paused.
fn spawn_adopted(state: Shared, run: Run, permit: Option<tokio::sync::SemaphorePermit<'static>>) {
    let notify = register(&run.id);
    tokio::spawn(async move {
        let _permit = permit;
        let pid = run.pid.unwrap_or_default();
        let start = std::fs::metadata(&run.log_path).map(|m| m.len()).unwrap_or(0);
        let tail = tokio::spawn(tail_log(state.clone(), run.id.clone(), PathBuf::from(&run.log_path), start));
        let deadline = deadline_ms(&run);
        let (mut cancelled, mut out_of_time) = (false, false);
        loop {
            if !procs::group_alive(pid) {
                break;
            }
            // A limit that passed while MROS was not running stops the run at once.
            if deadline.is_some_and(|d| now_ms() >= d) {
                out_of_time = true;
                procs::stop_group(pid, grace(&run)).await;
                break;
            }
            tokio::select! {
                _ = tokio::time::sleep(Duration::from_millis(500)) => {}
                _ = notify.notified() => {
                    cancelled = true;
                    procs::stop_group(pid, grace(&run)).await;
                }
            }
        }
        tail.abort();
        if cancelled {
            finish(&state, &run, "cancelled", None, Some("cancelled by the user")).await;
        } else if out_of_time {
            finish(&state, &run, "failed", None, Some(WALL_CLOCK)).await;
        } else {
            finish_from_exit_file(&state, &run, false).await;
        }
        unregister(&run.id);
    });
}

/// Every `METRIC` line of a log: last values plus a capped history per name.
pub fn parse_metrics_file(path: &Path) -> Value {
    let (mut metrics, mut series) = (Map::new(), Map::new());
    if std::fs::metadata(path).map(|m| m.len() <= MAX_PARSED_LOG).unwrap_or(false) {
        if let Ok(text) = std::fs::read_to_string(path) {
            for line in text.lines() {
                parse_metric_line(line, &mut metrics, &mut series);
            }
        }
    }
    let mut out = Value::Object(metrics);
    out["series"] = Value::Object(series);
    out
}

/// `METRIC loss=0.42 step=10` → last values in `metrics`, history in `series` (capped).
/// `step=` is the step of the line's values, not a metric of its own (S3.5).
pub fn parse_metric_line(line: &str, metrics: &mut Map<String, Value>, series: &mut Map<String, Value>) {
    let Some(rest) = line.trim().strip_prefix("METRIC ") else { return };
    for pair in rest.split_whitespace() {
        let Some((k, v)) = pair.split_once('=') else { continue };
        if k == "step" {
            continue;
        }
        let Ok(n) = v.parse::<f64>() else { continue };
        let Some(number) = serde_json::Number::from_f64(n) else { continue };
        metrics.insert(k.to_string(), Value::Number(number.clone()));
        let points = series.entry(k.to_string()).or_insert_with(|| Value::Array(vec![]));
        if let Value::Array(points) = points {
            if points.len() < 2000 {
                points.push(Value::Number(number));
            }
        }
    }
}

/// Every `METRIC` line of a log as a point: its step (its `step=`, else its place among the
/// log's metric lines) and its values. At most 100,000 points; for trackio's mirror.
pub fn metric_points(path: &Path) -> Vec<Value> {
    let mut points = vec![];
    if !std::fs::metadata(path).map(|m| m.len() <= MAX_PARSED_LOG).unwrap_or(false) {
        return points;
    }
    let Ok(text) = std::fs::read_to_string(path) else { return points };
    for line in text.lines() {
        let Some(rest) = line.trim().strip_prefix("METRIC ") else { continue };
        let (mut values, mut step) = (Map::new(), None);
        for pair in rest.split_whitespace() {
            let Some((k, v)) = pair.split_once('=') else { continue };
            if k == "step" {
                step = v.parse::<i64>().ok();
                continue;
            }
            if let Some(n) = v.parse::<f64>().ok().and_then(serde_json::Number::from_f64) {
                values.insert(k.to_string(), Value::Number(n));
            }
        }
        if values.is_empty() {
            continue;
        }
        let step = step.unwrap_or(points.len() as i64);
        points.push(json!({ "step": step, "values": values }));
        if points.len() >= 100_000 {
            break;
        }
    }
    points
}

/// Reads up to 256 KiB of complete lines from `offset`, redacted. Returns the text and
/// the next offset. Only whole lines are returned, so a secret is never split across reads.
pub async fn read_log(path: &Path, offset: u64, secrets: &[(String, String)]) -> (String, u64) {
    use tokio::io::{AsyncReadExt, AsyncSeekExt};
    let Ok(mut file) = tokio::fs::File::open(path).await else { return (String::new(), offset) };
    if file.seek(std::io::SeekFrom::Start(offset)).await.is_err() {
        return (String::new(), offset);
    }
    let mut buf = vec![0u8; 256 * 1024];
    let n = file.read(&mut buf).await.unwrap_or(0);
    let whole = buf[..n].iter().rposition(|&b| b == b'\n').map(|i| i + 1).unwrap_or(0);
    let text = String::from_utf8_lossy(&buf[..whole]);
    (procs::redact(&text, secrets), offset + whole as u64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn metric_lines_record_last_value_and_history() {
        let (mut m, mut s) = (Map::new(), Map::new());
        parse_metric_line("METRIC loss=0.9 step=1", &mut m, &mut s);
        parse_metric_line("not a metric loss=5", &mut m, &mut s);
        parse_metric_line("METRIC loss=0.4 bad=x step=2", &mut m, &mut s);
        assert_eq!(m["loss"], json!(0.4));
        assert_eq!(s["loss"], json!([0.9, 0.4]));
        assert!(!m.contains_key("bad"));
    }

    #[test]
    fn a_metric_lines_step_is_its_step_not_a_metric() {
        let (mut m, mut s) = (Map::new(), Map::new());
        parse_metric_line("METRIC loss=0.5 step=3", &mut m, &mut s);
        assert!(!m.contains_key("step") && !s.contains_key("step"));
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("output.log");
        std::fs::write(&log, "# header\nMETRIC loss=0.5 step=3\nnoise\nMETRIC loss=0.25 acc=0.9\nMETRIC step=7\n").unwrap();
        let points = metric_points(&log);
        assert_eq!(points, vec![json!({ "step": 3, "values": { "loss": 0.5 } }), json!({ "step": 1, "values": { "loss": 0.25, "acc": 0.9 } })], "a line without values is no point");
    }

    #[test]
    fn write_once_refuses_to_replace() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("result.json");
        write_once(&file, b"first").unwrap();
        assert!(write_once(&file, b"second").is_err());
        assert_eq!(std::fs::read(&file).unwrap(), b"first");
    }

    #[tokio::test]
    async fn log_reads_stop_at_the_last_complete_line_and_redact() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("output.log");
        std::fs::write(&file, "token=supersecret-123\npartial line without newline").unwrap();
        let secrets = vec![("TOKEN".to_string(), "supersecret-123".to_string())];
        let (text, next) = read_log(&file, 0, &secrets).await;
        assert_eq!(text, "token=[redacted:TOKEN]\n");
        assert_eq!(next, "token=supersecret-123\n".len() as u64);
    }
}

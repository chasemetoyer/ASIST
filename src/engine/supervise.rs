//! Supervision of assignment processes, the way `runs.rs` supervises runs: a detached shell
//! records the process's id and how it ended, the process group is MROS's handle on it, and
//! a restarted MROS adopts a live process or finishes one that ended while it was down.
//!
//! A runtime runs inside MROS's macOS sandbox (`crate::sandbox`), with its own egress proxy
//! (`crate::egress`), a private temp folder and a private home. Its environment is built
//! from scratch (`base_env`) plus its own variables: it never inherits MROS's, so never its
//! secrets. Its assignment folder (process id, exit code, input, profile) is readable but
//! not writable from the sandbox, so those records stay MROS's.
use super::{db, End};
use crate::egress::{Allow, Egress, Record};
use crate::procs;
use crate::runtimes::{self, Context as RuntimeContext, RuntimeEvent};
use crate::sandbox::{self, Profile};
use crate::server::Shared;
use crate::store::{insert_event, now_ms};
use anyhow::{bail, Context, Result};
use db::{Assignment, Effect, Ticket};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;
use tokio::sync::Notify;

const GRACE: Duration = Duration::from_secs(5);
/// Events recorded per assignment; later ones stay in its events file only (their usage is
/// still totalled, and their session id kept).
const MAX_EVENTS: usize = 5_000;

/// `MAX_EVENTS`, or in debug builds `MROS_TEST_MAX_EVENTS` (tests reach the limit quickly).
fn max_events() -> usize {
    if cfg!(debug_assertions) {
        if let Some(n) = std::env::var("MROS_TEST_MAX_EVENTS").ok().and_then(|v| v.parse().ok()) {
            return n;
        }
    }
    MAX_EVENTS
}
/// The only variables taken from MROS's own environment.
const KEPT_ENV: &[&str] = &["USER", "LOGNAME", "LANG", "LC_ALL"];
/// An assignment's PATH: the system's tools, then Homebrew's. The command-line tools'
/// own folder comes first when it exists, so `git` and `python3` aren't xcrun's shims.
const AGENT_PATH: &str = "/usr/bin:/bin:/usr/sbin:/sbin:/opt/homebrew/bin:/usr/local/bin";
const CLT_BIN: &str = "/Library/Developer/CommandLineTools/usr/bin";
/// The global git configuration an assignment sees (its own, never yours): commits work,
/// and git runs no hook or file-system monitor.
pub(crate) const GITCONFIG: &str = "[user]\n\tname = MROS agent\n\temail = agent@mros.invalid\n[core]\n\thooksPath = /dev/null\n\tfsmonitor = false\n[init]\n\tdefaultBranch = main\n";

/// What every confined process gets besides its own files. Shared by assignments and by
/// the turns of profile chats (`crate::profiles`).
pub(crate) struct Confinement {
    /// Private temp folder (also where it may make unix sockets), removed when it ends.
    pub tmp: PathBuf,
    /// Its private home: fresh every time (inside `tmp`), so nothing one run leaves there
    /// (a skill, a config file) reaches the next.
    pub home: PathBuf,
    /// An empty, read-only folder: `ZDOTDIR`, so no shell reads your startup files, and
    /// `XDG_CONFIG_HOME`, so no tool loads or writes configuration of its own.
    pub empty: PathBuf,
    pub gitconfig: PathBuf,
}

/// The folders an assignment's sandbox uses besides its workspace and its own folder.
struct Places {
    confined: Confinement,
    /// The ticket's runtime state, kept across its assignments. Not writable unless a
    /// runtime allows its own session store there.
    state: PathBuf,
}

fn places(a: &Assignment) -> Result<Places> {
    let confined = confinement(&a.id)?;
    let state = super::engine_dir().join("state").join(&a.ticket_id);
    std::fs::create_dir_all(&state)?;
    Ok(Places { confined, state })
}

/// `id`'s confinement: its temp folder is `/private/tmp/mros-<uid>/<data folder>/<id16>`,
/// swept at MROS's next start if it is left behind.
pub(crate) fn confinement(id: &str) -> Result<Confinement> {
    let engine = super::engine_dir();
    let (empty, gitconfig) = (engine.join("empty"), engine.join("gitconfig"));
    std::fs::create_dir_all(&empty)?;
    if std::fs::read_to_string(&gitconfig).ok().as_deref() != Some(GITCONFIG) {
        std::fs::write(&gitconfig, GITCONFIG)?;
    }
    let tmp = private_tmp(id)?;
    let home = tmp.join("home");
    std::fs::create_dir_all(&home)?;
    Ok(Confinement { tmp, home, empty, gitconfig })
}

impl Confinement {
    /// Adds what every confined process may use to a profile made with `self.tmp`: its
    /// private home, the empty folder, MROS's git configuration and its egress proxy.
    pub(crate) fn complete(&self, profile: Profile, proxy: u16) -> Profile {
        self.complete_offline(profile).connect(proxy)
    }

    /// The same without any network: a run of an experiment an agent made (S3.4).
    pub(crate) fn complete_offline(&self, profile: Profile) -> Profile {
        profile.private_home(&self.home).read(&self.empty).read_file(&self.gitconfig)
    }

    /// What a confined process's environment starts from (see `base_env`).
    pub(crate) fn env(&self, proxy: u16) -> Vec<(String, String)> {
        base_env(self, Some(proxy))
    }

    /// The same without a proxy, for a process that has no network.
    pub(crate) fn env_offline(&self) -> Vec<(String, String)> {
        base_env(self, None)
    }
}

/// `/private/tmp/mros-<uid>/<data folder>/<assignment>`: short, so unix socket paths fit
/// their 104 bytes. The top must be a folder of yours that only you can open.
fn private_tmp(assignment_id: &str) -> Result<PathBuf> {
    use std::os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt};
    let top = PathBuf::from(format!("/private/tmp/mros-{}", unsafe { libc::getuid() }));
    if std::fs::symlink_metadata(&top).is_err() {
        let _ = std::fs::DirBuilder::new().mode(0o700).create(&top);
    }
    let m = std::fs::symlink_metadata(&top).with_context(|| format!("could not make {}", top.display()))?;
    if !m.is_dir() || m.uid() != unsafe { libc::getuid() } || m.permissions().mode() & 0o077 != 0 {
        bail!("{} is not a private folder of yours; MROS won't put an assignment's files there", top.display());
    }
    let dir = private_tmp_path(assignment_id);
    std::fs::create_dir_all(&dir)?;
    Ok(dir)
}

/// This data folder's temp folders: its own, so a sweep never touches another MROS's.
fn tmp_root() -> PathBuf {
    let data = crate::paths::data_dir();
    let data = std::fs::canonicalize(&data).unwrap_or(data);
    let short = crate::gateway::sha256_hex(data.to_string_lossy().as_bytes())[..8].to_string();
    PathBuf::from(format!("/private/tmp/mros-{}", unsafe { libc::getuid() })).join(short)
}

pub(crate) fn private_tmp_path(assignment_id: &str) -> PathBuf {
    let short: String = assignment_id.trim_start_matches("as_").chars().take(16).collect();
    tmp_root().join(short)
}

/// Removes the temp folders of assignments and runs that are no longer active: left when MROS
/// was stopped while they ran and they ended without it. A run MROS adopts keeps its own.
fn sweep_tmp(active: &[Assignment], runs: &[String]) {
    let keep: std::collections::HashSet<PathBuf> = active.iter().map(|a| private_tmp_path(&a.id)).chain(runs.iter().map(|r| private_tmp_path(r))).collect();
    for e in std::fs::read_dir(tmp_root()).into_iter().flatten().flatten() {
        if !keep.contains(&e.path()) {
            let _ = std::fs::remove_dir_all(e.path());
        }
    }
}

/// The command search path a confined process starts from (the system's folders, the
/// Command Line Tools' and Homebrew's); a runtime puts its own folders before it.
pub(crate) fn search_path() -> String {
    if Path::new(CLT_BIN).is_dir() { format!("{CLT_BIN}:{AGENT_PATH}") } else { AGENT_PATH.to_string() }
}

/// What an assignment's environment starts from; the runtime's own variables go on top.
fn base_env(p: &Confinement, proxy: Option<u16>) -> Vec<(String, String)> {
    let path = |p: &Path| p.to_string_lossy().into_owned();
    let search = search_path();
    let mut env: Vec<(String, String)> = vec![
        ("PATH".into(), search),
        ("HOME".into(), path(&p.home)),
        ("TMPDIR".into(), path(&p.tmp)),
        // zsh's own temporary files (a heredoc's, say) go in `/tmp` otherwise, which the
        // sandbox refuses.
        ("TMPPREFIX".into(), path(&p.tmp.join("zsh"))),
        ("ZDOTDIR".into(), path(&p.empty)),
        ("XDG_CONFIG_HOME".into(), path(&p.empty)),
        ("SHELL".into(), "/bin/zsh".into()),
        ("GIT_CONFIG_GLOBAL".into(), path(&p.gitconfig)),
        ("GIT_CONFIG_NOSYSTEM".into(), "1".into()),
        ("MPLBACKEND".into(), "Agg".into()),
    ];
    if let Some(proxy) = proxy {
        let url = format!("http://127.0.0.1:{proxy}");
        for k in ["HTTPS_PROXY", "https_proxy", "HTTP_PROXY", "http_proxy", "ALL_PROXY", "all_proxy"] {
            env.push((k.into(), url.clone()));
        }
        for k in ["NO_PROXY", "no_proxy"] {
            env.push((k.into(), "127.0.0.1,localhost".into()));
        }
    }
    for k in KEPT_ENV {
        if let Ok(v) = std::env::var(k) {
            env.push((k.to_string(), v));
        }
    }
    env
}

/// The running egress proxies, by assignment.
fn proxies() -> &'static Mutex<HashMap<String, Egress>> {
    static P: OnceLock<Mutex<HashMap<String, Egress>>> = OnceLock::new();
    P.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Connections recorded one by one per host and outcome; later ones are only counted.
const EGRESS_EACH: u64 = 20;
/// Hosts tallied separately; any others are counted together.
const EGRESS_HOSTS: usize = 100;

/// Per (host, allowed): connections, those only counted, bytes up, bytes down.
type EgressCounts = HashMap<(String, bool), (u64, u64, u64, u64)>;

/// An assignment's egress records, bounded: a loop of requests can't flood the store.
/// What was only counted is written as `egress-summary` events once the proxy is gone.
struct Tally {
    state: Shared,
    ids: crate::store::EventIds,
    counts: Mutex<EgressCounts>,
    others: Mutex<u64>,
}

impl Tally {
    fn record(&self, r: Record) {
        let key = (r.host.clone(), r.allowed);
        let each = {
            let mut counts = self.counts.lock().unwrap();
            if !counts.contains_key(&key) && counts.len() >= EGRESS_HOSTS {
                *self.others.lock().unwrap() += 1;
                return;
            }
            let c = counts.entry(key).or_insert((0, 0, 0, 0));
            c.0 += 1;
            if c.0 > EGRESS_EACH {
                c.1 += 1;
                c.2 += r.bytes_up;
                c.3 += r.bytes_down;
                false
            } else {
                true
            }
        };
        if each {
            let kind = if r.allowed { "egress" } else { "egress-refused" };
            let payload = json!({ "host": r.host, "port": r.port, "allowed": r.allowed, "reason": r.reason, "bytesUp": r.bytes_up, "bytesDown": r.bytes_down, "durationMs": r.duration_ms });
            let _ = self.state.store.write(|tx| insert_event(tx, kind, "mros", &self.ids, &payload, None, None));
        }
    }
}

impl Drop for Tally {
    fn drop(&mut self) {
        let counts = std::mem::take(&mut *self.counts.lock().unwrap());
        let others = *self.others.lock().unwrap();
        let _ = self.state.store.write(|tx| {
            for ((host, allowed), (_, counted, up, down)) in counts.into_iter().filter(|(_, c)| c.1 > 0) {
                insert_event(tx, "egress-summary", "mros", &self.ids, &json!({ "host": host, "allowed": allowed, "count": counted, "bytesUp": up, "bytesDown": down }), None, None)?;
            }
            if others > 0 {
                insert_event(tx, "egress-summary", "mros", &self.ids, &json!({ "host": "(other hosts)", "allowed": false, "count": others }), None, None)?;
            }
            Ok(())
        });
    }
}

/// Starts a confined process's egress proxy (on `port`, or any free one), kept under `key`
/// until `release_confinement`, its connections recorded with `ids`.
pub(crate) async fn start_proxy(state: &Shared, key: &str, ids: crate::store::EventIds, port: u16, allow: Vec<Allow>) -> Result<u16> {
    let tally = Arc::new(Tally { state: state.clone(), ids, counts: Mutex::new(HashMap::new()), others: Mutex::new(0) });
    let proxy = Egress::start(port, allow, move |r: Record| tally.record(r)).await?;
    let port = proxy.port();
    proxies().lock().unwrap().insert(key.to_string(), proxy);
    Ok(port)
}

/// Ends what `confinement` and `start_proxy` made for `key`: its proxy and its temp folder.
pub(crate) fn release_confinement(key: &str) {
    proxies().lock().unwrap().remove(key);
    let _ = std::fs::remove_dir_all(private_tmp_path(key));
    // The data folder's root too, once nothing else is in it.
    let _ = std::fs::remove_dir(tmp_root());
}

/// Starts an assignment's egress proxy (on `port`, or any free one) and records it in the
/// assignment folder, so a restarted MROS can bring it back for an adopted runtime.
async fn start_egress(state: &Shared, a: &Assignment, ticket: &Ticket, port: u16, allow: Vec<Allow>) -> Result<u16> {
    let port = start_proxy(state, &a.id, super::assignment_ids(ticket, a), port, allow.clone()).await?;
    std::fs::write(Path::new(&a.dir).join("egress.json"), serde_json::to_vec(&json!({ "port": port, "allow": allow }))?)?;
    Ok(port)
}

/// Brings back the proxy of a runtime MROS adopts after a restart, on the same port.
async fn resume_egress(state: &Shared, a: &Assignment, ticket: &Ticket) {
    if proxies().lock().unwrap().contains_key(&a.id) {
        return;
    }
    let recorded: Option<Value> = std::fs::read(Path::new(&a.dir).join("egress.json")).ok().and_then(|b| serde_json::from_slice(&b).ok());
    let Some(port) = recorded.as_ref().and_then(|r| r["port"].as_u64()).and_then(|p| u16::try_from(p).ok()) else { return };
    let allow: Vec<Allow> = recorded
        .as_ref()
        .and_then(|r| r["allow"].as_array())
        .map(|list| list.iter().filter_map(|x| Some(Allow { host: x["host"].as_str()?.to_string(), ports: x["ports"].as_array()?.iter().filter_map(|p| p.as_u64().and_then(|p| u16::try_from(p).ok())).collect() })).collect())
        .unwrap_or_default();
    if let Err(e) = start_egress(state, a, ticket, port, allow).await {
        let _ = state.store.write(|tx| insert_event(tx, "egress-refused", "mros", &super::assignment_ids(ticket, a), &json!({ "reason": format!("its egress proxy could not come back: {e:#}") }), None, None));
    }
}

/// Releases what an assignment used: its gateway grant, its proxy and its temp folder.
/// What text an assignment wrote is redacted with: MROS's secrets, every token it has armed,
/// and this assignment's own `orx` token.
pub(crate) fn redaction_for(state: &Shared, assignment_id: &str) -> Vec<(String, String)> {
    let mut secrets = state.redaction();
    if let Ok(token) = crate::agent_api::token_for(state, assignment_id) {
        secrets.push(("MROS_AGENT_TOKEN".into(), token));
    }
    secrets
}

/// The assignment's `orx` grant (see `crate::agent_api`): armed at launch and on adoption,
/// with the same token each time.
fn arm_agent(state: &Shared, a: &Assignment, ticket: &Ticket) -> Result<String> {
    crate::agent_api::arm(
        state,
        crate::agent_api::Grant {
            assignment_id: a.id.clone(),
            ticket_id: ticket.id.clone(),
            title: ticket.title.clone(),
            objective: ticket.objective.clone(),
            project_id: ticket.project_id.clone(),
            // The assignment's own version: its objective may have moved since (R1.5).
            harness_version_id: a.harness_version_id.clone(),
            workspace: a.workspace.clone(),
        },
    )
}

fn release(state: &Shared, a: &Assignment) {
    crate::gateway::revoke_for_run(state, &a.id);
    crate::agent_api::disarm(&a.id);
    if let Some(runtime) = runtimes::get(&a.runtime) {
        runtime.released(Path::new(&a.dir), &super::engine_dir().join("state").join(&a.ticket_id));
    }
    release_confinement(&a.id);
}

fn handles() -> &'static Mutex<HashMap<String, Arc<Notify>>> {
    static H: OnceLock<Mutex<HashMap<String, Arc<Notify>>>> = OnceLock::new();
    H.get_or_init(|| Mutex::new(HashMap::new()))
}

fn register(id: &str) -> Arc<Notify> {
    let n = Arc::new(Notify::new());
    handles().lock().unwrap().insert(id.to_string(), n.clone());
    n
}

fn unregister(id: &str) {
    handles().lock().unwrap().remove(id);
}

/// Stops a running assignment; its end is recorded once its process group is gone.
pub async fn stop(state: &Shared, assignment_id: &str) {
    let handle = handles().lock().unwrap().get(assignment_id).cloned();
    match handle {
        Some(n) => n.notify_one(),
        None => {
            // Not supervised by this process: stop it directly and record its end.
            if let Some(a) = state.store.read(|c| db::assignment(c, assignment_id)).ok().flatten() {
                if procs::is_same_process(a.pid, a.pid_start.as_deref()) {
                    procs::stop_group(a.pid.unwrap_or_default(), GRACE).await;
                }
                release(state, &a);
                let _ = super::assignment_ended(state, &a.id, End::Cancelled, None, None);
            }
        }
    }
}

fn read_pid(dir: &Path) -> Option<i64> {
    std::fs::read_to_string(dir.join("pid")).ok()?.trim().parse().ok()
}

fn from_exit_file(a: &Assignment) -> End {
    match std::fs::read_to_string(Path::new(&a.dir).join("exit-code")).ok().and_then(|c| c.trim().parse::<i32>().ok()) {
        Some(code) => End::Exited(code),
        None => End::Interrupted,
    }
}

fn exit_of(status: std::process::ExitStatus) -> End {
    use std::os::unix::process::ExitStatusExt;
    End::Exited(status.code().unwrap_or_else(|| 128 + status.signal().unwrap_or(0)))
}

/// The previous assignment's session, for a runtime that resumes sessions.
fn previous_session(state: &Shared, a: &Assignment) -> Option<String> {
    let runtime = runtimes::get(&a.runtime)?;
    if runtime.capabilities().resume != "session" {
        return None;
    }
    let all = state.store.read(|c| db::assignments_of(c, &a.ticket_id)).ok()?;
    all.into_iter().rev().find(|x| x.attempt < a.attempt).and_then(|x| x.session_id)
}

/// Starts an assignment's process (the `start-assignment` effect). A process already
/// started for it, before MROS stopped, is adopted instead of starting a second one.
pub async fn start(state: &Shared, e: &Effect) -> Result<Value> {
    let id = e.assignment_id.as_deref().context("no assignment")?;
    let (a, ticket, mandate) = state.store.read(|c| {
        let a = super::verified_assignment(state, c, id)?;
        let t = super::verified_ticket(state, c, &a.ticket_id)?;
        let m = super::verified_mandate(state, c, &t.mandate_id)?;
        Ok((a, t, m))
    })?;
    if a.status != "starting" {
        return Ok(json!({ "already": a.status }));
    }
    let dir = PathBuf::from(&a.dir);
    if let Some(pid) = read_pid(&dir) {
        if procs::alive(pid) || dir.join("exit-code").exists() {
            let signature = procs::start_signature(pid);
            state.store.write(|tx| db::mark_assignment_running(tx, &a.id, pid, signature.as_deref(), now_ms()))?;
            let a = state.store.read(|c| db::assignment(c, id))?.context("assignment vanished")?;
            resume_egress(state, &a, &ticket).await;
            let _ = arm_agent(state, &a, &ticket);
            spawn_watch(state.clone(), a, ticket, None);
            return Ok(json!({ "adopted": pid }));
        }
    }
    let runtime = runtimes::get(&a.runtime).with_context(|| format!("unknown runtime {}", a.runtime))?;
    let detected = runtime.detect();
    if !detected.available {
        bail!("{} is not available: {}", runtime.name(), detected.note);
    }
    if !sandbox::available() {
        bail!("MROS runs agent runtimes only inside its macOS sandbox, and sandbox-exec is not available here");
    }
    std::fs::create_dir_all(&dir)?;
    let workspace = prepare_workspace(state, &a, &ticket).await?;
    let mut input = super::input_for(state, &ticket, &mandate, &a)?;
    input["workspace"] = json!({
        "kind": workspace.kind,
        "branch": workspace.branch,
        "hidden": workspace.hidden.iter().map(|h| h.path.as_str()).collect::<Vec<_>>(),
        "note": if workspace.kind == "clone" { "Your workspace is a clone of the project on its own branch. Commit your work to it; MROS doesn't merge it. The project's own runtime configuration and instruction files listed in `hidden` are not loaded, and not in your working tree." } else { "Your workspace is an empty folder." },
    });
    std::fs::write(dir.join("input.json"), serde_json::to_vec_pretty(&input)?)?;
    // R1.0b: what this turn starts from, so it can be replayed. Bounded, and never in its way.
    crate::snapshots::take(state, &a, &ticket, previous_session(state, &a).as_deref()).await;
    let child = match launch(state, &a, &ticket, &mandate, runtime, &dir).await {
        Ok(c) => c,
        Err(e) => {
            release(state, &a);
            return Err(e);
        }
    };
    let pid = child.id().map(i64::from).unwrap_or_default();
    let signature = procs::start_signature(pid);
    let marked = state.store.write(|tx| {
        let ok = db::mark_assignment_running(tx, &a.id, pid, signature.as_deref(), now_ms())?;
        if ok {
            insert_event(tx, "assignment-started", "mros", &super::assignment_ids(&ticket, &a), &json!({ "pid": pid, "attempt": a.attempt, "runtime": a.runtime }), None, None)?;
        }
        Ok(ok)
    })?;
    if !marked {
        procs::stop_group(pid, GRACE).await;
        release(state, &a);
        return Ok(json!({ "already": "stopped before it started" }));
    }
    let a = state.store.read(|c| db::assignment(c, id))?.context("assignment vanished")?;
    spawn_watch(state.clone(), a, ticket, Some(child));
    Ok(json!({ "pid": pid }))
}

/// The ticket's workspace (`crate::workspaces`): a clone of its project on its own branch,
/// built on its parent's branch for a follow-up, or a scratch folder. What it holds of the
/// project's runtime configuration (hidden by the sandbox) is recorded on the assignment.
async fn prepare_workspace(state: &Shared, a: &Assignment, ticket: &Ticket) -> Result<crate::workspaces::Workspace> {
    let project = match ticket.project_id.as_deref() {
        Some(id) => state.store.get_project(id)?.map(|p| PathBuf::from(p.path)),
        None => None,
    };
    let parent = ticket.parent_id.as_deref().map(|id| (crate::workspaces::path_of(&super::engine_dir(), id), id.to_string()));
    let ws = crate::workspaces::prepare(Path::new(&a.workspace), &ticket.id, project.as_deref(), parent.as_ref().map(|(p, id)| (p.as_path(), id.as_str()))).await?;
    std::fs::write(Path::new(&a.dir).join("workspace.json"), serde_json::to_vec_pretty(&ws)?)?;
    let names: Vec<&str> = ws.hidden.iter().map(|h| h.path.as_str()).collect();
    let payload = json!({ "kind": ws.kind, "source": ws.source, "branch": ws.branch, "commit": ws.base, "count": ws.hidden.len(), "summary": names.join(", ") });
    state.store.write(|tx| insert_event(tx, "workspace-prepared", "mros", &super::assignment_ids(ticket, a), &payload, None, None))?;
    Ok(ws)
}

/// Prepares the runtime, its egress proxy and its sandbox profile, and starts it under the
/// outer shell. On failure the caller releases what was made.
async fn launch(state: &Shared, a: &Assignment, ticket: &Ticket, mandate: &db::Mandate, runtime: &dyn runtimes::Runtime, dir: &Path) -> Result<tokio::process::Child> {
    runtime.ready(state)?;
    let places = places(a)?;
    let session = previous_session(state, a);
    let workspace = PathBuf::from(&a.workspace);
    let ctx = RuntimeContext { assignment_id: &a.id, attempt: a.attempt, harness_version_id: a.harness_version_id.as_deref(), dir, workspace: &workspace, state_dir: &places.state, tmp: &places.confined.tmp, home: &places.confined.home, ticket, mandate, resume_session: session.as_deref(), shared: state };
    let prepared = runtime.prepare(&ctx)?;
    let proxy = start_egress(state, a, ticket, 0, runtime.egress(&ctx)).await?;
    // MROS's own `orx` (its binary, through a link first on PATH) and the agent API it asks.
    let agent_token = arm_agent(state, a, ticket)?;
    let orx_dir = crate::agent_api::orx_dir()?;
    let exe_dir = std::fs::canonicalize(std::env::current_exe()?)?.parent().map(Path::to_path_buf).context("MROS's own folder")?;
    // What the ticket's runs left (their copies and artifacts, S3.4) is the ticket's to read.
    let outputs = crate::agent_experiments::outputs_of(&ticket.id);
    std::fs::create_dir_all(&outputs)?;
    let profile = places.confined.complete(Profile::new(&a.id, &places.confined.tmp)?.workspace(&workspace).read(dir), proxy).connect(state.agent_port).read(&orx_dir).read(&exe_dir).read(&outputs);
    let mut profile = runtime.sandbox(&ctx, profile)?;
    for port in &prepared.connect {
        profile = profile.connect(*port);
    }
    if let Some(port) = prepared.listen {
        profile = profile.listen(port);
    }
    let profile_path = dir.join("profile.sb");
    std::fs::write(&profile_path, profile.render()?)?;
    // What ran, for the record: the program and its arguments (secrets never travel in them).
    std::fs::write(dir.join("command.json"), serde_json::to_vec_pretty(&json!({ "program": prepared.program, "args": prepared.args }))?)?;
    let (program, args) = sandbox::wrap(&profile_path, &prepared.program, &prepared.args);
    let open = |name: &str| std::fs::OpenOptions::new().create(true).append(true).open(dir.join(name));
    let (events, log) = (open("events.jsonl")?, open("output.log")?);
    let mut cmd = tokio::process::Command::new("/bin/sh");
    // The outer shell, outside the sandbox, outlives an MROS crash and records the
    // process's id and how the runtime ended.
    cmd.arg("-c")
        .arg(r#"printf '%s' "$$" > "$1"; exit_file=$2; shift 2; "$@"; code=$?; printf '%s' "$code" > "$exit_file"; exit "$code""#)
        .arg("mros-assignment")
        .arg(dir.join("pid"))
        .arg(dir.join("exit-code"))
        .arg(&program)
        .args(&args)
        .current_dir(&prepared.cwd)
        .process_group(0)
        .stdin(Stdio::null())
        .stdout(Stdio::from(events))
        .stderr(Stdio::from(log))
        .env_clear();
    let mut env = places.confined.env(proxy);
    for (_, v) in env.iter_mut().filter(|(k, _)| k == "PATH") {
        *v = format!("{}:{v}", orx_dir.display());
    }
    env.push(("MROS_AGENT_URL".into(), format!("http://127.0.0.1:{}", state.agent_port)));
    env.push(("MROS_AGENT_TOKEN".into(), agent_token));
    cmd.envs(env).envs(prepared.env.iter().map(|(k, v)| (k.as_str(), v.as_str()))).env("MROS_ASSIGNMENT_ID", &a.id).env("MROS_TICKET_ID", &a.ticket_id);
    let pipe = match &prepared.secret_fd {
        Some(secret) => Some(secret_pipe(secret)?),
        None => None,
    };
    if let Some(read) = pipe {
        // The runtime finds the secret on descriptor 3; the outer shell passes it through.
        unsafe {
            cmd.pre_exec(move || {
                if libc::dup2(read, 3) < 0 {
                    return Err(std::io::Error::last_os_error());
                }
                if read != 3 {
                    libc::close(read);
                }
                Ok(())
            });
        }
    }
    let spawned = cmd.spawn().context("could not start the runtime");
    if let Some(read) = pipe {
        unsafe { libc::close(read) };
    }
    spawned
}

/// A pipe holding `secret` with its writing end closed: the reader gets the secret, then
/// its end. Returns the reading end.
fn secret_pipe(secret: &str) -> Result<i32> {
    let mut fds = [0i32; 2];
    if unsafe { libc::pipe(fds.as_mut_ptr()) } != 0 {
        bail!("could not make a pipe for the runtime's sign-in");
    }
    let (read, write) = (fds[0], fds[1]);
    let bytes = secret.as_bytes();
    let written = unsafe { libc::write(write, bytes.as_ptr().cast(), bytes.len()) };
    unsafe { libc::close(write) };
    if written != bytes.len() as isize {
        unsafe { libc::close(read) };
        bail!("could not hand the runtime its sign-in");
    }
    Ok(read)
}

fn spawn_watch(state: Shared, a: Assignment, ticket: Ticket, child: Option<tokio::process::Child>) {
    let notify = register(&a.id);
    tokio::spawn(async move {
        let end = watch(&state, &a, &ticket, child, notify.clone()).await;
        // Taken while the assignment's tokens (its gateway grant, its `orx` token) are still
        // armed: its report is redacted with them before it is stored.
        let secrets = redaction_for(&state, &a.id);
        release(&state, &a);
        let report = runtimes::get(&a.runtime).and_then(|r| r.final_report(Path::new(&a.dir))).map(|mut r| {
            procs::redact_value(&mut r, &secrets);
            r
        });
        // R1.1: a ready turn's completion checks, on the workspace it left; the R1 revision: any
        // other turn that ends its attempt, its task criteria. A pause or cancel still reaches it
        // here, and stops a command check.
        let measure = super::measure_at_end(&state, &a, &end, report.as_ref());
        let checked = match measure {
            super::Measure::Not(_) => None,
            m => Some(super::completion_checks(&state, &a, &ticket, report.as_ref(), m, notify.clone()).await),
        };
        // R1.2: a progress turn's end state, measured before its ticket can move on.
        if super::measures_end(&end, report.as_ref()) {
            crate::snapshots::measure_end(&state, &a).await;
        }
        unregister(&a.id);
        if let Err(e) = super::assignment_ended(&state, &a.id, end, report, checked) {
            eprintln!("mros: engine: assignment {} did not end cleanly: {e:#}", a.id);
        }
        // R1.2: its diagnosis, decided once from MROS's own records.
        if let Err(e) = crate::diagnosis::decide(&state, &a.id) {
            eprintln!("mros: assignment {}'s diagnosis was not decided: {e:#}", a.id);
        }
        // R1.0b: whether the turn can be an evaluation task, decided once, off its way.
        if let Ok(Some(ended)) = state.store.read(|c| db::assignment(c, &a.id)) {
            if let Err(e) = crate::snapshots::decide(&state, &ended).await {
                eprintln!("mros: assignment {}'s verdict was not decided: {e:#}", a.id);
            }
        }
    });
}

/// Which of its mandate's caps on reported usage `used` is at, if any (S2.4).
pub(crate) fn over_cap(limits: &super::Limits, used: &db::TreeUsage) -> Option<String> {
    if used.tokens as u64 >= limits.reported_tokens {
        Some(format!("its mandate's cap on reported usage was reached: {} of {} tokens", used.tokens, limits.reported_tokens))
    } else if used.reported_usd >= limits.reported_usd {
        Some(format!("its mandate's cap on reported cost was reached: ${:.2} of ${:.2} at API prices", used.reported_usd, limits.reported_usd))
    } else {
        None
    }
}

/// The cap the assignment's mandate has reached, after what it has just reported.
fn cap_reached(state: &Shared, ticket: &Ticket) -> Option<String> {
    let mandate = state.store.read(|c| super::verified_mandate(state, c, &ticket.mandate_id)).ok()?;
    let used = state.store.read(|c| db::usage_of_tree(c, &ticket.root_id, now_ms())).ok()?;
    over_cap(&super::Limits::of(&mandate), &used)
}

async fn watch(state: &Shared, a: &Assignment, ticket: &Ticket, mut child: Option<tokio::process::Child>, notify: Arc<Notify>) -> End {
    let pid = a.pid.unwrap_or_default();
    let mut offset = a.events_offset;
    let mut checked = offset;
    let end = loop {
        offset = tail(state, a, ticket, offset);
        // New events may carry usage: past its mandate's cap, the work stops.
        if offset != checked {
            checked = offset;
            if let Some(why) = cap_reached(state, ticket) {
                procs::stop_group(pid, GRACE).await;
                break End::OverCap(why);
            }
        }
        if let Some(c) = child.as_mut() {
            match c.try_wait() {
                Ok(Some(status)) => break exit_of(status),
                Ok(None) => {}
                // Lost the handle: watch the process group instead.
                Err(_) => child = None,
            }
        } else if !procs::group_alive(pid) {
            break from_exit_file(a);
        }
        if a.deadline_at.is_some_and(|d| now_ms() >= d) {
            procs::stop_group(pid, GRACE).await;
            break End::OutOfTime;
        }
        tokio::select! {
            _ = tokio::time::sleep(Duration::from_millis(250)) => {}
            _ = notify.notified() => {
                procs::stop_group(pid, GRACE).await;
                break End::Cancelled;
            }
        }
    };
    if let Some(mut c) = child {
        let _ = c.wait().await;
    }
    // Background processes the runtime left in its group do not outlive it.
    if procs::group_alive(pid) {
        procs::stop_group(pid, Duration::from_secs(2)).await;
    }
    tail(state, a, ticket, offset);
    end
}

/// Records the new complete lines of the runtime's event stream as events (allow-listed
/// fields only, its text bounded and marked as the agent's), and returns the new offset.
fn tail(state: &Shared, a: &Assignment, ticket: &Ticket, offset: i64) -> i64 {
    let Some(runtime) = runtimes::get(&a.runtime) else { return offset };
    let path = Path::new(&a.dir).join("events.jsonl");
    let Ok(mut f) = std::fs::File::open(&path) else { return offset };
    let mut buf = Vec::new();
    if f.seek(SeekFrom::Start(offset.max(0) as u64)).is_err() || f.take(1024 * 1024).read_to_end(&mut buf).is_err() {
        return offset;
    }
    let Some(last) = buf.iter().rposition(|b| *b == b'\n') else { return offset };
    let text = String::from_utf8_lossy(&buf[..=last]).into_owned();
    let next = offset + last as i64 + 1;
    let recorded = state.store.read(|c| Ok(c.query_row("SELECT COUNT(*) FROM events WHERE assignment_id = ?1 AND source = 'agent'", [&a.id], |r| r.get::<_, i64>(0))?)).unwrap_or(0) as usize;
    let mut ids = super::assignment_ids(ticket, a);
    // Redacted as they are written: MROS's secrets, the tokens it has given out, and this
    // assignment's own `orx` token (armed or not, so text written after it ended is covered).
    let secrets = redaction_for(state, &a.id);
    let result = state.store.write(|tx| {
        for (n, event) in text.lines().flat_map(|line| runtime.parse_events(line)).enumerate() {
            // Past the limit an event isn't stored, but its usage still counts toward the caps.
            let store = recorded + n < max_events();
            // MROS's known values, then credentials of any kind the built-in rules know (S2.1).
            let clip = |s: &str| {
                let s = procs::redact(s, &secrets);
                crate::scan::redact(&s, &crate::scan::builtin(&s)).chars().take(300).collect::<String>()
            };
            let (kind, payload) = match event {
                RuntimeEvent::Session { id } => {
                    db::set_session_id(tx, &a.id, &id)?;
                    ids.session_id = Some(id.clone());
                    ("agent-session", json!({}))
                }
                RuntimeEvent::Message { text } => ("agent-message", json!({ "summary": clip(&text) })),
                RuntimeEvent::ToolStarted { tool } => ("tool-started", json!({ "tool": clip(&tool) })),
                RuntimeEvent::ToolCompleted { tool, status, duration_ms } => ("tool-completed", json!({ "tool": clip(&tool), "status": clip(&status), "durationMs": duration_ms })),
                RuntimeEvent::Command { command, exit } => ("command", json!({ "command": clip(&command), "exitCode": exit })),
                RuntimeEvent::FileChanged { path } => ("file-changed", json!({ "path": clip(&path) })),
                RuntimeEvent::Usage { tokens } => {
                    db::add_usage(tx, &a.id, tokens, 0.0)?;
                    ("usage", json!({ "tokens": tokens }))
                }
                RuntimeEvent::Cost { usd } => {
                    db::add_usage(tx, &a.id, 0, usd)?;
                    ("usage", json!({ "spentUsd": usd }))
                }
                RuntimeEvent::Error { message } => ("agent-error", json!({ "summary": clip(&message) })),
            };
            if store {
                insert_event(tx, kind, "agent", &ids, &payload, None, None)?;
            }
        }
        db::set_events_offset(tx, &a.id, next)?;
        Ok(())
    });
    match result {
        Ok(()) => next,
        Err(_) => offset,
    }
}

/// At startup: adopts assignments whose process is still alive and finishes those that
/// ended while MROS was down. Assignments that never started are started by their
/// (re-delivered) effect. Returns (adopted, finished).
pub async fn recover(state: &Shared) -> Result<(usize, usize)> {
    let (mut adopted, mut finished) = (0, 0);
    let active = state.store.read(db::active_assignments)?;
    let runs: Vec<String> = state.store.list_active_runs()?.into_iter().map(|r| r.id).collect();
    sweep_tmp(&active, &runs);
    for a in active {
        if a.status != "running" {
            continue;
        }
        let Ok(ticket) = state.store.read(|c| super::verified_ticket(state, c, &a.ticket_id)) else { continue };
        if procs::is_same_process(a.pid, a.pid_start.as_deref()) {
            adopted += 1;
            resume_egress(state, &a, &ticket).await;
            let _ = arm_agent(state, &a, &ticket);
            spawn_watch(state.clone(), a, ticket, None);
        } else {
            finished += 1;
            release(state, &a);
            tail(state, &a, &ticket, a.events_offset);
            let report = runtimes::get(&a.runtime).and_then(|r| r.final_report(Path::new(&a.dir)));
            let end = from_exit_file(&a);
            // Measured as at its end, though it ended while MROS was down.
            let measure = super::measure_at_end(state, &a, &end, report.as_ref());
            let checked = match measure {
                super::Measure::Not(_) => None,
                m => Some(super::completion_checks(state, &a, &ticket, report.as_ref(), m, Arc::new(Notify::new())).await),
            };
            if super::measures_end(&end, report.as_ref()) {
                crate::snapshots::measure_end(state, &a).await;
            }
            if let Err(e) = super::assignment_ended(state, &a.id, end, report, checked) {
                eprintln!("mros: engine: assignment {} could not be finished: {e:#}", a.id);
            }
            if let Err(e) = crate::diagnosis::decide(state, &a.id) {
                eprintln!("mros: assignment {}'s diagnosis was not decided: {e:#}", a.id);
            }
        }
    }
    Ok((adopted, finished))
}

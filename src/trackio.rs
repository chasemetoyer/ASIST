//! trackio, local (S3.5): MROS's own installation of it, its local store, the mirror of
//! runs' metrics into it, and its dashboard.
//!
//! - **Installed only at your OK** (2026-11-03), into MROS's folder: a virtual environment
//!   `<data>/tools/trackio` on python.org's Python 3.14, from exactly the packages and hashes
//!   pinned in `tools/trackio/requirements.lock` (32, wheels only, nothing built), with a uv
//!   cache of MROS's own and a private home for uv, both removed once it is installed, so
//!   nothing of yours changes.
//! - **Its store is `<data>/trackio`** (`TRACKIO_DIR`), never OpenResearch's or
//!   `~/.cache/huggingface`'s. MROS's own store stays the record; trackio mirrors it.
//! - **Really local:** every trackio process runs inside MROS's sandbox, which lets it read
//!   its environment, write its store, and reach no network but, for the dashboard, its own
//!   loopback port; Gradio's analytics and the Hub's telemetry are off and the Hub is offline.
use crate::engine::supervise::{confinement, release_confinement, start_proxy, Confinement};
use crate::sandbox::Profile;
use crate::server::Shared;
use crate::store::{insert_event, EventIds, Run};
use anyhow::{bail, Context, Result};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, Instant};

/// The release whose packages the lock pins (and whose dashboard API OpenResearch checked).
pub const VERSION: &str = "0.43.0";
const LOCK: &str = include_str!("../tools/trackio/requirements.lock");
/// The Python it runs on, as the install review named it.
pub const PYTHON: &str = "/Library/Frameworks/Python.framework/Versions/3.14/bin/python3";
/// Packages the lock pins.
const PACKAGES: usize = 32;

/// MROS's tools: `<data>/tools`, or in debug builds `MROS_TOOLS_DIR` (tests use an installed
/// environment without installing their own).
pub fn tools_dir() -> PathBuf {
    if cfg!(debug_assertions) {
        if let Some(dir) = std::env::var_os("MROS_TOOLS_DIR").filter(|v| !v.is_empty()) {
            return PathBuf::from(dir);
        }
    }
    crate::paths::data_dir().join("tools")
}

pub fn env_dir() -> PathBuf {
    tools_dir().join("trackio")
}

fn python() -> PathBuf {
    env_dir().join("bin").join("python")
}

/// trackio's store: `TRACKIO_DIR` for everything of trackio's that MROS starts.
pub fn store_dir() -> PathBuf {
    crate::paths::data_dir().join("trackio")
}

fn lock_sha() -> String {
    crate::gateway::sha256_hex(LOCK.as_bytes())
}

/// What is installed: its record, when it was made from this build's lock.
pub fn status() -> Value {
    let record: Option<Value> = std::fs::read(env_dir().join("mros-install.json")).ok().and_then(|b| serde_json::from_slice(&b).ok());
    match record {
        Some(r) if r["lock"] == lock_sha() && python().exists() => json!({ "installed": true, "version": VERSION, "record": r, "env": env_dir(), "store": store_dir() }),
        Some(r) => json!({ "installed": false, "reason": "it was installed from another lock: install it again", "record": r }),
        None => json!({ "installed": false, "reason": "not installed", "version": VERSION, "python": PYTHON, "packages": PACKAGES }),
    }
}

pub fn installed() -> bool {
    status()["installed"] == true
}

/// uv, where its installer or Homebrew puts it.
fn uv() -> Option<PathBuf> {
    let home = dirs::home_dir().map(|h| h.join(".local/bin/uv"));
    home.into_iter().chain([PathBuf::from("/opt/homebrew/bin/uv"), PathBuf::from("/usr/local/bin/uv")]).find(|p| p.is_file())
}

async fn run(cmd: &mut tokio::process::Command, what: &str) -> Result<String> {
    let out = cmd.stdin(Stdio::null()).output().await.with_context(|| format!("could not run {what}"))?;
    if !out.status.success() {
        let err: String = String::from_utf8_lossy(&out.stderr).trim().lines().rev().take(8).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>().join("\n");
        bail!("{what} failed: {err}");
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

fn size_of(dir: &Path) -> u64 {
    let mut total = 0;
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            match e.file_type() {
                Ok(t) if t.is_dir() => stack.push(e.path()),
                Ok(t) if t.is_file() => total += e.metadata().map(|m| m.len()).unwrap_or(0),
                _ => {}
            }
        }
    }
    total
}

/// Installs trackio as reviewed: a new virtual environment from the lock, checked by
/// importing it inside the sandbox. An earlier environment is replaced; a failed install
/// leaves none.
pub async fn install() -> Result<Value> {
    if !Path::new(PYTHON).is_file() {
        bail!("trackio runs on python.org's Python 3.14 ({PYTHON}), which isn't installed");
    }
    let uv = uv().context("installing trackio needs uv (https://docs.astral.sh/uv/), which isn't installed")?;
    let tools = tools_dir();
    let (env, cache, home) = (env_dir(), tools.join("uv-cache"), tools.join("uv-home"));
    std::fs::create_dir_all(&home)?;
    let lock = tools.join("trackio.lock");
    std::fs::write(&lock, LOCK)?;
    let _ = std::fs::remove_dir_all(&env);
    // uv with nothing of yours: no configuration, MROS's cache, a home of its own, no
    // downloaded Pythons.
    let uv_cmd = |args: &[&std::ffi::OsStr]| {
        let mut c = tokio::process::Command::new(&uv);
        c.args(args).env_clear().env("PATH", "/usr/bin:/bin:/usr/sbin:/sbin").env("HOME", &home).env("UV_CACHE_DIR", &cache).env("UV_NO_CONFIG", "1").env("UV_PYTHON_DOWNLOADS", "never").env("NO_COLOR", "1");
        c
    };
    let os = |s: &str| std::ffi::OsString::from(s);
    let made = async {
        let uv_version = run(&mut uv_cmd(&[&os("--version")]), "uv").await?.trim().to_string();
        run(&mut uv_cmd(&[&os("venv"), &os("--no-config"), &os("--quiet"), &os("--python"), &os(PYTHON), &os("--no-python-downloads"), env.as_os_str()]), "uv venv").await?;
        let py = python();
        run(
            &mut uv_cmd(&[
                &os("pip"), &os("install"), &os("--no-config"), &os("--quiet"), &os("--python"), py.as_os_str(), &os("--require-hashes"), &os("--no-build"),
                &os("--index-url"), &os("https://pypi.org/simple"), &os("--compile-bytecode"), &os("-r"), lock.as_os_str(),
            ]),
            "uv pip install",
        )
        .await?;
        // Checked where it will run: in the sandbox, without network.
        let found = run_once("trk_install", "import trackio, sys; print(trackio.__version__); print(sys.version.split()[0])", &[]).await?;
        let mut lines = found.lines();
        let (version, python_version) = (lines.next().unwrap_or_default().trim().to_string(), lines.next().unwrap_or_default().trim().to_string());
        if version != VERSION {
            bail!("the environment has trackio {version}, not {VERSION}");
        }
        Ok::<_, anyhow::Error>((uv_version, python_version))
    }
    .await;
    let (uv_version, python_version) = match made {
        Ok(m) => m,
        Err(e) => {
            let _ = std::fs::remove_dir_all(&env);
            return Err(e);
        }
    };
    let record = json!({
        "version": VERSION, "packages": PACKAGES, "lock": lock_sha(), "python": PYTHON, "pythonVersion": python_version,
        "uv": uv_version, "at": crate::store::now_ms(), "envBytes": size_of(&env),
    });
    std::fs::write(env.join("mros-install.json"), serde_json::to_vec_pretty(&record)?)?;
    // What uv kept to install it is no longer needed: a new install downloads again.
    let _ = std::fs::remove_dir_all(&cache);
    let _ = std::fs::remove_dir_all(&home);
    Ok(status())
}

/// A trackio process's sandbox: it reads its environment, writes trackio's store and its own
/// temp folder, and reaches no network but its own port, when it listens, and an egress proxy
/// that refuses every host (so an attempt to reach out is recorded, not only refused).
fn profile(tag: &str, c: &Confinement, listen: Option<u16>, proxy: Option<u16>) -> Result<Profile> {
    std::fs::create_dir_all(store_dir())?;
    let mut p = Profile::new(tag, &c.tmp)?.read(&env_dir()).write(&store_dir());
    if let Some(port) = listen {
        p = p.listen(port);
    }
    Ok(match proxy {
        Some(port) => c.complete(p, port),
        None => c.complete_offline(p),
    })
}

/// Its environment: the confined base, trackio's store, and nothing that would phone home.
fn environment(c: &Confinement, proxy: Option<u16>) -> Vec<(String, String)> {
    let mut env = match proxy {
        Some(port) => c.env(port),
        None => c.env_offline(),
    };
    let s = |p: &Path| p.to_string_lossy().into_owned();
    for (k, v) in [
        ("TRACKIO_DIR", s(&store_dir())),
        ("HF_HOME", s(&c.tmp.join("hf"))),
        ("GRADIO_ANALYTICS_ENABLED", "False".into()),
        ("HF_HUB_DISABLE_TELEMETRY", "1".into()),
        ("HF_HUB_OFFLINE", "1".into()),
        ("DO_NOT_TRACK", "1".into()),
        ("PYTHONNOUSERSITE", "1".into()),
        ("PYTHONDONTWRITEBYTECODE", "1".into()),
    ] {
        env.push((k.to_string(), v));
    }
    env
}

/// A sandboxed command of trackio's environment, ready to spawn: `python -c <script> <args>`.
fn command(tag: &str, c: &Confinement, listen: Option<u16>, proxy: Option<u16>, script: &str, args: &[String]) -> Result<tokio::process::Command> {
    let profile_path = c.tmp.join("profile.sb");
    std::fs::write(&profile_path, profile(tag, c, listen, proxy)?.render()?)?;
    let mut all = vec!["-I".to_string(), "-c".to_string(), script.to_string()];
    all.extend(args.iter().cloned());
    let (program, args) = crate::sandbox::wrap(&profile_path, &python().to_string_lossy(), &all);
    let mut cmd = tokio::process::Command::new(program);
    // Stopped when MROS lets go of it (a mirror past its time limit, a dashboard it stops).
    cmd.args(args).env_clear().envs(environment(c, proxy)).current_dir(&c.tmp).process_group(0).kill_on_drop(true);
    Ok(cmd)
}

/// Runs a short script of trackio's environment in the sandbox, without any network, and
/// returns what it printed.
pub(crate) async fn run_once(id: &str, script: &str, args: &[String]) -> Result<String> {
    let c = confinement(id)?;
    let out = async {
        let mut cmd = command(id, &c, None, None, script, args)?;
        run(&mut cmd, "trackio").await
    }
    .await;
    release_confinement(id);
    out
}

/// trackio's name for a project: what its store's file is called
/// (`trackio.utils.canonical_project_name`).
pub fn project_name(name: &str) -> String {
    let safe: String = name.chars().filter(|c| c.is_alphanumeric() || matches!(c, '-' | '_')).collect();
    if safe.is_empty() { "default".into() } else { safe }
}

/// The variables a run of yours gets so that code of its own logging to trackio logs where
/// MROS's dashboard reads (and none it inherited that would send it elsewhere).
pub fn run_env(project: &str) -> Vec<(String, String)> {
    vec![("TRACKIO_DIR".into(), store_dir().to_string_lossy().into_owned()), ("TRACKIO_PROJECT".into(), project_name(project))]
}

/// Mirrors one run into trackio: its points in, as `name`, in `group`. A run of that name
/// that MROS mirrored before (cut short) is replaced; one a job logged itself is left alone.
const MIRROR: &str = r#"
import json, sys
import trackio
from trackio.api import Api
from trackio.sqlite_storage import SQLiteStorage
spec = json.load(open(sys.argv[1]))
project, name = spec["project"], spec["name"]
if project in SQLiteStorage.get_projects():
    for run in [r for r in Api().runs(project) if r.name == name]:
        if not (run.config or {}).get("mrosMirror"):
            print(json.dumps({"skipped": "the run logged to trackio itself"}))
            sys.exit(0)
        run.delete()
trackio.init(project=project, name=name, group=spec.get("group"), config=spec["config"], auto_log_gpu=False, auto_log_cpu=False, embed=False)
for p in spec["points"]:
    trackio.log(p["values"], step=p["step"])
trackio.finish()
print(json.dumps({"points": len(spec["points"])}))
"#;

/// Mirrors a finished run into trackio now, when trackio is installed and the run logged
/// metrics, and records how it went; `<run dir>/trackio.json` says it was done. A failure
/// touches nothing of the run's.
pub async fn mirror_run(state: &Shared, run: &Run) -> Result<Option<Value>> {
    if !installed() {
        return Ok(None);
    }
    // One at a time: a run is mirrored once even when its end and its dashboard ask together.
    static MIRRORS: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    let _one = MIRRORS.lock().await;
    if mirrored(run) {
        return Ok(None);
    }
    let points = crate::runs::metric_points(Path::new(&run.log_path));
    if points.is_empty() {
        return Ok(None);
    }
    let ids = EventIds { run_id: Some(run.id.clone()), experiment_id: Some(run.experiment_id.clone()), ..Default::default() };
    let outcome = mirror(state, run, points, ids.clone()).await;
    let (kind, payload) = match &outcome {
        Ok(v) if v["skipped"].is_string() => ("trackio-mirrored", json!({ "outcome": "skipped", "reason": v["skipped"] })),
        Ok(v) => ("trackio-mirrored", json!({ "outcome": "mirrored", "count": v["points"] })),
        Err(e) => ("trackio-failed", json!({ "reason": format!("{e:#}") })),
    };
    let _ = state.store.write(|tx| insert_event(tx, kind, "mros", &ids, &payload, None, None));
    if let (Ok(v), Some(dir)) = (&outcome, &run.run_dir) {
        let _ = std::fs::write(Path::new(dir).join("trackio.json"), serde_json::to_vec_pretty(&json!({ "mirror": v, "at": crate::store::now_ms() })).unwrap_or_default());
    }
    outcome.map(Some)
}

/// After a run ends: its mirror, in the background.
pub fn mirror_soon(state: &Shared, run: &Run) {
    if !installed() {
        return;
    }
    let (state, run) = (state.clone(), run.clone());
    tokio::spawn(async move {
        let _ = mirror_run(&state, &run).await;
    });
}

/// A finished run's mirror, made now if it was never made (it ended before trackio was
/// installed): opening its dashboard shows its metrics either way.
pub async fn ensure_mirrored(state: &Shared, run: &Run) -> Result<()> {
    if mirrored(run) || matches!(run.status.as_str(), "queued" | "running") {
        return Ok(());
    }
    mirror_run(state, run).await.map(|_| ())
}

fn mirrored(run: &Run) -> bool {
    run.run_dir.as_ref().is_some_and(|d| Path::new(d).join("trackio.json").is_file())
}

async fn mirror(state: &Shared, r: &Run, points: Vec<Value>, ids: EventIds) -> Result<Value> {
    let experiment = state.store.get_experiment(&r.experiment_id)?.context("its experiment is gone")?;
    let project = state.store.get_project(&experiment.project_id)?.context("its project is gone")?;
    let mut config = experiment.config.as_object().cloned().unwrap_or_default();
    config.insert("mrosMirror".into(), json!(true));
    config.insert("mrosExperiment".into(), json!(experiment.id));
    let spec = json!({ "project": project_name(&project.name), "name": r.id, "group": experiment.slug, "config": config, "points": points });
    let key = format!("trk_{}", r.id.trim_start_matches("run_"));
    let c = confinement(&key)?;
    let done = async {
        let proxy = start_proxy(state, &key, ids, 0, vec![]).await?;
        let path = c.tmp.join("spec.json");
        std::fs::write(&path, serde_json::to_vec(&spec)?)?;
        let mut cmd = command(&key, &c, None, Some(proxy), MIRROR, &[path.to_string_lossy().into_owned()])?;
        let out = tokio::time::timeout(Duration::from_secs(120), run(&mut cmd, "trackio's mirror")).await.context("trackio's mirror took over two minutes")??;
        let last = out.lines().rev().find(|l| l.trim_start().starts_with('{')).context("trackio's mirror said nothing")?;
        Ok::<_, anyhow::Error>(serde_json::from_str::<Value>(last)?)
    }
    .await;
    release_confinement(&key);
    done
}

// ---- the dashboard

/// Its process, started when you open it and stopped when nobody has for `IDLE`.
struct Live {
    port: u16,
    pid: i64,
    child: tokio::process::Child,
    used: Instant,
}

const DASHBOARD: &str = "trk_dashboard";
const IDLE: Duration = Duration::from_secs(600);
/// Exits when its stdin closes, so it ends with MROS however MROS ends.
const SHOW: &str = "import os, sys, threading, trackio; threading.Thread(target=lambda: (sys.stdin.read(), os._exit(0)), daemon=True).start(); trackio.show(open_browser=False, block_thread=True, footer=False, host='127.0.0.1', share=False, mcp_server=False, server_port=int(sys.argv[1]))";

fn live() -> &'static tokio::sync::Mutex<Option<Live>> {
    static L: std::sync::OnceLock<tokio::sync::Mutex<Option<Live>>> = std::sync::OnceLock::new();
    L.get_or_init(|| tokio::sync::Mutex::new(None))
}

fn free_port() -> Result<u16> {
    Ok(std::net::TcpListener::bind(("127.0.0.1", 0))?.local_addr()?.port())
}

async fn answers(port: u16) -> bool {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let Ok(mut s) = tokio::net::TcpStream::connect(("127.0.0.1", port)).await else { return false };
    if s.write_all(format!("GET / HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n").as_bytes()).await.is_err() {
        return false;
    }
    let mut head = [0u8; 12];
    s.read_exact(&mut head).await.is_ok() && head.starts_with(b"HTTP/1.1 200")
}

/// The dashboard's address, started if it isn't running. Each call keeps it running for
/// another `IDLE`.
pub async fn dashboard(state: &Shared) -> Result<String> {
    if !installed() {
        bail!("trackio isn't installed: `mros tools install trackio` installs it, as you reviewed");
    }
    let mut guard = live().lock().await;
    if let Some(l) = guard.as_mut() {
        if matches!(l.child.try_wait(), Ok(None)) {
            l.used = Instant::now();
            return Ok(format!("http://127.0.0.1:{}/", l.port));
        }
        *guard = None;
        release_confinement(DASHBOARD);
    }
    let port = free_port()?;
    let c = confinement(DASHBOARD)?;
    let started = async {
        let proxy = start_proxy(state, DASHBOARD, EventIds::default(), 0, vec![]).await?;
        let mut cmd = command(DASHBOARD, &c, Some(port), Some(proxy), SHOW, &[port.to_string()])?;
        let log = std::fs::OpenOptions::new().create(true).append(true).open(crate::paths::data_dir().join("trackio-dashboard.log"))?;
        cmd.stdin(Stdio::piped()).stdout(Stdio::from(log.try_clone()?)).stderr(Stdio::from(log));
        let mut child = cmd.spawn().context("could not start trackio's dashboard")?;
        let pid = child.id().map(i64::from).unwrap_or_default();
        let until = Instant::now() + Duration::from_secs(60);
        loop {
            if let Ok(Some(status)) = child.try_wait() {
                bail!("trackio's dashboard ended ({status}) before it answered; see {}", crate::paths::data_dir().join("trackio-dashboard.log").display());
            }
            if answers(port).await {
                PID.store(pid, std::sync::atomic::Ordering::SeqCst);
                return Ok(Live { port, pid, child, used: Instant::now() });
            }
            if Instant::now() > until {
                crate::procs::stop_group(pid, Duration::from_secs(2)).await;
                bail!("trackio's dashboard didn't answer within a minute");
            }
            tokio::time::sleep(Duration::from_millis(250)).await;
        }
    }
    .await;
    let l = match started {
        Ok(l) => l,
        Err(e) => {
            release_confinement(DASHBOARD);
            return Err(e);
        }
    };
    *guard = Some(l);
    tokio::spawn(stop_when_idle());
    Ok(format!("http://127.0.0.1:{port}/"))
}

async fn stop_when_idle() {
    loop {
        tokio::time::sleep(Duration::from_secs(30)).await;
        let mut guard = live().lock().await;
        let Some(l) = guard.as_mut() else { return };
        if !matches!(l.child.try_wait(), Ok(None)) || l.used.elapsed() >= IDLE {
            crate::procs::stop_group(l.pid, Duration::from_secs(2)).await;
            let _ = l.child.wait().await;
            PID.store(0, std::sync::atomic::Ordering::SeqCst);
            *guard = None;
            release_confinement(DASHBOARD);
            return;
        }
    }
}

/// The running dashboard's process group, for `shutdown`.
static PID: std::sync::atomic::AtomicI64 = std::sync::atomic::AtomicI64::new(0);

/// MROS is stopping: the dashboard stops with it (it also ends by itself when MROS's end
/// closes its stdin).
pub fn shutdown() {
    let pid = PID.swap(0, std::sync::atomic::Ordering::SeqCst);
    if pid > 0 {
        unsafe { libc::killpg(pid as i32, libc::SIGTERM) };
        release_confinement(DASHBOARD);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_lock_pins_every_package_with_hashes() {
        let pinned: Vec<&str> = LOCK.lines().filter(|l| !l.starts_with(' ') && l.contains("==")).collect();
        assert_eq!(pinned.len(), PACKAGES, "{pinned:?}");
        assert!(pinned.iter().any(|l| l.starts_with(&format!("trackio=={VERSION}"))));
        // Each pinned package is followed by at least one hash.
        let blocks: Vec<&str> = LOCK.split("==").skip(1).collect();
        assert!(blocks.iter().all(|b| b.contains("--hash=sha256:")), "a package without a hash");
    }
}

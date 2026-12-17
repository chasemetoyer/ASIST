//! R1.0: an isolated evaluation environment that reproduces a production assignment.
//!
//! A rollout runs one agent turn, with a harness version, in a Colima container holding what a
//! real assignment on this Mac uses:
//! - **OpenCode:** the version production runs, as its official Linux arm64 build, checked
//!   against its release's checksum before every image build.
//! - **The session:** rendered by the function an assignment's is (`runtimes::opencode::session`)
//!   at the same folders (`Place::within`): the same full skill packages, tool settings and
//!   sealed variables.
//! - **The environment:** production's (`supervise::Confinement`), at the container's folders.
//! - **The run script:** the one production uses.
//! - **`orx`:** MROS's own, built for Linux from this MROS's own `src/orx.rs` with no network
//!   (`ensure_orx_image`), first on the command path as production's is. It asks production's
//!   address, and the evaluation API answers (`crate::evaluation_api`), from the turn's snapshot.
//!
//! **What it starts from** is a turn's snapshot (`snapshots::start_of`, R1.0b): its input, its
//! workspace with its `.git`, its ticket's run outputs, and for a turn that continues its
//! session, the ticket's session store as the turn began it, rewritten for the container's
//! folders (`opencode_store`). Only a turn whose verdict says it can be an evaluation task, and
//! which evaluation can reproduce.
//!
//! **Its folders** are laid out as an assignment's are (`Folders`): its own folder (input,
//! rendered harness, run script), the workspace, the run outputs, the ticket's state, its temp
//! folder, and MROS's empty folder and git configuration. What production's sandbox lets the
//! agent only read belongs to another user in the container; the rest is the agent's. What it
//! protects in the workspace (`.git` as an entry, its configuration and hooks) belongs to that
//! user too, in sticky folders (`workspace_owner`).
//!
//! **Its network** reaches only MROS's gateway and the evaluation API, each through a relay
//! fixed to its one address. The rollout runs in a sidecar's network namespace, whose loopback
//! answers at the agent API's port, as production's does. The gateway grant is under the
//! rollout's approval and is revoked when it ends, and the evaluation API's token is disarmed
//! then. Evaluation is offline: there is no egress proxy, so no live research access.
//!
//! **What stays out of the Mac:** nothing the container hands back is unpacked here. The
//! workspace a turn leaves comes back as a tar.
//!
//! **What differs from production** is stated in `docs/EVALUATION.md`, and the parity test
//! (`the_evaluation_container_reproduces_a_production_opencode_turn`) enforces exactly that list.
use crate::engine::supervise::Confinement;
use crate::runtimes::opencode::{self, Place};
use crate::server::Shared;
use crate::store::Approval;
use anyhow::{bail, Context, Result};
use serde_json::{json, Value};
use std::collections::{BTreeSet, HashMap};
use std::io::Write as _;
use std::os::unix::ffi::OsStrExt as _;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

/// The OpenCode build the evaluation runs: the version production runs, and the checksum its
/// release publishes for `opencode-linux-arm64.tar.gz` (v2.2.5, 2026-10-30).
pub const OPENCODE_VERSION: &str = "2.2.5";
pub const OPENCODE_LINUX_FILE: &str = "opencode-linux-arm64.tar.gz";
pub const OPENCODE_LINUX_SHA256: &str = "5a528f42caf576c6cdece6a191eb273d3db54effa5518e0402684d8f8026aeb6";

const DOCKERFILE: &str = include_str!("../workers/evaluation/Dockerfile");
const RUN_ROLLOUT: &str = include_str!("../workers/evaluation/run-rollout.sh");
const RELAY: &str = include_str!("../workers/harness2/relay.py");

/// MROS's own `orx` for Linux: this binary's own source, and the crate that builds it alone.
const DOCKERFILE_ORX: &str = include_str!("../workers/evaluation/Dockerfile.orx");
const ORX_RS: &str = include_str!("orx.rs");
const ORX_TOML: &str = include_str!("../workers/evaluation/orx/Cargo.toml");
const ORX_LOCK: &str = include_str!("../workers/evaluation/orx/Cargo.lock");
const ORX_MAIN: &str = include_str!("../workers/evaluation/orx/main.rs");
/// Cargo's only source for that build: the vendored crates.
const ORX_CARGO_CONFIG: &str = "[source.crates-io]\nreplace-with = \"vendored-sources\"\n\n[source.vendored-sources]\ndirectory = \"vendor\"\n";

/// The agent's user in the container, and the owner of what it may only read.
const AGENT: u64 = 10001;
const READ_ONLY: u64 = 10002;
/// The container's command path: MROS's `orx` first, as production's is, then its Python, as
/// production's puts the command-line tools' next.
const CONTAINER_PATH: &str = "/opt/mros/bin:/usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin";
/// The locales the image has. Any other of production's becomes `C.UTF-8`.
const LOCALES: &[&str] = &["C", "C.UTF-8", "POSIX"];
/// OpenCode's server port in the container. Production's is a free one on the Mac; this one
/// only has to differ from the agent API's, which the container's loopback answers too.
const OPENCODE_PORT: u16 = 4096;

/// The folders of one turn: a production assignment's on this Mac, or the container's.
#[derive(Debug, Clone)]
pub struct Folders {
    pub workspace: PathBuf,
    /// The ticket's run outputs (their copies and artifacts), which the agent may read.
    pub outputs: PathBuf,
    /// The assignment's own folder: its input, the rendered harness, the run script.
    pub assignment: PathBuf,
    /// The ticket's runtime state.
    pub state: PathBuf,
    /// Its private temp folder; its home is inside.
    pub tmp: PathBuf,
    /// MROS's empty folder (`ZDOTDIR`, `XDG_CONFIG_HOME`) and its git configuration.
    pub empty: PathBuf,
    pub gitconfig: PathBuf,
    /// The gateway's base URL.
    pub gateway: String,
}

impl Folders {
    pub fn container() -> Folders {
        Folders {
            workspace: "/work/workspace".into(),
            outputs: "/work/outputs".into(),
            assignment: "/work/assignment".into(),
            state: "/work/state".into(),
            tmp: "/work/tmp".into(),
            empty: "/work/engine/empty".into(),
            gitconfig: "/work/engine/gitconfig".into(),
            gateway: "http://gateway:8080/v1".into(),
        }
    }

    /// A production assignment's (`engine::supervise`).
    pub fn of_assignment(state: &Shared, a: &crate::engine::db::Assignment) -> Folders {
        let engine = crate::engine::engine_dir();
        Folders {
            workspace: a.workspace.clone().into(),
            outputs: crate::agent_experiments::outputs_of(&a.ticket_id),
            assignment: a.dir.clone().into(),
            state: engine.join("state").join(&a.ticket_id),
            tmp: crate::engine::supervise::private_tmp_path(&a.id),
            empty: engine.join("empty"),
            gitconfig: engine.join("gitconfig"),
            gateway: format!("http://127.0.0.1:{}/v1", state.gateway_port),
        }
    }

    pub fn place(&self) -> Place {
        Place::within(&self.workspace, &self.assignment, &self.state, &self.tmp, self.gateway.clone())
    }

    pub fn input(&self) -> PathBuf {
        self.assignment.join("input.json")
    }

    fn confinement(&self) -> Confinement {
        Confinement { tmp: self.tmp.clone(), home: self.tmp.join("home"), empty: self.empty.clone(), gitconfig: self.gitconfig.clone() }
    }

    /// What turns `self`'s paths into `to`'s, longest first: R1.0's substitutions. Each of
    /// `self`'s folders is also given as the system resolves it (`/var` is `/private/var`).
    pub fn substitutions(&self, to: &Folders) -> Vec<(String, String)> {
        let pairs = [
            (&self.workspace, &to.workspace),
            (&self.outputs, &to.outputs),
            (&self.assignment, &to.assignment),
            (&self.state, &to.state),
            (&self.tmp, &to.tmp),
            (&self.empty, &to.empty),
            (&self.gitconfig, &to.gitconfig),
        ];
        let mut out: Vec<(String, String)> = vec![];
        for (from, into) in pairs {
            let into = into.display().to_string();
            out.push((from.display().to_string(), into.clone()));
            if let Ok(real) = std::fs::canonicalize(from) {
                if real != *from {
                    out.push((real.display().to_string(), into));
                }
            }
        }
        out.push((self.gateway.clone(), to.gateway.clone()));
        out.sort_by(|a, b| b.0.len().cmp(&a.0.len()).then(a.0.cmp(&b.0)));
        out.dedup();
        out
    }
}

/// Where the verified OpenCode build is kept: MROS's own tools folder, never Git.
pub fn tools_dir() -> PathBuf {
    crate::paths::data_dir().join("tools/opencode-linux-arm64").join(OPENCODE_VERSION)
}

fn sha256_file(path: &Path) -> Result<String> {
    use sha2::{Digest, Sha256};
    let mut f = std::fs::File::open(path).with_context(|| format!("{} is missing", path.display()))?;
    let mut h = Sha256::new();
    std::io::copy(&mut f, &mut h)?;
    Ok(format!("{:x}", h.finalize()))
}

/// The crates for `orx`'s Linux build, vendored from your local cargo cache by
/// `workers/evaluation/vendor-orx.sh`, in a folder named by the hash of the Cargo.lock they
/// match.
pub fn orx_vendor_dir() -> PathBuf {
    crate::paths::data_dir().join("tools/orx-vendor").join(&crate::gateway::sha256_hex(ORX_LOCK.as_bytes())[..12]).join("vendor")
}

/// The image holding `orx` built for Linux: its tag names the hash of everything it is built
/// from.
pub fn orx_tag() -> String {
    format!("mros-orx:{}", &crate::gateway::sha256_hex([DOCKERFILE_ORX, ORX_RS, ORX_TOML, ORX_LOCK, ORX_MAIN, ORX_CARGO_CONFIG].concat().as_bytes())[..12])
}

/// The image's tag names the hash of what it is built from: its Dockerfile, OpenCode's build
/// and `orx`'s.
pub fn image_tag() -> String {
    format!("mros-eval:{}", &crate::gateway::sha256_hex(format!("{DOCKERFILE}\n{OPENCODE_LINUX_SHA256}\n{}", orx_tag()).as_bytes())[..12])
}

fn docker(args: &[&str]) -> std::io::Result<std::process::Output> {
    std::process::Command::new("docker").arg("--context").arg("colima").args(args).stdin(std::process::Stdio::null()).output()
}

fn tail(bytes: &[u8]) -> String {
    let text = String::from_utf8_lossy(bytes);
    let text = text.trim();
    let start = text.char_indices().rev().nth(600).map(|(i, _)| i).unwrap_or(0);
    text[start..].to_string()
}

/// Copies the folders and files of `from` into `to`. A link is refused: vendored crates have
/// none.
fn copy_tree(from: &Path, to: &Path) -> Result<()> {
    std::fs::create_dir_all(to)?;
    for e in std::fs::read_dir(from)? {
        let e = e?;
        let kind = std::fs::symlink_metadata(e.path())?.file_type();
        let target = to.join(e.file_name());
        if kind.is_dir() {
            copy_tree(&e.path(), &target)?;
        } else if kind.is_file() {
            std::fs::copy(e.path(), &target)?;
        } else {
            bail!("{} is not a plain file or folder", e.path().display());
        }
    }
    Ok(())
}

/// Builds `orx` for Linux unless its image is there, from this MROS's own source, with no
/// network at all: `--network none`, and cargo offline and locked on the vendored crates.
fn ensure_orx_image() -> Result<String> {
    let tag = orx_tag();
    if docker(&["image", "inspect", &tag]).is_ok_and(|o| o.status.success()) {
        return Ok(tag);
    }
    let vendor = orx_vendor_dir();
    if !vendor.is_dir() {
        bail!("orx's crates for its Linux build are not vendored yet: run `sh workers/evaluation/vendor-orx.sh` in MROS's source folder (it uses your local cargo cache, no network)");
    }
    let context = crate::paths::data_dir().join("evaluations/orx-build");
    if context.exists() {
        std::fs::remove_dir_all(&context)?;
    }
    let crate_dir = context.join("workers/evaluation/orx");
    std::fs::create_dir_all(crate_dir.join(".cargo"))?;
    std::fs::create_dir_all(context.join("src"))?;
    std::fs::write(context.join("Dockerfile.orx"), DOCKERFILE_ORX)?;
    std::fs::write(context.join("src/orx.rs"), ORX_RS)?;
    for (name, text) in [("Cargo.toml", ORX_TOML), ("Cargo.lock", ORX_LOCK), ("main.rs", ORX_MAIN), (".cargo/config.toml", ORX_CARGO_CONFIG)] {
        std::fs::write(crate_dir.join(name), text)?;
    }
    copy_tree(&vendor, &crate_dir.join("vendor"))?;
    let out = docker(&["build", "-q", "--network", "none", "-f", &context.join("Dockerfile.orx").to_string_lossy(), "-t", &tag, &context.to_string_lossy()]);
    let _ = std::fs::remove_dir_all(&context);
    // The build stage's image is left untagged: only MROS's own, by its label, are removed.
    let _ = docker(&["image", "prune", "-f", "--filter", "label=mros.build=orx-stage"]);
    let out = out?;
    if !out.status.success() {
        bail!("orx's Linux build failed: {}", tail(&out.stderr));
    }
    Ok(tag)
}

/// One image build at a time in this MROS: two rollouts starting together on a missing image
/// would otherwise share, and remove, the same build folders.
fn build_lock() -> &'static Mutex<()> {
    static L: OnceLock<Mutex<()>> = OnceLock::new();
    L.get_or_init(|| Mutex::new(()))
}

/// Builds the image in the Colima VM unless it is there, from OpenCode's build checked
/// against its published checksum, and `orx`'s (`ensure_orx_image`). Installing the image's
/// packages is the only step with network access. A second caller waits for the first build,
/// then finds the image.
pub fn ensure_image() -> Result<String> {
    let _one = build_lock().lock().unwrap_or_else(|e| e.into_inner());
    let tag = image_tag();
    if docker(&["image", "inspect", &tag]).is_ok_and(|o| o.status.success()) {
        return Ok(tag);
    }
    let orx = ensure_orx_image()?;
    let tarball = tools_dir().join(OPENCODE_LINUX_FILE);
    let found = sha256_file(&tarball)?;
    if found != OPENCODE_LINUX_SHA256 {
        bail!("{} does not match OpenCode {OPENCODE_VERSION}'s published checksum ({found})", tarball.display());
    }
    let context = crate::paths::data_dir().join("evaluations/image");
    std::fs::create_dir_all(&context)?;
    std::fs::write(context.join("Dockerfile"), DOCKERFILE)?;
    std::fs::copy(&tarball, context.join(OPENCODE_LINUX_FILE))?;
    let out = docker(&["build", "-q", "--build-arg", &format!("ORX_IMAGE={orx}"), "-t", &tag, &context.to_string_lossy()]);
    let _ = std::fs::remove_file(context.join(OPENCODE_LINUX_FILE));
    let out = out?;
    if !out.status.success() {
        bail!("the evaluation image did not build: {}", tail(&out.stderr));
    }
    Ok(tag)
}

/// What an image holds, as it reports itself: what `docs/EVALUATION.md` records.
pub fn versions(tag: &str) -> Result<Value> {
    // OpenCode writes its log even for `--version`: it gets a home in the container's /tmp.
    let script = concat!(
        "echo \"python=$(python3 --version 2>&1)\"; echo \"git=$(git --version 2>&1)\"; echo \"zsh=$(zsh --version 2>&1)\"; ",
        "echo \"opencode=$(HOME=/tmp/h XDG_DATA_HOME=/tmp/h XDG_STATE_HOME=/tmp/h XDG_CACHE_HOME=/tmp/h XDG_CONFIG_HOME=/tmp/h /opt/opencode/opencode --version 2>&1 | tail -1)\"; ",
        "echo \"debian=$(cat /etc/debian_version)\"; echo \"platform=$(uname -sm)\"",
    );
    let out = docker(&["run", "--rm", "--network", "none", "--cap-drop", "ALL", "--user", "10001:10001", tag, "sh", "-c", script])?;
    if !out.status.success() {
        bail!("the image did not report its versions: {}", tail(&out.stderr));
    }
    let found: serde_json::Map<String, Value> = String::from_utf8_lossy(&out.stdout).lines().filter_map(|l| l.split_once('=')).map(|(k, v)| (k.trim().to_string(), json!(v.trim()))).collect();
    Ok(Value::Object(found))
}

/// One turn to evaluate.
pub struct Rollout<'a> {
    /// Names its folder and its containers.
    pub id: &'a str,
    pub version: Option<&'a str>,
    /// A harness given as its OpenCode tree instead of `version` (R1.4: an improvement run's
    /// candidate, checked as data before it gets here).
    pub harness: Option<crate::harness_registry::Tree>,
    pub purpose: &'a str,
    /// `provider/model`.
    pub model: &'a str,
    pub title: &'a str,
    pub objective: &'a str,
    /// The ticket's OpenCode session, and the ticket and assignment production's turn had. The
    /// rollout starts from that assignment's snapshot: its input, workspace and run outputs, and
    /// for a turn that continues the session, the session's store as the turn began it.
    pub session_id: &'a str,
    pub ticket_id: &'a str,
    pub assignment_id: &'a str,
    /// The approval its model calls are made under: they are metered and capped as its are.
    pub approval: &'a Approval,
    /// A role's gateway token to make its model calls with (R1.4: an improvement run's executor
    /// or evaluation, held to its share of the money); None: a grant for this rollout only.
    pub grant: Option<&'a str>,
    pub timeout: Duration,
}

pub struct Outcome {
    pub exit: i32,
    pub timed_out: bool,
    /// OpenCode's stream, one JSON object a line.
    pub events: Vec<String>,
    /// Holds `in/` (what MROS wrote) and `out/` (what came back, the workspace as a tar).
    pub dir: PathBuf,
    pub image: String,
    /// The evaluation API's record of the rollout: each request its `orx` made and the answer it
    /// got, the changes it refused, and the literature it had no recorded answer for. Also in
    /// `out/evaluation-api.json`.
    pub evaluation_api: Value,
    /// What the agent made that production's sandbox would have refused it: a runtime's
    /// configuration or an instruction file in its workspace (`snapshots::hidden_in`). The
    /// rollout started with none, and a container can't refuse them, so they are reported.
    pub hidden_made: Vec<String>,
}

/// Removes a file when dropped: the env file holds the rollout's gateway token.
struct Remove(PathBuf);

impl Drop for Remove {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// Revokes the rollout's gateway grant when dropped, however the rollout ended.
struct Revoke<'a>(&'a Shared, String);

impl Drop for Revoke<'_> {
    fn drop(&mut self) {
        crate::gateway::revoke_for_run(self.0, &self.1);
    }
}

/// Disarms the rollout's evaluation API token when dropped, however the rollout ended.
struct Disarm(Option<String>);

impl Disarm {
    /// Disarms it now: what it recorded.
    fn record(mut self) -> Value {
        self.0.take().map(|id| crate::evaluation_api::disarm(&id)).unwrap_or(Value::Null)
    }
}

impl Drop for Disarm {
    fn drop(&mut self) {
        if let Some(id) = self.0.take() {
            crate::evaluation_api::disarm(&id);
        }
    }
}

/// Runs `r` in its own container and waits for it.
pub async fn rollout(state: &Shared, r: Rollout<'_>) -> Result<Outcome> {
    if r.id.is_empty() || r.id.len() > 40 || !r.id.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-') {
        bail!("a rollout's id is 1 to 40 letters, digits, '_' or '-'");
    }
    if state.agent_port == OPENCODE_PORT {
        bail!("the agent API's port is {OPENCODE_PORT}, OpenCode's in the container: restart MROS for another");
    }
    let dir = crate::paths::data_dir().join("evaluations/rollouts").join(r.id);
    if dir.exists() {
        bail!("rollout {} already ran", r.id);
    }
    std::fs::create_dir_all(dir.join("in"))?;
    // What the turn started from, from its snapshot: refused unless it can be an evaluation task.
    let objects = dir.join("in/objects");
    let start = match crate::snapshots::start_of(state, r.assignment_id, &objects).await {
        Ok(start) => start,
        Err(e) => {
            if objects.exists() {
                let _ = std::fs::remove_dir_all(&objects);
            }
            return Err(e);
        }
    };
    let image = tokio::task::spawn_blocking(ensure_image).await??;
    let folders = Folders::container();
    let s = match &r.harness {
        Some(tree) => opencode::session_of_tree(Some(tree.clone()), r.purpose, Some(r.model), &folders.place(), r.session_id)?,
        None => opencode::session(state, r.version, r.purpose, Some(r.model), &folders.place(), r.session_id)?,
    };
    write_work_tar(&dir.join("in/work.tar"), &folders, &s.files, &start)?;
    let resumed = start.resumes.is_some();
    drop(start);
    if objects.exists() {
        std::fs::remove_dir_all(&objects)?;
    }
    std::fs::write(dir.join("in/message.txt"), crate::runtimes::opening_text(r.title, r.objective, &folders.input(), &folders.workspace, resumed))?;
    let scripts = dir.join("scripts");
    std::fs::create_dir_all(&scripts)?;
    std::fs::write(scripts.join("run-rollout.sh"), RUN_ROLLOUT)?;
    std::fs::write(scripts.join("relay.py"), RELAY)?;
    // Model access: a grant for this rollout only, under its approval.
    let (def, _) = opencode::model_of(Some(r.model))?;
    let (token, revoke) = match r.grant {
        Some(token) => (token.to_string(), None),
        None => {
            let grant_run = format!("evaluation-{}", r.id);
            let (_, token) = crate::gateway::issue(state, r.approval, Some(&grant_run), "agent", def.id, std::slice::from_ref(&s.model), s.max_output, None, r.timeout + Duration::from_secs(120))?;
            (token, Some(Revoke(state, grant_run)))
        }
    };
    // `orx`'s answers: the evaluation API, on this turn's snapshot, at the container's folders.
    let agent_token = crate::evaluation_api::arm(state, r.id, r.assignment_id, &folders.workspace.display().to_string(), &folders.outputs.display().to_string())?;
    let disarm = Disarm(Some(r.id.to_string()));
    let evaluation_port = crate::evaluation_api::port(state).await?;
    let env = environment(&folders, &s.env, &token, (state.agent_port, &agent_token), r.ticket_id, r.assignment_id)?;
    let env_file = dir.join("in/env");
    let remove = Remove(env_file.clone());
    write_private(&env_file, env.iter().map(|(k, v)| format!("{k}={v}\n")).collect::<String>().as_bytes())?;
    let run = tokio::process::Command::new("/bin/sh")
        .arg(scripts.join("run-rollout.sh"))
        .arg(state.gateway_port.to_string())
        .arg(&image)
        .arg(&dir)
        .arg(r.timeout.as_secs().max(1).to_string())
        .arg(evaluation_port.to_string())
        .arg(state.agent_port.to_string())
        .stdin(std::process::Stdio::null())
        .kill_on_drop(true)
        .output()
        .await;
    drop(remove);
    drop(revoke);
    let evaluation_api = disarm.record();
    let run = run?;
    std::fs::create_dir_all(dir.join("out"))?;
    std::fs::write(dir.join("out/evaluation-api.json"), serde_json::to_vec_pretty(&evaluation_api)?)?;
    let Some(exit) = std::fs::read_to_string(dir.join("out/exit-code")).ok().and_then(|c| c.trim().parse().ok()) else {
        bail!("the rollout did not run: {}", tail(&run.stderr));
    };
    let events = std::fs::read_to_string(dir.join("out/events.jsonl")).unwrap_or_default().lines().map(String::from).collect();
    let hidden_made = made_hidden(&dir.join("out/workspace.tar"));
    Ok(Outcome { exit, timed_out: dir.join("out/timed-out").exists(), events, dir, image, evaluation_api, hidden_made })
}

/// What in the workspace a rollout handed back (`out/workspace.tar`, read, never unpacked)
/// production's sandbox hides (`snapshots::hidden_in`). The rollout started with none of it, so
/// the agent made it.
fn made_hidden(tar_path: &Path) -> Vec<String> {
    let Ok(file) = std::fs::File::open(tar_path) else { return vec![] };
    let mut archive = tar::Archive::new(file);
    let unread = || vec!["(the workspace it handed back could not be read whole)".to_string()];
    let Ok(entries) = archive.entries() else { return unread() };
    let mut paths = vec![];
    for e in entries {
        let Ok(path) = e.and_then(|e| e.path().map(|p| p.display().to_string())) else { return unread() };
        if let Some(rel) = path.strip_prefix("workspace/").map(|r| r.trim_end_matches('/')).filter(|r| !r.is_empty()) {
            paths.push(rel.to_string());
        }
    }
    crate::snapshots::hidden_in(&paths)
}

/// MROS's git configuration for the container: production's, and `safe.directory` for the
/// workspace. Git refuses a repository whose folder isn't the user's own, and here the workspace
/// and its `.git` belong to `READ_ONLY`, so the agent can't swap them (`workspace_owner`).
fn container_gitconfig(workspace: &Path) -> String {
    format!("{}[safe]\n\tdirectory = {}\n", crate::engine::supervise::GITCONFIG, workspace.display())
}

/// Who owns `rel` (a path in the workspace; "" for the workspace itself) in the container, and
/// its mode where that decides it. Production's sandbox protects a workspace's `.git` as an
/// entry, its configuration, hooks and `info`, and its objects' alternates (`sandbox.rs`). Here
/// they belong to `READ_ONLY`, in sticky folders, so the agent can add to them but can't replace,
/// rename or remove what isn't its own. An empty `alternates` stands in for none, so the agent
/// can't make one. Everything else is the agent's.
fn workspace_owner(rel: &str) -> (u64, Option<u32>) {
    match rel {
        "" | ".git" | ".git/objects/info" => (READ_ONLY, Some(0o1777)),
        ".git/config" | ".git/objects/info/alternates" => (READ_ONLY, Some(0o644)),
        _ if [".git/hooks", ".git/info"].iter().any(|d| rel == *d || rel.starts_with(&format!("{d}/"))) => (READ_ONLY, None),
        _ => (AGENT, None),
    }
}

/// A file only you can read.
fn write_private(path: &Path, bytes: &[u8]) -> Result<()> {
    use std::os::unix::fs::OpenOptionsExt;
    let mut f = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(path)?;
    f.write_all(bytes)?;
    Ok(())
}

/// The variables production's assignment gets (`supervise::base_env`, then the runtime's),
/// at the container's folders. What differs is in `docs/EVALUATION.md`: the command path
/// (the container's tools), the user's name, the locale (one the image has), no egress proxy
/// (evaluation is offline), and the agent token: the evaluation API's, for production's
/// address (`agent`: the agent API's port, and the rollout's token).
fn environment(folders: &Folders, session: &[(String, String)], token: &str, agent: (u16, &str), ticket: &str, assignment: &str) -> Result<Vec<(String, String)>> {
    let mut env: Vec<(String, String)> = folders.confinement().env_offline().into_iter().filter(|(k, _)| !matches!(k.as_str(), "PATH" | "USER" | "LOGNAME" | "LANG" | "LC_ALL")).collect();
    env.push(("PATH".into(), CONTAINER_PATH.into()));
    env.push(("USER".into(), "agent".into()));
    env.push(("LOGNAME".into(), "agent".into()));
    for k in ["LANG", "LC_ALL"] {
        if let Ok(v) = std::env::var(k) {
            env.push((k.into(), if LOCALES.contains(&v.as_str()) { v } else { "C.UTF-8".into() }));
        }
    }
    env.extend(session.iter().cloned());
    env.extend([
        ("OPENCODE_SERVER_PASSWORD".to_string(), uuid::Uuid::new_v4().simple().to_string()),
        ("OPENCODE_PORT".to_string(), OPENCODE_PORT.to_string()),
        ("MROS_GATEWAY_TOKEN".to_string(), token.to_string()),
        ("MROS_ASSIGNMENT_ID".to_string(), assignment.to_string()),
        ("MROS_TICKET_ID".to_string(), ticket.to_string()),
        ("MROS_AGENT_URL".to_string(), format!("http://127.0.0.1:{}", agent.0)),
        ("MROS_AGENT_TOKEN".to_string(), agent.1.to_string()),
    ]);
    if env.iter().any(|(k, v)| k.is_empty() || k.contains(['=', '\n', '\r']) || v.contains(['\n', '\r'])) {
        bail!("a variable can't be written to an env file");
    }
    Ok(env)
}

/// A tar MROS writes, each entry owned as it says.
struct WorkTar {
    b: tar::Builder<std::fs::File>,
    now: u64,
    dirs: BTreeSet<String>,
}

impl WorkTar {
    fn header(kind: tar::EntryType, size: u64, mode: u32, uid: u64, mtime: u64) -> tar::Header {
        let mut h = tar::Header::new_gnu();
        h.set_entry_type(kind);
        h.set_size(size);
        h.set_mode(mode);
        h.set_uid(uid);
        h.set_gid(uid);
        h.set_mtime(mtime);
        h
    }

    fn dir(&mut self, name: &str, uid: u64, mode: u32, mtime: u64) -> Result<()> {
        let mut h = Self::header(tar::EntryType::Directory, 0, mode, uid, mtime);
        self.b.append_data(&mut h, format!("{name}/"), std::io::empty())?;
        self.dirs.insert(name.to_string());
        Ok(())
    }

    /// `name`'s parents under `under`, unless they are there already: each owned, with its mode,
    /// as `owner` says of its path below `under` (a folder's mode is 0755 unless it says).
    fn parents(&mut self, under: &str, name: &str, owner: &dyn Fn(&str) -> (u64, Option<u32>)) -> Result<()> {
        let rest = name.strip_prefix(&format!("{under}/")).unwrap_or_default();
        let parts: Vec<&str> = rest.split('/').collect();
        for i in 1..parts.len() {
            let rel = parts[..i].join("/");
            let at = format!("{under}/{rel}");
            if !self.dirs.contains(&at) {
                let (uid, mode) = owner(&rel);
                self.dir(&at, uid, mode.unwrap_or(0o755), self.now)?;
            }
        }
        Ok(())
    }

    fn file(&mut self, name: &str, bytes: &[u8], mode: u32, uid: u64, mtime: u64) -> Result<()> {
        let mut h = Self::header(tar::EntryType::Regular, bytes.len() as u64, mode, uid, mtime);
        self.b.append_data(&mut h, name, bytes)?;
        Ok(())
    }
}

/// The rollout's `/work`, as one tar MROS writes, laid out as the assignment's folders are and
/// owned as production's sandbox allows: what the agent may only read belongs to `READ_ONLY`,
/// the rest to the agent. `docker cp` keeps the ownership (`run-rollout.sh`). What the turn
/// started from (its input, its workspace, its ticket's run outputs) comes from its snapshot,
/// each entry dated when the snapshot was taken.
fn write_work_tar(path: &Path, folders: &Folders, files: &crate::harness_registry::Tree, start: &crate::snapshots::Start) -> Result<()> {
    let now = (start.taken_at / 1000).max(0) as u64;
    let mut t = WorkTar { b: tar::Builder::new(std::fs::File::create(path)?), now, dirs: BTreeSet::new() };
    t.b.follow_symlinks(false);
    let rel = |p: &Path| p.strip_prefix("/work").map(|r| r.display().to_string()).with_context(|| format!("{} is not a container folder", p.display()));
    let place = folders.place();
    let (assignment, config) = (rel(&folders.assignment)?, rel(&place.config_dir)?);
    // Folders in order, parents first, each with its owner: production's sandbox lets the agent
    // write its session store, its temp folder and its cache, and only read the rest.
    let ordered = [
        (rel(&folders.assignment)?, READ_ONLY),
        (rel(&folders.assignment.join("harness"))?, READ_ONLY),
        (config.clone(), READ_ONLY),
        (rel(&folders.state)?, READ_ONLY),
        (rel(&folders.state.join("opencode"))?, READ_ONLY),
        (rel(&place.home)?, READ_ONLY),
        (rel(&place.xdg)?, AGENT),
        (rel(&place.xdg.join("data"))?, AGENT),
        (rel(&place.xdg.join("state"))?, AGENT),
        (rel(&folders.tmp)?, AGENT),
        (rel(&folders.tmp.join("home"))?, AGENT),
        (rel(&place.cache)?, AGENT),
        (rel(folders.empty.parent().context("the empty folder's parent")?)?, READ_ONLY),
        (rel(&folders.empty)?, READ_ONLY),
        (rel(&folders.outputs)?, READ_ONLY),
    ];
    for (name, uid) in ordered {
        t.dir(&name, uid, 0o755, now)?;
    }
    let read_only = |_: &str| (READ_ONLY, None);
    t.file(&format!("{assignment}/input.json"), &start.input, 0o644, READ_ONLY, now)?;
    t.file(&format!("{assignment}/run-opencode.sh"), opencode::RUN.as_bytes(), 0o644, READ_ONLY, now)?;
    t.file(&rel(&folders.gitconfig)?, container_gitconfig(&folders.workspace).as_bytes(), 0o644, READ_ONLY, now)?;
    for (name, bytes) in files {
        crate::runtimes::checked_rel(name)?;
        let full = format!("{config}/{name}");
        t.parents(&config, &full, &read_only)?;
        t.file(&full, bytes, 0o644, READ_ONLY, now)?;
    }
    // The ticket's run outputs, which the agent may only read (the folder is there even when
    // there were none yet, as production makes it).
    if let Some((tree, empty)) = &start.outputs {
        add_tree(&mut t, &rel(&folders.outputs)?, tree, empty, &read_only)?;
    }
    // The ticket's session store as the turn began, rewritten for these folders (R1's session
    // restore): its home only read, its data and state the agent's, as production's sandbox has
    // them.
    if let Some((tree, empty)) = &start.session {
        let owner = |p: &str| if p == "home" || p.starts_with("home/") { (READ_ONLY, None) } else { (AGENT, None) };
        add_tree(&mut t, &rel(&folders.state.join("opencode"))?, tree, empty, &owner)?;
    }
    add_snapshot_workspace(&mut t, &rel(&folders.workspace)?, start)?;
    t.b.finish()?;
    Ok(())
}

/// `tree`'s files and links under `under`, and its empty folders, each owned as `owner` says of
/// its path below `under`: a file's mode as git recorded it unless `owner` decides it.
fn add_tree(t: &mut WorkTar, under: &str, tree: &crate::snapshots::Tree, empty: &[String], owner: &dyn Fn(&str) -> (u64, Option<u32>)) -> Result<()> {
    for f in &tree.files {
        let name = format!("{under}/{}", f.rel);
        t.parents(under, &name, owner)?;
        let (uid, mode) = owner(&f.rel);
        let bytes = tree.bytes(f);
        if f.mode == "120000" {
            let mut h = WorkTar::header(tar::EntryType::Symlink, 0, 0o777, uid, t.now);
            t.b.append_link(&mut h, &name, std::ffi::OsStr::from_bytes(bytes))?;
        } else {
            t.file(&name, bytes, mode.unwrap_or(if f.mode == "100755" { 0o755 } else { 0o644 }), uid, t.now)?;
        }
    }
    for e in empty {
        let name = format!("{under}/{e}");
        t.parents(under, &name, owner)?;
        if !t.dirs.contains(&name) {
            let (uid, mode) = owner(e);
            t.dir(&name, uid, mode.unwrap_or(0o755), t.now)?;
        }
    }
    Ok(())
}

/// The workspace from its snapshot: its files, links and empty folders, and for a clone its
/// `.git`, its own files and its objects as one pack. Owned as `workspace_owner` says.
fn add_snapshot_workspace(t: &mut WorkTar, name: &str, start: &crate::snapshots::Start) -> Result<()> {
    let (uid, mode) = workspace_owner("");
    t.dir(name, uid, mode.unwrap_or(0o755), t.now)?;
    if let Some(g) = &start.git {
        let git = format!("{name}/.git");
        let in_git = |rel: &str| workspace_owner(&format!(".git/{rel}"));
        let (uid, mode) = workspace_owner(".git");
        t.dir(&git, uid, mode.unwrap_or(0o755), t.now)?;
        add_tree(t, &git, &g.meta, &g.empty_folders, &in_git)?;
        for d in ["objects", "objects/info", "objects/pack"] {
            let at = format!("{git}/{d}");
            if !t.dirs.contains(&at) {
                let (uid, mode) = in_git(d);
                t.dir(&at, uid, mode.unwrap_or(0o755), t.now)?;
            }
        }
        let (uid, mode) = in_git("objects/info/alternates");
        t.file(&format!("{git}/objects/info/alternates"), b"", mode.unwrap_or(0o644), uid, t.now)?;
        if let Some((pack_name, pack, idx)) = &g.pack {
            for (path, ext) in [(pack, "pack"), (idx, "idx")] {
                let file = std::fs::File::open(path)?;
                let mut h = WorkTar::header(tar::EntryType::Regular, file.metadata()?.len(), 0o444, AGENT, t.now);
                t.b.append_data(&mut h, format!("{git}/objects/pack/{pack_name}.{ext}"), file)?;
            }
        }
    }
    add_tree(t, name, &start.worktree, &start.empty_folders, &workspace_owner)
}

/// Test builds: a tar of only the workspace `start` holds, as a rollout's has it.
#[cfg(test)]
pub(crate) fn workspace_tar(path: &Path, start: &crate::snapshots::Start) -> Result<()> {
    let mut t = WorkTar { b: tar::Builder::new(std::fs::File::create(path)?), now: (start.taken_at / 1000).max(0) as u64, dirs: BTreeSet::new() };
    t.b.follow_symlinks(false);
    add_snapshot_workspace(&mut t, "workspace", start)?;
    t.b.finish()?;
    Ok(())
}

// ---------- test builds: replaying a ticket's turn, for R1.0's parity tests

fn replays() -> &'static Mutex<HashMap<String, Value>> {
    static R: OnceLock<Mutex<HashMap<String, Value>>> = OnceLock::new();
    R.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Test builds: starts replaying `ticket_id`'s turn (its first, or `assignment_id`) in the
/// container, from its snapshot, under the ticket's own mandate approval (its model calls are
/// metered and capped as the ticket's are). `replay_status` says how it went.
pub fn start_replay(state: &Shared, ticket_id: &str, assignment_id: Option<&str>, id: &str, timeout: Duration) -> Result<()> {
    let (ticket, mandate, first) = state.store.read(|c| {
        let t = crate::engine::verified_ticket(state, c, ticket_id)?;
        let m = crate::engine::verified_mandate(state, c, &t.mandate_id)?;
        let all = crate::engine::db::assignments_of(c, &t.id)?;
        let a = match assignment_id {
            Some(wanted) => all.into_iter().find(|a| a.id == wanted).context("the ticket has no such assignment")?,
            None => all.into_iter().next().context("the ticket has no assignment yet")?,
        };
        let a = crate::engine::verified_assignment(state, c, &a.id)?;
        Ok((t, m, a))
    })?;
    if ticket.runtime != "opencode" {
        bail!("only OpenCode turns can be replayed so far");
    }
    let approval = state.store.get_approval(&mandate.approval_id)?.context("the mandate's approval is missing")?;
    let model = ticket.model.clone().context("the ticket has no model")?;
    {
        let mut all = replays().lock().unwrap();
        if all.contains_key(id) {
            bail!("replay {id} exists");
        }
        all.insert(id.to_string(), json!({ "status": "running" }));
    }
    let (state, id) = (state.clone(), id.to_string());
    tokio::spawn(async move {
        let purpose = crate::runtimes::purpose_for(&ticket);
        let session = opencode::session_of(&ticket.id);
        let r = Rollout {
            id: &id,
            version: first.harness_version_id.as_deref(),
            harness: None,
            grant: None,
            purpose: &purpose,
            model: &model,
            title: &ticket.title,
            objective: &ticket.objective,
            session_id: &session,
            ticket_id: &ticket.id,
            assignment_id: &first.id,
            approval: &approval,
            timeout,
        };
        let result = match rollout(&state, r).await {
            Ok(out) => {
                let versions = tokio::task::spawn_blocking({
                    let image = out.image.clone();
                    move || versions(&image)
                })
                .await
                .map_err(anyhow::Error::from)
                .and_then(|v| v)
                .unwrap_or_else(|e| json!({ "error": format!("{e:#}") }));
                json!({
                    "status": "done", "exit": out.exit, "timedOut": out.timed_out, "events": out.events.len(),
                    "dir": out.dir, "image": out.image, "versions": versions,
                    "substitutions": Folders::of_assignment(&state, &first).substitutions(&Folders::container()),
                    "evaluationApi": {
                        "answers": out.evaluation_api["answers"].as_array().map(Vec::len), "refused": out.evaluation_api["refused"], "unrecorded": out.evaluation_api["unrecorded"],
                    },
                    "hiddenMade": out.hidden_made,
                })
            }
            Err(e) => json!({ "status": "failed", "error": format!("{e:#}") }),
        };
        replays().lock().unwrap().insert(id, result);
    });
    Ok(())
}

pub fn replay_status(id: &str) -> Option<Value> {
    replays().lock().unwrap().get(id).cloned()
}

// ---------- the evaluation container, for a command check (R1.4)

/// A command check's container (R1.4): the copy MROS's checks made of a rollout's working tree
/// (its protected paths put back from its base), run in a fresh container of the evaluation
/// image as the rollout ran: no network, no token, no secret, no folder of this Mac's, as the
/// agent's user, for at most the check's minutes. Its output goes to `log` on this Mac, for
/// you; nothing of it reaches the improver. `label` marks it as its run's, for cleanup.
pub struct CheckContainer {
    pub image: String,
    pub label: String,
}

/// `root`'s folders, files and links (raw, never followed) as a tar under `prefix/`, owned by
/// `uid`, written to `out`.
fn tar_dir_as(root: &Path, prefix: &str, uid: u64, out: &Path) -> Result<()> {
    let mut b = tar::Builder::new(std::fs::File::create(out)?);
    b.follow_symlinks(false);
    let mut stack = vec![(root.to_path_buf(), prefix.to_string())];
    while let Some((dir, name)) = stack.pop() {
        let mut h = tar::Header::new_gnu();
        h.set_entry_type(tar::EntryType::Directory);
        h.set_mode(0o755);
        h.set_uid(uid);
        h.set_gid(uid);
        h.set_size(0);
        b.append_data(&mut h, format!("{name}/"), std::io::empty())?;
        for e in std::fs::read_dir(&dir)? {
            let e = e?;
            let file_name = e.file_name();
            let Some(base) = file_name.to_str() else { bail!("a name in its copy that isn't UTF-8") };
            let path = e.path();
            let rel = format!("{name}/{base}");
            let meta = std::fs::symlink_metadata(&path)?;
            let kind = meta.file_type();
            if kind.is_dir() {
                stack.push((path, rel));
            } else if kind.is_symlink() {
                let target = std::fs::read_link(&path)?;
                let mut h = tar::Header::new_gnu();
                h.set_entry_type(tar::EntryType::Symlink);
                h.set_mode(0o777);
                h.set_uid(uid);
                h.set_gid(uid);
                h.set_size(0);
                b.append_link(&mut h, &rel, &target)?;
            } else if kind.is_file() {
                use std::os::unix::fs::PermissionsExt as _;
                let mut h = tar::Header::new_gnu();
                h.set_entry_type(tar::EntryType::Regular);
                h.set_mode(if meta.permissions().mode() & 0o111 != 0 { 0o755 } else { 0o644 });
                h.set_uid(uid);
                h.set_gid(uid);
                h.set_size(meta.len());
                b.append_data(&mut h, &rel, std::fs::File::open(&path)?)?;
            }
        }
    }
    b.finish()?;
    Ok(())
}

impl crate::checks::Runner for CheckContainer {
    fn run<'a>(&'a self, key: &'a str, copy: &'a Path, command: &'a str, log: &'a Path, limit: Duration, cancel: std::sync::Arc<tokio::sync::Notify>) -> futures::future::BoxFuture<'a, Result<crate::checks::Ran>> {
        Box::pin(async move {
            let name = format!("mros-check-{}", key.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '-' }).collect::<String>());
            let tar = log.with_extension("copy.tar");
            let (copy_dir, tar_path) = (copy.to_path_buf(), tar.clone());
            tokio::task::spawn_blocking(move || tar_dir_as(&copy_dir, "copy", AGENT, &tar_path)).await??;
            let docker = |args: Vec<String>| async move { tokio::process::Command::new("docker").arg("--context").arg("colima").args(&args).stdin(std::process::Stdio::null()).output().await };
            let label = self.label.clone();
            let create: Vec<String> = [
                "create", "--name", &name, "--label", &label, "--label", "mros.check=1", "--network", "none", "--cap-drop", "ALL", "--security-opt", "no-new-privileges",
                "--user", "10001:10001", "--read-only", "--tmpfs", "/tmp:rw,exec,size=1g", "--volume", "/work", "--workdir", "/work/copy",
                "--env", "HOME=/tmp", "--env", "TMPDIR=/tmp", "--env", "LANG=C.UTF-8", "--cpus", "2", "--memory", "3g", "--memory-swap", "3g", "--pids-limit", "1024",
                &self.image, "/bin/sh", "-c", command,
            ]
            .iter()
            .map(|s| s.to_string())
            .collect();
            let created = docker(create).await?;
            let result = async {
                if !created.status.success() {
                    bail!("its container could not be made: {}", tail(&created.stderr));
                }
                let copied = tokio::process::Command::new("docker")
                    .args(["--context", "colima", "cp", "-", &format!("{name}:/work")])
                    .stdin(std::fs::File::open(&tar)?)
                    .output()
                    .await?;
                if !copied.status.success() {
                    bail!("its copy could not be put in its container: {}", tail(&copied.stderr));
                }
                let started = docker(vec!["start".into(), name.clone()]).await?;
                if !started.status.success() {
                    bail!("its container could not start: {}", tail(&started.stderr));
                }
                let deadline = tokio::time::Instant::now() + limit;
                let (mut timed_out, mut cancelled) = (false, false);
                loop {
                    let running = docker(vec!["inspect".into(), "-f".into(), "{{.State.Running}}".into(), name.clone()]).await?;
                    if String::from_utf8_lossy(&running.stdout).trim() != "true" {
                        break;
                    }
                    if tokio::time::Instant::now() >= deadline {
                        timed_out = true;
                    }
                    if !timed_out {
                        tokio::select! {
                            _ = tokio::time::sleep(Duration::from_millis(500)) => {}
                            _ = cancel.notified() => cancelled = true,
                        }
                    }
                    if timed_out || cancelled {
                        let _ = docker(vec!["kill".into(), name.clone()]).await;
                        break;
                    }
                }
                let state = docker(vec!["inspect".into(), "-f".into(), "{{.State.ExitCode}} {{.State.OOMKilled}}".into(), name.clone()]).await?;
                let state = String::from_utf8_lossy(&state.stdout).trim().to_string();
                let (code, oom) = state.split_once(' ').unwrap_or((state.as_str(), "false"));
                let logs = docker(vec!["logs".into(), name.clone()]).await?;
                let mut out = logs.stdout;
                out.extend_from_slice(&logs.stderr);
                std::fs::write(log, &out)?;
                // Ended by MROS (its limit, a cancel) or by the kernel (out of memory): no exit status of its own.
                let exit = if timed_out || cancelled || oom == "true" { None } else { code.parse::<i32>().ok() };
                Ok(crate::checks::Ran { exit, timed_out, cancelled })
            }
            .await;
            let _ = docker(vec!["rm".into(), "-f".into(), "-v".into(), name.clone()]).await;
            let _ = std::fs::remove_file(&tar);
            result
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entries(tar_path: &Path) -> Vec<(String, tar::EntryType, u64, u32)> {
        let mut a = tar::Archive::new(std::fs::File::open(tar_path).unwrap());
        a.entries().unwrap().map(|e| {
            let e = e.unwrap();
            let h = e.header();
            (e.path().unwrap().display().to_string(), h.entry_type(), h.uid().unwrap(), h.mode().unwrap())
        }).collect()
    }

    /// A start as a snapshot gives it: a clone with a file, an executable, a link and an empty
    /// folder, its `.git`'s own files, and its ticket's run outputs.
    fn a_start() -> crate::snapshots::Start {
        use crate::snapshots::{GitStart, Start, Tree};
        Start {
            taken_at: 1_700_000_000_000,
            input: b"{\"a\": 1}\n".to_vec(),
            worktree: Tree::of(&[("100644", "data.csv", b"x,y\n"), ("100755", "train.sh", b"#!/bin/sh\n"), ("120000", "link", b"/Users/someone/elsewhere"), ("100644", "src/model.py", b"print(1)\n")]),
            empty_folders: vec!["results/plots".into()],
            git: Some(GitStart {
                meta: Tree::of(&[("100644", "HEAD", b"ref: refs/heads/main\n"), ("100644", "config", b"[core]\n"), ("100644", "index", b"DIRC"), ("100644", "refs/heads/main", b"0123\n"), ("100755", "hooks/pre-commit.sample", b"#!/bin/sh\n"), ("100644", "info/exclude", b"# x\n"), ("100644", "logs/HEAD", b"x\n")]),
                empty_folders: vec!["refs/tags".into()],
                pack: None,
            }),
            outputs: Some((Tree::of(&[("100644", "run_1/artifacts/plot.png", b"png")]), vec!["run_1/src".into()])),
            resumes: Some("ses_mros1".into()),
            session: Some((Tree::of(&[("100644", "xdg/data/opencode/opencode.db", b"SQLite format 3\0"), ("100644", "xdg/data/opencode/log/opencode.log", b"x\n")]), vec!["home".into()])),
        }
    }

    #[test]
    fn a_rollouts_work_folder_is_owned_as_productions_sandbox_allows() {
        let tmp = tempfile::tempdir().unwrap();
        let files: crate::harness_registry::Tree = [("opencode.json".to_string(), b"{}".to_vec()), ("skills/orx-alpha/SKILL.md".to_string(), b"# alpha".to_vec())].into();
        let out = tmp.path().join("work.tar");
        write_work_tar(&out, &Folders::container(), &files, &a_start()).unwrap();
        let all = entries(&out);
        let find = |name: &str| all.iter().find(|(p, ..)| p.trim_end_matches('/') == name).cloned().unwrap_or_else(|| panic!("{name} in {all:?}"));
        let owner = |name: &str| find(name).2;
        let mode = |name: &str| find(name).3;
        // What the agent may only read: its assignment folder, OpenCode's empty home, MROS's
        // empty folder and git configuration, its ticket's run outputs.
        for name in ["assignment", "assignment/input.json", "assignment/run-opencode.sh", "assignment/harness/opencode", "assignment/harness/opencode/opencode.json", "assignment/harness/opencode/skills/orx-alpha", "assignment/harness/opencode/skills/orx-alpha/SKILL.md", "state", "state/opencode", "state/opencode/home", "engine/empty", "engine/gitconfig", "outputs", "outputs/run_1", "outputs/run_1/artifacts/plot.png", "outputs/run_1/src"] {
            assert_eq!(owner(name), READ_ONLY, "{name}");
        }
        // What it may write: its workspace's files and folders, its session store (the one the
        // turn continued, restored), its temp folder, home and cache.
        for name in ["workspace/data.csv", "workspace/train.sh", "workspace/link", "workspace/src", "workspace/src/model.py", "workspace/results/plots", "workspace/.git/HEAD", "workspace/.git/index", "workspace/.git/refs/heads/main", "workspace/.git/refs/tags", "workspace/.git/logs/HEAD", "workspace/.git/objects", "workspace/.git/objects/pack", "state/opencode/xdg", "state/opencode/xdg/data", "state/opencode/xdg/data/opencode", "state/opencode/xdg/data/opencode/opencode.db", "state/opencode/xdg/data/opencode/log/opencode.log", "tmp", "tmp/home", "tmp/opencode-cache"] {
            assert_eq!(owner(name), AGENT, "{name}");
        }
        assert_eq!(all.iter().filter(|(p, ..)| p.trim_end_matches('/') == "state/opencode/home").count(), 1, "the restored store's home is the one folder, only read");
        // What production protects in a workspace: another user's, in sticky folders, so the
        // agent adds to them but can't swap, rename or remove them.
        for (name, m) in [("workspace", 0o1777), ("workspace/.git", 0o1777), ("workspace/.git/config", 0o644), ("workspace/.git/objects/info", 0o1777), ("workspace/.git/objects/info/alternates", 0o644)] {
            assert_eq!((owner(name), mode(name)), (READ_ONLY, m), "{name}");
        }
        for name in ["workspace/.git/hooks", "workspace/.git/hooks/pre-commit.sample", "workspace/.git/info", "workspace/.git/info/exclude"] {
            assert_eq!(owner(name), READ_ONLY, "{name}");
        }
        assert_eq!((mode("workspace/train.sh"), mode("workspace/data.csv")), (0o755, 0o644), "modes as git recorded them");
        assert_eq!(find("workspace/link").1, tar::EntryType::Symlink, "a link stays a link");
        // The input arrives byte for byte, and git's configuration lets git work in a workspace
        // that isn't the agent's own.
        let read = |name: &str| {
            let mut a = tar::Archive::new(std::fs::File::open(&out).unwrap());
            let mut e = a.entries().unwrap().map(|e| e.unwrap()).find(|e| e.path().unwrap().display().to_string() == name).unwrap();
            let mut bytes = vec![];
            std::io::Read::read_to_end(&mut e, &mut bytes).unwrap();
            bytes
        };
        assert_eq!(read("assignment/input.json"), b"{\"a\": 1}\n");
        assert_eq!(String::from_utf8(read("engine/gitconfig")).unwrap(), format!("{}[safe]\n\tdirectory = /work/workspace\n", crate::engine::supervise::GITCONFIG));
    }

    #[test]
    fn a_rendered_file_outside_the_registrys_rule_is_refused() {
        let tmp = tempfile::tempdir().unwrap();
        for bad in ["../escape", "skills/../../x", "/abs"] {
            let files: crate::harness_registry::Tree = [(bad.to_string(), b"x".to_vec())].into();
            assert!(write_work_tar(&tmp.path().join(format!("{}.tar", bad.len())), &Folders::container(), &files, &a_start()).is_err(), "{bad}");
        }
    }

    #[test]
    fn what_the_agent_made_that_production_hides_is_reported() {
        let tmp = tempfile::tempdir().unwrap();
        let out = tmp.path().join("workspace.tar");
        let mut b = tar::Builder::new(std::fs::File::create(&out).unwrap());
        for (name, bytes) in [("workspace/notes.md", &b"x"[..]), ("workspace/sub/CLAUDE.md", b"y"), ("workspace/.opencode/opencode.json", b"{}"), ("workspace/.git/HEAD", b"ref")] {
            let mut h = tar::Header::new_gnu();
            h.set_size(bytes.len() as u64);
            h.set_mode(0o644);
            h.set_cksum();
            b.append_data(&mut h, name, bytes).unwrap();
        }
        b.finish().unwrap();
        drop(b);
        assert_eq!(made_hidden(&out), vec![".opencode/".to_string(), "sub/CLAUDE.md".to_string()]);
        assert!(made_hidden(&tmp.path().join("none.tar")).is_empty(), "no workspace came back");
    }

    #[test]
    fn a_rollouts_environment_is_productions_at_the_containers_folders() {
        let env = environment(&Folders::container(), &[("OPENCODE_MODEL".into(), "mros-gateway/m".into())], "mros_gw_test", (60008, "mros_ev_test"), "tk_1", "as_1").unwrap();
        let get = |k: &str| env.iter().find(|(x, _)| x == k).map(|(_, v)| v.as_str());
        for (k, v) in [("HOME", "/work/tmp/home"), ("TMPDIR", "/work/tmp"), ("TMPPREFIX", "/work/tmp/zsh"), ("ZDOTDIR", "/work/engine/empty"), ("XDG_CONFIG_HOME", "/work/engine/empty"), ("SHELL", "/bin/zsh"), ("GIT_CONFIG_GLOBAL", "/work/engine/gitconfig"), ("GIT_CONFIG_NOSYSTEM", "1"), ("MPLBACKEND", "Agg"), ("PATH", CONTAINER_PATH), ("USER", "agent"), ("OPENCODE_MODEL", "mros-gateway/m"), ("MROS_GATEWAY_TOKEN", "mros_gw_test"), ("MROS_TICKET_ID", "tk_1"), ("MROS_ASSIGNMENT_ID", "as_1"), ("MROS_AGENT_URL", "http://127.0.0.1:60008"), ("MROS_AGENT_TOKEN", "mros_ev_test"), ("OPENCODE_PORT", "4096")] {
            assert_eq!(get(k), Some(v), "{k}");
        }
        assert!(env.iter().all(|(k, _)| !k.to_ascii_lowercase().contains("proxy")), "evaluation is offline: no egress proxy");
        assert!(environment(&Folders::container(), &[("X".into(), "a\nb".into())], "t", (1, "e"), "tk", "as").is_err(), "a value with a newline would end the env file's line");
    }

    fn locked(lock: &str) -> BTreeSet<(String, String, String)> {
        lock.split("[[package]]").skip(1).map(|block| {
            let field = |k: &str| block.lines().find_map(|l| l.strip_prefix(&format!("{k} = "))).unwrap_or_default().trim_matches('"').to_string();
            (field("name"), field("version"), field("checksum"))
        }).collect()
    }

    #[test]
    fn orx_for_linux_is_built_from_mros_own_source_and_crates() {
        let mros = locked(include_str!("../Cargo.lock"));
        let theirs = locked(ORX_LOCK);
        assert!(theirs.iter().any(|(n, ..)| n == "serde_json"), "{theirs:?}");
        for p in theirs.iter().filter(|(n, ..)| n != "mros-orx") {
            assert!(mros.contains(p), "{p:?} is not one of MROS's own crates");
        }
        // The very file MROS's binary runs as `orx`, not a copy of it.
        assert!(ORX_MAIN.contains("#[path = \"../../../src/orx.rs\"]"));
        assert_eq!(ORX_RS, include_str!("orx.rs"));
        // Anything it is built from changes the image's name, and so the evaluation image's.
        assert!(orx_tag().starts_with("mros-orx:") && image_tag().starts_with("mros-eval:"));
        assert!(ORX_CARGO_CONFIG.contains("replace-with = \"vendored-sources\"") && DOCKERFILE_ORX.contains("--offline") && DOCKERFILE_ORX.contains("--locked"));
    }

    #[test]
    fn substitutions_go_longest_first_and_cover_each_folder() {
        let p = Folders {
            workspace: "/d/engine/workspaces/tk".into(),
            outputs: "/d/engine/run-outputs/tk".into(),
            assignment: "/d/engine/assignments/as".into(),
            state: "/d/engine/state/tk".into(),
            tmp: "/private/tmp/mros-1/x/as".into(),
            empty: "/d/engine/empty".into(),
            gitconfig: "/d/engine/gitconfig".into(),
            gateway: "http://127.0.0.1:9/v1".into(),
        };
        let subs = p.substitutions(&Folders::container());
        assert!(subs.windows(2).all(|w| w[0].0.len() >= w[1].0.len()), "{subs:?}");
        assert!(subs.contains(&("/d/engine/assignments/as".into(), "/work/assignment".into())));
        assert!(subs.contains(&("/d/engine/run-outputs/tk".into(), "/work/outputs".into())));
        assert!(subs.contains(&("http://127.0.0.1:9/v1".into(), "http://gateway:8080/v1".into())));
        // A session's places are the same function of its folders, here and in production.
        let place = Folders::container().place();
        assert_eq!((place.config_dir, place.home, place.xdg, place.cache), ("/work/assignment/harness/opencode".into(), "/work/state/opencode/home".into(), "/work/state/opencode/xdg".into(), "/work/tmp/opencode-cache".into()));
    }
}

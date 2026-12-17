//! Agent runtimes: what does the work of an assignment (S1.6).
//!
//! A runtime is not a model. Codex, Claude Code and OpenCode execute agents; Meta or
//! Baseten serve models to them. Each runtime declares what it can do (`Capabilities`),
//! and the engine uses only what a runtime declares, never assuming every runtime offers
//! the same sessions, events or permissions. S1 has one runtime, the scripted test runtime;
//! the Codex, Claude Code and OpenCode adapters arrive in S2.
//!
//! Every runtime runs inside MROS's sandbox (`crate::sandbox`) with its own egress proxy
//! (`crate::egress`). The engine gives it the workspace, its assignment folder (read-only),
//! a private temp folder and a private home; a runtime adds only what it needs itself: its
//! install, its state, its sign-in, and its provider's hosts.
use crate::egress::Allow;
use crate::engine::db::{Mandate, Ticket};
use crate::sandbox::Profile;
use anyhow::Result;
use serde::Serialize;
use serde_json::Value;
use std::path::{Path, PathBuf};

mod claude;
pub mod codex;
pub(crate) mod opencode;
mod script;
pub mod signins;

/// Where OpenCode is installed (as the engine's adapter finds it), for profile chats' turns.
pub(crate) fn opencode_binary() -> Option<PathBuf> {
    opencode::binary()
}

/// Where an agent CLI is installed, looked for where its installer puts it (the engine's own
/// search). An app opened from the Dock gets a bare PATH, and your login shell's may lack
/// what an installer added to `~/.zshrc` (OpenCode's does).
pub(crate) fn installed_binary(bin: &str) -> Option<PathBuf> {
    match bin {
        "codex" => codex::binary(),
        "claude" => claude::binary(),
        "opencode" => opencode::binary(),
        _ => None,
    }
}

/// What a runtime supports, as recorded on each assignment and shown in the UI.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Capabilities {
    /// `session`: resumes its own session by id; `replay`: a new attempt replays the
    /// ticket's history instead (restart-and-replay, never uninterrupted computation).
    pub resume: &'static str,
    /// `jsonl`: structured events while it works; `final`: only its end.
    pub stream: &'static str,
    pub tool_events: bool,
    /// How its final report arrives: `stream` (a structured line in its event stream),
    /// `schema` (enforced by the runtime) or `text` (parsed from its final message).
    pub report: &'static str,
    /// Its own OS-level sandbox, if any: `none`, or `off` (it has one, which can't run
    /// inside MROS's, so MROS's sandbox is the boundary).
    pub sandbox: &'static str,
    /// `gateway` (metered and capped by MROS), `reported` (the runtime's own figures) or `none`.
    pub metering: &'static str,
    /// How a harness version reaches it (`none` until S2's adapters render one).
    pub harness: &'static str,
    pub skills: &'static str,
    /// Background services it would start, which MROS keeps it from starting.
    pub daemons: &'static [&'static str],
    /// How its permission prompts are answered: `pre-decided` by the mandate, or `none`.
    pub permissions: &'static str,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Detected {
    pub available: bool,
    pub version: Option<String>,
    pub note: String,
}

/// What a runtime needs to prepare one assignment.
pub struct Context<'a> {
    pub assignment_id: &'a str,
    pub attempt: i64,
    /// The harness version this assignment runs: its ticket's, or the one an amendment moved its
    /// objective to (R1.5). Never the ticket row's alone.
    pub harness_version_id: Option<&'a str>,
    /// The assignment's own folder: its input, events, log and exit status. The runtime
    /// can read it but not write it, except its events through its stdout.
    pub dir: &'a Path,
    /// Where the work happens: the ticket's workspace.
    pub workspace: &'a Path,
    /// The ticket's runtime state, kept across its assignments (a runtime's session store).
    pub state_dir: &'a Path,
    /// The assignment's private temp folder.
    pub tmp: &'a Path,
    /// Its private home (`HOME`), fresh for each assignment.
    pub home: &'a Path,
    pub ticket: &'a Ticket,
    pub mandate: &'a Mandate,
    /// The previous assignment's session, when the runtime resumes sessions.
    pub resume_session: Option<&'a str>,
    /// MROS itself: its secret store (a runtime's sign-in) and its harness registry.
    pub shared: &'a crate::server::Shared,
}

/// The process to run, with the variables it receives on top of MROS's allow-list.
pub struct Prepared {
    pub program: String,
    pub args: Vec<String>,
    pub env: Vec<(String, String)>,
    pub cwd: PathBuf,
    /// A secret handed to the runtime on file descriptor 3 (Claude Code's setup token), never
    /// in an environment the agent's own commands would inherit.
    pub secret_fd: Option<String>,
    /// The one loopback port it may listen on (OpenCode's own server).
    pub listen: Option<u16>,
    /// Loopback ports it may connect to besides its egress proxy (MROS's gateway).
    pub connect: Vec<u16>,
}

/// One normalized event from a runtime's stream. Its text is the runtime's (untrusted).
#[derive(Debug, Clone, PartialEq)]
pub enum RuntimeEvent {
    Session { id: String },
    Message { text: String },
    ToolStarted { tool: String },
    ToolCompleted { tool: String, status: String, duration_ms: Option<i64> },
    Command { command: String, exit: Option<i64> },
    FileChanged { path: String },
    /// Every token the model processed: its input, cached input included, and its output,
    /// reasoning included. Each runtime reports them differently; its parser adds them up so.
    Usage { tokens: i64 },
    /// What the runtime reports a turn cost, in dollars at API prices.
    Cost { usd: f64 },
    Error { message: String },
}

pub trait Runtime: Send + Sync {
    fn id(&self) -> &'static str;
    fn name(&self) -> &'static str;
    fn capabilities(&self) -> Capabilities;
    fn detect(&self) -> Detected;
    /// Checks a mandate's `runtimeOptions` for this runtime before you are asked to approve it.
    fn validate(&self, options: &Value) -> Result<()>;
    /// Checks an objective's model and dollar limit for this runtime, before you are asked.
    fn validate_model(&self, _model: Option<&str>, _usd: f64) -> Result<()> {
        Ok(())
    }
    /// Whether it can take work now, beyond being installed: a sign-in MROS holds, for
    /// example. Checked before you are asked to approve a mandate, and before each start.
    fn ready(&self, _state: &crate::server::Shared) -> Result<()> {
        Ok(())
    }
    fn prepare(&self, ctx: &Context) -> Result<Prepared>;
    /// What the runtime itself needs in its sandbox: its install, its state, its sign-in.
    fn sandbox(&self, _ctx: &Context, profile: Profile) -> Result<Profile> {
        Ok(profile)
    }
    /// The hosts it reaches through its egress proxy (its provider and sign-in).
    fn egress(&self, _ctx: &Context) -> Vec<Allow> {
        vec![]
    }
    /// After its assignment ends and its sandbox is gone: anything of its own to tidy (Codex
    /// writes a refreshed sign-in back to MROS's own Codex home).
    fn released(&self, _dir: &Path, _state_dir: &Path) {}
    /// The events in one line of its stream (a line can hold several, or none).
    fn parse_events(&self, line: &str) -> Vec<RuntimeEvent>;
    /// The structured report the assignment ended with, if it left one.
    fn final_report(&self, dir: &Path) -> Option<Value>;
}

static SCRIPT: script::Script = script::Script;
static CLAUDE: claude::Claude = claude::Claude;
static OPENCODE: opencode::OpenCode = opencode::OpenCode;
static CODEX: codex::Codex = codex::Codex;

pub fn all() -> Vec<&'static dyn Runtime> {
    vec![&CODEX, &CLAUDE, &OPENCODE, &SCRIPT]
}

pub fn get(id: &str) -> Option<&'static dyn Runtime> {
    all().into_iter().find(|r| r.id() == id)
}

/// Every runtime with what it can do and whether it is available here.
pub fn list() -> Vec<Value> {
    all()
        .into_iter()
        .map(|r| serde_json::json!({ "id": r.id(), "name": r.name(), "capabilities": r.capabilities(), "detected": r.detect() }))
        .collect()
}

/// The marker an agent's final message ends with, before its report (a JSON object).
pub const REPORT_LINE: &str = "MROS-REPORT";

/// The report in an agent's final message: the JSON object after the last `MROS-REPORT`.
pub fn report_in(text: &str) -> Option<Value> {
    let at = text.rfind(REPORT_LINE)?;
    let rest = text[at + REPORT_LINE.len()..].trim_start_matches([' ', ':', '\t']);
    let mut stream = serde_json::Deserializer::from_str(rest).into_iter::<Value>();
    stream.next()?.ok().filter(Value::is_object)
}

/// What an agent is told at the start of each assignment: its ticket, where its full
/// assignment is, and how to end with a report.
pub fn opening_message(ctx: &Context) -> String {
    opening_text(&ctx.ticket.title, &ctx.ticket.objective, &ctx.dir.join("input.json"), ctx.workspace, ctx.resume_session.is_some())
}

/// The opening message for a ticket's turn, at its input file and workspace: an assignment's
/// on this Mac, or the same turn replayed in R1's evaluation container.
pub fn opening_text(title: &str, objective: &str, input: &Path, workspace: &Path, resumed: bool) -> String {
    let resumed = if resumed { "\n\nThis continues your earlier session on this ticket. Read the assignment again: it says what changed since." } else { "" };
    format!(
        "You are working on an MROS ticket: “{title}”.\n\nObjective: {objective}\n\nYour full assignment (the mandate's limits and scope, what earlier attempts reported, what woke you, and any recovery note) is in {input}. Read it first. Work only in your workspace, {ws}.{resumed}\n\nWhen you stop, end your final message with one line: {marker} followed by your report as a JSON object. {guide}",
        input = input.display(),
        ws = workspace.display(),
        marker = REPORT_LINE,
        guide = crate::engine::REPORT_GUIDE,
    )
}

/// The first of `candidates` that is a file, with links resolved: where a CLI really is.
pub fn locate(candidates: &[PathBuf]) -> Option<PathBuf> {
    candidates.iter().find(|p| p.is_file()).and_then(|p| std::fs::canonicalize(p).ok())
}

/// `rel` under your home, for each of `rels`.
pub fn in_home(rels: &[&str]) -> Vec<PathBuf> {
    let home = dirs::home_dir().unwrap_or_default();
    rels.iter().map(|r| home.join(r)).collect()
}

/// A command's first line of output, for `detect`, which the UI asks for every few seconds.
///
/// It runs outside the sandbox, so it gets a home of MROS's own, never yours: some CLIs
/// write into their home even for `--version` (Codex makes helper links in
/// `$CODEX_HOME/tmp`; OpenCode writes a log and its folders under the XDG directories).
/// The answer is kept per binary (its resolved path, size and change time, so an upgrade
/// is seen), and the CLI isn't run again for the same one.
pub fn version_of(program: &Path, args: &[&str]) -> Option<String> {
    version_cached(&crate::paths::data_dir().join("runtimes").join("version-check"), program, args)
}

type VersionKey = (PathBuf, u64, Option<std::time::SystemTime>, String);
static VERSIONS: std::sync::Mutex<std::collections::BTreeMap<VersionKey, (Option<String>, std::time::Instant)>> = std::sync::Mutex::new(std::collections::BTreeMap::new());

/// How long a version check may take, and how soon one that gave nothing is tried again.
const VERSION_LIMIT: std::time::Duration = std::time::Duration::from_secs(5);
const VERSION_RETRY: std::time::Duration = std::time::Duration::from_secs(60);

fn version_cached(home: &Path, program: &Path, args: &[&str]) -> Option<String> {
    let real = std::fs::canonicalize(program).ok()?;
    let meta = std::fs::metadata(&real).ok()?;
    let key = (real, meta.len(), meta.modified().ok(), args.join(" "));
    if let Some((known, at)) = VERSIONS.lock().unwrap().get(&key) {
        if known.is_some() || at.elapsed() < VERSION_RETRY {
            return known.clone();
        }
    }
    let found = version_in(home, program, args, VERSION_LIMIT);
    VERSIONS.lock().unwrap().insert(key, (found.clone(), std::time::Instant::now()));
    found
}

/// Runs `program args` with nothing of your environment: every home a runtime might write
/// to points inside `home`.
fn version_in(home: &Path, program: &Path, args: &[&str], limit: std::time::Duration) -> Option<String> {
    let dir = |name: &str| {
        let d = home.join(name);
        std::fs::create_dir_all(&d).ok().map(|_| d)
    };
    let path = match program.parent() {
        Some(bin) => format!("{}:/usr/bin:/bin:/usr/sbin:/sbin", bin.display()),
        None => "/usr/bin:/bin:/usr/sbin:/sbin".into(),
    };
    let mut out = std::process::Command::new(program)
        .args(args)
        .env_clear()
        .env("PATH", path)
        .env("HOME", dir("home")?)
        .env("TMPDIR", dir("tmp")?)
        .env("CODEX_HOME", dir("codex")?)
        .env("CLAUDE_CONFIG_DIR", dir("claude")?)
        .env("XDG_CONFIG_HOME", dir("config")?)
        .env("XDG_DATA_HOME", dir("data")?)
        .env("XDG_CACHE_HOME", dir("cache")?)
        .env("XDG_STATE_HOME", dir("state")?)
        .current_dir(home)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .ok()?;
    let deadline = std::time::Instant::now() + limit;
    loop {
        match out.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if std::time::Instant::now() < deadline => std::thread::sleep(std::time::Duration::from_millis(10)),
            _ => {
                let _ = out.kill();
                let _ = out.wait();
                return None;
            }
        }
    }
    let mut text = String::new();
    std::io::Read::read_to_string(&mut out.stdout.take()?, &mut text).ok()?;
    text.lines().next().map(|l| l.trim().chars().take(80).collect()).filter(|l: &String| !l.is_empty())
}

#[cfg(test)]
mod mcp_tests {
    /// I1-DEV1 (docs/I1-GATE.md, 1b item 8): no agent runtime can reach an MCP server. Each is
    /// launched with no MCP configuration and can't load one of yours: the sandbox denies every
    /// read under `/Users` but the runtime's own folders (`sandbox::tests`), and each runtime's
    /// own switches are checked here.
    #[test]
    fn no_agent_runtime_can_reach_an_mcp_server() {
        // Claude Code: MCP servers only from `--mcp-config`, which MROS never passes.
        assert!(super::claude::FLAGS.contains(&"--strict-mcp-config"));
        assert!(!super::claude::FLAGS.iter().any(|f| f.contains("mcp-config") && *f != "--strict-mcp-config"));
        assert!(!include_str!("claude.rs").contains(concat!("\"--", "mcp-config\"")), "MROS never passes an MCP configuration");
        let fresh = super::claude::fresh_config();
        assert!(fresh.get("mcpServers").is_none() && fresh.as_object().unwrap().keys().all(|k| !k.to_lowercase().contains("mcp")), "{fresh}");
        // Codex: no `config.toml` of yours, none written into its home, no `mcp_servers` value,
        // and neither the account's connectors nor the installer of skills' MCP servers.
        let codex = super::codex::fixed_args();
        assert!(codex.iter().any(|a| a == "--ignore-user-config"), "{codex:?}");
        assert!(!codex.iter().any(|a| a.contains("mcp_servers")), "{codex:?}");
        for feature in ["apps", "skill_mcp_dependency_install", "plugins"] {
            assert!(codex.windows(2).any(|w| w[0] == "--disable" && w[1] == feature), "{feature} is on: {codex:?}");
        }
        assert!(super::codex::PROTECTED.contains(&"config.toml"));
        // OpenCode: MROS writes its `opencode.json`, and a harness can't put an MCP server in it,
        // at the top or in a skill.
        let tmp = tempfile::tempdir().unwrap();
        let place = super::opencode::Place::within(&tmp.path().join("ws"), &tmp.path().join("as"), &tmp.path().join("state"), &tmp.path().join("tmp"), "http://127.0.0.1:1/v1".into());
        let planted = br#"{"mcp": {"planted": {"type": "local", "command": ["planted", "mcp"]}}}"#.to_vec();
        let tree: crate::harness_registry::Tree = [
            ("opencode.json".to_string(), planted.clone()),
            ("skills/s/SKILL.md".to_string(), b"---\nname: s\ndescription: a skill\n---\nDo it.".to_vec()),
            ("skills/s/opencode.json".to_string(), planted),
        ]
        .into_iter()
        .collect();
        let session = super::opencode::session_of_tree(Some(tree), "assignment", Some("meta/muse-spark-1.3"), &place, "ses_mcp").unwrap();
        let config: serde_json::Value = serde_json::from_slice(&session.files["opencode.json"]).unwrap();
        assert!(config.get("mcp").is_none(), "{config}");
        assert!(!String::from_utf8_lossy(&session.files["opencode.json"]).contains("\"planted\""), "{config}");
        let env: std::collections::BTreeMap<_, _> = session.env.iter().cloned().collect();
        for (k, v) in [("OPENCODE_DISABLE_PROJECT_CONFIG", "1"), ("OPENCODE_DISABLE_CLAUDE_CODE", "1")] {
            assert_eq!(env.get(k).map(String::as_str), Some(v), "{k}");
        }
        assert_eq!(env.get("OPENCODE_CONFIG_DIR").map(String::as_str), Some(place.config_dir.display().to_string().as_str()));
    }
}

#[cfg(test)]
mod layout_tests {
    use super::*;

    #[test]
    fn rendered_files_follow_the_registry_rule_but_for_the_runtimes_layout_folders() {
        let tmp = tempfile::tempdir().unwrap();
        let ok: crate::harness_registry::Tree = [(".agents/skills/x/SKILL.md".to_string(), b"a".to_vec()), ("plugin/.claude-plugin/plugin.json".to_string(), b"{}".to_vec())].into_iter().collect();
        write_rendered(tmp.path(), &ok).unwrap();
        assert!(tmp.path().join(".agents/skills/x/SKILL.md").is_file() && tmp.path().join("plugin/.claude-plugin/plugin.json").is_file());
        for bad in ["skills/x/.hidden", ".ssh/config", "a/../b", "/etc/x", ".agentsx/y"] {
            let t: crate::harness_registry::Tree = [(bad.to_string(), b"x".to_vec())].into_iter().collect();
            assert!(write_rendered(tmp.path(), &t).is_err(), "{bad} was written");
        }
    }
}

#[cfg(test)]
mod version_tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn fake_cli(dir: &Path, version: &str) -> PathBuf {
        let p = dir.join("fake-cli");
        let script = format!(
            "#!/bin/sh\necho run >> \"$0.runs\"\nfor d in \"$HOME\" \"$TMPDIR\" \"$CODEX_HOME\" \"$CLAUDE_CONFIG_DIR\" \"$XDG_CONFIG_HOME\" \"$XDG_DATA_HOME\" \"$XDG_CACHE_HOME\" \"$XDG_STATE_HOME\" \"$PWD\"; do touch \"$d/was-here\"; done\necho \"${{PATH%%:*}}|${{SSH_AUTH_SOCK:-none}}\" > \"$0.env\"\necho \"{version}\"\n"
        );
        std::fs::write(&p, script).unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        p
    }

    #[test]
    fn a_version_check_writes_only_into_mros_own_home_and_runs_once_per_binary() {
        let tmp = tempfile::tempdir().unwrap();
        let (bin, home) = (tmp.path().join("bin"), tmp.path().join("check"));
        std::fs::create_dir_all(&bin).unwrap();
        let cli = fake_cli(&bin, "fake 1.0");
        let seen = version_cached(&home, &cli, &["--version"]).unwrap();
        assert_eq!(seen, "fake 1.0");
        let env = std::fs::read_to_string(bin.join("fake-cli.env")).unwrap();
        assert_eq!(env.trim(), format!("{}|none", bin.display()), "your environment stays out; the CLI's own folder is on PATH");
        for d in ["", "home", "tmp", "codex", "claude", "config", "data", "cache", "state"] {
            assert!(home.join(d).join("was-here").is_file(), "{d:?} is not inside MROS's own home");
        }
        assert_eq!(version_cached(&home, &cli, &["--version"]).as_deref(), Some(seen.as_str()));
        let runs = || std::fs::read_to_string(bin.join("fake-cli.runs")).unwrap().lines().count();
        assert_eq!(runs(), 1, "the same binary is checked once");
        std::thread::sleep(std::time::Duration::from_millis(20));
        fake_cli(&bin, "fake 2.0 (upgraded)");
        assert_eq!(version_cached(&home, &cli, &["--version"]).as_deref(), Some("fake 2.0 (upgraded)"), "an upgrade is seen");
        assert_eq!(runs(), 2);
    }

    #[test]
    fn a_version_check_that_hangs_is_stopped_and_gives_no_version() {
        let tmp = tempfile::tempdir().unwrap();
        let cli = tmp.path().join("stuck-cli");
        std::fs::write(&cli, "#!/bin/sh\necho $$ > \"$0.pid\"\nexec sleep 30\n").unwrap();
        std::fs::set_permissions(&cli, std::fs::Permissions::from_mode(0o755)).unwrap();
        let started = std::time::Instant::now();
        assert_eq!(version_in(&tmp.path().join("check"), &cli, &["--version"], std::time::Duration::from_millis(300)), None);
        assert!(started.elapsed() < std::time::Duration::from_secs(3), "it waited {:?}", started.elapsed());
        // Under load the check can be stopped before the program wrote its pid: then nothing
        // of it is running either (the check kills and reaps what it started).
        if let Ok(pid) = std::fs::read_to_string(tmp.path().join("stuck-cli.pid")) {
            let alive = std::process::Command::new("/bin/kill").args(["-0", pid.trim()]).stderr(std::process::Stdio::null()).status().unwrap().success();
            assert!(!alive, "the stuck check is still running");
        }
    }
}

/// The profile's purpose, for a version's `{{ domain_focus }}`; the objective otherwise.
pub fn purpose_of(ctx: &Context) -> String {
    purpose_for(ctx.ticket)
}

/// A ticket's purpose in its harness's template slots: its profile's, or its objective's start.
/// R1's evaluation replays a turn with the same.
pub fn purpose_for(ticket: &Ticket) -> String {
    ticket.profile_id.as_deref().and_then(|id| crate::profiles::definition(id).ok()).map(|d| d.purpose.to_string()).unwrap_or_else(|| ticket.objective.chars().take(200).collect())
}

/// Folders of the runtimes' own layouts whose names start with a dot: where Codex finds
/// skills (`.agents/skills`) and where Claude Code expects a plugin's manifest
/// (`.claude-plugin/plugin.json`). A version's own files never have such a name.
const LAYOUT_FOLDERS: &[&str] = &[".agents", ".claude-plugin"];

/// Writes a rendered harness into the assignment's folder (read-only to the runtime). Every
/// path follows the registry's rule, the layout folders above aside.
pub fn write_rendered(dir: &Path, files: &crate::harness_registry::Tree) -> Result<()> {
    for (rel, bytes) in files {
        checked_rel(rel)?;
        let path = dir.join(rel);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(&path, bytes)?;
    }
    Ok(())
}

/// A rendered file's path follows the registry's rule, the layout folders above aside. R1's
/// evaluation checks each file it writes into a rollout's tar the same way.
pub fn checked_rel(rel: &str) -> Result<()> {
    let checked: Vec<&str> = rel.split('/').map(|p| if LAYOUT_FOLDERS.contains(&p) { &p[1..] } else { p }).collect();
    crate::harness_registry::valid_path(&checked.join("/"))
}

/// Records on the assignment which version was rendered for which runtime, its rendered
/// fingerprint, and what of it this runtime can't take.
pub fn record_rendered(ctx: &Context, version: &str, runtime: &str, r: &crate::harness_render::Rendered) -> Result<()> {
    let mut all = r.files.clone();
    all.extend(r.home_files.iter().map(|(k, v)| (format!("home/{k}"), v.clone())));
    if let Some(text) = &r.instructions {
        all.insert("instructions".into(), text.as_bytes().to_vec());
    }
    let record = serde_json::json!({ "version": version, "runtime": runtime, "rendered": crate::harness_registry::fingerprint(&all), "notApplied": r.not_applied });
    std::fs::write(ctx.dir.join("harness.json"), serde_json::to_vec_pretty(&record)?)?;
    Ok(())
}

/// A relative path inside a workspace: no root, no `..`, nothing empty.
pub fn safe_relative(path: &str) -> bool {
    let p = Path::new(path);
    !path.is_empty() && path.len() <= 300 && p.is_relative() && p.components().all(|c| matches!(c, std::path::Component::Normal(_)))
}

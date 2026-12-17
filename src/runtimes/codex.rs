//! Codex as an engine runtime (S2.4), on your ChatGPT plan through a sign-in MROS keeps
//! for itself, never your own `~/.codex`.
//!
//! - **Sign-in:** you sign Codex in once for MROS, into MROS's own Codex home
//!   (`codex login` with `CODEX_HOME` pointing there). Each ticket gets its own Codex home
//!   in MROS's folder, with a copy of that sign-in for each assignment, deleted when it
//!   ends: tickets can't read or change each other's sessions, and nothing of yours (your
//!   history, configuration, skills, global `AGENTS.md`, your own sign-in file) is used.
//!   Codex rewrites its sign-in by renaming a new file over the old one, so a link to your
//!   file would not stay a link. Nothing is ever copied back: the copy is writable from the
//!   sandbox, so its bytes are the agent's. Codex can't refresh inside the sandbox (its
//!   token host, `auth.openai.com`, is not on the list), so when MROS's sign-in ages out
//!   you sign Codex in for MROS again.
//! - **Off:** web search (it runs on OpenAI's side, past the egress proxy), memories, goals,
//!   hooks, plugins, the multi-agent tools and image generation, so nothing an agent leaves
//!   in its ticket's Codex home is loaded by the next attempt.
//! - **Run:** `codex exec --json`, then `codex exec … resume <thread>` on a later attempt;
//!   stdin is `/dev/null`. Your configuration, rules and the workspace's `AGENTS.md` are
//!   off (`--ignore-user-config`, `--ignore-rules`, `project_doc_max_bytes=0`), and so are
//!   login shells and shell snapshots, so no dotfile of yours runs. Its own sandbox can't run
//!   inside MROS's, so it is bypassed, as Codex provides for an outer sandbox.
//! - **Harness:** `harness_render::for_codex`: the instructions as `developer_instructions`,
//!   the skills in the assignment's private home.
//! - **Network:** `chatgpt.com` only, through the egress proxy. Its telemetry is off, and its
//!   other background requests, such as curated skills on GitHub, are refused.
//! - **Report:** the `MROS-REPORT` line of its last message.
use super::{in_home, locate, opening_message, report_in, version_of, Capabilities, Context, Detected, Prepared, Runtime, RuntimeEvent};
use crate::egress::Allow;
use crate::sandbox::{Profile, Rule};
use crate::server::Shared;
use anyhow::{bail, Context as _, Result};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

pub struct Codex;

/// Codex features an assignment runs without (checked with `codex features list`, 0.164).
const FEATURES_OFF: &[&str] = &[
    "shell_snapshot",
    "memories",
    "goals",
    "hooks",
    "plugins",
    "remote_plugin",
    "plugin_sharing",
    "multi_agent",
    "image_generation",
    // On a ChatGPT sign-in, `apps` gives the model the account's connectors (GitHub, Gmail,
    // Drive, Outlook and more: 420 tools in the first live check). They run on OpenAI's side,
    // past MROS's sandbox and proxy, as web search does.
    "apps",
    // Skills found in the account (`skills.list` with a cloud authority), outside the pinned
    // harness; the harness's own skills are files, read from disk.
    "skill_search",
    "skill_mcp_dependency_install",
    "tool_suggest",
    // Driving a browser or the Mac itself, and automations that would outlive the assignment.
    "browser_use",
    "browser_use_external",
    "browser_use_full_cdp_access",
    "browser_annotation_api",
    "in_app_browser",
    "computer_use",
    "in_app_local_automation",
    "daemon_auto_start",
];

/// Configuration for every assignment, each passed as `-c`. Codex refuses a value it can't
/// read, so a mistake here stops the assignment instead of passing unnoticed.
const CONFIG: &[&str] = &[
    "allow_login_shell=false",
    "project_doc_max_bytes=0",
    // It runs on OpenAI's side, past MROS's proxy.
    "web_search=\"disabled\"",
    "cli_auth_credentials_store=\"file\"",
    // Its telemetry, off at your decision (2026-11-03): the first live check sent 618 KB of
    // it to ab.chatgpt.com, whose content MROS can't see.
    "analytics.enabled=false",
    "otel.metrics_exporter=\"none\"",
    "otel.exporter=\"none\"",
    "otel.trace_exporter=\"none\"",
    "otel.log_user_prompt=false",
];

/// Every assignment's fixed arguments: no configuration of yours (`--ignore-user-config`, so no
/// `config.toml` and its MCP servers), MROS's `-c` values, and the features it runs without.
pub(crate) fn fixed_args() -> Vec<String> {
    let mut args: Vec<String> = ["exec", "--json", "--skip-git-repo-check", "--ignore-user-config", "--ignore-rules", "--dangerously-bypass-approvals-and-sandbox"].map(String::from).to_vec();
    for value in CONFIG {
        args.extend(["-c".into(), value.to_string()]);
    }
    for feature in FEATURES_OFF {
        args.extend(["--disable".into(), feature.to_string()]);
    }
    args
}

/// The only host Codex reaches on MROS's sign-in: its model API and sign-in checks.
fn hosts() -> Vec<Allow> {
    vec![Allow::https("chatgpt.com")]
}

/// In a ticket's Codex home: what Codex would load as configuration or instructions.
/// Nothing puts them there, and the sandbox keeps the agent from doing so.
pub(crate) const PROTECTED: &[&str] = &["config.toml", "AGENTS.md", "hooks.json", "skills/", "rules/", "prompts/", "plugins/"];

pub(super) fn binary() -> Option<PathBuf> {
    let mut candidates = in_home(&[".local/bin/codex", ".codex/packages/standalone/current/bin/codex"]);
    candidates.extend(["/opt/homebrew/bin/codex", "/usr/local/bin/codex"].map(PathBuf::from));
    locate(&candidates)
}

/// MROS's own Codex home, where you sign Codex in for MROS.
pub fn master_home() -> PathBuf {
    crate::paths::data_dir().join("runtimes").join("codex")
}

/// What to run in Terminal to sign Codex in for MROS: its sign-in kept as a file in MROS's
/// folder (never in your Keychain, which an assignment's sandbox doesn't reach).
pub fn login_command() -> String {
    let home = master_home();
    format!("mkdir -p \"{0}\" && CODEX_HOME=\"{0}\" codex login -c 'cli_auth_credentials_store=\"file\"'", home.display())
}

/// Debug builds started with `MROS_TEST_RUNTIMES=1` may point it at a local mock model.
fn test_base_url() -> Option<String> {
    (cfg!(debug_assertions) && std::env::var("MROS_TEST_RUNTIMES").as_deref() == Ok("1")).then(|| std::env::var("MROS_TEST_CODEX_BASE_URL").ok()).flatten()
}

fn test_port() -> Option<u16> {
    test_base_url()?.rsplit(':').next()?.split('/').next()?.parse().ok()
}

fn home_of(state_dir: &Path) -> PathBuf {
    state_dir.join("codex")
}

/// A TOML string for `-c key=value` (JSON's escapes are TOML's).
fn toml_string(text: &str) -> String {
    serde_json::to_string(text).unwrap_or_else(|_| "\"\"".into())
}

impl Runtime for Codex {
    fn id(&self) -> &'static str {
        "codex"
    }

    fn name(&self) -> &'static str {
        "Codex"
    }

    fn capabilities(&self) -> Capabilities {
        Capabilities {
            resume: "session",
            stream: "jsonl",
            tool_events: true,
            report: "text",
            sandbox: "off",
            metering: "reported",
            harness: "developer-instructions-and-skills",
            skills: "home",
            daemons: &["codex app-server (never started)"],
            permissions: "pre-decided",
        }
    }

    fn detect(&self) -> Detected {
        match binary() {
            Some(b) => Detected { available: true, version: version_of(&b, &["--version"]), note: "runs on your ChatGPT plan with the sign-in MROS keeps for it".into() },
            None => Detected { available: false, version: None, note: "Codex is not installed (looked in ~/.local/bin, Homebrew)".into() },
        }
    }

    fn validate(&self, options: &Value) -> Result<()> {
        if !(options.is_null() || options.as_object().is_some_and(|o| o.is_empty())) {
            bail!("Codex takes no runtimeOptions");
        }
        Ok(())
    }

    fn ready(&self, _state: &Shared) -> Result<()> {
        if test_base_url().is_some() || master_home().join("auth.json").is_file() {
            return Ok(());
        }
        bail!("Codex needs its own sign-in for MROS, separate from yours: in Terminal, run {} and sign in", login_command())
    }

    fn prepare(&self, ctx: &Context) -> Result<Prepared> {
        let binary = binary().context("Codex is not installed")?;
        let home = home_of(ctx.state_dir);
        std::fs::create_dir_all(&home)?;
        // This assignment's copy of MROS's sign-in; its hash says, afterwards, whether Codex
        // refreshed it.
        if test_base_url().is_none() {
            let master = master_home().join("auth.json");
            let copy = home.join("auth.json");
            std::fs::copy(&master, &copy).context("could not copy MROS's Codex sign-in")?;
            {
                use std::os::unix::fs::PermissionsExt;
                std::fs::set_permissions(&copy, std::fs::Permissions::from_mode(0o600))?;
            }
            let record = json!({ "copied": crate::store::now_ms() });
            std::fs::write(ctx.dir.join("codex-sign-in.json"), serde_json::to_vec(&record)?)?;
        }
        // The harness: instructions as text, skills in the private home.
        let mut instructions = None;
        if let Some(version) = ctx.harness_version_id {
            let tree = crate::profiles::version_tree(ctx.shared, version)?;
            let slots = crate::profiles::template_slots(ctx.workspace, &super::purpose_of(ctx));
            let rendered = crate::harness_render::for_codex(&tree, &slots, &ctx.dir.join("harness"))?;
            super::write_rendered(&ctx.dir.join("harness"), &rendered.files)?;
            super::write_rendered(ctx.home, &rendered.home_files)?;
            super::record_rendered(ctx, version, "codex", &rendered)?;
            instructions = rendered.instructions;
        }
        let mut args = fixed_args();
        if let Some(text) = &instructions {
            args.extend(["-c".into(), format!("developer_instructions={}", toml_string(text))]);
        }
        args.extend(["-C".into(), ctx.workspace.display().to_string()]);
        let mut env = vec![("CODEX_HOME".to_string(), home.display().to_string())];
        if let Some(url) = test_base_url() {
            args.extend(["-c".into(), "model_provider=mros_test".into(), "-c".into(), format!("model_providers.mros_test={{name=\"MROS test\",base_url={},env_key=\"MROS_TEST_CODEX_KEY\",wire_api=\"responses\"}}", toml_string(&format!("{}/v1", url.trim_end_matches('/')))), "-m".into(), "mock-model".into()]);
            env.push(("MROS_TEST_CODEX_KEY".into(), "test-key".into()));
        } else if let Some(model) = ctx.ticket.model.as_deref() {
            args.extend(["-m".into(), model.to_string()]);
        }
        if let Some(thread) = ctx.resume_session {
            args.extend(["resume".into(), thread.to_string()]);
        }
        args.push(opening_message(ctx));
        Ok(Prepared { program: binary.display().to_string(), args, env, cwd: ctx.workspace.to_path_buf(), secret_fd: None, listen: None, connect: test_port().into_iter().collect() })
    }

    fn sandbox(&self, ctx: &Context, profile: Profile) -> Result<Profile> {
        let binary = binary().context("Codex is not installed")?;
        let install = binary.parent().and_then(Path::parent).unwrap_or(&binary).to_path_buf();
        let home = home_of(ctx.state_dir);
        // Its TLS checks certificates through macOS, which needs the trust service (probed:
        // without it, every handshake is abandoned after the server's certificates).
        let mut profile = profile.read(&install).write(&home).certificate_trust(true);
        for rel in PROTECTED {
            profile = profile.protect(match rel.strip_suffix('/') {
                Some(dir) => Rule::Subpath(home.join(dir)),
                None => Rule::Literal(home.join(rel)),
            });
        }
        Ok(profile)
    }

    fn egress(&self, _ctx: &Context) -> Vec<Allow> {
        if test_base_url().is_some() {
            // A test may let it reach a real host through the proxy (TLS inside the sandbox).
            return std::env::var("MROS_TEST_CODEX_EGRESS").map(|h| h.split(',').filter(|h| !h.is_empty()).map(Allow::https).collect()).unwrap_or_default();
        }
        hosts()
    }

    fn released(&self, _dir: &Path, state_dir: &Path) {
        // The assignment's copy of the sign-in goes with it, and nothing of it is copied
        // back: it was writable from the sandbox, so its bytes are the agent's.
        let _ = std::fs::remove_file(home_of(state_dir).join("auth.json"));
    }

    fn parse_events(&self, line: &str) -> Vec<RuntimeEvent> {
        let Ok(v) = serde_json::from_str::<Value>(line) else { return vec![] };
        let item = &v["item"];
        let text = |x: &Value| x.as_str().unwrap_or_default().to_string();
        match (v["type"].as_str().unwrap_or_default(), item["type"].as_str().unwrap_or_default()) {
            ("thread.started", _) => vec![RuntimeEvent::Session { id: text(&v["thread_id"]) }],
            ("item.started", "command_execution") => vec![RuntimeEvent::ToolStarted { tool: "exec_command".into() }],
            ("item.completed", "command_execution") => vec![
                RuntimeEvent::Command { command: text(&item["command"]), exit: item["exit_code"].as_i64() },
                RuntimeEvent::ToolCompleted { tool: "exec_command".into(), status: text(&item["status"]), duration_ms: None },
            ],
            ("item.completed", "agent_message") => vec![RuntimeEvent::Message { text: text(&item["text"]) }],
            // Its own edits (apply_patch): one per file, once applied.
            ("item.completed", "file_change") if item["status"] == "completed" => {
                item["changes"].as_array().into_iter().flatten().filter_map(|c| c["path"].as_str()).map(|p| RuntimeEvent::FileChanged { path: p.to_string() }).collect()
            }
            ("item.completed", "error") => vec![RuntimeEvent::Error { message: text(&item["message"]) }],
            ("turn.completed", _) => {
                let u = &v["usage"];
                // `input_tokens` includes the cached ones, and `output_tokens` the reasoning ones.
                let tokens = ["input_tokens", "output_tokens"].iter().filter_map(|k| u[*k].as_i64()).sum::<i64>();
                if tokens > 0 {
                    vec![RuntimeEvent::Usage { tokens }]
                } else {
                    vec![]
                }
            }
            ("turn.failed", _) | ("error", _) => vec![RuntimeEvent::Error { message: v["error"]["message"].as_str().or(v["message"].as_str()).unwrap_or("Codex reported an error").to_string() }],
            _ => vec![],
        }
    }

    fn final_report(&self, dir: &Path) -> Option<Value> {
        let text = std::fs::read_to_string(dir.join("events.jsonl")).ok()?;
        text.lines()
            .filter_map(|l| serde_json::from_str::<Value>(l).ok())
            .filter(|v| v["type"] == "item.completed" && v["item"]["type"] == "agent_message")
            .filter_map(|v| v["item"]["text"].as_str().map(String::from))
            .collect::<Vec<_>>()
            .iter()
            .rev()
            .find_map(|t| report_in(t))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn its_stream_is_read_into_events_and_its_report_from_its_last_message() {
        assert_eq!(Codex.parse_events(r#"{"type":"thread.started","thread_id":"01a1-thread"}"#), [RuntimeEvent::Session { id: "01a1-thread".into() }]);
        let done = r#"{"type":"item.completed","item":{"id":"item_2","type":"command_execution","command":"/bin/zsh -c 'python3 a.py'","aggregated_output":"","exit_code":0,"status":"completed"}}"#;
        assert_eq!(Codex.parse_events(done), [RuntimeEvent::Command { command: "/bin/zsh -c 'python3 a.py'".into(), exit: Some(0) }, RuntimeEvent::ToolCompleted { tool: "exec_command".into(), status: "completed".into(), duration_ms: None }]);
        let usage = r#"{"type":"turn.completed","usage":{"input_tokens":240,"cached_input_tokens":0,"output_tokens":24,"reasoning_output_tokens":0}}"#;
        assert_eq!(Codex.parse_events(usage), [RuntimeEvent::Usage { tokens: 264 }]);
        let live = r#"{"type":"turn.completed","usage":{"input_tokens":32525,"cached_input_tokens":29568,"cache_write_input_tokens":0,"output_tokens":504,"reasoning_output_tokens":40}}"#;
        assert_eq!(Codex.parse_events(live), [RuntimeEvent::Usage { tokens: 33029 }], "cached input and reasoning are already inside input and output");
        assert_eq!(Codex.parse_events(r#"{"type":"item.completed","item":{"type":"error","message":"Failed to read global AGENTS.md"}}"#), [RuntimeEvent::Error { message: "Failed to read global AGENTS.md".into() }]);
        let edit = r#"{"type":"item.completed","item":{"id":"item_3","type":"file_change","changes":[{"path":"/ws/analysis.py","kind":"add"},{"path":"/ws/notes.md","kind":"update"}],"status":"completed"}}"#;
        assert_eq!(Codex.parse_events(edit), [RuntimeEvent::FileChanged { path: "/ws/analysis.py".into() }, RuntimeEvent::FileChanged { path: "/ws/notes.md".into() }]);
        assert!(Codex.parse_events(&edit.replace("\"completed\"}}", "\"failed\"}}")).is_empty(), "an edit that wasn't applied changed nothing");
        assert!(Codex.parse_events(&edit.replace("item.completed", "item.started").replace("\"completed\"}}", "\"in_progress\"}}")).is_empty());
        let dir = tempfile::tempdir().unwrap();
        let msg = r#"{"type":"item.completed","item":{"type":"agent_message","text":"Done.\nMROS-REPORT {\"kind\": \"ready\", \"summary\": \"wrote a.py\"}"}}"#;
        std::fs::write(dir.path().join("events.jsonl"), format!("{done}\n{msg}\n{usage}\n")).unwrap();
        assert_eq!(Codex.final_report(dir.path()).unwrap()["summary"], "wrote a.py");
    }

    #[test]
    fn its_telemetry_is_off_and_its_host_is_not_on_the_list() {
        for value in ["analytics.enabled=false", "otel.metrics_exporter=\"none\"", "otel.exporter=\"none\"", "otel.trace_exporter=\"none\"", "web_search=\"disabled\""] {
            assert!(CONFIG.contains(&value), "{value} is not set");
        }
        let listed: Vec<String> = hosts().iter().map(|a| a.host.clone()).collect();
        assert_eq!(listed, ["chatgpt.com"]);
    }

    #[test]
    fn what_would_act_past_mros_sandbox_stays_off() {
        // Connectors and web search run on OpenAI's side; cloud skills and plugins sit outside
        // the pinned harness; a browser, the Mac's own UI or a daemon would outlive or escape it.
        for f in ["apps", "skill_search", "tool_suggest", "plugins", "remote_plugin", "browser_use", "browser_use_external", "browser_use_full_cdp_access", "computer_use", "in_app_local_automation", "daemon_auto_start", "multi_agent", "image_generation", "hooks", "memories"] {
            assert!(FEATURES_OFF.contains(&f), "{f} must stay off");
        }
    }

    #[test]
    fn a_tickets_sign_in_copy_is_deleted_and_never_reaches_mros_own() {
        let dir = tempfile::tempdir().unwrap();
        let state_dir = dir.path().join("state/tk_x");
        std::fs::create_dir_all(home_of(&state_dir)).unwrap();
        // As if the agent had rewritten its copy (another account's tokens, say).
        std::fs::write(home_of(&state_dir).join("auth.json"), "{\"tokens\": \"someone else's\"}").unwrap();
        // Compared by hash: a failing assertion must never print a real sign-in.
        let master = master_home().join("auth.json");
        let fingerprint = || std::fs::read(&master).ok().map(|b| crate::gateway::sha256_hex(&b));
        let before = fingerprint();
        Codex.released(dir.path(), &state_dir);
        assert!(!home_of(&state_dir).join("auth.json").exists(), "the copy is deleted");
        assert!(fingerprint() == before, "MROS's own sign-in is untouched");
    }

    #[test]
    fn its_instructions_survive_toml_quoting() {
        let text = "Line \"one\"\n\tTab and back\\slash — and a quote's end";
        let parsed: Value = serde_json::from_str(&toml_string(text)).unwrap();
        assert_eq!(parsed, json!(text));
    }
}

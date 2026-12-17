//! Claude Code as an engine runtime (S2.4), on your Claude subscription through a
//! `claude setup-token` token MROS holds (your decision, 2026-11-03).
//!
//! - **Run:** `claude -p --output-format stream-json`, with `--session-id` for a first
//!   attempt and `--resume` after; stdin is `/dev/null`.
//! - **Sign-in:** the token leaves MROS on file descriptor 3, and a one-line shell inside the
//!   sandbox sets it as `CLAUDE_CODE_OAUTH_TOKEN` on Claude Code alone, the documented way to
//!   give it a setup token. (Claude Code's own descriptor variable,
//!   `CLAUDE_CODE_OAUTH_TOKEN_FILE_DESCRIPTOR`, fills a slot meant for its cloud sessions:
//!   with a real setup token, Anthropic refused it.) Claude Code keeps the variable out of
//!   the environment its tools' commands inherit. Its home is the assignment's private one, and its configuration folder
//!   (`CLAUDE_CONFIG_DIR`) is the ticket's own, in MROS's folder, writable only where its
//!   sessions are: no Keychain, nothing of your `~/.claude`, and nothing an attempt leaves
//!   there for the next.
//! - **Kept out:** `--setting-sources project` (no personal settings, hooks, skills or
//!   memory), `--strict-mcp-config` (no MCP server), and the workspace's own runtime files,
//!   which the sandbox hides. Its own sandbox stays off: MROS's is the boundary.
//! - **Tools:** pre-approved and limited (`--tools`, `--allowedTools`, `dontAsk`): shell
//!   and files, plus skills and subagents when the harness has them. Web tools, scheduling,
//!   worktrees and messaging are left off.
//! - **Harness:** `system-prompt.md` (`--append-system-prompt-file`) and a plugin folder
//!   (`--plugin-dir`) rendered by `harness_render::for_claude`.
//! - **Network:** only `api.anthropic.com` and `platform.claude.com`, through the egress
//!   proxy.
//! - **Report:** the `MROS-REPORT` line of its final message (`result`).
use super::{in_home, locate, opening_message, report_in, version_of, Capabilities, Context, Detected, Prepared, Runtime, RuntimeEvent};
use crate::egress::Allow;
use crate::sandbox::Profile;
use crate::server::Shared;
use anyhow::{bail, Context as _, Result};
use serde_json::Value;
use std::path::{Path, PathBuf};

pub struct Claude;

/// Every assignment's fixed flags. `--strict-mcp-config` with no `--mcp-config`: no MCP server
/// at all, from any configuration file (I1-DEV1); `--setting-sources project`: no settings of
/// yours.
pub(crate) const FLAGS: &[&str] = &["-p", "--output-format", "stream-json", "--verbose", "--permission-mode", "dontAsk", "--permission-prompts", "none", "--strict-mcp-config", "--setting-sources", "project"];

/// The ticket's own `.claude.json`, as MROS writes it: no MCP servers, no updates.
pub(crate) fn fresh_config() -> serde_json::Value {
    serde_json::json!({ "hasCompletedOnboarding": true, "autoUpdates": false })
}

/// Tools an assignment always has.
const TOOLS: &[&str] = &["Bash", "Read", "Write", "Edit", "NotebookEdit"];

pub(super) fn binary() -> Option<PathBuf> {
    let mut candidates = in_home(&[".npm-global/bin/claude", ".local/bin/claude", ".claude/local/claude"]);
    candidates.extend(["/opt/homebrew/bin/claude", "/usr/local/bin/claude"].map(PathBuf::from));
    locate(&candidates)
}

/// The folder its binary lives in, with what that binary loads (a package or a version).
fn install_dir(binary: &Path) -> PathBuf {
    binary.parent().and_then(Path::parent).unwrap_or(binary).to_path_buf()
}

/// Debug builds started with `MROS_TEST_RUNTIMES=1` may point it at a local mock model.
fn test_base_url() -> Option<String> {
    (cfg!(debug_assertions) && std::env::var("MROS_TEST_RUNTIMES").as_deref() == Ok("1")).then(|| std::env::var("MROS_TEST_CLAUDE_BASE_URL").ok()).flatten()
}

fn test_port() -> Option<u16> {
    test_base_url()?.rsplit(':').next()?.trim_end_matches('/').parse().ok()
}

fn token(state: &Shared) -> Result<String> {
    match state.secrets.get(super::signins::CLAUDE_TOKEN).context("MROS's secret store is unavailable")? {
        Some(t) => Ok(t),
        None => bail!("Claude Code needs your setup token: run `claude setup-token` in Terminal and paste the token into the Claude Code sign-in card (Agent Control Center, Tasks)"),
    }
}

/// The harness version's files for Claude Code, written into the assignment's folder.
fn render(ctx: &Context) -> Result<crate::harness_render::Rendered> {
    let harness_dir = ctx.dir.join("harness");
    let Some(version) = ctx.harness_version_id else { return Ok(Default::default()) };
    let tree = crate::profiles::version_tree(ctx.shared, version)?;
    let ctx_slots = crate::profiles::template_slots(ctx.workspace, &super::purpose_of(ctx));
    let rendered = crate::harness_render::for_claude(&tree, &ctx_slots, &harness_dir)?;
    super::write_rendered(&harness_dir, &rendered.files)?;
    super::record_rendered(ctx, version, "claude", &rendered)?;
    Ok(rendered)
}

impl Runtime for Claude {
    fn id(&self) -> &'static str {
        "claude"
    }

    fn name(&self) -> &'static str {
        "Claude Code"
    }

    fn capabilities(&self) -> Capabilities {
        Capabilities {
            resume: "session",
            stream: "jsonl",
            tool_events: true,
            report: "text",
            sandbox: "off",
            metering: "reported",
            harness: "system-prompt-and-plugin",
            skills: "plugin",
            daemons: &[],
            permissions: "pre-decided",
        }
    }

    fn detect(&self) -> Detected {
        match binary() {
            Some(b) => Detected { available: true, version: version_of(&b, &["--version"]), note: "runs on your subscription with the setup token MROS holds".into() },
            None => Detected { available: false, version: None, note: "Claude Code is not installed (looked in ~/.npm-global/bin, ~/.local/bin, Homebrew)".into() },
        }
    }

    fn validate(&self, options: &Value) -> Result<()> {
        if !(options.is_null() || options.as_object().is_some_and(|o| o.is_empty())) {
            bail!("Claude Code takes no runtimeOptions");
        }
        Ok(())
    }

    fn ready(&self, state: &Shared) -> Result<()> {
        token(state).map(|_| ())
    }

    fn prepare(&self, ctx: &Context) -> Result<Prepared> {
        let binary = binary().context("Claude Code is not installed")?;
        // Its configuration folder is the ticket's own: only its sessions there are writable,
        // and its `.claude.json` is MROS's, so nothing an attempt leaves (settings, hooks,
        // skills, plugins, MCP servers) reaches the next.
        let config = ctx.state_dir.join("claude");
        std::fs::create_dir_all(config.join("projects"))?;
        if !config.join(".claude.json").exists() {
            std::fs::write(config.join(".claude.json"), serde_json::to_vec_pretty(&fresh_config())?)?;
        }
        let rendered = render(ctx)?;
        let has = |rel: &str| rendered.files.keys().any(|k| k.starts_with(rel));
        let mut tools: Vec<&str> = TOOLS.to_vec();
        if has("plugin/skills/") {
            tools.push("Skill");
        }
        if has("plugin/agents/") {
            tools.push("Task");
        }
        let tools = tools.join(",");
        let mut args: Vec<String> = FLAGS.iter().map(|f| f.to_string()).collect();
        args.extend(["--tools".into(), tools.clone(), "--allowedTools".into(), tools]);
        if rendered.files.contains_key("system-prompt.md") {
            args.extend(["--append-system-prompt-file".into(), ctx.dir.join("harness/system-prompt.md").display().to_string()]);
        }
        if has("plugin/") {
            args.extend(["--plugin-dir".into(), ctx.dir.join("harness/plugin").display().to_string()]);
        }
        // Its own cap (S2.4): what is left of the mandate's cap on reported cost.
        let limits = crate::engine::Limits::of(ctx.mandate);
        let used = ctx.shared.store.read(|c| crate::engine::db::usage_of_tree(c, &ctx.ticket.root_id, crate::store::now_ms()))?;
        args.extend(["--max-budget-usd".into(), format!("{:.2}", (limits.reported_usd - used.reported_usd).max(0.01))]);
        if let Some(model) = ctx.ticket.model.as_deref().filter(|m| !m.is_empty()) {
            args.extend(["--model".into(), model.to_string()]);
        }
        match ctx.resume_session {
            Some(id) => args.extend(["--resume".into(), id.to_string()]),
            None => args.extend(["--session-id".into(), uuid::Uuid::new_v4().to_string()]),
        }
        args.push(opening_message(ctx));
        // The token, from descriptor 3, set on Claude Code alone; the descriptor is closed for it.
        let mut shim = vec!["-c".to_string(), r#"CLAUDE_CODE_OAUTH_TOKEN="$(cat /dev/fd/3)" exec "$0" "$@" 3<&-"#.to_string(), binary.display().to_string()];
        shim.extend(args);
        let mut env: Vec<(String, String)> = vec![
            ("CLAUDE_CONFIG_DIR".into(), config.display().to_string()),
            ("CLAUDE_CODE_TMPDIR".into(), ctx.tmp.display().to_string()),
            ("DISABLE_TELEMETRY".into(), "1".into()),
            ("DISABLE_ERROR_REPORTING".into(), "1".into()),
            ("DISABLE_AUTOUPDATER".into(), "1".into()),
            ("CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC".into(), "1".into()),
        ];
        if let Some(url) = test_base_url() {
            env.push(("ANTHROPIC_BASE_URL".into(), url));
        }
        Ok(Prepared { program: "/bin/sh".into(), args: shim, env, cwd: ctx.workspace.to_path_buf(), secret_fd: Some(token(ctx.shared)?), listen: None, connect: test_port().into_iter().collect() })
    }

    fn sandbox(&self, ctx: &Context, profile: Profile) -> Result<Profile> {
        let binary = binary().context("Claude Code is not installed")?;
        let config = ctx.state_dir.join("claude");
        Ok(profile.read(&install_dir(&binary)).read(&config).write(&config.join("projects")))
    }

    fn egress(&self, _ctx: &Context) -> Vec<Allow> {
        if test_base_url().is_some() {
            return vec![];
        }
        // The hosts it contacted on your sign-in in S2.0's approved probe.
        vec![Allow::https("api.anthropic.com"), Allow::https("platform.claude.com")]
    }

    fn parse_events(&self, line: &str) -> Vec<RuntimeEvent> {
        let Ok(v) = serde_json::from_str::<Value>(line) else { return vec![] };
        let text = |x: &Value| x.as_str().unwrap_or_default().to_string();
        match v["type"].as_str().unwrap_or_default() {
            "system" if v["subtype"] == "init" => v["session_id"].as_str().map(|id| vec![RuntimeEvent::Session { id: id.to_string() }]).unwrap_or_default(),
            "assistant" => v["message"]["content"]
                .as_array()
                .map(|blocks| {
                    blocks
                        .iter()
                        .filter_map(|b| match b["type"].as_str()? {
                            "text" => Some(RuntimeEvent::Message { text: text(&b["text"]) }),
                            "tool_use" if b["name"] == "Bash" => Some(RuntimeEvent::Command { command: text(&b["input"]["command"]), exit: None }),
                            "tool_use" => Some(RuntimeEvent::ToolStarted { tool: text(&b["name"]) }),
                            _ => None,
                        })
                        .collect()
                })
                .unwrap_or_default(),
            "user" => {
                let results: Vec<&Value> = v["message"]["content"].as_array().into_iter().flatten().filter(|b| b["type"] == "tool_result").collect();
                let mut out: Vec<RuntimeEvent> = results.iter().map(|b| RuntimeEvent::ToolCompleted { tool: "tool".into(), status: if b["is_error"] == true { "error".into() } else { "ok".into() }, duration_ms: None }).collect();
                // A Write or Edit that succeeded says which file it changed (a Read's result
                // names its file only inside `file`).
                let r = &v["tool_use_result"];
                let wrote = r.get("structuredPatch").is_some() || matches!(r["type"].as_str(), Some("create" | "update"));
                if let (Some(path), true, false) = (r["filePath"].as_str(), wrote, results.iter().any(|b| b["is_error"] == true)) {
                    out.push(RuntimeEvent::FileChanged { path: path.to_string() });
                }
                out
            }
            "result" => {
                let mut out = vec![];
                let usage = &v["usage"];
                let tokens = ["input_tokens", "output_tokens", "cache_read_input_tokens", "cache_creation_input_tokens"].iter().filter_map(|k| usage[*k].as_i64()).sum::<i64>();
                if tokens > 0 {
                    out.push(RuntimeEvent::Usage { tokens });
                }
                if let Some(usd) = v["total_cost_usd"].as_f64() {
                    out.push(RuntimeEvent::Cost { usd });
                }
                if v["is_error"] == true {
                    out.push(RuntimeEvent::Error { message: text(&v["result"]).chars().take(300).collect::<String>() + &text(&v["subtype"]) });
                }
                out
            }
            _ => vec![],
        }
    }

    fn final_report(&self, dir: &Path) -> Option<Value> {
        let text = std::fs::read_to_string(dir.join("events.jsonl")).ok()?;
        let lines: Vec<Value> = text.lines().filter_map(|l| serde_json::from_str(l).ok()).collect();
        // The result's text, else the last thing it said.
        lines.iter().rev().find(|v| v["type"] == "result").and_then(|v| v["result"].as_str()).and_then(report_in).or_else(|| {
            lines.iter().rev().filter(|v| v["type"] == "assistant").flat_map(|v| v["message"]["content"].as_array().cloned().unwrap_or_default()).filter_map(|b| b["text"].as_str().map(String::from)).find_map(|t| report_in(&t))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn its_stream_is_read_into_events_and_its_report_from_the_result() {
        let init = r#"{"type":"system","subtype":"init","session_id":"0b1c-uuid","tools":["Bash"]}"#;
        assert_eq!(Claude.parse_events(init), [RuntimeEvent::Session { id: "0b1c-uuid".into() }]);
        let assistant = r#"{"type":"assistant","message":{"content":[{"type":"text","text":"Running it."},{"type":"tool_use","name":"Bash","input":{"command":"python3 a.py"}},{"type":"tool_use","name":"Read","input":{}}]}}"#;
        assert_eq!(Claude.parse_events(assistant), [RuntimeEvent::Message { text: "Running it.".into() }, RuntimeEvent::Command { command: "python3 a.py".into(), exit: None }, RuntimeEvent::ToolStarted { tool: "Read".into() }]);
        let user = r#"{"type":"user","message":{"content":[{"type":"tool_result","is_error":true,"content":"boom"}]}}"#;
        assert_eq!(Claude.parse_events(user), [RuntimeEvent::ToolCompleted { tool: "tool".into(), status: "error".into(), duration_ms: None }]);
        // Shapes from Claude Code 2.1.316's live stream (contents left out).
        let ok = RuntimeEvent::ToolCompleted { tool: "tool".into(), status: "ok".into(), duration_ms: None };
        let wrote = r#"{"type":"user","message":{"content":[{"type":"tool_result","content":"File created"}]},"tool_use_result":{"type":"create","filePath":"/ws/analysis.py","content":"","structuredPatch":[],"originalFile":null,"userModified":false}}"#;
        assert_eq!(Claude.parse_events(wrote), [ok.clone(), RuntimeEvent::FileChanged { path: "/ws/analysis.py".into() }]);
        let edited = r#"{"type":"user","message":{"content":[{"type":"tool_result","content":"updated"}]},"tool_use_result":{"filePath":"/ws/notes.md","oldString":"a","newString":"b","structuredPatch":[]}}"#;
        assert_eq!(Claude.parse_events(edited), [ok.clone(), RuntimeEvent::FileChanged { path: "/ws/notes.md".into() }]);
        let read = r#"{"type":"user","message":{"content":[{"type":"tool_result","content":"..."}]},"tool_use_result":{"type":"text","file":{"filePath":"/ws/input.json"}}}"#;
        assert_eq!(Claude.parse_events(read), [ok.clone()], "reading a file changes nothing");
        let refused = wrote.replace(r#"{"type":"tool_result","content":"File created"}"#, r#"{"type":"tool_result","is_error":true,"content":"denied"}"#);
        assert_eq!(Claude.parse_events(&refused), [RuntimeEvent::ToolCompleted { tool: "tool".into(), status: "error".into(), duration_ms: None }]);
        let result = r#"{"type":"result","subtype":"success","is_error":false,"total_cost_usd":0.021,"usage":{"input_tokens":10,"output_tokens":5},"result":"Done.\nMROS-REPORT {\"kind\": \"ready\", \"summary\": \"wrote a.py\", \"artifacts\": [\"a.py\"]}"}"#;
        assert_eq!(Claude.parse_events(result), [RuntimeEvent::Usage { tokens: 15 }, RuntimeEvent::Cost { usd: 0.021 }]);
        assert!(Claude.parse_events("not json").is_empty());
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("events.jsonl"), format!("{init}\n{assistant}\n{result}\n")).unwrap();
        assert_eq!(Claude.final_report(dir.path()).unwrap()["artifacts"], json!(["a.py"]));
    }
}

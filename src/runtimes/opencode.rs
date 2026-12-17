//! OpenCode as an engine runtime (S2.4), on models reached only through MROS's metered
//! gateway, under the mandate you approved.
//!
//! - **Run:** inside the sandbox, a small MROS script starts `opencode serve` on a port MROS
//!   chose (with a password of its own), runs `opencode run --server … --format json
//!   --session <id>` against it, and stops the server. `run --standalone` can't run in
//!   MROS's sandbox: its private server listens on a random port, which a per-port rule
//!   can't allow (`docs/SUPERAGENT-ADAPTERS.md`).
//! - **Sealed** as H3's chats are: its own configuration folder (the rendered harness), an
//!   empty home for its internal lookups, its data and state in the ticket's folder, and
//!   your project's and Claude Code's configuration, updates, the model list and free models
//!   all off.
//! - **Model access:** a gateway grant for this assignment under the mandate's approval, so
//!   every call is metered and capped by the mandate's dollar limit; revoked when it ends.
//! - **Session:** MROS chooses its id from the ticket, so a later attempt resumes it. Its
//!   cache (tools it downloads and runs) is the assignment's own, and its workspace
//!   snapshots are off.
//! - **Report:** the `MROS-REPORT` line of its last message.
use super::{in_home, locate, opening_message, report_in, version_of, Capabilities, Context, Detected, Prepared, Runtime, RuntimeEvent};
use crate::sandbox::Profile;
use anyhow::{bail, Context as _, Result};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::time::Duration;

pub struct OpenCode;

/// Tools OpenCode offers that an assignment never has: the web, questions to a person who
/// isn't there, and image generation.
const TOOLS_OFF: &[&str] = &["webfetch", "websearch", "question", "experimental_image_generate"];

/// The script that runs it inside the sandbox: `$1` is OpenCode, `$2` the message. R1's
/// evaluation runs the same script in its container.
pub(crate) const RUN: &str = r#"#!/bin/sh
set -u
printf '{"type":"mros-session","id":"%s"}\n' "$OPENCODE_SESSION"
"$1" serve --hostname 127.0.0.1 --port "$OPENCODE_PORT" < /dev/null > "$TMPDIR/opencode-serve.log" 2>&1 &
serve=$!
i=0
until /usr/bin/nc -z 127.0.0.1 "$OPENCODE_PORT" 2>/dev/null; do
  i=$((i + 1))
  if [ "$i" -gt 300 ]; then
    printf '%s\n' '{"type":"error","error":{"message":"the OpenCode server did not start"}}'
    kill "$serve" 2>/dev/null
    exit 70
  fi
  sleep 0.1
done
"$1" run --server "http://127.0.0.1:$OPENCODE_PORT" --format json -m "$OPENCODE_MODEL" --session "$OPENCODE_SESSION" "$2" < /dev/null
code=$?
kill "$serve" 2>/dev/null
wait "$serve" 2>/dev/null
exit "$code"
"#;

pub(super) fn binary() -> Option<PathBuf> {
    let mut candidates = in_home(&[".opencode/bin/opencode", ".local/bin/opencode"]);
    candidates.extend(["/opt/homebrew/bin/opencode", "/usr/local/bin/opencode"].map(PathBuf::from));
    locate(&candidates)
}

/// Where an OpenCode session lives. An assignment's is on this Mac; R1's evaluation renders
/// the same session for a container (`crate::evaluation`), and only these places differ.
pub(crate) struct Place {
    /// Its working folder.
    pub workspace: PathBuf,
    /// Its configuration folder: the rendered harness (`OPENCODE_CONFIG_DIR`).
    pub config_dir: PathBuf,
    /// The empty home OpenCode looks up its own things in (`OPENCODE_TEST_HOME`).
    pub home: PathBuf,
    /// Its data and state (`XDG_DATA_HOME`, `XDG_STATE_HOME` beneath it).
    pub xdg: PathBuf,
    /// Its cache (`XDG_CACHE_HOME`).
    pub cache: PathBuf,
    /// The gateway's base URL, `…/v1`.
    pub gateway: String,
}

impl Place {
    /// The places within an assignment's folders, wherever they are: its workspace; its own
    /// folder (the rendered harness goes in `harness/opencode`); the ticket's state (its
    /// session store and the empty home OpenCode looks things up in); its temp folder (its
    /// cache). A production assignment's are on this Mac; R1's evaluation container has the
    /// same folders at its own paths (`crate::evaluation`), so the two never drift apart.
    pub(crate) fn within(workspace: &Path, assignment: &Path, state: &Path, tmp: &Path, gateway: String) -> Place {
        let own = state.join("opencode");
        Place { workspace: workspace.to_path_buf(), config_dir: assignment.join("harness/opencode"), home: own.join("home"), xdg: own.join("xdg"), cache: tmp.join("opencode-cache"), gateway }
    }
}

/// An OpenCode session rendered for a place: its configuration folder's files
/// (`opencode.json` included), what of the harness it couldn't take, and its sealed
/// variables (without the gateway token, the server's port and its password, which each run
/// gets fresh).
pub(crate) struct Session {
    pub files: crate::harness_registry::Tree,
    pub rendered: crate::harness_render::Rendered,
    pub env: Vec<(String, String)>,
    pub model: String,
    pub max_output: u64,
}

/// The session for `version` (or the runtime's own harness), on `model`, at `place`.
pub(crate) fn session(state: &crate::server::Shared, version: Option<&str>, purpose: &str, model: Option<&str>, place: &Place, session_id: &str) -> Result<Session> {
    let tree = version.map(|v| crate::profiles::version_tree(state, v)).transpose()?;
    session_of_tree(tree, purpose, model, place, session_id)
}

/// The session for a harness given as its OpenCode tree (R1.4: an improvement run's candidate,
/// checked as data), or the runtime's own harness, rendered as a version's is.
pub(crate) fn session_of_tree(tree: Option<crate::harness_registry::Tree>, purpose: &str, model: Option<&str>, place: &Place, session_id: &str) -> Result<Session> {
    let (def, model) = model_of(model)?;
    let (files, rendered) = match tree {
        Some(tree) => {
            let slots = crate::profiles::template_slots(&place.workspace, purpose);
            let not_applied = crate::harness_render::plugins(&tree).iter().map(|p| format!("OpenCode plugin {p}: code that would run inside OpenCode")).collect();
            let without_plugins: crate::harness_registry::Tree = tree.into_iter().filter(|(p, _)| !p.starts_with("plugin/")).collect();
            let files = crate::harness_render::session_files(&without_plugins, &slots, &place.config_dir)?;
            let rendered = crate::harness_render::Rendered { files: files.clone(), not_applied, ..Default::default() };
            (files, rendered)
        }
        None => Default::default(),
    };
    let max_output = max_output_of(def, &model);
    let entry = json!({
        "npm": "@ai-sdk/openai-compatible", "name": "MROS gateway",
        "options": { "baseURL": place.gateway, "apiKey": "{env:MROS_GATEWAY_TOKEN}" },
        "models": { model.clone(): { "name": model.clone(), "tool_call": true, "limit": { "context": def.model(&model).map(|m| m.context).unwrap_or(131_072), "output": max_output } } },
    });
    let mut config = crate::harness_render::config(&place.config_dir, &files, Some(("mros-gateway", entry)), Some(&format!("mros-gateway/{model}")));
    config["permission"] = json!({ "edit": "allow", "bash": "allow", "webfetch": "deny" });
    // Its own git snapshots of the workspace would be another store an attempt leaves
    // behind for the next one; the workspace's own git is the record.
    config["snapshot"] = json!(false);
    config["tools"] = Value::Object(TOOLS_OFF.iter().map(|t| (t.to_string(), json!(false))).collect());
    let mut all = files;
    all.insert("opencode.json".into(), serde_json::to_vec_pretty(&config)?);
    let path = |p: &Path| p.display().to_string();
    let env: Vec<(String, String)> = vec![
        ("OPENCODE_CONFIG_DIR".into(), path(&place.config_dir)),
        ("OPENCODE_TEST_HOME".into(), path(&place.home)),
        ("XDG_DATA_HOME".into(), path(&place.xdg.join("data"))),
        ("XDG_STATE_HOME".into(), path(&place.xdg.join("state"))),
        ("XDG_CACHE_HOME".into(), path(&place.cache)),
        ("OPENCODE_DISABLE_PROJECT_CONFIG".into(), "1".into()),
        ("OPENCODE_DISABLE_CLAUDE_CODE".into(), "1".into()),
        ("OPENCODE_DISABLE_CLAUDE_CODE_SKILLS".into(), "1".into()),
        ("OPENCODE_DISABLE_AUTOUPDATE".into(), "1".into()),
        ("OPENCODE_DISABLE_MODELS_FETCH".into(), "1".into()),
        ("OPENCODE_DISABLE_FREE_MODELS".into(), "1".into()),
        ("OPENCODE_MODEL".into(), format!("mros-gateway/{model}")),
        ("OPENCODE_SESSION".into(), session_id.to_string()),
    ];
    Ok(Session { files: all, rendered, env, model, max_output })
}

/// What MROS lets OpenCode ask of `model` in one call: what a grant for its session allows.
pub(crate) fn max_output_of(def: &crate::providers::ProviderDef, model: &str) -> u64 {
    32_768u64.min(def.model(model).map(|m| m.max_output).unwrap_or(32_768))
}

/// `provider/model`, a model API provider and one of its listed models.
pub(crate) fn model_of(model: Option<&str>) -> Result<(&'static crate::providers::ProviderDef, String)> {
    let Some((provider, id)) = model.and_then(|m| m.split_once('/')) else {
        bail!("OpenCode needs a model, as provider/model (for example meta/muse-spark-1.3)");
    };
    let def = crate::providers::get(provider).filter(|d| d.kind == "model-api").with_context(|| format!("{provider} is not a model provider MROS knows"))?;
    if def.model(id).is_none() {
        bail!("{} has no model {id}", def.name);
    }
    Ok((def, id.to_string()))
}

/// The session MROS chooses for a ticket: the same for every attempt, so OpenCode resumes it.
pub(crate) fn session_of(ticket_id: &str) -> String {
    format!("ses_mros{}", &crate::gateway::sha256_hex(ticket_id.as_bytes())[..20])
}

fn free_port() -> Result<u16> {
    Ok(std::net::TcpListener::bind("127.0.0.1:0")?.local_addr()?.port())
}

impl Runtime for OpenCode {
    fn id(&self) -> &'static str {
        "opencode"
    }

    fn name(&self) -> &'static str {
        "OpenCode"
    }

    fn capabilities(&self) -> Capabilities {
        Capabilities {
            resume: "session",
            stream: "jsonl",
            tool_events: true,
            report: "text",
            sandbox: "none",
            metering: "gateway",
            harness: "opencode-session",
            skills: "opencode",
            daemons: &["opencode serve --service (your background service; never used)"],
            permissions: "pre-decided",
        }
    }

    fn detect(&self) -> Detected {
        match binary() {
            Some(b) => Detected { available: true, version: version_of(&b, &["--version"]), note: "models only through MROS's metered gateway".into() },
            None => Detected { available: false, version: None, note: "OpenCode is not installed (looked in ~/.opencode/bin, ~/.local/bin, Homebrew)".into() },
        }
    }

    fn validate(&self, options: &Value) -> Result<()> {
        if !(options.is_null() || options.as_object().is_some_and(|o| o.is_empty())) {
            bail!("OpenCode takes no runtimeOptions");
        }
        Ok(())
    }

    fn validate_model(&self, model: Option<&str>, usd: f64) -> Result<()> {
        model_of(model)?;
        if usd <= 0.0 {
            bail!("OpenCode reaches models only through MROS's gateway, which meters every call: give the objective a dollar limit");
        }
        Ok(())
    }

    fn prepare(&self, ctx: &Context) -> Result<Prepared> {
        let binary = binary().context("OpenCode is not installed")?;
        let state = ctx.shared;
        // The session, rendered as H3 renders a profile's: the same function renders it for
        // R1's evaluation container, only the places differing.
        // Its data and state stay with the ticket, so a later attempt resumes its session.
        // Its cache (tools it downloads and runs) is the assignment's own, so nothing an
        // attempt leaves there runs in the next one.
        let place = Place::within(ctx.workspace, ctx.dir, ctx.state_dir, ctx.tmp, format!("http://127.0.0.1:{}/v1", state.gateway_port));
        let s = session(state, ctx.harness_version_id, &super::purpose_of(ctx), ctx.ticket.model.as_deref(), &place, &session_of(&ctx.ticket.id))?;
        if let Some(version) = ctx.harness_version_id {
            super::record_rendered(ctx, version, "opencode", &s.rendered)?;
        }
        super::write_rendered(&place.config_dir, &s.files)?;
        for d in [place.xdg.join("data"), place.xdg.join("state"), place.cache.clone()] {
            std::fs::create_dir_all(d)?;
        }
        std::fs::create_dir_all(&place.home)?;
        // Model access: a grant for this assignment under the mandate's approval.
        let (def, model) = model_of(ctx.ticket.model.as_deref())?;
        let approval = state.store.get_approval(&ctx.mandate.approval_id)?.context("the mandate's approval is missing")?;
        let ttl = ctx.mandate.body["limits"]["assignmentMinutes"].as_u64().unwrap_or(30).max(1) * 60 + 300;
        let (_, token) = crate::gateway::issue(state, &approval, Some(ctx.assignment_id), "agent", def.id, std::slice::from_ref(&model), s.max_output, None, Duration::from_secs(ttl))?;
        let script = ctx.dir.join("run-opencode.sh");
        std::fs::write(&script, RUN)?;
        let port = free_port()?;
        let password = uuid::Uuid::new_v4().simple().to_string();
        let path = |p: &Path| p.display().to_string();
        let mut env = s.env;
        env.extend([("OPENCODE_SERVER_PASSWORD".into(), password), ("OPENCODE_PORT".into(), port.to_string()), ("MROS_GATEWAY_TOKEN".into(), token)]);
        Ok(Prepared {
            program: "/bin/sh".into(),
            args: vec![path(&script), path(&binary), opening_message(ctx)],
            env,
            cwd: ctx.workspace.to_path_buf(),
            secret_fd: None,
            listen: Some(port),
            connect: vec![state.gateway_port],
        })
    }

    fn sandbox(&self, ctx: &Context, profile: Profile) -> Result<Profile> {
        let binary = binary().context("OpenCode is not installed")?;
        let install = binary.parent().unwrap_or(&binary).to_path_buf();
        let own = ctx.state_dir.join("opencode");
        Ok(profile.read(&install).write(&own.join("xdg")).read(&own.join("home")))
    }

    fn parse_events(&self, line: &str) -> Vec<RuntimeEvent> {
        let Ok(v) = serde_json::from_str::<Value>(line) else { return vec![] };
        let part = &v["part"];
        let text = |x: &Value| x.as_str().unwrap_or_default().to_string();
        match v["type"].as_str().unwrap_or_default() {
            "mros-session" => vec![RuntimeEvent::Session { id: text(&v["id"]) }],
            "text" => vec![RuntimeEvent::Message { text: text(&part["text"]) }],
            "tool_use" => {
                let state = &part["state"];
                let tool = text(&part["tool"]);
                let duration = state["time"]["end"].as_i64().zip(state["time"]["start"].as_i64()).map(|(e, s)| e - s);
                let mut out = vec![];
                if matches!(tool.as_str(), "shell" | "bash") {
                    // 2.2.5 nests the shell's own metadata: `state.metadata.metadata.exit`.
                    let exit = state["metadata"]["metadata"]["exit"].as_i64().or(state["metadata"]["exit"].as_i64());
                    out.push(RuntimeEvent::Command { command: text(&state["input"]["command"]), exit });
                }
                let wrote = matches!(tool.as_str(), "write" | "edit") && state["status"] == "completed";
                out.push(RuntimeEvent::ToolCompleted { tool, status: text(&state["status"]), duration_ms: duration });
                if let (true, Some(path)) = (wrote, state["input"]["path"].as_str().or(state["input"]["filePath"].as_str())) {
                    out.push(RuntimeEvent::FileChanged { path: path.to_string() });
                }
                out
            }
            "step_finish" => {
                // OpenCode counts cache reads and writes apart from `input`, and reasoning
                // apart from `output`.
                let t = &part["tokens"];
                let tokens = [&t["input"], &t["output"], &t["reasoning"], &t["cache"]["read"], &t["cache"]["write"]].iter().filter_map(|x| x.as_i64()).sum::<i64>();
                if tokens > 0 {
                    vec![RuntimeEvent::Usage { tokens }]
                } else {
                    vec![]
                }
            }
            "error" => vec![RuntimeEvent::Error { message: v["error"]["message"].as_str().or(v["error"]["data"]["message"].as_str()).unwrap_or("OpenCode reported an error").to_string() }],
            _ => vec![],
        }
    }

    fn final_report(&self, dir: &Path) -> Option<Value> {
        let text = std::fs::read_to_string(dir.join("events.jsonl")).ok()?;
        let texts: Vec<(String, String)> = text
            .lines()
            .filter_map(|l| serde_json::from_str::<Value>(l).ok())
            .filter(|v| v["type"] == "text")
            .map(|v| (v["part"]["messageID"].as_str().unwrap_or_default().to_string(), v["part"]["text"].as_str().unwrap_or_default().to_string()))
            .collect();
        // The last message's text, in its parts' order.
        let last = texts.last()?.0.clone();
        let whole: String = texts.iter().filter(|(m, _)| *m == last).map(|(_, t)| t.as_str()).collect();
        report_in(&whole).or_else(|| texts.iter().rev().find_map(|(_, t)| report_in(t)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn its_stream_is_read_into_events_and_its_report_from_its_last_message() {
        let tool = r#"{"type":"tool_use","sessionID":"ses_x","part":{"tool":"shell","state":{"status":"completed","input":{"command":"python3 a.py"},"output":"ok","metadata":{"exit":0},"time":{"start":100,"end":160}}}}"#;
        assert_eq!(OpenCode.parse_events(tool), [RuntimeEvent::Command { command: "python3 a.py".into(), exit: Some(0) }, RuntimeEvent::ToolCompleted { tool: "shell".into(), status: "completed".into(), duration_ms: Some(60) }]);
        let finish = r#"{"type":"step_finish","part":{"reason":"stop","cost":0,"tokens":{"input":120,"output":12,"reasoning":0}}}"#;
        assert_eq!(OpenCode.parse_events(finish), [RuntimeEvent::Usage { tokens: 132 }]);
        // Shapes from OpenCode 2.2.5's live stream (contents left out).
        let shell = r#"{"type":"tool_use","part":{"tool":"shell","state":{"status":"completed","input":{"command":"python3 analysis.py","workdir":"/ws"},"metadata":{"metadata":{"status":"completed","truncated":false,"exit":0},"providerCall":{"executed":false}},"time":{"start":100,"end":160}}}}"#;
        assert_eq!(OpenCode.parse_events(shell)[0], RuntimeEvent::Command { command: "python3 analysis.py".into(), exit: Some(0) });
        let write = r#"{"type":"tool_use","part":{"tool":"write","state":{"status":"completed","input":{"path":"/ws/analysis.py","content":""},"metadata":{"metadata":{"truncated":false}},"time":{"start":1,"end":2}}}}"#;
        assert_eq!(OpenCode.parse_events(write), [RuntimeEvent::ToolCompleted { tool: "write".into(), status: "completed".into(), duration_ms: Some(1) }, RuntimeEvent::FileChanged { path: "/ws/analysis.py".into() }]);
        assert_eq!(OpenCode.parse_events(&write.replace("\"completed\"", "\"error\"")).len(), 1, "a failed write changed nothing");
        let read = write.replace("\"write\"", "\"read\"");
        assert_eq!(OpenCode.parse_events(&read).len(), 1, "reading changes nothing");
        let cached = r#"{"type":"step_finish","part":{"tokens":{"input":164,"output":183,"reasoning":195,"cache":{"read":7409,"write":0}},"cost":0}}"#;
        assert_eq!(OpenCode.parse_events(cached), [RuntimeEvent::Usage { tokens: 164 + 183 + 195 + 7409 }], "cached input counts, as it does for the other runtimes");
        assert_eq!(OpenCode.parse_events(r#"{"type":"mros-session","id":"ses_mros1"}"#), [RuntimeEvent::Session { id: "ses_mros1".into() }]);
        assert_eq!(OpenCode.parse_events(r#"{"type":"error","error":{"type":"unknown","message":"no model"}}"#), [RuntimeEvent::Error { message: "no model".into() }]);
        let dir = tempfile::tempdir().unwrap();
        let first = r#"{"type":"text","part":{"messageID":"m1","text":"Working. MROS-REPORT {\"kind\": \"progress\", \"summary\": \"early\"}"}}"#;
        let a = r#"{"type":"text","part":{"messageID":"m2","text":"Done.\nMROS-REPORT {\"kind\": \"ready\","}}"#;
        let b = r#"{"type":"text","part":{"messageID":"m2","text":" \"summary\": \"wrote a.py\"}"}}"#;
        std::fs::write(dir.path().join("events.jsonl"), format!("{first}\n{tool}\n{a}\n{b}\n{finish}\n")).unwrap();
        assert_eq!(OpenCode.final_report(dir.path()).unwrap()["summary"], "wrote a.py", "the last message, its parts joined");
    }

    #[test]
    fn its_model_is_a_listed_one_through_the_gateway_with_a_dollar_limit() {
        assert!(OpenCode.validate_model(Some("meta/muse-spark-1.3"), 0.5).is_ok());
        assert!(OpenCode.validate_model(Some("meta/muse-spark-1.3"), 0.0).unwrap_err().to_string().contains("dollar limit"));
        assert!(OpenCode.validate_model(Some("meta/no-such-model"), 0.5).is_err());
        assert!(OpenCode.validate_model(None, 0.5).is_err());
        // MROS's one output cap, 32,768 tokens a call, below what each model allows.
        let meta = crate::providers::get("meta").unwrap();
        assert_eq!((max_output_of(meta, "muse-spark-1.3"), max_output_of(meta, "muse-wonder-1.0")), (32_768, 32_768));
        assert_eq!(session_of("tk_a"), session_of("tk_a"), "the same session for every attempt");
        assert_ne!(session_of("tk_a"), session_of("tk_b"));
    }
}

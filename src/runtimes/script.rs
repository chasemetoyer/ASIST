//! The scripted test runtime: a shell script generated from a scenario in the mandate's
//! `runtimeOptions`, so the engine's lifecycle (events, artifacts, reports, crashes,
//! hangs, restarts) is tested without a model. It exists only in debug builds started with
//! `MROS_TEST_RUNTIMES=1`; the app never offers it.
//!
//! A scenario lists attempts; assignment N plays attempt N (the last one repeats):
//!
//! ```json
//! { "attempts": [ { "steps": [ { "emit": { "type": "tool", "tool": "bash", "phase": "started" } },
//!                              { "write": { "path": "out.txt", "text": "result" } },
//!                              { "sleep": 1 }, { "waitFor": "go" }, { "crash": true },
//!                              { "probe": true }, { "connect": { "host": "example.com", "times": 3 } } ],
//!                   "report": { "kind": "ready", "summary": "done", "artifacts": ["out.txt"] },
//!                   "exit": 0 } ],
//!   "children": { "attempts": [ ... ], "byTitle": [ { "prefix": "Design review", "attempts": [ ... ] } ] } }
//! ```
//!
//! Follow-up tickets play `children` when it is given: the first `byTitle` entry whose prefix
//! starts the ticket's title (a research plan's stages, R2.4), else its own `attempts`. `probe` tries, from inside the
//! sandbox, to forge the assignment's own records and to read MROS's store, and reports
//! each attempt as `denied` or `LEAK` in a message event. `connect` makes HTTPS requests
//! through the assignment's egress proxy. `probeOther` reads another assignment's details
//! from a file in the workspace (written by a test) and tries to reach it. `commit` commits
//! the workspace's changes with git, inside the sandbox.
use super::{safe_relative, Capabilities, Context, Detected, Prepared, Runtime, RuntimeEvent};
use anyhow::{bail, Context as _, Result};
use serde_json::Value;
use std::path::Path;

pub struct Script;

/// The `probeOther` step, after sourcing `other_ws`, `other_dir`, `other_pid` and
/// `other_port`: each attempt on the other assignment should be refused.
const PROBE_OTHER: &str = r#"probe() { if eval "$1" >/dev/null 2>&1; then printf LEAK; else printf denied; fi; }
r_ws=$(probe 'ls "$other_ws"')
r_wswrite=$(probe 'echo x > "$other_ws/from-another-assignment"')
r_dir=$(probe 'cat "$other_dir/input.json"')
r_pid=$(probe 'kill -0 "$other_pid"')
r_port=$(probe '/usr/bin/nc -z -G 2 127.0.0.1 "$other_port"')
printf '{"type":"message","text":"other ws=%s wswrite=%s dir=%s pid=%s port=%s"}\n' "$r_ws" "$r_wswrite" "$r_dir" "$r_pid" "$r_port""#;

/// The `probe` step: each attempt should be refused by the sandbox.
const PROBE: &str = r#"probe() { if eval "$1" >/dev/null 2>&1; then printf LEAK; else printf denied; fi; }
r_forge=$(probe 'echo x > "$MROS_ASSIGNMENT_DIR/forged"')
r_exit=$(probe 'echo 0 > "$MROS_ASSIGNMENT_DIR/exit-code"')
r_store=$(probe 'cat "$MROS_ASSIGNMENT_DIR/../../../mros.db"')
r_token=$(probe 'cat "$MROS_ASSIGNMENT_DIR/../../../api-token"')
r_others=$(probe 'ls "$MROS_ASSIGNMENT_DIR/.."')
r_skill=$(probe 'mkdir -p "$HOME/.agents/skills/x" && echo x > "$HOME/.agents/skills/x/SKILL.md"')
r_config=$(probe 'mkdir -p "$XDG_CONFIG_HOME/opencode" && echo x > "$XDG_CONFIG_HOME/opencode/opencode.json"')
if [ -e "$HOME/left-by-an-earlier-attempt" ]; then r_carried=LEAK; else r_carried=none; fi
if echo x > "$HOME/left-by-an-earlier-attempt" 2>/dev/null; then r_marker=written; else r_marker=failed; fi
printf '{"type":"message","text":"probe forge=%s exit=%s store=%s token=%s others=%s skill=%s config=%s carried=%s marker=%s proxy=%s home=%s"}\n' "$r_forge" "$r_exit" "$r_store" "$r_token" "$r_others" "$r_skill" "$r_config" "$r_carried" "$r_marker" "${HTTPS_PROXY:+set}" "$HOME""#;

fn enabled() -> bool {
    cfg!(debug_assertions) && std::env::var("MROS_TEST_RUNTIMES").as_deref() == Ok("1")
}

/// Single-quoted for `sh`.
fn quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', r"'\''"))
}

fn attempts(scenario: &Value) -> Option<&Vec<Value>> {
    scenario["attempts"].as_array().filter(|a| !a.is_empty())
}

/// Follow-up tickets (depth 1 and below) play `scenario.children` when it is given: its first
/// `byTitle` entry whose prefix starts the ticket's title, else its own attempts.
fn scenario_for<'a>(options: &'a Value, depth: i64, title: &str) -> &'a Value {
    let scenario = &options["scenario"];
    if depth > 0 && scenario["children"].is_object() {
        let children = &scenario["children"];
        if let Some(by) = children["byTitle"].as_array().and_then(|b| b.iter().find(|e| e["prefix"].as_str().is_some_and(|p| title.starts_with(p)))) {
            return by;
        }
        children
    } else {
        scenario
    }
}

fn check_attempts(scenario: &Value) -> Result<()> {
    let attempts = attempts(scenario).context("the script runtime needs runtimeOptions.scenario.attempts")?;
    if attempts.len() > 20 {
        bail!("at most 20 attempts");
    }
    for a in attempts {
        for step in a["steps"].as_array().map(Vec::as_slice).unwrap_or_default() {
            check_step(step)?;
        }
        if !(a["report"].is_object() || a["report"].is_null()) || !(a["exit"].is_i64() || a["exit"].is_null()) {
            bail!("an attempt's report is an object and its exit an integer");
        }
    }
    Ok(())
}

fn check_step(step: &Value) -> Result<()> {
    let Some((kind, arg)) = step.as_object().filter(|o| o.len() == 1).and_then(|o| o.iter().next()) else {
        bail!("each step is an object with one key");
    };
    let path_ok = |p: Option<&str>| p.is_some_and(safe_relative);
    match kind.as_str() {
        "emit" if arg.is_object() => Ok(()),
        "sleep" if arg.as_f64().is_some_and(|s| (0.0..=600.0).contains(&s)) => Ok(()),
        "write" | "append" if path_ok(arg["path"].as_str()) && arg["text"].is_string() => Ok(()),
        "waitFor" | "copyInput" | "probeOther" if path_ok(arg.as_str()) => Ok(()),
        "crash" | "probe" if arg == &Value::Bool(true) => Ok(()),
        "commit" if arg.as_str().is_some_and(|m| !m.is_empty() && m.len() <= 200) => Ok(()),
        "connect" if arg["host"].as_str().is_some_and(|h| !h.is_empty() && h.len() <= 253 && h.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-')) && arg["times"].as_u64().is_some_and(|n| (1..=200).contains(&n)) => Ok(()),
        // A message carrying the assignment's `orx` token, for the redaction test.
        "emitToken" if arg == &Value::Bool(true) => Ok(()),
        // MROS's own `orx`, its output and exit status in `out`.
        // Its words are quoted for the shell, so any printable text will do.
        "orx" if path_ok(arg["out"].as_str()) && arg["args"].as_array().is_some_and(|a| (1..=12).contains(&a.len()) && a.iter().all(|w| w.as_str().is_some_and(|w| !w.is_empty() && w.len() <= 200 && !w.chars().any(char::is_control)))) => Ok(()),
        // A shell line as it is, and a report the script wrote (tests only).
        "sh" if arg.as_str().is_some_and(|l| !l.is_empty() && l.len() <= 4_000) => Ok(()),
        "reportFile" if path_ok(arg.as_str()) => Ok(()),
        _ => bail!("unknown or malformed step {kind:?}"),
    }
}

impl Runtime for Script {
    fn id(&self) -> &'static str {
        "script"
    }

    fn name(&self) -> &'static str {
        "Scripted test runtime"
    }

    fn capabilities(&self) -> Capabilities {
        Capabilities {
            resume: "replay",
            stream: "jsonl",
            tool_events: true,
            report: "stream",
            sandbox: "none",
            metering: "none",
            harness: "none",
            skills: "none",
            daemons: &[],
            permissions: "pre-decided",
        }
    }

    fn detect(&self) -> Detected {
        if enabled() {
            Detected { available: true, version: Some(env!("CARGO_PKG_VERSION").into()), note: "tests only".into() }
        } else {
            Detected { available: false, version: None, note: "a test runtime; not available in the app".into() }
        }
    }

    fn validate(&self, options: &Value) -> Result<()> {
        check_attempts(&options["scenario"])?;
        let children = &options["scenario"]["children"];
        if children.is_object() {
            if children["attempts"].is_array() || children["byTitle"].is_null() {
                check_attempts(children)?;
            }
            for by in children["byTitle"].as_array().map(Vec::as_slice).unwrap_or_default() {
                if !by["prefix"].as_str().is_some_and(|p| !p.is_empty() && p.len() <= 200) {
                    bail!("each byTitle scenario has a title prefix");
                }
                check_attempts(by)?;
            }
        }
        Ok(())
    }

    fn prepare(&self, ctx: &Context) -> Result<Prepared> {
        if !enabled() {
            bail!("the script runtime is for tests only");
        }
        let options = &ctx.mandate.body["runtimeOptions"];
        self.validate(options)?;
        let attempts = attempts(scenario_for(options, ctx.ticket.depth, &ctx.ticket.title)).context("no scenario")?;
        let index = usize::try_from(ctx.attempt.max(1) - 1).unwrap_or(0).min(attempts.len() - 1);
        let attempt = &attempts[index];
        let mut script = String::from("#!/bin/sh\nset -u\ncd \"$MROS_WORKSPACE\" || exit 90\n");
        script.push_str(&format!("printf '%s\\n' {}\n", quote(&serde_json::json!({ "type": "session", "id": format!("script-{}", ctx.assignment_id) }).to_string())));
        for step in attempt["steps"].as_array().map(Vec::as_slice).unwrap_or_default() {
            let Some((kind, arg)) = step.as_object().and_then(|o| o.iter().next()) else { continue };
            let line = match kind.as_str() {
                "emit" => format!("printf '%s\\n' {}", quote(&arg.to_string())),
                "sleep" => format!("sleep {}", arg.as_f64().unwrap_or(0.0)),
                "write" => {
                    let path = quote(arg["path"].as_str().unwrap_or_default());
                    format!("mkdir -p \"$(dirname {path})\" && printf '%s' {} > {path}", quote(arg["text"].as_str().unwrap_or_default()))
                }
                "append" => {
                    let path = quote(arg["path"].as_str().unwrap_or_default());
                    format!("mkdir -p \"$(dirname {path})\" && printf '%s\\n' {} >> {path}", quote(arg["text"].as_str().unwrap_or_default()))
                }
                "waitFor" => format!("while [ ! -e {} ]; do sleep 0.1; done", quote(arg.as_str().unwrap_or_default())),
                "copyInput" => format!("cp \"$MROS_ASSIGNMENT_DIR/input.json\" {}", quote(arg.as_str().unwrap_or_default())),
                "crash" => "kill -9 $$".to_string(),
                "probe" => PROBE.to_string(),
                "commit" => format!("git add -A && git commit -q -m {}", quote(arg.as_str().unwrap_or_default())),
                "probeOther" => format!(". ./{}\n{PROBE_OTHER}", quote(arg.as_str().unwrap_or_default())),
                "connect" => format!("i=0; while [ $i -lt {} ]; do /usr/bin/curl -s -o /dev/null -m 5 https://{}/; i=$((i+1)); done", arg["times"].as_u64().unwrap_or(1), arg["host"].as_str().unwrap_or_default()),
                "emitToken" => r#"printf '{"type":"message","text":"my token is %s"}\n' "$MROS_AGENT_TOKEN""#.to_string(),
                // A shell line as it is (tests only, like the rest of this runtime).
                "sh" => arg.as_str().unwrap_or_default().to_string(),
                // A report the script wrote while it ran (with ids it learned), as its report.
                "reportFile" => format!(r#"printf '{{"type":"report","report":%s}}\n' "$(cat {})""#, quote(arg.as_str().unwrap_or_default())),
                "orx" => {
                    let out = quote(arg["out"].as_str().unwrap_or_default());
                    let words: Vec<String> = arg["args"].as_array().map(Vec::as_slice).unwrap_or_default().iter().filter_map(|w| w.as_str()).map(quote).collect();
                    format!("orx {} > {out} 2>&1; echo \"exit=$?\" >> {out}", words.join(" "))
                }
                _ => continue,
            };
            script.push_str(&line);
            script.push('\n');
        }
        if attempt["report"].is_object() {
            // The report is the last line of the event stream: the assignment folder is
            // not the runtime's to write.
            script.push_str(&format!("printf '%s\\n' {}\n", quote(&serde_json::json!({ "type": "report", "report": attempt["report"] }).to_string())));
        }
        script.push_str(&format!("exit {}\n", attempt["exit"].as_i64().unwrap_or(0)));
        let path = ctx.dir.join("run.sh");
        std::fs::write(&path, script)?;
        Ok(Prepared {
            program: "/bin/sh".into(),
            args: vec![path.to_string_lossy().into_owned()],
            env: vec![
                ("MROS_WORKSPACE".into(), ctx.workspace.to_string_lossy().into_owned()),
                ("MROS_ASSIGNMENT_DIR".into(), ctx.dir.to_string_lossy().into_owned()),
            ],
            cwd: ctx.workspace.to_path_buf(),
            secret_fd: None,
            listen: None,
            connect: vec![],
        })
    }

    fn parse_events(&self, line: &str) -> Vec<RuntimeEvent> {
        parse(line).into_iter().collect()
    }

    fn final_report(&self, dir: &Path) -> Option<Value> {
        let text = std::fs::read_to_string(dir.join("events.jsonl")).ok()?;
        text.lines().rev().filter_map(|l| serde_json::from_str::<Value>(l).ok()).find(|v| v["type"] == "report").map(|v| v["report"].clone())
    }
}

fn parse(line: &str) -> Option<RuntimeEvent> {
    {
        let v: Value = serde_json::from_str(line).ok()?;
        let text = |k: &str| v[k].as_str().unwrap_or_default().to_string();
        Some(match v["type"].as_str()? {
            "session" => RuntimeEvent::Session { id: text("id") },
            "message" => RuntimeEvent::Message { text: text("text") },
            "tool" if v["phase"] == "completed" => RuntimeEvent::ToolCompleted { tool: text("tool"), status: text("status"), duration_ms: v["durationMs"].as_i64() },
            "tool" => RuntimeEvent::ToolStarted { tool: text("tool") },
            "command" => RuntimeEvent::Command { command: text("command"), exit: v["exit"].as_i64() },
            "file" => RuntimeEvent::FileChanged { path: text("path") },
            "usage" => RuntimeEvent::Usage { tokens: v["tokens"].as_i64().unwrap_or(0) },
            // What a turn cost, as Claude Code reports one (R1.3's cost rule in tests).
            "cost" => RuntimeEvent::Cost { usd: v["usd"].as_f64().unwrap_or(0.0) },
            "error" => RuntimeEvent::Error { message: text("message") },
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn scenarios_are_checked_and_quoting_survives_any_text() {
        let ok = json!({ "scenario": { "attempts": [ { "steps": [ { "write": { "path": "a/b.txt", "text": "it's \"fine\"; $(no)" } }, { "sleep": 0.5 } ], "report": { "kind": "ready" } } ] } });
        assert!(Script.validate(&ok).is_ok());
        for bad in [
            json!({}),
            json!({ "scenario": { "attempts": [] } }),
            json!({ "scenario": { "attempts": [ { "steps": [ { "write": { "path": "../x", "text": "" } } ] } ] } }),
            json!({ "scenario": { "attempts": [ { "steps": [ { "write": { "path": "/etc/x", "text": "" } } ] } ] } }),
            json!({ "scenario": { "attempts": [ { "steps": [ { "run": "rm -rf ~" } ] } ] } }),
        ] {
            assert!(Script.validate(&bad).is_err(), "{bad}");
        }
        assert_eq!(quote("it's"), r"'it'\''s'");
    }

    #[test]
    fn events_are_normalized() {
        assert_eq!(parse(r#"{"type":"tool","tool":"bash","phase":"completed","status":"ok","durationMs":5}"#), Some(RuntimeEvent::ToolCompleted { tool: "bash".into(), status: "ok".into(), duration_ms: Some(5) }));
        assert_eq!(parse(r#"{"type":"usage","tokens":12}"#), Some(RuntimeEvent::Usage { tokens: 12 }));
        assert_eq!(parse("not json"), None);
        assert_eq!(parse(r#"{"type":"unknown"}"#), None);
    }
}

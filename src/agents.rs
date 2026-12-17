//! Agent harnesses: the coding agents the user already has (run through their own
//! CLI and sign-in), plus a deterministic built-in `echo` harness used by tests and
//! offline demos. Every adapter is a plain subprocess, so any one can be replaced.
use crate::procs;
use crate::server::Shared;
use crate::store::{Chat, Message};
use anyhow::Result;
use serde::Serialize;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::io::AsyncReadExt;
use tokio::sync::Notify;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Harness {
    pub id: &'static str,
    pub name: &'static str,
    pub installed: bool,
    pub bin_path: Option<String>,
    pub version: Option<String>,
    /// MROS does not probe sign-in; the agent reports it on first use.
    pub auth_state: &'static str,
    pub note: &'static str,
}

struct Def {
    id: &'static str,
    name: &'static str,
    bin: &'static str,
    note: &'static str,
}

const DEFS: [Def; 3] = [
    Def { id: "codex", name: "Codex", bin: "codex", note: "Runs `codex exec` in the project directory with your Codex sign-in." },
    Def { id: "claude-code", name: "Claude Code", bin: "claude", note: "Runs `claude -p` in the project directory with your Claude sign-in." },
    Def { id: "opencode", name: "OpenCode", bin: "opencode", note: "Runs `opencode run` in the project directory." },
];

/// On PATH first, as before; else where its installer puts it (`runtimes::installed_binary`).
fn find_agent(bin: &str) -> Option<PathBuf> {
    find_on_path(bin).or_else(|| crate::runtimes::installed_binary(bin))
}

fn find_on_path(bin: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path).map(|dir| dir.join(bin)).find(|candidate| {
        std::fs::metadata(candidate).map(|m| m.is_file()).unwrap_or(false)
    })
}

/// The engine's own check: in a home of MROS's own (some CLIs write into theirs even for
/// `--version`), never yours, within a time limit, and once per binary.
async fn version_of(bin: &PathBuf) -> Option<String> {
    let bin = bin.clone();
    tokio::task::spawn_blocking(move || crate::runtimes::version_of(&bin, &["--version"])).await.ok().flatten()
}

static CACHE: Mutex<Option<(Instant, Vec<Harness>)>> = Mutex::new(None);

pub async fn detect() -> Vec<Harness> {
    if let Some((at, cached)) = CACHE.lock().unwrap().as_ref() {
        if at.elapsed() < Duration::from_secs(60) {
            return cached.clone();
        }
    }
    let mut found = vec![];
    for def in DEFS.iter() {
        let bin = find_agent(def.bin);
        let version = match &bin {
            Some(b) => version_of(b).await,
            None => None,
        };
        found.push(Harness {
            id: def.id,
            name: def.name,
            installed: bin.is_some(),
            bin_path: bin.map(|b| b.to_string_lossy().into_owned()),
            version,
            auth_state: "unknown",
            note: def.note,
        });
    }
    found.push(Harness {
        id: "echo",
        name: "MROS Echo (test harness)",
        installed: true,
        bin_path: None,
        version: Some(env!("CARGO_PKG_VERSION").into()),
        auth_state: "ready",
        note: "Built-in deterministic harness for tests and offline demos; it does not call a model.",
    });
    *CACHE.lock().unwrap() = Some((Instant::now(), found.clone()));
    found
}

pub async fn default_harness() -> String {
    detect().await.into_iter().find(|h| h.installed && h.id != "echo").map(|h| h.id.to_string()).unwrap_or_else(|| "echo".into())
}

/// A running turn: its cancel signal and, once spawned, its process group.
#[derive(Clone)]
struct Turn {
    cancel: Arc<Notify>,
    pgid: Arc<AtomicI64>,
}

static TURNS: Mutex<Option<HashMap<String, Turn>>> = Mutex::new(None);

/// One turn per chat; `None` if the chat already has one.
fn claim(chat_id: &str) -> Option<Turn> {
    let mut guard = TURNS.lock().unwrap();
    let turns = guard.get_or_insert_with(HashMap::new);
    if turns.contains_key(chat_id) {
        return None;
    }
    let turn = Turn { cancel: Arc::new(Notify::new()), pgid: Arc::new(AtomicI64::new(0)) };
    turns.insert(chat_id.to_string(), turn.clone());
    Some(turn)
}

fn release(chat_id: &str) {
    if let Some(turns) = TURNS.lock().unwrap().as_mut() {
        turns.remove(chat_id);
    }
}

/// Asks a running turn to stop; false if the chat has none.
pub fn cancel_turn(chat_id: &str) -> bool {
    let turn = TURNS.lock().unwrap().as_ref().and_then(|t| t.get(chat_id).cloned());
    match turn {
        Some(turn) => {
            turn.cancel.notify_one();
            true
        }
        None => false,
    }
}

/// Stops every agent process group. Turns are interactive, so unlike runs they do
/// not outlive MROS; their messages are recorded as interrupted on the next start.
pub fn shutdown() {
    let groups: Vec<i64> = TURNS.lock().unwrap().as_ref().map(|t| t.values().map(|turn| turn.pgid.load(Ordering::SeqCst)).collect()).unwrap_or_default();
    for pgid in groups.into_iter().filter(|g| *g > 0) {
        procs::stop_group_blocking(pgid, Duration::from_secs(2));
    }
}

/// Records the user's message, opens a streaming assistant message, and runs the
/// chat's harness in the background. One turn per chat at a time.
pub async fn start_turn(state: Shared, chat: Chat, content: String, approval_id: Option<String>) -> Result<(Message, Message)> {
    let Some(turn) = claim(&chat.id) else {
        anyhow::bail!("this chat is already running a turn; wait for it to finish");
    };
    // Any failure before the turn is spawned must release the claim, or the chat stays locked.
    let opened = (|| -> Result<_> {
        let history = state.store.list_messages(&chat.id)?;
        let user = state.store.insert_message(&chat.id, "user", &content, "done")?;
        let assistant = state.store.insert_message(&chat.id, "assistant", "", "streaming")?;
        let project_dir = state.store.get_project(&chat.project_id)?.map(|p| PathBuf::from(p.path));
        Ok((history, user, assistant, project_dir))
    })();
    let (history, user, assistant, project_dir) = match opened {
        Ok(parts) => parts,
        Err(err) => {
            release(&chat.id);
            return Err(err);
        }
    };
    if chat.title == "New chat" {
        let title: String = content.split_whitespace().take(8).collect::<Vec<_>>().join(" ");
        if let Ok(Some(updated)) = state.store.update_chat(&chat.id, Some(&title), None, None, None) {
            state.emit("chat", &updated);
        }
    }
    state.emit("message", &user);
    state.emit("message", &assistant);

    // A profile's chat runs its pinned harness version in a sealed session (see `profiles`).
    let runtime = if chat.profile_id.is_some() { opencode_runtime().await } else { String::new() };
    let session = match crate::profiles::prepare_turn(&state, &chat, &assistant.id, &runtime, approval_id.as_deref()) {
        Ok(session) => session,
        Err(err) => {
            if let Ok(Some(message)) = state.store.update_message(&assistant.id, &format!("> **Turn not started:** {err:#}"), "error") {
                state.emit("message", &message);
            }
            release(&chat.id);
            return Err(err);
        }
    };
    if session.is_some() {
        if let Ok(Some(pinned)) = state.store.get_chat(&chat.id) {
            state.emit("chat", &pinned);
        }
    }

    let prompt = build_prompt(&history, &content);
    let (s, chat_id, message_id) = (state.clone(), chat.id.clone(), assistant.id.clone());
    tokio::spawn(async move {
        let outcome = run_harness(&s, &chat.harness, chat.model.as_deref(), project_dir, &prompt, &message_id, &turn, session.as_ref()).await;
        if let Some(session) = session {
            crate::profiles::finish(&s, session);
        }
        let (text, status) = match outcome {
            Ok(text) => (text, "done"),
            Err(TurnEnd::Cancelled(text)) => (format!("{text}\n\n> Stopped by the user.").trim().to_string(), "cancelled"),
            Err(TurnEnd::Failed(text, reason)) => (format!("{text}\n\n> **Turn failed:** {reason}").trim().to_string(), "error"),
        };
        let text = procs::redact(&text, &s.redaction());
        if let Ok(Some(message)) = s.store.update_message(&message_id, &text, status) {
            s.emit("message", &message);
        }
        release(&chat_id);
    });
    Ok((user, assistant))
}

/// CLI harnesses are stateless per call, so the recent transcript is replayed.
fn build_prompt(history: &[Message], content: &str) -> String {
    let recent: Vec<&Message> = history.iter().filter(|m| m.status == "done").rev().take(12).collect();
    if recent.is_empty() {
        return content.to_string();
    }
    let mut prompt = String::from("Conversation so far (most recent last):\n");
    for m in recent.into_iter().rev() {
        prompt.push_str(&format!("\n[{}]\n{}\n", m.role, m.content));
    }
    prompt.push_str(&format!("\n[user]\n{content}\n"));
    prompt
}

/// How a turn ended other than normally; each carries the text produced so far.
enum TurnEnd {
    Cancelled(String),
    Failed(String, String),
}

fn failed(text: &str, reason: impl Into<String>) -> TurnEnd {
    TurnEnd::Failed(text.to_string(), reason.into())
}

/// Kills the agent's whole process group if the turn's task is dropped (e.g. on shutdown).
struct GroupGuard(i64);

impl Drop for GroupGuard {
    fn drop(&mut self) {
        if procs::group_alive(self.0) {
            procs::stop_group_blocking(self.0, Duration::from_millis(500));
        }
    }
}

/// `opencode` and its version, for a harnessed turn's record.
async fn opencode_runtime() -> String {
    let version = detect().await.into_iter().find(|h| h.id == "opencode").and_then(|h| h.version).unwrap_or_else(|| "(version unknown)".into());
    // `opencode --version` may name itself already (`opencode v2.2.5`).
    if version.starts_with("opencode") { version } else { format!("opencode {version}") }
}

#[allow(clippy::too_many_arguments)]
async fn run_harness(state: &Shared, harness: &str, model: Option<&str>, dir: Option<PathBuf>, prompt: &str, message_id: &str, turn: &Turn, session: Option<&crate::profiles::Session>) -> Result<String, TurnEnd> {
    if harness == "echo" {
        return echo_turn(state, prompt, message_id, turn).await;
    }
    let def = DEFS.iter().find(|d| d.id == harness).ok_or_else(|| failed("", format!("unknown harness `{harness}`")))?;
    let mut cmd = match session {
        // A profile's turn: inside MROS's sandbox, with nothing of this process's environment
        // (see `profiles`).
        Some(session) => session.command(state, prompt, dir.as_deref()).await.map_err(|e| failed("", format!("could not prepare its sandbox: {e:#}")))?,
        None => plain_command(state, def, harness, model, dir, prompt)?,
    };
    cmd.stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .process_group(0)
        .kill_on_drop(true);
    run_command(state, def, cmd, message_id, turn).await
}

/// A chat without a profile: your own agent CLI, run as you, with your sign-in.
fn plain_command(state: &Shared, def: &Def, harness: &str, model: Option<&str>, dir: Option<PathBuf>, prompt: &str) -> Result<tokio::process::Command, TurnEnd> {
    let bin = find_agent(def.bin).ok_or_else(|| failed("", format!("{} is not installed (no `{}` on PATH or where its installer puts it)", def.name, def.bin)))?;
    let mut cmd = tokio::process::Command::new(bin);
    match harness {
        "codex" => {
            cmd.args(["exec", "--skip-git-repo-check", "--color", "never"]);
            if let Some(m) = model { cmd.args(["--model", m]); }
            cmd.arg(prompt);
        }
        "claude-code" => {
            cmd.args(["-p", prompt, "--output-format", "text"]);
            if let Some(m) = model { cmd.args(["--model", m]); }
        }
        _ => {
            cmd.arg("run");
            if let Some(m) = model { cmd.args(["--model", m]); }
            cmd.arg(prompt);
        }
    }
    if let Some(dir) = dir.filter(|d| d.is_dir()) {
        cmd.current_dir(dir);
    }
    // Agent CLIs sign in on their own; they get only the variables the user assigned them.
    cmd.envs(agent_env(state, harness));
    Ok(cmd)
}

async fn run_command(state: &Shared, def: &Def, mut cmd: tokio::process::Command, message_id: &str, turn: &Turn) -> Result<String, TurnEnd> {
    let mut child = cmd.spawn().map_err(|e| failed("", format!("could not start {}: {e}", def.name)))?;
    let pgid = child.id().map(i64::from).unwrap_or_default();
    turn.pgid.store(pgid, Ordering::SeqCst);
    let _guard = GroupGuard(pgid);
    let mut stdout = child.stdout.take().unwrap();
    let mut stderr = child.stderr.take().unwrap();
    let err_task = tokio::spawn(async move {
        let mut buf = Vec::new();
        let _ = stderr.read_to_end(&mut buf).await;
        String::from_utf8_lossy(&buf).into_owned()
    });
    let secrets = state.redaction();
    let mut text = String::new();
    let mut chunk = [0u8; 4096];
    let mut last_flush = Instant::now();
    let deadline = Instant::now() + Duration::from_secs(15 * 60);
    loop {
        tokio::select! {
            read = tokio::time::timeout_at(deadline.into(), stdout.read(&mut chunk)) => match read {
                Ok(Ok(0)) => break,
                Ok(Ok(n)) => {
                    text.push_str(&String::from_utf8_lossy(&chunk[..n]));
                    if last_flush.elapsed() > Duration::from_millis(250) {
                        flush(state, message_id, &text, &secrets);
                        last_flush = Instant::now();
                    }
                }
                Ok(Err(e)) => return Err(failed(&text, format!("reading output failed: {e}"))),
                Err(_) => {
                    procs::stop_group(pgid, Duration::from_secs(2)).await;
                    return Err(failed(&text, "timed out after 15 minutes"));
                }
            },
            _ = turn.cancel.notified() => {
                procs::stop_group(pgid, Duration::from_secs(2)).await;
                let _ = child.wait().await;
                return Err(TurnEnd::Cancelled(text));
            }
        }
    }
    let status = child.wait().await.map_err(|e| failed(&text, e.to_string()))?;
    let stderr_text = err_task.await.unwrap_or_default();
    if status.success() {
        Ok(text.trim().to_string())
    } else {
        let tail: String = stderr_text.lines().rev().take(6).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>().join("\n");
        Err(failed(&text, format!("{} exited with {status}. {}", def.name, procs::redact(&tail, &secrets))))
    }
}

/// Variables assigned to a harness on the Environment page (setting `agent_env`).
/// An assignment changed outside MROS (its signature fails) gives nothing.
pub fn agent_env(state: &Shared, harness: &str) -> Vec<(String, String)> {
    let all = state.store.get_setting("agent_env").ok().flatten().unwrap_or(serde_json::json!({}));
    let sig = state.store.get_setting("agent_env_sig").ok().flatten();
    if all.as_object().is_some_and(|o| !o.is_empty())
        && !crate::integrity::verify(&state.secrets, &crate::integrity::agent_env_payload(&all), sig.as_ref().and_then(|s| s.as_str()))
    {
        eprintln!("mros: agent variable assignments were changed outside MROS; none are passed");
        return vec![];
    }
    let assigned: Vec<String> = all.get(harness).cloned().and_then(|v| serde_json::from_value(v).ok()).unwrap_or_default();
    let stored = state.secrets.all().unwrap_or_default();
    assigned.into_iter().filter_map(|k| stored.get(&k).map(|v| (k, v.clone()))).collect()
}

fn flush(state: &Shared, message_id: &str, text: &str, secrets: &[(String, String)]) {
    if let Ok(Some(message)) = state.store.update_message(message_id, &procs::redact(text, secrets), "streaming") {
        state.emit("message", &message);
    }
}

/// Per-word delay; tests raise it with `MROS_ECHO_DELAY_MS` to interrupt a turn mid-stream.
fn echo_delay() -> Duration {
    let ms = std::env::var("MROS_ECHO_DELAY_MS").ok().and_then(|v| v.parse().ok()).unwrap_or(8);
    Duration::from_millis(ms)
}

async fn echo_turn(state: &Shared, prompt: &str, message_id: &str, turn: &Turn) -> Result<String, TurnEnd> {
    let last_user = prompt.rsplit("[user]\n").next().unwrap_or(prompt).trim();
    let reply = format!(
        "**MROS Echo** received your message ({} characters).\n\n> {}\n\nThis built-in harness exists to test streaming, persistence and recovery without calling a model. Choose Codex, Claude Code or OpenCode in the model picker to run a real agent.",
        last_user.chars().count(),
        last_user.lines().next().unwrap_or_default()
    );
    let secrets = state.redaction();
    let mut shown = String::new();
    for word in reply.split_inclusive(' ') {
        shown.push_str(word);
        flush(state, message_id, &shown, &secrets);
        tokio::select! {
            _ = tokio::time::sleep(echo_delay()) => {}
            _ = turn.cancel.notified() => return Err(TurnEnd::Cancelled(shown)),
        }
    }
    Ok(reply)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prompt_replays_recent_finished_messages_only() {
        let m = |role: &str, content: &str, status: &str| Message {
            id: "m".into(), chat_id: "c".into(), role: role.into(), content: content.into(),
            status: status.into(), created_at: 0, updated_at: 0, harness_version_id: None,
        };
        let history = vec![m("user", "first", "done"), m("assistant", "partial", "interrupted"), m("assistant", "answer", "done")];
        let prompt = build_prompt(&history, "next");
        assert!(prompt.contains("first") && prompt.contains("answer") && prompt.ends_with("[user]\nnext\n"));
        assert!(!prompt.contains("partial"));
        assert_eq!(build_prompt(&[], "solo"), "solo");
    }
}

//! A local mock model for the runtime adapters' tests (S2.4): no cost, no account. It
//! speaks Anthropic Messages (Claude Code), OpenAI chat completions (OpenCode, through
//! MROS's gateway) and OpenAI Responses (Codex), and plays one exchange: the first time a shell tool is offered it asks
//! the agent to run `command`; once a tool result is back it answers with `final_text`. Every request is kept (its headers, minus values of
//! credentials, and its body) so a test can check what the runtime sent.
//!
//! `model_mock_turns` plays one exchange per MROS turn (S3's acceptance). Each assignment's
//! prompt names its own input file, so the distinct prompts in a conversation say which turn
//! a request is on, also when a later attempt resumes the same session; and a turn is answered
//! once the conversation holds the agent's call of that turn's command. Neither depends on the
//! order a runtime replays its history in (Claude Code reorders and adds to it on `--resume`).
//!
//! `model_mock_scripted` (R1's Gate 1) serves several tickets at once, each its own turns: a
//! conversation's script is the one of the ticket MROS's prompt names (`You are working on an
//! MROS ticket: “<title>”`). An evaluation rollout replays its turn's own prompt, so it gets the
//! same script.
#![allow(dead_code)]
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

pub struct ModelMock {
    pub port: u16,
    pub requests: Arc<Mutex<Vec<Value>>>,
    hold: Arc<Hold>,
}

/// Holding an agent's first model request (one that offers tools) until a test lets it go:
/// the agent is then mid-request, for a test to cancel it or kill MROS.
#[derive(Default)]
struct Hold {
    armed: AtomicBool,
    holding: AtomicBool,
    released: Mutex<bool>,
    wake: Condvar,
}

impl ModelMock {
    pub fn base_url(&self) -> String {
        format!("http://127.0.0.1:{}", self.port)
    }

    pub fn requests(&self) -> Vec<Value> {
        self.requests.lock().unwrap().clone()
    }

    /// Whether an agent's request is being held now.
    pub fn holding(&self) -> bool {
        self.hold.holding.load(Ordering::SeqCst)
    }

    /// Holds every answer from now on, until `release` (the stand-in judge, `judge_mock`).
    pub fn hold_answers(&self) {
        *self.hold.released.lock().unwrap() = false;
        self.hold.armed.store(true, Ordering::SeqCst);
    }

    /// Lets the held request (and any later one) be answered.
    pub fn release(&self) {
        *self.hold.released.lock().unwrap() = true;
        self.hold.wake.notify_all();
    }
}

/// Starts the mock. `command` is what it asks the agent to run; `final_text` what it says
/// after (a test's report line goes there).
pub fn model_mock(command: &str, final_text: &str) -> ModelMock {
    start(vec![(command.to_string(), final_text.to_string())], vec![], false, false)
}

/// The same, holding the agent's first model request until `release`.
pub fn model_mock_held(command: &str, final_text: &str) -> ModelMock {
    start(vec![(command.to_string(), final_text.to_string())], vec![], true, false)
}

/// One exchange per MROS turn: in turn `n` (its `n`th assignment prompt in the conversation)
/// it asks for `turns[n].0`, then answers `turns[n].1`. A turn past the last plays the last.
pub fn model_mock_turns(turns: &[(&str, &str)]) -> ModelMock {
    start(owned(turns), vec![], false, false)
}

/// Each ticket its own turns, by its title (`model_mock_turns` for each); a conversation of no
/// listed ticket (a chat's, say) plays `default`. As there, a turn past a script's last plays
/// its last, and a command the conversation already ran isn't asked for again: such a turn
/// (a retry's, say) gets the final text alone.
pub fn model_mock_scripted(scripts: &[(&str, &[(&str, &str)])], default: &[(&str, &str)]) -> ModelMock {
    start(owned(default), scripts.iter().map(|(title, turns)| (title.to_string(), owned(turns))).collect(), false, false)
}

/// The same, also answering MROS's claim judge as `judge_mock` does: one provider for a team and a
/// judge on the same model (R3-GATE version 3's Colima opt-in), so the judge is the team's model.
pub fn model_mock_scripted_judging(scripts: &[(&str, &[(&str, &str)])], default: &[(&str, &str)]) -> ModelMock {
    start(owned(default), scripts.iter().map(|(title, turns)| (title.to_string(), owned(turns))).collect(), false, true)
}

/// Whether a request is one of MROS's claim judge's: its system prompt one of the judge's, and no tools.
fn judge_request(body: &Value) -> bool {
    let system = body["messages"].as_array().into_iter().flatten().find(|m| m["role"] == "system").and_then(|m| m["content"].as_str()).unwrap_or_default();
    system.starts_with("You judge ") && system.contains("for MROS, a research tool.") && body["tools"].as_array().is_none_or(|t| t.is_empty())
}

fn owned(turns: &[(&str, &str)]) -> Turns {
    turns.iter().map(|(c, f)| (c.to_string(), f.to_string())).collect()
}

/// What starts every MROS assignment prompt (`runtimes::prompt`).
const PROMPT: &str = "You are working on an MROS ticket";

/// Every reply's ids are its own: a runtime that resumes a session (Claude Code) drops a tool
/// call whose id it has seen before.
static NEXT_ID: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(1);

type Turns = Vec<(String, String)>;
/// Tickets' own turns, by title (`model_mock_scripted`).
type Scripts = Vec<(String, Turns)>;

fn start(turns: Turns, scripts: Scripts, held: bool, judging: bool) -> ModelMock {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let requests = Arc::new(Mutex::new(vec![]));
    let hold = Arc::new(Hold::default());
    hold.armed.store(held, Ordering::SeqCst);
    let (seen, turns, scripts, h) = (requests.clone(), Arc::new(turns), Arc::new(scripts), hold.clone());
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let (seen, turns, scripts, h) = (seen.clone(), turns.clone(), scripts.clone(), h.clone());
            std::thread::spawn(move || {
                let _ = serve(stream, &seen, &turns, &scripts, &h, judging);
            });
        }
    });
    ModelMock { port, requests, hold }
}

/// The turns of the ticket a conversation's first MROS prompt names, if it is scripted.
fn scripted<'a>(scripts: &'a Scripts, default: &'a Turns, prompts: &[String]) -> &'a Turns {
    const NAMED: &str = "You are working on an MROS ticket: “";
    let title = prompts.iter().find_map(|p| p.split_once(NAMED).and_then(|(_, rest)| rest.split_once('”')).map(|(t, _)| t.to_string()));
    title.and_then(|t| scripts.iter().find(|(s, _)| *s == t)).map(|(_, turns)| turns).unwrap_or(default)
}

/// Every string inside a JSON value, joined.
fn texts(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Array(a) => a.iter().map(texts).collect::<Vec<_>>().join("\n"),
        Value::Object(o) => o.values().map(texts).collect::<Vec<_>>().join("\n"),
        _ => String::new(),
    }
}

/// An MROS prompt's identity: its text up to the assignment's own input file.
fn prompt_key(text: &str) -> Option<String> {
    let at = text.find(PROMPT)?;
    let rest = &text[at..];
    let end = rest.find("input.json").map(|i| i + "input.json".len()).unwrap_or(rest.len().min(400));
    Some(rest[..end].to_string())
}

/// The exchange for a conversation, from the texts of its user messages and of the agent's
/// tool calls: the command to ask for (when this turn's isn't among the calls yet), and the
/// turn's final text.
fn pick<'a>(turns: &'a Turns, prompts: &[String], calls: &[String], whole: &str) -> (Option<String>, &'a str) {
    let mut seen: Vec<String> = vec![];
    for key in prompts.iter().filter_map(|p| prompt_key(p)) {
        if !seen.contains(&key) {
            seen.push(key);
        }
    }
    // A conversation without MROS's prompt (a chat's, say) is one turn.
    let turn = seen.len().saturating_sub(1).min(turns.len() - 1);
    let (command, final_text) = (&turns[turn].0, &turns[turn].1);
    // A command chosen by what the request holds (`IF_TITLE`), as a final text is: R1.9a's agent
    // does its work one way or another by its harness.
    let command = by_title(command, whole);
    if calls.iter().any(|c| c.contains(command.as_str())) { (None, final_text.as_str()) } else { (Some(command), final_text.as_str()) }
}

/// A tool call's arguments as text, whether an object or a JSON string of one.
fn arguments(v: &Value) -> String {
    match v.as_str().map(serde_json::from_str::<Value>) {
        Some(Ok(parsed)) => texts(&parsed),
        Some(Err(_)) => v.as_str().unwrap_or_default().to_string(),
        None => texts(v),
    }
}

fn serve(stream: TcpStream, seen: &Mutex<Vec<Value>>, turns: &Turns, scripts: &Scripts, hold: &Hold, judging: bool) -> std::io::Result<()> {
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut line = String::new();
    reader.read_line(&mut line)?;
    let mut parts = line.split_whitespace();
    let (method, path) = (parts.next().unwrap_or_default().to_string(), parts.next().unwrap_or_default().to_string());
    let mut headers = serde_json::Map::new();
    let mut length = 0usize;
    loop {
        let mut h = String::new();
        reader.read_line(&mut h)?;
        let h = h.trim_end();
        if h.is_empty() {
            break;
        }
        if let Some((k, v)) = h.split_once(':') {
            let (k, v) = (k.trim().to_ascii_lowercase(), v.trim().to_string());
            if k == "content-length" {
                length = v.parse().unwrap_or(0);
            }
            // Credentials are kept as "present", never as their value... except a test
            // needs to know the right one arrived, so it is kept hashed.
            let shown = if matches!(k.as_str(), "authorization" | "x-api-key" | "cookie") { json!({ "sha256": sha(&v) }) } else { json!(v) };
            headers.insert(k, shown);
        }
    }
    let mut body = vec![0u8; length];
    reader.read_exact(&mut body)?;
    let body: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
    seen.lock().unwrap().push(json!({ "method": method, "path": path, "headers": headers, "body": body }));
    // For debugging a runtime's conversation: `MROS_TEST_MOCK_DUMP=<dir>` keeps each request.
    if let Some(dir) = std::env::var_os("MROS_TEST_MOCK_DUMP") {
        let n = seen.lock().unwrap().len();
        let _ = std::fs::create_dir_all(&dir);
        let _ = std::fs::write(std::path::Path::new(&dir).join(format!("{n:03}.json")), serde_json::to_vec_pretty(&body).unwrap_or_default());
    }
    let offers_tools = body["tools"].as_array().is_some_and(|t| !t.is_empty());
    if offers_tools && hold.armed.compare_exchange(true, false, Ordering::SeqCst, Ordering::SeqCst).is_ok() {
        hold.holding.store(true, Ordering::SeqCst);
        let mut released = hold.released.lock().unwrap();
        let deadline = std::time::Instant::now() + Duration::from_secs(300);
        while !*released && std::time::Instant::now() < deadline {
            released = hold.wake.wait_timeout(released, Duration::from_millis(200)).unwrap().0;
        }
        drop(released);
        hold.holding.store(false, Ordering::SeqCst);
    }
    let mut out = stream;
    let route = path.split('?').next().unwrap_or_default();
    if method == "POST" && route.ends_with("/messages/count_tokens") {
        return respond(&mut out, "200 OK", "application/json", &json!({ "input_tokens": 42 }).to_string());
    }
    if method == "POST" && route.ends_with("/messages") {
        return messages(&mut out, &body, turns, scripts);
    }
    if method == "POST" && route.ends_with("/chat/completions") {
        if judging && judge_request(&body) {
            return respond(&mut out, "200 OK", "application/json", &judge_reply(&body).to_string());
        }
        return chat(&mut out, &body, turns, scripts);
    }
    if method == "POST" && route.ends_with("/responses") {
        return responses(&mut out, &body, turns, scripts);
    }
    if method == "GET" && route.ends_with("/models") {
        // Meta's models too, so MROS's free connection check passes against the mock.
        let ids = ["mock-model", "muse-spark-1.3", "muse-wonder-1.0", "muse-spark-1.3-contributor"];
        let data: Vec<Value> = ids.iter().map(|id| json!({ "id": id, "object": "model", "owned_by": "mock" })).collect();
        return respond(&mut out, "200 OK", "application/json", &json!({ "object": "list", "data": data }).to_string());
    }
    respond(&mut out, "404 Not Found", "application/json", &json!({ "error": { "message": format!("no {route}") } }).to_string())
}

pub fn sha(text: &str) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(text.as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
}

fn respond(out: &mut TcpStream, status: &str, kind: &str, body: &str) -> std::io::Result<()> {
    write!(out, "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len())?;
    out.flush()
}

fn offers(body: &Value, tool: &str) -> bool {
    body["tools"].as_array().is_some_and(|ts| ts.iter().any(|t| t["name"] == tool))
}

/// Anthropic Messages, streamed.
fn messages(out: &mut TcpStream, body: &Value, turns: &Turns, scripts: &Scripts) -> std::io::Result<()> {
    let n = NEXT_ID.fetch_add(1, Ordering::SeqCst);
    let (msg_id, toolu_id) = (format!("msg_mock_{n}"), format!("toolu_mock_{n}"));
    let (msg_id, toolu_id) = (msg_id.as_str(), toolu_id.as_str());
    let model = body["model"].as_str().unwrap_or("mock-model");
    let all: Vec<&Value> = body["messages"].as_array().into_iter().flatten().collect();
    // A user message's own text: its text blocks, not a tool's result.
    let prompts: Vec<String> = all.iter().filter(|m| m["role"] == "user").map(|m| match &m["content"] {
        Value::Array(blocks) => blocks.iter().filter(|b| b["type"] == "text").map(|b| texts(&b["text"])).collect::<Vec<_>>().join("\n"),
        other => texts(other),
    }).collect();
    let calls: Vec<String> = all.iter().filter(|m| m["role"] == "assistant").flat_map(|m| m["content"].as_array().cloned().unwrap_or_default()).filter(|b| b["type"] == "tool_use").map(|b| arguments(&b["input"])).collect();
    let (ask, final_text) = pick(scripted(scripts, turns, &prompts), &prompts, &calls, &body.to_string());
    let tool = ask.is_some() && offers(body, "Bash");
    let command = ask.unwrap_or_default();
    let mut events = vec![("message_start", json!({ "type": "message_start", "message": { "id": msg_id, "type": "message", "role": "assistant", "model": model, "content": [], "stop_reason": null, "stop_sequence": null, "usage": { "input_tokens": 120, "output_tokens": 1 } } }))];
    if tool {
        events.push(("content_block_start", json!({ "type": "content_block_start", "index": 0, "content_block": { "type": "tool_use", "id": toolu_id, "name": "Bash", "input": {} } })));
        events.push(("content_block_delta", json!({ "type": "content_block_delta", "index": 0, "delta": { "type": "input_json_delta", "partial_json": json!({ "command": command, "description": "run the mock's command" }).to_string() } })));
    } else {
        events.push(("content_block_start", json!({ "type": "content_block_start", "index": 0, "content_block": { "type": "text", "text": "" } })));
        events.push(("content_block_delta", json!({ "type": "content_block_delta", "index": 0, "delta": { "type": "text_delta", "text": final_text } })));
    }
    events.push(("content_block_stop", json!({ "type": "content_block_stop", "index": 0 })));
    events.push(("message_delta", json!({ "type": "message_delta", "delta": { "stop_reason": if tool { "tool_use" } else { "end_turn" }, "stop_sequence": null }, "usage": { "output_tokens": 12 } })));
    events.push(("message_stop", json!({ "type": "message_stop" })));
    let stream: String = events.iter().map(|(e, d)| format!("event: {e}\ndata: {d}\n\n")).collect();
    write!(out, "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-cache\r\nConnection: close\r\n\r\n{stream}")?;
    out.flush()
}

/// A shell tool among the tools offered (OpenAI's function format), with arguments built
/// from its schema: the command, and any other required text.
fn shell_call(body: &Value, command: &str) -> Option<(String, Value)> {
    let tools = body["tools"].as_array()?;
    for wanted in ["bash", "shell", "exec_command", "shell_command"] {
        for t in tools {
            let f = if t["function"].is_object() { &t["function"] } else { t };
            if f["name"].as_str().is_some_and(|n| n.eq_ignore_ascii_case(wanted)) {
                let schema = if f["parameters"].is_object() { &f["parameters"] } else { &f["input_schema"] };
                let mut args = serde_json::Map::new();
                args.insert("command".into(), if schema["properties"]["command"]["type"] == "array" { json!(["bash", "-lc", command]) } else { json!(command) });
                for r in schema["required"].as_array().into_iter().flatten().filter_map(Value::as_str) {
                    if !args.contains_key(r) && schema["properties"][r]["type"] == "string" {
                        args.insert(r.into(), json!("run the mock's command"));
                    }
                }
                return Some((f["name"].as_str().unwrap_or(wanted).to_string(), Value::Object(args)));
            }
        }
    }
    None
}

/// A final text's report that depends on the harness (R1.4's TaskBench): what follows this
/// marker is kept only when the turn's request holds the mock improver's guardrail.
pub const IF_GUARDRAIL: &str = "@@IF-GUARDRAIL@@";
/// The line the mock improver adds to a harness's guardrails.
pub const GUARDRAIL: &str = "MROS-MOCK-GUARDRAIL";
/// The opposite (R1.4b): what follows is kept only when the request does NOT hold the
/// guardrail, so a turn that went right under the base breaks under the improver's harness.
pub const UNLESS_GUARDRAIL: &str = "@@UNLESS-GUARDRAIL@@";
/// A final text chosen by what the request holds: `@@IF-TITLE:<text>@@<when its request holds the
/// text>@@ELSE@@<otherwise>`, before the guardrail markers apply. The otherwise part may itself be
/// one (the first `@@ELSE@@` ends the first part).
pub const IF_TITLE: &str = "@@IF-TITLE:";
pub const ELSE: &str = "@@ELSE@@";

fn by_title(text: &str, whole: &str) -> String {
    let Some(rest) = text.strip_prefix(IF_TITLE) else { return text.to_string() };
    let Some((title, rest)) = rest.split_once("@@") else { return text.to_string() };
    let (yes, no) = rest.split_once(ELSE).unwrap_or((rest, ""));
    if whole.contains(title) { by_title(yes, whole) } else { by_title(no, whole) }
}
/// Harness²'s improver (its fixed prompt): add a reporting guardrail to the harness it was
/// given, or take it out of one that has it (so a turn the guardrail breaks can be repaired:
/// R1.6's second run, on the adopted version), and save the reply Harness² reads. Its lesson
/// has the cue, lesson, evidence and confidence lines Harness²'s reflection keeps a library
/// entry for (R1.6), with this mark. For a task whose prompt holds `SWAP_SKILLS` (R1.7), it
/// swaps skills instead: it copies `orx-beta` unchanged from the skill catalog it is offered and
/// drops `orx-alpha`. Given a development task's failure record (the R1 revision) that says to read
/// the project's README, it writes that sentence, from the record, as its guardrail
/// (`EVIDENCE_GUARDRAIL`); given none, it writes the reporting guardrail, which helps nothing there.
pub const LESSON: &str = "MROS-MOCK-LESSON";
/// The mark of a guardrail the mock improver derived from a failure record (R1.9a).
pub const EVIDENCE_GUARDRAIL: &str = "MROS-EVIDENCE-GUARDRAIL";
pub const SWAP_SKILLS: &str = "MROS-SWAP-SKILLS";
const IMPROVER_EDIT: &str = r#"mkdir -p output && if [ -d context/harness ]; then if grep -q MROS-SWAP-SKILLS context/task.md 2>/dev/null && [ -d context/source/skill-catalog/orx-beta ]; then rm -rf context/harness/skills/orx-alpha; mkdir -p context/harness/skills; cp -R context/source/skill-catalog/orx-beta context/harness/skills/orx-beta; elif grep -qs 'Read README.md' context/source/failure-record.md; then printf -- '- MROS-EVIDENCE-GUARDRAIL: %s\n' "$(grep -o 'Read README.md[^.]*[.]' context/source/failure-record.md | head -1)" >> context/harness/guardrails.md; elif grep -q MROS-MOCK-GUARDRAIL context/harness/guardrails.md 2>/dev/null; then grep -v MROS-MOCK-GUARDRAIL context/harness/guardrails.md > guardrails.tmp; mv guardrails.tmp context/harness/guardrails.md; else printf -- '- MROS-MOCK-GUARDRAIL: end every turn with its MROS-REPORT line.
' >> context/harness/guardrails.md; fi; fi; printf '<notes>Added a reporting guardrail.</notes>
```choice
A
```
<why>A ends its turns with a report.</why>
<experience>
cue: MROS-MOCK-LESSON a research turn that ends without its MROS-REPORT line
lesson: end every turn with its MROS-REPORT line, so its work is accounted for
evidence: the rollout under the base harness ended without a report, and the one under the guardrail ended with one
confidence: high, for this one observed contrast
</experience>
' > output/answer.md"#;
const IMPROVER_FINAL: &str = "<notes>Added a reporting guardrail.</notes>\n<experience>\ncue: MROS-MOCK-LESSON a research turn that ends without its MROS-REPORT line\nlesson: end every turn with its MROS-REPORT line, so its work is accounted for\nevidence: the rollout under the base harness ended without a report, and the one under the guardrail ended with one\nconfidence: high, for this one observed contrast\n</experience>";

/// OpenAI chat completions, streamed or not.
fn chat(out: &mut TcpStream, body: &Value, turns: &Turns, scripts: &Scripts) -> std::io::Result<()> {
    let n = NEXT_ID.fetch_add(1, Ordering::SeqCst);
    let (chat_id, call_id) = (format!("chatcmpl-mock-{n}"), format!("call_mock_{n}"));
    let (chat_id, call_id) = (chat_id.as_str(), call_id.as_str());
    let model = body["model"].as_str().unwrap_or("mock-model");
    let all: Vec<&Value> = body["messages"].as_array().into_iter().flatten().collect();
    let prompts: Vec<String> = all.iter().filter(|m| m["role"] == "user").map(|m| texts(&m["content"])).collect();
    let calls: Vec<String> = all.iter().filter(|m| m["role"] == "assistant").flat_map(|m| m["tool_calls"].as_array().cloned().unwrap_or_default()).map(|c| arguments(&c["function"]["arguments"])).collect();
    let whole = body.to_string();
    // MROS's tool-call test (`providers::compat_test`): add(17, 25), then the sum.
    let compat = whole.contains("You are a compatibility test.");
    let (ask, final_text): (Option<String>, String) = if compat {
        let answered = all.iter().any(|m| m["role"] == "tool");
        (None, if answered { "The sum is 42.".to_string() } else { String::new() })
    } else if whole.contains("Read MISSION.md first") {
        let answered = all.iter().any(|m| m["role"] == "tool");
        if answered { (None, IMPROVER_FINAL.to_string()) } else { (Some(IMPROVER_EDIT.to_string()), String::new()) }
    } else {
        let (ask, final_text) = pick(scripted(scripts, turns, &prompts), &prompts, &calls, &whole);
        let final_text = by_title(final_text, &whole);
        let final_text = match final_text.split_once(IF_GUARDRAIL) {
            Some((before, after)) if whole.contains(GUARDRAIL) => format!("{before}{after}"),
            Some((before, _)) => before.to_string(),
            None => final_text.to_string(),
        };
        let final_text = match final_text.split_once(UNLESS_GUARDRAIL) {
            Some((before, after)) if !whole.contains(GUARDRAIL) => format!("{before}{after}"),
            Some((before, _)) => before.to_string(),
            None => final_text,
        };
        (ask, final_text)
    };
    let final_text = final_text.as_str();
    let call = if compat && !all.iter().any(|m| m["role"] == "tool") { Some(("add".to_string(), json!({ "a": 17, "b": 25 }))) } else { ask.as_deref().and_then(|command| shell_call(body, command)) };
    let usage = json!({ "prompt_tokens": 120, "completion_tokens": 12, "total_tokens": 132 });
    let base = json!({ "id": chat_id, "object": "chat.completion.chunk", "created": 0, "model": model });
    let with = |extra: Value| {
        let mut v = base.clone();
        for (k, x) in extra.as_object().unwrap() {
            v[k] = x.clone();
        }
        v
    };
    if body["stream"] != true {
        let message = match &call {
            Some((name, args)) => json!({ "role": "assistant", "content": null, "tool_calls": [ { "id": call_id, "type": "function", "function": { "name": name, "arguments": args.to_string() } } ] }),
            None => json!({ "role": "assistant", "content": final_text }),
        };
        let reply = with(json!({ "object": "chat.completion", "choices": [ { "index": 0, "message": message, "finish_reason": if call.is_some() { "tool_calls" } else { "stop" } } ], "usage": usage }));
        return respond(out, "200 OK", "application/json", &reply.to_string());
    }
    let mut chunks = vec![];
    match &call {
        Some((name, args)) => {
            chunks.push(with(json!({ "choices": [ { "index": 0, "delta": { "role": "assistant", "tool_calls": [ { "index": 0, "id": call_id, "type": "function", "function": { "name": name, "arguments": args.to_string() } } ] }, "finish_reason": null } ] })));
            chunks.push(with(json!({ "choices": [ { "index": 0, "delta": {}, "finish_reason": "tool_calls" } ] })));
        }
        None => {
            chunks.push(with(json!({ "choices": [ { "index": 0, "delta": { "role": "assistant", "content": final_text }, "finish_reason": null } ] })));
            chunks.push(with(json!({ "choices": [ { "index": 0, "delta": {}, "finish_reason": "stop" } ] })));
        }
    }
    chunks.push(with(json!({ "choices": [], "usage": usage })));
    let stream: String = chunks.iter().map(|c| format!("data: {c}\n\n")).collect::<String>() + "data: [DONE]\n\n";
    write!(out, "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-cache\r\nConnection: close\r\n\r\n{stream}")?;
    out.flush()
}

/// OpenAI Responses, streamed (Codex speaks nothing else).
fn responses(out: &mut TcpStream, body: &Value, turns: &Turns, scripts: &Scripts) -> std::io::Result<()> {
    let n = NEXT_ID.fetch_add(1, Ordering::SeqCst);
    let (fc_id, call_id, msg_id, resp_id) = (format!("fc_mock_{n}"), format!("call_mock_{n}"), format!("msg_mock_{n}"), format!("resp_mock_{n}"));
    let (fc_id, call_id, msg_id, resp_id) = (fc_id.as_str(), call_id.as_str(), msg_id.as_str(), resp_id.as_str());
    let model = body["model"].as_str().unwrap_or("mock-model");
    let all: Vec<&Value> = body["input"].as_array().into_iter().flatten().collect();
    let prompts: Vec<String> = all.iter().filter(|i| i["role"] == "user").map(|i| texts(&i["content"])).collect();
    let calls: Vec<String> = all.iter().filter(|i| matches!(i["type"].as_str(), Some("function_call" | "custom_tool_call"))).map(|i| if i["arguments"].is_null() { texts(&i["input"]) } else { arguments(&i["arguments"]) }).collect();
    let (ask, final_text) = pick(scripted(scripts, turns, &prompts), &prompts, &calls, &body.to_string());
    let call = ask.and_then(|command| shell_call(body, &command));
    let usage = json!({ "input_tokens": 120, "input_tokens_details": { "cached_tokens": 0 }, "output_tokens": 12, "output_tokens_details": { "reasoning_tokens": 7 }, "total_tokens": 132 });
    let item = match &call {
        Some((name, args)) => {
            // Codex's exec_command takes `cmd`.
            let mut args = args.clone();
            if let Some(c) = args.as_object_mut().and_then(|o| o.remove("command")) {
                args["cmd"] = c;
            }
            json!({ "id": fc_id, "type": "function_call", "status": "completed", "call_id": call_id, "name": name, "arguments": args.to_string() })
        }
        None => json!({ "id": msg_id, "type": "message", "status": "completed", "role": "assistant", "content": [ { "type": "output_text", "text": final_text, "annotations": [] } ] }),
    };
    let response = json!({ "id": resp_id, "object": "response", "created_at": 0, "status": "in_progress", "model": model, "output": [] });
    let mut events = vec![
        ("response.created", json!({ "type": "response.created", "response": response })),
        ("response.in_progress", json!({ "type": "response.in_progress", "response": response })),
    ];
    if call.is_some() {
        let mut started = item.clone();
        started["status"] = json!("in_progress");
        started["arguments"] = json!("");
        events.push(("response.output_item.added", json!({ "type": "response.output_item.added", "output_index": 0, "item": started })));
        events.push(("response.function_call_arguments.delta", json!({ "type": "response.function_call_arguments.delta", "item_id": fc_id, "output_index": 0, "delta": item["arguments"] })));
        events.push(("response.function_call_arguments.done", json!({ "type": "response.function_call_arguments.done", "item_id": fc_id, "output_index": 0, "arguments": item["arguments"] })));
    } else {
        events.push(("response.output_item.added", json!({ "type": "response.output_item.added", "output_index": 0, "item": { "id": msg_id, "type": "message", "status": "in_progress", "role": "assistant", "content": [] } })));
        events.push(("response.content_part.added", json!({ "type": "response.content_part.added", "item_id": msg_id, "output_index": 0, "content_index": 0, "part": { "type": "output_text", "text": "", "annotations": [] } })));
        events.push(("response.output_text.delta", json!({ "type": "response.output_text.delta", "item_id": msg_id, "output_index": 0, "content_index": 0, "delta": final_text })));
        events.push(("response.output_text.done", json!({ "type": "response.output_text.done", "item_id": msg_id, "output_index": 0, "content_index": 0, "text": final_text })));
        events.push(("response.content_part.done", json!({ "type": "response.content_part.done", "item_id": msg_id, "output_index": 0, "content_index": 0, "part": item["content"][0] })));
    }
    events.push(("response.output_item.done", json!({ "type": "response.output_item.done", "output_index": 0, "item": item })));
    let mut done = response.clone();
    done["status"] = json!("completed");
    done["output"] = json!([item]);
    done["usage"] = usage;
    events.push(("response.completed", json!({ "type": "response.completed", "response": done })));
    let stream: String = events.iter().map(|(e, d)| format!("event: {e}\ndata: {d}\n\n")).collect();
    write!(out, "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-cache\r\nConnection: close\r\n\r\n{stream}")?;
    out.flush()
}

/// A stand-in for MROS's claim judge (R2.5): each chat completion is answered with the verdict
/// a marker in its input names, `[[<verdict> <passage kind>]]` (`[[gaps]]` for a quality
/// aspect), else its aspect's word for no problem (supports, relevant, adequate, sound);
/// `[[garbage]]` answers with no verdict.
/// Held, it answers nothing until `release`. Every request is kept, as `model_mock` keeps them.
pub fn judge_mock(held: bool) -> ModelMock {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let requests = Arc::new(Mutex::new(vec![]));
    let hold = Arc::new(Hold::default());
    hold.armed.store(held, Ordering::SeqCst);
    let (seen, h) = (requests.clone(), hold.clone());
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let (seen, h) = (seen.clone(), h.clone());
            std::thread::spawn(move || {
                let _ = judge_serve(stream, &seen, &h);
            });
        }
    });
    ModelMock { port, requests, hold }
}

fn judge_serve(stream: TcpStream, seen: &Mutex<Vec<Value>>, hold: &Hold) -> std::io::Result<()> {
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut line = String::new();
    reader.read_line(&mut line)?;
    let mut parts = line.split_whitespace();
    let (method, path) = (parts.next().unwrap_or_default().to_string(), parts.next().unwrap_or_default().to_string());
    let mut length = 0usize;
    loop {
        let mut h = String::new();
        reader.read_line(&mut h)?;
        let h = h.trim_end();
        if h.is_empty() {
            break;
        }
        if let Some((k, v)) = h.split_once(':') {
            if k.trim().eq_ignore_ascii_case("content-length") {
                length = v.trim().parse().unwrap_or(0);
            }
        }
    }
    let mut body = vec![0u8; length];
    reader.read_exact(&mut body)?;
    let body: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
    seen.lock().unwrap().push(json!({ "method": method, "path": path, "body": body }));
    let mut out = stream;
    if !path.ends_with("/chat/completions") {
        return respond(&mut out, "404 Not Found", "application/json", "{}");
    }
    if hold.armed.load(Ordering::SeqCst) {
        hold.holding.store(true, Ordering::SeqCst);
        let mut released = hold.released.lock().unwrap();
        let deadline = std::time::Instant::now() + Duration::from_secs(300);
        while !*released && std::time::Instant::now() < deadline {
            released = hold.wake.wait_timeout(released, Duration::from_millis(200)).unwrap().0;
        }
        drop(released);
        hold.holding.store(false, Ordering::SeqCst);
    }
    respond(&mut out, "200 OK", "application/json", &judge_reply(&body).to_string())
}

/// The stand-in judge's answer to one of MROS's judge requests: by its claim's marker, else its
/// aspect's word for "no problem" (R3.3b: an inference by its conclusion's own marker).
fn judge_reply(body: &Value) -> Value {
    let user = body["messages"].as_array().into_iter().flatten().find(|m| m["role"] == "user").and_then(|m| m["content"].as_str()).unwrap_or_default().to_string();
    let system = body["messages"].as_array().into_iter().flatten().find(|m| m["role"] == "system").and_then(|m| m["content"].as_str()).unwrap_or_default().to_string();
    // R3.3b: an inference is judged by its conclusion's own marker alone (never a premise's), and
    // follows without one; a second word says what absence it asserts.
    if system.starts_with("You judge reasoning") {
        let conclusion = user.split_once("<<<CONCLUSION\n").and_then(|(_, rest)| rest.split_once("\nCONCLUSION>>>")).map(|(c, _)| c.to_string()).unwrap_or_default();
        let marker = conclusion.find("[[").and_then(|a| conclusion[a + 2..].find("]]").map(|b| conclusion[a + 2..a + 2 + b].to_string()));
        let mut words = marker.as_deref().unwrap_or("follows").split_whitespace();
        let verdict = words.next().unwrap_or("follows").to_string();
        let absence = words.next().filter(|w| *w == "paper" || *w == "field").unwrap_or("none").to_string();
        let content = json!({ "verdict": verdict, "absence": absence, "reason": "the stand-in's verdict" }).to_string();
        let reply = json!({ "id": "judge-1", "object": "chat.completion", "created": 0, "model": body["model"], "choices": [ { "index": 0, "message": { "role": "assistant", "content": content }, "finish_reason": "stop" } ], "usage": { "prompt_tokens": 300, "completion_tokens": 40, "total_tokens": 340 } });
        return reply;
    }
    let marker = user.find("[[").and_then(|a| user[a + 2..].find("]]").map(|b| user[a + 2..a + 2 + b].to_string()));
    let content = match marker.as_deref() {
        Some("garbage") => "I would rather not decide.".to_string(),
        Some(m) => {
            let mut words = m.split_whitespace();
            let verdict = words.next().unwrap_or("uncertain");
            json!({ "verdict": verdict, "passageKind": words.next().unwrap_or("reported-result"), "reason": "the stand-in's verdict", "gaps": [], "issues": [] }).to_string()
        }
        // No marker: the aspect's own word for "no problem", by its system prompt. A paper-claim
        // (as a calibration's generated cases are) is judged as such a case should be: a quote
        // not in its passage doesn't support it, and a claim other than its quote contradicts it.
        None => {
            let system = body["messages"].as_array().into_iter().flatten().find(|m| m["role"] == "system").and_then(|m| m["content"].as_str()).unwrap_or_default();
            let block = |name: &str| user.split_once(&format!("<<<{name}\n")).and_then(|(_, rest)| rest.split_once(&format!("\n{name}>>>"))).map(|(b, _)| b.to_string()).unwrap_or_default();
            let verdict = if system.contains("bears on a research question") {
                "relevant"
            } else if system.contains("search record") {
                "adequate"
            } else if system.contains("experimental designs") {
                "sound"
            } else if user.contains("The claim, a paper-claim") && !block("PASSAGE").contains(&block("QUOTE")) {
                "does-not-support"
            } else if user.contains("The claim, a paper-claim") && block("CLAIM") != block("QUOTE") {
                "contradicts"
            } else {
                "supports"
            };
            json!({ "verdict": verdict, "passageKind": "reported-result", "reason": "the stand-in's verdict" }).to_string()
        }
    };
    let reply = json!({ "id": "judge-1", "object": "chat.completion", "created": 0, "model": body["model"], "choices": [ { "index": 0, "message": { "role": "assistant", "content": content }, "finish_reason": "stop" } ], "usage": { "prompt_tokens": 300, "completion_tokens": 40, "total_tokens": 340 } });
    reply
}

//! The model gateway: the only way a model-backed job reaches a model provider.
//!
//! A job gets a grant token, never a provider key. For each request the gateway checks
//! the grant's model list, refuses parameters the provider would reject, caps the
//! output tokens, and reserves the call's worst-case cost against the approval's
//! ceiling before anything is sent. It then adds the key from the secret store,
//! streams the provider's answer back, and settles the reservation from the usage the
//! provider reports. A call whose usage never arrives is charged its full reservation,
//! never zero.
//!
//! The ledger keeps metadata only (tokens, cost, status, timing, a hash of the request),
//! never a prompt, a completion or a header.
//!
//! Grants are authoritative only in this process's memory: the grants table is a record,
//! so a row inserted into the database grants nothing, revocation cannot be undone there,
//! and every grant ends when MROS stops. The highest spend seen per approval is also kept
//! in memory, so deleting ledger rows does not free budget while MROS runs.
use crate::providers::{self, ModelDef, ProviderDef};
use crate::server::Shared;
use crate::store::{Approval, CallEnd, CallStart, Grant, Reservation};
use anyhow::{bail, Context, Result};
use axum::body::{Body, Bytes};
use axum::extract::{DefaultBodyLimit, State};
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use futures::StreamExt;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

/// Requests carry whole conversations; 1M-token contexts are a few MB of JSON.
const MAX_REQUEST_BYTES: usize = 64 * 1024 * 1024;
const MAX_ERROR_BYTES: usize = 64 * 1024;

struct Live {
    token: String,
    token_sha256: String,
    grant: Grant,
}

/// Live grants by id, with their tokens (kept for redaction). In memory only.
fn live() -> &'static Mutex<HashMap<String, Live>> {
    static LIVE: OnceLock<Mutex<HashMap<String, Live>>> = OnceLock::new();
    LIVE.get_or_init(Default::default)
}

/// The highest spend this process has seen per approval.
fn floors() -> &'static Mutex<HashMap<String, f64>> {
    static FLOORS: OnceLock<Mutex<HashMap<String, f64>>> = OnceLock::new();
    FLOORS.get_or_init(Default::default)
}

fn floor(approval_id: &str) -> f64 {
    floors().lock().map(|f| f.get(approval_id).copied().unwrap_or(0.0)).unwrap_or(0.0)
}

fn raise_floor(approval_id: &str, spent: f64) {
    if let Ok(mut f) = floors().lock() {
        let entry = f.entry(approval_id.to_string()).or_insert(0.0);
        *entry = entry.max(spent);
    }
}

pub fn live_tokens() -> Vec<(String, String)> {
    live().lock().map(|l| l.values().map(|v| ("MROS_GATEWAY_TOKEN".to_string(), v.token.clone())).collect()).unwrap_or_default()
}

/// What an approval holds back for a role no other role may spend, from its own signed subject:
/// a mandate's rubric judge (R1.1c) and claim judge (R2.5), from its limits; a TaskBench run's
/// claim judge (R3.3), from the shares its card bound. Every other role shares what's left.
pub fn held_shares(approval: &crate::store::Approval) -> Vec<(&'static str, f64)> {
    // R3.6: a continuation's card holds its claim judge's share as a mandate's does.
    if approval.kind == crate::engine::MANDATE_KIND || approval.kind == crate::engine::continuation::KIND {
        [("judge", "judgeUsd"), ("verifier", "verifyUsd")].iter().filter_map(|(role, key)| approval.subject["limits"][*key].as_f64().filter(|v| *v > 0.0).map(|v| (*role, v))).collect()
    } else if approval.kind == crate::improve::APPROVAL_KIND {
        approval.subject["run"]["shares"]["verifier"].as_f64().filter(|v| *v > 0.0).map(|v| vec![("verifier", v)]).unwrap_or_default()
    } else {
        vec![]
    }
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    // I1.3a: one buffer, no allocation per byte (every signature check hashes with it).
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(64);
    for b in Sha256::digest(bytes) {
        out.push(HEX[usize::from(b >> 4)] as char);
        out.push(HEX[usize::from(b & 15)] as char);
    }
    out
}

/// A token for one role of one job under an approval that is approved (or in use).
#[allow(clippy::too_many_arguments)]
pub fn issue(state: &Shared, approval: &Approval, run_id: Option<&str>, role: &str, provider: &str, models: &[String], max_output_tokens: u64, budget_usd: Option<f64>, ttl: Duration) -> Result<(Grant, String)> {
    if !crate::integrity::approval_valid(&state.secrets, approval) {
        bail!("approval {} is not a verified approval ({})", approval.id, approval.status);
    }
    let def = providers::get(provider).context("unknown provider")?;
    if def.kind != "model-api" {
        bail!("{} is not a model API", def.name);
    }
    if models.is_empty() || models.iter().any(|m| def.model(m).is_none()) {
        bail!("every model must be one of {}'s listed models", def.name);
    }
    let token = format!("mros_gw_{}{}", uuid::Uuid::new_v4().simple(), uuid::Uuid::new_v4().simple());
    let token_sha256 = sha256_hex(token.as_bytes());
    let grant = state.store.insert_grant(&token_sha256, &approval.id, run_id, role, provider, models, max_output_tokens as i64, budget_usd, ttl.as_millis() as i64)?;
    live().lock().unwrap().insert(grant.id.clone(), Live { token: token.clone(), token_sha256, grant: grant.clone() });
    Ok((grant, token))
}

pub fn revoke_for_run(state: &Shared, run_id: &str) {
    let _ = state.store.revoke_grants_for_run(run_id);
    live().lock().unwrap().retain(|_, l| l.grant.run_id.as_deref() != Some(run_id));
}

pub fn revoke_for_approval(state: &Shared, approval_id: &str) {
    let _ = state.store.revoke_grants_for_approval(approval_id);
    live().lock().unwrap().retain(|_, l| l.grant.approval_id != approval_id);
}

// ---------- the HTTP face, for jobs

pub fn router(state: Shared) -> Router {
    Router::new()
        .route("/healthz", get(|| async { "ok" }))
        .route("/v1/models", get(list_models))
        .route("/v1/chat/completions", post(chat_completions))
        .layer(DefaultBodyLimit::max(MAX_REQUEST_BYTES))
        .with_state(state)
}

/// `MROS_GATEWAY_PORT`, else any free port, on loopback only.
pub async fn bind() -> std::io::Result<tokio::net::TcpListener> {
    let port = std::env::var("MROS_GATEWAY_PORT").ok().and_then(|p| p.parse().ok()).unwrap_or(0u16);
    tokio::net::TcpListener::bind(("127.0.0.1", port)).await
}

pub async fn serve(state: Shared, listener: tokio::net::TcpListener) {
    if let Err(e) = axum::serve(listener, router(state)).await {
        eprintln!("mros: model gateway stopped: {e}");
    }
}

fn error(status: StatusCode, kind: &str, message: impl Into<String>) -> Response {
    (status, Json(json!({ "error": { "message": message.into(), "type": kind, "code": kind } }))).into_response()
}

/// A grant this process issued, not revoked and not expired; the database is not consulted.
fn authorize(_state: &Shared, headers: &HeaderMap) -> Option<Grant> {
    let token = headers.get(header::AUTHORIZATION)?.to_str().ok()?.strip_prefix("Bearer ")?.trim();
    let sha = sha256_hex(token.as_bytes());
    let live = live().lock().ok()?;
    let found = live.values().find(|l| crate::auth::tokens_match(&l.token_sha256, &sha))?;
    (found.grant.expires_at > crate::store::now_ms()).then(|| found.grant.clone())
}

async fn list_models(State(s): State<Shared>, headers: HeaderMap) -> Response {
    let Some(grant) = authorize(&s, &headers) else {
        return error(StatusCode::UNAUTHORIZED, "mros_invalid_grant", "missing, expired or revoked MROS gateway token");
    };
    let data: Vec<Value> = grant.models.iter().map(|m| json!({ "id": m, "object": "model", "owned_by": grant.provider })).collect();
    Json(json!({ "object": "list", "data": data })).into_response()
}

async fn chat_completions(State(s): State<Shared>, headers: HeaderMap, body: Bytes) -> Response {
    let Some(grant) = authorize(&s, &headers) else {
        return error(StatusCode::UNAUTHORIZED, "mros_invalid_grant", "missing, expired or revoked MROS gateway token");
    };
    let request: Value = match serde_json::from_slice(&body) {
        Ok(v @ Value::Object(_)) => v,
        _ => return error(StatusCode::BAD_REQUEST, "invalid_request_error", "the body must be a JSON object"),
    };
    let forwarded = forward(&s, &grant, request).await;
    let mut response = match forwarded.body {
        Forward::Full(bytes) => Response::new(Body::from(bytes)),
        Forward::Stream(rx) => Response::new(Body::from_stream(tokio_stream::wrappers::ReceiverStream::new(rx))),
    };
    *response.status_mut() = forwarded.status;
    if let Ok(v) = HeaderValue::from_str(&forwarded.content_type) {
        response.headers_mut().insert(header::CONTENT_TYPE, v);
    }
    response
}

// ---------- forwarding, shared by jobs and MROS's own checks

pub enum Forward {
    Full(Bytes),
    Stream(tokio::sync::mpsc::Receiver<Result<Bytes, std::io::Error>>),
}

pub struct Forwarded {
    pub status: StatusCode,
    pub content_type: String,
    pub body: Forward,
}

fn refused(status: StatusCode, kind: &str, message: String) -> Forwarded {
    let body = json!({ "error": { "message": message, "type": kind, "code": kind } }).to_string();
    Forwarded { status, content_type: "application/json".into(), body: Forward::Full(Bytes::from(body)) }
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Usage {
    pub prompt: u64,
    pub cached: u64,
    pub completion: u64,
    pub reasoning: u64,
    pub cost: Option<f64>,
}

/// Chat Completions usage (and the Responses field names, for when that surface is metered).
pub fn parse_usage(v: &Value) -> Option<Usage> {
    let u = v.get("usage").filter(|u| u.is_object())?;
    let n = |x: &Value| x.as_u64();
    Some(Usage {
        prompt: n(&u["prompt_tokens"]).or(n(&u["input_tokens"]))?,
        completion: n(&u["completion_tokens"]).or(n(&u["output_tokens"])).unwrap_or(0),
        cached: n(&u["prompt_tokens_details"]["cached_tokens"]).or(n(&u["input_tokens_details"]["cached_tokens"])).unwrap_or(0),
        reasoning: n(&u["completion_tokens_details"]["reasoning_tokens"]).or(n(&u["output_tokens_details"]["reasoning_tokens"])).unwrap_or(0),
        cost: u.get("cost").and_then(Value::as_f64),
    })
}

/// About three characters per token over the messages and tool definitions: an
/// over-estimate, so a reservation is rarely below what the provider will count.
pub fn estimate_input_tokens(request: &Value) -> u64 {
    let chars: usize = ["messages", "tools", "tool_choice"].iter().map(|k| request.get(*k).map(|v| v.to_string().len()).unwrap_or(0)).sum();
    chars as u64 / 3 + 32
}

/// Server-sent events as they pass through: remembers the usage and the upstream id.
#[derive(Default)]
pub struct SseUsage {
    buffer: Vec<u8>,
    pub usage: Option<Usage>,
    pub id: Option<String>,
    pub events: Vec<Value>,
    keep_events: bool,
}

impl SseUsage {
    pub fn keeping_events() -> SseUsage {
        SseUsage { keep_events: true, ..Default::default() }
    }

    pub fn feed(&mut self, bytes: &[u8]) {
        self.buffer.extend_from_slice(bytes);
        while let Some(pos) = self.buffer.iter().position(|b| *b == b'\n') {
            let line: Vec<u8> = self.buffer.drain(..=pos).collect();
            self.line(&String::from_utf8_lossy(&line));
        }
        // One event is never anywhere near this; a peer that never sends a newline is cut off.
        if self.buffer.len() > 16 * 1024 * 1024 {
            self.buffer.clear();
        }
    }

    pub fn finish(&mut self) {
        let rest = std::mem::take(&mut self.buffer);
        self.line(&String::from_utf8_lossy(&rest));
    }

    fn line(&mut self, line: &str) {
        let Some(data) = line.trim().strip_prefix("data:").map(str::trim) else { return };
        if data.is_empty() || data == "[DONE]" {
            return;
        }
        if let Ok(v) = serde_json::from_str::<Value>(data) {
            if self.id.is_none() {
                self.id = v["id"].as_str().map(str::to_owned);
            }
            if let Some(u) = parse_usage(&v) {
                self.usage = Some(u);
            }
            if self.keep_events {
                self.events.push(v);
            }
        }
    }
}

fn error_fields(body: &[u8]) -> (Option<String>, Option<String>) {
    let v: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
    let e = &v["error"];
    let kind = e["type"].as_str().or(e["code"].as_str()).map(str::to_owned);
    let message = e["message"].as_str().or(v["message"].as_str()).map(|m| m.chars().take(300).collect());
    (kind, message)
}

/// What a finished call is charged.
enum Charge {
    /// The provider's usage at the model's prices.
    Reported(Usage),
    /// Provably not billed: refused by the provider, or never sent.
    Nothing,
    /// Unknown: the full reservation, flagged, never zero.
    Reservation,
}

struct Settle<'a> {
    state: &'a Shared,
    call_id: String,
    approval_id: String,
    model: &'static ModelDef,
    reserve: f64,
    http_status: Option<i64>,
}

impl Settle<'_> {
    fn done(&self, status: &str, charge: Charge, upstream_id: Option<String>, error: Option<(String, String)>) {
        let redaction = self.state.redaction();
        let (error_type, error_message) = match (&charge, error) {
            (_, Some((t, m))) => (Some(t), Some(crate::procs::redact(&m, &redaction))),
            (Charge::Reservation, None) => (Some("usage_missing".to_string()), Some("no usage reported; charged at the reservation".to_string())),
            _ => (None, None),
        };
        let mut end = CallEnd { status: status.into(), http_status: self.http_status, error_type, error_message, upstream_id, ..Default::default() };
        match charge {
            Charge::Reported(u) => {
                end.prompt_tokens = Some(u.prompt as i64);
                end.cached_tokens = Some(u.cached as i64);
                end.completion_tokens = Some(u.completion as i64);
                end.reasoning_tokens = Some(u.reasoning as i64);
                end.estimated_usd = providers::cost_usd(&self.model.price, u.prompt, u.cached, u.completion);
                end.actual_usd = u.cost;
                end.usage_reported = true;
            }
            Charge::Nothing => end.estimated_usd = 0.0,
            Charge::Reservation => end.estimated_usd = self.reserve,
        }
        let _ = self.state.store.finish_call(&self.call_id, &end);
        if let Ok(spent) = self.state.store.approval_spend(&self.approval_id) {
            raise_floor(&self.approval_id, spent);
        }
        self.state.emit("model-call", json!({ "id": self.call_id, "status": status }));
    }
}

fn call_start<'a>(grant: &'a Grant, model: &'a str, stream: bool, reserved_usd: f64, request_sha256: &'a str) -> CallStart<'a> {
    CallStart {
        approval_id: &grant.approval_id,
        grant_id: &grant.id,
        run_id: grant.run_id.as_deref(),
        role: &grant.role,
        provider: &grant.provider,
        model,
        endpoint: "chat.completions",
        stream,
        reserved_usd,
        request_sha256,
    }
}

/// One Chat Completions request under a grant: checked, capped, reserved, sent, metered.
pub async fn forward(state: &Shared, grant: &Grant, mut request: Value) -> Forwarded {
    let model_id = request["model"].as_str().unwrap_or_default().to_string();
    let stream = request["stream"].as_bool() == Some(true);
    let original_sha = sha256_hex(request.to_string().as_bytes());
    let reject = |status: StatusCode, kind: &str, message: String| {
        let _ = state.store.record_rejected_call(&call_start(grant, &model_id, stream, 0.0, &original_sha), kind, &message);
        state.emit("model-call", json!({ "status": "rejected" }));
        refused(status, kind, message)
    };

    let Some(def): Option<&'static ProviderDef> = providers::get(&grant.provider) else {
        return reject(StatusCode::INTERNAL_SERVER_ERROR, "mros_unknown_provider", format!("unknown provider {}", grant.provider));
    };
    let Some(model) = grant.models.iter().any(|m| m == &model_id).then(|| def.model(&model_id)).flatten() else {
        return reject(StatusCode::FORBIDDEN, "mros_model_not_allowed", format!("model {model_id:?} is not allowed for this {} grant (allowed: {})", grant.role, grant.models.join(", ")));
    };
    if let Some(reason) = providers::rejected_param(def, model, &request) {
        return reject(StatusCode::BAD_REQUEST, "mros_unsupported_parameter", reason);
    }
    let cap = (grant.max_output_tokens.max(1) as u64).min(model.max_output);
    let asked = request.get("max_completion_tokens").and_then(Value::as_u64).or(request.get("max_tokens").and_then(Value::as_u64));
    let out_cap = asked.map(|a| a.min(cap)).unwrap_or(cap).max(1);
    if let Some(obj) = request.as_object_mut() {
        obj.remove("max_completion_tokens");
        obj.remove("max_tokens");
        obj.insert(def.max_tokens_field.to_string(), json!(out_cap));
        if stream {
            let mut options = obj.get("stream_options").cloned().filter(Value::is_object).unwrap_or(json!({}));
            options["include_usage"] = json!(true);
            obj.insert("stream_options".into(), options);
        }
    }
    let approval = match state.store.get_approval(&grant.approval_id) {
        Ok(Some(a)) if crate::integrity::approval_valid(&state.secrets, &a) => a,
        _ => return reject(StatusCode::FORBIDDEN, "mros_approval_inactive", "the approval behind this grant is no longer active or does not verify".into()),
    };
    let body = serde_json::to_vec(&request).unwrap_or_default();
    let reserve = providers::worst_case_usd(&model.price, estimate_input_tokens(&request), out_cap);
    let sha = sha256_hex(&body);
    let held = held_shares(&approval);
    let call_id = match state.store.begin_call(&call_start(grant, &model_id, stream, reserve, &sha), approval.max_usd, floor(&approval.id), grant.budget_usd, &held) {
        Ok(Reservation::Granted { call_id, .. }) => call_id,
        Ok(Reservation::OverBudget { spent, max }) => {
            let ids = crate::store::EventIds { run_id: grant.run_id.clone(), ..crate::store::EventIds::approval(&grant.approval_id) };
            let _ = state.store.record_event("budget-refused", "gateway", &ids, &json!({ "role": grant.role, "spentUsd": spent, "maxUsd": max }), None, None);
            crate::refine::on_budget_refusal(state, grant);
            return reject(
                StatusCode::PAYMENT_REQUIRED,
                "mros_spend_limit",
                format!("MROS spend limit for the {}: ${spent:.4} of ${max:.2} used, and this call could cost up to ${reserve:.4}", grant.role),
            )
        }
        Err(e) => return refused(StatusCode::INTERNAL_SERVER_ERROR, "mros_ledger_error", format!("{e:#}")),
    };
    state.emit("model-call", json!({ "id": call_id, "status": "in_flight" }));
    let mut settle = Settle { state, call_id, approval_id: approval.id.clone(), model, reserve, http_status: None };

    let key = match state.secrets.get(def.credentials[0]) {
        Ok(Some(key)) => key,
        _ => {
            settle.done("failed", Charge::Nothing, None, Some(("mros_no_key".into(), format!("no {} in the secret store", def.credentials[0]))));
            return refused(StatusCode::SERVICE_UNAVAILABLE, "mros_no_key", format!("MROS has no {} key stored", def.name));
        }
    };
    let base = match providers::base_url(state, def) {
        Ok(base) => base,
        Err(e) => {
            settle.done("failed", Charge::Nothing, None, Some(("mros_endpoint_unverified".into(), format!("{e:#}"))));
            return refused(StatusCode::SERVICE_UNAVAILABLE, "mros_endpoint_unverified", format!("{e:#}"));
        }
    };
    let url = format!("{base}/chat/completions");
    let sent = state.http.post(&url).bearer_auth(&key).header(header::CONTENT_TYPE, "application/json").body(body).send().await;
    drop(key);
    let response = match sent {
        Ok(r) => r,
        Err(e) => {
            // A connection that never opened costs nothing; after that the provider may have billed.
            let charge = if e.is_connect() { Charge::Nothing } else { Charge::Reservation };
            settle.done("failed", charge, None, Some(("mros_upstream_unreachable".into(), e.to_string())));
            return refused(StatusCode::BAD_GATEWAY, "mros_upstream_unreachable", format!("{} could not be reached: {e}", def.name));
        }
    };
    let status = response.status();
    settle.http_status = Some(i64::from(status.as_u16()));
    let content_type = response.headers().get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).unwrap_or("application/json").to_string();
    if !status.is_success() {
        let mut bytes = response.bytes().await.unwrap_or_default();
        bytes.truncate(MAX_ERROR_BYTES);
        let (kind, message) = error_fields(&bytes);
        // A request the provider refused is not billed.
        settle.done("upstream_error", Charge::Nothing, None, Some((kind.unwrap_or_else(|| format!("http_{}", status.as_u16())), message.unwrap_or_default())));
        let shown = crate::procs::redact(&String::from_utf8_lossy(&bytes), &state.redaction());
        return Forwarded { status, content_type, body: Forward::Full(Bytes::from(shown)) };
    }
    if !stream {
        return match response.bytes().await {
            Ok(bytes) => {
                let parsed: Value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
                let charge = parse_usage(&parsed).map(Charge::Reported).unwrap_or(Charge::Reservation);
                settle.done("ok", charge, parsed["id"].as_str().map(str::to_owned), None);
                Forwarded { status, content_type, body: Forward::Full(bytes) }
            }
            Err(e) => {
                settle.done("incomplete", Charge::Reservation, None, Some(("mros_upstream_broken".into(), e.to_string())));
                refused(StatusCode::BAD_GATEWAY, "mros_upstream_broken", format!("the response from {} broke off: {e}", def.name))
            }
        };
    }
    let (tx, rx) = tokio::sync::mpsc::channel::<Result<Bytes, std::io::Error>>(64);
    let state = state.clone();
    let Settle { call_id, approval_id, model, reserve, http_status, .. } = settle;
    tokio::spawn(async move {
        let settle = Settle { state: &state, call_id, approval_id, model, reserve, http_status };
        let mut upstream = response.bytes_stream();
        let mut sse = SseUsage::default();
        let mut problem: Option<(String, String)> = None;
        while let Some(chunk) = upstream.next().await {
            match chunk {
                Ok(bytes) => {
                    sse.feed(&bytes);
                    if tx.send(Ok(bytes)).await.is_err() {
                        problem = Some(("client_disconnected".into(), "the job stopped reading the stream".into()));
                        break;
                    }
                }
                Err(e) => {
                    problem = Some(("mros_upstream_broken".into(), e.to_string()));
                    let _ = tx.send(Err(std::io::Error::other(e.to_string()))).await;
                    break;
                }
            }
        }
        sse.finish();
        // A stream that broke off is charged in full, whatever usage it showed before.
        let (outcome, charge) = match (&problem, sse.usage) {
            (None, Some(u)) => ("ok", Charge::Reported(u)),
            (None, None) => ("ok", Charge::Reservation),
            (Some(_), _) => ("incomplete", Charge::Reservation),
        };
        settle.done(outcome, charge, sse.id.clone(), problem);
    });
    Forwarded { status, content_type, body: Forward::Stream(rx) }
}

/// For MROS's own checks: the whole response, with a streamed answer reassembled into
/// its text, tool calls and usage.
pub async fn call_internal(state: &Shared, grant: &Grant, request: Value) -> (u16, Value) {
    let forwarded = forward(state, grant, request).await;
    let status = forwarded.status.as_u16();
    match forwarded.body {
        Forward::Full(bytes) => (status, serde_json::from_slice(&bytes).unwrap_or_else(|_| json!({ "raw": String::from_utf8_lossy(&bytes) }))),
        Forward::Stream(mut rx) => {
            let mut sse = SseUsage::keeping_events();
            let mut broken = None;
            while let Some(chunk) = rx.recv().await {
                match chunk {
                    Ok(bytes) => sse.feed(&bytes),
                    Err(e) => broken = Some(e.to_string()),
                }
            }
            sse.finish();
            (status, assemble_stream(&sse.events, sse.usage, broken))
        }
    }
}

/// Folds Chat Completions deltas into one message: text, tool calls by index, finish reason.
pub fn assemble_stream(events: &[Value], usage: Option<Usage>, broken: Option<String>) -> Value {
    let mut content = String::new();
    let mut calls: Vec<Value> = vec![];
    let mut finish = Value::Null;
    for e in events {
        let choice = &e["choices"][0];
        if let Some(text) = choice["delta"]["content"].as_str() {
            content.push_str(text);
        }
        if let Some(deltas) = choice["delta"]["tool_calls"].as_array() {
            for d in deltas {
                let index = d["index"].as_u64().unwrap_or(0) as usize;
                while calls.len() <= index {
                    calls.push(json!({ "id": null, "type": "function", "function": { "name": "", "arguments": "" } }));
                }
                let call = &mut calls[index];
                if let Some(id) = d["id"].as_str() {
                    call["id"] = json!(id);
                }
                if let Some(name) = d["function"]["name"].as_str() {
                    let joined = format!("{}{name}", call["function"]["name"].as_str().unwrap_or(""));
                    call["function"]["name"] = json!(joined);
                }
                if let Some(args) = d["function"]["arguments"].as_str() {
                    let joined = format!("{}{args}", call["function"]["arguments"].as_str().unwrap_or(""));
                    call["function"]["arguments"] = json!(joined);
                }
            }
        }
        if !choice["finish_reason"].is_null() {
            finish = choice["finish_reason"].clone();
        }
    }
    json!({
        "stream": true, "events": events.len(), "content": content, "toolCalls": calls, "finishReason": finish,
        "usage": usage.map(|u| json!({ "prompt_tokens": u.prompt, "completion_tokens": u.completion, "cached_tokens": u.cached, "reasoning_tokens": u.reasoning })),
        "broken": broken,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn usage_is_read_from_either_surface() {
        let chat = json!({ "usage": { "prompt_tokens": 120, "completion_tokens": 30,
            "prompt_tokens_details": { "cached_tokens": 100 }, "completion_tokens_details": { "reasoning_tokens": 12 } } });
        assert_eq!(parse_usage(&chat), Some(Usage { prompt: 120, cached: 100, completion: 30, reasoning: 12, cost: None }));
        let responses = json!({ "usage": { "input_tokens": 10, "output_tokens": 5 } });
        assert_eq!(parse_usage(&responses).unwrap().prompt, 10);
        assert_eq!(parse_usage(&json!({ "usage": null })), None);
    }

    #[test]
    fn streamed_tool_calls_and_usage_are_reassembled_across_chunk_boundaries() {
        let stream = concat!(
            "data: {\"id\":\"c1\",\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"id\":\"t1\",\"function\":{\"name\":\"add\",\"arguments\":\"{\\\"a\\\":17,\"}}]}}]}\n\n",
            "data: {\"id\":\"c1\",\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"function\":{\"arguments\":\"\\\"b\\\":25}\"}}]},\"finish_reason\":\"tool_calls\"}]}\n\n",
            "data: {\"id\":\"c1\",\"choices\":[],\"usage\":{\"prompt_tokens\":90,\"completion_tokens\":20}}\n\n",
            "data: [DONE]\n\n",
        );
        let mut sse = SseUsage::keeping_events();
        // Split mid-line to prove lines are reassembled.
        for piece in stream.as_bytes().chunks(17) {
            sse.feed(piece);
        }
        sse.finish();
        assert_eq!(sse.id.as_deref(), Some("c1"));
        assert_eq!(sse.usage.unwrap().prompt, 90);
        let message = assemble_stream(&sse.events, sse.usage, None);
        assert_eq!(message["toolCalls"][0]["function"]["name"], "add");
        let args: Value = serde_json::from_str(message["toolCalls"][0]["function"]["arguments"].as_str().unwrap()).unwrap();
        assert_eq!(args, json!({ "a": 17, "b": 25 }));
        assert_eq!(message["finishReason"], "tool_calls");
    }

    #[test]
    fn the_input_estimate_is_conservative() {
        let text = "word ".repeat(1000); // ~1,000 tokens in common tokenizers
        let estimate = estimate_input_tokens(&json!({ "messages": [{ "role": "user", "content": text }] }));
        assert!(estimate >= 1_600, "about 3 chars per token, so above the ~1,000 real tokens: {estimate}");
    }

    /// R3.3: a TaskBench card holds its claim judge's share as a mandate holds its judges', from
    /// its own signed subject; no other kind holds any.
    #[test]
    fn a_taskbench_card_holds_its_claim_judges_share_as_a_mandate_does() {
        let approval = |kind: &str, subject: Value| crate::store::Approval {
            id: "ap_1".into(), kind: kind.into(), title: String::new(), detail: String::new(), subject, subject_sha256: String::new(), estimate: Value::Null, estimate_usd: 0.0,
            max_usd: 10.0, status: "approved".into(), requested_by: "test".into(), created_at: 0, expires_at: 0, decided_at: None, consumed_at: None, spent_usd: 0.0, signature: None,
        };
        assert_eq!(held_shares(&approval(crate::improve::APPROVAL_KIND, json!({ "run": { "shares": { "executor": 3.0, "verifier": 1.25, "evaluation": 4.0 } } }))), vec![("verifier", 1.25)]);
        assert!(held_shares(&approval(crate::improve::APPROVAL_KIND, json!({ "run": { "shares": { "executor": 3.0 } } }))).is_empty(), "no judged task, nothing held");
        assert_eq!(held_shares(&approval(crate::engine::MANDATE_KIND, json!({ "limits": { "judgeUsd": 0.5, "verifyUsd": 2.0 } }))), vec![("judge", 0.5), ("verifier", 2.0)]);
        // R3.6: a continuation's card holds its claim judge's share as a mandate does.
        assert_eq!(held_shares(&approval(crate::engine::continuation::KIND, json!({ "limits": { "judgeUsd": 0.0, "verifyUsd": 5.0 } }))), vec![("verifier", 5.0)]);
        assert!(held_shares(&approval("modal-run", json!({ "run": { "shares": { "verifier": 1.0 } } }))).is_empty());
    }
}

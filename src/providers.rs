//! The providers MROS can spend money with, and what MROS knows about each: its
//! endpoint, models, prices (with their source and the date they were checked), the
//! parameters its API rejects, and the no-cost checks it offers.
//!
//! A provider's key lives in the secret store under its credential name and is only
//! ever sent to that provider's endpoint. Changing the endpoint needs presence, so an
//! agent holding the file token cannot redirect a key to a server of its choosing.
//!
//! Model APIs (Meta, Baseten) and compute (Modal) are separate kinds: credits for one
//! are never treated as interchangeable with the other.
use crate::server::Shared;
use anyhow::{bail, Context, Result};
use serde_json::{json, Value};
use std::time::{Duration, Instant};

/// USD per million tokens.
#[derive(Debug, Clone, Copy)]
pub struct Price {
    pub input: f64,
    pub cached: f64,
    pub output: f64,
}

pub struct ModelDef {
    pub id: &'static str,
    pub name: &'static str,
    pub price: Price,
    pub context: u64,
    /// The provider's documented output limit; MROS caps lower per grant.
    pub max_output: u64,
    pub tools: bool,
    pub structured_output: bool,
    pub reasoning: bool,
    /// Set when using the model lets the provider train on your prompts and completions.
    pub data_use: Option<&'static str>,
    pub note: &'static str,
}

pub struct ProviderDef {
    pub id: &'static str,
    pub name: &'static str,
    /// `model-api` or `compute`.
    pub kind: &'static str,
    pub base_url: &'static str,
    pub credentials: &'static [&'static str],
    pub docs: &'static str,
    pub price_source: &'static str,
    pub price_checked: &'static str,
    pub models: &'static [ModelDef],
    /// The Chat Completions field that caps output tokens.
    pub max_tokens_field: &'static str,
    /// What the provider exposes about credits: never a balance MROS invents.
    pub balance: &'static str,
    pub notes: &'static [&'static str],
}

const SPARK: Price = Price { input: 1.25, cached: 0.15, output: 4.25 };

pub static META: ProviderDef = ProviderDef {
    id: "meta",
    name: "Meta Model API",
    kind: "model-api",
    base_url: "https://api.meta.ai/v1",
    credentials: &["MODEL_API_KEY"],
    docs: "https://dev.meta.ai/docs/",
    price_source: "https://dev.meta.ai/docs/pricing-rate-limits",
    price_checked: "2026-11-02",
    models: &[
        ModelDef {
            id: "muse-spark-1.3", name: "Muse Spark 1.3", price: SPARK, context: 1_048_576, max_output: 131_072,
            tools: true, structured_output: true, reasoning: true, data_use: None,
            note: "Faster, lower-cost model for coding and agent loops (3,000 RPM, 4M TPM per team).",
        },
        ModelDef {
            id: "muse-wonder-1.0", name: "Muse Wonder 1.0", price: Price { input: 4.00, cached: 0.20, output: 20.00 },
            context: 1_048_576, max_output: 131_072, tools: true, structured_output: true, reasoning: true, data_use: None,
            note: "Meta's choice for complex, long-running work; about 3–5× Spark's price. Max output is not stated by Meta.",
        },
        ModelDef {
            id: "muse-spark-1.3-contributor", name: "Muse Spark 1.3 (contributor)", price: Price { input: 0.10, cached: 0.002, output: 0.20 },
            context: 1_048_576, max_output: 131_072, tools: true, structured_output: true, reasoning: true,
            data_use: Some("Contributor mode: Meta may use your prompts and completions to train future models."),
            note: "Same model at a much lower price; 150 RPM. Only with explicit opt-in.",
        },
    ],
    max_tokens_field: "max_completion_tokens",
    balance: "Meta's API exposes no credit balance or billing endpoint; check the dashboard at dev.meta.ai.",
    notes: &[
        "Chat Completions rejects n > 1 and logprobs (HTTP 400); MROS refuses them before sending.",
        "Streaming reports usage only with stream_options.include_usage; the gateway adds it.",
        "Non-streaming requests have a server time limit (HTTP 504); streaming is exempt.",
        "With OpenCode, the Chat Completions adapter does not carry reasoning across turns (Meta's Responses adapter does; MROS meters Chat Completions only for now).",
    ],
};

pub static BASETEN: ProviderDef = ProviderDef {
    id: "baseten",
    name: "Baseten Model APIs",
    kind: "model-api",
    base_url: "https://inference.baseten.co/v1",
    credentials: &["BASETEN_API_KEY"],
    docs: "https://docs.baseten.co/inference/model-apis/overview",
    price_source: "https://www.baseten.co/library/muse-spark-open/",
    price_checked: "2026-11-02",
    models: &[ModelDef {
        id: "meta-models/muse-spark-open-1026", name: "Muse Spark Open (hackathon ID)", price: SPARK, context: 1_048_576, max_output: 131_072,
        tools: true, structured_output: false, reasoning: true, data_use: None,
        note: "The promotional credit is restricted to exactly this ID; Baseten's catalog lists the model as meta-models/muse-spark-open. The connection check confirms the ID against the live model list.",
    }],
    max_tokens_field: "max_tokens",
    balance: "Baseten reports daily pre-credit costs and token usage (api.baseten.co/v1/billing/model_apis, /v1/model_apis/usage) but no remaining-credit balance.",
    notes: &[
        "Muse Spark Open has no structured outputs or JSON mode; MROS refuses response_format before sending.",
        "n > 1 returns HTTP 400; logprobs are accepted but ignored.",
        "A streamed request can fail without a new HTTP status; the gateway then charges the call at its reservation.",
    ],
};

pub static MODAL: ProviderDef = ProviderDef {
    id: "modal",
    name: "Modal",
    kind: "compute",
    base_url: "",
    credentials: &["MODAL_TOKEN_ID", "MODAL_TOKEN_SECRET"],
    docs: "https://modal.com/docs",
    price_source: "https://modal.com/pricing",
    price_checked: "2026-11-02",
    models: &[],
    max_tokens_field: "",
    balance: "Modal reports pre-credit costs (modal billing report and summary) but no remaining-credit balance.",
    notes: &[
        "A compute backend for Python experiments and later GPU training, not a model-API credit pool.",
        "Runs use an MROS launcher in a Modal Sandbox; the experiment's own code is never imported on this Mac.",
        "MROS points the Modal client at its own empty config, so ~/.modal.toml is never used.",
    ],
};

pub static PROVIDERS: [&ProviderDef; 3] = [&META, &BASETEN, &MODAL];

pub fn get(id: &str) -> Option<&'static ProviderDef> {
    PROVIDERS.iter().copied().find(|p| p.id == id)
}

impl ProviderDef {
    pub fn model(&self, id: &str) -> Option<&'static ModelDef> {
        // `models` is 'static, so the borrow outlives `self`.
        let models: &'static [ModelDef] = self.models;
        models.iter().find(|m| m.id == id)
    }
}

/// Provider credentials are managed on the Providers page, not as plain variables.
pub fn is_credential(name: &str) -> bool {
    PROVIDERS.iter().any(|p| p.credentials.contains(&name))
}

/// What a call costs once its usage is known. Cached prompt tokens bill at the cached
/// rate; reasoning tokens are part of the completion and bill at the output rate.
pub fn cost_usd(price: &Price, prompt: u64, cached: u64, completion: u64) -> f64 {
    let uncached = prompt.saturating_sub(cached);
    (uncached as f64 * price.input + cached.min(prompt) as f64 * price.cached + completion as f64 * price.output) / 1e6
}

/// The worst case for a call before it is sent: every input token uncached and the
/// whole output cap used.
pub fn worst_case_usd(price: &Price, input_tokens: u64, max_output: u64) -> f64 {
    cost_usd(price, input_tokens, 0, max_output)
}

/// A request the provider would reject, refused for free instead.
pub fn rejected_param(provider: &ProviderDef, model: &ModelDef, body: &Value) -> Option<String> {
    if body.get("n").and_then(Value::as_u64).is_some_and(|n| n > 1) {
        return Some(format!("{} does not accept n > 1", provider.name));
    }
    if provider.id == "meta" && body.get("logprobs").and_then(Value::as_bool) == Some(true) {
        return Some("Meta Model API rejects logprobs".into());
    }
    if !model.structured_output {
        if let Some(kind) = body.get("response_format").and_then(|f| f.get("type")).and_then(Value::as_str) {
            if kind != "text" {
                return Some(format!("{} has no structured output or JSON mode (response_format {kind})", model.name));
            }
        }
    }
    None
}

// ---------- user configuration (setting `providers`)

pub fn config(state: &Shared, id: &str) -> Value {
    state.store.get_setting("providers").ok().flatten().and_then(|v| v.get(id).cloned()).unwrap_or(json!({}))
}

/// The endpoint a key may be sent to: the default, or an override set in the MROS
/// window whose signature still verifies. An override changed in the database is
/// refused outright, not replaced by the default, so no key goes anywhere unexpected.
pub fn base_url(state: &Shared, def: &ProviderDef) -> Result<String> {
    let cfg = config(state, def.id);
    match cfg["baseUrl"].as_str() {
        None => Ok(def.base_url.to_string()),
        Some(url) if crate::integrity::verify(&state.secrets, &crate::integrity::endpoint_payload(def.id, url), cfg["baseUrlSig"].as_str()) => Ok(url.trim_end_matches('/').to_string()),
        Some(_) => bail!("the {} endpoint was changed outside MROS; set it again in the MROS window", def.name),
    }
}

/// HTTPS only, except loopback (local mocks and tests).
pub fn valid_base_url(url: &str) -> bool {
    url.starts_with("https://") || url.starts_with("http://127.0.0.1:") || url.starts_with("http://localhost:")
}

pub fn set_config(state: &Shared, id: &str, patch: &Value) -> Result<Value> {
    let def = get(id).context("unknown provider")?;
    let mut all = state.store.get_setting("providers")?.unwrap_or(json!({}));
    let mut entry = all.get(id).cloned().unwrap_or(json!({}));
    if let Some(url) = patch.get("baseUrl") {
        match url.as_str().map(str::trim) {
            None | Some("") => {
                entry.as_object_mut().unwrap().remove("baseUrl");
                entry.as_object_mut().unwrap().remove("baseUrlSig");
            }
            Some(url) if def.kind == "model-api" && valid_base_url(url) => {
                let url = url.trim_end_matches('/');
                entry["baseUrlSig"] = json!(crate::integrity::sign(&state.secrets, &crate::integrity::endpoint_payload(id, url))?);
                entry["baseUrl"] = json!(url);
            }
            Some(_) => bail!("the endpoint must be an https:// URL"),
        }
    }
    if let Some(credit) = patch.get("creditUsd") {
        match credit.as_f64() {
            Some(c) if (0.0..=100_000.0).contains(&c) => entry["creditUsd"] = json!(c),
            None if credit.is_null() => {
                entry.as_object_mut().unwrap().remove("creditUsd");
            }
            _ => bail!("creditUsd must be a dollar amount"),
        }
    }
    all[id] = entry.clone();
    state.store.set_setting("providers", &all)?;
    Ok(entry)
}

// ---------- no-cost checks

fn truncate(text: &str, max: usize) -> String {
    if text.len() <= max {
        return text.to_string();
    }
    let mut end = max;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}…", &text[..end])
}

/// One GET, timed; the body is kept short and redacted of every stored secret.
async fn probe(state: &Shared, url: &str, key: Option<&str>, timeout: Duration) -> (Value, Option<Value>) {
    let started = Instant::now();
    let mut request = state.http.get(url).timeout(timeout);
    if let Some(key) = key {
        request = request.bearer_auth(key);
    }
    match request.send().await {
        Ok(response) => {
            let status = response.status().as_u16();
            let text = response.text().await.unwrap_or_default();
            let parsed: Option<Value> = serde_json::from_str(&text).ok();
            let shown = crate::procs::redact(&truncate(&text, 600), &state.redaction());
            let mut out = json!({ "url": url, "httpStatus": status, "ok": (200..300).contains(&status), "latencyMs": started.elapsed().as_millis() as u64 });
            if !(200..300).contains(&status) {
                out["body"] = json!(shown);
            }
            (out, parsed.filter(|_| (200..300).contains(&status)))
        }
        Err(e) => (json!({ "url": url, "ok": false, "error": format!("{e}"), "latencyMs": started.elapsed().as_millis() as u64 }), None),
    }
}

fn model_ids(list: &Value) -> Vec<String> {
    list["data"].as_array().map(|a| a.iter().filter_map(|m| m["id"].as_str().map(str::to_owned)).collect()).unwrap_or_default()
}

fn ymd(days_ago: i64) -> String {
    let secs = crate::store::now_ms() / 1000 - days_ago * 86_400;
    let out = std::process::Command::new("/bin/date").args(["-u", "-r", &secs.to_string(), "+%Y-%m-%d"]).output();
    out.ok().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default()
}

/// Calls that cost nothing: reachability, the key's model list, and the provider's own
/// usage and billing reports where it has them. The result is kept, without secrets.
pub async fn check(state: &Shared, id: &str) -> Result<Value> {
    check_with(state, id, Duration::from_secs(30)).await
}

/// How long the check before a paid start waits for each answer.
const LIVE_TIMEOUT: Duration = Duration::from_secs(10);

/// Each provider a paid run will call, checked live just before the run uses its approval
/// (the free check, with a shorter wait): a run never starts, and its approval is never used,
/// against an API this Mac cannot reach. Each result is kept like any free check's.
pub async fn require_reachable(state: &Shared, ids: &[&str]) -> Result<()> {
    let mut ids = ids.to_vec();
    ids.sort();
    ids.dedup();
    for id in ids {
        let def = get(id).context("unknown provider")?;
        let result = check_with(state, id, LIVE_TIMEOUT).await?;
        if result["ok"] != json!(true) {
            bail!("not started: {} did not pass a live check just now ({}). Nothing was started and the approval was not used; start again once it answers", def.name, problem(&result));
        }
    }
    Ok(())
}

/// Why a check failed, as briefly as its result allows.
fn problem(r: &Value) -> String {
    let m = &r["models"];
    if let Some(e) = r["error"].as_str().or(m["skipped"].as_str()) {
        return e.to_string();
    }
    if let Some(e) = m["error"].as_str() {
        return format!("no answer: {e}");
    }
    if let Some(code) = m["httpStatus"].as_u64().filter(|c| !(200..300).contains(c)) {
        return format!("it answered HTTP {code}");
    }
    let missing: Vec<&str> = m["missing"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    if !missing.is_empty() {
        return format!("its model list lacks {}", missing.join(", "));
    }
    "no detail".into()
}

async fn check_with(state: &Shared, id: &str, timeout: Duration) -> Result<Value> {
    let def = get(id).context("unknown provider")?;
    let stored = state.secrets.all().context("the secret store is unavailable")?;
    let key = def.credentials.first().and_then(|c| stored.get(*c)).cloned();
    let mut result = json!({ "provider": id, "checkedAt": crate::store::now_ms(), "costUsd": 0.0 });
    match id {
        "meta" | "baseten" => {
            let base = match base_url(state, def) {
                Ok(base) => base,
                Err(e) => {
                    result["ok"] = json!(false);
                    result["error"] = json!(format!("{e:#}"));
                    return Ok(result);
                }
            };
            if id == "meta" {
                result["status"] = probe(state, &format!("{base}/status"), None, timeout).await.0;
            }
            match &key {
                None => result["models"] = json!({ "skipped": format!("no {} stored", def.credentials[0]) }),
                Some(key) => {
                    let (mut models, list) = probe(state, &format!("{base}/models"), Some(key), timeout).await;
                    if let Some(list) = list {
                        let ids = model_ids(&list);
                        let expected: Vec<&str> = def.models.iter().map(|m| m.id).collect();
                        let missing: Vec<&&str> = expected.iter().filter(|m| !ids.iter().any(|i| i == **m)).collect();
                        models["available"] = json!(ids);
                        models["expected"] = json!(expected);
                        models["missing"] = json!(missing);
                    }
                    result["models"] = models;
                    if id == "baseten" {
                        let (start, end) = (ymd(30), ymd(0));
                        let billing = format!("https://api.baseten.co/v1/billing/model_apis?start_date={start}&end_date={end}&group_by=model");
                        let (mut costs, body) = probe(state, &billing, Some(key), timeout).await;
                        if let Some(body) = body {
                            costs["report"] = json!(truncate(&body.to_string(), 4000));
                        }
                        costs["note"] = json!("Daily Model API costs before credits, adjustments and taxes.");
                        result["costs"] = costs;
                    }
                }
            }
        }
        "modal" => result["modal"] = crate::modal::check(state).await,
        _ => bail!("no checks for {id}"),
    }
    result["ok"] = json!(check_passed(id, &result));
    let mut all = state.store.get_setting("provider_checks")?.unwrap_or(json!({}));
    all[id] = result.clone();
    state.store.set_setting("provider_checks", &all)?;
    Ok(result)
}

fn check_passed(id: &str, r: &Value) -> bool {
    match id {
        "meta" | "baseten" => r["models"]["ok"] == json!(true) && r["models"]["missing"].as_array().is_some_and(|m| m.is_empty()),
        "modal" => r["modal"]["auth"]["ok"] == json!(true),
        _ => false,
    }
}

/// The catalog with the user's configuration, the last checks and the ledger totals.
pub fn overview(state: &Shared) -> Result<Value> {
    let stored = state.secrets.names().ok();
    let checks = state.store.get_setting("provider_checks")?.unwrap_or(json!({}));
    let compat = state.store.get_setting("provider_compat")?.unwrap_or(json!({}));
    let usage = state.store.usage_totals()?;
    let providers: Vec<Value> = PROVIDERS
        .iter()
        .map(|p| {
            let config = config(state, p.id);
            let spent: f64 = usage.iter().filter(|u| u["provider"] == p.id).filter_map(|u| u["estimatedUsd"].as_f64()).sum();
            let endpoint = base_url(state, p);
            json!({
                "id": p.id, "name": p.name, "kind": p.kind, "defaultBaseUrl": p.base_url,
                "baseUrl": endpoint.as_ref().map(String::clone).unwrap_or_else(|_| p.base_url.to_string()),
                "endpointProblem": endpoint.err().map(|e| e.to_string()),
                "docs": p.docs, "priceSource": p.price_source, "priceChecked": p.price_checked,
                "credentials": p.credentials.iter().map(|c| json!({ "name": c, "stored": stored.as_ref().map(|s| s.iter().any(|n| n == c)) })).collect::<Vec<_>>(),
                "models": p.models.iter().map(|m| json!({
                    "id": m.id, "name": m.name, "price": { "input": m.price.input, "cached": m.price.cached, "output": m.price.output, "unit": "USD per 1M tokens" },
                    "context": m.context, "maxOutput": m.max_output, "tools": m.tools, "structuredOutput": m.structured_output,
                    "reasoning": m.reasoning, "dataUse": m.data_use, "note": m.note,
                    "compatibility": compat.get(p.id).and_then(|c| c.get(m.id)).cloned(),
                    "compatTestEstimate": compat_estimate(m),
                })).collect::<Vec<_>>(),
                "balance": p.balance, "notes": p.notes,
                "creditEntered": config.get("creditUsd").cloned(),
                "spentThroughMros": spent,
                "lastCheck": checks.get(p.id).cloned(),
            })
        })
        .collect();
    Ok(json!({ "providers": providers, "usage": usage, "secretStore": state.secrets.describe() }))
}

// ---------- the paid compatibility test (needs an approval)

/// Output cap for each compatibility-test call: MROS's 32,768 for every call, so a reasoning model
/// is never cut short of its tool call. The calls stay short; only the reservation is larger.
pub const COMPAT_MAX_OUTPUT: u64 = 32_768;
/// Prompt size used for the worst-case estimate (the real prompts are about 150 tokens).
const COMPAT_INPUT_ESTIMATE: u64 = 400;
const COMPAT_CALLS: u64 = 3;

/// Three calls: a tool call, the tool result sent back, and the same tool call streamed.
pub fn compat_estimate(model: &ModelDef) -> Value {
    let per_call = worst_case_usd(&model.price, COMPAT_INPUT_ESTIMATE, COMPAT_MAX_OUTPUT);
    let worst = per_call * COMPAT_CALLS as f64;
    json!({
        "calls": COMPAT_CALLS, "maxOutputTokensPerCall": COMPAT_MAX_OUTPUT, "inputTokensPerCallAssumed": COMPAT_INPUT_ESTIMATE,
        "worstCaseUsd": worst,
        // The approval ceiling: the worst case rounded up to the next cent.
        "ceilingUsd": (worst * 100.0).ceil() / 100.0,
    })
}

pub fn compat_subject(provider: &str, model: &str) -> Value {
    json!({ "test": "tool-call/1", "provider": provider, "model": model })
}

fn short(v: &Value) -> String {
    truncate(&v.to_string(), 300)
}

/// The paid tool-call check, under an approval for exactly this provider and model.
/// Its three calls go through the gateway, so they are capped and metered like any job's.
pub async fn compat_test(state: &Shared, provider: &str, model_id: &str, approval_id: &str) -> Result<Value> {
    let def = get(provider).filter(|p| p.kind == "model-api").context("not a model API")?;
    let model = def.model(model_id).context("not a model MROS knows")?;
    let approval = crate::approvals::consume(state, approval_id, "compat-test", &crate::approvals::subject_sha(&compat_subject(provider, model_id)))?;
    let (grant, _token) = crate::gateway::issue(state, &approval, None, "test", provider, &[model_id.to_string()], COMPAT_MAX_OUTPUT, None, Duration::from_secs(600))?;
    let tool = json!({ "type": "function", "function": { "name": "add", "description": "Add two integers and return their sum.",
        "parameters": { "type": "object", "properties": { "a": { "type": "integer" }, "b": { "type": "integer" } }, "required": ["a", "b"] } } });
    let mut request = json!({
        "model": model_id,
        "messages": [
            { "role": "system", "content": "You are a compatibility test. Use the add tool for any arithmetic." },
            { "role": "user", "content": "What is 17 + 25? Use the add tool." }
        ],
        "tools": [tool], "tool_choice": "auto", "max_completion_tokens": COMPAT_MAX_OUTPUT,
    });
    if provider == "meta" && model.reasoning {
        request["reasoning_effort"] = json!("minimal");
    }
    let mut steps = vec![];
    let (status, first) = crate::gateway::call_internal(state, &grant, request.clone()).await;
    let call = first["choices"][0]["message"]["tool_calls"][0].clone();
    let args: Value = call["function"]["arguments"].as_str().and_then(|a| serde_json::from_str(a).ok()).unwrap_or(Value::Null);
    let called = status == 200 && call["function"]["name"] == "add" && args["a"] == 17 && args["b"] == 25;
    steps.push(json!({ "name": "tool call", "ok": called, "httpStatus": status,
        "detail": if called { "called add(a=17, b=25)".to_string() } else { format!("no add(17, 25) call: {}", short(&first)) } }));
    if called {
        let mut follow = request.clone();
        if let Some(messages) = follow["messages"].as_array_mut() {
            messages.push(json!({ "role": "assistant", "content": first["choices"][0]["message"]["content"].clone(), "tool_calls": [call.clone()] }));
            messages.push(json!({ "role": "tool", "tool_call_id": call["id"], "content": "42" }));
        }
        let (status, second) = crate::gateway::call_internal(state, &grant, follow).await;
        let text = second["choices"][0]["message"]["content"].as_str().unwrap_or("");
        let used = status == 200 && text.contains("42");
        steps.push(json!({ "name": "tool result round trip", "ok": used, "httpStatus": status,
            "detail": if used { "answered with the tool's result, 42".to_string() } else { format!("did not use the result: {}", short(&second)) } }));
    } else {
        steps.push(json!({ "name": "tool result round trip", "ok": false, "detail": "skipped: no tool call to answer" }));
    }
    let mut streamed = request.clone();
    streamed["stream"] = json!(true);
    let (status, third) = crate::gateway::call_internal(state, &grant, streamed).await;
    let streamed_ok = status == 200 && third["toolCalls"][0]["function"]["name"] == "add" && !third["usage"].is_null();
    steps.push(json!({ "name": "streamed tool call with usage", "ok": streamed_ok, "httpStatus": status,
        "detail": if streamed_ok { "tool call reassembled from the stream; usage in the final chunk".to_string() } else { format!("stream did not carry both: {}", short(&third)) } }));
    crate::gateway::revoke_for_approval(state, &approval.id);
    let result = json!({
        "ok": steps.iter().all(|s| s["ok"] == json!(true)), "at": crate::store::now_ms(), "approvalId": approval.id,
        "steps": steps, "spentUsd": state.store.approval_spend(&approval.id)?, "ceilingUsd": approval.max_usd,
    });
    let mut all = state.store.get_setting("provider_compat")?.unwrap_or(json!({}));
    all[provider][model_id] = result.clone();
    state.store.set_setting("provider_compat", &all)?;
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failed_live_check_says_why_in_a_few_words() {
        assert_eq!(problem(&json!({ "models": { "ok": false, "error": "error sending request for url (https://api.meta.ai/v1/models)" } })), "no answer: error sending request for url (https://api.meta.ai/v1/models)");
        assert_eq!(problem(&json!({ "models": { "ok": false, "httpStatus": 401 } })), "it answered HTTP 401");
        assert_eq!(problem(&json!({ "models": { "skipped": "no MODEL_API_KEY stored" } })), "no MODEL_API_KEY stored");
        assert_eq!(problem(&json!({ "models": { "ok": true, "httpStatus": 200, "missing": ["muse-spark-1.3"] } })), "its model list lacks muse-spark-1.3");
        assert_eq!(problem(&json!({ "ok": false, "error": "the endpoint override does not verify" })), "the endpoint override does not verify");
    }

    #[test]
    fn costs_use_cached_and_output_rates() {
        // 10k prompt tokens of which 8k cached, 1k completion, at Spark rates.
        let c = cost_usd(&SPARK, 10_000, 8_000, 1_000);
        let expected = (2_000.0 * 1.25 + 8_000.0 * 0.15 + 1_000.0 * 4.25) / 1e6;
        assert!((c - expected).abs() < 1e-12);
        assert!(worst_case_usd(&SPARK, 400, 512) > cost_usd(&SPARK, 400, 400, 100));
    }

    #[test]
    fn requests_a_provider_would_reject_are_refused_for_free() {
        let spark_open = BASETEN.model("meta-models/muse-spark-open-1026").unwrap();
        let spark = META.model("muse-spark-1.3").unwrap();
        let json_mode = json!({ "response_format": { "type": "json_object" } });
        assert!(rejected_param(&BASETEN, spark_open, &json_mode).is_some());
        assert!(rejected_param(&META, spark, &json_mode).is_none(), "Spark 1.3 has structured output");
        assert!(rejected_param(&META, spark, &json!({ "n": 2 })).is_some());
        assert!(rejected_param(&META, spark, &json!({ "logprobs": true })).is_some());
        assert!(rejected_param(&BASETEN, spark_open, &json!({ "logprobs": true })).is_none(), "accepted and ignored");
    }

    #[test]
    fn compatibility_test_ceiling_covers_its_worst_case() {
        for p in PROVIDERS {
            for m in p.models {
                let e = compat_estimate(m);
                assert!(e["ceilingUsd"].as_f64().unwrap() >= e["worstCaseUsd"].as_f64().unwrap());
            }
        }
        // Spark: 3 × (400 × $1.25 + 32,768 × $4.25) / 1M ≈ $0.419, so a $0.42 ceiling.
        assert_eq!(compat_estimate(META.model("muse-spark-1.3").unwrap())["ceilingUsd"], json!(0.42));
    }

    #[test]
    fn endpoints_must_be_https_or_loopback() {
        assert!(valid_base_url("https://api.meta.ai/v1"));
        assert!(valid_base_url("http://127.0.0.1:9999/v1"));
        assert!(!valid_base_url("http://evil.example/v1"));
        assert!(!valid_base_url("ftp://x"));
        assert!(is_credential("MODEL_API_KEY") && is_credential("MODAL_TOKEN_SECRET") && !is_credential("HF_TOKEN"));
    }
}

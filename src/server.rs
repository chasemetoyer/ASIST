//! The loopback server behind the window: the built UI, a JSON API under `/api`,
//! one server-sent event stream, and the terminal websocket.
//!
//! It binds 127.0.0.1 only and every request passes [`guard`]: a loopback Host, no
//! cross-site writes, and for `/api` the data directory's token (see `auth`).
use crate::store::Store;
use axum::body::Body;
use axum::extract::{Request, State};
use axum::http::{header, HeaderMap, HeaderValue, Method, StatusCode, Uri};
use axum::middleware::{self, Next};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, patch, post, put};
use axum::{Json, Router};
use futures::Stream;
use rust_embed::RustEmbed;
use serde_json::{json, Value};
use std::convert::Infallible;
use std::sync::Arc;
use tokio::sync::broadcast;
use tokio_stream::wrappers::BroadcastStream;
use tokio_stream::StreamExt;

#[derive(RustEmbed)]
#[folder = "ui/dist"]
#[allow_missing = true]
struct Assets;

pub struct AppState {
    pub store: Store,
    pub events: broadcast::Sender<Value>,
    pub port: u16,
    pub desktop: bool,
    /// Extra origin allowed for state-changing requests: the Vite dev server.
    pub dev_origin: Option<String>,
    /// Required on every `/api` request.
    pub token: String,
    /// Also required for approving spend and handling secrets (see `auth`).
    pub presence: String,
    pub secrets: crate::secrets::SecretStore,
    /// The model gateway's loopback port (see `gateway`).
    pub gateway_port: u16,
    /// The agent API's loopback port, kept across starts (see `agent_api`).
    pub agent_port: u16,
    /// Shared HTTPS client for provider checks and the gateway's upstream calls.
    pub http: reqwest::Client,
}

pub type Shared = Arc<AppState>;

impl AppState {
    /// Broadcasts one entity change; a page with no stream open simply misses it
    /// and reloads the entity through its queries.
    pub fn emit(&self, kind: &str, data: impl serde::Serialize) {
        let _ = self.events.send(json!({ "type": kind, "data": data }));
    }

    /// Every value that must never appear in output: stored secrets and live gateway tokens.
    pub fn redaction(&self) -> Vec<(String, String)> {
        let mut pairs = self.secrets.pairs().unwrap_or_default();
        pairs.extend(crate::gateway::live_tokens());
        pairs.extend(crate::agent_api::live_tokens());
        pairs.extend(crate::evaluation_api::live_tokens());
        pairs
    }
}

/// Refuses unless the request carries the presence secret: only the person at the
/// desktop window (or holding the `mros up` link) can approve spend or touch secrets.
pub fn require_presence(headers: &HeaderMap, state: &AppState) -> Result<(), ApiError> {
    let given = headers.get("x-mros-presence").and_then(|v| v.to_str().ok()).unwrap_or("");
    if crate::auth::tokens_match(given, &state.presence) {
        Ok(())
    } else {
        Err(ApiError(StatusCode::FORBIDDEN, "this needs your confirmation in the MROS window (presence secret missing)".into()))
    }
}

pub struct ApiError(StatusCode, String);

impl ApiError {
    pub fn bad_request(message: impl Into<String>) -> ApiError {
        ApiError(StatusCode::BAD_REQUEST, message.into())
    }
    pub fn not_found(what: &str) -> ApiError {
        ApiError(StatusCode::NOT_FOUND, format!("{what} not found"))
    }
    pub fn conflict(message: impl Into<String>) -> ApiError {
        ApiError(StatusCode::CONFLICT, message.into())
    }
    pub fn unavailable(message: impl Into<String>) -> ApiError {
        ApiError(StatusCode::SERVICE_UNAVAILABLE, message.into())
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (self.0, Json(json!({ "error": self.1 }))).into_response()
    }
}

impl From<anyhow::Error> for ApiError {
    fn from(err: anyhow::Error) -> ApiError {
        ApiError(StatusCode::INTERNAL_SERVER_ERROR, format!("{err:#}"))
    }
}

pub type ApiResult<T> = Result<Json<T>, ApiError>;

pub fn router(state: Shared) -> Router {
    use crate::api;
    let api_routes = Router::new()
        .route("/runtime", get(api::runtime))
        .route("/events", get(events))
        .route("/ui-state", get(api::get_ui_state).put(api::put_ui_state))
        .route("/settings", get(api::get_settings).put(api::put_settings))
        .route("/projects", get(api::list_projects).post(api::create_project))
        .route("/projects/{id}", delete(api::delete_project))
        .route("/projects/{id}/files", get(api::project_files))
        .route("/projects/{id}/file", get(api::project_file))
        .route("/projects/{id}/artifacts", get(api::project_artifacts))
        .route("/projects/{id}/git", get(api::project_git))
        .route("/projects/{id}/ui-state", get(api::get_project_ui_state).put(api::put_project_ui_state))
        .route("/projects/{id}/chats", post(api::create_chat))
        .route("/projects/{id}/experiments", get(api::list_experiments).post(api::create_experiment))
        .route("/chats", get(api::list_chats))
        .route("/chats/{id}", patch(api::update_chat).delete(api::delete_chat))
        .route("/chats/{id}/messages", get(api::list_messages).post(api::send_message))
        .route("/experiments/{id}", patch(api::update_experiment))
        .route("/experiments/{id}/runs", get(api::list_runs).post(api::start_run))
        .route("/runs/active", get(api::active_runs))
        .route("/runs/{id}", get(api::get_run))
        .route("/runs/{id}/cancel", post(api::cancel_run))
        .route("/runs/{id}/log", get(api::run_log))
        .route("/runs/{id}/sweep", get(api::sweep_results))
        .route("/experiments", get(api::all_experiments))
        .route("/chats/{id}/cancel", post(api::cancel_turn))
        .route("/env", get(api::list_env))
        .route("/env-store/retry", post(api::retry_secrets))
        .route("/env/{key}", put(api::set_env).delete(api::delete_env))
        .route("/agents/env", get(api::get_agent_env).put(api::put_agent_env))
        .route("/literature", get(api::literature_view))
        .route("/literature/openalex/key", put(api::set_openalex_key).delete(api::delete_openalex_key))
        .route("/literature/openalex/check", post(api::check_openalex))
        .route("/providers", get(api::list_providers))
        .route("/providers/{id}", put(api::set_provider))
        .route("/providers/{id}/credentials/{name}", put(api::set_credential).delete(api::delete_credential))
        .route("/providers/{id}/check", post(api::check_provider))
        .route("/providers/{id}/compat", post(api::compat_test))
        .route("/approvals", get(api::list_approvals).post(api::request_approval))
        .route("/approvals/{id}/approve", post(api::approve))
        .route("/approvals/{id}/deny", post(api::deny))
        .route("/approvals/{id}/revoke", post(api::revoke_approval))
        .route("/approvals/{id}/grant", post(api::issue_grant))
        .route("/usage", get(api::usage))
        .route("/spend", get(api::spend))
        .route("/event-log", get(api::event_log))
        .route("/harnesses", get(api::harnesses))
        .route("/harness-versions", get(api::harness_versions))
        .route("/harness-versions/import", post(api::import_harness_run))
        .route("/harness-versions/{id}", get(api::harness_version))
        .route("/harness-versions/{id}/diff", get(api::harness_version_diff))
        .route("/harness-versions/{id}/evidence", get(api::harness_evidence))
        .route("/harness-versions/{id}/reject", post(api::reject_harness_version))
        .route("/harness-versions/{id}/equip", post(api::equip_harness_version))
        .route("/compute", get(api::compute))
        .route("/agents/profiles", get(api::agent_profiles))
        .route("/agents/profiles/{id}", get(api::agent_profile))
        .route("/agents/profiles/{id}/proposals", get(api::profile_proposals))
        .route("/agents/profiles/{id}/drafts", get(api::profile_drafts))
        .route("/agents/profiles/{id}/memory", get(api::profile_memory))
        .route("/agents/profiles/{id}/setup", post(api::setup_agent_profile))
        .route("/agents/profiles/{id}/equip", post(api::equip_agent_profile))
        .route("/agents/profiles/{id}/planted", post(api::plant_agent_profile))
        .route("/agents/profiles/{id}/refreshed", post(api::refresh_agent_profile))
        .route("/agents/profiles/{id}/adopt", post(api::adopt_harness))
        .route("/agents/profiles/{id}/rollback", post(api::rollback_harness))
        .route("/chats/{id}/turns", get(api::chat_turns))
        .route("/harness2/status", get(api::harness2_status))
        .route("/harness2/worker", post(api::harness2_worker))
        .route("/harness2/demo", post(api::harness2_demo))
        .route("/harness2/jobs", get(api::harness2_jobs))
        .route("/harness2/model-config", get(api::get_model_config).put(api::put_model_config))
        .route("/harness2/model-config/estimate", post(api::estimate_model_config))
        .route("/improvements", get(api::improvements).post(api::create_improvement))
        .route("/improvements/preview", post(api::preview_improvement))
        .route("/improvements/benchmarks", get(api::improvement_benchmarks))
        .route("/improvements/{id}", get(api::improvement))
        .route("/improvements/{id}/start", post(api::start_improvement))
        .route("/improvements/{id}/cancel", post(api::cancel_improvement))
        .route("/improvements/{id}/pause", post(api::pause_improvement))
        .route("/improvements/{id}/adopt", post(api::adopt_improvement))
        .route("/harness2/measure", get(api::get_measure).put(api::put_measure))
        .route("/harness2/measure/run", post(api::launch_measure))
        .route("/harness2/measure/apply", post(api::apply_measure))
        .route("/harness2/canary", get(api::get_canary).put(api::put_canary))
        .route("/harness2/canary/run", post(api::launch_canary))
        .route("/objectives", post(api::submit_objective))
        .route("/tickets", get(api::list_tickets))
        .route("/tickets/grant", post(api::grant_ticket))
        .route("/tickets/{id}", get(api::ticket))
        .route("/tickets/{id}/pause", post(api::pause_ticket))
        .route("/tickets/{id}/resume", post(api::resume_ticket))
        .route("/tickets/{id}/cancel", post(api::cancel_ticket))
        .route("/tickets/{id}/retry", post(api::retry_ticket))
        .route("/research", get(api::research_list))
        .route("/research-memory", get(api::research_memory))
        .route("/research-memory/records/{id}/links/{link}", get(api::research_memory_link))
        .route("/literature/texts/{paper}/passage", get(api::text_passage))
        .route("/research/{root}", get(api::research_records))
        .route("/research/{root}/choose", post(api::research_choose))
        .route("/research/{root}/decline", post(api::research_decline))
        .route("/research/{root}/resume", post(api::research_resume))
        .route("/research/{root}/claims/{claim}/review", post(api::research_review))
        .route("/judge", get(api::judge_view).put(api::judge_set))
        .route("/judge/calibrations", post(api::judge_calibrate))
        .route("/tickets/{id}/fetch-branch", post(api::fetch_ticket_branch))
        .route("/assignments/{id}/snapshot", get(api::assignment_snapshot))
        .route("/assignments/{id}/observations", get(api::assignment_observations))
        .route("/assignments/{id}/activity", get(api::assignment_activity))
        .route("/tickets/{id}/snapshots", get(api::ticket_snapshots))
        .route("/tickets/{id}/diagnoses", get(api::ticket_diagnoses))
        .route("/stagnation/settings", get(api::stagnation_settings).put(api::put_stagnation_settings))
        .route("/stagnation/{id}/dismiss", post(api::dismiss_proposal))
        .route("/stagnation/{id}/draft", post(api::draft_from_proposal))
        .route("/assignments/{id}/improvement-draft", post(api::draft_from_assignment))
        .route("/drafts/{id}/request", post(api::request_from_draft))
        .route("/projects/{id}/private-files", get(api::private_files).put(api::set_private_files))
        .route("/runtime-sign-ins", get(api::runtime_sign_ins))
        .route("/skills", get(api::skill_catalog))
        .route("/tools", get(api::tools))
        .route("/tools/trackio/install", post(api::install_trackio))
        .route("/trackio/dashboard", post(api::trackio_dashboard))
        .route("/skills/import", post(api::import_skills))
        .route("/runtime-sign-ins/{runtime}", axum::routing::put(api::set_runtime_sign_in).delete(api::delete_runtime_sign_in))
        .route("/engine", get(api::engine_status).put(api::put_engine))
        .route("/terminal", get(crate::terminal::upgrade));
    // Test builds only: R1.0's parity test replays a ticket's first turn in the evaluation
    // container.
    let api_routes = if crate::engine::test_mode() {
        api_routes
            .route("/test/evaluation/replays", post(api::start_test_replay))
            .route("/test/evaluation/replays/{id}", get(api::test_replay))
            .route("/test/taskbench/spikes", post(api::start_test_spike))
            .route("/test/taskbench/spikes/{id}", get(api::test_spike))
            .route("/test/snapshots/{id}/materialize", post(api::test_materialize))
            .route("/test/snapshots/{id}/start", post(api::test_rollout_start))
            .route("/test/evaluation/grants", post(api::test_arm_evaluation))
            .route("/test/assignments/{id}/old-rows", post(api::test_store_old_rows))
            .route("/test/synthetic", post(api::test_synthetic))
            .route("/test/synthetic/sweep", post(api::test_sweep_fixture))
            .route("/test/synthetic/harness-runs", post(api::test_harness_runs_fixture))
            .route("/test/synthetic/memory", post(api::test_memory_fixture))
            .route("/test/synthetic/spend", post(api::test_spend_fixture))
            .route("/test/streams/drop", post(api::test_drop_streams))
            .route("/test/evaluation/grants/{rollout}", get(api::test_evaluation_record).delete(api::test_disarm_evaluation))
            .route("/test/evaluation/research-score", post(api::test_score_research))
    } else {
        api_routes
    };
    Router::new()
        .nest("/api", api_routes.layer(middleware::from_fn_with_state(state.clone(), redact_json)))
        .fallback(static_asset)
        .layer(middleware::from_fn_with_state(state.clone(), guard))
        .with_state(state)
}

fn is_loopback_host(host: &str, port: u16) -> bool {
    ["127.0.0.1", "localhost", "[::1]"]
        .iter()
        .any(|name| host == format!("{name}:{port}") || host == *name)
}

/// I1.11 (I1-R6, found by I1's gate): every JSON answer to a read passes MROS's redaction, so no
/// endpoint shows a credential-shaped value stored before I1.1a's fix, whichever handler made the
/// answer (a project's experiments list didn't redact). Only reads: a call that issues a credential
/// (a gateway grant's token) answers with it by design. Streams, logs and files aren't JSON and pass
/// as they are; redaction is idempotent, so a handler that already redacts is unchanged.
async fn redact_json(State(state): State<Shared>, request: Request, next: Next) -> Response {
    let read = matches!(*request.method(), Method::GET | Method::HEAD);
    let response = next.run(request).await;
    if !read {
        return response;
    }
    let json = response.headers().get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).is_some_and(|ct| ct.starts_with("application/json"));
    if !json {
        return response;
    }
    let (mut parts, body) = response.into_parts();
    let Ok(bytes) = axum::body::to_bytes(body, usize::MAX).await else {
        return (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": "the answer could not be read to redact it" }))).into_response();
    };
    let Ok(mut value) = serde_json::from_slice::<Value>(&bytes) else {
        return Response::from_parts(parts, Body::from(bytes));
    };
    crate::credentials::redact_out(&state, &mut value);
    let Ok(out) = serde_json::to_vec(&value) else {
        return (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": "the answer could not be redacted" }))).into_response();
    };
    parts.headers.remove(header::CONTENT_LENGTH);
    Response::from_parts(parts, Body::from(out))
}

/// Host must be loopback (defeats DNS rebinding). State-changing requests and
/// websockets must not be cross-site, and any Origin must be our own.
pub async fn guard(State(state): State<Shared>, request: Request, next: Next) -> Response {
    let headers = request.headers();
    let host = headers.get(header::HOST).and_then(|v| v.to_str().ok()).unwrap_or("");
    if !is_loopback_host(host, state.port) {
        return (StatusCode::FORBIDDEN, "host not allowed").into_response();
    }
    let changes_state = !matches!(*request.method(), Method::GET | Method::HEAD | Method::OPTIONS);
    let websocket = headers.get(header::UPGRADE).is_some();
    if changes_state || websocket {
        if let Err(reason) = check_origin(headers, &state, websocket) {
            return (StatusCode::FORBIDDEN, reason).into_response();
        }
    }
    if request.uri().path().starts_with("/api/") && !has_token(&request, &state.token) {
        return (StatusCode::UNAUTHORIZED, Json(json!({ "error": "missing or invalid MROS token" }))).into_response();
    }
    let mut response = next.run(request).await;
    let h = response.headers_mut();
    h.insert("x-frame-options", HeaderValue::from_static("DENY"));
    h.insert("x-content-type-options", HeaderValue::from_static("nosniff"));
    h.insert("referrer-policy", HeaderValue::from_static("no-referrer"));
    response
}

/// The header carries the token; the query parameter exists only for the two
/// endpoints browsers cannot attach headers to (EventSource and WebSocket).
fn has_token(request: &Request, expected: &str) -> bool {
    if let Some(given) = request.headers().get("x-mros-token").and_then(|v| v.to_str().ok()) {
        return crate::auth::tokens_match(given, expected);
    }
    let path = request.uri().path();
    if path == "/api/events" || path == "/api/terminal" {
        let query = request.uri().query().unwrap_or("");
        return query.split('&').filter_map(|pair| pair.strip_prefix("token=")).any(|given| crate::auth::tokens_match(given, expected));
    }
    false
}

fn check_origin(headers: &HeaderMap, state: &AppState, websocket: bool) -> Result<(), &'static str> {
    if headers.get("sec-fetch-site").and_then(|v| v.to_str().ok()) == Some("cross-site") {
        return Err("cross-site request refused");
    }
    match headers.get(header::ORIGIN).and_then(|v| v.to_str().ok()) {
        // No Origin: a CLI or another non-browser client on this machine.
        None if websocket => Err("websocket requires an Origin"),
        None => Ok(()),
        Some(origin) => {
            let own = [format!("http://127.0.0.1:{}", state.port), format!("http://localhost:{}", state.port)];
            if own.iter().any(|o| o == origin) || state.dev_origin.as_deref() == Some(origin) {
                Ok(())
            } else {
                Err("origin not allowed")
            }
        }
    }
}

/// I1.4, test builds only: until when new streams are refused (`POST /api/test/streams/drop`), so a
/// test can hold a page's stream down while something is written, and check the page catches up.
pub static STREAMS_REFUSED_UNTIL: std::sync::atomic::AtomicI64 = std::sync::atomic::AtomicI64::new(0);

async fn events(State(state): State<Shared>) -> Response {
    if crate::engine::test_mode() && crate::store::now_ms() < STREAMS_REFUSED_UNTIL.load(std::sync::atomic::Ordering::SeqCst) {
        return (StatusCode::SERVICE_UNAVAILABLE, "a test is holding the stream down").into_response();
    }
    stream_of(&state).into_response()
}

fn stream_of(state: &Shared) -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    let hello = futures::stream::once(async { Ok(Event::default().data(json!({"type": "hello"}).to_string())) });
    // I1.11 (I1-R6, found by I1's gate): each message passes MROS's redaction before it leaves, as
    // every JSON answer to a read does: a run's log line, or a chat's words, may hold a
    // credential-shaped value its code or a model printed.
    let redactor = state.clone();
    // A test's drop (`streams-dropped`) ends the stream; nothing else does.
    let updates = BroadcastStream::new(state.events.subscribe()).take_while(|m| !matches!(m, Ok(v) if v["type"] == "streams-dropped")).map(move |message| {
        Ok(match message {
            Ok(mut value) => {
                crate::credentials::redact_out(&redactor, &mut value);
                Event::default().data(value.to_string())
            }
            // Fell behind and dropped events: the page refetches everything.
            Err(_) => Event::default().data(json!({"type": "resync"}).to_string()),
        })
    });
    Sse::new(hello.chain(updates)).keep_alive(KeepAlive::default())
}

/// Hashed assets are immutable; the HTML entry always revalidates; every other
/// path falls back to the entry for client-side routing.
async fn static_asset(uri: Uri) -> Response {
    let path = uri.path().trim_start_matches('/');
    if let Some(file) = Assets::get(path).filter(|_| !path.is_empty()) {
        let mime = mime_guess::from_path(path).first_or_octet_stream();
        let cache = if path.starts_with("assets/") { "public, max-age=31536000, immutable" } else { "no-cache" };
        return Response::builder()
            .header(header::CONTENT_TYPE, mime.as_ref())
            .header(header::CACHE_CONTROL, cache)
            .body(Body::from(file.data.into_owned()))
            .unwrap();
    }
    if path.starts_with("api/") {
        return (StatusCode::NOT_FOUND, Json(json!({"error": "no such endpoint"}))).into_response();
    }
    match Assets::get("index.html") {
        Some(index) => Response::builder()
            .header(header::CONTENT_TYPE, "text/html; charset=utf-8")
            .header(header::CACHE_CONTROL, "no-cache")
            .body(Body::from(index.data.into_owned()))
            .unwrap(),
        None => (
            StatusCode::SERVICE_UNAVAILABLE,
            "MROS UI is not built. Run `npm run build` in ui/, then rebuild mros.",
        )
            .into_response(),
    }
}

/// Binds the fixed port, or any free port when it is taken (another MROS or a dev server).
pub async fn bind(port: u16) -> std::io::Result<tokio::net::TcpListener> {
    match tokio::net::TcpListener::bind(("127.0.0.1", port)).await {
        Ok(listener) => Ok(listener),
        Err(_) => tokio::net::TcpListener::bind(("127.0.0.1", 0)).await,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_check_accepts_only_loopback_names() {
        assert!(is_loopback_host("127.0.0.1:4801", 4801));
        assert!(is_loopback_host("localhost:4801", 4801));
        assert!(!is_loopback_host("evil.example:4801", 4801));
        assert!(!is_loopback_host("127.0.0.1:9999", 4801));
    }
}

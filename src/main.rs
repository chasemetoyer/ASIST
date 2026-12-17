//! `mros`: one executable that is the CLI, the `mros up` server and the desktop app.
//!
//! The bundle's executable (`MROS.app/Contents/MacOS/MetoyerResearchOS`) started
//! with no arguments, which is how Finder starts it, is the app; `mros app` is the
//! same from a terminal; anything else is the CLI. The bundle's `mros` symlink is
//! the CLI face; its name differs from the executable's even on a case-insensitive disk.
mod activity;
mod agent_api;
mod agent_experiments;
mod literature;
mod agents;
mod api;
#[cfg(target_os = "macos")]
mod app;
mod auth;
mod approvals;
mod canary;
mod checks;
mod criteria;
mod demo;
mod diagnosis;
mod drafts;
mod egress;
mod engine;
mod evaluation;
mod evaluation_api;
mod fulltext;
mod gateway;
mod harness2;
mod harness2_model;
mod harness_registry;
mod harness_render;
mod improve;
mod integrity;
mod measure;
mod memory;
mod paths;
mod modal;
mod opencode_store;
mod orx;
mod procs;
mod profiles;
mod providers;
mod refine;
mod calibration;
mod judge;
mod research;
mod research_check;
mod power;
mod quality;
mod results;
mod stats;
mod sweep;
mod runs;
mod runtimes;
mod sandbox;
mod credential_audit;
mod explore;
mod facts;
mod research_memory;
mod spend;
mod synthetic;
mod credentials;
mod scan;
mod secrets;
mod skills;
mod snapshots;
mod stagnation;
mod taskbench;
mod server;
mod store;
mod trackio;
mod sysinfo;
mod terminal;
mod workspaces;

use std::sync::Arc;
use std::time::Duration;

/// OpenResearch's app uses 4791; MROS keeps its own fixed port so WebKit storage stays keyed to one origin.
const DEFAULT_PORT: u16 = 4801;
/// `CFBundleExecutable` in `scripts/build-macos-app.sh`.
const APP_EXECUTABLE: &str = "MetoyerResearchOS";

const USAGE: &str = "Metoyer Research OS

usage:
  mros app [--port N]              open the desktop window
  mros up [--port N] [--no-browser] serve the UI at http://127.0.0.1:PORT
  mros token                       print the API token (owner-only file in the data dir)
  mros tools [status]              what of MROS's tools is installed (trackio)
  mros tools install trackio       install trackio 0.43.0 as reviewed, into the data dir
  mros audit-credentials           count credential-shaped values MROS stored (read-only; counts,
                                   rules and row ids, never a value)
  mros --version

environment:
  MROS_DATA_DIR     data directory (default: ~/Library/Application Support/MROS)
  MROS_DEV_ORIGIN   extra loopback origin allowed to change state (the Vite dev server)
  MROS_NO_DEMO      do not seed the demo project on first run
  MROS_GATEWAY_PORT the model gateway's loopback port (default: any free port)
";

fn port_arg(args: &[String]) -> u16 {
    args.windows(2)
        .find(|w| w[0] == "--port")
        .and_then(|w| w[1].parse().ok())
        .or_else(|| std::env::var("MROS_PORT").ok().and_then(|p| p.parse().ok()))
        .unwrap_or(DEFAULT_PORT)
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let invoked_as = std::path::Path::new(&args[0]).file_name().and_then(|n| n.to_str()).unwrap_or("");
    // Started as `orx` inside an assignment's sandbox: MROS's own orx, before anything else
    // (no data folder, secret store or runtime).
    if invoked_as == "orx" {
        std::process::exit(orx::main(&args[1..]));
    }
    // R1's session restore: MROS's own helper reading an OpenCode session store, which MROS
    // starts inside its sandbox (`opencode_store::examine`). Nothing else is opened for it.
    if args.get(1).map(String::as_str) == Some(opencode_store::HELPER) {
        std::process::exit(opencode_store::helper_main(&args[2..]));
    }
    // R2.1: MROS's own helper parsing a paper's HTML page, which MROS starts inside its sandbox
    // with no network (`fulltext::parse_confined`). Nothing else is opened for it either.
    if args.get(1).map(String::as_str) == Some(fulltext::HELPER) {
        std::process::exit(fulltext::helper_main(&args[2..]));
    }
    let command = args.get(1).map(String::as_str);
    match command {
        None if invoked_as == APP_EXECUTABLE => run_app(&args),
        Some("app") => run_app(&args),
        Some("up") => {
            let runtime = tokio::runtime::Runtime::new().expect("tokio runtime");
            let open = !args.iter().any(|a| a == "--no-browser");
            runtime.block_on(async {
                let (state, listener) = start(port_arg(&args), false).await;
                // The fragment is never sent to the server. The presence secret is not
                // printed: anything running as this user could start `mros up` and read it.
                // Approvals and secrets are handled in the desktop window. Debug builds
                // print it only for the end-to-end tests.
                let show_presence = cfg!(debug_assertions) && std::env::var("MROS_TEST_SHOW_PRESENCE").is_ok_and(|v| v == "1");
                let url = if show_presence {
                    format!("http://127.0.0.1:{}/#token={}&presence={}", state.port, state.token, state.presence)
                } else {
                    format!("http://127.0.0.1:{}/#token={}", state.port, state.token)
                };
                println!("mros up: http://127.0.0.1:{}  (data: {})", state.port, paths::data_dir().display());
                println!("mros up: open {url}");
                if !show_presence {
                    eprintln!("mros up: approving spend and storing secrets need the desktop window (MROS.app)");
                }
                if open {
                    let _ = std::process::Command::new("/usr/bin/open").arg(&url).spawn();
                }
                serve(state.clone(), listener, shutdown_signal()).await;
                stop(&state);
            });
        }
        Some("token") => {
            let _ = paths::ensure_data_dir();
            match auth::load_or_create_token() {
                Ok(token) => println!("{token}"),
                Err(e) => {
                    eprintln!("mros: cannot read the token: {e}");
                    std::process::exit(1);
                }
            }
        }
        // MROS's own tools (S3.5): trackio, installed only when you run this.
        Some("tools") => match (args.get(2).map(String::as_str), args.get(3).map(String::as_str)) {
            (None | Some("status"), None) => println!("{}", serde_json::to_string_pretty(&serde_json::json!({ "trackio": trackio::status() })).unwrap_or_default()),
            (Some("install"), Some("trackio")) => {
                let runtime = tokio::runtime::Runtime::new().expect("tokio runtime");
                match runtime.block_on(trackio::install()) {
                    Ok(status) => println!("{}", serde_json::to_string_pretty(&status).unwrap_or_default()),
                    Err(e) => {
                        eprintln!("mros: trackio was not installed: {e:#}");
                        std::process::exit(1);
                    }
                }
            }
            _ => {
                eprintln!("usage: mros tools [status | install trackio]");
                std::process::exit(2);
            }
        },
        // I1.1a: the read-only scan of what MROS stored before its request check. It prints counts,
        // rules and row ids, never a value, and writes nothing.
        Some("audit-credentials") => match credential_audit::run(&paths::data_dir()) {
            Ok(report) => println!("{}", serde_json::to_string_pretty(&report).unwrap_or_default()),
            Err(e) => {
                eprintln!("mros: audit-credentials: {e:#}");
                std::process::exit(1);
            }
        },
        Some("--version") | Some("-V") | Some("version") => println!("mros {}", env!("CARGO_PKG_VERSION")),
        _ => {
            print!("{USAGE}");
            if command.is_some_and(|c| !matches!(c, "help" | "--help" | "-h")) {
                std::process::exit(2);
            }
        }
    }
}

/// One MROS per data directory, so a second app or `mros up` (started by hand or by an
/// agent) cannot serve the same store. The kernel releases the lock when the process
/// ends, however it ends; runs do not inherit it.
fn lock_data_dir() {
    use std::os::unix::io::AsRawFd;
    static LOCK: std::sync::OnceLock<std::fs::File> = std::sync::OnceLock::new();
    let path = paths::data_dir().join("mros.lock");
    let file = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(&path).unwrap_or_else(|e| {
        eprintln!("mros: cannot open {}: {e}", path.display());
        std::process::exit(1)
    });
    if unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
        eprintln!("mros: another MROS is already using {}; quit it first", paths::data_dir().display());
        std::process::exit(1);
    }
    let _ = LOCK.set(file);
}

async fn start(port: u16, desktop: bool) -> (server::Shared, tokio::net::TcpListener) {
    if let Err(e) = paths::ensure_data_dir() {
        eprintln!("mros: cannot create {}: {e}", paths::data_dir().display());
        std::process::exit(1);
    }
    lock_data_dir();
    let store = store::Store::open(&paths::db_path()).unwrap_or_else(|e| {
        eprintln!("mros: cannot open the store: {e:#}");
        std::process::exit(1)
    });
    let token = auth::load_or_create_token().unwrap_or_else(|e| {
        eprintln!("mros: cannot create the API token: {e}");
        std::process::exit(1)
    });
    let secrets = secrets::SecretStore::for_data_dir(&paths::data_dir()).unwrap_or_else(|e| {
        eprintln!("mros: {e:#}");
        std::process::exit(1)
    });
    // Read the Keychain now, so that after an update its one-time dialog appears at launch,
    // not in the middle of a chat. A refusal is remembered; MROS runs without secrets.
    if let Err(e) = secrets.all() {
        eprintln!("mros: secrets unavailable: {e:#}");
    } else if let Err(e) = integrity::ensure_key(&secrets) {
        eprintln!("mros: cannot create the signing key; approvals and secret declarations will be refused: {e:#}");
    }
    // R2.10: your OpenAlex key, if you stored one: sent to OpenAlex alone.
    literature::set_openalex_key(secrets.get(literature::OPENALEX_KEY).ok().flatten());
    // Milestone-1 stores kept values in plaintext: move them into the secret store once.
    match secrets::migrate_plaintext(&store, &secrets, &paths::db_path()) {
        Ok(Some(report)) => {
            eprintln!("mros: moved {} stored value(s) into the {}", report["moved"].as_array().map_or(0, Vec::len), secrets.kind());
            let _ = store.set_setting("secrets_migration", &report);
        }
        Ok(None) => {}
        Err(e) => {
            eprintln!("mros: stored values were not moved into the {} and stay where they were: {e:#}", secrets.kind());
            let _ = store.set_setting("secrets_migration", &serde_json::json!({ "error": format!("{e:#}"), "at": store::now_ms() }));
        }
    }
    declare_legacy_env(&store, &secrets);
    let charged = store.interrupt_in_flight_calls().unwrap_or(0);
    if charged > 0 {
        eprintln!("mros: {charged} model call(s) were in flight when MROS stopped; charged at their reservation");
    }
    let interrupted = store.interrupt_streaming_messages().unwrap_or(0);
    let listener = server::bind(port).await.unwrap_or_else(|e| {
        eprintln!("mros: cannot bind 127.0.0.1: {e}");
        std::process::exit(1)
    });
    let port = listener.local_addr().map(|a| a.port()).unwrap_or(port);
    let gateway_listener = gateway::bind().await.unwrap_or_else(|e| {
        eprintln!("mros: cannot bind the model gateway: {e}");
        std::process::exit(1)
    });
    let gateway_port = gateway_listener.local_addr().map(|a| a.port()).unwrap_or(0);
    let agent_listener = agent_api::bind().await.unwrap_or_else(|e| {
        eprintln!("mros: cannot bind the agent API: {e}");
        std::process::exit(1)
    });
    let agent_port = agent_listener.local_addr().map(|a| a.port()).unwrap_or(0);
    let http = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(30))
        .read_timeout(Duration::from_secs(300))
        .user_agent(concat!("MROS/", env!("CARGO_PKG_VERSION")))
        .build()
        .expect("HTTP client");
    let (events, _) = tokio::sync::broadcast::channel(512);
    let dev_origin = std::env::var("MROS_DEV_ORIGIN")
        .ok()
        .filter(|o| o.starts_with("http://127.0.0.1:") || o.starts_with("http://localhost:"));
    let presence = auth::new_presence_secret();
    // I1.3a: the doorbell: after each write that commits new events, one ring with the newest seq.
    let bell = events.clone();
    store.on_events(move |seq| {
        let _ = bell.send(serde_json::json!({ "type": "events", "data": { "seq": seq } }));
    });
    let state = Arc::new(server::AppState { store, events, port, desktop, dev_origin, token, presence, secrets, gateway_port, agent_port, http });
    tokio::spawn(gateway::serve(state.clone(), gateway_listener));
    tokio::spawn(agent_api::serve(state.clone(), agent_listener));
    // Nothing is lost silently: queued runs are re-queued, live runs adopted, and
    // runs that ended while MROS was down are finished from their exit-code files.
    let runs_recovered = runs::recover(&state).await;
    match &runs_recovered {
        Ok((requeued, adopted, finished)) if requeued + adopted + finished + interrupted > 0 => eprintln!(
            "mros: recovery: {requeued} run(s) re-queued, {adopted} adopted, {finished} finished; {interrupted} interrupted message(s)"
        ),
        Ok(_) => {}
        Err(e) => eprintln!("mros: run recovery failed: {e:#}"),
    }
    // The engine's tickets: grants finished, assignments adopted or finished, effects
    // settled; then its dispatcher starts the work that is due.
    let engine_recovered = engine::recover(&state).await;
    match &engine_recovered {
        Ok(r) if r["adopted"].as_u64().unwrap_or(0) + r["finished"].as_u64().unwrap_or(0) + r["uncertain"].as_u64().unwrap_or(0) + r["granted"].as_u64().unwrap_or(0) > 0 => {
            eprintln!("mros: engine recovery: {r}")
        }
        Ok(_) => {}
        Err(e) => eprintln!("mros: engine recovery failed: {e:#}"),
    }
    // I1.1b: one `mros-started` event per start, with what recovery did, so a restart is on the
    // timeline (`docs/EVENT-SCHEMA.md`). A recovery that failed says so in the event's error.
    {
        let (rq, ra, rf) = runs_recovered.as_ref().map(|t| *t).unwrap_or((0, 0, 0));
        let e = engine_recovered.as_ref().ok().cloned().unwrap_or_else(|| serde_json::json!({}));
        let failed: Vec<String> = [runs_recovered.as_ref().err().map(|x| format!("runs: {x:#}")), engine_recovered.as_ref().err().map(|x| format!("engine: {x:#}"))].into_iter().flatten().collect();
        let payload = serde_json::json!({
            "version": env!("CARGO_PKG_VERSION"), "runsRequeued": rq, "runsAdopted": ra, "runsFinished": rf, "messagesInterrupted": interrupted,
            "grantsFinished": e["granted"].as_u64().unwrap_or(0), "assignmentsAdopted": e["adopted"].as_u64().unwrap_or(0), "assignmentsFinished": e["finished"].as_u64().unwrap_or(0),
            "effectsRedelivered": e["redelivered"].as_u64().unwrap_or(0), "effectsUncertain": e["uncertain"].as_u64().unwrap_or(0), "plans": e["plans"].as_u64().unwrap_or(0),
        });
        let error = (!failed.is_empty()).then(|| failed.join("; "));
        if let Err(x) = state.store.record_event("mros-started", "mros", &store::EventIds::default(), &payload, None, error.as_deref()) {
            eprintln!("mros: the start was not recorded: {x:#}");
        }
    }
    engine::start(state.clone());
    // R2.5: MROS's claim judge, which judges research records on a worker of its own.
    judge::start(state.clone());
    if let Err(e) = demo::seed_if_empty(&state).await {
        eprintln!("mros: demo project not created: {e:#}");
    }
    (state, listener)
}

/// Milestone-1 runs received every variable. Once, existing experiments get exactly
/// the variables that had values, as an explicit, signed list the user can narrow.
fn declare_legacy_env(store: &store::Store, secrets: &secrets::SecretStore) {
    if store.get_setting("env_scoping").ok().flatten().is_some() {
        return;
    }
    let Ok(with_values) = secrets.names() else { return };
    let names: Vec<String> = store.list_env().unwrap_or_default().into_iter().map(|m| m.key).filter(|k| with_values.contains(k)).collect();
    let mut declared = 0;
    if !names.is_empty() {
        for id in store.legacy_experiment_ids().unwrap_or_default() {
            match integrity::sign(secrets, &integrity::env_keys_payload(&id, &names)) {
                Ok(sig) if store.set_env_keys(&id, &names, &sig).is_ok() => declared += 1,
                Ok(_) => {}
                // No signing key yet (the Keychain was unavailable): try again next start.
                Err(_) => return,
            }
        }
    }
    let _ = store.set_setting("env_scoping", &serde_json::json!({ "at": store::now_ms(), "declared": names, "experiments": declared }));
}

async fn serve(state: server::Shared, listener: tokio::net::TcpListener, shutdown: impl std::future::Future<Output = ()> + Send + 'static) {
    // I1.3a: Research Memory's cache, filled once in the background, so your first search finds it warm.
    let warming = state.clone();
    tokio::task::spawn_blocking(move || research_memory::warm(&warming));
    let app = server::router(state);
    if let Err(e) = axum::serve(listener, app).with_graceful_shutdown(shutdown).await {
        eprintln!("mros: server stopped: {e}");
    }
}

async fn shutdown_signal() {
    use tokio::signal::unix::{signal, SignalKind};
    let mut term = signal(SignalKind::terminate()).expect("SIGTERM handler");
    tokio::select! {
        _ = tokio::signal::ctrl_c() => {}
        _ = term.recv() => {}
    }
}

/// Runs are left running for the next MROS to adopt; agent turns are stopped and
/// recorded as interrupted.
fn stop(state: &server::Shared) {
    agents::shutdown();
    trackio::shutdown();
    let _ = state.store.interrupt_streaming_messages();
}

#[cfg(target_os = "macos")]
fn run_app(args: &[String]) {
    import_login_shell_path();
    let runtime = tokio::runtime::Runtime::new().expect("tokio runtime");
    let (state, listener) = runtime.block_on(start(port_arg(args), true));
    let url = format!("http://127.0.0.1:{}/", state.port);
    runtime.spawn(serve(state.clone(), listener, std::future::pending()));
    let (token, presence) = (state.token.clone(), state.presence.clone());
    // tao needs the main thread; the runtime keeps serving on its worker threads.
    app::run(url, token, presence, Box::new(move || stop(&state)));
}

#[cfg(not(target_os = "macos"))]
fn run_app(_args: &[String]) {
    eprintln!("mros: the desktop window is macOS-only in this milestone; use `mros up`");
    std::process::exit(2);
}

/// A Finder-launched app gets launchd's bare PATH and would miss agents installed
/// through the shell, so ask the user's login shell for its PATH once at startup.
/// A profile that blocks cannot hang startup: the shell gets three seconds.
#[cfg(target_os = "macos")]
fn import_login_shell_path() {
    let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/zsh".into());
    let Ok(mut child) = std::process::Command::new(shell)
        .args(["-l", "-c", "printf '%s' \"$PATH\""])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
    else {
        return;
    };
    let deadline = std::time::Instant::now() + Duration::from_secs(3);
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => break,
            Ok(Some(_)) | Err(_) => return,
            Ok(None) if std::time::Instant::now() >= deadline => {
                let _ = child.kill();
                let _ = child.wait();
                eprintln!("mros: the login shell did not report PATH within 3 s; using the launch PATH");
                return;
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(50)),
        }
    }
    let mut out = String::new();
    if let Some(mut stdout) = child.stdout.take() {
        use std::io::Read;
        let _ = stdout.read_to_string(&mut out);
    }
    let path = out.trim();
    if path.contains('/') {
        std::env::set_var("PATH", path);
    }
}

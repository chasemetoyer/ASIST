//! Modal: a compute backend for Python experiments (and later GPU training), kept
//! separate from the model-API credits.
//!
//! An experiment with backend `modal` runs through MROS's own launcher
//! (`workers/modal/launcher.py`) in a Modal Sandbox. The experiment's files are
//! uploaded, never imported on this Mac. Every run needs an approval whose ceiling is
//! the worst case: the published Sandbox rates for the requested CPU, memory and GPU,
//! times the timeout. MROS also stops the run at a wall-clock limit of its own.
//!
//! The Modal client gets the token from the secret store and a config path of MROS's
//! own that never exists, so `~/.modal.toml` is never read.
use crate::approvals;
use crate::paths;
use crate::server::Shared;
use crate::store::Experiment;
use anyhow::{bail, Context, Result};
use serde::Serialize;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

pub const LAUNCHER: &str = include_str!("../workers/modal/launcher.py");
pub const RATES_SOURCE: &str = "https://modal.com/pricing";
pub const RATES_CHECKED: &str = "2026-11-02";
/// Sandboxes run at non-preemptible rates (3× list) for CPU and memory, list for GPUs.
const SANDBOX_CPU_CORE_S: f64 = 0.000_039_42;
const SANDBOX_MEM_GIB_S: f64 = 0.000_006_67;
const GPU_S: [(&str, f64); 9] = [
    ("T4", 0.000_164), ("L4", 0.000_222), ("A10", 0.000_306), ("L40S", 0.000_542), ("A100-40GB", 0.000_583),
    ("A100-80GB", 0.000_694), ("H100", 0.001_097), ("H200", 0.001_261), ("B200", 0.001_736),
];
/// Room for image builds and uploads on top of the Sandbox's own timeout.
pub const BUILD_ALLOWANCE: Duration = Duration::from_secs(15 * 60);
const MAX_SOURCE_BYTES: u64 = 256 * 1024 * 1024;
const MAX_SOURCE_FILES: usize = 20_000;

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Spec {
    pub cpu: f64,
    pub memory_mib: u64,
    pub gpu: Option<String>,
    pub timeout_seconds: u64,
    pub python: String,
    pub pip: Vec<String>,
    /// `blocked` (default), `allowlist` or `open`.
    pub network: String,
    pub allow_domains: Vec<String>,
}

fn simple_token(s: &str) -> bool {
    !s.is_empty() && s.len() <= 200 && s.chars().all(|c| c.is_ascii_alphanumeric() || "-_.=<>!~[],:+".contains(c))
}

/// The experiment's `config.modal`, with defaults; anything out of range is refused.
pub fn spec_from_config(config: &Value) -> Result<Spec> {
    let m = config.get("modal").cloned().unwrap_or(json!({}));
    let spec = Spec {
        cpu: m["cpu"].as_f64().unwrap_or(1.0),
        memory_mib: m["memoryMiB"].as_u64().unwrap_or(2048),
        gpu: m["gpu"].as_str().map(|g| g.trim().to_ascii_uppercase()).filter(|g| !g.is_empty()),
        timeout_seconds: m["timeoutSeconds"].as_u64().unwrap_or(600),
        python: m["python"].as_str().unwrap_or("3.12").to_string(),
        pip: m["pip"].as_array().map(|a| a.iter().filter_map(|p| p.as_str().map(str::to_owned)).collect()).unwrap_or_default(),
        network: m["network"].as_str().unwrap_or("blocked").to_string(),
        allow_domains: m["allowDomains"].as_array().map(|a| a.iter().filter_map(|d| d.as_str().map(str::to_owned)).collect()).unwrap_or_default(),
    };
    if !(0.125..=64.0).contains(&spec.cpu) {
        bail!("modal.cpu must be between 0.125 and 64 cores");
    }
    if !(128..=262_144).contains(&spec.memory_mib) {
        bail!("modal.memoryMiB must be between 128 and 262144");
    }
    if let Some(gpu) = &spec.gpu {
        if gpu_rate(gpu).is_none() {
            bail!("modal.gpu {gpu:?} is not one of {}", GPU_S.iter().map(|(g, _)| *g).collect::<Vec<_>>().join(", "));
        }
    }
    if !(10..=86_400).contains(&spec.timeout_seconds) {
        bail!("modal.timeoutSeconds must be between 10 and 86400");
    }
    if !["3.10", "3.11", "3.12", "3.13"].contains(&spec.python.as_str()) {
        bail!("modal.python must be 3.10–3.13");
    }
    if let Some(bad) = spec.pip.iter().find(|p| !simple_token(p)) {
        bail!("modal.pip entry {bad:?} is not a plain requirement");
    }
    match spec.network.as_str() {
        "blocked" | "open" => {}
        "allowlist" if !spec.allow_domains.is_empty() && spec.allow_domains.iter().all(|d| simple_token(d)) => {}
        "allowlist" => bail!("modal.network allowlist needs modal.allowDomains"),
        other => bail!("modal.network must be blocked, allowlist or open (got {other:?})"),
    }
    Ok(spec)
}

fn gpu_rate(gpu: &str) -> Option<f64> {
    GPU_S.iter().find(|(g, _)| g.eq_ignore_ascii_case(gpu)).map(|(_, r)| *r)
}

/// The worst case at the published Sandbox rates; the approval ceiling rounds it up.
pub fn estimate(spec: &Spec) -> Value {
    let gpu = spec.gpu.as_deref().and_then(gpu_rate).unwrap_or(0.0);
    let per_second = spec.cpu.max(0.125) * SANDBOX_CPU_CORE_S + (spec.memory_mib.max(128) as f64 / 1024.0) * SANDBOX_MEM_GIB_S + gpu;
    let worst = per_second * spec.timeout_seconds as f64;
    json!({
        "perSecondUsd": per_second, "timeoutSeconds": spec.timeout_seconds, "worstCaseUsd": worst,
        "ceilingUsd": ((worst * 100.0).ceil() / 100.0).max(0.01),
        "ratesSource": RATES_SOURCE, "ratesChecked": RATES_CHECKED,
        "note": "Sandbox CPU and memory bill at 3× list; image builds and uploads may add cost. MROS stops the run at its timeout plus 15 minutes for the build.",
    })
}

/// Exactly what a Modal approval covers.
pub fn subject(experiment: &Experiment, spec: &Spec) -> Value {
    json!({ "experimentId": experiment.id, "command": experiment.command, "spec": spec, "env": experiment.env_keys })
}

pub fn approval_request(state: &Shared, experiment_id: &str) -> Result<(String, String, Value, Value, f64, f64)> {
    let experiment = state.store.get_experiment(experiment_id)?.context("experiment not found")?;
    if experiment.backend != "modal" {
        bail!("experiment {} runs on {}, not Modal", experiment.slug, experiment.backend);
    }
    let spec = spec_from_config(&experiment.config)?;
    let estimate = estimate(&spec);
    let worst = estimate["worstCaseUsd"].as_f64().unwrap_or(0.0);
    let ceiling = estimate["ceilingUsd"].as_f64().unwrap_or(0.01);
    let detail = format!(
        "`{}` in a Modal Sandbox: {} CPU, {} MiB{}, at most {} s, network {}.",
        experiment.command, spec.cpu, spec.memory_mib, spec.gpu.as_ref().map(|g| format!(", GPU {g}")).unwrap_or_default(), spec.timeout_seconds, spec.network
    );
    Ok((format!("Run {} on Modal", experiment.slug), detail, subject(&experiment, &spec), estimate, worst, ceiling))
}

fn config_path() -> PathBuf {
    paths::data_dir().join("modal").join("config.toml")
}

/// The token from the secret store and MROS's own (absent) config file.
pub fn client_env(state: &Shared) -> Result<Vec<(String, String)>> {
    let stored = state.secrets.all().context("the secret store is unavailable")?;
    let (Some(id), Some(secret)) = (stored.get("MODAL_TOKEN_ID"), stored.get("MODAL_TOKEN_SECRET")) else {
        bail!("no Modal token stored; add MODAL_TOKEN_ID and MODAL_TOKEN_SECRET on the Providers page");
    };
    std::fs::create_dir_all(config_path().parent().unwrap())?;
    Ok(vec![
        ("MODAL_TOKEN_ID".into(), id.clone()),
        ("MODAL_TOKEN_SECRET".into(), secret.clone()),
        ("MODAL_CONFIG_PATH".into(), config_path().to_string_lossy().into_owned()),
    ])
}

/// One `modal` CLI call: status, parsed JSON (or a short text), redacted.
async fn modal_cli(state: &Shared, env: &[(String, String)], args: &[&str]) -> Value {
    let started = Instant::now();
    let mut cmd = tokio::process::Command::new("modal");
    cmd.args(args).envs(env.iter().cloned()).env_remove("MODAL_PROFILE").env_remove("MODAL_ENVIRONMENT").stdin(std::process::Stdio::null()).kill_on_drop(true);
    let out = tokio::time::timeout(Duration::from_secs(45), cmd.output()).await;
    let redaction = state.redaction();
    let latency = started.elapsed().as_millis() as u64;
    match out {
        Ok(Ok(out)) => {
            let stdout = String::from_utf8_lossy(&out.stdout).to_string();
            let stderr = crate::procs::redact(&String::from_utf8_lossy(&out.stderr), &redaction);
            let parsed: Option<Value> = serde_json::from_str(&stdout).ok();
            let mut v = json!({ "command": format!("modal {}", args.join(" ")), "ok": out.status.success(), "latencyMs": latency });
            match parsed {
                Some(p) => v["result"] = json!(crate::procs::redact(&p.to_string(), &redaction).chars().take(4000).collect::<String>()),
                None if !stdout.trim().is_empty() => v["text"] = json!(crate::procs::redact(&stdout, &redaction).chars().take(1000).collect::<String>()),
                None => {}
            }
            if !out.status.success() {
                v["error"] = json!(stderr.lines().rev().take(4).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>().join("\n"));
            }
            v
        }
        Ok(Err(e)) => json!({ "command": format!("modal {}", args.join(" ")), "ok": false, "error": format!("could not run modal: {e}") }),
        Err(_) => json!({ "command": format!("modal {}", args.join(" ")), "ok": false, "error": "timed out after 45 s", "latencyMs": latency }),
    }
}

/// Free calls only: the client version, the token's workspace (by listing apps), the
/// live rates and this month's pre-credit summary.
pub async fn check(state: &Shared) -> Value {
    let version = tokio::process::Command::new("modal").arg("--version").output().await.ok().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string());
    let env = match client_env(state) {
        Ok(env) => env,
        Err(e) => return json!({ "client": version, "auth": { "ok": false, "skipped": format!("{e:#}") } }),
    };
    json!({
        "client": version,
        "auth": modal_cli(state, &env, &["app", "list", "--json", "--limit", "1"]).await,
        "rates": modal_cli(state, &env, &["billing", "rates", "--json"]).await,
        "summary": modal_cli(state, &env, &["billing", "summary", "--json"]).await,
        "note": "Billing figures are before credits; Modal exposes no remaining-credit balance.",
    })
}

fn shell_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

/// Copies what Git would see (tracked files plus untracked, non-ignored ones) into
/// `dest`, which the launcher uploads. Returns (files, bytes).
fn snapshot(project: &Path, dest: &Path) -> Result<(usize, u64)> {
    let out = std::process::Command::new("git").args(["ls-files", "-co", "--exclude-standard", "-z"]).current_dir(project).output()?;
    if !out.status.success() {
        bail!("the project is not a Git repository, so its files cannot be listed for upload");
    }
    let (mut files, mut bytes) = (0usize, 0u64);
    for rel in out.stdout.split(|b| *b == 0).filter(|r| !r.is_empty()) {
        let rel = Path::new(std::str::from_utf8(rel).context("non-UTF-8 path")?);
        let from = project.join(rel);
        let meta = match std::fs::symlink_metadata(&from) {
            Ok(m) if m.is_file() => m,
            _ => continue, // deleted, a symlink or a submodule: not uploaded
        };
        files += 1;
        bytes += meta.len();
        if files > MAX_SOURCE_FILES || bytes > MAX_SOURCE_BYTES {
            bail!("the project is larger than {} files or {} MiB; Modal runs upload it in full", MAX_SOURCE_FILES, MAX_SOURCE_BYTES / (1024 * 1024));
        }
        let to = dest.join(rel);
        std::fs::create_dir_all(to.parent().unwrap())?;
        std::fs::copy(&from, &to)?;
    }
    Ok((files, bytes))
}

/// For `runs::start`: uses the approval, snapshots the project, and writes the launcher
/// and its spec into the run directory. Returns the command the run executes (the
/// launcher) and what the manifest records about it.
pub fn prepare_run(state: &Shared, experiment: &Experiment, approval_id: &str, run_dir: &Path, project_dir: &Path) -> Result<(String, Value)> {
    let spec = spec_from_config(&experiment.config)?;
    let approval = approvals::consume(state, approval_id, "modal-run", &approvals::subject_sha(&subject(experiment, &spec)))?;
    let source = run_dir.join("modal-src");
    std::fs::create_dir_all(&source)?;
    let (files, bytes) = snapshot(project_dir, &source)?;
    let launcher = run_dir.join("mros_modal_launcher.py");
    std::fs::write(&launcher, LAUNCHER)?;
    let spec_path = run_dir.join("modal-spec.json");
    let spec_json = json!({
        "command": experiment.command, "cpu": spec.cpu, "memoryMiB": spec.memory_mib, "gpu": spec.gpu,
        "timeoutSeconds": spec.timeout_seconds, "python": spec.python, "pip": spec.pip, "network": spec.network,
        "allowDomains": spec.allow_domains, "env": experiment.env_keys, "source": source,
    });
    std::fs::write(&spec_path, serde_json::to_vec_pretty(&spec_json)?)?;
    let command = format!("modal run {} --spec {}", shell_quote(&launcher.to_string_lossy()), shell_quote(&spec_path.to_string_lossy()));
    Ok((
        command,
        json!({
            "approvalId": approval.id, "ceilingUsd": approval.max_usd, "spec": spec, "estimate": estimate(&spec),
            "launcherSha256": crate::gateway::sha256_hex(LAUNCHER.as_bytes()),
            "upload": { "files": files, "bytes": bytes },
            "wallClockLimitSeconds": spec.timeout_seconds + BUILD_ALLOWANCE.as_secs(),
        }),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn specs_default_safely_and_refuse_out_of_range_values() {
        let spec = spec_from_config(&json!({})).unwrap();
        assert_eq!((spec.cpu, spec.memory_mib, spec.timeout_seconds, spec.network.as_str()), (1.0, 2048, 600, "blocked"));
        assert!(spec_from_config(&json!({ "modal": { "gpu": "TPU" } })).is_err());
        assert!(spec_from_config(&json!({ "modal": { "timeoutSeconds": 999_999 } })).is_err());
        assert!(spec_from_config(&json!({ "modal": { "pip": ["torch; rm -rf /"] } })).is_err());
        assert!(spec_from_config(&json!({ "modal": { "network": "allowlist" } })).is_err());
        assert_eq!(spec_from_config(&json!({ "modal": { "gpu": "h100" } })).unwrap().gpu.as_deref(), Some("H100"));
    }

    #[test]
    fn the_estimate_uses_sandbox_rates_times_the_timeout() {
        // A smoke test: 0.25 CPU, 512 MiB, 120 s.
        let spec = spec_from_config(&json!({ "modal": { "cpu": 0.25, "memoryMiB": 512, "timeoutSeconds": 120 } })).unwrap();
        let e = estimate(&spec);
        let expected = (0.25 * SANDBOX_CPU_CORE_S + 0.5 * SANDBOX_MEM_GIB_S) * 120.0;
        assert!((e["worstCaseUsd"].as_f64().unwrap() - expected).abs() < 1e-12);
        assert_eq!(e["ceilingUsd"], json!(0.01));
        // An hour on one H100 with 8 cores and 32 GiB: about $5.87 worst case.
        let gpu = spec_from_config(&json!({ "modal": { "cpu": 8, "memoryMiB": 32768, "gpu": "H100", "timeoutSeconds": 3600 } })).unwrap();
        let worst = estimate(&gpu)["worstCaseUsd"].as_f64().unwrap();
        assert!((5.0..7.0).contains(&worst), "{worst}");
    }
}

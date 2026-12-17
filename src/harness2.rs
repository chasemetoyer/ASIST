//! Harness² integration, first stage: the official deterministic `harness2-demo`,
//! executed on an isolated Colima worker and evaluated by MROS itself.
//!
//! A demo job is an ordinary MROS run in a dedicated project, so it inherits queueing,
//! logs, cancellation, restart adoption and the write-once manifest. The project holds
//! the worker script and Dockerfile, so every run records exactly which worker ran it.
//!
//! The demo's proposer and selector are scripted, not model-backed. MROS scores every
//! real execution (base and candidate harnesses) against the signed ledger total it
//! computes itself, so the evaluation does not depend on Harness²'s own selection. The
//! results verify the pipeline; they are not evidence that an agent learned anything.
use crate::paths;
use crate::server::Shared;
use crate::store::{Experiment, Run};
use anyhow::{bail, Context, Result};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

pub const WORKER_DOCKERFILE: &str = include_str!("../workers/harness2/Dockerfile");
pub const WORKER_SCRIPT: &str = include_str!("../workers/harness2/run-demo.sh");
const PROJECT_SETTING: &str = "harness2_demo_project";
const EVALUATOR: &str = "mros-ledger-exact-match/1";
/// The worker the user approved: Apple Virtualization, 4 CPUs, 8 GiB (raised from 2 and
/// 4 on 2026-11-02 for model-backed refinement), no host mounts, and the user's active
/// Docker context left alone.
pub const COLIMA_START: [&str; 16] = [
    "start", "--vm-type", "vz", "--arch", "aarch64", "--cpus", "4", "--memory", "8", "--disk", "20", "--runtime", "docker", "--mount", "none", "--activate=false",
];

/// `MROS_HARNESS2_SOURCE`, else `~/Desktop/harness2`.
pub fn source_dir() -> PathBuf {
    std::env::var_os("MROS_HARNESS2_SOURCE")
        .map(PathBuf::from)
        .or_else(|| dirs::home_dir().map(|h| h.join("Desktop").join("harness2")))
        .unwrap_or_default()
}

async fn capture(program: &str, args: &[&str]) -> (bool, String) {
    match tokio::process::Command::new(program).args(args).stdin(std::process::Stdio::null()).output().await {
        Ok(out) => (out.status.success(), format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)).trim().to_string()),
        Err(e) => (false, e.to_string()),
    }
}

pub async fn status() -> Value {
    let colima_installed = capture("colima", &["version"]).await.0;
    let (running, colima_text) = capture("colima", &["status"]).await;
    let engine = if running {
        let (ok, text) = capture("docker", &["--context", "colima", "version", "--format", "{{.Server.Version}} {{.Server.Os}}/{{.Server.Arch}}"]).await;
        ok.then_some(text)
    } else {
        None
    };
    let source = source_dir();
    let commit = capture("git", &["-C", &source.to_string_lossy(), "rev-parse", "HEAD"]).await;
    let dirty = capture("git", &["-C", &source.to_string_lossy(), "status", "--porcelain"]).await;
    json!({
        "colima": { "installed": colima_installed, "running": running,
                    "detail": colima_text.lines().filter(|l| l.contains("msg=")).map(|l| l.split("msg=").nth(1).unwrap_or(l).trim_matches('"')).collect::<Vec<_>>() },
        "engine": engine,
        "startArgs": COLIMA_START,
        "source": { "path": source, "commit": commit.0.then_some(commit.1),
                    "uncommittedPaths": dirty.0.then(|| dirty.1.lines().count()) },
        "isolation": { "network": "none", "mounts": "none", "env": "none", "user": "10001 (non-root)",
                       "capabilities": "all dropped", "cpus": 2, "memory": "2g", "pids": 256 },
    })
}

/// Starts or stops the Colima worker with the approved settings.
pub async fn worker(action: &str) -> Result<Value> {
    let (ok, text) = match action {
        "start" => capture("colima", &COLIMA_START).await,
        "stop" => capture("colima", &["stop"]).await,
        _ => bail!("action must be start or stop"),
    };
    if !ok {
        bail!("colima {action} failed: {}", text.lines().last().unwrap_or_default());
    }
    Ok(status().await)
}

pub(crate) fn git_commit(dir: &Path, message: &str) -> Result<()> {
    let run = |args: &[&str]| {
        std::process::Command::new("git").args(["-c", "user.name=MROS", "-c", "user.email=mros@localhost"]).args(args).current_dir(dir).output()
    };
    if !dir.join(".git").exists() {
        run(&["init", "-q"])?;
    }
    run(&["add", "-A"])?;
    let dirty = run(&["status", "--porcelain"])?.stdout;
    if !dirty.is_empty() {
        let out = run(&["commit", "-q", "-m", message])?;
        if !out.status.success() {
            bail!("git commit failed: {}", String::from_utf8_lossy(&out.stderr));
        }
    }
    Ok(())
}

/// The dedicated project that holds the worker definition, created once and kept in
/// step with the worker files built into this binary (each change is a commit).
fn ensure_project(state: &Shared) -> Result<String> {
    let dir = paths::data_dir().join("projects").join("harness2-demo");
    std::fs::create_dir_all(&dir)?;
    std::fs::write(dir.join("Dockerfile"), WORKER_DOCKERFILE)?;
    std::fs::write(dir.join("run-demo.sh"), WORKER_SCRIPT)?;
    std::fs::write(
        dir.join("README.md"),
        "# Harness² deterministic demo\n\nManaged by MROS. Each run builds the worker image from a `git archive` of the Harness²\ncheckout and runs `harness2-demo` in Colima with no network, no host mounts and no\ncredentials. The demo's proposer and selector are scripted, not model-backed.\n",
    )?;
    git_commit(&dir, &format!("Worker definition from MROS {}", env!("CARGO_PKG_VERSION")))?;
    if let Some(id) = state.store.get_setting(PROJECT_SETTING)?.and_then(|v| v.as_str().map(str::to_owned)) {
        if state.store.get_project(&id)?.is_some() {
            return Ok(id);
        }
    }
    let project = state.store.insert_project("Harness² demo (deterministic)", &dir.to_string_lossy())?;
    state.store.set_setting(PROJECT_SETTING, &json!(project.id))?;
    state.emit("project", &project);
    Ok(project.id)
}

fn demo_experiment(state: &Shared, project_id: &str, k: u32, mode: &str) -> Result<Experiment> {
    let slug = format!("demo-k{k}-{mode}");
    if let Some(existing) = state.store.list_experiments(project_id)?.into_iter().find(|e| e.slug == slug) {
        return Ok(existing);
    }
    let source = source_dir();
    let command = format!("sh run-demo.sh --source '{}' --k {k} --mode {mode}", source.to_string_lossy().replace('\'', "'\\''"));
    state.store.insert_experiment(
        project_id,
        None,
        &slug,
        &format!("Harness² deterministic demo (k={k}, {mode})"),
        "harness2-demo",
        "Pipeline check: the official demo with scripted proposer and selector. Not a model-backed improvement experiment.",
        &command,
        &json!({ "k": k, "mode": mode, "source": source }),
        None,
        "colima",
    )
}

pub async fn launch_demo(state: &Shared, k: u32, mode: &str) -> Result<Run> {
    if !(1..=4).contains(&k) {
        bail!("k must be between 1 and 4");
    }
    if !matches!(mode, "parallel" | "sequential" | "both") {
        bail!("mode must be parallel, sequential or both");
    }
    let project = ensure_project(state)?;
    let experiment = demo_experiment(state, &project, k, mode)?;
    crate::runs::start(state.clone(), experiment).await
}

/// Every demo run with its MROS evaluation (computed once a run has finished, then kept).
pub fn jobs(state: &Shared) -> Result<Value> {
    let Some(project) = state.store.get_setting(PROJECT_SETTING)?.and_then(|v| v.as_str().map(str::to_owned)) else {
        return Ok(json!({ "jobs": [] }));
    };
    let mut jobs = vec![];
    for experiment in state.store.list_experiments(&project)? {
        for run in state.store.list_runs(&experiment.id)? {
            let evaluation = evaluation_for(&run);
            jobs.push(json!({ "experiment": experiment, "run": run, "evaluation": evaluation }));
        }
    }
    jobs.sort_by_key(|j| std::cmp::Reverse(j["run"]["queuedAt"].as_i64().or(j["run"]["startedAt"].as_i64()).unwrap_or(0)));
    Ok(json!({ "jobs": jobs }))
}

fn evaluation_for(run: &Run) -> Value {
    if !matches!(run.status.as_str(), "done" | "failed") {
        return Value::Null;
    }
    let Some(dir) = run.run_dir.as_ref().map(PathBuf::from) else { return Value::Null };
    // Write-once per evaluator version: a revised evaluator writes a new record, never over an old one.
    let saved = dir.join(format!("harness2-evaluation.{}.json", EVALUATOR.replace('/', "-")));
    if let Ok(text) = std::fs::read_to_string(&saved) {
        return serde_json::from_str(&text).unwrap_or(Value::Null);
    }
    match evaluate_output(&dir.join("harness2")) {
        Ok(evaluation) => {
            // Write-once, like the run's other records.
            if let Ok(mut f) = std::fs::OpenOptions::new().write(true).create_new(true).open(&saved) {
                use std::io::Write;
                let _ = f.write_all(serde_json::to_string_pretty(&evaluation).unwrap_or_default().as_bytes());
            }
            evaluation
        }
        Err(e) => json!({ "error": format!("{e:#}") }),
    }
}

/// The correct answer, computed by MROS from the task's ledger: the signed sum of every
/// amount, in exact cents, formatted as the demo's harness is asked to answer.
pub fn expected_total(ledger_csv: &str) -> Option<String> {
    let mut cents: i64 = 0;
    for line in ledger_csv.lines().skip(1).map(str::trim).filter(|l| !l.is_empty()) {
        let (negative, digits) = match line.strip_prefix('-') {
            Some(rest) => (true, rest),
            None => (false, line.trim_start_matches('+')),
        };
        let (whole, frac) = digits.split_once('.').unwrap_or((digits, "0"));
        if frac.len() > 2 || whole.is_empty() || !whole.chars().chain(frac.chars()).all(|c| c.is_ascii_digit()) {
            return None;
        }
        let value = whole.parse::<i64>().ok()? * 100 + format!("{frac:0<2}").parse::<i64>().ok()?;
        cents += if negative { -value } else { value };
    }
    let sign = if cents < 0 { "-" } else { "" };
    Some(format!("Total: {sign}{}.{:02}", cents.abs() / 100, cents.abs() % 100))
}

fn read_json(path: &Path) -> Result<Value> {
    let text = std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
    serde_json::from_str(&text).with_context(|| format!("parsing {}", path.display()))
}

fn answer(out: &Path, run_id: &str) -> Option<String> {
    let text = std::fs::read_to_string(out.join("executions").join(run_id).join("answer.txt")).ok()?;
    text.lines().next().map(|l| l.trim().to_string())
}

/// Lines removed from and added to `before` to get `after` (longest common subsequence).
pub fn line_diff(before: &str, after: &str) -> Vec<String> {
    let (a, b): (Vec<&str>, Vec<&str>) = (before.lines().collect(), after.lines().collect());
    if a.len() > 400 || b.len() > 400 {
        return vec!["(files too large to diff)".into()];
    }
    let mut lcs = vec![vec![0usize; b.len() + 1]; a.len() + 1];
    for i in (0..a.len()).rev() {
        for j in (0..b.len()).rev() {
            lcs[i][j] = if a[i] == b[j] { lcs[i + 1][j + 1] + 1 } else { lcs[i + 1][j].max(lcs[i][j + 1]) };
        }
    }
    let (mut i, mut j, mut out) = (0, 0, vec![]);
    while i < a.len() || j < b.len() {
        if i < a.len() && j < b.len() && a[i] == b[j] {
            i += 1;
            j += 1;
        } else if i < a.len() && (j == b.len() || lcs[i + 1][j] >= lcs[i][j + 1]) {
            out.push(format!("- {}", a[i]));
            i += 1;
        } else {
            out.push(format!("+ {}", b[j]));
            j += 1;
        }
    }
    out
}

/// Scores one demo output tree. Every number here comes from files the demo wrote and
/// from MROS's own expected totals; nothing is taken from Harness²'s judgement.
pub fn evaluate_output(out: &Path) -> Result<Value> {
    let demo = read_json(&out.join("demo.json"))?;
    let worker = read_json(&out.join("worker.json")).unwrap_or(Value::Null);
    let base_script = std::fs::read_to_string(out.join("base/scripts/summarize.py")).unwrap_or_default();
    let mut tasks = vec![];
    let mut cost = 0.0;
    let mut by_mode: std::collections::BTreeMap<String, (u32, u32, u32, u32)> = Default::default(); // tasks, base ok, base runs, chosen ok
    for row in demo["tasks"].as_array().cloned().unwrap_or_default() {
        let task = row["task"].as_str().context("task id")?.to_string();
        let expected = expected_total(&std::fs::read_to_string(out.join("sources").join(&task).join("ledger.csv"))?).context("ledger.csv is not a list of amounts")?;
        let summary_path = std::fs::read_dir(out.join("runs"))?
            .flatten()
            .map(|d| d.path().join(&task).join("summary.json"))
            .find(|p| p.is_file())
            .context("no summary.json for task")?;
        let summary = read_json(&summary_path)?;
        let base: Vec<Value> = summary["base"]
            .as_array()
            .cloned()
            .unwrap_or_default()
            .iter()
            .map(|b| {
                let given = answer(out, b["run_id"].as_str().unwrap_or(""));
                json!({ "label": b["label"], "answer": given, "correct": given.as_deref() == Some(expected.as_str()) })
            })
            .collect();
        let base_ok = base.iter().filter(|b| b["correct"] == true).count() as u32;
        let mut modes = serde_json::Map::new();
        for (mode, info) in summary["modes"].as_object().cloned().unwrap_or_default() {
            let selection_path = std::fs::read_dir(out.join("runs"))?
                .flatten()
                .flat_map(|run_root| std::fs::read_dir(run_root.path().join(&task).join("selection")).into_iter().flatten().flatten())
                .map(|s| s.path().join("selection.json"))
                .find(|p| read_json(p).map(|s| s["mode"] == json!(mode)).unwrap_or(false));
            let selection = selection_path.as_deref().map(read_json).transpose()?.unwrap_or(Value::Null);
            let chosen_run = selection["chosen_run_id"].as_str().unwrap_or("").to_string();
            let mode_root = chosen_run.split('/').next().unwrap_or("").to_string();
            let candidates: Vec<Value> = info["stages"]
                .as_array()
                .cloned()
                .unwrap_or_default()
                .iter()
                .map(|stage| {
                    cost += stage["usd"].as_f64().unwrap_or(0.0);
                    let label = stage["label"].as_str().unwrap_or("");
                    let given = answer(out, &format!("{mode_root}/{task}/{label}"));
                    json!({ "label": label, "kind": stage["dim"], "answer": given,
                            "correct": given.as_deref() == Some(expected.as_str()), "executionFailed": stage["execution_failed"] })
                })
                .collect();
            cost += selection["usd"].as_f64().unwrap_or(0.0);
            let chosen_label = selection["chosen_label"].as_str().unwrap_or("").to_string();
            let chosen_answer = answer(out, &chosen_run);
            let chosen_ok = chosen_answer.as_deref() == Some(expected.as_str());
            let chosen_script = std::fs::read_to_string(out.join("runs").join(&mode_root).join(&task).join("harnesses").join(&chosen_label).join("scripts/summarize.py")).unwrap_or_default();
            let entry = by_mode.entry(mode.clone()).or_default();
            entry.0 += 1;
            entry.1 += base_ok;
            entry.2 += base.len() as u32;
            entry.3 += chosen_ok as u32;
            modes.insert(mode.clone(), json!({
                "candidates": candidates,
                "chosen": { "label": chosen_label, "isBase": selection["chosen_is_base"], "answer": chosen_answer, "correct": chosen_ok, "why": selection["why"] },
                "change": line_diff(&base_script, &chosen_script),
                "lesson": selection["experience"]["lesson"],
                "cue": selection["experience"]["cue"],
            }));
        }
        tasks.push(json!({
            "task": task, "status": row["status"], "expected": expected,
            "libraryEntriesBefore": row["library_entries_before"], "base": base, "modes": modes,
        }));
    }
    let summary: Value = by_mode
        .iter()
        .map(|(mode, (n, base_ok, base_runs, chosen_ok))| {
            (mode.clone(), json!({ "tasks": n, "baseCorrectRuns": base_ok, "baseRuns": base_runs, "chosenCorrect": chosen_ok }))
        })
        .collect::<serde_json::Map<_, _>>()
        .into();
    Ok(json!({
        "schema": 1,
        "evaluator": EVALUATOR,
        "evaluatorNote": "MROS recomputes each task's correct answer from its ledger.csv and checks every execution's answer.txt by exact match. Harness²'s own selection is reported but not trusted for scoring. It re-scores the same tasks the selector used; there is no held-out task, so a correct adopted harness is expected by construction and says nothing about generalisation.",
        "kind": "deterministic-demo",
        "modelBacked": false,
        "claim": "Pipeline verification only. The demo's proposer and selector are scripted, so a better candidate here does not show that an AI agent learned or improved.",
        "worker": worker,
        "done": demo["done"], "failed": demo["failed"],
        "executions": demo["execution_count"], "editorCalls": demo["editor_calls"],
        "costUsd": cost,
        "summary": summary,
        "tasks": tasks,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expected_totals_are_exact_signed_cents() {
        assert_eq!(expected_total("amount\n100.25\n-20.10\n5.00\n").unwrap(), "Total: 85.15");
        assert_eq!(expected_total("amount\n35.50\n-10.25\n-5.00\n").unwrap(), "Total: 20.25");
        assert_eq!(expected_total("amount\n-1.5\n0.25\n").unwrap(), "Total: -1.25");
        assert!(expected_total("amount\n1.234\n").is_none(), "more than two decimals is not a currency amount");
        assert!(expected_total("amount\nabc\n").is_none());
    }

    #[test]
    fn line_diff_reports_the_changed_line() {
        let base = "a\ntotal = sum(x for x in xs if x > 0)\nprint(total)\n";
        let chosen = "a\ntotal = sum(x for x in xs)\nprint(total)\n";
        assert_eq!(line_diff(base, chosen), vec!["- total = sum(x for x in xs if x > 0)", "+ total = sum(x for x in xs)"]);
        assert!(line_diff("same\n", "same\n").is_empty());
    }

    /// The fixture is a subset of a real `harness2-demo --k 2 --mode both` output tree
    /// from commit 6868817 run on the Colima worker (see tests/fixtures/harness2-demo/).
    #[test]
    fn a_real_demo_output_is_scored_independently() {
        let out = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/harness2-demo");
        let e = evaluate_output(&out).unwrap();
        assert_eq!((e["done"].as_i64(), e["failed"].as_i64(), e["modelBacked"].as_bool()), (Some(2), Some(0), Some(false)));
        assert_eq!(e["costUsd"].as_f64(), Some(0.0));
        for mode in ["agg", "seq"] {
            let s = &e["summary"][mode];
            assert_eq!((s["tasks"].as_u64(), s["baseCorrectRuns"].as_u64(), s["chosenCorrect"].as_u64()), (Some(2), Some(0), Some(2)), "{mode}: {s}");
        }
        let first = &e["tasks"][0];
        assert_eq!(first["expected"], "Total: 85.15");
        assert_eq!(first["base"][0]["answer"], "Total: 105.25", "the base harness drops the credits");
        let change = first["modes"]["agg"]["change"].as_array().unwrap();
        assert!(change.iter().any(|l| l.as_str().unwrap().starts_with("- ") && l.as_str().unwrap().contains("if amount > 0")), "{change:?}");
        assert_eq!(e["tasks"][1]["libraryEntriesBefore"]["agg"], 1, "the second task starts with the first task's lesson");
    }
}

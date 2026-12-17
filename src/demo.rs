//! A first-run demo project whose experiments genuinely run on this machine:
//! tabular Q-learning on a sparse-reward chain, with and without a count-based
//! novelty bonus. Small enough to finish in about a second with stock `python3`.
use crate::server::Shared;
use anyhow::Result;
use serde_json::json;

const TRAIN_PY: &str = r#""""Sparse-reward chain world: does a count-based novelty bonus help exploration?

Config comes from MROS_CONFIG (JSON): {"beta": novelty coefficient, "episodes": N, "length": chain length}.
Seed comes from MROS_SEED. Metrics are printed as `METRIC name=value` lines.
"""
import json, math, os, random

cfg = json.loads(os.environ.get("MROS_CONFIG") or "{}")
beta = float(cfg.get("beta", 0.0))
episodes = int(cfg.get("episodes", 300))
length = int(cfg.get("length", 12))
seed = int(os.environ.get("MROS_SEED", "0"))
rng = random.Random(seed)

q = [[0.0, 0.0] for _ in range(length)]  # actions: 0 = left, 1 = right
visits = [0] * length
alpha, gamma, eps = 0.2, 0.97, 0.05
first_success = None
returns = []

for ep in range(episodes):
    s, total = 0, 0.0
    for t in range(4 * length):
        if rng.random() < eps or q[s][0] == q[s][1]:
            a = rng.randrange(2)
        else:
            a = 0 if q[s][0] > q[s][1] else 1
        s2 = max(0, s - 1) if a == 0 else min(length - 1, s + 1)
        visits[s2] += 1
        extrinsic = 1.0 if s2 == length - 1 else 0.0
        intrinsic = beta / math.sqrt(visits[s2])
        target = extrinsic + intrinsic + (0.0 if extrinsic else gamma * max(q[s2]))
        q[s][a] += alpha * (target - q[s][a])
        total += extrinsic
        s = s2
        if extrinsic:
            break
    returns.append(total)
    if total > 0 and first_success is None:
        first_success = ep
    if ep % 25 == 0 or ep == episodes - 1:
        window = returns[-25:]
        print(f"METRIC episode={ep} success_rate={sum(window) / len(window):.3f}")

coverage = sum(1 for v in visits if v > 0) / length
print(f"METRIC final_success_rate={sum(returns[-50:]) / 50:.3f} coverage={coverage:.3f} first_success={first_success if first_success is not None else episodes}")
print("done: beta=%.2f seed=%d" % (beta, seed))
"#;

const README: &str = "# Intrinsic motivation demo\n\nA tiny, fully local MROS project. `train.py` runs tabular Q-learning on a sparse-reward\nchain and optionally adds a count-based novelty bonus (`beta`). The three seeded\nexperiments form a lineage: a baseline without the bonus and two children that add it.\n\nRun them from the Experiments panel; logs and metrics are recorded per run.\n";

/// Seeds the demo once, when the store has no projects and `MROS_NO_DEMO` is unset.
pub async fn seed_if_empty(state: &Shared) -> Result<()> {
    if std::env::var_os("MROS_NO_DEMO").is_some() || !state.store.list_projects()?.is_empty() {
        return Ok(());
    }
    let dir = crate::paths::data_dir().join("projects").join("intrinsic-motivation-demo");
    std::fs::create_dir_all(&dir)?;
    std::fs::write(dir.join("train.py"), TRAIN_PY)?;
    std::fs::write(dir.join("README.md"), README)?;
    let git = |args: &[&str]| {
        std::process::Command::new("git")
            .args(["-c", "user.name=MROS", "-c", "user.email=mros@localhost"])
            .args(args)
            .current_dir(&dir)
            .output()
    };
    if !dir.join(".git").exists() {
        let _ = git(&["init", "-q"]);
        let _ = git(&["add", "-A"]);
        let _ = git(&["commit", "-q", "-m", "Demo: sparse-reward chain with optional novelty bonus"]);
    }
    let project = state.store.insert_project("intrinsic-motivation (demo)", &dir.to_string_lossy())?;
    std::fs::create_dir_all(crate::paths::artifacts_dir(&project.id))?;
    let command = "python3 train.py";
    let base = state.store.insert_experiment(
        &project.id, None, "chain-baseline", "Chain baseline, no novelty bonus", "baseline",
        "Reference point: how many episodes epsilon-greedy (random tie-breaking) needs to first reach the goal of a 12-state chain.",
        command, &json!({"beta": 0.0, "episodes": 300, "length": 12}), Some(1), "local",
    )?;
    for (slug, title, beta, hypothesis) in [
        ("novelty-beta-0.1", "Count-based novelty bonus, beta 0.1", 0.1, "Prediction: a small count-based bonus reaches the goal no later than the baseline (falsified if first_success is later)."),
        ("novelty-beta-0.5", "Count-based novelty bonus, beta 0.5", 0.5, "Prediction: a large bonus delays first success by rewarding revisits away from the goal."),
    ] {
        state.store.insert_experiment(
            &project.id, Some(&base.id), slug, title, "experiment", hypothesis,
            command, &json!({"beta": beta, "episodes": 300, "length": 12}), Some(1), "local",
        )?;
    }
    let chat = state.store.insert_chat(&project.id, "Welcome to Metoyer Research OS", "echo", None, None)?;
    state.store.insert_message(
        &chat.id,
        "assistant",
        "Welcome to **Metoyer Research OS**. This demo project holds three experiments on intrinsic motivation. Open **Experiments** (⇧⌘E) to see them as a table or a lineage tree, and start a run to execute `train.py` locally. Logs and metrics are kept per run.\n\nThis chat uses the built-in *Echo* test harness. Pick Codex, Claude Code or OpenCode in the model picker to talk to a real agent in this project's directory.",
        "done",
    )?;
    Ok(())
}

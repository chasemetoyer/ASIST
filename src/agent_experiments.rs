//! Experiments an agent makes, and how their runs run (S3.4).
//!
//! An agent's ticket makes experiments through `orx create-experiment`, the way the ORX skills
//! expect: each has a branch `orx/<slug>` in the ticket's workspace, made from its parent's
//! branch, and a child inherits its parent's run command (a fixed contract).
//!
//! - **A signed origin.** The experiment records the ticket, its workspace and its branch,
//!   signed (`integrity`), so MROS knows it holds agent-written code whoever later asks to run
//!   it: the agent (`orx exp run`, or a report's request) or you (Run in the app). A record
//!   whose origin no longer verifies runs nowhere.
//! - **Its runs run only in MROS's sandbox** (`runs`): a copy of its branch's last commit (a
//!   `--no-local` clone, without the runtime configuration and instruction files a workspace
//!   leaves out), in a folder of the run's own, under `sandbox-exec` with a private home and
//!   temp folder, **no network**, no secret and nothing of yours. A run writes only its copy
//!   and its artifacts folder; its records (manifest, log, exit code, result) stay MROS's.
//! - **Readable by its ticket:** a ticket's assignments can read its runs' copies and
//!   artifacts (`outputs_of`), and nothing else of MROS's.
//! - **On this Mac only, for now:** Colima and Modal run your experiments, not an agent's.
use crate::agent_api::Grant;
use crate::engine::supervise::Confinement;
use crate::sandbox::Profile;
use crate::server::Shared;
use crate::store::{insert_event, EventIds, Experiment};
use crate::workspaces::{git, rev, run as run_git};
use anyhow::{bail, Context, Result};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

const ORIGIN: &str = "agent-experiment/1";
const TITLE_MAX: usize = 200;
const TEXT_MAX: usize = 4_000;

/// An experiment's branch in its ticket's workspace, as the ORX skills name it.
pub fn branch_of(slug: &str) -> String {
    format!("orx/{slug}")
}

fn payload(id: &str, project: &str, command: &str, origin: &Value) -> String {
    format!("{ORIGIN}|{id}|{project}|{}|{origin}", crate::gateway::sha256_hex(command.as_bytes()))
}

/// The experiment's origin when an agent made it; `None` for yours and MROS's own. An error
/// when its record was changed outside MROS: then it runs nowhere.
pub fn origin_of(state: &Shared, e: &Experiment) -> Result<Option<Value>> {
    let Some(origin) = &e.origin else {
        if e.origin_sig.is_some() {
            bail!("experiment {}'s record was changed outside MROS, so it runs nowhere", e.id);
        }
        return Ok(None);
    };
    if !crate::integrity::verify(&state.secrets, &payload(&e.id, &e.project_id, &e.command, origin), e.origin_sig.as_deref()) {
        bail!("experiment {}'s record was changed outside MROS, so it runs nowhere", e.id);
    }
    Ok(Some(origin.clone()))
}

/// Whether `ticket_id` made this experiment (a verified origin naming it).
pub fn made_by(state: &Shared, e: &Experiment, ticket_id: &str) -> bool {
    origin_of(state, e).ok().flatten().is_some_and(|o| o["ticket"] == ticket_id)
}

/// What `orx create-experiment` asks for.
#[derive(Debug, Default)]
pub struct CreateRequest {
    pub title: String,
    pub parent: Option<String>,
    pub baseline: bool,
    pub description: String,
    pub command: Option<String>,
    /// A pre-registered prediction (`--predict`, R1.2).
    pub predict: Option<String>,
}

/// A pre-registered prediction (R1.2): what an experiment's run should log, stated and signed
/// with the experiment, before any run. Judged once, on its run's first finish, against the last
/// value it logged; whether it held is a research outcome, never the agent's failure.
#[derive(Debug, Clone, PartialEq)]
pub struct Prediction {
    pub metric: String,
    pub op: String,
    pub value: f64,
}

impl Prediction {
    /// `<metric> <op> <number>`, with `op` one of `<`, `<=`, `>`, `>=` (never `==` on a number
    /// a run computes).
    pub fn parse(text: &str) -> Result<Prediction> {
        let shape = "a prediction is `<metric> <op> <number>`, as `val_loss < 0.3`, with op one of <, <=, >, >=";
        let parts: Vec<&str> = text.split_whitespace().collect();
        let [metric, op, value] = parts.as_slice() else { bail!("{shape}") };
        if metric.is_empty() || metric.len() > 64 || !metric.chars().all(|c| c.is_ascii_alphanumeric() || "_./-".contains(c)) || matches!(*metric, "step" | "series") {
            bail!("{shape}: {} is not a metric's name", crate::harness_registry::shown(metric));
        }
        if !matches!(*op, "<" | "<=" | ">" | ">=") {
            bail!("{shape}: {} is not one of them", crate::harness_registry::shown(op));
        }
        let value: f64 = value.parse().ok().filter(|v: &f64| v.is_finite()).with_context(|| format!("{shape}: {} is not a number", crate::harness_registry::shown(value)))?;
        Ok(Prediction { metric: metric.to_string(), op: op.to_string(), value })
    }

    /// What an experiment's origin holds of one.
    pub fn of(v: &Value) -> Option<Prediction> {
        let (metric, op, value) = (v["metric"].as_str()?, v["op"].as_str()?, v["value"].as_f64()?);
        matches!(op, "<" | "<=" | ">" | ">=").then(|| Prediction { metric: metric.into(), op: op.into(), value })
    }

    pub fn text(&self) -> String {
        format!("{} {} {}", self.metric, self.op, self.value)
    }

    pub fn json(&self) -> Value {
        json!({ "metric": self.metric, "op": self.op, "value": self.value, "text": self.text() })
    }

    pub fn holds(&self, logged: f64) -> bool {
        match self.op.as_str() {
            "<" => logged < self.value,
            "<=" => logged <= self.value,
            ">" => logged > self.value,
            _ => logged >= self.value,
        }
    }
}

/// Records whether a run's experiment's prediction held, once, on the run's first finish: the
/// last value it logged of the metric against what was predicted, signed with the experiment
/// before any run. Nothing for an experiment without one.
pub fn judge_prediction(state: &Shared, run: &crate::store::Run) {
    let Ok(Some(e)) = state.store.get_experiment(&run.experiment_id) else { return };
    let Ok(Some(origin)) = origin_of(state, &e) else { return };
    let Some(p) = Prediction::of(&origin["prediction"]) else { return };
    let logged = run.metrics.get(&p.metric).and_then(Value::as_f64).filter(|v| v.is_finite());
    // Tested only by a run that finished: one that failed tests nothing.
    let held = if run.status == "done" { logged.map(|v| p.holds(v)) } else { None };
    let ids = EventIds { ticket_id: origin["ticket"].as_str().map(String::from), project_id: Some(e.project_id.clone()), experiment_id: Some(e.id.clone()), run_id: Some(run.id.clone()), ..Default::default() };
    let payload = json!({ "experiment": e.id, "run": run.id, "status": run.status, "metric": p.metric, "op": p.op, "threshold": p.value, "logged": logged, "held": held });
    if let Err(err) = state.store.write(|tx| insert_event(tx, "prediction-checked", "mros", &ids, &payload, None, None)) {
        eprintln!("mros: run {}'s prediction was not recorded: {err:#}", run.id);
    }
}

fn slugify(title: &str) -> String {
    let mut slug = String::new();
    for c in title.trim().chars() {
        if c.is_ascii_alphanumeric() {
            slug.push(c.to_ascii_lowercase());
        } else if !slug.is_empty() && !slug.ends_with('-') {
            slug.push('-');
        }
        if slug.len() >= 40 {
            break;
        }
    }
    let slug = slug.trim_end_matches('-').to_string();
    if slug.is_empty() { "experiment".into() } else { slug }
}

/// Makes the experiment, or finds the one the same request made before (a resumed turn
/// asking again). Returns it, whether it is new, and where its branch started.
pub async fn create(state: &Shared, g: &Grant, r: CreateRequest) -> Result<(Experiment, bool, Value)> {
    let project = g.project_id.clone().context("this assignment belongs to no project, and an experiment needs one")?;
    let title = r.title.trim().to_string();
    if title.is_empty() || title.chars().count() > TITLE_MAX {
        bail!("an experiment needs a title (--title), of at most {TITLE_MAX} characters");
    }
    if r.description.chars().count() > TEXT_MAX {
        bail!("a description is at most {TEXT_MAX} characters");
    }
    let ws = PathBuf::from(&g.workspace);
    let record = crate::workspaces::record(&ws);
    if record.as_ref().map(|w| w.kind.as_str()) != Some("clone") {
        bail!("your workspace is not a Git clone (the project is not a Git repository), and an experiment is a branch of it");
    }
    let record = record.unwrap_or_else(|| unreachable!());
    let experiments = state.store.list_experiments(&project)?;
    let find = |p: &str| experiments.iter().find(|e| e.id == p || e.slug == p).cloned();
    let parent: Option<Experiment> = match (&r.parent, r.baseline) {
        (Some(_), true) => bail!("pass --parent or --baseline, not both"),
        (Some(p), false) => Some(find(p).with_context(|| format!("this project has no experiment {}", crate::harness_registry::shown(p)))?),
        (None, true) => None,
        // As in OpenResearch: a node without a parent attaches to the oldest root, unless it
        // asks to be a root of its own.
        (None, false) => experiments.iter().filter(|e| e.parent_id.is_none() && e.archived_at.is_none()).min_by_key(|e| e.created_at).cloned(),
    };
    let asked = r.command.as_deref().map(str::trim).filter(|c| !c.is_empty());
    let command = match (&parent, asked) {
        (Some(p), _) if p.command.trim().is_empty() => bail!("experiment {} has no run command to inherit", p.id),
        (Some(p), None) => p.command.clone(),
        (Some(p), Some(c)) if c == p.command.trim() => p.command.clone(),
        (Some(p), Some(_)) => bail!("a child inherits its parent's run command (`{}`), a fixed contract: change code or configuration on its branch instead", p.command),
        (None, Some(c)) => c.to_string(),
        (None, None) => bail!("a baseline needs its run command: --command '<the one shell command that runs it and prints its results>'"),
    };
    if command.chars().count() > TEXT_MAX || command.contains('\0') {
        bail!("a run command is one line of at most {TEXT_MAX} characters");
    }
    let prediction = r.predict.as_deref().map(str::trim).filter(|p| !p.is_empty()).map(Prediction::parse).transpose()?;
    let parent_id = parent.as_ref().map(|p| p.id.clone());
    // The same request again finds what it made; a different prediction is a different request.
    let mut asked_for = format!("{title}|{}|{}", parent_id.as_deref().unwrap_or("-"), crate::gateway::sha256_hex(command.as_bytes()));
    if let Some(p) = &prediction {
        asked_for.push_str(&format!("|predict:{}", p.text()));
    }
    let key = crate::gateway::sha256_hex(asked_for.as_bytes());
    // The same request again (a resumed turn): the experiment it made.
    if let Some(id) = state.store.read(|c| {
        use rusqlite::OptionalExtension;
        Ok(c.query_row("SELECT id FROM experiments WHERE json_extract(origin, '$.ticket') = ?1 AND json_extract(origin, '$.key') = ?2", [&g.ticket_id, &key], |r| r.get::<_, String>(0)).optional()?)
    })? {
        let e = state.store.get_experiment(&id)?.context("experiment vanished")?;
        let branch = e.origin.as_ref().and_then(|o| o["branch"].as_str()).unwrap_or_default().to_string();
        return Ok((e, false, json!({ "branch": branch })));
    }
    // Checked before the branch is made, and again when the experiment is written.
    state.store.read(|c| crate::engine::agent::scope(state, c, g).map(|_| ()))?;
    let (base, from) = match &parent {
        Some(p) => match origin_of(state, p)? {
            Some(o) => {
                let branch = o["branch"].as_str().unwrap_or_default();
                match rev(&ws, &format!("refs/heads/{branch}")).await {
                    Some(c) if o["ticket"] == g.ticket_id => (c, format!("its parent's branch {branch}")),
                    Some(c) => (c, format!("its parent's branch {branch}, as your workspace has it from the ticket that made it")),
                    None if r.parent.is_none() => bail!(
                        "without --parent, a new experiment goes under the project's first root, {}; it was made by another ticket, and its branch {branch} is not in your workspace. Pass --baseline for a root of your own, or --parent with an experiment this ticket made or one of the project's own",
                        p.id
                    ),
                    None => bail!("experiment {} was made by another ticket, and its branch {branch} is not in your workspace: choose a parent this ticket made, or one of the project's own", p.id),
                }
            }
            None => (
                record.project_base.clone().or(record.base.clone()).context("your workspace has no commit to start from")?,
                "the project's commit your workspace started from (an experiment of the project's own runs the project folder)".to_string(),
            ),
        },
        None => (rev(&ws, "HEAD").await.context("your workspace has no commit yet: commit the baseline's code first")?, "your workspace's current commit".to_string()),
    };
    let mut slug = slugify(&title);
    let stem = slug.clone();
    let mut n = 1;
    while state.store.slug_taken(&project, &slug)? || rev(&ws, &format!("refs/heads/{}", branch_of(&slug))).await.is_some() {
        n += 1;
        slug = format!("{stem}-{n}");
    }
    let branch = branch_of(&slug);
    run_git(git(&ws).args(["branch", "--no-track", &branch, &base])).await.with_context(|| format!("could not make the branch {branch}"))?;
    let ticket = state.store.read(|c| crate::engine::verified_ticket(state, c, &g.ticket_id))?;
    let mut origin = json!({
        "by": "agent", "ticket": g.ticket_id, "root": ticket.root_id, "assignment": g.assignment_id,
        "workspace": g.workspace, "branch": branch, "base": base, "key": key,
    });
    // Signed with the experiment, before any run of it: no later turn can change it.
    if let Some(p) = &prediction {
        origin["prediction"] = p.json();
    }
    let id = crate::store::new_id("exp");
    let signature = crate::integrity::sign(&state.secrets, &payload(&id, &project, &command, &origin))?;
    let kind = if parent.is_some() { "experiment" } else { "baseline" };
    let (config, seed) = parent.as_ref().map(|p| (p.config.clone(), p.seed)).unwrap_or((json!({}), None));
    let ids = EventIds { ticket_id: Some(g.ticket_id.clone()), assignment_id: Some(g.assignment_id.clone()), project_id: Some(project.clone()), experiment_id: Some(id.clone()), ..Default::default() };
    let made = state.store.insert_agent_experiment(&id, &project, parent_id.as_deref(), &slug, &title, kind, r.description.trim(), &command, &config, seed, &origin, &signature, |tx| {
        let (_, t, m) = crate::engine::agent::scope(state, tx, g)?;
        let limit = crate::engine::Limits::of(&m).max_experiments;
        if limit == 0 {
            bail!("its mandate lets its agents make no experiments (it was approved before they could, or with maxExperiments 0); a new objective can allow them");
        }
        if crate::engine::db::experiments_made(tx, &t.root_id)? as u64 >= limit {
            bail!("its mandate's limit of {limit} experiments was reached");
        }
        insert_event(tx, "experiment-created", "agent", &ids, &json!({ "experiment": id, "branch": branch, "parent": parent_id, "commit": base }), None, None)?;
        Ok(())
    });
    let (e, fresh) = match made {
        Ok(made) => made,
        Err(err) => {
            // The branch was made for this experiment only.
            let _ = run_git(git(&ws).args(["branch", "-D", &branch])).await;
            return Err(err);
        }
    };
    state.emit("experiment", &e);
    Ok((e, fresh, json!({ "branch": branch, "commit": base, "from": from })))
}

/// The folder of a ticket's runs' copies and artifacts, readable by its assignments.
pub fn outputs_of(ticket_id: &str) -> PathBuf {
    crate::paths::data_dir().join("engine").join("run-outputs").join(ticket_id)
}

/// Where a run of an agent's experiment works: its copy of the code and its artifacts.
pub struct RunPlaces {
    pub root: PathBuf,
    pub src: PathBuf,
    pub artifacts: PathBuf,
}

pub fn places(ticket_id: &str, run_id: &str) -> RunPlaces {
    let root = outputs_of(ticket_id).join(run_id);
    RunPlaces { src: root.join("src"), artifacts: root.join("artifacts"), root }
}

/// Copies the last commit of the experiment's branch for a run: a clone of the ticket's
/// workspace through git's pack protocol (`--no-local`, so nothing in it is copied as it is),
/// with the sparse checkout workspaces have. Returns the run's `source` record.
pub async fn copy_source(origin: &Value, p: &RunPlaces) -> Result<Value> {
    let ws = PathBuf::from(origin["workspace"].as_str().context("its origin names no workspace")?);
    let branch = origin["branch"].as_str().context("its origin names no branch")?;
    if !ws.join(".git").exists() {
        bail!("its ticket's workspace is gone, and its code with it");
    }
    std::fs::create_dir_all(&p.root)?;
    let partial = p.root.join("src.partial");
    let _ = std::fs::remove_dir_all(&partial);
    let made = async {
        run_git(git(&p.root).args(["clone", "--quiet", "--no-local", "--no-checkout", "--template=", "--no-tags", "--depth", "1", "--single-branch", "--branch", branch]).arg(&ws).arg(&partial))
            .await
            .with_context(|| format!("could not copy the branch {branch}"))?;
        let commit = rev(&partial, "HEAD").await.with_context(|| format!("the branch {branch} has no commit"))?;
        run_git(git(&partial).args(["sparse-checkout", "set", "--no-cone"]).args(crate::workspaces::SPARSE)).await?;
        run_git(git(&partial).args(["checkout", "--quiet", "--detach", &commit])).await?;
        run_git(git(&partial).args(["remote", "remove", "origin"])).await?;
        Ok::<_, anyhow::Error>(commit)
    }
    .await;
    let commit = match made {
        Ok(c) => c,
        Err(e) => {
            let _ = std::fs::remove_dir_all(&partial);
            return Err(e);
        }
    };
    std::fs::rename(&partial, &p.src)?;
    std::fs::create_dir_all(&p.artifacts)?;
    Ok(json!({
        "head": commit, "branch": branch, "dirty": false, "from": "workspace", "ticket": origin["ticket"],
        "note": "the branch's last commit, without the runtime configuration and instruction files a workspace leaves out",
    }))
}

/// A run's sandbox: its copy (read and write, git's own files protected) and its artifacts
/// folder, its private home and temp folder, and no network at all.
pub fn profile(run_id: &str, confined: &Confinement, src: &Path, artifacts: &Path, log: &Path) -> Result<Profile> {
    // Its log is its standard output and error: it writes there, and may read the log's
    // metadata (Python checks its streams), never its contents.
    Ok(confined.complete_offline(Profile::new(run_id, &confined.tmp)?.workspace(src).write(artifacts).stat_file(log)))
}

/// The commit a branch of a ticket's workspace points at, read from its refs (no git
/// process): its loose ref, else `packed-refs`.
pub fn branch_tip(ws: &Path, branch: &str) -> Option<String> {
    let git = ws.join(".git");
    let loose = std::fs::read_to_string(git.join("refs/heads").join(branch)).ok().map(|s| s.trim().to_string());
    if let Some(sha) = loose.filter(|s| s.len() == 40 && s.chars().all(|c| c.is_ascii_hexdigit())) {
        return Some(sha);
    }
    let want = format!("refs/heads/{branch}");
    let packed = std::fs::read_to_string(git.join("packed-refs")).ok()?;
    packed.lines().find_map(|l| {
        let (sha, name) = l.split_once(' ')?;
        (name.trim() == want).then(|| sha.to_string())
    })
}

/// Whether the branch's working tree has changes to tracked files that aren't committed, while
/// it is checked out: a run would not include them.
pub async fn uncommitted(ws: &Path, branch: &str) -> bool {
    let head = run_git(git(ws).args(["symbolic-ref", "--quiet", "HEAD"])).await.unwrap_or_default();
    if head.trim() != format!("refs/heads/{branch}") {
        return false;
    }
    let status = run_git(git(ws).args(["status", "--porcelain=v1", "--untracked-files=no"])).await.unwrap_or_default();
    !status.trim().is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_prediction_is_a_metric_a_comparison_and_a_number() {
        let p = Prediction::parse("val_loss < 0.3").unwrap();
        assert_eq!((p.metric.as_str(), p.op.as_str(), p.value), ("val_loss", "<", 0.3));
        assert_eq!(Prediction::parse("  acc   >=  91.5 ").unwrap().text(), "acc >= 91.5");
        for bad in ["val_loss == 0.3", "val_loss = 0.3", "val_loss < 0.3 or so", "val_loss<0.3", "< 0.3", "val loss < 0.3", "val_loss < abc", "val_loss < NaN", "val_loss < inf", "step > 3", ""] {
            assert!(Prediction::parse(bad).is_err(), "{bad}");
        }
        assert!(p.holds(0.25) && !p.holds(0.3) && !p.holds(0.31));
        assert!(Prediction::parse("acc >= 0.9").unwrap().holds(0.9));
        assert_eq!(Prediction::of(&p.json()), Some(p));
        assert_eq!(Prediction::of(&json!({ "metric": "x", "op": "==", "value": 1 })), None);
    }

    #[test]
    fn slugs_are_short_and_plain() {
        assert_eq!(slugify("LR 3e-5 (cosine)"), "lr-3e-5-cosine");
        assert_eq!(slugify("  !!  "), "experiment");
        assert!(slugify(&"a".repeat(100)).len() <= 40);
        assert_eq!(branch_of("baseline"), "orx/baseline");
    }

    #[test]
    fn the_signature_covers_the_command_and_the_origin() {
        let o = json!({ "ticket": "tk_a", "branch": "orx/x" });
        let base = payload("exp_1", "p1", "python3 run.py", &o);
        assert_ne!(base, payload("exp_1", "p1", "python3 other.py", &o));
        assert_ne!(base, payload("exp_1", "p1", "python3 run.py", &json!({ "ticket": "tk_b", "branch": "orx/x" })));
        assert_ne!(base, payload("exp_2", "p1", "python3 run.py", &o));
    }
}

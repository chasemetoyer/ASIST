//! Per-ticket workspaces (S2.2).
//!
//! A ticket of a project works in its own Git clone of the project, never in the project
//! itself, on a branch `mros/<ticket>`:
//! - **A clone, not a worktree.** A worktree's metadata lives in your repository's own
//!   `.git`, which the sandbox would then have to open to the agent, and its hooks and
//!   configuration would be yours.
//! - **`--no-hardlinks`.** A local clone otherwise hard-links your object files into the
//!   workspace, where an agent could rewrite them.
//! - **From the project's last commit** (uncommitted changes are not included), or, for a
//!   follow-up, from its parent's branch, so it builds on what its parent committed.
//! - **Standing alone:** its remote is removed, and git's templates are not copied.
//!
//! A ticket without a project gets an empty scratch folder.
//!
//! A project's runtime configuration and instruction files (`.claude/`, `AGENTS.md`, ...)
//! stay on the branch but out of the clone's working tree (a sparse checkout), and the
//! sandbox keeps them from being recreated, so they never join the pinned harness
//! unannounced, and git still works normally. The workspace's record lists them, with
//! hashes. (Hidden by the sandbox alone, they broke `git status` and `git add`.)
//!
//! MROS's own git commands in a workspace, which an agent has written in, run with git's
//! system and global configuration, hooks and file-system monitor off (`git`).
//!
//! MROS never commits to your branches and never pushes. When you ask, it fetches a ticket's
//! branch into your project as `mros/<ticket>`, without forcing, and names what on it would
//! configure or run something when you use the project (`flagged`). Merging it is yours.
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Files hashed in full for the record; a larger one is recorded by size.
const HASH_LIMIT: u64 = 10 * 1024 * 1024;
/// At most this many hidden files recorded.
const HIDDEN_LIMIT: usize = 200;
/// What the sparse checkout leaves out of the working tree: the runtime folders and files
/// at the top (`crate::sandbox::HIDDEN_IN_WORKSPACE`) and instruction files anywhere.
pub(crate) const SPARSE: &[&str] = &["/*", "!/.claude/", "!/.codex/", "!/.agents/", "!/.opencode/", "!/.mcp.json", "!/opencode.json", "!/opencode.jsonc", "!AGENTS.md", "!CLAUDE.md", "!AGENTS.local.md", "!CLAUDE.local.md"];

/// What a branch may add that configures or runs something when you open, build or merge
/// the project: runtime configuration and instructions, editor and CI settings, git's own.
const FLAGGED_PREFIXES: &[&str] = &[".vscode/", ".idea/", ".devcontainer/", ".github/", ".husky/", ".gitlab-ci.yml", ".gitattributes", ".gitmodules", ".envrc", ".pre-commit-config.yaml"];

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Workspace {
    /// `clone` of the project, or `scratch`.
    pub kind: String,
    /// What it was cloned from: `project`, or `parent` (the parent ticket's workspace).
    pub source: Option<String>,
    /// The commit it started from (none for a project without commits).
    pub base: Option<String>,
    /// The project's commit its line of work started from: its own base, or for a
    /// follow-up its root ticket's. Its branch is flagged against this, so what an
    /// ancestor added is flagged too.
    #[serde(default)]
    pub project_base: Option<String>,
    pub branch: Option<String>,
    /// The project's runtime configuration and instruction files on its branch, left out
    /// of its working tree.
    pub hidden: Vec<Hidden>,
    /// More than `HIDDEN_LIMIT` of them: the list is cut.
    #[serde(default)]
    pub truncated: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Hidden {
    pub path: String,
    /// Its SHA-256, or `None` for a link or a file over 10 MB.
    pub sha256: Option<String>,
    pub bytes: u64,
}

/// The branch a ticket works on.
pub fn branch(ticket_id: &str) -> String {
    format!("mros/{ticket_id}")
}

/// How a workspace was made, kept beside it (`<workspace>.json`), where the sandbox,
/// which may write only inside the workspace, can't change it.
pub fn record(dest: &Path) -> Option<Workspace> {
    serde_json::from_slice(&std::fs::read(dest.with_extension("json")).ok()?).ok()
}

/// Makes the ticket's workspace at `dest`, or finds the one an earlier attempt made.
/// `parent` is the parent ticket's workspace and id, for a follow-up.
pub async fn prepare(dest: &Path, ticket_id: &str, project: Option<&Path>, parent: Option<(&Path, &str)>) -> Result<Workspace> {
    if dest.exists() {
        if let Some(w) = record(dest) {
            return Ok(w);
        }
    }
    let made = make(dest, ticket_id, project, parent).await?;
    std::fs::write(dest.with_extension("json"), serde_json::to_vec_pretty(&made)?)?;
    Ok(made)
}

async fn make(dest: &Path, ticket_id: &str, project: Option<&Path>, parent: Option<(&Path, &str)>) -> Result<Workspace> {
    let branch = branch(ticket_id);
    if dest.join(".git").exists() {
        // Made before workspaces were recorded: described as it is now.
        let base = rev(dest, "HEAD").await;
        let (hidden, truncated) = match &base {
            Some(b) => hidden_in_tree(dest, b).await?,
            None => (vec![], false),
        };
        return Ok(Workspace { kind: "clone".into(), source: None, project_base: base.clone(), base, branch: Some(branch), hidden, truncated });
    }
    let Some(project) = project.filter(|p| p.join(".git").exists()) else {
        std::fs::create_dir_all(dest)?;
        return Ok(Workspace { kind: "scratch".into(), source: None, base: None, project_base: None, branch: None, hidden: vec![], truncated: false });
    };
    // A follow-up builds on its parent's branch, if its parent worked in a clone.
    let from_parent = parent.filter(|(ws, _)| ws.join(".git").exists());
    let (source, from) = match from_parent {
        Some((ws, _)) => (ws, "parent"),
        None => (project, "project"),
    };
    if let Some(dir) = dest.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let partial = dest.with_extension("partial");
    let _ = std::fs::remove_dir_all(&partial);
    let made = async {
        // Your project is copied locally (without hard links). A parent's workspace, which
        // an agent wrote in, goes through git's pack protocol instead (`--no-local`), so no
        // file of it is copied as it is: a link planted in its objects never becomes a copy.
        let copy = if from_parent.is_some() { "--no-local" } else { "--no-hardlinks" };
        run(git(dest.parent().unwrap_or(Path::new("/"))).args(["clone", "--quiet", copy, "--no-checkout", "--template=", "--no-tags"]).arg(source).arg(&partial)).await.context("could not clone the project")?;
        let wanted = match from_parent {
            Some((_, parent_id)) => format!("refs/remotes/origin/mros/{parent_id}"),
            None => "HEAD".to_string(),
        };
        let base = rev(&partial, &wanted).await;
        run(git(&partial).args(["sparse-checkout", "set", "--no-cone"]).args(SPARSE)).await.context("could not set the sparse checkout")?;
        let hidden = match &base {
            Some(commit) => {
                let hidden = hidden_in_tree(&partial, commit).await?;
                run(git(&partial).args(["checkout", "--quiet", "-b", &branch, commit])).await?;
                hidden
            }
            None if from_parent.is_some() => bail!("the parent ticket's branch has no commit to build on"),
            None => {
                run(git(&partial).args(["checkout", "--quiet", "--orphan", &branch])).await?;
                (vec![], false)
            }
        };
        // A clone keeps the experiment branches (`orx/<slug>`, S3.4) it was cloned with, so an
        // experiment of its own can build on one of them: a follow-up its ancestors', and (R3.7)
        // a ticket of a project MROS made for R3 the branches its plan fetched into it.
        {
            let refs = run(git(&partial).args(["for-each-ref", "--format=%(refname)", "refs/remotes/origin/orx/"])).await.unwrap_or_default();
            for name in refs.lines().filter_map(|r| r.strip_prefix("refs/remotes/origin/")) {
                run(git(&partial).args(["update-ref", &format!("refs/heads/{name}"), &format!("refs/remotes/origin/{name}")])).await?;
            }
        }
        run(git(&partial).args(["remote", "remove", "origin"])).await?;
        Ok::<_, anyhow::Error>((base, hidden))
    }
    .await;
    let (base, (hidden, truncated)) = match made {
        Ok(made) => made,
        Err(e) => {
            let _ = std::fs::remove_dir_all(&partial);
            return Err(e);
        }
    };
    std::fs::rename(&partial, dest)?;
    // A follow-up's line of work starts where its root's did.
    let project_base = match from_parent {
        Some((ws, _)) => record(ws).and_then(|r| r.project_base),
        None => base.clone(),
    };
    Ok(Workspace { kind: "clone".into(), source: Some(from.into()), base, project_base, branch: Some(branch), hidden, truncated })
}

/// The project's runtime configuration and instruction files in `commit`'s tree: the
/// runtime folders and files at its top, and instruction files in any folder.
async fn hidden_in_tree(repo: &Path, commit: &str) -> Result<(Vec<Hidden>, bool)> {
    let listing = run(git(repo).args(["ls-tree", "-r", "-l", "-z", commit])).await?;
    let mut out = vec![];
    let mut truncated = false;
    for entry in listing.split('\0').filter(|e| !e.is_empty()) {
        // "<mode> <type> <object> <size>\t<path>"
        let Some((meta, path)) = entry.split_once('\t') else { continue };
        let fields: Vec<&str> = meta.split_whitespace().collect();
        let (mode, object, size) = (fields.first().copied().unwrap_or_default(), fields.get(2).copied().unwrap_or_default(), fields.get(3).and_then(|s| s.parse::<u64>().ok()).unwrap_or(0));
        if !is_hidden(path) {
            continue;
        }
        if out.len() >= HIDDEN_LIMIT {
            truncated = true;
            break;
        }
        let sha256 = if mode != "120000" && size <= HASH_LIMIT {
            let blob = git(repo).args(["cat-file", "blob", object]).output().await.ok().filter(|o| o.status.success());
            blob.map(|o| crate::gateway::sha256_hex(&o.stdout))
        } else {
            None
        };
        out.push(Hidden { path: path.to_string(), sha256, bytes: size });
    }
    out.sort_by(|a, b| a.path.cmp(&b.path));
    Ok((out, truncated))
}

/// Whether a path is one the runtime never sees: a runtime folder or file at the top of
/// the workspace, or an instruction file anywhere.
/// Compared in any case, as macOS's usual case-insensitive volumes resolve names.
fn is_hidden(path: &str) -> bool {
    let path = path.to_ascii_lowercase();
    let name = path.rsplit('/').next().unwrap_or(&path);
    crate::sandbox::is_instruction_file(name) || crate::sandbox::HIDDEN_IN_WORKSPACE.iter().any(|h| path == h.trim_end_matches('/') || (h.ends_with('/') && path.starts_with(h)))
}

/// What the ticket's branch changes, since `base`, that would configure or run something
/// when you use the project.
pub async fn flagged(ws: &Path, base: Option<&str>, ticket_id: &str) -> Result<Vec<String>> {
    let branch = branch(ticket_id);
    let mut cmd = git(ws);
    match base {
        Some(base) => cmd.args(["diff", "--name-only", "--no-ext-diff", "--no-textconv", "-z", base, &branch]),
        None => cmd.args(["ls-tree", "-r", "--name-only", "-z", &branch]),
    };
    let names = run(&mut cmd).await?;
    Ok(names.split('\0').filter(|n| !n.is_empty() && is_flagged(n)).map(String::from).collect())
}

fn is_flagged(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    is_hidden(path) || FLAGGED_PREFIXES.iter().any(|p| lower == p.trim_end_matches('/') || (p.ends_with('/') && lower.starts_with(p)))
}

/// Fetches the ticket's branch into your project as `mros/<ticket>`. It never forces: a
/// branch of that name you changed is left alone. Returns the commit fetched.
pub async fn fetch_into_project(project: &Path, ws: &Path, ticket_id: &str) -> Result<String> {
    if !project.join(".git").exists() {
        bail!("{} is not a Git repository", project.display());
    }
    let branch = branch(ticket_id);
    let refspec = format!("refs/heads/{branch}:refs/heads/{branch}");
    run(git(project).args(["fetch", "--quiet", "--no-tags", "--no-recurse-submodules", "--no-write-fetch-head"]).arg(ws).arg(&refspec)).await.context("the branch could not be fetched into your project (a branch of that name may have changed there)")?;
    rev(project, &format!("refs/heads/{branch}")).await.context("the fetched branch is missing")
}

/// A git command in `dir` with git's system and global configuration, hooks, file-system
/// monitor and outside transports off, so nothing an agent wrote in a workspace runs.
/// A content diff must also pass `--no-ext-diff --no-textconv` (git can't switch off an
/// external diff by configuration).
/// R2.10: whether a project's repository has a commit to build on, asked as `git` is asked
/// elsewhere here: no hooks, no configuration of yours, nothing but this question.
pub fn has_commit(dir: &Path) -> bool {
    let mut c = std::process::Command::new("git");
    c.arg("-C").arg(dir).args(["-c", "core.hooksPath=/dev/null", "-c", "core.fsmonitor=false", "rev-parse", "--verify", "--quiet", "HEAD^{commit}"]);
    c.env_clear().env("PATH", "/usr/bin:/bin:/usr/sbin:/sbin").env("GIT_CONFIG_NOSYSTEM", "1").env("GIT_CONFIG_GLOBAL", "/dev/null").env("GIT_TERMINAL_PROMPT", "0").env("GIT_OPTIONAL_LOCKS", "0");
    for k in ["HOME", "TMPDIR", "LANG"] {
        if let Some(v) = std::env::var_os(k) {
            c.env(k, v);
        }
    }
    c.stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).status().is_ok_and(|s| s.success())
}

pub fn git(dir: &Path) -> tokio::process::Command {
    let mut c = tokio::process::Command::new("git");
    c.arg("-C").arg(dir).args(["-c", "core.hooksPath=/dev/null", "-c", "core.fsmonitor=false", "-c", "core.sshCommand=false", "-c", "credential.helper="]);
    c.env_clear().env("PATH", "/usr/bin:/bin:/usr/sbin:/sbin").env("GIT_CONFIG_NOSYSTEM", "1").env("GIT_CONFIG_GLOBAL", "/dev/null").env("GIT_TERMINAL_PROMPT", "0").env("GIT_ALLOW_PROTOCOL", "file").env("GIT_OPTIONAL_LOCKS", "0");
    for k in ["HOME", "TMPDIR", "LANG"] {
        if let Some(v) = std::env::var_os(k) {
            c.env(k, v);
        }
    }
    c.stdin(std::process::Stdio::null());
    c
}

pub(crate) async fn run(cmd: &mut tokio::process::Command) -> Result<String> {
    let out = cmd.output().await.context("could not run git")?;
    if !out.status.success() {
        let err: String = String::from_utf8_lossy(&out.stderr).trim().chars().take(300).collect();
        bail!("git failed: {err}");
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// R3.7: `git`, blocking, as `git` runs it: for a plan's step, inside its transaction.
pub(crate) fn git_blocking(dir: &Path) -> std::process::Command {
    let mut c = std::process::Command::new("git");
    c.arg("-C").arg(dir).args(["-c", "core.hooksPath=/dev/null", "-c", "core.fsmonitor=false", "-c", "core.sshCommand=false", "-c", "credential.helper="]);
    c.env_clear().env("PATH", "/usr/bin:/bin:/usr/sbin:/sbin").env("GIT_CONFIG_NOSYSTEM", "1").env("GIT_CONFIG_GLOBAL", "/dev/null").env("GIT_TERMINAL_PROMPT", "0").env("GIT_ALLOW_PROTOCOL", "file").env("GIT_OPTIONAL_LOCKS", "0");
    for k in ["HOME", "TMPDIR", "LANG"] {
        if let Some(v) = std::env::var_os(k) {
            c.env(k, v);
        }
    }
    c.stdin(std::process::Stdio::null());
    c
}

/// R3.7: a commit's name, blocking.
pub(crate) fn rev_blocking(dir: &Path, name: &str) -> Option<String> {
    let out = git_blocking(dir).args(["rev-parse", "--verify", "--quiet", &format!("{name}^{{commit}}")]).output().ok()?;
    let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
    (out.status.success() && (s.len() == 40 || s.len() == 64)).then_some(s)
}

pub(crate) async fn rev(dir: &Path, name: &str) -> Option<String> {
    let out = run(git(dir).args(["rev-parse", "--verify", "--quiet", &format!("{name}^{{commit}}")])).await.ok()?;
    Some(out.trim().to_string()).filter(|s| s.len() == 40 || s.len() == 64)
}

/// The workspace folder of a ticket.
pub fn path_of(engine_dir: &Path, ticket_id: &str) -> PathBuf {
    engine_dir.join("workspaces").join(ticket_id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::MetadataExt;

    fn sh(dir: &Path, script: &str) {
        let ok = std::process::Command::new("/bin/sh")
            .args(["-c", script])
            .current_dir(dir)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_AUTHOR_NAME", "t")
            .env("GIT_AUTHOR_EMAIL", "t@t")
            .env("GIT_COMMITTER_NAME", "t")
            .env("GIT_COMMITTER_EMAIL", "t@t")
            .status()
            .unwrap()
            .success();
        assert!(ok, "{script}");
    }

    fn project(dir: &Path) -> PathBuf {
        let p = dir.join("project");
        std::fs::create_dir_all(&p).unwrap();
        sh(&p, "git init -q -b main && echo data > data.csv && mkdir -p .claude docs && echo '{}' > .claude/settings.json && echo committed > AGENTS.md && echo nested > docs/CLAUDE.md && git add -A && git commit -qm first");
        p
    }

    fn out(dir: &Path, args: &[&str]) -> String {
        String::from_utf8_lossy(&std::process::Command::new("git").arg("-C").arg(dir).args(args).output().unwrap().stdout).trim().to_string()
    }

    #[tokio::test]
    async fn a_ticket_works_in_its_own_clone_on_its_own_branch() {
        let tmp = tempfile::tempdir().unwrap();
        let p = project(tmp.path());
        let ws = tmp.path().join("ws/tk_a");
        let w = prepare(&ws, "tk_a", Some(&p), None).await.unwrap();
        assert_eq!((w.kind.as_str(), w.source.as_deref(), w.branch.as_deref()), ("clone", Some("project"), Some("mros/tk_a")));
        assert_eq!(w.base.as_deref(), Some(out(&p, &["rev-parse", "HEAD"]).as_str()));
        assert_eq!(out(&ws, &["rev-parse", "--abbrev-ref", "HEAD"]), "mros/tk_a");
        assert_eq!(std::fs::read_to_string(ws.join("data.csv")).unwrap(), "data\n");
        assert!(out(&ws, &["remote"]).is_empty(), "it stands alone");
        assert!(!ws.join(".git/hooks").exists(), "no templates");
        // No object file is shared with your repository.
        let inode = |root: &Path| -> std::collections::HashSet<u64> {
            walk(&root.join(".git/objects")).into_iter().map(|f| std::fs::metadata(f).unwrap().ino()).collect()
        };
        assert!(inode(&p).is_disjoint(&inode(&ws)), "objects are hard-linked");
        // Your project is unchanged: same branch, no new ref.
        assert_eq!(out(&p, &["rev-parse", "--abbrev-ref", "HEAD"]), "main");
        assert!(!out(&p, &["branch", "--list"]).contains("mros/"));
        // The committed runtime files are listed with their hashes, stay on the branch, and
        // are left out of the working tree, which git sees as clean.
        let hidden: Vec<&str> = w.hidden.iter().map(|h| h.path.as_str()).collect();
        assert_eq!(hidden, [".claude/settings.json", "AGENTS.md", "docs/CLAUDE.md"], "{:?}", w.hidden);
        assert_eq!(w.hidden[1].sha256.as_deref(), Some(crate::gateway::sha256_hex(b"committed\n").as_str()));
        for rel in [".claude", "AGENTS.md", "docs/CLAUDE.md"] {
            assert!(!ws.join(rel).exists(), "{rel} is in the working tree");
        }
        assert!(out(&ws, &["ls-tree", "-r", "--name-only", "HEAD"]).contains("AGENTS.md"));
        assert!(out(&ws, &["status", "--porcelain"]).is_empty());
        // A later attempt finds the same workspace.
        std::fs::write(ws.join("work.txt"), "in progress").unwrap();
        let again = prepare(&ws, "tk_a", Some(&p), None).await.unwrap();
        assert_eq!((again.kind.as_str(), again.source.as_deref(), again.base.as_deref()), ("clone", Some("project"), w.base.as_deref()), "its record, kept beside it");
        assert!(ws.join("work.txt").exists());
    }

    fn walk(dir: &Path) -> Vec<PathBuf> {
        let mut files = vec![];
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                files.extend(walk(&p));
            } else {
                files.push(p);
            }
        }
        files
    }

    #[tokio::test]
    async fn a_follow_up_builds_on_its_parents_branch_and_others_get_a_scratch_folder() {
        let tmp = tempfile::tempdir().unwrap();
        let p = project(tmp.path());
        let parent = tmp.path().join("ws/tk_p");
        prepare(&parent, "tk_p", Some(&p), None).await.unwrap();
        sh(&parent, "echo result > result.txt && git add result.txt && git commit -qm 'the parent ticket'");
        let child = tmp.path().join("ws/tk_c");
        let w = prepare(&child, "tk_c", Some(&p), Some((&parent, "tk_p"))).await.unwrap();
        assert_eq!((w.source.as_deref(), w.base.as_deref()), (Some("parent"), Some(out(&parent, &["rev-parse", "HEAD"]).as_str())));
        assert_eq!(std::fs::read_to_string(child.join("result.txt")).unwrap(), "result\n");
        // A project without commits gives an empty branch; no project, a scratch folder.
        let empty = tmp.path().join("empty");
        std::fs::create_dir_all(&empty).unwrap();
        sh(&empty, "git init -q");
        let e = prepare(&tmp.path().join("ws/tk_e"), "tk_e", Some(&empty), None).await.unwrap();
        assert_eq!((e.kind.as_str(), e.base.as_deref()), ("clone", None));
        let s = prepare(&tmp.path().join("ws/tk_s"), "tk_s", None, None).await.unwrap();
        assert_eq!((s.kind.as_str(), s.branch.as_deref()), ("scratch", None));
        // A parent whose branch has no commit is an error, not a silent fresh start.
        let bare_parent = tmp.path().join("ws/tk_bp");
        prepare(&bare_parent, "tk_bp", Some(&empty), None).await.unwrap();
        assert!(prepare(&tmp.path().join("ws/tk_x"), "tk_x", Some(&empty), Some((&bare_parent, "tk_bp"))).await.is_err());
        assert!(!tmp.path().join("ws/tk_x").exists() && !tmp.path().join("ws/tk_x.partial").exists(), "nothing half-made is left");
    }

    #[tokio::test]
    async fn fetching_a_branch_into_your_project_never_forces_and_flags_what_would_run() {
        let tmp = tempfile::tempdir().unwrap();
        let p = project(tmp.path());
        let ws = tmp.path().join("ws/tk_f");
        let w = prepare(&ws, "tk_f", Some(&p), None).await.unwrap();
        sh(&ws, "echo analysis > analysis.py && mkdir -p .vscode .github/workflows && echo '{}' > .vscode/tasks.json && echo on: push > .github/workflows/ci.yml && echo x > sub.CLAUDE.md && mkdir -p deep && echo y > deep/AGENTS.md && git add -A --sparse && git commit -qm work");
        let flags = flagged(&ws, w.base.as_deref(), "tk_f").await.unwrap();
        assert_eq!(flags, [".github/workflows/ci.yml", ".vscode/tasks.json", "deep/AGENTS.md"], "an analysis script is not flagged");
        let commit = fetch_into_project(&p, &ws, "tk_f").await.unwrap();
        assert_eq!(commit, out(&ws, &["rev-parse", "HEAD"]));
        assert_eq!(out(&p, &["rev-parse", "refs/heads/mros/tk_f"]), commit);
        assert_eq!(out(&p, &["rev-parse", "--abbrev-ref", "HEAD"]), "main", "your checked-out branch is untouched");
        assert!(!p.join("analysis.py").exists(), "nothing is merged");
        // A branch of that name you changed is left alone.
        sh(&p, "git checkout -q mros/tk_f && echo mine > mine.txt && git add mine.txt && git commit -qm mine && git checkout -q main");
        sh(&ws, "echo more > more.txt && git add more.txt && git commit -qm more");
        assert!(fetch_into_project(&p, &ws, "tk_f").await.is_err());
        assert!(out(&p, &["log", "-1", "--format=%s", "mros/tk_f"]).contains("mine"));
    }

    #[tokio::test]
    async fn names_are_matched_in_any_case() {
        let tmp = tempfile::tempdir().unwrap();
        let p = tmp.path().join("project");
        std::fs::create_dir_all(&p).unwrap();
        sh(&p, "git init -q -b main && echo lower > agents.md && mkdir -p .Claude && echo '{}' > .Claude/settings.json && echo d > data.csv && git add -A && git commit -qm first");
        let ws = tmp.path().join("ws/tk_case");
        let w = prepare(&ws, "tk_case", Some(&p), None).await.unwrap();
        let hidden: Vec<&str> = w.hidden.iter().map(|h| h.path.as_str()).collect();
        assert_eq!(hidden, [".Claude/settings.json", "agents.md"], "listed in any case");
        let case_insensitive = std::fs::metadata(ws.join("DATA.CSV")).is_ok();
        if case_insensitive {
            // What a runtime opening AGENTS.md or .claude/ would read is not there.
            assert!(!ws.join("AGENTS.md").exists() && !ws.join(".claude").exists(), "left out of the working tree in any case");
        }
        assert!(is_flagged(".VSCode/tasks.json") && is_flagged("docs/Claude.md") && !is_flagged("analysis.py"));
    }

    #[tokio::test]
    async fn a_follow_ups_fetch_flags_what_its_parent_added_too() {
        let tmp = tempfile::tempdir().unwrap();
        let p = project(tmp.path());
        let parent = tmp.path().join("ws/tk_pa");
        prepare(&parent, "tk_pa", Some(&p), None).await.unwrap();
        sh(&parent, "mkdir -p .vscode && echo '{}' > .vscode/tasks.json && git add -A && git commit -qm 'the parent adds editor tasks'");
        let child = tmp.path().join("ws/tk_ch");
        let w = prepare(&child, "tk_ch", Some(&p), Some((&parent, "tk_pa"))).await.unwrap();
        assert_eq!(w.project_base.as_deref(), Some(out(&p, &["rev-parse", "HEAD"]).as_str()), "the root's project commit");
        sh(&child, "echo 'print(2)' > step2.py && git add -A && git commit -qm 'the child adds a script'");
        assert_eq!(flagged(&child, w.project_base.as_deref(), "tk_ch").await.unwrap(), [".vscode/tasks.json"]);
    }

    #[tokio::test]
    async fn a_link_planted_in_a_parents_objects_is_never_copied() {
        let tmp = tempfile::tempdir().unwrap();
        let p = project(tmp.path());
        let canary = tmp.path().join("secret.txt");
        std::fs::write(&canary, "CANARY-SECRET-CONTENT").unwrap();
        let parent = tmp.path().join("ws/tk_lp");
        prepare(&parent, "tk_lp", Some(&p), None).await.unwrap();
        sh(&parent, "echo r > r.txt && git add r.txt && git commit -qm result");
        // As if the parent's agent had planted a link among its objects.
        std::fs::create_dir_all(parent.join(".git/objects/ab")).unwrap();
        std::os::unix::fs::symlink(&canary, parent.join(".git/objects/ab/cdef0123456789abcdef0123456789abcdef01")).unwrap();
        let child = tmp.path().join("ws/tk_lc");
        let _ = prepare(&child, "tk_lc", Some(&p), Some((&parent, "tk_lp"))).await;
        let leaked = walk_all(&child).into_iter().any(|f| std::fs::read(&f).is_ok_and(|b| b.windows(13).any(|w| w == b"CANARY-SECRET")));
        assert!(!leaked, "the planted link's target was copied into the child");
    }

    fn walk_all(dir: &Path) -> Vec<PathBuf> {
        let mut files = vec![];
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let p = e.path();
            let Ok(m) = std::fs::symlink_metadata(&p) else { continue };
            if m.is_dir() {
                files.extend(walk_all(&p));
            } else if m.is_file() {
                files.push(p);
            }
        }
        files
    }

    #[tokio::test]
    async fn mros_git_runs_nothing_planted_in_a_workspace() {
        let tmp = tempfile::tempdir().unwrap();
        let p = project(tmp.path());
        let ws = tmp.path().join("ws/tk_h");
        prepare(&ws, "tk_h", Some(&p), None).await.unwrap();
        // As if an agent had got past the sandbox: a file-system monitor, an external diff
        // and a hook, each running a script that leaves a marker.
        let marker = tmp.path().join("ran");
        let script = tmp.path().join("planted.sh");
        std::fs::write(&script, format!("#!/bin/sh\ntouch '{}'\n", marker.display())).unwrap();
        sh(tmp.path(), &format!("chmod +x '{}'", script.display()));
        let s = script.display();
        sh(&ws, &format!("git config core.fsmonitor '{s}' && git config diff.external '{s}' && mkdir -p .git/hooks && cp '{s}' .git/hooks/pre-commit && echo changed >> data.csv"));
        // The control: plain git runs each of them.
        for plain in ["git status --porcelain >/dev/null", "git diff HEAD >/dev/null", "git add -A && git commit -qm control"] {
            let _ = std::fs::remove_file(&marker);
            let _ = std::process::Command::new("/bin/sh").args(["-c", plain]).current_dir(&ws).env("GIT_CONFIG_GLOBAL", "/dev/null").env("GIT_AUTHOR_NAME", "t").env("GIT_AUTHOR_EMAIL", "t@t").env("GIT_COMMITTER_NAME", "t").env("GIT_COMMITTER_EMAIL", "t@t").status();
            assert!(marker.exists(), "the planted command did not run under plain git: {plain}");
        }
        let _ = std::fs::remove_file(&marker);
        // MROS's git runs none of them.
        sh(&ws, "echo again >> data.csv");
        run(git(&ws).args(["status", "--porcelain"])).await.unwrap();
        run(git(&ws).args(["diff", "--no-ext-diff", "--no-textconv", "HEAD"])).await.unwrap();
        run(git(&ws).args(["add", "-A"])).await.unwrap();
        run(git(&ws).args(["-c", "user.name=t", "-c", "user.email=t@t", "commit", "-qm", "hardened"])).await.unwrap();
        flagged(&ws, None, "tk_h").await.unwrap();
        fetch_into_project(&p, &ws, "tk_h").await.unwrap();
        assert!(!marker.exists(), "MROS's git ran a command planted in the workspace");
    }
}

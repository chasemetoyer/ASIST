//! R1.0b: what each assignment started from, recorded so its turn can be replayed (R1's
//! evaluation, `crate::evaluation`).
//!
//! **At each assignment's start**, before its runtime runs (`take`):
//! - **Its workspace:** every file, link and folder of its working tree (empty folders too),
//!   raw. No attribute, filter or line-ending conversion ever applies: MROS hashes each file
//!   itself (`hash-object --no-filters`) and builds the tree from its own list, never with
//!   `git add`. For a clone, also its git state: its refs with their history, and the files of
//!   its `.git` folder but its objects (index, HEAD, config, sparse checkout).
//! - **What its ticket's runs left** (their copies and artifacts). A copy's own `.git` is left
//!   out, and recorded as left out.
//! - **Its runtime's session store** (OpenCode's), which a later turn continues.
//! - **Its input**, byte for byte, and **the rows it could see:** its project, the project's
//!   experiments (their descriptions) and their runs (status, metrics), with each run's log as
//!   the agent would see it (redacted), cut to its last 16 MB.
//! - **The ids of what doesn't change:** its ticket, mandate, harness version and runtime.
//!
//! **Where:** MROS's own bare repository (`<data>/engine/snapshots/repo.git`), under refs that
//! are created once (`refs/snapshots/<assignment>/…`), and the write-once store
//! `<data>/snapshot-blobs`, named by SHA-256. A signed row records each (`turn_snapshots`).
//!
//! **Never in the assignment's way:** the capture is bounded in time and size, and leaves the
//! workspace as it found it (its index and files untouched). What it can't record becomes a
//! reason the turn can't be replayed, never a failed assignment.
//!
//! **Replay** (`materialize`) gives back the same tree, index, refs, history and sparse
//! checkout. A turn that continues an earlier session replays from its ticket's session store,
//! rewritten for the container's folders (`opencode_store`; OpenCode's only). A store that
//! wasn't recorded, can't be read as OpenCode's, or doesn't hold the session the turn continued
//! makes the turn non-replayable.
use crate::engine::db::{Assignment, Ticket};
use crate::harness_registry::Blobs;
use crate::server::Shared;
use crate::workspaces::{git, run};
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, Instant};
use tokio::io::AsyncWriteExt;

/// What a capture takes at most.
#[derive(Debug, Clone, Copy)]
pub struct Limits {
    /// A tree's files (the workspace, the runs' outputs, the session store): bytes and entries.
    pub tree_bytes: u64,
    pub tree_entries: usize,
    /// A run's log kept (its end), and all the logs together.
    pub log_bytes: u64,
    pub logs_bytes: u64,
    /// The most recent runs kept.
    pub runs: usize,
    /// The whole capture.
    pub seconds: u64,
}

/// The snapshot's format.
pub const VERSION: u64 = 2;

const LIMITS: Limits = Limits { tree_bytes: 256 << 20, tree_entries: 50_000, log_bytes: 16 << 20, logs_bytes: 64 << 20, runs: 200, seconds: 60 };

/// `LIMITS`, or in debug builds a smaller tree limit (`MROS_TEST_SNAPSHOT_MAX_BYTES`), so tests
/// reach it.
fn limits() -> Limits {
    let mut l = LIMITS;
    if cfg!(debug_assertions) {
        if let Some(b) = std::env::var("MROS_TEST_SNAPSHOT_MAX_BYTES").ok().and_then(|v| v.parse().ok()) {
            l.tree_bytes = b;
        }
    }
    l
}

pub fn repo_dir() -> PathBuf {
    crate::engine::engine_dir().join("snapshots").join("repo.git")
}

fn cache_path(ticket_id: &str) -> PathBuf {
    crate::engine::engine_dir().join("snapshots").join("cache").join(format!("{ticket_id}.json"))
}

/// Inputs, rows and logs, named by their SHA-256 and written once.
pub fn blobs() -> Blobs {
    Blobs(crate::paths::data_dir().join("snapshot-blobs"))
}

/// git on the snapshot repository, hardened as for workspaces (`workspaces::git`), and
/// stopped if the capture is.
fn sgit(repo: &Path) -> tokio::process::Command {
    let mut c = git(repo);
    for (k, v) in [("GIT_AUTHOR_NAME", "MROS"), ("GIT_AUTHOR_EMAIL", "snapshots@mros.invalid"), ("GIT_COMMITTER_NAME", "MROS"), ("GIT_COMMITTER_EMAIL", "snapshots@mros.invalid")] {
        c.env(k, v);
    }
    c.kill_on_drop(true);
    c
}

/// Runs `cmd` with `input` on its standard input: its standard output.
async fn piped(cmd: &mut tokio::process::Command, input: &[u8]) -> Result<Vec<u8>> {
    cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).kill_on_drop(true);
    let mut child = cmd.spawn().context("could not run git")?;
    let mut stdin = child.stdin.take().context("git's input")?;
    let input = input.to_vec();
    let writer = tokio::spawn(async move {
        let written = stdin.write_all(&input).await;
        drop(stdin);
        written
    });
    let out = child.wait_with_output().await?;
    let written = writer.await?;
    if !out.status.success() {
        let err: String = String::from_utf8_lossy(&out.stderr).trim().chars().take(300).collect();
        bail!("git failed: {err}");
    }
    written.context("writing to git")?;
    Ok(out.stdout)
}

/// Makes the snapshot repository on first use, its configuration set explicitly: no
/// line-ending change, file modes and links as they are, names as they are, no automatic
/// garbage collection.
async fn ensure_repo(repo: &Path) -> Result<()> {
    if repo.join("HEAD").is_file() {
        return Ok(());
    }
    let parent = repo.parent().context("the snapshot repository's folder")?;
    std::fs::create_dir_all(parent)?;
    let tmp = parent.join(format!(".repo-{}", uuid::Uuid::new_v4().simple()));
    run(git(parent).args(["init", "--quiet", "--bare", "--template="]).arg(&tmp)).await?;
    for (k, v) in [
        ("core.autocrlf", "false"),
        ("core.safecrlf", "false"),
        ("core.fileMode", "true"),
        ("core.symlinks", "true"),
        ("core.precomposeUnicode", "false"),
        ("core.logAllRefUpdates", "false"),
        ("gc.auto", "0"),
        ("gc.pruneExpire", "never"),
    ] {
        run(git(&tmp).args(["config", k, v])).await?;
    }
    match std::fs::rename(&tmp, repo) {
        Ok(()) => Ok(()),
        // Another assignment made it first.
        Err(_) if repo.join("HEAD").is_file() => {
            let _ = std::fs::remove_dir_all(&tmp);
            Ok(())
        }
        Err(e) => Err(e).context("making the snapshot repository"),
    }
}

// ---------- capturing a tree

/// A tree captured into the snapshot repository.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Captured {
    pub tree: String,
    pub files: usize,
    pub links: usize,
    pub bytes: u64,
    /// Folders with nothing kept in them: a git tree can't hold one, so they are listed.
    pub empty_folders: Vec<String>,
    /// What was left out, and why.
    pub left_out: Vec<LeftOut>,
    /// Folders holding a repository's own `.git` (left out).
    pub repositories: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct LeftOut {
    pub path: String,
    pub why: String,
}

/// A file's metadata, to know it unchanged since the last capture: its change time can't be
/// set by its owner, so a rewrite that keeps size and modification time still shows.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
struct Stat {
    len: u64,
    mtime: i64,
    mtime_ns: i64,
    ctime: i64,
    ctime_ns: i64,
    ino: u64,
    exec: bool,
}

impl Stat {
    fn of(m: &std::fs::Metadata) -> Stat {
        Stat { len: m.len(), mtime: m.mtime(), mtime_ns: m.mtime_nsec(), ctime: m.ctime(), ctime_ns: m.ctime_nsec(), ino: m.ino(), exec: m.permissions().mode() & 0o111 != 0 }
    }
}

#[derive(Default)]
struct Walked {
    files: Vec<(String, PathBuf, Stat)>,
    links: Vec<(String, Vec<u8>)>,
    empty: Vec<String>,
    left_out: Vec<LeftOut>,
    repositories: Vec<String>,
    bytes: u64,
}

/// `bytes` for a person: megabytes, or bytes under one.
pub(crate) fn size(bytes: u64) -> String {
    if bytes >= 1 << 20 { format!("{} MB", bytes >> 20) } else { format!("{bytes} bytes") }
}

/// Every file, link and folder under `root`, without following links, `skip` left out at
/// the top. `Ok(Err(why))` when a limit is reached.
fn walk(root: &Path, skip: &[&str], limits: &Limits) -> Result<std::result::Result<Walked, String>> {
    let mut w = Walked::default();
    let mut entries = 0usize;
    let mut stack = vec![(root.to_path_buf(), String::new())];
    while let Some((dir, rel)) = stack.pop() {
        let mut kept = 0usize;
        for e in std::fs::read_dir(&dir).with_context(|| format!("reading {}", dir.display()))? {
            let e = e?;
            let raw = e.file_name();
            let Some(name) = raw.to_str() else {
                w.left_out.push(LeftOut { path: format!("{rel}/{}", raw.to_string_lossy()), why: "its name is not UTF-8".into() });
                continue;
            };
            if rel.is_empty() && skip.contains(&name) {
                continue;
            }
            let path_rel = if rel.is_empty() { name.to_string() } else { format!("{rel}/{name}") };
            entries += 1;
            if entries > limits.tree_entries {
                return Ok(Err(format!("it holds more than {} files and folders", limits.tree_entries)));
            }
            let m = std::fs::symlink_metadata(e.path())?;
            let kind = m.file_type();
            if name.eq_ignore_ascii_case(".git") {
                w.repositories.push(if rel.is_empty() { ".".into() } else { rel.clone() });
                w.left_out.push(LeftOut { path: path_rel, why: "a repository's own .git".into() });
                continue;
            }
            if kind.is_symlink() {
                w.links.push((path_rel, std::fs::read_link(e.path())?.as_os_str().as_bytes().to_vec()));
            } else if kind.is_dir() {
                stack.push((e.path(), path_rel));
            } else if kind.is_file() {
                w.bytes += m.len();
                if w.bytes > limits.tree_bytes {
                    return Ok(Err(format!("its files are larger than {}", size(limits.tree_bytes))));
                }
                w.files.push((path_rel, e.path(), Stat::of(&m)));
            } else {
                w.left_out.push(LeftOut { path: path_rel, why: "a special file (a socket, a pipe or a device)".into() });
                continue;
            }
            kept += 1;
        }
        if kept == 0 && !rel.is_empty() {
            w.empty.push(rel);
        }
    }
    w.empty.sort();
    Ok(Ok(w))
}

/// Writes `bytes` as a blob: its id.
async fn hash_bytes(repo: &Path, bytes: &[u8]) -> Result<String> {
    let out = piped(sgit(repo).args(["hash-object", "-w", "--no-filters", "--stdin"]), bytes).await?;
    Ok(String::from_utf8(out)?.trim().to_string())
}

/// Writes each file as a blob, raw: their ids, in order. One process for all, except a path
/// with a newline, which goes alone.
async fn hash_files(repo: &Path, paths: &[&Path]) -> Result<Vec<String>> {
    let batch: Vec<&Path> = paths.iter().copied().filter(|p| !p.as_os_str().as_bytes().contains(&b'\n')).collect();
    let mut input = Vec::new();
    for p in &batch {
        input.extend_from_slice(p.as_os_str().as_bytes());
        input.push(b'\n');
    }
    let mut ids: BTreeMap<&Path, String> = BTreeMap::new();
    if !batch.is_empty() {
        let out = String::from_utf8(piped(sgit(repo).args(["hash-object", "-w", "--no-filters", "--stdin-paths"]), &input).await?)?;
        let got: Vec<&str> = out.lines().collect();
        if got.len() != batch.len() {
            bail!("git hashed {} of {} files", got.len(), batch.len());
        }
        for (p, id) in batch.iter().zip(got) {
            ids.insert(p, id.to_string());
        }
    }
    let mut out = Vec::with_capacity(paths.len());
    for p in paths {
        match ids.get(p) {
            Some(id) => out.push(id.clone()),
            None => out.push(hash_bytes(repo, &std::fs::read(p)?).await?),
        }
    }
    Ok(out)
}

/// A tree from `(path, mode, id)` entries, built in a private index: two processes, whatever
/// its size.
async fn build_tree(repo: &Path, entries: &[(String, &str, String)]) -> Result<String> {
    let index = repo.join(format!("mros-index-{}", uuid::Uuid::new_v4().simple()));
    let mut input = Vec::new();
    for (rel, mode, id) in entries {
        input.extend_from_slice(format!("{mode} {id}\t").as_bytes());
        input.extend_from_slice(rel.as_bytes());
        input.push(0);
    }
    let built = async {
        piped(sgit(repo).env("GIT_INDEX_FILE", &index).args(["update-index", "-z", "--index-info"]), &input).await?;
        Ok::<_, anyhow::Error>(run(sgit(repo).env("GIT_INDEX_FILE", &index).arg("write-tree")).await?.trim().to_string())
    }
    .await;
    let _ = std::fs::remove_file(&index);
    built
}

/// Captures `root` (`skip` left out at its top) as a tree in the snapshot repository, reusing
/// the ids of files unchanged since `cache`'s capture. `Ok(Err(why))` when a limit is reached.
async fn capture_tree(repo: &Path, root: &Path, skip: &'static [&'static str], limits: Limits, cache: &mut BTreeMap<String, (Stat, String)>, key: &str) -> Result<std::result::Result<Captured, String>> {
    let root_owned = root.to_path_buf();
    let walked = tokio::task::spawn_blocking(move || walk(&root_owned, skip, &limits)).await??;
    let w = match walked {
        Ok(w) => w,
        Err(why) => return Ok(Err(why)),
    };
    let mut entries: Vec<(String, &str, String)> = Vec::with_capacity(w.files.len() + w.links.len());
    let mut fresh: Vec<usize> = vec![];
    for (i, (rel, _, stat)) in w.files.iter().enumerate() {
        match cache.get(&format!("{key}/{rel}")) {
            Some((s, id)) if s == stat => entries.push((rel.clone(), if stat.exec { "100755" } else { "100644" }, id.clone())),
            _ => {
                fresh.push(i);
                entries.push((rel.clone(), if stat.exec { "100755" } else { "100644" }, String::new()));
            }
        }
    }
    let paths: Vec<&Path> = fresh.iter().map(|&i| w.files[i].1.as_path()).collect();
    for (&i, id) in fresh.iter().zip(hash_files(repo, &paths).await?) {
        entries[i].2 = id;
    }
    for (rel, target) in &w.links {
        entries.push((rel.clone(), "120000", hash_bytes(repo, target).await?));
    }
    let tree = match build_tree(repo, &entries).await {
        Ok(t) => t,
        // A cached id the repository no longer has: everything hashed again.
        Err(_) if fresh.len() < w.files.len() => {
            cache.retain(|k, _| !k.starts_with(&format!("{key}/")));
            return Box::pin(capture_tree(repo, root, skip, limits, cache, key)).await;
        }
        Err(e) => return Err(e),
    };
    cache.retain(|k, _| !k.starts_with(&format!("{key}/")));
    for ((rel, _, stat), (_, _, id)) in w.files.iter().zip(&entries) {
        cache.insert(format!("{key}/{rel}"), (*stat, id.clone()));
    }
    Ok(Ok(Captured { tree, files: w.files.len(), links: w.links.len(), bytes: w.bytes, empty_folders: w.empty, left_out: w.left_out, repositories: w.repositories }))
}

/// A commit of `tree` (on `parent`), under a ref made once: its id.
async fn commit_once(repo: &Path, tree: &str, parent: Option<&str>, message: &str, refname: &str) -> Result<String> {
    let mut cmd = sgit(repo);
    cmd.args(["commit-tree", tree, "-m", message]);
    if let Some(p) = parent {
        cmd.args(["-p", p]);
    }
    let commit = run(&mut cmd).await?.trim().to_string();
    run(sgit(repo).args(["update-ref", refname, &commit, ""])).await.with_context(|| format!("{refname} exists: a snapshot is written once"))?;
    Ok(commit)
}

// ---------- the capture at an assignment's start

/// A clone's git state.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitState {
    /// The commit HEAD named, and its branch (none when detached).
    pub head: Option<String>,
    pub branch: Option<String>,
    /// Its `.git` folder's files but its objects, and their commit.
    pub meta: Captured,
    pub meta_commit: String,
    /// Its refs, fetched with their history.
    pub refs: usize,
}

fn refs_of(assignment_id: &str) -> String {
    format!("refs/snapshots/{assignment_id}")
}

/// A clone's git state, into the snapshot repository: its refs with their history (fetched,
/// so only what they reach); the objects its index uses that no ref reaches (a staged change,
/// the index's cached trees), kept under a ref of their own; and its `.git` folder's files
/// but its objects. Nothing in the workspace is written.
async fn capture_git(repo: &Path, ws: &Path, assignment_id: &str, limits: Limits, cache: &mut BTreeMap<String, (Stat, String)>) -> Result<std::result::Result<GitState, String>> {
    let base = refs_of(assignment_id);
    let head = crate::workspaces::rev(ws, "HEAD").await;
    let branch = run(git(ws).args(["symbolic-ref", "-q", "HEAD"])).await.ok().map(|b| b.trim().to_string()).filter(|b| !b.is_empty());
    let ref_ids = run(git(ws).args(["for-each-ref", "--format=%(objectname)"])).await?;
    if !ref_ids.trim().is_empty() || head.is_some() {
        let mut fetch = sgit(repo);
        fetch.args(["fetch", "--quiet", "--no-tags", "--no-write-fetch-head", "--no-auto-gc", "--no-recurse-submodules"]).arg(ws).arg(format!("+refs/*:{base}/ws/*"));
        if head.is_some() {
            fetch.arg(format!("+HEAD:{base}/HEAD"));
        }
        run(&mut fetch).await.context("fetching the workspace's history")?;
    }
    let refs = run(sgit(repo).args(["for-each-ref", "--format=%(refname)", &format!("{base}/ws/")])).await?.lines().count();
    // What the index uses beyond the refs: listed, packed and unpacked here (read only there).
    let mut not_reached = String::new();
    for id in ref_ids.lines().map(str::trim).filter(|l| !l.is_empty()).chain(head.as_deref()) {
        not_reached.push_str(&format!("^{id}\n"));
    }
    let listed = String::from_utf8(piped(git(ws).args(["rev-list", "--objects", "--indexed-objects", "--stdin"]), not_reached.as_bytes()).await?)?;
    let objects: Vec<&str> = listed.lines().filter_map(|l| l.split(' ').next()).filter(|id| !id.is_empty()).collect();
    if !objects.is_empty() {
        let pack = piped(git(ws).args(["pack-objects", "--stdout", "-q"]), listed.as_bytes()).await?;
        piped(sgit(repo).args(["unpack-objects", "-q"]), &pack).await?;
        let kinds = String::from_utf8(piped(sgit(repo).args(["cat-file", "--batch-check=%(objectname) %(objecttype)"]), (objects.join("\n") + "\n").as_bytes()).await?)?;
        let mut entries = Vec::new();
        for line in kinds.lines() {
            let (id, kind) = line.split_once(' ').context("a malformed object listing")?;
            let mode = match kind {
                "blob" => "100644",
                "tree" => "040000",
                other => bail!("its index names a {other}"),
            };
            entries.extend_from_slice(format!("{mode} {kind} {id}\t{id}").as_bytes());
            entries.push(0);
        }
        let tree = String::from_utf8(piped(sgit(repo).args(["mktree", "-z"]), &entries).await?)?.trim().to_string();
        commit_once(repo, &tree, None, &format!("{assignment_id}: what its workspace's index uses beyond its refs"), &format!("{base}/index")).await?;
    }
    let meta = match capture_tree(repo, &ws.join(".git"), &["objects"], limits, cache, "git").await? {
        Ok(m) => m,
        Err(why) => return Ok(Err(why)),
    };
    let meta_commit = commit_once(repo, &meta.tree, None, &format!("{assignment_id}: its workspace's .git, but its objects"), &format!("{base}/git")).await?;
    Ok(Ok(GitState { head, branch, meta, meta_commit, refs }))
}

/// Captures what an assignment starts from (see the module's notes): the snapshot's body.
async fn capture(state: &Shared, a: &Assignment, ticket: &Ticket, limits: Limits) -> Result<Value> {
    if cfg!(debug_assertions) && std::env::var("MROS_TEST_SNAPSHOT_FAIL").as_deref() == Ok("1") {
        bail!("a failure injected for a test");
    }
    let repo = repo_dir();
    ensure_repo(&repo).await?;
    let base = refs_of(&a.id);
    let ws = PathBuf::from(&a.workspace);
    let mut unreplayable: Vec<String> = vec![];
    let mut notes: Vec<String> = vec![];
    let mut cache: BTreeMap<String, (Stat, String)> = std::fs::read(cache_path(&ticket.id)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();

    // Its workspace: its tree, then a clone's git state.
    let clone = ws.join(".git").is_dir();
    if ws.join(".git").exists() && !clone {
        unreplayable.push("its workspace's .git is not a folder".into());
    }
    let git_state = if clone {
        match capture_git(&repo, &ws, &a.id, limits, &mut cache).await? {
            Ok(g) => Some(g),
            Err(why) => {
                unreplayable.push(format!("its workspace's .git is too large to record: {why}"));
                None
            }
        }
    } else {
        None
    };
    let head = git_state.as_ref().and_then(|g| g.head.clone());
    let worktree = match capture_tree(&repo, &ws, &[".git"], limits, &mut cache, "workspace").await? {
        Ok(t) => {
            for r in &t.repositories {
                unreplayable.push(format!("its workspace holds a repository of its own ({r}), whose history is not recorded"));
            }
            let commit = commit_once(&repo, &t.tree, head.as_deref(), &format!("{}: its workspace", a.id), &format!("{base}/worktree")).await?;
            Some((t, commit))
        }
        Err(why) => {
            unreplayable.push(format!("its workspace is too large to record: {why}"));
            None
        }
    };

    // What its ticket's runs left: their copies (without their own .git) and artifacts.
    let outputs_dir = crate::agent_experiments::outputs_of(&ticket.id);
    let outputs = if outputs_dir.is_dir() {
        match capture_tree(&repo, &outputs_dir, &[], limits, &mut cache, "outputs").await? {
            Ok(t) => {
                if !t.repositories.is_empty() {
                    notes.push(format!("the runs' copies keep their files, not their own .git ({})", t.repositories.len()));
                }
                let commit = commit_once(&repo, &t.tree, None, &format!("{}: its ticket's run outputs", a.id), &format!("{base}/outputs")).await?;
                Some(json!({ "captured": t, "commit": commit }))
            }
            Err(why) => {
                unreplayable.push(format!("its ticket's run outputs are too large to record: {why}"));
                None
            }
        }
    } else {
        None
    };

    // Its runtime's session store, which a later turn continues.
    let session = if a.runtime == "opencode" {
        let store = crate::engine::engine_dir().join("state").join(&ticket.id).join("opencode");
        if store.is_dir() {
            match capture_tree(&repo, &store, &[], limits, &mut cache, "session").await? {
                Ok(t) => {
                    let commit = commit_once(&repo, &t.tree, None, &format!("{}: OpenCode's session store", a.id), &format!("{base}/session")).await?;
                    Some(json!({ "runtime": "opencode", "captured": t, "commit": commit }))
                }
                Err(why) => {
                    // OpenCode continues whatever session its store holds under the ticket's id.
                    unreplayable.push(format!("its session store is too large to record ({why}), and its turn continues whatever session it holds"));
                    None
                }
            }
        } else {
            None
        }
    } else {
        notes.push(format!("{}'s session store is not recorded yet", a.runtime));
        None
    };

    // Its input, byte for byte, and the rows it could see.
    let input = std::fs::read(Path::new(&a.dir).join("input.json")).context("its input")?;
    let input_sha = blobs().put(&input)?;
    let (rows, rows_notes) = rows(state, ticket, &limits)?;
    notes.extend(rows_notes);
    let rows_sha = blobs().put(&serde_json::to_vec(&rows)?)?;

    save_cache(&ticket.id, &cache)?;

    Ok(json!({
        "workspace": {
            "kind": if clone { "clone" } else { "scratch" },
            "captured": worktree.as_ref().map(|(t, _)| t),
            "commit": worktree.as_ref().map(|(_, c)| c),
            "git": git_state,
        },
        "outputs": outputs,
        "session": session,
        "input": { "sha256": input_sha, "bytes": input.len() },
        "rows": { "sha256": rows_sha, "runs": rows["runs"].as_array().map(Vec::len).unwrap_or(0), "logs": rows["logs"].as_object().map(|o| o.len()).unwrap_or(0) },
        "unreplayable": unreplayable,
        "notes": notes,
    }))
}

/// Keeps what a capture hashed, so the next capture of this ticket rehashes only what changed.
fn save_cache(ticket_id: &str, cache: &BTreeMap<String, (Stat, String)>) -> Result<()> {
    let cache_file = cache_path(ticket_id);
    if let Some(dir) = cache_file.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = cache_file.with_extension(format!("tmp-{}", uuid::Uuid::new_v4().simple()));
    std::fs::write(&tmp, serde_json::to_vec(cache)?)?;
    std::fs::rename(&tmp, &cache_file)?;
    Ok(())
}

/// The rows the assignment could see through `orx`: its project, the project's experiments
/// (with their descriptions) and their most recent runs (status, metrics), and each run's log
/// as `orx logs` shows it (redacted), cut to its end. Logs are stored by their SHA-256.
fn rows(state: &Shared, ticket: &Ticket, limits: &Limits) -> Result<(Value, Vec<String>)> {
    let mut notes = vec![];
    let Some(project_id) = ticket.project_id.as_deref() else {
        let (runs_requested, experiments_made) = state.store.read(|c| Ok((crate::engine::db::runs_requested(c, &ticket.root_id)?, crate::engine::db::experiments_made(c, &ticket.root_id)?)))?;
        return Ok((json!({ "project": null, "experiments": [], "runs": [], "runsCut": false, "logs": {}, "compute": { "runsRequested": runs_requested, "experimentsMade": experiments_made } }), notes));
    };
    let project = state.store.get_project(project_id)?.map(|p| json!({ "id": p.id, "name": p.name }));
    let experiments = state.store.list_experiments(project_id)?;
    let mut runs = vec![];
    for e in &experiments {
        runs.extend(state.store.list_runs(&e.id)?);
    }
    runs.sort_by(|a, b| b.started_at.cmp(&a.started_at));
    let runs_cut = runs.len() > limits.runs;
    if runs_cut {
        notes.push(format!("only its project's {} most recent runs are recorded, of {}", limits.runs, runs.len()));
        runs.truncate(limits.runs);
    }
    let secrets = state.redaction();
    let mut logs = serde_json::Map::new();
    let mut total = 0u64;
    for r in &runs {
        let path = Path::new(&r.log_path);
        let Ok(size) = std::fs::metadata(path).map(|m| m.len()) else { continue };
        if total >= limits.logs_bytes {
            notes.push(format!("run {}'s log is not recorded: the logs reached {}", r.id, self::size(limits.logs_bytes)));
            logs.insert(r.id.clone(), json!({ "notRecorded": true }));
            continue;
        }
        let keep = size.min(limits.log_bytes).min(limits.logs_bytes - total);
        let mut f = std::fs::File::open(path)?;
        std::io::Seek::seek(&mut f, std::io::SeekFrom::Start(size - keep))?;
        let mut bytes = Vec::with_capacity(keep as usize);
        std::io::Read::read_to_end(&mut std::io::Read::take(f, keep), &mut bytes)?;
        let text = crate::procs::redact(&String::from_utf8_lossy(&bytes), &secrets);
        total += keep;
        if keep < size {
            notes.push(format!("run {}'s log is recorded from byte {} of {}", r.id, size - keep, size));
        }
        logs.insert(r.id.clone(), json!({ "sha256": blobs().put(text.as_bytes())?, "bytes": size, "from": size - keep }));
    }
    // Who made each experiment, as `orx` says it: its origin verified now, before its keys and
    // signatures are left out.
    let origins: Vec<Value> = experiments.iter().map(|e| json!(crate::agent_api::ExpView::live(state, e).state)).collect();
    let mut experiments = serde_json::to_value(&experiments)?;
    for (e, origin) in experiments.as_array_mut().into_iter().flatten().zip(origins) {
        e["originState"] = origin;
    }
    // What `orx compute` says this objective has used, as of the turn's start.
    let (runs_requested, experiments_made) = state.store.read(|c| Ok((crate::engine::db::runs_requested(c, &ticket.root_id)?, crate::engine::db::experiments_made(c, &ticket.root_id)?)))?;
    let mut rows = json!({
        "project": project, "experiments": experiments, "runs": runs, "runsCut": runs_cut, "logs": logs,
        "compute": { "runsRequested": runs_requested, "experimentsMade": experiments_made },
    });
    without_mros_keys(&mut rows);
    Ok((rows, notes))
}

/// MROS's own signatures and keys out of recorded rows (an experiment's origin key, its
/// signatures): no agent sees them, evaluation doesn't need them, and they are not the turn's.
fn without_mros_keys(v: &mut Value) {
    match v {
        Value::Object(o) => {
            o.retain(|k, _| k != "signature" && !k.ends_with("Sig"));
            if let Some(origin) = o.get_mut("origin").and_then(Value::as_object_mut) {
                origin.remove("key");
            }
            o.values_mut().for_each(without_mros_keys);
        }
        Value::Array(a) => a.iter_mut().for_each(without_mros_keys),
        _ => {}
    }
}

fn payload(assignment_id: &str, ticket_id: &str, taken_at: i64, body: &str) -> String {
    format!("turn-snapshot/1|{assignment_id}|{ticket_id}|{taken_at}|{}", crate::gateway::sha256_hex(body.as_bytes()))
}

/// Records what `a` starts from. Bounded in time; anything it can't record is a reason the
/// turn can't be replayed, never a failure of the assignment.
pub async fn take(state: &Shared, a: &Assignment, ticket: &Ticket, resumes: Option<&str>) {
    let limits = limits();
    let started = Instant::now();
    let taken_at = crate::store::now_ms();
    // Never past the assignment's own deadline (its limit, or its mandate's expiry): a capture
    // that would end within half a second of it is not started.
    let left = a.deadline_at.map(|d| d - taken_at - 500).unwrap_or(i64::MAX);
    let bound = Duration::from_millis((limits.seconds * 1_000).min(left.max(0) as u64));
    let mut body = if left <= 0 {
        json!({ "error": "no time left", "unreplayable": ["it started with no time left before its deadline, so nothing was recorded"] })
    } else {
        match tokio::time::timeout(bound, capture(state, a, ticket, limits)).await {
            Ok(Ok(b)) => b,
            Ok(Err(e)) => json!({ "error": format!("{e:#}"), "unreplayable": [format!("its snapshot failed: {e:#}")] }),
            Err(_) => json!({ "error": "timed out", "unreplayable": [format!("its snapshot took longer than the {:.1} seconds it had", bound.as_secs_f64())] }),
        }
    };
    // A turn that continues a session replays from that session's store (R1's session restore,
    // OpenCode's only); whether the store holds the session is the verdict's to say (`decide`).
    if let Some(session) = resumes {
        let why = if a.runtime != "opencode" {
            Some(format!("it continues an earlier {} session ({session}), which evaluation can't restore", a.runtime))
        } else if body.get("error").is_none() && !body["session"]["commit"].is_string() {
            Some(format!("it continues session {session}, whose store was not recorded"))
        } else {
            None
        };
        if let (Some(why), Some(list)) = (why, body["unreplayable"].as_array_mut()) {
            list.push(json!(why));
        }
    }
    // 2: rows with each experiment's origin state and the objective's counts (R1.0a's
    // evaluation API answers only from version 2 on).
    body["version"] = json!(VERSION);
    body["takenAt"] = json!(taken_at);
    // R2.8: its objective's research records as of now, before the turn writes any: a replay
    // answers from the same set, or refuses.
    match crate::research::capture(state, &ticket.root_id, taken_at) {
        Ok(c) => body["research"] = c,
        Err(e) => body["research"] = json!({ "error": format!("{e:#}") }),
    }
    body["seconds"] = json!((started.elapsed().as_millis() as f64 / 1000.0 * 100.0).round() / 100.0);
    body["ids"] = json!({
        "ticket": ticket.id, "mandate": ticket.mandate_id, "project": ticket.project_id, "harnessVersion": a.harness_version_id,
        "runtime": a.runtime, "model": a.model, "attempt": a.attempt, "resumes": resumes,
    });
    if let Err(e) = record(state, a, ticket, taken_at, &body) {
        eprintln!("mros: assignment {}'s snapshot was not recorded: {e:#}", a.id);
    }
}

fn record(state: &Shared, a: &Assignment, ticket: &Ticket, taken_at: i64, body: &Value) -> Result<()> {
    let text = serde_json::to_string(body)?;
    let signature = crate::integrity::sign(&state.secrets, &payload(&a.id, &ticket.id, taken_at, &text))?;
    let summary = json!({
        "files": body["workspace"]["captured"]["files"], "bytes": body["workspace"]["captured"]["bytes"], "runs": body["rows"]["runs"],
        "unreplayable": body["unreplayable"].as_array().map(Vec::len).unwrap_or(0), "failed": body.get("error").is_some(),
    });
    state.store.write(|tx| {
        tx.execute("INSERT INTO turn_snapshots (assignment_id, ticket_id, taken_at, body, signature) VALUES (?1, ?2, ?3, ?4, ?5)", rusqlite::params![a.id, ticket.id, taken_at, text, signature])?;
        crate::store::insert_event(tx, "turn-snapshot-taken", "mros", &crate::engine::assignment_ids(ticket, a), &summary, None, None)?;
        Ok(())
    })
}

/// An assignment's snapshot, verified: none for an assignment from before turn recording.
pub fn snapshot_of(state: &Shared, assignment_id: &str) -> Result<Option<Value>> {
    let row: Option<(String, i64, String, String)> = state.store.read(|c| {
        Ok(rusqlite::OptionalExtension::optional(c.query_row("SELECT ticket_id, taken_at, body, signature FROM turn_snapshots WHERE assignment_id = ?1", [assignment_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))))?)
    })?;
    let Some((ticket_id, taken_at, body, signature)) = row else { return Ok(None) };
    if !crate::integrity::verify(&state.secrets, &payload(assignment_id, &ticket_id, taken_at, &body), Some(&signature)) {
        bail!("assignment {assignment_id}'s snapshot does not verify: it was changed outside MROS");
    }
    Ok(Some(serde_json::from_str(&body)?))
}

// ---------- the answers a turn gets, as it gets them

/// Answers that could not be recorded (MROS's store refused them): their turn can't be replayed.
/// I1.1b: noted in an append-only file beside the store, since the store is what failed, so the
/// count outlives a restart (it was held in memory before).
fn lost_file() -> PathBuf {
    crate::paths::data_dir().join("observations-lost.jsonl")
}

fn note_lost_in(file: &Path, assignment_id: &str) {
    use std::io::Write;
    let line = json!({ "assignment": assignment_id, "at": crate::store::now_ms() }).to_string();
    match std::fs::OpenOptions::new().create(true).append(true).open(file) {
        Ok(mut f) => {
            if let Err(e) = writeln!(f, "{line}") {
                eprintln!("mros: an unrecorded answer of {assignment_id} was not noted either: {e}");
            }
        }
        Err(e) => eprintln!("mros: an unrecorded answer of {assignment_id} was not noted either: {e}"),
    }
}

fn lost_in(file: &Path) -> BTreeMap<String, usize> {
    let mut out = BTreeMap::new();
    for line in std::fs::read_to_string(file).unwrap_or_default().lines() {
        if let Some(a) = serde_json::from_str::<Value>(line).ok().and_then(|v| v["assignment"].as_str().map(String::from)) {
            *out.entry(a).or_insert(0) += 1;
        }
    }
    out
}

fn observation_payload(assignment_id: &str, seq: i64, at: i64, method: &str, path: &str, request: Option<&str>, status: u16, answer: &str) -> String {
    format!("turn-observation/1|{assignment_id}|{seq}|{at}|{method}|{}|{}|{status}|{answer}", crate::gateway::sha256_hex(path.as_bytes()), request.unwrap_or(""))
}

/// Records one request of an assignment's `orx` (or anything holding its token) and MROS's
/// answer: its method, path and query, and both bodies by SHA-256, numbered in order. Never its
/// token. A failure is counted against the turn, never against the request.
pub fn observe(state: &Shared, assignment_id: &str, method: &str, path: &str, request: &[u8], status: u16, answer: &[u8]) {
    let recorded = (|| -> Result<()> {
        let request_sha = if request.is_empty() { None } else { Some(blobs().put(request)?) };
        let answer_sha = blobs().put(answer)?;
        let at = crate::store::now_ms();
        state.store.write(|tx| {
            let seq: i64 = tx.query_row("SELECT COALESCE(MAX(seq), 0) + 1 FROM turn_observations WHERE assignment_id = ?1", [assignment_id], |r| r.get(0))?;
            let signature = crate::integrity::sign(&state.secrets, &observation_payload(assignment_id, seq, at, method, path, request_sha.as_deref(), status, &answer_sha))?;
            tx.execute(
                "INSERT INTO turn_observations (assignment_id, seq, at, method, path, request_sha256, status, answer_sha256, signature) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                rusqlite::params![assignment_id, seq, at, method, path, request_sha, status, answer_sha, signature],
            )?;
            Ok(())
        })
    })();
    if let Err(e) = recorded {
        eprintln!("mros: an answer to assignment {assignment_id} was not recorded: {e:#}");
        note_lost_in(&lost_file(), assignment_id);
    }
}

/// How many of an assignment's answers could not be recorded, restarts included (I1.1b).
pub fn lost(assignment_id: &str) -> usize {
    lost_in(&lost_file()).get(assignment_id).copied().unwrap_or(0)
}

/// An assignment's recorded answers, in order, each verified; with their bodies' text when
/// `bodies` (each cut to 256 KB).
pub fn observations_of(state: &Shared, assignment_id: &str, bodies: bool) -> Result<Vec<Value>> {
    type Row = (i64, i64, String, String, Option<String>, u16, String, String);
    let rows: Vec<Row> = state.store.read(|c| {
        let mut st = c.prepare("SELECT seq, at, method, path, request_sha256, status, answer_sha256, signature FROM turn_observations WHERE assignment_id = ?1 ORDER BY seq")?;
        let rows = st.query_map([assignment_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?)))?.collect::<rusqlite::Result<Vec<Row>>>()?;
        Ok(rows)
    })?;
    let text = |sha: &str| -> Result<String> {
        let bytes = blobs().get(sha)?;
        Ok(String::from_utf8_lossy(&bytes[..bytes.len().min(256 << 10)]).into_owned())
    };
    let mut out = vec![];
    for (seq, at, method, path, request, status, answer, signature) in rows {
        if !crate::integrity::verify(&state.secrets, &observation_payload(assignment_id, seq, at, &method, &path, request.as_deref(), status, &answer), Some(&signature)) {
            bail!("assignment {assignment_id}'s answer {seq} does not verify: it was changed outside MROS");
        }
        let mut v = json!({ "seq": seq, "at": at, "method": method, "path": path, "requestSha256": request, "status": status, "answerSha256": answer });
        if bodies {
            v["request"] = match &request {
                Some(sha) => json!(text(sha)?),
                None => Value::Null,
            };
            v["answer"] = json!(text(&answer)?);
        }
        out.push(v);
    }
    Ok(out)
}

// ---------- what you mark private

fn private_key(project_id: &str) -> String {
    format!("private-files:{project_id}")
}

/// The patterns of a project's files you marked private: a turn whose snapshot holds one is
/// never an evaluation task. Set by you only (with presence), and kept by MROS, outside any
/// workspace.
pub fn private_patterns(state: &Shared, project_id: &str) -> Result<Vec<String>> {
    Ok(state.store.get_setting(&private_key(project_id))?.and_then(|v| serde_json::from_value(v).ok()).unwrap_or_default())
}

pub fn set_private_patterns(state: &Shared, project_id: &str, patterns: &[String]) -> Result<Vec<String>> {
    let cleaned: Vec<String> = patterns.iter().map(|p| p.trim().to_string()).filter(|p| !p.is_empty()).collect();
    if cleaned.len() > 100 {
        bail!("at most 100 patterns");
    }
    for p in &cleaned {
        if p.chars().count() > 200 || p.contains(['\n', '\r', '\0']) || p.trim_matches('/').is_empty() || p.split('/').any(|s| s == "..") {
            bail!("{} is not a pattern of a project's files", crate::harness_registry::shown(p));
        }
    }
    state.store.set_setting(&private_key(project_id), &json!(cleaned))?;
    Ok(cleaned)
}

/// `*` and `?` within one name.
fn name_matches(p: &[char], s: &[char]) -> bool {
    match (p.first(), s.first()) {
        (None, None) => true,
        (Some('*'), _) => name_matches(&p[1..], s) || (!s.is_empty() && name_matches(p, &s[1..])),
        (Some('?'), Some(_)) => name_matches(&p[1..], &s[1..]),
        (Some(a), Some(b)) if a == b => name_matches(&p[1..], &s[1..]),
        _ => false,
    }
}

fn names_match(p: &[&str], s: &[&str]) -> bool {
    match (p.first(), s.first()) {
        (None, None) => true,
        (Some(&"**"), _) => names_match(&p[1..], s) || (!s.is_empty() && names_match(p, &s[1..])),
        (Some(a), Some(b)) => name_matches(&a.chars().collect::<Vec<_>>(), &b.chars().collect::<Vec<_>>()) && names_match(&p[1..], &s[1..]),
        _ => false,
    }
}

/// Whether `path` (relative, `/`-separated) is covered by `pattern`, as `.gitignore` reads one:
/// `*` and `?` stay within a name, `**` spans folders, a pattern without a `/` matches a name
/// anywhere, one ending in `/` only a folder, and a folder that matches covers everything in it.
pub fn covered(pattern: &str, path: &str) -> bool {
    let folder_only = pattern.ends_with('/');
    let trimmed = pattern.trim_end_matches('/');
    let anchored = trimmed.starts_with('/') || trimmed.contains('/');
    let mut p: Vec<&str> = trimmed.trim_start_matches('/').split('/').collect();
    if !anchored {
        p.insert(0, "**");
    }
    let s: Vec<&str> = path.split('/').collect();
    // The path itself, or one of its folders.
    (1..=s.len()).any(|i| !(folder_only && i == s.len()) && names_match(&p, &s[..i]))
}

// ---------- a turn's verdict: can it be an evaluation task?

fn verdict_payload(assignment_id: &str, decided_at: i64, body: &str) -> String {
    format!("turn-verdict/1|{assignment_id}|{decided_at}|{}", crate::gateway::sha256_hex(body.as_bytes()))
}

/// A turn's stored verdict, verified.
pub fn verdict_of(state: &Shared, assignment_id: &str) -> Result<Option<Value>> {
    let row: Option<(i64, String, String)> = state.store.read(|c| {
        Ok(rusqlite::OptionalExtension::optional(c.query_row("SELECT decided_at, body, signature FROM turn_verdicts WHERE assignment_id = ?1", [assignment_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))))?)
    })?;
    let Some((at, body, signature)) = row else { return Ok(None) };
    if !crate::integrity::verify(&state.secrets, &verdict_payload(assignment_id, at, &body), Some(&signature)) {
        bail!("assignment {assignment_id}'s verdict does not verify: it was changed outside MROS");
    }
    Ok(Some(serde_json::from_str(&body)?))
}

/// The outside hosts a turn reached through its egress proxy, from its egress records: an
/// allowed connection, or a summary of allowed ones.
fn egress_hosts(events: &[(String, Value)]) -> Vec<String> {
    let mut hosts: Vec<String> = events
        .iter()
        .filter(|(kind, p)| kind == "egress" || (kind == "egress-summary" && p["allowed"] == true))
        .filter_map(|(_, p)| p["host"].as_str().map(String::from))
        .collect();
    hosts.sort();
    hosts.dedup();
    hosts
}

/// The text of each file in `commit`'s tree up to 2 MB (binary files left out), within
/// `budget` bytes: `(path, text)`, and whether every file was read.
async fn tree_texts(repo: &Path, commit: &str, budget: &mut u64) -> Result<(Vec<(String, String)>, bool)> {
    let listing = run(sgit(repo).args(["ls-tree", "-r", "-z", "-l", commit])).await?;
    let mut wanted = vec![];
    let mut complete = true;
    for line in listing.split('\0').filter(|l| !l.is_empty()) {
        let (head, rel) = line.split_once('\t').context("a malformed tree listing")?;
        let f: Vec<&str> = head.split_whitespace().collect();
        let (kind, id, size) = (f.get(1).copied().unwrap_or_default(), f.get(2).copied().unwrap_or_default(), f.get(3).and_then(|s| s.parse::<u64>().ok()).unwrap_or(0));
        if kind != "blob" || size > 2 << 20 {
            continue;
        }
        if size > *budget {
            complete = false;
            continue;
        }
        *budget -= size;
        wanted.push((id.to_string(), rel.to_string()));
    }
    let ids: String = wanted.iter().map(|(id, _)| format!("{id}\n")).collect();
    let out = if wanted.is_empty() { vec![] } else { piped(sgit(repo).args(["cat-file", "--batch"]), ids.as_bytes()).await? };
    let mut at = 0usize;
    let mut texts = vec![];
    for (_, rel) in &wanted {
        let nl = out[at..].iter().position(|b| *b == b'\n').context("a malformed object")? + at;
        let size: usize = std::str::from_utf8(&out[at..nl])?.rsplit(' ').next().and_then(|s| s.parse().ok()).context("a malformed object header")?;
        let bytes = &out[nl + 1..nl + 1 + size];
        at = nl + 1 + size + 1;
        if !bytes.iter().take(8_000).any(|b| *b == 0) {
            texts.push((rel.clone(), String::from_utf8_lossy(bytes).into_owned()));
        }
    }
    Ok((texts, complete))
}

/// The paths in `commit`'s tree.
async fn tree_paths(repo: &Path, commit: &str) -> Result<Vec<String>> {
    Ok(run(sgit(repo).args(["ls-tree", "-r", "-z", "--name-only", commit])).await?.split('\0').filter(|l| !l.is_empty()).map(String::from).collect())
}

/// Which of `paths` (each as shown, and as matched) are files you marked private in `project`,
/// as you mark them now: a reason for each pattern that covers any.
fn private_reasons(state: &Shared, project: Option<&str>, paths: &[(String, String)]) -> Result<Vec<String>> {
    let Some(project) = project else { return Ok(vec![]) };
    let mut out = vec![];
    for pattern in private_patterns(state, project)? {
        let hits: Vec<&String> = paths.iter().filter(|(_, matched)| covered(&pattern, matched)).map(|(shown, _)| shown).collect();
        if let Some(first) = hits.first() {
            out.push(format!("{} of its files are ones you marked private ({pattern}), such as {first}", hits.len()));
        }
    }
    Ok(out)
}

/// A path in a ticket's run outputs, as shown, and as matched against your private patterns:
/// a run's copy of the project (`<run>/src/…`) is matched as the project's own paths are.
fn for_patterns_in_outputs(p: &str) -> (String, String) {
    let parts: Vec<&str> = p.splitn(3, '/').collect();
    let matched = if parts.len() == 3 && parts[1] == "src" { parts[2].to_string() } else { p.to_string() };
    (format!("{p} (in its runs' outputs)"), matched)
}

/// What a turn's credential scan reads in all.
const SCAN_BUDGET: u64 = 256 << 20;

/// Whether a turn can be an evaluation task (R1.4): replayable, and not sensitive, decided once
/// after it ends from its own records, and stored signed. A turn from before turn recording
/// gets an unstored verdict that says so. A verdict is advisory: what you mark private can
/// change after it, so R1.4 checks again when it uses a turn.
pub async fn decide(state: &Shared, a: &Assignment) -> Result<Value> {
    if let Some(v) = verdict_of(state, &a.id)? {
        return Ok(v);
    }
    let Some(body) = snapshot_of(state, &a.id)? else {
        let why = if a.started_at.is_none() { "it ended before its runtime started, so nothing was recorded" } else { "it predates turn recording" };
        return Ok(json!({ "replayable": false, "sensitive": false, "usable": false, "unreplayable": [why], "sensitiveReasons": [], "stored": false }));
    };
    let repo = repo_dir();
    let mut unreplayable: Vec<String> = body["unreplayable"].as_array().into_iter().flatten().filter_map(|r| r.as_str().map(String::from)).collect();
    let lost = lost(&a.id);
    if lost > 0 {
        unreplayable.push(format!("{lost} of the answers it got from MROS could not be recorded"));
    }
    let events: Vec<(String, Value)> = state.store.read(|c| {
        let mut st = c.prepare("SELECT kind, payload FROM events WHERE assignment_id = ?1 AND kind IN ('egress', 'egress-summary')")?;
        let rows = st.query_map([&a.id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?.collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows.into_iter().map(|(k, p)| (k, serde_json::from_str(&p).unwrap_or(Value::Null))).collect())
    })?;
    let hosts = egress_hosts(&events);
    if !hosts.is_empty() {
        unreplayable.push(format!("it reached {} through its egress proxy, which evaluation can't replay", hosts.join(", ")));
    }

    // The session it continues, as its recorded store holds it (R1's session restore): read by
    // MROS's helper, never in this process. Its text joins the credential scan below.
    let mut session_texts: Vec<(String, String)> = vec![];
    if let Some(commit) = body["session"]["commit"].as_str() {
        let ticket_session = crate::runtimes::opencode::session_of(&a.ticket_id);
        let resumes = body["ids"]["resumes"].as_str();
        let params = crate::opencode_store::Params { session: ticket_session.clone(), ..Default::default() };
        let found = match read_tree(&repo, commit, false).await {
            Ok(tree) => examine_store(&tree, &params).await,
            Err(e) => Err(e),
        };
        match found {
            Ok(x) => {
                let holds = x.as_ref().is_some_and(|x| x.report["holds"] == true);
                match resumes {
                    None if holds => unreplayable.push(format!("its session store holds its ticket's session ({ticket_session}), which OpenCode continues, though MROS didn't start the turn as continuing it")),
                    Some(s) if s != ticket_session => unreplayable.push(format!("it continues session {s}, not its ticket's ({ticket_session})")),
                    Some(s) if !holds => unreplayable.push(format!("it continues session {s}, which its recorded store doesn't hold")),
                    _ => {}
                }
                session_texts = x.map(|x| x.texts).unwrap_or_default();
            }
            Err(e) => unreplayable.push(format!("its session store can't be read as OpenCode 2.2.5's: {e:#}")),
        }
    }

    // Sensitive: a credential anywhere it recorded, or a file you marked private.
    let mut budget = SCAN_BUDGET;
    let mut complete = true;
    let mut texts: Vec<(String, String)> = vec![];
    // Each recorded path as shown, and as matched against your patterns: a run's copy of the
    // project (`<run>/src/…`) is matched as the project's own paths are.
    let mut paths: Vec<(String, String)> = vec![];
    let trees = [
        ("workspace", &body["workspace"]["commit"]),
        ("workspace/.git", &body["workspace"]["git"]["metaCommit"]),
        ("outputs", &body["outputs"]["commit"]),
        ("session", &body["session"]["commit"]),
    ];
    for (name, commit) in trees {
        let Some(commit) = commit.as_str() else { continue };
        let (t, all) = tree_texts(&repo, commit, &mut budget).await?;
        complete &= all;
        texts.extend(t.into_iter().map(|(p, text)| (format!("{name}/{p}"), text)));
        match name {
            "workspace" => paths.extend(tree_paths(&repo, commit).await?.into_iter().map(|p| (p.clone(), p))),
            "outputs" => paths.extend(tree_paths(&repo, commit).await?.into_iter().map(|p| for_patterns_in_outputs(&p))),
            _ => {}
        }
    }
    // The session store's text as its database holds it: a value longer than a page is split
    // across pages in the file, where a scan of its bytes can miss what it holds.
    for (place, text) in session_texts {
        if text.len() as u64 > budget {
            complete = false;
            break;
        }
        budget -= text.len() as u64;
        texts.push((format!("its session store's {place}"), text));
    }
    for (name, sha) in [("its input", &body["input"]["sha256"]), ("its rows", &body["rows"]["sha256"])] {
        if let Some(sha) = sha.as_str() {
            texts.push((name.to_string(), String::from_utf8_lossy(&blobs().get(sha)?).into_owned()));
        }
    }
    if let Some(rows) = body["rows"]["sha256"].as_str().map(|sha| blobs().get(sha)).transpose()? {
        let rows: Value = serde_json::from_slice(&rows)?;
        for (run, log) in rows["logs"].as_object().into_iter().flatten() {
            if let Some(sha) = log["sha256"].as_str() {
                texts.push((format!("run {run}'s log"), String::from_utf8_lossy(&blobs().get(sha)?).into_owned()));
            }
        }
    }
    let observations = observations_of(state, &a.id, false)?;
    for o in &observations {
        for (side, key) in [("request", "requestSha256"), ("answer", "answerSha256")] {
            if let Some(sha) = o[key].as_str() {
                texts.push((format!("the {side} of {} {}", o["method"].as_str().unwrap_or_default(), o["path"].as_str().unwrap_or_default().split('?').next().unwrap_or_default()), String::from_utf8_lossy(&blobs().get(sha)?).into_owned()));
            }
        }
    }
    let mut found: Vec<String> = vec![];
    for (place, text) in &texts {
        for f in crate::scan::builtin(text) {
            found.push(format!("a credential ({}) in {place}", f.rule));
        }
    }
    // gitleaks, when it is installed, once over everything, each finding placed by its line.
    let mut starts = vec![];
    let mut joined = String::new();
    let mut line = 1usize;
    for (place, text) in &texts {
        starts.push((line, place.as_str()));
        joined.push_str(text);
        joined.push('\n');
        line += text.matches('\n').count() + 1;
    }
    let gitleaks = crate::scan::gitleaks(&joined);
    for f in gitleaks.clone().unwrap_or_default() {
        let place = starts.iter().rev().find(|(start, _)| *start <= f.line).map(|(_, p)| *p).unwrap_or("its records");
        found.push(format!("a credential ({}) in {place}", f.rule));
    }
    found.sort();
    found.dedup();
    let mut sensitive = found;
    if !complete {
        sensitive.push(format!("its files are more than its scan reads ({}), so it can't be vouched for", size(SCAN_BUDGET)));
    }
    sensitive.extend(private_reasons(state, body["ids"]["project"].as_str(), &paths)?);
    if sensitive.len() > 20 {
        let more = sensitive.len() - 20;
        sensitive.truncate(20);
        sensitive.push(format!("and {more} more"));
    }
    let decided_at = crate::store::now_ms();
    let verdict = json!({
        "replayable": unreplayable.is_empty(), "sensitive": !sensitive.is_empty(), "usable": unreplayable.is_empty() && sensitive.is_empty(),
        "unreplayable": unreplayable, "sensitiveReasons": sensitive,
        "scanned": { "texts": texts.len(), "complete": complete, "gitleaks": gitleaks.is_some() }, "observations": observations.len(),
        "decidedAt": decided_at, "stored": true,
    });
    let text = serde_json::to_string(&verdict)?;
    let signature = crate::integrity::sign(&state.secrets, &verdict_payload(&a.id, decided_at, &text))?;
    let ids = crate::store::EventIds { ticket_id: Some(a.ticket_id.clone()), assignment_id: Some(a.id.clone()), project_id: body["ids"]["project"].as_str().map(String::from), ..Default::default() };
    let summary = json!({ "replayable": verdict["replayable"], "sensitive": verdict["sensitive"], "reasons": verdict["unreplayable"].as_array().map(Vec::len).unwrap_or(0) + verdict["sensitiveReasons"].as_array().map(Vec::len).unwrap_or(0), "observations": observations.len() });
    let inserted = state.store.write(|tx| {
        let n = tx.execute("INSERT OR IGNORE INTO turn_verdicts (assignment_id, decided_at, body, signature) VALUES (?1, ?2, ?3, ?4)", rusqlite::params![a.id, decided_at, text, signature])?;
        if n == 1 {
            crate::store::insert_event(tx, "turn-verdict", "mros", &ids, &summary, None, None)?;
        }
        Ok(n == 1)
    })?;
    // Decided twice at once (at the turn's end and in a listing): the first one stands.
    if !inserted {
        return verdict_of(state, &a.id)?.context("the verdict vanished");
    }
    Ok(verdict)
}

// ---------- a turn's end state (R1.2): did it change its workspace?

/// What a turn left its workspace as, measured as its start was (its working tree's id, and the
/// commit HEAD names) before anything else can touch it, and compared with its start: recorded
/// as `workspace-measured`, for R1.2's diagnosis to tell a progress turn that changed nothing.
/// Nothing is recorded without a start to compare with, or past the capture's limits.
pub async fn measure_end(state: &Shared, a: &Assignment) {
    match end_state(state, a).await {
        Ok(Some((changed, tree, head))) => {
            let ids = crate::store::EventIds { ticket_id: Some(a.ticket_id.clone()), assignment_id: Some(a.id.clone()), runtime: Some(a.runtime.clone()), ..Default::default() };
            let payload = json!({ "changed": changed, "tree": tree, "commit": head });
            if let Err(e) = state.store.write(|tx| crate::store::insert_event(tx, "workspace-measured", "mros", &ids, &payload, None, None).map(|_| ())) {
                eprintln!("mros: assignment {}'s end state was not recorded: {e:#}", a.id);
            }
        }
        Ok(None) => {}
        Err(e) => eprintln!("mros: assignment {}'s end state was not measured: {e:#}", a.id),
    }
}

/// Whether the turn changed its workspace, its working tree's id at its end, and HEAD's commit.
async fn end_state(state: &Shared, a: &Assignment) -> Result<Option<(bool, String, Option<String>)>> {
    let Some(start) = snapshot_of(state, &a.id)? else { return Ok(None) };
    let Some(start_tree) = start["workspace"]["captured"]["tree"].as_str().map(String::from) else { return Ok(None) };
    let start_head = start["workspace"]["git"]["head"].as_str().map(String::from);
    let ws = PathBuf::from(&a.workspace);
    if !ws.is_dir() {
        return Ok(None);
    }
    let repo = repo_dir();
    ensure_repo(&repo).await?;
    let mut cache: BTreeMap<String, (Stat, String)> = std::fs::read(cache_path(&a.ticket_id)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    let Ok(end) = capture_tree(&repo, &ws, &[".git"], limits(), &mut cache, "workspace").await? else { return Ok(None) };
    let head = if ws.join(".git").is_dir() { crate::workspaces::rev(&ws, "HEAD").await } else { None };
    save_cache(&a.ticket_id, &cache)?;
    Ok(Some((end.tree != start_tree || head != start_head, end.tree, head)))
}

/// Each of a ticket's assignments: its snapshot in short, and, once it has ended, its verdict.
pub async fn of_ticket(state: &Shared, ticket_id: &str) -> Result<Value> {
    let assignments = state.store.read(|c| crate::engine::db::assignments_of(c, ticket_id))?;
    let mut out = vec![];
    for a in &assignments {
        let snapshot = snapshot_of(state, &a.id)?;
        let verdict = if a.status == "ended" { Some(decide(state, a).await?) } else { None };
        out.push(json!({
            "assignment": a.id, "attempt": a.attempt, "status": a.status,
            "snapshot": snapshot.map(|s| json!({ "takenAt": s["takenAt"], "seconds": s["seconds"], "files": s["workspace"]["captured"]["files"], "bytes": s["workspace"]["captured"]["bytes"], "failed": s.get("error").is_some(), "notes": s["notes"] })),
            "verdict": verdict,
        }));
    }
    Ok(json!({ "ticket": ticket_id, "assignments": out }))
}

// ---------- replay

/// A path inside a snapshot: plain names only.
fn checked(rel: &str, in_git: bool) -> Result<Vec<&str>> {
    let parts: Vec<&str> = rel.split('/').collect();
    if parts.iter().any(|p| p.is_empty() || *p == "." || *p == ".." || (!in_git && p.eq_ignore_ascii_case(".git"))) {
        bail!("a snapshot path that is not a plain name: {}", crate::harness_registry::shown(rel));
    }
    Ok(parts)
}

/// Makes `rel`'s folders under `root`, as folders: an existing link on the way is refused, so
/// nothing is written through one.
fn folders_for(root: &Path, parts: &[&str]) -> Result<PathBuf> {
    let mut dir = root.to_path_buf();
    for p in parts {
        dir.push(p);
        match std::fs::symlink_metadata(&dir) {
            Ok(m) if m.is_dir() => {}
            Ok(_) => bail!("{} is in the way: not a folder", dir.display()),
            Err(_) => std::fs::create_dir(&dir)?,
        }
    }
    Ok(dir)
}

/// One file or link of a snapshot's tree.
pub(crate) struct TreeFile {
    /// `100644`, `100755`, or `120000` for a link (its bytes are its target).
    pub mode: String,
    /// A plain path (`checked`).
    pub rel: String,
    at: std::ops::Range<usize>,
}

/// A snapshot's tree, its files and links read raw (no attribute, filter or line-ending
/// conversion): from `ls-tree` and `cat-file`, never `checkout`. What `materialize` writes as
/// files and a rollout writes into its tar.
pub(crate) struct Tree {
    data: Vec<u8>,
    pub files: Vec<TreeFile>,
}

impl Tree {
    pub fn bytes(&self, f: &TreeFile) -> &[u8] {
        &self.data[f.at.clone()]
    }

    /// A tree of the files given: (mode, path, bytes).
    pub fn from_parts(files: Vec<(String, String, Vec<u8>)>) -> Tree {
        let mut t = Tree { data: vec![], files: vec![] };
        for (mode, rel, bytes) in files {
            let at = t.data.len()..t.data.len() + bytes.len();
            t.data.extend_from_slice(&bytes);
            t.files.push(TreeFile { mode, rel, at });
        }
        t
    }

    /// A tree of the files given (tests).
    #[cfg(test)]
    pub fn of(files: &[(&str, &str, &[u8])]) -> Tree {
        let mut t = Tree { data: vec![], files: vec![] };
        for (mode, rel, bytes) in files {
            let at = t.data.len()..t.data.len() + bytes.len();
            t.data.extend_from_slice(bytes);
            t.files.push(TreeFile { mode: mode.to_string(), rel: rel.to_string(), at });
        }
        t
    }
}

async fn read_tree(repo: &Path, tree: &str, in_git: bool) -> Result<Tree> {
    let listing = run(sgit(repo).args(["ls-tree", "-r", "-z", "--full-tree", tree])).await?;
    let mut entries = vec![];
    for line in listing.split('\0').filter(|l| !l.is_empty()) {
        let (head, rel) = line.split_once('\t').context("a malformed tree listing")?;
        let mut f = head.split(' ');
        let (mode, kind, id) = (f.next().unwrap_or_default(), f.next().unwrap_or_default(), f.next().unwrap_or_default());
        if kind != "blob" {
            bail!("a snapshot holds a {kind} at {}", crate::harness_registry::shown(rel));
        }
        if !matches!(mode, "100644" | "100755" | "120000") {
            bail!("a snapshot entry of mode {mode}");
        }
        checked(rel, in_git)?;
        entries.push((mode.to_string(), id.to_string(), rel.to_string()));
    }
    let mut ids = Vec::new();
    for (_, id, _) in &entries {
        ids.extend_from_slice(id.as_bytes());
        ids.push(b'\n');
    }
    let data = if entries.is_empty() { vec![] } else { piped(sgit(repo).args(["cat-file", "--batch"]), &ids).await? };
    let mut at = 0usize;
    let mut files = Vec::with_capacity(entries.len());
    for (mode, id, rel) in entries {
        let nl = data.get(at..).and_then(|rest| rest.iter().position(|b| *b == b'\n')).context("a malformed object")? + at;
        let header = std::str::from_utf8(&data[at..nl])?;
        let size: usize = header.rsplit(' ').next().and_then(|s| s.parse().ok()).context("a malformed object header")?;
        if !header.starts_with(id.as_str()) {
            bail!("git answered {header} for {id}");
        }
        let range = nl + 1..nl + 1 + size;
        if range.end > data.len() {
            bail!("git's answer for {id} is short");
        }
        at = range.end + 1;
        files.push(TreeFile { mode, rel, at: range });
    }
    Ok(Tree { data, files })
}

/// Writes `tree`'s files and links under `root`, raw (`read_tree`).
async fn write_tree(repo: &Path, tree: &str, root: &Path, in_git: bool) -> Result<usize> {
    let t = read_tree(repo, tree, in_git).await?;
    for f in &t.files {
        let parts = checked(&f.rel, in_git)?;
        let dir = folders_for(root, &parts[..parts.len() - 1])?;
        let path = dir.join(parts[parts.len() - 1]);
        if let Ok(m) = std::fs::symlink_metadata(&path) {
            if m.is_dir() {
                bail!("{} is in the way: a folder", path.display());
            }
            std::fs::remove_file(&path)?;
        }
        let bytes = t.bytes(f);
        if f.mode == "120000" {
            std::os::unix::fs::symlink(std::ffi::OsStr::from_bytes(bytes), &path)?;
        } else {
            std::fs::write(&path, bytes)?;
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(if f.mode == "100755" { 0o755 } else { 0o644 }))?;
        }
    }
    Ok(t.files.len())
}

// ---------- what a rollout starts from (R1's evaluation)

/// What a rollout starts from, read from a turn's snapshot. Nothing of it is checked out or
/// written as a file on the Mac but its objects' pack, in the rollout's own folder.
pub(crate) struct Start {
    pub taken_at: i64,
    /// The turn's `input.json`, byte for byte.
    pub input: Vec<u8>,
    /// Its workspace's files and links, and its empty folders.
    pub worktree: Tree,
    pub empty_folders: Vec<String>,
    /// For a clone, its `.git`.
    pub git: Option<GitStart>,
    /// Its ticket's run outputs, and their empty folders, when there were any.
    pub outputs: Option<(Tree, Vec<String>)>,
    /// The session it continued (`ids.resumes`), when it continued one.
    pub resumes: Option<String>,
    /// Its ticket's session store as the turn began, rewritten for the container's folders
    /// (`restored_session`), and its empty folders: when one was recorded.
    pub session: Option<(Tree, Vec<String>)>,
}

pub(crate) struct GitStart {
    /// Its `.git` folder's own files (HEAD, config, index, refs, reflogs, sparse checkout…).
    pub meta: Tree,
    pub empty_folders: Vec<String>,
    /// Its objects as one pack: its name (`pack-<hash>`), the pack and its index. None for a
    /// clone with no history yet.
    pub pack: Option<(String, PathBuf, PathBuf)>,
}

/// The objects a turn's `.git` held, as one pack and its index written in `dir`: what its refs
/// and HEAD reach, and what its index uses beyond them. Never the snapshot's own commits (its
/// tree, its `.git` files, its outputs, its session) or the listing of the index's objects: none
/// of those were in the turn's `.git`. (Objects that only its reflogs reached, or nothing, were
/// never recorded.)
async fn pack_in(repo: &Path, assignment_id: &str, dir: &Path) -> Result<Option<(String, PathBuf, PathBuf)>> {
    let base = refs_of(assignment_id);
    let mut wanted = run(sgit(repo).args(["for-each-ref", "--format=%(refname)", &format!("{base}/ws/")])).await?;
    if run(sgit(repo).args(["rev-parse", "--verify", "--quiet", &format!("{base}/HEAD")])).await.is_ok() {
        wanted.push_str(&format!("{base}/HEAD\n"));
    }
    if let Ok(listing) = run(sgit(repo).args(["rev-parse", "--verify", "--quiet", &format!("{base}/index^{{tree}}")])).await {
        for entry in run(sgit(repo).args(["ls-tree", "-z", listing.trim()])).await?.split('\0').filter(|l| !l.is_empty()) {
            let id = entry.split('\t').next().and_then(|h| h.split(' ').nth(2)).context("a malformed listing of the index's objects")?;
            wanted.push_str(id);
            wanted.push('\n');
        }
    }
    if wanted.trim().is_empty() {
        return Ok(None);
    }
    std::fs::create_dir_all(dir)?;
    let named = piped(sgit(repo).args(["-c", "pack.writeReverseIndex=false", "pack-objects", "--revs", "-q"]).arg(dir.join("pack")), wanted.as_bytes()).await?;
    let hash = String::from_utf8(named)?.trim().to_string();
    if hash.len() < 40 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
        bail!("git named its pack {}", crate::harness_registry::shown(&hash));
    }
    let (pack, idx) = (dir.join(format!("pack-{hash}.pack")), dir.join(format!("pack-{hash}.idx")));
    if !pack.is_file() || !idx.is_file() {
        bail!("git's pack of the turn's objects is missing");
    }
    Ok(Some((format!("pack-{hash}"), pack, idx)))
}

/// What in `paths` (a workspace's, from its top) production's sandbox hides from the agent: a
/// runtime's configuration at the top (`sandbox::HIDDEN_IN_WORKSPACE`), and instruction files in
/// any folder. In any case, as macOS's usual volumes match names.
pub(crate) fn hidden_in(paths: &[String]) -> Vec<String> {
    let mut out = std::collections::BTreeSet::new();
    for p in paths {
        let parts: Vec<&str> = p.split('/').collect();
        for h in crate::sandbox::HIDDEN_IN_WORKSPACE {
            if parts[0].eq_ignore_ascii_case(h.trim_end_matches('/')) {
                out.insert(if h.ends_with('/') { format!("{}/", parts[0]) } else { parts[0].to_string() });
            }
        }
        if let Some(i) = parts.iter().position(|n| crate::sandbox::is_instruction_file(n)) {
            out.insert(parts[..=i].join("/"));
        }
    }
    out.into_iter().collect()
}

/// Its refs' commit, or "" when it has none.
async fn commit_at(repo: &Path, refname: &str) -> String {
    run(sgit(repo).args(["rev-parse", "--verify", "--quiet", &format!("{refname}^{{commit}}")])).await.map(|s| s.trim().to_string()).unwrap_or_default()
}

/// `body`'s start (a verified snapshot's), read from `repo`, each part checked against the
/// snapshot's refs; its objects' pack goes into `scratch`.
async fn start_parts(repo: &Path, blobs: &Blobs, assignment_id: &str, body: &Value, scratch: &Path) -> Result<Start> {
    if let Some(e) = body["error"].as_str() {
        bail!("its snapshot failed: {e}");
    }
    let base = refs_of(assignment_id);
    let ws = &body["workspace"];
    let commit = ws["commit"].as_str().context("its workspace was not recorded")?;
    if commit_at(repo, &format!("{base}/worktree")).await != commit {
        bail!("the snapshot repository's {base}/worktree is not the commit its signed row names");
    }
    let captured = captured_of(&ws["captured"])?;
    let worktree = read_tree(repo, commit, false).await?;
    let git = if ws["git"].is_object() {
        let g: GitState = serde_json::from_value(ws["git"].clone())?;
        if commit_at(repo, &format!("{base}/git")).await != g.meta_commit {
            bail!("the snapshot repository's {base}/git is not the commit its signed row names");
        }
        let meta = read_tree(repo, &g.meta_commit, true).await?;
        Some(GitStart { meta, empty_folders: g.meta.empty_folders.clone(), pack: pack_in(repo, assignment_id, scratch).await? })
    } else {
        None
    };
    let outputs = match body["outputs"]["commit"].as_str() {
        Some(c) => {
            if commit_at(repo, &format!("{base}/outputs")).await != c {
                bail!("the snapshot repository's {base}/outputs is not the commit its signed row names");
            }
            Some((read_tree(repo, c, false).await?, captured_of(&body["outputs"]["captured"])?.empty_folders))
        }
        None => None,
    };
    let input = blobs.get(body["input"]["sha256"].as_str().context("its input was not recorded")?)?;
    if body["input"]["bytes"].as_u64() != Some(input.len() as u64) {
        bail!("its input is not the size its snapshot records");
    }
    Ok(Start { taken_at: body["takenAt"].as_i64().unwrap_or(0), input, worktree, empty_folders: captured.empty_folders, git, outputs, resumes: body["ids"]["resumes"].as_str().map(String::from), session: None })
}

/// Whether a turn can be an evaluation task now, as a rollout's start checks it (and R1.4's
/// freezing of a task before that); its snapshot when it can. Refused unless:
/// - its snapshot can be an evaluation task: its verdict, decided when the turn ended, says it
///   is complete and holds nothing sensitive, and nothing in it is a file you have marked
///   private since (a verdict is advisory; checked again here, as the verdict checks);
/// - it is of a version the evaluation answers from;
/// - evaluation can reproduce it. A project's runtime configuration and instruction files stay
///   out of a clone's working tree (`workspaces::SPARSE`), and the snapshot keeps that sparse
///   checkout, so they are reproduced as they are. But what is in the working tree itself,
///   production's sandbox hides in a way a container can't yet (`docs/EVALUATION.md`): such a
///   turn is refused, naming each.
pub(crate) async fn checked_task(state: &Shared, assignment_id: &str) -> Result<Value> {
    let body = snapshot_of(state, assignment_id)?.context("its turn predates turn recording: it has no snapshot")?;
    let version = body["version"].as_u64().unwrap_or(1);
    if version < VERSION {
        bail!("its snapshot is version {version}: evaluation starts from version {VERSION} on");
    }
    let verdict = verdict_of(state, assignment_id)?.context("its turn has no verdict yet: one is decided when the turn ends")?;
    if verdict["usable"] != true {
        let reasons: Vec<&str> = verdict["unreplayable"].as_array().into_iter().chain(verdict["sensitiveReasons"].as_array()).flatten().filter_map(Value::as_str).collect();
        bail!("its turn can't be an evaluation task: {}", reasons.join("; "));
    }
    if let Some(e) = body["error"].as_str() {
        bail!("its snapshot failed: {e}");
    }
    let repo = repo_dir();
    let worktree = tree_paths(&repo, body["workspace"]["commit"].as_str().context("its workspace was not recorded")?).await?;
    let outputs = match body["outputs"]["commit"].as_str() {
        Some(c) => tree_paths(&repo, c).await?,
        None => vec![],
    };
    let mut paths: Vec<(String, String)> = worktree.iter().map(|p| (p.clone(), p.clone())).collect();
    paths.extend(outputs.iter().map(|p| for_patterns_in_outputs(p)));
    let private = private_reasons(state, body["ids"]["project"].as_str(), &paths)?;
    if !private.is_empty() {
        bail!("its turn can't be an evaluation task: {}", private.join("; "));
    }
    let mut in_tree = worktree;
    in_tree.extend(captured_of(&body["workspace"]["captured"])?.empty_folders);
    let hidden = hidden_in(&in_tree);
    if !hidden.is_empty() {
        let shown: Vec<String> = hidden.iter().take(10).map(|h| crate::harness_registry::shown(h)).collect();
        bail!(
            "its workspace's working tree holds what production's sandbox hides from the agent ({}{}), and evaluation can't hide it as production does yet",
            shown.join(", "),
            if hidden.len() > 10 { format!(" and {} more", hidden.len() - 10) } else { String::new() }
        );
    }
    Ok(body)
}

/// A turn's start, for a rollout, once `checked_task` allows it.
pub(crate) async fn start_of(state: &Shared, assignment_id: &str, scratch: &Path) -> Result<Start> {
    let body = checked_task(state, assignment_id).await?;
    let mut start = start_parts(&repo_dir(), &blobs(), assignment_id, &body, scratch).await?;
    start.session = restored_session(state, assignment_id, &body).await?;
    Ok(start)
}

/// A recorded session store's database and its write-ahead log, from its tree.
fn store_db(tree: &Tree) -> (Option<&[u8]>, Option<&[u8]>) {
    let find = |rel: &str| tree.files.iter().find(|f| f.rel == rel && f.mode != "120000").map(|f| tree.bytes(f));
    (find(crate::opencode_store::DB), find(&format!("{}-wal", crate::opencode_store::DB)))
}

/// What MROS's helper reads in a recorded session store (`opencode_store::examine`), never in
/// this process: None when the store has no database yet.
async fn examine_store(tree: &Tree, params: &crate::opencode_store::Params) -> Result<Option<crate::opencode_store::Examined>> {
    match store_db(tree) {
        (Some(db), wal) => Ok(Some(crate::opencode_store::examine(db, wal, params).await?)),
        (None, _) => Ok(None),
    }
}

/// The ticket's session store as the turn began, rewritten for the container (R1's session
/// restore, `opencode_store`): its database by MROS's helper, with R1.0's folder substitutions
/// for this turn, its instruction values re-keyed, its day set so that a new one is announced
/// exactly when production's turn announced one, and its log folded in; its other files with
/// the same substitutions when they are text, here, as plain text. None when none was recorded.
async fn restored_session(state: &Shared, assignment_id: &str, body: &Value) -> Result<Option<(Tree, Vec<String>)>> {
    let Some(commit) = body["session"]["commit"].as_str() else { return Ok(None) };
    let repo = repo_dir();
    if commit_at(&repo, &format!("{}/session", refs_of(assignment_id))).await != commit {
        bail!("the snapshot repository's {}/session is not the commit its signed row names", refs_of(assignment_id));
    }
    let a = state.store.read(|c| crate::engine::verified_assignment(state, c, assignment_id))?;
    let subs = crate::evaluation::Folders::of_assignment(state, &a).substitutions(&crate::evaluation::Folders::container());
    // OpenCode's today: production's in this Mac's zone when the turn began, the container's in
    // UTC now (its image sets no zone).
    let at = a.started_at.or(body["takenAt"].as_i64()).unwrap_or(0);
    let today = crate::opencode_store::Today {
        production: crate::opencode_store::date_string(at, crate::opencode_store::local_offset(at)),
        container: crate::opencode_store::date_string(crate::store::now_ms(), 0),
    };
    let tree = read_tree(&repo, commit, false).await?;
    let params = crate::opencode_store::Params { session: crate::runtimes::opencode::session_of(&a.ticket_id), rewrite: true, substitutions: subs.clone(), today: Some(today) };
    let mut rewritten = examine_store(&tree, &params).await.context("its session store")?.and_then(|x| x.db);
    let db = crate::opencode_store::DB;
    let mut files = vec![];
    for f in &tree.files {
        let bytes = tree.bytes(f);
        if f.rel == db {
            files.push((f.mode.clone(), f.rel.clone(), rewritten.take().context("its session store's database was not rewritten")?));
        } else if f.rel == format!("{db}-wal") || f.rel == format!("{db}-shm") {
            // Folded into the database.
        } else if f.mode == "120000" {
            files.push((f.mode.clone(), f.rel.clone(), bytes.to_vec()));
        } else {
            let bytes = match std::str::from_utf8(bytes) {
                Ok(text) => crate::opencode_store::substitute(text, &subs).into_bytes(),
                Err(_) => bytes.to_vec(),
            };
            files.push((f.mode.clone(), f.rel.clone(), bytes));
        }
    }
    Ok(Some((Tree::from_parts(files), captured_of(&body["session"]["captured"])?.empty_folders)))
}

// ---------- what R1.1's completion checks read (`crate::checks`)

/// One file or link of a commit's tree in MROS's snapshot store.
pub(crate) struct Entry {
    pub mode: String,
    pub id: String,
    pub path: String,
}

/// git on the snapshot store as the checks read it: replace refs are never followed.
fn sgit_read(repo: &Path) -> tokio::process::Command {
    let mut c = sgit(repo);
    c.env("GIT_NO_REPLACE_OBJECTS", "1");
    c
}

fn commit_id(s: &str) -> bool {
    (s.len() == 40 || s.len() == 64) && s.bytes().all(|b| b.is_ascii_hexdigit())
}

/// `commit`'s files and links as MROS's snapshot store holds them. git checked every object
/// there as it came in, so no agent can make the store read otherwise, whatever it does to its
/// workspace's own git afterwards. None when the store doesn't hold `commit`.
pub(crate) async fn entries_of(commit: &str) -> Result<Option<Vec<Entry>>> {
    let repo = repo_dir();
    if !commit_id(commit) {
        bail!("{} is not a commit id", crate::harness_registry::shown(commit));
    }
    if !repo.exists() || run(sgit_read(&repo).args(["cat-file", "-e", &format!("{commit}^{{commit}}")])).await.is_err() {
        return Ok(None);
    }
    let listing = run(sgit_read(&repo).args(["ls-tree", "-r", "-z", "--full-tree", commit])).await?;
    let mut out = vec![];
    for line in listing.split('\0').filter(|l| !l.is_empty()) {
        let (head, path) = line.split_once('\t').context("a malformed tree listing")?;
        let mut f = head.split(' ');
        let (mode, kind, id) = (f.next().unwrap_or_default(), f.next().unwrap_or_default(), f.next().unwrap_or_default());
        // A submodule's entry is a commit, with no file of its own here.
        if kind == "blob" {
            out.push(Entry { mode: mode.to_string(), id: id.to_string(), path: path.to_string() });
        }
    }
    Ok(Some(out))
}

/// The bytes of blobs in the store, in order: None for one larger than `cap`.
pub(crate) async fn blobs_of(ids: &[String], cap: u64) -> Result<Vec<Option<Vec<u8>>>> {
    if ids.is_empty() {
        return Ok(vec![]);
    }
    let repo = repo_dir();
    let listed = ids.iter().map(|i| format!("{i}\n")).collect::<String>();
    let sizes = String::from_utf8(piped(sgit_read(&repo).args(["cat-file", "--batch-check=%(objectname) %(objecttype) %(objectsize)"]), listed.as_bytes()).await?)?;
    let mut small = vec![];
    for (i, line) in sizes.lines().enumerate() {
        let f: Vec<&str> = line.split(' ').collect();
        if f.len() != 3 || f[0] != ids.get(i).map(String::as_str).unwrap_or_default() || f[1] != "blob" {
            bail!("the store has no blob {}", ids.get(i).map(String::as_str).unwrap_or_default());
        }
        if f[2].parse::<u64>().context("a malformed object size")? <= cap {
            small.push(i);
        }
    }
    let mut out = vec![None; ids.len()];
    let wanted = small.iter().map(|i| format!("{}\n", ids[*i])).collect::<String>();
    let data = if small.is_empty() { vec![] } else { piped(sgit_read(&repo).args(["cat-file", "--batch"]), wanted.as_bytes()).await? };
    let mut at = 0usize;
    for i in small {
        let nl = data.get(at..).and_then(|rest| rest.iter().position(|b| *b == b'\n')).context("a malformed object")? + at;
        let header = std::str::from_utf8(&data[at..nl])?;
        let size: usize = header.rsplit(' ').next().and_then(|s| s.parse().ok()).context("a malformed object header")?;
        if !header.starts_with(ids[i].as_str()) || nl + 1 + size > data.len() {
            bail!("git answered {header} for {}", ids[i]);
        }
        out[i] = Some(data[nl + 1..nl + 1 + size].to_vec());
        at = nl + 1 + size + 1;
    }
    Ok(out)
}

/// A blob larger than this in a turn's history is not read by its scan, so the history isn't vouched for.
const HISTORY_BLOB_CAP: u64 = 8 << 20;

/// What a turn's snapshot carries of its workspace's git history, scanned for credentials
/// (R1.4): every blob its refs and HEAD reach. A rollout's container holds that history, and its
/// executor can read it and send it to its provider, so a task's history is vouched for as its
/// working tree is (its verdict). Returns each finding (its rule and path), how many blobs were
/// read, and whether the scan read all of it.
pub(crate) async fn history_findings(assignment_id: &str) -> Result<(Vec<String>, usize, bool)> {
    let repo = repo_dir();
    let base = refs_of(assignment_id);
    let refs = crate::workspaces::run(sgit_read(&repo).args(["for-each-ref", "--format=%(objectname)", &format!("{base}/ws/"), &format!("{base}/HEAD")])).await?;
    let mut tips: Vec<&str> = refs.lines().map(str::trim).filter(|l| commit_id(l)).collect();
    tips.sort();
    tips.dedup();
    if tips.is_empty() {
        return Ok((vec![], 0, true));
    }
    let listed = String::from_utf8(piped(sgit_read(&repo).args(["rev-list", "--objects", "--stdin"]), tips.iter().map(|t| format!("{t}\n")).collect::<String>().as_bytes()).await?)?;
    let objects: Vec<(String, String)> = listed.lines().filter_map(|l| l.split_once(' ').map(|(id, path)| (id.to_string(), path.to_string()))).collect();
    if objects.is_empty() {
        return Ok((vec![], 0, true));
    }
    let checked = String::from_utf8(piped(sgit_read(&repo).args(["cat-file", "--batch-check=%(objectname) %(objecttype)"]), objects.iter().map(|(id, _)| format!("{id}\n")).collect::<String>().as_bytes()).await?)?;
    let blobs: Vec<(String, String)> = objects.iter().zip(checked.lines()).filter(|(_, c)| c.ends_with(" blob")).map(|((id, path), _)| (id.clone(), path.clone())).collect();
    let contents = blobs_of(&blobs.iter().map(|(id, _)| id.clone()).collect::<Vec<_>>(), HISTORY_BLOB_CAP).await?;
    let (mut found, mut budget, mut complete) = (vec![], SCAN_BUDGET, true);
    let mut texts: Vec<(String, String)> = vec![];
    for ((_, path), bytes) in blobs.iter().zip(contents) {
        let Some(bytes) = bytes else {
            complete = false;
            continue;
        };
        if bytes.len() as u64 > budget {
            complete = false;
            break;
        }
        budget -= bytes.len() as u64;
        let text = String::from_utf8_lossy(&bytes).into_owned();
        for f in crate::scan::builtin(&text) {
            found.push(format!("a credential ({}) in its history's {}", f.rule, crate::harness_registry::shown(path)));
        }
        texts.push((path.clone(), text));
    }
    // gitleaks, when it is installed, once over all of it, each finding placed by its line.
    let mut starts = vec![];
    let mut joined = String::new();
    let mut line = 1usize;
    for (path, text) in &texts {
        starts.push((line, path.as_str()));
        joined.push_str(text);
        joined.push('\n');
        line += text.matches('\n').count() + 1;
    }
    for f in crate::scan::gitleaks(&joined).unwrap_or_default() {
        let place = starts.iter().rev().find(|(start, _)| *start <= f.line).map(|(_, p)| *p).unwrap_or("its history");
        found.push(format!("a credential ({}) in its history's {}", f.rule, crate::harness_registry::shown(place)));
    }
    found.sort();
    found.dedup();
    Ok((found, texts.len(), complete))
}

/// Every branch of `workspace` and its commit, fetched into MROS's snapshot store under refs of
/// their own for `key` (git checks each object as it comes in).
pub(crate) async fn fetch_heads(key: &str, workspace: &Path) -> Result<Vec<(String, String)>> {
    let repo = repo_dir();
    ensure_repo(&repo).await?;
    let base = format!("refs/checks/{key}/heads");
    run(sgit(&repo).args(["fetch", "--quiet", "--no-tags", "--no-write-fetch-head", "--no-auto-gc", "--no-recurse-submodules", "--prune"]).arg(workspace).arg(format!("+refs/heads/*:{base}/*")))
        .await
        .context("fetching its branches")?;
    let listed = run(sgit_read(&repo).args(["for-each-ref", "--format=%(refname) %(objectname)", &format!("{base}/")])).await?;
    Ok(listed
        .lines()
        .filter_map(|l| l.split_once(' '))
        .filter_map(|(r, id)| r.strip_prefix(&format!("{base}/")).map(|b| (b.to_string(), id.trim().to_string())))
        .filter(|(_, id)| commit_id(id))
        .collect())
}

/// Writes `bytes` at `rel` under `root` as git's `mode` gives it (a file, an executable, a
/// link), raw: its folders are made as folders and never written through a link
/// (`folders_for`), and whatever is at `rel` first is removed.
pub(crate) fn write_plain(root: &Path, rel: &str, mode: &str, bytes: &[u8]) -> Result<()> {
    write_parts(root, &checked(rel, false)?, mode, bytes)
}

fn write_parts(root: &Path, parts: &[&str], mode: &str, bytes: &[u8]) -> Result<()> {
    let dir = folders_for(root, &parts[..parts.len() - 1])?;
    let path = dir.join(parts[parts.len() - 1]);
    if let Ok(m) = std::fs::symlink_metadata(&path) {
        if m.is_dir() {
            std::fs::remove_dir_all(&path)?;
        } else {
            std::fs::remove_file(&path)?;
        }
    }
    if mode == "120000" {
        std::os::unix::fs::symlink(std::ffi::OsStr::from_bytes(bytes), &path)?;
    } else {
        std::fs::write(&path, bytes)?;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(if mode == "100755" { 0o755 } else { 0o644 }))?;
    }
    Ok(())
}

/// A workspace a rollout handed back (`out/workspace.tar`, as `docker cp` packs
/// `/work/workspace`), written under `dest` as data for MROS's own checks to read (R1.4), as
/// they read a production turn's workspace: its folders, its files (executable or not) and its
/// links, raw and never followed, as `write_tree` writes a snapshot's, its `.git` included.
/// Anything else (a hard link, a device, a path that isn't a plain name), or more than
/// `max_bytes` in `max_entries`, refuses it whole. Returns how many entries it wrote.
pub(crate) fn unpack_returned(tar_path: &Path, dest: &Path, max_bytes: u64, max_entries: usize) -> Result<usize> {
    use std::io::Read as _;
    let file = std::fs::File::open(tar_path).with_context(|| format!("opening {}", tar_path.display()))?;
    let mut archive = tar::Archive::new(std::io::BufReader::new(file));
    std::fs::create_dir_all(dest)?;
    let (mut bytes, mut n) = (0u64, 0usize);
    for e in archive.entries()? {
        let mut e = e?;
        let kind = e.header().entry_type();
        if matches!(kind, tar::EntryType::XGlobalHeader | tar::EntryType::XHeader | tar::EntryType::GNULongName | tar::EntryType::GNULongLink) {
            continue;
        }
        let raw = e.path_bytes().into_owned();
        let path = std::str::from_utf8(&raw).context("a name in the workspace that isn't UTF-8")?.trim_end_matches('/').to_string();
        let rel = match path.strip_prefix("workspace") {
            Some("") => continue,
            Some(r) if r.starts_with('/') => r[1..].to_string(),
            _ => bail!("{} is not in its workspace", crate::harness_registry::shown(&path)),
        };
        n += 1;
        if n > max_entries {
            bail!("its workspace holds more than {max_entries} entries");
        }
        let parts = checked(&rel, true)?;
        // What could point git at another repository on this Mac when the checks read its
        // branches: a link inside a `.git`, or its `commondir`, `gitdir` or alternates. Left out.
        let in_git = parts.iter().position(|p| p.eq_ignore_ascii_case(".git"));
        if let Some(at) = in_git {
            let inside = &parts[at + 1..];
            let pointer = matches!(inside, [f] if f.eq_ignore_ascii_case("commondir") || f.eq_ignore_ascii_case("gitdir"))
                || matches!(inside, [o, i, f] if o.eq_ignore_ascii_case("objects") && i.eq_ignore_ascii_case("info") && (f.eq_ignore_ascii_case("alternates") || f.eq_ignore_ascii_case("http-alternates")));
            if pointer || (kind == tar::EntryType::Symlink && !inside.is_empty()) {
                continue;
            }
        }
        match kind {
            tar::EntryType::Directory => {
                folders_for(dest, &parts)?;
            }
            tar::EntryType::Regular | tar::EntryType::Continuous => {
                let size = e.header().size()?;
                bytes = bytes.saturating_add(size);
                if bytes > max_bytes {
                    bail!("its workspace is more than {} MB", max_bytes >> 20);
                }
                let mut buf = Vec::with_capacity(size as usize);
                e.read_to_end(&mut buf)?;
                let executable = e.header().mode()? & 0o111 != 0;
                write_parts(dest, &parts, if executable { "100755" } else { "100644" }, &buf)?;
            }
            tar::EntryType::Symlink => {
                let target = e.link_name_bytes().context("a link with no target")?.into_owned();
                write_parts(dest, &parts, "120000", &target)?;
            }
            other => bail!("{} is a {other:?}, which MROS doesn't read a workspace's entries as", crate::harness_registry::shown(&rel)),
        }
    }
    Ok(n)
}

fn captured_of(v: &Value) -> Result<Captured> {
    serde_json::from_value(v.clone()).context("a snapshot's tree record")
}

/// Rebuilds an assignment's workspace as its turn started, at `dest` (made new): the same
/// files, links, folders and modes, and for a clone the same refs, history, index, HEAD and
/// sparse checkout. Checked against the signed row and the snapshot's refs. For evaluation,
/// R1 writes the same into the rollout's tar instead of a folder on the Mac.
pub async fn materialize(state: &Shared, assignment_id: &str, dest: &Path) -> Result<Value> {
    let body = snapshot_of(state, assignment_id)?.context("this assignment predates turn recording: it has no snapshot")?;
    materialize_body(&repo_dir(), assignment_id, &body, dest).await
}

async fn materialize_body(repo: &Path, assignment_id: &str, body: &Value, dest: &Path) -> Result<Value> {
    if let Some(e) = body["error"].as_str() {
        bail!("its snapshot failed: {e}");
    }
    let ws = &body["workspace"];
    let commit = ws["commit"].as_str().context("its workspace was not recorded")?;
    let base = refs_of(assignment_id);
    let at_ref = run(sgit(repo).args(["rev-parse", "--verify", "--quiet", &format!("{base}/worktree^{{commit}}")])).await.map(|s| s.trim().to_string()).unwrap_or_default();
    if at_ref != commit {
        bail!("the snapshot repository's {base}/worktree is not the commit its signed row names");
    }
    if dest.exists() {
        bail!("{} exists", dest.display());
    }
    std::fs::create_dir_all(dest)?;
    let git_state: Option<GitState> = if ws["git"].is_object() { Some(serde_json::from_value(ws["git"].clone())?) } else { None };
    if let Some(g) = &git_state {
        // Its objects first: the refs its .git will name, and its history.
        run(git(dest.parent().unwrap_or(Path::new("/"))).args(["init", "--quiet", "--template="]).arg(dest)).await?;
        run(git(dest).args(["-c", "core.logAllRefUpdates=false", "fetch", "--quiet", "--no-tags", "--no-write-fetch-head", "--no-auto-gc"]).arg(repo).arg(format!("+{base}/*:refs/mros-snapshot/*"))).await?;
        let meta_at = run(sgit(repo).args(["rev-parse", "--verify", "--quiet", &format!("{base}/git^{{commit}}")])).await.map(|s| s.trim().to_string()).unwrap_or_default();
        if meta_at != g.meta_commit {
            bail!("the snapshot repository's {base}/git is not the commit its signed row names");
        }
    }
    let captured = captured_of(&ws["captured"])?;
    let files = write_tree(repo, commit, dest, false).await?;
    for f in &captured.empty_folders {
        folders_for(dest, &checked(f, false)?)?;
    }
    if let Some(g) = &git_state {
        // Then its .git's own files over what `init` made: HEAD, config, index, refs.
        let dot = dest.join(".git");
        write_tree(repo, &g.meta_commit, &dot, true).await?;
        for f in &g.meta.empty_folders {
            folders_for(&dot, &checked(f, true)?)?;
        }
        let temporary = dot.join("refs").join("mros-snapshot");
        if std::fs::symlink_metadata(&temporary).is_ok_and(|m| m.is_dir()) {
            std::fs::remove_dir_all(&temporary)?;
        }
        let objects = dot.join("objects");
        if !objects.is_dir() {
            bail!("the rebuilt .git has no objects");
        }
    }
    Ok(json!({ "files": files, "emptyFolders": captured.empty_folders.len(), "git": git_state.is_some() }))
}

#[cfg(test)]
mod tests {
    /// I1.1b: an answer the store couldn't record is noted in a file beside it, and counted from
    /// there, so a restart doesn't make its turn look replayable.
    #[test]
    fn unrecorded_answers_are_counted_from_a_file_that_outlives_a_restart() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("observations-lost.jsonl");
        assert!(super::lost_in(&file).is_empty(), "none noted, none counted");
        super::note_lost_in(&file, "as_1");
        super::note_lost_in(&file, "as_2");
        super::note_lost_in(&file, "as_1");
        let counted = super::lost_in(&file);
        assert_eq!((counted.get("as_1"), counted.get("as_2")), (Some(&2), Some(&1)));
        // A later process reads the same file: nothing held in memory.
        let again = super::lost_in(&dir.path().join("observations-lost.jsonl"));
        assert_eq!(again, counted);
    }

    use super::*;

    fn sh(dir: &Path, script: &str) -> String {
        let out = std::process::Command::new("/bin/sh")
            .args(["-c", script])
            .current_dir(dir)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_AUTHOR_NAME", "t")
            .env("GIT_AUTHOR_EMAIL", "t@t.invalid")
            .env("GIT_COMMITTER_NAME", "t")
            .env("GIT_COMMITTER_EMAIL", "t@t.invalid")
            // The test's own `git status` refreshes no index.
            .env("GIT_OPTIONAL_LOCKS", "0")
            .output()
            .unwrap();
        assert!(out.status.success(), "{script}: {}", String::from_utf8_lossy(&out.stderr));
        String::from_utf8_lossy(&out.stdout).into_owned()
    }

    /// Every file, link and folder under `root` but `.git`'s objects: kind, mode bits, bytes,
    /// link target.
    fn inventory(root: &Path) -> BTreeMap<String, String> {
        let mut out = BTreeMap::new();
        let mut stack = vec![(root.to_path_buf(), String::new())];
        while let Some((dir, rel)) = stack.pop() {
            for e in std::fs::read_dir(&dir).unwrap() {
                let e = e.unwrap();
                let name = e.file_name().to_string_lossy().into_owned();
                let r = if rel.is_empty() { name.clone() } else { format!("{rel}/{name}") };
                if r == ".git/objects" || r == ".git/index" {
                    continue;
                }
                let m = std::fs::symlink_metadata(e.path()).unwrap();
                if m.file_type().is_symlink() {
                    out.insert(r, format!("link {}", std::fs::read_link(e.path()).unwrap().display()));
                } else if m.is_dir() {
                    out.insert(r.clone(), "folder".into());
                    stack.push((e.path(), r));
                } else {
                    let exec = m.permissions().mode() & 0o111 != 0;
                    out.insert(r, format!("file exec={exec} {}", crate::gateway::sha256_hex(&std::fs::read(e.path()).unwrap())));
                }
            }
        }
        out
    }

    fn git_view(ws: &Path) -> String {
        sh(ws, "git status --porcelain=v2 --branch --untracked-files=all --ignored; echo ---; git diff --no-ext-diff --no-textconv; echo ---; git diff --cached --no-ext-diff --no-textconv; echo ---; git log --all --format='%H %s %D'; echo ---; git rev-parse HEAD; git symbolic-ref -q HEAD; echo ---; git sparse-checkout list; git ls-files --stage")
    }

    /// The round trip on everything a workspace can hold: the rebuilt workspace has the same
    /// files, bytes, modes, links and folders, and the same git state, and the capture changed
    /// nothing.
    #[tokio::test]
    async fn a_workspace_snapshot_rebuilds_the_same_workspace_and_changes_nothing() {
        let tmp = tempfile::tempdir().unwrap();
        let ws = tmp.path().join("ws");
        std::fs::create_dir_all(&ws).unwrap();
        sh(&ws, concat!(
            "git init -q --template= . && git checkout -q -b main && ",
            "printf '* text=auto\\n' > .gitattributes && printf 'one\\r\\ntwo\\r\\n' > crlf.txt && ",
            "printf 'a\\n' > both.txt && printf 'gone\\n' > gone.txt && printf 'hidden\\n' > AGENTS.md && ",
            "mkdir -p sub && printf '#!/bin/sh\\necho hi\\n' > sub/tool.sh && chmod +x sub/tool.sh && ",
            "git add -A && git commit -qm first && git branch second && ",
            "git sparse-checkout set --no-cone '/*' '!AGENTS.md' && ",
            "printf 'b\\n' >> both.txt && git add both.txt && printf 'c\\n' >> both.txt && rm gone.txt && ",
            "printf 'new\\n' > untracked.txt && printf 'ignored.log\\n' > .gitignore && printf 'x\\n' > ignored.log && ",
            "ln -s /Users/someone/outside link && mkdir -p empty/inner && printf 'y\\r\\n' > crlf-new.txt",
        ));
        assert!(!ws.join("AGENTS.md").exists(), "the sparse checkout hides it");
        let before = (inventory(&ws), std::fs::read(ws.join(".git/index")).unwrap(), git_view(&ws));
        let mtimes = |p: &Path| std::fs::symlink_metadata(p).unwrap().mtime_nsec();
        let mtimes_before: Vec<i64> = ["crlf.txt", "both.txt", "untracked.txt", ".git/index"].iter().map(|f| mtimes(&ws.join(f))).collect();

        let repo = tmp.path().join("snap.git");
        ensure_repo(&repo).await.unwrap();
        let mut cache = BTreeMap::new();
        let limits = LIMITS;
        // As `capture` does it: the clone's git state, then its tree.
        let g = capture_git(&repo, &ws, "as_1", limits, &mut cache).await.unwrap().unwrap();
        let tree = capture_tree(&repo, &ws, &[".git"], limits, &mut cache, "workspace").await.unwrap().unwrap();
        let head = g.head.clone();
        let commit = commit_once(&repo, &tree.tree, head.as_deref(), "ws", "refs/snapshots/as_1/worktree").await.unwrap();
        assert_eq!(tree.empty_folders, vec!["empty/inner".to_string()]);
        assert!(commit_once(&repo, &tree.tree, None, "again", "refs/snapshots/as_1/worktree").await.is_err(), "written once");

        // The capture changed nothing in the workspace.
        assert_eq!((inventory(&ws), std::fs::read(ws.join(".git/index")).unwrap(), git_view(&ws)), before.clone());
        let mtimes_after: Vec<i64> = ["crlf.txt", "both.txt", "untracked.txt", ".git/index"].iter().map(|f| mtimes(&ws.join(f))).collect();
        assert_eq!(mtimes_before, mtimes_after);

        // The turn goes on and changes it all; the snapshot still rebuilds its start.
        sh(&ws, "printf 'later\\n' > later.txt && git add -A && git commit -qm later && rm -rf empty sub");
        assert_eq!((g.branch.as_deref(), g.refs), (Some("refs/heads/main"), 2));
        let body = json!({ "workspace": { "kind": "clone", "captured": tree, "commit": commit, "git": g } });
        let dest = tmp.path().join("rebuilt");
        materialize_body(&repo, "as_1", &body, &dest).await.unwrap();
        // Everything but .git's objects: the worktree and .git's own files (HEAD, config, refs,
        // reflogs, sparse checkout), nothing missing and nothing extra.
        assert_eq!(inventory(&dest), before.0);
        assert_eq!(std::fs::read(dest.join("crlf.txt")).unwrap(), b"one\r\ntwo\r\n", "bytes as they were, CRLF and all");
        assert_eq!(std::fs::read(dest.join(".git/index")).unwrap(), before.1, "the index, byte for byte");
        assert_eq!(git_view(&dest), before.2, "the same git state: status, diffs, history, HEAD, sparse checkout");
    }

    /// A rollout's workspace is the same rebuild as `materialize`'s. Written into its tar from the
    /// snapshot (never checked out on the Mac), and unpacked here only to compare, it has the same
    /// files, bytes, modes, links and folders, the same `.git` files, index and git state, and
    /// exactly the objects the workspace's `.git` held: none of the snapshot's own (its tree, its
    /// `.git` files, its outputs).
    #[tokio::test]
    async fn a_rollouts_workspace_is_the_same_rebuild_as_materialize() {
        let tmp = tempfile::tempdir().unwrap();
        let ws = tmp.path().join("ws");
        std::fs::create_dir_all(&ws).unwrap();
        sh(&ws, concat!(
            "git init -q --template= . && git checkout -q -b main && ",
            "printf '* text=auto\\n' > .gitattributes && printf 'one\\r\\ntwo\\r\\n' > crlf.txt && ",
            "printf 'a\\n' > both.txt && printf 'gone\\n' > gone.txt && printf 'hidden\\n' > AGENTS.md && ",
            "mkdir -p sub && printf '#!/bin/sh\\necho hi\\n' > sub/tool.sh && chmod +x sub/tool.sh && ",
            "git add -A && git commit -qm first && git branch second && ",
            "printf 'kept aside\\n' > stashed.txt && git add stashed.txt && git stash -q && ",
            "git sparse-checkout set --no-cone '/*' '!AGENTS.md' && ",
            "printf 'b\\n' >> both.txt && git add both.txt && printf 'c\\n' >> both.txt && rm gone.txt && ",
            "printf 'new\\n' > untracked.txt && printf 'ignored.log\\n' > .gitignore && printf 'x\\n' > ignored.log && ",
            "ln -s /Users/someone/outside link && mkdir -p empty/inner && printf 'y\\r\\n' > crlf-new.txt",
        ));
        let objects = |dir: &Path| sh(dir, "git cat-file --batch-all-objects --batch-check='%(objectname) %(objecttype)'");
        let before = (inventory(&ws), std::fs::read(ws.join(".git/index")).unwrap(), git_view(&ws), objects(&ws));
        assert!(before.3.lines().count() > 10, "{}", before.3);

        let repo = tmp.path().join("snap.git");
        ensure_repo(&repo).await.unwrap();
        let mut cache = BTreeMap::new();
        let g = capture_git(&repo, &ws, "as_1", LIMITS, &mut cache).await.unwrap().unwrap();
        let tree = capture_tree(&repo, &ws, &[".git"], LIMITS, &mut cache, "workspace").await.unwrap().unwrap();
        let commit = commit_once(&repo, &tree.tree, g.head.as_deref(), "ws", "refs/snapshots/as_1/worktree").await.unwrap();
        let out = tmp.path().join("outputs");
        std::fs::create_dir_all(out.join("run_1/artifacts")).unwrap();
        std::fs::write(out.join("run_1/log.txt"), "a log only the outputs hold\n").unwrap();
        let o = capture_tree(&repo, &out, &[], LIMITS, &mut cache, "outputs").await.unwrap().unwrap();
        let o_commit = commit_once(&repo, &o.tree, None, "outputs", "refs/snapshots/as_1/outputs").await.unwrap();
        let blobs = Blobs(tmp.path().join("blobs"));
        let sha = blobs.put(b"{\"input\": 1}\n").unwrap();
        let body = json!({
            "workspace": { "kind": "clone", "captured": tree, "commit": commit, "git": g },
            "outputs": { "captured": o, "commit": o_commit }, "input": { "sha256": sha, "bytes": 13 }, "takenAt": 1_700_000_000_000i64,
        });
        let start = start_parts(&repo, &blobs, "as_1", &body, &tmp.path().join("objects")).await.unwrap();
        assert_eq!(start.input, b"{\"input\": 1}\n");
        let (outputs, empty) = start.outputs.as_ref().unwrap();
        assert_eq!((outputs.files.iter().map(|f| f.rel.as_str()).collect::<Vec<_>>(), empty.clone()), (vec!["run_1/log.txt"], vec!["run_1/artifacts".to_string()]));

        let tar_path = tmp.path().join("workspace.tar");
        crate::evaluation::workspace_tar(&tar_path, &start).unwrap();
        let unpacked = tmp.path().join("unpacked");
        tar::Archive::new(std::fs::File::open(&tar_path).unwrap()).unpack(&unpacked).unwrap();
        let rollout = unpacked.join("workspace");
        let materialized = tmp.path().join("materialized");
        materialize_body(&repo, "as_1", &body, &materialized).await.unwrap();
        assert_eq!(inventory(&rollout), before.0, "the same files, modes, links and folders, and .git's own files");
        assert_eq!(inventory(&rollout), inventory(&materialized), "as materialize rebuilds it");
        assert_eq!(std::fs::read(rollout.join(".git/index")).unwrap(), before.1, "the index, byte for byte");
        assert_eq!(git_view(&rollout), before.2, "the same git state: status, diffs, history, HEAD, sparse checkout");
        assert_eq!(objects(&rollout), before.3, "exactly the workspace's objects, none of the snapshot's own");
        let stashes = sh(&ws, "git stash list --format='%H %s'");
        assert!(stashes.contains("WIP on main"), "{stashes}");
        assert_eq!(sh(&rollout, "git stash list --format='%H %s'"), stashes, "its stash too");
        sh(&rollout, "git fsck --no-progress --strict");
    }

    #[test]
    fn what_production_hides_in_a_workspace_is_found_in_any_case() {
        let paths: Vec<String> = ["data.csv", "AGENTS.md", "docs/claude.MD", ".Claude/settings.json", ".opencode", "opencode.json", "OpenCode.jsonc", ".mcp.json", "src/agents.local.md/x.txt", "notes/agents.md.bak", ".claudeignore", "sub/opencode.json"].map(String::from).to_vec();
        assert_eq!(hidden_in(&paths), vec![".Claude/", ".mcp.json", ".opencode/", "AGENTS.md", "OpenCode.jsonc", "docs/claude.MD", "opencode.json", "src/agents.local.md"]);
        assert!(hidden_in(&["src/train.py".to_string(), ".git/config".to_string()]).is_empty());
    }

    #[tokio::test]
    async fn the_runs_copies_keep_their_files_but_their_own_git_and_limits_are_reasons() {
        let tmp = tempfile::tempdir().unwrap();
        let out = tmp.path().join("outputs");
        std::fs::create_dir_all(out.join("run_1/src/.git")).unwrap();
        std::fs::write(out.join("run_1/src/train.py"), "print(1)\n").unwrap();
        std::fs::write(out.join("run_1/src/.git/HEAD"), "ref: refs/heads/x\n").unwrap();
        std::fs::create_dir_all(out.join("run_1/artifacts")).unwrap();
        let repo = tmp.path().join("snap.git");
        ensure_repo(&repo).await.unwrap();
        let mut cache = BTreeMap::new();
        let t = capture_tree(&repo, &out, &[], LIMITS, &mut cache, "outputs").await.unwrap().unwrap();
        assert_eq!((t.files, t.repositories.clone(), t.empty_folders.clone()), (1, vec!["run_1/src".to_string()], vec!["run_1/artifacts".to_string()]));
        assert!(t.left_out.iter().any(|l| l.path == "run_1/src/.git"), "{:?}", t.left_out);
        let small = Limits { tree_bytes: 4, ..LIMITS };
        assert!(capture_tree(&repo, &out, &[], small, &mut cache, "outputs").await.unwrap().unwrap_err().contains("larger than"));
        let few = Limits { tree_entries: 2, ..LIMITS };
        assert!(capture_tree(&repo, &out, &[], few, &mut cache, "outputs").await.unwrap().unwrap_err().contains("more than 2"));
    }

    #[tokio::test]
    async fn an_unchanged_file_is_not_hashed_again_and_a_rewrite_is() {
        let tmp = tempfile::tempdir().unwrap();
        let ws = tmp.path().join("ws");
        std::fs::create_dir_all(&ws).unwrap();
        std::fs::write(ws.join("a.txt"), "one\n").unwrap();
        let repo = tmp.path().join("snap.git");
        ensure_repo(&repo).await.unwrap();
        let mut cache = BTreeMap::new();
        let first = capture_tree(&repo, &ws, &[], LIMITS, &mut cache, "workspace").await.unwrap().unwrap();
        assert_eq!(cache.len(), 1);
        // A rewrite that keeps the size and the modification time still shows (its change time moves).
        let mtime = std::fs::metadata(ws.join("a.txt")).unwrap().modified().unwrap();
        std::fs::write(ws.join("a.txt"), "two\n").unwrap();
        std::fs::File::options().write(true).open(ws.join("a.txt")).unwrap().set_modified(mtime).unwrap();
        let second = capture_tree(&repo, &ws, &[], LIMITS, &mut cache, "workspace").await.unwrap().unwrap();
        assert_ne!(first.tree, second.tree, "the rewrite is recorded");
    }

    #[test]
    fn private_patterns_read_as_gitignore_does() {
        assert!(covered("*.key", "secrets/server.key") && covered("*.key", "server.key"));
        assert!(!covered("*.key", "server.keys"));
        assert!(covered("data/private/", "data/private/patients.csv") && !covered("data/private/", "data/private"), "a folder pattern covers what is in it");
        assert!(covered("data/private", "data/private/patients.csv"), "a matching folder covers its contents");
        assert!(covered("/notes.txt", "notes.txt") && !covered("/notes.txt", "sub/notes.txt"), "a leading / anchors to the top");
        assert!(covered("data/**/raw.csv", "data/a/b/raw.csv") && covered("data/**/raw.csv", "data/raw.csv"));
        assert!(covered("p?tients.csv", "data/patients.csv") && !covered("data/*.csv", "data/sub/x.csv"));
    }

    #[test]
    fn recorded_rows_hold_none_of_mros_own_signatures_or_keys() {
        let mut rows = json!({ "experiments": [ { "id": "exp_1", "envKeysSig": "ab12", "originSig": "cd34", "origin": { "ticket": "tk_1", "key": "ef56" }, "hypothesis": "h" } ], "runs": [ { "id": "run_1", "metrics": { "loss": 1 } } ] });
        without_mros_keys(&mut rows);
        assert_eq!(rows, json!({ "experiments": [ { "id": "exp_1", "origin": { "ticket": "tk_1" }, "hypothesis": "h" } ], "runs": [ { "id": "run_1", "metrics": { "loss": 1 } } ] }));
    }

    #[test]
    fn a_runs_copy_is_matched_as_the_projects_own_files() {
        assert_eq!(for_patterns_in_outputs("run_1/src/data/private/x.csv").1, "data/private/x.csv");
        assert!(covered("data/private/", &for_patterns_in_outputs("run_1/src/data/private/x.csv").1));
        assert_eq!(for_patterns_in_outputs("run_1/artifacts/src/y.txt").1, "run_1/artifacts/src/y.txt", "an artifact is not the project's");
        assert!(for_patterns_in_outputs("run_1/src/a.csv").0.contains("outputs"));
    }

    #[test]
    fn a_turn_reached_outside_only_through_an_allowed_connection() {
        let events = vec![
            ("egress-refused".to_string(), json!({ "host": "example.com" })),
            ("egress-summary".to_string(), json!({ "host": "example.com", "allowed": false, "count": 9 })),
            ("egress".to_string(), json!({ "host": "pypi.org" })),
            ("egress-summary".to_string(), json!({ "host": "files.pythonhosted.org", "allowed": true, "count": 3 })),
        ];
        assert_eq!(egress_hosts(&events), vec!["files.pythonhosted.org".to_string(), "pypi.org".to_string()]);
        assert!(egress_hosts(&events[..2]).is_empty(), "refused connections reached nothing");
    }

    #[test]
    fn snapshot_paths_are_plain_names() {
        for bad in ["../x", "a/../b", "/abs", "a//b", ".git/config", "a/.GIT/x"] {
            assert!(checked(bad, false).is_err(), "{bad}");
        }
        assert!(checked("refs/heads/main", true).is_ok());
        assert!(checked("a/b.txt", false).is_ok());
    }

    #[test]
    fn a_returned_workspace_is_written_as_data_without_what_could_point_git_elsewhere() {
        let tmp = tempfile::tempdir().unwrap();
        let tar_path = tmp.path().join("workspace.tar");
        let mut b = tar::Builder::new(std::fs::File::create(&tar_path).unwrap());
        let file = |b: &mut tar::Builder<std::fs::File>, path: &str, bytes: &[u8], mode: u32| {
            let mut h = tar::Header::new_gnu();
            h.set_entry_type(tar::EntryType::Regular);
            h.set_mode(mode);
            h.set_size(bytes.len() as u64);
            b.append_data(&mut h, path, bytes).unwrap();
        };
        let link = |b: &mut tar::Builder<std::fs::File>, path: &str, target: &str| {
            let mut h = tar::Header::new_gnu();
            h.set_entry_type(tar::EntryType::Symlink);
            h.set_size(0);
            b.append_link(&mut h, path, target).unwrap();
        };
        file(&mut b, "workspace/notes.txt", b"notes\n", 0o644);
        file(&mut b, "workspace/run.sh", b"#!/bin/sh\n", 0o755);
        link(&mut b, "workspace/latest", "notes.txt");
        file(&mut b, "workspace/.git/HEAD", b"ref: refs/heads/main\n", 0o644);
        file(&mut b, "workspace/.git/commondir", b"/Users/someone/other/.git\n", 0o644);
        file(&mut b, "workspace/.git/objects/info/alternates", b"/Users/someone/other/.git/objects\n", 0o644);
        link(&mut b, "workspace/.git/refs/heads/main", "/Users/someone/other/.git/refs/heads/main");
        file(&mut b, "workspace/sub/.git/gitdir", b"/elsewhere\n", 0o644);
        b.finish().unwrap();
        drop(b);
        let dest = tmp.path().join("out");
        unpack_returned(&tar_path, &dest, 1 << 20, 100).unwrap();
        assert_eq!(std::fs::read_to_string(dest.join("notes.txt")).unwrap(), "notes\n");
        assert!(std::fs::metadata(dest.join("run.sh")).unwrap().permissions().mode() & 0o111 != 0);
        assert_eq!(std::fs::read_link(dest.join("latest")).unwrap(), Path::new("notes.txt"), "a link in its working tree stays a link, never followed");
        assert!(dest.join(".git/HEAD").is_file());
        for gone in [".git/commondir", ".git/objects/info/alternates", ".git/refs/heads/main", "sub/.git/gitdir"] {
            assert!(std::fs::symlink_metadata(dest.join(gone)).is_err(), "{gone} is left out");
        }
        // A hard link, a path out of it, or more than its limits refuses it whole.
        for (bad, why) in [("hard", "a hard link"), ("escape", "a path out of it"), ("big", "past its limits")] {
            let p = tmp.path().join(format!("{bad}.tar"));
            let mut b = tar::Builder::new(std::fs::File::create(&p).unwrap());
            match bad {
                "hard" => {
                    let mut h = tar::Header::new_gnu();
                    h.set_entry_type(tar::EntryType::Link);
                    h.set_size(0);
                    b.append_link(&mut h, "workspace/x", "workspace/notes.txt").unwrap();
                }
                "escape" => {
                    let mut h = tar::Header::new_gnu();
                    h.set_entry_type(tar::EntryType::Regular);
                    h.set_size(1);
                    h.set_path("other/x").unwrap();
                    h.set_cksum();
                    b.append(&h, &b"x"[..]).unwrap();
                }
                _ => file(&mut b, "workspace/big.bin", &vec![0u8; 4096], 0o644),
            }
            b.finish().unwrap();
            drop(b);
            assert!(unpack_returned(&p, &tmp.path().join(format!("{bad}-out")), 1024, 100).is_err(), "{why}");
        }
    }
}

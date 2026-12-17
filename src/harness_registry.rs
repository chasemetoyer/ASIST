//! The harness registry (H2): every harness MROS has seen, as an immutable version in its
//! own format (`mros-harness/1`), apart from where it was seen and how it scored.
//!
//! - A **version** is a manifest of components (role, path, SHA-256, size). Their bytes are
//!   stored once each under their hash (`<data>/harness-blobs/<sha256>`), and the version's
//!   digest is the SHA-256 of its canonical manifest, so equal files are one version however
//!   often they are seen. A version is its regular files and their bytes: empty folders and
//!   file modes are not part of it. No UPDATE or DELETE exists for versions.
//! - An **origin** is one sighting: a refinement run's task, mode and stage, whether
//!   Harness² accepted the proposal and the sweep adopted it, and what it was built on.
//! - **Statuses** (draft, evaluated, rejected; approval comes with H3) and **evaluations**
//!   (raw scores with their sample size, never a verdict) are only ever appended.
//!
//! Every row is signed (see `integrity`): a row changed outside MROS no longer verifies,
//! and is shown as such and ignored as evidence. Harness²'s OpenCode tree is one runtime
//! layout, mapped by `from_opencode_tree` and `to_opencode_tree`, not the registry's format.
//!
//! A refinement run's archives are read here in memory and never unpacked: only regular
//! files with plain names, within size limits, and each stored under its hash.
use crate::approvals::canonical;
use crate::gateway::sha256_hex;
use crate::integrity;
use crate::secrets::SecretStore;
use crate::server::Shared;
use crate::store::{new_id, now_ms, EventIds, HarnessEvaluation, HarnessImport, HarnessOrigin, HarnessStatus, HarnessVersion, Run, Store};
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

pub const FORMAT: &str = "mros-harness/1";
/// What a component is for, whatever runtime renders it.
pub const ROLES: &[&str] = &["system-prompt", "guardrails", "memory", "tool-guidance", "skill", "script", "plugin", "subagent", "other"];

/// Harness²'s always-on files (`OPENCODE_SURFACE`): tree path, role, registry path.
const OPENCODE_FILES: &[(&str, &str, &str)] = &[
    ("systemprompt.md", "system-prompt", "system-prompt.md"),
    ("guardrails.md", "guardrails", "guardrails.md"),
    ("LongTermMEMORY.md", "memory", "memory.md"),
    ("tool_descriptions/tool_guidance.md", "tool-guidance", "tool-guidance.md"),
];
/// Its folders, README stubs included: tree prefix, role, registry prefix.
const OPENCODE_FOLDERS: &[(&str, &str, &str)] = &[
    ("skills/", "skill", "skills/"),
    ("scripts/", "script", "scripts/"),
    ("plugin/", "plugin", "plugins/"),
    ("sub_agents/", "subagent", "subagents/"),
];
/// Any other file keeps its tree path under here, so the tree comes back byte for byte.
const OTHER_PREFIX: &str = "other/opencode/";

const MAX_FILE_BYTES: u64 = 1 << 20;
const MAX_TREE_BYTES: u64 = 8 << 20;
const MAX_TREE_FILES: usize = 500;
const MAX_DOCUMENT_BYTES: u64 = 8 << 20;
const MAX_ENTRIES: usize = 250_000;
const MAX_PATH_CHARS: usize = 300;
const MAX_DEPTH: usize = 8;
const MAX_DIFF_CHARS: usize = 400_000;

/// A runtime layout's files: path → bytes.
pub type Tree = BTreeMap<String, Vec<u8>>;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Component {
    pub role: String,
    pub path: String,
    pub sha256: String,
    pub bytes: u64,
}

// ---------- the format

/// A version's manifest. Only what the harness is goes in (its components and settings), so
/// equal files are one version whichever run, model or runtime they were seen with.
pub fn manifest(components: &[Component]) -> Value {
    let mut sorted = components.to_vec();
    sorted.sort_by(|a, b| a.path.cmp(&b.path));
    json!({ "schema": FORMAT, "components": sorted, "settings": {} })
}

/// The same with settings (`settings.skills` is the only one so far, from `skill-equip`).
pub fn manifest_with(components: &[Component], settings: Value) -> Value {
    let mut m = manifest(components);
    m["settings"] = settings;
    m
}

pub fn digest(manifest: &Value) -> String {
    sha256_hex(canonical(manifest).as_bytes())
}

pub fn components_of(manifest: &Value) -> Result<Vec<Component>> {
    if manifest["schema"] != FORMAT {
        bail!("not an {FORMAT} manifest");
    }
    let components: Vec<Component> = serde_json::from_value(manifest["components"].clone())?;
    for c in &components {
        if !ROLES.contains(&c.role.as_str()) {
            bail!("{}: unknown role {}", shown(&c.path), shown(&c.role));
        }
        valid_path(&c.path)?;
    }
    Ok(components)
}

/// Untrusted text as it may be shown: plain names as they are, anything else escaped; cut.
pub(crate) fn shown(text: &str) -> String {
    let plain = text.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-/ ".contains(&b));
    let text = if plain { text.to_string() } else { format!("{text:?}") };
    if text.chars().count() > 120 { format!("{}…", text.chars().take(120).collect::<String>()) } else { text }
}

/// The paths a version may hold. Later steps write versions out as files (H3 renders one for
/// an agent, H4 hands one to the sweep), so a name that could leave its folder, hide behind
/// a leading dot or need escaping is refused when the tree is imported.
pub fn valid_path(path: &str) -> Result<()> {
    let parts: Vec<&str> = path.split('/').collect();
    let plain = |p: &&str| !p.is_empty() && p.len() <= 128 && !p.starts_with('.') && p.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'));
    if path.len() > MAX_PATH_CHARS || parts.len() > MAX_DEPTH || !parts.iter().all(plain) {
        bail!("{} is not an accepted file path", shown(path));
    }
    Ok(())
}

fn opencode_to_registry(path: &str) -> (&'static str, String) {
    if let Some((_, role, registry)) = OPENCODE_FILES.iter().find(|(tree, _, _)| *tree == path) {
        return (role, registry.to_string());
    }
    for (prefix, role, registry) in OPENCODE_FOLDERS {
        if let Some(rest) = path.strip_prefix(prefix) {
            return (role, format!("{registry}{rest}"));
        }
    }
    ("other", format!("{OTHER_PREFIX}{path}"))
}

/// The role of each OpenCode tree path, as data, for the refinement driver's adoption step:
/// it checks what a candidate changed without a copy of this mapping of its own (`improve`).
pub fn opencode_layout() -> Value {
    json!({
        "files": OPENCODE_FILES.iter().map(|(tree, role, _)| json!([tree, role])).collect::<Vec<_>>(),
        "folders": OPENCODE_FOLDERS.iter().map(|(prefix, role, _)| json!([prefix, role])).collect::<Vec<_>>(),
        "other": "other",
    })
}

fn registry_to_opencode(c: &Component) -> Result<String> {
    if let Some((tree, _, _)) = OPENCODE_FILES.iter().find(|(_, role, registry)| *registry == c.path && *role == c.role) {
        return Ok(tree.to_string());
    }
    for (prefix, role, registry) in OPENCODE_FOLDERS {
        if let Some(rest) = c.path.strip_prefix(registry).filter(|_| *role == c.role) {
            return Ok(format!("{prefix}{rest}"));
        }
    }
    match c.path.strip_prefix(OTHER_PREFIX).filter(|_| c.role == "other") {
        Some(rest) => Ok(rest.to_string()),
        None => bail!("{} ({}) has no place in an OpenCode tree", shown(&c.path), c.role),
    }
}

/// Harness²'s OpenCode tree as registry components, in path order, each with its bytes.
pub fn from_opencode_tree(tree: &Tree) -> Result<Vec<(Component, Vec<u8>)>> {
    let mut lower = BTreeSet::new();
    let mut out = vec![];
    for (path, bytes) in tree {
        valid_path(path)?;
        if !lower.insert(path.to_ascii_lowercase()) {
            bail!("{} appears twice (ignoring case)", shown(path));
        }
        let (role, registry_path) = opencode_to_registry(path);
        out.push((Component { role: role.into(), path: registry_path, sha256: sha256_hex(bytes), bytes: bytes.len() as u64 }, bytes.clone()));
    }
    out.sort_by(|a, b| a.0.path.cmp(&b.0.path));
    Ok(out)
}

/// A version as Harness²'s OpenCode tree, byte for byte; every blob is checked against the
/// manifest on the way.
pub fn to_opencode_tree(manifest: &Value, blob: impl Fn(&str) -> Result<Vec<u8>>) -> Result<Tree> {
    let mut tree = Tree::new();
    let mut lower = BTreeSet::new();
    for c in components_of(manifest)? {
        let path = registry_to_opencode(&c)?;
        valid_path(&path)?;
        let bytes = blob(&c.sha256)?;
        if sha256_hex(&bytes) != c.sha256 || bytes.len() as u64 != c.bytes {
            bail!("{}: its bytes do not match the manifest", shown(&c.path));
        }
        if !lower.insert(path.to_ascii_lowercase()) {
            bail!("{} appears twice (ignoring case)", shown(&path));
        }
        tree.insert(path, bytes);
    }
    Ok(tree)
}

/// The refinement driver's `fingerprint()` (`workers/harness2-model/refine.py`): SHA-256 over
/// each file's path, a NUL, its bytes and a NUL, in Python's path order. That order compares
/// path components, so `x/y.md` comes before `x.md`, and `skills/a/` before `skills/a-b/`.
pub fn fingerprint(tree: &Tree) -> String {
    let mut paths: Vec<&String> = tree.keys().collect();
    paths.sort_by(|a, b| Path::new(a.as_str()).cmp(Path::new(b.as_str())));
    let mut hasher = Sha256::new();
    for path in paths {
        hasher.update(path.as_bytes());
        hasher.update([0]);
        hasher.update(&tree[path]);
        hasher.update([0]);
    }
    hasher.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

// ---------- the blob store

/// Component bytes, stored once each under their SHA-256.
pub struct Blobs(pub PathBuf);

impl Blobs {
    fn check(&self, path: &Path, sha: &str) -> Result<()> {
        if sha256_hex(&std::fs::read(path)?) != sha {
            bail!("the stored file {sha} no longer matches its hash: it was changed outside MROS");
        }
        Ok(())
    }

    /// Stores bytes under their hash. An existing blob is checked, never replaced.
    pub fn put(&self, bytes: &[u8]) -> Result<String> {
        let sha = sha256_hex(bytes);
        std::fs::create_dir_all(&self.0)?;
        let path = self.0.join(&sha);
        if path.exists() {
            self.check(&path, &sha)?;
            return Ok(sha);
        }
        let tmp = self.0.join(format!("tmp-{}", uuid::Uuid::new_v4().simple()));
        let written = std::fs::File::create_new(&tmp).and_then(|mut f| f.write_all(bytes).and_then(|_| f.sync_all()));
        // A hard link never replaces a file, so a concurrent writer of the same bytes cannot clobber this one.
        let linked = written.and_then(|_| std::fs::hard_link(&tmp, &path));
        let _ = std::fs::remove_file(&tmp);
        match linked {
            Ok(()) => Ok(sha),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => self.check(&path, &sha).map(|_| sha),
            Err(e) => Err(e).context("storing a harness file"),
        }
    }

    pub fn get(&self, sha: &str) -> Result<Vec<u8>> {
        if sha.len() != 64 || !sha.bytes().all(|b| b.is_ascii_hexdigit()) {
            bail!("not a SHA-256: {}", shown(sha));
        }
        let bytes = std::fs::read(self.0.join(sha)).with_context(|| format!("the stored file {sha} is missing"))?;
        if sha256_hex(&bytes) != sha {
            bail!("the stored file {sha} no longer matches its hash: it was changed outside MROS");
        }
        Ok(bytes)
    }
}

// ---------- reading a run's archives (in memory, never unpacked)

/// Where an archive entry goes: into a harness tree (its key, and its path in that tree), or
/// a JSON document the import reads. Anything else is skipped unread.
enum Place<K> {
    Tree(K, String),
    Document(String),
}

#[derive(Default)]
struct TreeRead {
    files: Tree,
    lower: BTreeSet<String>,
    bytes: u64,
    /// Why this tree cannot be registered: it stays exactly as it ran, or is not imported.
    problem: Option<String>,
}

impl TreeRead {
    /// `Ok(Some(problem))` when the entry makes the tree unregistrable; `Err` when the archive
    /// itself cannot be read.
    fn add(&mut self, entry: &mut impl Read, regular: bool, rel: &str) -> std::io::Result<Option<String>> {
        if let Err(e) = valid_path(rel) {
            return Ok(Some(e.to_string()));
        }
        if !regular {
            return Ok(Some(format!("{} is not a regular file (a link or a device)", shown(rel))));
        }
        if !self.lower.insert(rel.to_ascii_lowercase()) {
            return Ok(Some(format!("{} appears twice (ignoring case)", shown(rel))));
        }
        if self.files.len() >= MAX_TREE_FILES {
            return Ok(Some(format!("more than {MAX_TREE_FILES} files")));
        }
        let Some(bytes) = read_capped(entry, MAX_FILE_BYTES)? else {
            return Ok(Some(format!("{} is larger than {MAX_FILE_BYTES} bytes", shown(rel))));
        };
        self.bytes += bytes.len() as u64;
        if self.bytes > MAX_TREE_BYTES {
            return Ok(Some(format!("more than {MAX_TREE_BYTES} bytes in all")));
        }
        self.files.insert(rel.to_string(), bytes);
        Ok(None)
    }
}

/// A tree within what the registry accepts: plain paths, at most `MAX_TREE_FILES` files of at
/// most `MAX_FILE_BYTES` each, `MAX_TREE_BYTES` in all (R1.7: checked again after skills are
/// restored in full).
pub fn check_limits(tree: &Tree) -> Result<()> {
    if tree.len() > MAX_TREE_FILES {
        bail!("more than {MAX_TREE_FILES} files");
    }
    let mut total = 0u64;
    for (path, bytes) in tree {
        valid_path(path)?;
        if bytes.len() as u64 > MAX_FILE_BYTES {
            bail!("{} is larger than {MAX_FILE_BYTES} bytes", shown(path));
        }
        total += bytes.len() as u64;
    }
    if total > MAX_TREE_BYTES {
        bail!("more than {MAX_TREE_BYTES} bytes in all");
    }
    Ok(())
}

/// At most `cap` bytes, whatever the entry's header claims; `None` if there are more.
fn read_capped(reader: &mut impl Read, cap: u64) -> std::io::Result<Option<Vec<u8>>> {
    let mut bytes = vec![];
    reader.take(cap + 1).read_to_end(&mut bytes)?;
    Ok((bytes.len() as u64 <= cap).then_some(bytes))
}

struct ArchiveRead<K> {
    trees: BTreeMap<K, TreeRead>,
    documents: BTreeMap<String, Vec<u8>>,
}

/// True when the archive has its end-of-archive marker (two zero blocks) where its last entry
/// ends. The reader stops quietly at a file that ends between two entries, so without this an
/// archive cut short there (a `docker cp` killed by a cancel) would read as complete, its last
/// tree a file or more short.
fn ends_whole(path: &Path, end: u64) -> Result<bool> {
    use std::io::{Seek, SeekFrom};
    let mut file = std::fs::File::open(path)?;
    file.seek(SeekFrom::Start(end))?;
    let mut marker = [0u8; 1024];
    match file.read_exact(&mut marker) {
        Ok(()) => Ok(marker.iter().all(|b| *b == 0)),
        Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => Ok(false),
        Err(e) => Err(e.into()),
    }
}

fn read_archive<K: Ord>(path: &Path, place: impl Fn(&[&str]) -> Option<Place<K>>) -> Result<ArchiveRead<K>> {
    let file = std::fs::File::open(path).with_context(|| format!("opening {}", path.display()))?;
    let mut archive = tar::Archive::new(std::io::BufReader::new(file));
    let mut out = ArchiveRead { trees: BTreeMap::new(), documents: BTreeMap::new() };
    let unreadable = || format!("reading {}", path.display());
    // Where the entry after the last one read would begin.
    let mut end = 0;
    for (n, entry) in archive.entries().with_context(unreadable)?.enumerate() {
        if n >= MAX_ENTRIES {
            bail!("{} has more than {MAX_ENTRIES} entries", path.display());
        }
        let mut entry = entry.with_context(unreadable)?;
        end = entry.raw_file_position() + entry.size().div_ceil(512) * 512;
        let kind = entry.header().entry_type();
        if kind.is_dir() {
            continue;
        }
        let name = String::from_utf8_lossy(&entry.path_bytes()).into_owned();
        let name = name.strip_prefix("./").unwrap_or(&name);
        let parts: Vec<&str> = name.split('/').collect();
        match place(&parts) {
            None => {}
            Some(Place::Document(doc)) => {
                if !kind.is_file() {
                    bail!("{doc} in {} is not a regular file", path.display());
                }
                let bytes = read_capped(&mut entry, MAX_DOCUMENT_BYTES).with_context(unreadable)?.with_context(|| format!("{doc} is larger than {MAX_DOCUMENT_BYTES} bytes"))?;
                if out.documents.insert(doc.clone(), bytes).is_some() {
                    bail!("{doc} appears twice in {}", path.display());
                }
            }
            Some(Place::Tree(key, rel)) => {
                let tree = out.trees.entry(key).or_default();
                if tree.problem.is_none() {
                    tree.problem = tree.add(&mut entry, kind.is_file(), &rel).with_context(unreadable)?;
                }
            }
        }
    }
    if !ends_whole(path, end)? {
        bail!("{} was cut short (it has no end-of-archive marker), so none of it is read", path.display());
    }
    Ok(out)
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Key {
    /// A task folder (`<profession>__<taskN>`), a mode and a stage.
    Stage(String, String, String),
    /// An adopted arm's number, as the adoption step packed it.
    Arm(String),
}

/// `adoption.tar` as the adoption step packs it (`refine.py` `adopt()`).
fn adoption_place(parts: &[&str]) -> Option<Place<Key>> {
    match parts {
        ["adoption", "adoption.json"] => Some(Place::Document("adoption.json".into())),
        ["adoption", "candidates", task, mode, stage, rest @ ..] if !rest.is_empty() => Some(Place::Tree(Key::Stage(task.to_string(), mode.to_string(), stage.to_string()), rest.join("/"))),
        ["adoption", "trees", arm, rest @ ..] if !rest.is_empty() => Some(Place::Tree(Key::Arm(arm.to_string()), rest.join("/"))),
        _ => None,
    }
}

/// What an adoption record (`inputs/adoption.tar`) says was adopted, read as the import reads
/// it: its `adoption.json`, each adopted arm's tree that is well formed and is the one the
/// adoption step fingerprinted, and the sweep's base stage for each task and mode
/// (`<task>/<mode>`), as Harness² normalized it, to compare an arm with (R1.4: TaskBench
/// evaluates the arms before the run ends and imports them). An arm whose tree is missing,
/// malformed or different is named with why, not returned.
pub(crate) type Adopted = (Value, BTreeMap<String, Tree>, BTreeMap<String, Tree>, Vec<Value>);

pub(crate) fn adopted_arms(path: &Path) -> Result<Adopted> {
    let read = read_archive(path, adoption_place)?;
    let adoption = match read.documents.get("adoption.json") {
        Some(bytes) => parse_json(bytes, "adoption.json")?,
        None => bail!("the adoption record has no adoption.json"),
    };
    let (mut trees, mut refused) = (BTreeMap::new(), vec![]);
    for arm in adoption["arms"].as_array().into_iter().flatten().filter(|a| a["skip"].is_null()) {
        let number = arm["arm"].as_u64().map(|n| n.to_string()).unwrap_or_default();
        let why = match read.trees.get(&Key::Arm(number.clone())) {
            None => Some("its tree is missing from the adoption record".to_string()),
            Some(t) if t.problem.is_some() => t.problem.clone(),
            Some(t) if Some(fingerprint(&t.files).as_str()) != arm["fingerprint"].as_str() => Some("its tree differs from the one the adoption step fingerprinted".to_string()),
            Some(t) => {
                trees.insert(number.clone(), t.files.clone());
                None
            }
        };
        if let Some(why) = why {
            refused.push(json!({ "arm": number, "why": why }));
        }
    }
    let bases: BTreeMap<String, Tree> = read
        .trees
        .iter()
        .filter_map(|(k, t)| match k {
            Key::Stage(task, mode, stage) if stage == "base" && t.problem.is_none() => Some((format!("{task}/{mode}"), t.files.clone())),
            _ => None,
        })
        .collect();
    Ok((adoption, trees, bases, refused))
}

/// R1.6: the lessons a TaskBench run's sweep wrote, as its driver packs them into the adoption
/// record (`adoption/library/<mode>/<task>/`: the `EXPERIENCE.md` Harness²'s reflection wrote
/// and the harness it was written about), each checked as an adopted arm is: listed in
/// `adoption.json` with its fingerprint, well formed, and the very files that were
/// fingerprinted. Returns each entry as (mode, task, files), and each listed one refused with
/// why; files that aren't listed are left unread.
pub(crate) type LibraryEntry = (String, String, Tree);

pub(crate) fn library_entries(path: &Path) -> Result<(Vec<LibraryEntry>, Vec<Value>)> {
    let read = read_archive(path, |parts: &[&str]| match parts {
        ["adoption", "adoption.json"] => Some(Place::Document("adoption.json".into())),
        ["adoption", "library", mode, task, rest @ ..] if !rest.is_empty() => Some(Place::Tree((mode.to_string(), task.to_string()), rest.join("/"))),
        _ => None,
    })?;
    let adoption = match read.documents.get("adoption.json") {
        Some(bytes) => parse_json(bytes, "adoption.json")?,
        None => bail!("the adoption record has no adoption.json"),
    };
    let (mut entries, mut refused) = (vec![], vec![]);
    for listed in adoption["library"].as_array().into_iter().flatten() {
        let (Some(mode), Some(task)) = (listed["mode"].as_str(), listed["task"].as_str()) else {
            refused.push(json!({ "mode": listed["mode"], "task": listed["task"], "why": "it names no mode or no task" }));
            continue;
        };
        let why = match read.trees.get(&(mode.to_string(), task.to_string())) {
            None => Some("its files are missing from the adoption record".to_string()),
            Some(t) if t.problem.is_some() => t.problem.clone(),
            Some(t) if Some(fingerprint(&t.files).as_str()) != listed["fingerprint"].as_str() => Some("its files differ from the ones its driver fingerprinted".to_string()),
            Some(t) => {
                entries.push((mode.to_string(), task.to_string(), t.files.clone()));
                None
            }
        };
        if let Some(why) = why {
            refused.push(json!({ "mode": mode, "task": task, "why": why }));
        }
    }
    Ok((entries, refused))
}

/// The improver's own store (`/work/runs`), for runs whose adoption step packed only the
/// adopted trees. `namespaces` maps Harness²'s run namespaces to their modes; the task's
/// summary lives in the parallel mode's namespace.
fn store_place<'a>(namespaces: &'a BTreeMap<String, &'static str>) -> impl Fn(&[&str]) -> Option<Place<Key>> + 'a {
    move |parts| match parts {
        ["runs", "jb", "adapt", ns, task, "summary.json"] if namespaces.get(*ns) == Some(&"agg") => Some(Place::Document(format!("summary/{task}"))),
        ["runs", "jb", "adapt", ns, task, "harnesses", stage, rest @ ..] if !rest.is_empty() => {
            namespaces.get(*ns).map(|mode| Place::Tree(Key::Stage(task.to_string(), mode.to_string(), stage.to_string()), rest.join("/")))
        }
        _ => None,
    }
}

fn parse_json(bytes: &[u8], what: &str) -> Result<Value> {
    serde_json::from_slice(bytes).with_context(|| format!("{what} is not valid JSON"))
}

/// What a run's archives hold for the registry.
#[derive(Default)]
struct RunRead {
    /// The archive the stage trees came from.
    source: String,
    /// (task, mode) → stage → tree.
    stages: BTreeMap<(String, String), BTreeMap<String, TreeRead>>,
    arms: BTreeMap<String, TreeRead>,
    adoption: Value,
    /// task → Harness²'s summary, from the improver's store.
    summaries: BTreeMap<String, Value>,
    notes: Vec<String>,
}

fn read_run(dir: &Path, tasks: &[String], k: u64, seed: u64) -> Result<RunRead> {
    let task_of = |folder: &str| tasks.iter().find(|t| t.replace('/', "__") == folder).cloned();
    let mut out = RunRead::default();
    let place_stage = |out: &mut RunRead, folder: String, mode: String, stage: String, tree: TreeRead| match task_of(&folder) {
        Some(task) => {
            out.stages.entry((task, mode)).or_default().insert(stage, tree);
        }
        None => out.notes.push(format!("skipped trees of {}: not one of the run's improvement tasks", shown(&folder))),
    };
    let adoption = dir.join("inputs").join("adoption.tar");
    if adoption.is_file() {
        let read = read_archive(&adoption, adoption_place)?;
        if let Some(bytes) = read.documents.get("adoption.json") {
            out.adoption = parse_json(bytes, "adoption.json")?;
        }
        for (key, tree) in read.trees {
            match key {
                Key::Arm(arm) => {
                    out.arms.insert(arm, tree);
                }
                Key::Stage(folder, mode, stage) => place_stage(&mut out, folder, mode, stage, tree),
            }
        }
        out.source = "adoption.tar".into();
    }
    if out.stages.is_empty() {
        // Runs from before the registry existed packed only the adopted trees; Harness²'s
        // own store, saved when the sweep ended (or when the run was stopped), has every stage.
        let namespaces: BTreeMap<String, &'static str> = ["agg", "seq"].into_iter().map(|m| (format!("jb-oc-{m}{k}-s{seed}"), m)).collect();
        for name in ["store.tar", "store-at-exit.tar"] {
            let path = dir.join(name);
            if !path.is_file() {
                continue;
            }
            let read = read_archive(&path, store_place(&namespaces))?;
            for (doc, bytes) in read.documents {
                if let Some(task) = doc.strip_prefix("summary/").and_then(task_of) {
                    out.summaries.insert(task, parse_json(&bytes, "Harness²'s summary")?);
                }
            }
            for (key, tree) in read.trees {
                if let Key::Stage(folder, mode, stage) = key {
                    place_stage(&mut out, folder, mode, stage, tree);
                }
            }
            out.source = name.into();
            break;
        }
    }
    Ok(out)
}

// ---------- Harness²'s stages

/// Harness²'s stage labels (`harness2/core/recursion.py`): `base`; parallel mode's `inv<t>`
/// and `dom<t>` probes and `agg<t>` compositions; sequential mode's probes and `c<t>`.
fn stage_kind(stage: &str) -> Option<(&'static str, u32)> {
    if stage == "base" {
        return Some(("base", 0));
    }
    for (prefix, kind) in [("inv", "probe"), ("dom", "probe"), ("agg", "final"), ("c", "final")] {
        if let Some(t) = stage.strip_prefix(prefix).filter(|t| !t.is_empty() && t.len() <= 3 && t.bytes().all(|b| b.is_ascii_digit())) {
            return t.parse().ok().filter(|t| *t > 0).map(|t| (kind, t));
        }
    }
    None
}

/// The stage a stage was built on: in parallel mode every proposal starts from the base; in
/// sequential mode round t starts from c<t-1>.
fn parent_stage(mode: &str, stage: &str) -> Option<String> {
    match stage_kind(stage)? {
        ("base", _) => None,
        (_, t) if mode == "seq" && t > 1 => Some(format!("c{}", t - 1)),
        _ => Some("base".into()),
    }
}

/// Base first, then each round's probes before its composition.
fn stage_order(stage: &str) -> (u32, u8, String) {
    let (kind, t) = stage_kind(stage).unwrap_or(("probe", u32::MAX));
    (t, if kind == "final" { 1 } else { 0 }, stage.to_string())
}

pub fn mode_name(mode: &str) -> &str {
    match mode {
        "agg" => "parallel",
        "seq" => "sequential",
        other => other,
    }
}

// ---------- signatures

fn hashed(text: &str) -> String {
    sha256_hex(text.as_bytes())
}

pub(crate) fn version_payload(v: &HarnessVersion) -> String {
    format!("harness/1|{}|{}|{}|{}|{}", v.id, v.digest, v.parent_id.as_deref().unwrap_or(""), hashed(&v.name), v.created_at)
}

fn origin_payload(o: &HarnessOrigin) -> String {
    let accepted = match o.accepted {
        Some(true) => "1",
        Some(false) => "0",
        None => "",
    };
    format!(
        "harness-origin/1|{}|{}|{}|{}|{}|{}|{}|{}|{accepted}|{}|{}|{}",
        o.id, o.version_id, o.parent_version_id.as_deref().unwrap_or(""), o.run_id, hashed(&o.task), o.mode, o.stage, o.kind, u8::from(o.adopted), hashed(&canonical(&o.detail)), o.at
    )
}

pub(crate) fn status_payload(s: &HarnessStatus) -> String {
    format!("harness-status/1|{}|{}|{}|{}|{}|{}|{}", s.id, s.version_id, s.status, hashed(&s.reason), s.approval_id.as_deref().unwrap_or(""), s.run_id.as_deref().unwrap_or(""), s.at)
}

fn evaluation_payload(e: &HarnessEvaluation) -> String {
    format!(
        "harness-evaluation/1|{}|{}|{}|{}|{}|{}|{}|{}|{}",
        e.id, e.version_id, e.baseline_version_id.as_deref().unwrap_or(""), e.run_id, e.kind, e.task.as_deref().map(hashed).unwrap_or_default(), e.n, hashed(&canonical(&e.metrics)), e.at
    )
}

// ---------- the registry

pub struct Registry<'a> {
    pub store: &'a Store,
    pub secrets: &'a SecretStore,
    pub blobs: Blobs,
}

pub fn registry(state: &Shared) -> Registry<'_> {
    Registry { store: &state.store, secrets: &state.secrets, blobs: Blobs(crate::paths::data_dir().join("harness-blobs")) }
}

/// One import or status change at a time, so two cannot both create the same version.
pub(crate) static WRITING: Mutex<()> = Mutex::new(());

/// Imports a finished refinement run's harnesses. A run is imported once; asking again
/// returns what was imported.
pub fn import_run(state: &Shared, run_id: &str) -> Result<Value> {
    // The id becomes a folder name: even a row edited into the store cannot point elsewhere.
    if run_id.is_empty() || !run_id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
        bail!("not a run id: {}", shown(run_id));
    }
    let run = state.store.get_run(run_id)?.with_context(|| format!("run {run_id} not found"))?;
    // R1.7: a TaskBench run's trees re-attached with its base's pinned catalog, as its rollouts
    // ran them. JobBench's rollouts ran Harness²'s cut-down trees, so its trees are registered as
    // they came.
    let reattach = if run.manifest["refinement"]["benchmark"] == "taskbench" {
        let base = run.manifest["refinement"]["baseHarness"]["versionId"].as_str().context("the run names no base version")?;
        let v = state.store.harness_version(base)?.with_context(|| format!("its base version {} is gone", shown(base)))?;
        let base_settings = v.manifest["settings"].clone();
        let pinned = crate::skills::pinned_for(state, &base_settings).context("its base's pinned skill catalog can't be read, so its candidates can't be registered with their skills")?;
        Some(Reattach { base_settings, pinned })
    } else {
        None
    };
    let summary = registry(state).import_with(&run, &crate::paths::run_dir(run_id).join("refine"), reattach.as_ref())?;
    // A run of an improvement request: what its candidates changed is checked against the
    // request after every import, however the import was asked for (H4).
    crate::improve::after_import(state, run_id);
    Ok(summary)
}

/// When a refinement run ends, its harnesses become versions. A failure changes nothing and
/// is recorded; the import can be asked for again from the run's card.
pub fn import_after_run(state: &Shared, run_id: &str) {
    match import_run(state, run_id) {
        Ok(_) => state.emit("harness-version", json!({ "runId": run_id })),
        Err(e) => {
            let _ = state.store.record_event("harness-import-failed", "mros", &EventIds::run(run_id), &json!({}), None, Some(&format!("{e:#}")));
        }
    }
}

/// A stage tree read, checked and in the registry's format.
struct Seen {
    task: String,
    mode: String,
    stage: String,
    kind: &'static str,
    accepted: Option<bool>,
    adopted: bool,
    components: Vec<(Component, Vec<u8>)>,
    manifest: Value,
    digest: String,
    fingerprint: String,
    /// R1.7: tree paths restored from its base's pinned catalog, and what each skill became.
    restored: Vec<String>,
    skills: Value,
}

/// What an import re-attaches a TaskBench run's trees with (R1.7): its base version's settings
/// and the catalog they pin. Without it (JobBench, whose rollouts ran Harness²'s cut-down trees),
/// a tree is registered as it came.
pub struct Reattach {
    pub base_settings: Value,
    pub pinned: Option<crate::skills::Pinned>,
}

struct SeenTree {
    components: Vec<(Component, Vec<u8>)>,
    manifest: Value,
    digest: String,
    /// The tree's own, as the run saw it (before any re-attachment).
    fingerprint: String,
    restored: Vec<String>,
    skills: Value,
}

fn seen_tree(tree: &TreeRead, reattach: Option<&Reattach>) -> Result<SeenTree> {
    let raw = fingerprint(&tree.files);
    let Some(r) = reattach else {
        let components = from_opencode_tree(&tree.files)?;
        let manifest = manifest(&components.iter().map(|(c, _)| c.clone()).collect::<Vec<_>>());
        let digest = digest(&manifest);
        return Ok(SeenTree { components, manifest, digest, fingerprint: raw, restored: vec![], skills: Value::Null });
    };
    let done = crate::skills::reattach(&tree.files, &r.base_settings, r.pinned.as_ref())?;
    let components = from_opencode_tree(&done.tree)?;
    let manifest = manifest_with(&components.iter().map(|(c, _)| c.clone()).collect::<Vec<_>>(), done.settings.clone());
    let digest = digest(&manifest);
    Ok(SeenTree { components, manifest, digest, fingerprint: raw, restored: done.restored.clone(), skills: done.report() })
}

/// The scores of one held-out arm or diagnostic, as the judging recorded them.
/// One arm's TaskBench counts in a section of its results (R1.4b): summed over its tasks (or
/// over `only`, when given), and per task. For the base (arm 0), each task's base counts; for an
/// adopted arm, its own.
fn taskbench_counts(section: &Value, arm: u64, only: Option<&[String]>) -> (Value, Vec<Value>) {
    let mut total = json!({ "n": 0, "passed": 0, "failed": 0, "unavailable": 0 });
    let mut per_task = vec![];
    for row in section.as_array().into_iter().flatten().filter(|row| only.is_none_or(|tasks| tasks.iter().any(|t| row["task"] == t.as_str()))) {
        let counts = if arm == 0 { Some(&row["base"]) } else { row["adopted"].as_array().into_iter().flatten().find(|a| a["arm"].as_u64() == Some(arm)).map(|a| &a["counts"]) };
        let Some(c) = counts.filter(|c| c["n"].as_u64().unwrap_or(0) > 0) else { continue };
        for k in ["n", "passed", "failed", "unavailable"] {
            total[k] = json!(total[k].as_u64().unwrap_or(0) + c[k].as_u64().unwrap_or(0));
        }
        // The R1 revision: its valid reports, counted apart from its measure (absent before).
        if let Some(v) = c["validReports"].as_u64() {
            total["validReports"] = json!(total["validReports"].as_u64().unwrap_or(0) + v);
        }
        let mut task = json!({ "task": row["task"], "n": c["n"], "passed": c["passed"], "failed": c["failed"], "unavailable": c["unavailable"] });
        if c["validReports"].is_u64() {
            task["validReports"] = c["validReports"].clone();
        }
        per_task.push(task);
    }
    (total, per_task)
}

fn scores(stats: &Value, fields: &[&str]) -> serde_json::Map<String, Value> {
    fields.iter().filter(|f| !stats[**f].is_null()).map(|f| (f.to_string(), stats[*f].clone())).collect()
}

impl Registry<'_> {
    pub fn version_verified(&self, v: &HarnessVersion) -> bool {
        integrity::verify(self.secrets, &version_payload(v), Some(&v.signature)) && digest(&v.manifest) == v.digest
    }

    pub(crate) fn origin_verified(&self, o: &HarnessOrigin) -> bool {
        integrity::verify(self.secrets, &origin_payload(o), Some(&o.signature))
    }

    fn status_verified(&self, s: &HarnessStatus) -> bool {
        integrity::verify(self.secrets, &status_payload(s), Some(&s.signature))
    }

    fn evaluation_verified(&self, e: &HarnessEvaluation) -> bool {
        integrity::verify(self.secrets, &evaluation_payload(e), Some(&e.signature))
    }

    /// The last status row that verifies: rows changed outside MROS do not count.
    pub fn current_status(&self, version_id: &str) -> Result<Option<HarnessStatus>> {
        Ok(self.store.harness_statuses(version_id)?.into_iter().filter(|s| self.status_verified(s)).last())
    }

    /// Imports one refinement run from its `refine/` folder, its trees as they came (tests).
    #[cfg(test)]
    pub fn import(&self, run: &Run, dir: &Path) -> Result<Value> {
        self.import_with(run, dir, None)
    }

    /// The same, a TaskBench run's trees re-attached with `reattach` (R1.7).
    pub fn import_with(&self, run: &Run, dir: &Path, reattach: Option<&Reattach>) -> Result<Value> {
        let _one = WRITING.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(summary) = self.store.harness_import(&run.id)? {
            return Ok(summary);
        }
        let refinement = run.manifest.get("refinement").filter(|r| r.is_object()).context("not a refinement run")?;
        if matches!(run.status.as_str(), "queued" | "running") {
            bail!("the run has not finished");
        }
        let tasks: Vec<String> = refinement["tasks"]["improvement"].as_array().into_iter().flatten().filter_map(|t| t.as_str().map(String::from)).collect();
        let k = refinement["config"]["k"].as_u64().unwrap_or(1);
        let seed = refinement["config"]["splitSeed"].as_u64().unwrap_or(0);
        let read = read_run(dir, &tasks, k, seed)?;
        let results = match std::fs::File::open(dir.join("results.json")) {
            Ok(mut f) => Some(read_capped(&mut f, MAX_DOCUMENT_BYTES)?.context("results.json is too large")?).map(|b| parse_json(&b, "results.json")).transpose()?,
            Err(_) => None,
        };
        // A TaskBench run's own results (R1.4b): MROS's counts, not a judge's scores.
        let taskbench = match (refinement["benchmark"] == "taskbench", std::fs::File::open(dir.join("taskbench-results.json"))) {
            (true, Ok(mut f)) => Some(read_capped(&mut f, MAX_DOCUMENT_BYTES)?.context("taskbench-results.json is too large")?).map(|b| parse_json(&b, "taskbench-results.json")).transpose()?,
            _ => None,
        };
        let import = self.plan(run, refinement, &read, results.as_ref(), taskbench.as_ref(), reattach)?;
        for seen in &import.1 {
            for (_, bytes) in &seen.components {
                self.blobs.put(bytes)?;
            }
        }
        self.store.record_harness_import(&import.0)?;
        Ok(import.0.summary)
    }

    /// Everything one run adds, signed, and the trees whose bytes it stores.
    fn plan(&self, run: &Run, refinement: &Value, read: &RunRead, results: Option<&Value>, taskbench: Option<&Value>, reattach: Option<&Reattach>) -> Result<(HarnessImport, Vec<Seen>)> {
        let mut refused = vec![];
        let mut notes = read.notes.clone();
        let adoption = &read.adoption;
        let candidate = |task: &str, mode: &str, stage: &str| adoption["candidates"].as_array().into_iter().flatten().find(|c| c["task"] == task && c["mode"] == mode && c["stage"] == stage);
        let arms: Vec<&Value> = adoption["arms"].as_array().into_iter().flatten().collect();

        // 1. Each stage tree, checked and converted.
        let mut seen: Vec<Seen> = vec![];
        for ((task, mode), stages) in &read.stages {
            let mut ordered: Vec<(&String, &TreeRead)> = stages.iter().collect();
            ordered.sort_by_key(|(stage, _)| stage_order(stage));
            for (stage, tree) in ordered {
                let mut refuse = |reason: String| refused.push(json!({ "task": task, "mode": shown(mode), "stage": shown(stage), "reason": reason }));
                let Some((kind, _)) = stage_kind(stage).filter(|_| matches!(mode.as_str(), "agg" | "seq")) else {
                    refuse("not one of Harness²'s stages or modes".into());
                    continue;
                };
                if let Some(problem) = &tree.problem {
                    refuse(problem.clone());
                    continue;
                }
                if tree.files.is_empty() {
                    refuse("no files".into());
                    continue;
                }
                let SeenTree { components, manifest, digest, fingerprint, restored, skills } = match seen_tree(tree, reattach) {
                    Ok(converted) => converted,
                    Err(e) => {
                        refuse(format!("{e:#}"));
                        continue;
                    }
                };
                let (accepted, adopted) = if kind == "base" {
                    (None, false)
                } else if let Some(c) = candidate(task, mode, stage) {
                    (c["accepted"].as_bool(), c["adopted"] == true)
                } else {
                    // From Harness²'s own summary (runs from before the registry).
                    let summary = read.summaries.get(task);
                    let record = summary.map(|s| &s["modes"][mode.as_str()]["stages"]).and_then(Value::as_array).and_then(|st| st.iter().find(|s| s["label"] == stage.as_str()));
                    let selection = summary.map(|s| &s["selections"][mode.as_str()]);
                    let adopted = selection.is_some_and(|s| s["ok"] == true && s["chosen_tree_is_base"] != true && s["chosen_label"] == stage.as_str());
                    (record.and_then(|r| r["fell_back"].as_bool()).map(|fell| !fell), adopted)
                };
                seen.push(Seen { task: task.clone(), mode: mode.clone(), stage: stage.clone(), kind, accepted, adopted, components, manifest, digest, fingerprint, restored, skills });
            }
        }
        let find = |task: &str, mode: &str, stage: &str| seen.iter().find(|s| s.task == task && s.mode == mode && s.stage == stage);

        // 2. What the adoption step and the judging recorded must match what is here.
        for c in adoption["candidates"].as_array().into_iter().flatten() {
            let (task, mode, stage) = (c["task"].as_str().unwrap_or(""), c["mode"].as_str().unwrap_or(""), c["stage"].as_str().unwrap_or(""));
            match (find(task, mode, stage), c["fingerprint"].as_str()) {
                (Some(s), Some(recorded)) if s.fingerprint != recorded => {
                    bail!("{} of {} ({}): its files differ from the ones the adoption step fingerprinted; nothing was imported", shown(stage), shown(task), shown(mode))
                }
                (None, _) => notes.push(format!("{} of {} ({}) was recorded but not imported", shown(stage), shown(task), shown(mode))),
                _ => {}
            }
        }
        let held_arms: Vec<&Value> = results.map(|r| &r["heldOut"]["arms"]).and_then(Value::as_array).into_iter().flatten().collect();
        let mut arm_versions: BTreeMap<String, &Seen> = BTreeMap::new();
        for arm in arms.iter().filter(|a| a["skip"].is_null()) {
            let number = arm["arm"].as_u64().map(|n| n.to_string()).unwrap_or_default();
            let (task, mode, stage) = (arm["task"].as_str().unwrap_or(""), arm["mode"].as_str().unwrap_or(""), arm["stage"].as_str().unwrap_or(""));
            let tree = read.arms.get(&number).with_context(|| format!("the adopted harness {number} is missing from adoption.tar; nothing was imported"))?;
            if let Some(problem) = &tree.problem {
                bail!("the adopted harness {number} cannot be registered: {problem}");
            }
            let recorded = arm["fingerprint"].as_str().unwrap_or("");
            let judged = held_arms.iter().find(|h| h["arm"].as_u64().map(|n| n.to_string()) == Some(number.clone())).and_then(|h| h["fingerprint"].as_str());
            if fingerprint(&tree.files) != recorded || judged.is_some_and(|j| j != recorded) {
                bail!("the adopted harness {number} differs from the one the adoption step fingerprinted; nothing was imported");
            }
            let candidate = find(task, mode, stage).with_context(|| format!("the adopted harness {number} ({}) is not among the imported stages", shown(stage)))?;
            if seen_tree(tree, reattach)?.digest != candidate.digest {
                bail!("the adopted harness {number} differs from stage {} it was adopted as; nothing was imported", shown(stage));
            }
            arm_versions.insert(number, candidate);
        }

        // 3. Versions (known digests resolve to their version), origins and drafts.
        let at = now_ms();
        let image = &refinement["image"];
        // A registered base harness the run was given (H4's option): the sweep wrote it as its
        // base, normalized by Harness², so a base tree that differs from it was built on it.
        let target = &refinement["baseHarness"];
        let target_version = target["versionId"].as_str().filter(|id| self.store.harness_version(id).ok().flatten().is_some()).map(String::from);
        let target_print = target["fingerprint"].as_str();
        let mut import = HarnessImport { run_id: run.id.clone(), versions: vec![], origins: vec![], statuses: vec![], evaluations: vec![], summary: Value::Null };
        let mut ids: BTreeMap<String, String> = BTreeMap::new();
        let mut listed = vec![];
        for s in &seen {
            let parent_version = match s.kind {
                "base" => target_version.clone().filter(|_| target["digest"].as_str() != Some(s.digest.as_str())),
                _ => parent_stage(&s.mode, &s.stage).and_then(|p| find(&s.task, &s.mode, &p)).and_then(|p| ids.get(&p.digest).cloned()),
            };
            let (version_id, created) = match (ids.get(&s.digest), self.store.harness_version_by_digest(&s.digest)?) {
                (Some(id), _) => (id.clone(), false),
                (None, Some(existing)) => (existing.id, false),
                (None, None) => {
                    let name = if s.kind == "base" { "Harness² base harness (OpenCode)".to_string() } else { format!("{} · {} ({})", s.stage, s.task, mode_name(&s.mode)) };
                    let mut v = HarnessVersion { id: new_id("hv"), parent_id: parent_version.clone(), name, digest: s.digest.clone(), manifest: s.manifest.clone(), created_at: at, signature: String::new() };
                    v.signature = integrity::sign(self.secrets, &version_payload(&v))?;
                    let mut draft = HarnessStatus { id: new_id("hs"), version_id: v.id.clone(), status: "draft".into(), reason: format!("registered from {} of run {}", s.stage, run.id), approval_id: None, run_id: Some(run.id.clone()), at, signature: String::new() };
                    draft.signature = integrity::sign(self.secrets, &status_payload(&draft))?;
                    import.statuses.push(draft);
                    let id = v.id.clone();
                    import.versions.push(v);
                    (id, true)
                }
            };
            ids.insert(s.digest.clone(), version_id.clone());
            let detail = json!({
                "source": read.source, "fingerprint": s.fingerprint, "image": image["tag"], "imageDigest": image["digest"],
                "harness2Commit": image["harness2Commit"], "parentStage": parent_stage(&s.mode, &s.stage),
            });
            let mut detail = detail;
            if !s.skills.is_null() {
                // R1.7: re-attached with its base's pinned catalog; `fingerprint` stays the tree it saw.
                detail["restored"] = json!(s.restored);
                detail["skills"] = s.skills.clone();
            }
            let mut origin = HarnessOrigin {
                id: new_id("ho"), version_id: version_id.clone(), parent_version_id: parent_version.clone(), run_id: run.id.clone(), task: s.task.clone(), mode: s.mode.clone(),
                stage: s.stage.clone(), kind: s.kind.into(), accepted: s.accepted, adopted: s.adopted, detail, at, signature: String::new(),
            };
            origin.signature = integrity::sign(self.secrets, &origin_payload(&origin))?;
            import.origins.push(origin);
            listed.push(json!({ "task": s.task, "mode": s.mode, "stage": s.stage, "kind": s.kind, "versionId": version_id, "created": created,
                                "parentVersionId": parent_version, "accepted": s.accepted, "adopted": s.adopted }));
        }

        // 4. Evaluations: the judging's scores, raw, attached to the version that ran.
        let mut evaluate = |version_id: &str, baseline: Option<&String>, kind: &str, task: Option<&str>, metrics: Value, n: i64| -> Result<()> {
            let mut e = HarnessEvaluation {
                id: new_id("he"), version_id: version_id.into(), baseline_version_id: baseline.cloned(), run_id: run.id.clone(), kind: kind.into(),
                task: task.map(String::from), metrics, n, at, signature: String::new(),
            };
            e.signature = integrity::sign(self.secrets, &evaluation_payload(&e))?;
            import.evaluations.push(e);
            Ok(())
        };
        let bases: BTreeSet<&String> = seen.iter().filter(|s| s.kind == "base").map(|s| &s.digest).collect();
        let base_version = match bases.len() {
            1 => bases.first().and_then(|d| ids.get(*d)).cloned(),
            0 => None,
            _ => {
                notes.push("the sweep's base trees differ between tasks, so no score is attributed to the base".into());
                None
            }
        };
        // Without a registered base harness, arm 0 and Harness²'s own base rollouts ran its stock
        // directory (`harness_baseline_oc`), which renders the same OpenCode files as the base
        // version: it differs only in `harness.yaml` and README stubs, which OpenCode never
        // receives. With one, they ran it: whichever registered version its fingerprint is.
        const STOCK: &str = "stock-directory";
        let base_prints: BTreeSet<&str> = seen.iter().filter(|s| s.kind == "base").map(|s| s.fingerprint.as_str()).collect();
        let arm0_print = results.and_then(|r| r["heldOut"]["arms"].as_array()).and_then(|arms| arms.iter().find(|a| a["arm"] == 0)).and_then(|a| a["fingerprint"].as_str());
        let (arm0_version, arm0_ran) = match arm0_print {
            Some(fp) if base_prints.len() == 1 && base_prints.contains(fp) => (base_version.clone(), "this-version"),
            Some(fp) if target_print == Some(fp) => (target_version.clone(), "this-version"),
            Some(_) => {
                notes.push("arm 0 ran a harness that matches no registered version, so its scores are not attributed".into());
                (None, "")
            }
            // A TaskBench run's arm 0 is its target version itself, attributed apart (4b).
            None if target_version.is_some() && taskbench.is_none() => {
                notes.push("arm 0 recorded no fingerprint although the run had a registered base harness, so its scores are not attributed".into());
                (None, "")
            }
            None => (base_version.clone(), STOCK),
        };
        // The sweep's own base rollouts: the registered base harness when it had one.
        let sweep_base = |base: Option<&String>| -> (Option<String>, &'static str) {
            match &target_version {
                // The base tree is the registered version itself.
                Some(_) if target["digest"].as_str().and_then(|d| ids.get(d)) == base => (base.cloned(), "this-version"),
                Some(version) => (Some(version.clone()), "this-version"),
                None => (base.cloned(), STOCK),
            }
        };
        let stats_fields = ["n", "graded", "failed", "meanPoints", "points", "meanCriteria", "criteria"];
        if let Some(results) = results {
            let held = &results["heldOut"];
            for (arm, stats) in held["byArm"].as_object().into_iter().flatten() {
                // An arm with no rollout (the step was skipped) has nothing to record; one whose
                // rollouts all failed does.
                if stats["n"].as_i64().unwrap_or(0) == 0 {
                    continue;
                }
                let (version, baseline, ran) = match arm.as_str() {
                    "0" => (arm0_version.clone(), None, arm0_ran),
                    other => (arm_versions.get(other).and_then(|s| ids.get(&s.digest)).cloned(), arm0_version.as_ref(), "this-version"),
                };
                let Some(version) = version else {
                    notes.push(format!("held-out scores of arm {} were not attributed to a version", shown(arm)));
                    continue;
                };
                let mut metrics = scores(stats, &stats_fields);
                metrics.insert("ran".into(), ran.into());
                metrics.insert("tasks".into(), held["tasks"].clone());
                if let Some(c) = held["comparisons"].as_array().into_iter().flatten().find(|c| c["arm"].as_u64().map(|n| n.to_string()).as_deref() == Some(arm.as_str())) {
                    metrics.extend(scores(c, &["difference", "criteriaDifference", "rolloutsPerArm", "baseRollouts"]));
                    metrics.insert("perTask".into(), c["tasks"].clone());
                }
                let n = stats["graded"].as_i64().or(stats["n"].as_i64()).unwrap_or(0);
                evaluate(&version, baseline, "held-out", None, Value::Object(metrics), n)?;
            }
            for t in results["improvement"]["tasks"].as_array().into_iter().flatten() {
                let Some(task) = t["task"].as_str() else { continue };
                let (base, base_ran) = sweep_base(seen.iter().find(|s| s.task == task && s.kind == "base").and_then(|s| ids.get(&s.digest)));
                let points = t["basePoints"].as_array().map(|p| p.iter().filter(|x| x.is_number()).count()).unwrap_or(0);
                if let (Some(base), true) = (&base, points > 0) {
                    let metrics = json!({ "points": t["basePoints"], "criteria": t["baseCriteria"], "ran": base_ran });
                    evaluate(base, None, "diagnostic", Some(task), metrics, points as i64)?;
                }
                let base = base.as_ref();
                for (mode, points) in t["finals"].as_object().into_iter().flatten().filter(|(_, p)| p.is_number()) {
                    // The final the selection chose, whether or not it was adopted.
                    let chosen = arms.iter().find(|a| a["task"] == task && a["mode"] == mode.as_str()).and_then(|a| a["stage"].as_str());
                    let Some(version) = chosen.and_then(|stage| find(task, mode, stage)).and_then(|s| ids.get(&s.digest)) else { continue };
                    let metrics = json!({ "points": [points], "criteria": [t["finalsCriteria"][mode.as_str()]], "ran": "this-version", "mode": mode });
                    evaluate(&version.clone(), base.or(base_version.as_ref()), "diagnostic", Some(task), metrics, 1)?;
                }
            }
        }

        // 4b. A TaskBench run's (R1.4b): MROS's own counts by role, the base's (arm 0, the target
        // version it ran) and each adopted arm's (the version its tree is). Held-out counts make a
        // version evaluated, as held-out scores do; repair and regression are recorded beside them.
        if let Some(tb) = taskbench {
            // R1.7: what was evaluated is what is registered. Each adopted arm's digest, as its
            // evaluation re-attached it, must be the version it imports as.
            for a in tb["arms"].as_array().into_iter().flatten() {
                if let (Some(n), Some(evaluated)) = (a["arm"].as_u64().filter(|n| *n > 0), a["digest"].as_str()) {
                    if let Some(s) = arm_versions.get(&n.to_string()) {
                        if s.digest != evaluated {
                            bail!("adopted harness {n} was evaluated as {} but would be registered as {}; nothing was imported", shown(evaluated), shown(&s.digest));
                        }
                    }
                }
            }
            let arm_version = |arm: u64| -> Option<String> {
                match arm {
                    0 => target_version.clone(),
                    n => arm_versions.get(&n.to_string()).and_then(|s| ids.get(&s.digest)).cloned(),
                }
            };
            let mut numbers: Vec<u64> = vec![0];
            numbers.extend(tb["arms"].as_array().into_iter().flatten().filter_map(|a| a["arm"].as_u64()).filter(|n| *n > 0));
            // A run stopped short (a role's share spent) is recorded as such, never as a result.
            let complete = tb["complete"] == true;
            // An exposed held-out task (R1.6d), kept at your request, is recorded apart as `exposed`:
            // never `held-out`, so never what makes a version evaluated (step 5).
            for (kind, section) in [("held-out", "generalization"), ("repair", "repair"), ("regression", "regression"), ("exposed", "exposed")] {
                for &arm in &numbers {
                    let (total, per_task) = taskbench_counts(&tb[section], arm, None);
                    let measured = total["passed"].as_i64().unwrap_or(0) + total["failed"].as_i64().unwrap_or(0);
                    if total["n"].as_i64().unwrap_or(0) == 0 {
                        continue;
                    }
                    let Some(version) = arm_version(arm) else {
                        notes.push(format!("TaskBench's {section} counts of arm {arm} were not attributed to a version"));
                        continue;
                    };
                    // The base's counts beside an arm's, over the very tasks the arm ran.
                    let tasks: Vec<String> = per_task.iter().filter_map(|t| t["task"].as_str().map(String::from)).collect();
                    let (base_total, _) = taskbench_counts(&tb[section], 0, Some(&tasks));
                    let mut metrics = json!({ "benchmark": "taskbench", "section": section, "ran": "this-version", "perTask": per_task, "complete": complete, "causes": tb["causes"] });
                    for (k, v) in total.as_object().into_iter().flatten() {
                        metrics[k] = v.clone();
                    }
                    if arm != 0 {
                        metrics["base"] = base_total;
                        // R3.3: the pre-registered judged-quality rule's result for it.
                        if let Some(rule) = tb["quality"]["rule"].get(arm.to_string()) {
                            metrics["qualityRule"] = rule.clone();
                        }
                    }
                    if tb["quality"]["notes"].is_array() {
                        metrics["qualityNotes"] = tb["quality"]["notes"].clone();
                    }
                    let baseline = if arm == 0 { None } else { target_version.as_ref() };
                    evaluate(&version, baseline, kind, None, metrics, measured)?;
                }
            }
        }

        // 5. A version with held-out scores is evaluated (a rejected one stays rejected).
        let mut evaluated: BTreeSet<String> = BTreeSet::new();
        // TaskBench's counts from a run stopped short are kept, but never make a version evaluated.
        for e in import.evaluations.iter().filter(|e| e.kind == "held-out" && e.n > 0 && e.metrics["complete"] != false) {
            if !evaluated.insert(e.version_id.clone()) {
                continue;
            }
            let current = match import.statuses.iter().rev().find(|s| s.version_id == e.version_id) {
                Some(planned) => Some(planned.status.clone()),
                None => self.current_status(&e.version_id)?.map(|s| s.status),
            };
            if current.as_deref() == Some("draft") {
                let mut s = HarnessStatus { id: new_id("hs"), version_id: e.version_id.clone(), status: "evaluated".into(), reason: format!("held-out scores in run {} (n = {})", run.id, e.n), approval_id: None, run_id: Some(run.id.clone()), at, signature: String::new() };
                s.signature = integrity::sign(self.secrets, &status_payload(&s))?;
                import.statuses.push(s);
            }
        }
        if seen.is_empty() && refused.is_empty() {
            notes.push("this run kept no harness trees".into());
        }
        import.summary = json!({
            "runId": run.id, "source": read.source, "at": at, "versions": listed, "refused": refused, "notes": notes,
            "evaluations": import.evaluations.iter().map(|e| json!({ "versionId": e.version_id, "kind": e.kind, "task": e.task, "n": e.n })).collect::<Vec<_>>(),
        });
        Ok((import, seen))
    }

    // ---------- views

    fn summary(&self, v: &HarnessVersion) -> Result<Value> {
        let components = components_of(&v.manifest).unwrap_or_default();
        let roles: BTreeSet<&str> = components.iter().map(|c| c.role.as_str()).collect();
        let origins: Vec<Value> = self.store.harness_origins(Some(&v.id), None)?.into_iter().filter(|o| self.origin_verified(o)).map(|o| json!({
            "runId": o.run_id, "task": o.task, "mode": o.mode, "stage": o.stage, "kind": o.kind, "accepted": o.accepted, "adopted": o.adopted,
        })).collect();
        let held_out: Vec<Value> = self.store.harness_evaluations(&v.id)?.into_iter().filter(|e| e.kind == "held-out" && self.evaluation_verified(e)).map(|e| json!({
            "runId": e.run_id, "n": e.n, "meanPoints": e.metrics["meanPoints"], "difference": e.metrics["difference"], "baselineVersionId": e.baseline_version_id, "ran": e.metrics["ran"],
            // TaskBench's (R1.4b): MROS's counts, and the base's beside them.
            "benchmark": e.metrics["benchmark"], "passed": e.metrics["passed"], "failed": e.metrics["failed"], "unavailable": e.metrics["unavailable"], "base": e.metrics["base"],
            "complete": e.metrics["complete"],
        })).collect();
        Ok(json!({
            "id": v.id, "parentId": v.parent_id, "name": v.name, "digest": v.digest, "createdAt": v.created_at,
            "verified": self.version_verified(v), "status": self.current_status(&v.id)?.map(|s| s.status),
            "files": components.len(), "bytes": components.iter().map(|c| c.bytes).sum::<u64>(), "roles": roles,
            "origins": origins, "heldOut": held_out,
            // Its pinned skills (`skill-equip`), when it has any.
            "skills": v.manifest["settings"].get("skills").cloned(),
        }))
    }

    /// Every version, oldest first.
    pub fn list(&self) -> Result<Vec<Value>> {
        self.store.list_harness_versions()?.iter().map(|v| self.summary(v)).collect()
    }

    /// One version in full, with every check that failed. `None` if there is no such version.
    pub fn detail(&self, id: &str) -> Result<Option<Value>> {
        let Some(v) = self.store.harness_version(id)? else { return Ok(None) };
        let mut problems: Vec<String> = vec![];
        if !integrity::verify(self.secrets, &version_payload(&v), Some(&v.signature)) {
            problems.push("its record does not verify: it was changed outside MROS".into());
        }
        if digest(&v.manifest) != v.digest {
            problems.push("its manifest does not match its digest".into());
        }
        let components = components_of(&v.manifest).unwrap_or_else(|e| {
            problems.push(format!("its manifest cannot be read: {e}"));
            vec![]
        });
        for c in &components {
            if let Err(e) = self.blobs.get(&c.sha256) {
                problems.push(format!("{}: {e}", c.path));
            }
        }
        // Rebuilt from its manifest and stored files, it must be the tree each sighting fingerprinted.
        let rebuilt = to_opencode_tree(&v.manifest, |sha| self.blobs.get(sha));
        if let Err(e) = &rebuilt {
            problems.push(format!("it cannot be rebuilt as an OpenCode tree: {e}"));
        }
        // A sighting re-attached (R1.7) saw the tree without the files restored from the catalog.
        let rebuilt_for = |o: &HarnessOrigin| -> Option<String> {
            let mut tree = rebuilt.as_ref().ok()?.clone();
            for p in o.detail["restored"].as_array().into_iter().flatten().filter_map(Value::as_str) {
                tree.remove(p);
            }
            Some(fingerprint(&tree))
        };
        let name_of = |id: &Option<String>| id.as_deref().and_then(|i| self.store.harness_version(i).ok().flatten()).map(|p| json!({ "id": p.id, "name": p.name }));
        let mut origins: Vec<Value> = vec![];
        for o in self.store.harness_origins(Some(&v.id), None)? {
            let reconstructs = rebuilt_for(&o).map(|f| o.detail["fingerprint"].as_str() == Some(f.as_str()));
            if reconstructs == Some(false) {
                problems.push(format!("rebuilt, it is not the tree {} of run {} fingerprinted", o.stage, o.run_id));
            }
            origins.push(json!({ "origin": o, "verified": self.origin_verified(&o), "reconstructs": reconstructs, "parent": name_of(&o.parent_version_id) }));
        }
        let statuses: Vec<Value> = self.store.harness_statuses(&v.id)?.into_iter().map(|s| {
            let verified = self.status_verified(&s);
            json!({ "status": s, "verified": verified })
        }).collect();
        let evaluations: Vec<Value> = self.store.harness_evaluations(&v.id)?.into_iter().map(|e| {
            let verified = self.evaluation_verified(&e);
            json!({ "evaluation": e, "verified": verified, "baseline": name_of(&e.baseline_version_id) })
        }).collect();
        let children: Vec<Value> = self.store.list_harness_versions()?.into_iter().filter(|c| c.parent_id.as_deref() == Some(v.id.as_str())).map(|c| json!({ "id": c.id, "name": c.name })).collect();
        // Versions MROS made itself (a profile's baseline) have no run behind them.
        let authored: Vec<Value> = self.store.harness_authored(&v.id)?.into_iter().map(|a| {
            let verified = integrity::verify(self.secrets, &crate::profiles::authored_payload(&a), Some(&a.signature));
            json!({ "authored": a, "verified": verified, "from": name_of(&a.from_version_id) })
        }).collect();
        Ok(Some(json!({
            "version": self.summary(&v)?, "verified": problems.is_empty(), "problems": problems, "components": components,
            "parent": name_of(&v.parent_id), "children": children, "origins": origins, "authored": authored, "statuses": statuses, "evaluations": evaluations,
        })))
    }

    /// What changed from `against` (by default the parent; `none` for an empty harness) to
    /// this version, file by file, as unified diffs of the stored bytes.
    pub fn diff(&self, id: &str, against: Option<&str>) -> Result<Option<Value>> {
        let Some(v) = self.store.harness_version(id)? else { return Ok(None) };
        let other = match against {
            Some("none") => None,
            Some(other) => Some(self.store.harness_version(other)?.with_context(|| format!("version {} not found", shown(other)))?),
            None => match &v.parent_id {
                Some(parent) => self.store.harness_version(parent)?,
                None => None,
            },
        };
        let new = components_of(&v.manifest)?;
        let old = other.as_ref().map(|o| components_of(&o.manifest)).transpose()?.unwrap_or_default();
        let before: BTreeMap<&str, &Component> = old.iter().map(|c| (c.path.as_str(), c)).collect();
        let after: BTreeMap<&str, &Component> = new.iter().map(|c| (c.path.as_str(), c)).collect();
        let paths: BTreeSet<&str> = before.keys().chain(after.keys()).copied().collect();
        let (mut files, mut unchanged, mut budget, mut truncated) = (vec![], 0, MAX_DIFF_CHARS, false);
        for path in paths {
            let (a, b) = (before.get(path).copied(), after.get(path).copied());
            if a.zip(b).is_some_and(|(a, b)| a.sha256 == b.sha256) {
                unchanged += 1;
                continue;
            }
            let read = |c: Option<&Component>| c.map(|c| self.blobs.get(&c.sha256)).transpose();
            let mut text = unified(path, read(a)?.as_deref(), read(b)?.as_deref());
            if text.len() > budget {
                text = format!("(not shown: the diff is over {MAX_DIFF_CHARS} characters)\n");
                truncated = true;
            }
            budget = budget.saturating_sub(text.len());
            files.push(json!({
                "path": path, "role": b.or(a).map(|c| c.role.clone()),
                "status": match (a, b) { (None, _) => "added", (_, None) => "removed", _ => "changed" },
                "beforeBytes": a.map(|c| c.bytes), "afterBytes": b.map(|c| c.bytes), "diff": text,
            }));
        }
        Ok(Some(json!({
            "version": { "id": v.id, "name": v.name }, "against": other.map(|o| json!({ "id": o.id, "name": o.name })),
            "files": files, "unchanged": unchanged, "truncated": truncated,
        })))
    }

    /// Rejects a version: a signed status row; the version itself never changes.
    pub fn reject(&self, id: &str, reason: &str) -> Result<HarnessStatus> {
        let _one = WRITING.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let v = self.store.harness_version(id)?.with_context(|| format!("version {} not found", shown(id)))?;
        if self.current_status(&v.id)?.is_some_and(|s| s.status == "rejected") {
            bail!("this version is already rejected");
        }
        let reason = reason.trim();
        let reason: String = if reason.is_empty() { "rejected in the MROS window".into() } else { reason.chars().take(500).collect() };
        let mut s = HarnessStatus { id: new_id("hs"), version_id: v.id, status: "rejected".into(), reason, approval_id: None, run_id: None, at: now_ms(), signature: String::new() };
        s.signature = integrity::sign(self.secrets, &status_payload(&s))?;
        self.store.append_harness_status(&s)?;
        Ok(s)
    }
}

fn unified(path: &str, before: Option<&[u8]>, after: Option<&[u8]>) -> String {
    let text = |bytes: Option<&[u8]>| match bytes {
        None => Some(String::new()),
        Some(b) => String::from_utf8(b.to_vec()).ok(),
    };
    match (text(before), text(after)) {
        (Some(a), Some(b)) => {
            let old = if before.is_some() { format!("a/{path}") } else { "/dev/null".into() };
            let new = if after.is_some() { format!("b/{path}") } else { "/dev/null".into() };
            similar::TextDiff::from_lines(&a, &b).unified_diff().context_radius(3).header(&old, &new).to_string()
        }
        _ => format!("Binary file {path} differs\n"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree(files: &[(&str, &str)]) -> Tree {
        files.iter().map(|(p, b)| (p.to_string(), b.as_bytes().to_vec())).collect()
    }

    /// Harness²'s base OpenCode tree, shaped like the sweep writes it.
    fn base_tree() -> Tree {
        tree(&[
            ("systemprompt.md", "You are a careful analyst.\n"),
            ("guardrails.md", "- Never fabricate.\n"),
            ("LongTermMEMORY.md", "# Memory\n"),
            ("tool_descriptions/tool_guidance.md", "Use the tools.\n"),
            ("skills/README.md", "<!-- skills -->\n"),
            ("scripts/README.md", "<!-- scripts -->\n"),
            ("plugin/README.md", "<!-- plugins -->\n"),
            ("sub_agents/README.md", "<!-- sub-agents -->\n"),
        ])
    }

    #[test]
    fn the_format_maps_roles_and_the_opencode_tree_round_trips_byte_for_byte() {
        let mut t = base_tree();
        t.insert("skills/workforce-planning/SKILL.md".into(), b"---\nname: workforce-planning\n---\n".to_vec());
        t.insert("scripts/xlsx_from_json.py".into(), vec![0xff, 0x00, 0x10]);
        t.insert("harness.yaml".into(), b"runtime: owned\n".to_vec());
        t.insert("tool_descriptions/README.md".into(), b"x\n".to_vec());
        let components = from_opencode_tree(&t).unwrap();
        let role = |path: &str| components.iter().find(|(c, _)| c.path == path).map(|(c, _)| c.role.clone()).unwrap();
        assert_eq!(role("system-prompt.md"), "system-prompt");
        assert_eq!(role("memory.md"), "memory");
        assert_eq!(role("tool-guidance.md"), "tool-guidance");
        assert_eq!(role("skills/workforce-planning/SKILL.md"), "skill");
        assert_eq!(role("skills/README.md"), "skill", "a README stub takes its folder's role");
        assert_eq!(role("plugins/README.md"), "plugin");
        assert_eq!(role("subagents/README.md"), "subagent");
        assert_eq!(role("other/opencode/harness.yaml"), "other");
        assert_eq!(role("other/opencode/tool_descriptions/README.md"), "other");
        assert!(components.iter().all(|(c, _)| ROLES.contains(&c.role.as_str())));
        let m = manifest(&components.iter().map(|(c, _)| c.clone()).collect::<Vec<_>>());
        let blobs: BTreeMap<String, Vec<u8>> = components.iter().map(|(c, b)| (c.sha256.clone(), b.clone())).collect();
        let back = to_opencode_tree(&m, |sha| blobs.get(sha).cloned().context("missing")).unwrap();
        assert_eq!(back, t, "byte for byte");
        assert_eq!(fingerprint(&back), fingerprint(&t));
        // A blob that does not match its manifest entry is refused.
        let wrong = to_opencode_tree(&m, |_| Ok(b"something else".to_vec()));
        assert!(wrong.is_err());
    }

    #[test]
    fn the_digest_is_the_content_and_nothing_else() {
        let a = from_opencode_tree(&base_tree()).unwrap();
        let ma = manifest(&a.iter().map(|(c, _)| c.clone()).collect::<Vec<_>>());
        // The same files, listed in another order, are one version.
        let reversed: Vec<Component> = a.iter().map(|(c, _)| c.clone()).rev().collect();
        assert_eq!(digest(&ma), digest(&manifest(&reversed)));
        // One byte changes it.
        let mut changed = base_tree();
        changed.insert("guardrails.md".into(), b"- Never fabricate!\n".to_vec());
        let b = from_opencode_tree(&changed).unwrap();
        assert_ne!(digest(&ma), digest(&manifest(&b.iter().map(|(c, _)| c.clone()).collect::<Vec<_>>())));
    }

    #[test]
    fn fingerprints_equal_the_drivers_on_paths_python_orders_by_component() {
        // `refine.py`'s fingerprint() of this tree, computed by the driver itself with python3.
        // As strings, `skills/a-b/` sorts before `skills/a/` and `x.md` before `x/y.md`;
        // Python's path order is the other way round.
        let t = tree(&[("x.md", "top\n"), ("x/y.md", "nested\n"), ("skills/a/SKILL.md", "a\n"), ("skills/a-b/SKILL.md", "a-b\n"), ("guardrails.md", "- check every total\n")]);
        assert_eq!(fingerprint(&t), "63bc3e101eecda52aff26768fa970681ec13032d1f51cf0a1512fd724ba582dc");
    }

    #[test]
    fn only_plain_relative_names_are_accepted() {
        for ok in ["guardrails.md", "skills/workforce-planning/SKILL.md", "scripts/xlsx_from_json.py", "a/b-c_d.e"] {
            assert!(valid_path(ok).is_ok(), "{ok}");
        }
        for bad in ["", "/etc/passwd", "../x", "a/../b", "a/./b", "a//b", ".git/config", "skills/.hidden", "a b", "a\\b", "é.md", "a\nb", &"x/".repeat(9)] {
            assert!(valid_path(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn stages_follow_harness2s_recursion() {
        assert_eq!(parent_stage("agg", "base"), None);
        for stage in ["inv1", "dom1", "agg1", "inv2", "agg2"] {
            assert_eq!(parent_stage("agg", stage).as_deref(), Some("base"), "{stage}: parallel proposals start from the base");
        }
        assert_eq!(parent_stage("seq", "inv1").as_deref(), Some("base"));
        assert_eq!(parent_stage("seq", "c1").as_deref(), Some("base"));
        assert_eq!(parent_stage("seq", "dom2").as_deref(), Some("c1"));
        assert_eq!(parent_stage("seq", "c3").as_deref(), Some("c2"));
        assert_eq!(stage_kind("evil"), None);
        assert_eq!(stage_kind("inv0"), None);
        assert_eq!(stage_kind("c"), None);
        let mut order = vec!["c2", "agg1", "dom1", "base", "inv2", "inv1", "c1"];
        order.sort_by_key(|s| stage_order(s));
        assert_eq!(order, vec!["base", "dom1", "inv1", "agg1", "c1", "inv2", "c2"]);
    }

    fn archive(entries: &[(&str, tar::EntryType, &[u8])]) -> Vec<u8> {
        let mut builder = tar::Builder::new(Vec::new());
        for (path, kind, data) in entries {
            let mut header = tar::Header::new_gnu();
            header.set_entry_type(*kind);
            header.set_mode(0o644);
            header.set_size(if kind.is_file() { data.len() as u64 } else { 0 });
            if !kind.is_file() && !kind.is_dir() {
                header.set_link_name("/etc/passwd").unwrap();
            }
            // Written raw, so the test can hold names `append_data` would refuse.
            let name = header.as_old_mut().name.as_mut();
            name.fill(0);
            name[..path.len()].copy_from_slice(path.as_bytes());
            header.set_cksum();
            builder.append(&header, if kind.is_file() { *data } else { &[][..] }).unwrap();
        }
        builder.into_inner().unwrap()
    }

    /// R1.6: a TaskBench run's lessons are read from its adoption record only as its driver
    /// listed them, each the very files it fingerprinted; anything else is refused with why, or
    /// left unread.
    #[test]
    fn a_runs_lessons_are_read_only_as_listed_and_fingerprinted() {
        use tar::EntryType::{Regular, Symlink};
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("adoption.tar");
        let good = Tree::from([("EXPERIENCE.md".to_string(), b"- **cue**: c\n".to_vec()), ("harness/guardrails.md".to_string(), b"- report\n".to_vec())]);
        let listed = json!({ "arms": [], "candidates": [], "library": [
            { "mode": "agg", "task": "turn-a", "fingerprint": fingerprint(&good) },
            { "mode": "agg", "task": "turn-b", "fingerprint": fingerprint(&good) },
            { "mode": "agg", "task": "turn-c", "fingerprint": "x" },
            { "mode": "agg", "task": "turn-d", "fingerprint": "x" },
            { "task": "turn-e" },
        ] })
        .to_string();
        std::fs::write(&path, archive(&[
            ("adoption/adoption.json", Regular, listed.as_bytes()),
            ("adoption/library/agg/turn-a/EXPERIENCE.md", Regular, b"- **cue**: c\n"),
            ("adoption/library/agg/turn-a/harness/guardrails.md", Regular, b"- report\n"),
            ("adoption/library/agg/turn-b/EXPERIENCE.md", Regular, b"- **cue**: changed\n"),
            ("adoption/library/agg/turn-b/harness/guardrails.md", Regular, b"- report\n"),
            ("adoption/library/agg/turn-c/EXPERIENCE.md", Symlink, b""),
            ("adoption/library/agg/turn-z/EXPERIENCE.md", Regular, b"unlisted\n"),
        ])).unwrap();
        let (entries, refused) = library_entries(&path).unwrap();
        assert_eq!(entries, [("agg".to_string(), "turn-a".to_string(), good)]);
        let why: Vec<(&str, &str)> = refused.iter().map(|r| (r["task"].as_str().unwrap_or_default(), r["why"].as_str().unwrap_or_default())).collect();
        assert_eq!(why.len(), 4, "{why:?}");
        for (i, (task, said)) in [("turn-b", "differ from the ones its driver fingerprinted"), ("turn-c", "not a regular file"), ("turn-d", "missing"), ("turn-e", "no mode")].iter().enumerate() {
            assert!(why[i].0 == *task && why[i].1.contains(said), "{i}: {task} {said} in {why:?}");
        }
    }

    #[test]
    fn archives_are_read_in_memory_and_odd_entries_spoil_only_their_tree() {
        use tar::EntryType::{Directory, Link, Regular, Symlink};
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("adoption.tar");
        let big = vec![b'x'; (MAX_FILE_BYTES + 1) as usize];
        std::fs::write(&path, archive(&[
            ("adoption/", Directory, b""),
            ("adoption/adoption.json", Regular, br#"{"arms":[],"candidates":[]}"#),
            ("adoption/candidates/hr__task1/agg/base/guardrails.md", Regular, b"ok\n"),
            ("adoption/candidates/hr__task1/agg/inv1/guardrails.md", Regular, b"ok\n"),
            ("adoption/candidates/hr__task1/agg/inv1/skills/x/SKILL.md", Symlink, b""),
            ("adoption/candidates/hr__task1/agg/dom1/guardrails.md", Regular, b"ok\n"),
            ("adoption/candidates/hr__task1/agg/dom1/Guardrails.md", Regular, b"twice\n"),
            ("adoption/candidates/hr__task1/agg/agg1/../../../escape.md", Regular, b"no\n"),
            ("adoption/candidates/hr__task1/agg/c1/guardrails.md", Link, b""),
            ("adoption/candidates/hr__task1/agg/inv2/big.md", Regular, &big),
            ("adoption/candidates/hr__task1/agg/dom2/.hidden", Regular, b"no\n"),
            ("adoption/elsewhere/ignored.md", Regular, b"skipped unread\n"),
        ])).unwrap();
        let read = read_archive(&path, adoption_place).unwrap();
        assert!(read.documents.contains_key("adoption.json"));
        let problem = |stage: &str| read.trees[&Key::Stage("hr__task1".into(), "agg".into(), stage.into())].problem.clone();
        assert_eq!(problem("base"), None);
        assert!(problem("inv1").unwrap().contains("not a regular file"));
        assert!(problem("dom1").unwrap().contains("twice"));
        assert!(problem("agg1").unwrap().contains("not an accepted file path"));
        assert!(problem("c1").unwrap().contains("not a regular file"));
        assert!(problem("inv2").unwrap().contains("larger than"));
        assert!(problem("dom2").unwrap().contains("not an accepted file path"));
        assert_eq!(read.trees.len(), 7, "nothing outside the adoption layout is kept");
        // Nothing was written next to the archive.
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn an_archive_cut_off_between_two_entries_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let files: Vec<(String, Vec<u8>)> = ["guardrails.md", "systemprompt.md"].iter().map(|f| (format!("adoption/candidates/hr__task1/agg/base/{f}"), b"x\n".to_vec())).collect();
        let whole = tar_of(&files);
        let path = dir.path().join("adoption.tar");
        std::fs::write(&path, &whole).unwrap();
        assert!(read_archive(&path, adoption_place).is_ok(), "a whole archive is read");
        // Cut exactly where the second entry's header would start, as a killed `docker cp`
        // can: without the end-of-archive marker, the tree would read as one file short.
        std::fs::write(&path, &whole[..1024]).unwrap();
        let err = read_archive(&path, adoption_place).err().expect("a cut archive is refused").to_string();
        assert!(err.contains("cut short"), "{err}");
        // Cut inside an entry's data.
        std::fs::write(&path, &whole[..600]).unwrap();
        assert!(read_archive(&path, adoption_place).is_err());
    }

    #[test]
    fn blobs_are_stored_once_and_checked_on_every_read() {
        let dir = tempfile::tempdir().unwrap();
        let blobs = Blobs(dir.path().join("blobs"));
        let sha = blobs.put(b"hello\n").unwrap();
        assert_eq!(blobs.put(b"hello\n").unwrap(), sha, "stored once");
        assert_eq!(blobs.get(&sha).unwrap(), b"hello\n");
        std::fs::write(dir.path().join("blobs").join(&sha), b"tampered\n").unwrap();
        assert!(blobs.get(&sha).is_err(), "a changed blob is refused");
        assert!(blobs.put(b"hello\n").is_err(), "and never silently replaced");
        assert!(blobs.get("../../etc/passwd").is_err());
        assert_eq!(std::fs::read_dir(dir.path().join("blobs")).unwrap().count(), 1, "no temporary file is left");
    }

    const TASK: &str = "hr_specialists/task1";

    fn with(base: &Tree, changes: &[(&str, &str)]) -> Tree {
        let mut t = base.clone();
        for (path, text) in changes {
            t.insert(path.to_string(), text.as_bytes().to_vec());
        }
        t
    }

    fn tar_of(files: &[(String, Vec<u8>)]) -> Vec<u8> {
        let mut builder = tar::Builder::new(Vec::new());
        for (path, data) in files {
            let mut header = tar::Header::new_gnu();
            header.set_size(data.len() as u64);
            header.set_mode(0o644);
            if path.contains("..") {
                // Written raw: the builder refuses such names, but an archive can hold them.
                let name = header.as_old_mut().name.as_mut();
                name[..path.len()].copy_from_slice(path.as_bytes());
                header.set_cksum();
                builder.append(&header, data.as_slice()).unwrap();
            } else {
                builder.append_data(&mut header, path, data.as_slice()).unwrap();
            }
        }
        builder.into_inner().unwrap()
    }

    fn results(adopted_fingerprint: &str) -> Value {
        json!({
            "heldOut": {
                "tasks": ["secretaries/task1"],
                "arms": [{ "arm": 0, "name": "base harness" }, { "arm": 1, "name": "adopted", "skip": null, "fingerprint": adopted_fingerprint }],
                "byArm": {
                    "0": { "n": 2, "graded": 2, "failed": 0, "meanPoints": 50.0, "points": [50.0, 50.0], "meanCriteria": 70.0, "criteria": [70.0, 70.0] },
                    "1": { "n": 2, "graded": 2, "failed": 0, "meanPoints": 70.0, "points": [60.0, 80.0], "meanCriteria": 80.0, "criteria": [75.0, 85.0] },
                },
                "comparisons": [{ "arm": 1, "difference": 20.0, "criteriaDifference": 10.0, "rolloutsPerArm": 2, "baseRollouts": 2, "tasks": [] }],
            },
            "improvement": { "tasks": [{ "task": TASK, "basePoints": [30.0], "baseCriteria": [55.0], "finals": { "agg": 40.0 }, "finalsCriteria": { "agg": 70.0 } }] },
        })
    }

    struct Fixture {
        dir: tempfile::TempDir,
        store: Store,
        secrets: SecretStore,
        experiment: String,
    }

    impl Fixture {
        fn new() -> Fixture {
            let dir = tempfile::tempdir().unwrap();
            let store = Store::open(&dir.path().join("mros.db")).unwrap();
            let secrets = SecretStore::file(dir.path().join("secrets.json"));
            integrity::ensure_key(&secrets).unwrap();
            let p = store.insert_project("p", "/tmp/p").unwrap();
            let experiment = store.insert_experiment(&p.id, None, "refine", "r", "harness2-refine", "", "sh run-refine.sh", &json!({}), None, "colima").unwrap().id;
            Fixture { dir, store, secrets, experiment }
        }

        fn registry(&self) -> Registry<'_> {
            Registry { store: &self.store, secrets: &self.secrets, blobs: Blobs(self.dir.path().join("harness-blobs")) }
        }

        fn sql(&self, statement: &str) {
            rusqlite::Connection::open(self.dir.path().join("mros.db")).unwrap().execute(statement, []).unwrap();
        }

        /// A finished refinement run's `refine/` folder, with `files` packed into `archive`.
        fn run(&self, id: &str, archive: &str, files: &[(String, Vec<u8>)], results: &Value) -> (Run, PathBuf) {
            self.run_from(id, archive, files, results, &Value::Null)
        }

        /// As `run`, for a run given a registered base harness (`base`, as `harness2_model::base_harness` has it).
        fn run_from(&self, id: &str, archive: &str, files: &[(String, Vec<u8>)], results: &Value, base: &Value) -> (Run, PathBuf) {
            let manifest = json!({ "refinement": {
                "tasks": { "improvement": [TASK], "heldOut": ["secretaries/task1"] }, "config": { "k": 1, "splitSeed": 42 },
                "image": { "tag": "mros-harness2-model:test", "digest": "sha256:test", "harness2Commit": "686881751887" },
                "baseHarness": base,
            } });
            let dir = self.dir.path().join(id).join("refine");
            std::fs::create_dir_all(dir.join("inputs")).unwrap();
            self.store.insert_run(id, &self.experiment, "colima", "sh run-refine.sh", None, "/tmp/log", dir.parent().unwrap().to_str().unwrap(), &manifest).unwrap();
            self.store.finish_run(id, "done", Some(0), &json!({}), None, None).unwrap();
            std::fs::write(dir.join(archive), tar_of(files)).unwrap();
            std::fs::write(dir.join("results.json"), serde_json::to_vec(results).unwrap()).unwrap();
            (self.store.get_run(id).unwrap().unwrap(), dir)
        }

        /// As the adoption step packs it: every stage, the adopted one also as arm 1.
        fn adopted_run(&self, id: &str, stages: &[(&str, &Tree)], adopted: Option<&str>, results: &Value) -> (Run, PathBuf) {
            self.adopted_run_from(id, stages, adopted, results, &Value::Null)
        }

        fn adopted_run_from(&self, id: &str, stages: &[(&str, &Tree)], adopted: Option<&str>, results: &Value, base: &Value) -> (Run, PathBuf) {
            let folder = TASK.replace('/', "__");
            let (mut files, mut candidates, mut arms) = (vec![], vec![], vec![]);
            for (stage, tree) in stages {
                files.extend(tree.iter().map(|(path, bytes)| (format!("adoption/candidates/{folder}/agg/{stage}/{path}"), bytes.clone())));
                if *stage != "base" {
                    candidates.push(json!({ "task": TASK, "mode": "agg", "stage": stage, "accepted": true, "adopted": Some(*stage) == adopted, "fingerprint": fingerprint(tree) }));
                }
            }
            if let Some(stage) = adopted {
                let tree = stages.iter().find(|(s, _)| *s == stage).unwrap().1;
                files.extend(tree.iter().map(|(path, bytes)| (format!("adoption/trees/1/{path}"), bytes.clone())));
                arms.push(json!({ "arm": 1, "task": TASK, "mode": "agg", "stage": stage, "skip": null, "fingerprint": fingerprint(tree) }));
            }
            files.push(("adoption/adoption.json".into(), serde_json::to_vec(&json!({ "arms": arms, "candidates": candidates, "tasks": [] })).unwrap()));
            self.run_from(id, "inputs/adoption.tar", &files, results, base)
        }
    }

    impl Fixture {
        /// A TaskBench run (R1.4b): its adoption record as its driver packs it, its own results
        /// (never JobBench's `results.json`), its manifest naming its benchmark.
        fn taskbench_run(&self, id: &str, stages: &[(&str, &Tree)], adopted: &str, tb: &Value, base: &Value) -> (Run, PathBuf) {
            let (run, dir) = self.adopted_run_from(id, stages, Some(adopted), &json!({}), base);
            std::fs::remove_file(dir.join("results.json")).unwrap();
            std::fs::write(dir.join("taskbench-results.json"), serde_json::to_vec(tb).unwrap()).unwrap();
            let mut manifest = run.manifest.clone();
            manifest["refinement"]["benchmark"] = json!("taskbench");
            self.sql(&format!("UPDATE runs SET manifest = '{}' WHERE id = '{id}'", manifest.to_string().replace('\'', "''")));
            (self.store.get_run(id).unwrap().unwrap(), dir)
        }
    }

    /// TaskBench's results as its run writes them: each section's rows, the base's counts and
    /// arm 1's (adopted for the fixture's task), and whether the run was complete.
    fn taskbench_results(sections: &[(&str, &[(&str, (u64, u64), (u64, u64))])], complete: bool) -> Value {
        let c = |(passed, failed): (u64, u64)| json!({ "n": passed + failed, "passed": passed, "failed": failed, "unavailable": 0 });
        let mut out = json!({ "arms": [ { "arm": 0, "task": "", "mode": "" }, { "arm": 1, "task": TASK, "mode": "agg" } ], "repair": [], "generalization": [], "regression": [], "complete": complete, "causes": if complete { json!([]) } else { json!(["evaluation's share of the money was spent after 2 of its 4 rollouts"]) } });
        for (section, rows) in sections {
            out[*section] = json!(rows.iter().map(|(task, base, arm)| json!({ "task": task, "base": c(*base), "adopted": if *arm == (0, 0) { json!([]) } else { json!([ { "arm": 1, "task": TASK, "mode": "agg", "counts": c(*arm) } ]) } })).collect::<Vec<_>>());
        }
        out
    }

    /// R1.7: a TaskBench run whose target pins a catalog skill is imported with it re-attached.
    /// Its base stage, cut down by Harness², is the target itself; its candidate pins the skill it
    /// kept, with what Harness² dropped restored; each sighting saw the cut-down tree and still
    /// rebuilds exactly; an arm evaluated as another digest refuses the import. Without a pinned
    /// catalog, a tree imports exactly as it did before.
    #[test]
    fn a_taskbench_runs_catalog_skills_are_reattached_at_import() {
        let f = Fixture::new();
        let r = f.registry();
        let skill_md = "---\nname: orx-alpha\ndescription: alpha\n---\n";
        let pinned = crate::skills::Pinned {
            id: "sc_1".into(),
            digest: "cd_1".into(),
            packages: vec![crate::skills::Offered { name: "orx-alpha".into(), digest: "pd_alpha".into(), files: BTreeMap::from([("SKILL.md".to_string(), skill_md.as_bytes().to_vec()), ("references/guide.md".to_string(), b"# guide\n".to_vec())]) }],
        };
        let settings = json!({ "skills": { "catalog": "sc_1", "catalogDigest": "cd_1", "selected": { "orx-alpha": "pd_alpha" } } });
        // The target, pinning the package in full, as `skill-equip` makes one.
        let full = with(&base_tree(), &[("skills/orx-alpha/SKILL.md", skill_md), ("skills/orx-alpha/references/guide.md", "# guide\n")]);
        let components = from_opencode_tree(&full).unwrap();
        for (_, b) in &components {
            r.blobs.put(b).unwrap();
        }
        let m = manifest_with(&components.iter().map(|(c, _)| c.clone()).collect::<Vec<_>>(), settings.clone());
        let mut target = HarnessVersion { id: "hv_target".into(), parent_id: None, name: "target".into(), digest: digest(&m), manifest: m, created_at: 1, signature: String::new() };
        target.signature = integrity::sign(&f.secrets, &version_payload(&target)).unwrap();
        let mut authored = crate::store::HarnessAuthored { id: "ha_1".into(), version_id: target.id.clone(), method: "skill-equip".into(), profile_id: None, from_version_id: None, detail: json!({}), at: 1, signature: String::new() };
        authored.signature = integrity::sign(&f.secrets, &crate::profiles::authored_payload(&authored)).unwrap();
        f.store.insert_authored_version(Some(&target), None, &authored).unwrap();
        // What Harness² hands back: the base cut down to what it carries, a candidate with a guardrail.
        let cut = with(&base_tree(), &[("skills/orx-alpha/SKILL.md", skill_md)]);
        let agg1 = with(&cut, &[("guardrails.md", "- report every turn.\n")]);
        let reattach = Reattach { base_settings: settings.clone(), pinned: Some(pinned.clone()) };
        let evaluated = {
            let done = crate::skills::reattach(&agg1, &settings, Some(&pinned)).unwrap();
            digest(&manifest_with(&from_opencode_tree(&done.tree).unwrap().iter().map(|(c, _)| c.clone()).collect::<Vec<_>>(), done.settings))
        };
        let base = json!({ "versionId": target.id, "digest": target.digest, "fingerprint": fingerprint(&full) });
        let mut tb = taskbench_results(&[("repair", &[(TASK, (0, 1), (1, 0))])], true);
        tb["arms"][1]["digest"] = json!(evaluated);
        let (run, dir) = f.taskbench_run("run_s", &[("base", &cut), ("agg1", &agg1)], "agg1", &tb, &base);
        let summary = r.import_with(&run, &dir, Some(&reattach)).unwrap();
        let origins = f.store.harness_origins(None, Some("run_s")).unwrap();
        let of = |stage: &str| origins.iter().find(|o| o.stage == stage).unwrap().clone();
        assert_eq!(of("base").version_id, target.id, "its base stage is the target itself: {summary}");
        let v = f.store.harness_version(&of("agg1").version_id).unwrap().unwrap();
        assert_eq!((v.digest.as_str(), v.manifest["settings"].clone()), (evaluated.as_str(), settings.clone()), "it pins the skill it kept");
        assert!(components_of(&v.manifest).unwrap().iter().any(|c| c.path == "skills/orx-alpha/references/guide.md"), "what Harness² dropped is restored");
        assert_eq!(of("agg1").detail["restored"], json!(["skills/orx-alpha/references/guide.md"]));
        assert_eq!(of("agg1").detail["fingerprint"], json!(fingerprint(&agg1)), "it saw the cut-down tree");
        for id in [&v.id, &target.id] {
            let d = r.detail(id).unwrap().unwrap();
            assert!(d["problems"].as_array().unwrap().is_empty(), "{d}");
            assert!(d["origins"].as_array().unwrap().iter().all(|o| o["reconstructs"] == true), "rebuilt exactly: {d}");
        }
        // Evaluated as another digest: nothing is imported.
        let mut other = taskbench_results(&[("repair", &[(TASK, (0, 1), (1, 0))])], true);
        other["arms"][1]["digest"] = json!("0".repeat(64));
        let agg1b = with(&cut, &[("guardrails.md", "- report, always.\n")]);
        let (run, dir) = f.taskbench_run("run_t", &[("base", &cut), ("agg1", &agg1b)], "agg1", &other, &base);
        let e = r.import_with(&run, &dir, Some(&reattach)).unwrap_err();
        assert!(e.to_string().contains("was evaluated as"), "{e}");
        assert!(f.store.harness_origins(None, Some("run_t")).unwrap().is_empty());
        // Without a pinned catalog, a tree is what it was.
        let read = TreeRead { files: agg1.clone(), ..Default::default() };
        let plain = seen_tree(&read, None).unwrap();
        let none = seen_tree(&read, Some(&Reattach { base_settings: json!({}), pinned: None })).unwrap();
        assert_eq!((plain.digest, plain.manifest), (none.digest, none.manifest));
    }

    #[test]
    fn a_taskbench_runs_held_out_counts_make_its_candidate_evaluated_and_nothing_else_does() {
        let f = Fixture::new();
        let r = f.registry();
        let target_tree = with(&base_tree(), &[("systemprompt.md", "You are the H3 test agent.\n")]);
        let (run0, dir0) = f.adopted_run("run_0", &[("base", &target_tree)], None, &json!({}));
        r.import(&run0, &dir0).unwrap();
        let target_manifest = manifest(&from_opencode_tree(&target_tree).unwrap().iter().map(|(c, _)| c.clone()).collect::<Vec<_>>());
        let target = f.store.harness_version_by_digest(&digest(&target_manifest)).unwrap().unwrap();
        let base = json!({ "versionId": target.id, "digest": target.digest, "fingerprint": fingerprint(&target_tree) });
        let import = |id: &str, guardrail: &str, tb: &Value| {
            let agg1 = with(&target_tree, &[("guardrails.md", guardrail)]);
            let (run, dir) = f.taskbench_run(id, &[("base", &target_tree), ("agg1", &agg1)], "agg1", tb, &base);
            let summary = r.import(&run, &dir).unwrap();
            let version = f.store.harness_origins(None, Some(id)).unwrap().into_iter().find(|o| o.stage == "agg1").unwrap().version_id;
            (summary, version)
        };
        let status = |v: &str| r.current_status(v).unwrap().map(|s| s.status);
        let evaluations = |v: &str, run: &str| f.store.harness_evaluations(v).unwrap().into_iter().filter(|e| e.run_id == run).map(|e| (e.kind.clone(), e)).collect::<BTreeMap<_, _>>();

        // A complete run with a held-out task: evaluated, its counts beside the base's.
        let tb = taskbench_results(&[("repair", &[(TASK, (0, 1), (1, 0))]), ("generalization", &[("secretaries/task1", (0, 1), (1, 0))]), ("regression", &[("went-right", (1, 0), (0, 1))])], true);
        let (summary, v1) = import("run_1", "- end every turn with a report.\n", &tb);
        assert!(summary["notes"].as_array().unwrap().is_empty(), "no JobBench note: {summary}");
        assert_eq!(status(&v1).as_deref(), Some("evaluated"), "{summary}");
        let e = evaluations(&v1, "run_1");
        assert_eq!(e.keys().cloned().collect::<Vec<_>>(), ["held-out", "regression", "repair"]);
        let held = &e["held-out"];
        assert_eq!((held.n, held.metrics["passed"].as_u64(), held.metrics["base"]["passed"].as_u64(), held.metrics["base"]["n"].as_u64(), held.baseline_version_id.as_deref()), (1, Some(1), Some(0), Some(1), Some(target.id.as_str())));
        assert_eq!((e["regression"].metrics["passed"].as_u64(), e["regression"].metrics["base"]["passed"].as_u64()), (Some(0), Some(1)));
        // The base's own counts are the target's: it ran the target version itself.
        assert!(evaluations(&target.id, "run_1").contains_key("held-out"));

        // Repair alone, no held-out task: recorded, and the candidate stays a draft.
        let tb = taskbench_results(&[("repair", &[(TASK, (0, 1), (1, 0))])], true);
        let (_, v2) = import("run_2", "- report every turn.\n", &tb);
        assert_eq!(status(&v2).as_deref(), Some("draft"), "repair alone is never evidence");
        assert!(evaluations(&v2, "run_2").contains_key("repair"));

        // A run stopped short: its counts kept, said so, and the candidate stays a draft.
        let tb = taskbench_results(&[("repair", &[(TASK, (0, 1), (1, 0))]), ("generalization", &[("secretaries/task1", (0, 1), (1, 0))])], false);
        let (_, v3) = import("run_3", "- always report.\n", &tb);
        assert_eq!(status(&v3).as_deref(), Some("draft"), "a run stopped short is no result");
        let held = &evaluations(&v3, "run_3")["held-out"];
        assert_eq!((held.metrics["complete"].as_bool(), held.metrics["causes"][0].as_str().is_some()), (Some(false), true));

        // R1.6d: an exposed held-out task passing, kept at your request: recorded apart, as
        // `exposed`, and the candidate stays a draft: it never makes a version evaluated.
        let tb = taskbench_results(&[("repair", &[(TASK, (0, 1), (1, 0))]), ("exposed", &[("secretaries/task1", (0, 1), (1, 0))])], true);
        let (_, v5) = import("run_5", "- report, then stop.\n", &tb);
        assert_eq!(status(&v5).as_deref(), Some("draft"), "an exposed task's pass is never held-out evidence");
        let e = evaluations(&v5, "run_5");
        assert_eq!(e.keys().cloned().collect::<Vec<_>>(), ["exposed", "repair"]);
        assert_eq!(e["exposed"].metrics["passed"].as_u64(), Some(1));

        // The base beside an arm is counted over the arm's own tasks only: a second development
        // task the arm never ran isn't in it.
        let tb = taskbench_results(&[("repair", &[(TASK, (0, 1), (1, 0)), ("other/task2", (0, 3), (0, 0))]), ("generalization", &[("secretaries/task1", (0, 1), (1, 0))])], true);
        let (_, v4) = import("run_4", "- report, always.\n", &tb);
        let repair = &evaluations(&v4, "run_4")["repair"];
        assert_eq!((repair.metrics["base"]["n"].as_u64(), repair.metrics["base"]["failed"].as_u64()), (Some(1), Some(1)), "{}", repair.metrics);
    }

    #[test]
    fn a_runs_harnesses_become_signed_versions_with_parents_diffs_and_evaluations() {
        let f = Fixture::new();
        let r = f.registry();
        let base = base_tree();
        let skill = ("skills/workforce-planning/SKILL.md", "---\nname: workforce-planning\n---\n");
        let inv1 = with(&base, &[("guardrails.md", "- Reopen every file you write.\n")]);
        let dom1 = with(&base, &[skill]);
        let agg1 = with(&inv1, &[skill]);
        let (run, dir) = f.adopted_run("run_a", &[("base", &base), ("inv1", &inv1), ("dom1", &dom1), ("agg1", &agg1)], Some("agg1"), &results(&fingerprint(&agg1)));
        let summary = r.import(&run, &dir).unwrap();
        assert_eq!(summary["versions"].as_array().unwrap().len(), 4, "{summary}");
        assert!(summary["refused"].as_array().unwrap().is_empty(), "{summary}");
        let versions = f.store.list_harness_versions().unwrap();
        assert_eq!(versions.len(), 4);
        assert!(versions.iter().all(|v| r.version_verified(v)));
        let of = |run: &str, stage: &str| {
            let o = f.store.harness_origins(None, Some(run)).unwrap().into_iter().find(|o| o.stage == stage).unwrap();
            f.store.harness_version(&o.version_id).unwrap().unwrap()
        };
        let (vb, vi, va) = (of("run_a", "base"), of("run_a", "inv1"), of("run_a", "agg1"));
        assert_eq!(vb.parent_id, None);
        assert_eq!(vi.parent_id.as_deref(), Some(vb.id.as_str()));
        assert_eq!(va.parent_id.as_deref(), Some(vb.id.as_str()), "a parallel composition is built on the base");
        let status = |v: &HarnessVersion| r.current_status(&v.id).unwrap().map(|s| s.status);
        assert_eq!((status(&vb).as_deref(), status(&vi).as_deref(), status(&va).as_deref()), (Some("evaluated"), Some("draft"), Some("evaluated")));
        let evaluations = f.store.harness_evaluations(&va.id).unwrap();
        let held = evaluations.iter().find(|e| e.kind == "held-out").unwrap();
        assert_eq!((held.n, held.baseline_version_id.as_deref(), held.metrics["difference"].as_f64()), (2, Some(vb.id.as_str()), Some(20.0)));
        assert_eq!(held.metrics["points"], json!([60.0, 80.0]), "raw scores, not a verdict");
        assert_eq!(held.metrics["ran"], "this-version");
        assert!(evaluations.iter().any(|e| e.kind == "diagnostic" && e.metrics["points"] == json!([40.0])));
        let base_held = f.store.harness_evaluations(&vb.id).unwrap().into_iter().find(|e| e.kind == "held-out").unwrap();
        assert_eq!(base_held.metrics["ran"], "stock-directory", "arm 0 ran Harness²'s stock directory, and the record says so");
        // Rebuilt from the registry, it is the tree the adoption step fingerprinted, byte for byte.
        let detail = r.detail(&va.id).unwrap().unwrap();
        assert_eq!(detail["verified"], true, "{detail}");
        assert_eq!(detail["origins"][0]["reconstructs"], true);
        assert_eq!(to_opencode_tree(&va.manifest, |sha| r.blobs.get(sha)).unwrap(), agg1);
        // Its diff against its parent is the improver's edit and nothing else.
        let diff = r.diff(&va.id, None).unwrap().unwrap();
        let files: Vec<(&str, &str)> = diff["files"].as_array().unwrap().iter().map(|f| (f["path"].as_str().unwrap(), f["status"].as_str().unwrap())).collect();
        assert_eq!(files, vec![("guardrails.md", "changed"), ("skills/workforce-planning/SKILL.md", "added")]);
        assert!(diff["files"][0]["diff"].as_str().unwrap().contains("+- Reopen every file you write."));
        assert_eq!(r.diff(&vb.id, None).unwrap().unwrap()["files"].as_array().unwrap().len(), 8, "a root version diffs against nothing");

        // Importing again changes nothing. Another run with the same base and an identical
        // proposal adds sightings, not versions.
        assert_eq!(r.import(&run, &dir).unwrap(), summary);
        let (run_b, dir_b) = f.adopted_run("run_b", &[("base", &base), ("dom1", &agg1)], None, &json!({}));
        let b = r.import(&run_b, &dir_b).unwrap();
        assert!(b["versions"].as_array().unwrap().iter().all(|v| v["created"] == false), "{b}");
        assert_eq!(f.store.list_harness_versions().unwrap().len(), 4);
        assert_eq!(f.store.harness_origins(Some(&va.id), None).unwrap().len(), 2, "agg1 of run_a and dom1 of run_b");

        // Rows changed outside MROS stop verifying, and stop counting.
        f.sql(&format!("UPDATE harness_status SET status = 'evaluated' WHERE version_id = '{}'", vi.id));
        assert_eq!(status(&vi), None, "a forged status is no status");
        f.sql(&format!("UPDATE harness_evaluations SET metrics = replace(metrics, '20.0', '90.0') WHERE version_id = '{}'", va.id));
        let detail = r.detail(&va.id).unwrap().unwrap();
        assert!(detail["evaluations"].as_array().unwrap().iter().any(|e| e["verified"] == false), "{detail}");
        assert!(r.list().unwrap().iter().find(|v| v["id"] == va.id.as_str()).unwrap()["heldOut"].as_array().unwrap().is_empty(), "a forged score is not listed");
        f.sql(&format!("UPDATE harness_versions SET parent_id = NULL WHERE id = '{}'", va.id));
        assert!(!r.version_verified(&f.store.harness_version(&va.id).unwrap().unwrap()));
        f.sql(&format!("UPDATE harness_versions SET manifest = replace(manifest, '\"guardrails.md\"', '\"guardrail.md\"') WHERE id = '{}'", vb.id));
        assert_eq!(r.detail(&vb.id).unwrap().unwrap()["verified"], false);
        let sha = components_of(&vi.manifest).unwrap().iter().find(|c| c.path == "guardrails.md").unwrap().sha256.clone();
        std::fs::write(f.dir.path().join("harness-blobs").join(&sha), b"changed").unwrap();
        let detail = r.detail(&vi.id).unwrap().unwrap();
        assert_eq!((detail["verified"].clone(), detail["origins"][0]["reconstructs"].clone()), (json!(false), Value::Null), "{detail}");

        // Rejecting appends a signed status; the version itself never changes.
        r.reject(&vi.id, "too narrow").unwrap();
        assert_eq!(status(&vi).as_deref(), Some("rejected"));
        assert!(r.reject(&vi.id, "").is_err(), "once");
    }

    #[test]
    fn a_run_given_a_registered_base_harness_attributes_its_base_arm_to_that_version() {
        let f = Fixture::new();
        let r = f.registry();
        // The registered version the run starts from (a profile's baseline, say).
        let target_tree = with(&base_tree(), &[("systemprompt.md", "You are the H3 test agent. MROS-H3-BASELINE.\n")]);
        let (run0, dir0) = f.adopted_run("run_0", &[("base", &target_tree)], None, &json!({}));
        r.import(&run0, &dir0).unwrap();
        let target_manifest = manifest(&from_opencode_tree(&target_tree).unwrap().iter().map(|(c, _)| c.clone()).collect::<Vec<_>>());
        let target = f.store.harness_version_by_digest(&digest(&target_manifest)).unwrap().unwrap();
        let base = json!({ "versionId": target.id, "digest": target.digest, "fingerprint": fingerprint(&target_tree) });
        // Harness² wrote it as its base, normalized (a stub of its own added); a candidate edits that.
        let normalized = with(&target_tree, &[("sub_agents/README.md", "<!-- c5: delegated subagents -->\n")]);
        let agg1 = with(&normalized, &[("guardrails.md", "- Reopen every file you write.\n")]);
        let mut recorded = results(&fingerprint(&agg1));
        recorded["heldOut"]["arms"][0]["fingerprint"] = json!(fingerprint(&target_tree));
        let (run, dir) = f.adopted_run_from("run_1", &[("base", &normalized), ("agg1", &agg1)], Some("agg1"), &recorded, &base);
        let summary = r.import(&run, &dir).unwrap();
        assert!(summary["notes"].as_array().unwrap().is_empty(), "{summary}");
        let of = |stage: &str| f.store.harness_origins(None, Some("run_1")).unwrap().into_iter().find(|o| o.stage == stage).unwrap().version_id;
        let base_version = f.store.harness_version(&of("base")).unwrap().unwrap();
        assert_eq!(base_version.parent_id.as_deref(), Some(target.id.as_str()), "the sweep's base was built on the registered version");
        // Arm 0 ran the registered version itself: its scores are that version's.
        let held = |version: &str| f.store.harness_evaluations(version).unwrap().into_iter().filter(|e| e.kind == "held-out" && e.run_id == "run_1").collect::<Vec<_>>();
        let target_held = held(&target.id);
        assert_eq!((target_held.len(), target_held[0].metrics["ran"].as_str()), (1, Some("this-version")));
        assert!(held(&base_version.id).is_empty());
        let adopted = held(&of("agg1"));
        assert_eq!(adopted[0].baseline_version_id.as_deref(), Some(target.id.as_str()), "compared against what arm 0 ran");
        let diagnostic = f.store.harness_evaluations(&target.id).unwrap().into_iter().find(|e| e.kind == "diagnostic" && e.run_id == "run_1").unwrap();
        assert_eq!(diagnostic.metrics["ran"], "this-version", "the sweep's base rollouts ran it too");

        // An arm 0 that ran something else is not attributed to anything.
        let mut wrong = results(&fingerprint(&agg1));
        wrong["heldOut"]["arms"][0]["fingerprint"] = json!("0".repeat(64));
        let (run2, dir2) = f.adopted_run_from("run_2", &[("base", &normalized), ("agg1", &agg1)], Some("agg1"), &wrong, &base);
        let summary = r.import(&run2, &dir2).unwrap();
        assert!(summary["notes"].to_string().contains("matches no registered version"), "{summary}");
    }

    #[test]
    fn an_import_whose_trees_differ_from_what_the_run_recorded_writes_nothing() {
        let f = Fixture::new();
        let r = f.registry();
        let base = base_tree();
        let agg1 = with(&base, &[("guardrails.md", "- x\n")]);
        let (run, dir) = f.adopted_run("run_x", &[("base", &base), ("agg1", &agg1)], Some("agg1"), &results(&"0".repeat(64)));
        let err = r.import(&run, &dir).unwrap_err().to_string();
        assert!(err.contains("nothing was imported"), "{err}");
        assert!(f.store.list_harness_versions().unwrap().is_empty());
        assert_eq!(f.store.harness_import("run_x").unwrap(), None, "so it can be tried again");
        assert!(!f.dir.path().join("harness-blobs").exists(), "and no file was stored");
    }

    #[test]
    fn runs_from_before_the_registry_are_read_from_harness2s_own_store() {
        let f = Fixture::new();
        let r = f.registry();
        let base = base_tree();
        let inv1 = with(&base, &[("scripts/xlsx_from_json.py", "print('ok')\n")]);
        let root = format!("runs/jb/adapt/jb-oc-agg1-s42/{}", TASK.replace('/', "__"));
        let mut files: Vec<(String, Vec<u8>)> = vec![];
        for (stage, tree) in [("base", &base), ("inv1", &inv1), ("agg1", &inv1)] {
            files.extend(tree.iter().map(|(path, bytes)| (format!("{root}/harnesses/{stage}/{path}"), bytes.clone())));
        }
        let summary = json!({ "modes": { "agg": { "stages": [{ "label": "inv1", "fell_back": false }, { "label": "agg1", "fell_back": true }] } },
                              "selections": { "agg": { "ok": false, "chosen_label": "", "chosen_tree_is_base": true } } });
        files.push((format!("{root}/summary.json"), serde_json::to_vec(&summary).unwrap()));
        files.push((format!("{root}/harnesses/inv1/../../../../../../escape.md"), b"never read\n".to_vec()));
        files.push(("runs/jb/dataset/other/model_output/x.md".into(), b"skipped unread\n".to_vec()));
        // As that run's judging recorded it: the held-out step was skipped, so its arms have no rollouts.
        let recorded = json!({
            "heldOut": { "byArm": { "0": { "n": 0, "graded": 0, "failed": 0, "points": [] }, "1": { "n": 0, "graded": 0, "failed": 0, "points": [] } } },
            "improvement": { "tasks": [{ "task": TASK, "basePoints": [0.0], "baseCriteria": [37.5], "finals": {} }] },
        });
        let (run, dir) = f.run("run_old", "store.tar", &files, &recorded);
        let imported = r.import(&run, &dir).unwrap();
        assert_eq!(imported["source"], "store.tar");
        let listed = imported["versions"].as_array().unwrap();
        assert_eq!(listed.len(), 2, "inv1 is refused for its odd entry: {imported}");
        assert_eq!(imported["refused"][0]["stage"], "inv1");
        let agg1 = listed.iter().find(|v| v["stage"] == "agg1").unwrap();
        assert_eq!((agg1["accepted"].clone(), agg1["adopted"].clone()), (json!(false), json!(false)), "from Harness²'s summary: it fell back");
        let base_version = listed.iter().find(|v| v["stage"] == "base").unwrap()["versionId"].as_str().unwrap().to_string();
        let e = f.store.harness_evaluations(&base_version).unwrap();
        assert_eq!((e.len(), e[0].kind.as_str(), e[0].metrics["ran"].as_str()), (1, "diagnostic", Some("stock-directory")));
        assert_eq!(r.current_status(&base_version).unwrap().unwrap().status, "draft", "a diagnostic alone does not make a version evaluated");
    }

    #[test]
    fn diffs_are_unified_and_binary_files_are_named() {
        let d = unified("guardrails.md", Some(b"- a\n- b\n"), Some(b"- a\n- c\n"));
        assert!(d.contains("--- a/guardrails.md") && d.contains("-- b") && d.contains("+- c"), "{d}");
        assert!(unified("skills/x/SKILL.md", None, Some(b"new\n")).contains("--- /dev/null"));
        assert_eq!(unified("x.bin", Some(&[0xff]), Some(&[0xfe])), "Binary file x.bin differs\n");
    }

    #[test]
    fn taskbench_counts_sum_an_arms_rollouts_over_its_tasks_and_keep_them_per_task() {
        let c = |n: u64, passed: u64, failed: u64, unavailable: u64| json!({ "n": n, "passed": passed, "failed": failed, "unavailable": unavailable });
        let section = json!([
            { "task": "turn-a", "base": c(2, 0, 2, 0), "adopted": [ { "arm": 1, "counts": c(2, 2, 0, 0) }, { "arm": 2, "counts": c(2, 1, 0, 1) } ] },
            { "task": "turn-b", "base": c(1, 1, 0, 0), "adopted": [ { "arm": 1, "counts": c(1, 0, 1, 0) } ] },
        ]);
        let (base, per_task) = taskbench_counts(&section, 0, None);
        assert_eq!(base, c(3, 1, 2, 0));
        assert_eq!(per_task.len(), 2);
        assert_eq!(taskbench_counts(&section, 1, None).0, c(3, 2, 1, 0));
        // An arm with no rollout on a task has nothing there.
        let (two, per_task) = taskbench_counts(&section, 2, None);
        assert_eq!((two, per_task.len()), (c(2, 1, 0, 1), 1));
        assert_eq!(taskbench_counts(&section, 3, None).0, c(0, 0, 0, 0));
        // The base over arm 2's tasks only: what its counts sit beside.
        assert_eq!(taskbench_counts(&section, 0, Some(&["turn-a".to_string()])).0, c(2, 0, 2, 0));
    }
}

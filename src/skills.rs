//! The ORX skill catalog (S2.6): OpenResearch's agent skills, imported read-only.
//!
//! - **Import:** each package under the source folder (`<name>/**`, OpenResearch's
//!   `agent-skills`), and the overview `SKILL.md` beside it, read and never changed. A
//!   package's files are stored once under their hash, in the harness registry's blob store;
//!   symbolic links, unusual names and oversized files are refused.
//! - **Digests:** a package's covers its sorted `(path, sha256)` pairs; a catalog's covers its
//!   packages' digests. A re-import that finds the same bytes makes nothing new; changed bytes
//!   make new packages and a new catalog snapshot, and versions pinned to the old one keep it.
//! - **Provenance:** the source folder, OpenResearch's commit (read from its `.git` folder,
//!   never by running git there) and its app's version (its `Info.plist`, read with `plutil`).
//! - **Commands:** every `orx` command a package mentions in code (inline spans and fenced
//!   blocks; prose is not trusted), checked against MROS's own `orx` table (`crate::orx`).
use crate::gateway::sha256_hex;
use crate::harness_registry::Blobs;
use crate::server::Shared;
use crate::store::{new_id, now_ms};
use anyhow::{bail, Context, Result};
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

const MAX_FILE: u64 = 1 << 20;
const MAX_PACKAGE: u64 = 8 << 20;
const MAX_FILES: usize = 200;
const MAX_PACKAGES: usize = 64;

/// The overview skill's name, imported from the `SKILL.md` beside the packages.
pub const OVERVIEW: &str = "orx";

#[derive(Debug, Clone, Serialize, serde::Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FileEntry {
    pub path: String,
    pub sha256: String,
    pub bytes: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Package {
    pub id: String,
    pub name: String,
    pub description: String,
    pub digest: String,
    pub files: Vec<FileEntry>,
    /// The `orx` commands it mentions in code, as MROS's table names them.
    pub commands: Vec<String>,
    pub source: Value,
    pub imported_at: i64,
    #[serde(skip)]
    pub signature: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Catalog {
    pub id: String,
    pub digest: String,
    /// Its packages' ids, by name.
    pub packages: BTreeMap<String, String>,
    pub source: Value,
    pub created_at: i64,
    #[serde(skip)]
    pub signature: String,
}

pub const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS skill_packages (
  id TEXT PRIMARY KEY, name TEXT NOT NULL, description TEXT NOT NULL, digest TEXT NOT NULL UNIQUE,
  files TEXT NOT NULL, commands TEXT NOT NULL, source TEXT NOT NULL, imported_at INTEGER NOT NULL,
  signature TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS skill_catalogs (
  id TEXT PRIMARY KEY, digest TEXT NOT NULL UNIQUE, packages TEXT NOT NULL, source TEXT NOT NULL,
  created_at INTEGER NOT NULL, signature TEXT NOT NULL);
"#;

/// Where OpenResearch's skills are on this Mac, unless an import names another folder.
pub fn default_source() -> PathBuf {
    dirs::home_dir().unwrap_or_default().join("Desktop/OpenResearch/agent-skills")
}

fn blobs() -> Blobs {
    Blobs(crate::paths::data_dir().join("harness-blobs"))
}

fn package_payload(p: &Package) -> String {
    format!("skill-package/1|{}|{}|{}|{}|{}", p.id, p.name, p.digest, p.imported_at, sha256_hex(crate::approvals::canonical(&json!({ "files": p.files, "commands": p.commands, "source": p.source, "description": p.description })).as_bytes()))
}

fn catalog_payload(c: &Catalog) -> String {
    format!("skill-catalog/1|{}|{}|{}|{}", c.id, c.digest, c.created_at, sha256_hex(crate::approvals::canonical(&json!({ "packages": c.packages, "source": c.source })).as_bytes()))
}

/// A package's digest: its sorted `(path, sha256)` pairs.
pub fn package_digest(files: &[FileEntry]) -> String {
    let mut pairs: Vec<(&str, &str)> = files.iter().map(|f| (f.path.as_str(), f.sha256.as_str())).collect();
    pairs.sort();
    sha256_hex(pairs.iter().map(|(p, s)| format!("{p}\t{s}\n")).collect::<String>().as_bytes())
}

/// A catalog's digest: its packages' names and digests.
pub fn catalog_digest(packages: &BTreeMap<String, String>) -> String {
    sha256_hex(packages.iter().map(|(n, d)| format!("{n}\t{d}\n")).collect::<String>().as_bytes())
}

/// `name` and `description` from a `SKILL.md`'s front matter.
pub fn front_matter(text: &str) -> (Option<String>, Option<String>) {
    let mut lines = text.lines();
    if lines.next().map(str::trim) != Some("---") {
        return (None, None);
    }
    let (mut name, mut description) = (None, None);
    for line in lines {
        if line.trim() == "---" {
            break;
        }
        if let Some((k, v)) = line.split_once(':') {
            let v = v.trim().trim_matches('"').trim_matches('\'').to_string();
            match k.trim() {
                "name" => name = Some(v),
                "description" => description = Some(v),
                _ => {}
            }
        }
    }
    (name, description)
}

/// The `orx` commands `text` mentions in code: inline spans and fenced blocks only. Each is
/// named as MROS's `orx` table names it (`crate::orx::command_of`), or kept as written.
pub fn commands_in(text: &str) -> Vec<String> {
    let mut code: Vec<String> = vec![];
    let mut fenced = false;
    // Inline spans may run over a line break, never over a blank line: a paragraph at a time.
    let mut paragraph = String::new();
    let spans = |paragraph: &mut String, code: &mut Vec<String>| {
        code.extend(paragraph.split('`').skip(1).step_by(2).map(|s| s.replace('\n', " ")));
        paragraph.clear();
    };
    for line in text.lines() {
        if line.trim_start().starts_with("```") {
            spans(&mut paragraph, &mut code);
            fenced = !fenced;
            continue;
        }
        if fenced {
            code.push(line.to_string());
        } else if line.trim().is_empty() {
            spans(&mut paragraph, &mut code);
        } else {
            paragraph.push_str(line);
            paragraph.push('\n');
        }
    }
    spans(&mut paragraph, &mut code);
    let mut found = std::collections::BTreeSet::new();
    for snippet in code {
        // Each command in a snippet (pipelines, `&&`, `$(…)`).
        for piece in snippet.split(['|', ';', '&', '(', ')', '`']) {
            let words: Vec<&str> = piece.split_whitespace().collect();
            let Some(i) = words.iter().position(|w| *w == "orx") else { continue };
            let args: Vec<&str> = words[i + 1..].iter().copied().take_while(|w| !w.starts_with('-') && !w.starts_with('<') && !w.starts_with('"') && !w.starts_with('\'') && !w.starts_with('$')).collect();
            if let Some(name) = crate::orx::command_of(&args) {
                found.insert(name);
            } else if let Some(first) = args.first().filter(|w| w.chars().all(|c| c.is_ascii_lowercase() || c == '-')) {
                found.insert(format!("{first} (unknown to MROS)"));
            }
        }
    }
    found.into_iter().collect()
}

fn valid_name(name: &str) -> bool {
    !name.is_empty() && name.len() <= 64 && name.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// A package's files: relative paths and bytes, read without following links.
fn read_package(dir: &Path) -> Result<Vec<(String, Vec<u8>)>> {
    let mut out = vec![];
    let mut total = 0u64;
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d)? {
            let e = e?;
            let meta = std::fs::symlink_metadata(e.path())?;
            let name = e.file_name().to_string_lossy().to_string();
            if name == ".DS_Store" {
                continue;
            }
            if meta.file_type().is_symlink() {
                bail!("{} is a symbolic link; skills are imported only from plain files", e.path().display());
            }
            if meta.is_dir() {
                stack.push(e.path());
                continue;
            }
            if meta.len() > MAX_FILE {
                bail!("{} is larger than {} bytes", e.path().display(), MAX_FILE);
            }
            total += meta.len();
            if total > MAX_PACKAGE || out.len() >= MAX_FILES {
                bail!("{} holds too much to be a skill (over {MAX_FILES} files or {MAX_PACKAGE} bytes)", dir.display());
            }
            let rel = e.path().strip_prefix(dir)?.to_string_lossy().to_string();
            crate::harness_registry::valid_path(&format!("skills/x/{rel}"))?;
            out.push((rel, std::fs::read(e.path())?));
        }
    }
    out.sort();
    Ok(out)
}

/// The commit of the Git checkout holding `dir`, read from its `.git` folder.
fn commit_of(dir: &Path) -> Option<String> {
    let mut at = Some(dir);
    while let Some(d) = at {
        let git = d.join(".git");
        if git.is_dir() {
            let head = std::fs::read_to_string(git.join("HEAD")).ok()?;
            let head = head.trim();
            let Some(reference) = head.strip_prefix("ref: ") else { return Some(head.chars().take(40).collect()) };
            if let Ok(sha) = std::fs::read_to_string(git.join(reference)) {
                return Some(sha.trim().chars().take(40).collect());
            }
            let packed = std::fs::read_to_string(git.join("packed-refs")).ok()?;
            return packed.lines().find_map(|l| l.strip_suffix(&format!(" {reference}")).map(|s| s.trim().to_string()));
        }
        at = d.parent();
    }
    None
}

/// OpenResearch's app version, from its `Info.plist`.
fn app_version() -> Option<String> {
    let plist = "/Applications/OpenResearch.app/Contents/Info.plist";
    let out = std::process::Command::new("/usr/bin/plutil").args(["-extract", "CFBundleShortVersionString", "raw", "-o", "-", plist]).output().ok()?;
    let v = String::from_utf8_lossy(&out.stdout).trim().to_string();
    (out.status.success() && !v.is_empty() && v.len() <= 40).then_some(v)
}

/// Imports the skills under `source` (OpenResearch's `agent-skills` by default) as a catalog
/// snapshot. Reads them only; never writes there.
pub fn import(state: &Shared, source: Option<&Path>) -> Result<Value> {
    let source = source.map(Path::to_path_buf).unwrap_or_else(default_source);
    let source = std::fs::canonicalize(&source).with_context(|| format!("no skills at {}", source.display()))?;
    let provenance = json!({ "path": source.display().to_string(), "commit": commit_of(&source), "openresearchVersion": app_version() });
    let mut found: Vec<(String, PathBuf)> = vec![];
    for e in std::fs::read_dir(&source)? {
        let e = e?;
        let name = e.file_name().to_string_lossy().to_string();
        if std::fs::symlink_metadata(e.path())?.is_dir() && valid_name(&name) && e.path().join("SKILL.md").is_file() {
            found.push((name, e.path()));
        }
    }
    found.sort();
    if found.len() > MAX_PACKAGES {
        bail!("{} holds more than {MAX_PACKAGES} skills", source.display());
    }
    let blobs = blobs();
    let mut read: Vec<(String, String, Vec<FileEntry>, Vec<String>)> = vec![];
    let mut add = |name: String, files: Vec<(String, Vec<u8>)>| -> Result<()> {
        let skill = files.iter().find(|(p, _)| p == "SKILL.md").map(|(_, b)| String::from_utf8_lossy(b).to_string()).unwrap_or_default();
        let description = front_matter(&skill).1.unwrap_or_default().chars().take(600).collect();
        let mut commands = std::collections::BTreeSet::new();
        let mut entries = vec![];
        for (path, bytes) in &files {
            if path.ends_with(".md") {
                commands.extend(commands_in(&String::from_utf8_lossy(bytes)));
            }
            entries.push(FileEntry { path: path.clone(), sha256: blobs.put(bytes)?, bytes: bytes.len() as u64 });
        }
        read.push((name, description, entries, commands.into_iter().collect()));
        Ok(())
    };
    for (name, dir) in &found {
        add(name.clone(), read_package(dir)?)?;
    }
    // The overview skill, beside the packages.
    if let Some(parent) = source.parent() {
        let overview = parent.join("SKILL.md");
        if std::fs::symlink_metadata(&overview).is_ok_and(|m| m.is_file() && m.len() <= MAX_FILE) {
            add(OVERVIEW.to_string(), vec![("SKILL.md".into(), std::fs::read(&overview)?)])?;
        }
    }
    if read.is_empty() {
        bail!("no skills (folders with a SKILL.md) in {}", source.display());
    }
    let at = now_ms();
    let mut new_packages = vec![];
    let mut ids: BTreeMap<String, String> = BTreeMap::new();
    let mut digests: BTreeMap<String, String> = BTreeMap::new();
    for (name, description, files, commands) in read {
        let digest = package_digest(&files);
        digests.insert(name.clone(), digest.clone());
        match package_by_digest(state, &digest)? {
            Some(existing) => {
                ids.insert(name, existing.id);
            }
            None => {
                let mut p = Package { id: new_id("skp"), name: name.clone(), description, digest, files, commands, source: provenance.clone(), imported_at: at, signature: String::new() };
                p.signature = crate::integrity::sign(&state.secrets, &package_payload(&p))?;
                ids.insert(name, p.id.clone());
                new_packages.push(p);
            }
        }
    }
    let digest = catalog_digest(&digests);
    let existing = state.store.read(|c| Ok(c.query_row("SELECT id FROM skill_catalogs WHERE digest = ?1", [&digest], |r| r.get::<_, String>(0)).ok()))?;
    let (catalog_id, created) = match existing {
        Some(id) => (id, false),
        None => {
            let mut c = Catalog { id: new_id("skc"), digest, packages: ids, source: provenance.clone(), created_at: at, signature: String::new() };
            c.signature = crate::integrity::sign(&state.secrets, &catalog_payload(&c))?;
            let id = c.id.clone();
            state.store.write(|tx| {
                for p in &new_packages {
                    tx.execute(
                        "INSERT INTO skill_packages (id, name, description, digest, files, commands, source, imported_at, signature) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                        rusqlite::params![p.id, p.name, p.description, p.digest, serde_json::to_string(&p.files)?, serde_json::to_string(&p.commands)?, p.source.to_string(), p.imported_at, p.signature],
                    )?;
                }
                tx.execute(
                    "INSERT INTO skill_catalogs (id, digest, packages, source, created_at, signature) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                    rusqlite::params![c.id, c.digest, serde_json::to_string(&c.packages)?, c.source.to_string(), c.created_at, c.signature],
                )?;
                crate::store::insert_event(tx, "skill-catalog-imported", "you", &Default::default(), &json!({ "catalog": c.id, "packages": c.packages.len(), "new": new_packages.len(), "commit": provenance["commit"] }), Some(at), None)?;
                Ok(())
            })?;
            (id, true)
        }
    };
    let mut v = view(state, Some(&catalog_id))?;
    v["created"] = json!(created);
    Ok(v)
}

fn package_from_row(r: &rusqlite::Row) -> rusqlite::Result<Package> {
    let json_of = |i: usize| -> rusqlite::Result<Value> { Ok(serde_json::from_str(&r.get::<_, String>(i)?).unwrap_or(Value::Null)) };
    Ok(Package {
        id: r.get(0)?,
        name: r.get(1)?,
        description: r.get(2)?,
        digest: r.get(3)?,
        files: serde_json::from_value(json_of(4)?).unwrap_or_default(),
        commands: serde_json::from_value(json_of(5)?).unwrap_or_default(),
        source: json_of(6)?,
        imported_at: r.get(7)?,
        signature: r.get(8)?,
    })
}

const PACKAGE_COLUMNS: &str = "id, name, description, digest, files, commands, source, imported_at, signature";

fn package_by_digest(state: &Shared, digest: &str) -> Result<Option<Package>> {
    state.store.read(|c| Ok(c.query_row(&format!("SELECT {PACKAGE_COLUMNS} FROM skill_packages WHERE digest = ?1"), [digest], package_from_row).ok()))
}

fn package(state: &Shared, id: &str) -> Result<Option<Package>> {
    state.store.read(|c| Ok(c.query_row(&format!("SELECT {PACKAGE_COLUMNS} FROM skill_packages WHERE id = ?1"), [id], package_from_row).ok()))
}

/// A catalog snapshot (the newest without `id`), checked against its signature.
pub fn catalog(state: &Shared, id: Option<&str>) -> Result<Option<Catalog>> {
    let row = |r: &rusqlite::Row| -> rusqlite::Result<Catalog> {
        Ok(Catalog {
            id: r.get(0)?,
            digest: r.get(1)?,
            packages: serde_json::from_str(&r.get::<_, String>(2)?).unwrap_or_default(),
            source: serde_json::from_str(&r.get::<_, String>(3)?).unwrap_or(Value::Null),
            created_at: r.get(4)?,
            signature: r.get(5)?,
        })
    };
    let c = state.store.read(|c| {
        Ok(match id {
            Some(id) => c.query_row("SELECT id, digest, packages, source, created_at, signature FROM skill_catalogs WHERE id = ?1", [id], row).ok(),
            None => c.query_row("SELECT id, digest, packages, source, created_at, signature FROM skill_catalogs ORDER BY created_at DESC, rowid DESC LIMIT 1", [], row).ok(),
        })
    })?;
    match c {
        Some(c) if crate::integrity::verify(&state.secrets, &catalog_payload(&c), Some(&c.signature)) => Ok(Some(c)),
        Some(c) => bail!("the skill catalog {} was changed outside MROS", c.id),
        None => Ok(None),
    }
}

/// A catalog's packages, each checked against its signature and its catalog's digest.
pub fn packages_of(state: &Shared, c: &Catalog) -> Result<Vec<Package>> {
    let mut out = vec![];
    let mut digests = BTreeMap::new();
    for (name, id) in &c.packages {
        let p = package(state, id)?.with_context(|| format!("the skill package {id} is missing"))?;
        if !crate::integrity::verify(&state.secrets, &package_payload(&p), Some(&p.signature)) || &p.name != name || package_digest(&p.files) != p.digest {
            bail!("the skill package {} was changed outside MROS", p.id);
        }
        digests.insert(name.clone(), p.digest.clone());
        out.push(p);
    }
    if catalog_digest(&digests) != c.digest {
        bail!("the skill catalog {} no longer matches its packages", c.id);
    }
    Ok(out)
}

/// One of a package's files, read back from the blob store (checked against its hash).
pub fn file(p: &Package, path: &str) -> Result<Vec<u8>> {
    let f = p.files.iter().find(|f| f.path == path).with_context(|| format!("{} has no file {}", p.name, crate::harness_registry::shown(path)))?;
    blobs().get(&f.sha256)
}

/// The catalog as the UI and the agent API show it.
pub fn view(state: &Shared, id: Option<&str>) -> Result<Value> {
    let Some(c) = catalog(state, id)? else { return Ok(json!({ "catalog": null, "packages": [] })) };
    let newest = catalog(state, None)?.map(|n| n.id);
    let packages: Vec<Value> = packages_of(state, &c)?
        .into_iter()
        .map(|p| {
            let unknown: Vec<&String> = p.commands.iter().filter(|c| c.ends_with("(unknown to MROS)")).collect();
            json!({ "id": p.id, "name": p.name, "description": p.description, "digest": p.digest, "files": p.files.len(), "bytes": p.files.iter().map(|f| f.bytes).sum::<u64>(), "commands": p.commands, "unknownCommands": unknown })
        })
        .collect();
    Ok(json!({ "catalog": c, "packages": packages, "newest": newest.as_deref() == Some(c.id.as_str()) }))
}

// ---------- skill-equip: a harness version plus pinned catalog skills

/// The catalog a harness's skills come from: the one its `settings` pin, else the newest.
pub fn catalog_for(state: &Shared, settings: &Value) -> Result<Option<Catalog>> {
    catalog(state, settings["skills"]["catalog"].as_str())
}

/// Adds the named packages of `c` to a harness's files and settings: each package's files
/// under `skills/<name>/`, and `settings.skills` pinning `c` and naming each package's
/// digest. Returns the files added.
pub(crate) fn add_to(state: &Shared, c: &Catalog, names: &[String], tree: &mut crate::harness_registry::Tree, settings: &mut Value) -> Result<Vec<String>> {
    use crate::harness_registry::shown;
    if let Some(pinned) = settings["skills"]["catalog"].as_str() {
        if pinned != c.id {
            bail!("it already pins the catalog {pinned}; add skills from that one");
        }
    }
    let packages = packages_of(state, c)?;
    let mut selected = settings["skills"]["selected"].as_object().cloned().unwrap_or_default();
    let mut added = vec![];
    for name in names {
        let p = packages.iter().find(|p| &p.name == name).with_context(|| format!("the catalog has no skill {}", shown(name)))?;
        let prefix = format!("skills/{}/", p.name);
        if selected.contains_key(&p.name) || tree.keys().any(|k| k.starts_with(&prefix)) {
            bail!("it already has a skill named {}", p.name);
        }
        for f in &p.files {
            tree.insert(format!("{prefix}{}", f.path), file(p, &f.path)?);
            added.push(format!("{prefix}{}", f.path));
        }
        selected.insert(p.name.clone(), json!(p.digest));
    }
    if !settings.is_object() {
        *settings = json!({});
    }
    settings["skills"] = json!({ "catalog": c.id, "catalogDigest": c.digest, "selected": selected });
    Ok(added)
}

/// `skill-equip`: `base` plus the named catalog packages, each under `skills/<name>/`, and
/// `settings.skills` naming the catalog and each skill's package digest. Yours to start. The
/// version is a draft, not evaluated; `equip_check` is what lets it be adopted without scores.
pub fn equip(state: &Shared, base_id: &str, catalog_id: &str, names: &[String]) -> Result<Value> {
    use crate::harness_registry::{self as hr, WRITING};
    use crate::store::{HarnessAuthored, HarnessStatus, HarnessVersion};
    let _one = WRITING.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let r = hr::registry(state);
    let base = state.store.harness_version(base_id)?.with_context(|| format!("version {} not found", hr::shown(base_id)))?;
    if !r.version_verified(&base) {
        bail!("{} does not verify: it was changed outside MROS", base.name);
    }
    if r.current_status(&base.id)?.is_some_and(|s| s.status == "rejected") {
        bail!("{} was rejected", base.name);
    }
    let c = catalog(state, Some(catalog_id))?.with_context(|| format!("no skill catalog {}", hr::shown(catalog_id)))?;
    let mut wanted: Vec<String> = names.to_vec();
    wanted.sort();
    wanted.dedup();
    if wanted.is_empty() || wanted.len() != names.len() {
        bail!("name each skill once");
    }
    let mut settings = if base.manifest["settings"].is_object() { base.manifest["settings"].clone() } else { json!({}) };
    let mut tree = hr::to_opencode_tree(&base.manifest, |sha| r.blobs.get(sha))?;
    let added = add_to(state, &c, &wanted, &mut tree, &mut settings)?;
    let components = hr::from_opencode_tree(&tree)?;
    for (_, bytes) in &components {
        r.blobs.put(bytes)?;
    }
    let manifest = hr::manifest_with(&components.iter().map(|(c, _)| c.clone()).collect::<Vec<_>>(), settings);
    let digest = hr::digest(&manifest);
    let at = now_ms();
    let wanted_names = wanted;
    let (version_id, version, draft) = match state.store.harness_version_by_digest(&digest)? {
        Some(existing) => (existing.id, None, None),
        None => {
            let mut v = HarnessVersion { id: new_id("hv"), parent_id: Some(base.id.clone()), name: format!("{} + {}", base.name, wanted_names.join(", ")), digest, manifest, created_at: at, signature: String::new() };
            v.signature = crate::integrity::sign(&state.secrets, &hr::version_payload(&v))?;
            let reason = format!("{} equipped with ORX skills ({}), checked mechanically: not evaluated", base.name, wanted_names.join(", "));
            let mut s = HarnessStatus { id: new_id("hs"), version_id: v.id.clone(), status: "draft".into(), reason, approval_id: None, run_id: None, at, signature: String::new() };
            s.signature = crate::integrity::sign(&state.secrets, &hr::status_payload(&s))?;
            (v.id.clone(), Some(v), Some(s))
        }
    };
    let mut authored = HarnessAuthored { id: new_id("ha"), version_id: version_id.clone(), method: "skill-equip".into(), profile_id: None, from_version_id: Some(base.id.clone()), detail: json!({ "catalog": c.id, "skills": wanted_names, "added": added }), at, signature: String::new() };
    authored.signature = crate::integrity::sign(&state.secrets, &crate::profiles::authored_payload(&authored))?;
    state.store.insert_authored_version(version.as_ref(), draft.as_ref(), &authored)?;
    Ok(json!({ "version": version_id, "created": version.is_some(), "skills": wanted_names }))
}

/// The mechanical check behind adopting a `skill-equip` version without scores: `v` is
/// `base`'s files unchanged plus whole catalog packages under `skills/<name>/` (each file the
/// package's, by hash), and its settings are `base`'s with `skills` naming those packages in a
/// catalog that verifies. Returns the skills it adds.
pub fn equip_check(state: &Shared, base: &crate::store::HarnessVersion, v: &crate::store::HarnessVersion) -> Result<Vec<String>> {
    use crate::harness_registry as hr;
    let without_skills = |m: &Value| {
        let mut s = if m["settings"].is_object() { m["settings"].clone() } else { json!({}) };
        s.as_object_mut().map(|o| o.remove("skills"));
        s
    };
    if without_skills(&base.manifest) != without_skills(&v.manifest) {
        bail!("its settings differ from {}'s in more than its skills", base.name);
    }
    let skills = &v.manifest["settings"]["skills"];
    let c = catalog(state, skills["catalog"].as_str())?.context("it pins no skill catalog")?;
    if skills["catalog"].as_str() != Some(c.id.as_str()) || skills["catalogDigest"].as_str() != Some(c.digest.as_str()) {
        bail!("its pinned catalog is not one MROS imported");
    }
    let packages = packages_of(state, &c)?;
    let base_selected = base.manifest["settings"]["skills"]["selected"].as_object().cloned().unwrap_or_default();
    let selected = skills["selected"].as_object().context("it names no skills")?;
    let mut expected: BTreeMap<String, String> = hr::components_of(&base.manifest)?.into_iter().map(|c| (c.path, c.sha256)).collect();
    let mut added = vec![];
    for (name, digest) in selected {
        if let Some(before) = base_selected.get(name) {
            if before != digest {
                bail!("it changes the skill {name}");
            }
            continue;
        }
        let p = packages.iter().find(|p| &p.name == name && Some(p.digest.as_str()) == digest.as_str()).with_context(|| format!("{name} is not that catalog's package"))?;
        for f in &p.files {
            if expected.insert(format!("skills/{}/{}", p.name, f.path), f.sha256.clone()).is_some() {
                bail!("{} already had files of {}", base.name, p.name);
            }
        }
        added.push(name.clone());
    }
    if added.is_empty() {
        bail!("it adds no skill");
    }
    let actual: BTreeMap<String, String> = hr::components_of(&v.manifest)?.into_iter().map(|c| (c.path, c.sha256)).collect();
    if actual != expected {
        let extra: Vec<&String> = actual.keys().filter(|k| expected.get(*k) != actual.get(*k)).take(3).collect();
        let missing: Vec<&String> = expected.keys().filter(|k| !actual.contains_key(*k)).take(3).collect();
        bail!("its files are not {}'s plus the skills' (different or extra: {extra:?}; missing: {missing:?})", base.name);
    }
    Ok(added)
}

// ---------- R1.7: a candidate's catalog skill, re-attached in full

/// A skill name as Harness² accepts one (`core.tree._NAME`: `[a-z0-9][a-z0-9_-]*`).
fn harness2_name(name: &str) -> bool {
    let mut b = name.bytes();
    b.next().is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit()) && b.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_' || c == b'-')
}

/// Whether Harness²'s editable surface carries a skill's file, by its path in the skill: its
/// `SKILL.md`, or a file directly under its `scripts/` (`core.tree._res`: `skill` and
/// `skill_script`). Every other file of a catalog package comes back from Harness² dropped.
pub fn carried(path: &str) -> bool {
    path == "SKILL.md" || path.strip_prefix("scripts/").is_some_and(|f| !f.is_empty() && f.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-')))
}

/// A catalog package as re-attachment reads it: its digest, and each file's bytes by its path
/// in the package.
#[derive(Debug, Clone)]
pub struct Offered {
    pub name: String,
    pub digest: String,
    pub files: BTreeMap<String, Vec<u8>>,
}

/// The catalog a base harness pins, with its packages (R1.7).
#[derive(Debug, Clone)]
pub struct Pinned {
    pub id: String,
    pub digest: String,
    pub packages: Vec<Offered>,
}

/// What re-attachment made of a tree.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Reattached {
    pub tree: crate::harness_registry::Tree,
    pub settings: Value,
    /// Catalog skills it pins, each its package in full.
    pub kept: Vec<String>,
    /// Skills that are its own: no package of the pinned catalog, or not exactly one.
    pub own: Vec<String>,
    /// Skills its base pinned that it has nothing of.
    pub dropped: Vec<String>,
    /// Tree paths restored from the catalog: files Harness² doesn't carry.
    pub restored: Vec<String>,
}

impl Reattached {
    pub fn report(&self) -> Value {
        json!({ "kept": self.kept, "own": self.own, "dropped": self.dropped, "restored": self.restored })
    }
}

/// R1.7: a harness tree as it came back from Harness², its pinned catalog's skills re-attached.
/// Harness²'s editable surface carries only a skill's `SKILL.md` and `scripts/`, so a catalog
/// package comes back cut down. A skill under `skills/<name>/` whose files are exactly the
/// package `<name>`'s carried files (the same paths and bytes, none missing, none extra), or the
/// whole package, is that package: its other files are restored, and it is pinned in
/// `settings.skills.selected`. Any other skill is the harness's own, kept as it is: an edit is
/// never undone. A skill the base pinned that the tree has nothing of is dropped. Without a
/// pinned catalog, the tree and the base's settings come back as they are.
pub fn reattach(tree: &crate::harness_registry::Tree, base_settings: &Value, pinned: Option<&Pinned>) -> Result<Reattached> {
    let settings = if base_settings.is_object() { base_settings.clone() } else { json!({}) };
    // Each skill folder's files, by the path in the skill.
    let mut skills: BTreeMap<String, BTreeMap<String, Vec<u8>>> = BTreeMap::new();
    for (path, bytes) in tree {
        if let Some((name, file)) = path.strip_prefix("skills/").and_then(|rest| rest.split_once('/')) {
            skills.entry(name.to_string()).or_default().insert(file.to_string(), bytes.clone());
        }
    }
    let with_skill_md = |names: &mut Vec<String>, name: &str, files: &BTreeMap<String, Vec<u8>>| {
        if files.contains_key("SKILL.md") {
            names.push(name.to_string());
        }
    };
    let Some(p) = pinned else {
        let mut own = vec![];
        for (name, files) in &skills {
            with_skill_md(&mut own, name, files);
        }
        return Ok(Reattached { tree: tree.clone(), settings, own, ..Default::default() });
    };
    let mut out = tree.clone();
    let (mut kept, mut own, mut restored) = (vec![], vec![], vec![]);
    let mut selected = serde_json::Map::new();
    for (name, files) in &skills {
        let package = p.packages.iter().find(|pk| &pk.name == name).filter(|_| harness2_name(name));
        let carried_files = |pk: &Offered| -> BTreeMap<String, Vec<u8>> { pk.files.iter().filter(|(path, _)| carried(path)).map(|(a, b)| (a.clone(), b.clone())).collect() };
        match package {
            Some(pk) if *files == carried_files(pk) || *files == pk.files => {
                for (path, bytes) in &pk.files {
                    let at = format!("skills/{name}/{path}");
                    if out.insert(at.clone(), bytes.clone()).is_none() {
                        restored.push(at);
                    }
                }
                selected.insert(name.clone(), json!(pk.digest));
                kept.push(name.clone());
            }
            _ => with_skill_md(&mut own, name, files),
        }
    }
    let dropped: Vec<String> = base_settings["skills"]["selected"].as_object().into_iter().flatten().map(|(n, _)| n.clone()).filter(|n| !skills.contains_key(n)).collect();
    let mut settings = settings;
    settings["skills"] = json!({ "catalog": p.id, "catalogDigest": p.digest, "selected": selected });
    crate::harness_registry::check_limits(&out).context("restored in full, its skills make it too large")?;
    Ok(Reattached { tree: out, settings, kept, own, dropped, restored })
}

/// The catalog `base_settings` pins, with each package's files read back by hash, for
/// re-attachment; `None` when it pins none. A pinned catalog that is gone, or doesn't verify
/// (or isn't the one it was pinned as), fails it: a candidate's skills can't then be told.
pub fn pinned_for(state: &Shared, base_settings: &Value) -> Result<Option<Pinned>> {
    let Some(id) = base_settings["skills"]["catalog"].as_str() else { return Ok(None) };
    let c = catalog(state, Some(id))?.with_context(|| format!("its pinned skill catalog {} is gone", crate::harness_registry::shown(id)))?;
    if base_settings["skills"]["catalogDigest"].as_str() != Some(c.digest.as_str()) {
        bail!("its pinned skill catalog {} isn't the one it was pinned as", c.id);
    }
    let mut packages = vec![];
    for pk in packages_of(state, &c)? {
        let mut files = BTreeMap::new();
        for f in &pk.files {
            files.insert(f.path.clone(), file(&pk, &f.path)?);
        }
        packages.push(Offered { name: pk.name.clone(), digest: pk.digest.clone(), files });
    }
    Ok(Some(Pinned { id: c.id, digest: c.digest, packages }))
}

#[cfg(test)]
mod reattach_tests {
    use super::*;
    use crate::harness_registry::Tree;

    fn pinned() -> Pinned {
        let files = |list: &[(&str, &str)]| list.iter().map(|(p, b)| (p.to_string(), b.as_bytes().to_vec())).collect::<BTreeMap<_, _>>();
        Pinned {
            id: "sc_1".into(),
            digest: "cd_1".into(),
            packages: vec![
                Offered { name: "orx-alpha".into(), digest: "pd_alpha".into(), files: files(&[("SKILL.md", "---\nname: orx-alpha\n---\n"), ("scripts/plot.py", "print(1)\n"), ("references/guide.md", "# guide\n")]) },
                Offered { name: "orx-beta".into(), digest: "pd_beta".into(), files: files(&[("SKILL.md", "---\nname: orx-beta\n---\n"), ("references/notes.md", "# notes\n")]) },
            ],
        }
    }

    fn tree(list: &[(&str, &str)]) -> Tree {
        list.iter().map(|(p, b)| (p.to_string(), b.as_bytes().to_vec())).collect()
    }

    fn base_settings() -> Value {
        json!({ "skills": { "catalog": "sc_1", "catalogDigest": "cd_1", "selected": { "orx-alpha": "pd_alpha" } } })
    }

    #[test]
    fn harness2s_surface_carries_a_skills_skill_md_and_its_scripts_only() {
        for (path, carries) in [("SKILL.md", true), ("scripts/a.py", true), ("scripts/a-b_c.sh", true), ("scripts/sub/a.py", false), ("references/x.md", false), ("scripts/", false), ("scripts/a b.py", false), ("README.md", false)] {
            assert_eq!(carried(path), carries, "{path}");
        }
        for (name, ok) in [("orx-alpha", true), ("9lives", true), ("a_b", true), ("Orx", false), ("a b", false), ("-x", false), ("", false)] {
            assert_eq!(harness2_name(name), ok, "{name:?}");
        }
    }

    /// R1.7: a catalog skill comes back from Harness² cut down; one that is exactly its package's
    /// carried files is that package, restored in full and pinned. Anything else is the harness's
    /// own, kept as it is.
    #[test]
    fn a_catalog_skill_exactly_as_harness2_carries_it_is_restored_in_full_and_pinned() {
        let p = pinned();
        let guardrails = ("guardrails.md", "- report\n");
        let alpha = [("skills/orx-alpha/SKILL.md", "---\nname: orx-alpha\n---\n"), ("skills/orx-alpha/scripts/plot.py", "print(1)\n")];
        // Cut down, as Harness² carries it: restored and kept.
        let cut = tree(&[guardrails, alpha[0], alpha[1]]);
        let r = reattach(&cut, &base_settings(), Some(&p)).unwrap();
        assert_eq!((r.kept.clone(), r.own.clone(), r.dropped.clone(), r.restored.clone()), (vec!["orx-alpha".to_string()], vec![], vec![], vec!["skills/orx-alpha/references/guide.md".to_string()]));
        assert_eq!(r.tree.get("skills/orx-alpha/references/guide.md").map(Vec::as_slice), Some(&b"# guide\n"[..]));
        assert_eq!(r.settings["skills"], json!({ "catalog": "sc_1", "catalogDigest": "cd_1", "selected": { "orx-alpha": "pd_alpha" } }));
        // Already whole: the same, nothing restored, and so idempotent.
        let again = reattach(&r.tree, &base_settings(), Some(&p)).unwrap();
        assert_eq!((again.tree.clone(), again.settings.clone(), again.restored.len()), (r.tree.clone(), r.settings.clone(), 0));
        // An edited script, a missing script, an extra file: its own, never re-attached.
        for (what, t) in [
            ("an edited script", tree(&[alpha[0], ("skills/orx-alpha/scripts/plot.py", "print(2)\n")])),
            ("a missing script", tree(&[alpha[0]])),
            ("an extra file", tree(&[alpha[0], alpha[1], ("skills/orx-alpha/scripts/extra.py", "x\n")])),
        ] {
            let r = reattach(&t, &base_settings(), Some(&p)).unwrap();
            assert_eq!((r.kept.len(), r.own.clone(), r.restored.len()), (0, vec!["orx-alpha".to_string()], 0), "{what}");
            assert_eq!(r.tree, t, "{what}: kept as it is");
            assert_eq!(r.settings["skills"]["selected"], json!({}), "{what}: not pinned");
        }
        // A catalog skill the base didn't pin, copied in unchanged: that package too.
        let r = reattach(&tree(&[alpha[0], alpha[1], ("skills/orx-beta/SKILL.md", "---\nname: orx-beta\n---\n")]), &base_settings(), Some(&p)).unwrap();
        assert_eq!(r.kept, ["orx-alpha", "orx-beta"]);
        assert!(r.tree.contains_key("skills/orx-beta/references/notes.md"));
        assert_eq!(r.settings["skills"]["selected"], json!({ "orx-alpha": "pd_alpha", "orx-beta": "pd_beta" }));
        // A pinned skill it has nothing of is dropped, and not pinned.
        let r = reattach(&tree(&[guardrails]), &base_settings(), Some(&p)).unwrap();
        assert_eq!((r.dropped.clone(), r.settings["skills"]["selected"].clone()), (vec!["orx-alpha".to_string()], json!({})));
        // A skill of its own, no package of that name.
        let r = reattach(&tree(&[("skills/mine/SKILL.md", "---\nname: mine\n---\n")]), &base_settings(), Some(&p)).unwrap();
        assert_eq!(r.own, ["mine"]);
    }

    #[test]
    fn without_a_pinned_catalog_a_tree_and_its_settings_come_back_as_they_are() {
        let t = tree(&[("guardrails.md", "- report\n"), ("skills/mine/SKILL.md", "x")]);
        let r = reattach(&t, &json!({}), None).unwrap();
        assert_eq!((r.tree, r.settings, r.own, r.restored.len()), (t, json!({}), vec!["mine".to_string()], 0));
    }

    #[test]
    fn a_skill_restored_past_the_registrys_limits_fails() {
        let mut p = pinned();
        for i in 0..520 {
            p.packages[1].files.insert(format!("references/n{i}.md"), b"x".to_vec());
        }
        let t = tree(&[("skills/orx-beta/SKILL.md", "---\nname: orx-beta\n---\n")]);
        let e = reattach(&t, &base_settings(), Some(&p)).unwrap_err();
        assert!(format!("{e:#}").contains("too large") && format!("{e:#}").contains("more than 500 files"), "{e:#}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commands_come_only_from_code_and_are_named_as_orx_names_them() {
        let text = "Use `orx runs --experiment e1` to list runs.\nThe orx can also do things, and orx must wait.\n```bash\norx exp run e1 --backend local && orx logs r1 | tail\norx frobnicate now\n```\n";
        let found = commands_in(text);
        assert!(found.contains(&"runs".to_string()) && found.contains(&"exp run".to_string()) && found.contains(&"logs".to_string()), "{found:?}");
        assert!(found.contains(&"frobnicate (unknown to MROS)".to_string()), "{found:?}");
        assert!(!found.iter().any(|c| c.starts_with("can") || c.starts_with("must")), "prose is not a command: {found:?}");
        // A span that runs over a line break, then prose: as in orx-compute's SKILL.md.
        let across = "Run `orx exp run e1 --config\n{hyperparameters}`. Keep that name, or orx cannot find it.\n";
        assert_eq!(commands_in(across), vec!["exp run".to_string()], "{:?}", commands_in(across));
    }

    #[test]
    fn digests_follow_the_bytes_not_the_order() {
        let a = vec![FileEntry { path: "SKILL.md".into(), sha256: "a".repeat(64), bytes: 1 }, FileEntry { path: "x.py".into(), sha256: "b".repeat(64), bytes: 1 }];
        let mut b = a.clone();
        b.reverse();
        assert_eq!(package_digest(&a), package_digest(&b));
        let mut c = a.clone();
        c[1].sha256 = "c".repeat(64);
        assert_ne!(package_digest(&a), package_digest(&c));
    }

    #[test]
    fn front_matter_gives_the_name_and_description() {
        let (n, d) = front_matter("---\nname: orx-logs\ndescription: \"Read run logs\"\n---\nbody");
        assert_eq!((n.as_deref(), d.as_deref()), (Some("orx-logs"), Some("Read run logs")));
        assert_eq!(front_matter("no front matter"), (None, None));
    }

    #[test]
    fn a_package_with_a_link_is_refused() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(tmp.path().join("SKILL.md"), "---\nname: x\n---\n").unwrap();
        std::os::unix::fs::symlink("/etc/hosts", tmp.path().join("hosts")).unwrap();
        assert!(read_package(tmp.path()).unwrap_err().to_string().contains("symbolic link"));
    }
}

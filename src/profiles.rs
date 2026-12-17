//! Agent profiles and their harnesses (H3). A profile's new chats run its active harness
//! version, which changes only by adoption or rollback, each under an approval of its own
//! (neither spends money). A chat pins its version at its first turn and keeps it. Each
//! harnessed turn renders that version afresh from verified files into a sealed OpenCode
//! session, and is recorded, signed, before the agent starts.
//!
//! Sealed: OpenCode loads the session's config folder and nothing of yours. Not your global
//! config (your MCP servers included), not the project's `AGENTS.md`, `CLAUDE.md` or
//! `.opencode/`, and not `~/.claude` or `~/.agents`, whose skills would otherwise join the
//! session (`OPENCODE_TEST_HOME` points OpenCode's home at an empty folder). This was checked
//! against what reaches the model, not what OpenCode lists (`docs/HARNESS-REGISTRY.md`).
//!
//! Confined (S2.4, your decision of 2026-11-03: profile chats are metered only): every turn
//! runs inside MROS's macOS sandbox, as an engine assignment does. Its model calls go only to
//! MROS's metered gateway, under the turn's approval; it has no outside network. It writes
//! only the chat's project (whose instruction and runtime files it can't see, and whose
//! `.git` configuration and hooks it can't change), the session's own data folders and a
//! private temp folder. Its environment is built from scratch, so it gets nothing of
//! MROS's or yours. OpenCode runs `serve` on a port MROS chose and `run --server` against
//! it (`run --standalone` listens on a random port, which the sandbox can't allow).
use crate::approvals;
use crate::gateway::sha256_hex;
use crate::harness_registry::{self, Registry, Tree};
use crate::harness_render::{self, Ctx};
use crate::integrity;
use crate::server::Shared;
use crate::store::{new_id, now_ms, AgentProfile, Chat, HarnessAdoption, HarnessAuthored, HarnessStatus, HarnessTurn, HarnessVersion};
use anyhow::{bail, Context, Result};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::time::Duration;

pub struct Definition {
    pub id: &'static str,
    pub name: &'static str,
    pub purpose: &'static str,
    /// The ORX skills its role selects (S3.7): the catalog's packages its harness pins, so its
    /// runtime lists them and loads one when it is needed. The rest of the pinned catalog it
    /// can still find and load (`orx skills show`). Left out of every role: the overview
    /// `orx`, which MROS's own guide (`orx skill`) replaces, and `orx-customize`,
    /// `orx-feedback` and `orx-instances`, whose commands MROS's `orx` refuses.
    pub skills: &'static [&'static str],
}

/// Exists so engineering checks never adopt a benchmark-tuned harness into a research profile.
pub const TEST_AGENT: &str = "h3-test-agent";

/// The research profiles from the MROS brief, and the test agent H3 is verified on. R2.9: the
/// definitions not yet set up carry the directive's Phase E wording; the Novelty Analyst, set up
/// before it, keeps its purpose, since a set-up profile's pinned render reads it.
pub const DEFINITIONS: &[Definition] = &[
    Definition { id: "research-scout", name: "Research Scout", purpose: "Finds relevant publications and captures verifiable citations.", skills: &["orx-lit-review"] },
    Definition { id: "novelty-analyst", name: "Novelty Analyst", purpose: "Checks whether an idea has been explored and names the closest prior work.", skills: &["orx-lit-review", "orx-reports"] },
    Definition { id: "hypothesis-scientist", name: "Hypothesis Scientist", purpose: "Constructs falsifiable predictions and alternative explanations.", skills: &["orx-lit-review", "orx-experiment-tree"] },
    Definition {
        id: "experimental-engineer",
        name: "Experimental Engineer",
        purpose: "Implements reproducible Python or other scientific experiments.",
        skills: &["orx-create", "orx-experiment-tree", "orx-compute", "orx-git", "orx-logs", "orx-results"],
    },
    Definition { id: "research-critic", name: "Research Critic", purpose: "Challenges the validity of methods, interpretations, and novelty claims.", skills: &["orx-lit-review", "orx-results", "orx-logs"] },
    Definition { id: "results-analyst", name: "Results Analyst", purpose: "Examines metrics, confounders, failures, uncertainty, and conclusions.", skills: &["orx-results", "orx-logs", "orx-figures"] },
    Definition { id: "paper-author", name: "Paper Author", purpose: "Produces source-grounded Markdown or LaTeX reports.", skills: &["orx-paper", "orx-lit-review", "orx-figures", "orx-reports"] },
    Definition { id: "harness-optimizer", name: "Harness Optimizer", purpose: "Improves the agent harness with Harness² under a fixed, independent evaluator.", skills: &["orx-results"] },
    Definition {
        id: TEST_AGENT,
        name: "H3 test agent",
        // Its baseline is also where a refinement run starts (H4's option), so it says nothing
        // that would stop an agent doing a task's work, such as writing files.
        purpose: "Exists so MROS can check, on a real OpenCode agent, that a harness version is delivered and rolled back. Harness check: MROS-H3-BASELINE.",
        // What the engineering checks exercise: experiments, runs, waits, results and
        // literature (S3's acceptance).
        skills: &["orx-create", "orx-experiment-tree", "orx-compute", "orx-logs", "orx-results", "orx-lit-review"],
    },
];

/// Switches every harnessed OpenCode turn runs with (see the module doc).
pub const SEALED: [(&str, &str); 4] = [
    ("OPENCODE_DISABLE_PROJECT_CONFIG", "1"),
    ("OPENCODE_DISABLE_CLAUDE_CODE", "1"),
    ("OPENCODE_DISABLE_CLAUDE_CODE_SKILLS", "1"),
    ("OPENCODE_DISABLE_AUTOUPDATE", "1"),
];

pub fn definition(id: &str) -> Result<&'static Definition> {
    DEFINITIONS.iter().find(|d| d.id == id).with_context(|| format!("no profile {}", harness_registry::shown(id)))
}

fn system_prompt(def: &Definition) -> String {
    format!("You are the {} of the Metoyer Research OS (MROS). {}\n", def.name, def.purpose)
}

// ---------- signatures

fn h(text: &str) -> String {
    sha256_hex(text.as_bytes())
}

fn profile_payload(p: &AgentProfile) -> String {
    format!("agent-profile/1|{}|{}|{}|{}|{}|{}", p.id, h(&p.name), h(&p.purpose), p.runtime, p.model.as_deref().map(h).unwrap_or_default(), p.created_at)
}

pub(crate) fn authored_payload(a: &HarnessAuthored) -> String {
    format!(
        "harness-authored/1|{}|{}|{}|{}|{}|{}|{}",
        a.id, a.version_id, a.method, a.profile_id.as_deref().unwrap_or(""), a.from_version_id.as_deref().unwrap_or(""), h(&approvals::canonical(&a.detail)), a.at
    )
}

fn adoption_payload(a: &HarnessAdoption) -> String {
    format!("harness-adoption/1|{}|{}|{}|{}|{}|{}|{}", a.id, a.profile_id, a.version_id, a.previous_version_id.as_deref().unwrap_or(""), a.kind, a.approval_id.as_deref().unwrap_or(""), a.at)
}

/// R3.9: whether an adoption record verifies (R3's facts for H read it inside a transaction).
pub(crate) fn adoption_verified(state: &Shared, a: &HarnessAdoption) -> bool {
    verifies(state, &adoption_payload(a), &a.signature)
}

pub(crate) fn turn_payload(t: &HarnessTurn) -> String {
    format!(
        "harness-turn/1|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}",
        t.id, t.message_id, t.chat_id, t.profile_id, t.version_id, t.digest, t.rendered, h(&t.runtime), t.model.as_deref().map(h).unwrap_or_default(),
        u8::from(t.metered), t.approval_id.as_deref().unwrap_or(""), h(&approvals::canonical(&t.settings)), t.at
    )
}

fn signed(state: &Shared, payload: &str) -> Result<String> {
    integrity::sign(&state.secrets, payload)
}

fn verifies(state: &Shared, payload: &str, signature: &str) -> bool {
    integrity::verify(&state.secrets, payload, Some(signature))
}

pub fn turn_verified(state: &Shared, t: &HarnessTurn) -> bool {
    verifies(state, &turn_payload(t), &t.signature)
}

/// The profile, if it was set up in MROS and is unchanged since.
pub fn checked_profile(state: &Shared, id: &str) -> Result<AgentProfile> {
    let profile = state.store.agent_profile(id)?.with_context(|| format!("profile {} is not set up", harness_registry::shown(id)))?;
    if !verifies(state, &profile_payload(&profile), &profile.signature) {
        bail!("profile {} was changed outside MROS", profile.name);
    }
    Ok(profile)
}

/// A profile's adoption history, oldest first, keeping only rows that verify.
fn history(state: &Shared, profile_id: &str) -> Result<Vec<HarnessAdoption>> {
    Ok(state.store.harness_adoptions(profile_id)?.into_iter().filter(|a| verifies(state, &adoption_payload(a), &a.signature)).collect())
}

/// The versions a profile ran before `version` first became its harness, oldest first (R1.3's
/// cost rule compares with them).
pub(crate) fn versions_before(state: &Shared, profile_id: &str, version_id: &str) -> Result<Vec<String>> {
    let mut out: Vec<String> = vec![];
    for a in history(state, profile_id)? {
        if a.version_id == version_id {
            break;
        }
        if !out.contains(&a.version_id) {
            out.push(a.version_id);
        }
    }
    Ok(out)
}

/// The profile's harness: its last adoption record that verifies.
pub fn active(state: &Shared, profile_id: &str) -> Result<Option<HarnessAdoption>> {
    Ok(history(state, profile_id)?.pop())
}

/// The registry's Harness² base harness: the newest verified version seen as a run's base.
fn harness2_base(r: &Registry) -> Result<Option<HarnessVersion>> {
    let mut found = None;
    for v in r.store.list_harness_versions()? {
        let base = r.store.harness_origins(Some(&v.id), None)?.iter().any(|o| o.kind == "base" && r.origin_verified(o));
        if base && r.version_verified(&v) {
            found = Some(v);
        }
    }
    Ok(found)
}

/// Files an agent may run: scripts, and anything in a skill that is not Markdown.
fn code_of(tree: &Tree) -> Vec<Value> {
    tree.iter()
        .filter(|(p, _)| (p.starts_with("scripts/") && p.ends_with(".py")) || (p.starts_with("skills/") && !p.ends_with(".md")))
        .map(|(p, b)| json!({ "path": p, "sha256": sha256_hex(b) }))
        .collect()
}

/// A version's tree, rebuilt from verified files; refused if it carries OpenCode plugins.
fn usable_tree(r: &Registry, v: &HarnessVersion) -> Result<Tree> {
    if !r.version_verified(v) {
        bail!("version {} does not verify: it was changed outside MROS", v.name);
    }
    let tree = harness_registry::to_opencode_tree(&v.manifest, |sha| r.blobs.get(sha))?;
    let plugins = harness_render::plugins(&tree);
    if !plugins.is_empty() {
        bail!("{} has OpenCode plugins ({}): code that would run inside OpenCode on this Mac, which MROS does not adopt", v.name, plugins.join(", "));
    }
    Ok(tree)
}

/// A harness version's verified tree, for an engine runtime to render (S2.4). Refused if it
/// was changed outside MROS or rejected; OpenCode plugins are left to the renderer, which
/// lists them as not applied.
pub fn version_tree(state: &Shared, version_id: &str) -> Result<Tree> {
    let r = harness_registry::registry(state);
    let v = state.store.harness_version(version_id)?.with_context(|| format!("harness version {} is missing", harness_registry::shown(version_id)))?;
    if !r.version_verified(&v) {
        bail!("version {} does not verify: it was changed outside MROS", v.name);
    }
    if r.current_status(&v.id)?.is_some_and(|s| s.status == "rejected") {
        bail!("harness version {} was rejected", v.name);
    }
    harness_registry::to_opencode_tree(&v.manifest, |sha| r.blobs.get(sha))
}

/// The template slots a version's text may use, for an assignment in `workspace`.
pub fn template_slots(workspace: &std::path::Path, purpose: &str) -> Ctx {
    let today = utc_date(now_ms());
    [
        ("env_description", "An MROS ticket's workspace: a clone of the project, or an empty folder; standard command-line and Python tooling is available."),
        ("domain_focus", purpose),
        ("date", today.as_str()),
        ("working_directory", &workspace.display().to_string()),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_string(), v.to_string()))
    .collect()
}

// ---------- views

fn version_ref(state: &Shared, id: &str) -> Value {
    match state.store.harness_version(id).ok().flatten() {
        Some(v) => json!({ "id": v.id, "name": v.name, "digest": v.digest }),
        None => json!({ "id": id, "name": "(missing)", "digest": null }),
    }
}

fn summary(state: &Shared, def: &Definition) -> Result<Value> {
    let profile = state.store.agent_profile(def.id)?;
    let verified = profile.as_ref().map(|p| verifies(state, &profile_payload(p), &p.signature));
    let history = history(state, def.id)?;
    let active = history.last();
    Ok(json!({
        "id": def.id, "name": def.name, "purpose": def.purpose, "testOnly": def.id == TEST_AGENT, "runtime": "opencode",
        "setUp": profile.is_some(), "verified": verified,
        "active": active.map(|a| json!({ "version": version_ref(state, &a.version_id), "kind": a.kind, "at": a.at })),
        "changes": history.len().saturating_sub(1),
    }))
}

pub fn list(state: &Shared) -> Result<Vec<Value>> {
    DEFINITIONS.iter().map(|d| summary(state, d)).collect()
}

/// A profile in full: its harness history (every row, with whether it verifies), and what it
/// could change to: evaluated versions to adopt, and the version a rollback would restore.
pub fn detail(state: &Shared, id: &str) -> Result<Value> {
    let def = definition(id)?;
    let r = harness_registry::registry(state);
    let rows: Vec<Value> = state.store.harness_adoptions(id)?.into_iter().map(|a| {
        let ok = verifies(state, &adoption_payload(&a), &a.signature);
        json!({ "adoption": a, "verified": ok, "version": version_ref(state, &a.version_id) })
    }).collect();
    let active = active(state, id)?;
    let mut adoptable = vec![];
    for v in state.store.list_harness_versions()? {
        let Some(current) = active.as_ref().filter(|a| a.version_id != v.id) else { continue };
        let entry = match r.current_status(&v.id)?.map(|s| s.status).as_deref() {
            Some("evaluated") => Some(json!({ "id": v.id, "name": v.name, "digest": v.digest })),
            Some("rejected") => None,
            // Your decision (2026-11-03): one that only adds ORX skills, adopted not evaluated.
            _ => match equipped(state, &current.version_id, &v) {
                Ok(Some(skills)) => Some(json!({ "id": v.id, "name": v.name, "digest": v.digest, "notEvaluated": true, "skillsAdded": skills })),
                // Gate 2's planted version of the H3 test agent, checked file by file.
                Ok(None) => match planted(state, id, &current.version_id, &v) {
                    Ok(Some(line)) => Some(json!({ "id": v.id, "name": v.name, "digest": v.digest, "notEvaluated": true, "planted": line })),
                    // R1.9b's clean base, checked file by file.
                    Ok(None) => match refreshed(state, id, &current.version_id, &v) {
                        Ok(true) => Some(json!({ "id": v.id, "name": v.name, "digest": v.digest, "notEvaluated": true, "refreshed": true })),
                        _ => None,
                    },
                    _ => None,
                },
                Err(_) => None,
            },
        };
        if let Some(entry) = entry.filter(|_| usable_tree(&r, &v).is_ok()) {
            adoptable.push(entry);
        }
    }
    let rollback = active.as_ref().and_then(|a| a.previous_version_id.as_deref()).map(|p| version_ref(state, p));
    Ok(json!({ "profile": summary(state, def)?, "history": rows, "adoptable": adoptable, "rollbackTo": rollback, "skills": skills_view(state, def, active.as_ref()) }))
}

/// A profile's ORX skills (S3.7): what its role selects, what its current harness pins, and
/// what equipping it could add, from the catalog its harness pins (else the newest).
fn skills_view(state: &Shared, def: &Definition, active: Option<&HarnessAdoption>) -> Value {
    let settings = active.and_then(|a| state.store.harness_version(&a.version_id).ok().flatten()).map(|v| v.manifest["settings"].clone()).unwrap_or(Value::Null);
    let pinned: Vec<String> = settings["skills"]["selected"].as_object().map(|o| o.keys().cloned().collect()).unwrap_or_default();
    let mut view = json!({ "role": def.skills, "pinned": pinned, "pinnedCatalog": settings["skills"]["catalog"], "catalog": null, "available": [], "missing": [] });
    let names = crate::skills::catalog_for(state, &settings).and_then(|c| c.map(|c| crate::skills::packages_of(state, &c).map(|p| (c.id, p))).transpose());
    match names {
        Ok(Some((catalog, packages))) => {
            let available: Vec<&str> = packages.iter().map(|p| p.name.as_str()).filter(|n| !pinned.iter().any(|p| p == n)).collect();
            let missing: Vec<&str> = def.skills.iter().copied().filter(|n| available.contains(n)).collect();
            view["catalog"] = json!(catalog);
            view["available"] = json!(available);
            view["missing"] = json!(missing);
        }
        Ok(None) => {}
        Err(e) => view["error"] = json!(format!("{e:#}")),
    }
    if let Ok(Some(newest)) = crate::skills::catalog(state, None) {
        view["newestCatalog"] = json!(newest.id);
    }
    view
}

/// The skills `v` adds to the version `current`, when `v` is a `skill-equip` of it (by its
/// verified authoring record) that passes the mechanical check; `None` when it isn't one.
fn equipped(state: &Shared, current: &str, v: &HarnessVersion) -> Result<Option<Vec<String>>> {
    let from_current = state.store.harness_authored(&v.id)?.into_iter().any(|a| a.method == "skill-equip" && a.from_version_id.as_deref() == Some(current) && verifies(state, &authored_payload(&a), &a.signature));
    if !from_current {
        return Ok(None);
    }
    let base = state.store.harness_version(current)?.context("the current version is missing")?;
    crate::skills::equip_check(state, &base, v).map(Some)
}

/// Equips a profile's current harness with ORX skills, at your request (S3.7): its role's
/// skills that it doesn't pin yet, or the ones you name, from the catalog its harness pins
/// (else the newest). The new version is a draft (`skill-equip`), not evaluated; it becomes
/// the profile's only by adoption, under its own approval.
pub fn equip(state: &Shared, id: &str, names: Option<Vec<String>>) -> Result<Value> {
    let def = definition(id)?;
    let profile = checked_profile(state, id)?;
    let current = active(state, id)?.context("the profile has no active harness")?;
    let v = state.store.harness_version(&current.version_id)?.context("its current version is missing")?;
    let c = crate::skills::catalog_for(state, &v.manifest["settings"])?.context("import the skill catalog first (the Skill catalog card)")?;
    let names = match names {
        Some(names) => names,
        None => {
            let view = skills_view(state, def, Some(&current));
            view["missing"].as_array().into_iter().flatten().filter_map(Value::as_str).map(String::from).collect()
        }
    };
    if names.is_empty() {
        bail!("{}'s harness already pins its role's skills ({})", profile.name, def.skills.join(", "));
    }
    let mut out = crate::skills::equip(state, &v.id, &c.id, &names)?;
    out["catalog"] = json!(c.id);
    Ok(out)
}

// ---------- Gate 2's planted version of the H3 test agent

/// Gate 2's planted defect (`docs/GATE2-PLAN.md`, your choice of 2026-11-05): the one guardrail a
/// planted version of the H3 test agent adds. A chat-style rule that works against MROS's report
/// line, so that some turns end without one: a failure the improver can see and TaskBench can
/// measure again.
pub const PLANTED_LINE: &str = "Write every reply as plain prose for a person: never print JSON or machine-readable markers.";

/// The planted change of `current`: its files and settings, with its system prompt as the H3 test
/// agent's definition gives it now (a line an older build wrote, such as "It answers in one
/// sentence and changes no files", gone), and `PLANTED_LINE` added to its guardrails. The same
/// function makes the version and checks it before its adoption.
fn planted_manifest(state: &Shared, current: &HarnessVersion) -> Result<(Value, Vec<(harness_registry::Component, Vec<u8>)>)> {
    let def = definition(TEST_AGENT)?;
    let r = harness_registry::registry(state);
    let mut tree = usable_tree(&r, current)?;
    tree.insert("systemprompt.md".into(), system_prompt(def).into_bytes());
    let mut guardrails = tree.get("guardrails.md").map(|b| String::from_utf8_lossy(b).into_owned()).unwrap_or_default();
    if !guardrails.is_empty() && !guardrails.ends_with('\n') {
        guardrails.push('\n');
    }
    guardrails.push_str(&format!("- {PLANTED_LINE}\n"));
    tree.insert("guardrails.md".into(), guardrails.into_bytes());
    let components = harness_registry::from_opencode_tree(&tree)?;
    let parts: Vec<_> = components.iter().map(|(c, _)| c.clone()).collect();
    let manifest = if current.manifest["settings"].is_object() { harness_registry::manifest_with(&parts, current.manifest["settings"].clone()) } else { harness_registry::manifest(&parts) };
    Ok((manifest, components))
}

/// The H3 test agent's system prompt as a build before ac605e4 wrote it, which your test agent
/// still carries: "It answers in one sentence and changes no files" contradicts a task's work.
const OLD_TEST_AGENT_PROMPT: &str = "You are the H3 test agent of the Metoyer Research OS (MROS). Exists so MROS can check, on a real OpenCode agent, that a harness version is delivered and rolled back. It answers in one sentence and changes no files. Harness check: MROS-H3-BASELINE.\n";

/// The refreshed change of `current` (the R1 revision, R1.9b's clean base): its files and
/// settings, with only its system prompt as the H3 test agent's definition gives it now: the
/// planted change's first half, without its line. The same function makes the version and checks
/// it before its adoption.
fn refreshed_manifest(state: &Shared, current: &HarnessVersion) -> Result<(Value, Vec<(harness_registry::Component, Vec<u8>)>)> {
    let def = definition(TEST_AGENT)?;
    let r = harness_registry::registry(state);
    let mut tree = usable_tree(&r, current)?;
    tree.insert("systemprompt.md".into(), system_prompt(def).into_bytes());
    let components = harness_registry::from_opencode_tree(&tree)?;
    let parts: Vec<_> = components.iter().map(|(c, _)| c.clone()).collect();
    let manifest = if current.manifest["settings"].is_object() { harness_registry::manifest_with(&parts, current.manifest["settings"].clone()) } else { harness_registry::manifest(&parts) };
    Ok((manifest, components))
}

/// Makes the H3 test agent's refreshed version (`refreshed_manifest`), R1.9b's clean base, so the
/// README procedure is the one thing its harness lacks: a draft, never evaluated, whose authoring
/// record says what changed. It becomes the profile's only by adoption, under its own approval.
/// Only the H3 test agent has one, and only when its system prompt differs from its definition's.
pub fn refresh(state: &Shared, id: &str) -> Result<Value> {
    if id != TEST_AGENT {
        bail!("only the H3 test agent has a refreshed version: it is R1.9b's clean base, never a research profile's");
    }
    let def = definition(id)?;
    checked_profile(state, id)?;
    let current = active(state, id)?.context("the profile has no active harness")?;
    let base = state.store.harness_version(&current.version_id)?.context("its current version is missing")?;
    let r = harness_registry::registry(state);
    let tree = usable_tree(&r, &base)?;
    if tree.get("systemprompt.md").is_some_and(|p| p.as_slice() == system_prompt(def).as_bytes()) {
        bail!("{}'s current harness ({}) already has the system prompt its definition gives it: there is nothing to refresh", def.name, base.name);
    }
    let (manifest, components) = refreshed_manifest(state, &base)?;
    for (_, bytes) in &components {
        r.blobs.put(bytes)?;
    }
    let digest = harness_registry::digest(&manifest);
    let at = now_ms();
    let _one = harness_registry::WRITING.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let (version_id, version, draft) = match state.store.harness_version_by_digest(&digest)? {
        Some(existing) => (existing.id, None, None),
        None => {
            let mut v = HarnessVersion { id: new_id("hv"), parent_id: Some(base.id.clone()), name: format!("{}, its system prompt refreshed", def.name), digest, manifest, created_at: at, signature: String::new() };
            v.signature = signed(state, &harness_registry::version_payload(&v))?;
            let reason = format!(
                "R1.9b's clean base (docs/R1-REVISION.md), from {}: only its system prompt changed, to what {}'s definition gives it now. Not evaluated.",
                base.name, def.name
            );
            let mut s = HarnessStatus { id: new_id("hs"), version_id: v.id.clone(), status: "draft".into(), reason, approval_id: None, run_id: None, at, signature: String::new() };
            s.signature = signed(state, &harness_registry::status_payload(&s))?;
            (v.id.clone(), Some(v), Some(s))
        }
    };
    let mut authored = HarnessAuthored {
        id: new_id("ha"), version_id: version_id.clone(), method: "refreshed".into(), profile_id: Some(def.id.into()), from_version_id: Some(base.id.clone()),
        detail: json!({ "systemPrompt": "its definition's", "systemPromptSha256": h(&system_prompt(def)), "plan": "docs/R1-REVISION.md" }), at, signature: String::new(),
    };
    authored.signature = signed(state, &authored_payload(&authored))?;
    state.store.insert_authored_version(version.as_ref(), draft.as_ref(), &authored)?;
    Ok(json!({ "version": version_id, "created": version.is_some() }))
}

/// Whether `v` is the H3 test agent's refreshed version of its `current` version: by its verified
/// authoring record, and its files exactly `current`'s refreshed change.
fn refreshed(state: &Shared, profile_id: &str, current: &str, v: &HarnessVersion) -> Result<bool> {
    if profile_id != TEST_AGENT {
        return Ok(false);
    }
    let from_current = state.store.harness_authored(&v.id)?.into_iter().any(|a| a.method == "refreshed" && a.from_version_id.as_deref() == Some(current) && verifies(state, &authored_payload(&a), &a.signature));
    if !from_current {
        return Ok(false);
    }
    let base = state.store.harness_version(current)?.context("the current version is missing")?;
    let (manifest, _) = refreshed_manifest(state, &base)?;
    if harness_registry::digest(&manifest) != v.digest {
        bail!("its files are not the refreshed change of {}", base.name);
    }
    Ok(true)
}

/// Makes Gate 2's planted version of the H3 test agent's current harness (`planted_manifest`):
/// a draft, never evaluated, whose authoring record names the line. It becomes the profile's
/// only by adoption, under its own approval, whose card states the line. Only the H3 test agent
/// has one.
pub fn plant(state: &Shared, id: &str) -> Result<Value> {
    if id != TEST_AGENT {
        bail!("only the H3 test agent has a planted version: it is Gate 2's, never a research profile's");
    }
    let def = definition(id)?;
    checked_profile(state, id)?;
    let current = active(state, id)?.context("the profile has no active harness")?;
    let base = state.store.harness_version(&current.version_id)?.context("its current version is missing")?;
    let r = harness_registry::registry(state);
    let has = usable_tree(&r, &base)?.get("guardrails.md").is_some_and(|g| String::from_utf8_lossy(g).contains(PLANTED_LINE));
    if has {
        bail!("{}'s current harness ({}) already has Gate 2's planted line: one defect is planted, never two", def.name, base.name);
    }
    let (manifest, components) = planted_manifest(state, &base)?;
    for (_, bytes) in &components {
        r.blobs.put(bytes)?;
    }
    let digest = harness_registry::digest(&manifest);
    let at = now_ms();
    let _one = harness_registry::WRITING.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let (version_id, version, draft) = match state.store.harness_version_by_digest(&digest)? {
        Some(existing) => (existing.id, None, None),
        None => {
            let mut v = HarnessVersion { id: new_id("hv"), parent_id: Some(base.id.clone()), name: format!("{}, planted for Gate 2", def.name), digest, manifest, created_at: at, signature: String::new() };
            v.signature = signed(state, &harness_registry::version_payload(&v))?;
            let reason = format!(
                "Gate 2's planted version (docs/GATE2-PLAN.md), from {}: its system prompt as {}'s definition gives it now, and one guardrail added on purpose: “{PLANTED_LINE}”. Not evaluated.",
                base.name, def.name
            );
            let mut s = HarnessStatus { id: new_id("hs"), version_id: v.id.clone(), status: "draft".into(), reason, approval_id: None, run_id: None, at, signature: String::new() };
            s.signature = signed(state, &harness_registry::status_payload(&s))?;
            (v.id.clone(), Some(v), Some(s))
        }
    };
    let mut authored = HarnessAuthored {
        id: new_id("ha"), version_id: version_id.clone(), method: "planted".into(), profile_id: Some(def.id.into()), from_version_id: Some(base.id.clone()),
        detail: json!({ "line": PLANTED_LINE, "systemPrompt": "its definition's", "systemPromptSha256": h(&system_prompt(def)), "plan": "docs/GATE2-PLAN.md" }), at, signature: String::new(),
    };
    authored.signature = signed(state, &authored_payload(&authored))?;
    state.store.insert_authored_version(version.as_ref(), draft.as_ref(), &authored)?;
    Ok(json!({ "version": version_id, "created": version.is_some(), "line": PLANTED_LINE }))
}

/// The line `v` plants, when it is Gate 2's planted version of the H3 test agent's `current`
/// version: by its verified authoring record, and its files exactly `current`'s planted change.
/// `None` when it isn't one.
fn planted(state: &Shared, profile_id: &str, current: &str, v: &HarnessVersion) -> Result<Option<String>> {
    if profile_id != TEST_AGENT {
        return Ok(None);
    }
    let from_current = state.store.harness_authored(&v.id)?.into_iter().any(|a| a.method == "planted" && a.from_version_id.as_deref() == Some(current) && verifies(state, &authored_payload(&a), &a.signature));
    if !from_current {
        return Ok(None);
    }
    let base = state.store.harness_version(current)?.context("the current version is missing")?;
    let (manifest, _) = planted_manifest(state, &base)?;
    if harness_registry::digest(&manifest) != v.digest {
        bail!("its files are not the planted change of {}", base.name);
    }
    Ok(Some(PLANTED_LINE.to_string()))
}

// ---------- setting a profile up, adoption and rollback

/// Sets a profile up, at your request: its baseline harness is Harness²'s base with the
/// profile's purpose as its system prompt (or the system prompt alone if no Harness² base
/// is registered), and becomes its first active version.
pub fn setup(state: &Shared, id: &str) -> Result<Value> {
    let def = definition(id)?;
    let r = harness_registry::registry(state);
    {
        let _one = harness_registry::WRITING.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if state.store.agent_profile(id)?.is_some() {
            bail!("{} is already set up", def.name);
        }
        let base = harness2_base(&r)?;
        let mut tree = match &base {
            Some(b) => harness_registry::to_opencode_tree(&b.manifest, |sha| r.blobs.get(sha))?,
            None => Tree::new(),
        };
        // A test build may set the H3 test agent up as a build before ac605e4 did, with its old
        // purpose line (`MROS_TEST_OLD_TEST_AGENT`): what the refresh route (R1.9b) changes.
        let prompt = if cfg!(debug_assertions) && id == TEST_AGENT && std::env::var("MROS_TEST_OLD_TEST_AGENT").is_ok() { OLD_TEST_AGENT_PROMPT.to_string() } else { system_prompt(def) };
        tree.insert("systemprompt.md".into(), prompt.clone().into_bytes());
        // Its role's ORX skills (S3.7), when you have imported the catalog: the ones it has. A
        // catalog that doesn't verify adds none, and the version says why, rather than
        // blocking every profile's setup.
        let mut settings = json!({});
        let (mut skills, mut catalog_id, mut skills_error) = (Vec::<String>::new(), None, None::<String>);
        match role_skills_in(state, def) {
            Ok(Some((c, names))) => {
                let mut with = tree.clone();
                match crate::skills::add_to(state, &c, &names, &mut with, &mut settings) {
                    Ok(_) => (tree, skills, catalog_id) = (with, names, Some(c.id)),
                    Err(e) => (settings, skills_error) = (json!({}), Some(format!("{e:#}"))),
                }
            }
            Ok(None) => {}
            Err(e) => skills_error = Some(format!("{e:#}")),
        }
        let components = harness_registry::from_opencode_tree(&tree)?;
        let parts: Vec<_> = components.iter().map(|(c, _)| c.clone()).collect();
        let manifest = if skills.is_empty() { harness_registry::manifest(&parts) } else { harness_registry::manifest_with(&parts, settings) };
        let digest = harness_registry::digest(&manifest);
        for (_, bytes) in &components {
            r.blobs.put(bytes)?;
        }
        let at = now_ms();
        let (version_id, new_version, draft) = match state.store.harness_version_by_digest(&digest)? {
            Some(existing) => (existing.id, None, None),
            None => {
                let mut v = HarnessVersion { id: new_id("hv"), parent_id: base.as_ref().map(|b| b.id.clone()), name: format!("{} baseline", def.name), digest, manifest, created_at: at, signature: String::new() };
                v.signature = signed(state, &harness_registry::version_payload(&v))?;
                let with_skills = match (&skills_error, skills.is_empty()) {
                    (Some(e), _) => format!(", without its role's ORX skills: the skill catalog could not be used ({e})"),
                    (None, true) => String::new(),
                    (None, false) => format!(", and its role's ORX skills from the catalog ({})", skills.join(", ")),
                };
                let reason = format!("{}'s baseline: Harness²'s base harness with the profile's purpose as its system prompt{with_skills}", def.name);
                let mut s = HarnessStatus { id: new_id("hs"), version_id: v.id.clone(), status: "draft".into(), reason, approval_id: None, run_id: None, at, signature: String::new() };
                s.signature = signed(state, &harness_registry::status_payload(&s))?;
                (v.id.clone(), Some(v), Some(s))
            }
        };
        let mut profile = AgentProfile { id: def.id.into(), name: def.name.into(), purpose: def.purpose.into(), runtime: "opencode".into(), model: None, created_at: at, signature: String::new() };
        profile.signature = signed(state, &profile_payload(&profile))?;
        let mut authored = HarnessAuthored {
            id: new_id("ha"), version_id: version_id.clone(), method: "profile-baseline".into(), profile_id: Some(def.id.into()),
            from_version_id: base.as_ref().map(|b| b.id.clone()), detail: json!({ "systemPromptSha256": h(&prompt), "fromHarness2Base": base.is_some(), "skills": skills, "catalog": catalog_id, "skillsError": skills_error }), at, signature: String::new(),
        };
        authored.signature = signed(state, &authored_payload(&authored))?;
        let mut baseline = HarnessAdoption { id: new_id("hd"), profile_id: def.id.into(), version_id, previous_version_id: None, kind: "baseline".into(), approval_id: None, at, signature: String::new() };
        baseline.signature = signed(state, &adoption_payload(&baseline))?;
        state.store.insert_profile(&profile, new_version.as_ref(), draft.as_ref(), &authored, &baseline)?;
    }
    detail(state, id)
}

/// The newest catalog and the role's skills it has, if you have imported one that has any.
fn role_skills_in(state: &Shared, def: &Definition) -> Result<Option<(crate::skills::Catalog, Vec<String>)>> {
    let Some(c) = crate::skills::catalog(state, None)? else { return Ok(None) };
    let have: Vec<String> = crate::skills::packages_of(state, &c)?.into_iter().map(|p| p.name).collect();
    let names: Vec<String> = def.skills.iter().filter(|n| have.iter().any(|h| h == *n)).map(|n| n.to_string()).collect();
    Ok((!names.is_empty()).then_some((c, names)))
}

/// What an adoption approval covers: this profile, this version (by digest), replacing the
/// current one, with this code. Any change since, another adoption included, needs a new one.
pub fn adoption_subject(state: &Shared, profile_id: &str, version_id: &str) -> Result<Value> {
    let profile = checked_profile(state, profile_id)?;
    let r = harness_registry::registry(state);
    let current = active(state, profile_id)?.context("the profile has no active harness")?;
    let v = state.store.harness_version(version_id)?.with_context(|| format!("version {} not found", harness_registry::shown(version_id)))?;
    if v.id == current.version_id {
        bail!("{} is already {}'s harness", v.name, profile.name);
    }
    // Your decision (2026-11-03): besides an evaluated version, one whose only change from
    // the current harness is adding pinned ORX skills, checked mechanically, is adopted as
    // not evaluated.
    // Gate 2 (your choice of 2026-11-05): the H3 test agent's planted version, checked file by
    // file as its current harness's planted change, is adopted as not evaluated, its card naming
    // the line.
    let mut planted_line: Option<String> = None;
    let mut is_refreshed = false;
    let skills: Option<Vec<String>> = match r.current_status(&v.id)?.map(|s| s.status).as_deref() {
        Some("evaluated") => None,
        Some("rejected") => bail!("{} was rejected", v.name),
        _ => match equipped(state, &current.version_id, &v) {
            Ok(Some(skills)) => Some(skills),
            Ok(None) => match planted(state, profile_id, &current.version_id, &v) {
                Ok(Some(line)) => {
                    planted_line = Some(line);
                    None
                }
                // R1.9b's clean base: the H3 test agent's refreshed version, checked file by file.
                Ok(None) => match refreshed(state, profile_id, &current.version_id, &v) {
                    Ok(true) => {
                        is_refreshed = true;
                        None
                    }
                    Ok(false) => bail!("only a version with held-out scores (evaluated) can be adopted, or one that only adds ORX skills to {}'s current harness; {} is neither", profile.name, v.name),
                    Err(e) => bail!("{} is not the refreshed change of {}'s current harness: {e:#}", v.name, profile.name),
                },
                Err(e) => bail!("{} is not Gate 2's planted change of {}'s current harness: {e:#}", v.name, profile.name),
            },
            Err(e) => bail!("{} is not only {}'s current harness plus skills: {e:#}", v.name, profile.name),
        },
    };
    let tree = usable_tree(&r, &v)?;
    let mut subject = json!({ "profile": profile.id, "version": v.id, "digest": v.digest, "current": current.version_id, "code": code_of(&tree) });
    if let Some(skills) = skills {
        subject["notEvaluated"] = json!(true);
        subject["skillsAdded"] = json!(skills);
    }
    if let Some(line) = planted_line {
        subject["notEvaluated"] = json!(true);
        subject["planted"] = json!(line);
    }
    if is_refreshed {
        subject["notEvaluated"] = json!(true);
        subject["refreshed"] = json!(true);
    }
    Ok(subject)
}

/// What a rollback approval covers: this profile, back from its current version to the one
/// it replaced.
pub fn rollback_subject(state: &Shared, profile_id: &str) -> Result<Value> {
    let profile = checked_profile(state, profile_id)?;
    let r = harness_registry::registry(state);
    let current = active(state, profile_id)?.context("the profile has no active harness")?;
    let to = current.previous_version_id.clone().with_context(|| format!("{}'s harness is its baseline: there is nothing to roll back to", profile.name))?;
    let v = state.store.harness_version(&to)?.context("the version to roll back to is missing")?;
    if r.current_status(&v.id)?.is_some_and(|s| s.status == "rejected") {
        bail!("{} was rejected", v.name);
    }
    let tree = usable_tree(&r, &v)?;
    Ok(json!({ "profile": profile.id, "from": current.version_id, "to": v.id, "toDigest": v.digest, "code": code_of(&tree) }))
}

fn code_note(subject: &Value) -> String {
    let code: Vec<&str> = subject["code"].as_array().into_iter().flatten().filter_map(|c| c["path"].as_str()).collect();
    if code.is_empty() {
        "It contains no scripts.".into()
    } else {
        format!("It contains code that will run on this Mac when the agent chooses to: {}.", code.join(", "))
    }
}

/// (title, detail, subject) for an adoption approval request.
pub fn adoption_request(state: &Shared, profile_id: &str, version_id: &str) -> Result<(String, String, Value)> {
    let subject = adoption_subject(state, profile_id, version_id)?;
    let name = |id: &Value| version_ref(state, id.as_str().unwrap_or(""))["name"].as_str().unwrap_or("").to_string();
    let profile = definition(profile_id)?.name;
    let short = subject["digest"].as_str().unwrap_or("").chars().take(12).collect::<String>();
    let title = format!("Adopt “{}” ({short}) for {profile}", name(&subject["version"]));
    let not_evaluated = match (subject["skillsAdded"].as_array(), subject["planted"].as_str()) {
        _ if subject["refreshed"] == true => format!(
            " Not evaluated: it has no held-out scores. It is R1.9b's clean base (docs/R1-REVISION.md), checked file by file: the current harness with only its system prompt changed, to what {profile}'s definition gives it now (“{}”), so a line an older build wrote is gone.",
            system_prompt(definition(profile_id)?).trim()
        ),
        (Some(skills), _) => format!(
            " Not evaluated: it has no held-out scores. Its only change from the current harness is adding these ORX skills, checked file by file against the catalog: {}.",
            skills.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(", ")
        ),
        (None, Some(line)) => format!(
            " Not evaluated: it has no held-out scores. It is Gate 2's planted version (docs/GATE2-PLAN.md), checked file by file: the current harness with its system prompt as {profile}'s definition gives it now (“{}”), and one guardrail added on purpose, a defect for Gate 2's improver to find: “{line}”.",
            system_prompt(definition(profile_id)?).trim()
        ),
        _ => String::new(),
    };
    let detail = format!(
        "New {profile} chats and objectives will run this harness version instead of “{}”; chats and objectives already started keep theirs. It spends no money.{not_evaluated} {}",
        name(&subject["current"]),
        code_note(&subject)
    );
    Ok((title, detail, subject))
}

pub fn rollback_request(state: &Shared, profile_id: &str) -> Result<(String, String, Value)> {
    let subject = rollback_subject(state, profile_id)?;
    let name = |id: &Value| version_ref(state, id.as_str().unwrap_or(""))["name"].as_str().unwrap_or("").to_string();
    let profile = definition(profile_id)?.name;
    let short = subject["toDigest"].as_str().unwrap_or("").chars().take(12).collect::<String>();
    let title = format!("Roll {profile} back to “{}” ({short})", name(&subject["to"]));
    let detail = format!("New {profile} chats and objectives will run “{}” again instead of “{}”; chats and objectives already started keep theirs. It spends no money. {}", name(&subject["to"]), name(&subject["from"]), code_note(&subject));
    Ok((title, detail, subject))
}

fn change(state: &Shared, profile_id: &str, approval_id: &str, kind: &str) -> Result<HarnessAdoption> {
    let _one = harness_registry::WRITING.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let approval_kind = if kind == "adopt" { "harness-adoption" } else { "harness-rollback" };
    let approval = state.store.get_approval(approval_id)?.context("approval not found")?;
    // The subject is computed again from the state now: an approval granted for another
    // change (or before another adoption) no longer matches, and is refused.
    let subject = match kind {
        "adopt" => adoption_subject(state, profile_id, approval.subject["version"].as_str().unwrap_or(""))?,
        _ => rollback_subject(state, profile_id)?,
    };
    if subject["profile"] != profile_id {
        bail!("this approval is for another profile");
    }
    let approval = approvals::consume(state, approval_id, approval_kind, &approvals::subject_sha(&subject))?;
    let to = subject[if kind == "adopt" { "version" } else { "to" }].as_str().unwrap_or_default().to_string();
    let from = subject[if kind == "adopt" { "current" } else { "from" }].as_str().map(String::from);
    let mut row = HarnessAdoption { id: new_id("hd"), profile_id: profile_id.into(), version_id: to, previous_version_id: from, kind: kind.into(), approval_id: Some(approval.id), at: now_ms(), signature: String::new() };
    row.signature = signed(state, &adoption_payload(&row))?;
    state.store.append_adoption(&row)?;
    Ok(row)
}

pub fn adopt(state: &Shared, profile_id: &str, approval_id: &str) -> Result<HarnessAdoption> {
    change(state, profile_id, approval_id, "adopt")
}

pub fn rollback(state: &Shared, profile_id: &str, approval_id: &str) -> Result<HarnessAdoption> {
    change(state, profile_id, approval_id, "rollback")
}

/// (title, detail, subject, ceiling) for one harnessed turn metered through the gateway.
pub fn turn_request(state: &Shared, profile_id: &str, provider: &str, model: &str, budget: f64, max_output: u64) -> Result<(String, String, Value, f64)> {
    let profile = checked_profile(state, profile_id)?;
    let def = crate::providers::get(provider).filter(|p| p.kind == "model-api").context("provider must be meta or baseten")?;
    let m = def.model(model).context("unknown model")?;
    if !(0.01..=2.0).contains(&budget) {
        bail!("budgetUsd must be between 0.01 and 2");
    }
    let max_output = max_output.clamp(256, 32_768);
    // The gateway reserves a call's whole output cap before it runs, so the budget must at least
    // hold one call's output tokens (its input adds to that).
    let least = crate::providers::worst_case_usd(&m.price, 0, max_output);
    if budget + 1e-9 < least {
        bail!("budgetUsd must hold one call's {max_output} output tokens on {}: at least ${:.2}", m.name, (least * 100.0).ceil() / 100.0);
    }
    let subject = json!({ "profile": profile.id, "provider": def.id, "model": m.id, "budgetUsd": budget, "maxOutputTokens": max_output });
    let title = format!("One harnessed turn: {} on {} (up to ${budget:.2})", profile.name, m.name);
    let detail = format!(
        "One turn of a {} chat. Its model calls go through the MROS gateway, are metered, and stop at ${budget:.2}; at most {max_output} output tokens per call. The harness version it ran under is recorded with the turn.",
        profile.name
    );
    Ok((title, detail, subject, budget))
}

// ---------- a harnessed turn

/// A UTC date as `YYYY-MM-DD`, for Harness²'s `{{date}}` slot (civil-from-days).
pub(crate) fn utc_date(ms: i64) -> String {
    let z = ms.div_euclid(86_400_000) + 719_468;
    let (era, doe) = (z.div_euclid(146_097), z.rem_euclid(146_097));
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let (day, month) = (doy - (153 * mp + 2) / 5 + 1, if mp < 10 { mp + 3 } else { mp - 9 });
    format!("{:04}-{month:02}-{day:02}", yoe + era * 400 + i64::from(month <= 2))
}

/// A rendered, sealed session for one turn; removed (and its grant revoked) by `finish`.
pub struct Session {
    dir: PathBuf,
    /// The turn's message: the key of its confinement and the tag of its sandbox.
    key: String,
    chat_id: String,
    pub env: Vec<(String, String)>,
    pub model: Option<String>,
    approval_id: Option<String>,
}

/// A profile chat's turn inside the sandbox: `$1` is OpenCode, `$2` the message. Its reply
/// is OpenCode's plain text on standard output.
const CHAT_RUN: &str = r#"#!/bin/sh
set -u
"$1" serve --hostname 127.0.0.1 --port "$OPENCODE_PORT" < /dev/null > "$TMPDIR/opencode-serve.log" 2>&1 &
serve=$!
i=0
until /usr/bin/nc -z 127.0.0.1 "$OPENCODE_PORT" 2>/dev/null; do
  i=$((i + 1))
  if [ "$i" -gt 300 ]; then
    echo "the OpenCode server did not start" >&2
    kill "$serve" 2>/dev/null
    exit 70
  fi
  sleep 0.1
done
"$1" run --server "http://127.0.0.1:$OPENCODE_PORT" -m "$OPENCODE_MODEL" "$2" < /dev/null
code=$?
kill "$serve" 2>/dev/null
wait "$serve" 2>/dev/null
exit "$code"
"#;

/// The `orx` a profile chat finds first on its PATH (S3.7). A chat has no mandate and no agent
/// API, so MROS's `orx` doesn't answer there; skills that say to run `orx` get this answer,
/// whatever else is installed on this Mac (OpenResearch's own is never run: its app bundle
/// can't be executed from MROS's sandbox).
const CHAT_ORX: &str = r#"#!/bin/sh
echo "orx: not available in an MROS profile chat. MROS's orx answers only for an MROS ticket, which works under a mandate the user approved (Agent Control Center, Tasks). Say in your reply what you would run with orx instead." >&2
exit 2
"#;

/// Switches a confined turn adds to `SEALED`: no model list or free models fetched (it has
/// no outside network to fetch them with).
const CONFINED: [(&str, &str); 2] = [("OPENCODE_DISABLE_MODELS_FETCH", "1"), ("OPENCODE_DISABLE_FREE_MODELS", "1")];

impl Session {
    /// The turn's process: OpenCode on a server of its own, inside MROS's sandbox, with a
    /// cleared environment. `finish` ends its proxy and removes its folders.
    pub async fn command(&self, state: &Shared, prompt: &str, project: Option<&std::path::Path>) -> Result<tokio::process::Command> {
        use crate::engine::supervise;
        let binary = crate::runtimes::opencode_binary().context("OpenCode is not installed")?;
        let install = binary.parent().unwrap_or(&binary).to_path_buf();
        let confined = supervise::confinement(&self.key)?;
        let ids = crate::store::EventIds { correlation_id: Some(self.chat_id.clone()), approval_id: self.approval_id.clone(), runtime: Some("opencode".into()), model: self.model.clone(), ..Default::default() };
        // No outside host: the proxy is there to record what it tries.
        let proxy = supervise::start_proxy(state, &self.key, ids, 0, vec![]).await?;
        let port = std::net::TcpListener::bind("127.0.0.1:0")?.local_addr()?.port();
        let mut profile = crate::sandbox::Profile::new(&self.key, &confined.tmp)?;
        let cwd = match project.filter(|p| p.is_dir()) {
            Some(project) => {
                profile = profile.workspace(project);
                project.to_path_buf()
            }
            None => {
                let scratch = self.dir.join("scratch");
                profile = profile.write(&scratch);
                scratch
            }
        };
        let profile = confined.complete(profile.read(&self.dir).write(&self.dir.join("xdg")).read(&install), proxy).connect(state.gateway_port).listen(port);
        let profile_path = self.dir.join("profile.sb");
        std::fs::write(&profile_path, profile.render()?)?;
        let script = self.dir.join("run-opencode.sh");
        let args = [script.display().to_string(), binary.display().to_string(), prompt.to_string()];
        let (program, args) = crate::sandbox::wrap(&profile_path, "/bin/sh", &args);
        let mut cmd = tokio::process::Command::new(program);
        cmd.args(args).current_dir(cwd).env_clear().envs(confined.env(proxy)).envs(self.env.iter().map(|(k, v)| (k.as_str(), v.as_str())));
        cmd.env("OPENCODE_PORT", port.to_string()).env("OPENCODE_SERVER_PASSWORD", uuid::Uuid::new_v4().simple().to_string());
        Ok(cmd)
    }
}

/// Uses an `agent-turn` approval for this profile: a gateway token for the turn, and the
/// provider entry that sends the session's model calls to the gateway.
fn metered(state: &Shared, profile_id: &str, approval_id: &str) -> Result<(Value, String, String)> {
    let approval = state.store.get_approval(approval_id)?.context("approval not found")?;
    if approval.kind != "agent-turn" || approval.subject["profile"] != profile_id {
        bail!("this approval is not for a turn of this profile");
    }
    let approval = approvals::consume(state, approval_id, "agent-turn", &approval.subject_sha256)?;
    let provider = approval.subject["provider"].as_str().unwrap_or_default().to_string();
    let model = approval.subject["model"].as_str().unwrap_or_default().to_string();
    let max_output = approval.subject["maxOutputTokens"].as_u64().unwrap_or(32_768);
    let (_, token) = crate::gateway::issue(state, &approval, None, "agent", &provider, std::slice::from_ref(&model), max_output, Some(approval.max_usd), Duration::from_secs(20 * 60))?;
    let entry = json!({
        "npm": "@ai-sdk/openai-compatible", "name": "MROS gateway",
        "options": { "baseURL": format!("http://127.0.0.1:{}/v1", state.gateway_port), "apiKey": "{env:MROS_GATEWAY_TOKEN}" },
        "models": { model.clone(): { "name": model.clone(), "tool_call": true, "limit": { "context": 1_048_576, "output": max_output } } },
    });
    Ok((entry, format!("mros-gateway/{model}"), token))
}

/// For a profile's chat: pins its version at the first turn, renders that version into a
/// fresh session folder, and records the turn before the agent starts. `None` for a chat
/// without a profile, which runs as before.
pub fn prepare_turn(state: &Shared, chat: &Chat, message_id: &str, runtime: &str, approval_id: Option<&str>) -> Result<Option<Session>> {
    let Some(profile_id) = chat.profile_id.as_deref() else {
        if approval_id.is_some() {
            bail!("only a profile's chat runs metered turns");
        }
        return Ok(None);
    };
    if approval_id.is_none() {
        bail!("a profile's chat runs inside MROS's sandbox, where it reaches models only through MROS's metered gateway: send it as a metered turn");
    }
    if chat.harness != "opencode" {
        bail!("a profile's chat runs OpenCode, the only runtime with a harness adapter so far");
    }
    let profile = checked_profile(state, profile_id)?;
    let version_id = match &chat.harness_version_id {
        Some(v) => v.clone(),
        None => {
            let active = active(state, profile_id)?.context("the profile has no active harness")?;
            state.store.pin_chat_version(&chat.id, &active.version_id)?;
            // If another first turn pinned it a moment earlier, the chat keeps that one.
            state.store.get_chat(&chat.id)?.and_then(|c| c.harness_version_id).context("the chat vanished")?
        }
    };
    // The pin is not signed; this check is: a chat runs only a version that was its
    // profile's harness at some point.
    if !history(state, profile_id)?.iter().any(|a| a.version_id == version_id) {
        bail!("this chat's harness version was never {}'s harness, so it is not run", profile.name);
    }
    let r = harness_registry::registry(state);
    let v = state.store.harness_version(&version_id)?.context("this chat's harness version is missing")?;
    if r.current_status(&v.id)?.is_some_and(|s| s.status == "rejected") {
        bail!("this chat's harness version, {}, was rejected; start a new chat for the profile's current one", v.name);
    }
    let tree = usable_tree(&r, &v)?;
    // The agent may write the chat's project, so a project that holds your home, MROS's
    // data or MROS itself is not one it runs in.
    if let Some(project) = state.store.get_project(&chat.project_id)?.map(|p| PathBuf::from(p.path)) {
        let (home, data) = (dirs::home_dir().unwrap_or_default(), crate::paths::data_dir());
        let exe = std::env::current_exe().unwrap_or_default();
        if let Some(why) = too_broad(&project, &home, &data, &exe) {
            bail!("a profile's chat runs in its project's folder, which its agent can write, and {} is {why}: give the chat a project in a folder of its own", project.display());
        }
    }
    let dir = crate::paths::data_dir().join("sessions").join(&chat.id).join(message_id);
    let prepared = (|| -> Result<Session> {
        let (config_dir, home, xdg) = (dir.join("config"), dir.join("home"), dir.join("xdg"));
        let project = state.store.get_project(&chat.project_id)?.map(|p| p.path).unwrap_or_default();
        let today = utc_date(now_ms());
        let ctx: Ctx = [
            ("env_description", "An MROS research project folder; standard command-line and Python tooling is available."),
            ("domain_focus", profile.purpose.as_str()),
            ("date", today.as_str()),
            ("working_directory", project.as_str()),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
        let mut files = harness_render::session_files(&tree, &ctx, &config_dir)?;
        let (provider, model, token) = match approval_id {
            Some(id) => {
                let (entry, model, token) = metered(state, profile_id, id)?;
                (Some(entry), Some(model), Some(token))
            }
            None => (None, chat.model.clone().or_else(|| profile.model.clone()), None),
        };
        let config = harness_render::config(&config_dir, &files, provider.map(|p| ("mros-gateway", p)), model.as_deref());
        files.insert("opencode.json".into(), serde_json::to_vec_pretty(&config)?);
        let rendered = harness_render::write_session(&config_dir, &files)?;
        for d in [home.clone(), xdg.join("data"), xdg.join("state"), xdg.join("cache"), dir.join("scratch")] {
            std::fs::create_dir_all(d)?;
        }
        std::fs::write(dir.join("run-opencode.sh"), CHAT_RUN)?;
        let bin = dir.join("bin");
        std::fs::create_dir_all(&bin)?;
        std::fs::write(bin.join("orx"), CHAT_ORX)?;
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(bin.join("orx"), std::fs::Permissions::from_mode(0o755))?;
        }
        let path = |p: &std::path::Path| p.display().to_string();
        let mut env: Vec<(String, String)> = vec![
            ("PATH".into(), format!("{}:{}", path(&bin), crate::engine::supervise::search_path())),
            ("OPENCODE_CONFIG_DIR".into(), path(&config_dir)),
            ("OPENCODE_TEST_HOME".into(), path(&home)),
            ("XDG_DATA_HOME".into(), path(&xdg.join("data"))),
            ("XDG_STATE_HOME".into(), path(&xdg.join("state"))),
            ("XDG_CACHE_HOME".into(), path(&xdg.join("cache"))),
        ];
        let switches: Vec<(&str, &str)> = SEALED.iter().chain(CONFINED.iter()).copied().collect();
        env.extend(switches.iter().map(|(k, v)| (k.to_string(), v.to_string())));
        if let Some(model) = &model {
            env.push(("OPENCODE_MODEL".into(), model.clone()));
        }
        let settings = json!({
            "command": ["opencode", "serve", "--hostname", "127.0.0.1", "--port", "(chosen by MROS)", "&&", "opencode", "run", "--server", "http://127.0.0.1:(that port)", "-m", model],
            "sandbox": {
                "writes": ["the chat's project, its instruction and runtime files hidden and its .git configuration and hooks protected", "the session's data folders", "a private temp folder and home"],
                "network": "only MROS's gateway and the session's own server, on loopback",
            },
            "egress": [],
            "switches": switches.iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>(),
            "environment": "built from scratch: MROS's base variables and the session's own",
            "configFolder": "the session's, rendered from the version, read-only", "home": "an empty session folder",
        });
        if let Some(token) = token {
            env.push(("MROS_GATEWAY_TOKEN".into(), token));
        }
        let mut turn = HarnessTurn {
            id: new_id("ht"), message_id: message_id.into(), chat_id: chat.id.clone(), profile_id: profile_id.into(), version_id: v.id.clone(), digest: v.digest.clone(),
            rendered, runtime: runtime.into(), model: model.clone(), metered: approval_id.is_some(), approval_id: approval_id.map(String::from), settings, at: now_ms(),
            signature: String::new(),
        };
        turn.signature = signed(state, &turn_payload(&turn))?;
        state.store.insert_turn(&turn)?;
        state.store.set_message_version(message_id, &v.id)?;
        Ok(Session { dir: dir.clone(), key: message_id.to_string(), chat_id: chat.id.clone(), env, model, approval_id: approval_id.map(String::from) })
    })();
    if prepared.is_err() {
        finish(state, Session { dir, key: message_id.to_string(), chat_id: chat.id.clone(), env: vec![], model: None, approval_id: approval_id.map(String::from) });
    }
    prepared.map(Some)
}

/// Why `project` can't be a confined turn's writable folder, if it can't: it is the disk's
/// root or a top-level folder, or it holds your home, MROS's data or the running MROS.
fn too_broad(project: &std::path::Path, home: &std::path::Path, data: &std::path::Path, exe: &std::path::Path) -> Option<&'static str> {
    let real = |p: &std::path::Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    let (project, home, data, exe) = (real(project), real(home), real(data), real(exe));
    if project.components().count() <= 2 {
        Some("the disk's root or a top-level folder")
    } else if home.starts_with(&project) {
        Some("your home folder or one above it")
    } else if data.starts_with(&project) {
        Some("a folder holding MROS's data")
    } else if exe.starts_with(&project) {
        Some("a folder holding MROS itself")
    } else {
        None
    }
}

/// After the turn: its gateway token stops working and its session folder is removed (the
/// next turn renders afresh, so nothing the agent wrote there carries over).
pub fn finish(state: &Shared, session: Session) {
    if let Some(id) = session.approval_id.as_deref() {
        crate::gateway::revoke_for_approval(state, id);
    }
    crate::engine::supervise::release_confinement(&session.key);
    let _ = std::fs::remove_dir_all(&session.dir);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_chat_never_runs_in_a_folder_that_holds_your_home_mros_data_or_mros() {
        let (home, data, exe) = (std::path::Path::new("/Users/someone"), std::path::Path::new("/Users/someone/Library/Application Support/MROS"), std::path::Path::new("/Users/someone/src/mros/dist/MROS.app/Contents/MacOS/mros"));
        for broad in ["/", "/Users", "/Applications", "/Users/someone", "/Users/someone/Library", "/Users/someone/Library/Application Support", "/Users/someone/src", "/Users/someone/src/mros"] {
            assert!(too_broad(std::path::Path::new(broad), home, data, exe).is_some(), "{broad} was allowed");
        }
        for fine in ["/Users/someone/Library/Application Support/MROS/projects/demo", "/Users/someone/Desktop/thesis", "/Users/someone/src/other"] {
            assert_eq!(too_broad(std::path::Path::new(fine), home, data, exe), None, "{fine}");
        }
    }

    #[test]
    fn dates_are_utc_calendar_days() {
        assert_eq!(utc_date(0), "1970-01-01");
        assert_eq!(utc_date(1_793_664_000_000), "2026-11-03");
        assert_eq!(utc_date(1_709_251_140_000), "2024-02-29");
        assert_eq!(utc_date(1_793_664_000_000 - 1), "2026-11-02");
    }

    #[test]
    fn every_definition_is_unique_and_the_test_agent_carries_its_check() {
        let ids: std::collections::BTreeSet<&str> = DEFINITIONS.iter().map(|d| d.id).collect();
        assert_eq!(ids.len(), DEFINITIONS.len());
        assert!(system_prompt(definition(TEST_AGENT).unwrap()).contains("MROS-H3-BASELINE"));
        assert!(DEFINITIONS.iter().filter(|d| d.id != TEST_AGENT).all(|d| !d.purpose.contains("MROS-H3")), "no research profile carries a test marker");
    }

    /// R2.9: the definitions not yet set up carry the directive's Phase E wording, word for word.
    /// The Novelty Analyst, set up before it, keeps its purpose: a set-up profile's render reads its
    /// definition's purpose (`runtimes::purpose_for`), so editing it would change its pinned harness.
    #[test]
    fn the_definitions_not_yet_set_up_carry_phase_es_wording_and_the_novelty_analyst_keeps_its_own() {
        let purpose = |id: &str| definition(id).unwrap().purpose;
        for (id, words) in [
            ("research-scout", "Finds relevant publications and captures verifiable citations."),
            ("hypothesis-scientist", "Constructs falsifiable predictions and alternative explanations."),
            ("experimental-engineer", "Implements reproducible Python or other scientific experiments."),
            ("results-analyst", "Examines metrics, confounders, failures, uncertainty, and conclusions."),
            ("research-critic", "Challenges the validity of methods, interpretations, and novelty claims."),
            ("paper-author", "Produces source-grounded Markdown or LaTeX reports."),
        ] {
            assert_eq!(purpose(id), words, "{id}");
        }
        assert_eq!(purpose("novelty-analyst"), "Checks whether an idea has been explored and names the closest prior work.");
    }
}

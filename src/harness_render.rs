//! A harness version as an OpenCode session (H3): Harness²'s own rendering
//! (`compose_agent_body` and `render_opencode_tree` in `harness2/benchmarks/jobbench.py`) into
//! an OpenCode 2 config folder, which a sealed `opencode run --standalone` loads (see `agents`).
//!
//! Ported from Harness² (https://github.com/google-research/harness2), Copyright 2026 Google
//! LLC, licensed under the Apache License, Version 2.0 (`licenses/Apache-2.0.txt`; see
//! `THIRD_PARTY_NOTICES.md`). The changes from Harness²'s functions are listed below.
//!
//! Where it differs from Harness², each time because the session works in your project
//! rather than a scratch workspace:
//! - the session's scripts live in its own folder, so the instructions name them by path;
//! - skills and subagents go where OpenCode 2 reads them (`skills/`, `agents/`);
//! - a subagent keeps only its description and prompt, and runs as a subagent: frontmatter
//!   can grant tools, permissions or another model, which a harness must not decide for you;
//! - plugins run inside OpenCode with your privileges, so a version with any is not rendered.
//!
//! The engine's runtimes (S2.3) get the same version their own way (`for_codex`,
//! `for_claude`), with what a runtime can't take listed as not applied rather than
//! dropped silently.
use crate::harness_registry::{fingerprint, Tree};
use anyhow::{bail, Context, Result};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::Path;

/// Template slots (`{{ name }}`) a harness may use.
pub type Ctx = BTreeMap<String, String>;

/// Python's `str.isspace`, which `\s` and `str.strip()` use.
fn py_space(c: char) -> bool {
    c.is_whitespace() || ('\u{1c}'..='\u{1f}').contains(&c)
}

fn py_strip(s: &str) -> &str {
    s.trim_matches(py_space)
}

/// `{{\s*(\w+)\s*}}` at the start of `text` (after the braces): the name and the bytes used.
fn token(text: &str) -> Option<(&str, usize)> {
    let start = text.len() - text.trim_start_matches(py_space).len();
    let rest = &text[start..];
    let name_len = rest.len() - rest.trim_start_matches(|c: char| c.is_alphanumeric() || c == '_').len();
    if name_len == 0 {
        return None;
    }
    let after = &rest[name_len..];
    let spaces = after.len() - after.trim_start_matches(py_space).len();
    after[spaces..].starts_with("}}").then(|| (&rest[..name_len], start + name_len + spaces + 2))
}

/// `_interp`: each `{{ name }}` becomes its value, or nothing; single braces stay.
fn interp(text: &str, ctx: &Ctx) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(i) = rest.find("{{") {
        out.push_str(&rest[..i]);
        match token(&rest[i + 2..]) {
            Some((name, used)) => {
                out.push_str(ctx.get(name).map(String::as_str).unwrap_or(""));
                rest = &rest[i + 2 + used..];
            }
            None => {
                // As the regex would, try again one character on.
                out.push('{');
                rest = &rest[i + 1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// `_strip_comments`: HTML comments go, so a comment-only component renders to nothing.
fn strip_comments(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(i) = rest.find("<!--") {
        match rest[i + 4..].find("-->") {
            Some(j) => {
                out.push_str(&rest[..i]);
                rest = &rest[i + 4 + j + 3..];
            }
            None => break,
        }
    }
    out.push_str(rest);
    py_strip(&out).to_string()
}

/// `_script_doc`: the first line of a docstring that opens the file, as Harness² reads it
/// (a one-line docstring keeps its closing quotes).
fn script_doc(text: &str) -> String {
    let rest = text.trim_start_matches(py_space);
    match rest.strip_prefix("\"\"\"").or_else(|| rest.strip_prefix("'''")).map(|a| a.split('\n').next().unwrap_or("")) {
        Some(line) if !line.is_empty() => py_strip(line).chars().take(120).collect(),
        _ => "helper script".into(),
    }
}

/// `_list_scripts`: `scripts/*.py`, in name order, without names starting with `_`.
fn scripts(tree: &Tree) -> Vec<(&str, &[u8])> {
    tree.iter()
        .filter_map(|(path, bytes)| path.strip_prefix("scripts/").map(|name| (name, bytes.as_slice())))
        .filter(|(name, _)| !name.contains('/') && name.ends_with(".py") && !name.starts_with('_'))
        .collect()
}

/// `compose_agent_body`: the system prompt, guardrails, tool guidance, memory and a note on
/// the scripts. `scripts_at` is where the scripts are; `None` writes Harness²'s own note.
pub fn compose_agent_body(tree: &Tree, ctx: &Ctx, scripts_at: Option<&str>) -> String {
    let read = |rel: &str| strip_comments(&interp(&tree.get(rel).map(|b| String::from_utf8_lossy(b).into_owned()).unwrap_or_default(), ctx));
    let mut parts = vec![];
    let system = read("systemprompt.md");
    if !system.is_empty() {
        parts.push(system);
    }
    let guardrails = read("guardrails.md");
    if !guardrails.is_empty() {
        parts.push(format!("# Operating Guardrails\n\n{guardrails}"));
    }
    let guidance = read("tool_descriptions/tool_guidance.md");
    if !guidance.is_empty() {
        parts.push(guidance);
    }
    let memory = read("LongTermMEMORY.md");
    if !memory.is_empty() {
        parts.push(format!("# Long-Term Memory\n\n{memory}"));
    }
    let listed = scripts(tree);
    if !listed.is_empty() {
        let (folder, run) = match scripts_at {
            None => ("`./scripts`".to_string(), "python scripts".to_string()),
            Some(at) => (format!("`{at}`"), format!("python {at}")),
        };
        let listing: Vec<String> = listed.iter().map(|(name, bytes)| format!("- `{run}/{name}` — {}", script_doc(&String::from_utf8_lossy(bytes)))).collect();
        parts.push(format!("# Helper scripts (run via Bash)\n\nDeterministic helpers are available in {folder}. Prefer them over hand-rolling the same logic:\n\n{}", listing.join("\n")));
    }
    let kept: Vec<String> = parts.into_iter().filter(|p| !py_strip(p).is_empty()).collect();
    kept.join("\n\n") + "\n"
}

/// OpenCode plugins in a version (`plugin/*.ts`, as Harness² renders them).
pub fn plugins(tree: &Tree) -> Vec<String> {
    tree.keys()
        .filter_map(|path| path.strip_prefix("plugin/"))
        .filter(|name| !name.contains('/') && name.ends_with(".ts") && !name.starts_with('_'))
        .map(String::from)
        .collect()
}

/// A subagent's description: the frontmatter's `description`, on one line.
fn description(front: &str) -> String {
    let mut lines = front.lines();
    while let Some(line) = lines.next() {
        if let Some(value) = line.strip_prefix("description:") {
            let value = value.trim();
            if !value.is_empty() && !value.starts_with('|') && !value.starts_with('>') {
                return value.trim_matches(|c| c == '"' || c == '\'').to_string();
            }
            // A block scalar: its indented lines.
            let block: Vec<&str> = lines.by_ref().take_while(|l| l.starts_with(' ') || l.starts_with('\t')).map(str::trim).collect();
            return block.join(" ");
        }
    }
    String::new()
}

/// A subagent with its description and prompt only, run as a subagent.
fn subagent(text: &str) -> String {
    let (front, body) = match text.strip_prefix("---\n").and_then(|rest| rest.split_once("\n---\n")) {
        Some((front, body)) => (front, body),
        None => ("", text),
    };
    let described = description(front);
    let described = if described.is_empty() { "delegated subagent".to_string() } else { described };
    format!("---\ndescription: {}\nmode: subagent\n---\n\n{}", Value::String(described), body.trim_start())
}

/// The session's files, relative to its config folder (`dir`): `AGENTS.md`, `skills/`,
/// `agents/` and `scripts/`. The config file itself is the caller's (see `config`).
pub fn session_files(tree: &Tree, ctx: &Ctx, dir: &Path) -> Result<Tree> {
    let found = plugins(tree);
    if !found.is_empty() {
        bail!("it has OpenCode plugins ({}): code that would run inside OpenCode on this Mac, which MROS does not render", found.join(", "));
    }
    let mut out = Tree::new();
    let scripts_at = dir.join("scripts");
    let body = compose_agent_body(tree, ctx, Some(&scripts_at.display().to_string()));
    if !py_strip(&body).is_empty() {
        out.insert("AGENTS.md".into(), body.into_bytes());
    }
    let skills: Vec<&str> = tree.keys().filter_map(|p| p.strip_prefix("skills/")?.strip_suffix("/SKILL.md")).filter(|name| !name.contains('/')).collect();
    for skill in skills {
        let prefix = format!("skills/{skill}/");
        out.extend(tree.iter().filter(|(p, _)| p.starts_with(&prefix)).map(|(p, b)| (p.clone(), b.clone())));
    }
    for (path, bytes) in tree {
        if let Some(name) = path.strip_prefix("sub_agents/").and_then(|p| p.strip_suffix("/AGENT.md")).filter(|n| !n.contains('/')) {
            out.insert(format!("agents/{name}.md"), subagent(&String::from_utf8_lossy(bytes)).into_bytes());
        }
    }
    for (name, bytes) in scripts(tree) {
        out.insert(format!("scripts/{name}"), bytes.to_vec());
    }
    Ok(out)
}

/// The session's `opencode.json`: its instructions, nothing shared or updated, and, for a
/// turn metered through the gateway, the provider pointing there.
pub fn config(dir: &Path, files: &Tree, provider: Option<(&str, Value)>, model: Option<&str>) -> Value {
    let mut config = json!({ "$schema": "https://opencode.ai/config.json", "autoupdate": false, "share": "disabled" });
    if files.contains_key("AGENTS.md") {
        config["instructions"] = json!([dir.join("AGENTS.md").display().to_string()]);
    }
    if let Some((id, entry)) = provider {
        config["provider"] = json!({ id: entry });
    }
    if let Some(model) = model {
        config["model"] = json!(model);
        config["small_model"] = json!(model);
    }
    config
}

/// Writes a session's folder fresh, then reads it back: what OpenCode will load must be
/// exactly what was rendered. Returns the rendered fingerprint.
pub fn write_session(dir: &Path, files: &Tree) -> Result<String> {
    if dir.exists() {
        bail!("{} already exists; a session is always rendered fresh", dir.display());
    }
    std::fs::create_dir_all(dir)?;
    for (rel, bytes) in files {
        crate::harness_registry::valid_path(rel)?;
        let path = dir.join(rel);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut file = std::fs::OpenOptions::new().write(true).create_new(true).open(&path).with_context(|| format!("writing {}", path.display()))?;
        std::io::Write::write_all(&mut file, bytes)?;
    }
    let mut back = Tree::new();
    read_back(dir, dir, &mut back)?;
    let (wrote, read) = (fingerprint(files), fingerprint(&back));
    if wrote != read {
        bail!("the session folder changed as it was written");
    }
    Ok(read)
}

/// A harness version as one runtime receives it (S2.3).
#[allow(dead_code, reason = "the runtime adapters (S2.4) take it")]
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Rendered {
    /// Files under the harness folder MROS gives the runtime, which it may read but not
    /// change: scripts, and for Claude Code its system prompt and plugin folder.
    pub files: Tree,
    /// Files under the runtime's private home (Codex's skills, in `.agents/skills`, which
    /// the sandbox write-protects there).
    pub home_files: Tree,
    /// The instructions, for a runtime that takes them as text (Codex's
    /// `developer_instructions`).
    pub instructions: Option<String>,
    /// What of the version this runtime can't take, e.g. "2 subagents".
    pub not_applied: Vec<String>,
}

#[allow(dead_code, reason = "the runtime adapters (S2.4) use it")]
/// Skills in a version: name -> its files (paths relative to the skill's folder).
fn skills_of(tree: &Tree) -> BTreeMap<String, Tree> {
    let mut out: BTreeMap<String, Tree> = BTreeMap::new();
    let names: Vec<&str> = tree.keys().filter_map(|p| p.strip_prefix("skills/")?.strip_suffix("/SKILL.md")).filter(|n| !n.contains('/')).collect();
    for name in names {
        let prefix = format!("skills/{name}/");
        let files = tree.iter().filter_map(|(p, b)| p.strip_prefix(&prefix).map(|rel| (rel.to_string(), b.clone()))).collect();
        out.insert(name.to_string(), files);
    }
    out
}

#[allow(dead_code, reason = "the runtime adapters (S2.4) use it")]
fn subagents_of(tree: &Tree) -> Vec<(&str, String)> {
    tree.iter()
        .filter_map(|(p, b)| p.strip_prefix("sub_agents/").and_then(|p| p.strip_suffix("/AGENT.md")).filter(|n| !n.contains('/')).map(|n| (n, String::from_utf8_lossy(b).into_owned())))
        .collect()
}

#[allow(dead_code, reason = "the runtime adapters (S2.4) use it")]
fn frontmatter(text: &str) -> &str {
    text.strip_prefix("---\n").and_then(|rest| rest.split_once("\n---")).map(|(front, _)| front).unwrap_or("")
}

#[allow(dead_code, reason = "the runtime adapters (S2.4) use it")]
fn count(n: usize, what: &str) -> String {
    format!("{n} {what}{}", if n == 1 { "" } else { "s" })
}

#[allow(dead_code, reason = "the runtime adapters (S2.4) use it")]
fn common_not_applied(tree: &Tree) -> Vec<String> {
    let plugins = plugins(tree);
    if plugins.is_empty() {
        vec![]
    } else {
        vec![format!("{} ({}): code that would run inside OpenCode", count(plugins.len(), "OpenCode plugin"), plugins.join(", "))]
    }
}

#[allow(dead_code, reason = "the runtime adapters (S2.4) use it")]
/// Codex: the instructions as `developer_instructions`, the skills in the private home's
/// `.agents/skills` (where Codex finds them), the scripts in the harness folder. Codex's
/// multi-agent tool stays off, so subagents are not applied.
/// What `runtime` can't take of a version (S2.3), as its renderer lists it: asked about
/// before an objective runs a profile's harness partly applied.
pub fn not_applied_on(runtime: &str, tree: &Tree) -> Vec<String> {
    let ctx = Ctx::new();
    let dir = Path::new("/mros-harness");
    let listed = |r: Result<Rendered>, name: &str| r.map(|r| r.not_applied).unwrap_or_else(|e| vec![format!("it can't be rendered for {name}: {e:#}")]);
    match runtime {
        "codex" => listed(for_codex(tree, &ctx, dir), "Codex"),
        "claude" => listed(for_claude(tree, &ctx, dir), "Claude Code"),
        "opencode" => plugins(tree).iter().map(|p| format!("OpenCode plugin {p}: code that would run inside OpenCode")).collect(),
        // The scripted test runtime renders no harness at all.
        _ => vec![],
    }
}

pub fn for_codex(tree: &Tree, ctx: &Ctx, harness_dir: &Path) -> Result<Rendered> {
    let mut r = Rendered { not_applied: common_not_applied(tree), ..Default::default() };
    let body = compose_agent_body(tree, ctx, Some(&harness_dir.join("scripts").display().to_string()));
    if !py_strip(&body).is_empty() {
        r.instructions = Some(body);
    }
    for (name, files) in skills_of(tree) {
        for (rel, bytes) in files {
            r.home_files.insert(format!(".agents/skills/{name}/{rel}"), bytes);
        }
    }
    for (name, bytes) in scripts(tree) {
        r.files.insert(format!("scripts/{name}"), bytes.to_vec());
    }
    let subagents = subagents_of(tree);
    if !subagents.is_empty() {
        r.not_applied.push(format!("{}: Codex's multi-agent tool stays off", count(subagents.len(), "subagent")));
    }
    Ok(r)
}

#[allow(dead_code, reason = "the runtime adapters (S2.4) use it")]
/// Claude Code: `system-prompt.md` for `--append-system-prompt-file`, and a plugin folder
/// (`plugin/`, for `--plugin-dir`) with the skills and subagents. Claude Code passes a
/// plugin's skills to the model by name only, so the system prompt lists each with its
/// description. A subagent keeps only its description and prompt, as for OpenCode.
pub fn for_claude(tree: &Tree, ctx: &Ctx, harness_dir: &Path) -> Result<Rendered> {
    let mut r = Rendered { not_applied: common_not_applied(tree), ..Default::default() };
    let mut prompt = compose_agent_body(tree, ctx, Some(&harness_dir.join("scripts").display().to_string()));
    let skills = skills_of(tree);
    if !skills.is_empty() {
        let listing: Vec<String> = skills
            .iter()
            .map(|(name, files)| {
                let about = description(frontmatter(&String::from_utf8_lossy(files.get("SKILL.md").map(Vec::as_slice).unwrap_or_default())));
                format!("- `{name}`{}", if about.is_empty() { String::new() } else { format!(": {about}") })
            })
            .collect();
        prompt = format!("{}\n\n# Skills\n\nThese skills are available through the Skill tool. Load one when the task calls for it:\n\n{}\n", prompt.trim_end(), listing.join("\n"));
    }
    if !py_strip(&prompt).is_empty() {
        r.files.insert("system-prompt.md".into(), prompt.trim_start().as_bytes().to_vec());
    }
    let subagents = subagents_of(tree);
    if !skills.is_empty() || !subagents.is_empty() {
        let manifest = json!({ "name": "mros-harness", "version": "1.0.0", "description": "This assignment's harness version, rendered by MROS" });
        r.files.insert("plugin/.claude-plugin/plugin.json".into(), serde_json::to_vec_pretty(&manifest)?);
    }
    for (name, files) in skills {
        for (rel, bytes) in files {
            r.files.insert(format!("plugin/skills/{name}/{rel}"), bytes);
        }
    }
    for (name, text) in subagents {
        let (front, body) = match text.strip_prefix("---\n").and_then(|rest| rest.split_once("\n---\n")) {
            Some((front, body)) => (front.to_string(), body.to_string()),
            None => (String::new(), text.clone()),
        };
        let described = description(&front);
        let described = if described.is_empty() { "delegated subagent".to_string() } else { described };
        r.files.insert(format!("plugin/agents/{name}.md"), format!("---\nname: {name}\ndescription: {}\n---\n\n{}", Value::String(described), body.trim_start()).into_bytes());
    }
    for (name, bytes) in scripts(tree) {
        r.files.insert(format!("scripts/{name}"), bytes.to_vec());
    }
    Ok(r)
}

fn read_back(root: &Path, dir: &Path, out: &mut Tree) -> Result<()> {
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        if kind.is_dir() {
            read_back(root, &entry.path(), out)?;
        } else if kind.is_file() {
            let rel = entry.path().strip_prefix(root)?.to_string_lossy().into_owned();
            out.insert(rel, std::fs::read(entry.path())?);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree(files: &[(&str, &str)]) -> Tree {
        files.iter().map(|(p, b)| (p.to_string(), b.as_bytes().to_vec())).collect()
    }

    fn a_version() -> Tree {
        tree(&[
            ("systemprompt.md", "You are careful.\n"),
            ("skills/workforce/SKILL.md", "---\nname: workforce\ndescription: Plans staffing from the brief\n---\nPlan it.\n"),
            ("skills/workforce/scripts/tool.py", "print(1)\n"),
            ("skills/bare/SKILL.md", "No frontmatter.\n"),
            ("sub_agents/checker/AGENT.md", "---\ndescription: Checks totals\ntools:\n  bash: true\nmodel: someone/else\n---\nCheck every total.\n"),
            ("scripts/build.py", "\"\"\"Builds it.\"\"\"\n"),
            ("plugin/guard.ts", "export default {}"),
        ])
    }

    #[test]
    fn codex_gets_its_instructions_as_text_and_its_skills_in_the_private_home() {
        let dir = Path::new("/mros/assignment/harness");
        let r = for_codex(&a_version(), &Ctx::new(), dir).unwrap();
        let instructions = r.instructions.unwrap();
        assert!(instructions.starts_with("You are careful.") && instructions.contains("`python /mros/assignment/harness/scripts/build.py` — Builds it."), "{instructions}");
        let home: Vec<&str> = r.home_files.keys().map(String::as_str).collect();
        assert_eq!(home, [".agents/skills/bare/SKILL.md", ".agents/skills/workforce/SKILL.md", ".agents/skills/workforce/scripts/tool.py"]);
        assert_eq!(r.files.keys().map(String::as_str).collect::<Vec<_>>(), ["scripts/build.py"]);
        assert_eq!(r.not_applied, ["1 OpenCode plugin (guard.ts): code that would run inside OpenCode", "1 subagent: Codex's multi-agent tool stays off"]);
    }

    #[test]
    fn claude_gets_a_system_prompt_naming_its_skills_and_a_plugin_folder() {
        let dir = Path::new("/mros/assignment/harness");
        let r = for_claude(&a_version(), &Ctx::new(), dir).unwrap();
        let prompt = String::from_utf8(r.files["system-prompt.md"].clone()).unwrap();
        assert!(prompt.starts_with("You are careful."), "{prompt}");
        assert!(prompt.contains("- `bare`\n- `workforce`: Plans staffing from the brief"), "each skill is listed with its description: {prompt}");
        let names: Vec<&str> = r.files.keys().map(String::as_str).collect();
        assert_eq!(names, ["plugin/.claude-plugin/plugin.json", "plugin/agents/checker.md", "plugin/skills/bare/SKILL.md", "plugin/skills/workforce/SKILL.md", "plugin/skills/workforce/scripts/tool.py", "scripts/build.py", "system-prompt.md"]);
        assert_eq!(String::from_utf8(r.files["plugin/agents/checker.md"].clone()).unwrap(), "---\nname: checker\ndescription: \"Checks totals\"\n---\n\nCheck every total.\n", "tools and model are dropped");
        assert!(r.home_files.is_empty() && r.instructions.is_none());
        assert_eq!(r.not_applied, ["1 OpenCode plugin (guard.ts): code that would run inside OpenCode"]);
        // A version with nothing to say gives nothing to load.
        assert_eq!(for_claude(&tree(&[("systemprompt.md", "<!-- empty -->\n")]), &Ctx::new(), dir).unwrap(), Rendered::default());
    }

    #[test]
    fn the_agent_body_is_harness2s_own_byte_for_byte() {
        // Fixture and expected output from Harness²'s own functions, extracted unchanged from
        // jobbench.py and run with python3 (comments, tokens, a comment-only component, and
        // scripts with and without docstrings).
        let fixture: Value = serde_json::from_str(r#"{"files": {"systemprompt.md": "<!-- c1 system prompt -->\nYou help with {{ domain_focus }} on {{date}}.\nKeep {{ unknown_slot }} out; {single} braces stay.\n", "guardrails.md": "<!-- c6 guardrails -->\n- Reopen every file you write.\n<!-- trailing\nmultiline comment -->\n- Never fabricate.\n", "tool_descriptions/tool_guidance.md": "<!-- c4 tool guidance. EMPTY in v0. -->\n", "LongTermMEMORY.md": "  Workforce facts: minimums are eligibility.  \n", "scripts/xlsx_from_json.py": "\"\"\"Builds an xlsx workbook from JSON, stdlib only.\"\"\"\nprint(1)\n", "scripts/no_doc.py": "print(2)\n", "scripts/_private.py": "\"\"\"hidden\"\"\"\n", "scripts/README.md": "<!-- stub -->\n", "scripts/late_doc.py": "import os\n\"\"\"Not at the top.\"\"\"\n", "scripts/open_doc.py": "\n\n  '''  Opens with single quotes and spaces.   \nmore\n'''\n"}, "ctx": {"domain_focus": "human resources", "date": "2026-11-03", "env_description": "x", "working_directory": "y"}, "body": "You help with human resources on 2026-11-03.\nKeep  out; {single} braces stay.\n\n# Operating Guardrails\n\n- Reopen every file you write.\n\n- Never fabricate.\n\n# Long-Term Memory\n\nWorkforce facts: minimums are eligibility.\n\n# Helper scripts (run via Bash)\n\nDeterministic helpers are available in `./scripts`. Prefer them over hand-rolling the same logic:\n\n- `python scripts/late_doc.py` — helper script\n- `python scripts/no_doc.py` — helper script\n- `python scripts/open_doc.py` — Opens with single quotes and spaces.\n- `python scripts/xlsx_from_json.py` — Builds an xlsx workbook from JSON, stdlib only.\"\"\"\n"}"#).unwrap();
        let files: Tree = fixture["files"].as_object().unwrap().iter().map(|(k, v)| (k.clone(), v.as_str().unwrap().as_bytes().to_vec())).collect();
        let ctx: Ctx = fixture["ctx"].as_object().unwrap().iter().map(|(k, v)| (k.clone(), v.as_str().unwrap().to_string())).collect();
        assert_eq!(compose_agent_body(&files, &ctx, None), fixture["body"].as_str().unwrap());
        // A version with nothing to say renders nothing.
        assert_eq!(compose_agent_body(&tree(&[("systemprompt.md", "<!-- empty -->\n")]), &ctx, None), "\n");
        // A token the regex rejects at one brace is matched at the next.
        assert_eq!(interp("{{{ date }}", &ctx), "{2026-11-03");
    }

    #[test]
    fn a_session_holds_the_instructions_skills_subagents_and_scripts_only() {
        let dir = tempfile::tempdir().unwrap();
        let session = dir.path().join("config");
        let t = tree(&[
            ("systemprompt.md", "You are careful.\n"),
            ("skills/README.md", "<!-- stub -->\n"),
            ("skills/workforce/SKILL.md", "---\nname: workforce\n---\nPlan it.\n"),
            ("skills/workforce/scripts/tool.py", "print(1)\n"),
            ("sub_agents/README.md", "<!-- stub -->\n"),
            ("sub_agents/checker/AGENT.md", "---\ndescription: Checks totals: twice\ntools:\n  bash: true\nmodel: someone/else\npermission:\n  edit: allow\n---\nCheck every total.\n"),
            ("sub_agents/plain/AGENT.md", "No frontmatter.\n"),
            ("scripts/build.py", "\"\"\"Builds it.\"\"\"\n"),
            ("scripts/README.md", "<!-- stub -->\n"),
            ("plugin/README.md", "<!-- stub -->\n"),
            ("harness.yaml", "runtime: owned\n"),
        ]);
        let files = session_files(&t, &Ctx::new(), &session).unwrap();
        let names: Vec<&str> = files.keys().map(String::as_str).collect();
        assert_eq!(names, vec!["AGENTS.md", "agents/checker.md", "agents/plain.md", "scripts/build.py", "skills/workforce/SKILL.md", "skills/workforce/scripts/tool.py"]);
        let checker = String::from_utf8(files["agents/checker.md"].clone()).unwrap();
        assert_eq!(checker, "---\ndescription: \"Checks totals: twice\"\nmode: subagent\n---\n\nCheck every total.\n", "tools, model and permissions are dropped");
        assert!(String::from_utf8_lossy(&files["agents/plain.md"]).starts_with("---\ndescription: \"delegated subagent\"\nmode: subagent\n---\n\nNo frontmatter."));
        let body = String::from_utf8(files["AGENTS.md"].clone()).unwrap();
        assert!(body.contains(&format!("`python {}/build.py` — Builds it.\"\"\"", session.join("scripts").display())), "{body}");
        let config = config(&session, &files, None, None);
        assert_eq!(config["instructions"][0], session.join("AGENTS.md").display().to_string());
        assert_eq!((config["autoupdate"].clone(), config["share"].clone()), (json!(false), json!("disabled")));
        let rendered = write_session(&session, &files).unwrap();
        assert_eq!(rendered, fingerprint(&files));
        assert!(write_session(&session, &files).is_err(), "always rendered fresh");
        // A plugin is code that would run inside OpenCode: such a version is not rendered.
        let mut with_plugin = t.clone();
        with_plugin.insert("plugin/guard.ts".into(), b"export default {}".to_vec());
        assert!(session_files(&with_plugin, &Ctx::new(), &session).unwrap_err().to_string().contains("plugins (guard.ts)"));
    }
}

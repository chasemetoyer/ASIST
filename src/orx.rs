//! MROS's own `orx` (S2.5): the command the ORX skills call, answered by MROS, never by
//! OpenResearch. `orx` is a link to MROS's binary, which runs this module when started under
//! that name (`main` checks first), inside the assignment's sandbox.
//!
//! - **One table** (`COMMANDS`): every command the skills use, each supported, planned (with
//!   the milestone that brings it) or unsupported (with what to do instead). The catalog's
//!   import checks the skills against it, and `docs/integrations/orx-commands.md` is made from
//!   it (`orx_commands_doc`).
//! - **Scope:** a command answers only for the assignment whose token it carries
//!   (`MROS_AGENT_TOKEN`): its ticket, its project, its pinned skills. Arguments never widen it.
//! - **Transport:** plain HTTP to MROS's agent API on loopback (`MROS_AGENT_URL`), over a
//!   socket of its own: no proxy is consulted.
use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Supported,
    /// Planned, in the milestone named.
    #[allow(dead_code, reason = "no command is planned for a later milestone today; the table keeps the state")]
    Later(&'static str),
    /// Not in MROS, with what to do instead.
    Unsupported(&'static str),
}

pub struct Command {
    pub name: &'static str,
    pub status: Status,
    pub what: &'static str,
}

use Status::{Later, Supported, Unsupported};

pub const COMMANDS: &[Command] = &[
    Command { name: "skill", status: Supported, what: "MROS's operating guide for this assignment (in place of OpenResearch's bundled guide)" },
    Command { name: "skills", status: Supported, what: "the skills this assignment's harness pins: `skills list`, `skills show <name> [file]`" },
    Command { name: "skills list", status: Supported, what: "the pinned catalog's skills, with their descriptions" },
    Command { name: "skills show", status: Supported, what: "a pinned skill's SKILL.md, or one of its files" },
    Command { name: "projects", status: Supported, what: "this assignment's project (an agent sees only its own)" },
    Command { name: "project view", status: Supported, what: "this assignment's project: its experiments and recent runs" },
    Command { name: "runs", status: Supported, what: "the project's runs, newest first (`--experiment <id>` for one experiment's)" },
    Command { name: "logs", status: Supported, what: "a run's log, printed (not a file's path) with any secret values replaced: its last 64 KB, or from a byte (`logs <run> [--from <byte>]`; only the project's runs)" },
    Command { name: "skills add", status: Unsupported("an agent's skills are part of its pinned harness: you import the catalog and equip a version in MROS"), what: "" },
    Command { name: "templates add", status: Unsupported("templates are part of a harness version, which you change in MROS"), what: "" },
    Command { name: "create-experiment", status: Supported, what: "an MROS experiment of this project and its branch `orx/<slug>` in your workspace, from its parent's branch (`--title`, `--parent`, `--baseline`, `--description`; a baseline's `--command`; `--predict '<metric> <op> <number>'` pre-registers what its run should log, signed before any run)" },
    Command { name: "exp", status: Supported, what: "the project's experiments: `exp status|desc|move|archive|unarchive|run|sweep|wait|wake|cancel`" },
    Command { name: "exp desc", status: Supported, what: "an experiment's description; `--set <text>` or `--stdin` changes it, for an experiment this ticket made" },
    Command { name: "exp status", status: Supported, what: "an experiment: its branch or code, parent, run command, latest run and commit" },
    Command { name: "exp move", status: Supported, what: "re-parents an experiment this ticket made (`--parent <expId>` or `--baseline`); its branch and command stay" },
    Command { name: "exp archive", status: Supported, what: "archives experiments this ticket made (`--only`, `--ancestors`, `--descendants`)" },
    Command { name: "exp unarchive", status: Supported, what: "brings back experiments this ticket archived" },
    Command { name: "exp delete", status: Unsupported("archive it instead (`orx exp archive`): deleting an experiment's record is yours, in MROS"), what: "" },
    Command { name: "exp run", status: Supported, what: "a run, within the mandate: an experiment this ticket made runs its branch's last commit in MROS's sandbox on this Mac, without network; the project's own run as you set them up (local or Colima); on Modal only as a sweep (`exp sweep`), on a card your user approves" },
    Command { name: "exp wait", status: Supported, what: "records that you wait for an experiment's run (or `--project`: the first of this ticket's runs in flight) and tells you to end your turn: MROS wakes the ticket when it finishes" },
    Command { name: "exp wake", status: Supported, what: "the same as `exp wait <expId>`: end your turn, and MROS wakes the ticket when the run finishes" },
    Command { name: "exp sweep", status: Supported, what: "asks your user for a pilot sweep of an experiment this ticket made, on Modal: its arms × seeds in parallel Sandboxes, each shard getting MROS_SWEEP_ARM and MROS_SWEEP_SEEDS and printing one line a value, `MROS-RESULT {\"arm\": …, \"seed\": …, \"metric\": …, \"value\": …}` (`exp sweep <expId> --arms a,b --seeds 1-20 [--per-shard 10] [--parallel 10] [--timeout 900] [--cpu 1] [--memory 1024]`); the ticket then waits for the decision" },
    Command { name: "results", status: Supported, what: "a sweep's results as MROS recorded them from its shards' logs: each arm, seed, metric and value, and each censored seed with why (`results <runId>`)" },
    Command { name: "exp cancel", status: Supported, what: "cancels the experiment's run in flight, one this ticket started or of an experiment it made" },
    Command { name: "metrics", status: Supported, what: "what runs logged (`METRIC` lines), from MROS's record: last values and ranges (`metrics <runId> [<runId>…]`)" },
    Command { name: "compute", status: Supported, what: "the compute this ticket may use, and what is left of its mandate's runs; configuring compute is yours, in MROS" },
    Command { name: "compute status", status: Supported, what: "the same as `orx compute`" },
    Command { name: "compute show", status: Supported, what: "the same as `orx compute`" },
    Command { name: "compute catalog", status: Supported, what: "the same as `orx compute`: there are no offers to browse in MROS" },
    Command { name: "compute instructions", status: Unsupported("compute is configured by you in MROS, not by an agent"), what: "" },
    Command { name: "compute configure", status: Unsupported("compute is configured by you in MROS, not by an agent"), what: "" },
    Command { name: "compute connect", status: Unsupported("compute is configured by you in MROS, not by an agent"), what: "" },
    Command { name: "compute default", status: Unsupported("compute is configured by you in MROS, not by an agent"), what: "" },
    Command { name: "compute ssh-config", status: Unsupported("MROS gives agents no SSH access"), what: "" },
    Command { name: "compute test", status: Unsupported("compute is configured by you in MROS, not by an agent"), what: "" },
    Command { name: "supervise", status: Unsupported("MROS's engine supervises runs and agents itself"), what: "" },
    Command { name: "agent spawn", status: Supported, what: "proposes a follow-up ticket under the same mandate (its depth and count limits; your approval when it asks for each); `--profile <member>` has a member of the objective's team work it (R2.3)" },
    Command { name: "discover", status: Supported, what: "searches literature through the services this mandate allows, MROS sending the query (`discover openalex|arxiv|biorxiv|pubmed|keyword|embedding \"<query>\"`: `arxiv` is arXiv's papers through OpenAlex; `--field <field>` says which field a search is for, `--venue <name>` searches within a conference or journal; `--published-after`, `--published-before`, `--prioritize`, `--limit`); results are untrusted text" },
    Command { name: "paper", status: Supported, what: "reads one paper (an arXiv id or URL, a DOI, an OpenAlex W… id, a PubMed id) through a service this mandate allows: its abstract; `--full [--section N] [--from K]` an arXiv paper's full text, by section (arXiv full text); `--refs`, `--cited-by`, `--related` its citations (OpenAlex)" },
    Command { name: "research", status: Supported, what: "this research objective's records (R2): `research add|revise|show|withdraw`" },
    Command { name: "research add", status: Supported, what: "records a survey, claim, question, novelty assessment, hypothesis, critique, review or design (`research add <kind> --file <json> | --stdin`); MROS checks it, signs it, and says what of its evidence it verified" },
    Command { name: "research revise", status: Supported, what: "a new version of a record, its newest (`research revise <id> --file <json> | --stdin`): nothing is overwritten" },
    Command { name: "research show", status: Supported, what: "this objective's records, with MROS's verification (`research show [<id>] [--kind <kind>]`)" },
    Command { name: "research withdraw", status: Supported, what: "withdraws a hypothesis, a new version saying why (`research withdraw <id> --because <claim ids, comma-separated>`)" },
    Command { name: "memory", status: Supported, what: "Research Memory (I1): the records of this objective and of its project's other objectives, read-only: `memory search|show`" },
    Command { name: "memory search", status: Supported, what: "searches the records of this objective and its project's other objectives, each with MROS's facts and its category (held, unsupported, superseded, open, settled); judgments by their label, never the judge's reasons (`memory search [<text>] [--kind K] [--source <paper>] [--standing S] [--phase P] [--objective <rootId>] [--cursor C]`). Read-only: cite a paper and its passage, never another objective's record" },
    Command { name: "memory show", status: Supported, what: "one record of Research Memory, with its facts (`memory show <id>`)" },
    Command { name: "project edit", status: Unsupported("a project's settings are yours to change in MROS. For a run command, give a baseline experiment one (`orx create-experiment <projectId> --title T --baseline --command '<command>'`); its children inherit it"), what: "" },
    Command { name: "instance create", status: Unsupported("MROS creates no cloud instances: compute is this Mac or Colima, and Modal under your approval"), what: "" },
    Command { name: "login", status: Unsupported("there is no OpenResearch account in MROS: runtimes use the sign-ins MROS holds"), what: "" },
    Command { name: "logout", status: Unsupported("there is no OpenResearch account in MROS"), what: "" },
    Command { name: "orgs", status: Unsupported("there are no OpenResearch organizations in MROS"), what: "" },
    Command { name: "up", status: Unsupported("MROS is already running; an agent starts no servers of OpenResearch's"), what: "" },
    Command { name: "feedback", status: Unsupported("feedback goes to you, in MROS: put it in your MROS-REPORT"), what: "" },
    Command { name: "telemetry", status: Unsupported("MROS sends no telemetry"), what: "" },
    Command { name: "tensorboard", status: Unsupported("MROS shows a run's metrics itself (with trackio, S3.5) and starts no TensorBoard server"), what: "" },
];

/// The table's name for a command line's first words: two-word names first.
pub fn command_of(args: &[&str]) -> Option<String> {
    let find = |name: &str| COMMANDS.iter().find(|c| c.name == name).map(|c| c.name.to_string());
    if args.len() >= 2 {
        if let Some(name) = find(&format!("{} {}", args[0], args[1])) {
            return Some(name);
        }
    }
    args.first().and_then(|a| find(a))
}

fn lookup(name: &str) -> Option<&'static Command> {
    COMMANDS.iter().find(|c| c.name == name)
}

/// `docs/integrations/orx-commands.md`, made from the table (a test checks the file).
#[cfg_attr(not(test), allow(dead_code))]
pub fn orx_commands_doc() -> String {
    let mut out = String::from(
        "# MROS's `orx` commands\n\nGenerated from `COMMANDS` in `src/orx.rs` (a test checks this file matches). Every command the ORX skills use is listed: supported now, planned (the milestone that brings it), or not in MROS (what to do instead). The catalog's import flags any command a skill uses that is not here.\n\n| Command | Status | In MROS |\n| --- | --- | --- |\n",
    );
    for c in COMMANDS {
        let (status, what) = match c.status {
            Supported => ("supported", c.what),
            Later(m) => ("planned", m),
            Unsupported(m) => ("not in MROS", m),
        };
        out.push_str(&format!("| `orx {}` | {status} | {} |\n", c.name, what.replace('|', "\\|")));
    }
    out
}

const NOT_IN_A_TASK: &str = "This orx is MROS's. It works inside an MROS task, which gives it MROS_AGENT_URL and MROS_AGENT_TOKEN; there are none here.";

/// `orx <command> --help`: that command's line from the table.
fn help_for(positional: &[&str]) -> Option<String> {
    let c = command_of(positional).as_deref().and_then(lookup)?;
    Some(match c.status {
        Supported => format!("orx {}: {}.\nThe whole guide, for this assignment: `orx skill`.", c.name, c.what),
        Later(m) => format!("orx {} is not available in MROS yet ({m}).", c.name),
        Unsupported(m) => format!("orx {} is not in MROS: {m}.", c.name),
    })
}

fn usage() -> String {
    let supported: Vec<&str> = COMMANDS.iter().filter(|c| c.status == Supported).map(|c| c.name).collect();
    format!("MROS's orx. Supported: {}. Start with `orx skill`.", supported.join(", "))
}

/// Flags that take no value; every other `--flag` takes the next word, or `--flag=value`.
const SWITCHES: &[&str] = &["--json", "--baseline", "--stdin", "--only", "--ancestors", "--descendants", "--again", "--help", "--cpu", "--full", "--refs", "--cited-by", "--related"];

/// A command line's positional words and flags.
fn parse<'a>(words: &[&'a str]) -> (Vec<&'a str>, Vec<(&'a str, Option<&'a str>)>) {
    let (mut positional, mut flags) = (vec![], vec![]);
    let mut i = 0;
    while i < words.len() {
        let w = words[i];
        if w.starts_with("--") {
            if let Some((name, value)) = w.split_once('=') {
                flags.push((name, Some(value)));
            } else if SWITCHES.contains(&w) || i + 1 >= words.len() {
                flags.push((w, None));
            } else {
                flags.push((w, Some(words[i + 1])));
                i += 1;
            }
        } else {
            positional.push(w);
        }
        i += 1;
    }
    (positional, flags)
}

/// A research record's body (R2.2): a JSON file in the workspace, or standard input.
fn json_input(file: Option<&str>, stdin: bool) -> Option<serde_json::Value> {
    let text = match (file, stdin) {
        (Some(f), _) => match std::fs::metadata(f) {
            Ok(m) if m.len() > 64 * 1024 => {
                eprintln!("{f} is larger than a record may be (64 KB)");
                return None;
            }
            Ok(_) => std::fs::read_to_string(f).ok()?,
            Err(e) => {
                eprintln!("can't read {f}: {e}");
                return None;
            }
        },
        (None, true) => stdin_text(),
        (None, false) => {
            eprintln!("give the record as JSON: --file <path> or --stdin");
            return None;
        }
    };
    match serde_json::from_str(&text) {
        Ok(v) => Some(v),
        Err(e) => {
            eprintln!("its JSON doesn't parse: {e}");
            None
        }
    }
}

/// Up to 64 KiB of standard input, for `--stdin`.
fn stdin_text() -> String {
    let mut text = String::new();
    let _ = std::io::stdin().take(64 * 1024).read_to_string(&mut text);
    text
}

/// Percent-encodes a query value or path segment.
fn enc(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

/// `orx <args>`: prints MROS's answer; 0 on success, 1 on an error, 2 for a command MROS
/// doesn't run.
pub fn main(args: &[String]) -> i32 {
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    let (positional, flags) = parse(&words);
    let flag = |f: &str| flags.iter().find(|(n, _)| *n == f).and_then(|(_, v)| *v);
    let has = |f: &str| flags.iter().any(|(n, _)| *n == f);
    let json = has("--json");
    // `orx <command> --help`: that command's line from the table (S3's live acceptance: an
    // agent asked `orx exp wait --help`, got only the list of commands, and didn't use it).
    let help = has("--help") || positional.last().is_some_and(|w| *w == "-h");
    if let Some(text) = help.then(|| help_for(&positional)).flatten() {
        println!("{text}");
        return 0;
    }
    if positional.is_empty() || matches!(positional[0], "help" | "-h") || help {
        println!("{}", usage());
        return 0;
    }
    let Some(name) = command_of(&positional) else {
        eprintln!("orx {} is not an MROS command. {}", positional[0], usage());
        return 2;
    };
    let c = lookup(&name).expect("from the table");
    match c.status {
        Later(m) => {
            eprintln!("orx {name} is not available in MROS yet ({m}).");
            return 2;
        }
        Unsupported(m) => {
            eprintln!("orx {name} is not in MROS: {m}.");
            return 2;
        }
        Supported => {}
    }
    let rest: Vec<&str> = positional[name.split(' ').count()..].to_vec();
    let first = rest.first().copied();
    let need = |what: &str| -> Option<&str> {
        if first.is_none() {
            eprintln!("usage: orx {name} {what}");
        }
        first
    };
    let exp_path = |id: &str, tail: &str| format!("/agent/v1/experiments/{}{tail}", enc(id));
    // Commands that change something: one POST each.
    let post: Option<(String, serde_json::Value)> = match name.as_str() {
        "create-experiment" => Some((
            "/agent/v1/experiments".to_string(),
            serde_json::json!({ "project": first, "title": flag("--title"), "parent": flag("--parent"), "baseline": has("--baseline"), "description": flag("--description"), "command": flag("--command"), "predict": flag("--predict") }),
        )),
        "exp desc" if has("--set") || has("--stdin") => {
            let Some(id) = need("<expId> [--set <text> | --stdin]") else { return 1 };
            let text = if has("--stdin") { stdin_text() } else { flag("--set").unwrap_or_default().to_string() };
            Some((exp_path(id, "/desc"), serde_json::json!({ "text": text })))
        }
        "exp move" => {
            let Some(id) = need("<expId> --parent <expId> | --baseline") else { return 1 };
            Some((exp_path(id, "/move"), serde_json::json!({ "parent": flag("--parent"), "baseline": has("--baseline") })))
        }
        "exp archive" | "exp unarchive" => {
            let Some(id) = need("<expId> [--only | --ancestors | --descendants]") else { return 1 };
            let scope = if has("--ancestors") { "ancestors" } else if has("--descendants") { "descendants" } else { "only" };
            let tail = if name == "exp archive" { "/archive" } else { "/unarchive" };
            Some((exp_path(id, tail), serde_json::json!({ "scope": scope })))
        }
        "exp run" => {
            let Some(id) = need("<expId> [--backend local] [--again]") else { return 1 };
            Some((exp_path(id, "/run"), serde_json::json!({ "backend": flag("--backend"), "again": has("--again") })))
        }
        "exp wait" | "exp wake" => {
            let project = flags.iter().find(|(n, _)| *n == "--project");
            Some(("/agent/v1/wait".to_string(), serde_json::json!({ "experiment": first, "project": project.is_some(), "projectId": project.and_then(|(_, v)| *v) })))
        }
        "exp cancel" => {
            let Some(id) = need("<expId>") else { return 1 };
            Some((exp_path(id, "/cancel"), serde_json::json!({})))
        }
        "exp sweep" => {
            let Some(id) = need("<expId> --arms <a,b> --seeds <1-20> [--per-shard N] [--parallel N] [--timeout S] [--cpu C] [--memory MiB]") else { return 1 };
            let whole = |f: &str| flag(f).and_then(|v| v.parse::<u64>().ok());
            Some((
                exp_path(id, "/sweep"),
                serde_json::json!({ "arms": flag("--arms"), "seeds": flag("--seeds"), "perShard": whole("--per-shard"), "parallel": whole("--parallel"), "timeoutSeconds": whole("--timeout"), "cpu": flag("--cpu").and_then(|v| v.parse::<f64>().ok()), "memoryMiB": whole("--memory") }),
            ))
        }
        "agent spawn" => {
            let message = if has("--stdin") { stdin_text() } else { first.unwrap_or_default().to_string() };
            Some(("/agent/v1/spawn".to_string(), serde_json::json!({ "message": message, "title": flag("--title"), "project": flag("--project"), "profile": flag("--profile") })))
        }
        // R2.2: research records, from a JSON file in the workspace or standard input.
        "research add" | "research revise" => {
            let Some(target) = need(if name == "research add" { "<kind> --file <json> | --stdin" } else { "<id> --file <json> | --stdin" }) else { return 1 };
            let Some(body) = json_input(flag("--file"), has("--stdin")) else { return 1 };
            if name == "research add" {
                Some(("/agent/v1/research/records".to_string(), serde_json::json!({ "kind": target, "body": body })))
            } else {
                Some((format!("/agent/v1/research/records/{}/revise", enc(target)), serde_json::json!({ "body": body })))
            }
        }
        "research withdraw" => {
            let Some(id) = need("<id> --because <claim ids, comma-separated>") else { return 1 };
            let because: Vec<&str> = flag("--because").unwrap_or_default().split(',').map(str::trim).filter(|c| !c.is_empty()).collect();
            Some((format!("/agent/v1/research/records/{}/withdraw", enc(id)), serde_json::json!({ "because": because })))
        }
        _ => None,
    };
    if let Some((path, body)) = post {
        let path = if json { format!("{path}?json=1") } else { path };
        return show(call("POST", &path, Some(&body)), &name);
    }
    let path = match name.as_str() {
        "skill" => "/agent/v1/guide".to_string(),
        "skills" | "skills list" => "/agent/v1/skills".to_string(),
        "skills show" => match rest.as_slice() {
            [skill] => format!("/agent/v1/skills/{}", enc(skill)),
            [skill, file] => format!("/agent/v1/skills/{}?file={}", enc(skill), enc(file)),
            _ => {
                eprintln!("usage: orx skills show <name> [file]");
                return 1;
            }
        },
        "projects" => "/agent/v1/projects".to_string(),
        "project view" => "/agent/v1/project".to_string(),
        "runs" => match flag("--experiment") {
            Some(e) => format!("/agent/v1/runs?experiment={}", enc(e)),
            None => "/agent/v1/runs".to_string(),
        },
        "results" => match rest.first() {
            Some(run) => format!("/agent/v1/runs/{}/results", enc(run)),
            None => {
                eprintln!("usage: orx results <runId>");
                return 1;
            }
        },
        "logs" => match (rest.first(), flag("--from")) {
            (Some(run), None) => format!("/agent/v1/runs/{}/log", enc(run)),
            (Some(run), Some(from)) if from.parse::<u64>().is_ok() => format!("/agent/v1/runs/{}/log?from={from}", enc(run)),
            _ => {
                eprintln!("usage: orx logs <run> [--from <byte>]");
                return 1;
            }
        },
        "exp" => {
            eprintln!("usage: orx exp status|desc|move|archive|unarchive|run|sweep|wait|wake|cancel <expId> …");
            return 1;
        }
        "exp status" | "exp desc" => {
            let Some(id) = need("<expId>") else { return 1 };
            exp_path(id, if name == "exp status" { "" } else { "/desc" })
        }
        "metrics" => {
            if rest.is_empty() {
                eprintln!("usage: orx metrics <runId> [<runId>…]");
                return 1;
            }
            format!("/agent/v1/metrics?runs={}", enc(&rest.join(",")))
        }
        "compute" | "compute status" | "compute show" | "compute catalog" => "/agent/v1/compute".to_string(),
        "research" => {
            eprintln!("usage: orx research add|revise|show|withdraw …");
            return 1;
        }
        "memory" => {
            eprintln!("usage: orx memory search [<text>] [--kind K] [--source <paper>] [--standing S] [--phase P] [--objective <rootId>] [--cursor C] | orx memory show <id>");
            return 1;
        }
        // I1.2d: Research Memory, read-only.
        "memory search" => {
            let mut q = vec![];
            if !rest.is_empty() {
                q.push(format!("q={}", enc(&rest.join(" "))));
            }
            for (f, key) in [("--kind", "kind"), ("--source", "source"), ("--standing", "standing"), ("--phase", "phase"), ("--objective", "objective"), ("--cursor", "cursor"), ("--limit", "limit")] {
                if let Some(v) = flag(f) {
                    q.push(format!("{key}={}", enc(v)));
                }
            }
            if q.is_empty() { "/agent/v1/research/memory".to_string() } else { format!("/agent/v1/research/memory?{}", q.join("&")) }
        }
        "memory show" => {
            let Some(id) = need("<id>") else { return 1 };
            format!("/agent/v1/research/memory?id={}", enc(id))
        }
        "research show" => {
            let mut path = "/agent/v1/research/records".to_string();
            let mut q = vec![];
            if let Some(id) = first {
                q.push(format!("id={}", enc(id)));
            }
            if let Some(k) = flag("--kind") {
                q.push(format!("kind={}", enc(k)));
            }
            if !q.is_empty() {
                path.push('?');
                path.push_str(&q.join("&"));
            }
            path
        }
        "discover" => {
            let (Some(strategy), query) = (rest.first(), rest.get(1..).map(|q| q.join(" ")).unwrap_or_default()) else {
                eprintln!("usage: orx discover openalex|arxiv|biorxiv|pubmed|keyword|embedding \"<query>\" [--field <field>] [--venue <name>] [--published-after YYYY-MM-DD] [--published-before YYYY-MM-DD] [--prioritize default|recency|historical|popular] [--limit N]");
                return 1;
            };
            let mut path = format!("/agent/v1/literature/discover?strategy={}&q={}", enc(strategy), enc(&query));
            for (flag_name, key) in [("--published-after", "after"), ("--published-before", "before"), ("--prioritize", "prioritize"), ("--limit", "limit"), ("--field", "field"), ("--venue", "venue")] {
                if let Some(v) = flag(flag_name) {
                    path.push_str(&format!("&{key}={}", enc(v)));
                }
            }
            path
        }
        "paper" => {
            let Some(id) = need("<arXiv id or URL | DOI | OpenAlex W… id | PubMed id> [--full [--section N] [--from K] | --refs | --cited-by | --related]") else { return 1 };
            match ["--refs", "--cited-by", "--related"].iter().find(|f| has(f)) {
                Some(graph) => {
                    let mut path = format!("/agent/v1/literature/graph?id={}&kind={}", enc(id), graph.trim_start_matches("--"));
                    if let Some(l) = flag("--limit") {
                        path.push_str(&format!("&limit={}", enc(l)));
                    }
                    path
                }
                None => {
                    let mut path = format!("/agent/v1/literature/paper?id={}{}", enc(id), if has("--full") { "&full=1" } else { "" });
                    for (flag_name, key) in [("--section", "section"), ("--from", "from")] {
                        if let Some(v) = flag(flag_name) {
                            path.push_str(&format!("&{key}={}", enc(v)));
                        }
                    }
                    path
                }
            }
        }
        _ => unreachable!("every supported command has a route"),
    };
    let path = if json { format!("{path}{}json=1", if path.contains('?') { "&" } else { "?" }) } else { path };
    show(get(&path), &name)
}

/// Prints MROS's answer: its body on success, its reason on stderr otherwise.
fn show(answer: Result<(u16, String), String>, name: &str) -> i32 {
    match answer {
        Ok((200, body)) if body.is_empty() && name == "exp desc" => {
            eprintln!("No description yet: `orx exp desc <expId> --set \"<text>\"` sets one.");
            0
        }
        Ok((200, body)) => {
            print!("{body}");
            if !body.ends_with('\n') {
                println!();
            }
            0
        }
        Ok((_, body)) => {
            eprintln!("{}", body.trim());
            1
        }
        Err(e) => {
            eprintln!("{e}");
            1
        }
    }
}

/// One GET to the agent API: its status and body.
fn get(path: &str) -> Result<(u16, String), String> {
    call("GET", path, None)
}

/// One request to the agent API, with a JSON body for a POST: its status and body.
fn call(method: &str, path: &str, body: Option<&serde_json::Value>) -> Result<(u16, String), String> {
    let (Ok(url), Ok(token)) = (std::env::var("MROS_AGENT_URL"), std::env::var("MROS_AGENT_TOKEN")) else { return Err(NOT_IN_A_TASK.into()) };
    let port: u16 = url.strip_prefix("http://127.0.0.1:").and_then(|p| p.trim_end_matches('/').parse().ok()).ok_or("MROS_AGENT_URL is not MROS's agent API on loopback")?;
    let mut s = TcpStream::connect(("127.0.0.1", port)).map_err(|e| format!("MROS's agent API did not answer: {e}"))?;
    let _ = s.set_read_timeout(Some(Duration::from_secs(120)));
    let payload = body.map(|b| b.to_string()).unwrap_or_default();
    let head = format!("{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nAuthorization: Bearer {token}\r\nConnection: close\r\n");
    let request = if body.is_some() { format!("{head}Content-Type: application/json\r\nContent-Length: {}\r\n\r\n{payload}", payload.len()) } else { format!("{head}\r\n") };
    s.write_all(request.as_bytes()).map_err(|e| e.to_string())?;
    let mut raw = Vec::new();
    s.read_to_end(&mut raw).map_err(|e| e.to_string())?;
    let text = String::from_utf8_lossy(&raw);
    let (head, body) = text.split_once("\r\n\r\n").ok_or("a malformed answer from MROS")?;
    let status: u16 = head.split_whitespace().nth(1).and_then(|s| s.parse().ok()).ok_or("a malformed answer from MROS")?;
    let chunked = head.lines().any(|l| l.to_ascii_lowercase().starts_with("transfer-encoding:") && l.to_ascii_lowercase().contains("chunked"));
    Ok((status, if chunked { unchunk(body) } else { body.to_string() }))
}

fn unchunk(body: &str) -> String {
    let mut out = String::new();
    let mut rest = body;
    while let Some((size, after)) = rest.split_once("\r\n") {
        let Ok(n) = usize::from_str_radix(size.trim(), 16) else { break };
        if n == 0 || after.len() < n {
            break;
        }
        out.push_str(&after[..n]);
        rest = after[n..].trim_start_matches("\r\n");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_command_is_listed_once_and_two_word_names_win() {
        let mut names: Vec<&str> = COMMANDS.iter().map(|c| c.name).collect();
        names.sort();
        let before = names.len();
        names.dedup();
        assert_eq!(before, names.len(), "a command is listed twice");
        assert_eq!(command_of(&["exp", "run", "e1"]).as_deref(), Some("exp run"));
        assert_eq!(command_of(&["exp", "frob"]).as_deref(), Some("exp"));
        assert_eq!(command_of(&["logs", "r1"]).as_deref(), Some("logs"));
        assert_eq!(command_of(&["discover", "openalex"]).as_deref(), Some("discover"));
        assert_eq!(command_of(&["frobnicate"]), None);
        assert!(COMMANDS.iter().filter(|c| c.status == Supported).all(|c| !c.what.is_empty()));
    }

    #[test]
    fn the_commands_doc_is_the_table() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/docs/integrations/orx-commands.md");
        // `MROS_REGENERATE_DOCS=1 cargo test` rewrites it from the table.
        if std::env::var("MROS_REGENERATE_DOCS").as_deref() == Ok("1") {
            std::fs::write(path, orx_commands_doc()).unwrap();
        }
        let doc = std::fs::read_to_string(path).unwrap_or_default();
        assert_eq!(doc, orx_commands_doc(), "docs/integrations/orx-commands.md is out of date: regenerate it from orx_commands_doc()");
    }

    #[test]
    fn outside_a_task_it_says_so() {
        // Only checks the message: the test process has no agent variables.
        if std::env::var("MROS_AGENT_URL").is_err() {
            assert!(get("/agent/v1/guide").unwrap_err().contains("inside an MROS task"));
        }
    }

    #[test]
    fn a_commands_help_is_its_line_in_the_table() {
        let wait = help_for(&["exp", "wait"]).unwrap();
        assert!(wait.starts_with("orx exp wait: records that you wait") && wait.contains("`orx skill`"), "{wait}");
        assert!(help_for(&["exp", "delete"]).unwrap().contains("archive it instead"));
        assert!(help_for(&["frobnicate"]).is_none(), "an unknown command gets the list");
        assert_eq!(main(&["exp".into(), "run".into(), "--help".into()]), 0, "no task needed for help");
    }

    #[test]
    fn values_are_encoded() {
        assert_eq!(enc("a b/c?d"), "a%20b%2Fc%3Fd");
        assert_eq!(unchunk("5\r\nhello\r\n6\r\n world\r\n0\r\n\r\n"), "hello world");
    }
}

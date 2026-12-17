//! R3's research plan (`mros-research-r3/1`), as `docs/R3-STAGES.md` pre-registered it: its
//! stages, who works each, and each stage's instructions, which a continuation card pins with
//! their digest (R3.6). The stage machine that runs them is R3.7's.
//!
//! Stage names are R3's own (`r3-…`), never R2's, so R2's plan and R3's never mix: which stage
//! revises what, and what each owes, are each plan's own.
use super::db::{Mandate, Ticket};
use super::research_plan::{self as rp, Made, Outcome, Quality, Records, Step};
use crate::server::Shared;
use crate::store::{insert_event, now_ms};
use anyhow::{bail, Context, Result};
use rusqlite::{Connection, OptionalExtension};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

/// R3's plan's name, as a continuation pins it.
pub const PLAN: &str = "mros-research-r3/1";

/// Each stage: its id, who works it (a role, `mros`, or `you`), its tickets' title, and its number.
pub const STAGES: &[(&str, &str, &str, &str)] = &[
    ("r3-repair", "owners", "Evidence repair", "1"),
    ("r3-implementation", "engineer", "Implementation", "2"),
    ("r3-code-review", "critic", "Code review", "3"),
    ("r3-pilot", "mros", "Pilot", "4"),
    ("r3-design-revision", "engineer", "Pilot-grounded design revision", "5"),
    ("r3-design-review", "critic", "Pilot-grounded design review", "6"),
    ("r3-design-approval", "you", "Design approval", "7"),
    ("r3-experiment", "mros", "Experiment", "8"),
    ("r3-results", "mros", "Results", "9"),
    ("r3-analysis", "analyst", "Analysis", "10"),
    ("r3-decision", "critic", "Decision", "11"),
    ("r3-write-up", "author", "Write-up", "12"),
];

/// R3.7c: your approval of R3's design, as its card's kind.
pub const DESIGN_CARD_KIND: &str = "research-design-approval";

/// R3's roles beyond R2's: who interprets MROS's figures, and who writes the report.
pub const NEW_ROLES: &[(&str, &str)] = &[("analyst", "results-analyst"), ("author", "paper-author")];

/// The bounds `docs/R3-STAGES.md` pre-registered.
#[allow(dead_code)] // R3.7's stage machine holds to them
pub const CODE_REVIEWS: u64 = 2;
pub const DESIGN_ROUNDS: u64 = 3;
pub const RERUNS: u64 = 1;

/// The design's shape in R3: R2's, with its registered tests, controls, seed plan and censoring
/// rule (R3.5).
const DESIGN_SHAPE: &str = r#"design: R2's design fields (hypothesis, procedure, arms, fixed, environment, metrics, alternatives, seeds, uncertainty, analysis, criteria, stopRule, requirements, compute), and: "registeredTests": [{"name": "optimum", "role": "primary", "hypothesis": "rr_…", "test": "iut-interior-optimum", "metric": "steps", "alpha": 0.05, "arms": {"optimum": "k64", "smallest": "k10", "largest": "k120"}, "interior": ["k20", "k40", "k64", "k90"], "lowerIsBetter": true}, {"name": "…", "role": "secondary", "hypothesis": "rr_…", "test": "paired-t" | "welch-t" | "tost-paired", "metric": "…", "alpha": 0.05, "arms": {"a": "…", "b": "…"}, "alternative": "less" | "greater" | "two-sided", "margin": 1.0 (tost-paired only)}], "controls": [{"arm": "…", "rulesOut": "…"}], "seedPlan": {"pilot": {"from": 1, "to": 20}, "confirmatory": {"from": 101, "to": 220}, "shared": true}, "censoring": {"maxShare": 0.1}. Arms that share seeds are compared by paired tests (or the interior optimum's), never Welch's; the seeds per arm are the confirmatory ones; the pilot's seeds never overlap them."#;

/// A decision's shape: a review of MROS's result.
const DECISION_SHAPE: &str = r#"decision: {"target": "rr_… (MROS's result)", "verdict": "accept" | "recover", "issues": [{"grounds": ["rr_…"], "severity": "blocking" | "major" | "minor"}], "obstacle": {"kind": "implementation-defect" | "sweep-failed" | "sweep-cut" | "recurring-failure", "evidence": ["rr_… or run_…"], "recovery": "repair-and-rerun" | "revise-hypothesis" | "harness-improvement"} (with "recover" only)}. A refuted or inconclusive hypothesis is a result, never an obstacle."#;

/// Each stage's instructions, and the kinds whose shapes it is given (MROS's stages and yours have
/// none). `{{…}}` is filled in when a stage starts, from MROS's records.
pub const TEMPLATES: &[(&str, &str, &[&str])] = &[
    (
        "r3-repair",
        "MROS's research plan for R3, stage 1: evidence repair, wave {{wave}}, working as {{member}}. MROS's chain check, from the chosen question to its design, found these records of yours failing rule 9, or citing a claim version since revised, each with MROS's reason:\n{{claims}}\nFor each, write a new version (`orx research revise <id> --file <file.json>`). A claim says only what its evidence supports: narrow an overstated finding to its passage's words and scope; relabel a method description as a paper-claim, or narrow it to the result its passage reports; revise an inference to cite the newest version of each premise, and to claim only what they support. A claim that a paper doesn't do something can't rest on one of its passages: replace it with what the paper does say, or narrow it to what MROS's own searches found. Add no new claim that something is absent. A record citing claim versions since revised cites the newest versions MROS names, and keeps only the conclusions they still support. Revise no record that isn't on this list. If one can't be repaired honestly, say so in your report: it then waits for the user's review.",
        &["claim"],
    ),
    (
        "r3-implementation",
        "MROS's research plan for R3, stage 2: the implementation, round {{round}}, working as {{member}}, in this objective's project, {{project}}. Implement the design {{design}} for the hypotheses {{hypotheses}}, using Python's standard library only. Make one experiment (`orx create-experiment {{project_id}} --title … --baseline --command 'python3 run.py'`){{parent}}, and work on its branch. Its command runs the experiment's tests when `MROS_SWEEP_ARM` is unset, and its sweep when it is set: then it takes its arm from `MROS_SWEEP_ARM` and its seeds as a range from `MROS_SWEEP_SEEDS` (`a-b`), runs each seed, and prints one line for each value: `MROS-RESULT {\"arm\": \"<arm>\", \"seed\": <n>, \"metric\": \"<name>\", \"value\": <number>}`. Name the arms and metrics as the design does. Its tests check that each arm does what the design says and each metric is computed as the design defines it. Commit everything on its branch, then run its tests in MROS's sandbox (`orx exp run <expId>`, then `orx exp wait <expId>`): MROS checks for a run of yours at the branch's last commit that exited 0. Report what you built, its commit, and what your tests check.{{review}}",
        &["claim"],
    ),
    (
        "r3-code-review",
        "MROS's research plan for R3, stage 3: the code review, round {{round}} of 2, working as {{member}}. Review the experiment {{experiment}} at commit {{commit}} in this objective's project against the design {{design}}. Read its code in your workspace (`git show {{commit}}`) and its test runs (`orx runs`, `orx logs <run>`). Check: each arm does what the design says; each metric is computed as the design defines it; its seeds are used as the design says; it prints one MROS-RESULT line for each value; its tests check what matters. Ground each issue in claims: an inference resting on the design's own claims, or a measurement citing a run. Write one review record targeting {{design_id}}, with its issues and its verdict: sound, or revise. MROS vouches that the code ran as committed, never that it is right: that is your review's to judge.",
        &["claim", "review"],
    ),
    (
        "r3-design-revision",
        "MROS's research plan for R3, stage 5: the design's revision, round {{round}} of 3, working as {{member}}. Revise the design {{design}} (`orx research revise {{design_id}} --file <file.json>`). Ground it in MROS's pilot, exploratory, on seeds {{pilot_seeds}}: {{pilot}}. Ground its effect size and its variance in measurements of MROS's pilot record, each citing one of its figures exactly (`{\"record\": \"<the pilot record's id>\", \"figure\": \"figures.<metric>.arms.<arm>.mean\", \"value\": <its value>}`, `.sd` for a standard deviation), and what you conclude from them in inferences on those measurements. Register its tests: one primary, for the intermediate memory optimum, an `iut-interior-optimum` test of K* against the smallest and the largest memory arms, K* being the pilot's best of the interior arms you list (`interior`), in the test's direction; and any secondary ones. Keep every arm the pilot ran, and no other: the code was reviewed for those. Register its controls, its seed plan (the pilot's seeds as they ran, confirmatory seeds after them, `shared` when every arm runs the same seeds) and its censoring rule. Each test names the hypothesis it tests, whose prediction must match it: its metric, seeds, test, arms and direction. Revise a hypothesis whose prediction doesn't (`orx research revise <id>`), saying why.{{review}}",
        &["claim", "hypothesis", "design"],
    ),
    (
        "r3-design-review",
        "MROS's research plan for R3, stage 6: the design review, round {{round}} of 3, working as {{member}}. Review the design {{design}} as a design review does: its arms, controls, alternatives, power, criteria and compute. Check too: its registered tests match its hypotheses' predictions; seed-matched arms are compared by paired tests; its primary test is the interior optimum's intersection–union test; its controls rule out the alternatives; its confirmatory seeds are apart from the pilot's. Write one review record targeting {{design_id}}, with its issues and its verdict: sound, or revise. The full experiment runs only on a design with a sound review and the user's approval.",
        &["claim", "review"],
    ),
    (
        "r3-analysis",
        "MROS's research plan for R3, stage 10: the analysis, working as {{member}}. MROS's result {{result_id}} gives each registered test's statistics and each hypothesis's status: {{statuses}}. Interpret them. State each tested hypothesis's status as MROS computed it, in a measurement citing the result's figure exactly (`{\"record\": \"{{result_id}}\", \"figure\": \"hypotheses.<its lineage>.status\", \"value\": \"<its status>\"}`), and cite any statistic you rely on the same way (`tests.<test name>.p`, …). Then write inferences on those measurements: what each result means, at its statistics' strength, and what else could explain it, its alternatives and confounders. A refuted or inconclusive hypothesis is a result: report it as one. MROS computed these figures from its own logs. It vouches for their arithmetic and provenance, never that the code computed its metric correctly: the code review's to judge.",
        &["claim"],
    ),
    (
        "r3-decision",
        "MROS's research plan for R3, stage 11: the decision, working as {{member}}. Review MROS's result {{result_id}} and its analysis. Accept it, or name an operational obstacle and its recovery: an implementation defect found, a sweep that failed or was cut short, or a failure recurring in two stages. A refuted or inconclusive hypothesis is a result, never an obstacle. Write one decision record (`orx research add decision --file <file.json>`) targeting {{result_id}}, with its verdict: accept, or recover, naming the obstacle, its evidence (record or run ids) and its recovery: repair-and-rerun (the implementation repaired, reviewed again, and the registered confirmatory sweep run again at its new commit, once in all), revise-hypothesis, or harness-improvement.",
        &["claim", "decision"],
    ),
    (
        "r3-write-up",
        "MROS's research plan for R3, stage 12: the write-up, working as {{member}}, in this objective's project, {{project}}. Write REPORT.md in your workspace (a clone of the project, on its own branch), and commit it there. It covers the question; the hypotheses and how they were revised; the design as registered; MROS's figures as MROS computed them in its result{{results}} (quote them, never recompute them); each hypothesis's status; the analysis; the decision, with any obstacle and its recovery; and the limitations, the shared model of the team and its judge among them. Name MROS's result by its id, and every claim it states by its record id (`rr_…`): MROS checks each id it names is one of this objective's records. Report a negative or inconclusive result as one. Then write a measurement for each finding it reports, citing MROS's result's figure exactly.",
        &["claim"],
    ),
];

/// A kind's shape in R3's instructions: R2's, with R3's design and decision.
fn shape(kind: &str) -> String {
    match kind {
        "design" => DESIGN_SHAPE.to_string(),
        "decision" => DECISION_SHAPE.to_string(),
        k => super::research_plan::shape_of(k).to_string(),
    }
}

/// The instructions a continuation pins: each stage's, with MROS's record rules and its shapes.
pub fn templates() -> Value {
    let mut out = serde_json::Map::new();
    for (stage, text, kinds) in TEMPLATES {
        let shapes: Vec<String> = kinds.iter().map(|k| shape(k)).collect();
        out.insert((*stage).to_string(), json!(format!("{text}\n\n{}\n\nShapes:\n{}", super::research_plan::RULES_TEXT, shapes.join("\n"))));
    }
    Value::Object(out)
}

/// Their digest, as a continuation records it.
pub fn digest() -> String {
    crate::approvals::subject_sha(&templates())
}

/// A stage's title and number, for its tickets and the plan's view.
pub fn stage_def(stage: &str) -> Option<(&'static str, &'static str, &'static str, &'static str)> {
    STAGES.iter().copied().find(|s| s.0 == stage)
}

// ---------- R3.7: the stage machine

/// At most this many waves of evidence repair, by premise depth (`docs/R3-STAGES.md` § Changes
/// since pre-registration).
pub const REPAIR_WAVES: i64 = 4;

/// R3's own steps: those after its continuation.
fn r3_steps(log: &[Step]) -> Vec<&Step> {
    let from = log.iter().rev().find(|s| s.kind == "continued").map(|s| s.seq).unwrap_or(i64::MAX);
    log.iter().filter(|s| s.seq > from).collect()
}

/// The continuation's team member for a profile, as its card pinned them.
fn member_of(mandate: &Mandate, profile: &str) -> Option<Value> {
    mandate.body["team"].as_array()?.iter().find(|m| m["profileId"] == profile).cloned()
}

/// The member one of R3's roles names.
fn role_member(mandate: &Mandate, role: &str) -> Option<Value> {
    member_of(mandate, mandate.body["research"]["r3"]["roles"][role].as_str()?)
}

/// A stage's instructions, as the continuation pinned them.
fn template(mandate: &Mandate, stage: &str) -> Result<String> {
    mandate.body["research"]["r3"]["templates"][stage].as_str().map(String::from).with_context(|| format!("its continuation pins no instructions for R3's {stage} stage"))
}

fn header(mandate: &Mandate) -> String {
    format!("The research objective “{}”: {}\n\n", mandate.body["title"].as_str().unwrap_or_default(), mandate.body["objective"].as_str().unwrap_or_default())
}

fn notify(state: &Shared, tx: &Connection, root: &Ticket, key: &str, reason: &str) -> Result<()> {
    let e = super::new_effect(state, "notify", root, None, json!({ "reason": reason }), key, now_ms())?;
    super::queue_effect(tx, root, &e)?;
    Ok(())
}

/// Stops R3's plan at a stage, saying why, once a reason: it waits for you.
fn stop_stage(state: &Shared, tx: &Connection, root: &Ticket, stage: &str, round: i64, part: &str, diagnosis: &str) -> Result<()> {
    let key = format!("stopped|r3|{stage}|{round}|{}", &crate::gateway::sha256_hex(format!("{part}|{diagnosis}").as_bytes())[..12]);
    if rp::append(state, tx, &root.id, &key, "stopped", stage, round, json!({ "diagnosis": diagnosis, "part": part }))?.is_some() {
        insert_event(tx, "research-plan-stopped", "mros", &rp::ids(root), &json!({ "stage": stage, "round": round, "diagnosis": diagnosis }), None, None)?;
        let title = rp::stage_def(stage).map(|d| d.2.to_lowercase()).unwrap_or_else(|_| stage.to_string());
        notify(state, tx, root, &key, &format!("“{}”'s research plan stopped at R3's {title} stage: {diagnosis}.", root.title))?;
    }
    Ok(())
}

/// Holds a stage whose claims MROS's claim judge held, once a set of held claims.
fn hold(state: &Shared, tx: &Connection, root: &Ticket, cur: &Step, q: &Quality, made: &mut Made) -> Result<()> {
    let (diagnosis, claims) = rp::held_words(q);
    let key = format!("stopped|{}|held|{}", cur.id, &crate::gateway::sha256_hex(claims.to_string().as_bytes())[..12]);
    if rp::append(state, tx, &root.id, &key, "stopped", &cur.stage, cur.round, json!({ "tickets": cur.detail["tickets"], "diagnosis": diagnosis, "held": claims }))?.is_some() {
        insert_event(tx, "research-plan-stopped", "mros", &rp::ids(root), &json!({ "stage": cur.stage, "round": cur.round, "diagnosis": diagnosis, "held": true }), None, None)?;
        // R3.2: each turn that wrote a held claim failed in a way its harness can learn from.
        made.quality |= !crate::quality::record(state, tx, &root.id, &cur.stage, claims.as_array().map(Vec::as_slice).unwrap_or_default(), "hold", None)?.is_empty();
        let title = rp::stage_def(&cur.stage).map(|d| d.2.to_lowercase()).unwrap_or_default();
        notify(state, tx, root, &key, &format!("“{}”'s research plan is held at R3's {title} stage: {diagnosis}.", root.title))?;
    }
    Ok(())
}

/// The statuses of a stage's tickets its mandate's expiry blocked, once nothing else of the stage
/// works: each other ticket final, or blocked the same way (`docs/R3-STAGES.md`, 2026-12-16).
/// None while one works, waits or is paused, or is blocked otherwise.
fn expiry_blocked(state: &Shared, c: &Connection, tickets: &[String]) -> Result<Vec<super::db::Status>> {
    let mut blocked = vec![];
    for t in tickets {
        let s = super::current_status(state, c, t)?.context("a stage's ticket has no status that verifies")?;
        if super::blocked_by_expiry(&s) {
            blocked.push(s);
        } else if !super::FINAL.contains(&s.status.as_str()) {
            return Ok(vec![]);
        }
    }
    Ok(blocked)
}

/// R3's plan stops where its continuation's expiry blocked its stage's tickets, once a set of
/// blocks: a block after a retry is a stop of its own (`docs/R3-STAGES.md`, 2026-12-16).
fn expiry_stop(state: &Shared, tx: &Connection, root: &Ticket, cur: &Step, blocked: &[super::db::Status]) -> Result<()> {
    let tickets: Vec<&str> = blocked.iter().map(|s| s.ticket_id.as_str()).collect();
    let statuses: Vec<&str> = blocked.iter().map(|s| s.id.as_str()).collect();
    let key = format!("stopped|{}|expired|{}", cur.id, &crate::gateway::sha256_hex(statuses.join(",").as_bytes())[..12]);
    let diagnosis = match tickets.as_slice() {
        [one] => format!("its ticket {one} was blocked: its continuation expired. Renew it, then resume the plan, and the same ticket runs again"),
        many => format!("its tickets {} were blocked: its continuation expired. Renew it, then resume the plan, and the same tickets run again", many.join(", ")),
    };
    if rp::append(state, tx, &root.id, &key, "stopped", &cur.stage, cur.round, json!({ "tickets": tickets, "diagnosis": diagnosis, "part": "expired" }))?.is_some() {
        insert_event(tx, "research-plan-stopped", "mros", &rp::ids(root), &json!({ "stage": cur.stage, "round": cur.round, "diagnosis": diagnosis }), None, None)?;
        let title = rp::stage_def(&cur.stage).map(|d| d.2.to_lowercase()).unwrap_or_else(|_| cur.stage.clone());
        notify(state, tx, root, &key, &format!("“{}”'s research plan stopped at R3's {title} stage: {diagnosis}.", root.title))?;
    }
    Ok(())
}

/// R3's plan takes its next step: called for a continued plan (`research_plan::advance`).
pub(super) fn advance(state: &Shared, tx: &Connection, root: &Ticket, mandate: &Mandate, log: &[Step], made: &mut Made) -> Result<()> {
    let r3 = r3_steps(log);
    let cur = r3.iter().rev().find(|s| s.kind == "stage").copied();
    let records = match crate::research::trusted(state, tx, &root.id) {
        Ok(r) => r,
        Err(e) => {
            let (stage, round) = cur.map(|c| (c.stage.clone(), c.round)).unwrap_or(("r3-repair".into(), 0));
            return stop_stage(state, tx, root, &stage, round, "records", &format!("{e:#}"));
        }
    };
    let Some(cur) = cur else { return repair_next(state, tx, root, mandate, log, &records, made) };
    let last_seq = |tx: &Connection| -> Result<i64> { Ok(tx.query_row("SELECT COALESCE(MAX(seq), 0) FROM research_plan_steps WHERE root_id = ?1", [&root.id], |r| r.get(0))?) };
    let before = last_seq(tx)?;
    match cur.stage.as_str() {
        "r3-repair" => repair_step(state, tx, root, mandate, log, cur, &records, made),
        "r3-implementation" => implementation_step(state, tx, root, mandate, cur, &records, made),
        "r3-code-review" => code_review_step(state, tx, root, mandate, cur, &records, made),
        "r3-pilot" => pilot_step(state, tx, root, mandate, cur, &records, made),
        "r3-design-revision" => design_revision_step(state, tx, root, mandate, cur, &records, made),
        "r3-design-review" => design_review_step(state, tx, root, mandate, cur, &records, made),
        "r3-design-approval" => design_approval_step(state, tx, root, cur),
        "r3-experiment" => experiment_step(state, tx, root, mandate, cur, made),
        "r3-analysis" => analysis_step(state, tx, root, mandate, cur, &records, made),
        "r3-decision" => decision_step(state, tx, root, mandate, log, cur, &records, made),
        "r3-write-up" => write_up_step(state, tx, root, mandate, cur, &records, made),
        // Stage 9 starts stage 10 in its own step; nothing waits at it.
        _ => Ok(()),
    }?;
    // The stage took no step, waiting on tickets its continuation's expiry blocked: the plan stops,
    // so it can be renewed, since nothing ends R3 at expiry (`docs/R3-STAGES.md`, 2026-12-16). A
    // stage that ends or stops on its own, at a cancelled or failed ticket it reads, does so first.
    if last_seq(tx)? == before {
        let blocked = expiry_blocked(state, tx, &rp::strings(&cur.detail["tickets"]))?;
        if !blocked.is_empty() {
            return expiry_stop(state, tx, root, cur, &blocked);
        }
    }
    Ok(())
}

/// How R3's plan stands, for the plan's view.
pub(super) fn status(state: &Shared, c: &Connection, log: &[Step], continued: &Step) -> Value {
    let r3 = r3_steps(log);
    let cur = r3.iter().rev().find(|s| s.kind == "stage").copied();
    // A stop is current while its stage's tickets are all final, or blocked by its mandate's
    // expiry (`docs/R3-STAGES.md`, 2026-12-16): a retried one running isn't.
    let finals = |s: &Step| rp::strings(&s.detail["tickets"]).iter().all(|t| super::current_status(state, c, t).ok().flatten().is_some_and(|x| super::FINAL.contains(&x.status.as_str()) || super::blocked_by_expiry(&x)));
    let stopped = r3.iter().rev().find(|s| s.kind == "stopped").copied().filter(|s| cur.is_none_or(|c| s.seq > c.seq && finals(c)));
    json!({
        "state": "continued", "plan": continued.detail["plan"], "continuation": continued.detail["continuation"],
        "stage": cur.map_or_else(|| continued.stage.clone(), |s| s.stage.clone()), "started": cur.is_some(),
        "round": cur.map(|s| s.round), "part": cur.map(|s| s.detail["part"].clone()),
        "stopped": stopped.map(|s| json!({ "stage": s.stage, "diagnosis": s.detail["diagnosis"], "held": s.detail["held"], "at": s.at })),
        "forReview": cur.map(|s| s.detail["forReview"].clone()),
    })
}

// ---------- stage 1: evidence repair

/// One record evidence repair gives its owner: a failing claim to narrow, or a record citing a
/// superseded version to re-cite.
#[derive(Debug, Clone)]
struct Item {
    id: String,
    lineage: String,
    owner: Option<String>,
    line: String,
    premises: Vec<String>,
}

/// The item for a record, at its lineage's newest version (only that one may be revised): its line
/// is `why` after the record's label, and, for an inference, its premises since revised.
fn item(records: &Records, id: &str, why: &str) -> Option<Item> {
    let r = rp::by_id(records, id)?;
    let newest = rp::newest(records, &r.lineage).unwrap_or(r);
    let premises = newest.body["premises"].as_array().into_iter().flatten().filter_map(Value::as_str).filter_map(|p| rp::lineage_of(records, p)).collect();
    let stale: Vec<String> = newest.body["premises"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .filter_map(|p| {
            let n = rp::lineage_of(records, p).and_then(|l| rp::newest(records, &l))?;
            (n.id != p).then(|| format!("{p} (now {})", n.id))
        })
        .collect();
    let note = if stale.is_empty() { String::new() } else { format!("; its premises since revised: {}", stale.join(", ")) };
    Some(Item { id: newest.id.clone(), lineage: newest.lineage.clone(), owner: newest.profile_id.clone(), line: format!("{}: {why}{note}", label(records, &newest.id)), premises })
}

fn label(records: &Records, id: &str) -> String {
    let r = rp::by_id(records, id);
    let kind = r.map(|r| if r.kind == "claim" { r.body["kind"].as_str().unwrap_or("claim").to_string() } else { r.kind.clone() }).unwrap_or_else(|| "record".into());
    let text = r.and_then(|r| r.body["text"].as_str().or(r.body["statement"].as_str())).map(|t| format!(" “{}”", t.chars().take(160).collect::<String>())).unwrap_or_default();
    format!("[{kind} {id}]{text}")
}

/// The claims a wave of evidence repair gives: each failing claim of the chain at its newest
/// version, and each inference of the chain citing a superseded version, except those an earlier
/// wave gave (`done`, by lineage). Only those at premise depth 0 among them: an inference waits
/// for every premise beneath it.
fn claim_items(chain: &Value, records: &Records, done: &BTreeSet<String>) -> Vec<Item> {
    let claims: Vec<&Value> = chain["claims"].as_array().into_iter().flatten().collect();
    let mut items: BTreeMap<String, Item> = BTreeMap::new();
    let mut add = |it: Option<Item>| {
        if let Some(it) = it.filter(|i| !done.contains(&i.lineage)) {
            items.entry(it.lineage.clone()).or_insert(it);
        }
    };
    for f in claims.iter().filter(|c| c["passes"] != true) {
        let id = f["claim"].as_str().unwrap_or_default();
        match f["newest"]["claim"].as_str() {
            None => add(item(records, id, f["why"].as_str().unwrap_or_default())),
            Some(n) => {
                if f["newest"]["passes"] != true {
                    add(item(records, n, f["newest"]["why"].as_str().unwrap_or_default()));
                }
                // What cites the superseded version re-cites the newest: the chain's inferences here,
                // its other records after the claim waves.
                for c in claims.iter().filter(|c| c["kind"] == "inference") {
                    let cid = c["claim"].as_str().unwrap_or_default();
                    let cites = rp::by_id(records, cid).and_then(|r| rp::newest(records, &r.lineage)).is_some_and(|r| r.body["premises"].as_array().is_some_and(|p| p.iter().any(|x| x == id)));
                    if cites {
                        add(item(records, cid, &format!("it cites {id}, since revised: cite its newest version, {n}, and claim only what it supports")));
                    }
                }
            }
        }
    }
    // Premise depth among the wave's items: 0 for one resting on none of them.
    fn depth(l: &str, items: &BTreeMap<String, Item>, seen: &mut BTreeSet<String>) -> usize {
        if !seen.insert(l.to_string()) {
            return 0;
        }
        let d = items.get(l).map(|i| i.premises.iter().filter(|p| items.contains_key(*p) && *p != l).map(|p| 1 + depth(p, items, seen)).max().unwrap_or(0)).unwrap_or(0);
        seen.remove(l);
        d
    }
    items.values().filter(|i| depth(&i.lineage, &items, &mut BTreeSet::new()) == 0).cloned().collect()
}

/// The chain's other records (its novelty assessment, hypotheses, critiques and contribution check;
/// never the question, the design or the design's reviews) that cite a superseded claim version:
/// each re-cites the newest, by its owner.
fn recite_items(chain: &Value, records: &Records) -> Vec<Item> {
    let mut out = vec![];
    for r in chain["records"].as_array().into_iter().flatten() {
        let kind = r["kind"].as_str().unwrap_or_default();
        let keep = matches!(kind, "novelty" | "hypothesis" | "critique") || (kind == "review" && r["role"] == "the contribution check");
        let Some(rec) = keep.then(|| r["record"].as_str().and_then(|id| rp::by_id(records, id))).flatten() else { continue };
        let stale: Vec<String> = crate::research::cited(&rec.body)
            .iter()
            .filter_map(|c| {
                let cited = rp::by_id(records, c).filter(|x| x.kind == "claim")?;
                let newest = rp::newest(records, &cited.lineage)?;
                (newest.version > cited.version).then(|| format!("{c} (now {})", newest.id))
            })
            .collect();
        if !stale.is_empty() {
            out.extend(item(records, &rec.id, &format!("it cites claim versions since revised, {}: cite the newest versions, and reconsider what it concludes from them", stale.join(", "))));
        }
    }
    out
}

/// The wave in flight: each of its tickets done, then its claims as MROS's claim judge found them.
#[allow(clippy::too_many_arguments)]
fn repair_step(state: &Shared, tx: &Connection, root: &Ticket, mandate: &Mandate, log: &[Step], cur: &Step, records: &Records, made: &mut Made) -> Result<()> {
    let tickets = rp::strings(&cur.detail["tickets"]);
    for t in &tickets {
        match rp::outcome(state, tx, t)? {
            Outcome::Wait => return Ok(()),
            Outcome::Cancelled => return rp::end_keyed(state, tx, root, "r3-ended", cur.round, "cancelled", &format!("you cancelled its evidence repair ticket {t}"), json!({ "stage": cur.stage, "ticket": t })),
            Outcome::Failed(why) => return rp::stop(state, tx, root, &cur.stage, cur.round, t, &why),
            Outcome::Done => {}
        }
    }
    match rp::quality(state, tx, &root.id, &tickets)? {
        Quality::Pending(_) => Ok(()),
        Quality::Clear { .. } => repair_next(state, tx, root, mandate, log, records, made),
        held => hold(state, tx, root, cur, &held, made),
    }
}

/// What follows: the next wave, the re-citation, or the stage's exit. Each read from the chain as
/// it stands, once every judgment asked of the objective has landed (the continuation's first).
fn repair_next(state: &Shared, tx: &Connection, root: &Ticket, mandate: &Mandate, log: &[Step], records: &Records, made: &mut Made) -> Result<()> {
    let pending: i64 = tx.query_row("SELECT COUNT(*) FROM judge_jobs WHERE root_id = ?1 AND state IN ('pending', 'running')", [&root.id], |r| r.get(0))?;
    if pending > 0 {
        return Ok(());
    }
    let r3 = r3_steps(log);
    let waves: Vec<&Step> = r3.iter().filter(|s| s.kind == "stage" && s.stage == "r3-repair").copied().collect();
    let done: BTreeSet<String> = waves.iter().flat_map(|s| rp::strings(&s.detail["lineages"])).collect();
    let recited = waves.iter().any(|s| s.detail["part"] == "recite");
    let wave = waves.iter().map(|s| s.round).max().unwrap_or(0) + 1;
    let chain = crate::research::chain_now(state, tx, &root.id)?;
    if !recited {
        let items = claim_items(&chain, records, &done);
        if !items.is_empty() {
            if wave > REPAIR_WAVES {
                let ids: Vec<&str> = items.iter().map(|i| i.id.as_str()).collect();
                return stop_stage(state, tx, root, "r3-repair", wave - 1, "waves", &format!("evidence repair ran its {REPAIR_WAVES} waves, and claims still wait for one: {}. Review them in the window, or resume to repair them", ids.join(", ")));
            }
            return start_wave(state, tx, root, mandate, wave, 1, "claims", &items, None, made);
        }
        let items = recite_items(&chain, records);
        if !items.is_empty() {
            return start_wave(state, tx, root, mandate, wave, 1, "recite", &items, None, made);
        }
    }
    repair_exit(state, tx, root, mandate, records, &chain, wave - 1, made)
}

/// The claims still failing R2's chain that evidence repair can't pass on: neither superseded by a
/// version that passes, nor waiting only for your review.
fn blocked(chain: &Value) -> (Vec<String>, Vec<String>) {
    let (mut blocked, mut review) = (vec![], vec![]);
    for c in chain["claims"].as_array().into_iter().flatten().filter(|c| c["passes"] != true) {
        let id = c["claim"].as_str().unwrap_or_default().to_string();
        let (passes, why) = match c["newest"].is_object() {
            true => (c["newest"]["passes"] == true, c["newest"]["why"].as_str().unwrap_or_default().to_string()),
            false => (false, c["why"].as_str().unwrap_or_default().to_string()),
        };
        if passes {
            continue;
        }
        if why.contains("requires review") || (!c["newest"].is_object() && c["requiresReview"] == true) {
            review.push(id);
        } else {
            blocked.push(format!("{id} ({why})"));
        }
    }
    (blocked, review)
}

/// The stage's exit: on to the implementation when R2's chain passes but for what needs your review.
#[allow(clippy::too_many_arguments)]
fn repair_exit(state: &Shared, tx: &Connection, root: &Ticket, mandate: &Mandate, records: &Records, chain: &Value, wave: i64, made: &mut Made) -> Result<()> {
    let (blocked, review) = blocked(chain);
    if !blocked.is_empty() {
        return stop_stage(state, tx, root, "r3-repair", wave.max(1), "exit", &format!("evidence repair left {} claims failing rule 9: {}. Review them in the window, which moves the plan on, or resume it to repair them again", blocked.len(), blocked.join("; ")));
    }
    start_implementation(state, tx, root, mandate, records, 1, 1, &review, None, None, made)
}

/// Starts a wave (its `n`th attempt, after resumes): one ticket per owner, each given its items.
#[allow(clippy::too_many_arguments)]
fn start_wave(state: &Shared, tx: &Connection, root: &Ticket, mandate: &Mandate, wave: i64, n: i64, part: &str, items: &[Item], held: Option<&Value>, made: &mut Made) -> Result<()> {
    let key = format!("stage|r3-repair|{wave}|{n}");
    if rp::has_key(tx, &root.id, &key)? {
        return Ok(());
    }
    let strangers: Vec<&str> = items.iter().filter(|i| i.owner.as_deref().and_then(|o| member_of(mandate, o)).is_none()).map(|i| i.id.as_str()).collect();
    if !strangers.is_empty() {
        return stop_stage(state, tx, root, "r3-repair", wave, "owners", &format!("evidence repair gives each record to its author, and these have none on R3's team: {}. Review them in the window, or decide how they are repaired", strangers.join(", ")));
    }
    let mut by_owner: BTreeMap<String, Vec<&Item>> = BTreeMap::new();
    for i in items {
        by_owner.entry(i.owner.clone().unwrap_or_default()).or_default().push(i);
    }
    let text = template(mandate, "r3-repair")?;
    let held_note = match held.and_then(Value::as_array).filter(|h| !h.is_empty()) {
        Some(h) => format!(
            "\n\nMROS's claim judge held this wave's last attempt, for these claims: {}. Revise each to what its passage supports, or say in your report why it can't be; every version is kept.",
            h.iter().map(|x| format!("{} ({})", x["claim"].as_str().unwrap_or_default(), x["why"].as_str().unwrap_or_default())).collect::<Vec<_>>().join("; ")
        ),
        None => String::new(),
    };
    let again = if n > 1 { format!(", resumed{}", if n > 2 { format!(" {}", n - 1) } else { String::new() }) } else { String::new() };
    let (mut tickets, mut assigned, mut lines, mut owners) = (vec![], serde_json::Map::new(), serde_json::Map::new(), serde_json::Map::new());
    for (owner, list) in &by_owner {
        let member = member_of(mandate, owner).context("a member vanished from its continuation's team")?;
        let what = list.iter().map(|i| format!("- {}", i.line)).collect::<Vec<_>>().join("\n");
        let body = rp::render(&text, &[("member", rp::member_name(&member)), ("wave", format!("{wave}")), ("claims", what)]);
        let title = format!("Evidence repair, wave {wave}{}: {}{again}", if part == "recite" { " (citations)" } else { "" }, rp::member_name(&member));
        let t = rp::make_ticket(state, tx, root, mandate, &member, &title, &format!("{}{body}{held_note}", header(mandate)), "r3-repair", None)?;
        assigned.insert(t.id.clone(), json!(list.iter().map(|i| i.id.clone()).collect::<Vec<_>>()));
        lines.insert(owner.clone(), json!(list.iter().map(|i| json!({ "id": i.id, "lineage": i.lineage, "owner": i.owner, "line": i.line, "premises": i.premises })).collect::<Vec<_>>()));
        owners.insert(t.id.clone(), json!(owner));
        tickets.push(t.id);
    }
    let detail = json!({ "plan": PLAN, "part": part, "tickets": tickets, "assigned": assigned, "owners": owners, "items": lines, "lineages": items.iter().map(|i| i.lineage.clone()).collect::<Vec<_>>() });
    rp::append(state, tx, &root.id, &key, "stage", "r3-repair", wave, detail)?.context("its step was taken already")?;
    insert_event(tx, "research-stage-started", "mros", &rp::ids(root), &json!({ "stage": "r3-repair", "round": wave, "tickets": tickets.len(), "attempt": n, "part": part }), None, None)?;
    made.tickets.extend(tickets);
    Ok(())
}

// ---------- stages 2 to 4: the implementation, its code review, and the pilot (R3.7b)

/// A single-ticket stage's ticket.
fn single(cur: &Step) -> String {
    rp::strings(&cur.detail["tickets"]).last().cloned().unwrap_or_default()
}

/// R3's plan ends: you cancelled one of its tickets.
fn cancelled(state: &Shared, tx: &Connection, root: &Ticket, cur: &Step, ticket: &str) -> Result<()> {
    let title = rp::stage_def(&cur.stage).map(|d| d.2.to_lowercase()).unwrap_or_default();
    rp::end_keyed(state, tx, root, "r3-ended", cur.round, "cancelled", &format!("you cancelled its {title} ticket {ticket}"), json!({ "stage": cur.stage, "ticket": ticket }))
}

/// The newest version of R3's design: R2's design's lineage, revised from stage 5 on.
fn design_now<'a>(mandate: &Mandate, records: &'a Records) -> Result<&'a crate::research::Record> {
    let r2 = mandate.body["research"]["r3"]["r2"]["design"].as_str().unwrap_or_default();
    rp::lineage_of(records, r2).and_then(|l| rp::newest(records, &l)).context("R2's design isn't one of this objective's records")
}

/// R3.9 (gate rule 14): your card injecting an obstacle into R3's running confirmatory sweep.
pub(crate) const INJECTION_KIND: &str = "research-obstacle-injection";

/// Your injection card, asked in the window: only while R3's plan runs its confirmatory sweep,
/// one a run. It stops one shard; it starts nothing and costs nothing.
pub(crate) fn injection_request(state: &Shared, root_id: &str) -> Result<(String, String, Value)> {
    state.store.read(|c| {
        let root = super::verified_ticket(state, c, root_id)?;
        let log = rp::steps(state, c, &root.id)?;
        let cur = r3_steps(&log).into_iter().rev().find(|s| s.kind == "stage").cloned().context("its objective has no R3 plan: an obstacle is injected only into R3's confirmatory sweep")?;
        if cur.stage != "r3-experiment" {
            bail!("R3's plan isn't at its confirmatory sweep (it is at {}): an obstacle is injected only into one that is running", rp::stage_def(&cur.stage).map(|d| d.2.to_lowercase()).unwrap_or(cur.stage.clone()));
        }
        let card = cur.detail["card"].as_str().unwrap_or_default().to_string();
        let run: Option<(String, String)> = c.query_row("SELECT id, status FROM runs WHERE json_extract(manifest, '$.sweep.approvalId') = ?1", [&card], |r| Ok((r.get(0)?, r.get(1)?))).optional()?;
        let Some((run_id, status)) = run else { bail!("its confirmatory sweep hasn't started: an obstacle is injected only into one that is running") };
        if status != "running" {
            bail!("its confirmatory sweep's run {run_id} is {status}, not running: there is nothing to inject into");
        }
        let asked: i64 = c.query_row("SELECT COUNT(*) FROM approvals WHERE kind = ?1 AND json_extract(subject, '$.run') = ?2 AND status IN ('pending', 'approved', 'consumed')", [INJECTION_KIND, &run_id], |r| r.get(0))?;
        if asked > 0 {
            bail!("an obstacle was asked into its run {run_id} already: one a sweep");
        }
        let subject = json!({ "objective": root.id, "run": run_id, "card": card, "stage": "r3-experiment", "round": cur.round });
        let title = format!("Inject an obstacle into R3's confirmatory sweep for “{}”", root.title);
        let detail = format!(
            "Stops one shard of the confirmatory sweep {run_id} mid-run: the first shard MROS's launcher has running when it reads your card. That shard's seeds are censored, the reason naming this card, and an obstacle a decision names for this sweep is recorded as injected, naming it. It starts nothing and costs nothing. R3's gate, rule 14: an obstacle is injected only on your card, and labelled so."
        );
        Ok((title, detail, subject))
    })
}

/// Your injection card, approved with presence: used, then the control file MROS's launcher reads
/// in the run's folder. A run no longer running takes nothing, and the card stays unused.
pub(crate) fn inject(state: &Shared, approval: &crate::store::Approval) -> Result<()> {
    let run_id = approval.subject["run"].as_str().unwrap_or_default();
    let run = state.store.get_run(run_id)?.with_context(|| format!("its run {run_id} is gone"))?;
    if run.status != "running" {
        bail!("its sweep's run {run_id} is {}, not running: nothing was injected, and your card is unused", run.status);
    }
    crate::approvals::consume(state, &approval.id, INJECTION_KIND, &crate::approvals::subject_sha(&approval.subject))?;
    let dir = std::path::PathBuf::from(run.run_dir.as_deref().context("a sweep's run has a folder")?);
    let tmp = dir.join("inject.json.tmp");
    std::fs::write(&tmp, serde_json::to_vec(&json!({ "card": approval.id }))?)?;
    std::fs::rename(&tmp, dir.join("inject.json"))?;
    let ids = crate::store::EventIds { approval_id: Some(approval.id.clone()), run_id: Some(run_id.to_string()), ..Default::default() };
    state.store.record_event("obstacle-injection-approved", "mros", &ids, &json!({ "run": run_id, "card": approval.id }), None, None)?;
    Ok(())
}

/// The card of yours on which an obstacle was injected into a run, from MROS's own records alone:
/// a used injection card for that run, verifying, and the run's censored rows naming it.
fn injection_on(state: &Shared, tx: &Connection, run_id: &str) -> Result<Option<String>> {
    let cards: Vec<String> = {
        let mut st = tx.prepare("SELECT id FROM approvals WHERE kind = ?1 AND status = 'consumed' AND json_extract(subject, '$.run') = ?2 ORDER BY created_at")?;
        let rows = st.query_map([INJECTION_KIND, run_id], |r| r.get::<_, String>(0))?;
        rows.collect::<rusqlite::Result<_>>()?
    };
    let rows = crate::sweep::of_run_in(state, tx, run_id)?;
    for c in cards {
        let valid = crate::store::Store::approval_in(tx, &c)?.is_some_and(|a| crate::integrity::approval_valid(&state.secrets, &a));
        let named = format!("on your card {c}:");
        if valid && rows.iter().any(|(r, ok)| *ok && r.censored && r.why.as_deref().is_some_and(|w| w.contains(&named))) {
            return Ok(Some(c));
        }
    }
    Ok(None)
}

/// Whether every seed a run censored was censored by your card: the injection was all that
/// happened to it (R3-GATE version 3).
fn only_injected(state: &Shared, tx: &Connection, run_id: &str, card: &str) -> Result<bool> {
    let named = format!("on your card {card}:");
    let rows = crate::sweep::of_run_in(state, tx, run_id)?;
    Ok(rows.iter().filter(|(r, ok)| *ok && r.censored).all(|(r, _)| r.why.as_deref().is_some_and(|w| w.contains(&named))))
}

/// The obstacle a decision names, as MROS records it: injected, naming your card, only when MROS's
/// own records show an injection into the result's sweep, and nothing else censored a seed of it,
/// and the obstacle is that sweep cut or failed; never from the decision's words. A run where a
/// real failure happened too records it as not injected (R3-GATE version 3).
fn obstacle_of(state: &Shared, tx: &Connection, records: &Records, result: &str, o: &Value, recovery: &str, outcome: &str) -> Result<Value> {
    let run = rp::by_id(records, result).and_then(|r| r.body["run"].as_str().map(String::from));
    let card = match (o["kind"].as_str(), run) {
        (Some("sweep-cut" | "sweep-failed"), Some(run)) => match injection_on(state, tx, &run)? {
            Some(c) if only_injected(state, tx, &run, &c)? => Some(c),
            _ => None,
        },
        _ => None,
    };
    Ok(json!({ "kind": o["kind"], "evidence": o["evidence"], "recovery": recovery, "outcome": outcome, "injected": card.is_some(), "card": card }))
}

/// R3.9 (gate rule 15): the facts each of R3's three statuses rests on, recorded beside its end
/// from MROS's own records alone, never a verdict. Whether each is met is your call.
/// - **S, the scientific workflow:** the outcome, MROS's results with each hypothesis's and test's
///   status, the report's commit, and rule 9 over the design's chain and over the interpretation.
/// - **O, obstacle recovery:** each obstacle MROS recorded, its recovery and outcome, real or
///   injected; each injection card used, whether it took effect and whether a decision named it;
///   or "no obstacle arose".
/// - **H, live Harness² improvement:** TaskBench's runs on the team's profiles and their outcomes,
///   and the team's adoptions; or none.
#[allow(clippy::too_many_arguments)]
fn facts(state: &Shared, tx: &Connection, root: &Ticket, mandate: &Mandate, records: &Records, results: &[String], report: &Value, interpretation: &Value) -> Result<Value> {
    let failing = |claims: &Value| -> Vec<Value> { claims.as_array().into_iter().flatten().filter(|c| c["passes"] != true).map(|c| json!({ "claim": c["claim"], "why": c["why"], "requiresReview": c["requiresReview"] })).collect() };
    let results: Vec<Value> = results
        .iter()
        .filter_map(|id| rp::by_id(records, id))
        .map(|r| {
            let hypotheses: serde_json::Map<String, Value> = r.body["hypotheses"].as_object().into_iter().flatten().map(|(l, h)| (l.clone(), h["status"].clone())).collect();
            let tests: Vec<Value> = r.body["tests"].as_array().into_iter().flatten().map(|t| json!({ "test": t["name"], "role": t["role"], "status": t["status"], "why": t.get("why") })).collect();
            json!({ "result": r.id, "run": r.body["run"], "hypotheses": hypotheses, "tests": tests })
        })
        .collect();
    let chain = crate::research::chain_now(state, tx, &root.id)?;
    let design = chain["records"].as_array().into_iter().flatten().find(|r| r["role"] == "the design").map(|r| r["record"].clone());
    let s = json!({
        "outcome": "documented-result", "results": results, "report": report,
        "rule9": {
            "design": { "design": design, "holds": chain["holds"], "failing": chain["failing"], "problems": chain["problems"], "failingClaims": failing(&chain["claims"]) },
            "interpretation": { "holds": interpretation["holds"], "failing": interpretation["failing"], "failingClaims": failing(&interpretation["claims"]) },
        },
    });
    // O: MROS's obstacle records, and your injection cards.
    let obstacles: Vec<Value> = records
        .iter()
        .filter(|r| r.kind == "obstacle" && r.author == "mros")
        .map(|r| json!({ "record": r.id, "kind": r.body["kind"], "evidence": r.body["evidence"], "recovery": r.body["recovery"], "outcome": r.body["outcome"], "injected": r.body["injected"], "card": r.body["card"] }))
        .collect();
    let cards: Vec<(String, String)> = {
        let mut st = tx.prepare("SELECT id, json_extract(subject, '$.run') FROM approvals WHERE kind = ?1 AND json_extract(subject, '$.objective') = ?2 AND status = 'consumed' ORDER BY created_at")?;
        let rows = st.query_map([INJECTION_KIND, root.id.as_str()], |r| Ok((r.get::<_, String>(0)?, r.get::<_, Option<String>>(1)?.unwrap_or_default())))?;
        rows.collect::<rusqlite::Result<_>>()?
    };
    let mut injections = vec![];
    for (card, run) in cards {
        let took = injection_on(state, tx, &run)?.as_deref() == Some(card.as_str());
        let named = obstacles.iter().any(|o| o["card"] == card.as_str());
        injections.push(json!({ "card": card, "run": run, "tookEffect": took, "namedByADecision": named }));
    }
    let none = (obstacles.is_empty() && injections.is_empty()).then_some("no obstacle arose");
    let o = json!({ "obstacles": obstacles, "injections": injections, "none": none });
    // H: TaskBench's runs on the team's profiles, and the team's adoptions.
    let team: Vec<String> = mandate.body["team"].as_array().into_iter().flatten().filter_map(|m| m["profileId"].as_str().map(String::from)).collect();
    let (mut runs, mut adoptions) = (vec![], vec![]);
    for p in &team {
        let mut st = tx.prepare("SELECT i.id, r.run_id FROM improvements i JOIN improvement_runs r ON r.improvement_id = i.id WHERE i.benchmark = 'taskbench' AND i.profile_id = ?1 ORDER BY r.at")?;
        let pairs: Vec<(String, String)> = st.query_map([p], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
        for (improvement, run_id) in pairs {
            let run: Option<(String, Option<String>)> = tx.query_row("SELECT status, run_dir FROM runs WHERE id = ?1", [&run_id], |r| Ok((r.get(0)?, r.get(1)?))).optional()?;
            let (status, dir) = run.unwrap_or(("gone".into(), None));
            let said: Option<Value> = dir.and_then(|d| std::fs::read(std::path::Path::new(&d).join("refine").join("taskbench-results.json")).ok()).and_then(|b| serde_json::from_slice(&b).ok());
            let outcome = match (status.as_str(), &said) {
                ("done", Some(r)) if r["complete"] == true => "complete",
                ("done", Some(r)) if r["reproduced"] == false => "not reproduced",
                ("queued" | "running", _) => status.as_str(),
                _ => "incomplete",
            };
            runs.push(json!({ "profile": p, "improvement": improvement, "run": run_id, "status": status, "outcome": outcome }));
        }
        let mut st = tx.prepare("SELECT * FROM harness_adoptions WHERE profile_id = ?1 AND kind != 'baseline' ORDER BY at, rowid")?;
        let rows: Vec<crate::store::HarnessAdoption> = st.query_map([p], crate::store::harness_adoption_from_row)?.collect::<rusqlite::Result<_>>()?;
        for a in rows {
            adoptions.push(json!({ "profile": a.profile_id, "kind": a.kind, "version": a.version_id, "previous": a.previous_version_id, "approval": a.approval_id, "at": a.at, "verified": crate::profiles::adoption_verified(state, &a) }));
        }
    }
    let none = (runs.is_empty() && adoptions.is_empty()).then_some("no TaskBench run or adoption on the team's profiles");
    let h = json!({ "team": team, "taskbench": runs, "adoptions": adoptions, "none": none });
    Ok(json!({ "S": s, "O": o, "H": h, "statuses": "yours: MROS records these facts, never whether each status is met" }))
}

/// A decision's obstacle, labelled by MROS (`obstacle_of`) and recorded, checked (R3.5): one path
/// for a decision's recovery and for your call past its bound.
#[allow(clippy::too_many_arguments)]
fn record_decided(state: &Shared, tx: &Connection, root: &Ticket, ticket: &str, records: &Records, result: &str, o: &Value, recovery: &str, outcome: &str) -> Result<crate::research::Record> {
    let body = obstacle_of(state, tx, records, result, o, recovery, outcome)?;
    crate::results::record_obstacle(state, tx, &root.id, Some(ticket), &body)
}

/// The pilot card's life: a day, shortened in tests (`MROS_TEST_PILOT_TTL_MS`) so one can lapse.
fn pilot_ttl() -> i64 {
    if super::test_mode() {
        if let Some(ms) = std::env::var("MROS_TEST_PILOT_TTL_MS").ok().and_then(|m| m.parse().ok()) {
            return ms;
        }
    }
    crate::approvals::PENDING_TTL_MS
}

/// What the next stage's ticket is told of the claims that require the user's review, which
/// MROS's judges left open (R3.9): each with why.
fn review_note(state: &Shared, tx: &Connection, root: &Ticket, ids: &[String]) -> Result<String> {
    if ids.is_empty() {
        return Ok(String::new());
    }
    let all = crate::research::of_root(state, tx, &root.id)?;
    let judgments = crate::judge::of_root(state, tx, &root.id)?;
    let (disagreements, reviews) = crate::judge::disagreements_and_reviews(state, tx, &root.id)?;
    let standings = crate::research::standings(&all, &judgments, &disagreements, &reviews);
    let lines: Vec<String> = ids.iter().map(|id| match standings.get(id.as_str()) {
        Some((_, why)) => format!("{id} ({why})"),
        None => id.clone(),
    }).collect();
    Ok(format!(
        "\n\nThese claims of R3's earlier stages require the user's review, which MROS's judges left open: {}. Weigh each as unreviewed: rest nothing on one as though it were settled, and say so wherever you rely on it.",
        lines.join("; ")
    ))
}

/// R3.9: rule 9 over R3's interpretation of its result: the newest version of each claim its
/// analysis, decision and write-up tickets wrote, and the claims each decision cites, with each
/// inference's premises in turn (`docs/R3-STAGES.md`, its dated changes).
fn interpretation(state: &Shared, tx: &Connection, root: &Ticket, records: &Records) -> Result<Value> {
    let log = rp::steps(state, tx, &root.id)?;
    let tickets: BTreeSet<String> = r3_steps(&log).iter().filter(|s| s.kind == "stage" && matches!(s.stage.as_str(), "r3-analysis" | "r3-decision" | "r3-write-up")).flat_map(|s| rp::strings(&s.detail["tickets"])).collect();
    let newest = |lineage: &str| records.iter().filter(|r| r.lineage == lineage).max_by_key(|r| r.version);
    let mut start: Vec<(String, String)> = vec![];
    let mut lineages: BTreeSet<&str> = BTreeSet::new();
    for r in records.iter().filter(|r| r.kind == "claim" && r.ticket_id.as_ref().is_some_and(|t| tickets.contains(t))) {
        if lineages.insert(r.lineage.as_str()) {
            if let Some(n) = newest(&r.lineage) {
                start.push((n.id.clone(), n.ticket_id.clone().unwrap_or_default()));
            }
        }
    }
    for d in records.iter().filter(|r| r.kind == "decision" && r.ticket_id.as_ref().is_some_and(|t| tickets.contains(t))) {
        for id in crate::research::cited(&d.body).into_iter().filter(|id| rp::by_id(records, id).is_some_and(|r| r.kind == "claim")) {
            start.push((id, d.id.clone()));
        }
    }
    crate::research::rule9_over(state, tx, &root.id, start)
}

fn held_note(held: Option<&Value>) -> String {
    match held.and_then(Value::as_array).filter(|h| !h.is_empty()) {
        Some(h) => format!(
            "\n\nMROS's claim judge held this stage's last attempt, for these claims: {}. Revise each to what its passage supports (`orx research revise <id> --file <file.json>`), or rest your records on other claims; every version is kept.",
            h.iter().map(|x| format!("{} ({})", x["claim"].as_str().unwrap_or_default(), x["why"].as_str().unwrap_or_default())).collect::<Vec<_>>().join("; ")
        ),
        None => String::new(),
    }
}

fn again(n: i64) -> String {
    if n > 1 {
        format!(", resumed{}", if n > 2 { format!(" {}", n - 1) } else { String::new() })
    } else {
        String::new()
    }
}

fn rounded(title: &str, round: i64) -> String {
    if round > 1 {
        format!("{title}, round {round}")
    } else {
        title.to_string()
    }
}

/// Stage 2's ticket, for the Experimental Engineer's role: round 1 after evidence repair, a later
/// one after a code review asked for revision (`after`: that review, and the experiment to build on).
#[allow(clippy::too_many_arguments)]
fn start_implementation(state: &Shared, tx: &Connection, root: &Ticket, mandate: &Mandate, records: &Records, round: i64, n: i64, for_review: &[String], after: Option<&Value>, held: Option<&Value>, made: &mut Made) -> Result<()> {
    let key = format!("stage|r3-implementation|{round}|{n}");
    if rp::has_key(tx, &root.id, &key)? {
        return Ok(());
    }
    let member = role_member(mandate, "engineer").context("R3's roles name no engineer")?;
    let design = design_now(mandate, records)?;
    let mut hypotheses: Vec<String> = design.body["hypothesis"].as_str().map(String::from).into_iter().collect();
    hypotheses.extend(design.body["registeredTests"].as_array().into_iter().flatten().filter_map(|t| t["hypothesis"].as_str().map(String::from)));
    hypotheses.dedup();
    let (parent, review) = match after {
        Some(a) => (
            format!(", a child of the experiment {} (its branch {} is in your workspace: `--parent {}` in place of `--baseline`)", a["experiment"].as_str().unwrap_or_default(), a["branch"].as_str().unwrap_or_default(), a["experiment"].as_str().unwrap_or_default()),
            format!("\n\nThe code review {} asked for a revision, with these issues: {}. Revise the code to answer each, commit, and run its tests again.", rp::token("review", a["review"].as_str().unwrap_or_default()), a["issues"].as_str().unwrap_or("none named")),
        ),
        None => (String::new(), String::new()),
    };
    let values = [
        ("member", rp::member_name(&member)),
        ("round", round.to_string()),
        ("project", format!("{} ({})", mandate.body["projectName"].as_str().unwrap_or_default(), mandate.body["projectId"].as_str().unwrap_or_default())),
        ("project_id", mandate.body["projectId"].as_str().unwrap_or_default().to_string()),
        ("design", rp::token("design", &design.id)),
        ("hypotheses", rp::hypotheses_text(records, &hypotheses)),
        ("parent", parent),
        ("review", review),
    ];
    let body = rp::render(&template(mandate, "r3-implementation")?, &values);
    let t = rp::make_ticket(state, tx, root, mandate, &member, &format!("{}{}", rounded("Implementation", round), again(n)), &format!("{}{body}{}", header(mandate), held_note(held)), "r3-implementation", None)?;
    let detail = json!({ "plan": PLAN, "tickets": [t.id], "design": design.id, "hypotheses": hypotheses, "forReview": for_review, "after": after });
    rp::append(state, tx, &root.id, &key, "stage", "r3-implementation", round, detail)?.context("its step was taken already")?;
    insert_event(tx, "research-stage-started", "mros", &rp::ids(root), &json!({ "stage": "r3-implementation", "round": round, "tickets": 1, "attempt": n }), None, None)?;
    made.tickets.push(t.id);
    Ok(())
}

/// What stage 2 owes, as MROS checks it: an experiment its ticket made, whose branch's last commit
/// has a run of its tests (its command, `MROS_SWEEP_ARM` unset) that exited 0. The newest such.
fn owed_experiment(state: &Shared, tx: &Connection, ticket: &str) -> std::result::Result<Value, String> {
    let ids: Vec<String> = (|| -> Result<Vec<String>> {
        let mut st = tx.prepare("SELECT id FROM experiments WHERE json_extract(origin, '$.ticket') = ?1 ORDER BY created_at DESC, rowid DESC")?;
        let rows = st.query_map([ticket], |r| r.get(0))?.collect::<rusqlite::Result<Vec<String>>>()?;
        Ok(rows)
    })()
    .map_err(|e| format!("{e:#}"))?;
    if ids.is_empty() {
        return Err("its implementation ticket made no experiment (`orx create-experiment …`)".into());
    }
    let mut why = vec![];
    for id in &ids {
        let Some(e) = crate::store::Store::experiment_in(tx, id).map_err(|e| format!("{e:#}"))? else { continue };
        let origin = match crate::agent_experiments::origin_of(state, &e) {
            Ok(Some(o)) => o,
            _ => {
                why.push(format!("{id}'s record doesn't verify"));
                continue;
            }
        };
        let ws = std::path::PathBuf::from(origin["workspace"].as_str().unwrap_or_default());
        let branch = origin["branch"].as_str().unwrap_or_default().to_string();
        let Some(head) = crate::workspaces::rev_blocking(&ws, &format!("refs/heads/{branch}")) else {
            why.push(format!("{id}'s branch {branch} has no commit"));
            continue;
        };
        let runs = crate::store::Store::runs_in(tx, &e.id).map_err(|e| format!("{e:#}"))?;
        match runs.iter().find(|r| r.status == "done" && r.exit_code == Some(0) && r.source_rev.as_deref() == Some(head.as_str())) {
            Some(r) => return Ok(json!({ "experiment": e.id, "slug": e.slug, "branch": branch, "workspace": ws, "commit": head, "testRun": r.id })),
            None => why.push(format!("{id} has no run of its tests at its branch's last commit ({}) that exited 0", &head[..12.min(head.len())])),
        }
    }
    Err(format!("its implementation owes a run of its experiment's tests at its branch's last commit that exited 0: {}", why.join("; ")))
}

/// The implementation's branch, fetched into the objective's project (a project MROS made for R3),
/// never forced: the later stages' clones read the code from there.
fn fetch_into_project(tx: &Connection, mandate: &Mandate, built: &Value) -> std::result::Result<(), String> {
    let project = mandate.body["projectId"].as_str().unwrap_or_default();
    let path: String = tx.query_row("SELECT path FROM projects WHERE id = ?1", [project], |r| r.get(0)).map_err(|_| format!("its project {project} is gone"))?;
    let branch = built["branch"].as_str().unwrap_or_default();
    let out = crate::workspaces::git_blocking(std::path::Path::new(&path))
        .args(["fetch", "--quiet", "--no-tags", built["workspace"].as_str().unwrap_or_default(), &format!("refs/heads/{branch}:refs/heads/{branch}")])
        .output()
        .map_err(|e| format!("could not run git: {e}"))?;
    if !out.status.success() {
        return Err(format!("its branch {branch} couldn't be fetched into the project: {}", String::from_utf8_lossy(&out.stderr).trim().chars().take(300).collect::<String>()));
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn implementation_step(state: &Shared, tx: &Connection, root: &Ticket, mandate: &Mandate, cur: &Step, records: &Records, made: &mut Made) -> Result<()> {
    let ticket = single(cur);
    match rp::outcome(state, tx, &ticket)? {
        Outcome::Wait => return Ok(()),
        Outcome::Cancelled => return cancelled(state, tx, root, cur, &ticket),
        Outcome::Failed(why) => return rp::stop(state, tx, root, &cur.stage, cur.round, &ticket, &why),
        Outcome::Done => {}
    }
    let mut built = match owed_experiment(state, tx, &ticket) {
        Ok(b) => b,
        Err(why) => return rp::stop(state, tx, root, &cur.stage, cur.round, &ticket, &why),
    };
    match rp::quality(state, tx, &root.id, std::slice::from_ref(&ticket))? {
        Quality::Pending(_) => return Ok(()),
        Quality::Clear { .. } => {}
        held => return hold(state, tx, root, cur, &held, made),
    }
    if let Err(why) = fetch_into_project(tx, mandate, &built) {
        return rp::stop(state, tx, root, &cur.stage, cur.round, &ticket, &why);
    }
    built["design"] = json!(design_now(mandate, records)?.id);
    built["rerun"] = cur.detail["after"]["rerun"].clone();
    start_code_review(state, tx, root, mandate, records, cur.round, 1, &built, None, made)
}

/// Stage 3's ticket, for the Research Critic's role: a review of the code against the design.
#[allow(clippy::too_many_arguments)]
fn start_code_review(state: &Shared, tx: &Connection, root: &Ticket, mandate: &Mandate, records: &Records, round: i64, n: i64, built: &Value, held: Option<&Value>, made: &mut Made) -> Result<()> {
    let key = format!("stage|r3-code-review|{round}|{n}");
    if rp::has_key(tx, &root.id, &key)? {
        return Ok(());
    }
    let member = role_member(mandate, "critic").context("R3's roles name no critic")?;
    let design = design_now(mandate, records)?;
    let commit = built["commit"].as_str().unwrap_or_default();
    let values = [
        ("member", rp::member_name(&member)),
        ("round", round.to_string()),
        ("experiment", format!("{} (its branch {})", built["experiment"].as_str().unwrap_or_default(), built["branch"].as_str().unwrap_or_default())),
        ("commit", commit.to_string()),
        ("design", rp::token("design", &design.id)),
        ("design_id", design.id.clone()),
    ];
    let body = rp::render(&template(mandate, "r3-code-review")?, &values);
    let t = rp::make_ticket(state, tx, root, mandate, &member, &format!("{}{}", rounded("Code review", round), again(n)), &format!("{}{body}{}", header(mandate), held_note(held)), "r3-code-review", None)?;
    let mut detail = built.clone();
    detail["plan"] = json!(PLAN);
    detail["tickets"] = json!([t.id]);
    detail["design"] = json!(design.id);
    rp::append(state, tx, &root.id, &key, "stage", "r3-code-review", round, detail)?.context("its step was taken already")?;
    insert_event(tx, "research-stage-started", "mros", &rp::ids(root), &json!({ "stage": "r3-code-review", "round": round, "tickets": 1, "attempt": n }), None, None)?;
    made.tickets.push(t.id);
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn code_review_step(state: &Shared, tx: &Connection, root: &Ticket, mandate: &Mandate, cur: &Step, records: &Records, made: &mut Made) -> Result<()> {
    let ticket = single(cur);
    match rp::outcome(state, tx, &ticket)? {
        Outcome::Wait => return Ok(()),
        Outcome::Cancelled => return cancelled(state, tx, root, cur, &ticket),
        Outcome::Failed(why) => return rp::stop(state, tx, root, &cur.stage, cur.round, &ticket, &why),
        Outcome::Done => {}
    }
    let design = cur.detail["design"].as_str().unwrap_or_default();
    let l = rp::lineage_of(records, design).unwrap_or_default();
    let Some(review) = rp::written_by(records, "review", &ticket).into_iter().filter(|r| r.body["target"].as_str().and_then(|t| rp::lineage_of(records, t)).as_deref() == Some(l.as_str())).max_by_key(|r| r.created_at) else {
        return rp::stop(state, tx, root, &cur.stage, cur.round, &ticket, &format!("its code review ticket recorded no review of the design {design}"));
    };
    match rp::quality(state, tx, &root.id, std::slice::from_ref(&ticket))? {
        Quality::Pending(_) => return Ok(()),
        Quality::Clear { .. } => {}
        held => return hold(state, tx, root, cur, &held, made),
    }
    if review.body["verdict"] == "sound" {
        // R3.7d: after a decision to repair and rerun, the registered sweep again, never a pilot.
        if cur.detail["rerun"] == true {
            return confirm_again(state, tx, root, mandate, records, cur, made);
        }
        return start_pilot(state, tx, root, mandate, records, cur, 1, made);
    }
    let issues: Vec<String> = review.body["issues"].as_array().into_iter().flatten().map(|i| format!("{} ({})", rp::strings(&i["grounds"]).join(", "), i["severity"].as_str().unwrap_or_default())).collect();
    let after = json!({ "review": review.id, "issues": if issues.is_empty() { "none named".to_string() } else { issues.join("; ") }, "experiment": cur.detail["experiment"], "branch": cur.detail["branch"] });
    if (cur.round as u64) < CODE_REVIEWS {
        return start_implementation(state, tx, root, mandate, records, cur.round + 1, 1, &[], Some(&after), None, made);
    }
    stop_stage(
        state,
        tx,
        root,
        &cur.stage,
        cur.round,
        "bound",
        &format!("its code review asked for revision {CODE_REVIEWS} times, as many as its plan allows (the last, {}): your call. Resume it for one more round of implementation and review, or cancel its ticket to end R3's plan", review.id),
    )
}

/// The pilot card MROS asks of you (stage 4): every arm of the design, its pilot seeds (1 to 20
/// unless it registers others), at the commit its code review found sound. Within its mandate's runs.
#[allow(clippy::too_many_arguments)]
fn start_pilot(state: &Shared, tx: &Connection, root: &Ticket, mandate: &Mandate, records: &Records, reviewed: &Step, n: i64, made: &mut Made) -> Result<()> {
    let key = format!("stage|r3-pilot|1|{n}");
    if rp::has_key(tx, &root.id, &key)? {
        return Ok(());
    }
    let design = design_now(mandate, records)?;
    let exp_id = reviewed.detail["experiment"].as_str().unwrap_or_default();
    let commit = reviewed.detail["commit"].as_str().unwrap_or_default().to_string();
    let e = crate::store::Store::experiment_in(tx, exp_id)?.with_context(|| format!("its experiment {exp_id} is gone"))?;
    let arms: Vec<String> = design.body["arms"].as_array().into_iter().flatten().filter_map(|a| a["name"].as_str().map(String::from)).collect();
    let seeds = &design.body["seedPlan"]["pilot"];
    let (from, to) = (seeds["from"].as_u64().unwrap_or(1), seeds["to"].as_u64().unwrap_or(20));
    let asked = match crate::sweep::asked_of(&json!({ "arms": arms, "seeds": format!("{from}-{to}"), "phase": "pilot" })) {
        Ok(a) => a,
        Err(e) => return stop_stage(state, tx, root, "r3-pilot", 1, "asked", &format!("its pilot can't be asked: {e:#}")),
    };
    // Within its mandate's runs: a sweep counts as one, asked for, approved or used.
    let limit = super::Limits::of(mandate).max_runs;
    let sweeps = crate::sweep::cards(tx)?.iter().filter(|(s, status)| s["rootId"] == root.id.as_str() && matches!(status.as_str(), "pending" | "approved" | "consumed")).count() as u64;
    if super::db::runs_requested(tx, &root.id)? as u64 + sweeps >= limit {
        return stop_stage(state, tx, root, "r3-pilot", 1, "runs", &format!("its mandate's limit of {limit} runs was reached, so its pilot can't be asked"));
    }
    // Its code, checked now as it will be uploaded: a commit holding a credential is refused here.
    let ws = crate::agent_experiments::origin_of(state, &e)?.and_then(|o| o["workspace"].as_str().map(std::path::PathBuf::from)).context("its experiment has no workspace")?;
    if let Err(err) = crate::sweep::archive(&ws, &commit, None) {
        return stop_stage(state, tx, root, "r3-pilot", 1, "archive", &format!("its code can't be swept: {err:#}"));
    }
    let (title, detail, subject, estimate, worst, ceiling) = crate::sweep::card(&e, &root.id, None, &commit, &asked);
    let detail = format!("R3's pilot, which its research plan asks of you: every arm of the design {}, seeds {from} to {to}, at the commit its code review found sound. Its results are exploratory: they ground the design's revision, never a test. {detail}", design.id);
    let sha = crate::approvals::subject_sha(&subject);
    let approval = crate::store::Store::insert_approval_in(tx, crate::sweep::APPROVAL_KIND, &title, &detail, &subject, &sha, &estimate, worst, ceiling, "engine", pilot_ttl())?;
    let step = json!({ "plan": PLAN, "tickets": [], "card": approval.id, "experiment": exp_id, "commit": commit, "arms": arms, "seeds": { "from": from, "to": to }, "design": design.id });
    rp::append(state, tx, &root.id, &key, "stage", "r3-pilot", 1, step)?.context("its step was taken already")?;
    let ids = crate::store::EventIds { approval_id: Some(approval.id.clone()), ..rp::ids(root) };
    insert_event(tx, "research-stage-started", "mros", &ids, &json!({ "stage": "r3-pilot", "round": 1, "tickets": 0, "attempt": n, "card": approval.id }), None, None)?;
    // When it lapses unanswered, the plan takes its step.
    let e = super::new_effect(state, rp::EFFECT, root, None, json!({ "root": root.id, "approval": approval.id }), &format!("expiry|{}", approval.id), approval.expires_at + 1_000)?;
    super::queue_effect(tx, root, &e)?;
    notify(state, tx, root, &format!("asked|{}", approval.id), &format!("“{}”'s research plan asks your pilot card: {} arms × seeds {from} to {to} on Modal, ceiling ${ceiling:.2}, in the window.", root.title, arms.len()))?;
    made.approvals.push(approval);
    Ok(())
}

/// Each arm's figures from the pilot's values, per metric: its values counted, censored seeds
/// apart, their mean and standard deviation (rows changed outside MROS never counted).
fn pilot_figures(rows: &[(crate::sweep::Row, bool)], arms: &[String]) -> (Value, String) {
    let mut metrics: Vec<String> = rows.iter().filter(|(r, ok)| *ok && !r.censored).map(|(r, _)| r.metric.clone()).collect();
    metrics.sort();
    metrics.dedup();
    let (mut out, mut text) = (serde_json::Map::new(), vec![]);
    for m in &metrics {
        let mut per = vec![];
        let mut words = vec![];
        for a in arms {
            let v: Vec<f64> = rows.iter().filter(|(r, ok)| *ok && !r.censored && &r.arm == a && &r.metric == m).filter_map(|(r, _)| r.value).collect();
            let censored = rows.iter().filter(|(r, ok)| *ok && r.censored && &r.arm == a).map(|(r, _)| r.seed).collect::<BTreeSet<_>>().len();
            let n = v.len() as f64;
            let mean = if v.is_empty() { None } else { Some(v.iter().sum::<f64>() / n) };
            let sd = mean.filter(|_| v.len() > 1).map(|mu| (v.iter().map(|x| (x - mu).powi(2)).sum::<f64>() / (n - 1.0)).sqrt());
            per.push(json!({ "arm": a, "n": v.len(), "censored": censored, "mean": mean, "sd": sd }));
            words.push(match (mean, sd) {
                (Some(mu), Some(s)) => format!("{a} mean {mu:.4} (sd {s:.4}, n {}, {censored} censored)", v.len()),
                (Some(mu), None) => format!("{a} mean {mu:.4} (n {}, {censored} censored)", v.len()),
                _ => format!("{a} no values ({censored} censored)"),
            });
        }
        let ranked: Vec<&Value> = per.iter().filter(|x| x["mean"].is_number()).collect();
        let low = ranked.iter().min_by(|a, b| a["mean"].as_f64().partial_cmp(&b["mean"].as_f64()).unwrap_or(std::cmp::Ordering::Equal)).and_then(|x| x["arm"].as_str());
        let high = ranked.iter().max_by(|a, b| a["mean"].as_f64().partial_cmp(&b["mean"].as_f64()).unwrap_or(std::cmp::Ordering::Equal)).and_then(|x| x["arm"].as_str());
        text.push(format!("{m}: {}; lowest mean {}, highest {}", words.join("; "), low.unwrap_or("none"), high.unwrap_or("none")));
        out.insert(m.clone(), json!({ "arms": per, "lowestMean": low, "highestMean": high }));
    }
    (Value::Object(out), text.join(". "))
}

#[allow(clippy::too_many_arguments)]
fn pilot_step(state: &Shared, tx: &Connection, root: &Ticket, mandate: &Mandate, cur: &Step, records: &Records, made: &mut Made) -> Result<()> {
    let card_id = cur.detail["card"].as_str().unwrap_or_default();
    let card = crate::store::Store::approval_in(tx, card_id)?.with_context(|| format!("its pilot card {card_id} is gone"))?;
    match card.status.as_str() {
        "pending" if card.expires_at > now_ms() => return Ok(()),
        "pending" | "expired" => return stop_stage(state, tx, root, "r3-pilot", 1, &format!("lapsed|{card_id}"), "its pilot card lapsed unanswered: resume the plan to ask it again"),
        "denied" => return stop_stage(state, tx, root, "r3-pilot", 1, &format!("denied|{card_id}"), "you denied its pilot card: resume the plan to ask another, or cancel R3's plan's next ticket to end it"),
        _ => {}
    }
    let run_id: Option<String> = tx.query_row("SELECT id FROM runs WHERE json_extract(manifest, '$.sweep.approvalId') = ?1", [card_id], |r| r.get(0)).optional()?;
    let Some(run_id) = run_id else {
        // Approved, and its sweep couldn't start: MROS recorded why.
        let why: Option<String> = tx.query_row("SELECT payload FROM events WHERE kind = 'sweep-not-started' AND approval_id = ?1 ORDER BY at DESC LIMIT 1", [card_id], |r| r.get(0)).optional()?;
        return match why {
            Some(w) => stop_stage(state, tx, root, "r3-pilot", 1, &format!("start|{card_id}"), &format!("its pilot couldn't start: {}. Resume the plan to ask another card", serde_json::from_str::<Value>(&w).ok().and_then(|v| v["why"].as_str().map(String::from)).unwrap_or(w))),
            None => Ok(()),
        };
    };
    let run: crate::store::Run = tx.query_row("SELECT * FROM runs WHERE id = ?1", [&run_id], crate::store::run_from_row)?;
    if !matches!(run.status.as_str(), "done" | "failed" | "cancelled") {
        return Ok(());
    }
    let rows = crate::sweep::of_run_in(state, tx, &run_id)?;
    let arms = rp::strings(&cur.detail["arms"]);
    let (figures, text) = pilot_figures(&rows, &arms);
    if figures.as_object().is_none_or(|f| f.is_empty()) {
        return stop_stage(state, tx, root, "r3-pilot", 1, &format!("empty|{run_id}"), &format!("its pilot sweep {run_id} recorded no value ({}): resume the plan to ask another pilot card", run.failure.as_deref().unwrap_or(&run.status)));
    }
    let took = run.finished_at.zip(run.started_at.into()).map(|(f, s)| (f - s) / 1000);
    let mut pilot = json!({ "run": run_id, "status": run.status, "figures": figures, "text": text, "seconds": took, "seeds": cur.detail["seeds"], "arms": arms, "commit": cur.detail["commit"], "experiment": cur.detail["experiment"], "design": cur.detail["design"], "phase": "pilot", "exploratory": true });
    // R3.7c: its figures, a record of MROS's own (once a run), which measurements may cite exactly.
    let record = match records.iter().find(|r| r.kind == "pilot" && r.author == "mros" && r.body["run"] == run_id.as_str()) {
        Some(r) => r.id.clone(),
        None => crate::research::write_mros(state, tx, &root.id, None, "pilot", pilot.clone())?.id,
    };
    pilot["record"] = json!(record);
    start_design_revision(state, tx, root, mandate, records, 1, 1, &pilot, None, None, made)
}

/// Stage 5's ticket, for the Experimental Engineer's role, grounded in the pilot's figures
/// (R3.7c checks what it owes).
#[allow(clippy::too_many_arguments)]
fn start_design_revision(state: &Shared, tx: &Connection, root: &Ticket, mandate: &Mandate, records: &Records, round: i64, n: i64, pilot: &Value, review: Option<&Value>, held: Option<&Value>, made: &mut Made) -> Result<()> {
    let key = format!("stage|r3-design-revision|{round}|{n}");
    if rp::has_key(tx, &root.id, &key)? {
        return Ok(());
    }
    let member = role_member(mandate, "engineer").context("R3's roles name no engineer")?;
    let design = design_now(mandate, records)?;
    let seeds = format!("{} to {}", pilot["seeds"]["from"], pilot["seeds"]["to"]);
    let values = [
        ("member", rp::member_name(&member)),
        ("round", round.to_string()),
        ("design", rp::token("design", &design.id)),
        ("design_id", design.id.clone()),
        ("pilot", format!("MROS's pilot record {} (run {}, {}, {} s): {}", pilot["record"].as_str().unwrap_or_default(), pilot["run"].as_str().unwrap_or_default(), pilot["status"].as_str().unwrap_or_default(), pilot["seconds"], pilot["text"].as_str().unwrap_or_default())),
        ("pilot_seeds", seeds),
        ("review", review.map(|r| format!("\n\nThe design review {} asked for a revision: {}.", rp::token("review", r["review"].as_str().unwrap_or_default()), r["issues"].as_str().unwrap_or("its issues"))).unwrap_or_default()),
    ];
    let body = rp::render(&template(mandate, "r3-design-revision")?, &values);
    let t = rp::make_ticket(state, tx, root, mandate, &member, &format!("{}{}", rounded("Pilot-grounded design revision", round), again(n)), &format!("{}{body}{}", header(mandate), held_note(held)), "r3-design-revision", None)?;
    let detail = json!({ "plan": PLAN, "tickets": [t.id], "design": design.id, "pilot": pilot, "review": review });
    rp::append(state, tx, &root.id, &key, "stage", "r3-design-revision", round, detail)?.context("its step was taken already")?;
    insert_event(tx, "research-stage-started", "mros", &rp::ids(root), &json!({ "stage": "r3-design-revision", "round": round, "tickets": 1, "attempt": n }), None, None)?;
    made.tickets.push(t.id);
    Ok(())
}

// ---------- stages 5 to 8: the design's revision and review, your approval, the experiment (R3.7c)

/// The design's soundness, as MROS's claim judge found it.
enum Soundness {
    /// Its verdict still to come: the stage waits, and the judge steps the plan when it lands.
    Pending,
    Unavailable,
    /// Its verdict and reason; none when no judge is pinned.
    Verdict(Option<String>, String),
}

fn soundness(state: &Shared, tx: &Connection, root: &str, design: &str) -> Result<Soundness> {
    let waiting: i64 = tx.query_row("SELECT COUNT(*) FROM judge_jobs WHERE record_id = ?1 AND aspect = 'soundness' AND state IN ('pending', 'running')", [design], |r| r.get(0))?;
    if waiting > 0 {
        return Ok(Soundness::Pending);
    }
    let judged = crate::judge::of_root(state, tx, root)?.into_iter().filter(|(j, ok)| *ok && j.record_id == design && j.aspect == "soundness").map(|(j, _)| j).max_by_key(|j| j.at);
    Ok(match judged {
        Some(j) if j.outcome == "judged" => Soundness::Verdict(j.verdict["verdict"].as_str().map(String::from), j.verdict["reason"].as_str().unwrap_or_default().to_string()),
        Some(_) => Soundness::Unavailable,
        None => Soundness::Verdict(None, String::new()),
    })
}

/// The pilot seeds of the objective's pilots that ran (their cards approved or used).
fn pilots_ran(tx: &Connection, root: &str) -> Result<Vec<(u64, u64)>> {
    Ok(crate::sweep::cards(tx)?
        .into_iter()
        .filter(|(s, status)| s["rootId"] == root && s["phase"] == "pilot" && matches!(status.as_str(), "approved" | "consumed"))
        .filter_map(|(s, _)| Some((s["seeds"]["from"].as_u64()?, s["seeds"]["to"].as_u64()?)))
        .collect())
}

/// Where a revised design departs from the pilot that ran (`docs/R3-STAGES.md` § Changes since
/// pre-registration): an arm without pilot values, a test's metric the pilot didn't record, its
/// pilot seeds not the pilot's, confirmatory seeds overlapping a pilot, or a K* that isn't the
/// pilot's best interior arm in its test's direction.
fn against_pilot(design: &Value, pilot: &Value, pilots: &[(u64, u64)]) -> Vec<String> {
    let figures = &pilot["figures"];
    let n_of = |metric: &str, arm: &str| -> u64 { figures[metric]["arms"].as_array().and_then(|a| a.iter().find(|x| x["arm"] == arm)).and_then(|x| x["n"].as_u64()).unwrap_or(0) };
    let mean_of = |metric: &str, arm: &str| -> Option<f64> { figures[metric]["arms"].as_array().and_then(|a| a.iter().find(|x| x["arm"] == arm)).and_then(|x| x["mean"].as_f64()) };
    let metrics: Vec<String> = figures.as_object().map(|o| o.keys().cloned().collect()).unwrap_or_default();
    let mut why = vec![];
    for a in design["arms"].as_array().into_iter().flatten() {
        let name = a["name"].as_str().unwrap_or_default();
        if !metrics.iter().any(|m| n_of(m, name) > 0) {
            why.push(format!("its arm {name} has no pilot values (the code was reviewed for the arms the pilot ran)"));
        }
    }
    for t in design["registeredTests"].as_array().into_iter().flatten() {
        let (name, metric) = (t["name"].as_str().unwrap_or_default(), t["metric"].as_str().unwrap_or_default());
        if !figures[metric].is_object() {
            why.push(format!("test {name}'s metric {metric} wasn't recorded by the pilot"));
            continue;
        }
        if t["test"] == "iut-interior-optimum" {
            let (o, s, l) = (t["arms"]["optimum"].as_str().unwrap_or_default(), t["arms"]["smallest"].as_str().unwrap_or_default(), t["arms"]["largest"].as_str().unwrap_or_default());
            let lower = t["lowerIsBetter"].as_bool().unwrap_or(true);
            let interior: Vec<String> = match t["interior"].as_array() {
                Some(list) => list.iter().filter_map(Value::as_str).map(String::from).collect(),
                None => design["arms"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter(|a| !matches!(a["role"].as_str(), Some("negative-control" | "baseline" | "control")))
                    .filter_map(|a| a["name"].as_str())
                    .filter(|a| *a != s && *a != l)
                    .map(String::from)
                    .collect(),
            };
            let scored: Vec<(String, f64)> = interior.iter().filter_map(|a| mean_of(metric, a).map(|m| (a.clone(), m))).collect();
            let best = scored.iter().min_by(|a, b| if lower { a.1.partial_cmp(&b.1) } else { b.1.partial_cmp(&a.1) }.unwrap_or(std::cmp::Ordering::Equal));
            match best {
                Some((b, m)) if b != o => why.push(format!("test {name}'s K* is {o}, but the pilot's best interior arm by {metric} ({}) is {b}, mean {m:.4}", if lower { "lowest" } else { "highest" })),
                None => why.push(format!("test {name}'s interior arms have no pilot values of {metric}")),
                _ => {}
            }
        }
    }
    let plan = &design["seedPlan"];
    if plan["pilot"]["from"] != pilot["seeds"]["from"] || plan["pilot"]["to"] != pilot["seeds"]["to"] {
        why.push(format!("its seed plan's pilot seeds aren't the pilot's, {} to {}", pilot["seeds"]["from"], pilot["seeds"]["to"]));
    }
    if let (Some(a), Some(b)) = (plan["confirmatory"]["from"].as_u64(), plan["confirmatory"]["to"].as_u64()) {
        if crate::sweep::overlap(pilots, &[(a, b)]) {
            why.push(format!("its confirmatory seeds, {a} to {b}, overlap a pilot that ran"));
        }
    }
    why
}

#[allow(clippy::too_many_arguments)]
fn design_revision_step(state: &Shared, tx: &Connection, root: &Ticket, mandate: &Mandate, cur: &Step, records: &Records, made: &mut Made) -> Result<()> {
    let ticket = single(cur);
    match rp::outcome(state, tx, &ticket)? {
        Outcome::Wait => return Ok(()),
        Outcome::Cancelled => return cancelled(state, tx, root, cur, &ticket),
        Outcome::Failed(why) => return rp::stop(state, tx, root, &cur.stage, cur.round, &ticket, &why),
        Outcome::Done => {}
    }
    let l = rp::lineage_of(records, cur.detail["design"].as_str().unwrap_or_default()).unwrap_or_default();
    let Some(d) = records.iter().filter(|r| r.lineage == l && r.ticket_id.as_deref() == Some(ticket.as_str())).max_by_key(|r| r.version) else {
        return rp::stop(state, tx, root, &cur.stage, cur.round, &ticket, &format!("its design revision recorded no new version of the design {}", cur.detail["design"].as_str().unwrap_or_default()));
    };
    if d.body["registeredTests"].as_array().is_none_or(|t| t.is_empty()) {
        return rp::stop(state, tx, root, &cur.stage, cur.round, &ticket, &format!("its design's new version {} registers no tests", d.id));
    }
    let why = against_pilot(&d.body, &cur.detail["pilot"], &pilots_ran(tx, &root.id)?);
    if !why.is_empty() {
        return rp::stop(state, tx, root, &cur.stage, cur.round, &ticket, &format!("its design's new version {} departs from the pilot that ran: {}", d.id, why.join("; ")));
    }
    match rp::quality(state, tx, &root.id, std::slice::from_ref(&ticket))? {
        Quality::Pending(_) => return Ok(()),
        Quality::Clear { .. } => {}
        held => return hold(state, tx, root, cur, &held, made),
    }
    start_design_review(state, tx, root, mandate, cur.round, 1, &d.id, &cur.detail["pilot"], None, made)
}

/// Stage 6's ticket, for the Research Critic's role: a review of the revised design.
#[allow(clippy::too_many_arguments)]
fn start_design_review(state: &Shared, tx: &Connection, root: &Ticket, mandate: &Mandate, round: i64, n: i64, design: &str, pilot: &Value, held: Option<&Value>, made: &mut Made) -> Result<()> {
    let key = format!("stage|r3-design-review|{round}|{n}");
    if rp::has_key(tx, &root.id, &key)? {
        return Ok(());
    }
    let member = role_member(mandate, "critic").context("R3's roles name no critic")?;
    let values = [("member", rp::member_name(&member)), ("round", round.to_string()), ("design", rp::token("design", design)), ("design_id", design.to_string())];
    let body = rp::render(&template(mandate, "r3-design-review")?, &values);
    let t = rp::make_ticket(state, tx, root, mandate, &member, &format!("{}{}", rounded("Pilot-grounded design review", round), again(n)), &format!("{}{body}{}", header(mandate), held_note(held)), "r3-design-review", None)?;
    let detail = json!({ "plan": PLAN, "tickets": [t.id], "design": design, "pilot": pilot });
    rp::append(state, tx, &root.id, &key, "stage", "r3-design-review", round, detail)?.context("its step was taken already")?;
    insert_event(tx, "research-stage-started", "mros", &rp::ids(root), &json!({ "stage": "r3-design-review", "round": round, "tickets": 1, "attempt": n }), None, None)?;
    made.tickets.push(t.id);
    Ok(())
}

/// The design review the stage's ticket wrote, of the design it was given.
fn review_of<'a>(records: &'a Records, ticket: &str, design: &str) -> Option<&'a crate::research::Record> {
    let l = rp::lineage_of(records, design).unwrap_or_default();
    rp::written_by(records, "review", ticket).into_iter().filter(|r| r.body["target"].as_str().and_then(|t| rp::lineage_of(records, t)).as_deref() == Some(l.as_str())).max_by_key(|r| r.created_at)
}

fn issues_of(review: &crate::research::Record) -> String {
    let issues: Vec<String> = review.body["issues"].as_array().into_iter().flatten().map(|i| format!("{} ({})", rp::strings(&i["grounds"]).join(", "), i["severity"].as_str().unwrap_or_default())).collect();
    if issues.is_empty() { "none named".into() } else { issues.join("; ") }
}

#[allow(clippy::too_many_arguments)]
fn design_review_step(state: &Shared, tx: &Connection, root: &Ticket, mandate: &Mandate, cur: &Step, records: &Records, made: &mut Made) -> Result<()> {
    let ticket = single(cur);
    match rp::outcome(state, tx, &ticket)? {
        Outcome::Wait => return Ok(()),
        Outcome::Cancelled => return cancelled(state, tx, root, cur, &ticket),
        Outcome::Failed(why) => return rp::stop(state, tx, root, &cur.stage, cur.round, &ticket, &why),
        Outcome::Done => {}
    }
    let design = cur.detail["design"].as_str().unwrap_or_default().to_string();
    let Some(review) = review_of(records, &ticket, &design) else {
        return rp::stop(state, tx, root, &cur.stage, cur.round, &ticket, &format!("its design review ticket recorded no review of the design {design}"));
    };
    match rp::quality(state, tx, &root.id, std::slice::from_ref(&ticket))? {
        Quality::Pending(_) => return Ok(()),
        Quality::Clear { .. } => {}
        held => return hold(state, tx, root, cur, &held, made),
    }
    let (verdict, reason) = match soundness(state, tx, &root.id, &design)? {
        Soundness::Pending => return Ok(()),
        Soundness::Unavailable => return stop_stage(state, tx, root, &cur.stage, cur.round, "judge-unavailable", &format!("MROS's claim judge couldn't judge the design {design}'s soundness: your call. Resume it for one more design round, or cancel R3's plan's next ticket to end it")),
        Soundness::Verdict(v, r) => (v, r),
    };
    if review.body["verdict"] == "sound" {
        if verdict.as_deref() == Some("unsound") {
            return stop_stage(state, tx, root, &cur.stage, cur.round, "judge", &format!("the review {} found the design {design} sound, and MROS's claim judge unsound ({reason}): your call. Resume it for one more design round, told the judge's reasons", review.id));
        }
        // A card of its own: after a denied card and another round, the first card's step is
        // taken already (R3.9's gate found this: no card was asked again).
        let n = rp::steps(state, tx, &root.id)?.iter().filter(|s| s.kind == "stage" && s.stage == "r3-design-approval").count() as i64 + 1;
        return start_design_approval(state, tx, root, mandate, records, n, made);
    }
    let after = json!({ "review": review.id, "issues": issues_of(review) });
    if (cur.round as u64) < DESIGN_ROUNDS {
        return start_design_revision(state, tx, root, mandate, records, cur.round + 1, 1, &cur.detail["pilot"], Some(&after), None, made);
    }
    stop_stage(state, tx, root, &cur.stage, cur.round, "bound", &format!("its design was never found sound in {DESIGN_ROUNDS} rounds (the last review, {}): your call. Resume it for one more design round, or cancel R3's plan's next ticket to end it", review.id))
}

/// What your design approval card shows and binds (stage 7), computed from MROS's records: or why
/// it can't be asked. Computed again when you approve it, so a card made stale registers nothing.
fn design_card(state: &Shared, tx: &Connection, root: &Ticket, mandate: &Mandate, records: &Records) -> Result<std::result::Result<(String, String, Value), String>> {
    let log = rp::steps(state, tx, &root.id)?;
    let r3 = r3_steps(&log);
    let design = design_now(mandate, records)?;
    let newest_of = |id: &str| rp::lineage_of(records, id).and_then(|l| rp::newest(records, &l));
    let mut tested: Vec<String> = design.body["hypothesis"].as_str().map(String::from).into_iter().collect();
    tested.extend(design.body["registeredTests"].as_array().into_iter().flatten().filter_map(|t| t["hypothesis"].as_str().map(String::from)));
    let mut hypotheses = vec![];
    for h in &tested {
        if let Some(n) = newest_of(h) {
            if !hypotheses.iter().any(|x: &Value| x["id"] == n.id.as_str()) {
                hypotheses.push(json!({ "id": n.id, "version": n.version, "lineage": n.lineage }));
            }
        }
    }
    let mut why = crate::results::mismatches(&design.body, &|id: &str| newest_of(id).map(|h| h.body.clone()));
    // A sound review by its design review stage (never a code review), and the judge not finding it unsound.
    let reviewers = super::research_plan::design_reviewers(state, tx, &root.id)?.unwrap_or_default();
    let review = records.iter().filter(|r| r.kind == "review" && r.body["target"] == design.id.as_str() && r.ticket_id.as_deref().is_some_and(|t| reviewers.contains(t))).max_by_key(|r| r.created_at);
    match review {
        Some(r) if r.body["verdict"] == "sound" => {}
        _ => why.push(format!("the design {} has no sound review by its design review", design.id)),
    }
    let verdict = match soundness(state, tx, &root.id, &design.id)? {
        Soundness::Verdict(v, _) => v,
        _ => Some("not yet judged".into()),
    };
    if matches!(verdict.as_deref(), Some("unsound" | "not yet judged")) {
        why.push(format!("MROS's claim judge finds the design {}: {}", design.id, verdict.as_deref().unwrap_or_default()));
    }
    let (from, to) = (design.body["seedPlan"]["confirmatory"]["from"].as_u64(), design.body["seedPlan"]["confirmatory"]["to"].as_u64());
    let pilots = pilots_ran(tx, &root.id)?;
    if let (Some(a), Some(b)) = (from, to) {
        if crate::sweep::overlap(&pilots, &[(a, b)]) {
            why.push(format!("its confirmatory seeds, {a} to {b}, overlap a pilot that ran"));
        }
    } else {
        why.push("its seed plan names no confirmatory seeds".into());
    }
    // The confirmatory sweep, exactly: at the commit its code review last found sound.
    let reviewed = r3.iter().rev().find(|s| s.kind == "stage" && s.stage == "r3-pilot").copied().or_else(|| r3.iter().rev().find(|s| s.kind == "stage" && s.stage == "r3-code-review").copied());
    let (exp_id, commit) = match reviewed {
        Some(s) => (s.detail["experiment"].as_str().unwrap_or_default().to_string(), s.detail["commit"].as_str().unwrap_or_default().to_string()),
        None => (String::new(), String::new()),
    };
    if !why.is_empty() {
        return Ok(Err(why.join("; ")));
    }
    let Some(e) = crate::store::Store::experiment_in(tx, &exp_id)? else { return Ok(Err(format!("its experiment {exp_id} is gone"))) };
    let arms: Vec<String> = design.body["arms"].as_array().into_iter().flatten().filter_map(|a| a["name"].as_str().map(String::from)).collect();
    let asked = match crate::sweep::asked_of(&json!({ "arms": arms, "seeds": format!("{}-{}", from.unwrap_or(0), to.unwrap_or(0)), "phase": "confirmatory" })) {
        Ok(a) => a,
        Err(err) => return Ok(Err(format!("its confirmatory sweep can't be asked: {err:#}"))),
    };
    let limit = super::Limits::of(mandate).max_runs;
    let sweeps = crate::sweep::cards(tx)?.iter().filter(|(s, status)| s["rootId"] == root.id.as_str() && matches!(status.as_str(), "pending" | "approved" | "consumed")).count() as u64;
    if super::db::runs_requested(tx, &root.id)? as u64 + sweeps >= limit {
        return Ok(Err(format!("its mandate's limit of {limit} runs was reached, so its confirmatory sweep can't be asked")));
    }
    let (stitle, sdetail, ssubject, sestimate, sworst, sceiling) = crate::sweep::card(&e, &root.id, None, &commit, &asked);
    let subject = json!({
        "objective": root.id, "design": design.id, "designSha256": crate::approvals::subject_sha(&design.body), "hypotheses": hypotheses,
        "review": review.map(|r| r.id.clone()), "soundness": verdict, "pilots": pilots.iter().map(|(a, b)| json!({ "from": a, "to": b })).collect::<Vec<_>>(),
        "sweep": { "title": stitle, "detail": sdetail, "subject": ssubject, "estimate": sestimate, "worstUsd": sworst, "ceilingUsd": sceiling },
    });
    let title = format!("Approve R3's design {} and its confirmatory sweep", design.id);
    let detail = format!(
        "Approving registers the design {} (its digest {}), so the hypothesis versions it tests ({}) read pre-registered, and asks your confirmatory sweep's card: {} arms × seeds {} to {} at commit {}, its ceiling ${sceiling:.2}, which you approve apart. Its review {} found it sound; MROS's claim judge: {}. MROS's checks: its registered tests match its hypotheses' predictions, and its confirmatory seeds overlap no pilot that ran. Nothing runs, and nothing is registered, before you approve it.",
        design.id,
        &crate::approvals::subject_sha(&design.body)[..12],
        hypotheses.iter().filter_map(|h| h["id"].as_str()).collect::<Vec<_>>().join(", "),
        asked.arms.len(),
        from.unwrap_or(0),
        to.unwrap_or(0),
        &commit[..12.min(commit.len())],
        review.map(|r| r.id.as_str()).unwrap_or_default(),
        verdict.as_deref().unwrap_or("none pinned"),
    );
    Ok(Ok((title, detail, subject)))
}

/// Stage 7: your design approval card, asked.
fn start_design_approval(state: &Shared, tx: &Connection, root: &Ticket, mandate: &Mandate, records: &Records, n: i64, made: &mut Made) -> Result<()> {
    let key = format!("stage|r3-design-approval|1|{n}");
    if rp::has_key(tx, &root.id, &key)? {
        return Ok(());
    }
    let (title, detail, subject) = match design_card(state, tx, root, mandate, records)? {
        Ok(c) => c,
        Err(why) => return stop_stage(state, tx, root, "r3-design-approval", 1, &format!("card|{n}"), &format!("your design approval card can't be asked: {why}")),
    };
    let sha = crate::approvals::subject_sha(&subject);
    let approval = crate::store::Store::insert_approval_in(tx, DESIGN_CARD_KIND, &title, &detail, &subject, &sha, &json!({ "spendsMoney": false }), 0.0, 0.0, "engine", crate::approvals::PENDING_TTL_MS)?;
    rp::append(state, tx, &root.id, &key, "stage", "r3-design-approval", 1, json!({ "plan": PLAN, "tickets": [], "card": approval.id, "design": subject["design"] }))?.context("its step was taken already")?;
    let ids = crate::store::EventIds { approval_id: Some(approval.id.clone()), ..rp::ids(root) };
    insert_event(tx, "research-stage-started", "mros", &ids, &json!({ "stage": "r3-design-approval", "round": 1, "tickets": 0, "attempt": n, "card": approval.id }), None, None)?;
    let e = super::new_effect(state, rp::EFFECT, root, None, json!({ "root": root.id, "approval": approval.id }), &format!("expiry|{}", approval.id), approval.expires_at + 1_000)?;
    super::queue_effect(tx, root, &e)?;
    notify(state, tx, root, &format!("asked|{}", approval.id), &format!("“{}”'s research plan asks you to approve its design, in the window.", root.title))?;
    made.approvals.push(approval);
    Ok(())
}

/// Your approval of R3's design, applied once (from `approval_decided`): its subject computed
/// again, the card used, then in one transaction the design registered, the confirmatory sweep's
/// card asked from the exact plan you approved, and stage 8's step.
pub(crate) fn design_approved(state: &Shared, approval: &crate::store::Approval) -> Result<Value> {
    let root_id = approval.subject["objective"].as_str().context("the card names no objective")?.to_string();
    let fresh = state.store.read(|c| {
        let root = super::verified_ticket(state, c, &root_id)?;
        let mandate = super::verified_mandate(state, c, &root.mandate_id)?;
        let records = crate::research::trusted(state, c, &root.id)?;
        design_card(state, c, &root, &mandate, &records)
    })?;
    let subject = match fresh {
        Ok((_, _, s)) => s,
        Err(why) => bail!("your design approval can't be applied now: {why}. Nothing was registered: resume the plan to ask again"),
    };
    if crate::approvals::subject_sha(&subject) != approval.subject_sha256 {
        bail!("since this card was made, what it registers changed (the design, its hypotheses, its review, its judge's verdict or the pilots), so nothing was registered. Resume the plan to ask again");
    }
    let approval = crate::approvals::consume(state, &approval.id, DESIGN_CARD_KIND, &approval.subject_sha256)?;
    let made = state.store.write(|tx| {
        let root = super::verified_ticket(state, tx, &root_id)?;
        let log = rp::steps(state, tx, &root.id)?;
        let cur = r3_steps(&log).into_iter().rev().find(|s| s.kind == "stage").cloned().context("R3's plan has no stage")?;
        if cur.stage != "r3-design-approval" || cur.detail["card"] != approval.id.as_str() {
            bail!("R3's plan isn't waiting for this card");
        }
        let design = subject["design"].as_str().unwrap_or_default();
        let registration = crate::results::register(state, tx, &root.id, design, &approval.id)?;
        let s = &subject["sweep"];
        let sweep = crate::store::Store::insert_approval_in(tx, crate::sweep::APPROVAL_KIND, s["title"].as_str().unwrap_or_default(), s["detail"].as_str().unwrap_or_default(), &s["subject"], &crate::approvals::subject_sha(&s["subject"]), &s["estimate"], s["worstUsd"].as_f64().unwrap_or(0.0), s["ceilingUsd"].as_f64().unwrap_or(0.0), "engine", crate::approvals::PENDING_TTL_MS)?;
        rp::append(state, tx, &root.id, "stage|r3-experiment|1|1", "stage", "r3-experiment", 1, json!({ "plan": PLAN, "tickets": [], "card": sweep.id, "design": design, "registration": registration.id, "approval": approval.id, "sweep": s }))?.context("its step was taken already")?;
        let ids = crate::store::EventIds { approval_id: Some(sweep.id.clone()), ..rp::ids(&root) };
        insert_event(tx, "research-stage-started", "mros", &ids, &json!({ "stage": "r3-experiment", "round": 1, "tickets": 0, "attempt": 1, "card": sweep.id, "registration": registration.id }), None, None)?;
        let e = super::new_effect(state, rp::EFFECT, &root, None, json!({ "root": root.id, "approval": sweep.id }), &format!("expiry|{}", sweep.id), sweep.expires_at + 1_000)?;
        super::queue_effect(tx, &root, &e)?;
        notify(state, tx, &root, &format!("asked|{}", sweep.id), &format!("“{}”'s design is registered; its research plan asks your confirmatory sweep's card, in the window.", root.title))?;
        let mut made = Made::default();
        made.approvals.push(sweep);
        Ok((made, registration.id))
    })?;
    let registration = made.1.clone();
    rp::announce(state, made.0);
    Ok(json!({ "registered": registration, "design": subject["design"] }))
}

#[allow(clippy::too_many_arguments)]
fn design_approval_step(state: &Shared, tx: &Connection, root: &Ticket, cur: &Step) -> Result<()> {
    let card_id = cur.detail["card"].as_str().unwrap_or_default();
    let card = crate::store::Store::approval_in(tx, card_id)?.with_context(|| format!("its design card {card_id} is gone"))?;
    match card.status.as_str() {
        "pending" if card.expires_at > now_ms() => Ok(()),
        "pending" | "expired" => stop_stage(state, tx, root, "r3-design-approval", 1, &format!("lapsed|{card_id}"), "your design approval card lapsed unanswered: resume the plan to ask it again"),
        "denied" => stop_stage(state, tx, root, "r3-design-approval", 1, &format!("denied|{card_id}"), "you denied its design approval: resume the plan for another design round, or cancel R3's plan's next ticket to end it"),
        // Approved, and not applied (its stage 8 never started): why was said when you approved it.
        _ => stop_stage(state, tx, root, "r3-design-approval", 1, &format!("unapplied|{card_id}"), "your design approval couldn't be applied, so nothing was registered: resume the plan to ask again"),
    }
}

/// Stage 8: the confirmatory sweep's card, then its run; when it ends, stage 9.
fn experiment_step(state: &Shared, tx: &Connection, root: &Ticket, mandate: &Mandate, cur: &Step, made: &mut Made) -> Result<()> {
    let card_id = cur.detail["card"].as_str().unwrap_or_default();
    let card = crate::store::Store::approval_in(tx, card_id)?.with_context(|| format!("its sweep card {card_id} is gone"))?;
    match card.status.as_str() {
        "pending" if card.expires_at > now_ms() => return Ok(()),
        "pending" | "expired" => return stop_stage(state, tx, root, "r3-experiment", cur.round, &format!("lapsed|{card_id}"), "its confirmatory sweep's card lapsed unanswered: resume the plan to ask it again"),
        "denied" => return stop_stage(state, tx, root, "r3-experiment", cur.round, &format!("denied|{card_id}"), "you denied its confirmatory sweep: resume the plan to ask it again, or cancel R3's plan's next ticket to end it"),
        _ => {}
    }
    let run: Option<String> = tx.query_row("SELECT id FROM runs WHERE json_extract(manifest, '$.sweep.approvalId') = ?1", [card_id], |r| r.get(0)).optional()?;
    let Some(run_id) = run else {
        let why: Option<String> = tx.query_row("SELECT payload FROM events WHERE kind = 'sweep-not-started' AND approval_id = ?1 ORDER BY at DESC LIMIT 1", [card_id], |r| r.get(0)).optional()?;
        if let Some(w) = why {
            return stop_stage(state, tx, root, "r3-experiment", cur.round, &format!("start|{card_id}"), &format!("its confirmatory sweep couldn't start: {}. Resume the plan to ask again", serde_json::from_str::<Value>(&w).ok().and_then(|v| v["why"].as_str().map(String::from)).unwrap_or(w)));
        }
        return Ok(());
    };
    let status: String = tx.query_row("SELECT status FROM runs WHERE id = ?1", [&run_id], |r| r.get(0))?;
    if !matches!(status.as_str(), "done" | "failed" | "cancelled") {
        return Ok(());
    }
    start_results(state, tx, root, mandate, cur, &run_id, made)
}

/// Stage 5 after a design review asked for revision, or (your call) one more round.
#[allow(clippy::too_many_arguments)]
fn revise_again(state: &Shared, tx: &Connection, root: &Ticket, mandate: &Mandate, records: &Records, cur: &Step, why: &str, made: &mut Made) -> Result<Value> {
    let after = json!({ "review": review_of(records, &single(cur), cur.detail["design"].as_str().unwrap_or_default()).map(|r| r.id.clone()), "issues": why });
    start_design_revision(state, tx, root, mandate, records, cur.round + 1, 1, &cur.detail["pilot"], Some(&after), None, made)?;
    Ok(json!({ "resumed": "r3-design-revision", "round": cur.round + 1, "attempt": 1, "yourCall": true }))
}

// ---------- stages 9 to 12: MROS's result, the analysis, the decision, the write-up (R3.7d)

/// What MROS's result found, in words: each hypothesis's status by lineage, and each test's.
fn statuses_text(result: &Value) -> String {
    let mut parts = vec![];
    for (l, h) in result["hypotheses"].as_object().into_iter().flatten() {
        parts.push(format!("the hypothesis {l}: {}", h["status"].as_str().unwrap_or("?")));
    }
    for t in result["tests"].as_array().into_iter().flatten() {
        let nums: Vec<String> = t.as_object().into_iter().flatten().filter(|(k, v)| v.is_number() && !matches!(k.as_str(), "alpha")).map(|(k, v)| format!("{k} {v}")).collect();
        parts.push(format!("test {} ({}): {}{}", t["name"].as_str().unwrap_or("?"), t["test"].as_str().or(t["kind"].as_str()).unwrap_or("?"), t["status"].as_str().unwrap_or("?"), if nums.is_empty() { String::new() } else { format!(", {}", nums.join(", ")) }));
    }
    parts.join("; ")
}

/// Stage 9: MROS's result for the confirmatory sweep that ran, written once, whatever it did; then
/// the analysis.
fn start_results(state: &Shared, tx: &Connection, root: &Ticket, mandate: &Mandate, cur: &Step, run_id: &str, made: &mut Made) -> Result<()> {
    let key = format!("stage|r3-results|{}|1", cur.round);
    if rp::has_key(tx, &root.id, &key)? {
        return Ok(());
    }
    let design = cur.detail["design"].as_str().unwrap_or_default();
    let result = match crate::results::record_in(state, tx, &root.id, design, run_id) {
        Ok(r) => r,
        Err(e) => return stop_stage(state, tx, root, "r3-results", cur.round, &format!("record|{run_id}"), &format!("MROS couldn't record its result for the run {run_id}: {e:#}")),
    };
    rp::append(state, tx, &root.id, &key, "stage", "r3-results", cur.round, json!({ "plan": PLAN, "tickets": [], "result": result.id, "run": run_id, "design": design }))?.context("its step was taken already")?;
    insert_event(tx, "research-stage-started", "mros", &rp::ids(root), &json!({ "stage": "r3-results", "round": cur.round, "tickets": 0, "attempt": 1, "result": result.id }), None, None)?;
    notify(state, tx, root, &format!("result|{}", result.id), &format!("“{}”'s confirmatory sweep has its result, MROS's {}: {}.", root.title, result.id, statuses_text(&result.body)))?;
    start_analysis(state, tx, root, mandate, cur.round, 1, &result.id, &result.body, None, made)
}

/// Stage 10's ticket, for the Results Analyst's role.
#[allow(clippy::too_many_arguments)]
fn start_analysis(state: &Shared, tx: &Connection, root: &Ticket, mandate: &Mandate, round: i64, n: i64, result: &str, body: &Value, held: Option<&Value>, made: &mut Made) -> Result<()> {
    let key = format!("stage|r3-analysis|{round}|{n}");
    if rp::has_key(tx, &root.id, &key)? {
        return Ok(());
    }
    let member = role_member(mandate, "analyst").context("R3's roles name no analyst")?;
    let values = [("member", rp::member_name(&member)), ("result_id", result.to_string()), ("statuses", statuses_text(body))];
    let text = rp::render(&template(mandate, "r3-analysis")?, &values);
    let t = rp::make_ticket(state, tx, root, mandate, &member, &format!("{}{}", rounded("Analysis", round), again(n)), &format!("{}{text}{}", header(mandate), held_note(held)), "r3-analysis", None)?;
    let tested: Vec<String> = body["hypotheses"].as_object().map(|o| o.keys().cloned().collect()).unwrap_or_default();
    rp::append(state, tx, &root.id, &key, "stage", "r3-analysis", round, json!({ "plan": PLAN, "tickets": [t.id], "result": result, "tested": tested, "statuses": statuses_text(body) }))?.context("its step was taken already")?;
    insert_event(tx, "research-stage-started", "mros", &rp::ids(root), &json!({ "stage": "r3-analysis", "round": round, "tickets": 1, "attempt": n }), None, None)?;
    made.tickets.push(t.id);
    Ok(())
}

/// The newest version of each claim a ticket wrote.
fn claims_by<'a>(records: &'a Records, ticket: &str) -> Vec<&'a crate::research::Record> {
    let mut newest: BTreeMap<&str, &crate::research::Record> = BTreeMap::new();
    for r in records.iter().filter(|r| r.kind == "claim" && r.ticket_id.as_deref() == Some(ticket)) {
        let e = newest.entry(r.lineage.as_str()).or_insert(r);
        if r.version > e.version {
            *e = r;
        }
    }
    newest.into_values().collect()
}

/// What stage 10 owes: for each tested hypothesis, a verified measurement of its status in MROS's
/// result; and an inference resting on its measurements.
fn analysis_owes(records: &Records, ticket: &str, result: &str, tested: &[String]) -> Vec<String> {
    let mine = claims_by(records, ticket);
    let measured: Vec<&crate::research::Record> = mine.iter().copied().filter(|c| c.body["kind"] == "measurement" && c.verification["status"] == "verified" && c.body["evidence"].as_array().is_some_and(|e| e.iter().any(|x| x["record"] == result))).collect();
    let mut why = vec![];
    for l in tested {
        let figure = format!("hypotheses.{l}.status");
        if !measured.iter().any(|c| c.body["evidence"].as_array().is_some_and(|e| e.iter().any(|x| x["record"] == result && x["figure"] == figure.as_str()))) {
            why.push(format!("no measurement states the status of the hypothesis {l} as MROS computed it ({result}'s {figure})"));
        }
    }
    let lineages: BTreeSet<&str> = measured.iter().map(|c| c.lineage.as_str()).collect();
    let rests = mine.iter().any(|c| c.body["kind"] == "inference" && rp::strings(&c.body["premises"]).iter().any(|p| rp::lineage_of(records, p).is_some_and(|l| lineages.contains(l.as_str()))));
    if !rests {
        why.push("no inference rests on its measurements of the result: what they mean, and their alternatives and confounders".into());
    }
    why
}

#[allow(clippy::too_many_arguments)]
fn analysis_step(state: &Shared, tx: &Connection, root: &Ticket, mandate: &Mandate, cur: &Step, records: &Records, made: &mut Made) -> Result<()> {
    let ticket = single(cur);
    match rp::outcome(state, tx, &ticket)? {
        Outcome::Wait => return Ok(()),
        Outcome::Cancelled => return cancelled(state, tx, root, cur, &ticket),
        Outcome::Failed(why) => return rp::stop(state, tx, root, &cur.stage, cur.round, &ticket, &why),
        Outcome::Done => {}
    }
    let result = cur.detail["result"].as_str().unwrap_or_default();
    let why = analysis_owes(records, &ticket, result, &rp::strings(&cur.detail["tested"]));
    if !why.is_empty() {
        return rp::stop(state, tx, root, &cur.stage, cur.round, &ticket, &format!("its analysis owes what it didn't write: {}", why.join("; ")));
    }
    let open = match rp::quality(state, tx, &root.id, std::slice::from_ref(&ticket))? {
        Quality::Pending(_) => return Ok(()),
        Quality::Clear { requires_review } => requires_review,
        held => return hold(state, tx, root, cur, &held, made),
    };
    start_decision(state, tx, root, mandate, cur.round, 1, result, None, &open, made)
}

/// Stage 11's ticket, for the Research Critic's role.
#[allow(clippy::too_many_arguments)]
fn start_decision(state: &Shared, tx: &Connection, root: &Ticket, mandate: &Mandate, round: i64, n: i64, result: &str, held: Option<&Value>, for_review: &[String], made: &mut Made) -> Result<()> {
    let key = format!("stage|r3-decision|{round}|{n}");
    if rp::has_key(tx, &root.id, &key)? {
        return Ok(());
    }
    let member = role_member(mandate, "critic").context("R3's roles name no critic")?;
    let values = [("member", rp::member_name(&member)), ("result_id", result.to_string())];
    let text = rp::render(&template(mandate, "r3-decision")?, &values);
    let note = review_note(state, tx, root, for_review)?;
    let t = rp::make_ticket(state, tx, root, mandate, &member, &format!("{}{}", rounded("Decision", round), again(n)), &format!("{}{text}{}{note}", header(mandate), held_note(held)), "r3-decision", None)?;
    rp::append(state, tx, &root.id, &key, "stage", "r3-decision", round, json!({ "plan": PLAN, "tickets": [t.id], "result": result, "forReview": for_review }))?.context("its step was taken already")?;
    insert_event(tx, "research-stage-started", "mros", &rp::ids(root), &json!({ "stage": "r3-decision", "round": round, "tickets": 1, "attempt": n }), None, None)?;
    made.tickets.push(t.id);
    Ok(())
}

/// How many times R3's plan repaired and reran its experiment: its rerun rounds of implementation.
fn reruns(log: &[Step]) -> u64 {
    r3_steps(log).iter().filter(|s| s.kind == "stage" && s.stage == "r3-implementation" && s.detail["after"]["rerun"] == true).map(|s| s.round).collect::<BTreeSet<_>>().len() as u64
}

#[allow(clippy::too_many_arguments)]
fn decision_step(state: &Shared, tx: &Connection, root: &Ticket, mandate: &Mandate, log: &[Step], cur: &Step, records: &Records, made: &mut Made) -> Result<()> {
    let ticket = single(cur);
    match rp::outcome(state, tx, &ticket)? {
        Outcome::Wait => return Ok(()),
        Outcome::Cancelled => return cancelled(state, tx, root, cur, &ticket),
        Outcome::Failed(why) => return rp::stop(state, tx, root, &cur.stage, cur.round, &ticket, &why),
        Outcome::Done => {}
    }
    let result = cur.detail["result"].as_str().unwrap_or_default();
    let Some(d) = rp::written_by(records, "decision", &ticket).into_iter().filter(|d| d.body["target"] == result).max_by_key(|d| d.created_at) else {
        return rp::stop(state, tx, root, &cur.stage, cur.round, &ticket, &format!("its decision ticket recorded no decision on MROS's result {result}"));
    };
    let mut open = rp::strings(&cur.detail["forReview"]);
    match rp::quality(state, tx, &root.id, std::slice::from_ref(&ticket))? {
        Quality::Pending(_) => return Ok(()),
        Quality::Clear { requires_review } => open.extend(requires_review.into_iter().filter(|c| !open.contains(c)).collect::<Vec<_>>()),
        held => return hold(state, tx, root, cur, &held, made),
    }
    if d.body["verdict"] == "accept" {
        return start_write_up(state, tx, root, mandate, records, cur.round, 1, &d.id, None, &open, made);
    }
    let o = &d.body["obstacle"];
    let recovery = o["recovery"].as_str().unwrap_or_default();
    if recovery == "repair-and-rerun" && reruns(log) >= RERUNS {
        return stop_stage(state, tx, root, &cur.stage, cur.round, "bound-rerun", &format!("its decision {} asks to repair and rerun again, and its plan allows that once: your call. Resume it for one more repair and rerun, or cancel R3's plan's next ticket to end it", d.id));
    }
    // MROS's own record of the obstacle, checked (R3.5), then its recovery.
    let outcome = if recovery == "repair-and-rerun" { "the implementation repaired, reviewed, and the registered confirmatory sweep run again" } else { "recorded; the plan goes on to its write-up" };
    if let Err(e) = record_decided(state, tx, root, &ticket, records, result, o, recovery, outcome) {
        return rp::stop(state, tx, root, &cur.stage, cur.round, &ticket, &format!("its decision's obstacle can't be recorded: {e:#}"));
    }
    if recovery == "repair-and-rerun" {
        return rerun(state, tx, root, mandate, records, log, &d.id, &issues_of(d), made).map(|_| ());
    }
    start_write_up(state, tx, root, mandate, records, cur.round, 1, &d.id, None, &open, made)
}

/// Repair and rerun: back to stage 2, building a child of the last reviewed experiment, told the
/// decision's issues; after a sound code review, the registered confirmatory sweep again.
#[allow(clippy::too_many_arguments)]
fn rerun(state: &Shared, tx: &Connection, root: &Ticket, mandate: &Mandate, records: &Records, log: &[Step], decision: &str, issues: &str, made: &mut Made) -> Result<Value> {
    let r3 = r3_steps(log);
    let reviewed = r3.iter().rev().find(|s| s.kind == "stage" && s.stage == "r3-code-review").copied().context("no code review behind it")?;
    let round = r3.iter().filter(|s| s.kind == "stage" && s.stage == "r3-implementation").map(|s| s.round).max().unwrap_or(0) + 1;
    let after = json!({ "review": decision, "issues": issues, "experiment": reviewed.detail["experiment"], "branch": reviewed.detail["branch"], "rerun": true, "decision": decision });
    start_implementation(state, tx, root, mandate, records, round, 1, &[], Some(&after), None, made)?;
    Ok(json!({ "resumed": "r3-implementation", "round": round, "rerun": true }))
}

/// After a repair, its sound code review: the registered design's confirmatory sweep again, at the
/// commit the review found sound, on a card of its own (no new pilot, revision or approval).
fn confirm_again(state: &Shared, tx: &Connection, root: &Ticket, mandate: &Mandate, records: &Records, reviewed: &Step, made: &mut Made) -> Result<()> {
    let log = rp::steps(state, tx, &root.id)?;
    let r3 = r3_steps(&log);
    let last = r3.iter().rev().find(|s| s.kind == "stage" && s.stage == "r3-experiment").copied().context("no confirmatory sweep before it")?;
    let round = r3.iter().filter(|s| s.kind == "stage" && s.stage == "r3-experiment").map(|s| s.round).max().unwrap_or(1) + 1;
    let key = format!("stage|r3-experiment|{round}|1");
    if rp::has_key(tx, &root.id, &key)? {
        return Ok(());
    }
    let design_id = last.detail["design"].as_str().unwrap_or_default();
    let design = rp::by_id(records, design_id).context("its registered design is gone")?;
    let e = crate::store::Store::experiment_in(tx, reviewed.detail["experiment"].as_str().unwrap_or_default())?.context("its experiment is gone")?;
    let commit = reviewed.detail["commit"].as_str().unwrap_or_default();
    let arms: Vec<String> = design.body["arms"].as_array().into_iter().flatten().filter_map(|a| a["name"].as_str().map(String::from)).collect();
    let c = &design.body["seedPlan"]["confirmatory"];
    let asked = match crate::sweep::asked_of(&json!({ "arms": arms, "seeds": format!("{}-{}", c["from"], c["to"]), "phase": "confirmatory" })) {
        Ok(a) => a,
        Err(err) => return stop_stage(state, tx, root, "r3-experiment", round, "asked", &format!("its rerun can't be asked: {err:#}")),
    };
    let limit = super::Limits::of(mandate).max_runs;
    let sweeps = crate::sweep::cards(tx)?.iter().filter(|(s, status)| s["rootId"] == root.id.as_str() && matches!(status.as_str(), "pending" | "approved" | "consumed")).count() as u64;
    if super::db::runs_requested(tx, &root.id)? as u64 + sweeps >= limit {
        return stop_stage(state, tx, root, "r3-experiment", round, "runs", &format!("its mandate's limit of {limit} runs was reached, so its rerun can't be asked"));
    }
    let (title, detail, subject, estimate, worst, ceiling) = crate::sweep::card(&e, &root.id, None, commit, &asked);
    let detail = format!("R3's rerun, after its decision to repair and rerun: the registered design {design_id}'s confirmatory sweep again, its seeds as registered, at the commit its code review found sound. {detail}");
    let sweep = crate::store::Store::insert_approval_in(tx, crate::sweep::APPROVAL_KIND, &title, &detail, &subject, &crate::approvals::subject_sha(&subject), &estimate, worst, ceiling, "engine", crate::approvals::PENDING_TTL_MS)?;
    let s = json!({ "title": title, "detail": detail, "subject": subject, "estimate": estimate, "worstUsd": worst, "ceilingUsd": ceiling });
    rp::append(state, tx, &root.id, &key, "stage", "r3-experiment", round, json!({ "plan": PLAN, "tickets": [], "card": sweep.id, "design": design_id, "registration": last.detail["registration"], "rerun": true, "sweep": s }))?.context("its step was taken already")?;
    let ids = crate::store::EventIds { approval_id: Some(sweep.id.clone()), ..rp::ids(root) };
    insert_event(tx, "research-stage-started", "mros", &ids, &json!({ "stage": "r3-experiment", "round": round, "tickets": 0, "attempt": 1, "card": sweep.id, "rerun": true }), None, None)?;
    let ef = super::new_effect(state, rp::EFFECT, root, None, json!({ "root": root.id, "approval": sweep.id }), &format!("expiry|{}", sweep.id), sweep.expires_at + 1_000)?;
    super::queue_effect(tx, root, &ef)?;
    notify(state, tx, root, &format!("asked|{}", sweep.id), &format!("“{}”'s research plan asks your card for its rerun's confirmatory sweep, ceiling ${ceiling:.2}, in the window.", root.title))?;
    made.approvals.push(sweep);
    Ok(())
}

/// Stage 12's ticket, for the Paper Author's role.
#[allow(clippy::too_many_arguments)]
fn start_write_up(state: &Shared, tx: &Connection, root: &Ticket, mandate: &Mandate, records: &Records, round: i64, n: i64, decision: &str, held: Option<&Value>, for_review: &[String], made: &mut Made) -> Result<()> {
    let key = format!("stage|r3-write-up|{round}|{n}");
    if rp::has_key(tx, &root.id, &key)? {
        return Ok(());
    }
    let member = role_member(mandate, "author").context("R3's roles name no author")?;
    let mut results: Vec<String> = records.iter().filter(|r| r.kind == "result" && r.author == "mros").map(|r| r.id.clone()).collect();
    // The result this step's transaction wrote, if any, is in the log rather than `records`.
    for s in r3_steps(&rp::steps(state, tx, &root.id)?) {
        if let Some(r) = s.detail["result"].as_str().filter(|_| s.stage == "r3-results") {
            if !results.iter().any(|x| x == r) {
                results.push(r.to_string());
            }
        }
    }
    let values = [
        ("member", rp::member_name(&member)),
        ("project", format!("{} ({})", mandate.body["projectName"].as_str().unwrap_or_default(), mandate.body["projectId"].as_str().unwrap_or_default())),
        ("results", if results.len() == 1 { format!(" {}", results[0]) } else { format!("s {}", results.join(" and ")) }),
    ];
    let text = rp::render(&template(mandate, "r3-write-up")?, &values);
    let note = review_note(state, tx, root, for_review)?;
    let t = rp::make_ticket(state, tx, root, mandate, &member, &format!("Write-up{}", again(n)), &format!("{}{text}{}{note}", header(mandate), held_note(held)), "r3-write-up", None)?;
    rp::append(state, tx, &root.id, &key, "stage", "r3-write-up", round, json!({ "plan": PLAN, "tickets": [t.id], "results": results, "decision": decision, "forReview": for_review }))?.context("its step was taken already")?;
    insert_event(tx, "research-stage-started", "mros", &rp::ids(root), &json!({ "stage": "r3-write-up", "round": round, "tickets": 1, "attempt": n }), None, None)?;
    made.tickets.push(t.id);
    Ok(())
}

/// What stage 12 owes: `REPORT.md` committed on its ticket's branch, naming MROS's results, every
/// record id it names one of the objective's. Its text and commit, or why not.
fn report_of(ticket: &str, records: &Records, results: &[String]) -> std::result::Result<(String, String), String> {
    let ws = crate::workspaces::path_of(&super::engine_dir(), ticket);
    let branch = crate::workspaces::branch(ticket);
    let out = crate::workspaces::git_blocking(&ws).args(["show", &format!("refs/heads/{branch}:REPORT.md")]).output().map_err(|e| format!("could not run git: {e}"))?;
    if !out.status.success() {
        return Err(format!("its write-up committed no REPORT.md on its branch {branch}"));
    }
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    let missing: Vec<&String> = results.iter().filter(|r| !text.contains(r.as_str())).collect();
    if !missing.is_empty() {
        return Err(format!("its REPORT.md doesn't name MROS's result {}", missing.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(", ")));
    }
    let mut unknown = BTreeSet::new();
    let bytes = text.as_bytes();
    let mut i = 0;
    while let Some(at) = text[i..].find("rr_") {
        let start = i + at;
        let end = start + 3 + bytes[start + 3..].iter().take_while(|b| b.is_ascii_hexdigit()).count();
        let id = &text[start..end];
        if end - start > 3 && !records.iter().any(|r| r.id == id) && !results.iter().any(|r| r == id) {
            unknown.insert(id.to_string());
        }
        i = end.max(start + 3);
    }
    if !unknown.is_empty() {
        return Err(format!("its REPORT.md names records that aren't this objective's: {}", unknown.into_iter().collect::<Vec<_>>().join(", ")));
    }
    let commit = crate::workspaces::rev_blocking(&ws, &format!("refs/heads/{branch}")).unwrap_or_default();
    Ok((text, commit))
}

#[allow(clippy::too_many_arguments)]
fn write_up_step(state: &Shared, tx: &Connection, root: &Ticket, mandate: &Mandate, cur: &Step, records: &Records, made: &mut Made) -> Result<()> {
    let ticket = single(cur);
    match rp::outcome(state, tx, &ticket)? {
        Outcome::Wait => return Ok(()),
        Outcome::Cancelled => return cancelled(state, tx, root, cur, &ticket),
        Outcome::Failed(why) => return rp::stop(state, tx, root, &cur.stage, cur.round, &ticket, &why),
        Outcome::Done => {}
    }
    let results = rp::strings(&cur.detail["results"]);
    let (_, commit) = match report_of(&ticket, records, &results) {
        Ok(r) => r,
        Err(why) => return rp::stop(state, tx, root, &cur.stage, cur.round, &ticket, &why),
    };
    match rp::quality(state, tx, &root.id, std::slice::from_ref(&ticket))? {
        Quality::Pending(_) => return Ok(()),
        Quality::Clear { .. } => {}
        held => return hold(state, tx, root, cur, &held, made),
    }
    // The report, in the project: its branch fetched in, never forced.
    let ws = crate::workspaces::path_of(&super::engine_dir(), &ticket);
    let branch = crate::workspaces::branch(&ticket);
    if let Err(why) = fetch_into_project(tx, mandate, &json!({ "branch": branch, "workspace": ws })) {
        return rp::stop(state, tx, root, &cur.stage, cur.round, &ticket, &why);
    }
    // R2's re-check, on R2's frozen design: recorded, never R2's status (that is your call).
    let r2 = mandate.body["research"]["r3"]["r2"]["design"].as_str().unwrap_or_default();
    let chain = crate::research::chain_on(state, tx, &root.id, r2)?;
    let failing: Vec<Value> = chain["claims"].as_array().into_iter().flatten().filter(|c| c["passes"] != true).map(|c| json!({ "claim": c["claim"], "why": c["why"], "requiresReview": c["requiresReview"] })).collect();
    let recheck = json!({ "design": r2, "holds": chain["holds"], "failing": chain["failing"], "problems": chain["problems"], "failingClaims": failing });
    insert_event(tx, "r2-rechecked", "mros", &rp::ids(root), &recheck, None, None)?;
    // Rule 9 over R3's interpretation of its result, beside the design's chain (R3.9).
    let interpretation = interpretation(state, tx, root, records)?;
    let report = json!({ "ticket": ticket, "branch": branch, "commit": commit });
    // The facts S, O and H rest on, from MROS's own records (R3.9, gate rule 15).
    let facts = facts(state, tx, root, mandate, records, &results, &report, &interpretation)?;
    let why = format!("its write-up, REPORT.md, is committed ({}) and in the project, naming MROS's result{} {}", &commit[..12.min(commit.len())], if results.len() == 1 { "" } else { "s" }, results.join(" and "));
    rp::end_keyed(state, tx, root, "r3-ended", cur.round, "documented-result", &why, json!({ "results": results, "decision": cur.detail["decision"], "report": report, "r2Recheck": recheck, "interpretation": interpretation, "facts": facts }))
}

/// Resumes R3's plan where it stopped (in the window, with presence).
pub(super) fn resume(state: &Shared, tx: &Connection, root: &Ticket, mandate: &Mandate, log: &[Step], made: &mut Made) -> Result<Value> {
    // Nothing of R3's runs under an expired continuation, so it is renewed first, as R2 refuses a
    // choice under an expired mandate (`docs/R3-STAGES.md`, 2026-12-16).
    if let Some(x) = mandate.expires_at.filter(|x| now_ms() >= *x) {
        bail!("R3's continuation expired on {}: renew it first, then resume the plan", super::continuation::when(x));
    }
    let r3 = r3_steps(log);
    let cur = r3.iter().rev().find(|s| s.kind == "stage").copied().context("R3's plan hasn't started a stage yet: it starts once the continuation's judgments land")?;
    let stopped = r3.iter().rev().find(|s| s.kind == "stopped").copied().filter(|s| s.seq > cur.seq);
    let attempt = r3.iter().filter(|s| s.kind == "stage" && s.stage == cur.stage && s.round == cur.round).count() as i64 + 1;
    // The tickets its continuation's expiry blocked run again, each as itself, as its own Retry
    // does: its workspace and history kept, and no new stage ticket (your decision, 2026-12-16).
    let blocked = expiry_blocked(state, tx, &rp::strings(&cur.detail["tickets"]))?;
    if !blocked.is_empty() {
        let tickets: Vec<String> = blocked.iter().map(|s| s.ticket_id.clone()).collect();
        for t in &tickets {
            super::retry_in(state, tx, t, "you resumed R3's plan, which its continuation's expiry had stopped")?;
        }
        made.tickets.extend(tickets.iter().cloned());
        return Ok(json!({ "resumed": cur.stage, "round": cur.round, "retried": tickets }));
    }
    match cur.stage.as_str() {
        "r3-repair" => {}
        "r3-implementation" | "r3-code-review" => {
            let ticket = single(cur);
            let title = rp::stage_def(&cur.stage).map(|d| d.2.to_lowercase()).unwrap_or_default();
            let failed = match rp::outcome(state, tx, &ticket)? {
                Outcome::Wait => bail!("R3's {title} ticket {ticket} is still working"),
                Outcome::Cancelled => bail!("R3's {title} ticket {ticket} was cancelled"),
                Outcome::Failed(_) => true,
                Outcome::Done => false,
            };
            let records = crate::research::trusted(state, tx, &root.id)?;
            if !failed && stopped.is_none() {
                bail!("R3's plan is not stopped");
            }
            // The code review's bound reached: one more round at your call.
            if stopped.is_some_and(|s| s.detail["part"] == "bound") {
                let design = cur.detail["design"].as_str().unwrap_or_default();
                let l = rp::lineage_of(&records, design).unwrap_or_default();
                let review = rp::written_by(&records, "review", &ticket).into_iter().filter(|r| r.body["target"].as_str().and_then(|t| rp::lineage_of(&records, t)).as_deref() == Some(l.as_str())).max_by_key(|r| r.created_at).map(|r| r.id.clone());
                let after = json!({ "review": review, "issues": "as its review names them", "experiment": cur.detail["experiment"], "branch": cur.detail["branch"] });
                start_implementation(state, tx, root, mandate, &records, cur.round + 1, 1, &[], Some(&after), None, made)?;
                return Ok(json!({ "resumed": "r3-implementation", "round": cur.round + 1, "attempt": 1, "yourCall": true }));
            }
            let held = stopped.map(|s| s.detail["held"].clone()).filter(|h| h.is_array());
            if cur.stage == "r3-implementation" {
                start_implementation(state, tx, root, mandate, &records, cur.round, attempt, &rp::strings(&cur.detail["forReview"]), cur.detail.get("after").filter(|a| a.is_object()), held.as_ref(), made)?;
            } else {
                start_code_review(state, tx, root, mandate, &records, cur.round, attempt, &cur.detail, held.as_ref(), made)?;
            }
            return Ok(json!({ "resumed": cur.stage, "round": cur.round, "attempt": attempt }));
        }
        "r3-design-revision" | "r3-design-review" => {
            let ticket = single(cur);
            let title = rp::stage_def(&cur.stage).map(|d| d.2.to_lowercase()).unwrap_or_default();
            let failed = match rp::outcome(state, tx, &ticket)? {
                Outcome::Wait => bail!("R3's {title} ticket {ticket} is still working"),
                Outcome::Cancelled => bail!("R3's {title} ticket {ticket} was cancelled"),
                Outcome::Failed(_) => true,
                Outcome::Done => false,
            };
            if !failed && stopped.is_none() {
                bail!("R3's plan is not stopped");
            }
            let records = crate::research::trusted(state, tx, &root.id)?;
            // Your call: one more design round, after the bound or the judge's unsound.
            // So too a design approval card MROS couldn't ask: the design must change.
            if let Some(s) = stopped.filter(|s| matches!(s.detail["part"].as_str(), Some("bound" | "judge" | "judge-unavailable")) || s.detail["part"].as_str().is_some_and(|p| p.starts_with("card|"))) {
                return revise_again(state, tx, root, mandate, &records, cur, s.detail["diagnosis"].as_str().unwrap_or_default(), made);
            }
            let held = stopped.map(|s| s.detail["held"].clone()).filter(|h| h.is_array());
            if cur.stage == "r3-design-revision" {
                start_design_revision(state, tx, root, mandate, &records, cur.round, attempt, &cur.detail["pilot"], cur.detail.get("review").filter(|r| r.is_object()), held.as_ref(), made)?;
            } else {
                start_design_review(state, tx, root, mandate, cur.round, attempt, cur.detail["design"].as_str().unwrap_or_default(), &cur.detail["pilot"], held.as_ref(), made)?;
            }
            return Ok(json!({ "resumed": cur.stage, "round": cur.round, "attempt": attempt }));
        }
        "r3-design-approval" => {
            let s = stopped.context("R3's plan is not stopped: your design approval card waits for you")?;
            let records = crate::research::trusted(state, tx, &root.id)?;
            // Denied, or refused by MROS's checks: one more design round, at your call, told why;
            // lapsed or unapplied: the card again.
            if s.detail["part"].as_str().is_some_and(|p| p.starts_with("denied|") || p.starts_with("card|")) {
                let review = r3.iter().rev().find(|x| x.kind == "stage" && x.stage == "r3-design-review").copied().context("no design review behind it")?;
                let why = if s.detail["part"].as_str().is_some_and(|p| p.starts_with("denied|")) { "you denied its design approval".to_string() } else { s.detail["diagnosis"].as_str().unwrap_or_default().to_string() };
                return revise_again(state, tx, root, mandate, &records, review, &why, made);
            }
            start_design_approval(state, tx, root, mandate, &records, attempt, made)?;
            return Ok(json!({ "resumed": "r3-design-approval", "attempt": attempt }));
        }
        "r3-analysis" | "r3-decision" | "r3-write-up" => {
            let ticket = single(cur);
            let title = rp::stage_def(&cur.stage).map(|d| d.2.to_lowercase()).unwrap_or_default();
            let failed = match rp::outcome(state, tx, &ticket)? {
                Outcome::Wait => bail!("R3's {title} ticket {ticket} is still working"),
                Outcome::Cancelled => bail!("R3's {title} ticket {ticket} was cancelled"),
                Outcome::Failed(_) => true,
                Outcome::Done => false,
            };
            if !failed && stopped.is_none() {
                bail!("R3's plan is not stopped");
            }
            let records = crate::research::trusted(state, tx, &root.id)?;
            // Your call: one more repair and rerun, beyond its plan's one.
            if stopped.is_some_and(|s| s.detail["part"] == "bound-rerun") {
                let d = rp::written_by(&records, "decision", &ticket).into_iter().max_by_key(|d| d.created_at).context("no decision behind it")?;
                record_decided(state, tx, root, &ticket, &records, cur.detail["result"].as_str().unwrap_or_default(), &d.body["obstacle"], "repair-and-rerun", "repaired and run again, at your call beyond its plan's one")?;
                let mut out = rerun(state, tx, root, mandate, &records, log, &d.id, &issues_of(d), made)?;
                out["yourCall"] = json!(true);
                return Ok(out);
            }
            let held = stopped.map(|s| s.detail["held"].clone()).filter(|h| h.is_array());
            let result = cur.detail["result"].as_str().unwrap_or_default().to_string();
            match cur.stage.as_str() {
                "r3-analysis" => {
                    let body = rp::by_id(&records, &result).map(|r| r.body.clone()).unwrap_or(Value::Null);
                    start_analysis(state, tx, root, mandate, cur.round, attempt, &result, &body, held.as_ref(), made)?;
                }
                "r3-decision" => start_decision(state, tx, root, mandate, cur.round, attempt, &result, held.as_ref(), &rp::strings(&cur.detail["forReview"]), made)?,
                _ => start_write_up(state, tx, root, mandate, &records, cur.round, attempt, cur.detail["decision"].as_str().unwrap_or_default(), held.as_ref(), &rp::strings(&cur.detail["forReview"]), made)?,
            }
            return Ok(json!({ "resumed": cur.stage, "round": cur.round, "attempt": attempt }));
        }
        "r3-experiment" => {
            let s = stopped.context("R3's plan is not stopped: its confirmatory sweep's card or run is still under way")?;
            if s.detail["part"].as_str().is_some_and(|p| p.starts_with("record|")) {
                bail!("MROS's result couldn't be recorded ({}): asking the sweep again wouldn't change that", s.detail["diagnosis"].as_str().unwrap_or_default());
            }
            // The same sweep you approved with the design, asked again.
            let s = &cur.detail["sweep"];
            let sweep = crate::store::Store::insert_approval_in(tx, crate::sweep::APPROVAL_KIND, s["title"].as_str().unwrap_or_default(), s["detail"].as_str().unwrap_or_default(), &s["subject"], &crate::approvals::subject_sha(&s["subject"]), &s["estimate"], s["worstUsd"].as_f64().unwrap_or(0.0), s["ceilingUsd"].as_f64().unwrap_or(0.0), "engine", crate::approvals::PENDING_TTL_MS)?;
            let mut detail = cur.detail.clone();
            detail["card"] = json!(sweep.id);
            rp::append(state, tx, &root.id, &format!("stage|r3-experiment|{}|{attempt}", cur.round), "stage", "r3-experiment", cur.round, detail)?.context("its step was taken already")?;
            let e = super::new_effect(state, rp::EFFECT, root, None, json!({ "root": root.id, "approval": sweep.id }), &format!("expiry|{}", sweep.id), sweep.expires_at + 1_000)?;
            super::queue_effect(tx, root, &e)?;
            made.approvals.push(sweep);
            return Ok(json!({ "resumed": "r3-experiment", "attempt": attempt }));
        }
        "r3-pilot" => {
            if stopped.is_none() {
                bail!("R3's plan is not stopped: its pilot card or sweep is still under way");
            }
            let records = crate::research::trusted(state, tx, &root.id)?;
            let reviewed = r3.iter().rev().find(|s| s.kind == "stage" && s.stage == "r3-code-review").copied().context("its pilot has no code review behind it")?;
            start_pilot(state, tx, root, mandate, &records, reviewed, attempt, made)?;
            return Ok(json!({ "resumed": "r3-pilot", "attempt": attempt }));
        }
        other => bail!("R3's {other} stage doesn't resume yet"),
    }
    let tickets = rp::strings(&cur.detail["tickets"]);
    let records = crate::research::trusted(state, tx, &root.id)?;
    let mut failed: Vec<String> = vec![];
    for t in &tickets {
        match rp::outcome(state, tx, t)? {
            Outcome::Wait => bail!("R3's evidence repair ticket {t} is still working"),
            Outcome::Cancelled => bail!("R3's evidence repair ticket {t} was cancelled"),
            Outcome::Failed(_) => failed.extend(cur.detail["owners"][t.as_str()].as_str().map(String::from)),
            Outcome::Done => {}
        }
    }
    let held = match rp::quality(state, tx, &root.id, &tickets)? {
        Quality::Pending(_) if failed.is_empty() => bail!("its wave's claims are still waiting for MROS's claim judge"),
        q @ (Quality::Blocked(_) | Quality::Unavailable(_)) => rp::held_words(&q).1,
        _ => json!([]),
    };
    let part = cur.detail["part"].as_str().unwrap_or("claims").to_string();
    if !failed.is_empty() || held.as_array().is_some_and(|h| !h.is_empty()) {
        // The wave again, for the owners whose tickets failed or whose claims the judge held: each
        // told which, at their newest versions.
        let mut items: Vec<Item> = vec![];
        for owner in &failed {
            for i in cur.detail["items"][owner.as_str()].as_array().into_iter().flatten() {
                let why = i["line"].as_str().and_then(|l| l.split_once("]: ").map(|(_, w)| w.to_string())).unwrap_or_default();
                items.extend(item(&records, i["id"].as_str().unwrap_or_default(), &why));
            }
        }
        for h in held.as_array().into_iter().flatten() {
            if let Some(it) = item(&records, h["claim"].as_str().unwrap_or_default(), &format!("MROS's claim judge held its last version: {}", h["why"].as_str().unwrap_or_default())) {
                if !items.iter().any(|x| x.lineage == it.lineage) {
                    items.push(it);
                }
            }
        }
        let n = r3.iter().filter(|s| s.kind == "stage" && s.stage == "r3-repair" && s.round == cur.round).count() as i64 + 1;
        start_wave(state, tx, root, mandate, cur.round, n, &part, &items, Some(&held), made)?;
        return Ok(json!({ "resumed": "r3-repair", "wave": cur.round, "attempt": n }));
    }
    // Stopped at its exit (or its waves' bound): a new wave of the claims still failing.
    let stopped = r3.iter().rev().find(|s| s.kind == "stopped").copied().filter(|s| s.seq > cur.seq).context("R3's plan is not stopped")?;
    let chain = crate::research::chain_now(state, tx, &root.id)?;
    let items = claim_items(&chain, &records, &BTreeSet::new());
    if items.is_empty() {
        bail!("nothing is left for evidence repair to give: {}", stopped.detail["diagnosis"].as_str().unwrap_or_default());
    }
    start_wave(state, tx, root, mandate, cur.round + 1, 1, "claims", &items, None, made)?;
    Ok(json!({ "resumed": "r3-repair", "wave": cur.round + 1, "attempt": 1 }))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// R3's stages are its own, every one with a ticket has its instructions with MROS's rules,
    /// and their digest is stable.
    #[test]
    fn r3s_stages_are_its_own_and_pinned_by_their_digest() {
        for (stage, ..) in STAGES {
            assert!(stage.starts_with("r3-"), "{stage}");
        }
        let t = templates();
        for (stage, who, ..) in STAGES {
            let has = t[*stage].as_str().is_some();
            assert_eq!(has, !matches!(*who, "mros" | "you"), "{stage}");
        }
        for (stage, text) in t.as_object().unwrap() {
            let text = text.as_str().unwrap();
            assert!(text.contains("Name each paper by its id") && text.contains("Shapes:"), "{stage}");
        }
        assert!(t["r3-design-revision"].as_str().unwrap().contains("iut-interior-optimum") && t["r3-design-revision"].as_str().unwrap().contains("registeredTests"));
        assert!(t["r3-decision"].as_str().unwrap().contains("never an obstacle") && t["r3-repair"].as_str().unwrap().contains("Add no new claim that something is absent"));
        assert_eq!(digest(), digest());
        assert_eq!(digest().len(), 64);
        assert_eq!((CODE_REVIEWS, DESIGN_ROUNDS, RERUNS), (2, 3, 1), "as pre-registered");
    }

    fn rec(id: &str, lineage: &str, version: i64, kind: &str, body: Value, profile: &str) -> crate::research::Record {
        crate::research::Record {
            id: id.into(), root_id: "tk_r".into(), kind: kind.into(), version, lineage: lineage.into(), replaces: None, body, verification: json!({}), author: "as_1".into(),
            ticket_id: Some("tk_1".into()), profile_id: Some(profile.into()), harness_version_id: None, model: None, created_at: version,
        }
    }

    fn failing(claim: &str, kind: &str, why: &str) -> Value {
        json!({ "claim": claim, "kind": kind, "passes": false, "why": why, "newest": null, "requiresReview": why.contains("requires review") })
    }

    /// A wave gives each failing claim at its newest version, and only those at premise depth 0
    /// among them: an inference waits for every premise beneath it. A claim an earlier wave gave is
    /// never given again.
    #[test]
    fn a_wave_gives_the_failing_claims_at_premise_depth_zero() {
        let records = vec![
            rec("rr_f", "rr_f", 1, "claim", json!({ "kind": "finding", "text": "F" }), "novelty-analyst"),
            rec("rr_i1", "rr_i1", 1, "claim", json!({ "kind": "inference", "text": "I1", "premises": ["rr_f"] }), "novelty-analyst"),
            rec("rr_i2", "rr_i2", 1, "claim", json!({ "kind": "inference", "text": "I2", "premises": ["rr_i1"] }), "novelty-analyst"),
            rec("rr_c", "rr_c", 1, "claim", json!({ "kind": "finding", "text": "C" }), "h3-test-agent"),
        ];
        let chain = json!({ "claims": [
            failing("rr_f", "finding", "its passage supports only part of it: it is overstated"),
            failing("rr_i1", "inference", "its premise rr_f fails rule 9"),
            failing("rr_i2", "inference", "its premise rr_i1 fails rule 9"),
            failing("rr_c", "finding", "settled only by the Research Critic, an agent: for rule 9 it requires review"),
        ] });
        let ids = |items: Vec<Item>| items.into_iter().map(|i| (i.id, i.owner.unwrap_or_default())).collect::<Vec<_>>();
        assert_eq!(ids(claim_items(&chain, &records, &BTreeSet::new())), [("rr_c".to_string(), "h3-test-agent".to_string()), ("rr_f".to_string(), "novelty-analyst".to_string())]);
        // The next wave, the findings given: the first inference, never the one resting on it.
        let done: BTreeSet<String> = ["rr_f", "rr_c"].map(String::from).into();
        assert_eq!(ids(claim_items(&chain, &records, &done)), [("rr_i1".to_string(), "novelty-analyst".to_string())]);
        let done: BTreeSet<String> = ["rr_f", "rr_c", "rr_i1"].map(String::from).into();
        assert_eq!(ids(claim_items(&chain, &records, &done)), [("rr_i2".to_string(), "novelty-analyst".to_string())]);
    }

    /// A superseded claim is never revised again: the chain's inferences citing it are, each told
    /// the newest version; and an item is always a lineage's newest version, its premises since
    /// revised named.
    #[test]
    fn a_superseded_claim_is_repaired_through_what_cites_it() {
        let records = vec![
            rec("rr_p1", "rr_p1", 1, "claim", json!({ "kind": "finding", "text": "P" }), "research-critic"),
            rec("rr_p2", "rr_p1", 2, "claim", json!({ "kind": "finding", "text": "P, narrowed" }), "research-critic"),
            rec("rr_r", "rr_r", 1, "claim", json!({ "kind": "inference", "text": "R", "premises": ["rr_p1"] }), "research-critic"),
        ];
        // The user reviewed R (it passes), but it cites P's first version, which fails.
        let chain = json!({ "claims": [
            { "claim": "rr_r", "kind": "inference", "passes": true, "why": "you reviewed it: supported", "newest": null },
            { "claim": "rr_p1", "kind": "finding", "passes": false, "why": "its passage supports only part of it", "newest": { "claim": "rr_p2", "passes": true, "why": "judged supports by the calibrated judge" } },
        ] });
        let items = claim_items(&chain, &records, &BTreeSet::new());
        assert_eq!(items.len(), 1, "{items:?}");
        assert!(items[0].id == "rr_r" && items[0].line.contains("it cites rr_p1, since revised: cite its newest version, rr_p2") && items[0].line.contains("its premises since revised: rr_p1 (now rr_p2)"), "{items:?}");
    }

    /// The chain's other records citing a superseded version re-cite the newest: its novelty
    /// assessment, hypotheses, critiques and contribution check, never its question, its design or
    /// the design's reviews.
    #[test]
    fn re_citation_takes_the_chains_records_but_its_design_and_question() {
        let records = vec![
            rec("rr_f1", "rr_f1", 1, "claim", json!({ "kind": "finding", "text": "F" }), "novelty-analyst"),
            rec("rr_f2", "rr_f1", 2, "claim", json!({ "kind": "finding", "text": "F, narrowed" }), "novelty-analyst"),
            rec("rr_n", "rr_n", 1, "novelty", json!({ "target": "rr_q", "uncertainty": ["rr_f1"] }), "novelty-analyst"),
            rec("rr_h", "rr_h", 1, "hypothesis", json!({ "question": "rr_q", "mechanism": ["rr_f1"], "statement": "H" }), "hypothesis-scientist"),
            rec("rr_k", "rr_k", 1, "critique", json!({ "target": "rr_h", "mechanism": ["rr_f2"] }), "research-critic"),
            rec("rr_cc", "rr_cc", 1, "review", json!({ "target": "rr_n", "issues": [{ "grounds": ["rr_f1"] }] }), "research-critic"),
            rec("rr_q", "rr_q", 1, "question", json!({ "text": "Q", "motivation": ["rr_f1"] }), "research-scout"),
            rec("rr_d", "rr_d", 1, "design", json!({ "hypothesis": "rr_h", "alternatives": [{ "claim": "rr_f1" }] }), "experimental-engineer"),
            rec("rr_dr", "rr_dr", 1, "review", json!({ "target": "rr_d", "issues": [{ "grounds": ["rr_f1"] }] }), "research-critic"),
        ];
        let chain = json!({ "records": [
            { "record": "rr_q", "kind": "question", "role": "the chosen question" }, { "record": "rr_n", "kind": "novelty", "role": "its novelty assessment" },
            { "record": "rr_h", "kind": "hypothesis", "role": "the hypothesis" }, { "record": "rr_k", "kind": "critique", "role": "its critique" },
            { "record": "rr_cc", "kind": "review", "role": "the contribution check" }, { "record": "rr_d", "kind": "design", "role": "the design" },
            { "record": "rr_dr", "kind": "review", "role": "its review" },
        ] });
        let items = recite_items(&chain, &records);
        let got: Vec<(&str, &str)> = items.iter().map(|i| (i.id.as_str(), i.owner.as_deref().unwrap_or_default())).collect();
        assert_eq!(got, [("rr_n", "novelty-analyst"), ("rr_h", "hypothesis-scientist"), ("rr_cc", "research-critic")], "the critique cites the newest already");
        assert!(items.iter().all(|i| i.line.contains("rr_f1 (now rr_f2)")), "{items:?}");
    }

    /// The pilot's figures: each arm's values counted (censored seeds and rows changed outside
    /// MROS never), their mean and sample standard deviation, per metric, and the arms with the
    /// lowest and highest mean.
    #[test]
    fn the_pilots_figures_count_only_mros_own_uncensored_values() {
        let row = |arm: &str, seed: i64, metric: &str, value: Option<f64>, censored: bool| crate::sweep::Row {
            id: format!("sr_{arm}{seed}{metric}"), run_id: "run_p".into(), root_id: "tk_r".into(), experiment_id: "exp_1".into(), shard: 1, arm: arm.into(), seed, metric: metric.into(),
            value, censored, why: censored.then(|| "its shard exited with status 3".into()), phase: "pilot".into(), at: 0,
        };
        let rows = vec![
            (row("k10", 1, "steps", Some(10.0), false), true),
            (row("k10", 2, "steps", Some(14.0), false), true),
            (row("k10", 3, "steps", Some(99.0), false), false), // changed outside MROS: never counted
            (row("k64", 1, "steps", Some(6.0), false), true),
            (row("k64", 2, "*", Some(1000.0), true), true), // censored: counted apart, never its value
            (row("k64", 1, "reward", Some(0.5), false), true),
        ];
        let (figures, text) = pilot_figures(&rows, &["k10".into(), "k64".into(), "k120".into()]);
        let k10 = &figures["steps"]["arms"][0];
        assert!(k10["n"] == 2 && k10["mean"] == 12.0 && (k10["sd"].as_f64().unwrap() - 2.828427).abs() < 1e-6, "{k10}");
        let k64 = &figures["steps"]["arms"][1];
        assert!(k64["n"] == 1 && k64["censored"] == 1 && k64["mean"] == 6.0 && k64["sd"].is_null(), "{k64}");
        assert!(figures["steps"]["arms"][2]["mean"].is_null() && figures["steps"]["lowestMean"] == "k64" && figures["steps"]["highestMean"] == "k10", "{figures}");
        assert_eq!(figures["reward"]["arms"][1]["mean"], 0.5);
        assert!(text.contains("steps: k10 mean 12.0000 (sd 2.8284, n 2, 0 censored); k64 mean 6.0000 (n 1, 1 censored); k120 no values (0 censored); lowest mean k64, highest k10"), "{text}");
    }

    /// R3.7c: a revised design is checked against the pilot that ran: its arms and its tests' metrics
    /// the pilot's, its pilot seeds the pilot's, its confirmatory seeds apart from every pilot, and
    /// its K* the pilot's best interior arm in its test's direction.
    #[test]
    fn a_revised_design_is_checked_against_the_pilot_that_ran() {
        let arm = |a: &str, mean: f64| json!({ "arm": a, "n": 20, "censored": 0, "mean": mean, "sd": 1.0 });
        let pilot = json!({ "seeds": { "from": 1, "to": 20 }, "figures": { "steps": { "arms": [arm("k10", 50.0), arm("k20", 41.0), arm("k64", 38.0), arm("k120", 45.0), arm("off", 30.0)] } } });
        let iut = |optimum: &str, lower: bool| json!({ "name": "optimum", "test": "iut-interior-optimum", "metric": "steps", "arms": { "optimum": optimum, "smallest": "k10", "largest": "k120" }, "lowerIsBetter": lower });
        let design = |tests: Value, pilot_seeds: (u64, u64), confirmatory: (u64, u64)| json!({
            "arms": [ { "name": "k10" }, { "name": "k20" }, { "name": "k64" }, { "name": "k120" }, { "name": "off", "role": "negative-control" } ],
            "registeredTests": tests, "seedPlan": { "pilot": { "from": pilot_seeds.0, "to": pilot_seeds.1 }, "confirmatory": { "from": confirmatory.0, "to": confirmatory.1 }, "shared": true },
        });
        let ran = [(1, 20)];
        assert!(against_pilot(&design(json!([iut("k64", true)]), (1, 20), (21, 140)), &pilot, &ran).is_empty(), "K* the lowest interior mean; the control left out");
        let why = against_pilot(&design(json!([iut("k20", true)]), (1, 20), (21, 140)), &pilot, &ran).join("; ");
        assert!(why.contains("K* is k20, but the pilot's best interior arm by steps (lowest) is k64"), "{why}");
        // Its direction, and the interior arms it names.
        let why = against_pilot(&design(json!([iut("k64", false)]), (1, 20), (21, 140)), &pilot, &ran).join("; ");
        assert!(why.contains("(highest) is k20"), "{why}");
        let mut named = iut("k20", true);
        named["interior"] = json!(["k20"]);
        assert!(against_pilot(&design(json!([named]), (1, 20), (21, 140)), &pilot, &ran).is_empty());
        // Seeds: its pilot's not the pilot's, and confirmatory seeds overlapping one that ran.
        let why = against_pilot(&design(json!([iut("k64", true)]), (1, 10), (15, 140)), &pilot, &ran).join("; ");
        assert!(why.contains("pilot seeds aren't the pilot's, 1 to 20") && why.contains("confirmatory seeds, 15 to 140, overlap a pilot that ran"), "{why}");
        // An arm the pilot never ran, and a metric it never recorded.
        let mut d = design(json!([ { "name": "t", "test": "paired-t", "metric": "reward", "arms": { "a": "k20", "b": "k10" } } ]), (1, 20), (21, 140));
        d["arms"].as_array_mut().unwrap().push(json!({ "name": "k200" }));
        let why = against_pilot(&d, &pilot, &ran).join("; ");
        assert!(why.contains("its arm k200 has no pilot values") && why.contains("test t's metric reward wasn't recorded by the pilot"), "{why}");
    }

    /// R3.7d: the analysis owes, for each tested hypothesis, a verified measurement of its status in
    /// MROS's result, and an inference resting on its measurements.
    #[test]
    fn the_analysis_states_each_status_and_draws_an_inference() {
        let m = |id: &str, figure: &str, verified: bool| {
            let mut r = rec(id, id, 1, "claim", json!({ "kind": "measurement", "text": "t", "evidence": [ { "record": "rr_res", "figure": figure, "value": "supported" } ] }), "results-analyst");
            r.ticket_id = Some("tk_a".into());
            r.verification = json!({ "status": if verified { "verified" } else { "unsupported" } });
            r
        };
        let mut inference = rec("rr_i", "rr_i", 1, "claim", json!({ "kind": "inference", "text": "So …", "premises": ["rr_m1"] }), "results-analyst");
        inference.ticket_id = Some("tk_a".into());
        let tested = ["rr_h1".to_string(), "rr_h2".to_string()];
        let records = vec![m("rr_m1", "hypotheses.rr_h1.status", true), m("rr_m2", "hypotheses.rr_h2.status", true), inference.clone()];
        assert!(analysis_owes(&records, "tk_a", "rr_res", &tested).is_empty());
        // The second hypothesis's status quoted wrong (unsupported): owed still.
        let records = vec![m("rr_m1", "hypotheses.rr_h1.status", true), m("rr_m2", "hypotheses.rr_h2.status", false), inference.clone()];
        let why = analysis_owes(&records, "tk_a", "rr_res", &tested).join("; ");
        assert!(why.contains("the hypothesis rr_h2") && !why.contains("rr_h1"), "{why}");
        // No inference on its measurements.
        let records = vec![m("rr_m1", "hypotheses.rr_h1.status", true), m("rr_m2", "hypotheses.rr_h2.status", true)];
        assert!(analysis_owes(&records, "tk_a", "rr_res", &tested).join("; ").contains("no inference rests on its measurements"));
        // Another ticket's claims are never this one's.
        assert_eq!(analysis_owes(&records, "tk_other", "rr_res", &tested).len(), 3);
    }

    /// The stage's exit: a claim superseded by a version that passes is no obstacle, one that only
    /// your review can settle waits for it, and any other holds the stage for your review.
    #[test]
    fn the_exit_passes_what_was_repaired_and_names_what_wasnt() {
        let chain = json!({ "claims": [
            { "claim": "rr_a", "passes": false, "why": "its passage supports only part of it", "newest": { "claim": "rr_a2", "passes": true, "why": "judged supports" } },
            { "claim": "rr_b", "passes": false, "why": "settled only by the Research Critic, an agent: for rule 9 it requires review", "requiresReview": true, "newest": null },
            { "claim": "rr_c", "passes": false, "why": "its passage doesn't support it", "requiresReview": false, "newest": null },
            { "claim": "rr_d", "passes": false, "why": "x", "newest": { "claim": "rr_d2", "passes": false, "why": "its passage supports only part of it: it is overstated" } },
            { "claim": "rr_e", "passes": true, "why": "judged supports by the calibrated judge" },
        ] });
        let (blocked, review) = blocked(&chain);
        assert_eq!(review, ["rr_b"]);
        assert_eq!(blocked, ["rr_c (its passage doesn't support it)", "rr_d (its passage supports only part of it: it is overstated)"]);
    }
}

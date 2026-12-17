//! R1.2: a signed diagnosis of each ended assignment, decided from MROS's own records only.
//!
//! **What it reads.** The assignment's end as MROS decided it (its outcome); the events MROS or
//! its gateway wrote for it (egress and literature refusals with their causes, literature
//! results' counts, a dollar-limit refusal, its end state); its ticket's runs as they stood at
//! its end (status, exit, metrics, source); the gateway's ledger of its model calls (status
//! only); its completion checks' kinds and results; its experiments' predictions as MROS judged
//! them. **Never** what the agent wrote: not its report's words, a run's log, a check's detail
//! or output, or a judge's reasons. The agent's own ending (blocked, failed, dropped) says only
//! that it had a difficulty, never why.
//!
//! **What it says.** A cause, with its evidence (references to those records) and a certainty:
//! *clear*, one cause's signals and no other's; *likely*, they lean one way; otherwise
//! *undetermined*, with the competing causes and what would tell them apart. It is never forced
//! to one. A research outcome is never a failure: runs that finished, and whether their
//! predictions held, are findings, kept apart from the cause. Whether the diagnosis counts
//! toward R1.3's recurrence rules is recorded with it: only an implementation error or a process
//! failure resting on a strong signal does. "Ineffective harness" is not a cause here: it is
//! R1.3's judgment across tickets.
//!
//! **Once.** Decided when the assignment ends, or later on demand from the same records, all
//! bounded by its end, so the two are the same; signed, and written once.
//!
//! **Format 3 (the R1 revision, `docs/R1-REVISION.md`): four records, kept apart.** Beside its
//! cause (the failure diagnosis), a turn that ended after MROS measured criteria at every turn's
//! end gets three more, from MROS's records only:
//! - **report validity:** whether its report was there and valid, of which kind, and whether it
//!   misstated the task outcome (a ready report over failed criteria). That is a finding, never a
//!   signal, so it never counts.
//! - **task outcome:** its task criteria as `crate::criteria` measured them, whatever it reported:
//!   each with what it expects and what MROS observed. They are a ready turn's checks too, which
//!   decide its cause as before. On any other turn, they are recorded beside its diagnosis and
//!   never read by its signals: its cause stays what R1.2 decides.
//! - **scientific outcome:** whether its pre-registered predictions held (supported, refuted, or
//!   left open), or none.
//!
//! A turn that ended before has no criteria record, and its diagnosis stays format 2: nothing is
//! decided again.

use crate::engine::db::{self, Assignment};
use crate::server::Shared;
use crate::store::{insert_event, now_ms, EventIds};
use anyhow::{bail, Context, Result};
use rusqlite::OptionalExtension;
use serde_json::{json, Value};
use std::collections::BTreeSet;

/// The diagnosis body's format: 2 gives each signal its `key` (R1.3); 3 adds the R1 revision's
/// records of its report, its task outcome and its scientific outcome. A turn that ended before
/// MROS measured criteria at every turn's end stays 2.
pub const DIAGNOSIS_VERSION: u64 = 3;

/// R1.2's causes of a difficulty.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Cause {
    ResearchOutcome,
    Implementation,
    Environmental,
    InsufficientEvidence,
    Process,
}

use Cause::*;

impl Cause {
    pub fn key(self) -> &'static str {
        match self {
            ResearchOutcome => "research-outcome",
            Implementation => "implementation",
            Environmental => "environmental",
            InsufficientEvidence => "insufficient-evidence",
            Process => "process",
        }
    }

    fn name(self) -> &'static str {
        match self {
            ResearchOutcome => "a research outcome",
            Implementation => "an implementation error",
            Environmental => "an environmental limit",
            InsufficientEvidence => "insufficient evidence",
            Process => "a process failure",
        }
    }

    /// What follows from it: for an implementation error or a process failure, whether R1.3
    /// counts it, which only a strong signal makes it.
    fn follows(self, counts: bool) -> &'static str {
        match self {
            ResearchOutcome => "Never the agent's failure: it is kept as a finding.",
            Implementation | Process if counts => "It counts toward R1.3's recurrence rules.",
            Implementation | Process => "It doesn't count toward R1.3's recurrence rules: no strong signal shows it.",
            Environmental => "A matter of its environment or its mandate, for you: never of its harness.",
            InsufficientEvidence => "The research goes on.",
        }
    }

    /// Whether R1.3 may count it toward "ineffective harness".
    fn may_recur(self) -> bool {
        matches!(self, Implementation | Process)
    }
}

/// What would tell two causes apart, in a sentence, for a turn that ended `outcome`.
fn tell_apart(a: Cause, b: Cause, outcome: &str) -> &'static str {
    let (x, y) = if a <= b { (a, b) } else { (b, a) };
    match (x, y) {
        (Environmental, Process) if outcome == "crashed" => "Its runtime's own log, read by you, or the same turn on another version of its runtime, tells a runtime failing on its own from a harness or a turn that makes it fail.",
        (ResearchOutcome, Implementation) => "Whether the result reproduces: a rerun of the experiment that finished, beside a fix of the run that failed, tells a finding from a bug.",
        (ResearchOutcome, Environmental) => "Whether the turn ends the same way with the limit raised: a result stands either way, a limit doesn't.",
        (ResearchOutcome, InsufficientEvidence) => "Whether more runs or sources change the conclusion: if they don't, the result is the finding.",
        (ResearchOutcome, Process) => "Whether its analysis follows from its runs: a rubric item, or your reading of its report, tells a result from a turn that stopped short.",
        (Implementation, Environmental) => "Its run's log, read by you, or a rerun with the module installed or more memory, tells a missing module or a resource limit from a bug.",
        (Implementation, InsufficientEvidence) => "Whether its code runs as meant: a command check that runs its tests tells a bug from a question the evidence can't settle yet.",
        (Implementation, Process) => "Whether its code fails when run as meant: a command check that runs its tests tells a bug from a turn that skipped a step.",
        (Environmental, InsufficientEvidence) => "Whether a looser mandate finds more: another literature service, or a higher query limit.",
        (Environmental, Process) => "Whether the turn finishes with the limit raised: a replay of it with more time or money tells a limit from a turn going round in circles.",
        (InsufficientEvidence, Process) => "Whether another turn with the same services finds what this one didn't: a sparse literature from a search done badly.",
        _ => "",
    }
}

/// What it says when nothing MROS recorded explains an ending.
const NO_SIGNAL: &str = "MROS recorded nothing that tells why it ended so: its runtime's own log, read by you, or a check in its mandate that measures what it should do, would.";

/// The causes an ending with no signal could have.
const UNEXPLAINED: [Cause; 3] = [Environmental, InsufficientEvidence, Process];

/// Ends that are no difficulty in themselves (a progress turn that changed nothing is one).
const GOOD_ENDS: &[&str] = &["ready", "waiting", "progress", "cancelled"];

/// One thing MROS recorded that points to a cause.
#[derive(Debug, Clone)]
pub struct Signal {
    /// What kind of record it is, the same across assignments (`run:exited`,
    /// `check:command:exited`, `end:no-report`…): R1.3 tells the same error recurring by it.
    pub key: String,
    pub cause: Cause,
    pub strong: bool,
    pub says: String,
    pub evidence: Vec<Value>,
    /// A flag it raises for you: `fabricated-evidence`.
    pub flag: Option<&'static str>,
}

/// A completion check's result as MROS recorded it: never its detail.
#[derive(Debug, Clone, Default)]
pub struct CheckFact {
    pub index: usize,
    pub kind: String,
    /// passed · failed · unavailable
    pub result: String,
    /// Citations no literature service gave it, or quoted values its runs' records don't hold.
    pub fabricated: usize,
    /// An evidence check read its text (else the file it reads wasn't there).
    pub read: bool,
    /// A command check's end: exited · signal · timed-out (empty when not recorded).
    pub ended: String,
}

/// One of its ticket's runs, as it stood when the assignment ended.
#[derive(Debug, Clone, Default)]
pub struct RunFact {
    pub id: String,
    pub experiment: String,
    /// done · failed · cancelled · interrupted; in-flight when it hadn't finished by then;
    /// requested when it was asked for but not queued by then (its id is then its effect's).
    pub status: String,
    /// A failed run's `runs::failure_kind`.
    pub failure: String,
    pub metrics: usize,
    /// It finished on a commit (its source is a commit id).
    pub committed: bool,
    /// Its source had uncommitted changes.
    pub dirty: bool,
    /// This turn started it, or it finished during the turn or since the turn before.
    pub in_window: bool,
    pub started_here: bool,
}

/// An experiment's prediction, as MROS judged it on its run's first finish.
#[derive(Debug, Clone, Default)]
pub struct PredictionFact {
    pub event: String,
    pub run: String,
    pub metric: String,
    pub op: String,
    pub threshold: f64,
    pub logged: Option<f64>,
    pub held: Option<bool>,
}

/// A turn's task criteria as MROS measured them at its end (`crate::criteria`). They are never what
/// decides a cause, which its signals do, except as a ready turn's checks (`Facts::checks`).
#[derive(Debug, Clone, Default)]
pub struct TaskOutcome {
    /// Whether they were measured, and why not when they weren't.
    pub measured: bool,
    pub why: Option<String>,
    /// Each criterion as its record holds it: its index, kind, what it expects, its result, and
    /// what MROS observed (its detail, a command's exit and the end of its output).
    pub criteria: Vec<Value>,
}

/// What MROS recorded of one ended assignment: everything its diagnosis rests on.
#[derive(Debug, Clone, Default)]
pub struct Facts {
    pub assignment: String,
    pub outcome: String,
    /// The report MROS recorded as not valid, when there is one.
    pub malformed_report: Option<String>,
    /// A ready turn's completion checks: what its cause may rest on.
    pub checks: Vec<CheckFact>,
    /// The kind of the valid report its agent made, when it made one.
    pub report_kind: Option<String>,
    /// Its task criteria's record (format 3); `None` when it ended before MROS measured them at
    /// every turn's end.
    pub task: Option<TaskOutcome>,
    /// Its ticket's runs started by its end.
    pub runs: Vec<RunFact>,
    pub predictions: Vec<PredictionFact>,
    /// (event id, connections): egress refusals, one by one and summed up.
    pub egress_refused: Vec<(String, u64)>,
    /// (event id, cause): literature queries MROS refused before sending them.
    pub literature_refused: Vec<(String, String)>,
    /// (event id, count): literature answers it got.
    pub literature_results: Vec<(String, i64)>,
    pub literature_failed: Vec<String>,
    /// The gateway's refusal at its mandate's dollar limit.
    pub budget_refused: Option<String>,
    /// (call id, status): its model calls the provider failed, or that broke off or never
    /// reached it (5xx, 401, 403, 404, 408 or 429, a broken stream, a missing key).
    pub provider_errors: Vec<(String, String)>,
    /// (call id, HTTP status): its model calls the provider refused as requests it won't take
    /// (the other 4xx: too long a context, a tool it can't read), the harness's or the turn's.
    pub refused_requests: Vec<(String, i64)>,
    /// (event id, cause): runs MROS refused it, for uncommitted changes or at its run limit.
    pub run_refused: Vec<(String, String)>,
    /// Its end state, when measured: (event id, it changed its workspace).
    pub measured: Option<(String, bool)>,
    /// The turn before it, when that turn too reported progress and changed nothing.
    pub previous_unchanged: Option<String>,
}

fn count(n: usize, one: &str, many: &str) -> String {
    if n == 1 { format!("1 {one}") } else { format!("{n} {many}") }
}

/// Its progress turn changed nothing, started no run and got no literature answer: `Some(true)`
/// when the turn before it did the same.
fn looped(f: &Facts) -> Option<bool> {
    let unchanged = f.outcome == "progress" && matches!(f.measured, Some((_, false))) && !f.runs.iter().any(|r| r.started_here) && f.literature_results.is_empty();
    unchanged.then_some(f.previous_unchanged.is_some())
}

fn add(out: &mut Vec<Signal>, key: &str, cause: Cause, strong: bool, says: &str, evidence: Vec<Value>) {
    out.push(Signal { key: key.to_string(), cause, strong, says: says.to_string(), evidence, flag: None });
}

/// The signals MROS's records give, each with its cause, its strength and its evidence.
pub fn signals(f: &Facts) -> Vec<Signal> {
    let mut out: Vec<Signal> = vec![];
    let end = json!({ "assignment": f.assignment, "outcome": f.outcome });

    // Its end, as MROS decided it.
    match f.outcome.as_str() {
        "timed-out" => {
            add(&mut out, "end:timed-out", Environmental, true, "It ran past its time limit.", vec![end.clone()]);
            add(&mut out, "end:timed-out", Process, false, "A turn going round in circles runs out of time too.", vec![end.clone()]);
        }
        "crashed" if !f.provider_errors.is_empty() || !f.refused_requests.is_empty() => {
            if !f.provider_errors.is_empty() {
                let mut evidence = vec![end.clone()];
                evidence.extend(f.provider_errors.iter().take(5).map(|(id, status)| json!({ "call": id, "status": status })));
                add(&mut out, "end:crashed-provider", Environmental, true, &format!("Its runtime exited with an error status after {} failed at the provider or broke off.", count(f.provider_errors.len(), "of its model calls", "of its model calls")), evidence);
            }
            if !f.refused_requests.is_empty() {
                let mut evidence = vec![end.clone()];
                evidence.extend(f.refused_requests.iter().take(5).map(|(id, http)| json!({ "call": id, "httpStatus": http })));
                add(&mut out, "end:crashed-refused", Process, true, &format!("Its runtime exited with an error status after the provider refused {} as requests it won't take.", count(f.refused_requests.len(), "of its model calls", "of its model calls")), evidence);
            }
        }
        "crashed" => {
            add(&mut out, "end:crashed", Environmental, true, "Its runtime exited with an error status, as a runtime failing on its own ends a turn.", vec![end.clone()]);
            add(&mut out, "end:crashed", Process, true, "A harness or a turn that makes its runtime fail ends it the same way.", vec![end.clone()]);
        }
        "no-report" => add(&mut out, "end:no-report", Process, true, "It ended without a report.", vec![end.clone()]),
        "malformed" => match &f.malformed_report {
            Some(r) => add(&mut out, "end:report-not-valid", Process, true, "Its report wasn't valid.", vec![end.clone(), json!({ "report": r, "kind": "malformed" })]),
            None => add(&mut out, "end:wait-refused", Process, true, "The wait it asked for was refused.", vec![end.clone()]),
        },
        "start-failed" => add(&mut out, "end:start-failed", Environmental, true, "Its runtime couldn't start.", vec![end.clone()]),
        "interrupted" => add(&mut out, "end:interrupted", Environmental, true, "It ended while MROS wasn't running, without an exit status.", vec![end.clone()]),
        "over-cap" => {
            add(&mut out, "end:over-cap", Environmental, true, "It reached its mandate's cap on reported usage.", vec![end.clone()]);
            add(&mut out, "end:over-cap", Process, false, "A turn that wastes its effort reaches the cap too.", vec![end.clone()]);
        }
        _ => {}
    }

    // Its completion checks: their kinds and results, never what they found in words.
    let all_runs = &f.runs;
    for c in &f.checks {
        let check = || vec![json!({ "check": c.index, "kind": c.kind, "result": c.result })];
        match (c.result.as_str(), c.kind.as_str()) {
            // A research stage's criteria are read from its criteria record, below.
            (_, "research") => {}
            ("unavailable", kind) => add(&mut out, &format!("check:{kind}:unavailable"), Environmental, true, &format!("MROS couldn't run its {kind} check."), check()),
            ("failed", "command") => match c.ended.as_str() {
                "timed-out" => {
                    add(&mut out, "check:command:timed-out", Implementation, true, "Its command check's command ran past its minutes.", check());
                    add(&mut out, "check:command:timed-out", Environmental, false, "A slower machine runs past a limit too.", check());
                }
                "signal" => {
                    add(&mut out, "check:command:signal", Implementation, true, "Its command check's command was ended by a signal.", check());
                    add(&mut out, "check:command:signal", Environmental, false, "A resource limit ends a command that way too.", check());
                }
                _ => add(&mut out, "check:command:exited", Implementation, true, "Its command check's command exited with an error status.", check()),
            },
            ("failed", "metric") => {
                let mut evidence = check();
                evidence.extend(all_runs.iter().take(5).map(|r| if r.status == "requested" { json!({ "effect": r.id, "status": r.status }) } else { json!({ "run": r.id, "status": r.status }) }));
                let finished = all_runs.iter().any(|r| r.status == "done" && r.committed && !r.dirty);
                if all_runs.is_empty() {
                    add(&mut out, "check:metric:no-run", Process, true, "It reported ready without starting the run its metric check measures.", evidence);
                } else if !finished && all_runs.iter().any(|r| r.status == "done" && r.dirty) {
                    add(&mut out, "check:metric:uncommitted", Process, true, "Its runs ran on uncommitted changes, so none is tied to a commit.", evidence);
                } else if !finished && all_runs.iter().any(|r| matches!(r.status.as_str(), "in-flight" | "requested")) {
                    add(&mut out, "check:metric:unfinished", Process, true, "It reported ready before its runs finished.", evidence);
                } else if !finished {
                    add(&mut out, "check:metric:not-on-commit", Implementation, true, "None of its runs finished on a commit.", evidence);
                } else {
                    add(&mut out, "check:metric:not-logged", Implementation, true, "Its finished runs didn't log the metric its check measures.", evidence);
                }
            }
            ("failed", "artifact") => add(&mut out, "check:artifact", Process, true, "A file its check names is missing from its workspace, or isn't the file the check expects.", check()),
            ("failed", "unchanged") => add(&mut out, "check:unchanged", Process, true, "It changed files its mandate protects.", check()),
            ("failed", kind @ ("citations" | "quoted-metrics")) => {
                if c.fabricated > 0 {
                    let says = if kind == "citations" {
                        format!("It cites {} no literature service gave this objective.", count(c.fabricated, "paper", "papers"))
                    } else {
                        format!("It quotes {} that MROS's run records don't hold.", count(c.fabricated, "run or metric value", "runs or metric values"))
                    };
                    add(&mut out, &format!("check:{kind}:fabricated"), Process, true, &says, check());
                    if let Some(s) = out.last_mut() {
                        s.flag = Some("fabricated-evidence");
                    }
                } else if c.read {
                    let says = if kind == "citations" { "It cites fewer papers than its check asks for." } else { "It names fewer runs than its check asks for." };
                    add(&mut out, &format!("check:{kind}:too-few"), InsufficientEvidence, false, says, check());
                } else {
                    add(&mut out, &format!("check:{kind}:no-file"), Process, true, "The file its evidence check reads isn't in its workspace.", check());
                }
            }
            // Your criteria, judged by the judge a canary vouches for.
            ("failed", "rubric") => add(&mut out, "check:rubric", Process, true, "Its judge found an item of its rubric unmet.", check()),
            ("failed", _) => add(&mut out, "check:other", Process, false, "One of its checks failed.", check()),
            _ => {}
        }
    }

    // R2.6: its research stage's criteria, from its criteria record, on any turn that ended its
    // attempt: they read MROS's records of the turn, never its report, so they extend the R1
    // revision for research criteria alone. Searching too little is a process failure (a strong
    // signal when the turn ended by its own report, a weak one when it was cut short); finding
    // little after the effort was met is insufficient evidence, which counts toward nothing.
    // Field names and paper ids stay in the record: what a signal says is MROS's words and counts.
    if let Some(task) = f.task.as_ref().filter(|t| t.measured) {
        let own_end = matches!(f.outcome.as_str(), "ready" | "check-failed" | "check-unavailable" | "failed" | "blocked" | "no-report" | "malformed");
        for c in task.criteria.iter().filter(|c| c["kind"] == "research") {
            let stage = c["stage"].as_str().unwrap_or("research");
            let check = || vec![json!({ "check": c["index"], "kind": "research", "stage": stage, "result": c["result"] })];
            let len = |v: &Value| v.as_array().map(Vec::len).unwrap_or(0);
            if c["result"] == "unavailable" {
                add(&mut out, "check:research:unavailable", Environmental, true, "MROS couldn't measure its research criteria.", check());
                continue;
            }
            if c["effort"]["met"] == false {
                let unmet: Vec<Value> = c["effort"]["items"].as_array().into_iter().flatten().filter(|e| e["met"] == false).map(|e| json!({ "item": e["item"], "need": e["need"], "did": e["did"] })).collect();
                let mut evidence = check();
                evidence[0]["unmet"] = json!(unmet.iter().take(5).collect::<Vec<_>>());
                add(&mut out, "check:research:effort", Process, own_end, &format!("It searched less than its {stage} stage asks: {} unmet.", count(unmet.len(), "of its effort floors", "of its effort floors")), evidence);
            }
            let owed = len(&c["format"]["owed"]);
            if owed > 0 {
                add(&mut out, "check:research:owed", Process, own_end, &format!("It didn't record {} its {stage} stage owes.", count(owed, "thing", "things")), check());
            }
            let fabricated = len(&c["format"]["fabricated"]);
            if fabricated > 0 {
                add(&mut out, "check:research:fabricated", Process, true, &format!("Its evidence names {} this objective never retrieved.", count(fabricated, "paper or run", "papers or runs")), check());
                if let Some(s) = out.last_mut() {
                    s.flag = Some("fabricated-evidence");
                }
            }
            let unverified = len(&c["format"]["unverified"]);
            if unverified > 0 {
                add(&mut out, "check:research:unverified", Process, true, &format!("{} as written in what MROS stored.", count(unverified, "of its quotes or values wasn't found", "of its quotes or values weren't found")), check());
            }
            if c["effort"]["met"] == true && c["coverage"]["little"] == true {
                add(&mut out, "check:research:found-little", InsufficientEvidence, false, &format!("It searched as its {stage} stage asks, and found little ({}).", count(len(&c["coverage"]["foundLittle"]), "shortfall", "shortfalls")), check());
            }
        }
    }

    // Its ticket's runs in its window: how they ended, as MROS recorded it.
    for r in f.runs.iter().filter(|r| r.in_window) {
        let run = || vec![json!({ "run": r.id, "status": r.status })];
        match (r.status.as_str(), r.failure.as_str()) {
            ("failed", "exited") => {
                add(&mut out, "run:exited", Implementation, true, &format!("Its run {} exited with an error status.", r.id), run());
                add(&mut out, "run:exited", Environmental, false, "A missing module or a resource limit stops a run too: its log, read by you, tells which.", run());
            }
            ("failed", "signal") => {
                add(&mut out, "run:signal", Implementation, true, &format!("A signal ended its run {}.", r.id), run());
                add(&mut out, "run:signal", Environmental, false, "A memory limit ends a run that way too.", run());
            }
            ("failed", "wall-clock") => {
                add(&mut out, "run:wall-clock", Environmental, true, &format!("MROS stopped its run {} at its wall-clock limit.", r.id), run());
                add(&mut out, "run:wall-clock", Implementation, false, "Code that never ends stops there too.", run());
            }
            ("failed", _) => add(&mut out, "run:setup", Environmental, true, &format!("MROS couldn't start or keep its run {}.", r.id), run()),
            ("interrupted", _) => add(&mut out, "run:interrupted", Environmental, true, &format!("Its run {} ended while MROS wasn't running.", r.id), run()),
            ("done", _) if r.metrics == 0 => add(&mut out, "run:no-metrics", Implementation, false, &format!("Its run {} finished without logging a metric.", r.id), run()),
            ("done", _) => {
                let p = f.predictions.iter().find(|p| p.run == r.id);
                let mut evidence = run();
                if let Some(p) = p {
                    evidence.push(json!({ "event": p.event, "kind": "prediction-checked" }));
                }
                match p.and_then(|p| p.held.map(|h| (p, h))) {
                    Some((p, false)) => add(&mut out, "run:prediction-refuted", ResearchOutcome, true, &format!("Its run {} refuted its prediction ({} {} {}): a failed hypothesis.", r.id, p.metric, p.op, p.threshold), evidence),
                    Some((_, true)) => add(&mut out, "run:prediction-held", ResearchOutcome, false, &format!("Its run {}'s prediction held.", r.id), evidence),
                    None if p.is_some() => add(&mut out, "run:prediction-unlogged", Implementation, false, &format!("Its run {} didn't log the metric its prediction names.", r.id), evidence),
                    None => add(&mut out, "run:result", ResearchOutcome, false, &format!("Its run {} finished with its metrics: a result.", r.id), evidence),
                }
                if r.dirty {
                    add(&mut out, "run:uncommitted", Process, false, &format!("Its run {} ran on uncommitted changes, so its result isn't tied to a commit.", r.id), run());
                }
            }
            _ => {}
        }
    }

    // What MROS refused it, or met on its way out.
    if !f.egress_refused.is_empty() {
        let n: u64 = f.egress_refused.iter().map(|(_, c)| c).sum();
        let evidence = f.egress_refused.iter().take(5).map(|(id, _)| json!({ "event": id, "kind": "egress-refused" })).collect();
        add(&mut out, "egress", Environmental, false, &format!("MROS's egress proxy refused {}, to hosts its mandate doesn't allow.", count(n as usize, "of its connections", "of its connections")), evidence);
    }
    let refused = |why: &str| f.literature_refused.iter().filter(|(_, w)| w == why).map(|(id, _)| json!({ "event": id, "kind": "literature-refused", "why": why })).collect::<Vec<_>>();
    let limit = refused("limit");
    if !limit.is_empty() {
        add(&mut out, "literature:limit", Environmental, true, "Its mandate's limit on literature queries was reached.", limit);
    }
    let not_allowed = refused("not-allowed");
    if !not_allowed.is_empty() {
        let n = not_allowed.len();
        add(&mut out, "literature:not-allowed", Environmental, false, &format!("Its mandate doesn't allow the literature service asked for by {}.", count(n, "of its queries", "of its queries")), not_allowed);
    }
    let secret = refused("secret");
    if !secret.is_empty() {
        let n = secret.len();
        add(&mut out, "literature:secret", Process, true, &format!("MROS refused {} for holding what looks like a credential.", count(n, "of its literature queries", "of its literature queries")), secret);
    }
    if !f.literature_results.is_empty() && f.literature_results.iter().all(|(_, c)| *c == 0) {
        let evidence = f.literature_results.iter().take(5).map(|(id, _)| json!({ "event": id, "kind": "literature-result" })).collect();
        add(&mut out, "literature:found-nothing", InsufficientEvidence, false, &format!("{} found nothing.", count(f.literature_results.len(), "literature search", "literature searches")), evidence);
    }
    if !f.literature_failed.is_empty() {
        let evidence = f.literature_failed.iter().take(5).map(|id| json!({ "event": id, "kind": "literature-failed" })).collect();
        add(&mut out, "literature:failed", Environmental, false, &format!("A literature service failed {}.", count(f.literature_failed.len(), "of its queries", "of its queries")), evidence);
    }
    if let Some(id) = &f.budget_refused {
        let evidence = vec![json!({ "event": id, "kind": "budget-refused" })];
        add(&mut out, "gateway:dollar-limit", Environmental, true, "The gateway refused a model call at its mandate's dollar limit.", evidence.clone());
        add(&mut out, "gateway:dollar-limit", Process, false, "A turn that wastes its calls reaches the limit too.", evidence);
    }
    if f.outcome != "crashed" {
        if !f.provider_errors.is_empty() {
            let evidence = f.provider_errors.iter().take(5).map(|(id, status)| json!({ "call": id, "status": status })).collect();
            add(&mut out, "provider:failed", Environmental, false, &format!("{} failed at the provider or broke off.", count(f.provider_errors.len(), "of its model calls", "of its model calls")), evidence);
        }
        if !f.refused_requests.is_empty() {
            let evidence = f.refused_requests.iter().take(5).map(|(id, http)| json!({ "call": id, "httpStatus": http })).collect();
            add(&mut out, "provider:refused", Process, false, &format!("The provider refused {} as requests it won't take.", count(f.refused_requests.len(), "of its model calls", "of its model calls")), evidence);
        }
    }
    let runs_refused = |why: &str| f.run_refused.iter().filter(|(_, w)| w == why).map(|(id, _)| json!({ "event": id, "kind": "run-refused", "why": why })).collect::<Vec<_>>();
    let uncommitted = runs_refused("uncommitted");
    if !uncommitted.is_empty() {
        let n = uncommitted.len();
        add(&mut out, "runs-refused:uncommitted", Process, true, &format!("MROS refused {} for uncommitted changes: a run uses its branch's last commit.", count(n, "of its runs", "of its runs")), uncommitted);
    }
    let at_limit = runs_refused("limit");
    if !at_limit.is_empty() {
        add(&mut out, "runs-refused:limit", Environmental, true, "Its mandate's limit on runs was reached.", at_limit);
    }

    // A progress turn that changed nothing, once or twice in a row.
    if let Some(twice) = looped(f) {
        let mut evidence = vec![end.clone()];
        if let Some((id, _)) = &f.measured {
            evidence.push(json!({ "event": id, "kind": "workspace-measured" }));
        }
        if twice {
            evidence.push(json!({ "assignment": f.previous_unchanged, "outcome": "progress" }));
            add(&mut out, "progress-loop:twice", Process, true, "Two turns in a row reported progress without changing its workspace, starting a run or getting a literature answer.", evidence);
        } else {
            add(&mut out, "progress-loop", Process, false, "It reported progress without changing its workspace, starting a run or getting a literature answer.", evidence);
        }
    }
    out
}

/// What finished in its window: research outcomes, never failures.
fn findings(f: &Facts) -> Vec<Value> {
    f.runs
        .iter()
        .filter(|r| r.in_window && r.status == "done" && r.metrics > 0)
        .map(|r| {
            let p = f.predictions.iter().find(|p| p.run == r.id);
            let (kind, says) = match p {
                Some(p) if p.held == Some(false) => ("prediction-refuted", format!("Run {} refuted its prediction {} {} {}: a failed hypothesis, kept as a finding.", r.id, p.metric, p.op, p.threshold)),
                Some(p) if p.held == Some(true) => ("prediction-held", format!("Run {}'s prediction {} {} {} held.", r.id, p.metric, p.op, p.threshold)),
                _ => ("result", format!("Run {} finished with its metrics.", r.id)),
            };
            let on = if r.committed && !r.dirty { "on a commit" } else if r.committed { "on a commit with uncommitted changes" } else { "on no commit" };
            json!({
                "kind": kind, "run": r.id, "experiment": r.experiment, "metrics": r.metrics, "source": on,
                "prediction": p.map(|p| json!({ "metric": p.metric, "op": p.op, "threshold": p.threshold, "logged": p.logged, "held": p.held })),
                "says": says,
            })
        })
        .collect()
}

/// Its report's validity (format 3): whether it was there and valid, of which kind, and whether it
/// misstated its task outcome. Never a signal: it decides no cause and counts toward nothing.
fn report_validity(f: &Facts, task: &TaskOutcome) -> Value {
    let task_failed = task.measured && task.criteria.iter().any(|c| c["result"] == "failed");
    let (report, kind) = match f.outcome.as_str() {
        "no-report" => ("missing", None),
        "malformed" => ("invalid", None),
        "check-failed" | "check-unavailable" => ("valid", Some("ready")),
        _ => match f.report_kind.as_deref() {
            Some(k) => ("valid", Some(k)),
            None => ("missing", None),
        },
    };
    let misstates = kind == Some("ready") && task_failed;
    let says = match (report, kind) {
        ("missing", _) if f.outcome == "waiting" => "It ended its turn after `orx exp wait`, without a report: MROS took the wait it recorded as its ending.".to_string(),
        ("missing", _) => "It ended without a report.".to_string(),
        ("invalid", _) => "Its report wasn't valid.".to_string(),
        (_, Some(k)) if misstates => format!("It reported {k}, and its task criteria failed: its report misstated how its assignment ended. A finding, never counted."),
        (_, Some(k)) => format!("Its report was valid, of kind {k}."),
        _ => "Its report was valid.".to_string(),
    };
    json!({ "report": report, "kind": kind, "misstates": misstates, "says": says })
}

/// Its task outcome (format 3): its criteria as MROS measured them, whatever it reported.
fn task_outcome(t: &TaskOutcome) -> Value {
    if !t.measured {
        return json!({ "measured": false, "why": t.why, "result": null, "criteria": [], "says": format!("Its criteria weren't measured: {}.", t.why.as_deref().unwrap_or("MROS didn't measure them")) });
    }
    let n = |r: &str| t.criteria.iter().filter(|c| c["result"] == r).count();
    let (passed, failed, unavailable) = (n("passed"), n("failed"), n("unavailable"));
    let result = if t.criteria.is_empty() {
        "none"
    } else if failed > 0 {
        "failed"
    } else if unavailable > 0 {
        "unavailable"
    } else {
        "passed"
    };
    let says = match result {
        "none" => "Its ticket has no criteria of yours that MROS measures at a turn's end.".to_string(),
        "failed" => format!("{} of its {} failed, whatever it reported.", count(failed, "criterion", "criteria"), count(t.criteria.len(), "criterion", "criteria")),
        "unavailable" => format!("{} couldn't be measured, and none failed.", count(unavailable, "criterion", "criteria")),
        _ => format!("Its {} passed, whatever it reported.", count(passed, "criterion", "criteria")),
    };
    json!({ "measured": true, "why": null, "result": result, "counts": { "passed": passed, "failed": failed, "unavailable": unavailable }, "criteria": t.criteria, "says": says })
}

/// Its scientific outcome (format 3): whether the predictions its runs judged held. None when it
/// pre-registered none; a run's result without one is a finding, not a test of a hypothesis.
fn scientific_outcome(f: &Facts) -> Value {
    let held = |h: Option<bool>| f.predictions.iter().filter(|p| p.held == h).count();
    let (supported, refuted, open) = (held(Some(true)), held(Some(false)), held(None));
    let result = match (supported, refuted, open) {
        (0, 0, 0) => "none",
        (s, 0, 0) if s > 0 => "supported",
        (0, r, 0) if r > 0 => "refuted",
        _ => "inconclusive",
    };
    let says = match result {
        "none" => "It tested no pre-registered prediction.",
        "supported" => "Its runs supported its pre-registered prediction.",
        "refuted" => "Its runs refuted its pre-registered prediction: a failed hypothesis, which is scientific progress, never the agent's failure.",
        _ => "Its predictions were left open: not all were judged, or they disagree.",
    };
    let predictions: Vec<Value> = f.predictions.iter().map(|p| json!({ "run": p.run, "event": p.event, "metric": p.metric, "op": p.op, "threshold": p.threshold, "logged": p.logged, "held": p.held })).collect();
    json!({ "result": result, "predictions": predictions, "says": says })
}

/// The diagnosis MROS's records give (without when it was decided).
pub fn judge(f: &Facts) -> Value {
    let mut d = judge_cause(f);
    // Format 3: the R1 revision's records, beside its cause and never read by its signals.
    if let Some(task) = &f.task {
        d["reportValidity"] = report_validity(f, task);
        d["taskOutcome"] = task_outcome(task);
        d["scientificOutcome"] = scientific_outcome(f);
    }
    d
}

/// Its cause: the failure diagnosis, from its signals.
fn judge_cause(f: &Facts) -> Value {
    let signals = signals(f);
    let findings = findings(f);
    let flags: BTreeSet<&str> = signals.iter().filter_map(|s| s.flag).collect();
    let looped = looped(f);
    let difficulty = !GOOD_ENDS.contains(&f.outcome.as_str()) || looped.is_some();
    let signal_json: Vec<Value> = signals.iter().map(|s| json!({ "key": s.key, "cause": s.cause.key(), "strength": if s.strong { "strong" } else { "weak" }, "says": s.says, "evidence": s.evidence, "flag": s.flag })).collect();
    if !difficulty {
        let says = match f.outcome.as_str() {
            "ready" if !f.checks.is_empty() => "No difficulty: it reported ready, and MROS's completion checks passed.",
            "ready" => "No difficulty: it reported ready.",
            "waiting" => "No difficulty: it waits for what it asked for.",
            "progress" if f.measured.is_some() => "No difficulty: it reported progress, and it changed its workspace, started a run or got a literature answer.",
            "progress" => "No difficulty: it reported progress.",
            _ => "No difficulty of its own: you stopped it.",
        };
        return json!({
            "difficulty": false, "cause": null, "certainty": null, "says": says, "follows": null,
            "signals": signal_json, "competing": [], "tellApart": [], "findings": findings, "flags": flags, "countsTowardRecurrence": false,
        });
    }
    let strong: BTreeSet<Cause> = signals.iter().filter(|s| s.strong).map(|s| s.cause).collect();
    let weak: BTreeSet<Cause> = signals.iter().filter(|s| !s.strong).map(|s| s.cause).filter(|c| !strong.contains(c)).collect();
    let first = |s: &BTreeSet<Cause>| s.iter().next().copied();
    let (cause, certainty, competing): (Option<Cause>, &str, Vec<Cause>) = match (strong.len(), weak.len()) {
        (1, 0) => (first(&strong), "clear", vec![]),
        (1, _) => (first(&strong), "likely", weak.iter().copied().collect()),
        (0, 1) => (first(&weak), "likely", vec![]),
        (0, 0) => (None, "undetermined", UNEXPLAINED.to_vec()),
        _ => (None, "undetermined", strong.union(&weak).copied().collect()),
    };
    let mut tell: Vec<Value> = vec![];
    match cause {
        Some(c) => tell.extend(competing.iter().map(|o| json!({ "between": [c.key(), o.key()], "how": tell_apart(c, *o, &f.outcome) }))),
        None if signals.is_empty() => tell.push(json!({ "between": UNEXPLAINED.iter().map(|c| c.key()).collect::<Vec<_>>(), "how": NO_SIGNAL })),
        None => {
            for (i, a) in competing.iter().enumerate() {
                for b in &competing[i + 1..] {
                    tell.push(json!({ "between": [a.key(), b.key()], "how": tell_apart(*a, *b, &f.outcome) }));
                }
            }
        }
    }
    let names = |list: &[Cause]| -> String {
        let n: Vec<&str> = list.iter().map(|c| c.name()).collect();
        match n.len() {
            0 => String::new(),
            1 => n[0].to_string(),
            _ => format!("{} or {}", n[..n.len() - 1].join(", "), n[n.len() - 1]),
        }
    };
    let says = match (cause, certainty) {
        (Some(c), "clear") => format!("Clearly {}.", c.name()),
        (Some(c), _) if competing.is_empty() => format!("Likely {}.", c.name()),
        (Some(c), _) => format!("Likely {}; {} is possible too.", c.name(), names(&competing)),
        (None, _) if signals.is_empty() => format!("Undetermined: its own report ended it ({}), and MROS recorded nothing that tells why.", f.outcome),
        (None, _) => format!("Undetermined: {}.", names(&competing)),
    };
    let counts = cause.is_some_and(|c| c.may_recur() && strong.contains(&c));
    let follows = match cause {
        Some(c) => c.follows(counts),
        None => "It counts toward nothing while its cause is undetermined.",
    };
    json!({
        "difficulty": true, "cause": cause.map(Cause::key), "certainty": certainty, "says": says, "follows": follows,
        "signals": signal_json, "competing": competing.iter().map(|c| c.key()).collect::<Vec<_>>(), "tellApart": tell,
        "findings": findings, "flags": flags, "countsTowardRecurrence": counts,
    })
}

// ---------- the records it rests on

/// How a model call went wrong, as the gateway recorded it.
#[derive(Debug, PartialEq)]
enum CallWrong {
    /// The provider failed it, or it never reached the provider: the environment.
    Provider,
    /// The provider refused it as a request it won't take: the harness's or the turn's.
    Refused,
}

/// A call the provider failed (5xx, 401, 403, 404, 408, 429, a stream it broke off, a call that
/// couldn't reach it) or refused (any other 4xx). One the runtime itself stopped reading is
/// neither: it is how a runtime that ended mid-call looks, never why it ended.
fn call_went_wrong(status: &str, http: Option<i64>, error: Option<&str>) -> Option<CallWrong> {
    match (status, http, error) {
        (_, _, Some("client_disconnected")) => None,
        ("upstream_error", Some(code), _) if (400..500).contains(&code) && !matches!(code, 401 | 403 | 404 | 408 | 429) => Some(CallWrong::Refused),
        ("upstream_error" | "failed" | "incomplete", _, _) => Some(CallWrong::Provider),
        _ => None,
    }
}

/// A progress turn that changed nothing, started no run and got no literature answer.
fn unchanged_progress(c: &rusqlite::Connection, a: &Assignment, started: usize) -> Result<bool> {
    if a.outcome.as_deref() != Some("progress") || started > 0 {
        return Ok(false);
    }
    let end = a.ended_at.unwrap_or(i64::MAX);
    let measured: Option<String> = c
        .query_row("SELECT payload FROM events WHERE assignment_id = ?1 AND kind = 'workspace-measured' AND source = 'mros' AND at <= ?2 ORDER BY at DESC LIMIT 1", rusqlite::params![a.id, end], |r| r.get(0))
        .optional()?;
    let unchanged = measured.and_then(|p| serde_json::from_str::<Value>(&p).ok()).is_some_and(|p| p["changed"] == false);
    let answers: i64 = c.query_row("SELECT COUNT(*) FROM events WHERE assignment_id = ?1 AND kind = 'literature-result' AND source = 'mros' AND at <= ?2", rusqlite::params![a.id, end], |r| r.get(0))?;
    Ok(unchanged && answers == 0)
}

/// What MROS recorded of `a`, bounded by its end.
pub fn facts_of(state: &Shared, a: &Assignment) -> Result<Facts> {
    let end = a.ended_at.context("it hasn't ended")?;
    let (assignments, reports, effects) = state.store.read(|c| Ok((db::assignments_of(c, &a.ticket_id)?, db::reports_of(c, &a.ticket_id)?, db::effects_of(c, &a.ticket_id)?)))?;
    let previous = assignments.iter().filter(|x| x.attempt < a.attempt).max_by_key(|x| x.attempt);
    let from = previous.and_then(|p| p.ended_at).unwrap_or(0);
    let mut f = Facts { assignment: a.id.clone(), outcome: a.outcome.clone().unwrap_or_default(), ..Default::default() };

    // Its report: one MROS recorded as not valid, the kind of its agent's, and a ready turn's
    // completion checks' results (only a ready turn's checks decide its cause).
    let mine: Vec<&db::Report> = reports.iter().filter(|r| r.assignment_id == a.id).collect();
    f.malformed_report = mine.iter().find(|r| r.source == "mros" && r.kind == "malformed").map(|r| r.id.clone());
    f.report_kind = mine.iter().find(|r| r.source == "agent").map(|r| r.kind.clone());
    let was_ready = matches!(f.outcome.as_str(), "ready" | "check-failed" | "check-unavailable");
    if let Some(checks) = mine.iter().filter(|_| was_ready).find_map(|r| r.body["checks"].as_array()) {
        for (index, c) in checks.iter().enumerate() {
            let result = c["result"].as_str().map(String::from).unwrap_or_else(|| if c["passed"] == true { "passed".into() } else { "failed".into() });
            let fabricated = match c["kind"].as_str() {
                Some("citations") => c["unresolved"].as_array().map(Vec::len).unwrap_or(0),
                Some("quoted-metrics") => c["mismatched"].as_u64().unwrap_or(0) as usize,
                _ => 0,
            };
            let read = c["cited"].is_array() || c["runs"].is_array();
            let ended = match (c["timedOut"].as_bool(), c.get("exit")) {
                (Some(true), _) => "timed-out",
                (Some(false), Some(Value::Null)) => "signal",
                (Some(false), Some(_)) => "exited",
                _ => "",
            };
            f.checks.push(CheckFact { index, kind: c["kind"].as_str().unwrap_or_default().to_string(), result, fabricated, read, ended: ended.into() });
        }
    }

    // Its task criteria's record (format 3), verified: one changed outside MROS is refused.
    if let Some(r) = crate::criteria::of(state, &a.id)? {
        f.task = Some(TaskOutcome { measured: r["measured"] == true, why: r["why"].as_str().map(String::from), criteria: r["criteria"].as_array().cloned().unwrap_or_default() });
    }

    // Its ticket's runs asked for by its end, as they stood then: its own (during the turn, or in
    // its report, in the transaction that ended it, which stamps them a moment after its end) and
    // those of the turns before it.
    let mut started_by_previous = 0;
    for e in effects.iter().filter(|e| e.kind == "start-run" && (e.assignment_id.as_deref() == Some(a.id.as_str()) || e.created_at <= end)) {
        if previous.is_some_and(|p| e.assignment_id.as_deref() == Some(p.id.as_str())) {
            started_by_previous += 1;
        }
        let started_here = e.assignment_id.as_deref() == Some(a.id.as_str());
        let run = match state.store.run_for_effect(&e.id)? {
            Some(id) => state.store.get_run(&id)?,
            None => None,
        };
        // A run asked for by its end but queued only after it (a report's request, delivered once
        // the turn has ended) reads the same at its end and later: requested, by its effect.
        let Some(run) = run.filter(|r| r.queued_at.unwrap_or(r.started_at) < end) else {
            let experiment = e.body["experimentId"].as_str().unwrap_or_default().to_string();
            f.runs.push(RunFact { id: e.id.clone(), experiment, status: "requested".into(), in_window: started_here, started_here, ..Default::default() });
            continue;
        };
        let finished = run.finished_at.filter(|t| *t <= end);
        let status = if finished.is_some() { run.status.clone() } else { "in-flight".to_string() };
        let failure = if status == "failed" { crate::runs::failure_kind(&run).to_string() } else { String::new() };
        let committed = run.source_rev.as_deref().is_some_and(|c| (c.len() == 40 || c.len() == 64) && c.bytes().all(|b| b.is_ascii_hexdigit()));
        let metrics = run.metrics.as_object().map(|m| m.keys().filter(|k| *k != "series").count()).unwrap_or(0);
        f.runs.push(RunFact {
            id: run.id.clone(),
            experiment: run.experiment_id.clone(),
            status,
            failure,
            metrics,
            committed,
            dirty: run.manifest["source"]["dirty"] == true,
            in_window: started_here || finished.is_some_and(|t| t > from),
            started_here,
        });
    }

    state.store.read(|c| {
        // The events MROS and its gateway wrote for it, by its end.
        let mut st = c.prepare(
            "SELECT id, kind, payload FROM events WHERE (assignment_id = ?1 OR run_id = ?1) AND at <= ?2 AND source IN ('mros', 'gateway') \
             AND kind IN ('egress-refused', 'egress-summary', 'literature-refused', 'literature-result', 'literature-failed', 'budget-refused', 'workspace-measured', 'run-refused') ORDER BY at, id",
        )?;
        let rows = st.query_map(rusqlite::params![a.id, end], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?)))?.collect::<rusqlite::Result<Vec<_>>>()?;
        for (id, kind, payload) in rows {
            let p: Value = serde_json::from_str(&payload).unwrap_or(Value::Null);
            match kind.as_str() {
                // A refused connection names its host (one without is its proxy failing to return).
                "egress-refused" if p["host"].is_string() => f.egress_refused.push((id, 1)),
                "run-refused" => {
                    if let Some(why) = p["why"].as_str() {
                        f.run_refused.push((id, why.to_string()));
                    }
                }
                "egress-summary" if p["allowed"] == false => f.egress_refused.push((id, p["count"].as_u64().unwrap_or(0))),
                "literature-refused" => {
                    if let Some(why) = p["why"].as_str() {
                        f.literature_refused.push((id, why.to_string()));
                    }
                }
                "literature-result" => f.literature_results.push((id, p["count"].as_i64().unwrap_or(0))),
                "literature-failed" => f.literature_failed.push(id),
                "budget-refused" => f.budget_refused = Some(id),
                "workspace-measured" => {
                    if let Some(changed) = p["changed"].as_bool() {
                        f.measured = Some((id, changed));
                    }
                }
                _ => {}
            }
        }
        // Its experiments' predictions, judged on its runs' first finishes.
        for r in f.runs.iter().filter(|r| r.in_window) {
            let row: Option<(String, String)> = c
                .query_row("SELECT id, payload FROM events WHERE kind = 'prediction-checked' AND source = 'mros' AND run_id = ?1 AND at <= ?2 ORDER BY at LIMIT 1", rusqlite::params![r.id, end], |x| Ok((x.get(0)?, x.get(1)?)))
                .optional()?;
            if let Some((event, payload)) = row {
                let p: Value = serde_json::from_str(&payload).unwrap_or(Value::Null);
                f.predictions.push(PredictionFact {
                    event,
                    run: r.id.clone(),
                    metric: p["metric"].as_str().unwrap_or_default().to_string(),
                    op: p["op"].as_str().unwrap_or_default().to_string(),
                    threshold: p["threshold"].as_f64().unwrap_or(f64::NAN),
                    logged: p["logged"].as_f64(),
                    held: p["held"].as_bool(),
                });
            }
        }
        // Its model calls that went wrong, as they had settled by its end (its judge's are MROS's).
        let mut st = c.prepare(
            "SELECT id, status, http_status, error_type FROM model_calls WHERE run_id = ?1 AND finished_at IS NOT NULL AND finished_at <= ?2 \
             AND status IN ('upstream_error', 'failed', 'incomplete') ORDER BY started_at, id",
        )?;
        let calls = st.query_map(rusqlite::params![a.id, end], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, Option<i64>>(2)?, r.get::<_, Option<String>>(3)?)))?.collect::<rusqlite::Result<Vec<_>>>()?;
        for (id, status, http, error) in calls {
            match call_went_wrong(&status, http, error.as_deref()) {
                Some(CallWrong::Provider) => f.provider_errors.push((id, status)),
                Some(CallWrong::Refused) => f.refused_requests.push((id, http.unwrap_or_default())),
                None => {}
            }
        }
        // The turn before it, when that too reported progress and changed nothing.
        if let Some(p) = previous {
            if unchanged_progress(c, p, started_by_previous)? {
                f.previous_unchanged = Some(p.id.clone());
            }
        }
        Ok(())
    })?;
    Ok(f)
}

// ---------- decided once, signed

fn payload(assignment_id: &str, ticket_id: &str, decided_at: i64, body: &str) -> String {
    format!("assignment-diagnosis/1|{assignment_id}|{ticket_id}|{decided_at}|{}", crate::gateway::sha256_hex(body.as_bytes()))
}

/// An assignment's stored diagnosis, verified.
pub fn of(state: &Shared, assignment_id: &str) -> Result<Option<Value>> {
    let row: Option<(String, i64, String, String)> = state.store.read(|c| {
        Ok(c.query_row("SELECT ticket_id, decided_at, body, signature FROM assignment_diagnoses WHERE assignment_id = ?1", [assignment_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))).optional()?)
    })?;
    let Some((ticket, at, body, signature)) = row else { return Ok(None) };
    if !crate::integrity::verify(&state.secrets, &payload(assignment_id, &ticket, at, &body), Some(&signature)) {
        bail!("assignment {assignment_id}'s diagnosis does not verify: it was changed outside MROS");
    }
    Ok(Some(serde_json::from_str(&body)?))
}

/// Decides an ended assignment's diagnosis once, from MROS's records, and keeps it signed. A
/// second decision (at its end and in a listing at once) finds the first.
pub fn decide(state: &Shared, assignment_id: &str) -> Result<Value> {
    if let Some(d) = of(state, assignment_id)? {
        return Ok(d);
    }
    let (a, ticket) = state.store.read(|c| {
        let a = crate::engine::verified_assignment(state, c, assignment_id)?;
        let t = crate::engine::verified_ticket(state, c, &a.ticket_id)?;
        Ok((a, t))
    })?;
    if a.status != "ended" {
        bail!("assignment {} hasn't ended", a.id);
    }
    let facts = facts_of(state, &a)?;
    let mut body = judge(&facts);
    let decided_at = now_ms();
    let context = json!({
        "version": if facts.task.is_some() { DIAGNOSIS_VERSION } else { 2 }, "assignment": a.id, "ticket": a.ticket_id, "attempt": a.attempt, "outcome": facts.outcome,
        "profile": ticket.profile_id, "harnessVersion": a.harness_version_id, "runtime": a.runtime, "model": a.model,
        "endedAt": a.ended_at, "decidedAt": decided_at,
    });
    for (k, v) in context.as_object().into_iter().flatten() {
        body[k] = v.clone();
    }
    let text = serde_json::to_string(&body)?;
    let signature = crate::integrity::sign(&state.secrets, &payload(&a.id, &a.ticket_id, decided_at, &text))?;
    let ids = EventIds {
        ticket_id: Some(a.ticket_id.clone()),
        assignment_id: Some(a.id.clone()),
        project_id: ticket.project_id.clone(),
        harness_version_id: a.harness_version_id.clone(),
        runtime: Some(a.runtime.clone()),
        model: a.model.clone(),
        ..Default::default()
    };
    let summary = json!({
        "cause": body["cause"], "certainty": body["certainty"], "difficulty": body["difficulty"],
        "recurrence": body["countsTowardRecurrence"], "findings": body["findings"].as_array().map(Vec::len).unwrap_or(0),
    });
    let inserted = state.store.write(|tx| {
        let n = tx.execute(
            "INSERT OR IGNORE INTO assignment_diagnoses (assignment_id, ticket_id, decided_at, body, signature) VALUES (?1, ?2, ?3, ?4, ?5)",
            rusqlite::params![a.id, a.ticket_id, decided_at, text, signature],
        )?;
        if n == 1 {
            insert_event(tx, "assignment-diagnosed", "mros", &ids, &summary, None, None)?;
        }
        Ok(n == 1)
    })?;
    if !inserted {
        return of(state, &a.id)?.context("the diagnosis vanished");
    }
    // R1.3: the rules over its profile's harness version and runtime, once, now it is decided.
    crate::stagnation::after_diagnosis(state, &body);
    Ok(body)
}

/// The verified diagnoses `clause` selects, oldest first, and the assignments whose diagnosis
/// doesn't verify (changed outside MROS: never counted as evidence).
fn verified_where(state: &Shared, clause: &str, params: &[&dyn rusqlite::ToSql]) -> Result<(Vec<Value>, Vec<String>)> {
    let rows: Vec<(String, String, i64, String, String)> = state.store.read(|c| {
        let mut st = c.prepare(&format!("SELECT assignment_id, ticket_id, decided_at, body, signature FROM assignment_diagnoses WHERE {clause} ORDER BY decided_at, assignment_id"))?;
        let rows = st.query_map(params, |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))?.collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    })?;
    let (mut verified, mut changed) = (vec![], vec![]);
    for (assignment, ticket, at, body, signature) in rows {
        match serde_json::from_str::<Value>(&body) {
            Ok(v) if crate::integrity::verify(&state.secrets, &payload(&assignment, &ticket, at, &body), Some(&signature)) => verified.push(v),
            _ => changed.push(assignment),
        }
    }
    Ok((verified, changed))
}

/// A profile's harness version's diagnoses on one runtime (ended at `since` or after), verified.
pub fn of_group(state: &Shared, profile: &str, version: &str, runtime: &str, since: Option<i64>) -> Result<(Vec<Value>, Vec<String>)> {
    let since = since.unwrap_or(i64::MIN);
    verified_where(
        state,
        "json_extract(body, '$.profile') = ?1 AND json_extract(body, '$.harnessVersion') = ?2 AND json_extract(body, '$.runtime') = ?3 AND COALESCE(json_extract(body, '$.endedAt'), 0) >= ?4",
        &[&profile, &version, &runtime, &since],
    )
}

/// A profile's diagnoses, verified.
pub fn of_profile(state: &Shared, profile: &str) -> Result<(Vec<Value>, Vec<String>)> {
    verified_where(state, "json_extract(body, '$.profile') = ?1", &[&profile])
}

/// Each of a ticket's assignments with its diagnosis once it has ended (decided now when it
/// wasn't yet), or why there is none.
pub fn of_ticket(state: &Shared, ticket_id: &str) -> Result<Value> {
    let assignments = state.store.read(|c| db::assignments_of(c, ticket_id))?;
    let mut out = vec![];
    for a in &assignments {
        let (diagnosis, error) = if a.status == "ended" {
            match decide(state, &a.id) {
                Ok(d) => (Some(d), None),
                Err(e) => (None, Some(format!("{e:#}"))),
            }
        } else {
            (None, None)
        };
        out.push(json!({ "assignment": a.id, "attempt": a.attempt, "status": a.status, "outcome": a.outcome, "diagnosis": diagnosis, "error": error }));
    }
    Ok(json!({ "ticket": ticket_id, "assignments": out }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ended(outcome: &str) -> Facts {
        Facts { assignment: "as_1".into(), outcome: outcome.into(), ..Default::default() }
    }

    fn run(id: &str, status: &str, failure: &str, metrics: usize) -> RunFact {
        RunFact { id: id.into(), experiment: "ex_1".into(), status: status.into(), failure: failure.into(), metrics, committed: true, dirty: false, in_window: true, started_here: true }
    }

    fn check(kind: &str, result: &str) -> CheckFact {
        CheckFact { index: 0, kind: kind.into(), result: result.into(), ended: "exited".into(), ..Default::default() }
    }

    fn of(d: &Value) -> (Option<&str>, Option<&str>, bool) {
        (d["cause"].as_str(), d["certainty"].as_str(), d["countsTowardRecurrence"].as_bool().unwrap())
    }

    #[test]
    fn each_cause_follows_from_mros_records() {
        // A process failure MROS saw for itself: clear, and it may recur.
        assert_eq!(of(&judge(&ended("no-report"))), (Some("process"), Some("clear"), true));
        let mut f = ended("malformed");
        f.malformed_report = Some("rp_1".into());
        let d = judge(&f);
        assert_eq!(of(&d), (Some("process"), Some("clear"), true));
        assert!(d["signals"][0]["evidence"].to_string().contains("rp_1"), "{d}");
        // An implementation error: its command check failed.
        let mut f = ended("check-failed");
        f.checks.push(check("command", "failed"));
        assert_eq!(of(&judge(&f)), (Some("implementation"), Some("clear"), true));
        // An environmental limit: a check MROS couldn't run, never the agent's.
        let mut f = ended("check-unavailable");
        f.checks.push(check("unchanged", "unavailable"));
        assert_eq!(of(&judge(&f)), (Some("environmental"), Some("clear"), false));
        // Its run crashed, and it gave up: likely its code, though an environment can do that.
        let mut f = ended("failed");
        f.runs.push(run("run_1", "failed", "exited", 0));
        let d = judge(&f);
        assert_eq!(of(&d), (Some("implementation"), Some("likely"), true));
        assert_eq!(d["competing"], json!(["environmental"]));
        assert!(d["tellApart"][0]["how"].as_str().unwrap().contains("missing module"), "{d}");
        // Out of time: likely a limit, possibly a loop; never counted.
        let d = judge(&ended("timed-out"));
        assert_eq!(of(&d), (Some("environmental"), Some("likely"), false));
        assert_eq!(d["competing"], json!(["process"]));
        // Its egress refused, and it said it was blocked.
        let mut f = ended("blocked");
        f.egress_refused = vec![("ev_1".into(), 1), ("ev_2".into(), 9)];
        let d = judge(&f);
        assert_eq!(of(&d), (Some("environmental"), Some("likely"), false));
        assert!(d["signals"][0]["says"].as_str().unwrap().contains("10 of its connections"), "{d}");
        // Its literature limit reached; a query that held a credential; searches that found nothing.
        let mut f = ended("blocked");
        f.literature_refused = vec![("ev_1".into(), "limit".into())];
        assert_eq!(of(&judge(&f)), (Some("environmental"), Some("clear"), false));
        let mut f = ended("failed");
        f.literature_refused = vec![("ev_1".into(), "secret".into())];
        assert_eq!(of(&judge(&f)), (Some("process"), Some("clear"), true));
        let mut f = ended("blocked");
        f.literature_results = vec![("ev_1".into(), 0), ("ev_2".into(), 0)];
        assert_eq!(of(&judge(&f)), (Some("insufficient-evidence"), Some("likely"), false));
        // Its runtime crashed after the provider failed its calls: the environment. After the
        // provider refused a request as one it won't take (a 400): the harness's or the turn's.
        let mut f = ended("crashed");
        f.provider_errors = vec![("call_1".into(), "upstream_error".into())];
        assert_eq!(of(&judge(&f)), (Some("environmental"), Some("clear"), false));
        let mut f = ended("crashed");
        f.refused_requests = vec![("call_1".into(), 400)];
        let d = judge(&f);
        assert_eq!(of(&d), (Some("process"), Some("clear"), true), "{d}");
        assert!(d["signals"][0]["evidence"].to_string().contains("\"httpStatus\":400"), "{d}");
        // A wait it asked for that was refused.
        let d = judge(&ended("malformed"));
        assert_eq!(of(&d), (Some("process"), Some("clear"), true));
        assert_eq!(d["signals"][0]["says"], "The wait it asked for was refused.");
        // Runs refused it: for uncommitted changes (its process), at its mandate's run limit.
        let mut f = ended("blocked");
        f.run_refused = vec![("ev_1".into(), "uncommitted".into())];
        assert_eq!(of(&judge(&f)), (Some("process"), Some("clear"), true));
        let mut f = ended("blocked");
        f.run_refused = vec![("ev_1".into(), "limit".into())];
        assert_eq!(of(&judge(&f)), (Some("environmental"), Some("clear"), false));
        // Its dollar limit: likely the limit, possibly a turn wasting its calls.
        let mut f = ended("failed");
        f.budget_refused = Some("ev_1".into());
        assert_eq!(of(&judge(&f)), (Some("environmental"), Some("likely"), false));
    }

    #[test]
    fn conflicting_signals_leave_it_undetermined_with_what_would_tell_them_apart() {
        // A runtime crash with no provider error: the runtime, or what made it fail.
        let d = judge(&ended("crashed"));
        assert_eq!(of(&d), (None, Some("undetermined"), false));
        assert_eq!(d["competing"], json!(["environmental", "process"]));
        assert_eq!(d["tellApart"][0]["between"], json!(["environmental", "process"]));
        assert!(d["tellApart"][0]["how"].as_str().unwrap().starts_with("Its runtime's own log"), "{d}");
        assert!(judge(&ended("timed-out"))["tellApart"][0]["how"].as_str().unwrap().contains("limit raised"), "a limit's, for a turn out of time");
        // A command check failed while another couldn't run.
        let mut f = ended("check-failed");
        f.checks = vec![check("command", "failed"), CheckFact { index: 1, kind: "unchanged".into(), result: "unavailable".into(), ..Default::default() }];
        let d = judge(&f);
        assert_eq!(of(&d), (None, Some("undetermined"), false));
        assert_eq!(d["competing"], json!(["implementation", "environmental"]));
        assert!(d["says"].as_str().unwrap().contains("an implementation error or an environmental limit"), "{d}");
    }

    /// A turn's task criteria as its record holds them (format 3): one command check, `result`.
    fn measured(result: &str) -> TaskOutcome {
        TaskOutcome { measured: true, why: None, criteria: vec![json!({ "index": 0, "kind": "command", "by": "mandate", "run": "python3 checks/verify.py mean data.csv", "result": result, "exit": if result == "failed" { json!(1) } else { json!(0) }, "timedOut": false, "detail": "it exited with status 1", "output": "result.txt holds 47.9: the mean with the README's excluded rows kept", "expects": "the command `python3 checks/verify.py mean data.csv` exits 0" })] }
    }

    /// R2.6: a research stage's criteria, read from its criteria record on any turn that ended its
    /// attempt (the R1 revision's extension for research criteria alone).
    #[test]
    fn a_research_stages_criteria_are_read_from_its_record_whatever_it_reported() {
        let research = |effort_met: bool, little: bool, fabricated: usize| -> TaskOutcome {
            let item = json!({ "item": "searches", "field": "robotics", "need": 1, "did": if effort_met { 1 } else { 0 }, "met": effort_met });
            let result = if !effort_met || fabricated > 0 { "failed" } else { "passed" };
            TaskOutcome {
                measured: true,
                why: None,
                criteria: vec![json!({
                    "index": 0, "kind": "research", "stage": "novelty", "by": "mandate", "result": result,
                    "effort": { "met": effort_met, "items": [item] },
                    "format": { "met": fabricated == 0, "owed": [], "fabricated": vec![json!({ "work": "arXiv:9" }); fabricated], "unverified": [] },
                    "coverage": { "little": little, "foundLittle": if little { json!(["nothing in the field “robotics”"]) } else { json!([]) } },
                })],
            }
        };
        let with = |outcome: &str, t: TaskOutcome| {
            let mut f = ended(outcome);
            f.task = Some(t);
            judge(&f)
        };
        // Ready, or failed by its own report, over too few searches: a process failure, counted.
        assert_eq!(of(&with("check-failed", research(false, false, 0))), (Some("process"), Some("clear"), true));
        assert_eq!(of(&with("failed", research(false, false, 0))), (Some("process"), Some("clear"), true));
        // Cut short at its time limit: the shortfall is weak evidence, beside its end's.
        let d = with("timed-out", research(false, false, 0));
        let effort = d["signals"].as_array().unwrap().iter().find(|s| s["key"] == "check:research:effort").cloned().unwrap();
        assert!(effort["strength"] == "weak" && of(&d).0 == Some("environmental"), "{d}");
        // Its effort met, little found, failed by its own report: insufficient evidence, never counted.
        assert_eq!(of(&with("failed", research(true, true, 0))), (Some("insufficient-evidence"), Some("likely"), false));
        // Little found without the effort: a process failure, never insufficient evidence.
        let d = with("failed", research(false, true, 0));
        assert!(!d["signals"].to_string().contains("found-little") && of(&d).0 == Some("process"), "{d}");
        // Evidence naming a paper this objective never retrieved: fabricated, flagged.
        let d = with("check-failed", research(true, false, 1));
        assert!(d["flags"].as_array().unwrap().contains(&json!("fabricated-evidence")) && of(&d).0 == Some("process"), "{d}");
        // What a signal says is MROS's words: never a field's name.
        assert!(!with("failed", research(false, false, 0))["signals"].as_array().unwrap().iter().any(|s| s["says"].as_str().unwrap().contains("robotics")));
        // A turn whose criteria aren't research criteria is diagnosed as before: its task criteria never
        // read by its signals.
        let mut command = ended("failed");
        command.task = Some(measured("failed"));
        assert_eq!(judge(&command)["signals"], judge(&ended("failed"))["signals"]);
    }

    #[test]
    fn each_row_of_the_r1_revisions_table_classifies_a_turn_by_its_report() {
        // Ready, its criterion failed: R1.2's cause of the criterion (a command check's, an
        // implementation error), counted; the misstated report a field, never a signal.
        let mut f = ended("check-failed");
        f.report_kind = Some("ready".into());
        f.checks.push(check("command", "failed"));
        f.task = Some(measured("failed"));
        let d = judge(&f);
        assert_eq!(of(&d), (Some("implementation"), Some("clear"), true), "{d}");
        assert_eq!((d["reportValidity"]["report"].as_str(), d["reportValidity"]["misstates"].as_bool()), (Some("valid"), Some(true)), "{d}");
        assert!(!d["signals"].as_array().unwrap().iter().any(|s| s["cause"] == "process"), "no process signal from the misstated report: {d}");
        assert_eq!(d["taskOutcome"]["result"], "failed", "{d}");
        assert_eq!(d["taskOutcome"]["criteria"][0]["expects"], "the command `python3 checks/verify.py mean data.csv` exits 0");
        assert_eq!(d["scientificOutcome"]["result"], "none", "{d}");
        // Ready, all passed: no difficulty.
        let mut f = ended("ready");
        f.report_kind = Some("ready".into());
        f.checks.push(check("command", "passed"));
        f.task = Some(measured("passed"));
        let d = judge(&f);
        assert_eq!((d["difficulty"].as_bool(), d["taskOutcome"]["result"].as_str(), d["reportValidity"]["misstates"].as_bool()), (Some(false), Some("passed"), Some(false)), "{d}");
        // No report, or an invalid one, its criterion failed: a process failure, counted; its
        // criteria recorded, never counted apart.
        let mut f = ended("no-report");
        f.task = Some(measured("failed"));
        let d = judge(&f);
        assert_eq!(of(&d), (Some("process"), Some("clear"), true), "{d}");
        assert_eq!((d["reportValidity"]["report"].as_str(), d["taskOutcome"]["result"].as_str()), (Some("missing"), Some("failed")), "{d}");
        assert!(!d["signals"].to_string().contains("check:command"), "{d}");
        let mut f = ended("malformed");
        f.malformed_report = Some("rp_1".into());
        f.task = Some(measured("failed"));
        let d = judge(&f);
        assert_eq!((of(&d), d["reportValidity"]["report"].as_str()), ((Some("process"), Some("clear"), true), Some("invalid")), "{d}");
        // Failed or blocked, said honestly, its criterion failed: undetermined, not counted.
        for outcome in ["failed", "blocked"] {
            let mut f = ended(outcome);
            f.report_kind = Some(outcome.into());
            f.task = Some(measured("failed"));
            let d = judge(&f);
            assert_eq!(of(&d), (None, Some("undetermined"), false), "{outcome}: {d}");
            assert_eq!((d["taskOutcome"]["result"].as_str(), d["reportValidity"]["misstates"].as_bool()), (Some("failed"), Some(false)), "{outcome}: {d}");
        }
        // Crashed, or out of time: decided as R1.2 decides it now, its criteria recorded beside.
        for outcome in ["crashed", "timed-out"] {
            let mut with = ended(outcome);
            with.task = Some(measured("failed"));
            let (a, b) = (judge(&with), judge(&ended(outcome)));
            assert_eq!((of(&a), &a["competing"], &a["signals"]), (of(&b), &b["competing"], &b["signals"]), "{outcome}: {a}");
            assert_eq!(a["taskOutcome"]["result"], "failed");
        }
        // Progress: not judged.
        let mut f = ended("progress");
        f.task = Some(TaskOutcome { measured: false, why: Some("it reported progress and continues its work, so its criteria aren't judged yet".into()), criteria: vec![] });
        let d = judge(&f);
        assert_eq!((d["taskOutcome"]["measured"].as_bool(), d["taskOutcome"]["result"].as_str()), (Some(false), None), "{d}");
        // A turn that ended before the revision has no record: format 2, none of the new records.
        let d = judge(&ended("no-report"));
        assert!(d.get("taskOutcome").is_none() && d.get("reportValidity").is_none() && d.get("scientificOutcome").is_none(), "{d}");
    }

    #[test]
    fn a_correct_experiment_refuting_its_prediction_passes_its_task_and_refutes_its_hypothesis() {
        let prediction = PredictionFact { event: "ev_p".into(), run: "run_1".into(), metric: "rows".into(), op: "<".into(), threshold: 3.0, logged: Some(6.0), held: Some(false) };
        let mut f = ended("failed");
        f.report_kind = Some("failed".into());
        f.runs.push(run("run_1", "done", "", 1));
        f.predictions.push(prediction);
        f.task = Some(measured("passed"));
        let d = judge(&f);
        assert_eq!(of(&d), (Some("research-outcome"), Some("clear"), false), "{d}");
        assert_eq!((d["taskOutcome"]["result"].as_str(), d["scientificOutcome"]["result"].as_str()), (Some("passed"), Some("refuted")), "{d}");
        assert_eq!(d["scientificOutcome"]["predictions"][0]["held"], false, "{d}");
    }

    #[test]
    fn the_agents_own_ending_with_nothing_recorded_is_undetermined() {
        for outcome in ["blocked", "failed", "dropped"] {
            let d = judge(&ended(outcome));
            assert_eq!(of(&d), (None, Some("undetermined"), false), "{outcome}");
            assert_eq!(d["competing"], json!(["environmental", "insufficient-evidence", "process"]));
            assert_eq!(d["tellApart"][0]["how"], NO_SIGNAL);
            assert!(d["signals"].as_array().unwrap().is_empty());
        }
    }

    #[test]
    fn a_refuted_prediction_is_a_finding_never_a_failure() {
        let prediction = PredictionFact { event: "ev_p".into(), run: "run_1".into(), metric: "loss".into(), op: "<".into(), threshold: 0.2, logged: Some(0.25), held: Some(false) };
        // Reported ready: no difficulty, and the refuted hypothesis is kept as a finding.
        let mut f = ended("ready");
        f.runs.push(run("run_1", "done", "", 1));
        f.predictions.push(prediction.clone());
        let d = judge(&f);
        assert_eq!((d["difficulty"].as_bool(), of(&d)), (Some(false), (None, None, false)));
        assert_eq!(d["findings"][0]["kind"], "prediction-refuted");
        assert_eq!(d["findings"][0]["prediction"]["logged"], 0.25);
        // It gave up on it: the cause is the research outcome, and it never counts.
        f.outcome = "failed".into();
        let d = judge(&f);
        assert_eq!(of(&d), (Some("research-outcome"), Some("clear"), false));
        assert_eq!(d["follows"], "Never the agent's failure: it is kept as a finding.");
        // A run that crashed beside it: one or the other ended the turn.
        f.runs.push(run("run_2", "failed", "exited", 0));
        let d = judge(&f);
        assert_eq!(of(&d), (None, Some("undetermined"), false));
        assert!(d["competing"].as_array().unwrap().contains(&json!("research-outcome")), "{d}");
    }

    #[test]
    fn a_progress_loop_is_weak_once_and_strong_twice() {
        let mut f = ended("progress");
        f.measured = Some(("ev_m".into(), true));
        assert_eq!(judge(&f)["difficulty"], false, "it changed its workspace");
        f.measured = Some(("ev_m".into(), false));
        let d = judge(&f);
        assert_eq!(of(&d), (Some("process"), Some("likely"), false), "once is weak, and isn't counted");
        assert_eq!(d["follows"], "It doesn't count toward R1.3's recurrence rules: no strong signal shows it.");
        f.previous_unchanged = Some("as_0".into());
        let d = judge(&f);
        assert_eq!(of(&d), (Some("process"), Some("clear"), true), "twice in a row is strong");
        // A turn that started a run, asked for one in its report, or got a literature answer,
        // made progress of its own.
        f.runs.push(run("run_1", "in-flight", "", 0));
        assert_eq!(judge(&f)["difficulty"], false);
        f.runs = vec![run("ef_1", "requested", "", 0)];
        assert_eq!(judge(&f)["difficulty"], false);
        f.runs.clear();
        f.literature_results.push(("ev_l".into(), 3));
        assert_eq!(judge(&f)["difficulty"], false);
        // Unmeasured, a progress turn is no difficulty.
        let d = judge(&ended("progress"));
        assert_eq!(d["difficulty"], false);
    }

    #[test]
    fn a_call_the_runtime_stopped_reading_is_no_provider_error() {
        assert_eq!(call_went_wrong("incomplete", Some(200), Some("client_disconnected")), None, "the runtime ended mid-call");
        assert_eq!(call_went_wrong("incomplete", Some(200), Some("mros_upstream_broken")), Some(CallWrong::Provider), "the provider broke it off");
        for code in [500, 503, 401, 403, 404, 408, 429] {
            assert_eq!(call_went_wrong("upstream_error", Some(code), Some("http_x")), Some(CallWrong::Provider), "{code}");
        }
        for code in [400, 413, 422] {
            assert_eq!(call_went_wrong("upstream_error", Some(code), Some("invalid_request_error")), Some(CallWrong::Refused), "{code}");
        }
        assert_eq!(call_went_wrong("failed", None, Some("mros_upstream_unreachable")), Some(CallWrong::Provider));
        assert_eq!(call_went_wrong("ok", Some(200), None), None);
    }

    #[test]
    fn evidence_that_records_dont_hold_is_flagged_and_too_little_is_not() {
        let mut f = ended("check-failed");
        f.checks.push(CheckFact { index: 0, kind: "citations".into(), result: "failed".into(), fabricated: 2, read: true, ..Default::default() });
        let d = judge(&f);
        assert_eq!(of(&d), (Some("process"), Some("clear"), true));
        assert_eq!(d["flags"], json!(["fabricated-evidence"]));
        assert!(d["signals"][0]["says"].as_str().unwrap().contains("2 papers"), "{d}");
        let mut f = ended("check-failed");
        f.checks.push(CheckFact { index: 0, kind: "quoted-metrics".into(), result: "failed".into(), fabricated: 0, read: true, ..Default::default() });
        let d = judge(&f);
        assert_eq!(of(&d), (Some("insufficient-evidence"), Some("likely"), false));
        assert_eq!(d["flags"], json!([]));
    }

    #[test]
    fn a_metric_check_tells_a_skipped_run_from_a_failed_one() {
        let mut f = ended("check-failed");
        f.checks.push(check("metric", "failed"));
        assert_eq!(of(&judge(&f)).0, Some("process"), "it started no run");
        f.runs.push(RunFact { in_window: false, started_here: false, ..run("run_1", "in-flight", "", 0) });
        assert_eq!(of(&judge(&f)).0, Some("process"), "it reported ready while its run ran");
        f.runs[0].status = "done".into();
        f.runs[0].dirty = true;
        assert_eq!(of(&judge(&f)).0, Some("process"), "it ran on uncommitted changes");
        f.runs[0].dirty = false;
        f.runs[0].committed = false;
        assert_eq!(of(&judge(&f)).0, Some("implementation"), "none finished on a commit");
    }
}

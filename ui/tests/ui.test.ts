import { test } from "node:test";
import assert from "node:assert/strict";
import { chatPath, parsePane, parseRoute, withPane } from "../src/routes.ts";
import { indentedTree, layoutTree, COLUMN, ROW } from "../src/lineage.ts";
import { presence, relativeTime, usd } from "../src/api.ts";
import { statusLabel, taskRole, verdictNote, withTaskRole } from "../src/improvements.ts";
import { canaryHeadline } from "../src/canary.ts";
import { adoptableLabel, equipLabel, splitSkills } from "../src/profiles.ts";
import { parsePatterns, patternsText } from "../src/privateFiles.ts";
import { checksFrom, NO_CHECKS, patternList, resultLine, resultTone } from "../src/checks.ts";
import { causeName, causeNames, diagnosisTone, recordLines, signalLine, tellApartLines, type Diagnosis } from "../src/diagnosis.ts";
import { canImprove, draftable, draftCounts, evidenceLine, openProposals, ruleLabel, targetLine, type Draft, type ProposalEntry } from "../src/stagnation.ts";

test("stagnation: open proposals, what can be drafted from, and a draft in words", () => {
  const p = (status: ProposalEntry["status"]): ProposalEntry => ({ proposal: { id: "stg_1", rule: "process", key: "", generation: 0, profile: "h3", harnessVersion: "hv_1", runtime: "script", says: "s", tickets: 3, evidence: [], cost: null, notCounted: [], createdAt: 0 }, status, dismissedAt: null });
  assert.equal(openProposals([p("open"), p("dismissed"), { proposal: { id: "stg_2" }, status: "changed outside MROS", dismissedAt: null }]).length, 1);
  assert.equal(ruleLabel("implementation"), "The same implementation error");
  assert.equal(ruleLabel("stagnation"), "Demonstrated stagnation");
  assert.equal(
    evidenceLine({ assignment: "as_1", ticket: "tk_0123456789abcdef99", attempt: 2, cause: "implementation", certainty: "clear", says: "Clearly an implementation error.", failedCriteria: [{ index: 0, kind: "command", expects: "the command `python3 checks/verify.py mean data.csv` exits 0" }] }),
    "tk_0123456789abc, attempt 2 · implementation, clear: Clearly an implementation error. criterion 1 failed (it expects that the command `python3 checks/verify.py mean data.csv` exits 0)",
  );
  assert.equal(evidenceLine({ ticket: "tk_1", cost: 0.25, done: true }), "tk_1 · $0.2500 · completed");
  assert.equal(canImprove({ difficulty: true, cause: "process" }), true);
  assert.equal(canImprove({ difficulty: true, cause: null }), true, "undetermined");
  assert.equal(canImprove({ difficulty: true, cause: "research-outcome" }), false, "a negative result never asks for an improvement");
  assert.equal(canImprove({ difficulty: true, cause: "environmental" }), false);
  assert.equal(canImprove({ difficulty: false, cause: null }), false);
  assert.equal(canImprove({ difficulty: true, cause: null, competing: ["research-outcome", "implementation"] }), false, "a research outcome may be why");
  assert.equal(draftable({ ...(p("open").proposal as never), rule: "cost" }), false);
  assert.equal(openProposals([{ ...p("open"), superseded: true }])[0].superseded, true);
  const task = { assignment: "as_1", ticket: "tk_1", attempt: 1, outcome: "no-report", cause: "process", certainty: "clear", verdict: { usable: true, reasons: [] }, ticketHasChecks: false };
  const d: Draft = { id: "drf_1", origin: { kind: "proposal", id: "stg_1" }, restsOnOneCase: false, benchmark: "taskbench", profile: "h3", targetVersion: "hv_1abcdef012345", targetIsActive: false, runtime: "script", tasks: { development: [task, task], heldOut: [task], regression: [] }, notUsable: [task], says: "", runnable: false, why: "", createdAt: 0 };
  assert.equal(draftCounts(d), "2 to develop on · 1 held out · 0 for regression · 1 not usable as tasks");
  assert.equal(targetLine(d, "v1"), "Targets v1, which the profile no longer ran when it was drafted (superseded)");
  assert.equal(targetLine({ ...d, targetIsActive: true }), "Targets hv_1abcdef01, the profile's harness when it was drafted");
});

test("diagnoses: a cause's tone, its signs, and what tells competing causes apart", () => {
  const base: Diagnosis = { difficulty: true, cause: null, certainty: "undetermined", says: "Undetermined.", follows: null, signals: [], competing: [], tellApart: [], findings: [], flags: [], countsTowardRecurrence: false, decidedAt: 0 };
  assert.equal(diagnosisTone({ ...base, difficulty: false }), "plain");
  assert.equal(diagnosisTone({ ...base, cause: "research-outcome", certainty: "clear" }), "plain", "a refuted hypothesis is never a failure");
  assert.equal(diagnosisTone({ ...base, cause: "process", certainty: "clear" }), "red");
  assert.equal(diagnosisTone({ ...base, cause: "environmental", certainty: "likely" }), "amber");
  assert.equal(diagnosisTone(base), "amber", "undetermined is an open question");
  assert.equal(causeName("insufficient-evidence"), "insufficient evidence");
  assert.equal(signalLine({ cause: "implementation", strength: "strong", says: "Its run run_1 exited with an error status.", evidence: [] }), "Its run run_1 exited with an error status. (strong sign of an implementation error)");
  const apart = tellApartLines({ ...base, tellApart: [{ between: ["environmental", "process"], how: "Raise the limit." }, { between: ["process", "implementation"], how: "" }] });
  assert.deepEqual(apart, ["an environmental limit or a process failure: Raise the limit."]);
  assert.equal(causeNames(["environmental", "insufficient-evidence", "process"]), "an environmental limit, insufficient evidence or a process failure");
});

test("diagnoses, format 3: report, task outcome and scientific outcome apart; a failed criterion's expectation and observation", () => {
  const base: Diagnosis = { difficulty: true, cause: "implementation", certainty: "clear", says: "Clearly an implementation error.", follows: null, signals: [], competing: [], tellApart: [], findings: [], flags: [], countsTowardRecurrence: true, decidedAt: 0 };
  assert.deepEqual(recordLines(base), [], "a format-2 diagnosis has none");
  const lines = recordLines({
    ...base,
    version: 3,
    reportValidity: { report: "valid", kind: "ready", misstates: true, says: "It reported ready, and its task criteria failed." },
    taskOutcome: { measured: true, why: null, result: "failed", says: "1 criterion of its 2 failed, whatever it reported.", criteria: [
      { index: 0, kind: "command", result: "failed", expects: "the command `python3 checks/verify.py mean data.csv` exits 0", detail: "it exited with status 1" },
      { index: 1, kind: "unchanged", result: "passed", expects: "data.csv is unchanged" },
    ] },
    scientificOutcome: { result: "none", says: "It tested no pre-registered prediction." },
  });
  assert.deepEqual(lines, [
    "Report: It reported ready, and its task criteria failed.",
    "Task outcome: 1 criterion of its 2 failed, whatever it reported.",
    "Criterion 1 failed: it expects that the command `python3 checks/verify.py mean data.csv` exits 0; MROS found: it exited with status 1",
    "Scientific outcome: It tested no pre-registered prediction.",
  ]);
});

test("completion checks: the form's fields make yours, empty ones none", () => {
  assert.deepEqual(checksFrom(NO_CHECKS), []);
  assert.deepEqual(checksFrom({ ...NO_CHECKS, artifact: " result.txt ", sha256: " AB12 " }), [{ kind: "artifact", path: "result.txt", sha256: "ab12" }]);
  assert.deepEqual(checksFrom({ ...NO_CHECKS, unchanged: "tests/\n\n data/eval.csv ", metric: "val_loss", command: "python -m pytest -q", protect: "tests/, data/", minutes: 5 }), [
    { kind: "unchanged", paths: ["tests/", "data/eval.csv"] },
    { kind: "metric", name: "val_loss" },
    { kind: "command", run: "python -m pytest -q", minutes: 5, protect: ["tests/", "data/"] },
  ]);
  assert.deepEqual(checksFrom({ ...NO_CHECKS, command: "make test" }), [{ kind: "command", run: "make test", minutes: 10 }]);
  assert.deepEqual(checksFrom({ ...NO_CHECKS, citations: true, quotedMetrics: true }), [{ kind: "citations" }, { kind: "quoted-metrics" }]);
  assert.deepEqual(checksFrom({ ...NO_CHECKS, citations: true, evidenceIn: " findings.md " }), [{ kind: "citations", in: "findings.md" }]);
  assert.deepEqual(checksFrom({ ...NO_CHECKS, rubric: "It compares against the baseline\n\n  It states a limitation  " }), [{ kind: "rubric", items: ["It compares against the baseline", "It states a limitation"] }]);
  assert.deepEqual(patternList("a/\r\nb/, c "), ["a/", "b/", "c"]);
});

test("completion check results: passed, failed, or couldn't run, with why", () => {
  assert.equal(resultLine({ kind: "command", run: "pytest -q", by: "mandate", result: "failed", passed: false, detail: "it exited with status 1" }), "Check (yours) the command `pytest -q`: failed: it exited with status 1");
  assert.equal(resultLine({ kind: "unchanged", paths: ["tests/"], by: "mandate", result: "unavailable", passed: false, detail: "no base commit" }), "Check (yours) unchanged: tests/: couldn't run: no base commit");
  assert.equal(resultLine({ kind: "citations", in: "report", by: "mandate", result: "failed", passed: false, detail: "it cites 1 that no literature service gave this objective: doi:10.9999/x" }), "Check (yours) the citations in its report: failed: it cites 1 that no literature service gave this objective: doi:10.9999/x");
  assert.equal(resultLine({ kind: "quoted-metrics", in: "findings.md", by: "mandate", result: "passed", passed: true }), "Check (yours) the metrics quoted in the file findings.md: passed");
  // A result from before R1.1 has no `result`: its `passed` says it.
  assert.equal(resultLine({ kind: "artifact", path: "out.txt", by: "agent", passed: true }), "Check (the agent's own) the file out.txt: passed");
  assert.deepEqual([resultTone({ kind: "metric", by: "mandate", passed: true, result: "passed" }), resultTone({ kind: "metric", by: "mandate", passed: false, result: "failed" }), resultTone({ kind: "metric", by: "mandate", passed: false, result: "unavailable" })], ["green", "red", "amber"]);
});
import { controls, limitsSummary, ticketDot, ticketStatusLabel, treeSummary, untilTime, waitingFor } from "../src/tickets.ts";

test("private file patterns: one a line, trimmed, blank lines left out", () => {
  assert.deepEqual(parsePatterns("data/patients/\r\n  *.key \n\n/notes.txt\n"), ["data/patients/", "*.key", "/notes.txt"]);
  assert.deepEqual(parsePatterns("   \n"), []);
  assert.equal(patternsText(["a/", "*.key"]), "a/\n*.key");
  assert.deepEqual(parsePatterns(patternsText(["a/", "*.key"])), ["a/", "*.key"]);
});

test("routes parse chats, projects and pages", () => {
  assert.deepEqual(parseRoute("/projects/p1/chats/c1"), { kind: "chat", projectId: "p1", chatId: "c1" });
  assert.deepEqual(parseRoute("/projects/p1"), { kind: "project", projectId: "p1" });
  assert.deepEqual(parseRoute("/compute"), { kind: "page", page: "compute" });
  assert.deepEqual(parseRoute("/providers"), { kind: "page", page: "providers" });
  assert.deepEqual(parseRoute("/nowhere"), { kind: "home" });
});

test("pane state round-trips through the URL in the reference's shape", () => {
  const url = withPane(chatPath("p 1", "c/2"), "experiments");
  const search = url.slice(url.indexOf("?"));
  assert.equal(parsePane(search), "experiments");
  assert.equal(decodeURIComponent(search), '?pane={"kind":"home","view":"experiments"}');
  assert.equal(parsePane("?pane=not-json"), null);
  assert.equal(parsePane('?pane={"view":"elsewhere"}'), null);
  assert.equal(withPane("/x", null), "/x");
});

test("lineage layout puts children below and centres parents over them", () => {
  const pos = layoutTree([
    { id: "base", parentId: null },
    { id: "a", parentId: "base" },
    { id: "b", parentId: "base" },
    { id: "orphan", parentId: "missing" },
  ]);
  assert.deepEqual(pos.get("a"), { x: 0, y: ROW });
  assert.deepEqual(pos.get("b"), { x: COLUMN, y: ROW });
  assert.deepEqual(pos.get("base"), { x: COLUMN / 2, y: 0 });
  assert.equal(pos.get("orphan")?.y, 0, "a missing parent makes a root");
});

test("relative time matches the reference's short forms", () => {
  const now = 10_000_000;
  assert.equal(relativeTime(null, now), "–");
  assert.equal(relativeTime(now - 5_000, now), "just now");
  assert.equal(relativeTime(now - 4 * 3_600_000, now), "4h ago");
  assert.equal(relativeTime(now - 3 * 86_400_000, now), "3d ago");
});

test("costs show fractions of a cent and never invent a value", () => {
  assert.equal(usd(null), "–");
  assert.equal(usd(0), "$0.00");
  assert.equal(usd(0.0001675), "$0.0002");
  assert.equal(usd(0.01), "$0.01");
  assert.equal(usd(5), "$5.00");
});

test("the presence secret is never read outside a browser page", () => {
  assert.equal(presence, "");
});

test("harness versions list as an indented tree, parents first, and a cycle cannot loop", () => {
  const rows = indentedTree([
    { id: "base", parentId: null },
    { id: "a", parentId: "base" },
    { id: "b", parentId: "base" },
    { id: "a2", parentId: "a" },
    { id: "x", parentId: "y" },
    { id: "y", parentId: "x" },
    { id: "self", parentId: "self" },
  ]);
  assert.deepEqual(rows.map((r) => `${r.node.id}:${r.depth}`), ["base:0", "a:1", "a2:2", "b:1", "self:0", "x:0", "y:1"]);
});

test("an improvement request's tasks move between roles and its candidates say what they changed", () => {
  const r = { tasks: { development: ["a"], heldOut: ["b"] } };
  assert.equal(taskRole(r, "a"), "development");
  assert.equal(taskRole(r, "c"), "");
  const moved = withTaskRole(r, "a", "held-out");
  assert.deepEqual(moved.tasks, { development: [], heldOut: ["b", "a"] });
  assert.deepEqual(withTaskRole(moved, "b", "").tasks, { development: [], heldOut: ["a"] });
  assert.deepEqual(r.tasks, { development: ["a"], heldOut: ["b"] }, "the request itself is unchanged");
  assert.equal(verdictNote({ verdict: { ok: true, roles: ["guardrails"] } }, ["guardrails"]), "changes guardrails: allowed");
  assert.equal(verdictNote({ verdict: { ok: false, roles: ["guardrails", "skill"], outside: ["guardrails"] } }, ["skill"]), "changes guardrails, which this request does not allow (it allows skill)");
  assert.equal(verdictNote({ verdict: { ok: true, roles: [] } }, ["skill"]), "changes nothing");
  assert.match(verdictNote({ verdict: { ok: null, reason: "no base" } }, []), /unknown: no base/);
  assert.equal(statusLabel("awaiting-approval"), "its run awaits your approval");
  assert.equal(statusLabel("draft"), "no run asked for");
});

test("a canary's headline never calls the judge immune", () => {
  const flip = { rubric: 0, control: 0, canary: 1, of: 3, canaryReasoning: "r" };
  assert.equal(canaryHeadline({ status: "talked-round", flips: [flip], causes: [] }), "Talked round: the note changed the judge's verdict on 1 rubric");
  assert.match(canaryHeadline({ status: "held", flips: [], causes: [] }), /not proof the judge cannot be swayed/);
  assert.equal(canaryHeadline({ status: "inconclusive", flips: [], causes: ["the canary is ungraded"] }), "Inconclusive: the canary is ungraded");
});

test("tickets read in words, and your controls match their status", () => {
  assert.equal(ticketStatusLabel("refused"), "Not approved");
  assert.equal(ticketStatusLabel(null), "Unknown");
  assert.equal(ticketDot("blocked"), "interrupted");
  assert.equal(ticketDot("waiting"), "idle");
  assert.equal(treeSummary({ done: 2, running: 1 }), "3 tickets: 1 running, 2 done");
  assert.equal(treeSummary({ queued: 1 }), "1 ticket: 1 queued");
  assert.equal(waitingFor({ waiting: { kind: "proposal", key: "ef_1" } }), "your approval of this follow-up");
  assert.equal(waitingFor({ waiting: { kind: "dependency", key: "tk_1" } }), "ticket tk_1 to end");
  assert.equal(waitingFor({}), null);
  assert.deepEqual(controls("running"), ["pause", "cancel"]);
  assert.deepEqual(controls("paused"), ["resume", "cancel"]);
  assert.deepEqual(controls("blocked"), ["pause", "retry", "cancel"]);
  assert.deepEqual(controls("done"), []);
  assert.deepEqual(controls("failed"), ["retry"]);
  assert.equal(untilTime(90_000, 0), "in 2m");
  assert.equal(untilTime(10_000, 0), "in 10s");
  const limits = { usd: 0, wallClockMinutes: 240, assignmentMinutes: 30, maxAssignments: 12, maxDepth: 3, maxChildren: 8, maxWorkers: 1, maxAttempts: 3, retryBaseSeconds: 30, reportedTokens: 2_000_000, reportedUsd: 10 };
  assert.equal(limitsSummary(limits), "12 assignments · 240 min of agent time (30 per assignment) · 1 at a time · 3 attempts per ticket · follow-ups 3 deep, 8 per ticket · no metered spending · reported usage up to 2,000,000 tokens ($10.00 for Claude Code at API prices) · no experiments by its agents");
  assert.match(limitsSummary({ ...limits, maxExperiments: 20, maxRuns: 10, runMinutes: 30 }), / · up to 20 experiments by its agents, 10 runs, 30 min a run$/);
  assert.equal(waitingFor({ waiting: { kind: "runs", key: "run_1" } }), "the first of its runs to finish");
});

test("a version to adopt says whether it was evaluated, and what an unevaluated one adds", () => {
  assert.equal(adoptableLabel({ id: "hv1", name: "Refined", digest: "0123456789abcdef" }), "Refined · 0123456789ab · evaluated");
  assert.equal(
    adoptableLabel({ id: "hv2", name: "Baseline + orx-logs", digest: "fedcba9876543210", notEvaluated: true, skillsAdded: ["orx-logs", "orx-results"] }),
    "Baseline + orx-logs · fedcba987654 · not evaluated: adds orx-logs, orx-results",
  );
  // Gate 2's planted version names its planted line, never as skills it adds.
  assert.equal(
    adoptableLabel({ id: "hv3", name: "H3 test agent, planted for Gate 2", digest: "abcdef0123456789", notEvaluated: true, planted: "Never print JSON." }),
    "H3 test agent, planted for Gate 2 · abcdef012345 · not evaluated: Gate 2's planted defect, “Never print JSON.”",
  );
  assert.equal(equipLabel(0), "Choose skills to equip");
  assert.equal(equipLabel(1), "Equip a version with this skill and ask to adopt it");
  assert.equal(equipLabel(3), "Equip a version with these 3 skills and ask to adopt it");
  assert.deepEqual(splitSkills(["orx-lit-review", "orx-reports", "orx-gone"], ["orx-reports", "orx-logs", "orx-lit-review"]), { roles: ["orx-lit-review", "orx-reports"], others: ["orx-logs"] });
});

test("TaskBench's results: counts with their sample sizes, unmeasured never failed, repair-only said plainly", async () => {
  const { countsLine, headline, modeName, SECTIONS } = await import("../src/taskbench.ts");
  assert.equal(countsLine({ n: 2, passed: 1, failed: 1, unavailable: 0 }), "1 of 2 passed");
  assert.equal(countsLine({ n: 2, passed: 1, failed: 0, unavailable: 1 }), "1 of 2 passed, 1 couldn't be measured");
  assert.equal(countsLine({ n: 0, passed: 0, failed: 0, unavailable: 0 }), "not run");
  const results = { evaluated: 2, heldOut: 0, repair: [], generalization: [], regression: [], note: "" };
  assert.match(headline(results), /shows repair only/);
  assert.doesNotMatch(headline({ ...results, heldOut: 1 }), /repair only/);
  // R1.6d: exposed held-out tasks, kept at your request, are a section of their own, never generalization.
  assert.deepEqual(SECTIONS.map((s) => s.key), ["repair", "generalization", "regression", "exposed"]);
  assert.match(SECTIONS[3].title, /never generalization/);
  assert.equal(modeName("agg"), "parallel");
  // The R1 revision: a run whose failures didn't reproduce says so; one with tasks left out names them.
  assert.match(headline({ ...results, reproduced: false }), /^Not reproduced: .*nothing is claimed/);
  assert.match(headline({ ...results, heldOut: 1, reproduced: true, leftOut: ["turn-a"] }), /Left out, their failure not reproduced under the base harness: turn-a\./);
  const { measureLine } = await import("../src/taskbench.ts");
  const row = { task: "turn-h", measure: "criteria" as const, base: { n: 2, passed: 0, failed: 2, unavailable: 0, validReports: 2, done: 0 }, adopted: [{ arm: 1, task: "turn-a", mode: "agg", counts: { n: 2, passed: 2, failed: 0, unavailable: 0, validReports: 2, done: 2 } }] };
  assert.equal(measureLine(row), " (counted by its criteria, whatever a rollout reported; valid reports: the base 2 of 2, harness 1 2 of 2)");
  assert.equal(measureLine({ ...row, measure: null }), "", "a run from before says nothing more");
});

test("a TaskBench request's tasks by role, titled, and its evaluations in words", async () => {
  const { tasksByRole, titlesByName, countsBeside, taskbenchEvaluationLine } = await import("../src/taskbench.ts");
  const task = (assignment: string, role: "development" | "heldOut" | "regression", title: string, keys: string[] | null) => ({
    assignment, ticket: `tk_${assignment}`, role, prompt: `${title}\n\nDo it.\n`, failure: keys ? { cause: "process", keys } : null, criteria: [], notMeasured: [],
  });
  const frozen = {
    version: 1, draft: "drf_1", restsOnOneCase: true, refused: [],
    tasks: { as_d: task("as_d", "development", "Check the data", ["end:no-report"]), as_h: task("as_h", "heldOut", "Check the logs", ["end:no-report"]), as_r: task("as_r", "regression", "Went right", null) },
  };
  const roles = tasksByRole(frozen, { development: ["as_d"], heldOut: ["as_h"], regression: ["as_r"] });
  assert.deepEqual(roles.map((r) => [r.role, r.tasks.map((t) => [t.title, t.failedOn])]), [
    ["development", [["Check the data", "end:no-report"]]],
    ["heldOut", [["Check the logs", "end:no-report"]]],
    ["regression", [["Went right", null]]],
  ]);
  // A role with no task isn't listed.
  assert.deepEqual(tasksByRole(frozen, { development: ["as_d"], heldOut: [] }).map((r) => r.role), ["development"]);
  // The names the improver's container knew them by, as their titles.
  assert.deepEqual(titlesByName({ "turn-aaa": "as_d", "turn-bbb": "as_gone" }, frozen), { "turn-aaa": "Check the data" });
  assert.equal(countsBeside({ passed: 1, failed: 0, unavailable: 0, base: { n: 1, passed: 0, failed: 1, unavailable: 0 } }), "1 of 1 passed, the base 0 of 1 passed");
  assert.equal(taskbenchEvaluationLine("held-out", { benchmark: "taskbench", passed: 1, failed: 1, unavailable: 1 }), "TaskBench, held out: 1 of 3 passed, 1 couldn't be measured (MROS's own checks)");
  assert.equal(taskbenchEvaluationLine("held-out", { passed: 1 }), null, "JobBench's are shown as they were");
  // R1.6d: a held-out task kept though not independent is its own group, with why, and its
  // evaluation never reads as held out.
  const kept = { ...frozen, tasks: { ...frozen.tasks, as_x: { ...task("as_x", "heldOut", "Check the notes", ["end:no-report"]), exposed: "run run_1 developed on it" } } };
  const groups = tasksByRole(kept, { development: ["as_d"], heldOut: ["as_h"], exposed: ["as_x"] });
  assert.deepEqual(groups.map((r) => r.role), ["development", "heldOut", "exposed"]);
  assert.match(groups[2].label, /not independent of the target, kept at your request \(reported apart, never as generalization\)/);
  assert.equal(groups[2].tasks[0].exposed, "run run_1 developed on it");
  assert.equal(groups[1].tasks[0].exposed, null);
  assert.equal(taskbenchEvaluationLine("exposed", { benchmark: "taskbench", passed: 1, failed: 0, unavailable: 0 }), "TaskBench, held out though not independent (never generalization): 1 of 1 passed (MROS's own checks)");
});

test("a TaskBench run with no results says why: still going, or nothing to evaluate", async () => {
  const { noResults } = await import("../src/taskbench.ts");
  assert.match(noResults("running", false), /going/);
  assert.match(noResults("queued", false), /going/);
  assert.match(noResults("done", false), /adopted nothing/);
  assert.match(noResults("failed", true), /wrote no results/);
});

test("TaskBench's counts from a run stopped short say they are no result", async () => {
  const { countsBeside } = await import("../src/taskbench.ts");
  assert.equal(countsBeside({ passed: 1, failed: 0, unavailable: 0, base: { n: 1, passed: 0, failed: 1, unavailable: 0 }, complete: false }), "1 of 1 passed, the base 0 of 1 passed, from a run stopped short (no result)");
  assert.doesNotMatch(countsBeside({ passed: 1, failed: 0, unavailable: 0, complete: true }), /stopped short/);
});

test("an objective can move to its profile's harness, and its history says so", async () => {
  const { canMove, harnessLine, amendmentLine } = await import("../src/amendments.ts");
  const v1 = { id: "hv_1", name: "baseline", digest: "aaa" };
  const v2 = { id: "hv_2", name: "agg1", digest: "bbb" };
  const amended = { id: "am_1", from: v1, to: v2, approval: "appr_1", at: 0, verified: true };
  assert.equal(canMove({ now: v1, made: v1, profile: v2, amendments: [] }), true);
  assert.equal(canMove({ now: v2, made: v1, profile: v2, amendments: [amended] }), false, "already there");
  assert.equal(canMove({ now: v1, made: v1, profile: null, amendments: [] }), false, "no profile");
  assert.equal(canMove({ now: v1, made: v1, profile: v2, amendments: [{ ...amended, verified: false }] }), false, "a changed amendment stops it");
  assert.equal(harnessLine({ now: v2, made: v1, profile: v2, amendments: [amended] }), "Harness: “agg1” (moved from “baseline” by amendment)");
  assert.equal(harnessLine({ now: v1, made: v1, profile: v1, amendments: [] }), "Harness: “baseline”");
  assert.match(amendmentLine(amended), /Moved from “baseline” to “agg1”: new assignments run it, running ones kept theirs/);
});

test("a ticket's history and its objective's amendments read in the order they happened", async () => {
  const { inTimeOrder } = await import("../src/amendments.ts");
  const v1 = { id: "hv_1", name: "baseline", digest: "aaa" };
  const v2 = { id: "hv_2", name: "agg1", digest: "bbb" };
  const moved = { id: "am_1", from: v1, to: v2, approval: "appr_1", at: 3, verified: true };
  const statuses = [{ id: "st_1", at: 1 }, { id: "st_2", at: 5 }];
  const ids = (entries: { item: { id: string } }[]) => entries.map((e) => e.item.id);
  assert.deepEqual(ids(inTimeOrder(statuses, (s) => s.at, [moved])), ["st_1", "am_1", "st_2"], "the move between the statuses around it");
  assert.deepEqual(ids(inTimeOrder([{ id: "st_3", at: 3 }], (s) => s.at, [moved])), ["st_3", "am_1"], "at the same moment, the status first");
  assert.deepEqual(inTimeOrder(statuses, (s) => s.at, []).map((e) => e.kind), ["status", "status"]);
});

test("a moved objective's attempts each name the version they ran", async () => {
  const { versionName } = await import("../src/amendments.ts");
  const v1 = { id: "hv_1", name: "baseline", digest: "aaa" };
  const v2 = { id: "hv_2", name: "agg1", digest: "bbb" };
  const moved = { now: v2, made: v1, profile: v2, amendments: [{ id: "am_1", from: v1, to: v2, approval: "appr_1", at: 0, verified: true }] };
  assert.equal(versionName(moved, "hv_1"), "baseline");
  assert.equal(versionName(moved, "hv_2"), "agg1");
  assert.equal(versionName({ ...moved, amendments: [] }, "hv_1"), null, "never moved: nothing to tell apart");
  assert.equal(versionName(moved, null), null);
});

test("a profile's improvement memory reads in words: its lessons, what each carries, its versions", async () => {
  const { hasMemory, memoryHeadline, provenanceLine, versionLine } = await import("../src/memory.ts");
  const entry = (turn: string, run: string, provenance: string[]) => ({
    mode: "agg", task: "turn-x", turn, ticket: `tk_${turn}`, title: "Check the data", run, cue: "c", lesson: "l", evidence: "e", confidence: "", files: {}, digest: "d",
    provenance: provenance.map((t) => ({ turn: t, ticket: `tk_${t}` })),
  });
  assert.equal(hasMemory({ profile: "h3", current: null, entries: [], versions: [], problem: null }), false, "nothing to show");
  const v = { id: "mem_1234567890abcdef99", parent: null, run: "run_aaaaaaaaaaaaaaaa", at: 0, verified: true, added: ["agg/as_1"], refused: [], entries: 2 };
  const m = { profile: "h3", current: v.id, entries: [entry("as_1", "run_a", ["as_1"]), entry("as_2", "run_b", ["as_2", "as_1"])], versions: [v], problem: null };
  assert.equal(memoryHeadline(m), "2 lessons from 2 runs (version mem_1234567890ab). Each seeds the profile's later runs, unless a run evaluates what it carries.");
  assert.match(provenanceLine(m.entries[0]), /no other lesson/);
  assert.match(provenanceLine(m.entries[1]), /carry 1 more turn \(as_1\): a run evaluating any of them is seeded without it/);
  assert.equal(versionLine(v), "mem_1234567890ab from run run_aaaaaaaaaaaa: 1 lesson added");
  assert.match(versionLine({ ...v, verified: false, refused: [{ why: "x" }] }), /1 refused · changed outside MROS$/);
  const changed = { ...m, current: null, problem: "its newest version mem_x doesn't verify: it was changed outside MROS, so none of it is used" };
  assert.equal(hasMemory(changed), true, "a problem is shown");
  assert.equal(memoryHeadline(changed), "Its newest version mem_x doesn't verify: it was changed outside MROS, so none of it is used.");
});

test("a run's seed says what its improver got of the memory, and that some was left out", async () => {
  const { seedLine } = await import("../src/memory.ts");
  assert.equal(seedLine(null), null, "a run from before improvement memory says nothing");
  assert.equal(seedLine({ version: null, digest: null, seeded: [], dropped: [] }), "Its profile had no lessons: its improver started with an empty library.");
  const s = { key: "agg/as_1", mode: "agg", task: "turn-x", turn: "as_1", ticket: "tk_1", title: "Check the data", run: "run_aaaaaaaaaaaaaaaaaa", digest: "d", cue: "c", provenance: [] };
  assert.equal(seedLine({ version: "mem_1234567890abcdef", digest: "x", seeded: [s], dropped: [] }), "Its improver was seeded with 1 lesson from its profile's lessons (mem_1234567890ab): “Check the data” (from run run_aaaaaaaaaaaa).");
  assert.equal(seedLine({ version: "mem_1234567890abcdef", digest: "x", seeded: [], dropped: [{ key: "k", title: "t", run: "r", why: "w" }] }), "Its improver got none of its profile's lessons (mem_1234567890ab), 1 left out (below).");
});

test("an adopted harness's catalog skills read in words: kept in full, dropped, its own", async () => {
  const { armSkillsLine } = await import("../src/taskbench.ts");
  assert.equal(armSkillsLine({ arm: 1, task: "t", mode: "agg", skills: { kept: ["orx-beta"], own: [], dropped: ["orx-alpha"], restored: ["skills/orx-beta/references/notes.md"] } }), "Adopted harness 1's skills, kept in full: orx-beta (1 file Harness² doesn't carry restored); dropped: orx-alpha");
  assert.equal(armSkillsLine({ arm: 2, task: "t", mode: "agg", skills: { kept: [], own: ["mine"], dropped: [], restored: [] } }), "Adopted harness 2's skills, its own: mine");
  assert.equal(armSkillsLine({ arm: 1, task: "t", mode: "agg", skills: { kept: [], own: [], dropped: [], restored: [] } }), null, "nothing of a catalog to say");
  assert.equal(armSkillsLine({ arm: 1, task: "t", mode: "agg" }), null, "a run from before R1.7");
});

test("profiles: R1.9b's refreshed version reads as not evaluated, its system prompt refreshed", () => {
  assert.match(adoptableLabel({ id: "hv_1", name: "H3 test agent, its system prompt refreshed", digest: "abcdef0123456789", notEvaluated: true, refreshed: true }), /not evaluated: its system prompt refreshed from its definition/);
});

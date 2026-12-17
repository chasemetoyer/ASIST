// U1.4, batch 5: the side panel's panes with what the throwaway MROS can't make: research objectives,
// a choice card, an agent's experiment and a pending calibration card. Each answers a read in place of
// the server, A MOCK, said in each test's and image's name. Each is built in the shape the server
// sends, not from the UI's types alone: src/engine/research_plan.rs (`list`, `view`, `choice_card`),
// src/engine/r3_plan.rs (`status`), src/research.rs (`view_of`), src/store.rs (`Approval`,
// `Experiment`) and src/api.rs (a project's files). All of it is synthetic.
import type { Page } from "@playwright/test";

const hex = (c: string) => c.repeat(32);

export const ROOT = { continued: `tk_${hex("c")}`, choosing: `tk_${hex("d")}` };
export const TITLE = { continued: "Does a count bonus help an agent reach the goal? (a mock)", choosing: "Which memory size reaches the goal soonest? (a mock)" };
export const CHOICE_CARD = `appr_${hex("e")}`;
export const CALIBRATION_CARD = `appr_${hex("f")}`;
export const ID = { source: `rr_${hex("1")}`, q1: `rr_${hex("2")}`, q2: `rr_${hex("3")}`, novelty: `rr_${hex("4")}`, supported: `rr_${hex("5")}`, overstated: `rr_${hex("6")}`, design: `rr_${hex("7")}` };

/** An approval card as src/store.rs serializes it. */
export function approval(id: string, kind: string, title: string, detail: string, subject: Record<string, unknown>, extra: Record<string, unknown> = {}) {
  const now = Date.now();
  return { id, kind, title, detail, subject, subjectSha256: "a".repeat(64), estimate: {}, estimateUsd: 0, maxUsd: 0, status: "pending", requestedBy: "engine", createdAt: now - 600_000, expiresAt: now + 86_400_000 - 600_000, decidedAt: null, consumedAt: null, spentUsd: 0, ...extra };
}

/** A research record as src/research.rs's `view_of` gives it. */
function record(id: string, kind: string, body: Record<string, unknown>, extra: Record<string, unknown> = {}) {
  return { id, rootId: ROOT.choosing, kind, version: 1, lineage: id, replaces: null, body, verification: { status: "checked" }, author: "agent", ticketId: `tk_${hex("9")}`, profileId: "novelty-analyst", model: "muse-spark-1.3", createdAt: Date.now() - 3_600_000, verified: true, newest: true, judgments: [], ...extra };
}

const candidates = [
  {
    question: ID.q1, text: "Does a larger episodic memory cut the steps to the goal after the maze changes?", rank: 1, version: 1, ticket: `tk_${hex("a")}`, ticketStatus: "done",
    novelty: { established: true, verdict: "partly-explored", record: ID.novelty, version: 1, coverage: { searches: 14, byField: { "reinforcement learning": 9, robotics: 5 }, venuesByField: { robotics: ["CoRL"] }, readInFull: 3, chased: 2 }, judged: null },
    quality: { state: "clear", requiresReview: [ID.overstated] },
  },
  {
    question: ID.q2, text: "Does a count bonus help after the goal moves?", rank: 2, version: 1, ticket: `tk_${hex("b")}`, ticketStatus: "failed",
    novelty: { established: false, why: "its assessment's ticket failed" },
    quality: null,
  },
];

/** The choice card, as `choice_card` words it. */
export function choiceCard() {
  const lines = [
    `1. “${candidates[0].text}” (rank 1, ${ID.q1} version 1): its novelty verdict: partly-explored (${ID.novelty}). MROS's coverage: 14 searches; by field: reinforcement learning 9, robotics 5 (venues: CoRL); 3 works read in full; the citations of 2 works followed. MROS's claim judge held none of its claims; 1 require review.`,
    `2. “${candidates[1].text}” (rank 2, ${ID.q2} version 1): novelty not established: its assessment's ticket failed. Retry its ticket in the window before you choose, or choose another.`,
  ];
  const detail = `MROS's research plan for “${TITLE.choosing}” surveyed its topic and assessed the novelty of 2 candidate questions. Choose one in the window: the plan then forms hypotheses for it. You may decline them all for another round. It spends no money.\n${lines.join("\n")}\nMROS's semantic judge isn't built yet (R2.5): these verdicts' relevance and coverage gaps are not judged.`;
  return approval(CHOICE_CARD, "research-choice", `Choose the research question for “${TITLE.choosing}” (round 1 of 2)`, detail, { objective: ROOT.choosing, round: 1, candidates }, { estimate: { spendsMoney: false } });
}

function views(projectName: string) {
  const now = Date.now();
  const supported = record(ID.supported, "claim", { kind: "finding", text: "Agents with a count bonus reached the goal in fewer steps on the fixed maze.", links: [{ source: ID.source, quote: "fewer steps" }] }, {
    verification: { status: "verified", links: [{ link: 0, source: ID.source, status: "verified", where: "its section 4" }] },
    judgments: [{ aspect: "support", item: "0", outcome: "judged", verdict: { verdict: "supports", passageKind: "reported-result" }, judge: { model: "muse-spark-1.3", promptVersion: "p3", calibration: "cal_1" }, verified: true, by: "mros" }],
    standing: { standing: "supports", why: "MROS verified its evidence and the calibrated judge found it supported" },
    critic: { record: `rr_${hex("8")}`, assessment: "supported" },
  });
  const overstated = record(ID.overstated, "claim", { kind: "finding", text: "A count bonus always helps after the goal moves.", links: [{ source: ID.source, quote: "helps" }] }, {
    verification: { status: "verified", links: [{ link: 0, source: ID.source, status: "verified", where: "its abstract", abstractOnly: true }] },
    judgments: [{ aspect: "support", item: "0", outcome: "judged", verdict: { verdict: "partly-supports", passageKind: "reported-result", reason: "The passage says it helped on one maze, not always." }, judge: { model: "muse-spark-1.3", promptVersion: "p3", calibration: "cal_1" }, verified: true, by: "mros" }],
    standing: { standing: "overstated", why: "the calibrated judge found it overstated" },
    restsOnRevised: [ID.supported],
    disagreements: [{ critic: { record: `rr_${hex("8")}`, assessment: "supported" }, judge: "overstated", at: now - 60_000, verified: true, resolved: null }],
  });
  const design = record(ID.design, "design", {
    arms: [{ name: "small", role: "control" }, { name: "large", role: "treatment", change: "an episodic memory of 64 steps" }], seeds: 20, uncertainty: "the pilot's variance",
    analysis: { test: "Welch's t", alpha: 0.05, effectSize: { value: 0.5, grounds: [ID.supported] }, variance: { value: "from the pilot", grounds: [] } },
  }, {
    rootId: ROOT.continued, version: 2,
    verification: { status: "checked", figures: { power: { computed: true, value: 0.34, d: 0.5, n: 20, alpha: 0.05, sided: "two", test: "Welch's t" }, label: "exploratory", compute: { where: "cpu", arms: 2, runsPerArm: 20, runs: 40, hoursPerRun: 0.005, hoursInAll: 0.2 }, gpu: null } },
  });
  const source = record(ID.source, "source", { title: "Count-based exploration in changing mazes", ids: ["arXiv:2401.00001"], venue: "CoRL", date: "2024", abstractOnly: true }, { author: "mros" });
  const q1 = record(ID.q1, "question", { rank: 1, text: candidates[0].text, motivation: [ID.source] });
  const q2 = record(ID.q2, "question", { rank: 2, text: candidates[1].text, motivation: [ID.source] });
  const step = (seq: number, kind: string, stage: string, detail: Record<string, unknown> = {}) => ({ seq, kind, stage, round: 1, detail, at: now - (10 - seq) * 600_000 });
  const choosing = {
    root: ROOT.choosing, records: [source, q1, q2],
    plan: { plan: { rounds: 2, candidates: 2 }, status: { state: "waiting-for-your-choice" }, card: choiceCard(), steps: [step(1, "stage", "survey", { ticket: `tk_${hex("9")}` }), step(2, "stage", "novelty"), step(3, "asked", "choice", { approval: CHOICE_CARD })] },
    quality: { held: [] }, continuation: null,
  };
  const continued = {
    root: ROOT.continued, records: [{ ...supported, rootId: ROOT.continued }, { ...overstated, rootId: ROOT.continued }, design],
    plan: {
      plan: { rounds: 2 },
      status: { state: "continued", plan: "r3", continuation: `cn_${hex("2")}`, stage: "r3-implementation", started: true, round: 1, part: null, stopped: { stage: "r3-implementation", diagnosis: "the Experimental Engineer's ticket failed: its tests didn't pass", held: null, at: now - 300_000 }, forReview: null },
      card: null,
      steps: [step(1, "continued", "continued"), step(2, "stage", "r3-implementation", { ticket: `tk_${hex("8")}` }), step(3, "stopped", "r3-implementation", { diagnosis: "the Experimental Engineer's ticket failed: its tests didn't pass" })],
    },
    chain: {
      holds: false, question: ID.q1, failing: 1, problems: [], outside: [],
      records: [{ record: ID.q1, kind: "question", version: 1, role: "the question you chose" }, { record: ID.design, kind: "design", version: 2, role: "the reviewed design" }],
      claims: [
        { claim: ID.overstated, version: 1, kind: "finding", text: "A count bonus always helps after the goal moves.", standing: "overstated", passes: false, why: "the calibrated judge found it overstated", citedBy: [ID.design] },
        { claim: ID.supported, version: 1, kind: "finding", text: "Agents with a count bonus reached the goal in fewer steps on the fixed maze.", standing: "supports", passes: true, why: "MROS verified it and the calibrated judge found it supported", citedBy: [ID.design] },
      ],
    },
    quality: { held: [] },
    continuation: {
      id: `cn_${hex("2")}`, approval: `appr_${hex("3")}`, plan: "r3", project: { id: `proj_${hex("4")}`, name: projectName }, limits: { usd: 80 }, expiresAt: now + 13 * 86_400_000, verified: true, at: now - 86_400_000,
      r2: { design: ID.design, review: `rr_${hex("5")}`, question: ID.q1, chain: { holds: false, failing: 12, problems: [] }, used: {} },
    },
  };
  return { choosing, continued };
}

/** The Research pane's reads: two objectives in this project, one waiting for your choice and one
 *  continued into R3 and stopped; the list words the continued one as the server's list does. */
export async function researchMocks(page: Page, projectId: string, projectName: string) {
  const v = views(projectName);
  const now = Date.now();
  await page.route("**/api/research", (r) => r.fulfill({ json: { objectives: [
    { root: ROOT.continued, title: TITLE.continued, projectId, createdAt: now - 2 * 86_400_000, state: "continued", stage: "r3-implementation", outcome: null },
    { root: ROOT.choosing, title: TITLE.choosing, projectId, createdAt: now - 3_600_000, state: "waiting-for-your-choice", stage: null, outcome: null },
  ] } }));
  await page.route(`**/api/research/${ROOT.choosing}`, (r) => r.fulfill({ json: v.choosing }));
  await page.route(`**/api/research/${ROOT.continued}`, (r) => r.fulfill({ json: v.continued }));
}

/** The judge's calibration card, pending, added to the approvals read. */
export async function calibrationCardMock(page: Page) {
  const card = approval(CALIBRATION_CARD, "judge-calibration", "Calibrate MROS's claim judge (a mock)", "Runs the judge, as configured, once on its sealed calibration set of 40 cases, through the metered gateway. Its verdicts count only if it passes.", { judge: { provider: "meta", model: "muse-spark-1.3" } }, { requestedBy: "user", estimateUsd: 0.31, maxUsd: 0.4, estimate: { worstCaseUsd: 0.36 } });
  await page.route("**/api/approvals", async (r) => {
    const response = await r.fetch();
    const json = await response.json();
    await r.fulfill({ response, json: { ...json, approvals: [card, ...json.approvals] } });
  });
}

/** Experiments as src/store.rs serializes them: a parent and its child, an agent's, and a failed run. */
export async function experimentMocks(page: Page, projectId: string) {
  const now = Date.now();
  const e = (n: string, slug: string, title: string, extra: Record<string, unknown> = {}) => ({
    id: `exp_${hex(n)}`, projectId, parentId: null, slug, title, kind: "baseline", hypothesis: "", command: "python3 run.py", config: {}, seed: 1, backend: "local", interpretation: "", envKeys: [], origin: null, archivedAt: null,
    createdAt: now - 7_200_000, updatedAt: now - 3_600_000, status: "done", runCount: 2, lastRunAt: now - 3_600_000, lastRunId: `run_${hex(n)}`, ...extra,
  });
  const experiments = [
    e("1", "count-bonus", "Count bonus on the fixed maze (a mock)"),
    e("2", "count-bonus-moved", "Count bonus after the goal moves (a mock)", { parentId: `exp_${hex("1")}`, kind: "variant", status: "failed", runCount: 1 }),
    e("3", "memory-sweep", "Memory size and steps to goal (an agent's, a mock)", { origin: { ticket: `tk_${hex("7")}`, branch: "orx/memory-sweep", workspace: "agent-workspace" }, runCount: 0, status: "idle", lastRunAt: null, lastRunId: null }),
  ];
  await page.route(`**/api/projects/${projectId}/experiments`, (r) => (r.request().method() === "GET" ? r.fulfill({ json: { experiments } }) : r.continue()));
  return experiments;
}

/** A project's files: a small tree, and one file's text. */
export async function fileMocks(page: Page, projectId: string) {
  const tree = [
    { name: "data", path: "data", kind: "dir", children: [{ name: "results.csv", path: "data/results.csv", kind: "file", bytes: 64 }] },
    { name: "README.md", path: "README.md", kind: "file", bytes: 80 },
    { name: "config.json", path: "config.json", kind: "file", bytes: 24 },
    { name: "run.py", path: "run.py", kind: "file", bytes: 120 },
  ];
  await page.route(`**/api/projects/${projectId}/files`, (r) => r.fulfill({ json: { root: "/synthetic/project", tree, truncated: false } }));
  const text = 'import json, os\n\nconfig = json.loads(os.environ.get("MROS_CONFIG", "{}"))\nprint("METRIC steps=412")\n';
  await page.route(`**/api/projects/${projectId}/file?*`, (r) => r.fulfill({ json: { path: "run.py", text, bytes: text.length, truncated: false } }));
}

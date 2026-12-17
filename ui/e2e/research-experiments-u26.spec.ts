// U2.6: Research's workflow, Experiments' run charts and Settings' line of state
// (docs/U2-6-RESEARCH-EXPERIMENTS-SETTINGS.md §5), in WebKit on the throwaway MROS. At your store's volume, from
// reads answered in flight: A MOCK, said in each test's name. The plan: R2's, continued into R3 and stopped at
// evidence repair, its 30 steps over 13 stages, as yours. The experiment: 4 runs, one of them with an 18-value loss
// series and one with 2. Settings is the throwaway MROS's own.
import { test, expect, type Page } from "@playwright/test";
import { api, origin, state, tabTo } from "./helpers";

const ROOT = `tk_${"e".repeat(32)}`;
const EXP = `exp_${"f".repeat(32)}`;
const pane = (view: string) => `?pane=${encodeURIComponent(JSON.stringify({ kind: "home", view }))}`;
let project = "", chat = "";

test.beforeAll(async ({ request }) => {
  const p = await api(request, "POST", "/api/projects", { name: "Workflow fixture" });
  project = (p.project ?? p).id;
  const c = await api(request, "POST", `/api/projects/${project}/chats`, {});
  chat = (c.chat ?? c).id;
});

test.afterAll(async ({ request }) => {
  await api(request, "PUT", "/api/settings", { theme: "system", density: "compact", textScale: 100 });
});

test.afterEach(async ({ page }) => {
  await page.unrouteAll({ behavior: "ignoreErrors" });
});

/** Your plan's shape: R2's 27 steps (its stages, its stops, its two cards and your choice, its end), then R3's 3. */
async function yourPlan(page: Page) {
  const now = Date.now();
  let seq = 0;
  const step = (kind: string, stage: string) => ({ seq: ++seq, kind, stage, round: 1, detail: {}, at: now - (40 - seq) * 3_600_000 });
  const steps = [
    step("stage", "survey"), step("stopped", "survey"), step("stage", "survey"), step("stage", "novelty"),
    step("asked", "choice"), step("asked", "choice"), step("chosen", "choice"),
    step("stage", "hypotheses"), step("stopped", "hypotheses"), step("stage", "hypotheses"), step("stopped", "hypotheses"),
    step("stage", "critique"), step("stopped", "critique"), step("stage", "critique"), step("stopped", "critique"), step("stage", "critique"),
    step("stage", "revision"), step("stage", "contribution"), step("stopped", "contribution"), step("stage", "contribution"),
    step("stage", "design"), step("stopped", "design"), step("stage", "design-review"), step("stopped", "design-review"),
    step("stage", "design-revision"), step("stage", "design-rereview"), step("ended", "ended"),
    step("continued", "r3-repair"), step("stage", "r3-repair"), step("stopped", "r3-repair"),
  ];
  const view = {
    root: ROOT,
    records: [],
    plan: {
      plan: {},
      status: { state: "continued", stage: "r3-repair", started: true, round: 1, stopped: { stage: "r3-repair", diagnosis: "held claims (a mock)", held: null, at: now - 3_600_000 }, forReview: [] },
      card: null,
      steps,
    },
    continuation: {
      id: `cn_${"6".repeat(32)}`, approval: `ap_${"7".repeat(32)}`, plan: "r3", project: { id: project, name: "Workflow fixture" }, limits: { usd: 80 }, expiresAt: now + 11 * 86_400_000,
      r2: { design: `rr_${"8".repeat(32)}`, review: `rr_${"9".repeat(32)}`, question: `rr_${"a".repeat(32)}`, chain: { holds: false, failing: 12, problems: [] }, used: {} },
    },
  };
  await page.route("**/api/research", (r) => r.fulfill({ json: { objectives: [{ root: ROOT, title: "Workflow fixture (a mock)", projectId: project, createdAt: now - 3 * 86_400_000, state: "continued", stage: "r3-repair", outcome: null }] } }));
  await page.route(`**/api/research/${ROOT}`, (r) => r.fulfill({ json: view }));
  return steps;
}

for (const [width, textScale] of [[1280, 100], [1000, 90]] as const) {
  test(`the plan's workflow at your volume: R2 one done stage, evidence repair stopped and current, the rest to come, R3's loops beside their stages (${width} px, ${textScale}%; the plan mocked)`, async ({ page, request }) => {
    await api(request, "PUT", "/api/settings", { theme: "light", density: "compact", textScale });
    await page.setViewportSize({ width, height: 800 });
    await yourPlan(page);
    await page.goto(state().url);
    await page.goto(`${origin()}/projects/${project}/chats/${chat}${pane("research")}`);
    await page.getByRole("list", { name: "Research objectives" }).getByRole("button", { name: /Workflow fixture/ }).click();
    const flow = page.locator("[data-plan-workflow]");
    await expect(flow).toHaveAttribute("open", "");
    await expect(flow.locator("> summary")).toHaveText("Its workflow · Evidence repair, stopped · stage 2 of 13");
    const stages = flow.locator("[data-workflow-stage]");
    await expect(stages).toHaveCount(13);
    await expect(stages.first()).toHaveAttribute("data-workflow-stage", "r2");
    await expect(stages.first()).toContainText("R2 · its 11 stages done");
    const repair = flow.locator('[data-workflow-stage="r3-repair"]');
    await expect(repair).toHaveAttribute("data-current", "true");
    await expect(repair).toContainText("Evidence repair · stopped · each held claim's own member · 3 steps");
    await expect(flow.locator('[data-status="queued"]')).toHaveCount(11);
    await expect(flow.locator("[data-workflow-loop]")).toHaveCount(3);
    await expect(flow.locator('[data-workflow-loop="r3-code-review"]')).toContainText("at most 2 times");
    await expect(flow.locator('[data-workflow-loop="r3-design-review"]')).toContainText("at most 3 rounds");
    await expect(flow.locator('[data-workflow-loop="r3-decision"]')).toContainText("at most once");
  });
}

test("a stage's steps, from the keyboard: its count opens Its steps, at its first step, marked (the plan mocked)", async ({ page }) => {
  const steps = await yourPlan(page);
  await page.goto(state().url);
  await page.goto(`${origin()}/projects/${project}/chats/${chat}${pane("research")}`);
  await page.getByRole("list", { name: "Research objectives" }).getByRole("button", { name: /Workflow fixture/ }).click();
  const list = page.locator("[data-plan-steps]");
  await expect(list).not.toHaveAttribute("open", "");
  const link = page.locator('[data-workflow-steps="r3-repair"]');
  await tabTo(page, link);
  await page.keyboard.press("Enter");
  await expect(list).toHaveAttribute("open", "");
  const first = steps.find((s) => s.stage === "r3-repair")!.seq;
  await expect(list.locator(`[data-step-seq="${first}"]`)).toHaveAttribute("data-marked", "true");
  await expect(list.locator(`[data-step-seq="${first}"]`)).toBeInViewport();
  // R2's count: all 27 of its steps, from its first.
  await page.locator('[data-workflow-steps="r2"]').click();
  await expect(page.locator('[data-workflow-steps="r2"]')).toHaveText("27 steps");
  await expect(list.locator('[data-step-seq="1"]')).toHaveAttribute("data-marked", "true");
});

/** An experiment as yours: 4 runs over a day, one with an 18-value loss series, one with 2, two with none. */
async function yourExperiment(page: Page) {
  const now = Date.now();
  const at = (h: number) => now - h * 3_600_000;
  const runs = [
    { id: `run_${"1".repeat(32)}`, status: "done", startedAt: at(26), finishedAt: at(25.5), metrics: { loss: 0.31, series: { loss: Array.from({ length: 18 }, (_, i) => Number((1 / (i + 2)).toFixed(3))) } } },
    { id: `run_${"2".repeat(32)}`, status: "failed", startedAt: at(20), finishedAt: at(19.9), metrics: { series: {} } },
    { id: `run_${"3".repeat(32)}`, status: "done", startedAt: at(8), finishedAt: at(7.6), metrics: { loss: 0.42, series: { loss: [0.6, 0.42] } } },
    { id: `run_${"4".repeat(32)}`, status: "cancelled", startedAt: at(2), finishedAt: at(1.95), metrics: { series: {} } },
  ];
  const entry = {
    id: EXP, title: "Your experiment's shape (a mock)", slug: "a-mock", command: "python3 run.py", config: {}, project: { id: project, name: "Workflow fixture" }, phases: [],
    runs: runs.map((r) => ({ id: r.id, status: r.status, backend: "local", startedAt: r.startedAt, finishedAt: r.finishedAt, phase: null, phaseFrom: "none", sweep: null })), citedBy: [],
  };
  await page.route((u) => u.pathname === "/api/experiments", (r) => r.fulfill({ json: { experiments: [entry], count: 1, next: null } }));
  await page.route((u) => u.pathname === `/api/experiments/${EXP}/runs`, (r) => r.fulfill({ json: { runs: runs.map((x) => ({ ...x, experimentId: EXP, exitCode: 0, sourceRev: null, backend: "local", command: "python3 run.py", logPath: "", failure: null, queuedAt: x.startedAt, pid: null, runDir: null, manifest: {}, logSha256: null, cancelRequested: false })) } }));
  return runs;
}

test("an experiment's runs as charts: its 4 runs over time, each bar marking its row; its loss series a line per run, its values as a table (the experiment mocked)", async ({ page }) => {
  const runs = await yourExperiment(page);
  await page.goto(state().url);
  await page.goto(`${origin()}/experiments?open=${EXP}`);
  const chart = page.locator("[data-runs-chart]");
  await expect(chart.locator("[data-run-bar]")).toHaveCount(4);
  await expect(chart.locator(`[data-run-bar="${runs[1].id}"]`)).toContainText("failed · 6 min");
  await chart.locator(`[data-run-bar="${runs[2].id}"]`).click();
  await expect(page.locator(`tr[data-run="${runs[2].id}"]`)).toHaveAttribute("data-marked", "true");
  await expect(page.locator("tr[data-marked]")).toHaveCount(1);
  const metrics = page.locator("[data-run-metrics]");
  await expect(metrics.locator("[data-series]")).toHaveCount(2);
  await expect(metrics).toContainText("run_11111111 (n=18)");
  await expect(metrics).toContainText("run_33333333 (n=2)");
  const values = metrics.locator("[data-run-values]");
  await values.locator("> summary").click();
  await expect(values.locator("[data-values-row]")).toHaveCount(2);
  await expect(values.locator(`[data-values-row="${runs[2].id}"]`)).toContainText("0.6, 0.42");
  // Its run's id marks the run's row, its source row, as a bar does.
  await values.locator(`[data-values-row="${runs[0].id}"]`).getByRole("button").click();
  await expect(page.locator(`tr[data-run="${runs[0].id}"]`)).toHaveAttribute("data-marked", "true");
  await expect(metrics.locator("[data-last-values]")).toContainText("its last values, loss 0.31");
});

test("Settings: its line of state in the page's own figures, and each section's link bringing it to the top (real)", async ({ page, request }) => {
  await api(request, "PUT", "/api/settings", { theme: "light", density: "compact", textScale: 100 });
  await page.goto(state().url);
  await page.goto(`${origin()}/settings`);
  const harnesses = (await api(request, "GET", "/api/harnesses")).harnesses as { installed: boolean }[];
  const judge = await api(request, "GET", "/api/judge");
  const n = harnesses.length;
  await expect(page.locator("[data-state-line]")).toHaveText(
    `The light theme, compact rows, text at 100% · ${harnesses.filter((h) => h.installed).length} of ${n} harness${n === 1 ? "" : "es"} available · the claim judge: ${judge.vouching ? "a calibration holds, so its verdicts count" : "no calibration holds, so its verdicts don't count"}.`,
  );
  const links = page.getByRole("navigation", { name: "Settings' sections" }).getByRole("button");
  await expect(links).toHaveText(["Appearance", "Rail", "Agents", "Research", "Storage", "About"]);
  for (const [label, heading] of [["Appearance", "Appearance"], ["Agents", "Agents"], ["Storage", "Storage"], ["Research", "Research"], ["About", "About"]] as const) {
    await links.filter({ hasText: label }).click();
    // At the top, or as near as the page lets it come: a section near the page's end stops where the page does.
    await page.waitForTimeout(200);
    const at = await page.evaluate((h) => {
      const scroller = document.querySelector("[data-scroll-region]") as HTMLElement;
      const el = [...document.querySelectorAll("main h2, main h3")].find((x) => x.textContent === h)!;
      return { top: Math.round(el.getBoundingClientRect().top - scroller.getBoundingClientRect().top), atEnd: scroller.scrollTop + scroller.clientHeight >= scroller.scrollHeight - 1 };
    }, heading);
    // In view: never scrolled past the top.
    expect((at.top >= -2 && at.top <= 48) || (at.atEnd && at.top >= 0 && at.top < 800), `${label}: ${JSON.stringify(at)}`).toBe(true);
  }
});

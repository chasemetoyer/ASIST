// U1.4, batch 5: the side panel's panes, Research, Experiments, Files and Artifacts (docs/U1-4-VIEWS.md
// §3, §4 and its batch 5 addendum), in WebKit on the throwaway MROS. It can't make a research objective,
// a choice card, an agent's experiment or a pending calibration card, so where a test needs one it
// answers that read itself (e2e/paneMocks.ts): AGAINST AN INTERCEPTED READ, A MOCK, said in its name.
// Nothing here spends: a write that would (Choose, Another round, End the plan) goes to an intercepted
// route, never the server, and a calibration is never approved or started.
import { test, expect, type Page, type APIRequestContext } from "@playwright/test";
import { api, origin, state } from "./helpers";
import { CALIBRATION_CARD, CHOICE_CARD, ID, ROOT, TITLE, calibrationCardMock, experimentMocks, fileMocks, researchMocks } from "./paneMocks";

const AC45 = "This needs you at the MROS window: approving, denying, pausing or cancelling spends money or changes what runs, so the window's presence secret must be here. Open MROS from the app.";
const NEEDS_WINDOW = "This needs the MROS window: your choice, another round, resuming and your reviews are yours alone.";

test.afterEach(async ({ page }) => {
  await page.unrouteAll({ behavior: "ignoreErrors" });
});

const pane = (view: string) => `?pane=${encodeURIComponent(JSON.stringify({ kind: "home", view }))}`;
async function projectWithChat(request: APIRequestContext) {
  const project = (await api(request, "POST", "/api/projects", { name: `U1.4 panes ${Date.now()}` })).project as { id: string; name: string };
  const chat = (await api(request, "POST", `/api/projects/${project.id}/chats`, {})).chat as { id: string };
  return { project, path: `/projects/${encodeURIComponent(project.id)}/chats/${encodeURIComponent(chat.id)}` };
}
async function open(page: Page, path: string, withPresence = false) {
  await page.goto("about:blank");
  if (withPresence) await page.goto(`${origin()}${path}${new URL(state().url).hash}&presence=${state().presence}`);
  else {
    await page.goto(state().url);
    await page.goto(`${origin()}${path}`);
  }
}
const describedText = async (page: Page, el: import("@playwright/test").Locator) => {
  const id = await el.getAttribute("aria-describedby");
  expect(id, "it points to an explanation").toBeTruthy();
  return page.locator(`[id="${id}"]`).innerText();
};
const panel = (page: Page) => page.getByRole("complementary", { name: "Side panel" });

test("Research: the choice card is on the shared card, with its title, detail, ceiling and expiry (RP-58); without you, Choose and Another round are off, pointing to the pane's words, and End the plan isn't (against intercepted reads, a mock)", async ({ page, request }) => {
  const { project, path } = await projectWithChat(request);
  await researchMocks(page, project.id, project.name);
  let ended = false;
  await page.route(`**/api/approvals/${CHOICE_CARD}/deny`, (r) => { ended = true; return r.fulfill({ json: { approval: { id: CHOICE_CARD, status: "denied" } } }); });
  await open(page, path + pane("research"));
  await panel(page).getByRole("button").filter({ hasText: TITLE.choosing }).click();
  const card = page.locator(`[data-choice-card="${CHOICE_CARD}"]`);
  await expect(card).toBeVisible();
  await expect(card.getByText(`Choose the research question for “${TITLE.choosing}” (round 1 of 2)`)).toBeVisible();
  // Its detail keeps its line breaks: one line a candidate.
  const detail = card.getByText(/^MROS's research plan for/);
  expect(await detail.innerText()).toMatch(/\n1\. “.*\n2\. “/s);
  // Its records' long ids break, rather than running past the card in the narrow pane.
  expect(await detail.evaluate((el) => el.scrollWidth - el.clientWidth)).toBeLessThanOrEqual(1);
  await expect(card.locator("[data-ceiling]")).toContainText("ceiling");
  await expect(card.locator("[data-ceiling]")).toContainText(/expires in/);
  // No single Approve and no Decline: nothing beside its body, which keeps the card's width.
  await expect(card.getByRole("button", { name: /^Approve/ })).toHaveCount(0);
  await expect(card.locator(":scope > div").locator(":scope > div")).toHaveCount(1);
  await expect(card.locator("li[data-candidate]")).toHaveCount(2);
  const [first, second] = await card.locator("li[data-candidate]").all();
  const choose = first.getByRole("button", { name: "Choose this question" });
  await expect(choose).toBeDisabled();
  expect(await describedText(page, choose)).toBe(NEEDS_WINDOW);
  const another = card.getByRole("button", { name: "Another round (it spends money)" });
  await expect(another).toBeDisabled();
  expect(await describedText(page, another)).toBe(NEEDS_WINDOW);
  // A candidate whose novelty isn't established, after a warning mark.
  await expect(second.locator('[data-established="false"] [data-tone="warn"]')).toHaveCount(1);
  await expect(first.locator('[data-established="true"] [data-tone]')).toHaveCount(0);
  // A source known only from its abstract, after a warning mark.
  await expect(panel(page).getByText("known only from its abstract").locator("xpath=..").locator('[data-tone="warn"]')).toHaveCount(1);
  // End the plan doesn't need you, as before.
  const end = card.getByRole("button", { name: "End the plan" });
  await expect(end).toBeEnabled();
  await end.click();
  await expect.poll(() => ended).toBe(true);
});

test("Research: with you at the window, Choose sends your choice and Another round asks for one, as before (against intercepted reads and writes, a mock)", async ({ page, request }) => {
  const { project, path } = await projectWithChat(request);
  await researchMocks(page, project.id, project.name);
  const sent: Record<string, unknown>[] = [];
  await page.route(`**/api/research/${ROOT.choosing}/choose`, (r) => { sent.push({ to: "choose", ...r.request().postDataJSON() }); return r.fulfill({ json: {} }); });
  await page.route(`**/api/research/${ROOT.choosing}/decline`, (r) => { sent.push({ to: "decline", ...r.request().postDataJSON() }); return r.fulfill({ json: { declined: 2, anotherRound: true } }); });
  await open(page, path + pane("research"), true);
  await panel(page).getByRole("button").filter({ hasText: TITLE.choosing }).click();
  const card = page.locator(`[data-choice-card="${CHOICE_CARD}"]`);
  await expect(card.locator("li[data-candidate]")).toHaveCount(2);
  const [first, second] = await card.locator("li[data-candidate]").all();
  await expect(second.getByRole("button", { name: "Choose this question" })).toBeDisabled();
  await first.getByRole("button", { name: "Choose this question" }).click();
  await expect.poll(() => sent.length).toBe(1);
  expect(sent[0]).toEqual({ to: "choose", approvalId: CHOICE_CARD, question: await first.getAttribute("data-candidate") });
  await card.getByRole("button", { name: "Another round (it spends money)" }).click();
  await expect.poll(() => sent.length).toBe(2);
  expect(sent[1]).toEqual({ to: "decline", approvalId: CHOICE_CARD });
});

test("Research: a continued objective's line reads its plan's real state, and the list says what it shows (RP-3, PS-8; against intercepted reads, a mock)", async ({ page, request }) => {
  const { project, path } = await projectWithChat(request);
  await researchMocks(page, project.id, project.name);
  await open(page, path + pane("research"));
  const line = page.locator(`[data-objective-line="${ROOT.continued}"]`);
  // The list alone gives "R3, the implementation: it starts once its continuation's judgments land."
  await expect(line).toContainText("R3, the implementation: stopped. The Experimental Engineer's ticket failed: its tests didn't pass.");
  await expect(line).not.toContainText("judgments land");
  await expect(page.locator('[data-capped="research"]')).toHaveText("2 research objectives in this project, from MROS's newest 200 objectives.");
});

test("Research: an opened continued objective: Resume is off without you, pointing to the pane's words; the chain's failing claim and an exploratory design after warning marks; each claim's standing after its mark (against intercepted reads, a mock)", async ({ page, request }) => {
  const { project, path } = await projectWithChat(request);
  await researchMocks(page, project.id, project.name);
  await open(page, path + pane("research"));
  await panel(page).getByRole("button").filter({ hasText: TITLE.continued }).click();
  const resume = panel(page).getByRole("button", { name: "Resume the plan" });
  await expect(resume).toBeDisabled();
  expect(await describedText(page, resume)).toBe(NEEDS_WINDOW);
  const chain = panel(page).locator('[data-chain="fails"]');
  await expect(chain).toBeVisible();
  await expect(chain.locator("[data-tone]")).toHaveCount(0);
  await expect(chain.locator("xpath=..").locator("ul > li").first().locator('[data-tone="warn"]')).toHaveCount(1);
  await expect(panel(page).locator('[data-design-label="exploratory"] [data-tone="warn"]')).toHaveCount(1);
  await panel(page).getByText("Claims, each at its three levels").click();
  await expect(panel(page).locator('[data-standing="good"] [data-tone="ok"]')).toHaveCount(1);
  await expect(panel(page).locator('[data-standing="warn"] [data-tone="warn"]')).toHaveCount(1);
  // The overstated claim: its standing, its citing a revised claim and its open disagreement, each after a warning mark.
  await expect(panel(page).locator(`[id="claim-${ID.overstated}"] [data-tone="warn"]`)).toHaveCount(3);
  await expect(panel(page).locator(`[id="claim-${ID.supported}"] [data-tone]`)).toHaveCount(1);
  const review = panel(page).getByRole("combobox", { name: "Your review of this claim" }).first();
  await expect(review).toBeDisabled();
  expect(await describedText(page, review)).toBe("Your review needs the MROS window.");
});

test("Research: the judge's calibration card is on the shared card, its detail on it and no Decline, its button under it in the narrow pane; without you, AC-45's words once (RP-16, RP-14; the card a mock)", async ({ page, request }) => {
  const { path } = await projectWithChat(request);
  await calibrationCardMock(page);
  await open(page, path + pane("research"));
  const judge = panel(page).locator("[data-judge]");
  const card = judge.locator(`[data-judge-card="${CALIBRATION_CARD}"]`);
  await expect(card).toBeVisible();
  await expect(card.getByText(/^Runs the judge, as configured, once on its sealed calibration set/)).toBeVisible();
  await expect(judge.getByText("What the approval covers")).toHaveCount(0);
  const approve = card.getByRole("button", { name: /^Approve its calibration \(\$0\.40\)$/ });
  await expect(approve).toBeDisabled();
  await expect(card.getByRole("button", { name: /^Decline/ })).toHaveCount(0);
  expect(await describedText(page, approve)).toBe(AC45);
  await expect(judge.locator("[data-why-presence]")).toHaveCount(1);
  // Stacked: the button sits under the card's title, not squeezing it.
  const title = await card.getByText("Calibrate MROS's claim judge (a mock)").boundingBox();
  const button = await approve.boundingBox();
  expect(button!.y).toBeGreaterThanOrEqual(title!.y + title!.height);
  for (const other of await judge.getByRole("button", { name: /^Judge with / }).all()) {
    await expect(other).toBeDisabled();
    expect(await describedText(page, other)).toBe(AC45);
  }
  await expect(judge.locator("[data-vouching] [data-tone]")).toHaveCount(1);
});

test("Experiments: an agent's experiment says where its code is, and the files control says it opens the project's files (EP-21); a failed run's card carries a mark (against an intercepted read, a mock)", async ({ page, request }) => {
  const { project, path } = await projectWithChat(request);
  await experimentMocks(page, project.id);
  await open(page, path + pane("experiments"));
  const list = panel(page).getByRole("list", { name: "Experiments" });
  await expect(list.getByText("Its code is the last commit of its branch, orx/memory-sweep, which Files doesn't show.", { exact: false })).toBeVisible();
  // The first row's time isn't cut in the narrow pane.
  expect(await list.locator("li").first().locator("[data-last-run]").evaluate((el) => el.scrollWidth - el.clientWidth)).toBeLessThanOrEqual(0);
  await expect(panel(page).getByRole("button", { name: /^Browse code/ })).toHaveCount(0);
  // The filter keeps its name, its placeholder's, on the shared field.
  await panel(page).getByRole("button", { name: "Filter experiments" }).click();
  await expect(panel(page).getByRole("textbox", { name: "Filter by name or status" })).toBeVisible();
  await panel(page).getByRole("button", { name: "Filter experiments" }).click();
  await panel(page).getByRole("group", { name: "Experiment view" }).getByRole("button", { name: "Tree" }).click();
  const failed = panel(page).locator(".react-flow__node").filter({ hasText: "count-bonus-moved" });
  await expect(failed.locator('[data-runs="failed"] [data-tone="bad"]')).toHaveCount(1);
  await expect(panel(page).locator(".react-flow__node").filter({ hasText: "count-bonus" }).first().locator('[data-runs="ran"] [data-tone="ok"]')).toHaveCount(1);
  await expect(failed.getByRole("button", { name: "Open the project's files, from count-bonus-moved" })).toHaveText("Files");
  await panel(page).getByRole("group", { name: "Experiment view" }).getByRole("button", { name: "Table" }).click();
  await panel(page).getByRole("button", { name: "Open the project's files, from count-bonus", exact: true }).click();
  await expect(panel(page).getByRole("tab", { name: /Files/ })).toHaveAttribute("aria-selected", "true");
});

test("Experiments: a run that failed says so in the dock's log after a red mark; a failed create says so (those failures a mock)", async ({ page, request }) => {
  const { project, path } = await projectWithChat(request);
  const experiments = await experimentMocks(page, project.id);
  const failedExp = experiments[1];
  const now = Date.now();
  const run = { id: `run_${"2".repeat(32)}`, experimentId: failedExp.id, status: "failed", exitCode: 1, sourceRev: "0123456789abcdef", backend: "local", command: "python3 run.py", logPath: "/synthetic", metrics: {}, failure: "it exited with status 1 (a mock)", startedAt: now - 3_600_000, finishedAt: now - 3_590_000, queuedAt: null, pid: null, runDir: null, manifest: { command: "python3 run.py", seed: 1, config: {}, source: { head: "0123456789abcdef", branch: "main", dirty: false, status: [], untracked: [], patch: null }, environment: { os: "macOS", osVersion: "26.3", arch: "arm64", mrosVersion: "0.2.0", tools: {}, injectedKeys: [] } }, logSha256: null, cancelRequested: false };
  await page.route(`**/api/experiments/${failedExp.id}/runs`, (r) => r.fulfill({ json: { runs: [run] } }));
  const text = "Traceback (most recent call last):\nValueError: a synthetic failure\n";
  await page.route(`**/api/runs/${run.id}/log?*`, (r) => {
    const first = new URL(r.request().url()).searchParams.get("offset") === "0";
    return r.fulfill({ json: { text: first ? text : "", offset: text.length, done: true, run } });
  });
  await page.route(`**/api/projects/${project.id}/experiments`, (r) => (r.request().method() === "POST" ? r.fulfill({ status: 500, json: { error: "The experiment couldn't be made (a mock)." } }) : r.fallback()));
  await open(page, path + pane("experiments"));
  await panel(page).getByRole("button", { name: failedExp.title, exact: true }).click();
  const dock = page.locator("[data-dock]");
  await expect(dock.getByText("it exited with status 1 (a mock)").locator("xpath=..").locator('[data-tone="bad"]')).toHaveCount(1);
  await panel(page).getByRole("button", { name: "New experiment" }).click();
  await panel(page).getByRole("textbox", { name: "Title" }).fill("A synthetic experiment");
  await panel(page).getByRole("textbox", { name: "Command" }).fill("python3 run.py");
  await panel(page).getByRole("button", { name: "Create experiment" }).click();
  await expect(panel(page).getByRole("alert")).toHaveText("The experiment couldn't be made (a mock).");
});

test("Files: file icons carry no hue, and a file's preview is at 12 px (against intercepted reads, a mock)", async ({ page, request }) => {
  const { project, path } = await projectWithChat(request);
  await fileMocks(page, project.id);
  await open(page, path + pane("files"));
  await expect(panel(page).getByRole("button", { name: "run.py" })).toBeVisible();
  await expect(panel(page).locator("svg.text-blue, svg.text-amber, svg.text-purple, svg.text-teal")).toHaveCount(0);
  await panel(page).getByRole("button", { name: "run.py" }).click();
  await expect(panel(page).locator("pre")).toHaveCSS("font-size", "12px");
  await expect(panel(page).locator("pre")).toContainText("METRIC steps=412");
});

test("Files: Private files' Save is off without you, pointing to why, and its box stays editable (SP-15, your \"Gate it\"); with you, a save that fails says so after a red mark (that failure a mock)", async ({ page, request }) => {
  const { project, path } = await projectWithChat(request);
  await open(page, path + pane("files"));
  await panel(page).getByRole("group", { name: "File view" }).getByRole("button", { name: "Private" }).click();
  await panel(page).getByRole("textbox", { name: "Private file patterns" }).fill("data/synthetic/");
  const off = panel(page).getByRole("button", { name: "Save" });
  await expect(off).toBeDisabled();
  expect(await describedText(page, off)).toBe(AC45);
  await page.route(`**/api/projects/${project.id}/private-files`, (r) => (r.request().method() === "PUT" ? r.fulfill({ status: 500, json: { error: "The patterns couldn't be saved (a mock)." } }) : r.fallback()));
  await open(page, path + pane("files"), true);
  await panel(page).getByRole("group", { name: "File view" }).getByRole("button", { name: "Private" }).click();
  await panel(page).getByRole("textbox", { name: "Private file patterns" }).fill("data/synthetic/");
  const save = panel(page).getByRole("button", { name: "Save" });
  await expect(save).toBeEnabled();
  await save.click();
  const alert = panel(page).getByRole("alert");
  await expect(alert).toHaveText("The patterns couldn't be saved (a mock).");
  await expect(alert.locator("svg.text-red")).toHaveCount(1);
});

test("Batch 5's panes, restyled: axe in both themes, and nothing scrolls sideways (real; the research and experiments states against intercepted reads, mocks)", async ({ page, request }) => {
  const { project, path } = await projectWithChat(request);
  const states: [string, string, ((p: Page) => Promise<void>)?, ((p: Page) => Promise<void>)?][] = [
    ["files", pane("files")],
    ["artifacts", pane("artifacts")],
    ["experiments (a mock)", pane("experiments"), undefined, async (p) => void (await experimentMocks(p, project.id))],
    ["experiments' tree (a mock)", pane("experiments"), async (p) => panel(p).getByRole("group", { name: "Experiment view" }).getByRole("button", { name: "Tree" }).click(), async (p) => void (await experimentMocks(p, project.id))],
    ["research (a mock)", pane("research"), undefined, async (p) => { await researchMocks(p, project.id, project.name); await calibrationCardMock(p); }],
    ["a continued objective (a mock)", pane("research"), async (p) => panel(p).getByRole("button").filter({ hasText: TITLE.continued }).click(), async (p) => researchMocks(p, project.id, project.name)],
    ["the choice card (a mock)", pane("research"), async (p) => panel(p).getByRole("button").filter({ hasText: TITLE.choosing }).click(), async (p) => researchMocks(p, project.id, project.name)],
  ];
  for (const theme of ["light", "dark"] as const) {
    await api(request, "PUT", "/api/settings", { theme });
    for (const [name, query, then, before] of states) {
      if (before) await before(page);
      await open(page, path + query);
      if (then) await then(page);
      await page.waitForTimeout(800);
      // The tab strip scrolls sideways when full, by U1.3's design (SP-4); no other box may.
      const sideways = await page.evaluate(() => [...document.querySelectorAll<HTMLElement>("aside, aside *")]
        .filter((el) => el.tagName !== "PRE" && el.getAttribute("role") !== "tablist" && /(auto|scroll)/.test(getComputedStyle(el).overflowX) && el.scrollWidth > el.clientWidth + 1)
        .map((el) => `${el.tagName}.${String(el.className).slice(0, 50)} ${el.scrollWidth}/${el.clientWidth}`));
      expect(sideways, `${name} ${theme}`).toEqual([]);
      const { default: AxeBuilder } = await import("@axe-core/playwright");
      const r = await new AxeBuilder({ page }).analyze();
      expect(r.violations.filter((v) => v.impact === "serious" || v.impact === "critical").map((v) => `${v.id}: ${v.nodes.map((n) => n.target.join(" ")).join("; ")}`), `${name} ${theme}`).toEqual([]);
      await page.unrouteAll({ behavior: "ignoreErrors" });
    }
  }
  await api(request, "PUT", "/api/settings", { theme: "system" });
});

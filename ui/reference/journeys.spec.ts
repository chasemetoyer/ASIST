// U1.4's last step, part 2 (docs/U1-4-VIEWS.md §8, and its addendum before the last step): the master
// plan's Journeys 1–6 (docs/I1-U1-MASTER-PLAN.md §5), walked in WebKit on a throwaway MROS with scripted
// runtimes and synthetic fixtures. Each screen is recorded with a banner saying so, which this test adds
// above the page; it is never part of the app. Where the throwaway MROS can't make a screen's data
// without a paid run, the read is answered in flight, A MOCK, said on the banner. Nothing here approves
// a card that would spend, or starts work. The keyboard walks of Journeys 3 and 6 stay in
// e2e/journeys.spec.ts. Run with MROS_JOURNEYS_DIR naming the output folder (images and their text).
import { test, expect, type Page } from "@playwright/test";
import { mkdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { api, origin, scripted, setUp, state } from "../e2e/helpers";
import { researchMocks, TITLE } from "../e2e/paneMocks";

const OUT = process.env.MROS_JOURNEYS_DIR ?? "";
const pane = (view: string) => `?pane=${encodeURIComponent(JSON.stringify({ kind: "home", view }))}`;
// A scripted objective whose follow-up blocks, as the reference images' fixtures have it.
const plan = {
  attempts: [{ report: { kind: "ready", summary: "planned", followUps: [{ title: "Gather the data", objective: "Find the data" }, { title: "Use the data", objective: "Use it", dependsOn: [0] }] } }],
  children: { attempts: [{ report: { kind: "blocked", summary: "stuck", reason: "no data for this part" } }] },
};

async function go(page: Page, path: string) {
  await page.goto(`${origin()}${path}`);
  await page.waitForLoadState("networkidle").catch(() => undefined);
  await page.evaluate(() => document.fonts?.ready);
  await page.waitForTimeout(400);
}

const shots: { file: string; journey: number; banner: string; mock: boolean }[] = [];
/** The screen as it stands, under a banner saying it's synthetic (and a mock, where it is). */
async function shot(page: Page, journey: number, file: string, banner: string, mock = false) {
  await page.evaluate(({ text, mock }) => {
    document.getElementById("synthetic-banner")?.remove();
    if (!document.getElementById("synthetic-banner-style")) {
      const style = document.createElement("style");
      style.id = "synthetic-banner-style";
      // The app fills the window from #root; it moves down to leave the banner its own strip.
      style.textContent = "#root { height: calc(100% - 32px) !important; margin-top: 32px; }";
      document.head.appendChild(style);
    }
    const d = document.createElement("div");
    d.id = "synthetic-banner";
    d.setAttribute("aria-hidden", "true");
    d.textContent = text;
    Object.assign(d.style, { position: "fixed", top: "0", left: "0", right: "0", height: "32px", zIndex: "2147483647", display: "flex", alignItems: "center", padding: "0 12px", font: "600 13px/1 -apple-system, system-ui, sans-serif", background: mock ? "#7c2d12" : "#1f2937", color: "#ffffff", whiteSpace: "nowrap", overflow: "hidden", textOverflow: "ellipsis" });
    document.body.appendChild(d);
    // Scrolling an element into view can scroll the window itself; only the panes should scroll.
    if (document.scrollingElement) document.scrollingElement.scrollTop = 0;
  }, { text: `${mock ? "SYNTHETIC, A MOCK" : "SYNTHETIC"} · Journey ${journey}: ${banner}`, mock });
  await page.waitForTimeout(300);
  await page.screenshot({ path: join(OUT, `${file}.png`), animations: "disabled", caret: "hide", mask: [page.getByRole("group", { name: /^Terminal/ }), page.locator("[data-private-path]")], maskColor: "#7f7f7f" });
  writeFileSync(join(OUT, `${file}.txt`), await page.locator("body").innerText());
  shots.push({ file, journey, banner, mock });
}

test("Journeys 1–6, recorded: each screen synthetic, and a mock where it says so", async ({ browser, request }) => {
  test.skip(!OUT, "MROS_JOURNEYS_DIR names the folder for the journeys' screens");
  test.setTimeout(600_000);
  mkdirSync(OUT, { recursive: true });
  // Synthetic fixtures only.
  await setUp(request, "novelty-analyst");
  const profile = await api(request, "GET", "/api/agents/profiles/novelty-analyst");
  const versionId = (profile.profile?.active?.version?.id ?? profile.active?.version?.id) as string;
  const versionName = (await api(request, "GET", `/api/harness-versions/${versionId}`)).version.name as string;
  const harnessRuns = await api(request, "POST", "/api/test/synthetic/harness-runs", { version: versionId, profile: "novelty-analyst" });
  const memory = await api(request, "POST", "/api/test/synthetic/memory");
  const sweep = await api(request, "POST", "/api/test/synthetic/sweep");
  await api(request, "POST", "/api/test/synthetic/spend");
  const root = await scripted(request, "Reference objective", plan, ["done", "blocked"]);
  const blockedOf = async () => ((await api(request, "GET", `/api/tickets?objective=${root}&limit=100`)).tickets as { ticket: { id: string }; status: string }[]).find((t) => t.status === "blocked")?.ticket.id;
  await expect.poll(blockedOf, { timeout: 30_000 }).toBeTruthy();
  const project = (await api(request, "POST", "/api/projects", { name: "Journeys project" })).project as { id: string; name: string };
  const chat = (await api(request, "POST", `/api/projects/${project.id}/chats`, {})).chat as { id: string };
  const chatPath = `/projects/${encodeURIComponent(project.id)}/chats/${encodeURIComponent(chat.id)}`;

  const context = await browser.newContext({ viewport: { width: 1280, height: 832 }, deviceScaleFactor: 1, colorScheme: "light" });
  await context.addInitScript(() => {
    try { localStorage.setItem("mros:theme", "light"); } catch { /* the color scheme is light too */ }
  });
  const page = await context.newPage();
  // A step whose element never comes fails within 30 s, rather than at the test's end.
  page.setDefaultTimeout(30_000);
  await page.goto(state().url);

  // Journey 1: launching a research objective. Its live team needs paid model calls, so past the form
  // and its card the screens are mocks.
  await go(page, "/agents");
  await page.getByRole("button", { name: "New objective" }).click();
  await page.getByRole("textbox", { name: "Title" }).fill("Does a count bonus help after the goal moves? (synthetic)");
  await page.getByRole("textbox", { name: "Objective" }).fill("Find whether a count-based exploration bonus still helps an agent reach the goal once the goal moves.");
  // The scripted runtime (test builds only), so the card asks for no paid agent.
  await page.getByLabel("Runtime", { exact: true }).selectOption("script");
  await page.getByLabel("Scenario", { exact: true }).fill(JSON.stringify({ attempts: [{ report: { kind: "ready", summary: "planned" } }] }));
  await shot(page, 1, "J1-1-the-objective-form", "the New objective form, filled in, on the scripted test runtime (the Agent Control Center)");
  await page.getByRole("button", { name: "Ask for approval" }).click();
  const mandate = page.locator("[data-objective-card]");
  await expect(mandate).toBeVisible({ timeout: 20_000 });
  await mandate.scrollIntoViewIfNeeded();
  await shot(page, 1, "J1-2-the-mandate-card", "its mandate card, a scripted test objective's (so no team or judge): its limits and spending, approved with you at the window. Not approved here");
  const cardId = await mandate.getAttribute("data-objective-card");
  await researchMocks(page, project.id, project.name);
  await go(page, chatPath + pane("research"));
  await page.getByRole("complementary", { name: "Side panel" }).getByRole("button").filter({ hasText: TITLE.choosing }).click();
  await expect(page.locator("[data-choice-card]")).toBeVisible();
  await shot(page, 1, "J1-3-your-choice-of-question", "the plan's steps and your choice of question, on its card (the Research pane)", true);
  await go(page, chatPath + pane("research"));
  await page.getByRole("complementary", { name: "Side panel" }).getByRole("button").filter({ hasText: TITLE.continued }).click();
  await expect(page.locator("[data-chain]")).toBeVisible();
  await shot(page, 1, "J1-4-the-chain-and-the-design", "later: rule 9 over the chain, the design and its claims, a stopped plan's Resume", true);
  await page.unrouteAll({ behavior: "ignoreErrors" });
  await go(page, "/memory");
  await shot(page, 1, "J1-5-research-memory", "Research Memory lists records with their standings (the synthetic memory fixture, not this objective's)");
  if (cardId) await api(request, "POST", `/api/approvals/${cardId}/deny`, undefined, true);

  // Journey 2: investigating a scientific claim (the synthetic memory fixture).
  await go(page, `/memory?open=${memory.claim}`);
  await shot(page, 2, "J2-1-the-claim-inspector", "a claim from its chip: its text, evidence, MROS's check, the judge's verdict, the Critic, your reviews, its standing");
  await page.getByRole("button", { name: "Read the passage" }).click();
  await expect(page.locator("[data-passage]")).toBeVisible();
  await shot(page, 2, "J2-2-the-stored-passage", "the stored passage, its quote marked: step 2 from the claim");
  await page.getByRole("heading", { name: "Its citations" }).evaluate((el) => el.scrollIntoView({ block: "start" }));
  await shot(page, 2, "J2-3-its-citations", "its citations, as a graph and in words");

  // Journey 3: monitoring autonomous work (a scripted objective whose follow-up blocks).
  await go(page, "/agents");
  await shot(page, 3, "J3-1-at-a-glance", "the Control Center's summary: profiles, spend, and what needs you");
  await page.getByText("1 blocked ticket", { exact: true }).click();
  await expect(page).toHaveURL(/\/tasks\?open=|\/tasks$/);
  await page.waitForTimeout(800);
  await shot(page, 3, "J3-2-the-blocked-tickets-cause", "one click on \"1 blocked ticket\": its cause, reported by its agent, in the Task Explorer");
  await go(page, `/agents?ticket=${root}`);
  await shot(page, 3, "J3-3-the-objective", "the objective's panel: its tickets, their states, and its spend");

  // Journey 4: reviewing an agent improvement. Its request, candidate and adoption cards need a paid
  // run, so they're mocks; the candidate is never an improvement demonstrated.
  await go(page, "/harness");
  await shot(page, 4, "J4-1-the-lineage", "Harness Evolution: each profile's versions and where they came from");
  await page.getByRole("button").filter({ hasText: versionName }).first().click();
  await expect(page.locator(`[data-evidence="${versionId}"]`)).toBeVisible();
  await shot(page, 4, "J4-2-a-versions-evidence", "a version's evidence: its turns, quality records, TaskBench runs and adoptions");
  const now = Date.now();
  const card = (n: string, kind: string, title: string, subject: Record<string, unknown>, maxUsd: number) => ({ id: `ap_${n.repeat(32)}`, kind, title: `${title} (a mock)`, detail: "Synthetic, added to the reads in flight.", subject, estimate: {}, estimateUsd: maxUsd, maxUsd, status: "pending", requestedBy: "user", createdAt: now, expiresAt: now + 86_400_000, decidedAt: null, consumedAt: null, spentUsd: 0 });
  const candidate = { versionId: `hv_${"e".repeat(32)}`, name: "Candidate (a mock)", digest: "f".repeat(32), runId: `run_${"1".repeat(32)}`, task: "t1", mode: "agg", stage: "s1", kind: "candidate", accepted: true, adopted: false, status: "evaluated", verified: true, builtOn: versionId, verdict: { ok: true, roles: ["prompt"] }, heldOut: [{ n: 4, meanPoints: 60, difference: 5, criteriaDifference: null, baselineVersionId: versionId }], adoptable: true };
  const improvement = harnessRuns.improvement as string;
  await page.route(`**/api/improvements/${improvement}`, (r) => (r.request().method() === "GET" ? r.fulfill({ json: {
    improvement: { id: improvement, benchmark: "jobbench", profileId: "novelty-analyst", targetVersionId: versionId, createdAt: now, target: versionName, editable: ["prompt"], status: "awaiting-approval", runIds: [], spentUsd: 0, limitUsd: 5 },
    request: { benchmark: "jobbench", profileId: "novelty-analyst", targetVersionId: versionId, editable: ["prompt"], roles: {}, tasks: { development: ["t1"], heldOut: ["t2"] }, repeats: 1, k: 1, mode: "parallel", limits: { usd: 5, wallClockMinutes: 60 }, allowIncomplete: false, contributorOptIn: false },
    verified: true, profile: { id: "novelty-analyst", name: "Novelty Analyst" }, approvals: [card("5", "improvement-run", "Run the improvement", {}, 2.5)], runs: [], candidates: [candidate], pause: "",
  } }) : r.continue()));
  const adoption = card("6", "harness-adoption", "Adopt the candidate into Novelty Analyst", { profile: "novelty-analyst", version: candidate.versionId }, 0);
  await page.route("**/api/approvals", async (r) => {
    if (r.request().method() !== "GET") return r.continue();
    const response = await r.fetch();
    const json = await response.json();
    await r.fulfill({ response, json: { ...json, approvals: [adoption, ...json.approvals] } });
  });
  await go(page, "/harness");
  await page.locator(`[data-run-card="ap_${"5".repeat(32)}"]`).evaluate((el) => el.scrollIntoView({ block: "center" }));
  await shot(page, 4, "J4-3-the-request-card", "an improvement's request card: its price, approved with you at the window", true);
  await page.locator(`[data-adoption-card="ap_${"6".repeat(32)}"]`).evaluate((el) => el.scrollIntoView({ block: "center" }));
  await shot(page, 4, "J4-4-a-candidate-and-its-adoption-card", "a candidate and its adoption card: never an improvement demonstrated", true);
  await page.unrouteAll({ behavior: "ignoreErrors" });

  // Journey 5: inspecting an experiment (the synthetic sweep fixture).
  await go(page, "/experiments");
  await shot(page, 5, "J5-1-the-experiments", "the Experiment Explorer: every project's experiments");
  await go(page, `/experiments?open=${sweep.experiment}`);
  await shot(page, 5, "J5-2-an-experiment", "an experiment: its runs, each run's provenance and outcome");
  const grid = page.locator("[data-sweep]").first();
  if (await grid.count()) {
    await grid.scrollIntoViewIfNeeded();
    await shot(page, 5, "J5-3-its-sweep", "a sweep: its shards and its arms × seeds grid, a cut shard's seeds marked censored, with why");
  }

  // Journey 6: returning after interruption. The restart is this MROS's own start; the check against
  // an independent record is the engine's (see the README).
  const starts = (await api(request, "GET", "/api/event-log?kinds=mros-started&limit=20")).events as { seq: number }[];
  await api(request, "PUT", "/api/ui-state", { timelineSeenSeq: Math.max(...starts.map((e) => e.seq)) - 1 });
  await go(page, "/activity");
  const away = page.getByRole("region", { name: "Since you were away" });
  await expect(away).toContainText("MROS started");
  await shot(page, 6, "J6-1-since-you-were-away", "Activity's \"Since you were away\": MROS's start and what it recovered, then what ended or waits");
  await away.getByRole("button", { name: "Mark as seen" }).click();
  await expect(away).toHaveCount(0);
  await shot(page, 6, "J6-2-marked-as-seen", "after Mark as seen: the timeline, from where you left off");

  writeFileSync(join(OUT, "shots.json"), JSON.stringify(shots, null, 1));
  await context.close();
});

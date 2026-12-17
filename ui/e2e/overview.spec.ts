// U2.1: the Overview (docs/U2-1-OVERVIEW.md §4). The five-second test, registered in docs/U2-PLAN.md (79eaa65):
// at launch the app lands on the Overview, and with no scroll its first screen shows each active research
// objective's title, stage and state; each set-up profile's word, with its mark where its state has one; every
// needs-you item; the latest results; and the metered total with each card's bar. In a 1280 × 800 window at
// 100%, light and dark, and in a 1000 × 800 window at 90%.
// Your store's idle shape: a research objective continued into R3 and stopped at evidence repair, its
// continuation ending in 12 days, from an intercepted research list and view (mocks, labelled); one blocked
// ticket shown as the Novelty Analyst's (the list intercepted, a mock; the ticket real). The profiles, the
// other tickets, the results and the spending are the server's own.
import { test, expect, type Page } from "@playwright/test";
import { api, forgetViews, origin, scripted, setUp, state } from "./helpers";

const ROOT = `tk_${"7".repeat(32)}`;
const TITLE = "Intrinsic motivation: a research question (synthetic)";
const DAY = 86_400_000;
const blockedScenario = { attempts: [{ report: { kind: "blocked", summary: "stuck", reason: "no data" } }] };
/** A stop's diagnosis shaped as your R3's (2026-11-09): each held claim with why, then what you can do. */
const heldClaim = (n: number, why: string) => `rr_${String(n).repeat(32).slice(0, 32)}, its passage ${why}`;
const DIAGNOSIS = `MROS's claim judge held 5 of its claims: ${[1, 2, 3, 4].map((n) => heldClaim(n, "supports only part of it: it is overstated, and blocks until narrowed")).join("; ")}; ${heldClaim(5, "contradicts it")}. Review them in the window, which moves the plan on, or resume the plan to run its stage again, revising them to what their passages support`;

const claim = (n: number, status: string, standing: string) => ({
  id: `rr_${String(n).padStart(32, "0")}`, rootId: ROOT, kind: "claim", version: 1, lineage: `rr_${n}`, replaces: null, body: { text: `Claim ${n}` },
  verification: { status }, author: "as_x", ticketId: null, profileId: null, model: null, createdAt: Date.now() - DAY, verified: true, newest: true, judgments: [], standing: { standing, why: "" },
});

async function idleShape(page: Page) {
  const expiresAt = Date.now() + 12 * DAY + 3_600_000;
  await page.route("**/api/research", (r) => r.fulfill({ json: { objectives: [{ root: ROOT, title: TITLE, projectId: null, createdAt: Date.now() - 3 * DAY, state: "continued", stage: "r3-repair", outcome: null }] } }));
  await page.route(`**/api/research/${ROOT}`, (r) => r.fulfill({ json: {
    root: ROOT,
    records: [claim(1, "verified", "supports"), claim(2, "verified", "overstated"), claim(3, "checked", "requires-review")],
    plan: { plan: {}, status: { state: "continued", stage: "r3-repair", started: true, round: 1, stopped: { stage: "r3-repair", diagnosis: DIAGNOSIS, held: null, at: Date.now() - 3_600_000 }, forReview: [] }, card: null, steps: [] },
    quality: null,
    continuation: { id: `cn_${"8".repeat(32)}`, approval: `ap_${"9".repeat(32)}`, plan: "r3", project: { id: "proj_x", name: "R3" }, limits: { usd: 80 }, expiresAt, r2: { design: "rr_d", review: "rr_r", question: "rr_q", chain: { holds: false, failing: 12, problems: [] }, used: {} }, at: Date.now() - 3 * DAY, verified: true },
    chain: null,
  } }));
  // One real blocked ticket, shown as the Novelty Analyst's (a mock): the agents' statuses come from the tickets naming them.
  await page.route((u) => u.pathname === "/api/tickets" && u.searchParams.get("status") === "blocked" && u.searchParams.get("limit") === "500", async (r) => {
    const response = await r.fetch();
    const json = await response.json();
    const tickets = json.tickets.map((t: { ticket: Record<string, unknown> }, i: number) => (i === 0 ? { ...t, ticket: { ...t.ticket, profileId: "novelty-analyst" } } : t));
    await r.fulfill({ response, json: { ...json, tickets } });
  });
}

/** Each agent whose state's word isn't shown with it: its own word for one at work, blocked or waiting, beside its
 *  mark; its group's ("Idle:") for an idle one. Empty when every profile shows its word. */
async function agentWords(page: Page): Promise<string[]> {
  return page.evaluate(() => [...document.querySelectorAll<HTMLElement>("[data-agent]")].flatMap((el) => {
    const state = el.getAttribute("data-agent-state")!;
    const word = state === "idle"
      ? el.closest("[data-agent-group]")?.querySelector("[data-agent-group-word]")?.textContent?.replace(":", "").trim().toLowerCase()
      : el.querySelector("[data-agent-word]")?.textContent?.trim();
    const mark = state === "idle" || !!el.querySelector("svg[data-glyph]");
    return word === state && mark ? [] : [`${el.getAttribute("data-agent")}: ${state}, shown "${word}"${mark ? "" : ", no mark"}`];
  }));
}

/** Each workflow strip's labels as drawn: two on one row never overlap, and the current stage's is whole. */
async function stripLabels(page: Page): Promise<string[]> {
  return page.evaluate(() => {
    const out: string[] = [];
    for (const strip of document.querySelectorAll<HTMLElement>("[data-compact]")) {
      const labels = [...strip.querySelectorAll<HTMLElement>("[data-label]")].map((el) => ({ id: el.dataset.label, r: el.getBoundingClientRect() }));
      for (const [i, a] of labels.entries()) for (const b of labels.slice(i + 1)) {
        if (Math.abs(a.r.top - b.r.top) < 2 && a.r.left < b.r.right - 0.5 && b.r.left < a.r.right - 0.5) out.push(`${a.id} overlaps ${b.id}`);
      }
      const current = strip.querySelector<HTMLElement>("[data-current-label]");
      if (current && current.scrollWidth > current.clientWidth + 1) out.push(`the current stage's label is cut: "${current.textContent}"`);
    }
    return out;
  });
}

/** Whether the element sits whole inside the first screen, the page not scrolled. */
async function inFirstScreen(page: Page, selector: string): Promise<string[]> {
  return page.evaluate((sel) => {
    const out: string[] = [];
    for (const el of document.querySelectorAll<HTMLElement>(sel)) {
      const r = el.getBoundingClientRect();
      if (!(r.top >= 0 && r.bottom <= innerHeight && r.width > 0)) out.push(`${sel} "${el.innerText.slice(0, 40)}" at ${Math.round(r.top)}–${Math.round(r.bottom)} of ${innerHeight}`);
    }
    return out;
  }, selector);
}

/** Your store's volume on 2026-11-08 (read from it, counts only): nine profiles set up, the test agent among them;
 *  two open stagnation proposals, on two profiles; two blocked tickets; version names up to 108 characters; 62
 *  cards with a ceiling. The profiles, proposals and cards are answered in flight: MOCKS, labelled. */
const NINE = ["experimental-engineer", "h3-test-agent", "harness-optimizer", "hypothesis-scientist", "novelty-analyst", "paper-author", "research-critic", "research-scout", "results-analyst"];
async function storeVolume(page: Page) {
  await idleShape(page);
  const long = "the role's text and guardrails, revised after the judge held four claims in two stages (a mock), version";
  await page.route("**/api/agents/profiles", async (r) => {
    const response = await r.fetch();
    const json = await response.json();
    const profiles = json.profiles.map((p: { id: string; name: string }, i: number) => (NINE.includes(p.id) ? { ...p, setUp: true, active: { version: { id: `hv_${String(i).repeat(32)}`, name: `${long} ${i + 2}`, digest: null }, kind: "adopted", at: Date.now() - DAY } } : p));
    await r.fulfill({ response, json: { ...json, profiles } });
  });
  for (const id of ["research-critic", "novelty-analyst"]) {
    const proposal = { id: `sp_${id.length.toString().repeat(32).slice(0, 32)}`, rule: "process", key: "held", generation: 1, profile: id, harnessVersion: "hv_x", runtime: "opencode", says: "Four turns held by the claim judge (a mock).", tickets: 4, evidence: [], cost: null, notCounted: [], createdAt: Date.now() };
    await page.route(`**/api/agents/profiles/${id}/proposals`, (r) => r.fulfill({ json: { profile: id, proposals: [{ proposal, status: "open", dismissedAt: null }], thresholds: {}, notCounted: [] } }));
  }
  // The five latest results, with the longest words your store's kinds give (a mock of the read).
  await page.route((u) => u.pathname === "/api/event-log" && (u.searchParams.get("kinds") ?? "").includes("judge-calibrated"), (r) => r.fulfill({ json: { events: [
    { id: "ev_1", seq: 905, at: Date.now() - 60_000, kind: "harness-version-created", source: "mros", payload: { name: `${long} 11`, stage: "candidate" } },
    { id: "ev_2", seq: 904, at: Date.now() - 3_600_000, kind: "taskbench-outcome", source: "mros", payload: { status: "completed", evaluated: 12 } },
    { id: "ev_3", seq: 903, at: Date.now() - 7_200_000, kind: "quality-recorded", source: "mros", payload: {} },
    { id: "ev_4", seq: 902, at: Date.now() - DAY, kind: "judge-calibrated", source: "judging", payload: { passed: true, results: 37, count: 40 } },
    { id: "ev_5", seq: 901, at: Date.now() - 2 * DAY, kind: "sweep-results", source: "job", payload: { written: 3960, censored: 12, refused: 0 } },
  ], next: null } }));
  await page.route("**/api/spend", async (r) => {
    const response = await r.fetch();
    const json = await response.json();
    json.byApproval = [
      { id: `ap_${"a".repeat(32)}`, kind: "research-continuation", title: `Continue “${TITLE}” into R3 (a mock)`, maxUsd: 80, meteredUsd: 29.07, calls: 120 },
      { id: `ap_${"b".repeat(32)}`, kind: "research-objective", title: `Research objective: ${TITLE} (a mock)`, maxUsd: 55, meteredUsd: 27.28, calls: 300 },
      ...Array.from({ length: 60 }, (_, i) => ({ id: `ap_${i.toString(16).padStart(32, "0")}`, kind: "compat-test", title: `A smaller card ${i} (a mock)`, maxUsd: 1, meteredUsd: 0.5 - i / 200, calls: 1 })),
    ];
    await r.fulfill({ response, json });
  });
}

test.beforeAll(async ({ request }) => {
  await setUp(request, "novelty-analyst");
  await setUp(request, "research-critic");
  await scripted(request, "Overview: blocked", blockedScenario, ["blocked"]);
  await scripted(request, "Overview: blocked, two", blockedScenario, ["blocked"]);
});

test.afterAll(async ({ request }) => {
  await api(request, "PUT", "/api/settings", { theme: "system", density: "compact", textScale: 100 });
});

for (const [width, textScale, theme] of [[1280, 100, "light"], [1280, 100, "dark"], [1000, 90, "light"]] as const) {
  test(`the five-second test: at launch, with no scroll, the first screen shows research, agents, what needs you, the latest results and spending (${width} px, ${textScale}%, ${theme}; your store's idle shape, partly mocked)`, async ({ page, request }) => {
    await api(request, "PUT", "/api/settings", { theme, density: "compact", textScale });
    await page.setViewportSize({ width, height: 800 });
    await idleShape(page);
    await page.goto(state().url);
    await expect(page).toHaveURL(/\/overview$/);
    await expect(page.locator(`[data-objective="${ROOT}"] [data-stage="r3-repair"]`)).toHaveAttribute("data-status", "blocked");
    await expect(page.locator("[data-agent]").first()).toBeVisible();
    await expect(page.locator("[data-spend-total]")).toBeVisible();
    await expect(page.locator("[data-part=results] li, [data-part=results] p").first()).toBeVisible();
    await page.waitForTimeout(300);
    // Research: its title, its stage and state in words, and its strip.
    const objective = page.locator(`[data-objective="${ROOT}"]`);
    await expect(objective).toContainText(TITLE);
    await expect(objective.locator("[data-plan-line]")).toContainText("evidence repair: stopped");
    await expect(objective.locator("[data-plan-line]")).toContainText("Its continuation expires in 12 days");
    // The line says what the judge held; each held claim and what you can do are one step away (found on your app).
    await expect(objective.locator("[data-plan-line]")).toContainText("evidence repair: stopped. MROS's claim judge held 5 of its claims.");
    await expect(objective.locator("[data-plan-line]")).not.toContainText("rr_");
    await expect(objective.locator("[data-plan-more]")).toContainText("Review them in the window", { useInnerText: false });
    await expect(objective.locator("[data-claim-counts]")).toContainText("3 claims · 2 verified by MROS's check · standing: 1 supported, 1 overstated, 1 requires review");
    // Needs you: the stopped continued plan (which the list never reported), and its continuation's end.
    const needs = page.getByRole("region", { name: "Needs you" });
    await expect(needs.locator(`[data-needs="/agents?ticket=${ROOT}"]`).first()).toContainText(`Research plan stopped at evidence repair, for your call: ${TITLE}`);
    await expect(needs.getByRole("button", { name: /Its continuation ends in 12 days: ask to renew/ })).toBeVisible();
    // Agents: each set-up profile's word, its own or its group's; the Novelty Analyst blocked, with its mark.
    await expect(page.locator('[data-agent="novelty-analyst"]')).toHaveAttribute("data-agent-state", "blocked");
    await expect(page.locator('[data-agent="novelty-analyst"] svg[data-glyph="triangle"]')).toHaveCount(1);
    await expect(page.locator('[data-agent="novelty-analyst"] [data-agent-word]')).toHaveText("blocked");
    expect(await agentWords(page)).toEqual([]);
    // The state line says it in one sentence.
    await expect(page.locator("[data-state-line]")).toContainText("Your research objective is stopped at evidence repair and waits on you");
    // All of it in the first screen, the page not scrolled.
    expect(await page.locator("[data-scroll-region]").evaluate((el) => el.scrollTop)).toBe(0);
    const out = [
      ...(await inFirstScreen(page, `[data-objective="${ROOT}"] > div, [data-objective="${ROOT}"] [data-plan-line], [data-objective="${ROOT}"] [data-compact]`)),
      ...(await inFirstScreen(page, "[data-agent]")),
      ...(await inFirstScreen(page, "[data-needs]")),
      ...(await inFirstScreen(page, "[data-result]")),
      ...(await inFirstScreen(page, "[data-spend-total], [data-bar]")),
    ];
    expect(out, `${width} px, ${textScale}%, ${theme}`).toEqual([]);
    expect(await stripLabels(page), "the strip's labels").toEqual([]);
    const results = await page.locator("[data-result]").count();
    const events = (await api(request, "GET", "/api/event-log?kinds=research-recorded,quality-recorded,run-finished,sweep-results,harness-version-created,harness-evaluation-recorded,harness-adopt,taskbench-outcome,refinement-outcome,judge-calibrated&limit=5")).events.length;
    expect(results).toBe(events);
  });
}

for (const [width, textScale, theme] of [[1280, 100, "light"], [1280, 100, "dark"], [1000, 90, "light"]] as const) {
  test(`the five-second test at your store's volume: nine profiles, five things that need you, five results, the cards' bars, all in the first screen (${width} px, ${textScale}%, ${theme}; mocked reads, labelled)`, async ({ page, request }) => {
    await api(request, "PUT", "/api/settings", { theme, density: "compact", textScale });
    await page.setViewportSize({ width, height: 800 });
    await storeVolume(page);
    await page.goto(state().url);
    await expect(page).toHaveURL(/\/overview$/);
    await expect(page.locator("[data-agent]")).toHaveCount(NINE.length);
    expect(await agentWords(page)).toEqual([]);
    await expect(page.getByRole("button", { name: /^1 stagnation proposal open: / })).toHaveCount(2);
    await expect(page.locator(`[data-objective="${ROOT}"] [data-stage="r3-repair"]`)).toHaveAttribute("data-status", "blocked");
    await expect(page.locator("[data-bar]")).toHaveCount(3);
    await expect(page.locator("[data-result]")).toHaveCount(5);
    await page.waitForTimeout(300);
    const needs = await page.locator("[data-needs]").count();
    expect(needs, "the stopped plan, its continuation, the blocked tickets and two proposals").toBeGreaterThanOrEqual(5);
    expect(await page.locator("[data-scroll-region]").evaluate((el) => el.scrollTop)).toBe(0);
    const out = [
      ...(await inFirstScreen(page, `[data-objective="${ROOT}"] > div, [data-objective="${ROOT}"] [data-plan-line], [data-objective="${ROOT}"] [data-compact]`)),
      ...(await inFirstScreen(page, "[data-agent]")),
      ...(await inFirstScreen(page, "[data-needs]")),
      ...(await inFirstScreen(page, "[data-result]")),
      ...(await inFirstScreen(page, "[data-spend-total], [data-bar]")),
    ];
    expect(out, `${width} px, ${textScale}%, ${theme}, at your store's volume`).toEqual([]);
    expect(await stripLabels(page), "the strip's labels").toEqual([]);
  });
}

test("the Overview is the start page, with a link back to where you were; it's never saved as a last location", async ({ page }) => {
  await page.goto(state().url);
  await page.goto(`${origin()}/tasks`);
  await expect(page.getByRole("heading", { name: "Tasks", exact: true }).first()).toBeVisible();
  await page.goto(state().url);
  await expect(page).toHaveURL(/\/overview$/);
  const back = page.locator("[data-back]");
  await expect(back).toHaveText("Back to Tasks");
  await back.click();
  await expect(page).toHaveURL(/\/tasks$/);
  // Opening the Overview again doesn't make it the last location.
  await page.goto(`${origin()}/overview`);
  await page.waitForTimeout(500);
  await page.goto(state().url);
  await expect(page.locator("[data-back]")).toHaveText("Back to Tasks");
});

test("the rail's first entry is the Overview, in no group; its breadcrumb is its own; the palette lists it first", async ({ page }) => {
  await page.goto(state().url);
  const rail = page.getByRole("navigation", { name: "Main" });
  await expect(rail.getByRole("button").first()).toHaveAccessibleName("Overview");
  await expect(rail.getByRole("button", { name: "Overview" })).toHaveAttribute("aria-current", "page");
  await expect(page.getByRole("navigation", { name: "Breadcrumb" })).toHaveText("Overview");
  await page.keyboard.press("Meta+k");
  await expect(page.getByRole("option").first()).toContainText("Overview");
});

test("everything 'At a glance' showed is on the Overview: each spend figure is /api/spend's own, in its disclosure; the engine; your decisions and their explanation; the links", async ({ page, request }) => {
  await page.goto(state().url);
  // Each part named by its heading's words alone; its link sits beside the heading, not inside it.
  const spending = page.getByRole("region", { name: "Spending", exact: true });
  await expect(page.getByRole("region", { name: "Agents", exact: true })).toBeVisible();
  await expect(page.getByRole("region", { name: "Latest results", exact: true })).toBeVisible();
  await expect(spending.locator("[data-spend-total]")).toBeVisible();
  const details = spending.locator("[data-spend-details]");
  await details.locator("summary").click();
  const s = await api(request, "GET", "/api/spend");
  await expect(details.locator('[data-spend="metered"] dd')).toHaveText(`$${s.total.meteredUsd.toFixed(s.total.meteredUsd !== 0 && Math.abs(s.total.meteredUsd) < 0.01 ? 4 : 2)}`);
  await expect(details.getByRole("button", { name: "Refresh" })).toBeVisible();
  await expect(page.locator("[data-engine]")).toContainText("slots working");
  // Each profile's runtime and version (AC-40), in the Agents part's disclosure.
  const runtimes = page.locator("[data-agent-runtimes]");
  await runtimes.locator("summary").click();
  const profiles = (await api(request, "GET", "/api/agents/profiles")).profiles as { id: string; setUp: boolean; runtime: string; active: { version: { name: string } } | null }[];
  for (const p of profiles.filter((x) => x.setUp)) await expect(runtimes.locator(`[data-agent-runtime="${p.id}"]`)).toContainText(p.active ? `${p.runtime}, ${p.active.version.name}` : p.runtime);
  const authorize = page.getByRole("group", { name: "Requires your authorization" });
  await expect(authorize).toBeVisible();
  await expect(page.getByRole("group", { name: "Information" }).getByRole("button", { name: "Open the activity" })).toBeVisible();
  // The Agent Control Center points here instead.
  await page.goto(`${origin()}/agents`);
  await expect(page.locator('[data-moved-to="overview"]')).toContainText("are on the Overview");
});

test("each latest result opens Activity filtered to its kind: a link's filters, applied in place of yours and saved, as Tasks' are", async ({ page, request }) => {
  await api(request, "POST", "/api/test/synthetic/sweep");
  const kinds = "research-recorded,quality-recorded,run-finished,sweep-results,harness-version-created,harness-evaluation-recorded,harness-adopt,taskbench-outcome,refinement-outcome,judge-calibrated";
  const newest = (await api(request, "GET", `/api/event-log?kinds=${kinds}&limit=1`)).events[0] as { kind: string; seq: number };
  expect(newest, "a result to open").toBeTruthy();
  await api(request, "PUT", "/api/ui-state", { "filters:activity": { objective: "", kinds: "ticket-status", source: "", since: "", until: "", needsYou: false } });
  await page.goto(state().url);
  const link = page.locator("[data-result-link]").first();
  await expect(link).toHaveAttribute("data-result-link", newest.kind);
  await link.click();
  await expect(page).toHaveURL(/\/activity$/);
  await expect(page.getByRole("form", { name: "Filter the activity" }).getByLabel("Kinds")).toHaveValue(newest.kind);
  const list = page.getByRole("list", { name: "Activity, newest first" });
  await expect(list.locator("[data-seq]").first()).toHaveAttribute("data-seq", String(newest.seq));
  await expect.poll(async () => (await api(request, "GET", "/api/ui-state"))["filters:activity"]?.kinds).toBe(newest.kind);
  await forgetViews(request);
});

test("an objective not started is on the Overview too, worded as the Research pane words it (against an intercepted list and view, a mock)", async ({ page }) => {
  const root = `tk_${"6".repeat(32)}`;
  await page.route("**/api/research", (r) => r.fulfill({ json: { objectives: [{ root, title: "Not started yet (synthetic)", projectId: null, createdAt: Date.now(), state: null, stage: null, outcome: null }] } }));
  await page.route(`**/api/research/${root}`, (r) => r.fulfill({ json: { root, records: [], plan: null, quality: null, continuation: null, chain: null } }));
  await page.goto(state().url);
  await expect(page.locator(`[data-objective="${root}"] [data-plan-line]`)).toHaveText("Not started.");
  await expect(page.locator("[data-state-line]")).toContainText("Your research objective has not started");
});

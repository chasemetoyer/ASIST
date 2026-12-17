// U2.5: the Agent Control Center, and Activity with its timeline (docs/U2-5-CONTROL-CENTER-AND-ACTIVITY.md §4), in
// WebKit on the throwaway MROS. At your store's volume, from reads answered in flight: A MOCK, said in each test's
// name. The Control Center: your 9 profiles set up, one with your 2 blocked tickets; your 20 objectives (16 done,
// 2 cancelled, 1 failed, 1 blocked); a ticket's detail enlarged to your longest objective's shape (3,326
// characters in 4 paragraphs, 22 in its family). Activity: the list's first page as on your store, 200 events over
// 51 hours; your away box (§6: 26 events since you last marked them seen, 9 of them the app's starts). The chart's
// counts and its link are checked on the throwaway MROS's own event log (real).
import { test, expect, type Page } from "@playwright/test";
import { api, origin, scripted, state, tabTo } from "./helpers";

const HOUR = 3_600_000;
const blockedScenario = { attempts: [{ report: { kind: "blocked", summary: "stuck", reason: "no data for this part" } }] };
let root = "";

test.beforeAll(async ({ request }) => {
  root = await scripted(request, "Control Center: your volume", blockedScenario, ["blocked"]);
});

test.afterAll(async ({ request }) => {
  await api(request, "PUT", "/api/settings", { theme: "system", density: "compact", textScale: 100 });
  await api(request, "PUT", "/api/ui-state", { "filters:activity": null });
});

/** Your profiles set up, one of them with your 2 blocked tickets; your 20 objectives. */
async function yourControlCenter(page: Page): Promise<{ profiles: number; blockedProfile: string }> {
  // The profile with your blocked tickets: the server's first, read before any route answers (the page reads
  // the profiles and the tickets at once).
  let profiles = 0;
  const blockedProfile: string = (await api(page.request, "GET", "/api/agents/profiles")).profiles[0].id;
  await page.route((u) => u.pathname === "/api/agents/profiles", async (r) => {
    const response = await r.fetch();
    const json = await response.json();
    // Each one's active version, its name as long as yours are (21 to 54 characters).
    const lengths = [21, 23, 24, 24, 26, 29, 30, 42, 54];
    const versionName = (i: number) => {
      const words = ["Version", `${i + 1}`, "(a", "mock),", "its", "name", "about", "as", "long", "as", "yours", "is,", "word", "by", "word", "here"];
      let name = "";
      for (const w of words) if ((name ? `${name} ${w}` : w).length <= lengths[i % lengths.length]) name = name ? `${name} ${w}` : w;
      return name;
    };
    const list = json.profiles.map((p: Record<string, unknown>, i: number) => ({ ...p, setUp: true, verified: true, changes: 0, active: { version: { id: `hv_${String(i).padStart(32, "0")}`, name: versionName(i), digest: "0".repeat(32) }, kind: "adopt", at: Date.now() } }));
    profiles = list.length;
    await r.fulfill({ response, json: { ...json, profiles: list } });
  });
  await page.route((u) => u.pathname === "/api/tickets" && u.searchParams.get("all") === "1", async (r) => {
    const status = new URL(r.request().url()).searchParams.get("status");
    const tickets = status === "blocked" ? [0, 1].map(() => ({ ticket: { profileId: blockedProfile } })) : [];
    await r.fulfill({ json: { tickets, next: null, count: tickets.length } });
  });
  await page.route((u) => u.pathname === "/api/tickets" && !u.searchParams.has("all"), async (r) => {
    const now = Date.now();
    const statuses = ["blocked", ...Array(16).fill("done"), "cancelled", "cancelled", "failed"];
    const objectives = statuses.map((status, i) => ({
      ticket: { id: `tk_${String(i + 1).padStart(32, "0")}`, parentId: null, rootId: `tk_${String(i + 1).padStart(32, "0")}`, depth: 0, title: `Objective ${i + 1} (a mock)`, objective: "A mock.", priority: 0, mandateId: "md_0", projectId: null, profileId: null, runtime: "opencode", model: null, harnessVersionId: null, checks: [], triggerId: null, proposedBy: "you", createdAt: now - i * 86_400_000 },
      verified: true, status, statusDetail: null, reason: null, statusAt: now - i * 86_400_000, dependsOn: [], tree: { tickets: 1, statuses: { [status]: 1 } },
    }));
    await r.fulfill({ json: { objectives } });
  });
  // The routes answer once the page reads them; the counts are read after.
  return { get profiles() { return profiles; }, get blockedProfile() { return blockedProfile; } };
}

/** What of the first screen sits outside it, the page not scrolled. */
async function outside(page: Page, selector: string): Promise<string[]> {
  return page.evaluate((sel) => [...document.querySelectorAll<HTMLElement>(sel)].flatMap((el) => {
    const r = el.getBoundingClientRect();
    return r.top >= 0 && r.bottom <= innerHeight && r.width > 0 ? [] : [`"${el.innerText.slice(0, 40)}" at ${Math.round(r.top)}–${Math.round(r.bottom)}`];
  }), selector);
}

for (const [width, textScale] of [[1280, 100], [1000, 90]] as const) {
  test(`the Control Center's first screen at your volume: the title, the line of state and every profile's status word, with no scroll (${width} px, ${textScale}%; the profiles, objectives and tickets mocked)`, async ({ page, request }) => {
    await api(request, "PUT", "/api/settings", { theme: "light", density: "compact", textScale });
    await page.setViewportSize({ width, height: 800 });
    const mine = await yourControlCenter(page);
    await page.goto(state().url);
    await page.goto(`${origin()}/agents`);
    await expect(page.locator("[data-profile-status]").first()).toBeVisible();
    const engine = await api(request, "GET", "/api/engine");
    await expect(page.locator("[data-state-line]")).toHaveText(
      `${mine.profiles} agents: 1 blocked, ${mine.profiles - 1} idle · 1 objective open (1 blocked), 19 ended · the engine: ${engine.active.length} of ${engine.maxWorkers} slot${engine.maxWorkers === 1 ? "" : "s"} working, ${engine.queued ? `${engine.queued} queued` : "none queued"}.`,
    );
    // Each card says its status; the summary above them names every one with its word, its own or its group's
    // (as the Overview's five-second test reads it): the blocked one on its line, the idle ones together.
    await expect(page.locator("[data-profile-status]")).toHaveCount(mine.profiles);
    await expect(page.locator('[data-profile-status="blocked"]')).toContainText("blocked · 2 blocked tickets");
    const summary = page.locator("[data-profile-summary]");
    await expect(summary.locator("[data-agent]")).toHaveCount(mine.profiles);
    await expect(summary.locator(`[data-agent="${mine.blockedProfile}"]`)).toHaveAttribute("data-agent-state", "blocked");
    await expect(summary.locator(`[data-agent="${mine.blockedProfile}"] [data-agent-word]`)).toHaveText("blocked");
    await expect(summary.locator('[data-agent-group="idle"] [data-agent]')).toHaveCount(mine.profiles - 1);
    await expect(summary.locator("[data-agent-group-word]")).toHaveText("Idle:");
    await page.waitForTimeout(300);
    expect(await page.locator("[data-scroll-region]").evaluate((el) => el.scrollTop)).toBe(0);
    expect(await outside(page, "main h1, [data-state-line], [data-profile-summary] [data-agent], [data-profile-summary] [data-agent-word], [data-agent-group-word]"), `${width} px, ${textScale}%`).toEqual([]);
  });
}

test("the objectives: the open one in view, the ended ones under their count, opened from the keyboard; then the active runs, and the set-up at the end (the profiles, objectives and tickets mocked)", async ({ page }) => {
  await yourControlCenter(page);
  await page.goto(state().url);
  await page.goto(`${origin()}/agents`);
  const open = page.locator('[data-objectives="open"]');
  await expect(open.getByRole("button")).toHaveCount(1);
  await expect(open).toContainText("Objective 1 (a mock)");
  const ended = page.locator('[data-objectives="ended"]');
  await expect(ended.locator("> summary")).toHaveText("Ended: 19 objectives (16 done, 1 failed, 2 cancelled)");
  await expect(ended).not.toHaveAttribute("open", "");
  await tabTo(page, ended.locator("> summary"));
  await page.keyboard.press("Enter");
  await expect(ended).toHaveAttribute("open", "");
  await expect(ended.getByRole("button")).toHaveCount(19);
  // The order: profiles, tasks, active runs, then the runtimes, the sign-ins and the catalog.
  const order = await page.evaluate(() => {
    const hs = [...document.querySelectorAll("main h2")].map((h) => h.textContent);
    return ["Research agent profiles", "Tasks", "Active runs", "Execution runtimes", "Sign-ins and the skill catalog"].map((t) => hs.indexOf(t));
  });
  expect(order.every((x) => x >= 0), JSON.stringify(order)).toBe(true);
  expect([...order].sort((a, b) => a - b)).toEqual(order);
  // The explanations: each first sentence in view, the rest one step away.
  for (const about of ["agent profiles", "tasks"]) {
    await expect(page.locator(`[data-explained="${about}"] details`)).not.toHaveAttribute("open", "");
    await expect(page.locator(`[data-explained="${about}"] > p`)).toBeVisible();
  }
});

/** The ticket's detail, enlarged to your longest objective's shape. */
async function yourTicket(page: Page) {
  await page.route((u) => u.pathname === `/api/tickets/${root}`, async (r) => {
    const response = await r.fetch();
    const d = await response.json();
    const row = d.tree[0];
    const tree = Array.from({ length: 22 }, (_, i) => (i === 0 ? row : { ...row, ticket: { ...row.ticket, id: `tk_${String(i).padStart(32, "0")}`, parentId: row.ticket.id, depth: 1, title: `Family ticket ${i} (a mock)` }, status: "done" }));
    const paragraph = (n: number) => `Paragraph ${n} of a mock objective. ${"It says more about the research. ".repeat(25)}`;
    const objective = [1, 2, 3, 4].map(paragraph).join("\n\n").slice(0, 3_326);
    await r.fulfill({ response, json: { ...d, tree, ticket: { ...d.ticket, ticket: { ...d.ticket.ticket, objective } } } });
  });
}

test("a ticket open at your volume: the objective's first sentence in view, the rest one step away; its family's first 8 rows, the rest under All 22, opened from the keyboard (the detail enlarged, a mock)", async ({ page }) => {
  await yourTicket(page);
  await page.goto(state().url);
  await page.goto(`${origin()}/agents?ticket=${root}`);
  const panel = page.locator(`[data-ticket-panel="${root}"]`);
  const objective = panel.locator('[data-explained="the objective"]');
  await expect(objective.locator("> p")).toHaveText("Paragraph 1 of a mock objective.");
  await expect(objective.locator("details > summary")).toHaveText("The rest of the objective");
  await expect(objective.locator("details")).not.toHaveAttribute("open", "");
  const more = panel.locator('[data-more="tree"]');
  await expect(more.locator("> summary")).toHaveText("All 22 in its family");
  await expect(more).not.toHaveAttribute("open", "");
  // 8 rows in view, 14 behind the disclosure.
  await expect(panel.getByRole("button", { name: /Family ticket \d+ \(a mock\)/ }).filter({ visible: true })).toHaveCount(7);
  await tabTo(page, more.locator("> summary"));
  await page.keyboard.press("Enter");
  await expect(more).toHaveAttribute("open", "");
  await expect(more.getByRole("button")).toHaveCount(14);
});

/** §6: a start of the app with nothing to recover, as your store records one. */
const quietStart = { assignmentsAdopted: 0, assignmentsFinished: 0, effectsRedelivered: 0, effectsUncertain: 0, grantsFinished: 0, messagesInterrupted: 0, plans: 1, runsAdopted: 0, runsFinished: 0, runsRequeued: 0, version: "0.2.0" };
type AwayEvent = { kind: string; at: number; payload: Record<string, unknown> };
const AWAY_SEEN = 99_000;

/** §6: your away box's events, as on your store: 26 since you last marked them seen, over 60 hours: the app's 9
 *  starts, each with nothing to recover, 15 settings changes and 2 effects delivered, in their order. */
function yourAwayEvents(): AwayEvent[] {
  const now = Date.now() - 60_000;
  const out: AwayEvent[] = [];
  for (let i = 0; i < 9; i++) out.push({ kind: "mros-started", at: now - (8 - i) * 7 * HOUR, payload: quietStart });
  for (let i = 0; i < 15; i++) out.push({ kind: "settings-changed", at: now - 58 * HOUR + i * 3 * HOUR + 60_000, payload: { key: "density" } });
  for (let i = 0; i < 2; i++) out.push({ kind: "effect-delivered", at: now - 30 * HOUR + i * HOUR + 60_000, payload: {} });
  return out.sort((a, b) => a.at - b.at);
}

/** §6: "Since you were away" holding the given events. A MOCK: the box's read is answered in flight, and its seen
 *  marker is added to this page's read of the ui-state only (nothing written). */
async function awayBox(page: Page, events: () => AwayEvent[]) {
  await page.route((u) => u.pathname === "/api/ui-state", async (r) => {
    if (r.request().method() !== "GET") return r.continue();
    const response = await r.fetch();
    await r.fulfill({ response, json: { ...(await response.json()), timelineSeenSeq: AWAY_SEEN } });
  });
  await page.route((u) => u.pathname === "/api/event-log" && u.searchParams.has("afterSeq"), async (r) => {
    const list = events().map((e, i) => ({
      id: `ev_away_${String(i).padStart(25, "0")}`, seq: AWAY_SEEN + 1 + i, at: e.at, kind: e.kind, source: "mros", payload: e.payload, error: null,
      facts: { origin: "mros", fields: {}, verification: [], standing: "recorded", authorization: null, filters: [] },
    }));
    await r.fulfill({ json: { events: list } });
  });
}

/** The list's first page as on your store: 200 events over 51 hours, the newest a minute ago; a third reported. */
async function yourActivity(page: Page) {
  await page.route((u) => u.pathname === "/api/event-log" && u.searchParams.get("limit") === "200" && !u.searchParams.has("beforeSeq") && !u.searchParams.has("since"), async (r) => {
    const now = Date.now() - 60_000;
    const events = Array.from({ length: 200 }, (_, i) => {
      const agent = i % 3 === 0;
      return {
        id: `ev_${String(i).padStart(32, "0")}`, seq: 100_000 - i, at: now - Math.round((i * 51 * HOUR) / 199), kind: agent ? "agent-message" : "ticket-status", source: agent ? "agent" : "mros",
        payload: agent ? { text: "a mock" } : { status: "done", reason: "a mock" }, error: null,
        facts: { origin: agent ? "agent" : "mros", fields: {}, verification: [], standing: "recorded", authorization: null, filters: [] },
      };
    });
    await r.fulfill({ json: { events } });
  });
}

for (const [width, textScale] of [[1280, 100], [1000, 90]] as const) {
  test(`Activity's first screen at your volume: the title, the line of state, the chart with both lanes and its time axis, and the list's first rows, with no scroll, under your away box (${width} px, ${textScale}%; the list's first page and the away box mocked)`, async ({ page, request }) => {
    await api(request, "PUT", "/api/settings", { theme: "light", density: "compact", textScale });
    await api(request, "PUT", "/api/ui-state", { "filters:activity": null });
    await page.setViewportSize({ width, height: 800 });
    await yourActivity(page);
    const mine = yourAwayEvents();
    await awayBox(page, () => mine);
    await page.goto(state().url);
    await page.goto(`${origin()}/activity`);
    // §6: your away box is there, above the timeline, as on your app.
    await expect(page.getByRole("region", { name: "Since you were away" }).locator("> p").first()).toHaveText("Since you were away: 26 events.");
    const line = page.locator("[data-state-line]");
    await expect(line).toContainText(/^The 200 newest events, from .+ to .+: 133 in MROS's record, 67 reported\.$/);
    const chart = page.locator("[data-activity-chart]");
    await expect(chart.locator("[data-chart-unit]")).toContainText("events per hour");
    await expect(chart.locator("[data-chart-lane]")).toHaveCount(2);
    expect(await chart.locator("[data-tick]").count()).toBeGreaterThanOrEqual(2);
    await page.waitForTimeout(300);
    const rows = page.getByRole("list", { name: "Activity, newest first" }).getByRole("button");
    await expect(rows.first()).toBeVisible();
    expect(await outside(page, "main h1, [data-state-line], [data-activity-chart] svg")).toEqual([]);
    // The list's first rows: at least three of them whole on the first screen.
    const whole = await rows.evaluateAll((bs) => bs.filter((b) => { const r = b.getBoundingClientRect(); return r.top >= 0 && r.bottom <= innerHeight && r.height > 0; }).length);
    expect(whole, `${width} px, ${textScale}%`).toBeGreaterThanOrEqual(3);
  });
}

test("§6, the away box at your volume: the app's nine starts on one line, closed, opening to each start's line as before, from the keyboard; nothing lost; axe on the opened box in both themes (the away box mocked)", async ({ page, request }) => {
  const mine = yourAwayEvents();
  await awayBox(page, () => mine);
  await page.goto(state().url);
  await page.goto(`${origin()}/activity`);
  const away = page.getByRole("region", { name: "Since you were away" });
  await expect(away.locator("> p").first()).toHaveText("Since you were away: 26 events.");
  const times = await page.evaluate((ats) => ats.map((a) => new Date(a).toLocaleString()), mine.filter((e) => e.kind === "mros-started").map((e) => e.at));
  const lines = times.map((t) => `MROS started, with nothing to recover (${t}).`);
  const starts = away.locator("[data-away-starts]");
  await expect(starts).toHaveCount(1);
  await expect(starts).not.toHaveAttribute("open", "");
  await expect(starts.locator("> summary")).toHaveText(`MROS started 9 times, with nothing to recover; the last ${times[8]}.`);
  for (const l of lines) await expect(away.getByText(l, { exact: true })).toBeHidden();
  await tabTo(page, starts.locator("> summary"));
  await page.keyboard.press("Enter");
  await expect(starts).toHaveAttribute("open", "");
  for (const l of lines) await expect(starts.getByText(l, { exact: true })).toBeVisible();
  // Nothing lost: with the starts' line opened, every line the box held is in it, the starts in their order.
  const text = await away.innerText();
  for (const l of ["Since you were away: 26 events.", ...lines, "settings-changed 15 · mros-started 9 · effect-delivered 2", "Mark as seen"]) expect(text, l).toContain(l);
  expect(lines.map((l) => text.indexOf(l))).toEqual([...lines.map((l) => text.indexOf(l))].sort((a, b) => a - b));
  // Axe, the starts' line opened, in both themes: no reference state or focus walk shows the away box.
  const { default: AxeBuilder } = await import("@axe-core/playwright");
  try {
    for (const theme of ["light", "dark"] as const) {
      await api(request, "PUT", "/api/settings", { theme });
      await page.goto(`${origin()}/activity`);
      await away.locator("[data-away-starts] > summary").click();
      await expect(away.locator("[data-away-starts]")).toHaveAttribute("open", "");
      const r = await new AxeBuilder({ page }).include('[aria-label="Since you were away"]').analyze();
      expect(r.violations.filter((v) => v.impact === "serious" || v.impact === "critical").map((v) => `${v.id}: ${v.nodes.map((n) => n.target.join(" ")).join("; ")}`), theme).toEqual([]);
    }
  } finally {
    await api(request, "PUT", "/api/settings", { theme: "system" });
  }
});

test("§6, the away box's starts: one start's line as today, and \"1 event\"; some recovering work, counted on the one line; all of them recovering, said so (the away box mocked)", async ({ page }) => {
  const now = Date.now() - 60_000;
  let events: AwayEvent[] = [{ kind: "mros-started", at: now, payload: quietStart }];
  await awayBox(page, () => events);
  await page.goto(state().url);
  await page.goto(`${origin()}/activity`);
  const away = page.getByRole("region", { name: "Since you were away" });
  const time = (at: number) => page.evaluate((a) => new Date(a).toLocaleString(), at);
  await expect(away.locator("> p").first()).toHaveText("Since you were away: 1 event.");
  await expect(away.getByText(`MROS started, with nothing to recover (${await time(now)}).`, { exact: true })).toBeVisible();
  await expect(away.locator("[data-away-starts]")).toHaveCount(0);
  // Three starts, the first of them recovering work: counted on the one line, what it recovered one step away.
  events = [
    { kind: "mros-started", at: now - 2 * HOUR, payload: { ...quietStart, runsRequeued: 2 } },
    { kind: "mros-started", at: now - HOUR, payload: quietStart },
    { kind: "mros-started", at: now, payload: quietStart },
  ];
  await page.reload();
  await expect(away.locator("> p").first()).toHaveText("Since you were away: 3 events.");
  const starts = away.locator("[data-away-starts]");
  await expect(starts.locator("> summary")).toHaveText(`MROS started 3 times: 1 recovering work, 2 with nothing to recover; the last ${await time(now)}.`);
  await starts.locator("> summary").click();
  await expect(starts.getByText(`MROS started: 2 runs re-queued (${await time(now - 2 * HOUR)}).`, { exact: true })).toBeVisible();
  // Two, both recovering work.
  events = [
    { kind: "mros-started", at: now - HOUR, payload: { ...quietStart, assignmentsAdopted: 1 } },
    { kind: "mros-started", at: now, payload: { ...quietStart, effectsUncertain: 1 } },
  ];
  await page.reload();
  await expect(away.locator("[data-away-starts] > summary")).toHaveText(`MROS started 2 times, recovering work each time; the last ${await time(now)}.`);
});

test("the chart counts what the list holds: each lane's bars add up to the list's rows in that lane (real)", async ({ page, request }) => {
  await api(request, "PUT", "/api/ui-state", { "filters:activity": null });
  await page.goto(state().url);
  await page.goto(`${origin()}/activity`);
  await expect(page.locator("[data-activity-chart]")).toBeVisible();
  const first = (await api(request, "GET", "/api/event-log?limit=200")).events as { facts?: { origin: string }; source: string }[];
  const reported = first.filter((e) => ["agent", "provider"].includes(e.facts?.origin ?? (e.source === "agent" ? "agent" : "mros"))).length;
  const bars = async (lane: string) => (await page.locator(`[data-bar="${lane}"]`).evaluateAll((rs) => rs.map((r) => Number(r.getAttribute("data-count"))))).reduce((a, b) => a + b, 0);
  expect(await bars("mros")).toBe(first.length - reported);
  expect(await bars("reported")).toBe(reported);
  await expect(page.locator("[data-state-line]")).toContainText(`: ${first.length - reported} in MROS's record, ${reported} reported`);
});

test("the chart's link: a bin clicked, or its table button pressed, sets Since and Until to its edges, and the list then holds that bin's events (real)", async ({ page, request }) => {
  await api(request, "PUT", "/api/ui-state", { "filters:activity": null });
  await page.goto(state().url);
  await page.goto(`${origin()}/activity`);
  const chart = page.locator("[data-activity-chart]");
  await expect(chart).toBeVisible();
  // The newest bin with events, from the table: its edges and its count.
  const table = chart.locator("[data-activity-table]");
  await table.locator("> summary").click();
  const row = table.locator("[data-bin]").first();
  const start = Number(await row.getAttribute("data-bin"));
  const step = Number(await chart.getAttribute("data-step"));
  const cells = await row.locator("td").allTextContents();
  const n = Number(cells[2]) + Number(cells[3]);
  const edges = await page.evaluate(([a, b]) => [a, b].map((t) => new Date(t - new Date(t).getTimezoneOffset() * 60_000).toISOString().slice(0, 16)), [start, start + step]);
  // By mouse: its column.
  await chart.locator(`[data-bin-column="${start}"]`).click();
  await expect(page.getByLabel("Since", { exact: true })).toHaveValue(edges[0]);
  await expect(page.getByLabel("Until", { exact: true })).toHaveValue(edges[1]);
  await expect(page.locator("[data-state-line]")).toContainText(n === 1 ? "The one event matching your filters" : n > 200 ? "The 200 newest events matching your filters" : `All ${n} events matching your filters`);
  // From the keyboard: Clear, then the table's button for the same bin.
  await page.getByRole("button", { name: "Clear" }).click();
  await expect(page.getByLabel("Since", { exact: true })).toHaveValue("");
  const again = page.locator("[data-activity-chart] [data-activity-table]");
  if (!(await again.evaluate((el) => (el as HTMLDetailsElement).open))) await again.locator("> summary").click();
  const button = again.locator(`[data-bin="${start}"]`).getByRole("button");
  await tabTo(page, button);
  await page.keyboard.press("Enter");
  await expect(page.getByLabel("Since", { exact: true })).toHaveValue(edges[0]);
  await expect(page.getByLabel("Until", { exact: true })).toHaveValue(edges[1]);
});

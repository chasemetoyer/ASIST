// U1.3 (docs/U1-3-SHELL.md, tests): U1-N1, every journey's entry point one step from the rail or ⌘K;
// U1-N2, keyboard-only walkthroughs of Journeys 3 and 6, in WebKit, key presses only once the page is
// open (the fixtures are made through the API first). Journey 6 starts where I1 built it: Activity's
// "Since you were away", not home. Alt+Tab is how WebKit reaches buttons, as in the app's window.
import { test, expect, type Page } from "@playwright/test";
import { api, forgetViews, origin, scripted, state, tabTo } from "./helpers";

// U1.6: the filters a test applies are kept in your layout; put back to none, so the next test isn't filtered.
test.afterEach(async ({ request }) => forgetViews(request));

test.describe.configure({ mode: "serial" });

async function open(page: Page, path: string) {
  await page.goto(state().url);
  await page.goto(`${origin()}${path}`);
}
// A rail entry's name: its label, or its text without New Chat's key hint (hidden from its name).
const focused = (page: Page) => page.evaluate(() => document.activeElement?.getAttribute("aria-label") ?? document.activeElement?.textContent?.replace("⌘N", "").trim() ?? "");
/** ⌘n, once the page is ready for keys: the app listens only once it has mounted, so a press that came
 * too early is made again, but only after waiting a second for the first one's focus to land (a press
 * still pending would pull the focus back later). Then the frames settle. */
async function focusGroup(page: Page, n: number, name: string) {
  await expect(page.getByRole("navigation", { name: "Main" })).toBeVisible();
  for (let attempt = 1; ; attempt++) {
    await page.keyboard.press(`Meta+${n}`);
    try {
      await expect.poll(() => focused(page), { timeout: 1_000 }).toBe(name);
      break;
    } catch (e) {
      if (attempt === 5) throw e;
    }
  }
  await page.evaluate(() => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(() => r(null)))));
}

const JOURNEYS = [
  { journey: "1, launching a research objective", entry: "Agent Control Center", path: "/agents", next: "New objective" },
  { journey: "2, investigating a scientific claim", entry: "Research Memory", path: "/memory" },
  { journey: "3, monitoring autonomous work", entry: "Agent Control Center", path: "/agents", also: "Tasks" },
  { journey: "4, reviewing an agent improvement", entry: "Harness Evolution", path: "/harness" },
  { journey: "5, inspecting an experiment", entry: "Experiments", path: "/experiments" },
  { journey: "6, returning after interruption", entry: "Activity", path: "/activity" },
];

test("U1-N1: every journey's entry point is a rail entry, one step away, and ⌘K finds it by name", async ({ page }) => {
  for (const j of JOURNEYS) {
    await open(page, "/settings");
    const rail = page.getByRole("navigation", { name: "Main" });
    await rail.getByRole("button", { name: j.entry, exact: true }).click();
    await expect(page, `Journey ${j.journey}: from the rail`).toHaveURL(new RegExp(`${j.path}$`));
    if (j.next) await expect(page.getByRole("button", { name: j.next }).first(), `Journey ${j.journey}: ${j.next}, one step on`).toBeVisible();
    if (j.also) await expect(rail.getByRole("button", { name: j.also, exact: true })).toBeVisible();
    await open(page, "/settings");
    await page.locator("body").click({ position: { x: 700, y: 500 } });
    await page.keyboard.press("Meta+K");
    await page.getByRole("dialog", { name: "Command palette" }).getByRole("combobox").fill(j.entry);
    // U1.6: the palette's own results (Settings now has a select, whose options are options too).
    await expect(page.getByRole("dialog", { name: "Command palette" }).getByRole("option").first(), `Journey ${j.journey}: from ⌘K`).toContainText(j.entry);
    await page.keyboard.press("Enter");
    await expect(page).toHaveURL(new RegExp(`${j.path}$`));
  }
});

test("U1-N2, Journey 3 by keyboard only: the Overview (just before ⌘1's entry), what needs you, the blocked ticket, its cause", async ({ page, request }) => {
  const scenario = { attempts: [{ report: { kind: "blocked", summary: "stuck", reason: "the walkthrough's units are missing" } }] };
  const root = await scripted(request, "Keyboard walkthrough three", scenario, ["blocked"]);
  await open(page, "/settings");
  // Keys only from here. U2.1: what needs you is on the Overview, the rail's entry just before ⌘1's.
  await focusGroup(page, 1, "Research Memory");
  await page.keyboard.press("Alt+Shift+Tab");
  await expect.poll(() => focused(page)).toBe("Overview");
  await page.keyboard.press("Enter");
  await expect(page).toHaveURL(/\/overview$/);
  await tabTo(page, page.getByRole("button", { name: /blocked ticket/ }));
  await page.keyboard.press("Enter");
  await expect(page).toHaveURL(/\/tasks$/);
  await tabTo(page, page.getByLabel("Search titles and objectives"));
  await page.keyboard.type("Keyboard walkthrough three");
  await page.keyboard.press("Enter");
  const row = page.locator(`[data-ticket="${root}"]`);
  await expect(row).toBeVisible();
  await tabTo(page, row);
  await page.keyboard.press("Enter");
  const inspector = page.getByRole("complementary", { name: "Ticket inspector" });
  await expect(inspector.locator('[data-why="blocked"]')).toContainText("the agent, reported");
  await expect(inspector).toContainText("the walkthrough's units are missing");
});

test("U1-N2, Journey 6 by keyboard only: ⌘3, Activity, Since you were away, the restart, Mark as seen", async ({ page, request }) => {
  // You last looked before this MROS started: the seen marker just before its start event.
  const starts = (await api(request, "GET", "/api/event-log?kinds=mros-started&limit=20")).events as { seq: number }[];
  const restart = Math.max(...starts.map((e) => e.seq));
  await api(request, "PUT", "/api/ui-state", { timelineSeenSeq: restart - 1 });
  await open(page, "/settings");
  // Keys only from here.
  await focusGroup(page, 3, "Activity");
  await page.keyboard.press("Enter");
  await expect(page).toHaveURL(/\/activity$/);
  const away = page.getByRole("region", { name: "Since you were away" });
  await expect(away).toContainText("MROS started");
  await tabTo(page, away.getByRole("button", { name: "Mark as seen" }));
  await page.keyboard.press("Enter");
  await expect(away).toHaveCount(0);
  expect((await api(request, "GET", "/api/ui-state")).timelineSeenSeq).toBeGreaterThanOrEqual(restart);
});

test("every page is reachable by keyboard: ⌘1–5 to its group, Alt+Tab to its entry, Enter; the Overview just before ⌘1's entry; Instances through Compute's View history", async ({ page }) => {
  const groups: [number, [string, string][]][] = [
    [1, [["Research Memory", "/memory"], ["Experiments", "/experiments"]]],
    [2, [["Agent Control Center", "/agents"], ["Tasks", "/tasks"], ["Harness Evolution", "/harness"]]],
    [3, [["Activity", "/activity"]]],
    [5, [["Compute", "/compute"], ["Environment", "/environment"], ["Providers & Spending", "/providers"], ["Settings", "/settings"], ["Skills", "/customize"]]],
  ];
  for (const [n, entries] of groups) {
    for (const [i, [name, path]] of entries.entries()) {
      await open(page, path === "/activity" ? "/settings" : "/activity");
      await focusGroup(page, n, entries[0][0]);
      // U1.6: each entry's pin button is a stop after it, so Alt+Tab until the entry has the focus.
      for (let k = 0; k < 2 * i && (await focused(page)) !== name; k++) await page.keyboard.press("Alt+Tab");
      await expect.poll(() => focused(page), { message: name }).toBe(name);
      await page.keyboard.press("Enter");
      await expect(page, name).toHaveURL(new RegExp(`${path}$`));
    }
  }
  // U2.1: the Overview, in no group, is the entry just before ⌘1's.
  await open(page, "/activity");
  await focusGroup(page, 1, "Research Memory");
  await page.keyboard.press("Alt+Shift+Tab");
  await expect.poll(() => focused(page)).toBe("Overview");
  await page.keyboard.press("Enter");
  await expect(page).toHaveURL(/\/overview$/);
  await open(page, "/activity");
  await focusGroup(page, 5, "Compute");
  await page.keyboard.press("Enter");
  await expect(page).toHaveURL(/\/compute$/);
  await tabTo(page, page.getByRole("button", { name: /View history/ }));
  await page.keyboard.press("Enter");
  await expect(page).toHaveURL(/\/instances$/);
});

test("a chat is reachable by keyboard too: ⌘4 to Workspace, Alt+Tab to the chat's row, Enter", async ({ page, request }) => {
  const p = await api(request, "POST", "/api/projects", { name: "Journeys keys" });
  const project = (p.project ?? p).id as string;
  const c = await api(request, "POST", `/api/projects/${project}/chats`, {});
  const chat = (c.chat ?? c).id as string;
  const title = (c.chat ?? c).title as string;
  await open(page, "/settings");
  await focusGroup(page, 4, "New Chat");
  // The chat's row, by its name ("{title} · {harness}"), inside its own project's group.
  const group = page.getByRole("button", { name: "Journeys keys", exact: true }).locator("xpath=ancestor::div[contains(@class, 'group/project')][1]");
  const row = group.getByRole("button", { name: new RegExp(`^${title.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")} · `) });
  await expect(row).toHaveCount(1);
  await tabTo(page, row);
  await page.keyboard.press("Enter");
  await expect(page).toHaveURL(new RegExp(`/projects/${project}/chats/${chat}$`));
});

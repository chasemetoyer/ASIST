// U1.6, batch 3 (docs/U1-6-CUSTOMIZATION.md §4, §5): each explorer's filters and the ledger's columns,
// remembered in your layout on the server; and every preference surviving a restart of MROS. In WebKit on
// the throwaway MROS, apart from the restart test, which starts its own. Where a test holds a read back in
// flight, the answer is the real one, only later, and the test's name says so. Every test puts your layout
// and settings back to the defaults, since the suite shares one MROS.
import { test, expect, type Page, type Browser, type APIRequestContext } from "@playwright/test";
import { spawn, type ChildProcess } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync } from "node:fs";
import { createServer } from "node:net";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { openRecentCalls, api, forgetViews, origin, readAll, scripted, state } from "./helpers";

// Another test file's filters, left in force, would show here first.
test.beforeEach(async ({ request }) => {
  const ui = (await api(request, "GET", "/api/ui-state")) as Record<string, unknown>;
  expect(Object.entries(ui).filter(([k, v]) => /^(filters|columns):/.test(k) && v !== null)).toEqual([]);
});
test.afterEach(async ({ page, request }) => {
  await page.unrouteAll({ behavior: "ignoreErrors" });
  await forgetViews(request);
  await api(request, "PUT", "/api/ui-state", { railPinned: [], railOrder: null, inspectorPosition: "right", inspectorHeight: null });
  await api(request, "PUT", "/api/settings", { theme: "system", density: "compact", textScale: 100, reduceMotion: false });
});

async function open(page: Page, path: string) {
  await page.goto(state().url);
  await page.goto(`${origin()}${path}`);
}
async function fresh(browser: Browser, height = 800) {
  const context = await browser.newContext({ viewport: { width: 1280, height } });
  const page = await context.newPage();
  await page.goto(state().url);
  return { context, page };
}
const rail = (page: Page) => page.getByRole("navigation", { name: "Main" });
const line = (page: Page) => page.locator("[data-remembered-filters]");
const saved = async (request: APIRequestContext, key: string) => (await api(request, "GET", "/api/ui-state"))[key];
const blocks = { attempts: [{ report: { kind: "ready", summary: "planned", followUps: [{ title: "Gather the data", objective: "Find the data" }, { title: "Use the data", objective: "Use it" }] } }], children: { attempts: [{ report: { kind: "blocked", summary: "stuck", reason: "no data for this part" } }] } };
const TASKS = { status: "", profile: "", objective: "", runtime: "", q: "", since: "", until: "", sort: "created" };
const ACTIVITY = { objective: "", kinds: "", source: "", since: "", until: "", needsYou: false };
const MEMORY = { q: "", kind: "", source: "", objective: "", project: "", phase: "", standing: "" };

/** An objective whose follow-up is blocked, waited for until it is. */
async function withBlocked(request: APIRequestContext, title: string) {
  const root = await scripted(request, title, blocks, ["done", "blocked"]);
  await expect.poll(async () => ((await api(request, "GET", `/api/tickets?objective=${root}&limit=100`)).tickets as { status: string }[]).some((t) => t.status === "blocked"), { timeout: 30_000 }).toBe(true);
  return root;
}

test("Tasks: the filters you apply are kept in your layout, dates as you chose them; Tasks reopens with them, by the rail and in a fresh window, with a line saying so; the line's Clear resets them and saves the reset (real)", async ({ page, browser, request }) => {
  await withBlocked(request, "U1.6 filters, Tasks");
  await open(page, "/tasks");
  const form = page.getByRole("form", { name: "Filter the tasks" });
  const list = page.getByRole("list", { name: "Tasks" });
  await expect(list.locator("[data-ticket]").first()).toBeVisible();
  await expect(line(page)).toHaveCount(0);
  await form.getByRole("combobox", { name: "Status", exact: true }).selectOption("blocked");
  await form.getByLabel("Created since").fill("2026-01-01T08:15");
  await form.getByRole("combobox", { name: "Sort", exact: true }).selectOption("updated");
  await form.getByRole("button", { name: "Apply" }).click();
  const want = { ...TASKS, status: "blocked", since: "2026-01-01T08:15", sort: "updated" };
  await expect.poll(() => saved(request, "filters:tasks")).toEqual(want);
  // Applied here, so no line says they're as you left them.
  await expect(line(page)).toHaveCount(0);
  // Reopened by the rail: as you left them, the line, the list filtered.
  await rail(page).getByRole("button", { name: "Activity", exact: true }).click();
  await expect(page).toHaveURL(/\/activity$/);
  await expect(page.getByRole("form", { name: "Filter the activity" })).toBeVisible();
  await rail(page).getByRole("button", { name: "Tasks", exact: true }).click();
  await expect(line(page)).toHaveText(/^Filtered as you left it\.\s*Clear$/);
  await expect(form.getByRole("combobox", { name: "Status", exact: true })).toHaveValue("blocked");
  await expect(form.getByLabel("Created since")).toHaveValue("2026-01-01T08:15");
  await expect(form.getByRole("combobox", { name: "Sort", exact: true })).toHaveValue("updated");
  await expect(list.locator("[data-ticket]").first()).toBeVisible();
  expect(await readAll(list, "data-status")).toEqual(["blocked"]);
  // A fresh window, its browser storage empty: the same, from MROS.
  const { context, page: other } = await fresh(browser);
  await other.goto(`${origin()}/tasks`);
  await expect(line(other)).toContainText("Filtered as you left it.");
  await expect(other.getByRole("form", { name: "Filter the tasks" }).getByRole("combobox", { name: "Status", exact: true })).toHaveValue("blocked");
  await expect(other.getByRole("form", { name: "Filter the tasks" }).getByLabel("Created since")).toHaveValue("2026-01-01T08:15");
  await context.close();
  // The line's Clear: the filters reset, the line gone, the reset saved.
  await line(page).getByRole("button", { name: "Clear" }).click();
  await expect(line(page)).toHaveCount(0);
  await expect(form.getByRole("combobox", { name: "Status", exact: true })).toHaveValue("");
  await expect(form.getByRole("combobox", { name: "Sort", exact: true })).toHaveValue("created");
  await expect.poll(() => saved(request, "filters:tasks")).toBeNull();
  await page.reload();
  await expect(list.locator("[data-ticket]").first()).toBeVisible();
  await expect(line(page)).toHaveCount(0);
  // Only a sort, kept with the filters, filters nothing: kept, and no line.
  await form.getByRole("combobox", { name: "Sort", exact: true }).selectOption("updated");
  await form.getByRole("button", { name: "Apply" }).click();
  await expect.poll(() => saved(request, "filters:tasks")).toEqual({ ...TASKS, sort: "updated" });
  await page.reload();
  await expect(form.getByRole("combobox", { name: "Sort", exact: true })).toHaveValue("updated");
  await expect(list.locator("[data-ticket]").first()).toBeVisible();
  await expect(line(page)).toHaveCount(0);
  // The form's own Clear saves the reset too.
  await form.getByRole("button", { name: "Clear" }).click();
  await expect.poll(() => saved(request, "filters:tasks")).toBeNull();
});

test("A link's filters are applied as they are and saved: Needs you's blocked tickets replace what you'd saved, with no line, by its button in the app and by its address; ?open= opens a ticket and leaves your filters alone (real)", async ({ page, request }) => {
  const root = await withBlocked(request, "U1.6 filters, a link");
  const form = page.getByRole("form", { name: "Filter the tasks" });
  // In the app, your layout already read: Needs you's button for several blocked tickets.
  await api(request, "PUT", "/api/ui-state", { "filters:tasks": { ...TASKS, profile: "nobody", sort: "updated" } });
  // U2.1: Needs you is the Overview's.
  await open(page, "/overview");
  await page.getByRole("button", { name: /^\d+ blocked tickets$/ }).click();
  await expect(page).toHaveURL(/\/tasks$/);
  await expect(form.getByRole("combobox", { name: "Status", exact: true })).toHaveValue("blocked");
  await expect(form.getByLabel("Profile")).toHaveValue("");
  await expect(form.getByRole("combobox", { name: "Sort", exact: true })).toHaveValue("created");
  await expect(line(page)).toHaveCount(0);
  await expect.poll(() => saved(request, "filters:tasks")).toEqual({ ...TASKS, status: "blocked" });
  // By its address, in a fresh load.
  await api(request, "PUT", "/api/ui-state", { "filters:tasks": { ...TASKS, profile: "nobody", sort: "updated" } });
  await open(page, "/tasks?status=blocked");
  await expect(form.getByRole("combobox", { name: "Status", exact: true })).toHaveValue("blocked");
  await expect(form.getByLabel("Profile")).toHaveValue("");
  await expect(form.getByRole("combobox", { name: "Sort", exact: true })).toHaveValue("created");
  await expect.poll(() => new URL(page.url()).search).toBe("");
  const list = page.getByRole("list", { name: "Tasks" });
  await expect(list.locator("[data-ticket]").first()).toBeVisible();
  expect(await readAll(list, "data-status")).toEqual(["blocked"]);
  await expect(line(page)).toHaveCount(0);
  await expect.poll(() => saved(request, "filters:tasks")).toEqual({ ...TASKS, status: "blocked" });
  // Away by the rail and back at once: the page's own copy of your layout has the link's filters too.
  await rail(page).getByRole("button", { name: "Activity", exact: true }).click();
  await expect(page).toHaveURL(/\/activity$/);
  await expect(page.getByRole("form", { name: "Filter the activity" })).toBeVisible();
  await rail(page).getByRole("button", { name: "Tasks", exact: true }).click();
  await expect(form.getByRole("combobox", { name: "Status", exact: true })).toHaveValue("blocked");
  await expect(form.getByLabel("Profile")).toHaveValue("");
  await expect(line(page)).toContainText("Filtered as you left it.");
  // ?open=: the root, which is done, opens though the list shows only the blocked; the filters stay as you
  // left them, and the line says so.
  await open(page, `/tasks?open=${root}`);
  await expect(page.getByRole("complementary", { name: "Ticket inspector" })).toBeVisible();
  await expect(form.getByRole("combobox", { name: "Status", exact: true })).toHaveValue("blocked");
  await expect(line(page)).toContainText("Filtered as you left it.");
  await expect.poll(() => saved(request, "filters:tasks")).toEqual({ ...TASKS, status: "blocked" });
});

test("Activity, Research Memory and Experiments: each reopens in a fresh window with the filters you applied, dates as you chose them, with the line; each Clear saves the reset (real)", async ({ page, browser, request }) => {
  await withBlocked(request, "U1.6 filters, three views");
  await api(request, "POST", "/api/test/synthetic/memory");
  await api(request, "POST", "/api/test/synthetic/sweep");
  // Activity: a source, a range of dates, and Needs you.
  await open(page, "/activity");
  const activity = page.getByRole("form", { name: "Filter the activity" });
  await activity.getByRole("combobox", { name: "Source", exact: true }).selectOption("you");
  await activity.getByLabel("Since").fill("2026-01-01T08:15");
  await activity.getByLabel("Until").fill("2026-12-31T23:59");
  await activity.getByLabel("Needs you").check();
  await activity.getByRole("button", { name: "Apply" }).click();
  const wantActivity = { ...ACTIVITY, source: "you", since: "2026-01-01T08:15", until: "2026-12-31T23:59", needsYou: true };
  await expect.poll(() => saved(request, "filters:activity")).toEqual(wantActivity);
  // Research Memory: a search, then what remains uncertain, which applies at once.
  await open(page, "/memory");
  const memory = page.getByRole("form", { name: "Search Research Memory" });
  await memory.getByLabel("Kind").fill("claim");
  await memory.getByRole("button", { name: "Search", exact: true }).click();
  await page.getByRole("button", { name: "What remains uncertain" }).click();
  await expect.poll(() => saved(request, "filters:memory")).toEqual({ ...MEMORY, kind: "claim", standing: "open" });
  // Experiments: a phase, which applies when chosen.
  await open(page, "/experiments");
  await page.getByLabel("Phase").selectOption("pilot");
  await expect.poll(() => saved(request, "filters:experiments")).toEqual({ phase: "pilot" });
  // Each reopens with them, in a fresh window.
  const { context, page: other } = await fresh(browser);
  await other.goto(`${origin()}/activity`);
  const otherActivity = other.getByRole("form", { name: "Filter the activity" });
  await expect(line(other)).toContainText("Filtered as you left it.");
  await expect(otherActivity.getByRole("combobox", { name: "Source", exact: true })).toHaveValue("you");
  await expect(otherActivity.getByLabel("Since")).toHaveValue("2026-01-01T08:15");
  await expect(otherActivity.getByLabel("Until")).toHaveValue("2026-12-31T23:59");
  await expect(otherActivity.getByLabel("Needs you")).toBeChecked();
  await other.goto(`${origin()}/memory`);
  await expect(line(other)).toContainText("Filtered as you left it.");
  await expect(other.getByRole("form", { name: "Search Research Memory" }).getByLabel("Kind")).toHaveValue("claim");
  await expect(other.getByRole("button", { name: "What remains uncertain" })).toHaveAttribute("aria-pressed", "true");
  await other.goto(`${origin()}/experiments`);
  await expect(line(other)).toContainText("Filtered as you left it.");
  await expect(other.getByLabel("Phase")).toHaveValue("pilot");
  // Each line's Clear resets its view and saves the reset.
  for (const [path, key] of [["/experiments", "filters:experiments"], ["/memory", "filters:memory"], ["/activity", "filters:activity"]] as const) {
    await other.goto(`${origin()}${path}`);
    await line(other).getByRole("button", { name: "Clear" }).click();
    await expect(line(other)).toHaveCount(0);
    await expect.poll(() => saved(request, key)).toBeNull();
  }
  await expect(otherActivity.getByRole("combobox", { name: "Source", exact: true })).toHaveValue("");
  await expect(otherActivity.getByLabel("Needs you")).not.toBeChecked();
  await context.close();
});

test("Saved filters and columns that no longer hold: a value a view can't take is its default, a key it doesn't have is ignored, and a column that no longer exists is ignored, one always shown (real; the layout set through its API)", async ({ page, request }) => {
  await api(request, "POST", "/api/test/synthetic/spend");
  await api(request, "PUT", "/api/ui-state", {
    "filters:tasks": { status: "nope", profile: 5, since: "last 7 days", sort: "random", extra: "x" },
    "filters:activity": { source: "you", needsYou: "yes", until: "2026-13-01T00:00" },
    "filters:memory": "standing",
    "filters:experiments": { phase: "final" },
    "columns:recent-calls": ["gone"],
  });
  await open(page, "/tasks");
  const tasks = page.getByRole("form", { name: "Filter the tasks" });
  await expect(page.getByRole("list", { name: "Tasks" }).or(page.getByText("No tasks yet", { exact: false }))).toBeVisible();
  await expect(tasks.getByRole("combobox", { name: "Status", exact: true })).toHaveValue("");
  await expect(tasks.getByLabel("Profile")).toHaveValue("");
  await expect(tasks.getByLabel("Created since")).toHaveValue("");
  await expect(tasks.getByRole("combobox", { name: "Sort", exact: true })).toHaveValue("created");
  await expect(line(page)).toHaveCount(0);
  await open(page, "/activity");
  const activity = page.getByRole("form", { name: "Filter the activity" });
  await expect(line(page)).toContainText("Filtered as you left it.");
  await expect(activity.getByRole("combobox", { name: "Source", exact: true })).toHaveValue("you");
  await expect(activity.getByLabel("Needs you")).not.toBeChecked();
  await expect(activity.getByLabel("Until")).toHaveValue("");
  await open(page, "/memory");
  await expect(page.getByRole("button", { name: "What remains uncertain" })).toHaveAttribute("aria-pressed", "false");
  await expect(line(page)).toHaveCount(0);
  await open(page, "/experiments");
  await expect(page.getByLabel("Phase")).toHaveValue("");
  await expect(line(page)).toHaveCount(0);
  // The ledger: a saved column that no longer exists is ignored; none left, its own columns.
  const headers = (p: Page) => p.getByRole("grid", { name: "Recent calls" }).getByRole("columnheader").allTextContents();
  await open(page, "/providers");
  await openRecentCalls(page);
  await expect(page.getByRole("grid", { name: "Recent calls" })).toBeVisible();
  expect(await headers(page)).toEqual(["When", "Model", "Role", "Status", "Tokens in → out", "Estimated", "Error"]);
  await api(request, "PUT", "/api/ui-state", { "columns:recent-calls": ["gone", "model", "model", 4] });
  await page.reload();
  await openRecentCalls(page);
  await expect.poll(() => headers(page)).toEqual(["Model"]);
  // The last column shown can't be hidden.
  await page.getByText("Columns", { exact: true }).click();
  await expect(page.getByRole("group", { name: "Columns shown in Recent calls" }).getByRole("checkbox", { name: "Model" })).toBeDisabled();
});

test("The ledger's columns: the chooser saves the columns you show, in the table's order, and the ledger opens with them in a fresh window (real)", async ({ page, browser, request }) => {
  await api(request, "POST", "/api/test/synthetic/spend");
  await open(page, "/providers");
  await openRecentCalls(page);
  const grid = page.getByRole("grid", { name: "Recent calls" });
  await expect(grid).toBeVisible();
  await page.getByText("Columns", { exact: true }).click();
  const chooser = page.getByRole("group", { name: "Columns shown in Recent calls" });
  await chooser.getByRole("checkbox", { name: "Role" }).uncheck();
  await chooser.getByRole("checkbox", { name: "Error" }).uncheck();
  await expect.poll(() => saved(request, "columns:recent-calls")).toEqual(["when", "model", "status", "tokens", "usd"]);
  const want = ["When", "Model", "Status", "Tokens in → out", "Estimated"];
  expect(await grid.getByRole("columnheader").allTextContents()).toEqual(want);
  const { context, page: other } = await fresh(browser);
  await other.goto(`${origin()}/providers`);
  await openRecentCalls(other);
  await expect.poll(() => other.getByRole("grid", { name: "Recent calls" }).getByRole("columnheader").allTextContents()).toEqual(want);
  await context.close();
  // Shown again, in the table's own order.
  await chooser.getByRole("checkbox", { name: "Role" }).check();
  await expect.poll(() => saved(request, "columns:recent-calls")).toEqual(["when", "model", "role", "status", "tokens", "usd"]);
});

test("Each explorer waits for your filters before it lists, so none lists unfiltered first, and a link's filters stand however late your layout is read (real; your layout's read held back 1.5 s in flight)", async ({ browser, request }) => {
  await withBlocked(request, "U1.6 filters, the wait");
  await api(request, "POST", "/api/test/synthetic/memory");
  await api(request, "POST", "/api/test/synthetic/sweep");
  await api(request, "PUT", "/api/ui-state", {
    "filters:tasks": { ...TASKS, status: "blocked" },
    "filters:activity": { ...ACTIVITY, source: "you" },
    "filters:memory": { ...MEMORY, kind: "claim" },
    "filters:experiments": { phase: "pilot" },
  });
  const { context, page } = await fresh(browser);
  await page.route((u) => u.pathname === "/api/ui-state", async (r) => {
    if (r.request().method() !== "GET") return r.fallback();
    const answer = await r.fetch();
    await new Promise((done) => setTimeout(done, 1500));
    await r.fulfill({ response: answer });
  });
  // Every empty state's words, if any is ever drawn while the filters are read.
  await page.addInitScript(() => {
    const seen: string[] = ((window as unknown as { emptySeen: string[] }).emptySeen = []);
    const words = ["No tasks yet", "No tasks match", "No activity yet", "No activity matches", "No research records yet", "No records match", "No experiments yet", "No experiment has"];
    new MutationObserver(() => {
      const text = document.body?.innerText ?? "";
      for (const w of words) if (text.includes(w) && !seen.includes(w)) seen.push(w);
    }).observe(document, { subtree: true, childList: true, characterData: true });
  });
  // Each list's requests, as the page asks them.
  const asked: URL[] = [];
  page.on("request", (r) => asked.push(new URL(r.url())));
  const lists = [
    ["/tasks", (u: URL) => u.pathname === "/api/tickets" && u.searchParams.get("all") === "1", "status", "blocked", () => page.getByRole("list", { name: "Tasks" })],
    ["/activity", (u: URL) => u.pathname === "/api/event-log" && u.searchParams.get("limit") === "200", "source", "you", () => page.getByRole("form", { name: "Filter the activity" })],
    ["/memory", (u: URL) => u.pathname === "/api/research-memory" && u.searchParams.get("limit") === "100", "kind", "claim", () => page.getByRole("form", { name: "Search Research Memory" })],
    ["/experiments", (u: URL) => u.pathname === "/api/experiments", "phase", "pilot", () => page.getByLabel("Phase")],
  ] as const;
  for (const [path, isList, param, value, ready] of lists) {
    asked.length = 0;
    await page.goto(`${origin()}${path}`);
    await expect(line(page)).toBeVisible({ timeout: 10_000 });
    await expect(ready()).toBeVisible();
    await page.waitForTimeout(500);
    const made = asked.filter(isList);
    expect(made.length, path).toBeGreaterThan(0);
    for (const u of made) expect(u.searchParams.get(param), `${path}: ${u.pathname}${u.search}`).toBe(value);
    expect(await page.evaluate(() => (window as unknown as { emptySeen: string[] }).emptySeen), path).toEqual([]);
  }
  // A link, followed while your layout is still being read: its filters stand, and are saved.
  asked.length = 0;
  await page.goto(`${origin()}/tasks?status=done`);
  await expect(page.getByRole("form", { name: "Filter the tasks" }).getByRole("combobox", { name: "Status", exact: true })).toHaveValue("done");
  await page.waitForTimeout(2000);
  await expect(page.getByRole("form", { name: "Filter the tasks" }).getByRole("combobox", { name: "Status", exact: true })).toHaveValue("done");
  await expect(line(page)).toHaveCount(0);
  for (const u of asked.filter((x) => x.pathname === "/api/tickets" && x.searchParams.get("all") === "1")) expect(u.searchParams.get("status")).toBe("done");
  await expect.poll(() => saved(request, "filters:tasks")).toEqual({ ...TASKS, status: "done" });
  await rail(page).getByRole("button", { name: "Activity", exact: true }).click();
  await expect(page).toHaveURL(/\/activity$/);
  await expect(page.getByRole("form", { name: "Filter the activity" })).toBeVisible();
  await rail(page).getByRole("button", { name: "Tasks", exact: true }).click();
  await expect(page.getByRole("form", { name: "Filter the tasks" }).getByRole("combobox", { name: "Status", exact: true })).toHaveValue("done");
  await context.close();
});

test("A link opens its experiment even when your remembered phase leaves it off the list, and your phase stays as it was (real)", async ({ page, request }) => {
  await api(request, "POST", "/api/test/synthetic/sweep");
  const project = (await api(request, "POST", "/api/projects", { name: `U1.6 experiments ${Date.now()}` })).project as { id: string };
  const plain = (await api(request, "POST", `/api/projects/${project.id}/experiments`, { title: "No phase yet", command: "python3 run.py" })).experiment as { id: string };
  await api(request, "PUT", "/api/ui-state", { "filters:experiments": { phase: "pilot" } });
  await open(page, `/experiments?open=${plain.id}`);
  await expect(page.getByLabel("Phase")).toHaveValue("pilot");
  await expect(line(page)).toContainText("Filtered as you left it.");
  await expect(page.getByRole("list", { name: "Experiments" }).locator("[data-experiment]").first()).toBeVisible();
  await expect(page.locator(`[data-experiment="${plain.id}"]`)).toHaveCount(0);
  await expect(page.getByRole("region", { name: "The experiment" }).getByRole("heading", { name: "No phase yet" })).toBeVisible();
  await expect.poll(() => saved(request, "filters:experiments")).toEqual({ phase: "pilot" });
});

test("If your layout can't be read, each list loads unfiltered, with no line, and an inspector opens on the right (real; your layout's read answered 500)", async ({ browser, request }) => {
  await withBlocked(request, "U1.6 filters, no layout");
  await api(request, "POST", "/api/test/synthetic/memory");
  await api(request, "POST", "/api/test/synthetic/sweep");
  await api(request, "PUT", "/api/ui-state", {
    "filters:tasks": { ...TASKS, status: "blocked" },
    "filters:activity": { ...ACTIVITY, source: "nobody" },
    "filters:memory": { ...MEMORY, kind: "nothing" },
    "filters:experiments": { phase: "pilot" },
    inspectorPosition: "bottom",
  });
  const { context, page } = await fresh(browser, 1000);
  await page.route((u) => u.pathname === "/api/ui-state", (r) => (r.request().method() === "GET" ? r.fulfill({ status: 500, body: "unavailable" }) : r.fallback()));
  await page.goto(`${origin()}/tasks`);
  const list = page.getByRole("list", { name: "Tasks" });
  await expect(list.locator("[data-ticket]").first()).toBeVisible({ timeout: 15_000 });
  expect(new Set(await readAll(list, "data-status")).size).toBeGreaterThan(1);
  await expect(line(page)).toHaveCount(0);
  await list.locator("[data-ticket]").first().click();
  await expect(page.getByRole("complementary", { name: "Ticket inspector" })).toBeVisible();
  await expect(page.locator("[data-inspector-column]")).not.toHaveAttribute("data-position", "bottom");
  for (const [path, rows] of [["/activity", "Activity, newest first"], ["/memory", "Research records"], ["/experiments", "Experiments"]] as const) {
    await page.goto(`${origin()}${path}`);
    await expect(page.getByRole("list", { name: rows }).getByRole("listitem").first()).toBeVisible({ timeout: 15_000 });
    await expect(line(page)).toHaveCount(0);
  }
  await expect(page.getByLabel("Phase")).toHaveValue("");
  await context.close();
});

test("The line, in both themes at 100% and at 130% comfortable: axe finds nothing serious, nothing scrolls sideways or is squeezed, and the page itself never scrolls (real)", async ({ page, request }) => {
  await withBlocked(request, "U1.6 filters, axe");
  await api(request, "POST", "/api/test/synthetic/sweep");
  await api(request, "PUT", "/api/ui-state", {
    "filters:tasks": { ...TASKS, status: "blocked", q: "data" },
    "filters:activity": { ...ACTIVITY, source: "you", needsYou: true },
    "filters:memory": { ...MEMORY, standing: "open" },
    "filters:experiments": { phase: "pilot" },
  });
  const { default: AxeBuilder } = await import("@axe-core/playwright");
  for (const textScale of [100, 130]) {
    await api(request, "PUT", "/api/settings", { density: textScale === 130 ? "comfortable" : "compact", textScale, reduceMotion: false });
    for (const theme of ["light", "dark"] as const) {
      await api(request, "PUT", "/api/settings", { theme });
      for (const p of ["/tasks", "/activity", "/memory", "/experiments"]) {
        await open(page, p);
        await expect(line(page)).toBeVisible();
        await page.waitForTimeout(400);
        await expect(page.locator("html")).toHaveAttribute("data-theme", theme);
        const r = await new AxeBuilder({ page }).analyze();
        expect(r.violations.filter((v) => v.impact === "serious" || v.impact === "critical").map((v) => `${v.id}: ${v.nodes.map((n) => n.target.join(" ")).join("; ")}`), `${p} ${theme} ${textScale}%`).toEqual([]);
        const broken = await page.evaluate(() => {
          const out: string[] = [];
          const doc = document.scrollingElement!;
          if (doc.scrollHeight > innerHeight + 1 || doc.scrollWidth > innerWidth + 1) out.push(`the page scrolls: ${doc.scrollWidth}×${doc.scrollHeight}`);
          for (const el of document.querySelectorAll<HTMLElement>("body *")) {
            if (el.closest("[data-terminal], .react-flow")) continue;
            const cs = getComputedStyle(el);
            const b = el.getBoundingClientRect();
            if (b.width <= 1 || b.height <= 1) continue;
            if (el.tagName !== "PRE" && el.getAttribute("role") !== "tablist" && !el.matches('[role="grid"], :has(> [role="grid"])') && /(auto|scroll)/.test(cs.overflowX) && el.scrollWidth > el.clientWidth + 1) out.push(`sideways: ${el.tagName} ${el.className}`);
            if (cs.textOverflow === "ellipsis" && el.scrollWidth > el.clientWidth + 1 && el.clientWidth < 3 * parseFloat(cs.fontSize)) out.push(`squeezed: ${el.tagName} "${el.textContent?.slice(0, 30)}"`);
          }
          const l = document.querySelector<HTMLElement>("[data-remembered-filters]");
          if (l && l.scrollWidth > l.clientWidth + 1) out.push("the line is cut");
          return out;
        });
        expect(broken, `${p} ${theme} ${textScale}%`).toEqual([]);
      }
    }
  }
});

/** A free port on the loopback. */
function freePort(): Promise<number> {
  return new Promise((ok, fail) => {
    const s = createServer();
    s.listen(0, "127.0.0.1", () => {
      const port = (s.address() as { port: number }).port;
      s.close(() => ok(port));
    });
    s.on("error", fail);
  });
}
/** Its own MROS, started as the suite's is (e2e/global-setup.ts): the debug binary serving the built UI on a
 *  free port, on the data folder given, its secrets in a file there, never the Keychain or your store. */
async function startOwn(data: string) {
  const binary = resolve(import.meta.dirname, "../../target/debug/mros");
  const port = await freePort();
  const child = spawn(binary, ["up", "--no-browser", "--port", String(port)], {
    env: { ...process.env, MROS_DATA_DIR: data, MROS_SECRET_STORE: "file", MROS_TEST_SHOW_PRESENCE: "1", MROS_NO_DEMO: "1", MROS_TEST_RUNTIMES: "1" },
    stdio: ["ignore", "pipe", "pipe"],
  });
  const url = await new Promise<string>((ok, fail) => {
    let out = "";
    const timer = setTimeout(() => fail(new Error(`MROS didn't start: ${out}`)), 20_000);
    child.stdout!.on("data", (d) => {
      out += d.toString();
      const m = out.match(/mros up: open (http:\/\/127\.0\.0\.1:\d+\/#token=\S+)/);
      if (m) {
        clearTimeout(timer);
        ok(m[1]);
      }
    });
    child.on("exit", (code) => {
      clearTimeout(timer);
      fail(new Error(`MROS exited (${code}): ${out}`));
    });
  });
  return { child, url, origin: `http://127.0.0.1:${port}` };
}
/** Stopped, as the suite's is; killed if it hasn't gone in 5 s. */
async function stopOwn(child: ChildProcess) {
  if (child.exitCode !== null || child.signalCode !== null) return;
  const gone = new Promise((done) => child.once("exit", done));
  child.kill("SIGTERM");
  await Promise.race([gone, new Promise((done) => setTimeout(done, 5_000))]);
  if (child.exitCode === null && child.signalCode === null) {
    child.kill("SIGKILL");
    await gone;
  }
}

test("Every preference survives a restart: its own MROS started on its own data, each set, MROS stopped and started again on the same data, and each found, by MROS and on the page in a fresh window (real; its own MROS, isolated, stopped even if a check fails)", async ({ browser, playwright }) => {
  test.setTimeout(180_000);
  const data = mkdtempSync(join(tmpdir(), "mros-e2e-restart-"));
  let own: Awaited<ReturnType<typeof startOwn>> | null = null;
  const request = await playwright.request.newContext();
  try {
    own = await startOwn(data);
    const call = async (method: "GET" | "POST" | "PUT", path: string, body?: unknown) => {
      const r = await request.fetch(`${own!.origin}${path}`, { method, headers: { "x-mros-token": readFileSync(join(data, "api-token"), "utf8").trim(), "content-type": "application/json" }, data: body === undefined ? undefined : JSON.stringify(body) });
      expect(r.ok(), `${method} ${path}: ${r.status()}`).toBe(true);
      return r.json();
    };
    await call("POST", "/api/test/synthetic/memory");
    await call("POST", "/api/test/synthetic/spend");
    await call("POST", "/api/test/synthetic/sweep");
    const settings = { theme: "dark", density: "comfortable", textScale: 120, reduceMotion: true };
    const layout = {
      railPinned: [{ kind: "page", id: "memory" }],
      railOrder: ["system", "research", "agents", "record", "workspace"],
      inspectorPosition: "bottom",
      inspectorHeight: 260,
      "filters:tasks": { ...TASKS, status: "blocked", since: "2026-01-01T08:15" },
      "filters:activity": { ...ACTIVITY, source: "you", until: "2026-12-31T23:59", needsYou: true },
      "filters:memory": { ...MEMORY, kind: "claim" },
      "filters:experiments": { phase: "pilot" },
      "columns:recent-calls": ["when", "model", "usd"],
    };
    await call("PUT", "/api/settings", settings);
    await call("PUT", "/api/ui-state", layout);
    await stopOwn(own.child);
    own = await startOwn(data);
    // MROS has them all.
    expect(await call("GET", "/api/settings")).toMatchObject(settings);
    expect(await call("GET", "/api/ui-state")).toMatchObject(layout);
    // And the page applies them all, in a fresh window.
    const context = await browser.newContext({ viewport: { width: 1280, height: 1300 } });
    const page = await context.newPage();
    await page.goto(own.url);
    await page.goto(`${own.origin}/tasks`);
    await expect(page.locator("html")).toHaveAttribute("data-theme", "dark");
    await expect(page.locator("html")).toHaveAttribute("data-density", "comfortable");
    await expect(page.locator("html")).toHaveAttribute("data-text-scale", "120");
    await expect(page.locator("html")).toHaveAttribute("data-reduce-motion", "on");
    await expect.poll(() => rail(page).getByRole("group").evaluateAll((els) => els.map((g) => g.querySelector("h2")?.textContent))).toEqual(["Pinned", "System", "Research", "Agents", "Record", "Workspace"]);
    await expect(rail(page).getByRole("group", { name: "Pinned" }).getByRole("button", { name: "Research Memory", exact: true })).toBeVisible();
    const tasks = page.getByRole("form", { name: "Filter the tasks" });
    await expect(tasks.getByRole("combobox", { name: "Status", exact: true })).toHaveValue("blocked");
    await expect(tasks.getByLabel("Created since")).toHaveValue("2026-01-01T08:15");
    await expect(line(page)).toContainText("Filtered as you left it.");
    await page.goto(`${own.origin}/activity`);
    const activity = page.getByRole("form", { name: "Filter the activity" });
    await expect(activity.getByRole("combobox", { name: "Source", exact: true })).toHaveValue("you");
    await expect(activity.getByLabel("Until")).toHaveValue("2026-12-31T23:59");
    await expect(activity.getByLabel("Needs you")).toBeChecked();
    await page.goto(`${own.origin}/memory`);
    await expect(page.getByRole("form", { name: "Search Research Memory" }).getByLabel("Kind")).toHaveValue("claim");
    await page.getByRole("list", { name: "Research records" }).getByRole("listitem").first().locator("button").first().click();
    await expect(page.locator("[data-inspector-column]")).toHaveAttribute("data-position", "bottom");
    await expect(page.locator("[data-inspector-column]")).toHaveCSS("height", "260px");
    await page.goto(`${own.origin}/experiments`);
    await expect(page.getByLabel("Phase")).toHaveValue("pilot");
    await page.goto(`${own.origin}/providers`);
    await openRecentCalls(page);
    await expect.poll(() => page.getByRole("grid", { name: "Recent calls" }).getByRole("columnheader").allTextContents()).toEqual(["When", "Model", "Estimated"]);
    await context.close();
  } finally {
    if (own) await stopOwn(own.child);
    await request.dispose();
    if (data.includes("mros-e2e-restart-")) rmSync(data, { recursive: true, force: true });
  }
});

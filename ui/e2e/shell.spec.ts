// U1.3: the shell in WebKit (docs/U1-3-SHELL.md). The keyboard layer: each shortcut works; while you
// type only ⌘K and Esc do; in the terminal only ⌘K, so ⌘B and ⇧⌘E leave its session running
// (inventory CH-11); ⌘B and "Show sidebar" show an auto-hidden rail over the page (SH-20, CH-3); ⌘N
// makes exactly one chat, and none while typing or on a held key's repeat; ⌘W closes the panel's tab
// (SP-6); Esc closes the inspector. These run in WebKit, not the app's window: ⌘W and ⌘N there are
// checked only after a rebuild.
import { test, expect, type APIRequestContext, type Page } from "@playwright/test";
import { api, forgetViews, origin, state } from "./helpers";

// U1.6: the filters a test applies are kept in your layout; put back to none, so the next test isn't filtered.
test.afterEach(async ({ request }) => forgetViews(request));

test.describe.configure({ mode: "serial" });

let project: string;
let chat: string;
const pane = (view: string) => `?pane=${encodeURIComponent(JSON.stringify({ kind: "home", view }))}`;
const chatUrl = (view?: string) => `${origin()}/projects/${encodeURIComponent(project)}/chats/${encodeURIComponent(chat)}${view ? pane(view) : ""}`;
const chatCount = async (request: APIRequestContext) => ((await api(request, "GET", "/api/chats")).chats as { projectId: string }[]).filter((c) => c.projectId === project).length;

async function open(page: Page, url: string) {
  await page.goto(state().url);
  await page.goto(url);
}

// The dock saves its open tab: each test leaves it closed, so the next page doesn't start with one.
test.afterEach(async ({ request }) => {
  await api(request, "PUT", "/api/ui-state", { dockOpen: false, dockTab: "" });
});

test.beforeAll(async ({ request }) => {
  const p = await api(request, "POST", "/api/projects", { name: "Shell keys" });
  project = (p.project ?? p).id;
  const c = await api(request, "POST", `/api/projects/${project}/chats`, {});
  chat = (c.chat ?? c).id;
  await api(request, "PUT", "/api/ui-state", { sidebarOpen: true });
});

test("⌘B hides and shows the rail, but not while you type in the message box", async ({ page, request }) => {
  await open(page, chatUrl());
  const rail = page.getByRole("button", { name: "Hide sidebar" });
  await expect(rail).toBeVisible();
  await page.locator("main, body").first().click({ position: { x: 600, y: 400 } });
  await page.keyboard.press("Meta+B");
  await expect(rail).toBeHidden();
  await page.keyboard.press("Meta+B");
  await expect(rail).toBeVisible();
  // Typing: Ctrl+B and ⌘B in the message box leave the rail alone (CH-11's report).
  // Each alone, with time to act: two toggles would cancel out.
  await page.getByRole("textbox", { name: "Message" }).click();
  for (const combo of ["Meta+B", "Control+B"]) {
    await page.keyboard.press(combo);
    await page.waitForTimeout(400);
    await expect(rail, combo).toBeVisible();
  }
  await api(request, "PUT", "/api/ui-state", { sidebarOpen: true });
});

test("an auto-hidden rail: ⌘B and Show sidebar show it over the page; Esc and a navigation put it away", async ({ page }) => {
  // 300 + 380 + 360 px don't fit in 1,000: with the panel open the rail hides itself.
  await page.setViewportSize({ width: 1000, height: 800 });
  await open(page, chatUrl("files"));
  await expect(page.getByRole("button", { name: "Hide sidebar" })).toBeHidden();
  await page.keyboard.press("Meta+B");
  await expect(page.locator("[data-rail-over]")).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(page.locator("[data-rail-over]")).toHaveCount(0);
  await page.getByRole("button", { name: "Show sidebar" }).click();
  await expect(page.locator("[data-rail-over]")).toBeVisible();
  await page.locator("[data-rail-over]").getByRole("button", { name: "Activity" }).click();
  await expect(page).toHaveURL(/\/activity/);
  await expect(page.locator("[data-rail-over]")).toHaveCount(0);
});

test("⇧⌘E opens and closes the Experiments pane, and does nothing in the message box; ⌘W closes the open tab", async ({ page }) => {
  await open(page, chatUrl());
  await page.locator("body").click({ position: { x: 600, y: 300 } });
  await page.keyboard.press("Shift+Meta+E");
  await expect(page).toHaveURL(/experiments/);
  await expect(page.getByRole("complementary", { name: "Side panel" })).toBeVisible();
  await page.keyboard.press("Shift+Meta+E");
  await expect(page.getByRole("complementary", { name: "Side panel" })).toHaveCount(0);
  await page.getByRole("textbox", { name: "Message" }).click();
  await page.keyboard.press("Shift+Meta+E");
  await page.waitForTimeout(400);
  await expect(page.getByRole("complementary", { name: "Side panel" })).toHaveCount(0);
  // ⌘W: the open tab closes, as its button has always said.
  await open(page, chatUrl("files"));
  await expect(page.getByRole("complementary", { name: "Side panel" })).toBeVisible();
  await page.locator("body").click({ position: { x: 500, y: 300 } });
  await page.keyboard.press("Meta+W");
  // The Files tab closes, and the tab before it shows, as its close button does; the last one closes the panel.
  const tabs = page.getByRole("tablist", { name: "Panes" });
  await expect(tabs.getByRole("tab", { name: "Files" })).toHaveCount(0);
  await expect(tabs.getByRole("tab", { name: "Experiments" })).toHaveAttribute("aria-selected", "true");
  await page.locator("body").click({ position: { x: 500, y: 300 } });
  await page.keyboard.press("Meta+W");
  await expect(page.getByRole("complementary", { name: "Side panel" })).toHaveCount(0);
});

test("⌘N makes exactly one chat and opens it; none while typing; none on a held key's repeat", async ({ page, request }) => {
  await open(page, chatUrl());
  const before = await chatCount(request);
  await page.locator("body").click({ position: { x: 600, y: 300 } });
  await page.keyboard.down("Meta");
  await page.keyboard.down("n");
  await page.keyboard.down("n");
  await page.keyboard.down("n");
  await page.keyboard.up("n");
  await page.keyboard.up("Meta");
  await expect.poll(() => chatCount(request)).toBe(before + 1);
  await expect(page).not.toHaveURL(new RegExp(chat));
  await page.waitForTimeout(500);
  expect(await chatCount(request)).toBe(before + 1);
  await page.getByRole("textbox", { name: "Message" }).click();
  await page.keyboard.press("Meta+N");
  await page.waitForTimeout(700);
  expect(await chatCount(request)).toBe(before + 1);
});

test("Esc closes the inspector, from its list or the view's search box", async ({ page, request }) => {
  const f = await api(request, "POST", "/api/test/synthetic/memory");
  await open(page, `${origin()}/memory`);
  await page.getByLabel("Search the records").fill("count bonus raised");
  await page.getByRole("button", { name: "Search", exact: true }).click();
  await page.locator(`[data-record="${f.claim}"]`).click();
  const inspector = page.getByRole("complementary", { name: "Record inspector" });
  await expect(inspector).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(inspector).toHaveCount(0);
  await page.locator(`[data-record="${f.claim}"]`).click();
  await expect(inspector).toBeVisible();
  await page.getByLabel("Search the records").click();
  await page.keyboard.press("Escape");
  await expect(inspector).toHaveCount(0);
});

test("in the terminal, ⌘B, ⇧⌘E and Esc are the shell's: its session keeps running (CH-11)", async ({ page }) => {
  // A ?pane=terminal link opens the dock's terminal (U1.3), and the address drops the pane.
  await open(page, chatUrl("terminal"));
  await expect(page).not.toHaveURL(/pane=/);
  const terminal = page.getByRole("group", { name: "Terminal · Shell keys" });
  await expect(terminal.locator(".xterm")).toBeVisible();
  await terminal.click();
  const rail = page.getByRole("button", { name: "Hide sidebar" });
  const railShown = await rail.isVisible();
  await page.keyboard.press("Meta+B");
  await page.keyboard.press("Shift+Meta+E");
  await page.keyboard.press("Escape");
  await page.waitForTimeout(500);
  await expect(page.getByRole("complementary", { name: "Side panel" })).toHaveCount(0);
  await expect(page.getByRole("tab", { name: "Terminal · Shell keys" })).toHaveAttribute("aria-selected", "true");
  await expect(terminal.locator(".xterm")).toBeVisible();
  await expect(terminal).not.toContainText("[terminal closed]");
  expect(await rail.isVisible()).toBe(railShown);
});

test("the rail, grouped by work: five groups in order, each with its entries; Customize is now Skills", async ({ page }) => {
  await open(page, chatUrl());
  const nav = page.getByRole("navigation", { name: "Main" });
  const groups = nav.getByRole("group");
  await expect(groups).toHaveCount(5);
  expect(await groups.evaluateAll((els) => els.map((g) => g.querySelector("h2")?.textContent))).toEqual(["Research", "Agents", "Record", "Workspace", "System"]);
  const names = (n: number) => nav.locator(`[data-rail-group="${n}"] > ul > li > button`).evaluateAll((els) => els.map((b) => b.getAttribute("aria-label") ?? b.textContent?.replace("⌘N", "").trim()));
  expect(await names(1)).toEqual(["Research Memory", "Experiments"]);
  expect(await names(2)).toEqual(["Agent Control Center", "Tasks", "Harness Evolution"]);
  expect(await names(3)).toEqual(["Activity"]);
  expect(await names(4)).toEqual(["New Chat"]);
  expect(await names(5)).toEqual(["Compute", "Environment", "Providers & Spending", "Settings", "Skills"]);
  await expect(nav.getByRole("button", { name: "Customize" })).toHaveCount(0);
});

test("⌘1–5 move the focus to a group and open or create nothing; with the rail hidden, ⌘1 shows it over the page", async ({ page, request }) => {
  await open(page, `${origin()}/activity`);
  await page.locator("body").click({ position: { x: 700, y: 400 } });
  const before = await chatCount(request);
  const expected: [string, string][] = [["Meta+1", "Research Memory"], ["Meta+2", "Agent Control Center"], ["Meta+3", "Activity"], ["Meta+4", "New Chat"], ["Meta+5", "Compute"]];
  for (const [combo, name] of expected) {
    await page.keyboard.press(combo);
    await expect.poll(() => page.evaluate(() => document.activeElement?.getAttribute("aria-label") ?? document.activeElement?.textContent?.replace("⌘N", "").trim()), { message: combo }).toBe(name);
  }
  await page.waitForTimeout(500);
  await expect(page).toHaveURL(/\/activity$/);
  expect(await chatCount(request)).toBe(before);
  // Hidden: ⌘1 shows it over the page.
  await page.getByRole("button", { name: "Hide sidebar" }).click();
  await page.keyboard.press("Meta+1");
  await expect(page.locator("[data-rail-over]")).toBeVisible();
  await expect.poll(() => page.evaluate(() => document.activeElement?.getAttribute("aria-label"))).toBe("Research Memory");
  await page.keyboard.press("Escape");
  await page.keyboard.press("Meta+B");
  await expect(page.getByRole("button", { name: "Hide sidebar" })).toBeVisible();
});

test("one main landmark; the two skip links come first, show when focused, and move the focus", async ({ page }) => {
  await open(page, `${origin()}/activity`);
  await expect(page.getByRole("main")).toHaveCount(1);
  await page.locator("body").press("Alt+Tab");
  const content = page.locator('[data-skip="content"]');
  await expect(content).toBeFocused();
  expect((await content.boundingBox())!.width).toBeGreaterThan(40);
  await page.keyboard.press("Enter");
  await expect(page.locator("main#main")).toBeFocused();
  await expect(page).toHaveURL(/\/activity$/);
  // From the top again: WebKit tabs on from where the focus last was.
  await open(page, `${origin()}/activity`);
  await page.locator("body").press("Alt+Tab");
  await page.keyboard.press("Alt+Tab");
  await expect(page.locator('[data-skip="navigation"]')).toBeFocused();
  await page.keyboard.press("Enter");
  await expect.poll(() => page.evaluate(() => document.activeElement?.getAttribute("aria-label"))).toBe("Research Memory");
});

test("a project's \"+\" is reached by keyboard (SH-45); New Chat with no project says one comes first (SH-26)", async ({ page }) => {
  await open(page, chatUrl());
  const row = page.getByRole("button", { name: "Shell keys", exact: true });
  await row.focus();
  await page.keyboard.press("Alt+Tab");
  await expect(page.getByRole("button", { name: "New Chat · Shell keys" })).toBeFocused();
  // No project: the server's list answered as empty, for this page only.
  await page.route("**/api/projects", (r) => (r.request().method() === "GET" ? r.fulfill({ json: { projects: [] } }) : r.continue()));
  await open(page, `${origin()}/activity`);
  await page.getByRole("button", { name: "New Chat", exact: true }).click();
  await expect(page.getByRole("status").filter({ hasText: "Create a project first" })).toBeVisible();
  await page.getByRole("button", { name: "Dismiss" }).click();
  await page.locator("body").click({ position: { x: 700, y: 400 } });
  await page.keyboard.press("Meta+N");
  await expect(page.getByRole("status").filter({ hasText: "Create a project first" })).toBeVisible();
});

test("Skills lists the imported catalog from GET /api/skills; none of R1's or R2's words remain", async ({ page }) => {
  await open(page, `${origin()}/customize`);
  await expect(page.getByRole("heading", { level: 1, name: "Skills" })).toBeVisible();
  const removed = ["No skills yet.", "Skills uploaded here", "Skill upload arrives", "LaTeX templates", "Not yet available"];
  for (const words of removed) await expect(page.getByText(words)).toHaveCount(0);
  // A synthetic catalog, as the server would send it.
  await page.route("**/api/skills", (r) => r.fulfill({ json: { catalog: { id: "sc_1", digest: "d", createdAt: Date.now() - 3_600_000, source: { path: "/x", commit: "abcdef1234", openresearchVersion: "0.9" }, packages: { "lit-review": "h1", sweep: "h2" } }, packages: [
    { id: "h1", name: "lit-review", description: "Search and read the literature.", digest: "h1", files: 3, bytes: 900, commands: ["orx lit"], unknownCommands: [] },
    { id: "h2", name: "sweep", description: "Plan a sweep.", digest: "h2", files: 1, bytes: 300, commands: ["orx exp"], unknownCommands: ["orx frobnicate"] },
  ] } }));
  await page.reload();
  const list = page.getByRole("list", { name: "Skills in the catalog" });
  await expect(list.locator("[data-skill]")).toHaveCount(2);
  await expect(list.locator('[data-skill="sweep"]')).toContainText("orx frobnicate");
  await expect(page.getByText("from commit abcdef1")).toBeVisible();
  for (const words of removed) await expect(page.getByText(words)).toHaveCount(0);
});

test("the native window's ties, simulated: the rail stays transparent over the material; nothing focusable beside the traffic lights", async ({ page }) => {
  await page.addInitScript(() => ((window as unknown as { __MROS_MAC_TITLEBAR__: boolean }).__MROS_MAC_TITLEBAR__ = true));
  // A chat and a narrow page first, with the rail hidden: their top strips keep the lights' inset too.
  const inLights = () => page.evaluate(() => [...document.querySelectorAll<HTMLElement>('a[href], button, input, select, textarea, [tabindex]:not([tabindex="-1"])')]
    .map((el) => ({ el, r: el.getBoundingClientRect() }))
    .filter(({ r }) => r.width > 1 && r.height > 1 && r.left < 82 && r.top < 44)
    .map(({ el }) => el.getAttribute("aria-label") ?? el.textContent));
  await api(page.request, "PUT", "/api/ui-state", { sidebarOpen: false });
  for (const path of [chatUrl(), `${origin()}/settings`]) {
    await open(page, path);
    await expect(page.getByRole("button", { name: "Show sidebar" })).toBeVisible();
    expect(await inLights(), path).toEqual([]);
  }
  await api(page.request, "PUT", "/api/ui-state", { sidebarOpen: true });
  await open(page, `${origin()}/activity`);
  await expect(page.locator("html")).toHaveClass(/mac-titlebar/);
  const backgrounds = await page.locator("aside").first().evaluate((rail) => [rail, ...rail.querySelectorAll('nav, [role="group"], [role="group"] > ul')].map((el) => getComputedStyle(el).backgroundColor));
  for (const bg of backgrounds) expect(bg).toBe("rgba(0, 0, 0, 0)");
  for (const hidden of [false, true]) {
    if (hidden) await page.getByRole("button", { name: "Hide sidebar" }).click();
    const inStrip = await page.evaluate(() => [...document.querySelectorAll<HTMLElement>('a[href], button, input, select, textarea, [tabindex]:not([tabindex="-1"])')]
      .map((el) => ({ el, r: el.getBoundingClientRect() }))
      .filter(({ r }) => r.width > 1 && r.height > 1 && r.left < 82 && r.top < 44)
      .map(({ el }) => el.getAttribute("aria-label") ?? el.textContent));
    // With the rail shown, its header's Hide sidebar sits past the lights' inset; hidden, nothing does.
    expect(inStrip, hidden ? "rail hidden" : "rail shown").toEqual([]);
  }
  await page.keyboard.press("Meta+B");
});

const uiState = async (request: APIRequestContext) => (await api(request, "GET", "/api/ui-state")) as Record<string, unknown>;

test("every resize handle works by keyboard, saves on release, and two sizes changed in turn both survive a reload", async ({ page, request }) => {
  const f = await api(request, "POST", "/api/test/synthetic/memory");
  await open(page, `${origin()}/memory`);
  const rail = page.getByRole("separator", { name: "Resize the sidebar" });
  const railFrom = Number(await rail.getAttribute("aria-valuenow"));
  await rail.focus();
  await page.keyboard.press("ArrowLeft");
  await page.keyboard.press("ArrowLeft");
  await expect(rail).toHaveAttribute("aria-valuenow", String(railFrom - 32));
  await expect.poll(async () => (await uiState(request)).railWidth).toBe(railFrom - 32);
  // The inspector's, after the rail's: both are kept (each is a key of its own).
  await page.getByLabel("Search the records").fill("count bonus raised");
  await page.getByRole("button", { name: "Search", exact: true }).click();
  await page.locator(`[data-record="${f.claim}"]`).click();
  const column = page.getByRole("separator", { name: "Resize the inspector" });
  const from = Number(await column.getAttribute("aria-valuenow"));
  await column.focus();
  for (let i = 0; i < 3; i++) await page.keyboard.press("ArrowLeft");
  await expect(column).toHaveAttribute("aria-valuenow", String(from + 48));
  await expect.poll(async () => (await uiState(request)).inspectorWidth).toBe(from + 48);
  expect((await uiState(request)).railWidth).toBe(railFrom - 32);
  await page.keyboard.press("Home");
  await expect(column).toHaveAttribute("aria-valuenow", await column.getAttribute("aria-valuemin") as string);
  await page.keyboard.press("End");
  const end = Number(await column.getAttribute("aria-valuemax"));
  await expect(column).toHaveAttribute("aria-valuenow", String(end));
  await page.keyboard.press("ArrowRight");
  await expect.poll(async () => (await uiState(request)).inspectorWidth).toBe(end - 16);
  // A reload keeps both.
  await page.reload();
  await expect(rail).toHaveAttribute("aria-valuenow", String(railFrom - 32));
  await page.getByLabel("Search the records").fill("count bonus raised");
  await page.getByRole("button", { name: "Search", exact: true }).click();
  await page.locator(`[data-record="${f.claim}"]`).click();
  await expect(column).toHaveAttribute("aria-valuenow", String(end - 16));
  expect(Math.round((await page.locator("[data-inspector-column]").boundingBox())!.width)).toBe(end - 16);
  // The side panel's, on a chat.
  await open(page, chatUrl("files"));
  const panel = page.getByRole("separator", { name: "Resize the side panel" });
  const p0 = Number(await panel.getAttribute("aria-valuenow"));
  await panel.focus();
  await page.keyboard.press("ArrowLeft");
  await expect.poll(async () => (await uiState(request)).panelWidth).toBe(p0 + 16);
  await api(request, "PUT", "/api/ui-state", { railWidth: railFrom, panelWidth: p0, inspectorWidth: 440 });
});

test("the breadcrumbs: group › page; an open inspector's object last, its page step closing it; Compute › Instances; a chat's Workspace › project › chat", async ({ page, request }) => {
  const f = await api(request, "POST", "/api/test/synthetic/memory");
  const crumbs = page.getByRole("navigation", { name: "Breadcrumb" });
  const steps = () => crumbs.locator("li:not([aria-hidden])").evaluateAll((els) => els.map((e) => e.textContent?.trim()));
  await open(page, `${origin()}/tasks`);
  expect(await steps()).toEqual(["Agents", "Tasks"]);
  await expect(crumbs.locator('[aria-current="page"]')).toHaveText("Tasks");
  await open(page, `${origin()}/instances`);
  expect(await steps()).toEqual(["System", "Compute", "Instances"]);
  await open(page, `${origin()}/memory`);
  await page.getByLabel("Search the records").fill("count bonus raised");
  await page.getByRole("button", { name: "Search", exact: true }).click();
  await page.locator(`[data-record="${f.claim}"]`).click();
  await expect.poll(steps).toEqual(["Research", "Research Memory", "A count bonus raised success to 40% of episodes."]);
  await crumbs.getByRole("button", { name: "Research Memory" }).click();
  await expect(page.getByRole("complementary", { name: "Record inspector" })).toHaveCount(0);
  expect(await steps()).toEqual(["Research", "Research Memory"]);
  await open(page, chatUrl());
  const chatCrumbs = page.getByRole("navigation", { name: "Breadcrumb" });
  const title = (await api(request, "GET", "/api/chats")).chats.find((c: { id: string }) => c.id === chat).title;
  await expect.poll(() => chatCrumbs.locator("li:not([aria-hidden])").evaluateAll((els) => els.map((e) => e.textContent?.trim()))).toEqual(["Workspace", "Shell keys", title]);
  await expect(chatCrumbs.getByRole("heading", { level: 1 })).toBeVisible();
});

const palette = (page: Page) => page.getByRole("dialog", { name: "Command palette" });
const options = (page: Page) => palette(page).getByRole("option");

test("⌘K opens the palette from a page, a text field and the terminal; Esc closes it and the focus returns", async ({ page }) => {
  await open(page, chatUrl());
  const box = page.getByRole("textbox", { name: "Message" });
  await box.click();
  await page.keyboard.press("Meta+K");
  await expect(palette(page)).toBeVisible();
  await expect(palette(page).getByRole("combobox")).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(palette(page)).toHaveCount(0);
  await expect(box).toBeFocused();
  // ⌘K again inside it closes it too.
  await page.keyboard.press("Meta+K");
  await page.keyboard.press("Meta+K");
  await expect(palette(page)).toHaveCount(0);
  await open(page, chatUrl("terminal"));
  const terminal = page.getByRole("group", { name: "Terminal" });
  await expect(terminal.locator(".xterm")).toBeVisible();
  await terminal.click();
  await page.keyboard.press("Meta+K");
  await expect(palette(page)).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(terminal).not.toContainText("[terminal closed]");
});

test("the palette finds every journey's entry by name, and opens it with Enter; it offers nothing that approves or spends", async ({ page }) => {
  await open(page, `${origin()}/settings`);
  await page.locator("body").click({ position: { x: 700, y: 500 } });
  await page.keyboard.press("Meta+K");
  // Its actions (pages aside, whose names may say "Spending"): none approves, denies, spends, cancels or starts.
  const actions = await palette(page).locator('[role="option"][data-key^="action:"]').allTextContents();
  expect(actions.length).toBeGreaterThan(4);
  expect(actions.join(" | ")).not.toMatch(/approve|deny|spend|cancel|start/i);
  for (const [typed, entry, path] of [["overview", "Overview", "/overview"], ["control", "Agent Control Center", "/agents"], ["memory", "Research Memory", "/memory"], ["tasks", "Tasks", "/tasks"], ["harness", "Harness Evolution", "/harness"], ["experiments", "Experiments", "/experiments"], ["activity", "Activity", "/activity"]]) {
    if (!(await palette(page).count())) {
      await page.locator("body").click({ position: { x: 700, y: 500 } });
      await page.keyboard.press("Meta+K");
    }
    await palette(page).getByRole("combobox").fill(typed);
    await expect(options(page).first()).toContainText(entry);
    await page.keyboard.press("Enter");
    await expect(page).toHaveURL(new RegExp(`${path}$`));
  }
});

test("from two characters it searches records, tasks and experiments, and opens each in its view; an id typed whole opens it too", async ({ page, request }) => {
  const memory = await api(request, "POST", "/api/test/synthetic/memory");
  const sweep = await api(request, "POST", "/api/test/synthetic/sweep");
  const ask = async (text: string) => {
    await page.locator("body").click({ position: { x: 700, y: 500 } });
    await page.keyboard.press("Meta+K");
    await palette(page).getByRole("combobox").fill(text);
  };
  await open(page, `${origin()}/activity`);
  // One character: no search is made.
  const searches: string[] = [];
  page.on("request", (r) => { if (/\/api\/(tickets\?all=1|research-memory\?|experiments)/.test(r.url())) searches.push(r.url()); });
  await ask("c");
  await page.waitForTimeout(500);
  expect(searches).toEqual([]);
  await page.keyboard.press("Escape");
  // A record.
  await ask("count bonus raised");
  // Earlier tests made the same synthetic claim: this test's own is picked by its key.
  const record = palette(page).locator(`[data-key="record:${memory.claim}"]`);
  await expect(record).toContainText("A count bonus raised success to 40% of episodes.");
  await expect(record).toContainText("Research record");
  await record.click();
  await expect(page.getByRole("complementary", { name: "Record inspector" })).toHaveAttribute("data-inspecting", memory.claim);
  await expect(page).toHaveURL(/\/memory$/);
  // An experiment.
  await ask("steps to goal");
  const exp = options(page).filter({ hasText: "Experiment ·" }).first();
  await expect(exp).toBeVisible();
  await exp.click();
  await expect(page.locator(`[data-experiment="${sweep.experiment}"]`)).toBeVisible();
  await expect(page.getByRole("region", { name: "The experiment" }).or(page.locator('section[aria-label="The experiment"]'))).not.toContainText("Choose an experiment");
  // The claim by its id.
  await ask(memory.claim);
  await expect(options(page).first()).toHaveText(new RegExp(`Open ${memory.claim}`));
  await page.keyboard.press("Enter");
  await expect(page.getByRole("complementary", { name: "Record inspector" })).toHaveAttribute("data-inspecting", memory.claim);
});

test("a task found by its title opens in the Task Explorer's inspector", async ({ page, request }) => {
  const scenario = { attempts: [{ report: { kind: "blocked", summary: "stuck", reason: "palette fixture" } }] };
  const asked = await api(request, "POST", "/api/objectives", { title: "Palette findable task", objective: "Test objective: palette", runtime: "script", runtimeOptions: { scenario }, limits: { retryBaseSeconds: 1, maxAttempts: 1 } });
  const approved = await api(request, "POST", `/api/approvals/${asked.approval.id}/approve`, undefined, true);
  const id = approved.ticket.id as string;
  await open(page, `${origin()}/activity`);
  await page.locator("body").click({ position: { x: 700, y: 500 } });
  await page.keyboard.press("Meta+K");
  await palette(page).getByRole("combobox").fill("Palette findable");
  const task = options(page).filter({ hasText: `Task · ${id}` });
  await expect(task).toHaveCount(1);
  await task.click();
  await expect(page).toHaveURL(/\/tasks$/);
  await expect(page.getByRole("complementary", { name: "Ticket inspector" })).toContainText("Palette findable task");
});

test("axe: no serious or critical violation with the palette open, in both themes", async ({ page, request }) => {
  for (const theme of ["light", "dark"] as const) {
    await api(request, "PUT", "/api/settings", { theme });
    await open(page, `${origin()}/activity`);
    await page.locator("body").click({ position: { x: 700, y: 500 } });
    await page.keyboard.press("Meta+K");
    await palette(page).getByRole("combobox").fill("re");
    await expect(options(page).first()).toBeVisible();
    const { default: AxeBuilder } = await import("@axe-core/playwright");
    const r = await new AxeBuilder({ page }).analyze();
    const bad = r.violations.filter((v) => v.impact === "serious" || v.impact === "critical").map((v) => `${v.id}: ${v.nodes.map((n) => n.target.join(" ")).join("; ")}`);
    expect(bad, theme).toEqual([]);
  }
  await api(request, "PUT", "/api/settings", { theme: "system" });
});

const dock = (page: Page) => page.getByRole("region", { name: "Dock" });

test("⇧⌘T and the chat's Terminal button open the project's terminal in the dock, named for it, and close it", async ({ page }) => {
  await open(page, chatUrl());
  await page.locator("body").click({ position: { x: 600, y: 300 } });
  await page.keyboard.press("Shift+Meta+T");
  await expect(dock(page).getByRole("tab", { name: "Terminal · Shell keys" })).toHaveAttribute("aria-selected", "true");
  await expect(page.getByRole("group", { name: "Terminal · Shell keys" }).locator(".xterm")).toBeVisible();
  const button = page.getByRole("navigation", { name: "Workspace" }).getByRole("button", { name: "Terminal" });
  await expect(button).toHaveAttribute("aria-pressed", "true");
  // The terminal took the focus, and keeps its keys: ⇧⌘T from the page closes it.
  await page.locator("body").click({ position: { x: 600, y: 200 } });
  await page.keyboard.press("Shift+Meta+T");
  await expect(dock(page)).toHaveCount(0);
  await button.click();
  await expect(dock(page)).toBeVisible();
  await button.click();
  await expect(dock(page)).toHaveCount(0);
});

test("the terminal keeps its session while you navigate", async ({ page }) => {
  await open(page, chatUrl("terminal"));
  const terminal = page.getByRole("group", { name: "Terminal · Shell keys" });
  await expect(terminal.locator(".xterm")).toBeVisible();
  await terminal.click();
  // The shell's own answer, not the typed text: 6 × 7 is worked out by the shell.
  await page.keyboard.type("echo dock-$((6*7))");
  await page.keyboard.press("Enter");
  await expect(terminal).toContainText("dock-42", { timeout: 15_000 });
  await page.getByRole("navigation", { name: "Main" }).getByRole("button", { name: "Activity" }).click();
  await expect(page).toHaveURL(/\/activity$/);
  await expect(terminal).toContainText("dock-42");
  await expect(terminal).not.toContainText("[terminal closed]");
  // ⌘W on its tab closes it, and the dock with it.
  await dock(page).getByRole("tab", { name: "Terminal · Shell keys" }).focus();
  await page.keyboard.press("Meta+W");
  await expect(dock(page)).toHaveCount(0);
});

test("a run's log opens in the dock from the Experiments pane, and ⌘W closes it", async ({ page, request }) => {
  const f = await api(request, "POST", "/api/test/synthetic/sweep");
  const all = (await api(request, "GET", "/api/experiments")).experiments as { id: string; title: string; project: { id: string } }[];
  const exp = all.find((e) => e.id === f.experiment)!;
  await open(page, `${origin()}/projects/${encodeURIComponent(exp.project.id)}${pane("experiments")}`);
  await page.getByRole("complementary", { name: "Side panel" }).getByRole("button", { name: exp.title }).first().click();
  const tab = dock(page).getByRole("tab", { name: `Log · ${exp.title}` });
  await expect(tab).toHaveAttribute("aria-selected", "true");
  await expect(dock(page).getByRole("tabpanel")).toContainText(exp.title);
  // The pane stays as it was: its list, not the log.
  await expect(page.getByRole("complementary", { name: "Side panel" }).getByRole("list", { name: "Experiments" })).toBeVisible();
  await tab.focus();
  await page.keyboard.press("Meta+W");
  await expect(dock(page)).toHaveCount(0);
});

test("the dock resizes by keyboard, and its height and open tab survive a reload", async ({ page, request }) => {
  await open(page, chatUrl("terminal"));
  const handle = page.getByRole("separator", { name: "Resize the dock" });
  const from = Number(await handle.getAttribute("aria-valuenow"));
  await handle.focus();
  await page.keyboard.press("ArrowUp");
  await page.keyboard.press("ArrowUp");
  await expect(handle).toHaveAttribute("aria-valuenow", String(from + 32));
  await expect.poll(async () => (await uiState(request)).dockHeight).toBe(from + 32);
  const saved = await uiState(request);
  expect(saved.dockOpen).toBe(true);
  expect(saved.dockTab).toBe(`terminal:${project}`);
  await page.reload();
  await expect(dock(page).getByRole("tab", { name: "Terminal · Shell keys" })).toHaveAttribute("aria-selected", "true");
  await expect(handle).toHaveAttribute("aria-valuenow", String(from + 32));
  expect(Math.round((await dock(page).boundingBox())!.height)).toBe(from + 32);
  await api(request, "PUT", "/api/ui-state", { dockHeight: from });
});

test("axe: no serious or critical violation with the dock open, in both themes", async ({ page, request }) => {
  for (const theme of ["light", "dark"] as const) {
    await api(request, "PUT", "/api/settings", { theme });
    await open(page, chatUrl("terminal"));
    await expect(page.getByRole("group", { name: "Terminal · Shell keys" }).locator(".xterm")).toBeVisible();
    const { default: AxeBuilder } = await import("@axe-core/playwright");
    const r = await new AxeBuilder({ page }).analyze();
    const bad = r.violations.filter((v) => v.impact === "serious" || v.impact === "critical").map((v) => `${v.id}: ${v.nodes.map((n) => n.target.join(" ")).join("; ")}`);
    expect(bad, theme).toEqual([]);
  }
  await api(request, "PUT", "/api/settings", { theme: "system" });
});

test("switching the dock's tabs keeps the terminal's session", async ({ page, request }) => {
  const f = await api(request, "POST", "/api/test/synthetic/sweep");
  const all = (await api(request, "GET", "/api/experiments")).experiments as { id: string; title: string; project: { id: string } }[];
  const exp = all.find((e) => e.id === f.experiment)!;
  await open(page, chatUrl("terminal"));
  const terminal = page.getByRole("group", { name: "Terminal · Shell keys" });
  await expect(terminal.locator(".xterm")).toBeVisible();
  await terminal.click();
  await page.keyboard.type("echo tab-$((5*9))");
  await page.keyboard.press("Enter");
  await expect(terminal).toContainText("tab-45", { timeout: 15_000 });
  // A log tab, from another project's pane: the terminal's tab is now behind it.
  // Navigated within the app, as a click would (a reload would start a new session).
  await page.evaluate((to) => { history.pushState(null, "", to); window.dispatchEvent(new PopStateEvent("popstate")); }, `/projects/${encodeURIComponent(exp.project.id)}${pane("experiments")}`);
  await expect(dock(page).getByRole("tab", { name: "Terminal · Shell keys" })).toBeVisible();
  await page.getByRole("complementary", { name: "Side panel" }).getByRole("button", { name: exp.title }).first().click();
  await expect(dock(page).getByRole("tab", { name: `Log · ${exp.title}` })).toHaveAttribute("aria-selected", "true");
  await expect(terminal).toBeHidden();
  await dock(page).getByRole("tab", { name: "Terminal · Shell keys" }).click();
  await expect(terminal).toBeVisible();
  await expect(terminal).toContainText("tab-45");
  await expect(terminal).not.toContainText("[terminal closed]");
});

test("the projects keep their room: nothing scrolls at 800 px; at 700 px the rail scrolls rather than squeeze them", async ({ page }) => {
  const measure = () => page.evaluate(() => {
    const nav = document.querySelector('nav[aria-label="Main"]')!;
    return { scrolls: nav.scrollHeight > nav.clientHeight + 1, workspace: Math.round(document.querySelector('[data-rail-group="4"]')!.getBoundingClientRect().height) };
  });
  await page.setViewportSize({ width: 1280, height: 800 });
  await open(page, `${origin()}/activity`);
  await expect(page.getByRole("navigation", { name: "Main" })).toBeVisible();
  const at800 = await measure();
  expect(at800.scrolls).toBe(false);
  expect(at800.workspace).toBeGreaterThanOrEqual(208);
  await page.setViewportSize({ width: 1280, height: 700 });
  const at700 = await measure();
  expect(at700.scrolls).toBe(true);
  expect(at700.workspace).toBeGreaterThanOrEqual(208);
  // Every System entry is still reached: the rail scrolls it into view.
  await page.getByRole("navigation", { name: "Main" }).getByRole("button", { name: "Skills" }).click();
  await expect(page).toHaveURL(/\/customize$/);
});

test("axe: a run's log open in the dock, its text focusable so the keyboard scrolls it", async ({ page, request }) => {
  const f = await api(request, "POST", "/api/test/synthetic/sweep");
  const all = (await api(request, "GET", "/api/experiments")).experiments as { id: string; title: string; project: { id: string } }[];
  const exp = all.find((e) => e.id === f.experiment)!;
  await open(page, `${origin()}/projects/${encodeURIComponent(exp.project.id)}${pane("experiments")}`);
  await page.getByRole("complementary", { name: "Side panel" }).getByRole("button", { name: exp.title }).first().click();
  const log = dock(page).getByLabel("Run log");
  await expect(log).toBeVisible();
  await log.focus();
  await expect(log).toBeFocused();
  const { default: AxeBuilder } = await import("@axe-core/playwright");
  const r = await new AxeBuilder({ page }).include("[data-dock]").analyze();
  expect(r.violations.filter((v) => v.impact === "serious" || v.impact === "critical").map((v) => `${v.id}: ${v.nodes.map((x) => x.target.join(" ")).join("; ")}`)).toEqual([]);
});

test("axe: an inspector open in its column, in both themes", async ({ page, request }) => {
  const f = await api(request, "POST", "/api/test/synthetic/memory");
  for (const theme of ["light", "dark"] as const) {
    await api(request, "PUT", "/api/settings", { theme });
    await open(page, `${origin()}/memory`);
    await page.getByLabel("Search the records").fill("count bonus raised");
    await page.getByRole("button", { name: "Search", exact: true }).click();
    await page.locator(`[data-record="${f.claim}"]`).click();
    await expect(page.getByRole("separator", { name: "Resize the inspector" })).toBeVisible();
    await expect(page.getByRole("complementary", { name: "Record inspector" })).toHaveAttribute("data-inspecting", f.claim);
    const { default: AxeBuilder } = await import("@axe-core/playwright");
    const r = await new AxeBuilder({ page }).analyze();
    const bad = r.violations.filter((v) => v.impact === "serious" || v.impact === "critical").map((v) => `${v.id}: ${v.nodes.map((n) => n.target.join(" ")).join("; ")}`);
    expect(bad, theme).toEqual([]);
  }
  await api(request, "PUT", "/api/settings", { theme: "system" });
});

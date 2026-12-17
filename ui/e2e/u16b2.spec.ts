// U1.6, batch 2 (docs/U1-6-CUSTOMIZATION.md §4, §5): the rail's pins and order, and the inspector's position,
// kept in the layout state on the server, in WebKit on the throwaway MROS. Every test puts the layout and
// the appearance back to the defaults, since the suite shares one MROS.
import { test, expect, type Page, type Browser } from "@playwright/test";
import { api, origin, scripted, state } from "./helpers";

test.afterEach(async ({ page, request }) => {
  await page.unrouteAll({ behavior: "ignoreErrors" });
  await api(request, "PUT", "/api/ui-state", { railPinned: [], railOrder: null, inspectorPosition: "right", inspectorHeight: null });
  await api(request, "PUT", "/api/settings", { density: "compact", textScale: 100, reduceMotion: false });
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
const groupNames = (page: Page) => rail(page).getByRole("group").evaluateAll((els) => els.map((g) => g.querySelector("h2")?.textContent));
const DEFAULT_GROUPS = ["Research", "Agents", "Record", "Workspace", "System"];
const blocks = { attempts: [{ report: { kind: "ready", summary: "planned", followUps: [{ title: "Gather the data", objective: "Find the data" }, { title: "Use the data", objective: "Use it" }] } }], children: { attempts: [{ report: { kind: "blocked", summary: "stuck", reason: "no data" } }] } };
const pane = (view: string) => `?pane=${encodeURIComponent(JSON.stringify({ kind: "home", view }))}`;

test("A page pinned from its rail entry by keyboard: it joins Pinned at the top and stays in its group; it opens its page; unpinned the same way; kept in your layout across a fresh window (real)", async ({ page, browser, request }) => {
  await open(page, "/activity");
  // The pin button shows while its entry has the focus, and is the next stop (WebKit reaches buttons with Alt+Tab).
  await rail(page).getByRole("group", { name: "Research" }).getByRole("button", { name: "Experiments", exact: true }).focus();
  await page.keyboard.press("Alt+Tab");
  await expect(page.locator(":focus")).toHaveAttribute("aria-label", "Pin Experiments");
  await expect(page.locator(":focus")).toHaveAttribute("aria-pressed", "false");
  await page.keyboard.press("Enter");
  await expect.poll(() => groupNames(page)).toEqual(["Pinned", ...DEFAULT_GROUPS]);
  const pinned = rail(page).getByRole("group", { name: "Pinned" });
  await expect(pinned.getByRole("button", { name: "Experiments", exact: true })).toBeVisible();
  await expect(rail(page).getByRole("group", { name: "Research" }).getByRole("button", { name: "Experiments", exact: true })).toBeVisible();
  await pinned.getByRole("button", { name: "Experiments", exact: true }).click();
  await expect(page).toHaveURL(/\/experiments$/);
  // Kept: MROS has it, and a fresh window, its browser storage empty, shows it pinned.
  await expect.poll(async () => (await api(request, "GET", "/api/ui-state")).railPinned).toEqual([{ kind: "page", id: "experiments" }]);
  const { context, page: other } = await fresh(browser);
  await other.goto(`${origin()}/activity`);
  await expect.poll(() => groupNames(other)).toEqual(["Pinned", ...DEFAULT_GROUPS]);
  await context.close();
  // Unpinned from its copy in Pinned, by keyboard.
  await pinned.getByRole("button", { name: "Experiments", exact: true }).focus();
  await page.keyboard.press("Alt+Tab");
  await expect(page.locator(":focus")).toHaveAttribute("aria-pressed", "true");
  await page.keyboard.press("Enter");
  await expect.poll(() => groupNames(page)).toEqual(DEFAULT_GROUPS);
});

test("A project pinned moves up into Pinned with its chats and leaves Workspace's list; Settings › Rail lists it, unpins it, and pins a page and a project from its select (real)", async ({ page, request }) => {
  const name = `U1.6 pinned ${Date.now()}`;
  const project = (await api(request, "POST", "/api/projects", { name })).project as { id: string };
  await api(request, "POST", `/api/projects/${project.id}/chats`, {});
  await open(page, "/activity");
  const workspace = rail(page).getByRole("group", { name: "Workspace" });
  // Its pin button shows while the project has the focus, after its "+".
  await workspace.getByRole("button", { name, exact: true }).focus();
  await page.keyboard.press("Alt+Tab");
  await expect(page.locator(":focus")).toHaveAttribute("aria-label", `New Chat · ${name}`);
  await page.keyboard.press("Alt+Tab");
  await expect(page.locator(":focus")).toHaveAttribute("aria-label", `Pin ${name}`);
  await page.keyboard.press("Enter");
  const pinned = rail(page).getByRole("group", { name: "Pinned" });
  await expect(pinned.getByRole("button", { name, exact: true })).toBeVisible();
  await expect(pinned.getByRole("button", { name: /^New chat · / })).toBeVisible();
  await expect(workspace.getByRole("button", { name, exact: true })).toHaveCount(0);
  // Settings › Rail: listed, and unpinned there.
  await open(page, "/settings");
  const list = page.getByRole("list", { name: "Pinned to the top" });
  await expect(list).toContainText(name);
  await page.getByRole("button", { name: `Unpin ${name}` }).click();
  await expect(page.getByText("Nothing pinned.", { exact: true })).toBeVisible();
  await expect(rail(page).getByRole("group", { name: "Workspace" }).getByRole("button", { name, exact: true })).toBeVisible();
  // Pinned from its select: a page, then the project.
  const select = page.getByRole("combobox", { name: "Pin a page or a project" });
  await select.selectOption({ label: "Tasks (page)" });
  await page.getByRole("button", { name: "Pin", exact: true }).click();
  await select.selectOption({ label: `${name} (project)` });
  await page.getByRole("button", { name: "Pin", exact: true }).click();
  await expect(list).toContainText("Tasks");
  await expect(list).toContainText(name);
  await expect(rail(page).getByRole("group", { name: "Pinned" }).getByRole("button", { name: "Tasks", exact: true })).toBeVisible();
  await expect(rail(page).getByRole("group", { name: "Pinned" }).getByRole("button", { name, exact: true })).toBeVisible();
});

test("The groups' order, set in Settings: the rail follows, ⌘1–5 focus the groups in the order shown, Workspace keeps the remaining height wherever it sits, and the first group after it sits behind a rule at the bottom (real)", async ({ page, browser }) => {
  await open(page, "/settings");
  for (let i = 0; i < 3; i++) await page.getByRole("button", { name: "Move Workspace up" }).click();
  await page.getByRole("button", { name: "Move System up" }).click();
  const order = ["Workspace", "Research", "Agents", "System", "Record"];
  await expect.poll(() => groupNames(page)).toEqual(order);
  await expect(page.getByRole("list", { name: "The rail's groups, in order" }).getByRole("listitem")).toHaveText(order.map((g, i) => new RegExp(`⌘${i + 1}\\s*${g}`)));
  // ⌘1–5, in a fresh window tall enough that nothing scrolls.
  const { context, page: tall } = await fresh(browser, 1200);
  await tall.goto(`${origin()}/activity`);
  await expect.poll(() => groupNames(tall)).toEqual(order);
  await tall.locator("body").click({ position: { x: 700, y: 400 } });
  for (const [combo, want] of [["Meta+1", "New Chat"], ["Meta+2", "Research Memory"], ["Meta+3", "Agent Control Center"], ["Meta+4", "Compute"], ["Meta+5", "Activity"]] as const) {
    await tall.keyboard.press(combo);
    await expect.poll(() => tall.evaluate(() => document.activeElement?.getAttribute("aria-label") ?? document.activeElement?.textContent?.replace("⌘N", "").trim()), { message: combo }).toBe(want);
  }
  // Workspace keeps the remaining height: it reaches the first group after it, which carries the rule,
  // and the last group ends where the rail does.
  const boxes = await rail(tall).getByRole("group").evaluateAll((els) => els.map((g) => {
    const r = g.getBoundingClientRect();
    return { top: Math.round(r.top), bottom: Math.round(r.bottom), height: Math.round(r.height), rule: getComputedStyle(g).borderTopWidth };
  }));
  const nav = (await rail(tall).boundingBox())!;
  expect(boxes[0].bottom).toBe(boxes[1].top);
  expect(boxes[1].rule).toBe("1px");
  expect(boxes.slice(2).map((b) => b.rule)).toEqual(["0px", "0px", "0px"]);
  expect(Math.abs(boxes[4].bottom - Math.round(nav.y + nav.height))).toBeLessThanOrEqual(1);
  expect(boxes[0].height).toBeGreaterThan(208);
  await context.close();
});

test("Layout values that no longer hold are skipped: an unknown page, a project that doesn't exist, unknown and repeated group ids (real; the layout set through its API)", async ({ page, request }) => {
  await api(request, "PUT", "/api/ui-state", { railPinned: [{ kind: "page", id: "nope" }, { kind: "project", id: "pr_not_a_project" }, { kind: "chat", id: "x" }], railOrder: ["system", "nope", "system", 7], inspectorPosition: "sideways", inspectorHeight: "tall" });
  await open(page, "/activity");
  await expect.poll(() => groupNames(page)).toEqual(["System", "Research", "Agents", "Record", "Workspace"]);
  await expect(rail(page).getByRole("group", { name: "Pinned" })).toHaveCount(0);
  await open(page, "/settings");
  await expect(page.getByRole("radiogroup", { name: "Inspector" }).getByRole("radio", { name: "Right" })).toHaveAttribute("aria-checked", "true");
  await expect(page.getByText("Nothing pinned.", { exact: true })).toBeVisible();
});

/** How much of a list shows above a bottom inspector, and its row's height. */
async function above(page: Page, label: string) {
  return page.evaluate((l) => {
    const list = document.querySelector(`[role="list"][aria-label="${l}"]`)!.getBoundingClientRect();
    const insp = document.querySelector("[data-inspector-column]")!.getBoundingClientRect();
    const row = document.querySelector(`[role="list"][aria-label="${l}"] [role="listitem"]`)!.getBoundingClientRect().height;
    return { shown: Math.round(Math.min(list.bottom, insp.top) - list.top), row: Math.round(row), inspTop: Math.round(insp.top), listTop: Math.round(list.top), width: Math.round(insp.width) };
  }, label);
}

test("The inspector at the bottom, in Tasks, Activity and Research Memory: under the list, full width, resized by its top edge and kept; at its tallest the list keeps three rows, at 100% and at 130% comfortable; in a window too short for both, on the right; the dock stays below both (real)", async ({ page, request, browser }) => {
  await scripted(request, "U1.6 inspector", blocks, ["done", "blocked"]);
  await api(request, "POST", "/api/test/synthetic/memory");
  await open(page, "/settings");
  await page.getByRole("radiogroup", { name: "Inspector" }).getByRole("radio", { name: "Bottom" }).click();
  await expect.poll(async () => (await api(request, "GET", "/api/ui-state")).inspectorPosition).toBe("bottom");
  const views = [["/tasks", "Tasks"], ["/activity", "Activity, newest first"], ["/memory", "Research records"]] as const;
  const check = async (p: Page, path: string, label: string, where: string) => {
    await p.goto(`${origin()}${path}`);
    await p.getByRole("list", { name: label }).getByRole("listitem").first().locator("button").first().click();
    const column = p.locator("[data-inspector-column]");
    await expect(column, where).toHaveAttribute("data-position", "bottom");
    const start = await above(p, label);
    expect(start.inspTop, where).toBeGreaterThan(start.listTop);
    // A rule above it, none beside it.
    expect(await column.locator("[data-inspector]").evaluate((el) => [getComputedStyle(el).borderLeftWidth, getComputedStyle(el).borderTopWidth]), where).toEqual(["0px", "1px"]);
    // Its tallest (End on its top edge): the list keeps three rows above it, and that height is kept.
    await p.getByRole("separator", { name: "Resize the inspector" }).focus();
    await p.keyboard.press("End");
    await p.waitForTimeout(300);
    const tallest = await above(p, label);
    expect(tallest.shown, where).toBeGreaterThanOrEqual(3 * tallest.row - 1);
    const h = Math.round((await column.boundingBox())!.height);
    await expect.poll(async () => (await api(request, "GET", "/api/ui-state")).inspectorHeight, { message: where }).toBe(h);
  };
  // In a window tall enough for both, whatever sits above Activity's list (its "since you were away" box
  // comes and goes with the events other tests leave). U2.5: Activity's timeline takes about 130 px above its list,
  // so its window for both is 1200 px; in 1000 px, with the away box, the list can't keep the 400 px both need,
  // and the inspector opens on the right, as the rule says (docs/U2-5-CONTROL-CENTER-AND-ACTIVITY.md §5).
  const { context: roomy, page: r } = await fresh(browser, 1000);
  for (const [path, label] of views.filter(([p]) => p !== "/activity")) await check(r, path, label, `${path} at 100% in a 1000 px window`);
  await roomy.close();
  const { context: roomier, page: r2 } = await fresh(browser, 1200);
  await check(r2, "/activity", "Activity, newest first", "/activity at 100% in a 1200 px window");
  await roomier.close();
  // 130%, comfortable: at the bottom in a window tall enough for both (U2.5: Activity's, with its timeline and
  // an away box that lists each restart, 1500 px).
  await api(request, "PUT", "/api/settings", { density: "comfortable", textScale: 130, reduceMotion: false });
  const { context, page: tall } = await fresh(browser, 1300);
  for (const [path, label] of views.filter(([p]) => p !== "/activity")) await check(tall, path, label, `${path} at 130% in a 1300 px window`);
  await context.close();
  const { context: taller, page: tall2 } = await fresh(browser, 1500);
  await check(tall2, "/activity", "Activity, newest first", "/activity at 130% in a 1500 px window");
  await taller.close();
  // In an 800 px window, Activity's filters leave no room for both: on the right, the list keeping its height.
  await open(page, "/activity");
  await page.getByRole("list", { name: "Activity, newest first" }).getByRole("listitem").first().locator("button").first().click();
  await expect(page.locator("[data-inspector-column]")).toBeVisible();
  await expect(page.locator("[data-inspector-column]")).not.toHaveAttribute("data-position", "bottom");
  // Full width, under the list; the dock below both (a window tall enough for all three).
  await api(request, "PUT", "/api/settings", { density: "compact", textScale: 100, reduceMotion: false });
  const project = (await api(request, "POST", "/api/projects", { name: `U1.6 dock ${Date.now()}` })).project as { id: string };
  const chat = (await api(request, "POST", `/api/projects/${project.id}/chats`, {})).chat as { id: string };
  const { context: docked, page: d } = await fresh(browser, 1300);
  await d.goto(`${origin()}/projects/${encodeURIComponent(project.id)}/chats/${encodeURIComponent(chat.id)}${pane("terminal")}`);
  await expect(d.locator("[data-terminal]")).toBeVisible();
  await rail(d).getByRole("button", { name: "Tasks", exact: true }).click();
  await d.getByRole("list", { name: "Tasks" }).getByRole("listitem").first().locator("button").first().click();
  await expect(d.locator("[data-inspector-column]")).toHaveAttribute("data-position", "bottom");
  const main = (await d.getByRole("main").boundingBox())!;
  const insp = (await d.locator("[data-inspector-column]").boundingBox())!;
  const dock = (await d.locator("[data-dock]").boundingBox())!;
  expect(Math.round(insp.width)).toBeGreaterThanOrEqual(Math.round(main.width) - 2);
  expect(Math.round(dock.y)).toBeGreaterThanOrEqual(Math.round(insp.y + insp.height) - 1);
  const close = d.locator("[data-dock] [data-close-tab]");
  while (await close.count()) await close.first().click();
  await docked.close();
});

test("An inspector opened before your layout is read waits for it, and opens at the bottom you chose (real; your layout's read held back 1.5 s in flight)", async ({ page, request, browser }) => {
  await scripted(request, "U1.6 gate", blocks, ["done", "blocked"]);
  await api(request, "PUT", "/api/ui-state", { inspectorPosition: "bottom", inspectorHeight: null });
  // 800 px tall: at full width Tasks has room for both, but beside an inspector on the right its filters
  // wrap more and it looks as if it hadn't, so an inspector placed too early would stay on the right.
  const { context, page: p } = await fresh(browser, 800);
  await p.route((u) => u.pathname === "/api/ui-state", async (r) => {
    if (r.request().method() !== "GET") return r.fallback();
    const answer = await r.fetch();
    await new Promise((done) => setTimeout(done, 1500));
    await r.fulfill({ response: answer });
  });
  await p.goto(`${origin()}/tasks`);
  await p.getByRole("list", { name: "Tasks" }).getByRole("listitem").first().locator("button").first().click();
  await expect(p.locator("[data-inspector-column]")).toHaveAttribute("data-position", "bottom", { timeout: 10_000 });
  await context.close();
});

test("If your layout can't be read, an inspector still opens, on the right, as before U1.6 (real; your layout's read answered 500)", async ({ request, browser }) => {
  await scripted(request, "U1.6 no layout", blocks, ["done", "blocked"]);
  await api(request, "PUT", "/api/ui-state", { inspectorPosition: "bottom", inspectorHeight: null });
  const { context, page: p } = await fresh(browser, 1000);
  await p.route((u) => u.pathname === "/api/ui-state", (r) => (r.request().method() === "GET" ? r.fulfill({ status: 500, contentType: "application/json", body: JSON.stringify({ error: "unavailable" }) }) : r.fallback()));
  await p.goto(`${origin()}/tasks`);
  await p.getByRole("list", { name: "Tasks" }).getByRole("listitem").first().locator("button").first().click();
  await expect(p.getByRole("complementary", { name: "Ticket inspector" })).toBeVisible({ timeout: 10_000 });
  await expect(p.locator("[data-inspector-column]")).not.toHaveAttribute("data-position", "bottom");
  await context.close();
});

test("Batch 2's surfaces at 100% and at 130%, pinned and reordered, the inspector at the bottom: axe in both themes, and nothing scrolls sideways or is squeezed to a letter (real)", async ({ page, request }) => {
  await scripted(request, "U1.6 batch 2 axe", blocks, ["done", "blocked"]);
  const project = (await api(request, "POST", "/api/projects", { name: "A pinned project, axe" })).project as { id: string };
  await api(request, "POST", `/api/projects/${project.id}/chats`, {});
  await api(request, "PUT", "/api/ui-state", { railPinned: [{ kind: "page", id: "memory" }, { kind: "project", id: project.id }], railOrder: ["system", "workspace", "research", "agents", "record"], inspectorPosition: "bottom" });
  const { default: AxeBuilder } = await import("@axe-core/playwright");
  for (const textScale of [100, 130]) {
    await api(request, "PUT", "/api/settings", { density: textScale === 130 ? "comfortable" : "compact", textScale, reduceMotion: false });
    for (const theme of ["light", "dark"] as const) {
      await api(request, "PUT", "/api/settings", { theme });
      for (const p of ["/settings", "/tasks"]) {
        await open(page, p);
        if (p === "/tasks") await page.getByRole("list", { name: "Tasks" }).getByRole("listitem").first().locator("button").first().click();
        await page.waitForTimeout(500);
        await expect(page.locator("html")).toHaveAttribute("data-theme", theme);
        const r = await new AxeBuilder({ page }).analyze();
        expect(r.violations.filter((v) => v.impact === "serious" || v.impact === "critical").map((v) => `${v.id}: ${v.nodes.map((n) => n.target.join(" ")).join("; ")}`), `${p} ${theme} ${textScale}%`).toEqual([]);
        const broken = await page.evaluate(() => [...document.querySelectorAll<HTMLElement>("body *")].flatMap((el) => {
          if (el.closest("[data-terminal], .react-flow")) return [];
          const cs = getComputedStyle(el);
          const r = el.getBoundingClientRect();
          if (r.width <= 1 || r.height <= 1) return [];
          const out: string[] = [];
          if (el.tagName !== "PRE" && el.getAttribute("role") !== "tablist" && !el.matches('[role="grid"], :has(> [role="grid"])') && /(auto|scroll)/.test(cs.overflowX) && el.scrollWidth > el.clientWidth + 1) out.push(`sideways: ${el.tagName} ${el.className}`);
          if (cs.textOverflow === "ellipsis" && el.scrollWidth > el.clientWidth + 1 && el.clientWidth < 3 * parseFloat(cs.fontSize)) out.push(`squeezed: ${el.tagName} "${el.textContent?.slice(0, 30)}"`);
          return out;
        }));
        expect(broken, `${p} ${theme} ${textScale}%`).toEqual([]);
      }
    }
  }
  await api(request, "PUT", "/api/settings", { theme: "system" });
});

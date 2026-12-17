// U1.5 (docs/U1-5-IDENTITY.md): A.S.I.S.T.'s identity and its drawings, in WebKit on the throwaway MROS.
// Where an empty state needs a view the throwaway MROS has filled, its read is answered with an empty list
// in flight: A MOCK, said in the test's name.
import { test, expect, type Page, type APIRequestContext } from "@playwright/test";
import { api, forgetViews, origin, setUp, state } from "./helpers";

// U1.6: the filters a test applies are kept in your layout; put back to none, so the next test isn't filtered.
test.afterEach(async ({ request }) => forgetViews(request));

test.afterEach(async ({ page }) => {
  await page.unrouteAll({ behavior: "ignoreErrors" });
});

async function open(page: Page, path: string) {
  await page.goto(state().url);
  await page.goto(`${origin()}${path}`);
}
const pane = (view: string) => `?pane=${encodeURIComponent(JSON.stringify({ kind: "home", view }))}`;
async function projectWithChat(request: APIRequestContext, profileId?: string) {
  const project = (await api(request, "POST", "/api/projects", { name: `U1.5 ${Date.now()}` })).project as { id: string };
  const chat = (await api(request, "POST", `/api/projects/${project.id}/chats`, profileId ? { harness: "opencode", profileId } : {})).chat as { id: string };
  return { project, path: `/projects/${encodeURIComponent(project.id)}/chats/${encodeURIComponent(chat.id)}` };
}
const LONG_FORM = "Autonomous Synthesis and Iterative Self-Training Lab";
const CLARIFYING = "In A.S.I.S.T., self-training means the lab revises its agents' working methods: their prompts, guardrails, skills and tool guidance. It never trains a model's weights.";

test("The name: the window's title, the rail's wordmark in the serif's small caps, and its footer's name and version, which open About and keep all of it in view as Settings' sections arrive (real; the thresholds' read held back 1.5 s in flight)", async ({ page }) => {
  // A section whose data arrives after the jump grows the page above About, inside the part on screen,
  // where WebKit doesn't hold its place: the thresholds' read, which only Settings makes, is held back in
  // flight (the real answer, only later).
  await page.route((u) => u.pathname === "/api/stagnation/settings", async (r) => {
    await new Promise((done) => setTimeout(done, 1500));
    await r.fallback();
  });
  await open(page, "/activity");
  await expect(page).toHaveTitle("A.S.I.S.T.");
  const mark = page.locator("[data-wordmark]").first();
  await expect(mark).toHaveText("A.S.I.S.T.");
  await expect(mark).toHaveCSS("font-variant-caps", "all-small-caps");
  expect(await mark.evaluate((el) => getComputedStyle(el).fontFamily)).toMatch(/Source Serif/);
  await expect(page.getByText("Metoyer Research OS")).toHaveCount(0);
  const footer = page.locator("[data-about-link]");
  await expect(footer).toHaveText(/^A\.S\.I\.S\.T\. \d+\.\d+\.\d+$/);
  await footer.click();
  await expect(page).toHaveURL(/\/settings$/);
  await expect(page.getByLabel("Completed tickets each side")).toBeVisible();
  const about = page.locator("#about");
  await expect(about).toBeInViewport();
  // All of it, down to its last line, not only its heading.
  await expect(page.getByText(/^MROS is the internal name of A\.S\.I\.S\.T\.'s engine/)).toBeInViewport({ ratio: 1 });
  // Brought there by a scroll: unscrolled, About sits far below the fold once the page has loaded.
  await expect.poll(() => about.evaluate((el) => {
    let s = el.parentElement;
    while (s && !/(auto|scroll)/.test(getComputedStyle(s).overflowY)) s = s.parentElement;
    return s?.scrollTop ?? 0;
  })).toBeGreaterThan(0);
});

test("About, Settings' last section: the long form with its clarifying line, the version, and what MROS names (real)", async ({ page }) => {
  await open(page, "/settings");
  const about = page.locator("[data-about]");
  await expect(about.locator("[data-wordmark]")).toHaveText("A.S.I.S.T.");
  await expect(about).toContainText(LONG_FORM);
  await expect(about.locator("[data-clarifying-line]")).toHaveText(CLARIFYING);
  await expect(page.getByText("Its engine", { exact: true })).toBeVisible();
  await expect(page.getByText(/^MROS is the internal name of A\.S\.I\.S\.T\.'s engine/)).toBeVisible();
  // The last section on the page.
  const last = await page.locator("main h2").last().textContent();
  expect(last).toBe("About");
});

test("The identity glyph: an experiment's header, its run log's header and its dock tab, the same in each, labelled, static, and outside the heading (the sweep fixture, real)", async ({ page, request }) => {
  const sweep = await api(request, "POST", "/api/test/synthetic/sweep");
  await open(page, `/experiments?open=${sweep.experiment}`);
  // Its name stays its title: the glyph sits beside the heading, not in it.
  const header = page.getByRole("main").getByRole("heading", { level: 2, name: "Memory size and steps to goal", exact: true });
  await expect(header).toBeVisible();
  const glyph = header.locator("xpath=..").getByRole("img", { name: "identity glyph" });
  await expect(glyph).toHaveCount(1);
  expect(await glyph.locator("rect").count()).toBeGreaterThan(0);
  expect(await glyph.locator("animate, animateTransform, animateMotion").count()).toBe(0);
  const seed = await glyph.getAttribute("data-glyph");
  // Its run log, in the dock: the fixture's project gets a chat, whose Experiments pane opens the log.
  const project = ((await api(request, "GET", "/api/experiments")).experiments as { id: string; project: { id: string } }[]).find((e) => e.id === sweep.experiment)!.project.id;
  const chat = (await api(request, "POST", `/api/projects/${project}/chats`, {})).chat as { id: string };
  await open(page, `/projects/${encodeURIComponent(project)}/chats/${encodeURIComponent(chat.id)}${pane("experiments")}`);
  await page.getByRole("complementary", { name: "Side panel" }).getByRole("button", { name: "Memory size and steps to goal", exact: true }).click();
  const dock = page.locator("[data-dock]");
  await expect(dock.getByRole("tab", { name: /Log · Memory size and steps to goal/ }).getByRole("img", { name: "identity glyph" })).toHaveAttribute("data-glyph", seed!);
  await expect(dock.getByRole("tabpanel").getByRole("img", { name: "identity glyph" }).first()).toHaveAttribute("data-glyph", seed!);
});

test("Agents' monograms: the profile cards, a profile's panel and a profile chat's chip, each hidden from screen readers (real)", async ({ page, request }) => {
  await setUp(request, "novelty-analyst");
  await open(page, "/agents");
  const card = page.getByRole("button", { name: /^Novelty Analyst/ }).first();
  const mono = card.locator('[data-monogram="NA"]');
  await expect(mono).toHaveAttribute("aria-hidden", "true");
  await expect(mono).toHaveCSS("font-family", /JetBrains Mono/);
  await open(page, "/agents?profile=novelty-analyst");
  await expect(page.locator('[data-profile-panel="novelty-analyst"] [data-monogram="NA"]').first()).toBeVisible();
  const { path } = await projectWithChat(request, "novelty-analyst");
  await open(page, path);
  await expect(page.locator('header [data-monogram="NA"]')).toHaveAttribute("aria-hidden", "true");
});

test("Empty states drawn: a new chat, an empty project's Files, the Research pane and Skills, each drawing above its sentence and hidden from screen readers (real; the Research pane's list answered empty, a mock)", async ({ page, request }) => {
  const { path } = await projectWithChat(request);
  await open(page, path);
  const chat = page.locator('[data-drawing="chat"]');
  await expect(chat).toHaveAttribute("aria-hidden", "true");
  await expect(page.getByText("Ask a research question to start.")).toBeVisible();
  await open(page, path + pane("files"));
  await expect(page.locator('[data-drawing="files"]')).toBeVisible();
  await expect(page.getByText("This project is empty.")).toBeVisible();
  // The research list fails whole once any root's mandate can't be read, as the sweep fixture's can't (a
  // server matter, outside U1): answered empty here, so the pane shows its own empty state.
  await page.route((u) => u.pathname === "/api/research", (r) => r.fulfill({ json: { objectives: [] } }));
  await open(page, path + pane("research"));
  await expect(page.locator('[data-drawing="research"]')).toBeVisible();
  await page.unrouteAll({ behavior: "ignoreErrors" });
  await open(page, "/customize");
  await expect(page.locator('[data-drawing="skills"]')).toBeVisible();
  await expect(page.locator('[data-state-kind="empty"]').getByRole("button")).toBeVisible();
});

test("Empty states drawn: Research Memory, the Experiment Explorer, the Task Explorer, Activity and Run history, each when nothing exists yet; a filter that matches nothing gets no drawing (against reads answered empty, a mock)", async ({ page }) => {
  const empty = (path: string, json: unknown, query?: (u: URL) => boolean) =>
    page.route((u) => u.pathname === path && (!query || query(u)), (r) => (r.request().method() === "GET" ? r.fulfill({ json }) : r.fallback()));
  await empty("/api/research-memory", { records: [], next: null, count: 0, counts: {} });
  await empty("/api/experiments", { experiments: [], count: 0, next: null });
  await empty("/api/tickets", { tickets: [], next: null, count: 0 }, (u) => u.searchParams.get("all") === "1");
  await empty("/api/event-log", { events: [] });
  for (const [path, name] of [["/memory", "memory"], ["/experiments", "experiments"], ["/tasks", "tasks"], ["/activity", "activity"]] as const) {
    await open(page, path);
    await expect(page.locator(`[data-drawing="${name}"]`), path).toBeVisible();
    await expect(page.locator(`[data-drawing="${name}"]`)).toHaveAttribute("aria-hidden", "true");
  }
  // A filter that matches nothing is no empty view: its state has no drawing.
  await open(page, "/tasks?status=blocked");
  await expect(page.getByText("No tasks match these filters.")).toBeVisible();
  await expect(page.locator("[data-drawing]")).toHaveCount(0);
  await page.unrouteAll({ behavior: "ignoreErrors" });
  await empty("/api/projects", { projects: [] });
  await open(page, "/instances");
  await expect(page.locator('[data-drawing="runs"]')).toBeVisible();
  await expect(page.getByText("No runs yet.")).toBeVisible();
});

test("The drawn empty states: axe in both themes (the Research pane's list and five views' reads answered empty, a mock)", async ({ page, request }) => {
  const { path } = await projectWithChat(request);
  const empty = (path: string, json: unknown, query?: (u: URL) => boolean) =>
    page.route((u) => u.pathname === path && (!query || query(u)), (r) => (r.request().method() === "GET" ? r.fulfill({ json }) : r.fallback()));
  const views = async () => {
    await empty("/api/research-memory", { records: [], next: null, count: 0, counts: {} });
    await empty("/api/experiments", { experiments: [], count: 0, next: null });
    await empty("/api/tickets", { tickets: [], next: null, count: 0 }, (u) => u.searchParams.get("all") === "1");
    await empty("/api/event-log", { events: [] });
    await empty("/api/research", { objectives: [] });
  };
  const { default: AxeBuilder } = await import("@axe-core/playwright");
  for (const theme of ["light", "dark"] as const) {
    await api(request, "PUT", "/api/settings", { theme });
    await views();
    for (const [p, name] of [["/memory", "memory"], ["/experiments", "experiments"], ["/tasks", "tasks"], ["/activity", "activity"], [path + pane("research"), "research"]] as const) {
      await open(page, p);
      await expect(page.locator(`[data-drawing="${name}"]`), `${p} ${theme}`).toBeVisible();
      await expect(page.locator("html")).toHaveAttribute("data-theme", theme);
      const r = await new AxeBuilder({ page }).analyze();
      expect(r.violations.filter((v) => v.impact === "serious" || v.impact === "critical").map((v) => `${v.id}: ${v.nodes.map((n) => n.target.join(" ")).join("; ")}`), `${p} ${theme}`).toEqual([]);
    }
    await page.unrouteAll({ behavior: "ignoreErrors" });
    // Run history, its projects answered empty.
    await empty("/api/projects", { projects: [] });
    await open(page, "/instances");
    await expect(page.locator('[data-drawing="runs"]')).toBeVisible();
    await expect(page.locator("html")).toHaveAttribute("data-theme", theme);
    const r = await new AxeBuilder({ page }).analyze();
    expect(r.violations.filter((v) => v.impact === "serious" || v.impact === "critical").map((v) => v.id), `/instances ${theme}`).toEqual([]);
    await page.unrouteAll({ behavior: "ignoreErrors" });
  }
  await api(request, "PUT", "/api/settings", { theme: "system" });
});

test("U1.5's surfaces: axe in both themes, and nothing scrolls sideways (real)", async ({ page, request }) => {
  await setUp(request, "novelty-analyst");
  const sweep = await api(request, "POST", "/api/test/synthetic/sweep");
  const { path } = await projectWithChat(request);
  for (const theme of ["light", "dark"] as const) {
    await api(request, "PUT", "/api/settings", { theme });
    for (const p of ["/settings", `/experiments?open=${sweep.experiment}`, "/agents?profile=novelty-analyst", path, path + pane("files"), "/customize"]) {
      await open(page, p);
      await page.waitForTimeout(600);
      const sideways = await page.evaluate(() => [...document.querySelectorAll<HTMLElement>("main, main *, aside, aside *")]
        .filter((el) => el.tagName !== "PRE" && el.getAttribute("role") !== "tablist" && /(auto|scroll)/.test(getComputedStyle(el).overflowX) && el.scrollWidth > el.clientWidth + 1)
        .map((el) => `${el.tagName}.${String(el.className).slice(0, 50)} ${el.scrollWidth}/${el.clientWidth}`));
      expect(sideways, `${p} ${theme}`).toEqual([]);
      const { default: AxeBuilder } = await import("@axe-core/playwright");
      const r = await new AxeBuilder({ page }).analyze();
      expect(r.violations.filter((v) => v.impact === "serious" || v.impact === "critical").map((v) => `${v.id}: ${v.nodes.map((n) => n.target.join(" ")).join("; ")}`), `${p} ${theme}`).toEqual([]);
    }
  }
  await api(request, "PUT", "/api/settings", { theme: "system" });
});

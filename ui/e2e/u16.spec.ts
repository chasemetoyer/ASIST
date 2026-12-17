// U1.6, batch 1 (docs/U1-6-CUSTOMIZATION.md §4, §5): Settings reorganized; density, text size and reduced
// motion applied everywhere and kept in your settings; the footer's jump to About made robust. In WebKit on
// the throwaway MROS. Where a test holds a read back in flight, the answer is the real one, only later,
// and the test's name says so. Every test puts your settings back to the defaults, since the suite shares
// one MROS.
import { test, expect, type Page, type APIRequestContext, type Browser } from "@playwright/test";
import { openRecentCalls, api, origin, scripted, state } from "./helpers";

const DEFAULTS = { density: "compact", textScale: 100, reduceMotion: false };
test.afterEach(async ({ page, request }) => {
  await page.unrouteAll({ behavior: "ignoreErrors" });
  await page.emulateMedia({ reducedMotion: null });
  await api(request, "PUT", "/api/settings", DEFAULTS);
});

async function open(page: Page, path: string) {
  await page.goto(state().url);
  await page.goto(`${origin()}${path}`);
}
const pane = (view: string) => `?pane=${encodeURIComponent(JSON.stringify({ kind: "home", view }))}`;
async function chatIn(request: APIRequestContext, harness?: string) {
  const project = (await api(request, "POST", "/api/projects", { name: `U1.6 ${Date.now()}` })).project as { id: string };
  const chat = (await api(request, "POST", `/api/projects/${project.id}/chats`, harness ? { harness } : {})).chat as { id: string };
  return `/projects/${encodeURIComponent(project.id)}/chats/${encodeURIComponent(chat.id)}`;
}
/** The page's preferences as <html> carries them. */
const html = (page: Page) => page.evaluate(() => ({ ...document.documentElement.dataset }));
/** A fresh window: browser storage empty, so only your settings can say what to show. */
async function fresh(browser: Browser) {
  const context = await browser.newContext({ viewport: { width: 1280, height: 800 } });
  return { context, page: await context.newPage() };
}
const blocks = { attempts: [{ report: { kind: "ready", summary: "planned", followUps: [{ title: "Gather the data", objective: "Find the data" }] } }], children: { attempts: [{ report: { kind: "blocked", summary: "stuck", reason: "no data" } }] } };

test("Settings: Appearance, Agents, Research, Storage and About, in that order; the harnesses and the thresholds under Agents; the claim judge under Research; axe in both themes (real)", async ({ page, request }) => {
  for (const theme of ["light", "dark"] as const) {
    await api(request, "PUT", "/api/settings", { theme });
    await open(page, "/settings");
    await expect(page.locator("[data-judge]")).toBeVisible();
    const order = await page.evaluate(() => [...document.querySelectorAll("main h2, main h3, main [data-judge], main [data-about]")].map((el) => (el.matches("[data-judge]") ? "judge card" : el.matches("[data-about]") ? "about card" : `${el.tagName.toLowerCase()} ${el.textContent}`)));
    expect(order).toEqual(["h2 Appearance", "h3 Rail", "h2 Agents", "h3 Harnesses", "h3 Recurring difficulties", "h2 Research", "judge card", "h2 Storage", "h2 About", "about card"]);
    for (const name of ["Theme", "Density", "Text size"]) await expect(page.getByRole("radiogroup", { name })).toBeVisible();
    await expect(page.getByRole("switch", { name: "Reduce motion" })).toHaveAttribute("aria-checked", "false");
    const { default: AxeBuilder } = await import("@axe-core/playwright");
    const r = await new AxeBuilder({ page }).analyze();
    expect(r.violations.filter((v) => v.impact === "serious" || v.impact === "critical").map((v) => `${v.id}: ${v.nodes.map((n) => n.target.join(" ")).join("; ")}`), theme).toEqual([]);
  }
  await api(request, "PUT", "/api/settings", { theme: "system" });
});

test("Density and text size: set in Settings, applied to every fixed-height row and the page's text, followed by another open window, named on Activity by their keys, kept in your settings across a fresh window, and never flashing back on the way (real; each save held 1.5 s and each read answered 0.5 s late, in flight)", async ({ page, request, browser }) => {
  await api(request, "POST", "/api/test/synthetic/memory");
  await api(request, "POST", "/api/test/synthetic/spend");
  await scripted(request, "U1.6 rows", blocks, ["done", "blocked"]);
  await open(page, "/settings");
  // Every value <html> takes while the choices are made: a change applies at once and is saved, and a
  // read that follows never brings the old value back (U1.1's lesson). Each save reaches MROS 1.5 s late,
  // and each read of your settings is answered 0.5 s late (the real answer, as it was when asked). The
  // second change is made once the first change's read is under way, so that read lands after the
  // second change, and before MROS has it.
  await page.evaluate(() => {
    const seen: string[] = [];
    (window as unknown as { seen: string[] }).seen = seen;
    new MutationObserver(() => seen.push(`${document.documentElement.dataset.density}/${document.documentElement.dataset.textScale}`)).observe(document.documentElement, { attributes: true, attributeFilter: ["data-density", "data-text-scale"] });
  });
  // Another window, open on Tasks: it hears the change from MROS's stream and follows it.
  const { context: elsewhere, page: watcher } = await fresh(browser);
  await watcher.goto(state().url);
  await watcher.goto(`${origin()}/tasks`);
  await expect.poll(() => html(watcher)).toMatchObject({ density: "compact", textScale: "100" });
  let reads = 0;
  await page.route((u) => u.pathname === "/api/settings", async (r) => {
    if (r.request().method() === "GET") {
      const answer = await r.fetch();
      reads++;
      await new Promise((done) => setTimeout(done, 500));
      return r.fulfill({ response: answer });
    }
    await new Promise((done) => setTimeout(done, 1500));
    await r.fallback();
  });
  await page.getByRole("radio", { name: "Comfortable" }).click();
  await expect(page.getByRole("radio", { name: "Comfortable" })).toHaveAttribute("aria-checked", "true");
  await expect.poll(() => reads, { timeout: 10_000 }).toBeGreaterThan(0);
  await page.getByRole("radio", { name: "130%" }).click();
  await expect.poll(async () => (await api(request, "GET", "/api/settings")) as Record<string, unknown>, { timeout: 10_000 }).toMatchObject({ density: "comfortable", textScale: 130 });
  await page.waitForTimeout(1500);
  await page.unrouteAll({ behavior: "ignoreErrors" });
  await expect.poll(() => html(watcher), { timeout: 10_000 }).toMatchObject({ density: "comfortable", textScale: "130" });
  await elsewhere.close();
  // On Activity, each change is "settings-changed", naming its keys, never their values.
  const payloads = ((await api(request, "GET", "/api/event-log?kinds=settings-changed&limit=50")).events as { payload: { keys?: unknown } }[]).map((e) => e.payload);
  const named = payloads.map((p) => String(p.keys ?? ""));
  expect(named).toContain("density");
  expect(named).toContain("textScale");
  expect(JSON.stringify(payloads)).not.toMatch(/comfortable|130/);
  const seen = await page.evaluate(() => (window as unknown as { seen: string[] }).seen);
  expect(seen.filter((v, i) => v !== seen[i - 1])).toEqual(["comfortable/100", "comfortable/130"]);
  // Everywhere: the text, and each fixed-height row (comfortable 44 → 56, 28 → 36; × 1.3).
  const rows = async (p: Page) => {
    const out: Record<string, string | undefined> = {};
    for (const [path, list] of [["/tasks", "Tasks"], ["/activity", "Activity, newest first"], ["/memory", "Research records"]] as const) {
      await open(p, path);
      const row = p.getByRole("list", { name: list }).getByRole("listitem").first();
      await expect(row).toBeVisible();
      out[path] = await row.evaluate((el) => (el as HTMLElement).style.height);
    }
    await open(p, "/providers");
    await openRecentCalls(p);
    const call = p.getByRole("grid", { name: "Recent calls" }).getByRole("row").nth(1);
    await expect(call).toBeVisible();
    out["/providers"] = await call.evaluate((el) => (el as HTMLElement).style.height);
    out.font = await p.evaluate(() => `${Math.round(parseFloat(getComputedStyle(document.documentElement).fontSize) * 10) / 10}px`);
    return out;
  };
  const want = { "/tasks": "73px", "/activity": "73px", "/memory": "73px", "/providers": "47px", font: "20.8px" };
  expect(await rows(page)).toEqual(want);
  // A fresh window, its browser storage empty: your settings say comfortable at 130%.
  const { context, page: other } = await fresh(browser);
  expect(await rows(other)).toEqual(want);
  expect(await html(other)).toMatchObject({ density: "comfortable", textScale: "130", reduceMotion: "off" });
  await context.close();
  // Back to the defaults: U1.5's heights exactly.
  await api(request, "PUT", "/api/settings", DEFAULTS);
  const { context: back, page: third } = await fresh(browser);
  expect(await rows(third)).toEqual({ "/tasks": "44px", "/activity": "44px", "/memory": "44px", "/providers": "28px", font: "16px" });
  await back.close();
});

test("A stale browser copy loses to your settings once they're read, and never flickers back (real)", async ({ browser, request }) => {
  await api(request, "PUT", "/api/settings", DEFAULTS);
  const context = await browser.newContext({ viewport: { width: 1280, height: 800 } });
  // Before any of the page's own scripts: a copy that disagrees, and a record of every value <html> takes.
  await context.addInitScript(() => {
    try {
      localStorage.setItem("mros:appearance", JSON.stringify({ density: "comfortable", textScale: 130, reduceMotion: true }));
    } catch {
      /* the check below would then see no copy at all */
    }
    const seen: string[] = [];
    (window as unknown as { seen: string[] }).seen = seen;
    const note = () => {
      const d = document.documentElement.dataset;
      if (d.density) seen.push(`${d.density}/${d.textScale}/${d.reduceMotion}`);
    };
    // The document, not <html>: in WebKit an init script can run before <html> exists.
    new MutationObserver(note).observe(document, { subtree: true, attributes: true, attributeFilter: ["data-density", "data-text-scale", "data-reduce-motion"] });
  });
  const page = await context.newPage();
  await page.goto(state().url);
  await page.goto(`${origin()}/settings`);
  await expect.poll(() => html(page)).toMatchObject({ density: "compact", textScale: "100", reduceMotion: "off" });
  await page.waitForTimeout(1500);
  const seen = await page.evaluate(() => (window as unknown as { seen: string[] }).seen);
  // The copy paints first; your settings then win, and nothing brings the copy's values back.
  const changes = seen.filter((v, i) => v !== seen[i - 1]);
  expect(changes[0]).toBe("comfortable/130/on");
  expect(changes.at(-1)).toBe("compact/100/off");
  expect(changes.slice(changes.indexOf("compact/100/off"))).toEqual(["compact/100/off"]);
  // And the copy is refreshed for the next first paint.
  expect(JSON.parse((await page.evaluate(() => localStorage.getItem("mros:appearance")))!)).toEqual({ density: "compact", textScale: 100, reduceMotion: false });
  await context.close();
});

/** Every element's motion on the page, and each source that moves only on demand. */
async function motion(page: Page, chat: string) {
  const still = async (where: string) => {
    const moving = await page.evaluate(() => [...document.querySelectorAll("*")].flatMap((el) =>
      ["", "::before", "::after"].flatMap((pseudo) => {
        const cs = getComputedStyle(el, pseudo || null);
        const durations = cs.transitionDuration.split(",").map((d) => parseFloat(d));
        return cs.animationName !== "none" || durations.some((d) => d > 0) ? [`${el.tagName.toLowerCase()}${pseudo} ${cs.animationName} ${cs.transitionDuration}`] : [];
      })));
    expect(moving, where).toEqual([]);
  };
  // A spinner: chat's "Working…" while MROS Echo streams its reply to a long first line.
  await open(page, chat);
  await page.getByRole("textbox", { name: "Message" }).fill(Array.from({ length: 400 }, (_, i) => `word${i}`).join(" "));
  await page.getByRole("button", { name: "Send" }).click();
  const spinner = page.getByText("Working…").locator("svg");
  await expect(spinner).toBeVisible();
  const spin = await spinner.evaluate((el) => getComputedStyle(el).animationName);
  // A tooltip's fade, which runs only under the pointer.
  const tip = page.getByRole("button", { name: "Hide sidebar" });
  await tip.hover();
  const fade = await tip.evaluate((el) => getComputedStyle(el, "::after").transitionDuration);
  await still("the chat, while a reply streams");
  await expect(page.getByRole("button", { name: "Send" })).toBeVisible({ timeout: 30_000 });
  for (const p of ["/settings", "/tasks", "/activity"]) {
    await open(page, p);
    await page.waitForTimeout(400);
    await still(p);
  }
  return { spin, fade };
}

test("Reduced motion removes every transition and animation, under the switch and under the system's own setting; a terminal already open stops blinking (MROS Echo and a real shell)", async ({ page, request }) => {
  const chat = await chatIn(request, "echo");
  // The dock's tabs are kept on the server and shared by the suite: closed first, so the terminal below is
  // the only one, and the dock never brings another tab forward.
  await open(page, chat);
  const close = page.locator("[data-dock] [data-close-tab]");
  while (await close.count()) await close.first().click();
  // First, with motion on, the check sees motion: the spinner spins and the tooltip fades.
  await page.getByRole("textbox", { name: "Message" }).fill(Array.from({ length: 400 }, (_, i) => `word${i}`).join(" "));
  await page.getByRole("button", { name: "Send" }).click();
  await expect(page.getByText("Working…").locator("svg")).toBeVisible();
  expect(await page.getByText("Working…").locator("svg").evaluate((el) => getComputedStyle(el).animationName)).not.toBe("none");
  await page.getByRole("button", { name: "Hide sidebar" }).hover();
  expect(await page.getByRole("button", { name: "Hide sidebar" }).evaluate((el) => getComputedStyle(el, "::after").transitionDuration)).toBe("0.12s");
  await expect(page.getByRole("button", { name: "Send" })).toBeVisible({ timeout: 30_000 });
  // A terminal opened while motion is on blinks.
  await open(page, chat + pane("terminal"));
  const term = page.locator("[data-terminal]");
  await expect(term).toHaveAttribute("data-cursor-blink", "true");
  // To Settings within the app, so that terminal stays open; the switch flipped, it stops blinking at once.
  await page.getByRole("button", { name: "Settings", exact: true }).click();
  await expect(page).toHaveURL(/\/settings$/);
  const sw = page.getByRole("switch", { name: "Reduce motion" });
  await sw.click();
  await expect(sw).toHaveAttribute("aria-checked", "true");
  await expect(term).toHaveAttribute("data-cursor-blink", "false");
  // Off again: it blinks again. Then the system's own setting, the switch off: it stops.
  await sw.click();
  await expect(sw).toHaveAttribute("aria-checked", "false");
  await expect(term).toHaveAttribute("data-cursor-blink", "true");
  await page.emulateMedia({ reducedMotion: "reduce" });
  await expect(term).toHaveAttribute("data-cursor-blink", "false");
  await page.emulateMedia({ reducedMotion: null });
  await expect(term).toHaveAttribute("data-cursor-blink", "true");
  // A terminal opened while motion is off never blinks.
  await sw.click();
  await expect(sw).toHaveAttribute("aria-checked", "true");
  while (await close.count()) await close.first().click();
  await open(page, chat + pane("terminal"));
  await expect(page.locator("[data-terminal]")).toHaveAttribute("data-cursor-blink", "false");
  while (await close.count()) await close.first().click();
  // Every element, and what moves only on demand: under the switch, then under the system's setting with
  // the switch off.
  expect(await motion(page, chat)).toEqual({ spin: "none", fade: "0s" });
  await api(request, "PUT", "/api/settings", { reduceMotion: false });
  await page.emulateMedia({ reducedMotion: "reduce" });
  expect(await motion(page, chat)).toEqual({ spin: "none", fade: "0s" });
});

test("Batch 1's changed surfaces at 130%, comfortable, with reduce motion on: axe in both themes (real; the Experiments pane's experiment from the sweep fixture)", async ({ page, request }) => {
  await api(request, "POST", "/api/test/synthetic/memory");
  await api(request, "POST", "/api/test/synthetic/spend");
  await scripted(request, "U1.6 axe", blocks, ["done", "blocked"]);
  const sweep = await api(request, "POST", "/api/test/synthetic/sweep");
  const sweepProject = ((await api(request, "GET", "/api/experiments")).experiments as { id: string; project: { id: string } }[]).find((e) => e.id === sweep.experiment)!.project.id;
  const sweepChat = (await api(request, "POST", `/api/projects/${sweepProject}/chats`, {})).chat as { id: string };
  const sweepPath = `/projects/${encodeURIComponent(sweepProject)}/chats/${encodeURIComponent(sweepChat.id)}`;
  const chat = await chatIn(request);
  await api(request, "PUT", "/api/settings", { density: "comfortable", textScale: 130, reduceMotion: true });
  const { default: AxeBuilder } = await import("@axe-core/playwright");
  for (const theme of ["light", "dark"] as const) {
    await api(request, "PUT", "/api/settings", { theme });
    for (const p of ["/settings", "/tasks", "/activity", "/memory", "/providers", chat + pane("research"), chat + pane("files"), sweepPath + pane("experiments")]) {
      await open(page, p);
      await page.waitForTimeout(600);
      await expect(page.locator("html")).toHaveAttribute("data-text-scale", "130");
      await expect(page.locator("html")).toHaveAttribute("data-theme", theme);
      const r = await new AxeBuilder({ page }).analyze();
      expect(r.violations.filter((v) => v.impact === "serious" || v.impact === "critical").map((v) => `${v.id}: ${v.nodes.map((n) => n.target.join(" ")).join("; ")}`), `${p} ${theme}`).toEqual([]);
    }
  }
  await api(request, "PUT", "/api/settings", { theme: "system" });
});

test("The footer's jump to About keeps all of About in view as a late section arrives, scrolls again on a second click, and yields to you once you scroll (real; the claim judge's read held back in flight)", async ({ page }) => {
  // The claim judge's card sits above Storage and About and arrives late: held back 1.5 s (the real answer).
  const holdJudge = (ms: number) => page.route((u) => u.pathname === "/api/judge", async (r) => {
    await new Promise((done) => setTimeout(done, ms));
    await r.fallback();
  });
  const about = page.locator("#about");
  const lastLine = page.getByText(/^MROS is the internal name of A\.S\.I\.S\.T\.'s engine/);
  const scrolled = () => about.evaluate((el) => {
    let s = el.parentElement;
    while (s && !/(auto|scroll)/.test(getComputedStyle(s).overflowY)) s = s.parentElement;
    return s?.scrollTop ?? 0;
  });
  await holdJudge(1500);
  await open(page, "/activity");
  await page.locator("[data-about-link]").click();
  await expect(page.locator("[data-judge]")).toBeVisible();
  await expect(about).toBeInViewport();
  await expect(lastLine).toBeInViewport({ ratio: 1 });
  await expect.poll(scrolled).toBeGreaterThan(0);
  // The page itself never moves: only Settings' own pane scrolled, so the rail's header and the breadcrumb stay.
  expect(await page.evaluate(() => [document.scrollingElement!.scrollTop, document.scrollingElement!.scrollLeft])).toEqual([0, 0]);
  // A second click, after you've scrolled away: back to About.
  await page.mouse.move(700, 400);
  await page.mouse.wheel(0, -5000);
  await expect(about).not.toBeInViewport();
  await page.locator("[data-about-link]").click();
  await expect(lastLine).toBeInViewport({ ratio: 1 });
  // Yielding: you scroll away while a late section is still on its way, and it doesn't pull you back.
  await page.unrouteAll({ behavior: "ignoreErrors" });
  await holdJudge(2500);
  await open(page, "/activity");
  await page.locator("[data-about-link]").click();
  // U1.7: Settings' code loads on use; this click comes before the background warm-up, so wait until it's drawn.
  await expect(about).toBeAttached();
  await page.waitForTimeout(300);
  await page.mouse.move(700, 400);
  await page.mouse.wheel(0, -5000);
  await expect(page.locator("[data-judge]")).toBeVisible({ timeout: 10_000 });
  await page.waitForTimeout(400);
  await expect(about).not.toBeInViewport();
});

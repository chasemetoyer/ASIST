// U1-K3 (U1.1): the theme paints from browser storage's copy of the server's setting, with no flash
// of the wrong theme. The server's setting then wins, and refreshes the copy. Every value
// <html data-theme> takes, from before the first page script, is recorded.
import { test, expect, type Page } from "@playwright/test";
import { api, origin, state } from "./helpers";

async function load(page: Page, copy: string | null) {
  await page.addInitScript((c) => {
    try {
      if (c === null) localStorage.removeItem("mros:theme");
      else localStorage.setItem("mros:theme", c);
    } catch {
      /* storage unavailable: the page resolves "system" */
    }
    const seen: string[] = [];
    (window as unknown as { __themes: string[] }).__themes = seen;
    new MutationObserver(() => {
      const t = document.documentElement.dataset.theme ?? "";
      if (seen[seen.length - 1] !== t) seen.push(t);
    }).observe(document, { attributes: true, subtree: true, attributeFilter: ["data-theme"] });
  }, copy);
  await page.goto(state().url);
  await page.goto(`${origin()}/settings`);
  await page.waitForLoadState("networkidle");
}
const themes = (page: Page) => page.evaluate(() => (window as unknown as { __themes: string[] }).__themes);
const copy = (page: Page) => page.evaluate(() => localStorage.getItem("mros:theme"));

test.afterAll(async ({ request }) => {
  await api(request, "PUT", "/api/settings", { theme: "system" });
});

test("U1-K3: with the copy matching the server, the first paint is the server's theme and never changes", async ({ page, request }) => {
  await api(request, "PUT", "/api/settings", { theme: "dark" });
  await load(page, "dark");
  expect(await themes(page)).toEqual(["dark"]);
  await expect(page.locator("html")).toHaveAttribute("data-theme", "dark");
});

test("U1-K3: a stale copy is overruled by the server's setting, and refreshed", async ({ page, request }) => {
  await api(request, "PUT", "/api/settings", { theme: "dark" });
  await load(page, "light");
  await expect(page.locator("html")).toHaveAttribute("data-theme", "dark");
  expect(await themes(page)).toEqual(["light", "dark"]);
  expect(await copy(page)).toBe("dark");
});

test("U1-K3: following the system paints the system's theme, and the copy keeps 'system'", async ({ browser, request }) => {
  await api(request, "PUT", "/api/settings", { theme: "system" });
  for (const scheme of ["dark", "light"] as const) {
    const context = await browser.newContext({ colorScheme: scheme });
    const page = await context.newPage();
    await load(page, "system");
    expect(await themes(page)).toEqual([scheme]);
    expect(await copy(page)).toBe("system");
    await context.close();
  }
});

test("U1-K3: choosing a theme in Settings saves it on the server and in the copy", async ({ page, request }) => {
  await api(request, "PUT", "/api/settings", { theme: "system" });
  await load(page, "system");
  const before = await themes(page);
  await page.getByRole("radio", { name: "Dark" }).click();
  await expect(page.locator("html")).toHaveAttribute("data-theme", "dark");
  await expect.poll(async () => (await api(request, "GET", "/api/settings")).theme).toBe("dark");
  await page.waitForLoadState("networkidle");
  expect(await copy(page)).toBe("dark");
  // One change, and no flash back: the click is the only change the theme makes.
  expect(await themes(page)).toEqual([...before, "dark"]);
});

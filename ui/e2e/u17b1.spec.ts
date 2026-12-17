// U1.7, batch 1 (docs/U1-7-PERFORMANCE.md §3.1): the code split. What loads on use is fetched in the background
// once the first view is drawn, so a view you then open draws at once, with no loading step while its code
// arrives. In WebKit on the throwaway MROS. (The first load itself is checked by the build: scripts/first-load.mjs.)
import { test, expect } from "@playwright/test";
import { origin, state } from "./helpers";

// Each part that loads on use, by the name Vite gives its chunk.
const LATER = ["ActivityTimeline", "TaskExplorer", "ExperimentExplorer", "ResearchMemory", "AgentsPage", "HarnessPage", "ProvidersPage", "SettingsPage", "ComputePage", "EnvironmentPage", "InstancesPage", "SkillsPage", "ExperimentTree", "Markdown", "xterm", "addon-fit"];

test("Once the first view is drawn, the code of every view and feature that loads on use is fetched in the background; then each page in the rail opens with no loading step (real)", async ({ browser }) => {
  const context = await browser.newContext({ viewport: { width: 1280, height: 800 } });
  const page = await context.newPage();
  const scripts: string[] = [];
  page.on("request", (r) => {
    if (r.resourceType() === "script") scripts.push(new URL(r.url()).pathname.split("/").pop() ?? "");
  });
  // Every loading step for code (the fallbacks marked data-code-loading), if one is ever drawn.
  await page.addInitScript(() => {
    const seen: string[] = ((window as unknown as { codeLoading: string[] }).codeLoading = []);
    new MutationObserver(() => {
      if (document.querySelector("[data-code-loading]")) seen.push(location.pathname);
    }).observe(document, { subtree: true, childList: true });
  });
  await page.goto(state().url);
  await expect.poll(() => LATER.filter((name) => !scripts.some((s) => s.startsWith(`${name}-`))), { timeout: 10_000 }).toEqual([]);
  // From here, opening a page draws it at once.
  await page.evaluate(() => ((window as unknown as { codeLoading: string[] }).codeLoading.length = 0));
  const rail = page.getByRole("navigation", { name: "Main" });
  // U2.1: and the Overview, the start page, opened again from the rail.
  for (const name of ["Research Memory", "Experiments", "Agent Control Center", "Tasks", "Harness Evolution", "Activity", "Compute", "Environment", "Providers & Spending", "Settings", "Skills", "Overview"]) {
    await rail.getByRole("button", { name, exact: true }).first().click();
    await expect(page.locator("main h1").first()).toBeVisible();
  }
  expect(await page.evaluate(() => (window as unknown as { codeLoading: string[] }).codeLoading)).toEqual([]);
  await context.close();
});

test("A page opened before its code arrived keeps what you did in it when the app redraws around it: it never remounts once its code is in (real)", async ({ browser }) => {
  const context = await browser.newContext({ viewport: { width: 1280, height: 800 } });
  const page = await context.newPage();
  await page.goto(state().url);
  // Settings as the first view: its code loads on use, behind a loading step.
  await page.goto(`${origin()}/settings`);
  const pin = page.getByRole("combobox", { name: "Pin a page or a project" });
  await pin.selectOption({ label: "Tasks (page)" });
  await expect(pin).toHaveValue(/tasks/);
  // The app redraws around it (the window's width is the app's own state), after the warm-up has run.
  await page.waitForTimeout(1500);
  await page.setViewportSize({ width: 1200, height: 800 });
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.getByRole("button", { name: "Hide sidebar" }).click();
  await page.getByRole("button", { name: "Show sidebar" }).click();
  await expect(pin).toHaveValue(/tasks/);
  await context.close();
});

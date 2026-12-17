// I1-D2: each view's first page in WebKit on the synthetic store (100,000 events, 2,000 tickets,
// 5,000 records). Named to run last: it fills the shared throwaway store.
import { test, expect } from "@playwright/test";
import { api, origin, setUp, state } from "./helpers";

test.describe.configure({ mode: "serial" });

let versionName = "";

test.beforeAll(async ({ request }) => {
  test.setTimeout(120_000);
  // A profile's versions, for Harness Evolution's first page (I1.11, I1-D2).
  await setUp(request, "novelty-analyst");
  const profile = await api(request, "GET", "/api/agents/profiles/novelty-analyst");
  const id = (profile.profile?.active?.version?.id ?? profile.active?.version?.id) as string;
  versionName = (await api(request, "GET", `/api/harness-versions/${id}`)).version.name as string;
  const built = await api(request, "POST", "/api/test/synthetic", { events: 100_000, tickets: 2_000, records: 5_000 });
  expect(built.events).toBeGreaterThanOrEqual(100_000);
  // Research Memory's cold build, which MROS does in the background at start (docs/I1-PLAN.md §
  // I1.3a): the store was filled after this MROS started, so it is done here. Reported, not budgeted.
  const t0 = Date.now();
  await api(request, "GET", "/api/research-memory?limit=1");
  console.log(`Research Memory's cold build on the synthetic store: ${Date.now() - t0} ms (reported, not budgeted)`);
});

/** Opens a view and times it until `first` is visible. */
async function firstPage(page: import("@playwright/test").Page, path: string, first: (p: import("@playwright/test").Page) => import("@playwright/test").Locator, name: string) {
  await page.goto(state().url);
  await page.waitForTimeout(500);
  const t0 = Date.now();
  await page.goto(`${origin()}${path}`);
  await expect(first(page)).toBeVisible();
  const ms = Date.now() - t0;
  test.info().annotations.push({ type: `${name}, first page in WebKit`, description: `${ms} ms` });
  console.log(`${name}, first page on the synthetic store: ${ms} ms`);
  expect(ms).toBeLessThan(1_000);
}

test("the Activity Timeline's first page loads in under 1 s", async ({ page }) => {
  await firstPage(page, "/activity", (p) => p.getByRole("list", { name: "Activity, newest first" }).getByRole("button").first(), "Activity Timeline");
});

test("the Task Explorer's first page loads in under 1 s", async ({ page }) => {
  await firstPage(page, "/tasks", (p) => p.getByRole("list", { name: "Tasks" }).locator("[data-ticket]").first(), "Task Explorer");
});

test("the Experiment Explorer's first page loads in under 1 s", async ({ page }) => {
  await firstPage(page, "/experiments", (p) => p.getByRole("list", { name: "Experiments" }).locator("[data-experiment]").first(), "Experiment Explorer");
});

test("Research Memory's first page loads in under 1 s", async ({ page }) => {
  await firstPage(page, "/memory", (p) => p.getByRole("list", { name: "Research records" }).locator("[data-record]").first(), "Research Memory");
});

// I1.11 (I1-D2; docs/I1-GATE.md, 1b item 10): the two views on existing pages.
// U2.1: the summary measured here (I1-D2) moved to the Overview, which is measured by the same figure; the
// Agent Control Center by its first runtime row from the server's list.
test("the Overview's first page loads in under 1 s", async ({ page }) => {
  await firstPage(page, "/overview", (p) => p.getByRole("region", { name: "Spending" }).locator("[data-spend-total]"), "Overview");
});

test("the Agent Control Center's first page loads in under 1 s", async ({ page }) => {
  await firstPage(page, "/agents", (p) => p.locator("[data-runtimes] tbody tr").filter({ hasText: /Available|Not installed/ }).first(), "Agent Control Center");
});

test("Harness Evolution's first page loads in under 1 s", async ({ page }) => {
  await firstPage(page, "/harness", (p) => p.getByRole("button").filter({ hasText: versionName }).first(), "Harness Evolution");
});

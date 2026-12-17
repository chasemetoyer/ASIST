// I1.11 (I1-V1's keyboard part; docs/I1-GATE.md, 1b item 7): each of the six views by keyboard
// only. Alt+Tab is how WebKit reaches buttons and links, as in the app's window; Enter submits and
// opens; typing fills. In each: its first filter is reached, filled and submitted; its first row is
// reached and opened with Enter; its inspector's first control is reached; and Alt+Tab carries the
// focus out again (no trap). The Control Center and Harness Evolution have controls, not rows: one
// that authorizes nothing is reached and activated. Each view also makes no request while quiet
// (I1-D3; the other four views' specs check theirs).
import { test, expect } from "@playwright/test";
import { api, forgetViews, leaves, origin, quietRequests, setUp, state, tabTo } from "./helpers";

// U1.6: the filters a test applies are kept in your layout; put back to none, so the next test isn't filtered.
test.afterEach(async ({ request }) => forgetViews(request));

test.describe.configure({ mode: "serial" });

let memory: { root: string; claim: string };
let sweep: { experiment: string };
let version: { id: string; name: string };

test.beforeAll(async ({ request }) => {
  memory = await api(request, "POST", "/api/test/synthetic/memory");
  sweep = await api(request, "POST", "/api/test/synthetic/sweep");
  await setUp(request, "novelty-analyst");
  const profile = await api(request, "GET", "/api/agents/profiles/novelty-analyst");
  const id = (profile.profile?.active?.version?.id ?? profile.active?.version?.id) as string;
  version = { id, name: (await api(request, "GET", `/api/harness-versions/${id}`)).version.name as string };
});

async function open(page: import("@playwright/test").Page, path: string) {
  await page.goto(state().url);
  await page.goto(`${origin()}${path}`);
}

test("the Activity Timeline by keyboard", async ({ page }) => {
  await open(page, "/activity");
  const field = page.getByLabel("Objective", { exact: true });
  await tabTo(page, field);
  await page.keyboard.type(memory.root);
  await page.keyboard.press("Enter");
  const row = page.getByRole("list", { name: "Activity, newest first" }).getByRole("button").first();
  await expect(row).toBeVisible();
  await tabTo(page, row);
  await page.keyboard.press("Enter");
  const inspector = page.getByRole("complementary", { name: "Event inspector" });
  await expect(inspector).toBeVisible();
  await tabTo(page, inspector.getByRole("button").first());
  expect(await leaves(page, inspector)).toBe(true);
});

test("the Task Explorer by keyboard", async ({ page }) => {
  await open(page, "/tasks");
  const field = page.getByLabel("Objective", { exact: true });
  await tabTo(page, field);
  await page.keyboard.type(memory.root);
  await page.keyboard.press("Enter");
  const row = page.locator(`[data-ticket="${memory.root}"]`).first();
  await expect(row).toBeVisible();
  await tabTo(page, row);
  await page.keyboard.press("Enter");
  const inspector = page.getByRole("complementary", { name: "Ticket inspector" });
  await expect(inspector).toBeVisible();
  await tabTo(page, inspector.getByRole("button").first());
  expect(await leaves(page, inspector)).toBe(true);
});

test("the Experiment Explorer by keyboard", async ({ page }) => {
  await open(page, "/experiments");
  // Its one filter is a choice: reached by keyboard (WebKit opens its menu with the arrows).
  await tabTo(page, page.getByRole("combobox", { name: /^Phase/ }));
  const row = page.locator(`[data-experiment="${sweep.experiment}"]`);
  await expect(row).toBeVisible();
  await tabTo(page, row);
  await page.keyboard.press("Enter");
  await expect(row).toHaveAttribute("aria-pressed", "true");
  const detail = page.getByRole("region", { name: "The experiment" });
  await expect(detail).toBeVisible();
  // Its first focusable part: a sweep's grid, a scrollable region the keyboard can scroll.
  await tabTo(page, detail.locator('button, a[href], [tabindex="0"]').first());
  expect(await leaves(page, detail)).toBe(true);
});

test("Research Memory by keyboard", async ({ page }) => {
  await open(page, "/memory");
  await tabTo(page, page.getByLabel("Search the records"));
  await page.keyboard.type("count bonus raised");
  await page.keyboard.press("Enter");
  const row = page.locator(`[data-record="${memory.claim}"]`);
  await expect(row).toBeVisible();
  await tabTo(page, row);
  await page.keyboard.press("Enter");
  const inspector = page.getByRole("complementary", { name: "Record inspector" });
  await expect(inspector).toHaveAttribute("data-inspecting", memory.claim);
  // The passage, by keyboard: reached and read in place.
  await tabTo(page, inspector.getByRole("button", { name: "Read the passage" }));
  await page.keyboard.press("Enter");
  await expect(inspector.locator("[data-passage] mark")).toBeVisible();
  expect(await leaves(page, inspector)).toBe(true);
});

/** A page's requests while quiet: the view's own must be none. Its host page's (an existing page,
 *  which keeps its polling until U1.7 by I1's plan, § I1.3) are recorded, never hidden. */
async function quiet(page: import("@playwright/test").Page, own: RegExp, what: string) {
  const asked = (await quietRequests(page)).map((u) => new URL(u).pathname + new URL(u).search);
  test.info().annotations.push({ type: `${what}: its host page's requests in 10 quiet seconds`, description: JSON.stringify(asked) });
  console.log(`${what}, its host page's requests in 10 quiet seconds: ${JSON.stringify(asked)}`);
  expect(asked.filter((u) => own.test(u))).toEqual([]);
}

// U2.1: "At a glance" moved from the Agent Control Center to the Overview; Spending's disclosure opens by keyboard.
test("the Overview by keyboard, and quiet", async ({ page }) => {
  await open(page, "/overview");
  const spending = page.getByRole("region", { name: "Spending" });
  await expect(spending).toBeVisible();
  // Every read of the Overview's own: server events refresh them, so none is asked again while all is quiet.
  await quiet(page, /^\/api\/(spend|approvals|research|tickets|event-log|engine|agents\/profiles)/, "the Overview");
  await tabTo(page, spending.locator("[data-spend-details] > summary"));
  await page.keyboard.press("Enter");
  await expect(spending.locator('[data-spend="metered"]')).toBeVisible();
  const go = page.getByRole("button", { name: "Open the activity" });
  await tabTo(page, go);
  await page.keyboard.press("Enter");
  await expect(page).toHaveURL(/\/activity/);
});

test("Harness Evolution by keyboard, and quiet", async ({ page }) => {
  await open(page, "/harness");
  const button = page.getByRole("button").filter({ hasText: version.name }).first();
  await expect(button).toBeVisible();
  await quiet(page, /^\/api\/harness-versions\/[^/]+\/evidence/, "Harness Evolution");
  await tabTo(page, button);
  await page.keyboard.press("Enter");
  const evidence = page.locator(`[data-evidence="${version.id}"]`);
  await expect(evidence).toBeVisible();
  expect(await leaves(page, evidence)).toBe(true);
});

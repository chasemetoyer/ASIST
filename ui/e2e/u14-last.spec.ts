// U1.4's last step, part 1 (docs/U1-4-VIEWS.md, its addendum before the last step): the shared
// components' last hues, sizes and focus rings, in WebKit on the throwaway MROS. Where a test needs a
// failure the throwaway MROS can't make, it answers that write itself: A MOCK, said in its name.
import { test, expect, type Page } from "@playwright/test";
import { api, origin, state } from "./helpers";

test.afterEach(async ({ page }) => {
  await page.unrouteAll({ behavior: "ignoreErrors" });
});

async function open(page: Page, path: string, withPresence = false) {
  await page.goto("about:blank");
  if (withPresence) await page.goto(`${origin()}${path}${new URL(state().url).hash}&presence=${state().presence}`);
  else {
    await page.goto(state().url);
    await page.goto(`${origin()}${path}`);
  }
}
const textColor = (page: Page) => page.evaluate(() => getComputedStyle(document.body).color);

test("Every page's title (each page with the shared PageHeader, and U2.1's Overview) is at the design system's title size, 32 px (UI-9; it was 30, off the scale) (real)", async ({ page }) => {
  for (const path of ["/overview", "/agents", "/harness", "/providers", "/compute", "/instances", "/environment", "/settings", "/customize"]) {
    await open(page, path);
    await expect(page.locator("main h1").first(), path).toHaveCSS("font-size", "32px");
  }
});

test("An approval card's error is in the text color, after a red mark (ApprovalCard; that failure a mock)", async ({ page, request }) => {
  const card = (await api(request, "POST", "/api/approvals", { kind: "compat-test", provider: "meta", model: "muse-spark-1.3" })).approval as { id: string };
  await page.route(`**/api/approvals/${card.id}/approve`, (r) => r.fulfill({ status: 500, json: { error: "The card couldn't be approved (a mock)." } }));
  await open(page, "/providers", true);
  const row = page.locator(`[data-approval-row="${card.id}"]`);
  await row.getByRole("button", { name: /^Approve \$/ }).click();
  const alert = row.getByRole("alert");
  await expect(alert).toHaveText("The card couldn't be approved (a mock).");
  await expect(alert.locator("svg.text-red")).toHaveCount(1);
  expect(await alert.evaluate((el) => getComputedStyle(el).color)).toBe(await textColor(page));
  await page.unrouteAll({ behavior: "ignoreErrors" });
  await api(request, "POST", `/api/approvals/${card.id}/deny`, undefined, true);
});

test("The rail's new-project form: the shared fields, and its error after a red mark (SH-48 to SH-50; that failure a mock)", async ({ page }) => {
  await page.route("**/api/projects", (r) => (r.request().method() === "POST" ? r.fulfill({ status: 500, json: { error: "The project couldn't be made (a mock)." } }) : r.fallback()));
  await open(page, "/settings");
  await page.getByRole("button", { name: "New project" }).click();
  const name = page.getByRole("textbox", { name: "Project name" });
  await expect(name).toHaveCSS("height", "32px");
  await expect(page.getByRole("textbox", { name: "Folder (optional)" })).toHaveCSS("height", "32px");
  await name.fill("A synthetic project");
  await page.getByRole("button", { name: "Create", exact: true }).click();
  const alert = page.getByRole("navigation", { name: "Main" }).getByRole("alert");
  await expect(alert).toHaveText("The project couldn't be made (a mock).");
  await expect(alert.locator("svg.text-red")).toHaveCount(1);
});

test("A focused field shows the theme's ring: the rail's chat filter, the palette's search box, and the main region after Skip to the content (U1.1's ring, which outranks any outline-none) (real)", async ({ page }) => {
  await open(page, "/settings");
  const ring = (el: import("@playwright/test").Locator) => el.evaluate((n) => ({ visible: n.matches(":focus-visible"), style: getComputedStyle(n).outlineStyle, width: getComputedStyle(n).outlineWidth }));
  await page.getByRole("button", { name: "Filter sessions" }).click();
  const filter = page.getByPlaceholder("Filter chats…");
  await expect(filter).toBeFocused();
  expect(await ring(filter)).toEqual({ visible: true, style: "solid", width: "2px" });
  await page.keyboard.press("Escape");
  await page.keyboard.press("Meta+k");
  const search = page.getByRole("dialog").getByRole("combobox").or(page.getByRole("dialog").getByRole("textbox")).first();
  await expect(search).toBeFocused();
  expect(await ring(search)).toEqual({ visible: true, style: "solid", width: "2px" });
  await page.keyboard.press("Escape");
  await open(page, "/settings");
  // WebKit on macOS reaches links with Alt+Tab, as the shell's skip-link test does.
  await page.locator("body").press("Alt+Tab");
  await expect(page.locator('[data-skip="content"]')).toBeFocused();
  await page.keyboard.press("Enter");
  const main = page.locator("main#main");
  await expect(main).toBeFocused();
  expect(await ring(main)).toEqual({ visible: true, style: "solid", width: "2px" });
});

test("The inspector's raw record is at 12 px (it was 11, off the scale): Activity's event inspector, the one that shows it (real)", async ({ page }) => {
  await open(page, "/activity");
  await page.locator("button[data-seq]").first().click();
  const inspector = page.getByRole("complementary", { name: "Event inspector" });
  await inspector.getByRole("button", { name: /Show the raw JSON/ }).click();
  await expect(inspector.locator("pre[data-raw]")).toHaveCSS("font-size", "12px");
});

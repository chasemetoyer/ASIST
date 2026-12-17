// U1-C3 (docs/U1-2-COMPONENTS.md): the data table virtualizes 100,000 rows smoothly; keyboard row
// focus; the column chooser; axe.
import { test, expect } from "@playwright/test";
import { serious, story, THEMES } from "./helpers";

test("U1-C3: 100,000 rows paint in under 1 s, fewer than 200 are in the page, and End reaches the last", async ({ page }) => {
  await story(page, "data-table-small", "light"); // the gallery's modules, loaded once
  const root = await story(page, "data-table-100k", "light");
  const grid = root.getByRole("grid", { name: "Model calls" });
  await expect(grid).toBeVisible();
  await expect.poll(() => page.evaluate(() => (window as unknown as { __u1c3Painted?: number }).__u1c3Painted ?? 0)).toBeGreaterThan(0);
  const ms = await page.evaluate(() => {
    const w = window as unknown as { __u1c3Start: number; __u1c3Painted: number };
    return w.__u1c3Painted - w.__u1c3Start;
  });
  console.log(`U1-C3: 100,000 rows built and first painted in ${ms.toFixed(0)} ms`);
  expect(ms).toBeLessThan(1000);
  expect(await grid.locator('[role="row"]').count()).toBeLessThan(200);
  await expect(grid).toHaveAttribute("aria-rowcount", "100001");
  await grid.focus();
  await page.keyboard.press("End");
  const last = grid.locator('[aria-rowindex="100001"]');
  await expect(last).toBeVisible();
  await expect(grid).toHaveAttribute("aria-activedescendant", (await last.getAttribute("id"))!);
  await page.keyboard.press("ArrowUp");
  await expect(grid.locator('[aria-rowindex="100000"]')).toHaveAttribute("aria-selected", "true");
  await page.keyboard.press("Enter");
  await expect(root.locator("[data-opened]")).toHaveText("Opened mc_99998");
  await page.keyboard.press("Home");
  await expect(grid.locator('[aria-rowindex="2"]')).toHaveAttribute("aria-selected", "true");
  expect(await grid.locator('[role="row"]').count()).toBeLessThan(200);
});

for (const theme of THEMES) {
  test(`the data table's header stays, the column chooser hides a column, and an empty table says so (${theme}); axe`, async ({ page }) => {
    const root = await story(page, "data-table-small", theme);
    const grid = root.getByRole("grid", { name: "Recent calls" });
    await expect(grid.getByRole("columnheader", { name: "Role" })).toBeVisible();
    await root.getByText("Columns").first().click();
    await root.getByRole("checkbox", { name: "Role" }).first().uncheck();
    await expect(grid.getByRole("columnheader", { name: "Role" })).toHaveCount(0);
    await expect(root.getByRole("grid", { name: "No calls" })).toContainText("No calls yet.");
    expect(await serious(page)).toEqual([]);
  });
}

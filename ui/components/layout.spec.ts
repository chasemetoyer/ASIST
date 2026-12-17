// U1.2: the section, card and row, and the empty, loading and error states; axe, both themes.
import { test, expect } from "@playwright/test";
import { serious, story, THEMES } from "./helpers";

for (const theme of THEMES) {
  test(`the section, card and row (${theme}); axe`, async ({ page }) => {
    const root = await story(page, "layout", theme);
    await expect(root.getByRole("heading", { name: "Approvals" })).toBeVisible();
    await expect(root.getByRole("listitem")).toHaveCount(2);
    expect(await serious(page)).toEqual([]);
  });

  test(`the states: empty with its one action, loading said politely, an error as an alert (${theme}); axe`, async ({ page }) => {
    const root = await story(page, "states", theme);
    await expect(root.locator('[data-state-kind="empty"]')).toContainText("No runs yet.");
    await expect(root.locator('[data-state-kind="empty"]').getByRole("button", { name: "Ask for a card" })).toBeVisible();
    await expect(root.getByRole("status")).toHaveText("Loading…");
    await expect(root.getByRole("alert")).toContainText("This needs the MROS window");
    expect(await serious(page)).toEqual([]);
  });
}

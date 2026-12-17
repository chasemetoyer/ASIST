// U1.2: the inspector frame (raw JSON one keystroke away, Close) and the timeline lanes (each row in
// its lane's column; a restart's marker across both); axe, both themes.
import { test, expect } from "@playwright/test";
import { serious, story, THEMES } from "./helpers";

for (const theme of THEMES) {
  test(`the inspector: J shows and hides the raw JSON, and Close closes (${theme}); axe`, async ({ page }) => {
    const root = await story(page, "inspector", theme);
    const aside = root.getByRole("complementary", { name: "Event inspector" });
    await expect(aside).toHaveAttribute("data-inspecting", "ev_1");
    await expect(aside.locator("[data-raw]")).toHaveCount(0);
    await aside.getByRole("button", { name: /raw JSON/ }).focus();
    await page.keyboard.press("j");
    await expect(aside.locator("[data-raw]")).toContainText('"seq": 42');
    // U1's gate (U1-A1): a long record scrolls, so the keyboard reaches it, named. This one is too short to scroll.
    await expect(aside.getByRole("region", { name: "The raw JSON" })).toHaveAttribute("tabindex", "0");
    expect(await serious(page)).toEqual([]);
    await page.keyboard.press("j");
    await expect(aside.locator("[data-raw]")).toHaveCount(0);
    await aside.getByRole("button", { name: "Close" }).click();
    await expect(root.locator("[data-closed]")).toHaveText("closed");
  });

  test(`the lanes: each row in its lane's column, and a restart's marker across both (${theme}); axe`, async ({ page }) => {
    const root = await story(page, "timeline-lanes", theme);
    const columnOf = async (sel: string) => root.locator(sel).first().evaluate((el) => {
      const text = el.querySelector("span")!;
      const cols = [...el.querySelectorAll(":scope > div > div:not([data-restart])")];
      return cols.findIndex((c) => c.contains(text));
    });
    expect(await columnOf('[data-story-row="mros"]')).toBe(0);
    expect(await columnOf('[data-story-row="reported"]')).toBe(1);
    await expect(root.locator("[data-restart]")).toHaveCount(1);
    expect(await serious(page)).toEqual([]);
  });
}

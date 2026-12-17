// U1.2's harness, end to end: a story renders in WebKit in both themes, its fonts loaded, and axe runs on it.
import { test, expect } from "@playwright/test";
import { serious, story, THEMES } from "./helpers";

for (const theme of THEMES) {
  test(`the gallery renders a story in ${theme}, with the app's fonts and theme; axe`, async ({ page }) => {
    const root = await story(page, "harness-button", theme);
    await expect(root.getByRole("button", { name: "Primary" })).toBeVisible();
    const font = await root.getByRole("button", { name: "Primary" }).evaluate((el) => getComputedStyle(el).fontFamily);
    expect(font).toContain("Inter");
    expect(await page.evaluate(() => document.fonts.check('12px "Inter"'))).toBe(true);
    expect(await serious(page)).toEqual([]);
  });
}

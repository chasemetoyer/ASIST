// U1.3: the shell's stories (docs/U1-3-SHELL.md): the rail's five groups, the palette's options, the
// dock's two tabs with the log's open and its text read; axe, both themes.
import { test, expect } from "@playwright/test";
import { serious, story, THEMES } from "./helpers";

for (const theme of THEMES) {
  test(`the rail: five groups, Research Memory current (${theme}); axe`, async ({ page }) => {
    const root = await story(page, "shell-rail", theme);
    await expect(root.getByRole("navigation", { name: "Main" }).getByRole("group")).toHaveCount(5);
    // U2.1: the Overview, first, in none of them.
    await expect(root.getByRole("navigation", { name: "Main" }).getByRole("button").first()).toHaveAccessibleName("Overview");
    await expect(root.getByRole("group").getByRole("button", { name: "Overview" })).toHaveCount(0);
    await expect(root.getByRole("button", { name: "Research Memory" })).toHaveAttribute("aria-current", "page");
    await expect(root.getByRole("button", { name: /Novelty review/ })).toBeVisible();
    expect(await serious(page)).toEqual([]);
  });

  test(`the palette: pages and actions, the first chosen, nothing that approves (${theme}); axe`, async ({ page }) => {
    const root = await story(page, "shell-palette", theme);
    const options = root.getByRole("option");
    await expect(options.first()).toHaveAttribute("aria-selected", "true");
    // Thirteen pages (U2.1's Overview, the rail's eleven, and Instances) and six actions.
    expect(await options.count()).toBe(19);
    await expect(root.getByRole("combobox")).toBeFocused();
    expect(await serious(page)).toEqual([]);
  });

  test(`the dock: the log's tab open over the terminal's, its text read, and its reads stopping once one is empty (${theme}); axe`, async ({ page }) => {
    const root = await story(page, "shell-dock", theme);
    await expect(root.getByRole("tab", { name: "Log · Memory 16, longer horizon" })).toHaveAttribute("aria-selected", "true");
    await expect(root.getByRole("tab", { name: "Terminal · Maze exploration" })).toHaveAttribute("aria-selected", "false");
    await expect(root.getByLabel("Run log")).toContainText("done in 41.2 s");
    // The story answers the reads in the page: the log, then an empty read, then none. (The gallery's
    // StrictMode starts the reading twice in development, so the count can be one more; it still stops.)
    const reads = () => page.evaluate(() => (window as unknown as { __logReads?: number }).__logReads ?? 0);
    await expect.poll(reads).toBeGreaterThanOrEqual(2);
    const settled = await reads();
    await page.waitForTimeout(2500);
    expect(await reads()).toBe(settled);
    expect(await serious(page)).toEqual([]);
  });
}

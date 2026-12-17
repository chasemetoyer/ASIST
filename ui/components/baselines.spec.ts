// U1.2: the visual baselines, one per story and theme (docs/U1-2-COMPONENTS.md, "Visual baselines").
// The clock is fixed for Date only, so React Flow's frames still run; the time zone is UTC and the
// locale en-US. Each story is captured at its own bounds and must match its approved baseline pixel
// for pixel (the config's maxDiffPixelRatio: 0). The dialog's is taken open, after one keystroke.
import { test, expect } from "@playwright/test";
import { story, THEMES } from "./helpers";

const FIXED_NOW = new Date("2026-11-07T12:00:00Z");

const STORY_NAMES = [
  "harness-button", "state-chips", "outcome-tags", "facts-line", "evidence-chip",
  "approval-card-absent", "approval-card-present", "approval-card-decided", "approval-card-compact",
  "layout", "states", "inspector", "timeline-lanes",
  "dot-interval-plot", "dot-interval-mixed", "sweep-grid", "line-plot",
  "graph-citations", "graph-lineage", "tech-diagram",
  "dialog", "tabs", "data-table-100k", "data-table-small",
  // U1.3's shell (docs/U1-3-SHELL.md, tests).
  "shell-rail", "shell-palette", "shell-dock",
  // U1.5's drawings (docs/U1-5-IDENTITY.md §2.5), each approved by you.
  "empty-state-drawings",
];

test.use({ timezoneId: "UTC", locale: "en-US" });

test("every story in the gallery has a baseline", async ({ page }) => {
  await page.goto("/");
  const listed = await page.locator("[data-stories] a").allTextContents();
  expect([...listed].sort()).toEqual([...STORY_NAMES].sort());
});

for (const name of STORY_NAMES) {
  for (const theme of THEMES) {
    test(`${name} (${theme})`, async ({ page }) => {
      await page.clock.setFixedTime(FIXED_NOW);
      const root = await story(page, name, theme);
      if (name === "dialog") {
        await root.getByRole("button", { name: "Open the dialog" }).focus();
        await page.keyboard.press("Enter");
        await expect(page.getByRole("dialog", { name: "Choose harness and model" })).toBeVisible();
      }
      if (name.startsWith("graph-")) await expect(root.locator(".react-flow__edge-text").first()).toBeVisible();
      if (name === "shell-palette") await expect(root.getByRole("option").first()).toBeVisible();
      if (name === "shell-dock") await expect(root.getByLabel("Run log")).toContainText("done in 41.2 s");
      await expect(root).toHaveScreenshot(`${name}-${theme}.png`);
    });
  }
}

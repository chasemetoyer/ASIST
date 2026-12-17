// Shared by the component tests: open a story in a theme, fonts loaded; axe's serious and critical
// violations on it.
import { expect, type Page } from "@playwright/test";

export const THEMES = ["light", "dark"] as const;

export async function story(page: Page, name: string, theme: (typeof THEMES)[number]) {
  await page.goto(`/?story=${encodeURIComponent(name)}&theme=${theme}`);
  const root = page.locator(`#story[data-story="${name}"]`);
  await expect(root).toBeVisible();
  await page.evaluate(() => document.fonts.ready);
  await expect(page.locator("html")).toHaveAttribute("data-theme", theme);
  return root;
}

export async function serious(page: Page): Promise<string[]> {
  const { default: AxeBuilder } = await import("@axe-core/playwright");
  const r = await new AxeBuilder({ page }).include("#story").analyze();
  return r.violations.filter((v) => v.impact === "serious" || v.impact === "critical").map((v) => `${v.id}: ${v.nodes.map((n) => n.target.join(" ")).join("; ")}`);
}

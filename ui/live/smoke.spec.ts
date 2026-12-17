// The packaged app's UI renders on your store, read-only, and axe-core runs on it.
import { test, expect } from "@playwright/test";
import AxeBuilder from "@axe-core/playwright";
import { openReadOnly } from "./app.ts";

test("the running app's UI renders, read-only", async ({ page }) => {
  const { blocked } = await openReadOnly(page);
  await expect(page.getByRole("navigation").first()).toBeVisible();
  const results = await new AxeBuilder({ page }).analyze();
  const byImpact: Record<string, number> = {};
  for (const v of results.violations) byImpact[v.impact ?? "unknown"] = (byImpact[v.impact ?? "unknown"] ?? 0) + 1;
  console.log(`packaged UI: axe ${JSON.stringify(byImpact)}; writes blocked: ${blocked.length ? blocked.join(", ") : "none attempted"}`);
  expect(results.passes.length).toBeGreaterThan(0);
});

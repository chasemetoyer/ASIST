// U1.7, batch 3 (docs/U1-7-PERFORMANCE.md §3.5): the memoization symptom, measured. Typing in a filter field of
// Tasks, Activity and Research Memory with their lists full, on the synthetic store: from each key press to the
// next frame (when the value is drawn), under 50 ms. Named to run after z-scale.spec.ts, which fills the shared
// store; filled here if it isn't.
import { test, expect } from "@playwright/test";
import { api, origin, state } from "./helpers";

test.describe.configure({ mode: "serial" });

test.beforeAll(async ({ request }) => {
  test.setTimeout(180_000);
  const newest = await api(request, "GET", "/api/event-log?limit=1");
  if (((newest.events as { seq: number }[])[0]?.seq ?? 0) < 100_000) await api(request, "POST", "/api/test/synthetic", { events: 100_000, tickets: 2_000, records: 5_000 });
});

const views = [
  ["Tasks", "/tasks", "Filter the tasks", "Search titles and objectives", "Tasks"],
  ["Activity", "/activity", "Filter the activity", "Kinds", "Activity, newest first"],
  ["Research Memory", "/memory", "Search Research Memory", "Search the records", "Research records"],
] as const;

for (const [name, path, form, field, list] of views) {
  test(`${name}: typing in a filter field with the list full, each key press drawn within 50 ms (the synthetic store)`, async ({ page }) => {
    await page.goto(state().url);
    await page.goto(`${origin()}${path}`);
    await expect(page.getByRole("list", { name: list }).getByRole("listitem").first()).toBeVisible({ timeout: 15_000 });
    await page.waitForTimeout(1500);
    // From each key press to the start of the next frame, after the page has handled it.
    await page.evaluate(() => {
      const w = window as unknown as { lags: number[] };
      w.lags = [];
      document.addEventListener("keydown", (e) => {
        const pressed = e.timeStamp;
        requestAnimationFrame(() => w.lags.push(performance.now() - pressed));
      }, true);
    });
    const input = page.getByRole("form", { name: form }).getByLabel(field, { exact: true });
    await input.click();
    const typed = "synthetic data";
    await page.keyboard.type(typed, { delay: 120 });
    await expect(input).toHaveValue(typed);
    await page.waitForTimeout(300);
    const lags = await page.evaluate(() => (window as unknown as { lags: number[] }).lags);
    test.info().annotations.push({ type: `${name}: key press to the next frame, ms`, description: lags.map((l) => l.toFixed(1)).join(", ") });
    console.log(`${name}, key press to the next frame on the synthetic store, ms: ${lags.map((l) => l.toFixed(1)).join(", ")}`);
    expect(lags.length).toBe(typed.length);
    expect(Math.max(...lags)).toBeLessThan(50);
  });
}

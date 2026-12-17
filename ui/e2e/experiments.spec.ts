// I1.7: the Experiment Explorer in WebKit (docs/I1-PLAN.md § I1.7; I1-X1, I1-X2, I1-X3, I1-V1).
import { test, expect } from "@playwright/test";
import { api, forgetViews, origin, quietRequests, seriousViolations, state } from "./helpers";

// U1.6: the filters a test applies are kept in your layout; put back to none, so the next test isn't filtered.
test.afterEach(async ({ request }) => forgetViews(request));

test("a pilot and a confirmatory sweep: a chart each, points equal to the rows, censored apart; a refuted outcome never in the failure token; axe; quiet", async ({ page, request }) => {
  const f = await api(request, "POST", "/api/test/synthetic/sweep");
  await page.goto(state().url);
  await page.goto(`${origin()}/experiments`);
  await page.locator(`[data-experiment="${f.experiment}"]`).click();
  for (const phase of ["pilot", "confirmatory"]) {
    const run = f.runs[phase] as string;
    const sweep = page.locator(`[data-sweep="${run}"]`);
    await expect(sweep).toBeVisible();
    // I1-X2: its chart is its phase's only.
    await expect(sweep.locator("[data-chart]")).toHaveCount(1);
    await expect(sweep.locator(`[data-chart="${phase}"]`)).toHaveCount(1);
    // I1-X1: every plotted point is a row's own value, and every value is plotted.
    const rows = (await api(request, "GET", `/api/runs/${run}/sweep`)).rows as { arm: string; seed: number; value: number; censored: boolean }[];
    const plotted = await sweep.locator("circle").evaluateAll((els) => els.map((e) => `${e.getAttribute("data-arm")}|${e.getAttribute("data-seed")}|${Number(e.getAttribute("data-value"))}`));
    expect(plotted.sort()).toEqual(rows.filter((r) => !r.censored).map((r) => `${r.arm}|${r.seed}|${r.value}`).sort());
    // A censored seed: apart, with its reason, in the grid as a mark.
    const censored = rows.filter((r) => r.censored);
    expect(censored.length).toBe(1);
    await expect(sweep.locator(`[data-cell="${censored[0].arm}|${censored[0].seed}"] [aria-label]`)).toHaveAttribute("aria-label", "censored: its shard was cut at the sweep's wall clock");
  }
  // I1-X3: the refuted hypothesis wears an outcome token, whose colour isn't the failure token's.
  const refuted = page.locator('[data-hypothesis="rr_fixtureh1"] [data-token="outcome-refuted"]');
  await expect(refuted).toHaveText("refuted");
  const colours = await page.evaluate(() => {
    const probe = document.createElement("span");
    probe.className = "inline-block rounded border px-1.5 text-xs border-red text-red";
    document.body.appendChild(probe);
    const failure = getComputedStyle(probe).color;
    probe.remove();
    const outcome = getComputedStyle(document.querySelector('[data-token="outcome-refuted"]')!).color;
    return { failure, outcome };
  });
  expect(colours.outcome).not.toBe(colours.failure);
  // The phase filter keeps the experiment under each of its phases.
  for (const p of ["pilot", "confirmatory"]) {
    await page.getByLabel("Phase").selectOption(p);
    await expect(page.locator(`[data-experiment="${f.experiment}"]`)).toBeVisible();
  }
  await page.getByLabel("Phase").selectOption("");
  expect(await seriousViolations(page)).toEqual([]);
  expect(await quietRequests(page)).toEqual([]);

  // I1.11 (I1-R3): MROS's own estimate of this month's Modal spend, beside Modal's own figure in its
  // card: /api/spend's number, labelled an estimate, never billing.
  const spend = await api(request, "GET", "/api/spend");
  expect(spend.modal.thisMonthUsd > 0, JSON.stringify(spend.modal)).toBe(true);
  await page.goto(`${origin()}/providers`);
  const estimate = page.locator("[data-modal-estimate]");
  const usd = (x: number) => `$${x.toFixed(x !== 0 && Math.abs(x) < 0.01 ? 4 : 2)}`;
  await expect(estimate).toContainText(`MROS's estimate this month (since ${spend.modal.monthFrom}): ${usd(spend.modal.thisMonthUsd)}`);
  await expect(estimate).toContainText("an estimate, never billing");
});

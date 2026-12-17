// I1.8: Harness Evolution's additions in WebKit (docs/I1-PLAN.md § I1.8; I1-H1, I1-H2, I1-V1).
import { test, expect } from "@playwright/test";
import { api, origin, state } from "./helpers";

test("a version's evidence: each run's outcome word from its records, the judge caveat on judged runs, no claimed improvement; axe", async ({ page, request }) => {
  await api(request, "POST", "/api/agents/profiles/novelty-analyst/setup", undefined, true);
  const profile = await api(request, "GET", "/api/agents/profiles/novelty-analyst");
  const versionId = (profile.profile?.active?.version?.id ?? profile.active?.version?.id) as string;
  expect(versionId, JSON.stringify(profile).slice(0, 400)).toBeTruthy();
  const version = await api(request, "GET", `/api/harness-versions/${versionId}`);
  const f = await api(request, "POST", "/api/test/synthetic/harness-runs", { version: versionId, profile: "novelty-analyst" });

  await page.goto(state().url);
  await page.goto(`${origin()}/harness`);
  await page.getByRole("button").filter({ hasText: version.version.name }).first().click();
  const evidence = page.locator(`[data-evidence="${versionId}"]`);
  await expect(evidence).toBeVisible();
  // I1-H1: each run's word, decided by the server from its records, and shown in words: all six.
  expect(Object.keys(f.runs).sort()).toEqual(["demonstrated", "in progress", "incomplete", "inconclusive", "no candidate cleared", "not reproduced"]);
  for (const [word, run] of Object.entries(f.runs as Record<string, string>)) {
    await expect(evidence.locator(`[data-run="${run}"]`)).toHaveAttribute("data-outcome", word);
    await expect(evidence.locator(`[data-run="${run}"]`)).toContainText(word[0].toUpperCase() + word.slice(1));
  }
  // I1-H2: the judged runs carry the caveat; the unjudged one doesn't.
  await expect(evidence.locator(`[data-run="${f.runs.demonstrated}"] [data-caveat="judge"]`)).toContainText("same model as the agents it judges");
  await expect(evidence.locator(`[data-run="${f.runs["no candidate cleared"]}"] [data-caveat="judge"]`)).toHaveCount(1);
  await expect(evidence.locator(`[data-run="${f.runs["not reproduced"]}"] [data-caveat="judge"]`)).toHaveCount(0);
  // Nowhere on the page is an improvement claimed.
  expect(await page.locator("main, body").first().innerText()).not.toMatch(/\bimproved\b/i);

  const { default: AxeBuilder } = await import("@axe-core/playwright");
  const results = await new AxeBuilder({ page }).include(`[data-evidence="${versionId}"]`).analyze();
  expect(results.violations.filter((v) => v.impact === "serious" || v.impact === "critical").map((v) => v.id)).toEqual([]);
});

// I1.9: Research Memory in WebKit (docs/I1-PLAN.md § I1.9; I1-M1, I1-M2, I1-V1).
import { test, expect } from "@playwright/test";
import { api, forgetViews, origin, quietRequests, seriousViolations, state } from "./helpers";

// U1.6: the filters a test applies are kept in your layout; put back to none, so the next test isn't filtered.
test.afterEach(async ({ request }) => forgetViews(request));

test("a claim's chain step by step to its passage and your review, the judge never as MROS's check; its citation to the inference and back; axe; quiet", async ({ page, request }) => {
  const f = await api(request, "POST", "/api/test/synthetic/memory");
  await page.goto(state().url);
  await page.goto(`${origin()}/memory`);
  // Found by its words; the inference and the critique aren't on this page.
  await page.getByLabel("Search the records").fill("count bonus raised");
  await page.getByRole("button", { name: "Search", exact: true }).click();
  await expect(page.locator(`[data-record="${f.inference}"]`)).toHaveCount(0);
  await page.locator(`[data-record="${f.claim}"]`).click();
  const inspector = page.getByRole("complementary", { name: "Record inspector" });
  await expect(inspector).toHaveAttribute("data-inspecting", f.claim);

  // I1-M1: its chain, step by step, each with its facts.
  const steps = inspector.getByRole("list", { name: "Its chain" }).locator(":scope > li");
  await expect(steps).toHaveCount(6);
  expect(await steps.evaluateAll((els) => els.map((e) => e.getAttribute("data-step")))).toEqual(["claim", "check", "link", "judge", "critic", "review"]);
  await expect(steps.nth(0)).toContainText("A finding: A count bonus raised success to 40% of episodes.");
  await expect(steps.nth(1)).toContainText("MROS's check (level 1: its evidence against MROS's stored text, runs and records): verified");
  await expect(steps.nth(2)).toContainText("Link 1: arxiv:2312.00001, quoting “agents with a count bonus reach the goal in 40% of episodes”. MROS's check (level 1): verified, in full text, section 1: Results");
  // I1-M2: the judge's verdict is a model's judgment, never MROS's check; the Critic's is an agent's review.
  await expect(steps.nth(3)).toContainText("The claim judge's verdict on link 1 (support): supports. A model's judgment, not MROS's verification; uncalibrated");
  await expect(steps.nth(4)).toContainText("The Research Critic's assessment: supported. An agent's review, not MROS's verification");
  await expect(steps.nth(5)).toContainText("Your review: supported");
  await expect(inspector.locator("[data-facts]")).toContainText("A model's judgment, not MROS's verification: supports (uncalibrated)");

  // Its passage, read in place: the quote marked where MROS located it.
  await steps.nth(2).getByRole("button", { name: "Read the passage" }).click();
  await expect(steps.nth(2).locator("[data-passage] mark")).toHaveText("agents with a count bonus reach the goal in 40% of episodes");
  await expect(steps.nth(2).locator("[data-passage]")).toContainText("against 12% without it, over 20 seeds");
  // The judge's own reasons are never shown.
  await expect(page.locator("body")).not.toContainText("the judge's own words");

  // Its citation: the inference that cites it, opened by its id though it isn't on this page; and back.
  await inspector.locator(`[data-cited-by="${f.inference}"]`).click();
  await expect(inspector).toHaveAttribute("data-inspecting", f.inference);
  await expect(inspector.getByRole("heading", { level: 2 })).toHaveText("So counting may help in mazes too.");
  await inspector.locator(`[data-cites="${f.claim}"]`).click();
  await expect(inspector).toHaveAttribute("data-inspecting", f.claim);
  // The Critic's step opens its critique.
  await inspector.getByRole("button", { name: "Open its critique" }).click();
  await expect(inspector).toHaveAttribute("data-inspecting", f.critique);

  // "What remains uncertain": the open records only, and the fixture's reviewed claim isn't one.
  await page.getByRole("button", { name: "Clear", exact: true }).click();
  await page.getByRole("button", { name: "What remains uncertain" }).click();
  await expect(page.getByRole("button", { name: "What remains uncertain" })).toHaveAttribute("aria-pressed", "true");
  const open = await api(request, "GET", "/api/research-memory?standing=open&limit=500");
  const shown = page.getByRole("list", { name: "Research records" });
  if (open.count > 0) await expect(shown.locator("[data-record]").first()).toBeVisible();
  else await expect(page.getByText("No records match.")).toBeVisible();
  await expect(page.locator(`[data-record="${f.claim}"]`)).toHaveCount(0);

  expect(await seriousViolations(page)).toEqual([]);
  expect(await quietRequests(page)).toEqual([]);
});

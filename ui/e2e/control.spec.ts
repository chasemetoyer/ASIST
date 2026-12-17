// I1.6: the Agent Control Center's summary in WebKit (docs/I1-PLAN.md § I1.6; I1-C1, I1-C2, I1-V1). U2.1 moved
// it to the Overview (docs/U2-1-OVERVIEW.md): each figure is in Spending's disclosure, opened here.
import { test, expect } from "@playwright/test";
import { api, origin, state } from "./helpers";

test("spend equals /api/spend; authorizing controls are off without you, saying why, and act with you; axe", async ({ page, request }) => {
  const card = await api(request, "POST", "/api/approvals", { kind: "compat-test", provider: "meta", model: "muse-spark-1.3" });
  // I1-C2, the server: no approval without presence.
  const refused = await request.fetch(`${origin()}/api/approvals/${card.approval.id}/approve`, { method: "POST", headers: { "x-mros-token": (await import("node:fs")).readFileSync(`${state().data}/api-token`, "utf8").trim() } });
  expect(refused.status()).toBe(403);

  // I1.11 (I1-C1): calls behind every kind of figure, so no comparison below is of zeros: the spend
  // fixture's, and a sweep's Modal estimate.
  const fixture = await api(request, "POST", "/api/test/synthetic/spend");
  await api(request, "POST", "/api/test/synthetic/sweep");
  await page.goto(state().url);
  await page.goto(`${origin()}/overview`);
  const summary = page.getByRole("region", { name: "Spending" });
  await summary.locator("[data-spend-details] > summary").click();
  await expect(summary.locator('[data-spend="metered"] dd')).toBeVisible();
  // I1-C1: each figure is /api/spend's own.
  const spend = await api(request, "GET", "/api/spend");
  expect(spend.total.meteredUsd > 0 && spend.total.atReservationUsd > 0 && spend.total.providerUsd > 0 && spend.unattributed.total.calls > 0, JSON.stringify(spend.total)).toBe(true);
  expect(spend.reported.usd > 0 && spend.modal?.estimatedUsd > 0, JSON.stringify({ reported: spend.reported, modal: spend.modal })).toBe(true);
  const usd = (x: number) => `$${x.toFixed(x !== 0 && Math.abs(x) < 0.01 ? 4 : 2)}`;
  await expect(summary.locator('[data-spend="metered"] dd')).toHaveText(usd(spend.total.meteredUsd));
  await expect(summary.locator("[data-spend-total]")).toContainText(`${usd(spend.total.meteredUsd)} metered`);
  await expect(summary.locator('[data-spend="atReservation"] dd')).toHaveText(usd(spend.total.atReservationUsd));
  await expect(summary.locator('[data-spend="provider"] dd')).toHaveText(usd(spend.total.providerUsd));
  await expect(summary.locator('[data-spend="reported"] dd')).toHaveText(usd(spend.reported.usd));
  await expect(summary.locator('[data-spend="unattributed"] dt')).toHaveText(`Unattributed (${spend.unattributed.total.calls} calls)`);
  await expect(summary.locator('[data-spend="unattributed"] dd')).toHaveText(usd(spend.unattributed.total.meteredUsd));
  // The fixture's card is in the API's per-card figures, with spend on it.
  await expect(summary.locator('[data-spend="estimated"] dd')).toHaveText(usd(spend.modal.estimatedUsd));
  // The fixture's card on screen: its spend against its ceiling, the API's figures.
  const fixtureCard = (spend.byApproval as { id: string; meteredUsd: number; maxUsd: number }[]).find((c) => c.id === fixture.card)!;
  expect(fixtureCard.meteredUsd > 0, JSON.stringify(spend.byApproval)).toBe(true);
  await expect(summary.locator(`[data-card="${fixture.card}"]`)).toContainText(`${usd(fixtureCard.meteredUsd)} of ${usd(fixtureCard.maxUsd)}`);

  // I1-C2, the page: the card's controls off without you, saying why.
  const row = page.locator(`[data-pending="${card.approval.id}"]`);
  await expect(row.getByRole("button", { name: "Approve" })).toBeDisabled();
  await expect(row.getByRole("button", { name: "Deny" })).toBeDisabled();
  await expect(page.getByTestId("authorize-why")).toContainText("needs you at the MROS window");

  // axe over the whole Overview, Spending's disclosure open.
  const { default: AxeBuilder } = await import("@axe-core/playwright");
  const results = await new AxeBuilder({ page }).include("[data-overview]").analyze();
  expect(results.violations.filter((v) => v.impact === "serious" || v.impact === "critical").map((v) => v.id)).toEqual([]);

  // With you at the window (the presence secret in the link, kept in memory only), the control acts.
  // A fresh load (a change of hash alone would keep the page and its memory as they were).
  await page.goto("about:blank");
  await page.goto(`${origin()}/overview${new URL(state().url).hash}&presence=${state().presence}`);
  const live = page.locator(`[data-pending="${card.approval.id}"]`);
  await expect(live.getByRole("button", { name: "Deny" })).toBeEnabled();
  await live.getByRole("button", { name: "Deny" }).click();
  await expect.poll(async () => ((await api(request, "GET", "/api/approvals")).approvals as { id: string; status: string }[]).find((a) => a.id === card.approval.id)?.status).toBe("denied");
});

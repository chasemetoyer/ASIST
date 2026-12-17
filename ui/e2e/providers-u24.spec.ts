// U2.4: Providers & Spending (docs/U2-4-PROVIDERS-AND-SPENDING.md §3), in WebKit on the throwaway MROS. At your
// store's volume: the newest 50 of your 62 cards (41 used, 7 denied, 2 expired, none waiting) and your three
// providers, two ready and one whose last check failed, from an intercepted read: A MOCK, said in each test's
// name. The ledger and the page's own words are the server's and the app's own.
import { test, expect, type Page } from "@playwright/test";
import { api, origin, state, tabTo } from "./helpers";

test.afterAll(async ({ request }) => {
  await api(request, "PUT", "/api/settings", { theme: "system", density: "compact", textScale: 100 });
});

async function yourVolume(page: Page) {
  await page.route((u) => u.pathname === "/api/providers", async (r) => {
    const response = await r.fetch();
    const json = await response.json();
    const now = Date.now();
    const card = (i: number, status: string) => ({
      id: `ap_${i.toString(16).padStart(32, "0")}`, kind: "compat-test", title: `Card ${i} (a mock)`, detail: "A mock.", subject: {}, estimate: {}, estimateUsd: 0.5, maxUsd: 1,
      status, requestedBy: "you", createdAt: now - i * 3_600_000, expiresAt: now + 86_400_000, decidedAt: now - i * 3_600_000, consumedAt: status === "consumed" ? now - i * 3_600_000 : null, spentUsd: status === "consumed" ? 0.4 : 0,
    });
    const approvals = Array.from({ length: 50 }, (_, i) => card(i + 1, i < 41 ? "consumed" : i < 48 ? "denied" : "expired"));
    const providers = json.providers.map((p: { id: string; credentials: { name: string }[] }, i: number) => ({
      ...p, credentials: p.credentials.map((c) => ({ ...c, stored: true })),
      lastCheck: { provider: p.id, checkedAt: now - (i + 1) * 3_600_000, ok: p.id !== "baseten", costUsd: 0 },
    }));
    await r.fulfill({ response, json: { ...json, approvals, providers } });
  });
}

/** What of the first screen sits outside it, the page not scrolled. */
async function outside(page: Page, selector: string): Promise<string[]> {
  return page.evaluate((sel) => [...document.querySelectorAll<HTMLElement>(sel)].flatMap((el) => {
    const r = el.getBoundingClientRect();
    return r.top >= 0 && r.bottom <= innerHeight && r.width > 0 ? [] : [`"${el.innerText.slice(0, 40)}" at ${Math.round(r.top)}–${Math.round(r.bottom)}`];
  }), selector);
}

for (const [width, textScale] of [[1280, 100], [1000, 90]] as const) {
  test(`the first screen at your volume: the title, the line of state, the approvals and their counts, with no scroll (${width} px, ${textScale}%; the cards and providers mocked)`, async ({ page, request }) => {
    await api(request, "PUT", "/api/settings", { theme: "light", density: "compact", textScale });
    await page.setViewportSize({ width, height: 800 });
    await yourVolume(page);
    await page.goto(state().url);
    await page.goto(`${origin()}/providers`);
    await expect(page.locator("[data-state-line]")).toContainText("No card waits for your decision.");
    await expect(page.locator('[data-approvals="used"] > summary')).toHaveText("Used: 41 cards");
    await expect(page.locator('[data-approvals="declined"] > summary')).toHaveText("Denied or expired: 9");
    await page.waitForTimeout(300);
    expect(await page.locator("[data-scroll-region]").evaluate((el) => el.scrollTop)).toBe(0);
    const out = [
      ...(await outside(page, "main h1, [data-state-line]")),
      ...(await outside(page, '[data-approvals="used"] > summary, [data-approvals="declined"] > summary')),
    ];
    expect(out, `${width} px, ${textScale}%`).toEqual([]);
  });
}

test("each provider's card says its state on its first line; one that needs you (its last check failed) is open, a ready one closed; the used cards open from the keyboard (the cards and providers mocked)", async ({ page }) => {
  await yourVolume(page);
  await page.goto(state().url);
  await page.goto(`${origin()}/providers`);
  await expect(page.locator('[data-provider-state="meta"]')).toContainText(/^Its key stored · its last check passed, /);
  await expect(page.locator('[data-provider-state="baseten"]')).toContainText("its last check failed");
  await expect(page.locator('[data-provider-details="baseten"]')).toHaveAttribute("open", "");
  await expect(page.locator('[data-provider-details="meta"]')).not.toHaveAttribute("open", "");
  // The used cards, from the keyboard.
  const used = page.locator('[data-approvals="used"]');
  await tabTo(page, used.locator("> summary"));
  await page.keyboard.press("Enter");
  await expect(used).toHaveAttribute("open", "");
  await expect(used.locator("[data-approval-row]")).toHaveCount(41);
  // The page's order: the approvals, then the ledger, then the providers.
  const order = await page.evaluate(() => ["Approvals", "Usage ledger", "Model APIs"].map((t) => [...document.querySelectorAll("h2, h3")].findIndex((h) => h.textContent === t)));
  expect(order[0], JSON.stringify(order)).toBeGreaterThanOrEqual(0);
  expect(order[0], JSON.stringify(order)).toBeLessThan(order[1]);
  expect(order[1], JSON.stringify(order)).toBeLessThan(order[2]);
});

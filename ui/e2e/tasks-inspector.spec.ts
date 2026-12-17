// U2.3: Tasks' inspector in three levels (docs/U2-3-TASKS-INSPECTOR.md §4), in WebKit on the throwaway MROS. At
// your store's volume: a scripted objective's root ticket, its detail enlarged in flight to your R3 root's shape
// (22 in its family, 15 effects, 200 events, a mandate of 38,113 characters, a continuation of 3,472): A MOCK, said
// in each test's name. Its status, history and ticket record are the server's own.
import { test, expect, type Page } from "@playwright/test";
import { api, origin, scripted, state, tabTo } from "./helpers";

const blockedScenario = { attempts: [{ report: { kind: "blocked", summary: "stuck", reason: "no data for this part" } }] };
let root = "";

test.beforeAll(async ({ request }) => {
  root = await scripted(request, "Inspector: your volume", blockedScenario, ["blocked"]);
});

test.afterAll(async ({ request }) => {
  await api(request, "PUT", "/api/settings", { theme: "system", density: "compact", textScale: 100 });
});

/** The detail, enlarged to your R3 root's shape. */
async function yourVolume(page: Page) {
  await page.route((u) => u.pathname === `/api/tickets/${root}`, async (r) => {
    const response = await r.fetch();
    const d = await response.json();
    const row = d.tree[0];
    const tree = Array.from({ length: 22 }, (_, i) => (i === 0 ? row : { ...row, ticket: { ...row.ticket, id: `tk_${String(i).padStart(32, "0")}`, parentId: row.ticket.id, title: `Family ticket ${i} (a mock)` }, status: i % 5 === 0 ? "blocked" : "done" }));
    const effects = Array.from({ length: 15 }, (_, i) => ({ id: `ef_${String(i).padStart(32, "0")}`, kind: "experiment", status: "done", facts: { why: `effect ${i + 1} (a mock)` } }));
    const events = Array.from({ length: 200 }, (_, i) => ({ id: `ev_${i}`, seq: i + 1, at: Date.now() - i * 60_000, kind: "ticket-status", payload: { status: "done" } }));
    const mandate = { ...(d.mandate ?? {}), text: "a mandate's text (a mock) ".repeat(1500).slice(0, 38_113) };
    const continuation = { note: "a continuation (a mock) ".repeat(150).slice(0, 3_472) };
    await r.fulfill({ response, json: { ...d, tree, effects, events, mandate, continuation } });
  });
}

/** What of the inspector's first screen sits outside it: the inspector not scrolled, each whole in its column and the window. */
async function outsideFirstScreen(page: Page): Promise<string[]> {
  return page.evaluate(() => {
    const box = document.querySelector<HTMLElement>("[data-inspector]")!;
    const b = box.getBoundingClientRect();
    const out: string[] = box.scrollTop === 0 ? [] : [`the inspector scrolled ${box.scrollTop}`];
    for (const el of box.querySelectorAll<HTMLElement>("h2, [data-status-line], [data-creator], [data-why]")) {
      const r = el.getBoundingClientRect();
      if (!(r.top >= b.top && r.bottom <= Math.min(b.bottom, innerHeight) && r.width > 0)) out.push(`${el.tagName} "${el.innerText.slice(0, 30)}" at ${Math.round(r.top)}–${Math.round(r.bottom)}`);
    }
    return out;
  });
}

for (const [width, textScale] of [[1280, 100], [1000, 90]] as const) {
  test(`the inspector's first screen at your volume: the title, the status line, who made it and why, with no scroll; the record closed (${width} px, ${textScale}%; the detail enlarged, a mock)`, async ({ page, request }) => {
    await api(request, "PUT", "/api/settings", { theme: "light", density: "compact", textScale });
    await page.setViewportSize({ width, height: 800 });
    await yourVolume(page);
    await page.goto(state().url);
    await page.goto(`${origin()}/tasks?open=${root}`);
    const inspector = page.getByRole("complementary", { name: "Ticket inspector" });
    await expect(inspector.locator("[data-why]").first()).toBeVisible();
    await expect(inspector.locator("[data-record]")).toHaveCount(10);
    for (const d of await inspector.locator("[data-record]").all()) await expect(d).not.toHaveAttribute("open", "");
    await page.waitForTimeout(300);
    expect(await outsideFirstScreen(page)).toEqual([]);
    // Its length, recorded beside the check above.
    const height = await inspector.evaluate((el) => el.scrollHeight);
    test.info().annotations.push({ type: "the inspector's height at your volume", description: `${height} px` });
  });
}

test("the details at your volume: why first, then reports, effects (5, the rest under All 15) and its family (8, the rest under All 22); each record section says what it holds and opens from the keyboard (the detail enlarged, a mock)", async ({ page }) => {
  await yourVolume(page);
  await page.goto(state().url);
  await page.goto(`${origin()}/tasks?open=${root}`);
  const inspector = page.getByRole("complementary", { name: "Ticket inspector" });
  await expect(inspector.locator("[data-why]").first()).toBeVisible();
  // The details in view, in their order.
  const order = await inspector.locator("section[data-field]").evaluateAll((ss) => ss.map((s) => s.getAttribute("data-field")));
  expect(order).toEqual(["history", "reports", "effects", "tree"]);
  const effects = inspector.locator('section[data-field="effects"]');
  await expect(effects.locator(":scope > ul > li")).toHaveCount(5);
  await expect(effects.locator('[data-more="effects"] > summary')).toHaveText("All 15 effects");
  const family = inspector.locator('section[data-field="tree"]');
  await expect(family.locator(":scope > ul > li")).toHaveCount(8);
  await expect(family.locator('[data-more="tree"] > summary')).toHaveText("All 22 in its family");
  // The record: what each holds, on its summary line.
  const size = (key: string) => inspector.locator(`[data-record="${key}"] [data-record-size]`);
  await expect(size("events")).toHaveText("· 200");
  await expect(size("mandate")).toHaveText("· present");
  await expect(size("subscriptions")).toHaveText(/· (none|\d+)/);
  // From the keyboard: the record's first section, and the rest of its family. The walk starts in the inspector, at
  // its Close button, so the length of the list beside it (other tests' tickets, in a full run) doesn't matter.
  const ticket = inspector.locator('[data-record="ticket"] > summary');
  await inspector.getByRole("button", { name: "Close" }).focus();
  await tabTo(page, ticket);
  await page.keyboard.press("Enter");
  await expect(inspector.locator('[data-record="ticket"]')).toHaveAttribute("open", "");
  await expect(inspector.locator('[data-field="ticket.id"]')).toBeVisible();
  await family.locator('[data-more="tree"] > summary').click();
  await expect(family.locator('[data-more="tree"] li')).toHaveCount(14);
});

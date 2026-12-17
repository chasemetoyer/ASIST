// I1.4: the Activity Timeline in WebKit (docs/I1-PLAN.md § I1.4; I1-T1, I1-T3, I1-D2, I1-D3, I1-D4):
// a scripted objective's history in both lanes, its inspector, axe, the stream dropped while
// something is written, no requests while nothing happens, and the first page at scale.
import { test, expect, type APIRequestContext } from "@playwright/test";
import AxeBuilder from "@axe-core/playwright";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { STATE } from "./global-setup";
import { forgetViews } from "./helpers";

// U1.6: the filters a test applies are kept in your layout; put back to none, so the next test isn't filtered.
test.afterEach(async ({ request }) => forgetViews(request));

const state = () => JSON.parse(readFileSync(STATE, "utf8")) as { url: string; data: string; presence: string };
const origin = () => new URL(state().url).origin;
const headers = (presence = false) => {
  const s = state();
  const h: Record<string, string> = { "x-mros-token": readFileSync(join(s.data, "api-token"), "utf8").trim(), "content-type": "application/json" };
  if (presence) h["x-mros-presence"] = s.presence;
  return h;
};
const api = async (request: APIRequestContext, method: "GET" | "POST", path: string, body?: unknown, presence = false) => {
  const r = await request.fetch(`${origin()}${path}`, { method, headers: headers(presence), data: body === undefined ? undefined : JSON.stringify(body) });
  expect(r.ok(), `${method} ${path}: ${r.status()} ${await r.text()}`).toBe(true);
  return r.json();
};

/** A scripted objective, approved as you, waited for until it is blocked. */
async function blockedObjective(request: APIRequestContext, title: string) {
  const scenario = { attempts: [{ steps: [{ emit: { type: "message", text: "I looked for the units file and found none." } }], report: { kind: "blocked", summary: "stuck", reason: "the units are missing" } }] };
  const asked = await api(request, "POST", "/api/objectives", { title, objective: `Test objective: ${title}`, runtime: "script", runtimeOptions: { scenario }, limits: { retryBaseSeconds: 1, maxAttempts: 1 } });
  const approved = await api(request, "POST", `/api/approvals/${asked.approval.id}/approve`, undefined, true);
  const id = approved.ticket.id as string;
  await expect.poll(async () => (await api(request, "GET", `/api/tickets/${id}`)).ticket.status, { timeout: 30_000 }).toBe("blocked");
  return id;
}

test("a scripted objective's history, complete and in order, in both lanes; its rows' facts; axe", async ({ page, request }) => {
  const id = await blockedObjective(request, "Timeline history");
  const logNow = async () => (await api(request, "GET", `/api/event-log?objective=${id}&limit=500`)).events as { seq: number; kind: string }[];
  await page.goto(state().url);
  await page.goto(`${origin()}/activity`);
  await page.getByLabel("Objective").fill(id);
  await page.getByRole("button", { name: "Apply" }).click();
  const list = page.getByRole("list", { name: "Activity, newest first" });
  const rows = list.getByRole("button");
  await expect(rows.first()).toBeVisible();
  // Every event of the objective, newest first, nothing missing: read by scrolling the virtual list.
  const seen = async () => {
    const out: number[] = [];
    await list.evaluate((el) => (el.scrollTop = 0));
    for (let i = 0; i < 50; i++) {
      for (const s of await rows.evaluateAll((els) => els.map((e) => Number(e.getAttribute("data-seq"))))) if (!out.includes(s)) out.push(s);
      const done = await list.evaluate((el) => el.scrollTop + el.clientHeight >= el.scrollHeight - 1);
      if (done) break;
      await list.evaluate((el) => (el.scrollTop += el.clientHeight / 2));
      await page.waitForTimeout(50);
    }
    return out.join(",");
  };
  // Compared with the log as it stands each time: an event can still land after the objective blocks.
  await expect.poll(async () => (await seen()) === (await logNow()).map((e) => e.seq).join(","), { timeout: 15_000 }).toBe(true);
  expect(await list.getByRole("listitem").first().getAttribute("aria-setsize")).toBe(String((await logNow()).length));
  await list.evaluate((el) => (el.scrollTop = 0));
  // Both lanes: MROS's record and the agent's own words.
  expect(await page.locator('[data-lane="mros"]').count()).toBeGreaterThan(0);
  const reported = page.locator('[data-lane="reported"]');
  await expect(reported.filter({ hasText: "I looked for the units file" })).toHaveCount(1);
  // The blocked status: MROS's row, its reason in the agent's words.
  const blocked = rows.filter({ hasText: "Ticket blocked: the units are missing" });
  await expect(blocked).toHaveCount(1);
  await expect(blocked.locator('[data-fact="agent-words"]')).toHaveText("The agent's words: reason");
  // Its inspector.
  await blocked.click();
  const inspector = page.getByRole("complementary", { name: "Event inspector" });
  await expect(inspector.getByText("Its facts")).toBeVisible();
  await expect(inspector.getByText("“reason” is the agent's words, though MROS wrote the row")).toBeVisible();
  await expect(inspector.getByText(id).first()).toBeVisible();
  // Accessibility: no serious or critical violation in the view.
  const results = await new AxeBuilder({ page }).include("main, section, aside").analyze();
  const bad = results.violations.filter((v) => v.impact === "serious" || v.impact === "critical");
  expect(bad.map((v) => `${v.id}: ${v.nodes.map((n) => n.target.join(" ")).join("; ")}`)).toEqual([]);
});

test("with nothing happening, the view makes no requests (10 s)", async ({ page }) => {
  await page.goto(state().url);
  await page.goto(`${origin()}/activity`);
  await expect(page.getByRole("heading", { name: "Activity" })).toBeVisible();
  await page.waitForTimeout(2_000);
  const asked: string[] = [];
  page.on("request", (r) => {
    if (r.resourceType() === "fetch" || r.resourceType() === "xhr") asked.push(r.url());
  });
  await page.waitForTimeout(10_000);
  expect(asked).toEqual([]);
});

test("the stream dropped: the view says stale since, catches up on reconnect, and the marker clears", async ({ page, request }) => {
  await page.goto(state().url);
  await page.goto(`${origin()}/activity`);
  await expect(page.getByRole("heading", { name: "Activity" })).toBeVisible();
  await page.waitForTimeout(1_000);
  // MROS ends the page's stream and refuses it for 4 s (a test-only hook): the page can't hear.
  await api(request, "POST", "/api/test/streams/drop", { ms: 4_000 });
  await expect(page.getByTestId("stale-marker")).toBeVisible({ timeout: 10_000 });
  await expect(page.getByTestId("stale-marker")).toContainText("Stale since");
  // Written while it can't hear: a card asked.
  const card = await api(request, "POST", "/api/approvals", { kind: "compat-test", provider: "meta", model: "muse-spark-1.3" });
  await expect(page.getByTestId("stale-marker")).toHaveCount(0, { timeout: 20_000 });
  await expect(page.getByRole("list", { name: "Activity, newest first" }).getByRole("button").filter({ hasText: "Card asked" }).first()).toBeVisible({ timeout: 10_000 });
  expect(card.approval.id).toBeTruthy();
});

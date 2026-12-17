// I1.0: the setup proven on an existing page: it renders in WebKit, responds to the keyboard, and
// axe-core runs on it. Today's pages predate U1's accessibility work, so their violations are
// listed here as a baseline, not failed on; I1's new views must have none serious or critical.
import { test, expect } from "@playwright/test";
import AxeBuilder from "@axe-core/playwright";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { STATE } from "./global-setup";

const url = () => process.env.MROS_E2E_URL ?? "";

test("the app renders in WebKit and axe-core runs on it", async ({ page }) => {
  await page.goto(url());
  // The home page moves on (to your last location, or Settings in a store with no chats): wait for
  // that, so keys land on a settled page.
  await page.waitForURL((u) => u.pathname !== "/");
  await expect(page.locator("body")).not.toBeEmpty();
  await expect(page.getByRole("navigation").first()).toBeVisible();
  // WebKit on macOS tabs through form fields only; Option-Tab reaches buttons and links too, as in
  // the app's window.
  await page.keyboard.press("Alt+Tab");
  expect(await page.evaluate(() => document.activeElement && document.activeElement !== document.body)).toBe(true);
  const results = await new AxeBuilder({ page }).analyze();
  const byImpact: Record<string, number> = {};
  for (const v of results.violations) byImpact[v.impact ?? "unknown"] = (byImpact[v.impact ?? "unknown"] ?? 0) + 1;
  test.info().annotations.push({ type: "axe baseline", description: JSON.stringify(byImpact) });
  console.log(`axe baseline on today's home page: ${JSON.stringify(byImpact)}`);
  expect(results.passes.length).toBeGreaterThan(0);
});

// I1.3b: the doorbell. When MROS rings after a write, the page reads the events after its newest
// seq (its catch-up), and never leaves the stale marker up while connected.
test("the page catches up from the event log when MROS rings", async ({ page, request }) => {
  const full = url();
  // The throwaway MROS's API token, from its own data folder (global-setup.ts).
  const state = JSON.parse(readFileSync(STATE, "utf8")) as { data: string };
  const token = readFileSync(join(state.data, "api-token"), "utf8").trim();
  const origin = new URL(full).origin;
  const asked: string[] = [];
  page.on("request", (r) => {
    const u = new URL(r.url());
    if (u.pathname === "/api/event-log") asked.push(u.search);
  });
  await page.goto(full);
  await page.waitForURL((u) => u.pathname !== "/");
  // Its baseline: the newest event, read once connected.
  await expect.poll(() => asked.some((s) => s.includes("limit=1")), { timeout: 10_000 }).toBe(true);
  const before = asked.length;
  const card = await request.post(`${origin}/api/approvals`, { headers: { "x-mros-token": token, "content-type": "application/json" }, data: { kind: "compat-test", provider: "meta", model: "muse-spark-1.3" } });
  expect(card.ok(), `${card.status()} ${await card.text()}`).toBe(true);
  await expect.poll(() => asked.slice(before).some((s) => s.includes("afterSeq=")), { timeout: 10_000 }).toBe(true);
  await expect(page.getByTestId("stale-marker")).toHaveCount(0);
});

// I1.11 (I1-P3): the WebKit tests' MROS is a throwaway: its data in a temporary folder of its own,
// its secrets in a file there (never the Keychain), and nowhere near your store.
test("the tests' MROS keeps its data and secrets in a temporary folder of its own", async () => {
  const { realpathSync, existsSync } = await import("node:fs");
  const { tmpdir, homedir } = await import("node:os");
  const { state } = await import("./helpers");
  const data = realpathSync(state().data);
  expect(data.startsWith(realpathSync(tmpdir()))).toBe(true);
  expect(data.includes("/mros-e2e-")).toBe(true);
  expect(existsSync(join(data, "secrets.json")), "its secrets in a file in its own folder").toBe(true);
  expect(data.startsWith(join(homedir(), "Library", "Application Support", "MROS"))).toBe(false);
});


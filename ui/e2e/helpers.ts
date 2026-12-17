// Helpers shared by the WebKit tests: the throwaway MROS's address, token and presence secret, and
// API calls made as you (I1.4–I1.9).
import { expect, type APIRequestContext } from "@playwright/test";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { STATE } from "./global-setup";

export const state = () => JSON.parse(readFileSync(STATE, "utf8")) as { url: string; data: string; presence: string };
export const origin = () => new URL(state().url).origin;

const headers = (presence = false) => {
  const s = state();
  const h: Record<string, string> = { "x-mros-token": readFileSync(join(s.data, "api-token"), "utf8").trim(), "content-type": "application/json" };
  if (presence) h["x-mros-presence"] = s.presence;
  return h;
};

/** A call to the throwaway MROS's API; `presence` makes it as you at the window. */
export async function api(request: APIRequestContext, method: "GET" | "POST" | "PUT" | "DELETE", path: string, body?: unknown, presence = false) {
  const r = await request.fetch(`${origin()}${path}`, { method, headers: headers(presence), data: body === undefined ? undefined : JSON.stringify(body) });
  expect(r.ok(), `${method} ${path}: ${r.status()} ${await r.text()}`).toBe(true);
  return r.json();
}

/** U1.6: your remembered filters and columns put back to none. The suite shares one MROS, and a filter
 *  applied in one test would otherwise be in force in the next. */
export async function forgetViews(request: APIRequestContext) {
  await api(request, "PUT", "/api/ui-state", { "filters:tasks": null, "filters:activity": null, "filters:memory": null, "filters:experiments": null, "columns:recent-calls": null });
}

/** A scripted objective, approved as you; waited for until its root reaches one of `until`. */
export async function scripted(request: APIRequestContext, title: string, scenario: unknown, until: string[]) {
  const asked = await api(request, "POST", "/api/objectives", { title, objective: `Test objective: ${title}`, runtime: "script", runtimeOptions: { scenario }, limits: { retryBaseSeconds: 1, maxAttempts: 1 } });
  const approved = await api(request, "POST", `/api/approvals/${asked.approval.id}/approve`, undefined, true);
  // Approved, but not started (the engine's error): say so, not a bare TypeError.
  expect(approved.ticket, `"${title}" approved but not started: ${JSON.stringify(approved)}`).toBeTruthy();
  const id = approved.ticket.id as string;
  await expect.poll(async () => until.includes((await api(request, "GET", `/api/tickets/${id}`)).ticket.status), { timeout: 30_000 }).toBe(true);
  return id;
}

/** Every value of `attr` in a virtual list, read by scrolling it. */
export async function readAll(list: import("@playwright/test").Locator, attr: string): Promise<string[]> {
  const out: string[] = [];
  await list.evaluate((el) => (el.scrollTop = 0));
  for (let i = 0; i < 100; i++) {
    for (const v of await list.locator(`[${attr}]`).evaluateAll((els, a) => els.map((e) => e.getAttribute(a) ?? ""), attr)) if (!out.includes(v)) out.push(v);
    if (await list.evaluate((el) => el.scrollTop + el.clientHeight >= el.scrollHeight - 1)) break;
    await list.evaluate((el) => (el.scrollTop += el.clientHeight / 2));
    await list.page().waitForTimeout(50);
  }
  await list.evaluate((el) => (el.scrollTop = 0));
  return out;
}

/** axe-core's serious and critical violations in the page's views. */
export async function seriousViolations(page: import("@playwright/test").Page): Promise<string[]> {
  const { default: AxeBuilder } = await import("@axe-core/playwright");
  const results = await new AxeBuilder({ page }).include("section, aside").analyze();
  return results.violations.filter((v) => v.impact === "serious" || v.impact === "critical").map((v) => `${v.id}: ${v.nodes.map((n) => n.target.join(" ")).join("; ")}`);
}

/** Requests the page makes over `ms` while nothing happens. */
export async function quietRequests(page: import("@playwright/test").Page, ms = 10_000): Promise<string[]> {
  await page.waitForTimeout(2_000);
  const asked: string[] = [];
  const on = (r: import("@playwright/test").Request) => {
    if (r.resourceType() === "fetch" || r.resourceType() === "xhr") asked.push(r.url());
  };
  page.on("request", on);
  await page.waitForTimeout(ms);
  page.off("request", on);
  return asked;
}

/** Presses Alt+Tab (WebKit reaches buttons and links with it, as the app's window does) until
 *  `target` holds the focus, at most `max` times; returns how many presses it took (I1-V1). */
export async function tabTo(page: import("@playwright/test").Page, target: import("@playwright/test").Locator, max = 120): Promise<number> {
  for (let i = 1; i <= max; i++) {
    await page.keyboard.press("Alt+Tab");
    if (await target.evaluate((el) => el === document.activeElement || el.contains(document.activeElement)).catch(() => false)) return i;
  }
  throw new Error(`the keyboard never reached ${target}`);
}

/** U2.4: opens Providers & Spending's recent calls (the ledger's disclosure), where a test reads their grid. */
export async function openRecentCalls(page: import("@playwright/test").Page) {
  const calls = page.locator("[data-ledger-calls]");
  if (!(await calls.evaluate((el) => (el as HTMLDetailsElement).open))) await calls.locator("> summary").click();
  await expect(page.getByRole("grid", { name: "Recent calls" })).toBeVisible();
}

/** Whether Alt+Tab carries the focus out of `container` within `max` presses: no keyboard trap. */
export async function leaves(page: import("@playwright/test").Page, container: import("@playwright/test").Locator, max = 120): Promise<boolean> {
  for (let i = 0; i < max; i++) {
    await page.keyboard.press("Alt+Tab");
    if (!(await container.evaluate((el) => el.contains(document.activeElement)).catch(() => false))) return true;
  }
  return false;
}

/** A profile set up as you, once: "already set up" (an earlier spec did it) is fine. */
export async function setUp(request: APIRequestContext, profile: string) {
  const r = await request.fetch(`${origin()}/api/agents/profiles/${profile}/setup`, { method: "POST", headers: headers(true) });
  expect(r.ok() || r.status() === 409, `setting up ${profile}: ${r.status()} ${await r.text()}`).toBe(true);
}


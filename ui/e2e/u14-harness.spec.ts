// U1.4, batch 3: Harness Evolution (docs/U1-4-VIEWS.md §3, §4), in WebKit on the throwaway MROS. Its
// run, canary, measure and adoption cards can't be made on the throwaway MROS without a paid run, so
// those tests add the cards (and a candidate) to the reads in flight: AGAINST AN INTERCEPTED READ, A
// MOCK, said in each name. Reject and the restyle run against the server's own data.
import { test, expect, type Page, type Route } from "@playwright/test";
import { api, origin, setUp, state } from "./helpers";

const AC45 = "This needs you at the MROS window: approving, denying, pausing or cancelling spends money or changes what runs, so the window's presence secret must be here. Open MROS from the app.";

test.afterEach(async ({ page }) => {
  await page.unrouteAll({ behavior: "ignoreErrors" });
});

async function open(page: Page, path: string) {
  await page.goto(state().url);
  await page.goto(`${origin()}${path}`);
}
async function openPresent(page: Page, path: string) {
  await page.goto("about:blank");
  await page.goto(`${origin()}${path}${new URL(state().url).hash}&presence=${state().presence}`);
}
const hex = (c: string) => c.repeat(32);
function card(id: string, kind: string, title: string, subject: Record<string, unknown>, maxUsd = 0) {
  const now = Date.now();
  return { id, kind, title, detail: `${title}: synthetic, a mock.`, subject, estimate: {}, estimateUsd: maxUsd, maxUsd, status: "pending", requestedBy: "user", createdAt: now, expiresAt: now + 86_400_000, decidedAt: null, consumedAt: null, spentUsd: 0 };
}
async function answer(page: Page, path: string, json: unknown, seen: string[]) {
  await page.route(`**${path}`, async (r) => {
    seen.push(`${r.request().method()} ${new URL(r.request().url()).pathname} ${r.request().postData() ?? ""}`);
    await r.fulfill({ json });
  });
}

/** The fixture's improvement request, answered with a synthetic detail: one adoptable candidate, and
 *  these approvals of its own (a mock). */
async function withImprovement(page: Page, request: import("@playwright/test").APIRequestContext, approvals: unknown[] = []) {
  await setUp(request, "novelty-analyst");
  const profile = await api(request, "GET", "/api/agents/profiles/novelty-analyst");
  const versionId = (profile.profile?.active?.version?.id ?? profile.active?.version?.id) as string;
  const f = await api(request, "POST", "/api/test/synthetic/harness-runs", { version: versionId, profile: "novelty-analyst" });
  const id = f.improvement as string;
  const candidate = { versionId: `hv_${hex("e")}`, name: "Candidate (a mock)", digest: hex("f"), runId: `run_${hex("1")}`, task: "t1", mode: "agg", stage: "s1", kind: "candidate", accepted: true, adopted: true, status: "evaluated", verified: true, builtOn: versionId, verdict: { ok: true, roles: ["prompt"] }, heldOut: [{ n: 4, meanPoints: 60, difference: 5, criteriaDifference: null, baselineVersionId: versionId }], adoptable: true };
  const now = Date.now();
  const detail = {
    improvement: { id, benchmark: "jobbench", profileId: "novelty-analyst", targetVersionId: versionId, createdAt: now, target: "Novelty Analyst baseline", editable: ["prompt"], status: "ended", runIds: [], spentUsd: 0, limitUsd: 5 },
    request: { benchmark: "jobbench", profileId: "novelty-analyst", targetVersionId: versionId, editable: ["prompt"], roles: {}, tasks: { development: ["t1"], heldOut: ["t2"] }, repeats: 1, k: 1, mode: "parallel", limits: { usd: 5, wallClockMinutes: 60 }, allowIncomplete: false, contributorOptIn: false },
    verified: true, profile: { id: "novelty-analyst", name: "Novelty Analyst" }, approvals, runs: [], candidates: [candidate], pause: "",
  };
  await page.route(`**/api/improvements/${id}`, (r: Route) => (r.request().method() === "GET" ? r.fulfill({ json: detail }) : r.continue()));
  return { id, candidate, versionId };
}

test("HE-129: an improvement's candidates find their pending adoption card in MROS's list; off without you, saying why, Decline too (as today); with you, Approve approves and then adopts, and Decline denies (against intercepted reads and answers, a mock)", async ({ page, request }) => {
  const { id, candidate } = await withImprovement(page, request);
  const c = card(`ap_${hex("a")}`, "harness-adoption", "Adopt a candidate", { profile: "novelty-analyst", version: candidate.versionId });
  await page.route("**/api/approvals", async (r) => {
    if (r.request().method() !== "GET") return r.continue();
    const response = await r.fetch();
    const json = await response.json();
    await r.fulfill({ response, json: { ...json, approvals: [c, ...json.approvals] } });
  });
  await open(page, "/harness");
  const row = page.locator(`[data-adoption-card="${c.id}"]`);
  const approve = row.getByRole("button", { name: "Approve and adopt" });
  await expect(approve).toBeDisabled();
  await expect(row.locator("[data-why-presence]")).toHaveText(AC45);
  await expect(row.getByRole("button", { name: "Decline" })).toBeDisabled();
  await expect(page.getByRole("button", { name: "Ask to adopt into Novelty Analyst" })).toBeDisabled();
  const seen: string[] = [];
  await answer(page, `/api/approvals/${c.id}/approve`, { approval: { ...c, status: "approved" } }, seen);
  await page.route(`**/api/improvements/${id}/adopt`, async (r) => {
    seen.push(`${r.request().method()} ${new URL(r.request().url()).pathname} ${r.request().postData() ?? ""}`);
    await r.fulfill({ json: { adoption: {} } });
  });
  await openPresent(page, "/harness");
  await page.locator(`[data-adoption-card="${c.id}"]`).getByRole("button", { name: "Approve and adopt" }).click();
  await expect.poll(() => seen.length).toBe(2);
  expect(seen[0]).toBe(`POST /api/approvals/${c.id}/approve `);
  expect(JSON.parse(seen[1].split(" ").slice(2).join(" "))).toEqual({ versionId: candidate.versionId, approvalId: c.id });
  // HE-131 with you: Decline is on, and denies the card.
  const denied: string[] = [];
  await answer(page, `/api/approvals/${c.id}/deny`, { approval: { ...c, status: "denied" } }, denied);
  await openPresent(page, "/harness");
  const decline = page.locator(`[data-adoption-card="${c.id}"]`).getByRole("button", { name: "Decline" });
  await expect(decline).toBeEnabled();
  await decline.click();
  await expect.poll(() => denied).toEqual([`POST /api/approvals/${c.id}/deny `]);
});

test("HE-116: an improvement's run approval is on the shared card, with no Decline, as today; off without you, saying why; with you, Approve approves (against intercepted reads and answers, a mock)", async ({ page, request }) => {
  const run = card(`ap_${hex("b")}`, "improvement-run", "Run the improvement", { improvement: { id: "imp" } }, 2.5);
  await withImprovement(page, request, [run]);
  await open(page, "/harness");
  const row = page.locator(`[data-run-card="${run.id}"]`);
  await expect(row.getByRole("button", { name: "Approve its run ($2.50)" })).toBeDisabled();
  await expect(row.locator("[data-why-presence]")).toHaveText(AC45);
  await expect(row.getByRole("button", { name: "Decline" })).toHaveCount(0);
  const seen: string[] = [];
  await answer(page, `/api/approvals/${run.id}/approve`, { approval: { ...run, status: "approved" } }, seen);
  await openPresent(page, "/harness");
  await page.locator(`[data-run-card="${run.id}"]`).getByRole("button", { name: "Approve its run ($2.50)" }).click();
  await expect.poll(() => seen).toEqual([`POST /api/approvals/${run.id}/approve `]);
});

test("HE-65 and HE-42: the canary's and the measured rollout's approvals are on the shared card, with no Decline, as today; off without you, saying why; with you, each Approve approves its own card (against an intercepted list and answers, a mock)", async ({ page }) => {
  const canary = card(`ap_${hex("c")}`, "judge-canary", "Run the canary", {}, 0.4);
  const measure = card(`ap_${hex("d")}`, "harness2-measure", "Measure a rollout", {}, 1.25);
  await page.route("**/api/providers", async (r) => {
    const response = await r.fetch();
    const json = await response.json();
    await r.fulfill({ response, json: { ...json, approvals: [canary, measure, ...(json.approvals ?? [])] } });
  });
  await open(page, "/harness");
  const cards = [["data-canary-card", canary, "Approve $0.40"], ["data-measure-card", measure, "Approve $1.25"]] as const;
  for (const [hook, c, label] of cards) {
    const row = page.locator(`[${hook}="${c.id}"]`);
    await expect(row.getByRole("button", { name: label })).toBeDisabled();
    await expect(row.locator("[data-why-presence]")).toHaveText(AC45);
    await expect(row.getByRole("button", { name: "Decline" })).toHaveCount(0);
  }
  // With you: each Approve approves its own card.
  const seen: string[] = [];
  for (const [, c] of cards) await answer(page, `/api/approvals/${c.id}/approve`, { approval: { ...c, status: "approved" } }, seen);
  await openPresent(page, "/harness");
  for (const [i, [hook, c, label]] of cards.entries()) {
    await page.locator(`[${hook}="${c.id}"]`).getByRole("button", { name: label }).click();
    await expect.poll(() => seen.length, label).toBe(i + 1);
    expect(seen[i]).toBe(`POST /api/approvals/${c.id}/approve `);
  }
});

test("HE-178: without you, Reject this version is off and points to why (a real version)", async ({ page, request }) => {
  await setUp(request, "novelty-analyst");
  const profile = await api(request, "GET", "/api/agents/profiles/novelty-analyst");
  const versionId = (profile.profile?.active?.version?.id ?? profile.active?.version?.id) as string;
  const version = await api(request, "GET", `/api/harness-versions/${versionId}`);
  await open(page, "/harness");
  await page.getByRole("button").filter({ hasText: version.version.name }).first().click();
  const reject = page.getByRole("button", { name: "Reject this version" });
  await expect(reject).toBeDisabled();
  await expect(page.locator(`[id="${await reject.getAttribute("aria-describedby")}"]`)).toHaveText(AC45);
});

test("Harness Evolution, restyled: a diff's lines in the text color, an added one marked by a gutter bar in the done color (ink) where an unchanged one has none; axe in both themes with a version open (real)", async ({ page, request }) => {
  await setUp(request, "novelty-analyst");
  const profile = await api(request, "GET", "/api/agents/profiles/novelty-analyst");
  const versionId = (profile.profile?.active?.version?.id ?? profile.active?.version?.id) as string;
  const version = await api(request, "GET", `/api/harness-versions/${versionId}`);
  for (const theme of ["light", "dark"] as const) {
    await api(request, "PUT", "/api/settings", { theme });
    await open(page, "/harness");
    await page.getByRole("button").filter({ hasText: version.version.name }).first().click();
    const added = page.locator('[data-diff="added"]').first();
    await expect(added).toBeVisible();
    const colors = await page.evaluate(() => {
      const probe = document.createElement("span");
      document.body.appendChild(probe);
      const resolve = (v: string) => { probe.style.color = `var(${v})`; return getComputedStyle(probe).color; };
      const out = { texts: ["--text-1", "--text-2", "--text-3"].map(resolve), done: resolve("--status-done") };
      probe.remove();
      return out;
    });
    expect(colors.texts).toContain(await added.evaluate((el) => getComputedStyle(el).color));
    // The theme's green is the done color, which Design A draws in ink.
    await expect(added).toHaveCSS("border-left-color", colors.done);
    const same = page.locator('[data-diff="same"]').first();
    await expect(same).toHaveCSS("border-left-color", "rgba(0, 0, 0, 0)");
    // Nothing runs off the page sideways (the improvement form's long task ids once did): no box that
    // scrolls sideways is wider than its view, code blocks apart, which scroll by design.
    const sideways = await page.evaluate(() => [...document.querySelectorAll<HTMLElement>("main, main *")]
      .filter((el) => el.tagName !== "PRE" && /(auto|scroll)/.test(getComputedStyle(el).overflowX) && el.scrollWidth > el.clientWidth + 1)
      .map((el) => `${el.tagName}.${String(el.className).slice(0, 50)} ${el.scrollWidth}/${el.clientWidth}`));
    expect(sideways, theme).toEqual([]);
    const { default: AxeBuilder } = await import("@axe-core/playwright");
    const r = await new AxeBuilder({ page }).analyze();
    expect(r.violations.filter((v) => v.impact === "serious" || v.impact === "critical").map((v) => `${v.id}: ${v.nodes.map((n) => n.target.join(" ")).join("; ")}`), theme).toEqual([]);
  }
  await api(request, "PUT", "/api/settings", { theme: "system" });
});

// U1.4, batch 2: the Agent Control Center (docs/U1-4-VIEWS.md §3, §4 and its addendum), in WebKit on
// the throwaway MROS. Where a test needs a card or a state the throwaway MROS can't make (an adoption
// card, a research choice, a chat's turn, a stagnation proposal, a capped list), it answers that read
// itself: AGAINST AN INTERCEPTED READ, A MOCK, said in its name. The objective card, the mandate line,
// the blocked tickets and the panels' parameters run against the server's own data.
import { test, expect, type Page, type Route } from "@playwright/test";
import { api, forgetViews, origin, scripted, setUp, state } from "./helpers";

// U1.6: the filters a test applies are kept in your layout; put back to none, so the next test isn't filtered.
test.afterEach(async ({ request }) => forgetViews(request));

const AC45 = "This needs you at the MROS window: approving, denying, pausing or cancelling spends money or changes what runs, so the window's presence secret must be here. Open MROS from the app.";
const blockedScenario = { attempts: [{ report: { kind: "blocked", summary: "stuck", reason: "no data for this part" } }] };

// A route that fetches the real read (`r.fetch()`) can still be running when a test ends, while its
// page keeps polling; its response is then disposed and the handler's error was reported as the
// test's failure (seen 2026-11-07 in full runs). Each test's routes are removed at its end, and a
// handler still in flight is ignored.
test.afterEach(async ({ page }) => {
  await page.unrouteAll({ behavior: "ignoreErrors" });
});

async function open(page: Page, path: string) {
  await page.goto(state().url);
  await page.goto(`${origin()}${path}`);
}
/** As you at the window: the presence secret in the link, on a fresh load. */
async function openPresent(page: Page, path: string) {
  await page.goto("about:blank");
  await page.goto(`${origin()}${path}${new URL(state().url).hash}&presence=${state().presence}`);
}
const hex = (c: string) => c.repeat(32);
function card(id: string, kind: string, title: string, subject: Record<string, unknown>, status = "pending") {
  const now = Date.now();
  return { id, kind, title, detail: `${title}: synthetic, a mock.`, subject, estimate: {}, estimateUsd: 0, maxUsd: 0, status, requestedBy: "user", createdAt: now, expiresAt: now + 86_400_000, decidedAt: null, consumedAt: null, spentUsd: 0 };
}
/** The approvals list, with these cards added in flight (a mock). */
async function withCards(page: Page, extra: unknown[], replace = false) {
  await page.route("**/api/approvals", async (r: Route) => {
    if (r.request().method() !== "GET") return r.continue();
    const response = await r.fetch();
    const json = await response.json();
    json.approvals = replace ? extra : [...extra, ...json.approvals];
    await r.fulfill({ response, json });
  });
}
/** Each request the page sends to a path, recorded and answered (a mock). */
async function answer(page: Page, path: string, json: unknown, seen: string[]) {
  await page.route(`**${path}`, async (r) => {
    seen.push(`${r.request().method()} ${new URL(r.request().url()).pathname} ${r.request().postData() ?? ""}`);
    await r.fulfill({ json });
  });
}

test("Your decisions (At a glance's until U2.1, now the Overview's): a card applied on its own page says where instead of Approve; the rest approve through approveApplied, which says when the engine couldn't apply one (against an intercepted list, a mock)", async ({ page, request }) => {
  await setUp(request, "novelty-analyst");
  const real = (await api(request, "POST", "/api/approvals", { kind: "compat-test", provider: "meta", model: "muse-spark-1.3" })).approval;
  const root = `tk_${hex("d")}`;
  const extra = [
    card(`ap_${hex("1")}`, "harness-adoption", "Adopt a version", { profile: "novelty-analyst", version: "hv_x" }),
    card(`ap_${hex("2")}`, "harness-rollback", "Roll back", { profile: "novelty-analyst" }),
    card(`ap_${hex("3")}`, "research-choice", "Choose a question", { objective: root }),
    card(`ap_${hex("4")}`, "agent-turn", "A chat's turn", { profile: "novelty-analyst" }),
  ];
  await withCards(page, extra);
  await page.route(`**/api/approvals/${real.id}/approve`, (r) => r.fulfill({ json: { approval: { ...real, status: "approved" }, engineError: "the engine couldn't apply it (a mock)" } }));
  await openPresent(page, "/overview");
  const expected: [string, string, string][] = [
    [extra[0].id, "Approve and adopt it on its profile", "/agents?profile=novelty-analyst"],
    [extra[1].id, "Approve and roll back on its profile", "/agents?profile=novelty-analyst"],
    [extra[2].id, "Choose its question in its research view", `/agents?ticket=${root}`],
    [extra[3].id, "Approved only in the chat that asked for it, as it sends the turn", ""],
  ];
  for (const [id, words, to] of expected) {
    const row = page.locator(`[data-pending="${id}"]`);
    await expect(row).toBeVisible();
    await expect(row.getByRole("button", { name: "Approve", exact: true })).toHaveCount(0);
    await expect(row.locator("[data-applied-at]")).toHaveText(words);
    await expect(row.locator("[data-applied-at]")).toHaveAttribute("data-applied-at", to);
    await expect(row.getByRole("button", { name: "Deny" })).toBeEnabled();
  }
  // A card approved here keeps its Approve, now through approveApplied.
  await page.locator(`[data-pending="${real.id}"]`).getByRole("button", { name: "Approve", exact: true }).click();
  await expect(page.getByRole("group", { name: "Requires your authorization" }).getByRole("alert")).toHaveText("Approved, but not applied: the engine couldn't apply it (a mock)");
  // The profile's link opens its panel, where the card is (§4's addendum); the address is then plain.
  await page.locator(`[data-pending="${extra[0].id}"] [data-applied-at]`).click();
  await expect(page.locator('[data-profile-panel="novelty-analyst"]')).toBeVisible();
  await expect(page.locator(`[data-profile-card="${extra[0].id}"]`)).toBeVisible();
  await expect.poll(() => new URL(page.url()).search).toBe("");
  await api(request, "POST", `/api/approvals/${real.id}/deny`, undefined, true);
});

test("?ticket=<id> opens that objective's panel, where a research choice's link lands; the address is then plain", async ({ page, request }) => {
  const root = await scripted(request, "Ticket parameter", blockedScenario, ["blocked"]);
  await open(page, `/agents?ticket=${root}`);
  await expect(page.locator(`[data-ticket-panel="${root}"]`)).toBeVisible();
  await expect.poll(() => new URL(page.url()).search).toBe("");
});

test("Needs you (the Overview's since U2.1): several blocked tickets open Tasks filtered to blocked; one opens its inspector (that count of one intercepted, a mock; the ticket real)", async ({ page, request }) => {
  await scripted(request, "Blocked, one", blockedScenario, ["blocked"]);
  await scripted(request, "Blocked, two", blockedScenario, ["blocked"]);
  const listed = await api(request, "GET", "/api/tickets?all=1&status=blocked&limit=1");
  expect(listed.count).toBeGreaterThanOrEqual(2);
  await open(page, "/overview");
  await page.getByRole("button", { name: `${listed.count} blocked tickets` }).click();
  await expect(page).toHaveURL(/\/tasks$/);
  await expect(page.getByRole("combobox", { name: "Status" })).toHaveValue("blocked");
  // One: the count changed to one in flight; the ticket is the server's.
  const first = listed.tickets[0].ticket.id as string;
  await page.route((u) => u.pathname === "/api/tickets" && u.searchParams.get("status") === "blocked" && u.searchParams.get("limit") === "1", async (r) => {
    const response = await r.fetch();
    const json = await response.json();
    await r.fulfill({ response, json: { ...json, count: 1, tickets: json.tickets.slice(0, 1) } });
  });
  await open(page, "/overview");
  await page.getByRole("button", { name: "1 blocked ticket", exact: true }).click();
  await expect(page).toHaveURL(/\/tasks$/);
  await expect(page.getByRole("complementary", { name: "Ticket inspector" }).locator('[data-field="ticket.id"]')).toContainText(first);
});

test("AC-28: an open stagnation proposal is counted on its profile in the Overview's Needs you, and opens its panel (the proposals intercepted, a mock)", async ({ page, request }) => {
  await setUp(request, "novelty-analyst");
  const now = Date.now();
  const proposal = { id: `sp_${hex("5")}`, rule: "process", key: "timeouts", generation: 1, profile: "novelty-analyst", harnessVersion: "hv_x", runtime: "script", says: "Three turns timed out: synthetic, a mock.", tickets: 3, evidence: [], cost: null, notCounted: [], createdAt: now };
  await page.route("**/api/agents/profiles/novelty-analyst/proposals", (r) => r.fulfill({ json: { profile: "novelty-analyst", proposals: [{ proposal, status: "open", dismissedAt: null }], thresholds: {}, notCounted: [] } }));
  await open(page, "/overview");
  const link = page.getByRole("button", { name: /^1 stagnation proposal open: / });
  await expect(link).toBeVisible();
  await link.click();
  const panel = page.locator('[data-profile-panel="novelty-analyst"]');
  await expect(panel).toBeVisible();
  await expect(panel).toContainText("Three turns timed out: synthetic, a mock.");
});

test("A profile's panel finds its own pending card: off without you, saying why, Decline on; with you, Approve approves and then adopts (against an intercepted list and answers, a mock)", async ({ page, request }) => {
  await setUp(request, "novelty-analyst");
  const c = card(`ap_${hex("6")}`, "harness-adoption", "Adopt a version", { profile: "novelty-analyst", version: "hv_x" });
  await withCards(page, [c]);
  await open(page, "/agents?profile=novelty-analyst");
  const row = page.locator(`[data-profile-card="${c.id}"]`);
  const approve = row.getByRole("button", { name: "Approve and adopt" });
  await expect(approve).toBeDisabled();
  const why = await approve.getAttribute("aria-describedby");
  await expect(page.locator(`[id="${why}"]`)).toHaveText(AC45);
  await expect(row.getByRole("button", { name: "Decline" })).toBeEnabled();
  // With you: its Approve approves, then adopts under it.
  const seen: string[] = [];
  await answer(page, `/api/approvals/${c.id}/approve`, { approval: { ...c, status: "approved" } }, seen);
  await answer(page, "/api/agents/profiles/novelty-analyst/adopt", { adoption: {} }, seen);
  await openPresent(page, "/agents?profile=novelty-analyst");
  await page.locator(`[data-profile-card="${c.id}"]`).getByRole("button", { name: "Approve and adopt" }).click();
  await expect.poll(() => seen.length).toBe(2);
  expect(seen[0]).toBe(`POST /api/approvals/${c.id}/approve `);
  expect(seen[1]).toBe(`POST /api/agents/profiles/novelty-analyst/adopt {"approvalId":"${c.id}"}`);
});

test("The objective form's card, real: without you Approve is off and says why while Decline works; with you, Approve and start starts it", async ({ page, request }) => {
  void request;
  const ask = async (title: string) => {
    await page.getByRole("button", { name: "New objective" }).click();
    await page.getByLabel("Title", { exact: true }).fill(title);
    await page.getByLabel("Objective", { exact: true }).fill(`Test objective: ${title}`);
    // The scripted runtime only: never a real one.
    await page.getByLabel("Runtime", { exact: true }).selectOption("script");
    await expect(page.getByLabel("Runtime", { exact: true })).toHaveValue("script");
    await page.getByLabel("Scenario", { exact: true }).fill(JSON.stringify(blockedScenario));
    await page.getByRole("button", { name: "Ask for approval" }).click();
    return page.locator("[data-objective-card]");
  };
  await open(page, "/agents");
  let row = await ask("Objective card, declined");
  await expect(row.getByRole("button", { name: "Approve and start" })).toBeDisabled();
  await expect(row.locator("[data-why-presence]")).toHaveText(AC45);
  await row.getByRole("button", { name: "Decline" }).click();
  await expect(row).toHaveCount(0);
  await openPresent(page, "/agents");
  row = await ask("Objective card, started");
  await row.getByRole("button", { name: "Approve and start" }).click();
  await expect(page.locator("[data-ticket-panel]")).toContainText("Objective card, started");
});

test("AC-173 and AC-194: the mandate line says its effects in words, the literature cap and its expiry (a real objective), and the judge's share (that one figure added to the read in flight, a mock: the server allows a share only with a rubric check, which needs a judge model)", async ({ page, request }) => {
  const asked = await api(request, "POST", "/api/objectives", { title: "Mandate in words", objective: "Test objective: the mandate in words", runtime: "script", runtimeOptions: { scenario: blockedScenario }, effects: ["wake", "literature:openalex"], limits: { retryBaseSeconds: 1, maxAttempts: 1, literatureQueries: 40 } });
  const id = (await api(request, "POST", `/api/approvals/${asked.approval.id}/approve`, undefined, true)).ticket.id as string;
  await open(page, `/agents?ticket=${id}`);
  const line = page.locator(`[data-ticket-panel="${id}"] [data-mandate]`);
  await expect(line).toContainText("may also schedule its own wakeups; search OpenAlex");
  await expect(line).toContainText("up to 40 literature queries in all");
  await expect(line).toContainText(/ · expires in \d+ (min|h|days)/);
  await expect(line).not.toContainText("literature:openalex");
  await expect(line).not.toContainText("judge's share");
  await page.route(`**/api/tickets/${id}`, async (r) => {
    const response = await r.fetch();
    const json = await response.json();
    json.mandate.mandate.body.limits.judgeUsd = 0.5;
    await r.fulfill({ response, json });
  });
  await open(page, `/agents?ticket=${id}`);
  await expect(line).toContainText("the judge's share up to $0.50, metered");
});

test("The ticket panel's three cards: off without you, saying why, Decline on; with you, each Approve sends its approval (against an intercepted list and answers, a mock)", async ({ page, request }) => {
  const root = await scripted(request, "Ticket cards", blockedScenario, ["blocked"]);
  const cards = [
    { ...card(`ap_${hex("7")}`, "mandate-extension", "Extend its mandate", { objective: root }), label: "Approve and extend it", hook: "data-extension-card" },
    { ...card(`ap_${hex("8")}`, "objective-amendment", "Move it", { objective: root }), label: "Approve and move it", hook: "data-amendment-card" },
    { ...card(`ap_${hex("9")}`, "ticket-followup", "A follow-up", { ticket: root }), label: "Approve this follow-up", hook: "data-proposal-card" },
  ];
  await withCards(page, cards);
  await open(page, `/agents?ticket=${root}`);
  for (const c of cards) {
    const row = page.locator(`[${c.hook}="${c.id}"]`);
    const approve = row.getByRole("button", { name: c.label });
    await expect(approve).toBeDisabled();
    await expect(page.locator(`[id="${await approve.getAttribute("aria-describedby")}"]`)).toHaveText(AC45);
    await expect(row.getByRole("button", { name: "Decline" })).toBeEnabled();
  }
  const seen: string[] = [];
  for (const c of cards) await answer(page, `/api/approvals/${c.id}/approve`, { approval: { ...c, status: "approved" } }, seen);
  await openPresent(page, `/agents?ticket=${root}`);
  // One at a time: the extension's and the amendment's cards share one request in flight (amend).
  for (const [i, c] of cards.entries()) {
    await page.locator(`[${c.hook}="${c.id}"]`).getByRole("button", { name: c.label }).click();
    await expect.poll(() => seen.length, c.label).toBe(i + 1);
  }
  expect(seen.map((x) => x.split(" ")[1]).sort()).toEqual(cards.map((c) => `/api/approvals/${c.id}/approve`).sort());
});

test("AC-217: a rubric's verdicts are labelled a model's judgment (the ticket's report intercepted, a mock)", async ({ page, request }) => {
  const root = await scripted(request, "Rubric label", blockedScenario, ["blocked"]);
  await page.route(`**/api/tickets/${root}`, async (r) => {
    const response = await r.fetch();
    const json = await response.json();
    const rubric = { kind: "rubric", by: "mandate", result: "failed", passed: false, items: [{ item: "It compares its result against the baseline", passed: false, reason: "no baseline: synthetic, a mock" }] };
    for (const rep of json.reports ?? []) rep.body = { ...rep.body, checks: [...(rep.body.checks ?? []), rubric] };
    await r.fulfill({ response, json });
  });
  await open(page, `/agents?ticket=${root}`);
  const panel = page.locator(`[data-ticket-panel="${root}"]`);
  await expect(panel.locator("[data-rubric-label]")).toHaveText("The judge model's verdicts: a model's judgment, not MROS's verification.");
  await expect(panel).toContainText("unmet: “It compares its result against the baseline” — no baseline: synthetic, a mock");
});

test("AC-124 and AC-123: New objective says the runtimes are loading; with none ready, each says why (the engine's read slowed, then answered, a mock)", async ({ page }) => {
  await page.route("**/api/engine", async (r) => { await new Promise((ok) => setTimeout(ok, 1500)); await r.continue(); });
  await open(page, "/agents");
  await expect(page.getByText("Loading the runtimes…")).toBeVisible();
  await expect(page.getByRole("button", { name: "New objective" })).toBeDisabled();
  await expect(page.getByRole("button", { name: "New objective" })).toBeEnabled({ timeout: 10_000 });
  await page.unroute("**/api/engine");
  await page.route("**/api/engine", async (r) => {
    const response = await r.fetch();
    const json = await response.json();
    json.runtimes = json.runtimes.map((x: { detected: Record<string, unknown> }) => ({ ...x, detected: { ...x.detected, available: false, note: "not found on this Mac (a mock)" } }));
    await r.fulfill({ response, json });
  });
  await open(page, "/agents");
  const none = page.locator("[data-no-runtime]");
  await expect(none).toContainText("No runtime can take tasks: none of the engine's runtimes is ready on this Mac.");
  await expect(none.locator("li").first()).toContainText("not found on this Mac (a mock)");
  await expect(page.getByText("arrive as runtimes in S2")).toHaveCount(0);
});

test("Each capped list says what it shows: the objectives, the cards by spend, the approvals, the notices and a ticket's history (each read intercepted, a mock)", async ({ page, request }) => {
  const root = await scripted(request, "Capped history", blockedScenario, ["blocked"]);
  await page.route("**/api/spend", async (r) => {
    const response = await r.fetch();
    const json = await response.json();
    json.byApproval = Array.from({ length: 8 }, (_, i) => ({ id: `ap_${String(i).repeat(32)}`, kind: "compat-test", title: `Card ${i}`, maxUsd: 1, meteredUsd: 0.1 * (8 - i), calls: 1 }));
    await r.fulfill({ response, json });
  });
  await withCards(page, Array.from({ length: 100 }, (_, i) => card(`ap_${i.toString(16).padStart(32, "0")}`, "compat-test", `Old card ${i}`, {}, "approved")), true);
  await page.route((u) => u.pathname === "/api/event-log" && u.searchParams.get("kind") === "engine-notice", (r) => r.fulfill({ json: { events: Array.from({ length: 20 }, (_, i) => ({ id: `ev_${i}`, at: Date.now() - i * 1000, ticketId: null, payload: { reason: `Notice ${i} (a mock)` } })), next: null } }));
  await page.route(`**/api/tickets/${root}`, async (r) => {
    const response = await r.fetch();
    const json = await response.json();
    const h = json.history[0];
    json.history = Array.from({ length: 14 }, (_, i) => ({ ...h, status: { ...h.status, id: `${h.status.id}_${i}`, at: h.status.at + i } }));
    await r.fulfill({ response, json });
  });
  await page.route((u) => u.pathname === "/api/tickets" && u.search === "", async (r) => {
    const response = await r.fetch();
    const json = await response.json();
    const o = json.objectives[0];
    json.objectives = Array.from({ length: 200 }, (_, i) => ({ ...o, ticket: { ...o.ticket, id: `${o.ticket.id.slice(0, -4)}${i.toString(16).padStart(4, "0")}`, title: `Objective ${i} (a mock)` } }));
    await r.fulfill({ response, json });
  });
  await open(page, `/agents?ticket=${root}`);
  await expect(page.locator('[data-capped="objectives"]')).toHaveText("The newest 200 objectives. Tasks lists every ticket.");
  await expect(page.locator('[data-capped="notices"]')).toHaveText("The newest 8 of 20 or more.");
  await expect(page.locator('[data-capped="history"]')).toHaveText("Its last 12 statuses of 14; Tasks shows them all.");
  // U2.1: the cards by spend and the approvals moved with "At a glance" to the Overview; the cards' note is in Spending's disclosure.
  await open(page, "/overview");
  await page.getByRole("region", { name: "Spending" }).locator("[data-spend-details] > summary").click();
  await expect(page.locator('[data-capped="cards"]')).toHaveText("The 6 most spent of 8 cards.");
  await expect(page.locator('[data-capped="approvals"]')).toHaveText("Among the newest 100 cards only: older ones aren't listed here.");
});

test("AC-21: without you at the window, each region with buttons that need you says why, once, and those buttons point to it (real)", async ({ page, request }) => {
  const root = await scripted(request, "Presence reasons", blockedScenario, ["blocked"]);
  await open(page, `/agents?ticket=${root}`);
  const panel = page.locator(`[data-ticket-panel="${root}"]`);
  await expect(panel.locator("[data-why-presence]")).toHaveCount(1);
  await expect(panel.locator("[data-why-presence]")).toHaveText(AC45);
  const whyId = await panel.locator("[data-why-presence]").getAttribute("id");
  const controls = panel.locator("button[aria-describedby]");
  expect(await controls.count()).toBeGreaterThan(0);
  for (const b of await controls.all()) {
    await expect(b).toBeDisabled();
    await expect(b).toHaveAttribute("aria-describedby", whyId!);
  }
  for (const name of ["Import from OpenResearch", "Import again", "Save"]) {
    const b = page.getByRole("button", { name, exact: true });
    if (!(await b.count())) continue;
    const id = await b.getAttribute("aria-describedby");
    await expect(page.locator(`[id="${id}"]`)).toHaveText(AC45);
  }
});

test("The Agent Control Center, restyled: axe in both themes with a profile's panel and an objective's panel open; a run's history as state chips; the runtimes an index table (real)", async ({ page, request }) => {
  await setUp(request, "novelty-analyst");
  const root = await scripted(request, "Restyled panels", blockedScenario, ["blocked"]);
  for (const theme of ["light", "dark"] as const) {
    await api(request, "PUT", "/api/settings", { theme });
    await open(page, `/agents?profile=novelty-analyst&ticket=${root}`);
    await expect(page.locator('[data-profile-panel="novelty-analyst"]')).toBeVisible();
    const panel = page.locator(`[data-ticket-panel="${root}"]`);
    await expect(panel).toBeVisible();
    await expect(panel.locator('[data-verified] [data-state="blocked"] svg')).toHaveCount(1);
    await expect(page.locator("[data-runtimes] thead tr")).toHaveCSS("font-size", "13px");
    const { default: AxeBuilder } = await import("@axe-core/playwright");
    const r = await new AxeBuilder({ page }).analyze();
    expect(r.violations.filter((v) => v.impact === "serious" || v.impact === "critical").map((v) => `${v.id}: ${v.nodes.map((n) => n.target.join(" ")).join("; ")}`), theme).toEqual([]);
  }
  await api(request, "PUT", "/api/settings", { theme: "system" });
});

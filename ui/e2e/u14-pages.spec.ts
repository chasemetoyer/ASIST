// U1.4, batch 4: chat, Providers & Spending, Compute, Environment, Settings and Run history
// (docs/U1-4-VIEWS.md §3, §4 and its batch 4 addenda, §5), in WebKit on the throwaway MROS. Chat turns
// run on MROS Echo, the built-in test harness, which calls no model. Where a test needs a card or a
// failure the throwaway MROS can't make, it answers that read or write itself: AGAINST AN INTERCEPTED
// READ, A MOCK, said in its name. A profile chat's Approve is never pressed with you present: it would
// send a turn through the model gateway.
import { test, expect, type Page } from "@playwright/test";
import { api, origin, setUp, state } from "./helpers";

const AC45 = "This needs you at the MROS window: approving, denying, pausing or cancelling spends money or changes what runs, so the window's presence secret must be here. Open MROS from the app.";

test.afterEach(async ({ page }) => {
  await page.unrouteAll({ behavior: "ignoreErrors" });
});

async function open(page: Page, path: string) {
  await page.goto(state().url);
  await page.goto(`${origin()}${path}`);
}
const hex = (c: string) => c.repeat(32);
function card(id: string, kind: string, title: string, subject: Record<string, unknown>, status = "pending") {
  const now = Date.now();
  return { id, kind, title, detail: `${title}: synthetic, a mock.`, subject, estimate: {}, estimateUsd: 0, maxUsd: 0, status, requestedBy: "user", createdAt: now, expiresAt: now + 86_400_000, decidedAt: null, consumedAt: null, spentUsd: 0 };
}
async function projectWithChat(request: import("@playwright/test").APIRequestContext, harness: string, profileId?: string) {
  const project = (await api(request, "POST", "/api/projects", { name: `U1.4 chat ${Date.now()}` })).project as { id: string };
  const chat = (await api(request, "POST", `/api/projects/${project.id}/chats`, { harness, profileId })).chat as { id: string };
  return { project, chat, path: `/projects/${encodeURIComponent(project.id)}/chats/${encodeURIComponent(chat.id)}` };
}

test("Chat: messages are reading text (the serif, 16 px, 1.6); R6's attach button is gone (MROS Echo, real)", async ({ page, request }) => {
  const { path } = await projectWithChat(request, "echo");
  await open(page, path);
  await page.getByRole("textbox", { name: "Message" }).fill("Does a count bonus help?");
  await page.getByRole("button", { name: "Send" }).click();
  const user = page.locator('[data-message="user"]').first();
  const reply = page.locator('[data-message="assistant"]').first();
  await expect(reply).toContainText("MROS Echo");
  for (const m of [user, reply]) {
    expect(await m.evaluate((el) => getComputedStyle(el).fontFamily)).toContain("Source Serif 4");
    await expect(m).toHaveCSS("font-size", "16px");
    await expect(m).toHaveCSS("line-height", "25.6px");
  }
  await expect(page.getByRole("button", { name: "Attach a PDF or image" })).toHaveCount(0);
});

test("Chat: a profile chat's turn card is on the shared card: Approve off without you, saying why; Cancel works without you; a Cancel that fails says so and keeps the card (CH-31; that failure a mock)", async ({ page, request }) => {
  await setUp(request, "novelty-analyst");
  const { path } = await projectWithChat(request, "opencode", "novelty-analyst");
  await open(page, path);
  const ask = async () => {
    await page.getByRole("textbox", { name: "Message" }).fill("Is this idea new?");
    await page.getByRole("button", { name: "Send" }).click();
    const c = page.locator("[data-turn-card]");
    await expect(c).toBeVisible();
    return c;
  };
  let c = await ask();
  await expect(c.getByRole("button", { name: /^Approve \$0\.25 and send$/ })).toBeDisabled();
  await expect(c.locator("[data-why-presence]")).toHaveText(AC45);
  // A failed Cancel says so, and the card stays.
  await page.route("**/api/approvals/*/deny", (r) => r.fulfill({ status: 500, json: { error: "The card couldn't be denied (a mock)." } }));
  await c.getByRole("button", { name: "Cancel" }).click();
  await expect(page.getByRole("alert").filter({ hasText: "The card couldn't be denied (a mock)." })).toBeVisible();
  await expect(c).toBeVisible();
  // A real Cancel denies it, and the card goes.
  await page.unroute("**/api/approvals/*/deny");
  const id = await c.getAttribute("data-turn-card");
  await c.getByRole("button", { name: "Cancel" }).click();
  await expect(c).toHaveCount(0);
  await expect.poll(async () => ((await api(request, "GET", "/api/approvals")).approvals as { id: string; status: string }[]).find((a) => a.id === id)?.status).toBe("denied");
});

test("Chat: the model picker says when a change fails, and stays open (CH-41; that failure a mock)", async ({ page, request }) => {
  const { path, chat } = await projectWithChat(request, "echo");
  await page.route(`**/api/chats/${chat.id}`, (r) => (r.request().method() === "PATCH" ? r.fulfill({ status: 500, json: { error: "The chat couldn't be changed (a mock)." } }) : r.continue()));
  await open(page, path);
  await page.getByRole("button", { name: /^Harness and model for this chat/ }).click();
  const dialog = page.getByRole("dialog", { name: "Choose harness and model" });
  await dialog.getByRole("button").filter({ hasText: "MROS Echo" }).first().click();
  await expect(dialog.getByRole("alert")).toHaveText("The chat couldn't be changed (a mock).");
  await expect(dialog).toBeVisible();
});

test("Chat: a Stop that fails says so, until you send your next message (CH-38; that failure a mock)", async ({ page, request }) => {
  const { path, chat } = await projectWithChat(request, "echo");
  await page.route(`**/api/chats/${chat.id}/cancel`, (r) => r.fulfill({ status: 500, json: { error: "The turn couldn't be stopped (a mock)." } }));
  await open(page, path);
  // MROS Echo streams its reply a word at a time and quotes your first line, so a long one keeps it
  // streaming for a few seconds.
  const box = page.getByRole("textbox", { name: "Message" });
  await box.fill(Array.from({ length: 400 }, (_, i) => `word${i}`).join(" "));
  await page.getByRole("button", { name: "Send" }).click();
  await page.getByRole("button", { name: "Stop" }).click();
  const failed = page.getByRole("alert").filter({ hasText: "The turn couldn't be stopped (a mock)." });
  await expect(failed).toBeVisible();
  // The reply then finishes on its own; the error stays until the next message is sent.
  await expect(page.getByRole("button", { name: "Send" })).toBeVisible({ timeout: 30_000 });
  await expect(failed).toBeVisible();
  await box.fill("A second message.");
  await page.getByRole("button", { name: "Send" }).click();
  await expect(failed).toHaveCount(0);
});

test("Providers & Spending: PS-12, a card applied on its own page says where instead of Approve; the rest approve through approveApplied; the capped lists say what they show (against an intercepted read, a mock)", async ({ page, request }) => {
  const real = (await api(request, "POST", "/api/approvals", { kind: "compat-test", provider: "meta", model: "muse-spark-1.3" })).approval;
  const adoption = card(`ap_${hex("1")}`, "harness-adoption", "Adopt a version", { profile: "novelty-analyst", version: "hv_x" });
  const turn = card(`ap_${hex("2")}`, "agent-turn", "A chat's turn", { profile: "novelty-analyst" });
  const decided = Array.from({ length: 48 }, (_, i) => card(`ap_${i.toString(16).padStart(32, "a")}`, "compat-test", `Old ${i}`, {}, "denied"));
  await page.route("**/api/providers", async (r) => {
    const response = await r.fetch();
    const json = await response.json();
    await r.fulfill({ response, json: { ...json, approvals: [adoption, turn, real, ...decided] } });
  });
  await page.route(`**/api/approvals/${real.id}/approve`, (r) => r.fulfill({ json: { approval: { ...real, status: "approved" }, engineError: "the engine couldn't apply it (a mock)" } }));
  await page.goto("about:blank");
  await page.goto(`${origin()}/providers${new URL(state().url).hash}&presence=${state().presence}`);
  for (const [c, words, to] of [[adoption, "Approve and adopt it on its profile", "/agents?profile=novelty-analyst"], [turn, "Approved only in the chat that asked for it, as it sends the turn", ""]] as const) {
    const row = page.locator(`[data-approval-row="${c.id}"]`);
    await expect(row.locator("[data-applied-at]")).toHaveText(words);
    await expect(row.locator("[data-applied-at]")).toHaveAttribute("data-applied-at", to);
    // Its Approve (named with its ceiling) is gone; the link's own name begins "Approve and…".
    await expect(row.getByRole("button", { name: /^Approve \$/ })).toHaveCount(0);
  }
  const plain = page.locator(`[data-approval-row="${real.id}"]`);
  await plain.getByRole("button", { name: /^Approve \$/ }).click();
  await expect(plain.getByRole("alert")).toHaveText("Approved, but not applied: the engine couldn't apply it (a mock)");
  await expect(page.locator('[data-capped="decided"]')).toHaveText("The 5 newest of 48 decided cards.");
  await expect(page.locator('[data-capped="approvals"]')).toHaveText("Among the newest 50 cards only: older ones aren't listed here.");
  await api(request, "POST", `/api/approvals/${real.id}/deny`, undefined, true);
});

test("Providers & Spending: without you, each control that needs you points to the page's explanation (real)", async ({ page }) => {
  await open(page, "/providers");
  const banner = page.locator("#providers-why");
  await expect(banner).toBeVisible();
  const gated = page.locator('[aria-describedby="providers-why"]');
  expect(await gated.count()).toBeGreaterThan(0);
  for (const g of await gated.all()) await expect(g).toBeDisabled();
});

test("Compute: R7, a configured backend's card isn't a button; CP-4, View history counts what Run history lists, not every run in the store (real)", async ({ page, request }) => {
  await api(request, "POST", "/api/test/synthetic/sweep");
  // Runs Run history doesn't list (Harness² runs, in no listed experiment), so the store's count differs.
  await setUp(request, "novelty-analyst");
  const profile = await api(request, "GET", "/api/agents/profiles/novelty-analyst");
  const versionId = (profile.profile?.active?.version?.id ?? profile.active?.version?.id) as string;
  await api(request, "POST", "/api/test/synthetic/harness-runs", { version: versionId, profile: "novelty-analyst" });
  const compute = await api(request, "GET", "/api/compute");
  await open(page, "/compute");
  const configured = page.locator("section").filter({ has: page.getByRole("heading", { name: "Configured" }) }).locator("[data-backend]");
  await expect(configured.first()).toBeVisible();
  for (const b of await configured.all()) expect(await b.evaluate((el) => el.tagName)).toBe("DIV");
  const history = page.getByRole("button", { name: /^View history \(\d+\)$/ });
  await expect(history).toBeVisible();
  const n = Number((await history.textContent())!.match(/\((\d+)\)/)![1]);
  expect(n, "the store counts more runs than Run history lists").toBeLessThan(compute.totalRuns);
  await history.click();
  await expect(page).toHaveURL(/\/instances$/);
  await expect(page.getByRole("list", { name: "Runs" }).locator(":scope > li")).toHaveCount(n);
});

test("Compute: CP-9, Modal's Set up opens Providers & Spending, and SSH's card says its hosts come from ~/.ssh/config, with nothing to press (both marked not configured in the read, a mock)", async ({ page }) => {
  await page.route("**/api/compute", async (r) => {
    const response = await r.fetch();
    const json = await response.json();
    json.backends = json.backends.map((b: { id: string }) => (b.id === "ssh" || b.id === "modal" ? { ...b, configured: false } : b));
    await r.fulfill({ response, json });
  });
  await open(page, "/compute");
  const ssh = page.locator('[data-backend="ssh"]');
  await expect(ssh).toContainText("Its hosts come from your ~/.ssh/config");
  expect(await ssh.evaluate((el) => el.tagName)).toBe("DIV");
  const modal = page.locator('[data-backend="modal"]');
  expect(await modal.evaluate((el) => el.tagName)).toBe("BUTTON");
  await modal.click();
  await expect(page).toHaveURL(/\/providers$/);
});

test("Compute and Settings: a destination or a theme that fails to save says so (CP-6, ST-2; those failures a mock)", async ({ page }) => {
  await page.route("**/api/settings", (r) => (r.request().method() === "PUT" ? r.fulfill({ status: 500, json: { error: "The setting couldn't be saved (a mock)." } }) : r.continue()));
  await open(page, "/compute");
  const select = page.getByRole("combobox", { name: "Default destination" });
  // U1.6: the options arrive with the page's read of Compute; read them only once they're there.
  await expect(select.locator("option:not([disabled])")).not.toHaveCount(0);
  const options = await select.locator("option:not([disabled])").evaluateAll((els) => els.map((e) => (e as HTMLOptionElement).value));
  await select.selectOption(options.find((v) => v !== (options[0] ?? "")) ?? options[0]);
  await expect(page.getByRole("alert").filter({ hasText: "The setting couldn't be saved (a mock)." })).toBeVisible();
  await open(page, "/settings");
  await page.getByRole("radio", { name: "Dark" }).click();
  await expect(page.getByRole("alert").filter({ hasText: "The setting couldn't be saved (a mock)." })).toBeVisible();
  await page.unrouteAll({ behavior: "ignoreErrors" });
  await page.getByRole("radio", { name: "System" }).click();
});

test("Settings: R3, R4 and R5 are gone; without you, Save points to why (ST-9) (real)", async ({ page }) => {
  await open(page, "/settings");
  await expect(page.getByRole("heading", { name: "Appearance" })).toBeVisible();
  for (const gone of ["GitHub publishing", "Enable GitHub syncing for new projects", "Colored markdown", "Language"]) await expect(page.getByText(gone, { exact: true })).toHaveCount(0);
  const save = page.getByRole("button", { name: "Save" });
  await expect(save).toBeDisabled();
  await expect(page.locator(`[id="${await save.getAttribute("aria-describedby")}"]`)).toHaveText(AC45);
});

test("Environment: without you, Add variable points to the page's explanation (EN-2) (real)", async ({ page }) => {
  await open(page, "/environment");
  const add = page.getByRole("button", { name: "Add variable" });
  await expect(add).toBeDisabled();
  await expect(page.locator(`[id="${await add.getAttribute("aria-describedby")}"]`)).toHaveText(AC45);
});

test("Environment: a delete that fails says so in its row, and the row shows its latest action's error (EN-11; those failures a mock)", async ({ page, request }) => {
  // The throwaway MROS keeps values in a file in its own folder (MROS_SECRET_STORE=file), never the
  // Keychain; this one is synthetic.
  const key = `U14_SYNTHETIC_${Date.now()}`;
  await api(request, "PUT", `/api/env/${key}`, { value: "synthetic-1" }, true);
  let failSave = false;
  await page.route(`**/api/env/${key}`, (r) => {
    const method = r.request().method();
    if (method === "DELETE") return r.fulfill({ status: 500, json: { error: "The value couldn't be deleted (a mock)." } });
    if (method === "PUT" && failSave) return r.fulfill({ status: 500, json: { error: "The value couldn't be saved (a mock)." } });
    return r.continue();
  });
  await page.goto("about:blank");
  await page.goto(`${origin()}/environment${new URL(state().url).hash}&presence=${state().presence}`);
  const input = page.getByLabel(`Value for ${key}`);
  const row = page.locator("tr").filter({ has: input });
  const remove = row.getByRole("button", { name: `Delete ${key}` });
  // A failed delete says so in its row.
  await remove.click();
  await expect(row.getByRole("alert")).toHaveText("The value couldn't be deleted (a mock).");
  // A save that works (real) clears it.
  await input.fill("synthetic-2");
  await input.press("Enter");
  await expect(input).toHaveValue("");
  await expect(row.getByRole("alert")).toHaveCount(0);
  // A failed save says so; a delete after it shows the delete's error, not the save's.
  failSave = true;
  await input.fill("synthetic-3");
  await input.press("Enter");
  await expect(row.getByRole("alert")).toHaveText("The value couldn't be saved (a mock).");
  await input.fill("");
  await remove.click();
  await expect(row.getByRole("alert")).toHaveText("The value couldn't be deleted (a mock).");
  await page.unrouteAll({ behavior: "ignoreErrors" });
  await api(request, "DELETE", `/api/env/${key}`, undefined, true);
});

test("Run history says it is loading, not \"No runs yet.\", until its reads come back (IN-4; the reads slowed, a mock)", async ({ page, request }) => {
  await api(request, "POST", "/api/test/synthetic/sweep");
  await page.route("**/api/experiments/*/runs", async (r) => { await new Promise((ok) => setTimeout(ok, 1500)); await r.continue(); });
  await open(page, "/instances");
  await expect(page.getByText("Loading the runs…")).toBeVisible();
  await expect(page.getByText("No runs yet.")).toHaveCount(0);
  await expect(page.getByRole("list", { name: "Runs" }).locator(":scope > li").first()).toBeVisible({ timeout: 10_000 });
});

test("Batch 4's pages, restyled: axe in both themes, and nothing scrolls sideways (real)", async ({ page, request }) => {
  const { path } = await projectWithChat(request, "echo");
  for (const theme of ["light", "dark"] as const) {
    await api(request, "PUT", "/api/settings", { theme });
    for (const p of [path, "/providers", "/compute", "/environment", "/settings", "/instances", "/customize"]) {
      await open(page, p);
      await page.waitForTimeout(800);
      const sideways = await page.evaluate(() => [...document.querySelectorAll<HTMLElement>("main, main *")]
        .filter((el) => el.tagName !== "PRE" && /(auto|scroll)/.test(getComputedStyle(el).overflowX) && el.scrollWidth > el.clientWidth + 1)
        .map((el) => `${el.tagName}.${String(el.className).slice(0, 50)} ${el.scrollWidth}/${el.clientWidth}`));
      expect(sideways, `${p} ${theme}`).toEqual([]);
      const { default: AxeBuilder } = await import("@axe-core/playwright");
      const r = await new AxeBuilder({ page }).analyze();
      expect(r.violations.filter((v) => v.impact === "serious" || v.impact === "critical").map((v) => `${v.id}: ${v.nodes.map((n) => n.target.join(" ")).join("; ")}`), `${p} ${theme}`).toEqual([]);
    }
  }
  await api(request, "PUT", "/api/settings", { theme: "system" });
});

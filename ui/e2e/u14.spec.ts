// U1.4: the views restyled (docs/U1-4-VIEWS.md), in WebKit, on the throwaway MROS.
import { test, expect, type Page, type Route } from "@playwright/test";
import { api, forgetViews, origin, readAll, scripted, state } from "./helpers";

// U1.6: the filters a test applies are kept in your layout; put back to none, so the next test isn't filtered.
test.afterEach(async ({ request }) => forgetViews(request));

test.describe.configure({ mode: "serial" });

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
const pane = (view: string) => `?pane=${encodeURIComponent(JSON.stringify({ kind: "home", view }))}`;

// ---- "Ask to renew" (R3's deadline), first.
//
// A real R3 continuation can't be made on the throwaway MROS, so these tests answer the Research pane's
// reads themselves: AGAINST AN INTERCEPTED SERVER, A MOCK. They show what the page asks and shows. That
// the server accepts the request, even after the continuation expires, is its own test:
// tests/engine.rs, a_stopped_r3_plan_renews_its_continuation_even_after_it_expired.
const ROOT = `tk_${"5".repeat(32)}`;
function objective(project: string, stopped: boolean, expiresAt: number) {
  const now = Date.now();
  return {
    root: ROOT,
    records: [],
    plan: {
      plan: {},
      status: { state: "continued", stage: "r3-repair", started: true, round: 1, stopped: stopped ? { stage: "r3-repair", diagnosis: "stopped at your word", held: null, at: now - 3_600_000 } : null, forReview: [] },
      card: null,
      steps: [],
    },
    continuation: {
      id: `cn_${"6".repeat(32)}`, approval: `ap_${"7".repeat(32)}`, plan: "r3", project: { id: project, name: "Renewal fixture" }, limits: { usd: 80 }, expiresAt,
      r2: { design: `rr_${"8".repeat(32)}`, review: `rr_${"9".repeat(32)}`, question: `rr_${"a".repeat(32)}`, chain: { holds: false, failing: 12, problems: [] }, used: {} },
    },
  };
}
async function answer(page: Page, project: string, stopped: boolean, expiresAt: number, asked: unknown[]) {
  await page.route("**/api/research", (r) => r.fulfill({ json: { objectives: [{ root: ROOT, title: "Renewal fixture (synthetic)", projectId: project, createdAt: Date.now(), state: "continued", stage: "r3-repair", outcome: null }] } }));
  await page.route(`**/api/research/${ROOT}`, (r) => r.fulfill({ json: objective(project, stopped, expiresAt) }));
  await page.route("**/api/approvals", (r: Route) => {
    if (r.request().method() !== "POST") return r.continue();
    asked.push(r.request().postDataJSON());
    return r.fulfill({ json: { approval: { id: `ap_${"b".repeat(32)}`, kind: "research-continuation-renewal", status: "pending", subject: { objective: ROOT }, title: "Renew", detail: "", createdAt: Date.now(), expiresAt: Date.now() + 3_600_000 } } });
  });
}

test("Ask to renew, on a stopped continued plan: the expiry in words, and a $0 renewal card asked for (against an intercepted server, a mock)", async ({ page, request }) => {
  const p = await api(request, "POST", "/api/projects", { name: "Renewal fixture" });
  const project = (p.project ?? p).id as string;
  const c = await api(request, "POST", `/api/projects/${project}/chats`, {});
  const chat = (c.chat ?? c).id as string;
  const asked: unknown[] = [];
  await answer(page, project, true, Date.now() + 13 * 24 * 3_600_000 + 60_000, asked);
  await open(page, `/projects/${project}/chats/${chat}${pane("research")}`);
  await page.getByRole("list", { name: "Research objectives" }).getByRole("button", { name: /Renewal fixture/ }).click();
  const section = page.locator("[data-continuation]");
  await expect(section.locator("[data-expiry]")).toContainText("Its continuation expires in 13 days");
  await expect(section.locator("[data-expiry]")).toContainText("it can be renewed, even after it expires");
  await section.getByRole("button", { name: "Ask to renew for 14 days" }).click();
  await expect(section).toContainText("A renewal card is waiting for you");
  await expect(section).toContainText("approve it at the window");
  // U2.1: where the card waits, now that At a glance is the Overview's.
  await expect(section).toContainText("on the Overview or on Providers & Spending");
  expect(asked).toEqual([{ kind: "research-continuation-renewal", ticketId: ROOT, continuation: { expiresInHours: 336 } }]);
});

test("an expired continuation, still stopped, can be asked to renew; a running plan offers no renewal (against an intercepted server, a mock)", async ({ page, request }) => {
  const p = await api(request, "POST", "/api/projects", { name: "Renewal fixture two" });
  const project = (p.project ?? p).id as string;
  const c = await api(request, "POST", `/api/projects/${project}/chats`, {});
  const chat = (c.chat ?? c).id as string;
  const asked: unknown[] = [];
  await answer(page, project, true, Date.now() - 24 * 3_600_000, asked);
  await open(page, `/projects/${project}/chats/${chat}${pane("research")}`);
  await page.getByRole("list", { name: "Research objectives" }).getByRole("button", { name: /Renewal fixture/ }).click();
  const section = page.locator("[data-continuation]");
  await expect(section.locator("[data-expiry]")).toContainText("Its continuation expired on");
  await expect(section.getByRole("button", { name: "Ask to renew for 14 days" })).toBeVisible();
  // Running: nothing to renew.
  await page.unrouteAll({ behavior: "ignoreErrors" });
  await answer(page, project, false, Date.now() + 2 * 24 * 3_600_000, asked);
  await page.reload();
  await page.getByRole("list", { name: "Research objectives" }).getByRole("button", { name: /Renewal fixture/ }).click();
  await expect(page.locator("[data-continuation] [data-expiry]")).toContainText("Its continuation expires in 2 days");
  await expect(page.getByRole("button", { name: "Ask to renew for 14 days" })).toHaveCount(0);
  expect(asked).toEqual([]);
});

// ---- Activity, restyled first and shown to you before the rest.
test("Activity, restyled: two compact lines a row (44 px), times in mono, facts in the text colors; the away card's needs-you mark; axe in both themes, an inspector open", async ({ page, request }) => {
  await api(request, "POST", "/api/test/synthetic/memory");
  // Something since you were away that needs you: a card asked for after the seen marker.
  const newest = (await api(request, "GET", "/api/event-log?limit=1")).events[0].seq as number;
  await api(request, "PUT", "/api/ui-state", { timelineSeenSeq: newest });
  await api(request, "POST", "/api/approvals", { kind: "compat-test", provider: "meta", model: "muse-spark-1.3" });
  for (const theme of ["light", "dark"] as const) {
    await api(request, "PUT", "/api/settings", { theme });
    await open(page, "/activity");
    const row = page.locator("[data-seq]").first();
    await expect(row).toBeVisible();
    expect(Math.round((await row.boundingBox())!.height)).toBe(44);
    expect(await row.locator("time").evaluate((el) => getComputedStyle(el).fontFamily)).toContain("JetBrains Mono");
    // The facts are words in the text colors: their color is one of the three text tokens, never a hue.
    const colors = await page.evaluate(() => {
      const root = getComputedStyle(document.documentElement);
      const probe = document.createElement("span");
      document.body.appendChild(probe);
      const resolve = (v: string) => { probe.style.color = `var(${v})`; return getComputedStyle(probe).color; };
      const texts = ["--text-1", "--text-2", "--text-3"].map(resolve);
      probe.remove();
      void root;
      return { texts, facts: [...document.querySelectorAll("[data-facts-line]")].slice(0, 20).map((el) => getComputedStyle(el).color) };
    });
    for (const c of colors.facts) expect(colors.texts, `facts colored ${c}`).toContain(c);
    const away = page.getByRole("region", { name: "Since you were away" });
    await expect(away).toContainText("needing you");
    await expect(away.locator("[data-mark]")).toHaveCSS("background-color", await page.evaluate(() => { const p = document.createElement("span"); p.style.color = "var(--human-action)"; document.body.appendChild(p); const c = getComputedStyle(p).color; p.remove(); return c; }));
    await row.click();
    await expect(page.getByRole("complementary", { name: "Event inspector" })).toBeVisible();
    const { default: AxeBuilder } = await import("@axe-core/playwright");
    const r = await new AxeBuilder({ page }).analyze();
    expect(r.violations.filter((v) => v.impact === "serious" || v.impact === "critical").map((v) => `${v.id}: ${v.nodes.map((n) => n.target.join(" ")).join("; ")}`), theme).toEqual([]);
  }
  await api(request, "PUT", "/api/settings", { theme: "system" });
});

// ---- Batch 1: Tasks, the Experiment Explorer and Research Memory, in Activity's direction.

/** A token's color, resolved as the page resolves it. */
async function colorOf(page: Page, token: string): Promise<string> {
  return page.evaluate((t) => {
    const p = document.createElement("span");
    p.style.color = `var(${t})`;
    document.body.appendChild(p);
    const c = getComputedStyle(p).color;
    p.remove();
    return c;
  }, token);
}
const textColors = (page: Page) => Promise.all(["--text-1", "--text-2", "--text-3"].map((t) => colorOf(page, t)));
async function seriousAll(page: Page): Promise<string[]> {
  const { default: AxeBuilder } = await import("@axe-core/playwright");
  const r = await new AxeBuilder({ page }).analyze();
  return r.violations.filter((v) => v.impact === "serious" || v.impact === "critical").map((v) => `${v.id}: ${v.nodes.map((n) => n.target.join(" ")).join("; ")}`);
}

const blockedPlan = {
  attempts: [{ report: { kind: "ready", summary: "planned", followUps: [{ title: "Gather the data", objective: "Find the data" }] } }],
  children: { attempts: [{ report: { kind: "blocked", summary: "stuck", reason: "no data for this part" } }] },
};

test("Tasks, restyled: ?status=blocked lists the blocked tickets; 44 px rows; a status as a state chip, its glyph in the state's hue and its word in a text color; times in mono; axe in both themes, an inspector open", async ({ page, request }) => {
  const root = await scripted(request, "Tasks restyled", blockedPlan, ["done", "blocked"]);
  await expect.poll(async () => ((await api(request, "GET", `/api/tickets?objective=${root}&limit=100`)).tickets as { status: string }[]).some((t) => t.status === "blocked"), { timeout: 30_000 }).toBe(true);
  for (const theme of ["light", "dark"] as const) {
    await api(request, "PUT", "/api/settings", { theme });
    // Needs you's link for several blocked tickets (U1.3's note): the list filtered to blocked, the address then plain.
    await open(page, "/tasks?status=blocked");
    await expect(page.getByRole("combobox", { name: "Status" })).toHaveValue("blocked");
    await expect.poll(() => new URL(page.url()).search).toBe("");
    const list = page.getByRole("list", { name: "Tasks" });
    const row = list.locator("[data-ticket]").first();
    await expect(row).toBeVisible();
    expect(await readAll(list, "data-status")).toEqual(["blocked"]);
    expect(Math.round((await row.boundingBox())!.height)).toBe(44);
    const chip = row.locator('[data-state="blocked"]');
    await expect(chip.locator("svg")).toHaveCSS("color", await colorOf(page, "--status-blocked"));
    expect(await textColors(page)).toContain(await chip.locator(":scope > span").evaluate((el) => getComputedStyle(el).color));
    expect(await row.locator(".tabular-nums").evaluate((el) => getComputedStyle(el).fontFamily)).toContain("JetBrains Mono");
    // An empty date field is muted (WebKit draws a placeholder date in the field's color); filled, it is the text's.
    const since = page.getByLabel("Created since");
    await expect(since).toHaveCSS("color", await colorOf(page, "--color-subtext"));
    await since.fill("2026-11-01T09:00");
    await expect(since).toHaveCSS("color", await colorOf(page, "--color-text"));
    await since.fill("");
    // An agent's title is a word in the row, not a box.
    const reported = list.locator('[data-fact="reported"]').first();
    if (await reported.count()) await expect(reported).toHaveCSS("border-top-width", "0px");
    await row.click();
    await expect(page.getByRole("complementary", { name: "Ticket inspector" })).toBeVisible();
    expect(await seriousAll(page), theme).toEqual([]);
  }
  await api(request, "PUT", "/api/settings", { theme: "system" });
});

test("the Experiment Explorer, restyled: the runs an index table of 32 px rows, each operation a state chip, its word in a text color; the title at 20 px; axe in both themes", async ({ page, request }) => {
  const f = await api(request, "POST", "/api/test/synthetic/sweep");
  for (const theme of ["light", "dark"] as const) {
    await api(request, "PUT", "/api/settings", { theme });
    await open(page, "/experiments");
    await page.locator(`[data-experiment="${f.experiment}"]`).click();
    const run = page.locator("[data-run]").first();
    await expect(run).toBeVisible();
    expect(Math.round((await run.boundingBox())!.height)).toBe(32);
    // It fits its pane: in a narrow one the run id gives way, its full text kept.
    const pane = page.getByRole("region", { name: "The experiment" });
    expect(await pane.evaluate((el) => el.scrollWidth <= el.clientWidth)).toBe(true);
    await expect(run.locator("td").first()).toHaveText((await run.getAttribute("data-run"))!);
    const op = run.locator('[data-token^="op-"] [data-state]');
    await expect(op).toHaveCount(1);
    const word = (await op.locator(":scope > span").count()) ? op.locator(":scope > span").last() : op;
    expect(await textColors(page)).toContain(await word.evaluate((el) => getComputedStyle(el).color));
    await expect(page.getByRole("region", { name: "The experiment" }).getByRole("heading", { level: 2 })).toHaveCSS("font-size", "20px");
    expect(await run.locator("td").first().evaluate((el) => getComputedStyle(el).fontFamily)).toContain("JetBrains Mono");
    expect(await seriousAll(page), theme).toEqual([]);
  }
  await api(request, "PUT", "/api/settings", { theme: "system" });
});

test("EX-24: a failed results read shows its error, not \"No result recorded yet.\" (against an intercepted read, a mock)", async ({ page, request }) => {
  const f = await api(request, "POST", "/api/test/synthetic/sweep");
  await page.route("**/api/research-memory?**", (r) => (new URL(r.request().url()).searchParams.get("kind") === "result" ? r.fulfill({ status: 500, json: { error: "The results couldn't be read (a mock)." } }) : r.continue()));
  await open(page, "/experiments");
  await page.locator(`[data-experiment="${f.experiment}"]`).click();
  await expect(page.getByRole("alert")).toHaveText("The results couldn't be read (a mock).");
  await expect(page.getByText("No result recorded yet.")).toHaveCount(0);
});

test("Research Memory, restyled: 44 px rows; the claim and its passage as reading text (the serif, 16 px, 1.6); the quote's mark in a text color; three citation columns readable in the inspector (one field of the list's read added in flight, a mock); axe in both themes", async ({ page, request }) => {
  const f = await api(request, "POST", "/api/test/synthetic/memory");
  // The fixture's claim is cited but cites no record: give it one it cites, so its picture has three columns.
  const cited = `rr_${"c".repeat(32)}`;
  await page.route("**/api/research-memory?**", async (r) => {
    const response = await r.fetch();
    const json = await response.json();
    for (const e of json.records ?? []) if (e.id === f.claim) e.cites = [...e.cites, cited];
    await r.fulfill({ response, json });
  });
  for (const theme of ["light", "dark"] as const) {
    await api(request, "PUT", "/api/settings", { theme });
    await open(page, "/memory");
    await page.getByLabel("Search the records").fill("count bonus raised");
    await page.getByRole("button", { name: "Search", exact: true }).click();
    const row = page.locator(`[data-record="${f.claim}"]`);
    await expect(row).toBeVisible();
    expect(Math.round((await row.boundingBox())!.height)).toBe(44);
    await row.click();
    const inspector = page.getByRole("complementary", { name: "Record inspector" });
    const title = inspector.getByRole("heading", { level: 2 });
    expect(await title.evaluate((el) => getComputedStyle(el).fontFamily)).toContain("Source Serif 4");
    await expect(title).toHaveCSS("font-size", "16px");
    await expect(title).toHaveCSS("line-height", "25.6px");
    await inspector.getByRole("button", { name: "Read the passage" }).click();
    const passage = inspector.locator("[data-passage]");
    expect(await passage.evaluate((el) => getComputedStyle(el).fontFamily)).toContain("Source Serif 4");
    await expect(passage).toHaveCSS("font-size", "16px");
    expect(await textColors(page)).toContain(await passage.locator("mark").evaluate((el) => getComputedStyle(el).color));
    // Its citations: three columns, every node inside the frame, every label inside its node, at 0.85 or more of its size.
    const frame = inspector.locator('[data-graph="citations"]');
    await expect(frame.locator(".react-flow__node")).toHaveCount(3);
    await expect.poll(() => frame.locator(".react-flow__viewport").evaluate((el) => new DOMMatrixReadOnly(getComputedStyle(el).transform).a)).toBeGreaterThanOrEqual(0.85);
    const nodes = await frame.evaluate((fr) => {
      const fb = fr.getBoundingClientRect();
      return [...fr.querySelectorAll(".react-flow__node")].map((n) => {
        const b = n.getBoundingClientRect();
        // The label's own text box (not the node's scroll width, which counts the edge handles), within
        // the node's padding.
        const cs = getComputedStyle(n);
        const walker = document.createTreeWalker(n, NodeFilter.SHOW_TEXT);
        let left = Infinity, right = -Infinity;
        for (let t = walker.nextNode(); t; t = walker.nextNode()) {
          const range = document.createRange();
          range.selectNodeContents(t);
          const r = range.getBoundingClientRect();
          if (r.width) { left = Math.min(left, r.left); right = Math.max(right, r.right); }
        }
        const inner = { left: b.left + parseFloat(cs.borderLeftWidth) + parseFloat(cs.paddingLeft), right: b.right - parseFloat(cs.borderRightWidth) - parseFloat(cs.paddingRight) };
        return {
          text: n.textContent,
          inside: b.left >= fb.left - 0.5 && b.right <= fb.right + 0.5 && b.top >= fb.top - 0.5 && b.bottom <= fb.bottom + 0.5,
          fits: left >= inner.left - 0.5 && right <= inner.right + 0.5,
          measured: `text ${Math.round(left)}–${Math.round(right)} in ${Math.round(inner.left)}–${Math.round(inner.right)}`,
        };
      });
    });
    for (const n of nodes) expect(n, JSON.stringify(n)).toMatchObject({ inside: true, fits: true });
    expect(await seriousAll(page), theme).toEqual([]);
  }
  await api(request, "PUT", "/api/settings", { theme: "system" });
});

// I1.11, Part 3 (docs/I1-GATE.md): the packaged app's own UI on your store, read-only, after the
// rebuild. What it must show was read from your store by SQL (`mode=ro`) into MROS_LIVE_EXPECT
// (by live/expect.py): ids, names and counts only. Every request but a read is blocked before it leaves the page, and
// counted (I1-P3); the API is read with GET alone.
import { test, expect, type Locator, type Page } from "@playwright/test";
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { homedir, tmpdir } from "node:os";
import { join } from "node:path";
import { spawnSync } from "node:child_process";
import { openReadOnly, port } from "./app.ts";

test.describe.configure({ mode: "serial" });

const want = JSON.parse(readFileSync(process.env.MROS_LIVE_EXPECT ?? "", "utf8"));
const token = readFileSync(join(homedir(), "Library/Application Support/MROS/api-token"), "utf8").trim();
const base = `http://127.0.0.1:${port}`;
const usd = (x: number) => `$${x.toFixed(x !== 0 && Math.abs(x) < 0.01 ? 4 : 2)}`;
const blocked: string[] = [];
const notes: string[] = [];

async function get(page: Page, path: string) {
  const r = await page.request.get(`${base}${path}`, { headers: { "x-mros-token": token } });
  expect(r.ok(), `GET ${path}: ${r.status()}`).toBe(true);
  return r.json();
}

/** Opens the app read-only once for a test (its token kept by the page); returns the writes it blocks. */
async function start(page: Page): Promise<string[]> {
  const { blocked: b } = await openReadOnly(page, "/");
  await page.waitForTimeout(600);
  return b;
}

const go = (page: Page, path: string) => page.goto(`${base}${path}`);

test("I1-D2, packaged: each view's first page on your store, against the 1 s budget", async ({ page }) => {
  const b = await start(page);
  const firsts: [string, string, (p: Page) => Locator][] = [
    ["Activity Timeline", "/activity", (p) => p.getByRole("list", { name: "Activity, newest first" }).getByRole("button").first()],
    ["Task Explorer", "/tasks", (p) => p.getByRole("list", { name: "Tasks" }).locator("[data-ticket]").first()],
    ["Experiment Explorer", "/experiments", (p) => p.getByRole("list", { name: "Experiments" }).locator("[data-experiment]").first()],
    ["Research Memory", "/memory", (p) => p.getByRole("list", { name: "Research records" }).locator("[data-record]").first()],
    ["Agent Control Center", "/agents", (p) => p.getByRole("region", { name: "Spend" }).locator('[data-spend="metered"] dd')],
    ["Harness Evolution", "/harness", (p) => p.getByRole("button").filter({ hasText: want.versions[0].name }).first()],
  ];
  const times: string[] = [];
  for (const [name, path, first] of firsts) {
    await go(page, "/settings");
    await page.waitForTimeout(400);
    const t0 = Date.now();
    await go(page, path);
    await expect(first(page)).toBeVisible({ timeout: 15_000 });
    times.push(`${name} ${Date.now() - t0} ms`);
  }
  console.log(`I1-D2, packaged, on your store: ${times.join("; ")}`);
  blocked.push(...b);
  for (const t of times) expect(Number(t.split(" ").at(-2)), t).toBeLessThan(1_000);
});

test("I1-G1: the five newest rows of each kind, shown as your store holds them", async ({ page }) => {
  const b = await start(page);
  // Events: each row, and its inspector's kind, order, time and ticket.
  await go(page, "/activity");
  for (const e of want.events) {
    const row = page.locator(`[data-seq="${e.seq}"]`).first();
    await expect(row, `event #${e.seq}`).toBeVisible({ timeout: 15_000 });
    await row.click();
    const inspector = page.getByRole("complementary", { name: "Event inspector" });
    await expect(inspector).toContainText(e.kind);
    await expect(inspector).toContainText(`#${e.seq}`);
    const when = await page.evaluate((at: number) => new Date(at).toLocaleString(), e.at);
    await expect(inspector).toContainText(when);
    if (e.ticketId) await expect(inspector).toContainText(e.ticketId);
  }
  // Tickets: each row, its title and its current status.
  await go(page, "/tasks");
  for (const t of want.tickets) {
    const row = page.locator(`[data-ticket="${t.id}"]`).first();
    await expect(row, t.id).toBeVisible({ timeout: 15_000 });
    await expect(row).toHaveAttribute("data-status", t.status ?? "");
    await expect(row).toContainText(t.title.slice(0, 40));
  }
  // Cards: each one's spend, as /api/spend gives it (what the summary reads), to the cent; and on
  // the summary where it is among the six it shows.
  const spend = await get(page, "/api/spend");
  const cards = spend.byApproval as { id: string; meteredUsd: number }[];
  const shown = cards.slice(0, 6).map((c) => c.id);
  await go(page, "/agents");
  for (const c of want.cards) {
    const card = cards.find((x) => x.id === c.id);
    expect(card, c.id).toBeTruthy();
    expect(Math.round(card!.meteredUsd * 100), c.id).toBe(c.cents);
    if (shown.includes(c.id)) await expect(page.locator(`[data-card="${c.id}"]`)).toContainText(usd(card!.meteredUsd));
    else notes.push(`card ${c.id}: its spend matches your store, but it isn't among the six the summary shows`);
  }
  // Experiments: each row and title; its newest runs, and their status, in its detail.
  await go(page, "/experiments");
  for (const x of want.experiments) {
    const row = page.locator(`[data-experiment="${x.id}"]`);
    await expect(row, x.id).toBeVisible({ timeout: 15_000 });
    await expect(row).toContainText(x.title.slice(0, 40));
    await row.click();
    for (const r of x.runs) {
      const run = page.locator(`[data-run="${r.id}"]`).first();
      await expect(run, r.id).toBeVisible();
      await expect(run).toContainText(r.status);
    }
  }
  // Harness versions: each one's name, as the page reads it, listed on the Harness page.
  await go(page, "/harness");
  for (const v of want.versions) {
    expect((await get(page, `/api/harness-versions/${v.id}`)).version.name).toBe(v.name);
    await expect(page.getByRole("button").filter({ hasText: v.name }).first(), v.name).toBeVisible();
  }
  // Harness² runs: each in its version's evidence.
  for (const r of want.harnessRuns) {
    const ev = await get(page, `/api/harness-versions/${r.version}/evidence`);
    expect((ev.runs as { run: string }[]).map((x) => x.run), r.run).toContain(r.run);
  }
  // Research records: each row, and its inspector's kind, id, version and author.
  await go(page, "/memory");
  for (const r of want.records) {
    const row = page.locator(`[data-record="${r.id}"]`);
    await expect(row, r.id).toBeVisible({ timeout: 15_000 });
    await row.click();
    const inspector = page.getByRole("complementary", { name: "Record inspector" });
    await expect(inspector).toHaveAttribute("data-inspecting", r.id);
    await expect(inspector).toContainText(`${r.kind} ${r.id}, version ${r.version}`);
    await expect(inspector).toContainText(r.author === "mros" ? "MROS's record" : `(${r.author})`);
  }
  blocked.push(...b);
  if (notes.length) console.log(`I1-G1 notes: ${notes.join("; ")}`);
});

test("I1-R4, live: the Research Critic's baseline evidence equals your store's", async ({ page }) => {
  const b = await start(page);
  const base_ = want.criticBaseline;
  expect(base_, "the Research Critic has a baseline").toBeTruthy();
  const ev = await get(page, `/api/harness-versions/${base_.version}/evidence`);
  expect((ev.assignments as { assignment: string }[]).map((a) => a.assignment).sort()).toEqual(base_.turnIds);
  expect(ev.quality.length).toBe(base_.quality);
  expect((ev.runs as { run: string }[]).map((r) => r.run).sort()).toEqual(base_.runs);
  expect(ev.adoptions.length).toBe(base_.adoptions);
  expect(Math.round(ev.spend.meteredUsd * 100)).toBe(base_.spendCents);
  // On its page: its evidence opens, with each of its runs.
  await go(page, "/harness");
  const name = (await get(page, `/api/harness-versions/${base_.version}`)).version.name as string;
  const evidence = page.locator(`[data-evidence="${base_.version}"]`);
  const buttons = page.getByRole("button").filter({ hasText: name });
  await expect(buttons.first(), name).toBeVisible({ timeout: 15_000 });
  // Versions can share a name: open each in turn until its own evidence shows (its data loads after).
  for (let i = 0; i < (await buttons.count()) && !(await evidence.isVisible().catch(() => false)); i++) {
    await buttons.nth(i).click();
    await page.locator("[data-evidence]").first().waitFor({ timeout: 10_000 }).catch(() => undefined);
    if (!(await evidence.isVisible().catch(() => false))) await buttons.nth(i).click();
  }
  await expect(evidence).toBeVisible();
  for (const run of base_.runs) await expect(evidence.locator(`[data-run="${run}"]`)).toHaveCount(1);
  blocked.push(...b);
});

test("I1-G3: no secret in any view's data or text (gitleaks; counts only)", async ({ page }) => {
  const b = await start(page);
  const dir = join(tmpdir(), `mros-live-g3-${process.pid}`);
  mkdirSync(dir, { recursive: true });
  const reads = [
    "/api/event-log?limit=2000", "/api/tickets?all=1&limit=500", "/api/spend", "/api/experiments?limit=500", "/api/research-memory?limit=500&texts=1",
    "/api/approvals", "/api/engine", "/api/agents/profiles", "/api/harness-versions", `/api/harness-versions/${want.criticBaseline.version}/evidence`,
  ];
  for (const [n, path] of reads.entries()) writeFileSync(join(dir, `read-${n}.json`), JSON.stringify(await get(page, path)));
  const views = ["activity", "tasks", "experiments", "memory", "agents", "harness"];
  for (const v of views) {
    await go(page, `/${v}`);
    await page.waitForTimeout(1_500);
    writeFileSync(join(dir, `view-${v}.txt`), await page.locator("body").innerText());
  }
  // gitleaks' rules, allowing only what its generic rule flags by a field's name `key`: MROS's ids
  // (as I1-R6's test does), and the SHA-256 an agent-made experiment's origin keeps of what the agent
  // asked for (64 hex digits; the first live run's four findings, each that digest).
  const config = `${dir}.toml`;
  writeFileSync(config, "[extend]\nuseDefault = true\n\n[[allowlists]]\ndescription = \"MROS's own ids and digests in a field named key\"\nregexTarget = \"match\"\nregexes = ['''key\"\\s*:\\s*\"[a-z]{2,6}_[0-9a-f]{32}''', '''key\"\\s*:\\s*\"[0-9a-f]{64}''']\n");
  const report = `${dir}.json`;
  const scan = spawnSync("gitleaks", ["dir", dir, "--no-banner", "--redact", "--config", config, "--report-format", "json", "--report-path", report]);
  const found = (JSON.parse(readFileSync(report, "utf8") || "[]") as { RuleID: string; File: string }[]).map((f) => `${f.RuleID} in ${f.File.split("/").pop()}`);
  // MROS's own rules' prefixes (scan::RULES), as a second look.
  const prefixes = /\b(ghp_|gho_|ghu_|ghs_|ghr_|AKIA[0-9A-Z]{16}|sk-proj-|sk-ant-|sk-svcacct-|xoxb-|xoxp-)[A-Za-z0-9_-]{8,}/;
  const files = reads.map((_, n) => `read-${n}.json`).concat(views.map((v) => `view-${v}.txt`));
  const own = files.filter((f) => prefixes.test(readFileSync(join(dir, f), "utf8")));
  console.log(`I1-G3, live: ${reads.length} reads and ${views.length} views scanned; gitleaks exit ${scan.status}, ${found.length} findings${found.length ? `: ${found.join("; ")}` : ""}; MROS's prefixes in ${own.length} files`);
  blocked.push(...b);
  expect(scan.status).toBe(0);
  expect(own).toEqual([]);
});

test("I1-P1: Journeys 3 and 6 through the packaged app's own UI", async ({ page }) => {
  const b = await start(page);
  // Journey 3: the summary and what needs you; then a blocked ticket's why.
  await go(page, "/agents");
  await expect(page.getByRole("region", { name: "Spend" })).toBeVisible();
  await expect(page.getByRole("heading", { name: "Needs you" })).toBeVisible();
  await go(page, "/tasks");
  await page.getByRole("combobox", { name: /^Status/ }).selectOption("blocked");
  await page.getByRole("button", { name: "Apply" }).click();
  // Whether your store has a blocked ticket is read from the store (MROS_LIVE_EXPECT), never
  // inferred from the page: locator.isVisible() doesn't wait, so an unloaded list once read as none.
  const blockedRow = page.locator('[data-ticket][data-status="blocked"]').first();
  if (want.blockedTickets > 0) {
    await expect(blockedRow, `one of your store's ${want.blockedTickets} blocked tickets, listed`).toBeVisible({ timeout: 15_000 });
    await blockedRow.click();
    await expect(page.getByRole("complementary", { name: "Ticket inspector" }).locator("[data-why]").first()).toBeVisible();
    notes.push(`Journey 3: a blocked ticket's cause reached in two interactions (your store has ${want.blockedTickets})`);
  } else {
    await page.waitForLoadState("networkidle");
    await expect(page.locator('[data-ticket][data-status="blocked"]')).toHaveCount(0);
    notes.push("Journey 3: your store has no blocked ticket, so its two-interaction path is checked offline only");
  }
  // Journey 6: this start on the timeline, with what it recovered.
  await go(page, "/activity");
  const started = want.events.find((e: { kind: string }) => e.kind === "mros-started");
  expect(started, "this start's event").toBeTruthy();
  await page.locator(`[data-seq="${started.seq}"]`).first().click();
  await expect(page.getByRole("complementary", { name: "Event inspector" })).toContainText("mros-started");
  blocked.push(...b);
  if (notes.length) console.log(`I1-P1 notes: ${notes.join("; ")}`);
});

test("I1-P3, live: no write reached your app", async () => {
  // Every request but a read was aborted before it left the page.
  console.log(`I1-P3, live: ${blocked.length} writes blocked${blocked.length ? `: ${[...new Set(blocked)].join(", ")}` : ""}; none reached your app`);
  expect(blocked.every((x) => !x.startsWith("GET") && !x.startsWith("HEAD"))).toBe(true);
});

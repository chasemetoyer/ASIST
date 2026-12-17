// U1's gate, Part 3, item 5 (docs/U1-8-GATE.md): the six journeys in the rebuilt app, on your store, read-only.
// The app's own UI from its loopback server, opened read-only (live/app.ts): every request but a read is
// blocked before it leaves the page, and counted. Each screen is saved to MROS_LIVE_JOURNEYS_DIR (Claude's
// scratchpad, never committed) under a banner saying it's your store, read-only, in Claude's walk. Records are
// found by GET alone. A screen your store can't show is noted, never failed, and what a journey can't show
// without writing or spending is noted "not exercised".
import { test, expect, type Page } from "@playwright/test";
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { homedir } from "node:os";
import { join } from "node:path";
import { openReadOnly, port } from "./app.ts";

const OUT = process.env.MROS_LIVE_JOURNEYS_DIR ?? "";
const base = `http://127.0.0.1:${port}`;
const pane = (view: string) => `?pane=${encodeURIComponent(JSON.stringify({ kind: "home", view }))}`;
type Note = { journey: number; step: string; shown: boolean; note: string };
const notes: Note[] = [];

async function read<T = Record<string, unknown>>(page: Page, path: string): Promise<T> {
  const token = readFileSync(join(homedir(), "Library/Application Support/MROS/api-token"), "utf8").trim();
  const r = await page.request.get(`${base}${path}`, { headers: { "x-mros-token": token } });
  expect(r.ok(), `GET ${path}: ${r.status()}`).toBe(true);
  return (await r.json()) as T;
}

async function go(page: Page, path: string) {
  await page.goto(`${base}${path}`);
  await page.waitForLoadState("networkidle").catch(() => undefined);
  await page.evaluate(() => document.fonts?.ready);
  await page.waitForTimeout(600);
}

/** The screen as it stands, under a banner: your store, read-only, Claude's walk. */
async function shot(page: Page, journey: number, file: string, step: string) {
  await page.evaluate((text) => {
    document.getElementById("walk-banner")?.remove();
    if (!document.getElementById("walk-banner-style")) {
      const style = document.createElement("style");
      style.id = "walk-banner-style";
      style.textContent = "#root { height: calc(100% - 32px) !important; margin-top: 32px; }";
      document.head.appendChild(style);
    }
    const d = document.createElement("div");
    d.id = "walk-banner";
    d.setAttribute("aria-hidden", "true");
    d.textContent = text;
    Object.assign(d.style, { position: "fixed", top: "0", left: "0", right: "0", height: "32px", zIndex: "2147483647", display: "flex", alignItems: "center", padding: "0 12px", font: "600 13px/1 -apple-system, system-ui, sans-serif", background: "#1e3a5f", color: "#ffffff", whiteSpace: "nowrap", overflow: "hidden", textOverflow: "ellipsis" });
    document.body.appendChild(d);
    if (document.scrollingElement) document.scrollingElement.scrollTop = 0;
  }, `YOUR STORE, READ-ONLY · Claude's walk · Journey ${journey}: ${step}`);
  await page.waitForTimeout(300);
  await page.screenshot({ path: join(OUT, `${file}.png`), animations: "disabled", caret: "hide", mask: [page.getByRole("group", { name: /^Terminal/ }), page.locator("[data-private-path]")], maskColor: "#7f7f7f" });
  notes.push({ journey, step: file, shown: true, note: step });
}

/** One step: shown if it ran, noted with why if it couldn't. */
async function step(journey: number, name: string, body: () => Promise<void>) {
  try {
    await body();
  } catch (e) {
    notes.push({ journey, step: name, shown: false, note: (e as Error).message.split("\n")[0].slice(0, 300) });
  }
}

test("U1's six journeys in the rebuilt app, on your store, read-only (live)", async ({ page }) => {
  test.skip(!OUT, "MROS_LIVE_JOURNEYS_DIR names the folder for the screens");
  test.setTimeout(600_000);
  mkdirSync(OUT, { recursive: true });
  page.setDefaultTimeout(15_000);
  const { blocked } = await openReadOnly(page, "/activity");
  await page.getByRole("navigation", { name: "Main" }).waitFor();

  // What the walk opens, found by GET alone.
  const tickets = (await read<{ objectives: { root?: string; id?: string; title?: string }[] }>(page, "/api/tickets")).objectives ?? [];
  const research = (await read<{ objectives: { root: string; title?: string; projectId?: string | null }[] }>(page, "/api/research")).objectives ?? [];
  notes.push({ journey: 1, step: "research-objectives", shown: false, note: `${research.length} research objective(s) in your store, ${research.filter((o) => o.projectId).length} with a project` });
  const claims = (await read<{ records: { id: string }[] }>(page, "/api/research-memory?kind=claim&limit=40")).records ?? [];
  const experiments = (await read<{ experiments: { id: string }[] }>(page, "/api/experiments?limit=1")).experiments ?? [];
  const chats = (await read<{ chats: { id: string; projectId?: string }[] }>(page, "/api/chats")).chats ?? [];
  const chat = chats.find((c) => c.projectId);
  const chatPath = chat ? `/projects/${encodeURIComponent(chat.projectId!)}/chats/${encodeURIComponent(chat.id)}` : "";
  const root = research[0]?.root ?? tickets[0]?.root ?? tickets[0]?.id ?? "";

  // Journey 1: launching an objective. The form is shown unsent; launching needs your approval and spends.
  await step(1, "J1-1-the-objective-form", async () => {
    await go(page, "/agents");
    await page.getByRole("button", { name: "New objective" }).click();
    await page.getByRole("textbox", { name: "Title" }).waitFor();
    await shot(page, 1, "J1-1-the-objective-form", "the New objective form, empty and never sent");
  });
  await step(1, "J1-2-the-research-pane", async () => {
    if (!chatPath) throw new Error("no chat in your store to open the Research pane beside");
    await go(page, chatPath + pane("research"));
    const side = page.getByRole("complementary", { name: "Side panel" });
    await side.waitFor();
    await shot(page, 1, "J1-2-the-research-pane", "the Research pane beside your first chat: its project's research objectives");
    const inPane = research.find((o) => o.projectId && chatPath.includes(encodeURIComponent(o.projectId)));
    if (!inPane) throw new Error("this chat's project has no research objective, so the pane shows none; an objective's plan is also on its panel (J3-3)");
    await side.getByRole("button").filter({ hasText: inPane.title ?? "" }).first().click();
    await page.waitForTimeout(1200);
    await shot(page, 1, "J1-3-the-objectives-plan", "an objective in the Research pane: its plan, its stages and its records");
  });
  await step(1, "J1-4-research-memory", async () => {
    await go(page, "/memory");
    await shot(page, 1, "J1-4-research-memory", "Research Memory: your records and their standings");
  });
  notes.push({ journey: 1, step: "launching", shown: false, note: "not exercised: launching needs your approval and spends" });

  // Journey 2: a claim, whole, from your store's own records.
  await step(2, "J2-1-the-claim", async () => {
    if (!claims.length) throw new Error("no claim in your store");
    // The first claim with a stored passage (an inference has premises instead).
    let found = false;
    for (const c of claims.slice(0, 25)) {
      await go(page, `/memory?open=${encodeURIComponent(c.id)}`);
      if (await page.getByRole("button", { name: "Read the passage" }).count()) { found = true; break; }
    }
    if (!found) throw new Error("none of your first 25 claims has a stored passage to read");
    await shot(page, 2, "J2-1-the-claim", "a claim: its text, evidence, MROS's check, the judge's verdict, reviews and standing");
    await page.getByRole("button", { name: "Read the passage" }).first().click();
    await page.locator("[data-passage]").first().waitFor();
    await shot(page, 2, "J2-2-the-passage", "its stored passage, the quote marked");
    await page.getByRole("heading", { name: "Its citations" }).evaluate((el) => el.scrollIntoView({ block: "start" }));
    await shot(page, 2, "J2-3-its-citations", "its citations, as a graph and in words");
  });

  // Journey 3: monitoring work, whole, from your records and tickets.
  await step(3, "J3-1-at-a-glance", async () => {
    await go(page, "/agents");
    await shot(page, 3, "J3-1-at-a-glance", "the Control Center's summary: profiles, spend, and what needs you");
  });
  await step(3, "J3-2-blocked", async () => {
    const link = page.getByText(/^\d+ blocked tickets?$/).first();
    if (!(await link.count())) throw new Error("no blocked ticket in your store to follow");
    await link.click();
    await page.waitForTimeout(1000);
    await shot(page, 3, "J3-2-blocked", "one click on the blocked count: each blocked ticket's cause, in the Task Explorer");
  });
  await step(3, "J3-3-the-objective", async () => {
    if (!root) throw new Error("no objective in your store");
    await go(page, `/agents?ticket=${encodeURIComponent(root)}`);
    await shot(page, 3, "J3-3-the-objective", "your objective's panel: its tickets, their states, and its spend");
  });

  // Journey 4: an improvement. Past TaskBench runs and their cards, read; a request or adoption isn't made.
  await step(4, "J4-1-the-lineage", async () => {
    await go(page, "/harness");
    await shot(page, 4, "J4-1-the-lineage", "Harness Evolution: each profile's versions and where they came from");
  });
  await step(4, "J4-2-evidence", async () => {
    const version = page.locator("main").getByRole("button").filter({ hasText: /v\d|version/i }).first();
    await version.click();
    await page.locator("[data-evidence]").first().waitFor();
    await page.locator("[data-evidence]").first().evaluate((el) => el.scrollIntoView({ block: "start" }));
    await shot(page, 4, "J4-2-evidence", "a version's evidence: its turns, quality records, TaskBench runs and adoptions");
  });
  await step(4, "J4-3-past-runs", async () => {
    await go(page, "/harness");
    await page.getByRole("heading", { name: "Improvement requests" }).evaluate((el) => el.scrollIntoView({ block: "start" }));
    await shot(page, 4, "J4-3-past-requests", "your improvement requests: past TaskBench runs, their status and spend");
    const earlier = page.getByRole("heading", { name: "Earlier refinement runs" });
    if (await earlier.count()) {
      await earlier.evaluate((el) => el.scrollIntoView({ block: "start" }));
      await shot(page, 4, "J4-4-earlier-runs", "earlier refinement runs, with their results and cost");
    }
  });
  notes.push({ journey: 4, step: "request-or-adoption", shown: false, note: "not exercised: a request or an adoption is yours, on its own card" });

  // Journey 5: an experiment, if your store holds one.
  await step(5, "J5-1-the-experiments", async () => {
    await go(page, "/experiments");
    await shot(page, 5, "J5-1-the-experiments", "the Experiment Explorer: every project's experiments");
    if (!experiments.length) throw new Error("not exercised: your store holds no experiment");
    await go(page, `/experiments?open=${encodeURIComponent(experiments[0].id)}`);
    await shot(page, 5, "J5-2-an-experiment", "an experiment: its runs, each run's provenance and outcome");
  });

  // Journey 6: returning after an interruption. Marking it seen writes, so it isn't pressed.
  await step(6, "J6-1-since-you-were-away", async () => {
    await go(page, "/activity");
    const away = page.getByRole("region", { name: "Since you were away" });
    if (!(await away.count())) throw new Error("Activity shows no \"Since you were away\": nothing new since you last marked it seen");
    await shot(page, 6, "J6-1-since-you-were-away", "Activity's \"Since you were away\": what happened while you were away");
  });
  notes.push({ journey: 6, step: "mark-as-seen", shown: false, note: "not exercised: Mark as seen writes" });

  writeFileSync(join(OUT, "notes.json"), JSON.stringify({ notes, blocked }, null, 1));
  console.log(`u1-journeys: ${notes.filter((n) => n.shown).length} screens; ${blocked.length} writes blocked: ${JSON.stringify([...new Set(blocked)])}`);
  for (const n of notes.filter((x) => !x.shown)) console.log(`u1-journeys: J${n.journey} ${n.step}: ${n.note}`);
});

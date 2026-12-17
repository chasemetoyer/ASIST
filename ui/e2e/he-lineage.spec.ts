// U2.2: Harness Evolution (docs/U2-2-HARNESS-EVOLUTION.md §4), in WebKit on the throwaway MROS. At your store's
// volume: 30 versions shaped as yours (one root, three generations, a version with 14 made from it; 9 run by a
// profile now, 7 evaluated), names up to 108 characters, from intercepted reads (MOCKS, said in each test's
// name). The page's own text, its disclosures and its tests are the server's and the app's own.
import { test, expect, type Page } from "@playwright/test";
import { api, origin, state, tabTo } from "./helpers";

const DAY = 86_400_000;
const long = "the role's text and guardrails, revised after the judge held four claims in two stages, then checked again (a mock)";
const PROFILES = ["experimental-engineer", "h3-test-agent", "harness-optimizer", "hypothesis-scientist", "novelty-analyst", "paper-author", "research-critic", "research-scout", "results-analyst"];
/** A version's id from its key, one number each, so no two keys share one ("g2-1" and "g2-10" did, padded). */
const KEYS = new Map<string, string>();
const id = (s: string) => KEYS.get(s) ?? (KEYS.set(s, `hv_${String(KEYS.size + 1).padStart(32, "0")}`), KEYS.get(s)!);

/** The 30 versions, as `/api/harness-versions` gives them. */
function storeVersions() {
  const now = Date.now();
  const out: Record<string, unknown>[] = [];
  const add = (key: string, parent: string | null, at: number, status: string, held = false) => out.push({
    id: id(key), parentId: parent ? id(parent) : null, name: `${key}: ${long}`.slice(0, 108), digest: "f".repeat(64), createdAt: now - (60 - at) * DAY / 10, verified: true, status,
    files: 4, bytes: 2048, roles: ["proposer"], origins: [{ runId: `run_${"1".repeat(32)}`, task: "t1", mode: "agg", stage: "s1", kind: "candidate", accepted: true, adopted: false }],
    heldOut: held ? [{ runId: `run_${"2".repeat(32)}`, n: 12, meanPoints: 61.5, difference: 1.2, baselineVersionId: id("root"), ran: "this-version" }] : [],
  });
  let at = 0;
  add("root", null, at++, "draft");
  for (let i = 0; i < 7; i++) add(`g1-${i}`, "root", at++, "draft");
  for (let i = 0; i < 14; i++) add(`g2-${i}`, "g1-0", at++, [0, 1, 2, 5].includes(i) ? "evaluated" : i === 7 ? "rejected" : "draft", [0, 1, 2, 5].includes(i));
  add("g2-x", "g1-1", at++, "draft");
  for (let i = 0; i < 7; i++) add(`g3-${i}`, i < 4 ? "g2-0" : "g2-x", at++, [0, 1, 6].includes(i) ? "evaluated" : "draft", [0, 1, 6].includes(i));
  return out;
}
/** Each profile's version now: the seven of the first generation, then two more. */
const RUNS: Record<string, string> = Object.fromEntries(PROFILES.map((p, i) => [p, i < 7 ? `g1-${i}` : i === 7 ? "g2-3" : "g3-5"]));

async function storeVolume(page: Page) {
  const versions = storeVersions();
  await page.route((u) => u.pathname === "/api/harness-versions", (r) => (r.request().method() === "GET" ? r.fulfill({ json: { versions } }) : r.continue()));
  await page.route("**/api/agents/profiles", async (r) => {
    const response = await r.fetch();
    const json = await response.json();
    const profiles = json.profiles.map((p: { id: string }) => (RUNS[p.id] ? { ...p, setUp: true, active: { version: { id: id(RUNS[p.id]), name: `${RUNS[p.id]}: ${long}`.slice(0, 108), digest: null }, kind: "adopted", at: Date.now() - DAY } } : p));
    await r.fulfill({ response, json: { ...json, profiles } });
  });
  return versions;
}

/** Whether each element sits whole inside the first screen, the page not scrolled. */
async function inFirstScreen(page: Page, selector: string): Promise<string[]> {
  return page.evaluate((sel) => [...document.querySelectorAll<HTMLElement>(sel)].flatMap((el) => {
    const r = el.getBoundingClientRect();
    return r.top >= 0 && r.bottom <= innerHeight && r.width > 0 ? [] : [`${sel} "${el.innerText.slice(0, 40)}" at ${Math.round(r.top)}–${Math.round(r.bottom)} of ${innerHeight}`];
  }), selector);
}

test.afterAll(async ({ request }) => {
  await api(request, "PUT", "/api/settings", { theme: "system", density: "compact", textScale: 100 });
});

for (const [width, textScale, theme] of [[1280, 100, "light"], [1280, 100, "dark"], [1000, 90, "light"]] as const) {
  test(`the first screen, at your store's volume: the title, the line of state and the lineage's top, with no scroll (${width} px, ${textScale}%, ${theme}; the versions and profiles mocked)`, async ({ page, request }) => {
    await api(request, "PUT", "/api/settings", { theme, density: "compact", textScale });
    await page.setViewportSize({ width, height: 800 });
    await storeVolume(page);
    await page.goto(state().url);
    await page.goto(`${origin()}/harness`);
    await expect(page.locator("[data-state-line]")).toContainText("30 harness versions: 7 evaluated, 22 drafts, 1 rejected.");
    await expect(page.locator("[data-state-line]")).toContainText("9 profiles run one now.");
    await expect(page.locator("[data-lineage] > li").first()).toBeVisible();
    await page.waitForTimeout(300);
    expect(await page.locator("[data-scroll-region]").evaluate((el) => el.scrollTop)).toBe(0);
    const out = [
      ...(await inFirstScreen(page, "main h1, [data-state-line]")),
      ...(await inFirstScreen(page, "[data-lineage] > li:nth-child(-n+3)")),
    ];
    expect(out, `${width} px, ${textScale}%, ${theme}`).toEqual([]);
  });
}

test("the lineage at your store's volume: each version run now, evaluated or rejected on a row of its own, under the one it was made from; drafts folded, opened by the keyboard; the elbows (versions and profiles mocked)", async ({ page }) => {
  const versions = await storeVolume(page);
  await page.goto(state().url);
  await page.goto(`${origin()}/harness`);
  const lineage = page.locator("[data-lineage]");
  await expect(lineage.locator("> li").first()).toBeVisible();
  const kept = [...Object.values(RUNS), "g2-0", "g2-1", "g2-2", "g2-5", "g2-7", "g3-0", "g3-1", "g3-6"].map(id);
  for (const k of kept) await expect(lineage.locator(`> li[data-version-id="${k}"]`)).toHaveCount(1);
  // Each row a level in from the version it was made from, right under its siblings' line.
  const rows = await lineage.locator("> li").evaluateAll((lis) => lis.map((li) => ({ id: li.getAttribute("data-version-id"), depth: Number(li.getAttribute("data-depth")), kind: li.getAttribute("data-lineage-row"), elbow: li.querySelector("[data-elbow]")?.getAttribute("data-elbow") ?? null })));
  const parent = new Map(versions.map((v) => [v.id as string, v.parentId as string | null]));
  rows.forEach((r, i) => {
    if (r.kind !== "version" || !parent.get(r.id!)) return;
    const p = rows.findIndex((x) => x.id === parent.get(r.id!));
    expect(p, `${r.id} after its parent`).toBeLessThan(i);
    expect(r.depth).toBe(rows[p].depth + 1);
    expect(r.elbow).not.toBeNull();
  });
  // The folds: their counts with the rows of their own make all 30.
  const folds = lineage.locator('> li[data-lineage-row="fold"]');
  const counts = await folds.locator("[data-fold]").evaluateAll((bs) => bs.map((b) => Number(/\+(\d+)/.exec(b.textContent ?? "")?.[1] ?? 0)));
  expect(rows.filter((r) => r.kind === "version").length + counts.reduce((a, b) => a + b, 0)).toBe(30);
  // A fold opens from the keyboard and names each of its drafts; the version's detail opens from its row.
  const fold = folds.first().locator("[data-fold]");
  await tabTo(page, fold);
  await page.keyboard.press("Enter");
  await expect(fold).toHaveAttribute("aria-expanded", "true");
  await expect(folds.first().locator("[data-folded] > li")).toHaveCount(counts[0]);
  // Who runs each version now, in its row.
  await expect(lineage.locator(`> li[data-version-id="${id("g2-3")}"] [data-runs-on]`)).toHaveText(/^runs on /);
  await expect(lineage.locator(`> li[data-version-id="${id("g2-0")}"]`)).toContainText("held out +1.2 vs base (n = 12)");
});

test("the infrastructure check and how it works are behind disclosures that say their state; each explanation keeps its first sentence; every one opens from the keyboard, and with all of them open the page holds every line it held", async ({ page }) => {
  await page.goto(state().url);
  await page.goto(`${origin()}/harness`);
  const demo = page.locator("[data-he-demo]");
  await expect(demo.locator("[data-demo-state]")).toContainText(/Colima worker (running|stopped|not installed)/);
  await expect(demo.locator("[data-demo-state]")).toContainText(/newest demo run|no demo run yet/);
  await expect(page.getByRole("heading", { name: "Deterministic pipeline check" })).toBeVisible();
  // Closed at first: each explanation shows its first sentence, the pipeline check and how it works their summaries.
  for (const d of await page.locator("[data-he-demo], [data-he-how], [data-explained] details").all()) await expect(d).not.toHaveAttribute("open", "");
  await expect(page.locator("[data-explained]")).toHaveCount(3);
  for (const summary of [demo.locator("> summary"), page.locator("[data-he-how] > summary"), ...(await page.locator("[data-explained] summary").all())]) {
    await tabTo(page, summary);
    await page.keyboard.press("Enter");
  }
  // U2.2's own disclosures, each open now (the canary's older ones, "The control" and "The canary", are U1's).
  for (const d of await page.locator("[data-he-demo], [data-he-how], [data-explained] details").all()) await expect(d).toHaveAttribute("open", "");
  const text = await page.locator("main").innerText();
  for (const line of [
    "Workflow", "Integrity rules", "Held-out tasks are never shown to candidates during Propose or Probe.",
    "Harness² adapts the version on the development tasks", "Each run needs your approval, and nothing reaches a profile without its own adoption approval.",
    "A version never changes: its status and scores are added to it", "MROS writes two deliverables",
    "It verifies the Harness² pipeline and this integration.", "Harness² source",
  ]) expect(text, line).toContain(line);
});

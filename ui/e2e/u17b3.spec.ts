// U1.7, batch 3 (docs/U1-7-PERFORMANCE.md §3.4): a long run log, file preview or Harness² diff (past 2,000 lines)
// drawn line by line, only the lines in view, with Copy all; up to 2,000 lines, as before. In WebKit on the
// throwaway MROS; the long texts are answered in flight (A MOCK, said in each test's name).
import { test, expect, type APIRequestContext, type Page } from "@playwright/test";
import { api, origin, setUp, state } from "./helpers";
import { experimentMocks, fileMocks } from "./paneMocks";

test.afterEach(async ({ page }) => {
  await page.unrouteAll({ behavior: "ignoreErrors" });
});

const pane = (view: string) => `?pane=${encodeURIComponent(JSON.stringify({ kind: "home", view }))}`;
const panel = (page: Page) => page.getByRole("complementary", { name: "Side panel" });
async function projectWithChat(request: APIRequestContext) {
  const project = (await api(request, "POST", "/api/projects", { name: `U1.7 long text ${Date.now()}` })).project as { id: string; name: string };
  const chat = (await api(request, "POST", `/api/projects/${project.id}/chats`, {})).chat as { id: string };
  return { project, path: `/projects/${encodeURIComponent(project.id)}/chats/${encodeURIComponent(chat.id)}` };
}
async function open(page: Page, path: string) {
  await page.goto(state().url);
  await page.goto(`${origin()}${path}`);
}
/** What Copy all puts on the clipboard, kept in the page. */
async function clipboard(page: Page) {
  await page.addInitScript(() => {
    const kept = window as unknown as { copied: string | null };
    kept.copied = null;
    Object.defineProperty(navigator, "clipboard", { configurable: true, value: { writeText: async (t: string) => void (kept.copied = t) } });
  });
}
const lines = (n: number, line: (i: number) => string) => Array.from({ length: n }, (_, i) => line(i + 1)).join("\n");

test("A run log past 2,000 lines is drawn line by line, only those in view, kept at its newest line, with Copy all; at 2,000 lines it's the plain log as before (the logs a mock)", async ({ page, request }) => {
  await clipboard(page);
  const { project, path } = await projectWithChat(request);
  const experiments = await experimentMocks(page, project.id);
  // Under the page's 512 KB cap on a log (I1.3), so the view holds all of it.
  const long = { id: `run_${"3".repeat(32)}`, n: 15_000 };
  const short = { id: `run_${"4".repeat(32)}`, n: 2_000 };
  const text = { [long.id]: lines(long.n, (i) => `step ${i} loss=${(1 / i).toFixed(6)}`), [short.id]: lines(short.n, (i) => `step ${i}`) };
  const run = (id: string, experimentId: string) => ({ id, experimentId, status: "done", exitCode: 0, sourceRev: "0123456789abcdef", backend: "local", command: "python3 run.py", logPath: "/synthetic", metrics: {}, failure: null, startedAt: Date.now() - 60_000, finishedAt: Date.now(), manifest: {}, cancelRequested: false });
  await page.route(`**/api/experiments/${experiments[0].id}/runs`, (r) => r.fulfill({ json: { runs: [run(long.id, experiments[0].id)] } }));
  await page.route(`**/api/experiments/${experiments[1].id}/runs`, (r) => r.fulfill({ json: { runs: [run(short.id, experiments[1].id)] } }));
  for (const id of [long.id, short.id]) {
    await page.route(`**/api/runs/${id}/log?*`, (r) => {
      const offset = Number(new URL(r.request().url()).searchParams.get("offset") ?? 0);
      return r.fulfill({ json: { text: text[id].slice(offset), offset: text[id].length, done: true } });
    });
  }
  await open(page, path + pane("experiments"));
  await panel(page).getByRole("button", { name: experiments[0].title, exact: true }).click();
  const log = page.locator("[data-dock]").getByRole("region", { name: "Run log" });
  await expect(log).toBeVisible();
  await expect(page.locator("[data-dock] [data-long-text]")).toContainText("15,000 lines");
  // Kept at its newest line, and only a window of lines drawn.
  await expect(log.locator(`[data-line="${long.n}"]`)).toBeVisible();
  expect(await log.locator("[data-line]").count()).toBeLessThan(200);
  await expect(log.locator(`[data-line="${long.n}"]`)).toHaveText(`step ${long.n} loss=${(1 / long.n).toFixed(6)}`);
  // Scrolled to its start, the first lines are drawn instead.
  await log.evaluate((el) => (el.scrollTop = 0));
  await expect(log.locator('[data-line="1"]')).toHaveText("step 1 loss=1.000000");
  await expect(log.locator(`[data-line="${long.n}"]`)).toHaveCount(0);
  // Copy all copies every line.
  await page.locator("[data-dock] [data-long-text]").getByRole("button", { name: "Copy all" }).click();
  await expect(page.locator("[data-dock] [data-long-text]").getByRole("button", { name: "Copied" })).toBeVisible();
  expect(await page.evaluate(() => (window as unknown as { copied: string }).copied)).toBe(text[long.id]);
  // At 2,000 lines: the plain log, as before.
  await panel(page).getByRole("button", { name: experiments[1].title, exact: true }).click();
  const plain = page.locator("[data-dock]").getByRole("region", { name: "Run log" });
  await expect(plain).toContainText("step 2000");
  expect(await plain.evaluate((el) => el.tagName)).toBe("PRE");
  // The long log's tab stays open, hidden behind this one (the dock keeps its tabs mounted).
  await expect(page.locator("[data-dock] [data-long-text]").filter({ visible: true })).toHaveCount(0);
});

test("A file past 2,000 lines is previewed line by line, its lines unwrapped so the view scrolls sideways, with Copy all; a short file as before (the files a mock)", async ({ page, request }) => {
  await clipboard(page);
  const { project, path } = await projectWithChat(request);
  await fileMocks(page, project.id);
  const text = lines(30_000, (i) => (i === 17 ? `# the widest line, words that could wrap: ${"word ".repeat(80)}` : `value_${i} = ${i * 2}`));
  await page.route(`**/api/projects/${project.id}/file?*`, (r) => r.fulfill({ json: { path: "run.py", text, bytes: text.length, truncated: false } }));
  await open(page, path + pane("files"));
  await panel(page).getByRole("button", { name: "run.py" }).click();
  const view = panel(page).getByRole("region", { name: "run.py" });
  await expect(view.locator('[data-line="1"]')).toHaveText("value_1 = 2");
  expect(await view.locator("[data-line]").count()).toBeLessThan(200);
  // Its lines don't wrap: it scrolls sideways.
  expect(await view.evaluate((el) => el.scrollWidth > el.clientWidth + 100)).toBe(true);
  await view.evaluate((el) => (el.scrollTop = el.scrollHeight));
  await expect(view.locator('[data-line="30000"]')).toHaveText("value_30000 = 60000");
  await panel(page).locator("[data-long-text]").getByRole("button", { name: "Copy all" }).click();
  await expect.poll(() => page.evaluate(() => (window as unknown as { copied: string | null }).copied)).toBe(text);
});

test("A Harness² diff past 2,000 lines is drawn line by line, each line marked added, removed or the same as before; a short one as before (the diff a mock)", async ({ page, request }) => {
  await setUp(request, "novelty-analyst");
  const profile = await api(request, "GET", "/api/agents/profiles/novelty-analyst");
  const versionId = (profile.profile?.active?.version?.id ?? profile.active?.version?.id) as string;
  const version = (await api(request, "GET", `/api/harness-versions/${versionId}`)).version as { name: string };
  const long = ["--- a/prompt.md", "+++ b/prompt.md", "@@ -1,3000 +1,3000 @@", ...Array.from({ length: 6000 }, (_, i) => (i % 3 === 0 ? `-old line ${i}` : i % 3 === 1 ? `+new line ${i}` : ` same line ${i}`))].join("\n");
  const short = "--- a/notes.md\n+++ b/notes.md\n@@ -1 +1 @@\n-before\n+after";
  await page.route((u) => u.pathname === `/api/harness-versions/${versionId}/diff`, (r) => r.fulfill({ json: {
    version: { id: versionId, name: version.name }, against: null, unchanged: 3, truncated: false,
    files: [
      { path: "prompt.md", role: "prompt", status: "changed", beforeBytes: 1, afterBytes: 1, diff: long },
      { path: "notes.md", role: "notes", status: "changed", beforeBytes: 1, afterBytes: 1, diff: short },
    ],
  } }));
  await open(page, "/harness");
  await page.getByRole("button").filter({ hasText: version.name }).first().click();
  const view = page.getByRole("region", { name: "The diff of prompt.md" });
  await expect(view).toBeVisible();
  expect(await view.locator("[data-line]").count()).toBeLessThan(200);
  await expect(view.locator('[data-line="4"]')).toHaveAttribute("data-diff", "removed");
  await expect(view.locator('[data-line="5"]')).toHaveAttribute("data-diff", "added");
  await expect(view.locator('[data-line="6"]')).toHaveAttribute("data-diff", "same");
  await expect(view.locator('[data-line="1"]')).toHaveAttribute("data-diff", "same");
  await expect(view.locator('[data-line="5"]')).toHaveClass(/border-green/);
  // The short one, as before.
  await expect(page.locator('pre [data-diff="added"]').filter({ hasText: "+after" })).toBeVisible();
});

test("A long log at 130% text in both themes: each line as tall as its text (measured, never cut), and axe finds nothing serious (the log a mock)", async ({ page, request }) => {
  const { project, path } = await projectWithChat(request);
  const experiments = await experimentMocks(page, project.id);
  const id = `run_${"5".repeat(32)}`;
  const text = lines(5_000, (i) => `step ${i}`);
  await page.route(`**/api/experiments/${experiments[0].id}/runs`, (r) => r.fulfill({ json: { runs: [{ id, experimentId: experiments[0].id, status: "done", exitCode: 0, sourceRev: "0123456789abcdef", backend: "local", command: "python3 run.py", logPath: "/synthetic", metrics: {}, failure: null, startedAt: Date.now() - 60_000, finishedAt: Date.now(), manifest: {}, cancelRequested: false }] } }));
  await page.route(`**/api/runs/${id}/log?*`, (r) => r.fulfill({ json: { text: Number(new URL(r.request().url()).searchParams.get("offset") ?? 0) ? "" : text, offset: text.length, done: true } }));
  const { default: AxeBuilder } = await import("@axe-core/playwright");
  try {
    await api(request, "PUT", "/api/settings", { density: "comfortable", textScale: 130 });
    for (const theme of ["light", "dark"] as const) {
      await api(request, "PUT", "/api/settings", { theme });
      await open(page, path + pane("experiments"));
      await panel(page).getByRole("button", { name: experiments[0].title, exact: true }).click();
      const log = page.locator("[data-dock]").getByRole("region", { name: "Run log" });
      await expect(log.locator('[data-line="5000"]')).toBeVisible();
      await expect(page.locator("html")).toHaveAttribute("data-text-scale", "130");
      const cut = await log.locator("[data-line]").evaluateAll((els) => els.filter((el) => el.scrollHeight > el.clientHeight + 1 || el.getBoundingClientRect().height < parseFloat(getComputedStyle(el).fontSize)).length);
      expect(cut).toBe(0);
      const r = await new AxeBuilder({ page }).include("[data-dock]").analyze();
      expect(r.violations.filter((v) => v.impact === "serious" || v.impact === "critical").map((v) => `${v.id}: ${v.nodes.map((n) => n.target.join(" ")).join("; ")}`), theme).toEqual([]);
    }
  } finally {
    await api(request, "PUT", "/api/settings", { theme: "system", density: "compact", textScale: 100 });
  }
});

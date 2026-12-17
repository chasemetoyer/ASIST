// U1.7, batch 2 (docs/U1-7-PERFORMANCE.md §3.2, §3.3): one fetch per query for one change, and the polls the
// events already cover removed from the Agents and Harness pages. In WebKit on the throwaway MROS.
import { test, expect, type Page } from "@playwright/test";
import { api, forgetViews, origin, scripted, setUp, state } from "./helpers";

test.afterEach(async ({ page, request }) => {
  await page.unrouteAll({ behavior: "ignoreErrors" });
  await forgetViews(request);
});

async function open(page: Page, path: string) {
  await page.goto(state().url);
  await page.goto(`${origin()}${path}`);
}
const blocks = { attempts: [{ report: { kind: "ready", summary: "planned", followUps: [{ title: "Gather the data", objective: "Find the data" }, { title: "Use the data", objective: "Use it" }] } }], children: { attempts: [{ report: { kind: "blocked", summary: "stuck", reason: "no data for this part" } }] } };

/** The API reads a page makes from now on, each as its path and query. */
function reads(page: Page) {
  const asked: string[] = [];
  page.on("request", (r) => {
    const u = new URL(r.url());
    if (r.method() === "GET" && u.pathname.startsWith("/api/")) asked.push(u.pathname + u.search);
  });
  return asked;
}

test("One change, one fetch per query: a ticket cancelled while Tasks shows it in its inspector is read again once for the list and once for the ticket, though the stream and the catch-up both name them (real)", async ({ page, request }) => {
  const root = await scripted(request, "U1.7 one fetch", blocks, ["done", "blocked"]);
  await expect.poll(async () => ((await api(request, "GET", `/api/tickets?objective=${root}&limit=100`)).tickets as { status: string }[]).filter((t) => t.status === "blocked").length, { timeout: 30_000 }).toBe(2);
  const blocked = ((await api(request, "GET", `/api/tickets?objective=${root}&limit=100`)).tickets as { ticket: { id: string }; status: string }[]).find((t) => t.status === "blocked")!.ticket.id;
  await open(page, `/tasks?open=${blocked}`);
  await expect(page.getByRole("complementary", { name: "Ticket inspector" })).toBeVisible();
  await page.waitForTimeout(2500);
  const asked = reads(page);
  await api(request, "POST", `/api/tickets/${blocked}/cancel`, undefined, true);
  await expect(page.getByRole("complementary", { name: "Ticket inspector" }).locator('[data-why="cancelled"]').first()).toBeVisible({ timeout: 10_000 });
  await page.waitForTimeout(2000);
  const count = (re: RegExp) => asked.filter((a) => re.test(a)).length;
  expect({ list: count(/^\/api\/tickets\?all=1/), ticket: count(new RegExp(`^/api/tickets/${blocked}$`)) }, asked.join("\n")).toEqual({ list: 1, ticket: 1 });
});

test("The polls the events already cover are gone (I1-D3): with the page's clock run 40 s or more ahead, a ticket's diagnoses and the notices on the Agent Control Center, a profile's drafts, and Harness Evolution's versions are read once, not on a timer; polls that are kept still run (real; the event stream held off, so only a timer can read)", async ({ page, request }) => {
  const root = await scripted(request, "U1.7 quiet", blocks, ["done", "blocked"]);
  await expect.poll(async () => ((await api(request, "GET", `/api/tickets?objective=${root}&limit=100`)).tickets as { status: string }[]).filter((t) => t.status === "blocked").length, { timeout: 30_000 }).toBe(2);
  const blocked = ((await api(request, "GET", `/api/tickets?objective=${root}&limit=100`)).tickets as { ticket: { id: string }; status: string }[]).find((t) => t.status === "blocked")!.ticket.id;
  await setUp(request, "novelty-analyst");
  await page.clock.install();
  // No events: another test's objective moving on would refresh these through the catch-up, which isn't a timer.
  await page.route((u) => u.pathname === "/api/events", (r) => r.abort());
  const asked = reads(page);
  /** What the page reads while its clock runs `ms` ahead, once its first reads are done: in 2.5 s steps, each
   *  with a moment of real time, so a read a timer starts can finish before the next (react-query skips a
   *  refetch while one is under way). */
  const over = async (ms: number) => {
    await page.waitForTimeout(1500);
    const from = asked.length;
    for (let run = 0; run < ms; run += 2500) {
      await page.clock.runFor(2500);
      await page.waitForTimeout(200);
    }
    await page.waitForTimeout(800);
    return asked.slice(from);
  };
  // The Control Center, a ticket's panel open: its diagnoses, and the notices.
  await open(page, `/agents?ticket=${blocked}`);
  await expect.poll(() => asked.some((a) => a === `/api/tickets/${blocked}/diagnoses`), { timeout: 10_000 }).toBe(true);
  const agents = await over(40_000);
  expect(agents.filter((a) => a.endsWith("/diagnoses")), agents.join("\n")).toEqual([]);
  expect(agents.filter((a) => a.includes("kind=engine-notice")), agents.join("\n")).toEqual([]);
  // A poll that's kept still runs: the engine's status, whose dispatcher count moves with no event.
  expect(agents.filter((a) => a === "/api/engine").length).toBeGreaterThan(1);
  // A profile's drafts.
  await open(page, "/agents?profile=novelty-analyst");
  await expect.poll(() => asked.some((a) => a.endsWith("/agents/profiles/novelty-analyst/drafts")), { timeout: 10_000 }).toBe(true);
  const profile = await over(40_000);
  expect(profile.filter((a) => a.endsWith("/drafts")), profile.join("\n")).toEqual([]);
  // Harness Evolution's versions (their timer was 30 s).
  await open(page, "/harness");
  await expect.poll(() => asked.some((a) => a === "/api/harness-versions"), { timeout: 10_000 }).toBe(true);
  const harness = await over(65_000);
  expect(harness.filter((a) => a === "/api/harness-versions"), harness.join("\n")).toEqual([]);
  // Kept: Harness²'s status, which only its own commands can see.
  expect(harness.filter((a) => a === "/api/harness2/status").length).toBeGreaterThan(1);
});

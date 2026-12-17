// I1.5: the Task Explorer in WebKit (docs/I1-PLAN.md § I1.5; I1-K1, I1-K2, I1-V1, I1-D3).
import { test, expect } from "@playwright/test";
import { api, forgetViews, origin, quietRequests, readAll, scripted, seriousViolations, state } from "./helpers";

// U1.6: the filters a test applies are kept in your layout; put back to none, so the next test isn't filtered.
test.afterEach(async ({ request }) => forgetViews(request));

const plan = {
  attempts: [{ report: { kind: "ready", summary: "planned", followUps: [{ title: "Gather the data", objective: "Find the data" }, { title: "Use the data", objective: "Use it", dependsOn: [0] }] } }],
  children: { attempts: [{ report: { kind: "blocked", summary: "stuck", reason: "no data for this part" } }] },
};

test("every ticket of an objective, an agent's titles marked, a blocked cause in two interactions, every field shown, the tree; axe; quiet", async ({ page, request }) => {
  const root = await scripted(request, "Task explorer", plan, ["done", "blocked"]);
  await expect.poll(async () => (await api(request, "GET", `/api/tickets?objective=${root}`)).count, { timeout: 30_000 }).toBe(3);
  // Its follow-up blocks a moment after it exists: wait for that, not only for the count.
  await expect.poll(async () => ((await api(request, "GET", `/api/tickets?objective=${root}&limit=100`)).tickets as { status: string }[]).some((t) => t.status === "blocked"), { timeout: 30_000 }).toBe(true);
  const listed = await api(request, "GET", `/api/tickets?objective=${root}&limit=100`);
  const blockedChild = (listed.tickets as { ticket: { id: string; title: string }; status: string }[]).find((t) => t.status === "blocked");
  expect(blockedChild, JSON.stringify(listed)).toBeTruthy();

  await page.goto(state().url);
  await page.goto(`${origin()}/tasks`);
  await page.getByLabel("Objective", { exact: true }).fill(root);
  await page.getByRole("button", { name: "Apply" }).click();
  const list = page.getByRole("list", { name: "Tasks" });
  await expect(list.locator("[data-ticket]").first()).toBeVisible();
  expect((await readAll(list, "data-ticket")).sort()).toEqual((listed.tickets as { ticket: { id: string } }[]).map((t) => t.ticket.id).sort());
  // The follow-ups' titles are the agent's words.
  await expect(list.locator('[data-ticket] [data-fact="reported"]')).toHaveCount(2);

  // I1-K2: the blocked ticket's cause in two interactions: its row, and it is there.
  await list.locator(`[data-ticket="${blockedChild!.ticket.id}"]`).click();
  const inspector = page.getByRole("complementary", { name: "Ticket inspector" });
  await expect(inspector.getByTestId("ticket-cause")).toHaveText("no data for this part");
  await expect(inspector.getByText("(the agent's words)")).toBeVisible();
  await expect(inspector.locator('[data-why="blocked"]')).toContainText("the agent, reported");

  // I1-K1: every field the detail returns is shown in the inspector.
  const detail = await api(request, "GET", `/api/tickets/${blockedChild!.ticket.id}`);
  for (const key of Object.keys(detail)) await expect(inspector.locator(`[data-field="${key}"]`), key).toHaveCount(1);
  for (const key of Object.keys(detail.ticket.ticket)) await expect(inspector.locator(`[data-field="ticket.${key}"]`), `ticket.${key}`).toHaveCount(1);
  // U2.3: shown, not only present: with each of the record's disclosures open, every section and field is visible.
  for (const summary of await inspector.locator("[data-record] > summary").all()) await summary.click();
  for (const key of Object.keys(detail)) await expect(inspector.locator(`[data-field="${key}"]`), `${key} visible`).toBeVisible();
  for (const key of Object.keys(detail.ticket.ticket)) await expect(inspector.locator(`[data-field="ticket.${key}"]`), `ticket.${key} visible`).toBeVisible();

  // Its family opens another ticket's inspector.
  await inspector.locator('[data-field="tree"]').getByRole("button", { name: "Task explorer" }).click();
  await expect(inspector.getByRole("heading", { level: 2 })).toHaveText("Task explorer");

  expect(await seriousViolations(page)).toEqual([]);
  expect(await quietRequests(page)).toEqual([]);

  // The tree.
  await page.getByRole("button", { name: "Tree" }).click();
  const tree = page.getByRole("list", { name: "The objective's tickets, as a tree" });
  await expect(tree.getByRole("listitem")).toHaveCount(3);
});

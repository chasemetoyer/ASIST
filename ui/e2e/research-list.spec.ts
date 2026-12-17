// After U1 (your decision at U1.5, made after U1's gate): the research list never fails whole.
// - Real: with the test builds' synthetic objectives in the store, the list answers and the Research pane shows
//   no error. Before, the list failed whole ("mandate md_synthetic not found"), and U1.4's approved images of the
//   Research pane show that error.
// - Against an intercepted list (a mock): an objective MROS couldn't read shows in its project's pane, marked,
//   with MROS's reason, never as "Not started"; and, in any project or none, in the Agent Control Center's
//   "Needs you". One with no project shows in no Research pane, where the list's whole failure used to show.
import { test, expect, type APIRequestContext, type Page } from "@playwright/test";
import { api, origin, state } from "./helpers";

const pane = (view: string) => `?pane=${encodeURIComponent(JSON.stringify({ kind: "home", view }))}`;

async function open(page: Page, url: string) {
  await page.goto(state().url);
  await page.goto(url);
}

async function projectChat(request: APIRequestContext, name: string): Promise<{ project: string; chat: string }> {
  const p = await api(request, "POST", "/api/projects", { name });
  const project = (p.project ?? p).id as string;
  const c = await api(request, "POST", `/api/projects/${project}/chats`, {});
  return { project, chat: (c.chat ?? c).id as string };
}

test("the research list answers with the test builds' synthetic objectives in the store, and the Research pane shows no error (real)", async ({ page, request }) => {
  const f = await api(request, "POST", "/api/test/synthetic/memory");
  const list = (await api(request, "GET", "/api/research")) as { objectives: { root: string; unreadable?: string }[] };
  expect(list.objectives.map((o) => o.root), "a synthetic objective's mandate isn't a research plan").not.toContain(f.root);
  expect(list.objectives.filter((o) => o.unreadable), "nothing in this store is unreadable").toEqual([]);
  const { project, chat } = await projectChat(request, "Research list fixture");
  await open(page, `${origin()}/projects/${encodeURIComponent(project)}/chats/${encodeURIComponent(chat)}${pane("research")}`);
  const research = page.getByRole("region", { name: "Research" }).or(page.locator('section[aria-label="Research"]')).first();
  await expect(research.getByText("No research objective in this project.")).toBeVisible();
  await expect(research).not.toContainText("not found");
});

test("an objective MROS couldn't read shows in its project's pane, marked, with MROS's reason, never as Not started (against an intercepted list, a mock)", async ({ page, request }) => {
  const { project, chat } = await projectChat(request, "Unreadable fixture");
  const root = `tk_${"c".repeat(32)}`;
  const reason = `mandate md_${"d".repeat(32)} does not verify: it was changed outside MROS`;
  await page.route("**/api/research", (r) => r.fulfill({ json: { objectives: [{ root, title: "Unreadable fixture (synthetic)", projectId: project, createdAt: Date.now(), unreadable: reason }] } }));
  await open(page, `${origin()}/projects/${encodeURIComponent(project)}/chats/${encodeURIComponent(chat)}${pane("research")}`);
  const line = page.locator(`[data-objective-line="${root}"]`);
  await expect(line).toContainText("MROS couldn't read it:");
  await expect(line).toContainText("does not verify: it was changed outside MROS");
  await expect(line).not.toContainText("Not started");
});

test("an objective MROS couldn't read, with no project, waits on you in the Overview's Needs you (the Agent Control Center's until U2.1; against an intercepted list, a mock)", async ({ page }) => {
  const root = `tk_${"e".repeat(32)}`;
  const reason = `mandate md_${"f".repeat(32)} does not verify: it was changed outside MROS`;
  await page.route("**/api/research", (r) => r.fulfill({ json: { objectives: [{ root, title: "Unreadable, no project (synthetic)", projectId: null, createdAt: Date.now(), unreadable: reason }] } }));
  await open(page, `${origin()}/overview`);
  const needs = page.getByRole("region", { name: "Needs you" });
  const item = needs.locator(`[data-needs="/agents?ticket=${root}"]`);
  await expect(item).toContainText("MROS couldn't read the research objective “Unreadable, no project (synthetic)”");
  await expect(item).toContainText("does not verify: it was changed outside MROS");
});

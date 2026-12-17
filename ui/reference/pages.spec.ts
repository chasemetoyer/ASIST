// U1.0: a reference screenshot of every page and pane of today's app, in dark and in light, taken
// in WebKit on the throwaway MROS with synthetic fixtures (docs/U1-PLAN.md § U1.0). U1.4 takes its
// "after" images with the same spec and fixtures (docs/U1-4-VIEWS.md §7): its page list follows U1.3
// (a terminal link opens the dock; Customize is Skills, on the same route), each page is captured whole
// (the window grows to its content, since the app scrolls inside its own panes), and
// MROS_REFERENCE_PAGES names the pages to take (all when unset). U1.4 adds a view's opened states
// (an inspector, a detail), which U1.0 didn't take, so they have no "before". Each image's
// theme is set two ways, by the stored preference and by the system's, and checked on <html>
// before the shot, so following the system can't pick the other theme. The images are written to
// MROS_REFERENCE_DIR with their SHA-256 sums; nothing here writes to your store.
import { test, expect, type Page } from "@playwright/test";
import { createHash } from "node:crypto";
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { api, origin, scripted, setUp, state } from "../e2e/helpers";
import { calibrationCardMock, experimentMocks, fileMocks, researchMocks, TITLE } from "../e2e/paneMocks";

const OUT = process.env.MROS_REFERENCE_DIR ? resolve(process.env.MROS_REFERENCE_DIR) : "";
const THEMES = ["dark", "light"] as const;
// U1.6 (docs/U1-6-CUSTOMIZATION.md §5): MROS_REFERENCE_LAYOUT runs the same pages and opened states at other
// text sizes and densities ("130:compact,90:comfortable", …), in the light theme at 1280 × 800, and checks
// each page's layout instead of taking its image. Unset, the run is as before.
const LAYOUT = (process.env.MROS_REFERENCE_LAYOUT ?? "").split(",").map((x) => x.trim()).filter(Boolean).map((x) => {
  const [scale, density] = x.split(":");
  return { textScale: Number(scale), density: density === "comfortable" ? "comfortable" : "compact" };
});
// U1.6: MROS_REFERENCE_MOTION ("switch", "system", or both) walks the same states with motion reduced, by
// your switch or by the system's own setting, and checks that nothing on any of them still moves.
const MOTION = (process.env.MROS_REFERENCE_MOTION ?? "").split(",").map((x) => x.trim()).filter((x) => x === "switch" || x === "system");
// U1.8's gate (docs/U1-8-GATE.md, 1b item 1, U1-A1): MROS_REFERENCE_AXE ("100,130") runs axe on the same pages and
// opened states, in both themes, at each text size named (130% in the comfortable density), and fails on any
// serious or critical violation.
const AXE = (process.env.MROS_REFERENCE_AXE ?? "").split(",").map((x) => Number(x.trim())).filter((x) => [90, 100, 110, 120, 130].includes(x));
async function stillMoving(page: Page): Promise<string[]> {
  return page.evaluate(() => [...document.querySelectorAll("*")].flatMap((el) =>
    ["", "::before", "::after"].flatMap((pseudo) => {
      const cs = getComputedStyle(el, pseudo || null);
      const moving = cs.animationName !== "none" || cs.transitionDuration.split(",").some((d) => parseFloat(d) > 0);
      return moving ? [`${el.tagName.toLowerCase()}${pseudo}.${String((el as HTMLElement).className).slice(0, 40)} ${cs.animationName} ${cs.transitionDuration}`] : [];
    })));
}
/** What breaks a layout: a scrolling box wider than itself (code and tab strips scroll by design, and a
 *  data grid may: WCAG 1.4.10 excepts data tables); a box that hides its overflow and cuts its text, down
 *  or sideways (a one-line cut with an ellipsis, and a line clamp, are design), or an ellipsis left under
 *  three characters' room; a fixed-height row whose content is taller than it. The terminal's and the graphs' own
 *  renderers are left out: they draw inside their boxes by their own rules. */
async function layoutBreaks(page: Page): Promise<string[]> {
  return page.evaluate(() => {
    const out: string[] = [];
    // The page itself never scrolls: the app scrolls inside its own panes. Something taller than the window
    // (an absolutely placed element that escapes its pane, say) would let a jump scroll the whole app.
    const doc = document.scrollingElement!;
    if (doc.scrollHeight > innerHeight + 1 || doc.scrollWidth > innerWidth + 1) out.push(`the page itself can scroll: ${doc.scrollWidth}×${doc.scrollHeight} in ${innerWidth}×${innerHeight}`);
    const desc = (el: HTMLElement) => `${el.tagName.toLowerCase()}.${String(el.className).trim().split(/\s+/).slice(0, 5).join(".")} "${(el.textContent ?? "").trim().replace(/\s+/g, " ").slice(0, 50)}"`;
    for (const el of document.querySelectorAll<HTMLElement>("body *")) {
      if (el.closest("[data-terminal], .react-flow")) continue;
      const r = el.getBoundingClientRect();
      if (r.width <= 1 || r.height <= 1) continue;
      const cs = getComputedStyle(el);
      // A data grid may scroll sideways: WCAG 1.4.10 (reflow) excepts data tables, whose columns can't be cut.
      if (el.tagName !== "PRE" && el.getAttribute("role") !== "tablist" && !el.matches('[role="grid"], :has(> [role="grid"])') && /(auto|scroll)/.test(cs.overflowX) && el.scrollWidth > el.clientWidth + 1) {
        // What sticks out: the innermost elements whose right edge passes the box's.
        const edge = el.getBoundingClientRect().left + el.clientWidth;
        const past = [...el.querySelectorAll<HTMLElement>("*")].filter((c) => c.getBoundingClientRect().right > edge + 1);
        const innermost = past.filter((c) => !past.some((o) => o !== c && c.contains(o))).slice(0, 3).map((c) => `${desc(c)} ${Math.round(c.getBoundingClientRect().width)}w`);
        out.push(`scrolls sideways: ${desc(el)} ${el.scrollWidth}/${el.clientWidth} ← ${innermost.join(" | ")}`);
      }
      const clamp = cs.getPropertyValue("-webkit-line-clamp");
      if (/(hidden|clip)/.test(cs.overflowY) && cs.textOverflow !== "ellipsis" && (!clamp || clamp === "none") && el.scrollHeight > el.clientHeight + 1 && (el.textContent ?? "").trim()) out.push(`cuts its text: ${desc(el)} ${el.scrollHeight}/${el.clientHeight}`);
      // Text cut sideways: a box that hides its overflow and cuts its own words with no ellipsis to say so.
      const ownText = [...el.childNodes].some((n) => n.nodeType === 3 && (n.textContent ?? "").trim() !== "");
      if (/(hidden|clip)/.test(cs.overflowX) && cs.textOverflow !== "ellipsis" && ownText && el.scrollWidth > el.clientWidth + 1) out.push(`cuts its text sideways: ${desc(el)} ${el.scrollWidth}/${el.clientWidth}`);
      // An ellipsis with too little room to read: under three characters' width.
      if (cs.textOverflow === "ellipsis" && el.scrollWidth > el.clientWidth + 1 && el.clientWidth < 3 * parseFloat(cs.fontSize)) out.push(`squeezed to ${el.clientWidth}px: ${desc(el)}`);
      if ((el.getAttribute("role") === "listitem" || el.getAttribute("role") === "row") && el.style.height) {
        const inner = Math.max(0, ...[...el.children].map((c) => (c as HTMLElement).getBoundingClientRect().height));
        if (inner > el.clientHeight + 1) out.push(`row overflows: ${desc(el)} ${Math.round(inner)}/${el.clientHeight}`);
      }
    }
    return out;
  });
}
const pane = (view: string) => `?pane=${encodeURIComponent(JSON.stringify({ kind: "home", view }))}`;

// A scripted objective with a follow-up that blocks, as the Tasks test uses.
const plan = {
  attempts: [{ report: { kind: "ready", summary: "planned", followUps: [{ title: "Gather the data", objective: "Find the data" }, { title: "Use the data", objective: "Use it", dependsOn: [0] }] } }],
  children: { attempts: [{ report: { kind: "blocked", summary: "stuck", reason: "no data for this part" } }] },
};

async function settle(page: Page) {
  await page.waitForLoadState("networkidle").catch(() => undefined);
  await page.evaluate(() => document.fonts?.ready);
  await page.waitForTimeout(400);
}

test("every page and pane, in dark and in light", async ({ browser, request }) => {
  expect(OUT !== "" || LAYOUT.length > 0 || MOTION.length > 0 || AXE.length > 0, "MROS_REFERENCE_DIR names the folder for the images (or MROS_REFERENCE_LAYOUT the sizes, MROS_REFERENCE_MOTION the motion, or MROS_REFERENCE_AXE the sizes for axe, to check)").toBe(true);
  // Synthetic fixtures only.
  await setUp(request, "novelty-analyst");
  const profile = await api(request, "GET", "/api/agents/profiles/novelty-analyst");
  const versionId = (profile.profile?.active?.version?.id ?? profile.active?.version?.id) as string;
  const harnessRuns = await api(request, "POST", "/api/test/synthetic/harness-runs", { version: versionId, profile: "novelty-analyst" });
  const versionName = (await api(request, "GET", `/api/harness-versions/${versionId}`)).version.name as string;
  const memory = await api(request, "POST", "/api/test/synthetic/memory");
  const sweep = await api(request, "POST", "/api/test/synthetic/sweep");
  await api(request, "POST", "/api/test/synthetic/spend");
  const root = await scripted(request, "Reference objective", plan, ["done", "blocked"]);
  // Its follow-up blocks a moment after it exists.
  const blockedOf = async () => ((await api(request, "GET", `/api/tickets?objective=${root}&limit=100`)).tickets as { ticket: { id: string }; status: string }[]).find((t) => t.status === "blocked")?.ticket.id;
  await expect.poll(blockedOf, { timeout: 30_000 }).toBeTruthy();
  const blocked = (await blockedOf())!;
  const project = (await api(request, "POST", "/api/projects", { name: "Reference project" })).project as { id: string };
  const chat = (await api(request, "POST", `/api/projects/${project.id}/chats`, {})).chat as { id: string };
  const chatPath = `/projects/${encodeURIComponent(project.id)}/chats/${encodeURIComponent(chat.id)}`;
  // U1.4, batch 4: a conversation, on MROS Echo, the built-in test harness, which calls no model.
  const echo = (await api(request, "POST", `/api/projects/${project.id}/chats`, { harness: "echo" })).chat as { id: string };
  await api(request, "POST", `/api/chats/${echo.id}/messages`, { content: "Does a count bonus help an agent reach the goal in a maze?" });
  await expect.poll(async () => ((await api(request, "GET", `/api/chats/${echo.id}/messages`)).messages as { status: string }[]).every((m) => m.status !== "streaming"), { timeout: 30_000 }).toBe(true);
  const echoPath = `/projects/${encodeURIComponent(project.id)}/chats/${encodeURIComponent(echo.id)}`;

  // U1.4, batch 2: At a glance (the Overview's since U2.1) with a card of each kind applied on its own page. The throwaway MROS
  // can't make these cards, so the approvals read gets them added in flight: A MOCK, said in the
  // image's name.
  const mockCards = async (page: Page) => {
    const now = Date.now();
    const card = (n: string, kind: string, title: string, subject: Record<string, unknown>) => ({ id: `ap_${n.repeat(32)}`, kind, title: `${title} (a mock)`, detail: "Synthetic, added to the approvals read in flight.", subject, estimate: {}, estimateUsd: 0, maxUsd: 0, status: "pending", requestedBy: "user", createdAt: now, expiresAt: now + 86_400_000, decidedAt: null, consumedAt: null, spentUsd: 0 });
    const extra = [
      card("1", "harness-adoption", "Adopt a version for Novelty Analyst", { profile: "novelty-analyst", version: "hv_x" }),
      card("2", "harness-rollback", "Roll Novelty Analyst back", { profile: "novelty-analyst" }),
      card("3", "research-choice", "Choose the next question", { objective: blocked }),
      card("4", "agent-turn", "A chat's turn with Novelty Analyst", { profile: "novelty-analyst" }),
    ];
    await page.route("**/api/approvals", async (r) => {
      if (r.request().method() !== "GET") return r.continue();
      const response = await r.fetch();
      const json = await response.json();
      await r.fulfill({ response, json: { ...json, approvals: [...extra, ...json.approvals] } });
    });
  };
  // U1.4, batch 3: Harness Evolution with its four kinds of card, which the throwaway MROS can't make
  // without a paid run: added to the reads in flight, A MOCK, said in the image's name.
  const mockHarnessCards = async (page: Page) => {
    const now = Date.now();
    const card = (n: string, kind: string, title: string, subject: Record<string, unknown>, maxUsd: number) => ({ id: `ap_${n.repeat(32)}`, kind, title: `${title} (a mock)`, detail: "Synthetic, added to the reads in flight.", subject, estimate: {}, estimateUsd: maxUsd, maxUsd, status: "pending", requestedBy: "user", createdAt: now, expiresAt: now + 86_400_000, decidedAt: null, consumedAt: null, spentUsd: 0 });
    const candidate = { versionId: `hv_${"e".repeat(32)}`, name: "Candidate (a mock)", digest: "f".repeat(32), runId: `run_${"1".repeat(32)}`, task: "t1", mode: "agg", stage: "s1", kind: "candidate", accepted: true, adopted: true, status: "evaluated", verified: true, builtOn: versionId, verdict: { ok: true, roles: ["prompt"] }, heldOut: [{ n: 4, meanPoints: 60, difference: 5, criteriaDifference: null, baselineVersionId: versionId }], adoptable: true };
    const improvement = harnessRuns.improvement as string;
    const detail = {
      improvement: { id: improvement, benchmark: "jobbench", profileId: "novelty-analyst", targetVersionId: versionId, createdAt: now, target: versionName, editable: ["prompt"], status: "awaiting-approval", runIds: [], spentUsd: 0, limitUsd: 5 },
      request: { benchmark: "jobbench", profileId: "novelty-analyst", targetVersionId: versionId, editable: ["prompt"], roles: {}, tasks: { development: ["t1"], heldOut: ["t2"] }, repeats: 1, k: 1, mode: "parallel", limits: { usd: 5, wallClockMinutes: 60 }, allowIncomplete: false, contributorOptIn: false },
      verified: true, profile: { id: "novelty-analyst", name: "Novelty Analyst" }, approvals: [card("5", "improvement-run", "Run the improvement", {}, 2.5)], runs: [], candidates: [candidate], pause: "",
    };
    await page.route(`**/api/improvements/${improvement}`, (r) => (r.request().method() === "GET" ? r.fulfill({ json: detail }) : r.continue()));
    const adoption = card("6", "harness-adoption", "Adopt the candidate into Novelty Analyst", { profile: "novelty-analyst", version: candidate.versionId }, 0);
    await page.route("**/api/approvals", async (r) => {
      if (r.request().method() !== "GET") return r.continue();
      const response = await r.fetch();
      const json = await response.json();
      await r.fulfill({ response, json: { ...json, approvals: [adoption, ...json.approvals] } });
    });
    await page.route("**/api/providers", async (r) => {
      const response = await r.fetch();
      const json = await response.json();
      await r.fulfill({ response, json: { ...json, approvals: [card("7", "judge-canary", "Run the canary", {}, 0.4), card("8", "harness2-measure", "Measure a rollout", {}, 1.25), ...(json.approvals ?? [])] } });
    });
  };
  // U1.5: a read answered with an empty list, for the empty views' drawings (mocks).
  const emptyRead = (path: string, json: unknown, query?: (u: URL) => boolean) => async (page: Page) => {
    await page.route((u) => u.pathname === path && (!query || query(u)), (r) => (r.request().method() === "GET" ? r.fulfill({ json }) : r.fallback()));
  };
  const pages: [string, string, ((page: Page) => Promise<void>)?, ((page: Page) => Promise<void>)?][] = [
    ["chat", chatPath],
    ["chat-pane-files", chatPath + pane("files")],
    ["chat-pane-artifacts", chatPath + pane("artifacts")],
    ["chat-pane-experiments", chatPath + pane("experiments")],
    ["chat-pane-research", chatPath + pane("research")],
    // U1.3: a terminal link opens the dock's terminal.
    ["chat-dock-terminal", chatPath + pane("terminal")],
    // U2.1: the Overview, the start page.
    ["overview", "/overview"],
    ["agent-control-center", "/agents"],
    // U2.5: every disclosure the page gained open (the explanations, the ended objectives, the skills), so its text is
    // read whole.
    ["agent-control-center-expanded", "/agents", async (page) => {
      for (const d of await page.locator('[data-explained] details, [data-objectives="ended"], [data-skills], [data-more="tree"]').all()) {
        if (!(await d.evaluate((el) => (el as HTMLDetailsElement).open))) await d.locator("> summary").click();
      }
      await expect(page.locator('[data-explained] details:not([open]), [data-objectives="ended"]:not([open]), [data-skills]:not([open]), [data-more="tree"]:not([open])')).toHaveCount(0);
    }],
    ["tasks", "/tasks"],
    ["activity", "/activity"],
    // U2.5: the timeline's table open.
    ["activity-expanded", "/activity", async (page) => {
      await page.locator("[data-activity-table] > summary").click();
      await expect(page.locator("[data-activity-table]")).toHaveAttribute("open", "");
    }],
    ["experiments", "/experiments"],
    ["research-memory", "/memory"],
    ["harness-evolution", "/harness"],
    ["providers-and-spending", "/providers"],
    // U2.4: every disclosure the page gained open (the used and the declined cards, the recent calls, each card),
    // so its text is read whole.
    ["providers-and-spending-expanded", "/providers", async (page) => {
      for (const sel of await page.locator("[data-approvals], [data-ledger-calls], [data-provider-details]").evaluateAll((ds) => ds.map((d) => d.hasAttribute("data-approvals") ? `[data-approvals="${d.getAttribute("data-approvals")}"]` : d.hasAttribute("data-ledger-calls") ? "[data-ledger-calls]" : `[data-provider-details="${d.getAttribute("data-provider-details")}"]`))) {
        if (!(await page.locator(sel).evaluate((el) => (el as HTMLDetailsElement).open))) await page.locator(`${sel} > summary`).click();
      }
      await expect(page.locator("[data-approvals]:not([open]), [data-ledger-calls]:not([open]), [data-provider-details]:not([open])")).toHaveCount(0);
    }],
    ["compute", "/compute"],
    ["instances", "/instances"],
    ["environment", "/environment"],
    ["settings", "/settings"],
    // U2.6: its explanations' rest open, so its text is read whole.
    ["settings-expanded", "/settings", async (page) => {
      for (const d of await page.locator("[data-explained] details").all()) await d.locator("> summary").click();
      await expect(page.locator("[data-explained] details:not([open])")).toHaveCount(0);
    }],
    // U1.3: Skills, on Customize's route.
    ["skills", "/customize"],
    // U1.4: opened states, after only.
    ["tasks-inspector", `/tasks?open=${blocked}`],
    // U2.3: the inspector with every disclosure open (its technical record, the rest of its effects and family),
    // so its text is read whole.
    ["tasks-inspector-expanded", `/tasks?open=${blocked}`, async (page) => {
      const inspector = page.getByRole("complementary", { name: "Ticket inspector" });
      await expect(inspector.locator("[data-record]").first()).toBeAttached();
      for (const key of await inspector.locator("[data-record]").evaluateAll((ds) => ds.map((d) => d.getAttribute("data-record")))) await inspector.locator(`[data-record="${key}"] > summary`).click();
      for (const key of await inspector.locator("[data-more]").evaluateAll((ds) => ds.map((d) => d.getAttribute("data-more")))) await inspector.locator(`[data-more="${key}"] > summary`).click();
      await expect(inspector.locator("details:not([open])")).toHaveCount(0);
    }],
    ["experiments-detail", `/experiments?open=${sweep.experiment}`],
    // U2.6: its runs' values as a table, open (when its runs log a series).
    ["experiments-detail-expanded", `/experiments?open=${sweep.experiment}`, async (page) => {
      await expect(page.locator("main h2, [aria-label='The experiment'] h2").first()).toBeVisible();
      for (const d of await page.locator("[data-run-values]").all()) await d.locator("> summary").click();
      await expect(page.locator("[data-run-values]:not([open])")).toHaveCount(0);
    }],
    ["research-memory-inspector", `/memory?open=${memory.claim}`, async (page) => {
      await page.getByRole("button", { name: "Read the passage" }).click();
      await expect(page.locator("[data-passage]")).toBeVisible();
    }],
    ["agent-control-center-profile", "/agents?profile=novelty-analyst"],
    ["agent-control-center-ticket", `/agents?ticket=${blocked}`],
    // U2.5: a ticket open, with every disclosure open (the page's, the objective's rest, its family's rest).
    ["agent-control-center-ticket-expanded", `/agents?ticket=${blocked}`, async (page) => {
      await expect(page.locator(`[data-ticket-panel="${blocked}"]`)).toBeVisible();
      for (const d of await page.locator('[data-explained] details, [data-objectives="ended"], [data-skills], [data-more="tree"]').all()) {
        if (!(await d.evaluate((el) => (el as HTMLDetailsElement).open))) await d.locator("> summary").click();
      }
      await expect(page.locator('[data-explained] details:not([open]), [data-objectives="ended"]:not([open]), [data-skills]:not([open]), [data-more="tree"]:not([open])')).toHaveCount(0);
    }],
    ["agent-control-center-cards-mock", "/agents?profile=novelty-analyst", undefined, mockCards],
    // U2.1: the Overview's opened states. Every disclosure open (Spending's figures and cards, each agent's
    // runtime and version), so its text is read whole; your decisions with a card of each kind applied on its
    // own page (At a glance's until U2.1); and two research objectives, one continued into R3, one waiting for
    // your choice, with a calibration card (e2e/paneMocks.ts): A MOCK, said in the names.
    ["overview-expanded", "/overview", async (page) => {
      // Each by its own name: a locator over the closed ones would shift as each opens.
      await page.locator("[data-spend-details] > summary").click();
      await page.locator("[data-agent-runtimes] > summary").click();
      await expect(page.locator("[data-overview] details:not([open])")).toHaveCount(0);
      await expect(page.locator('[data-spend="metered"]')).toBeVisible();
      await expect(page.locator("[data-agent-runtime]").first()).toBeVisible();
    }],
    ["overview-cards-mock", "/overview", undefined, mockCards],
    ["overview-research-mock", "/overview", undefined, async (page) => { await researchMocks(page, project.id, "Reference project"); await calibrationCardMock(page); }],
    ["harness-evolution-version", "/harness", async (page) => {
      await page.getByRole("button").filter({ hasText: versionName }).first().click();
      await expect(page.locator(`[data-evidence="${versionId}"]`)).toBeVisible();
    }],
    ["harness-evolution-cards-mock", "/harness", undefined, mockHarnessCards],
    // U2.2: every disclosure the page gained open (the pipeline check, how it works, each "More about …"), so its
    // text is read whole.
    ["harness-evolution-expanded", "/harness", async (page) => {
      for (const sel of ["[data-he-demo]", "[data-he-how]", '[data-explained="improvement requests"] details', '[data-explained="harness versions"] details', '[data-explained="the canary"] details']) {
        await page.locator(`${sel} > summary`).click();
        await expect(page.locator(sel)).toHaveAttribute("open", "");
      }
    }],
    ["chat-echo", echoPath],
    // U1.4, batch 5: the panes' opened states. The throwaway MROS can't make a research objective, a
    // choice card, an agent's experiment or a calibration card, so those reads are answered in flight
    // (e2e/paneMocks.ts): A MOCK, said in each image's name. The base panes above stay real.
    ["chat-pane-files-private", chatPath + pane("files"), async (page) => page.getByRole("group", { name: "File view" }).getByRole("button", { name: "Private" }).click()],
    ["chat-pane-files-mock", chatPath + pane("files"), undefined, async (page) => fileMocks(page, project.id)],
    ["chat-pane-files-preview-mock", chatPath + pane("files"), async (page) => page.getByRole("complementary", { name: "Side panel" }).getByRole("button", { name: "run.py" }).click(), async (page) => fileMocks(page, project.id)],
    ["chat-pane-experiments-mock", chatPath + pane("experiments"), undefined, async (page) => void (await experimentMocks(page, project.id))],
    ["chat-pane-experiments-tree-mock", chatPath + pane("experiments"), async (page) => page.getByRole("group", { name: "Experiment view" }).getByRole("button", { name: "Tree" }).click(), async (page) => void (await experimentMocks(page, project.id))],
    ["chat-pane-research-mock", chatPath + pane("research"), undefined, async (page) => { await researchMocks(page, project.id, "Reference project"); await calibrationCardMock(page); }],
    ["chat-pane-research-continued-mock", chatPath + pane("research"), async (page) => page.getByRole("complementary", { name: "Side panel" }).getByRole("button").filter({ hasText: TITLE.continued }).click(), async (page) => researchMocks(page, project.id, "Reference project")],
    ["chat-pane-research-choice-mock", chatPath + pane("research"), async (page) => page.getByRole("complementary", { name: "Side panel" }).getByRole("button").filter({ hasText: TITLE.choosing }).click(), async (page) => researchMocks(page, project.id, "Reference project")],
    // U1.5: the empty views drawn. The throwaway MROS has filled them, so their reads are answered empty
    // in flight: A MOCK, said in each image's name.
    ["research-memory-empty-mock", "/memory", undefined, emptyRead("/api/research-memory", { records: [], next: null, count: 0, counts: {} })],
    ["experiments-empty-mock", "/experiments", undefined, emptyRead("/api/experiments", { experiments: [], count: 0, next: null })],
    ["tasks-empty-mock", "/tasks", undefined, emptyRead("/api/tickets", { tickets: [], next: null, count: 0 }, (u) => u.searchParams.get("all") === "1")],
    ["activity-empty-mock", "/activity", undefined, emptyRead("/api/event-log", { events: [] })],
    ["instances-empty-mock", "/instances", undefined, emptyRead("/api/projects", { projects: [] })],
  ];
  const only = (process.env.MROS_REFERENCE_PAGES ?? "").split(",").map((x) => x.trim()).filter(Boolean);
  const chosen = only.length ? pages.filter(([name]) => only.includes(name)) : pages;

  const sums: string[] = [];
  const breaks: string[] = [];
  const variants: { theme: "dark" | "light"; textScale: number; density: string; motion?: string }[] = MOTION.length
    ? MOTION.map((motion) => ({ theme: "light" as const, textScale: 100, density: "compact", motion }))
    : LAYOUT.length ? LAYOUT.map((v) => ({ theme: "light" as const, ...v }))
    : AXE.length ? AXE.flatMap((textScale) => THEMES.map((theme) => ({ theme, textScale, density: textScale >= 130 ? "comfortable" : "compact" })))
    : THEMES.map((theme) => ({ theme, textScale: 100, density: "compact" }));
  if (AXE.length) test.setTimeout(1_200_000);
  // U2.5: the layout pass renders every state at four sizes; with U2's expanded states it takes past the 4 minutes
  // the config gives a test, so it has its own limit, as axe has (its checks are unchanged).
  if (LAYOUT.length) test.setTimeout(600_000);
  const { default: AxeBuilder } = await import("@axe-core/playwright");
  for (const { theme, textScale, density, motion } of variants) {
    // U1.6: a layout or motion variant's preferences, in your settings and in the browser copy.
    if (LAYOUT.length || MOTION.length || AXE.length) await api(request, "PUT", "/api/settings", { density, textScale, reduceMotion: motion === "switch" });
    const context = await browser.newContext({ viewport: { width: 1280, height: 800 }, deviceScaleFactor: 1, colorScheme: theme });
    await context.addInitScript((t) => {
      try {
        localStorage.setItem("mros:theme", t);
      } catch {
        /* the page resolves the system's theme, which colorScheme sets the same */
      }
    }, theme);
    if (LAYOUT.length || MOTION.length || AXE.length) {
      await context.addInitScript((a) => {
        try {
          localStorage.setItem("mros:appearance", JSON.stringify(a));
        } catch {
          /* your settings then say the same, once they're read */
        }
      }, { density, textScale, reduceMotion: motion === "switch" });
    }
    const page = await context.newPage();
    if (motion === "system") await page.emulateMedia({ reducedMotion: "reduce" });
    await page.goto(state().url);
    await settle(page);
    if (!LAYOUT.length && !MOTION.length && !AXE.length) mkdirSync(join(OUT, theme), { recursive: true });
    for (const [name, path, then, before] of chosen) {
      await page.setViewportSize({ width: 1280, height: 800 });
      if (before) await before(page);
      await page.goto(`${origin()}${path}`);
      await settle(page);
      if (then) {
        await then(page);
        await settle(page);
      }
      if (MOTION.length) {
        await expect(page.locator("html"), `${name}, motion reduced by ${motion}`).toHaveAttribute("data-reduce-motion", motion === "switch" ? "on" : "off");
        for (const b of await stillMoving(page)) breaks.push(`motion reduced by the ${motion}, ${name}: ${b}`);
        if (before) await page.unrouteAll({ behavior: "ignoreErrors" });
        if (name === "chat-dock-terminal") {
          const close = page.locator("[data-dock] [data-close-tab]");
          while (await close.count()) await close.first().click();
        }
        continue;
      }
      if (AXE.length) {
        await expect(page.locator("html"), `${name} in ${theme} at ${textScale}%`).toHaveAttribute("data-theme", theme);
        await expect(page.locator("html"), `${name} in ${theme} at ${textScale}%`).toHaveAttribute("data-text-scale", String(textScale));
        const r = await new AxeBuilder({ page }).analyze();
        for (const v of r.violations.filter((x) => x.impact === "serious" || x.impact === "critical")) breaks.push(`axe, ${theme} at ${textScale}%, ${name}: ${v.id} ${v.nodes.map((n) => n.target.join(" ")).join("; ")}`);
        if (before) await page.unrouteAll({ behavior: "ignoreErrors" });
        if (name === "chat-dock-terminal") {
          const close = page.locator("[data-dock] [data-close-tab]");
          while (await close.count()) await close.first().click();
        }
        continue;
      }
      if (LAYOUT.length) {
        await expect(page.locator("html"), `${name} at ${textScale}% ${density}`).toHaveAttribute("data-text-scale", String(textScale));
        await expect(page.locator("html"), `${name} at ${textScale}% ${density}`).toHaveAttribute("data-density", density);
        for (const b of await layoutBreaks(page)) breaks.push(`${textScale}% ${density} ${name}: ${b}`);
        if (before) await page.unrouteAll({ behavior: "ignoreErrors" });
        if (name === "chat-dock-terminal") {
          const close = page.locator("[data-dock] [data-close-tab]");
          while (await close.count()) await close.first().click();
        }
        continue;
      }
      // The whole page: the window grows to the tallest scrolled pane's content (at most 6,000 px).
      const tall = await page.evaluate(() => {
        let need = 0;
        for (const el of document.querySelectorAll<HTMLElement>("main *, aside *, [data-dock] *")) {
          const cs = getComputedStyle(el);
          if (/(auto|scroll)/.test(cs.overflowY) && el.scrollHeight > el.clientHeight + 1) need = Math.max(need, el.scrollHeight - el.clientHeight);
        }
        return need;
      });
      if (tall > 0) {
        await page.setViewportSize({ width: 1280, height: Math.min(6000, 800 + tall) });
        await settle(page);
      }
      await expect(page.locator("html"), `${name} in ${theme}`).toHaveAttribute("data-theme", theme);
      const file = join(OUT, theme, `${name}.png`);
      // The terminal pane runs a real shell, whose prompt shows this Mac's user and host names:
      // masked, so the image keeps the pane but not the prompt.
      // U1.4: and any path under your home folder the app shows (marked data-private-path), such as
      // Harness Evolution's Harness² source.
      // U1.4's last step: on every page, since the dock keeps a terminal open while you navigate (U1.3).
      const mask = [page.getByRole("group", { name: /^Terminal/ }), page.locator("[data-private-path]")];
      await page.screenshot({ path: file, animations: "disabled", caret: "hide", mask, maskColor: "#7f7f7f" });
      sums.push(`${createHash("sha256").update(readFileSync(file)).digest("hex")}  ${theme}/${name}.png`);
      if (before) await page.unrouteAll({ behavior: "ignoreErrors" });
      // For the privacy check before committing: each page's text, written outside the repository.
      if (process.env.MROS_REFERENCE_TEXT_DIR) writeFileSync(join(process.env.MROS_REFERENCE_TEXT_DIR, `${theme}-${name}.txt`), await page.locator("body").innerText());
      // U1.4's last step: the dock keeps its terminal while you navigate (U1.3), and the prompt shows this
      // Mac's user and host, so its tabs close once its own image is taken; no later page carries it.
      if (name === "chat-dock-terminal") {
        // The mouse's close buttons are hidden from assistive tech (the keyboard's is Delete), so by their hook.
        const close = page.locator("[data-dock] [data-close-tab]");
        while (await close.count()) await close.first().click();
        await expect(page.getByRole("group", { name: /^Terminal/ })).toHaveCount(0);
      }
    }
    await context.close();
  }
  if (LAYOUT.length || MOTION.length || AXE.length) {
    await api(request, "PUT", "/api/settings", { density: "compact", textScale: 100, reduceMotion: false });
    expect(breaks).toEqual([]);
    return;
  }
  writeFileSync(join(OUT, "SHA256SUMS"), sums.join("\n") + "\n");
  console.log(`U1.0 references: ${sums.length} images in ${OUT}`);
});

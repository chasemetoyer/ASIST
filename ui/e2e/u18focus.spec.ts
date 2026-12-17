// U1.8, U1's gate (docs/U1-8-GATE.md, 1b item 5): U1-A2, focus visible everywhere. On every page the rail
// opens, in both themes, the keyboard steps through each stop in turn (WebKit's Alt+Tab, which reaches every
// control, not only fields), and each element that takes the focus must show a ring: an outline, or a ring
// drawn as a box shadow. A page's walk ends only when the focus comes back to an element it already visited
// on that page (the same element, not one with the same label), so every stop is checked; a walk that reaches
// its cap first fails, naming the page. In WebKit on the throwaway MROS.
import { test, expect, type Page } from "@playwright/test";
import { api, origin, state } from "./helpers";

test.afterEach(async ({ request }) => {
  await api(request, "PUT", "/api/settings", { theme: "system" });
});

// U2.1: the Overview too, walked with Spending's disclosure open, so the controls inside it are stops.
const PAGES = ["Overview", "New Chat", "Research Memory", "Experiments", "Agent Control Center", "Tasks", "Harness Evolution", "Activity", "Compute", "Environment", "Providers & Spending", "Settings", "Skills"];
/** Far more stops than any page has; reaching it means the walk never came back round. */
const CAP = 400;

type Step = { kind: "none" } | { kind: "again" } | { kind: "stop"; key: string; ring: boolean; inside: boolean; visible: boolean };

/** A new walk: no element visited yet on this page. */
const startWalk = (page: Page) => page.evaluate(() => {
  (window as unknown as { __u18walk: WeakSet<Element> }).__u18walk = new WeakSet();
});

/** What has the focus now: nothing, an element this walk already visited, or a new stop and whether it shows a ring. */
const step = (page: Page) => page.evaluate((): Step => {
  const visited = (window as unknown as { __u18walk: WeakSet<Element> }).__u18walk;
  const el = document.activeElement as HTMLElement | null;
  if (!el || el === document.body) return { kind: "none" };
  if (visited.has(el)) return { kind: "again" };
  visited.add(el);
  const cs = getComputedStyle(el);
  const outline = cs.outlineStyle !== "none" && parseFloat(cs.outlineWidth) >= 1;
  const shadow = cs.boxShadow !== "none" && cs.boxShadow !== "";
  const field = el instanceof HTMLInputElement ? el : null;
  const name = (el.getAttribute("aria-label") ?? field?.labels?.[0]?.textContent ?? el.getAttribute("placeholder") ?? el.getAttribute("title") ?? el.textContent ?? "").trim().replace(/\s+/g, " ").slice(0, 40);
  const box = el.getBoundingClientRect();
  const drawn = box.width > 1 && box.height > 1 && cs.visibility !== "hidden" && cs.opacity !== "0";
  // A region that fills its pane draws its ring inside its edge, where the pane can't cut it off.
  const inside = !el.hasAttribute("data-scroll-region") || parseFloat(cs.outlineOffset) < 0;
  return { kind: "stop", key: `${el.tagName.toLowerCase()}${field ? `[type=${field.type}]` : ""}${el.id ? `#${el.id}` : ""} "${name}"${drawn ? "" : " (not drawn)"}`, ring: outline || shadow, inside, visible: el.matches(":focus-visible") };
});

for (const theme of ["light", "dark"] as const) {
  test(`Every stop on every page shows its focus ring, in ${theme} (real)`, async ({ page, request }) => {
    test.setTimeout(600_000);
    await api(request, "PUT", "/api/settings", { theme });
    await page.goto(state().url);
    await page.goto(`${origin()}/activity`);
    const missing: string[] = [];
    const walks: { page: string; stops: number; wrapped: boolean }[] = [];
    for (const name of PAGES) {
      await page.getByRole("navigation", { name: "Main" }).getByRole("button", { name, exact: true }).first().click();
      await page.waitForTimeout(600);
      await expect(page.locator("html")).toHaveAttribute("data-theme", theme);
      if (name === "Overview") {
        await page.locator("[data-spend-details] > summary").click();
        await expect(page.locator("[data-spend-details]")).toHaveAttribute("open", "");
      }
      // U2.6: Settings walked with its explanations' rest open.
      if (name === "Settings") {
        for (const d of await page.locator("[data-explained] details").all()) {
          if (!(await d.evaluate((el) => (el as HTMLDetailsElement).open))) await d.locator("> summary").click({ timeout: 15_000 });
        }
      }
      // U2.5: the Agent Control Center walked with its new disclosures open (the explanations, the ended objectives,
      // the skills); Activity with its timeline's table open.
      if (name === "Agent Control Center") {
        for (const d of await page.locator('[data-explained] details, [data-objectives="ended"], [data-skills]').all()) {
          if (!(await d.evaluate((el) => (el as HTMLDetailsElement).open))) await d.locator("> summary").click();
        }
      }
      if (name === "Activity" && (await page.locator("[data-activity-table]").count())) {
        const t = page.locator("[data-activity-table]");
        if (!(await t.evaluate((el) => (el as HTMLDetailsElement).open))) await t.locator("> summary").click({ timeout: 15_000 });
      }
      // U2.4: Providers & Spending walked with its new disclosures open (approvals, recent calls, each card).
      if (name === "Providers & Spending") {
        for (const d of await page.locator("[data-approvals], [data-ledger-calls], [data-provider-details]").all()) {
          if (!(await d.evaluate((el) => (el as HTMLDetailsElement).open))) await d.locator("> summary").click();
        }
      }
      // U2.2: Harness Evolution walked with its disclosures open, so the controls inside them are stops.
      if (name === "Harness Evolution") {
        for (const sel of ["[data-he-demo]", "[data-he-how]", ...["improvement requests", "harness versions", "the canary"].map((a) => `[data-explained="${a}"] details`)]) {
          await page.locator(`${sel} > summary`).click();
          await expect(page.locator(sel)).toHaveAttribute("open", "");
        }
      }
      // From the top of the page, with nothing visited yet.
      await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
      await page.locator("body").focus();
      await startWalk(page);
      let stops = 0;
      let wrapped = false;
      for (let i = 0; i < CAP && !wrapped; i++) {
        await page.keyboard.press("Alt+Tab");
        const f = await step(page);
        if (f.kind === "again") wrapped = true;
        else if (f.kind === "stop") {
          stops++;
          if (!f.ring) missing.push(`${name}: ${f.key}${f.visible ? "" : " (not :focus-visible)"}`);
          else if (!f.inside) missing.push(`${name}: ${f.key}, its ring outside a region that fills its pane`);
        }
      }
      walks.push({ page: name, stops, wrapped });
    }
    // For the gate's record: each page's stops, and that its walk came back round.
    test.info().annotations.push({ type: "walks", description: JSON.stringify(walks) });
    console.log(`u18focus ${theme}: ${JSON.stringify(walks)}`);
    expect(walks.filter((w) => !w.wrapped).map((w) => w.page)).toEqual([]);
    expect(walks.filter((w) => w.stops < 5).map((w) => w.page)).toEqual([]);
    expect(missing).toEqual([]);
  });
}

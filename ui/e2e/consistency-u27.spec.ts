// U2.7: consistency across every page (docs/U2-7-CONSISTENCY.md §3), in WebKit on the throwaway MROS (real): on
// every page the rail opens, in both themes, at 100% and at 130%, each title at its scale, one line of state (or its
// empty state) right under it at the title's left edge, the section headings on one scale, and nothing sideways.
import { test, expect, type Page } from "@playwright/test";
import { api, origin, state } from "./helpers";

test.afterAll(async ({ request }) => {
  await api(request, "PUT", "/api/settings", { theme: "system", density: "compact", textScale: 100 });
});

// The rail's pages, and Run history, which Compute opens. New Chat is a chat, with no line of state.
const PAGES = ["Overview", "Research Memory", "Experiments", "Agent Control Center", "Tasks", "Harness Evolution", "Activity", "Compute", "Environment", "Providers & Spending", "Settings", "Skills"];
const EXPLORERS = new Set(["Research Memory", "Experiments", "Tasks", "Activity"]);

/** What a page shows of the template: its title's size, its line's (or empty state's) place, its headings' sizes. */
async function measure(page: Page) {
  return page.evaluate(() => {
    const px = (el: Element) => parseFloat(getComputedStyle(el).fontSize);
    const root = parseFloat(getComputedStyle(document.documentElement).fontSize);
    const h1 = document.querySelector("main h1")!;
    // The title's block: its header (title and sentence); on an explorer, the title (or its row) and the sentence
    // right after it.
    const header = h1.closest("header");
    const row = h1.parentElement && h1.parentElement.tagName === "DIV" ? h1.parentElement : null;
    const block = header ?? row ?? h1;
    let blockBottom = block.getBoundingClientRect().bottom;
    const next = block.nextElementSibling;
    if (!header && next && next.tagName === "P" && !next.hasAttribute("data-state-line")) blockBottom = next.getBoundingClientRect().bottom;
    const lines = [...document.querySelectorAll("main [data-state-line]")];
    const empty = document.querySelector('main [data-state-kind="empty"]');
    const line = (lines[0] ?? empty) as HTMLElement | null;
    const box = line?.getBoundingClientRect();
    // The note that a page needs the MROS window shows only outside it (as here, in tests): between the title and
    // the line, it's allowed.
    for (const n of document.querySelectorAll<HTMLElement>("main #providers-why, main [data-why-presence]")) {
      const r = n.getBoundingClientRect();
      if (box && r.top >= blockBottom - 1 && r.bottom <= box.top + 1) blockBottom = Math.max(blockBottom, r.bottom);
    }
    const scroller = document.querySelector("[data-scroll-region]") as HTMLElement | null;
    const pageHeadings = [...document.querySelectorAll("main [data-scroll-region] h2")].filter((h) => !h.closest("[data-inspector], aside, [data-part]"));
    const subHeadings = [...document.querySelectorAll("main [data-scroll-region] h3")].filter((h) => !h.closest("[data-inspector], aside, [data-part], section[aria-label]"));
    return {
      title: px(h1) / root,
      lines: lines.length,
      empty: !lines.length && !!empty,
      lineSize: line && lines.length ? px(line) / root : null,
      lineLeft: box ? Math.round(box.left - h1.getBoundingClientRect().left) : null,
      gap: box ? Math.round(box.top - blockBottom) : null,
      h2: [...new Set(pageHeadings.map((h) => px(h) / root))],
      h3: [...new Set(subHeadings.map((h) => px(h) / root))],
      sideways: document.documentElement.scrollWidth > innerWidth + 1 || (scroller ? scroller.scrollWidth > scroller.clientWidth + 1 : false),
    };
  });
}

for (const theme of ["light", "dark"] as const) {
  for (const textScale of [100, 130] as const) {
    test(`every page's template: its title at its scale, one line of state under it at its left edge, its headings on one scale, nothing sideways (${theme}, ${textScale}%; real)`, async ({ page, request }) => {
      test.setTimeout(180_000);
      await api(request, "PUT", "/api/settings", { theme, density: "compact", textScale });
      await page.goto(state().url);
      await page.goto(`${origin()}/overview`);
      const wrong: string[] = [];
      const check = async (name: string) => {
        await page.waitForTimeout(700);
        const m = await measure(page);
        const where = `${name} (${theme}, ${textScale}%)`;
        const title = EXPLORERS.has(name) ? 1.25 : 2;
        if (Math.abs(m.title - title) > 0.01) wrong.push(`${where}: its title at ${m.title}rem, not ${title}rem`);
        if (m.lines > 1) wrong.push(`${where}: ${m.lines} lines of state`);
        if (m.lines === 0 && !m.empty) wrong.push(`${where}: no line of state and no empty state`);
        if (m.lineSize !== null && Math.abs(m.lineSize - 1) > 0.01) wrong.push(`${where}: its line at ${m.lineSize}rem, not 1rem`);
        if (m.lineLeft !== null && Math.abs(m.lineLeft) > 1) wrong.push(`${where}: its line ${m.lineLeft} px off the title's left edge`);
        if (m.gap !== null && (m.gap < 0 || m.gap > 24 * (textScale / 100) + 1)) wrong.push(`${where}: its line ${m.gap} px under the title's block`);
        // The Overview's are its cards' headings, not page sections: as you approved them (U2.1).
        if (name !== "Overview" && m.h2.some((s) => Math.abs(s - 1.25) > 0.01)) wrong.push(`${where}: section headings at ${m.h2.join(", ")}rem`);
        if (name !== "Overview" && m.h3.some((s) => s > 1.0001)) wrong.push(`${where}: sub-sections at ${m.h3.join(", ")}rem`);
        if (m.sideways) wrong.push(`${where}: scrolls sideways`);
      };
      for (const name of PAGES) {
        await page.getByRole("navigation", { name: "Main" }).getByRole("button", { name, exact: true }).first().click();
        await expect(page.locator("main h1").first()).toBeVisible();
        await check(name);
      }
      await page.goto(`${origin()}/instances`);
      await expect(page.locator("main h1").first()).toBeVisible();
      await check("Run history");
      expect(wrong).toEqual([]);
    });
  }
}

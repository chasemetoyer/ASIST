// After U1 (2026-11-08): nothing runs past the edge of its card. Found in your window, not by U1's checks:
// - Harness Evolution's "Improvement requests" form ran past its card at every window width, held wide by a version
//   in your store whose name runs to 108 characters: the version menu sized itself to it, and the form's column
//   wouldn't go narrower than the menu;
// - at 1000 px, a version's facts line ran past the "Harness versions" card: it could neither shrink nor wrap.
// U1.6's layout checks look for text cut or squeezed and for regions scrolling sideways, not for content past a
// card's border. A box that scrolls sideways itself, as a data table may, is left out: what it holds scrolls.
// The version list is the server's own, with versions added in the page: mocks, labelled. One has a name as long
// as yours; another sits three levels deep, as yours does, with a facts line as long as yours.
import { test, expect, type Page } from "@playwright/test";
import { api, origin, state } from "./helpers";

const LONG_NAME = "A synthetic version (a mock) + orx-compute, orx-create, orx-experiment-tree, orx-lit-review, orx-paper";

/** Each card on the page (a bordered, rounded box that doesn't scroll itself) and whatever inside it, outside
 * any scroll container, reaches past its inner edge. */
async function pastTheirCards(page: Page): Promise<string[]> {
  return page.evaluate(() => {
    const out: string[] = [];
    const scrollsX = (el: Element) => /(auto|scroll|hidden)/.test(getComputedStyle(el).overflowX);
    const cards = [...document.querySelectorAll<HTMLElement>("main *")].filter((el) => {
      if (el.closest("[data-terminal], .react-flow")) return false;
      const s = getComputedStyle(el);
      return parseFloat(s.borderRightWidth) > 0 && parseFloat(s.borderLeftWidth) > 0 && parseFloat(s.borderTopRightRadius) > 0 && el.getBoundingClientRect().width > 200 && !scrollsX(el);
    });
    for (const card of cards) {
      const inner = card.getBoundingClientRect().right - parseFloat(getComputedStyle(card).borderRightWidth);
      const inScroll = (el: Element) => { for (let p = el.parentElement; p && p !== card; p = p.parentElement) if (scrollsX(p)) return true; return false; };
      const past: HTMLElement[] = [];
      for (const el of card.querySelectorAll<HTMLElement>("*")) {
        const r = el.getBoundingClientRect();
        if (r.width > 0 && r.right > inner + 1 && !inScroll(el) && !past.some((p) => p.contains(el))) past.push(el);
      }
      const heading = card.querySelector("h2, h3")?.textContent ?? card.innerText.split("\n")[0];
      for (const el of past.slice(0, 3)) out.push(`"${heading}": ${el.tagName.toLowerCase()}${el.getAttribute("aria-label") ? `[${el.getAttribute("aria-label")}]` : ""} "${el.innerText.replace(/\s+/g, " ").slice(0, 40)}" by ${Math.round(el.getBoundingClientRect().right - inner)} px`);
    }
    return out;
  });
}

/** A version as the list gives it (a mock). */
function mockVersion(id: string, name: string, parentId: string | null, extra: Record<string, unknown> = {}) {
  return {
    id, parentId, name, digest: `${id.replace(/[^0-9a-f]/g, "").padEnd(32, "0")}`, createdAt: Date.now(), verified: true, status: null,
    files: 13, bytes: 40_000, roles: ["system-prompt"], origins: [], heldOut: [], ...extra,
  };
}

test("nothing on Harness Evolution runs past its card, with a version name and a nested facts line as long as your store's, at 90%, 100% and 130% text, in a 1000 px and a 1280 px window (mock: added versions)", async ({ page, request }) => {
  test.setTimeout(240_000);
  await page.route("**/api/harness-versions", async (route) => {
    const response = await route.fetch();
    const body = (await response.json()) as { versions: Record<string, unknown>[] };
    const run = { runId: "run_mock_fits", task: "t", mode: "parallel", stage: "candidate", kind: "candidate", accepted: true };
    const mocks = [
      mockVersion("hv_mock_long_name", LONG_NAME, null),
      mockVersion("hv_mock_root", "A mock root", null),
      mockVersion("hv_mock_child", "A mock child", "hv_mock_root"),
      mockVersion("hv_mock_grandchild", "A mock grandchild", "hv_mock_child"),
      // Three levels deep, its facts line as long as yours: 13 files · seen in 1 run · adopted · TaskBench held out: …
      mockVersion("hv_mock_deep", "A mock great-grandchild version", "hv_mock_grandchild", {
        origins: [{ ...run, adopted: true }],
        heldOut: [{ runId: run.runId, n: 2, meanPoints: null, difference: null, baselineVersionId: null, ran: "this-version", benchmark: "taskbench", passed: 0, failed: 2, unavailable: 0, base: { n: 2, passed: 0, failed: 2, unavailable: 0 }, complete: true }],
      }),
    ];
    await route.fulfill({ response, json: { ...body, versions: [...body.versions, ...mocks] } });
  });
  const failures: string[] = [];
  try {
    for (const width of [1000, 1280]) {
      await page.setViewportSize({ width, height: 900 });
      for (const textScale of [90, 100, 130]) {
        await api(request, "PUT", "/api/settings", { density: textScale > 100 ? "comfortable" : "compact", textScale });
        await page.goto(state().url);
        await page.goto(`${origin()}/harness`);
        await expect(page.getByRole("heading", { name: "Improvement requests" })).toBeVisible();
        await expect(page.getByRole("combobox", { name: "Version to improve" }).locator("option", { hasText: LONG_NAME })).toHaveCount(1);
        await expect(page.getByRole("button").filter({ hasText: "A mock great-grandchild version" })).toContainText("the base 0 of 2");
        for (const line of await pastTheirCards(page)) failures.push(`${width} px, ${textScale}%: ${line}`);
      }
    }
  } finally {
    await api(request, "PUT", "/api/settings", { density: "compact", textScale: 100 });
  }
  expect(failures).toEqual([]);
});

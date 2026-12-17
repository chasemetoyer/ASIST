// U1.8, U1's gate (docs/U1-8-GATE.md, 1b item 2): U1-D1, decoration never imitates data. Every decorative
// graphic the page draws (the nine empty-state drawings, the identity glyph, agents' monograms) carries no
// axis, tick, unit or number, and none animates at rest; in both themes. The favicon is checked from its
// file (ui/tests/u18decoration.test.ts); the app's icon is drawn at build time, so it's on your checklist.
import { test, expect } from "@playwright/test";
import { story, THEMES } from "./helpers";

const DECORATIONS: Record<string, string> = {
  "empty-state-drawings": "[data-drawing]",
  "identity-marks": "[data-glyph], [data-monogram]",
};

for (const theme of THEMES) {
  for (const [name, selector] of Object.entries(DECORATIONS)) {
    test(`${name}: no axis, tick, unit or number, and nothing moves at rest (${theme})`, async ({ page }) => {
      const root = await story(page, name, theme);
      const found = await root.locator(selector).evaluateAll((els) => els.map((el) => {
        const what = el.getAttribute("data-drawing") ?? el.getAttribute("data-glyph") ?? el.getAttribute("data-monogram") ?? el.tagName;
        const broken: string[] = [];
        if (el.querySelector("text, tspan, foreignObject")) broken.push("draws text into its graphic");
        const words = (el.textContent ?? "").trim();
        if (/\d/.test(words)) broken.push(`a number: "${words}"`);
        if (/(^|\s)(ms|s|kb|mb|gb|px|%|usd|\$)(\s|$)/i.test(words)) broken.push(`a unit: "${words}"`);
        for (const n of [el, ...el.querySelectorAll("*")]) {
          const cls = n.getAttribute("class") ?? "";
          if (/axis|tick|gridline|legend/i.test(cls)) broken.push(`an axis part: ${cls}`);
          if (getComputedStyle(n).animationName !== "none") broken.push(`moves at rest: ${getComputedStyle(n).animationName}`);
        }
        return { what, broken };
      }));
      expect(found.length).toBeGreaterThan(0);
      expect(found.filter((f) => f.broken.length)).toEqual([]);
    });
  }
}

test("the story draws every decoration it should: the nine drawings, six glyphs and four monograms", async ({ page }) => {
  const drawings = await story(page, "empty-state-drawings", "light");
  await expect(drawings.locator("[data-drawing]")).toHaveCount(9);
  const marks = await story(page, "identity-marks", "light");
  await expect(marks.locator("[data-glyph]")).toHaveCount(6);
  await expect(marks.locator("[data-monogram]")).toHaveCount(4);
});

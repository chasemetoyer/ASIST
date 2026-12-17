// U1.2: the chart kit. Every chart has axes, units and n; the dot plot draws each arm's 95% interval and
// refuses another phase; the sweep grid is a neutral ramp with censored cells hatched and labelled, never
// colored by arm; the line plot labels its series directly; axe, both themes.
import { test, expect, type Locator } from "@playwright/test";
import { serious, story, THEMES } from "./helpers";

/** Every word in the chart is drawn whole, inside the chart, and no two overlap (checked on what is drawn). */
async function wordsApartAndInside(svg: Locator) {
  const { frame, boxes } = await svg.evaluate((el) => {
    const r = el.getBoundingClientRect();
    return {
      frame: { x: r.x, y: r.y, w: r.width, h: r.height },
      boxes: [...el.querySelectorAll("text")].map((t) => { const b = t.getBoundingClientRect(); return { text: t.textContent ?? "", x: b.x, y: b.y, w: b.width, h: b.height }; }),
    };
  });
  for (const b of boxes) {
    expect(b.x, `"${b.text}" starts inside the chart`).toBeGreaterThanOrEqual(frame.x);
    expect(b.y, `"${b.text}" starts inside the chart`).toBeGreaterThanOrEqual(frame.y);
    expect(b.x + b.w, `"${b.text}" ends inside the chart`).toBeLessThanOrEqual(frame.x + frame.w);
    expect(b.y + b.h, `"${b.text}" ends inside the chart`).toBeLessThanOrEqual(frame.y + frame.h);
  }
  for (const [i, a] of boxes.entries()) for (const b of boxes.slice(i + 1)) {
    const apart = a.x + a.w <= b.x || b.x + b.w <= a.x || a.y + a.h <= b.y || b.y + b.h <= a.y;
    expect(apart, `"${a.text}" and "${b.text}" don't overlap`).toBe(true);
  }
}

for (const theme of THEMES) {
  test(`the dot plot: axes, unit, n, each seed, each mean and its 95% interval (${theme}); axe`, async ({ page }) => {
    const root = await story(page, "dot-interval-plot", theme);
    const svg = root.locator("svg[role=img]");
    await expect(svg.locator("[data-axis=x]")).toHaveCount(1);
    await expect(svg.locator("[data-axis=y]")).toHaveCount(1);
    await expect(svg.locator("[data-unit]")).toHaveText("steps");
    await expect(svg.locator("[data-tick]")).toHaveCount(3);
    for (const arm of ["memory 4", "memory 16", "no memory"]) {
      await expect(svg.locator(`[data-n="${arm}"]`)).toHaveText("n=6");
      await expect(svg.locator(`circle[data-arm="${arm}"]`)).toHaveCount(6);
      await expect(svg.locator(`[data-interval="${arm}"]`)).toHaveCount(1);
      await expect(svg.locator(`[data-mean="${arm}"]`)).toHaveCount(1);
    }
    await expect(root.locator("figcaption")).toContainText("95% interval");
    await wordsApartAndInside(svg);
    expect(await serious(page)).toEqual([]);
  });

  test(`a chart refuses arms of another phase (${theme})`, async ({ page }) => {
    const root = await story(page, "dot-interval-mixed", theme);
    await expect(root.getByRole("alert")).toContainText("pilot and confirmatory are never in one chart");
    // No chart is drawn; the refusal's only drawing is its red mark (U1.4: hues are marks).
    await expect(root.locator('svg:not([aria-hidden="true"])')).toHaveCount(0);
    await expect(root.getByRole("alert").locator("svg.text-red")).toHaveCount(1);
  });

  test(`the sweep grid: a neutral ramp, censored cells hatched with their reason, no arm colors (${theme}); axe`, async ({ page }) => {
    const root = await story(page, "sweep-grid", theme);
    await expect(root.locator('[data-cell="memory 16|2"] [aria-label]')).toHaveAttribute("aria-label", "censored: its shard was cut at the sweep's wall clock");
    const ramps = await root.locator("[data-ramp]").evaluateAll((els) => els.map((e) => Number((e as HTMLElement).style.opacity)));
    expect(ramps.length).toBe(7);
    expect(new Set(ramps.map((x) => x.toFixed(3))).size).toBeGreaterThan(1);
    const styles = await root.locator("table").evaluate((t) => [t, ...t.querySelectorAll("*")].map((n) => `${n.getAttribute("style") ?? ""} ${n.getAttribute("class") ?? ""}`).join(" "));
    expect(styles).not.toMatch(/--data-/);
    expect(await serious(page)).toEqual([]);
  });

  test(`the line plot: axes, units, and each series labelled directly with its n (${theme}); axe`, async ({ page }) => {
    const root = await story(page, "line-plot", theme);
    const svg = root.locator("svg[role=img]");
    await expect(svg.locator("[data-unit]")).toHaveText("score (0–1)");
    await expect(svg.locator('[data-series="Novelty Analyst"] text')).toHaveText("Novelty Analyst (n=4)");
    await expect(svg.locator('[data-series="Research Critic"] text')).toHaveText("Research Critic (n=4)");
    await wordsApartAndInside(svg);
    expect(await serious(page)).toEqual([]);
  });
}

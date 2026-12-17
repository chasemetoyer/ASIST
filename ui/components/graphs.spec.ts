// U1.2: the graph frame (citations left to right, lineage top-down, every edge labelled by its relation,
// a picture with nothing focusable) and the technical diagram (crisp for what happened, dashed for what is
// planned, each stage's chip); axe, both themes. Positions are read from what is drawn, the boxes on the
// page, not from React Flow's transforms: those are right even when nothing is placed (the gallery once
// lacked React Flow's stylesheet, and only its baselines showed it).
import { test, expect, type Locator } from "@playwright/test";
import { serious, story, THEMES } from "./helpers";

type Box = { x: number; y: number; width: number; height: number };

async function positions(root: Locator) {
  await expect(root.locator(".react-flow__node").first()).toBeVisible();
  const frame = (await root.locator(".react-flow").boundingBox())!;
  const boxes: Record<string, Box> = {};
  for (const node of await root.locator(".react-flow__node").all()) boxes[(await node.getAttribute("data-id"))!] = (await node.boundingBox())!;
  const all = Object.values(boxes);
  // Every node is drawn inside the frame, and no two overlap.
  for (const b of all) {
    expect(b.width).toBeGreaterThan(0);
    expect(b.x).toBeGreaterThanOrEqual(frame.x);
    expect(b.y).toBeGreaterThanOrEqual(frame.y);
    expect(b.x + b.width).toBeLessThanOrEqual(frame.x + frame.width);
    expect(b.y + b.height).toBeLessThanOrEqual(frame.y + frame.height);
  }
  for (const a of all) for (const b of all) if (a !== b) expect(a.x + a.width <= b.x || b.x + b.width <= a.x || a.y + a.height <= b.y || b.y + b.height <= a.y).toBe(true);
  return boxes;
}

/** Each edge's drawn line (its id is "source->target"), with its arrowhead's reference. */
async function edgeLines(root: Locator) {
  const out: { source: string; target: string; box: Box; marker: string | null }[] = [];
  for (const g of await root.locator(".react-flow__edge").all()) {
    const [source, target] = (await g.getAttribute("data-id"))!.split("->");
    const path = g.locator(".react-flow__edge-path");
    const box = await path.evaluate((el) => { const r = el.getBoundingClientRect(); return { x: r.x, y: r.y, width: r.width, height: r.height }; });
    out.push({ source, target, box, marker: await path.getAttribute("marker-end") });
  }
  return out;
}

for (const theme of THEMES) {
  test(`citations run left to right, each edge says "cites", and nothing in the picture takes focus (${theme}); axe`, async ({ page }) => {
    const root = await story(page, "graph-citations", theme);
    const p = await positions(root);
    expect(p.src_a.x + p.src_a.width).toBeLessThan(p.claim.x);
    expect(p.claim.x + p.claim.width).toBeLessThan(p.inf.x);
    await expect(root.locator(".react-flow__edge-text")).toHaveText(["cites", "cites", "cites"]);
    // Each runs leftward, from the citing record's left side to the cited record's right side, in the gap
    // between their columns, and ends in an arrowhead.
    const lines = await edgeLines(root);
    expect(lines).toHaveLength(3);
    for (const l of lines) {
      expect(l.box.x).toBeGreaterThanOrEqual(p[l.target].x + p[l.target].width - 4);
      expect(l.box.x + l.box.width).toBeLessThanOrEqual(p[l.source].x + 4);
      expect(l.marker).toMatch(/^url\(/);
    }
    await expect(root.getByRole("img", { name: "Its citations: it cites 2, 1 cites it" })).toBeVisible();
    expect(await root.locator(".react-flow__node[tabindex='0']").count()).toBe(0);
    expect(await serious(page)).toEqual([]);
  });

  test(`lineage runs top-down, its edges labelled (${theme}); axe`, async ({ page }) => {
    const root = await story(page, "graph-lineage", theme);
    const p = await positions(root);
    expect(p.base.y + p.base.height).toBeLessThan(p.v1.y);
    expect(p.v1.y).toBe(p.v2.y);
    await expect(root.locator(".react-flow__edge-text")).toHaveText(["child", "child"]);
    // Each runs down, from the parent's bottom to the child's top, and ends in an arrowhead.
    const lines = await edgeLines(root);
    expect(lines).toHaveLength(2);
    for (const l of lines) {
      expect(l.box.y).toBeGreaterThanOrEqual(p[l.source].y + p[l.source].height - 4);
      expect(l.box.y + l.box.height).toBeLessThanOrEqual(p[l.target].y + 4);
      expect(l.marker).toMatch(/^url\(/);
    }
    expect(await serious(page)).toEqual([]);
  });

  test(`the technical diagram: crisp for what happened, dashed for what is planned, each stage's chip (${theme}); axe`, async ({ page }) => {
    const root = await story(page, "tech-diagram", theme);
    const style = (id: string) => root.locator(`[data-stage="${id}"] > div`).first().evaluate((el) => getComputedStyle(el).borderStyle);
    expect(await style("repair")).toBe("solid");
    expect(await style("review")).toBe("dashed");
    await expect(root.locator('[data-stage="impl"] [data-state="running"]')).toContainText("Running");
    expect(await serious(page)).toEqual([]);
  });
}

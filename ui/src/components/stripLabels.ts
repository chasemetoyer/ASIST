// U2.1: where a compact strip's labels sit (TechDiagram's compact form, the Overview's workflow strip); pure, so
// `node --test` checks it. The unit is a slot, one per stage. Labels alternate above and below their stages, so
// each may span two slots without touching the next label on its row. The current stage's label spans four, and
// the labels on its row that it would touch are hidden; every stage's name stays in the strip's text for screen
// readers. Each box stays inside the strip: a label at an edge is narrowed, and the current one is moved in.
export type LabelBox = { left: number; width: number; align: "start" | "center" | "end"; hidden: boolean };

export function labelBoxes(n: number, current: number): LabelBox[] {
  const boxes = Array.from({ length: n }, (_, i): LabelBox => {
    const isCurrent = i === current;
    const w = isCurrent ? Math.min(4, n) : 2;
    let left = i + 0.5 - w / 2;
    let right = left + w;
    let align: LabelBox["align"] = "center";
    if (isCurrent) {
      // Moved in whole, so the current stage's name is never narrowed.
      if (left < 0) [left, right, align] = [0, right - left, "start"];
      if (right > n) [left, right, align] = [left - (right - n), n, "end"];
    } else {
      if (left < 0) [left, align] = [0, "start"];
      if (right > n) [right, align] = [n, "end"];
    }
    return { left, width: right - left, align, hidden: false };
  });
  const c = boxes[current];
  if (c) {
    for (let i = current % 2; i < n; i += 2) {
      const b = boxes[i];
      if (i !== current && b.left < c.left + c.width && c.left < b.left + b.width) b.hidden = true;
    }
  }
  return boxes;
}

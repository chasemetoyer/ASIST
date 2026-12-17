// Lineage layouts: experiments for the Tree view, harness versions for their list.

export interface LineageNode {
  id: string;
  parentId: string | null;
}

export const COLUMN = 280;
export const ROW = 170;

/** Layered layout: depth sets the row; leaves take successive columns and parents centre over them. */
export function layoutTree(nodes: LineageNode[]) {
  const ids = new Set(nodes.map((n) => n.id));
  const children = new Map<string, LineageNode[]>();
  const roots: LineageNode[] = [];
  for (const n of nodes) {
    if (n.parentId && ids.has(n.parentId)) children.set(n.parentId, [...(children.get(n.parentId) ?? []), n]);
    else roots.push(n);
  }
  const positions = new Map<string, { x: number; y: number }>();
  let column = 0;
  const place = (n: LineageNode, depth: number): number => {
    const kids = children.get(n.id) ?? [];
    const x = kids.length ? kids.map((k) => place(k, depth + 1)).reduce((a, b) => a + b, 0) / kids.length : column++ * COLUMN;
    positions.set(n.id, { x, y: depth * ROW });
    return x;
  };
  roots.forEach((r) => place(r, 0));
  return positions;
}

/** Depth-first order for an indented list: each parent before its children, in the given
 * order. A node whose parent is missing is a root, and a cycle (a store edited outside MROS)
 * cannot loop. */
export function indentedTree<T extends LineageNode>(nodes: T[]): { node: T; depth: number }[] {
  const ids = new Set(nodes.map((n) => n.id));
  const children = new Map<string, T[]>();
  const roots: T[] = [];
  for (const n of nodes) {
    if (n.parentId && n.parentId !== n.id && ids.has(n.parentId)) children.set(n.parentId, [...(children.get(n.parentId) ?? []), n]);
    else roots.push(n);
  }
  const out: { node: T; depth: number }[] = [];
  const seen = new Set<string>();
  const visit = (n: T, depth: number) => {
    if (seen.has(n.id)) return;
    seen.add(n.id);
    out.push({ node: n, depth });
    for (const child of children.get(n.id) ?? []) visit(child, depth + 1);
  };
  roots.forEach((r) => visit(r, 0));
  for (const n of nodes) visit(n, 0);
  return out;
}

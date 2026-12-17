// U2.2 (docs/U2-2-HARNESS-EVOLUTION.md §2, §5): the harness versions' lineage, drawn as a tree with its
// connectors, one version a row, laid out here, pure, so `node --test` checks it. Each version follows the one
// it was made from, a level in; those made from the same version run oldest first.
//
// What folds: a version that is a draft (or has no status), that no profile runs now, that its run didn't
// adopt, and that has no held-out result folds, with every version made from it, into one "+N drafts" row
// under the version it was made from (a disclosure that opens to name each). A version adopted, evaluated or
// rejected never folds, nor does any version on the way to one; a root never folds.

export type GraphVersion = {
  id: string;
  parentId: string | null;
  name: string;
  createdAt: number;
  status: string | null;
  origins: { adopted: boolean }[];
  heldOut: unknown[];
};

/** A row's connectors: for each level above it, whether a line runs down past it (more siblings below there). */
type Guides = { depth: number; last: boolean; through: boolean[] };

export type TreeRow =
  | ({ kind: "version"; id: string; version: GraphVersion; adoptedBy: string[] } & Guides)
  | ({ kind: "fold"; id: string; parentId: string; versions: GraphVersion[] } & Guides);

/** Whether a version keeps a row of its own whatever those made from it: adopted, evaluated or rejected. */
export function keepsNode(v: GraphVersion, adoptedNow: ReadonlyMap<string, string[]>): boolean {
  return (adoptedNow.get(v.id)?.length ?? 0) > 0 || v.origins.some((o) => o.adopted) || v.status === "evaluated" || v.status === "rejected" || v.heldOut.length > 0;
}

/** The fold row's id under a version. */
export const foldId = (parentId: string) => `fold:${parentId}`;

export function versionTree(versions: GraphVersion[], adoptedNow: ReadonlyMap<string, string[]>): { rows: TreeRow[]; folded: number } {
  const byId = new Map(versions.map((v) => [v.id, v]));
  const children = new Map<string, GraphVersion[]>();
  const roots: GraphVersion[] = [];
  for (const v of versions) {
    if (v.parentId && v.parentId !== v.id && byId.has(v.parentId)) children.set(v.parentId, [...(children.get(v.parentId) ?? []), v]);
    else roots.push(v);
  }
  const order = (a: GraphVersion, b: GraphVersion) => a.createdAt - b.createdAt || (a.id < b.id ? -1 : a.id > b.id ? 1 : 0);
  roots.sort(order);
  for (const list of children.values()) list.sort(order);

  // Whether a version, or one made from it, keeps a row (memoized; a cycle reads as not kept).
  const shown = new Map<string, boolean>();
  const isShown = (v: GraphVersion, path = new Set<string>()): boolean => {
    const known = shown.get(v.id);
    if (known !== undefined) return known;
    if (path.has(v.id)) return false;
    path.add(v.id);
    const s = keepsNode(v, adoptedNow) || (children.get(v.id) ?? []).some((c) => isShown(c, path));
    shown.set(v.id, s);
    return s;
  };

  const rows: TreeRow[] = [];
  const placed = new Set<string>();
  let folded = 0;
  /** A folded version and every version made from it, oldest first by level. */
  const subtree = (v: GraphVersion): GraphVersion[] => {
    if (placed.has(v.id)) return [];
    placed.add(v.id);
    return [v, ...(children.get(v.id) ?? []).flatMap(subtree)];
  };
  const place = (v: GraphVersion, depth: number, last: boolean, through: boolean[]) => {
    placed.add(v.id);
    rows.push({ kind: "version", id: v.id, version: v, adoptedBy: adoptedNow.get(v.id) ?? [], depth, last, through });
    const kids = (children.get(v.id) ?? []).filter((c) => !placed.has(c.id));
    const visible = kids.filter((c) => isShown(c));
    const hidden = kids.filter((c) => !isShown(c));
    const below = depth === 0 && through.length === 0 ? [] : [...through, !last];
    const items: ({ kind: "version"; v: GraphVersion } | { kind: "fold" })[] = [...visible.map((c) => ({ kind: "version" as const, v: c })), ...(hidden.length ? [{ kind: "fold" as const }] : [])];
    items.forEach((item, i) => {
      const isLast = i === items.length - 1;
      if (item.kind === "version") {
        if (!placed.has(item.v.id)) place(item.v, depth + 1, isLast, below);
      } else {
        const versions = hidden.flatMap(subtree);
        folded += versions.length;
        rows.push({ kind: "fold", id: foldId(v.id), parentId: v.id, versions, depth: depth + 1, last: isLast, through: below });
      }
    });
  };
  roots.forEach((r) => { if (!placed.has(r.id)) place(r, 0, true, []); });
  // Versions a cycle kept from every root: each from its topmost version not yet placed, so the versions made
  // from a cycle still sit under it; none is lost.
  for (const v of [...versions].sort(order)) {
    if (placed.has(v.id)) continue;
    let top = v;
    const seen = new Set([v.id]);
    for (let p = byId.get(top.parentId ?? ""); p && !placed.has(p.id) && !seen.has(p.id); p = byId.get(top.parentId ?? "")) {
      seen.add(p.id);
      top = p;
    }
    place(top, 0, true, []);
  }
  return { rows, folded };
}

/** The card kinds Harness Evolution shows for your decision: an improvement's run, a candidate's adoption, the
 *  judge's canary and a measured rollout. */
export const HARNESS_CARD_KINDS = ["improvement-run", "harness-adoption", "judge-canary", "harness2-measure"];

/** The page's line of state: its versions by status in the server's words, how many profiles run one now, and
 *  how many of its cards wait for your decision. */
export function harnessStateLine(p: { statuses: (string | null)[]; running: number; waiting: number }): string {
  const counts = new Map<string, number>();
  for (const s of p.statuses) counts.set(s ?? "no status", (counts.get(s ?? "no status") ?? 0) + 1);
  const first = ["evaluated", "draft", "rejected"];
  const words = [...first.filter((s) => counts.has(s)), ...[...counts.keys()].filter((s) => !first.includes(s)).sort()].map((s) => {
    const n = counts.get(s)!;
    return `${n} ${s === "draft" && n !== 1 ? "drafts" : s === "no status" ? "with no status" : s}`;
  });
  const n = p.statuses.length;
  const versions = n === 0 ? "No harness version yet." : `${n} harness version${n === 1 ? "" : "s"}: ${words.join(", ")}.`;
  const running = n === 0 ? "" : p.running === 0 ? " No profile runs one now." : ` ${p.running} profile${p.running === 1 ? " runs" : "s run"} one now.`;
  const waiting = p.waiting === 0 ? " No card here waits for your decision." : ` ${p.waiting} card${p.waiting === 1 ? " here waits" : "s here wait"} for your decision.`;
  return `${versions}${running}${waiting}`;
}

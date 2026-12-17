// U2.2: Harness Evolution's lineage tree (docs/U2-2-HARNESS-EVOLUTION.md §2, §4, §5), checked without a
// browser: every version is in the tree once, on a row of its own or folded; a version adopted, evaluated or
// rejected keeps its row; each row follows the version it was made from, a level in; each row's connectors
// say whether more siblings follow; and the folded counts add up.
import { test } from "node:test";
import assert from "node:assert/strict";
import { foldId, harnessStateLine, keepsNode, versionTree, type GraphVersion, type TreeRow } from "../src/views/versionGraph.ts";

const v = (id: string, parentId: string | null, at: number, extra: Partial<GraphVersion> = {}): GraphVersion => ({ id, parentId, name: id, createdAt: at, status: "draft", origins: [], heldOut: [], ...extra });

/** The rules, checked on any lineage. */
function holds(versions: GraphVersion[], adoptedNow: Map<string, string[]>, at: string) {
  const { rows, folded } = versionTree(versions, adoptedNow);
  const own = rows.flatMap((r) => (r.kind === "version" ? [r.id] : []));
  const inFolds = rows.flatMap((r) => (r.kind === "fold" ? r.versions.map((x) => x.id) : []));
  assert.deepEqual([...own, ...inFolds].sort(), versions.map((x) => x.id).sort(), `${at}: every version once`);
  assert.equal(folded, inFolds.length, `${at}: the folded count`);
  const byId = new Map(versions.map((x) => [x.id, x]));
  for (const x of versions) if (keepsNode(x, adoptedNow)) assert.ok(own.includes(x.id), `${at}: ${x.id} kept`);
  const index = new Map(rows.map((r, i) => [r.id, i]));
  const inCycle = (id: string) => {
    const seen = new Set<string>();
    for (let p = byId.get(id)?.parentId; p && byId.has(p) && !seen.has(p); p = byId.get(p)?.parentId) {
      if (p === id) return true;
      seen.add(p);
    }
    return false;
  };
  rows.forEach((r, i) => {
    assert.equal(r.through.length, Math.max(0, r.depth - 1), `${at}: ${r.id}'s connectors, one per level above it`);
    const parent = r.kind === "fold" ? r.parentId : byId.get(r.id)!.parentId;
    if (r.kind === "fold") {
      assert.equal(r.id, foldId(r.parentId));
      for (const x of r.versions) {
        assert.equal(keepsNode(x, adoptedNow), false, `${at}: ${x.id} folded though kept`);
      }
    }
    if (parent && index.has(parent) && parent !== r.id && !(r.kind === "version" && inCycle(r.id))) {
      const p = rows[index.get(parent)!];
      assert.ok(index.get(parent)! < i, `${at}: ${r.id} after the version it was made from`);
      assert.equal(r.depth, p.depth + 1, `${at}: ${r.id} a level in`);
      // Its siblings: the rows a level in under the same parent; the last of them, and only it, is last.
      const siblings = rows.filter((s) => s.depth === r.depth && (s.kind === "fold" ? s.parentId : byId.get(s.id)!.parentId) === parent && index.get(s.id)! > index.get(parent)!);
      assert.equal(r.last, siblings[siblings.length - 1] === r, `${at}: ${r.id}'s elbow`);
    } else if (!parent || !byId.has(parent) || parent === r.id) {
      assert.equal(r.depth, 0, `${at}: ${r.id} a root`);
    }
  });
  // A fold row per parent at most.
  const folds = rows.filter((r) => r.kind === "fold").map((r) => (r as Extract<TreeRow, { kind: "fold" }>).parentId);
  assert.equal(new Set(folds).size, folds.length, `${at}: one fold row a parent`);
  return { rows, folded };
}

test("your store's shape: one root, three generations, a version with 14 made from it; adopted and evaluated versions keep their rows, the rest fold", () => {
  const versions: GraphVersion[] = [v("root", null, 0)];
  let at = 1;
  const gen1 = Array.from({ length: 7 }, (_, i) => v(`g1-${i}`, "root", at++));
  versions.push(...gen1);
  versions.push(...Array.from({ length: 14 }, (_, i) => v(`g2-${i}`, "g1-0", at++)), v("g2-x", "g1-1", at++));
  versions.push(...Array.from({ length: 7 }, (_, i) => v(`g3-${i}`, i < 4 ? "g2-0" : "g2-x", at++)));
  const adoptedNow = new Map<string, string[]>([...gen1.map((x) => [x.id, [`profile ${x.id}`]] as [string, string[]]), ["g2-3", ["Research Critic"]], ["g3-5", ["Novelty Analyst"]]]);
  for (const id of ["g2-0", "g2-1", "g2-2", "g2-5", "g3-0", "g3-1", "g3-6"]) versions.find((x) => x.id === id)!.status = "evaluated";
  versions.find((x) => x.id === "g2-7")!.status = "rejected";
  const { rows, folded } = holds(versions, adoptedNow, "your store's shape");
  assert.equal(versions.length, 30);
  assert.equal(folded, 11);
  assert.equal(rows.length, 30 - 11 + 3, "19 versions and three fold rows");
  const critic = rows.find((r) => r.id === "g2-3");
  assert.deepEqual(critic?.kind === "version" ? critic.adoptedBy : null, ["Research Critic"]);
});

test("a small lineage, row by row: each after the one it was made from, the fold last under its parent, the elbows and the lines through", () => {
  const versions = [v("a", null, 0), v("b", "a", 1, { status: "evaluated" }), v("c", "b", 2, { status: "evaluated" }), v("d", "a", 3, { status: "rejected" }), v("e", "a", 4), v("f", "e", 5)];
  const { rows } = holds(versions, new Map(), "small");
  assert.deepEqual(rows.map((r) => `${r.id}:${r.depth}:${r.last ? "└" : "├"}:${r.through.map((t) => (t ? "│" : " ")).join("")}`), [
    "a:0:└:", "b:1:├:", "c:2:└:│", "d:1:├:", "fold:a:1:└:",
  ]);
  const fold = rows[4];
  assert.deepEqual(fold.kind === "fold" ? fold.versions.map((x) => x.id) : null, ["e", "f"]);
});

test("a root never folds, nor a version on the way to a kept one; adopted by its run (Harness²'s flag) or now by a profile keeps a row", () => {
  const versions = [v("r", null, 0), v("x", "r", 1), v("y", "x", 2, { origins: [{ adopted: true }] }), v("z", "r", 3)];
  const { rows, folded } = holds(versions, new Map([["z", ["Paper Author"]]]), "kept");
  assert.deepEqual(rows.map((r) => r.id), ["r", "x", "y", "z"]);
  assert.equal(folded, 0);
  assert.deepEqual(versionTree([v("solo", null, 0)], new Map()).rows.map((r) => r.kind), ["version"]);
});

test("any lineage: the rules hold for random forests, cycles and missing parents included", () => {
  let seed = 7;
  const rand = () => ((seed = (seed * 1103515245 + 12345) % 2 ** 31) / 2 ** 31);
  for (let round = 0; round < 300; round++) {
    const n = 1 + Math.floor(rand() * 40);
    const versions: GraphVersion[] = [];
    for (let i = 0; i < n; i++) {
      const r = rand();
      const parentId = i === 0 || r < 0.08 ? null : r < 0.12 ? `missing-${i}` : r < 0.14 ? `v${i}` : `v${Math.floor(rand() * i)}`;
      const s = rand();
      versions.push(v(`v${i}`, parentId, Math.floor(rand() * 1000), { status: s < 0.15 ? "evaluated" : s < 0.2 ? "rejected" : s < 0.25 ? null : "draft", origins: rand() < 0.1 ? [{ adopted: true }] : [], heldOut: rand() < 0.05 ? [{}] : [] }));
    }
    if (n > 3 && rand() < 0.3) { versions[1].parentId = "v2"; versions[2].parentId = "v1"; }
    const adoptedNow = new Map(versions.filter(() => rand() < 0.15).map((x) => [x.id, ["a profile"]] as [string, string[]]));
    holds(versions, adoptedNow, `round ${round}`);
  }
});

test("the page's line of state: its versions by status in the server's words, the profiles running one, the cards waiting", () => {
  assert.equal(harnessStateLine({ statuses: [...Array(7).fill("evaluated"), ...Array(23).fill("draft")], running: 9, waiting: 0 }), "30 harness versions: 7 evaluated, 23 drafts. 9 profiles run one now. No card here waits for your decision.");
  assert.equal(harnessStateLine({ statuses: ["draft", "rejected", null, "custom"], running: 1, waiting: 2 }), "4 harness versions: 1 draft, 1 rejected, 1 custom, 1 with no status. 1 profile runs one now. 2 cards here wait for your decision.");
  assert.equal(harnessStateLine({ statuses: [], running: 0, waiting: 1 }), "No harness version yet. 1 card here waits for your decision.");
});

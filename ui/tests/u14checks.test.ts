// U1.4's checks (docs/U1-4-VIEWS.md §1). Each allowlist records a file's count from the tree, and must
// equal it: a count that rises fails, and one that falls fails until its allowance is lowered, so the
// lists only shrink and say how far U1.4 has come. U1.4 ends with every list empty.
//   - hue classes on words: a hue colors a mark (an icon, or an element marked aria-hidden or data-mark);
//   - sizes off the scale (12, 13, 14, 16, 20, 24, 32 px): arbitrary px sizes, and Tailwind's lg and 3xl+;
//   - outline-none: no element removes its focus ring;
//   - approval surfaces not yet on ApprovalCard, named by file and function;
//   - the must-keep wording, word for word (docs/U1-INVENTORY.md's must-keep table).
import { test } from "node:test";
import assert from "node:assert/strict";
import { readdirSync, readFileSync, statSync } from "node:fs";
import { join, relative } from "node:path";

const SRC = new URL("../src/", import.meta.url).pathname;
function files(dir: string): string[] {
  return readdirSync(dir).flatMap((n) => (statSync(join(dir, n)).isDirectory() ? files(join(dir, n)) : /\.(ts|tsx)$/.test(n) ? [join(dir, n)] : []));
}
const SOURCES = files(SRC).map((f) => ({ path: relative(SRC, f), text: readFileSync(f, "utf8") }));

/** The opening tag a position sits in, or null when it isn't inside one. */
function openingTag(text: string, at: number): { name: string; full: string } | null {
  const open = text.lastIndexOf("<", at);
  if (open < 0) return null;
  const name = /^<([A-Za-z][\w.]*)/.exec(text.slice(open))?.[1];
  if (!name) return null;
  // Inside the tag if no ">" closes it before `at` (an arrow's "=>" isn't a close).
  if (/[^=]>/.test(text.slice(open, at).replace(/=>/g, "  "))) return null;
  const rest = text.slice(at).replace(/=>/g, "  ");
  const end = at + Math.max(0, rest.search(/>/));
  return { name, full: text.slice(open, end + 1) };
}

export function hueWords(text: string): number {
  const icons = new Set<string>();
  for (const m of text.matchAll(/import\s*\{([^}]*)\}\s*from\s*"lucide-react"/g)) for (const n of m[1].split(",")) icons.add(n.trim().split(/\s+as\s+/).pop()!.trim());
  let words = 0;
  for (const m of text.matchAll(/\btext-(red|green|amber|blue|teal|purple)\b/g)) {
    const tag = openingTag(text, m.index!);
    const mark = !!tag && (icons.has(tag.name) || /aria-hidden|data-mark/.test(tag.full));
    if (!mark) words++;
  }
  return words;
}
export const offScale = (text: string) => [...text.matchAll(/\btext-\[\d+(?:\.\d+)?px\]|\btext-(?:lg|3xl|4xl|5xl|6xl)\b/g)].length;
export const outlineNone = (text: string) => [...text.matchAll(/\boutline-none\b/g)].length;

function countsBy(f: (text: string) => number): Record<string, number> {
  return Object.fromEntries(SOURCES.map((s) => [s.path, f(s.text)]).filter(([, n]) => (n as number) > 0));
}
function checkAllowance(name: string, now: Record<string, number>, allowed: Record<string, number>) {
  if (process.env.PRINT_COUNTS) console.log(name, JSON.stringify(now));
  const wrong = [...new Set([...Object.keys(now), ...Object.keys(allowed)])].sort()
    .filter((f) => (now[f] ?? 0) !== (allowed[f] ?? 0))
    .map((f) => `${f}: ${now[f] ?? 0}, allowed ${allowed[f] ?? 0} (${(now[f] ?? 0) > (allowed[f] ?? 0) ? "rose" : "fell: lower its allowance"})`);
  assert.deepEqual(wrong, [], name);
}

// Counts from the tree when U1.4 began; each view's commit lowered its own. U1.4's last step emptied them:
// a count above zero now fails.
const HUE_WORDS: Record<string, number> = {};
const OFF_SCALE: Record<string, number> = {};
const OUTLINE_NONE: Record<string, number> = {};

test("hue classes color marks, not words: each file's count only falls", () => checkAllowance("hue words", countsBy(hueWords), HUE_WORDS));
test("sizes stay on the scale: each file's count of off-scale sizes only falls", () => checkAllowance("off-scale sizes", countsBy(offScale), OFF_SCALE));
test("no element removes its focus ring: each file's count of outline-none only falls", () => checkAllowance("outline-none", countsBy(outlineNone), OUTLINE_NONE));

// Every function that decides an approval renders ApprovalCard; those still pending are named.
const DECIDES = /api\.(approve|approveApplied|approveObjective|deny|researchChoose|researchDecline)\(/;
// U1.4, batch 5: none; every approval surface is on ApprovalCard.
const NOT_YET = new Set<string>([]);
test("every approval surface is on ApprovalCard, apart from those named as not yet moved", () => {
  const sites: string[] = [];
  const moved: string[] = [];
  for (const s of SOURCES.filter((x) => !x.path.endsWith("api.ts"))) {
    const lines = s.text.split("\n");
    const bodies = new Map<string, string[]>();
    let current = "(top level)";
    for (const l of lines) {
      const m = /^(?:export )?(?:default )?function (\w+)/.exec(l);
      if (m) current = m[1];
      bodies.set(current, [...(bodies.get(current) ?? []), l]);
    }
    for (const [fn, body] of bodies) {
      const text = body.join("\n");
      if (!DECIDES.test(text)) continue;
      const site = `${s.path}#${fn}`;
      sites.push(site);
      if (/<ApprovalCard[\s/>]/.test(text) && NOT_YET.has(site)) moved.push(`${site} renders ApprovalCard now: take it off the list`);
      if (!/<ApprovalCard[\s/>]/.test(text) && !NOT_YET.has(site)) moved.push(`${site} decides an approval without ApprovalCard`);
    }
  }
  if (process.env.PRINT_COUNTS) console.log("sites", JSON.stringify(sites));
  for (const site of NOT_YET) if (!sites.includes(site)) moved.push(`${site} decides no approval: take it off the list`);
  assert.deepEqual(moved, []);
});

// The must-keep wording: each quoted piece of each row, split where the row writes a placeholder.
const INVENTORY = readFileSync(new URL("../../docs/U1-INVENTORY.md", import.meta.url), "utf8");
const MUST_KEEP = (() => {
  const start = INVENTORY.indexOf("## The must-keep wording");
  const table = INVENTORY.slice(start).split("\n\n").find((block) => block.startsWith("| Id |"))!;
  return table.split("\n").filter((l) => /^\| [A-Z]{2,3}-\d+ \|/.test(l)).map((l) => {
    const cells = l.split("|").map((c) => c.trim());
    const [, id, words] = cells;
    // Its source files: the UI's (ui/src/…) or, for text the server sends, the server's (src/….rs).
    const sources = [...new Set([...`${cells[3]} ${cells[4]}`.matchAll(/src\/[\w./]+\.(?:tsx?|rs)/g)].map((m) => m[0]))];
    // Each piece trimmed to its words: a placeholder's neighbours ("), " or " ·") are composition, not wording.
    const pieces = [...words.matchAll(/"([^"]+)"/g)]
      .flatMap((m) => m[1].split(/\$?\{[^}]*\}|…/))
      .map((p) => p.replace(/\s+/g, " ").replace(/^[^A-Za-z]+|[^A-Za-z.!?]+$/g, "").trim())
      .filter((p) => p.length >= 12);
    return { id, pieces, sources };
  });
})();
// Some of it is the server's text, which the page shows as sent (a card's detail): the server's source
// counts too (its own wording is held by U1-N3's empty backend diff). JSX text wraps across lines:
// compared with its whitespace collapsed.
function rust(dir: string): string[] {
  return readdirSync(dir).flatMap((n) => (statSync(join(dir, n)).isDirectory() ? rust(join(dir, n)) : n.endsWith(".rs") ? [readFileSync(join(dir, n), "utf8")] : []));
}
const SERVER = rust(new URL("../../src/", import.meta.url).pathname);
const EVERY = [...SOURCES.map((s) => s.text), ...SERVER].join("\n").replace(/\s+/g, " ");

/** Pieces composed in code (a variable inside the phrase, or a server string joined across lines), so
 * found whole in no source: checked on the rendered pages, and by hand at the inventory's tick-off. */
const COMPOSED = new Set([
  'RP-20: "cases, so its verdicts can count. Its sealed set"',
  'RP-20: "and committed by their hash before any prompt existed. Generated from the full texts stored in your MROS (never committed), from seed"',
  'RP-20: "A prompt changed after it is a new version, needing a new sealed set written apart. You may add cases of your own before it runs. About"',
  'RP-41: "frozen by the card."',
  'RP-102: "not judged: its input addressed the judge, so it requires review."',
  'RP-102: "no verdict: the judge was unavailable, so it requires review."',
  'AC-59: "Harness: none"',
  'AC-194: "attempt per ticket"',
  'AC-194: "per ticket · metered spending up to"',
  'AC-194: "for Claude Code at API prices) · up to"',
  'AC-194: "follow-ups need your approval"',
  'AC-220: "new assignments run it, running ones kept theirs · you, under"',
  'AC-238: "Extended at your approval: its agents may also query"',
  'TK-50: "changed outside MROS), on your card"',
  'HE-38: "Colima running."',
  'HE-62: "judge calls (one per rubric, for each deliverable) · expected"',
  'HE-172: "TaskBench, held out"',
  'HE-172: "TaskBench, repair"',
  'HE-172: "TaskBench, regression"',
  'HE-172: "TaskBench, held out though not independent (never generalization"',
  'PS-10: "requested by you"',
  'PS-10: "requested by an agent or script"',
  'EN-14: "A run receives only the variables its experiment declares; agent chats receive none unless assigned. Handing a secret to a job needs the MROS window. Provider keys (Meta, Baseten, Modal) are on Providers & Spending. Stored in"',
  `RP-20: "set under another paper's passage (none of these may pass). For information only"`,
  `RP-20: "of your objectives' real claims, judged as in production. The bar, over the sealed and generated cases: at least"`,
  `RP-41: "of its chain failing / its chain's claims passing, and"`,
  `RP-97: "MROS's own check, what MROS vouches for. 2: MROS's claim judge: a model's judgment, not MROS's verification. 3: the Research Critic, an agent. What counts is each claim's standing, which says why."`,
  `RP-102: "supports the claim / partly supports it: overstated / does not support it / contradicts it / uncertain: requires review; the passage is a reported result / the authors' interpretation / another work's result / unclear. Not counted: no calibration of its judge holds. Changed outside MROS: not counted."`,
  `AC-138: "Claude Code runs agents with a setup token you create, so its sandbox needs neither your Keychain nor your home folder. In Terminal, run claude setup-token (it needs your Claude subscription) and paste the token it prints here. MROS keeps it in its own Keychain item, never shows it again, never gives it to runs, and hands it to Claude Code on a private channel its commands can't read."`,
  `RM-33: "The claim judge's verdict on link"`,
]);

/** Rows whose words moved to another file since the inventory was taken (a shared component took them). */
const MOVED: Record<string, string[]> = {
  // The row names the pane that shows the card's detail; the words are the server's (src/calibration.rs:411-418).
  "RP-20": ["src/calibration.rs"],
};

/** A source file's text, whitespace collapsed: ui/src's first, else the server's. */
function sourceText(path: string): string {
  for (const base of ["../", "../../"]) {
    try {
      return readFileSync(new URL(base + path, import.meta.url), "utf8").replace(/\s+/g, " ");
    } catch {
      /* not under this base */
    }
  }
  return "";
}

test("the must-keep wording is kept word for word, in the files its rows name", () => {
  assert.ok(MUST_KEEP.length >= 30, `${MUST_KEEP.length} rows read`);
  const all = MUST_KEEP.flatMap(({ id, pieces }) => pieces.map((p) => `${id}: "${p}"`));
  const where = new Map(MUST_KEEP.map((r) => [r.id, MOVED[r.id] ?? r.sources]));
  const found = (entry: string) => {
    const id = entry.slice(0, entry.indexOf(":"));
    const piece = entry.slice(entry.indexOf('"') + 1, -1);
    const files = where.get(id) ?? [];
    return files.length ? files.some((f) => sourceText(f).includes(piece)) : EVERY.includes(piece);
  };
  const strict = all.filter((e) => !COMPOSED.has(e));
  assert.ok(strict.length >= 60, `${strict.length} pieces checked word for word`);
  assert.deepEqual(strict.filter((e) => !found(e)), [], "reworded, or gone");
  // The composed list stays exact: a piece that becomes whole in the source leaves it.
  assert.deepEqual([...COMPOSED].filter((e) => !all.includes(e) || found(e)), [], "no longer composed: take it off the list");
});

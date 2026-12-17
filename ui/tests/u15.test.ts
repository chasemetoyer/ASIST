// U1.5's checks (docs/U1-5-IDENTITY.md §3): the long form only on About, with its clarifying line; no copy
// that says Harness² or an agent trains, learns or fine-tunes; the identity glyph's rules; the monograms;
// the name on the brand surfaces.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readdirSync, readFileSync, statSync } from "node:fs";
import { join, relative } from "node:path";
import { configSeed, glyphCells, monogram, NAME } from "../src/identity.ts";

const SRC = new URL("../src/", import.meta.url).pathname;
function files(dir: string): string[] {
  return readdirSync(dir).flatMap((n) => (statSync(join(dir, n)).isDirectory() ? files(join(dir, n)) : /\.(ts|tsx)$/.test(n) ? [join(dir, n)] : []));
}
const SOURCES = files(SRC).map((f) => ({ path: relative(SRC, f), text: readFileSync(f, "utf8") }));
/** The interface's own words: string literals and JSX text, comments left out. */
function strings(text: string): string[] {
  const bare = text.replace(/\{\/\*[\s\S]*?\*\/\}|\/\*[\s\S]*?\*\/|\/\/[^\n]*/g, "");
  return [...bare.matchAll(/"([^"\n]*)"|`([^`]*)`|>([^<>{}]+)</g)].map((m) => (m[1] ?? m[2] ?? m[3]).trim()).filter(Boolean);
}

const LONG_FORM = "Autonomous Synthesis and Iterative Self-Training Lab";
const CLARIFYING = "In A.S.I.S.T., self-training means the lab revises its agents' working methods: their prompts, guardrails, skills and tool guidance. It never trains a model's weights.";

test("the long form appears only on the About screen, and always with its clarifying line", () => {
  const holding = SOURCES.filter((s) => s.text.includes("Self-Training")).map((s) => s.path);
  assert.deepEqual(holding, ["pages/SettingsPage.tsx"]);
  const about = SOURCES.find((s) => s.path === "pages/SettingsPage.tsx")!.text;
  assert.ok(about.includes(LONG_FORM) && about.includes(CLARIFYING), "the long form beside its clarifying line, word for word");
});

// Strings that use these words and say nothing of the kind: a file name, a disclaimer, a provider's own
// training on your data, and the long form with its clarifying line.
const ALLOWED = new Set([
  "python3 train.py",
  "It is not evidence that an AI agent learned anything.",
  "Allow contributor-mode models, which let Meta train on your prompts and completions",
  LONG_FORM,
  CLARIFYING,
]);
test("no copy says Harness² or an agent trains, learns or fine-tunes (the master plan's rule)", () => {
  const found = SOURCES.flatMap((s) => strings(s.text).filter((t) => /\b(trains?|trained|training|learns?|learned|learning|fine[- ]?tun\w*)\b/i.test(t) && !ALLOWED.has(t)).map((t) => `${s.path}: ${t}`));
  assert.deepEqual(found, []);
});

test("the identity glyph: 5 × 5, symmetric, never blank, the same for the same configuration", () => {
  for (let seed = 0; seed < 5000; seed += 7) {
    const cells = glyphCells(seed);
    assert.equal(cells.length, 5);
    for (const row of cells) {
      assert.equal(row.length, 5);
      assert.deepEqual(row, [...row].reverse(), `seed ${seed} is symmetric`);
    }
    assert.ok(cells.some((r) => r.some(Boolean)), `seed ${seed} isn't blank`);
    assert.deepEqual(glyphCells(seed), cells, "deterministic");
  }
  // Its seed reads the configuration, whatever the keys' order; a change in it changes the seed.
  assert.equal(configSeed("python3 run.py", { a: 1, b: { c: 2, d: 3 } }), configSeed("python3 run.py", { b: { d: 3, c: 2 }, a: 1 }));
  assert.notEqual(configSeed("python3 run.py", { a: 1 }), configSeed("python3 run.py", { a: 2 }));
  assert.notEqual(configSeed("python3 run.py", {}), configSeed("python3 train.py", {}));
  // The glyphs vary: a thousand configurations give many patterns, not a handful.
  const patterns = new Set(Array.from({ length: 1000 }, (_, i) => JSON.stringify(glyphCells(configSeed("python3 run.py", { seed: i })))));
  assert.ok(patterns.size > 300, `${patterns.size} patterns`);
});

test("an agent's monogram: two letters from its name", () => {
  assert.equal(monogram("Novelty Analyst"), "NA");
  assert.equal(monogram("Research Critic"), "RC");
  assert.equal(monogram("Experimental Engineer"), "EE");
  assert.equal(monogram("Novelty Analyst baseline"), "NA");
  assert.equal(monogram("critic"), "CR");
  assert.equal(monogram(""), "?");
});

test("the name on the brand surfaces: the window's title, the rail's wordmark and footer", () => {
  assert.equal(NAME, "A.S.I.S.T.");
  assert.match(readFileSync(new URL("../index.html", import.meta.url), "utf8"), /<title>A\.S\.I\.S\.T\.<\/title>/);
  const rail = SOURCES.find((s) => s.path === "shell/Sidebar.tsx")!.text;
  assert.ok(!rail.includes("Metoyer Research OS") && !/MROS \{runtime/.test(rail), "the rail names A.S.I.S.T., not MROS");
  assert.ok(rail.includes("<Wordmark") && rail.includes("A.S.I.S.T. <span"), "the wordmark in its header, the name in its footer");
});

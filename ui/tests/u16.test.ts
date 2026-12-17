// U1.6's checks (docs/U1-6-CUSTOMIZATION.md §5): every preference read back (its default, an unknown
// value, a number out of range clamped), the row heights for each density and text size, the CSS that
// carries them, and index.html's pre-paint script, which must read the browser copy exactly as
// appearance.ts does.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { runInNewContext } from "node:vm";
import { APPEARANCE_KEY, DEFAULT_APPEARANCE, htmlAttributes, readAppearance, rowHeight, textScaleOf, TEXT_SCALES } from "../src/appearance.ts";

test("each appearance preference read back: its default, an unknown value, a number clamped to its range", () => {
  assert.deepEqual(readAppearance(undefined), DEFAULT_APPEARANCE);
  assert.deepEqual(readAppearance(null), DEFAULT_APPEARANCE);
  assert.deepEqual(readAppearance("comfortable"), DEFAULT_APPEARANCE);
  assert.deepEqual(readAppearance({}), { density: "compact", textScale: 100, reduceMotion: false });
  assert.deepEqual(readAppearance({ density: "comfortable", textScale: 130, reduceMotion: true }), { density: "comfortable", textScale: 130, reduceMotion: true });
  // Density: only "comfortable" is comfortable.
  for (const d of ["Comfortable", "cozy", 1, true, null]) assert.equal(readAppearance({ density: d }).density, "compact", String(d));
  // Motion: only true turns it off.
  for (const m of ["true", 1, "on", null]) assert.equal(readAppearance({ reduceMotion: m }).reduceMotion, false, String(m));
  // Text size: clamped to 90–130, then the nearest step; a tie takes the smaller; nonsense is 100.
  const cases: [unknown, number][] = [[89, 90], [10, 90], [131, 130], [500, 130], [104, 100], [106, 110], [95, 90], [125, 120], ["120", 120], [" 110 ", 110], ["abc", 100], ["", 100], [true, 100], [null, 100], [Number.NaN, 100], [Number.POSITIVE_INFINITY, 100]];
  for (const [v, want] of cases) assert.equal(textScaleOf(v), want, `textScale ${String(v)}`);
  assert.deepEqual([...TEXT_SCALES], [90, 100, 110, 120, 130]);
});

test("a fixed-height row: its compact base, plus the comfortable extra, times the text size", () => {
  const at = (density: "compact" | "comfortable", textScale: 90 | 100 | 110 | 120 | 130) => ({ density, textScale });
  // The defaults are U1.5's heights exactly.
  assert.equal(rowHeight(44, "list", at("compact", 100)), 44);
  assert.equal(rowHeight(32, "table", at("compact", 100)), 32);
  assert.equal(rowHeight(28, "table", at("compact", 100)), 28);
  // Comfortable: 44 → 56, 32 → 40.
  assert.equal(rowHeight(44, "list", at("comfortable", 100)), 56);
  assert.equal(rowHeight(32, "table", at("comfortable", 100)), 40);
  // Scaled and rounded.
  assert.equal(rowHeight(44, "list", at("compact", 130)), 57);
  assert.equal(rowHeight(44, "list", at("comfortable", 130)), 73);
  assert.equal(rowHeight(32, "table", at("comfortable", 130)), 52);
  assert.equal(rowHeight(44, "list", at("compact", 90)), 40);
  // It grows with the text: never smaller at a larger size.
  for (const kind of ["list", "table"] as const) {
    for (const density of ["compact", "comfortable"] as const) {
      const hs = TEXT_SCALES.map((s) => rowHeight(44, kind, at(density, s)));
      assert.deepEqual(hs, [...hs].sort((a, b) => a - b), `${kind} ${density}`);
    }
  }
});

test("the CSS carries them: four text sizes on <html>, and motion off under the switch or the system", () => {
  const css = readFileSync(new URL("../src/styles/theme.css", import.meta.url), "utf8");
  for (const s of [90, 110, 120, 130]) assert.match(css, new RegExp(`html\\[data-text-scale="${s}"\\] \\{ font-size: ${s}%; \\}`));
  assert.ok(!css.includes('data-text-scale="100"'), "100% sets nothing, so the default is U1.5's look");
  assert.match(css, /html\[data-reduce-motion="on"\] \*, html\[data-reduce-motion="on"\] \*::before, html\[data-reduce-motion="on"\] \*::after \{\s*animation: none !important; transition: none !important;/);
  assert.match(css, /@media \(prefers-reduced-motion: reduce\) \{\s*\*, \*::before, \*::after \{ animation: none !important; transition: none !important; \}/);
});

test("index.html's pre-paint script reads the browser copy exactly as appearance.ts does", () => {
  const html = readFileSync(new URL("../index.html", import.meta.url), "utf8");
  const script = html.match(/<script>([\s\S]*?)<\/script>/)![1];
  assert.ok(script.includes(`"${APPEARANCE_KEY}"`), "the same key");
  const stored: unknown[] = [
    undefined, "not json", "null", "42", "[]", "{}",
    { density: "comfortable", textScale: 130, reduceMotion: true },
    { density: "Comfortable", textScale: "120", reduceMotion: "true" },
    { textScale: 95 }, { textScale: 89 }, { textScale: 131 }, { textScale: "abc" }, { textScale: "" }, { textScale: null }, { textScale: true },
    { density: "comfortable" }, { reduceMotion: true },
  ];
  for (const value of stored) {
    const raw = value === undefined ? null : typeof value === "string" ? value : JSON.stringify(value);
    const dataset: Record<string, string> = {};
    runInNewContext(script, {
      localStorage: { getItem: (k: string) => (k === APPEARANCE_KEY ? raw : null) },
      document: { documentElement: { dataset, classList: { add() {} } } },
      window: { matchMedia: () => ({ matches: false }) },
      JSON, Math, Number, String, isFinite,
    });
    let parsed: unknown = {};
    try {
      parsed = raw === null ? {} : JSON.parse(raw);
    } catch {
      parsed = {};
    }
    const want = htmlAttributes(readAppearance(parsed));
    assert.deepEqual({ density: dataset.density, textScale: dataset.textScale, reduceMotion: dataset.reduceMotion }, want, `stored ${raw}`);
  }
});

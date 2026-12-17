// U1-K1: every text and UI token pair meets WCAG 2.2 AA in both themes, computed from theme.css.
// Text: 4.5:1. UI components (control borders, the focus ring): 3:1. Hairlines are decorative
// separators, not component boundaries, and are not held to 3:1.
import { test } from "node:test";
import assert from "node:assert/strict";
import { contrast, hexToRgb } from "./colorMath.ts";
import { themeTokens, type Theme } from "./themeTokens.ts";

const tokens = themeTokens();
const THEMES: Theme[] = ["light", "dark"];
const SURFACES = ["--surface-canvas", "--surface-base", "--surface-panel", "--surface-fill", "--surface-hover"];
const TEXT = ["--text-1", "--text-2", "--text-3"];
// Your decision (2026-11-07): the hues are marks, held to 3:1 by the color test (U1-K4). Words keep
// the text colors. Until U1.4, today's colored words use their hue's text version, held here to
// 4.5:1 on every surface.
const HUE_TEXT = ["--status-working-text", "--status-waiting-text", "--status-blocked-text", "--status-failed-text", "--outcome-supported-text", "--outcome-refuted-text", "--outcome-inconclusive-text", "--outcome-exploratory-text", "--human-action-text"];

function check(pairs: [string, string, number][]) {
  const failures: string[] = [];
  for (const t of THEMES)
    for (const [fg, bg, min] of pairs) {
      const c = contrast(hexToRgb(tokens[t][fg]), hexToRgb(tokens[t][bg]));
      if (c < min) failures.push(`${t} ${fg} on ${bg}: ${c.toFixed(2)} < ${min}`);
    }
  return failures;
}

test("U1-K1: the text tiers reach 4.5:1 on every surface", () => {
  assert.deepEqual(check(TEXT.flatMap((fg) => SURFACES.map((bg) => [fg, bg, 4.5] as [string, string, number]))), []);
});

test("U1-K1: each hue's text version reaches 4.5:1 on every surface", () => {
  assert.deepEqual(check(HUE_TEXT.flatMap((fg) => SURFACES.map((bg) => [fg, bg, 4.5] as [string, string, number]))), []);
});

test("U1-K1: today's colored words resolve to text versions, or to ink", () => {
  for (const t of THEMES) {
    for (const [name, want] of [["--accent-red", "--status-failed-text"], ["--accent-amber", "--status-blocked-text"], ["--accent-blue", "--status-working-text"], ["--accent-teal", "--outcome-supported-text"], ["--accent-purple", "--outcome-refuted-text"], ["--accent-green", "--text-1"]])
      assert.equal(tokens[t][name], tokens[t][want], `${t} ${name}`);
  }
});

test("U1-K1: text set on a color reaches 4.5:1 (primary buttons, tooltips)", () => {
  assert.deepEqual(check([["--primary-fg", "--primary", 4.5], ["--tooltip-fg", "--tooltip-bg", 4.5], ["--human-action-fg", "--human-action", 4.5]]), []);
});

test("U1-K1: control borders and the focus ring reach 3:1 against what they sit on", () => {
  assert.deepEqual(check(["--control-border", "--focus-ring"].flatMap((fg) => ["--surface-base", "--surface-panel", "--surface-fill"].map((bg) => [fg, bg, 3] as [string, string, number]))), []);
});

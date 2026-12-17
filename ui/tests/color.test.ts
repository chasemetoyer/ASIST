// U1-K4 (docs/U1-1-COLOR-TEST.md): every pair of semantic colors that can share a view passes the
// color-difference thresholds, in both themes, in normal vision and under simulated protanopia,
// deuteranopia and tritanopia; each reaches 3:1 against its background. Computed from theme.css.
import { test } from "node:test";
import assert from "node:assert/strict";
import { contrast, difference, hexToRgb, VISIONS } from "./colorMath.ts";
import { themeTokens, type Theme } from "./themeTokens.ts";

const tokens = themeTokens();
const THEMES: Theme[] = ["light", "dark"];

// The semantic set: ink stands once for done, queued and pre-registered (§2 of the test).
const MEMBERS: Record<string, string> = {
  working: "--status-working",
  waiting: "--status-waiting",
  blocked: "--status-blocked",
  failed: "--status-failed",
  ink: "--status-done",
  muted: "--status-cancelled",
  supported: "--outcome-supported",
  refuted: "--outcome-refuted",
  inconclusive: "--outcome-inconclusive",
  exploratory: "--outcome-exploratory",
  accent: "--human-action",
};
// Your decision (2026-11-07): these two pairs need 12 in normal vision instead of 20.
const NORMAL_BAR: Record<string, number> = { "ink:inconclusive": 12, "muted:inconclusive": 12 };
const bar = (a: string, b: string, vision: string) => (vision !== "normal" ? 10 : NORMAL_BAR[`${a}:${b}`] ?? NORMAL_BAR[`${b}:${a}`] ?? 20);

const hex = (theme: Theme, name: string) => {
  const v = tokens[theme][name];
  assert.ok(v && /^#[0-9a-f]{6}$/i.test(v), `${theme} ${name} is a hex value (${v})`);
  return hexToRgb(v);
};

test("done, queued and pre-registered share ink, as the design system assigns", () => {
  for (const t of THEMES) {
    assert.equal(tokens[t]["--status-queued"], tokens[t]["--status-done"]);
    assert.equal(tokens[t]["--outcome-pre-registered"], tokens[t]["--status-done"]);
    assert.equal(tokens[t]["--status-done"], tokens[t]["--text-1"], "done is ink, the text color");
    assert.equal(tokens[t]["--status-cancelled"], tokens[t]["--text-3"], "cancelled is muted");
  }
});

test("U1-K4: every pair of the semantic set differs enough, in both themes and all four visions", () => {
  const failures: string[] = [];
  for (const t of THEMES) {
    const names = Object.keys(MEMBERS);
    for (let i = 0; i < names.length; i++)
      for (let j = i + 1; j < names.length; j++)
        for (const v of VISIONS) {
          const d = difference(hex(t, MEMBERS[names[i]]), hex(t, MEMBERS[names[j]]), v);
          if (d < bar(names[i], names[j], v)) failures.push(`${t} ${names[i]}–${names[j]} ${v}: ${d.toFixed(2)} < ${bar(names[i], names[j], v)}`);
        }
  }
  assert.deepEqual(failures, []);
});

test("U1-K4: each member of the semantic set reaches 3:1 on the base and the panel", () => {
  const failures: string[] = [];
  for (const t of THEMES)
    for (const [name, token] of Object.entries(MEMBERS))
      for (const bg of ["--surface-base", "--surface-panel"]) {
        const c = contrast(hex(t, token), hex(t, bg));
        if (c < 3) failures.push(`${t} ${name} on ${bg}: ${c.toFixed(2)}`);
      }
  assert.deepEqual(failures, []);
});

test("U1-K4: the data palette's colors differ enough among themselves, and reach 3:1 on the canvas", () => {
  const failures: string[] = [];
  for (const t of THEMES) {
    const data = Object.keys(tokens[t]).filter((k) => /^--data-\d+$/.test(k)).sort();
    assert.ok(data.length >= 3, `${t}: at least three data colors (${data.length})`);
    for (const k of data) if (contrast(hex(t, k), hex(t, "--surface-canvas")) < 3) failures.push(`${t} ${k} on the canvas`);
    for (let i = 0; i < data.length; i++)
      for (let j = i + 1; j < data.length; j++)
        for (const v of VISIONS) {
          const d = difference(hex(t, data[i]), hex(t, data[j]), v);
          if (d < (v === "normal" ? 20 : 10)) failures.push(`${t} ${data[i]}–${data[j]} ${v}: ${d.toFixed(2)}`);
        }
  }
  assert.deepEqual(failures, []);
});

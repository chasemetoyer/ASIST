// U1-K2: no literal colors outside theme.css. The one exception is index.html's pre-paint
// background, which must be literal (it paints before any CSS loads): it is held equal to each
// theme's base, so the two can't drift.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readdirSync, readFileSync, statSync } from "node:fs";
import { join } from "node:path";
import { themeTokens } from "./themeTokens.ts";

const ROOT = new URL("..", import.meta.url).pathname;
const COLOR = /#(?:[0-9a-fA-F]{8}|[0-9a-fA-F]{6}|[0-9a-fA-F]{3,4})(?![\w-])|\b(?:rgba?|hsla?|oklch|oklab|lab|lch|color-mix|hwb)\(/g;

function files(dir: string): string[] {
  return readdirSync(dir).flatMap((n) => {
    const p = join(dir, n);
    return statSync(p).isDirectory() ? files(p) : /\.(tsx?|css)$/.test(n) ? [p] : [];
  });
}

test("U1-K2: no literal color in the UI's source outside theme.css", () => {
  // A hex color (#rgb, #rgba, #rrggbb, #rrggbbaa) or a CSS color function, anywhere.
  const hits: string[] = [];
  for (const f of files(join(ROOT, "src"))) {
    if (f.endsWith("/styles/theme.css")) continue;
    readFileSync(f, "utf8").split("\n").forEach((line, i) => {
      if ([...line.matchAll(COLOR)].length) hits.push(`${f.slice(ROOT.length)}:${i + 1}: ${line.trim().slice(0, 120)}`);
    });
  }
  assert.deepEqual(hits, []);
});

// Tailwind's default palette (any shade, and white or black) bypasses theme.css; so do named colors.
// theme.css defines red, green, blue, amber, teal and purple without a shade, as aliases.
const PALETTE = /\b(?:text|bg|border|fill|stroke|ring|outline|divide|from|to|via|caret|accent|decoration|placeholder|shadow|ring-offset)-(white|black|slate|gray|zinc|neutral|stone|red|orange|amber|yellow|lime|green|emerald|teal|cyan|sky|blue|indigo|violet|purple|fuchsia|pink|rose)(-\d{2,3})?(?:\/\d+)?\b/g;
const OURS = new Set(["red", "green", "blue", "amber", "teal", "purple"]);
const NAMED = /\b(?:fill|stroke|color|background|stopColor|borderColor|backgroundColor)\s*[=:]\s*\{?\s*["'`](?!currentColor|transparent|none|inherit)[a-zA-Z]+["'`]/g;

test("U1-K2: no Tailwind default-palette class and no named color in the UI's source", () => {
  const hits: string[] = [];
  for (const f of files(join(ROOT, "src"))) {
    readFileSync(f, "utf8").split("\n").forEach((line, i) => {
      for (const m of line.matchAll(PALETTE)) if (!(OURS.has(m[1]) && !m[2])) hits.push(`${f.slice(ROOT.length)}:${i + 1}: ${m[0]}`);
      for (const m of line.matchAll(NAMED)) hits.push(`${f.slice(ROOT.length)}:${i + 1}: ${m[0]}`);
    });
  }
  assert.deepEqual(hits, []);
});

test("U1-K2: index.html's pre-paint backgrounds are each theme's base", () => {
  const html = readFileSync(join(ROOT, "index.html"), "utf8");
  const light = html.match(/html\s*\{\s*background:\s*(#[0-9a-fA-F]{6})/);
  const dark = html.match(/html\[data-theme="dark"\]\s*\{\s*background:\s*(#[0-9a-fA-F]{6})/);
  const t = themeTokens();
  assert.equal(light?.[1].toLowerCase(), t.light["--surface-base"].toLowerCase());
  assert.equal(dark?.[1].toLowerCase(), t.dark["--surface-base"].toLowerCase());
  const others = [...html.matchAll(/#[0-9a-fA-F]{6}\b/g)].map((m) => m[0].toLowerCase()).filter((c) => c !== light?.[1].toLowerCase() && c !== dark?.[1].toLowerCase());
  assert.deepEqual(others, [], "no other literal color in index.html");
});

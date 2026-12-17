// U1.8, U1's gate (docs/U1-8-GATE.md, 1b item 2): U1-D1 for the favicon, read from its file: a mark, with no text
// drawn into it and nothing that moves.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

test("the favicon draws no text, number or axis, and nothing in it moves", () => {
  const svg = readFileSync(new URL("../public/favicon.svg", import.meta.url), "utf8");
  assert.match(svg, /^<svg[\s>]/);
  assert.doesNotMatch(svg, /<(text|tspan|foreignObject)\b/);
  assert.doesNotMatch(svg, /<(animate|animateTransform|animateMotion|set)\b|@keyframes|animation:/);
  assert.doesNotMatch(svg, /axis|tick|legend/i);
  // Between its tags: nothing to read at all.
  assert.equal(svg.replace(/<[^>]*>/g, "").trim(), "");
});

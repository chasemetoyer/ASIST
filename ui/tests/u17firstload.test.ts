// U1.7, batch 1's checks (docs/U1-7-PERFORMANCE.md §3.1): the build's first-load check, run on made-up builds.
// What it counts (the script, its preloads and the stylesheet; never a chunk loaded later, or a font), the
// 600 kB budget to the byte, and a first-load script holding code that loads on use.
import { test } from "node:test";
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

const script = join(import.meta.dirname, "..", "scripts", "first-load.mjs");
/** A made-up build: index.html with `head`, and each file of that many bytes, or that text. */
function check(head: string, files: Record<string, number | string>) {
  const dir = mkdtempSync(join(tmpdir(), "first-load-"));
  try {
    mkdirSync(join(dir, "assets"));
    writeFileSync(join(dir, "index.html"), `<!doctype html><html><head>${head}</head><body><div id="root"></div></body></html>`);
    for (const [name, body] of Object.entries(files)) writeFileSync(join(dir, name), typeof body === "number" ? "x".repeat(body) : body);
    const r = spawnSync(process.execPath, [script, dir], { encoding: "utf8" });
    return { ok: r.status === 0, out: `${r.stdout}${r.stderr}` };
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
}
// As Vite writes them.
const entry = '<script type="module" crossorigin src="/assets/index.js"></script>';
const preload = '<link rel="modulepreload" crossorigin href="/assets/vendor.js">';
const css = '<link rel="stylesheet" crossorigin href="/assets/index.css">';

test("counts the script, each script it preloads, and the stylesheet, against 600 kB to the byte", () => {
  const all = entry + preload + css;
  assert.equal(check(all, { "assets/index.js": 300_000, "assets/vendor.js": 200_000, "assets/index.css": 100_000 }).ok, true);
  assert.equal(check(all, { "assets/index.js": 300_000, "assets/vendor.js": 200_000, "assets/index.css": 100_001 }).ok, false, "the stylesheet counts");
  assert.equal(check(all, { "assets/index.js": 300_000, "assets/vendor.js": 300_001, "assets/index.css": 0 }).ok, false, "a preload counts");
  assert.equal(check(entry, { "assets/index.js": 600_001 }).ok, false);
  assert.match(check(all, { "assets/index.js": 300_000, "assets/vendor.js": 200_000, "assets/index.css": 50_000 }).out, /550\.0 kB in all/);
});

test("never counts what loads later: a chunk fetched on use, or a font", () => {
  const r = check(entry, { "assets/index.js": 500_000, "assets/later.js": 2_000_000, "assets/inter.woff2": 900_000 });
  assert.equal(r.ok, true);
  assert.match(r.out, /500\.0 kB in all/);
});

test("fails when a first-load script holds code that loads on use; a chunk loaded later, or the stylesheet, may hold it", () => {
  for (const mark of ["xterm-helper-textarea", "react-flow__pane", "codeFencedFenceSequence", "Usage ledger", "Filter the tasks", "Recurring difficulties"]) {
    const inEntry = check(entry + preload, { "assets/index.js": `var a="${mark}";`, "assets/vendor.js": "var b=1;" });
    assert.equal(inEntry.ok, false, mark);
    assert.match(inEntry.out, /loads on use/, mark);
    assert.equal(check(entry + preload, { "assets/index.js": "var a=1;", "assets/vendor.js": `var b="${mark}";` }).ok, false, `${mark}, in a preload`);
  }
  assert.equal(check(entry + css, { "assets/index.js": "var a=1;", "assets/later.js": 'var a="xterm-helper-textarea";', "assets/index.css": ".react-flow__pane{}.xterm-helper-textarea{}" }).ok, true);
});

test("fails when index.html names no script", () => {
  assert.equal(check(css, { "assets/index.css": 10 }).ok, false);
});

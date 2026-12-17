// U1.7 (docs/U1-7-PERFORMANCE.md §3.1): the first load, checked by the build. What dist/index.html loads
// before the app can draw: its script, every script it preloads, and its stylesheet, as built (minified,
// not gzipped). Fonts aren't counted: each loads when text first uses it. Over the budget, the build fails.
// And what loads on use stays out of it: each part named below is found by a string its code carries, and
// the build fails if a first-load script holds one. Usage: node scripts/first-load.mjs [dist folder]
import { readFileSync, statSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const BUDGET = 600_000; // bytes: 600 KB, as Vite counts kB
const ON_USE = {
  "the terminal (xterm)": "xterm-helper-textarea",
  "the lineage graphs (React Flow)": "react-flow__pane",
  "the markdown renderer": "codeFencedFenceSequence",
  "Activity": "Filter the activity",
  "Tasks": "Filter the tasks",
  "Research Memory": "Search Research Memory",
  "Experiments": "only a confirmatory sweep tests a registered hypothesis",
  "the Agent Control Center": "Recurring process failures",
  "Harness Evolution": "Its outcome isn't recorded",
  "Providers & Spending": "Usage ledger",
  "Settings": "Recurring difficulties",
  "Compute": "Running instances",
  "Environment": "Ask the Keychain again",
  "Instances": "Loading the runs",
  "Skills": "Skills in the catalog",
};

const dist = process.argv[2] ?? join(dirname(fileURLToPath(import.meta.url)), "..", "dist");
const html = readFileSync(join(dist, "index.html"), "utf8");
const loaded = [
  ...html.matchAll(/<script\b[^>]*\bsrc="([^"]+)"/g),
  ...html.matchAll(/<link\b[^>]*\brel="(?:modulepreload|stylesheet)"[^>]*\bhref="([^"]+)"/g),
  ...html.matchAll(/<link\b[^>]*\bhref="([^"]+)"[^>]*\brel="(?:modulepreload|stylesheet)"/g),
].map((m) => m[1]);
const files = [...new Set(loaded)].filter((f) => !/^https?:/.test(f));
if (!files.some((f) => f.endsWith(".js"))) {
  console.error("first load: no script found in index.html");
  process.exit(1);
}
let total = 0;
const held = [];
for (const f of files) {
  const path = join(dist, f.replace(/^\//, ""));
  const bytes = statSync(path).size;
  total += bytes;
  console.log(`first load: ${(bytes / 1000).toFixed(1).padStart(8)} kB  ${f}`);
  if (f.endsWith(".js")) {
    const code = readFileSync(path, "utf8");
    for (const [part, mark] of Object.entries(ON_USE)) if (code.includes(mark)) held.push(`${part} (in ${f})`);
  }
}
console.log(`first load: ${(total / 1000).toFixed(1).padStart(8)} kB in all (budget ${BUDGET / 1000} kB)`);
let failed = false;
if (total > BUDGET) {
  console.error(`first load: over the budget by ${((total - BUDGET) / 1000).toFixed(1)} kB`);
  failed = true;
}
for (const h of held) {
  console.error(`first load: holds the code of ${h}, which loads on use`);
  failed = true;
}
if (failed) process.exit(1);

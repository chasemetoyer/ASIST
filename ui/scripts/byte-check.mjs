// U1.8, U1's gate (docs/U1-8-GATE.md, 1b item 4): a reference run's default look against U1.5's 50 reproducible
// images (docs/u1-gate/u15-stable-images.txt), byte for byte, with six named exceptions:
// - settings, in both themes: U1.6 moved its sections, by design;
// - tasks-empty-mock and activity-empty-mock, in both themes: WebKit draws today's date in their empty date
//   fields, so they're compared by their text instead. Each of U1.5's lines must still be there, with ids,
//   times and numbers set aside.
// Usage: node scripts/byte-check.mjs <run's image dir> <run's text dir> <U1.5's text dir>
import { createHash } from "node:crypto";
import { existsSync, readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const [images, texts, before] = process.argv.slice(2);
if (!images || !texts || !before) {
  console.error("usage: node scripts/byte-check.mjs <run's image dir> <run's text dir> <U1.5's text dir>");
  process.exit(2);
}
const list = join(dirname(fileURLToPath(import.meta.url)), "..", "..", "docs", "u1-gate", "u15-stable-images.txt");
const stable = readFileSync(list, "utf8").split("\n").filter((l) => l && !l.startsWith("#")).map((l) => {
  const [sha, file] = l.split("  ");
  return { sha, file };
});
const BY_DESIGN = new Set(["light/settings.png", "dark/settings.png"]);
const BY_TEXT = new Set(["light/tasks-empty-mock.png", "dark/tasks-empty-mock.png", "light/activity-empty-mock.png", "dark/activity-empty-mock.png"]);

/** A line as the nothing-lost check reads it: ids, hashes, amounts, times and numbers set aside. */
const norm = (line) => line
  .replace(/\b[a-z]{2,5}_[0-9a-f]{6,32}\b/g, "<id>")
  .replace(/\b[0-9a-f]{12,64}\b/g, "<hex>")
  .replace(/\$\d[\d,]*(\.\d+)?/g, "$<n>")
  .replace(/\b\d+(\.\d+)?\s?(s|m|min|h|d|days?|hours?|minutes?) ago\b|\bjust now\b/g, "<ago>")
  .replace(/\b\d{1,2}\/\d{1,2}\/\d{4},? \d{1,2}:\d{2}(:\d{2})? ?(AM|PM)?/g, "<date>")
  .replace(/\b\d+\b/g, "<n>")
  .replace(/\s+/g, " ")
  .trim();
const linesOf = (path) => readFileSync(path, "utf8").split("\n").filter((l) => l.trim()).map(norm);

let same = 0;
const failed = [];
const byDesign = [];
const byText = [];
for (const { sha, file } of stable) {
  if (BY_DESIGN.has(file)) {
    byDesign.push(file);
    continue;
  }
  if (BY_TEXT.has(file)) {
    const [theme, page] = file.replace(/\.png$/, "").split("/");
    const was = join(before, `${theme}-${page}.txt`);
    const now = join(texts, `${theme}-${page}.txt`);
    if (!existsSync(was) || !existsSync(now)) {
      failed.push(`${file}: its text isn't there to compare (${existsSync(was) ? now : was})`);
      continue;
    }
    const have = new Set(linesOf(now));
    const lost = linesOf(was).filter((l) => !have.has(l));
    if (lost.length) failed.push(`${file}: by its text, lost ${lost.length} line(s): ${lost.slice(0, 3).map((l) => JSON.stringify(l)).join(", ")}`);
    else byText.push(file);
    continue;
  }
  const path = join(images, file);
  if (!existsSync(path)) {
    failed.push(`${file}: missing from the run`);
    continue;
  }
  if (createHash("sha256").update(readFileSync(path)).digest("hex") === sha) same++;
  else failed.push(`${file}: differs`);
}
const compared = stable.length - BY_DESIGN.size - BY_TEXT.size;
console.log(`byte check: ${same} of ${compared} identical byte for byte; ${byText.length} of ${BY_TEXT.size} compared by their text, every line kept; ${byDesign.length} changed by design (${byDesign.join(", ")})`);
for (const f of failed) console.error(`byte check: ${f}`);
process.exit(failed.length ? 1 : 0);

// U1-N3 (docs/I1-U1-TEST-MATRIX.md): U1 changes no internal identifier, route or API. The baseline was
// read from a6622f1's files (ui/scripts/identifiers-baseline.py), before U1.3 touched the shell, so it
// can't check itself. The server's own identifiers are covered by its empty diff, checked here too.
import { test } from "node:test";
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { readdirSync, readFileSync, statSync } from "node:fs";
import { join } from "node:path";
import { parsePane, parseRoute } from "../src/routes.ts";

const baseline = JSON.parse(readFileSync(new URL("./identifiers-baseline.json", import.meta.url), "utf8")) as {
  revision: string; api: string[]; routes: { pages: string[] }; paneViews: string[]; storageKeys: string[]; uiStateKeys: string[]; windowMessages: string[]; windowGlobals: string[]; tokenLink: string;
};

/** An API call the page stopped making on purpose, with the approved removal that ended it. None yet. */
const REMOVED_API: Record<string, string> = {};

const root = new URL("../src/", import.meta.url).pathname;
function sources(dir: string): string[] {
  return readdirSync(dir).flatMap((name) => {
    const path = join(dir, name);
    return statSync(path).isDirectory() ? sources(path) : /\.(ts|tsx)$/.test(name) ? [path] : [];
  });
}
const every = sources(root).map((f) => readFileSync(f, "utf8")).join("\n") + readFileSync(new URL("../index.html", import.meta.url), "utf8");
const normalize = (p: string) => p.replace(/\$\{[^}]*\}/g, "{}").split("?")[0].split("#")[0].replace(/\/$/, "") || p;
const apiNow = new Set([...every.matchAll(/["'`](\/api\/[^"'`]*)/g)].map((m) => normalize(m[1])));

test("every API path the page called at a6622f1 is still called, or its approved removal is named", () => {
  const missing = baseline.api.filter((p) => !apiNow.has(p) && !(p in REMOVED_API));
  assert.deepEqual(missing, []);
});

test("every page route and both project routes still parse as they did", () => {
  for (const page of baseline.routes.pages) assert.deepEqual(parseRoute(`/${page}`), { kind: "page", page });
  assert.deepEqual(parseRoute("/projects/p1/chats/c1"), { kind: "chat", projectId: "p1", chatId: "c1" });
  assert.deepEqual(parseRoute("/projects/p1"), { kind: "project", projectId: "p1" });
});

test("every pane view still opens from its ?pane= link", () => {
  for (const view of baseline.paneViews) assert.equal(parsePane(`?pane=${encodeURIComponent(JSON.stringify({ kind: "home", view }))}`), view);
});

test("browser storage keys, UI state keys, window globals and the token link are all still used", () => {
  const absent = [...baseline.storageKeys, ...baseline.uiStateKeys, ...baseline.windowGlobals, baseline.tokenLink].filter((id) => !every.includes(id));
  assert.deepEqual(absent, []);
});

test("the page sends the window exactly its fixed messages, the ones app.rs handles", () => {
  const desktop = readFileSync(new URL("../src/desktop.ts", import.meta.url), "utf8");
  const union = desktop.match(/postToWindow\(message: (.*?)\)/)![1];
  const page = new Set([...union.matchAll(/"([a-z]+:[a-z]+)"/g)].map((m) => m[1]));
  for (const v of union.split("appearance:")[1].matchAll(/"(system|light|dark)"/g)) page.add(`appearance:${v[1]}`);
  const app = readFileSync(new URL("../../src/app.rs", import.meta.url), "utf8");
  const arms = new Set([...app.matchAll(/"([a-z]+:[a-z]+)" =>/g)].map((m) => m[1]));
  assert.deepEqual([...page].sort(), [...baseline.windowMessages].sort());
  assert.deepEqual([...arms].sort(), [...baseline.windowMessages].sort());
});

// After U1: U1 ended at 02dea8f, where you called it complete. Server changes you approved for after U1 follow
// it (the research list's fix first), so this checks U1's own range: from a6622f1 to 02dea8f, nothing changed.
const U1_COMPLETE = "02dea8f";

// The public repository starts from a fresh history without these commits: there the check can't run, and says so.
const inHistory = (rev: string) => {
  try {
    execFileSync("git", ["-C", new URL("../../", import.meta.url).pathname, "cat-file", "-e", `${rev}^{commit}`], { stdio: "ignore" });
    return true;
  } catch {
    return false;
  }
};

test("no backend change in U1: src/ and workers/ were as they were from a6622f1 to U1's completion (02dea8f)", { skip: !(inHistory(baseline.revision) && inHistory(U1_COMPLETE)) && "needs the development history (a6622f1, 02dea8f), which this repository doesn't carry" }, () => {
  const repo = new URL("../../", import.meta.url).pathname;
  const diff = execFileSync("git", ["-C", repo, "diff", baseline.revision, U1_COMPLETE, "--stat", "--", "src/", "workers/"], { encoding: "utf8" });
  assert.equal(diff.trim(), "");
});

// U1.3: the keyboard layer (docs/U1-3-SHELL.md §1). Which action each key press means, by where the
// focus is: the typing rule as read in the doc; and the check that every shortcut the UI advertises,
// in a tip, a hint or an aria-keyshortcuts, is wired to a command something registers (SH-27's
// failure was a shortcut advertised and handled nowhere).
import { test } from "node:test";
import assert from "node:assert/strict";
import { readdirSync, readFileSync, statSync } from "node:fs";
import { join } from "node:path";
import { commandsFor, NEUTRAL, parseCombo, shortcutFor, type KeyContext, type KeyInput } from "../src/shell/shortcuts.ts";

const press = (combo: string, extra: Partial<KeyInput> = {}): KeyInput => ({ ...parseCombo(combo)!, ...extra });
const at = (c: Partial<KeyContext>): KeyContext => ({ ...NEUTRAL, ...c });
const kind = (combo: string, c: Partial<KeyContext> = {}, extra: Partial<KeyInput> = {}) => shortcutFor(press(combo, extra), at(c))?.kind ?? null;
const esc: KeyInput = { key: "Escape", meta: false, ctrl: false, shift: false, alt: false };

test("each shortcut's action, with ⌘ or Ctrl", () => {
  assert.equal(kind("⌘ K"), "palette");
  assert.equal(kind("⌘ N"), "new-chat");
  assert.equal(kind("⌘ W"), "close-tab");
  assert.equal(kind("⌘ B"), "toggle-rail");
  assert.equal(kind("Ctrl+B"), "toggle-rail");
  assert.deepEqual(shortcutFor(press("⌘ 3"), NEUTRAL), { kind: "focus-group", group: 3 });
  assert.deepEqual(shortcutFor({ key: "#", code: "Digit3", meta: true, ctrl: false, shift: false, alt: false }, NEUTRAL), { kind: "focus-group", group: 3 });
  assert.equal(kind("⌘ 6"), null);
  assert.deepEqual(shortcutFor(press("⇧ ⌘ E"), NEUTRAL), { kind: "toggle-pane", view: "experiments" });
  assert.equal(kind("⇧ ⌘ T"), "toggle-terminal");
  assert.equal(shortcutFor(esc, NEUTRAL)?.kind, "escape");
  // Not shortcuts: a plain letter, an Option combination.
  assert.equal(kind("B"), null);
  assert.equal(kind("⌥ ⌘ B"), null);
});

test("typing: in a text field only ⌘K and Esc; Esc in the inspector's own field keeps its draft", () => {
  const typing = { typing: true };
  assert.equal(kind("⌘ K", typing), "palette");
  assert.equal(shortcutFor(esc, at(typing))?.kind, "escape");
  for (const c of ["⌘ N", "⌘ W", "⌘ B", "Ctrl+B", "⌘ 1", "⇧ ⌘ E", "⇧ ⌘ T"]) assert.equal(kind(c, typing), null, c);
  assert.equal(shortcutFor(esc, at({ typing: true, inInspector: true })), null);
  assert.equal(shortcutFor(esc, at({ inInspector: true }))?.kind, "escape");
});

test("the terminal: only ⌘K; Esc, ⌘B and ⇧⌘E are the shell's (inventory CH-11)", () => {
  const term = { inTerminal: true };
  assert.equal(kind("⌘ K", term), "palette");
  assert.equal(shortcutFor(esc, at(term)), null);
  for (const c of ["⌘ B", "⇧ ⌘ E", "⇧ ⌘ T", "⌘ N", "⌘ W", "⌘ 2"]) assert.equal(kind(c, term), null, c);
});

test("a dialog takes its own keys, and an event already handled is left alone", () => {
  for (const c of ["⌘ K", "⌘ B", "⌘ N"]) {
    assert.equal(kind(c, { inDialog: true }), null, c);
    assert.equal(kind(c, { handled: true }), null, c);
  }
  assert.equal(shortcutFor(esc, at({ inDialog: true })), null);
});

test("⌘N never fires on a held key's repeat", () => {
  assert.equal(kind("⌘ N", {}, { repeat: true }), null);
});

test("which command each action runs: ⌘W the dock's tab when the focus is there; Esc the rail laid over the page first", () => {
  assert.deepEqual(commandsFor({ kind: "close-tab" }, { inDock: true }), ["close-tab:dock", "close-tab:panel"]);
  assert.deepEqual(commandsFor({ kind: "close-tab" }, { inDock: false }), ["close-tab:panel"]);
  assert.deepEqual(commandsFor({ kind: "escape" }, { inDock: false }), ["close-overlay-rail", "close-inspector"]);
});

// Every advertised shortcut is wired.
const src = new URL("../src/", import.meta.url).pathname;
function files(dir: string): string[] {
  return readdirSync(dir).flatMap((n) => (statSync(join(dir, n)).isDirectory() ? files(join(dir, n)) : /\.(ts|tsx)$/.test(n) ? [join(dir, n)] : []));
}
const stripComments = (s: string) => s.replace(/\/\*[\s\S]*?\*\//g, "").replace(/(^|[^:"'`])\/\/.*$/gm, "$1");
const sources = files(src).filter((f) => !f.endsWith("shell/shortcuts.ts")).map((f) => ({ f, text: stripComments(readFileSync(f, "utf8")) }));
const all = sources.map((s) => s.text).join("\n");
/** Shortcuts a component handles itself, and the file that must handle them. */
const LOCAL: Record<string, { file: string; handles: RegExp }> = {
  J: { file: "components/Inspector.tsx", handles: /e\.key === "j"/ },
  Delete: { file: "components/Tabs.tsx", handles: /"Delete"/ },
};

test("every shortcut the UI advertises is wired to a command something registers", () => {
  const advertised = new Set<string>();
  for (const m of all.matchAll(/(⇧ ?)?⌘ ?([A-Z0-9])(?![A-Za-z])/g)) advertised.add(`${m[1] ? "⇧ " : ""}⌘ ${m[2]}`);
  for (const m of all.matchAll(/"((?:Meta|Control|Shift|Alt)\+[A-Za-z0-9+]+)"/g)) advertised.add(m[1]);
  for (const m of all.matchAll(/aria-keyshortcuts=(?:"([^"]+)"|\{[^}]*?\?\s*"([^"]+)")/g)) advertised.add(m[1] ?? m[2]);
  assert.ok(advertised.size >= 8, [...advertised].join(", "));
  const registered = new Set([...all.matchAll(/useCommand\("([^"]+)"/g)].map((m) => m[1]));
  const unwired: string[] = [];
  for (const combo of advertised) {
    if (LOCAL[combo]) {
      const text = readFileSync(join(src, LOCAL[combo].file), "utf8");
      if (!LOCAL[combo].handles.test(text)) unwired.push(`${combo} (not handled in ${LOCAL[combo].file})`);
      continue;
    }
    const action = shortcutFor(parseCombo(combo)!, NEUTRAL);
    if (!action) { unwired.push(`${combo} (no action)`); continue; }
    const names = commandsFor(action, { inDock: false });
    if (!names.some((n) => registered.has(n))) unwired.push(`${combo} (${names.join(" or ")} never registered)`);
  }
  assert.deepEqual(unwired, []);
});

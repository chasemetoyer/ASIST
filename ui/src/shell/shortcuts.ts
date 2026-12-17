// U1.3: every keyboard shortcut in one place (docs/U1-3-SHELL.md §1). Pure: which action a key press
// means, given where the focus is. The shell's listener runs the action's registered command.
//
// The typing rule (inventory SH-20, CH-11, as read in the doc): in a text field only ⌘K and Esc work;
// in the terminal only ⌘K (Esc is the shell's: vim, less and readline need it); inside a dialog none
// (it handles its own keys). Only ⌘N writes, and never on a repeat.

export type PaneToggle = "files" | "artifacts" | "experiments" | "research";
export type ShortcutAction =
  | { kind: "palette" }
  | { kind: "new-chat" }
  | { kind: "close-tab" }
  | { kind: "toggle-rail" }
  | { kind: "focus-group"; group: 1 | 2 | 3 | 4 | 5 }
  | { kind: "toggle-pane"; view: PaneToggle }
  | { kind: "toggle-terminal" }
  | { kind: "escape" };

export type KeyInput = { key: string; code?: string; meta: boolean; ctrl: boolean; shift: boolean; alt: boolean; repeat?: boolean };

/** Where the key was pressed. */
export type KeyContext = {
  typing: boolean;
  inTerminal: boolean;
  inDialog: boolean;
  /** Inside the inspector: a text field there may hold a draft that Esc would drop. */
  inInspector: boolean;
  /** The event was already handled (`defaultPrevented`). */
  handled: boolean;
};

export const NEUTRAL: KeyContext = { typing: false, inTerminal: false, inDialog: false, inInspector: false, handled: false };

const PANES: Record<string, PaneToggle> = { f: "files", a: "artifacts", e: "experiments", d: "research" };

export function shortcutFor(k: KeyInput, c: KeyContext): ShortcutAction | null {
  if (c.handled || c.inDialog) return null;
  const mod = k.meta || k.ctrl;
  const key = k.key.toLowerCase();
  if (mod && !k.shift && !k.alt && key === "k") return { kind: "palette" };
  if (c.inTerminal) return null;
  if (k.key === "Escape" && !mod && !k.shift && !k.alt) return c.typing && c.inInspector ? null : { kind: "escape" };
  if (c.typing || !mod || k.alt) return null;
  if (!k.shift) {
    if (key === "n") return k.repeat ? null : { kind: "new-chat" };
    if (key === "w") return { kind: "close-tab" };
    if (key === "b") return { kind: "toggle-rail" };
    const digit = /^Digit([1-5])$/.exec(k.code ?? "")?.[1] ?? (/^[1-5]$/.test(k.key) ? k.key : null);
    if (digit) return { kind: "focus-group", group: Number(digit) as 1 | 2 | 3 | 4 | 5 };
    return null;
  }
  if (PANES[key]) return { kind: "toggle-pane", view: PANES[key] };
  if (key === "t") return { kind: "toggle-terminal" };
  return null;
}

/** The commands an action runs, in order: the first one registered is run. */
export function commandsFor(a: ShortcutAction, where: { inDock: boolean }): string[] {
  switch (a.kind) {
    case "palette": return ["open-palette"];
    case "new-chat": return ["new-chat"];
    case "close-tab": return where.inDock ? ["close-tab:dock", "close-tab:panel"] : ["close-tab:panel"];
    case "toggle-rail": return ["toggle-rail"];
    case "focus-group": return [`focus-group:${a.group}`];
    case "toggle-pane": return [`toggle-pane:${a.view}`];
    case "toggle-terminal": return ["toggle-terminal"];
    case "escape": return ["close-overlay-rail", "close-inspector"];
  }
}

/** A shortcut as the UI writes it ("⇧ ⌘ F", "⌘ B", "Meta+N"), as a key press: for the check that
 * every advertised shortcut is wired. */
export function parseCombo(text: string): KeyInput | null {
  const t = text.trim();
  const plus = t.includes("+") ? t.split("+") : t.split(/\s+/);
  const parts = plus.map((p) => p.trim()).filter(Boolean);
  if (parts.length === 0) return null;
  const key = parts[parts.length - 1];
  const mods = parts.slice(0, -1).map((m) => m.toLowerCase());
  const has = (...names: string[]) => mods.some((m) => names.includes(m));
  return { key: key.length === 1 ? key.toLowerCase() : key, meta: has("⌘", "meta", "cmd"), ctrl: has("ctrl", "control", "⌃"), shift: has("⇧", "shift"), alt: has("⌥", "alt", "option") };
}

// U1.3: the shell's one key listener (docs/U1-3-SHELL.md §1). It reads where the focus is, asks the
// registry what the key means, and runs the action's registered command. A key it has no command for
// is left alone, so the browser keeps its own shortcuts.
import { useEffect } from "react";
import { commandsFor, shortcutFor, type KeyContext } from "./shortcuts";
import { runCommand } from "./commands";

const NOT_TEXT = new Set(["checkbox", "radio", "button", "submit", "reset", "range", "color", "file", "image"]);

export function isTextField(el: Element | null): boolean {
  if (!el) return false;
  if (el instanceof HTMLTextAreaElement || el instanceof HTMLSelectElement) return true;
  if (el instanceof HTMLInputElement) return !NOT_TEXT.has(el.type);
  return el instanceof HTMLElement && el.isContentEditable;
}

export function contextOf(e: KeyboardEvent): KeyContext & { inDock: boolean } {
  const t = e.target instanceof Element ? e.target : null;
  // xterm's own text area is the terminal, not a text field.
  const inTerminal = !!t?.closest(".xterm, [data-terminal]");
  return {
    typing: !inTerminal && isTextField(t),
    inTerminal,
    inDialog: !!t?.closest('[role="dialog"], [aria-modal="true"]'),
    inInspector: !!t?.closest("[data-inspector]"),
    inDock: !!t?.closest("[data-dock]"),
    handled: e.defaultPrevented,
  };
}

export function useShortcuts() {
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const c = contextOf(e);
      const action = shortcutFor({ key: e.key, code: e.code, meta: e.metaKey, ctrl: e.ctrlKey, shift: e.shiftKey, alt: e.altKey, repeat: e.repeat }, c);
      if (action && runCommand(...commandsFor(action, { inDock: c.inDock }))) e.preventDefault();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);
}

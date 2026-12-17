// U1.3: the shell's commands. A part of the page that can act on a shortcut registers its command
// while it can (the side panel's close-tab while a tab is open, a view's close-inspector while an
// inspector is open); the shell's key listener runs the newest registration. Nothing is registered
// for a shortcut that has nothing to act on, so the key falls through to the browser untouched.
import { useEffect, useRef } from "react";

const registry = new Map<string, (() => void)[]>();

export function useCommand(name: string, run: () => void, enabled = true) {
  const latest = useRef(run);
  latest.current = run;
  useEffect(() => {
    if (!enabled) return;
    const entry = () => latest.current();
    registry.set(name, [...(registry.get(name) ?? []), entry]);
    return () => {
      const left = (registry.get(name) ?? []).filter((e) => e !== entry);
      if (left.length) registry.set(name, left);
      else registry.delete(name);
    };
  }, [name, enabled]);
}

/** Runs the first of `names` that is registered; says whether one ran. */
export function runCommand(...names: string[]): boolean {
  for (const name of names) {
    const list = registry.get(name);
    if (list?.length) {
      list[list.length - 1]();
      return true;
    }
  }
  return false;
}

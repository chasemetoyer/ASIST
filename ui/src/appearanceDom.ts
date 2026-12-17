// U1.6 (docs/U1-6-CUSTOMIZATION.md §3): the appearance preferences on the page. index.html applies the
// browser copy before the first paint; main.tsx syncs from your settings when a read of them succeeds
// (never on an invalidation, which still holds the old value: U1.1's lesson); Settings applies a change
// at once and saves it. The pure rules are in appearance.ts.
import { useSyncExternalStore } from "react";
import { APPEARANCE_KEY, DEFAULT_APPEARANCE, htmlAttributes, readAppearance, rowHeight, type Appearance, type RowKind } from "./appearance";

function readCopy(): Appearance {
  try {
    const raw = localStorage.getItem(APPEARANCE_KEY);
    return raw ? readAppearance(JSON.parse(raw)) : DEFAULT_APPEARANCE;
  } catch {
    return DEFAULT_APPEARANCE;
  }
}

let current: Appearance = readCopy();
const listeners = new Set<() => void>();
const notify = () => listeners.forEach((f) => f());

// Your Mac's own Reduce motion setting turns motion off as well; when it changes, whatever reads motion
// (the terminal's cursor) hears about it.
const systemReduce = typeof matchMedia === "function" ? matchMedia("(prefers-reduced-motion: reduce)") : null;
systemReduce?.addEventListener("change", notify);

export const currentAppearance = (): Appearance => current;
/** Motion is off when your switch or the system's setting says so. */
export const motionReduced = (): boolean => current.reduceMotion || !!systemReduce?.matches;

/** Applied to the page at once, and copied for the next first paint. */
export function applyAppearance(a: Appearance) {
  current = a;
  try {
    localStorage.setItem(APPEARANCE_KEY, JSON.stringify(a));
  } catch {
    // Storage can be unavailable (private mode); the preferences still apply for this page.
  }
  const attrs = htmlAttributes(a);
  const html = document.documentElement;
  html.dataset.density = attrs.density;
  html.dataset.textScale = attrs.textScale;
  html.dataset.reduceMotion = attrs.reduceMotion;
  notify();
}

// A change you make in Settings is applied at once and saved. Until its save and the read after it
// settle, a read of your settings may still carry the value from before, so it doesn't overwrite the page:
// two quick changes would otherwise flash the first one's old value back.
let saving = 0;
export async function whileSaving<T>(work: Promise<T>): Promise<T> {
  saving++;
  try {
    return await work;
  } finally {
    saving--;
  }
}

/** Your settings, as read: applied when they differ from what the page shows, unless a change of yours
 *  is still being saved. */
export function syncAppearance(server: unknown) {
  if (saving > 0) return;
  const a = readAppearance(server);
  if (a.density !== current.density || a.textScale !== current.textScale || a.reduceMotion !== current.reduceMotion) applyAppearance(a);
}

function subscribe(f: () => void) {
  listeners.add(f);
  return () => void listeners.delete(f);
}
export const useAppearance = (): Appearance => useSyncExternalStore(subscribe, currentAppearance);
export const useMotionReduced = (): boolean => useSyncExternalStore(subscribe, motionReduced);
/** A fixed-height row's height at the current density and text size. */
export function useRowHeight(base: number, kind: RowKind): number {
  return rowHeight(base, kind, useAppearance());
}

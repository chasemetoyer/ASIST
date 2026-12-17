// U1.3: the dock's tabs (docs/U1-3-SHELL.md §7): a project's terminal and an experiment's run log. They
// live outside any page, so they stay open while you navigate. The open tab is saved as `dockTab`
// and the open state as `dockOpen`, each a top-level key of the UI state.
import { useSyncExternalStore } from "react";

export type DockTab = { key: string; kind: "terminal"; projectId: string } | { key: string; kind: "log"; projectId: string; experimentId: string };
type DockState = { tabs: DockTab[]; active: string | null };

let state: DockState = { tabs: [], active: null };
const listeners = new Set<() => void>();
let persist: (s: DockState) => void = () => undefined;

function set(next: DockState) {
  state = next;
  listeners.forEach((l) => l());
  persist(next);
}

/** Where the dock's state is saved; the shell sets it once. */
export function persistDock(fn: (s: DockState) => void) {
  persist = fn;
}

export const terminalKey = (projectId: string) => `terminal:${projectId}`;
export const logKey = (projectId: string, experimentId: string) => `log:${projectId}:${experimentId}`;

function open(tab: DockTab) {
  set({ tabs: state.tabs.some((t) => t.key === tab.key) ? state.tabs : [...state.tabs, tab], active: tab.key });
}

export const openTerminal = (projectId: string) => open({ key: terminalKey(projectId), kind: "terminal", projectId });
export const openLog = (projectId: string, experimentId: string) => open({ key: logKey(projectId, experimentId), kind: "log", projectId, experimentId });
export const activateDockTab = (key: string) => state.tabs.some((t) => t.key === key) && set({ ...state, active: key });

/** Closing a tab ends what it holds (a terminal's session); the tab before it shows, and the dock closes with its last. */
export function closeDockTab(key: string | null) {
  if (!key) return;
  const at = state.tabs.findIndex((t) => t.key === key);
  if (at < 0) return;
  const tabs = state.tabs.filter((t) => t.key !== key);
  const active = state.active === key ? (tabs[Math.max(0, at - 1)]?.key ?? null) : state.active;
  set({ tabs, active });
}

/** ⇧⌘T and the chat's Terminal button: the open chat's project's terminal, shown, or closed if it is showing. */
export function toggleTerminal(projectId: string) {
  const key = terminalKey(projectId);
  if (state.active === key) closeDockTab(key);
  else openTerminal(projectId);
}

/** A saved tab, reopened at start: "terminal:<project>" or "log:<project>:<experiment>". */
export function restoreDockTab(saved: string) {
  const [kind, projectId, experimentId] = saved.split(":");
  if (kind === "terminal" && projectId) openTerminal(projectId);
  else if (kind === "log" && projectId && experimentId) openLog(projectId, experimentId);
}

export function useDock(): DockState {
  return useSyncExternalStore(
    (l) => {
      listeners.add(l);
      return () => listeners.delete(l);
    },
    () => state,
  );
}

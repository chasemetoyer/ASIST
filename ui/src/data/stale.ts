// I1.3b: "stale since". While the stream is down, every view says since when its data may be
// out of date; it clears only once the catch-up after a reconnect has succeeded, since reconnecting
// alone doesn't make the data fresh (docs/I1-PLAN.md § I1.3).
import { useSyncExternalStore } from "react";

let staleSince: number | null = null;
const listeners = new Set<() => void>();

function set(next: number | null) {
  if (next === staleSince) return;
  staleSince = next;
  listeners.forEach((l) => l());
}

/** The stream dropped: stale from now (or from when it first dropped, if still down). */
export function markStale(at = Date.now()) {
  set(staleSince ?? at);
}

/** A catch-up after the reconnect succeeded: fresh again. */
export function markFresh() {
  set(null);
}

export function staleSinceNow(): number | null {
  return staleSince;
}

export function subscribeStale(listener: () => void): () => void {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

/** When the page's data went stale, or null while it is current. */
export function useStaleSince(): number | null {
  return useSyncExternalStore(subscribeStale, staleSinceNow, staleSinceNow);
}

/** The marker's words. */
export function staleLabel(since: number, now = Date.now()): string {
  const s = Math.max(0, Math.round((now - since) / 1000));
  const ago = s < 60 ? `${s} s` : s < 3600 ? `${Math.round(s / 60)} min` : `${Math.round(s / 3600)} h`;
  return `Stale since ${new Date(since).toLocaleTimeString()} (${ago} ago): MROS's updates are not reaching this page. It catches up when they do.`;
}

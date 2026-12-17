// A minimal History-API router. Pane state lives in the URL (`?pane=`), as in the
// reference app, so a link reopens the same panel.
import { useSyncExternalStore } from "react";
import { parsePane, parseRoute } from "./routes";

export { chatPath, withPane, PANE_VIEWS } from "./routes";
export type { PaneView, Route } from "./routes";

const listeners = new Set<() => void>();
const notify = () => listeners.forEach((l) => l());
window.addEventListener("popstate", notify);

export function navigate(to: string, replace = false) {
  if (to === location.pathname + location.search) return;
  if (replace) history.replaceState(null, "", to);
  else history.pushState(null, "", to);
  notify();
}

function subscribe(listener: () => void) {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

export function useLocation() {
  const href = useSyncExternalStore(subscribe, () => location.pathname + location.search);
  const url = new URL(href, location.origin);
  return { route: parseRoute(url.pathname), pane: parsePane(url.search), pathname: url.pathname, href };
}

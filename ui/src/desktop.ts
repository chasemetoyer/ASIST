// The page ↔ window bridge. In a browser these are no-ops.
declare global {
  interface Window {
    __MROS_DESKTOP__?: boolean;
    __MROS_MAC_TITLEBAR__?: boolean;
    ipc?: { postMessage(message: string): void };
  }
}

export const isDesktop = () => window.__MROS_DESKTOP__ === true;
export const hasMacTitlebar = () => window.__MROS_MAC_TITLEBAR__ === true;

export function postToWindow(message: "page:ready" | "titlebar:drag" | "titlebar:zoom" | `appearance:${"system" | "light" | "dark"}`) {
  window.ipc?.postMessage(message);
}

/** Drags the window from empty titlebar areas; double-click zooms, like a native titlebar. */
export function titlebarHandlers() {
  if (!hasMacTitlebar()) return {};
  const onEmpty = (event: React.MouseEvent) => event.target === event.currentTarget;
  return {
    onMouseDown: (event: React.MouseEvent) => {
      if (event.button === 0 && event.detail === 1 && onEmpty(event)) postToWindow("titlebar:drag");
    },
    onDoubleClick: (event: React.MouseEvent) => {
      if (onEmpty(event)) postToWindow("titlebar:zoom");
    },
  };
}

export type ThemePreference = "system" | "light" | "dark";
// U1.1: the server's `theme` setting is the source. Browser storage keeps a copy, read before the
// first paint (index.html), and refreshed whenever the server's setting differs from it.
const THEME_KEY = "mros:theme";
export const isThemePreference = (v: unknown): v is ThemePreference => v === "system" || v === "light" || v === "dark";

export function readTheme(): ThemePreference {
  try {
    const value = localStorage.getItem(THEME_KEY);
    return value === "light" || value === "dark" ? value : "system";
  } catch {
    return "system";
  }
}

export function applyTheme(preference: ThemePreference) {
  try {
    localStorage.setItem(THEME_KEY, preference);
  } catch {
    // Storage can be unavailable (private mode); the theme still applies for this page.
  }
  const dark = preference === "dark" || (preference === "system" && matchMedia("(prefers-color-scheme: dark)").matches);
  document.documentElement.dataset.theme = dark ? "dark" : "light";
  postToWindow(`appearance:${preference}`);
}

/** The server's setting, as read: applied, and copied for the next first paint, when it differs from the copy. */
export function syncTheme(server: unknown) {
  if (isThemePreference(server) && server !== readTheme()) applyTheme(server);
}

matchMedia("(prefers-color-scheme: dark)").addEventListener("change", () => {
  if (readTheme() === "system") applyTheme("system");
});

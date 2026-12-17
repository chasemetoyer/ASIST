// U1.3: `?open=<id>` on a view's address opens that object's inspector (docs/U1-3-SHELL.md §6). U1.4 adds
// `?status=` for Tasks (Needs you's blocked tickets). They are added query parameters, not route
// changes, read once: the address then drops them.
import { useEffect } from "react";
import { navigate, useLocation } from "../router";

/** Each named parameter present on the address is handed to its handler; then the address drops them. */
export function useUrlParams(handlers: Record<string, (value: string) => void>) {
  const { href, pathname } = useLocation();
  useEffect(() => {
    const params = new URL(href, location.origin).searchParams;
    const found = Object.keys(handlers).filter((k) => params.get(k));
    if (!found.length) return;
    for (const k of found) handlers[k](params.get(k)!);
    navigate(pathname, true);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [href]);
}

export function useOpenParam(onOpen: (id: string) => void) {
  useUrlParams({ open: onOpen });
}

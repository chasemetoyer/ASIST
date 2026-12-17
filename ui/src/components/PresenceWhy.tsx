// U1.4 (AC-21; docs/U1-4-VIEWS.md §3): a region's presence explanation, At a glance's (AC-45) word for
// word, shown once in the region when the page wasn't opened from the MROS window; each button it
// gates points to it (aria-describedby), as the research view's do (RP-36).
import { useId, type ReactNode } from "react";
import { presence } from "../api";
import { authorizationReason } from "../views/control";

export function usePresenceWhy(): { describedBy: string | undefined; note: ReactNode } {
  const id = useId();
  const why = authorizationReason(presence);
  return { describedBy: why ? id : undefined, note: why ? <p id={id} data-why-presence className="mt-2 mb-0 text-sm text-text">{why}</p> : null };
}

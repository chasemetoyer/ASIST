// U1.3: what the open inspector shows, for the breadcrumb's last step. An inspector reports its object's
// title once it knows it; it is cleared when the inspector closes.
import { useEffect, useSyncExternalStore } from "react";

let current: string | null = null;
const listeners = new Set<() => void>();
const notify = () => listeners.forEach((l) => l());

export function useInspectedTitle(title: string | null) {
  useEffect(() => {
    current = title;
    notify();
    return () => {
      if (current === title) {
        current = null;
        notify();
      }
    };
  }, [title]);
}

export function useInspected(): string | null {
  return useSyncExternalStore(
    (l) => {
      listeners.add(l);
      return () => listeners.delete(l);
    },
    () => current,
  );
}

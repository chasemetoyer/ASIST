// U1.3: the shell's one notice line: a polite live region that is always present, so what it says is
// announced; it clears itself after 8 s (a timer, no request) or on Dismiss.
import { useEffect } from "react";

export function Notice({ text, onDismiss }: { text: string | null; onDismiss: () => void }) {
  useEffect(() => {
    if (!text) return;
    const t = setTimeout(onDismiss, 8_000);
    return () => clearTimeout(t);
  }, [text, onDismiss]);
  return (
    <div role="status" aria-live="polite" className="pointer-events-none fixed inset-x-0 bottom-4 z-50 flex justify-center">
      {text && (
        <div data-notice className="pointer-events-auto flex items-center gap-3 rounded-lg border border-border bg-panel px-4 py-2 text-sm text-text shadow-lg">
          <span>{text}</span>
          <button type="button" onClick={onDismiss} className="rounded border border-border px-2 py-0.5 text-xs hover:bg-surface">Dismiss</button>
        </div>
      )}
    </div>
  );
}

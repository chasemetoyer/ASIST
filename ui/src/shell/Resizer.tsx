// U1.3: every resize handle (docs/U1-3-SHELL.md §5): a focusable separator with its value and limits,
// moved by the pointer or by the keyboard (the arrows by 16 px, Home and End to the limits). It
// reports each step for the layout to follow, and the final size once, on release, for saving.
import { useRef, type KeyboardEvent, type PointerEvent } from "react";
import { cx } from "../cx";

const STEP = 16;

export function Resizer({ label, edge, value, min, max, onResize, onResizeEnd }: {
  label: string;
  /** The edge of the region it sits on. Moving it away from the region grows the region. */
  edge: "start" | "end" | "top";
  value: number;
  min: number;
  max: number;
  onResize: (size: number) => void;
  onResizeEnd: (size: number) => void;
}) {
  const clamp = (v: number) => Math.round(Math.min(max, Math.max(min, v)));
  // +1 when moving right (or down) grows the region.
  const sign = edge === "end" ? 1 : -1;
  const vertical = edge !== "top";
  const keyed = useRef<number | null>(null);

  const onPointerDown = (e: PointerEvent) => {
    if (e.button !== 0) return;
    e.preventDefault();
    const start = vertical ? e.clientX : e.clientY;
    const from = value;
    let last = from;
    const move = (m: globalThis.PointerEvent) => {
      last = clamp(from + sign * ((vertical ? m.clientX : m.clientY) - start));
      onResize(last);
    };
    const up = () => {
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", up);
      onResizeEnd(last);
    };
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", up);
  };

  const onKeyDown = (e: KeyboardEvent) => {
    const grows: Record<string, number> = vertical ? { ArrowRight: sign, ArrowLeft: -sign } : { ArrowUp: 1, ArrowDown: -1 };
    const next = e.key in grows ? clamp(value + STEP * grows[e.key]) : e.key === "Home" ? min : e.key === "End" ? max : null;
    if (next === null) return;
    e.preventDefault();
    keyed.current = next;
    onResize(next);
  };
  const onKeyUp = () => {
    if (keyed.current === null) return;
    onResizeEnd(keyed.current);
    keyed.current = null;
  };

  return (
    <div
      role="separator"
      tabIndex={0}
      aria-label={label}
      aria-orientation={vertical ? "vertical" : "horizontal"}
      aria-valuenow={value}
      aria-valuemin={min}
      aria-valuemax={max}
      data-resizer={edge}
      onPointerDown={onPointerDown}
      onKeyDown={onKeyDown}
      onKeyUp={onKeyUp}
      className={cx(
        "absolute z-30 hover:bg-border focus-visible:bg-border",
        edge === "end" && "-end-1 top-0 bottom-0 w-1.5 cursor-col-resize",
        edge === "start" && "-start-1 top-0 bottom-0 w-1.5 cursor-col-resize",
        edge === "top" && "inset-x-0 -top-1 h-1.5 cursor-row-resize",
      )}
    />
  );
}

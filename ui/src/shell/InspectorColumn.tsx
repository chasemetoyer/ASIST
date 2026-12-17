// U1.3: the one frame every inspector sits in (docs/U1-3-SHELL.md §5): on the right, resized by its left
// edge (pointer or keyboard), between 320 px and half the window, one width for every view, saved as
// `inspectorWidth` on release. Esc closes the inspector through the view's own command.
// U1.6 (docs/U1-6-CUSTOMIZATION.md §4, batch 2): or at the bottom, your choice in Settings › Appearance:
// under the list, resized by its top edge, its height saved as `inspectorHeight`, never so tall that the
// list keeps fewer than three rows (and never under 200 px); on the right in a window too short for both.
// The dock stays below both.
import { useLayoutEffect, useRef, type ReactNode } from "react";
import { Resizer } from "./Resizer";
import { useUiState } from "./uiState";
import { INSPECTOR_HEIGHT_MIN, inspectorHeight, readInspectorPosition } from "./layoutPrefs";

export const INSPECTOR_MIN = 320;
export const INSPECTOR_DEFAULT = 440;

/** Where an open inspector goes, and how tall a bottom one is. Bottom is your choice, when there's room:
 *  the list keeps three rows (and never under 200 px) and the inspector gets its 200 px. In a window too
 *  short for both, it opens on the right instead, and at the bottom again the next time it opens with room.
 *  It isn't placed before your layout is read (`ready`), so its room is always measured from the list at
 *  full width: measured beside an inspector on the right, the list's filters wrap more and the room looks
 *  smaller than it is. If the read fails, it opens on the right, as before U1.6. The list and a bottom inspector share one height, so the choice can't flip back and
 *  forth while it's open. */
export function useInspectorLayout(open: boolean, listHeight: number, rowHeight: number) {
  const { ui, ready } = useUiState();
  // The height a bottom inspector took when last laid out: none while it's closed or on the right, since
  // the list's height was measured without it. Recorded after each commit, so a render reads what was laid out.
  const taken = useRef(0);
  const keep = Math.max(INSPECTOR_HEIGHT_MIN, 3 * rowHeight);
  const room = listHeight + taken.current - keep;
  const bottom = readInspectorPosition(ui?.inspectorPosition) === "bottom" && room >= INSPECTOR_HEIGHT_MIN;
  const height = inspectorHeight(ui?.inspectorHeight, room);
  useLayoutEffect(() => {
    taken.current = open && bottom ? height : 0;
  });
  return { bottom, height, room, ready };
}

/** The frame, beside the list or under it, as `useInspectorLayout` placed it. */
export function InspectorColumn({ children, layout }: { children: ReactNode; layout?: { bottom: boolean; height: number; room: number } }) {
  const { ui, follow, save } = useUiState();
  if (layout?.bottom) {
    return (
      <div data-inspector-column data-position="bottom" className="relative flex min-w-0 shrink-0 [&>[data-inspector]]:border-l-0 [&>[data-inspector]]:border-t" style={{ height: layout.height }}>
        <Resizer label="Resize the inspector" edge="top" value={layout.height} min={INSPECTOR_HEIGHT_MIN} max={Math.max(INSPECTOR_HEIGHT_MIN, layout.room)} onResize={(h) => follow({ inspectorHeight: h })} onResizeEnd={(h) => save({ inspectorHeight: h })} />
        {children}
      </div>
    );
  }
  const max = Math.max(INSPECTOR_MIN, Math.round(window.innerWidth / 2));
  const width = Math.min(max, Math.max(INSPECTOR_MIN, ui?.inspectorWidth ?? INSPECTOR_DEFAULT));
  return (
    <div data-inspector-column className="relative flex min-h-0 shrink-0" style={{ width }}>
      <Resizer label="Resize the inspector" edge="start" value={width} min={INSPECTOR_MIN} max={max} onResize={(w) => follow({ inspectorWidth: w })} onResizeEnd={(w) => save({ inspectorWidth: w })} />
      {children}
    </div>
  );
}

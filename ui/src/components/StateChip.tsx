// U1.2: a state chip (docs/U1-2-COMPONENTS.md; design system §2.4, §5). A glyph in the state's hue,
// as a mark, and today's word in the text color. A glyph is drawn only where today's word means the
// same as one of Design A's seven states; any other word stands alone, muted.
import { cx } from "../cx";

export type Glyph = "dot" | "half" | "triangle" | "cross" | "check" | "struck" | "ring";

/** Today's status word → its glyph and status token. Words not listed have no glyph. */
export const STATE_GLYPHS: Record<string, { glyph: Glyph; token: string }> = {
  running: { glyph: "dot", token: "--status-working" },
  waiting: { glyph: "half", token: "--status-waiting" },
  blocked: { glyph: "triangle", token: "--status-blocked" },
  failed: { glyph: "cross", token: "--status-failed" },
  done: { glyph: "check", token: "--status-done" },
  cancelled: { glyph: "struck", token: "--status-cancelled" },
  queued: { glyph: "ring", token: "--status-queued" },
};

function GlyphMark({ glyph, token }: { glyph: Exclude<Glyph, "struck">; token: string }) {
  return (
    <svg width="10" height="10" viewBox="0 0 10 10" className="shrink-0" style={{ color: `var(${token})` }} data-glyph={glyph} aria-hidden="true">
      {glyph === "dot" && <circle cx="5" cy="5" r="4" fill="currentColor" />}
      {glyph === "half" && (
        <>
          <circle cx="5" cy="5" r="4" fill="none" stroke="currentColor" strokeWidth="1.5" />
          <path d="M5 1a4 4 0 0 1 0 8z" fill="currentColor" />
        </>
      )}
      {glyph === "triangle" && <path d="M5 1 9.2 8.6H.8z" fill="currentColor" />}
      {glyph === "cross" && <path d="M2 2l6 6M8 2 2 8" stroke="currentColor" strokeWidth="2" strokeLinecap="round" />}
      {glyph === "check" && <path d="M1.5 5.5 4 8l4.5-6" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" />}
      {glyph === "ring" && <circle cx="5" cy="5" r="3.6" fill="none" stroke="currentColor" strokeWidth="1.5" />}
    </svg>
  );
}

/** A status, as a chip: its glyph (where it has one) and its word. With `withLabel={false}` the
 *  caller shows the word beside it, so the glyph is decorative, and a word with no glyph leaves a
 *  spacer: nothing is said twice. */
export function StateChip({ status, label, withLabel = true, className }: { status: string; label: string; withLabel?: boolean; className?: string }) {
  const g = STATE_GLYPHS[status];
  if (!g) {
    if (!withLabel) return <span data-state={status} data-glyph="none" aria-hidden="true" className={cx("inline-block w-[10px] shrink-0", className)} />;
    return <span data-state={status} data-glyph="none" className={cx("inline-flex items-center text-subtext", className)}>{label}</span>;
  }
  if (g.glyph === "struck") {
    if (!withLabel) return <span data-state={status} data-glyph="struck" aria-hidden="true" className={cx("inline-block w-[10px] shrink-0 border-t-2", className)} style={{ borderTopColor: `var(${g.token})` }} />;
    return (
      <span data-state={status} data-glyph="struck" className={cx("inline-flex items-center", className)}>
        <span className="line-through decoration-2" style={{ textDecorationColor: `var(${g.token})` }}>{label}</span>
      </span>
    );
  }
  return (
    <span data-state={status} data-glyph={g.glyph} className={cx("inline-flex items-center gap-1.5", className)}>
      <GlyphMark glyph={g.glyph} token={g.token} />
      {withLabel && <span className="text-text">{label}</span>}
    </span>
  );
}

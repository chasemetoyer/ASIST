// U1.5 (docs/U1-5-IDENTITY.md): A.S.I.S.T.'s identity in the interface.
// - The wordmark: "A.S.I.S.T." in letter-spaced small caps in the serif (U1.0).
// - An agent's monogram: two letters in the mono, beside its name and hidden from screen readers, since
//   the name says it. No faces, no mascots.
// - An experiment's identity glyph: a static 5×5 symmetric pattern from its configuration's hash and a
//   simple cellular rule. Decoration, never data: no axes, never animated, labelled "identity glyph".
import { cx } from "../cx";

import { glyphCells, monogram, NAME } from "../identity";

export { configSeed } from "../identity";

export function Wordmark({ className }: { className?: string }) {
  return <span data-wordmark className={cx("font-serif tracking-[0.14em] [font-variant-caps:all-small-caps]", className)}>{NAME}</span>;
}

export function Monogram({ name, className }: { name: string; className?: string }) {
  const letters = monogram(name);
  return (
    <span aria-hidden="true" data-monogram={letters} className={cx("inline-flex size-6 shrink-0 items-center justify-center rounded border border-border font-mono text-xs text-text", className)}>
      {letters}
    </span>
  );
}

/** An experiment's identity glyph, in headers and tabs only. */
export function IdentityGlyph({ seed, size = 15, className }: { seed: number; size?: number; className?: string }) {
  const cells = glyphCells(seed);
  return (
    <svg role="img" aria-label="identity glyph" width={size} height={size} viewBox="0 0 5 5" shapeRendering="crispEdges" data-glyph={seed.toString(16)} className={cx("shrink-0", className)}>
      {cells.flatMap((row, y) => row.map((on, x) => (on ? <rect key={`${x}-${y}`} x={x} y={y} width={1} height={1} fill="currentColor" /> : null)))}
    </svg>
  );
}

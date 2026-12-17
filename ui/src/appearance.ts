// U1.6 (docs/U1-6-CUSTOMIZATION.md §3, §4): the appearance preferences. Your settings on the server are
// the source; browser storage keeps a copy, read before the first paint (index.html), so the page never
// flashes or jumps. The server stores whatever it's sent, so every value is checked when it's read: a
// missing or unknown value falls back to its default, and a number out of range is clamped.
// Pure, so the unit tests can read it; the page's side (the document, the copy) is in appearanceDom.ts.

export type Density = "compact" | "comfortable";
export const TEXT_SCALES = [90, 100, 110, 120, 130] as const;
export type TextScale = (typeof TEXT_SCALES)[number];
export interface Appearance {
  density: Density;
  textScale: TextScale;
  reduceMotion: boolean;
}
/** U1.5's look exactly: compact, 100%, motion as the system says. */
export const DEFAULT_APPEARANCE: Appearance = { density: "compact", textScale: 100, reduceMotion: false };

/** The browser copy's key; index.html reads the same key before the first paint. */
export const APPEARANCE_KEY = "mros:appearance";

/** A text scale from anything: a number is taken to the nearest step, so one out of range lands on 90 or 130. */
export function textScaleOf(v: unknown): TextScale {
  const n = typeof v === "number" ? v : typeof v === "string" && v.trim() !== "" ? Number(v) : NaN;
  if (!Number.isFinite(n)) return DEFAULT_APPEARANCE.textScale;
  return TEXT_SCALES.reduce((best, s) => (Math.abs(s - n) < Math.abs(best - n) ? s : best), TEXT_SCALES[0]);
}

/** The preferences in a settings object (the server's, or the browser copy), each checked. */
export function readAppearance(raw: unknown): Appearance {
  const o = raw && typeof raw === "object" ? (raw as Record<string, unknown>) : {};
  return {
    density: o.density === "comfortable" ? "comfortable" : "compact",
    textScale: "textScale" in o ? textScaleOf(o.textScale) : DEFAULT_APPEARANCE.textScale,
    reduceMotion: o.reduceMotion === true,
  };
}

/** What a comfortable row adds to a compact one: two-line list rows 44 → 56 px, table rows 32 → 40 px. */
export const COMFORTABLE_EXTRA = { list: 12, table: 8 } as const;
export type RowKind = keyof typeof COMFORTABLE_EXTRA;

/** A fixed-height row's height: its compact base, plus the comfortable extra, times the text scale,
 *  rounded, so a row never clips its lines at any size. */
export function rowHeight(base: number, kind: RowKind, a: Pick<Appearance, "density" | "textScale">): number {
  return Math.round((base + (a.density === "comfortable" ? COMFORTABLE_EXTRA[kind] : 0)) * (a.textScale / 100));
}

/** The attributes the page carries on <html>, which the CSS reads; index.html sets the same. */
export function htmlAttributes(a: Appearance): Record<"density" | "textScale" | "reduceMotion", string> {
  return { density: a.density, textScale: String(a.textScale), reduceMotion: a.reduceMotion ? "on" : "off" };
}

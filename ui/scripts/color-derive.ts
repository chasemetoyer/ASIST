// U1.1: the values derived from Design A's table and step 1's frozen hues, for theme.css.
// - The neutral surfaces the table doesn't name: fill (a quiet ground), hover, the control border
//   (3:1, for component boundaries) and the selection. Each is a blend of the table's own values.
// - A text version of each hue, for today's colored words (your decision, 2026-11-07: hues are marks,
//   words stay legible). It keeps the hue's OKLCH hue and chroma, and moves its lightness only as
//   far as 4.5:1 on every surface words sit on.
//   node --experimental-strip-types scripts/color-derive.ts '<json of hues per theme>'
import { contrast, delinearize, hexToRgb, inGamut, linearize, linearToOklch, oklchToLinear, rgbToHex, type RGB } from "../tests/colorMath.ts";

const TABLE = {
  dark: { canvas: "#0b0b0b", base: "#111110", panel: "#1a1917", hairline: "#2e2c29", ink: "#ece8e0", subtext: "#b9b3a8", muted: "#8f8a80" },
  light: { canvas: "#ffffff", base: "#f7f5f0", panel: "#ffffff", hairline: "#e2ded6", ink: "#1b1a17", subtext: "#4a4741", muted: "#6b675f" },
} as const;
type Theme = keyof typeof TABLE;

/** a + (b − a)·t, in linear light. */
const mix = (a: string, b: string, t: number) => rgbToHex(delinearize(linearize(hexToRgb(a)).map((v, i) => v + (linearize(hexToRgb(b))[i] - v) * t) as RGB));

export function neutrals(t: Theme) {
  const T = TABLE[t];
  // The hover: the deepest blend toward the hairline that keeps muted text at 4.6:1. The fill: half of it.
  let depth = 0;
  for (let k = 0; k <= 1.0001; k += 0.01) if (contrast(hexToRgb(T.muted), hexToRgb(mix(T.base, T.hairline, k))) >= 4.6) depth = k;
  const hover = mix(T.base, T.hairline, depth);
  const fill = mix(T.base, T.hairline, depth / 2);
  // The control border: the lightest blend of base and muted that reaches 3:1 on base, panel and fill.
  let control = T.muted;
  for (let k = 0; k <= 1.0001; k += 0.01) {
    const c = mix(T.base, T.muted, k);
    if ([T.base, T.panel, fill].every((bg) => contrast(hexToRgb(c), hexToRgb(bg)) >= 3)) {
      control = c;
      break;
    }
  }
  // A medium line for today's borders, near their old weight: the lightest blend reaching 1.6:1 on the base.
  let lineStrong = T.hairline;
  for (let k = 0; k <= 1.0001; k += 0.01) {
    const c = mix(T.base, T.muted, k);
    if (contrast(hexToRgb(c), hexToRgb(T.base)) >= 1.6) {
      lineStrong = c;
      break;
    }
  }
  return { fill, hover, lineStrong, control, selection: T.hairline };
}

/** The hue's text version: the nearest lightness, same hue and chroma (lowered only to stay in gamut), at 4.5:1 on all `surfaces`. */
export function textVersion(hex: string, surfaces: string[], target = 4.6): string {
  const [L0, C0, h] = linearToOklch(linearize(hexToRgb(hex)));
  const ok = (x: string) => surfaces.every((s) => contrast(hexToRgb(x), hexToRgb(s)) >= target);
  if (ok(hex)) return hex;
  for (let step = 0.002; step < 1; step += 0.002) {
    for (const L of [L0 - step, L0 + step]) {
      if (L <= 0 || L >= 1) continue;
      let C = C0;
      while (C > 0 && !inGamut(oklchToLinear(L, C, h))) C -= 0.002;
      const x = rgbToHex(delinearize(oklchToLinear(L, Math.max(0, C), h).map((v) => Math.min(1, Math.max(0, v))) as RGB));
      if (ok(x)) return x;
    }
  }
  throw new Error(`no text version for ${hex}`);
}

if (process.argv[2]) {
  const hues = JSON.parse(process.argv[2]) as Record<Theme, Record<string, string>>;
  const out: Record<string, unknown> = {};
  for (const t of ["light", "dark"] as Theme[]) {
    const n = neutrals(t);
    const surfaces = [TABLE[t].canvas, TABLE[t].base, TABLE[t].panel, n.fill, n.hover];
    out[t] = { ...n, text: Object.fromEntries(Object.entries(hues[t]).map(([k, v]) => [k, textVersion(v, surfaces)])) };
  }
  console.log(JSON.stringify(out, null, 1));
}

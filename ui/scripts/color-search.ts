// U1.1, step 1 of docs/U1-1-COLOR-TEST.md: a seeded search for the semantic set's values, without
// the accent. Each of the eight hues moves in OKLCH within its name's range (§6). Ink and muted are
// fixed. Every hue must reach 4.5:1 on the base and the panel. The objective is to maximize the
// smallest normalized margin over every pair of the 10 members, in normal vision and the three
// simulated deficiencies. The accent candidates take no part. Scores are computed on the rounded
// hex values the theme would hold.
//   node --experimental-strip-types scripts/color-search.ts [seed] [restarts] [iterations]
import { contrast, difference, hexToRgb, inGamut, linearToOklch, linearize, oklchToLinear, rgbToHex, delinearize, VISIONS, type RGB } from "../tests/colorMath.ts";

type Range = { name: string; member: string; h: [number, number]; c: [number, number] };
// Exploration flags (the pre-registered test is the default): --floor=3 --exclude=a:b,c:d --inconclusive-hue
const FLOOR = Number(process.argv.find((a) => a.startsWith("--floor="))?.split("=")[1] ?? 4.5);
const EXCLUDED = new Set((process.argv.find((a) => a.startsWith("--exclude="))?.split("=")[1] ?? "").split(",").filter(Boolean));
const INCONCLUSIVE_HUE = process.argv.includes("--inconclusive-hue");
// --inconclusive-between: inconclusive's OKLCH lightness lies between muted's and ink's.
const BETWEEN = process.argv.includes("--inconclusive-between");
// --with-accent=rose|leaf|any: the accent joins the search as an 11th member, in that hue family.
const WITH_ACCENT = process.argv.find((a) => a.startsWith("--with-accent="))?.split("=")[1];
const ACCENT_HUES: Record<string, [number, number]> = { rose: [345, 385], leaf: [115, 155], any: [0, 360] };
// --relax=a:b=15,...: a lower normal-vision threshold for named pairs (the others keep 20).
const RELAXED = new Map((process.argv.find((a) => a.startsWith("--relax="))?.slice(8) ?? "").split(",").filter(Boolean).map((x) => { const [pair, t] = x.split("="); return [pair, Number(t)] as [string, number]; }));
const FREE: Range[] = [
  { member: "working", name: "cobalt", h: [245, 270], c: [0.08, 0.2] },
  { member: "waiting", name: "slate", h: [220, 270], c: [0.01, 0.05] },
  { member: "blocked", name: "amber", h: [60, 85], c: [0.08, 0.19] },
  { member: "failed", name: "vermilion", h: [25, 45], c: [0.1, 0.22] },
  { member: "supported", name: "teal", h: [175, 205], c: [0.06, 0.15] },
  { member: "refuted", name: "violet", h: [285, 320], c: [0.08, 0.2] },
  INCONCLUSIVE_HUE ? { member: "inconclusive", name: "a hue of its own", h: [0, 360], c: [0.04, 0.14] } : { member: "inconclusive", name: "warm grey", h: [50, 100], c: [0.005, 0.035] },
  { member: "exploratory", name: "sand", h: [70, 100], c: [0.04, 0.1] },
  ...(WITH_ACCENT ? [{ member: "accent", name: `the accent (${WITH_ACCENT})`, h: ACCENT_HUES[WITH_ACCENT], c: [0.06, 0.2] as [number, number] }] : []),
];
const THEMES = {
  dark: { base: "#111110", panel: "#1a1917", ink: "#ece8e0", muted: "#8f8a80" },
  light: { base: "#f7f5f0", panel: "#ffffff", ink: "#1b1a17", muted: "#6b675f" },
} as const;

function mulberry32(seed: number) {
  return () => {
    seed |= 0;
    seed = (seed + 0x6d2b79f5) | 0;
    let t = Math.imul(seed ^ (seed >>> 15), 1 | seed);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

type Point = [number, number, number][]; // per free member: L, C, h
/** A point's hex value: out of gamut, its chroma is lowered to the gamut's edge (never below its range). */
const hexOf = ([L, C, h]: [number, number, number], cMin: number): string | null => {
  let c = C;
  if (!inGamut(oklchToLinear(L, c, h))) {
    let lo = 0, hi = C;
    for (let i = 0; i < 30; i++) {
      const mid = (lo + hi) / 2;
      if (inGamut(oklchToLinear(L, mid, h))) lo = mid;
      else hi = mid;
    }
    c = lo;
  }
  if (c < cMin) return null;
  const lin = oklchToLinear(L, c, h);
  return rgbToHex(delinearize(lin.map((v) => Math.min(1, Math.max(0, v))) as RGB));
};
// The lightness band where 4.5:1 on the base and the panel is possible.
const BAND = FLOOR >= 4.5 ? ({ dark: [0.6, 0.97], light: [0.2, 0.6] } as const) : ({ dark: [0.45, 0.97], light: [0.2, 0.72] } as const);

/** The smallest normalized margin of a set of hex values (−Infinity if a hard rule fails), and every pair's margin. */
export function score(hexes: Record<string, string>, bg: { base: string; panel: string }, free: string[]) {
  const rgb = Object.fromEntries(Object.entries(hexes).map(([k, v]) => [k, hexToRgb(v)])) as Record<string, RGB>;
  for (const k of free) {
    if (contrast(rgb[k], hexToRgb(bg.base)) < FLOOR || contrast(rgb[k], hexToRgb(bg.panel)) < FLOOR) return { min: -Infinity, pairs: [] as { a: string; b: string; vision: string; margin: number }[] };
  }
  const names = Object.keys(rgb);
  const pairs: { a: string; b: string; vision: string; margin: number }[] = [];
  for (let i = 0; i < names.length; i++)
    for (let j = i + 1; j < names.length; j++)
      for (const v of VISIONS) if (!EXCLUDED.has(`${names[i]}:${names[j]}`) && !EXCLUDED.has(`${names[j]}:${names[i]}`)) pairs.push({ a: names[i], b: names[j], vision: v, margin: difference(rgb[names[i]], rgb[names[j]], v) / (v === "normal" ? (RELAXED.get(`${names[i]}:${names[j]}`) ?? RELAXED.get(`${names[j]}:${names[i]}`) ?? 20) : 10) });
  return { min: Math.min(...pairs.map((p) => p.margin)), pairs };
}

function search(theme: keyof typeof THEMES, seed: number, restarts: number, iterations: number) {
  const t = THEMES[theme];
  const rand = mulberry32(seed);
  const fixed = { ink: t.ink, muted: t.muted };
  const evaluate = (x: Point) => {
    const hexes: Record<string, string> = { ...fixed };
    for (let i = 0; i < FREE.length; i++) {
      const h = hexOf(x[i], FREE[i].c[0]);
      if (!h) return { min: -Infinity, hexes };
      hexes[FREE[i].member] = h;
    }
    return { min: score(hexes, t, FREE.map((f) => f.member)).min, hexes };
  };
  const [lo, hi] = BAND[theme];
  const lightness = (hex: string) => linearToOklch(linearize(hexToRgb(hex)))[0];
  const [bLo, bHi] = [lightness(t.muted), lightness(t.ink)].sort((a, b) => a - b);
  const bandOf = (i: number): [number, number] => (BETWEEN && FREE[i].member === "inconclusive" ? [Math.max(lo, bLo), Math.min(hi, bHi)] : [lo, hi]);
  const clamp = (x: Point): Point =>
    x.map(([L, C, h], i) => [Math.min(bandOf(i)[1], Math.max(bandOf(i)[0], L)), Math.min(FREE[i].c[1], Math.max(FREE[i].c[0], C)), Math.min(FREE[i].h[1], Math.max(FREE[i].h[0], h))]);
  const randomPoint = (): Point => clamp(FREE.map((f) => [lo + rand() * (hi - lo), f.c[0] + rand() * (f.c[1] - f.c[0]), f.h[0] + rand() * (f.h[1] - f.h[0])]));
  let best = { min: -Infinity, x: randomPoint(), hexes: {} as Record<string, string> };
  for (let r = 0; r < restarts; r++) {
    let x = randomPoint();
    let cur = evaluate(x);
    for (let tries = 0; cur.min === -Infinity && tries < 2000; tries++) {
      x = randomPoint();
      cur = evaluate(x);
    }
    for (let it = 0; it < iterations; it++) {
      const temp = 1 - it / iterations;
      const y = x.map((p) => [...p]) as Point;
      const k = Math.floor(rand() * FREE.length);
      y[k][0] += (rand() - 0.5) * 0.2 * temp;
      y[k][1] += (rand() - 0.5) * (FREE[k].c[1] - FREE[k].c[0]) * temp;
      y[k][2] += (rand() - 0.5) * (FREE[k].h[1] - FREE[k].h[0]) * temp;
      const z = clamp(y);
      const s = evaluate(z);
      if (s.min >= cur.min) {
        x = z;
        cur = s;
      }
    }
    if (cur.min > best.min) best = { min: cur.min, x, hexes: cur.hexes };
  }
  return best;
}

const args = process.argv.slice(2).filter((a) => !a.startsWith("--"));
const [seed, restarts, iterations] = [Number(args[0] ?? 20261107), Number(args[1] ?? 24), Number(args[2] ?? 6000)];
const out: Record<string, unknown> = { seed, restarts, iterations, floor: FLOOR, excluded: [...EXCLUDED], relaxed: Object.fromEntries(RELAXED), inconclusiveHue: INCONCLUSIVE_HUE, inconclusiveBetween: BETWEEN, withAccent: WITH_ACCENT ?? null };
for (const theme of ["dark", "light"] as const) {
  const best = search(theme, seed, restarts, iterations);
  const t = THEMES[theme];
  if (best.min === -Infinity) {
    out[theme] = { min: null, passes: false, note: "no point met every hard rule (4.5:1, gamut, ranges)" };
    continue;
  }
  const { pairs } = score(best.hexes, t, FREE.map((f) => f.member));
  const binding = pairs.sort((a, b) => a.margin - b.margin).slice(0, 8).map((p) => `${p.a}–${p.b} (${p.vision}) ${p.margin.toFixed(3)}`);
  const values = Object.fromEntries(Object.entries(best.hexes).map(([k, v]) => {
    const [L, C, h] = linearToOklch(linearize(hexToRgb(v)));
    return [k, { hex: v, oklch: [+L.toFixed(3), +C.toFixed(3), +h.toFixed(1)], vsBase: +contrast(hexToRgb(v), hexToRgb(t.base)).toFixed(2), vsPanel: +contrast(hexToRgb(v), hexToRgb(t.panel)).toFixed(2) }];
  }));
  out[theme] = { min: +best.min.toFixed(4), passes: best.min >= 1, binding, values };
}
console.log(JSON.stringify(out, null, 1));

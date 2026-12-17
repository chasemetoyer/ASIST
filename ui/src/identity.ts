// U1.5 (docs/U1-5-IDENTITY.md): the identity's rules, kept apart from its components so the unit tests can
// read them: the public name, an agent's monogram, and the identity glyph's seed and cells.

/** The public name. MROS stays the internal name of the engine, its files and its API (§1). */
export const NAME = "A.S.I.S.T.";


/** Two letters from a profile's name: its first two words' initials, or one word's first two letters. */
export function monogram(name: string): string {
  const words = name.split(/[^\p{L}\p{N}]+/u).filter(Boolean);
  if (words.length >= 2) return (words[0][0] + words[1][0]).toUpperCase();
  return (words[0] ?? "?").slice(0, 2).toUpperCase();
}


/** JSON with every object's keys sorted, so the same configuration always reads the same. */
function canonical(v: unknown): string {
  if (Array.isArray(v)) return `[${v.map(canonical).join(",")}]`;
  if (v && typeof v === "object") {
    const o = v as Record<string, unknown>;
    return `{${Object.keys(o).sort().map((k) => `${JSON.stringify(k)}:${canonical(o[k])}`).join(",")}}`;
  }
  return JSON.stringify(v) ?? "null";
}

/** A 32-bit FNV-1a hash of an experiment's command and config, as canonical JSON. Decoration: a collision
 *  only means two experiments look alike. */
export function configSeed(command: string, config: unknown): number {
  const text = canonical({ command, config: config ?? {} });
  let h = 0x811c9dc5;
  for (let i = 0; i < text.length; i++) {
    h ^= text.charCodeAt(i);
    h = Math.imul(h, 0x01000193) >>> 0;
  }
  return h >>> 0;
}

/** Elementary cellular rules that grow varied patterns from a short row. */
const RULES = [30, 45, 73, 90, 105, 110, 150, 182];

/** The glyph's 5×5 cells. The seed's bits choose a rule and a first row of three cells; the rule grows four
 *  more rows, each nudged by three more of the seed's bits; each row mirrors its left three cells, so the
 *  pattern is symmetric. Its first row is never blank, so neither is the glyph. */
export function glyphCells(seed: number): boolean[][] {
  const rule = RULES[seed & 7];
  let half = [(seed >>> 3) & 1, (seed >>> 4) & 1, (seed >>> 5) & 1];
  if (!half.some(Boolean)) half = [0, 1, 1];
  let row = [half[0], half[1], half[2], half[1], half[0]];
  const rows: number[][] = [];
  for (let r = 0; r < 5; r++) {
    rows.push(row);
    const grown = row.map((_, i) => (rule >> ((row[(i + 4) % 5] << 2) | (row[i] << 1) | row[(i + 1) % 5])) & 1);
    const nudge = (seed >>> (6 + 3 * r)) & 7;
    const left = [grown[0] ^ (nudge & 1), grown[1] ^ ((nudge >> 1) & 1), grown[2] ^ ((nudge >> 2) & 1)];
    row = [left[0], left[1], left[2], left[1], left[0]];
  }
  return rows.map((r) => r.map(Boolean));
}

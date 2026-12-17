// U1.1, steps 2 and 3 of docs/U1-1-COLOR-TEST.md, as run on step 1's first freeze (§6, commit 43fdd14:
// the 4.5:1 set). Kept as the record of that run, in which neither candidate passed. That freeze is
// superseded: at your decision, the eleven colors were searched together at 3:1, and rose shipped
// (§6, commit 8467cc3; scripts/theme-values.json holds the values theme.css is written from).
// Step 2: the data palette per theme. Okabe–Ito is taken in order; a color is kept if it reaches 3:1
// on the canvas and passes against every color kept before it.
// Step 3: each accent candidate's score, the smallest normalized margin over both themes. It runs
// over every member and all four visions (difference ÷ threshold), and over the base and the panel
// (contrast ÷ 3); 4.5:1 is checked apart. The higher score ships. If both fail, or they tie to two
// decimals, you are asked.
//   node --experimental-strip-types scripts/color-decide.ts
import { contrast, difference, hexToRgb, VISIONS } from "../tests/colorMath.ts";

const FROZEN = {
  dark: { working: "#6d80be", waiting: "#93bcce", blocked: "#a87a00", failed: "#de765e", supported: "#009394", refuted: "#df8df8", inconclusive: "#b8ada8", exploratory: "#d5bf72", ink: "#ece8e0", muted: "#8f8a80" },
  light: { working: "#0b1155", waiting: "#254b5a", blocked: "#aa5d00", failed: "#5a0e00", supported: "#007d7d", refuted: "#834bbb", inconclusive: "#453c38", exploratory: "#5e4a00", ink: "#1b1a17", muted: "#6b675f" },
} as const;
const BACKGROUNDS = { dark: { canvas: "#0b0b0b", base: "#111110", panel: "#1a1917" }, light: { canvas: "#ffffff", base: "#f7f5f0", panel: "#ffffff" } } as const;
const CANDIDATES = { rose: { dark: "#ed93a1", light: "#a14759" }, "leaf green": { dark: "#8bc27f", light: "#3f7932" } } as const;
const OKABE_ITO = [["orange", "#E69F00"], ["sky blue", "#56B4E9"], ["bluish green", "#009E73"], ["yellow", "#F0E442"], ["blue", "#0072B2"], ["vermillion", "#D55E00"], ["reddish purple", "#CC79A7"]] as const;
const THEMES = ["dark", "light"] as const;
const rgb = hexToRgb;

console.log("Step 2: the data palette");
for (const t of THEMES) {
  const kept: (readonly [string, string])[] = [];
  const dropped: string[] = [];
  for (const [name, hex] of OKABE_ITO) {
    const c = contrast(rgb(hex), rgb(BACKGROUNDS[t].canvas));
    const clash = kept.flatMap(([n2, h2]) => VISIONS.filter((v) => difference(rgb(hex), rgb(h2), v) < (v === "normal" ? 20 : 10)).map((v) => `${n2} (${v})`));
    if (c >= 3 && clash.length === 0) kept.push([name, hex]);
    else dropped.push(`${name}: ${c < 3 ? `${c.toFixed(2)}:1 on the canvas` : `too close to ${clash.join(", ")}`}`);
  }
  console.log(`  ${t}: kept ${kept.map(([n, h]) => `${n} ${h}`).join(", ")}`);
  for (const d of dropped) console.log(`    dropped ${d}`);
}

console.log("Step 3: the accent");
const scores: Record<string, number> = {};
for (const [name, values] of Object.entries(CANDIDATES)) {
  const checks: { what: string; margin: number }[] = [];
  let textOk = true;
  for (const t of THEMES) {
    const a = rgb(values[t]);
    for (const [member, hex] of Object.entries(FROZEN[t]))
      for (const v of VISIONS) checks.push({ what: `${t} vs ${member} (${v})`, margin: difference(a, rgb(hex), v) / (v === "normal" ? 20 : 10) });
    for (const bg of ["base", "panel"] as const) {
      const c = contrast(a, rgb(BACKGROUNDS[t][bg]));
      checks.push({ what: `${t} on the ${bg} (${c.toFixed(2)}:1)`, margin: c / 3 });
      if (c < 4.5) textOk = false;
    }
  }
  checks.sort((x, y) => x.margin - y.margin);
  scores[name] = checks[0].margin;
  console.log(`  ${name}: score ${checks[0].margin.toFixed(4)}${textOk ? "" : " (below 4.5:1 somewhere: fails)"}; closest: ${checks.slice(0, 4).map((c) => `${c.what} ${c.margin.toFixed(3)}`).join("; ")}`);
  if (!textOk) scores[name] = Math.min(scores[name], 0);
}
const [a, b] = Object.entries(scores).sort((x, y) => y[1] - x[1]);
if (a[1] < 1) console.log("  Decision: neither passes; you are asked");
else if (a[1].toFixed(2) === b[1].toFixed(2)) console.log("  Decision: a tie to two decimals; you are asked");
else console.log(`  Decision: ${a[0]} ships (${a[1].toFixed(4)} against ${b[0]}'s ${b[1].toFixed(4)})`);

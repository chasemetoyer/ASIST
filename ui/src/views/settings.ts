// U2.6: Settings' line of state and its sections (docs/U2-6-RESEARCH-EXPERIMENTS-SETTINGS.md §4). Pure, so
// `node --test` checks the words.

/** The page's sections, each by the id its heading carries (About's was already "about"). */
export const SETTINGS_SECTIONS: { id: string; label: string }[] = [
  { id: "settings-appearance", label: "Appearance" },
  { id: "settings-rail", label: "Rail" },
  { id: "settings-agents", label: "Agents" },
  { id: "settings-research", label: "Research" },
  { id: "settings-storage", label: "Storage" },
  { id: "about", label: "About" },
];

/** The line under the title: your appearance, the harnesses available, and the claim judge's calibration, in
 *  its card's words (its verdicts count, or don't). A part not read yet is left out. */
export function settingsStateLine(p: {
  theme: string;
  density: string;
  textScale: number;
  reduceMotion: boolean;
  harnesses: { available: number; all: number } | null;
  judge: boolean | null;
}): string {
  const theme = ({ system: "Your system's theme", light: "The light theme", dark: "The dark theme" } as Record<string, string>)[p.theme] ?? `The ${p.theme} theme`;
  const parts = [`${theme}, ${p.density} rows, text at ${p.textScale}%${p.reduceMotion ? ", motion reduced" : ""}`];
  if (p.harnesses) parts.push(`${p.harnesses.available} of ${p.harnesses.all} harness${p.harnesses.all === 1 ? "" : "es"} available`);
  if (p.judge !== null) parts.push(p.judge ? "the claim judge: a calibration holds, so its verdicts count" : "the claim judge: no calibration holds, so its verdicts don't count");
  return `${parts.join(" · ")}.`;
}

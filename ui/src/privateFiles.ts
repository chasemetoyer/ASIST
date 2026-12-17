// The project's files you mark private (R1.0b): a turn whose snapshot holds one is never used
// to evaluate an agent's method. One pattern a line, read as .gitignore reads one.

/** The patterns in what you typed: one a line, trimmed, blank lines left out. */
export function parsePatterns(text: string): string[] {
  return text
    .split(/\r?\n/)
    .map((line) => line.trim())
    .filter((line) => line.length > 0);
}

/** The patterns as the text box shows them. */
export function patternsText(patterns: string[]): string {
  return patterns.join("\n");
}

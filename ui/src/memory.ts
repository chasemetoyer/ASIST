// R1.6: a profile's improvement memory, as its views show it. These are the lessons Harness²'s
// improver wrote on earlier TaskBench runs' development tasks, each with its sources, and what
// each run's improver was seeded with. Held-out results, regressions and failed candidates are
// never part of it.

export interface MemorySource { turn: string; ticket: string }

export interface MemoryEntry {
  mode: string;
  task: string;
  turn: string;
  ticket: string;
  title: string;
  run: string;
  cue: string;
  lesson: string;
  evidence: string;
  confidence: string;
  files: Record<string, string>;
  digest: string;
  provenance: MemorySource[];
}

export interface MemoryVersion {
  id: string;
  parent: string | null;
  run: string;
  at: number;
  verified: boolean;
  added: string[] | null;
  refused: { mode?: string; task?: string; why: string }[] | null;
  entries: number | null;
}

export interface MemoryView {
  profile: string;
  current: string | null;
  entries: MemoryEntry[];
  versions: MemoryVersion[];
  problem: string | null;
}

export interface SeededEntry { key: string; mode: string; task: string; turn: string; ticket: string; title: string; run: string; digest: string; cue: string; provenance: MemorySource[] }

/** What a run's improver was seeded with (its manifest's record; null for a run from before R1.6). */
export interface MemorySeed {
  version: string | null;
  digest: string | null;
  seeded: SeededEntry[];
  dropped: { key: string; title: string; run: string; why: string }[];
}

const lessons = (n: number) => (n === 1 ? "1 lesson" : `${n} lessons`);
const short = (id: string) => id.slice(0, 16);

/** Whether a profile's memory has anything to show: lessons, versions, or a problem. */
export function hasMemory(m: MemoryView | undefined): boolean {
  return !!m && (m.versions.length > 0 || !!m.problem);
}

/** The memory in a line: what it holds and from how many runs, or why none of it is used. */
export function memoryHeadline(m: MemoryView): string {
  if (m.problem) return `${m.problem.charAt(0).toUpperCase()}${m.problem.slice(1)}.`;
  if (!m.current) return "No lessons yet: a TaskBench run's lessons are kept here, and seed the profile's later runs.";
  const runs = new Set(m.entries.map((e) => e.run)).size;
  return `${lessons(m.entries.length)} from ${runs === 1 ? "1 run" : `${runs} runs`} (version ${short(m.current)}). Each seeds the profile's later runs, unless a run evaluates what it carries.`;
}

/** What an entry may carry something of besides its own turn: what its run was seeded with. */
export function provenanceLine(e: MemoryEntry): string {
  const more = e.provenance.filter((s) => s.turn !== e.turn);
  if (more.length === 0) return "with no other lesson in its improver's context";
  return `with lessons in its improver's context that carry ${more.length === 1 ? "1 more turn" : `${more.length} more turns`} (${more.map((s) => short(s.turn)).join(", ")}): a run evaluating any of them is seeded without it`;
}

/** A run's seed in a line; null for a run from before improvement memory. */
export function seedLine(s: MemorySeed | null | undefined): string | null {
  if (!s) return null;
  if (!s.version) return "Its profile had no lessons: its improver started with an empty library.";
  const left = s.dropped.length > 0 ? `, ${s.dropped.length} left out (below)` : "";
  if (s.seeded.length === 0) return `Its improver got none of its profile's lessons (${short(s.version)})${left}.`;
  return `Its improver was seeded with ${lessons(s.seeded.length)} from its profile's lessons (${short(s.version)})${left}: ${s.seeded.map((e) => `“${e.title}” (from run ${short(e.run)})`).join("; ")}.`;
}

/** Each version in a line: which run made it, what it added, what it refused. */
export function versionLine(v: MemoryVersion): string {
  const added = v.added?.length ?? 0;
  const refused = v.refused?.length ? `, ${v.refused.length} refused` : "";
  return `${short(v.id)} from run ${short(v.run)}: ${added === 1 ? "1 lesson added" : `${added} lessons added`}${refused}${v.verified ? "" : " · changed outside MROS"}`;
}

// R1.5: an objective continues on an adopted harness version. An amendment, under its own
// approval, moves its new assignments to its profile's harness; assignments already running
// keep theirs.

export interface VersionRef { id: string; name: string; digest: string }
export interface AmendmentView { id: string; from: VersionRef | null; to: VersionRef | null; approval: string; at: number; verified: boolean }
export interface ObjectiveHarness { now: VersionRef | null; made: VersionRef | null; profile: VersionRef | null; amendments: AmendmentView[] }

/** Whether its objective can be moved: its profile runs a version its new assignments don't. */
export function canMove(h: ObjectiveHarness | undefined): boolean {
  return !!h?.profile && h.profile.id !== h.now?.id && h.amendments.every((a) => a.verified);
}

function named(v: VersionRef | null): string {
  return v ? `“${v.name}”` : "no harness version";
}

/** The version its new assignments run, and where it came from. */
export function harnessLine(h: ObjectiveHarness): string {
  const moved = h.amendments.length > 0 && h.made?.id !== h.now?.id;
  return `Harness: ${named(h.now)}${moved ? ` (moved from ${named(h.made)} by amendment)` : ""}`;
}

/** The name of a version an objective has run, for its attempts' rows, once it was moved. */
export function versionName(h: ObjectiveHarness | undefined, id: string | null): string | null {
  if (!h || !id || h.amendments.length === 0) return null;
  const known = [h.made, h.now, h.profile, ...h.amendments.flatMap((a) => [a.from, a.to])];
  return known.find((v) => v?.id === id)?.name ?? null;
}

/** One line of a ticket's history: one of its statuses, or one of its objective's amendments. */
export type HistoryEntry<S> = { kind: "status"; at: number; item: S } | { kind: "amendment"; at: number; item: AmendmentView };

/** A ticket's statuses and its objective's amendments as one history, in the order they
 * happened; at the same moment, the status first. */
export function inTimeOrder<S>(statuses: S[], atOf: (s: S) => number, amendments: AmendmentView[]): HistoryEntry<S>[] {
  const all: HistoryEntry<S>[] = [
    ...statuses.map((item) => ({ kind: "status" as const, at: atOf(item), item })),
    ...amendments.map((item) => ({ kind: "amendment" as const, at: item.at, item })),
  ];
  return all.sort((x, y) => x.at - y.at);
}

/** An amendment as its history shows it. */
export function amendmentLine(a: AmendmentView): string {
  return `Moved from ${named(a.from)} to ${named(a.to)}: new assignments run it, running ones kept theirs`;
}

// U1.3: the command palette's pure part (docs/U1-3-SHELL.md §6): how an entry matches what you typed,
// and where an id typed whole leads. The palette only navigates; nothing here approves or spends.

export type Entry = { key: string; label: string; hint?: string };

/** How well `label` (then its hint) matches the query: 0 is no match. */
export function score(label: string, query: string, hint = ""): number {
  const q = query.trim().toLowerCase();
  if (!q) return 1;
  const l = label.toLowerCase();
  if (l === q) return 100;
  if (l.startsWith(q)) return 80;
  if (l.split(/[\s›·/_-]+/).some((w) => w.startsWith(q))) return 60;
  if (l.includes(q)) return 40;
  const words = q.split(/\s+/);
  if (words.every((w) => l.includes(w))) return 30;
  if (hint && hint.toLowerCase().includes(q)) return 10;
  return 0;
}

/** The matching entries, best first; equal scores keep their given order. */
export function rank<T extends Entry>(items: T[], query: string, limit = 40): T[] {
  return items
    .map((item, i) => ({ item, i, s: score(item.label, query, item.hint) }))
    .filter((x) => x.s > 0)
    .sort((a, b) => b.s - a.s || a.i - b.i)
    .slice(0, limit)
    .map((x) => x.item);
}

const ID = /^(tk|rr|exp|proj|chat)_[0-9a-f]{32}$/;

/** Where an id typed whole opens, or null. A chat's path needs its project, from the loaded chats. */
export function idTarget(query: string, chats: { id: string; projectId: string }[]): string | null {
  const id = query.trim();
  const m = ID.exec(id);
  if (!m) return null;
  switch (m[1]) {
    case "tk": return `/tasks?open=${id}`;
    case "rr": return `/memory?open=${id}`;
    case "exp": return `/experiments?open=${id}`;
    case "proj": return `/projects/${encodeURIComponent(id)}`;
    case "chat": {
      const chat = chats.find((c) => c.id === id);
      return chat ? `/projects/${encodeURIComponent(chat.projectId)}/chats/${encodeURIComponent(id)}` : null;
    }
  }
  return null;
}

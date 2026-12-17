// U1.3: the command palette, ⌘K (docs/U1-3-SHELL.md §6). A dialog (U1.2's: focus held inside, Esc closes
// it, the focus returns) with a combobox over a listbox: ↑ and ↓ move, Enter opens. It only navigates:
// pages, the open project's panes, a few actions (none approves, denies, spends or starts anything),
// chats and projects by name, and, from two characters, tasks, research records and experiments; an
// id typed whole opens its object. Its reads are GETs made only while it is open, 150 ms after typing.
import { useEffect, useId, useMemo, useRef, useState, type KeyboardEvent } from "react";
import { useQuery } from "@tanstack/react-query";
import { api } from "../api";
import { chatPath, navigate } from "../router";
import { Dialog } from "../components/Dialog";
import { cx } from "../cx";
import { entryText, type MemoryEntry } from "../views/researchRecords";
import type { TicketRow } from "../views/tasks";
import { GROUPS, PAGE_LABEL, TOP_PAGES, groupOf, type PageId } from "./nav";
import { idTarget, rank } from "./paletteRank";

export type PaletteAction = { key: string; label: string; hint: string; run: () => void };
type Item = { key: string; label: string; hint?: string; run: () => void };

// U2.1: the Overview first, as in the rail.
const PAGES: PageId[] = [...TOP_PAGES, ...GROUPS.flatMap((g) => g.pages), "instances"];

export function Palette({ onClose, actions }: { onClose: () => void; actions: PaletteAction[] }) {
  const [query, setQuery] = useState("");
  const [typed, setTyped] = useState("");
  const [active, setActive] = useState(0);
  const listId = useId();
  const listRef = useRef<HTMLUListElement>(null);
  useEffect(() => {
    const t = setTimeout(() => setTyped(query.trim()), 150);
    return () => clearTimeout(t);
  }, [query]);
  const searching = typed.length >= 2;

  const projects = useQuery({ queryKey: ["projects"], queryFn: api.projects });
  const chats = useQuery({ queryKey: ["chats"], queryFn: api.chats });
  const tickets = useQuery({ queryKey: ["palette", "tickets", typed], queryFn: () => api.ticketsAll({ q: typed, limit: "5" }), enabled: searching });
  const records = useQuery({ queryKey: ["palette", "records", typed], queryFn: () => api.researchMemory({ q: typed, limit: "5" }), enabled: searching });
  // The explorer's own first page: the API has no text search, so this is filtered here.
  const experiments = useQuery({ queryKey: ["palette", "experiments"], queryFn: () => api.experimentsAll({}), enabled: searching });

  const go = (path: string) => () => navigate(path);
  const items = useMemo<Item[]>(() => {
    const projectName = new Map((projects.data ?? []).map((p) => [p.id, p.name]));
    const local: Item[] = [
      ...PAGES.map((p) => ({ key: `page:${p}`, label: PAGE_LABEL[p], hint: p === "instances" ? "System › Compute" : groupOf(p)?.label ?? "The start page", run: go(`/${p}`) })),
      ...actions,
      ...(projects.data ?? []).map((p) => ({ key: `project:${p.id}`, label: p.name, hint: "Project", run: go(`/projects/${encodeURIComponent(p.id)}`) })),
      ...(chats.data ?? []).map((c) => ({ key: `chat:${c.id}`, label: c.title, hint: `Chat · ${projectName.get(c.projectId) ?? "a project"}`, run: go(chatPath(c.projectId, c.id)) })),
    ];
    // An empty query lists the pages and actions, not every chat.
    const ranked = query.trim() ? rank(local, query) : local.filter((i) => i.key.startsWith("page:") || i.key.startsWith("action:"));
    const found: Item[] = [];
    if (searching) {
      for (const t of (tickets.data?.tickets ?? []) as TicketRow[]) found.push({ key: `ticket:${t.ticket.id}`, label: t.ticket.title, hint: `Task · ${t.ticket.id}`, run: go(`/tasks?open=${t.ticket.id}`) });
      for (const r of (records.data?.records ?? []) as unknown as MemoryEntry[]) found.push({ key: `record:${r.id}`, label: entryText(r), hint: `Research record · ${r.kind}`, run: go(`/memory?open=${r.id}`) });
      const exps = (experiments.data?.experiments ?? []) as { id: string; title: string; slug: string }[];
      for (const e of rank(exps.map((x) => ({ key: x.id, label: x.title, hint: x.slug })), typed, 5)) found.push({ key: `experiment:${e.key}`, label: e.label, hint: `Experiment · ${e.hint}`, run: go(`/experiments?open=${e.key}`) });
    }
    const target = idTarget(query, chats.data ?? []);
    const byId: Item[] = target ? [{ key: `id:${query.trim()}`, label: `Open ${query.trim()}`, hint: "By its id", run: go(target) }] : [];
    return [...byId, ...ranked, ...found];
  }, [query, typed, searching, actions, projects.data, chats.data, tickets.data, records.data, experiments.data]);

  useEffect(() => setActive(0), [query]);
  const current = Math.min(active, Math.max(0, items.length - 1));
  useEffect(() => {
    listRef.current?.querySelector(`[data-index="${current}"]`)?.scrollIntoView({ block: "nearest" });
  }, [current]);

  const choose = (item: Item | undefined) => {
    if (!item) return;
    onClose();
    item.run();
  };
  const onKeyDown = (e: KeyboardEvent<HTMLInputElement>) => {
    if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "k") {
      e.preventDefault();
      onClose();
    } else if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      if (items.length) setActive((current + (e.key === "ArrowDown" ? 1 : -1) + items.length) % items.length);
    } else if (e.key === "Enter") {
      e.preventDefault();
      choose(items[current]);
    }
  };
  const optionId = (i: number) => `${listId}-${i}`;
  const loading = searching && (tickets.isFetching || records.isFetching || experiments.isFetching);

  return (
    <>
      <div aria-hidden="true" className="fixed inset-0 z-50" onClick={onClose} />
      <Dialog label="Command palette" onClose={onClose} className="fixed top-[12vh] left-1/2 z-50 flex max-h-[70vh] w-[min(640px,92vw)] -translate-x-1/2 flex-col overflow-hidden rounded-xl border border-border bg-panel text-text shadow-2xl">
        <input
          role="combobox"
          aria-expanded="true"
          aria-controls={listId}
          aria-autocomplete="list"
          aria-activedescendant={items.length ? optionId(current) : undefined}
          aria-label="Go to a page, an object or an action"
          placeholder="Go to a page, a task, a record, an experiment, a chat… or type an id"
          value={query}
          onChange={(e) => setQuery(e.target.value)}
          onKeyDown={onKeyDown}
          className="w-full shrink-0 border-0 border-b border-border bg-transparent px-4 py-3 text-base placeholder:text-subtext"
        />
        <ul ref={listRef} id={listId} role="listbox" aria-label="Results" className="m-0 min-h-0 flex-1 list-none overflow-y-auto p-1.5">
          {items.map((item, i) => (
            <li
              key={item.key}
              id={optionId(i)}
              role="option"
              aria-selected={i === current}
              data-index={i}
              data-key={item.key}
              onMouseDown={(e) => e.preventDefault()}
              onMouseMove={() => setActive(i)}
              onClick={() => choose(item)}
              className={cx("flex cursor-default items-baseline gap-3 rounded-md px-3 py-1.5 text-sm", i === current && "bg-highlight")}
            >
              <span className="min-w-0 flex-1 truncate">{item.label}</span>
              {item.hint && <span className="shrink-0 truncate text-xs text-subtext">{item.hint}</span>}
            </li>
          ))}
          {items.length === 0 && <li role="presentation" className="px-3 py-2 text-sm text-subtext">{loading ? "Searching…" : "Nothing matches."}</li>}
        </ul>
        <p role="status" aria-live="polite" className="m-0 shrink-0 border-t border-border px-4 py-1.5 text-xs text-subtext">
          {loading ? "Searching…" : `${items.length} ${items.length === 1 ? "result" : "results"}`} · ↑ ↓ to move, Enter to open, Esc to close. It opens; it never approves or spends.
        </p>
      </Dialog>
    </>
  );
}

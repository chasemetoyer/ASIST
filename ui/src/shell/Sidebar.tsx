// The rail, grouped by work (U1.3; docs/U1-3-SHELL.md §2): Research, Agents and Record at the top;
// Workspace's projects scrolling in the middle; System above the footer. Each group is a labelled
// list under a small-caps heading; ⌘1–5 move the focus to a group. Every entry keeps its accessible
// name; Customize is now Skills (its route stays /customize). The header keeps the titlebar strip
// (the brand in a browser, the drag area in the window), and the groups add no background, so the
// rail stays transparent over the window's material.
import { useId, useState, type ReactNode } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Activity, BookOpenCheck, Bot, ChevronRight, FlaskConical, LayoutDashboard, ListTree, Cpu, Dna, FolderOpen, FolderPlus, Package, Pin, PinOff, Plus, Settings, SlidersHorizontal, SquareTerminal, Unplug, Wallet } from "lucide-react";
import { api, type Chat, type Project } from "../api";
import { chatPath, navigate, type Route } from "../router";
import { titlebarHandlers } from "../desktop";
import { cx } from "../ui";
import { Wordmark } from "../components/Identity";
import { SidebarIcon } from "../App";
import { PAGE_LABEL, TOP_PAGES, railEntryOf, type PageId, type RailGroup } from "./nav";
import { useUiState } from "./uiState";
import { isPinned, orderedGroups, readRailOrder, readRailPinned, togglePin, type Pin as RailPin } from "./layoutPrefs";
import { Resizer } from "./Resizer";
import { RAIL_MAX, RAIL_MIN } from "../App";
import { useCommand } from "./commands";
import { INPUT } from "../components/formClasses";
import { InlineError } from "../components/InlineError";

const ICONS: Record<PageId, ReactNode> = {
  overview: <LayoutDashboard size={16} />,
  memory: <BookOpenCheck size={16} />,
  experiments: <FlaskConical size={16} />,
  agents: <Bot size={16} />,
  tasks: <ListTree size={16} />,
  harness: <Dna size={16} />,
  activity: <Activity size={16} />,
  compute: <Cpu size={16} />,
  instances: <Cpu size={16} />,
  environment: <SquareTerminal size={16} />,
  providers: <Wallet size={16} />,
  settings: <Settings size={16} />,
  customize: <Package size={16} />,
};

// U2.1: 28 px tall (32 before), so the Overview's entry fits without the rail scrolling at 800 px (U1.3).
const ENTRY = "flex w-full items-center gap-2.5 rounded-md px-2.5 py-0.5 text-start text-base text-text";

export function Sidebar({ width, onResize, onResizeEnd, onToggle, onNewChat, route }: { width: number; onResize: (w: number) => void; onResizeEnd: (w: number) => void; onToggle: () => void; onNewChat: (projectId?: string) => void; route: Route }) {
  const projects = useQuery({ queryKey: ["projects"], queryFn: api.projects });
  const chats = useQuery({ queryKey: ["chats"], queryFn: api.chats });
  const runtime = useQuery({ queryKey: ["runtime"], queryFn: api.runtime, staleTime: Infinity });
  const [filter, setFilter] = useState<string | null>(null);
  const [collapsed, setCollapsed] = useState<Record<string, boolean>>({});
  const [creating, setCreating] = useState(false);
  const page = route.kind === "page" ? railEntryOf(route.page) : null;
  // The palette's New project opens this form.
  useCommand("new-project", () => setCreating(true));

  const visibleChats = (projectId: string) =>
    (chats.data ?? []).filter((c) => c.projectId === projectId && (!filter || c.title.toLowerCase().includes(filter.toLowerCase())));

  // U1.6 (batch 2): your pins and the groups' order, from the layout state. With neither, it's U1.3's rail.
  const { ui, save } = useUiState();
  const pins = readRailPinned(ui?.railPinned);
  const groups = orderedGroups(readRailOrder(ui?.railOrder));
  const togglePinned = (pin: RailPin) => save({ railPinned: togglePin(pins, pin) });

  const entry = (id: PageId) => {
    const pinned = isPinned(pins, { kind: "page", id });
    return (
      <li key={id} className="group/entry relative">
        <button type="button" aria-label={PAGE_LABEL[id]} aria-current={page === id ? "page" : undefined} onClick={() => navigate(`/${id}`)} className={cx(ENTRY, page === id ? "bg-highlight" : "hover:bg-surface")}>
          {ICONS[id]}
          <span className="truncate">{PAGE_LABEL[id]}</span>
        </button>
        {/* U1.6: pins it to the top; shown on hover and on keyboard focus, over the entry's end, in a box of
            its own so the entry stays the group's only button. */}
        <span className="absolute end-1 top-1/2 hidden -translate-y-1/2 group-focus-within/entry:inline-flex group-hover/entry:inline-flex">
          <button type="button" aria-label={`Pin ${PAGE_LABEL[id]}`} aria-pressed={pinned} data-tip={pinned ? "Unpin" : "Pin to the top"} data-tip-align="end" onClick={() => togglePinned({ kind: "page", id })} className="inline-flex size-6 items-center justify-center rounded text-subtext hover:bg-surface hover:text-text">
            {pinned ? <PinOff size={13} /> : <Pin size={13} />}
          </button>
        </span>
      </li>
    );
  };
  const entries = (g: RailGroup) => g.pages.map(entry);
  const projectNode = (project: Project) => (
    <ProjectNode
      key={project.id}
      project={project}
      chats={visibleChats(project.id)}
      collapsed={!!collapsed[project.id]}
      onToggle={() => setCollapsed((c) => ({ ...c, [project.id]: !c[project.id] }))}
      activeChat={route.kind === "chat" ? route.chatId : null}
      onNewChat={() => onNewChat(project.id)}
      pinned={isPinned(pins, { kind: "project", id: project.id })}
      onPin={() => togglePinned({ kind: "project", id: project.id })}
    />
  );
  // Workspace keeps the remaining height wherever it sits: the groups before it stack at the top, the
  // groups after it sit at the bottom behind a rule. A pinned page also stays in its group; a pinned
  // project moves up, out of Workspace's list. One that no longer exists is skipped.
  const at = groups.findIndex((g) => g.id === "workspace");
  const before = groups.slice(0, at);
  const workspace = groups[at];
  const after = groups.slice(at + 1);
  const pinnedPages = pins.flatMap((p) => (p.kind === "page" ? [p.id] : []));
  const pinnedProjects = pins.flatMap((p) => (p.kind === "project" ? (projects.data ?? []).filter((x) => x.id === p.id) : []));

  return (
    <aside className="relative flex min-h-0 shrink-0 flex-col border-e border-border bg-rail" style={{ width }}>
      <Resizer label="Resize the sidebar" edge="end" value={width} min={RAIL_MIN} max={RAIL_MAX} onResize={onResize} onResizeEnd={onResizeEnd} />
      <div {...titlebarHandlers()} className="flex h-12 shrink-0 items-center gap-2 border-b border-border px-3 mac-titlebar:h-titlebar mac-titlebar:border-b-0 mac-titlebar:ps-titlebar-lights">
        <span className="flex min-w-0 flex-1 items-center gap-2 px-1 mac-titlebar:hidden">
          {/* U1.5: the wordmark, letter-spaced small caps in the serif. */}
          <Wordmark className="truncate text-xl text-text" />
        </span>
        <span className="flex-1 mac-titlebar:block hidden" {...titlebarHandlers()} />
        <button type="button" aria-label="Hide sidebar" data-tip="Hide sidebar (⌘ B)" onClick={onToggle} className="inline-flex size-8 items-center justify-center rounded-md text-subtext hover:bg-surface hover:text-text">
          <SidebarIcon />
        </button>
      </div>
      {/* Workspace keeps at least 13rem for the projects; in a window under 800 px tall the rail scrolls instead. */}
      <nav id="rail" aria-label="Main" className="flex min-h-0 flex-1 flex-col overflow-y-auto">
        {/* U2.1: the Overview, the start page, above Pinned and the groups and in none of them; it needs no pin. */}
        <ul className="m-0 shrink-0 list-none px-2 pt-2">
          {TOP_PAGES.map((id) => (
            <li key={id}>
              <button type="button" aria-label={PAGE_LABEL[id]} aria-current={page === id ? "page" : undefined} onClick={() => navigate(`/${id}`)} className={cx(ENTRY, page === id ? "bg-highlight" : "hover:bg-surface")}>
                {ICONS[id]}
                <span className="truncate">{PAGE_LABEL[id]}</span>
              </button>
            </li>
          ))}
        </ul>
        {(pinnedPages.length > 0 || pinnedProjects.length > 0) && (
          <Group group={PINNED} className="shrink-0 px-2 pt-2">
            {pinnedPages.map(entry)}
            {pinnedProjects.map((project) => <li key={project.id}>{projectNode(project)}</li>)}
          </Group>
        )}
        {before.length > 0 && (
          <div className="flex shrink-0 flex-col gap-2 px-2 pt-2">
            {before.map((g) => <Group key={g.id} group={g}>{entries(g)}</Group>)}
          </div>
        )}
        <Group group={workspace} className="mt-2 flex min-h-52 flex-1 flex-col px-2">
          <li>
            {/* With a key hint the name comes from the content, whose hint is hidden: an aria-label that
                left out visible text would fail WCAG 2.5.3 (label in name). */}
            <button type="button" aria-keyshortcuts="Meta+N" onClick={() => onNewChat()} className={cx(ENTRY, "hover:bg-surface")}>
              <Plus size={16} />
              <span className="min-w-0 flex-1 truncate">New Chat</span>
              <span aria-hidden="true" className="font-mono text-xs text-subtext">⌘N</span>
            </button>
          </li>
          <li className="flex min-h-0 flex-1 flex-col">
            <div className="mt-1 flex items-center justify-between ps-2.5 pe-1.5">
              <span className="text-base text-subtext">Projects</span>
              <span className="flex items-center gap-0.5">
                <button type="button" aria-label="New project" data-tip="New project" onClick={() => setCreating(true)} className="inline-flex size-7 items-center justify-center rounded-md text-subtext hover:bg-surface hover:text-text">
                  <FolderPlus size={16} />
                </button>
                <button type="button" aria-label="Filter sessions" data-tip="Filter sessions" data-tip-align="end" onClick={() => setFilter(filter === null ? "" : null)} className={cx("inline-flex size-7 items-center justify-center rounded-md text-subtext hover:bg-surface hover:text-text", filter !== null && "bg-surface text-text")}>
                  <SlidersHorizontal size={16} />
                </button>
              </span>
            </div>
            {filter !== null && (
              <input autoFocus value={filter} onChange={(e) => setFilter(e.target.value)} placeholder="Filter chats…" className="mx-1.5 mt-2 h-8 rounded border border-border bg-background px-2 text-sm text-text" />
            )}
            {creating && <NewProjectForm onDone={() => setCreating(false)} />}
            <div className="mt-1 min-h-0 flex-1 overflow-y-auto pb-2">
              {(projects.data ?? []).filter((project) => !isPinned(pins, { kind: "project", id: project.id })).map(projectNode)}
            </div>
          </li>
        </Group>
        {after.map((g, i) => <Group key={g.id} group={g} className={cx("shrink-0 px-2 py-2", i === 0 && "border-t border-border")}>{entries(g)}</Group>)}
      </nav>
      {/* U1.3: one line, to leave the projects their room. */}
      <div className="flex shrink-0 items-center gap-2 border-t border-border px-3 py-1.5 text-sm">
        <Unplug size={14} className="text-subtext" aria-hidden="true" />
        <span>Local</span>
        <span aria-hidden="true" className="text-subtext">·</span>
        {/* U1.5: the name and its version, linking to About, Settings' last section. */}
        <a href="/settings?section=about" data-about-link onClick={(e) => { e.preventDefault(); navigate("/settings?section=about"); }} className="min-w-0 truncate text-subtext hover:text-text hover:underline">
          A.S.I.S.T. <span className="font-mono">{runtime.data?.version ?? ""}</span>
        </a>
      </div>
    </aside>
  );
}

/** U1.6: the group your pins go in, first, with no ⌘ number of its own. */
const PINNED = { n: 0, label: "Pinned" };

/** A group: its small-caps heading and its entries. */
function Group({ group, className, children }: { group: { n: number; label: string }; className?: string; children: ReactNode }) {
  const id = useId();
  return (
    <div role="group" aria-labelledby={id} data-rail-group={group.n} className={className}>
      <h2 id={id} className="m-0 px-2.5 pb-0.5 text-sm font-medium tracking-[0.06em] text-subtext [font-variant-caps:all-small-caps]">{group.label}</h2>
      <ul className="m-0 flex min-h-0 flex-1 list-none flex-col gap-0.5 p-0">{children}</ul>
    </div>
  );
}

function ProjectNode({ project, chats, collapsed, onToggle, activeChat, onNewChat, pinned, onPin }: {
  project: Project; chats: Chat[]; collapsed: boolean; onToggle: () => void; activeChat: string | null; onNewChat: () => void; pinned: boolean; onPin: () => void;
}) {
  return (
    <div className="group/project">
      <div className="flex items-center rounded-md pe-1 hover:bg-surface">
        <button type="button" aria-expanded={!collapsed} aria-label={project.name} onClick={onToggle} className="flex min-w-0 flex-1 items-center gap-2 px-2.5 py-1.5 text-start text-base">
          {collapsed ? <ChevronRight size={16} className="text-subtext" /> : <FolderOpen size={16} className="text-subtext" />}
          <span className="truncate">{project.name}</span>
        </button>
        {/* U1.3 (SH-45): shown on keyboard focus too, not only on hover, so the keyboard reaches it. */}
        <button type="button" aria-label={`New Chat · ${project.name}`} data-tip="New chat" data-tip-align="end" onClick={onNewChat} className="invisible inline-flex size-6 items-center justify-center rounded text-subtext group-focus-within/project:visible group-hover/project:visible hover:text-text">
          <Plus size={14} />
        </button>
        {/* U1.6: pins it to the top, with its chats; shown on hover and on keyboard focus, after its "+" (U1.3's keyboard path). */}
        <button type="button" aria-label={`Pin ${project.name}`} aria-pressed={pinned} data-tip={pinned ? "Unpin" : "Pin to the top"} data-tip-align="end" onClick={onPin} className="hidden size-6 items-center justify-center rounded text-subtext group-focus-within/project:inline-flex group-hover/project:inline-flex hover:text-text">
          {pinned ? <PinOff size={14} /> : <Pin size={14} />}
        </button>
      </div>
      {!collapsed &&
        chats.map((chat) => (
          <button
            key={chat.id}
            type="button"
            aria-label={`${chat.title} · ${chat.harness}${chat.model ? ` · ${chat.model}` : ""}`}
            aria-current={chat.id === activeChat ? "page" : undefined}
            onClick={() => navigate(chatPath(chat.projectId, chat.id))}
            className={cx("ms-5 flex w-[calc(100%-1.25rem)] items-center gap-2 rounded-md px-2.5 py-1.5 text-start text-base", chat.id === activeChat ? "bg-highlight" : "hover:bg-surface")}
          >
            <span className="min-w-0 flex-1 truncate">{chat.title}</span>
            {chat.unread && <span className="size-2 shrink-0 rounded-full bg-blue" aria-label="unread" />}
          </button>
        ))}
    </div>
  );
}

function NewProjectForm({ onDone }: { onDone: () => void }) {
  const client = useQueryClient();
  const [name, setName] = useState("");
  const [path, setPath] = useState("");
  const create = useMutation({
    mutationFn: () => api.createProject(name, path || undefined),
    onSuccess: async (project) => {
      await client.invalidateQueries({ queryKey: ["projects"] });
      const chat = await api.createChat(project.id);
      await client.invalidateQueries({ queryKey: ["chats"] });
      navigate(chatPath(project.id, chat.id));
      onDone();
    },
  });
  return (
    <form
      className="mx-1.5 mt-2 flex flex-col gap-2 rounded-md border border-border bg-background p-2.5"
      onSubmit={(e) => {
        e.preventDefault();
        if (name.trim()) create.mutate();
      }}
    >
      <input autoFocus aria-label="Project name" value={name} onChange={(e) => setName(e.target.value)} placeholder="Project name" className={INPUT} />
      <input aria-label="Folder (optional)" value={path} onChange={(e) => setPath(e.target.value)} placeholder="Folder (optional, e.g. ~/research/x)" className={cx(INPUT, "font-mono")} />
      <InlineError small error={create.error} />
      <div className="flex justify-end gap-1.5">
        <button type="button" onClick={onDone} className="rounded px-2 py-1 text-sm text-subtext hover:bg-surface">Cancel</button>
        <button type="submit" disabled={!name.trim() || create.isPending} className="rounded bg-primary px-2.5 py-1 text-sm text-primary-fg disabled:opacity-50">Create</button>
      </div>
    </form>
  );
}

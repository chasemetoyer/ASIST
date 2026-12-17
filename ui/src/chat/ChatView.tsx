import { Monogram } from "../components/Identity";
import { Drawing } from "../components/Drawings";
import { Dialog } from "../components/Dialog";
import { Suspense, useEffect, useMemo, useRef, useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Box, ChevronDown, ChevronRight, Copy, CornerDownLeft, FlaskConical, FolderOpen, Loader2, Microscope, Search, Square, SquareTerminal } from "lucide-react";
import { api, presence, type Approval, type Chat, type Harness, type Message } from "../api";
import { chatPath, navigate, withPane, type PaneView } from "../router";
import { titlebarHandlers } from "../desktop";
import { cx, IconButton } from "../ui";
import { SidebarIcon } from "../App";
import { Trail } from "../shell/Breadcrumbs";
import { terminalKey, toggleTerminal, useDock } from "../shell/dockState";
import { ApprovalCard } from "../components/ApprovalCard";
import { InlineError } from "../components/InlineError";
import { Marked } from "../components/Mark";

// U1.7: the markdown renderer loads with the first reply that needs it (docs/U1-7-PERFORMANCE.md §3.1); until
// then a reply shows as its plain text.
import { Markdown } from "../lazyParts";

const TOOLBAR: { view: PaneView; label: string; shortcut: string; key: string; icon: React.ReactNode }[] = [
  { view: "files", label: "Files", shortcut: "⇧ ⌘ F", key: "f", icon: <FolderOpen size={18} /> },
  { view: "artifacts", label: "Artifacts", shortcut: "⇧ ⌘ A", key: "a", icon: <Box size={18} /> },
  { view: "experiments", label: "Experiments", shortcut: "⇧ ⌘ E", key: "e", icon: <FlaskConical size={18} /> },
  { view: "research", label: "Research", shortcut: "⇧ ⌘ D", key: "d", icon: <Microscope size={18} /> },
  { view: "terminal", label: "Terminal", shortcut: "⇧ ⌘ T", key: "t", icon: <SquareTerminal size={18} /> },
];

export function ChatView({ projectId, chatId, pane, sidebarOpen, onToggleSidebar, pathname }: {
  projectId: string; chatId: string | null; pane: PaneView | null; sidebarOpen: boolean; onToggleSidebar: () => void; pathname: string;
}) {
  const projects = useQuery({ queryKey: ["projects"], queryFn: api.projects });
  const chats = useQuery({ queryKey: ["chats"], queryFn: api.chats });
  const project = projects.data?.find((p) => p.id === projectId);
  const chat = chats.data?.find((c) => c.id === chatId) ?? null;

  // A project route opens its newest chat.
  useEffect(() => {
    if (chatId || !chats.data) return;
    const newest = chats.data.filter((c) => c.projectId === projectId).sort((a, b) => b.updatedAt - a.updatedAt)[0];
    if (newest) navigate(withPane(chatPath(projectId, newest.id), pane), true);
  }, [chatId, chats.data, projectId, pane]);

  // The toolbar's shortcuts are the shell's (U1.3): they no longer fire while you type.
  const togglePane = (view: PaneView) => navigate(withPane(pathname, pane === view ? null : view));
  // The terminal is the dock's (U1.3): its button shows whether this project's terminal is showing.
  const dock = useDock();
  const terminalShown = dock.active === terminalKey(projectId);

  return (
    <section className="flex min-w-[380px] flex-1 flex-col bg-background">
      <header {...titlebarHandlers()} className={cx("flex h-12 shrink-0 items-center gap-3 px-4 mac-titlebar:h-titlebar", !sidebarOpen && "ps-3 mac-titlebar:ps-titlebar-lights")}>
        {!sidebarOpen && <IconButton label="Show sidebar" tip="Show sidebar (⌘ B)" onClick={onToggleSidebar}><SidebarIcon /></IconButton>}
        {/* U1.3: the breadcrumb, Workspace › project › chat; the chat's title stays the page's h1. */}
        <Trail steps={[{ label: "Workspace" }, ...(project ? [{ label: project.name }] : [])]} last={<h1 className="m-0 inline truncate text-base font-semibold text-text">{chat?.title ?? "No chat selected"}</h1>} />
        {chat?.profileId && <ProfileChip chat={chat} />}
        <div className="flex-1 self-stretch" {...titlebarHandlers()} />
        <nav aria-label="Workspace" className="flex items-center gap-1">
          {TOOLBAR.map((t) => (
            <IconButton key={t.view} label={t.label} tip={`${t.label} (${t.shortcut})`} pressed={t.view === "terminal" ? terminalShown : pane === t.view} onClick={() => (t.view === "terminal" ? toggleTerminal(projectId) : togglePane(t.view))} tipAlign={t.view === "terminal" ? "end" : undefined}>
              {t.icon}
            </IconButton>
          ))}
        </nav>
      </header>
      {chat ? <Conversation chat={chat} /> : <div className="flex flex-1 items-center justify-center text-subtext">Create a chat from the sidebar.</div>}
    </section>
  );
}

/** A profile's chat: the profile, and the harness version pinned at its first turn. */
function ProfileChip({ chat }: { chat: Chat }) {
  const profiles = useQuery({ queryKey: ["profiles"], queryFn: api.profiles, staleTime: 60_000 });
  const names = useVersionNames(true);
  const profile = profiles.data?.find((p) => p.id === chat.profileId);
  const version = chat.harnessVersionId ? names.get(chat.harnessVersionId) ?? chat.harnessVersionId.slice(0, 11) : "pinned at the first turn";
  return (
    <span className="inline-flex max-w-[45%] min-w-0 shrink items-center gap-1.5 rounded-md border border-border px-2.5 py-0.5 text-sm text-subtext" title="The harness this chat runs; adoption never changes it">
      <Monogram name={profile?.name ?? chat.profileId ?? "?"} className="size-5" />
      <span className="truncate">{profile?.name ?? chat.profileId} · {version}</span>
    </span>
  );
}

function useVersionNames(enabled: boolean) {
  const versions = useQuery({ queryKey: ["harness-versions"], queryFn: api.harnessVersions, enabled, staleTime: 30_000 });
  return useMemo(() => new Map((versions.data ?? []).map((v) => [v.id, v.name])), [versions.data]);
}

function Conversation({ chat }: { chat: Chat }) {
  const { id: chatId, harness, model } = chat;
  const messages = useQuery({ queryKey: ["messages", chatId], queryFn: () => api.messages(chatId) });
  const names = useVersionNames(!!chat.profileId);
  const scroller = useRef<HTMLDivElement>(null);
  const lastContent = messages.data?.at(-1)?.content;
  useEffect(() => {
    scroller.current?.scrollTo({ top: scroller.current.scrollHeight });
  }, [messages.data?.length, lastContent]);
  const busy = messages.data?.some((m) => m.status === "streaming") ?? false;
  return (
    <>
      <div ref={scroller} role="region" aria-label="Conversation" className="min-h-0 flex-1 overflow-y-auto">
        <div className="mx-auto flex w-full max-w-[760px] flex-col gap-6 px-6 pt-4 pb-8">
          {messages.data?.length === 0 && (
            <div className="mt-10 flex flex-col items-center gap-2 text-subtext" data-state-kind="empty">
              <Drawing name="chat" />
              <p className="m-0">Ask a research question to start.</p>
            </div>
          )}
          {messages.data?.map((m) => <MessageView key={m.id} message={m} version={m.harnessVersionId ? names.get(m.harnessVersionId) ?? m.harnessVersionId : null} />)}
        </div>
      </div>
      <Composer chatId={chatId} harness={harness} model={model} busy={busy} profileId={chat.profileId ?? null} />
    </>
  );
}

function MessageView({ message, version }: { message: Message; version: string | null }) {
  const time = new Date(message.createdAt).toLocaleTimeString([], { hour: "numeric", minute: "2-digit" });
  if (message.role === "user") {
    return (
      <div className="group/msg flex flex-col items-end gap-1">
        <div className="reading max-w-[85%] rounded-2xl bg-surface px-4 py-2.5 whitespace-pre-wrap" data-message="user">{message.content}</div>
        <div className="flex items-center gap-2 text-xs text-muted opacity-0 group-hover/msg:opacity-100">
          <time className="font-mono tabular-nums">{time}</time>
          <button type="button" aria-label="Copy" onClick={() => navigator.clipboard?.writeText(message.content)} className="hover:text-text"><Copy size={12} /></button>
        </div>
      </div>
    );
  }
  return (
    <div className="group/msg">
      <div className="md reading text-text" data-message="assistant">
        {message.content ? (
          <Suspense fallback={<p data-code-loading className="whitespace-pre-wrap">{message.content}</p>}>
            <Markdown>{message.content}</Markdown>
          </Suspense>
        ) : null}
        {message.status === "streaming" && (
          <span className="inline-flex items-center gap-1.5 text-sm text-subtext"><Loader2 size={14} className="animate-spin" /> Working…</span>
        )}
      </div>
      {message.status === "interrupted" && <p className="m-0 text-sm"><Marked tone="warn">This reply was interrupted when MROS stopped.</Marked></p>}
      {version && <p className="m-0 mt-1 text-xs text-muted">Harness: {version}</p>}
      <div className="mt-1 flex items-center gap-2 text-xs text-muted opacity-0 group-hover/msg:opacity-100">
        <time className="font-mono tabular-nums">{time}</time>
        <button type="button" aria-label="Copy response" onClick={() => navigator.clipboard?.writeText(message.content)} className="hover:text-text"><Copy size={12} /></button>
      </div>
    </div>
  );
}

function harnessLabel(h: Harness | undefined, model: string | null) {
  if (!h) return model ?? "Choose a harness";
  return model ? `${h.name} · ${model}` : h.name;
}

function Composer({ chatId, harness, model, busy, profileId }: { chatId: string; harness: string; model: string | null; busy: boolean; profileId: string | null }) {
  const client = useQueryClient();
  const harnesses = useQuery({ queryKey: ["harnesses"], queryFn: api.harnesses, staleTime: 60_000 });
  const current = harnesses.data?.find((h) => h.id === harness);
  const [draft, setDraft] = useState("");
  const [picker, setPicker] = useState(false);
  // A profile's chat runs inside MROS's sandbox, where it reaches models only through the
  // metered gateway: every turn asks for an approval of its own first.
  const [approval, setApproval] = useState<Approval | null>(null);
  const send = useMutation({
    mutationFn: (approvalId?: string) => api.send(chatId, draft, approvalId),
    onSuccess: ({ user, assistant }) => {
      setDraft("");
      setApproval(null);
      client.setQueryData<Message[]>(["messages", chatId], (old) => {
        const list = old ?? [];
        return [...list.filter((m) => m.id !== user.id && m.id !== assistant.id), user, assistant];
      });
    },
  });
  const ask = useMutation({
    mutationFn: () => api.requestApproval({ kind: "agent-turn", profileId, provider: "meta", model: "muse-spark-1.3", budgetUsd: 0.25 }),
    onSuccess: setApproval,
  });
  const approveAndSend = useMutation({
    mutationFn: async (a: Approval) => {
      await api.approve(a.id);
      await send.mutateAsync(a.id);
    },
  });
  // CH-31 (U1.4): Cancel denies the turn's card and says so when that fails, keeping the card.
  const cancel = useMutation({ mutationFn: (a: Approval) => api.deny(a.id), onSuccess: () => setApproval(null) });
  // CH-38 (U1.4): a Stop that fails says so, until you send your next message.
  const stop = useMutation({ mutationFn: () => api.cancelTurn(chatId) });
  const failed = send.error ?? ask.error ?? approveAndSend.error ?? cancel.error ?? stop.error;
  const submit = () => {
    stop.reset();
    if (profileId) ask.mutate();
    else send.mutate(undefined);
  };
  const unavailable = harnesses.data && (!current || !current.installed);
  const canSend = draft.trim().length > 0 && !busy && !send.isPending && !unavailable;

  return (
    <div className="mx-auto w-full max-w-[800px] shrink-0 px-4 pb-4">
      <div className="relative rounded-2xl border border-border bg-background">
        {unavailable && (
          <div className="border-b border-border px-4 py-3 text-sm text-subtext">
            <Marked tone="warn" className="font-medium text-text">{current?.name ?? harness} is unavailable.</Marked> Install it, or choose another harness in the model picker.
          </div>
        )}
        {failed && <div className="border-b border-border px-4 py-2"><InlineError error={failed} /></div>}
        {approval && (
          <div className="border-b border-border px-3 py-3">
            {/* The shared approval card (U1.4, §4): Approve approves, then sends the turn, as before; its
                Cancel denies the card and doesn't need you at the window, as before. */}
            <ApprovalCard
              approval={approval} presence={presence} approveLabel={<>Approve ${approval.maxUsd.toFixed(2)} and send</>} declineLabel="Cancel"
              onApprove={() => approveAndSend.mutate(approval)} onDecline={() => cancel.mutate(approval)}
              declineNeedsPresence={false} approving={approveAndSend.isPending} declining={cancel.isPending} data-turn-card={approval.id}
            />
          </div>
        )}
        <textarea
          aria-label="Message"
          rows={2}
          value={draft}
          placeholder={busy ? "The agent is working…" : `Message ${current?.name ?? "the agent"}`}
          onChange={(e) => setDraft(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter" && !e.shiftKey) {
              e.preventDefault();
              if (canSend) submit();
            }
          }}
          className="block w-full resize-none bg-transparent px-4 pt-3 pb-1 text-base leading-relaxed placeholder:text-muted"
        />
        <div className="flex items-center gap-1 px-2 pb-2">
          {profileId && (
            <span className="ms-1 text-xs text-subtext" title="A profile's chat runs inside MROS's sandbox and reaches models only through the MROS gateway: each turn runs on Muse Spark 1.3, metered, up to $0.25, after you approve it">
              Metered (Spark 1.3), in MROS's sandbox
            </span>
          )}
          <div className="flex-1" />
          {profileId ? (
            <span className="inline-flex h-8 items-center px-2 text-sm text-subtext" title="A profile's chat runs its harness on OpenCode">{harnessLabel(current, model)}</span>
          ) : (
            <button type="button" aria-haspopup="dialog" aria-label={`Harness and model for this chat: ${harnessLabel(current, model)}`} onClick={() => setPicker((p) => !p)} className="inline-flex h-8 items-center gap-1.5 rounded-md px-2 text-sm text-text hover:bg-surface">
              {harnessLabel(current, model)} <ChevronDown size={14} className="text-subtext" />
            </button>
          )}
          {busy ? (
            <button type="button" aria-label="Stop" data-tip="Stop the agent" data-tip-align="end" onClick={() => stop.mutate()} className="ms-1 inline-flex size-9 items-center justify-center rounded-lg bg-primary text-primary-fg">
              <Square size={14} fill="currentColor" />
            </button>
          ) : (
            <button type="button" aria-label="Send" disabled={!canSend || !!approval} onClick={submit} className="ms-1 inline-flex size-9 items-center justify-center rounded-lg bg-primary text-primary-fg disabled:opacity-40">
              {send.isPending ? <Loader2 size={16} className="animate-spin" /> : <CornerDownLeft size={17} />}
            </button>
          )}
        </div>
        {picker && <ModelPicker chatId={chatId} harnesses={harnesses.data ?? []} current={harness} onClose={() => setPicker(false)} />}
      </div>
    </div>
  );
}

function ModelPicker({ chatId, harnesses, current, onClose }: { chatId: string; harnesses: Harness[]; current: string; onClose: () => void }) {
  const client = useQueryClient();
  const [query, setQuery] = useState("");
  const [error, setError] = useState<unknown>(null);
  const shown = useMemo(() => harnesses.filter((h) => h.name.toLowerCase().includes(query.toLowerCase())), [harnesses, query]);
  // CH-41 (U1.4): a change that fails says so, and the picker stays open.
  const choose = async (harness: string, model: string | null) => {
    try {
      setError(null);
      await api.updateChat(chatId, { harness, model });
      await client.invalidateQueries({ queryKey: ["chats"] });
      onClose();
    } catch (e) {
      setError(e);
    }
  };
  return (
    // The shared dialog (U1.2): focus stays inside, Esc closes it, and focus returns to the picker's button.
    <Dialog label="Choose harness and model" onClose={onClose} className="absolute right-12 bottom-12 z-40 w-[340px] overflow-hidden rounded-xl border border-border bg-background shadow-2xl">
      <div className="flex items-center gap-2 border-b border-border px-3 py-2.5">
        <Search size={15} className="text-subtext" />
        <input
          autoFocus
          value={query}
          onChange={(e) => setQuery(e.target.value)}
          onKeyDown={(e) => {
            // A typed model ID applies to the current harness. (Esc is the dialog's.)
            if (e.key === "Enter" && query.trim() && shown.length === 0) void choose(current, query.trim());
          }}
          placeholder="Search or enter model ID…"
          className="min-w-0 flex-1 bg-transparent text-sm placeholder:text-muted"
        />
      </div>
      <InlineError small error={error} className="px-3 pt-2" />
      <ul className="m-0 max-h-72 list-none overflow-y-auto p-1.5">
        {shown.map((h) => (
          <li key={h.id}>
            <button type="button" onClick={() => void choose(h.id, null)} className={cx("flex w-full items-center gap-2 rounded-md px-2.5 py-2 text-start text-sm hover:bg-surface", h.id === current && "bg-surface")}>
              <span className="flex-1 truncate">{h.name}</span>
              {h.installed ? <span className="text-xs text-subtext">{h.version ?? "installed"}</span> : <Marked tone="warn" className="text-xs">Not installed</Marked>}
              <ChevronRight size={14} className="text-subtext" />
            </button>
          </li>
        ))}
      </ul>
    </Dialog>
  );
}

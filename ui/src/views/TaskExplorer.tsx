// I1.5: the Task Explorer (docs/I1-PLAN.md § I1.5): every ticket, filtered and paged, or one
// objective's tree; and each ticket's inspector, its "why" first. Plain styling: U1 restyles it.
import { useEffect, useRef, useState } from "react";
import { useCommand } from "../shell/commands";
import { InspectorColumn, useInspectorLayout } from "../shell/InspectorColumn";
import { cx } from "../cx";
import { useInspectedTitle } from "../shell/inspected";
import { useUrlParams } from "../shell/openParam";
import { AsYouLeftIt, useRememberedFilters } from "../shell/rememberedFilters";
import type { FilterRules } from "../shell/viewPrefs";
import { FactsLine } from "../components/FactsLine";
import { StateChip } from "../components/StateChip";
import { EmptyState, ErrorState, LoadingState } from "../components/States";
import { Button } from "../ui";
import { FIELD, INPUT, SELECT, dateInput } from "../components/formClasses";
import { useQuery } from "@tanstack/react-query";
import { api, relativeTime } from "../api";
import { usePaged } from "../data/paged";
import { StateLine } from "../components/StateLine";
import { tasksStateLine } from "./stateLines";
import { VirtualList } from "../data/VirtualList";
import { useRowHeight } from "../appearanceDom";
import { ticketStatusLabel } from "../tickets";
import { factChips } from "./timeline";
import { DETAIL_CAP, inspectorOrder, listQuery, proposerWords, recordSize, titleReported, treeRows, whyLines, type HistoryRow, type TicketRow } from "./tasks";

const PAGE = 100;
// Two compact lines (Design A; U1.4, as Activity).
// U1.6: the row's compact base; the height drawn follows density and text size (useRowHeight).
const ROW = 44;
const STATUSES = ["queued", "running", "waiting", "blocked", "paused", "done", "failed", "cancelled"];
const NONE = { status: "", profile: "", objective: "", runtime: "", q: "", since: "", until: "", sort: "created" };
// U1.6: what each filter takes, when your saved filters are read back.
const RULES: FilterRules<typeof NONE> = { status: ["", ...STATUSES], profile: "text", objective: "text", runtime: "text", q: "text", since: "date", until: "date", sort: ["created", "updated"] };

function useHeight<T extends HTMLElement>(): [React.RefObject<T | null>, number, number] {
  const ref = useRef<T>(null);
  // U1.6: the box's own height too, which a bottom inspector shares with it.
  const [h, setH] = useState(400);
  useEffect(() => {
    if (!ref.current) return;
    const o = new ResizeObserver(([e]) => setH(Math.floor(e.contentRect.height)));
    o.observe(ref.current);
    return () => o.disconnect();
  }, []);
  return [ref, Math.max(200, h), h];
}

export default function TaskExplorer() {
  const rowHeight = useRowHeight(ROW, "list");
  // U1.6: your filters, remembered; the list waits for them (`settled`). The sort is kept with them.
  const remembered = useRememberedFilters("tasks", NONE, RULES, ["sort"]);
  const { draft, setDraft, filters } = remembered;
  const [mode, setMode] = useState<"list" | "tree">("list");
  const [open, setOpen] = useState<string | null>(null);
  useCommand("close-inspector", () => setOpen(null), open !== null);
  // ?open=<id> opens a ticket and leaves your filters alone; ?status= filters the list (U1.4: Needs you's
  // blocked tickets). U1.6: a link's filters are applied as they are, in place of yours, and saved.
  useUrlParams({
    open: setOpen,
    status: (s) => {
      if (STATUSES.includes(s)) remembered.apply({ ...NONE, status: s });
    },
  });
  const [box, height, boxHeight] = useHeight<HTMLDivElement>();
  // U1.6: the inspector beside the list, or under it when there's room.
  const layout = useInspectorLayout(!!open, boxHeight, rowHeight);
  const q = listQuery(filters);
  const paged = usePaged<TicketRow>(["tickets", "all", q], async (cursor) => {
    const r = await api.ticketsAll({ ...q, ...(cursor ? { cursor } : {}), limit: String(PAGE) });
    return { items: r.tickets, next: r.next };
  }, mode === "list" && remembered.settled);
  const tree = useQuery({ queryKey: ["ticket", filters.objective.trim()], queryFn: () => api.ticket(filters.objective.trim()), enabled: mode === "tree" && remembered.settled && !!filters.objective.trim() });
  const field = (k: keyof typeof NONE, label: string, extra: Partial<React.InputHTMLAttributes<HTMLInputElement>> = {}) => (
    <label className={FIELD}>{label}<input value={draft[k]} onChange={(e) => setDraft({ ...draft, [k]: e.target.value })} className={INPUT} {...extra} /></label>
  );
  return (
    <div className={cx("flex min-h-0 min-w-0 flex-1", layout.bottom && "flex-col")}>
      <section aria-labelledby="tasks-title" className="flex min-h-0 min-w-0 flex-1 flex-col px-6 pt-6">
        <div className="flex items-center gap-3">
          <h1 id="tasks-title" className="m-0 text-xl font-semibold">Tasks</h1>
          <div role="group" aria-label="View" className="flex gap-1 text-sm">
            {(["list", "tree"] as const).map((m) => <button key={m} type="button" aria-pressed={mode === m} onClick={() => setMode(m)} className={`h-7 rounded border px-2.5 ${mode === m ? "border-text bg-highlight" : "border-border hover:bg-surface"}`}>{m === "list" ? "List" : "Tree"}</button>)}
          </div>
        </div>
        <p className="mt-1 mb-1 text-sm text-subtext">Every ticket, yours and your agents' follow-ups. Open one to see why it is where it is.</p>
        {/* U2.7 (docs/U2-7-CONSISTENCY.md §2): its line of state, the tickets it lists. */}
        {mode === "list" ? (
          <StateLine className="mt-0 mb-4 min-h-6">{remembered.settled && !paged.isLoading && !paged.isError ? tasksStateLine({ statuses: paged.items.map((t) => t.status), more: !!paged.hasNextPage, total: null, filtered: (Object.keys(NONE) as (keyof typeof NONE)[]).some((k) => k !== "sort" && filters[k] !== NONE[k]) }) : <span className="text-subtext">Reading the tickets…</span>}</StateLine>
        ) : <div className="mb-3" />}
        <form onSubmit={(e) => { e.preventDefault(); remembered.apply(draft); }} aria-label="Filter the tasks" className="mb-4 flex flex-wrap items-end gap-x-3 gap-y-2 border-b border-border-variant pb-4 text-sm">
          <label className={FIELD}>Status
            <select value={draft.status} onChange={(e) => setDraft({ ...draft, status: e.target.value })} className={SELECT}>
              <option value="">Any</option>
              {STATUSES.map((x) => <option key={x} value={x}>{ticketStatusLabel(x)}</option>)}
            </select>
          </label>
          {field("objective", "Objective", { placeholder: "tk_…", className: `${INPUT} w-44 font-mono` })}
          {field("profile", "Profile")}
          {field("runtime", "Runtime")}
          {field("q", "Search titles and objectives")}
          {field("since", "Created since", { type: "datetime-local", className: dateInput(draft.since) })}
          {field("until", "Created until", { type: "datetime-local", className: dateInput(draft.until) })}
          <label className={FIELD}>Sort
            <select value={draft.sort} onChange={(e) => setDraft({ ...draft, sort: e.target.value })} className={SELECT}>
              <option value="created">Newest created</option>
              <option value="updated">Newest status</option>
            </select>
          </label>
          <Button type="submit">Apply</Button>
          <Button onClick={remembered.clear}>Clear</Button>
          <AsYouLeftIt restored={remembered.restored} onClear={remembered.clear} className="basis-full" />
        </form>
        <div ref={box} className="min-h-0 flex-1">
          {mode === "tree" ? (
            !filters.objective.trim() ? <EmptyState>Give an objective (its root ticket's id) to see its tree.</EmptyState>
            : tree.isError ? <Failed error={tree.error} retry={() => void tree.refetch()} />
            : !tree.data ? <LoadingState>Loading its tree…</LoadingState>
            : (
              <ul aria-label="The objective's tickets, as a tree" className="m-0 list-none overflow-y-auto p-0" style={{ maxHeight: height }}>
                {treeRows(tree.data.tree as unknown as TicketRow[]).map(({ row, depth }) => (
                  <li key={row.ticket.id} style={{ paddingInlineStart: depth * 20 }}><Row t={row} open={open === row.ticket.id} onOpen={() => setOpen(row.ticket.id)} /></li>
                ))}
              </ul>
            )
          ) : !remembered.settled ? <LoadingState>Loading the tasks…</LoadingState>
          : paged.isError ? <Failed error={paged.error} retry={() => void paged.refetch()} />
          : paged.isLoading ? <LoadingState>Loading the tasks…</LoadingState>
          : paged.items.length === 0 ? (
            <EmptyState drawing={Object.keys(q).length ? undefined : "tasks"}>{Object.keys(q).length ? "No tasks match these filters." : "No tasks yet. Start an objective from the Agent Control Center."}</EmptyState>
          ) : (
            <VirtualList items={paged.items} rowHeight={rowHeight} height={height} label="Tasks" keyOf={(t) => t.ticket.id} onEnd={paged.more} render={(t) => <Row t={t} open={open === t.ticket.id} onOpen={() => setOpen(t.ticket.id)} />} />
          )}
        </div>
      </section>
      {open && layout.ready && <InspectorColumn layout={layout}><Inspector id={open} onOpen={setOpen} onClose={() => setOpen(null)} /></InspectorColumn>}
    </div>
  );
}

/** A failed read: the shared error state (the message after a hue mark), and Retry. */
function Failed({ error, retry }: { error: unknown; retry: () => void }) {
  return (
    <div className="py-4">
      <ErrorState error={error} />
      <Button onClick={retry} className="mt-2">Retry</Button>
    </div>
  );
}

function Row({ t, open, onOpen }: { t: TicketRow; open: boolean; onOpen: () => void }) {
  const reported = titleReported(t);
  return (
    <button type="button" onClick={onOpen} aria-pressed={open} data-ticket={t.ticket.id} data-status={t.status ?? ""}
      className={`block h-full w-full border-b border-l-2 border-b-border-variant ps-2 pe-1 py-1 text-start ${open ? "border-l-text bg-highlight" : "border-l-transparent hover:bg-surface"}`}>
      <div className="flex items-baseline gap-2">
        <StateChip status={t.status ?? ""} label={ticketStatusLabel(t.status)} className="shrink-0 text-xs font-semibold" />
        <span className="truncate text-sm text-text">{t.ticket.title}</span>
        {reported && <span data-fact="reported" className="shrink-0 text-xs text-subtext">· An agent's title</span>}
        {!t.verified && <span className="shrink-0 text-xs text-text">· Changed outside MROS</span>}
      </div>
      <div className="truncate text-xs text-subtext">
        {t.reason ? `${t.reason} · ` : ""}{t.ticket.profileId ?? "no profile"} · {t.ticket.runtime} · objective <span className="font-mono">{t.ticket.rootId}</span> · <span className="font-mono tabular-nums">{relativeTime(t.statusAt ?? t.ticket.createdAt)}</span>
      </div>
    </button>
  );
}

/** Any value, shown as text: a section's fields, none left out. */
function Value({ v, label = "Its value" }: { v: unknown; label?: string }) {
  if (v === null || v === undefined) return <span className="text-subtext">none</span>;
  // Scrollable, so reachable by keyboard too, and named.
  if (typeof v === "object") return <pre tabIndex={0} aria-label={label} className="m-0 max-h-48 overflow-auto rounded bg-surface p-2 font-mono text-xs whitespace-pre-wrap">{JSON.stringify(v, null, 2)}</pre>;
  return <span className="break-all font-mono text-xs">{String(v)}</span>;
}

function Inspector({ id, onOpen, onClose }: { id: string; onOpen: (id: string) => void; onClose: () => void }) {
  const d = useQuery({ queryKey: ["ticket", id], queryFn: () => api.ticket(id) });
  const detail = d.data as unknown as Record<string, unknown> | undefined;
  const view = detail?.ticket as TicketRow | undefined;
  useInspectedTitle(view?.ticket.title ?? id);
  return (
    <aside aria-label="Ticket inspector" data-inspector className="flex min-w-0 flex-1 flex-col overflow-y-auto border-l border-border p-4 text-sm">
      <div className="flex items-start justify-between gap-2">
        <h2 className="m-0 text-base font-semibold">{view?.ticket.title ?? id}</h2>
        <button type="button" onClick={onClose} className="h-7 rounded border border-border px-2 text-xs hover:bg-surface">Close</button>
      </div>
      {d.isError && <Failed error={d.error} retry={() => void d.refetch()} />}
      {view && (
        <>
          <p className="mt-1 mb-0" data-status-line>
            <StateChip status={view.status ?? ""} label={ticketStatusLabel(view.status)} className="font-semibold" />
            {view.reason && <>: <span data-testid="ticket-cause">{view.reason}</span></>}
            {view.facts?.fields?.reason && <span className="text-subtext"> ({view.facts.fields.reason.origin === "agent" ? "the agent's words" : view.facts.fields.reason.origin === "you" ? "your words" : "MROS's words"})</span>}
          </p>
          <p className="mt-1 mb-0 text-subtext" data-creator>Created by: {proposerWords(view.ticket.proposedBy)}{titleReported(view) ? ". Its title is the agent's words." : ""}</p>
          <p className="mt-1 mb-0 text-xs"><FactsLine facts={factChips(view.facts)} /></p>
        </>
      )}
      {/* U2.3 (docs/U2-3-TASKS-INSPECTOR.md §3): the details in view, why first; then the technical record, each
          section closed, its summary line saying what it holds. */}
      {detail && inspectorOrder().details.map((s) => (
        <section key={s.key} data-field={s.key} aria-label={s.title} className="mt-4">
          <h3 className="mt-0 mb-1 text-sm font-semibold">{s.title}</h3>
          <Section name={s.key} value={detail[s.key]} onOpen={onOpen} />
        </section>
      ))}
      {detail && (
        <section aria-labelledby={`record-${id}`} className="mt-6" data-record-group>
          <h3 id={`record-${id}`} className="mt-0 mb-1 text-sm font-semibold">The technical record</h3>
          {inspectorOrder().record.map((s) => (
            <details key={s.key} data-field={s.key} data-record={s.key} className="mt-1">
              <summary className="cursor-pointer"><span className="font-medium">{s.title}</span> <span className="text-subtext" data-record-size>· {recordSize(detail[s.key])}</span></summary>
              <div className="mt-1 mb-2 ps-3"><Section name={s.key} value={detail[s.key]} onOpen={onOpen} /></div>
            </details>
          ))}
        </section>
      )}
    </aside>
  );
}

function Section({ name, value, onOpen }: { name: string; value: unknown; onOpen: (id: string) => void }) {
  if (name === "ticket") {
    const v = value as TicketRow;
    return (
      <dl className="m-0 grid grid-cols-[auto_1fr] gap-x-3 gap-y-1">
        {Object.entries(v.ticket).map(([k, x]) => <div key={k} className="contents" data-field={`ticket.${k}`}><dt className="text-subtext">{k}</dt><dd className="m-0"><Value v={x} /></dd></div>)}
        <dt className="text-subtext">dependsOn</dt><dd className="m-0">{v.dependsOn.length ? v.dependsOn.map((d) => <button key={d} type="button" onClick={() => onOpen(d)} className="me-1 font-mono text-xs underline">{d}</button>) : "nothing"}</dd>
      </dl>
    );
  }
  if (name === "history") {
    return (
      <ol className="m-0 ps-5">
        {whyLines(value as HistoryRow[]).map((w) => (
          <li key={`${w.status}-${w.at}`} data-why={w.status}>
            <StateChip status={w.status} label={ticketStatusLabel(w.status)} className="font-semibold" />{w.reason ? `: ${w.reason}` : ""} <span className="text-subtext">({w.by}{w.reported ? ", reported" : ""}, <span className="font-mono text-xs">{new Date(w.at).toLocaleString()}</span>)</span>
          </li>
        ))}
      </ol>
    );
  }
  if (name === "tree") {
    const rows = treeRows(value as TicketRow[]);
    const item = ({ row, depth }: (typeof rows)[number]) => (
      <li key={row.ticket.id} style={{ paddingInlineStart: depth * 14 }}>
        <button type="button" onClick={() => onOpen(row.ticket.id)} className="text-start underline">{row.ticket.title}</button> <StateChip status={row.status ?? ""} label={ticketStatusLabel(row.status)} />
      </li>
    );
    const cap = DETAIL_CAP.tree;
    return (
      <>
        <ul className="m-0 list-none p-0">{rows.slice(0, cap).map(item)}</ul>
        {/* U2.3: the rest of its family one step away. */}
        {rows.length > cap && (
          <details className="mt-1" data-more="tree">
            <summary className="cursor-pointer text-subtext">All {rows.length} in its family</summary>
            <ul className="m-0 list-none p-0">{rows.slice(cap).map(item)}</ul>
          </details>
        )}
      </>
    );
  }
  if (name === "reports") {
    const reports = value as { id: string; kind: string; source: string; at: number; body: { summary?: string; reason?: string } }[];
    if (!reports.length) return <p className="m-0 text-subtext">None.</p>;
    return (
      <ul className="m-0 ps-5">
        {reports.map((r) => <li key={r.id}>{r.source === "agent" ? <span className="text-subtext">Reported by the agent: </span> : <span className="text-subtext">MROS's account: </span>}{r.kind}: {r.body.summary ?? ""}{r.body.reason ? ` (${r.body.reason})` : ""}</li>)}
      </ul>
    );
  }
  if (name === "effects") {
    const effects = value as { id: string; kind: string; status: string; facts?: { standing?: string; why?: string; authorization?: { by: string; approval?: string } } }[];
    if (!effects.length) return <p className="m-0 text-subtext">None.</p>;
    const item = (e: (typeof effects)[number]) => <li key={e.id}>{e.kind}: {e.status}{e.facts?.why ? ` (${e.facts.why})` : ""}{e.facts?.standing === "changed-outside-mros" ? " (changed outside MROS)" : ""}{e.facts?.authorization?.by === "your-card" ? `, on your card ${e.facts.authorization.approval}` : ""}</li>;
    const cap = DETAIL_CAP.effects;
    return (
      <>
        <ul className="m-0 ps-5">{effects.slice(0, cap).map(item)}</ul>
        {/* U2.3: the rest of its effects one step away. */}
        {effects.length > cap && (
          <details className="mt-1" data-more="effects">
            <summary className="cursor-pointer text-subtext">All {effects.length} effects</summary>
            <ul className="m-0 ps-5">{effects.slice(cap).map(item)}</ul>
          </details>
        )}
      </>
    );
  }
  if (Array.isArray(value) && value.length === 0) return <p className="m-0 text-subtext">None.</p>;
  return <Value v={value} label={`${name}, as MROS returns it`} />;
}

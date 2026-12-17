// I1.9: Research Memory (docs/I1-PLAN.md § I1.9): every objective's records, searchable, each with
// its facts; a claim's chain followed to its passage and your review; its citations as a graph.
// U1.4: restyled in Design A (docs/U1-4-VIEWS.md §1): a claim and its passage are reading text.
import { GraphFrame, type GraphEdge, type GraphNode } from "../components/GraphFrame";
import { FactsLine } from "../components/FactsLine";
import { useEffect, useMemo, useRef, useState } from "react";
import { useCommand } from "../shell/commands";
import { InspectorColumn, useInspectorLayout } from "../shell/InspectorColumn";
import { AsYouLeftIt, useRememberedFilters } from "../shell/rememberedFilters";
import type { FilterRules } from "../shell/viewPrefs";
import { cx } from "../cx";
import { useInspectedTitle } from "../shell/inspected";
import { useOpenParam } from "../shell/openParam";
import { EmptyState, ErrorState, LoadingState } from "../components/States";
import { InlineError } from "../components/InlineError";
import { Button } from "../ui";
import { FIELD, INPUT, SELECT } from "../components/formClasses";
import { useQuery } from "@tanstack/react-query";
import { api, relativeTime } from "../api";
import { usePaged } from "../data/paged";
import { StateLine } from "../components/StateLine";
import { memoryStateLine } from "./stateLines";
import { VirtualList } from "../data/VirtualList";
import { useRowHeight } from "../appearanceDom";
import { factChips } from "./timeline";
import { phaseLabel } from "./experiments";
import { short } from "../research";
import { chainOf, entryText, hasPassage, marked, memoryQuery, STANDINGS, type MemoryEntry } from "./researchRecords";

const PAGE = 100;
// Two compact lines (Design A; U1.4, as Activity).
// U1.6: the row's compact base; the height drawn follows density and text size (useRowHeight).
const ROW = 44;
// Ids are set in mono.
const MONO = new Set(["source", "objective", "project"]);
const FIELDS = [
  { key: "q", label: "Search the records" },
  { key: "kind", label: "Kind" },
  { key: "source", label: "Source paper" },
  { key: "objective", label: "Objective" },
  { key: "project", label: "Project" },
  { key: "phase", label: "Phase" },
] as const;
const EMPTY: Record<string, string> = { ...Object.fromEntries(FIELDS.map((f) => [f.key, ""])), standing: "" };
// U1.6: what each filter takes, when your saved filters are read back.
const RULES: FilterRules<Record<string, string>> = { ...Object.fromEntries(FIELDS.map((f) => [f.key, "text" as const])), standing: STANDINGS.map((s) => s.id) };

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

export default function ResearchMemory() {
  const rowHeight = useRowHeight(ROW, "list");
  // U1.6: your filters, remembered; the list waits for them (`settled`).
  const remembered = useRememberedFilters("memory", EMPTY, RULES);
  const { draft, setDraft, filters } = remembered;
  const [open, setOpen] = useState<string | null>(null);
  useCommand("close-inspector", () => setOpen(null), open !== null);
  useOpenParam(setOpen);
  const [box, height, boxHeight] = useHeight<HTMLDivElement>();
  // U1.6: the inspector beside the list, or under it when there's room.
  const layout = useInspectorLayout(!!open, boxHeight, rowHeight);
  const q = memoryQuery(filters);
  const paged = usePaged<MemoryEntry>(["research-memory", "list", q], async (cursor) => {
    const r = await api.researchMemory({ ...q, ...(cursor ? { cursor } : {}), limit: String(PAGE) });
    return { items: r.records as unknown as MemoryEntry[], next: r.next };
  }, remembered.settled);
  const byId = useMemo(() => new Map(paged.items.map((e) => [e.id, e])), [paged.items]);
  const apply = remembered.apply;
  return (
    <div className={cx("flex min-h-0 min-w-0 flex-1", layout.bottom && "flex-col")}>
      <section aria-labelledby="memory-title" className="flex min-h-0 min-w-0 flex-1 flex-col px-6 pt-6">
        <h1 id="memory-title" className="m-0 text-xl font-semibold">Research Memory</h1>
        <p className="mt-1 mb-1 text-sm text-subtext">Every objective's evidence: each record with where it came from, how it was checked, and what remains uncertain.</p>
        {/* U2.7: its line of state, the records it lists by kind. */}
        <StateLine className="mt-0 mb-4 min-h-12">{remembered.settled && !paged.isLoading && !paged.isError ? memoryStateLine({ kinds: paged.items.map((r) => r.kind), more: !!paged.hasNextPage, filtered: Object.keys(EMPTY).some((k) => (filters[k] ?? "") !== EMPTY[k]) }) : <span className="text-subtext">Reading the records…</span>}</StateLine>
        <form onSubmit={(e) => { e.preventDefault(); remembered.apply(draft); }} aria-label="Search Research Memory" className="mb-3 flex flex-wrap items-end gap-x-3 gap-y-2 text-sm">
          {FIELDS.map((f) => (
            <label key={f.key} className={FIELD}>{f.label}<input value={draft[f.key]} onChange={(e) => setDraft({ ...draft, [f.key]: e.target.value })} className={MONO.has(f.key) ? `${INPUT} font-mono` : INPUT} /></label>
          ))}
          <label className={FIELD}>Standing
            <select value={draft.standing} onChange={(e) => setDraft({ ...draft, standing: e.target.value })} className={SELECT}>
              {STANDINGS.map((s) => <option key={s.id} value={s.id}>{s.label}</option>)}
            </select>
          </label>
          <Button type="submit">Search</Button>
          <Button onClick={remembered.clear}>Clear</Button>
          <AsYouLeftIt restored={remembered.restored} onClear={remembered.clear} className="basis-full" />
        </form>
        <div className="mb-4 flex flex-wrap items-center gap-x-2 gap-y-1 border-b border-border-variant pb-4 text-sm">
          <button type="button" aria-pressed={filters.standing === "open"} onClick={() => apply({ ...filters, standing: filters.standing === "open" ? "" : "open" })} className={`h-7 rounded border px-2.5 ${filters.standing === "open" ? "border-text bg-highlight" : "border-border hover:bg-surface"}`}>What remains uncertain</button>
          <span className="text-xs text-subtext">records requiring review, with a judgment pending, or unavailable</span>
        </div>
        <div ref={box} className="min-h-0 flex-1">
          {!remembered.settled ? <LoadingState>Loading the records…</LoadingState>
          : paged.isError ? (
            <div className="py-4"><ErrorState error={paged.error} /><Button onClick={() => void paged.refetch()} className="mt-2">Retry</Button></div>
          ) : paged.isLoading ? <LoadingState>Loading the records…</LoadingState>
          : paged.items.length === 0 ? <EmptyState drawing={Object.keys(q).length ? undefined : "memory"}>{Object.keys(q).length ? "No records match." : "No research records yet."}</EmptyState>
          : <VirtualList items={paged.items} rowHeight={rowHeight} height={height} label="Research records" keyOf={(e) => e.id} onEnd={paged.more} render={(e) => <Row e={e} open={open === e.id} onOpen={() => setOpen(e.id)} />} />}
        </div>
      </section>
      {open && layout.ready && <InspectorColumn layout={layout}><Inspector id={open} known={byId} onOpen={setOpen} onClose={() => setOpen(null)} /></InspectorColumn>}
    </div>
  );
}

function Row({ e, open, onOpen }: { e: MemoryEntry; open: boolean; onOpen: () => void }) {
  return (
    <button type="button" onClick={onOpen} aria-pressed={open} data-record={e.id} className={`block h-full w-full border-b border-l-2 border-b-border-variant ps-2 pe-1 py-1 text-start ${open ? "border-l-text bg-highlight" : "border-l-transparent hover:bg-surface"}`}>
      <div className="flex items-baseline gap-2"><span className="shrink-0 text-xs font-semibold text-subtext">{e.kind}</span><span className="truncate text-sm text-text">{entryText(e)}</span></div>
      <div className="truncate text-xs text-subtext"><FactsLine facts={factChips(e.facts)} /> · {phaseLabel(e.phase)} · {e.objective.title} · <span className="font-mono tabular-nums">{relativeTime(e.createdAt)}</span></div>
    </button>
  );
}

type Window = { start?: number; quoteStart?: number | null; quoteEnd?: number | null; located?: boolean };

function Inspector({ id, known, onOpen, onClose }: { id: string; known: Map<string, MemoryEntry>; onOpen: (id: string) => void; onClose: () => void }) {
  // The record, from the list or read by its id (a citation can open one that isn't on this page).
  const read = useQuery({ queryKey: ["research-memory", "one", id], queryFn: async () => ((await api.researchMemory({ id, limit: "1" })).records as unknown as MemoryEntry[])[0] ?? null, enabled: !known.has(id) });
  const e = known.get(id) ?? read.data ?? null;
  useInspectedTitle(e ? entryText(e) : id);
  const [passage, setPassage] = useState<{ link: number; text: string; quote: string; window: Window } | null>(null);
  const [passageError, setPassageError] = useState<string | null>(null);
  useEffect(() => { setPassage(null); setPassageError(null); }, [id]);
  if (!e) return <aside aria-label="Record inspector" data-inspector className="min-w-0 flex-1 border-l border-border p-4 text-sm">{read.isLoading ? <LoadingState /> : read.isError ? <InlineError error={read.error} /> : <p className="m-0 text-subtext">This record isn't in Research Memory.</p>}</aside>;
  const readPassage = async (link: number) => {
    try {
      const p = await api.memoryPassage(e.id, link);
      setPassage({ link, text: p.text, quote: p.quote, window: p.window as Window });
      setPassageError(null);
    } catch (err) {
      setPassageError((err as Error).message);
    }
  };
  return (
    <aside aria-label="Record inspector" data-inspector data-inspecting={e.id} className="flex min-w-0 flex-1 flex-col overflow-y-auto border-l border-border p-4 text-sm">
      <div className="flex items-start justify-between gap-2">
        <h2 className="reading m-0 font-medium">{entryText(e)}</h2>
        <button type="button" onClick={onClose} className="h-7 shrink-0 rounded border border-border px-2 text-xs hover:bg-surface">Close</button>
      </div>
      <p className="mt-1 mb-0 text-xs text-subtext">{e.kind} <span className="font-mono">{e.id}</span>, version <span className="font-mono">{e.version}</span>{e.newest ? "" : " (a newer version exists)"} · {e.author === "mros" ? "MROS's record" : `written by ${e.profileId ?? "an agent"} (${e.author})`} · {e.objective.title} · {phaseLabel(e.phase)}</p>
      {e.facts.standing === "changed-outside-mros" && <InlineError className="mt-2" error="This record was changed outside MROS: its signature fails, so MROS can't vouch for it." />}
      <p className="mt-2 mb-0 text-xs" data-facts><FactsLine facts={factChips(e.facts)} /></p>
      {e.standing && <p className="mt-1 mb-0">Its standing: {e.standing.standing}: {e.standing.why}</p>}
      <h3 className="mt-4 mb-1 text-sm font-semibold">Its chain</h3>
      <ol className="m-0 ps-5" aria-label="Its chain">
        {chainOf(e).map((s, i) => (
          <li key={i} data-step={s.step}>
            {s.label}
            {s.step === "link" && s.link !== undefined && hasPassage(e, s.link) && (
              <button type="button" onClick={() => void readPassage(s.link!)} className="ms-2 h-6 rounded border border-border px-2 text-xs hover:bg-surface">Read the passage</button>
            )}
            {s.step === "critic" && s.record && (
              <button type="button" onClick={() => onOpen(s.record!)} className="ms-2 h-6 rounded border border-border px-2 text-xs hover:bg-surface">Open its critique</button>
            )}
            {s.step === "link" && passage && passage.link === s.link && <Passage text={passage.text} quote={passage.quote} window={passage.window} />}
          </li>
        ))}
      </ol>
      <InlineError error={passageError} className="mt-2" />
      <h3 className="mt-4 mb-1 text-sm font-semibold">Its citations</h3>
      <Citations e={e} onOpen={onOpen} />
    </aside>
  );
}

/** A link's passage as MROS stored it, as reading text; its quote marked where MROS located it (the
 *  words in the text color, the hue only in the mark's underline). */
function Passage({ text, quote, window }: { text: string; quote: string; window: Window }) {
  const [a, b, c] = marked(text, quote, window);
  return (
    <blockquote data-passage className="reading mx-0 mt-2 mb-1 border-l-2 border-border ps-3 text-text">
      {a}{b && <mark className="rounded-sm bg-highlight text-text underline decoration-amber decoration-2 underline-offset-2">{b}</mark>}{c}
      {!b && <span className="mt-1 block font-sans text-xs text-subtext">The quote isn't marked: its place in this passage wasn't found.</span>}
    </blockquote>
  );
}

// Three columns in 400 px (100 px nodes, 50 px between them for the "cites" label), so they fit the
// inspector's 440 px at about 0.9 of their size; a short id in mono (79 px) fits a node's 86 px.
const CITATION_GAP = { across: 150, along: 52 };
const CITATION_NODE = 100;

function Citations({ e, onOpen }: { e: MemoryEntry; onOpen: (id: string) => void }) {
  // Left to right: what it cites, the record, what cites it (the shared graph frame, U1.2). U1.4: each
  // node shows a short id, and the columns are narrower, so a long id stays in its node and three
  // columns fit the inspector readably; each edge says "cites" and points at the cited record, and
  // the full ids are in the list below.
  const idNode = (id: string, layer: number): GraphNode => ({ id, layer, data: { label: <span className="font-mono">{short(id)}</span> } });
  const nodes: GraphNode[] = [
    ...e.cites.map((id) => idNode(id, 0)),
    { id: e.id, label: `this ${e.kind}`, layer: 1, emphasis: true },
    ...e.citedBy.map((id) => idNode(id, 2)),
  ];
  const edges: GraphEdge[] = [...e.cites.map((id) => ({ source: e.id, target: id, relation: "cites" })), ...e.citedBy.map((id) => ({ source: id, target: e.id, relation: "cites" }))];
  return (
    <>
      {/* A picture of the citations; the buttons below are its keyboard and screen-reader path. */}
      {(e.cites.length > 0 || e.citedBy.length > 0) && (
        <GraphFrame picture direction="citations" gap={CITATION_GAP} nodeWidth={CITATION_NODE} label={`Its citations: it cites ${e.cites.length}, ${e.citedBy.length} cite it`} nodes={nodes} edges={edges} onNodeOpen={(id) => id !== e.id && onOpen(id)} />
      )}
      <ul className="m-0 mt-1 list-none p-0 text-xs">
        {e.cites.map((id) => <li key={id}>It cites <button type="button" onClick={() => onOpen(id)} className="font-mono underline" data-cites={id}>{id}</button></li>)}
        {e.citedBy.map((id) => <li key={id}>Cited by <button type="button" onClick={() => onOpen(id)} className="font-mono underline" data-cited-by={id}>{id}</button></li>)}
        {e.cites.length === 0 && e.citedBy.length === 0 && <li className="text-subtext">No record of its objective cites it, and it cites none.</li>}
      </ul>
    </>
  );
}

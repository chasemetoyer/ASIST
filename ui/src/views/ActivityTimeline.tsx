// I1.4: the Activity Timeline (docs/I1-PLAN.md § I1.4): the event log, newest first, a page at a
// time, in two lanes (MROS's record, and what was reported), each row with its facts; "since you
// were away"; and each row's inspector. U1.4 (docs/U1-4-VIEWS.md): Design A's compact timeline, two
// lines a row (its words, then its facts in the text colors, from the shared FactsLine), times and
// numbers in mono, and U1.2's states.
import { Inspector as InspectorFrame } from "../components/Inspector";
import { LaneRow, LanesHeader } from "../components/TimelineLanes";
import { useEffect, useRef, useState } from "react";
import { useCommand } from "../shell/commands";
import { InspectorColumn, useInspectorLayout } from "../shell/InspectorColumn";
import { AsYouLeftIt, useRememberedFilters } from "../shell/rememberedFilters";
import { useUrlParams } from "../shell/openParam";
import type { FilterRules } from "../shell/viewPrefs";
import { cx } from "../cx";
import { useInspectedTitle } from "../shell/inspected";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { api, relativeTime, type UiState } from "../api";
import { usePaged } from "../data/paged";
import { FactsLine } from "../components/FactsLine";
import { Card } from "../components/Layout";
import { EmptyState, ErrorState, LoadingState } from "../components/States";
import { InlineError } from "../components/InlineError";
import { Button } from "../ui";
import { navigate } from "../router";
import { VirtualList } from "../data/VirtualList";
import { useRowHeight } from "../appearanceDom";
import { FIELD, INPUT, SELECT, dateInput } from "../components/formClasses";
import { agentFields, awayCount, awaySummary, droppedNote, factChips, laneOf, LANES, NEEDS_YOU, objectsOf, startsLine, wordsOf, type TimelineEvent } from "./timeline";
import { ActivityChart, whenWords } from "./ActivityChart";
import { StateLine } from "../components/StateLine";
import { chartWords, localInput, sums } from "./activityBins";

const PAGE = 200;
// Two compact lines: the words, then the facts (Design A: compact for timelines).
// U1.6: the row's compact base; the height drawn follows density and text size (useRowHeight).
const ROW = 44;

type Filters = {
  objective: string;
  kinds: string;
  source: string;
  since: string;
  until: string;
  needsYou: boolean;
};

const NONE: Filters = { objective: "", kinds: "", source: "", since: "", until: "", needsYou: false };
const SOURCES = ["mros", "agent", "you", "gateway", "job", "judging"];
// U1.6: what each filter takes, when your saved filters are read back.
const RULES: FilterRules<Filters> = { objective: "text", kinds: "text", source: ["", ...SOURCES], since: "date", until: "date", needsYou: "flag" };

function queryOf(f: Filters): Record<string, string> {
  const q: Record<string, string> = {};
  if (f.objective.trim()) q.objective = f.objective.trim();
  const kinds = [...(f.needsYou ? NEEDS_YOU : []), ...f.kinds.split(",").map((k) => k.trim()).filter(Boolean)];
  if (kinds.length) q.kinds = kinds.join(",");
  if (f.source) q.source = f.source;
  if (f.since) q.since = String(new Date(f.since).getTime());
  if (f.until) q.until = String(new Date(f.until).getTime());
  return q;
}

/** The height a box has, as it changes. */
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

export default function ActivityTimeline() {
  const rowHeight = useRowHeight(ROW, "list");
  // U1.6: your filters, remembered; the list waits for them (`settled`).
  const remembered = useRememberedFilters("activity", NONE, RULES);
  const { draft, setDraft, filters } = remembered;
  // U2.1: ?kinds= filters the list (the Overview's latest results link here); a link's filters are applied as
  // they are, in place of yours, and saved, as Tasks' ?status= is (U1.6).
  useUrlParams({ kinds: (k) => remembered.apply({ ...NONE, kinds: k }) });
  const [selected, setSelected] = useState<TimelineEvent | null>(null);
  useCommand("close-inspector", () => setSelected(null), selected !== null);
  const [box, height, boxHeight] = useHeight<HTMLDivElement>();
  // U1.6: the inspector beside the list, or under it when there's room.
  const layout = useInspectorLayout(!!selected, boxHeight, rowHeight);
  const [wide, setWide] = useState(() => window.innerWidth >= 900);
  useEffect(() => {
    const on = () => setWide(window.innerWidth >= 900);
    window.addEventListener("resize", on);
    return () => window.removeEventListener("resize", on);
  }, []);
  const q = queryOf(filters);
  const paged = usePaged<TimelineEvent>(["event-log", "timeline", q], async (cursor) => {
    const r = await api.eventLog({ ...q, ...(cursor ? { beforeSeq: cursor } : {}), limit: String(PAGE) });
    return { items: r.events, next: r.events.length === PAGE ? String(r.events[r.events.length - 1].seq) : null };
  }, remembered.settled);
  const apply = (e: React.FormEvent) => {
    e.preventDefault();
    remembered.apply(draft);
  };
  const held = remembered.settled && !paged.isError ? paged.items : [];
  const total = sums(held);
  const line = held.length
    ? chartWords({ shown: held.length, more: !!paged.hasNextPage, filtered: Object.keys(q).length > 0, from: whenWords(total.lo), to: whenWords(total.hi), mros: total.mros, reported: total.reported, needsYou: total.needsYou, restarts: total.restarts })
    : null;
  return (
    <div className={cx("flex min-h-0 min-w-0 flex-1", layout.bottom && "flex-col")}>
      {/* U2.5: the section scrolls when what's above the list (the filters, the away box, the timeline) is taller
          than the room it has, in a short window or with the dock open, so none of it is cut off. */}
      <section aria-labelledby="activity-title" className="flex min-h-0 min-w-0 flex-1 flex-col overflow-y-auto px-6 pt-6">
        <h1 id="activity-title" className="m-0 text-xl font-semibold">Activity</h1>
        <p className="mt-1 mb-1 text-sm text-subtext">Everything MROS recorded, newest first, each row with where it came from and how it was checked.</p>
        {/* U2.5 (docs/U2-5-CONTROL-CENTER-AND-ACTIVITY.md §3): the line of state, what the chart and the list hold. */}
        {/* U2.7: its room held while the list loads, so the filters under it never move under your pointer. */}
        <StateLine className="mt-0 mb-4 min-h-12">{line ?? (!remembered.settled || paged.isLoading ? <span className="text-subtext">Reading the activity…</span> : null)}</StateLine>
        <form onSubmit={apply} aria-label="Filter the activity" className="mb-4 flex flex-wrap items-end gap-x-3 gap-y-2 border-b border-border-variant pb-4 text-sm">
          <label className={FIELD}>Objective<input value={draft.objective} onChange={(e) => setDraft({ ...draft, objective: e.target.value })} placeholder="tk_…" className={`${INPUT} w-44 font-mono`} /></label>
          <label className={FIELD}>Kinds<input value={draft.kinds} onChange={(e) => setDraft({ ...draft, kinds: e.target.value })} placeholder="ticket-status, …" className={`${INPUT} w-44 font-mono`} /></label>
          <label className={FIELD}>Source
            <select value={draft.source} onChange={(e) => setDraft({ ...draft, source: e.target.value })} className={SELECT}>
              <option value="">Any</option>
              {SOURCES.map((x) => <option key={x} value={x}>{x}</option>)}
            </select>
          </label>
          <label className={FIELD}>Since<input type="datetime-local" value={draft.since} onChange={(e) => setDraft({ ...draft, since: e.target.value })} className={dateInput(draft.since)} /></label>
          <label className={FIELD}>Until<input type="datetime-local" value={draft.until} onChange={(e) => setDraft({ ...draft, until: e.target.value })} className={dateInput(draft.until)} /></label>
          <label className="flex h-8 items-center gap-1.5 text-sm"><input type="checkbox" checked={draft.needsYou} onChange={(e) => setDraft({ ...draft, needsYou: e.target.checked })} />Needs you</label>
          <Button type="submit">Apply</Button>
          <Button onClick={remembered.clear}>Clear</Button>
          <AsYouLeftIt restored={remembered.restored} onClear={remembered.clear} className="basis-full" />
        </form>
        <AwaySince />
        {/* U2.5: when things happened, the events the list holds; a bin shows its events in the list (its edges as
            Since and Until, applied as your own filters are). */}
        {held.length > 0 && (
          <ActivityChart
            events={held}
            more={!!paged.hasNextPage}
            loadingMore={paged.isFetchingNextPage}
            onMore={paged.more}
            onBin={(b) => remembered.apply({ ...filters, since: localInput(b.start), until: localInput(b.end) })}
          />
        )}
        {wide && <LanesHeader lanes={LANES} />}
        <div ref={box} className="min-h-0 flex-1">
          {!remembered.settled ? (
            <LoadingState className="py-4">Loading the activity…</LoadingState>
          ) : paged.isError ? (
            <div className="py-4">
              <ErrorState error={paged.error} />
              <Button onClick={() => void paged.refetch()} className="mt-2">Retry</Button>
            </div>
          ) : paged.isLoading ? (
            <LoadingState className="py-4">Loading the activity…</LoadingState>
          ) : paged.items.length === 0 ? (
            Object.keys(q).length ? (
              <EmptyState>No activity matches these filters.</EmptyState>
            ) : (
              <EmptyState drawing="activity" action={<Button onClick={() => navigate("/agents")}>Open the Agent Control Center</Button>}>
                No activity yet. Start an objective from the Agent Control Center: its history appears here as MROS records it.
              </EmptyState>
            )
          ) : (
            <VirtualList
              items={paged.items}
              rowHeight={rowHeight}
              height={height}
              label="Activity, newest first"
              keyOf={(e) => e.id}
              onEnd={paged.more}
              render={(e) => <Row e={e} wide={wide} selected={selected?.id === e.id} onOpen={() => setSelected(e)} />}
            />
          )}
        </div>
      </section>
      {selected && layout.ready && <InspectorColumn layout={layout}><Inspector e={selected} onClose={() => setSelected(null)} /></InspectorColumn>}
    </div>
  );
}


function Row({ e, wide, selected, onOpen }: { e: TimelineEvent; wide: boolean; selected: boolean; onOpen: () => void }) {
  const lane = laneOf(e);
  const words = wordsOf(e);
  const agent = agentFields(e);
  const dropped = droppedNote(e);
  // The facts after the shared line's own: the agent's words in MROS's row, and fields MROS dropped.
  const extra = (
    <>
      {agent.length > 0 && <span> · <span data-fact="agent-words">The agent's words: {agent.join(", ")}</span></span>}
      {dropped && <span> · <span data-fact="dropped">{dropped}</span></span>}
    </>
  );
  const body = (
    <div className="min-w-0 py-1">
      <div className="flex items-baseline gap-2">
        {/* Its lane, for a screen reader: sighted readers see it by its column (or its label when narrow). */}
        {wide && <span className="sr-only">{LANES.find((l) => l.id === lane)?.title}:</span>}
        <time dateTime={new Date(e.at).toISOString()} title={new Date(e.at).toLocaleString()} className="w-16 shrink-0 font-mono text-xs text-subtext tabular-nums">{relativeTime(e.at)}</time>
        {!wide && <span className="shrink-0 text-xs font-semibold text-subtext">{LANES.find((l) => l.id === lane)?.title}</span>}
        <span className="truncate text-sm text-text">{words}</span>
      </div>
      <div className="ms-[4.5rem] truncate text-xs">
        <FactsLine facts={factChips(e.facts)} extra={extra} />
      </div>
    </div>
  );
  return (
    <button
      type="button"
      onClick={onOpen}
      aria-pressed={selected}
      data-lane={lane}
      data-seq={e.seq}
      className={`block h-full w-full border-b border-l-2 border-b-border-variant ps-2 pe-1 text-start ${selected ? "border-l-text bg-highlight" : "border-l-transparent hover:bg-surface"}`}
    >
      <LaneRow lanes={LANES} lane={lane} wide={wide} restart={e.kind === "mros-started"}>{body}</LaneRow>
    </button>
  );
}

function Inspector({ e, onClose }: { e: TimelineEvent; onClose: () => void }) {
  useInspectedTitle(wordsOf(e));
  return (
    <InspectorFrame fill label="Event inspector" title={wordsOf(e)} onClose={onClose} raw={e}>
      <dl className="mt-3 grid grid-cols-[auto_1fr] gap-x-3 gap-y-1">
        <dt className="text-subtext">Kind</dt><dd className="m-0 font-mono text-xs">{e.kind}</dd>
        <dt className="text-subtext">When</dt><dd className="m-0">{new Date(e.at).toLocaleString()}</dd>
        <dt className="text-subtext">Order</dt><dd className="m-0 font-mono text-xs tabular-nums">#{e.seq}</dd>
        <dt className="text-subtext">Source</dt><dd className="m-0">{e.source}</dd>
        {objectsOf(e).map((o) => <Pair key={o.label + o.id} label={o.label} value={o.id} />)}
      </dl>
      <h3 className="mt-4 mb-1 text-sm font-semibold">Its facts</h3>
      <ul className="m-0 list-none p-0">
        {factChips(e.facts).map((c) => <li key={c.label}>{c.label}</li>)}
        {agentFields(e).map((f) => <li key={f}>{`“${f}” is the agent's words, though MROS wrote the row`}</li>)}
      </ul>
      <h3 className="mt-4 mb-1 text-sm font-semibold">Its fields</h3>
      <dl className="m-0 grid grid-cols-[auto_1fr] gap-x-3 gap-y-1">
        {Object.entries(e.payload ?? {}).map(([k, v]) => <Pair key={k} label={k} value={typeof v === "string" ? v : JSON.stringify(v)} />)}
      </dl>
      {droppedNote(e) && <p className="mt-2 text-xs text-subtext">{droppedNote(e)}.</p>}
      <InlineError error={e.error} className="mt-2" />
    </InspectorFrame>
  );
}

function Pair({ label, value }: { label: string; value: string }) {
  return (
    <>
      <dt className="text-subtext">{label}</dt>
      <dd className="m-0 break-all font-mono text-xs">{value}</dd>
    </>
  );
}

/** "Since you were away": the events after the newest you've seen, until you mark them seen. */
function AwaySince() {
  const client = useQueryClient();
  const ui = useQuery({ queryKey: ["ui-state"], queryFn: api.uiState });
  const seen = (ui.data as (UiState & { timelineSeenSeq?: number }) | undefined)?.timelineSeenSeq;
  const after = useQuery({ queryKey: ["event-log", "away", seen ?? null], queryFn: () => api.eventsAfter(seen ?? 0, 500), enabled: typeof seen === "number" });
  const newest = useQuery({ queryKey: ["event-log", "newest"], queryFn: api.newestEvent, enabled: ui.isSuccess && typeof seen !== "number" });
  const mark = (seq: number) => {
    client.setQueryData<UiState>(["ui-state"], (old) => (old ? ({ ...old, timelineSeenSeq: seq } as UiState) : old));
    void api.saveUiState({ timelineSeenSeq: seq } as Partial<UiState>);
  };
  // Your first visit: what is here now counts as seen.
  useEffect(() => {
    if (typeof seen !== "number" && newest.data) mark(newest.data.events[0]?.seq ?? 0);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [seen, newest.data]);
  const events = (after.data?.events ?? []) as unknown as TimelineEvent[];
  const sum = awaySummary(events);
  if (sum.total === 0) return null;
  const top = events.reduce((m, e) => Math.max(m, e.seq), seen ?? 0);
  return (
    <Card role="region" aria-label="Since you were away" className="mb-4 text-sm">
      <p className="m-0 font-medium">
        Since you were away: {awayCount(sum.total)}
        {sum.needsYou ? (
          <>
            , <span aria-hidden="true" data-mark className="me-1 inline-block size-2 rounded-full bg-human-action align-middle" />
            {sum.needsYou} needing you
          </>
        ) : ""}
        .
      </p>
      {/* U2.5 §6: two or more starts on one line, however many, that opens to each start's line. */}
      {sum.restarts.length > 1 ? (
        <details className="mt-1 text-subtext" data-away-starts>
          <summary className="cursor-pointer">{startsLine(sum.restarts, (at) => new Date(at).toLocaleString())}</summary>
          {sum.restarts.map((r) => <p key={r.id} className="m-0 mt-1 ms-4">{wordsOf(r)} ({new Date(r.at).toLocaleString()}).</p>)}
        </details>
      ) : (
        sum.restarts.map((r) => <p key={r.id} className="m-0 mt-1 text-subtext">{wordsOf(r)} ({new Date(r.at).toLocaleString()}).</p>)
      )}
      <p className="m-0 mt-1 font-mono text-xs text-subtext">{sum.byKind.slice(0, 6).map(([k, n]) => `${k} ${n}`).join(" · ")}</p>
      <Button onClick={() => mark(top)} className="mt-3">Mark as seen</Button>
    </Card>
  );
}

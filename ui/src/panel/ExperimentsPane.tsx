import { configSeed, IdentityGlyph } from "../components/Identity";
import { FIELD, INPUT } from "../components/formClasses";
import { InlineError } from "../components/InlineError";
import { Marked } from "../components/Mark";
import { Suspense, useEffect, useMemo, useRef, useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { ArrowDownWideNarrow, ArrowLeft, Filter, FolderTree, GitBranch, Play, Plus, Square, SquareTerminal } from "lucide-react";
import { api, relativeTime, type Experiment, type Run } from "../api";
import { onRunLog } from "../events";
import { Button, cx, IconButton, Segmented, StatusDot } from "../ui";
import { capLog } from "../data/virtual";
import { openLog } from "../shell/dockState";
import { isLong, LongText } from "../components/LongText";

// U1.7: the tree, and the graph library under it, load when you switch to Tree (docs/U1-7-PERFORMANCE.md §3.1).
import { ExperimentTree } from "../lazyParts";

/** I1.3b: the most of a run's log the page keeps, its newest characters. */
const LOG_CAP = 512 * 1024;
const utf8 = (s: string) => new TextEncoder().encode(s).length;

type View = "table" | "tree";

export function ExperimentsPane({ projectId, onBrowseCode }: { projectId: string; onBrowseCode: () => void }) {
  const client = useQueryClient();
  const experiments = useQuery({ queryKey: ["experiments", projectId], queryFn: () => api.experiments(projectId) });
  const [view, setView] = useState<View>(() => (localStorage.getItem("mros:experiments-view") as View) ?? "table");
  const [newestFirst, setNewestFirst] = useState(false);
  const [lineage, setLineage] = useState(true);
  const [filter, setFilter] = useState<string | null>(null);
  const [creating, setCreating] = useState<{ parent: Experiment | null } | null>(null);
  const start = useMutation({
    mutationFn: (e: Experiment) => api.startRun(e.id),
    onSuccess: () => void client.invalidateQueries({ queryKey: ["experiments", projectId] }),
  });
  const stop = useMutation({
    mutationFn: (e: Experiment) => api.cancelRun(e.lastRunId!),
    onSuccess: () => void client.invalidateQueries({ queryKey: ["experiments", projectId] }),
  });

  useEffect(() => localStorage.setItem("mros:experiments-view", view), [view]);

  const list = useMemo(() => {
    let items = experiments.data ?? [];
    if (filter) items = items.filter((e) => `${e.title} ${e.slug} ${e.status}`.toLowerCase().includes(filter.toLowerCase()));
    return newestFirst ? [...items].reverse() : items;
  }, [experiments.data, filter, newestFirst]);

  if (creating) return <NewExperiment projectId={projectId} parent={creating.parent} onDone={() => setCreating(null)} />;

  const actions = (e: Experiment) => ({
    onRun: () => start.mutate(e),
    onStop: () => stop.mutate(e),
    // U1.3: a run's log opens in the dock, where it stays while you navigate.
    onLogs: () => openLog(projectId, e.id),
    onCode: onBrowseCode,
    onChild: () => setCreating({ parent: e }),
  });

  return (
    <section aria-label="Experiments" className="flex min-h-0 flex-1 flex-col">
      <div className="flex shrink-0 items-center gap-1 px-3 py-2.5">
        {view === "table" && (
          <>
            <IconButton label="Order" tip={newestFirst ? "Oldest first" : "Newest first"} pressed={newestFirst} onClick={() => setNewestFirst((v) => !v)}><ArrowDownWideNarrow size={17} /></IconButton>
            <IconButton label="Show lineage" tip={lineage ? "Hide lineage" : "Show lineage"} pressed={lineage} onClick={() => setLineage((v) => !v)}><GitBranch size={17} /></IconButton>
          </>
        )}
        <IconButton label="Filter experiments" pressed={filter !== null} onClick={() => setFilter(filter === null ? "" : null)}><Filter size={17} /></IconButton>
        <IconButton label="New experiment" onClick={() => setCreating({ parent: null })}><Plus size={17} /></IconButton>
        <div className="flex-1" />
        <Segmented label="Experiment view" value={view} onChange={setView} options={[{ id: "table", label: "Table" }, { id: "tree", label: "Tree" }]} />
      </div>
      {filter !== null && <input autoFocus value={filter} onChange={(e) => setFilter(e.target.value)} placeholder="Filter by name or status…" className={cx("mx-3 mb-2", INPUT)} />}
      <InlineError error={start.error ?? stop.error} className="mx-3 my-1" />
      {view === "table" ? (
        <ul aria-label="Experiments" className="@container m-0 min-h-0 flex-1 list-none overflow-y-auto p-0">
          {list.map((e) => (
            <ExperimentRow key={e.id} experiment={e} indent={lineage && e.parentId ? 1 : 0} {...actions(e)} />
          ))}
          {list.length === 0 && <li className="px-4 py-3 text-sm text-subtext">No experiments yet.</li>}
        </ul>
      ) : (
        <Suspense fallback={<p data-code-loading className="m-0 px-4 py-3 text-sm text-subtext">Loading…</p>}>
          <ExperimentTree experiments={list} actions={actions} />
        </Suspense>
      )}
    </section>
  );
}

function ExperimentRow({ experiment: e, indent, onRun, onStop, onLogs, onCode, onChild }: { experiment: Experiment; indent: number; onRun: () => void; onStop: () => void; onLogs: () => void; onCode: () => void; onChild: () => void }) {
  const running = e.status === "running" || e.status === "queued";
  return (
    <li className="border-b border-border-variant px-4 py-3" style={{ paddingInlineStart: 16 + indent * 16 }}>
      <button type="button" onClick={onLogs} className="block w-full text-start text-base leading-snug text-text hover:underline">{e.title}</button>
      {(e.origin || e.archivedAt) && (
        <p className="mt-0.5 mb-0 text-xs text-subtext">
          {e.origin && (
            <>
              Made by an agent (ticket <span className="font-mono">{e.origin.ticket}</span>). Its code is the last commit of its branch, <span className="font-mono">{e.origin.branch}</span>, which Files doesn't show. Its runs run in MROS's sandbox, without network or secrets.
            </>
          )}
          {e.origin && e.archivedAt ? " " : ""}
          {e.archivedAt ? "Archived." : ""}
        </p>
      )}
      {/* U1.4: gaps of 8 px and no spacer, so the time keeps room in the narrow pane. U1.6: the actions go
          to a line of their own only when the list is narrower than 18rem (which grows with the text). */}
      <div className="mt-1.5 flex items-center gap-2 text-base whitespace-nowrap @max-[18rem]:flex-wrap @max-[18rem]:gap-y-1">
        <StatusDot status={e.status} className="shrink-0" />
        <span className="shrink-0 text-subtext"><span className="font-mono">{e.runCount}</span> {e.runCount === 1 ? "run" : "runs"}</span>
        <span className="min-w-0 truncate font-mono text-subtext" data-last-run>{relativeTime(e.lastRunAt)}</span>
        <span role="group" aria-label={`Actions for ${e.title}`} className="ms-auto flex shrink-0 items-center gap-0.5">
          {running ? (
            <IconButton label={`Stop ${e.title}`} tip="Stop run" onClick={onStop}><Square size={14} /></IconButton>
          ) : (
            <IconButton label={`Run ${e.title}`} tip="Run now" onClick={onRun}><Play size={15} /></IconButton>
          )}
          <IconButton label="Logs" disabled={e.runCount === 0} onClick={onLogs}><SquareTerminal size={16} /></IconButton>
          {/* Its tip opens leftward, as the row's last one does, so it stays inside the pane. */}
          <IconButton label={`Open the project's files, from ${e.slug}`} tip="Open the project's files" tipAlign="end" onClick={onCode}><FolderTree size={16} /></IconButton>
          <IconButton label={`New child of ${e.title}`} tip="New child experiment" tipAlign="end" onClick={onChild}><Plus size={16} /></IconButton>
        </span>
      </div>
    </li>
  );
}


export function RunLogs({ experiment, onBack }: { experiment: Experiment; onBack?: () => void }) {
  const runs = useQuery({ queryKey: ["runs", experiment.id], queryFn: () => api.runs(experiment.id) });
  const [selected, setSelected] = useState<string | null>(null);
  const run: Run | undefined = runs.data?.find((r) => r.id === selected) ?? runs.data?.[0];
  // I1.3b: the page keeps at most LOG_CAP characters of a log, its newest; `startsAt` is the byte in
  // the log where what it keeps begins, so "Show earlier" can read what came before.
  const [log, setLog] = useState({ text: "", startsAt: 0 });
  const [earlier, setEarlier] = useState<{ text: string; from: number } | null>(null);
  const text = earlier?.text ?? log.text;
  const offset = useRef(0);
  // The log's scroller: its plain block, or (U1.7) its line-by-line view once it's long.
  const pre = useRef<HTMLElement>(null);
  const append = (more: string) =>
    setLog((l) => {
      const c = capLog(l.text + more, 0, LOG_CAP);
      return { text: c.text, startsAt: l.startsAt + utf8((l.text + more).slice(0, c.startsAt)) };
    });
  const showEarlier = async () => {
    if (!run) return;
    const before = earlier?.from ?? log.startsAt;
    const from = Math.max(0, before - LOG_CAP);
    const chunk = await api.runLog(run.id, from);
    const bytes = new TextEncoder().encode(chunk.text).slice(0, before - from);
    setEarlier({ text: new TextDecoder().decode(bytes), from });
  };

  useEffect(() => {
    if (!run) return;
    let cancelled = false;
    offset.current = 0;
    setLog({ text: "", startsAt: 0 });
    setEarlier(null);
    const poll = async () => {
      const chunk = await api.runLog(run.id, offset.current);
      if (cancelled) return;
      offset.current = chunk.offset;
      if (chunk.text) append(chunk.text);
      // The status can flip to done after the read; stop only once a done read is empty.
      if (!chunk.done) setTimeout(poll, 1000);
      else if (chunk.text) setTimeout(poll, 0);
    };
    void poll();
    // Live lines arrive by SSE too; polling stays the source of truth for the file.
    const off = onRunLog(run.id, () => undefined);
    return () => {
      cancelled = true;
      off();
    };
  }, [run?.id]);

  useEffect(() => {
    if (!earlier) pre.current?.scrollTo({ top: pre.current.scrollHeight });
  }, [text, earlier]);

  const metrics = run ? Object.entries(run.metrics ?? {}).filter(([k, v]) => k !== "series" && typeof v === "number") : [];
  const active = run?.status === "running" || run?.status === "queued";
  const [stopError, setStopError] = useState<string | null>(null);
  // trackio's local dashboard on this run (S3.5): MROS starts it, and keeps it while it is shown.
  const tools = useQuery({ queryKey: ["tools"], queryFn: api.tools, staleTime: 60_000 });
  const [trackio, setTrackio] = useState<{ url?: string; error?: string } | null>(null);
  const showTrackio = () => run && api.trackioDashboard({ projectId: experiment.projectId, runId: run.id }).then((r) => setTrackio({ url: r.url }), (e: Error) => setTrackio({ error: e.message }));
  useEffect(() => setTrackio(null), [run?.id]);
  useEffect(() => {
    if (!trackio?.url || !run) return;
    const keep = setInterval(() => void api.trackioDashboard({ projectId: experiment.projectId, runId: run.id }).catch(() => undefined), 60_000);
    return () => clearInterval(keep);
  }, [trackio?.url, run?.id, experiment.projectId]);
  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <div className="flex shrink-0 items-center gap-2 border-b border-border-variant px-2 py-1.5">
        {onBack && <IconButton label="Back to experiments" onClick={onBack}><ArrowLeft size={15} /></IconButton>}
        <IdentityGlyph seed={configSeed(experiment.command, experiment.config)} size={14} className="text-text" />
        <span className="min-w-0 flex-1 truncate text-sm font-medium">{experiment.title}</span>
        {run && active && (
          <Button onClick={() => api.cancelRun(run.id).then(() => setStopError(null), (e: Error) => setStopError(e.message))} className="h-7 px-2 text-xs">
            <Square size={11} /> {run.cancelRequested ? "Stopping…" : "Stop"}
          </Button>
        )}
        {run && tools.data?.trackio.installed && metrics.length > 0 && !active && (
          <Button onClick={() => (trackio ? setTrackio(null) : void showTrackio())} className="h-7 px-2 text-xs">{trackio ? "Log" : "trackio"}</Button>
        )}
        {runs.data && runs.data.length > 1 && (
          <select aria-label="Run" value={run?.id} onChange={(e) => setSelected(e.target.value)} className="rounded border border-border bg-background px-1.5 py-0.5 text-xs">
            {runs.data.map((r) => <option key={r.id} value={r.id}>{new Date(r.startedAt).toLocaleString()} · {r.status}</option>)}
          </select>
        )}
      </div>
      {run ? (
        <>
          <div className="flex shrink-0 flex-wrap items-center gap-x-4 gap-y-1 px-3 py-2 text-xs text-subtext">
            <StatusDot status={run.status} />
            <span>rev {run.sourceRev?.slice(0, 8) ?? "none"}{run.manifest.source?.dirty ? " + uncommitted" : ""}</span>
            {run.manifest.seed != null && <span>seed {run.manifest.seed}</span>}
            <span>{run.backend}</span>
            {run.failure && <Marked tone="bad" className="text-text">{run.failure}</Marked>}
            {stopError && <Marked tone="bad" className="text-text">{stopError}</Marked>}
            {metrics.map(([k, v]) => <span key={k} className="font-mono text-text">{k}={String(v)}</span>)}
          </div>
          <Provenance run={run} />
          <InlineError small error={trackio?.error} className="px-3 py-2" />
          {trackio?.url ? (
            <iframe title="trackio" src={trackio.url} sandbox="allow-scripts allow-same-origin" referrerPolicy="no-referrer" className="min-h-0 flex-1 border-0 bg-canvas" />
          ) : (
            <>
            {(earlier ? earlier.from > 0 : log.startsAt > 0) && (
              <div className="flex shrink-0 items-center gap-2 border-b border-border-variant px-3 py-1 text-xs text-subtext">
                <span>{earlier ? "Showing an earlier part of the log." : `This page keeps the newest ${Math.round(LOG_CAP / 1024)} KB of the log.`}</span>
                <Button onClick={() => void showEarlier()} className="h-6 px-2 text-xs">Show earlier</Button>
                {earlier && <Button onClick={() => setEarlier(null)} className="h-6 px-2 text-xs">Back to the newest</Button>}
              </div>
            )}
            {earlier && earlier.from === 0 && (
              <div className="flex shrink-0 items-center gap-2 border-b border-border-variant px-3 py-1 text-xs text-subtext">
                <span>The start of the log.</span>
                <Button onClick={() => setEarlier(null)} className="h-6 px-2 text-xs">Back to the newest</Button>
              </div>
            )}
            {/* U1.3: a named region, focusable so the keyboard can scroll it (axe: scrollable-region-focusable;
                a plain pre may not carry a label, aria-prohibited-attr). Not role="log": that would read
                every new line aloud. */}
            {isLong(text) ? (
              <LongText ref={pre as React.RefObject<HTMLDivElement>} text={text} label="Run log" follow={!earlier} />
            ) : (
              <pre ref={pre as React.RefObject<HTMLPreElement>} role="region" tabIndex={0} aria-label="Run log" className="m-0 min-h-0 flex-1 overflow-auto bg-canvas p-3 font-mono text-xs leading-relaxed whitespace-pre-wrap">{text}</pre>
            )}
            </>
          )}
        </>
      ) : (
        <p className="px-4 text-sm text-subtext">This experiment has not run yet.</p>
      )}
    </div>
  );
}

/** What exactly ran, from the run's write-once manifest. */
function Provenance({ run }: { run: Run }) {
  const m = run.manifest;
  const row = (label: string, value: React.ReactNode) => (
    <div className="flex gap-2"><span className="w-24 shrink-0 text-muted">{label}</span><span className="min-w-0 break-all font-mono text-text">{value}</span></div>
  );
  return (
    <details className="shrink-0 border-b border-border-variant px-3 pb-2 text-xs">
      <summary className="cursor-default py-1 text-subtext">Provenance</summary>
      <div className="flex flex-col gap-1">
        {row("command", m.command ?? run.command)}
        {row("source", `${m.source?.head ?? "no commit"}${m.source?.branch ? ` (${m.source.branch})` : ""}`)}
        {m.source?.dirty && row("changes", `${m.source.status.length} path(s); patch ${m.source.patch ? m.source.patch.sha256.slice(0, 12) : "none"}; untracked ${m.source.untracked.length}`)}
        {row("config", JSON.stringify(m.config ?? {}))}
        {row("environment", `${m.environment?.os ?? ""} ${m.environment?.osVersion ?? ""} ${m.environment?.arch ?? ""} · MROS ${m.environment?.mrosVersion ?? ""}`)}
        {m.environment?.tools && Object.keys(m.environment.tools).length > 0 && row("tools", Object.values(m.environment.tools).join(" · "))}
        {row("injected", m.environment?.injectedKeys?.length ? m.environment.injectedKeys.join(", ") : "none")}
        {run.logSha256 && row("log sha256", run.logSha256)}
      </div>
    </details>
  );
}

function NewExperiment({ projectId, parent, onDone }: { projectId: string; parent: Experiment | null; onDone: () => void }) {
  const client = useQueryClient();
  const [title, setTitle] = useState(parent ? `${parent.title} (variant)` : "");
  const [hypothesis, setHypothesis] = useState("");
  const [command, setCommand] = useState(parent?.command ?? "");
  const [config, setConfig] = useState(parent ? JSON.stringify(parent.config) : "{}");
  const [seed, setSeed] = useState(parent?.seed?.toString() ?? "1");
  const create = useMutation({
    mutationFn: () => {
      const parsed = JSON.parse(config || "{}");
      return api.createExperiment(projectId, { title, hypothesis, command, config: parsed, seed: seed ? Number(seed) : null, parentId: parent?.id ?? null });
    },
    onSuccess: async () => {
      await client.invalidateQueries({ queryKey: ["experiments", projectId] });
      onDone();
    },
  });
  // U1.4: the shared fields (labels at 13 px, fields 32 px tall), their focus rings kept.
  const field = cx("w-full", INPUT);
  const box = "w-full rounded border border-border bg-transparent px-2 py-1.5 text-sm text-text";
  return (
    <form className="flex min-h-0 flex-1 flex-col gap-3 overflow-y-auto p-4" onSubmit={(e) => { e.preventDefault(); create.mutate(); }}>
      <h2 className="m-0 text-base font-semibold">{parent ? `New child of ${parent.slug}` : "New experiment"}</h2>
      <label className={FIELD}>Title<input required value={title} onChange={(e) => setTitle(e.target.value)} className={field} /></label>
      <label className={FIELD}>Hypothesis<textarea rows={2} value={hypothesis} onChange={(e) => setHypothesis(e.target.value)} placeholder="What do you expect, and what would falsify it?" className={box} /></label>
      <label className={FIELD}>Command<input required value={command} onChange={(e) => setCommand(e.target.value)} placeholder="python3 train.py" className={cx(field, "font-mono")} /></label>
      <div className="flex gap-3">
        <label className={cx(FIELD, "flex-1")}>Config (JSON → $MROS_CONFIG)<input value={config} onChange={(e) => setConfig(e.target.value)} className={cx(field, "font-mono")} /></label>
        <label className={cx(FIELD, "w-24")}>Seed<input value={seed} onChange={(e) => setSeed(e.target.value.replace(/[^0-9]/g, ""))} className={cx(field, "font-mono")} /></label>
      </div>
      <InlineError error={create.error} />
      <div className="flex justify-end gap-2">
        <Button variant="ghost" onClick={onDone}>Cancel</Button>
        <Button variant="primary" type="submit" disabled={create.isPending}>Create experiment</Button>
      </div>
    </form>
  );
}

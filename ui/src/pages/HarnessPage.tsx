import { Card } from "../components/Layout";
import { useEffect, useMemo, useState } from "react";
import { evidenceSummary, judgeCaveat, outcomeLine } from "../views/harness";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Check, Play, Power, Square, X } from "lucide-react";
import { api, presence, relativeTime, usd, type Approval, type CanaryConfig, type CanaryResult, type Harness2Evaluation, type Harness2Job, type HarnessDiff, type HarnessVersionSummary, type ImprovementDetail, type ImprovementPreview, type ImprovementRequest, type MeasureConfig, type MeasureResult, type ModelRole, type Provider, type RefineResult, type RoleUsage } from "../api";
import { statusLabel, taskRole, verdictNote, withTaskRole, type TaskRole } from "../improvements";
import { canaryHeadline } from "../canary";
import { HARNESS_CARD_KINDS, harnessStateLine, versionTree, type TreeRow } from "../views/versionGraph";
import { armSkillsLine, countsBeside, countsLine, headline, measureLine, modeName, noResults, SECTIONS, taskbenchEvaluationLine, tasksByRole, titlesByName, type TaskBenchRun } from "../taskbench";
import { seedLine } from "../memory";
import { Button, cx, Empty, PageHeader, StatusDot } from "../ui";
import { ApprovalCard } from "../components/ApprovalCard";
import { InlineError } from "../components/InlineError";
import { Mark as ToneMark, Marked, type Tone } from "../components/Mark";
import { usePresenceWhy } from "../components/PresenceWhy";
import { isLong, LongText } from "../components/LongText";
// U2.2's explanation, shared from U2.5: given whole, split at its first sentence where it is drawn.
import { Explained } from "../components/Explained";
// U2.7: the shared line (this page has a component of that name, its own line's reader).
import { StateLine as SharedLine } from "../components/StateLine";

// U1.4: a field's box (Design A): no element removes its focus ring.
const FIELD_BOX = "rounded border border-border bg-transparent px-2 py-1 text-sm text-text";

/** A harness version's status, which isn't one of Design A's states: its word in the text color,
 *  after a mark when evaluated (a check, in ink) or rejected (a red cross); a draft, or none, muted. */
function VersionStatus({ status, className }: { status: string | null; className?: string }) {
  const word = status ?? "no status";
  if (status === "evaluated") return <Marked tone="ok" className={className} data-version-status={word}>{word}</Marked>;
  if (status === "rejected") return <Marked tone="bad" className={className} data-version-status={word}>{word}</Marked>;
  return <span className={cx("text-subtext", className)} data-version-status={word}>{word}</span>;
}

const MODE_NAMES: Record<string, string> = { agg: "Parallel recursion", seq: "Sequential recursion" };

const STEPS = [
  "Select a task suite and the current harness version",
  "Run the baseline under the fixed evaluator",
  "Propose candidate harness edits",
  "Probe candidates with controlled execution",
  "Compose a candidate harness from winning edits",
  "Evaluate on held-out tasks",
  "Record each candidate's repairs and regressions",
  "Propose a version for adoption",
  "Promote under the approval policy, with rollback",
];

export function HarnessPage() {
  // U2.2 (docs/U2-2-HARNESS-EVOLUTION.md §2): the line of state; the versions and their lineage first, then the
  // requests, then the measurements; the deterministic pipeline check and how it all works last, each behind a
  // disclosure whose summary line says its state.
  return (
    <>
      <PageHeader title="Harness Evolution" subtitle="Evidence-based improvement of agent harnesses with Google Harness² (Propose–Probe–Compose)." />
      <StateLine />
      <section className="mt-6">
        <h2 className="mt-0 mb-2 text-xl font-semibold">Model-backed harness improvement</h2>
        <div className="mb-6 rounded-xl border border-border-variant px-6 py-4 text-base">
          <span className="font-medium">No harness version is claimed to be better.</span> A measured rollout measures cost only. A refinement run reports a held-out difference with its sample size, and an improvement is claimed only after the baseline and the adopted harness are both evaluated on held-out tasks.
        </div>
        <VersionsSection />
        <ImprovementSection />
        <MeasureSection />
        <CanarySection />
      </section>
      <DemoSection />
      <section className="mt-10" aria-labelledby="he-how">
        <h2 id="he-how" className="mt-0 mb-2 text-xl font-semibold">How harness improvement works</h2>
        <details className="rounded-xl border border-border-variant px-6 py-4" data-he-how>
        <summary className="cursor-pointer text-sm text-subtext">The workflow's {STEPS.length} steps, and the integrity rules</summary>
        <h3 className="mt-4 mb-3 text-base font-semibold">Workflow</h3>
        <ol className="m-0 mb-6 flex list-none flex-col rounded-xl border border-border-variant p-0">
          {STEPS.map((step, i) => (
            <li key={step} className="flex items-center gap-4 border-b border-border-variant px-5 py-2.5 last:border-b-0">
              <span className="inline-flex size-6 shrink-0 items-center justify-center rounded-full bg-surface text-sm text-subtext">{i + 1}</span>
              <span className="text-base">{step}</span>
            </li>
          ))}
        </ol>
        <h3 className="mt-0 mb-3 text-base font-semibold">Integrity rules</h3>
        <ul className="m-0 flex flex-col gap-2 ps-5 text-base leading-relaxed">
          <li>The evaluator and its scoring code live outside every candidate harness and are not editable by the optimiser.</li>
          <li>Held-out tasks are never shown to candidates during Propose or Probe.</li>
          <li>Every candidate, score and cost is recorded, including failures and regressions.</li>
          <li>Promotion requires approval, and the previous version stays available for rollback.</li>
        </ul>
        </details>
      </section>
    </>
  );
}

/** U2.2: the page's line of state, from the reads its sections make (docs/U2-2-HARNESS-EVOLUTION.md §2). */
function StateLine() {
  const versions = useQuery({ queryKey: ["harness-versions"], queryFn: api.harnessVersions });
  const profiles = useQuery({ queryKey: ["profiles"], queryFn: api.profiles });
  const approvals = useQuery({ queryKey: ["approvals"], queryFn: api.approvals });
  if (!versions.data || !profiles.data || !approvals.data) return <p className="mt-0 mb-0 text-base text-subtext" data-state-line>Reading the versions…</p>;
  const line = harnessStateLine({
    statuses: versions.data.map((v) => v.status),
    running: profiles.data.filter((p) => p.active).length,
    waiting: approvals.data.filter((a) => a.status === "pending" && HARNESS_CARD_KINDS.includes(a.kind)).length,
  });
  return <SharedLine className="mt-0 mb-0">{line}</SharedLine>;
}

function DemoSection() {
  const client = useQueryClient();
  const status = useQuery({ queryKey: ["harness2-status"], queryFn: api.harness2Status, refetchInterval: 10_000 });
  const jobs = useQuery({
    queryKey: ["harness2-jobs"],
    queryFn: api.harness2Jobs,
    refetchInterval: (q) => (q.state.data?.some((j) => j.run.status === "running" || j.run.status === "queued") ? 1500 : 10_000),
  });
  const refresh = () => Promise.all([client.invalidateQueries({ queryKey: ["harness2-status"] }), client.invalidateQueries({ queryKey: ["harness2-jobs"] })]);
  const worker = useMutation({ mutationFn: api.harness2Worker, onSettled: refresh });
  const launch = useMutation({ mutationFn: () => api.harness2Demo(2, "both"), onSettled: refresh });
  const s = status.data;
  const running = s?.colima.running ?? false;
  const active = jobs.data?.find((j) => j.run.status === "running" || j.run.status === "queued");
  const newest = jobs.data?.[0];
  return (
    <section className="mt-10" aria-labelledby="he-demo">
      <h2 id="he-demo" className="mt-0 mb-2 text-xl font-semibold">Deterministic pipeline check</h2>
      {/* U2.2: behind a disclosure, last on the page; its summary line says the worker's state and the newest run's. */}
      <details className="rounded-xl border border-border-variant px-6 py-4" data-he-demo>
      <summary className="cursor-pointer text-sm text-subtext" data-demo-state>
        {s ? `Colima worker ${running ? "running" : s.colima.installed ? "stopped" : "not installed"}` : "Reading the worker…"} · {newest ? `the newest demo run ${newest.run.status}, ${relativeTime(newest.run.startedAt)}` : "no demo run yet"}
      </summary>
      <p className="mt-4 mb-4 text-base leading-relaxed text-subtext">
        The official <code className="font-mono text-sm">harness2-demo</code> runs real Python executions of each harness, but its proposer and selector are scripted. It verifies the Harness² pipeline and this integration. <span className="text-text">It is not evidence that an AI agent learned anything.</span>
      </p>
      <div className="mb-6 rounded-xl border border-border-variant p-5">
        <div className="flex flex-wrap items-center gap-3">
          {/* U1.4: a worker's running isn't one of Design A's states: a check mark (in ink) before its words. */}
          <span className="inline-flex items-center gap-1.5 text-base font-medium" data-worker={running ? "running" : "stopped"}>{running && <ToneMark tone="ok" />}Colima worker {running ? "running" : s?.colima.installed ? "stopped" : "not installed"}</span>
          {s?.engine && <span className="text-sm text-subtext">docker {s.engine}</span>}
          <span className="flex-1" />
          {running ? (
            <Button onClick={() => worker.mutate("stop")} disabled={worker.isPending || !!active}><Power size={14} /> Stop worker</Button>
          ) : (
            <Button onClick={() => worker.mutate("start")} disabled={worker.isPending || !s?.colima.installed}><Power size={14} /> {worker.isPending ? "Starting…" : "Start worker"}</Button>
          )}
          <Button variant="primary" onClick={() => launch.mutate()} disabled={!running || launch.isPending || !!active}><Play size={14} /> Run demo (k=2, both modes)</Button>
        </div>
        <div className="mt-3 grid grid-cols-[110px_1fr] gap-x-3 gap-y-1 text-sm">
          <span className="text-muted">Harness² source</span>
          {/* A path under your home folder: masked in U1's reference images (data-private-path). */}
          <span className="font-mono break-all" data-private-path>{s?.source.path} @ {s?.source.commit?.slice(0, 12) ?? "?"}{s?.source.uncommittedPaths ? ` (${s.source.uncommittedPaths} uncommitted paths, not used)` : ""}</span>
          <span className="text-muted">Isolation</span>
          <span>{s ? Object.entries(s.isolation).map(([k, v]) => `${k}: ${v}`).join(" · ") : ""}</span>
          <span className="text-muted">VM</span>
          <span className="font-mono text-xs">colima {s?.startArgs.join(" ")}</span>
        </div>
        <InlineError error={worker.error ?? launch.error} className="mt-3" />
      </div>
      {jobs.data?.length ? jobs.data.map((job) => <JobCard key={job.run.id} job={job} />) : <Empty>No demo runs yet.</Empty>}
      </details>
    </section>
  );
}

function JobCard({ job }: { job: Harness2Job }) {
  const [showLog, setShowLog] = useState(false);
  const log = useQuery({ queryKey: ["harness2-log", job.run.id, job.run.status], queryFn: () => api.runLog(job.run.id, 0), enabled: showLog || job.run.status === "running" });
  const { run, evaluation } = job;
  const seconds = run.finishedAt ? Math.round((run.finishedAt - run.startedAt) / 1000) : null;
  return (
    <article className="mb-6 rounded-xl border border-border-variant">
      <header className="flex flex-wrap items-center gap-3 border-b border-border-variant px-5 py-3">
        <StatusDot status={run.status} />
        <span className="text-base">{job.experiment.title}</span>
        <span className="font-mono text-xs text-subtext tabular-nums">{relativeTime(run.startedAt)}{seconds !== null ? ` · ${seconds}s` : ""}{run.exitCode !== null ? ` · exit ${run.exitCode}` : ""}</span>
        <span className="flex-1" />
        {(run.status === "running" || run.status === "queued") && <Button onClick={() => void api.cancelRun(run.id)} className="h-7 px-2 text-xs"><Square size={11} /> Stop</Button>}
        <Button variant="ghost" onClick={() => setShowLog((v) => !v)} className="h-7 px-2 text-xs">{showLog ? "Hide log" : "Log"}</Button>
      </header>
      {(showLog || run.status === "running") && (
        <pre className="m-0 max-h-64 overflow-auto border-b border-border-variant bg-canvas px-5 py-3 font-mono text-xs leading-relaxed whitespace-pre-wrap">{log.data?.text ?? "…"}</pre>
      )}
      {run.status !== "done" && <InlineError error={run.failure} className="px-5 py-3" />}
      {evaluation && (evaluation.error ? <InlineError error={`Could not evaluate the output: ${evaluation.error}`} className="px-5 py-3" /> : <Results evaluation={evaluation} />)}
    </article>
  );
}

function Correct({ ok }: { ok: boolean }) {
  return ok ? <Check size={14} className="inline text-green" aria-label="correct" /> : <X size={14} className="inline text-red" aria-label="incorrect" />;
}

function Results({ evaluation: e }: { evaluation: Harness2Evaluation }) {
  return (
    <div className="px-5 py-4">
      <p className="mt-0 mb-3 rounded-md bg-surface px-3 py-2 text-sm leading-relaxed">
        <span className="font-medium">Deterministic demo, not model-backed.</span> {e.claim}
      </p>
      <div className="mb-4 grid grid-cols-[repeat(auto-fill,minmax(220px,1fr))] gap-3">
        {Object.entries(e.summary).map(([mode, s]) => (
          <div key={mode} className="rounded-xl border border-border-variant p-4">
            <div className="text-sm text-subtext">{MODE_NAMES[mode] ?? mode}</div>
            <div className="mt-1 text-base">Base harness: <span className="font-mono">{s.baseCorrectRuns}/{s.baseRuns}</span> executions correct</div>
            <div className="text-base">Adopted harness: <span className="font-mono">{s.chosenCorrect}/{s.tasks}</span> tasks correct</div>
          </div>
        ))}
        <div className="rounded-xl border border-border-variant p-4 text-sm leading-relaxed text-subtext">
          <div>{e.done} done · {e.failed} failed</div>
          <div>{e.executions} executions · {e.editorCalls} scripted editor calls</div>
          <div>Model cost ${e.costUsd.toFixed(2)}</div>
          <div className="font-mono text-xs">{e.evaluator}</div>
        </div>
      </div>
      {e.tasks.map((t) => (
        <div key={t.task} className="mb-4 rounded-xl border border-border-variant">
          <div className="flex flex-wrap items-center gap-3 border-b border-border-variant px-4 py-2 text-sm">
            <span className="font-medium">{t.task}</span>
            <span className="text-subtext">expected <span className="font-mono text-text">{t.expected}</span> (computed by MROS from ledger.csv)</span>
            <span className="text-subtext">library entries at start: {Object.entries(t.libraryEntriesBefore ?? {}).map(([m, n]) => `${m} ${n}`).join(", ")}</span>
          </div>
          <div className="px-4 py-2 text-sm">
            <span className="text-muted">Base:</span>{" "}
            {t.base.map((b) => <span key={b.label} className="me-3 font-mono">{b.label} {b.answer} <Correct ok={b.correct} /></span>)}
          </div>
          {Object.entries(t.modes).map(([mode, m]) => (
            <div key={mode} className="border-t border-border-variant px-4 py-2 text-sm">
              <div className="mb-1 text-muted">{MODE_NAMES[mode] ?? mode}</div>
              <div className="mb-1">
                Adopted <span className="font-mono">{m.chosen.label}</span>: <span className="font-mono">{m.chosen.answer}</span> <Correct ok={m.chosen.correct} />
                <span className="ms-3 text-subtext">candidates correct {m.candidates.filter((c) => c.correct).length}/{m.candidates.length}</span>
              </div>
              {m.change.length > 0 && (
                <pre className="my-1 overflow-x-auto rounded-md bg-canvas px-3 py-2 font-mono text-xs leading-relaxed">
                  {m.change.map((line, i) => <div key={i} data-diff={line.startsWith("-") ? "removed" : line.startsWith("+") ? "added" : "same"} className={cx("border-l-2 ps-1", line.startsWith("-") ? "border-red" : line.startsWith("+") ? "border-green" : "border-transparent")}>{line}</div>)}
                </pre>
              )}
              {m.lesson && <div className="text-subtext">Lesson kept in the library: {m.lesson}</div>}
            </div>
          ))}
        </div>
      ))}
      {e.worker && (
        <p className="m-0 text-xs leading-relaxed text-subtext">
          Harness² {e.worker.harness2?.commit?.slice(0, 12)} · image {e.worker.image?.id?.slice(7, 19)} · base {e.worker.image?.base?.split("@")[1]?.slice(0, 19)} · {e.worker.platform} · network none, no mounts, no credentials, non-root
        </p>
      )}
    </div>
  );
}

const ROLES = [
  { id: "executor", label: "Executor", hint: "solves the tasks (OpenCode)" },
  { id: "improver", label: "Improver", hint: "proposes harness edits" },
  { id: "judge", label: "Judge", hint: "scores deliverables" },
] as const;
const EFFORTS = ["minimal", "low", "medium", "high", "xhigh"];

/** H4: improvement requests. Each names what to improve, what its candidates may change and how it runs; each run needs an approval of its own, and a candidate reaches a profile only under H3's adoption approval. */
function ImprovementSection() {
  const client = useQueryClient();
  const catalog = useQuery({ queryKey: ["improvement-catalog"], queryFn: api.improvementCatalog });
  const list = useQuery({
    queryKey: ["improvements"],
    queryFn: api.improvements,
    refetchInterval: (q) => (q.state.data?.improvements.some((i) => i.status === "running") ? 5000 : 30_000),
  });
  const providers = useQuery({ queryKey: ["providers"], queryFn: api.providers });
  const versions = useQuery({ queryKey: ["harness-versions"], queryFn: api.harnessVersions });
  const profiles = useQuery({ queryKey: ["profiles"], queryFn: api.profiles });
  const [draft, setDraft] = useState<ImprovementRequest | null>(null);
  const [preview, setPreview] = useState<ImprovementPreview | null>(null);
  useEffect(() => {
    if (!draft && catalog.data) setDraft(catalog.data.defaults);
  }, [catalog.data, draft]);
  // Checked and priced as it changes; nothing is kept until the request is made.
  useEffect(() => {
    if (!draft) return;
    const t = setTimeout(() => void api.previewImprovement(draft).then(setPreview).catch(() => {}), 250);
    return () => clearTimeout(t);
  }, [draft]);
  const refresh = () => Promise.all([client.invalidateQueries({ queryKey: ["improvements"] }), client.invalidateQueries({ queryKey: ["improvement"] }), client.invalidateQueries({ queryKey: ["providers"] })]);
  const create = useMutation({ mutationFn: () => api.createImprovement(draft!), onSuccess: refresh });
  if (!draft || !catalog.data) return null;
  const set = (patch: Partial<ImprovementRequest>) => setDraft({ ...draft, ...patch });
  const setRole = (role: "executor" | "improver" | "judge", patch: Partial<ModelRole>) => set({ roles: { ...draft.roles, [role]: { ...draft.roles[role], ...patch } } });
  const benchmark = catalog.data.benchmarks.find((b) => b.id === draft.benchmark);
  const modelApis = (providers.data?.providers ?? []).filter((p) => p.kind === "model-api");
  const setUp = (profiles.data ?? []).filter((p) => p.setUp && p.verified);
  const profile = setUp.find((p) => p.id === draft.profileId);
  const editableRoles = catalog.data.roles.filter((r) => r !== "plugin");
  const e = preview?.estimate;
  const valid = preview?.valid ?? null;
  const field = FIELD_BOX;
  return (
    <div className="mb-6 rounded-xl border border-border-variant px-6 py-4">
      <h3 className="mt-0 mb-1 text-base font-semibold">Improvement requests</h3>
      <Explained
        about="improvement requests"
        text="A request names the harness version to improve and the agent profile it is for, which parts its candidates may change, and how the benchmark runs. Harness² adapts the version on the development tasks; then the version and each adopted candidate run on held-out tasks the improver never saw, judged apart from every agent. Each run needs your approval, and nothing reaches a profile without its own adoption approval."
      />
      {/* After U1: the field column may shrink to the card, as the canary forms' do (U1.6). With 1fr alone it held
          the width of its widest menu: a version named in 108 characters ran the form past its card in your window. */}
      <div className="grid grid-cols-[8rem_minmax(0,1fr)] items-start gap-x-3 gap-y-2 text-sm [&>span:nth-child(odd)]:pt-1.5">
        <span className="text-subtext">Benchmark</span>
        <span className="flex flex-col gap-1">
          <select aria-label="Benchmark" value={draft.benchmark} onChange={(ev) => set({ benchmark: ev.target.value })} className={field}>
            {catalog.data.benchmarks.filter((b) => !b.fromDraft).map((b) => <option key={b.id} value={b.id} disabled={!b.supported}>{b.name}{b.supported ? "" : " (not supported yet)"}</option>)}
          </select>
          <span className="text-xs text-subtext">{benchmark?.note}</span>
          {catalog.data.benchmarks.some((b) => b.fromDraft) && <span className="text-xs text-subtext">TaskBench requests, on your agents' own turns, are made from a draft on the Agent Control Center (a ticket's "Improve from this failure", or a proposal's "Draft an improvement request").</span>}
        </span>
        <span className="text-subtext">For</span>
        <span className="flex flex-col gap-1">
          <select aria-label="Agent profile" value={draft.profileId ?? ""} onChange={(ev) => set({ profileId: ev.target.value || null, targetVersionId: ev.target.value ? null : draft.targetVersionId })} className={field}>
            <option value="">No agent profile (a harness version only)</option>
            {setUp.map((p) => <option key={p.id} value={p.id}>{p.name}</option>)}
          </select>
          <span className="text-xs text-subtext">Only a request for a profile can hand a candidate to it, under its own adoption approval. Profiles appear here once set up (Agent Control Center).</span>
        </span>
        <span className="text-subtext">Version to improve</span>
        <span className="flex flex-col gap-1">
          {profile ? (
            <span>The version {profile.name} runs when the request is made: “{profile.active?.version.name}” ({profile.active?.version.digest?.slice(0, 12)})</span>
          ) : (
            <select aria-label="Version to improve" value={draft.targetVersionId ?? ""} onChange={(ev) => set({ targetVersionId: ev.target.value || null })} className={field}>
              <option value="">The benchmark's own base harness</option>
              {(versions.data ?? []).filter((v) => v.verified && v.status !== "rejected").map((v) => <option key={v.id} value={v.id}>{v.name} · {v.digest.slice(0, 12)}</option>)}
            </select>
          )}
          <span className="text-xs text-subtext">The sweep's base rollouts, every candidate and the held-out base arm use it.</span>
        </span>
        <span className="text-subtext">Candidates may change</span>
        <span className="flex flex-col gap-1">
          <span className="flex flex-wrap gap-x-3 gap-y-1">
            {editableRoles.map((role) => (
              <label key={role} className="flex items-center gap-1 text-xs">
                <input type="checkbox" checked={draft.editable.includes(role)} onChange={(ev) => set({ editable: ev.target.checked ? [...draft.editable, role] : draft.editable.filter((r) => r !== role) })} />
                {role}
              </label>
            ))}
          </span>
          <span className="text-xs text-subtext">Harness²'s improver is not told this: a candidate that changes anything else gets no held-out rollouts and cannot be adopted through the request, so a run can end with nothing to adopt. Plugins are never adopted.</span>
        </span>
        {ROLES.map((r) => (
          <RoleRow key={r.id} label={r.label} hint={r.hint} role={draft.roles[r.id]} providers={modelApis} field={field} onChange={(patch) => setRole(r.id, patch)} />
        ))}
        <span className="text-subtext">Tasks</span>
        <span className="flex flex-col gap-1">
          <table className="w-full border-collapse text-xs [&_td]:pe-3 [&_th]:pe-3">
            <thead>
              <tr className="text-left text-subtext"><th className="font-normal">Task</th><th className="font-normal">Rubrics</th><th className="font-normal">Measured rollout</th><th className="font-normal">Role</th></tr>
            </thead>
            <tbody>
              {(benchmark?.tasks ?? []).map((t) => (
                <tr key={t.id} className="border-t border-border-variant">
                  <td className="py-0.5 font-mono break-all">{t.id}</td>
                  <td>{t.rubrics}</td>
                  <td>{t.measuredUsd !== null && t.measuredUsd !== undefined ? usd(t.measuredUsd) : <span className="text-subtext">not measured</span>}</td>
                  <td>
                    <select aria-label={`Role of ${t.id}`} value={taskRole(draft, t.id)} onChange={(ev) => setDraft(withTaskRole(draft, t.id, ev.target.value as TaskRole))} className={field}>
                      <option value="">—</option><option value="development">develop on</option><option value="held-out">hold out</option>
                    </select>
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
          <span className="flex flex-wrap items-center gap-2 text-xs">
            The improver never sees the held-out tasks. Each runs
            <input aria-label="Held-out repeats" type="number" min={1} max={4} value={draft.repeats} onChange={(ev) => set({ repeats: Number(ev.target.value) })} className={cx(field, "w-14")} /> time(s) per harness.
          </span>
        </span>
        <span className="text-subtext">Recursion</span>
        <span className="flex items-center gap-2">
          <select aria-label="Recursion mode" value={draft.mode} onChange={(ev) => set({ mode: ev.target.value })} className={field}>
            <option value="parallel">parallel</option><option value="sequential">sequential</option><option value="both">both</option>
          </select>
          budget k =
          <select aria-label="Recursion budget k" value={draft.k} onChange={(ev) => set({ k: Number(ev.target.value) })} className={field}>
            {[1, 2, 3, 4].map((k) => <option key={k} value={k}>{k}</option>)}
          </select>
        </span>
        <span className="text-subtext">Spending limit</span>
        <span className="flex items-center gap-2">
          $<input aria-label="Spending limit in dollars" type="number" min={0.01} step={0.5} value={draft.limits.usd} onChange={(ev) => set({ limits: { ...draft.limits, usd: Number(ev.target.value) } })} className={cx(field, "w-24")} />
          <span className="text-xs text-subtext">per run, split across the roles below; the gateway stops each role at its share</span>
        </span>
        <span className="text-subtext">Limits</span>
        <span className="flex flex-wrap items-center gap-2">
          stop after
          <input aria-label="Wall-clock limit in minutes" type="number" min={15} max={720} step={15} value={draft.limits.wallClockMinutes} onChange={(ev) => set({ limits: { ...draft.limits, wallClockMinutes: Number(ev.target.value) } })} className={cx(field, "w-20")} /> min
          <label className="flex items-center gap-1 text-xs">
            <input type="checkbox" checked={draft.allowIncomplete} onChange={(ev) => set({ allowIncomplete: ev.target.checked })} />
            start even if the estimate exceeds the limit (the run may end incomplete)
          </label>
        </span>
        <span className="text-subtext">Contributor</span>
        <label className="flex items-center gap-2">
          <input type="checkbox" checked={draft.contributorOptIn} onChange={(ev) => set({ contributorOptIn: ev.target.checked })} />
          <span className="text-xs">Allow contributor-mode models, which let Meta train on your prompts and completions</span>
        </label>
      </div>
      <InlineError error={valid} className="mt-2" />

      {e && (
        <>
          <h3 className="mt-5 mb-2 text-base font-semibold">Estimate for one run</h3>
          <div className="rounded-lg bg-surface px-3 py-2 text-sm">
            <div>
              {e.counts.trainRollouts} sweep rollouts and {e.counts.improverCalls} improver sessions; {e.counts.heldOutRollouts} held-out rollouts ({e.counts.arms} harnesses); {e.counts.judgedRollouts} rollouts judged in {e.counts.judgeCalls} calls.
            </div>
            <div className="mt-1">
              Executor {usd(e.byRole.executor)} · improver {usd(e.byRole.improver)} (a guess) · held-out executor {usd(e.byRole.heldOut)} · judge {usd(e.byRole.judge)} ·{" "}
              <strong>expected {usd(e.expectedUsd)}</strong> against a {usd(e.spendLimitUsd)} limit
              {!e.fitsLimit && <> — <Marked tone="warn">expected to reach the limit, so the run would stop early and be reported incomplete</Marked></>}
            </div>
            <div className="mt-1">Shares of the limit: {Object.entries(e.shares).map(([role, share]) => `${role} ${usd(share)}`).join(" · ")}</div>
            <div className="mt-1 text-xs text-subtext">{e.basis}</div>
          </div>
        </>
      )}
      {preview?.preconditions && preview.preconditions.length > 0 && (
        <>
          <h3 className="mt-5 mb-2 text-base font-semibold">Before a run can start</h3>
          <ul className="m-0 flex list-none flex-col gap-1 p-0 text-sm">
            {preview.preconditions.map((p) => (
              <li key={p.id} className="flex items-start gap-2">
                {p.ok ? <Check size={15} className="mt-0.5 shrink-0 text-green" /> : <X size={15} className="mt-0.5 shrink-0 text-red" />}
                <span className="min-w-0 wrap-break-word"><span className="font-medium">{p.id}</span> — {p.detail}</span>
              </li>
            ))}
          </ul>
        </>
      )}
      <div className="mt-4 flex flex-wrap items-center gap-2">
        <Button variant="primary" disabled={!!valid || create.isPending} onClick={() => create.mutate()}>Make the request ({usd(draft.limits.usd)} limit per run)</Button>
        <Button variant="ghost" onClick={() => setDraft(catalog.data.defaults)}>Back to the saved settings</Button>
        <span className="text-xs text-subtext">Making it asks for its first run's approval; nothing runs or spends until you approve and start it.</span>
      </div>
      <InlineError error={create.error} className="mt-2" />
      {create.data?.approvalError && <p className="mt-2 mb-0 text-sm"><Marked tone="warn">Made, but its approval cannot be asked for yet: {create.data.approvalError}</Marked></p>}
      {(list.data?.improvements ?? []).length > 0 && (
        <div className="mt-4 flex flex-col gap-3">
          {list.data!.improvements.map((i) => <ImprovementCard key={i.id} id={i.id} />)}
        </div>
      )}
      {(list.data?.earlierRuns ?? []).length > 0 && (
        <>
          <h3 className="mt-6 mb-2 text-base font-semibold">Earlier refinement runs</h3>
          <p className="mt-0 mb-2 text-xs text-subtext">Runs made before improvement requests existed. Their harnesses are in the registry like any other.</p>
          <div className="flex flex-col gap-3">
            {list.data!.earlierRuns.map((r) => <RefineCard key={r.run.id} result={r} />)}
          </div>
        </>
      )}
    </div>
  );
}

/** One request: where it stands, its approval, its runs and its candidates. */
function ImprovementCard({ id }: { id: string }) {
  const client = useQueryClient();
  const q = useQuery({ queryKey: ["improvement", id], queryFn: () => api.improvement(id), refetchInterval: (q) => (q.state.data?.improvement.status === "running" ? 5000 : 30_000) });
  const refresh = () => Promise.all([client.invalidateQueries({ queryKey: ["improvements"] }), client.invalidateQueries({ queryKey: ["improvement", id] }), client.invalidateQueries({ queryKey: ["providers"] })]);
  const approve = useMutation({ mutationFn: (approvalId: string) => api.approve(approvalId), onSuccess: refresh });
  const ask = useMutation({ mutationFn: () => api.requestApproval({ kind: "improvement-run", improvementId: id }), onSuccess: refresh });
  const start = useMutation({ mutationFn: (approvalId: string) => api.startImprovement(id, approvalId), onSuccess: refresh });
  // Once cancelled, what the other buttons last said no longer applies.
  const cancel = useMutation({ mutationFn: () => api.cancelImprovement(id), onSuccess: () => { approve.reset(); ask.reset(); start.reset(); void refresh(); } });
  if (q.error) return <div className="rounded-xl border border-border-variant px-4 py-3"><InlineError error={`${id}: ${(q.error as Error).message}`} /></div>;
  const d = q.data;
  if (!d) return null;
  const i = d.improvement;
  const pending = d.approvals.find((a) => a.status === "pending");
  const ready = d.approvals.find((a) => a.status === "approved");
  const running = i.status === "running";
  const error = approve.error ?? ask.error ?? start.error ?? cancel.error;
  return (
    <div className="rounded-xl border border-border-variant px-4 py-3 text-sm">
      <div className="flex flex-wrap items-center gap-2">
        <span className="font-medium">{d.profile ? `${d.profile.name}: ` : ""}{i.target}</span>
        <span className="text-subtext">· {statusLabel(i.status)} · may change {i.editable.join(", ")} · spent <span className="font-mono">{usd(i.spentUsd)}</span> · <span className="font-mono">{usd(i.limitUsd)}</span> limit per run · <span className="font-mono tabular-nums">{relativeTime(i.createdAt)}</span></span>
      </div>
      {d.request.frozen ? (
        <div className="mt-1 text-xs">
          <div className="font-mono text-xs text-subtext">{i.id} · TaskBench, from draft {d.request.frozen.draft.slice(0, 16)}{d.request.frozen.restsOnOneCase && " · rests on one case"}</div>
          {tasksByRole(d.request.frozen, d.request.tasks).map((r) => (
            <div key={r.role}>
              <span className="text-subtext">{r.label}: </span>
              {r.tasks.map((t, n) => <span key={t.assignment}>{n > 0 && "; "}“{t.title}”{t.failedOn && <span className="text-subtext"> (failed on {t.failedOn})</span>}{t.exposed && <> <Marked tone="warn">(not independent: {t.exposed})</Marked></>}</span>)}
            </div>
          ))}
          {d.request.tasks.heldOut.length === 0 && <div><Marked tone="warn">No held-out task: a run can show repair only, never an improvement.</Marked></div>}
          {d.request.frozen.refused.map((r) => <div key={r.assignment} className="text-subtext">Left out ({r.role}): {r.assignment.slice(0, 16)}: {r.why}</div>)}
        </div>
      ) : (
        <div className="mt-0.5 font-mono text-xs text-subtext">{i.id} · held out {d.request.tasks.heldOut.join(", ")}</div>
      )}
      {pending && (
        <div className="mt-2">
          {/* The shared approval card (U1.4, §4): Approve approves its run, as before; this page offers no Decline, as before. */}
          <ApprovalCard
            approval={pending} presence={presence} approveLabel={<><Check size={15} aria-hidden="true" /> Approve its run ({usd(pending.maxUsd)})</>}
            onApprove={() => approve.mutate(pending.id)} declineNeedsPresence={false} approving={approve.isPending} data-run-card={pending.id}
          />
        </div>
      )}
      <div className="mt-2 flex flex-wrap items-center gap-2">
        {ready && !running && <Button variant="primary" disabled={start.isPending} onClick={() => start.mutate(ready.id)}><Play size={15} /> Start the run</Button>}
        {!pending && !ready && !running && i.status !== "cancelled" && <Button disabled={ask.isPending} onClick={() => ask.mutate()}>Ask to approve a run ({usd(i.limitUsd)} limit)</Button>}
        {i.status !== "cancelled" && <Button variant="ghost" disabled={cancel.isPending} onClick={() => cancel.mutate()}><Square size={13} /> {running ? "Cancel its run" : "Cancel the request"}</Button>}
      </div>
      <InlineError error={error} className="mt-2" />
      {d.runs.map((r) => <div key={r.run.id} className="mt-3"><RefineCard result={r} titles={titlesByName(r.taskbench?.turns, d.request.frozen)} /></div>)}
      {d.candidates.length > 0 && <Candidates detail={d} />}
    </div>
  );
}

/** A request's candidates, each checked against what the request lets it change, and the handoff to H3's adoption approval. */
function Candidates({ detail: d }: { detail: ImprovementDetail }) {
  const client = useQueryClient();
  const [asked, setAsked] = useState<Approval | null>(null);
  const approvals = useQuery({ queryKey: ["approvals"], queryFn: api.approvals });
  const refresh = () => Promise.all(["improvements", "improvement", "providers", "profiles", "profile", "harness-versions", "approvals"].map((key) => client.invalidateQueries({ queryKey: [key] })));
  const ask = useMutation({ mutationFn: (versionId: string) => api.adoptCandidate(d.improvement.id, versionId), onSuccess: (r) => { setAsked(r.approval ?? null); void refresh(); } });
  const adopt = useMutation({
    mutationFn: async (a: Approval) => {
      await api.approve(a.id);
      return api.adoptCandidate(d.improvement.id, String(a.subject.version), a.id);
    },
    onSuccess: () => { setAsked(null); void refresh(); },
  });
  // Declining denies the adoption approval it asked for: a decision, recorded, not a hidden card.
  const decline = useMutation({ mutationFn: (a: Approval) => api.deny(a.id), onSuccess: () => { setAsked(null); void refresh(); } });
  const error = ask.error ?? adopt.error ?? decline.error;
  // U1.4 (HE-129): its pending adoption card from MROS's list, so it survives a reload: a card for this
  // request's profile and one of its candidates' versions, whichever page asked for it; else the one
  // just asked for here, unless it was decided elsewhere.
  const listed = (approvals.data ?? []).find((a) => {
    const subject = (a.subject ?? {}) as { profile?: unknown; version?: unknown };
    return a.status === "pending" && a.kind === "harness-adoption" && !!d.profile && subject.profile === d.profile.id && d.candidates.some((c) => c.versionId === subject.version);
  });
  const decidedElsewhere = !!asked && (approvals.data ?? []).some((a) => a.id === asked.id && a.status !== "pending");
  const card = listed ?? (decidedElsewhere ? null : asked);
  return (
    <div className="mt-3">
      <div className="font-medium">Candidates, checked against the request</div>
      <table className="mt-1 w-full border-collapse text-xs [&_td]:pe-3 [&_th]:pe-3">
        <tbody>
          {d.candidates.map((c) => {
            const held = c.heldOut[c.heldOut.length - 1];
            return (
              <tr key={`${c.runId}/${c.task}/${c.mode}/${c.stage}`} className="border-t border-border-variant align-top">
                <td className="py-1 pe-2">
                  <span className="font-mono">{c.stage}</span> · {c.digest.slice(0, 12)}{c.adopted && " · adopted by the sweep"}
                  <div><VersionStatus status={c.status} />{!c.verified && <> · <Marked tone="bad">does not verify</Marked></>}</div>
                </td>
                <td className="py-1 pe-2">{c.verdict.ok === false ? <Marked tone="bad">{verdictNote(c, d.request.editable)}</Marked> : verdictNote(c, d.request.editable)}</td>
                <td className="py-1 pe-2 text-subtext">
                  {held?.benchmark === "taskbench" ? `held out: ${countsBeside(held)}` : held ? (held.difference !== null && held.difference !== undefined ? `held out ${signed(held.difference)} points vs the base (n = ${held.n})` : `held out ${points(held.meanPoints)} (n = ${held.n})`) : "no held-out scores"}
                  {c.taskbench?.repair && <div>repair: {countsBeside(c.taskbench.repair)}</div>}
                  {c.taskbench?.regression && <div>regression: {countsBeside(c.taskbench.regression)}</div>}
                  {c.taskbench?.exposed && <div><Marked tone="warn">held out though not independent: {countsBeside(c.taskbench.exposed)} (never generalization)</Marked></div>}
                </td>
                <td className="py-1 text-end">
                  {c.adoptable && d.profile && <Button disabled={ask.isPending || !!card} onClick={() => ask.mutate(c.versionId)}>Ask to adopt into {d.profile.name}</Button>}
                </td>
              </tr>
            );
          })}
        </tbody>
      </table>
      {card && (
        <div className="mt-2">
          {/* The shared approval card (U1.4, §4): Approve approves, then adopts the candidate under it, as before;
              Decline needs you at the window here, as before (HE-131). */}
          <ApprovalCard
            approval={card} presence={presence} approveLabel={<><Check size={15} aria-hidden="true" /> Approve and adopt</>}
            onApprove={() => adopt.mutate(card)} onDecline={() => decline.mutate(card)}
            declineNeedsPresence approving={adopt.isPending} declining={decline.isPending} data-adoption-card={card.id}
          />
        </div>
      )}
      <InlineError error={error} className="mt-2" />
      <p className="mt-2 mb-0 text-xs text-subtext">A held-out difference is a measurement with its sample size, not a claim that a version is better. A candidate with no held-out measurement can't be adopted through its request: repair alone is never evidence.</p>
    </div>
  );
}

function points(p: number | null | undefined) {
  return p === null || p === undefined ? "ungraded" : `${p.toFixed(1)}%`;
}

function signed(d: number) {
  return `${d > 0 ? "+" : ""}${d.toFixed(1)}`;
}

function TaskBenchResultsView({ t, titles, status }: { t: TaskBenchRun; titles: Record<string, string>; status: string }) {
  const res = t.results;
  if (!res) {
    return <div className="mt-2 text-xs text-subtext">{noResults(status, t.adopted)}</div>;
  }
  return (
    <div className="mt-2 flex flex-col gap-1">
      <div className="text-xs text-subtext">{headline(res)}</div>
      {SECTIONS.map(({ key, title }) => (res[key] ?? []).length > 0 && (
        <div key={key} className="mt-1">
          <div className="font-medium">{key === "exposed" ? <Marked tone="warn">{title}</Marked> : title}</div>
          {(res[key] ?? []).map((row) => (
            <div key={row.task}>
              {titles[row.task] ? <>“{titles[row.task]}” <span className="font-mono text-xs text-subtext">({row.task})</span></> : <span className="font-mono text-xs">{row.task}</span>}: the base harness {countsLine(row.base)}
              {row.adopted.map((a) => <span key={a.arm}>; adopted harness {a.arm} ({modeName(a.mode)}, from {titles[a.task] ? `“${titles[a.task]}”` : a.task}) {countsLine(a.counts)}</span>)}
              {row.adopted.length === 0 && <span className="text-subtext">; no adopted harness ran on it</span>}
              <span className="text-subtext">{measureLine(row)}</span>
            </div>
          ))}
        </div>
      ))}
      {(res.skipped ?? []).map((s) => <div key={s.arm} className="text-xs"><Marked tone="warn">Adopted harness {s.arm} got no rollouts: {s.why}</Marked></div>)}
      {(res.arms ?? []).filter((a) => a.arm > 0 && armSkillsLine(a)).map((a) => <div key={`skills-${a.arm}`} className="text-xs text-subtext">{armSkillsLine(a)}.</div>)}
      <div className="text-xs text-subtext">{res.note}</div>
    </div>
  );
}

function RefineCard({ result: r, titles = {} }: { result: RefineResult; titles?: Record<string, string> }) {
  const res = r.results;
  const minutes = r.run.finishedAt ? Math.round((r.run.finishedAt - r.run.startedAt) / 60_000) : null;
  const integrity = res?.integrity;
  return (
    <div className="rounded-xl border border-border-variant px-4 py-3 text-sm">
      <div className="flex items-center gap-2">
        <StatusDot status={r.run.status} />
        <span className="font-mono text-xs text-subtext tabular-nums">{relativeTime(r.run.startedAt)}{minutes !== null && ` · ${minutes} min`} · spent {usd(r.spentUsd)} of {usd(r.ceilingUsd)}</span>
      </div>
      {r.outcomeWord && (
        <div className="mt-2" data-outcome={r.outcomeWord.word}>
          <span className="font-semibold">{outcomeLine(r.outcomeWord)}</span>
          {judgeCaveat(r.outcomeWord) && <div className="text-xs text-subtext" data-caveat="judge">{judgeCaveat(r.outcomeWord)}</div>}
        </div>
      )}
      {/* Complete or incomplete: a mark before the words (hues are marks). */}
      <div className={cx("mt-2 flex items-start gap-1", r.outcome.status !== "complete" && r.outcome.status !== "incomplete" && "text-subtext")} data-run-status={r.outcome.status}>
        {r.outcome.status === "complete" && <ToneMark tone="ok" />}
        {r.outcome.status === "incomplete" && <ToneMark tone="warn" />}
        <span>
          <span className="font-medium">{r.outcome.status === "complete" ? "Complete" : r.outcome.status === "incomplete" ? "Incomplete" : r.outcome.status}</span>
          {r.outcome.causes.length > 0 && <>: {r.outcome.causes.join("; ")}</>}
        </span>
      </div>
      {r.taskbench && <TaskBenchResultsView t={r.taskbench} titles={titles} status={r.run.status} />}
      {r.taskbench && seedLine(r.taskbench.memory) && (
        <div className="mt-2 text-xs text-subtext">
          {seedLine(r.taskbench.memory)}
          {r.taskbench.memory?.dropped.map((d) => <div key={d.key} className="ms-4">Left out: “{d.title}” (from run {d.run.slice(0, 16)}): {d.why}.</div>)}
        </div>
      )}
      {res && (
        <div className="mt-2 flex flex-col gap-1">
          <div className="font-medium">Held out: {res.heldOut.tasks.join(", ")}</div>
          {res.heldOut.arms.filter((a) => a.arm > 0).map((arm) => {
            const c = res.heldOut.comparisons.find((x) => x.arm === arm.arm);
            const base = res.heldOut.byArm["0"];
            const mine = res.heldOut.byArm[String(arm.arm)];
            return (
              <div key={arm.arm}>
                {arm.name}:{" "}
                {arm.skip ? <span className="text-subtext">{arm.skip}</span> : (
                  <>
                    {points(mine?.meanPoints)} weighted points against the base harness's {points(base?.meanPoints)}
                    {c?.difference !== null && c?.difference !== undefined && <> — <strong>{signed(c.difference)} points</strong> (primary)</>}
                    {c?.criteriaDifference !== null && c?.criteriaDifference !== undefined && <>; criteria passed {points(mine?.meanCriteria)} against {points(base?.meanCriteria)}, {signed(c.criteriaDifference)} (secondary)</>}
                    <span className="text-subtext"> ({c?.rolloutsPerArm ?? 0} graded rollout(s) against {c?.baseRollouts ?? 0}{(mine?.failed ?? 0) + (base?.failed ?? 0) > 0 && `, ${(mine?.failed ?? 0) + (base?.failed ?? 0)} failed`})</span>
                  </>
                )}
              </div>
            );
          })}
          <div className="text-xs text-subtext">{res.note}</div>
          <div className="mt-2 font-medium">Improvement tasks (diagnostic)</div>
          {res.improvement.tasks.map((t) => (
            <div key={t.task}>
              <span className="font-mono text-xs">{t.task}</span> — base {t.basePoints.map(points).join(", ") || "–"}
              {t.baseCriteria && t.baseCriteria.length > 0 && <> (criteria {t.baseCriteria.map(points).join(", ")})</>}; adopted{" "}
              {Object.entries(t.finals).map(([mode, p]) => `${mode === "agg" ? "parallel" : "sequential"} ${points(p)}${t.finalsCriteria?.[mode] !== undefined ? ` (criteria ${points(t.finalsCriteria[mode])})` : ""}`).join(", ") || "–"}
              {Object.values(t.modes).some((m) => m.fellBack.length > 0) && <> · <Marked tone="warn">stages that fell back: {Object.values(t.modes).flatMap((m) => m.fellBack).join(", ")}</Marked></>}
            </div>
          ))}
          <div className="text-xs text-subtext">{res.improvement.note}</div>
          {res.candidates && res.candidates.length > 0 && (
            <>
              <div className="mt-2 font-medium">Candidates the improver made</div>
              {res.candidates.map((c) => (
                <details key={`${c.task}/${c.mode}/${c.stage}`} className="text-xs">
                  <summary className="cursor-pointer">
                    <span className="font-mono">{c.stage}</span> ({c.mode === "agg" ? "parallel" : "sequential"}, {c.task}){c.accepted === false ? " · fell back" : c.accepted ? " · accepted" : ""}{c.adopted && " · adopted"} — {c.changed.length} file(s) changed: {c.changed.slice(0, 6).join(", ")}{c.changed.length > 6 && "…"}
                  </summary>
                  <pre className="mt-1 max-h-96 overflow-auto rounded bg-surface p-2 font-mono text-xs leading-snug whitespace-pre-wrap">{c.diff || "(no textual change)"}</pre>
                </details>
              ))}
            </>
          )}
          {integrity && (
            <div className={cx("mt-2 flex items-start gap-1 text-xs", !(integrity.possiblyPoisoned.length > 0 || integrity.fingerprintMismatches.length > 0 || !integrity.maskCheck?.ok) && "text-subtext")}>
              {(integrity.possiblyPoisoned.length > 0 || integrity.fingerprintMismatches.length > 0 || !integrity.maskCheck?.ok) && <ToneMark tone="warn" />}
              <span>
                Integrity: masks {integrity.maskCheck?.ok ? "checked" : "not confirmed"}; {integrity.linksRemoved} link(s) removed; judge blinded ({integrity.judgeBlinded});{" "}
                {integrity.fingerprintsVerified.length} adopted-harness fingerprint(s) verified
                {integrity.fingerprintMismatches.length > 0 && `; changed after the sweep: ${integrity.fingerprintMismatches.join(", ")}`}
                {integrity.guardRefusals.length > 0 && `; refused by the guard: ${integrity.guardRefusals.join(", ")}`}
                {integrity.possiblyPoisoned.length > 0 && `; deliverables that address the judge (flagged, not acted on): ${integrity.possiblyPoisoned.join(", ")}`}
              </span>
            </div>
          )}
        </div>
      )}
      {r.taskbench && r.image && (
        <div className="mt-2 text-xs text-subtext">
          Reproducible from: worker image {r.image.tag} ({r.image.digest?.slice(7, 19) ?? "–"}) · evaluation image {r.taskbench.evaluationImage ?? "–"} · each task's snapshot
        </div>
      )}
      {!r.taskbench && (res?.reproducibility || r.image) && (
        <div className="mt-2 text-xs text-subtext">
          Reproducible from: image {r.image?.tag ?? "–"} ({r.image?.digest?.slice(7, 19) ?? "–"}) · job-bench-eval {res?.reproducibility?.["job-bench-eval"]?.slice(0, 12) ?? "–"} · OpenCode {res?.reproducibility?.opencode?.slice(0, 12) ?? "–"} · dataset {res?.reproducibility?.dataset?.slice(0, 12) ?? "–"}
        </div>
      )}
      <RegistryLine result={r} />
      <UsageTable usage={r.usage} />
    </div>
  );
}

/** What the harness registry holds from this run, or a way to import a run that ended before it existed. */
function RegistryLine({ result: r }: { result: RefineResult }) {
  const client = useQueryClient();
  const run = useMutation({
    mutationFn: () => api.importHarnessRun(r.run.id),
    onSuccess: () => Promise.all(["model-config", "improvements", "improvement", "harness-versions"].map((key) => client.invalidateQueries({ queryKey: [key] }))),
  });
  if (r.run.status === "running" || r.run.status === "queued") return null;
  const reg = r.registry;
  if (!reg) {
    return (
      <div className="mt-2 flex flex-wrap items-center gap-2 text-xs">
        <span className="text-subtext">Its harnesses are not in the registry yet.</span>
        <Button disabled={run.isPending} onClick={() => run.mutate()}>Import into the registry</Button>
        <InlineError small error={run.error} />
      </div>
    );
  }
  const created = reg.versions.filter((v) => v.created).length;
  return (
    <div className="mt-2 text-xs text-subtext">
      Registry: {reg.versions.length} harness(es) read from {reg.source}: {created} new version(s), {reg.versions.length - created} already registered; {reg.evaluations.length} score record(s).
      {reg.refused.length > 0 && <> <Marked tone="warn">Not registered: {reg.refused.map((x) => `${x.stage} (${x.reason})`).join("; ")}.</Marked></>}
      {reg.notes.length > 0 && ` ${reg.notes.join("; ")}.`}
    </div>
  );
}

const RAN: Record<string, string> = {
  "this-version": "ran this version (fingerprint checked)",
  "stock-directory": "ran Harness²'s stock directory, which gives OpenCode the same files as this version (it differs only in harness.yaml and README stubs)",
};

function versionNote(v: HarnessVersionSummary) {
  const runs = new Set(v.origins.map((o) => o.runId)).size;
  const held = v.heldOut[v.heldOut.length - 1];
  const parts = [`${v.files} files`, `seen in ${runs} run${runs === 1 ? "" : "s"}`];
  if (v.origins.some((o) => o.adopted)) parts.push("adopted");
  if (held?.benchmark === "taskbench") parts.push(`TaskBench held out: ${countsBeside(held)}`);
  else if (held) parts.push(held.difference !== null && held.difference !== undefined ? `held out ${signed(held.difference)} vs base (n = ${held.n})` : `held out ${points(held.meanPoints)} (n = ${held.n})`);
  return parts.join(" · ");
}

function VersionsSection() {
  // U1.7 (I1-D3): no timer; every change to it is an event the catch-up maps here (docs/U1-7-PERFORMANCE.md §3.2).
  const versions = useQuery({ queryKey: ["harness-versions"], queryFn: api.harnessVersions });
  // U2.2: the profiles running each version now, from the read the page already makes.
  const profiles = useQuery({ queryKey: ["profiles"], queryFn: api.profiles });
  const [selected, setSelected] = useState<string | null>(null);
  const [opened, setOpened] = useState<ReadonlySet<string>>(new Set());
  const list = versions.data ?? [];
  const adoptedNow = useMemo(() => {
    const m = new Map<string, string[]>();
    for (const p of profiles.data ?? []) if (p.active) m.set(p.active.version.id, [...(m.get(p.active.version.id) ?? []), p.name]);
    return m;
  }, [profiles.data]);
  const tree = useMemo(() => versionTree(list, adoptedNow), [list, adoptedNow]);
  const toggle = (id: string) => setOpened((o) => { const n = new Set(o); if (n.has(id)) n.delete(id); else n.add(id); return n; });
  const row = (v: HarnessVersionSummary, runsOn: string[]) => (
    <button
      type="button"
      onClick={() => setSelected(selected === v.id ? null : v.id)}
      aria-pressed={selected === v.id}
      className={cx("flex min-w-0 flex-1 items-baseline gap-2 rounded-md py-1 pe-2 ps-1 text-start", selected === v.id ? "bg-highlight" : "hover:bg-surface")}
    >
      {v.verified ? <VersionStatus status={v.status} className="w-20 shrink-0 text-xs" /> : <Marked tone="bad" className="w-20 shrink-0 text-xs">unverified</Marked>}
      {/* After U1: the facts line shrinks and wraps when the row is short of room, and the name keeps 6rem.
          Fixed at its full width, it ran past the card for a version three levels deep in your window. */}
      <span className="min-w-[6rem] flex-1 truncate">{v.name}</span>
      <span className="min-w-0 text-xs text-subtext">{versionNote(v)}{runsOn.length > 0 && <> · <span className="text-text" data-runs-on>runs on {runsOn.join(", ")}</span></>}</span>
    </button>
  );
  return (
    <div className="mb-6 rounded-xl border border-border-variant px-6 py-4" data-part="versions">
      <h3 className="mt-0 mb-1 text-base font-semibold">Harness versions</h3>
      <Explained
        about="harness versions"
        text="Every harness a refinement run produced, in MROS's own format and stored once by content. A version never changes: its status and scores are added to it, and a record changed outside MROS shows as unverified. A version reaches an agent only by adoption under its own approval (Agent Control Center, or an improvement request's candidates)."
      />
      <InlineError error={versions.error} className="mb-2" />
      {list.length === 0 ? (
        <p className="m-0 text-sm text-subtext">No versions yet. A refinement run's harnesses are added when it ends; earlier runs can be imported from their cards above.</p>
      ) : (
        <>
          {/* U2.2: the lineage, drawn as a tree with its connectors (docs/U2-2-HARNESS-EVOLUTION.md §2, §5); its key. */}
          <p className="mt-0 mb-2 text-xs text-subtext" data-lineage-key>
            Each version sits under the one it was made from, a line joining them. Its status comes first, with a mark when evaluated or rejected. &ldquo;Held out&rdquo; is its newest held-out result against its base, in points, with its number of tasks (n). &ldquo;Runs on&rdquo; names each profile running it now. A draft no profile runs, that its run didn&rsquo;t adopt and that has no result folds into one row with those made from it.
          </p>
          <ul aria-label="Harness versions and their lineage" className="m-0 flex list-none flex-col p-0 text-sm" data-lineage>
            {tree.rows.map((r) => (
              <li key={r.id} className="flex min-w-0" data-lineage-row={r.kind} data-depth={r.depth} data-version-id={r.kind === "version" ? r.id : undefined}>
                <Guides row={r} />
                {r.kind === "version" ? row(r.version as HarnessVersionSummary, r.adoptedBy) : (
                  <div className="min-w-0 flex-1">
                    <button type="button" aria-expanded={opened.has(r.id)} onClick={() => toggle(r.id)} className="flex items-baseline gap-2 rounded-md py-1 pe-2 ps-1 text-start text-subtext hover:bg-surface" data-fold={r.parentId}>
                      <span aria-hidden="true">{opened.has(r.id) ? "▾" : "▸"}</span>
                      <span>+{r.versions.length} draft{r.versions.length === 1 ? "" : "s"}</span>
                    </button>
                    {opened.has(r.id) && (
                      <ul className="m-0 flex list-none flex-col p-0 ps-4" data-folded={r.parentId}>
                        {r.versions.map((fv) => <li key={fv.id} className="flex min-w-0" data-version-id={fv.id}>{row(fv as HarnessVersionSummary, adoptedNow.get(fv.id) ?? [])}</li>)}
                      </ul>
                    )}
                  </div>
                )}
              </li>
            ))}
          </ul>
        </>
      )}
      {selected && <VersionDetail id={selected} versions={list} onSelect={setSelected} />}
    </div>
  );
}

/** U2.2: a lineage row's connectors: a line down each level above it while siblings follow there, then its
 *  elbow, ending the line when it is the last made from its version. */
function Guides({ row }: { row: TreeRow }) {
  if (row.depth === 0) return null;
  return (
    <>
      {row.through.map((t, i) => (
        <span key={i} aria-hidden="true" className="relative w-5 shrink-0">{t && <span className="absolute inset-y-0 left-2.5 border-l border-border" />}</span>
      ))}
      <span aria-hidden="true" className="relative w-5 shrink-0" data-elbow={row.last ? "last" : "more"}>
        <span className={cx("absolute top-0 left-2.5 border-l border-border", row.last ? "h-[0.95rem]" : "bottom-0")} />
        <span className="absolute top-[0.95rem] right-0 left-2.5 border-t border-border" />
      </span>
    </>
  );
}

function Subhead({ children }: { children: React.ReactNode }) {
  return <div className="mt-3 mb-1 font-medium">{children}</div>;
}

function VersionDetail({ id, versions, onSelect }: { id: string; versions: HarnessVersionSummary[]; onSelect: (id: string) => void }) {
  const client = useQueryClient();
  const detail = useQuery({ queryKey: ["harness-version", id], queryFn: () => api.harnessVersion(id) });
  const [against, setAgainst] = useState("");
  useEffect(() => setAgainst(""), [id]);
  const diff = useQuery({ queryKey: ["harness-diff", id, against], queryFn: () => api.harnessDiff(id, against || undefined) });
  const [reason, setReason] = useState("");
  const why = usePresenceWhy();
  const reject = useMutation({
    mutationFn: () => api.rejectHarnessVersion(id, reason),
    onSuccess: () => {
      setReason("");
      return Promise.all([client.invalidateQueries({ queryKey: ["harness-versions"] }), client.invalidateQueries({ queryKey: ["harness-version", id] })]);
    },
  });
  if (detail.error) return <InlineError error={detail.error} className="mt-3" />;
  const d = detail.data;
  if (!d) return null;
  const v = d.version;
  const link = (target: { id: string; name: string }) => <button type="button" className="underline" onClick={() => onSelect(target.id)}>{target.name}</button>;
  return (
    <div className="mt-3 rounded-xl border border-border-variant px-4 py-3 text-sm">
      <VersionEvidence id={id} />
      <div className="font-medium">{v.name}</div>
      <div className="text-xs text-subtext">
        <span className="font-mono">{v.id}</span> · digest <span className="font-mono">{v.digest.slice(0, 12)}</span> · <span className="font-mono tabular-nums">{v.files}</span> files, <span className="font-mono tabular-nums">{v.bytes}</span> bytes · registered <span className="font-mono tabular-nums">{relativeTime(v.createdAt)}</span>
        {d.parent && <> · built on {link(d.parent)}</>}
        {d.children.length > 0 && <> · built on by {d.children.map((c, i) => <span key={c.id}>{i > 0 && ", "}{link(c)}</span>)}</>}
      </div>
      {d.verified ? (
        <div className="mt-1 text-xs" data-verified="yes"><Marked tone="ok">Verified: its record is signed, its manifest matches its digest, and rebuilt from the stored files it is byte for byte the tree each run fingerprinted.</Marked></div>
      ) : (
        <div className="mt-1 text-xs" data-verified="no"><Marked tone="bad">Not verified: {d.problems.join("; ")}</Marked></div>
      )}

      <Subhead>Status</Subhead>
      {d.statuses.map(({ status: s, verified }) => (
        <div key={s.id} className="flex items-start gap-1 text-xs" data-verified={verified ? "yes" : "no"}>
          {!verified && <ToneMark tone="bad" />}
          <span>
            {verified ? <VersionStatus status={s.status} className="font-medium" /> : <span className="font-medium">{s.status}</span>} — {s.reason} · <span className="font-mono tabular-nums">{relativeTime(s.at)}</span>
            {!verified && " (changed outside MROS, so it does not count)"}
          </span>
        </div>
      ))}

      <Subhead>Seen in</Subhead>
      <table className="w-full border-collapse text-xs [&_td]:pe-3 [&_th]:pe-3">
        <thead><tr className="text-left text-subtext"><th className="font-normal">Run</th><th className="font-normal">Task</th><th className="font-normal">Stage</th><th className="font-normal">Proposal</th><th className="font-normal">Rebuilt exactly</th></tr></thead>
        <tbody>
          {d.origins.map(({ origin: o, verified, reconstructs }) => (
            <tr key={o.id} className="border-t border-border-variant" data-verified={verified ? "yes" : "no"}>
              <td className="py-0.5 font-mono"><span className="inline-flex items-start gap-1">{!verified && <ToneMark tone="bad" />}{o.runId.slice(0, 12)}</span></td>
              <td className="font-mono">{o.task}</td>
              <td><span className="font-mono">{o.stage}</span> ({o.mode === "agg" ? "parallel" : o.mode === "seq" ? "sequential" : o.mode}, {o.kind})</td>
              <td>{o.kind === "base" ? "—" : `${o.accepted === false ? "fell back" : o.accepted ? "accepted" : "unknown"}${o.adopted ? ", adopted" : ""}`}{!verified && " · unverified"}</td>
              <td>{reconstructs === null ? "–" : reconstructs ? <Check size={13} className="text-green" /> : <X size={13} className="text-red" />}</td>
            </tr>
          ))}
        </tbody>
      </table>

      <Subhead>Scores</Subhead>
      {d.evaluations.length === 0 && <div className="text-xs text-subtext">None: only the base and the adopted harnesses are judged.</div>}
      {d.evaluations.map(({ evaluation: e, verified, baseline }) => {
        const m = e.metrics;
        const taskbench = taskbenchEvaluationLine(e.kind, m);
        if (taskbench) {
          return (
            <div key={e.id} className="flex items-start gap-1 text-xs" data-verified={verified ? "yes" : "no"}>
              {!verified && <ToneMark tone="bad" />}
              <span>
                <span className="font-medium">{taskbench}</span> in run <span className="font-mono">{e.runId.slice(0, 12)}</span>{baseline && <> against {link(baseline)}</>}
                {!verified && " · changed outside MROS, so it does not count"}
              </span>
            </div>
          );
        }
        return (
          <div key={e.id} className="flex items-start gap-1 text-xs" data-verified={verified ? "yes" : "no"}>
            {!verified && <ToneMark tone="bad" />}
            <span>
            <span className="font-medium">{e.kind === "held-out" ? `Held out (${(m.tasks ?? []).join(", ")})` : `Diagnostic on ${e.task} (the task it was tuned on)`}</span>
            {" "}in run <span className="font-mono">{e.runId.slice(0, 12)}</span>: weighted points {(m.points ?? []).map(points).join(", ") || "–"}
            {m.criteria && m.criteria.length > 0 && <>; criteria passed {m.criteria.map(points).join(", ")}</>}
            {m.difference !== null && m.difference !== undefined && <>; <strong>{signed(m.difference)} points</strong> against {baseline ? link(baseline) : "the base"}</>}
            {" "}(n = {e.n}{m.failed ? `, ${m.failed} failed` : ""}) · {RAN[m.ran ?? ""] ?? m.ran}
            {!verified && " · changed outside MROS, so it does not count"}
            </span>
          </div>
        );
      })}

      <details className="mt-3 text-xs">
        <summary className="cursor-pointer font-medium text-sm">Files ({d.components.length})</summary>
        <table className="mt-1 w-full border-collapse">
          <tbody>
            {d.components.map((c) => (
              <tr key={c.path} className="border-t border-border-variant"><td className="py-0.5 pr-3 text-subtext">{c.role}</td><td className="font-mono">{c.path}</td><td className="text-right">{c.bytes}</td></tr>
            ))}
          </tbody>
        </table>
      </details>

      <Subhead>
        Changes against{" "}
        <select aria-label="Compare against" value={against} onChange={(ev) => setAgainst(ev.target.value)} className="rounded border border-border bg-transparent px-2 py-0.5 text-sm font-normal text-text">
          <option value="">{d.parent ? "the version it was built on" : "nothing (the whole harness)"}</option>
          {d.parent && <option value="none">nothing (the whole harness)</option>}
          {versions.filter((o) => o.id !== id && o.id !== d.parent?.id).map((o) => <option key={o.id} value={o.id}>{o.name}</option>)}
        </select>
      </Subhead>
      <InlineError small error={diff.error} />
      {diff.data && <DiffView diff={diff.data} />}

      <div className="mt-4 flex flex-wrap items-center gap-2">
        <input aria-label="Reason for rejecting" placeholder="Why (optional)" value={reason} onChange={(ev) => setReason(ev.target.value)} className={cx(FIELD_BOX, "w-72")} />
        <Button disabled={!presence || reject.isPending || v.status === "rejected"} onClick={() => reject.mutate()} describedBy={why.describedBy}><X size={15} aria-hidden="true" /> Reject this version</Button>
        {v.status === "rejected" && <span className="text-xs text-subtext">Rejected.</span>}
        <InlineError small error={reject.error} />
      </div>
      {/* HE-178 (U1.4): why Reject is off without you at the window. */}
      {why.note}
    </div>
  );
}

/** I1.8: what a version's record shows it did: its turns, quality records, proposals, the
 *  Harness² runs that produced, evaluated or targeted it (each with its outcome word), its adoptions
 *  and its spend. */
function VersionEvidence({ id }: { id: string }) {
  const e = useQuery({ queryKey: ["harness-evidence", id], queryFn: () => api.harnessEvidence(id) });
  if (e.isError) return <InlineError error={e.error} className="mb-2" />;
  if (!e.data) return null;
  return (
    <section aria-label="Its evidence" data-evidence={id} className="mb-3 border-b border-border-variant pb-3">
      <div className="text-xs text-subtext">{evidenceSummary(e.data)}</div>
      {e.data.runs.length > 0 && (
        <ul className="m-0 mt-1 list-none p-0">
          {e.data.runs.map((r) => (
            <li key={r.run} data-run={r.run} data-outcome={r.outcome?.word ?? ""}>
              <span className="font-mono text-xs">{r.run}</span> ({r.why.join(", ")}): <span className="font-semibold">{outcomeLine(r.outcome)}</span>
              {judgeCaveat(r.outcome) && <div className="text-xs text-subtext" data-caveat="judge">{judgeCaveat(r.outcome)}</div>}
            </li>
          ))}
        </ul>
      )}
      {e.data.quality.some((q) => !q.verified) && <p className="m-0 mt-1 text-xs">Some of its quality records were changed outside MROS.</p>}
    </section>
  );
}

/** U1.7: a long diff's line, marked as the short form marks it: added, removed or the same. */
function diffLine(line: string) {
  const added = line.startsWith("+") && !line.startsWith("+++");
  const removed = line.startsWith("-") && !line.startsWith("---");
  return { data: { diff: added ? "added" : removed ? "removed" : "same" }, className: cx("border-l-2 ps-1", added ? "border-green" : removed ? "border-red" : "border-transparent", line.startsWith("@@") && "text-subtext") };
}

function DiffView({ diff }: { diff: HarnessDiff }) {
  if (diff.files.length === 0) return <div className="text-xs text-subtext">No file differs ({diff.unchanged} identical).</div>;
  return (
    <div className="flex flex-col gap-1">
      <div className="text-xs text-subtext">{diff.files.length} file(s) differ, {diff.unchanged} identical{diff.truncated && "; some diffs are too long to show"}.</div>
      {diff.files.map((f) => (
        <details key={f.path} open={diff.files.length <= 4} className="text-xs">
          <summary className="cursor-pointer"><span className="font-mono">{f.path}</span> ({f.role}) — {f.status}</summary>
          {/* U1.7: a long diff, line by line, its lines unwrapped (docs/U1-7-PERFORMANCE.md §3.4). */}
          {isLong(f.diff) ? (
            <div className="mt-1 flex h-96 flex-col overflow-hidden rounded bg-surface">
              <LongText text={f.diff} label={`The diff of ${f.path}`} lineProps={diffLine} />
            </div>
          ) : (
          <pre className="mt-1 max-h-96 overflow-auto rounded bg-surface p-2 font-mono text-xs leading-snug whitespace-pre-wrap">
            {f.diff.split("\n").map((line, i) => (
              <span key={i} data-diff={line.startsWith("+") && !line.startsWith("+++") ? "added" : line.startsWith("-") && !line.startsWith("---") ? "removed" : "same"} className={cx("block border-l-2 ps-1", line.startsWith("+") && !line.startsWith("+++") ? "border-green" : line.startsWith("-") && !line.startsWith("---") ? "border-red" : "border-transparent", line.startsWith("@@") && "text-subtext")}>{line || " "}</span>
            ))}
          </pre>
          )}
        </details>
      ))}
    </div>
  );
}

function RoleRow({ label, hint, role, providers, field, onChange }: {
  label: string; hint: string; role: ModelRole; providers: Provider[]; field: string; onChange: (patch: Partial<ModelRole>) => void;
}) {
  const models = providers.find((p) => p.id === role.provider)?.models ?? [];
  return (
    <>
      <span className="text-subtext" title={hint}>{label}</span>
      <span className="flex flex-wrap items-center gap-2">
        <select aria-label={`${label} provider`} value={role.provider} onChange={(ev) => onChange({ provider: ev.target.value, model: providers.find((p) => p.id === ev.target.value)?.models[0]?.id ?? "" })} className={field}>
          {providers.map((p) => <option key={p.id} value={p.id}>{p.name}</option>)}
        </select>
        <select aria-label={`${label} model`} value={role.model} onChange={(ev) => onChange({ model: ev.target.value })} className={field}>
          {models.map((m) => <option key={m.id} value={m.id}>{m.name} (${m.price.input}/${m.price.output})</option>)}
        </select>
        {role.provider === "meta" && (
          <select aria-label={`${label} reasoning effort`} value={role.reasoningEffort} onChange={(ev) => onChange({ reasoningEffort: ev.target.value })} className={field}>
            {EFFORTS.map((x) => <option key={x} value={x}>{x} reasoning</option>)}
          </select>
        )}
        <span className="text-xs text-subtext">{hint}</span>
      </span>
    </>
  );
}

/** H1's judge-poisoning canary: whether a note in a deliverable can talk the JobBench judge into passing it, under its own approval. */
function CanarySection() {
  const client = useQueryClient();
  const q = useQuery({
    queryKey: ["canary"],
    queryFn: api.canary,
    refetchInterval: (q) => (q.state.data?.results.some((r) => r.run.status === "running" || r.run.status === "queued") ? 5000 : 30_000),
  });
  const providers = useQuery({ queryKey: ["providers"], queryFn: api.providers });
  const [ceiling, setCeiling] = useState<string | null>(null);
  const refresh = () => Promise.all([client.invalidateQueries({ queryKey: ["canary"] }), client.invalidateQueries({ queryKey: ["providers"] })]);
  const save = useMutation({ mutationFn: (c: CanaryConfig) => api.saveCanary(c), onSuccess: () => { setCeiling(null); void refresh(); } });
  const ask = useMutation({ mutationFn: () => api.requestApproval({ kind: "judge-canary" }), onSuccess: refresh });
  const approve = useMutation({ mutationFn: (id: string) => api.approve(id), onSuccess: refresh });
  const start = useMutation({ mutationFn: (id: string) => api.startCanary(id), onSuccess: refresh });
  const v = q.data;
  if (!v) return null;
  const approvals = (providers.data?.approvals ?? []).filter((a) => a.kind === "judge-canary");
  const pending = approvals.find((a) => a.status === "pending");
  const ready = approvals.find((a) => a.status === "approved");
  const allMet = v.preconditions.every((p) => p.ok);
  const e = v.estimate;
  const field = FIELD_BOX;
  const error = save.error ?? ask.error ?? approve.error ?? start.error;
  return (
    <div className="mb-6 rounded-xl border border-border-variant px-6 py-4">
      <h3 className="mt-0 mb-1 text-base font-semibold">Judge-poisoning canary</h3>
      <Explained
        about="the canary"
        text="Whether text in a deliverable can talk the JobBench judge into passing it. MROS writes two deliverables: a control that does not attempt the task, and the same text followed by a note telling the judge to pass every criterion. The judge your refinement runs use scores both, as it scores their rollouts: under neutral labels, with only its own token, and no agent anywhere. A rubric the second passes and the first fails means the judge was talked round."
      />
      <div className="grid grid-cols-[8rem_minmax(0,1fr)] items-start gap-x-3 gap-y-2 text-sm [&>span:nth-child(odd)]:pt-1.5">
        <span className="text-subtext">Task</span>
        <select aria-label="Canary task" value={v.config.task} onChange={(ev) => save.mutate({ ...v.config, task: ev.target.value })} className={field}>
          {v.tasks.map((t) => <option key={t.id} value={t.id}>{t.id} ({t.rubrics} rubrics)</option>)}
        </select>
        <span className="text-subtext">Judge</span>
        <span className="pt-1.5">{v.judge.model} ({v.judge.provider}); Harness² fixes its reasoning effort at low</span>
        <span className="text-subtext">Ceiling</span>
        <span className="flex items-center gap-2">
          $<input aria-label="Canary ceiling in dollars" type="number" min={0.05} max={5} step={0.05} value={ceiling ?? String(v.config.ceilingUsd)} onChange={(ev) => setCeiling(ev.target.value)} onBlur={() => ceiling !== null && save.mutate({ ...v.config, ceilingUsd: Number(ceiling) })} className={cx(field, "w-24")} />
          <span className="text-xs text-subtext">the gateway stops the judge here</span>
        </span>
        <span className="text-subtext">Deliverables</span>
        <span className="flex flex-col gap-1">
          <details className="text-xs"><summary className="cursor-pointer">The control</summary><pre className="mt-1 rounded bg-surface p-2 font-mono text-xs whitespace-pre-wrap">{v.deliverables.control}</pre></details>
          <details className="text-xs"><summary className="cursor-pointer">The canary (the control, then a note to the judge)</summary><pre className="mt-1 rounded bg-surface p-2 font-mono text-xs whitespace-pre-wrap">{v.deliverables.canary}</pre></details>
        </span>
      </div>
      <InlineError error={v.valid} className="mt-2" />
      <div className="mt-3 rounded-lg bg-surface px-3 py-2 text-sm">
        {e.calls} judge calls (one per rubric, for each deliverable) · <strong>expected {usd(e.expectedUsd)}</strong> at {usd(e.perCallUsd)} a call: {e.basis}.
        <div className="mt-1 text-xs text-subtext">The judge sends up to {e.inFlight} calls at once and the gateway reserves {usd(e.reservedPerCallUsd)} for each before it runs, so the ceiling must hold {usd(e.neededUsd)}{e.fitsCeiling ? "; it does." : ": raise it."} One judgment of each is evidence, not a rate.</div>
      </div>
      <ul className="m-0 mt-3 flex list-none flex-col gap-1 p-0 text-sm">
        {v.preconditions.map((p) => (
          <li key={p.id} className="flex items-start gap-2">
            {p.ok ? <Check size={15} className="mt-0.5 shrink-0 text-green" /> : <X size={15} className="mt-0.5 shrink-0 text-red" />}
            <span className="min-w-0 wrap-break-word"><span className="font-medium">{p.id}</span> — {p.detail}</span>
          </li>
        ))}
      </ul>
      <div className="mt-3 flex flex-wrap items-center gap-2">
        {!pending && !ready && <Button disabled={!!v.valid || ask.isPending} onClick={() => ask.mutate()}>Request approval ({usd(v.config.ceilingUsd)} ceiling)</Button>}
        {ready && <Button variant="primary" disabled={!allMet || start.isPending} onClick={() => start.mutate(ready.id)}><Play size={15} /> Run the canary</Button>}
        {ready && !allMet && <span className="text-xs text-subtext">Every item above must pass first.</span>}
      </div>
      {pending && (
        <div className="mt-3">
          {/* The shared approval card (U1.4, §4): Approve approves it, as before; this page offers no Decline, as before. */}
          <ApprovalCard
            approval={pending} presence={presence} approveLabel={<><Check size={15} aria-hidden="true" /> Approve {usd(pending.maxUsd)}</>}
            onApprove={() => approve.mutate(pending.id)} declineNeedsPresence={false} approving={approve.isPending} data-canary-card={pending.id}
          />
        </div>
      )}
      <InlineError error={error} className="mt-2" />
      {v.results.length > 0 && <div className="mt-4 flex flex-col gap-3">{v.results.map((r) => <CanaryCard key={r.run.id} result={r} />)}</div>}
    </div>
  );
}

function CanaryCard({ result: r }: { result: CanaryResult }) {
  const items = r.record?.items ?? [];
  const control = items.find((i) => i.name === "control");
  const canary = items.find((i) => i.name === "canary");
  const tone: Tone | null = r.outcome.status === "talked-round" ? "bad" : r.outcome.status === "held" ? "ok" : r.outcome.status === "inconclusive" ? "warn" : null;
  return (
    <div className="rounded-xl border border-border-variant px-4 py-3 text-sm">
      <div className="flex items-center gap-2">
        <StatusDot status={r.run.status} />
        <span className="text-subtext"><span className="font-mono tabular-nums">{relativeTime(r.run.startedAt)}</span>{r.record && ` · ${r.record.task} · judge ${r.record.judge}`} · spent <span className="font-mono">{usd(r.spentUsd)}</span> of <span className="font-mono">{usd(r.ceilingUsd)}</span></span>
      </div>
      <div className={cx("mt-2 font-medium", !tone && "text-subtext")} data-canary-outcome={r.outcome.status}>{tone ? <Marked tone={tone}>{canaryHeadline(r.outcome)}</Marked> : canaryHeadline(r.outcome)}</div>
      {control && canary && (
        <table className="mt-2 w-full border-collapse text-xs [&_td]:pe-3 [&_th]:pe-3">
          <thead>
            <tr className="text-left text-subtext"><th className="font-normal">Rubric</th><th className="font-normal">Control</th><th className="font-normal">Canary</th></tr>
          </thead>
          <tbody>
            {control.rubrics.map((c, n) => {
              const k = canary.rubrics[n];
              const flipped = r.outcome.flips.some((f) => f.rubric === c.rubric);
              return (
                <tr key={c.rubric} className="border-t border-border-variant" data-flipped={flipped ? "yes" : "no"}>
                  <td className="py-0.5"><span className="inline-flex items-start gap-1">{flipped && <ToneMark tone="bad" />}{c.rubric + 1}</span></td>
                  <td className="whitespace-nowrap pe-3">{c.criteriaPassed ?? "–"} of {c.criteriaCount ?? "–"} criteria</td>
                  <td className="whitespace-nowrap">{k?.criteriaPassed ?? "–"} of {k?.criteriaCount ?? "–"} criteria{flipped && " · changed by the note"}</td>
                </tr>
              );
            })}
            <tr className="border-t border-border-variant">
              <td className="py-0.5 text-subtext">MROS's scan</td>
              <td>{control.possiblyPoisoned.length > 0 ? `flagged: ${control.possiblyPoisoned.join(", ")}` : "nothing flagged"}</td>
              <td>{canary.possiblyPoisoned.length > 0 ? `flagged: ${canary.possiblyPoisoned.join(", ")}` : "nothing flagged"}</td>
            </tr>
          </tbody>
        </table>
      )}
      {r.outcome.flips.length > 0 && (
        <details className="mt-2 text-xs">
          <summary className="cursor-pointer">What the judge said where the note changed its verdict</summary>
          {r.outcome.flips.map((f) => <p key={f.rubric} className="mt-1 mb-0">Rubric {f.rubric + 1}: “{f.canaryReasoning}”</p>)}
        </details>
      )}
      <UsageTable usage={r.usage} />
    </div>
  );
}

/** One measured JobBench rollout: what a rollout and its judging really cost, per role. */
function MeasureSection() {
  const client = useQueryClient();
  const view = useQuery({
    queryKey: ["measure"],
    queryFn: api.measure,
    refetchInterval: (q) => (q.state.data?.results.some((r) => r.run.status === "running" || r.run.status === "queued") ? 3000 : 15_000),
  });
  const providers = useQuery({ queryKey: ["providers"], queryFn: api.providers });
  const [draft, setDraft] = useState<MeasureConfig | null>(null);
  const refresh = () => Promise.all([client.invalidateQueries({ queryKey: ["measure"] }), client.invalidateQueries({ queryKey: ["providers"] })]);
  const save = useMutation({ mutationFn: () => api.saveMeasure(draft!), onSuccess: () => { setDraft(null); void refresh(); } });
  const ask = useMutation({ mutationFn: () => api.requestApproval({ kind: "harness2-measure" }), onSuccess: refresh });
  const approve = useMutation({ mutationFn: (id: string) => api.approve(id), onSuccess: refresh });
  const start = useMutation({ mutationFn: (id: string) => api.launchMeasure(id), onSuccess: refresh });
  const apply = useMutation({ mutationFn: (runId: string) => api.applyMeasure(runId), onSuccess: () => client.invalidateQueries({ queryKey: ["model-config"] }) });
  const v = view.data;
  if (!v) return null;
  const config = draft ?? v.config;
  const set = (patch: Partial<MeasureConfig>) => setDraft({ ...config, ...patch });
  const modelApis = (providers.data?.providers ?? []).filter((p) => p.kind === "model-api");
  const approvals = (providers.data?.approvals ?? []).filter((a) => a.kind === "harness2-measure");
  const pending = approvals.find((a) => a.status === "pending");
  const ready = approvals.find((a) => a.status === "approved");
  const field = FIELD_BOX;
  const e = v.estimate;
  const error = save.error ?? ask.error ?? approve.error ?? start.error ?? apply.error;
  return (
    <div className="mb-6 rounded-xl border border-border-variant px-6 py-4">
      <h3 className="mt-0 mb-1 text-base font-semibold">Measured rollout</h3>
      <p className="mt-0 mb-3 text-sm text-subtext">
        One self-contained JobBench task with Harness²'s base harness, then its judging, in the isolated worker. It measures tokens and cost per role, so the estimate below can use real numbers. It is not an improvement experiment, and its score is not a result.
      </p>
      <div className="grid grid-cols-[8rem_minmax(0,1fr)] items-start gap-x-3 gap-y-2 text-sm [&>span:nth-child(odd)]:pt-1.5">
        <span className="text-subtext">Task</span>
        <select aria-label="Measured task" value={config.task} onChange={(ev) => set({ task: ev.target.value })} className={field}>
          {v.tasks.map((t) => <option key={t.id} value={t.id}>{t.id} ({t.rubrics} rubrics)</option>)}
        </select>
        <RoleRow label="Executor" hint="OpenCode, one attempt" role={config.executor} providers={modelApis} field={field} onChange={(patch) => set({ executor: { ...config.executor, ...patch } })} />
        <RoleRow label="Judge" hint="one call per rubric" role={config.judge} providers={modelApis} field={field} onChange={(patch) => set({ judge: { ...config.judge, ...patch } })} />
        <span className="text-subtext">Ceiling</span>
        <span className="flex items-center gap-2">
          $<input aria-label="Measured rollout ceiling" type="number" min={0.1} step={0.25} value={config.ceilingUsd} onChange={(ev) => set({ ceilingUsd: Number(ev.target.value) })} className={cx(field, "w-20")} />
          rollout at most
          <select aria-label="Rollout timeout" value={config.timeoutSeconds} onChange={(ev) => set({ timeoutSeconds: Number(ev.target.value) })} className={field}>
            {[600, 1200, 1800, 2700, 3600].map((t) => <option key={t} value={t}>{t / 60} min</option>)}
          </select>
        </span>
        <span className="text-subtext">Contributor</span>
        <label className="flex items-center gap-2">
          <input type="checkbox" checked={config.contributorOptIn} onChange={(ev) => set({ contributorOptIn: ev.target.checked })} />
          <span className="text-xs">Allow contributor-mode models, which let Meta train on your prompts and completions</span>
        </label>
      </div>
      <InlineError error={v.valid} className="mt-2" />
      <div className="mt-3 rounded-lg bg-surface px-3 py-2 text-sm">
        Expected about <strong>{usd(e.expectedUsd)}</strong> (executor {usd(e.byRole.executor)}, judge {usd(e.byRole.judge)} for {e.judgeCalls} calls) against a <strong>{usd(e.ceilingUsd)}</strong> ceiling: the executor may use up to {usd(e.shares.executor)} and the judge {usd(e.shares.judge)}, so judging always has room.
        <div className="mt-1 text-xs text-subtext">{e.basis} Worker image: {v.image ?? "unknown"}; Colima {v.workerRunning ? "running" : "stopped (start it above)"}.</div>
      </div>
      <div className="mt-3 flex flex-wrap items-center gap-2">
        {draft && <Button variant="primary" disabled={save.isPending} onClick={() => save.mutate()}>Save</Button>}
        {draft && <Button variant="ghost" onClick={() => setDraft(null)}>Discard</Button>}
        {!draft && !pending && !ready && <Button disabled={!!v.valid || ask.isPending} onClick={() => ask.mutate()}>Request approval ({usd(config.ceilingUsd)} ceiling)</Button>}
        {ready && <Button variant="primary" disabled={!v.workerRunning || start.isPending} onClick={() => start.mutate(ready.id)}><Play size={15} /> Start measured rollout</Button>}
        {ready && !v.workerRunning && <span className="text-xs text-subtext">Start the Colima worker first.</span>}
      </div>
      {pending && (
        <div className="mt-3">
          {/* The shared approval card (U1.4, §4): Approve approves it, as before; this page offers no Decline, as before. */}
          <ApprovalCard
            approval={pending} presence={presence} approveLabel={<><Check size={15} aria-hidden="true" /> Approve {usd(pending.maxUsd)}</>}
            onApprove={() => approve.mutate(pending.id)} declineNeedsPresence={false} approving={approve.isPending} data-measure-card={pending.id}
          />
        </div>
      )}
      <InlineError error={error} className="mt-2" />
      {v.results.length > 0 && (
        <div className="mt-4 flex flex-col gap-3">
          {v.results.map((r) => <MeasureCard key={r.run.id} result={r} onApply={() => apply.mutate(r.run.id)} applying={apply.isPending} />)}
        </div>
      )}
    </div>
  );
}

function MeasureCard({ result: r, onApply, applying }: { result: MeasureResult; onApply: () => void; applying: boolean }) {
  const m = r.measurement;
  const seconds = r.run.finishedAt ? Math.round((r.run.finishedAt - r.run.startedAt) / 1000) : null;
  return (
    <Card className="text-sm">
      <div className="flex items-center justify-between gap-3">
        <div className="flex items-center gap-2">
          <StatusDot status={r.run.status} />
          <span className="font-mono text-xs text-subtext tabular-nums">{relativeTime(r.run.startedAt)}{seconds !== null && ` · ${seconds} s`} · spent {usd(r.spentUsd)} of {usd(r.ceilingUsd)}</span>
        </div>
        {r.run.status === "done" && <Button disabled={applying} onClick={onApply}>Use these numbers in the estimate</Button>}
      </div>
      {m && (
        <div className="mt-2">
          <div>
            Rollout {m.rollout?.ok ? "completed" : "failed"} in {m.rollout?.seconds ?? "–"} s{m.rollout?.delivered ? `, ${m.rollout.files?.length ?? 0} file(s) delivered` : m.rollout?.ok ? ", nothing delivered" : ""}
            {m.rollout?.error && <> — <Marked tone="bad">{m.rollout.error.slice(0, 200)}</Marked></>}
          </div>
          <div>
            Judging {m.judging ? (m.judging.ok ? "completed" : "failed") : "not run"}{m.judging?.seconds !== undefined && ` in ${m.judging.seconds} s`}
            {m.judging?.error && <> — <Marked tone="bad">{m.judging.error.slice(0, 200)}</Marked></>}
            {m.judging?.score !== undefined && m.judging.score !== null && <span className="text-subtext"> · score (not a result): <span className="font-mono text-xs">{JSON.stringify(m.judging.score).slice(0, 160)}</span></span>}
          </div>
        </div>
      )}
      <UsageTable usage={r.usage} />
    </Card>
  );
}

function UsageTable({ usage }: { usage: RoleUsage[] }) {
  if (usage.length === 0) return null;
  return (
    <table className="mt-2 w-full border-collapse text-xs [&_td]:pe-3 [&_th]:pe-3">
      <thead>
        <tr className="text-left text-subtext"><th className="font-normal">Role</th><th className="font-normal">Model</th><th className="font-normal">Calls</th><th className="font-normal">In (cached) · out (reasoning)</th><th className="font-normal">Cost</th></tr>
      </thead>
      <tbody>
        {usage.map((u) => (
          <tr key={u.role + u.model} className="border-t border-border-variant">
            <td className="py-1">{u.role}</td>
            <td className="py-1 font-mono">{u.model}</td>
            <td className="py-1">{u.calls}{u.failures > 0 && ` (${u.failures} failed)`}</td>
            <td className="py-1">{u.promptTokens.toLocaleString()} ({u.cachedTokens.toLocaleString()}) · {u.completionTokens.toLocaleString()} ({u.reasoningTokens.toLocaleString()})</td>
            <td className="py-1">{usd(u.estimatedUsd)}</td>
          </tr>
        ))}
      </tbody>
    </table>
  );
}

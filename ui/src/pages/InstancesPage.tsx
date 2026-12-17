import { useQueries, useQuery } from "@tanstack/react-query";
import { ArrowLeft } from "lucide-react";
import { api, relativeTime } from "../api";
import { navigate } from "../router";
import { Button, Empty, PageHeader, StatusDot } from "../ui";
import { Row } from "../components/Layout";
import { LoadingState } from "../components/States";
import { StateLine } from "../components/StateLine";
import { runsStateLine } from "../views/stateLines";

export function InstancesPage() {
  const projects = useQuery({ queryKey: ["projects"], queryFn: api.projects });
  const experiments = useQueries({
    queries: (projects.data ?? []).map((p) => ({ queryKey: ["experiments", p.id], queryFn: () => api.experiments(p.id) })),
  });
  const all = experiments.flatMap((q) => q.data ?? []);
  const runs = useQueries({ queries: all.map((e) => ({ queryKey: ["runs", e.id], queryFn: () => api.runs(e.id) })) });
  // IN-4 (U1.4): until every read has come back, it says it is loading, not "No runs yet."
  const loading = !projects.data || experiments.some((q) => !q.data) || runs.some((q) => !q.data);
  const rows = runs
    .flatMap((q, i) => (q.data ?? []).map((r) => ({ run: r, experiment: all[i] })))
    .sort((a, b) => b.run.startedAt - a.run.startedAt);
  return (
    <>
      <Button variant="ghost" onClick={() => navigate("/compute")} className="mb-4 -ms-3"><ArrowLeft size={15} /> Compute</Button>
      <PageHeader title="Run history" subtitle="Every run on every backend, newest first. Logs stay on this machine." />
      {/* U2.7: its line of state, the runs it lists by status. */}
      {!loading && rows.length > 0 && <StateLine className="mt-0 mb-6">{runsStateLine(rows.map((r) => r.run.status))}</StateLine>}
      {loading && rows.length === 0 ? (
        <LoadingState>Loading the runs…</LoadingState>
      ) : rows.length === 0 ? (
        <Empty drawing="runs">No runs yet.</Empty>
      ) : (
        <ul aria-label="Runs" className="m-0 list-none rounded-xl border border-border-variant p-0">
          {rows.map(({ run, experiment }) => (
            <Row key={run.id}>
              <StatusDot status={run.status} />
              <span className="min-w-0 flex-1 truncate">{experiment?.title}</span>
              <span className="font-mono text-xs text-subtext">{run.sourceRev?.slice(0, 8) ?? "no rev"}</span>
              <span className="text-sm text-subtext">{run.backend} · <span className="font-mono text-xs tabular-nums">{relativeTime(run.startedAt)}</span></span>
            </Row>
          ))}
        </ul>
      )}
    </>
  );
}

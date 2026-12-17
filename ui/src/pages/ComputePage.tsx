import { useMutation, useQueries, useQuery, useQueryClient } from "@tanstack/react-query";
import { ArrowRight, Cloud, Cpu, Laptop, RefreshCw, Server, Sparkles } from "lucide-react";
import { api, relativeTime } from "../api";
import { navigate } from "../router";
import { Button, Empty, PageHeader, StatusDot } from "../ui";
import { InlineError } from "../components/InlineError";
import { StateLine } from "../components/StateLine";
import { computeStateLine } from "../views/stateLines";

const ICONS: Record<string, React.ReactNode> = {
  local: <Laptop size={40} strokeWidth={1.4} />,
  ssh: <Server size={40} strokeWidth={1.4} />,
  "hf-jobs": <Cloud size={40} strokeWidth={1.4} />,
  modal: <Sparkles size={40} strokeWidth={1.4} />,
  runpod: <Cpu size={40} strokeWidth={1.4} />,
  "harness2-linux": <Server size={40} strokeWidth={1.4} />,
};

export function ComputePage() {
  const client = useQueryClient();
  const compute = useQuery({ queryKey: ["compute"], queryFn: api.compute, refetchInterval: 5000 });
  const data = compute.data;
  const configured = data?.backends.filter((b) => b.configured) ?? [];
  const more = data?.backends.filter((b) => !b.configured) ?? [];
  const destination = data?.backends.find((b) => b.id === data.defaultDestination);
  // CP-4 (U1.4): the count Run history lists: each listed project's experiments' runs.
  const projects = useQuery({ queryKey: ["projects"], queryFn: api.projects });
  const experiments = useQueries({ queries: (projects.data ?? []).map((p) => ({ queryKey: ["experiments", p.id], queryFn: () => api.experiments(p.id) })) });
  const listed = projects.data && experiments.every((q) => q.data) ? experiments.reduce((n, q) => n + (q.data ?? []).reduce((m, e) => m + e.runCount, 0), 0) : null;
  // CP-6 (U1.4): a destination that fails to save says so.
  const choose = useMutation({ mutationFn: (value: string) => api.saveSettings({ defaultDestination: value }), onSettled: () => client.invalidateQueries({ queryKey: ["compute"] }) });
  return (
    <>
      <PageHeader title="Compute" subtitle="Connect compute backends and choose where new runs execute." />
      {/* U2.7: its line of state: what runs now, and where new runs execute. */}
      {data && <StateLine className="mt-0 mb-6">{computeStateLine({ running: data.active.length, destination: destination?.name ?? null, configured: configured.length })}</StateLine>}
      <section className="mb-10">
        <div className="mb-3 flex items-center justify-between">
          <h2 className="m-0 text-xl font-semibold">Running instances</h2>
          <div className="flex gap-2">
            <Button onClick={() => void client.invalidateQueries({ queryKey: ["compute"] })}><RefreshCw size={14} /> Refresh</Button>
            <Button onClick={() => navigate("/instances")}>View history ({listed ?? "…"})</Button>
          </div>
        </div>
        {data?.active.length ? (
          <ul className="m-0 list-none rounded-xl border border-border-variant p-0">
            {data.active.map((r) => (
              <li key={r.id} className="flex items-center gap-4 border-b border-border-variant px-4 py-2 last:border-b-0">
                <StatusDot status={r.status} />
                <span className="min-w-0 truncate font-mono text-xs">{r.command}</span>
                <span className="flex-1" />
                <span className="text-sm text-subtext">{r.backend} · started <span className="font-mono text-xs tabular-nums">{relativeTime(r.startedAt)}</span></span>
              </li>
            ))}
          </ul>
        ) : (
          <Empty>Nothing running right now.</Empty>
        )}
      </section>
      <section className="mb-10">
        <h2 className="mt-0 mb-3 text-xl font-semibold">Default destination</h2>
        <select
          aria-label="Default destination"
          value={data?.defaultDestination ?? "local"}
          onChange={(e) => choose.mutate(e.target.value)}
          className="h-8 w-full max-w-[440px] rounded border border-border bg-background px-2 text-sm text-text"
        >
          {data?.backends.map((b) => <option key={b.id} value={b.id} disabled={!data.executable.includes(b.id)}>{b.name}{data.executable.includes(b.id) ? "" : " (not executable yet)"}</option>)}
        </select>
        <InlineError error={choose.error} className="mt-2" />
        <p className="mt-3 mb-0 text-base text-subtext">New runs use {destination?.name ?? "This machine"} unless another backend is specified.</p>
      </section>
      <section className="mb-10">
        <h2 className="mt-0 mb-3 text-xl font-semibold">Configured</h2>
        <div className="grid grid-cols-[repeat(auto-fill,minmax(240px,1fr))] gap-4">
          {configured.map((b) => <BackendCard key={b.id} id={b.id} name={b.name} description={b.description} status={b.status} footer={b.id === data?.defaultDestination ? "Default" : "Configured"} />)}
        </div>
      </section>
      {more.length > 0 && (
        <section>
          <h2 className="mt-0 mb-3 text-xl font-semibold">More compute options</h2>
          <div className="grid grid-cols-[repeat(auto-fill,minmax(240px,1fr))] gap-4">
            {more.map((b) => (b.id === "ssh"
              ? <BackendCard key={b.id} id={b.id} name={b.name} description={b.description} status={b.status} footer="Its hosts come from your ~/.ssh/config" />
              : <BackendCard key={b.id} id={b.id} name={b.name} description={b.description} status={b.status} footer="Set up" onClick={() => navigate(b.id === "harness2-linux" ? "/harness" : b.id === "modal" ? "/providers" : "/environment")} />))}
          </div>
        </section>
      )}
    </>
  );
}

/** A backend's card: a button only when it leads somewhere (R7: a configured backend's card is
 *  information, with nothing to press). */
function BackendCard({ id, name, description, status, footer, onClick }: { id: string; name: string; description: string; status: string; footer: string; onClick?: () => void }) {
  const body = (
    <>
      <span className="text-text">{ICONS[id]}</span>
      <span className="mt-6 text-xl font-semibold">{name}</span>
      <span className="mt-2 text-base text-text">{description}</span>
      <span className="mt-3 text-sm text-subtext">{status}</span>
      <span className="mt-auto flex items-center justify-between pt-5 text-base"><span>{footer}</span>{onClick && <ArrowRight size={16} aria-hidden="true" />}</span>
    </>
  );
  return onClick ? (
    <button type="button" aria-label={name} onClick={onClick} data-backend={id} className="flex min-h-[210px] flex-col rounded-xl border border-border-variant p-6 text-start hover:border-border-strong">{body}</button>
  ) : (
    <div data-backend={id} className="flex min-h-[210px] flex-col rounded-xl border border-border-variant p-6">{body}</div>
  );
}

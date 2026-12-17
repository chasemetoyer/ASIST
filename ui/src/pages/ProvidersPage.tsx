import { useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Check, KeyRound, RefreshCw, X } from "lucide-react";
import { api, presence, relativeTime, usd, type Approval, type ModelCall, type Provider, type ProviderCheck, type ProviderModel, type UsageTotal } from "../api";
import { Button, cx, Empty, PageHeader } from "../ui";
import { useAppearance } from "../appearanceDom";
import { ApprovalCard } from "../components/ApprovalCard";
import { DataTable } from "../components/DataTable";
import { useUiState } from "../shell/uiState";
import { Section } from "../components/Layout";
import { ErrorState } from "../components/States";
import { allowanceLine } from "../literature";
import { InlineError } from "../components/InlineError";
import { Marked } from "../components/Mark";
import { StateChip } from "../components/StateChip";
import { appliedElsewhere } from "../views/control";
import { navigate } from "../router";
import { approvalGroups, providerLine, providerNeedsYou, providersStateLine } from "../views/providers";
import { StateLine } from "../components/StateLine";

/** The server lists the newest 50 approvals here (src/api.rs, the providers' overview). */
const APPROVALS_CAP = 50;
const PAST_SHOWN = 5;
/** Without you at the window, the page's banner says why; each control it gates points to it. */
const WHY = presence ? undefined : "providers-why";
const FIELD_BOX = "rounded border border-border bg-transparent px-2 py-1 text-sm text-text";

/**
 * Model APIs and compute MROS may spend credits on. Keys go straight to the macOS
 * Keychain and are never shown again; every paid action needs an approval with a
 * ceiling, and every model call is metered by the gateway. Balances are shown only
 * where a provider reports one; none of these three does.
 */
export function ProvidersPage() {
  const view = useQuery({ queryKey: ["providers"], queryFn: api.providers, refetchInterval: 15_000 });
  const usage = useQuery({ queryKey: ["usage"], queryFn: api.usage, refetchInterval: 15_000 });
  const providers = view.data?.providers ?? [];
  return (
    <>
      <PageHeader
        title="Providers & Spending"
        subtitle="Model APIs and compute MROS can use. Keys stay in the macOS Keychain, paid actions need your approval with a ceiling, and every model call is metered."
      />
      {!presence && (
        <div id="providers-why" className="mb-6 rounded-xl border border-amber px-5 py-4 text-base">
          Open this page in the MROS window to store keys or approve spending. Without it, actions can only be requested.
        </div>
      )}
      <InlineError error={view.error} className="mb-4" />
      {/* U2.4 (docs/U2-4-PROVIDERS-AND-SPENDING.md §2): the line of state; the approvals; the ledger, moved up; then
          the providers, each card's first line saying its state. */}
      {view.data && usage.data && (
        <StateLine className="mt-0 mb-6">
          {providersStateLine({ waiting: view.data.approvals.filter((a) => a.status === "pending").length, providers, estimatedUsd: usage.data.totals.reduce((sum, t) => sum + (t.estimatedUsd ?? 0), 0) }, usd)}
        </StateLine>
      )}
      <Approvals approvals={view.data?.approvals ?? []} providers={providers} />
      <Ledger totals={usage.data?.totals ?? []} calls={usage.data?.calls ?? []} />
      <h2 className="mt-10 mb-3 text-xl font-semibold">Model APIs</h2>
      <div className="flex flex-col gap-4">
        {providers.filter((p) => p.kind === "model-api").map((p) => <ProviderCard key={p.id} provider={p} storeKind={view.data?.secretStore.kind} approvals={view.data?.approvals ?? []} />)}
      </div>
      <h2 className="mt-10 mb-1 text-xl font-semibold">Compute</h2>
      <p className="mt-0 mb-3 text-sm text-subtext">A separate backend for experiments, not a model-API credit pool.</p>
      <div className="flex flex-col gap-4">
        {providers.filter((p) => p.kind === "compute").map((p) => <ProviderCard key={p.id} provider={p} storeKind={view.data?.secretStore.kind} approvals={view.data?.approvals ?? []} />)}
      </div>
      <Literature />
      {view.data && (
        <p className="mt-6 text-sm text-subtext">
          Secrets: {view.data.secretStore.detail}
          {view.data.secretStore.service && <> (item <span className="font-mono">{view.data.secretStore.service}</span>)</>}.
          Model gateway for jobs: <span className="font-mono">{view.data.gateway.url}</span>
        </p>
      )}
    </>
  );
}

// The shared section and error state (U1.2: components/Layout, components/States).
const ErrorText = ErrorState;

// ---------- approvals

function Approvals({ approvals, providers }: { approvals: Approval[]; providers: Provider[] }) {
  const { waiting: pending, approved, used, declined: decided } = approvalGroups(approvals);
  const past = decided.slice(0, PAST_SHOWN);
  return (
    <Section title="Approvals" aside={<span className="text-sm text-subtext">{pending.length} waiting</span>}>
      {approvals.length === 0 && <p className="m-0 text-base text-subtext">Nothing has been requested. Paid actions (tool-call tests, model-backed runs, Modal runs) appear here first.</p>}
      <div className="flex flex-col gap-3">
        {pending.map((a) => <ApprovalRow key={a.id} approval={a} providers={providers} />)}
        {approved.map((a) => <ApprovalRow key={a.id} approval={a} providers={providers} />)}
      </div>
      {/* U2.4: the used cards, and the denied or expired, each one step away under its count. */}
      {used.length > 0 && (
        <details className="mt-3" data-approvals="used">
          <summary className="cursor-pointer text-sm text-subtext">Used: {used.length} card{used.length === 1 ? "" : "s"}</summary>
          <div className="mt-2 flex flex-col gap-3">{used.map((a) => <ApprovalRow key={a.id} approval={a} providers={providers} />)}</div>
        </details>
      )}
      {decided.length > 0 && (
        <details className="mt-2" data-approvals="declined">
          <summary className="cursor-pointer text-sm text-subtext">Denied or expired: {decided.length}</summary>
          <div className="mt-2 flex flex-col gap-3">{past.map((a) => <ApprovalRow key={a.id} approval={a} providers={providers} />)}</div>
      {/* PS-8 (U1.4): what the capped lists show. */}
      {decided.length > PAST_SHOWN && <p className="mt-3 mb-0 text-xs text-subtext" data-capped="decided">The <span className="font-mono">{PAST_SHOWN}</span> newest of <span className="font-mono">{decided.length}</span> decided cards.</p>}
        </details>
      )}
      {approvals.length >= APPROVALS_CAP && <p className="mt-1 mb-0 text-xs text-subtext" data-capped="approvals">Among the newest <span className="font-mono">{APPROVALS_CAP}</span> cards only: older ones aren't listed here.</p>}
    </Section>
  );
}

function ApprovalRow({ approval: a, providers }: { approval: Approval; providers: Provider[] }) {
  const client = useQueryClient();
  const refresh = () => client.invalidateQueries({ queryKey: ["providers"] });
  // §4's batch 4 addendum: approved through approveApplied, as At a glance does.
  const approve = useMutation({ mutationFn: () => api.approveApplied(a.id), onSuccess: refresh });
  const deny = useMutation({ mutationFn: () => api.deny(a.id), onSuccess: refresh });
  const revoke = useMutation({ mutationFn: () => api.revoke(a.id), onSuccess: refresh });
  const subject = a.subject as { provider?: string; model?: string };
  const run = useMutation({ mutationFn: () => api.compatTest(subject.provider ?? "", subject.model ?? "", a.id), onSettled: refresh });
  const provider = providers.find((p) => p.id === subject.provider);
  // PS-12 (§4): a card applied on its own page says where instead of Approve, as on At a glance.
  const where = appliedElsewhere(a);
  // The shared approval card (U1.2): this page's Deny isn't gated on presence today, and stays so;
  // the page's own banner is the presence explanation its Approve points to.
  return (
    <ApprovalCard
      approval={a}
      presence={presence}
      approveLabel={<><Check size={15} /> Approve {usd(a.maxUsd)}</>}
      declineLabel={<><X size={15} /> Deny</>}
      onApprove={() => approve.mutate()}
      onDecline={() => deny.mutate()}
      declineNeedsPresence={false}
      approving={approve.isPending}
      whyId="providers-why"
      appliedAt={where && (where.to
        ? <button type="button" onClick={() => navigate(where.to!)} className="max-w-56 text-end text-sm underline" data-applied-at={where.to}>{where.words}</button>
        : <span className="max-w-56 text-end text-sm text-subtext" data-applied-at="">{where.words}</span>)}
      data-approval-row={a.id}
      error={approve.error ?? deny.error ?? revoke.error ?? run.error}
      actions={
        <>
          {a.status === "approved" && a.kind === "compat-test" && (
            <Button variant="primary" disabled={run.isPending} onClick={() => run.mutate()}>{run.isPending ? "Running…" : "Run test"}</Button>
          )}
          {(a.status === "approved" || a.status === "consumed") && <Button onClick={() => revoke.mutate()}>Stop spending</Button>}
        </>
      }
    >
      {provider && a.kind === "compat-test" && <div className="mt-0.5 text-xs text-subtext">Sent to {provider.baseUrl} through the gateway, which enforces the ceiling.</div>}
    </ApprovalCard>
  );
}

// ---------- provider cards

function ProviderCard({ provider: p, storeKind, approvals }: { provider: Provider; storeKind?: string; approvals: Approval[] }) {
  const client = useQueryClient();
  const refresh = () => client.invalidateQueries({ queryKey: ["providers"] });
  const check = useMutation({ mutationFn: () => api.checkProvider(p.id), onSettled: refresh });
  const keysStored = p.credentials.every((c) => c.stored);
  return (
    <Section
      title={p.name}
      aside={
        <Button disabled={!keysStored || check.isPending} onClick={() => check.mutate()}>
          <RefreshCw size={14} className={cx(check.isPending && "animate-spin")} /> Check connection (free)
        </Button>
      }
    >
      {/* U2.4: the card's state in words; the rest one step away, open by itself when the card needs you. */}
      <p className="m-0 text-sm text-text" data-provider-state={p.id}>{providerLine(p, relativeTime, usd)}</p>
      <details className="mt-2" open={providerNeedsYou(p) || undefined} data-provider-details={p.id}>
      <summary className="cursor-pointer text-sm text-subtext">{p.kind === "model-api" ? "Its endpoint, keys, checks, models and credit" : "Its keys, checks and credit"}</summary>
      {p.kind === "model-api" && <Endpoint provider={p} />}
      <div className="mt-3 flex flex-col gap-2">
        {p.credentials.map((c) => <Credential key={c.name} provider={p.id} name={c.name} stored={c.stored} storeKind={storeKind} />)}
      </div>
      <ErrorText error={check.error} />
      {p.lastCheck && <CheckResult check={p.lastCheck} />}
      {p.models.length > 0 && <Models provider={p} />}
      {p.id === "modal" && <ModalEstimate />}
      {p.kind === "compute" && (
        <p className="mt-3 mb-0 text-sm text-subtext">
          Each run needs its own approval. Its worst case is Modal's published Sandbox rates for the requested CPU, memory and GPU, times the timeout.
        </p>
      )}
      <Credits provider={p} approvals={approvals} />
      <ul className="mt-3 mb-0 ps-5 text-sm leading-relaxed text-subtext">
        {p.notes.map((n) => <li key={n}>{n}</li>)}
      </ul>
      </details>
    </Section>
  );
}

/** I1.11 (I1-R3): MROS's own estimate of this month's Modal spend, beside Modal's own monthly
 *  figure (its connection check's "This month"): an estimate, never billing. */
function ModalEstimate() {
  const spend = useQuery({ queryKey: ["spend"], queryFn: api.spend });
  const m = spend.data?.modal;
  if (!m || m.thisMonthUsd === undefined) return null;
  return (
    <p className="mt-3 mb-0 text-sm" data-modal-estimate>
      MROS's estimate this month (since {m.monthFrom}): {usd(m.thisMonthUsd)}.{" "}
      <span className="text-subtext">From its own shard timings and Modal's published rates: an estimate, never billing. Modal's own figure is its connection check's "This month".</span>
    </p>
  );
}

function Endpoint({ provider: p }: { provider: Provider }) {
  const client = useQueryClient();
  const [url, setUrl] = useState(p.baseUrl);
  const save = useMutation({ mutationFn: (baseUrl: string | null) => api.setProvider(p.id, { baseUrl }), onSuccess: () => client.invalidateQueries({ queryKey: ["providers"] }) });
  const changed = url.trim() !== p.baseUrl;
  return (
    <div>
      <div className="flex items-center gap-2">
        <span className="w-28 shrink-0 text-sm text-subtext">Endpoint</span>
        <input aria-label={`${p.name} endpoint`} value={url} onChange={(e) => setUrl(e.target.value)} className={cx(FIELD_BOX, "min-w-0 flex-1 font-mono")} />
        {changed && <Button disabled={!presence} onClick={() => save.mutate(url.trim())} describedBy={WHY}>Save</Button>}
        {p.baseUrl !== p.defaultBaseUrl && <Button variant="ghost" disabled={!presence} onClick={() => { setUrl(p.defaultBaseUrl); save.mutate(null); }} describedBy={WHY}>Reset</Button>}
      </div>
      <p className="mt-1 mb-0 ms-30 text-xs text-subtext">Your key is sent only to this endpoint. Changing it needs the MROS window.</p>
      {p.endpointProblem && <p className="mt-1 mb-0 ms-30 text-xs"><Marked tone="bad">{p.endpointProblem}. Until then no key is sent.</Marked></p>}
      <ErrorText error={save.error} />
    </div>
  );
}

/**
 * R2.10: the literature services research agents search, each through MROS, and your OpenAlex
 * key: kept in the Keychain, sent to OpenAlex alone, never shown again. What its allowance has
 * left is what OpenAlex's own answers say.
 */
function Literature() {
  const client = useQueryClient();
  const view = useQuery({ queryKey: ["literature"], queryFn: api.literature, refetchInterval: 15_000 });
  const [value, setValue] = useState("");
  const refresh = () => client.invalidateQueries({ queryKey: ["literature"] });
  const save = useMutation({ mutationFn: () => api.setOpenalexKey(value), onSuccess: () => { setValue(""); void refresh(); } });
  const remove = useMutation({ mutationFn: () => api.deleteOpenalexKey(), onSuccess: refresh });
  const check = useMutation({ mutationFn: () => api.checkOpenalex(), onSuccess: refresh });
  const o = view.data?.openalex;
  const alphaxiv = view.data?.services.find((s) => s.id === "alphaxiv");
  return (
    <>
      <h2 className="mt-10 mb-1 text-xl font-semibold">Literature</h2>
      <p className="mt-0 mb-3 text-sm text-subtext">
        The services research agents search, each through MROS. MROS meters no money for them; OpenAlex charges its searches and lists to your key's daily allowance, then to its prepaid balance.
      </p>
      <Section title="OpenAlex" aside={<Button variant="ghost" disabled={check.isPending} onClick={() => check.mutate()}>Check (free)</Button>}>
        <p className="mt-0 mb-2 text-sm">{o ? allowanceLine(o) : view.error ? (view.error as Error).message : "…"}</p>
        <div className="flex items-center gap-2">
          <span className="w-28 shrink-0 text-sm">API key</span>
          <span className={cx("inline-flex w-40 shrink-0 items-center gap-1 text-sm", !o?.keySet && "text-subtext")}>
            <KeyRound size={13} aria-hidden="true" className={o?.keySet ? "text-green" : "text-subtext"} /> {o?.keySet ? "Stored in Keychain" : "Not stored"}
          </span>
          <input
            aria-label="Your OpenAlex API key"
            type="password"
            autoComplete="off"
            value={value}
            disabled={!presence}
            onChange={(e) => setValue(e.target.value)}
            onKeyDown={(e) => e.key === "Enter" && value && save.mutate()}
            placeholder={o?.keySet ? "replace…" : "paste your OpenAlex key"}
            aria-describedby={WHY}
            className={cx(FIELD_BOX, "min-w-0 flex-1 placeholder:text-muted")}
          />
          <Button disabled={!value || !presence || save.isPending} onClick={() => save.mutate()} describedBy={WHY}>Save</Button>
          {o?.keySet && <Button variant="ghost" disabled={!presence || remove.isPending} onClick={() => remove.mutate()} describedBy={WHY}>Remove</Button>}
        </div>
        <p className="mt-2 mb-0 text-xs text-subtext">Sent to api.openalex.org alone, in its Authorization header, never in a URL. Never shown again, and never given to agents or experiments.</p>
        <ErrorText error={save.error ?? remove.error ?? check.error} />
      </Section>
      {alphaxiv && (
        <p className="mt-3 mb-0 text-sm">
          alphaXiv ({alphaxiv.hosts.join(", ")}): {alphaxiv.off ?? "on, as a fallback for OpenAlex's search and arXiv's abstracts (your decision of 2026-11-06). Its agents use it only when their mandate ticks it."}
        </p>
      )}
    </>
  );
}

function Credential({ provider, name, stored, storeKind }: { provider: string; name: string; stored: boolean | null; storeKind?: string }) {
  const client = useQueryClient();
  const [value, setValue] = useState("");
  const refresh = () => client.invalidateQueries({ queryKey: ["providers"] });
  const save = useMutation({ mutationFn: () => api.setCredential(provider, name, value), onSuccess: () => { setValue(""); void refresh(); } });
  const remove = useMutation({ mutationFn: () => api.deleteCredential(provider, name), onSuccess: refresh });
  return (
    <div>
      <div className="flex items-center gap-2">
        <span className="w-28 shrink-0 truncate font-mono text-sm" title={name}>{name}</span>
        <span className={cx("inline-flex w-40 shrink-0 items-center gap-1 text-sm", !stored && "text-subtext")}>
          <KeyRound size={13} aria-hidden="true" className={stored ? "text-green" : "text-subtext"} /> {stored === null ? "Secrets unavailable" : !stored ? "Not stored" : storeKind === "file" ? "Stored (test file)" : "Stored in Keychain"}
        </span>
        <input
          aria-label={`New value for ${name}`}
          type="password"
          autoComplete="off"
          value={value}
          disabled={!presence}
          onChange={(e) => setValue(e.target.value)}
          onKeyDown={(e) => e.key === "Enter" && value && save.mutate()}
          placeholder={stored ? "replace…" : "paste key"}
          aria-describedby={WHY}
          className={cx(FIELD_BOX, "min-w-0 flex-1 placeholder:text-muted")}
        />
        <Button disabled={!value || !presence || save.isPending} onClick={() => save.mutate()} describedBy={WHY}>Save</Button>
        {stored && <Button variant="ghost" disabled={!presence} onClick={() => remove.mutate()} describedBy={WHY}>Remove</Button>}
      </div>
      <ErrorText error={save.error ?? remove.error} />
    </div>
  );
}

function Probe({ label, r }: { label: string; r?: { ok: boolean; httpStatus?: number; latencyMs?: number; error?: string; skipped?: string; body?: string } }) {
  if (!r) return null;
  return (
    <div className="flex gap-2 text-sm">
      <span className="w-28 shrink-0 text-subtext">{label}</span>
      {(() => {
        const words = <>{r.skipped ?? (r.ok ? "OK" : "Failed")}{r.httpStatus !== undefined && ` · HTTP ${r.httpStatus}`}{r.latencyMs !== undefined && ` · ${r.latencyMs} ms`}</>;
        return r.ok ? <Marked tone="ok" data-probe="ok">{words}</Marked> : r.skipped ? <span className="text-subtext" data-probe="skipped">{words}</span> : <Marked tone="bad" data-probe="failed">{words}</Marked>;
      })()}
      {(r.error || (!r.ok && r.body)) && <span className="min-w-0 truncate text-subtext" title={r.error ?? r.body}>{r.error ?? r.body}</span>}
    </div>
  );
}

function CheckResult({ check: c }: { check: ProviderCheck }) {
  return (
    <div className="mt-3 rounded-lg bg-surface px-3 py-2">
      <div className="mb-1 text-sm">
        {c.ok ? <Marked tone="ok">Connection check passed</Marked> : <Marked tone="bad">Connection check did not pass</Marked>}
        <span className="text-subtext"> · <span className="font-mono tabular-nums">{relativeTime(c.checkedAt)}</span> · cost <span className="font-mono">{usd(c.costUsd)}</span></span>
      </div>
      <Probe label="Status" r={c.status} />
      <Probe label="Model list" r={c.models} />
      {c.models?.missing && c.models.missing.length > 0 && <div className="ms-30 text-sm"><Marked tone="bad">Not offered to this key: {c.models.missing.join(", ")}</Marked></div>}
      {c.models?.available && <div className="ms-30 truncate text-xs text-subtext" title={c.models.available.join(", ")}>{c.models.available.length} models offered</div>}
      <Probe label="Costs report" r={c.costs} />
      {c.costs?.ok && <div className="ms-30 text-xs text-subtext">{c.costs.note}</div>}
      {c.modal && (
        <>
          <div className="text-sm"><span className="inline-block w-28 text-subtext">Client</span>{c.modal.client ?? "modal not found on PATH"}</div>
          <Probe label="Token" r={c.modal.auth} />
          <Probe label="Rates" r={c.modal.rates} />
          <Probe label="This month" r={c.modal.summary} />
          {c.modal.note && <div className="ms-30 text-xs text-subtext">{c.modal.note}</div>}
        </>
      )}
    </div>
  );
}

function Models({ provider: p }: { provider: Provider }) {
  return (
    <table className="mt-3 w-full border-collapse text-sm">
      <thead>
        <tr className="text-start text-dense text-subtext">
          <th className="py-1 pe-3 text-start font-normal">Model</th>
          <th className="py-1 pe-3 text-start font-normal">Input · cached · output per 1M</th>
          <th className="py-1 pe-3 font-normal">Tool calls</th>
          <th className="py-1 font-normal">Compatibility</th>
        </tr>
      </thead>
      <tbody>
        {p.models.map((m) => <ModelRow key={m.id} provider={p} model={m} />)}
      </tbody>
    </table>
  );
}

function ModelRow({ provider: p, model: m }: { provider: Provider; model: ProviderModel }) {
  const client = useQueryClient();
  const ask = useMutation({
    mutationFn: () => api.requestApproval({ kind: "compat-test", provider: p.id, model: m.id }),
    onSuccess: () => client.invalidateQueries({ queryKey: ["providers"] }),
  });
  const compat = m.compatibility;
  return (
    <tr className="border-t border-border-variant align-top">
      <td className="py-2 pe-3">
        <div className="font-mono">{m.id}</div>
        <div className="text-xs text-subtext">{m.note}</div>
        {m.dataUse && <div className="text-xs"><Marked tone="warn">{m.dataUse}</Marked></div>}
      </td>
      <td className="py-2 pe-3 font-mono whitespace-nowrap tabular-nums">${m.price.input} · ${m.price.cached} · ${m.price.output}</td>
      <td className="py-2 pe-3">{m.tools ? "yes" : "no"}{!m.structuredOutput && <div className="text-xs text-subtext">no JSON mode</div>}</td>
      <td className="py-2">
        {compat ? (
          <div title={compat.steps.map((s) => `${s.ok ? "✓" : "✗"} ${s.name}: ${s.detail}`).join("\n")}>
            {compat.ok ? <Marked tone="ok">Passed</Marked> : <Marked tone="bad">Failed</Marked>} <span className="font-mono text-xs text-subtext tabular-nums">{relativeTime(compat.at)} · {usd(compat.spentUsd)}</span>
          </div>
        ) : (
          <span className="text-subtext">Not tested</span>
        )}
        {!compat?.ok && (
          <Button className="mt-1" disabled={ask.isPending} onClick={() => ask.mutate()}>Request test (≤ {usd(m.compatTestEstimate.ceilingUsd)})</Button>
        )}
        <ErrorText error={ask.error} />
      </td>
    </tr>
  );
}

function Credits({ provider: p, approvals }: { provider: Provider; approvals: Approval[] }) {
  const client = useQueryClient();
  const [credit, setCredit] = useState(p.creditEntered?.toString() ?? "");
  const save = useMutation({
    mutationFn: () => api.setProvider(p.id, { creditUsd: credit.trim() === "" ? null : Number(credit) }),
    onSuccess: () => client.invalidateQueries({ queryKey: ["providers"] }),
  });
  return (
    <div className="mt-3 grid grid-cols-[7rem_1fr] gap-x-2 gap-y-1 text-sm">
      <span className="text-subtext">Your credit</span>
      <span className="flex items-center gap-2">
        $<input aria-label={`${p.name} credit you were given`} value={credit} onChange={(e) => setCredit(e.target.value)} inputMode="decimal" placeholder="amount" className="w-24 rounded border border-border bg-transparent px-2 py-0.5 font-mono text-text" />
        {credit !== (p.creditEntered?.toString() ?? "") && <Button disabled={!presence} onClick={() => save.mutate()} describedBy={WHY}>Save</Button>}
        <span className="text-xs text-subtext">entered by you, not reported by {p.name}</span>
      </span>
      {p.kind === "model-api" ? (
        <>
          <span className="text-subtext">Spent via MROS</span>
          <span>{usd(p.spentThroughMros)} <span className="text-xs text-subtext">estimated from usage, from this machine's calls only</span></span>
        </>
      ) : (
        <>
          <span className="text-subtext">Approved</span>
          <span>
            {usd(approvals.filter((a) => a.kind === "modal-run" && (a.status === "approved" || a.status === "consumed")).reduce((sum, a) => sum + a.maxUsd, 0))}{" "}
            <span className="text-xs text-subtext">worst case of approved runs; Modal's billing report has the actual cost</span>
          </span>
        </>
      )}
      <span className="text-subtext">Balance</span>
      <span className="text-subtext">{p.balance}</span>
    </div>
  );
}

// ---------- the ledger

function Ledger({ totals, calls }: { totals: UsageTotal[]; calls: ModelCall[] }) {
  // U1.6: above 100% text the Error column keeps 4rem; the table then scrolls sideways (a data table may)
  // rather than squeeze its header to a letter.
  const larger = useAppearance().textScale > 100;
  // U1.6: the recent calls' columns as you last chose them, kept in your layout. Until your layout is read
  // (or if it can't be), the table's own, and a choice lasts as long as the table.
  const { ui, save } = useUiState();
  return (
    <section className="mt-10">
      <h2 className="mt-0 mb-1 text-xl font-semibold">Usage ledger</h2>
      <p className="mt-0 mb-3 text-sm text-subtext">Every model call through the gateway, with tokens, estimated cost, failures and retries. Prompts and completions are never recorded.</p>
      {totals.length === 0 ? (
        <Empty>No model calls yet. Nothing has been spent.</Empty>
      ) : (
        <div className="rounded-xl border border-border-variant px-5 py-3">
          <table className="w-full border-collapse text-sm">
            <thead>
              <tr className="text-dense text-subtext">
                <th className="py-1 pe-3 text-start font-normal">Model</th>
                <th className="py-1 pe-3 text-start font-normal">Calls</th>
                <th className="py-1 pe-3 text-start font-normal">Failed · retried</th>
                <th className="py-1 pe-3 text-start font-normal">Tokens in (cached) · out (reasoning)</th>
                <th className="py-1 pe-3 text-start font-normal">Estimated</th>
                <th className="py-1 text-start font-normal">Provider cost</th>
              </tr>
            </thead>
            <tbody>
              {totals.map((t) => (
                <tr key={`${t.provider}/${t.model}`} className="border-t border-border-variant">
                  <td className="py-1.5 pe-3 font-mono">{t.provider}/{t.model}</td>
                  <td className="py-1.5 pe-3 font-mono tabular-nums">{t.calls}</td>
                  <td className="py-1.5 pe-3 font-mono tabular-nums">{t.failures} · {t.retries}</td>
                  <td className="py-1.5 pe-3 font-mono tabular-nums">{t.promptTokens.toLocaleString()} ({t.cachedTokens.toLocaleString()}) · {t.completionTokens.toLocaleString()} ({t.reasoningTokens.toLocaleString()})</td>
                  <td className="py-1.5 pe-3"><span className="font-mono tabular-nums">{usd(t.estimatedUsd)}</span>{t.withoutUsage > 0 && <div className="text-xs"><Marked tone="warn">{t.withoutUsage} without usage, charged in full</Marked></div>}</td>
                  <td className="py-1.5 text-subtext">{t.actualUsd === null ? "not reported" : <span className="font-mono tabular-nums">{usd(t.actualUsd)}</span>}</td>
                </tr>
              ))}
            </tbody>
          </table>
          {/* U2.4: its recent calls one step away; their columns as you chose them, as before. */}
          <details className="mt-4" data-ledger-calls>
          <summary className="cursor-pointer"><span className="text-sm font-semibold">Recent calls</span> <span className="text-sm text-subtext">· the {Math.min(25, calls.length)} newest</span></summary>
          {/* The shared data table (U1.2): the same 25 newest calls and the same words, now with a header. */}
          <DataTable
            label="Recent calls"
            rows={calls.slice(0, 25)}
            keyOf={(c) => c.id}
            rowHeight={28}
            height={28 * 26}
            className="text-xs"
            {...(ui ? { savedColumns: ui["columns:recent-calls"], onColumns: (shown: string[]) => save({ "columns:recent-calls": shown }) } : {})}
            columns={[
              { id: "when", header: "When", cell: (c) => <span className="font-mono text-subtext tabular-nums">{relativeTime(c.startedAt)}</span>, width: "6rem" },
              { id: "model", header: "Model", cell: (c) => <span className="font-mono">{c.model}</span>, width: "minmax(8rem, 1.4fr)" },
              { id: "role", header: "Role", cell: (c) => c.role, width: "7rem" },
              // A call's status: ok after a check, in flight as a working state, anything else after a red cross.
              { id: "status", header: "Status", cell: (c) => (c.status === "ok" ? <Marked tone="ok">{c.status}{c.attempt > 1 && ` (try ${c.attempt})`}</Marked> : c.status === "in_flight" ? <StateChip status="running" label={`${c.status}${c.attempt > 1 ? ` (try ${c.attempt})` : ""}`} /> : <Marked tone="bad">{c.status}{c.attempt > 1 && ` (try ${c.attempt})`}</Marked>), width: "7rem" },
              { id: "tokens", header: "Tokens in → out", cell: (c) => `${c.promptTokens ?? "–"} → ${c.completionTokens ?? "–"}`, width: "9rem", figure: true },
              { id: "usd", header: "Estimated", cell: (c) => usd(c.estimatedUsd ?? c.reservedUsd), width: "6rem", figure: true },
              { id: "error", header: "Error", cell: (c) => <span className="text-subtext">{c.errorType}</span>, width: larger ? "minmax(4rem, 1fr)" : "1fr" },
            ]}
          />
          </details>
        </div>
      )}
    </section>
  );
}

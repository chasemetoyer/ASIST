// U2.1: the Overview, the start page (docs/U2-1-OVERVIEW.md): what A.S.I.S.T. is doing, in five seconds. Its
// order is yours (2026-11-08): the state line; Research, with Needs you beside it; Agents and the latest
// results; Spending; then, below the first screen, your decisions and the links that were the Agent Control
// Center's "At a glance". Every read is one that already exists, and every figure keeps its label.
import { Fragment } from "react";
import { useMutation, useQueries, useQuery, useQueryClient } from "@tanstack/react-query";
import { api, presence, relativeTime } from "../api";
import { navigate } from "../router";
import { parseRoute } from "../routes";
import { PAGE_LABEL, type PageId } from "../shell/nav";
import { useUiState } from "../shell/uiState";
import { appliedElsewhere, authorizationReason, cardLines, needsYou, spendLines, usd, type Spend } from "../views/control";
import { agentCounts, agentStatus, claimCounts, objectiveState, orderAgents, planSummary, RESULT_KINDS, renewalDue, resultKind, resultWords, runtimeWords, sourceWords, stateLine, type ObjectiveState } from "../views/overview";
import { planLine, planStrip, stageName, type ResearchObjectiveView } from "../research";
import { openProposals } from "../stagnation";
import { ApprovalCard, expiryWords } from "../components/ApprovalCard";
import { ErrorState, LoadingState } from "../components/States";
import { InlineError } from "../components/InlineError";
import { StateChip } from "../components/StateChip";
import { TechDiagram } from "../components/TechDiagram";
import { Mark } from "../components/Mark";
import { cx } from "../ui";
import type { TimelineEvent } from "../views/timeline";

/** The server lists the newest 100 approvals (src/api.rs, `list_approvals`). */
const APPROVALS_CAP = 100;
/** The cards shown by spending's bars and by its details, of `/api/spend`'s list, sorted most spent first. */
const BARS_SHOWN = 3;
const CARDS_SHOWN = 6;
/** A continuation is named in Needs you this many days before it ends. */
const EXPIRY_DAYS = 14;
const SMALL = "h-7 rounded border border-border px-2 text-xs text-text hover:bg-surface";
const CARD = "min-w-0 rounded-xl border border-border-variant bg-background px-4 py-3";
const HEAD = "mt-0 mb-2 flex items-baseline justify-between gap-3 text-sm font-semibold";
/** A part's heading row: its heading, named by its words alone, and its link beside it, outside it. */
const HEAD_ROW = "mb-2 flex items-baseline justify-between gap-3";
const HEAD_TEXT = "m-0 text-sm font-semibold";
const MORE = "text-xs font-normal text-subtext underline hover:text-text";

/** Whether your last location still exists (U1.3's resume, moved here): a chat or project you've since
 *  deleted gets no link. */
function locationExists(href: string, chats: { id: string }[], projects: { id: string }[]) {
  const route = parseRoute(new URL(href, location.origin).pathname);
  if (route.kind === "chat") return chats.some((c) => c.id === route.chatId);
  if (route.kind === "project") return projects.some((p) => p.id === route.projectId);
  return route.kind === "page" && route.page !== "overview";
}

/** Where "back to where you were" goes, in words: the page's name, or your last chat or project. */
function backLabel(href: string): string {
  const r = parseRoute(href.split("?")[0]);
  if (r.kind === "page") return PAGE_LABEL[r.page as PageId] ?? r.page;
  if (r.kind === "chat") return "your last chat";
  if (r.kind === "project") return "your last project";
  return href;
}

export function OverviewPage() {
  const client = useQueryClient();
  const { ui } = useUiState();
  const chats = useQuery({ queryKey: ["chats"], queryFn: api.chats });
  const projects = useQuery({ queryKey: ["projects"], queryFn: api.projects });
  const research = useQuery({ queryKey: ["research-objectives"], queryFn: api.researchObjectives });
  // Every objective not ended, one not started included (the Research pane's "Not started"); one MROS couldn't
  // read is in Needs you instead.
  const active = (research.data ?? []).filter((o) => !o.unreadable && o.state !== "ended");
  const views = useQueries({ queries: active.map((o) => ({ queryKey: ["research", o.root], queryFn: () => api.research(o.root) })) });
  const approvals = useQuery({ queryKey: ["approvals"], queryFn: api.approvals });
  // The blocked count and its first ticket, as "At a glance" read them (its key is its own; see U1.4).
  const blocked = useQuery({ queryKey: ["tickets", "blocked", "first"], queryFn: () => api.ticketsAll({ status: "blocked", limit: "1" }) });
  // Each agent's status: the tickets naming it, running, queued or blocked.
  const byStatus = useQueries({
    queries: (["running", "queued", "blocked"] as const).map((status) => ({ queryKey: ["tickets", "overview", status], queryFn: () => api.ticketsAll({ status, limit: "500" }) })),
  });
  const engine = useQuery({ queryKey: ["engine"], queryFn: api.engine });
  const profiles = useQuery({ queryKey: ["profiles"], queryFn: api.profiles });
  const setUp = (profiles.data ?? []).filter((p) => p.setUp);
  // AC-28: each set-up profile's open stagnation proposals, read once (its panel polls them while open).
  const proposals = useQueries({ queries: setUp.map((p) => ({ queryKey: ["proposals", p.id], queryFn: () => api.profileProposals(p.id) })) });
  const spend = useQuery({ queryKey: ["spend"], queryFn: api.spend });
  const results = useQuery({ queryKey: ["event-log", "overview-results"], queryFn: () => api.eventLog({ kinds: RESULT_KINDS.join(","), limit: "5" }) });
  const pending = (approvals.data ?? []).filter((a) => a.status === "pending");
  const decide = useMutation({
    mutationFn: ({ id, yes }: { id: string; yes: boolean }) => (yes ? api.approveApplied(id) : api.deny(id)),
    onSettled: () => void client.invalidateQueries({ queryKey: ["approvals"] }),
  });
  const why = authorizationReason(presence);
  const now = Date.now();

  // Each active objective, with its own view when read.
  const objectives = active.map((o, i) => ({ o, view: views[i]?.data as ResearchObjectiveView | undefined, error: views[i]?.error }));
  const continuedStopped = objectives.flatMap(({ o, view }) => {
    const s = view?.plan?.status;
    return s?.state === "continued" && s.stopped ? [{ root: o.root, title: o.title, stage: stageName(s.stopped.stage) }] : [];
  });
  const expiring = objectives.flatMap(({ o, view }) => {
    const days = renewalDue(o.root, view, pending, now, EXPIRY_DAYS);
    return days === null ? [] : [{ root: o.root, title: o.title, days }];
  });
  const items = needsYou({
    cards: pending.map((a) => ({ id: a.id, title: a.title })),
    blocked: { count: blocked.data?.count ?? 0, first: blocked.data?.tickets[0]?.ticket.id ?? null },
    stoppedPlans: (research.data ?? []).filter((r) => r.state === "stopped" || r.state === "waiting-for-your-choice").map((r) => ({ root: r.root, title: r.title })),
    continuedStopped,
    expiring,
    unreadable: (research.data ?? []).flatMap((r) => (r.unreadable ? [{ root: r.root, title: r.title, reason: r.unreadable }] : [])),
    proposals: setUp.map((p, i) => ({ profileId: p.id, name: p.name, open: openProposals(proposals[i]?.data?.proposals ?? []).length })),
  });

  const profileIds = (i: number) => (byStatus[i]?.data?.tickets ?? []).map((t) => t.ticket.profileId);
  const tickets = { running: profileIds(0), queued: profileIds(1), blocked: profileIds(2) };
  const agents = orderAgents(setUp.map((p) => { const a = agentStatus(p.id, tickets); return { p, a, state: a.state }; }));
  const objectiveStates: ObjectiveState[] = objectives.map(({ o, view }) => objectiveState(o, view?.plan?.status));
  const sp = spend.data as unknown as Spend | undefined;
  const line = stateLine({ running: byStatus[0]?.data?.count ?? 0, slotsWorking: engine.data?.active.length ?? 0, objectives: objectiveStates, blocked: blocked.data?.count ?? 0, meteredUsd: sp ? sp.total.meteredUsd : null });
  const cards = sp ? cardLines(sp) : [];
  const last = ui?.lastLocation;
  const back = last && last !== "/" && chats.data && projects.data && locationExists(last, chats.data, projects.data) ? last : null;

  return (
    <div data-overview className="flex flex-col gap-3">
      <header className="flex flex-wrap items-end justify-between gap-x-6 gap-y-1">
        <h1 className="m-0 text-display font-semibold">Overview</h1>
        {back && (
          <button type="button" onClick={() => navigate(back)} className="text-sm text-subtext underline hover:text-text" data-back={back}>
            Back to {backLabel(back)}
          </button>
        )}
      </header>
      <p className="m-0 text-base text-text" data-state-line>{line}</p>

      <div className="grid grid-cols-12 gap-3">
        <section aria-labelledby="ov-research" className={cx(CARD, "col-span-12 lg:col-span-7")} data-part="research">
          <h2 id="ov-research" className={HEAD}>Research</h2>
          {research.isError ? <ErrorState error={research.error} className="m-0" /> : !research.data ? <LoadingState /> : objectives.length === 0 ? (
            <p className="m-0 text-sm text-subtext">No research objective is active.</p>
          ) : (
            <ul className="m-0 flex list-none flex-col gap-3 p-0">
              {objectives.map(({ o, view, error }) => {
                const counts = view ? claimCounts(view.records) : null;
                const plan = view?.plan ? planSummary(planLine(view.plan)) : null;
                const expires = view?.continuation?.expiresAt;
                return (
                  <li key={o.root} data-objective={o.root}>
                    <div className="flex items-baseline justify-between gap-3">
                      <p className="m-0 min-w-0 truncate text-sm font-semibold">{o.title}</p>
                      <button type="button" onClick={() => navigate(`/agents?ticket=${encodeURIComponent(o.root)}`)} className={MORE}>Its panel ›</button>
                    </div>
                    {error ? <InlineError error={error} className="mt-1" /> : !view ? <LoadingState /> : (
                      <>
                        <p className="mt-0.5 mb-0 text-xs text-subtext" data-plan-line>
                          {!o.state ? "Not started." : plan ? plan.line : "Not a research plan."}
                          {expires ? ` Its continuation ${expiryWords(expires)}.` : ""}
                        </p>
                        {plan?.more && (
                          // The whole line, each held claim and what you can do, one step away.
                          <details className="mt-0.5 text-xs text-subtext" data-plan-more>
                            <summary className="cursor-pointer">Why, in full</summary>
                            <p className="mt-1 mb-0">{plan.more}</p>
                          </details>
                        )}
                        {view.plan && (
                          <div className="mt-2">
                            <TechDiagram compact label={`${o.title}: its plan's stages`} stages={planStrip(view.plan)} />
                          </div>
                        )}
                        {counts && (
                          <p className="mt-1 mb-0 text-xs" data-claim-counts>
                            <span className="font-mono tabular-nums">{counts.claims}</span> claims · <span className="font-mono tabular-nums">{counts.verified}</span> verified by MROS's check
                            {counts.standings.length > 0 && <> · standing: {counts.standings.map((s, n) => <span key={s.standing}>{n > 0 && ", "}<span className="font-mono tabular-nums">{s.n}</span> {s.word}</span>)}</>}
                            {counts.reviews > 0 && <> · <span className="font-mono tabular-nums">{counts.reviews}</span> review{counts.reviews === 1 ? "" : "s"}</>}
                          </p>
                        )}
                      </>
                    )}
                  </li>
                );
              })}
            </ul>
          )}
        </section>

        <section aria-labelledby="needs-title" className={cx(CARD, "col-span-12 lg:col-span-5", items.length > 0 && "border-[var(--status-blocked)]")} data-part="needs">
          <h2 id="needs-title" className={HEAD}>Needs you</h2>
          {items.length === 0 ? <p className="m-0 text-sm text-subtext">Nothing waits on you now.</p> : (
            <ul className="m-0 flex list-none flex-col gap-1.5 p-0 text-sm">
              {items.map((i, n) => (
                <li key={`${n}:${i.label}`} className="flex items-start gap-2">
                  <Mark tone="warn" />
                  <button type="button" onClick={() => navigate(i.to)} className="text-start underline" data-needs={i.to}>{i.label}</button>
                </li>
              ))}
            </ul>
          )}
        </section>

        <section aria-labelledby="ov-agents" className={cx(CARD, "col-span-12 md:col-span-6")} data-part="agents">
          <div className={HEAD_ROW}><h2 id="ov-agents" className={HEAD_TEXT}>Agents</h2><button type="button" onClick={() => navigate("/agents")} className={MORE}>Agent Control Center ›</button></div>
          {!profiles.data ? <LoadingState /> : setUp.length === 0 ? <p className="m-0 text-sm text-subtext">No agent profile is set up yet.</p> : (
            <>
              {/* Each one at work, blocked or waiting on a line of its own, with its mark, its word and its tickets;
                  the idle ones named together under their word (Design A gives idle no mark). */}
              {agents.active.length > 0 && (
                <ul className="m-0 mb-1 flex list-none flex-col gap-1 p-0 text-sm">
                  {agents.active.map(({ p, a }) => (
                    <li key={p.id} className="flex min-w-0 items-baseline gap-1.5" data-agent={p.id} data-agent-state={a.state}>
                      <StateChip status={a.status} label={a.state} withLabel={false} />
                      <span className="min-w-0 truncate font-medium">{p.name}</span>
                      <span className="shrink-0 text-xs text-text" data-agent-word>{a.state}</span>
                      <span className="min-w-0 truncate text-xs text-subtext">{agentCounts(a)}</span>
                    </li>
                  ))}
                </ul>
              )}
              {agents.idle.length > 0 && (
                <p className="m-0 text-sm" data-agent-group="idle">
                  <span className="text-xs text-subtext" data-agent-group-word>Idle:</span>{" "}
                  {agents.idle.map(({ p }, i) => <Fragment key={p.id}>{i > 0 && ", "}<span data-agent={p.id} data-agent-state="idle">{p.name}</span></Fragment>)}
                </p>
              )}
            </>
          )}
          {engine.data ? (
            <p className="mt-2 mb-0 text-xs text-subtext" data-engine>
              The engine: <span className="font-mono tabular-nums">{engine.data.active.length}</span> of <span className="font-mono tabular-nums">{engine.data.maxWorkers}</span> slots working · <span className="font-mono tabular-nums">{engine.data.queued}</span> queued · <span className="font-mono tabular-nums">{engine.data.waiting}</span> waiting
            </p>
          ) : <LoadingState />}
          {setUp.length > 0 && (
            // Each profile's runtime and active version, as "At a glance" listed them (AC-40), one step away.
            <details className="mt-1 text-xs" data-agent-runtimes>
              <summary className="cursor-pointer text-subtext">Each one's runtime and version</summary>
              <ul className="m-0 mt-1 list-none p-0">
                {setUp.map((p) => <li key={p.id} className="truncate" data-agent-runtime={p.id}>{p.name}: {runtimeWords(p.runtime, p.active?.version.name ?? null)}</li>)}
              </ul>
            </details>
          )}
        </section>

        <section aria-labelledby="ov-results" className={cx(CARD, "col-span-12 md:col-span-6")} data-part="results">
          <div className={HEAD_ROW}><h2 id="ov-results" className={HEAD_TEXT}>Latest results</h2><button type="button" onClick={() => navigate("/activity")} className={MORE}>Activity ›</button></div>
          {results.isError ? <ErrorState error={results.error} className="m-0" /> : !results.data ? <LoadingState /> : results.data.events.length === 0 ? (
            <p className="m-0 text-sm text-subtext">No result is recorded yet.</p>
          ) : (
            <ul className="m-0 list-none p-0">
              {results.data.events.map((e: TimelineEvent) => (
                <li key={e.id} className="grid grid-cols-[minmax(0,1fr)_auto] items-baseline gap-x-2 border-t border-border-variant py-0.5 first:border-t-0" data-result={e.kind}>
                  {/* Its link: Activity, filtered to its kind (a link's filters are applied and saved, as U1.6 made them). */}
                  <button type="button" onClick={() => navigate(`/activity?kinds=${encodeURIComponent(e.kind)}`)} className="min-w-0 truncate text-start text-sm hover:underline" data-result-link={e.kind}><span className="font-semibold">{resultKind(e)}</span> {resultWords(e)}</button>
                  {/* Whose word it is, and when, on the same line. */}
                  <span className="whitespace-nowrap text-xs text-subtext">{sourceWords(e.source)} · <span className="font-mono tabular-nums">{relativeTime(e.at)}</span></span>
                </li>
              ))}
            </ul>
          )}
        </section>

        <section aria-labelledby="spend-title" className={cx(CARD, "col-span-12")} data-testid="spend" data-part="spending">
          {/* Its total on the heading's line. */}
          <div className={HEAD_ROW}>
            <h2 id="spend-title" className={HEAD_TEXT}>Spending</h2>
            {sp && <p className="m-0 min-w-0 flex-1 truncate text-sm" data-spend-total title={sp.labels.metered}><span className="font-mono tabular-nums">{usd(sp.total.meteredUsd)}</span> metered · each card against its ceiling</p>}
            <button type="button" onClick={() => navigate("/providers")} className={MORE}>Providers &amp; Spending ›</button>
          </div>
          {spend.isError ? <ErrorState error={spend.error} className="m-0" /> : !sp ? <LoadingState /> : (
            <>
              {cards.length === 0 ? <p className="m-0 text-sm text-subtext">No card has spent yet.</p> : (
                <ul className="m-0 grid list-none grid-cols-1 gap-x-5 gap-y-2 p-0 sm:grid-cols-3">
                  {cards.slice(0, BARS_SHOWN).map((c) => (
                    <li key={c.id} className="min-w-0" data-bar={c.id}>
                      <p className="m-0 truncate text-xs">{c.title}</p>
                      {c.max !== null && (
                        <span className="my-1 block h-2 overflow-hidden rounded-full border border-border-variant bg-surface" role="img" aria-label={`${usd(c.spent)} metered of a ${usd(c.max)} ceiling`}>
                          <span className="block h-full bg-text" style={{ width: `${Math.min(100, (c.spent / c.max) * 100)}%` }} />
                        </span>
                      )}
                      <p className="m-0 text-xs text-subtext"><span className="font-mono text-text tabular-nums">{usd(c.spent)}</span> metered{c.max !== null ? ` of ${usd(c.max)}` : ""}</p>
                    </li>
                  ))}
                </ul>
              )}
              <details className="mt-2 text-sm" data-spend-details>
                <summary className="cursor-pointer text-xs text-subtext">Every figure, and every card</summary>
                <dl className="mt-2 mb-0 grid max-w-md grid-cols-[1fr_auto] gap-x-3 gap-y-0.5">
                  {spendLines(sp).map((l) => (
                    <div key={l.kind} className="contents" data-spend={l.kind}>
                      <dt title={l.note}>{l.label}</dt><dd className="m-0 text-end font-mono tabular-nums">{usd(l.usd)}</dd>
                    </div>
                  ))}
                </dl>
                <h3 className="mt-3 mb-1 text-sm font-semibold">By card</h3>
                <ul className="m-0 list-none p-0 text-xs">
                  {cards.slice(0, CARDS_SHOWN).map((c) => <li key={c.id} data-card={c.id}>{c.title}: <span className="font-mono tabular-nums">{usd(c.spent)}{c.max !== null ? ` of ${usd(c.max)}` : ""}</span></li>)}
                </ul>
                {cards.length > CARDS_SHOWN && <p className="mt-1 mb-0 text-xs text-subtext" data-capped="cards">The <span className="font-mono">{CARDS_SHOWN}</span> most spent of <span className="font-mono">{cards.length}</span> cards.</p>}
                <button type="button" onClick={() => void spend.refetch()} className={`mt-2 ${SMALL}`}>Refresh</button>
              </details>
            </>
          )}
        </section>
      </div>

      {/* Below the first screen: the decisions and the links that were the Agent Control Center's "At a glance". */}
      <div className="mt-4 grid items-start gap-3 md:grid-cols-2">
        <section role="group" aria-labelledby="authorize-title" className={CARD}>
          <h2 id="authorize-title" className="mt-0 mb-2 text-base font-semibold">Requires your authorization</h2>
          {why && <p id="authorize-why" data-testid="authorize-why" className="mt-0 mb-2 text-sm">{why}</p>}
          {pending.length === 0 ? <p className="m-0 text-sm text-subtext">No card waits for your decision.</p> : (
            <ul className="m-0 list-none p-0 text-sm">
              {pending.map((a) => {
                const where = appliedElsewhere(a);
                return (
                  <li key={a.id}>
                    {/* The shared approval card, compact (U1.2): Approve and Deny both need you here, as before.
                        A card applied on its own page says where instead (U1.4 §4). */}
                    <ApprovalCard
                      compact approval={a} presence={presence} approveLabel="Approve" declineLabel="Deny"
                      onApprove={() => decide.mutate({ id: a.id, yes: true })} onDecline={() => decide.mutate({ id: a.id, yes: false })}
                      declineNeedsPresence approving={decide.isPending} declining={decide.isPending} whyId="authorize-why" data-pending={a.id}
                      appliedAt={where && (where.to
                        ? <button type="button" onClick={() => navigate(where.to!)} className="order-last w-full text-start text-sm underline" data-applied-at={where.to}>{where.words}</button>
                        : <span className="order-last w-full text-sm text-subtext" data-applied-at="">{where.words}</span>)}
                    />
                  </li>
                );
              })}
            </ul>
          )}
          {(approvals.data?.length ?? 0) >= APPROVALS_CAP && <p className="mt-2 mb-0 text-xs text-subtext" data-capped="approvals">Among the newest <span className="font-mono">{APPROVALS_CAP}</span> cards only: older ones aren't listed here.</p>}
          <InlineError error={decide.error} className="mt-2" />
        </section>
        <section role="group" aria-labelledby="info-title" className={CARD}>
          <h2 id="info-title" className="mt-0 mb-2 text-base font-semibold">Information</h2>
          <div className="flex flex-wrap gap-2">
            <button type="button" onClick={() => navigate("/activity")} className={SMALL}>Open the activity</button>
            <button type="button" onClick={() => navigate("/tasks")} className={SMALL}>Open the tasks</button>
          </div>
        </section>
      </div>
    </div>
  );
}

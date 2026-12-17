import { EvidenceChip } from "../components/FactsLine";
import { ApprovalCard, expiryWords } from "../components/ApprovalCard";
import { InlineError } from "../components/InlineError";
import { Marked, type Tone } from "../components/Mark";
import { usePresenceWhy } from "../components/PresenceWhy";
import { useId, useRef, useState, type ReactNode } from "react";
import { StateChip } from "../components/StateChip";
import { firstStepAt, workflowOf } from "../views/workflow";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { ArrowLeft, Check, Play, RotateCcw, Square } from "lucide-react";
import { api, presence, relativeTime, usd, type Approval } from "../api";
import { Button, cx, Empty, IconButton } from "../ui";
import {
  byId,
  candidateNovelty,
  chainClaimLine,
  chainLine,
  count,
  computeLine,
  continuationLine,
  decisionLine,
  coverageLine,
  factsLines,
  criticLine,
  disagreementLine,
  JUDGE_LABEL,
  judgedLine,
  judgmentLine,
  ledgerLine,
  levelOne,
  linkLine,
  newestOf,
  noveltyLine,
  obstacleLine,
  pilotLines,
  planLine,
  powerLine,
  predictionLine,
  qualityLine,
  REVIEW_VERDICTS,
  resultLines,
  reviewLine,
  short,
  stageName,
  standingLine,
  standingTone,
  standingWord,
  type Candidate,
  type ChainView,
  type ContinuationView,
  type DesignFigures,
  type LinkCheck,
  type PlanView,
  type ResearchObjective,
  type ResearchRecord,
} from "../research";

const NEEDS_WINDOW = "This needs the MROS window: your choice, another round, resuming and your reviews are yours alone.";
/** A claim's standing tone, as a mark (U1.4: hues are marks). */
const TONE: Record<"good" | "warn" | "bad", Tone> = { good: "ok", warn: "warn", bad: "bad" };

/** R2.9: a project's research objectives, and MROS's claim judge. */
export function ResearchPane({ projectId }: { projectId: string }) {
  const list = useQuery({ queryKey: ["research-objectives"], queryFn: api.researchObjectives, refetchInterval: 10_000 });
  const [open, setOpen] = useState<string | null>(null);
  const mine = (list.data ?? []).filter((o) => o.projectId === projectId);
  if (open) {
    return (
      <section aria-label="Research" className="flex min-h-0 flex-1 flex-col">
        <div className="flex shrink-0 items-center gap-2 border-b border-border-variant px-2 py-1.5">
          <IconButton label="Back to research objectives" onClick={() => setOpen(null)}><ArrowLeft size={15} /></IconButton>
          <span className="truncate text-sm">{mine.find((o) => o.root === open)?.title ?? open}</span>
        </div>
        <div className="min-h-0 flex-1 overflow-y-auto px-3 py-3"><ResearchView root={open} /></div>
      </section>
    );
  }
  return (
    <section aria-label="Research" className="min-h-0 flex-1 overflow-y-auto px-3 py-3 text-sm">
      <InlineError error={list.error} className="mb-2" />
      {mine.length ? (
        <>
          {/* PS-8 (U1.4): what the list shows. The server reads MROS's newest 200 objectives and keeps the
              research ones, so the pane can't tell when an older one is left out. */}
          <p data-capped="research" className="m-0 mb-2 text-xs text-subtext"><span className="font-mono">{mine.length}</span> research {mine.length === 1 ? "objective" : "objectives"} in this project, from MROS's newest <span className="font-mono">200</span> objectives.</p>
          <ul aria-label="Research objectives" className="m-0 mb-4 list-none rounded-xl border border-border p-0">
            {mine.map((o) => (
              <li key={o.root} className="border-b border-border-variant last:border-b-0">
                <button type="button" onClick={() => setOpen(o.root)} className="flex w-full flex-col items-start gap-0.5 px-3 py-2 text-start hover:bg-surface">
                  {/* U1.4: found in batch 5: in this column a long title kept its width and ran past the pane; now it's cut with an ellipsis. */}
                  <span className="max-w-full truncate font-medium">{o.title}</span>
                  <span className="text-xs text-subtext" data-objective-line={o.root}><ObjectiveLine o={o} /> · <span className="font-mono">{relativeTime(o.createdAt)}</span></span>
                </button>
              </li>
            ))}
          </ul>
        </>
      ) : (
        list.data && <div className="mb-4"><Empty drawing="research">No research objective in this project. One starts from Agents ▸ Tasks, with a research plan.</Empty></div>
      )}
      <JudgeCard />
    </section>
  );
}

/** RP-3 (U1.4): an objective's line in the list. The list gives a continued plan's state and stage only,
 *  so a continued objective's line reads its research view, the read an opened objective makes. */
function ObjectiveLine({ o }: { o: ResearchObjective }) {
  const continued = o.state === "continued";
  const view = useQuery({ queryKey: ["research", o.root], queryFn: () => api.research(o.root), enabled: continued, refetchInterval: 10_000 });
  // After U1: an objective MROS couldn't read is listed, marked, with MROS's reason; no state is claimed for it.
  if (o.unreadable) return <Marked tone="bad">MROS couldn't read it: {o.unreadable}</Marked>;
  if (!o.state) return <>Not started</>;
  if (!continued) return <>{planLine({ plan: {}, status: { state: o.state, stage: o.stage, outcome: o.outcome ?? undefined }, card: null, steps: [] })}</>;
  if (view.error) return <Marked tone="bad">Its state couldn't be read: {(view.error as Error).message}</Marked>;
  return <>{view.data?.plan ? planLine(view.data.plan) : "Reading its state…"}</>;
}

/** A record's id, short, in mono. */
function Id({ id }: { id: string }) {
  return <span className="font-mono">{short(id)}</span>;
}

/** The server's default renewal: 14 days from when the card is asked (src/api.rs). */
const RENEW_HOURS = 336;

/** U1.4 (R3's deadline): the continuation's line, its expiry in words, and, while R3's plan is stopped,
 * "Ask to renew". The request asks for a $0 card that moves only the expiry; you approve it at the
 * window, where its detail says the new expiry. Asking needs no presence, approving it does. */
function ContinuationSection({ root, c, plan }: { root: string; c: ContinuationView; plan: PlanView | null }) {
  const client = useQueryClient();
  const approvals = useQuery({ queryKey: ["approvals"], queryFn: api.approvals });
  const stopped = plan?.status.state === "continued" && !!plan.status.stopped;
  const waiting = (approvals.data ?? []).find((a) => a.kind === "research-continuation-renewal" && a.status === "pending" && (a.subject as { objective?: string } | null)?.objective === root);
  const ask = useMutation({
    mutationFn: () => api.requestApproval({ kind: "research-continuation-renewal", ticketId: root, continuation: { expiresInHours: RENEW_HOURS } }),
    onSuccess: () => void client.invalidateQueries({ queryKey: ["approvals"] }),
  });
  const words = expiryWords(c.expiresAt);
  const when = new Date(c.expiresAt).toLocaleString();
  const card = waiting ?? ask.data;
  return (
    <div data-continuation className="rounded-xl border border-border-variant px-3 py-2 text-xs">
      <p className="m-0">{continuationLine(c)}</p>
      <p data-expiry className="mt-1 mb-0">
        {words === "expired" ? `Its continuation expired on ${when}.` : `Its continuation ${words} (${when}).`}
        {stopped ? " Its plan is stopped, so it can be renewed, even after it expires." : ""}
      </p>
      {stopped && (card ? (
        <p data-renewal={card.id} className="mt-1 mb-0">A renewal card is waiting for you ({short(card.id)}): approve it at the window, on the Overview or on Providers & Spending.</p>
      ) : (
        <div className="mt-2 flex flex-wrap items-center gap-2">
          <Button disabled={ask.isPending} onClick={() => ask.mutate()}>Ask to renew for 14 days</Button>
          <span className="text-subtext">A $0 card you approve at the window. Only its expiry moves; resuming the plan stays yours.</span>
        </div>
      ))}
      <InlineError error={ask.error} className="mt-1" />
    </div>
  );
}

/** One research objective: its plan, your choice, its records, and each claim's three levels. */
export function ResearchView({ root }: { root: string }) {
  const q = useQuery({ queryKey: ["research", root], queryFn: () => api.research(root), refetchInterval: 5000 });
  if (q.error) return <InlineError error={q.error} />;
  const v = q.data;
  if (!v) return null;
  const records = v.records;
  return (
    <div className="flex flex-col gap-3 text-sm">
      <PlanSection root={root} plan={v.plan} records={records} />
      {v.continuation && <ContinuationSection root={root} c={v.continuation} plan={v.plan} />}
      {v.chain && <ChainSection chain={v.chain} records={records} />}
      <R3Section records={records} />
      <FactsSection plan={v.plan} />
      {v.plan?.card?.status === "pending" && v.plan.status.state === "waiting-for-your-choice" && <ChoiceCard root={root} plan={v.plan} records={records} />}
      <SurveySection records={records} />
      <NoveltySection records={records} />
      <HypothesesSection records={records} />
      <CritiqueSection records={records} />
      <DesignSection records={records} />
      <ClaimsSection root={root} records={records} />
    </div>
  );
}

function Section({ title, count, open = false, children }: { title: string; count?: number; open?: boolean; children: ReactNode }) {
  return (
    <details open={open} className="rounded-xl border border-border-variant px-3 py-2">
      <summary className="cursor-pointer font-medium">{title}{count !== undefined && <span className="ms-1 font-normal text-subtext">({count})</span>}</summary>
      <div className="mt-2 flex flex-col gap-2">{children}</div>
    </details>
  );
}

/** A claim id as an evidence chip (U1.2): its standing in words, never a color; its text on hover. */
function ClaimRef({ id, records }: { id: string; records: ResearchRecord[] }) {
  const r = byId(records, id);
  return <EvidenceChip id={short(id)} title={r ? `${String(r.body.text ?? "")}\n${standingLine(r.standing)}` : "not one of this objective's records"} standing={standingWord(r?.standing)} />;
}

function Refs({ ids, records }: { ids: unknown; records: ResearchRecord[] }) {
  const list = Array.isArray(ids) ? ids.filter((x): x is string => typeof x === "string") : [];
  if (!list.length) return <span className="text-subtext">none</span>;
  return <>{list.map((id) => <ClaimRef key={id} id={id} records={records} />)}</>;
}

function PlanSection({ root, plan, records }: { root: string; plan: PlanView | null; records: ResearchRecord[] }) {
  const client = useQueryClient();
  const resume = useMutation({ mutationFn: () => api.researchResume(root), onSuccess: () => void client.invalidateQueries({ queryKey: ["research", root] }) });
  const whyId = useId();
  // U2.6: a stage's count of steps opens "Its steps" at its first, marked.
  const stepsBox = useRef<HTMLDetailsElement>(null);
  const [marked, setMarked] = useState<number | null>(null);
  const showStep = (seq: number | null) => {
    if (seq === null || !stepsBox.current) return;
    stepsBox.current.open = true;
    setMarked(seq);
    requestAnimationFrame(() => stepsBox.current?.querySelector<HTMLElement>(`[data-step-seq="${seq}"]`)?.scrollIntoView({ block: "nearest" }));
  };
  if (!plan) return <p className="m-0 text-subtext">Not a research plan: its records alone.</p>;
  // R3.7: a plan continued into R3 stops too, saying why in its line.
  const stopped = plan.status.state === "stopped" || (plan.status.state === "continued" && !!plan.status.stopped);
  const forReview = plan.status.state === "continued" ? plan.status.forReview ?? [] : [];
  return (
    <div className="rounded-xl border border-border px-3 py-2">
      <div className="font-medium">{planLine(plan)}</div>
      {plan.status.state === "stopped" && typeof plan.status.diagnosis === "string" && <p className="mt-1 mb-0">{plan.status.diagnosis}.</p>}
      {forReview.length > 0 && (
        <p className="mt-1 mb-0">
          Waiting only for your review: <Refs ids={forReview} records={records} />
        </p>
      )}
      {stopped && (
        <div className="mt-2 flex flex-wrap items-center gap-2">
          <Button disabled={!presence || resume.isPending} onClick={() => resume.mutate()} describedBy={presence ? undefined : whyId}><RotateCcw size={14} /> Resume the plan</Button>
          {!presence && <span id={whyId} className="text-xs text-subtext">{NEEDS_WINDOW}</span>}
        </div>
      )}
      <InlineError error={resume.error} className="mt-1" />
      <PlanWorkflow plan={plan} onSteps={(id) => showStep(firstStepAt(plan, id))} />
      <details ref={stepsBox} className="mt-2" data-plan-steps>
        <summary className="cursor-pointer text-xs text-subtext">Its steps ({plan.steps.length})</summary>
        <ol className="m-0 mt-1 ps-5 text-xs">
          {plan.steps.map((s) => (
            <li key={s.seq} data-step-seq={s.seq} data-step-stage={s.stage} data-marked={marked === s.seq || undefined} className={cx(marked === s.seq && "bg-highlight")}>
              {s.kind}: {stageName(s.stage)}{s.round > 1 ? `, round ${s.round}` : ""}
              {typeof s.detail.ticket === "string" && <span className="font-mono text-subtext"> · {s.detail.ticket.slice(0, 16)}</span>}
              <span className="font-mono text-subtext"> · {relativeTime(s.at)}</span>
            </li>
          ))}
        </ol>
      </details>
    </div>
  );
}

/**
 * U2.6 (docs/U2-6-RESEARCH-EXPERIMENTS-SETTINGS.md §2): the plan's workflow as a diagram. Its stages top to
 * bottom on one line, solid where the plan has been and dashed where it hasn't; each its mark and its state in
 * words (the current one in bold), who works it, the loop it decides, and its steps, a link to them. A
 * disclosure, open at first, its summary saying where the plan is.
 */
function PlanWorkflow({ plan, onSteps }: { plan: PlanView; onSteps: (stage: string) => void }) {
  const { stages, where } = workflowOf(plan);
  return (
    <details open className="mt-2" data-plan-workflow>
      <summary className="cursor-pointer text-xs text-subtext">Its workflow · {where}</summary>
      <ol aria-label="Its workflow" className="m-0 mt-1.5 list-none p-0">
        {stages.map((st, i) => (
          <li key={st.id} className="relative flex gap-2 pb-1.5 text-xs" data-workflow-stage={st.id} data-status={st.status} data-current={st.current || undefined}>
            {i < stages.length - 1 && <span aria-hidden="true" className={cx("absolute top-4 bottom-0 left-[5px] border-l", stages[i + 1].planned ? "border-dashed border-border" : "border-text")} />}
            <span className="relative z-10 mt-0.5 flex h-3 w-3 shrink-0 items-center justify-center bg-background">
              <StateChip status={st.status} label={st.statusLabel} withLabel={false} />
            </span>
            <span className="min-w-0">
              <span className={cx("text-text", st.current && "font-semibold")}>{st.label}</span>
              <span className="text-subtext"> · {st.statusLabel}</span>
              {st.who && <span className="text-subtext"> · {st.who}</span>}
              {st.steps > 0 && (
                <>
                  <span className="text-subtext"> · </span>
                  <button type="button" className="text-subtext underline hover:text-text" onClick={() => onSteps(st.id)} data-workflow-steps={st.id}>{st.steps} step{st.steps === 1 ? "" : "s"}</button>
                </>
              )}
              {st.loop && <span className="block text-subtext" data-workflow-loop={st.id}><span aria-hidden="true">↺ </span>{st.loop}</span>}
            </span>
          </li>
        ))}
      </ol>
    </details>
  );
}

/** R3's records of MROS's own: its pilot's figures, its registration, its results, and the
 *  obstacles and decisions on them. MROS vouches for their arithmetic and provenance, never that
 *  the code computed its metric correctly. */
function R3Section({ records }: { records: ResearchRecord[] }) {
  const mros = (kind: string) => records.filter((r) => r.kind === kind && r.author === "mros").sort((a, b) => a.createdAt - b.createdAt);
  const pilots = mros("pilot");
  const registrations = mros("registration");
  const results = mros("result");
  const obstacles = mros("obstacle");
  const decisions = newestOf(records, "decision");
  const n = pilots.length + registrations.length + results.length + obstacles.length + decisions.length;
  if (!n) return null;
  return (
    <Section title="R3: MROS's figures, results and decisions" count={n} open>
      {pilots.map((p) => (
        <div key={p.id}>
          <div className="font-medium">Pilot <Id id={p.id} />, exploratory: seeds <span className="font-mono">{String(p.body.seeds?.from)}</span> to <span className="font-mono">{String(p.body.seeds?.to)}</span></div>
          <ul className="m-0 ps-5 text-xs">{pilotLines(p.body).map((l) => <li key={l}>{l}</li>)}</ul>
        </div>
      ))}
      {registrations.map((r) => (
        <div key={r.id}>Registered, at your approval: the design <Id id={String(r.body.design ?? "")} />, so the hypotheses it tests read pre-registered.</div>
      ))}
      {results.map((r) => (
        <div key={r.id}>
          <div className="font-medium">MROS's result <Id id={r.id} />: its confirmatory run <Id id={String(r.body.run ?? "")} /></div>
          <ul className="m-0 ps-5 text-xs">{resultLines(r.body).map((l) => <li key={l}>{l}</li>)}</ul>
          <p className="m-0 text-xs text-subtext">MROS vouches for its arithmetic and its provenance, never that the code computed its metric correctly: that is the code review's.</p>
        </div>
      ))}
      {obstacles.map((o) => (
        <div key={o.id}>Obstacle <Id id={o.id} />: {obstacleLine(o.body)}</div>
      ))}
      {decisions.map((d) => (
        <div key={d.id}>Decision <Id id={d.id} /> on <Id id={String(d.body.target ?? "")} />: {decisionLine(d.body)}</div>
      ))}
    </Section>
  );
}

/** R3.9: the facts each of R3's statuses rests on, recorded beside its end. Never a verdict. */
function FactsSection({ plan }: { plan: PlanView | null }) {
  const end = [...(plan?.steps ?? [])].reverse().find((s) => s.kind === "ended" && s.detail?.facts);
  if (!end) return null;
  return (
    <Section title="R3's end: what each status rests on" open>
      <p className="m-0 text-xs text-subtext">MROS records these facts from its own records. Whether each status is met is your call: it never says.</p>
      {factsLines(end.detail.facts as Record<string, unknown>).map((g) => (
        <div key={g.status}>
          <div className="font-medium">{g.status}</div>
          <ul className="m-0 ps-5 text-xs">{g.lines.map((l) => <li key={l}>{l}</li>)}</ul>
        </div>
      ))}
    </Section>
  );
}

/** Your choice of question: one of its candidates, another round, or the plan's end. U1.4 (RP-58): on the
 *  shared approval card, with its title, detail, ceiling and expiry. It has no single Approve: each
 *  candidate's Choose and the round's controls stay in its body, gated as before, pointing to the pane's
 *  own words when you aren't at the window. */
function ChoiceCard({ root, plan, records }: { root: string; plan: PlanView; records: ResearchRecord[] }) {
  const client = useQueryClient();
  const whyId = useId();
  const card = plan.card!;
  const refresh = () => Promise.all([client.invalidateQueries({ queryKey: ["research", root] }), client.invalidateQueries({ queryKey: ["research-objectives"] })]);
  const choose = useMutation({ mutationFn: (question: string) => api.researchChoose(root, card.id, question), onSuccess: refresh });
  const decline = useMutation({ mutationFn: () => api.researchDecline(root, card.id), onSuccess: refresh });
  const end = useMutation({ mutationFn: () => api.deny(card.id), onSuccess: refresh });
  const candidates: Candidate[] = card.subject.candidates ?? [];
  const round = Number(card.subject.round ?? 1);
  const rounds = Number(plan.plan.rounds ?? 2);
  const error = choose.error ?? decline.error ?? end.error;
  const why = presence ? undefined : whyId;
  return (
    <ApprovalCard approval={card} presence={presence} declineNeedsPresence={false} whyId={whyId} error={error} data-choice-card={card.id}>
      <div className="mt-2 font-medium">Your choice of question (round <span className="font-mono">{round}</span> of <span className="font-mono">{rounds}</span>)</div>
      <p className="mt-1 mb-2 text-xs text-subtext">Each candidate with its novelty as MROS recorded it, MROS's own count of the searches behind it, and its claims as the judge found them. Nothing past this runs without your choice.</p>
      <ol className="m-0 flex list-none flex-col gap-2 p-0">
        {candidates.map((c) => (
          <li key={c.question} className="rounded-lg border border-border-variant px-2.5 py-2" data-candidate={c.question}>
            <div>{c.rank ? `${c.rank}. ` : ""}{c.text ?? c.question}</div>
            <div className="mt-0.5 text-xs" data-established={String(c.novelty.established)}>{c.novelty.established ? candidateNovelty(c) : <Marked tone="warn">{candidateNovelty(c)}</Marked>}</div>
            {c.novelty.coverage && <div className="text-xs text-subtext">{coverageLine(c.novelty.coverage)}</div>}
            {judgedLine(c.novelty.judged) && <div className="text-xs text-subtext">{judgedLine(c.novelty.judged)} <span className="italic">{JUDGE_LABEL}</span></div>}
            {c.quality && <div className="text-xs text-subtext">{qualityLine(c.quality)}</div>}
            {c.novelty.record && byId(records, c.novelty.record) && <div className="text-xs text-subtext">Its assessment: <span className="font-mono">{short(c.novelty.record)}</span>, version <span className="font-mono">{c.novelty.version}</span></div>}
            <Button className="mt-1.5" variant="primary" disabled={!presence || !c.novelty.established || choose.isPending} onClick={() => choose.mutate(c.question)} describedBy={why}><Check size={14} /> Choose this question</Button>
          </li>
        ))}
      </ol>
      <div className="mt-2 flex flex-wrap items-center gap-2">
        {round < rounds && <Button disabled={!presence || decline.isPending} onClick={() => decline.mutate()} describedBy={why}>Another round (it spends money)</Button>}
        <Button variant="ghost" disabled={end.isPending} onClick={() => end.mutate()}><Square size={13} /> End the plan</Button>
      </div>
      {!presence && <p id={whyId} className="mt-1 mb-0 text-xs text-subtext">{NEEDS_WINDOW}</p>}
    </ApprovalCard>
  );
}

/** R2.10: rule 9 over the chain, from the question you chose to the newest design, as MROS computes it. */
function ChainSection({ chain, records }: { chain: ChainView; records: ResearchRecord[] }) {
  const failing = chain.claims.filter((c) => !c.passes);
  return (
    <div className={cx("rounded-xl border px-3 py-2", chain.holds ? "border-green" : "border-border")}>
      <div className="font-medium" data-chain={chain.holds ? "holds" : "fails"}>{chain.holds ? <Marked tone="ok">{chainLine(chain)}</Marked> : chainLine(chain)}</div>
      {failing.length > 0 && (
        <ul className="m-0 mt-1 list-none p-0 text-xs">
          {failing.map((c) => <li key={c.claim}><Marked tone="warn"><ClaimRef id={c.claim} records={records} />{chainClaimLine(c)}</Marked></li>)}
        </ul>
      )}
      {chain.records.length > 0 && (
        <details className="mt-1 text-xs">
          <summary className="cursor-pointer text-subtext">The chain: {chain.records.length} records, {chain.claims.length} claims{chain.outside.length ? `; ${chain.outside.length} outside it` : ""}</summary>
          <ul className="m-0 mt-1 ps-5">
            {chain.records.map((r) => <li key={r.record}>{r.role}: {r.kind} <Id id={r.record} />, version <span className="font-mono">{r.version}</span></li>)}
          </ul>
          {chain.outside.length > 0 && <div className="mt-1 text-subtext">Outside the chain: {chain.outside.map((o) => `${o.kind} ${short(o.record)} (${o.why})`).join("; ")}</div>}
          <ul className="m-0 mt-1 list-none p-0">
            {chain.claims.filter((c) => c.passes).map((c) => <li key={c.claim}><ClaimRef id={c.claim} records={records} />{chainClaimLine(c)}</li>)}
          </ul>
        </details>
      )}
    </div>
  );
}

function SurveySection({ records }: { records: ResearchRecord[] }) {
  const survey = newestOf(records, "survey").at(-1);
  const questions = newestOf(records, "question").sort((a, b) => Number(a.body.rank ?? 99) - Number(b.body.rank ?? 99));
  const sources = records.filter((r) => r.kind === "source");
  const fields: { name: string; grounds: string[] }[] = Array.isArray(survey?.body.fields) ? survey!.body.fields : [];
  return (
    <Section title="Survey: fields, questions and sources" count={sources.length} open>
      <div>
        <div className="text-xs text-subtext">Fields it declared, each with its grounds</div>
        {fields.length ? fields.map((f) => <div key={f.name}>{f.name}: <Refs ids={f.grounds} records={records} /></div>) : <span className="text-subtext">No survey yet.</span>}
      </div>
      <div>
        <div className="text-xs text-subtext">Candidate questions, by rank</div>
        {questions.map((q) => <div key={q.id}>{q.body.rank}. {String(q.body.text)} <span className="text-xs text-subtext">motivated by</span> <Refs ids={q.body.motivation} records={records} /></div>)}
        {!questions.length && <span className="text-subtext">None yet.</span>}
      </div>
      <div>
        <div className="text-xs text-subtext">Sources MROS made from what this objective retrieved</div>
        <ul className="m-0 list-none p-0">
          {sources.map((s) => (
            <li key={s.id} className="py-0.5">
              {String(s.body.title || (Array.isArray(s.body.ids) && s.body.ids[0]) || s.id)}
              <span className="text-xs text-subtext"> · {(Array.isArray(s.body.ids) ? s.body.ids : []).join(", ")}{s.body.venue ? ` · ${s.body.venue}` : ""}{s.body.date ? ` · ${s.body.date}` : ""}</span>
              {s.body.abstractOnly ? <span className="text-xs"> · <Marked tone="warn">known only from its abstract</Marked></span> : <span className="text-xs text-subtext"> · read in full</span>}
            </li>
          ))}
        </ul>
        {!sources.length && <span className="text-subtext">None yet.</span>}
      </div>
    </Section>
  );
}

function NoveltySection({ records }: { records: ResearchRecord[] }) {
  const assessments = newestOf(records, "novelty");
  return (
    <Section title="Novelty" count={assessments.length}>
      {assessments.map((n) => (
        <div key={n.id} className="rounded-lg border border-border-variant px-2.5 py-2">
          <div className="text-xs text-subtext">Of: {String(byId(records, String(n.body.target))?.body.text ?? n.body.target)} · version {n.version}</div>
          <div className="font-medium">{noveltyLine(n.body.verdict, n.verification.downgraded)}</div>
          <div className="mt-1">Closest works:</div>
          <ul className="m-0 ps-5">
            {(Array.isArray(n.body.closestWorks) ? n.body.closestWorks : []).map((w: { source: string; overlap: string[] }) => <li key={w.source}>{w.source}: <Refs ids={w.overlap} records={records} /></li>)}
          </ul>
          <div>Its uncertainty: <Refs ids={n.body.uncertainty} records={records} /></div>
          {n.verification.coverage && <div className="text-xs text-subtext">MROS's count: {count(Number(n.verification.coverage.searches ?? 0), "search", "searches")}, {Array.isArray(n.verification.coverage.readInFull) ? n.verification.coverage.readInFull.length : 0} of its works read in full.</div>}
        </div>
      ))}
      {!assessments.length && <span className="text-subtext">None yet.</span>}
    </Section>
  );
}

function HypothesesSection({ records }: { records: ResearchRecord[] }) {
  const hypotheses = newestOf(records, "hypothesis");
  return (
    <Section title="Hypotheses and their ledger" count={hypotheses.length}>
      {hypotheses.map((h) => {
        const prediction = predictionLine(h.body.prediction);
        return (
          <div key={h.id} className="rounded-lg border border-border-variant px-2.5 py-2">
            <div className="font-medium">{String(h.body.statement)}</div>
            <div className="text-xs text-subtext">Its prediction: {prediction} · risk {String(h.body.risk ?? "?")} · {h.ledger ?? "proposed"}</div>
            <div>Alternatives: <Refs ids={h.body.alternatives} records={records} /></div>
            <div>Rationale: <Refs ids={h.body.rationale} records={records} /> Mechanism: <Refs ids={h.body.mechanism} records={records} /></div>
            {(Array.isArray(h.body.differsFrom) ? h.body.differsFrom : []).map((d: { source: string; how: string[] }) => <div key={d.source}>How it differs from {d.source}: <Refs ids={d.how} records={records} /></div>)}
            <ol className="m-0 mt-1 ps-5 text-xs text-subtext">{(h.ledgerHistory ?? []).map((v) => <li key={v.id}>{ledgerLine(v)}</li>)}</ol>
          </div>
        );
      })}
      {!hypotheses.length && <span className="text-subtext">None yet.</span>}
    </Section>
  );
}

function CritiqueSection({ records }: { records: ResearchRecord[] }) {
  const critiques = newestOf(records, "critique");
  const reviews = newestOf(records, "review");
  const disagreements = records.flatMap((r) => (r.disagreements ?? []).map((d) => ({ claim: r.id, d })));
  return (
    <Section title="Critiques, contradictions and reviews" count={critiques.length + reviews.length}>
      {critiques.map((c) => (
        <div key={c.id} className="rounded-lg border border-border-variant px-2.5 py-2">
          <div className="text-xs text-subtext">The Research Critic's critique of {String(byId(records, String(c.body.target))?.body.statement ?? c.body.target)}</div>
          <div>Plausibility, as the Critic rates it: {String(c.body.rating ?? "?")}; its uncertainty: <Refs ids={c.body.uncertainty} records={records} /></div>
          <div>Evidence against (contradicting): <Refs ids={c.body.evidenceAgainst} records={records} /></div>
          <div>Evidence for: <Refs ids={c.body.evidenceFor} records={records} /></div>
          <div>Confounders: <Refs ids={c.body.confounders} records={records} /></div>
          <div>It recommends: {String(c.body.recommends ?? "?")}</div>
        </div>
      ))}
      {reviews.map((r) => (
        <div key={r.id} className="rounded-lg border border-border-variant px-2.5 py-2">
          <div className="text-xs text-subtext">A review of {String(byId(records, String(r.body.target))?.kind ?? "a record")} <Id id={String(r.body.target)} /></div>
          <div>Its verdict: {String(r.body.verdict ?? "?")}</div>
          {Array.isArray(r.body.closerWorks) && r.body.closerWorks.length > 0 && <div>Closer prior work found: {r.body.closerWorks.map((w: { source: string }) => w.source).join(", ")}</div>}
          {Array.isArray(r.body.issues) && <div>Issues: <Refs ids={r.body.issues} records={records} /></div>}
        </div>
      ))}
      {disagreements.length > 0 && (
        <div>
          <div className="text-xs text-subtext">Where the Critic and the judge disagree</div>
          {disagreements.map(({ claim, d }) => <div key={`${claim}-${d.at}`} className={d.resolved ? "text-subtext" : undefined}>{d.resolved ? <><ClaimRef id={claim} records={records} />{disagreementLine(d)}</> : <Marked tone="warn"><ClaimRef id={claim} records={records} />{disagreementLine(d)}</Marked>}</div>)}
        </div>
      )}
      {!critiques.length && !reviews.length && <span className="text-subtext">None yet.</span>}
    </Section>
  );
}

function DesignSection({ records }: { records: ResearchRecord[] }) {
  const design = newestOf(records, "design").at(-1);
  if (!design) return <Section title="Design"><span className="text-subtext">None yet.</span></Section>;
  const b = design.body;
  const f: DesignFigures | undefined = design.verification.figures;
  const label = f?.label ?? "exploratory";
  return (
    <Section title={`Design, version ${design.version}`} open>
      <div className="rounded-lg bg-surface px-2.5 py-1.5" data-design-label={label}>{label === "confirmatory" ? powerLine(f) : <Marked tone="warn">{powerLine(f)}</Marked>}</div>
      <div className="text-xs text-subtext">{computeLine(f)}</div>
      <div>Arms: {(Array.isArray(b.arms) ? b.arms : []).map((a: { name: string; role: string; change?: string }) => `${a.name} (${a.role}${a.change ? `: ${a.change}` : ""})`).join("; ")}</div>
      <div>Seeds: {String(b.seeds)}; uncertainty: {String(b.uncertainty ?? "?")}</div>
      <div>Its analysis: {String(b.analysis?.test)} at α {String(b.analysis?.alpha)}; effect size {String(b.analysis?.effectSize?.value)} <Refs ids={b.analysis?.effectSize?.grounds} records={records} />; variance {String(b.analysis?.variance?.value)} <Refs ids={b.analysis?.variance?.grounds} records={records} /></div>
      {Array.isArray(b.alternatives) && (
        <div>
          Alternatives and confounders, each told apart:
          {b.alternatives.map((a: { claim: string; distinguishedBy: string }, i: number) => <div key={i} className="ps-3"><ClaimRef id={a.claim} records={records} /> by {a.distinguishedBy}</div>)}
        </div>
      )}
      {b.criteria && (
        <div>
          Pre-registered:
          <div className="ps-3">success: {predictionLine(b.criteria.success)}</div>
          <div className="ps-3">failure: {predictionLine(b.criteria.failure)}</div>
          <div className="ps-3">inconclusive: {predictionLine(b.criteria.inconclusive)}</div>
        </div>
      )}
      {b.stopRule && <div>Its stop rule: {String(b.stopRule)}</div>}
      {b.procedure && <details><summary className="cursor-pointer text-xs text-subtext">Its procedure, in its words</summary><p className="m-0 mt-1 whitespace-pre-wrap">{String(b.procedure)}</p></details>}
    </Section>
  );
}

function ClaimsSection({ root, records }: { root: string; records: ResearchRecord[] }) {
  const claims = records.filter((r) => r.kind === "claim").sort((a, b) => a.createdAt - b.createdAt);
  return (
    <Section title="Claims, each at its three levels" count={claims.length}>
      <p className="m-0 text-xs text-subtext">1: MROS's own check, what MROS vouches for. 2: {JUDGE_LABEL}. 3: the Research Critic, an agent. What counts is each claim's standing, which says why.</p>
      {claims.map((c) => <ClaimCard key={c.id} root={root} claim={c} records={records} />)}
      {!claims.length && <span className="text-subtext">None yet.</span>}
    </Section>
  );
}

function ClaimCard({ root, claim: c, records }: { root: string; claim: ResearchRecord; records: ResearchRecord[] }) {
  const client = useQueryClient();
  const [verdict, setVerdict] = useState<string>("");
  const [note, setNote] = useState("");
  const review = useMutation({ mutationFn: () => api.researchReview(root, c.id, verdict, note), onSuccess: () => { setVerdict(""); setNote(""); void client.invalidateQueries({ queryKey: ["research", root] }); } });
  const tone = standingTone(c.standing?.standing);
  const whyId = useId();
  const why = presence ? undefined : whyId;
  const links: LinkCheck[] = Array.isArray(c.verification.links) ? c.verification.links : [];
  const support = c.judgments.filter((j) => j.aspect === "support");
  return (
    <div id={`claim-${c.id}`} className={cx("rounded-lg border px-2.5 py-2", c.newest ? "border-border-variant" : "border-dashed border-border-variant text-subtext")}>
      <div className="flex flex-wrap items-baseline gap-1.5">
        <span className="font-mono text-xs text-subtext">{short(c.id)} · v{c.version}{c.newest ? "" : " (revised since)"}</span>
        <span className="text-xs text-subtext">{String(c.body.kind)}</span>
      </div>
      <div>{String(c.body.text)}</div>
      <div className="mt-1.5 grid gap-1 text-xs">
        <div><span className="text-subtext">1 · MROS's own check: </span>{levelOne(c)}{links.map((l) => <div key={l.link} className="ps-3">{linkLine(l)}</div>)}</div>
        {c.body.kind === "inference" ? (
          <div><span className="text-subtext">2 · An inference, judged by its premises: </span><Refs ids={c.body.premises} records={records} /></div>
        ) : (
          <div><span className="text-subtext">2 · {JUDGE_LABEL}: </span>{support.length ? support.map((j) => <div key={j.item} className="ps-3">{judgmentLine(j)}{j.verdict?.reason && <details className="ps-2"><summary className="cursor-pointer text-subtext">The judge's reason, in its words</summary>{j.verdict.reason}</details>}</div>) : "no verdict yet."}</div>
        )}
        <div><span className="text-subtext">3 · </span>{criticLine(c.critic)}</div>
        <div className="font-medium" data-standing={tone}>{tone === "muted" ? <>What counts: {standingLine(c.standing)}</> : <Marked tone={TONE[tone]}>What counts: {standingLine(c.standing)}</Marked>}</div>
        {(c.restsOnRevised ?? []).length > 0 && <div><Marked tone="warn">It cites a claim since revised: <Refs ids={c.restsOnRevised} records={records} /></Marked></div>}
        {(c.disagreements ?? []).map((d) => <div key={d.at} className={d.resolved ? "text-subtext" : undefined}>{d.resolved ? disagreementLine(d) : <Marked tone="warn">{disagreementLine(d)}</Marked>}</div>)}
        {(c.reviews ?? []).map((r) => <div key={r.at}>{reviewLine(r)}</div>)}
      </div>
      {c.newest && (
        <div className="mt-1.5 flex flex-wrap items-center gap-1.5 text-xs">
          <select aria-label="Your review of this claim" aria-describedby={why} value={verdict} onChange={(e) => setVerdict(e.target.value)} disabled={!presence} className="rounded-md border border-border bg-transparent px-1.5 py-1">
            <option value="">Review it…</option>
            {REVIEW_VERDICTS.map((v) => <option key={v} value={v}>{v}</option>)}
          </select>
          {verdict && <input aria-label="Your note" value={note} onChange={(e) => setNote(e.target.value)} placeholder="Why (optional)" className="min-w-0 flex-1 rounded-md border border-border bg-transparent px-1.5 py-1" />}
          {verdict && <Button disabled={!presence || review.isPending} onClick={() => review.mutate()} describedBy={why}>Record your review</Button>}
          {!presence && <span id={whyId} className="text-subtext">Your review needs the MROS window.</span>}
        </div>
      )}
      <InlineError small error={review.error} className="mt-1" />
    </div>
  );
}

/** MROS's claim judge: its model and prompt, whether a calibration holds (only then do its verdicts count), and a calibration run under its own card.
 *  U1.6: also Settings › Research's, exported from here so its words stay in the file their rows cite. */
export function JudgeCard() {
  const client = useQueryClient();
  const judge = useQuery({ queryKey: ["judge"], queryFn: api.judge, refetchInterval: (q) => (q.state.data?.runs.some((r) => r.state === "running") ? 5000 : 30_000) });
  const approvals = useQuery({ queryKey: ["approvals"], queryFn: api.approvals });
  const refresh = () => Promise.all([client.invalidateQueries({ queryKey: ["judge"] }), client.invalidateQueries({ queryKey: ["approvals"] })]);
  const ask = useMutation({ mutationFn: () => api.requestApproval({ kind: "judge-calibration" }), onSuccess: refresh });
  const approve = useMutation({ mutationFn: (id: string) => api.approve(id), onSuccess: refresh });
  const start = useMutation({ mutationFn: (id: string) => api.calibrateJudge(id), onSuccess: refresh });
  const choose = useMutation({ mutationFn: (model: string) => api.setJudge({ provider: String(judge.data?.judge.provider ?? "meta"), model, reasoningEffort: String(judge.data?.judge.reasoningEffort ?? "medium") }), onSuccess: () => { ask.reset(); void refresh(); } });
  // RP-14, RP-16 (U1.4): without you at the window, AC-45's words once in this card, and each control
  // that needs you points to them.
  const why = usePresenceWhy();
  const j = judge.data;
  if (judge.error) return <InlineError error={judge.error} />;
  if (!j) return null;
  const cards = (approvals.data ?? []).filter((a: Approval) => a.kind === "judge-calibration");
  const pending = cards.find((a) => a.status === "pending");
  const ready = cards.find((a) => a.status === "approved");
  const running = j.runs.find((r) => r.state === "running");
  const error = ask.error ?? approve.error ?? start.error ?? choose.error;
  const others = (j.models ?? []).filter((m) => m.id !== j.judge.model);
  const choosing = others.length > 0 && !running;
  return (
    <div className="rounded-xl border border-border px-3 py-2" data-judge>
      <div className="font-medium">MROS's claim judge</div>
      <div className="text-xs text-subtext">{String(j.judge.model ?? "?")}, {String(j.judge.reasoningEffort ?? "")} reasoning · prompt <span className="font-mono">{j.promptVersion}</span> · a model's judgment, never MROS's verification</div>
      <div className="mt-1" data-vouching={j.vouching ? "holds" : "none"}>
        {j.vouching ? (
          <Marked tone="ok">Calibration <span className="font-mono">{j.vouching.slice(0, 14)}</span> holds: its verdicts count.</Marked>
        ) : (
          <Marked tone="warn">No calibration holds for it as configured: its verdicts don't count, and every claim it judges requires review.</Marked>
        )}
      </div>
      {j.calibrations.length > 0 && (
        <ul className="m-0 mt-1 list-none p-0 text-xs">
          {j.calibrations.map((c) => (
            <li key={c.id}>
              <Marked tone={c.passed ? "ok" : "bad"}>{c.passed ? "Passed" : "Not passed"} · <span className="font-mono">{relativeTime(c.at)}</span> · <span className="font-mono">{usd(c.spentUsd)}</span></Marked>
              {!c.verified && <> · <Marked tone="warn">changed outside MROS</Marked></>}
            </li>
          ))}
        </ul>
      )}
      {running && <div className="mt-1 text-xs">Calibrating: <span className="font-mono">{running.answered}</span> of <span className="font-mono">{running.cases}</span> cases answered.</div>}
      {choosing && (
        <div className="mt-2 flex flex-wrap items-center gap-2 text-xs">
          {others.map((m) => <Button key={m.id} wrap disabled={!presence || choose.isPending} onClick={() => choose.mutate(m.id)} describedBy={why.describedBy}>Judge with {m.name}</Button>)}
          <span className="text-subtext">Later mandates take it; each keeps the judge it was approved with. A calibration runs once per judge on its sealed set.</span>
        </div>
      )}
      {/* RP-16 (U1.4): its card on the shared approval card, its detail shown on it; no Decline, as before. */}
      {pending && (
        <div className="mt-2">
          <ApprovalCard approval={pending} presence={presence} approveLabel={<><Check size={14} /> Approve its calibration ({usd(pending.maxUsd)})</>} onApprove={() => approve.mutate(pending.id)} declineNeedsPresence={false} approving={approve.isPending} whyId={why.describedBy} stacked data-judge-card={pending.id} />
        </div>
      )}
      {ready && !running && (
        <div className="mt-2">
          <ApprovalCard approval={ready} presence={presence} declineNeedsPresence={false} stacked actions={<Button variant="primary" disabled={start.isPending} onClick={() => start.mutate(ready.id)}><Play size={14} /> Start the calibration</Button>} data-judge-card={ready.id} />
        </div>
      )}
      {!pending && !ready && !running && (
        <div className="mt-2">
          <Button disabled={ask.isPending} onClick={() => ask.mutate()}>Ask to approve a calibration</Button>
        </div>
      )}
      {(choosing || pending) && why.note}
      <InlineError error={error} className="mt-1" />
    </div>
  );
}

import { Monogram } from "../components/Identity";
import { checksFrom, NO_CHECKS, resultLine, resultTone, rubricItems, type CheckFields } from "../checks";
import { diagnosisTone, recordLines, signalLine, tellApartLines, type AssignmentDiagnosis } from "../diagnosis";
import { canImprove, draftable, draftCounts, evidenceLine, openProposals, ruleLabel, targetLine, type Draft } from "../stagnation";
import { statusLabel } from "../improvements";
import { amendmentLine, canMove, harnessLine, inTimeOrder, versionName } from "../amendments";
import { hasMemory, memoryHeadline, provenanceLine, versionLine } from "../memory";
import { modeName } from "../taskbench";
import { Fragment, useEffect, useRef, useState } from "react";
import { useMutation, useQueries, useQuery, useQueryClient } from "@tanstack/react-query";
import { api, presence, relativeTime, usd, type Approval, type EngineRuntime, type ObjectiveRequest, type ProfileDetail, type TicketDetail } from "../api";
import { adoptableLabel, equipLabel, splitSkills } from "../profiles";
import { chatPath, navigate } from "../router";
import { controls, limitsSummary, ticketStatusLabel, treeSummary, untilTime, waitingFor } from "../tickets";
import { Button, cx, Empty, PageHeader, StatusDot } from "../ui";
import { Mark, Marked } from "../components/Mark";
import { InlineError } from "../components/InlineError";
import { StateChip } from "../components/StateChip";
import { ResearchView } from "../panel/ResearchPane";
import { ApprovalCard, expiryWords } from "../components/ApprovalCard";
import { usePresenceWhy } from "../components/PresenceWhy";
import { EmptyState, LoadingState } from "../components/States";
import { useUrlParams } from "../shell/openParam";
import { activityLine, activitySummary, extensionLine } from "../literature";
import { agentCounts, agentStatus, orderAgents } from "../views/overview";
import { controlStateLine, endedSummary, objectiveGroups } from "../views/agents";
import { DETAIL_CAP } from "../views/tasks";
import { Explained } from "../components/Explained";
import { StateLine } from "../components/StateLine";

export function AgentsPage() {
  const harnesses = useQuery({ queryKey: ["harnesses"], queryFn: api.harnesses });
  const compute = useQuery({ queryKey: ["compute"], queryFn: api.compute, refetchInterval: 5000 });
  return (
    <>
      <PageHeader title="Agent Control Center" subtitle="Harnesses that can execute work, the research agent profiles, and what is running now." />
      {/* U2.5 (docs/U2-5-CONTROL-CENTER-AND-ACTIVITY.md §2): the line of state; the profiles, each with its status;
          the tasks; the active runs; then the set-up, moved to the end. */}
      <ControlStateLine />
      {/* U2.1: "At a glance" moved to the Overview, whole (docs/U2-1-OVERVIEW.md §3). */}
      <p className="mt-0 mb-8 text-sm text-subtext" data-moved-to="overview">
        What needs you, spending, the engine, your decisions and the profiles' status are on the{" "}
        <button type="button" onClick={() => navigate("/overview")} className="text-text underline">Overview</button>.
      </p>
      <ProfilesSection />
      <TasksSection />
      <h2 className="mt-0 mb-3 text-xl font-semibold">Active runs</h2>
      {compute.data?.active.length ? (
        <ul className="m-0 list-none rounded-xl border border-border-variant p-0">
          {compute.data.active.map((r) => (
            <li key={r.id} className="flex items-center gap-4 border-b border-border-variant px-4 py-2 last:border-b-0">
              {/* The shared state chip with the app's status labels (StatusDot). */}
              <StatusDot status={r.status} className="w-20 shrink-0 text-sm" />
              <span className="min-w-0 truncate font-mono text-xs">{r.command}</span>
              <span className="flex-1" />
              <span className="font-mono text-xs text-subtext tabular-nums">{relativeTime(r.startedAt)}</span>
            </li>
          ))}
        </ul>
      ) : (
        <Empty>No experiment runs are active.</Empty>
      )}
      {/* U2.5: the set-up, moved to the end: the runtimes, the sign-ins, the skill catalog. */}
      <div className="mb-10" />
      <h2 className="mt-0 mb-3 text-xl font-semibold">Execution runtimes</h2>
      {/* An index table (Design A): hairline rows, a 13 px header; availability is a mark before its word. */}
      <div className="mb-10 overflow-hidden rounded-xl border border-border-variant">
        <table className="w-full border-collapse text-sm" data-runtimes>
          <thead>
            <tr className="h-8 border-b border-border-variant text-dense text-subtext">
              <th className="px-4 text-start font-normal">Harness</th>
              <th className="px-4 text-start font-normal">Status</th>
              <th className="px-4 text-start font-normal">Version</th>
            </tr>
          </thead>
          <tbody>
            {harnesses.data?.map((h) => (
              <tr key={h.id} className="border-b border-border-variant last:border-b-0">
                <td className="px-4 py-2">{h.name}</td>
                <td className="px-4 py-2">{h.installed ? <Marked tone="ok">Available</Marked> : <span className="text-subtext">Not installed</span>}</td>
                <td className="px-4 py-2 font-mono text-xs text-subtext">{h.version ?? "—"}</td>
              </tr>
            ))}
            <tr>
              <td className="px-4 py-2">DeepSeek Superagent</td>
              <td className="px-4 py-2 text-subtext">Not a runtime here</td>
              <td className="px-4 py-2 text-subtext">MROS's own engine (Tasks, above) is built from its mechanisms: <span className="font-mono text-xs">docs/integrations/deepseek-superagent.md</span></td>
            </tr>
          </tbody>
        </table>
      </div>
      <h2 className="mt-0 mb-3 text-xl font-semibold">Sign-ins and the skill catalog</h2>
      <ClaudeSignIn />
      <SkillCatalogCard />
    </>
  );
}

/** U2.5: the tickets naming each profile, by status, as the Overview reads them (the same queries, so one read). */
function useAgentTickets() {
  const byStatus = useQueries({
    queries: (["running", "queued", "blocked"] as const).map((status) => ({ queryKey: ["tickets", "overview", status], queryFn: () => api.ticketsAll({ status, limit: "500" }) })),
  });
  const ids = (i: number) => (byStatus[i]?.data?.tickets ?? []).map((t) => t.ticket.profileId);
  return { running: ids(0), queued: ids(1), blocked: ids(2) };
}

/** U2.5: the page's line of state: its agents, its objectives open and ended, the engine's slots. */
function ControlStateLine() {
  const profiles = useQuery({ queryKey: ["profiles"], queryFn: api.profiles });
  const objectives = useQuery({ queryKey: ["tickets"], queryFn: api.tickets });
  const engine = useQuery({ queryKey: ["engine"], queryFn: api.engine, refetchInterval: 5000 });
  const tickets = useAgentTickets();
  if (!profiles.data || !objectives.data) return null;
  const g = objectiveGroups(objectives.data);
  const e = engine.data;
  return (
    <StateLine className="mt-0 mb-2">
      {controlStateLine({
        agents: profiles.data.filter((p) => p.setUp).map((p) => agentStatus(p.id, tickets).state),
        open: g.open.map((o) => o.status),
        ended: g.ended.length,
        engine: e ? { active: e.active.length, maxWorkers: e.maxWorkers, queued: e.queued } : null,
      })}
    </StateLine>
  );
}

/** The research profiles: each one's harness, and adoption and rollback under your approval. */
function ProfilesSection() {
  const profiles = useQuery({ queryKey: ["profiles"], queryFn: api.profiles });
  const tickets = useAgentTickets();
  const setUp = (profiles.data ?? []).filter((p) => p.setUp);
  const agents = orderAgents(setUp.map((p) => { const a = agentStatus(p.id, tickets); return { p, a, state: a.state }; }));
  const [open, setOpen] = useState<string | null>(null);
  // U1.4: ?profile=<id> opens that profile's panel and brings it into view (At a glance's links).
  const [jump, setJump] = useState(0);
  useUrlParams({ profile: (id) => { setOpen(id); setJump((n) => n + 1); } });
  return (
    <>
      <h2 className="mt-0 mb-1 text-xl font-semibold">Research agent profiles</h2>
      <Explained about="agent profiles" text="A profile's chats run its harness version on OpenCode in a sealed session: the version's instructions, skills and subagents, and nothing from your own OpenCode setup or the project's. A profile's harness changes only by adoption or rollback, each approved by you, and chats already started keep theirs." />
      <InlineError error={profiles.error} className="mb-3" />
      {/* U2.5: the summary of their statuses, as the Overview's: each one at work, blocked or waiting on a line of its
          own, with its mark, its word and its tickets; the idle ones named together under their word. At your volume
          the cards put the last ones' status below the first screen (docs/U2-5-CONTROL-CENTER-AND-ACTIVITY.md §5). */}
      {setUp.length > 0 && (
        <div className="mb-3 text-sm" data-profile-summary>
          {agents.active.length > 0 && (
            <ul className="m-0 mb-1 flex list-none flex-col gap-1 p-0">
              {agents.active.map(({ p, a }) => (
                <li key={p.id} className="flex min-w-0 flex-wrap items-baseline gap-x-1.5" data-agent={p.id} data-agent-state={a.state}>
                  <StateChip status={a.status} label={a.state} withLabel={false} />
                  <span className="font-medium">{p.name}</span>
                  <span className="text-xs text-text" data-agent-word>{a.state}</span>
                  <span className="text-xs text-subtext">{agentCounts(a)}</span>
                </li>
              ))}
            </ul>
          )}
          {agents.idle.length > 0 && (
            <p className="m-0" data-agent-group="idle">
              <span className="text-xs text-subtext" data-agent-group-word>Idle:</span>{" "}
              {agents.idle.map(({ p }, k) => <Fragment key={p.id}>{k > 0 && ", "}<span data-agent={p.id} data-agent-state="idle">{p.name}</span></Fragment>)}
            </p>
          )}
        </div>
      )}
      <div className="mb-4 grid grid-cols-[repeat(auto-fill,minmax(250px,1fr))] gap-3">
        {profiles.data?.map((p) => (
          // U2.5: its content from the top, so the cards in a row line up.
          <button key={p.id} type="button" aria-pressed={open === p.id} onClick={() => setOpen(open === p.id ? null : p.id)} className={cx("flex flex-col justify-start rounded-xl border px-4 py-3 text-start", open === p.id ? "border-text bg-highlight" : "border-border-variant hover:bg-surface")}>
            <div className="flex items-baseline gap-2">
              <Monogram name={p.name} />
              <span className="text-base font-semibold">{p.name}</span>
              {p.testOnly && <span className="text-xs text-subtext">· for checks</span>}
            </div>
            {/* U2.5: its status, in the Overview's words, from the tickets naming it: a mark, a word, its tickets. */}
            {p.setUp && (() => {
              const a = agentStatus(p.id, tickets);
              return (
                <p className="mt-1 mb-0 flex items-baseline gap-1.5 text-xs" data-profile-status={a.state}>
                  <StateChip status={a.status} label={a.state} withLabel={false} />
                  <span className="text-text" data-agent-word>{a.state}</span>
                  {agentCounts(a) && <span className="text-subtext">{" "}· {agentCounts(a)}</span>}
                </p>
              );
            })()}
            <p className="mt-2 mb-0 text-sm leading-relaxed text-subtext">{p.purpose}</p>
            <p className="mt-2 mb-0 text-xs">
              {!p.setUp ? <span className="text-subtext">No harness yet</span> : p.verified === false ? <Marked tone="bad">Changed outside MROS</Marked> : (
                <>Harness: {p.active?.version.name ?? "none"}{p.changes > 0 && <span className="text-subtext"> · {p.changes} change(s)</span>}</>
              )}
            </p>
          </button>
        ))}
      </div>
      {open && <ProfilePanel key={open} id={open} jump={jump} />}
      <div className="mb-10" />
    </>
  );
}

function ProfilePanel({ id, jump }: { id: string; jump?: number }) {
  const client = useQueryClient();
  const detail = useQuery({ queryKey: ["profile", id], queryFn: () => api.profile(id) });
  const projects = useQuery({ queryKey: ["projects"], queryFn: api.projects });
  const approvals = useQuery({ queryKey: ["approvals"], queryFn: api.approvals });
  const [choice, setChoice] = useState("");
  const [project, setProject] = useState("");
  const [pending, setPending] = useState<Approval | null>(null);
  const why = usePresenceWhy();
  const box = useRef<HTMLDivElement>(null);
  useEffect(() => { if (jump) box.current?.scrollIntoView({ block: "start" }); }, [jump, !!detail.data]);
  const refresh = () => Promise.all([client.invalidateQueries({ queryKey: ["profile", id] }), client.invalidateQueries({ queryKey: ["profiles"] }), client.invalidateQueries({ queryKey: ["approvals"] })]);
  const setup = useMutation({ mutationFn: () => api.setupProfile(id), onSuccess: refresh });
  const ask = useMutation({
    mutationFn: ({ kind, versionId }: { kind: "harness-adoption" | "harness-rollback"; versionId?: string }) => api.requestApproval({ kind, profileId: id, versionId }),
    onSuccess: (a) => { setPending(a); void client.invalidateQueries({ queryKey: ["approvals"] }); },
  });
  // Your yes, then the change it covers: one click, after you have read what it does.
  const apply = useMutation({
    mutationFn: async (a: Approval) => {
      await api.approve(a.id);
      return a.kind === "harness-adoption" ? api.adoptHarness(id, a.id) : api.rollbackHarness(id, a.id);
    },
    onSuccess: () => {
      setPending(null);
      setChoice("");
      return refresh();
    },
  });
  const decline = useMutation({ mutationFn: (a: Approval) => api.deny(a.id), onSuccess: () => { setPending(null); void client.invalidateQueries({ queryKey: ["approvals"] }); } });
  const chat = useMutation({ mutationFn: (projectId: string) => api.createChat(projectId, "opencode", id), onSuccess: (c) => navigate(chatPath(c.projectId, c.id)) });
  // U1.4 (§4's addendum): its pending adoption or rollback card from MROS's list, whichever page asked
  // for it, so it survives a reload; else the one just asked for here, unless it was decided elsewhere.
  const listed = (approvals.data ?? []).find((a) => a.status === "pending" && (a.kind === "harness-adoption" || a.kind === "harness-rollback") && (a.subject as { profile?: unknown } | null)?.profile === id);
  const decidedElsewhere = !!pending && (approvals.data ?? []).some((a) => a.id === pending.id && a.status !== "pending");
  const card = listed ?? (decidedElsewhere ? null : pending);
  const d = detail.data;
  if (detail.error) return <InlineError error={detail.error} />;
  if (!d) return null;
  const p = d.profile;
  const error = setup.error ?? ask.error ?? apply.error ?? decline.error ?? chat.error;
  const skills = d.skills;
  const field = FIELD_BOX;
  return (
    <div ref={box} className="rounded-xl border border-border-variant px-5 py-4 text-sm" data-profile-panel={id}>
      <div className="flex items-center gap-2 text-base font-semibold"><Monogram name={p.name} />{p.name}</div>
      {why.note}
      {!p.setUp ? (
        <div className="mt-2 flex flex-wrap items-center gap-2">
          <span className="text-subtext">
            Setting it up gives it a baseline harness: Harness²'s base harness with this profile's purpose as its system prompt
            {skills.catalog ? <>, and its role's ORX skills from the skill catalog (<span className="font-mono">{skills.missing.join(", ") || "none of them is in the catalog"}</span>).</> : ". Import the skill catalog first (the Skill catalog card on this page) and it starts with its role's ORX skills too; otherwise you can equip it later."}
          </span>
          <Button variant="primary" disabled={!presence || setup.isPending} onClick={() => setup.mutate()} describedBy={why.describedBy}>Set up its harness</Button>
        </div>
      ) : (
        <>
          <div className="mt-1">
            Harness: <span className="font-medium">{p.active?.version.name ?? "none"}</span>
            {p.active?.version.digest && <span className="font-mono text-xs text-subtext"> {p.active.version.digest.slice(0, 12)}</span>}
          </div>
          <NeedsAttention profileId={id} whyId={why.describedBy} />
          <ImprovementMemory profileId={id} />
          <div className="mt-3 mb-1 font-medium">History</div>
          {d.history.map(({ adoption: a, verified, version }) => (
            <div key={a.id} className="flex items-start gap-1 text-xs" data-verified={verified ? "yes" : "no"}>
              {!verified && <Mark tone="bad" />}
              <span>
                <span className="font-medium">{a.kind === "baseline" ? "Baseline" : a.kind === "adopt" ? "Adopted" : "Rolled back to"}</span> {version.name} <span className="font-mono text-subtext">{version.digest?.slice(0, 12)}</span> · <span className="font-mono tabular-nums">{relativeTime(a.at)}</span>
                {a.approvalId && <span className="text-subtext"> · approval <span className="font-mono">{a.approvalId.slice(0, 13)}</span></span>}
                {!verified && " · changed outside MROS, so it does not count"}
              </span>
            </div>
          ))}
          <ProfileSkills d={d} busy={ask.isPending || !!card} whyId={why.describedBy} onEquipped={(versionId) => { void refresh(); ask.mutate({ kind: "harness-adoption", versionId }); }} />
          <div className="mt-3 flex flex-wrap items-center gap-2">
            <select aria-label="Version to adopt" value={choice} onChange={(e) => setChoice(e.target.value)} className={field}>
              <option value="">{d.adoptable.length ? "Choose a version to adopt…" : "No version to adopt"}</option>
              {d.adoptable.map((v) => <option key={v.id} value={v.id}>{adoptableLabel(v)}</option>)}
            </select>
            <Button disabled={!choice || ask.isPending || !!card} onClick={() => ask.mutate({ kind: "harness-adoption", versionId: choice })}>Ask to adopt it</Button>
            {d.rollbackTo && <Button disabled={ask.isPending || !!card} onClick={() => ask.mutate({ kind: "harness-rollback" })}>Ask to roll back to {d.rollbackTo.name} · {d.rollbackTo.digest?.slice(0, 12)}</Button>}
          </div>
          <p className="mt-1 mb-0 text-xs text-subtext">A version adopts with held-out scores (evaluated), or, when its only change from the current harness is adding ORX skills checked against the catalog, as not evaluated.</p>
          {card && (
            <div className="mt-3">
              {/* The shared approval card (U1.4, §4): Approve applies the adoption or rollback under it, as
                  before; Decline doesn't need you at the window, as before. */}
              <ApprovalCard
                approval={card} presence={presence} whyId={why.describedBy}
                approveLabel={<>Approve and {card.kind === "harness-adoption" ? "adopt" : "roll back"}</>}
                onApprove={() => apply.mutate(card)} onDecline={() => decline.mutate(card)}
                declineNeedsPresence={false} approving={apply.isPending} declining={decline.isPending}
                data-profile-card={card.id}
              />
            </div>
          )}
          <div className="mt-3 flex flex-wrap items-center gap-2">
            <select aria-label="Project for the new chat" value={project} onChange={(e) => setProject(e.target.value)} className={field}>
              <option value="">Choose a project…</option>
              {projects.data?.map((pr) => <option key={pr.id} value={pr.id}>{pr.name}</option>)}
            </select>
            <Button disabled={!project || chat.isPending} onClick={() => chat.mutate(project)}>New chat with {p.name}</Button>
          </div>
        </>
      )}
      <InlineError error={error} className="mt-2" />
    </div>
  );
}


/**
 * A profile's ORX skills (S3.7): what its role selects and its harness pins, and equipping it:
 * a new version, the current one plus the skills you tick, which you then adopt under an
 * approval of its own.
 */
function ProfileSkills({ d, busy, onEquipped, whyId }: { d: ProfileDetail; busy: boolean; onEquipped: (versionId: string) => void; whyId?: string }) {
  const s = d.skills;
  const [picked, setPicked] = useState<string[] | null>(null);
  const chosen = picked ?? s.missing;
  const equip = useMutation({
    mutationFn: () => api.equipProfile(d.profile.id, chosen),
    onSuccess: (r) => {
      setPicked(null);
      onEquipped(r.version);
    },
  });
  const { roles, others } = splitSkills(s.role, s.available);
  const toggle = (n: string) => setPicked(chosen.includes(n) ? chosen.filter((x) => x !== n) : [...chosen, n]);
  const box = (n: string) => (
    <label key={n} className="flex items-center gap-1 text-xs">
      <input type="checkbox" checked={chosen.includes(n)} onChange={() => toggle(n)} />
      <span className="font-mono">{n}</span>
    </label>
  );
  return (
    <div className="mt-3">
      <div className="mb-1 font-medium">ORX skills</div>
      <div className="text-xs">
        {s.pinned.length ? (
          <>Its harness pins <span className="font-mono">{s.pinned.join(", ")}</span>; the rest of its catalog it loads only when it asks (<span className="font-mono">orx skills show</span>).</>
        ) : (
          <span className="text-subtext">Its harness pins no skills yet.</span>
        )}
      </div>
      <div className="text-xs text-subtext">Its role selects <span className="font-mono">{s.role.join(", ")}</span>. In tickets its agent runs their commands through MROS's <span className="font-mono">orx</span>; in chats, which have no <span className="font-mono">orx</span>, they are guidance only.</div>
      <InlineError small error={s.error} />
      {!s.catalog ? (
        <div className="mt-1 text-xs text-subtext">Import the skill catalog (the Skill catalog card on this page) to equip it.</div>
      ) : s.available.length === 0 ? null : (
        <div className="mt-1.5">
          {roles.length > 0 && <div className="flex flex-wrap gap-x-3 gap-y-1">{roles.map(box)}</div>}
          {others.length > 0 && (
            <details className="mt-1 text-xs">
              <summary className="cursor-pointer text-subtext">Other skills in the catalog</summary>
              <div className="mt-1 flex flex-wrap gap-x-3 gap-y-1">{others.map(box)}</div>
            </details>
          )}
          <div className="mt-2 flex flex-wrap items-center gap-2">
            <Button disabled={!presence || busy || equip.isPending || chosen.length === 0} onClick={() => equip.mutate()} describedBy={whyId}>{equipLabel(chosen.length)}</Button>
          </div>
          <p className="mt-1 mb-0 text-xs text-subtext">The new version is the current one plus these skills, checked file by file against the catalog. It has no held-out scores, so it is adopted as not evaluated, under an approval that spends nothing. Chats and tickets already started keep their version.</p>
          {s.newestCatalog && s.pinnedCatalog && s.newestCatalog !== s.pinnedCatalog && (
            <p className="mt-1 mb-0 text-xs"><Marked tone="warn">A newer catalog snapshot exists. This harness pins an older one, so its skills come from that one.</Marked></p>
          )}
        </div>
      )}
      <InlineError small error={equip.error} className="mt-1" />
    </div>
  );
}

// U1.4: a field's box (Design A): no element removes its focus ring; single-line fields are 32 px tall.
const FIELD_BOX = "rounded border border-border bg-transparent px-2 py-1.5 text-sm text-text";
const field = FIELD_BOX;

/** The engine's objectives (S1): what you approved, what is running, and your controls. */
/** The runtimes' sign-ins MROS keeps: Claude Code's setup token, and Codex's own sign-in. */
/** The ORX skill catalog (S2.6): OpenResearch's skills, imported read-only, by you. */
function SkillCatalogCard() {
  const client = useQueryClient();
  const view = useQuery({ queryKey: ["skill-catalog"], queryFn: api.skillCatalog });
  const [hadCatalog, setHadCatalog] = useState(false);
  const run = useMutation({
    mutationFn: () => {
      setHadCatalog(!!view.data?.catalog);
      return api.importSkills();
    },
    onSuccess: (v) => client.setQueryData(["skill-catalog"], v),
  });
  const c = view.data?.catalog;
  const error = run.error ?? view.error;
  const why = usePresenceWhy();
  return (
    <div className="mb-3 rounded-xl border border-border-variant px-4 py-3 text-sm">
      <div className="flex flex-wrap items-center gap-2">
        <span className="font-medium">Skill catalog</span>
        <span className="text-subtext">
          {c ? `${view.data?.packages.length ?? 0} skills, imported ${relativeTime(c.createdAt)}${c.source.commit ? ` from commit ${c.source.commit.slice(0, 7)}` : ""}${c.source.openresearchVersion ? ` (OpenResearch ${c.source.openresearchVersion})` : ""}` : "not imported yet"}
        </span>
        <div className="flex-1" />
        <Button disabled={!presence || run.isPending} onClick={() => run.mutate()} describedBy={why.describedBy}>{run.isPending ? "Importing…" : c ? "Import again" : "Import from OpenResearch"}</Button>
      </div>
      {why.note}
      {run.data && <p className="mt-1 mb-0 text-xs text-subtext">{!run.data.created ? "Nothing changed since the last import." : hadCatalog ? "A new snapshot: the skills changed since the last import." : "The first snapshot of your skills."}</p>}
      {view.data && view.data.packages.length > 0 && (
        // U2.5: its skills one step away, each as before.
        <details className="mt-2" data-skills>
        <summary className="cursor-pointer text-xs text-subtext">Its {view.data.packages.length} skill{view.data.packages.length === 1 ? "" : "s"}</summary>
        <ul className="m-0 mt-2 list-none p-0">
          {view.data.packages.map((p) => (
            <li key={p.id} className="border-t border-border-variant py-1.5">
              <span className="font-mono text-xs">{p.name}</span> <span className="text-xs text-subtext">· {p.files} {p.files === 1 ? "file" : "files"}</span>
              <div className="text-xs text-subtext">{p.description}</div>
              {p.unknownCommands.length > 0 && <div className="text-xs"><Marked tone="warn">Uses commands MROS's orx doesn't know: {p.unknownCommands.join(", ")}</Marked></div>}
            </li>
          ))}
        </ul>
        </details>
      )}
      <p className="mt-1.5 mb-0 text-xs text-subtext">
        MROS reads the skills in your OpenResearch checkout (<span className="font-mono">~/Desktop/OpenResearch/agent-skills</span>) and changes nothing there. Each skill is stored by its hash; a harness version pins the ones it equips, and its agent loads the others only when it asks (<span className="font-mono">orx skills show</span>).
      </p>
      <InlineError small error={error} className="mt-1" />
    </div>
  );
}

function ClaudeSignIn() {
  const client = useQueryClient();
  const status = useQuery({ queryKey: ["runtime-sign-ins"], queryFn: api.runtimeSignIns });
  const [value, setValue] = useState("");
  const refresh = () => client.invalidateQueries({ queryKey: ["runtime-sign-ins"] });
  const save = useMutation({ mutationFn: () => api.setRuntimeSignIn("claude", value), onSuccess: () => { setValue(""); void refresh(); } });
  const remove = useMutation({ mutationFn: () => api.removeRuntimeSignIn("claude"), onSuccess: refresh });
  const set = status.data?.claude.set;
  const signedIn = set === null || set === undefined ? (status.data?.claude.error ? "secrets unavailable" : "…") : set ? "setup token stored" : "no setup token";
  const error = save.error ?? remove.error ?? status.error;
  const why = usePresenceWhy();
  return (
    <div className="mb-3 rounded-xl border border-border-variant px-4 py-3 text-sm">
      <div className="flex flex-wrap items-center gap-2">
        <span className="font-medium">Claude Code sign-in</span>
        {set ? <Marked tone="ok">{signedIn}</Marked> : <span className="text-subtext">{signedIn}</span>}
        {set && status.data?.claude.fingerprint && (
          <span className="text-xs text-subtext">
            {status.data.claude.length} characters · fingerprint <span className="font-mono">{status.data.claude.fingerprint}</span>
          </span>
        )}
      </div>
      <div className="mt-2 flex flex-wrap items-center gap-2">
        <input
          aria-label="Claude Code setup token"
          type="password"
          autoComplete="off"
          value={value}
          disabled={!presence}
          aria-describedby={why.describedBy}
          onChange={(e) => setValue(e.target.value)}
          onKeyDown={(e) => e.key === "Enter" && value && save.mutate()}
          placeholder={set ? "replace…" : "paste the token"}
          className={cx(FIELD_BOX, "w-72 min-w-0 placeholder:text-muted")}
        />
        <Button disabled={!value || !presence || save.isPending} onClick={() => save.mutate()} describedBy={why.describedBy}>Save</Button>
        {set && <Button variant="ghost" disabled={!presence || remove.isPending} onClick={() => remove.mutate()} describedBy={why.describedBy}>Remove</Button>}
      </div>
      {why.note}
      <p className="mt-1.5 mb-0 text-xs text-subtext">
        Claude Code runs agents with a setup token you create, so its sandbox needs neither your Keychain nor your home folder. In Terminal, run <span className="font-mono">claude setup-token</span> (it needs your Claude subscription) and paste the token it prints here. MROS keeps it in its own Keychain item, never shows it again, never gives it to runs, and hands it to Claude Code on a private channel its commands can't read.
      </p>
      <InlineError small error={error} className="mt-1" />
      {status.data && (
        <div className="mt-3 border-t border-border-variant pt-2">
          <div className="flex flex-wrap items-center gap-2">
            <span className="font-medium">Codex sign-in</span>
            {status.data.codex.set ? <Marked tone="ok">signed in for MROS</Marked> : <span className="text-subtext">not signed in for MROS</span>}
          </div>
          <p className="mt-1.5 mb-0 text-xs text-subtext">
            Codex runs agents on your ChatGPT plan with a sign-in of its own for MROS, kept in MROS's folder, so your own Codex history, settings and sign-in stay untouched. To make it, run this in Terminal once and sign in: <span className="font-mono break-all">{status.data.codex.command}</span>
          </p>
        </div>
      )}
    </div>
  );
}

function TasksSection() {
  const engine = useQuery({ queryKey: ["engine"], queryFn: api.engine, refetchInterval: 5000 });
  const objectives = useQuery({ queryKey: ["tickets"], queryFn: api.tickets });
  const [open, setOpen] = useState<string | null>(null);
  const [drafting, setDrafting] = useState(false);
  // U1.4: ?ticket=<id> opens that objective's or ticket's panel and brings it into view (At a glance's
  // link for a research choice).
  const [jump, setJump] = useState(0);
  useUrlParams({ ticket: (id) => { setOpen(id); setJump((n) => n + 1); } });
  const e = engine.data;
  const available = e?.runtimes.filter((r) => r.detected.available) ?? [];
  // U2.5: those not ended in view; the ended ones one step away, opened by a link to one of them.
  const groups = objectiveGroups(objectives.data ?? []);
  const endedBox = useRef<HTMLDetailsElement>(null);
  useEffect(() => {
    if (jump && open && endedBox.current && groups.ended.some((o) => o.ticket.id === open)) endedBox.current.open = true;
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [jump, objectives.data]);
  const row = (o: (typeof groups.open)[number]) => (
    <li key={o.ticket.id} className="border-b border-border-variant last:border-b-0">
      <button type="button" aria-pressed={open === o.ticket.id} onClick={() => setOpen(open === o.ticket.id ? null : o.ticket.id)} className={cx("flex w-full items-center gap-4 border-l-2 px-4 py-2 text-start", open === o.ticket.id ? "border-l-text bg-highlight" : "border-l-transparent hover:bg-surface")}>
        <StateChip status={o.status ?? ""} label={ticketStatusLabel(o.status)} withLabel={false} />
        <span className="w-24 shrink-0 text-sm">{ticketStatusLabel(o.status)}</span>
        <span className="min-w-0 flex-1 truncate">{o.ticket.title}</span>
        <span className="text-sm text-subtext">{treeSummary(o.tree.statuses)}</span>
        <span className="w-20 text-end font-mono text-xs text-subtext tabular-nums">{relativeTime(o.ticket.createdAt)}</span>
      </button>
    </li>
  );
  return (
    <>
      <h2 className="mt-0 mb-1 text-xl font-semibold">Tasks</h2>
      <Explained about="tasks" text="An objective runs as tickets under a mandate you approve: its limits, and what it may do. The work survives closing the window and restarting MROS, and a ticket waiting for a run, a time or your decision costs nothing. MROS checks the work itself; an agent's report alone never completes a ticket." />
      {e && (
        <p className="mt-0 mb-3 text-sm">
          Engine: <span className="font-mono tabular-nums">{e.active.length}</span> of <span className="font-mono tabular-nums">{e.maxWorkers}</span> slot{e.maxWorkers === 1 ? "" : "s"} in use · <span className="font-mono tabular-nums">{e.queued}</span> queued · <span className="font-mono tabular-nums">{e.waiting}</span> waiting
          {e.nextWakeAt && <span className="text-subtext"> · next timer {untilTime(e.nextWakeAt)}</span>}
        </p>
      )}
      <InlineError error={engine.error} className="mb-3" />
      <Notices />
      {e && available.length === 0 ? (
        // AC-123, reworded (U1.4): each runtime with why it isn't ready, as the engine detects it.
        <div className="mb-4" data-no-runtime>
          <EmptyState>No runtime can take tasks: none of the engine's runtimes is ready on this Mac.</EmptyState>
          <ul className="m-0 mt-1 ps-5 text-sm text-subtext">{e.runtimes.map((r) => <li key={r.id}>{r.name}: {r.detected.note || "not available"}</li>)}</ul>
        </div>
      ) : !e && !engine.error ? (
        // AC-124 (U1.4): the form needs the engine's runtimes, so until they load it says so.
        <div className="mb-3 flex flex-wrap items-center gap-3"><Button disabled>New objective</Button><LoadingState>Loading the runtimes…</LoadingState></div>
      ) : (
        <div className="mb-3"><Button onClick={() => setDrafting(!drafting)}>{drafting ? "Close the form" : "New objective"}</Button></div>
      )}
      {drafting && available.length > 0 && <ObjectiveForm runtimes={available} onStarted={(id) => { setDrafting(false); setOpen(id); }} />}
      {objectives.data?.length ? (
        <>
          {groups.open.length > 0 ? (
            <ul className="m-0 mb-3 list-none rounded-xl border border-border-variant p-0" data-objectives="open">{groups.open.map(row)}</ul>
          ) : (
            <p className="mt-0 mb-2 text-sm text-subtext" data-objectives="none-open">No objective is open.</p>
          )}
          {groups.ended.length > 0 && (
            <details ref={endedBox} className="mb-4" data-objectives="ended">
              <summary className="cursor-pointer text-sm text-subtext">{endedSummary(groups.ended.map((o) => o.status))}</summary>
              <ul className="m-0 mt-2 list-none rounded-xl border border-border-variant p-0">{groups.ended.map(row)}</ul>
            </details>
          )}
        </>
      ) : (
        e && available.length > 0 && <div className="mb-4"><Empty>No objectives yet.</Empty></div>
      )}
      {(objectives.data?.length ?? 0) >= OBJECTIVES_CAP && <p className="mt-0 mb-4 text-xs text-subtext" data-capped="objectives">The newest <span className="font-mono">{OBJECTIVES_CAP}</span> objectives. Tasks lists every ticket.</p>}
      {open && <TicketPanel key={open} id={open} onOpen={setOpen} jump={jump} />}
      <div className="mb-10" />
    </>
  );
}

/** The server lists the newest 200 objectives (src/api.rs, `crate::engine::list(&s, 200)`). */
const OBJECTIVES_CAP = 200;

const EFFECTS: { id: string; label: string }[] = [
  { id: "start-run:local", label: "Start experiment runs on this Mac" },
  { id: "start-run:colima", label: "Start experiment runs on the Colima worker" },
  { id: "wake", label: "Schedule its own wakeups" },
];

/** The literature services an objective's agents may search, each through MROS, with the hosts that see the queries. */
const LITERATURE: { id: string; label: string; hosts: string; off?: string }[] = [
  { id: "literature:openalex", label: "OpenAlex", hosts: "api.openalex.org" },
  { id: "literature:pubmed", label: "PubMed", hosts: "eutils.ncbi.nlm.nih.gov" },
  { id: "literature:biorxiv", label: "bioRxiv", hosts: "api.openalex.org, api.biorxiv.org" },
  { id: "literature:arxiv", label: "arXiv", hosts: "export.arxiv.org" },
  { id: "literature:arxiv-fulltext", label: "arXiv full text (HTML pages; kept by MROS for your research)", hosts: "arxiv.org, ar5iv.labs.arxiv.org" },
  // R2.10: on again since 2026-11-06, as a fallback for OpenAlex's search and arXiv's abstracts.
  { id: "literature:alphaxiv", label: "alphaXiv (run by alphaXiv, the makers of OpenResearch; a fallback)", hosts: "api.alphaxiv.org, www.alphaxiv.org" },
];

/** U1.4 (AC-194): a mandate's extra effects in words, each as the objective form names it (its id
 *  when the form has no name for it), and the literature services it may search. */
function effectWords(effects: string[]): { words: string; literature: boolean } {
  const lower = (x: string) => x.charAt(0).toLowerCase() + x.slice(1);
  const actions = effects.filter((x) => !x.startsWith("literature:")).map((x) => { const e = EFFECTS.find((y) => y.id === x); return e ? lower(e.label) : x; });
  const search = effects.filter((x) => x.startsWith("literature:")).map((x) => LITERATURE.find((y) => y.id === x)?.label.replace(/ \(.*\)$/, "") ?? x);
  return { words: [...actions, ...(search.length ? [`search ${search.join(", ")}`] : [])].join("; "), literature: search.length > 0 };
}

/**
 * R2.10: what an assignment's agent did, each request it made of MROS in words, newest first,
 * from MROS's own record of its turn. Live while it runs.
 */
function Activity({ assignment, live }: { assignment: string; live: boolean }) {
  const [open, setOpen] = useState(false);
  const view = useQuery({ queryKey: ["activity", assignment], queryFn: () => api.activity(assignment), enabled: open, refetchInterval: live ? 4000 : false });
  const items = view.data?.items ?? [];
  return (
    <details className="ms-4 text-subtext" onToggle={(e) => setOpen((e.target as HTMLDetailsElement).open)}>
      <summary className="cursor-pointer">What its agent did{view.data ? `: ${activitySummary(items)}` : ""}{live ? " (live)" : ""}</summary>
      <InlineError small error={view.error} />
      <div className="max-h-80 overflow-y-auto">
        {[...items].reverse().map((i) => (
          <div key={i.seq} className="flex items-start gap-1 font-mono text-xs" data-ok={i.ok ? "yes" : "no"}>
            {!i.ok && <Mark tone="bad" />}
            <span>{new Date(i.at).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit", second: "2-digit" })} {i.what} · {activityLine(i)}</span>
          </div>
        ))}
      </div>
      {(view.data?.lost ?? 0) > 0 && <div><Marked tone="warn">{view.data!.lost} of its requests weren't recorded</Marked></div>}
    </details>
  );
}

function ObjectiveForm({ runtimes, onStarted }: { runtimes: EngineRuntime[]; onStarted: (ticketId: string) => void }) {
  const client = useQueryClient();
  const projects = useQuery({ queryKey: ["projects"], queryFn: api.projects });
  // The profiles set up in MROS; the objective runs the chosen one's active harness version (S3.1).
  const profiles = useQuery({ queryKey: ["profiles"], queryFn: api.profiles });
  const [form, setForm] = useState({ title: "", objective: "", scope: "", runtime: runtimes[0]?.id ?? "", projectId: "", profileId: "", partlyApplied: false, followUps: "auto" as "auto" | "ask", scenario: "", model: "" });
  // R2.3: the research team besides its lead, each a set-up profile, pinned when the objective is submitted.
  const [team, setTeam] = useState<string[]>([]);
  // What MROS checks before a ticket counts as done (R1.1): yours, in the mandate.
  const [checks, setChecks] = useState<CheckFields>(NO_CHECKS);
  const [limits, setLimits] = useState({ maxAssignments: 12, wallClockMinutes: 240, assignmentMinutes: 30, maxWorkers: 1, maxAttempts: 3, maxDepth: 3, maxChildren: 8, usd: 0, reportedTokens: 2_000_000, reportedUsd: 10, maxExperiments: 20, maxRuns: 10, runMinutes: 30, literatureQueries: 50, judgeUsd: 0 });
  const [effects, setEffects] = useState<string[]>([]);
  const [pending, setPending] = useState<Approval | null>(null);
  const submit = useMutation({
    mutationFn: () => {
      const body: ObjectiveRequest = { title: form.title, objective: form.objective, scope: form.scope, runtime: form.runtime, projectId: form.projectId || null, profileId: form.profileId || null, partlyApplied: form.partlyApplied, followUps: form.followUps, limits, effects };
      if (form.model.trim()) body.model = form.model.trim();
      if (form.profileId && team.length > 0) body.team = [form.profileId, ...team.filter((t) => t !== form.profileId)].map((profileId) => ({ profileId }));
      const set = checksFrom(checks);
      if (set.length > 0) body.checks = set;
      if (form.runtime === "script") body.runtimeOptions = { scenario: JSON.parse(form.scenario || "{}") };
      return api.submitObjective(body);
    },
    onSuccess: (r) => setPending(r.approval),
  });
  const approve = useMutation({
    mutationFn: async (a: Approval) => {
      const r = await api.approveObjective(a.id);
      // Approved, but the engine could not start it: say why.
      if (r.engineError) throw new Error(r.engineError);
      return r;
    },
    onSuccess: (r) => {
      void client.invalidateQueries({ queryKey: ["tickets"] });
      if (r.ticket) onStarted(r.ticket.id);
    },
  });
  const decline = useMutation({ mutationFn: (a: Approval) => api.deny(a.id), onSuccess: () => setPending(null) });
  const error = submit.error ?? approve.error ?? decline.error;
  const number = (key: keyof typeof limits, label: string) => (
    <label className="flex items-center gap-2 text-sm">
      <span className="text-subtext">{label}</span>
      <input type="number" min={["maxDepth", "maxChildren", "maxExperiments", "maxRuns", "literatureQueries"].includes(key) ? 0 : 1} aria-label={label} value={limits[key]} onChange={(ev) => setLimits({ ...limits, [key]: Number(ev.target.value) })} className={cx(field, "w-20")} />
    </label>
  );
  return (
    <div className="mb-4 rounded-xl border border-border-variant px-5 py-4 text-sm">
      {!pending ? (
        <div className="flex flex-col gap-3">
          <input aria-label="Title" placeholder="Title" value={form.title} onChange={(ev) => setForm({ ...form, title: ev.target.value })} className={field} />
          <textarea aria-label="Objective" placeholder="The research objective" rows={3} value={form.objective} onChange={(ev) => setForm({ ...form, objective: ev.target.value })} className={field} />
          <textarea aria-label="Scope" placeholder="Its scope: what it may and may not cover (optional)" rows={2} value={form.scope} onChange={(ev) => setForm({ ...form, scope: ev.target.value })} className={field} />
          <div className="flex flex-wrap items-center gap-3">
            <select aria-label="Runtime" value={form.runtime} onChange={(ev) => setForm({ ...form, runtime: ev.target.value })} className={field}>
              {runtimes.map((r) => <option key={r.id} value={r.id}>{r.name}</option>)}
            </select>
            <select aria-label="Agent profile" value={form.profileId} onChange={(ev) => setForm({ ...form, profileId: ev.target.value, partlyApplied: false })} className={field}>
              <option value="">No profile: the runtime's own harness</option>
              {profiles.data?.filter((p) => p.setUp).map((p) => (
                <option key={p.id} value={p.id}>{p.name}{p.testOnly ? " (test)" : ""}{p.active ? ` · ${p.active.version.name}` : " · no harness version"}</option>
              ))}
            </select>
            {form.profileId && (profiles.data?.filter((p) => p.setUp && p.id !== form.profileId && !p.testOnly).length ?? 0) > 0 && (
              <fieldset className="flex flex-wrap items-center gap-2" aria-label="Research team">
                <span className="text-subtext" title="Each member works the follow-ups that name it, on its own harness version, pinned when you submit. The card lists them all.">Team:</span>
                {profiles.data?.filter((p) => p.setUp && p.id !== form.profileId && !p.testOnly).map((p) => (
                  <label key={p.id} className="flex items-center gap-1.5">
                    <input type="checkbox" checked={team.includes(p.id)} onChange={(ev) => setTeam(ev.target.checked ? [...team, p.id] : team.filter((t) => t !== p.id))} />
                    {p.name}
                  </label>
                ))}
              </fieldset>
            )}
            {form.profileId && (
              <label className="flex items-center gap-1.5" title="Only when its runtime can't take all of the profile's harness: the approval card then lists what won't apply">
                <input type="checkbox" checked={form.partlyApplied} onChange={(ev) => setForm({ ...form, partlyApplied: ev.target.checked })} />
                Run it partly applied
              </label>
            )}
            <select aria-label="Project" value={form.projectId} onChange={(ev) => setForm({ ...form, projectId: ev.target.value })} className={field}>
              <option value="">No project</option>
              {projects.data?.map((pr) => <option key={pr.id} value={pr.id}>{pr.name}</option>)}
            </select>
            <select aria-label="Follow-up tickets" value={form.followUps} onChange={(ev) => setForm({ ...form, followUps: ev.target.value as "auto" | "ask" })} className={field}>
              <option value="auto">Follow-ups start on their own, within the limits</option>
              <option value="ask">Each follow-up waits for my approval</option>
            </select>
          </div>
          <div className="flex flex-wrap items-center gap-2">
            <input aria-label="Model" placeholder={form.runtime === "opencode" ? "Model, as provider/model (e.g. meta/muse-spark-1.3)" : "Model (optional; your plan's default)"} value={form.model} onChange={(ev) => setForm({ ...form, model: ev.target.value })} className={cx(field, "min-w-72 flex-1")} />
            <label className="flex items-center gap-2 text-sm">
              <span className="text-subtext">Dollar limit (metered)</span>
              <input type="number" min={0} step={0.05} aria-label="Dollar limit" value={limits.usd} onChange={(ev) => setLimits({ ...limits, usd: Number(ev.target.value) })} className={cx(field, "w-24")} />
            </label>
            <label className="flex items-center gap-2 text-sm" title="Codex, Claude Code and OpenCode report the tokens they use; MROS stops the objective's work when its assignments together reach this">
              <span className="text-subtext">Reported tokens</span>
              <input type="number" min={1000} step={100000} aria-label="Reported tokens cap" value={limits.reportedTokens} onChange={(ev) => setLimits({ ...limits, reportedTokens: Number(ev.target.value) })} className={cx(field, "w-32")} />
            </label>
            <label className="flex items-center gap-2 text-sm" title="Claude Code reports a cost at API prices (not billed on your plan); it stops itself at what is left of this">
              <span className="text-subtext">Claude Code $ (reported)</span>
              <input type="number" min={0.01} step={1} aria-label="Reported cost cap" value={limits.reportedUsd} onChange={(ev) => setLimits({ ...limits, reportedUsd: Number(ev.target.value) })} className={cx(field, "w-20")} />
            </label>
          </div>
          <fieldset className="flex flex-col gap-2 rounded-md border border-border px-3 py-2" aria-label="Completion checks">
            <legend className="px-1 text-xs text-subtext">Before a ticket counts as done, MROS checks (each optional, and stated on the approval card)</legend>
            <div className="flex flex-wrap items-center gap-2">
              <input aria-label="A file it must leave" placeholder="A file it must leave (e.g. result.txt)" value={checks.artifact} onChange={(ev) => setChecks({ ...checks, artifact: ev.target.value })} className={cx(field, "min-w-56 flex-1")} />
              <input aria-label="Its SHA-256" placeholder="Its SHA-256, if it must be exactly that file" value={checks.sha256} onChange={(ev) => setChecks({ ...checks, sha256: ev.target.value })} className={cx(field, "min-w-56 flex-1 font-mono")} />
              <input aria-label="A metric a run must log" placeholder="A metric a run it starts must log (any value, e.g. val_loss)" value={checks.metric} onChange={(ev) => setChecks({ ...checks, metric: ev.target.value })} className={cx(field, "min-w-56 flex-1")} />
            </div>
            <textarea aria-label="Paths that must stay unchanged" placeholder="Paths that must stay as they were at its base commit, one pattern a line (e.g. tests/)" rows={2} value={checks.unchanged} onChange={(ev) => setChecks({ ...checks, unchanged: ev.target.value })} className={field} />
            <div className="flex flex-wrap items-center gap-2">
              <input aria-label="A command that must exit 0" placeholder="A command that must exit 0, run on a copy in MROS's sandbox without network (e.g. python -m pytest -q)" value={checks.command} onChange={(ev) => setChecks({ ...checks, command: ev.target.value })} className={cx(field, "min-w-72 flex-[2] font-mono")} />
              <input aria-label="Paths the command protects" placeholder="Paths put back first (e.g. tests/)" value={checks.protect} onChange={(ev) => setChecks({ ...checks, protect: ev.target.value })} className={cx(field, "min-w-44 flex-1")} />
              <label className="flex items-center gap-2 text-sm">
                <span className="text-subtext">Minutes</span>
                <input type="number" min={1} max={30} aria-label="The command's minutes" value={checks.minutes} onChange={(ev) => setChecks({ ...checks, minutes: Number(ev.target.value) })} className={cx(field, "w-16")} />
              </label>
            </div>
            <div className="flex flex-wrap items-center gap-3">
              <label className="flex items-center gap-1.5" title="Cited as a URL, doi:, arXiv:, PMID: or OpenAlex: id, or a DOI; each must be one MROS's literature services gave this objective">
                <input type="checkbox" checked={checks.citations} onChange={(ev) => setChecks({ ...checks, citations: ev.target.checked })} />
                Every paper it cites resolves in MROS's literature records
              </label>
              <label className="flex items-center gap-1.5" title="Each run it names must be its project's, and each value it quotes (name=value) must match MROS's record of that run">
                <input type="checkbox" checked={checks.quotedMetrics} onChange={(ev) => setChecks({ ...checks, quotedMetrics: ev.target.checked })} />
                Every run metric it quotes matches MROS's records
              </label>
              {(checks.citations || checks.quotedMetrics) && (
                <input aria-label="Where it cites and quotes" placeholder="In its report, or in this file (e.g. findings.md)" value={checks.evidenceIn} onChange={(ev) => setChecks({ ...checks, evidenceIn: ev.target.value })} className={cx(field, "min-w-56 flex-1")} />
              )}
            </div>
            <textarea aria-label="Rubric items" placeholder="Rubric items a judge model must find met, one a line (e.g. It compares its result against the baseline). The judge sees only the task and its deliverable; the card names it and what goes to its provider." rows={2} value={checks.rubric} onChange={(ev) => setChecks({ ...checks, rubric: ev.target.value })} className={field} />
            {rubricItems(checks.rubric).length > 0 && (
              <label className="flex items-center gap-2 text-sm" title="Metered money for the rubric's judge alone: the agents can't spend it, and the judge stops at it">
                <span className="text-subtext">Judge's share ($, metered)</span>
                <input type="number" min={0} step={0.05} aria-label="Judge's share" value={limits.judgeUsd} onChange={(ev) => setLimits({ ...limits, judgeUsd: Number(ev.target.value) })} className={cx(field, "w-24")} />
              </label>
            )}
          </fieldset>
          <div className="flex flex-wrap items-center gap-4">
            {number("maxAssignments", "Assignments")}
            {number("wallClockMinutes", "Minutes in all")}
            {number("assignmentMinutes", "Minutes each")}
            {number("maxWorkers", "At a time")}
            {number("maxAttempts", "Attempts")}
            {number("maxDepth", "Follow-up depth")}
            {number("maxChildren", "Follow-ups each")}
          </div>
          <div className="flex flex-wrap items-center gap-4" title="An experiment an agent makes runs only in MROS's sandbox on this Mac, without network or secrets">
            {number("maxExperiments", "Experiments")}
            {number("maxRuns", "Runs")}
            {number("runMinutes", "Minutes a run")}
          </div>
          <div className="flex flex-wrap items-center gap-4">
            {EFFECTS.map((x) => (
              <label key={x.id} className="flex items-center gap-1.5">
                <input type="checkbox" checked={effects.includes(x.id)} onChange={(ev) => setEffects(ev.target.checked ? [...effects, x.id] : effects.filter((y) => y !== x.id))} />
                {x.label}
              </label>
            ))}
          </div>
          <fieldset className="m-0 flex flex-col gap-1.5 border-0 p-0">
            <legend className="mb-1 text-subtext">Literature its agents may search. MROS sends each query itself, and each service sees the queries sent to it; none is ticked unless you tick it.</legend>
            <div className="flex flex-wrap items-center gap-x-4 gap-y-1.5">
              {LITERATURE.map((x) => (
                <label key={x.id} className={cx("flex items-center gap-1.5", x.off && "text-subtext")} title={x.off ?? `Its queries go to ${x.hosts}`}>
                  <input type="checkbox" disabled={!!x.off} checked={!x.off && effects.includes(x.id)} onChange={(ev) => setEffects(ev.target.checked ? [...effects, x.id] : effects.filter((y) => y !== x.id))} />
                  {x.label} <span className="text-xs text-subtext">{x.off ? "off for now" : x.hosts}</span>
                </label>
              ))}
              {number("literatureQueries", "Queries in all")}
            </div>
          </fieldset>
          {form.runtime === "script" && <textarea aria-label="Scenario" placeholder={'The test runtime\'s scenario, as JSON: {"attempts": [...]}'} rows={3} value={form.scenario} onChange={(ev) => setForm({ ...form, scenario: ev.target.value })} className={cx(field, "font-mono")} />}
          <div><Button variant="primary" disabled={!form.title.trim() || !form.objective.trim() || submit.isPending} onClick={() => submit.mutate()}>Ask for approval</Button></div>
        </div>
      ) : (
        // The shared approval card (U1.4, §4): Approve starts it, as before; Decline doesn't need you at the window, as before.
        <ApprovalCard
          approval={pending} presence={presence} approveLabel="Approve and start"
          onApprove={() => approve.mutate(pending)} onDecline={() => decline.mutate(pending)}
          declineNeedsPresence={false} approving={approve.isPending} declining={decline.isPending}
          data-objective-card={pending.id}
        />
      )}
      <InlineError error={error} className="mt-2" />
    </div>
  );
}

/** R1.2: MROS's diagnosis of an ended assignment, from its own records: the cause and how sure,
 * the signs it rests on, what would tell competing causes apart, and its findings. */
function DiagnosisView({ d, profiled, whyId }: { d: AssignmentDiagnosis | undefined; profiled: boolean; whyId?: string }) {
  const client = useQueryClient();
  const improve = useMutation({ mutationFn: (id: string) => api.draftFromAssignment(id), onSuccess: () => client.invalidateQueries({ queryKey: ["drafts"] }) });
  if (!d) return null;
  if (d.error) return <InlineError small className="ms-4" error={`MROS's diagnosis: ${d.error}`} />;
  const x = d.diagnosis;
  if (!x) return null;
  const tone = diagnosisTone(x);
  const apart = tellApartLines(x);
  return (
    <div className="ms-4">
      <div className={cx("flex items-start gap-1", tone === "plain" && "text-subtext")} data-tone={tone}>
        {tone !== "plain" && <Mark tone={tone === "red" ? "bad" : "warn"} />}
        <span>
          MROS's diagnosis: {x.says}
          {x.flags.includes("fabricated-evidence") && <> · <Marked tone="bad">evidence its records don't hold</Marked></>}
        </span>
      </div>
      {x.difficulty && x.signals.map((s, i) => <div key={i} className="ms-4 text-subtext">{signalLine(s)}</div>)}
      {apart.length > 0 && (
        <div className="ms-4 text-subtext">
          What would tell them apart:
          {apart.map((line) => <div key={line} className="ms-4">{line}</div>)}
        </div>
      )}
      {x.follows && <div className="ms-4 text-subtext">{x.follows}</div>}
      {x.findings.map((f) => <div key={f.run} className="ms-4 text-subtext">Finding: {f.says}</div>)}
      {recordLines(x).map((line) => <div key={line} className="ms-4 text-subtext">{line}</div>)}
      {profiled && canImprove(x) && !improve.data && (
        <div className="ms-4 mt-1">
          <Button variant="outline" disabled={!presence || improve.isPending} onClick={() => improve.mutate(d.assignment)} describedBy={whyId}>Improve from this failure</Button>
          <span className="ms-2 text-subtext">Drafts an improvement request from this turn alone; it changes nothing.</span>
        </div>
      )}
      {improve.data && <div className="ms-4"><DraftSummary d={improve.data} whyId={whyId} /></div>}
      <InlineError small error={improve.error} className="ms-4" />
    </div>
  );
}

/**
 * A drafted improvement request in short: where it came from, its target and its tasks. "Make it
 * a request" (R1.4) freezes its turns as TaskBench's tasks, at the window: those that can't be
 * are left out with why, and its run's approval is asked for on Harness Evolution.
 */
function DraftSummary({ d, whyId }: { d: Draft; whyId?: string }) {
  const client = useQueryClient();
  // R1.6d: keep held-out turns that aren't independent of the target, reported apart: your call.
  const [allowExposed, setAllowExposed] = useState(false);
  const make = useMutation({
    mutationFn: () => api.requestFromDraft(d.id, allowExposed ? { allowExposed: true } : {}),
    onSuccess: () => Promise.all(["improvements", "approvals"].map((key) => client.invalidateQueries({ queryKey: [key] }))),
  });
  // The requests already made from it, newest first (each is on Harness Evolution).
  const improvements = useQuery({ queryKey: ["improvements"], queryFn: api.improvements, refetchInterval: 15_000 });
  if (d.error) return <InlineError small error={`Draft ${d.id}: ${d.error}`} />;
  const made = make.data;
  const earlier = (improvements.data?.improvements ?? []).filter((i) => i.draft === d.id && i.id !== made?.improvement.id);
  return (
    <div className="mt-1 rounded-xl border border-border-variant bg-surface px-3 py-2 text-xs">
      <div className="font-medium">Draft <span className="font-mono">{d.id.slice(0, 16)}</span>{d.restsOnOneCase && <> · <Marked tone="warn">rests on one case</Marked></>}</div>
      <div className="text-subtext">{d.says}</div>
      <div className={d.targetIsActive ? "text-subtext" : undefined}>{d.targetIsActive ? targetLine(d) : <Marked tone="warn">{targetLine(d)}</Marked>}</div>
      <div className="text-subtext">{draftCounts(d)}</div>
      {d.notUsable.map((t) => <div key={t.assignment} className="text-subtext">Not usable: attempt {t.attempt} of {t.ticket.slice(0, 16)}: {t.verdict.reasons.join("; ") || "its snapshot can't be replayed"}</div>)}
      {earlier.map((i) => <div key={i.id} className="text-subtext">Made into request {i.id.slice(0, 16)} · {statusLabel(i.status)} (Harness Evolution)</div>)}
      {!made && (
        <div className="mt-1.5 flex flex-wrap items-center gap-2">
          <Button variant={earlier.length > 0 ? "outline" : "primary"} disabled={!presence || make.isPending} onClick={() => make.mutate()} describedBy={whyId}>{make.isPending ? "Freezing its turns…" : earlier.length > 0 ? "Make another request" : "Make it a request"}</Button>
          <span className="text-subtext">A draft changes nothing by itself. A request freezes its turns as TaskBench's tasks and asks for its run's approval.</span>
          <label className="flex items-center gap-1.5 text-subtext">
            <input type="checkbox" checked={allowExposed} onChange={(e) => setAllowExposed(e.target.checked)} />
            Keep held-out turns that aren't independent of the target, reported apart (never as generalization)
          </label>
        </div>
      )}
      {made && (
        <div className="mt-1.5">
          <div className="font-medium"><Marked tone="ok">Request <span className="font-mono">{made.improvement.id.slice(0, 16)}</span> made</Marked></div>
          {made.approval ? (
            <div className="text-subtext">Its run's approval is asked for ({usd(made.approval.maxUsd)} at most): approve or deny it on Harness Evolution, where its card says what reaches each model provider.</div>
          ) : (
            <div><Marked tone="warn">Its run's approval can't be asked for yet: {made.approvalError}</Marked></div>
          )}
          {made.refused.map((r) => <div key={r.assignment} className="text-subtext">Left out ({r.role}): {r.assignment.slice(0, 16)}: {r.why}</div>)}
        </div>
      )}
      <InlineError small error={make.error} className="mt-1" />
    </div>
  );
}

/**
 * R1.3: what MROS found recurring on this profile's harness, as proposals for you: each with its
 * evidence, "Draft an improvement request" and "Dismiss". Nothing changes until you decide; a
 * draft is made a request, and its run approved, by you.
 */
function NeedsAttention({ profileId, whyId }: { profileId: string; whyId?: string }) {
  const client = useQueryClient();
  const proposals = useQuery({ queryKey: ["proposals", profileId], queryFn: () => api.profileProposals(profileId), refetchInterval: 8000 });
  // U1.7 (I1-D3): no timer; every change to it is an event the catch-up maps here (docs/U1-7-PERFORMANCE.md §3.2).
  const drafts = useQuery({ queryKey: ["drafts", profileId], queryFn: () => api.profileDrafts(profileId) });
  const refresh = () => Promise.all([client.invalidateQueries({ queryKey: ["proposals", profileId] }), client.invalidateQueries({ queryKey: ["drafts", profileId] })]);
  const draft = useMutation({ mutationFn: (id: string) => api.draftFromProposal(id), onSuccess: refresh });
  const dismiss = useMutation({ mutationFn: (id: string) => api.dismissProposal(id), onSuccess: refresh });
  const open = openProposals(proposals.data?.proposals ?? []);
  const drafted = drafts.data ?? [];
  const notCounted = proposals.data?.notCounted ?? [];
  if (open.length === 0 && drafted.length === 0 && notCounted.length === 0) return null;
  const error = draft.error ?? dismiss.error ?? proposals.error ?? drafts.error;
  return (
    <div className="mt-3 rounded-xl border border-amber px-4 py-3">
      {open.length > 0 && <div className="font-medium">Needs attention</div>}
      {open.map((p) => {
        const made = drafted.find((d) => d.origin?.kind === "proposal" && d.origin.id === p.id);
        return (
          <div key={p.id} className="mt-2 text-xs">
            <div className="font-medium">{ruleLabel(p.rule)}{p.key ? ` (${p.key})` : ""}{p.superseded && <span className="text-subtext"> · on a version the profile no longer runs</span>}</div>
            <div className="text-subtext">{p.says}</div>
            {p.evidence.map((e, i) => <div key={i} className="ms-4 text-subtext">{evidenceLine(e)}</div>)}
            {p.uncertainty && <div className="ms-4 text-subtext">Uncertain: {p.uncertainty}</div>}
            <div className="mt-1.5 flex flex-wrap items-center gap-2">
              {!made && draftable(p) && <Button variant="primary" disabled={!presence || draft.isPending} onClick={() => draft.mutate(p.id)} describedBy={whyId}>Draft an improvement request</Button>}
              {!draftable(p) && <span className="text-subtext">It compares completed tickets of different objectives, not failure turns, and TaskBench measures failure turns, not cost.</span>}
              <Button variant="ghost" disabled={!presence || dismiss.isPending} onClick={() => dismiss.mutate(p.id)} describedBy={whyId}>Dismiss</Button>
            </div>
            {made && <DraftSummary d={made} whyId={whyId} />}
          </div>
        );
      })}
      {drafted.filter((d) => d.origin?.kind !== "proposal" || !open.some((p) => p.id === d.origin.id)).length > 0 && <div className="mt-3 font-medium">Drafts</div>}
      {drafted.filter((d) => d.origin?.kind !== "proposal" || !open.some((p) => p.id === d.origin.id)).map((d) => <DraftSummary key={d.id} d={d} whyId={whyId} />)}
      {notCounted.length > 0 && <div className="mt-2 text-xs"><Marked tone="bad">Not counted, changed outside MROS: the diagnoses of {notCounted.join(", ")}</Marked></div>}
      <InlineError error={error} className="mt-2" />
    </div>
  );
}

/**
 * R1.6: the lessons Harness²'s improver wrote on this profile's TaskBench runs' development
 * tasks, each with its sources and what it may carry, and the versions they make. Each seeds the
 * profile's later runs, unless a run evaluates what it carries.
 */
function ImprovementMemory({ profileId }: { profileId: string }) {
  const memory = useQuery({ queryKey: ["memory", profileId], queryFn: () => api.profileMemory(profileId), refetchInterval: 15000 });
  const m = memory.data;
  if (!hasMemory(m) || !m) return null;
  return (
    <div className="mt-3 rounded-xl border border-border px-4 py-3 text-xs">
      <div className="text-sm font-medium">Lessons</div>
      <div className={m.problem ? undefined : "text-subtext"}>{m.problem ? <Marked tone="bad">{memoryHeadline(m)}</Marked> : memoryHeadline(m)}</div>
      {m.entries.map((e) => (
        <details key={`${e.mode}/${e.turn}`} className="mt-1.5">
          <summary className="cursor-pointer">
            <span className="font-medium">“{e.title}”</span> · {modeName(e.mode)} · from run <span className="font-mono">{e.run.slice(0, 16)}</span>: {e.cue}
          </summary>
          <div className="ms-4 mt-1 flex flex-col gap-0.5">
            <div>Lesson: {e.lesson}</div>
            <div className="text-subtext">Evidence: {e.evidence}</div>
            {e.confidence && <div className="text-subtext">Confidence: {e.confidence}</div>}
            <div className="text-subtext">
              Written on turn <span className="font-mono">{e.turn.slice(0, 16)}</span> of ticket <span className="font-mono">{e.ticket.slice(0, 16)}</span>, {provenanceLine(e)}. With it, the harness it was written about ({Object.keys(e.files).filter((f) => f.startsWith("harness/")).length} files).
            </div>
          </div>
        </details>
      ))}
      <div className="mt-2 text-subtext">Versions, oldest first:</div>
      {m.versions.map((v) => (
        <div key={v.id} className={cx("ms-4 flex items-start gap-1", v.verified && "text-subtext")} data-verified={v.verified ? "yes" : "no"}>
          {!v.verified && <Mark tone="bad" />}
          <div>
            {versionLine(v)}
            {(v.refused ?? []).map((r, i) => <div key={i} className="ms-4">refused {r.mode ?? "?"}/{r.task ?? "?"}: {r.why}</div>)}
          </div>
        </div>
      ))}
      <div className="mt-1.5 text-subtext">Held-out results, regressions and failed candidates are never part of it: they stay MROS's records.</div>
      <InlineError error={memory.error} className="mt-2" />
    </div>
  );
}

/** The notices read (api.ts, `notices`: limit 20), and those shown. */
const NOTICES_READ = 20;
const NOTICES_SHOWN = 8;

/** What MROS has told you, newest first: blocks, failures, and recurring difficulties. */
function Notices() {
  // U1.7 (I1-D3): no timer; every change to it is an event the catch-up maps here (docs/U1-7-PERFORMANCE.md §3.2).
  const notices = useQuery({ queryKey: ["notices"], queryFn: api.notices });
  const list = notices.data ?? [];
  if (list.length === 0) return null;
  return (
    <div className="mb-4 rounded-xl border border-border-variant px-4 py-3 text-sm">
      <div className="mb-1 font-medium">Notices</div>
      {list.slice(0, NOTICES_SHOWN).map((n) => (
        <div key={n.id} className="text-xs">
          <span className="font-mono text-subtext tabular-nums">{relativeTime(n.at)}</span><span className="text-subtext"> · </span>{n.payload.reason}
        </div>
      ))}
      {list.length > NOTICES_SHOWN && <p className="mt-1 mb-0 text-xs text-subtext" data-capped="notices">The newest <span className="font-mono">{NOTICES_SHOWN}</span> of {list.length >= NOTICES_READ ? <><span className="font-mono">{NOTICES_READ}</span> or more</> : <span className="font-mono">{list.length}</span>}.</p>}
    </div>
  );
}

/** The ticket panel's history shows the last 12 statuses. */
const HISTORY_SHOWN = 12;

function TicketPanel({ id, onOpen, jump }: { id: string; onOpen: (id: string) => void; jump?: number }) {
  const client = useQueryClient();
  const why = usePresenceWhy();
  const box = useRef<HTMLDivElement>(null);
  const detail = useQuery({ queryKey: ["ticket", id], queryFn: () => api.ticket(id), refetchInterval: 4000 });
  // U1.7 (I1-D3): no timer; every change to it is an event the catch-up maps here (docs/U1-7-PERFORMANCE.md §3.2).
  const diagnoses = useQuery({ queryKey: ["diagnoses", id], queryFn: () => api.ticketDiagnoses(id) });
  const approvals = useQuery({ queryKey: ["approvals"], queryFn: api.approvals });
  const act = useMutation({
    mutationFn: (action: "pause" | "resume" | "cancel" | "retry") => api.ticketAction(id, action),
    onSuccess: () => Promise.all([client.invalidateQueries({ queryKey: ["ticket"] }), client.invalidateQueries({ queryKey: ["tickets"] })]),
  });
  const decide = useMutation({
    mutationFn: ({ a, yes }: { a: Approval; yes: boolean }) => (yes ? api.approve(a.id) : api.deny(a.id)),
    onSuccess: () => Promise.all([client.invalidateQueries({ queryKey: ["ticket"] }), client.invalidateQueries({ queryKey: ["approvals"] })]),
  });
  const move = useMutation({
    mutationFn: () => api.requestApproval({ kind: "objective-amendment", ticketId: id }),
    onSuccess: () => client.invalidateQueries({ queryKey: ["approvals"] }),
  });
  const amend = useMutation({
    mutationFn: ({ a, yes }: { a: Approval; yes: boolean }) => (yes ? api.approveApplied(a.id) : api.deny(a.id)),
    onSuccess: () => Promise.all([client.invalidateQueries({ queryKey: ["ticket"] }), client.invalidateQueries({ queryKey: ["approvals"] })]),
  });
  const fetchBranch = useMutation({
    mutationFn: () => api.fetchBranch(id),
    onSuccess: () => client.invalidateQueries({ queryKey: ["ticket"] }),
  });
  const d: TicketDetail | undefined = detail.data;
  useEffect(() => { if (jump) box.current?.scrollIntoView({ block: "start" }); }, [jump, !!d]);
  if (detail.error) return <InlineError error={detail.error} />;
  if (!d) return null;
  const t = d.ticket;
  const proposal = approvals.data?.find((a) => a.kind === "ticket-followup" && a.status === "pending" && a.subject.ticket === id);
  // R1.5: an amendment of its objective, asked for and not yet decided.
  const amendment = approvals.data?.find((a) => a.kind === "objective-amendment" && a.status === "pending" && a.subject.objective === detail.data?.ticket.ticket.rootId);
  // R2.10: an extension of its mandate, asked for and not yet decided.
  const extension = approvals.data?.find((a) => a.kind === "mandate-extension" && a.status === "pending" && a.subject.objective === detail.data?.ticket.ticket.rootId);
  const error = act.error ?? decide.error ?? fetchBranch.error ?? move.error ?? amend.error;
  const ws = d.workspace;
  const waits = waitingFor(t.statusDetail);
  const mandate = d.mandate?.mandate;
  const effects = mandate ? effectWords(mandate.body.effects) : null;
  const history = d.history.slice(-HISTORY_SHOWN);
  const familyRow = (x: TicketDetail["tree"][number]) => (
    <button key={x.ticket.id} type="button" onClick={() => onOpen(x.ticket.id)} className={cx("flex w-full items-center gap-2 py-0.5 text-start text-xs hover:underline", x.ticket.id === id && "font-semibold")} style={{ paddingInlineStart: `${x.ticket.depth * 16}px` }}>
      <StateChip status={x.status ?? ""} label={ticketStatusLabel(x.status)} withLabel={false} />
      <span>{x.ticket.title}</span>
      <span className="text-subtext">{ticketStatusLabel(x.status)}{x.dependsOn.length > 0 ? ` · after ${x.dependsOn.length} other${x.dependsOn.length === 1 ? "" : "s"}` : ""}</span>
    </button>
  );
  return (
    <div ref={box} className="mb-4 rounded-xl border border-border-variant px-5 py-4 text-sm" data-ticket-panel={id}>
      <div className="flex flex-wrap items-center gap-3">
        <StateChip status={t.status ?? ""} label={ticketStatusLabel(t.status)} withLabel={false} />
        <span className="text-base font-semibold">{t.ticket.title}</span>
        <span className="text-subtext">{ticketStatusLabel(t.status)}{t.reason ? `: ${t.reason}` : waits ? `: waiting for ${waits}` : ""}</span>
        {!t.verified && <Marked tone="bad">Changed outside MROS: it does not run</Marked>}
        <span className="flex-1" />
        {controls(t.status).map((c) => (
          <Button key={c} variant={c === "cancel" ? "ghost" : "outline"} disabled={!presence || act.isPending} onClick={() => act.mutate(c)} describedBy={why.describedBy}>{c[0].toUpperCase() + c.slice(1)}</Button>
        ))}
      </div>
      {why.note}
      {/* U2.5: the objective's first sentence in view, the rest one step away. */}
      <Explained about="the objective" more="The rest of the objective" text={t.ticket.objective} className="mt-2 mb-0 whitespace-pre-wrap text-subtext" />
      {d.mandate && mandate && effects && (
        <p className="mt-2 mb-0 text-xs" data-mandate>
          Mandate: {limitsSummary(mandate.body.limits)} · follow-ups {mandate.body.followUps === "ask" ? "need your approval" : "start on their own"}
          {/* U1.4 (AC-173, AC-194): its effects in words, the judge's share, the literature cap and its expiry. */}
          {mandate.body.effects.length > 0 && <> · may also {effects.words}</>}
          {effects.literature && mandate.body.limits.literatureQueries !== undefined && <> · up to {mandate.body.limits.literatureQueries} literature queries in all</>}
          {(mandate.body.limits.judgeUsd ?? 0) > 0 && <> · the judge's share up to ${(mandate.body.limits.judgeUsd ?? 0).toFixed(2)}, metered</>}
          {mandate.expiresAt ? <> · {expiryWords(mandate.expiresAt)}</> : null}
          {!d.mandate.verified && <> · <Marked tone="bad">changed outside MROS, so nothing runs under it</Marked></>}
        </p>
      )}
      {(d.extensions ?? []).map((e) => (
        <p key={e.id} className="mt-1 mb-0 flex items-start gap-1 text-xs" data-verified={e.verified ? "yes" : "no"}>{!e.verified && <Mark tone="bad" />}<span>{extensionLine(e)} · under <span className="font-mono">{e.approval.slice(0, 13)}</span> · <span className="font-mono tabular-nums">{relativeTime(e.at)}</span></span></p>
      ))}
      {extension && (
        <div className="mt-3">
          {/* The shared approval card (U1.4, §4): Approve applies the extension, as before; Decline doesn't need you at the window, as before. */}
          <ApprovalCard
            approval={extension} presence={presence} whyId={why.describedBy} approveLabel="Approve and extend it"
            onApprove={() => amend.mutate({ a: extension, yes: true })} onDecline={() => amend.mutate({ a: extension, yes: false })}
            declineNeedsPresence={false} approving={amend.isPending} declining={amend.isPending} data-extension-card={extension.id}
          />
        </div>
      )}
      {/* R2.9: a research objective's plan, records and your choice, whether or not it has a project. */}
      {t.ticket.id === t.ticket.rootId && typeof (d.mandate?.mandate.body as unknown as Record<string, unknown> | undefined)?.research === "object" && (
        <details open className="mt-3 rounded-xl border border-border-variant px-4 py-3">
          <summary className="cursor-pointer font-medium">Its research: the plan, your choice, and each claim at its three levels</summary>
          <div className="mt-2"><ResearchView root={t.ticket.id} /></div>
        </details>
      )}
      {d.harness && (d.harness.now || d.harness.profile) && (
        <div className="mt-1 flex flex-wrap items-center gap-2 text-xs">
          <span>{harnessLine(d.harness)}</span>
          {d.harness.amendments.some((a) => !a.verified) && <Marked tone="bad">an amendment was changed outside MROS, so its tickets don't start</Marked>}
          {canMove(d.harness) && !amendment && (
            <Button variant="outline" disabled={!presence || move.isPending} onClick={() => move.mutate()} describedBy={why.describedBy}>Move this objective to “{d.harness.profile!.name}”</Button>
          )}
        </div>
      )}
      {amendment && (
        <div className="mt-3">
          {/* The shared approval card (U1.4, §4): Approve moves it, as before; Decline doesn't need you at the window, as before. */}
          <ApprovalCard
            approval={amendment} presence={presence} whyId={why.describedBy} approveLabel="Approve and move it"
            onApprove={() => amend.mutate({ a: amendment, yes: true })} onDecline={() => amend.mutate({ a: amendment, yes: false })}
            declineNeedsPresence={false} approving={amend.isPending} declining={amend.isPending} data-amendment-card={amendment.id}
          />
        </div>
      )}
      {proposal && (
        <div className="mt-3">
          {/* The shared approval card (U1.4, §4): Approve starts the follow-up, as before; Decline doesn't need you at the window, as before. */}
          <ApprovalCard
            approval={proposal} presence={presence} whyId={why.describedBy} approveLabel="Approve this follow-up"
            onApprove={() => decide.mutate({ a: proposal, yes: true })} onDecline={() => decide.mutate({ a: proposal, yes: false })}
            declineNeedsPresence={false} approving={decide.isPending} declining={decide.isPending} data-proposal-card={proposal.id}
          />
        </div>
      )}
      {d.tree.length > 1 && (
        <>
          <div className="mt-3 mb-1 font-medium">Tickets of this objective</div>
          {/* U2.5: its first 8 rows, the rest one step away, as Tasks' inspector shows a family. */}
          {d.tree.slice(0, DETAIL_CAP.tree).map(familyRow)}
          {d.tree.length > DETAIL_CAP.tree && (
            <details data-more="tree">
              <summary className="cursor-pointer text-xs text-subtext">All {d.tree.length} in its family</summary>
              {d.tree.slice(DETAIL_CAP.tree).map(familyRow)}
            </details>
          )}
        </>
      )}
      {ws && (
        <div className="mt-3 text-xs">
          <span className="font-medium">Workspace: </span>
          {ws.kind === "clone" ? <>a clone of {ws.source === "parent" ? "its parent's branch" : "the project"}, on <span className="font-mono">{ws.branch}</span>{ws.base ? <> from {ws.base.slice(0, 10)}</> : " (no commits yet)"}</> : "an empty folder"}
          {ws.hidden.length > 0 && <div className="text-subtext">Hidden from the runtime: {ws.hidden.map((h) => h.path).join(", ")}</div>}
          {ws.kind === "clone" && t.ticket.projectId && t.status !== "running" && (
            <div className="mt-1.5 flex flex-wrap items-center gap-2">
              <Button variant="outline" disabled={!presence || fetchBranch.isPending} onClick={() => fetchBranch.mutate()} describedBy={why.describedBy}>Fetch its branch into the project</Button>
              {fetchBranch.data && (
                <span className={cx("inline-flex items-start gap-1", !fetchBranch.data.flagged.length && "text-subtext")}>
                  {fetchBranch.data.flagged.length > 0 && <Mark tone="warn" />}
                  <span>
                    Fetched <span className="font-mono">{fetchBranch.data.branch}</span> (<span className="font-mono">{fetchBranch.data.commit.slice(0, 10)}</span>); not merged.
                    {fetchBranch.data.flagged.length > 0 && <> It changes files that configure or run things when you use the project: {fetchBranch.data.flagged.join(", ")}. Review them before merging.</>}
                  </span>
                </span>
              )}
            </div>
          )}
        </div>
      )}
      <div className="mt-3 mb-1 font-medium">Assignments</div>
      {d.assignments.length === 0 && <div className="text-xs text-subtext">None yet.</div>}
      {d.assignments.map((a) => {
        const report = d.reports.find((r) => r.assignmentId === a.id);
        return (
          <div key={a.id} className="mb-1.5 text-xs">
            <span className="font-medium">Attempt {a.attempt}</span> · {a.runtime} · {a.status === "ended" ? a.outcome : a.status}{versionName(d.harness, a.harnessVersionId) && ` · on “${versionName(d.harness, a.harnessVersionId)}”`}
            {a.startedAt && <span className="text-subtext"> · started {relativeTime(a.startedAt)}</span>}
            {report && (
              <div className="ms-4 text-subtext">
                {report.source === "agent" ? "The agent reported" : "MROS recorded"}: {report.kind}{report.body.summary ? ` — ${report.body.summary}` : ""}
                {report.body.artifacts?.map((f) => (
                  <div key={f.path} className="font-mono">{f.path} {f.sha256 ? f.sha256.slice(0, 12) : `(${f.missing})`}</div>
                ))}
                {report.body.checks?.map((c, i) => (
                  <div key={i} data-tone={resultTone(c)}>
                    {/* A check's result: a mark before its words (green passed, red failed, amber couldn't run). */}
                    <Marked tone={({ green: "ok", red: "bad", amber: "warn" } as const)[resultTone(c)]} className="text-text">{resultLine(c)}</Marked>
                    {c.putBack && c.putBack.length > 0 && <span className="text-subtext"> (put back first: {c.putBack.join(", ")})</span>}
                    {/* AC-217 (U1.4): the judge model's verdicts, labelled as such. */}
                    {c.kind === "rubric" && (c.items?.length ?? 0) > 0 && <div className="ms-4 text-subtext" data-rubric-label>The judge model's verdicts: a model's judgment, not MROS's verification.</div>}
                    {c.kind === "rubric" && c.items?.map((v, j) => typeof v === "object" && (
                      <div key={j} className="ms-4 text-subtext">{v.passed ? "met" : "unmet"}: “{v.item}”{v.reason ? ` — ${v.reason}` : ""}</div>
                    ))}
                    {c.output && (
                      <details className="text-subtext">
                        <summary>Its output's end</summary>
                        <pre className="whitespace-pre-wrap font-mono">{c.output}</pre>
                      </details>
                    )}
                  </div>
                ))}
                {report.body.mros?.refusedRequests?.map((r) => <div key={r.request}><Marked tone="warn" className="text-text">Request {r.request} refused: {r.refused}</Marked></div>)}
                {report.body.mros?.followUps?.filter((f) => f.refused).map((f) => <div key={f.index}><Marked tone="warn" className="text-text">Follow-up {f.index} refused: {f.refused}</Marked></div>)}
              </div>
            )}
            <DiagnosisView d={diagnoses.data?.assignments.find((x) => x.assignment === a.id)} profiled={!!t.ticket.profileId && !!a.harnessVersionId} whyId={why.describedBy} />
            <Activity assignment={a.id} live={a.status !== "ended"} />
          </div>
        );
      })}
      <div className="mt-3 mb-1 font-medium">History</div>
      {d.history.length > HISTORY_SHOWN && <p className="mt-0 mb-1 text-xs text-subtext" data-capped="history">Its last <span className="font-mono">{HISTORY_SHOWN}</span> statuses of <span className="font-mono">{d.history.length}</span>; Tasks shows them all.</p>}
      {/* Its statuses and its objective's amendments (R1.5), in the order they happened. */}
      {inTimeOrder(history, (h) => h.status.at, d.harness?.amendments ?? []).map((entry) => {
        if (entry.kind === "amendment") {
          const a = entry.item;
          return (
            <div key={a.id} className="flex items-start gap-1 text-xs" data-verified={a.verified ? "yes" : "no"}>
              {!a.verified && <Mark tone="bad" />}
              <span>{amendmentLine(a)} · you, under <span className="font-mono">{a.approval.slice(0, 13)}</span> · <span className="font-mono tabular-nums">{relativeTime(a.at)}</span>{!a.verified && " · changed outside MROS"}</span>
            </div>
          );
        }
        const { status: s, verified } = entry.item;
        return (
          <div key={s.id} className="flex items-start gap-1 text-xs" data-verified={verified ? "yes" : "no"}>
            {!verified && <Mark tone="bad" />}
            <span><StateChip status={s.status} label={ticketStatusLabel(s.status)} /> · {s.reason} · {s.actor} · <span className="font-mono tabular-nums">{relativeTime(s.at)}</span>{!verified && " · changed outside MROS, so it does not count"}</span>
          </div>
        );
      })}
      <InlineError error={error} className="mt-2" />
    </div>
  );
}

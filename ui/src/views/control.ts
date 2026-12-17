// I1.6: the Agent Control Center's summary, in words (docs/I1-PLAN.md § I1.6). Pure, so
// `node --test` checks that each spend figure is `/api/spend`'s own, labelled, and that authorizing
// controls say why they can't act without you.

/** `/api/spend` (I1.2a), the parts the summary shows. */
export interface Spend {
  labels: Record<string, string>;
  total: { calls: number; meteredUsd: number; atReservationUsd: number; providerUsd: number | null; providerCalls: number; inFlight: number };
  byApproval: { id: string; kind: string | null; title: string | null; maxUsd?: number; meteredUsd: number; calls: number }[];
  unattributed: { total: { calls: number; meteredUsd: number }; runIds: string[] };
  reported: { usd: number; assignments: unknown[] };
  modal: { estimatedUsd: number; runs: unknown[]; thisMonthUsd?: number; monthFrom?: string } | null;
}

export interface SpendLine {
  kind: "metered" | "atReservation" | "provider" | "reported" | "estimated" | "unattributed";
  usd: number;
  label: string;
  note: string;
}

/** The spend figures, each `/api/spend`'s own number with its label: never recomputed here. */
export function spendLines(s: Spend): SpendLine[] {
  const out: SpendLine[] = [
    { kind: "metered", usd: s.total.meteredUsd, label: "Metered", note: s.labels.metered },
    { kind: "atReservation", usd: s.total.atReservationUsd, label: "Of it, charged at the reservation", note: s.labels.atReservation },
  ];
  if (s.total.providerUsd !== null) out.push({ kind: "provider", usd: s.total.providerUsd, label: "The providers' own figure", note: s.labels.provider });
  out.push({ kind: "reported", usd: s.reported.usd, label: "Reported by runtimes", note: s.labels.reported });
  if (s.modal) out.push({ kind: "estimated", usd: s.modal.estimatedUsd, label: "Modal, estimated", note: s.labels.estimated });
  out.push({ kind: "unattributed", usd: s.unattributed.total.meteredUsd, label: `Unattributed (${s.unattributed.total.calls} calls)`, note: s.labels.unattributed });
  return out;
}

/** Each card's spend against its ceiling, most spent first: `/api/spend`'s figures. */
export function cardLines(s: Spend): { id: string; title: string; spent: number; max: number | null; share: number | null }[] {
  return s.byApproval.map((c) => ({ id: c.id, title: c.title ?? c.id, spent: c.meteredUsd, max: c.maxUsd ?? null, share: c.maxUsd ? c.meteredUsd / c.maxUsd : null }));
}

export const usd = (x: number) => `$${x.toFixed(x !== 0 && Math.abs(x) < 0.01 ? 4 : 2)}`;

/** Why an authorizing control can't act here, or null when it can (you're at the window). */
export function authorizationReason(presence: string): string | null {
  return presence ? null : "This needs you at the MROS window: approving, denying, pausing or cancelling spends money or changes what runs, so the window's presence secret must be here. Open MROS from the app.";
}

/** What waits on you, in words, each with where to act. U1.4: one blocked ticket opens its inspector,
 *  several open Tasks filtered to blocked (U1.3's note); open stagnation proposals are counted per
 *  profile, each opening its profile's panel (AC-28). */
export function needsYou(n: {
  cards: { id: string; title: string }[];
  blocked: { count: number; first: string | null };
  stoppedPlans: { root: string; title: string }[];
  proposals: { profileId: string; name: string; open: number }[];
  /** After U1: research objectives MROS couldn't read, with its reason. Listed here whatever their project:
   *  one with none shows in no Research pane, where the list's whole failure used to show. */
  unreadable?: { root: string; title: string; reason: string }[];
  /** U2.1: plans continued into R3 that stopped, from each objective's own view: the research list reports a
   *  continued plan as "continued" even when stopped, so `stoppedPlans` never held one. */
  continuedStopped?: { root: string; title: string; stage: string }[];
  /** U2.1: continuations ending within 14 days, or ended (a stopped plan's may be renewed even after):
   *  `days` is whole days left, rounded down, so 0 is less than a day, and negative has ended. */
  expiring?: { root: string; title: string; days: number }[];
}): { label: string; to: string }[] {
  const out = n.cards.map((c) => ({ label: `Card waiting for your decision: ${c.title}`, to: `/activity` }));
  const b = n.blocked;
  if (b.count) out.push({ label: `${b.count} blocked ticket${b.count === 1 ? "" : "s"}`, to: b.count === 1 && b.first ? `/tasks?open=${encodeURIComponent(b.first)}` : "/tasks?status=blocked" });
  for (const p of n.stoppedPlans) out.push({ label: `Research plan stopped for your call: ${p.title}`, to: "/activity" });
  for (const p of n.continuedStopped ?? []) out.push({ label: `Research plan stopped at ${p.stage}, for your call: ${p.title}`, to: `/agents?ticket=${encodeURIComponent(p.root)}` });
  for (const e of n.expiring ?? []) {
    const when = e.days >= 1 ? `ends in ${e.days} day${e.days === 1 ? "" : "s"}` : e.days === 0 ? "ends within a day" : "has ended";
    out.push({ label: `Its continuation ${when}: ask to renew (${e.title})`, to: `/agents?ticket=${encodeURIComponent(e.root)}` });
  }
  for (const u of n.unreadable ?? []) out.push({ label: `MROS couldn't read the research objective “${u.title}”: ${u.reason}`, to: `/agents?ticket=${encodeURIComponent(u.root)}` });
  for (const p of n.proposals) if (p.open) out.push({ label: `${p.open} stagnation proposal${p.open === 1 ? "" : "s"} open: ${p.name}`, to: `/agents?profile=${encodeURIComponent(p.profileId)}` });
  return out;
}

/** U1.4 (docs/U1-4-VIEWS.md §4, its addendum and correction): where a card is applied when that is
 *  on its own page, so a generic list doesn't offer an Approve that would strand it; null when
 *  approving it on the list is its whole action. */
export function appliedElsewhere(a: { kind: string; subject?: unknown }): { words: string; to: string | null } | null {
  const s = (a.subject ?? {}) as Record<string, unknown>;
  const profile = typeof s.profile === "string" ? `/agents?profile=${encodeURIComponent(s.profile)}` : null;
  switch (a.kind) {
    case "harness-adoption":
      return { words: "Approve and adopt it on its profile", to: profile };
    case "harness-rollback":
      return { words: "Approve and roll back on its profile", to: profile };
    case "research-choice":
      return { words: "Choose its question in its research view", to: typeof s.objective === "string" ? `/agents?ticket=${encodeURIComponent(s.objective)}` : null };
    case "agent-turn":
      return { words: "Approved only in the chat that asked for it, as it sends the turn", to: null };
    default:
      return null;
  }
}

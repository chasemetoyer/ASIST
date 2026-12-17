// U2.4 (docs/U2-4-PROVIDERS-AND-SPENDING.md §2): Providers & Spending's words and groups, pure, so `node --test`
// checks them: the page's line of state, the approvals in four groups, a provider card's first line, and whether
// a card needs you (so it opens by itself). Nothing here reads anything; every figure is an existing read's own.
import type { Approval, Provider } from "../api.ts";

/** The approvals as the page shows them: waiting and approved (not yet used) in view; used, and denied or
 *  expired, each under its count. */
export function approvalGroups<A extends Pick<Approval, "status">>(approvals: A[]): { waiting: A[]; approved: A[]; used: A[]; declined: A[] } {
  return {
    waiting: approvals.filter((a) => a.status === "pending"),
    approved: approvals.filter((a) => a.status === "approved"),
    used: approvals.filter((a) => a.status === "consumed"),
    declined: approvals.filter((a) => !["pending", "approved", "consumed"].includes(a.status)),
  };
}

/** Whether a provider's card needs you, so it opens by itself: a key missing, or its last check failed. */
export function providerNeedsYou(p: Pick<Provider, "credentials" | "lastCheck">): boolean {
  return !p.credentials.every((c) => c.stored) || (p.lastCheck !== null && !p.lastCheck.ok);
}

const cap = (s: string) => s.charAt(0).toUpperCase() + s.slice(1);

/** A provider card's first line: its keys, its last check and when, and for a model API its models and what MROS
 *  spent through it (estimated from usage, as its credit block says). */
export function providerLine(p: Pick<Provider, "kind" | "credentials" | "lastCheck" | "models" | "spentThroughMros">, ago: (at: number) => string, usd: (n: number) => string): string {
  const n = p.credentials.length;
  const stored = p.credentials.filter((c) => c.stored).length;
  const keys = n === 0 ? "no key needed" : stored === n ? (n === 1 ? "its key stored" : `its ${n} keys stored`) : n === 1 ? "its key missing" : `${n - stored} of its ${n} keys missing`;
  const check = p.lastCheck ? `its last check ${p.lastCheck.ok ? "passed" : "failed"}, ${ago(p.lastCheck.checkedAt)}` : "not checked yet";
  const parts = [keys, check];
  if (p.kind === "model-api") parts.push(`${p.models.length} model${p.models.length === 1 ? "" : "s"}`, `${usd(p.spentThroughMros)} spent through MROS (estimated)`);
  return cap(parts.join(" · "));
}

/** The page's line of state: the cards waiting, the providers' keys and last checks, the ledger's estimate. */
export function providersStateLine(p: { waiting: number; providers: Pick<Provider, "credentials" | "lastCheck">[]; estimatedUsd: number }, usd: (n: number) => string): string {
  const waiting = p.waiting === 0 ? "No card waits for your decision." : `${p.waiting} card${p.waiting === 1 ? " waits" : "s wait"} for your decision.`;
  const n = p.providers.length;
  const stored = p.providers.filter((x) => x.credentials.every((c) => c.stored)).length;
  const passed = p.providers.filter((x) => x.lastCheck?.ok).length;
  const keys = n === 0 ? "" : ` ${stored} of ${n} providers have their keys stored; ${passed} passed their last check.`;
  return `${waiting}${keys} ${usd(p.estimatedUsd)} estimated in the usage ledger.`;
}

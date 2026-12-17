// U2.4: Providers & Spending (docs/U2-4-PROVIDERS-AND-SPENDING.md §2), checked without a browser: the approvals'
// four groups, a provider card's first line and when it opens by itself, and the page's line of state.
import { test } from "node:test";
import assert from "node:assert/strict";
import { approvalGroups, providerLine, providerNeedsYou, providersStateLine } from "../src/views/providers.ts";

const usd = (n: number) => `$${n.toFixed(2)}`;
const ago = () => "2h ago";
const provider = (stored: (boolean | null)[], check: { ok: boolean } | null, models = 3, kind: "model-api" | "compute" = "model-api") => ({
  kind, credentials: stored.map((s, i) => ({ name: `k${i}`, stored: s })), lastCheck: check ? { provider: "p", checkedAt: 0, ok: check.ok, costUsd: 0 } : null,
  models: Array(models).fill({}), spentThroughMros: 29.07,
});

test("the approvals in four groups: waiting and approved in view, used, and denied or expired, each once", () => {
  const a = (status: string) => ({ status });
  const all = [a("pending"), a("approved"), ...Array.from({ length: 53 }, () => a("consumed")), ...Array.from({ length: 7 }, () => a("denied")), a("expired"), a("expired")];
  const g = approvalGroups(all);
  assert.deepEqual([g.waiting.length, g.approved.length, g.used.length, g.declined.length], [1, 1, 53, 9]);
  assert.equal(g.waiting.length + g.approved.length + g.used.length + g.declined.length, all.length);
});

test("a card opens by itself when it needs you: a key missing, or its last check failed", () => {
  assert.equal(providerNeedsYou(provider([true], { ok: true })), false);
  assert.equal(providerNeedsYou(provider([true], null)), false);
  assert.equal(providerNeedsYou(provider([false], { ok: true })), true);
  assert.equal(providerNeedsYou(provider([null], null)), true);
  assert.equal(providerNeedsYou(provider([true], { ok: false })), true);
});

test("a card's first line: its keys, its last check and when, its models and what MROS spent through it", () => {
  assert.equal(providerLine(provider([true], { ok: true }), ago, usd), "Its key stored · its last check passed, 2h ago · 3 models · $29.07 spent through MROS (estimated)");
  assert.equal(providerLine(provider([true, false], { ok: false }, 1), ago, usd), "1 of its 2 keys missing · its last check failed, 2h ago · 1 model · $29.07 spent through MROS (estimated)");
  assert.equal(providerLine(provider([true], null, 0, "compute"), ago, usd), "Its key stored · not checked yet");
});

test("the page's line of state: the cards waiting, the providers' keys and checks, the ledger's estimate, labelled", () => {
  assert.equal(providersStateLine({ waiting: 0, providers: [provider([true], { ok: true }), provider([true], { ok: true }), provider([true], { ok: false })], estimatedUsd: 79.9 }, usd),
    "No card waits for your decision. 3 of 3 providers have their keys stored; 2 passed their last check. $79.90 estimated in the usage ledger.");
  assert.equal(providersStateLine({ waiting: 2, providers: [], estimatedUsd: 0 }, usd), "2 cards wait for your decision. $0.00 estimated in the usage ledger.");
});

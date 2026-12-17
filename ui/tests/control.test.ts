// I1.6: the Agent Control Center's summary (docs/I1-PLAN.md § I1.6; I1-C1, I1-C2).
import { test } from "node:test";
import assert from "node:assert/strict";
import { appliedElsewhere, authorizationReason, cardLines, needsYou, spendLines, usd, type Spend } from "../src/views/control.ts";

const spend = (more: Partial<Spend> = {}): Spend => ({
  labels: { metered: "m", atReservation: "r", provider: "p", reported: "rep", estimated: "est", unattributed: "un" },
  total: { calls: 7, meteredUsd: 1.2345, atReservationUsd: 0.5, providerUsd: 1.1, providerCalls: 3, inFlight: 0 },
  byApproval: [{ id: "appr_1", kind: "research-objective", title: "Start it", maxUsd: 5, meteredUsd: 1.2, calls: 6 }, { id: "appr_2", kind: null, title: null, meteredUsd: 0.0345, calls: 1 }],
  unattributed: { total: { calls: 1, meteredUsd: 0.01 }, runIds: ["x"] },
  reported: { usd: 9.75, assignments: [] },
  modal: { estimatedUsd: 0.42, runs: [] },
  ...more,
});

test("each spend figure is /api/spend's own number, with its label", () => {
  const lines = spendLines(spend());
  const by = Object.fromEntries(lines.map((l) => [l.kind, l]));
  assert.equal(by.metered.usd, 1.2345);
  assert.equal(by.atReservation.usd, 0.5);
  assert.equal(by.provider.usd, 1.1);
  assert.equal(by.reported.usd, 9.75);
  assert.equal(by.estimated.usd, 0.42);
  assert.equal(by.unattributed.usd, 0.01);
  assert.equal(by.unattributed.label, "Unattributed (1 calls)");
  assert.ok(lines.every((l) => l.note.length > 0), "each labelled");
  const bare = spendLines(spend({ total: { ...spend().total, providerUsd: null }, modal: null }));
  assert.ok(!bare.some((l) => l.kind === "provider" || l.kind === "estimated"), "a figure MROS doesn't have isn't shown as zero");
});

test("each card's spend against its ceiling", () => {
  assert.deepEqual(cardLines(spend())[0], { id: "appr_1", title: "Start it", spent: 1.2, max: 5, share: 0.24 });
  assert.deepEqual(cardLines(spend())[1], { id: "appr_2", title: "appr_2", spent: 0.0345, max: null, share: null });
  assert.equal(usd(0.0345), "$0.03");
  assert.equal(usd(0.0045), "$0.0045", "under a cent, four places");
  assert.equal(usd(12), "$12.00");
});

test("an authorizing control says why it can't act without you", () => {
  assert.equal(authorizationReason("abc"), null);
  assert.match(authorizationReason("") ?? "", /needs you at the MROS window/);
});

test("what needs you, each with where to act", () => {
  const items = needsYou({ cards: [{ id: "appr_1", title: "Start it" }], blocked: { count: 2, first: "tk_a" }, stoppedPlans: [{ root: "tk_r", title: "Question 4" }], proposals: [] });
  assert.deepEqual(items.map((i) => i.label), ["Card waiting for your decision: Start it", "2 blocked tickets", "Research plan stopped for your call: Question 4"]);
  // U1.4: several blocked tickets open Tasks filtered to blocked; one opens its inspector.
  assert.equal(items[1].to, "/tasks?status=blocked");
  const one = needsYou({ cards: [], blocked: { count: 1, first: "tk_a" }, stoppedPlans: [], proposals: [] });
  assert.deepEqual(one, [{ label: "1 blocked ticket", to: "/tasks?open=tk_a" }]);
  assert.deepEqual(needsYou({ cards: [], blocked: { count: 0, first: null }, stoppedPlans: [], proposals: [] }), []);
});

test("after U1: a research objective MROS couldn't read waits on you, with MROS's reason, whatever its project", () => {
  const reason = "mandate md_x does not verify: it was changed outside MROS";
  const items = needsYou({ cards: [], blocked: { count: 0, first: null }, stoppedPlans: [], proposals: [], unreadable: [{ root: "tk_u", title: "R3", reason }] });
  assert.deepEqual(items, [{ label: `MROS couldn't read the research objective “R3”: ${reason}`, to: "/agents?ticket=tk_u" }]);
});

test("AC-28: open stagnation proposals, counted per profile, each to its profile's panel", () => {
  const items = needsYou({ cards: [], blocked: { count: 0, first: null }, stoppedPlans: [], proposals: [{ profileId: "research-critic", name: "Research Critic", open: 2 }, { profileId: "novelty-analyst", name: "Novelty Analyst", open: 0 }, { profileId: "scout", name: "Scout", open: 1 }] });
  assert.deepEqual(items, [
    { label: "2 stagnation proposals open: Research Critic", to: "/agents?profile=research-critic" },
    { label: "1 stagnation proposal open: Scout", to: "/agents?profile=scout" },
  ]);
});

test("U1.4: a card applied on its own page says where, and is never a plain Approve on a list", () => {
  assert.deepEqual(appliedElsewhere({ kind: "harness-adoption", subject: { profile: "research-critic", version: "hv_1" } }), { words: "Approve and adopt it on its profile", to: "/agents?profile=research-critic" });
  assert.deepEqual(appliedElsewhere({ kind: "harness-rollback", subject: { profile: "scout" } }), { words: "Approve and roll back on its profile", to: "/agents?profile=scout" });
  assert.deepEqual(appliedElsewhere({ kind: "research-choice", subject: { objective: "tk_r" } }), { words: "Choose its question in its research view", to: "/agents?ticket=tk_r" });
  assert.deepEqual(appliedElsewhere({ kind: "agent-turn", subject: { profile: "scout" } }), { words: "Approved only in the chat that asked for it, as it sends the turn", to: null });
  for (const kind of ["compat-test", "ticket-followup", "mandate-extension", "objective-amendment", "research-objective", "modal-run"]) assert.equal(appliedElsewhere({ kind, subject: {} }), null, kind);
});

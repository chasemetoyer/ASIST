import { test } from "node:test";
import assert from "node:assert/strict";
import { activityLine, activitySummary, allowanceLine, extensionLine, type ActivityItem } from "../src/literature.ts";

const clock = (ms: number) => `t${ms}`;

test("R2.10: OpenAlex's allowance in words, and never the key", () => {
  const v = { keySet: true, allowance: { remainingUsd: 0.97, limitUsd: 1, prepaidUsd: 5, resetsAt: 900, seenAt: 1 }, stop: null };
  assert.equal(allowanceLine(v, 0, clock), "Your key is stored · $0.97 of today's $1.00 left · $5.00 prepaid · resets at t900");
  assert.equal(allowanceLine({ keySet: false, allowance: null, stop: null }, 0, clock), "No key: OpenAlex's small keyless allowance · not checked yet");
  const spent = { keySet: false, allowance: { remainingUsd: 0, limitUsd: 0.1, prepaidUsd: 0, resetsAt: 900, seenAt: 1 }, stop: { kind: "spent" as const, until: 900 } };
  assert.ok(allowanceLine(spent, 10, clock).includes("spent until t900: MROS sends it no searches or lists until then"));
  assert.ok(!allowanceLine(spent, 901, clock).includes("spent until"), "past its reset");
  const paced = { ...v, stop: { kind: "paced" as const, until: 300 } };
  assert.ok(allowanceLine(paced, 10, clock).includes("OpenAlex asked MROS to wait until t300, with money left"));
  assert.ok(!allowanceLine(paced, 10, clock).includes("spent"), "a pace is never called spent");
});

test("R2.10: a mandate's extension says what it added, and when it can't be trusted", () => {
  const e = { id: "mx_1", addEffects: ["literature:alphaxiv"], literatureQueries: 1000, approval: "appr_1", at: 1, verified: true };
  assert.equal(extensionLine(e), "Extended at your approval: its agents may also query alphaXiv; up to 1000 literature queries in all");
  assert.equal(extensionLine({ ...e, addEffects: [], verified: false }), "Extended at your approval: up to 1000 literature queries in all. Changed outside MROS, so nothing runs under it");
});

test("R2.10: an agent's requests in words, and why one failed", () => {
  const ok: ActivityItem = { seq: 1, at: 1, what: "search", detail: "OpenAlex: “noisy TV” · 2 found", status: 200, ok: true, why: null };
  const failed: ActivityItem = { seq: 2, at: 2, what: "citations", detail: "the works citing arxiv:1808.04355", status: 503, ok: false, why: "OpenAlex's allowance for MROS is spent for today" };
  assert.equal(activityLine(ok), "OpenAlex: “noisy TV” · 2 found");
  assert.equal(activityLine(failed), "the works citing arxiv:1808.04355 — failed (503): OpenAlex's allowance for MROS is spent for today");
  assert.equal(activitySummary([ok, failed]), "2 requests, 1 failed");
  assert.equal(activitySummary([ok]), "1 request");
});

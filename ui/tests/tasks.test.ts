// I1.5: the Task Explorer's view model (docs/I1-PLAN.md § I1.5).
import { test } from "node:test";
import assert from "node:assert/strict";
import { actorWords, listQuery, OMITTED, proposerWords, SECTIONS, titleReported, treeRows, whyLines, type TicketRow } from "../src/views/tasks.ts";

const row = (id: string, parentId: string | null, createdAt: number, more: Partial<TicketRow> = {}): TicketRow => ({
  ticket: { id, parentId, rootId: "tk_r", depth: parentId ? 1 : 0, title: id, objective: "o", profileId: null, runtime: "script", proposedBy: "you", createdAt },
  verified: true, status: "done", reason: null, statusAt: null, dependsOn: [], ...more,
});

test("who created a ticket, and who wrote a status's reason", () => {
  assert.equal(proposerWords("you"), "You");
  assert.equal(proposerWords("as_123"), "An agent's follow-up (proposed by turn as_123)");
  assert.equal(proposerWords("plan"), "MROS's research plan");
  assert.equal(actorWords("agent"), "the agent");
  assert.equal(actorWords("engine"), "MROS's engine");
});

test("a ticket's why: newest first, the agent's reasons marked, a changed row's author unknown", () => {
  const lines = whyLines([
    { status: { status: "queued", reason: "approved", actor: "you", at: 1 }, verified: true },
    { status: { status: "blocked", reason: "no data", actor: "agent", at: 3 }, verified: true },
    { status: { status: "running", reason: "started", actor: "engine", at: 2 }, verified: false },
  ]);
  assert.deepEqual(lines.map((l) => l.status), ["blocked", "running", "queued"]);
  assert.ok(lines[0].reported && lines[0].by === "the agent");
  assert.ok(lines[1].changed && lines[1].by.startsWith("unknown") && !lines[1].reported);
});

test("an objective's tree: children after their parent, by when they were made", () => {
  const rows = treeRows([row("c2", "r", 3), row("r", null, 1), row("c1", "r", 2), row("g1", "c1", 4)]);
  assert.deepEqual(rows.map((r) => `${r.row.ticket.id}@${r.depth}`), ["r@0", "c1@1", "g1@2", "c2@1"]);
});

test("an agent's title is marked; the list's filters as the API takes them", () => {
  assert.equal(titleReported(row("x", null, 0, { facts: { origin: "mros", fields: { title: { origin: "agent" } }, verification: [], standing: "settled", authorization: null, filters: [] } })), true);
  assert.equal(titleReported(row("x", null, 0)), false);
  assert.deepEqual(listQuery({ status: "blocked", profile: "", objective: " tk_1 ", runtime: "", q: "", since: "", until: "", sort: "updated" }), { status: "blocked", objective: "tk_1", sort: "updated" });
});

test("every section of the detail has a title, and none is left out silently", () => {
  const keys = SECTIONS.map((s) => s.key);
  assert.equal(new Set(keys).size, keys.length);
  for (const k of Object.keys(OMITTED)) assert.ok(!keys.includes(k), `${k} is both shown and omitted`);
});

// I1.3b: the page's data layer (docs/I1-PLAN.md § I1.3).
import { test } from "node:test";
import assert from "node:assert/strict";
import { readdirSync, readFileSync, statSync } from "node:fs";
import { join } from "node:path";
import { CATCH_UP_PAGE, keysFor, keysForMessage, planCatchUp, type Key, type LogEvent } from "../src/data/catchup.ts";
import { FAMILIES } from "../src/data/families.ts";
import { capLog, windowOf } from "../src/data/virtual.ts";
import { staleLabel } from "../src/data/stale.ts";

const has = (keys: readonly (readonly unknown[])[], key: unknown[]) => keys.some((k) => JSON.stringify(k) === JSON.stringify(key));

test("each event names the queries it changes, narrowly", () => {
  const e = (kind: string, more: Partial<LogEvent> = {}): LogEvent => ({ seq: 1, kind, ...more });
  const status = keysFor(e("ticket-status", { ticketId: "tk_1" }));
  assert.ok(has(status, ["event-log"]) && has(status, ["tickets"]) && has(status, ["ticket", "tk_1"]), JSON.stringify(status));
  assert.ok(!has(status, ["ticket"]), "one ticket, never every ticket");
  const recorded = keysFor(e("research-recorded", { correlationId: "tk_root" }));
  assert.ok(has(recorded, ["research", "tk_root"]) && has(recorded, ["research-memory"]) && has(recorded, ["experiments-all"]));
  assert.ok(has(keysFor(e("sweep-results", { runId: "run_1" })), ["sweep", "run_1"]));
  assert.ok(has(keysFor(e("harness-adopt", { harnessVersionId: "hv_1" })), ["harness-evidence", "hv_1"]));
  assert.ok(has(keysFor(e("budget-refused")), ["spend"]));
  assert.ok(has(keysFor(e("approval-approved", { approvalId: "appr_1" })), ["approvals"]));
  assert.ok(has(keysFor(e("tool-started", { assignmentId: "as_1" })), ["activity", "as_1"]));
  assert.deepEqual(keysFor(e("mros-started")), [["event-log"]]);
});

test("where an event names its entity, only that entity's queries; else its family (I1-D1)", () => {
  const e = (kind: string, more: Partial<LogEvent> = {}): LogEvent => ({ seq: 1, kind, ...more });
  const of = (keys: Key[], family: string) => keys.filter((k) => k[0] === family);
  // A key invalidates every query it prefixes, so a family's bare key beside an entity's is never narrow.
  assert.deepEqual(of(keysFor(e("research-recorded", { correlationId: "tk_root" })), "research"), [["research", "tk_root"]]);
  assert.deepEqual(of(keysFor(e("assignment-ended", { assignmentId: "as_1", ticketId: "tk_1" })), "diagnoses"), [["diagnoses", "tk_1"]]);
  assert.deepEqual(of(keysFor(e("quality-recorded", { harnessVersionId: "hv_1", correlationId: "tk_root" })), "harness-evidence"), [["harness-evidence", "hv_1"]]);
  assert.deepEqual(of(keysFor(e("stagnation-proposed", { harnessVersionId: "hv_1" })), "harness-evidence"), [["harness-evidence", "hv_1"]]);
  assert.deepEqual(of(keysFor(e("harness-adopt", { harnessVersionId: "hv_1", payload: { profile: "p1" } })), "profile"), [["profile", "p1"]]);
  assert.deepEqual(of(keysFor(e("improvement-cancelled", { correlationId: "imp_1" })), "improvement"), [["improvement", "imp_1"]]);
  // An event that doesn't name its entity: the family, the only correct choice.
  assert.deepEqual(of(keysFor(e("research-recorded")), "research"), [["research"]]);
  assert.deepEqual(of(keysFor(e("harness-adopt", { harnessVersionId: "hv_1" })), "profile"), [["profile"]]);
});

test("a live message, likewise (I1-D1)", () => {
  assert.deepEqual(keysForMessage("ticket", { id: "tk_1" }), [["tickets"], ["ticket", "tk_1"], ["engine"]]);
  assert.deepEqual(keysForMessage("improvement", { id: "imp_1" }), [["improvements"], ["improvement", "imp_1"]]);
  const hv = keysForMessage("harness-version", { profile: "p1" });
  assert.ok(hv.some((k) => k[0] === "profile" && k[1] === "p1") && !hv.some((k) => k.length === 1 && k[0] === "profile"), JSON.stringify(hv));
  assert.ok(keysForMessage("harness-version", { version: "hv_1" }).some((k) => k[0] === "harness-version" && k[1] === "hv_1"));
  assert.ok(!keysForMessage("notice", { reason: "stalled", proposal: "sp_1" }).some((k) => k[0] === "ticket"), "a notice about a proposal changes no ticket");
  assert.deepEqual(keysForMessage("notice", { ticketId: "tk_2", reason: "x" }), [["tickets"], ["ticket", "tk_2"], ["engine"]]);
  assert.deepEqual(keysForMessage("something-else", {}), []);
});

test("a catch-up invalidates each key once, and refetches everything past a page or after a restart", () => {
  const events: LogEvent[] = [
    { seq: 11, kind: "ticket-status", ticketId: "tk_1" },
    { seq: 12, kind: "ticket-status", ticketId: "tk_1" },
    { seq: 13, kind: "research-judged", correlationId: "tk_r" },
  ];
  const plan = planCatchUp(10, events);
  assert.equal(plan.resync, false);
  assert.equal(plan.newest, 13);
  const ids = plan.keys.map((k) => JSON.stringify(k));
  assert.equal(ids.length, new Set(ids).size, "each key once");
  assert.ok(ids.includes(JSON.stringify(["ticket", "tk_1"])) && ids.includes(JSON.stringify(["research", "tk_r"])));
  const full = Array.from({ length: CATCH_UP_PAGE }, (_, i) => ({ seq: 100 + i, kind: "agent-message" }));
  assert.deepEqual(planCatchUp(99, full), { resync: true, keys: [], newest: 100 + CATCH_UP_PAGE - 1 });
  assert.equal(planCatchUp(10, [{ seq: 11, kind: "mros-started" }]).resync, true, "MROS restarted: anything may have changed");
  assert.deepEqual(planCatchUp(10, []), { resync: false, keys: [], newest: 10 }, "nothing missed");
});

test("a virtualized list renders the rows in view and a few more", () => {
  assert.deepEqual(windowOf(0, 300, 30, 1000, 2), { start: 0, end: 12, before: 0, after: 988 * 30 });
  const w = windowOf(3000, 300, 30, 1000, 2);
  assert.deepEqual([w.start, w.end, w.before], [98, 112, 98 * 30]);
  assert.equal(w.before + (w.end - w.start) * 30 + w.after, 1000 * 30, "the list keeps its full height");
  assert.deepEqual(windowOf(0, 300, 30, 0), { start: 0, end: 0, before: 0, after: 0 });
  const tail = windowOf(29_900, 300, 30, 1000, 2);
  assert.equal(tail.end, 1000);
});

test("a run log keeps its newest part, cut at a line", () => {
  assert.deepEqual(capLog("short", 0, 100), { text: "short", startsAt: 0 });
  const log = "line one\nline two\nline three\n";
  const c = capLog(log, 0, 15);
  assert.ok(c.text.length <= 15 + 10 && c.text.startsWith("line ") && log.endsWith(c.text), JSON.stringify(c));
  assert.equal(log.slice(c.startsAt), c.text, "it says where what it kept begins");
});

test("stale since: when, and how long ago", () => {
  const label = staleLabel(Date.now() - 90_000);
  assert.ok(label.startsWith("Stale since ") && label.includes("2 min ago"), label);
});

/** Every `queryKey: ["family"` in ui/src. */
function families(): Set<string> {
  const out = new Set<string>();
  const walk = (dir: string) => {
    for (const name of readdirSync(dir)) {
      const p = join(dir, name);
      if (statSync(p).isDirectory()) walk(p);
      else if (/\.tsx?$/.test(name)) for (const m of readFileSync(p, "utf8").matchAll(/queryKey: \["([a-z0-9-]+)"/g)) out.add(m[1]);
    }
  };
  walk(new URL("../src", import.meta.url).pathname);
  return out;
}

test("every query family is listed with what keeps it current", () => {
  const found = families();
  const missing = [...found].filter((f) => !(f in FAMILIES));
  assert.deepEqual(missing, [], "a query family with no entry in data/families.ts");
  const catchup = readFileSync(new URL("../src/data/catchup.ts", import.meta.url), "utf8");
  const events = readFileSync(new URL("../src/events.ts", import.meta.url), "utf8");
  // The log's map is `keysFor`; the stream's, `keysForMessage` (and what events.ts still names itself).
  const at = catchup.indexOf("export function keysForMessage");
  const [logMap, messageMap] = [catchup.slice(0, at), catchup.slice(at)];
  const names = (text: string, family: string) => text.includes(`["${family}"`) || text.includes(`one("${family}"`);
  for (const [family, kept] of Object.entries(FAMILIES)) {
    if (kept.includes("log")) assert.ok(names(logMap, family), `${family}: listed as kept by the log, but no event names it`);
    if (kept.includes("stream")) assert.ok(names(messageMap, family) || events.includes(`["${family}"`), `${family}: listed as kept by the stream, but no message names it`);
  }
});

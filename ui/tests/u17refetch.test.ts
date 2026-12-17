// U1.7, batch 2's checks (docs/U1-7-PERFORMANCE.md §3.2, §3.3): the shared queue that fetches each query once
// for one change, and a draft's event naming its profile's drafts.
import { test, mock } from "node:test";
import assert from "node:assert/strict";
import { flushQueue, narrowest, MESSAGE_WAIT } from "../src/data/flush.ts";
import { keysFor, type Key, type LogEvent } from "../src/data/catchup.ts";

test("each key once, and none that another of them already covers", () => {
  assert.deepEqual(narrowest([["tickets"], ["ticket", "tk_1"], ["tickets"], ["tickets", "all", { status: "blocked" }]]), [["tickets"], ["ticket", "tk_1"]]);
  assert.deepEqual(narrowest([["improvement", "imp_1"], ["improvement"]]), [["improvement"]]);
  assert.deepEqual(narrowest([["ticket", "tk_1"], ["ticket", "tk_2"]]), [["ticket", "tk_1"], ["ticket", "tk_2"]]);
  // The empty key covers everything: a catch-up that found too much refetches all, once.
  assert.deepEqual(narrowest([["tickets"], [], ["engine"]]), [[]]);
  assert.deepEqual(narrowest([]), []);
});

test("a message and the catch-up for the same change: flushed once, when the catch-up ends; a message no catch-up follows, after a short wait", () => {
  mock.timers.enable({ apis: ["setTimeout"] });
  try {
    const flushed: Key[][] = [];
    const q = flushQueue((keys) => flushed.push(keys));
    // The stream's message, then the ring's catch-up.
    q.add([["tickets"], ["ticket", "tk_1"], ["engine"]]);
    q.begin();
    mock.timers.tick(MESSAGE_WAIT + 50); // the wait runs out while the catch-up reads the log: it waits for it
    assert.deepEqual(flushed, []);
    q.end([["event-log"], ["tickets"], ["engine"], ["notices"], ["ticket", "tk_1"]]);
    assert.deepEqual(flushed, [[["tickets"], ["ticket", "tk_1"], ["engine"], ["event-log"], ["notices"]]]);
    // A message alone: after the wait, once.
    q.add([["chats"]]);
    q.add([["chats"], ["projects"]]);
    mock.timers.tick(MESSAGE_WAIT - 1);
    assert.equal(flushed.length, 1);
    mock.timers.tick(1);
    assert.deepEqual(flushed[1], [["chats"], ["projects"]]);
    // A catch-up alone flushes its own keys, and a failed one still lets the queue go.
    q.begin();
    q.end([["approvals"]]);
    assert.deepEqual(flushed[2], [["approvals"]]);
    q.add([["settings"]]);
    q.begin();
    q.end([]);
    assert.deepEqual(flushed[3], [["settings"]]);
    // Nothing queued, nothing flushed.
    q.begin();
    q.end([]);
    mock.timers.tick(MESSAGE_WAIT * 2);
    assert.equal(flushed.length, 4);
  } finally {
    mock.timers.reset();
  }
});

test("a draft's event names its profile's drafts (no timer for them now); without a profile, every profile's", () => {
  const e = (more: Partial<LogEvent>): LogEvent => ({ seq: 1, kind: "improvement-drafted", ...more });
  const has = (keys: Key[], key: Key) => keys.some((k) => JSON.stringify(k) === JSON.stringify(key));
  assert.ok(has(keysFor(e({ payload: { profile: "novelty-analyst" } })), ["drafts", "novelty-analyst"]));
  assert.ok(!has(keysFor(e({ payload: { profile: "novelty-analyst" } })), ["drafts"]));
  assert.ok(has(keysFor(e({ payload: {} })), ["drafts"]));
  assert.ok(has(keysFor(e({})), ["drafts"]));
});

// U1.6, batch 3's checks (docs/U1-6-CUSTOMIZATION.md §5): each explorer's filters and a table's columns,
// read back from the layout state: the defaults, values a view can't take, dates kept as chosen, and at
// least one column always shown.
import { test } from "node:test";
import assert from "node:assert/strict";
import { isDateTime, isFiltered, readFilters, readShownColumns, type FilterRules } from "../src/shell/viewPrefs.ts";

// Shaped like Tasks' and Activity's filters: text, a list, dates, on and off, and a sort.
const NONE = { status: "", q: "", since: "", needsYou: false, sort: "created" };
const RULES: FilterRules<typeof NONE> = { status: ["", "blocked", "done"], q: "text", since: "date", needsYou: "flag", sort: ["created", "updated"] };

test("a view's saved filters: each kept only if the view can take it, anything else its default", () => {
  for (const raw of [undefined, null, "blocked", 3, true, [], [{ status: "blocked" }]]) assert.deepEqual(readFilters(raw, NONE, RULES), NONE, JSON.stringify(raw));
  const all = { status: "blocked", q: " data ", since: "2026-11-01T08:15", needsYou: true, sort: "updated" };
  assert.deepEqual(readFilters(all, NONE, RULES), all);
  // One of a list, or its default.
  assert.deepEqual(readFilters({ status: "nope", sort: "random" }, NONE, RULES), NONE);
  // Text is any text; a list's value, a date and a flag must be of their kind.
  assert.deepEqual(readFilters({ status: 1, q: 7, since: 5, needsYou: "yes" }, NONE, RULES), NONE);
  assert.deepEqual(readFilters({ needsYou: false, q: "" }, NONE, RULES), NONE);
  // Keys the view doesn't have are dropped, and nothing is read from up the prototype.
  assert.deepEqual(readFilters({ extra: "x", status: "done" }, NONE, RULES), { ...NONE, status: "done" });
  assert.deepEqual(readFilters(Object.create({ status: "blocked", needsYou: true }), NONE, RULES), NONE);
});

test("a date is kept as the date and time you chose, and only a real one", () => {
  for (const ok of ["2026-11-01T08:15", "2026-11-01T08:15:30", "2026-02-28T23:59", "2026-11-01T08:15:30.250"]) {
    assert.equal(isDateTime(ok), true, ok);
    assert.equal(readFilters({ since: ok }, NONE, RULES).since, ok, ok);
  }
  for (const bad of ["2026-11-01", "last 7 days", "2026-13-01T08:15", "2026-11-01T25:00", "2026-11-01 08:15", "1730448900000", "2026-11-01T08:15Z"]) {
    assert.equal(isDateTime(bad), false, bad);
    assert.equal(readFilters({ since: bad }, NONE, RULES).since, "", bad);
  }
  assert.equal(readFilters({ since: "" }, NONE, RULES).since, "");
});

test("filtered: any filter not at its default, text as it's searched (trimmed); what filters nothing doesn't count", () => {
  assert.equal(isFiltered(NONE, NONE), false);
  assert.equal(isFiltered({ ...NONE, q: "   " }, NONE), false);
  assert.equal(isFiltered({ ...NONE, q: "data" }, NONE), true);
  assert.equal(isFiltered({ ...NONE, status: "blocked" }, NONE), true);
  assert.equal(isFiltered({ ...NONE, since: "2026-11-01T08:15" }, NONE), true);
  assert.equal(isFiltered({ ...NONE, needsYou: true }, NONE), true);
  // Tasks' sort is kept with its filters, but filters nothing.
  assert.equal(isFiltered({ ...NONE, sort: "updated" }, NONE), true);
  assert.equal(isFiltered({ ...NONE, sort: "updated" }, NONE, ["sort"]), false);
  assert.equal(isFiltered({ ...NONE, sort: "updated", status: "done" }, NONE, ["sort"]), true);
});

test("a table's columns as you chose them: the ones that still exist, in the table's order; none of them, the table's own", () => {
  const ids = ["when", "model", "role", "status"];
  for (const raw of [undefined, null, "model", {}, [], ["gone"], [3, null, {}]]) assert.equal(readShownColumns(raw, ids), null, JSON.stringify(raw));
  assert.deepEqual(readShownColumns(["status", "when"], ids), ["when", "status"]);
  assert.deepEqual(readShownColumns(["model", "gone", "model", 4], ids), ["model"]);
  assert.deepEqual(readShownColumns(ids, ids), ids);
});

test("a read of your layout carries every save it may have missed (sent after it, or not yet answered when it was sent), and no save answered before it was sent", async () => {
  const { api } = await import("../src/api.ts");
  // A stand-in for MROS: each request waits until the test answers it.
  const waiting: { method: string; answer: (body: unknown) => void }[] = [];
  const real = globalThis.fetch;
  globalThis.fetch = ((_path: string, init: { method: string }) =>
    new Promise<Response>((resolve) => waiting.push({ method: init.method, answer: (body) => resolve(new Response(JSON.stringify(body), { status: 200 })) }))) as unknown as typeof fetch;
  const settle = () => new Promise((done) => setTimeout(done, 0));
  // The oldest request of that method waiting, or the newest.
  const answer = async (method: string, body: unknown, newest = false) => {
    await settle();
    const i = newest ? waiting.findLastIndex((w) => w.method === method) : waiting.findIndex((w) => w.method === method);
    assert.ok(i >= 0, `no ${method} waiting`);
    waiting.splice(i, 1)[0].answer(body);
    await settle();
  };
  try {
    // Sent after the read, which MROS answers from before it: carried.
    const first = api.uiState();
    const linked = api.saveUiState({ "filters:tasks": { status: "done" } });
    await answer("GET", { "filters:tasks": { status: "blocked" }, railWidth: 300 });
    assert.deepEqual(await first, { "filters:tasks": { status: "done" }, railWidth: 300 });
    await answer("PUT", {});
    await linked;
    // Answered before the read was sent: the read is MROS's (another window may have changed it since).
    const second = api.uiState();
    await answer("GET", { "filters:tasks": { status: "queued" } });
    assert.deepEqual(await second, { "filters:tasks": { status: "queued" } });
    // In flight when the read was sent, answered after it: carried.
    const ordered = api.saveUiState({ railOrder: ["system"] });
    await settle();
    const third = api.uiState();
    await answer("GET", { railOrder: null });
    assert.deepEqual(await third, { railOrder: ["system"] });
    await answer("PUT", {});
    await ordered;
    // Answered while an earlier read is still under way (so still held), then a later read sent: the later
    // read is MROS's, and another window's change since shows; the earlier one carries the save.
    const early = api.uiState();
    const mine = api.saveUiState({ dockTab: "mine" });
    await answer("PUT", {});
    await mine;
    const later = api.uiState();
    await answer("GET", { dockTab: "theirs" }, true);
    await answer("GET", { dockTab: "old" });
    assert.deepEqual(await later, { dockTab: "theirs" });
    assert.deepEqual(await early, { dockTab: "mine" });
    // Two saves of one key, both missed: the later one wins, as at MROS.
    const fourth = api.uiState();
    const a = api.saveUiState({ inspectorPosition: "bottom" });
    const b = api.saveUiState({ inspectorPosition: "right" });
    await answer("GET", {});
    assert.deepEqual(await fourth, { inspectorPosition: "right" });
    await answer("PUT", {});
    await answer("PUT", {});
    await Promise.all([a, b]);
  } finally {
    globalThis.fetch = real;
  }
});

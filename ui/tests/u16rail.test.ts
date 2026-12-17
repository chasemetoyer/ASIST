// U1.6, batch 2's checks (docs/U1-6-CUSTOMIZATION.md §5): the rail's order and pins, and the inspector's
// position and height, read back from the layout state: the defaults, unknown values, duplicates, and
// ⌘1–5 following the order shown.
import { test } from "node:test";
import assert from "node:assert/strict";
import { GROUP_IDS, INSPECTOR_HEIGHT_DEFAULT, INSPECTOR_HEIGHT_MIN, inspectorHeight, isPinned, moveGroup, orderedGroups, readInspectorPosition, readRailOrder, readRailPinned, togglePin } from "../src/shell/layoutPrefs.ts";

test("the groups' order: the ids named, once each and only real ones, then the rest in their usual order", () => {
  assert.deepEqual(GROUP_IDS, ["research", "agents", "record", "workspace", "system"]);
  for (const raw of [undefined, null, "system", 3, {}, []]) assert.deepEqual(readRailOrder(raw), GROUP_IDS, String(raw));
  assert.deepEqual(readRailOrder(["system"]), ["system", "research", "agents", "record", "workspace"]);
  assert.deepEqual(readRailOrder(["system", "nope", 4, "system", "record"]), ["system", "record", "research", "agents", "workspace"]);
  assert.deepEqual(readRailOrder(["workspace", "research", "agents", "record", "system"]), ["workspace", "research", "agents", "record", "system"]);
});

test("⌘1–5 follow the order shown, and a group moves one step at a time, staying put at an end", () => {
  const shown = orderedGroups(["system", "research"]);
  assert.deepEqual(shown.map((g) => [g.n, g.id]), [[1, "system"], [2, "research"], [3, "agents"], [4, "record"], [5, "workspace"]]);
  assert.deepEqual(orderedGroups(GROUP_IDS).map((g) => g.n), [1, 2, 3, 4, 5]);
  assert.deepEqual(moveGroup(GROUP_IDS, "system", -1), ["research", "agents", "record", "system", "workspace"]);
  assert.deepEqual(moveGroup(GROUP_IDS, "research", -1), GROUP_IDS);
  assert.deepEqual(moveGroup(GROUP_IDS, "system", 1), GROUP_IDS);
  assert.deepEqual(moveGroup(GROUP_IDS, "nope", 1), GROUP_IDS);
  let order = GROUP_IDS;
  for (let i = 0; i < 4; i++) order = moveGroup(order, "system", -1);
  assert.deepEqual(order, ["system", "research", "agents", "record", "workspace"]);
});

test("your pins: a page MROS knows or a project by its id, once each, in the order pinned; pin and unpin", () => {
  for (const raw of [undefined, null, "memory", {}, [null], [{}], [{ kind: "page", id: "nope" }], [{ kind: "project", id: "" }], [{ kind: "chat", id: "x" }]]) assert.deepEqual(readRailPinned(raw), [], JSON.stringify(raw));
  assert.deepEqual(readRailPinned([{ kind: "page", id: "memory" }, { kind: "project", id: "pr_1" }, { kind: "page", id: "memory" }, { kind: "page", id: "toString" }]), [{ kind: "page", id: "memory" }, { kind: "project", id: "pr_1" }]);
  const one = togglePin([], { kind: "page", id: "tasks" });
  assert.deepEqual(one, [{ kind: "page", id: "tasks" }]);
  assert.ok(isPinned(one, { kind: "page", id: "tasks" }));
  assert.ok(!isPinned(one, { kind: "project", id: "tasks" }));
  assert.deepEqual(togglePin(one, { kind: "page", id: "tasks" }), []);
  assert.deepEqual(togglePin(one, { kind: "project", id: "pr_2" }), [{ kind: "page", id: "tasks" }, { kind: "project", id: "pr_2" }]);
});

test("the inspector: on the right unless you chose the bottom; a bottom one's height kept within its room and never under 200 px", () => {
  for (const raw of [undefined, null, "Bottom", "left", 1]) assert.equal(readInspectorPosition(raw), "right", String(raw));
  assert.equal(readInspectorPosition("bottom"), "bottom");
  assert.equal(inspectorHeight(undefined, 1000), INSPECTOR_HEIGHT_DEFAULT);
  assert.equal(inspectorHeight("tall", 1000), INSPECTOR_HEIGHT_DEFAULT);
  assert.equal(inspectorHeight(450, 1000), 450);
  assert.equal(inspectorHeight(450, 300), 300);
  assert.equal(inspectorHeight(50, 1000), INSPECTOR_HEIGHT_MIN);
  assert.equal(inspectorHeight(450, 100), INSPECTOR_HEIGHT_MIN);
});

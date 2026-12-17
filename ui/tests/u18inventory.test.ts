// U1.8, U1's gate (docs/U1-8-GATE.md, 1b item 3): U1-I1's mechanical part. Every row of the inventory's main
// table carries its U1 status: the stage that kept, restyled, fixed or changed it, or its removal with the
// approval and date. The review itself is yours.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const inventory = readFileSync(new URL("../../docs/U1-INVENTORY.md", import.meta.url), "utf8").split("\n");
// The main table's rows: an id, a type, then the bold note.
const rows = inventory.filter((l) => /^\| [A-Z]{2,3}-\d+ \| [a-z]+ \| /.test(l));

test("the inventory U1.0 took is whole: 998 rows, none deleted (a row is marked removed, never dropped)", () => {
  assert.equal(rows.length, 998);
  const ids = rows.map((l) => l.split("|")[1].trim());
  assert.equal(new Set(ids).size, ids.length, "an id listed twice");
});

test("every row carries its U1 status: the stage that kept, fixed or changed it, or its removal with its approval and date", () => {
  const unmarked: string[] = [];
  const removals = new Set<string>();
  for (const l of rows) {
    const id = l.split("|")[1].trim();
    const note = l.match(/^\| [A-Z]{2,3}-\d+ \| [a-z]+ \| \*\*(.*?)\*\*/)?.[1];
    if (!note) unmarked.push(`${id}: no note`);
    else if (note.startsWith("Removed")) {
      const approved = note.match(/\((R\d+), approved (\d{4}-\d{2}-\d{2})/);
      if (!approved) unmarked.push(`${id}: removed, with no approval and date`);
      else removals.add(approved[1]);
    } else if (!/^U1\.\d/.test(note)) unmarked.push(`${id}: no U1 stage`);
  }
  assert.deepEqual(unmarked, []);
  // Each of the eight removals you approved in U1.0 is where it was made.
  assert.deepEqual([...removals].sort(), ["R1", "R2", "R3", "R4", "R5", "R6", "R7", "R8"]);
});

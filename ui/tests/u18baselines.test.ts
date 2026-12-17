// U1.8, U1's gate (docs/U1-8-GATE.md, 1b item 4): U1-V1's mechanical part for the component suite. Its
// baselines are as you last approved them, with U1.5 (commit 8fe2ef9): no commit since has touched them, and
// nothing uncommitted does. The approval itself is yours.
import { test } from "node:test";
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";

const repo = new URL("../../", import.meta.url).pathname;
const git = (...args: string[]) => execFileSync("git", ["-C", repo, ...args], { encoding: "utf8" }).trim();

// U2.1: you approved the rail's and the palette's new images by hand on 2026-11-09 ("Approve them"), committed
// in aea452c; before it, U1.5's 8fe2ef9.
// The public repository starts from a fresh history without aea452c: there the check can't run, and says so.
const inHistory = (rev: string) => {
  try {
    execFileSync("git", ["-C", repo, "cat-file", "-e", `${rev}^{commit}`], { stdio: "ignore" });
    return true;
  } catch {
    return false;
  }
};

test("the component baselines are as you last approved them (U2.1, aea452c)", { skip: !inHistory("aea452c") && "needs the development history (aea452c), which this repository doesn't carry" }, () => {
  assert.equal(git("log", "--oneline", "aea452c..HEAD", "--", "ui/components/__baselines__"), "");
  assert.equal(git("status", "--porcelain", "--", "ui/components/__baselines__"), "");
  // aea452c is itself where they were last changed, with your approval.
  assert.equal(git("log", "-1", "--format=%h", "--", "ui/components/__baselines__"), "aea452c");
});

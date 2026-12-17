// I1.11, Part 3 (I1-M1's walkthrough, Journey 2): a claim of yours followed to its passage in the
// packaged app's own UI, read-only, by Claude: each step's screenshot saved to MROS_WALKTHROUGH_DIR
// (a scratch folder, never the repository). Labelled Claude's walkthrough, not yours.
import { test, expect } from "@playwright/test";
import { readFileSync } from "node:fs";
import { homedir } from "node:os";
import { join } from "node:path";
import { openReadOnly, port } from "./app.ts";

test("Journey 2: a claim, its check, its passage read in place, its judgment and reviews", async ({ page }) => {
  const shots = process.env.MROS_WALKTHROUGH_DIR ?? "";
  expect(shots, "MROS_WALKTHROUGH_DIR names a scratch folder").not.toBe("");
  const token = readFileSync(join(homedir(), "Library/Application Support/MROS/api-token"), "utf8").trim();
  const base = `http://127.0.0.1:${port}`;
  // A claim whose evidence MROS kept a passage of: the walkthrough's subject.
  const memory = await (await page.request.get(`${base}/api/research-memory?kind=claim&limit=500`, { headers: { "x-mros-token": token } })).json();
  type Rec = { id: string; body: { text?: string }; verification: { links?: { found?: { passageSha256?: string } }[] } };
  const claim = (memory.records as Rec[]).find((r) => (r.verification.links ?? []).some((l) => l.found?.passageSha256));
  expect(claim, "a claim with a kept passage in your store").toBeTruthy();
  const { blocked } = await openReadOnly(page, "/");
  await page.waitForTimeout(600);
  await page.goto(`${base}/memory`);
  await page.getByLabel("Search the records").fill((claim!.body.text ?? "").slice(0, 40));
  await page.getByRole("button", { name: "Search", exact: true }).click();
  await page.locator(`[data-record="${claim!.id}"]`).click();
  const inspector = page.getByRole("complementary", { name: "Record inspector" });
  await expect(inspector).toHaveAttribute("data-inspecting", claim!.id);
  const steps = inspector.getByRole("list", { name: "Its chain" }).locator(":scope > li");
  const kinds = await steps.evaluateAll((els) => els.map((e) => e.getAttribute("data-step")));
  await page.screenshot({ path: join(shots, "m1-1-the-claim-and-its-chain.png"), fullPage: false });
  // Its passage, read in place, the quote marked.
  await inspector.getByRole("button", { name: "Read the passage" }).first().click();
  await expect(inspector.locator("[data-passage]").first()).toBeVisible();
  const marked = await inspector.locator("[data-passage] mark").count();
  await page.screenshot({ path: join(shots, "m1-2-its-passage-read-in-place.png"), fullPage: false });
  console.log(`M1 walkthrough (Claude's, read-only): claim ${claim!.id}; its chain's steps: ${kinds.join(", ")}; passage shown, ${marked ? "its quote marked" : "its quote unmarked"}; writes blocked: ${blocked.length}`);
  expect(kinds[0]).toBe("claim");
  expect(kinds).toContain("link");
});

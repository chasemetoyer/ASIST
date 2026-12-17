// I1.9: Research Memory's view model (docs/I1-PLAN.md § I1.9; I1-M1, I1-M2).
import { test } from "node:test";
import assert from "node:assert/strict";
import { chainOf, entryText, hasPassage, marked, memoryQuery, STANDINGS, verificationWords, type MemoryEntry, type Verification } from "../src/views/researchRecords.ts";
import { factChips } from "../src/views/timeline.ts";

const check: Verification = { method: "mros-check", check: "level 1: its evidence against MROS's stored text, runs and records", result: "verified", passed: true };
const judged: Verification = { method: "model-judgment", aspect: "support", item: "link:0", result: "supports", calibrated: false, accuracy: null, verified: true, by: "MROS's claim judge: a model's judgment, not MROS's verification" };
const critic: Verification = { method: "agent-review", result: "supported", record: "rr_critique", by: "the Research Critic: an agent's review" };
const yours: Verification = { method: "your-review", result: "supported", at: 1, verified: true };

const claim = (verification: Verification[], links: unknown[] = []): MemoryEntry => ({
  id: "rr_c1", kind: "claim", version: 1, newest: true, createdAt: 0, author: "as_1", profileId: "research-scout",
  body: { kind: "finding", text: "A count bonus raised success to 40% of episodes.", evidence: [{ source: "arxiv:2312.00001", quote: "reach the goal in 40% of episodes" }, { run: "run_1" }, { record: "rr_result", figure: "mean" }] },
  verification: { level: 1, status: "verified", links }, verified: true, standing: { standing: "supports", why: "your review" }, phase: null, papers: ["arxiv:2312.00001"],
  cites: [], citedBy: ["rr_i1"], objective: { id: "tk_root", title: "Does a count bonus help?", projectId: null },
  facts: { origin: "agent", fields: {}, verification, standing: "settled", authorization: null, filters: ["reported", "verified"] },
});
const links = [
  { link: 0, source: "arxiv:2312.00001", status: "verified", where: "full text, section 1: Results", abstractOnly: false, found: { in: "fulltext", section: 1, passageSha256: "ab".repeat(32) } },
  { link: 1, run: "run_1", status: "unsupported", why: "run_1 has no metric steps" },
  { link: 2, record: "rr_result", figure: "mean", status: "verified", why: "rr_result's mean is 3, as quoted" },
];

test("each verification in its words: a model's judgment is never MROS's check (I1-M2)", () => {
  assert.equal(verificationWords(check), "MROS's check (level 1: its evidence against MROS's stored text, runs and records): verified");
  assert.equal(verificationWords({ ...check, result: "unsupported", passed: false }), "MROS's check (level 1: its evidence against MROS's stored text, runs and records): unsupported, not passed");
  const j = verificationWords(judged);
  assert.equal(j, "The claim judge's verdict on link 1 (support): supports. A model's judgment, not MROS's verification; uncalibrated");
  assert.ok(!j.startsWith("MROS's check"));
  assert.match(verificationWords({ ...judged, calibrated: true, accuracy: 0.902 }), /calibrated, 90\.2% right on its calibration set$/);
  assert.match(verificationWords({ ...judged, verified: false }), /changed outside MROS, so it can't be vouched for$/);
  assert.equal(verificationWords(critic), "The Research Critic's assessment: supported. An agent's review, not MROS's verification");
  assert.equal(verificationWords(yours), "Your review: supported");
});

test("a claim's chain, step by step: the record, MROS's check, each link, the judge, the Critic, your review (I1-M1)", () => {
  const steps = chainOf(claim([check, judged, yours, critic], links));
  assert.deepEqual(steps.map((s) => s.step), ["claim", "check", "link", "link", "link", "judge", "critic", "review"], "the judge before the Critic before you, whatever order they come in");
  assert.equal(steps[0].label, "A finding: A count bonus raised success to 40% of episodes.");
  assert.equal(steps[2].label, "Link 1: arxiv:2312.00001, quoting “reach the goal in 40% of episodes”. MROS's check (level 1): verified, in full text, section 1: Results");
  assert.equal(steps[3].label, "Link 2: run run_1. MROS's check (level 1): unsupported (run_1 has no metric steps)");
  assert.equal(steps[4].label, "Link 3: rr_result's mean. MROS's check (level 1): verified (rr_result's mean is 3, as quoted)");
  assert.equal(steps[5].link, 0, "the judge's verdict names the link it read");
  assert.equal(steps[6].record, "rr_critique", "the Critic's step opens its critique");
  for (const s of steps.filter((x) => x.step === "judge" || x.step === "critic")) assert.match(s.label, /not MROS's verification/);
  for (const s of steps.filter((x) => x.step === "check" || x.step === "link")) assert.ok(!/model's judgment/.test(s.label), s.label);
});

test("a source MROS holds no full text of says so; a record with no links is only itself", () => {
  const abstract = chainOf(claim([check], [{ link: 0, source: "arxiv:2312.00001", status: "verified", abstractOnly: true, found: { in: "abstract" } }]));
  assert.match(abstract[2].label, /MROS holds no full text of it, only its abstract$/);
  const critique: MemoryEntry = { ...claim([]), kind: "critique", body: { summary: "Sound, with one caveat." }, verification: {} };
  assert.deepEqual(chainOf(critique), [{ step: "claim", label: "A critique: Sound, with one caveat." }]);
  assert.equal(entryText({ kind: "design", body: {} }), "A design");
});

test("a passage is readable only where MROS kept one", () => {
  const e = claim([check], links);
  assert.equal(hasPassage(e, 0), true);
  assert.equal(hasPassage(e, 1), false);
  assert.equal(hasPassage(e, 7), false);
});

test("the quote is marked where MROS located it, by its byte offsets, past a window's lead and multibyte text", () => {
  const raw = "Résumé: agents — with a bonus — reach the goal in 40% of episodes, others don't.";
  const quote = "reach the goal in 40% of episodes";
  const qs = new TextEncoder().encode(raw.slice(0, raw.indexOf(quote))).length;
  const qe = qs + new TextEncoder().encode(quote).length;
  assert.deepEqual(marked(raw, quote, { start: 0, quoteStart: qs, quoteEnd: qe }), [raw.slice(0, raw.indexOf(quote)), quote, raw.slice(raw.indexOf(quote) + quote.length)]);
  // A window cut from byte 8 on, shown with its "… " lead.
  const start = new TextEncoder().encode("Résumé: ").length;
  const shown = `… ${raw.slice("Résumé: ".length)}`;
  const [, mark] = marked(shown, quote, { start, quoteStart: qs, quoteEnd: qe });
  assert.equal(mark, quote);
});

test("without offsets the quote is found by its words, whitespace and case aside; else left unmarked", () => {
  assert.deepEqual(marked("They Reach  the\ngoal often.", "reach the goal"), ["They ", "Reach  the\ngoal", " often."]);
  assert.deepEqual(marked("Nothing here (at all).", "absent words"), ["Nothing here (at all).", "", ""]);
  assert.deepEqual(marked("a (b) c", "(b)"), ["a ", "(b)", " c"], "its punctuation is taken literally");
});

test("the filters as the API takes them, and every standing the server knows", () => {
  assert.deepEqual(memoryQuery({ q: "  maze ", kind: "", standing: "open" }), { q: "maze", standing: "open" });
  assert.deepEqual(STANDINGS.map((s) => s.id), ["", "settled", "open", "contested", "superseded", "changed-outside-mros"]);
});

test("an approval is never shown as a verification (I1-M2)", () => {
  // A record whose only fact beyond its origin is a card of yours: approved, checked by no one.
  const approved: MemoryEntry = { ...claim([]), verification: {}, facts: { origin: "mros", fields: {}, verification: [], standing: "settled", authorization: { by: "your-card", approval: "appr_1" }, filters: ["approved"] } };
  const steps = chainOf(approved);
  assert.deepEqual(steps.map((s) => s.step), ["claim"], "no check, judgment or review step comes from a card");
  const chips = factChips(approved.facts);
  assert.ok(chips.some((c) => c.kind === "card" && c.label === "On your card appr_1"), JSON.stringify(chips));
  assert.ok(!chips.some((c) => c.kind === "check" || /verif|MROS check/i.test(c.label)), "a card is never a check: " + JSON.stringify(chips));
  // Beside a real check, the card stays a card and the check stays the check's.
  const both: MemoryEntry = { ...approved, facts: { ...approved.facts, verification: [check] } };
  const kinds = factChips(both.facts).map((c) => c.kind);
  assert.deepEqual(kinds.filter((k) => k === "check" || k === "card"), ["check", "card"]);
  assert.equal(chainOf(both).filter((s) => s.step === "check").length, 1, "one check: MROS's, never the card");
});


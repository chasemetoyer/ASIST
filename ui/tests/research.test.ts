import { test } from "node:test";
import assert from "node:assert/strict";
import {
  candidateNovelty,
  chainClaimLine,
  chainLine,
  computeLine,
  continuationLine,
  coverageLine,
  factsLines,
  criticLine,
  decisionLine,
  disagreementLine,
  JUDGE_LABEL,
  judgedLine,
  judgmentLine,
  levelOne,
  linkLine,
  NOVELTY,
  noveltyLine,
  obstacleLine,
  pilotLines,
  planLine,
  powerLine,
  predictionLine,
  qualityLine,
  resultLines,
  REVIEW_VERDICTS,
  reviewLine,
  standingLine,
  standingTone,
  type Candidate,
  type DesignFigures,
  type Judgment,
} from "../src/research.ts";

const judged = (verdict: string, calibration: string | null = "jc_1", passageKind = "reported-result"): Judgment => ({
  aspect: "support",
  item: "link:1",
  outcome: "judged",
  verdict: { verdict, passageKind, reason: "the passage says so" },
  judge: { model: "muse-spark-1.3", promptVersion: "mros-claim-judge/1", calibration },
  verified: true,
  by: "MROS's claim judge: a model's judgment, not MROS's verification",
});

test("research: the judge's verdict is a model's judgment, overstated never supported, and counted only when calibrated", () => {
  assert.equal(JUDGE_LABEL, "MROS's claim judge: a model's judgment, not MROS's verification");
  assert.equal(judgmentLine(judged("supports")), "support (muse-spark-1.3, prompt mros-claim-judge/1): supports the claim; the passage is a reported result.");
  // "Partly supports" is overstated, and never reads as supported.
  const partly = judgmentLine(judged("partly-supports"));
  assert.equal(partly, "support (muse-spark-1.3, prompt mros-claim-judge/1): partly supports it: overstated; the passage is a reported result.");
  assert.ok(!partly.includes("supports the claim"));
  assert.equal(judgmentLine(judged("uncertain", "jc_1", "unclear")), "support (muse-spark-1.3, prompt mros-claim-judge/1): uncertain: requires review; the passage is unclear.");
  assert.equal(judgmentLine(judged("supports", "jc_1", "others-work")), "support (muse-spark-1.3, prompt mros-claim-judge/1): supports the claim; the passage is another work's result.");
  assert.equal(judgmentLine(judged("supports", "jc_1", "authors-interpretation")), "support (muse-spark-1.3, prompt mros-claim-judge/1): supports the claim; the passage is the authors' interpretation.");
  // Without a held calibration its verdict doesn't count, whatever it says.
  assert.equal(judgmentLine(judged("supports", null)), "support (muse-spark-1.3, prompt mros-claim-judge/1): supports the claim; the passage is a reported result. Not counted: no calibration of its judge holds.");
  // No verdict: requires review.
  assert.equal(judgmentLine({ ...judged("supports"), outcome: "refused", verdict: null }), "support (muse-spark-1.3, prompt mros-claim-judge/1): not judged: its input addressed the judge, so it requires review.");
  assert.equal(judgmentLine({ ...judged("supports"), outcome: "unavailable", verdict: null }), "support (muse-spark-1.3, prompt mros-claim-judge/1): no verdict: the judge was unavailable, so it requires review.");
  assert.ok(judgmentLine({ ...judged("supports"), verified: false }).endsWith("Changed outside MROS: not counted."));
  // The quality aspects.
  assert.ok(judgmentLine({ ...judged("partly-relevant"), aspect: "relevance" }).includes("partly relevant"));
  assert.ok(judgmentLine({ ...judged("unsound"), aspect: "soundness" }).includes("unsound"));
});

test("research: MROS's own check, the Critic and what counts, each said apart", () => {
  assert.equal(levelOne({ kind: "claim", verification: { status: "verified" }, verified: true }), "MROS-verified: each link resolves to what this objective retrieved, and each quote is verbatim.");
  assert.equal(levelOne({ kind: "claim", verification: { status: "unsupported" }, verified: true }), "Unsupported: MROS couldn't verify its evidence.");
  assert.equal(levelOne({ kind: "question", verification: { status: "checked" }, verified: true }), "Checked by MROS: its form, and the records it names.");
  assert.equal(levelOne({ kind: "claim", verification: { status: "verified" }, verified: false }), "Changed outside MROS: its signature doesn't verify, and nothing builds on it.");
  // A paper known only from its abstract says so.
  // MROS numbers links from 0; they read from 1.
  assert.equal(linkLine({ link: 0, source: "arXiv:2312.00001", status: "verified", where: "section 2", abstractOnly: true }), "Evidence 1 (arXiv:2312.00001): verified, in section 2 (known only from its abstract)");
  assert.equal(linkLine({ link: 0, source: "arXiv:2312.00001", status: "verified", where: "the abstract" }), "Evidence 1 (arXiv:2312.00001): verified, in the abstract");
  assert.equal(linkLine({ link: 1, source: "arXiv:1810.00002", status: "unresolved", why: "no literature answer this objective got names this paper" }), "Evidence 2 (arXiv:1810.00002): names a paper this objective never retrieved: no literature answer this objective got names this paper");
  assert.equal(linkLine({ link: 2, source: "arXiv:2312.00001", status: "quote-not-found", why: "these words appear nowhere MROS has of the paper" }), "Evidence 3 (arXiv:2312.00001): quote not found in what MROS stored of it: these words appear nowhere MROS has of the paper");
  assert.equal(criticLine({ record: "rr_k", assessment: "overstated" }), "The Research Critic (an agent) assessed it: overstated.");
  assert.equal(criticLine(null), "The Research Critic hasn't assessed it.");
  assert.equal(standingLine({ standing: "overstated", why: "its passage supports only part of it: it is overstated, and blocks until narrowed" }), "Overstated. Its passage supports only part of it: it is overstated, and blocks until narrowed.");
  assert.equal(standingLine({ standing: "requires-review", why: "the Critic and the judge disagree about it" }), "Requires review. The Critic and the judge disagree about it.");
  assert.equal(standingLine({ standing: "unsupported", why: "its evidence failed MROS's own check" }), "Unsupported by MROS's own check. Its evidence failed MROS's own check.");
  assert.equal(standingLine(undefined), "No standing yet.");
  assert.deepEqual(["supports", "overstated", "requires-review", "contradicts", undefined].map((s) => standingTone(s as never)), ["good", "warn", "warn", "bad", "muted"]);
  // Every disagreement is said, open until resolved.
  assert.equal(disagreementLine({ critic: { record: "rr_k", assessment: "overstated" }, judge: "supported", at: 0, verified: true, resolved: null }), "The Research Critic says overstated; the judge's verdict says supported. Open: it requires review until the claim is revised or you review it.");
  assert.equal(disagreementLine({ critic: { record: "rr_k", assessment: "overstated" }, judge: "supported", at: 0, verified: true, resolved: "you reviewed the claim" }), "The Research Critic says overstated; the judge's verdict says supported. Resolved: you reviewed the claim.");
  assert.equal(reviewLine({ verdict: "supported", note: "the passage states it", at: 0, verified: true, by: "you" }), "You reviewed it: supported (the passage states it).");
  assert.deepEqual([...REVIEW_VERDICTS], ["supported", "overstated", "unsupported", "contradicted"]);
});

test("research: novelty in MROS's four verdicts, never novel", () => {
  assert.deepEqual(Object.keys(NOVELTY), ["done-before", "partly-explored", "no-close-work-found", "insufficient-evidence"]);
  for (const words of Object.values(NOVELTY)) assert.ok(!/\bnovel\b/i.test(words), words);
  assert.equal(noveltyLine("no-close-work-found"), "No close prior work found");
  assert.equal(noveltyLine("insufficient-evidence", { from: "no-close-work-found", missing: ["no search in the field “robotics”"] }), "Insufficient evidence to determine novelty. MROS recorded it so, not “No close prior work found”: no search in the field “robotics”");
  assert.equal(noveltyLine("novel"), "No verdict recorded");
  const c = (novelty: Candidate["novelty"]): Candidate => ({ question: "rr_q", text: "Does a count bonus help?", rank: 1, ticket: "tk_1", ticketStatus: "done", novelty, quality: null });
  assert.equal(candidateNovelty(c({ established: false, why: "its ticket failed" })), "Novelty not established: its ticket failed");
  assert.equal(candidateNovelty(c({ established: true, verdict: "done-before" })), "Done before");
  // MROS's count, in the card's own shape: each field's searches, and those at a venue.
  assert.equal(coverageLine({ searches: 3, byField: { "reinforcement learning": 2, robotics: 1 }, venuesByField: { robotics: 1 }, readInFull: 1, chased: 1 }), "MROS's count: reinforcement learning: 2 searches; robotics: 1 search, 1 at a venue; 1 read in full; 1 closest work chased.");
  assert.equal(coverageLine({ searches: 0, byField: {}, venuesByField: {}, readInFull: 0, chased: 0 }), "MROS's count: no field searched; 0 read in full; 0 closest works chased.");
  // R2.10: the card's own shape gives each field's venues by name.
  assert.equal(coverageLine({ searches: 3, byField: { "artificial life": 3 }, venuesByField: { "artificial life": ["Artificial Life", "GECCO"] }, readInFull: 2, chased: 1 }), "MROS's count: artificial life: 3 searches, at Artificial Life, GECCO; 2 read in full; 1 closest work chased.");
  // R2.10: the judge's calls on the assessment, on its card.
  assert.equal(judgedLine({ coverage: { verdict: "gaps", reason: "One closest work was not read in full." }, relevance: { "partly-relevant": 4, relevant: 1 } }), "The judge on its coverage: gaps (One closest work was not read in full); on its closest works' relevance: 4 partly relevant, 1 relevant.");
  assert.equal(judgedLine({ coverage: { verdict: "unavailable", reason: null }, relevance: {} }), "The judge on its coverage: unavailable.");
  assert.equal(judgedLine(null), "");
  assert.equal(qualityLine({ state: "held", held: [{ claim: "rr_c1", why: "overstated" }] }), "Held by the judge's verdicts: rr_c1 (overstated).");
  assert.equal(qualityLine({ state: "clear", requiresReview: ["rr_c2"] }), "Its claims, as the judge found them: none held; 1 requiring review.");
  assert.equal(qualityLine({ state: "pending", pending: 2 }), "Waiting for 2 of the judge's verdicts.");
});

test("research: a design's figures are MROS's, exploratory below 0.8", () => {
  const f: DesignFigures = {
    power: { computed: true, value: 0.7905, d: 2, n: 5, df: 8, alpha: 0.05, sided: "two", test: "welch-t", critical: 2.306 },
    label: "exploratory",
    compute: { where: "cpu", arms: 3, runsPerArm: 5, runs: 15, hoursPerRun: 0.5, hoursInAll: 7.5 },
    gpu: null,
  };
  assert.equal(powerLine(f), "Power 0.79, MROS's figure by the exact noncentral t (welch-t, α 0.05, two-sided, d 2.00, 5 seeds an arm): exploratory.");
  assert.equal(powerLine({ ...f, power: { ...f.power, value: 0.9539, n: 10 }, label: "confirmatory" }), "Power 0.95, MROS's figure by the exact noncentral t (welch-t, α 0.05, two-sided, d 2.00, 10 seeds an arm): confirmatory.");
  assert.equal(powerLine({ ...f, power: { computed: false, why: "MROS computes power for welch-t, student-t, t, two-sample-t, z only" } }), "No power figure: MROS computes power for welch-t, student-t, t, two-sample-t, z only. So it is exploratory.");
  assert.equal(computeLine(f), "7.5 h in all: 15 runs (3 arms × 5 seeds) of 0.5 h, on this Mac's CPU.");
  assert.equal(
    computeLine({ ...f, compute: { ...f.compute, where: "gpu" }, gpu: { type: "A10", perRunUsd: 0.55, runs: 15, inAllUsd: 8.25 } }),
    "7.5 h in all: 15 runs (3 arms × 5 seeds) of 0.5 h, on a GPU. On a GPU (A10), by Modal's rates: $0.55 a run at most, $8.25 in all (MROS's figure).",
  );
  assert.equal(predictionLine({ form: "comparative", metric: "coverage", arm: "bonus", baseline: "base", direction: "greater", margin: 0.1, seeds: 5, test: "welch-t" }), "coverage: bonus greater than base by more than 0.1, over 5 seeds, by welch-t");
  assert.equal(predictionLine({ form: "absolute", metric: "coverage", op: ">=", value: 0.5 }), "coverage >= 0.5");
  assert.equal(predictionLine("neither holds at alpha 0.05"), "neither holds at alpha 0.05");
});

test("research: rule 9 over the chain, in MROS's words", () => {
  const claim = (passes: boolean, why: string) => ({ claim: "rr_0123456789abcdef", version: 1, kind: "finding", text: "t", standing: null, passes, why, citedBy: ["rr_fedcba9876543210"] });
  assert.equal(chainLine({ holds: false, why: "no question has been chosen yet", records: [], claims: [], failing: 0, problems: [], outside: [] }), "Rule 9 can't be checked yet: no question has been chosen yet.");
  assert.equal(
    chainLine({ holds: true, records: [], claims: [claim(true, "judged supports by the calibrated judge"), claim(true, "you reviewed it: supported")], failing: 0, problems: [], outside: [] }),
    "Rule 9 holds: each of the chain's 2 claims, from the question you chose to the reviewed design, passes MROS's own check and is judged \"supports\" by the calibrated judge, or by you.",
  );
  assert.equal(chainLine({ holds: false, records: [], claims: [claim(false, "x")], failing: 1, problems: ["the newest design has no review whose verdict is sound"], outside: [] }), "Rule 9 doesn't hold yet: 1 claim fails; the newest design has no review whose verdict is sound.");
  assert.equal(chainClaimLine(claim(false, "settled only by the Research Critic, an agent: for rule 9 it requires review")), "Fails: settled only by the Research Critic, an agent: for rule 9 it requires review (cited by rr_fedcba98).");
});

test("research: a plan's state in words", () => {
  const p = (status: { state: string; stage?: string; outcome?: string; why?: string }) => planLine({ plan: {}, status, card: null, steps: [] });
  assert.equal(p({ state: "working", stage: "critique" }), "Working: the critique.");
  assert.equal(p({ state: "waiting-for-your-choice" }), "Waiting for your choice of question.");
  assert.equal(p({ state: "stopped", stage: "survey" }), "Stopped at the survey.");
  assert.equal(p({ state: "ended", outcome: "reviewed-design", why: "its design was reviewed again after its one revision" }), "Ended: a reviewed design. Its design was reviewed again after its one revision.");
  assert.equal(p({ state: "ended", outcome: "every-hypothesis-withdrawn", why: "every hypothesis was withdrawn after its critique" }), "Ended: every hypothesis withdrawn. Every hypothesis was withdrawn after its critique.");
  assert.equal(p({ state: "ended", outcome: "no-question-chosen" }), "Ended: no question chosen.");
  assert.equal(p({ state: "ended" }), "Ended.");
  assert.equal(planLine(null), "Not a research plan.");
});

test("research: R3's plan, after its continuation, in words", () => {
  const p = (status: Record<string, unknown>) => planLine({ plan: {}, status: { state: "continued", ...status }, card: null, steps: [] });
  assert.equal(p({ stage: "r3-repair", started: false }), "R3, evidence repair: it starts once its continuation's judgments land.");
  assert.equal(p({ stage: "r3-implementation", started: true, round: 2 }), "R3, the implementation, round 2.");
  assert.equal(
    p({ stage: "r3-design-review", started: true, stopped: { stage: "r3-design-approval", diagnosis: "your design approval card can't be asked: test effect is paired-t", held: null, at: 1 } }),
    "R3, the revised design's review: stopped. Your design approval card can't be asked: test effect is paired-t.",
  );
  assert.equal(planLine({ plan: {}, status: { state: "ended", outcome: "documented-result", why: "its write-up, REPORT.md, is committed" }, card: null, steps: [] }), "Ended: a documented result. Its write-up, REPORT.md, is committed.");
  // A claim cited in a superseded version, its newest version passing.
  const c = { claim: "rr_0123456789abcdef", version: 1, kind: "finding", text: "t", standing: null, passes: false, why: "cited in a version since revised: it requires review", citedBy: ["rr_fedcba9876543210"], newest: { claim: "rr_aaaaaaaa11112222", version: 2, passes: true, why: "judged supports" } };
  assert.equal(chainClaimLine(c), "Fails: cited in a version since revised: it requires review; its newest version, rr_aaaaaaaa, passes (cited by rr_fedcba98).");
});

test("research: R3's end, the facts each status rests on, never a verdict", () => {
  const facts = {
    S: {
      outcome: "documented-result",
      results: [{ result: "rr_0123456789abcdef", run: "run_abcdef0123", hypotheses: { rr_feedc0de1234: "refuted" }, tests: [{ test: "optimum", status: "refuted" }] }],
      report: { commit: "0123456789abcdef0123" },
      rule9: { design: { design: "rr_d0d0d0d0d0d0", holds: true, failingClaims: [] }, interpretation: { holds: false, failingClaims: [{ claim: "rr_i", requiresReview: true }] } },
    },
    O: { obstacles: [{ record: "rr_0b0b0b0b0b0b", kind: "sweep-cut", recovery: "repair-and-rerun", outcome: "repaired", injected: true, card: "appr_cafe0123babe" }], injections: [{ card: "appr_cafe0123babe", run: "run_abcdef0123", tookEffect: true, namedByADecision: true }], none: null },
    H: { taskbench: [], adoptions: [], none: "no TaskBench run or adoption on the team's profiles" },
  };
  const [s, o, h] = factsLines(facts);
  assert.equal(s.status, "S, the scientific workflow");
  assert.deepEqual(s.lines, [
    "MROS's result rr_01234567, its run run_abcdef0: the hypothesis rr_feedc0de refuted; test optimum refuted.",
    "Its write-up, REPORT.md, committed at 0123456789ab.",
    "Rule 9 over the design's chain (the design rr_d0d0d0d0): holds.",
    "Rule 9 over the interpretation (the analysis's, decision's and write-up's claims): doesn't hold, 1 claim failing, 1 of them needing only your review.",
  ]);
  assert.deepEqual(o.lines, [
    "Obstacle rr_0b0b0b0b: Sweep cut, its recovery repair and rerun: repaired. Injected, on your card appr_cafe01.",
    "Your injection card appr_cafe01, into the run run_abcdef0: it stopped a shard; a decision named it.",
  ]);
  assert.deepEqual(h.lines, ["No TaskBench run or adoption on the team's profiles."]);
  assert.deepEqual(factsLines({ O: { obstacles: [], injections: [], none: "no obstacle arose" } })[1].lines, ["No obstacle arose."]);
});

test("research: the continuation into R3, and R2 as it froze it", () => {
  const c = {
    id: "mc_1", approval: "appr_0123456789abcdef", plan: "mros-research-r3/1", project: { id: "proj_1", name: "r3-4ed54e12257c" }, limits: { usd: 35 }, expiresAt: 0, at: 0, verified: true,
    r2: { design: "rr_cb304d61acec470882e5892d46c6bd20", review: "rr_r", question: "rr_q", chain: { holds: false, failing: 12, problems: ["the newest design has no review whose verdict is sound"] }, used: {} },
  };
  assert.equal(
    continuationLine(c),
    "Continued into R3 at your card appr_012345, its project r3-4ed54e12257c, up to $35.00. R2 stays as it ended, not complete: its design rr_cb304d61, 12 claims of its chain failing, and the newest design has no review whose verdict is sound, frozen by the card.",
  );
  assert.ok(continuationLine({ ...c, verified: false }).endsWith("Its record was changed outside MROS: what you approved can't be told."));
});

test("research: R3's records of MROS's own, in words", () => {
  const pilot = { figures: { coverage: { arms: [ { arm: "base", n: 20, censored: 0, mean: 40.5, sd: 5.916 }, { arm: "bonus", n: 19, censored: 1, mean: 70.5, sd: null }, { arm: "off", n: 0, censored: 0, mean: null, sd: null } ], lowestMean: "base", highestMean: "bonus" } } };
  assert.deepEqual(pilotLines(pilot), ["coverage: base 40.5000 (sd 5.9160, n 20); bonus 70.5000 (sd –, n 19, 1 censored); off no values; lowest mean base, highest bonus"]);
  const result = { hypotheses: { rr_0123456789abcdef: { status: "supported" } }, tests: [ { name: "effect", status: "supported", p: 0.000123456 } ] };
  assert.deepEqual(resultLines(result), ["The hypothesis rr_01234567: supported.", "Test effect: supported, p 0.000123."]);
  assert.equal(decisionLine({ verdict: "accept" }), "Accepts MROS's result.");
  assert.equal(decisionLine({ verdict: "recover", obstacle: { kind: "implementation-defect", recovery: "repair-and-rerun" } }), "Recovers: implementation defect, by repair and rerun.");
  assert.equal(obstacleLine({ kind: "sweep-cut", recovery: "repair-and-rerun", outcome: "run again", injected: true }), "Sweep cut, its recovery repair and rerun: run again. Injected, on your card.");
});

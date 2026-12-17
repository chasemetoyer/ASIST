// R2.9: a research objective as MROS's view gives it (`GET /api/research/{root}`), and the words the
// Research view shows for it. Its three levels of evidence are never conflated: MROS's own check
// (level 1), MROS's claim judge (level 2: a model's judgment, never MROS's verification), and the
// Research Critic (level 3: an agent's review). A claim's standing is what counts, and says why.
// "Novel" is never MROS's word: a novelty verdict is one of four, the last "insufficient evidence
// to determine novelty".

import type { Approval } from "./api";

export type Standing = "unsupported" | "contradicts" | "does-not-support" | "overstated" | "requires-review" | "supports";

/** One link of a record's evidence, as MROS's own check (level 1) found it. */
export interface LinkCheck {
  link: number;
  source?: string;
  run?: string;
  record?: string;
  status: string;
  where?: string;
  abstractOnly?: boolean;
  why?: string;
}

/** One of MROS's claim judge's verdicts on a record: a model's judgment, labelled so. */
export interface Judgment {
  aspect: string;
  item: string;
  outcome: string;
  verdict: { verdict?: string; reason?: string; passageKind?: string } | null;
  judge: { model?: string; promptVersion?: string; calibration?: string | null };
  verified: boolean;
  by: string;
}

export interface Disagreement {
  critic: { record: string; assessment: string };
  judge: string;
  at: number;
  verified: boolean;
  resolved: string | null;
}

export interface ClaimReview { verdict: string; note: string; at: number; verified: boolean; by: string }

export interface LedgerVersion { version: number; id: string; status: string; at: number; answers: string | null; because: string[] | null }

/** A design's figures, MROS's own (R2.7). */
export interface DesignFigures {
  power: { computed: boolean; value?: number; d?: number; n?: number; df?: number | null; alpha?: number; sided?: string; test?: string; critical?: number; formula?: string; why?: string };
  label: string;
  compute: { where: string; arms: number; runsPerArm: number | null; runs: number | null; hoursPerRun: number | null; hoursInAll: number | null };
  gpu: { type?: string; perRunUsd?: number; runs?: number | null; inAllUsd?: number | null; ratesChecked?: string; error?: string } | null;
}

export interface ResearchRecord {
  id: string;
  rootId: string;
  kind: string;
  version: number;
  lineage: string;
  replaces: string | null;
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  body: Record<string, any>;
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  verification: Record<string, any>;
  author: string;
  ticketId: string | null;
  profileId: string | null;
  model: string | null;
  createdAt: number;
  /** Its signature verifies: false for a row changed outside MROS. */
  verified: boolean;
  newest: boolean;
  ledger?: string;
  ledgerHistory?: LedgerVersion[];
  /** The claims it cites that have since been revised (R2.6's citation-version rule). */
  restsOnRevised?: string[];
  judgments: Judgment[];
  standing?: { standing: Standing; why: string };
  disagreements?: Disagreement[];
  reviews?: ClaimReview[];
  /** The Research Critic's newest assessment of the claim (level 3), when it made one. */
  critic?: { record: string; assessment: string } | null;
}

export interface PlanStep { seq: number; kind: string; stage: string; round: number; detail: Record<string, unknown>; at: number }

export interface Candidate {
  question: string;
  text: string | null;
  rank: number | null;
  ticket: string;
  ticketStatus: string;
  novelty: {
    established: boolean; why?: string; record?: string; version?: number; verdict?: string; downgraded?: { from: string; missing: string[] } | null;
    // Each field's venues, by name (a count in cards asked before R2.10).
    coverage?: { searches?: number; byField?: Record<string, number>; venuesByField?: Record<string, string[] | number>; readInFull?: number; chased?: number };
    /** R2.10: the judge's calls on the assessment: its coverage, with why, and its closest works' relevance. */
    judged?: { coverage: { verdict: string; reason: string | null } | null; relevance: Record<string, number> } | null;
  };
  quality: { state: string; pending?: number; unavailable?: string[]; held?: { claim: string; why: string }[]; requiresReview?: string[] } | null;
}

export interface PlanView {
  plan: { candidates?: number; rounds?: number; criteria?: unknown } & Record<string, unknown>;
  status: {
    state: string;
    stage?: string | null;
    outcome?: string;
    why?: string;
    diagnosis?: unknown;
    /** R3.7: a plan continued into R3: its continuation, whether its stage started, its round and part, where it stopped, and what waits only for your review. */
    continuation?: string;
    started?: boolean;
    round?: number | null;
    part?: unknown;
    stopped?: { stage: string; diagnosis: string; held: { claim: string; why: string }[] | null; at: number } | null;
    forReview?: string[] | null;
  };
  /** The plan's choice card: the whole approval, as GET /api/research/{root} sends it (U1.4: on the shared card). */
  card: (Omit<Approval, "subject"> & { subject: { round?: number; candidates?: Candidate[] } & Record<string, unknown> }) | null;
  steps: PlanStep[];
}

/** R2.10: rule 9 over the chain, from the question you chose to the newest design, as MROS computes it. */
export interface ChainView {
  holds: boolean;
  why?: string;
  question?: string;
  records: { record: string; kind: string; version: number; role: string }[];
  claims: {
    claim: string; version: number | null; kind: string | null; text: string | null; standing: Standing | null; passes: boolean; why: string; citedBy: string[];
    /** R3.7: only your review settles it; and, cited in a superseded version, its newest version by the same rule. */
    requiresReview?: boolean;
    newest?: { claim: string; version: number; passes: boolean; why: string } | null;
  }[];
  failing: number;
  problems: string[];
  outside: { record: string; kind: string; why: string }[];
}

/** R3.6: an objective's continuation into R3: its card, project, limits, and R2 as its card froze it. */
export interface ContinuationView {
  id: string;
  approval: string;
  plan: string;
  project: { id: string; name: string };
  limits: Record<string, number>;
  expiresAt: number;
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  r2: { design: string; review: string; question: string; chain: { holds: boolean; failing: number; problems: string[] }; used: Record<string, number>; reviews?: { review: string; claim: string }[] } & Record<string, any>;
  at: number;
  verified: boolean;
}

export interface ResearchObjectiveView { root: string; records: ResearchRecord[]; plan: PlanView | null; chain?: ChainView; continuation?: ContinuationView | null }

/** R3.6: what the continuation says of itself and of R2, in words. */
export function continuationLine(c: ContinuationView): string {
  const failing = c.r2.chain.failing;
  const problems = c.r2.chain.problems.length ? `, and ${c.r2.chain.problems.join("; ")}` : "";
  const chain = failing ? `${count(failing, "claim", "claims")} of its chain failing` : "its chain's claims passing";
  const r2 = `R2 stays as it ended, not complete: its design ${short(c.r2.design)}, ${chain}${problems}, frozen by the card`;
  const verified = c.verified ? "" : " Its record was changed outside MROS: what you approved can't be told.";
  const usd = Number(c.limits.usd ?? 0).toFixed(2);
  return "Continued into R3 at your card " + short(c.approval) + ", its project " + c.project.name + ", up to $" + usd + ". " + r2 + "." + verified;
}

/** A research objective, as the list of them gives it. */
/** After U1: `unreadable` is MROS's reason when it couldn't read the objective (its mandate missing, or changed
 *  outside MROS); the list then claims no state for it. */
export interface ResearchObjective { root: string; title: string; projectId: string | null; createdAt: number; state?: string | null; stage?: string | null; outcome?: string | null; unreadable?: string }

// ---- level 1: MROS's own check

const LINK: Record<string, string> = {
  verified: "verified",
  "quote-not-found": "quote not found in what MROS stored of it",
  unresolved: "names a paper this objective never retrieved",
  unavailable: "MROS couldn't check it",
};

/** A record's own check, as MROS made it: what MROS vouches for, and nothing more. */
export function levelOne(r: Pick<ResearchRecord, "kind" | "verification" | "verified">): string {
  if (!r.verified) return "Changed outside MROS: its signature doesn't verify, and nothing builds on it.";
  const s = String(r.verification?.status ?? "checked");
  if (s === "verified") return "MROS-verified: each link resolves to what this objective retrieved, and each quote is verbatim.";
  if (s === "unsupported") return "Unsupported: MROS couldn't verify its evidence.";
  return "Checked by MROS: its form, and the records it names.";
}

/** One link of its evidence, as MROS's own check found it. */
export function linkLine(l: LinkCheck): string {
  const what = l.source ?? l.run ?? l.record ?? "";
  // MROS numbers a record's links from 0; you read them from 1.
  let out = `Evidence ${l.link + 1}${what ? ` (${what})` : ""}: ${LINK[l.status] ?? l.status}`;
  if (l.status === "verified" && l.where) out += `, in ${l.where}`;
  if (l.abstractOnly) out += " (known only from its abstract)";
  if (l.status !== "verified" && l.why) out += `: ${l.why}`;
  return out;
}

// ---- level 2: MROS's claim judge, a model's judgment

const VERDICT: Record<string, Record<string, string>> = {
  support: { supports: "supports the claim", "partly-supports": "partly supports it: overstated", "does-not-support": "does not support it", contradicts: "contradicts it", uncertain: "uncertain: requires review" },
  relevance: { relevant: "relevant", "partly-relevant": "partly relevant", irrelevant: "irrelevant", uncertain: "uncertain: requires review" },
  coverage: { adequate: "coverage adequate", gaps: "coverage has gaps", uncertain: "uncertain: requires review" },
  soundness: { sound: "sound", unsound: "unsound", uncertain: "uncertain: requires review" },
};

const PASSAGE: Record<string, string> = {
  "reported-result": "a reported result",
  "authors-interpretation": "the authors' interpretation",
  "others-work": "another work's result",
  unclear: "unclear",
};

/** Who judged: always a model, never MROS's verification. */
export const JUDGE_LABEL = "MROS's claim judge: a model's judgment, not MROS's verification";

/** One of the judge's verdicts, in words, with whether it counts. */
export function judgmentLine(j: Judgment): string {
  const who = `${j.judge.model ?? "its judge"}${j.judge.promptVersion ? `, prompt ${j.judge.promptVersion}` : ""}`;
  let out: string;
  if (j.outcome !== "judged") {
    out = j.outcome === "refused" ? "not judged: its input addressed the judge, so it requires review" : "no verdict: the judge was unavailable, so it requires review";
  } else {
    const v = j.verdict?.verdict ?? "";
    out = VERDICT[j.aspect]?.[v] ?? v;
    if (j.aspect === "support" && j.verdict?.passageKind) out += `; the passage is ${PASSAGE[j.verdict.passageKind] ?? j.verdict.passageKind}`;
  }
  if (!j.judge.calibration) out += ". Not counted: no calibration of its judge holds";
  if (!j.verified) out += ". Changed outside MROS: not counted";
  return `${j.aspect} (${who}): ${out}.`;
}

// ---- level 3: the Research Critic, an agent

const ASSESSMENT: Record<string, string> = {
  supported: "supported",
  overstated: "overstated",
  unsupported: "unsupported",
  contradicted: "contradicted",
};

export function criticLine(c: ResearchRecord["critic"]): string {
  if (!c) return "The Research Critic hasn't assessed it.";
  return `The Research Critic (an agent) assessed it: ${ASSESSMENT[c.assessment] ?? c.assessment}.`;
}

// ---- what counts: a claim's standing

const STANDING: Record<Standing, string> = {
  supports: "Supported",
  overstated: "Overstated",
  "requires-review": "Requires review",
  "does-not-support": "Not supported by its passage",
  contradicts: "Contradicted by its passage",
  unsupported: "Unsupported by MROS's own check",
};

/** A standing as a word (U1.2's evidence chip): the standing's word, never its color. */
export function standingWord(s: ResearchRecord["standing"] | undefined): string | undefined {
  return s ? STANDING[s.standing] ?? s.standing : undefined;
}

export function standingLine(s: ResearchRecord["standing"]): string {
  if (!s) return "No standing yet.";
  return `${STANDING[s.standing] ?? s.standing}. ${capital(s.why)}.`;
}

export function standingTone(s: Standing | undefined): "good" | "warn" | "bad" | "muted" {
  if (s === "supports") return "good";
  if (s === "requires-review" || s === "overstated") return "warn";
  if (!s) return "muted";
  return "bad";
}

/** Where the Critic and the judge disagree: both said in the Critic's words, and whether it is resolved. */
export function disagreementLine(d: Disagreement): string {
  const critic = ASSESSMENT[d.critic.assessment] ?? d.critic.assessment;
  const judge = ASSESSMENT[d.judge] ?? d.judge;
  const state = d.resolved ? `Resolved: ${d.resolved}` : "Open: it requires review until the claim is revised or you review it";
  return `The Research Critic says ${critic}; the judge's verdict says ${judge}. ${state}.`;
}

export function reviewLine(r: ClaimReview): string {
  return `You reviewed it: ${ASSESSMENT[r.verdict] ?? r.verdict}${r.note ? ` (${r.note})` : ""}.`;
}

/** Your review's choices, as MROS takes them. */
export const REVIEW_VERDICTS = ["supported", "overstated", "unsupported", "contradicted"] as const;

// ---- novelty: never "novel"

export const NOVELTY: Record<string, string> = {
  "done-before": "Done before",
  "partly-explored": "Partly explored",
  "no-close-work-found": "No close prior work found",
  "insufficient-evidence": "Insufficient evidence to determine novelty",
};

export function noveltyLine(verdict: string | undefined, downgraded?: { from: string; missing: string[] } | null): string {
  const said = NOVELTY[verdict ?? ""] ?? "No verdict recorded";
  if (!downgraded) return said;
  return `${said}. MROS recorded it so, not “${NOVELTY[downgraded.from] ?? downgraded.from}”: ${downgraded.missing.join("; ")}`;
}

export function candidateNovelty(c: Candidate): string {
  if (!c.novelty.established) return `Novelty not established: ${c.novelty.why ?? "its assessment isn't done"}`;
  return noveltyLine(c.novelty.verdict, c.novelty.downgraded);
}

export function coverageLine(cov: Candidate["novelty"]["coverage"]): string {
  if (!cov) return "";
  // MROS's count, as the card gives it: each field's searches, and those at a venue.
  const venues = cov.venuesByField ?? {};
  const at = (v: string[] | number | undefined) => (Array.isArray(v) ? (v.length ? `, at ${v.join(", ")}` : "") : v ? `, ${v} at a venue` : "");
  const fields = Object.entries(cov.byField ?? {}).map(([f, n]) => `${f}: ${count(Number(n) || 0, "search", "searches")}${at(venues[f])}`);
  return `MROS's count: ${fields.length ? fields.join("; ") : "no field searched"}; ${cov.readInFull ?? 0} read in full; ${count(cov.chased ?? 0, "closest work", "closest works")} chased.`;
}

/** R2.10: the judge's calls on an assessment, as its card shows them: a model's judgment. */
export function judgedLine(j: Candidate["novelty"]["judged"]): string {
  if (!j) return "";
  const words = (v: string) => v.replace(/-/g, " ");
  const parts: string[] = [];
  if (j.coverage) parts.push(`The judge on its coverage: ${words(j.coverage.verdict)}${j.coverage.reason ? ` (${j.coverage.reason.trim().replace(/\.$/, "")})` : ""}`);
  const rated = Object.entries(j.relevance ?? {}).map(([v, n]) => `${n} ${words(v)}`);
  if (rated.length) parts.push(`on its closest works' relevance: ${rated.join(", ")}`);
  return parts.length ? `${parts.join("; ")}.` : "";
}

export function qualityLine(q: Candidate["quality"]): string {
  if (!q) return "";
  switch (q.state) {
    case "clear":
      return q.requiresReview?.length ? `Its claims, as the judge found them: none held; ${q.requiresReview.length} requiring review.` : "Its claims, as the judge found them: none held.";
    case "held":
      return `Held by the judge's verdicts: ${(q.held ?? []).map((h) => `${h.claim} (${h.why})`).join("; ")}.`;
    case "pending":
      return `Waiting for ${q.pending ?? 0} of the judge's verdicts.`;
    case "unavailable":
      return `The judge couldn't judge ${q.unavailable?.length ?? 0} of its claims: review them, or resume.`;
    default:
      return q.state;
  }
}

// ---- a design's figures, MROS's own

export function powerLine(f: DesignFigures | undefined): string {
  if (!f) return "No figures.";
  const p = f.power;
  if (!p.computed) return `No power figure: ${p.why ?? "MROS couldn't compute it"}. So it is ${f.label}.`;
  const v = (p.value ?? 0).toFixed(2);
  return `Power ${v}, MROS's figure by the exact noncentral t (${p.test}, α ${p.alpha}, ${p.sided}-sided, d ${(p.d ?? 0).toFixed(2)}, ${p.n} seeds an arm): ${f.label}.`;
}

export function computeLine(f: DesignFigures | undefined): string {
  if (!f) return "";
  const c = f.compute;
  const hours = c.hoursInAll == null ? "hours in all unknown" : `${round(c.hoursInAll)} h in all`;
  let out = `${hours}: ${c.runs ?? "?"} runs (${c.arms} arms × ${c.runsPerArm ?? "?"} seeds) of ${c.hoursPerRun ?? "?"} h, on ${c.where === "gpu" ? "a GPU" : "this Mac's CPU"}.`;
  if (f.gpu) {
    out += f.gpu.error ? ` Its GPU isn't priced: ${f.gpu.error}.` : ` On a GPU (${f.gpu.type}), by Modal's rates: $${(f.gpu.perRunUsd ?? 0).toFixed(2)} a run at most, $${(f.gpu.inAllUsd ?? 0).toFixed(2)} in all (MROS's figure).`;
  }
  return out;
}

// ---- predictions, as a hypothesis or a design's criteria state them

/** A structured prediction in words: absolute (`--predict`'s grammar) or comparative (judged from runs in R3). */
// eslint-disable-next-line @typescript-eslint/no-explicit-any
export function predictionLine(p: any): string {
  if (typeof p === "string") return p;
  if (!p || typeof p !== "object") return "none";
  if (p.form === "comparative") return `${p.metric}: ${p.arm} ${p.direction} than ${p.baseline} by more than ${p.margin}, over ${p.seeds} seeds, by ${p.test}`;
  if (p.form === "absolute") return `${p.metric} ${p.op} ${p.value}`;
  return JSON.stringify(p);
}

// ---- the plan

const STAGE: Record<string, string> = {
  survey: "the survey",
  novelty: "the novelty assessments",
  hypotheses: "the hypotheses",
  critique: "the critique",
  revision: "the revision",
  contribution: "the contribution check",
  "novelty-revision": "the novelty revision",
  design: "the design",
  "design-review": "the design review",
  "design-revision": "the design's revision",
  "design-rereview": "the design's second review",
  choice: "your choice",
  ended: "its end",
  // R3.7: R3's own stages, after its continuation.
  continued: "its continuation into R3",
  "r3-repair": "evidence repair",
  "r3-implementation": "the implementation",
  "r3-code-review": "the code review",
  "r3-pilot": "the pilot, on your card",
  "r3-design-revision": "the design's revision from the pilot",
  "r3-design-review": "the revised design's review",
  "r3-design-approval": "your design approval",
  "r3-experiment": "the confirmatory experiment, on your card",
  "r3-results": "MROS's result",
  "r3-analysis": "the analysis",
  "r3-decision": "the decision",
  "r3-write-up": "the write-up",
};

/** How a plan ended, in words. */
const OUTCOME: Record<string, string> = {
  "reviewed-design": "a reviewed design",
  "every-hypothesis-withdrawn": "every hypothesis withdrawn",
  "no-question-chosen": "no question chosen",
  "mandate-expired": "its mandate expired",
  cancelled: "cancelled",
  "documented-result": "a documented result",
};

export function stageName(stage: string | null | undefined): string {
  return stage ? STAGE[stage] ?? stage : "its next stage";
}

export function planLine(p: PlanView | null): string {
  if (!p) return "Not a research plan.";
  const s = p.status;
  switch (s.state) {
    case "working":
      return `Working: ${stageName(s.stage)}.`;
    case "waiting-for-your-choice":
      return "Waiting for your choice of question.";
    case "stopped":
      return `Stopped at ${stageName(s.stage)}.`;
    case "ended":
      return s.outcome ? `Ended: ${OUTCOME[s.outcome] ?? s.outcome}${s.why ? `. ${capital(s.why)}` : ""}.` : "Ended.";
    case "continued": {
      // R3.7: R3's plan, after its continuation.
      const at = `R3, ${stageName(s.stage)}${s.round && s.round > 1 ? `, round ${s.round}` : ""}`;
      if (s.stopped) return `${at}: stopped. ${capital(s.stopped.diagnosis)}.`;
      if (!s.started) return `${at}: it starts once its continuation's judgments land.`;
      return `${at}.`;
    }
    default:
      return s.state;
  }
}

const LEDGER: Record<string, string> = { proposed: "proposed", revised: "revised", withdrawn: "withdrawn" };

export function ledgerLine(v: LedgerVersion): string {
  let out = `Version ${v.version}: ${LEDGER[v.status] ?? v.status}`;
  if (v.answers) out += `, answering critique ${short(v.answers)}`;
  if (v.because?.length) out += `, because of ${v.because.map(short).join(", ")}`;
  return `${out}.`;
}

/** A record id as the view shows it: enough to tell it apart. */
export function short(id: string): string {
  return id.slice(0, 11);
}

export function count(n: number, one: string, many: string): string {
  return `${n} ${n === 1 ? one : many}`;
}

// ---- rule 9's chain (R2.10), as MROS computes it

export function chainLine(c: ChainView | undefined): string {
  if (!c) return "";
  if (c.why) return `Rule 9 can't be checked yet: ${c.why}.`;
  if (c.holds) {
    return `Rule 9 holds: each of the chain's ${count(c.claims.length, "claim", "claims")}, from the question you chose to the reviewed design, passes MROS's own check and is judged "supports" by the calibrated judge, or by you.`;
  }
  const parts = [...(c.failing ? [count(c.failing, "claim fails", "claims fail")] : []), ...c.problems];
  return `Rule 9 doesn't hold yet: ${parts.join("; ")}.`;
}

export function chainClaimLine(c: ChainView["claims"][number]): string {
  // R3.7: a claim cited in a superseded version: whether its newest version passes.
  const newest = c.newest ? `; its newest version, ${short(c.newest.claim)}, ${c.newest.passes ? "passes" : `fails: ${c.newest.why}`}` : "";
  return `${c.passes ? "Passes" : "Fails"}: ${c.why}${newest}${c.citedBy.length ? ` (cited by ${c.citedBy.map(short).join(", ")})` : ""}.`;
}

// ---- R3's records of MROS's own (R3.7): its pilot's figures, its results, obstacles, and the decisions on them

// eslint-disable-next-line @typescript-eslint/no-explicit-any
type Body = Record<string, any>;

/** The pilot's figures, MROS's own: per metric, each arm's mean (its spread and count), exploratory. */
export function pilotLines(body: Body): string[] {
  const out: string[] = [];
  for (const [metric, f] of Object.entries(body.figures ?? {}) as [string, Body][]) {
    const arms = (f.arms ?? []).map((a: Body) => (a.mean == null ? `${a.arm} no values` : `${a.arm} ${Number(a.mean).toFixed(4)} (sd ${a.sd == null ? "–" : Number(a.sd).toFixed(4)}, n ${a.n}${a.censored ? `, ${a.censored} censored` : ""})`));
    out.push(`${metric}: ${arms.join("; ")}; lowest mean ${f.lowestMean ?? "none"}, highest ${f.highestMean ?? "none"}`);
  }
  return out;
}

/** MROS's result: each hypothesis's status by its rule, and each test's, from its own logs. */
export function resultLines(body: Body): string[] {
  const out: string[] = [];
  for (const [lineage, h] of Object.entries(body.hypotheses ?? {}) as [string, Body][]) out.push(`The hypothesis ${short(lineage)}: ${h.status}.`);
  for (const t of (body.tests ?? []) as Body[]) {
    const p = typeof t.p === "number" ? `, p ${t.p.toPrecision(3)}` : "";
    out.push(`Test ${t.name}: ${t.status}${p}.`);
  }
  return out;
}

/** A decision on MROS's result: accepted, or the obstacle it names and its recovery. */
export function decisionLine(body: Body): string {
  if (body.verdict === "accept") return "Accepts MROS's result.";
  const o = body.obstacle ?? {};
  return `Recovers: ${String(o.kind ?? "an obstacle").replace(/-/g, " ")}, by ${String(o.recovery ?? "?").replace(/-/g, " ")}.`;
}

/** An obstacle, as MROS recorded it: operational only, its recovery, and whether it was injected. */
export function obstacleLine(body: Body): string {
  const injected = body.injected ? ` Injected, on your card${body.card ? ` ${short(String(body.card))}` : ""}.` : "";
  return `${capital(String(body.kind ?? "").replace(/-/g, " "))}, its recovery ${String(body.recovery ?? "").replace(/-/g, " ")}${body.outcome ? `: ${body.outcome}` : ""}.${injected}`;
}

/** R3.9: the facts R3's three statuses rest on, as MROS recorded them beside its end. Never whether
 * each is met: that is your call. */
export function factsLines(f: Body): { status: string; lines: string[] }[] {
  const s: Body = f.S ?? {};
  const sLines: string[] = [];
  for (const r of (s.results ?? []) as Body[]) {
    const hs = Object.entries(r.hypotheses ?? {}).map(([l, st]) => `the hypothesis ${short(l)} ${String(st)}`);
    const ts = ((r.tests ?? []) as Body[]).map((t) => `test ${String(t.test)} ${String(t.status)}`);
    sLines.push(`MROS's result ${short(String(r.result))}, its run ${short(String(r.run ?? ""))}: ${[...hs, ...ts].join("; ") || "nothing tested"}.`);
  }
  if (s.report?.commit) sLines.push(`Its write-up, REPORT.md, committed at ${String(s.report.commit).slice(0, 12)}.`);
  const rule9 = (name: string, v: Body | undefined) => {
    if (!v) return;
    const failing = (v.failingClaims ?? []) as Body[];
    const review = failing.filter((c) => c.requiresReview).length;
    const why = failing.length ? `, ${count(failing.length, "claim", "claims")} failing${review ? `, ${review} of them needing only your review` : ""}` : "";
    sLines.push(`Rule 9 over ${name}: ${v.holds ? "holds" : "doesn't hold"}${why}.`);
  };
  rule9(`the design's chain${s.rule9?.design?.design ? ` (the design ${short(String(s.rule9.design.design))})` : ""}`, s.rule9?.design);
  rule9("the interpretation (the analysis's, decision's and write-up's claims)", s.rule9?.interpretation);
  const o: Body = f.O ?? {};
  const oLines: string[] = [];
  if (o.none) oLines.push(`${capital(String(o.none))}.`);
  for (const x of (o.obstacles ?? []) as Body[]) oLines.push(`Obstacle ${short(String(x.record))}: ${obstacleLine(x)}`);
  for (const i of (o.injections ?? []) as Body[]) {
    oLines.push(`Your injection card ${short(String(i.card))}, into the run ${short(String(i.run))}: ${i.tookEffect ? "it stopped a shard" : "it took no effect"}; ${i.namedByADecision ? "a decision named it" : "no decision named it, so it has no recovery"}.`);
  }
  const h: Body = f.H ?? {};
  const hLines: string[] = [];
  if (h.none) hLines.push(`${capital(String(h.none))}.`);
  for (const r of (h.taskbench ?? []) as Body[]) hLines.push(`TaskBench on ${String(r.profile)}: its run ${short(String(r.run))}, ${String(r.outcome)}.`);
  for (const a of (h.adoptions ?? []) as Body[]) hLines.push(`${capital(String(a.kind))}: ${String(a.profile)} at ${short(String(a.version))}${a.verified ? "" : ". Its record doesn't verify"}.`);
  return [
    { status: "S, the scientific workflow", lines: sLines },
    { status: "O, obstacle recovery", lines: oLines },
    { status: "H, live Harness² improvement", lines: hLines },
  ];
}

// ---- helpers

/** The newest version of each lineage of a kind, in the order they were first written. */
export function newestOf(records: ResearchRecord[], kind: string): ResearchRecord[] {
  return records.filter((r) => r.kind === kind && r.newest).sort((a, b) => a.createdAt - b.createdAt);
}

export function byId(records: ResearchRecord[], id: string): ResearchRecord | undefined {
  return records.find((r) => r.id === id);
}

function capital(s: string): string {
  return s ? s[0].toUpperCase() + s.slice(1) : s;
}

function round(n: number): string {
  return Number.isInteger(n) ? String(n) : n.toFixed(1);
}

// ---- U2.1: a plan's stages in order, for its workflow strip (docs/U2-1-OVERVIEW.md §2)

/** One stage of a plan's strip: its id, a short label, and whether only some plans take it. */
export interface StripStage { id: string; label: string; conditional?: boolean }

/** R2's stages in the server's order (src/engine/research_plan.rs, `STAGES`), with your choice of question
 *  after the novelty assessments: the server numbers it 3 without listing it. tests/u21.test.ts checks these
 *  ids against the server's, so the two can't drift. */
export const R2_STAGES: StripStage[] = [
  { id: "survey", label: "Survey" },
  { id: "novelty", label: "Novelty" },
  { id: "choice", label: "Your choice" },
  { id: "hypotheses", label: "Hypotheses" },
  { id: "critique", label: "Critique" },
  { id: "revision", label: "Revision" },
  { id: "contribution", label: "Contribution check" },
  { id: "novelty-revision", label: "Novelty revision", conditional: true },
  { id: "design", label: "Design" },
  { id: "design-review", label: "Design review" },
  { id: "design-revision", label: "Design revision", conditional: true },
  { id: "design-rereview", label: "Design re-review", conditional: true },
];

/** R3's stages in the server's order (src/engine/r3_plan.rs, `STAGES`). */
export const R3_STAGES: StripStage[] = [
  { id: "r3-repair", label: "Evidence repair" },
  { id: "r3-implementation", label: "Implementation" },
  { id: "r3-code-review", label: "Code review" },
  { id: "r3-pilot", label: "Pilot" },
  { id: "r3-design-revision", label: "Design revision" },
  { id: "r3-design-review", label: "Design review" },
  { id: "r3-design-approval", label: "Your approval" },
  { id: "r3-experiment", label: "Experiment" },
  { id: "r3-results", label: "Results" },
  { id: "r3-analysis", label: "Analysis" },
  { id: "r3-decision", label: "Decision" },
  { id: "r3-write-up", label: "Write-up" },
];

/** A stage on the strip, as the shared diagram draws it (components/TechDiagram.tsx). */
export interface StripNode { id: string; label: string; status: string; statusLabel: string; planned: boolean }

/** A plan's stages, each done, current or to come, from its own view: the stage it's at (or stopped at), and
 *  the stages it has taken, so a conditional stage shows only once taken. A plan continued into R3 shows R2's
 *  stages as one finished group, then R3's. A stage the lists don't know leaves every stage unmarked as
 *  current, rather than guessing. */
export function planStrip(p: PlanView): StripNode[] {
  const s = p.status;
  const taken = new Set(p.steps.map((x) => x.stage));
  if (p.steps.some((x) => x.kind === "chosen")) taken.add("choice");
  const r2 = R2_STAGES.filter((x) => !x.conditional || taken.has(x.id));
  const done = (x: StripStage): StripNode => ({ id: x.id, label: x.label, status: "done", statusLabel: "done", planned: false });
  const toCome = (x: StripStage): StripNode => ({ id: x.id, label: x.label, status: "queued", statusLabel: "to come", planned: true });
  const lay = (list: StripStage[], at: number, current: Omit<StripNode, "id" | "label" | "planned">): StripNode[] =>
    list.map((x, i) => (at < 0 ? (taken.has(x.id) ? done(x) : toCome(x)) : i < at ? done(x) : i === at ? { id: x.id, label: x.label, planned: false, ...current } : toCome(x)));
  if (s.state === "continued") {
    const at = R3_STAGES.findIndex((x) => x.id === (s.stopped?.stage ?? s.stage));
    const current = s.stopped ? { status: "blocked", statusLabel: "stopped" } : s.started ? { status: "running", statusLabel: "working" } : { status: "waiting", statusLabel: "starting" };
    // R2 as one node, "R2"; its count of stages in the words a screen reader hears.
    return [{ id: "r2", label: "R2", status: "done", statusLabel: `its ${r2.length} stages done`, planned: false }, ...lay(R3_STAGES, at, current)];
  }
  // An ended plan may have ended early: the stages it took are done, the rest never reached.
  if (s.state === "ended") return r2.map((x) => (taken.has(x.id) ? done(x) : { id: x.id, label: x.label, status: "cancelled", statusLabel: "not reached", planned: true }));
  if (s.state === "waiting-for-your-choice") return lay(r2, r2.findIndex((x) => x.id === "choice"), { status: "waiting", statusLabel: "waits for you" });
  const current = s.state === "stopped" ? { status: "blocked", statusLabel: "stopped" } : { status: "running", statusLabel: "working" };
  return lay(r2, r2.findIndex((x) => x.id === s.stage), current);
}

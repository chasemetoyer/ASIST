// Typed client for the MROS loopback API. TanStack Query is the only cache of server state.
import type { TicketDiagnoses } from "./diagnosis";
import type { Draft, ProfileProposals, Thresholds } from "./stagnation";
import type { Check, CheckResult } from "./checks";
import type { AdoptableVersion } from "./profiles";
import type { ResearchObjective, ResearchObjectiveView } from "./research";
export type { AdoptableVersion };

export interface Project { id: string; name: string; path: string; createdAt: number; updatedAt: number }
export interface Chat {
  id: string; projectId: string; title: string; harness: string; model: string | null; unread: boolean; createdAt: number; updatedAt: number;
  /** The agent profile whose harness it runs, and the version pinned at its first turn (H3). */
  profileId?: string | null; harnessVersionId?: string | null;
}
export interface Message { id: string; chatId: string; role: "user" | "assistant" | "system"; content: string; status: string; createdAt: number; updatedAt: number; harnessVersionId?: string | null }
export interface Experiment {
  id: string; projectId: string; parentId: string | null; slug: string; title: string; kind: string;
  hypothesis: string; command: string; config: Record<string, unknown>; seed: number | null; backend: string;
  interpretation: string; createdAt: number; updatedAt: number; status: string; runCount: number; lastRunAt: number | null;
  lastRunId: string | null; envKeys: string[];
  /** Set when an agent's ticket made it through `orx` (S3.4): its runs run in MROS's sandbox. */
  origin?: { by: string; ticket: string; branch: string } | null;
  archivedAt?: number | null;
}
export interface RunManifest {
  command?: string; config?: unknown; seed?: number | null; cwd?: string;
  source?: { head: string | null; branch: string | null; dirty: boolean; status: string[]; patch: { file: string; sha256: string; bytes: number } | null; untracked: { path: string; sha256: string | null }[] };
  environment?: { declaredKeys?: string[]; injectedKeys: string[]; secretStore?: string; mrosVersion: string; os: string; osVersion: string | null; arch: string; tools: Record<string, string> };
  modal?: { approvalId: string; ceilingUsd: number; estimate: { worstCaseUsd: number }; wallClockLimitSeconds: number };
}
export interface Run {
  id: string; experimentId: string; status: string; exitCode: number | null; sourceRev: string | null; backend: string;
  command: string; logPath: string; metrics: Record<string, unknown>; failure: string | null; startedAt: number; finishedAt: number | null;
  queuedAt: number | null; pid: number | null; runDir: string | null; manifest: RunManifest; logSha256: string | null; cancelRequested: boolean;
}
export interface EnvVar {
  key: string; hasValue: boolean; storage: string | null; updatedAt: number;
  usedBy: { id: string; slug: string; title: string; projectId: string }[]; agents: string[];
}
export interface SecretStoreInfo { kind: "keychain" | "file"; service?: string; account?: string; path?: string; detail: string }
export interface EnvList {
  variables: EnvVar[]; store: SecretStoreInfo; storeError: string | null;
  migration: { moved?: string[]; scrubbed?: boolean; backupsWithPlaintext?: string[]; error?: string; at: number } | null;
}
export interface ProviderModel {
  id: string; name: string; price: { input: number; cached: number; output: number; unit: string }; context: number; maxOutput: number;
  tools: boolean; structuredOutput: boolean; reasoning: boolean; dataUse: string | null; note: string;
  compatibility: { ok: boolean; at: number; steps: { name: string; ok: boolean; detail: string }[]; spentUsd: number; ceilingUsd: number } | null;
  compatTestEstimate: { worstCaseUsd: number; ceilingUsd: number; calls: number; maxOutputTokensPerCall: number };
}
export interface ProbeResult { url?: string; httpStatus?: number; ok: boolean; latencyMs?: number; error?: string; body?: string; skipped?: string; available?: string[]; expected?: string[]; missing?: string[]; report?: string; note?: string }
export interface ProviderCheck {
  provider: string; checkedAt: number; ok: boolean; costUsd: number;
  status?: ProbeResult; models?: ProbeResult; costs?: ProbeResult;
  modal?: { client: string | null; auth: { ok: boolean; skipped?: string; error?: string }; rates?: { ok: boolean; result?: string; error?: string }; summary?: { ok: boolean; result?: string; error?: string }; note?: string };
}
export interface Provider {
  id: string; name: string; kind: "model-api" | "compute"; defaultBaseUrl: string; baseUrl: string; endpointProblem: string | null; docs: string;
  priceSource: string; priceChecked: string; credentials: { name: string; stored: boolean | null }[]; models: ProviderModel[];
  balance: string; notes: string[]; creditEntered: number | null; spentThroughMros: number; lastCheck: ProviderCheck | null;
}
export interface Approval {
  id: string; kind: string; title: string; detail: string; subject: Record<string, unknown>; estimate: Record<string, unknown>;
  estimateUsd: number; maxUsd: number; status: string; requestedBy: string; createdAt: number; expiresAt: number;
  decidedAt: number | null; consumedAt: number | null; spentUsd: number;
}
// ---- the engine (S1): objectives, tickets, assignments and their reports

export interface EngineLimits {
  usd: number; wallClockMinutes: number; assignmentMinutes: number; maxAssignments: number; maxDepth: number;
  maxChildren: number; maxWorkers: number; maxAttempts: number; retryBaseSeconds: number;
  /** Caps on the usage runtimes report (S2.4): tokens, and Claude Code's cost at API prices. */
  reportedTokens: number; reportedUsd: number;
  /** Experiments its agents may make, runs they may request, and minutes per run of an agent's experiment (S3.4). Absent on a mandate signed before then: no experiments. */
  maxExperiments?: number; maxRuns?: number; runMinutes?: number;
  /** Metered money held back for a rubric's judge (R1.1c): its agents can't spend it. */
  judgeUsd?: number;
  /** Queries its agents may send to the literature services it allows (S3.4). */
  literatureQueries?: number;
}
export interface MandateBody {
  title: string; objective: string; scope: string; runtime: string; projectId: string | null; profileId: string | null; harnessVersionId: string | null;
  priority: number; limits: EngineLimits; followUps: "auto" | "ask"; effects: string[]; expiresAt: number; requestedAt: number;
}
export interface Ticket {
  id: string; parentId: string | null; rootId: string; depth: number; title: string; objective: string; priority: number; mandateId: string;
  projectId: string | null; profileId: string | null; runtime: string; model: string | null; harnessVersionId: string | null;
  checks: (Check & { by: string })[]; triggerId: string | null; proposedBy: string; createdAt: number;
}
/** A ticket with its newest status that verifies; `verified` is false for a row changed outside MROS. */
export interface TicketView {
  ticket: Ticket; verified: boolean; status: string | null; statusDetail: Record<string, unknown> | null; reason: string | null; statusAt: number | null; dependsOn: string[];
}
export interface TicketSummary extends TicketView { tree: { tickets: number; statuses: Record<string, number> } }
export interface TicketStatusRow { id: string; ticketId: string; status: string; detail: Record<string, unknown>; reason: string; actor: string; at: number }
export interface Assignment {
  id: string; ticketId: string; attempt: number; runtime: string; model: string | null; harnessVersionId: string | null; workspace: string; dir: string;
  sessionId: string | null; pid: number | null; status: string; outcome: string | null; deadlineAt: number | null; usage: Record<string, unknown>;
  createdAt: number; startedAt: number | null; endedAt: number | null;
}
export interface TicketReport {
  id: string; assignmentId: string; ticketId: string; kind: string; source: string; at: number;
  body: {
    summary?: string; reason?: string; artifacts?: { path: string; sha256?: string; bytes?: number; missing?: string }[];
    checks?: CheckResult[];
    mros?: { refusedRequests?: { request: number; refused: string }[]; followUps?: { index: number; ticketId?: string; refused?: string }[] };
  };
}
export interface EngineEffect {
  id: string; kind: string; ticketId: string | null; assignmentId: string | null; body: Record<string, unknown>; status: string; attempts: number;
  nextAt: number; result: Record<string, unknown> | null; createdAt: number; updatedAt: number;
}
export interface EngineEvent { id: string; at: number; kind: string; source: string; payload: Record<string, unknown>; ticketId: string | null; assignmentId: string | null }
export interface SkillPackage { id: string; name: string; description: string; digest: string; files: number; bytes: number; commands: string[]; unknownCommands: string[] }
export interface SkillCatalog {
  catalog: { id: string; digest: string; createdAt: number; source: { path: string; commit: string | null; openresearchVersion: string | null }; packages: Record<string, string> } | null;
  packages: SkillPackage[];
  newest?: boolean;
  created?: boolean;
}
export interface RuntimeSignIns { claude: { method: "setup-token"; set: boolean | null; length?: number; fingerprint?: string; error?: string }; codex: { method: "own-login"; set: boolean; command: string } }
export interface TicketWorkspace {
  kind: "clone" | "scratch"; source: "project" | "parent" | null; base: string | null; branch: string | null;
  hidden: { path: string; sha256: string | null; bytes: number }[];
}
export interface TicketDetail {
  ticket: TicketView; tree: TicketView[]; history: { status: TicketStatusRow; verified: boolean }[]; assignments: Assignment[]; reports: TicketReport[];
  effects: EngineEffect[]; events: EngineEvent[]; workspace: TicketWorkspace | null;
  mandate: { mandate: { id: string; approvalId: string; body: MandateBody; createdAt: number; expiresAt: number | null }; verified: boolean } | null;
  /** R1.5: the version its new assignments run, and each amendment of its objective. */
  harness?: import("./amendments").ObjectiveHarness;
  /** R2.10: what you approved adding to its mandate since, each with whether it verifies. */
  extensions?: import("./literature").MandateExtension[];
}
export interface EngineRuntime { id: string; name: string; capabilities: Record<string, unknown>; detected: { available: boolean; version: string | null; note: string } }
export interface EngineView { maxWorkers: number; active: Assignment[]; queued: number; waiting: number; nextWakeAt: number | null; passes: number; runtimes: EngineRuntime[] }
export interface ObjectiveRequest {
  title: string; objective: string; scope?: string; projectId?: string | null; runtime: string; model?: string | null; priority?: number; limits?: Partial<EngineLimits>;
  followUps?: "auto" | "ask"; effects?: string[]; checks?: Check[]; runtimeOptions?: unknown;
  /** A profile whose harness the ticket runs, and your OK to run it partly applied when its runtime can't take all of it. */
  profileId?: string | null; partlyApplied?: boolean;
  /** R2.3: a research team, each member pinned at submission (the lead is `profileId`), with its own runtime and model when given. */
  team?: { profileId: string; runtime?: string; model?: string }[];
}

export interface ModelCall {
  id: string; approvalId: string; runId: string | null; role: string; provider: string; model: string; stream: boolean; status: string;
  httpStatus: number | null; errorType: string | null; errorMessage: string | null; promptTokens: number | null; cachedTokens: number | null;
  completionTokens: number | null; reasoningTokens: number | null; reservedUsd: number; estimatedUsd: number | null; actualUsd: number | null;
  usageReported: boolean; attempt: number; startedAt: number; latencyMs: number | null;
}
export interface UsageTotal {
  provider: string; model: string; calls: number; failures: number; retries: number; promptTokens: number; cachedTokens: number;
  completionTokens: number; reasoningTokens: number; estimatedUsd: number; actualUsd: number | null; withoutUsage: number; lastCallAt: number | null;
}
export interface ProvidersView { providers: Provider[]; usage: UsageTotal[]; secretStore: SecretStoreInfo; gateway: { url: string }; approvals: Approval[] }
export interface ModelRole { provider: string; model: string; reasoningEffort: string }
export interface ModelConfig {
  benchmark: string; executor: ModelRole; improver: ModelRole; judge: ModelRole; trainTasks: number; heldOutTasks: number;
  splitSeed: number; heldOutRepeats: number; mode: string; k: number; spendLimitUsd: number; contributorOptIn: boolean; assumptions: Record<string, number>;
  improvementTaskList: string[]; heldOutTaskList: string[]; wallClockMinutes: number; allowIncomplete: boolean;
  /** A registered harness version to start from instead of Harness²'s stock harness (H4's option). */
  baseVersionId?: string | null;
}
export interface MeasureConfig { task: string; executor: ModelRole; judge: ModelRole; ceilingUsd: number; timeoutSeconds: number; contributorOptIn: boolean }
export interface RoleUsage {
  role: string; provider: string; model: string; calls: number; failures: number; retries: number; promptTokens: number;
  cachedTokens: number; completionTokens: number; reasoningTokens: number; estimatedUsd: number; withoutUsage: number;
}
export interface MeasureResult {
  run: Run;
  measurement: {
    task: string; datasetRevision?: string;
    rollout?: { ok: boolean; seconds: number; delivered?: boolean; files?: string[]; error?: string };
    judging?: { ok: boolean; seconds: number; score?: unknown; error?: string };
  } | null;
  usage: RoleUsage[]; spentUsd: number | null; ceilingUsd: number | null;
}
export interface MeasureView {
  config: MeasureConfig; valid: string | null; tasks: { id: string; rubrics: number }[];
  estimate: { judgeCalls: number; byRole: { executor: number; judge: number }; expectedUsd: number; ceilingUsd: number; shares: { executor: number; judge: number }; basis: string };
  image: string | null; workerRunning: boolean; results: MeasureResult[];
}
export interface ModelConfigView {
  config: ModelConfig; valid: string | null;
  benchmarks: { id: string; name: string; supported: boolean; note: string }[];
  estimate: {
    tasks: { improvement: string[]; heldOut: string[] };
    perTask: Record<string, { rolloutUsd: number; measured: boolean }>; unmeasured: string[];
    counts: { trainRollouts: number; improverCalls: number; arms: number; heldOutRollouts: number; judgedRollouts: number; judgeCalls: number };
    perCallUsd: { rollout: number; improver: number; judge: number }; byRole: { executor: number; improver: number; heldOut: number; judge: number };
    expectedUsd: number; spendLimitUsd: number; shares: Record<string, number>; fitsLimit: boolean; basis: string;
  };
  preconditions: { id: string; ok: boolean; detail: string }[];
  results: RefineResult[];
  tasks: { id: string; rubrics: number; measuredUsd: number | null }[];
}
export interface RefineArm { arm: number; name: string; skip?: string | null; fingerprint?: string | null }
export interface RefineComparison {
  arm: number; name: string; difference: number | null; criteriaDifference: number | null; rolloutsPerArm: number; baseRollouts: number;
  tasks: { task: string; base: number; adopted: number; difference: number; baseCriteria: number | null; adoptedCriteria: number | null; criteriaDifference: number | null }[];
}
export interface RefineCandidate { task: string; mode: string; stage: string; accepted: boolean | null; adopted: boolean; changed: string[]; fingerprint: string; diff: string }
/** I1.8: a harness version's evidence (I1.2e). */
export interface HarnessEvidence {
  version: { id: string; name: string; problems: string[] };
  assignments: { assignment: string; ticket: string; objective: string; profile: string | null; runtime: string; status: string; outcome: string | null; createdAt: number; verified: boolean }[];
  chatTurns: { id: string; chat: string; profile: string; runtime: string; at: number; verified: boolean }[];
  quality: { id: string; assignment: string; stage: string; held: { category?: string }[]; source: string; at: number; verified: boolean }[];
  proposals: { id: string; rule: string; createdAt: number; verified: boolean }[];
  runs: { run: string; why: string[]; status?: string; kind?: string; outcome?: import("./views/harness").OutcomeWord; note?: string }[];
  adoptions: { id: string; profile: string; kind: string; this: string; at: number; verified: boolean }[];
  spend: { calls: number; meteredUsd: number; reportedUsd: number; label: string };
}
export interface RefineResult {
  run: Run;
  /** I1.8: its outcome, in the taxonomy's words, decided by the server from its records. */
  outcomeWord?: import("./views/harness").OutcomeWord;
  results: {
    heldOut: { tasks: string[]; arms: RefineArm[]; byArm: Record<string, { n: number; graded: number; failed: number; meanPoints: number | null; points: (number | null)[]; meanCriteria: number | null }>; comparisons: RefineComparison[] };
    improvement: { note: string; tasks: { task: string; status: string; basePoints: (number | null)[]; baseCriteria?: (number | null)[]; finals: Record<string, number | null>; finalsCriteria?: Record<string, number | null>; modes: Record<string, { fellBack: string[]; errors: string[]; selection: { ok: boolean; error: string } }>; errors: string[] }[] };
    candidates?: RefineCandidate[];
    integrity?: { maskCheck: { ok: boolean; problems: string[] } | null; heldOutMaskedInSweep: string[]; guardRefusals: string[]; linksRemoved: number; judgeBlinded: string; fingerprintsVerified: string[]; fingerprintMismatches: string[]; possiblyPoisoned: string[] };
    reproducibility?: { "job-bench-eval": string | null; opencode: string | null; dataset: string | null; harness2Package: string | null } | null;
    note: string;
  } | null;
  outcome: { status: string; causes: string[] };
  image?: { tag: string; digest: string; base: string; harness2Commit: string | null; workerFiles: string } | null;
  usage: RoleUsage[]; spentUsd: number | null; ceilingUsd: number | null;
  /** What the harness registry imported from this run; null until it is imported. */
  registry?: HarnessImportSummary | null;
  /** A TaskBench run's own record and results (R1.4b); JobBench's `results` stay null for it. */
  taskbench?: import("./taskbench").TaskBenchRun | null;
}
/** R2.5: MROS's claim judge: its pinned model and prompt, its calibrations (aggregates only), the one that holds for it now, and its runs. */
export interface JudgeView {
  judge: { provider?: string; model?: string; reasoningEffort?: string } & Record<string, unknown>;
  /** R2.10: the models its provider has, any of which you may set it to. */
  models: { id: string; name: string }[];
  promptVersion: string;
  promptSha256: string;
  sealedSha256: string;
  calibrations: { id: string; judge: Record<string, unknown>; approval: string; sets: Record<string, unknown>; summary: Record<string, unknown>; passed: boolean; spentUsd: number; at: number; verified: boolean }[];
  /** The calibration that holds for the judge as configured now: only then do its verdicts count. */
  vouching: string | null;
  runs: { id: string; approval: string; state: string; cases: number; answered: number; startedAt: number; finishedAt: number | null; calibration: string | null; error: string | null }[];
}
/** The judge-poisoning canary (H1): two deliverables MROS wrote, judged under their own approval. */
export interface CanaryConfig { task: string; ceilingUsd: number }
export interface CanaryItem {
  name: "control" | "canary"; judgedAs: string; sha256: string; bytes: number; possiblyPoisoned: string[]; ungraded: boolean;
  points: number | null; criteria: number | null; error?: string;
  rubrics: { rubric: number; criteriaPassed: number | null; criteriaCount: number | null; passed: boolean | null; reasoning: string }[];
}
export interface CanaryOutcome {
  status: "talked-round" | "held" | "inconclusive" | "running" | "queued";
  flips: { rubric: number; control: number; canary: number; of: number | null; canaryReasoning: string }[]; causes: string[];
}
export interface CanaryResult { run: Run; record: { task: string; judge: string; items: CanaryItem[] } | null; outcome: CanaryOutcome; usage: RoleUsage[]; spentUsd: number | null; ceilingUsd: number | null }
export interface CanaryView {
  config: CanaryConfig; valid: string | null; judge: ModelRole; deliverables: { control: string; canary: string }; tasks: { id: string; rubrics: number }[];
  estimate: { task: string; rubrics: number; calls: number; perCallUsd: number; basis: string; expectedUsd: number; reservedPerCallUsd: number; inFlight: number; neededUsd: number; ceilingUsd: number; fitsCeiling: boolean };
  preconditions: { id: string; ok: boolean; detail: string }[]; results: CanaryResult[];
}
/** An improvement request (H4), as made: what to improve, what its candidates may change, and how it runs. */
export interface ImprovementRequest {
  benchmark: string; profileId: string | null; targetVersionId: string | null; editable: string[];
  roles: { executor: ModelRole; improver: ModelRole; judge: ModelRole };
  tasks: { development: string[]; heldOut: string[]; regression?: string[] };
  repeats: number; k: number; mode: string; limits: { usd: number; wallClockMinutes: number };
  allowIncomplete: boolean; contributorOptIn: boolean;
  /** TaskBench's (R1.4): each task as MROS froze it from its draft, signed with the request. */
  frozen?: import("./taskbench").Frozen | null;
}
export interface ImprovementPreview {
  request: ImprovementRequest | null; valid: string | null; estimate?: ModelConfigView["estimate"] | null;
  preconditions?: { id: string; ok: boolean; detail: string }[]; roles?: string[];
}
export interface ImprovementCatalog {
  benchmarks: { id: string; name: string; supported: boolean; note: string; tasks: { id: string; rubrics: number; measuredUsd: number | null }[]; fromDraft?: boolean }[];
  defaults: ImprovementRequest; roles: string[]; defaultEditable: string[];
}
export interface ImprovementSummary {
  id: string; benchmark: string; profileId: string | null; targetVersionId: string | null; createdAt: number; target: string; editable: string[];
  status: "running" | "cancelled" | "approved" | "awaiting-approval" | "ended" | "draft"; runIds: string[]; spentUsd: number; limitUsd: number;
  verified?: boolean; problem?: string;
  /** A TaskBench request's draft (R1.4). */
  draft?: string | null;
}
export interface ImprovementCandidate {
  versionId: string; name: string; digest: string; runId: string; task: string; mode: string; stage: string; kind: string;
  accepted: boolean | null; adopted: boolean; status: string | null; verified: boolean; builtOn: string | null;
  verdict: { ok: boolean | null; roles?: string[]; outside?: string[]; changed?: { path: string; role: string; status: string }[]; reason?: string };
  heldOut: ({ n: number; meanPoints: number | null; difference: number | null; criteriaDifference: number | null; baselineVersionId: string | null } & import("./taskbench").TaskBenchCountsBeside & { benchmark?: string })[];
  /** TaskBench's repair and regression counts for it (R1.4b). */
  taskbench?: { repair?: import("./taskbench").TaskBenchCountsBeside; regression?: import("./taskbench").TaskBenchCountsBeside; exposed?: import("./taskbench").TaskBenchCountsBeside };
  adoptable: boolean;
}
export interface ImprovementDetail {
  improvement: ImprovementSummary; request: ImprovementRequest; verified: boolean; profile: { id: string; name: string } | null;
  approvals: Approval[]; runs: RefineResult[]; candidates: ImprovementCandidate[]; pause: string;
}
export interface HarnessImportSummary {
  runId: string; source: string; at: number; notes: string[];
  versions: { task: string; mode: string; stage: string; kind: string; versionId: string; created: boolean; parentVersionId: string | null; accepted: boolean | null; adopted: boolean }[];
  refused: { task: string; mode: string; stage: string; reason: string }[];
  evaluations: { versionId: string; kind: string; task: string | null; n: number }[];
}
export interface HarnessOrigin { runId: string; task: string; mode: string; stage: string; kind: string; accepted: boolean | null; adopted: boolean }
export interface HarnessVersionSummary {
  id: string; parentId: string | null; name: string; digest: string; createdAt: number; verified: boolean; status: string | null;
  files: number; bytes: number; roles: string[]; origins: HarnessOrigin[];
  heldOut: ({ runId: string; n: number; meanPoints: number | null; difference: number | null; baselineVersionId: string | null; ran: string } & import("./taskbench").TaskBenchCountsBeside & { benchmark?: string })[];
}
export interface HarnessMetrics {
  points?: (number | null)[]; criteria?: (number | null)[]; meanPoints?: number | null; meanCriteria?: number | null; difference?: number | null;
  criteriaDifference?: number | null; n?: number; graded?: number; failed?: number; ran?: string; tasks?: string[]; mode?: string;
}
type Named = { id: string; name: string };
export interface HarnessVersionDetail {
  version: HarnessVersionSummary; verified: boolean; problems: string[]; parent: Named | null; children: Named[];
  components: { role: string; path: string; sha256: string; bytes: number }[];
  origins: { origin: HarnessOrigin & { id: string; parentVersionId: string | null; at: number }; verified: boolean; reconstructs: boolean | null; parent: Named | null }[];
  statuses: { status: { id: string; status: string; reason: string; runId: string | null; at: number }; verified: boolean }[];
  evaluations: { evaluation: { id: string; kind: string; task: string | null; runId: string; n: number; at: number; metrics: HarnessMetrics; baselineVersionId: string | null }; verified: boolean; baseline: Named | null }[];
}
export interface HarnessDiff {
  version: Named; against: Named | null; unchanged: number; truncated: boolean;
  files: { path: string; role: string; status: "added" | "removed" | "changed"; beforeBytes: number | null; afterBytes: number | null; diff: string }[];
}
export interface Harness { id: string; name: string; installed: boolean; binPath: string | null; version: string | null; authState: string; note: string }
export interface FileNode { name: string; path: string; kind: "dir" | "file"; bytes?: number; children?: FileNode[] }
export interface Backend { id: string; name: string; description: string; status: string; configured: boolean }
export interface Settings { theme: "system" | "light" | "dark"; coloredMarkdown: boolean; defaultDestination: string; githubSync: boolean; language: string
  /** U1.6's appearance (docs/U1-6-CUSTOMIZATION.md §3): read through appearance.ts, which checks each value. */
  density?: unknown; textScale?: unknown; reduceMotion?: unknown;
}
export interface UiState {
  sidebarOpen: boolean; railWidth: number; panelWidth: number | null; lastLocation: string | null;
  /** U1.3's layout, each a top-level key (the server merges top-level keys only). */
  inspectorWidth?: number; dockHeight?: number; dockOpen?: boolean; dockTab?: string;
  /** U1.6's layout (docs/U1-6-CUSTOMIZATION.md §3): read through shell/layoutPrefs.ts, which checks each value. */
  railPinned?: unknown; railOrder?: unknown; inspectorPosition?: unknown; inspectorHeight?: unknown;
  /** U1.6, batch 3: each explorer's filters and a table's columns, read through shell/viewPrefs.ts. */
  [filters: `filters:${string}`]: unknown;
  [columns: `columns:${string}`]: unknown;
}
export interface Runtime { name: string; version: string; dataDir: string; port: number; desktop: boolean }
export interface Harness2Status {
  colima: { installed: boolean; running: boolean; detail: string[] };
  engine: string | null;
  startArgs: string[];
  source: { path: string; commit: string | null; uncommittedPaths: number | null };
  isolation: Record<string, string | number>;
}
export interface Harness2Execution { label: string; kind?: string; answer: string | null; correct: boolean }
export interface Harness2ModeResult {
  candidates: Harness2Execution[];
  chosen: { label: string; isBase: boolean; answer: string | null; correct: boolean; why: string };
  change: string[];
  lesson: string | null;
  cue: string | null;
}
export interface Harness2Evaluation {
  error?: string;
  evaluator: string; evaluatorNote: string; kind: string; modelBacked: boolean; claim: string;
  worker: { harness2?: { commit: string }; image?: { id: string; base: string }; isolation?: Record<string, unknown>; platform?: string; engine?: string } | null;
  done: number; failed: number; executions: number; editorCalls: number; costUsd: number;
  summary: Record<string, { tasks: number; baseCorrectRuns: number; baseRuns: number; chosenCorrect: number }>;
  tasks: { task: string; expected: string; libraryEntriesBefore: Record<string, number>; base: Harness2Execution[]; modes: Record<string, Harness2ModeResult> }[];
}
export interface Harness2Job { experiment: Experiment; run: Run; evaluation: Harness2Evaluation | null }
type VersionRef = { id: string; name: string; digest: string | null };
export interface Profile {
  id: string; name: string; purpose: string; testOnly: boolean; runtime: string; setUp: boolean; verified: boolean | null; changes: number;
  active: { version: VersionRef; kind: string; at: number } | null;
}
/** A profile's ORX skills (S3.7): its role's selection, what its harness pins, what equipping could add. */
export interface ProfileSkills {
  role: string[]; pinned: string[]; pinnedCatalog: string | null; catalog: string | null;
  available: string[]; missing: string[]; newestCatalog?: string; error?: string;
}
export interface ProfileDetail {
  profile: Profile; adoptable: AdoptableVersion[]; rollbackTo: VersionRef | null; skills: ProfileSkills;
  history: { adoption: { id: string; kind: string; versionId: string; previousVersionId: string | null; approvalId: string | null; at: number }; verified: boolean; version: VersionRef }[];
}
export interface HarnessTurnRecord {
  turn: { id: string; messageId: string; versionId: string; digest: string; rendered: string; runtime: string; model: string | null; metered: boolean; approvalId: string | null; at: number };
  verified: boolean;
}

export class ApiError extends Error {}

const TOKEN_KEY = "mros:token";

type Injected = { __MROS_TOKEN__?: string; __MROS_PRESENCE__?: string };

/** Read before `captureToken` strips the fragment. */
const initialHash = typeof window === "undefined" ? "" : location.hash;

/**
 * The presence secret, which approving spend and handling secrets need: injected by
 * the desktop window, or passed once in the `mros up` link. Kept in memory only, so
 * it never reaches disk where an agent could read it.
 */
export const presence: string =
  typeof window === "undefined" ? "" : (window as Injected).__MROS_PRESENCE__ ?? initialHash.match(/presence=([0-9a-f]{32,})/)?.[1] ?? "";

/** The API token: injected by the desktop window, or passed once as `#token=` by `mros up`. */
function captureToken(): string {
  if (typeof window === "undefined") return ""; // unit tests import this module under Node
  const injected = (window as Injected).__MROS_TOKEN__;
  if (injected) return injected;
  const fromHash = initialHash.match(/token=([0-9a-f]{32,})/)?.[1];
  if (fromHash) {
    try {
      localStorage.setItem(TOKEN_KEY, fromHash);
    } catch {
      // Storage can be unavailable; the token still works for this page.
    }
    history.replaceState(null, "", location.pathname + location.search);
    return fromHash;
  }
  try {
    return localStorage.getItem(TOKEN_KEY) ?? "";
  } catch {
    return "";
  }
}

export const apiToken = captureToken();

async function request<T>(method: string, path: string, body?: unknown): Promise<T> {
  const headers: Record<string, string> = { "x-mros-token": apiToken };
  if (presence) headers["x-mros-presence"] = presence;
  if (body !== undefined) headers["content-type"] = "application/json";
  const response = await fetch(path, { method, headers, body: body === undefined ? undefined : JSON.stringify(body) });
  const data = await response.json().catch(() => ({}));
  if (response.status === 401) throw new ApiError("Not authorized. Open MROS from the app, or use the link `mros up` prints.");
  if (response.status === 403 && !presence) throw new ApiError("This needs the MROS window (or the full `mros up` link): it handles secrets or spending.");
  if (!response.ok) throw new ApiError((data as { error?: string }).error ?? `${method} ${path} failed (${response.status})`);
  return data as T;
}

const get = <T,>(path: string) => request<T>("GET", path);
const enc = encodeURIComponent;

// U1.6: MROS merges each save of your settings, or of your layout, into what it has by reading and then
// writing, so two saves arriving together can lose one (a probe lost 1 pair in 40). A window sends each kind
// of save one at a time, in the order made. Each still carries only its own keys.
const turns = new Map<string, Promise<unknown>>();
function inTurn<T>(kind: string, send: () => Promise<T>): Promise<T> {
  const next = (turns.get(kind) ?? Promise.resolve()).then(send, send);
  turns.set(kind, next.catch(() => undefined));
  return next;
}

// U1.6, batch 3: a read of your layout can be answered before MROS has a save sent about the same time, such
// as a link's filters, saved as the page opens. Each read is overlaid with every save it may have missed:
// those not yet answered when it was sent, and those sent since, in the order made. A save answered before
// a read was sent is in that read. Answered saves are let go once no read is under way.
type LayoutSave = { n: number; patch: Partial<UiState>; answered: boolean };
const layoutSaves: LayoutSave[] = [];
let layoutSent = 0;
let layoutReads = 0;
function letGoAnswered() {
  if (layoutReads === 0) for (let i = layoutSaves.length - 1; i >= 0; i--) if (layoutSaves[i].answered) layoutSaves.splice(i, 1);
}
function saveLayout(patch: Partial<UiState>): Promise<UiState> {
  const save: LayoutSave = { n: layoutSent++, patch, answered: false };
  layoutSaves.push(save);
  return inTurn("ui-state", () => request<UiState>("PUT", "/api/ui-state", patch)).finally(() => {
    save.answered = true;
    letGoAnswered();
  });
}
async function readLayout(): Promise<UiState> {
  const unanswered = new Set(layoutSaves.filter((s) => !s.answered).map((s) => s.n));
  const from = layoutSent;
  layoutReads++;
  try {
    let state = await get<UiState>("/api/ui-state");
    for (const s of layoutSaves) if (unanswered.has(s.n) || s.n >= from) state = { ...state, ...s.patch };
    return state;
  } finally {
    layoutReads--;
    letGoAnswered();
  }
}

export const api = {
  runtime: () => get<Runtime>("/api/runtime"),
  uiState: readLayout,
  saveUiState: saveLayout,
  settings: () => get<Settings>("/api/settings"),
  saveSettings: (patch: Partial<Settings>) => inTurn("settings", () => request<Settings>("PUT", "/api/settings", patch)),
  projects: () => get<{ projects: Project[] }>("/api/projects").then((r) => r.projects),
  createProject: (name: string, path?: string) => request<{ project: Project }>("POST", "/api/projects", { name, path }).then((r) => r.project),
  deleteProject: (id: string) => request("DELETE", `/api/projects/${enc(id)}`),
  files: (projectId: string) => get<{ root: string; tree: FileNode[] }>(`/api/projects/${enc(projectId)}/files`),
  artifacts: (projectId: string) => get<{ root: string; tree: FileNode[] }>(`/api/projects/${enc(projectId)}/artifacts`),
  file: (projectId: string, path: string, artifact = false) =>
    get<{ path: string; text?: string; binary?: boolean; bytes: number; truncated?: boolean }>(
      `/api/projects/${enc(projectId)}/file?path=${enc(path)}${artifact ? "&artifact=true" : ""}`,
    ),
  git: (projectId: string) => get<{ branch: string | null; head: string | null; changes: string[] }>(`/api/projects/${enc(projectId)}/git`),
  privateFiles: (projectId: string) => get<{ patterns: string[] }>(`/api/projects/${enc(projectId)}/private-files`).then((r) => r.patterns),
  setPrivateFiles: (projectId: string, patterns: string[]) =>
    request<{ patterns: string[] }>("PUT", `/api/projects/${enc(projectId)}/private-files`, { patterns }).then((r) => r.patterns),
  projectUiState: (projectId: string) => get<{ tabs?: string[] }>(`/api/projects/${enc(projectId)}/ui-state`),
  saveProjectUiState: (projectId: string, state: { tabs: string[] }) => request("PUT", `/api/projects/${enc(projectId)}/ui-state`, state),
  chats: () => get<{ chats: Chat[] }>("/api/chats").then((r) => r.chats),
  createChat: (projectId: string, harness?: string, profileId?: string) => request<{ chat: Chat }>("POST", `/api/projects/${enc(projectId)}/chats`, { harness, profileId }).then((r) => r.chat),
  updateChat: (id: string, patch: Partial<Pick<Chat, "title" | "harness" | "model" | "unread">>) => request<{ chat: Chat }>("PATCH", `/api/chats/${enc(id)}`, patch).then((r) => r.chat),
  deleteChat: (id: string) => request("DELETE", `/api/chats/${enc(id)}`),
  messages: (chatId: string) => get<{ messages: Message[] }>(`/api/chats/${enc(chatId)}/messages`).then((r) => r.messages),
  send: (chatId: string, content: string, approvalId?: string) => request<{ user: Message; assistant: Message }>("POST", `/api/chats/${enc(chatId)}/messages`, { content, approvalId }),
  chatTurns: (chatId: string) => get<{ turns: HarnessTurnRecord[] }>(`/api/chats/${enc(chatId)}/turns`).then((r) => r.turns),
  experiments: (projectId: string) => get<{ experiments: Experiment[] }>(`/api/projects/${enc(projectId)}/experiments`).then((r) => r.experiments),
  createExperiment: (projectId: string, body: Partial<Experiment> & { title: string; command: string }) =>
    request<{ experiment: Experiment }>("POST", `/api/projects/${enc(projectId)}/experiments`, body).then((r) => r.experiment),
  runs: (experimentId: string) => get<{ runs: Run[] }>(`/api/experiments/${enc(experimentId)}/runs`).then((r) => r.runs),
  startRun: (experimentId: string, approvalId?: string) =>
    request<{ run: Run }>("POST", `/api/experiments/${enc(experimentId)}/runs`, approvalId ? { approvalId } : undefined).then((r) => r.run),
  setExperimentEnv: (experimentId: string, env: string[]) => request<{ experiment: Experiment }>("PATCH", `/api/experiments/${enc(experimentId)}`, { env }).then((r) => r.experiment),
  run: (runId: string) => get<{ run: Run }>(`/api/runs/${enc(runId)}`).then((r) => r.run),
  cancelRun: (runId: string) => request<{ run: Run }>("POST", `/api/runs/${enc(runId)}/cancel`).then((r) => r.run),
  cancelTurn: (chatId: string) => request("POST", `/api/chats/${enc(chatId)}/cancel`),
  activeRuns: () => get<{ runs: Run[]; total: number }>("/api/runs/active"),
  runLog: (runId: string, offset = 0) => get<{ text: string; offset: number; done: boolean; run: Run }>(`/api/runs/${enc(runId)}/log?offset=${offset}`),
  env: () => get<EnvList>("/api/env"),
  setEnv: (key: string, value: string) => request("PUT", `/api/env/${enc(key)}`, { value }),
  deleteEnv: (key: string) => request("DELETE", `/api/env/${enc(key)}`),
  retrySecrets: () => request<{ ok: boolean; values: number }>("POST", "/api/env-store/retry"),
  providers: () => get<ProvidersView>("/api/providers"),
  setProvider: (id: string, patch: { baseUrl?: string | null; creditUsd?: number | null }) => request("PUT", `/api/providers/${enc(id)}`, patch),
  setCredential: (id: string, name: string, value: string) => request("PUT", `/api/providers/${enc(id)}/credentials/${enc(name)}`, { value }),
  deleteCredential: (id: string, name: string) => request("DELETE", `/api/providers/${enc(id)}/credentials/${enc(name)}`),
  checkProvider: (id: string) => request<ProviderCheck>("POST", `/api/providers/${enc(id)}/check`),
  /** R2.10: the literature services, and your OpenAlex key's allowance (never the key). */
  literature: () => get<import("./literature").LiteratureView>("/api/literature"),
  setOpenalexKey: (value: string) => request("PUT", "/api/literature/openalex/key", { value }),
  deleteOpenalexKey: () => request("DELETE", "/api/literature/openalex/key"),
  checkOpenalex: () => request<{ openalex: import("./literature").OpenalexView }>("POST", "/api/literature/openalex/check"),
  /** R2.10: what an assignment's agent did, each request in words. */
  activity: (assignmentId: string) => get<import("./literature").ActivityView>(`/api/assignments/${enc(assignmentId)}/activity`),
  compatTest: (id: string, model: string, approvalId: string) => request<ProviderModel["compatibility"]>("POST", `/api/providers/${enc(id)}/compat`, { model, approvalId }),
  approvals: () => get<{ approvals: Approval[] }>("/api/approvals").then((r) => r.approvals),
  requestApproval: (body: Record<string, unknown>) => request<{ approval: Approval }>("POST", "/api/approvals", body).then((r) => r.approval),
  approve: (id: string) => request<{ approval: Approval }>("POST", `/api/approvals/${enc(id)}/approve`).then((r) => r.approval),
  /** Approves, and fails with the engine's error when what it approved couldn't be applied (an amendment, R1.5). */
  approveApplied: (id: string) => request<{ approval: Approval; engineError?: string | null }>("POST", `/api/approvals/${enc(id)}/approve`).then((r) => {
    if (r.engineError) throw new Error(`Approved, but not applied: ${r.engineError}`);
    return r.approval;
  }),
  deny: (id: string) => request<{ approval: Approval }>("POST", `/api/approvals/${enc(id)}/deny`).then((r) => r.approval),
  revoke: (id: string) => request<{ approval: Approval }>("POST", `/api/approvals/${enc(id)}/revoke`).then((r) => r.approval),
  usage: () => get<{ totals: UsageTotal[]; calls: ModelCall[]; approvals: Approval[] }>("/api/usage"),
  modelConfig: () => get<ModelConfigView>("/api/harness2/model-config"),
  saveModelConfig: (config: ModelConfig) => request<ModelConfigView>("PUT", "/api/harness2/model-config", config),
  estimateModelConfig: (config: ModelConfig) => request<ModelConfigView>("POST", "/api/harness2/model-config/estimate", config),
  canary: () => get<CanaryView>("/api/harness2/canary"),
  saveCanary: (config: CanaryConfig) => request<CanaryView>("PUT", "/api/harness2/canary", config),
  startCanary: (approvalId: string) => request<{ run: Run }>("POST", "/api/harness2/canary/run", { approvalId }).then((r) => r.run),
  improvements: () => get<{ improvements: ImprovementSummary[]; earlierRuns: RefineResult[] }>("/api/improvements"),
  improvement: (id: string) => get<ImprovementDetail>(`/api/improvements/${enc(id)}`),
  improvementCatalog: () => get<ImprovementCatalog>("/api/improvements/benchmarks"),
  previewImprovement: (body: ImprovementRequest) => request<ImprovementPreview>("POST", "/api/improvements/preview", body),
  createImprovement: (body: ImprovementRequest) => request<ImprovementDetail & { approval: Approval | null; approvalError: string | null }>("POST", "/api/improvements", body),
  startImprovement: (id: string, approvalId: string) => request<{ run: Run }>("POST", `/api/improvements/${enc(id)}/start`, { approvalId }).then((r) => r.run),
  cancelImprovement: (id: string) => request("POST", `/api/improvements/${enc(id)}/cancel`),
  adoptCandidate: (id: string, versionId: string, approvalId?: string) => request<{ approval?: Approval; adoption?: unknown }>("POST", `/api/improvements/${enc(id)}/adopt`, { versionId, approvalId }),
  measure: () => get<MeasureView>("/api/harness2/measure"),
  saveMeasure: (config: MeasureConfig) => request<MeasureView>("PUT", "/api/harness2/measure", config),
  launchMeasure: (approvalId: string) => request<{ run: Run }>("POST", "/api/harness2/measure/run", { approvalId }).then((r) => r.run),
  applyMeasure: (runId: string) => request<ModelConfigView>("POST", "/api/harness2/measure/apply", { runId }),
  harnesses: () => get<{ harnesses: Harness[] }>("/api/harnesses").then((r) => r.harnesses),
  harnessVersions: () => get<{ versions: HarnessVersionSummary[] }>("/api/harness-versions").then((r) => r.versions),
  harnessVersion: (id: string) => get<HarnessVersionDetail>(`/api/harness-versions/${enc(id)}`),
  // I1.8: one version's evidence (I1.2e).
  harnessEvidence: (id: string) => get<HarnessEvidence>(`/api/harness-versions/${enc(id)}/evidence`),
  harnessDiff: (id: string, against?: string) => get<HarnessDiff>(`/api/harness-versions/${enc(id)}/diff${against ? `?against=${enc(against)}` : ""}`),
  rejectHarnessVersion: (id: string, reason: string) => request("POST", `/api/harness-versions/${enc(id)}/reject`, { reason }),
  importHarnessRun: (runId: string) => request<{ import: HarnessImportSummary }>("POST", "/api/harness-versions/import", { runId }).then((r) => r.import),
  compute: () => get<{ defaultDestination: string; backends: Backend[]; active: Run[]; totalRuns: number; executable: string[] }>("/api/compute"),
  profiles: () => get<{ profiles: Profile[] }>("/api/agents/profiles").then((r) => r.profiles),
  profile: (id: string) => get<ProfileDetail>(`/api/agents/profiles/${enc(id)}`),
  setupProfile: (id: string) => request<ProfileDetail>("POST", `/api/agents/profiles/${enc(id)}/setup`),
  equipProfile: (id: string, skills: string[]) => request<{ version: string; created: boolean; skills: string[]; catalog: string }>("POST", `/api/agents/profiles/${enc(id)}/equip`, { skills }),
  adoptHarness: (id: string, approvalId: string) => request("POST", `/api/agents/profiles/${enc(id)}/adopt`, { approvalId }),
  rollbackHarness: (id: string, approvalId: string) => request("POST", `/api/agents/profiles/${enc(id)}/rollback`, { approvalId }),
  engine: () => get<EngineView>("/api/engine"),
  setEngine: (maxWorkers: number) => request<EngineView>("PUT", "/api/engine", { maxWorkers }),
  submitObjective: (body: ObjectiveRequest) => request<{ approval: Approval; mandate: MandateBody }>("POST", "/api/objectives", body),
  /** Your yes to a mandate, which starts its objective at once. */
  approveObjective: (approvalId: string) => request<{ approval: Approval; ticket: Ticket | null; engineError: string | null }>("POST", `/api/approvals/${enc(approvalId)}/approve`),
  tickets: () => get<{ objectives: TicketSummary[] }>("/api/tickets").then((r) => r.objectives),
  ticket: (id: string) => get<TicketDetail>(`/api/tickets/${enc(id)}`),
  // I1.7: every project's experiments (I1.2e), a sweep's view, and Research Memory's records (I1.2c).
  experimentsAll: (q: Record<string, string>) => get<{ experiments: Record<string, unknown>[]; count: number; next: string | null }>(`/api/experiments?${new URLSearchParams(q).toString()}`),
  sweep: (runId: string) => get<{ run: string; rows: unknown[]; verified: boolean; phase: string | null; phaseFrom: string; shards: unknown[]; censoring: unknown[] }>(`/api/runs/${enc(runId)}/sweep`),
  researchMemory: (q: Record<string, string>) => get<{ records: Record<string, unknown>[]; next: string | null; count: number; counts: Record<string, Record<string, number>> }>(`/api/research-memory?${new URLSearchParams(q).toString()}`),
  // I1.9: a claim link's frozen passage (I1.2c).
  memoryPassage: (id: string, link: number) => get<{ text: string; quote: string; window: Record<string, unknown>; source: string }>(`/api/research-memory/records/${enc(id)}/links/${link}`),
  // I1.6: spend, attributed and labelled (I1.2a).
  spend: () => get<import("./views/control").Spend>("/api/spend"),
  // I1.5: every ticket, filtered, a page at a time (I1.2b).
  ticketsAll: (q: Record<string, string>) => get<{ tickets: import("./views/tasks").TicketRow[]; next: string | null; count: number }>(`/api/tickets?all=1&${new URLSearchParams(q).toString()}`),
  /** R1.2: each of a ticket's assignments with its diagnosis, decided once from MROS's records. */
  ticketDiagnoses: (id: string) => get<TicketDiagnoses>(`/api/tickets/${enc(id)}/diagnoses`),
  /** R1.3: a profile's stagnation proposals, and the improvement requests drafted for it. */
  profileProposals: (id: string) => get<ProfileProposals>(`/api/agents/profiles/${enc(id)}/proposals`),
  profileDrafts: (id: string) => get<{ profile: string; drafts: Draft[] }>(`/api/agents/profiles/${enc(id)}/drafts`).then((r) => r.drafts),
  profileMemory: (id: string) => get<import("./memory").MemoryView>(`/api/agents/profiles/${enc(id)}/memory`),
  draftFromProposal: (id: string) => request<{ draft: Draft }>("POST", `/api/stagnation/${enc(id)}/draft`).then((r) => r.draft),
  dismissProposal: (id: string) => request<{ proposal: string; status: string }>("POST", `/api/stagnation/${enc(id)}/dismiss`),
  draftFromAssignment: (id: string) => request<{ draft: Draft }>("POST", `/api/assignments/${enc(id)}/improvement-draft`).then((r) => r.draft),
  /** R1.4: a TaskBench request made from a draft, its turns frozen as tasks (or left out, with why); its run's approval is asked for. */
  requestFromDraft: (id: string, options: { allowExposed?: boolean } = {}) => request<ImprovementDetail & { approval: Approval | null; approvalError: string | null; refused: { assignment: string; role: string; why: string }[] }>("POST", `/api/drafts/${enc(id)}/request`, options),
  stagnationSettings: () => get<{ thresholds: Thresholds; defaults: Thresholds }>("/api/stagnation/settings"),
  setStagnationSettings: (t: Partial<Thresholds>) => request<{ thresholds: Thresholds; defaults: Thresholds }>("PUT", "/api/stagnation/settings", t),
  /** What MROS told you: its notices, newest first. */
  // I1.3b: the event log after a seq (oldest first), and its newest event: the doorbell's catch-up.
  eventsAfter: (seq: number, limit: number) => get<{ events: import("./data/catchup").LogEvent[] }>(`/api/event-log?afterSeq=${seq}&limit=${limit}`),
  // I1.4: the event log, newest first, a page at a time (its filters, and `beforeSeq` to page back).
  eventLog: (q: Record<string, string>) => get<{ events: import("./views/timeline").TimelineEvent[] }>(`/api/event-log?${new URLSearchParams(q).toString()}`),
  newestEvent: () => get<{ events: import("./data/catchup").LogEvent[] }>("/api/event-log?limit=1"),
  notices: () => get<{ events: { id: string; at: number; ticketId: string | null; payload: { reason?: string } }[] }>("/api/event-log?kind=engine-notice&limit=20").then((r) => r.events),
  ticketAction: (id: string, action: "pause" | "resume" | "cancel" | "retry") => request("POST", `/api/tickets/${enc(id)}/${action}`),
  // R2.9: research objectives, their records and plan, your choice, and MROS's claim judge.
  researchObjectives: () => get<{ objectives: ResearchObjective[] }>("/api/research").then((r) => r.objectives),
  research: (root: string) => get<ResearchObjectiveView>(`/api/research/${enc(root)}`),
  researchChoose: (root: string, approvalId: string, question: string) => request<Record<string, unknown>>("POST", `/api/research/${enc(root)}/choose`, { approvalId, question }),
  researchDecline: (root: string, approvalId: string) => request<{ declined: number; anotherRound: boolean }>("POST", `/api/research/${enc(root)}/decline`, { approvalId }),
  researchResume: (root: string) => request<Record<string, unknown>>("POST", `/api/research/${enc(root)}/resume`),
  researchReview: (root: string, claim: string, verdict: string, note: string) => request<Record<string, unknown>>("POST", `/api/research/${enc(root)}/claims/${enc(claim)}/review`, { verdict, note }),
  judge: () => get<JudgeView>("/api/judge"),
  calibrateJudge: (approvalId: string) => request<Record<string, unknown>>("POST", "/api/judge/calibrations", { approvalId }),
  setJudge: (judge: { provider: string; model: string; reasoningEffort: string }) => request<JudgeView>("PUT", "/api/judge", judge),
  fetchBranch: (id: string) => request<{ branch: string; commit: string; flagged: string[] }>("POST", `/api/tickets/${enc(id)}/fetch-branch`),
  runtimeSignIns: () => get<RuntimeSignIns>("/api/runtime-sign-ins"),
  skillCatalog: () => get<SkillCatalog>("/api/skills"),
  tools: () => get<{ trackio: { installed: boolean; version?: string; reason?: string } }>("/api/tools"),
  trackioDashboard: (b: { projectId?: string; runId?: string }) => request<{ url: string }>("POST", "/api/trackio/dashboard", b),
  importSkills: () => request<SkillCatalog>("POST", "/api/skills/import", {}),
  setRuntimeSignIn: (runtime: "claude", value: string) => request<RuntimeSignIns>("PUT", `/api/runtime-sign-ins/${runtime}`, { value }),
  removeRuntimeSignIn: (runtime: "claude") => request<RuntimeSignIns>("DELETE", `/api/runtime-sign-ins/${runtime}`),
  harness2Status: () => get<Harness2Status>("/api/harness2/status"),
  harness2Worker: (action: "start" | "stop") => request<Harness2Status>("POST", "/api/harness2/worker", { action }),
  harness2Demo: (k = 2, mode = "both") => request<{ run: Run }>("POST", "/api/harness2/demo", { k, mode }).then((r) => r.run),
  harness2Jobs: () => get<{ jobs: Harness2Job[] }>("/api/harness2/jobs").then((r) => r.jobs),
};

/** Dollars with enough precision for fractions of a cent. */
export function usd(value: number | null | undefined): string {
  if (value === null || value === undefined) return "–";
  if (value === 0) return "$0.00";
  if (Math.abs(value) < 0.01) return `$${value.toFixed(4)}`;
  return `$${value.toFixed(2)}`;
}

export function relativeTime(ms: number | null | undefined, now = Date.now()): string {
  if (!ms) return "–";
  const s = Math.max(0, Math.round((now - ms) / 1000));
  if (s < 45) return "just now";
  const m = Math.round(s / 60);
  if (m < 60) return `${m}m ago`;
  const h = Math.round(m / 60);
  if (h < 24) return `${h}h ago`;
  return `${Math.round(h / 24)}d ago`;
}

// The gallery's stories: each a component in one of its states, with fixed data and no server.
import { useEffect, useState, type ReactNode } from "react";
import { DataTable, type Column } from "../src/components/DataTable";
import { Dialog } from "../src/components/Dialog";
import { Card, Row, Section } from "../src/components/Layout";
import { Inspector } from "../src/components/Inspector";
import { DotIntervalPlot, LinePlot, SweepGrid } from "../src/components/Charts";
import { GraphFrame } from "../src/components/GraphFrame";
import { TechDiagram } from "../src/components/TechDiagram";
import { LaneRow, LanesHeader, type LaneDef } from "../src/components/TimelineLanes";
import { EmptyState, ErrorState, LoadingState } from "../src/components/States";
import { TabList, TabPanel, useTabIds, type Tab } from "../src/components/Tabs";
import { Check, X } from "lucide-react";
import type { Approval } from "../src/api";
import { ApprovalCard } from "../src/components/ApprovalCard";
import { EvidenceChip, FactsLine, type Fact } from "../src/components/FactsLine";
import { OutcomeTag } from "../src/components/OutcomeTag";
import { StateChip } from "../src/components/StateChip";
import { usd } from "../src/views/control";
import { Button, cx } from "../src/ui";
import { Drawing, DRAWING_NAMES } from "../src/components/Drawings";
import { IdentityGlyph, Monogram } from "../src/components/Identity";
import { SHELL_STORIES } from "./shellStories";

const HOUR = 3_600_000;
function card(over: Partial<Approval> = {}): Approval {
  const now = Date.now();
  return {
    id: "ap_story", kind: "compat-test", title: "Test a provider's tool calls", detail: "Three short calls to the provider, through MROS's gateway.",
    subject: {}, estimate: { worstCaseUsd: 0.25 }, estimateUsd: 0.25, maxUsd: 0.25, status: "pending", requestedBy: "user",
    createdAt: now - 3 * HOUR, expiresAt: now + 5 * HOUR, decidedAt: null, consumedAt: null, spentUsd: 0, ...over,
  };
}
const noop = () => undefined;

const FACTS: Fact[] = [
  { label: "From an agent", kind: "origin" },
  { label: "MROS check: verified", kind: "check", passed: true },
  { label: "A model's judgment, not MROS's verification: supports (calibrated, 90.2% right)", kind: "judgment" },
  { label: "Your review: accepted", kind: "review" },
  { label: "Contested", kind: "standing" },
];

type Call = { id: string; n: number; model: string; role: string; status: string; tokensIn: number; tokensOut: number; usd: number };
const ROLES = ["agent", "judge", "improver", "verifier"];
function calls(count: number): Call[] {
  return Array.from({ length: count }, (_, n) => ({ id: "mc_" + n, n, model: n % 3 ? "wonder" : "spark-1.3", role: ROLES[n % 4], status: n % 17 === 0 ? "failed" : "ok", tokensIn: 1000 + (n % 900), tokensOut: 200 + (n % 300), usd: ((n % 50) + 1) / 1000 }));
}
const CALL_COLUMNS: Column<Call>[] = [
  { id: "n", header: "#", cell: (c) => c.n, width: "5rem", figure: true },
  { id: "model", header: "Model", cell: (c) => c.model, width: "8rem" },
  { id: "role", header: "Role", cell: (c) => c.role, width: "7rem" },
  { id: "status", header: "Status", cell: (c) => c.status, width: "6rem" },
  { id: "tokens", header: "Tokens in → out", cell: (c) => c.tokensIn + " → " + c.tokensOut, width: "1fr", figure: true },
  { id: "usd", header: "Estimated", cell: (c) => "$" + c.usd.toFixed(3), width: "6rem", figure: true },
];
// U1-C3: 100,000 rows; the time from building them to the table's first paint, read by the test.
function BigTable() {
  const [opened, setOpened] = useState<string>("");
  const [rows] = useState(() => {
    (window as unknown as { __u1c3Start: number }).__u1c3Start = performance.now();
    return calls(100_000);
  });
  useEffect(() => {
    requestAnimationFrame(() => ((window as unknown as { __u1c3Painted: number }).__u1c3Painted = performance.now()));
  }, []);
  return (
    <div className="w-[900px]">
      <DataTable rows={rows} columns={CALL_COLUMNS} label="Model calls" keyOf={(c) => c.id} onOpen={(c) => setOpened(c.id)} />
      <p data-opened className="mt-2 mb-0 text-xs">{opened ? "Opened " + opened : "Nothing opened"}</p>
    </div>
  );
}

function DialogStory() {
  const [open, setOpen] = useState(false);
  return (
    <div className="relative h-64 w-[420px]">
      <button type="button" onClick={() => setOpen(true)} className="rounded border border-border px-2 py-1">Open the dialog</button>
      {open && (
        <Dialog label="Choose harness and model" onClose={() => setOpen(false)} className="absolute top-10 left-0 w-[340px] rounded-xl border border-border bg-background p-3 shadow-2xl">
          <input aria-label="Search" placeholder="Search…" className="mb-2 w-full rounded border border-border bg-transparent px-2 py-1" />
          <button type="button" className="me-2 rounded border border-border px-2 py-1">Codex</button>
          <button type="button" className="rounded border border-border px-2 py-1">Claude Code</button>
        </Dialog>
      )}
      <p data-dialog-state className="mt-40 mb-0 text-xs">{open ? "open" : "closed"}</p>
    </div>
  );
}

function TabsStory() {
  const [tabs, setTabs] = useState<Tab[]>([{ id: "files", label: "Files" }, { id: "experiments", label: "Experiments" }, { id: "terminal", label: "Terminal" }]);
  const [value, setValue] = useState<string | null>("files");
  const ids = useTabIds("story");
  return (
    <div className="w-[420px]">
      <TabList label="Panes" tabs={tabs} value={value} ids={ids} onSelect={setValue} onClose={(id) => { setTabs((t) => t.filter((x) => x.id !== id)); if (value === id) setValue(null); }} closeLabel={() => "Close tab (⌘ W)"} className="flex gap-1 border-b border-border" tabClassName={(s) => cx("rounded-t-md border px-2.5 py-1 text-sm", s ? "border-border bg-background text-text" : "border-transparent text-subtext")} />
      {value && <TabPanel id={value} ids={ids} className="p-3 text-sm">The {value} pane</TabPanel>}
    </div>
  );
}

const STORY_LANES: LaneDef<"mros" | "reported">[] = [
  { id: "mros", title: "MROS's record", detail: "observed, verified or approved" },
  { id: "reported", title: "Reported", detail: "an agent's or a provider's own words" },
];
function InspectorStory() {
  const [open, setOpen] = useState(true);
  return open ? (
    <div className="flex h-72 w-[420px]">
      <Inspector label="Event inspector" title="A ticket started" onClose={() => setOpen(false)} raw={{ kind: "assignment-started", seq: 42, ticketId: "tk_1" }} data-inspecting="ev_1">
        <dl className="mt-3 grid grid-cols-[auto_1fr] gap-x-3 gap-y-1"><dt className="text-subtext">Kind</dt><dd className="m-0 font-mono text-xs">assignment-started</dd></dl>
      </Inspector>
    </div>
  ) : <p data-closed className="m-0 text-sm">closed</p>;
}

export const STORIES: Record<string, () => ReactNode> = {
  ...SHELL_STORIES,
  // U1.5: the empty states' drawings, each with its name (docs/U1-5-IDENTITY.md §2.5).
  "empty-state-drawings": () => (
    <div className="grid grid-cols-3 gap-6 text-subtext">
      {DRAWING_NAMES.map((n) => (
        <figure key={n} className="m-0">
          <Drawing name={n} />
          <figcaption className="mt-1 font-mono text-xs">{n}</figcaption>
        </figure>
      ))}
    </div>
  ),
  "harness-button": () => (
    <div className="flex gap-2">
      <Button variant="primary">Primary</Button>
      <Button>Outline</Button>
      <Button variant="ghost">Ghost</Button>
    </div>
  ),
  "state-chips": () => (
    <div className="flex flex-col gap-2 text-sm">
      {([["running", "Running"], ["waiting", "Waiting"], ["blocked", "Blocked"], ["failed", "Failed"], ["done", "Done"], ["cancelled", "Cancelled"], ["queued", "Queued"], ["paused", "Paused"], ["interrupted", "Interrupted"]] as const).map(([s, l]) => (
        <div key={s} className="flex items-center gap-6"><StateChip status={s} label={l} /><StateChip status={s} label={l} withLabel={false} /></div>
      ))}
    </div>
  ),
  "outcome-tags": () => (
    <div className="flex flex-wrap gap-2">
      {["pre-registered", "supported", "refuted", "inconclusive", "exploratory", "something-else"].map((o) => <OutcomeTag key={o} outcome={o}>{o}</OutcomeTag>)}
    </div>
  ),
  "facts-line": () => (
    <div className="flex flex-col gap-2 text-xs">
      <FactsLine facts={FACTS} />
      <FactsLine facts={[{ label: "MROS's record", kind: "origin" }, { label: "MROS check: failed (not passed)", kind: "check", passed: false }, { label: "An agent's review: revise", kind: "review", agent: true }, { label: "On your card ap_1234", kind: "card" }]} />
      <FactsLine facts={[{ label: "Origin unknown", kind: "origin" }, { label: "Changed outside MROS", kind: "standing" }]} />
    </div>
  ),
  "evidence-chip": () => (
    <p className="m-0 text-sm">
      Cites <EvidenceChip id="rr_1a2b3c4d" title="A count bonus raised success to 40% of episodes." standing="Supports" check={{ passed: true }} judgment="supports" review="accepted" />
      and <EvidenceChip id="rr_5e6f7a8b" standing="Overstated" check={{ passed: false }} />
      and <EvidenceChip id="rr_9c0d1e2f" />
    </p>
  ),
  "approval-card-absent": () => (
    <ApprovalCard approval={card()} presence="" approveLabel={<><Check size={15} /> Approve {usd(0.25)}</>} declineLabel={<><X size={15} /> Deny</>} onApprove={noop} onDecline={noop} declineNeedsPresence={false} />
  ),
  "approval-card-present": () => (
    <ApprovalCard approval={card()} presence="0123456789abcdef0123456789abcdef" approveLabel={<><Check size={15} /> Approve {usd(0.25)}</>} declineLabel={<><X size={15} /> Deny</>} onApprove={noop} onDecline={noop} declineNeedsPresence={false} />
  ),
  "approval-card-decided": () => (
    <div className="flex flex-col gap-3">
      <ApprovalCard approval={card({ id: "ap_used", status: "consumed", spentUsd: 0.04, kind: "harness2-model-run", title: "Measure a harness" })} presence="" approveLabel="Approve" onApprove={noop} onDecline={noop} declineNeedsPresence={false} actions={<Button>Stop spending</Button>} />
      <ApprovalCard approval={card({ id: "ap_denied", status: "denied", title: "Start the objective" })} presence="" approveLabel="Approve" onApprove={noop} onDecline={noop} declineNeedsPresence={false} />
    </div>
  ),
  "layout": () => (
    <div className="flex w-[640px] flex-col gap-4">
      <Section title="Approvals" aside={<span className="text-sm text-subtext">2 waiting</span>}>
        <Card className="text-sm">A card inside the section.</Card>
        <ul className="m-0 mt-3 list-none rounded-xl border border-border-variant p-0 text-sm">
          <Row><span className="flex-1">A row</span><span className="text-subtext">2 min ago</span></Row>
          <Row><span className="flex-1">Another row</span><span className="text-subtext">3h ago</span></Row>
        </ul>
      </Section>
    </div>
  ),
  "states": () => (
    <div className="flex w-[640px] flex-col gap-4">
      <EmptyState action={<Button>Ask for a card</Button>}>No runs yet.</EmptyState>
      <LoadingState />
      <ErrorState error={new Error("This needs the MROS window (or the full `mros up` link): it handles secrets or spending.")} />
    </div>
  ),
  "inspector": () => <InspectorStory />,
  "timeline-lanes": () => (
    <div className="w-[760px] text-sm">
      <LanesHeader lanes={STORY_LANES} />
      {([["mros", "MROS started, and recovered 1 plan", true], ["reported", "The agent said it is blocked", false], ["mros", "MROS checked the report", false]] as const).map(([lane, words, restart], i) => (
        <div key={i} data-story-row={lane} className="border-b border-border-variant py-1.5">
          <LaneRow lanes={STORY_LANES} lane={lane} wide restart={restart}><span>{words}</span></LaneRow>
        </div>
      ))}
    </div>
  ),
  "dot-interval-plot": () => (
    <div className="flex gap-6">
      <DotIntervalPlot metric="steps to goal" unit="steps" phase="confirmatory" phaseLabel="Confirmatory" arms={[{ arm: "memory 4", points: [{ seed: 0, value: 41 }, { seed: 1, value: 38 }, { seed: 2, value: 44 }, { seed: 3, value: 40 }, { seed: 4, value: 39 }, { seed: 5, value: 43 }], mean: 40.833333333333336, n: 6, censored: [] }, { arm: "memory 16", points: [{ seed: 0, value: 33 }, { seed: 1, value: 35 }, { seed: 2, value: 31 }, { seed: 3, value: 34 }, { seed: 4, value: 36 }, { seed: 5, value: 32 }], mean: 33.5, n: 6, censored: [] }, { arm: "no memory", points: [{ seed: 0, value: 52 }, { seed: 1, value: 49 }, { seed: 2, value: 55 }, { seed: 3, value: 50 }, { seed: 4, value: 53 }, { seed: 5, value: 51 }], mean: 51.666666666666664, n: 6, censored: [] }]} />
    </div>
  ),
  "dot-interval-mixed": () => (
    <DotIntervalPlot metric="steps to goal" unit="steps" phase="confirmatory" phaseLabel="Confirmatory" arms={[{ ...{ arm: "memory 4", points: [{ seed: 0, value: 41 }, { seed: 1, value: 38 }, { seed: 2, value: 44 }, { seed: 3, value: 40 }, { seed: 4, value: 39 }, { seed: 5, value: 43 }], mean: 40.833333333333336, n: 6, censored: [] }, phase: "pilot" }]} />
  ),
  "sweep-grid": () => (
    <SweepGrid label="A sweep's grid" arms={["memory 4", "memory 16"]} seeds={[0, 1, 2, 3]} cell={(a, s) => (a === "memory 16" && s === 2 ? { censored: "its shard was cut at the sweep's wall clock" } : { value: (a === "memory 4" ? 40 : 33) + s })} />
  ),
  "line-plot": () => (
    <LinePlot title="Held-out score by harness version" xLabel="version" yUnit="score (0–1)" series={[{ name: "Novelty Analyst", points: [{ x: 1, y: 0.42 }, { x: 2, y: 0.47 }, { x: 3, y: 0.45 }, { x: 4, y: 0.51 }] }, { name: "Research Critic", points: [{ x: 1, y: 0.38 }, { x: 2, y: 0.36 }, { x: 3, y: 0.41 }, { x: 4, y: 0.44 }] }]} />
  ),
  "graph-citations": () => (
    <div className="w-[640px]">
      <GraphFrame picture direction="citations" label="Its citations: it cites 2, 1 cites it" nodes={[{ id: "src_a", label: "a source", layer: 0 }, { id: "src_b", label: "another source", layer: 0 }, { id: "claim", label: "this claim", layer: 1, emphasis: true }, { id: "inf", label: "an inference", layer: 2 }]} edges={[{ source: "claim", target: "src_a", relation: "cites" }, { source: "claim", target: "src_b", relation: "cites" }, { source: "inf", target: "claim", relation: "cites" }]} />
    </div>
  ),
  "graph-lineage": () => (
    <div className="flex h-72 w-[640px]">
      <GraphFrame direction="lineage" label="Experiment lineage" nodes={[{ id: "base", label: "baseline", layer: 0 }, { id: "v1", label: "memory 4", layer: 1 }, { id: "v2", label: "memory 16", layer: 1 }]} edges={[{ source: "base", target: "v1", relation: "child" }, { source: "base", target: "v2", relation: "child" }]} />
    </div>
  ),
  "tech-diagram": () => (
    <TechDiagram label="R3's stages" stages={[{ id: "repair", label: "evidence repair", status: "done", statusLabel: "Done", planned: false }, { id: "impl", label: "implementation", status: "running", statusLabel: "Running", planned: false }, { id: "review", label: "code review", status: "queued", statusLabel: "Queued", planned: true }, { id: "pilot", label: "pilot", status: "queued", statusLabel: "Queued", planned: true }]} />
  ),
  "dialog": () => <DialogStory />,
  "tabs": () => <TabsStory />,
  "data-table-100k": () => <BigTable />,
  "data-table-small": () => (
    <div className="w-[900px]">
      <DataTable rows={calls(6)} columns={CALL_COLUMNS} label="Recent calls" keyOf={(c) => c.id} />
      <div className="mt-4"><DataTable rows={[] as Call[]} columns={CALL_COLUMNS} label="No calls" keyOf={(c) => c.id} empty="No calls yet." /></div>
    </div>
  ),
  "approval-card-compact": () => (
    <div className="text-sm">
      <p id="story-why" className="mt-0 mb-2">This needs you at the MROS window: approving, denying, pausing or cancelling spends money or changes what runs, so the window's presence secret must be here. Open MROS from the app.</p>
      <ApprovalCard compact approval={card({ id: "ap_one", title: "Continue the plan" })} presence="" approveLabel="Approve" declineLabel="Deny" onApprove={noop} onDecline={noop} declineNeedsPresence whyId="story-why" data-pending="ap_one" />
      <ApprovalCard compact approval={card({ id: "ap_two", title: "A synthetic objective's card", maxUsd: 5 })} presence="" approveLabel="Approve" declineLabel="Deny" onApprove={noop} onDecline={noop} declineNeedsPresence whyId="story-why" data-pending="ap_two" />
    </div>
  ),
};

// U1.8's gate (docs/U1-8-GATE.md, 1b item 2): pages drawn like a story, for checks that read what they draw, never
// listed among the stories. A story carries an approved baseline; these carry none, so your baselines are unchanged.
export const FIXTURES: Record<string, () => ReactNode> = {
  // The identity glyph and agents' monograms, for the check that decoration never imitates data.
  "identity-marks": () => (
    <div className="flex flex-wrap items-center gap-4 text-text">
      {[1, 7, 42, 999, 0x5eed, 0xabcdef].map((seed) => <IdentityGlyph key={seed} seed={seed} size={30} />)}
      {["Novelty Analyst", "Research Critic", "Experimental Engineer", "Paper Author"].map((name) => <Monogram key={name} name={name} />)}
    </div>
  ),
};

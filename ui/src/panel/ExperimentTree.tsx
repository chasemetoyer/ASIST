// U1.7 (docs/U1-7-PERFORMANCE.md §3.1): the experiments pane's tree, its own module, so the lineage graph
// (React Flow) loads when you switch the pane to Tree, not with the app. Moved as it was from
// ExperimentsPane.tsx.
import { GraphFrame, type GraphEdge, type GraphNode } from "../components/GraphFrame";
import { Mark } from "../components/Mark";
import { FolderTree, Play, Plus, Square, SquareTerminal } from "lucide-react";
import { Handle, Position, type Node, type NodeProps } from "@xyflow/react";
import { relativeTime, type Experiment } from "../api";
import { StatusDot } from "../ui";
import { layoutTree } from "../lineage";

export type CardActions = { onRun: () => void; onStop: () => void; onLogs: () => void; onCode: () => void; onChild: () => void };

type CardData = { experiment: Experiment; actions: CardActions };

function ExperimentCard({ data }: NodeProps<Node<CardData>>) {
  const e = data.experiment;
  return (
    <div className="w-[250px] rounded-md border border-border bg-background text-xs leading-snug shadow-sm">
      <Handle type="target" position={Position.Top} className="!opacity-0" />
      <div className="px-2.5 pt-2 pb-1.5">
        <div className="flex items-center justify-between text-xs text-subtext">
          <span className="capitalize">{e.kind}{e.origin ? " · agent's" : ""}{e.archivedAt ? " · archived" : ""}</span>
          <StatusDot status={e.status} />
        </div>
        <div className="mt-1 truncate font-semibold text-text">{e.slug}</div>
        <div className="mt-0.5 line-clamp-2 text-text">{e.title}</div>
        <div className="mt-1.5 flex items-center justify-between text-xs text-subtext">
          <span className="flex items-center gap-1" data-runs={e.runCount ? (e.status === "failed" ? "failed" : "ran") : "none"}>Runs {e.runCount ? <Mark tone={e.status === "failed" ? "bad" : "ok"} /> : "no runs"}</span>
          <span className="font-mono">{relativeTime(e.lastRunAt) === "–" ? "" : relativeTime(e.lastRunAt)}</span>
        </div>
      </div>
      <div className="nodrag flex items-center gap-2 border-t border-border-variant px-2.5 py-1.5 text-xs text-text">
        {e.status === "running" || e.status === "queued" ? (
          <button type="button" onClick={data.actions.onStop} className="flex items-center gap-1 hover:underline"><Square size={11} /> Stop</button>
        ) : (
          <button type="button" onClick={data.actions.onRun} className="flex items-center gap-1 hover:underline"><Play size={12} /> Run</button>
        )}
        <button type="button" onClick={data.actions.onLogs} disabled={!e.runCount} className="flex items-center gap-1 enabled:hover:underline disabled:opacity-40"><SquareTerminal size={12} /> Logs</button>
        <button type="button" onClick={data.actions.onCode} aria-label={`Open the project's files, from ${e.slug}`} className="flex items-center gap-1 hover:underline"><FolderTree size={12} /> Files</button>
        <span className="flex-1" />
        <button type="button" onClick={data.actions.onChild} aria-label="New child experiment" className="rounded hover:bg-surface"><Plus size={13} /></button>
      </div>
      <Handle type="source" position={Position.Bottom} className="!opacity-0" />
    </div>
  );
}

const nodeTypes = { experiment: ExperimentCard };

export default function ExperimentTree({ experiments, actions }: { experiments: Experiment[]; actions: (e: Experiment) => CardActions }) {
  const positions = layoutTree(experiments);
  // Top-down lineage in the shared graph frame (U1.2): today's positions, each edge labelled.
  const nodes: GraphNode[] = experiments.map((e) => ({ id: e.id, type: "experiment", position: positions.get(e.id) ?? { x: 0, y: 0 }, data: { experiment: e, actions: actions(e) } as CardData }));
  const edges: GraphEdge[] = experiments.filter((e) => e.parentId).map((e) => ({ source: e.parentId!, target: e.id, relation: "child" }));
  return <GraphFrame direction="lineage" label="Experiment lineage" nodes={nodes} edges={edges} nodeTypes={nodeTypes} />;
}

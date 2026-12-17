// U1.2: the graph frame on @xyflow/react (docs/U1-2-COMPONENTS.md; design system §7). Lineage runs
// top-down; citations run left to right (sources, claims, inferences, hypotheses, designs). Nodes are
// real records only; each edge carries its relation's label; positions are given or laid out in
// layers, never by a force layout that would imply clusters that aren't there. Each edge ends in an
// arrowhead at the record it points to: a citation runs from the citing record to the cited one, so in
// citations every edge runs leftward, from a node's left side to the next column's right side.
import { Background, BackgroundVariant, MarkerType, Position, ReactFlow, type Edge, type Node, type NodeTypes } from "@xyflow/react";
import type { ReactNode } from "react";
import { cx } from "../cx";

export type GraphNode = { id: string; label?: string; layer?: number; type?: string; data?: Record<string, unknown>; position?: { x: number; y: number }; emphasis?: boolean };
export type GraphEdge = { source: string; target: string; relation: string };

type Direction = "lineage" | "citations";
// Where a node's outgoing and incoming edges attach, the space between layers (wide enough for an edge's
// label between citation columns), and the fit.
const SIDES: Record<Direction, { sourcePosition: Position; targetPosition: Position }> = {
  lineage: { sourcePosition: Position.Bottom, targetPosition: Position.Top },
  citations: { sourcePosition: Position.Left, targetPosition: Position.Right },
};
const GAPS: Record<Direction, { across: number; along: number }> = { lineage: { across: 180, along: 60 }, citations: { across: 240, along: 60 } };
const FITS: Record<Direction, { padding: number; maxZoom: number }> = { lineage: { padding: 0.25, maxZoom: 1 }, citations: { padding: 0.1, maxZoom: 1 } };

/** Layers, in order: lineage stacks them top-down, citations left to right. */
export function layered(nodes: GraphNode[], direction: Direction, gap = GAPS[direction]): Map<string, { x: number; y: number }> {
  const out = new Map<string, { x: number; y: number }>();
  const byLayer = new Map<number, GraphNode[]>();
  for (const n of nodes) byLayer.set(n.layer ?? 0, [...(byLayer.get(n.layer ?? 0) ?? []), n]);
  for (const [layer, ns] of byLayer) {
    ns.forEach((n, i) => out.set(n.id, direction === "citations" ? { x: layer * gap.across, y: i * gap.along } : { x: i * gap.across, y: layer * gap.along * 2 }));
  }
  return out;
}

export function GraphFrame({ label, direction, nodes, edges, nodeTypes, picture, onNodeOpen, className, children, gap, nodeWidth }: {
  label: string;
  /** U1.4: the space between layers, where a narrow frame needs it tighter (defaults as before). */
  gap?: { across: number; along: number };
  /** U1.4: a narrower node, for a narrow frame, with 6 px side padding (React Flow's default node is
   *  150 px wide, with 10 px). */
  nodeWidth?: number;
  direction: Direction;
  nodes: GraphNode[];
  edges: GraphEdge[];
  nodeTypes?: NodeTypes;
  /** A picture only: nothing in it is focusable, and the caller gives its keyboard path apart. */
  picture?: boolean;
  onNodeOpen?: (id: string) => void;
  className?: string;
  children?: ReactNode;
}) {
  const auto = layered(nodes.filter((n) => !n.position), direction, gap ?? GAPS[direction]);
  const flowNodes: Node[] = nodes.map((n) => ({
    id: n.id,
    type: n.type,
    position: n.position ?? auto.get(n.id) ?? { x: 0, y: 0 },
    data: n.data ?? { label: n.label ?? n.id },
    style: n.emphasis || nodeWidth ? { ...(n.emphasis ? { fontWeight: 600 } : {}), ...(nodeWidth ? { width: nodeWidth, paddingInline: 6 } : {}) } : undefined,
    ...SIDES[direction],
  }));
  const flowEdges: Edge[] = edges.map((e) => ({ id: `${e.source}->${e.target}`, source: e.source, target: e.target, label: e.relation, data: { relation: e.relation }, markerEnd: { type: MarkerType.ArrowClosed } }));
  const flow = (
    <ReactFlow
      nodes={flowNodes}
      edges={flowEdges}
      nodeTypes={nodeTypes}
      fitView
      fitViewOptions={FITS[direction]}
      minZoom={0.3}
      defaultMarkerColor="var(--xy-edge-stroke)"
      nodesConnectable={false}
      nodesDraggable={false}
      {...(picture ? { nodesFocusable: false, edgesFocusable: false, elementsSelectable: false } : {})}
      onNodeClick={onNodeOpen ? (_, n) => onNodeOpen(n.id) : undefined}
      proOptions={{ hideAttribution: true }}
    >
      <Background variant={BackgroundVariant.Dots} gap={16} size={1} />
      {children}
    </ReactFlow>
  );
  return picture ? (
    <div role="img" aria-label={label} data-graph={direction} className={cx("h-48 rounded border border-border-variant", className)}>{flow}</div>
  ) : (
    <div role="group" aria-label={label} data-graph={direction} className={cx("min-h-0 flex-1", className)}>{flow}</div>
  );
}

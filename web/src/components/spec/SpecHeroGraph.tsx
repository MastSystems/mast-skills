import { useCallback, useMemo } from "react";
import { useNavigate } from "@tanstack/react-router";
import dagre from "@dagrejs/dagre";
import {
  Background,
  Controls,
  ReactFlow,
  ReactFlowProvider,
  type Edge,
  type Node,
} from "@xyflow/react";
import "@xyflow/react/dist/style.css";
import type { EdgeKind, Neighbor, Status } from "@/domain";
import { EDGE_COLOR, EDGE_LABEL } from "@/lib/edgeKinds";
import { SpecNode, type SpecNodeData } from "@/components/xray/SpecNode";
import { ComponentNode, type ComponentNodeData } from "@/components/xray/ComponentNode";

/**
 * Hero-graph view for the spec-detail page. Center node = the focused spec
 * (rendered with an `--accent` ring so it reads as the hero). One ring of
 * immediate neighbors around it: inbound on the left, outbound on the right.
 *
 * Edges are coloured by `EdgeKind` using the same `--edge-*` tokens as the
 * X-Ray canvas and the per-kind breakdown panel. Clicking a neighbor node
 * navigates to that spec's detail page. The `dimEdge` prop dims every edge
 * except the selected kind so the panel can drive a "highlight just this
 * kind" interaction.
 */
export interface SpecHeroGraphProps {
  heroId: string;
  heroTitle: string;
  heroStatus: Status;
  neighbors: ReadonlyArray<Neighbor>;
  /** When set, every edge of a different kind is heavily dimmed. */
  highlightKind: EdgeKind | null;
}

const nodeTypes = { spec: SpecNode, component: ComponentNode };

const HERO_W = 220;
const HERO_H = 64;
const NODE_W = 180;
const NODE_H = 56;
const COMP_W = 180;
const COMP_H = 56;
const NODESEP = 18;
const RANKSEP = 140;

// Dashed edge styles per kind — mirrors the X-Ray convention so the visual
// vocabulary is consistent across the SPA.
const EDGE_DASH: Partial<Record<EdgeKind, string>> = {
  Cites: "1 4",
  References: "4 2",
  attaches: "6 3",
};

interface LaidNode {
  id: string;
  x: number;
  y: number;
  kind: "hero" | "spec" | "component";
  data: Neighbor | null;
}

interface LaidEdge {
  from: string;
  to: string;
  kind: EdgeKind;
}

/**
 * Lay out the hero plus its one-hop ring with dagre. Inbound nodes
 * (direction === "in") end up to the LEFT of the hero, outbound to the
 * RIGHT, by virtue of edge direction + `rankdir: LR`. Duplicate (id, edge,
 * direction) tuples are collapsed so the same neighbor doesn't render
 * twice if it appears under two kinds.
 */
function layout(
  heroId: string,
  neighbors: ReadonlyArray<Neighbor>,
): { nodes: LaidNode[]; edges: LaidEdge[]; width: number; height: number } {
  // Dedup neighbors by (id, direction, edge). Same id can legitimately
  // appear in both directions (A depends on me AND I depend on A — rare
  // but possible) or under multiple edge kinds; keep each (id, direction,
  // edge) tuple once so we render one ring node per tuple.
  const seen = new Set<string>();
  const uniq: Neighbor[] = [];
  for (const n of neighbors) {
    const key = `${n.direction}|${n.edge}|${n.id}`;
    if (seen.has(key)) continue;
    seen.add(key);
    uniq.push(n);
  }

  const g = new dagre.graphlib.Graph({ directed: true, multigraph: true });
  g.setGraph({
    rankdir: "LR",
    nodesep: NODESEP,
    ranksep: RANKSEP,
    edgesep: 8,
    marginx: 16,
    marginy: 16,
    ranker: "tight-tree",
  });
  g.setDefaultEdgeLabel(() => ({}));

  g.setNode(heroId, { width: HERO_W, height: HERO_H });
  for (const n of uniq) {
    // Distinct dagre node id per (direction, edge, id) tuple so the same
    // neighbor sitting on two different edges renders as two ring nodes
    // (one per kind). The visual node still shows the original id/label.
    const nid = `${n.direction}|${n.edge}|${n.id}`;
    const w = n.kind === "component" ? COMP_W : NODE_W;
    const h = n.kind === "component" ? COMP_H : NODE_H;
    g.setNode(nid, { width: w, height: h });
    if (n.direction === "out") {
      g.setEdge(heroId, nid, {}, `e-${nid}`);
    } else {
      g.setEdge(nid, heroId, {}, `e-${nid}`);
    }
  }

  dagre.layout(g);

  let minX = Infinity;
  let minY = Infinity;
  let maxX = -Infinity;
  let maxY = -Infinity;
  const placed = new Map<string, { x: number; y: number; w: number; h: number }>();
  for (const id of g.nodes()) {
    const n = g.node(id) as { x: number; y: number; width: number; height: number };
    const x = n.x - n.width / 2;
    const y = n.y - n.height / 2;
    placed.set(id, { x, y, w: n.width, h: n.height });
    if (x < minX) minX = x;
    if (y < minY) minY = y;
    if (x + n.width > maxX) maxX = x + n.width;
    if (y + n.height > maxY) maxY = y + n.height;
  }
  if (!isFinite(minX)) {
    minX = 0;
    minY = 0;
    maxX = HERO_W;
    maxY = HERO_H;
  }

  // Build a lookup so we can recover the original Neighbor without re-parsing
  // the synthesised dagre id (which is a pipe-joined tuple that would break
  // for any future spec id that contains a pipe).
  const byNid = new Map<string, Neighbor>();
  for (const n of uniq) {
    byNid.set(`${n.direction}|${n.edge}|${n.id}`, n);
  }

  const out: LaidNode[] = [];
  for (const [id, p] of placed) {
    if (id === heroId) {
      out.push({
        id: heroId,
        x: p.x - minX,
        y: p.y - minY,
        kind: "hero",
        data: null,
      });
      continue;
    }
    const match = byNid.get(id);
    if (!match) continue;
    out.push({
      id,
      x: p.x - minX,
      y: p.y - minY,
      kind: match.kind,
      data: match,
    });
  }

  const edges: LaidEdge[] = uniq.map((n) => {
    const nid = `${n.direction}|${n.edge}|${n.id}`;
    return n.direction === "out"
      ? { from: heroId, to: nid, kind: n.edge }
      : { from: nid, to: heroId, kind: n.edge };
  });

  return { nodes: out, edges, width: maxX - minX, height: maxY - minY };
}

function SpecHeroGraphInner({
  heroId,
  heroTitle,
  heroStatus,
  neighbors,
  highlightKind,
}: SpecHeroGraphProps) {
  const navigate = useNavigate();

  const onOpen = useCallback(
    (id: string) => {
      navigate({ to: "/spec/$specId", params: { specId: id } });
    },
    [navigate],
  );
  // The hero node reuses the shared SpecNode component but should not
  // navigate when clicked (we're already on its page). Clicking the hero
  // re-fetches the same page, which is harmless but pointless — a no-op
  // keeps it inert. Component ring-nodes don't use `onOpen` at all.
  const heroNoop = useCallback(() => {}, []);

  const laid = useMemo(() => layout(heroId, neighbors), [heroId, neighbors]);

  const flowNodes: Node[] = useMemo(() => {
    const out: Node[] = [];
    for (const ln of laid.nodes) {
      if (ln.kind === "hero") {
        out.push({
          id: ln.id,
          type: "spec",
          position: { x: ln.x, y: ln.y },
          selectable: false,
          draggable: false,
          data: {
            specId: heroId,
            title: heroTitle,
            status: heroStatus,
            dimmed: false,
            magnified: false,
            dimmedByHover: false,
            tier: 4,
            onOpen: heroNoop,
            mass: 0,
          } satisfies SpecNodeData,
          // Hero gets an --accent ring to stand out; xyflow's `selected`
          // styling already does this, so we mark it selected.
          selected: true,
          // Hero is sized larger than ring nodes — xyflow honours the
          // component's intrinsic size, so we apply HERO_W/HERO_H via inline
          // style on the wrapper.
          style: { width: HERO_W, height: HERO_H },
        });
        continue;
      }
      const n = ln.data!;
      if (ln.kind === "component") {
        out.push({
          id: ln.id,
          type: "component",
          position: { x: ln.x, y: ln.y },
          draggable: false,
          data: {
            componentId: n.id,
            name: n.label,
            domain: n.sublabel ?? "",
            dimmed: false,
            magnified: false,
            dimmedByHover: false,
            tier: 3,
            mass: 0,
          } satisfies ComponentNodeData,
        });
      } else {
        out.push({
          id: ln.id,
          type: "spec",
          position: { x: ln.x, y: ln.y },
          draggable: false,
          data: {
            specId: n.id,
            title: n.label,
            status: n.status ?? "unset",
            dimmed: false,
            magnified: false,
            dimmedByHover: false,
            tier: 3,
            onOpen,
            mass: 0,
          } satisfies SpecNodeData,
        });
      }
    }
    return out;
  }, [laid, heroId, heroTitle, heroStatus, onOpen, heroNoop]);

  const flowEdges: Edge[] = useMemo(() => {
    return laid.edges.map((e, i) => {
      const inFocus = !highlightKind || e.kind === highlightKind;
      return {
        id: `he-${i}-${e.kind}-${e.from}-${e.to}`,
        source: e.from,
        target: e.to,
        label: EDGE_LABEL[e.kind],
        labelStyle: {
          fontSize: 10,
          fill: "var(--text-secondary)",
          opacity: inFocus ? 1 : 0.2,
        },
        labelBgStyle: { fill: "var(--bg-canvas)", opacity: inFocus ? 0.9 : 0.2 },
        labelBgPadding: [4, 2],
        labelBgBorderRadius: 3,
        style: {
          stroke: EDGE_COLOR[e.kind],
          strokeDasharray: EDGE_DASH[e.kind],
          strokeWidth: e.kind === "Extends" ? 2 : 1.25,
          opacity: inFocus ? 1 : 0.12,
        },
      } satisfies Edge;
    });
  }, [laid, highlightKind]);

  const empty = laid.edges.length === 0;

  return (
    <div className="relative h-[480px] w-full overflow-hidden rounded-lg border border-border" style={{ background: "#0f1019" }}>
      {/* Directional labels */}
      <div className="pointer-events-none absolute inset-x-0 top-3 z-10 flex justify-between px-6">
        <span className="font-mono text-[10px] uppercase tracking-widest" style={{ color: "rgba(255,255,255,0.25)" }}>
          incoming
        </span>
        <span className="font-mono text-[10px] uppercase tracking-widest" style={{ color: "rgba(255,255,255,0.25)" }}>
          outgoing
        </span>
      </div>
      {empty && (
        <div className="pointer-events-none absolute inset-0 z-10 flex items-center justify-center">
          <p className="rounded px-3 py-1.5 font-mono text-xs" style={{ background: "rgba(255,255,255,0.08)", color: "rgba(255,255,255,0.5)" }}>
            no incoming or outgoing edges — this spec is an island
          </p>
        </div>
      )}
      <ReactFlow
        nodes={flowNodes}
        edges={flowEdges}
        nodeTypes={nodeTypes}
        fitView
        fitViewOptions={{ padding: 0.15, maxZoom: 1.1 }}
        minZoom={0.3}
        maxZoom={2}
        nodesDraggable={false}
        nodesConnectable={false}
        panOnDrag
        proOptions={{ hideAttribution: true }}
      >
        <Background gap={24} size={1} color="rgba(255,255,255,0.03)" />
        <Controls showInteractive={false} />
      </ReactFlow>
    </div>
  );
}

export function SpecHeroGraph(props: SpecHeroGraphProps) {
  return (
    <ReactFlowProvider>
      <SpecHeroGraphInner {...props} />
    </ReactFlowProvider>
  );
}

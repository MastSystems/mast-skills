// Global X-Ray layout: one dagre seed + one d3-force sim over the whole graph.
//
// Sim decays to alphaTarget=0 (fully settled). Callers read positions from
// handle.nodes (mutated in place) via a requestAnimationFrame pump.

import dagre from "@dagrejs/dagre";
import {
  forceCollide,
  forceLink,
  forceManyBody,
  forceRadial,
  forceSimulation,
  forceX,
  forceY,
  type Simulation,
  type SimulationNodeDatum,
  type SimulationLinkDatum,
} from "d3-force";
import type { EdgeKind, XRayEdge } from "@/domain";

export type Layer = "L7" | "L6" | "L0";

export interface SimNode extends SimulationNodeDatum {
  id: string;
  layer: Layer;
  degree: number;
  fx?: number | null;
  fy?: number | null;
}

export interface XRayLayoutHandle {
  sim: Simulation<SimNode, SimulationLinkDatum<SimNode>>;
  nodes: ReadonlyArray<SimNode>;
  bumpAlpha: (target: number) => void;
  stop: () => void;
}

export interface LayoutInput {
  specIds: ReadonlyArray<string>;
  componentIds: ReadonlyArray<string>;
  edges: ReadonlyArray<XRayEdge>;
  componentDomain: ReadonlyMap<string, string>;             // compId -> domainId
  specAttachedDomains: ReadonlyMap<string, ReadonlyArray<string>>; // specId -> [domainId]
  dominantDomain: ReadonlyMap<string, string>;              // nodeId -> domainId
  activeKinds: ReadonlySet<EdgeKind>;                       // edge kinds currently visible
  sameDomainOnly?: boolean;                                  // suppress cross-domain links in layout
}

const SEED_NODESEP = 60;
const SEED_RANKSEP = 200;

// LINK_BASE_DISTANCE: rest length for a single-edge pair; heavier pairs are sqrt(weight) shorter.
// LINK_MAX_STRENGTH: cap so no single pair dominates.
const LINK_BASE_DISTANCE = 320;
const LINK_MAX_STRENGTH = 0.7;

type WeightedLink = SimulationLinkDatum<SimNode> & { weight: number };

// Edges that participate in the dagre seed. Ambient and cross-layer edges
// distort rank assignment, so we omit them.
const SEED_EDGE_KINDS: ReadonlySet<EdgeKind> = new Set(["DependsOn", "Extends", "Connects"]);

const CHARGE_STRENGTH = -480;
const CHARGE_DISTANCE_MAX = 1000;
const COLLIDE_RADIUS = 22;
const COLLIDE_STRENGTH = 0.6;
const COLLIDE_ITERATIONS = 2;
const CLUSTER_COMP_STRENGTH = 0.12;
const CLUSTER_SPEC_STRENGTH = 0.08;
const ANCHOR_R = 340;

// Connectivity-based gravity: high-degree nodes are pulled toward the center,
// low-degree nodes drift to the outer rim.
const GRAVITY_MIN_RADIUS = 60;
const GRAVITY_MAX_RADIUS = 600;
const GRAVITY_STRENGTH = 0.06;

function dagreSeed(
  specIds: ReadonlyArray<string>,
  componentIds: ReadonlyArray<string>,
  edges: ReadonlyArray<XRayEdge>,
): Map<string, { x: number; y: number }> {
  const seed = new Map<string, { x: number; y: number }>();
  if (specIds.length + componentIds.length === 0) return seed;

  const g = new dagre.graphlib.Graph({ directed: true, multigraph: true });
  g.setGraph({
    rankdir: "LR",
    nodesep: SEED_NODESEP,
    ranksep: SEED_RANKSEP,
    edgesep: 12,
    marginx: 0,
    marginy: 0,
    ranker: "tight-tree",
  });
  g.setDefaultEdgeLabel(() => ({}));

  for (const id of specIds) g.setNode(id, { width: 96, height: 52 });
  for (const id of componentIds) g.setNode(id, { width: 96, height: 52 });

  const ids = new Set<string>([...specIds, ...componentIds]);
  let eseq = 0;
  for (const e of edges) {
    if (!SEED_EDGE_KINDS.has(e.kind)) continue;
    if (e.from === e.to) continue;
    if (!ids.has(e.from) || !ids.has(e.to)) continue;
    g.setEdge(e.from, e.to, {}, `e${eseq++}`);
  }
  dagre.layout(g);

  let jitter = 0;
  for (const id of ids) {
    const n = g.node(id) as { x?: number; y?: number } | undefined;
    if (n && typeof n.x === "number" && typeof n.y === "number") {
      seed.set(id, { x: n.x, y: n.y });
    } else {
      seed.set(id, { x: jitter * 13, y: jitter * 7 });
      jitter += 1;
    }
  }
  return seed;
}

export function startXRayLayout(input: LayoutInput): XRayLayoutHandle {
  const { specIds, componentIds } = input;
  const specSet = new Set(specIds);

  // Derive unique domains from both maps (deterministic order).
  const domainSet = new Set<string>();
  for (const dom of input.componentDomain.values()) domainSet.add(dom);
  for (const doms of input.specAttachedDomains.values()) for (const d of doms) domainSet.add(d);
  const domainList = [...domainSet].sort();

  // Pin one planet per domain in a regular hexagon at radius ANCHOR_R.
  const planetById = new Map<string, { id: string; x: number; y: number }>();
  domainList.forEach((dom, i) => {
    const theta = -Math.PI / 2 + (i / domainList.length) * Math.PI * 2;
    planetById.set(dom, {
      id: `@domain:${dom}`,
      x: Math.cos(theta) * ANCHOR_R,
      y: Math.sin(theta) * ANCHOR_R,
    });
  });

  // Filter edges to active kinds, then optionally to same-domain pairs only.
  const filteredEdges = input.edges.filter(e => {
    if (!input.activeKinds.has(e.kind)) return false;
    if (input.sameDomainOnly) {
      const fd = input.dominantDomain.get(e.from);
      const td = input.dominantDomain.get(e.to);
      if (!fd || !td || fd !== td) return false;
    }
    return true;
  });

  const seed = dagreSeed(specIds, componentIds, filteredEdges);

  // Pre-compute degree per node from active edges (L7/L6 only).
  const allIds = new Set<string>([...specIds, ...componentIds]);
  const degreeAccum = new Map<string, number>();
  for (const id of allIds) degreeAccum.set(id, 0);
  for (const e of filteredEdges) {
    if (e.from === e.to) continue;
    if (!allIds.has(e.from) || !allIds.has(e.to)) continue;
    degreeAccum.set(e.from, degreeAccum.get(e.from)! + 1);
    degreeAccum.set(e.to, degreeAccum.get(e.to)! + 1);
  }
  const maxDegree = Math.max(1, ...degreeAccum.values());

  const nodes: SimNode[] = [];
  for (const id of allIds) {
    const p = seed.get(id) ?? { x: 0, y: 0 };
    nodes.push({
      id,
      layer: specSet.has(id) ? "L7" : "L6",
      degree: degreeAccum.get(id) ?? 0,
      x: p.x,
      y: p.y,
    });
  }

  for (const p of planetById.values()) {
    nodes.push({
      id: p.id,
      layer: "L0",
      degree: 0,
      x: p.x, y: p.y,
      fx: p.x, fy: p.y,
    });
  }

  const nodeIds = new Set(nodes.map((n) => n.id));

  const pairWeight = new Map<string, { from: string; to: string; weight: number }>();
  for (const e of filteredEdges) {
    if (!nodeIds.has(e.from) || !nodeIds.has(e.to)) continue;
    if (e.from === e.to) continue;
    if (e.from.startsWith("@domain:") || e.to.startsWith("@domain:")) continue;
    const key = e.from < e.to ? `${e.from}|${e.to}` : `${e.to}|${e.from}`;
    const entry = pairWeight.get(key);
    if (entry) {
      entry.weight += 1;
    } else {
      pairWeight.set(key, { from: e.from, to: e.to, weight: 1 });
    }
  }
  const links: WeightedLink[] = Array.from(pairWeight.values()).map(({ from, to, weight }) => ({
    source: from,
    target: to,
    weight,
  }));

  const sim: Simulation<SimNode, SimulationLinkDatum<SimNode>> = forceSimulation(nodes)
    .force(
      "link",
      forceLink<SimNode, WeightedLink>(links)
        .id((d) => d.id)
        .distance((l) => LINK_BASE_DISTANCE / Math.sqrt(l.weight))
        .strength((l) => Math.min(0.08 * l.weight, LINK_MAX_STRENGTH)),
    )
    .force(
      "charge",
      forceManyBody<SimNode>().strength(CHARGE_STRENGTH).distanceMax(CHARGE_DISTANCE_MAX),
    )
    .force(
      "collide",
      forceCollide<SimNode>(COLLIDE_RADIUS).strength(COLLIDE_STRENGTH).iterations(COLLIDE_ITERATIONS),
    )
    .force(
      "gravity",
      forceRadial<SimNode>(
        (d) => {
          if (d.layer === "L0") return ANCHOR_R;
          const t = d.degree / maxDegree;
          return GRAVITY_MAX_RADIUS - t * (GRAVITY_MAX_RADIUS - GRAVITY_MIN_RADIUS);
        },
        0,
        0,
      ).strength((d) => (d.layer === "L0" ? 0 : GRAVITY_STRENGTH)),
    )
    .force(
      "cluster-x",
      forceX<SimNode>((d) => {
        if (d.layer === "L0") return d.fx ?? 0;
        const dom = input.componentDomain.get(d.id) ?? input.dominantDomain.get(d.id);
        return dom ? (planetById.get(dom)?.x ?? 0) : 0;
      }).strength((d) => {
        if (d.layer === "L0") return 0;
        return input.componentDomain.has(d.id)
          ? CLUSTER_COMP_STRENGTH
          : (input.dominantDomain.has(d.id) ? CLUSTER_SPEC_STRENGTH : 0);
      }),
    )
    .force(
      "cluster-y",
      forceY<SimNode>((d) => {
        if (d.layer === "L0") return d.fy ?? 0;
        const dom = input.componentDomain.get(d.id) ?? input.dominantDomain.get(d.id);
        return dom ? (planetById.get(dom)?.y ?? 0) : 0;
      }).strength((d) => {
        if (d.layer === "L0") return 0;
        return input.componentDomain.has(d.id)
          ? CLUSTER_COMP_STRENGTH
          : (input.dominantDomain.has(d.id) ? CLUSTER_SPEC_STRENGTH : 0);
      }),
    )
    // alphaDecay(0.05) makes the initial energetic settle resolve in ~2s, then stops.
    .alphaMin(0.001)
    .alphaTarget(0)
    .alphaDecay(0.05)
    .alpha(0.3);

  return {
    sim,
    nodes,
    bumpAlpha: (target: number) => {
      sim.alpha(Math.max(sim.alpha(), target));
    },
    stop: () => sim.stop(),
  };
}

export const NODE_SIZE = {
  spec: { width: 96, height: 52 },
  component: { width: 96, height: 52 },
};

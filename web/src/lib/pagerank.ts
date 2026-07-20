import type { EdgeKind } from "@/domain";

export const EDGE_WEIGHTS: Record<EdgeKind, number> = {
  Cites: 1.0,
  DependsOn: 0.8,
  Extends: 0.7,
  Connects: 0.5,
  attaches: 0.3,
  References: 0.2,
  Targets: 0.15,
};

const DAMPING = 0.85;
const MAX_ITERATIONS = 50;
const CONVERGENCE_THRESHOLD = 1e-6;

interface Edge {
  from: string;
  to: string;
  kind: EdgeKind;
}

/**
 * Weighted PageRank. Returns map node id -> score in [0,1] (un-normalised;
 * sum is approximately 1.0).
 */
export function pagerank(nodes: ReadonlyArray<string>, edges: ReadonlyArray<Edge>): Map<string, number> {
  const N = nodes.length;
  if (N === 0) return new Map();

  // Outbound weight sum per source — used to normalise the contribution
  // of each source to its destinations.
  const outWeightSum = new Map<string, number>();
  // Inbound edges per destination, as [src, weight] pairs.
  const inbound = new Map<string, Array<[string, number]>>();
  for (const id of nodes) {
    outWeightSum.set(id, 0);
    inbound.set(id, []);
  }
  const nodeSet = new Set(nodes);
  for (const e of edges) {
    if (!nodeSet.has(e.from) || !nodeSet.has(e.to)) continue;
    if (e.from === e.to) continue;
    const w = EDGE_WEIGHTS[e.kind];
    outWeightSum.set(e.from, (outWeightSum.get(e.from) ?? 0) + w);
    inbound.get(e.to)!.push([e.from, w]);
  }

  let scores = new Map<string, number>();
  for (const id of nodes) scores.set(id, 1 / N);

  const teleport = (1 - DAMPING) / N;

  for (let iter = 0; iter < MAX_ITERATIONS; iter++) {
    const next = new Map<string, number>();
    // Dangling-node mass: nodes with zero outbound get redistributed
    // uniformly to all nodes (standard PR treatment).
    let danglingMass = 0;
    for (const id of nodes) {
      if ((outWeightSum.get(id) ?? 0) === 0) {
        danglingMass += scores.get(id) ?? 0;
      }
    }
    const danglingShare = (DAMPING * danglingMass) / N;
    for (const id of nodes) {
      let inbound_contribution = 0;
      for (const [src, w] of inbound.get(id)!) {
        const srcOut = outWeightSum.get(src) ?? 0;
        if (srcOut === 0) continue;
        inbound_contribution += ((scores.get(src) ?? 0) * w) / srcOut;
      }
      next.set(id, teleport + danglingShare + DAMPING * inbound_contribution);
    }
    // Convergence check (L1 norm of delta)
    let delta = 0;
    for (const id of nodes) {
      delta += Math.abs((next.get(id) ?? 0) - (scores.get(id) ?? 0));
    }
    scores = next;
    if (delta < CONVERGENCE_THRESHOLD) break;
  }

  return scores;
}

import type { EdgeKind } from "@/domain";
import { EDGE_WEIGHTS } from "./pagerank";

export interface DominantInput {
  specs: ReadonlyArray<{ id: string; attached: ReadonlyArray<string> }>;
  components: ReadonlyArray<{ id: string; domain: string }>;
  edges: ReadonlyArray<{ from: string; to: string; kind: EdgeKind }>;
}

const DECLARED_PRIOR = 3;
const PASSES = 3;

/**
 * Compute each node's dominant domain. Components keep their declared domain
 * (authoritative). Specs accumulate votes: each declared attaches[i] contributes
 * DECLARED_PRIOR (=3); each edge to a neighbour contributes EDGE_WEIGHTS[kind]
 * toward the neighbour's current dominant domain. Iterated PASSES times so
 * component-driven votes propagate through spec→spec links before settling.
 */
export function computeDominantDomain(input: DominantInput): Map<string, string> {
  const dom = new Map<string, string>();
  for (const c of input.components) dom.set(c.id, c.domain);

  for (let p = 0; p < PASSES; p++) {
    for (const s of input.specs) {
      const votes = new Map<string, number>();
      for (const d of s.attached) votes.set(d, (votes.get(d) ?? 0) + DECLARED_PRIOR);
      for (const e of input.edges) {
        if (e.from !== s.id && e.to !== s.id) continue;
        const other = e.from === s.id ? e.to : e.from;
        const od = dom.get(other);
        if (!od) continue;
        const w = EDGE_WEIGHTS[e.kind] ?? 0.3;
        votes.set(od, (votes.get(od) ?? 0) + w);
      }
      let best: string | undefined = s.attached[0];
      let bestV = -Infinity;
      for (const [d, v] of votes) {
        if (v > bestV) { bestV = v; best = d; }
      }
      if (best !== undefined) dom.set(s.id, best);
    }
  }
  return dom;
}

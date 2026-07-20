import type { EdgeKind, XRayEdge } from "@/domain";
import { EDGE_WEIGHTS } from "./pagerank";

export interface CompositeEdge {
  from: string;
  to: string;
  kinds: ReadonlySet<EdgeKind>;
  weight: number;
}

/**
 * Group all edges by ORDERED (from, to) pair into one composite per pair.
 * Filter out kinds not in `activeKinds` first; pairs whose whole kind-set is
 * filtered out are dropped. Weight = Σ EDGE_WEIGHTS over the surviving kinds.
 *
 * The collapse is ordered (a→b ≠ b→a). Direction carries meaning across
 * Cites (citation), Extends (inheritance), and DependsOn (import).
 */
export function collapseEdges(
  edges: ReadonlyArray<XRayEdge>,
  activeKinds: ReadonlySet<EdgeKind>,
): CompositeEdge[] {
  const map = new Map<string, { from: string; to: string; kinds: Set<EdgeKind>; weight: number }>();
  for (const e of edges) {
    if (!activeKinds.has(e.kind)) continue;
    const key = `${e.from}|${e.to}`;
    const cur = map.get(key) ?? { from: e.from, to: e.to, kinds: new Set<EdgeKind>(), weight: 0 };
    if (!cur.kinds.has(e.kind)) {
      cur.kinds.add(e.kind);
      cur.weight += EDGE_WEIGHTS[e.kind] ?? 0.3;
    }
    map.set(key, cur);
  }
  return [...map.values()];
}

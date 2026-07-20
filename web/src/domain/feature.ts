import type { SpecDetailQuery, SpecNeighborhoodQuery } from "@/generated/graphql";
import {
  parseStatus,
  type ComponentId,
  type EdgeKind,
  type SpecId,
  type Status,
} from "./types";

type FeatureSpecProto = NonNullable<SpecDetailQuery["spec"]>;

export class FeatureSpec {
  private constructor(
    public readonly id: SpecId,
    public readonly title: string,
    public readonly status: Status,
    public readonly version: number,
    public readonly archetype: string | null,
    public readonly filePath: string,
    public readonly ruleCount: number,
    public readonly formatted: string,
  ) {}

  static fromGraphQL(proto: FeatureSpecProto): FeatureSpec {
    return new FeatureSpec(
      String(proto.id),
      proto.title,
      parseStatus(proto.status),
      proto.version,
      proto.archetype ?? null,
      proto.filePath,
      proto.ruleCount,
      proto.formatted,
    );
  }
}

// ─── Neighborhood ────────────────────────────────────────────────────────

type NeighborhoodProto = NonNullable<SpecNeighborhoodQuery["spec"]>;

export interface RuleSummary {
  ruleId: number;
  status: Status;
  prefix: "MUST" | "MUST NOT" | "SHOULD" | "SHOULD NOT" | "MAY" | null;
}

export interface TargetAnchor {
  filePath: string;
  method: string | null;
  symbol: string;
}

/** Pull the normative-prefix family ("MUST" / "SHOULD" / "MAY") off the raw
 *  prefix string. Negated forms collapse to their positive family for the
 *  count widget — the engineer cares "is it normative?" not "is it negated?". */
export function prefixFamily(prefix: string | null): "MUST" | "SHOULD" | "MAY" | null {
  if (!prefix) return null;
  if (prefix === "MUST" || prefix === "MUST NOT") return "MUST";
  if (prefix === "SHOULD" || prefix === "SHOULD NOT") return "SHOULD";
  if (prefix === "MAY") return "MAY";
  return null;
}

export type NeighborDirection = "in" | "out";
export type NeighborKind = "spec" | "component";

export class Neighbor {
  private constructor(
    public readonly id: string,
    public readonly label: string,
    public readonly sublabel: string | null,
    public readonly kind: NeighborKind,
    public readonly status: Status | null,
    public readonly direction: NeighborDirection,
    public readonly edge: EdgeKind,
  ) {}

  static spec(
    id: SpecId,
    direction: NeighborDirection,
    edge: EdgeKind,
    label?: string,
    status?: Status,
  ): Neighbor {
    return new Neighbor(id, label ?? id, null, "spec", status ?? null, direction, edge);
  }

  static component(
    id: ComponentId,
    name: string,
    domain: string,
    direction: NeighborDirection,
    edge: EdgeKind,
  ): Neighbor {
    return new Neighbor(id, name, domain, "component", null, direction, edge);
  }
}

export class Blocker {
  private constructor(
    public readonly id: SpecId,
    public readonly title: string,
    public readonly status: Status,
  ) {}

  static fromWire(w: { id: string; title: string; status: string }): Blocker {
    return new Blocker(String(w.id), w.title, parseStatus(w.status));
  }
}

export class SpecNeighborhood {
  private constructor(
    public readonly spec: FeatureSpec,
    public readonly neighbors: ReadonlyArray<Neighbor>,
    public readonly blockedBy: ReadonlyArray<Blocker>,
    public readonly rules: ReadonlyArray<RuleSummary>,
    public readonly attachedComponents: ReadonlyArray<{ id: ComponentId; name: string; domain: string }>,
    public readonly targets: ReadonlyArray<TargetAnchor>,
    public readonly defines: ReadonlyArray<string>,
    public readonly invariants: ReadonlyArray<string>,
    public readonly refCount: number,
    public readonly targetCount: number,
  ) {}

  /** Inbound neighbors of a given edge kind. */
  inboundOf(kind: EdgeKind): ReadonlyArray<Neighbor> {
    return this.neighbors.filter((n) => n.direction === "in" && n.edge === kind);
  }
  /** Outbound neighbors of a given edge kind. */
  outboundOf(kind: EdgeKind): ReadonlyArray<Neighbor> {
    return this.neighbors.filter((n) => n.direction === "out" && n.edge === kind);
  }

  /** Per-status rule counts, ordered for the progress sparkbar. */
  ruleStatusBuckets(): Record<Status, number> {
    const acc: Record<Status, number> = {
      pending: 0, queued: 0, active: 0, amended: 0, retired: 0, draft: 0, unset: 0,
    };
    for (const r of this.rules) acc[r.status] += 1;
    return acc;
  }

  /** Per-prefix-family rule counts for the MUST / SHOULD / MAY chip row. */
  rulePrefixBuckets(): { MUST: number; SHOULD: number; MAY: number; none: number } {
    const acc = { MUST: 0, SHOULD: 0, MAY: 0, none: 0 };
    for (const r of this.rules) {
      if (r.prefix === null) acc.none += 1;
      else if (r.prefix === "MUST" || r.prefix === "MUST NOT") acc.MUST += 1;
      else if (r.prefix === "SHOULD" || r.prefix === "SHOULD NOT") acc.SHOULD += 1;
      else acc.MAY += 1;
    }
    return acc;
  }

  /** Distinct L6 domains the spec attaches into. */
  domainCount(): number {
    return new Set(this.attachedComponents.map((c) => c.domain)).size;
  }

  /** Distinct specs that cite into this spec (rule-level cites collapsed). */
  distinctCiters(): number {
    return new Set(this.inboundOf("Cites").map((n) => n.id)).size;
  }

  /** Total inbound depended-on-by count. */
  dependentCount(): number {
    return this.inboundOf("DependsOn").length;
  }

  static fromWire(wire: SpecNeighborhoodQuery): SpecNeighborhood | null {
    if (!wire.spec) return null;
    const p: NeighborhoodProto = wire.spec;
    const spec = FeatureSpec.fromGraphQL(p);

    const neighbors: Neighbor[] = [];

    // ── Outbound ──
    for (const d of p.deps) {
      neighbors.push(Neighbor.spec(String(d.imported), "out", "DependsOn"));
    }
    for (const e of p.extends) {
      neighbors.push(Neighbor.spec(String(e.parent), "out", "Extends"));
    }
    for (const c of p.attachedComponents) {
      neighbors.push(
        Neighbor.component(String(c.id), c.name, String(c.domain), "out", "attaches"),
      );
    }

    // ── Inbound ──
    for (const sid of p.inbound.dependedOnBy) {
      neighbors.push(Neighbor.spec(String(sid), "in", "DependsOn"));
    }
    for (const sid of p.inbound.extendedBy) {
      neighbors.push(Neighbor.spec(String(sid), "in", "Extends"));
    }
    // Aggregate rule-level cites up to the spec level — one inbound edge per
    // distinct citing spec, regardless of how many rules in that spec cite
    // into here. This keeps the hero graph from going hair-ball when one
    // spec cites many rules.
    const citers = new Set<string>();
    for (const c of p.inbound.citedBy) citers.add(String(c.citingSpec));
    for (const sid of citers) {
      neighbors.push(Neighbor.spec(sid, "in", "Cites"));
    }

    const blockedBy = p.blockedBy.map((b) => Blocker.fromWire(b));

    const rules: RuleSummary[] = p.rules.map((r) => {
      const np = r.normativePrefix ?? null;
      const family = prefixFamily(np);
      let prefix: RuleSummary["prefix"] = null;
      if (np === "MUST" || np === "MUST NOT") prefix = np;
      else if (np === "SHOULD" || np === "SHOULD NOT") prefix = np;
      else if (family === "MAY") prefix = "MAY";
      return {
        ruleId: r.ruleId,
        status: parseStatus(r.status),
        prefix,
      };
    });

    const attachedComponents = p.attachedComponents.map((c) => ({
      id: String(c.id),
      name: c.name,
      domain: String(c.domain),
    }));

    const targets: TargetAnchor[] = p.targets.map((t) => ({
      filePath: t.filePath,
      method: t.method ?? null,
      symbol: t.symbol,
    }));

    const defines = p.defines.map((d) => d.key);
    const invariants = p.invariants.map((i) => i.key);

    return new SpecNeighborhood(
      spec,
      neighbors,
      blockedBy,
      rules,
      attachedComponents,
      targets,
      defines,
      invariants,
      p.refCount,
      p.targetCount,
    );
  }
}

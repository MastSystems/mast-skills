import type { XRayCorpusQuery } from "@/generated/graphql";
import { EDGE_KINDS } from "@/lib/edgeKinds";
import {
  parseStatus,
  type ComponentId,
  type EdgeKind,
  type SpecId,
  type Status,
} from "./types";

type XRayNodeProto = XRayCorpusQuery["specs"][number];
type ComponentProto = XRayCorpusQuery["components"][number];
type XrayEdgeProto = XRayCorpusQuery["xrayEdges"][number];

const EDGE_KIND_SET: ReadonlySet<string> = new Set<string>(EDGE_KINDS);

function asEdgeKind(raw: string): EdgeKind | null {
  return EDGE_KIND_SET.has(raw) ? (raw as EdgeKind) : null;
}

/**
 * Composite readiness signal for a spec node in the X-Ray view.
 * - "ready":   active + no blockers + no pending rules
 * - "pending": has rules that are not yet active/amended/retired
 * - "blocked": blocked by at least one non-active dependency
 */
export type Readiness = "ready" | "pending" | "blocked";

export class XRayNode {
  private constructor(
    public readonly id: SpecId,
    public readonly title: string,
    public readonly status: Status,
    public readonly blockedByIds: ReadonlyArray<string>,
    public readonly hasPendingRules: boolean,
    public readonly readiness: Readiness,
  ) {}

  static fromGraphQL(proto: XRayNodeProto): XRayNode {
    const status = parseStatus(proto.status);
    const blockedByIds = (proto.blockedBy ?? []).map((b) => String(b.id));
    const rules = proto.rules ?? [];
    const hasPendingRules = rules.some((r) => {
      const rs = parseStatus(r.status);
      return rs !== "active" && rs !== "amended" && rs !== "retired";
    });

    let readiness: Readiness;
    if (blockedByIds.length > 0) {
      readiness = "blocked";
    } else if (hasPendingRules) {
      readiness = "pending";
    } else {
      readiness = "ready";
    }

    return new XRayNode(String(proto.id), proto.title, status, blockedByIds, hasPendingRules, readiness);
  }
}

export type ComponentKind =
  | "component" | "service" | "database" | "queue" | "cache"
  | "gateway" | "worker" | "stream" | "store" | "api"
  | "proxy" | "scheduler" | "registry" | "broker";

function parseComponentKind(raw: string): ComponentKind {
  const lc = raw.toLowerCase();
  const KNOWN: ReadonlySet<string> = new Set([
    "component","service","database","queue","cache",
    "gateway","worker","stream","store","api",
    "proxy","scheduler","registry","broker",
  ]);
  return KNOWN.has(lc) ? lc as ComponentKind : "component";
}

export class XRayComponent {
  private constructor(
    public readonly id: ComponentId,
    public readonly name: string,
    public readonly domain: string,
    public readonly componentKind: ComponentKind,
  ) {}

  static fromGraphQL(proto: ComponentProto): XRayComponent {
    return new XRayComponent(
      String(proto.id),
      proto.name,
      String(proto.domain),
      parseComponentKind(proto.componentKind),
    );
  }
}

export class XRayEdge {
  private constructor(
    public readonly from: string,
    public readonly to: string,
    public readonly kind: EdgeKind,
    public readonly label?: string,
  ) {}

  static fromXrayEdgeProto(proto: XrayEdgeProto): XRayEdge | null {
    const kind = asEdgeKind(proto.kind);
    if (kind === null) return null;
    return new XRayEdge(proto.from, proto.to, kind);
  }
}

export class XRayGraph {
  private constructor(
    public readonly specs: ReadonlyArray<XRayNode>,
    public readonly components: ReadonlyArray<XRayComponent>,
    public readonly edges: ReadonlyArray<XRayEdge>,
  ) {}

  static fromGraphQL(proto: XRayCorpusQuery): XRayGraph {
    const specs = proto.specs.map((s) => XRayNode.fromGraphQL(s));
    const components = proto.components.map((c) => XRayComponent.fromGraphQL(c));
    const edges = proto.xrayEdges
      .map((e) => XRayEdge.fromXrayEdgeProto(e))
      .filter((e): e is XRayEdge => e !== null);
    return new XRayGraph(specs, components, edges);
  }
}

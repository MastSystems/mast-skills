// Domain layer barrel. Consumers import from `@/domain` — never from
// `@/domain/types`, `@/domain/board`, or `@/generated`.

export * from "./types";
export { BoardSpec } from "./board";
export type { RuleBreakdown } from "./board";
export { FeatureSpec, Neighbor, Blocker, SpecNeighborhood, prefixFamily } from "./feature";
export type {
  NeighborDirection,
  NeighborKind,
  RuleSummary,
  TargetAnchor,
} from "./feature";
export { XRayNode, XRayComponent, XRayEdge, XRayGraph } from "./xray";
export type { ComponentKind, Readiness } from "./xray";

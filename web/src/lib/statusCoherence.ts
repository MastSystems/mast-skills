// Status-coherence edge warnings for the X-Ray graph view.
//
// For each DependsOn/Extends edge between two specs, compare source and
// target statuses and flag incoherent combinations:
//   - Active spec depends on New/Draft spec -> amber
//   - Active spec extends Retired spec -> red
//   - Any spec depends on Retired -> amber

import type { Status } from "@/domain";

export type CoherenceLevel = "red" | "amber" | null;

/**
 * Classify the coherence of an edge between two spec statuses.
 * Only applies to DependsOn and Extends edge kinds.
 */
export function edgeCoherence(
  edgeKind: string,
  sourceStatus: Status,
  targetStatus: Status,
): CoherenceLevel {
  if (edgeKind !== "DependsOn" && edgeKind !== "Extends") return null;

  // Active spec extends Retired spec -> red
  if (
    edgeKind === "Extends" &&
    sourceStatus === "active" &&
    targetStatus === "retired"
  ) {
    return "red";
  }

  // Active spec depends on New/Draft spec -> amber
  if (
    sourceStatus === "active" &&
    (targetStatus === "pending" || targetStatus === "draft")
  ) {
    return "amber";
  }

  // Any spec depends on Retired -> amber
  if (targetStatus === "retired") {
    return "amber";
  }

  return null;
}

export const COHERENCE_STROKE: Record<"red" | "amber", string> = {
  red:   "#f87171",
  amber: "#fbbf24",
};

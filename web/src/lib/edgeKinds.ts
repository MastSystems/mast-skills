// Edge-kind metadata for the X-Ray graph. Centralised so the canvas, the
// layer slicer's edge-filter rail, and any future legend all read from the
// same vocabulary.

import type { EdgeKind } from "@/domain";

/**
 * Ordered display list of every edge kind the corpus can surface.
 * The order is the order chips render in the slicer.
 */
export const EDGE_KINDS: ReadonlyArray<EdgeKind> = [
  "DependsOn",
  "Extends",
  "attaches",
  "Connects",
  "Cites",
  "References",
  "Targets",
];

/**
 * Structural backbone edges that the user almost always wants to see.
 * Cites/References/Targets are the long-tail "ambient" edges that make
 * the canvas read as a spiderweb; they default off.
 */
export const DEFAULT_VISIBLE_EDGES: Record<EdgeKind, boolean> = {
  DependsOn: true,
  Extends: true,
  attaches: true,
  Connects: true,
  Cites: false,
  References: false,
  Targets: false,
};

/**
 * Human-readable label paired with each chip in the edge-filter rail.
 */
export const EDGE_LABEL: Record<EdgeKind, string> = {
  DependsOn: "depends on",
  Extends: "extends",
  attaches: "attaches",
  Connects: "connects",
  Cites: "cites",
  References: "references",
  Targets: "targets",
};

/**
 * Token colour per edge kind (mirrors the swatch the canvas paints).
 * Connects reuses the depends-on hue per the existing convention in
 * XRay.tsx so the chip swatch matches the rendered edge.
 */
export const EDGE_COLOR: Record<EdgeKind, string> = {
  DependsOn: "var(--edge-depends-on)",
  Extends: "var(--edge-extends)",
  Cites: "var(--edge-cites)",
  References: "var(--edge-references)",
  Targets: "var(--edge-targets)",
  attaches: "var(--edge-attaches)",
  Connects: "var(--edge-depends-on)",
};

/**
 * Stroke colour per edge kind for SVG path rendering.
 * Identical data to EDGE_COLOR — canonical alias for the edge components.
 */
export const EDGE_STROKES: Record<EdgeKind, string> = {
  DependsOn: "var(--edge-depends-on)",
  Extends: "var(--edge-extends)",
  Cites: "var(--edge-cites)",
  References: "var(--edge-references)",
  Targets: "var(--edge-targets)",
  attaches: "var(--edge-attaches)",
  Connects: "var(--edge-depends-on)",
};

/**
 * Optional SVG stroke-dasharray per edge kind (undefined = solid).
 */
export const EDGE_DASH: Partial<Record<EdgeKind, string>> = {
  Cites: "1 4",
  References: "4 2",
  attaches: "6 3",
};

/** Canonical ordering for kind initials in mid-edge chips. Alias of EDGE_KINDS. */
export const KIND_ORDER: ReadonlyArray<EdgeKind> = EDGE_KINDS;

/** Hardcoded hex stroke colour per edge kind for the X-Ray SVG canvas. */
export const XR_EDGE_COLOR: Record<EdgeKind, string> = {
  DependsOn:  "#c4956a",
  Extends:    "#b07080",
  Cites:      "#9b88b8",
  References: "#a48855",
  Targets:    "#c8bc7a",
  attaches:   "#7a9e72",
  Connects:   "#7da8bc",
};

/** SVG stroke-dasharray per edge kind for the X-Ray canvas (undefined = solid). */
export const XR_EDGE_DASH: Partial<Record<EdgeKind, string>> = {
  References: "3 3",
  Targets:    "1.5 3",
};

/** Base stroke width per edge kind for the X-Ray canvas (before weight scaling). */
export const XR_EDGE_WIDTH: Record<EdgeKind, number> = {
  DependsOn:  1.5,
  Extends:    1.5,
  Cites:      1.5,
  References: 1,
  Targets:    1,
  attaches:   1,
  Connects:   1.5,
};

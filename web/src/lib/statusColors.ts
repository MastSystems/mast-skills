// Status-to-color mapping for the X-Ray graph view.
// Uses CSS custom properties from globals.css (dark-mode palette).

import type { Status } from "@/domain";

/**
 * Hardcoded hex fill colour per spec status for SVG node rendering.
 * Dark-mode palette — matches the `--status-*` tokens in globals.css
 * `:root[data-theme="dark"]` block.
 */
export const STATUS_FILL: Record<Status, string> = {
  pending:     "#d4d4d8",
  queued:  "#fcd34d",
  active:  "#6ee7b7",
  amended: "#7dd3fc",
  retired: "#71717a",
  draft:   "#71717a",
  unset:   "#52525b",
};

/**
 * Human-readable label for the status legend.
 */
export const STATUS_LABEL: Record<Status, string> = {
  pending:     "Pending",
  queued:  "Queued",
  active:  "Active",
  amended: "Amended",
  retired: "Retired",
  draft:   "Draft",
  unset:   "Unset",
};

/** Statuses shown in the legend (excludes "unset" which is a fallback). */
export const LEGEND_STATUSES: ReadonlyArray<Status> = [
  "active",
  "pending",
  "queued",
  "amended",
  "draft",
  "retired",
];

/**
 * Readiness chip colours (upper-right corner indicator on spec nodes).
 */
export const READINESS_COLOR = {
  ready:   "#6ee7b7",  // green
  pending: "#fbbf24",  // amber
  blocked: "#f87171",  // red
} as const;

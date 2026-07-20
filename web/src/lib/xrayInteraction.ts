/**
 * Pure decisions extracted from the X-Ray view + canvas. Keeping these out of
 * the React components makes the interaction model testable without mounting
 * DOM or simulating events.
 */

/**
 * The inspector card and node labels follow this id. Hover wins so the user
 * can scan neighbors while a focused node anchors the zoom + dim; focus is
 * the fallback so the focused node's card is still visible when nothing is
 * hovered.
 */
export function inspectorId(
  hoveredId: string | null,
  focusedId: string | null,
): string | null {
  return hoveredId ?? focusedId;
}

/**
 * The dim/touching computation is anchored to focus instead of hover so the
 * visual context (which nodes are emphasized) doesn't shift every time the
 * cursor moves over a neighbor.
 */
export function dimId(
  hoveredId: string | null,
  focusedId: string | null,
): string | null {
  return focusedId ?? hoveredId;
}

/** Decision returned by `nodeClickAction`. */
export type NodeClickAction =
  | { kind: "focus"; id: string }
  | { kind: "navigate-spec"; id: string }
  | { kind: "navigate-domain"; domain: string };

/**
 * What happens when a user clicks a node:
 *  - Click on the currently-focused node → navigate to its detail page
 *    (spec → /spec/$id, component → /domain/$domain).
 *  - Click on any other node → focus on it.
 *
 * `domain` is required for component navigation; if a focused component is
 * clicked but no domain is known the click is treated as no-op (returns null).
 */
export function nodeClickAction(args: {
  clickedId: string;
  focusedId: string | null;
  kind: "spec" | "component";
  domain?: string;
}): NodeClickAction | null {
  const { clickedId, focusedId, kind, domain } = args;
  if (clickedId !== focusedId) {
    return { kind: "focus", id: clickedId };
  }
  if (kind === "spec") {
    return { kind: "navigate-spec", id: clickedId };
  }
  if (domain) {
    return { kind: "navigate-domain", domain };
  }
  return null;
}

export const DRAG_SUPPRESS_THRESHOLD_PX = 3;

/**
 * The browser fires `click` after `pointerup` even if the pointer moved
 * substantially in between -- a drag still produces a trailing click on the
 * element where pointerdown happened. Suppress that click when the pointer
 * moved more than the threshold so panning the canvas doesn't accidentally
 * trip background-click handlers (e.g. exit-focus).
 */
export function isDragClick(
  startX: number,
  startY: number,
  endX: number,
  endY: number,
  threshold = DRAG_SUPPRESS_THRESHOLD_PX,
): boolean {
  const dx = endX - startX;
  const dy = endY - startY;
  return Math.hypot(dx, dy) > threshold;
}

/**
 * What Escape does: focus beats hover. Returns the next state for hovered/
 * focused as a tagged action so the caller can dispatch the right setter
 * without re-deriving the logic.
 */
export type EscapeAction = "clear-focus" | "clear-hover" | "noop";

export function escapeAction(
  hoveredId: string | null,
  focusedId: string | null,
): EscapeAction {
  if (focusedId !== null) return "clear-focus";
  if (hoveredId !== null) return "clear-hover";
  return "noop";
}

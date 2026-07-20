import type { CompositeEdge } from "./collapseEdges";

export interface Vec2 {
  x: number;
  y: number;
}

// Stalk length grows linearly with out-degree and is capped. World units in
// the d3 sim are ~320 per link rest length, so a stalk of 60-140 reads as
// ~20-40% of a typical edge — large enough that overlapping trunks form an
// obvious bundle, small enough that the splay still dominates the path.
export const BUNDLING_BASE = 40;
export const BUNDLING_K = 8;
export const BUNDLING_MIN = 50;
export const BUNDLING_MAX = 140;

// Quadratic control point on the splay leg is pulled this fraction back from
// the target toward the anchor — keeps the splay smoothly bending out of the
// trunk instead of snapping straight.
const SPLAY_PULL = 0.45;

// Max angular gap (radians) below which we fall back to no bundling.
// gap < π means no half-plane contains every target.
const FALLBACK_GAP = Math.PI;

/**
 * For each source node S with outgoing edges in `compositeEdges`, compute one
 * shared "stalk anchor" placed in the direction of the centroid of S's
 * outgoing target raw positions, with length proportional to out-degree.
 *
 * Returns `null` for sources whose outgoing targets span more than a
 * half-plane (max angular gap < 180°) — callers should fall back to
 * straight-bow rendering for those edges.
 *
 * Sources that have no outgoing edges, or whose own position is unknown, or
 * whose every outgoing target position is unknown, are absent from the map.
 */
export function computeStalkAnchors(
  positions: ReadonlyMap<string, Vec2>,
  compositeEdges: ReadonlyArray<CompositeEdge>,
): Map<string, Vec2 | null> {
  const outBySource = new Map<string, string[]>();
  for (const e of compositeEdges) {
    const arr = outBySource.get(e.from);
    if (arr) arr.push(e.to);
    else outBySource.set(e.from, [e.to]);
  }

  const result = new Map<string, Vec2 | null>();

  for (const [sourceId, targetIds] of outBySource) {
    const src = positions.get(sourceId);
    if (!src) continue;

    let cx = 0, cy = 0, n = 0;
    const bearings: number[] = [];
    for (const tid of targetIds) {
      const t = positions.get(tid);
      if (!t) continue;
      const dx = t.x - src.x;
      const dy = t.y - src.y;
      if (dx === 0 && dy === 0) continue;
      cx += dx;
      cy += dy;
      n += 1;
      bearings.push(Math.atan2(dy, dx));
    }
    if (n === 0) continue;

    if (n >= 2 && maxAngularGap(bearings) < FALLBACK_GAP) {
      result.set(sourceId, null);
      continue;
    }

    cx /= n;
    cy /= n;
    const mag = Math.hypot(cx, cy);
    if (mag === 0) {
      // Centroid coincides with source despite non-zero target vectors:
      // perfectly symmetric layout. Treat as scattered.
      result.set(sourceId, null);
      continue;
    }

    const len = clamp(BUNDLING_BASE + BUNDLING_K * n, BUNDLING_MIN, BUNDLING_MAX);
    result.set(sourceId, {
      x: src.x + (cx / mag) * len,
      y: src.y + (cy / mag) * len,
    });
  }

  return result;
}

/**
 * Two-segment path for an outgoing edge that participates in source-side
 * bundling: a straight "trunk" from source to the shared anchor, then a
 * quadratic "splay" from anchor to target. The trunk segment is identical
 * for every outgoing edge from S — k edges render k overlapping strokes,
 * producing one visibly heavier line that fans out at the anchor.
 */
export function bundledEdgePath(from: Vec2, to: Vec2, anchor: Vec2): string {
  const cx = to.x + SPLAY_PULL * (anchor.x - to.x);
  const cy = to.y + SPLAY_PULL * (anchor.y - to.y);
  return `M ${fmt(from.x)} ${fmt(from.y)} L ${fmt(anchor.x)} ${fmt(anchor.y)} Q ${fmt(cx)} ${fmt(cy)} ${fmt(to.x)} ${fmt(to.y)}`;
}

/**
 * Quadratic Bézier with a slight outward bow from the cluster centroid.
 * Reproduces the legacy `computeBow` geometry that lived inline in
 * XRaySvgCanvas — used as the fallback when bundling is skipped.
 */
export function straightBowPath(from: Vec2, to: Vec2): string {
  const mx = (from.x + to.x) / 2;
  const my = (from.y + to.y) / 2;
  const len = Math.hypot(mx, my) || 1;
  const dist = Math.hypot(to.x - from.x, to.y - from.y);
  const scale = Math.min(dist, 90) * 0.07;
  const cx = mx + (mx / len) * scale;
  const cy = my + (my / len) * scale;
  return `M ${fmt(from.x)} ${fmt(from.y)} Q ${fmt(cx)} ${fmt(cy)} ${fmt(to.x)} ${fmt(to.y)}`;
}

function clamp(v: number, lo: number, hi: number): number {
  return v < lo ? lo : v > hi ? hi : v;
}

function maxAngularGap(bearings: number[]): number {
  const sorted = [...bearings].sort((a, b) => a - b);
  let max = 0;
  for (let i = 1; i < sorted.length; i++) {
    const gap = sorted[i] - sorted[i - 1];
    if (gap > max) max = gap;
  }
  const wrap = 2 * Math.PI - sorted[sorted.length - 1] + sorted[0];
  return wrap > max ? wrap : max;
}

// Round to 4 decimals so equality assertions in path-string tests are stable
// across architectures that print floats differently ("56.3" instead of
// "56.30000000000001"). 4 decimals is enough precision for sub-pixel placement.
function fmt(n: number): string {
  return String(Math.round(n * 10000) / 10000);
}
